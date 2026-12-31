use sim_core::{Command, TileKind, World};

struct ScenarioResult {
    world: World,
    max_road_traffic: u8,
    basin_rained: bool,
    plant_failure: Option<String>,
    zone_r_stayed_unburned: bool,
}

fn run_scenario(seed: u64) -> ScenarioResult {
    let mut w = World::new(32, 32, seed);
    w.funds = 10_000;

    // Terrain: x=0..=1 Water (elev 0), x=2..=15 basin (elev 1), x=16..=31 ridge (elev 3)
    for y in 0..32 {
        for x in 0..32 {
            if x <= 1 {
                w.apply_command(Command::Build { x, y, kind: TileKind::Water }).unwrap();
                w.set_elevation(x, y, 0).unwrap();
            } else if x <= 15 {
                w.set_elevation(x, y, 1).unwrap();
            } else {
                w.set_elevation(x, y, 3).unwrap();
            }
        }
    }

    // PowerPlant 1 on ridge edge (16,3) -> PowerLine (15..=2,3) + (2,4) -> WaterPump (2,5)
    w.apply_command(Command::Build { x: 16, y: 3, kind: TileKind::PowerPlant }).unwrap();
    for x in 2..=15 {
        w.apply_command(Command::Build { x, y: 3, kind: TileKind::PowerLine }).unwrap();
    }
    w.apply_command(Command::Build { x: 2, y: 4, kind: TileKind::PowerLine }).unwrap();
    w.apply_command(Command::Build { x: 2, y: 5, kind: TileKind::WaterPump }).unwrap();

    // Road connecting WaterPump (2,5) -> (2..=11,6)
    for x in 2..=11 {
        w.apply_command(Command::Build { x, y: 6, kind: TileKind::Road }).unwrap();
    }

    // PowerPlant 2 on ridge edge (16,8) -> PowerLine (15..=4,8) feeding zones at y=7
    w.apply_command(Command::Build { x: 16, y: 8, kind: TileKind::PowerPlant }).unwrap();
    for x in 4..=15 {
        w.apply_command(Command::Build { x, y: 8, kind: TileKind::PowerLine }).unwrap();
    }
    // Stormwater drainage parks at base of ridge
    for &(px, py) in &[
        (15, 2), (15, 4), (14, 2), (14, 4),
        (15, 7), (15, 9), (14, 7), (14, 9),
    ] {
        w.apply_command(Command::Build { x: px, y: py, kind: TileKind::Park }).unwrap();
    }

    // ZoneR at x=5..=6, y=7
    for x in 5..=6 {
        w.apply_command(Command::Build { x, y: 7, kind: TileKind::ZoneR }).unwrap();
    }
    // Park buffer strip at x=7, y=7 (plus y=4, y=9) separating ZoneR from ZoneC/ZoneI
    w.apply_command(Command::Build { x: 7, y: 7, kind: TileKind::Park }).unwrap();
    w.apply_command(Command::Build { x: 7, y: 4, kind: TileKind::Park }).unwrap();
    w.apply_command(Command::Build { x: 7, y: 9, kind: TileKind::Park }).unwrap();

    // ZoneC at x=8..=9, y=7; ZoneI (downwind) at x=10..=11, y=7
    for x in 8..=9 {
        w.apply_command(Command::Build { x, y: 7, kind: TileKind::ZoneC }).unwrap();
    }
    for x in 10..=11 {
        w.apply_command(Command::Build { x, y: 7, kind: TileKind::ZoneI }).unwrap();
    }

    let mut max_road_traffic = 0u8;
    let mut basin_rained = false;
    let mut plant_failure: Option<String> = None;
    let mut zone_r_stayed_unburned = true;

    let mut step_and_track = |w: &mut World, ticks: u32, check_rain: bool| {
        for _ in 0..ticks {
            w.step(1);
            for x in 2..=11 {
                max_road_traffic = max_road_traffic.max(w.get_tile(x, 6).unwrap().traffic);
            }
            if check_rain && w.get_tile(4, 6).unwrap().water_depth > 0 {
                basin_rained = true;
            }
            let p1 = w.get_tile(16, 3).unwrap();
            let p2 = w.get_tile(16, 8).unwrap();
            if plant_failure.is_none()
                && (p1.water_depth >= 15 || !p1.powered || p2.water_depth >= 15 || !p2.powered)
            {
                plant_failure = Some(format!(
                    "tick={} p1=(d={},p={},f={}) p2=(d={},p={},f={})",
                    w.tick, p1.water_depth, p1.powered, p1.fire_intensity, p2.water_depth, p2.powered, p2.fire_intensity
                ));
            }
            for x in 5..=6 {
                if w.get_tile(x, 7).unwrap().fire_intensity > 0 {
                    zone_r_stayed_unburned = false;
                }
            }
        }
    };

    // Phase A (ticks 1..=300): calm weather, wind (1, 0)
    w.rain_intensity = 0;
    w.set_wind(1, 0);
    step_and_track(&mut w, 300, false);

    // Phase B (ticks 301..=315): rain_intensity = 3 (saturates soil and floods basin)
    w.rain_intensity = 3;
    w.set_wind(1, 0);
    step_and_track(&mut w, 15, true);

    // Phase C (ticks 316..=465): dry, ignite one ZoneI tile at intensity 60
    w.rain_intensity = 0;
    w.ignite(10, 7, 60).unwrap();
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

    let total_density: u32 = w.tiles.iter().map(|t| t.density as u32).sum();
    assert!(total_density > 0, "expected total zone density > 0");
    assert!(res_a.max_road_traffic > 0, "expected road traffic > 0");
    assert!(res_a.basin_rained, "expected rain accumulation in low basin");
    assert!(
        res_a.plant_failure.is_none(),
        "expected ridge PowerPlants to stay dry and powered: {:?}",
        res_a.plant_failure
    );
    assert!(
        res_a.zone_r_stayed_unburned,
        "expected ZoneR behind Park firebreak to stay unburned"
    );

    for t in &w.tiles {
        if matches!(t.kind, TileKind::Park | TileKind::Water) {
            assert_eq!(t.fire_intensity, 0);
        }
    }

    // Determinism check
    let res_b = run_scenario(42);
    let wb = &res_b.world;
    assert_eq!(w.funds, wb.funds);
    assert_eq!(
        total_density,
        wb.tiles.iter().map(|t| t.density as u32).sum::<u32>()
    );
    for (ta, tb) in w.tiles.iter().zip(wb.tiles.iter()) {
        assert_eq!(ta.water_depth, tb.water_depth);
        assert_eq!(ta.voltage, tb.voltage);
        assert_eq!(ta.water_pressure, tb.water_pressure);
        assert_eq!(ta.pollution, tb.pollution);
        assert_eq!(ta.land_value, tb.land_value);
    }
}
