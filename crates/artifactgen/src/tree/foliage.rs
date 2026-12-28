//! Paints sprigs, leaves, reeds and beard moss into one cut-out texture. A tree has too many leaves to model each.
use crate::mesh::*;
use crate::rock::bake::bleed;
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Leafage {
    Pine,
    Oak,
    Beech,
    Birch,
    /// Small glossy leaves for hedges and shrubs.
    Hedge,
    /// One leaf in each picture.
    Ivy,
    /// Blades (slots 0..12) and seed heads (12..16).
    Reed,
    /// Hanging threads of moss and beard lichen.
    Beard,
}
/// Pictures on one texture: four across and four down.
pub(super) const SIDE: usize = 4;
pub(super) const SLOTS: usize = SIDE * SIDE;
/// Pine and oak keep the first ten pictures for close by. The other six show
/// a whole twig, for the few large cards of a tree further away.
pub(super) const NEAR: usize = 10;
impl Leafage {
    /// Width and length of what one picture shows, in metres.
    pub(super) fn span(self) -> Vec2 {
        match self {
            Self::Pine => Vec2::new(0.225, 0.30),
            Self::Oak => Vec2::new(0.47, 0.46),
            Self::Beech => Vec2::new(0.28, 0.38),
            Self::Birch => Vec2::new(0.22, 0.34),
            Self::Hedge => Vec2::new(0.13, 0.17),
            Self::Ivy => Vec2::new(0.075, 0.075),
            Self::Reed => Vec2::new(0.026, 0.9),
            Self::Beard => Vec2::new(0.11, 0.40),
        }
    }
    fn colors(self) -> (Vec3, Vec3, f32) {
        // Young, old, and how much light comes through.
        match self {
            Self::Pine => (hex(0x677d49), hex(0x44583e), 0.10),
            Self::Oak => (hex(0x5f7534), hex(0x3f5527), 0.30),
            Self::Beech => (hex(0x64803a), hex(0x40602a), 0.38),
            Self::Birch => (hex(0x71863c), hex(0x4f6a2e), 0.38),
            Self::Hedge => (hex(0x55702f), hex(0x2f4a20), 0.20),
            Self::Ivy => (hex(0x4b662f), hex(0x263f1f), 0.14),
            Self::Reed => (hex(0x75803f), hex(0x9a8a5c), 0.25),
            Self::Beard => (hex(0x7c8768), hex(0x596344), 0.30),
        }
    }
}
/// Texture coordinates in slot `k`. `u` runs -1..1 across, `v` 0..1 from the root up.
pub(super) fn slot(k: usize, u: f32, v: f32) -> Vec2 {
    Vec2::new((k % SIDE) as f32 + 0.5 + 0.47 * u, (k / SIDE) as f32 + 0.985 - 0.97 * v) / SIDE as f32
}
struct Leaf {
    at: Vec2,
    dir: Vec2,
    len: f32,
    half: f32,
    color: Vec3,
    /// How the blade leans, seen from the front.
    lean: Vec2,
    seed: u32,
    line: bool,
}
/// Preserve broad rounded lobes while there are pixels to separate them.
/// A small blade carries fewer, deeper sinuses than a close-up blade.
fn oak_width(v: f32, side: f32, seed: u32, pixels: f32) -> f32 {
    let apex = 0.54 + 0.14 * unit(hash_u32(seed));
    let x = if v < apex { v / apex } else { (1. - v) / (1. - apex) };
    let envelope = (x.clamp(0., 1.) * std::f32::consts::FRAC_PI_2).sin().sqrt();
    let detail = smoothstep(4., 28., pixels);
    let lobes = lerp(1.4, 3. + (seed % 3) as f32, detail).round();
    let drift = 0.09 * (v * 10. + unit(seed) * 6. + side * 0.5).sin();
    let phase = ((v - 0.06) / 0.86 * lobes + side * 0.065 + drift) * std::f32::consts::TAU;
    let depth = lerp(0.56, 0.36, detail) + 0.06 * (unit(seed) - 0.5);
    let notch = (0.5 + 0.5 * phase.cos()).powf(1.35);
    envelope * (1. - depth * notch * smoothstep(0.97, 0.84, v))
}

/// Half width of a leaf at `v` from stalk to tip, widest 1.
fn shape(k: Leafage, v: f32, side: f32, seed: u32) -> f32 {
    let bell = |peak: f32, a: f32| { let x = if v < peak { v / peak } else { (1.0 - v) / (1.0 - peak) }; (x.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin().powf(a) };
    match k {
        Leafage::Oak => oak_width(v, side, seed, 32.),
        Leafage::Birch => bell(0.28, 0.85) * (0.94 + 0.06 * (v * 60.0).sin()),
        Leafage::Beech => bell(0.45, 0.72),
        Leafage::Hedge => bell(0.55, 0.60),
        _ => bell(0.4, 0.8),
    }
}
fn line(out: &mut Vec<Leaf>, a: Vec2, b: Vec2, half: f32, color: Vec3) {
    out.push(Leaf { at: a, dir: (b - a).normalize_or(Vec2::Y), len: a.distance(b), half, color, lean: Vec2::ZERO, seed: 0, line: true });
}
/// How much smaller things are on a far twig, so that they keep their true size on its larger card.
fn far_scale(k: Leafage) -> f32 { if k == Leafage::Pine { 0.54 } else { 0.62 } }
/// A whole twig with many small tufts or rosettes, spread evenly with a ragged rim.
fn far_twig(k: Leafage, i: usize, r: &mut Rng, out: &mut Vec<Leaf>) {
    let pine = k == Leafage::Pine;
    let span = k.span();
    let (young, old, _) = k.colors();
    let twig = hex(0x54432f);
    let small = far_scale(k);
    let shoots = if pine { 9 } else { 13 };
    let (low, high) = if pine { (Vec2::new(-0.42, 0.30), Vec2::new(0.42, 0.93)) } else { (Vec2::new(-0.40, 0.11), Vec2::new(0.40, 0.89)) };
    // Each new bud takes the emptiest of a few places.
    let mut tips: Vec<Vec2> = vec![];
    for _ in 0..shoots {
        let mut best = (-1f32, Vec2::ZERO);
        for _ in 0..12 {
            let q = Vec2::new(r.range(low.x, high.x), r.range(low.y, high.y));
            // The twig is narrow at its root and round at its end.
            let wide = 0.44 * (((q.y + 0.06) * 1.02).clamp(0.0, 1.0) * std::f32::consts::PI).sin().sqrt();
            if q.x.abs() > wide { continue }
            let q = q * span;
            let room = tips.iter().map(|t| t.distance(q)).fold(1.0, f32::min);
            if room > best.0 { best = (room, q) }
        }
        if best.0 > 0.0 { tips.push(best.1) }
    }
    tips.sort_by(|a, b| a.y.total_cmp(&b.y));
    let age = r.f();
    let mut blades = vec![];
    // One leader carries all side twigs.
    let lean = r.range(-0.07, 0.07);
    let leader = |y: f32| Vec2::new(lean * span.x * (y / span.y * 2.6).sin(), y);
    for s in 0..5 { line(out, leader(span.y * 0.15 * s as f32), leader(span.y * 0.15 * (s + 1) as f32), 0.0011, twig) }
    for (j, &tip) in tips.iter().enumerate() {
        let fork = leader((tip.y - tip.x.abs() * 0.75).clamp(tip.y * 0.25, span.y * 0.75));
        line(out, fork, tip, 0.0007, twig);
        let axis = ((tip - fork).normalize_or(Vec2::Y) + Vec2::Y * 0.35).normalize();
        let edge = |at: Vec2, d: Vec2, len: f32| {
            let end = at + d * len;
            end.x.abs() < span.x * 0.485 && end.y > 0.0 && end.y < span.y * 0.985
        };
        if pine {
            let flush = young.lerp(old, (0.55 + 0.35 * (age - 0.5) + r.range(-0.12, 0.12)).clamp(0.0, 1.0));
            // A pine carries its needles at the ends of its shoots: long soft brushes, with air and bare twig between them.
            let long = r.range(0.070, 0.110);
            let n = 38 + r.int(8);
            for q in 0..n {
                let v = (q as f32 + r.f()) / n as f32;
                let side = if q % 2 == 0 { 1.0 } else { -1.0 };
                let d = axis.rotate(Vec2::from_angle(side * lerp(0.95, 0.12, v * v) * r.range(0.7, 1.15)));
                let len = small * r.range(0.036, 0.056) * lerp(1.0, 0.8, v);
                let at = tip - axis * long * (1.0 - v);
                if at.y > 0.0 && edge(at, d, len) {
                    line(&mut blades, at, at + d * len, 0.00095, flush * r.range(0.84, 1.16));
                    // Needles stand all round the shoot, so each side faces its own way.
                    let round = axis.perp() * side * r.range(0.35, 1.25) + Vec2::new(r.normal(), r.normal()) * 0.25;
                    if let Some(l) = blades.last_mut() { l.lean = round }
                }
            }
        } else {
            let flush = if i == NEAR && j % 5 == 2 { hex(0x968143) } else { young.lerp(old, (age + r.range(-0.3, 0.3)).clamp(0.0, 1.0)) };
            let n = 4 + r.int(3);
            for q in 0..n {
                let a = 4.6 * ((q as f32 + r.f()) / n as f32 - 0.5);
                let dir = axis.rotate(Vec2::from_angle(a));
                let size = small * r.range(0.62, 1.18);
                let (len, half) = (size * 0.084, size * r.range(0.020, 0.028));
                let at = tip + dir * r.range(0.004, 0.020);
                if !edge(at, dir, len + half * 0.5) { continue }
                blades.push(Leaf { at, dir, len, half, color: flush * r.range(0.82, 1.20),
                    lean: Vec2::new(r.normal(), r.normal()) * 0.32, seed: r.u32(), line: false });
            }
        }
    }
    out.extend(blades);
}
/// What one picture holds, in metres: x across, y up from the root. Later things lie on top.
fn arrange(k: Leafage, i: usize, r: &mut Rng) -> Vec<Leaf> {
    let span = k.span();
    let (young, old, _) = k.colors();
    let mut out = vec![];
    let twig = hex(0x54432f);
    let sway = r.normal() * 0.10;
    let spine = |v: f32| Vec2::new(sway * span.x * (v * 2.6).sin(), v * span.y);
    let grown = |r: &mut Rng| { let t = r.f(); young.lerp(old, t) * r.range(0.82, 1.18) };
    match k {
        Leafage::Pine | Leafage::Oak if i >= NEAR => far_twig(k, i, r, &mut out),
        Leafage::Pine => {
            // Three short shoots, each ending in a spray of paired needles.
            let fork = spine(r.range(0.19, 0.31));
            line(&mut out, Vec2::ZERO, fork, 0.0024, twig);
            for side in [-1.0f32, 0.0, 1.0] {
                let tip = if side == 0.0 {
                    Vec2::new(r.range(-0.012, 0.012), r.range(0.205, 0.222))
                } else {
                    Vec2::new(side * r.range(0.043, 0.055), r.range(0.108, 0.154))
                };
                line(&mut out, fork, tip, 0.0016, twig);
                let axis = (tip - fork).normalize_or(Vec2::Y);
                let flush = grown(r);
                let length = r.range(0.85, 1.22);
                let spread = r.range(0.78, 1.15);
                for _ in 0..(29 + r.int(12)) {
                    let v = r.range(0.30, 1.0);
                    let at = fork.lerp(tip, v);
                    let a = r.range(-spread, spread) * (1.30 - v * 0.78) + side * 0.09;
                    let len = length * r.range(0.055, 0.087);
                    let fresh = flush.lerp(grown(r), 0.45);
                    let c = old.lerp(fresh, smoothstep(0.22, 0.88, v));
                    for delta in [0.0, r.range(0.06, 0.24)] {
                        let d = axis.rotate(Vec2::from_angle(a + delta));
                        let end = at + d * len;
                        // Keep clear air on either side of the leader.
                        let gap = if side == 0. { end.x.abs() < 0.036 } else { side * end.x > 0.045 };
                        if gap && end.x.abs() < span.x * 0.48 && end.y < span.y * 0.99 {
                            line(&mut out, at, end, 0.00102, c);
                        }
                    }
                }
            }
        }
        Leafage::Oak => {
            // A short fork with a loose rosette at the end of each shoot.
            let fork = spine(r.range(0.12, 0.25));
            line(&mut out, Vec2::ZERO, fork, 0.002, twig);
            let mut blades = Vec::new();
            let age = r.f();
            for side in [-1.0f32, 0.0, 1.0] {
                let y = if side == 0.0 { r.range(0.27, 0.34) } else { r.range(0.17, 0.27) };
                let tip = Vec2::new(side * r.range(0.090, 0.130) + fork.x * 0.25, y);
                line(&mut out, fork, tip, 0.0013, twig);
                let flush = if i == 0 && side == 1.0 { hex(0x968143) } else {
                    young.lerp(old, (age + r.range(-0.22, 0.22)).clamp(0.0, 1.0))
                };
                let n = 6 + r.int(3);
                for j in 0..n {
                    let a = side * 0.65 + 3.8 * ((j as f32 + r.f()) / n as f32 - 0.5);
                    let dir = Vec2::new(a.sin(), a.cos());
                    let base = fork.lerp(tip, r.range(0.72, 1.0));
                    let at = base + dir * r.range(0.012, 0.026);
                    line(&mut out, base, at, 0.00075, twig);
                    let size = r.range(0.60, 1.20) * 0.80;
                    let half = size * r.range(0.025, 0.037);
                    let mut len = size * 0.105;
                    // Allow for the leaf's width even when it turns almost sideways.
                    let pad = dir.perp().abs() * half;
                    let room = Vec2::new(span.x * 0.5, span.y) - pad - at;
                    let lower = Vec2::new(-span.x * 0.5, 0.0) + pad - at;
                    for axis in 0..2 {
                        if dir[axis] > 0.0 { len = len.min(room[axis] / dir[axis]) }
                        if dir[axis] < 0.0 { len = len.min(lower[axis] / dir[axis]) }
                    }
                    blades.push(Leaf { at, dir, len, half, color: flush * r.range(0.85, 1.17),
                        lean: Vec2::new(r.normal(), r.normal()) * 0.32, seed: r.u32(), line: false });
                }
            }
            out.extend(blades);
        }
        Leafage::Beech | Leafage::Birch | Leafage::Hedge => {
            let (len, wide, n) = match k { Leafage::Beech => (0.078, 0.024, 17), Leafage::Birch => (0.055, 0.020, 20), _ => (0.030, 0.0095, 30) };
            let mut blades = vec![];
            for s in 0..8 { line(&mut out, spine(s as f32 / 9.0), spine((s + 1) as f32 / 9.0), lerp(0.0020, 0.0009, s as f32 / 8.0) * if k == Leafage::Hedge { 0.6 } else { 1.0 }, twig) }
            for j in 0..n {
                let v = 0.10 + 0.68 * j as f32 / (n - 1) as f32;
                let side = if j % 2 == 0 { 1.0 } else { -1.0 };
                let a = if j == n - 1 { r.normal() * 0.2 } else { side * r.range(0.55, 1.35) };
                // Side twigs carry some of the leaves further out.
                let away = if r.chance(0.55) { r.range(0.06, 0.24) * span.x } else { 0.0 };
                let dir = Vec2::new(a.sin(), a.cos());
                let at = spine(v) + dir * away;
                line(&mut out, spine(v), at + dir * len * 0.1, 0.0007, twig);
                let s = r.log_normal(1.0, 0.16);
                let color = if r.chance(0.03) { hex(0x9a8a42) } else { grown(r) };
                blades.push(Leaf { at: at + dir * len * 0.08, dir: (dir + Vec2::new(r.normal(), r.normal()) * 0.15).normalize(), len: len * s, half: wide * s * r.range(0.6, 1.0), color, lean: Vec2::new(r.normal(), r.normal()) * 0.28, seed: r.u32(), line: false });
            }
            out.extend(blades);
        }
        Leafage::Ivy => out.push(Leaf { at: Vec2::ZERO, dir: Vec2::Y, len: span.y, half: span.x * 0.5, color: grown(r), lean: Vec2::ZERO, seed: r.u32(), line: false }),
        Leafage::Reed if i < 12 => out.push(Leaf { at: Vec2::ZERO, dir: Vec2::Y, len: span.y, half: span.x * 0.46, color: young.lerp(old, r.f().powf(1.6)) * r.range(0.8, 1.1), lean: Vec2::ZERO, seed: r.u32(), line: false }),
        Leafage::Reed => {
            // A seed head: brown-purple when young, a grey brush in winter. All in the narrow picture, so it is drawn stretched.
            let c = hex(0x6a5446).lerp(hex(0x8f8271), r.f());
            line(&mut out, Vec2::ZERO, Vec2::new(0.0, span.y * 0.9), 0.0007, c * 0.7);
            for j in 0..150 {
                let v = 0.02 + 0.86 * j as f32 / 150.0;
                let side = if j % 2 == 0 { 1.0 } else { -1.0 };
                let reach = span.x * 0.44 * (v * 3.0).min(1.0) * (1.05 - v).sqrt() * r.range(0.3, 1.0);
                line(&mut out, Vec2::new(0.0, v * span.y), Vec2::new(side * reach, (v + r.range(0.03, 0.10)) * span.y), 0.0006, c * r.range(0.7, 1.25));
            }
        }
        Leafage::Beard => {
            for _ in 0..46 {
                let mut p = Vec2::new(r.normal() * 0.22 * span.x, 0.0);
                let len = r.range(0.25, 0.97) * span.y;
                let (c, w) = (grown(r), r.range(0.0006, 0.0014));
                let mut d = 0.0;
                for _ in 0..12 {
                    d = d * 0.7 + r.normal() * 0.16;
                    let q = p + Vec2::new(d, 1.0) * len / 12.0;
                    let q = Vec2::new(q.x.clamp(-0.45 * span.x, 0.45 * span.x), q.y);
                    line(&mut out, p, q, w, c);
                    if r.chance(0.5) { line(&mut out, q, q + Vec2::new(r.normal() * 0.7, r.range(0.3, 1.0)) * 0.018, w * 0.7, c * 1.1) }
                    p = q;
                }
            }
        }
    }
    out
}
/// An ivy leaf: five lobes round the end of the stalk. Returns how far inside (0..1) and how near a vein.
fn ivy(p: Vec2, seed: u32) -> (f32, f32) {
    let q = p - Vec2::new(0.0, 0.24);
    let a = q.x.atan2(q.y);
    let r = q.length();
    let old = unit(hash_u32(seed));
    let mut reach = 0.20f32;
    let mut vein = 0f32;
    for (at, len) in [(0.0f32, 0.74), (1.05, lerp(0.50, 0.40, old)), (-1.05, lerp(0.50, 0.40, old)), (2.15, 0.30), (-2.15, 0.30)] {
        let len = len * (1.0 + 0.10 * (unit(hash_u32(seed ^ (at * 100.0) as i32 as u32)) - 0.5));
        let off = (a - at).abs();
        reach = smax(reach, len * (1.0 - (off / 0.80).powf(1.35)).max(0.0), 0.10);
        let v = Vec2::from_angle(std::f32::consts::FRAC_PI_2 - at);
        if q.dot(v) > 0.0 { vein = vein.max(smoothstep(0.022, 0.006, q.perp_dot(v).abs()) * smoothstep(len, len * 0.4, r)) }
    }
    // The stalk.
    let stalk = if q.y < 0.0 && p.y > 0.0 { smoothstep(0.022, 0.016, p.x.abs()) } else { 0.0 };
    (((reach - r) / reach.max(0.05)).max(stalk * 0.5), vein.max(stalk))
}
/// All sixteen pictures of one kind. Cut-out: alpha is 1 on the leaf and 0 beside it. The packed map's alpha says how much light passes.
pub(super) fn paint(k: Leafage, seed: u32, size: u32, tint: Vec3) -> PbrTextures {
    let n = size.next_power_of_two().clamp(256, 4096) as usize;
    let cell = n / SIDE;
    let span = k.span();
    let through = k.colors().2;
    let things: Vec<Vec<Leaf>> = (0..SLOTS).map(|i| arrange(k, i, &mut Rng::new((seed as u64) << 8 ^ i as u64 ^ 0x1eaf))).collect();
    let texel = (span.x / 0.94 / cell as f32).max(span.y / 0.97 / cell as f32);
    let dots: Vec<([u8; 4], [u8; 4], [u8; 4], bool)> = (0..n * n).into_par_iter().map(|o| {
        let (x, y) = (o % n, o / n);
        let i = y / cell * SIDE + x / cell;
        let u = (((x % cell) as f32 + 0.5) / cell as f32 - 0.5) / 0.47;
        let v = (0.985 - ((y % cell) as f32 + 0.5) / cell as f32) / 0.97;
        let p = Vec2::new(u * span.x * 0.5, v * span.y);
        let mut hit: Option<(Vec3, Vec3, f32)> = None;
        if u.abs() <= 1.0 && (0.0..=1.0).contains(&v) {
            for l in &things[i] {
                let q = p - l.at;
                let along = q.dot(l.dir) / l.len.max(1e-5);
                if !(-0.03..=1.03).contains(&along) { continue }
                let side = l.dir.perp_dot(q) * -1.0;
                if l.line {
                    // A thread thinner than a texel still has to show.
                    let half = l.half.max(texel * 0.55);
                    let half = if k == Leafage::Pine {
                        half * smoothstep(1.0, 0.90, along)
                    } else { half };
                    if side.abs() < half {
                        let t = side / half;
                        let across = Vec2::new(l.dir.y, -l.dir.x) * t * 0.7;
                        hit = Some((l.color * (1.0 - 0.25 * t.abs()), (across + l.lean).extend(0.7).normalize(), 0.7));
                    }
                    continue;
                }
                if side.abs() > l.half { continue }
                if k == Leafage::Ivy {
                    let (deep, vein) = ivy(Vec2::new(u * 0.5, v), l.seed);
                    if deep > 0.0 {
                        let patch = fbm(Vec3::new(u * 1.5, v * 3.0, i as f32 * 5.0), 4, 0.6, seed ^ 5);
                        let c = l.color * (1.0 + 0.22 * patch) * (1.0 - 0.18 * smoothstep(0.12, 0.0, deep));
                        hit = Some((c.lerp(hex(0x9aa87c), vein * 0.55), Vec3::new(noise(Vec3::new(u * 2.0, v * 4.0, i as f32), seed) * 0.35 - vein * 0.05, noise(Vec3::new(u * 2.0, v * 4.0, i as f32 + 40.0), seed) * 0.35, 1.0).normalize(), 0.42 + 0.1 * patch));
                    }
                    continue;
                }
                if k == Leafage::Reed {
                    let w = (1.0 - ((v - 0.25).max(0.0) / 0.75).powf(1.8)).max(0.0) * lerp(0.7, 1.0, smoothstep(0.0, 0.2, v));
                    if u.abs() < w * 0.92 {
                        let rib = (u * 26.0 + unit(l.seed) * 6.0).cos();
                        let dry = smoothstep(0.55, 1.0, v + 0.35 * fbm(Vec3::new(u * 2.0, v * 7.0, i as f32 * 3.0), 3, 0.6, seed) + 0.5 * (unit(hash_u32(l.seed)) - 0.5));
                        hit = Some((l.color.lerp(hex(0x8f7d58), dry) * (1.0 + 0.10 * rib) * lerp(0.7, 1.0, smoothstep(0.0, 0.3, v)), Vec3::new(-u.signum() * 0.35 + 0.15 * rib, 0.0, 1.0).normalize(), 0.62));
                    }
                    continue;
                }
                let s = side / l.half;
                if along > 0.0 && along < 1.0 && s.abs() < shape(k, along, s.signum(), l.seed) {
                    let mid = smoothstep(0.14, 0.03, s.abs());
                    let rib = ((along * if k == Leafage::Oak { 7.0 } else { 9.0 } - s.abs() * 1.4) * std::f32::consts::TAU).cos();
                    let vein = mid.max(smoothstep(0.90, 1.0, rib) * 0.5);
                    // Each half of the blade folds up a little from the midrib and puffs between its veins.
                    let across = Vec2::new(l.dir.y, -l.dir.x);
                    let tilt = across * (-s.signum() * 0.28 * (1.0 - mid)) + l.dir * (0.12 * (along * 2.0 - 1.0) + 0.06 * (rib + 1.0).sin()) + l.lean;
                    let tilt = if k == Leafage::Oak {
                        let curl = unit(l.seed) - 0.5;
                        tilt + l.dir * (curl * 1.6 * along.powi(3)) + across * (curl * s * s + 0.18 * s)
                    } else { tilt };
                    let c = l.color * (1.0 + 0.10 * noise(Vec3::new(p.x * 90.0, p.y * 90.0, i as f32), seed)) * (1.0 - 0.12 * smoothstep(0.7, 1.0, along));
                    hit = Some((c.lerp(c * 1.5 + 0.02, vein * 0.5), tilt.extend(1.0).normalize(), if k == Leafage::Hedge { 0.42 } else { 0.55 }));
                }
            }
        }
        match hit {
            Some((c, m, r)) => {
                let c = c * tint;
                let m = m * 0.5 + 0.5;
                ([to_srgb8(c.x), to_srgb8(c.y), to_srgb8(c.z), 255], [to_u8(m.x), to_u8(m.y), to_u8(m.z), 255], [255, to_u8(r), 0, to_u8(through)], true)
            }
            None => ([0; 4], [128, 128, 255, 255], [255, 150, 0, 0], false),
        }
    }).collect();
    let mut full: Vec<bool> = dots.iter().map(|d| d.3).collect();
    let cut = full.clone();
    let mut maps = [0, 1, 2].map(|k| dots.iter().flat_map(|d| [d.0, d.1, d.2][k]).collect::<Vec<u8>>());
    let [a, b, c] = &mut maps;
    bleed(&mut [a, b, c], &mut full, n);
    a.chunks_exact_mut(4).zip(&cut).for_each(|(t, c)| t[3] = if *c { 255 } else { 0 });
    let [a, b, c] = maps;
    let mut albedo = Tex::new(n as u32, n as u32, TexKind::Color, a);
    if matches!(k, Leafage::Pine | Leafage::Oak) { spray_mips(&mut albedo, k, &things, tint) } else { keep_cover(&mut albedo) }
    PbrTextures { albedo, normal: Tex::new(n as u32, n as u32, TexKind::Normal, b), orm: Tex::new(n as u32, n as u32, TexKind::Linear, c) }
}
fn oak_scores(score: &mut [f32], mip: &mut [u8], n: usize, sprays: &[Vec<Leaf>], tint: Vec3) {
    let span = Leafage::Oak.span();
    let cell = n / SIDE;
    let metres = span / (cell as f32 * Vec2::new(0.94, 0.97));
    for (o, value) in score.iter_mut().enumerate() {
        let (x, y) = (o % n, o / n);
        let i = y / cell * SIDE + x / cell;
        let p = (Vec2::new((x % cell) as f32, (y % cell) as f32) + 0.5) * metres;
        let p = Vec2::new(p.x - 0.5 * cell as f32 * metres.x, 0.985 * cell as f32 * metres.y - p.y);
        for leaf in &sprays[i] {
            let q = p - leaf.at;
            let t = q.dot(leaf.dir);
            let across = leaf.dir.perp_dot(q);
            if t < -metres.x || t > leaf.len + metres.x || across.abs() > leaf.half + metres.x { continue }
            let v = (t / leaf.len.max(1e-6)).clamp(0., 1.);
            let half = if leaf.line { leaf.half.max(metres.x * 0.30) } else {
                leaf.half * oak_width(v, -across.signum(), leaf.seed, leaf.len / metres.y)
            };
            let d = (half - across.abs()).min(t).min(leaf.len - t) / metres.x;
            // From afar the leaves come first; bare wood would turn the crown brown.
            let d = if leaf.line && (i >= NEAR || cell <= 32) { d - 0.45 } else { d };
            if d > *value {
                *value = d;
                let rgb = leaf.color * tint;
                mip[4 * o..4 * o + 3].copy_from_slice(&rgb.to_array().map(to_srgb8));
            }
        }
    }
}

/// A box filter joins subpixel needles into lobes. Thin the same set of
/// shoots progressively and keep the selected needles about one pixel wide.
fn spray_mips(tex: &mut Tex, kind: Leafage, sprays: &[Vec<Leaf>], tint: Vec3) {
    let side = tex.size as usize;
    let mut areas = [0usize; SLOTS];
    for (o, p) in tex.mips[0].chunks_exact(4).enumerate() {
        if p[3] >= 128 { areas[o / side / (side / SIDE) * SIDE + o % side / (side / SIDE)] += 1 }
    }
    let covered: usize = areas.iter().sum();
    let span = kind.span();
    let (base, smaller) = tex.mips.split_first_mut().unwrap();
    for (index, mip) in smaller.iter_mut().enumerate() {
        let level = index + 1;
        let n = side >> level;
        let cell = n / SIDE;
        let want = (covered as f64 * (n * n) as f64 / (side * side) as f64).round() as usize;
        // Thin far twigs and dense near sprays must not take each other's area.
        let alone = cell >= 8;
        let mut score = vec![-100.; n * n];
        if cell >= 4 && kind == Leafage::Oak {
            oak_scores(&mut score, mip, n, sprays, tint);
        } else if cell >= 4 {
            let scale = Vec2::new(0.94, -0.97) * cell as f32 / span;
            for (i, spray) in sprays.iter().enumerate() {
                let offset = Vec2::new((i % SIDE) as f32 + 0.5, (i / SIDE) as f32 + 0.985) * cell as f32;
                for (j, needle) in spray.iter().enumerate() {
                    let stem = needle.half < 0.0008 || needle.half > if i >= NEAR { 0.00105 } else { 0.0013 };
                    let rank = unit(hash_u32((i * 1024 + j) as u32 ^ 0x62b7));
                    let keep = if i >= NEAR { 0.022 } else { 0.0052 };
                    if !stem && rank > keep * cell as f32 { continue }
                    let a = offset + needle.at * scale;
                    // Give selected tips a little extra reach when they
                    // would otherwise be swallowed by neighbouring strokes.
                    let d = needle.dir * needle.len * scale;
                    let reach = if stem { 0. } else { (0.90 * unit(hash_u32(j as u32 ^ 713))).min(d.length() * 0.25) };
                    let d = d + d.normalize_or_zero() * reach;
                    let b = a + d;
                    let lo = (a.min(b) - 2.).as_uvec2();
                    let hi = (a.max(b) + 2.).min(Vec2::splat(n as f32 - 1.)).as_uvec2();
                    for y in lo.y..=hi.y {
                        for x in lo.x..=hi.x {
                            if x as usize / cell != i % SIDE || y as usize / cell != i / SIDE { continue }
                            let p = Vec2::new(x as f32, y as f32) + 0.5 - a;
                            let t = (p.dot(d) / d.length_squared()).clamp(0., 1.);
                            let distance = (p - d * t).length();
                            let value = if stem { -0.11 } else { 0.04 - 0.08 * t } - distance;
                            let o = y as usize * n + x as usize;
                            if value > score[o] {
                                score[o] = value;
                                let rgb = needle.color * tint;
                                mip[o * 4..o * 4 + 3].copy_from_slice(&rgb.to_array().map(to_srgb8));
                            }
                        }
                    }
                }
            }
        } else {
            // Less than four pixels per spray. Keep the densest cells.
            let step = side / n;
            for (o, pixel) in mip.chunks_exact_mut(4).enumerate() {
                let x = o % n * step;
                let y = o / n * step;
                let mut color = Vec3::ZERO;
                let mut count = 0;
                for row in y..y + step {
                    let start = (row * side + x) * 4;
                    for p in base[start..start + 4 * step].chunks_exact(4) {
                        if p[3] < 128 { continue }
                        color += hex((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32);
                        count += 1;
                    }
                }
                score[o] = count as f32 / (step * step) as f32;
                if count > 0 { pixel[..3].copy_from_slice(&(color / count as f32).to_array().map(to_srgb8)) }
            }
        }
        // Do not let an extended tip join the spray in the next cell
        // under bilinear sampling. Reserve a gutter while it fits.
        if cell >= 8 {
            for (o, v) in score.iter_mut().enumerate() {
                let (x, y) = (o % cell, o / n % cell);
                if x == 0 || x + 1 == cell || y == 0 || y + 1 == cell { *v = -100. }
            }
        }
        // Select exactly the nearest representable area. A continuous
        // shoulder allows linear filtering on both sides of the cut.
        let gain = if cell < 4 { 4. } else if kind == Leafage::Pine { 1.85 } else { 1.4 };
        let mut choose = |mut order: Vec<usize>, want: usize| {
            if want == 0 || want >= order.len() {
                for o in order { mip[4 * o + 3] = if want == 0 { 0 } else { 255 } }
                return
            }
            let (_, pivot, _) = order.select_nth_unstable_by(want, |&a, &b| score[b].total_cmp(&score[a]).then(a.cmp(&b)));
            let edge = score[*pivot];
            for (rank, o) in order.into_iter().enumerate() {
                let a = to_u8(0.5 + (score[o] - edge) * gain);
                mip[4 * o + 3] = if rank < want { a.max(128) } else { a.min(127) };
            }
        };
        if alone {
            let mut due = 0f64;
            for (i, area) in areas.iter().enumerate() {
                due += *area as f64 * (n * n) as f64 / (side * side) as f64;
                let take = due.round().max(0.);
                due -= take;
                let (x, y) = (i % SIDE * cell, i / SIDE * cell);
                choose((0..cell * cell).map(|o| (y + o / cell) * n + x + o % cell).collect(), take as usize);
            }
        } else { choose((0..n * n).collect(), want) }
    }
}

/// Smaller copies of a cut-out blur its alpha, and the tree goes bald in the distance. This keeps the share above one half.
pub(super) fn keep_cover(t: &mut Tex) {
    let share = |m: &[u8], cut: f32| m.chunks_exact(4).filter(|p| p[3] as f32 >= cut).count() as f32 * 4.0 / m.len() as f32;
    let want = share(&t.mips[0], 128.0);
    for m in t.mips.iter_mut().skip(1).filter(|m| m.len() >= 64) {
        let (mut lo, mut hi) = (1.0f32, 255.0f32);
        for _ in 0..10 {
            let c = (lo + hi) * 0.5;
            if share(m, c) > want { lo = c } else { hi = c }
        }
        let k = 128.0 / hi;
        m.chunks_exact_mut(4).for_each(|p| p[3] = (p[3] as f32 * k).min(255.0) as u8);
    }
}
