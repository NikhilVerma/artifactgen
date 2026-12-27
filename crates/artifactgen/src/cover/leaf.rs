//! Paints the parts of a plant into one texture sheet: blades, leaves, stems, petals.
//! Pigment decides the colour; veins and cells decide the relief.
use super::optics::Palette;
use crate::mesh::*;
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;

/// Width of one sheet unless `CoverParams::texture_size` says otherwise.
pub const SHEET: usize = 2048;
/// Slots per row. Blades are narrow, so sixteen fit; leaves need the pixels, so they get eight.
pub const BLADE_COLS: usize = 16;
pub const LEAF_COLS: usize = 8;
pub const ROWS: usize = 4;

/// One texel of living matter.
#[derive(Clone, Copy)]
pub struct Tissue {
    pub chl: f32,
    pub brown: f32,
    /// Direct colour for petals, bark and seeds, with its weight.
    pub paint: Vec3,
    pub paint_w: f32,
    /// Share of light passing through painted parts.
    pub pass: f32,
    /// Relief in units of slot width.
    pub height: f32,
    pub rough: f32,
    /// Bright air pockets under the skin, as in clover marks.
    pub pale: f32,
}
impl Tissue {
    pub fn green(chl: f32) -> Self {
        Tissue { chl, brown: 0.0, paint: Vec3::ZERO, paint_w: 0.0, pass: 0.0, height: 0.0, rough: 0.5, pale: 0.0 }
    }
    pub fn paint(c: Vec3, rough: f32) -> Self {
        Tissue { chl: 0.0, brown: 0.0, paint: c, paint_w: 1.0, pass: 0.0, height: 0.0, rough, pale: 0.0 }
    }
}

/// UV of a point in a slot: `u` -1..1 across, `v` 0..1 from base to tip.
pub fn slot_uv(cols: usize, (page, pages): (usize, usize), slot: usize, u: f32, v: f32) -> Vec2 {
    let (c, r) = (slot % cols, slot / cols % ROWS);
    let side = if pages > 1 { 2 } else { 1 };
    let at = Vec2::new((page % side) as f32, (page / side) as f32);
    (at + Vec2::new((c as f32 + 0.5 + 0.45 * u) / cols as f32, (r as f32 + 0.985 - 0.97 * v) / ROWS as f32)) / side as f32
}
/// Lays four sheets side by side in one texture.
pub fn join(s: Vec<Sheet>) -> Sheet {
    if s.len() == 1 {
        return s.into_iter().next().unwrap();
    }
    let n = s[0].tex.albedo.size as usize;
    let tile = |get: &dyn Fn(&Sheet) -> &Tex, kind: TexKind| {
        let mut out = vec![0u8; n * n * 16];
        for (k, t) in s.iter().enumerate() {
            for y in 0..n {
                let o = ((k / 2 * n + y) * 2 * n + k % 2 * n) * 4;
                out[o..o + n * 4].copy_from_slice(&get(t).mips[0][y * n * 4..][..n * 4]);
            }
        }
        Tex::new(2 * n as u32, 2 * n as u32, kind, out)
    };
    let tex = PbrTextures { albedo: tile(&|s| &s.tex.albedo, TexKind::Color), normal: tile(&|s| &s.tex.normal, TexKind::Normal), orm: tile(&|s| &s.tex.orm, TexKind::Linear) };
    Sheet { tex, transmission: s.iter().map(|x| x.transmission).sum::<f32>() / s.len() as f32 }
}

pub struct Sheet {
    pub tex: PbrTextures,
    /// Share of the light that passes through instead of bouncing back.
    pub transmission: f32,
}

/// `f(slot, u, v)` describes the tissue. `aspect[slot]` is slot length over width in the real leaf, for true relief slopes.
pub fn paint(pal: &Palette, cols: usize, aspect: &(dyn Fn(usize) -> f32 + Sync), f: &(dyn Fn(usize, f32, f32) -> Tissue + Sync)) -> Sheet {
    paint_sized(pal, SHEET, cols, aspect, f)
}
/// `paint` on a sheet `size` texels wide.
pub fn paint_sized(pal: &Palette, size: usize, cols: usize, aspect: &(dyn Fn(usize) -> f32 + Sync), f: &(dyn Fn(usize, f32, f32) -> Tissue + Sync)) -> Sheet {
    let slots = cols * ROWS;
    let (sw, sh) = (size / cols, size / ROWS);
    let n = size * size;
    let mut t = Vec::with_capacity(n);
    (0..n)
        .into_par_iter()
        .map(|i| {
            let (x, y) = (i % size, i / size);
            let slot = ((y / sh) * cols + x / sw).min(slots - 1);
            let u = (((x % sw) as f32 + 0.5) / sw as f32 - 0.5) / 0.45;
            let v = (0.985 - ((y % sh) as f32 + 0.5) / sh as f32) / 0.97;
            f(slot, u, v)
        })
        .collect_into_vec(&mut t);
    let light = Vec3::new(0.21, 0.72, 0.07);
    let (mut al, mut no, mut or) = (vec![0u8; n * 4], vec![0u8; n * 4], vec![0u8; n * 4]);
    let sums: Vec<(f32, f32)> = al
        .par_chunks_mut(size * 4)
        .zip(no.par_chunks_mut(size * 4))
        .zip(or.par_chunks_mut(size * 4))
        .enumerate()
        .map(|(y, ((al, no), or))| {
            let (mut a, mut b) = (0.0, 0.0);
            for x in 0..size {
                let i = y * size + x;
                let q = &t[i];
                let o = pal.at(q.chl, q.brown);
                let (r, tr) = (o.reflect.lerp(o.reflect + Vec3::splat(0.10), q.pale), o.transmit);
                // The renderer splits one colour into bounced and passed light, so store the sum of both.
                // Light that bounces back is what the eye meets first, so its hue leads.
                let hue = r * ((r + tr).dot(light) / r.dot(light).max(1e-4));
                let c = (r + tr).lerp(hue, 0.7).lerp(q.paint, q.paint_w);
                if q.paint_w < 0.5 {
                    a += tr.dot(light);
                    b += (r + tr).dot(light);
                }
                al[x * 4..][..4].copy_from_slice(&[to_srgb8(c.x), to_srgb8(c.y), to_srgb8(c.z), 255]);
                let slot = (y / sh) * cols + x / sw;
                let g = |dx: i32, dy: i32| {
                    let xx = (x as i32 + dx).clamp((x / sw * sw) as i32, (x / sw * sw + sw - 1) as i32) as usize;
                    let yy = (y as i32 + dy).clamp((y / sh * sh) as i32, (y / sh * sh + sh - 1) as i32) as usize;
                    t[yy * size + xx].height
                };
                let px = 1.0 / (sw as f32 * 0.9);
                let py = aspect(slot.min(slots - 1)) / (sh as f32 * 0.97);
                let nrm = Vec3::new(-(g(1, 0) - g(-1, 0)) / (2.0 * px), -(g(0, 1) - g(0, -1)) / (2.0 * py), 1.0).normalize() * 0.5 + 0.5;
                no[x * 4..][..4].copy_from_slice(&[to_u8(nrm.x), to_u8(nrm.y), to_u8(nrm.z), 255]);
                // Alpha carries the share of light that passes through: high in thin leaves, low in petals, none in bark.
                let through = lerp(tr.dot(light) / (r + tr).dot(light).max(1e-4), q.pass, q.paint_w);
                or[x * 4..][..4].copy_from_slice(&[255, to_u8(q.rough), 0, to_u8(through)]);
            }
            (a, b)
        })
        .collect();
    let (a, b) = sums.iter().fold((0.0, 0.0), |s, v| (s.0 + v.0, s.1 + v.1));
    let s = size as u32;
    Sheet {
        tex: PbrTextures { albedo: Tex::new(s, s, TexKind::Color, al), normal: Tex::new(s, s, TexKind::Normal, no), orm: Tex::new(s, s, TexKind::Linear, or) },
        transmission: if b > 0.0 { a / b } else { 0.0 },
    }
}

/// Leaf veins grown by auxin (Runions et al. 2005). Growing cells drop auxin. The nearest vein grows towards it,
/// and the drop fades once a vein arrives. Space: x -1..1, y 0..1 stretched by `aspect`.
pub struct Veins {
    dist: Vec<f32>,
}
const VW: usize = 256;
const VH: usize = 512;
impl Veins {
    pub fn grow(rng: &mut Rng, aspect: f32, sources: usize, width: &dyn Fn(f32) -> f32) -> Veins {
        let len = aspect * 2.0;
        // Nodes carry a position and a parent. The midrib comes first.
        let step = 0.045f32;
        let ribs = (len * 0.97 / step) as usize;
        let mut nodes: Vec<(Vec2, usize)> = (0..=ribs).map(|i| (Vec2::new(0.0, i as f32 * step), i.saturating_sub(1))).collect();
        let kill = (1.5 * (len / sources as f32).sqrt()).max(step * 1.5);
        // The blade widens as it grows, so auxin arrives in waves.
        let waves = 4;
        let mut live: Vec<Vec2> = vec![];
        for w in 0..waves {
            for _ in 0..sources / waves {
                let y = rng.f();
                let x = rng.range(-1.0, 1.0) * width(y);
                let p = Vec2::new(x, y * len);
                if live.iter().all(|q| q.distance(p) > kill * 0.7) && nodes.iter().all(|q| q.0.distance(p) > kill) {
                    live.push(p);
                }
            }
            for _ in 0..if w + 1 == waves { 60 } else { 16 } {
                let mut pull = vec![(Vec2::ZERO, 0u32); nodes.len()];
                for s in &live {
                    let (i, d) = nodes.iter().enumerate().map(|(i, n)| (i, n.0.distance_squared(*s))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                    pull[i].0 += (*s - nodes[i].0) / d.sqrt().max(1e-5);
                    pull[i].1 += 1;
                }
                let before = nodes.len();
                for (i, (v, c)) in pull.into_iter().enumerate() {
                    if c > 0 {
                        // Side veins lean towards the tip.
                        let d = (v / c as f32 + Vec2::Y * 0.35).normalize_or(Vec2::Y);
                        nodes.push((nodes[i].0 + d * step, i));
                    }
                }
                let fresh: Vec<Vec2> = nodes[before..].iter().map(|n| n.0).collect();
                live.retain(|s| fresh.iter().all(|n| n.distance(*s) > kill * 0.5));
                if live.is_empty() || nodes.len() > 3500 {
                    break;
                }
            }
        }
        // Pipe model: each vein is as thick as what it feeds.
        let mut load = vec![1f32; nodes.len()];
        for i in (1..nodes.len()).rev() {
            let l = load[i];
            load[nodes[i].1] += l;
        }
        let top = load[1.min(load.len() - 1)];
        let mut dist = vec![9f32; VW * VH];
        for i in 1..nodes.len() {
            let (a, b) = (nodes[nodes[i].1].0, nodes[i].0);
            let r = 0.012 + 0.05 * (load[i] / top).powf(0.45);
            let g = |p: Vec2| Vec2::new((p.x + 1.0) * 0.5 * VW as f32, p.y / len * VH as f32);
            let (ga, gb) = (g(a), g(b));
            let m = Vec2::new(0.16 * 0.5 * VW as f32, 0.16 / len * VH as f32);
            let (lo, hi) = ((ga.min(gb) - m).max(Vec2::ZERO), ga.max(gb) + m);
            for y in lo.y as usize..=(hi.y as usize).min(VH - 1) {
                for x in lo.x as usize..=(hi.x as usize).min(VW - 1) {
                    let p = Vec2::new((x as f32 + 0.5) / VW as f32 * 2.0 - 1.0, (y as f32 + 0.5) / VH as f32 * len);
                    let ab = b - a;
                    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                    let d = p.distance(a + ab * t) / r;
                    let o = &mut dist[y * VW + x];
                    *o = o.min(d);
                }
            }
        }
        Veins { dist }
    }
    /// 1 on a vein, 0 between veins.
    pub fn at(&self, u: f32, v: f32) -> f32 {
        let x = ((u + 1.0) * 0.5 * VW as f32 - 0.5).clamp(0.0, VW as f32 - 1.001);
        let y = (v * VH as f32 - 0.5).clamp(0.0, VH as f32 - 1.001);
        let (i, j) = (x as usize, y as usize);
        let g = |a: usize, b: usize| (1.0 - self.dist[b * VW + a] * 0.5).max(0.0);
        lerp(lerp(g(i, j), g(i + 1, j), x - i as f32), lerp(g(i, j + 1), g(i + 1, j + 1), x - i as f32), y - j as f32)
    }
}
