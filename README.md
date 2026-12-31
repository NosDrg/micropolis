# Micropolis v3 — Deterministic Rust Urban Simulation Engine

A high-performance, headless-first urban simulation engine in Rust built for **100% deterministic, integer-only** execution (no `f32`, explicit `ChaCha8Rng` seeding, minimal dependencies: `serde`, `serde_json`, `rand`, `rand_chacha`). Designed for AI agents, batch experiments, and decoupled visualizers.

## v3 Architecture Highlights

- **`1024x1024` Scale (`1 tile = 1 meter`) & Multi-Tile `Building`s**:
  - Compact `Tile` grid paired with `World::buildings: Vec<Building>` (`w x h` footprints + `floors`).
  - Enforced footprint rules: fixed infrastructure (`FireHydrant 1x1`, `WaterTower 4x4`, `WaterPump 6x6`, `PowerPlant 12x12`), fixed-width roads (`Road 4m`, `Avenue 8m`, `Highway 12m`, `Bridge 4/8/12m <= 96m`), and min–max zones/services/dams (`ZoneR/C/I 6..=24` with `1..=30` floors, `Park 4..=48`, `School/FireStation 8..=20` with `1..=4` floors, `HydroDam 4..=8 x 8..=48`).
  - `UpgradeFloors` retrofitting with mobilization fee + 35% retrofit premium + high-rise surcharge (`floors > 5`), guaranteeing direct construction is strictly cheaper than incremental floor upgrades.
- **Spatial Optimization for Large Maps**:
  - **`8x8` `CoarseGrid`** (`128x128` coarse cells on `1024x1024`) for wind-skewed `pollution` diffusion and `land_value`.
  - **Active Chunks** (`active_hydro_chunks`, `active_fire_chunks`) with 1-chunk halos and O(chunks) early exit when dry or unburned.
  - **Building-Level Traffic & `RouteCache`**: aggregated `trip_volume` per `ZoneR` building, transient `BTreeMap` A* route cache invalidated on `road_version` changes, flooding, or heavy congestion (`>= 120`), and O(dirty) traffic/congestion updates across `Road`, `Avenue`, `Highway`, and `Bridge`.
- **Core Simulation Systems**:
  - Seasonal `weather`, pure-integer sloped highland rivers & `HydroDam` power generation, voltage-drop power grids with tiered load shedding, elevation-pressurized water networks (`min_water_pressure = 10 + 2 * floors`) & `WaterTower` storage, road-dispatched `FireStation` + watered `FireHydrant` (`-8`/tick, radius `8`), and building-level RCI demand, taxes, bonds, `School` coverage, and population-weighted `happiness`.
- **`SaveFile v3` Serialization**:
  - Versioned JSON save/load (`SAVE_VERSION = 3`) with invariant checks (`CoarseGrid` dimensions, `building_id` referential integrity) and bit-exact post-reload determinism.

## Workspace Layout

| Path | Description |
| --- | --- |
| `crates/sim-core` | Headless deterministic simulation engine (`building`, `tile`, `world`, `command`, `terrain`, `weather`, `hydrology`, `fire`, `systems`, `traffic`) + `bench_headless` & `stress_1000_ticks`. |
| `crates/sim-api` | JSON session API (`Session`, `ActionAck`, `CitySummary`, `RegionView`, lightweight `WorldSnapshot` with `buildings` & `coarse_layers`) and the `sim-cli` NDJSON binary. |
| `SPEC.md` | Complete technical specification of data structures, execution order, formulas, and constants. |
| `scripts/` | Helper scripts and automation utilities. |

## Quick Start & Commands

Run the full workspace test suite:

```bash
cargo test --workspace
```

Run the headless release benchmark (`256x256` and `1024x1024` populated v3 maps; optional `--ticks <N>` overrides measured ticks):

```bash
cargo run --release -p sim-core --example bench_headless
```

Launch the local HTTP Canvas 2D visualizer (`sim-web`):

```bash
cargo run --release -p sim-api --bin sim-web -- --width 256 --height 256
```

### Headless CLI (`sim-cli`)

`sim-cli` reads NDJSON commands (single `Command` or JSON array per line) from `stdin` or `--input`, and emits `CitySummary` JSON lines to `stdout`.

```bash
# Build v3 multi-tile structures, upgrade floors, step 50 ticks, and save SaveFile v3 JSON
printf '%s\n' \
  '{"Build":{"x":0,"y":0,"w":12,"h":12,"floors":1,"kind":"PowerPlant"}}' \
  '{"Build":{"x":12,"y":0,"w":6,"h":6,"floors":1,"kind":"ZoneR"}}' \
  '{"UpgradeFloors":{"building_id":2,"target_floors":4}}' \
  '{"Build":{"x":12,"y":6,"w":24,"h":4,"floors":1,"kind":"Road"}}' \
  '{"Step":{"ticks":50}}' \
| cargo run --bin sim-cli -- --width 64 --height 64 --seed 42 --every 25 --save city_v3.json

# Resume deterministically from saved SaveFile v3 JSON
echo '{"Step":{"ticks":50}}' | cargo run --bin sim-cli -- --load city_v3.json --every 25
```

## Documentation

See [SPEC.md](SPEC.md) for the full v3 simulation rules, `World::step()` execution order, footprint constraints, formulas, and `sim-api` / `sim-cli` contracts.
