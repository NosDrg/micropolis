use crate::tile::TileKind;
use crate::world::{World, CHUNK_SIZE};

pub const POWER_FLOOD_THRESHOLD: u16 = 15;
pub const ROAD_IMPASSABLE_THRESHOLD: u16 = 20;
pub const ROAD_SLOW_THRESHOLD: u16 = 10;
pub const ROAD_FLOOD_PENALTY: u32 = 50;
pub const ZONE_FLOOD_THRESHOLD: u16 = 10;
pub const SOIL_ABSORPTION: u16 = 3;
pub const DAM_RESERVOIR_CAP: u16 = 40;
pub const DAM_SPILLWAY_THRESHOLD: u16 = 30;
pub const DAM_BASE_RELEASE: u16 = 6;

pub fn update_hydrology(world: &mut World) {
    let (w, h) = (world.width, world.height);
    if w == 0 || h == 0 {
        return;
    }
    let (cw, ch) = (world.coarse.width, world.coarse.height);
    let cn = cw * ch;

    let rain = world.rain_intensity as u16;
    let net_rain_surplus: u16 = rain.saturating_sub(SOIL_ABSORPTION);

    // If no river/water chunks are active yet during rain (e.g., flat basin maps without river sources),
    // activate low-elevation (elev <= 1) basin chunks so rain can pool in basins.
    let no_active_water = !world.active_hydro_chunks.iter().any(|&a| a);
    if rain > 0 && no_active_water {
        for cy in 0..ch {
            let y0 = cy * CHUNK_SIZE;
            let y1 = (y0 + CHUNK_SIZE).min(h);
            for cx in 0..cw {
                let ci = cy * cw + cx;
                let x0 = cx * CHUNK_SIZE;
                let x1 = (x0 + CHUNK_SIZE).min(w);
                'basin: for y in (y0..y1).step_by(4) {
                    for x in (x0..x1).step_by(4) {
                        let t = world.tiles[y * w + x];
                        if t.elevation <= 1 && !matches!(t.kind, TileKind::Water | TileKind::Bridge)
                        {
                            world.active_hydro_chunks[ci] = true;
                            break 'basin;
                        }
                    }
                }
            }
        }
    }

    // Fast O(chunks) early exit when no hydro chunks are active
    if !world.active_hydro_chunks.iter().any(|&a| a) {
        return;
    }

    // Build deduplicated halo mask (active chunks + 1-chunk orthogonal neighbors) so cross-border flow is captured
    let mut proc_chunks = std::mem::take(&mut world.scratch.next_active_chunks);
    proc_chunks.clear();
    proc_chunks.resize(cn, false);
    for cy in 0..ch {
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if world.active_hydro_chunks[ci] {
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

    let source_inflow: u16 = 4u16.saturating_add(rain.saturating_mul(2));
    let source_cap: u16 = 30u16.saturating_add(rain.saturating_mul(4));
    let frozen = world.temperature <= 0;
    let evap: u16 = if world.temperature >= 30 { 1 } else { 0 };

    let mut next_depth = std::mem::take(&mut world.scratch.next_depth);
    if next_depth.len() != w * h {
        next_depth.resize(w * h, 0);
    }

    // Pass 1: River source inflow, rain, soil absorption, evaporation on active chunks, and seed next_depth on halo
    for cy in 0..ch {
        let y0 = cy * CHUNK_SIZE;
        let y1 = (y0 + CHUNK_SIZE).min(h);
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if !proc_chunks[ci] {
                continue;
            }
            let is_active = world.active_hydro_chunks[ci];
            let x0 = cx * CHUNK_SIZE;
            let x1 = (x0 + CHUNK_SIZE).min(w);

            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * w + x;
                    if is_active {
                        let t = world.tiles[idx];
                        if (x == 0 || x == w - 1 || y == 0 || y == h - 1)
                            && matches!(t.kind, TileKind::Water | TileKind::Bridge)
                            && t.elevation > 0
                        {
                            let has_lower = [
                                (x.wrapping_sub(1), y),
                                (x + 1, y),
                                (x, y.wrapping_sub(1)),
                                (x, y + 1),
                            ]
                            .into_iter()
                            .any(|(nx, ny)| {
                                nx < w && ny < h && world.tiles[ny * w + nx].elevation < t.elevation
                            });
                            if has_lower {
                                world.tiles[idx].water_depth = world.tiles[idx]
                                    .water_depth
                                    .saturating_add(source_inflow)
                                    .min(source_cap);
                            }
                        }

                        if rain > 0 {
                            if matches!(world.tiles[idx].kind, TileKind::Water | TileKind::Bridge) {
                                if world.tiles[idx].elevation > 0 {
                                    world.tiles[idx].water_depth =
                                        world.tiles[idx].water_depth.saturating_add(rain);
                                }
                            } else if no_active_water && world.tiles[idx].elevation <= 1 {
                                world.tiles[idx].water_depth =
                                    world.tiles[idx].water_depth.saturating_add(rain);
                            } else if net_rain_surplus > 0 && world.tiles[idx].water_depth > 0 {
                                world.tiles[idx].water_depth =
                                    world.tiles[idx].water_depth.saturating_add(net_rain_surplus);
                            }
                        }

                        let tile = &mut world.tiles[idx];
                        let (base_absorb, cap): (u16, u8) = match tile.kind {
                            TileKind::Water | TileKind::Bridge => {
                                if tile.elevation == 0 {
                                    tile.water_depth = 0;
                                }
                                tile.soil_moisture = 0;
                                (0, 0)
                            }
                            TileKind::Park => (4, 45),
                            TileKind::Empty => (3, 30),
                            _ => (0, 0),
                        };
                        if !matches!(tile.kind, TileKind::Water | TileKind::Bridge) {
                            let max_absorb = if frozen { base_absorb / 2 } else { base_absorb };
                            let remaining_cap = cap.saturating_sub(tile.soil_moisture) as u16;
                            let absorbed = tile.water_depth.min(max_absorb).min(remaining_cap);
                            tile.water_depth = tile
                                .water_depth
                                .saturating_sub(absorbed)
                                .saturating_sub(evap);
                            tile.soil_moisture =
                                tile.soil_moisture.saturating_add(absorbed as u8).min(100);
                        }
                    }
                    next_depth[idx] = world.tiles[idx].water_depth;
                }
            }
        }
    }

    // Pass 2: Downhill flow on active chunks (may spill into halo chunks)
    for cy in 0..ch {
        let y0 = cy * CHUNK_SIZE;
        let y1 = (y0 + CHUNK_SIZE).min(h);
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if !world.active_hydro_chunks[ci] {
                continue;
            }
            let x0 = cx * CHUNK_SIZE;
            let x1 = (x0 + CHUNK_SIZE).min(w);

            for y in y0..y1 {
                for x in x0..x1 {
                    let idx = y * w + x;
                    if world.tiles[idx].kind == TileKind::HydroDam {
                        continue;
                    }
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
                            if nt.kind == TileKind::HydroDam {
                                continue;
                            }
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
        }
    }

    // Pass 3: HydroDam controlled release & building-level power head computation
    for b in &mut world.buildings {
        if b.kind != TileKind::HydroDam {
            b.hydro_output = 0;
            continue;
        }
        let mut up_neighbors: Vec<usize> = Vec::new();
        let mut down_neighbors: Vec<usize> = Vec::new();

        for dy in 0..(b.h as usize) {
            for dx in 0..(b.w as usize) {
                let x = b.x + dx;
                let y = b.y + dy;
                let dam_elev = world.tiles[y * w + x].elevation;
                for (nx, ny) in [
                    (x.wrapping_sub(1), y),
                    (x + 1, y),
                    (x, y.wrapping_sub(1)),
                    (x, y + 1),
                ] {
                    if nx < w && ny < h {
                        let ni = ny * w + nx;
                        let nt = world.tiles[ni];
                        if nt.building_id == Some(b.id) || nt.kind == TileKind::HydroDam {
                            continue;
                        }
                        if nt.elevation >= dam_elev {
                            if !up_neighbors.contains(&ni) {
                                up_neighbors.push(ni);
                            }
                        } else if !down_neighbors.contains(&ni) {
                            down_neighbors.push(ni);
                        }
                    }
                }
            }
        }

        if up_neighbors.is_empty() || down_neighbors.is_empty() {
            b.hydro_output = 0;
            continue;
        }

        let mut reservoir: u32 = 0;
        let mut max_up_h: u16 = 0;
        for &ui in &up_neighbors {
            let d = next_depth[ui];
            reservoir = reservoir.saturating_add(d as u32);
            let uh = (world.tiles[ui].elevation as u16) * 10 + d;
            if uh > max_up_h {
                max_up_h = uh;
            }
        }

        let mut min_down_h: u16 = u16::MAX;
        for &di in &down_neighbors {
            let dh = (world.tiles[di].elevation as u16) * 10 + next_depth[di];
            if dh < min_down_h {
                min_down_h = dh;
            }
        }

        let dam_length = b.w.max(b.h) as u32;
        let base_rel = (DAM_BASE_RELEASE as u32) * dam_length;
        let spill_thresh = (DAM_SPILLWAY_THRESHOLD as u32) * (up_neighbors.len() as u32);
        let release: u32 = if reservoir >= spill_thresh {
            base_rel.saturating_add(reservoir - spill_thresh)
        } else {
            reservoir.min(base_rel)
        };

        let mut remaining = release;
        for &ui in &up_neighbors {
            if remaining == 0 {
                break;
            }
            let take = (remaining.min(next_depth[ui] as u32)) as u16;
            next_depth[ui] -= take;
            remaining -= take as u32;
        }
        let actual_release = release - remaining;

        if actual_release > 0 {
            let dc = down_neighbors.len() as u32;
            let share = (actual_release / dc) as u16;
            let rem = (actual_release % dc) as u16;
            for (k, &di) in down_neighbors.iter().enumerate() {
                let add = share.saturating_add(if k == 0 { rem } else { 0 });
                next_depth[di] = next_depth[di].saturating_add(add);
            }
        }

        for &ui in &up_neighbors {
            if next_depth[ui] > DAM_RESERVOIR_CAP {
                let overflow = next_depth[ui] - DAM_RESERVOIR_CAP;
                next_depth[ui] = DAM_RESERVOIR_CAP;
                next_depth[down_neighbors[0]] =
                    next_depth[down_neighbors[0]].saturating_add(overflow);
            }
        }

        let dam_head = max_up_h.saturating_sub(min_down_h) as u32;
        b.hydro_output = if actual_release > 0 && dam_head > 0 {
            (dam_length * dam_head * 4).clamp(50, 20_000)
        } else {
            0
        };
    }

    // Pass 4: Write back depths, subsurface drying, and update active_hydro_chunks
    let dry: u8 = if world.temperature >= 30 { 2 } else { 1 };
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
            let mut still_active = false;

            for y in y0..y1 {
                for x in x0..x1 {
                    let i = y * w + x;
                    let kind = world.tiles[i].kind;
                    let elev = world.tiles[i].elevation;
                    let is_border = x == 0 || x == w - 1 || y == 0 || y == h - 1;
                    if matches!(kind, TileKind::Water | TileKind::Bridge) {
                        let has_lower = is_border
                            && [
                                (x.wrapping_sub(1), y),
                                (x + 1, y),
                                (x, y.wrapping_sub(1)),
                                (x, y + 1),
                            ]
                            .into_iter()
                            .any(|(nx, ny)| {
                                nx < w && ny < h && world.tiles[ny * w + nx].elevation < elev
                            });
                        let is_sink = elev == 0 || (is_border && !has_lower);
                        world.tiles[i].water_depth = if is_sink { 0 } else { next_depth[i] };
                        world.tiles[i].soil_moisture = 0;
                        if (is_border && elev > 0 && has_lower) || world.tiles[i].water_depth > 0 {
                            still_active = true;
                        }
                    } else {
                        world.tiles[i].water_depth = next_depth[i];
                        if world.tiles[i].water_depth == 0 && world.tiles[i].soil_moisture > 0 {
                            world.tiles[i].soil_moisture =
                                world.tiles[i].soil_moisture.saturating_sub(dry);
                        }
                        if world.tiles[i].water_depth > 0
                            || world.tiles[i].soil_moisture > 0
                            || kind == TileKind::HydroDam
                        {
                            still_active = true;
                        }
                    }
                }
            }
            world.active_hydro_chunks[ci] = still_active;
        }
    }

    world.scratch.next_depth = next_depth;
    world.scratch.next_active_chunks = proc_chunks;
}
