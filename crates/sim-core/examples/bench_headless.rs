//! Headless release benchmark for sim-core (v3 multi-tile footprints on 256x256 and 1024x1024).
//!
//! Run:
//!   `cargo run --release -p sim-core --example bench_headless`
//!   `cargo run --release -p sim-core --example bench_headless -- --ticks 50`

use std::time::Instant;

use sim_core::{Command, StepTimings, TileKind, World};

fn parse_ticks_override() -> Option<u64> {
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--ticks" {
            let val = args
                .next()
                .expect("expected integer value after --ticks");
            let parsed: u64 = val
                .parse()
                .unwrap_or_else(|_| panic!("invalid --ticks value: {val}"));
            assert!(parsed > 0, "--ticks must be greater than 0");
            return Some(parsed);
        }
        if let Some(val) = arg.strip_prefix("--ticks=") {
            let parsed: u64 = val
                .parse()
                .unwrap_or_else(|_| panic!("invalid --ticks value: {val}"));
            assert!(parsed > 0, "--ticks must be greater than 0");
            return Some(parsed);
        }
    }
    None
}

fn try_build(
    w: &mut World,
    x: usize,
    y: usize,
    bw: u16,
    bh: u16,
    floors: u8,
    kind: TileKind,
) -> bool {
    w.apply_command(Command::Build {
        x,
        y,
        w: bw,
        h: bh,
        floors,
        kind,
    })
    .is_ok()
}

fn rect_is_kind(w: &World, x: usize, y: usize, bw: usize, bh: usize, kind: TileKind) -> bool {
    if x + bw > w.width || y + bh > w.height {
        return false;
    }
    for dy in 0..bh {
        for dx in 0..bw {
            match w.get_tile(x + dx, y + dy) {
                Some(t) if t.kind == kind && t.building_id.is_none() => {}
                _ => return false,
            }
        }
    }
    true
}

fn place_horizontal_corridor(w: &mut World, y: usize, height: u16, kind: TileKind, max_seg: usize) {
    let bh = height as usize;
    let min_len = bh;
    let mut x = 4usize;
    let x_end = w.width.saturating_sub(4);

    while x < x_end {
        // Dry land run -> Road / Avenue / Highway
        if rect_is_kind(w, x, y, 1, bh, TileKind::Empty) {
            let mut run = 0usize;
            while x + run < x_end
                && run < max_seg
                && rect_is_kind(w, x + run, y, 1, bh, TileKind::Empty)
            {
                run += 1;
            }
            if run >= min_len {
                try_build(w, x, y, run as u16, height, 1, kind);
            }
            x += run.max(1);
            continue;
        }

        // Water run -> Bridge (width in {4, 8, 12}, max dim <= 96)
        if rect_is_kind(w, x, y, 1, bh, TileKind::Water) {
            let mut run = 0usize;
            while x + run < x_end
                && run < 96
                && rect_is_kind(w, x + run, y, 1, bh, TileKind::Water)
            {
                run += 1;
            }
            if run >= min_len {
                try_build(w, x, y, run as u16, height, 1, TileKind::Bridge);
            }
            x += run.max(1);
            continue;
        }

        x += 1;
    }
}

fn place_vertical_road(w: &mut World, x: usize, y_start: usize, y_end: usize, max_seg: usize) {
    let bw = 4usize;
    let mut y = y_start;
    while y < y_end {
        if rect_is_kind(w, x, y, bw, 1, TileKind::Empty) {
            let mut run = 0usize;
            while y + run < y_end
                && run < max_seg
                && rect_is_kind(w, x, y + run, bw, 1, TileKind::Empty)
            {
                run += 1;
            }
            if run >= bw {
                try_build(w, x, y, bw as u16, run as u16, 1, TileKind::Road);
            }
            y += run.max(1);
            continue;
        }

        if rect_is_kind(w, x, y, bw, 1, TileKind::Water) {
            let mut run = 0usize;
            while y + run < y_end
                && run < 96
                && rect_is_kind(w, x, y + run, bw, 1, TileKind::Water)
            {
                run += 1;
            }
            if run >= bw {
                try_build(w, x, y, bw as u16, run as u16, 1, TileKind::Bridge);
            }
            y += run.max(1);
            continue;
        }

        y += 1;
    }
}

/// Seed a deterministic, dense v3 city that scales with map dimensions:
/// - `256x256`: ~80–150 buildings
/// - `1024x1024`: 500–800 buildings spread across the map with non-zero traffic congestion.
pub fn seed_dense_city(width: usize, height: usize, seed: u64) -> World {
    let mut w = World::with_terrain(width, height, seed);
    w.funds = 50_000_000;

    let cell = if width >= 512 { 128usize } else { 64usize };
    let max_road_seg = cell;

    // 1. Place WaterPumps (6x6) adjacent to Water along the river, spaced across x.
    let pump_stride = (width / 8).max(32);
    let mut px = 4usize;
    while px + 6 < width.saturating_sub(4) {
        let mut placed = false;
        for py in 4..height.saturating_sub(12) {
            if rect_is_kind(&w, px, py, 6, 6, TileKind::Empty) {
                let touches_water = (0..6).any(|d| {
                    w.get_tile(px + d, py + 6)
                        .is_some_and(|t| t.kind == TileKind::Water)
                        || (py > 0
                            && w.get_tile(px + d, py - 1)
                                .is_some_and(|t| t.kind == TileKind::Water))
                });
                if touches_water && try_build(&mut w, px, py, 6, 6, 1, TileKind::WaterPump) {
                    // Place a PowerPlant adjacent to the pump so it is guaranteed powered
                    if !try_build(&mut w, px + 6, py, 12, 12, 1, TileKind::PowerPlant) {
                        let _ = try_build(&mut w, px, py.saturating_sub(12), 12, 12, 1, TileKind::PowerPlant);
                    }
                    placed = true;
                    break;
                }
            }
        }
        px += if placed { pump_stride } else { 16 };
    }

    // 2. Lay out horizontal arterial Avenue/Highway corridors and connecting vertical Roads.
    let num_rows = (height.saturating_sub(8)) / cell;
    let num_cols = (width.saturating_sub(8)) / cell;

    for gy in 0..num_rows {
        let y = 4 + gy * cell;
        let (road_h, kind) = if gy % 2 == 0 {
            (8u16, TileKind::Avenue)
        } else {
            (12u16, TileKind::Highway)
        };
        place_horizontal_corridor(&mut w, y, road_h, kind, max_road_seg);
    }

    for gx in 0..num_cols {
        let x = 4 + gx * cell;
        for gy in 0..num_rows {
            let road_h = if gy % 2 == 0 { 8usize } else { 12usize };
            let y_start = 4 + gy * cell + road_h;
            let y_end = (4 + (gy + 1) * cell).min(height.saturating_sub(4));
            if y_end > y_start + 4 {
                place_vertical_road(&mut w, x, y_start, y_end, max_road_seg);
            }
        }
    }

    // 3. Populate city blocks with multi-tile v3 buildings, separating ZoneR from ZoneC/ZoneI
    //    clusters along shared corridors to drive real A* commuter traffic & congestion.
    for gy in 0..num_rows {
        let road_h = if gy % 2 == 0 { 8usize } else { 12usize };
        let block_y = 4 + gy * cell + road_h;

        for gx in 0..num_cols {
            let block_x = 4 + gx * cell + 4;
            if block_x + 48 >= width || block_y + 36 >= height {
                continue;
            }

            // Separate ZoneR clusters from ZoneC and ZoneI along shared corridors
            let district_kind = match (gx + gy * 2) % 3 {
                0 => TileKind::ZoneR,
                1 => TileKind::ZoneC,
                _ => TileKind::ZoneI,
            };

            // Place a local PowerPlant in the district so adjacent buildings are powered
            try_build(&mut w, block_x, block_y, 12, 12, 1, TileKind::PowerPlant);

            // Row 1 directly adjacent to the horizontal corridor (y = block_y)
            let mut cx = block_x + 12;
            let row_end = (4 + (gx + 1) * cell).min(width.saturating_sub(4));
            let mut slot = 0usize;

            while cx + 12 <= row_end {
                let (bw, bh, floors, kind) = if slot == 0 && (gx + gy) % 2 == 0 {
                    (8u16, 8u16, 2u8, TileKind::School)
                } else if slot == 1 && (gx + gy) % 3 == 0 {
                    (8u16, 8u16, 2u8, TileKind::FireStation)
                } else {
                    let dim = if (gx + gy + slot) % 2 == 0 { 10u16 } else { 12u16 };
                    let fl = match district_kind {
                        TileKind::ZoneR => (3 + ((gx + gy + slot) % 6)) as u8, // 3..=8
                        TileKind::ZoneC => (3 + ((gx + slot) % 4)) as u8,      // 3..=6
                        _ => (2 + ((gy + slot) % 4)) as u8,                    // 2..=5
                    };
                    (dim, dim, fl, district_kind)
                };

                try_build(&mut w, cx, block_y, bw, bh, floors, kind);
                cx += bw as usize;
                slot += 1;

                // Keep 256x256 within ~80-150 buildings and 1024x1024 within ~500-800 buildings
                let max_slots = if width >= 512 { 5 } else { 3 };
                if slot >= max_slots {
                    break;
                }
            }

            // Secondary utility/civic strip directly below the PowerPlant (touching vertical Road)
            let sub_y = block_y + 12;
            if sub_y + 12 < 4 + (gy + 1) * cell {
                try_build(&mut w, block_x, sub_y, 4, 4, 1, TileKind::WaterTower);
                try_build(&mut w, block_x + 4, sub_y, 1, 1, 1, TileKind::FireHydrant);
                if (gx + gy) % 2 == 1 {
                    try_build(&mut w, block_x + 6, sub_y, 8, 8, 1, TileKind::Park);
                } else {
                    let fl = if district_kind == TileKind::ZoneR { 6 } else { 4 };
                    try_build(&mut w, block_x, sub_y + 4, 10, 10, fl, district_kind);
                }
            }
        }
    }

    w
}

struct BenchResult {
    scenario: String,
    buildings: usize,
    ticks: u64,
    avg_ms: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    ticks_per_sec: f64,
    residents: u32,
    avg_congestion: u8,
    timings: StepTimings,
}

fn percentile_ms(sorted_ns: &[u64], pct: f64) -> f64 {
    if sorted_ns.is_empty() {
        return 0.0;
    }
    let rank = ((pct / 100.0) * (sorted_ns.len() as f64)).ceil() as usize;
    let idx = rank.saturating_sub(1).min(sorted_ns.len() - 1);
    (sorted_ns[idx] as f64) / 1_000_000.0
}

fn inject_disaster(w: &mut World) {
    // 1. Power Deficit: deterministically bulldoze ~40% of PowerPlants by building_id
    let mut plants: Vec<(u32, usize, usize)> = w
        .buildings
        .iter()
        .filter(|b| b.kind == TileKind::PowerPlant)
        .map(|b| (b.id, b.x, b.y))
        .collect();
    plants.sort_unstable_by_key(|p| p.0);
    for (i, &(_, x, y)) in plants.iter().enumerate() {
        if i % 5 == 0 || i % 5 == 2 {
            let _ = w.apply_command(Command::Bulldoze { x, y });
        }
    }

    // 2. Active Fires: ignite 10 deterministic zone buildings spread across districts
    let mut flammable: Vec<(u32, usize, usize)> = w
        .buildings
        .iter()
        .filter(|b| matches!(b.kind, TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI))
        .map(|b| (b.id, b.x, b.y))
        .collect();
    flammable.sort_unstable_by_key(|b| b.0);
    let step = (flammable.len() / 10).max(1);
    let mut ignited = 0usize;
    let mut idx = 0usize;
    while ignited < 10 && idx < flammable.len() {
        let (_, x, y) = flammable[idx];
        let _ = w.ignite(x, y, 75);
        ignited += 1;
        idx += step;
    }

    // 3. Heavy Rain / Flood Pressure + wind
    w.rain_intensity = 4;
    w.set_wind(1, 0);
}

fn run_scenario(
    scenario: &str,
    size: usize,
    seed: u64,
    warmup: u32,
    ticks: u64,
    disaster: bool,
) -> BenchResult {
    let mut w = seed_dense_city(size, size, seed);
    w.step(warmup);
    if disaster {
        inject_disaster(&mut w);
    }

    let mut timings = StepTimings::default();
    let mut per_tick_ns = Vec::with_capacity(ticks as usize);
    let start = Instant::now();
    for _ in 0..ticks {
        let t0 = Instant::now();
        let st = w.step_profiled();
        let dt_ns = t0.elapsed().as_nanos() as u64;
        timings.add_assign(st);
        per_tick_ns.push(dt_ns);
    }
    let elapsed = start.elapsed();

    per_tick_ns.sort_unstable();
    let total_ms = elapsed.as_secs_f64() * 1000.0;
    let avg_ms = total_ms / (ticks.max(1) as f64);
    BenchResult {
        scenario: scenario.to_string(),
        buildings: w.buildings.len(),
        ticks,
        avg_ms,
        p50_ms: percentile_ms(&per_tick_ns, 50.0),
        p95_ms: percentile_ms(&per_tick_ns, 95.0),
        p99_ms: percentile_ms(&per_tick_ns, 99.0),
        max_ms: percentile_ms(&per_tick_ns, 100.0),
        ticks_per_sec: (ticks as f64) / elapsed.as_secs_f64().max(1e-9),
        residents: w.residents,
        avg_congestion: w.avg_congestion,
        timings,
    }
}

fn print_breakdown(r: &BenchResult) {
    let ticks_f = r.ticks.max(1) as f64;
    let total_ns = r.timings.total_ns().max(1) as f64;
    let rows = [
        ("hydrology", r.timings.hydrology_ns),
        ("power", r.timings.power_ns),
        ("water", r.timings.water_ns),
        ("fire", r.timings.fire_ns),
        ("traffic", r.timings.traffic_ns),
        ("environment", r.timings.environment_ns),
        ("economy", r.timings.economy_ns),
        ("TOTAL", r.timings.total_ns()),
    ];

    println!("\nPer-System Breakdown ({}, {} ticks):", r.scenario, r.ticks);
    println!(
        "{:<14} {:>14} {:>14} {:>10}",
        "System", "Avg (ms/tick)", "Avg (us/tick)", "% of tick"
    );
    for (name, ns) in rows {
        let avg_ms = (ns as f64) / ticks_f / 1_000_000.0;
        let avg_us = (ns as f64) / ticks_f / 1_000.0;
        let pct = (ns as f64) * 100.0 / total_ns;
        println!("{:<14} {:>14.3} {:>14.1} {:>9.1}%", name, avg_ms, avg_us, pct);
    }
}

fn main() {
    let ticks_override = parse_ticks_override();
    let scenarios = [
        ("256x256", 256usize, 50u32, 300u64, false),
        ("1024x1024 Normal", 1024usize, 20u32, 100u64, false),
        ("1024x1024 Disaster", 1024usize, 20u32, 100u64, true),
    ];

    let results: Vec<BenchResult> = scenarios
        .iter()
        .map(|&(name, size, warmup, default_ticks, disaster)| {
            let ticks = ticks_override.unwrap_or(default_ticks);
            run_scenario(name, size, 42, warmup, ticks, disaster)
        })
        .collect();

    println!(
        "{:<19} {:>9} {:>6} {:>8} {:>8} {:>8} {:>8} {:>8} {:>10} {:>10} {:>13}",
        "Scenario",
        "Buildings",
        "Ticks",
        "Avg (ms)",
        "P50 (ms)",
        "P95 (ms)",
        "P99 (ms)",
        "Max (ms)",
        "ticks/sec",
        "Residents",
        "AvgCongestion"
    );
    for r in &results {
        println!(
            "{:<19} {:>9} {:>6} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>8.3} {:>10.1} {:>10} {:>13}",
            r.scenario,
            r.buildings,
            r.ticks,
            r.avg_ms,
            r.p50_ms,
            r.p95_ms,
            r.p99_ms,
            r.max_ms,
            r.ticks_per_sec,
            r.residents,
            r.avg_congestion
        );
    }

    for r in &results {
        print_breakdown(r);
    }

    // Verify 1024x1024 Normal stress scenario invariants
    let large = results
        .iter()
        .find(|r| r.scenario == "1024x1024 Normal")
        .expect("1024x1024 Normal scenario missing");
    assert!(
        large.buildings >= 500,
        "expected >= 500 buildings on 1024x1024 Normal, got {}",
        large.buildings
    );
    assert!(
        large.residents > 0,
        "expected residents > 0 on 1024x1024 Normal, got {}",
        large.residents
    );
}
