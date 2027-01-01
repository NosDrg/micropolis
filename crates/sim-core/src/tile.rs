use serde::{Deserialize, Serialize};

pub const FLAG_POWER_LINE: u8 = 1 << 0;
pub const FLAG_WATER_PIPE: u8 = 1 << 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TileKind {
    #[default]
    Empty,
    Water,
    Road,
    Avenue,
    Highway,
    Bridge,
    PowerLine,
    Substation,
    PowerPlant,
    HydroDam,
    WaterPump,
    WaterTower,
    WaterPipe,
    FireHydrant,
    ZoneR,
    ZoneC,
    ZoneI,
    Park,
    FireStation,
    School,
    Hospital,
    GarbageFacility,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Tile {
    pub kind: TileKind,
    pub elevation: u8,
    pub building_id: Option<u32>,
    pub powered: bool,
    pub watered: bool,
    pub traffic: u8,
    pub water_depth: u16,
    pub voltage: u8,
    pub water_pressure: u8,
    pub fire_intensity: u8,
    pub soil_moisture: u8,
    pub congestion: u8,
    #[serde(default)]
    pub has_power_line: bool,
    #[serde(default)]
    pub has_water_pipe: bool,
    #[serde(default)]
    pub utility_flags: u8,
}

pub fn is_service_active(tile: &Tile) -> bool {
    tile.powered && tile.watered && tile.water_depth < 15 && tile.fire_intensity < 50
}
