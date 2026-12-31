use std::cmp::Ordering;
use std::collections::BinaryHeap;

use serde::{Deserialize, Serialize};

use crate::tile::TileKind;
use crate::world::World;

pub const TRAFFIC_INTERVAL: u64 = 5;
pub const CONGESTION_THRESHOLD: u8 = 10;
pub const ROAD_CAPACITY: u32 = 20;
pub const AVENUE_CAPACITY: u32 = 50;
pub const HIGHWAY_CAPACITY: u32 = 100;
pub const BRIDGE_CAPACITY: u32 = 30;
pub const BASE_COST_ROAD: u32 = 10;
pub const BASE_COST_AVENUE: u32 = 8;
pub const BASE_COST_HIGHWAY: u32 = 6;
pub const BASE_COST_BRIDGE: u32 = 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commuter {
    pub home: (usize, usize),
    pub work: (usize, usize),
    pub path: Vec<(usize, usize)>,
    pub delay: u8,
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct Node {
    f: u32,
    g: u32,
    x: usize,
    y: usize,
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| other.g.cmp(&self.g))
            .then_with(|| other.y.cmp(&self.y))
            .then_with(|| other.x.cmp(&self.x))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn is_passable_road(tile: &crate::tile::Tile) -> bool {
    match tile.kind {
        TileKind::Road | TileKind::Avenue | TileKind::Highway => tile.water_depth < 15,
        TileKind::Bridge => tile.water_depth < 30,
        _ => false,
    }
}

fn road_step_cost(tile: &crate::tile::Tile) -> u32 {
    let base = match tile.kind {
        TileKind::Highway => BASE_COST_HIGHWAY,
        TileKind::Avenue => BASE_COST_AVENUE,
        TileKind::Bridge => BASE_COST_BRIDGE,
        _ => BASE_COST_ROAD,
    };
    let penalty = if tile.congestion > 50 {
        ((tile.congestion as u32) - 50) / 5
    } else {
        0
    };
    let flood_threshold = if tile.kind == TileKind::Bridge {
        20
    } else {
        crate::hydrology::ROAD_SLOW_THRESHOLD
    };
    let flood_penalty = if tile.water_depth >= flood_threshold {
        crate::hydrology::ROAD_FLOOD_PENALTY
    } else {
        0
    };
    base + penalty + flood_penalty
}

fn road_neighbors(world: &World, x: usize, y: usize) -> Vec<(usize, usize)> {
    let (w, h) = (world.width, world.height);
    [
        (x.wrapping_sub(1), y),
        (x + 1, y),
        (x, y.wrapping_sub(1)),
        (x, y + 1),
    ]
    .into_iter()
    .filter(|&(nx, ny)| nx < w && ny < h && is_passable_road(&world.tiles[ny * w + nx]))
    .collect()
}

fn building_road_access(
    world: &World,
    bx: usize,
    by: usize,
    bw: usize,
    bh: usize,
) -> Vec<(usize, usize)> {
    let (w, h) = (world.width, world.height);
    let mut out = Vec::new();
    for dx in 0..bw {
        let x = bx + dx;
        if by > 0 && is_passable_road(&world.tiles[(by - 1) * w + x]) {
            out.push((x, by - 1));
        }
        if by + bh < h && is_passable_road(&world.tiles[(by + bh) * w + x]) {
            out.push((x, by + bh));
        }
    }
    for dy in 0..bh {
        let y = by + dy;
        if bx > 0 && is_passable_road(&world.tiles[y * w + (bx - 1)]) {
            out.push((bx - 1, y));
        }
        if bx + bw < w && is_passable_road(&world.tiles[y * w + (bx + bw)]) {
            out.push((bx + bw, y));
        }
    }
    out
}

fn manhattan(a: (usize, usize), b: (usize, usize)) -> u32 {
    (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as u32
}

pub fn find_road_path(
    world: &World,
    start: (usize, usize),
    goal: (usize, usize),
) -> Option<Vec<(usize, usize)>> {
    let (w, h) = (world.width, world.height);
    let mut starts = road_neighbors(world, start.0, start.1);
    if world
        .get_tile(start.0, start.1)
        .is_some_and(is_passable_road)
    {
        starts.push(start);
    }
    let mut goals = road_neighbors(world, goal.0, goal.1);
    if world.get_tile(goal.0, goal.1).is_some_and(is_passable_road) {
        goals.push(goal);
    }
    if starts.is_empty() || goals.is_empty() {
        return None;
    }

    let mut is_goal = vec![false; w * h];
    for &(gx, gy) in &goals {
        is_goal[gy * w + gx] = true;
    }

    let heuristic = |x: usize, y: usize| -> u32 {
        goals
            .iter()
            .map(|&g| manhattan((x, y), g) * BASE_COST_HIGHWAY)
            .min()
            .unwrap_or(0)
    };

    let mut g_score = vec![u32::MAX; w * h];
    let mut came_from: Vec<Option<(usize, usize)>> = vec![None; w * h];
    let mut open = BinaryHeap::new();

    for &(sx, sy) in &starts {
        let idx = sy * w + sx;
        let cost = road_step_cost(&world.tiles[idx]);
        if cost < g_score[idx] {
            g_score[idx] = cost;
            open.push(Node {
                f: cost + heuristic(sx, sy),
                g: cost,
                x: sx,
                y: sy,
            });
        }
    }

    while let Some(Node { g, x, y, .. }) = open.pop() {
        let idx = y * w + x;
        if g > g_score[idx] {
            continue;
        }
        if is_goal[idx] {
            let mut path = vec![(x, y)];
            let mut cur = idx;
            while let Some((px, py)) = came_from[cur] {
                path.push((px, py));
                cur = py * w + px;
            }
            path.reverse();
            return Some(path);
        }

        for (nx, ny) in road_neighbors(world, x, y) {
            let ni = ny * w + nx;
            let step_cost = road_step_cost(&world.tiles[ni]);
            let ng = g.saturating_add(step_cost);
            if ng < g_score[ni] {
                g_score[ni] = ng;
                came_from[ni] = Some((x, y));
                open.push(Node {
                    f: ng.saturating_add(heuristic(nx, ny)),
                    g: ng,
                    x: nx,
                    y: ny,
                });
            }
        }
    }

    None
}

fn find_road_path_sets_stamped(
    world: &mut World,
    starts: &[(usize, usize)],
    goals: &[(usize, usize)],
) -> Option<Vec<(usize, usize)>> {
    let (w, h) = (world.width, world.height);
    let n = w * h;
    if starts.is_empty() || goals.is_empty() {
        return None;
    }

    world.scratch.astar_stamp = world.scratch.astar_stamp.wrapping_add(1);
    if world.scratch.astar_stamp == 0 {
        world.scratch.astar_seen.fill(0);
        world.scratch.astar_is_goal.fill(0);
        world.scratch.astar_stamp = 1;
    }
    let stamp = world.scratch.astar_stamp;

    if world.scratch.astar_seen.len() < n {
        world.scratch.astar_seen.resize(n, 0);
        world.scratch.astar_g.resize(n, u32::MAX);
        world.scratch.astar_came_from.resize(n, None);
        world.scratch.astar_is_goal.resize(n, 0);
    }

    for &(gx, gy) in goals {
        world.scratch.astar_is_goal[gy * w + gx] = stamp;
    }

    let heuristic = |x: usize, y: usize| -> u32 {
        goals
            .iter()
            .map(|&g| manhattan((x, y), g) * BASE_COST_HIGHWAY)
            .min()
            .unwrap_or(0)
    };

    let mut open = BinaryHeap::new();
    for &(sx, sy) in starts {
        let idx = sy * w + sx;
        let cost = road_step_cost(&world.tiles[idx]);
        let prev_g = if world.scratch.astar_seen[idx] == stamp {
            world.scratch.astar_g[idx]
        } else {
            u32::MAX
        };
        if cost < prev_g {
            world.scratch.astar_seen[idx] = stamp;
            world.scratch.astar_g[idx] = cost;
            world.scratch.astar_came_from[idx] = None;
            open.push(Node {
                f: cost + heuristic(sx, sy),
                g: cost,
                x: sx,
                y: sy,
            });
        }
    }

    while let Some(Node { g, x, y, .. }) = open.pop() {
        let idx = y * w + x;
        if world.scratch.astar_seen[idx] == stamp && g > world.scratch.astar_g[idx] {
            continue;
        }
        if world.scratch.astar_is_goal[idx] == stamp {
            let mut path = vec![(x, y)];
            let mut cur = idx;
            while let Some((px, py)) = world.scratch.astar_came_from[cur] {
                path.push((px, py));
                cur = py * w + px;
            }
            path.reverse();
            return Some(path);
        }

        for (nx, ny) in [
            (x.wrapping_sub(1), y),
            (x + 1, y),
            (x, y.wrapping_sub(1)),
            (x, y + 1),
        ] {
            if nx >= w || ny >= h {
                continue;
            }
            let ni = ny * w + nx;
            if !is_passable_road(&world.tiles[ni]) {
                continue;
            }
            let step_cost = road_step_cost(&world.tiles[ni]);
            let ng = g.saturating_add(step_cost);
            let prev_g = if world.scratch.astar_seen[ni] == stamp {
                world.scratch.astar_g[ni]
            } else {
                u32::MAX
            };
            if ng < prev_g {
                world.scratch.astar_seen[ni] = stamp;
                world.scratch.astar_g[ni] = ng;
                world.scratch.astar_came_from[ni] = Some((x, y));
                open.push(Node {
                    f: ng.saturating_add(heuristic(nx, ny)),
                    g: ng,
                    x: nx,
                    y: ny,
                });
            }
        }
    }

    None
}

pub fn update_traffic(world: &mut World) {
    if world.tick == 0 || world.tick % TRAFFIC_INTERVAL != 0 {
        return;
    }

    let (w, _h) = (world.width, world.height);
    for tile in &mut world.tiles {
        tile.traffic = 0;
    }
    world.commuters.clear();

    let homes: Vec<((usize, usize), u8, Vec<(usize, usize)>)> = world
        .buildings
        .iter()
        .filter(|b| b.kind == TileKind::ZoneR && b.floors > 0)
        .filter_map(|b| {
            let access = building_road_access(world, b.x, b.y, b.w as usize, b.h as usize);
            (!access.is_empty()).then_some(((b.x, b.y), b.floors.clamp(1, 10), access))
        })
        .collect();

    let workplaces: Vec<((usize, usize), Vec<(usize, usize)>)> = world
        .buildings
        .iter()
        .filter(|b| matches!(b.kind, TileKind::ZoneC | TileKind::ZoneI))
        .filter_map(|b| {
            let access = building_road_access(world, b.x, b.y, b.w as usize, b.h as usize);
            (!access.is_empty()).then_some(((b.x, b.y), access))
        })
        .collect();

    if homes.is_empty() || workplaces.is_empty() {
        for tile in &mut world.tiles {
            tile.congestion = 0;
        }
        world.avg_congestion = 0;
        return;
    }

    for (home_pos, commuter_count, starts) in homes {
        let mut order: Vec<usize> = (0..workplaces.len()).collect();
        order.sort_by_key(|&i| {
            let wp = workplaces[i].0;
            (manhattan(home_pos, wp), wp.1, wp.0)
        });

        let mut found = None;
        for wi in order {
            let (work_pos, ref goals) = workplaces[wi];
            if let Some(p) = find_road_path_sets_stamped(world, &starts, goals) {
                found = Some((work_pos, p));
                break;
            }
        }
        let Some((work, path)) = found else {
            continue;
        };

        for _ in 0..commuter_count {
            for &(px, py) in &path {
                let idx = py * w + px;
                world.tiles[idx].traffic = world.tiles[idx].traffic.saturating_add(1);
            }
            world.commuters.push(Commuter {
                home: home_pos,
                work,
                path: path.clone(),
                delay: 0,
            });
        }
    }

    for commuter in &mut world.commuters {
        let mut delay: u8 = 0;
        for &(px, py) in &commuter.path {
            if world.tiles[py * w + px].traffic > CONGESTION_THRESHOLD {
                delay = delay.saturating_add(1);
            }
        }
        commuter.delay = delay;
    }

    let mut cong_sum: u32 = 0;
    let mut active_roads: u32 = 0;
    for tile in &mut world.tiles {
        match tile.kind {
            TileKind::Road | TileKind::Avenue | TileKind::Highway | TileKind::Bridge => {
                let cap = match tile.kind {
                    TileKind::Highway => HIGHWAY_CAPACITY,
                    TileKind::Avenue => AVENUE_CAPACITY,
                    TileKind::Bridge => BRIDGE_CAPACITY,
                    _ => ROAD_CAPACITY,
                };
                tile.congestion = (((tile.traffic as u32) * 100) / cap).min(200) as u8;
                if tile.traffic > 0 {
                    cong_sum += tile.congestion as u32;
                    active_roads += 1;
                }
            }
            _ => {
                tile.congestion = 0;
            }
        }
    }
    world.avg_congestion = if active_roads == 0 {
        0
    } else {
        (cong_sum / active_roads) as u8
    };
}
