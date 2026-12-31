use serde::{Deserialize, Serialize};
pub use sim_core::{
    Building, CoarseGrid, Command, Commuter, SaveFile, Season, Tile, TileKind, World, CHUNK_SIZE,
    SAVE_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionAck {
    pub applied: usize,
    pub tick: u64,
    pub funds: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildingView {
    pub id: u32,
    pub kind: TileKind,
    pub x: usize,
    pub y: usize,
    pub w: u16,
    pub h: u16,
    pub floors: u8,
    pub powered: bool,
    pub watered: bool,
    pub water_storage: u8,
    pub hydro_output: u32,
}

impl From<&Building> for BuildingView {
    fn from(b: &Building) -> Self {
        Self {
            id: b.id,
            kind: b.kind,
            x: b.x,
            y: b.y,
            w: b.w,
            h: b.h,
            floors: b.floors,
            powered: b.powered,
            watered: b.watered,
            water_storage: b.water_storage,
            hydro_output: b.hydro_output,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoarseLayers {
    pub chunk_size: usize,
    pub coarse_w: usize,
    pub coarse_h: usize,
    pub pollutions: Vec<u8>,
    pub land_values: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionTile {
    pub kind: TileKind,
    pub elevation: u8,
    pub building_id: Option<u32>,
    pub powered: bool,
    pub watered: bool,
    pub pollution: u8,
    pub land_value: u8,
    pub traffic: u8,
    pub water_depth: u16,
    pub voltage: u8,
    pub water_pressure: u8,
    pub fire_intensity: u8,
    pub soil_moisture: u8,
    pub congestion: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CitySummary {
    pub tick: u64,
    pub funds: i64,
    pub population: u64,
    pub building_count: usize,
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
    pub fire_hydrant_count: usize,
    pub school_count: usize,
    pub residents: u32,
    pub workforce: u32,
    pub jobs: u32,
    pub jobs_available: u32,
    pub employed: u32,
    pub unemployed: u32,
    pub unemployment_rate: u8,
    pub housing_affordability: u8,
    pub r_demand: i16,
    pub c_demand: i16,
    pub i_demand: i16,
    pub avg_congestion: u8,
    pub water_tower_count: usize,
    pub avenue_count: usize,
    pub highway_count: usize,
    pub hydro_dam_count: usize,
    pub bridge_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegionView {
    pub x0: usize,
    pub y0: usize,
    pub width: usize,
    pub height: usize,
    pub tiles: Vec<RegionTile>,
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
    pub workforce: u32,
    pub jobs: u32,
    pub jobs_available: u32,
    pub employed: u32,
    pub unemployed: u32,
    pub unemployment_rate: u8,
    pub housing_affordability: u8,
    pub r_demand: i16,
    pub c_demand: i16,
    pub i_demand: i16,
    pub avg_congestion: u8,
    pub buildings: Vec<BuildingView>,
    pub coarse_layers: CoarseLayers,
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
        session.world.validate_invariants()?;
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
        let population = self.world.residents as u64;
        let mut rci_counts = [0usize; 3];
        let mut unpowered_zones = 0usize;
        let mut unwatered_zones = 0usize;
        let mut congested_roads = 0usize;
        let mut flooded_tiles = 0usize;
        let mut burning_tiles = 0usize;
        let mut park_count = 0usize;
        let mut fire_station_count = 0usize;
        let mut fire_hydrant_count = 0usize;
        let mut school_count = 0usize;
        let mut water_tower_count = 0usize;
        let mut avenue_count = 0usize;
        let mut highway_count = 0usize;
        let mut hydro_dam_count = 0usize;
        let mut bridge_count = 0usize;

        for b in &self.world.buildings {
            match b.kind {
                TileKind::ZoneR => {
                    rci_counts[0] += 1;
                    if !b.powered {
                        unpowered_zones += 1;
                    }
                    if !b.watered {
                        unwatered_zones += 1;
                    }
                }
                TileKind::ZoneC => {
                    rci_counts[1] += 1;
                    if !b.powered {
                        unpowered_zones += 1;
                    }
                    if !b.watered {
                        unwatered_zones += 1;
                    }
                }
                TileKind::ZoneI => {
                    rci_counts[2] += 1;
                    if !b.powered {
                        unpowered_zones += 1;
                    }
                    if !b.watered {
                        unwatered_zones += 1;
                    }
                }
                TileKind::Park => park_count += 1,
                TileKind::FireStation => fire_station_count += 1,
                TileKind::FireHydrant => fire_hydrant_count += 1,
                TileKind::School => school_count += 1,
                TileKind::WaterTower => water_tower_count += 1,
                TileKind::Avenue => avenue_count += 1,
                TileKind::Highway => highway_count += 1,
                TileKind::HydroDam => hydro_dam_count += 1,
                TileKind::Bridge => bridge_count += 1,
                _ => {}
            }
        }

        let cn = self.world.coarse.pollution.len().max(1) as u64;
        let land_sum: u64 = self.world.coarse.land_value.iter().map(|&v| v as u64).sum();
        let poll_sum: u64 = self.world.coarse.pollution.iter().map(|&v| v as u64).sum();

        for t in &self.world.tiles {
            if t.water_depth >= 10 {
                flooded_tiles += 1;
            }
            if t.fire_intensity > 0 {
                burning_tiles += 1;
            }
            if matches!(
                t.kind,
                TileKind::Road | TileKind::Avenue | TileKind::Highway | TileKind::Bridge
            ) && t.traffic > sim_core::traffic::CONGESTION_THRESHOLD
            {
                congested_roads += 1;
            }
        }

        CitySummary {
            tick: self.world.tick,
            funds: self.world.funds,
            population,
            building_count: self.world.buildings.len(),
            rci_counts,
            unpowered_zones,
            unwatered_zones,
            congested_roads,
            avg_land_value: (land_sum / cn) as u8,
            avg_pollution: (poll_sum / cn) as u8,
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
            fire_hydrant_count,
            school_count,
            residents: self.world.residents,
            workforce: self.world.workforce,
            jobs: self.world.jobs,
            jobs_available: self.world.jobs_available,
            employed: self.world.employed,
            unemployed: self.world.unemployed,
            unemployment_rate: self.world.unemployment_rate,
            housing_affordability: self.world.housing_affordability,
            r_demand: self.world.r_demand,
            c_demand: self.world.c_demand,
            i_demand: self.world.i_demand,
            avg_congestion: self.world.avg_congestion,
            water_tower_count,
            avenue_count,
            highway_count,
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
                let t = self.world.tiles[ry * w + rx];
                tiles.push(RegionTile {
                    kind: t.kind,
                    elevation: t.elevation,
                    building_id: t.building_id,
                    powered: t.powered,
                    watered: t.watered,
                    pollution: self.world.pollution_at(rx, ry),
                    land_value: self.world.land_value_at(rx, ry),
                    traffic: t.traffic,
                    water_depth: t.water_depth,
                    voltage: t.voltage,
                    water_pressure: t.water_pressure,
                    fire_intensity: t.fire_intensity,
                    soil_moisture: t.soil_moisture,
                    congestion: t.congestion,
                });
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
            workforce: self.world.workforce,
            jobs: self.world.jobs,
            jobs_available: self.world.jobs_available,
            employed: self.world.employed,
            unemployed: self.world.unemployed,
            unemployment_rate: self.world.unemployment_rate,
            housing_affordability: self.world.housing_affordability,
            r_demand: self.world.r_demand,
            c_demand: self.world.c_demand,
            i_demand: self.world.i_demand,
            avg_congestion: self.world.avg_congestion,
            buildings: self.world.buildings.iter().map(BuildingView::from).collect(),
            coarse_layers: CoarseLayers {
                chunk_size: CHUNK_SIZE,
                coarse_w: self.world.coarse.width,
                coarse_h: self.world.coarse.height,
                pollutions: self.world.coarse.pollution.clone(),
                land_values: self.world.coarse.land_value.clone(),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCRIPT: &str = r#"[
        {"Build": {"x": 0, "y": 0, "w": 12, "h": 12, "floors": 1, "kind": "PowerPlant"}},
        {"Build": {"x": 12, "y": 0, "w": 6, "h": 6, "floors": 1, "kind": "WaterPump"}},
        {"Build": {"x": 12, "y": 6, "w": 6, "h": 2, "floors": 1, "kind": "Water"}},
        {"Build": {"x": 18, "y": 0, "w": 6, "h": 6, "floors": 2, "kind": "ZoneR"}},
        {"Build": {"x": 24, "y": 0, "w": 6, "h": 6, "floors": 2, "kind": "ZoneC"}},
        {"Build": {"x": 30, "y": 0, "w": 6, "h": 6, "floors": 2, "kind": "ZoneI"}},
        {"Build": {"x": 18, "y": 6, "w": 18, "h": 4, "floors": 1, "kind": "Road"}},
        {"Build": {"x": 18, "y": 10, "w": 1, "h": 1, "floors": 1, "kind": "FireHydrant"}},
        {"Step": {"ticks": 20}}
    ]"#;

    #[test]
    fn scripted_json_sequence_and_v3_snapshot_schema() {
        let mut s = Session::new(40, 16, 12345);
        s.world.funds = 50_000;
        let ack = s.apply_json_command(SCRIPT).unwrap();
        assert_eq!(ack.applied, 9);
        assert_eq!(ack.tick, 20);

        let summary = s.get_summary();
        assert_eq!(summary.tick, 20);
        assert!(summary.population > 0);
        assert_eq!(summary.building_count, 7); // Water is not a Building
        assert_eq!(summary.rci_counts, [1, 1, 1]);
        assert_eq!(summary.fire_hydrant_count, 1);
        assert_eq!(summary.unpowered_zones, 0);
        assert_eq!(summary.unwatered_zones, 0);

        let snap = s.get_snapshot();
        assert_eq!(snap.width, 40);
        assert_eq!(snap.height, 16);
        assert_eq!(snap.buildings.len(), 7);
        assert_eq!(snap.coarse_layers.chunk_size, CHUNK_SIZE);
        assert_eq!(snap.coarse_layers.coarse_w, 5);
        assert_eq!(snap.coarse_layers.coarse_h, 2);
        assert_eq!(snap.coarse_layers.pollutions.len(), 10);
        assert_eq!(snap.coarse_layers.land_values.len(), 10);

        // inspect_region exposes building_id, pollution, and land_value
        let region = s.inspect_region(18, 0, 1);
        assert_eq!(region.width, 3);
        assert_eq!(region.height, 2);
        assert!(region.tiles.iter().any(|t| t.building_id.is_some()));
        assert_eq!(region.tiles[0].land_value, s.world.land_value_at(17, 0));
    }

    #[test]
    fn upgrade_floors_json_command_works() {
        let mut s = Session::new(32, 32, 1);
        s.world.funds = 50_000;
        s.apply_json_command(
            r#"{"Build": {"x": 0, "y": 0, "w": 6, "h": 6, "floors": 1, "kind": "ZoneR"}}"#,
        )
        .unwrap();
        let bid = s.world.buildings[0].id;
        s.apply_json_command(&format!(
            r#"{{"UpgradeFloors": {{"building_id": {bid}, "target_floors": 4}}}}"#
        ))
        .unwrap();
        assert_eq!(s.world.buildings[0].floors, 4);
    }

    #[test]
    fn savefile_v3_roundtrip_preserves_determinism() {
        let mut orig = Session::new(40, 16, 42);
        orig.world.funds = 50_000;
        orig.world.set_dynamic_weather(true);
        orig.apply_json_command(SCRIPT).unwrap();

        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = Session::from_json(&saved).unwrap();

        let step30 = r#"{"Step": {"ticks": 30}}"#;
        orig.apply_json_command(step30).unwrap();
        reloaded.apply_json_command(step30).unwrap();

        assert_eq!(orig.get_summary(), reloaded.get_summary());
        assert_eq!(
            serde_json::to_string(&orig.get_snapshot()).unwrap(),
            serde_json::to_string(&reloaded.get_snapshot()).unwrap()
        );
    }

    #[test]
    fn savefile_v3_rejects_v2_and_corrupt_invariants() {
        assert!(Session::from_json("not json").is_err());

        let s = Session::new(16, 16, 1);
        let json = s.to_json().unwrap();
        assert!(json.contains("\"version\":3"));

        let mut v2: serde_json::Value = serde_json::from_str(&json).unwrap();
        v2["version"] = serde_json::json!(2);
        assert!(Session::from_json(&v2.to_string()).is_err());

        let mut bad_w: serde_json::Value = serde_json::from_str(&json).unwrap();
        bad_w["data"]["world"]["width"] = serde_json::json!(5);
        assert!(Session::from_json(&bad_w.to_string()).is_err());
    }
}
