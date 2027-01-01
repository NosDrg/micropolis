use std::cmp::Ordering;
use std::collections::{BTreeMap, BinaryHeap};

use serde::{Deserialize, Serialize};

use crate::tile::TileKind;
use crate::world::World;

pub const TRAFFIC_INTERVAL: u64 = 5;
pub const CONGESTION_THRESHOLD: u8 = 10;
pub const ROAD_CAPACITY: u32 = 20;
pub const BRIDGE_CAPACITY: u32 = 30;
pub const AVENUE_CAPACITY: u32 = 50;
pub const HIGHWAY_CAPACITY: u32 = 100;
pub const BASE_COST_ROAD: u32 = 10;
pub const BASE_COST_BRIDGE: u32 = 10;
pub const BASE_COST_AVENUE: u32 = 8;
pub const BASE_COST_HIGHWAY: u32 = 6;
pub const ROUTE_CACHE_TTL: u64 = 20;
pub const ROUTE_REROUTE_CONGESTION: u8 = 120;
pub const FLOOD_ROAD_THRESHOLD: u16 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Commuter {
    pub home: (usize, usize),
    pub work: (usize, usize),
    pub path: Vec<(usize, usize)>,
    pub delay: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CachedRoute {
    pub dst_building_id: u32,
    pub road_version: u64,
    pub computed_tick: u64,
    pub path: Vec<usize>,
}

#[derive(Copy, Clone, Eq, PartialEq)]
struct Node {
    f: u32,
    g: u32,
    idx: usize,
}

impl Ord for Node {
    fn cmp(&self, other: &Self) -> Ordering {
        other
            .f
            .cmp(&self.f)
            .then_with(|| other.g.cmp(&self.g))
            .then_with(|| other.idx.cmp(&self.idx))
    }
}

impl PartialOrd for Node {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

fn is_passable_road(tile: &crate::tile::Tile) -> bool {
    match tile.kind {
        TileKind::Road | TileKind::Avenue | TileKind::Highway => {
            tile.water_depth < FLOOD_ROAD_THRESHOLD
        }
        TileKind::Bridge => tile.water_depth < 30,
        _ => false,
    }
}

fn road_capacity(kind: TileKind) -> u32 {
    match kind {
        TileKind::Highway => HIGHWAY_CAPACITY,
        TileKind::Avenue => AVENUE_CAPACITY,
        TileKind::Bridge => BRIDGE_CAPACITY,
        _ => ROAD_CAPACITY,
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

fn manhattan(a: (usize, usize), b: (usize, usize)) -> u32 {
    (a.0.abs_diff(b.0) + a.1.abs_diff(b.1)) as u32
}

/// Deterministically pick the first drivable road tile within a 2-tile margin of a building
/// (ring 1 direct perimeter first, then ring 2 — matching the 2-tile power/water pickup margin).
fn building_entry_tile(
    world: &World,
    bx: usize,
    by: usize,
    bw: usize,
    bh: usize,
) -> Option<usize> {
    let (w, h) = (world.width, world.height);
    for margin in 1usize..=2 {
        if by >= margin {
            let y = by - margin;
            let x0 = bx.saturating_sub(margin - 1);
            let x1 = (bx + bw + (margin - 1)).min(w);
            for x in x0..x1 {
                let idx = y * w + x;
                if is_passable_road(&world.tiles[idx]) {
                    return Some(idx);
                }
            }
        }
        if by + bh + (margin - 1) < h {
            let y = by + bh + (margin - 1);
            let x0 = bx.saturating_sub(margin - 1);
            let x1 = (bx + bw + (margin - 1)).min(w);
            for x in x0..x1 {
                let idx = y * w + x;
                if is_passable_road(&world.tiles[idx]) {
                    return Some(idx);
                }
            }
        }
        if bx >= margin {
            let x = bx - margin;
            let y0 = by.saturating_sub(margin - 1);
            let y1 = (by + bh + (margin - 1)).min(h);
            for y in y0..y1 {
                let idx = y * w + x;
                if is_passable_road(&world.tiles[idx]) {
                    return Some(idx);
                }
            }
        }
        if bx + bw + (margin - 1) < w {
            let x = bx + bw + (margin - 1);
            let y0 = by.saturating_sub(margin - 1);
            let y1 = (by + bh + (margin - 1)).min(h);
            for y in y0..y1 {
                let idx = y * w + x;
                if is_passable_road(&world.tiles[idx]) {
                    return Some(idx);
                }
            }
        }
    }
    None
}

pub fn building_has_road_access(world: &World, b: &crate::building::Building) -> bool {
    building_entry_tile(world, b.x, b.y, b.w as usize, b.h as usize).is_some()
}

fn find_road_path_idx_stamped(
    world: &mut World,
    start_idx: usize,
    goal_idx: usize,
) -> Option<Vec<usize>> {
    let (w, h) = (world.width, world.height);
    let n = w * h;
    if !is_passable_road(&world.tiles[start_idx]) || !is_passable_road(&world.tiles[goal_idx]) {
        return None;
    }

    world.scratch.astar_stamp = world.scratch.astar_stamp.wrapping_add(1);
    if world.scratch.astar_stamp == 0 {
        world.scratch.astar_seen.fill(0);
        world.scratch.astar_stamp = 1;
    }
    let stamp = world.scratch.astar_stamp;

    if world.scratch.astar_seen.len() < n {
        world.scratch.astar_seen.resize(n, 0);
        world.scratch.astar_g.resize(n, u32::MAX);
        world.scratch.astar_came_from.resize(n, None);
    }

    let (gx, gy) = (goal_idx % w, goal_idx / w);
    let heuristic = |idx: usize| -> u32 {
        let (x, y) = (idx % w, idx / w);
        manhattan((x, y), (gx, gy)) * BASE_COST_HIGHWAY
    };

    let start_cost = road_step_cost(&world.tiles[start_idx]);
    world.scratch.astar_seen[start_idx] = stamp;
    world.scratch.astar_g[start_idx] = start_cost;
    world.scratch.astar_came_from[start_idx] = None;

    let mut open = BinaryHeap::new();
    open.push(Node {
        f: start_cost.saturating_add(heuristic(start_idx)),
        g: start_cost,
        idx: start_idx,
    });

    while let Some(Node { g, idx, .. }) = open.pop() {
        if world.scratch.astar_seen[idx] == stamp && g > world.scratch.astar_g[idx] {
            continue;
        }
        if idx == goal_idx {
            let mut path = vec![idx];
            let mut cur = idx;
            while let Some((px, py)) = world.scratch.astar_came_from[cur] {
                let pi = py * w + px;
                path.push(pi);
                cur = pi;
            }
            path.reverse();
            return Some(path);
        }

        let (x, y) = (idx % w, idx / w);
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
            let ng = g.saturating_add(road_step_cost(&world.tiles[ni]));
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
                    f: ng.saturating_add(heuristic(ni)),
                    g: ng,
                    idx: ni,
                });
            }
        }
    }

    None
}

#[derive(Debug, Clone, Copy)]
struct WorkplaceState {
    pos: (usize, usize),
    entry_idx: usize,
    remaining_jobs: u32,
}

pub fn update_traffic(world: &mut World) {
    if world.tick == 0 || world.tick % TRAFFIC_INTERVAL != 0 {
        return;
    }

    let (w, h) = (world.width, world.height);
    let n = w * h;

    // Prefer active (powered & watered) workplaces; fall back to all workplaces only if none are active
    // (preserves isolated traffic-only unit tests without utilities).
    let any_active_workplace = world
        .buildings
        .iter()
        .any(|b| matches!(b.kind, TileKind::ZoneC | TileKind::ZoneI) && b.powered && b.watered);

    // Collect ZoneR homes and ZoneC/ZoneI workplaces deterministically by building_id
    let mut homes: Vec<(u32, (usize, usize), u32, usize)> = Vec::new();
    let mut workplaces: BTreeMap<u32, WorkplaceState> = BTreeMap::new();

    for b in &world.buildings {
        match b.kind {
            TileKind::ZoneR => {
                let residents = b.scale_by_health((b.area() * b.floors as u32) / 2);
                if residents > 0 {
                    if let Some(entry) =
                        building_entry_tile(world, b.x, b.y, b.w as usize, b.h as usize)
                    {
                        homes.push((b.id, (b.x, b.y), residents, entry));
                    }
                }
            }
            TileKind::ZoneC | TileKind::ZoneI => {
                if any_active_workplace && !(b.powered && b.watered) {
                    continue;
                }
                if let Some(entry) =
                    building_entry_tile(world, b.x, b.y, b.w as usize, b.h as usize)
                {
                    let floor_area = b.area() * (b.floors as u32);
                    let raw_cap = if b.kind == TileKind::ZoneC {
                        floor_area / 3
                    } else {
                        floor_area / 2
                    };
                    let cap = b.scale_by_health(raw_cap);
                    workplaces.insert(
                        b.id,
                        WorkplaceState {
                            pos: (b.x, b.y),
                            entry_idx: entry,
                            remaining_jobs: cap,
                        },
                    );
                }
            }
            _ => {}
        }
    }
    homes.sort_unstable_by_key(|h| h.0);

    // Take route_cache out of scratch for borrow-friendly updates
    let mut route_cache = std::mem::take(&mut world.scratch.route_cache);

    // Check road_version, drivability, and previous tick's congestion BEFORE clearing dirty_traffic_tiles
    let pre_valid: Vec<bool> = homes
        .iter()
        .map(|&(home_id, _, _, _)| {
            route_cache.get(&home_id).is_some_and(|r| {
                r.road_version == world.road_version
                    && workplaces.contains_key(&r.dst_building_id)
                    && !r.path.is_empty()
                    && r.path.iter().all(|&idx| is_passable_road(&world.tiles[idx]))
                    && (world.tick.saturating_sub(r.computed_tick) < ROUTE_CACHE_TTL
                        || r.path
                            .iter()
                            .all(|&idx| world.tiles[idx].congestion < ROUTE_REROUTE_CONGESTION))
            })
        })
        .collect();

    // Clear ONLY dirty traffic tiles from the previous tick (no 1M-tile full-grid scan)
    // Clearing before A* guarantees identical routing whether RouteCache is warm or cold after reload.
    let mut dirty = std::mem::take(&mut world.scratch.dirty_traffic_tiles);
    if dirty.is_empty() && !world.commuters.is_empty() {
        for c in &world.commuters {
            for &(px, py) in &c.path {
                let idx = py * w + px;
                world.tiles[idx].traffic = 0;
                world.tiles[idx].congestion = 0;
            }
        }
    } else {
        for &idx in &dirty {
            world.tiles[idx].traffic = 0;
            world.tiles[idx].congestion = 0;
        }
    }
    dirty.clear();
    world.commuters.clear();

    // Assign homes to workplaces in deterministic building_id order with capacity-aware spillover
    let mut active_routes: Vec<(u32, (usize, usize), u32, u32, Vec<usize>)> =
        Vec::with_capacity(homes.len());
    let mut reachable_employed: u32 = 0;
    let mut home_employed: BTreeMap<u32, u32> = BTreeMap::new();
    let mut work_assigned: BTreeMap<u32, u32> = BTreeMap::new();

    if !workplaces.is_empty() {
        for (i, &(home_id, home_pos, residents, start_idx)) in homes.iter().enumerate() {
            let commuters = (residents * 60) / 100;

            let can_reuse = pre_valid[i]
                && route_cache.get(&home_id).is_some_and(|r| {
                    workplaces
                        .get(&r.dst_building_id)
                        .is_some_and(|wp| wp.remaining_jobs > 0)
                });

            if can_reuse {
                let r = route_cache.get(&home_id).unwrap();
                let dst_id = r.dst_building_id;
                let path = r.path.clone();
                if let Some(wp) = workplaces.get_mut(&dst_id) {
                    let take = commuters.min(wp.remaining_jobs);
                    wp.remaining_jobs -= take;
                    reachable_employed = reachable_employed.saturating_add(take);
                    *home_employed.entry(home_id).or_insert(0) += take;
                    *work_assigned.entry(dst_id).or_insert(0) += take;
                }
                active_routes.push((home_id, home_pos, residents, dst_id, path));
                continue;
            }

            // Pick nearest reachable workplace with remaining_jobs > 0 (by Manhattan distance, tie-broken by building_id),
            // falling back to nearest active workplace only if all workplaces are full.
            let mut candidates: Vec<(bool, u32, u32, usize)> = workplaces
                .iter()
                .map(|(&wid, wp)| {
                    (
                        wp.remaining_jobs == 0,
                        manhattan(home_pos, wp.pos),
                        wid,
                        wp.entry_idx,
                    )
                })
                .collect();
            candidates.sort_unstable_by_key(|&(is_full, dist, wid, _)| (is_full, dist, wid));

            let mut found = None;
            for (_, _, wid, goal_idx) in candidates.into_iter().take(8) {
                if let Some(path) = find_road_path_idx_stamped(world, start_idx, goal_idx) {
                    found = Some((wid, path));
                    break;
                }
            }

            if let Some((dst_id, path)) = found {
                if let Some(wp) = workplaces.get_mut(&dst_id) {
                    let take = commuters.min(wp.remaining_jobs);
                    wp.remaining_jobs -= take;
                    reachable_employed = reachable_employed.saturating_add(take);
                    *home_employed.entry(home_id).or_insert(0) += take;
                    *work_assigned.entry(dst_id).or_insert(0) += take;
                }
                route_cache.insert(
                    home_id,
                    CachedRoute {
                        dst_building_id: dst_id,
                        road_version: world.road_version,
                        computed_tick: world.tick,
                        path: path.clone(),
                    },
                );
                active_routes.push((home_id, home_pos, residents, dst_id, path));
            } else {
                route_cache.remove(&home_id);
            }
        }
    } else {
        route_cache.clear();
    }

    world.reachable_employed = reachable_employed;
    for b in &mut world.buildings {
        match b.kind {
            TileKind::ZoneR => b.employed = home_employed.get(&b.id).copied().unwrap_or(0),
            TileKind::ZoneC | TileKind::ZoneI => {
                b.assigned_workers = work_assigned.get(&b.id).copied().unwrap_or(0);
            }
            _ => {}
        }
    }

    if active_routes.is_empty() {
        world.avg_congestion = 0;
        world.scratch.route_cache = route_cache;
        world.scratch.dirty_traffic_tiles = dirty;
        return;
    }

    // Deduplicate newly touched tiles via generation stamp
    world.scratch.traffic_dirty_stamp = world.scratch.traffic_dirty_stamp.wrapping_add(1);
    if world.scratch.traffic_dirty_stamp == 0 {
        world.scratch.traffic_dirty_seen.fill(0);
        world.scratch.traffic_dirty_stamp = 1;
    }
    let d_stamp = world.scratch.traffic_dirty_stamp;
    if world.scratch.traffic_dirty_seen.len() < n {
        world.scratch.traffic_dirty_seen.resize(n, 0);
    }

    // Apply aggregated building flows
    for (_home_id, home_pos, residents, dst_id, path) in active_routes {
        let trip_volume = ((residents / 10).max(1)).min(255) as u8;
        let mut coord_path = Vec::with_capacity(path.len());
        for &idx in &path {
            world.tiles[idx].traffic = world.tiles[idx].traffic.saturating_add(trip_volume);
            if world.scratch.traffic_dirty_seen[idx] != d_stamp {
                world.scratch.traffic_dirty_seen[idx] = d_stamp;
                dirty.push(idx);
            }
            coord_path.push((idx % w, idx / w));
        }
        let work_pos = workplaces
            .get(&dst_id)
            .map(|wp| wp.pos)
            .unwrap_or(home_pos);
        world.commuters.push(Commuter {
            home: home_pos,
            work: work_pos,
            path: coord_path,
            delay: 0,
        });
    }

    // Compute delay per commuter
    for commuter in &mut world.commuters {
        let mut delay: u8 = 0;
        for &(px, py) in &commuter.path {
            if world.tiles[py * w + px].traffic > CONGESTION_THRESHOLD {
                delay = delay.saturating_add(1);
            }
        }
        commuter.delay = delay;
    }

    // Compute congestion and avg_congestion strictly over dirty_traffic_tiles
    let mut cong_sum: u32 = 0;
    let mut active_roads: u32 = 0;
    for &idx in &dirty {
        let tile = &mut world.tiles[idx];
        let cap = road_capacity(tile.kind);
        tile.congestion = (((tile.traffic as u32) * 100) / cap).min(200) as u8;
        if tile.traffic > 0 {
            cong_sum += tile.congestion as u32;
            active_roads += 1;
        }
    }
    world.avg_congestion = if active_roads == 0 {
        0
    } else {
        (cong_sum / active_roads) as u8
    };

    world.scratch.route_cache = route_cache;
    world.scratch.dirty_traffic_tiles = dirty;
}
