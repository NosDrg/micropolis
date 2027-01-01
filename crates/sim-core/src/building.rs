use serde::{Deserialize, Serialize};

use crate::tile::TileKind;

fn default_ratio_100() -> u8 {
    100
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Building {
    pub id: u32,
    pub kind: TileKind,
    pub x: usize,
    pub y: usize,
    pub w: u16,
    pub h: u16,
    pub floors: u8,
    pub powered: bool,
    pub watered: bool,
    #[serde(default = "default_ratio_100")]
    pub power_ratio: u8,
    #[serde(default = "default_ratio_100")]
    pub water_ratio: u8,
    pub water_storage: u8,
    pub hydro_output: u32,
    #[serde(default)]
    pub damage: u8,
    #[serde(default)]
    pub health_coverage: u8,
    #[serde(default)]
    pub employed: u32,
    #[serde(default)]
    pub assigned_workers: u32,
    #[serde(default)]
    pub jobs_available: u32,
    #[serde(default)]
    pub covered_residents: u32,
    #[serde(default)]
    pub patient_capacity: u32,
    #[serde(default)]
    pub service_quality: u8,
}

impl Building {
    #[inline]
    pub fn area(&self) -> u32 {
        (self.w as u32) * (self.h as u32)
    }

    #[inline]
    pub fn min_water_pressure(&self) -> u8 {
        10u8.saturating_add(self.floors.saturating_mul(2))
    }

    #[inline]
    pub fn effective_ratio(&self) -> u32 {
        100u32.saturating_sub((self.damage as u32).min(100))
    }

    #[inline]
    pub fn scale_by_health(&self, value: u32) -> u32 {
        (value.saturating_mul(self.effective_ratio())) / 100
    }

    #[inline]
    pub fn effective_efficiency(&self) -> u32 {
        ((self.power_ratio.min(self.water_ratio) as u32) * self.effective_ratio()) / 100
    }

    #[inline]
    pub fn scale_by_efficiency(&self, value: u32) -> u32 {
        let eff = self.effective_efficiency();
        if eff < 20 {
            0
        } else {
            (value.saturating_mul(eff)) / 100
        }
    }
}

pub fn max_floors(kind: TileKind) -> u8 {
    match kind {
        TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI => 30,
        TileKind::School | TileKind::FireStation | TileKind::Hospital => 4,
        _ => 1,
    }
}

pub fn unit_cost(kind: TileKind) -> i64 {
    match kind {
        TileKind::Empty | TileKind::Water => 0,
        TileKind::PowerLine | TileKind::WaterPipe => 1,
        TileKind::Road | TileKind::Park => 2,
        TileKind::Avenue => 4,
        TileKind::WaterTower | TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI => 5,
        TileKind::Highway | TileKind::Substation => 6,
        TileKind::GarbageFacility => 7,
        TileKind::WaterPump | TileKind::School | TileKind::FireStation => 8,
        TileKind::Bridge | TileKind::PowerPlant | TileKind::Hospital => 10,
        TileKind::HydroDam => 12,
        TileKind::FireHydrant => 15,
    }
}

pub fn repair_cost(b: &Building) -> i64 {
    let base = build_cost(b.kind, b.w, b.h, b.floors);
    ((base * (b.damage as i64)) / 100).max(10)
}

pub fn high_rise_surcharge(w: u16, h: u16, floors: u8) -> i64 {
    if floors > 5 {
        let area = (w as i64) * (h as i64);
        ((floors - 5) as i64) * area * 2
    } else {
        0
    }
}

pub fn build_cost(kind: TileKind, w: u16, h: u16, floors: u8) -> i64 {
    let area = (w as i64) * (h as i64);
    unit_cost(kind) * area * (floors as i64) + high_rise_surcharge(w, h, floors)
}

pub fn upgrade_floors_cost(
    kind: TileKind,
    w: u16,
    h: u16,
    current_floors: u8,
    target_floors: u8,
) -> i64 {
    let area = (w as i64) * (h as i64);
    let mobilization_fee = 50 + area * 2;
    let delta_base = unit_cost(kind) * area * ((target_floors - current_floors) as i64);
    let surcharge_delta =
        high_rise_surcharge(w, h, target_floors) - high_rise_surcharge(w, h, current_floors);
    mobilization_fee + (delta_base * 135) / 100 + surcharge_delta
}

pub fn validate_footprint(kind: TileKind, w: u16, h: u16, floors: u8) -> Result<(), String> {
    if w == 0 || h == 0 {
        return Err(format!("footprint dimensions must be >= 1, got {w}x{h}"));
    }
    if floors == 0 {
        return Err("floors must be >= 1".to_string());
    }
    let min_dim = w.min(h);
    let max_dim = w.max(h);

    match kind {
        // Fixed footprints
        TileKind::FireHydrant => {
            if w != 1 || h != 1 || floors != 1 {
                return Err(format!("FireHydrant must be 1x1 with 1 floor, got {w}x{h} f={floors}"));
            }
        }
        TileKind::WaterTower => {
            if w != 4 || h != 4 || floors != 1 {
                return Err(format!("WaterTower must be 4x4 with 1 floor, got {w}x{h} f={floors}"));
            }
        }
        TileKind::WaterPump => {
            if w != 6 || h != 6 || floors != 1 {
                return Err(format!("WaterPump must be 6x6 with 1 floor, got {w}x{h} f={floors}"));
            }
        }
        TileKind::PowerPlant => {
            if w != 12 || h != 12 || floors != 1 {
                return Err(format!("PowerPlant must be 12x12 with 1 floor, got {w}x{h} f={floors}"));
            }
        }
        // Roads: fixed width, flexible length >= 1
        TileKind::Road => {
            if min_dim != 4 || floors != 1 {
                return Err(format!("Road must have min dim 4 and 1 floor, got {w}x{h} f={floors}"));
            }
        }
        TileKind::Avenue => {
            if min_dim != 8 || floors != 1 {
                return Err(format!("Avenue must have min dim 8 and 1 floor, got {w}x{h} f={floors}"));
            }
        }
        TileKind::Highway => {
            if min_dim != 12 || floors != 1 {
                return Err(format!("Highway must have min dim 12 and 1 floor, got {w}x{h} f={floors}"));
            }
        }
        TileKind::Bridge => {
            if !matches!(min_dim, 4 | 8 | 12) || max_dim > 96 || floors != 1 {
                return Err(format!(
                    "Bridge must have min dim in {{4,8,12}}, max dim <= 96, 1 floor; got {w}x{h} f={floors}"
                ));
            }
        }
        // Min-Max footprints
        TileKind::ZoneR | TileKind::ZoneC | TileKind::ZoneI => {
            if !(6..=24).contains(&w) || !(6..=24).contains(&h) || !(1..=30).contains(&floors) {
                return Err(format!(
                    "{kind:?} must be 6..=24 x 6..=24 with 1..=30 floors, got {w}x{h} f={floors}"
                ));
            }
        }
        TileKind::Park => {
            if !(4..=48).contains(&w) || !(4..=48).contains(&h) || floors != 1 {
                return Err(format!(
                    "Park must be 4..=48 x 4..=48 with 1 floor, got {w}x{h} f={floors}"
                ));
            }
        }
        TileKind::School | TileKind::FireStation | TileKind::Hospital => {
            if !(8..=20).contains(&w) || !(8..=20).contains(&h) || !(1..=4).contains(&floors) {
                return Err(format!(
                    "{kind:?} must be 8..=20 x 8..=20 with 1..=4 floors, got {w}x{h} f={floors}"
                ));
            }
        }
        TileKind::GarbageFacility => {
            if !(6..=16).contains(&w) || !(6..=16).contains(&h) || floors != 1 {
                return Err(format!(
                    "GarbageFacility must be 6..=16 x 6..=16 with 1 floor, got {w}x{h} f={floors}"
                ));
            }
        }
        TileKind::Substation => {
            if !(4..=8).contains(&w) || !(4..=8).contains(&h) || floors != 1 {
                return Err(format!(
                    "Substation must be 4..=8 x 4..=8 with 1 floor, got {w}x{h} f={floors}"
                ));
            }
        }
        TileKind::PowerLine | TileKind::WaterPipe => {
            if min_dim != 1 || floors != 1 {
                return Err(format!(
                    "{kind:?} must be 1xN or Nx1 with 1 floor, got {w}x{h} f={floors}"
                ));
            }
        }
        TileKind::HydroDam => {
            if !(4..=8).contains(&min_dim) || !(8..=48).contains(&max_dim) || floors != 1 {
                return Err(format!(
                    "HydroDam must have min dim 4..=8, max dim 8..=48, 1 floor; got {w}x{h} f={floors}"
                ));
            }
        }
        // Utility / terrain
        TileKind::Water | TileKind::Empty => {
            if floors != 1 {
                return Err(format!("{kind:?} must have 1 floor, got {floors}"));
            }
        }
    }
    Ok(())
}
