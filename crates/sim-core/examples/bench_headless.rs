//! Headless release benchmark for sim-core (v3 multi-tile footprints on 256x256 and 1024x1024).
//!
//! Run: `cargo run --release -p sim-core --example bench_headless`

use std::time::Instant;

use sim_core::{Command, TileKind, World};

pub fn seed_benchmark_city(width: usize, height: usize, seed: u64) -> World {
    let mut w = World::with_terrain(width, height, seed);
    w.funds = 5_000_000;

    // Place a clean v3 city district in the northern/southern buildable bands away from the river
    let try_build = |w: &mut World, x: usize, y: usize, bw: u16, bh: u16, floors: u8, kind: TileKind| {
        let _ = w.apply_command(Command::Build {
            x,
            y,
            w: bw,
            h: bh,
            floors,
            kind,
        });
    };

    // Find a river-adjacent tile for a WaterPump (6x6)
    let mut pump_placed = false;
    for y in 0..height.saturating_sub(8) {
        for x in 0..width.saturating_sub(8) {
            if w.get_tile(x, y).is_some_and(|t| t.kind == TileKind::Empty)
                && y + 6 < height
                && w.get_tile(x, y + 6)
                    .is_some_and(|t| t.kind == TileKind::Water)
            {
                try_build(&mut w, x, y, 6, 6, 1, TileKind::WaterPump);
                if w.get_tile(x, y).is_some_and(|t| t.kind == TileKind::WaterPump) {
                    pump_placed = true;
                    break;
                }
            }
        }
        if pump_placed {
            break;
        }
    }

    // Core utility & civic district near (8, 8)
    try_build(&mut w, 8, 8, 12, 12, 1, TileKind::PowerPlant);
    try_build(&mut w, 22, 8, 4, 4, 1, TileKind::WaterTower);
    try_build(&mut w, 28, 8, 8, 8, 2, TileKind::School);
    try_build(&mut w, 38, 8, 8, 8, 2, TileKind::FireStation);
    try_build(&mut w, 48, 8, 8, 8, 1, TileKind::Park);
    try_build(&mut w, 20, 8, 1, 1, 1, TileKind::FireHydrant);

    // East-west Highway & Avenue corridors
    let corridor_len = (width.saturating_sub(16)).min(240) as u16;
    if corridor_len >= 48 {
        try_build(&mut w, 8, 22, corridor_len, 12, 1, TileKind::Highway);
        try_build(&mut w, 8, 50, corridor_len, 8, 1, TileKind::Avenue);
        try_build(&mut w, 8, 72, corridor_len, 4, 1, TileKind::Road);
    }

    // ZoneR / ZoneC / ZoneI clusters along the corridors
    let mut x = 8usize;
    let mut idx = 0usize;
    while x + 16 < width.min(248) {
        let kind = match idx % 4 {
            0 | 1 => TileKind::ZoneR,
            2 => TileKind::ZoneC,
            _ => TileKind::ZoneI,
        };
        let floors = match kind {
            TileKind::ZoneR => 4,
            TileKind::ZoneC => 3,
            _ => 2,
        };
        try_build(&mut w, x, 36, 12, 12, floors, kind);
        try_build(&mut w, x, 60, 10, 10, floors, kind);
        if idx % 3 == 0 {
            try_build(&mut w, x + 12, 36, 1, 1, 1, TileKind::FireHydrant);
        }
        x += 16;
        idx += 1;
    }

    w
}

struct BenchResult {
    map: String,
    buildings: usize,
    ticks: u64,
    total_ms: f64,
    ms_per_tick: f64,
    ticks_per_sec: f64,
    residents: u32,
    funds: i64,
    avg_congestion: u8,
}

fn run_scenario(size: usize, seed: u64, warmup: u32, ticks: u32) -> BenchResult {
    let mut w = seed_benchmark_city(size, size, seed);
    w.step(warmup);

    let start = Instant::now();
    w.step(ticks);
    let elapsed = start.elapsed();

    let total_ms = elapsed.as_secs_f64() * 1000.0;
    let ticks_u64 = ticks as u64;
    BenchResult {
        map: format!("{size}x{size}"),
        buildings: w.buildings.len(),
        ticks: ticks_u64,
        total_ms,
        ms_per_tick: total_ms / (ticks_u64.max(1) as f64),
        ticks_per_sec: (ticks_u64 as f64) / elapsed.as_secs_f64().max(1e-9),
        residents: w.residents,
        funds: w.funds,
        avg_congestion: w.avg_congestion,
    }
}

fn main() {
    let scenarios = [(256usize, 50u32, 300u32), (1024usize, 20u32, 100u32)];
    let results: Vec<BenchResult> = scenarios
        .iter()
        .map(|&(size, warmup, ticks)| run_scenario(size, 42, warmup, ticks))
        .collect();

    println!(
        "{:<10} {:>9} {:>6} {:>11} {:>9} {:>10} {:>10} {:>10} {:>13}",
        "Map", "Buildings", "Ticks", "Total (ms)", "ms/tick", "ticks/sec", "Residents", "Funds", "AvgCongestion"
    );
    for r in &results {
        println!(
            "{:<10} {:>9} {:>6} {:>11.2} {:>9.3} {:>10.1} {:>10} {:>10} {:>13}",
            r.map,
            r.buildings,
            r.ticks,
            r.total_ms,
            r.ms_per_tick,
            r.ticks_per_sec,
            r.residents,
            r.funds,
            r.avg_congestion
        );
    }
}
