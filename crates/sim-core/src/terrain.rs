use rand::Rng;

use crate::tile::{Tile, TileKind};
use crate::world::World;

pub fn generate_terrain(world: &mut World) {
    let (w, h) = (world.width, world.height);
    if w == 0 || h == 0 {
        return;
    }

    let cw = (w / 4).max(2) + 1;
    let ch = (h / 4).max(2) + 1;
    let mut coarse = vec![0.0f32; cw * ch];
    for v in &mut coarse {
        *v = world.rng.gen_range(0.0f32..1.0f32);
    }

    let mut heights = vec![0.0f32; w * h];
    for y in 0..h {
        let fy = (y as f32) * ((ch - 1) as f32) / (h.max(2) - 1) as f32;
        let y0 = (fy.floor() as usize).min(ch - 2);
        let ty = fy - y0 as f32;
        for x in 0..w {
            let fx = (x as f32) * ((cw - 1) as f32) / (w.max(2) - 1) as f32;
            let x0 = (fx.floor() as usize).min(cw - 2);
            let tx = fx - x0 as f32;

            let v00 = coarse[y0 * cw + x0];
            let v10 = coarse[y0 * cw + x0 + 1];
            let v01 = coarse[(y0 + 1) * cw + x0];
            let v11 = coarse[(y0 + 1) * cw + x0 + 1];

            let top = v00 + (v10 - v00) * tx;
            let bot = v01 + (v11 - v01) * tx;
            heights[y * w + x] = top + (bot - top) * ty;
        }
    }

    for _ in 0..2 {
        let prev = heights.clone();
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0.0f32;
                let mut cnt = 0.0f32;
                for dy in -1isize..=1 {
                    for dx in -1isize..=1 {
                        let nx = x as isize + dx;
                        let ny = y as isize + dy;
                        if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h {
                            sum += prev[ny as usize * w + nx as usize];
                            cnt += 1.0;
                        }
                    }
                }
                heights[y * w + x] = sum / cnt;
            }
        }
    }

    let min_h = heights.iter().copied().fold(f32::INFINITY, f32::min);
    let max_h = heights.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let span = (max_h - min_h).max(1e-6);

    for i in 0..(w * h) {
        let norm = (heights[i] - min_h) / span;
        let elev = (1 + (norm * 4.0).round() as u8).clamp(1, 5);
        world.tiles[i] = Tile {
            kind: TileKind::Empty,
            elevation: elev,
            ..Tile::default()
        };
    }

    // Carve continuous meandering river from x = 0 to x = w - 1
    let y_lo = h / 4;
    let y_hi = (h * 3 / 4).max(y_lo).min(h - 1);
    let mut ry = world.rng.gen_range(y_lo..=y_hi);

    for x in 0..w {
        let river_elev = if w <= 1 {
            0
        } else {
            (3 * (w - 1 - x) / (w - 1)) as u8
        };
        let init_depth = if river_elev > 0 { 10 } else { 0 };
        let idx = ry * w + x;
        world.tiles[idx].kind = TileKind::Water;
        world.tiles[idx].elevation = river_elev;
        world.tiles[idx].water_depth = init_depth;

        if ry + 1 < h && world.rng.gen_range(0..100) < 35 {
            let idx2 = (ry + 1) * w + x;
            world.tiles[idx2].kind = TileKind::Water;
            world.tiles[idx2].elevation = river_elev;
            world.tiles[idx2].water_depth = init_depth;
        }

        if x + 1 < w {
            let mut best_y = ry;
            let mut best_score = i32::MAX;
            for dy in [-1isize, 0, 1] {
                let ny = ry as isize + dy;
                if ny >= 0 && (ny as usize) < h {
                    let nyu = ny as usize;
                    let elev = world.tiles[nyu * w + (x + 1)].elevation as i32;
                    let jitter = world.rng.gen_range(0..3);
                    let score = elev * 2 + jitter;
                    if score < best_score {
                        best_score = score;
                        best_y = nyu;
                    }
                }
            }
            if best_y != ry {
                // Keep river orthogonally connected
                let conn = best_y * w + x;
                world.tiles[conn].kind = TileKind::Water;
                world.tiles[conn].elevation = river_elev;
                world.tiles[conn].water_depth = init_depth;
            }
            ry = best_y;
        }
    }

    // Smooth immediate riverbanks to elevation <= 2
    let is_water: Vec<bool> = world
        .tiles
        .iter()
        .map(|t| t.kind == TileKind::Water)
        .collect();
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            if is_water[idx] {
                continue;
            }
            let adj_water = [
                (x.wrapping_sub(1), y),
                (x + 1, y),
                (x, y.wrapping_sub(1)),
                (x, y + 1),
            ]
            .into_iter()
            .any(|(nx, ny)| nx < w && ny < h && is_water[ny * w + nx]);
            if adj_water {
                world.tiles[idx].elevation = world.tiles[idx].elevation.min(2);
            }
        }
    }
}
