use serde::{Deserialize, Serialize};
pub use sim_core::{Command, Commuter, Tile, TileKind, World};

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
    pub kinds: Vec<TileKind>,
    pub densities: Vec<u8>,
    pub powered: Vec<bool>,
    pub watered: Vec<bool>,
    pub traffic: Vec<u8>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum CommandPayload {
    Single(Command),
    Batch(Vec<Command>),
}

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

        for t in &self.world.tiles {
            land_sum += t.land_value as u64;
            poll_sum += t.pollution as u64;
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
        for t in &self.world.tiles {
            kinds.push(t.kind);
            densities.push(t.density);
            powered.push(t.powered);
            watered.push(t.watered);
            traffic.push(t.traffic);
        }
        WorldSnapshot {
            width: self.world.width,
            height: self.world.height,
            tick: self.world.tick,
            funds: self.world.funds,
            kinds,
            densities,
            powered,
            watered,
            traffic,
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
}
