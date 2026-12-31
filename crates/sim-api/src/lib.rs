use serde::{Deserialize, Serialize};
pub use sim_core::{Command, Commuter, SaveFile, Season, Tile, TileKind, World, SAVE_VERSION};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionAck {
    pub applied: usize,
    pub tick: u64,
    pub funds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitySummary {
    pub tick: u64,
    pub funds: i64,
    pub population: u64,
    pub rci_counts: [usize; 3],
    pub unpowered_zones: usize,
    pub unwatered_zones: usize,
    pub congested_roads: usize,
    pub avg_land_value: u8,
    pub avg_pollution: u8,
    pub season: Season,
    pub temperature: i8,
    pub rain_intensity: u8,
    pub wind: (i8, i8),
    pub tax_rate: u8,
    pub debt: i64,
    pub happiness: u8,
    pub flooded_tiles: usize,
    pub burning_tiles: usize,
    pub park_count: usize,
    pub fire_station_count: usize,
    pub school_count: usize,
    pub residents: u32,
    pub jobs: u32,
    pub employed: u32,
    pub unemployment_rate: u8,
    pub r_demand: i16,
    pub c_demand: i16,
    pub i_demand: i16,
    pub avg_congestion: u8,
    pub water_tower_count: usize,
    pub avenue_count: usize,
    pub hydro_dam_count: usize,
    pub bridge_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionView {
    pub x0: usize,
    pub y0: usize,
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<Tile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldSnapshot {
    pub width: usize,
    pub height: usize,
    pub tick: u64,
    pub funds: i64,
    pub season: Season,
    pub temperature: i8,
    pub rain_intensity: u8,
    pub wind: (i8, i8),
    pub tax_rate: u8,
    pub debt: i64,
    pub happiness: u8,
    pub residents: u32,
    pub jobs: u32,
    pub employed: u32,
    pub unemployment_rate: u8,
    pub r_demand: i16,
    pub c_demand: i16,
    pub i_demand: i16,
    pub avg_congestion: u8,
    pub kinds: Vec<TileKind>,
    pub densities: Vec<u8>,
    pub powered: Vec<bool>,
    pub watered: Vec<bool>,
    pub traffic: Vec<u8>,
    pub elevations: Vec<u8>,
    pub water_depths: Vec<u16>,
    pub voltages: Vec<u8>,
    pub water_pressures: Vec<u8>,
    pub fire_intensities: Vec<u8>,
    pub soil_moistures: Vec<u8>,
    pub water_storages: Vec<u8>,
    pub congestions: Vec<u8>,
    pub hydro_outputs: Vec<u32>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CommandPayload {
    Single(Command),
    Batch(Vec<Command>),
}

#[derive(Serialize, Deserialize)]
pub struct Session {
    pub world: World,
    pub seed: u64,
}

impl Session {
    pub fn new(w: usize, h: usize, seed: u64) -> Self {
        Self {
            world: World::new(w, h, seed),
            seed,
        }
    }

    pub fn with_terrain(width: usize, height: usize, seed: u64) -> Self {
        Self {
            world: World::with_terrain(width, height, seed),
            seed,
        }
    }

    pub fn to_json(&self) -> Result<String, String> {
        let save = SaveFile {
            version: SAVE_VERSION,
            data: self,
        };
        serde_json::to_string(&save).map_err(|e| e.to_string())
    }

    pub fn from_json(json: &str) -> Result<Self, String> {
        let save: SaveFile<Self> = serde_json::from_str(json).map_err(|e| e.to_string())?;
        if save.version != SAVE_VERSION {
            return Err(format!(
                "unsupported save version: {}, expected {}",
                save.version, SAVE_VERSION
            ));
        }
        let session = save.data;
        let w = &session.world;
        if w.tiles.len() != w.width.saturating_mul(w.height) {
            return Err(format!(
                "tiles length {} does not match {}x{}",
                w.tiles.len(),
                w.width,
                w.height
            ));
        }
        if w.tax_rate > 20 {
            return Err(format!("invalid tax_rate: {}", w.tax_rate));
        }
        if w.wind.0.abs() > 1 || w.wind.1.abs() > 1 {
            return Err(format!("invalid wind: {:?}", w.wind));
        }
        Ok(session)
    }

    pub fn apply_json_command(&mut self, json: &str) -> Result<ActionAck, String> {
        let payload: CommandPayload = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let cmds = match payload {
            CommandPayload::Single(c) => vec![c],
            CommandPayload::Batch(v) => v,
        };
        let count = cmds.len();
        for cmd in cmds {
            self.world.apply_command(cmd)?;
        }
        Ok(ActionAck {
            applied: count,
            tick: self.world.tick,
            funds: self.world.funds,
        })
    }

    pub fn get_summary(&self) -> CitySummary {
        let mut population = 0u64;
        let mut rci_counts = [0usize; 3];
        let mut unpowered_zones = 0usize;
        let mut unwatered_zones = 0usize;
        let mut congested_roads = 0usize;
        let mut land_sum = 0u64;
        let mut poll_sum = 0u64;
        let mut flooded_tiles = 0usize;
        let mut burning_tiles = 0usize;
        let mut park_count = 0usize;
        let mut fire_station_count = 0usize;
        let mut school_count = 0usize;
        let water_tower_count = 0usize;
        let mut avenue_count = 0usize;
        let mut hydro_dam_count = 0usize;
        let mut bridge_count = 0usize;

        for t in &self.world.tiles {
            land_sum += t.land_value as u64;
            poll_sum += t.pollution as u64;
            if t.water_depth >= 10 {
                flooded_tiles += 1;
            }
            if t.fire_intensity > 0 {
                burning_tiles += 1;
            }
            match t.kind {
                TileKind::ZoneR => {
                    rci_counts[0] += 1;
                    population += t.density as u64 * 10;
                    if !t.powered {
                        unpowered_zones += 1;
                    }
                    if !t.watered {
                        unwatered_zones += 1;
                    }
                }
                TileKind::ZoneC => {
                    rci_counts[1] += 1;
                    if !t.powered {
                        unpowered_zones += 1;
                    }
                    if !t.watered {
                        unwatered_zones += 1;
                    }
                }
                TileKind::ZoneI => {
                    rci_counts[2] += 1;
                    if !t.powered {
                        unpowered_zones += 1;
                    }
                    if !t.watered {
                        unwatered_zones += 1;
                    }
                }
                TileKind::Road if t.traffic > sim_core::traffic::CONGESTION_THRESHOLD => {
                    congested_roads += 1;
                }
                TileKind::Avenue => {
                    avenue_count += 1;
                    if t.traffic > sim_core::traffic::CONGESTION_THRESHOLD {
                        congested_roads += 1;
                    }
                }
                TileKind::Bridge => {
                    bridge_count += 1;
                    if t.traffic > sim_core::traffic::CONGESTION_THRESHOLD {
                        congested_roads += 1;
                    }
                }
                TileKind::HydroDam => hydro_dam_count += 1,
                TileKind::Park => park_count += 1,
                TileKind::FireStation => fire_station_count += 1,
                TileKind::School => school_count += 1,
                _ => {}
            }
        }

        let n = self.world.tiles.len().max(1) as u64;
        CitySummary {
            tick: self.world.tick,
            funds: self.world.funds,
            population,
            rci_counts,
            unpowered_zones,
            unwatered_zones,
            congested_roads,
            avg_land_value: (land_sum / n) as u8,
            avg_pollution: (poll_sum / n) as u8,
            season: self.world.season,
            temperature: self.world.temperature,
            rain_intensity: self.world.rain_intensity,
            wind: self.world.wind,
            tax_rate: self.world.tax_rate,
            debt: self.world.debt,
            happiness: self.world.happiness,
            flooded_tiles,
            burning_tiles,
            park_count,
            fire_station_count,
            school_count,
            residents: self.world.residents,
            jobs: self.world.jobs,
            employed: self.world.employed,
            unemployment_rate: self.world.unemployment_rate,
            r_demand: self.world.r_demand,
            c_demand: self.world.c_demand,
            i_demand: self.world.i_demand,
            avg_congestion: self.world.avg_congestion,
            water_tower_count,
            avenue_count,
            hydro_dam_count,
            bridge_count,
        }
    }

    pub fn inspect_region(&self, x: usize, y: usize, radius: usize) -> RegionView {
        let (w, h) = (self.world.width, self.world.height);
        if w == 0 || h == 0 {
            return RegionView {
                x0: 0,
                y0: 0,
                width: 0,
                height: 0,
                tiles: Vec::new(),
            };
        }
        let x0 = x.saturating_sub(radius).min(w - 1);
        let y0 = y.saturating_sub(radius).min(h - 1);
        let x1 = x.saturating_add(radius).min(w - 1);
        let y1 = y.saturating_add(radius).min(h - 1);
        let rw = x1 - x0 + 1;
        let rh = y1 - y0 + 1;
        let mut tiles = Vec::with_capacity(rw * rh);
        for ry in y0..=y1 {
            for rx in x0..=x1 {
                tiles.push(self.world.tiles[ry * w + rx]);
            }
        }
        RegionView {
            x0,
            y0,
            width: rw,
            height: rh,
            tiles,
        }
    }

    pub fn get_snapshot(&self) -> WorldSnapshot {
        let n = self.world.tiles.len();
        let mut kinds = Vec::with_capacity(n);
        let mut densities = Vec::with_capacity(n);
        let mut powered = Vec::with_capacity(n);
        let mut watered = Vec::with_capacity(n);
        let mut traffic = Vec::with_capacity(n);
        let mut elevations = Vec::with_capacity(n);
        let mut water_depths = Vec::with_capacity(n);
        let mut voltages = Vec::with_capacity(n);
        let mut water_pressures = Vec::with_capacity(n);
        let mut fire_intensities = Vec::with_capacity(n);
        let mut soil_moistures = Vec::with_capacity(n);
        let mut water_storages = Vec::with_capacity(n);
        let mut congestions = Vec::with_capacity(n);
        let mut hydro_outputs = Vec::with_capacity(n);
        for t in &self.world.tiles {
            kinds.push(t.kind);
            densities.push(t.density);
            powered.push(t.powered);
            watered.push(t.watered);
            traffic.push(t.traffic);
            elevations.push(t.elevation);
            water_depths.push(t.water_depth);
            voltages.push(t.voltage);
            water_pressures.push(t.water_pressure);
            fire_intensities.push(t.fire_intensity);
            soil_moistures.push(t.soil_moisture);
            water_storages.push(0);
            congestions.push(t.congestion);
            hydro_outputs.push(t.hydro_output);
        }
        WorldSnapshot {
            width: self.world.width,
            height: self.world.height,
            tick: self.world.tick,
            funds: self.world.funds,
            season: self.world.season,
            temperature: self.world.temperature,
            rain_intensity: self.world.rain_intensity,
            wind: self.world.wind,
            tax_rate: self.world.tax_rate,
            debt: self.world.debt,
            happiness: self.world.happiness,
            residents: self.world.residents,
            jobs: self.world.jobs,
            employed: self.world.employed,
            unemployment_rate: self.world.unemployment_rate,
            r_demand: self.world.r_demand,
            c_demand: self.world.c_demand,
            i_demand: self.world.i_demand,
            avg_congestion: self.world.avg_congestion,
            kinds,
            densities,
            powered,
            watered,
            traffic,
            elevations,
            water_depths,
            voltages,
            water_pressures,
            fire_intensities,
            soil_moistures,
            water_storages,
            congestions,
            hydro_outputs,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = r#"[
        {"Build": {"x": 0, "y": 0, "kind": "PowerPlant"}},
        {"Build": {"x": 1, "y": 0, "kind": "WaterPump"}},
        {"Build": {"x": 1, "y": 1, "kind": "Water"}},
        {"Build": {"x": 2, "y": 0, "kind": "ZoneR"}},
        {"Build": {"x": 3, "y": 0, "kind": "ZoneR"}},
        {"Build": {"x": 4, "y": 0, "kind": "ZoneC"}},
        {"Build": {"x": 5, "y": 0, "kind": "ZoneI"}},
        {"Build": {"x": 2, "y": 1, "kind": "Road"}},
        {"Build": {"x": 3, "y": 1, "kind": "Road"}},
        {"Build": {"x": 4, "y": 1, "kind": "Road"}},
        {"Build": {"x": 5, "y": 1, "kind": "Road"}},
        {"Step": {"ticks": 100}}
    ]"#;

    #[test]
    fn scripted_json_sequence_grows_city_and_matches_snapshot() {
        let mut s = Session::new(8, 4, 12345);
        let ack = s.apply_json_command(SCRIPT).unwrap();
        assert_eq!(ack.applied, 12);
        assert_eq!(ack.tick, 100);

        let summary = s.get_summary();
        assert_eq!(summary.tick, 100);
        assert!(summary.population > 0, "expected population > 0");
        assert_eq!(summary.rci_counts, [2, 1, 1]);
        assert_eq!(summary.unpowered_zones, 0);
        assert_eq!(summary.unwatered_zones, 0);
        assert!(summary.funds != 0);

        let snap = s.get_snapshot();
        assert_eq!(snap.width, 8);
        assert_eq!(snap.height, 4);
        assert_eq!(snap.kinds.len(), 32);
        assert_eq!(snap.densities.len(), 32);
        assert_eq!(snap.powered.len(), 32);
        assert_eq!(snap.watered.len(), 32);
        assert_eq!(snap.traffic.len(), 32);
        assert_eq!(snap.elevations.len(), 32);
        assert_eq!(snap.water_depths.len(), 32);
        assert_eq!(snap.voltages.len(), 32);
        assert_eq!(snap.water_pressures.len(), 32);
        assert_eq!(snap.fire_intensities.len(), 32);

        let region = s.inspect_region(2, 0, 1);
        assert_eq!(region.width, 3);
        assert_eq!(region.height, 2);
        assert_eq!(region.tiles.len(), 6);
    }

    #[test]
    fn deterministic_sessions_produce_identical_snapshot_json() {
        let mut a = Session::new(8, 4, 777);
        let mut b = Session::new(8, 4, 777);
        a.apply_json_command(SCRIPT).unwrap();
        b.apply_json_command(SCRIPT).unwrap();

        let json_a = serde_json::to_string(&a.get_snapshot()).unwrap();
        let json_b = serde_json::to_string(&b.get_snapshot()).unwrap();
        assert_eq!(json_a, json_b);
    }

    #[test]
    fn summary_and_region_report_physics_weather_economy_and_services() {
        let mut s = Session::new(6, 3, 2026);
        s.world.set_elevation(2, 0, 2).unwrap();
        s.apply_json_command(
            r#"[
                {"SetTaxRate": {"rate": 9}},
                {"IssueBond": {"amount": 500}},
                {"Build": {"x": 0, "y": 0, "kind": "PowerPlant"}},
                {"Build": {"x": 1, "y": 0, "kind": "WaterPump"}},
                {"Build": {"x": 1, "y": 1, "kind": "Water"}},
                {"Build": {"x": 2, "y": 0, "kind": "ZoneR"}},
                {"Build": {"x": 3, "y": 0, "kind": "Park"}},
                {"Build": {"x": 4, "y": 0, "kind": "FireStation"}},
                {"Build": {"x": 5, "y": 0, "kind": "School"}},
                {"Step": {"ticks": 10}}
            ]"#,
        )
        .unwrap();

        let idx = s.world.index(2, 0).unwrap();
        s.world.tiles[idx].water_depth = 12;
        s.world.ignite(2, 0, 40).unwrap();

        let summary = s.get_summary();
        assert_eq!(summary.tax_rate, 9);
        assert_eq!(summary.debt, 500);
        assert_eq!(summary.season, Season::Spring);
        assert_eq!(summary.temperature, 22);
        assert_eq!(summary.park_count, 1);
        assert_eq!(summary.fire_station_count, 1);
        assert_eq!(summary.school_count, 1);
        assert_eq!(summary.flooded_tiles, 1);
        assert_eq!(summary.burning_tiles, 1);
        assert!(summary.happiness <= 100);

        let region = s.inspect_region(2, 0, 0);
        assert_eq!(region.tiles.len(), 1);
        let t = region.tiles[0];
        assert_eq!(t.elevation, 2);
        assert_eq!(t.water_depth, 12);
        assert_eq!(t.fire_intensity, 40);
        assert!(t.voltage > 0);
        assert!(t.water_pressure > 0);
    }

    #[test]
    fn session_with_terrain_is_deterministic_and_playable() {
        let a = Session::with_terrain(32, 32, 99);
        let b = Session::with_terrain(32, 32, 99);
        let snap_a = a.get_snapshot();
        let snap_b = b.get_snapshot();
        assert_eq!(
            serde_json::to_string(&snap_a).unwrap(),
            serde_json::to_string(&snap_b).unwrap()
        );
        assert!(snap_a.kinds.contains(&TileKind::Water));
        assert!(snap_a.elevations.iter().any(|&e| e <= 1));
        assert!(snap_a.elevations.iter().any(|&e| e >= 3));
    }

    #[test]
    fn session_json_roundtrip_preserves_determinism() {
        let mut orig = Session::with_terrain(16, 16, 42);
        orig.world.set_dynamic_weather(true);
        orig.apply_json_command(
            r#"[
                {"SetTaxRate": {"rate": 8}},
                {"IssueBond": {"amount": 500}},
                {"Build": {"x": 2, "y": 2, "kind": "PowerPlant"}},
                {"Build": {"x": 3, "y": 2, "kind": "ZoneR"}},
                {"Build": {"x": 4, "y": 2, "kind": "Road"}},
                {"Step": {"ticks": 25}}
            ]"#,
        )
        .unwrap();

        let saved = orig.to_json().unwrap();
        let mut reloaded = Session::from_json(&saved).unwrap();

        let step50 = r#"{"Step": {"ticks": 50}}"#;
        orig.apply_json_command(step50).unwrap();
        reloaded.apply_json_command(step50).unwrap();

        assert_eq!(orig.get_summary(), reloaded.get_summary());
        assert_eq!(
            serde_json::to_string(&orig.get_snapshot()).unwrap(),
            serde_json::to_string(&reloaded.get_snapshot()).unwrap()
        );
    }

    #[test]
    fn session_from_json_validates_invariants() {
        assert!(Session::from_json("not json").is_err());

        let s = Session::new(2, 2, 1);
        let json = s.to_json().unwrap();
        assert!(json.contains("\"version\":2"));

        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v["data"]["world"]["width"] = serde_json::json!(5);
        assert!(Session::from_json(&v.to_string()).is_err());

        let mut v1: serde_json::Value = serde_json::from_str(&json).unwrap();
        v1["version"] = serde_json::json!(1);
        assert!(Session::from_json(&v1.to_string()).is_err());

        let mut v99: serde_json::Value = serde_json::from_str(&json).unwrap();
        v99["version"] = serde_json::json!(99);
        assert!(Session::from_json(&v99.to_string()).is_err());
    }

    #[test]
    fn sim_api_v2_sync_exposes_economy_and_infrastructure() {
        let mut s = Session::new(6, 2, 303);
        s.world.funds = 1000;
        let elevs = [3u8, 2, 2, 1, 0, 0];
        for (x, &e) in elevs.iter().enumerate() {
            s.world
                .set_tile(
                    x,
                    0,
                    Tile {
                        kind: TileKind::Water,
                        elevation: e,
                        water_depth: if e > 0 { 10 } else { 0 },
                        ..Tile::default()
                    },
                )
                .unwrap();
        }
        s.apply_json_command(
            r#"[
                {"Build": {"x": 2, "y": 0, "kind": "HydroDam"}},
                {"Build": {"x": 4, "y": 0, "kind": "Bridge"}},
                {"Build": {"x": 1, "y": 1, "kind": "Avenue"}},
                {"Build": {"x": 2, "y": 1, "kind": "ZoneR"}},
                {"Build": {"x": 3, "y": 1, "kind": "ZoneC"}},
                {"Step": {"ticks": 10}}
            ]"#,
        )
        .unwrap();

        let summary = s.get_summary();
        assert_eq!(summary.avenue_count, 1);
        assert_eq!(summary.hydro_dam_count, 1);
        assert_eq!(summary.bridge_count, 1);
        assert_eq!(summary.water_tower_count, 0);
        assert!(summary.r_demand >= -100 && summary.r_demand <= 100);

        let snap = s.get_snapshot();
        let n = snap.width * snap.height;
        assert_eq!(snap.soil_moistures.len(), n);
        assert_eq!(snap.water_storages.len(), n);
        assert_eq!(snap.congestions.len(), n);
        assert_eq!(snap.hydro_outputs.len(), n);
        assert_eq!(snap.residents, summary.residents);
        assert_eq!(snap.jobs, summary.jobs);
        assert_eq!(snap.avg_congestion, summary.avg_congestion);

        let region = s.inspect_region(2, 0, 0);
        assert_eq!(region.tiles.len(), 1);
        assert_eq!(region.tiles[0].kind, TileKind::HydroDam);
        assert_eq!(region.tiles[0].hydro_output, snap.hydro_outputs[2]);
    }
}
