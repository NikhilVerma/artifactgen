//! Sawn, hewn and broken wood. The grain is a real solid: rings round a pith, so every cut shows the right pattern.
use super::{Growth, piece::*, space::Space, stuff::*};
use crate::mesh::MeshData;
use crate::rock::bake::smooth_shaded;
use crate::util::*;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Cut {
    /// Square edges: planks and beams.
    Sawn,
    /// A trunk without its bark: posts and logs.
    Round,
    /// Round, with an axe-cut point at the far end: palisades.
    Pointed,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timber {
    pub cut: Cut,
    /// The box it fills, in metres. The grain runs along the longest side. It stands or lies on y = 0.
    pub size: Vec3,
    pub oak: bool,
    /// How far each end has splintered, in widths of the beam: 0 sawn off, 1 a normal break.
    pub broken: [f32; 2],
    /// Sun and rain turn wood grey and open cracks along the grain.
    pub age: f32,
    /// The break is newer than the rest: 1 shows bright wood.
    pub fresh: f32,
    pub nails: f32,
    pub growth: Growth,
    pub seed: u32,
    pub texture_size: u32,
    pub lods: u32,
}
impl Default for Timber {
    fn default() -> Self {
        Timber { cut: Cut::Sawn, size: Vec3::new(2.4, 0.18, 0.16), oak: true, broken: [0.0, 0.0], age: 0.6, fresh: 0.6, nails: 0.5, growth: Growth { wear: 0.25, dirt: 0.4, drips: 0.0, moss: 0.0, soil: 0.0 }, seed: 1, texture_size: 1024, lods: 4 }
    }
}
struct Grain {
    pith: Vec2,
    /// Along the beam, direction round the pith, and size of each knot.
    knots: Vec<(f32, Vec2, f32)>,
    ring: f32,
}
impl Timber {
    pub fn fit(cut: Cut, size: Vec3, seed: u32) -> Timber {
        Timber { cut, size, seed, ..Default::default() }
    }
    /// The longest side, and the two across it.
    fn axes(&self) -> (usize, usize, usize) {
        let s = self.size;
        let l = if s.x >= s.y && s.x >= s.z { 0 } else if s.y >= s.z { 1 } else { 2 };
        (l, (l + 1) % 3, (l + 2) % 3)
    }
    fn grain(&self) -> Grain {
        let (l, a, b) = self.axes();
        let mut r = Rng::new(self.seed as u64 ^ 0x7113);
        let (w, h) = (self.size[a], self.size[b]);
        // Beams hold the heart of the tree. Planks come from beside it.
        let off = if self.cut != Cut::Sawn { 0.05 } else if w.min(h) * 2.5 < w.max(h) { r.range(0.6, 1.8) } else { r.range(0.05, 0.4) };
        let pith = Vec2::from_angle(r.range(0.0, TAU)) * off * w.min(h) + if off > 0.5 { Vec2::from_angle(r.range(0.0, TAU)) * 0.05 } else { Vec2::ZERO };
        let n = (self.size[l] * r.range(0.8, 2.2)) as usize;
        Grain { pith, knots: (0..n).map(|_| (r.range(-0.5, 0.5) * self.size[l], Vec2::from_angle(r.range(0.0, TAU)), r.log_normal(0.012, 0.35) * if self.oak { 1.2 } else { 1.0 })).collect(), ring: r.range(0.0025, 0.0045) }
    }
    /// Half width of the section in direction `d`, and how far the point has narrowed at `t` (0..1 along).
    fn rim(&self, s: &Space, d: Vec2, half: Vec2, along: f32) -> Vec2 {
        let worn = half.min_element() * lerp(0.05, 0.16, self.age);
        let k = (self.seed % 911) as f32;
        let bump = s.fbm(Vec3::new(d.x * 0.3, d.y * 0.3 + k, along), 0.35, 3, 0.7, 401);
        match self.cut {
            Cut::Sawn => {
                // A square with rounded edges, rubbed harder in some places than in others.
                let r = worn * (1.0 + 0.9 * bump).max(0.2);
                let core = half - r;
                let q = d / (d.abs() / half).max_element();
                let c = q.clamp(-core, core);
                (c + (q - c).normalize_or_zero() * r) * (1.0 + 0.012 * bump)
            }
            _ => d * half * (1.0 + 0.07 * bump),
        }
    }
    /// How far the break reaches at a place in the section: long splinters beside short ones.
    fn snap(&self, s: &Space, q: Vec2, end: usize) -> f32 {
        let (_, a, b) = self.axes();
        let w = self.size[a].min(self.size[b]);
        let deep = self.broken[end] * w;
        if deep <= 0.0 { return 0.0 }
        let k = Vec3::new(q.x, q.y, (self.seed % 1009) as f32 + end as f32 * 0.5);
        let tilt = Vec2::from_angle(unit(hash_u32(self.seed ^ 77 ^ end as u32)) * TAU).dot(q) / w;
        let (gap, id, _) = s.cells(k, Vec3::new(w * 0.16, w * 0.11, 9.0), 402);
        let (_, fine, _) = s.cells(k, Vec3::new(w * 0.055, w * 0.045, 9.0), 403);
        let r = unit(id).powi(2);
        deep * (0.40 + 1.0 * tilt - 1.9 * r - 0.45 * unit(fine) + 0.35 * s.fbm(k, w * 0.4, 2, 0.7, 404)) * smoothstep(-0.05, 0.1, gap).max(0.75)
    }
    fn wood(&self, s: &Space, g: &Grain, q: Vec2, along: f32, n: Vec3, end: bool, new: f32, open: f32) -> Look {
        // The pith wanders, so rings run out of a straight-sawn face in long flames.
        let p3 = Vec3::new(q.x, q.y, along * 0.06);
        let wander = Vec2::new(s.noise(Vec3::new(along, 1.0, 0.0), 0.9, 411), s.noise(Vec3::new(along, 9.0, 0.0), 0.9, 412)) * 0.010;
        let from = q - g.pith + wander;
        let mut r = from.length() + 0.0022 * s.fbm(p3, 0.03, 3, 0.6, 413);
        let mut knot = 0f32;
        for (at, dir, size) in &g.knots {
            // A knot is a branch: a cone that starts at the pith.
            let out = from.dot(*dir);
            let side = Vec2::new(from.perp_dot(*dir), along - at - out * 0.35).length();
            let size = size * smoothstep(-0.01, 0.05, out);
            if out > 0.0 && side < size * 5.0 {
                r += size * 1.1 * (-(side / (size * 1.5)).powi(2)).exp();
                knot = knot.max(smoothstep(size * 1.05, size * 0.75, side) + 0.35 * smoothstep(size * 1.4, size, side));
            }
        }
        let ring = r / g.ring;
        let part = ring - ring.floor();
        let late = smoothstep(0.35, 0.95, part) * smoothstep(1.0, 0.95, part);
        // Rings finer than a pixel blend into one tone.
        let show = smoothstep(0.35, 0.12, s.least / g.ring * if end { 1.0 } else { 0.35 });
        let late = lerp(0.42, late, show);
        let year = unit(hash_u32(ring.floor() as i32 as u32 ^ self.seed));
        let fiber = s.fbm3(Vec3::new(q.x, q.y, along), Vec3::new(0.0022, 0.0022, 0.09).max(Vec3::new(s.least, s.least, 0.0)), 3, 0.5, 414);
        let streak = s.fbm3(Vec3::new(q.x, q.y, along), Vec3::new(0.012, 0.012, 0.6), 4, 0.6, 415);
        let (early, dark) = if self.oak { (hex(0x8f6e49), hex(0x5f4229)) } else { (hex(0xb08a57), hex(0x7e4f28)) };
        let mut c = early.lerp(dark, late * lerp(0.6, 1.0, year)) * (1.0 + 0.10 * fiber + 0.08 * streak);
        c = c.lerp(hex(0x4a2d1a), (knot * 0.75).min(0.85));
        // Weather washes the soft early wood out and leaves silver ridges.
        let old = self.age * (1.0 - new);
        let sun = (old * (0.75 + 0.35 * open + 0.25 * streak)).clamp(0.0, 1.0);
        let grey = hex(0x77726a).lerp(hex(0x423c35), (0.45 * late + 0.55 * smoothstep(-0.1, 0.6, -streak) + 0.15 * fiber).clamp(0.0, 1.0));
        c = c.lerp(grey, smoothstep(0.10, 0.85, sun) * 0.92);
        // Drying opens cracks from the pith outwards, long along the grain.
        let a = from.y.atan2(from.x);
        let around = Vec2::from_angle(a) * 0.35;
        let c1 = s.noise3(Vec3::new(around.x, around.y, along), Vec3::new(0.085, 0.085, 1.1), 416);
        let live = smoothstep(0.05, 0.45, s.noise3(Vec3::new(around.x, around.y, along), Vec3::new(0.2, 0.2, 0.7), 417) + 0.3 * old);
        let wide = 0.055 * live * lerp(0.4, 1.0, old);
        let check = smoothstep(wide + 0.008, wide * 0.4, c1.abs()) * live * old * if end { smoothstep(0.004, 0.02, from.length()) } else { 1.0 };
        c = c.lerp(hex(0x1f1813), check * 0.9);
        let _ = n;
        let height = (late - 0.4) * lerp(0.0001, 0.0009, old) + fiber * 0.0003 * (0.4 + old) - check * 0.007 + knot * 0.0006;
        Look { color: c, height, rough: lerp(0.62, 0.90, old), metal: 0.0, grip: check, ..Look::default() }
    }
}
pub fn generate_timber(p: &Timber) -> Piece {
    let clock = Clock::start();
    let (l, a, b) = p.axes();
    let long = p.size[l];
    let half = Vec2::new(p.size[a], p.size[b]) * 0.5;
    let axis = |k: usize| Vec3::from_array(std::array::from_fn(|i| if i == k { 1.0 } else { 0.0 }));
    let (xa, xb, xl) = (axis(a), axis(b), axis(l));
    let sp = Space::solid(p.seed, 0.004);
    let mut r = Rng::new(p.seed as u64 ^ 0xbea3);
    let bow = Vec2::new(r.normal(), r.normal()) * long * 0.0022 * p.age;
    let lift = Vec3::Y * p.size.y * 0.5;
    let shape = |around: usize, rows: usize, rings: usize, shards: usize| -> MeshData {
        let (mut pos, mut idx): (Vec<Vec3>, Vec<u32>) = (vec![], vec![]);
        let dirs: Vec<Vec2> = (0..around).map(|k| {
            let t = (k as f32 + 0.5) / around as f32 * 4.0;
            if p.cut == Cut::Sawn {
                // Corners crowd together where the edges are, to keep them round.
                let f = t.fract() * 2.0 - 1.0;
                let f = f.signum() * f.abs().powf(0.55);
                let q = match t as i32 { 0 => Vec2::new(1.0, f), 1 => Vec2::new(-f, 1.0), 2 => Vec2::new(-1.0, -f), _ => Vec2::new(f, -1.0) };
                q * half
            } else { Vec2::from_angle(t / 4.0 * TAU) }
        }).collect();
        let facet = 5.0;
        let narrow = |q: Vec2, y: f32| {
            if p.cut != Cut::Pointed { return q }
            let tip = half.max_element() * 2.6;
            let k = ((y - (long * 0.5 - tip)) / tip).clamp(0.0, 1.0);
            let ang = (q.y.atan2(q.x) / TAU * facet).rem_euclid(1.0) - 0.5;
            let flat = (ang * TAU / facet).cos().recip();
            q * (1.0 - 0.92 * k) * lerp(1.0, flat * 0.86, smoothstep(0.0, 0.25, k))
        };
        let put = |q: Vec2, y: f32| { let t = y / long * 2.0; let c = q + bow * (1.0 - t * t); xa * c.x + xb * c.y + xl * y + lift };
        let last = |q: Vec2, e: usize| if e == 0 { -long * 0.5 - p.snap(&sp, q, 0).min(0.0) } else { long * 0.5 + p.snap(&sp, q, 1).min(0.0) };
        for i in 0..=rows {
            for d in &dirs {
                // More rows near the ends, where breaks and points are.
                let t = i as f32 / rows as f32 * 2.0 - 1.0;
                let t = t.signum() * (1.0 - (1.0 - t.abs()).powf(1.6));
                let rim = |y: f32| p.rim(&sp, d.normalize(), half, y);
                let (lo, hi) = (last(rim(-long * 0.5), 0), last(rim(long * 0.5), 1));
                let y = lerp(lo, hi, t * 0.5 + 0.5);
                pos.push(put(narrow(rim(y), y), y));
            }
        }
        let n = around as u32;
        for i in 0..rows as u32 {
            for k in 0..n {
                let (u, v) = (i * n + k, i * n + (k + 1) % n);
                idx.extend([u, v, v + n, u, v + n, u + n]);
            }
        }
        for e in 0..2 {
            let y = if e == 0 { -long * 0.5 } else { long * 0.5 };
            let mut prev = if e == 0 { 0 } else { rows as u32 * n };
            for j in 1..=rings {
                let k = 1.0 - j as f32 / rings as f32;
                let start = pos.len() as u32;
                let count = if j == rings { 1 } else { around };
                for d in dirs.iter().take(count) {
                    let q = p.rim(&sp, d.normalize(), half, y) * k;
                    let y = last(q, e);
                    pos.push(put(narrow(q, y), y));
                }
                for k in 0..n {
                    let (u, v) = (prev + k, prev + (k + 1) % n);
                    let (s, t) = if j == rings { (start, start) } else { (start + k, start + (k + 1) % n) };
                    let mut tri = |a, b, c| if a != b && b != c && a != c { if e == 0 { idx.extend([a, c, b]) } else { idx.extend([a, b, c]) } };
                    tri(u, v, t);
                    tri(u, t, s);
                }
                prev = start;
            }
        }
        // Loose slivers that still hold at one end.
        let mut r = Rng::new(p.seed as u64 ^ 0x511f);
        for e in 0..2 {
            if p.broken[e] <= 0.0 { continue }
            for _ in 0..shards {
                let q = r.disc() * half * 0.85;
                let w = half.min_element() * r.range(0.025, 0.075);
                let len = p.broken[e] * half.min_element() * r.range(0.8, 3.0);
                let sg = if e == 0 { -1.0 } else { 1.0 };
                let y = last(q, e) - sg * len * 0.4;
                let turn = Vec2::from_angle(r.range(0.0, TAU));
                let lean = Vec2::new(r.normal(), r.normal()) * len * 0.10;
                let b = pos.len() as u32;
                for (u, v) in [(1.0, 0.35), (-1.0, 0.35), (-1.0, -0.35), (1.0, -0.35)] { pos.push(put(q + turn.rotate(Vec2::new(u, v)) * w, y)) }
                pos.push(put(q + lean, (y + sg * len).clamp(-long * 0.5, long * 0.5)));
                for k in 0..4 {
                    let (u, v) = (b + k, b + (k + 1) % 4);
                    if e == 0 { idx.extend([u, b + 4, v]) } else { idx.extend([u, v, b + 4]) }
                }
            }
        }
        smooth_shaded(pos, idx)
    };
    let torn = p.broken[0] + p.broken[1] > 0.0;
    let meshes = [(56, 30, if torn { 18 } else { 3 }, 34), (32, 16, if torn { 9 } else { 2 }, 16), (16, 8, if torn { 5 } else { 1 }, 6), (8, 3, if torn { 2 } else { 1 }, 0)].into_iter().take(p.lods.clamp(1, 4) as usize).map(|(w, h, d, s)| shape(w, h, d, s)).collect();
    let g = p.grain();
    let local = |v: Vec3| { let v = v - lift; let y = v.dot(xl); let t = y / long * 2.0; (Vec2::new(v.dot(xa), v.dot(xb)) - bow * (1.0 - t * t), y) };
    // Two nails through each end, where it was fixed to something.
    let nails: Vec<(Vec3, Vec3)> = {
        let mut r = Rng::new(p.seed as u64 ^ 0xa11);
        let flat = if half.x < half.y { xa } else { xb };
        let (side, w) = if half.x < half.y { (xb, half.y) } else { (xa, half.x) };
        (0..2).flat_map(|e| [-0.45f32, 0.45].map(|s| (e, s))).filter_map(|(e, s)| {
            let at = xl * (if e == 0 { -1.0 } else { 1.0 }) * (long * 0.5 - r.range(0.05, 0.09)) + side * (s + r.normal() * 0.05) * w;
            (r.chance(p.nails) && p.cut == Cut::Sawn).then_some((at, flat))
        }).collect()
    };
    finish(meshes, p.texture_size, p.seed, &|v, n| {
        let (q, y) = local(v);
        Spot { p: v, n, uv: Vec2::new(q.x + q.y, y), edge: if p.cut == Cut::Sawn { let d = half - q.abs(); d.max_element() } else { 9.0 }, nook: 9.0, corner: None, open: 1.0, drip: 0.0, high: v.y, stone: None }
    }, &|s, q| {
        let (c, y) = local(q.p);
        let along = q.n.dot(xl).abs();
        // Everything that lies deeper than the sawn end was torn open.
        let e = (y > 0.0) as usize;
        let inside = (long * 0.5 - y.abs()) / half.min_element();
        let torn = if p.broken[e] > 0.0 { smoothstep(0.25, 0.55, along + 0.8 * smoothstep(0.12, 0.35, (half - c.abs()).min_element() / half.min_element())) * smoothstep(p.broken[e] * 4.0, p.broken[e] * 2.0, inside) } else { 0.0 };
        let mut l = p.wood(s, &g, c, y, q.n, along > 0.7, torn * p.fresh, q.open);
        for (at, up) in &nails {
            let d = q.p - lift - *at;
            let flat = d - *up * d.dot(*up);
            let r = flat.length();
            if q.n.dot(*up) > 0.7 && r < 0.12 {
                let head = smoothstep(0.0052, 0.0044, r);
                // Iron and oak make ink, which bleeds along the grain.
                let ink = (-(flat.dot(xl) / 0.035).powi(2) - ((flat - xl * flat.dot(xl)).length() / 0.006).powi(2)).exp();
                l.color = l.color.lerp(hex(0x1d1b1c), ink * 0.7).lerp(hex(0x4a2f22), head);
                l.height += head * 0.0012 - smoothstep(0.0075, 0.005, r) * (1.0 - head) * 0.0012;
                l.rough = lerp(l.rough, 0.7, head);
            }
        }
        l
    }, &p.growth, 0.3, clock)
}
