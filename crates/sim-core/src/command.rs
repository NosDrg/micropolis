use serde::{Deserialize, Serialize};

use crate::building::{
    build_cost, max_floors, repair_cost, upgrade_floors_cost, validate_footprint, Building,
};
use crate::tile::{Tile, TileKind};
use crate::world::{World, MAX_DEBT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    Build {
        x: usize,
        y: usize,
        w: u16,
        h: u16,
        floors: u8,
        kind: TileKind,
    },
    UpgradeFloors {
        building_id: u32,
        target_floors: u8,
    },
    Repair {
        building_id: u32,
    },
    Bulldoze {
        x: usize,
        y: usize,
    },
    Step {
        ticks: u32,
    },
    SetTaxRate {
        rate: u8,
    },
    IssueBond {
        amount: i64,
    },
    RepayBond {
        amount: i64,
    },
}

fn affects_road_topology(kind: TileKind) -> bool {
    matches!(
        kind,
        TileKind::Road
            | TileKind::Avenue
            | TileKind::Highway
            | TileKind::Bridge
            | TileKind::ZoneR
            | TileKind::ZoneC
            | TileKind::ZoneI
    )
}

impl World {
    pub fn apply_command(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Build {
                x,
                y,
                w,
                h,
                floors,
                kind,
            } => {
                validate_footprint(kind, w, h, floors)?;
                let w_usize = w as usize;
                let h_usize = h as usize;
                if x.checked_add(w_usize).is_none_or(|end_x| end_x > self.width)
                    || y.checked_add(h_usize).is_none_or(|end_y| end_y > self.height)
                {
                    return Err(format!(
                        "footprint {w}x{h} at ({x}, {y}) out of bounds ({}x{})",
                        self.width, self.height
                    ));
                }

                // Check terrain and overlap across entire footprint
                for dy in 0..h_usize {
                    for dx in 0..w_usize {
                        let tx = x + dx;
                        let ty = y + dy;
                        let tile = self.tiles[ty * self.width + tx];
                        if tile.building_id.is_some() {
                            return Err(format!("overlap with existing building at ({tx}, {ty})"));
                        }
                        match kind {
                            TileKind::Bridge | TileKind::HydroDam => {
                                if tile.kind != TileKind::Water {
                                    return Err(format!(
                                        "{kind:?} can only be built on Water (found {:?} at ({tx}, {ty}))",
                                        tile.kind
                                    ));
                                }
                            }
                            TileKind::Water | TileKind::Empty | TileKind::PowerLine => {}
                            _ => {
                                if tile.kind == TileKind::Water {
                                    return Err(format!(
                                        "{kind:?} cannot be built on Water at ({tx}, {ty})"
                                    ));
                                }
                            }
                        }
                    }
                }

                let cost = build_cost(kind, w, h, floors);
                self.funds -= cost;

                if matches!(kind, TileKind::Water | TileKind::Empty) {
                    for dy in 0..h_usize {
                        for dx in 0..w_usize {
                            let idx = (y + dy) * self.width + (x + dx);
                            self.tiles[idx].kind = kind;
                            self.tiles[idx].building_id = None;
                            if kind == TileKind::Water {
                                self.mark_hydro_chunk_active(x + dx, y + dy);
                            }
                        }
                    }
                    return Ok(());
                }

                let id = self.next_building_id;
                self.next_building_id += 1;

                self.buildings.push(Building {
                    id,
                    kind,
                    x,
                    y,
                    w,
                    h,
                    floors,
                    powered: false,
                    watered: false,
                    power_ratio: 0,
                    water_ratio: 0,
                    water_storage: 0,
                    hydro_output: 0,
                    damage: 0,
                });

                for dy in 0..h_usize {
                    for dx in 0..w_usize {
                        let idx = (y + dy) * self.width + (x + dx);
                        self.tiles[idx].kind = kind;
                        self.tiles[idx].building_id = Some(id);
                        if matches!(kind, TileKind::HydroDam | TileKind::Bridge) {
                            self.mark_hydro_chunk_active(x + dx, y + dy);
                        }
                    }
                }
                if affects_road_topology(kind) {
                    self.road_version = self.road_version.wrapping_add(1);
                }
                self.power_version = self.power_version.wrapping_add(1);
                self.water_version = self.water_version.wrapping_add(1);
                Ok(())
            }
            Command::UpgradeFloors {
                building_id,
                target_floors,
            } => {
                let idx = self
                    .buildings
                    .iter()
                    .position(|b| b.id == building_id)
                    .ok_or_else(|| format!("building not found: {building_id}"))?;
                let b = &self.buildings[idx];
                let max_f = max_floors(b.kind);
                if target_floors <= b.floors {
                    return Err(format!(
                        "target_floors ({target_floors}) must be greater than current floors ({})",
                        b.floors
                    ));
                }
                if target_floors > max_f {
                    return Err(format!(
                        "target_floors ({target_floors}) exceeds max floors ({max_f}) for {:?}",
                        b.kind
                    ));
                }
                let cost = upgrade_floors_cost(b.kind, b.w, b.h, b.floors, target_floors);
                self.funds -= cost;
                self.buildings[idx].floors = target_floors;
                self.power_version = self.power_version.wrapping_add(1);
                self.water_version = self.water_version.wrapping_add(1);
                Ok(())
            }
            Command::Repair { building_id } => {
                let idx = self
                    .buildings
                    .iter()
                    .position(|b| b.id == building_id)
                    .ok_or_else(|| format!("building not found: {building_id}"))?;
                let b = &self.buildings[idx];
                if b.damage == 0 {
                    return Err(format!("building {building_id} is not damaged"));
                }
                let cost = repair_cost(b);
                let kind = b.kind;
                self.funds -= cost;
                self.buildings[idx].damage = 0;
                if matches!(
                    kind,
                    TileKind::PowerPlant
                        | TileKind::Substation
                        | TileKind::PowerLine
                        | TileKind::HydroDam
                        | TileKind::WaterPump
                        | TileKind::WaterTower
                        | TileKind::WaterPipe
                        | TileKind::School
                        | TileKind::FireStation
                        | TileKind::Hospital
                        | TileKind::GarbageFacility
                        | TileKind::FireHydrant
                ) {
                    self.power_version = self.power_version.wrapping_add(1);
                    self.water_version = self.water_version.wrapping_add(1);
                }
                Ok(())
            }
            Command::Bulldoze { x, y } => {
                let tile = *self
                    .get_tile(x, y)
                    .ok_or_else(|| format!("out of bounds: ({x}, {y})"))?;
                if let Some(id) = tile.building_id {
                    if let Some(pos) = self.buildings.iter().position(|b| b.id == id) {
                        let b = self.buildings.remove(pos);
                        let restore_water = matches!(b.kind, TileKind::Bridge | TileKind::HydroDam);
                        for dy in 0..(b.h as usize) {
                            for dx in 0..(b.w as usize) {
                                let idx = (b.y + dy) * self.width + (b.x + dx);
                                let old = self.tiles[idx];
                                self.tiles[idx] = if restore_water {
                                    Tile {
                                        kind: TileKind::Water,
                                        elevation: old.elevation,
                                        water_depth: old.water_depth,
                                        ..Tile::default()
                                    }
                                } else {
                                    Tile {
                                        elevation: old.elevation,
                                        ..Tile::default()
                                    }
                                };
                            }
                        }
                        if affects_road_topology(b.kind) {
                            self.road_version = self.road_version.wrapping_add(1);
                        }
                        self.power_version = self.power_version.wrapping_add(1);
                        self.water_version = self.water_version.wrapping_add(1);
                        return Ok(());
                    }
                }
                let new_tile = if matches!(tile.kind, TileKind::Bridge | TileKind::HydroDam) {
                    Tile {
                        kind: TileKind::Water,
                        elevation: tile.elevation,
                        water_depth: tile.water_depth,
                        ..Tile::default()
                    }
                } else {
                    Tile {
                        elevation: tile.elevation,
                        ..Tile::default()
                    }
                };
                self.set_tile(x, y, new_tile)
            }
            Command::Step { ticks } => {
                self.step(ticks);
                Ok(())
            }
            Command::SetTaxRate { rate } => {
                if rate > 20 {
                    return Err(format!("tax rate out of range (0..=20): {rate}"));
                }
                self.tax_rate = rate;
                Ok(())
            }
            Command::IssueBond { amount } => {
                if amount <= 0 {
                    return Err(format!("bond amount must be positive: {amount}"));
                }
                if self.debt.saturating_add(amount) > MAX_DEBT {
                    return Err(format!("exceeds MAX_DEBT ({MAX_DEBT})"));
                }
                self.debt += amount;
                self.funds += amount;
                Ok(())
            }
            Command::RepayBond { amount } => {
                if amount <= 0 {
                    return Err(format!("repay amount must be positive: {amount}"));
                }
                if amount > self.debt {
                    return Err(format!("repay amount exceeds debt ({})", self.debt));
                }
                if self.funds < amount {
                    return Err(format!("insufficient funds ({})", self.funds));
                }
                self.debt -= amount;
                self.funds -= amount;
                Ok(())
            }
        }
    }
}
