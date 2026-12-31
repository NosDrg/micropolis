use sim_core::{Command, TileKind, World};

struct ScenarioResult {
    world: World,
    max_road_traffic: u8,
    basin_rained: bool,
    plant_failure: Option<String>,
    zone_r_stayed_unburned: bool,
}

fn run_scenario(seed: u64) -> ScenarioResult {
    let mut w = World::new(64, 64, seed);
    w.funds = 100_000;

    // Terrain: x=0..=3 Water (elev 0), x=4..=47 basin (elev 1), x=48..=63 ridge (elev 3)
    w.apply_command(Command::Build {
        x: 0,
        y: 0,
        w: 4,
        h: 64,
        floors: 1,
        kind: TileKind::Water,
    })
    .unwrap();
    for y in 0..64 {
        for x in 0..64 {
            if x <= 3 {
                w.set_elevation(x, y, 0).unwrap();
            } else if x <= 47 {
                w.set_elevation(x, y, 1).unwrap();
            } else {
                let dist = (x as isize - 54).abs() as u8;
                w.set_elevation(x, y, 5u8.saturating_sub(dist / 2)).unwrap();
            }
        }
    }

    // PowerPlant on ridge (48, 8, 12x12) -> PowerLine (10..=47, 10) -> WaterPump (4, 8, 6x6)
    w.apply_command(Command::Build {
        x: 48,
        y: 8,
        w: 12,
        h: 12,
        floors: 1,
        kind: TileKind::PowerPlant,
    })
    .unwrap();
    w.apply_command(Command::Build {
        x: 10,
        y: 10,
        w: 38,
        h: 1,
        floors: 1,
        kind: TileKind::PowerLine,
    })
    .unwrap();
    w.apply_command(Command::Build {
        x: 4,
        y: 8,
        w: 6,
        h: 6,
        floors: 1,
        kind: TileKind::WaterPump,
    })
    .unwrap();

    // Road connecting WaterPump (4, 14..=17, 40x4)
    w.apply_command(Command::Build {
        x: 4,
        y: 14,
        w: 40,
        h: 4,
        floors: 1,
        kind: TileKind::Road,
    })
    .unwrap();

    // PowerLine down to zones at y=18
    w.apply_command(Command::Build {
        x: 10,
        y: 11,
        w: 1,
        h: 3,
        floors: 1,
        kind: TileKind::PowerLine,
    })
    .unwrap();

    // ZoneR (8, 18, 8x8, 3 floors)
    w.apply_command(Command::Build {
        x: 8,
        y: 18,
        w: 8,
        h: 8,
        floors: 3,
        kind: TileKind::ZoneR,
    })
    .unwrap();

    // Park buffer strip (16, 18, 4x8)
    w.apply_command(Command::Build {
        x: 16,
        y: 18,
        w: 4,
        h: 8,
        floors: 1,
        kind: TileKind::Park,
    })
    .unwrap();

    // ZoneC (20, 18, 8x8, 2 floors) & ZoneI (28, 18, 8x8, 2 floors)
    w.apply_command(Command::Build {
        x: 20,
        y: 18,
        w: 8,
        h: 8,
        floors: 2,
        kind: TileKind::ZoneC,
    })
    .unwrap();
    w.apply_command(Command::Build {
        x: 28,
        y: 18,
        w: 8,
        h: 8,
        floors: 2,
        kind: TileKind::ZoneI,
    })
    .unwrap();

    // PowerLine connecting ridge plant to ZoneI/ZoneC/ZoneR
    w.apply_command(Command::Build {
        x: 36,
        y: 19,
        w: 12,
        h: 1,
        floors: 1,
        kind: TileKind::PowerLine,
    })
    .unwrap();
    w.apply_command(Command::Build {
        x: 16,
        y: 26,
        w: 6,
        h: 1,
        floors: 1,
        kind: TileKind::PowerLine,
    })
    .unwrap();
    w.apply_command(Command::Build {
        x: 15,
        y: 26,
        w: 1,
        h: 1,
        floors: 1,
        kind: TileKind::PowerLine,
    })
    .unwrap();

    let mut max_road_traffic = 0u8;
    let mut basin_rained = false;
    let mut plant_failure: Option<String> = None;
    let mut zone_r_stayed_unburned = true;

    let mut step_and_track = |w: &mut World, ticks: u32, check_rain: bool| {
        for _ in 0..ticks {
            w.step(1);
            for x in 4..44 {
                max_road_traffic = max_road_traffic.max(w.get_tile(x, 17).unwrap().traffic);
            }
            if check_rain && w.get_tile(10, 15).unwrap().water_depth > 0 {
                basin_rained = true;
            }
            let p1 = w.get_tile(48, 8).unwrap();
            if plant_failure.is_none() && (p1.water_depth >= 15 || !p1.powered) {
                plant_failure = Some(format!(
                    "tick={} p1=(d={},p={},f={})",
                    w.tick, p1.water_depth, p1.powered, p1.fire_intensity
                ));
            }
            for x in 8..16 {
                if w.get_tile(x, 18).unwrap().fire_intensity > 0 {
                    zone_r_stayed_unburned = false;
                }
            }
        }
    };

    // Phase A (ticks 1..=300): calm weather, wind (1, 0)
    w.rain_intensity = 0;
    w.set_wind(1, 0);
    step_and_track(&mut w, 300, false);

    // Phase B (ticks 301..=315): rain
    w.rain_intensity = 1;
    w.set_wind(1, 0);
    step_and_track(&mut w, 15, true);

    // Phase C (ticks 316..=465): dry, ignite ZoneI
    w.rain_intensity = 0;
    w.ignite(28, 18, 60).unwrap();
    step_and_track(&mut w, 150, false);

    // Phase D (ticks 466..=1000): steady-state recovery
    step_and_track(&mut w, 535, false);

    ScenarioResult {
        world: w,
        max_road_traffic,
        basin_rained,
        plant_failure,
        zone_r_stayed_unburned,
    }
}

#[test]
fn stress_test_1000_ticks_stability_and_budget() {
    let res_a = run_scenario(42);
    let w = &res_a.world;

    assert_eq!(w.tick, 1000);
    assert!(w.funds > 0, "expected positive funds, got {}", w.funds);
    assert!(w.residents > 0, "expected residents > 0");
    assert!(res_a.max_road_traffic > 0, "expected road traffic > 0");
    assert!(res_a.basin_rained, "expected rain accumulation in low basin");
    assert!(
        res_a.plant_failure.is_none(),
        "expected ridge PowerPlant to stay dry and powered: {:?}",
        res_a.plant_failure
    );
    assert!(
        res_a.zone_r_stayed_unburned,
        "expected ZoneR behind Park firebreak to stay unburned"
    );

    // Determinism check
    let res_b = run_scenario(42);
    let wb = &res_b.world;
    assert_eq!(w.funds, wb.funds);
    assert_eq!(w.residents, wb.residents);
    for (ta, tb) in w.tiles.iter().zip(wb.tiles.iter()) {
        assert_eq!(ta.water_depth, tb.water_depth);
        assert_eq!(ta.voltage, tb.voltage);
        assert_eq!(ta.water_pressure, tb.water_pressure);
    }
    assert_eq!(w.coarse.pollution, wb.coarse.pollution);
    assert_eq!(w.coarse.land_value, wb.coarse.land_value);
}
