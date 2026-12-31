use serde::{Deserialize, Serialize};

use crate::tile::{Tile, TileKind};
use crate::world::{World, MAX_DEBT};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Command {
    Build { x: usize, y: usize, kind: TileKind },
    Bulldoze { x: usize, y: usize },
    Step { ticks: u32 },
    SetTaxRate { rate: u8 },
    IssueBond { amount: i64 },
    RepayBond { amount: i64 },
}

impl World {
    pub fn apply_command(&mut self, cmd: Command) -> Result<(), String> {
        match cmd {
            Command::Build { x, y, kind } => {
                let mut tile = *self
                    .get_tile(x, y)
                    .ok_or_else(|| format!("out of bounds: ({x}, {y})"))?;
                if kind == TileKind::HydroDam {
                    if tile.kind != TileKind::Water {
                        return Err("HydroDam can only be built on Water".to_string());
                    }
                    self.funds -= 250;
                } else if kind == TileKind::Bridge {
                    if tile.kind != TileKind::Water {
                        return Err("Bridge can only be built on Water".to_string());
                    }
                    self.funds -= 40;
                }
                tile.kind = kind;
                self.set_tile(x, y, tile)
            }
            Command::Bulldoze { x, y } => {
                let mut tile = *self
                    .get_tile(x, y)
                    .ok_or_else(|| format!("out of bounds: ({x}, {y})"))?;
                tile = if tile.kind == TileKind::Bridge {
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
                self.set_tile(x, y, tile)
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
