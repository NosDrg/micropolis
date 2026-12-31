# City Simulation Workspace Spec

## Workspace Layout
- `Cargo.toml` — Cargo workspace root (`resolver = "2"`).
- `crates/sim-core` — Headless, deterministic simulation core (`tile`, `world`, `command`, `terrain`, `weather`, `hydrology`, `fire`, `systems`, `traffic`).
- `crates/sim-api` — JSON-serializable AI/agent & snapshot API wrapping `sim-core`.

## Core Structs & Enums (`sim-core`)
- `TileKind`: `Empty`, `Water`, `Road`, `PowerLine`, `PowerPlant`, `WaterPump`, `ZoneR`, `ZoneC`, `ZoneI`, `Park`, `FireStation`, `School`.
- `Tile`: `kind`, `elevation`, `density`, `powered`, `watered`, `pollution`, `land_value`, `traffic`, `water_depth: u16`, `voltage: u8`, `water_pressure: u8`, `fire_intensity: u8`.
- `Commuter`: `home: (usize, usize)`, `work: (usize, usize)`, `path: Vec<(usize, usize)>`, `delay: u8`.
- `World`: `width`, `height`, `tiles: Vec<Tile>`, `tick: u64`, `funds: i64`, `rng: ChaCha8Rng`, `commuters: Vec<Commuter>`, `rain_intensity: u8`, `wind: (i8, i8)`, `dynamic_weather: bool`, `season: Season`, `temperature: i8`, `tax_rate: u8` (0..=20, default 7), `debt: i64` (cap `10_000`), `happiness: u8` (0..=100, default 70).
  - Deterministic RNG seeded explicitly via `World::new(w, h, seed)`.
  - Methods: `get_tile`, `set_tile`, `set_elevation`, `set_wind`, `set_dynamic_weather`, `set_temperature`, `ignite`, `with_terrain` / `generate_terrain` (deterministic value-noise heightmap `1..=5` + meandering `Water` river at `elevation = 0`), `step(&mut self, ticks: u32)`, `apply_command`, `to_json`, `from_json` (validates dimensions, `tax_rate <= 20`, `wind` in `-1..=1`).
- `Command`: `Build { x, y, kind }`, `Bulldoze { x, y }`, `Step { ticks }`, `SetTaxRate { rate }`, `IssueBond { amount }`, `RepayBond { amount }`.

## Simulation Systems (`weather.rs`, `hydrology.rs`, `fire.rs`, `systems.rs`, `traffic.rs`)
Executed every tick in `World::step()` in order:
1. `update_weather`: When `dynamic_weather` is enabled, cycles `Season` (`Spring/Summer/Autumn/Winter`) every `100` ticks and samples `temperature`, `rain_intensity`, and `wind` every `20` ticks. Temperature feeds into power (`>= 32°C` or `<= 5°C`: `+2` HVAC demand on `ZoneR/C`), hydrology (`>= 30°C`: `+1` evaporation; `<= 0°C`: halved absorption), and fire (`>= 32°C` dry: `+4` spread; `<= 5°C`: `-4`).
2. `update_hydrology`: Adds `rain_intensity` to non-`Water` tiles, applies soil absorption (`Park` -5, `Empty` -3, `ZoneR/C/I` -1, impervious 0; halved if `<= 0°C`, `+1` evaporation if `>= 30°C`), runs double-buffered downhill surface flow (`H = elevation * 10 + water_depth`), and drains `Water` sinks (`water_depth = 0`).
3. `update_power`: Per conductive connected component, runs iterative multi-source Dijkstra from non-flooded (`water_depth < 15`), non-burning (`fire_intensity < 50`), non-tripped `PowerPlant`s (`voltage = 100`, drop `2` per `PowerLine`/`PowerPlant`, `4` per other conductive tile, cutoff `< 60`). Computes effective load `demand * 100 / voltage` (`WaterPump` = 5, `FireStation`/`School` = 4, `ZoneR/C/I` = `1 + 2 * density`); plants exceeding `PLANT_CAPACITY` (`100`) trip and trigger cascading re-evaluation.
4. `update_water`: Multi-source Dijkstra from `powered` `WaterPump` tiles adjacent to `Water` (`pressure = 100`, cutoff `< 20`, capacity `60` tiles/pump) over `WaterPump`, `Road`, `ZoneR/C/I`, `FireStation`, `School`; pressure drop is `1` downhill, `2` flat, and `2 + 15 * delta_elev` uphill.
5. `update_fire`: Double-buffered fire & wind spread (`wind: (i8, i8)` in `-1..=1`). Flammable kinds (`ZoneR/C/I`, `PowerPlant`, `School`) suppress under flood/rain (`water_depth >= 5` or `rain_intensity >= 3`: -25), water pressure (`watered`: -10), or active `FireStation` (`-20` within radius `6`), else burn (`+8`, or `-15` if zone `density == 0`). Spreads at `fire_intensity >= 30` to flammable neighbors (`water_depth < 5`) biased by wind dot product; every 5 ticks `fire_intensity >= 60` reduces zone `density` by 1.
6. `update_traffic`: Every `5` ticks, spawns commuters from `ZoneR` (by `density`) to nearest reachable `ZoneC`/`ZoneI` via congestion-aware A* (`find_road_path`; roads with `water_depth >= 20` are impassable, `>= 10` add `+50` cost), accumulates road `traffic` (max `255`), and records commuter `delay` on congested roads (`traffic > 10`).
7. `update_environment`: `PowerPlant`, `ZoneI` (`density + 1`), and burning tiles (`fire_intensity > 0`) emit pollution diffused asymmetrically along `world.wind` (`dist <= 6`, `eff_dist_2x = 2 * dist - dot <= 8`); congested roads (`traffic > 15`) add `+5` local pollution; `Park` absorbs pollution within radius `2` (-25/-15/-8) and boosts `land_value` within radius `3` (+20/+12/+6); active `School` boosts `land_value` within radius `5` (+15/+8); `land_value` starts at `50`, boosted near `Water`, `Park`, `School`, reduced by `pollution`.
8. `update_zones_and_economy`:
   - Every `5` ticks: `ZoneR/C/I` grow `density` (max `5`) if `powered && watered`, `water_depth < 10`, `fire_intensity == 0`, `happiness >= 35`, and road-adjacent (weighted by `land_value`, RCI balance; high adjacent `traffic > 15` penalizes `ZoneR` growth and adds local pollution); decay if unpowered, unwatered, flooded (`water_depth >= 10`), or `happiness < 20`.
   - Every `10` ticks: `funds +=` `base_tax * tax_rate / 7` minus upkeep (`Road`/`Park`: 1, `School`: 4, `FireStation`: 5, `WaterPump`: 10, `PowerPlant`: 15) minus bond interest (`1%` of `debt`, min `1`); updates `happiness` from tax rate, active `School`s (`+3` each, cap `+15`), unserviced zones, hazards, and average zone `land_value`/`pollution`.
   - Active services (`powered && watered && water_depth < 15 && fire_intensity < 50`, demand `4`, impervious): `FireStation` (non-flammable) suppresses `-20` fire within radius `6`; `School` (flammable) boosts `land_value` within radius `5` (`+15` dist 1–2, `+8` dist 3–5).

## AI & Snapshot API (`sim-api`)
- `Session`: holds `World` + `seed` (`Session::new(w, h, seed)`).
- `apply_json_command(&mut self, json: &str) -> Result<ActionAck, String>`: accepts single or batch `Command` JSON.
- `get_summary(&self) -> CitySummary`: compact metrics (`tick`, `funds`, `population`, `rci_counts`, `unpowered_zones`, `unwatered_zones`, `congested_roads`, `avg_land_value`, `avg_pollution`).
- `inspect_region(&self, x, y, radius) -> RegionView`: bounded local tile slice.
- `get_snapshot(&self) -> WorldSnapshot`: flat arrays (`kinds`, `densities`, `powered`, `watered`, `traffic`).

## Coordinate Conventions
- 2D grid with origin `(0, 0)` at top-left; bounds `0 <= x < width`, `0 <= y < height`.
- Row-major flat storage: `index = y * width + x`.
