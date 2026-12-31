use rand::Rng;

use crate::tile::{Tile, TileKind};
use crate::world::World;

pub fn generate_terrain(world: &mut World) {
    let (w, h) = (world.width, world.height);
    if w == 0 || h == 0 {
        return;
    }

    // Pure integer coarse value-noise grid (no f32, fast for 1024x1024)
    let cw = (w / 16).clamp(4, 65);
    let ch = (h / 16).clamp(4, 65);
    let mut coarse = vec![0i32; cw * ch];
    for v in &mut coarse {
        *v = world.rng.gen_range(0..=1000);
    }

    // 1 pass of 3x3 integer box smoothing on the coarse grid
    let prev_coarse = coarse.clone();
    for cy in 0..ch {
        for cx in 0..cw {
            let mut sum = 0i32;
            let mut cnt = 0i32;
            for dy in -1isize..=1 {
                for dx in -1isize..=1 {
                    let nx = cx as isize + dx;
                    let ny = cy as isize + dy;
                    if nx >= 0 && ny >= 0 && (nx as usize) < cw && (ny as usize) < ch {
                        sum += prev_coarse[ny as usize * cw + nx as usize];
                        cnt += 1;
                    }
                }
            }
            coarse[cy * cw + cx] = sum / cnt;
        }
    }

    let min_c = coarse.iter().copied().min().unwrap_or(0);
    let max_c = coarse.iter().copied().max().unwrap_or(1000);
    let span = (max_c - min_c).max(1);

    let denom_x = (w.max(2) - 1) as i64;
    let denom_y = (h.max(2) - 1) as i64;
    let scale = 256i64;

    for y in 0..h {
        let fy_scaled = (y as i64) * ((ch - 1) as i64) * scale / denom_y;
        let y0 = ((fy_scaled / scale) as usize).min(ch - 2);
        let ty = fy_scaled - (y0 as i64) * scale;
        let row_off = y * w;
        for x in 0..w {
            let fx_scaled = (x as i64) * ((cw - 1) as i64) * scale / denom_x;
            let x0 = ((fx_scaled / scale) as usize).min(cw - 2);
            let tx = fx_scaled - (x0 as i64) * scale;

            let v00 = coarse[y0 * cw + x0] as i64;
            let v10 = coarse[y0 * cw + x0 + 1] as i64;
            let v01 = coarse[(y0 + 1) * cw + x0] as i64;
            let v11 = coarse[(y0 + 1) * cw + x0 + 1] as i64;

            let top = v00 * (scale - tx) + v10 * tx;
            let bot = v01 * (scale - tx) + v11 * tx;
            let val = ((top * (scale - ty) + bot * ty) / (scale * scale)) as i32;

            let elev = (1 + ((val - min_c) * 4) / span).clamp(1, 5) as u8;
            world.tiles[row_off + x] = Tile {
                kind: TileKind::Empty,
                elevation: elev,
                ..Tile::default()
            };
        }
    }

    // Scale-aware wide sloped river: half-width scales with map size
    let river_half_width = (w.min(h) / 64).clamp(2, 12);
    let margin = (river_half_width + 2).min(h / 2);
    let y_lo = (h / 4).max(margin);
    let y_hi = (h * 3 / 4).max(y_lo).min(h.saturating_sub(1 + margin));
    let mut ry = if y_lo <= y_hi {
        world.rng.gen_range(y_lo..=y_hi)
    } else {
        h / 2
    };

    for x in 0..w {
        let river_elev = if w <= 1 {
            0
        } else {
            (3 * (w - 1 - x) / (w - 1)) as u8
        };
        let init_depth = if river_elev > 0 { 10 } else { 0 };

        let r_start = ry.saturating_sub(river_half_width);
        let r_end = (ry + river_half_width).min(h - 1);
        for y in r_start..=r_end {
            let idx = y * w + x;
            world.tiles[idx].kind = TileKind::Water;
            world.tiles[idx].elevation = river_elev;
            world.tiles[idx].water_depth = init_depth;
            world.mark_hydro_chunk_active(x, y);
        }

        // Smooth immediate riverbanks to elevation <= 2
        if r_start > 0 {
            let b_idx = (r_start - 1) * w + x;
            if world.tiles[b_idx].kind != TileKind::Water {
                world.tiles[b_idx].elevation = world.tiles[b_idx].elevation.min(2);
            }
        }
        if r_end + 1 < h {
            let b_idx = (r_end + 1) * w + x;
            if world.tiles[b_idx].kind != TileKind::Water {
                world.tiles[b_idx].elevation = world.tiles[b_idx].elevation.min(2);
            }
        }

        // Gentle meander every 4 columns so the wide river stays smooth
        if x + 1 < w && x % 4 == 0 {
            let step: isize = world.rng.gen_range(-1..=1);
            let ny = (ry as isize + step).clamp(y_lo as isize, y_hi.max(y_lo) as isize) as usize;
            ry = ny;
        }
    }
}
