pub mod building;
pub mod command;
pub mod fire;
pub mod hydrology;
pub mod systems;
pub mod terrain;
pub mod tile;
pub mod traffic;
pub mod weather;
pub mod world;

pub use building::{
    build_cost, high_rise_surcharge, max_floors, repair_cost, unit_cost, upgrade_floors_cost,
    validate_footprint, Building,
};
pub use command::Command;
pub use tile::{Tile, TileKind, FLAG_POWER_LINE, FLAG_WATER_PIPE};
pub use traffic::Commuter;
pub use weather::Season;
pub use world::{CoarseGrid, SaveFile, StepTimings, World, CHUNK_SIZE, SAVE_VERSION};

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
    fn footprint_validation_fixed_and_minmax() {
        // Fixed footprints
        assert!(validate_footprint(TileKind::FireHydrant, 1, 1, 1).is_ok());
        assert!(validate_footprint(TileKind::FireHydrant, 2, 1, 1).is_err());
        assert!(validate_footprint(TileKind::FireHydrant, 1, 1, 2).is_err());

        assert!(validate_footprint(TileKind::WaterTower, 4, 4, 1).is_ok());
        assert!(validate_footprint(TileKind::WaterTower, 4, 5, 1).is_err());

        assert!(validate_footprint(TileKind::WaterPump, 6, 6, 1).is_ok());
        assert!(validate_footprint(TileKind::WaterPump, 5, 6, 1).is_err());

        assert!(validate_footprint(TileKind::PowerPlant, 12, 12, 1).is_ok());
        assert!(validate_footprint(TileKind::PowerPlant, 10, 12, 1).is_err());

        // Roads
        assert!(validate_footprint(TileKind::Road, 4, 20, 1).is_ok());
        assert!(validate_footprint(TileKind::Road, 20, 4, 1).is_ok());
        assert!(validate_footprint(TileKind::Road, 3, 20, 1).is_err());
        assert!(validate_footprint(TileKind::Avenue, 8, 30, 1).is_ok());
        assert!(validate_footprint(TileKind::Avenue, 6, 30, 1).is_err());
        assert!(validate_footprint(TileKind::Highway, 12, 50, 1).is_ok());
        assert!(validate_footprint(TileKind::Highway, 10, 50, 1).is_err());
        assert!(validate_footprint(TileKind::Bridge, 4, 96, 1).is_ok());
        assert!(validate_footprint(TileKind::Bridge, 8, 40, 1).is_ok());
        assert!(validate_footprint(TileKind::Bridge, 12, 20, 1).is_ok());
        assert!(validate_footprint(TileKind::Bridge, 4, 97, 1).is_err());
        assert!(validate_footprint(TileKind::Bridge, 6, 20, 1).is_err());

        // Min-Max footprints
        assert!(validate_footprint(TileKind::ZoneR, 6, 6, 1).is_ok());
        assert!(validate_footprint(TileKind::ZoneC, 24, 24, 30).is_ok());
        assert!(validate_footprint(TileKind::ZoneI, 5, 6, 1).is_err());
        assert!(validate_footprint(TileKind::ZoneR, 6, 25, 1).is_err());
        assert!(validate_footprint(TileKind::ZoneR, 6, 6, 31).is_err());

        assert!(validate_footprint(TileKind::Park, 4, 48, 1).is_ok());
        assert!(validate_footprint(TileKind::Park, 3, 10, 1).is_err());
        assert!(validate_footprint(TileKind::Park, 4, 4, 2).is_err());

        assert!(validate_footprint(TileKind::School, 8, 20, 4).is_ok());
        assert!(validate_footprint(TileKind::FireStation, 7, 10, 1).is_err());
        assert!(validate_footprint(TileKind::School, 10, 10, 5).is_err());

        assert!(validate_footprint(TileKind::HydroDam, 4, 8, 1).is_ok());
        assert!(validate_footprint(TileKind::HydroDam, 48, 8, 1).is_ok());
        assert!(validate_footprint(TileKind::HydroDam, 3, 10, 1).is_err());
        assert!(validate_footprint(TileKind::HydroDam, 4, 49, 1).is_err());
    }

    #[test]
    fn upgrade_floors_cost_inequality() {
        let mut w_direct = World::new(32, 32, 1);
        let mut w_one_jump = World::new(32, 32, 1);
        let mut w_step_by_step = World::new(32, 32, 1);
        w_direct.funds = 100_000;
        w_one_jump.funds = 100_000;
        w_step_by_step.funds = 100_000;

        // Direct 0 -> 3
        w_direct
            .apply_command(Command::Build {
                x: 0,
                y: 0,
                w: 8,
                h: 8,
                floors: 3,
                kind: TileKind::ZoneR,
            })
            .unwrap();
        let cost_direct = 100_000 - w_direct.funds;

        // 0 -> 1 then upgrade 1 -> 3
        w_one_jump
            .apply_command(Command::Build {
                x: 0,
                y: 0,
                w: 8,
                h: 8,
                floors: 1,
                kind: TileKind::ZoneR,
            })
            .unwrap();
        let id1 = w_one_jump.buildings[0].id;
        w_one_jump
            .apply_command(Command::UpgradeFloors {
                building_id: id1,
                target_floors: 3,
            })
            .unwrap();
        let cost_one_jump = 100_000 - w_one_jump.funds;

        // 0 -> 1 then 1 -> 2 then 2 -> 3
        w_step_by_step
            .apply_command(Command::Build {
                x: 0,
                y: 0,
                w: 8,
                h: 8,
                floors: 1,
                kind: TileKind::ZoneR,
            })
            .unwrap();
        let id2 = w_step_by_step.buildings[0].id;
        w_step_by_step
            .apply_command(Command::UpgradeFloors {
                building_id: id2,
                target_floors: 2,
            })
            .unwrap();
        w_step_by_step
            .apply_command(Command::UpgradeFloors {
                building_id: id2,
                target_floors: 3,
            })
            .unwrap();
        let cost_step = 100_000 - w_step_by_step.funds;

        assert!(
            cost_direct < cost_one_jump && cost_one_jump < cost_step,
            "expected {cost_direct} < {cost_one_jump} < {cost_step}"
        );
        assert_eq!(w_step_by_step.buildings[0].floors, 3);
    }

    #[test]
    fn multi_tile_bulldoze_clears_entire_footprint() {
        let mut w = World::new(32, 32, 7);
        w.apply_command(Command::Build {
            x: 4,
            y: 6,
            w: 8,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        assert_eq!(w.buildings.len(), 1);
        for dy in 0..6 {
            for dx in 0..8 {
                let t = w.get_tile(4 + dx, 6 + dy).unwrap();
                assert_eq!(t.kind, TileKind::ZoneR);
                assert_eq!(t.building_id, Some(1));
            }
        }

        // Bulldozing any interior tile removes the whole building
        w.apply_command(Command::Bulldoze { x: 7, y: 9 }).unwrap();
        assert!(w.buildings.is_empty());
        for dy in 0..6 {
            for dx in 0..8 {
                let t = w.get_tile(4 + dx, 6 + dy).unwrap();
                assert_eq!(t.kind, TileKind::Empty);
                assert_eq!(t.building_id, None);
            }
        }
    }

    #[test]
    fn fire_hydrant_suppresses_nearby_fire_when_watered() {
        let mut w_wet = World::new(32, 32, 10);
        let mut w_dry = World::new(32, 32, 10);

        for w in [&mut w_wet, &mut w_dry] {
            w.apply_command(Command::Build {
                x: 10,
                y: 10,
                w: 6,
                h: 6,
                floors: 2,
                kind: TileKind::ZoneR,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 8,
                y: 10,
                w: 1,
                h: 1,
                floors: 1,
                kind: TileKind::FireHydrant,
            })
            .unwrap();
            w.ignite(10, 10, 50).unwrap();
        }

        // Water only w_wet's hydrant
        w_wet.buildings[1].watered = true;
        w_dry.buildings[1].watered = false;

        fire::update_fire(&mut w_wet);
        fire::update_fire(&mut w_dry);

        let f_wet = w_wet.get_tile(10, 10).unwrap().fire_intensity;
        let f_dry = w_dry.get_tile(10, 10).unwrap().fire_intensity;
        assert_eq!(
            f_dry - f_wet,
            fire::HYDRANT_SUPPRESSION,
            "watered hydrant should suppress by -8/tick (dry={f_dry}, wet={f_wet})"
        );
    }

    #[test]
    fn power_voltage_drop_cutoff() {
        let max_hops = ((100 - systems::MIN_VOLTAGE) / systems::DROP_LINE) as usize;
        let len = 12 + max_hops + 4;
        let mut w = World::new(len, 12, 1);
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        for x in 12..len {
            w.apply_command(Command::Build {
                x,
                y: 0,
                w: 1,
                h: 1,
                floors: 1,
                kind: TileKind::PowerLine,
            })
            .unwrap();
        }
        w.step(1);

        assert_eq!(w.get_tile(0, 0).unwrap().voltage, 100);
        assert!(w.get_tile(11 + max_hops, 0).unwrap().powered);
        assert_eq!(
            w.get_tile(11 + max_hops, 0).unwrap().voltage,
            systems::MIN_VOLTAGE
        );
        assert!(!w.get_tile(11 + max_hops + 1, 0).unwrap().powered);
        assert_eq!(w.get_tile(11 + max_hops + 1, 0).unwrap().voltage, 0);
    }

    #[test]
    fn water_pump_requires_power_and_adjacent_water() {
        let mut w = World::new(32, 32, 2);
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.step(1);
        assert!(w.get_tile(12, 0).unwrap().powered);
        assert!(!w.get_tile(12, 0).unwrap().watered);
        assert!(!w.get_tile(18, 0).unwrap().watered);

        // Add adjacent water
        w.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.step(1);
        assert!(w.get_tile(12, 0).unwrap().watered);
        assert!(w.get_tile(18, 0).unwrap().watered);
    }

    #[test]
    fn building_economy_no_double_counting() {
        let mut w = World::new(64, 64, 5);
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 10,
            h: 10,
            floors: 4,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 3,
            kind: TileKind::ZoneC,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 20,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        w.step(1);
        // ZoneR: 100 * 4 / 2 = 200
        assert_eq!(w.residents, 200);
        // ZoneC: 36 * 3 / 3 = 36; ZoneI: 64 * 2 / 2 = 64 => total jobs = 100
        assert_eq!(w.jobs, 100);
    }

    #[test]
    fn world_json_roundtrip_preserves_determinism() {
        let mut orig = World::new(64, 64, 999);
        orig.funds = 50_000;
        orig.set_dynamic_weather(true);
        orig.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 8,
            h: 8,
            floors: 3,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.step(20);

        let saved = orig.to_json().unwrap();
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn world_from_json_validates_invariants() {
        assert!(World::from_json("not valid json").is_err());

        let w = World::new(4, 4, 1);
        let json = w.to_json().unwrap();
        assert!(json.contains("\"version\":3"));

        let mut v: serde_json::Value = serde_json::from_str(&json).unwrap();
        v["data"]["width"] = serde_json::json!(5);
        assert!(World::from_json(&v.to_string()).is_err());

        let mut v_old: serde_json::Value = serde_json::from_str(&json).unwrap();
        v_old["version"] = serde_json::json!(2);
        assert!(World::from_json(&v_old.to_string()).is_err());
    }

    #[test]
    fn coarse_grid_pollution_and_park_land_value() {
        let mut w = World::new(64, 64, 101);
        w.set_wind(1, 0);
        w.apply_command(Command::Build {
            x: 16,
            y: 16,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 48,
            y: 48,
            w: 8,
            h: 8,
            floors: 1,
            kind: TileKind::Park,
        })
        .unwrap();
        systems::update_environment(&mut w);

        // Downwind of PowerPlant (x=32, y=16) has higher pollution than upwind (x=0, y=16)
        assert!(w.pollution_at(32, 16) > 0);
        assert!(w.pollution_at(32, 16) > w.pollution_at(0, 16));

        // Park raises land_value locally above BASE_LAND_VALUE
        assert!(w.land_value_at(48, 48) > systems::BASE_LAND_VALUE);
    }

    #[test]
    fn active_chunks_cross_boundary_and_clear_when_done() {
        // 1) Fire spreads across chunk boundary x=7 -> x=8 and clears when extinguished
        let mut wf = World::new(32, 16, 102);
        wf.apply_command(Command::Build {
            x: 4,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        wf.set_wind(1, 0);
        wf.ignite(7, 4, 60).unwrap();
        assert!(wf.active_fire_chunks[wf.coarse_idx(7, 4)]);
        assert!(!wf.active_fire_chunks[wf.coarse_idx(8, 4)]);

        fire::update_fire(&mut wf);
        assert!(wf.get_tile(8, 4).unwrap().fire_intensity > 0);
        assert!(wf.active_fire_chunks[wf.coarse_idx(8, 4)]);

        // Heavy rain extinguishes fire and clears active fire chunks
        wf.rain_intensity = 5;
        for _ in 0..10 {
            fire::update_fire(&mut wf);
        }
        assert!(wf.active_fire_chunks.iter().all(|&a| !a));

        // 2) Water flows across chunk boundary x=7 -> x=8 and drains/dries to clear active hydro chunks
        let mut wh = World::new(32, 16, 103);
        for t in &mut wh.tiles {
            t.elevation = 4;
        }
        wh.set_elevation(7, 4, 3).unwrap();
        wh.set_elevation(8, 4, 1).unwrap();
        wh.set_tile(
            7,
            4,
            Tile {
                kind: TileKind::Empty,
                elevation: 3,
                water_depth: 12,
                ..Tile::default()
            },
        )
        .unwrap();
        assert!(wh.active_hydro_chunks[wh.coarse_idx(7, 4)]);
        assert!(!wh.active_hydro_chunks[wh.coarse_idx(8, 4)]);

        hydrology::update_hydrology(&mut wh);
        assert!(wh.get_tile(8, 4).unwrap().water_depth > 0);
        assert!(wh.active_hydro_chunks[wh.coarse_idx(8, 4)]);

        // Step dry with warm temp until all water absorbs & dries
        wh.set_temperature(35);
        for _ in 0..40 {
            hydrology::update_hydrology(&mut wh);
        }
        assert!(wh.active_hydro_chunks.iter().all(|&a| !a));
    }

    #[test]
    fn large_map_terrain_wide_sloped_river_and_1024_sanity() {
        // 256x256: river_half_width = (256/64).clamp(2, 12) = 4 => >= 9 tiles wide
        let w256 = World::with_terrain(256, 256, 42);
        let mut min_col_water = usize::MAX;
        let mut prev_elev = u8::MAX;
        for x in 0..256 {
            let mut col_water = 0usize;
            let mut col_elev = None;
            for y in 0..256 {
                let t = w256.get_tile(x, y).unwrap();
                if t.kind == TileKind::Water {
                    col_water += 1;
                    col_elev = Some(t.elevation);
                }
            }
            min_col_water = min_col_water.min(col_water);
            let e = col_elev.expect("river must be continuous across all x");
            assert!(e <= prev_elev, "river elevation must be non-increasing");
            prev_elev = e;
        }
        assert!(min_col_water >= 8, "expected river >= 8 tiles wide, got {min_col_water}");
        assert_eq!(prev_elev, 0, "river outlet must reach elevation 0");

        // 1024x1024 fast sanity check: terrain generation + 1 dry tick
        let mut w1024 = World::with_terrain(1024, 1024, 42);
        assert_eq!(w1024.coarse.width, 128);
        assert_eq!(w1024.coarse.height, 128);
        w1024.step(1);
        assert_eq!(w1024.tick, 1);
    }

    #[test]
    fn traffic_route_cache_hit_and_invalidation() {
        let mut w = World::new(64, 32, 201);
        // ZoneR at (4, 8, 6x6, f=2) -> Road (4, 14, 32x4) -> ZoneI at (30, 8, 6x6, f=2)
        w.apply_command(Command::Build {
            x: 4,
            y: 8,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 30,
            y: 8,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 14,
            w: 32,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        w.step(5);
        assert_eq!(w.commuters.len(), 1);
        let first_path = w.commuters[0].path.clone();
        let first_traffic = w.get_tile(15, 14).unwrap().traffic;
        assert!(first_traffic > 0);
        let v0 = w.road_version;

        // Consecutive traffic tick reuses cached route with identical traffic/congestion
        w.step(5);
        assert_eq!(w.commuters[0].path, first_path);
        assert_eq!(w.get_tile(15, 14).unwrap().traffic, first_traffic);

        // Building a new road increments road_version
        w.apply_command(Command::Build {
            x: 4,
            y: 20,
            w: 12,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        assert!(w.road_version > v0);

        // Flooding all 4 lanes of the road at x=15 invalidates the cached route
        for y in 14..18 {
            let idx = w.index(15, y).unwrap();
            w.tiles[idx].water_depth = 20;
        }
        w.tick = 15;
        traffic::update_traffic(&mut w);
        assert!(w.commuters.is_empty(), "flooded road should invalidate cached route");
    }

    #[test]
    fn highway_lower_congestion_and_astar_preference() {
        // 1) Under identical trip_volume, Highway has strictly lower congestion than Road
        let mut w_road = World::new(64, 32, 202);
        let mut w_hwy = World::new(64, 32, 202);
        for (w, kind, rw) in [
            (&mut w_road, TileKind::Road, 4u16),
            (&mut w_hwy, TileKind::Highway, 12u16),
        ] {
            w.apply_command(Command::Build {
                x: 4,
                y: 0,
                w: 8,
                h: 8,
                floors: 5,
                kind: TileKind::ZoneR,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 32,
                y: 0,
                w: 8,
                h: 8,
                floors: 2,
                kind: TileKind::ZoneI,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 4,
                y: 8,
                w: 36,
                h: rw,
                floors: 1,
                kind,
            })
            .unwrap();
            w.step(5);
        }
        let cong_road = w_road.get_tile(20, 8).unwrap().congestion;
        let cong_hwy = w_hwy.get_tile(20, 8).unwrap().congestion;
        assert!(
            cong_hwy < cong_road,
            "expected highway congestion ({cong_hwy}) < road congestion ({cong_road})"
        );

        // 2) A* prefers parallel Highway over Road between same endpoints
        let mut w_par = World::new(64, 32, 203);
        w_par
            .apply_command(Command::Build {
                x: 4,
                y: 0,
                w: 6,
                h: 6,
                floors: 3,
                kind: TileKind::ZoneR,
            })
            .unwrap();
        w_par
            .apply_command(Command::Build {
                x: 40,
                y: 0,
                w: 6,
                h: 6,
                floors: 2,
                kind: TileKind::ZoneI,
            })
            .unwrap();
        // Top parallel Road at y=6..10
        w_par
            .apply_command(Command::Build {
                x: 4,
                y: 6,
                w: 42,
                h: 4,
                floors: 1,
                kind: TileKind::Road,
            })
            .unwrap();
        // Bottom parallel Highway at y=10..22
        w_par
            .apply_command(Command::Build {
                x: 4,
                y: 10,
                w: 42,
                h: 12,
                floors: 1,
                kind: TileKind::Highway,
            })
            .unwrap();
        w_par.step(5);
        assert!(
            w_par.commuters[0].path.iter().any(|&(_, y)| y >= 10),
            "A* should route onto the lower-cost parallel Highway"
        );
    }

    #[test]
    fn traffic_determinism_across_save_load() {
        let mut orig = World::new(64, 32, 204);
        orig.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 8,
            h: 8,
            floors: 4,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 32,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneC,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 4,
            y: 12,
            w: 36,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        orig.step(10);

        let saved = orig.to_json().unwrap();
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(15);
        reloaded.step(15);
        assert_eq!(orig.avg_congestion, reloaded.avg_congestion);
        assert_eq!(orig.commuters, reloaded.commuters);
        for (a, b) in orig.tiles.iter().zip(reloaded.tiles.iter()) {
            assert_eq!(a.traffic, b.traffic);
            assert_eq!(a.congestion, b.congestion);
        }
    }

    #[test]
    fn dirty_power_and_water_clear_immediately_on_bulldoze() {
        let mut w = World::new(48, 32, 301);
        w.funds = 1_000_000;
        // Place Water strip along y=0 for WaterPump
        for x in 0..48 {
            w.set_tile(
                x,
                0,
                Tile {
                    kind: TileKind::Water,
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        // WaterPump (6x6) at (0, 1) adjacent to Water at y=0
        w.apply_command(Command::Build {
            x: 0,
            y: 1,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        // PowerPlant (12x12) at (6, 1) touching WaterPump
        w.apply_command(Command::Build {
            x: 6,
            y: 1,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        // ZoneR (6x6) at (18, 1) touching PowerPlant (powered) and Road (watered)
        w.apply_command(Command::Build {
            x: 18,
            y: 1,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        // Road connecting WaterPump (0..4, 7..13) to ZoneR (18..22, 7..13)
        w.apply_command(Command::Build {
            x: 0,
            y: 7,
            w: 4,
            h: 6,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 18,
            y: 7,
            w: 4,
            h: 6,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 0,
            y: 13,
            w: 24,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        w.step(1);
        assert!(w.get_tile(18, 1).unwrap().voltage > 0);
        assert!(w.get_tile(18, 1).unwrap().powered);
        assert!(w.get_tile(18, 1).unwrap().water_pressure > 0);
        assert!(w.get_tile(18, 1).unwrap().watered);

        // Bulldoze WaterPump -> water_pressure and watered must clear to 0/false next tick
        w.apply_command(Command::Bulldoze { x: 0, y: 1 }).unwrap();
        w.step(1);
        assert_eq!(w.get_tile(18, 1).unwrap().water_pressure, 0);
        assert!(!w.get_tile(18, 1).unwrap().watered);
        assert!(w.tiles.iter().all(|t| t.water_pressure == 0 && !t.watered));
        // Power should still be active
        assert!(w.get_tile(18, 1).unwrap().voltage > 0);

        // Bulldoze PowerPlant -> voltage and powered must clear to 0/false next tick
        w.apply_command(Command::Bulldoze { x: 6, y: 1 }).unwrap();
        w.step(1);
        assert_eq!(w.get_tile(18, 1).unwrap().voltage, 0);
        assert!(!w.get_tile(18, 1).unwrap().powered);
        assert!(w.tiles.iter().all(|t| t.voltage == 0 && !t.powered));
    }

    #[test]
    fn power_and_water_save_load_mid_run_determinism() {
        let mut orig = World::new(48, 32, 302);
        orig.funds = 1_000_000;
        for x in 0..48 {
            orig.set_tile(
                x,
                0,
                Tile {
                    kind: TileKind::Water,
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        orig.apply_command(Command::Build {
            x: 0,
            y: 1,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 6,
            y: 1,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 1,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 0,
            y: 7,
            w: 4,
            h: 6,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 7,
            w: 4,
            h: 6,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 0,
            y: 13,
            w: 24,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        orig.step(10);
        let saved = orig.to_json().unwrap();
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(15);
        reloaded.step(15);

        assert_eq!(orig.funds, reloaded.funds);
        assert_eq!(orig.residents, reloaded.residents);
        for (a, b) in orig.tiles.iter().zip(reloaded.tiles.iter()) {
            assert_eq!(a.voltage, b.voltage);
            assert_eq!(a.powered, b.powered);
            assert_eq!(a.water_pressure, b.water_pressure);
            assert_eq!(a.watered, b.watered);
        }
    }

    #[test]
    fn step_profiled_matches_step_bit_for_bit() {
        let setup = || {
            let mut w = World::with_terrain(64, 64, 404);
            w.funds = 1_000_000;
            w.set_dynamic_weather(true);
            w.apply_command(Command::Build {
                x: 4,
                y: 4,
                w: 12,
                h: 12,
                floors: 1,
                kind: TileKind::PowerPlant,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 16,
                y: 4,
                w: 8,
                h: 8,
                floors: 3,
                kind: TileKind::ZoneR,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 32,
                y: 4,
                w: 8,
                h: 8,
                floors: 2,
                kind: TileKind::ZoneC,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 16,
                y: 12,
                w: 24,
                h: 4,
                floors: 1,
                kind: TileKind::Road,
            })
            .unwrap();
            w
        };

        let mut a = setup();
        let mut b = setup();

        a.step(20);
        let mut acc = StepTimings::default();
        for _ in 0..20 {
            acc.add_assign(b.step_profiled());
        }

        assert_eq!(a.tick, b.tick);
        assert_eq!(a.funds, b.funds);
        assert_eq!(a.residents, b.residents);
        assert_eq!(a.avg_congestion, b.avg_congestion);
        assert_eq!(a.to_json().unwrap(), b.to_json().unwrap());
    }

    #[test]
    fn power_cache_invalidation_on_topology_upgrade_and_hydro_change() {
        let mut w = World::new(48, 32, 505);
        w.funds = 1_000_000;
        // Build PowerPlant (12x12) at (0, 0) and ZoneR (6x6, f=2) at (12, 0)
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(2);
        assert!(w.get_tile(12, 0).unwrap().powered);
        assert!(w.get_tile(18, 0).unwrap().voltage == 0);

        // 1) Topology change: add a second ZoneR at (18, 0) -> cache invalidates and powers it immediately
        let v_before = w.power_version;
        w.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        assert_ne!(w.power_version, v_before);
        w.step(1);
        assert!(w.get_tile(18, 0).unwrap().powered);
        assert!(w.get_tile(18, 0).unwrap().voltage > 0);

        // 2) UpgradeFloors invalidates power_version
        let zr_id = w.get_tile(18, 0).unwrap().building_id.unwrap();
        let v_before = w.power_version;
        w.apply_command(Command::UpgradeFloors {
            building_id: zr_id,
            target_floors: 4,
        })
        .unwrap();
        assert_ne!(w.power_version, v_before);
        w.step(1);
        assert!(w.get_tile(18, 0).unwrap().powered);

        // 3) Bulldozing PowerPlant invalidates cache and clears voltage on next tick
        w.apply_command(Command::Bulldoze { x: 0, y: 0 }).unwrap();
        w.step(1);
        assert!(!w.get_tile(12, 0).unwrap().powered);
        assert_eq!(w.get_tile(12, 0).unwrap().voltage, 0);

        // 4) HydroDam output change invalidates cache even without power_version change
        for y in 0..8 {
            for x in 0..12 {
                w.set_tile(
                    x,
                    y,
                    Tile {
                        kind: TileKind::Water,
                        elevation: 2,
                        ..Tile::default()
                    },
                )
                .unwrap();
            }
        }
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 6,
            floors: 1,
            kind: TileKind::HydroDam,
        })
        .unwrap();
        let dam_id = w.get_tile(0, 0).unwrap().building_id.unwrap();
        w.get_building_mut(dam_id).unwrap().hydro_output = 0;
        systems::update_power(&mut w);
        assert!(!w.get_tile(12, 0).unwrap().powered);

        // Increase hydro_output without changing power_version -> cache must detect hydro_total change
        w.get_building_mut(dam_id).unwrap().hydro_output = 5_000;
        systems::update_power(&mut w);
        assert!(w.get_tile(12, 0).unwrap().powered);
        assert!(w.get_tile(12, 0).unwrap().voltage > 0);
    }

    #[test]
    fn power_cache_save_load_30_tick_determinism() {
        let mut orig = World::with_terrain(64, 64, 506);
        orig.funds = 1_000_000;
        orig.set_dynamic_weather(true);
        orig.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 16,
            y: 4,
            w: 8,
            h: 8,
            floors: 4,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 24,
            y: 4,
            w: 8,
            h: 8,
            floors: 3,
            kind: TileKind::ZoneC,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 16,
            y: 12,
            w: 20,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        orig.step(10);
        let saved = orig.to_json().unwrap();
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.funds, reloaded.funds);
        assert_eq!(orig.residents, reloaded.residents);
        for (a, b) in orig.tiles.iter().zip(reloaded.tiles.iter()) {
            assert_eq!(a.voltage, b.voltage);
            assert_eq!(a.powered, b.powered);
        }
    }

    #[test]
    fn water_cache_invalidation_on_topology_and_power_loss() {
        let mut w = World::new(48, 32, 606);
        w.funds = 1_000_000;
        for x in 0..48 {
            w.set_tile(
                x,
                0,
                Tile {
                    kind: TileKind::Water,
                    ..Tile::default()
                },
            )
            .unwrap();
        }
        w.apply_command(Command::Build {
            x: 0,
            y: 1,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 6,
            y: 1,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 0,
            y: 7,
            w: 4,
            h: 6,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 0,
            y: 13,
            w: 24,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 18,
            y: 7,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(2);
        assert!(w.get_tile(18, 7).unwrap().watered);
        assert!(w.get_tile(18, 7).unwrap().water_pressure > 0);

        // 1) Topology change: add a second ZoneR touching the road -> water cache invalidates
        let wv_before = w.water_version;
        w.apply_command(Command::Build {
            x: 18,
            y: 17,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        assert_ne!(w.water_version, wv_before);
        w.step(1);
        assert!(w.get_tile(18, 17).unwrap().watered);
        assert!(w.get_tile(18, 17).unwrap().water_pressure > 0);

        // 2) Power loss to WaterPump -> water cache invalidates via source signature and clears pressure
        w.apply_command(Command::Bulldoze { x: 6, y: 1 }).unwrap();
        w.step(1);
        assert!(!w.get_tile(18, 7).unwrap().watered);
        assert_eq!(w.get_tile(18, 7).unwrap().water_pressure, 0);
        assert!(!w.get_tile(18, 17).unwrap().watered);
        assert_eq!(w.get_tile(18, 17).unwrap().water_pressure, 0);
    }

    #[test]
    fn water_cache_save_load_30_tick_determinism() {
        let mut orig = World::with_terrain(64, 64, 607);
        orig.funds = 1_000_000;
        orig.set_dynamic_weather(true);
        // Place a WaterPump adjacent to river
        let mut pump_pos = None;
        'find: for y in 4..56 {
            for x in 4..56 {
                if orig.get_tile(x, y).unwrap().kind == TileKind::Empty
                    && orig.get_tile(x, y + 6).unwrap().kind == TileKind::Water
                    && orig
                        .apply_command(Command::Build {
                            x,
                            y,
                            w: 6,
                            h: 6,
                            floors: 1,
                            kind: TileKind::WaterPump,
                        })
                        .is_ok()
                {
                    pump_pos = Some((x, y));
                    break 'find;
                }
            }
        }
        if let Some((px, py)) = pump_pos {
            let _ = orig.apply_command(Command::Build {
                x: px + 6,
                y: py,
                w: 12,
                h: 12,
                floors: 1,
                kind: TileKind::PowerPlant,
            });
            let _ = orig.apply_command(Command::Build {
                x: px,
                y: py.saturating_sub(6),
                w: 6,
                h: 6,
                floors: 2,
                kind: TileKind::ZoneR,
            });
        }

        orig.step(10);
        let saved = orig.to_json().unwrap();
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.funds, reloaded.funds);
        assert_eq!(orig.residents, reloaded.residents);
        for (a, b) in orig.tiles.iter().zip(reloaded.tiles.iter()) {
            assert_eq!(a.water_pressure, b.water_pressure);
            assert_eq!(a.watered, b.watered);
        }
        for (a, b) in orig.buildings.iter().zip(reloaded.buildings.iter()) {
            assert_eq!(a.water_storage, b.water_storage);
            assert_eq!(a.watered, b.watered);
        }
    }

    #[test]
    fn workforce_and_employment_invariants() {
        let mut w = World::new(48, 24, 401);
        w.funds = 1_000_000;
        // PowerPlant + WaterPump + Water
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        // ZoneR: 10x10x4 => 200 residents => workforce = 120
        w.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 10,
            h: 10,
            floors: 4,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        // ZoneC: 6x6x3 => 36 active jobs (powered & watered)
        w.apply_command(Command::Build {
            x: 28,
            y: 0,
            w: 6,
            h: 6,
            floors: 3,
            kind: TileKind::ZoneC,
        })
        .unwrap();
        // ZoneI: 6x6x2 => 36 active jobs (powered & watered)
        w.apply_command(Command::Build {
            x: 34,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();

        w.step(1);
        assert_eq!(w.residents, 200);
        assert_eq!(w.workforce, (w.residents * 60) / 100);
        assert_eq!(w.workforce, 120);
        assert_eq!(w.jobs_available, 72);
        assert_eq!(w.employed, w.workforce.min(w.jobs_available));
        assert_eq!(w.employed, 72);
        assert_eq!(w.unemployed, w.workforce - w.employed);
        assert_eq!(w.unemployed, 48);
    }

    #[test]
    fn housing_affordability_tradeoff_slows_zone_r_growth() {
        let setup_city = |tax_rate: u8, add_parks: bool| {
            let mut w = World::new(64, 32, 402);
            w.funds = 2_000_000;
            w.apply_command(Command::SetTaxRate { rate: tax_rate })
                .unwrap();
            w.apply_command(Command::Build {
                x: 0,
                y: 0,
                w: 12,
                h: 12,
                floors: 1,
                kind: TileKind::PowerPlant,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 12,
                y: 0,
                w: 6,
                h: 6,
                floors: 1,
                kind: TileKind::WaterPump,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 12,
                y: 6,
                w: 6,
                h: 2,
                floors: 1,
                kind: TileKind::Water,
            })
            .unwrap();
            // Abundant jobs so r_demand stays positive
            w.apply_command(Command::Build {
                x: 18,
                y: 0,
                w: 12,
                h: 12,
                floors: 4,
                kind: TileKind::ZoneI,
            })
            .unwrap();
            // Multiple ZoneR buildings to smooth RNG variance
            for i in 0..4 {
                w.apply_command(Command::Build {
                    x: 30 + i * 6,
                    y: 0,
                    w: 6,
                    h: 6,
                    floors: 1,
                    kind: TileKind::ZoneR,
                })
                .unwrap();
            }
            if add_parks {
                // High land value via dense Parks + Schools around ZoneR
                w.apply_command(Command::Build {
                    x: 30,
                    y: 8,
                    w: 24,
                    h: 8,
                    floors: 1,
                    kind: TileKind::Park,
                })
                .unwrap();
                w.apply_command(Command::Build {
                    x: 30,
                    y: 16,
                    w: 24,
                    h: 8,
                    floors: 1,
                    kind: TileKind::Park,
                })
                .unwrap();
                w.apply_command(Command::Build {
                    x: 18,
                    y: 12,
                    w: 12,
                    h: 12,
                    floors: 1,
                    kind: TileKind::Park,
                })
                .unwrap();
            }
            w
        };

        let mut moderate = setup_city(5, false);
        let mut expensive = setup_city(18, true);

        // Push expensive land_value high so local affordability drops well below 40
        moderate.step(1);
        expensive.step(1);
        for lv in &mut expensive.coarse.land_value {
            *lv = 250;
        }
        // Recompute once after land_value override
        systems::update_zones_and_economy(&mut expensive);
        assert!(
            expensive.housing_affordability < 40,
            "expected expensive affordability < 40, got {}",
            expensive.housing_affordability
        );
        assert!(
            expensive.housing_affordability < moderate.housing_affordability,
            "expected expensive ({}) < moderate ({})",
            expensive.housing_affordability,
            moderate.housing_affordability
        );

        // Step 60 ticks (12 growth intervals)
        for _ in 0..60 {
            moderate.step(1);
            expensive.step(1);
            // Keep high land value pressure on expensive city
            for lv in &mut expensive.coarse.land_value {
                *lv = 250;
            }
        }

        let mod_floors: u32 = moderate
            .buildings
            .iter()
            .filter(|b| b.kind == TileKind::ZoneR)
            .map(|b| b.floors as u32)
            .sum();
        let exp_floors: u32 = expensive
            .buildings
            .iter()
            .filter(|b| b.kind == TileKind::ZoneR)
            .map(|b| b.floors as u32)
            .sum();
        assert!(
            exp_floors < mod_floors,
            "expected expensive ZoneR floors ({exp_floors}) < moderate ZoneR floors ({mod_floors})"
        );
    }

    #[test]
    fn capacity_aware_traffic_spillover_to_second_workplace() {
        let mut w = World::new(80, 32, 403);
        w.funds = 2_000_000;

        // 3 ZoneR buildings on the left, each 6x6x2 => 36 residents => 21 commuters each
        for i in 0..3 {
            w.apply_command(Command::Build {
                x: 2 + i * 6,
                y: 4,
                w: 6,
                h: 6,
                floors: 2,
                kind: TileKind::ZoneR,
            })
            .unwrap();
        }
        // Closer workplace: ZoneC 6x6x1 at x=24 => 12 jobs (saturated by first ZoneR's 21 commuters!)
        w.apply_command(Command::Build {
            x: 24,
            y: 4,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::ZoneC,
        })
        .unwrap();
        // Farther workplace: ZoneI 6x6x4 at x=50 => 72 jobs (absorbs remaining ZoneR commuters)
        w.apply_command(Command::Build {
            x: 50,
            y: 4,
            w: 6,
            h: 6,
            floors: 4,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        // Connecting Road along y=10..14 from x=2 to x=56
        w.apply_command(Command::Build {
            x: 2,
            y: 10,
            w: 54,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        w.step(5);
        assert_eq!(w.commuters.len(), 3);
        let to_first = w.commuters.iter().filter(|c| c.work == (24, 4)).count();
        let to_second = w.commuters.iter().filter(|c| c.work == (50, 4)).count();
        assert_eq!(
            to_first, 1,
            "first workplace (12 jobs) should saturate after 1 ZoneR (21 commuters)"
        );
        assert_eq!(
            to_second, 2,
            "remaining 2 ZoneR buildings should spill over to the second workplace"
        );
    }

    #[test]
    fn save_load_v3_determinism_economy_and_traffic() {
        let mut orig = World::new(64, 32, 404);
        orig.funds = 2_000_000;
        orig.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 24,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 30,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::ZoneC,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 42,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 6,
            w: 30,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        orig.step(10);
        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.workforce, reloaded.workforce);
        assert_eq!(orig.jobs_available, reloaded.jobs_available);
        assert_eq!(orig.employed, reloaded.employed);
        assert_eq!(orig.unemployed, reloaded.unemployed);
        assert_eq!(orig.housing_affordability, reloaded.housing_affordability);
        assert_eq!(orig.avg_congestion, reloaded.avg_congestion);
        assert_eq!(orig.commuters, reloaded.commuters);
    }

    #[test]
    fn building_damage_scales_capacity_and_repair_restores() {
        let mut w = World::new(32, 32, 501);
        w.funds = 100_000;
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 10,
            h: 10,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        let bid = w.buildings[0].id;
        w.step(1);
        assert_eq!(w.residents, 100);
        assert_eq!(w.buildings[0].damage, 0);

        // Ignite building and step 2 ticks => damage accumulates (+15/tick = 30) without instant deletion
        w.ignite(4, 4, 60).unwrap();
        w.step(2);
        assert_eq!(w.buildings.len(), 1);
        let dmg = w.buildings[0].damage;
        assert!(dmg >= 30 && dmg < 100, "expected partial damage, got {dmg}");
        assert!(
            w.residents < 100,
            "expected damaged ZoneR to have reduced effective residents, got {}",
            w.residents
        );

        // Extinguish fire and repair building
        for t in &mut w.tiles {
            t.fire_intensity = 0;
        }
        w.active_fire_chunks.fill(false);
        let funds_before = w.funds;
        w.apply_command(Command::Repair { building_id: bid })
            .unwrap();
        assert!(w.funds < funds_before, "Repair must deduct funds");
        assert_eq!(w.buildings[0].damage, 0);
        w.step(1);
        assert_eq!(w.residents, 100);
    }

    #[test]
    fn hospital_coverage_boosts_health_and_happiness() {
        let build_base = |with_hospital: bool| {
            let mut w = World::new(64, 32, 502);
            w.funds = 2_000_000;
            w.apply_command(Command::Build {
                x: 0,
                y: 0,
                w: 12,
                h: 12,
                floors: 1,
                kind: TileKind::PowerPlant,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 12,
                y: 0,
                w: 6,
                h: 6,
                floors: 1,
                kind: TileKind::WaterPump,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 12,
                y: 6,
                w: 6,
                h: 2,
                floors: 1,
                kind: TileKind::Water,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 18,
                y: 0,
                w: 8,
                h: 8,
                floors: 2,
                kind: TileKind::ZoneR,
            })
            .unwrap();
            if with_hospital {
                w.apply_command(Command::Build {
                    x: 26,
                    y: 0,
                    w: 8,
                    h: 8,
                    floors: 2,
                    kind: TileKind::Hospital,
                })
                .unwrap();
            }
            w.step(10);
            w
        };

        let no_hosp = build_base(false);
        let with_hosp = build_base(true);
        assert_eq!(no_hosp.health_coverage, 0);
        assert_eq!(with_hosp.health_coverage, 100);
        assert!(
            with_hosp.happiness > no_hosp.happiness,
            "expected hospital happiness ({}) > no hospital ({})",
            with_hosp.happiness,
            no_hosp.happiness
        );
    }

    #[test]
    fn garbage_facility_raises_coverage_and_happiness() {
        let build_base = |with_garbage: bool| {
            let mut w = World::new(64, 32, 503);
            w.funds = 2_000_000;
            w.apply_command(Command::Build {
                x: 0,
                y: 0,
                w: 12,
                h: 12,
                floors: 1,
                kind: TileKind::PowerPlant,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 12,
                y: 0,
                w: 6,
                h: 6,
                floors: 1,
                kind: TileKind::WaterPump,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 12,
                y: 6,
                w: 6,
                h: 2,
                floors: 1,
                kind: TileKind::Water,
            })
            .unwrap();
            w.apply_command(Command::Build {
                x: 18,
                y: 0,
                w: 8,
                h: 8,
                floors: 2,
                kind: TileKind::ZoneR,
            })
            .unwrap();
            if with_garbage {
                // Place GarbageFacility away from ZoneR but powered via PowerPlant
                w.apply_command(Command::Build {
                    x: 0,
                    y: 12,
                    w: 8,
                    h: 8,
                    floors: 1,
                    kind: TileKind::GarbageFacility,
                })
                .unwrap();
            }
            w.step(10);
            w
        };

        let no_garb = build_base(false);
        let with_garb = build_base(true);
        assert_eq!(no_garb.garbage_coverage, 0);
        assert_eq!(with_garb.garbage_coverage, 100);
        assert!(
            with_garb.happiness > no_garb.happiness,
            "expected garbage facility happiness ({}) > no garbage ({})",
            with_garb.happiness,
            no_garb.happiness
        );
    }

    #[test]
    fn save_load_v3_determinism_damage_and_services() {
        let mut orig = World::new(64, 32, 504);
        orig.funds = 2_000_000;
        orig.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 26,
            y: 0,
            w: 8,
            h: 8,
            floors: 1,
            kind: TileKind::Hospital,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 0,
            y: 12,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::GarbageFacility,
        })
        .unwrap();
        orig.buildings[3].damage = 30;
        orig.step(10);

        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(20);
        reloaded.step(20);

        assert_eq!(orig.health_coverage, reloaded.health_coverage);
        assert_eq!(orig.garbage_coverage, reloaded.garbage_coverage);
        assert_eq!(orig.buildings, reloaded.buildings);
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn activity_based_tax_empty_vs_populated_and_forecast() {
        // 1) Empty ZoneR (100% damaged => 0 residents) with high land_value produces 0 residential tax
        let mut w_empty = World::new(32, 32, 601);
        w_empty.funds = 100_000;
        w_empty
            .apply_command(Command::Build {
                x: 4,
                y: 4,
                w: 8,
                h: 8,
                floors: 2,
                kind: TileKind::ZoneR,
            })
            .unwrap();
        w_empty.buildings[0].damage = 100;
        for lv in &mut w_empty.coarse.land_value {
            *lv = 250;
        }
        w_empty.step(1);
        assert_eq!(w_empty.residents, 0);
        assert_eq!(w_empty.last_tax_income, 0);

        // 2) Populated ZoneR + active ZoneC/ZoneI generate positive tax and accurate 10t forecast
        let mut w = World::new(48, 24, 602);
        w.funds = 1_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 8,
            h: 8,
            floors: 3,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 26,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneC,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 32,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();

        w.step(1);
        assert!(w.last_tax_income > 0);
        assert!(w.last_maintenance > 0);
        let forecast_net_10t = (w.last_tax_income - w.last_maintenance) * 10;
        assert!(forecast_net_10t > 0);
    }

    #[test]
    fn waste_backlog_accumulates_and_drains_with_garbage_facility() {
        let mut w = World::new(48, 24, 603);
        w.funds = 1_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(10);
        let peak_backlog = w.waste_backlog;
        assert!(
            peak_backlog > 0,
            "waste_backlog should accumulate with residents and no GarbageFacility"
        );

        // Build powered GarbageFacility adjacent to PowerPlant => drains backlog
        w.apply_command(Command::Build {
            x: 0,
            y: 12,
            w: 8,
            h: 8,
            floors: 1,
            kind: TileKind::GarbageFacility,
        })
        .unwrap();
        w.step(10);
        assert!(
            w.waste_backlog < peak_backlog,
            "expected waste_backlog ({}) < peak ({peak_backlog})",
            w.waste_backlog
        );
    }

    #[test]
    fn cumulative_pollution_accumulates_decays_and_park_absorbs() {
        let mut w = World::new(48, 48, 604);
        w.apply_command(Command::Build {
            x: 16,
            y: 16,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();

        systems::update_environment(&mut w);
        let p1 = w.pollution_at(20, 20);
        systems::update_environment(&mut w);
        let p2 = w.pollution_at(20, 20);
        systems::update_environment(&mut w);
        let p3 = w.pollution_at(20, 20);
        assert!(
            p1 > 0 && p2 > p1 && p3 > p2,
            "expected cumulative pollution growth: p1={p1}, p2={p2}, p3={p3}"
        );

        // Bulldoze ZoneI and compare natural decay vs Park absorption
        w.apply_command(Command::Bulldoze { x: 16, y: 16 }).unwrap();
        let mut w_park = World::from_json(&w.to_json().unwrap()).unwrap();
        w_park
            .apply_command(Command::Build {
                x: 16,
                y: 16,
                w: 8,
                h: 8,
                floors: 1,
                kind: TileKind::Park,
            })
            .unwrap();

        systems::update_environment(&mut w);
        systems::update_environment(&mut w_park);
        let p_decay = w.pollution_at(20, 20);
        let p_park = w_park.pollution_at(20, 20);
        assert!(p_decay < p3, "pollution should decay after removing ZoneI");
        assert!(
            p_park < p_decay,
            "Park should absorb pollution faster ({p_park} < {p_decay})"
        );
    }

    #[test]
    fn income_housing_cost_affordability_mechanics() {
        // Higher employment improves affordability at same land_value
        let inc_low_emp = systems::city_income_index(100, 20, 7);
        let inc_full_emp = systems::city_income_index(100, 100, 7);
        let aff_low_emp = systems::local_housing_affordability_with_income(inc_low_emp, 120);
        let aff_full_emp = systems::local_housing_affordability_with_income(inc_full_emp, 120);
        assert!(
            aff_full_emp > aff_low_emp,
            "higher employment should raise affordability ({aff_full_emp} > {aff_low_emp})"
        );

        // Higher land_value increases housing_cost and lowers affordability
        let cost_low_lv = systems::local_housing_cost(40);
        let cost_high_lv = systems::local_housing_cost(220);
        assert!(cost_high_lv > cost_low_lv);
        let aff_low_lv = systems::local_housing_affordability_with_income(inc_full_emp, 40);
        let aff_high_lv = systems::local_housing_affordability_with_income(inc_full_emp, 220);
        assert!(aff_high_lv < aff_low_lv);
    }

    #[test]
    fn save_load_v3_determinism_budget_waste_pollution_affordability() {
        let mut orig = World::new(48, 24, 605);
        orig.funds = 1_000_000;
        orig.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 26,
            y: 0,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();

        orig.step(10);
        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.waste_backlog, reloaded.waste_backlog);
        assert_eq!(orig.last_tax_income, reloaded.last_tax_income);
        assert_eq!(orig.last_maintenance, reloaded.last_maintenance);
        assert_eq!(orig.housing_affordability, reloaded.housing_affordability);
        assert_eq!(orig.coarse.pollution, reloaded.coarse.pollution);
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn partial_power_degradation_scales_output_proportionally() {
        let mut w = World::new(64, 32, 701);
        w.funds = 5_000_000;
        // 1 PowerPlant = 20,000 capacity + WaterPump + Water
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        // High-rise ZoneI (20x20, 15 floors): demand = 400*15*2 + 400*10*2 = 20,000;
        // Place two ZoneI buildings so Tier 3 demand (~30,000) exceeds 20,000 supply (~150% demand)
        w.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 16,
            h: 16,
            floors: 14,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 34,
            y: 0,
            w: 16,
            h: 16,
            floors: 14,
            kind: TileKind::ZoneI,
        })
        .unwrap();

        w.step(1);
        let z1 = &w.buildings[2];
        assert!(
            z1.power_ratio > 0 && z1.power_ratio < 100,
            "expected partial power_ratio in 1..99, got {}",
            z1.power_ratio
        );
        assert!(
            w.jobs_available > 0 && w.jobs_available < w.jobs,
            "expected partial jobs_available ({}) < full jobs ({})",
            w.jobs_available,
            w.jobs
        );
        assert!(w.last_tax_income > 0);
    }

    #[test]
    fn hospital_capacity_overload_and_second_hospital_recovery() {
        let mut w = World::new(64, 32, 702);
        w.funds = 5_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        // High-pop ZoneR cluster: two 10x10x6 buildings => 300 + 300 = 600 residents
        w.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 10,
            h: 10,
            floors: 6,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 28,
            y: 0,
            w: 10,
            h: 10,
            floors: 6,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        // 1 small Hospital (8x8x1 => 64 * 3 = 192 patient capacity < 600 residents)
        w.apply_command(Command::Build {
            x: 18,
            y: 10,
            w: 8,
            h: 8,
            floors: 1,
            kind: TileKind::Hospital,
        })
        .unwrap();

        w.step(1);
        let overloaded_cov = w.health_coverage;
        assert!(
            overloaded_cov > 0 && overloaded_cov < 100,
            "expected overloaded hospital health_coverage in 1..99, got {overloaded_cov}"
        );

        // Add a second larger Hospital (12x12x2 => 864 capacity)
        w.apply_command(Command::Build {
            x: 28,
            y: 10,
            w: 12,
            h: 12,
            floors: 2,
            kind: TileKind::Hospital,
        })
        .unwrap();
        w.step(1);
        assert!(
            w.health_coverage > overloaded_cov,
            "expected second hospital to raise health_coverage ({} > {overloaded_cov})",
            w.health_coverage
        );
    }

    #[test]
    fn disconnected_job_accessibility_requires_road_connection() {
        let mut w = World::new(64, 32, 703);
        w.funds = 2_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        // ZoneR and ZoneI powered & watered (contiguous) but NO road connecting them
        w.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 26,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();

        w.step(5);
        assert!(w.jobs_available > 0);
        assert_eq!(w.reachable_employed, 0);
        assert_eq!(w.employed, 0);
        assert_eq!(w.job_accessibility, 0);

        // Connect them with a Road along y=8..12
        w.apply_command(Command::Build {
            x: 18,
            y: 8,
            w: 16,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        w.step(5);
        assert!(w.reachable_employed > 0);
        assert!(w.employed > 0);
        assert!(w.job_accessibility > 0);
    }

    #[test]
    fn save_load_v3_determinism_utility_ratios_hospital_accessibility() {
        let mut orig = World::new(64, 32, 704);
        orig.funds = 2_000_000;
        orig.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 0,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 6,
            h: 2,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 0,
            w: 8,
            h: 8,
            floors: 3,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 26,
            y: 0,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 34,
            y: 0,
            w: 8,
            h: 8,
            floors: 1,
            kind: TileKind::Hospital,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 8,
            w: 16,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        orig.step(10);
        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.health_coverage, reloaded.health_coverage);
        assert_eq!(orig.job_accessibility, reloaded.job_accessibility);
        assert_eq!(orig.employed, reloaded.employed);
        for (a, b) in orig.buildings.iter().zip(reloaded.buildings.iter()) {
            assert_eq!(a.power_ratio, b.power_ratio);
            assert_eq!(a.water_ratio, b.water_ratio);
        }
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn storm_swell_and_localized_flooding_keeps_dry_chunks_inactive() {
        let mut w_dry = World::with_terrain(128, 128, 801);
        let mut w_storm = World::with_terrain(128, 128, 801);
        w_storm.rain_intensity = 4;

        w_dry.step(10);
        w_storm.step(10);

        let dry_water_sum: u64 = w_dry.tiles.iter().map(|t| t.water_depth as u64).sum();
        let storm_water_sum: u64 = w_storm.tiles.iter().map(|t| t.water_depth as u64).sum();
        assert!(
            storm_water_sum > dry_water_sum,
            "storm should swell river water ({storm_water_sum} > {dry_water_sum})"
        );

        let active_chunks = w_storm.active_hydro_chunks.iter().filter(|&&a| a).count();
        let total_chunks = w_storm.active_hydro_chunks.len();
        assert!(
            active_chunks < total_chunks,
            "heavy rain must not mark all {total_chunks} chunks active (got {active_chunks})"
        );
    }

    #[test]
    fn road_flood_threshold_drivable_below_and_blocked_at_threshold() {
        let mut w = World::new(64, 32, 802);
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 30,
            y: 4,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 10,
            w: 32,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        // Shallow surface water below FLOOD_ROAD_THRESHOLD (2 < 3): road stays drivable
        for y in 10..14 {
            let idx = w.index(18, y).unwrap();
            w.tiles[idx].water_depth = traffic::FLOOD_ROAD_THRESHOLD - 1;
        }
        w.tick = 5;
        traffic::update_traffic(&mut w);
        assert_eq!(w.commuters.len(), 1);
        assert!(w.avg_congestion > 0);

        // At FLOOD_ROAD_THRESHOLD (3): road is blocked and RouteCache is invalidated
        for y in 10..14 {
            let idx = w.index(18, y).unwrap();
            w.tiles[idx].water_depth = traffic::FLOOD_ROAD_THRESHOLD;
        }
        w.tick = 10;
        traffic::update_traffic(&mut w);
        assert!(
            w.commuters.is_empty(),
            "road at FLOOD_ROAD_THRESHOLD must block traffic"
        );
    }

    #[test]
    fn save_load_v3_determinism_under_rain_and_flooding() {
        let mut orig = World::with_terrain(64, 64, 803);
        orig.rain_intensity = 4;
        orig.set_wind(1, 0);
        orig.step(10);

        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.avg_congestion, reloaded.avg_congestion);
        for (a, b) in orig.tiles.iter().zip(reloaded.tiles.iter()) {
            assert_eq!(a.water_depth, b.water_depth);
        }
        for (a, b) in orig.buildings.iter().zip(reloaded.buildings.iter()) {
            assert_eq!(a.hydro_output, b.hydro_output);
        }
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn cross_country_powerline_and_substation_transmission() {
        let mut w = World::new(64, 32, 901);
        w.funds = 1_000_000;
        // Remote PowerPlant at (0, 4, 12x12) and distant ZoneR at (36, 4, 8x8) separated by empty land
        w.apply_command(Command::Build {
            x: 0,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 36,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(1);
        assert_eq!(w.buildings[1].power_ratio, 0);
        assert!(!w.buildings[1].powered);

        // Connect with PowerLine (12..28, y=8, 16x1) + Substation (28, 6, 4x4) — still 4 empty tiles from ZoneR!
        w.apply_command(Command::Build {
            x: 12,
            y: 8,
            w: 16,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 28,
            y: 6,
            w: 4,
            h: 4,
            floors: 1,
            kind: TileKind::Substation,
        })
        .unwrap();

        w.step(1);
        assert_eq!(w.buildings[1].power_ratio, 100);
        assert!(w.buildings[1].powered);
    }

    #[test]
    fn powerline_cut_invalidates_cache_and_drops_downstream_power() {
        let mut w = World::new(64, 32, 902);
        w.funds = 1_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 12,
            y: 8,
            w: 6,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 18,
            y: 8,
            w: 1,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 19,
            y: 8,
            w: 9,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 28,
            y: 6,
            w: 4,
            h: 4,
            floors: 1,
            kind: TileKind::Substation,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 36,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(1);
        assert!(w.buildings.iter().find(|b| b.kind == TileKind::Substation).unwrap().powered);
        assert!(w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap().powered);

        // Cut the middle PowerLine segment at (18, 8)
        let pv_before = w.power_version;
        w.apply_command(Command::Bulldoze { x: 18, y: 8 }).unwrap();
        assert!(w.power_version > pv_before, "cutting PowerLine must bump power_version");

        w.step(1);
        let sub = w.buildings.iter().find(|b| b.kind == TileKind::Substation).unwrap();
        let zr = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        assert_eq!(sub.power_ratio, 0);
        assert_eq!(zr.power_ratio, 0);
        assert!(!zr.powered);
    }

    #[test]
    fn save_load_v3_determinism_powerline_and_substation() {
        let mut orig = World::new(64, 32, 903);
        orig.funds = 1_000_000;
        orig.apply_command(Command::Build {
            x: 0,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 8,
            w: 16,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 28,
            y: 6,
            w: 4,
            h: 4,
            floors: 1,
            kind: TileKind::Substation,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 36,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        orig.step(5);
        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.buildings, reloaded.buildings);
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn off_road_water_pipe_transmission() {
        let mut w = World::new(64, 32, 1001);
        w.funds = 1_000_000;
        // River strip along x=0..4
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 32,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        // WaterPump at (5, 4, 6x6) — 1 tile back from river (within 2-tile margin!) + PowerPlant adjacent
        w.apply_command(Command::Build {
            x: 5,
            y: 4,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 5,
            y: 10,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        // Distant ZoneR at (32, 4, 8x8) separated by empty land (no roads)
        w.apply_command(Command::Build {
            x: 32,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(1);
        let zr_before = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        assert!(!zr_before.watered);
        assert_eq!(zr_before.water_ratio, 0);

        // Connect WaterPump (x=11) to ZoneR (x=32) with WaterPipe (21x1)
        w.apply_command(Command::Build {
            x: 11,
            y: 6,
            w: 21,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        w.step(1);
        let zr_after = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        assert!(zr_after.watered);
        assert_eq!(zr_after.water_ratio, 100);
    }

    #[test]
    fn water_pump_power_on_cache_invalidation() {
        let mut w = World::new(48, 24, 1002);
        w.funds = 1_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 24,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 10,
            y: 6,
            w: 10,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 20,
            y: 4,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        // Step 2 ticks without power so WaterGridCache is warm & dry
        w.step(2);
        assert!(!w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap().watered);

        // Now connect a PowerPlant to the WaterPump
        w.apply_command(Command::Build {
            x: 4,
            y: 10,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.step(1);
        let zr = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        assert!(zr.watered, "powering on WaterPump must invalidate WaterGridCache immediately");
        assert_eq!(zr.water_ratio, 100);
    }

    #[test]
    fn water_pipe_cut_invalidates_downstream_water() {
        let mut w = World::new(48, 24, 1003);
        w.funds = 1_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 24,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 10,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 10,
            y: 6,
            w: 5,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 15,
            y: 6,
            w: 1,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 16,
            y: 6,
            w: 6,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 22,
            y: 4,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(1);
        assert!(w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap().watered);

        let wv_before = w.water_version;
        w.apply_command(Command::Bulldoze { x: 15, y: 6 }).unwrap();
        assert!(w.water_version > wv_before);

        w.step(1);
        let zr = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        assert!(!zr.watered);
        assert_eq!(zr.water_ratio, 0);
    }

    #[test]
    fn save_load_v3_determinism_water_pipe() {
        let mut orig = World::new(48, 24, 1004);
        orig.funds = 1_000_000;
        orig.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 24,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 4,
            y: 10,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 10,
            y: 6,
            w: 12,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 22,
            y: 4,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        orig.step(5);
        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.buildings, reloaded.buildings);
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn seamless_line_pipe_overlap_and_road_crossing() {
        let mut w = World::new(64, 32, 1101);
        w.funds = 1_000_000;
        // River along x=0..4
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 32,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        // PowerPlant + WaterPump
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 16,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        // Vertical Road at x=20..24, y=0..28
        w.apply_command(Command::Build {
            x: 20,
            y: 0,
            w: 4,
            h: 28,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        // Initial PowerLine segment x=16..20, y=8
        w.apply_command(Command::Build {
            x: 16,
            y: 8,
            w: 4,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();

        // Drag PowerLine from x=16..30, y=8: overlaps 4 existing tiles + crosses 4 Road tiles + 6 new empty tiles = 10 new segments
        let funds_before = w.funds;
        w.apply_command(Command::Build {
            x: 16,
            y: 8,
            w: 14,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        assert_eq!(funds_before - w.funds, 10, "should only charge for 10 new PowerLine segments");
        assert_eq!(w.get_tile(21, 8).unwrap().kind, TileKind::Road);
        assert!(w.get_tile(21, 8).unwrap().has_power_line);

        // Drag WaterPipe from x=10..30, y=18 crossing the Road
        w.apply_command(Command::Build {
            x: 10,
            y: 18,
            w: 20,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        assert_eq!(w.get_tile(21, 18).unwrap().kind, TileKind::Road);
        assert!(w.get_tile(21, 18).unwrap().has_water_pipe);

        // ZoneR on the far side of the road at (30, 8, 6x12) touching both lines
        w.apply_command(Command::Build {
            x: 30,
            y: 8,
            w: 6,
            h: 12,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(1);
        let zr = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        assert!(zr.powered, "power should propagate across Road via has_power_line");
        assert!(zr.watered, "water should propagate across Road via has_water_pipe");
    }

    #[test]
    fn two_tile_utility_pickup_margin() {
        let mut w = World::new(64, 32, 1102);
        w.funds = 1_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 32,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 16,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        // Energized PowerLine & WaterPipe along y=10 and y=18 from x=16..26
        w.apply_command(Command::Build {
            x: 16,
            y: 10,
            w: 10,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 10,
            y: 18,
            w: 16,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();

        // Near ZoneR at x=27, y=10..20 (1 empty tile gap => 2 tiles away from x=25)
        w.apply_command(Command::Build {
            x: 27,
            y: 10,
            w: 6,
            h: 10,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        // Far ZoneR at x=38, y=10..20 (far beyond 2-tile margin)
        w.apply_command(Command::Build {
            x: 38,
            y: 10,
            w: 6,
            h: 10,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(1);
        let z_near = w.buildings.iter().find(|b| b.x == 27).unwrap();
        let z_far = w.buildings.iter().find(|b| b.x == 38).unwrap();
        assert!(z_near.powered && z_near.watered, "2-tile pickup should power & water near ZoneR");
        assert!(!z_far.powered && !z_far.watered, "far ZoneR beyond 2-tile margin must remain unpowered/unwatered");
    }

    #[test]
    fn curved_river_hydro_dam_placement_and_power() {
        let mut w = World::new(32, 32, 1103);
        w.funds = 1_000_000;
        // River strip y=10..14 (4 tiles wide) flowing x=0 (elev 3) -> x=31 (elev 0)
        for x in 0..32 {
            let elev = if x < 12 { 3 } else if x < 16 { 2 } else { 1 };
            for y in 0..32 {
                w.set_elevation(x, y, elev).unwrap();
            }
            for y in 10..14 {
                w.set_tile(
                    x,
                    y,
                    Tile {
                        kind: TileKind::Water,
                        elevation: elev,
                        water_depth: 12,
                        ..Tile::default()
                    },
                )
                .unwrap();
            }
        }

        // Place HydroDam 4x10 at (12, 7): spans 4 water rows (y=10..14) + 6 riverbank rows => 40% water (>= 35%)
        w.apply_command(Command::Build {
            x: 12,
            y: 7,
            w: 4,
            h: 10,
            floors: 1,
            kind: TileKind::HydroDam,
        })
        .unwrap();
        w.step(2);
        let dam = w.buildings.iter().find(|b| b.kind == TileKind::HydroDam).unwrap();
        assert!(dam.hydro_output > 0, "curved-river HydroDam should generate positive power");
    }

    #[test]
    fn auto_flatten_terrain_and_steep_cliff_rejection() {
        let mut w = World::new(32, 32, 1104);
        w.funds = 1_000_000;
        // Mild slope (diff = 3) at (4..10, 4..10)
        for y in 4..10 {
            for x in 4..10 {
                let elev = if x < 7 { 2 } else { 5 };
                w.set_elevation(x, y, elev).unwrap();
            }
        }
        let funds_before = w.funds;
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        let target = w.get_tile(4, 4).unwrap().elevation;
        for y in 4..10 {
            for x in 4..10 {
                assert_eq!(w.get_tile(x, y).unwrap().elevation, target);
            }
        }
        let base_cost = build_cost(TileKind::ZoneR, 6, 6, 1);
        assert!(
            funds_before - w.funds > base_cost,
            "funds deducted should include grading surcharge"
        );

        // Steep cliff (diff = 8 > MAX_AUTO_FLATTEN_DIFF = 6) at (16..22, 4..10) => rejected
        for y in 4..10 {
            for x in 16..22 {
                let elev = if x < 19 { 1 } else { 9 };
                w.set_elevation(x, y, elev).unwrap();
            }
        }
        let err = w
            .apply_command(Command::Build {
                x: 16,
                y: 4,
                w: 6,
                h: 6,
                floors: 1,
                kind: TileKind::ZoneR,
            })
            .unwrap_err();
        assert!(err.contains("Terrain too steep"), "unexpected error: {err}");
    }

    #[test]
    fn save_load_v3_determinism_crossings_flatten_hydro() {
        let mut orig = World::new(48, 32, 1105);
        orig.funds = 1_000_000;
        for y in 4..10 {
            for x in 20..26 {
                orig.set_elevation(x, y, if x < 23 { 2 } else { 4 }).unwrap();
            }
        }
        orig.apply_command(Command::Build {
            x: 0,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 14,
            y: 0,
            w: 4,
            h: 24,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 12,
            y: 6,
            w: 8,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 20,
            y: 4,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        orig.step(5);
        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }

    #[test]
    fn overlapping_powerline_waterpipe_and_road_shared_flags() {
        let mut w = World::new(64, 32, 1201);
        w.funds = 1_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 32,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 4,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 16,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        // Vertical Road at x=20..24
        w.apply_command(Command::Build {
            x: 20,
            y: 0,
            w: 4,
            h: 28,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();

        // Draw PowerLine AND WaterPipe directly on top of each other along y=16, x=10..30 crossing the Road!
        w.apply_command(Command::Build {
            x: 10,
            y: 16,
            w: 20,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 10,
            y: 16,
            w: 20,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();

        let shared_road = w.get_tile(21, 16).unwrap();
        assert_eq!(shared_road.kind, TileKind::Road);
        assert_ne!(shared_road.utility_flags & FLAG_POWER_LINE, 0);
        assert_ne!(shared_road.utility_flags & FLAG_WATER_PIPE, 0);

        let shared_corridor = w.get_tile(17, 16).unwrap();
        assert_ne!(shared_corridor.utility_flags & FLAG_POWER_LINE, 0);
        assert_ne!(shared_corridor.utility_flags & FLAG_WATER_PIPE, 0);

        // Place ZoneR at (30, 14, 6x6) receiving both power and water across the shared corridor
        w.apply_command(Command::Build {
            x: 30,
            y: 14,
            w: 6,
            h: 6,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();

        w.step(1);
        let zr = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        assert!(zr.powered, "power should propagate through shared utility_flags corridor");
        assert!(zr.watered, "water should propagate through shared utility_flags corridor");
    }

    #[test]
    fn bidirectional_zone_r_zone_i_hospital_metrics() {
        let mut w = World::new(64, 32, 1202);
        w.funds = 2_000_000;
        w.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 32,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 4,
            y: 12,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        // Horizontal Road + shared PowerLine along y=12 from x=10..50
        w.apply_command(Command::Build {
            x: 10,
            y: 12,
            w: 40,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        w.apply_command(Command::Build {
            x: 10,
            y: 12,
            w: 40,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        // ZoneR at y=3..11 (1 empty tile gap at y=11 from Road at y=12 => 2-tile road access!)
        w.apply_command(Command::Build {
            x: 18,
            y: 3,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        // ZoneI touching Road at y=4..12
        w.apply_command(Command::Build {
            x: 26,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        // Hospital touching Road at y=4..12
        w.apply_command(Command::Build {
            x: 34,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::Hospital,
        })
        .unwrap();

        w.step(30);
        let zr = w.buildings.iter().find(|b| b.kind == TileKind::ZoneR).unwrap();
        let zi = w.buildings.iter().find(|b| b.kind == TileKind::ZoneI).unwrap();
        let hosp = w.buildings.iter().find(|b| b.kind == TileKind::Hospital).unwrap();

        assert!(w.residents > 0);
        assert!(zr.health_coverage > 0, "ZoneR should have positive health_coverage");
        assert!(zr.employed > 0, "ZoneR (1 tile from road) should have employed > 0");
        assert!(
            zi.assigned_workers > 0 && zi.assigned_workers <= zi.jobs_available,
            "ZoneI assigned_workers ({}) should be in 1..={}",
            zi.assigned_workers,
            zi.jobs_available
        );
        assert!(hosp.covered_residents > 0, "Hospital should track covered_residents");
        assert!(hosp.service_quality > 0, "Hospital should track service_quality");
    }

    #[test]
    fn save_load_v3_determinism_utility_flags_and_bidirectional_metrics() {
        let mut orig = World::new(64, 32, 1203);
        orig.funds = 2_000_000;
        orig.apply_command(Command::Build {
            x: 0,
            y: 0,
            w: 4,
            h: 32,
            floors: 1,
            kind: TileKind::Water,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 4,
            y: 0,
            w: 12,
            h: 12,
            floors: 1,
            kind: TileKind::PowerPlant,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 4,
            y: 12,
            w: 6,
            h: 6,
            floors: 1,
            kind: TileKind::WaterPump,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 10,
            y: 12,
            w: 40,
            h: 4,
            floors: 1,
            kind: TileKind::Road,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 10,
            y: 12,
            w: 24,
            h: 1,
            floors: 1,
            kind: TileKind::PowerLine,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 10,
            y: 12,
            w: 24,
            h: 1,
            floors: 1,
            kind: TileKind::WaterPipe,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 18,
            y: 3,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneR,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 26,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::ZoneI,
        })
        .unwrap();
        orig.apply_command(Command::Build {
            x: 34,
            y: 4,
            w: 8,
            h: 8,
            floors: 2,
            kind: TileKind::Hospital,
        })
        .unwrap();

        orig.step(10);
        let saved = orig.to_json().unwrap();
        assert!(saved.contains("\"version\":3"));
        let mut reloaded = World::from_json(&saved).unwrap();

        orig.step(30);
        reloaded.step(30);

        assert_eq!(orig.buildings, reloaded.buildings);
        assert_eq!(orig.to_json().unwrap(), reloaded.to_json().unwrap());
    }
}
