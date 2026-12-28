//! The foot of a tree. One list of roots for each tree gives one surface, and every level of detail samples that surface.
//! Lengths are in stem radii (`Foot::base` metres), heights count from level soil, and angles turn with the bark's U.
use super::*;
use crate::skin::TreeKind;
use std::f32::consts::{PI, TAU};

/// One main root. It leaves the stem, runs out, and goes under the soil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Root {
    /// Where it stands round the stem.
    pub angle: f32,
    /// Half its thickness.
    pub width: f32,
    /// How high it leaves the stem.
    pub height: f32,
    /// How far from the middle of the stem its back meets level soil.
    pub reach: f32,
    /// How steep it goes on under the soil: metres down for each metre out.
    pub dive: f32,
    /// Half the angle between its two arms. 0 is one arm.
    pub fork: f32,
    /// How far it has turned aside where it meets the soil.
    pub bend: f32,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Foot {
    pub roots: Vec<Root>,
    /// Stem radius at the soil, in metres.
    pub base: f32,
    /// How far under level soil the wood goes on.
    pub depth: f32,
    /// Above this the stem is plain and round.
    pub top: f32,
    /// Radius of the stem between the roots at the soil. Less than 1 makes deep hollows, more than 1 a soft swelling.
    pub core: f32,
    /// How softly root and stem flow into each other.
    pub soft: f32,
}
/// Steps round one ring when its length is measured.
const FINE: usize = 240;
/// The steepest slope a foot must stand on without a root end in the air: 20 degrees.
const SLOPE: f32 = 0.364;

impl Foot {
    /// `pulls` holds the big limbs: the angle each one leans to and how hard it pulls. `roots` is the public setting.
    pub(super) fn grow(kind: TreeKind, roots: f32, base: f32, pulls: &[(f32, f32)], seed: u32) -> Foot {
        let much = roots / 0.6;
        let (top, core, soft) = match kind {
            TreeKind::Oak => (6.4, 0.80, 0.13),
            TreeKind::Pine => (3.6, 1.20, 0.42),
            TreeKind::Beech => (5.0, 0.90, 0.20),
            TreeKind::Birch => (4.0, 1.00, 0.28),
        };
        let mut foot = Foot { roots: vec![], base, depth: 0.6, top, core: 1.0 + (core - 1.0) * much.min(1.3), soft };
        if roots <= 0.0 { return foot }
        let mut rng = Rng::new(seed as u64 ^ 0xf007);
        // Wind rocks a tree on one line, so it feeds the roots at both ends of that line.
        let wind = rng.f() * TAU;
        let most = pulls.iter().map(|p| p.1).fold(1e-6, f32::max);
        let near = |a: f32, b: f32| ((a - b + PI).rem_euclid(TAU) - PI).abs();
        let pull = |a: f32| {
            let limbs = pulls.iter().map(|(at, w)| w / most * (-(near(a, *at) / 0.45).powi(2)).exp()).fold(0.0, f32::max);
            0.55 * limbs + 0.45 * (a - wind).cos().powi(2)
        };
        let (n, gap) = match kind {
            TreeKind::Oak => (4 + rng.int(3), 0.72),
            TreeKind::Pine => (2 + rng.int(2), 1.10),
            TreeKind::Beech => (5 + rng.int(3), 0.60),
            TreeKind::Birch => (4 + rng.int(2), 0.75),
        };
        // The strongest pull that is left gets the next root. A little luck keeps the gaps uneven.
        let mut spots: Vec<(f32, f32)> = (0..72).map(|i| { let a = (i as f32 + rng.f()) / 72.0 * TAU; (a, pull(a) + rng.range(0.0, 0.35)) }).collect();
        spots.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut at: Vec<f32> = vec![];
        for (a, _) in &spots {
            if at.len() < n && at.iter().all(|b| near(*a, *b) > gap) { at.push(*a) }
        }
        for (i, a) in at.iter().enumerate() {
            // Rank decides most: few mighty roots, then smaller ones.
            let s = ((1.0 - i as f32 / n as f32).powf(1.3) * 0.75 + 0.25 * pull(*a) + rng.range(-0.12, 0.12)).clamp(0.0, 1.0);
            let (height, out, width) = match kind {
                TreeKind::Oak => (lerp(1.3, 3.4, s), lerp(0.45, 1.50, s), lerp(0.28, 0.46, s)),
                TreeKind::Pine => (lerp(2.2, 3.3, s), lerp(0.38, 0.80, s), lerp(0.40, 0.54, s)),
                TreeKind::Beech => (lerp(1.2, 3.4, s), lerp(0.45, 1.55, s), lerp(0.24, 0.44, s)),
                TreeKind::Birch => (lerp(0.8, 2.4, s), lerp(0.30, 1.05, s), lerp(0.24, 0.40, s)),
            };
            // One or two of an oak's roots run up the stem as ribs.
            let height = if kind == TreeKind::Oak && i < 1 + (seed % 2) as usize { height * rng.range(1.35, 1.8) } else { height };
            let forks = kind != TreeKind::Pine && s > 0.5 && rng.chance(0.75);
            foot.roots.push(Root {
                angle: *a,
                width,
                height: (height * much.sqrt() * rng.range(0.88, 1.12)).min(foot.top - 0.1),
                reach: 1.0 + out * much * rng.range(0.9, 1.1),
                dive: rng.range(2.2, 3.6),
                fork: if forks { width * rng.range(0.55, 0.80) } else { 0.0 },
                bend: rng.range(-0.32, 0.32),
            });
        }
        // Deep enough that even the longest end stays under the soil on a slope.
        while foot.roots.iter().any(|r| foot.depth < SLOPE * foot.tip(r, -foot.depth) + 0.12) { foot.depth += 0.05 }
        foot
    }
    /// How far out a root's back is at height `y`.
    fn tip(&self, r: &Root, y: f32) -> f32 {
        let t = ((r.height - y.max(0.0)) / r.height).clamp(0.0, 1.0);
        // First a low rib on the stem, then the run outwards. A tall rib still runs out only near the soil.
        let run = (r.height * RUN).max(1.8);
        let (rib, far) = (0.34 * smoothstep(0.0, 0.5, t), r.reach - INSIDE);
        let out = INSIDE + lerp(rib.min(far), far, t.powf(run));
        // At the soil line it turns down over a short knee, so it is gone soon on a slope too.
        let (level, steep, knee) = (run * (far - 0.34).max(0.0) / r.height, 1.0 / r.dive.max(0.5), 0.22);
        let y = (-y).max(0.0);
        out + y * steep + (level - steep).max(0.0) * knee * (1.0 - (-y / knee).exp())
    }
    /// The outline at height `y`: distance from the middle of the stem towards angle `a`.
    pub fn outline(&self, a: f32, y: f32) -> f32 {
        if y >= self.top || self.roots.is_empty() { return 1.0 }
        let mut out = lerp(1.0, self.core, smoothstep(self.top * 0.6, 0.0, y));
        for r in &self.roots {
            let tip = self.tip(r, y);
            let t = ((r.height - y) / r.height).clamp(0.0, 1.0);
            // No root is straight: it wavers a little on its way.
            let turn = r.angle + r.bend * t * t + 0.07 * t * (y * 2.4 + r.angle * 9.0).sin();
            let arms: &[f32] = if r.fork > 0.0 { &[-1.0, 1.0] } else { &[0.0] };
            for arm in arms {
                // The arms part on the way out, and one is always the lesser.
                let long = if *arm * r.bend > 0.0 { INSIDE + (tip - INSIDE) * 0.80 } else { tip };
                let wide = r.width * lerp(1.0, 0.78, t) * if r.fork > 0.0 { 0.86 } else { 1.0 };
                let d = (a - turn - arm * r.fork * smoothstep(0.15, 0.9, t) + PI).rem_euclid(TAU) - PI;
                out = blend(out, finger(d, long, wide), self.soft);
            }
        }
        lerp(out, 1.0, smoothstep(self.top - 0.5, self.top, y))
    }
    /// The angle of bark place `u` (0 to 1 round the stem) at each of a few heights is found from this ring.
    fn ring(&self, y: f32) -> Ring {
        let r: Vec<f32> = (0..=FINE).map(|i| self.outline(i as f32 / FINE as f32 * TAU, y)).collect();
        let mut long = vec![0.0f32];
        for i in 0..FINE {
            let step = Vec2::new((r[i] + r[i + 1]) * 0.5 * TAU / FINE as f32, r[i + 1] - r[i]).length();
            long.push(long[i] + step);
        }
        let all = long[FINE];
        // Bark place by length round the ring. A share of plain angle keeps the furrows from leaning over.
        for (i, l) in long.iter_mut().enumerate() { *l = lerp(i as f32 / FINE as f32, *l / all, EVEN) }
        Ring { long }
    }
    /// The surface itself, for bark place `u` at height `y`: angle and distance from the middle.
    pub fn at(&self, u: f32, y: f32) -> (f32, f32) {
        let a = if y >= self.top || self.roots.is_empty() { u * TAU } else { self.ring(y).angle(u) };
        (a, self.outline(a, y))
    }
    /// Sample a whole ring at once so the cumulative length table
    /// behind at() is built once at this height.
    pub(super) fn radii(&self, y: f32, out: &mut [f32]) {
        let ring = (y < self.top && !self.roots.is_empty()).then(|| self.ring(y));
        let n = out.len() as f32;
        for (x, radius) in out.iter_mut().enumerate() {
            let u = x as f32 / n;
            *radius = self.outline(ring.as_ref().map_or(u * TAU, |r| r.angle(u)), y);
        }
    }
    /// Arc length over the backs of the roots. Share the same table
    /// between levels, including levels with fewer foot rings.
    pub(super) fn bark_lengths(&self) -> [f32; 65] {
        let mut lengths = [0.; 65];
        let mut last = [Vec2::ZERO; 112];
        let step = 2.5 / 64.;
        for j in 0..=64 {
            let y = j as f32 * step / self.base;
            let ring = (y < self.top && !self.roots.is_empty()).then(|| self.ring(y));
            let mut through = [0.; 112];
            for i in 0..112 {
                let u = i as f32 / 112.;
                let a = ring.as_ref().map_or(u * TAU, |r| r.angle(u));
                let p = Vec2::from_angle(a) * self.outline(a, y) * self.base;
                through[i] = step.hypot(p.distance(last[i]));
                last[i] = p;
            }
            if j > 0 {
                // Follow the steep flanks without letting one narrow
                // notch shorten the grain everywhere around the stem.
                through.sort_unstable_by(f32::total_cmp);
                lengths[j] = lengths[j-1] + through[106];
            }
        }
        lengths
    }
    /// Metres along the bark from the top of the foot down to `y`, on the line of bark place `u`.
    pub fn along(&self, u: f32, y: f32) -> f32 {
        let n = 24;
        let spot = |i: usize| { let y = lerp(self.top, y, i as f32 / n as f32); let (a, r) = self.at(u, y); Vec3::new(a.cos() * r, y, a.sin() * r) };
        (0..n).map(|i| spot(i).distance(spot(i + 1))).sum::<f32>() * self.base
    }
}
/// A root starts this deep inside the stem, so it swells out of the bark without a crease.
const INSIDE: f32 = 0.76;
/// How suddenly a root turns from the stem to the soil, for each stem radius of its height.
const RUN: f32 = 1.15;
/// How far bark place follows length round the ring (1) instead of plain angle (0).
const EVEN: f32 = 0.9;
struct Ring { long: Vec<f32> }
impl Ring {
    fn angle(&self, u: f32) -> f32 {
        let i = self.long.partition_point(|l| *l <= u).clamp(1, FINE);
        let (a, b) = (self.long[i - 1], self.long[i]);
        (i as f32 - 1.0 + (u - a) / (b - a).max(1e-9)) / FINE as f32 * TAU
    }
}
/// Where a ray `d` radians beside a round-ended bar from the middle leaves that bar.
fn finger(d: f32, long: f32, wide: f32) -> f32 {
    let (s, c) = (d.sin().abs(), d.cos());
    if c <= 0.0 { return 0.0 }
    let mid = (long - wide).max(0.0);
    if mid * s < wide * c { mid * c + (wide * wide - (mid * s).powi(2)).max(0.0).sqrt() } else { wide / s }
}
/// The larger of two, with a soft valley where they meet.
fn blend(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.max(b) + h * h * k * 0.25
}
/// Bends the low rings of a finished stem along the roots. The stem must be the only thing in the mesh.
/// `rings` holds middle and radius for each ring, bottom first. Returns how many rings it moved.
pub(super) fn shape(m: &mut MeshData, foot: &Foot, rings: &[(Vec3, f32)], sides: usize, x: Vec3, give: &dyn Fn(Vec3) -> f32) -> usize {
    if foot.roots.is_empty() { return 0 }
    let row = sides + 1;
    let low = rings.iter().take_while(|r| r.0.y < foot.top * foot.base).count().min(rings.len() - 1);
    for i in 0..low {
        for k in 0..row {
            let (p, n, t) = spot(foot, rings, x, k as f32 / sides as f32, rings[i].0.y);
            let v = i * row + k;
            (m.pos[v], m.nrm[v], m.tan[v], m.aux[v].x) = (p, n, t, give(p));
        }
    }
    low
}
/// Place, normal and tangent of the finished surface.
fn spot(foot: &Foot, rings: &[(Vec3, f32)], x: Vec3, u: f32, y: f32) -> (Vec3, Vec3, glam::Vec4) {
    let middle = |y: f32| {
        let i = rings.partition_point(|r| r.0.y <= y).clamp(1, rings.len() - 1);
        let ((a, r), (b, s)) = (rings[i - 1], rings[i]);
        let t = (y - a.y) / (b.y - a.y).max(1e-6);
        (a.lerp(b, t), lerp(r, s, t))
    };
    let z = Vec3::Y.cross(x);
    let place = |u: f32, y: f32| {
        let (a, r) = foot.at(u.rem_euclid(1.0), y / foot.base);
        let (p, size) = middle(y);
        p + (x * a.cos() + z * a.sin()) * r * size
    };
    let (eu, ey) = (0.006, 0.03 * foot.base);
    let round = place(u + eu, y) - place(u - eu, y);
    let up = place(u, y + ey) - place(u, y - ey);
    let n = round.cross(up).normalize_or(Vec3::Y);
    let t = (round - n * round.dot(n)).normalize_or(x);
    let p = place(u, y);
    let n = if n.dot(p - middle(y).0) < 0.0 { -n } else { n };
    (p, n, t.extend(if n.cross(t).dot(up) > 0.0 { -1.0 } else { 1.0 }))
}
/// Twice the columns in the lowest `strips` strips, so a root is round. The last strip closes onto the plain stem without a gap.
pub(super) fn refine(m: &mut MeshData, foot: &Foot, rings: &[(Vec3, f32)], sides: usize, strips: usize, x: Vec3, give: &dyn Fn(Vec3) -> f32) {
    let old = std::mem::take(&mut m.idx);
    let cut = strips * sides * 6;
    m.idx.extend_from_slice(&old[cut..]);
    let mut made = std::collections::BTreeMap::new();
    for (q, quad) in old[..cut].chunks_exact(6).enumerate() {
        let (ring, k) = (q / sides, q % sides);
        let (a0, a1, b1, b0) = (quad[0], quad[1], quad[2], quad[5]);
        let mut half = |m: &mut MeshData, a: u32, b: u32, ring: usize| *made.entry((a, b)).or_insert_with(|| {
            let (p, n, t) = spot(foot, rings, x, (k as f32 + 0.5) / sides as f32, rings[ring].0.y);
            let uv = (m.uv[a as usize] + m.uv[b as usize]) * 0.5;
            // The buried copy of the soil ring has V running downhill.
            let t = t.truncate().extend(m.tan[a as usize].w);
            m.push(p, n, uv, t, Vec2::new(give(p), 1.0))
        });
        let a = half(m, a0, a1, ring);
        if ring + 1 < strips {
            let b = half(m, b0, b1, ring + 1);
            m.idx.extend([a0, a, b, a0, b, b0, a, a1, b1, a, b1, b]);
        } else {
            m.idx.extend([a0, a, b0, a, b1, b0, a, a1, b1]);
        }
    }
}
