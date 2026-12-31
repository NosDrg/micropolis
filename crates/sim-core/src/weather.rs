use rand::Rng;
use serde::{Deserialize, Serialize};

use crate::world::World;

pub const TICKS_PER_SEASON: u64 = 100;
pub const WEATHER_SHIFT_INTERVAL: u64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Season {
    #[default]
    Spring,
    Summer,
    Autumn,
    Winter,
}

pub fn update_weather(world: &mut World) {
    if !world.dynamic_weather {
        return;
    }

    world.season = match (world.tick / TICKS_PER_SEASON) % 4 {
        0 => Season::Spring,
        1 => Season::Summer,
        2 => Season::Autumn,
        _ => Season::Winter,
    };

    if world.tick % WEATHER_SHIFT_INTERVAL != 0 {
        return;
    }

    match world.season {
        Season::Spring => {
            world.temperature = world.rng.gen_range(16..=24);
            world.rain_intensity = if world.rng.gen_range(0..100) < 45 {
                world.rng.gen_range(1..=2)
            } else {
                0
            };
            world.wind = (world.rng.gen_range(-1..=1), world.rng.gen_range(-1..=1));
        }
        Season::Summer => {
            world.temperature = world.rng.gen_range(28..=40);
            world.rain_intensity = if world.rng.gen_range(0..100) < 15 {
                1
            } else {
                0
            };
            world.wind = (world.rng.gen_range(-1..=1), world.rng.gen_range(-1..=1));
        }
        Season::Autumn => {
            world.temperature = world.rng.gen_range(14..=22);
            world.rain_intensity = if world.rng.gen_range(0..100) < 60 {
                world.rng.gen_range(1..=4)
            } else {
                0
            };
            let dirs = [
                (-1, 0),
                (1, 0),
                (0, -1),
                (0, 1),
                (-1, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
            ];
            world.wind = dirs[world.rng.gen_range(0..dirs.len())];
        }
        Season::Winter => {
            world.temperature = world.rng.gen_range(-6..=8);
            world.rain_intensity = if world.rng.gen_range(0..100) < 40 {
                world.rng.gen_range(1..=2)
            } else {
                0
            };
            world.wind = (world.rng.gen_range(-1..=1), world.rng.gen_range(-1..=1));
        }
    }
}
