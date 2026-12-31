use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::tile::{is_service_active, Tile, TileKind};
use crate::world::World;

pub const POWER_FIRE_THRESHOLD: u8 = 50;
pub const FIRE_SPREAD_THRESHOLD: u8 = 30;
pub const FIRE_DAMAGE_THRESHOLD: u8 = 60;
pub const FIRE_DAMAGE_INTERVAL: u64 = 5;
pub const MAX_FIRE_TRAVEL_COST: u32 = 80;
pub const FAST_RESPONSE_COST: u32 = 40;
pub const FULL_SUPPRESSION: u8 = 20;
pub const DELAYED_SUPPRESSION: u8 = 10;
pub const HYDRANT_RADIUS: usize = 8;
pub const HYDRANT_SUPPRESSION: u8 = 8;

#[derive(Copy, Clone, Eq, PartialEq)]
struct FireNode {
    cost: u32,
    idx: usize,
}

impl Ord for FireNode {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .cost
            .cmp(&self.cost)
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

impl PartialOrd for FireNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn is_fire_drivable(t: &Tile) -> bool {
    match t.kind {
        TileKind::Road | TileKind::Avenue | TileKind::Highway => t.water_depth < 15,
        TileKind::Bridge => t.water_depth < 30,
        _ => false,
    }
}

fn fire_road_step_cost(t: &Tile) -> u32 {
    let base = match t.kind {
        TileKind::Highway => 6,
        TileKind::Avenue => 8,
        _ => 10,
    };
    let congestion_penalty = if t.congestion > 50 {
        ((t.congestion as u32) - 50) / 5
    } else {
        0
    };
    let shallow_flood_penalty = if t.kind == TileKind::Bridge {
        if t.water_depth >= 20 { 10 } else { 0 }
    } else if t.water_depth >= 5 {
        10
    } else {
        0
    };
    base + congestion_penalty + shallow_flood_penalty
}

pub fn is_flammable(kind: TileKind) -> bool {
    matches!(
        kind,
        TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI | TileKind::PowerPlant | TileKind::School
    )
}

pub fn is_tile_flammable(tile: &Tile, temperature: i8) -> bool {
    is_flammable(tile.kind)
        || (tile.kind == TileKind::Park && temperature >= 30 && tile.soil_moisture < 10)
}

pub fn update_fire(world: &mut World) {
    if !world.tiles.iter().any(|t| t.fire_intensity > 0) {
        return;
    }

    let (w, h) = (world.width, world.height);
    let mut next_fire = std::mem::take(&mut world.scratch.next_fire);
    next_fire.clear();
    next_fire.resize(w * h, 0);

    for idx in 0..world.tiles.len() {
        let t = world.tiles[idx];
        if !is_tile_flammable(&t, world.temperature) {
            next_fire[idx] = 0;
            continue;
        }
        let mut f = t.fire_intensity;
        if f > 0 {
            if t.water_depth >= 5 || world.rain_intensity >= 3 {
                f = f.saturating_sub(25);
            } else if t.watered {
                f = f.saturating_sub(10);
            } else if t.kind == TileKind::PowerPlant || t.building_id.is_some() {
                f = f.saturating_add(8).min(100);
            } else {
                f = f.saturating_sub(15);
            }
        }
        next_fire[idx] = f;
    }

    let (wx, wy) = world.wind;
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let t = world.tiles[idx];
            if !is_tile_flammable(&t, world.temperature) || t.fire_intensity < FIRE_SPREAD_THRESHOLD
            {
                continue;
            }
            for (dx, dy) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx < 0 || ny < 0 || (nx as usize) >= w || (ny as usize) >= h {
                    continue;
                }
                let ni = ny as usize * w + nx as usize;
                let nt = world.tiles[ni];
                if !is_tile_flammable(&nt, world.temperature) || nt.water_depth >= 5 {
                    continue;
                }
                let dot = dx * (wx as i32) + dy * (wy as i32);
                let wind_mod: i16 = if dot > 0 {
                    14
                } else if dot < 0 {
                    -10
                } else {
                    0
                };
                let water_mod: i16 = if nt.watered { 12 } else { 0 };
                let temp_mod: i16 = if world.temperature >= 32 && world.rain_intensity == 0 {
                    4
                } else if world.temperature <= 5 {
                    -4
                } else {
                    0
                };
                let fuel_mod: i16 = if nt.building_id.is_some() { 4 } else { 0 };
                let delta = 8 + fuel_mod + wind_mod + temp_mod - water_mod;
                if delta > 0 {
                    next_fire[ni] = next_fire[ni].saturating_add(delta as u8).min(100);
                }
            }
        }
    }

    // Active FireHydrant suppression (-8/tick within Manhattan radius 8)
    for b in &world.buildings {
        if b.kind == TileKind::FireHydrant && b.watered {
            let hx = b.x;
            let hy = b.y;
            let y0 = hy.saturating_sub(HYDRANT_RADIUS);
            let y1 = (hy + HYDRANT_RADIUS).min(h - 1);
            let x0 = hx.saturating_sub(HYDRANT_RADIUS);
            let x1 = (hx + HYDRANT_RADIUS).min(w - 1);
            for y in y0..=y1 {
                for x in x0..=x1 {
                    if x.abs_diff(hx) + y.abs_diff(hy) <= HYDRANT_RADIUS {
                        let idx = y * w + x;
                        if next_fire[idx] > 0 {
                            next_fire[idx] = next_fire[idx].saturating_sub(HYDRANT_SUPPRESSION);
                        }
                    }
                }
            }
        }
    }

    let mut stations = std::mem::take(&mut world.scratch.fire_stations);
    stations.clear();
    for y in 0..h {
        for x in 0..w {
            let t = world.tiles[y * w + x];
            if t.kind == TileKind::FireStation && is_service_active(&t) {
                stations.push((x, y));
            }
        }
    }

    if !stations.is_empty() {
        let n = w * h;
        world.scratch.fire_stamp = world.scratch.fire_stamp.wrapping_add(1);
        if world.scratch.fire_stamp == 0 {
            world.scratch.fire_seen.fill(0);
            world.scratch.fire_stamp = 1;
        }
        let stamp = world.scratch.fire_stamp;
        if world.scratch.fire_seen.len() < n {
            world.scratch.fire_seen.resize(n, 0);
            world.scratch.fire_dist.resize(n, u32::MAX);
        }

        let mut open = BinaryHeap::new();
        for &(sx, sy) in &stations {
            for (nx, ny) in [
                (sx.wrapping_sub(1), sy),
                (sx + 1, sy),
                (sx, sy.wrapping_sub(1)),
                (sx, sy + 1),
            ] {
                if nx < w && ny < h {
                    let ni = ny * w + nx;
                    if is_fire_drivable(&world.tiles[ni]) {
                        let cost = fire_road_step_cost(&world.tiles[ni]);
                        if cost <= MAX_FIRE_TRAVEL_COST {
                            let prev = if world.scratch.fire_seen[ni] == stamp {
                                world.scratch.fire_dist[ni]
                            } else {
                                u32::MAX
                            };
                            if cost < prev {
                                world.scratch.fire_seen[ni] = stamp;
                                world.scratch.fire_dist[ni] = cost;
                                open.push(FireNode { cost, idx: ni });
                            }
                        }
                    }
                }
            }
        }

        while let Some(FireNode { cost, idx }) = open.pop() {
            if world.scratch.fire_seen[idx] == stamp && cost > world.scratch.fire_dist[idx] {
                continue;
            }
            let (x, y) = (idx % w, idx / w);
            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < w && ny < h {
                    let ni = ny * w + nx;
                    if !is_fire_drivable(&world.tiles[ni]) {
                        continue;
                    }
                    let next_cost = cost.saturating_add(fire_road_step_cost(&world.tiles[ni]));
                    if next_cost > MAX_FIRE_TRAVEL_COST {
                        continue;
                    }
                    let prev = if world.scratch.fire_seen[ni] == stamp {
                        world.scratch.fire_dist[ni]
                    } else {
                        u32::MAX
                    };
                    if next_cost < prev {
                        world.scratch.fire_seen[ni] = stamp;
                        world.scratch.fire_dist[ni] = next_cost;
                        open.push(FireNode {
                            cost: next_cost,
                            idx: ni,
                        });
                    }
                }
            }
        }

        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if next_fire[idx] == 0 {
                    continue;
                }
                let mut adj_station = false;
                let mut min_road_cost = u32::MAX;
                for (nx, ny) in [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ] {
                    if nx < w && ny < h {
                        let ni = ny * w + nx;
                        let nt = world.tiles[ni];
                        if nt.kind == TileKind::FireStation && is_service_active(&nt) {
                            adj_station = true;
                            break;
                        }
                        if world.scratch.fire_seen[ni] == stamp {
                            min_road_cost = min_road_cost.min(world.scratch.fire_dist[ni]);
                        }
                    }
                }
                let suppression = if adj_station || min_road_cost <= FAST_RESPONSE_COST {
                    FULL_SUPPRESSION
                } else if min_road_cost <= MAX_FIRE_TRAVEL_COST {
                    DELAYED_SUPPRESSION
                } else {
                    0
                };
                next_fire[idx] = next_fire[idx].saturating_sub(suppression);
            }
        }
    }

    for (idx, tile) in world.tiles.iter_mut().enumerate() {
        tile.fire_intensity = next_fire[idx];
    }

    if world.tick > 0 && world.tick % FIRE_DAMAGE_INTERVAL == 0 {
        for b in &mut world.buildings {
            if !matches!(b.kind, TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI)
                || b.floors <= 1
            {
                continue;
            }
            let mut damaged = false;
            'check: for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    if world.tiles[(b.y + dy) * w + (b.x + dx)].fire_intensity
                        >= FIRE_DAMAGE_THRESHOLD
                    {
                        damaged = true;
                        break 'check;
                    }
                }
            }
            if damaged {
                b.floors -= 1;
            }
        }
    }

    world.scratch.next_fire = next_fire;
    world.scratch.fire_stations = stations;
}
