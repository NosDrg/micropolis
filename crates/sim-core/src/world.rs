use std::collections::{BTreeMap, VecDeque};
use std::time::Instant;

use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::building::Building;
use crate::tile::Tile;
use crate::traffic::{CachedRoute, Commuter};
use crate::weather::Season;

pub const MAX_DEBT: i64 = 10_000;
pub const SAVE_VERSION: u32 = 3;
pub const CHUNK_SIZE: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoarseGrid {
    pub width: usize,
    pub height: usize,
    pub pollution: Vec<u8>,
    pub land_value: Vec<u8>,
}

impl CoarseGrid {
    pub fn new(world_w: usize, world_h: usize) -> Self {
        let width = world_w.div_ceil(CHUNK_SIZE).max(1);
        let height = world_h.div_ceil(CHUNK_SIZE).max(1);
        let n = width * height;
        Self {
            width,
            height,
            pollution: vec![0; n],
            land_value: vec![crate::systems::BASE_LAND_VALUE; n],
        }
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct StepTimings {
    pub hydrology_ns: u64,
    pub power_ns: u64,
    pub water_ns: u64,
    pub fire_ns: u64,
    pub traffic_ns: u64,
    pub environment_ns: u64,
    pub economy_ns: u64,
}

impl StepTimings {
    pub fn add_assign(&mut self, other: StepTimings) {
        self.hydrology_ns = self.hydrology_ns.saturating_add(other.hydrology_ns);
        self.power_ns = self.power_ns.saturating_add(other.power_ns);
        self.water_ns = self.water_ns.saturating_add(other.water_ns);
        self.fire_ns = self.fire_ns.saturating_add(other.fire_ns);
        self.traffic_ns = self.traffic_ns.saturating_add(other.traffic_ns);
        self.environment_ns = self.environment_ns.saturating_add(other.environment_ns);
        self.economy_ns = self.economy_ns.saturating_add(other.economy_ns);
    }

    pub fn total_ns(&self) -> u64 {
        self.hydrology_ns
            .saturating_add(self.power_ns)
            .saturating_add(self.water_ns)
            .saturating_add(self.fire_ns)
            .saturating_add(self.traffic_ns)
            .saturating_add(self.environment_ns)
            .saturating_add(self.economy_ns)
    }
}

#[derive(Serialize, Deserialize)]
pub struct SaveFile<T> {
    pub version: u32,
    pub data: T,
}

#[derive(Default)]
pub(crate) struct ScratchBuffers {
    pub next_depth: Vec<u16>,
    pub next_fire: Vec<u8>,
    pub fire_stations: Vec<(usize, usize)>,
    pub fire_stamp: u32,
    pub fire_seen: Vec<u32>,
    pub fire_dist: Vec<u32>,
    pub power_stamp: u32,
    pub power_seen: Vec<u32>,
    pub dirty_power_tiles: Vec<usize>,
    pub power_dirty_initialized: bool,
    pub cached_power_valid: bool,
    pub cached_power_version: u64,
    pub cached_hydro_total: u32,
    pub cached_active_plants_hash: u64,
    pub cached_hvac_active: bool,
    pub cached_total_demand: u64,
    pub dial_stamp: u32,
    pub dial_finalized: Vec<u32>,
    pub power_buckets: Vec<Vec<(usize, usize)>>,
    pub best_voltage: Vec<u8>,
    pub source_plant: Vec<Option<usize>>,
    pub comp_tiles: Vec<usize>,
    pub queue: VecDeque<usize>,
    pub water_stamp: u32,
    pub water_seen: Vec<u32>,
    pub dirty_water_tiles: Vec<usize>,
    pub water_dirty_initialized: bool,
    pub cached_water_valid: bool,
    pub cached_water_version: u64,
    pub cached_water_source_sig: u64,
    pub water_buckets: Vec<Vec<(usize, usize)>>,
    pub active_pumps: Vec<usize>,
    pub coarse_emit: Vec<u32>,
    pub coarse_water_dist: Vec<u8>,
    pub coarse_park_bonus: Vec<i32>,
    pub coarse_school_bonus: Vec<i32>,
    pub next_active_chunks: Vec<bool>,
    pub astar_stamp: u32,
    pub astar_seen: Vec<u32>,
    pub astar_g: Vec<u32>,
    pub astar_came_from: Vec<Option<(usize, usize)>>,
    pub route_cache: BTreeMap<u32, CachedRoute>,
    pub dirty_traffic_tiles: Vec<usize>,
    pub traffic_dirty_stamp: u32,
    pub traffic_dirty_seen: Vec<u32>,
}

fn default_garbage_coverage() -> u8 {
    100
}

fn default_job_accessibility() -> u8 {
    100
}

#[derive(Serialize, Deserialize)]
pub struct World {
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<Tile>,
    pub coarse: CoarseGrid,
    pub active_hydro_chunks: Vec<bool>,
    pub active_fire_chunks: Vec<bool>,
    pub buildings: Vec<Building>,
    pub(crate) next_building_id: u32,
    pub road_version: u64,
    #[serde(default)]
    pub power_version: u64,
    #[serde(default)]
    pub water_version: u64,
    pub tick: u64,
    pub funds: i64,
    pub rng: ChaCha8Rng,
    pub commuters: Vec<Commuter>,
    pub rain_intensity: u8,
    pub wind: (i8, i8),
    pub dynamic_weather: bool,
    pub season: Season,
    pub temperature: i8,
    pub tax_rate: u8,
    pub debt: i64,
    pub happiness: u8,
    pub residents: u32,
    #[serde(default)]
    pub workforce: u32,
    pub jobs: u32,
    #[serde(default)]
    pub jobs_available: u32,
    pub employed: u32,
    #[serde(default)]
    pub reachable_employed: u32,
    #[serde(default = "default_job_accessibility")]
    pub job_accessibility: u8,
    #[serde(default)]
    pub unemployed: u32,
    pub unemployment_rate: u8,
    #[serde(default)]
    pub housing_affordability: u8,
    #[serde(default)]
    pub health_coverage: u8,
    #[serde(default = "default_garbage_coverage")]
    pub garbage_coverage: u8,
    #[serde(default)]
    pub waste_backlog: u32,
    #[serde(default)]
    pub last_tax_income: i64,
    #[serde(default)]
    pub last_maintenance: i64,
    pub r_demand: i16,
    pub c_demand: i16,
    pub i_demand: i16,
    pub avg_congestion: u8,
    #[serde(skip)]
    pub(crate) scratch: ScratchBuffers,
}

impl World {
    pub fn new(w: usize, h: usize, seed: u64) -> Self {
        let coarse = CoarseGrid::new(w, h);
        let cn = coarse.width * coarse.height;
        Self {
            width: w,
            height: h,
            tiles: vec![Tile::default(); w * h],
            coarse,
            active_hydro_chunks: vec![false; cn],
            active_fire_chunks: vec![false; cn],
            buildings: Vec::new(),
            next_building_id: 1,
            road_version: 0,
            power_version: 0,
            water_version: 0,
            tick: 0,
            funds: 0,
            rng: ChaCha8Rng::seed_from_u64(seed),
            commuters: Vec::new(),
            rain_intensity: 0,
            wind: (0, 0),
            dynamic_weather: false,
            season: Season::Spring,
            temperature: 22,
            tax_rate: 7,
            debt: 0,
            happiness: 70,
            residents: 0,
            workforce: 0,
            jobs: 0,
            jobs_available: 0,
            employed: 0,
            reachable_employed: 0,
            job_accessibility: 100,
            unemployed: 0,
            unemployment_rate: 0,
            housing_affordability: 76,
            health_coverage: 0,
            garbage_coverage: 100,
            waste_backlog: 0,
            last_tax_income: 0,
            last_maintenance: 0,
            r_demand: 50,
            c_demand: 50,
            i_demand: 50,
            avg_congestion: 0,
            scratch: ScratchBuffers::default(),
        }
    }

    pub fn with_terrain(w: usize, h: usize, seed: u64) -> Self {
        let mut world = Self::new(w, h, seed);
        world.generate_terrain();
        world
    }

    pub fn generate_terrain(&mut self) {
        crate::terrain::generate_terrain(self);
    }

    #[inline]
    pub fn index(&self, x: usize, y: usize) -> Option<usize> {
        (x < self.width && y < self.height).then(|| y * self.width + x)
    }

    #[inline]
    pub fn coarse_idx(&self, x: usize, y: usize) -> usize {
        (y / CHUNK_SIZE) * self.coarse.width + (x / CHUNK_SIZE)
    }

    #[inline]
    pub fn pollution_at(&self, x: usize, y: usize) -> u8 {
        self.coarse.pollution[self.coarse_idx(x, y)]
    }

    #[inline]
    pub fn land_value_at(&self, x: usize, y: usize) -> u8 {
        self.coarse.land_value[self.coarse_idx(x, y)]
    }

    #[inline]
    pub fn mark_hydro_chunk_active(&mut self, x: usize, y: usize) {
        if x < self.width && y < self.height {
            let ci = self.coarse_idx(x, y);
            self.active_hydro_chunks[ci] = true;
        }
    }

    #[inline]
    pub fn mark_fire_chunk_active(&mut self, x: usize, y: usize) {
        if x < self.width && y < self.height {
            let ci = self.coarse_idx(x, y);
            self.active_fire_chunks[ci] = true;
        }
    }

    pub fn get_tile(&self, x: usize, y: usize) -> Option<&Tile> {
        self.index(x, y).map(|i| &self.tiles[i])
    }

    pub fn set_tile(&mut self, x: usize, y: usize, tile: Tile) -> Result<(), String> {
        let i = self
            .index(x, y)
            .ok_or_else(|| format!("out of bounds: ({x}, {y})"))?;
        self.tiles[i] = tile;
        self.power_version = self.power_version.wrapping_add(1);
        self.water_version = self.water_version.wrapping_add(1);
        if tile.water_depth > 0 || tile.soil_moisture > 0 {
            self.mark_hydro_chunk_active(x, y);
        }
        if tile.fire_intensity > 0 {
            self.mark_fire_chunk_active(x, y);
        }
        Ok(())
    }

    pub fn get_building(&self, id: u32) -> Option<&Building> {
        self.buildings.iter().find(|b| b.id == id)
    }

    pub fn get_building_mut(&mut self, id: u32) -> Option<&mut Building> {
        self.buildings.iter_mut().find(|b| b.id == id)
    }

    pub fn set_elevation(&mut self, x: usize, y: usize, elev: u8) -> Result<(), String> {
        let i = self
            .index(x, y)
            .ok_or_else(|| format!("out of bounds: ({x}, {y})"))?;
        self.tiles[i].elevation = elev;
        self.water_version = self.water_version.wrapping_add(1);
        Ok(())
    }

    pub fn set_wind(&mut self, dx: i8, dy: i8) {
        self.wind = (dx.clamp(-1, 1), dy.clamp(-1, 1));
    }

    pub fn set_dynamic_weather(&mut self, enabled: bool) {
        self.dynamic_weather = enabled;
    }

    pub fn set_temperature(&mut self, temp: i8) {
        self.temperature = temp;
    }

    pub fn ignite(&mut self, x: usize, y: usize, intensity: u8) -> Result<(), String> {
        let i = self
            .index(x, y)
            .ok_or_else(|| format!("out of bounds: ({x}, {y})"))?;
        if crate::fire::is_tile_flammable(&self.tiles[i], self.temperature) {
            self.tiles[i].fire_intensity = intensity.min(100);
            if intensity > 0 {
                self.mark_fire_chunk_active(x, y);
            }
        }
        Ok(())
    }

    pub fn step(&mut self, ticks: u32) {
        for _ in 0..ticks {
            self.tick += 1;
            let _ = self.rng.gen::<u64>();
            crate::weather::update_weather(self);
            crate::hydrology::update_hydrology(self);
            crate::systems::update_power(self);
            crate::systems::update_water(self);
            crate::fire::update_fire(self);
            crate::traffic::update_traffic(self);
            crate::systems::update_environment(self);
            crate::systems::update_zones_and_economy(self);
        }
    }

    pub fn step_profiled(&mut self) -> StepTimings {
        self.tick += 1;
        let _ = self.rng.gen::<u64>();

        let t0 = Instant::now();
        crate::weather::update_weather(self);
        crate::hydrology::update_hydrology(self);
        let t1 = Instant::now();
        crate::systems::update_power(self);
        let t2 = Instant::now();
        crate::systems::update_water(self);
        let t3 = Instant::now();
        crate::fire::update_fire(self);
        let t4 = Instant::now();
        crate::traffic::update_traffic(self);
        let t5 = Instant::now();
        crate::systems::update_environment(self);
        let t6 = Instant::now();
        crate::systems::update_zones_and_economy(self);
        let t7 = Instant::now();

        StepTimings {
            hydrology_ns: t1.duration_since(t0).as_nanos() as u64,
            power_ns: t2.duration_since(t1).as_nanos() as u64,
            water_ns: t3.duration_since(t2).as_nanos() as u64,
            fire_ns: t4.duration_since(t3).as_nanos() as u64,
            traffic_ns: t5.duration_since(t4).as_nanos() as u64,
            environment_ns: t6.duration_since(t5).as_nanos() as u64,
            economy_ns: t7.duration_since(t6).as_nanos() as u64,
        }
    }

    pub fn to_json(&self) -> Result<String, String> {
        let save = SaveFile {
            version: SAVE_VERSION,
            data: self,
        };
        serde_json::to_string(&save).map_err(|e| e.to_string())
    }

    pub fn validate_invariants(&self) -> Result<(), String> {
        if self.tiles.len() != self.width.saturating_mul(self.height) {
            return Err(format!(
                "tiles length {} does not match {}x{}",
                self.tiles.len(),
                self.width,
                self.height
            ));
        }
        let exp_cw = self.width.div_ceil(CHUNK_SIZE).max(1);
        let exp_ch = self.height.div_ceil(CHUNK_SIZE).max(1);
        let exp_cn = exp_cw * exp_ch;
        if self.coarse.width != exp_cw
            || self.coarse.height != exp_ch
            || self.coarse.pollution.len() != exp_cn
            || self.coarse.land_value.len() != exp_cn
        {
            return Err(format!(
                "invalid coarse_grid dimensions: {}x{} (expected {}x{})",
                self.coarse.width, self.coarse.height, exp_cw, exp_ch
            ));
        }
        if self.tax_rate > 20 {
            return Err(format!("invalid tax_rate: {}", self.tax_rate));
        }
        if self.wind.0.abs() > 1 || self.wind.1.abs() > 1 {
            return Err(format!("invalid wind: {:?}", self.wind));
        }
        // Validate building_id referential integrity
        let max_id = self.buildings.iter().map(|b| b.id).max().unwrap_or(0) as usize;
        let mut exists = vec![false; max_id + 1];
        for b in &self.buildings {
            exists[b.id as usize] = true;
        }
        for (idx, t) in self.tiles.iter().enumerate() {
            if let Some(bid) = t.building_id {
                if (bid as usize) > max_id || !exists[bid as usize] {
                    return Err(format!(
                        "tile {idx} references missing building_id {bid}"
                    ));
                }
            }
        }
        Ok(())
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let save: SaveFile<Self> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if save.version != SAVE_VERSION {
            return Err(format!(
                "unsupported save version: {}, expected {}",
                save.version, SAVE_VERSION
            ));
        }
        let world = save.data;
        world.validate_invariants()?;
        Ok(world)
    }
}
