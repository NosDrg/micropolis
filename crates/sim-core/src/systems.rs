use std::cmp::Ordering;
use std::collections::BinaryHeap;

use crate::building::Building;
use crate::tile::TileKind;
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
pub const UPHILL_PENALTY: u8 = 15;
pub const POLLUTION_RADIUS: i32 = 4;
pub const BASE_LAND_VALUE: u8 = 50;
pub const ZONE_GROWTH_INTERVAL: u64 = 5;
pub const ECONOMY_INTERVAL: u64 = 10;
pub const SCHOOL_RADIUS: usize = 24;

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
            | TileKind::WaterPump
            | TileKind::WaterTower
            | TileKind::ZoneR
            | TileKind::ZoneC
            | TileKind::ZoneI
            | TileKind::FireStation
            | TileKind::School
    )
}

fn is_water_conductive(kind: TileKind) -> bool {
    matches!(
        kind,
        TileKind::WaterPump
            | TileKind::WaterTower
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
    )
}

fn consumer_tier(kind: TileKind) -> u8 {
    match kind {
        TileKind::WaterPump | TileKind::WaterTower | TileKind::FireStation | TileKind::School => 1,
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
        TileKind::WaterTower => area * 2,
        TileKind::FireStation | TileKind::School => area * floors * 2,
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

#[derive(Copy, Clone, Eq, PartialEq)]
struct VoltageNode {
    voltage: u8,
    tile_idx: usize,
    plant_slot: usize,
}

impl Ord for VoltageNode {
    fn cmp(&self, other: &Self) -> Ordering {
        self.voltage
            .cmp(&other.voltage)
            .then_with(|| other.tile_idx.cmp(&self.tile_idx))
            .then_with(|| other.plant_slot.cmp(&self.plant_slot))
    }
}

impl PartialOrd for VoltageNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn update_power(world: &mut World) {
    for tile in &mut world.tiles {
        tile.powered = false;
        tile.voltage = 0;
    }
    for b in &mut world.buildings {
        b.powered = false;
    }

    let (w, h) = (world.width, world.height);
    let n = w * h;
    let mut comp_visited = std::mem::take(&mut world.scratch.comp_visited);
    comp_visited.clear();
    comp_visited.resize(n, false);
    let mut best_voltage = std::mem::take(&mut world.scratch.best_voltage);
    best_voltage.clear();
    best_voltage.resize(n, 0);
    let mut source_plant = std::mem::take(&mut world.scratch.source_plant);
    source_plant.clear();
    source_plant.resize(n, None);
    let mut comp_tiles = std::mem::take(&mut world.scratch.comp_tiles);
    let mut queue = std::mem::take(&mut world.scratch.queue);

    // Map building_id -> index in world.buildings for O(1) lookup
    let max_id = world.buildings.iter().map(|b| b.id).max().unwrap_or(0) as usize;
    let mut id_to_bidx = vec![usize::MAX; max_id + 1];
    for (i, b) in world.buildings.iter().enumerate() {
        id_to_bidx[b.id as usize] = i;
    }

    let mut plant_active = vec![false; world.buildings.len()];
    for (i, b) in world.buildings.iter().enumerate() {
        if b.kind == TileKind::PowerPlant {
            plant_active[i] =
                is_building_unflooded_and_unburned(world, b, crate::hydrology::POWER_FLOOD_THRESHOLD);
        } else if b.kind == TileKind::HydroDam {
            plant_active[i] = b.hydro_output > 0
                && is_building_unflooded_and_unburned(world, b, u16::MAX);
        }
    }

    for start in 0..n {
        if comp_visited[start] || !is_power_conductive(world.tiles[start].kind) {
            continue;
        }

        comp_tiles.clear();
        queue.clear();
        comp_visited[start] = true;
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
                if !comp_visited[ni] && is_power_conductive(world.tiles[ni].kind) {
                    comp_visited[ni] = true;
                    queue.push_back(ni);
                }
            }
        }

        if plants.is_empty() {
            continue;
        }
        plants.sort_unstable();
        let mut tripped = vec![false; plants.len()];

        loop {
            for &idx in &comp_tiles {
                best_voltage[idx] = 0;
                source_plant[idx] = None;
            }

            let mut open = BinaryHeap::new();
            for (slot, &bidx) in plants.iter().enumerate() {
                if !tripped[slot] {
                    let b = &world.buildings[bidx];
                    for dy in 0..(b.h as usize) {
                        for dx in 0..(b.w as usize) {
                            let p_idx = (b.y + dy) * w + (b.x + dx);
                            best_voltage[p_idx] = 100;
                            source_plant[p_idx] = Some(slot);
                            open.push(VoltageNode {
                                voltage: 100,
                                tile_idx: p_idx,
                                plant_slot: slot,
                            });
                        }
                    }
                }
            }

            while let Some(VoltageNode {
                voltage,
                tile_idx,
                plant_slot,
            }) = open.pop()
            {
                if voltage < best_voltage[tile_idx] || source_plant[tile_idx] != Some(plant_slot) {
                    continue;
                }
                let cur_bid = world.tiles[tile_idx].building_id;
                let (x, y) = (tile_idx % w, tile_idx / w);
                for (nx, ny) in neighbors(w, h, x, y) {
                    let ni = ny * w + nx;
                    let nt = world.tiles[ni];
                    if !is_power_conductive(nt.kind) {
                        continue;
                    }
                    let drop = if cur_bid.is_some() && cur_bid == nt.building_id {
                        0
                    } else {
                        match nt.kind {
                            TileKind::PowerLine | TileKind::PowerPlant | TileKind::HydroDam => {
                                DROP_LINE
                            }
                            _ => DROP_ZONE,
                        }
                    };
                    let nv = voltage.saturating_sub(drop);
                    if nv < MIN_VOLTAGE {
                        continue;
                    }
                    let better = nv > best_voltage[ni]
                        || (nv == best_voltage[ni]
                            && source_plant[ni].is_none_or(|s| plant_slot < s));
                    if better {
                        best_voltage[ni] = nv;
                        source_plant[ni] = Some(plant_slot);
                        open.push(VoltageNode {
                            voltage: nv,
                            tile_idx: ni,
                            plant_slot,
                        });
                    }
                }
            }

            // Compute building-level best voltage and assigned load (never double-counted per tile)
            let mut resolved_max_tier: Option<u8> = None;
            let mut assigned_load = vec![0u32; plants.len()];
            for shed_stage in 0u8..=2 {
                let max_tier = 3 - shed_stage;
                assigned_load.fill(0);
                for &bidx in &comp_buildings {
                    let b = &world.buildings[bidx];
                    if consumer_tier(b.kind) > max_tier {
                        continue;
                    }
                    let demand = building_power_demand(b, world.temperature);
                    if demand == 0 {
                        continue;
                    }
                    let mut best_v = 0u8;
                    let mut best_slot: Option<usize> = None;
                    for dy in 0..(b.h as usize) {
                        for dx in 0..(b.w as usize) {
                            let ti = (b.y + dy) * w + (b.x + dx);
                            let v = best_voltage[ti];
                            if v > best_v {
                                best_v = v;
                                best_slot = source_plant[ti];
                            }
                        }
                    }
                    if best_v >= MIN_VOLTAGE {
                        if let Some(slot) = best_slot {
                            assigned_load[slot] =
                                assigned_load[slot].saturating_add(demand * 100 / (best_v as u32));
                        }
                    }
                }
                let overloaded = assigned_load.iter().enumerate().any(|(slot, &load)| {
                    let pb = &world.buildings[plants[slot]];
                    let cap = if pb.kind == TileKind::HydroDam {
                        pb.hydro_output
                    } else {
                        PLANT_CAPACITY
                    };
                    !tripped[slot] && load > cap
                });
                if !overloaded {
                    resolved_max_tier = Some(max_tier);
                    break;
                }
            }

            if let Some(max_tier) = resolved_max_tier {
                for &idx in &comp_tiles {
                    if consumer_tier(world.tiles[idx].kind) > max_tier {
                        world.tiles[idx].voltage = 0;
                        world.tiles[idx].powered = false;
                    } else {
                        let v = best_voltage[idx];
                        world.tiles[idx].voltage = v;
                        world.tiles[idx].powered = v >= MIN_VOLTAGE;
                    }
                }
                for &bidx in &comp_buildings {
                    let b = &mut world.buildings[bidx];
                    if consumer_tier(b.kind) > max_tier {
                        b.powered = false;
                        continue;
                    }
                    let mut any_powered = false;
                    'bp: for dy in 0..(b.h as usize) {
                        for dx in 0..(b.w as usize) {
                            if world.tiles[(b.y + dy) * w + (b.x + dx)].powered {
                                any_powered = true;
                                break 'bp;
                            }
                        }
                    }
                    b.powered = any_powered;
                }
                break;
            }

            let mut any_tripped = false;
            for (slot, &load) in assigned_load.iter().enumerate() {
                let pb = &world.buildings[plants[slot]];
                let cap = if pb.kind == TileKind::HydroDam {
                    pb.hydro_output
                } else {
                    PLANT_CAPACITY
                };
                if !tripped[slot] && load > cap {
                    tripped[slot] = true;
                    any_tripped = true;
                }
            }
            if !any_tripped {
                break;
            }
        }
    }

    world.scratch.comp_visited = comp_visited;
    world.scratch.best_voltage = best_voltage;
    world.scratch.source_plant = source_plant;
    world.scratch.comp_tiles = comp_tiles;
    world.scratch.queue = queue;
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct PressureNode {
    pressure: u8,
    tile_idx: usize,
    pump_slot: usize,
}

impl Ord for PressureNode {
    fn cmp(&self, other: &Self) -> Ordering {
        self.pressure
            .cmp(&other.pressure)
            .then_with(|| other.tile_idx.cmp(&self.tile_idx))
            .then_with(|| other.pump_slot.cmp(&self.pump_slot))
    }
}

impl PartialOrd for PressureNode {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

pub fn update_water(world: &mut World) {
    for tile in &mut world.tiles {
        tile.watered = false;
        tile.water_pressure = 0;
    }
    for b in &mut world.buildings {
        b.watered = false;
    }

    let (w, h) = (world.width, world.height);
    let mut active_pumps = std::mem::take(&mut world.scratch.active_pumps);
    active_pumps.clear();

    for (bidx, b) in world.buildings.iter().enumerate() {
        if b.kind == TileKind::WaterPump && b.powered {
            let mut adj_water = false;
            'water: for dy in 0..(b.h as usize) {
                for dx in 0..(b.w as usize) {
                    let x = b.x + dx;
                    let y = b.y + dy;
                    if neighbors(w, h, x, y)
                        .any(|(nx, ny)| world.tiles[ny * w + nx].kind == TileKind::Water)
                    {
                        adj_water = true;
                        break 'water;
                    }
                }
            }
            if adj_water {
                active_pumps.push(bidx);
            }
        }
    }

    if active_pumps.is_empty() {
        world.scratch.active_pumps = active_pumps;
        return;
    }

    let mut finalized = std::mem::take(&mut world.scratch.finalized);
    finalized.clear();
    finalized.resize(w * h, false);
    let mut served = vec![0usize; active_pumps.len()];
    let mut open = BinaryHeap::new();

    for (slot, &bidx) in active_pumps.iter().enumerate() {
        let b = &world.buildings[bidx];
        for dy in 0..(b.h as usize) {
            for dx in 0..(b.w as usize) {
                let p_idx = (b.y + dy) * w + (b.x + dx);
                open.push(PressureNode {
                    pressure: PUMP_PRESSURE,
                    tile_idx: p_idx,
                    pump_slot: slot,
                });
            }
        }
    }

    while let Some(PressureNode {
        pressure,
        tile_idx,
        pump_slot,
    }) = open.pop()
    {
        if finalized[tile_idx] || served[pump_slot] >= PUMP_CAPACITY {
            continue;
        }
        finalized[tile_idx] = true;
        served[pump_slot] += 1;
        world.tiles[tile_idx].water_pressure = pressure;
        world.tiles[tile_idx].watered = pressure >= MIN_PRESSURE;

        if served[pump_slot] >= PUMP_CAPACITY {
            continue;
        }

        let u_elev = world.tiles[tile_idx].elevation;
        let u_bid = world.tiles[tile_idx].building_id;
        let (x, y) = (tile_idx % w, tile_idx / w);
        for (nx, ny) in neighbors(w, h, x, y) {
            let ni = ny * w + nx;
            if finalized[ni] || !is_water_conductive(world.tiles[ni].kind) {
                continue;
            }
            let drop = if u_bid.is_some() && u_bid == world.tiles[ni].building_id {
                0
            } else {
                let v_elev = world.tiles[ni].elevation;
                if v_elev > u_elev {
                    FRICTION_FLAT.saturating_add((v_elev - u_elev).saturating_mul(UPHILL_PENALTY))
                } else if v_elev == u_elev {
                    FRICTION_FLAT
                } else {
                    FRICTION_DOWN
                }
            };
            let next_p = pressure.saturating_sub(drop);
            if next_p >= 12 {
                open.push(PressureNode {
                    pressure: next_p,
                    tile_idx: ni,
                    pump_slot,
                });
            }
        }
    }

    // Building-level water check using min_water_pressure = 10 + floors * 2
    for b in &mut world.buildings {
        let req = b.min_water_pressure();
        let mut max_p = 0u8;
        for dy in 0..(b.h as usize) {
            for dx in 0..(b.w as usize) {
                let p = world.tiles[(b.y + dy) * w + (b.x + dx)].water_pressure;
                if p > max_p {
                    max_p = p;
                }
            }
        }
        b.watered = max_p >= req;
        for dy in 0..(b.h as usize) {
            for dx in 0..(b.w as usize) {
                world.tiles[(b.y + dy) * w + (b.x + dx)].watered = b.watered;
            }
        }
    }

    world.scratch.active_pumps = active_pumps;
    world.scratch.finalized = finalized;
}

pub fn update_environment(world: &mut World) {
    let (w, h) = (world.width, world.height);
    for tile in &mut world.tiles {
        tile.pollution = 0;
    }

    let emitters: Vec<(usize, usize, u32)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter_map(|(x, y)| {
            let t = world.tiles[y * w + x];
            let mut emit = match t.kind {
                TileKind::PowerPlant => 20,
                TileKind::ZoneI => 12,
                _ => 0,
            };
            if t.fire_intensity > 0 {
                emit += 30;
            }
            (emit > 0).then_some((x, y, emit))
        })
        .collect();

    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let t = world.tiles[idx];
            if matches!(
                t.kind,
                TileKind::Road | TileKind::Avenue | TileKind::Highway | TileKind::Bridge
            ) {
                if t.traffic > 15 {
                    world.tiles[idx].pollution = world.tiles[idx].pollution.saturating_add(5);
                    for (nx, ny) in neighbors(w, h, x, y) {
                        let ni = ny * w + nx;
                        world.tiles[ni].pollution = world.tiles[ni].pollution.saturating_add(5);
                    }
                }
                if t.congestion >= 80 {
                    world.tiles[idx].pollution = world.tiles[idx].pollution.saturating_add(10);
                }
            }
        }
    }

    let (wx, wy) = (world.wind.0 as isize, world.wind.1 as isize);
    for (sx, sy, base_emit) in emitters {
        for dy in -6isize..=6 {
            for dx in -6isize..=6 {
                let dist = dx.abs() + dy.abs();
                if dist > 6 {
                    continue;
                }
                let tx = sx as isize + dx;
                let ty = sy as isize + dy;
                if tx < 0 || ty < 0 || (tx as usize) >= w || (ty as usize) >= h {
                    continue;
                }
                let dot = (dx * wx + dy * wy).clamp(-dist, dist);
                let eff_dist_2x = (dist * 2 - dot) as u32;
                if eff_dist_2x <= 8 {
                    let idx = ty as usize * w + tx as usize;
                    let add = (base_emit * (9 - eff_dist_2x) / 9).min(u8::MAX as u32) as u8;
                    world.tiles[idx].pollution = world.tiles[idx].pollution.saturating_add(add);
                }
            }
        }
    }

    let mut min_water_dist = std::mem::take(&mut world.scratch.min_water_dist);
    min_water_dist.clear();
    min_water_dist.resize(w * h, u8::MAX);
    let mut park_bonus = std::mem::take(&mut world.scratch.park_bonus);
    park_bonus.clear();
    park_bonus.resize(w * h, 0);
    let mut school_bonus = std::mem::take(&mut world.scratch.school_bonus);
    school_bonus.clear();
    school_bonus.resize(w * h, 0);

    for y in 0..h {
        for x in 0..w {
            let t = world.tiles[y * w + x];
            match t.kind {
                TileKind::Water => {
                    for dy in -3isize..=3 {
                        for dx in -3isize..=3 {
                            let d = (dx.abs() + dy.abs()) as u8;
                            if d == 0 || d > 3 {
                                continue;
                            }
                            let tx = x as isize + dx;
                            let ty = y as isize + dy;
                            if tx >= 0 && ty >= 0 && (tx as usize) < w && (ty as usize) < h {
                                let idx = ty as usize * w + tx as usize;
                                if d < min_water_dist[idx] {
                                    min_water_dist[idx] = d;
                                }
                            }
                        }
                    }
                }
                TileKind::Park => {
                    for dy in -3isize..=3 {
                        for dx in -3isize..=3 {
                            let d = dx.abs() + dy.abs();
                            if d > 3 {
                                continue;
                            }
                            let tx = x as isize + dx;
                            let ty = y as isize + dy;
                            if tx >= 0 && ty >= 0 && (tx as usize) < w && (ty as usize) < h {
                                let idx = ty as usize * w + tx as usize;
                                if d <= 2 {
                                    let sub = match d {
                                        0 => 12,
                                        1 => 6,
                                        _ => 2,
                                    };
                                    world.tiles[idx].pollution =
                                        world.tiles[idx].pollution.saturating_sub(sub);
                                }
                                if d >= 1 {
                                    park_bonus[idx] += match d {
                                        1 => 15,
                                        2 => 8,
                                        _ => 4,
                                    };
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }

    for b in &world.buildings {
        if b.kind == TileKind::School
            && b.powered
            && b.watered
            && is_building_unflooded_and_unburned(world, b, crate::hydrology::POWER_FLOOD_THRESHOLD)
        {
            let cx = b.x + (b.w as usize) / 2;
            let cy = b.y + (b.h as usize) / 2;
            for dy in -5isize..=5 {
                for dx in -5isize..=5 {
                    let d = dx.abs() + dy.abs();
                    if d == 0 || d > 5 {
                        continue;
                    }
                    let tx = cx as isize + dx;
                    let ty = cy as isize + dy;
                    if tx >= 0 && ty >= 0 && (tx as usize) < w && (ty as usize) < h {
                        let idx = ty as usize * w + tx as usize;
                        school_bonus[idx] += if d <= 2 { 15 } else { 8 };
                    }
                }
            }
        }
    }

    for idx in 0..(w * h) {
        let mut val = BASE_LAND_VALUE as i32;
        let wd = min_water_dist[idx];
        if wd <= 3 {
            val += 30 / wd as i32;
        }
        val += park_bonus[idx] + school_bonus[idx];
        val -= world.tiles[idx].pollution as i32;
        world.tiles[idx].land_value = val.clamp(0, 255) as u8;
    }

    world.scratch.min_water_dist = min_water_dist;
    world.scratch.park_bonus = park_bonus;
    world.scratch.school_bonus = school_bonus;
}

fn recompute_population_and_demand(world: &mut World) {
    let mut residents: u32 = 0;
    let mut c_jobs: u32 = 0;
    let mut i_jobs: u32 = 0;

    for b in &world.buildings {
        let floor_area = b.area() * (b.floors as u32);
        match b.kind {
            TileKind::ZoneR => residents = residents.saturating_add(floor_area / 2),
            TileKind::ZoneC => c_jobs = c_jobs.saturating_add(floor_area / 3),
            TileKind::ZoneI => i_jobs = i_jobs.saturating_add(floor_area / 2),
            _ => {}
        }
    }

    let jobs = c_jobs.saturating_add(i_jobs);
    let workforce = (residents * 60) / 100;
    let employed = workforce.min(jobs);
    let unemployment_rate = if workforce == 0 {
        0
    } else {
        (((workforce - employed) * 100) / workforce) as u8
    };

    let tax_mod = (7 - world.tax_rate as i16) * 8;
    let r_demand = (40
        + tax_mod
        + (world.happiness as i16 - 50)
        + if jobs >= workforce {
            25
        } else {
            -(unemployment_rate as i16)
        })
    .clamp(-100, 100);
    let c_demand =
        (20 + tax_mod + ((residents / 10).min(50) as i16) - ((c_jobs / 8).min(50) as i16))
            .clamp(-100, 100);
    let i_demand = (30
        + tax_mod
        + if workforce > jobs { 30 } else { 0 }
        - ((i_jobs / 12).min(40) as i16))
    .clamp(-100, 100);

    world.residents = residents;
    world.jobs = jobs;
    world.employed = employed;
    world.unemployment_rate = unemployment_rate;
    world.r_demand = r_demand;
    world.c_demand = c_demand;
    world.i_demand = i_demand;
}

pub fn update_zones_and_economy(world: &mut World) {
    recompute_population_and_demand(world);

    if world.tick > 0 && world.tick % ECONOMY_INTERVAL == 0 {
        let mut base_tax: i64 = 0;
        let mut upkeep: i64 = 0;

        for b in &world.buildings {
            let floor_area = (b.area() as i64) * (b.floors as i64);
            match b.kind {
                TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI => {
                    base_tax += (floor_area / 2).max(1);
                }
                TileKind::Road | TileKind::Park => upkeep += 2,
                TileKind::Avenue => upkeep += 4,
                TileKind::Highway => upkeep += 6,
                TileKind::Bridge => upkeep += 5,
                TileKind::FireHydrant => upkeep += 1,
                TileKind::WaterTower => upkeep += 3,
                TileKind::HydroDam => upkeep += 5,
                TileKind::School => upkeep += 8,
                TileKind::FireStation => upkeep += 10,
                TileKind::WaterPump => upkeep += 12,
                TileKind::PowerPlant => upkeep += 20,
                _ => {}
            }
        }

        let tax_income = (base_tax * world.tax_rate as i64) / 7;
        let interest = if world.debt > 0 {
            (world.debt / 100).max(1)
        } else {
            0
        };
        world.funds += tax_income - upkeep - interest;

        if world.residents == 0 {
            world.happiness = (70 + (7 - world.tax_rate as i32) * 3).clamp(0, 100) as u8;
        } else {
            let mut uneducated: Vec<u32> = world
                .buildings
                .iter()
                .map(|b| {
                    if b.kind == TileKind::ZoneR {
                        (b.area() * b.floors as u32) / 2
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
                    let mut seats = sb.area() * (sb.floors as u32) * 2;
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
            let mut lv_weighted: u64 = 0;
            let mut pol_weighted: u64 = 0;

            for b in &world.buildings {
                if b.kind == TileKind::ZoneR {
                    let res = (b.area() * b.floors as u32) / 2;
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
                    let mut lv_sum: u64 = 0;
                    let mut pol_sum: u64 = 0;
                    for dy in 0..(b.h as usize) {
                        for dx in 0..(b.w as usize) {
                            let t = world.tiles[(b.y + dy) * w + (b.x + dx)];
                            if t.fire_intensity > 0
                                || t.water_depth >= crate::hydrology::ZONE_FLOOD_THRESHOLD
                            {
                                safe = false;
                            }
                            lv_sum += t.land_value as u64;
                            pol_sum += t.pollution as u64;
                        }
                    }
                    if safe {
                        safe_res += res;
                    }
                    let area = b.area() as u64;
                    lv_weighted += (lv_sum / area) * (res as u64);
                    pol_weighted += (pol_sum / area) * (res as u64);
                }
            }

            let res_total = world.residents;
            let powered_pct = ((powered_res as u64 * 100) / res_total as u64) as i32;
            let watered_pct = ((watered_res as u64 * 100) / res_total as u64) as i32;
            let safe_pct = ((safe_res as u64 * 100) / res_total as u64) as i32;
            let edu_pct = ((educated_residents as u64 * 100) / res_total as u64).min(100) as i32;
            let avg_lv = (lv_weighted / res_total as u64) as i32;
            let avg_pol = (pol_weighted / res_total as u64) as i32;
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
                + (7 - world.tax_rate as i32) * 3
                - (world.unemployment_rate as i32) / 3
                - congestion_penalty
                + (avg_lv - 50) / 5
                - avg_pol / 5;
            world.happiness = h.clamp(0, 100) as u8;
        }
    }
}
