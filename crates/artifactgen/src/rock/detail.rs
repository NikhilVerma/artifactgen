//! A small repeating texture for each kind of stone, for when the player stands right beside a big rock.
//! Multiply the rock's colour by twice this colour, and add this normal's x and y to the rock's.
use super::RockKind;
use crate::mesh::*;
use crate::util::*;
use glam::Vec3;
use rayon::prelude::*;

pub struct Detail {
    /// Colour is neutral: its average is 0.5, so twice the colour changes nothing overall. Red of `orm` is height.
    pub tex: PbrTextures,
    /// Metres that one repeat covers.
    pub metres: f32,
}
impl Detail {
    /// Multiply a rock's UVs by this.
    pub fn uv_scale(&self, uv_metres: f32) -> f32 {
        uv_metres / self.metres
    }
    /// How strongly to use it. A rock whose own texture already shows its grain needs none.
    pub fn strength(texel_mm: f32) -> f32 {
        smoothstep(0.8, 4.0, texel_mm)
    }
}
/// Noise that repeats after `n` cells in x and y.
fn wrap(u: f32, v: f32, n: i32, seed: u32) -> f32 {
    let p = Vec3::new(u * n as f32, v * n as f32, 0.5);
    let f = p.floor();
    let d = p - f;
    let w = d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
    let g = |i: i32, j: i32| {
        let h = hash3((f.x as i32 + i).rem_euclid(n), (f.y as i32 + j).rem_euclid(n), 0, seed);
        let a = unit(h) * std::f32::consts::TAU;
        (d.x - i as f32) * a.cos() + (d.y - j as f32) * a.sin()
    };
    1.5 * lerp(lerp(g(0, 0), g(1, 0), w.x), lerp(g(0, 1), g(1, 1), w.x), w.y)
}
fn fbm_wrap(u: f32, v: f32, n: i32, oct: u32, hurst: f32, seed: u32) -> f32 {
    (0..oct).map(|o| wrap(u, v, n << o, seed ^ (o * 101)) * 2f32.powf(-hurst * o as f32)).sum()
}
/// Nearest and second nearest grain, and the nearest one's name.
fn grains(u: f32, v: f32, n: i32, seed: u32) -> (f32, f32, u32) {
    let (x, y) = (u * n as f32, v * n as f32);
    let mut c = (9f32, 9f32, 0);
    for j in -1..=1 {
        for i in -1..=1 {
            let (a, b) = (x.floor() as i32 + i, y.floor() as i32 + j);
            let h = hash3(a.rem_euclid(n), b.rem_euclid(n), 1, seed);
            let d = (a as f32 + unit(h) - x).hypot(b as f32 + unit(hash_u32(h ^ 0x55)) - y);
            if d < c.0 {
                c = (d, c.0, h);
            } else if d < c.1 {
                c.1 = d;
            }
        }
    }
    c
}
pub fn generate_detail(kind: RockKind, seed: u32, size: u32) -> Detail {
    let size = size.next_power_of_two().clamp(128, 4096);
    let metres = 0.5f32;
    // Colour factor, height in mm, roughness change.
    let at = |u: f32, v: f32| -> (f32, f32, f32) {
        let cells = |mm: f32| (metres * 1000.0 / mm).round() as i32;
        let broad = fbm_wrap(u, v, 6, 4, 0.8, seed ^ 1);
        let fine = wrap(u, v, cells(1.8), seed ^ 2);
        match kind {
            RockKind::Granite => {
                let (wu, wv) = (u + 0.0016 * wrap(u, v, cells(4.0), seed ^ 3), v + 0.0016 * wrap(u, v, cells(4.0), seed ^ 4));
                let (a, b, id) = grains(wu, wv, cells(5.0), seed ^ 5);
                let (r, tone) = (unit(id), unit(hash_u32(id ^ 2)));
                let c = if r < 0.31 { 0.78 } else if r < 0.89 { 1.22 } else { 0.30 } * lerp(0.86, 1.12, tone);
                (c * (1.0 + 0.06 * fine), 0.75 * unit(hash_u32(id ^ 1)) * smoothstep(0.0, 0.4, b - a) + 0.35 * fine + 1.6 * broad, if r > 0.89 { -0.18 } else { 0.0 })
            }
            RockKind::Quartzite => (1.0 + 0.12 * wrap(u, v, cells(2.2), seed ^ 6) + 0.10 * broad, 0.35 * fine + 1.9 * broad + 0.5 * fbm_wrap(u, v, cells(14.0), 3, 0.7, seed ^ 7), -0.04 * fine),
            RockKind::Sandstone => {
                let g = wrap(u, v, cells(1.3), seed ^ 8);
                (1.0 + 0.20 * g + 0.10 * broad, 0.45 * g + 1.0 * fbm_wrap(u, v, cells(16.0), 3, 0.6, seed ^ 9) + 1.2 * broad, 0.0)
            }
            RockKind::Limestone => {
                let (a, _, id) = grains(u, v, cells(7.0), seed ^ 10);
                let shell = if unit(id) < 0.16 { smoothstep(0.42, 0.30, a) } else { 0.0 };
                // Pits come in groups and in all sizes, most of them shallow. Even ones look like a punched sheet.
                let groups = smoothstep(0.05, 0.55, fbm_wrap(u, v, 5, 3, 0.7, seed ^ 20));
                let own = |k: u32| unit(hash_u32(id ^ k));
                let pit = if own(21) < 0.04 + 0.42 * groups { smoothstep(lerp(0.12, 0.42, own(22) * own(22)), 0.03, a) * lerp(0.25, 1.0, own(23)) } else { 0.0 };
                // Weather leaves it uneven at the size of a thumb.
                let worn = fbm_wrap(u, v, cells(26.0), 2, 1.4, seed ^ 24);
                (1.0 + 0.10 * fine + 0.12 * broad + 0.10 * worn + 0.12 * shell - 0.10 * pit, 0.07 * fine + 1.6 * fbm_wrap(u, v, 6, 3, 1.1, seed ^ 1) + 1.0 * worn + 0.2 * shell - 0.8 * pit, 0.0)
            }
            RockKind::Basalt => {
                let (a, _, id) = grains(u, v, cells(4.5), seed ^ 11);
                let pit = if unit(id) > 0.55 { smoothstep(0.45, 0.10, a) } else { 0.0 };
                let lath = if unit(id) < 0.12 { smoothstep(0.30, 0.18, a) } else { 0.0 };
                (1.0 + 0.10 * fine + 0.10 * broad + 0.35 * lath - 0.30 * pit, 0.3 * fine + 1.2 * broad - 1.8 * pit, 0.0)
            }
            RockKind::Slate => {
                // Mica lies flat, with faint steps where a sheet tore.
                let step = (fbm_wrap(u, v, 5, 3, 0.8, seed ^ 12) * 4.0).floor();
                (1.0 + 0.07 * fine + 0.10 * broad, 0.12 * fine + 0.35 * step + 0.5 * broad, -0.05 * fine)
            }
        }
    };
    let n = size as usize;
    let field: Vec<(f32, f32, f32)> = (0..n * n).into_par_iter().map(|o| at((o % n) as f32 / n as f32, (o / n) as f32 / n as f32)).collect();
    let mean = field.iter().map(|f| f.0 as f64).sum::<f64>() as f32 / (n * n) as f32;
    let mm = metres * 1000.0 / n as f32;
    let (mut al, mut no, mut or) = (vec![0u8; n * n * 4], vec![0u8; n * n * 4], vec![0u8; n * n * 4]);
    for o in 0..n * n {
        let (x, y) = (o % n, o / n);
        let h = |i: usize, j: usize| field[(j % n) * n + i % n].1;
        // The rock's second tangent axis runs with V, so this normal can be added in the same frame.
        let d = Vec3::new(h(x + n - 1, y) - h(x + 1, y), h(x, y + n - 1) - h(x, y + 1), 2.0 * mm).normalize() * 0.5 + 0.5;
        let c = to_srgb8(field[o].0 / mean * 0.5);
        al[o * 4..][..4].copy_from_slice(&[c, c, c, 255]);
        no[o * 4..][..4].copy_from_slice(&[to_u8(d.x), to_u8(d.y), to_u8(d.z), 255]);
        or[o * 4..][..4].copy_from_slice(&[to_u8(field[o].1 * 0.1 + 0.5), to_u8(0.5 + field[o].2), 0, 255]);
    }
    Detail { tex: PbrTextures { albedo: Tex::new(size, size, TexKind::Color, al), normal: Tex::new(size, size, TexKind::Normal, no), orm: Tex::new(size, size, TexKind::Linear, or) }, metres }
}
