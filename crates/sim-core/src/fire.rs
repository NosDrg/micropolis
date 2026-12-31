use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::tile::{is_service_active, Tile, TileKind};
use crate::world::{World, CHUNK_SIZE};

pub const POWER_FIRE_THRESHOLD: u8 = 50;
pub const FIRE_SPREAD_THRESHOLD: u8 = 30;
pub const FIRE_DAMAGE_THRESHOLD: u8 = 60;
pub const FIRE_DAMAGE_INTERVAL: u64 = 5;
pub const FIRE_BUILDING_DAMAGE_PER_TICK: u8 = 15;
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
        TileKind::ZoneR
            | TileKind::ZoneC
            | TileKind::ZoneI
            | TileKind::PowerPlant
            | TileKind::School
            | TileKind::Hospital
            | TileKind::GarbageFacility
    )
}

pub fn is_tile_flammable(tile: &Tile, temperature: i8) -> bool {
    is_flammable(tile.kind)
        || (tile.kind == TileKind::Park && temperature >= 30 && tile.soil_moisture < 10)
}

pub fn update_fire(world: &mut World) {
    let (w, h) = (world.width, world.height);
    if w == 0 || h == 0 {
        return;
    }
    if !world.active_fire_chunks.iter().any(|&a| a) {
        return;
    }

    let (cw, ch) = (world.coarse.width, world.coarse.height);
    let cn = cw * ch;

    let mut proc_chunks = std::mem::take(&mut world.scratch.next_active_chunks);
    proc_chunks.clear();
    proc_chunks.resize(cn, false);
    for cy in 0..ch {
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if world.active_fire_chunks[ci] {
                proc_chunks[ci] = true;
                if cx > 0 {
                    proc_chunks[ci - 1] = true;
                }
                if cx + 1 < cw {
                    proc_chunks[ci + 1] = true;
                }
                if cy > 0 {
                    proc_chunks[ci - cw] = true;
                }
                if cy + 1 < ch {
                    proc_chunks[ci + cw] = true;
                }
            }
        }
    }

    let mut next_fire = std::mem::take(&mut world.scratch.next_fire);
    if next_fire.len() != w * h {
        next_fire.resize(w * h, 0);
    }

    // Pass 1: Update burning intensity on active chunks, zero-init halo chunks
    for cy in 0..ch {
        let y0 = cy * CHUNK_SIZE;
        let y1 = (y0 + CHUNK_SIZE).min(h);
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if !proc_chunks[ci] {
                continue;
            }
            let is_active = world.active_fire_chunks[ci];
            let x0 = cx * CHUNK_SIZE;
            let x1 = (x0 + CHUNK_SIZE).min(w);
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * w + x;
                    if !is_active {
                        next_fire[idx] = world.tiles[idx].fire_intensity;
                        continue;
                    }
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
            }
        }
    }

    // Pass 2: Spread from active chunks (may cross into halo chunks)
    let (wx, wy) = world.wind;
    for cy in 0..ch {
        let y0 = cy * CHUNK_SIZE;
        let y1 = (y0 + CHUNK_SIZE).min(h);
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if !world.active_fire_chunks[ci] {
                continue;
            }
            let x0 = cx * CHUNK_SIZE;
            let x1 = (x0 + CHUNK_SIZE).min(w);
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * w + x;
                    let t = world.tiles[idx];
                    if !is_tile_flammable(&t, world.temperature)
                        || t.fire_intensity < FIRE_SPREAD_THRESHOLD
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
        }
    }

    // Pass 3: Active FireHydrant suppression (-8/tick within Manhattan radius 8)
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

    // Pass 4: Active FireStation road dispatch
    let mut stations = std::mem::take(&mut world.scratch.fire_stations);
    stations.clear();
    for b in &world.buildings {
        if b.kind == TileKind::FireStation && b.powered && b.watered {
            for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    let x = b.x + dx;
                    let y = b.y + dy;
                    if is_service_active(&world.tiles[y * w + x]) {
                        stations.push((x, y));
                    }
                }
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

        for cy in 0..ch {
            let y0 = cy * CHUNK_SIZE;
            let y1 = (y0 + CHUNK_SIZE).min(h);
            for cx in 0..cw {
                let ci = cy * cw + cx;
                if !proc_chunks[ci] {
                    continue;
                }
                let x0 = cx * CHUNK_SIZE;
                let x1 = (x0 + CHUNK_SIZE).min(w);
                for y in y0..y1 {
                    for x in x0..x1 {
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
        }
    }

    // Pass 5: Write back fire_intensity and update active_fire_chunks
    for cy in 0..ch {
        let y0 = cy * CHUNK_SIZE;
        let y1 = (y0 + CHUNK_SIZE).min(h);
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if !proc_chunks[ci] {
                continue;
            }
            let x0 = cx * CHUNK_SIZE;
            let x1 = (x0 + CHUNK_SIZE).min(w);
            let mut still_burning = false;
            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * w + x;
                    world.tiles[idx].fire_intensity = next_fire[idx];
                    if next_fire[idx] > 0 {
                        still_burning = true;
                    }
                }
            }
            world.active_fire_chunks[ci] = still_burning;
        }
    }

    // Accumulate deterministic fire damage on burning buildings; destroy only when damage >= 100
    let mut destroyed_indices = Vec::new();
    let mut utility_damaged = false;
    for (bi, b) in world.buildings.iter_mut().enumerate() {
        let mut burning = false;
        'burn_chk: for dy in 0..(b.h as usize) {
            for dx in 0..(b.w as usize) {
                if world.tiles[(b.y + dy) * w + (b.x + dx)].fire_intensity > 0 {
                    burning = true;
                    break 'burn_chk;
                }
            }
        }
        if burning {
            b.damage = b.damage.saturating_add(FIRE_BUILDING_DAMAGE_PER_TICK).min(100);
            if matches!(
                b.kind,
                TileKind::PowerPlant
                    | TileKind::Substation
                    | TileKind::PowerLine
                    | TileKind::HydroDam
                    | TileKind::WaterPump
            ) {
                utility_damaged = true;
            }
            if b.damage >= 100 {
                destroyed_indices.push(bi);
            }
        }
    }

    if utility_damaged {
        world.power_version = world.power_version.wrapping_add(1);
        world.water_version = world.water_version.wrapping_add(1);
    }

    if !destroyed_indices.is_empty() {
        for &bi in destroyed_indices.iter().rev() {
            let b = world.buildings.remove(bi);
            let restore_water = matches!(b.kind, TileKind::Bridge | TileKind::HydroDam);
            for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    let idx = (b.y + dy) * w + (b.x + dx);
                    let old = world.tiles[idx];
                    world.tiles[idx] = if restore_water {
                        Tile {
                            kind: TileKind::Water,
                            elevation: old.elevation,
                            water_depth: old.water_depth,
                            ..Tile::default()
                        }
                    } else {
                        Tile {
                            elevation: old.elevation,
                            ..Tile::default()
                        }
                    };
                }
            }
            if matches!(
                b.kind,
                TileKind::Road
                    | TileKind::Avenue
                    | TileKind::Highway
                    | TileKind::Bridge
                    | TileKind::ZoneR
                    | TileKind::ZoneC
                    | TileKind::ZoneI
            ) {
                world.road_version = world.road_version.wrapping_add(1);
            }
        }
        world.power_version = world.power_version.wrapping_add(1);
        world.water_version = world.water_version.wrapping_add(1);
    }

    world.scratch.next_fire = next_fire;
    world.scratch.fire_stations = stations;
    world.scratch.next_active_chunks = proc_chunks;
}
