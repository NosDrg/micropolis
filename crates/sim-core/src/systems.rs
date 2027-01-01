use rand::Rng;

use crate::building::Building;
use crate::tile::{TileKind, FLAG_POWER_LINE, FLAG_WATER_PIPE};
use crate::world::World;

pub const PLANT_CAPACITY: u32 = 20_000;
pub const MIN_VOLTAGE: u8 = 60;
pub const DROP_LINE: u8 = 2;
pub const DROP_ZONE: u8 = 4;
pub const PUMP_PRESSURE: u8 = 100;
pub const MIN_PRESSURE: u8 = 20;
pub const PUMP_CAPACITY: usize = 4_000;
pub const FRICTION_FLAT: u8 = 2;
pub const FRICTION_DOWN: u8 = 1;
pub const UPHILL_PENALTY: u8 = 6;
pub const WATER_TOWER_RADIUS: usize = 16;
pub const POLLUTION_RADIUS: i32 = 4;
pub const BASE_LAND_VALUE: u8 = 50;
pub const ZONE_GROWTH_INTERVAL: u64 = 5;
pub const ECONOMY_INTERVAL: u64 = 10;
pub const SCHOOL_RADIUS: usize = 24;
pub const HOSPITAL_BASE_RADIUS: usize = 16;
pub const BASE_HOUSING_COST: u32 = 50;
pub const LAND_PREMIUM_SCALE: u32 = 120;
pub const MAX_WASTE_BACKLOG: u32 = 100_000;

#[inline]
pub fn hospital_radius(b: &Building) -> usize {
    HOSPITAL_BASE_RADIUS + ((b.w.max(b.h) as usize) / 2) + (b.floors as usize) * 4
}

#[inline]
pub fn substation_radius(b: &Building) -> usize {
    10 + (b.w.max(b.h) as usize)
}

pub fn is_zone_r_covered_by_hospital(world: &World, rb: &Building) -> bool {
    let rcx = rb.x + (rb.w as usize) / 2;
    let rcy = rb.y + (rb.h as usize) / 2;
    world.buildings.iter().any(|hb| {
        if hb.kind != TileKind::Hospital || !hb.powered || !hb.watered || hb.damage >= 100 {
            return false;
        }
        let hcx = hb.x + (hb.w as usize) / 2;
        let hcy = hb.y + (hb.h as usize) / 2;
        let rad = (hospital_radius(hb) * hb.effective_ratio() as usize) / 100;
        rcx.abs_diff(hcx) + rcy.abs_diff(hcy) <= rad
    })
}

fn neighbors(w: usize, h: usize, x: usize, y: usize) -> impl Iterator<Item = (usize, usize)> {
    [
        (x.wrapping_sub(1), y),
        (x + 1, y),
        (x, y.wrapping_sub(1)),
        (x, y + 1),
    ]
    .into_iter()
    .filter(move |&(nx, ny)| nx < w && ny < h)
}

fn is_power_conductive(kind: TileKind) -> bool {
    matches!(
        kind,
        TileKind::PowerPlant
            | TileKind::HydroDam
            | TileKind::PowerLine
            | TileKind::Substation
            | TileKind::WaterPump
            | TileKind::WaterTower
            | TileKind::ZoneR
            | TileKind::ZoneC
            | TileKind::ZoneI
            | TileKind::FireStation
            | TileKind::School
            | TileKind::Hospital
            | TileKind::GarbageFacility
    )
}

fn is_water_conductive(kind: TileKind) -> bool {
    matches!(
        kind,
        TileKind::WaterPump
            | TileKind::WaterTower
            | TileKind::WaterPipe
            | TileKind::FireHydrant
            | TileKind::Road
            | TileKind::Avenue
            | TileKind::Highway
            | TileKind::Bridge
            | TileKind::ZoneR
            | TileKind::ZoneC
            | TileKind::ZoneI
            | TileKind::FireStation
            | TileKind::School
            | TileKind::Hospital
    )
}

fn is_power_conductive_tile(t: &crate::tile::Tile) -> bool {
    is_power_conductive(t.kind) || t.has_power_line || (t.utility_flags & FLAG_POWER_LINE != 0)
}

fn is_water_conductive_tile(t: &crate::tile::Tile) -> bool {
    is_water_conductive(t.kind) || t.has_water_pipe || (t.utility_flags & FLAG_WATER_PIPE != 0)
}

fn consumer_tier(kind: TileKind) -> u8 {
    match kind {
        TileKind::WaterPump
        | TileKind::WaterTower
        | TileKind::FireStation
        | TileKind::School
        | TileKind::Hospital
        | TileKind::GarbageFacility => 1,
        TileKind::ZoneR => 2,
        TileKind::ZoneC | TileKind::ZoneI => 3,
        _ => 0,
    }
}

pub fn building_power_demand(b: &Building, temperature: i8) -> u32 {
    let area = b.area();
    let floors = b.floors as u32;
    let hvac = if temperature >= 32 || temperature <= 5 {
        area * floors
    } else {
        0
    };
    let high_rise = if b.floors > 5 {
        area * ((b.floors - 5) as u32) * 2
    } else {
        0
    };
    match b.kind {
        TileKind::WaterPump => area * 4,
        TileKind::WaterTower | TileKind::GarbageFacility => area * 2,
        TileKind::FireStation | TileKind::School => area * floors * 2,
        TileKind::Hospital => area * floors * 3,
        TileKind::ZoneR | TileKind::ZoneC => area * floors + hvac + high_rise,
        TileKind::ZoneI => area * floors * 2 + high_rise,
        _ => 0,
    }
}

fn is_building_unflooded_and_unburned(world: &World, b: &Building, flood_thresh: u16) -> bool {
    let w = world.width;
    let mut depth_sum: u32 = 0;
    for dy in 0..(b.h as usize) {
        for dx in 0..(b.w as usize) {
            let t = world.tiles[(b.y + dy) * w + (b.x + dx)];
            if t.fire_intensity >= crate::fire::POWER_FIRE_THRESHOLD {
                return false;
            }
            depth_sum += t.water_depth as u32;
        }
    }
    (depth_sum / b.area().max(1)) < (flood_thresh as u32)
}

pub fn update_power(world: &mut World) {
    let hvac_active = world.temperature >= 32 || world.temperature <= 5;
    let mut plant_active = vec![false; world.buildings.len()];
    let mut active_sources: Vec<usize> = Vec::new();
    let mut hydro_total: u32 = 0;
    let mut active_plants_hash: u64 = 0xcbf29ce484222325;
    let mut total_demand: u64 = 0;

    for (i, b) in world.buildings.iter().enumerate() {
        total_demand = total_demand.saturating_add(building_power_demand(b, world.temperature) as u64);
        if b.kind == TileKind::PowerPlant {
            if is_building_unflooded_and_unburned(world, b, crate::hydrology::POWER_FLOOD_THRESHOLD)
            {
                plant_active[i] = true;
                active_sources.push(i);
                active_plants_hash = (active_plants_hash ^ (b.id as u64)).wrapping_mul(0x100000001b3);
            }
        } else if b.kind == TileKind::HydroDam {
            if b.hydro_output > 0 && is_building_unflooded_and_unburned(world, b, u16::MAX) {
                plant_active[i] = true;
                active_sources.push(i);
                hydro_total = hydro_total.saturating_add(b.hydro_output);
                active_plants_hash = (active_plants_hash ^ ((b.id as u64) << 32 | b.hydro_output as u64))
                    .wrapping_mul(0x100000001b3);
            }
        }
    }

    if world.scratch.cached_power_valid
        && world.scratch.cached_power_version == world.power_version
        && world.scratch.cached_hydro_total == hydro_total
        && world.scratch.cached_active_plants_hash == active_plants_hash
        && world.scratch.cached_hvac_active == hvac_active
        && world.scratch.cached_total_demand == total_demand
    {
        return;
    }

    if !world.scratch.power_dirty_initialized {
        for tile in &mut world.tiles {
            tile.powered = false;
            tile.voltage = 0;
        }
        world.scratch.dirty_power_tiles.clear();
        world.scratch.power_dirty_initialized = true;
    } else {
        let mut dirty = std::mem::take(&mut world.scratch.dirty_power_tiles);
        for idx in dirty.drain(..) {
            world.tiles[idx].powered = false;
            world.tiles[idx].voltage = 0;
        }
        world.scratch.dirty_power_tiles = dirty;
    }
    for b in &mut world.buildings {
        b.powered = false;
        b.power_ratio = 0;
    }

    let (w, h) = (world.width, world.height);
    let n = w * h;
    let mut power_seen = std::mem::take(&mut world.scratch.power_seen);
    if power_seen.len() != n {
        power_seen.resize(n, 0);
    }
    world.scratch.power_stamp = world.scratch.power_stamp.wrapping_add(1);
    if world.scratch.power_stamp == 0 {
        power_seen.fill(0);
        world.scratch.power_stamp = 1;
    }
    let stamp = world.scratch.power_stamp;

    let mut dial_finalized = std::mem::take(&mut world.scratch.dial_finalized);
    if dial_finalized.len() != n {
        dial_finalized.resize(n, 0);
    }
    let mut power_buckets = std::mem::take(&mut world.scratch.power_buckets);
    if power_buckets.len() != 101 {
        power_buckets.resize_with(101, Vec::new);
    }

    let mut best_voltage = std::mem::take(&mut world.scratch.best_voltage);
    if best_voltage.len() != n {
        best_voltage.resize(n, 0);
    }
    let mut source_plant = std::mem::take(&mut world.scratch.source_plant);
    if source_plant.len() != n {
        source_plant.resize(n, None);
    }
    let mut comp_tiles = std::mem::take(&mut world.scratch.comp_tiles);
    let mut queue = std::mem::take(&mut world.scratch.queue);
    let mut dirty_power_tiles = std::mem::take(&mut world.scratch.dirty_power_tiles);

    // Map building_id -> index in world.buildings for O(1) lookup
    let max_id = world.buildings.iter().map(|b| b.id).max().unwrap_or(0) as usize;
    let mut id_to_bidx = vec![usize::MAX; max_id + 1];
    for (i, b) in world.buildings.iter().enumerate() {
        id_to_bidx[b.id as usize] = i;
    }

    for &src_bidx in &active_sources {
        let src_b = &world.buildings[src_bidx];
        let start = src_b.y * w + src_b.x;
        if power_seen[start] == stamp {
            continue;
        }

        comp_tiles.clear();
        queue.clear();
        power_seen[start] = stamp;
        queue.push_back(start);

        let mut comp_buildings: Vec<usize> = Vec::new();
        let mut plants: Vec<usize> = Vec::new(); // indices into world.buildings

        while let Some(idx) = queue.pop_front() {
            comp_tiles.push(idx);
            if let Some(bid) = world.tiles[idx].building_id {
                let bidx = id_to_bidx[bid as usize];
                if bidx != usize::MAX && !comp_buildings.contains(&bidx) {
                    comp_buildings.push(bidx);
                    if plant_active[bidx] {
                        plants.push(bidx);
                    }
                }
            }
            let (x, y) = (idx % w, idx / w);
            for (nx, ny) in neighbors(w, h, x, y) {
                let ni = ny * w + nx;
                if power_seen[ni] != stamp && is_power_conductive_tile(&world.tiles[ni]) {
                    power_seen[ni] = stamp;
                    queue.push_back(ni);
                }
            }
        }

        if plants.is_empty() {
            continue;
        }
        plants.sort_unstable();

        for &idx in &comp_tiles {
            best_voltage[idx] = 0;
            source_plant[idx] = None;
        }

        for b in power_buckets.iter_mut().skip(MIN_VOLTAGE as usize) {
            b.clear();
        }
        world.scratch.dial_stamp = world.scratch.dial_stamp.wrapping_add(1);
        if world.scratch.dial_stamp == 0 {
            dial_finalized.fill(0);
            world.scratch.dial_stamp = 1;
        }
        let d_stamp = world.scratch.dial_stamp;

        let mut total_supply: u64 = 0;
        for (slot, &bidx) in plants.iter().enumerate() {
            let b = &world.buildings[bidx];
            let cap = if b.kind == TileKind::HydroDam {
                b.scale_by_health(b.hydro_output)
            } else {
                b.scale_by_health(PLANT_CAPACITY)
            };
            total_supply = total_supply.saturating_add(cap as u64);
            for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    let p_idx = (b.y + dy) * w + (b.x + dx);
                    best_voltage[p_idx] = 100;
                    source_plant[p_idx] = Some(slot);
                    power_buckets[100].push((p_idx, slot));
                }
            }
        }

        for v in (MIN_VOLTAGE as usize..=100).rev() {
            let mut cur = 0usize;
            while cur < power_buckets[v].len() {
                let (tile_idx, plant_slot) = power_buckets[v][cur];
                cur += 1;
                if dial_finalized[tile_idx] == d_stamp
                    || best_voltage[tile_idx] != v as u8
                    || source_plant[tile_idx] != Some(plant_slot)
                {
                    continue;
                }
                dial_finalized[tile_idx] = d_stamp;

                let cur_bid = world.tiles[tile_idx].building_id;
                let (x, y) = (tile_idx % w, tile_idx / w);
                for (nx, ny) in neighbors(w, h, x, y) {
                    let ni = ny * w + nx;
                    let nt = world.tiles[ni];
                    if !is_power_conductive_tile(&nt) {
                        continue;
                    }
                    let drop = if cur_bid.is_some() && cur_bid == nt.building_id {
                        0
                    } else if nt.has_power_line || (nt.utility_flags & FLAG_POWER_LINE != 0) {
                        DROP_LINE
                    } else {
                        match nt.kind {
                            TileKind::PowerLine
                            | TileKind::Substation
                            | TileKind::PowerPlant
                            | TileKind::HydroDam => DROP_LINE,
                            _ => DROP_ZONE,
                        }
                    };
                    let mut nv = (v as u8).saturating_sub(drop);
                    // Substation boosts live voltage back up to its health-scaled 100
                    if nt.kind == TileKind::Substation {
                        if let Some(sbid) = nt.building_id {
                            let sbidx = id_to_bidx[sbid as usize];
                            if sbidx != usize::MAX {
                                let boosted = world.buildings[sbidx].scale_by_health(100) as u8;
                                if boosted > nv {
                                    nv = boosted;
                                }
                            }
                        }
                    }
                    if nv < MIN_VOLTAGE {
                        continue;
                    }
                    let better = nv > best_voltage[ni]
                        || (nv == best_voltage[ni]
                            && source_plant[ni].is_none_or(|s| plant_slot < s));
                    if better {
                        best_voltage[ni] = nv;
                        source_plant[ni] = Some(plant_slot);
                        power_buckets[nv as usize].push((ni, plant_slot));
                    }
                }
            }
        }

        // Compute per-tier load for partial degradation (Tier 1 > Tier 2 > Tier 3)
        let mut tier_loads = [0u64; 4];
        for &bidx in &comp_buildings {
            let b = &world.buildings[bidx];
            let tier = consumer_tier(b.kind) as usize;
            if tier == 0 {
                continue;
            }
            let demand = building_power_demand(b, world.temperature);
            if demand == 0 {
                continue;
            }
            let mut best_v = 0u8;
            for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    let v = best_voltage[(b.y + dy) * w + (b.x + dx)];
                    if v > best_v {
                        best_v = v;
                    }
                }
            }
            if best_v >= MIN_VOLTAGE {
                tier_loads[tier] =
                    tier_loads[tier].saturating_add((demand as u64) * 100 / (best_v as u64));
            }
        }

        let mut tier_ratios = [100u8; 4];
        let mut rem_supply = total_supply;
        for tier in 1..=3 {
            let load = tier_loads[tier];
            if load == 0 || rem_supply >= load {
                tier_ratios[tier] = 100;
                rem_supply = rem_supply.saturating_sub(load);
            } else {
                tier_ratios[tier] = ((rem_supply * 100) / load).min(100) as u8;
                rem_supply = 0;
            }
        }

        for &idx in &comp_tiles {
            let v = best_voltage[idx];
            let tier = consumer_tier(world.tiles[idx].kind) as usize;
            let ratio = if v >= MIN_VOLTAGE { tier_ratios[tier] } else { 0 };
            world.tiles[idx].voltage = if ratio > 0 { v } else { 0 };
            world.tiles[idx].powered = ratio >= 50;
            if v > 0 {
                dirty_power_tiles.push(idx);
            }
        }
        for &bidx in &comp_buildings {
            let b = &mut world.buildings[bidx];
            let mut best_v = 0u8;
            for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    let v = best_voltage[(b.y + dy) * w + (b.x + dx)];
                    if v > best_v {
                        best_v = v;
                    }
                }
            }
            let tier = consumer_tier(b.kind) as usize;
            b.power_ratio = if best_v >= MIN_VOLTAGE {
                tier_ratios[tier]
            } else {
                0
            };
            b.powered = b.power_ratio >= 50;
        }

        // Powered Substations distribute power wirelessly to buildings within substation_radius
        let mut active_subs: Vec<(usize, usize, usize, usize, usize, u8)> = Vec::new();
        for &bidx in &comp_buildings {
            let b = &world.buildings[bidx];
            if b.kind == TileKind::Substation && b.powered && b.damage < 100 {
                let rad = (substation_radius(b) * b.effective_ratio() as usize) / 100;
                active_subs.push((b.x, b.y, b.w as usize, b.h as usize, rad, b.power_ratio));
            }
        }
        if !active_subs.is_empty() {
            for b in &mut world.buildings {
                if b.power_ratio >= 100 || !is_power_conductive(b.kind) {
                    continue;
                }
                let bx0 = b.x;
                let by0 = b.y;
                let bx1 = b.x + (b.w as usize);
                let by1 = b.y + (b.h as usize);
                for &(sx0, sy0, sw, sh, rad, sub_ratio) in &active_subs {
                    let sx1 = sx0 + sw;
                    let sy1 = sy0 + sh;
                    let dx = if bx1 < sx0 {
                        sx0 - bx1
                    } else if sx1 < bx0 {
                        bx0 - sx1
                    } else {
                        0
                    };
                    let dy = if by1 < sy0 {
                        sy0 - by1
                    } else if sy1 < by0 {
                        by0 - sy1
                    } else {
                        0
                    };
                    if dx + dy <= rad {
                        let tier = consumer_tier(b.kind) as usize;
                        let delivered = tier_ratios[tier].min(sub_ratio);
                        if delivered > b.power_ratio {
                            b.power_ratio = delivered;
                            b.powered = b.power_ratio >= 50;
                            for ty in by0..by1 {
                                for tx in bx0..bx1 {
                                    let ti = ty * w + tx;
                                    world.tiles[ti].voltage = 100;
                                    world.tiles[ti].powered = b.powered;
                                    dirty_power_tiles.push(ti);
                                }
                            }
                        }
                        break;
                    }
                }
            }
        }
    }

    // 2-tile Chebyshev utility pickup margin around energized power conductors (for consumer buildings only)
    for b in &mut world.buildings {
        if b.power_ratio > 0 || consumer_tier(b.kind) == 0 {
            continue;
        }
        let x0 = b.x.saturating_sub(2);
        let y0 = b.y.saturating_sub(2);
        let x1 = (b.x + (b.w as usize) + 2).min(w);
        let y1 = (b.y + (b.h as usize) + 2).min(h);
        let mut best_v = 0u8;
        for ty in y0..y1 {
            for tx in x0..x1 {
                let t = world.tiles[ty * w + tx];
                if t.powered && t.voltage >= MIN_VOLTAGE && is_power_conductive_tile(&t) {
                    if t.voltage > best_v {
                        best_v = t.voltage;
                    }
                }
            }
        }
        if best_v >= MIN_VOLTAGE {
            b.power_ratio = 100;
            b.powered = true;
            for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    let ti = (b.y + dy) * w + (b.x + dx);
                    world.tiles[ti].voltage = best_v;
                    world.tiles[ti].powered = true;
                    dirty_power_tiles.push(ti);
                }
            }
        }
    }

    world.scratch.power_seen = power_seen;
    world.scratch.dial_finalized = dial_finalized;
    world.scratch.power_buckets = power_buckets;
    world.scratch.best_voltage = best_voltage;
    world.scratch.source_plant = source_plant;
    world.scratch.comp_tiles = comp_tiles;
    world.scratch.queue = queue;
    world.scratch.dirty_power_tiles = dirty_power_tiles;
    world.scratch.cached_power_valid = true;
    world.scratch.cached_power_version = world.power_version;
    world.scratch.cached_hydro_total = hydro_total;
    world.scratch.cached_active_plants_hash = active_plants_hash;
    world.scratch.cached_hvac_active = hvac_active;
    world.scratch.cached_total_demand = total_demand;
}

pub fn update_water(world: &mut World) {
    let (w, h) = (world.width, world.height);
    let n = w * h;
    let mut active_pumps = std::mem::take(&mut world.scratch.active_pumps);
    active_pumps.clear();
    let mut current_source_sig: u64 = 0xcbf29ce484222325;

    for (bidx, b) in world.buildings.iter().enumerate() {
        if b.kind == TileKind::WaterPump {
            let mut adj_water = false;
            if b.powered {
                // Check within a 2-tile margin around the pump footprint for Water
                let x0 = b.x.saturating_sub(2);
                let y0 = b.y.saturating_sub(2);
                let x1 = (b.x + (b.w as usize) + 2).min(w);
                let y1 = (b.y + (b.h as usize) + 2).min(h);
                'water: for y in y0..y1 {
                    for x in x0..x1 {
                        if world.tiles[y * w + x].kind == TileKind::Water {
                            adj_water = true;
                            break 'water;
                        }
                    }
                }
                if adj_water {
                    active_pumps.push(bidx);
                }
            }
            // Hash pump power, damage, and water-access state so any change invalidates cache
            current_source_sig = (current_source_sig
                ^ ((b.id as u64) << 20
                    | (adj_water as u64) << 16
                    | (b.power_ratio as u64) << 8
                    | (b.damage as u64)))
                .wrapping_mul(0x100000001b3);
        } else if b.kind == TileKind::WaterTower {
            current_source_sig = (current_source_sig
                ^ ((b.id as u64) << 24
                    | (b.power_ratio as u64) << 16
                    | (b.water_storage as u64) << 8
                    | (b.damage as u64)))
                .wrapping_mul(0x100000001b3);
        }
    }

    if world.scratch.cached_water_valid
        && world.scratch.cached_water_version == world.water_version
        && world.scratch.cached_water_source_sig == current_source_sig
    {
        world.scratch.active_pumps = active_pumps;
        return;
    }

    if !world.scratch.water_dirty_initialized {
        for tile in &mut world.tiles {
            tile.watered = false;
            tile.water_pressure = 0;
        }
        world.scratch.dirty_water_tiles.clear();
        world.scratch.water_dirty_initialized = true;
    } else {
        let mut dirty = std::mem::take(&mut world.scratch.dirty_water_tiles);
        for idx in dirty.drain(..) {
            world.tiles[idx].watered = false;
            world.tiles[idx].water_pressure = 0;
        }
        world.scratch.dirty_water_tiles = dirty;
    }
    for b in &mut world.buildings {
        b.watered = false;
        b.water_ratio = 0;
    }

    if active_pumps.is_empty() {
        world.scratch.active_pumps = active_pumps;
        world.scratch.cached_water_valid = true;
        world.scratch.cached_water_version = world.water_version;
        world.scratch.cached_water_source_sig = current_source_sig;
        return;
    }

    let mut water_seen = std::mem::take(&mut world.scratch.water_seen);
    if water_seen.len() != n {
        water_seen.resize(n, 0);
    }
    world.scratch.water_stamp = world.scratch.water_stamp.wrapping_add(1);
    if world.scratch.water_stamp == 0 {
        water_seen.fill(0);
        world.scratch.water_stamp = 1;
    }
    let stamp = world.scratch.water_stamp;
    let mut dirty_water_tiles = std::mem::take(&mut world.scratch.dirty_water_tiles);

    let mut water_buckets = std::mem::take(&mut world.scratch.water_buckets);
    if water_buckets.len() != 101 {
        water_buckets.resize_with(101, Vec::new);
    }
    for b in water_buckets.iter_mut().skip(12) {
        b.clear();
    }

    let mut served = vec![0usize; active_pumps.len()];
    let pump_caps: Vec<usize> = active_pumps
        .iter()
        .map(|&bidx| world.buildings[bidx].scale_by_health(PUMP_CAPACITY as u32) as usize)
        .collect();

    for (slot, &bidx) in active_pumps.iter().enumerate() {
        let b = &world.buildings[bidx];
        for dy in 0..(b.h as usize) {
            for dx in 0..(b.w as usize) {
                let p_idx = (b.y + dy) * w + (b.x + dx);
                water_buckets[PUMP_PRESSURE as usize].push((p_idx, slot));
            }
        }
    }

    for p in (12..=PUMP_PRESSURE as usize).rev() {
        let mut cur = 0usize;
        while cur < water_buckets[p].len() {
            let (tile_idx, pump_slot) = water_buckets[p][cur];
            cur += 1;
            if water_seen[tile_idx] == stamp || served[pump_slot] >= pump_caps[pump_slot] {
                continue;
            }
            water_seen[tile_idx] = stamp;
            dirty_water_tiles.push(tile_idx);
            served[pump_slot] += 1;
            let pressure = p as u8;
            world.tiles[tile_idx].water_pressure = pressure;
            world.tiles[tile_idx].watered = pressure >= MIN_PRESSURE;

            if served[pump_slot] >= pump_caps[pump_slot] {
                continue;
            }

            let u_elev = world.tiles[tile_idx].elevation;
            let u_bid = world.tiles[tile_idx].building_id;
            let (x, y) = (tile_idx % w, tile_idx / w);
            for (nx, ny) in neighbors(w, h, x, y) {
                let ni = ny * w + nx;
                if water_seen[ni] == stamp || !is_water_conductive_tile(&world.tiles[ni]) {
                    continue;
                }
                let nt_kind = world.tiles[ni].kind;
                let is_pipe = nt_kind == TileKind::WaterPipe
                    || world.tiles[ni].has_water_pipe
                    || (world.tiles[ni].utility_flags & FLAG_WATER_PIPE != 0);
                let drop = if u_bid.is_some() && u_bid == world.tiles[ni].building_id {
                    0
                } else {
                    let v_elev = world.tiles[ni].elevation;
                    if is_pipe {
                        if v_elev > u_elev {
                            1u8.saturating_add((v_elev - u_elev).saturating_mul(4))
                        } else if v_elev == u_elev {
                            1
                        } else {
                            0
                        }
                    } else if v_elev > u_elev {
                        FRICTION_FLAT
                            .saturating_add((v_elev - u_elev).saturating_mul(UPHILL_PENALTY))
                    } else if v_elev == u_elev {
                        FRICTION_FLAT
                    } else {
                        FRICTION_DOWN
                    }
                };
                let next_p = pressure.saturating_sub(drop);
                if next_p >= 12 {
                    water_buckets[next_p as usize].push((ni, pump_slot));
                }
            }
        }
    }

    // Building-level water check using min_water_pressure = 10 + floors * 2 with 2-tile pickup margin
    for b in &mut world.buildings {
        let req = b.min_water_pressure();
        let x0 = b.x.saturating_sub(2);
        let y0 = b.y.saturating_sub(2);
        let x1 = (b.x + (b.w as usize) + 2).min(w);
        let y1 = (b.y + (b.h as usize) + 2).min(h);
        let mut max_p = 0u8;
        for ty in y0..y1 {
            for tx in x0..x1 {
                let t = world.tiles[ty * w + tx];
                if t.water_pressure > max_p && is_water_conductive_tile(&t) {
                    max_p = t.water_pressure;
                }
            }
        }
        b.water_ratio = if max_p >= req {
            100
        } else if max_p > 0 {
            ((max_p as u32 * 100) / (req.max(1) as u32)).min(99) as u8
        } else {
            0
        };
        b.watered = b.water_ratio >= 50;
        for dy in 0..(b.h as usize) {
            for dx in 0..(b.w as usize) {
                let ti = (b.y + dy) * w + (b.x + dx);
                world.tiles[ti].watered = b.watered;
                if b.watered && water_seen[ti] != stamp {
                    water_seen[ti] = stamp;
                    dirty_water_tiles.push(ti);
                }
            }
        }
    }

    // Active pressurized WaterTowers boost water delivery within WATER_TOWER_RADIUS
    let mut active_towers: Vec<(usize, usize, usize, usize, u8)> = Vec::new();
    for b in &world.buildings {
        if b.kind == TileKind::WaterTower && b.powered && b.watered && b.damage < 100 {
            let ratio = b.scale_by_health(b.water_ratio as u32).min(100) as u8;
            active_towers.push((b.x, b.y, b.w as usize, b.h as usize, ratio));
        }
    }
    if !active_towers.is_empty() {
        for b in &mut world.buildings {
            if b.water_ratio >= 100 || !is_water_conductive(b.kind) {
                continue;
            }
            let bx0 = b.x;
            let by0 = b.y;
            let bx1 = b.x + (b.w as usize);
            let by1 = b.y + (b.h as usize);
            for &(tx0, ty0, tw, th, tratio) in &active_towers {
                let tx1 = tx0 + tw;
                let ty1 = ty0 + th;
                let dx = if bx1 < tx0 {
                    tx0 - bx1
                } else if tx1 < bx0 {
                    bx0 - tx1
                } else {
                    0
                };
                let dy = if by1 < ty0 {
                    ty0 - by1
                } else if ty1 < by0 {
                    by0 - ty1
                } else {
                    0
                };
                if dx + dy <= WATER_TOWER_RADIUS && tratio > b.water_ratio {
                    b.water_ratio = tratio;
                    b.watered = b.water_ratio >= 50;
                    for ty in by0..by1 {
                        for tx in bx0..bx1 {
                            let ti = ty * w + tx;
                            world.tiles[ti].watered = b.watered;
                            if world.tiles[ti].water_pressure < 60 {
                                world.tiles[ti].water_pressure = 60;
                            }
                            if water_seen[ti] != stamp {
                                water_seen[ti] = stamp;
                                dirty_water_tiles.push(ti);
                            }
                        }
                    }
                    break;
                }
            }
        }
    }

    world.scratch.active_pumps = active_pumps;
    world.scratch.water_seen = water_seen;
    world.scratch.water_buckets = water_buckets;
    world.scratch.dirty_water_tiles = dirty_water_tiles;
    world.scratch.cached_water_valid = true;
    world.scratch.cached_water_version = world.water_version;
    world.scratch.cached_water_source_sig = current_source_sig;
}

pub fn update_environment(world: &mut World) {
    let (w, h) = (world.width, world.height);
    let (cw, ch) = (world.coarse.width, world.coarse.height);
    let cn = cw * ch;

    let mut coarse_emit = std::mem::take(&mut world.scratch.coarse_emit);
    coarse_emit.clear();
    coarse_emit.resize(cn, 0);

    // 1. Building emissions (PowerPlant, ZoneI, GarbageFacility) + congested road buildings
    for b in &world.buildings {
        match b.kind {
            TileKind::PowerPlant => {
                let cx = (b.x + (b.w as usize) / 2) / crate::world::CHUNK_SIZE;
                let cy = (b.y + (b.h as usize) / 2) / crate::world::CHUNK_SIZE;
                coarse_emit[cy * cw + cx] = coarse_emit[cy * cw + cx].saturating_add(24);
            }
            TileKind::ZoneI => {
                let cx = (b.x + (b.w as usize) / 2) / crate::world::CHUNK_SIZE;
                let cy = (b.y + (b.h as usize) / 2) / crate::world::CHUNK_SIZE;
                coarse_emit[cy * cw + cx] =
                    coarse_emit[cy * cw + cx].saturating_add(16 + (b.floors as u32) * 2);
            }
            TileKind::GarbageFacility => {
                let cx = (b.x + (b.w as usize) / 2) / crate::world::CHUNK_SIZE;
                let cy = (b.y + (b.h as usize) / 2) / crate::world::CHUNK_SIZE;
                coarse_emit[cy * cw + cx] = coarse_emit[cy * cw + cx].saturating_add(18);
            }
            TileKind::Road | TileKind::Avenue | TileKind::Highway | TileKind::Bridge => {
                for dy in (0..(b.h as usize)).step_by(4) {
                    for dx in (0..(b.w as usize)).step_by(4) {
                        let tx = b.x + dx;
                        let ty = b.y + dy;
                        let t = world.tiles[ty * w + tx];
                        if t.traffic > 15 || t.congestion >= 80 {
                            let ci = world.coarse_idx(tx, ty);
                            coarse_emit[ci] = coarse_emit[ci].saturating_add(6);
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // 2. Burning chunks (only scan active fire chunks)
    for cy in 0..ch {
        for cx in 0..cw {
            let ci = cy * cw + cx;
            if !world.active_fire_chunks[ci] {
                continue;
            }
            let y0 = cy * crate::world::CHUNK_SIZE;
            let y1 = (y0 + crate::world::CHUNK_SIZE).min(h);
            let x0 = cx * crate::world::CHUNK_SIZE;
            let x1 = (x0 + crate::world::CHUNK_SIZE).min(w);
            'fire_check: for y in y0..y1 {
                for x in x0..x1 {
                    if world.tiles[y * w + x].fire_intensity > 0 {
                        coarse_emit[ci] = coarse_emit[ci].saturating_add(24);
                        break 'fire_check;
                    }
                }
            }
        }
    }

    // 3. Wind-skewed emission dispersion + Park absorption + stateful accumulation on CoarseGrid
    let mut diffused_emit = vec![0u32; cn];
    let (wx, wy) = (world.wind.0 as isize, world.wind.1 as isize);
    for sy in 0..ch {
        for sx in 0..cw {
            let base_emit = coarse_emit[sy * cw + sx];
            if base_emit == 0 {
                continue;
            }
            for dy in -3isize..=3 {
                for dx in -3isize..=3 {
                    let dist = dx.abs() + dy.abs();
                    if dist > 3 {
                        continue;
                    }
                    let tx = sx as isize + dx;
                    let ty = sy as isize + dy;
                    if tx < 0 || ty < 0 || (tx as usize) >= cw || (ty as usize) >= ch {
                        continue;
                    }
                    let dot = (dx * wx + dy * wy).clamp(-dist, dist);
                    let eff_dist_2x = (dist * 2 - dot) as u32;
                    if eff_dist_2x <= 4 {
                        let ci = ty as usize * cw + tx as usize;
                        let add = base_emit * (5 - eff_dist_2x) / 5;
                        diffused_emit[ci] = diffused_emit[ci].saturating_add(add);
                    }
                }
            }
        }
    }

    // Mild city-wide pollution pressure when waste_backlog > 0
    if world.waste_backlog > 0 {
        let extra_pol = ((world.waste_backlog / 40).max(1)).min(10);
        for b in &world.buildings {
            if matches!(b.kind, TileKind::ZoneR | TileKind::ZoneC) {
                let ci = world.coarse_idx(b.x + (b.w as usize) / 2, b.y + (b.h as usize) / 2);
                diffused_emit[ci] = diffused_emit[ci].saturating_add(extra_pol);
            }
        }
    }

    // Compute Park absorption + Land value bonuses on CoarseGrid
    let mut coarse_absorb = vec![0u32; cn];
    let mut coarse_water_dist = std::mem::take(&mut world.scratch.coarse_water_dist);
    coarse_water_dist.clear();
    coarse_water_dist.resize(cn, u8::MAX);
    let mut coarse_park_bonus = std::mem::take(&mut world.scratch.coarse_park_bonus);
    coarse_park_bonus.clear();
    coarse_park_bonus.resize(cn, 0);
    let mut coarse_school_bonus = std::mem::take(&mut world.scratch.coarse_school_bonus);
    coarse_school_bonus.clear();
    coarse_school_bonus.resize(cn, 0);

    // Sample water presence per coarse chunk (stride 4 for O(N/16) speed on 1024x1024)
    for cy in 0..ch {
        let y0 = cy * crate::world::CHUNK_SIZE;
        let y1 = (y0 + crate::world::CHUNK_SIZE).min(h);
        for cx in 0..cw {
            let x0 = cx * crate::world::CHUNK_SIZE;
            let x1 = (x0 + crate::world::CHUNK_SIZE).min(w);
            let mut has_water = false;
            'wchk: for y in (y0..y1).step_by(4) {
                for x in (x0..x1).step_by(4) {
                    if world.tiles[y * w + x].kind == TileKind::Water {
                        has_water = true;
                        break 'wchk;
                    }
                }
            }
            if has_water {
                for dy in -2isize..=2 {
                    for dx in -2isize..=2 {
                        let d = (dx.abs() + dy.abs()) as u8;
                        if d > 2 {
                            continue;
                        }
                        let tx = cx as isize + dx;
                        let ty = cy as isize + dy;
                        if tx >= 0 && ty >= 0 && (tx as usize) < cw && (ty as usize) < ch {
                            let ci = ty as usize * cw + tx as usize;
                            let wd = d.max(1);
                            if wd < coarse_water_dist[ci] {
                                coarse_water_dist[ci] = wd;
                            }
                        }
                    }
                }
            }
        }
    }

    for b in &world.buildings {
        match b.kind {
            TileKind::Park => {
                let pcx = (b.x + (b.w as usize) / 2) / crate::world::CHUNK_SIZE;
                let pcy = (b.y + (b.h as usize) / 2) / crate::world::CHUNK_SIZE;
                let rad = (1 + (b.area() / 256).min(3)) as isize;
                for dy in -rad..=rad {
                    for dx in -rad..=rad {
                        let d = dx.abs() + dy.abs();
                        if d > rad {
                            continue;
                        }
                        let tx = pcx as isize + dx;
                        let ty = pcy as isize + dy;
                        if tx >= 0 && ty >= 0 && (tx as usize) < cw && (ty as usize) < ch {
                            let ci = ty as usize * cw + tx as usize;
                            if d <= 1 {
                                let sub = if d == 0 { 12 } else { 6 };
                                coarse_absorb[ci] = coarse_absorb[ci].saturating_add(sub);
                            }
                            coarse_park_bonus[ci] += match d {
                                0 => 20,
                                1 => 12,
                                _ => 6,
                            };
                        }
                    }
                }
            }
            TileKind::GarbageFacility => {
                let gcx = (b.x + (b.w as usize) / 2) / crate::world::CHUNK_SIZE;
                let gcy = (b.y + (b.h as usize) / 2) / crate::world::CHUNK_SIZE;
                for dy in -2isize..=2 {
                    for dx in -2isize..=2 {
                        let d = dx.abs() + dy.abs();
                        if d > 2 {
                            continue;
                        }
                        let tx = gcx as isize + dx;
                        let ty = gcy as isize + dy;
                        if tx >= 0 && ty >= 0 && (tx as usize) < cw && (ty as usize) < ch {
                            let ci = ty as usize * cw + tx as usize;
                            coarse_park_bonus[ci] -= if d <= 1 { 20 } else { 10 };
                        }
                    }
                }
            }
            TileKind::School
                if b.powered
                    && b.watered
                    && is_building_unflooded_and_unburned(
                        world,
                        b,
                        crate::hydrology::POWER_FLOOD_THRESHOLD,
                    ) =>
            {
                let scx = (b.x + (b.w as usize) / 2) / crate::world::CHUNK_SIZE;
                let scy = (b.y + (b.h as usize) / 2) / crate::world::CHUNK_SIZE;
                for dy in -2isize..=2 {
                    for dx in -2isize..=2 {
                        let d = dx.abs() + dy.abs();
                        if d > 2 {
                            continue;
                        }
                        let tx = scx as isize + dx;
                        let ty = scy as isize + dy;
                        if tx >= 0 && ty >= 0 && (tx as usize) < cw && (ty as usize) < ch {
                            let ci = ty as usize * cw + tx as usize;
                            coarse_school_bonus[ci] += if d <= 1 { 15 } else { 8 };
                        }
                    }
                }
            }
            _ => {}
        }
    }

    // Cumulative pollution update: next = (current + emission).saturating_sub(dispersion + absorption).min(255)
    for ci in 0..cn {
        let cur = world.coarse.pollution[ci] as u32;
        let emit = diffused_emit[ci];
        let dispersion = if cur > 0 { (cur / 6).max(2) } else { 0 };
        let absorption = coarse_absorb[ci];
        let next_p = (cur.saturating_add(emit))
            .saturating_sub(dispersion.saturating_add(absorption))
            .min(255) as u8;
        world.coarse.pollution[ci] = next_p;
    }

    for ci in 0..cn {
        let mut val = BASE_LAND_VALUE as i32;
        let wd = coarse_water_dist[ci];
        if wd <= 2 {
            val += 24 / wd as i32;
        }
        val += coarse_park_bonus[ci] + coarse_school_bonus[ci];
        val -= world.coarse.pollution[ci] as i32;
        world.coarse.land_value[ci] = val.clamp(0, 255) as u8;
    }

    world.scratch.coarse_emit = coarse_emit;
    world.scratch.coarse_water_dist = coarse_water_dist;
    world.scratch.coarse_park_bonus = coarse_park_bonus;
    world.scratch.coarse_school_bonus = coarse_school_bonus;
}

#[inline]
pub fn city_income_index(workforce: u32, employed: u32, tax_rate: u8) -> u32 {
    let emp_ratio = if workforce == 0 {
        100
    } else {
        (employed.saturating_mul(100)) / workforce
    };
    let base_income = 40 + (emp_ratio * 60) / 100;
    base_income.saturating_sub((tax_rate as u32) * 2)
}

#[inline]
pub fn local_housing_cost(land_value: u8) -> u32 {
    BASE_HOUSING_COST + ((land_value as u32) * LAND_PREMIUM_SCALE) / 255
}

#[inline]
pub fn local_housing_affordability_with_income(income_index: u32, land_value: u8) -> u8 {
    let cost = local_housing_cost(land_value).max(1);
    ((income_index.saturating_mul(100)) / cost).min(100) as u8
}

#[inline]
pub fn local_housing_affordability(land_value: u8, tax_rate: u8) -> u8 {
    let income = city_income_index(0, 0, tax_rate);
    local_housing_affordability_with_income(income, land_value)
}

fn compute_hospital_health_coverage(world: &mut World) -> u8 {
    // Reset per-building health fields
    for b in &mut world.buildings {
        match b.kind {
            TileKind::ZoneR => b.health_coverage = 0,
            TileKind::Hospital => {
                b.covered_residents = 0;
                b.patient_capacity = 0;
                b.service_quality = 0;
            }
            _ => {}
        }
    }

    // Collect active hospitals (bidx, id, cx, cy, rad, cap, covered)
    let mut hospitals: Vec<(usize, u32, usize, usize, usize, u32, u32)> = Vec::new();
    for (bidx, b) in world.buildings.iter().enumerate() {
        if b.kind == TileKind::Hospital && b.effective_efficiency() >= 20 {
            let cap = b.scale_by_efficiency(b.area() * (b.floors as u32) * 3);
            if cap == 0 {
                continue;
            }
            let cx = b.x + (b.w as usize) / 2;
            let cy = b.y + (b.h as usize) / 2;
            let rad = (hospital_radius(b) * (b.effective_efficiency() as usize)) / 100;
            hospitals.push((bidx, b.id, cx, cy, rad, cap, 0));
        }
    }
    if hospitals.is_empty() {
        return 0;
    }
    hospitals.sort_unstable_by_key(|h| h.1);

    // Assign each ZoneR to its nearest covering hospital (tie-broken by building_id)
    let mut assignments: Vec<(usize, u32, Option<usize>)> = Vec::new();
    let mut total_res: u64 = 0;
    for (bidx, b) in world.buildings.iter().enumerate() {
        if b.kind == TileKind::ZoneR {
            let res = b.scale_by_health((b.area() * b.floors as u32) / 2);
            if res == 0 {
                continue;
            }
            total_res += res as u64;
            let rcx = b.x + (b.w as usize) / 2;
            let rcy = b.y + (b.h as usize) / 2;
            let mut best: Option<(usize, usize)> = None; // (dist, hospital_slot)
            for (hi, &(_, _, hcx, hcy, rad, _, _)) in hospitals.iter().enumerate() {
                let d = rcx.abs_diff(hcx) + rcy.abs_diff(hcy);
                if d <= rad && best.is_none_or(|(bd, _)| d < bd) {
                    best = Some((d, hi));
                }
            }
            if let Some((_, hi)) = best {
                hospitals[hi].6 = hospitals[hi].6.saturating_add(res);
                assignments.push((bidx, res, Some(hi)));
            } else {
                assignments.push((bidx, res, None));
            }
        }
    }

    // Write back Hospital capacity, covered_residents, and service_quality
    for &(bidx, _, _, _, _, cap, covered) in &hospitals {
        let quality = ((cap as u64 * 100) / (covered.max(1) as u64)).min(100) as u8;
        let hb = &mut world.buildings[bidx];
        hb.patient_capacity = cap;
        hb.covered_residents = covered;
        hb.service_quality = quality;
    }

    if total_res == 0 {
        return 0;
    }

    let mut weighted_quality: u64 = 0;
    for (bidx, res, assigned) in assignments {
        if let Some(hi) = assigned {
            let (_, _, _, _, _, cap, covered) = hospitals[hi];
            let quality = ((cap as u64 * 100) / (covered.max(1) as u64)).min(100) as u8;
            world.buildings[bidx].health_coverage = quality;
            weighted_quality += (res as u64) * (quality as u64);
        }
    }
    (weighted_quality / total_res).min(100) as u8
}

fn recompute_population_and_demand(world: &mut World) {
    let mut residents: u32 = 0;
    let mut c_jobs: u32 = 0;
    let mut i_jobs: u32 = 0;
    let mut active_c_jobs: u32 = 0;
    let mut active_i_jobs: u32 = 0;
    let mut has_active_power = false;
    let mut has_active_water = false;
    let mut collection_capacity: u32 = 0;

    for b in &mut world.buildings {
        let floor_area = b.area() * (b.floors as u32);
        match b.kind {
            TileKind::ZoneR => {
                let res = b.scale_by_health(floor_area / 2);
                residents = residents.saturating_add(res);
            }
            TileKind::ZoneC => {
                let cap = b.scale_by_health(floor_area / 3);
                c_jobs = c_jobs.saturating_add(cap);
                let active_cap = b.scale_by_efficiency(floor_area / 3);
                b.jobs_available = active_cap;
                active_c_jobs = active_c_jobs.saturating_add(active_cap);
            }
            TileKind::ZoneI => {
                let cap = b.scale_by_health(floor_area / 2);
                i_jobs = i_jobs.saturating_add(cap);
                let active_cap = b.scale_by_efficiency(floor_area / 2);
                b.jobs_available = active_cap;
                active_i_jobs = active_i_jobs.saturating_add(active_cap);
            }
            TileKind::GarbageFacility if b.power_ratio >= 20 => {
                let eff = ((b.power_ratio as u32) * b.effective_ratio()) / 100;
                collection_capacity = collection_capacity.saturating_add((b.area() * eff) / 100);
            }
            TileKind::PowerPlant | TileKind::HydroDam if b.powered => {
                has_active_power = true;
            }
            TileKind::WaterPump if b.powered && b.watered => {
                has_active_water = true;
            }
            _ => {}
        }
    }

    let jobs = c_jobs.saturating_add(i_jobs);
    let jobs_available = active_c_jobs.saturating_add(active_i_jobs);
    let workforce = (residents * 60) / 100;
    let employed = if world.tick < crate::traffic::TRAFFIC_INTERVAL {
        workforce.min(jobs_available)
    } else {
        world.reachable_employed.min(workforce).min(jobs_available)
    };
    let unemployed = workforce.saturating_sub(employed);
    let unemployment_rate = if workforce == 0 {
        0
    } else {
        ((unemployed * 100) / workforce) as u8
    };
    let job_accessibility = if workforce == 0 {
        100
    } else if world.tick < crate::traffic::TRAFFIC_INTERVAL {
        ((employed * 100) / workforce).min(100) as u8
    } else {
        ((world.reachable_employed * 100) / workforce).min(100) as u8
    };

    let income_idx = city_income_index(workforce, employed, world.tax_rate);
    let mut aff_sum: u32 = 0;
    let mut zone_r_count: u32 = 0;
    for b in &world.buildings {
        if b.kind == TileKind::ZoneR {
            let cx = b.x + (b.w as usize) / 2;
            let cy = b.y + (b.h as usize) / 2;
            let lv = world.land_value_at(cx, cy);
            aff_sum += local_housing_affordability_with_income(income_idx, lv) as u32;
            zone_r_count += 1;
        }
    }
    let housing_affordability = if zone_r_count == 0 {
        local_housing_affordability_with_income(income_idx, BASE_LAND_VALUE)
    } else {
        (aff_sum / zone_r_count).min(100) as u8
    };

    let health_coverage = compute_hospital_health_coverage(world);
    let waste_generated = if residents == 0 { 0 } else { (residents + 9) / 10 };
    let garbage_coverage = if waste_generated == 0 {
        100
    } else {
        ((collection_capacity as u64 * 100) / waste_generated as u64).min(100) as u8
    };

    let tax_mod = (7 - world.tax_rate as i32) * 6;
    let job_balance = if jobs_available >= workforce {
        let surplus = jobs_available - workforce;
        20 + ((surplus / 10).min(25) as i32)
    } else {
        -(unemployment_rate as i32)
    };
    let aff_mod = (housing_affordability as i32 - 50) / 2;
    let r_demand = (30 + tax_mod + (world.happiness as i32 - 50) / 2 + job_balance + aff_mod)
        .clamp(-100, 100) as i16;

    let purchasing_power = (residents / 10).saturating_add(employed / 5);
    let c_supply = active_c_jobs / 6;
    let c_demand = (20 + tax_mod + (purchasing_power.min(60) as i32) - (c_supply.min(60) as i32))
        .clamp(-100, 100) as i16;

    let labor_supply = (workforce / 10).saturating_add(unemployed / 5);
    let i_supply = active_i_jobs / 8;
    let utility_bonus = if has_active_power && has_active_water {
        15
    } else {
        -15
    };
    let i_demand = (20
        + tax_mod
        + utility_bonus
        + (labor_supply.min(50) as i32)
        - (i_supply.min(50) as i32))
    .clamp(-100, 100) as i16;

    world.residents = residents;
    world.workforce = workforce;
    world.jobs = jobs;
    world.jobs_available = jobs_available;
    world.employed = employed;
    world.job_accessibility = job_accessibility;
    world.unemployed = unemployed;
    world.unemployment_rate = unemployment_rate;
    world.housing_affordability = housing_affordability;
    world.health_coverage = health_coverage;
    world.garbage_coverage = garbage_coverage;
    world.r_demand = r_demand;
    world.c_demand = c_demand;
    world.i_demand = i_demand;
}

fn compute_per_tick_budget(world: &World) -> (i64, i64) {
    let mut tax_r: i64 = 0;
    let mut tax_c: i64 = 0;
    let mut tax_i: i64 = 0;
    let mut upkeep: i64 = 0;
    let rate = world.tax_rate as i64;

    for b in &world.buildings {
        let floor_area = b.area() * (b.floors as u32);
        match b.kind {
            TileKind::ZoneR => {
                let res = b.scale_by_health(floor_area / 2) as i64;
                if res > 0 {
                    let cx = b.x + (b.w as usize) / 2;
                    let cy = b.y + (b.h as usize) / 2;
                    let lv = world.land_value_at(cx, cy) as i64;
                    tax_r += (res * rate * (100 + lv / 5)) / 700;
                }
            }
            TileKind::ZoneC => {
                let jobs = b.scale_by_efficiency(floor_area / 3) as i64;
                tax_c += (jobs * rate * 15) / 70;
            }
            TileKind::ZoneI => {
                let jobs = b.scale_by_efficiency(floor_area / 2) as i64;
                tax_i += (jobs * rate * 12) / 70;
            }
            TileKind::Road | TileKind::Park => upkeep += 1,
            TileKind::Avenue => upkeep += 2,
            TileKind::Highway => upkeep += 3,
            TileKind::Bridge => upkeep += 2,
            TileKind::FireHydrant => upkeep += 1,
            TileKind::WaterTower | TileKind::Substation => upkeep += 2,
            TileKind::HydroDam => upkeep += 3,
            TileKind::School => upkeep += 4,
            TileKind::FireStation => upkeep += 5,
            TileKind::Hospital => upkeep += 6,
            TileKind::GarbageFacility => upkeep += 3,
            TileKind::WaterPump => upkeep += 6,
            TileKind::PowerPlant => upkeep += 10,
            _ => {}
        }
    }

    (tax_r + tax_c + tax_i, upkeep)
}

pub fn update_zones_and_economy(world: &mut World) {
    recompute_population_and_demand(world);

    // Cumulative waste backlog updated each tick
    let waste_generated = if world.residents == 0 {
        0
    } else {
        (world.residents + 9) / 10
    };
    let mut collection_capacity: u32 = 0;
    for b in &world.buildings {
        if b.kind == TileKind::GarbageFacility && b.powered {
            collection_capacity = collection_capacity.saturating_add(b.scale_by_health(b.area()));
        }
    }
    world.waste_backlog = world
        .waste_backlog
        .saturating_add(waste_generated)
        .saturating_sub(collection_capacity)
        .min(MAX_WASTE_BACKLOG);

    // Refresh per-tick activity-based tax & maintenance for live 10-tick forecast
    let (tax_per_tick, maint_per_tick) = compute_per_tick_budget(world);
    world.last_tax_income = tax_per_tick;
    world.last_maintenance = maint_per_tick;

    if world.tick > 0 && world.tick % ZONE_GROWTH_INTERVAL == 0 {
        let r_demand = world.r_demand;
        let c_demand = world.c_demand;
        let i_demand = world.i_demand;
        let happiness = world.happiness;
        let income_idx = city_income_index(world.workforce, world.employed, world.tax_rate);
        let mut grew_any = false;

        for idx in 0..world.buildings.len() {
            let b = &world.buildings[idx];
            let eff = b.effective_efficiency();
            if eff < 20 {
                continue;
            }
            let max_f = crate::building::max_floors(b.kind);
            if b.floors >= max_f {
                continue;
            }
            let base_chance: i32 = match b.kind {
                TileKind::ZoneR => {
                    if r_demand <= 0 || happiness < 35 {
                        continue;
                    }
                    let cx = b.x + (b.w as usize) / 2;
                    let cy = b.y + (b.h as usize) / 2;
                    let lv = world.land_value_at(cx, cy);
                    let local_aff = local_housing_affordability_with_income(income_idx, lv);
                    let health_boost = (world.health_coverage as i32) / 10;
                    let mut c =
                        (20 + (r_demand as i32 / 2) + (lv as i32 / 6) + health_boost).clamp(5, 90);
                    if local_aff < 40 {
                        c = (c * (local_aff as i32 + 5) / 55).clamp(2, 25);
                    } else if local_aff < 60 {
                        c = (c * 3) / 4;
                    }
                    c
                }
                TileKind::ZoneC => {
                    if c_demand <= 0 {
                        continue;
                    }
                    (15 + (c_demand as i32 / 2)).clamp(5, 70)
                }
                TileKind::ZoneI => {
                    if i_demand <= 0 {
                        continue;
                    }
                    (15 + (i_demand as i32 / 2)).clamp(5, 70)
                }
                _ => continue,
            };

            let chance = (base_chance * (eff as i32)) / 100;
            if world.rng.gen_range(0..100) < (chance.max(0) as u32) {
                world.buildings[idx].floors += 1;
                grew_any = true;
            }
        }

        if grew_any {
            world.water_version = world.water_version.wrapping_add(1);
            recompute_population_and_demand(world);
            let (t, m) = compute_per_tick_budget(world);
            world.last_tax_income = t;
            world.last_maintenance = m;
        }
    }

    if world.tick > 0 && world.tick % ECONOMY_INTERVAL == 0 {
        let interest = if world.debt > 0 {
            (world.debt / 100).max(1)
        } else {
            0
        };
        world.funds += world.last_tax_income * 10 - world.last_maintenance * 10 - interest;

        if world.residents == 0 {
            world.happiness = (70 + (7 - world.tax_rate as i32) * 3).clamp(0, 100) as u8;
        } else {
            let mut uneducated: Vec<u32> = world
                .buildings
                .iter()
                .map(|b| {
                    if b.kind == TileKind::ZoneR {
                        b.scale_by_health((b.area() * b.floors as u32) / 2)
                    } else {
                        0
                    }
                })
                .collect();

            let mut educated_residents: u32 = 0;
            for sb in &world.buildings {
                if sb.kind == TileKind::School
                    && sb.powered
                    && sb.watered
                    && is_building_unflooded_and_unburned(
                        world,
                        sb,
                        crate::hydrology::POWER_FLOOD_THRESHOLD,
                    )
                {
                    let mut seats = sb.scale_by_health(sb.area() * (sb.floors as u32) * 2);
                    let scx = sb.x + (sb.w as usize) / 2;
                    let scy = sb.y + (sb.h as usize) / 2;
                    for (bi, rb) in world.buildings.iter().enumerate() {
                        if uneducated[bi] == 0 {
                            continue;
                        }
                        let rcx = rb.x + (rb.w as usize) / 2;
                        let rcy = rb.y + (rb.h as usize) / 2;
                        if rcx.abs_diff(scx) + rcy.abs_diff(scy) <= SCHOOL_RADIUS {
                            let take = seats.min(uneducated[bi]);
                            uneducated[bi] -= take;
                            seats -= take;
                            educated_residents += take;
                            if seats == 0 {
                                break;
                            }
                        }
                    }
                }
            }

            let w = world.width;
            let mut powered_res: u32 = 0;
            let mut watered_res: u32 = 0;
            let mut safe_res: u32 = 0;
            let mut unaffordable_res: u32 = 0;
            let mut lv_weighted: u64 = 0;
            let mut pol_weighted: u64 = 0;

            for b in &world.buildings {
                if b.kind == TileKind::ZoneR {
                    let res = b.scale_by_health((b.area() * b.floors as u32) / 2);
                    if res == 0 {
                        continue;
                    }
                    if b.powered {
                        powered_res += res;
                    }
                    if b.watered {
                        watered_res += res;
                    }
                    let mut safe = true;
                    'safe_chk: for dy in 0..(b.h as usize) {
                        for dx in 0..(b.w as usize) {
                            let t = world.tiles[(b.y + dy) * w + (b.x + dx)];
                            if t.fire_intensity > 0
                                || t.water_depth >= crate::hydrology::ZONE_FLOOD_THRESHOLD
                            {
                                safe = false;
                                break 'safe_chk;
                            }
                        }
                    }
                    if safe {
                        safe_res += res;
                    }
                    let cx = b.x + (b.w as usize) / 2;
                    let cy = b.y + (b.h as usize) / 2;
                    let lv = world.land_value_at(cx, cy);
                    let income_idx =
                        city_income_index(world.workforce, world.employed, world.tax_rate);
                    if local_housing_affordability_with_income(income_idx, lv) < 40 {
                        unaffordable_res += res;
                    }
                    lv_weighted += (lv as u64) * (res as u64);
                    let raw_pol = world.pollution_at(cx, cy) as u64;
                    let eff_pol = if is_zone_r_covered_by_hospital(world, b) {
                        raw_pol / 2
                    } else {
                        raw_pol
                    };
                    pol_weighted += eff_pol * (res as u64);
                }
            }

            let res_total = world.residents;
            let powered_pct = ((powered_res as u64 * 100) / res_total as u64) as i32;
            let watered_pct = ((watered_res as u64 * 100) / res_total as u64) as i32;
            let safe_pct = ((safe_res as u64 * 100) / res_total as u64) as i32;
            let edu_pct = ((educated_residents as u64 * 100) / res_total as u64).min(100) as i32;
            let avg_lv = (lv_weighted / res_total as u64) as i32;
            let avg_pol = (pol_weighted / res_total as u64) as i32;
            let unaffordable_penalty = ((unaffordable_res as u64 * 8) / res_total as u64) as i32;
            let health_bonus = ((world.health_coverage as i32) * 10) / 100;
            let garbage_penalty = if world.garbage_coverage < 80 {
                ((80 - world.garbage_coverage as i32) / 5).min(16)
            } else {
                0
            } + ((world.waste_backlog as i32) / 20).min(12);
            let congestion_penalty = if world.avg_congestion > 60 {
                ((world.avg_congestion as i32 - 60) / 10).min(10)
            } else {
                0
            };

            let h = 40
                + (powered_pct * 15) / 100
                + (watered_pct * 15) / 100
                + (safe_pct * 15) / 100
                + (edu_pct * 10) / 100
                + health_bonus
                + (7 - world.tax_rate as i32) * 3
                - (world.unemployment_rate as i32) / 3
                - unaffordable_penalty
                - garbage_penalty
                - congestion_penalty
                + (avg_lv - 50) / 5
                - avg_pol / 5;
            world.happiness = h.clamp(0, 100) as u8;
        }
    }
}
