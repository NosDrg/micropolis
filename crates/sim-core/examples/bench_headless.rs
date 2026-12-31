//! Headless release benchmark for sim-core (v3 multi-tile footprints).
//!
//! Run: `cargo run --release -p sim-core --example bench_headless [-- --ticks <u64>]`

use std::time::Instant;

use sim_core::{Command, TileKind, World};

pub fn seed_benchmark_city(width: usize, height: usize, seed: u64) -> World {
    let mut w = World::new(width, height, seed);
    w.funds = 500_000;

    let _ = w.apply_command(Command::Build {
        x: 0,
        y: 0,
        w: 4,
        h: height as u16,
        floors: 1,
        kind: TileKind::Water,
    });
    let _ = w.apply_command(Command::Build {
        x: 4,
        y: 0,
        w: 6,
        h: 6,
        floors: 1,
        kind: TileKind::WaterPump,
    });
    let _ = w.apply_command(Command::Build {
        x: 10,
        y: 0,
        w: 12,
        h: 12,
        floors: 1,
        kind: TileKind::PowerPlant,
    });
    if width >= 48 && height >= 32 {
        let _ = w.apply_command(Command::Build {
            x: 4,
            y: 12,
            w: 40,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        });
        let _ = w.apply_command(Command::Build {
            x: 4,
            y: 16,
            w: 10,
            h: 10,
            floors: 4,
            kind: TileKind::ZoneR,
        });
        let _ = w.apply_command(Command::Build {
            x: 16,
            y: 16,
            w: 10,
            h: 10,
            floors: 3,
            kind: TileKind::ZoneC,
        });
        let _ = w.apply_command(Command::Build {
            x: 28,
            y: 16,
            w: 10,
            h: 10,
            floors: 2,
            kind: TileKind::ZoneI,
        });
    }
    w
}

fn main() {
    let start = Instant::now();
    let mut w = seed_benchmark_city(64, 64, 42);
    w.step(200);
    let elapsed = start.elapsed();
    println!(
        "64x64 200 ticks: {:.2} ms | residents={} jobs={} funds={}",
        elapsed.as_secs_f64() * 1000.0,
        w.residents,
        w.jobs,
        w.funds
    );
}
