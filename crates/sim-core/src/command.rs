use serde::{Deserialize, Serialize};

use crate::building::{
    build_cost, max_floors, repair_cost, unit_cost, upgrade_floors_cost, validate_footprint,
    Building,
};
use crate::tile::{Tile, TileKind, FLAG_POWER_LINE, FLAG_WATER_PIPE};
use crate::world::{World, MAX_DEBT};

pub const MAX_AUTO_FLATTEN_DIFF: u8 = 6;
pub const GRADING_COST_PER_UNIT: i64 = 2;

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

                // Seamless PowerLine / WaterPipe placement: shared utility_flags layer allows
                // overlapping PowerLine + WaterPipe + Road/Avenue/Highway/Bridge without error.
                if matches!(kind, TileKind::PowerLine | TileKind::WaterPipe) {
                    let is_power = kind == TileKind::PowerLine;
                    let flag = if is_power {
                        FLAG_POWER_LINE
                    } else {
                        FLAG_WATER_PIPE
                    };
                    let mut new_shared_tiles: Vec<usize> = Vec::new();
                    let mut new_empty_tiles: Vec<(usize, usize)> = Vec::new();

                    for dy in 0..h_usize {
                        for dx in 0..w_usize {
                            let tx = x + dx;
                            let ty = y + dy;
                            let idx = ty * self.width + tx;
                            let tile = self.tiles[idx];

                            let already_present = tile.kind == kind
                                || (tile.utility_flags & flag != 0)
                                || (is_power && tile.has_power_line)
                                || (!is_power && tile.has_water_pipe);
                            if already_present {
                                continue;
                            }

                            if matches!(
                                tile.kind,
                                TileKind::Road
                                    | TileKind::Avenue
                                    | TileKind::Highway
                                    | TileKind::Bridge
                                    | TileKind::PowerLine
                                    | TileKind::WaterPipe
                            ) {
                                new_shared_tiles.push(idx);
                                continue;
                            }

                            if tile.building_id.is_some() {
                                return Err(format!(
                                    "overlap with existing building at ({tx}, {ty})"
                                ));
                            }
                            if !is_power && tile.kind == TileKind::Water {
                                return Err(format!(
                                    "{kind:?} cannot be built on Water at ({tx}, {ty})"
                                ));
                            }
                            new_empty_tiles.push((tx, ty));
                        }
                    }

                    let new_count = new_shared_tiles.len() + new_empty_tiles.len();
                    if new_count == 0 {
                        return Ok(());
                    }

                    self.funds -= unit_cost(kind) * (new_count as i64);

                    for idx in new_shared_tiles {
                        self.tiles[idx].utility_flags |= flag;
                        if is_power {
                            self.tiles[idx].has_power_line = true;
                        } else {
                            self.tiles[idx].has_water_pipe = true;
                        }
                    }

                    // Group contiguous new_empty_tiles into linear Building segments
                    if !new_empty_tiles.is_empty() {
                        let horiz = w_usize >= h_usize;
                        let mut seg_start = 0usize;
                        while seg_start < new_empty_tiles.len() {
                            let mut seg_end = seg_start + 1;
                            while seg_end < new_empty_tiles.len() {
                                let (px, py) = new_empty_tiles[seg_end - 1];
                                let (cx, cy) = new_empty_tiles[seg_end];
                                let contiguous = if horiz {
                                    cy == py && cx == px + 1
                                } else {
                                    cx == px && cy == py + 1
                                };
                                if contiguous {
                                    seg_end += 1;
                                } else {
                                    break;
                                }
                            }
                            let (sx, sy) = new_empty_tiles[seg_start];
                            let len = (seg_end - seg_start) as u16;
                            let (sw, sh) = if horiz { (len, 1u16) } else { (1u16, len) };
                            let id = self.next_building_id;
                            self.next_building_id += 1;
                            self.buildings.push(Building {
                                id,
                                kind,
                                x: sx,
                                y: sy,
                                w: sw,
                                h: sh,
                                floors: 1,
                                powered: false,
                                watered: false,
                                power_ratio: 0,
                                water_ratio: 0,
                                water_storage: 0,
                                hydro_output: 0,
                                damage: 0,
                                health_coverage: 0,
                                employed: 0,
                                assigned_workers: 0,
                                jobs_available: 0,
                                covered_residents: 0,
                                patient_capacity: 0,
                                service_quality: 0,
                            });
                            for &(tx, ty) in &new_empty_tiles[seg_start..seg_end] {
                                let idx = ty * self.width + tx;
                                self.tiles[idx].kind = kind;
                                self.tiles[idx].building_id = Some(id);
                                self.tiles[idx].utility_flags |= flag;
                                if is_power {
                                    self.tiles[idx].has_power_line = true;
                                } else {
                                    self.tiles[idx].has_water_pipe = true;
                                }
                            }
                            seg_start = seg_end;
                        }
                    }

                    if is_power {
                        self.power_version = self.power_version.wrapping_add(1);
                    } else {
                        self.water_version = self.water_version.wrapping_add(1);
                    }
                    return Ok(());
                }

                // Check terrain and overlap across entire footprint
                let mut water_tiles = 0usize;
                let total_tiles = w_usize * h_usize;
                let mut min_elev = u8::MAX;
                let mut max_elev = 0u8;
                let mut sum_elev: u32 = 0;

                for dy in 0..h_usize {
                    for dx in 0..w_usize {
                        let tx = x + dx;
                        let ty = y + dy;
                        let tile = self.tiles[ty * self.width + tx];
                        if tile.building_id.is_some() {
                            return Err(format!("overlap with existing building at ({tx}, {ty})"));
                        }
                        match kind {
                            TileKind::Bridge => {
                                if tile.kind != TileKind::Water {
                                    return Err(format!(
                                        "{kind:?} can only be built on Water (found {:?} at ({tx}, {ty}))",
                                        tile.kind
                                    ));
                                }
                            }
                            TileKind::HydroDam => {
                                if tile.kind == TileKind::Water || tile.water_depth > 0 {
                                    water_tiles += 1;
                                }
                            }
                            TileKind::Water | TileKind::Empty => {}
                            _ => {
                                if tile.kind == TileKind::Water || tile.water_depth > 0 {
                                    return Err(format!(
                                        "{kind:?} cannot be built on Water at ({tx}, {ty})"
                                    ));
                                }
                            }
                        }
                        min_elev = min_elev.min(tile.elevation);
                        max_elev = max_elev.max(tile.elevation);
                        sum_elev += tile.elevation as u32;
                    }
                }

                if kind == TileKind::HydroDam && water_tiles * 100 < total_tiles * 35 {
                    return Err(format!(
                        "HydroDam requires at least 35% river water tiles (found {water_tiles}/{total_tiles})"
                    ));
                }

                let is_solid_building = matches!(
                    kind,
                    TileKind::ZoneR
                        | TileKind::ZoneC
                        | TileKind::ZoneI
                        | TileKind::Hospital
                        | TileKind::School
                        | TileKind::PowerPlant
                        | TileKind::WaterPump
                        | TileKind::WaterTower
                        | TileKind::Substation
                        | TileKind::FireStation
                        | TileKind::GarbageFacility
                        | TileKind::Park
                );

                let mut grading_cost: i64 = 0;
                let mut flatten_to: Option<u8> = None;
                if is_solid_building {
                    let diff = max_elev.saturating_sub(min_elev);
                    if diff > MAX_AUTO_FLATTEN_DIFF {
                        return Err(format!(
                            "Terrain too steep (elevation diff {diff} > {MAX_AUTO_FLATTEN_DIFF})"
                        ));
                    }
                    if diff > 0 {
                        let target_elev = (sum_elev / (total_tiles as u32)) as u8;
                        let mut total_delta: i64 = 0;
                        for dy in 0..h_usize {
                            for dx in 0..w_usize {
                                let e = self.tiles[(y + dy) * self.width + (x + dx)].elevation;
                                total_delta += e.abs_diff(target_elev) as i64;
                            }
                        }
                        grading_cost = total_delta * GRADING_COST_PER_UNIT;
                        flatten_to = Some(target_elev);
                    }
                }

                let cost = build_cost(kind, w, h, floors) + grading_cost;
                self.funds -= cost;

                if let Some(target_elev) = flatten_to {
                    for dy in 0..h_usize {
                        for dx in 0..w_usize {
                            self.tiles[(y + dy) * self.width + (x + dx)].elevation = target_elev;
                        }
                    }
                }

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
                    health_coverage: 0,
                    employed: 0,
                    assigned_workers: 0,
                    jobs_available: 0,
                    covered_residents: 0,
                    patient_capacity: 0,
                    service_quality: 0,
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
