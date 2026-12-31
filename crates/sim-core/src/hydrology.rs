use crate::tile::TileKind;
use crate::world::World;

pub const POWER_FLOOD_THRESHOLD: u16 = 15;
pub const ROAD_IMPASSABLE_THRESHOLD: u16 = 20;
pub const ROAD_SLOW_THRESHOLD: u16 = 10;
pub const ROAD_FLOOD_PENALTY: u32 = 50;
pub const ZONE_FLOOD_THRESHOLD: u16 = 10;

pub fn update_hydrology(world: &mut World) {
    if world.rain_intensity == 0
        && !world
            .tiles
            .iter()
            .any(|t| t.water_depth > 0 || t.soil_moisture > 0)
    {
        return;
    }

    let (w, h) = (world.width, world.height);

    if world.rain_intensity > 0 {
        let rain = world.rain_intensity as u16;
        for tile in &mut world.tiles {
            if tile.kind != TileKind::Water {
                tile.water_depth = tile.water_depth.saturating_add(rain);
            }
        }
    }

    let frozen = world.temperature <= 0;
    let evap: u16 = if world.temperature >= 30 { 1 } else { 0 };
    for tile in &mut world.tiles {
        let (base_absorb, cap): (u16, u8) = match tile.kind {
            TileKind::Water => {
                tile.water_depth = 0;
                tile.soil_moisture = 0;
                continue;
            }
            TileKind::Park => (4, 45),
            TileKind::Empty => (3, 30),
            _ => (0, 0),
        };
        let max_absorb = if frozen { base_absorb / 2 } else { base_absorb };
        let remaining_cap = cap.saturating_sub(tile.soil_moisture) as u16;
        let absorbed = tile.water_depth.min(max_absorb).min(remaining_cap);
        tile.water_depth = tile
            .water_depth
            .saturating_sub(absorbed)
            .saturating_sub(evap);
        tile.soil_moisture = tile.soil_moisture.saturating_add(absorbed as u8).min(100);
    }

    let mut next_depth = std::mem::take(&mut world.scratch.next_depth);
    next_depth.clear();
    next_depth.extend(world.tiles.iter().map(|t| t.water_depth));

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let depth = world.tiles[idx].water_depth;
            if depth == 0 {
                continue;
            }
            let h_cur = (world.tiles[idx].elevation as u16) * 10 + depth;

            let mut lower = [(0usize, 0u16); 4];
            let mut count = 0usize;
            let mut total_diff = 0u32;

            for (nx, ny) in [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ] {
                if nx < w && ny < h {
                    let ni = ny * w + nx;
                    let nt = world.tiles[ni];
                    let nh = (nt.elevation as u16) * 10 + nt.water_depth;
                    if nh < h_cur {
                        let diff = h_cur - nh;
                        lower[count] = (ni, diff);
                        count += 1;
                        total_diff += diff as u32;
                    }
                }
            }

            if count == 0 || total_diff == 0 {
                continue;
            }

            let outflow = depth / 2;
            if outflow == 0 {
                continue;
            }

            let mut sent = 0u16;
            let mut steepest = lower[0];
            for &(ni, diff) in &lower[..count] {
                if diff > steepest.1 {
                    steepest = (ni, diff);
                }
                let share = ((outflow as u32 * diff as u32) / total_diff) as u16;
                if share > 0 {
                    next_depth[ni] = next_depth[ni].saturating_add(share);
                    sent = sent.saturating_add(share);
                }
            }
            if sent < outflow {
                let rem = outflow - sent;
                next_depth[steepest.0] = next_depth[steepest.0].saturating_add(rem);
                sent = outflow;
            }
            next_depth[idx] = next_depth[idx].saturating_sub(sent);
        }
    }

    let dry: u8 = if world.temperature >= 30 { 2 } else { 1 };
    for (i, tile) in world.tiles.iter_mut().enumerate() {
        if tile.kind == TileKind::Water {
            tile.water_depth = 0;
            tile.soil_moisture = 0;
        } else {
            tile.water_depth = next_depth[i];
            if tile.water_depth == 0 && tile.soil_moisture > 0 {
                tile.soil_moisture = tile.soil_moisture.saturating_sub(dry);
            }
        }
    }
    world.scratch.next_depth = next_depth;
}
