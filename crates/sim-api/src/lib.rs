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
    pub power_ratio: u8,
    pub water_ratio: u8,
    pub water_storage: u8,
    pub hydro_output: u32,
    pub damage: u8,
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
            power_ratio: b.power_ratio,
            water_ratio: b.water_ratio,
            water_storage: b.water_storage,
            hydro_output: b.hydro_output,
            damage: b.damage,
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
    pub job_accessibility: u8,
    pub unemployed: u32,
    pub unemployment_rate: u8,
    pub housing_affordability: u8,
    pub health_coverage: u8,
    pub garbage_coverage: u8,
    pub waste_backlog: u32,
    pub forecast_tax_10t: i64,
    pub forecast_maint_10t: i64,
    pub forecast_net_10t: i64,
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
pub struct BuildingDiagnostics {
    pub id: u32,
    pub kind: TileKind,
    pub status: String,
    pub powered: bool,
    pub watered: bool,
    pub power_ratio: u8,
    pub water_ratio: u8,
    pub damage: u8,
    pub local_pollution: u8,
    pub local_land_value: u8,
    pub local_affordability: Option<u8>,
    pub adjacent_congestion: u8,
    pub health_coverage: u8,
    pub employed: u32,
    pub assigned_workers: u32,
    pub jobs_available: u32,
    pub covered_residents: u32,
    pub patient_capacity: u32,
    pub service_quality: u8,
    pub causes: Vec<String>,
    pub suggestions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "layer", rename_all = "lowercase")]
pub enum OverlayData {
    Power {
        chunk_size: usize,
        coarse_w: usize,
        coarse_h: usize,
        values: Vec<u8>,
    },
    Water {
        chunk_size: usize,
        coarse_w: usize,
        coarse_h: usize,
        values: Vec<u8>,
    },
    Pollution {
        chunk_size: usize,
        coarse_w: usize,
        coarse_h: usize,
        values: Vec<u8>,
    },
    LandValue {
        chunk_size: usize,
        coarse_w: usize,
        coarse_h: usize,
        values: Vec<u8>,
    },
    Traffic {
        tiles: Vec<[u32; 3]>,
    },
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
    pub job_accessibility: u8,
    pub unemployed: u32,
    pub unemployment_rate: u8,
    pub housing_affordability: u8,
    pub health_coverage: u8,
    pub garbage_coverage: u8,
    pub waste_backlog: u32,
    pub forecast_tax_10t: i64,
    pub forecast_maint_10t: i64,
    pub forecast_net_10t: i64,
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
            job_accessibility: self.world.job_accessibility,
            unemployed: self.world.unemployed,
            unemployment_rate: self.world.unemployment_rate,
            housing_affordability: self.world.housing_affordability,
            health_coverage: self.world.health_coverage,
            garbage_coverage: self.world.garbage_coverage,
            waste_backlog: self.world.waste_backlog,
            forecast_tax_10t: self.world.last_tax_income * 10,
            forecast_maint_10t: self.world.last_maintenance * 10,
            forecast_net_10t: (self.world.last_tax_income - self.world.last_maintenance) * 10,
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
            job_accessibility: self.world.job_accessibility,
            unemployed: self.world.unemployed,
            unemployment_rate: self.world.unemployment_rate,
            housing_affordability: self.world.housing_affordability,
            health_coverage: self.world.health_coverage,
            garbage_coverage: self.world.garbage_coverage,
            waste_backlog: self.world.waste_backlog,
            forecast_tax_10t: self.world.last_tax_income * 10,
            forecast_maint_10t: self.world.last_maintenance * 10,
            forecast_net_10t: (self.world.last_tax_income - self.world.last_maintenance) * 10,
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

    pub fn building_diagnostics(&self, building_id: u32) -> Option<BuildingDiagnostics> {
        let b = self.world.get_building(building_id)?;
        let (w, h) = (self.world.width, self.world.height);
        let cx = b.x + (b.w as usize) / 2;
        let cy = b.y + (b.h as usize) / 2;
        let local_pollution = self.world.pollution_at(cx, cy);
        let local_land_value = self.world.land_value_at(cx, cy);
        let local_affordability = if b.kind == TileKind::ZoneR {
            let income_idx = sim_core::systems::city_income_index(
                self.world.workforce,
                self.world.employed,
                self.world.tax_rate,
            );
            Some(sim_core::systems::local_housing_affordability_with_income(
                income_idx,
                local_land_value,
            ))
        } else {
            None
        };

        let is_drivable = |k: TileKind| {
            matches!(
                k,
                TileKind::Road | TileKind::Avenue | TileKind::Highway | TileKind::Bridge
            )
        };
        let mut adjacent_congestion = 0u8;
        let (bx, by, bw, bh) = (b.x, b.y, b.w as usize, b.h as usize);
        if by > 0 {
            let y = by - 1;
            for dx in 0..bw {
                let t = self.world.tiles[y * w + (bx + dx)];
                if is_drivable(t.kind) {
                    adjacent_congestion = adjacent_congestion.max(t.congestion);
                }
            }
        }
        if by + bh < h {
            let y = by + bh;
            for dx in 0..bw {
                let t = self.world.tiles[y * w + (bx + dx)];
                if is_drivable(t.kind) {
                    adjacent_congestion = adjacent_congestion.max(t.congestion);
                }
            }
        }
        if bx > 0 {
            let x = bx - 1;
            for dy in 0..bh {
                let t = self.world.tiles[(by + dy) * w + x];
                if is_drivable(t.kind) {
                    adjacent_congestion = adjacent_congestion.max(t.congestion);
                }
            }
        }
        if bx + bw < w {
            let x = bx + bw;
            for dy in 0..bh {
                let t = self.world.tiles[(by + dy) * w + x];
                if is_drivable(t.kind) {
                    adjacent_congestion = adjacent_congestion.max(t.congestion);
                }
            }
        }

        let needs_power = matches!(
            b.kind,
            TileKind::ZoneR
                | TileKind::ZoneC
                | TileKind::ZoneI
                | TileKind::School
                | TileKind::FireStation
                | TileKind::Hospital
                | TileKind::GarbageFacility
                | TileKind::Substation
                | TileKind::WaterPump
                | TileKind::WaterTower
        );
        let needs_water = matches!(
            b.kind,
            TileKind::ZoneR
                | TileKind::ZoneC
                | TileKind::ZoneI
                | TileKind::School
                | TileKind::FireStation
                | TileKind::Hospital
                | TileKind::FireHydrant
        );

        let mut causes = Vec::new();
        let mut suggestions = Vec::new();

        if b.damage > 0 {
            causes.push(format!("Building damaged ({}%)", b.damage));
            suggestions.push("Repair building".to_string());
        }
        if needs_power && b.power_ratio == 0 {
            causes.push("No power".to_string());
            suggestions.push("Build PowerPlant or connect PowerLine/conductive zones".to_string());
        } else if needs_power && b.power_ratio < 100 {
            causes.push(format!("Power supply degraded ({}%)", b.power_ratio));
            suggestions.push("Add PowerPlant/HydroDam capacity to meet grid demand".to_string());
        }
        if needs_water && b.water_ratio == 0 {
            causes.push("No water".to_string());
            suggestions.push("Build WaterPump near water or connect roads/WaterTower".to_string());
        } else if needs_water && b.water_ratio < 100 {
            causes.push(format!("Water pressure degraded ({}%)", b.water_ratio));
            suggestions.push("Add WaterPump or WaterTower closer to this building".to_string());
        }
        if adjacent_congestion >= 100 {
            causes.push(format!("High adjacent road congestion ({adjacent_congestion})"));
            suggestions.push("Upgrade road to Avenue/Highway or add alternate routes".to_string());
        }
        if matches!(b.kind, TileKind::ZoneR | TileKind::ZoneC) && local_pollution >= 80 {
            causes.push(format!("High local pollution ({local_pollution})"));
            suggestions.push("Add Park or move ZoneI/PowerPlant away".to_string());
        }
        if let Some(aff) = local_affordability {
            if aff < 40 {
                causes.push(format!("Low housing affordability ({aff}/100)"));
                suggestions.push(
                    "Lower tax rate or build ZoneR in moderate land-value areas".to_string(),
                );
            }
        }
        if matches!(b.kind, TileKind::ZoneC | TileKind::ZoneI)
            && self.world.jobs_available > self.world.workforce
        {
            causes.push("City labor shortage (jobs exceed workforce)".to_string());
            suggestions.push("Build more ZoneR to expand the workforce".to_string());
        }
        if b.kind == TileKind::ZoneR
            && self.world.workforce > 0
            && self.world.unemployment_rate >= 25
        {
            causes.push(format!(
                "High city unemployment ({}%)",
                self.world.unemployment_rate
            ));
            suggestions.push("Build more powered & watered ZoneC/ZoneI for jobs".to_string());
        }
        if matches!(b.kind, TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI)
            && !sim_core::traffic::building_has_road_access(&self.world, b)
        {
            causes.push("No road access within 2 tiles".to_string());
            suggestions.push("Build a Road/Avenue within 2 tiles of this building".to_string());
        }
        if b.kind == TileKind::ZoneR
            && !sim_core::systems::is_zone_r_covered_by_hospital(&self.world, b)
        {
            causes.push("No Hospital health coverage".to_string());
            suggestions.push("Build a powered & watered Hospital nearby".to_string());
        }
        if b.kind == TileKind::ZoneR
            && self.world.residents > 0
            && self.world.garbage_coverage < 80
        {
            causes.push(format!(
                "Low city garbage coverage ({}%)",
                self.world.garbage_coverage
            ));
            suggestions.push("Build a powered GarbageFacility away from ZoneR".to_string());
        }

        let missing_util = (needs_power && !b.powered) || (needs_water && !b.watered);
        let status = if missing_util || causes.len() >= 2 {
            "Declining"
        } else if causes.len() == 1 {
            "Stable"
        } else {
            "Thriving"
        }
        .to_string();

        Some(BuildingDiagnostics {
            id: b.id,
            kind: b.kind,
            status,
            powered: b.powered,
            watered: b.watered,
            power_ratio: b.power_ratio,
            water_ratio: b.water_ratio,
            damage: b.damage,
            local_pollution,
            local_land_value,
            local_affordability,
            adjacent_congestion,
            health_coverage: b.health_coverage,
            employed: b.employed,
            assigned_workers: b.assigned_workers,
            jobs_available: b.jobs_available,
            covered_residents: b.covered_residents,
            patient_capacity: b.patient_capacity,
            service_quality: b.service_quality,
            causes,
            suggestions,
        })
    }

    pub fn overlay_data(&self, layer: &str) -> Option<OverlayData> {
        let (w, h) = (self.world.width, self.world.height);
        let (cw, ch) = (self.world.coarse.width, self.world.coarse.height);
        match layer {
            "power" => {
                let mut values = vec![0u8; cw * ch];
                for cy in 0..ch {
                    let y0 = cy * CHUNK_SIZE;
                    let y1 = (y0 + CHUNK_SIZE).min(h);
                    for cx in 0..cw {
                        let x0 = cx * CHUNK_SIZE;
                        let x1 = (x0 + CHUNK_SIZE).min(w);
                        let mut mx = 0u8;
                        for y in y0..y1 {
                            for x in x0..x1 {
                                let v = self.world.tiles[y * w + x].voltage;
                                if v > mx {
                                    mx = v;
                                }
                            }
                        }
                        values[cy * cw + cx] = mx;
                    }
                }
                Some(OverlayData::Power {
                    chunk_size: CHUNK_SIZE,
                    coarse_w: cw,
                    coarse_h: ch,
                    values,
                })
            }
            "water" => {
                let mut values = vec![0u8; cw * ch];
                for cy in 0..ch {
                    let y0 = cy * CHUNK_SIZE;
                    let y1 = (y0 + CHUNK_SIZE).min(h);
                    for cx in 0..cw {
                        let x0 = cx * CHUNK_SIZE;
                        let x1 = (x0 + CHUNK_SIZE).min(w);
                        let mut mx = 0u8;
                        for y in y0..y1 {
                            for x in x0..x1 {
                                let v = self.world.tiles[y * w + x].water_pressure;
                                if v > mx {
                                    mx = v;
                                }
                            }
                        }
                        values[cy * cw + cx] = mx;
                    }
                }
                Some(OverlayData::Water {
                    chunk_size: CHUNK_SIZE,
                    coarse_w: cw,
                    coarse_h: ch,
                    values,
                })
            }
            "pollution" => Some(OverlayData::Pollution {
                chunk_size: CHUNK_SIZE,
                coarse_w: cw,
                coarse_h: ch,
                values: self.world.coarse.pollution.clone(),
            }),
            "land_value" => Some(OverlayData::LandValue {
                chunk_size: CHUNK_SIZE,
                coarse_w: cw,
                coarse_h: ch,
                values: self.world.coarse.land_value.clone(),
            }),
            "traffic" => {
                let mut tiles = Vec::new();
                for (idx, t) in self.world.tiles.iter().enumerate() {
                    if t.traffic > 0 {
                        let x = (idx % w) as u32;
                        let y = (idx / w) as u32;
                        tiles.push([x, y, t.congestion as u32]);
                    }
                }
                Some(OverlayData::Traffic { tiles })
            }
            _ => None,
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

    #[test]
    fn building_diagnostics_declining_vs_healthy() {
        // 1) Unpowered & unwatered ZoneR -> Declining with causes & suggestions
        let mut s_bad = Session::new(32, 32, 501);
        s_bad.world.funds = 50_000;
        s_bad
            .apply_json_command(
                r#"{"Build": {"x": 4, "y": 4, "w": 6, "h": 6, "floors": 2, "kind": "ZoneR"}}"#,
            )
            .unwrap();
        s_bad.apply_json_command(r#"{"Step": {"ticks": 1}}"#).unwrap();
        let bad_id = s_bad.world.buildings[0].id;
        let diag_bad = s_bad.building_diagnostics(bad_id).unwrap();
        assert_eq!(diag_bad.status, "Declining");
        assert!(!diag_bad.powered);
        assert!(!diag_bad.watered);
        assert!(diag_bad.local_affordability.is_some());
        assert!(!diag_bad.causes.is_empty());
        assert!(!diag_bad.suggestions.is_empty());
        assert!(s_bad.building_diagnostics(9999).is_none());

        // 2) Powered & watered ZoneR with Hospital, GarbageFacility, and matching jobs -> Thriving
        let mut s_ok = Session::new(48, 24, 502);
        s_ok.world.funds = 200_000;
        s_ok.apply_json_command(SCRIPT).unwrap();
        s_ok.apply_json_command(
            r#"[
                {"Build": {"x": 36, "y": 0, "w": 8, "h": 8, "floors": 1, "kind": "Hospital"}},
                {"Build": {"x": 0, "y": 12, "w": 6, "h": 6, "floors": 1, "kind": "GarbageFacility"}},
                {"Step": {"ticks": 5}}
            ]"#,
        )
        .unwrap();
        let zone_r_id = s_ok
            .world
            .buildings
            .iter()
            .find(|b| b.kind == TileKind::ZoneR)
            .unwrap()
            .id;
        let diag_ok = s_ok.building_diagnostics(zone_r_id).unwrap();
        assert!(diag_ok.powered);
        assert!(diag_ok.watered);
        assert_eq!(diag_ok.damage, 0);
        assert_ne!(diag_ok.status, "Declining");
    }

    #[test]
    fn overlay_data_power_water_traffic_valid() {
        let mut s = Session::new(40, 16, 503);
        s.world.funds = 50_000;
        s.apply_json_command(SCRIPT).unwrap();

        match s.overlay_data("power").unwrap() {
            OverlayData::Power {
                chunk_size,
                coarse_w,
                coarse_h,
                values,
            } => {
                assert_eq!(chunk_size, CHUNK_SIZE);
                assert_eq!(coarse_w, 5);
                assert_eq!(coarse_h, 2);
                assert_eq!(values.len(), 10);
                assert!(values.iter().any(|&v| v > 0));
            }
            _ => panic!("expected Power overlay"),
        }

        match s.overlay_data("water").unwrap() {
            OverlayData::Water {
                chunk_size,
                coarse_w,
                coarse_h,
                values,
            } => {
                assert_eq!(chunk_size, CHUNK_SIZE);
                assert_eq!(coarse_w, 5);
                assert_eq!(coarse_h, 2);
                assert_eq!(values.len(), 10);
                assert!(values.iter().any(|&v| v > 0));
            }
            _ => panic!("expected Water overlay"),
        }

        match s.overlay_data("traffic").unwrap() {
            OverlayData::Traffic { tiles } => {
                assert!(!tiles.is_empty());
                assert!(tiles.iter().all(|&[x, y, _]| (x as usize) < 40 && (y as usize) < 16));
            }
            _ => panic!("expected Traffic overlay"),
        }

        match s.overlay_data("pollution").unwrap() {
            OverlayData::Pollution {
                coarse_w,
                coarse_h,
                values,
                ..
            } => {
                assert_eq!(coarse_w, 5);
                assert_eq!(coarse_h, 2);
                assert_eq!(values.len(), 10);
            }
            _ => panic!("expected Pollution overlay"),
        }

        match s.overlay_data("land_value").unwrap() {
            OverlayData::LandValue {
                coarse_w,
                coarse_h,
                values,
                ..
            } => {
                assert_eq!(coarse_w, 5);
                assert_eq!(coarse_h, 2);
                assert_eq!(values.len(), 10);
            }
            _ => panic!("expected LandValue overlay"),
        }

        assert!(s.overlay_data("unknown").is_none());
    }
}
