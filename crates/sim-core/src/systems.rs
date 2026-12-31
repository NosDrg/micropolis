use std::cmp::Ordering;
use std::collections::BinaryHeap;

use rand::Rng;

use crate::tile::{is_service_active, Tile, TileKind};
use crate::world::World;

pub const PLANT_CAPACITY: u32 = 100;
pub const MIN_VOLTAGE: u8 = 60;
pub const DROP_LINE: u8 = 2;
pub const DROP_ZONE: u8 = 4;
pub const PUMP_PRESSURE: u8 = 100;
pub const MIN_PRESSURE: u8 = 20;
pub const PUMP_CAPACITY: usize = 60;
pub const FRICTION_FLAT: u8 = 2;
pub const FRICTION_DOWN: u8 = 1;
pub const UPHILL_PENALTY: u8 = 15;
pub const POLLUTION_RADIUS: i32 = 4;
pub const BASE_LAND_VALUE: u8 = 50;
pub const MAX_DENSITY: u8 = 5;
pub const ZONE_GROWTH_INTERVAL: u64 = 5;
pub const ECONOMY_INTERVAL: u64 = 10;
pub const SCHOOL_CAPACITY: u32 = 80;
pub const SCHOOL_RADIUS: usize = 5;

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
            | TileKind::Road
            | TileKind::Avenue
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
        TileKind::WaterPump | TileKind::FireStation | TileKind::School => 1,
        TileKind::ZoneR => 2,
        TileKind::ZoneC | TileKind::ZoneI => 3,
        _ => 0,
    }
}

fn tile_power_demand(tile: &Tile, temperature: i8) -> u32 {
    let hvac = if temperature >= 32 || temperature <= 5 {
        2
    } else {
        0
    };
    match tile.kind {
        TileKind::WaterPump => 5,
        TileKind::FireStation | TileKind::School => 4,
        TileKind::ZoneR | TileKind::ZoneC => 1 + (tile.density as u32) * 2 + hvac,
        TileKind::ZoneI => 1 + (tile.density as u32) * 2,
        _ => 0,
    }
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
    let mut plants = std::mem::take(&mut world.scratch.plants);
    let mut queue = std::mem::take(&mut world.scratch.queue);

    for start in 0..n {
        if comp_visited[start] || !is_power_conductive(world.tiles[start].kind) {
            continue;
        }

        comp_tiles.clear();
        plants.clear();
        queue.clear();
        comp_visited[start] = true;
        queue.push_back(start);

        while let Some(idx) = queue.pop_front() {
            comp_tiles.push(idx);
            let t = world.tiles[idx];
            if (t.kind == TileKind::PowerPlant
                && t.water_depth < crate::hydrology::POWER_FLOOD_THRESHOLD
                && t.fire_intensity < crate::fire::POWER_FIRE_THRESHOLD)
                || (t.kind == TileKind::HydroDam
                    && t.hydro_output > 0
                    && t.fire_intensity < crate::fire::POWER_FIRE_THRESHOLD)
            {
                plants.push(idx);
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
            for (slot, &p_idx) in plants.iter().enumerate() {
                if !tripped[slot] {
                    best_voltage[p_idx] = 100;
                    source_plant[p_idx] = Some(slot);
                    open.push(VoltageNode {
                        voltage: 100,
                        tile_idx: p_idx,
                        plant_slot: slot,
                    });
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
                let (x, y) = (tile_idx % w, tile_idx / w);
                for (nx, ny) in neighbors(w, h, x, y) {
                    let ni = ny * w + nx;
                    let nk = world.tiles[ni].kind;
                    if !is_power_conductive(nk) {
                        continue;
                    }
                    let drop = match nk {
                        TileKind::PowerLine | TileKind::PowerPlant | TileKind::HydroDam => {
                            DROP_LINE
                        }
                        _ => DROP_ZONE,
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

            let mut resolved_max_tier: Option<u8> = None;
            let mut assigned_load = vec![0u32; plants.len()];
            for shed_stage in 0u8..=2 {
                let max_tier = 3 - shed_stage;
                assigned_load.fill(0);
                for &idx in &comp_tiles {
                    let v = best_voltage[idx];
                    if v >= MIN_VOLTAGE && consumer_tier(world.tiles[idx].kind) <= max_tier {
                        if let Some(slot) = source_plant[idx] {
                            let demand = tile_power_demand(&world.tiles[idx], world.temperature);
                            if demand > 0 {
                                assigned_load[slot] += demand * 100 / (v as u32);
                            }
                        }
                    }
                }
                let overloaded = assigned_load.iter().enumerate().any(|(slot, &load)| {
                    let cap = if world.tiles[plants[slot]].kind == TileKind::HydroDam {
                        world.tiles[plants[slot]].hydro_output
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
                break;
            }

            let mut any_tripped = false;
            for (slot, &load) in assigned_load.iter().enumerate() {
                let cap = if world.tiles[plants[slot]].kind == TileKind::HydroDam {
                    world.tiles[plants[slot]].hydro_output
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
    world.scratch.plants = plants;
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

    let (w, h) = (world.width, world.height);
    let mut active_pumps = std::mem::take(&mut world.scratch.active_pumps);
    active_pumps.clear();
    for y in 0..h {
        for x in 0..w {
            let t = world.tiles[y * w + x];
            if t.kind == TileKind::WaterPump
                && t.powered
                && neighbors(w, h, x, y)
                    .any(|(nx, ny)| world.tiles[ny * w + nx].kind == TileKind::Water)
            {
                active_pumps.push(y * w + x);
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

    for (slot, &p_idx) in active_pumps.iter().enumerate() {
        open.push(PressureNode {
            pressure: PUMP_PRESSURE,
            tile_idx: p_idx,
            pump_slot: slot,
        });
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
        let (x, y) = (tile_idx % w, tile_idx / w);
        for (nx, ny) in neighbors(w, h, x, y) {
            let ni = ny * w + nx;
            if finalized[ni] || !is_water_conductive(world.tiles[ni].kind) {
                continue;
            }
            let v_elev = world.tiles[ni].elevation;
            let drop = if v_elev > u_elev {
                FRICTION_FLAT.saturating_add((v_elev - u_elev).saturating_mul(UPHILL_PENALTY))
            } else if v_elev == u_elev {
                FRICTION_FLAT
            } else {
                FRICTION_DOWN
            };
            let next_p = pressure.saturating_sub(drop);
            if next_p >= MIN_PRESSURE {
                open.push(PressureNode {
                    pressure: next_p,
                    tile_idx: ni,
                    pump_slot,
                });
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
                TileKind::PowerPlant => 20 * (t.density as u32 + 1),
                TileKind::ZoneI => 12 * (t.density as u32 + 1),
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
            if matches!(t.kind, TileKind::Road | TileKind::Avenue | TileKind::Bridge) {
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
                TileKind::School if is_service_active(&t) => {
                    for dy in -5isize..=5 {
                        for dx in -5isize..=5 {
                            let d = dx.abs() + dy.abs();
                            if d == 0 || d > 5 {
                                continue;
                            }
                            let tx = x as isize + dx;
                            let ty = y as isize + dy;
                            if tx >= 0 && ty >= 0 && (tx as usize) < w && (ty as usize) < h {
                                let idx = ty as usize * w + tx as usize;
                                school_bonus[idx] += if d <= 2 { 15 } else { 8 };
                            }
                        }
                    }
                }
                _ => {}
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

    for t in &world.tiles {
        match t.kind {
            TileKind::ZoneR => residents += (t.density as u32) * 10,
            TileKind::ZoneC => c_jobs += (t.density as u32) * 8,
            TileKind::ZoneI => i_jobs += (t.density as u32) * 12,
            _ => {}
        }
    }

    let jobs = c_jobs + i_jobs;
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
    let c_demand = (20 + tax_mod + ((residents / 10).min(50) as i16) - ((c_jobs / 8).min(50) as i16))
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
    let (w, h) = (world.width, world.height);

    recompute_population_and_demand(world);

    if world.tick > 0 && world.tick % ZONE_GROWTH_INTERVAL == 0 {
        let (mut r_tot, mut c_tot, mut i_tot) = (0i32, 0i32, 0i32);
        for t in &world.tiles {
            match t.kind {
                TileKind::ZoneR => r_tot += t.density as i32 + 1,
                TileKind::ZoneC => c_tot += t.density as i32 + 1,
                TileKind::ZoneI => i_tot += t.density as i32 + 1,
                _ => {}
            }
        }

        let road_info: Vec<(bool, u8)> = (0..h)
            .flat_map(|y| (0..w).map(move |x| (x, y)))
            .map(|(x, y)| {
                let mut has_road = false;
                let mut max_traffic = 0u8;
                for (nx, ny) in neighbors(w, h, x, y) {
                    let nt = world.tiles[ny * w + nx];
                    if matches!(nt.kind, TileKind::Road | TileKind::Avenue | TileKind::Bridge) {
                        has_road = true;
                        max_traffic = max_traffic.max(nt.traffic);
                    }
                }
                (has_road, max_traffic)
            })
            .collect();

        for idx in 0..world.tiles.len() {
            let kind = world.tiles[idx].kind;
            if !matches!(kind, TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI) {
                continue;
            }
            let (has_road, adj_traffic) = road_info[idx];
            let tile = &mut world.tiles[idx];
            if !tile.powered
                || !tile.watered
                || tile.water_depth >= crate::hydrology::ZONE_FLOOD_THRESHOLD
                || world.happiness < 20
            {
                tile.density = tile.density.saturating_sub(1);
                continue;
            }
            let demand_ok = match kind {
                TileKind::ZoneR => world.r_demand > 0 && world.happiness >= 35,
                TileKind::ZoneC => world.c_demand > 0,
                TileKind::ZoneI => world.i_demand > 0,
                _ => false,
            };
            if demand_ok && tile.density < MAX_DENSITY && has_road && tile.fire_intensity == 0 {
                let rci_bonus: u32 = match kind {
                    TileKind::ZoneR if r_tot <= (c_tot + i_tot).max(1) * 2 => 30,
                    TileKind::ZoneC if c_tot <= r_tot.max(1) => 30,
                    TileKind::ZoneI if i_tot <= r_tot.max(1) => 30,
                    _ => 10,
                };
                let traffic_penalty: u32 = if kind == TileKind::ZoneR && adj_traffic > 15 {
                    25
                } else {
                    0
                };
                let chance = ((tile.land_value as u32 / 2) + rci_bonus)
                    .saturating_sub(traffic_penalty)
                    .clamp(5, 95);
                if world.rng.gen_range(0..100) < chance {
                    tile.density += 1;
                }
            }
        }

        recompute_population_and_demand(world);
    }

    if world.tick > 0 && world.tick % ECONOMY_INTERVAL == 0 {
        let mut base_tax: i64 = 0;
        let mut upkeep: i64 = 0;

        for t in &world.tiles {
            match t.kind {
                TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI => {
                    base_tax += (t.density as i64 + 1) * 5;
                }
                TileKind::Road | TileKind::Park => upkeep += 1,
                TileKind::Avenue => upkeep += 2,
                TileKind::Bridge => upkeep += 3,
                TileKind::PowerPlant => upkeep += 15,
                TileKind::HydroDam => upkeep += 2,
                TileKind::WaterPump => upkeep += 10,
                TileKind::FireStation => upkeep += 5,
                TileKind::School => upkeep += 4,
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
                .tiles
                .iter()
                .map(|t| {
                    if t.kind == TileKind::ZoneR {
                        (t.density as u32) * 10
                    } else {
                        0
                    }
                })
                .collect();

            let mut educated_residents: u32 = 0;
            for s_idx in 0..(w * h) {
                let st = world.tiles[s_idx];
                if st.kind == TileKind::School && is_service_active(&st) {
                    let mut seats = SCHOOL_CAPACITY;
                    let (sx, sy) = (s_idx % w, s_idx / w);
                    let y0 = sy.saturating_sub(SCHOOL_RADIUS);
                    let y1 = (sy + SCHOOL_RADIUS).min(h - 1);
                    let x0 = sx.saturating_sub(SCHOOL_RADIUS);
                    let x1 = (sx + SCHOOL_RADIUS).min(w - 1);
                    'school: for y in y0..=y1 {
                        for x in x0..=x1 {
                            let d = x.abs_diff(sx) + y.abs_diff(sy);
                            if d == 0 || d > SCHOOL_RADIUS {
                                continue;
                            }
                            let idx = y * w + x;
                            if uneducated[idx] > 0 {
                                let take = seats.min(uneducated[idx]);
                                uneducated[idx] -= take;
                                seats -= take;
                                educated_residents += take;
                                if seats == 0 {
                                    break 'school;
                                }
                            }
                        }
                    }
                }
            }

            let mut powered_res: u32 = 0;
            let mut watered_res: u32 = 0;
            let mut safe_res: u32 = 0;
            let mut lv_weighted: u64 = 0;
            let mut pol_weighted: u64 = 0;

            for t in &world.tiles {
                if t.kind == TileKind::ZoneR && t.density > 0 {
                    let res = (t.density as u32) * 10;
                    if t.powered {
                        powered_res += res;
                    }
                    if t.watered {
                        watered_res += res;
                    }
                    if t.fire_intensity == 0
                        && t.water_depth < crate::hydrology::ZONE_FLOOD_THRESHOLD
                    {
                        safe_res += res;
                    }
                    lv_weighted += (t.land_value as u64) * (res as u64);
                    pol_weighted += (t.pollution as u64) * (res as u64);
                }
            }

            let total_res = world.residents;
            let powered_pct = ((powered_res * 100) / total_res) as i32;
            let watered_pct = ((watered_res * 100) / total_res) as i32;
            let safe_pct = ((safe_res * 100) / total_res) as i32;
            let edu_pct = ((educated_residents.min(total_res) * 100) / total_res) as i32;
            let avg_lv = (lv_weighted / total_res as u64) as i32;
            let avg_pol = (pol_weighted / total_res as u64) as i32;

            let congestion_penalty = if world.avg_congestion > 60 {
                (((world.avg_congestion as i32) - 60) / 10).min(10)
            } else {
                0
            };
            let score: i32 = 40
                + (powered_pct * 15) / 100
                + (watered_pct * 15) / 100
                + (safe_pct * 15) / 100
                + (edu_pct * 10) / 100
                + (7 - world.tax_rate as i32) * 3
                - (world.unemployment_rate as i32) / 3
                - congestion_penalty
                + (avg_lv - 50) / 5
                - avg_pol / 5;
            world.happiness = score.clamp(0, 100) as u8;
        }
    }
}
