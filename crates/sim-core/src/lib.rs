pub mod command;
pub mod fire;
pub mod hydrology;
pub mod systems;
pub mod terrain;
pub mod tile;
pub mod traffic;
pub mod weather;
pub mod world;

pub use command::Command;
pub use tile::{Tile, TileKind};
pub use traffic::Commuter;
pub use weather::Season;
pub use world::{SaveFile, World, SAVE_VERSION};

#[cfg(test)]
mod tests {
    use rand::Rng;

    use super::*;

    #[test]
    fn map_bounds() {
        let mut w = World::new(4, 3, 1);
        assert!(w.get_tile(0, 0).is_some());
        assert!(w.get_tile(3, 2).is_some());
        assert!(w.get_tile(4, 0).is_none());
        assert!(w.get_tile(0, 3).is_none());
        assert!(w.set_tile(4, 0, Tile::default()).is_err());
        assert!(w.set_tile(0, 3, Tile::default()).is_err());
    }

    #[test]
    fn deterministic_rng_same_seed() {
        let mut a = World::new(2, 2, 42);
        let mut b = World::new(2, 2, 42);
        a.step(10);
        b.step(10);
        assert_eq!(a.tick, b.tick);
        assert_eq!(a.rng.gen::<u64>(), b.rng.gen::<u64>());
    }

    #[test]
    fn build_and_bulldoze_commands() {
        let mut w = World::new(4, 4, 7);
        w.apply_command(Command::Build {
            x: 1,
            y: 2,
            kind: TileKind::Road,
        })
        .unwrap();
        assert_eq!(w.get_tile(1, 2).unwrap().kind, TileKind::Road);

        w.apply_command(Command::Bulldoze { x: 1, y: 2 }).unwrap();
        assert_eq!(w.get_tile(1, 2).unwrap().kind, TileKind::Empty);

        assert!(w
            .apply_command(Command::Build {
                x: 4,
                y: 0,
                kind: TileKind::ZoneR,
            })
            .is_err());
        assert!(w.apply_command(Command::Bulldoze { x: 0, y: 4 }).is_err());
    }

    #[test]
    fn power_voltage_drop_cutoff() {
        let max_hops = ((100 - systems::MIN_VOLTAGE) / systems::DROP_LINE) as usize;
        let len = max_hops + 4;
        let mut w = World::new(len, 1, 1);
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        for x in 1..len {
            w.apply_command(Command::Build {
                x,
                y: 0,
                kind: TileKind::PowerLine,
            })
            .unwrap();
        }
        w.step(1);

        assert_eq!(w.get_tile(0, 0).unwrap().voltage, 100);
        assert!(w.get_tile(max_hops, 0).unwrap().powered);
        assert_eq!(w.get_tile(max_hops, 0).unwrap().voltage, systems::MIN_VOLTAGE);
        assert!(!w.get_tile(max_hops + 1, 0).unwrap().powered);
        assert_eq!(w.get_tile(max_hops + 1, 0).unwrap().voltage, 0);
    }

    #[test]
    fn cascading_overload_blackout() {
        let mut w = World::new(11, 6, 24);
        // Two plants on one connected grid: plant A at (0,0), plant B at (10,0)
        // 25 Tier-1 WaterPump tiles at x=1..=5, y=1..=5 are all closer to plant A (load > 125),
        // tripping plant A first, which shifts all load to plant B (load > 125) -> full blackout.
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 10, y: 0, kind: TileKind::PowerPlant }).unwrap();
        for x in 1..10 {
            w.apply_command(Command::Build { x, y: 0, kind: TileKind::PowerLine }).unwrap();
        }
        for y in 1..=5 {
            for x in 1..=5 {
                w.apply_command(Command::Build { x, y, kind: TileKind::WaterPump }).unwrap();
            }
        }
        systems::update_power(&mut w);
        assert!(w.tiles.iter().all(|t| !t.powered && t.voltage == 0));
    }

    #[test]
    fn single_power_plant_trips_on_overload() {
        let mut w = World::new(6, 6, 25);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        for x in 1..6 {
            w.apply_command(Command::Build { x, y: 0, kind: TileKind::PowerLine }).unwrap();
        }
        // 25 Tier-1 WaterPumps (demand 5 each => >125 effective load > PLANT_CAPACITY 100)
        for y in 1..=5 {
            for x in 1..=5 {
                w.apply_command(Command::Build { x, y, kind: TileKind::WaterPump }).unwrap();
            }
        }
        systems::update_power(&mut w);
        assert!(w.tiles.iter().all(|t| !t.powered && t.voltage == 0));
    }

    #[test]
    fn flooding_one_plant_causes_cascading_blackout() {
        let mut w = World::new(11, 4, 26);
        // Two plants at (0,0) and (10,0) sharing 24 Tier-1 WaterPumps at x=1..=8, y=1..=3.
        // Split ~12 pumps each (~65 load per plant <= 100): both stay online.
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 10, y: 0, kind: TileKind::PowerPlant }).unwrap();
        for x in 1..10 {
            w.apply_command(Command::Build { x, y: 0, kind: TileKind::PowerLine }).unwrap();
        }
        for y in 1..=3 {
            for x in 1..=8 {
                w.apply_command(Command::Build { x, y, kind: TileKind::WaterPump }).unwrap();
            }
        }
        systems::update_power(&mut w);
        assert!(w.get_tile(0, 0).unwrap().powered);
        assert!(w.get_tile(10, 0).unwrap().powered);
        assert!(w.get_tile(5, 1).unwrap().powered);

        // Flooding plant at (0,0) shifts all 24 Tier-1 pumps to plant at (10,0) -> overload & full blackout
        w.tiles[0].water_depth = hydrology::POWER_FLOOD_THRESHOLD;
        systems::update_power(&mut w);
        assert!(w.tiles.iter().all(|t| !t.powered && t.voltage == 0));
    }

    #[test]
    fn water_pump_requires_power_and_adjacent_water() {
        let mut w = World::new(4, 2, 2);
        // Pump with power but no adjacent water
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 1,
            y: 0,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 2,
            y: 0,
            kind: TileKind::Road,
        })
        .unwrap();
        w.step(1);
        assert!(w.get_tile(1, 0).unwrap().powered);
        assert!(!w.get_tile(1, 0).unwrap().watered);
        assert!(!w.get_tile(2, 0).unwrap().watered);

        // Add adjacent water, cut power -> still not watered
        w.apply_command(Command::Build {
            x: 1,
            y: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Bulldoze { x: 0, y: 0 }).unwrap();
        w.step(1);
        assert!(!w.get_tile(1, 0).unwrap().powered);
        assert!(!w.get_tile(1, 0).unwrap().watered);

        // Restore power -> pump and connected road are watered
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.step(1);
        assert!(w.get_tile(1, 0).unwrap().watered);
        assert!(w.get_tile(2, 0).unwrap().watered);
    }

    #[test]
    fn zone_i_pollution_lowers_nearby_land_value() {
        let mut w = World::new(8, 1, 3);
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        w.step(1);

        let near = w.get_tile(1, 0).unwrap();
        let far = w.get_tile(7, 0).unwrap();
        assert!(near.pollution > 0);
        assert_eq!(far.pollution, 0);
        assert!(near.land_value < far.land_value);
        assert_eq!(far.land_value, systems::BASE_LAND_VALUE);
    }

    #[test]
    fn zone_grows_with_utilities_and_decays_without_power() {
        let mut w = World::new(4, 2, 99);
        // Layout:
        // (0,0) PowerPlant, (1,0) WaterPump, (2,0) ZoneR, (3,0) Road
        // (1,1) Water
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 1,
            y: 0,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 1,
            y: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 2,
            y: 0,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 3,
            y: 0,
            kind: TileKind::Road,
        })
        .unwrap();

        w.step(25);
        let grown = w.get_tile(2, 0).unwrap().density;
        assert!(grown > 0, "expected zone density to grow");

        // Cut power and step until it decays
        w.apply_command(Command::Bulldoze { x: 0, y: 0 }).unwrap();
        w.step(5);
        assert_eq!(w.get_tile(2, 0).unwrap().density, grown - 1);
    }

    #[test]
    fn astar_finds_shortest_road_and_none_when_broken() {
        let mut w = World::new(6, 3, 10);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::ZoneR }).unwrap();
        w.apply_command(Command::Build { x: 5, y: 0, kind: TileKind::ZoneI }).unwrap();
        for x in 0..6 {
            w.apply_command(Command::Build { x, y: 1, kind: TileKind::Road }).unwrap();
        }
        let path = traffic::find_road_path(&w, (0, 0), (5, 0)).unwrap();
        assert_eq!(path.len(), 6);
        assert_eq!(path[0], (0, 1));
        assert_eq!(path[5], (5, 1));

        w.apply_command(Command::Bulldoze { x: 3, y: 1 }).unwrap();
        assert!(traffic::find_road_path(&w, (0, 0), (5, 0)).is_none());
    }

    #[test]
    fn bottleneck_road_triggers_traffic_and_delay() {
        let mut w = World::new(6, 3, 11);
        for x in 0..6 {
            w.apply_command(Command::Build { x, y: 1, kind: TileKind::Road }).unwrap();
        }
        // 3 residential tiles with density 5 each => 15 commuters sharing the bottleneck road
        for x in 0..3 {
            w.set_tile(
                x,
                0,
                Tile {
                    kind: TileKind::ZoneR,
                    density: 5,
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        w.apply_command(Command::Build { x: 5, y: 0, kind: TileKind::ZoneI }).unwrap();
        w.tick = 5;
        traffic::update_traffic(&mut w);

        assert_eq!(w.commuters.len(), 15);
        assert!(w.get_tile(3, 1).unwrap().traffic >= 15);
        assert!(w.commuters.iter().all(|c| c.delay > 0));
    }

    #[test]
    fn water_flows_downhill_and_drains_into_water_tile() {
        let mut w = World::new(3, 1, 20);
        // High road (impervious) -> lower road -> water sink
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::Road }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Road }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::Water }).unwrap();
        w.set_elevation(0, 0, 5).unwrap();
        w.set_elevation(1, 0, 2).unwrap();
        w.set_elevation(2, 0, 0).unwrap();
        w.tiles[0].water_depth = 20;

        hydrology::update_hydrology(&mut w);
        assert!(w.get_tile(0, 0).unwrap().water_depth < 20);
        assert!(w.get_tile(1, 0).unwrap().water_depth > 0);
        assert_eq!(w.get_tile(2, 0).unwrap().water_depth, 0);

        let before_drain = w.get_tile(0, 0).unwrap().water_depth + w.get_tile(1, 0).unwrap().water_depth;
        hydrology::update_hydrology(&mut w);
        let after_drain = w.get_tile(0, 0).unwrap().water_depth + w.get_tile(1, 0).unwrap().water_depth;
        assert!(after_drain < before_drain, "water should drain into Water sink");
        assert_eq!(w.get_tile(2, 0).unwrap().water_depth, 0);
    }

    #[test]
    fn impervious_road_retains_more_water_than_empty_land() {
        let mut w_road = World::new(1, 1, 21);
        let mut w_empty = World::new(1, 1, 21);
        w_road.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::Road }).unwrap();
        w_road.rain_intensity = 5;
        w_empty.rain_intensity = 5;

        w_road.step(3);
        w_empty.step(3);
        assert!(w_road.get_tile(0, 0).unwrap().water_depth > w_empty.get_tile(0, 0).unwrap().water_depth);
    }

    #[test]
    fn flooded_power_plant_cuts_power() {
        let mut w = World::new(2, 1, 22);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::ZoneR }).unwrap();
        w.step(1);
        assert!(w.get_tile(1, 0).unwrap().powered);

        w.tiles[0].water_depth = hydrology::POWER_FLOOD_THRESHOLD;
        systems::update_power(&mut w);
        assert!(!w.get_tile(0, 0).unwrap().powered);
        assert!(!w.get_tile(1, 0).unwrap().powered);
    }

    #[test]
    fn heavily_flooded_road_blocks_astar() {
        let mut w = World::new(4, 2, 23);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::ZoneR }).unwrap();
        w.apply_command(Command::Build { x: 3, y: 0, kind: TileKind::ZoneI }).unwrap();
        for x in 0..4 {
            w.apply_command(Command::Build { x, y: 1, kind: TileKind::Road }).unwrap();
        }
        assert!(traffic::find_road_path(&w, (0, 0), (3, 0)).is_some());

        let idx = w.index(2, 1).unwrap();
        w.tiles[idx].water_depth = hydrology::ROAD_IMPASSABLE_THRESHOLD;
        assert!(traffic::find_road_path(&w, (0, 0), (3, 0)).is_none());
    }

    #[test]
    fn water_pressure_uphill_cutoff_and_downhill_advantage() {
        let mut w = World::new(5, 3, 25);
        // Pump at (2, 1) powered by plant at (2, 0), water at (2, 2)
        // Left branch (1, 1) -> (0, 1): steep uphill (elev 0 -> 6), pressure drops below MIN_PRESSURE
        // Right branch (3, 1) -> (4, 1): flat (elev 0 -> 0), stays watered
        w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 1, kind: TileKind::WaterPump }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 2, kind: TileKind::Water }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::ZoneR }).unwrap();
        w.apply_command(Command::Build { x: 3, y: 1, kind: TileKind::ZoneR }).unwrap();
        w.set_elevation(1, 1, 6).unwrap();

        w.step(1);
        assert!(!w.get_tile(1, 1).unwrap().watered);
        assert_eq!(w.get_tile(1, 1).unwrap().water_pressure, 0);
        assert!(w.get_tile(3, 1).unwrap().watered);
        assert_eq!(w.get_tile(3, 1).unwrap().water_pressure, systems::PUMP_PRESSURE - systems::FRICTION_FLAT);

        // Downhill advantage: pump at elev 2, left goes downhill to elev 0, right stays flat at elev 2
        w.set_elevation(2, 1, 2).unwrap();
        w.set_elevation(1, 1, 0).unwrap();
        w.set_elevation(3, 1, 2).unwrap();
        w.step(1);
        let p_down = w.get_tile(1, 1).unwrap().water_pressure;
        let p_flat = w.get_tile(3, 1).unwrap().water_pressure;
        assert!(p_down > p_flat, "downhill pressure ({p_down}) should exceed flat ({p_flat})");
    }

    #[test]
    fn fire_spreads_faster_downwind_than_upwind() {
        let mut w = World::new(3, 1, 30);
        for x in 0..3 {
            w.set_tile(
                x,
                0,
                Tile {
                    kind: TileKind::ZoneR,
                    density: 2,
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        w.set_wind(1, 0);
        w.ignite(1, 0, 50).unwrap();
        fire::update_fire(&mut w);

        let upwind = w.get_tile(0, 0).unwrap().fire_intensity;
        let downwind = w.get_tile(2, 0).unwrap().fire_intensity;
        assert!(downwind > upwind, "downwind ({downwind}) should exceed upwind ({upwind})");
    }

    #[test]
    fn firebreak_blocks_fire_spread() {
        let mut w = World::new(3, 1, 31);
        w.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Road }).unwrap();
        w.set_tile(2, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w.set_wind(1, 0);
        w.ignite(0, 0, 80).unwrap();

        for _ in 0..5 {
            fire::update_fire(&mut w);
        }
        assert_eq!(w.get_tile(1, 0).unwrap().fire_intensity, 0);
        assert_eq!(w.get_tile(2, 0).unwrap().fire_intensity, 0);
    }

    #[test]
    fn water_suppression_and_flood_extinguish_fire() {
        let mut w_dry = World::new(1, 1, 32);
        let mut w_wet = World::new(1, 1, 32);
        let mut w_flood = World::new(1, 1, 32);
        w_dry.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w_wet.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 2, watered: true, ..Tile::default() }).unwrap();
        w_flood.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 2, water_depth: 5, ..Tile::default() }).unwrap();

        w_dry.ignite(0, 0, 50).unwrap();
        w_wet.ignite(0, 0, 50).unwrap();
        w_flood.ignite(0, 0, 50).unwrap();

        fire::update_fire(&mut w_dry);
        fire::update_fire(&mut w_wet);
        fire::update_fire(&mut w_flood);

        assert!(w_wet.get_tile(0, 0).unwrap().fire_intensity < w_dry.get_tile(0, 0).unwrap().fire_intensity);
        assert!(w_flood.get_tile(0, 0).unwrap().fire_intensity < w_wet.get_tile(0, 0).unwrap().fire_intensity);
        assert_eq!(w_flood.get_tile(0, 0).unwrap().fire_intensity, 25);
    }

    #[test]
    fn sustained_fire_reduces_zone_density() {
        let mut w = World::new(1, 1, 33);
        w.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 3, ..Tile::default() }).unwrap();
        w.ignite(0, 0, 70).unwrap();
        w.tick = 5;
        fire::update_fire(&mut w);
        assert_eq!(w.get_tile(0, 0).unwrap().density, 2);
    }

    #[test]
    fn pollution_diffusion_calm_symmetric_and_wind_skewed() {
        let mut w = World::new(9, 1, 34);
        w.apply_command(Command::Build { x: 4, y: 0, kind: TileKind::ZoneI }).unwrap();
        systems::update_environment(&mut w);

        let left_calm = w.get_tile(2, 0).unwrap().pollution;
        let right_calm = w.get_tile(6, 0).unwrap().pollution;
        assert!(left_calm > 0);
        assert_eq!(left_calm, right_calm);

        w.set_wind(1, 0);
        systems::update_environment(&mut w);
        let upwind = w.get_tile(2, 0).unwrap();
        let downwind = w.get_tile(6, 0).unwrap();
        assert!(downwind.pollution > upwind.pollution);
        assert!(downwind.land_value < upwind.land_value);
    }

    #[test]
    fn park_drains_faster_than_empty_and_road() {
        let mut w_park = World::new(1, 1, 40);
        let mut w_empty = World::new(1, 1, 40);
        let mut w_road = World::new(1, 1, 40);
        w_park.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::Park }).unwrap();
        w_road.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::Road }).unwrap();
        w_park.rain_intensity = 6;
        w_empty.rain_intensity = 6;
        w_road.rain_intensity = 6;

        w_park.step(3);
        w_empty.step(3);
        w_road.step(3);

        let d_park = w_park.get_tile(0, 0).unwrap().water_depth;
        let d_empty = w_empty.get_tile(0, 0).unwrap().water_depth;
        let d_road = w_road.get_tile(0, 0).unwrap().water_depth;
        assert!(d_park < d_empty && d_empty < d_road);
    }

    #[test]
    fn park_blocks_fire_spread() {
        let mut w = World::new(3, 1, 41);
        w.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Park }).unwrap();
        w.set_tile(2, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w.set_wind(1, 0);
        w.ignite(0, 0, 80).unwrap();

        for _ in 0..5 {
            fire::update_fire(&mut w);
        }
        assert_eq!(w.get_tile(1, 0).unwrap().fire_intensity, 0);
        assert_eq!(w.get_tile(2, 0).unwrap().fire_intensity, 0);
    }

    #[test]
    fn park_reduces_pollution_and_boosts_land_value() {
        let mut w = World::new(4, 1, 42);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::ZoneI }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::ZoneR }).unwrap();
        systems::update_environment(&mut w);
        let poll_before = w.get_tile(2, 0).unwrap().pollution;
        let lv_before = w.get_tile(2, 0).unwrap().land_value;

        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Park }).unwrap();
        systems::update_environment(&mut w);
        let poll_after = w.get_tile(2, 0).unwrap().pollution;
        let lv_after = w.get_tile(2, 0).unwrap().land_value;

        assert!(poll_after < poll_before);
        assert!(lv_after > lv_before);
    }

    #[test]
    fn seasonal_cycle_visits_all_seasons_deterministically() {
        let mut a = World::new(2, 2, 50);
        let mut b = World::new(2, 2, 50);
        a.set_dynamic_weather(true);
        b.set_dynamic_weather(true);

        let mut seen = Vec::new();
        for _ in 0..400 {
            a.step(1);
            b.step(1);
            assert_eq!(a.season, b.season);
            assert_eq!(a.temperature, b.temperature);
            assert_eq!(a.rain_intensity, b.rain_intensity);
            assert_eq!(a.wind, b.wind);
            if !seen.contains(&a.season) {
                seen.push(a.season);
            }
        }
        assert_eq!(seen.len(), 4);
    }

    #[test]
    fn hvac_peak_load_trips_power_plant() {
        let mut w = World::new(6, 3, 51);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        for x in 1..6 {
            w.apply_command(Command::Build { x, y: 0, kind: TileKind::PowerLine }).unwrap();
        }
        // 9 ZoneR tiles with density 4 (base demand 9 => ~88 load <= 100 at 22C; +2 HVAC => >105 > 100 at 36C)
        for x in 1..=5 {
            w.set_tile(x, 1, Tile { kind: TileKind::ZoneR, density: 4, ..Tile::default() }).unwrap();
        }
        for x in 1..=4 {
            w.set_tile(x, 2, Tile { kind: TileKind::ZoneR, density: 4, ..Tile::default() }).unwrap();
        }
        w.set_temperature(22);
        systems::update_power(&mut w);
        assert!(w.get_tile(0, 0).unwrap().powered);

        w.set_temperature(36);
        systems::update_power(&mut w);
        assert!(!w.get_tile(1, 1).unwrap().powered);
    }

    #[test]
    fn temperature_affects_evaporation_and_frozen_absorption() {
        let mut w_norm = World::new(1, 1, 52);
        let mut w_hot = World::new(1, 1, 52);
        let mut w_cold = World::new(1, 1, 52);
        w_norm.tiles[0].water_depth = 10;
        w_hot.tiles[0].water_depth = 10;
        w_cold.tiles[0].water_depth = 10;

        w_norm.set_temperature(22);
        w_hot.set_temperature(35);
        w_cold.set_temperature(-2);

        hydrology::update_hydrology(&mut w_norm);
        hydrology::update_hydrology(&mut w_hot);
        hydrology::update_hydrology(&mut w_cold);

        let d_hot = w_hot.get_tile(0, 0).unwrap().water_depth;
        let d_norm = w_norm.get_tile(0, 0).unwrap().water_depth;
        let d_cold = w_cold.get_tile(0, 0).unwrap().water_depth;
        assert!(d_hot < d_norm && d_norm < d_cold);
    }

    #[test]
    fn heatwave_accelerates_dry_fire_spread() {
        let mut w_norm = World::new(2, 1, 53);
        let mut w_hot = World::new(2, 1, 53);
        for x in 0..2 {
            w_norm.set_tile(x, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
            w_hot.set_tile(x, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        }
        w_norm.set_temperature(22);
        w_hot.set_temperature(36);
        w_norm.ignite(0, 0, 50).unwrap();
        w_hot.ignite(0, 0, 50).unwrap();

        fire::update_fire(&mut w_norm);
        fire::update_fire(&mut w_hot);
        assert!(w_hot.get_tile(1, 0).unwrap().fire_intensity > w_norm.get_tile(1, 0).unwrap().fire_intensity);
    }

    #[test]
    fn tax_rate_affects_revenue_happiness_and_growth() {
        let mut w_low = World::new(4, 2, 60);
        let mut w_high = World::new(4, 2, 60);
        for w in [&mut w_low, &mut w_high] {
            w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
            w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::WaterPump }).unwrap();
            w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Water }).unwrap();
            w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::ZoneR }).unwrap();
            w.apply_command(Command::Build { x: 3, y: 0, kind: TileKind::Road }).unwrap();
        }
        w_low.apply_command(Command::SetTaxRate { rate: 7 }).unwrap();
        w_high.apply_command(Command::SetTaxRate { rate: 20 }).unwrap();
        assert!(w_high.apply_command(Command::SetTaxRate { rate: 21 }).is_err());

        w_low.step(10);
        w_high.step(10);
        assert!(w_high.funds > w_low.funds);
        assert!(w_high.happiness < w_low.happiness);
        assert!(w_high.happiness < 35);

        let d_before = w_high.get_tile(2, 0).unwrap().density;
        w_high.step(20);
        assert!(w_high.get_tile(2, 0).unwrap().density <= d_before);
    }

    #[test]
    fn bonds_issue_interest_cap_and_repay() {
        let mut w = World::new(2, 2, 61);
        w.apply_command(Command::IssueBond { amount: 1_000 }).unwrap();
        assert_eq!(w.funds, 1_000);
        assert_eq!(w.debt, 1_000);
        assert!(w.apply_command(Command::IssueBond { amount: 10_000 }).is_err());

        w.step(10);
        assert_eq!(w.funds, 990); // 1% interest = 10

        w.funds = 2_000;
        w.apply_command(Command::RepayBond { amount: 1_000 }).unwrap();
        assert_eq!(w.debt, 0);
        assert_eq!(w.funds, 1_000);

        w.step(10);
        assert_eq!(w.funds, 1_000); // no more interest
    }

    #[test]
    fn cutting_utilities_lowers_happiness() {
        let mut w = World::new(4, 2, 62);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::WaterPump }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Water }).unwrap();
        w.set_tile(2, 0, Tile { kind: TileKind::ZoneR, density: 3, ..Tile::default() }).unwrap();
        w.set_tile(3, 0, Tile { kind: TileKind::ZoneR, density: 3, ..Tile::default() }).unwrap();

        w.step(10);
        let h_serviced = w.happiness;

        w.apply_command(Command::Bulldoze { x: 0, y: 0 }).unwrap();
        w.step(10);
        assert!(w.happiness < h_serviced);
    }

    #[test]
    fn world_json_roundtrip_preserves_determinism() {
        let mut orig = World::new(6, 3, 999);
        orig.set_dynamic_weather(true);
        orig.apply_command(Command::IssueBond { amount: 500 }).unwrap();
        orig.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        orig.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::WaterPump }).unwrap();
        orig.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Water }).unwrap();
        orig.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::ZoneR }).unwrap();
        orig.apply_command(Command::Build { x: 3, y: 0, kind: TileKind::ZoneC }).unwrap();
        orig.apply_command(Command::Build { x: 4, y: 0, kind: TileKind::ZoneI }).unwrap();
        for x in 2..=4 {
            orig.apply_command(Command::Build { x, y: 1, kind: TileKind::Road }).unwrap();
        }
        orig.step(50);

        let saved = orig.to_json().unwrap();
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(100);
        reloaded.step(100);
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn world_from_json_validates_invariants() {
        assert!(World::from_json("not valid json").is_err());

        let w = World::new(2, 2, 1);
        let json = w.to_json().unwrap();
        assert!(json.contains("\"version\":2"));

        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v["data"]["width"] = serde_json::json!(3);
        assert!(World::from_json(&v.to_string()).is_err());

        let mut v_old: serde_json::Value = serde_json::from_str(&json).unwrap();
        v_old["version"] = serde_json::json!(1);
        assert!(World::from_json(&v_old.to_string()).is_err());

        let mut v_future: serde_json::Value = serde_json::from_str(&json).unwrap();
        v_future["version"] = serde_json::json!(99);
        assert!(World::from_json(&v_future.to_string()).is_err());
    }

    #[test]
    fn fire_station_suppresses_fire_only_when_active() {
        let mut w_active = World::new(6, 1, 70);
        let mut w_inactive = World::new(6, 1, 70);
        for w in [&mut w_active, &mut w_inactive] {
            w.set_tile(
                5,
                0,
                Tile {
                    kind: TileKind::ZoneR,
                    density: 2,
                    fire_intensity: 50,
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        w_active
            .set_tile(
                0,
                0,
                Tile {
                    kind: TileKind::FireStation,
                    powered: true,
                    watered: true,
                    ..Tile::default()
                },
            )
            .unwrap();
        w_inactive
            .set_tile(
                0,
                0,
                Tile {
                    kind: TileKind::FireStation,
                    powered: false,
                    watered: true,
                    ..Tile::default()
                },
            )
            .unwrap();

        for x in 1..=4 {
            w_active.apply_command(Command::Build { x, y: 0, kind: TileKind::Road }).unwrap();
            w_inactive.apply_command(Command::Build { x, y: 0, kind: TileKind::Road }).unwrap();
        }

        fire::update_fire(&mut w_active);
        fire::update_fire(&mut w_inactive);
        assert!(
            w_active.get_tile(5, 0).unwrap().fire_intensity
                < w_inactive.get_tile(5, 0).unwrap().fire_intensity
        );

        // Flooded station provides no suppression
        w_active.tiles[0].water_depth = 15;
        w_active.tiles[5].fire_intensity = 50;
        w_inactive.tiles[5].fire_intensity = 50;
        for x in 1..=4 {
            w_active.apply_command(Command::Build { x, y: 0, kind: TileKind::Road }).unwrap();
            w_inactive.apply_command(Command::Build { x, y: 0, kind: TileKind::Road }).unwrap();
        }

        fire::update_fire(&mut w_active);
        fire::update_fire(&mut w_inactive);
        assert_eq!(
            w_active.get_tile(5, 0).unwrap().fire_intensity,
            w_inactive.get_tile(5, 0).unwrap().fire_intensity
        );
    }

    #[test]
    fn school_boosts_land_value_and_happiness_only_when_active() {
        let mut w = World::new(4, 2, 71);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::WaterPump }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Water }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::School }).unwrap();
        w.set_tile(3, 0, Tile { kind: TileKind::ZoneR, density: 3, ..Tile::default() }).unwrap();
        w.set_tile(2, 1, Tile { kind: TileKind::ZoneC, density: 3, ..Tile::default() }).unwrap();

        w.step(10);
        let lv_active = w.get_tile(3, 0).unwrap().land_value;
        let h_active = w.happiness;
        assert!(lv_active > systems::BASE_LAND_VALUE);
        assert!(h_active > 70);

        // Cut power -> school becomes inactive
        w.apply_command(Command::Bulldoze { x: 0, y: 0 }).unwrap();
        w.step(10);
        assert!(w.get_tile(3, 0).unwrap().land_value < lv_active);
        assert!(w.happiness < h_active);
    }

    #[test]
    fn civic_service_upkeep_deducted_every_10_ticks() {
        let mut w = World::new(2, 1, 72);
        w.funds = 100;
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::FireStation }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::School }).unwrap();
        w.step(10);
        assert_eq!(w.funds, 100 - 5 - 4);
    }

    #[test]
    fn terrain_generation_is_deterministic_and_seed_sensitive() {
        let a = World::with_terrain(32, 32, 123);
        let b = World::with_terrain(32, 32, 123);
        let c = World::with_terrain(32, 32, 456);

        assert_eq!(a.tiles, b.tiles);
        assert_ne!(a.tiles, c.tiles);
    }

    #[test]
    fn terrain_playability_and_hydrology_compatibility() {
        let mut w = World::with_terrain(32, 32, 123);
        let left_water = (0..32).any(|y| w.get_tile(0, y).unwrap().kind == TileKind::Water);
        let right_water = (0..32).any(|y| w.get_tile(31, y).unwrap().kind == TileKind::Water);
        assert!(left_water && right_water, "river should touch both edges");

        let empty_count = w.tiles.iter().filter(|t| t.kind == TileKind::Empty).count();
        assert!(empty_count >= 512, "at least 50% buildable Empty land");

        let has_basin = w.tiles.iter().any(|t| t.kind == TileKind::Empty && t.elevation <= 1);
        let has_hill = w.tiles.iter().any(|t| t.kind == TileKind::Empty && t.elevation >= 3);
        assert!(has_basin && has_hill, "expected both basins and hills");

        w.rain_intensity = 2;
        w.step(50);
        for t in &w.tiles {
            if t.kind == TileKind::Water && t.elevation == 0 {
                assert_eq!(t.water_depth, 0);
            }
        }
    }

    #[test]
    fn fire_station_suppresses_on_tick_one_without_lag() {
        let mut w = World::new(6, 2, 80);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::WaterPump }).unwrap();
        w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Water }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::FireStation }).unwrap();
        w.apply_command(Command::Build { x: 3, y: 0, kind: TileKind::Road }).unwrap();
        w.apply_command(Command::Build { x: 4, y: 0, kind: TileKind::Road }).unwrap();
        w.set_tile(
            5,
            0,
            Tile {
                kind: TileKind::ZoneR,
                density: 2,
                fire_intensity: 50,
                ..Tile::default()
            },
        )
        .unwrap();

        w.step(1);
        assert!(tile::is_service_active(w.get_tile(2, 0).unwrap()));
        // Without station, fire would grow from 50 to 58; with active station on tick 1, it drops by 20 -> 38
        assert!(w.get_tile(5, 0).unwrap().fire_intensity < 50);
    }

    #[test]
    fn fresh_traffic_immediately_updates_road_pollution() {
        let mut w = World::new(6, 3, 81);
        for x in 0..6 {
            w.apply_command(Command::Build { x, y: 1, kind: TileKind::Road }).unwrap();
        }
        // 4 dense ZoneR tiles (density 5 => 20 commuters > 15) commuting to ZoneC at (5,0)
        for x in 0..4 {
            w.set_tile(x, 0, Tile { kind: TileKind::ZoneR, density: 5, ..Tile::default() }).unwrap();
        }
        w.apply_command(Command::Build { x: 5, y: 0, kind: TileKind::ZoneC }).unwrap();

        w.step(5);
        assert!(w.get_tile(4, 1).unwrap().traffic > 15);
        assert!(w.get_tile(4, 1).unwrap().pollution >= 5);

        // Next tick (tick 6): traffic persists, so pollution is not overwritten back to 0
        w.step(1);
        assert!(w.get_tile(4, 1).unwrap().pollution >= 5);
    }

    #[test]
    fn population_weighted_hazard_impact() {
        let make_world = || {
            let mut w = World::new(8, 3, 90);
            w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
            w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::WaterPump }).unwrap();
            w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Water }).unwrap();
            w.set_tile(2, 0, Tile { kind: TileKind::ZoneR, density: 4, ..Tile::default() }).unwrap();
            w.set_tile(3, 0, Tile { kind: TileKind::ZoneC, density: 4, ..Tile::default() }).unwrap();
            w.set_tile(7, 2, Tile { kind: TileKind::ZoneI, density: 0, ..Tile::default() }).unwrap();
            w
        };

        let mut base = make_world();
        base.step(10);
        let h_base = base.happiness;

        // Flooding an unpopulated ZoneI tile does NOT drop happiness
        let mut flood_i = make_world();
        flood_i.step(9);
        flood_i.tiles[2 * 8 + 7].water_depth = 30;
        flood_i.step(1);
        assert_eq!(flood_i.happiness, h_base);

        // Flooding a high-density ZoneR tile significantly drops happiness
        let mut flood_r = make_world();
        flood_r.step(9);
        flood_r.tiles[2].water_depth = 30;
        flood_r.step(1);
        assert!(
            flood_r.happiness + 10 <= h_base,
            "expected significant happiness drop: flood_r={} vs base={}",
            flood_r.happiness,
            h_base
        );
    }

    #[test]
    fn school_locality_and_capacity() {
        let build_base = |densities: &[u8]| {
            let mut w = World::new(14, 3, 91);
            w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
            w.apply_command(Command::Build { x: 5, y: 2, kind: TileKind::PowerPlant }).unwrap();
            w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::WaterPump }).unwrap();
            w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Water }).unwrap();
            for (i, &d) in densities.iter().enumerate() {
                w.set_tile(
                    2 + i,
                    0,
                    Tile { kind: TileKind::ZoneR, density: d, ..Tile::default() },
                )
                .unwrap();
            }
            // Enough commercial jobs to keep unemployment at 0 (3 * 32 = 96 >= 160 * 60 / 100)
            w.set_tile(2, 1, Tile { kind: TileKind::ZoneC, density: 4, ..Tile::default() }).unwrap();
            w.set_tile(3, 1, Tile { kind: TileKind::ZoneC, density: 4, ..Tile::default() }).unwrap();
            w.set_tile(4, 1, Tile { kind: TileKind::ZoneC, density: 4, ..Tile::default() }).unwrap();
            w.set_tile(5, 1, Tile { kind: TileKind::PowerLine, ..Tile::default() }).unwrap();
            w
        };

        // 1. Far school (dist > 5 from ZoneR at (2, 0)) gives 0 education happiness bonus
        let mut no_school = build_base(&[4]);
        no_school.step(10);

        let mut far_school = build_base(&[4]);
        // Independent power+water for school at (10, 0) (Manhattan dist 8 > 5 from (2, 0))
        far_school.apply_command(Command::Build { x: 12, y: 0, kind: TileKind::PowerPlant }).unwrap();
        far_school.apply_command(Command::Build { x: 11, y: 0, kind: TileKind::WaterPump }).unwrap();
        far_school.apply_command(Command::Build { x: 11, y: 1, kind: TileKind::Water }).unwrap();
        far_school.apply_command(Command::Build { x: 10, y: 0, kind: TileKind::School }).unwrap();
        far_school.step(10);
        assert!(tile::is_service_active(far_school.get_tile(10, 0).unwrap()));
        assert_eq!(far_school.happiness, no_school.happiness);

        // 2. Nearby school (dist <= 5) raises happiness
        let mut near_school = build_base(&[4]);
        near_school.apply_command(Command::Build { x: 3, y: 0, kind: TileKind::School }).unwrap();
        near_school.step(10);
        assert!(tile::is_service_active(near_school.get_tile(3, 0).unwrap()));
        assert!(near_school.happiness > no_school.happiness);

        // 3. Capacity cap: 1 school (80 seats) covers only 50% of 160 residents,
        //    whereas 2 schools cover 100% of 160 residents.
        let mut one_school_160 = build_base(&[4, 4, 4, 4]);
        one_school_160.apply_command(Command::Build { x: 6, y: 0, kind: TileKind::School }).unwrap();
        one_school_160.step(10);

        let mut two_schools_160 = build_base(&[4, 4, 4, 4]);
        two_schools_160.apply_command(Command::Build { x: 6, y: 0, kind: TileKind::School }).unwrap();
        two_schools_160.apply_command(Command::Build { x: 6, y: 1, kind: TileKind::School }).unwrap();
        two_schools_160.step(10);

        assert_eq!(one_school_160.residents, 160);
        assert!(
            two_schools_160.happiness > one_school_160.happiness,
            "second school should cover remaining residents beyond SCHOOL_CAPACITY=80"
        );
    }

    #[test]
    fn rci_demand_and_unemployment() {
        let mut w = World::new(6, 2, 92);
        w.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 5, ..Tile::default() }).unwrap();
        w.set_tile(1, 0, Tile { kind: TileKind::ZoneR, density: 5, ..Tile::default() }).unwrap();
        w.step(1);

        // 100 residents, 60 workforce, 0 jobs -> 100% unemployment
        assert_eq!(w.residents, 100);
        assert_eq!(w.jobs, 0);
        assert_eq!(w.employed, 0);
        assert_eq!(w.unemployment_rate, 100);
        assert!(w.r_demand < 0, "high unemployment should lower r_demand, got {}", w.r_demand);
        assert!(w.i_demand >= 60, "unemployed workforce should boost i_demand, got {}", w.i_demand);

        let r_low_tax = w.r_demand;
        let c_low_tax = w.c_demand;
        let i_low_tax = w.i_demand;

        // High tax_rate suppresses demand across all RCI
        w.apply_command(Command::SetTaxRate { rate: 18 }).unwrap();
        w.step(1);
        assert!(w.r_demand < r_low_tax);
        assert!(w.c_demand < c_low_tax);
        assert!(w.i_demand < i_low_tax);
    }

    #[test]
    fn power_load_shedding_preserves_tier1_before_tripping() {
        let mut w = World::new(6, 3, 93);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::PowerPlant }).unwrap();
        for x in 1..6 {
            w.apply_command(Command::Build { x, y: 0, kind: TileKind::PowerLine }).unwrap();
        }
        // Tier 1 WaterPump at (5, 1) + 10 high-density Tier 3 ZoneI tiles (load > 110)
        w.apply_command(Command::Build { x: 5, y: 1, kind: TileKind::WaterPump }).unwrap();
        for y in 1..=2 {
            for x in 1..=5 {
                if (x, y) != (5, 1) {
                    w.set_tile(x, y, Tile { kind: TileKind::ZoneI, density: 5, ..Tile::default() })
                        .unwrap();
                }
            }
        }
        w.set_tile(0, 1, Tile { kind: TileKind::ZoneI, density: 5, ..Tile::default() }).unwrap();

        systems::update_power(&mut w);
        // Plant stays online, Tier 1 WaterPump stays powered, Tier 3 ZoneI is shed
        assert!(w.get_tile(0, 0).unwrap().powered);
        assert!(w.get_tile(5, 1).unwrap().powered);
        assert!(!w.get_tile(1, 1).unwrap().powered);
        assert_eq!(w.get_tile(1, 1).unwrap().voltage, 0);
    }

    #[test]
    fn soil_moisture_saturation_and_drying() {
        let mut w = World::new(2, 1, 94);
        w.apply_command(Command::Build { x: 0, y: 0, kind: TileKind::Park }).unwrap();
        // (1, 0) is Empty (cap 30), (0, 0) is Park (cap 45)
        w.rain_intensity = 4;
        for _ in 0..15 {
            hydrology::update_hydrology(&mut w);
        }
        assert_eq!(w.get_tile(1, 0).unwrap().soil_moisture, 30);
        assert_eq!(w.get_tile(0, 0).unwrap().soil_moisture, 45);
        assert!(w.get_tile(1, 0).unwrap().water_depth > 0);

        // Stop rain and drain surface water -> soil_moisture dries back down
        w.rain_intensity = 0;
        w.tiles[0].water_depth = 0;
        w.tiles[1].water_depth = 0;
        let m_before = w.get_tile(0, 0).unwrap().soil_moisture;
        hydrology::update_hydrology(&mut w);
        assert_eq!(w.get_tile(0, 0).unwrap().soil_moisture, m_before - 1);
    }

    #[test]
    fn dry_park_catches_fire_in_heatwave() {
        // Normal temperature (22C): Park blocks fire
        let mut w_norm = World::new(3, 1, 95);
        w_norm.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 2, fire_intensity: 80, ..Tile::default() }).unwrap();
        w_norm.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Park }).unwrap();
        w_norm.set_tile(2, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w_norm.set_temperature(22);
        fire::update_fire(&mut w_norm);
        assert_eq!(w_norm.get_tile(1, 0).unwrap().fire_intensity, 0);

        // Dry heatwave (35C, soil_moisture = 0): Park catches fire
        let mut w_dry = World::new(3, 1, 95);
        w_dry.set_tile(0, 0, Tile { kind: TileKind::ZoneR, density: 2, fire_intensity: 80, ..Tile::default() }).unwrap();
        w_dry.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Park }).unwrap();
        w_dry.set_tile(2, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w_dry.set_temperature(35);
        fire::update_fire(&mut w_dry);
        assert!(w_dry.get_tile(1, 0).unwrap().fire_intensity > 0);
    }

    #[test]
    fn road_vs_avenue_capacity_and_congestion() {
        let make_corridor = |road_kind: TileKind| {
            let mut w = World::new(6, 2, 96);
            for x in 0..6 {
                w.apply_command(Command::Build { x, y: 1, kind: road_kind }).unwrap();
            }
            for x in 0..4 {
                w.set_tile(x, 0, Tile { kind: TileKind::ZoneR, density: 5, ..Tile::default() })
                    .unwrap();
            }
            w.apply_command(Command::Build { x: 5, y: 0, kind: TileKind::ZoneC }).unwrap();
            w.step(5);
            w
        };

        let w_road = make_corridor(TileKind::Road);
        let w_ave = make_corridor(TileKind::Avenue);

        let r_tile = w_road.get_tile(4, 1).unwrap();
        let a_tile = w_ave.get_tile(4, 1).unwrap();
        assert_eq!(r_tile.traffic, a_tile.traffic);
        assert_eq!(r_tile.traffic, 20);
        assert_eq!(r_tile.congestion, 100); // 20 * 100 / 20
        assert_eq!(a_tile.congestion, 40); // 20 * 100 / 50
        assert!(r_tile.congestion > a_tile.congestion);
    }

    #[test]
    fn congestion_aware_astar_reroutes_to_bypass() {
        let mut w = World::new(5, 3, 97);
        // Short direct Road along y=1: (0,1)..=(4,1) with heavy pre-existing congestion (>= 150)
        for x in 0..5 {
            w.set_tile(
                x,
                1,
                Tile {
                    kind: TileKind::Road,
                    congestion: if x > 0 && x < 4 { 180 } else { 0 },
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        // Slightly longer uncongested Avenue bypass along y=2: (0,2)..=(4,2)
        for x in 0..5 {
            w.apply_command(Command::Build { x, y: 2, kind: TileKind::Avenue }).unwrap();
        }

        let path = traffic::find_road_path(&w, (0, 1), (4, 1)).expect("expected path");
        assert!(
            path.iter().any(|&(_, y)| y == 2),
            "expected A* to reroute onto uncongested bypass, got {:?}",
            path
        );
    }

    #[test]
    fn congested_road_generates_idling_pollution() {
        let mut w = World::new(4, 1, 98);
        w.set_tile(0, 0, Tile { kind: TileKind::Road, congestion: 90, ..Tile::default() }).unwrap();
        w.set_tile(3, 0, Tile { kind: TileKind::Road, congestion: 20, ..Tile::default() }).unwrap();

        systems::update_environment(&mut w);
        assert!(w.get_tile(0, 0).unwrap().pollution >= 10);
        assert_eq!(w.get_tile(3, 0).unwrap().pollution, 0);
        assert!(w.get_tile(0, 0).unwrap().pollution > w.get_tile(3, 0).unwrap().pollution);
    }

    #[test]
    fn high_elevation_water_and_river_slope() {
        let w = World::with_terrain(32, 32, 123);
        let left_elev = (0..32)
            .filter_map(|y| {
                let t = w.get_tile(0, y).unwrap();
                (t.kind == TileKind::Water).then_some(t.elevation)
            })
            .max()
            .expect("expected water on left border");
        let right_elev = (0..32)
            .filter_map(|y| {
                let t = w.get_tile(31, y).unwrap();
                (t.kind == TileKind::Water).then_some(t.elevation)
            })
            .min()
            .expect("expected water on right border");
        assert!(left_elev > 0, "upstream river should have elevation > 0");
        assert_eq!(right_elev, 0, "downstream outlet should have elevation == 0");
    }

    #[test]
    fn hydro_dam_impoundment_and_clean_power() {
        let build_river = || {
            let mut w = World::new(5, 2, 99);
            w.funds = 500;
            let elevs = [3u8, 2, 2, 1, 0];
            for (x, &e) in elevs.iter().enumerate() {
                w.set_tile(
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
                w.set_elevation(x, 1, 3).unwrap();
            }
            w.set_tile(
                2,
                1,
                Tile { kind: TileKind::ZoneR, elevation: 3, density: 2, ..Tile::default() },
            )
            .unwrap();
            w
        };

        let mut no_dam = build_river();
        no_dam.step(10);

        let mut with_dam = build_river();
        // Cannot build HydroDam on non-Water
        assert!(with_dam
            .apply_command(Command::Build { x: 0, y: 1, kind: TileKind::HydroDam })
            .is_err());
        // Build HydroDam on Water at (2, 0)
        with_dam
            .apply_command(Command::Build { x: 2, y: 0, kind: TileKind::HydroDam })
            .unwrap();
        with_dam.step(10);

        // Impoundment raises upstream water_depth relative to free-flowing river
        assert!(with_dam.get_tile(1, 0).unwrap().water_depth >= no_dam.get_tile(1, 0).unwrap().water_depth);
        // Generates clean power for connected ZoneR with 0 pollution
        assert!(with_dam.get_tile(2, 0).unwrap().hydro_output > 0);
        assert!(with_dam.get_tile(2, 1).unwrap().powered);
        assert_eq!(with_dam.get_tile(2, 0).unwrap().pollution, 0);
    }

    #[test]
    fn hydro_dam_wet_spillway_and_dry_shutdown() {
        let mut w = World::new(5, 1, 100);
        let elevs = [3u8, 2, 2, 1, 0];
        for (x, &e) in elevs.iter().enumerate() {
            w.set_tile(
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
        w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::HydroDam }).unwrap();

        // Wet phase: heavy rain pushes reservoir to spillway threshold and releases downstream
        w.rain_intensity = 10;
        for _ in 0..5 {
            hydrology::update_hydrology(&mut w);
        }
        let wet_output = w.get_tile(2, 0).unwrap().hydro_output;
        assert!(wet_output > 0);
        assert!(w.get_tile(3, 0).unwrap().water_depth > 0);

        // Dry phase: cut upstream water source and drain reservoir -> hydro_output drops to 0
        w.rain_intensity = 0;
        w.tiles[0].kind = TileKind::Empty;
        w.tiles[0].water_depth = 0;
        for _ in 0..20 {
            hydrology::update_hydrology(&mut w);
        }
        assert_eq!(w.get_tile(1, 0).unwrap().water_depth, 0);
        assert_eq!(w.get_tile(2, 0).unwrap().hydro_output, 0);
    }

    #[test]
    fn fire_station_requires_road_connectivity() {
        let make = |with_road: bool| {
            let mut w = World::new(6, 1, 101);
            w.set_tile(
                0,
                0,
                Tile { kind: TileKind::FireStation, powered: true, watered: true, ..Tile::default() },
            )
            .unwrap();
            if with_road {
                for x in 1..=3 {
                    w.apply_command(Command::Build { x, y: 0, kind: TileKind::Road }).unwrap();
                }
            }
            w.set_tile(
                4,
                0,
                Tile { kind: TileKind::ZoneR, density: 2, fire_intensity: 50, ..Tile::default() },
            )
            .unwrap();
            fire::update_fire(&mut w);
            w.get_tile(4, 0).unwrap().fire_intensity
        };

        let no_road = make(false);
        let with_road = make(true);
        assert_eq!(no_road, 58); // 50 + 8 growth, 0 station suppression
        assert_eq!(with_road, 38); // 50 + 8 - 20 full suppression
    }

    #[test]
    fn flooded_road_blocks_fire_trucks() {
        let mut w = World::new(6, 1, 102);
        w.set_tile(
            0,
            0,
            Tile { kind: TileKind::FireStation, powered: true, watered: true, ..Tile::default() },
        )
        .unwrap();
        for x in 1..=3 {
            w.apply_command(Command::Build { x, y: 0, kind: TileKind::Road }).unwrap();
        }
        w.tiles[2].water_depth = 20; // flooded bottleneck blocks trucks
        w.set_tile(
            4,
            0,
            Tile { kind: TileKind::ZoneR, density: 2, fire_intensity: 50, ..Tile::default() },
        )
        .unwrap();

        fire::update_fire(&mut w);
        assert_eq!(w.get_tile(4, 0).unwrap().fire_intensity, 58); // 0 station suppression
    }

    #[test]
    fn congestion_and_shallow_flood_degrade_fire_suppression() {
        let run = |congestion: u8, water_depth: u16| {
            let mut w = World::new(6, 1, 103);
            w.set_tile(
                0,
                0,
                Tile { kind: TileKind::FireStation, powered: true, watered: true, ..Tile::default() },
            )
            .unwrap();
            for x in 1..=3 {
                w.set_tile(
                    x,
                    0,
                    Tile { kind: TileKind::Road, congestion, water_depth, ..Tile::default() },
                )
                .unwrap();
            }
            w.set_tile(
                4,
                0,
                Tile { kind: TileKind::ZoneR, density: 2, fire_intensity: 50, ..Tile::default() },
            )
            .unwrap();
            fire::update_fire(&mut w);
            w.get_tile(4, 0).unwrap().fire_intensity
        };

        // Clear road: 3 * 10 = 30 <= 40 -> -20 (50 + 8 - 20 = 38)
        assert_eq!(run(0, 0), 38);
        // Congested road (180): 3 * (10 + 26) = 108? Wait: use 2 tiles or congestion 100 -> 3 * (10 + 10) = 60 in 41..=80 -> -10 (48)
        assert_eq!(run(100, 0), 48);
        // Shallow flood (depth 8): 3 * (10 + 10) = 60 in 41..=80 -> -10 (48)
        assert_eq!(run(0, 8), 48);
    }

    #[test]
    fn bridge_build_and_bulldoze_rules() {
        let mut w = World::new(2, 1, 104);
        w.funds = 100;
        // Cannot build Bridge on Empty
        assert!(w
            .apply_command(Command::Build { x: 0, y: 0, kind: TileKind::Bridge })
            .is_err());

        // Build Bridge on Water
        w.set_tile(
            1,
            0,
            Tile { kind: TileKind::Water, elevation: 2, water_depth: 12, ..Tile::default() },
        )
        .unwrap();
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Bridge }).unwrap();
        assert_eq!(w.get_tile(1, 0).unwrap().kind, TileKind::Bridge);
        assert_eq!(w.funds, 60);

        // Bulldoze Bridge restores Water preserving elevation and water_depth
        w.apply_command(Command::Bulldoze { x: 1, y: 0 }).unwrap();
        let restored = w.get_tile(1, 0).unwrap();
        assert_eq!(restored.kind, TileKind::Water);
        assert_eq!(restored.elevation, 2);
        assert_eq!(restored.water_depth, 12);
    }

    #[test]
    fn bridge_hydrology_pass_through() {
        let mut w = World::new(4, 1, 105);
        let elevs = [3u8, 2, 1, 0];
        for (x, &e) in elevs.iter().enumerate() {
            w.set_tile(
                x,
                0,
                Tile {
                    kind: TileKind::Water,
                    elevation: e,
                    water_depth: if x == 0 { 20 } else { 0 },
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::Bridge }).unwrap();

        for _ in 0..5 {
            hydrology::update_hydrology(&mut w);
        }
        assert!(
            w.get_tile(2, 0).unwrap().water_depth > 0,
            "Bridge must not block downstream river flow"
        );
    }

    #[test]
    fn bridge_cross_river_water_traffic_and_fire() {
        let mut w = World::new(7, 3, 106);
        // Vertical river along x = 3 (elevation 0)
        for y in 0..3 {
            w.apply_command(Command::Build { x: 3, y, kind: TileKind::Water }).unwrap();
        }
        // Bridge at (3, 1) connecting Road on left (1..=2, 1) and right (4..=5, 1)
        w.apply_command(Command::Build { x: 1, y: 1, kind: TileKind::Road }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 1, kind: TileKind::Road }).unwrap();
        w.apply_command(Command::Build { x: 3, y: 1, kind: TileKind::Bridge }).unwrap();
        w.apply_command(Command::Build { x: 4, y: 1, kind: TileKind::Road }).unwrap();
        w.apply_command(Command::Build { x: 5, y: 1, kind: TileKind::Road }).unwrap();

        // Left bank: PowerPlant + WaterPump (adjacent to river at (3, 0)) + FireStation + ZoneR
        w.apply_command(Command::Build { x: 1, y: 0, kind: TileKind::PowerPlant }).unwrap();
        w.apply_command(Command::Build { x: 2, y: 0, kind: TileKind::WaterPump }).unwrap();
        w.set_tile(
            1,
            2,
            Tile { kind: TileKind::FireStation, powered: true, watered: true, ..Tile::default() },
        )
        .unwrap();
        w.set_tile(2, 2, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();

        // Right bank: ZoneR (for water + fire test) and ZoneI (for commuter test)
        w.set_tile(5, 0, Tile { kind: TileKind::ZoneR, density: 2, ..Tile::default() }).unwrap();
        w.apply_command(Command::Build { x: 5, y: 2, kind: TileKind::ZoneI }).unwrap();

        // (a) Water pressure flows across Bridge to right-bank ZoneR
        systems::update_power(&mut w);
        systems::update_water(&mut w);
        assert!(w.get_tile(5, 0).unwrap().watered);

        // (b) A* commuters cross Bridge from ZoneR (2, 2) to ZoneI (5, 2)
        let path = traffic::find_road_path(&w, (2, 2), (5, 2)).expect("expected path across bridge");
        assert!(path.contains(&(3, 1)));

        // (c) FireStation on left bank suppresses burning ZoneR on right bank across Bridge
        w.tiles[5].fire_intensity = 50; // (5, 0)
        w.tiles[2 * 7 + 1].powered = true;
        w.tiles[2 * 7 + 1].watered = true;
        fire::update_fire(&mut w);
        assert!(w.get_tile(5, 0).unwrap().fire_intensity < 50);

        // Extreme flood overtopping (water_depth >= 30) closes Bridge to fire trucks
        w.tiles[5].fire_intensity = 50;
        w.tiles[5].watered = false;
        w.tiles[1 * 7 + 3].water_depth = 30;
        fire::update_fire(&mut w);
        assert_eq!(w.get_tile(5, 0).unwrap().fire_intensity, 58);
    }
}
