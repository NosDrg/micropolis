//! Headless release benchmark for sim-core.
//!
//! Run: `cargo run --release -p sim-core --example bench_headless [-- --ticks <u64>]`

use std::time::Instant;

use sim_core::{Command, TileKind, World};

fn is_water(w: &World, x: usize, y: usize) -> bool {
    matches!(
        w.get_tile(x, y).map(|t| t.kind),
        Some(TileKind::Water) | Some(TileKind::HydroDam) | Some(TileKind::Bridge)
    )
}

fn adjacent_to_water(w: &World, x: usize, y: usize) -> bool {
    [
        (x.wrapping_sub(1), y),
        (x + 1, y),
        (x, y.wrapping_sub(1)),
        (x, y + 1),
    ]
    .into_iter()
    .any(|(nx, ny)| nx < w.width && ny < w.height && is_water(w, nx, ny))
}

/// Deterministically seeds an active city on procedural terrain.
pub fn seed_benchmark_city(width: usize, height: usize, seed: u64) -> World {
    let mut w = World::with_terrain(width, height, seed);
    w.funds = 50_000;

    // Grade buildable land to a gentle plateau (elevation <= 2) so pumped water pressure
    // can reach the whole city without exceeding the uphill friction cutoff.
    for y in 0..height {
        for x in 0..width {
            let t = *w.get_tile(x, y).unwrap();
            if t.kind != TileKind::Water && t.elevation > 2 {
                w.set_elevation(x, y, 2).unwrap();
            }
        }
    }

    let build = |w: &mut World, x: usize, y: usize, kind: TileKind| {
        w.apply_command(Command::Build { x, y, kind })
            .expect("benchmark placement must succeed");
    };

    // River infrastructure: one HydroDam on the first elevated river tile, Bridges on every
    // river tile lying on a road row (y % 6 == 0) so the road grid crosses the river.
    let mut dam_placed = false;
    for x in 0..width {
        for y in 0..height {
            let t = *w.get_tile(x, y).unwrap();
            if t.kind != TileKind::Water {
                continue;
            }
            if y % 6 == 0 {
                build(&mut w, x, y, TileKind::Bridge);
            } else if !dam_placed && t.elevation > 0 && x > 2 && x + 3 < width {
                build(&mut w, x, y, TileKind::HydroDam);
                dam_placed = true;
            }
        }
    }

    // Land use grid: road rows every 6 tiles (Avenue every 12), zone blocks between.
    let mut pump_counter = 0usize;
    for y in 0..height {
        for x in 0..width {
            if is_water(&w, x, y) {
                continue;
            }
            let kind = if y % 6 == 0 {
                if y % 12 == 0 { TileKind::Avenue } else { TileKind::Road }
            } else if adjacent_to_water(&w, x, y) {
                pump_counter += 1;
                match pump_counter % 4 {
                    1 => TileKind::WaterPump,
                    2 => TileKind::PowerPlant,
                    3 => TileKind::Park,
                    _ => TileKind::ZoneC,
                }
            } else {
                let (bx, by) = (x % 12, y % 6);
                match (bx, by) {
                    (0, 3) => TileKind::PowerPlant,
                    (6, 3) => TileKind::PowerPlant,
                    (3, 1) if (x / 12 + y / 6) % 3 == 0 => TileKind::School,
                    (9, 1) if (x / 12 + y / 6) % 3 == 1 => TileKind::FireStation,
                    (5, _) | (11, _) => TileKind::Road,
                    _ => match (x / 12 + y / 6) % 4 {
                        0 | 1 => TileKind::ZoneR,
                        2 => TileKind::ZoneC,
                        _ => TileKind::ZoneI,
                    },
                }
            };
            build(&mut w, x, y, kind);
        }
    }
    w
}

struct BenchResult {
    name: String,
    warmup: u64,
    ticks: u64,
    total_ms: f64,
    ms_per_tick: f64,
    ticks_per_sec: f64,
    residents: u32,
    jobs: u32,
    funds: i64,
    avg_congestion: u8,
}

fn run_scenario(size: usize, seed: u64, warmup: u64, ticks: u64) -> BenchResult {
    let mut w = seed_benchmark_city(size, size, seed);
    for _ in 0..warmup {
        w.step(1);
    }
    let start = Instant::now();
    for _ in 0..ticks {
        w.step(1);
    }
    let elapsed = start.elapsed();
    let total_ms = elapsed.as_secs_f64() * 1000.0;
    BenchResult {
        name: format!("{size}x{size}"),
        warmup,
        ticks,
        total_ms,
        ms_per_tick: total_ms / ticks.max(1) as f64,
        ticks_per_sec: ticks as f64 / elapsed.as_secs_f64().max(1e-9),
        residents: w.residents,
        jobs: w.jobs,
        funds: w.funds,
        avg_congestion: w.avg_congestion,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut override_ticks: Option<u64> = None;
    let mut i = 1;
    while i < args.len() {
        if args[i] == "--ticks" {
            let v = args
                .get(i + 1)
                .and_then(|s| s.parse::<u64>().ok())
                .expect("--ticks requires a u64 value");
            override_ticks = Some(v);
            i += 2;
        } else {
            eprintln!("unknown argument: {}", args[i]);
            std::process::exit(2);
        }
    }

    let scenarios = [(32usize, 1000u64), (64usize, 500u64)];
    let results: Vec<BenchResult> = scenarios
        .iter()
        .map(|&(size, ticks)| run_scenario(size, 42, 100, override_ticks.unwrap_or(ticks)))
        .collect();

    println!(
        "{:<8} {:>7} {:>7} {:>11} {:>10} {:>12} {:>10} {:>7} {:>9} {:>8}",
        "map", "warmup", "ticks", "total_ms", "ms/tick", "ticks/sec", "residents", "jobs", "funds", "avg_cong"
    );
    for r in &results {
        println!(
            "{:<8} {:>7} {:>7} {:>11.2} {:>10.4} {:>12.1} {:>10} {:>7} {:>9} {:>8}",
            r.name,
            r.warmup,
            r.ticks,
            r.total_ms,
            r.ms_per_tick,
            r.ticks_per_sec,
            r.residents,
            r.jobs,
            r.funds,
            r.avg_congestion
        );
    }
}
