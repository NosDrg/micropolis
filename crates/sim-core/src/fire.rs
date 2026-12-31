use crate::tile::{is_service_active, Tile, TileKind};
use crate::world::World;

pub const POWER_FIRE_THRESHOLD: u8 = 50;
pub const FIRE_SPREAD_THRESHOLD: u8 = 30;
pub const FIRE_DAMAGE_THRESHOLD: u8 = 60;
pub const FIRE_DAMAGE_INTERVAL: u64 = 5;
pub const FIRE_STATION_RADIUS: i32 = 6;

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
            } else if t.kind == TileKind::PowerPlant || t.density > 0 {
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
            if !is_tile_flammable(&t, world.temperature) || t.fire_intensity < FIRE_SPREAD_THRESHOLD {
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
                let delta = 8 + (nt.density as i16) * 4 + wind_mod + temp_mod - water_mod;
                if delta > 0 {
                    next_fire[ni] = next_fire[ni].saturating_add(delta as u8).min(100);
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

    for &(sx, sy) in &stations {
        for dy in -FIRE_STATION_RADIUS..=FIRE_STATION_RADIUS {
            for dx in -FIRE_STATION_RADIUS..=FIRE_STATION_RADIUS {
                if dx.abs() + dy.abs() > FIRE_STATION_RADIUS {
                    continue;
                }
                let tx = sx as i32 + dx;
                let ty = sy as i32 + dy;
                if tx >= 0 && ty >= 0 && (tx as usize) < w && (ty as usize) < h {
                    let idx = ty as usize * w + tx as usize;
                    next_fire[idx] = next_fire[idx].saturating_sub(20);
                }
            }
        }
    }

    let apply_damage = world.tick > 0 && world.tick % FIRE_DAMAGE_INTERVAL == 0;
    for (idx, tile) in world.tiles.iter_mut().enumerate() {
        tile.fire_intensity = next_fire[idx];
        if apply_damage
            && tile.fire_intensity >= FIRE_DAMAGE_THRESHOLD
            && matches!(tile.kind, TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI)
        {
            tile.density = tile.density.saturating_sub(1);
        }
    }
    world.scratch.next_fire = next_fire;
    world.scratch.fire_stations = stations;
}
