# City Simulation Workspace Spec

## Workspace Architecture & Principles
- `Cargo.toml` — Cargo workspace root (`resolver = "2"`).
- `crates/sim-core` — Headless, deterministic simulation engine (`building`, `tile`, `world`, `command`, `terrain`, `weather`, `hydrology`, `fire`, `systems`, `traffic`).
- `crates/sim-api` — JSON-serializable agent/session API (`Session`, `ActionAck`, `CitySummary`, `RegionView`, `WorldSnapshot`).
- `crates/sim-api/src/bin/sim-cli.rs` — Headless NDJSON CLI runner (`sim-cli`).
- **Core Principles**:
  - **Determinism**: Explicit `ChaCha8Rng` seeded via `u64` (serialized with `serde1` for bit-exact save/load replay).
  - **Flat Arrays & Scratch Buffers**: Row-major `Vec<Tile>` (`index = y * width + x`, origin `(0, 0)` top-left, `0 <= x < width`, `0 <= y < height`) with reusable `#[serde(skip)]` scratch buffers.
  - **Minimal Dependencies**: Only `serde`, `serde_json`, `rand`, and `rand_chacha`.

## Core Data Structures (`sim-core` — v3 Phase 1, 1 tile = 1m)
- `TileKind` (`#[default] Empty`): `Empty`, `Water`, `Road`, `Avenue`, `Highway`, `Bridge`, `PowerLine`, `Substation`, `PowerPlant`, `HydroDam`, `WaterPump`, `WaterTower`, `WaterPipe`, `FireHydrant`, `ZoneR`, `ZoneC`, `ZoneI`, `Park`, `FireStation`, `School`, `Hospital`, `GarbageFacility`.
- `Tile` (compact): `kind: TileKind`, `elevation: u8`, `building_id: Option<u32>`, `powered: bool`, `watered: bool`, `traffic: u8`, `water_depth: u16`, `voltage: u8`, `water_pressure: u8`, `fire_intensity: u8`, `soil_moisture: u8` (`0..=100`), `congestion: u8` (`0..=200`).
- `CoarseGrid` (`CHUNK_SIZE = 8`, `coarse_w = width.div_ceil(8)`, `coarse_h = height.div_ceil(8)`): stores `pollution: Vec<u8>` and `land_value: Vec<u8>` (default `50`), accessed via `World::coarse_idx`, `pollution_at`, `land_value_at`. `update_environment` runs entirely on `CoarseGrid`.
- Active Chunks (`active_hydro_chunks`, `active_fire_chunks`, length `coarse_w * coarse_h`): `hydrology` and `fire` only process active chunks (+1-chunk halo for cross-border flow/spread), early-exit when none are active, and clear flags once dry/extinguished.
- Scale-Aware Terrain (`terrain.rs`): pure integer bilinear interpolation (no `f32`) with `river_half_width = (width.min(height) / 64).clamp(2, 12)` and monotonically non-increasing river elevation from highland to outlet (`0`).
- `Building` (`building.rs`): `id: u32`, `kind: TileKind`, `x: usize`, `y: usize`, `w: u16`, `h: u16`, `floors: u8`, `powered: bool`, `watered: bool`, `power_ratio: u8` (`0..=100`), `water_ratio: u8` (`0..=100`), `water_storage: u8`, `hydro_output: u32`, `damage: u8` (`0..=100`, `#[serde(default)]`). Partial utility degradation scales active output/tax/growth by `effective_efficiency = (power_ratio.min(water_ratio) * (100 - damage)) / 100` (`0` when `< 20`); `powered = power_ratio >= 50`, `watered = water_ratio >= 50`. Burning buildings accumulate `+15` damage/tick and are destroyed at `damage >= 100`. Stored in `World::buildings: Vec<Building>` with `next_building_id: u32`.
- Footprint validation (`validate_footprint`, 1 tile = 1m):
  - Fixed: `FireHydrant` (`1x1`, f=1), `WaterTower` (`4x4`, f=1), `WaterPump` (`6x6`, f=1), `PowerPlant` (`12x12`, f=1).
  - Roads: `Road` (min dim `4`), `Avenue` (min dim `8`), `Highway` (min dim `12`), `Bridge` (min dim in `{4, 8, 12}`, max dim `<= 96`).
  - Min–Max: `ZoneR`/`ZoneC`/`ZoneI` (`6..=24` x `6..=24`, `floors 1..=30`), `Park` (`4..=48` x `4..=48`, f=1), `School`/`FireStation`/`Hospital` (`8..=20` x `8..=20`, `floors 1..=4`), `GarbageFacility` (`6..=16` x `6..=16`, f=1), `Substation` (`4..=8` x `4..=8`, f=1), `PowerLine` (`1xN`/`Nx1`, f=1, allowed on land or water), `WaterPipe` (`1xN`/`Nx1`, f=1, low-loss water conductor), `HydroDam` (min dim `4..=8`, max dim `8..=48`, f=1).
- `Command`:
  - `Build { x, y, w, h, floors, kind }` — validates bounds, footprint, no overlapping `building_id`, terrain (`Bridge` on `Water`; `HydroDam` requires `>= 35%` river/water tiles; `PowerLine`/`WaterPipe` use a shared `Tile::utility_flags` bitmask (`FLAG_POWER_LINE`, `FLAG_WATER_PIPE`) so power lines and water pipes can freely overlap each other and cross `Road`/`Avenue`/`Highway`/`Bridge` without blocking traffic), auto-flattens solid buildings on slopes `<= MAX_AUTO_FLATTEN_DIFF (6)` with `GRADING_COST_PER_UNIT (2)` surcharge (rejecting steeper cliffs), deducts `unit_cost * area * floors + high_rise_surcharge + grading_cost`, stamps `tile.kind` and `tile.building_id = Some(id)`.
  - Power, Water & Road pickup: buildings sample energized/pressurized conductors and drivable roads within a **2-tile margin** around their footprint (in addition to `Substation` and `WaterTower` wider radii).
  - Bidirectional per-building metrics (`#[serde(default)]` on `Building` & `BuildingDiagnostics`): `ZoneR` (`health_coverage`, `employed`), `ZoneC`/`ZoneI` (`assigned_workers`, `jobs_available`), and `Hospital` (`covered_residents`, `patient_capacity`, `service_quality`).
  - `UpgradeFloors { building_id, target_floors }` — validates `target_floors > b.floors` and within max floors; deducts `mobilization_fee (50 + 2*area) + (delta_base * 135) / 100 + surcharge_delta`.
  - `Repair { building_id }` — validates `damage > 0`; deducts `(base_build_cost * damage / 100).max(10)`, resets `damage = 0`, and invalidates utility caches if applicable.
  - `Bulldoze { x, y }` — removes entire `Building` footprint (restoring `Water` for `Bridge`/`HydroDam`, else `Empty`).
  - `Step { ticks }`, `SetTaxRate { rate }`, `IssueBond { amount }`, `RepayBond { amount }`.
- Building-level scaling: Economy (`ZoneR` residents `area*floors/2`, `ZoneC` jobs `area*floors/3`, `ZoneI` jobs `area*floors/2`, `School` capacity `area*floors*2`, upkeep), Power (`area*floors` + HVAC + high-rise surcharge when `floors > 5`), Water (`min_water_pressure = 10 + floors * 2`), `HydroDam` (`dam_length * dam_head`), and `FireHydrant` (`1x1`, watered `-8`/tick within Manhattan radius `8`).
- `SAVE_VERSION = 3`.
- `Commuter`: `home: (usize, usize)`, `work: (usize, usize)`, `path: Vec<(usize, usize)>`, `delay: u8`.
- `Season` (`#[default] Spring`): `Spring`, `Summer`, `Autumn`, `Winter`.
- `World`:
  - Fields (defaults in `World::new(w, h, seed)`): `width: usize`, `height: usize`, `tiles: Vec<Tile>`, `tick: u64` (`0`), `funds: i64` (`0`), `rng: ChaCha8Rng`, `commuters: Vec<Commuter>`, `rain_intensity: u8` (`0`), `wind: (i8, i8)` (`(0, 0)`), `dynamic_weather: bool` (`false`), `season: Season` (`Spring`), `temperature: i8` (`22`), `tax_rate: u8` (`7`, range `0..=20`), `debt: i64` (`0`, cap `MAX_DEBT = 10_000`), `happiness: u8` (`70`, range `0..=100`), `residents: u32` (`0`), `jobs: u32` (`0`), `employed: u32` (`0`), `unemployment_rate: u8` (`0`, range `0..=100`), `r_demand: i16` (`50`), `c_demand: i16` (`50`), `i_demand: i16` (`50`) (each clamped `-100..=100`), `avg_congestion: u8` (`0`, range `0..=200`).
  - Methods: `new`, `with_terrain`, `generate_terrain`, `index`, `get_tile`, `set_tile`, `set_elevation`, `set_wind` (clamps to `-1..=1`), `set_dynamic_weather`, `set_temperature`, `ignite` (flammable tiles only, capped at `100`), `step(&mut self, ticks: u32)`, `apply_command`, `to_json`, `from_json`.
- `Command`:
  - `Build { x, y, kind }` — sets `tile.kind` in-place (`HydroDam` requires `TileKind::Water` and costs `250` funds; `Bridge` requires `TileKind::Water` and costs `40` funds).
  - `Bulldoze { x, y }` — resets tile to `Tile::default()` while preserving `elevation` (bulldozing `Bridge` restores `TileKind::Water` preserving `elevation` and `water_depth`).
  - `Step { ticks }` — advances simulation by `ticks`.
  - `SetTaxRate { rate }` — requires `rate <= 20`.
  - `IssueBond { amount }` — requires `amount > 0` and `debt + amount <= 10_000`; adds to `debt` and `funds`.
  - `RepayBond { amount }` — requires `amount > 0`, `amount <= debt`, `funds >= amount`; subtracts from `debt` and `funds`.
- Active service helper (`is_service_active`): `powered && watered && water_depth < 15 && fire_intensity < 50`.

## `World::step()` Execution Order
Each tick increments `tick += 1`, advances `rng` by one `u64`, and runs:

1. **`weather::update_weather`**:
   - Active only when `dynamic_weather == true`.
   - Cycles `season` every `TICKS_PER_SEASON = 100` ticks (`(tick / 100) % 4`: Spring -> Summer -> Autumn -> Winter).
   - Samples `temperature`, `rain_intensity`, and `wind` every `WEATHER_SHIFT_INTERVAL = 20` ticks:
     - `Spring`: `16..=24°C`, 45% rain (`1..=2`), wind `-1..=1`.
     - `Summer`: `28..=40°C`, 15% rain (`1`), wind `-1..=1`.
     - `Autumn`: `14..=22°C`, 60% rain (`1..=4`), non-zero 8-direction wind.
     - `Winter`: `-6..=8°C`, 40% rain (`1..=2`), wind `-1..=1`.
2. **`hydrology::update_hydrology`**:
   - Early-exits if `rain_intensity == 0` and no tile has `water_depth > 0`, `soil_moisture > 0`, `HydroDam`, or elevated `Water`.
   - **River Source & Basin-Focused Rainfall**: border `Water` tiles with `elevation > 0` and a lower neighbor receive `4 + rain_intensity * 2`/tick (capped at `30 + rain_intensity * 4`), swelling rivers without activating dry uplands. Active water chunks add `rain_intensity` on elevated `Water`/`Bridge` and net surplus `rain_intensity.saturating_sub(SOIL_ABSORPTION (3))` on saturated banks.
   - Adds `rain_intensity` to non-`Water` and elevated `Water` tiles; absorbs into `soil_moisture` up to saturation cap (`Park`: max `4`/tick, cap `45`; `Empty`: max `3`/tick, cap `30`; all other kinds: `0`; max absorption halved when `temperature <= 0°C`), plus evaporation (`+1` when `temperature >= 30°C`).
   - Double-buffered downhill flow using hydraulic head `H = elevation * 10 + water_depth`: sends `depth / 2` proportionally to lower orthogonal non-`HydroDam` neighbors (remainder to steepest).
   - **HydroDam Regulation**: blocks uncontrolled runoff (`DAM_RESERVOIR_CAP = 40`, `DAM_SPILLWAY_THRESHOLD = 30`, `DAM_BASE_RELEASE = 6`), releases controlled outflow from upstream (`elev >= dam_elev`) to downstream (`elev < dam_elev`) neighbors, and sets `hydro_output = ((release * dam_head) / 2).clamp(10, 120)` when `release > 0 && dam_head > 0` (else `0`).
   - **Outflow Sink**: `Water`/`Bridge` tiles at `elevation == 0` (or border `Water`/`Bridge` tiles with no lower neighbor) drain to `water_depth = 0`; elevated interior `Water`/`Bridge` tiles retain and route `water_depth` without blocking river flow.
   - Subsurface drying: tiles with `water_depth == 0 && soil_moisture > 0` reduce `soil_moisture` by `1`/tick (`2`/tick when `temperature >= 30°C`).
   - Flood thresholds: `ZONE_FLOOD_THRESHOLD = 10`, `ROAD_SLOW_THRESHOLD = 10` (`ROAD_FLOOD_PENALTY = 50`), `POWER_FLOOD_THRESHOLD = 15`, `ROAD_IMPASSABLE_THRESHOLD = 20`.
3. **`systems::update_power`**:
   - Conductive kinds: `PowerPlant`, `HydroDam`, `PowerLine`, `Substation`, `WaterPump`, `WaterTower`, `ZoneR`, `ZoneC`, `ZoneI`, `FireStation`, `School`, `Hospital`, `GarbageFacility`. Live `Substation` boosts voltage back to health-scaled `100` and distributes power wirelessly within `substation_radius = 10 + max(w, h)` tiles.
   - Per conductive connected component, runs iterative multi-source Dijkstra from active `PowerPlant`s (`water_depth < 15`, `fire_intensity < 50`, capacity `PLANT_CAPACITY = 100`) and active `HydroDam`s (`hydro_output > 0`, `fire_intensity < 50`, capacity `hydro_output`, immune to flooding), with `voltage = 100`, `MIN_VOLTAGE = 60`, drop `DROP_LINE = 2` per `PowerLine`/`PowerPlant`/`HydroDam`, `DROP_ZONE = 4` per other conductive tile.
   - Tile demand: `WaterPump = 5`, `FireStation`/`School = 4`, `ZoneR`/`ZoneC = 1 + 2 * density + hvac` (`hvac = 2` when `temperature >= 32°C` or `<= 5°C`), `ZoneI = 1 + 2 * density`. Effective load per tile: `demand * 100 / voltage`.
   - Tiered load shedding before tripping (`PLANT_CAPACITY = 100`): Tier 1 (`WaterPump`, `FireStation`, `School`), Tier 2 (`ZoneR`), Tier 3 (`ZoneC`, `ZoneI`). Sheds Tier 3 first, then Tier 2 (shed tiles end with `powered = false, voltage = 0` while staying conductive); only trips overloaded plants if still overloaded on Tier 1 alone.
4. **`systems::update_water`**:
   - Conductive kinds: `WaterPump`, `WaterTower`, `WaterPipe`, `FireHydrant`, `Road`, `Avenue`, `Highway`, `Bridge`, `ZoneR`, `ZoneC`, `ZoneI`, `FireStation`, `School`, `Hospital`.
   - Multi-source Dial's Algorithm from `powered` `WaterPump`s within a `2`-tile margin of `Water` (`PUMP_PRESSURE = 100`, `MIN_PRESSURE = 20`, `PUMP_CAPACITY = 4_000` tiles/pump). Active `WaterTower`s boost water delivery within `WATER_TOWER_RADIUS = 16` tiles.
   - Pressure drop per step: `WaterPipe` (`0` downhill, `1` flat, `1 + 4 * delta_elev` uphill); other conductors (`1` downhill, `2` flat, `2 + 6 * delta_elev` uphill).
5. **`fire::update_fire`**:
   - Early-exits if no tile has `fire_intensity > 0`. Double-buffered.
   - Flammable kinds: `ZoneR`, `ZoneC`, `ZoneI`, `PowerPlant`, `School`, plus `Park` during dry heatwaves (`temperature >= 30°C && soil_moisture < 10`); otherwise `Park`, `Road`, `FireStation`, etc. act as firebreaks.
   - Burning tiles: flood/rain (`water_depth >= 5` or `rain_intensity >= 3`) `-25`; `watered` `-10`; else `PowerPlant` or `density > 0` `+8` (cap 100); else `-15`.
   - Spread (`fire_intensity >= FIRE_SPREAD_THRESHOLD (30)` to orthogonal flammable neighbors with `water_depth < 5`): `delta = 8 + 4 * target.density + wind_mod (+14 downwind / -10 upwind / 0 cross) + temp_mod (+4 if >= 32°C & rain == 0, -4 if <= 5°C) - water_mod (12 if target.watered)`.
   - Active `FireStation`s dispatch via bounded multi-source Dijkstra over drivable `Road`/`Avenue` (`water_depth < 15`) and `Bridge` (`water_depth < 30`, shallow flood penalty at `>= 20`) tiles (`step_cost = (8 if Avenue else 10) + (if congestion > 50 { (congestion - 50) / 5 } else { 0 }) + shallow_flood_penalty`): adjacent or `road_cost <= FAST_RESPONSE_COST (40)` applies `-FULL_SUPPRESSION (20)`, `41..=MAX_FIRE_TRAVEL_COST (80)` applies `-DELAYED_SUPPRESSION (10)`, unreachable applies `0`.
   - Every `FIRE_DAMAGE_INTERVAL = 5` ticks (`tick > 0`), `ZoneR/C/I` with `fire_intensity >= FIRE_DAMAGE_THRESHOLD (60)` lose `1` density.
6. **`traffic::update_traffic`**:
   - Runs every `TRAFFIC_INTERVAL = 5` ticks (`tick > 0`); clears `traffic` and `congestion` strictly on `dirty_traffic_tiles` (no full-grid scan).
   - Drivable tiles: `Road` (`cap=20, cost=10, depth<FLOOD_ROAD_THRESHOLD (3)`), `Bridge` (`cap=30, cost=10, depth<30`), `Avenue` (`cap=50, cost=8, depth<3`), `Highway` (`cap=100, cost=6, depth<3`). Admissible A* heuristic `manhattan * BASE_COST_HIGHWAY (6)`.
   - Building-level flow aggregation & transient `RouteCache` (`BTreeMap<u32, CachedRoute>`, `#[serde(skip)]`): tracks `remaining_jobs` per active (powered & watered) `ZoneC`/`ZoneI` workplace (sorted by `building_id`). For each `ZoneR` building with `residents > 0` (iterated by `building_id`), computes `commuters = ((residents * 60) / 100).max(1)`; reuses cached route if `road_version` matches `World::road_version`, destination is active with `remaining_jobs > 0`, all path tiles remain drivable, and `(tick - computed_tick) < 20` or max path congestion `< 120`; otherwise reroutes via stamped A* to the nearest reachable workplace with `remaining_jobs > 0` (tie-broken by `building_id`, falling back to nearest active workplace only if all are full), then deducts `commuters.min(remaining_jobs)` so subsequent `ZoneR` buildings spill over to open workplaces. Applies `trip_volume = ((residents / 10).max(1)).min(255)` along the path and computes `tile.congestion` and `world.avg_congestion` over `dirty_traffic_tiles`.
7. **`systems::update_environment`**:
   - Stateful cumulative `CoarseGrid` pollution: `next = (current + emission).saturating_sub(dispersion + absorption).min(255)`, where `emission` comes from wind-skewed `PowerPlant`, `ZoneI`, `GarbageFacility`, congested roads, burning chunks, and `waste_backlog > 0`; `dispersion` decays `cur / 6` (min 2); `absorption` comes from `Park` (`-12` at d=0, `-6` at d=1).
   - `Park`, active `School`, `Water`, and `GarbageFacility` (-20/-10) shape `land_value = (BASE_LAND_VALUE (50) + water_bonus + park_bonus + school_bonus - pollution).clamp(0, 255)`.
8. **`systems::update_zones_and_economy`**:
   - **Activity-Based R/C/I Taxation & 10-Tick Forecast**: `tax_r` (`residents * tax_rate * (100 + lv/5) / 700`, `0` when empty), `tax_c` (active `ZoneC` jobs * `tax_rate * 15 / 70`), `tax_i` (active `ZoneI` jobs * `tax_rate * 12 / 70`); tracks `last_tax_income`, `last_maintenance`, and 10-tick forecast (`* 10`).
   - **Cumulative Waste Backlog**: `waste_generated = (residents + 9) / 10`, `waste_backlog = (waste_backlog + waste_generated).saturating_sub(collection_capacity).min(100_000)`.
   - **Income / HousingCost Affordability**: `income_index = 40 + (employed * 60 / workforce) - tax_rate * 2`, `housing_cost = 50 + (land_value * 120) / 255`, `affordability = (income_index * 100 / housing_cost).clamp(0, 100)`.
   - **Workforce, Job Accessibility, Hospital Capacity & Economy-Driven RCI Demand** (recomputed every tick, all integer math):
     - `workforce = (residents * 60) / 100`, `jobs_available = sum(active ZoneC/ZoneI job capacity scaled by effective_efficiency)`, `employed = reachable_employed.min(workforce).min(jobs_available)` (fed from `traffic::update_traffic`), `job_accessibility = (reachable_employed * 100 / workforce).min(100)` (`100` when `workforce == 0`), `unemployed = workforce.saturating_sub(employed)`.
     - **Hospital Capacity vs. Coverage**: each active `Hospital` has `patient_capacity = scale_by_efficiency(area * floors * 3)` and computes `service_quality = (patient_capacity * 100 / covered_residents).min(100)`; city `health_coverage` is the resident-weighted average of local `service_quality`.
     - Economy-driven RCI (`-100..=100`): `r_demand` driven by job surplus (`jobs_available` vs `workforce`), unemployment, happiness, tax, and `housing_affordability`; `c_demand` driven by consumer base (`residents` + `employed` purchasing power) vs active `ZoneC` jobs; `i_demand` driven by labor supply (`workforce` + `unemployed`) and utility readiness vs active `ZoneI` jobs.
   - **Housing Affordability Trade-off & Zone Growth** (every `ZONE_GROWTH_INTERVAL = 5` ticks):
     - Powered & watered `ZoneR`/`ZoneC`/`ZoneI` buildings can grow (`floors += 1` up to `max_floors`) when matching demand `> 0` (and `happiness >= 35` for `ZoneR`).
     - Higher `land_value` boosts tax revenue, but when a `ZoneR` building's local affordability `< 40`, its residential growth chance is reduced and residents incur a mild `happiness` penalty.
   - Every `ECONOMY_INTERVAL = 10` ticks (`tick > 0`):
     - `tax_income = (sum((density + 1) * 5) * tax_rate) / 7`.
     - Upkeep: `Road`/`Park` = 1, `Avenue`/`HydroDam` = 2, `Bridge` = 3, `School` = 4, `FireStation` = 5, `WaterPump` = 10, `PowerPlant` = 15.
     - Interest: if `debt > 0`, `(debt / 100).max(1)` (1%, min 1). `funds += tax_income - upkeep - interest`.
     - **School Coverage**: each active `School` distributes `SCHOOL_CAPACITY = 80` seats deterministically (by tile index order) to `ZoneR` tiles within Manhattan radius `SCHOOL_RADIUS = 5`, yielding `educated_residents` (capped at `residents`).
     - **Population-Weighted Happiness**: if `residents == 0`, `(70 + (7 - tax_rate) * 3).clamp(0, 100)`; otherwise weighted across `ZoneR` residents (`powered_pct`, `watered_pct`, `safe_pct` where `fire_intensity == 0 && water_depth < 10`, `edu_pct`, `avg_lv`, `avg_pol`): `(40 + (powered_pct * 15) / 100 + (watered_pct * 15) / 100 + (safe_pct * 15) / 100 + (edu_pct * 10) / 100 + (7 - tax_rate) * 3 - unemployment_rate / 3 - congestion_penalty + (avg_lv - 50) / 5 - avg_pol / 5).clamp(0, 100)`, where `congestion_penalty = ((avg_congestion - 60) / 10).min(10)` when `avg_congestion > 60`.

## Terrain Generator & Save/Load Invariants
- **`terrain::generate_terrain`** (`World::with_terrain` / `World::generate_terrain`): Deterministic coarse value-noise grid (`(w/4).max(2)+1` x `(h/4).max(2)+1`) with bilinear interpolation + 2 passes of 3x3 box smoothing, normalized to `elevation 1..=5` (`Empty`). Carves a continuous orthogonally connected meandering `Water` river from `x = 0` (`elevation = 3`, initial `water_depth = 10`) stepping monotonically down to `x = w - 1` (`elevation = 0`) (35% chance of 2-tile width) and clamps adjacent riverbanks to `elevation <= 2`.
- **Save/Load Invariants** (`World::from_json`, `Session::from_json`): Wrapped in `SaveFile<T> { version: SAVE_VERSION (2), data: T }`. Rejects invalid JSON, unsupported `version != 2`, `tiles.len() != width * height`, `tax_rate > 20`, or `wind` components outside `-1..=1`. Serializes `ChaCha8Rng` state for exact post-reload determinism.

## `sim-api` & `sim-cli` Contracts (v3)
- **`Session`**: wraps `world: World` and `seed: u64` (`new`, `with_terrain`, `to_json`, `from_json` with `SAVE_VERSION = 3` and `World::validate_invariants()`).
- **`apply_json_command(&mut self, json: &str) -> Result<ActionAck, String>`**: accepts a single v3 `Command` (`Build { x, y, w, h, floors, kind }`, `UpgradeFloors { building_id, target_floors }`, `Bulldoze`, `Step`, `SetTaxRate`, `IssueBond`, `RepayBond`) or JSON array; returns `ActionAck { applied, tick, funds }`.
- **`get_summary(&self) -> CitySummary`**: includes `building_count`, `fire_hydrant_count`, `highway_count`, `rci_counts`, `unpowered_zones`, `unwatered_zones`, `congested_roads`, `avg_land_value`/`avg_pollution` (from `CoarseGrid`), `workforce`, `jobs_available`, `employed`, `job_accessibility`, `unemployed`, `housing_affordability`, `health_coverage`, `garbage_coverage`, `waste_backlog`, `forecast_tax_10t`, `forecast_maint_10t`, `forecast_net_10t`, weather, economy, and utility metrics.
- **`inspect_region(&self, x, y, radius) -> RegionView`**: clamped square slice `{ x0, y0, width, height, tiles: Vec<RegionTile> }` exposing fine-tile state plus `building_id`, `pollution` (`pollution_at`), and `land_value` (`land_value_at`).
- **`get_snapshot(&self) -> WorldSnapshot`**: large-map friendly (`1024x1024`) snapshot exposing global metadata, `buildings: Vec<BuildingView>`, and `coarse_layers: CoarseLayers` (`chunk_size = 8`, `coarse_w`, `coarse_h`, `pollutions`, `land_values`).
- **`sim-cli` Flags & NDJSON Behavior**:
  - `--width <usize>` (default `32`), `--height <usize>` (default `32`), `--seed <u64>` (default `42`), `--terrain` (use procedural terrain), `--load <path>` (load saved `Session` JSON, overriding dimensions/seed/terrain), `--input <path>` (NDJSON command file; defaults to `stdin`), `--save <path>` (write final `Session` JSON), `--every <u64>` (`N > 0`: emit `CitySummary` every `N` ticks during `Step`; `0`: emit after every input line; omitted: emit once at end).
  - Reads NDJSON (single `Command` or JSON array per non-empty line) and emits `CitySummary` JSON lines to `stdout`.
