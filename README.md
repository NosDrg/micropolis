# Micropolis (Rust City Simulation Workspace)

A headless, deterministic city simulation engine in Rust with weather, hydrology, voltage-drop power grids, elevation-pressurized water networks, wind-driven fire & pollution, A* traffic, and an NDJSON CLI for AI agents and batch experiments.

## Architecture

```text
sim-cli  (crates/sim-api/src/bin/sim-cli.rs) — Headless NDJSON runner (stdin/file -> CitySummary stdout)
  └── sim-api  (crates/sim-api)              — Session, JSON commands, CitySummary, RegionView, WorldSnapshot
        └── sim-core (crates/sim-core)       — Deterministic simulation engine (ChaCha8Rng, flat grid, 8 systems)
```

## Quick Start

Run the full workspace test suite:

```bash
cargo test --workspace
```

Run the 1,000-tick release stress test:

```bash
cargo test --release --test stress_1000_ticks
```

Run the headless release benchmark (32x32 and 64x64 populated maps; optional `-- --ticks <N>` override):

```bash
cargo run --release -p sim-core --example bench_headless
```

## `sim-cli` Usage

`sim-cli` reads NDJSON commands (a single `Command` or a JSON array of `Command`s per line) from `stdin` or `--input`, and emits `CitySummary` JSON lines to `stdout`.

### Example 1: Pipe NDJSON commands with procedural terrain and periodic summaries

```bash
printf '%s\n' \
  '{"Build":{"x":2,"y":2,"kind":"PowerPlant"}}' \
  '{"Build":{"x":3,"y":2,"kind":"ZoneR"}}' \
  '{"Build":{"x":4,"y":2,"kind":"Road"}}' \
  '{"Step":{"ticks":50}}' \
| cargo run --bin sim-cli -- --width 32 --height 32 --seed 42 --terrain --every 25
```

### Example 2: Save and resume a deterministic session

```bash
# Run 50 ticks and save session state
echo '{"Step":{"ticks":50}}' | cargo run --bin sim-cli -- --terrain --seed 42 --save city.json

# Resume from city.json for another 50 ticks
echo '{"Step":{"ticks":50}}' | cargo run --bin sim-cli -- --load city.json --every 25 --save city.json
```

## Specification

See [SPEC.md](SPEC.md) for the complete simulation rules, `World::step()` execution order, data structures, numeric constants, and `sim-api` / `sim-cli` contracts.
