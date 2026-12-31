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
    /// Half its width where it leaves the stem.
    pub width: f32,
    /// How high it leaves the stem.
    pub height: f32,
    /// How far from the middle of the stem its back meets level soil.
    pub reach: f32,
    /// How steep it goes on under the soil: metres down for each metre out.
    pub dive: f32,
    /// Half the angle between its two arms, which part near the soil. 0 is one arm.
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
    /// Radius between the roots at the soil. The whole stem swells this far.
    pub core: f32,
    /// How softly laid roots and the stem flow into each other.
    pub soft: f32,
    /// How strong the flare of an oak or a pine is. 0 for kinds whose roots are laid against the stem one by one.
    flare: f32,
    /// The flat tongue at the end of a swelling: its share of the reach, and its width as a share of the root's.
    tongue: (f32, f32),
}
/// Steps round one ring when its length is measured.
const FINE: usize = 240;
/// The steepest slope a foot must stand on without a root end in the air: 20 degrees.
const SLOPE: f32 = 0.364;

/// How far out a foot may reach at a strong setting. Two roots that melt together would run out without end.
/// It fades in between a setting of 1 and 1.25. From three quarters of the way on, the foot comes ever closer to the limit but never gets there. A longer reach always stays the longer one, so nothing is cut flat and no waist appears.
fn ceiling(roots: f32, out: f32) -> f32 {
    let limit = 1.05 + 5.0 * roots / 0.6;
    let from = 0.75 * limit;
    if roots <= 1.0 || out <= from { return out }
    let room = limit - from;
    lerp(out, from + room * (1.0 - (-(out - from) / room).exp()), smoothstep(1.0, 1.25, roots))
}

impl Foot {
    /// `pulls` holds the big limbs: the angle each one leans to and how hard it pulls. `roots` is the public setting.
    pub(super) fn grow(kind: TreeKind, roots: f32, base: f32, pulls: &[(f32, f32)], seed: u32) -> Foot {
        let roots = roots.clamp(0.0, 2.0);
        let mut foot = match kind {
            TreeKind::Oak | TreeKind::Pine => Foot::flared(kind == TreeKind::Oak, roots, base, pulls, seed, 1.0),
            _ => Foot::laid(kind == TreeKind::Beech, roots, base, pulls, seed),
        };
        if roots <= 0.0 { foot.roots.clear() }
        // Deep enough that even the longest end stays under the soil on a slope.
        for _ in 0..200 {
            let far = (0..FINE).map(|i| foot.outline(i as f32 / FINE as f32 * TAU, -foot.depth)).fold(0.0, f32::max);
            let need = SLOPE * far + 0.12;
            if foot.depth >= need { break }
            foot.depth = need + 0.01;
        }
        foot
    }
    /// Oak and pine: one broad flare, and each root is a soft swelling in it. With `vary` 0 all roots are alike and stand evenly.
    fn flared(oak: bool, roots: f32, base: f32, pulls: &[(f32, f32)], seed: u32, vary: f32) -> Foot {
        let own = |even: f32, own: f32| lerp(even, own, vary);
        let mut foot = Foot { roots: vec![], base, depth: 0.6, top: if oak { 6.0 } else { 5.0 }, core: 1.0 + own(0.38, if oak { 0.30 } else { 0.28 }) * roots, soft: 0.0, flare: roots, tongue: if oak { (0.135 * vary, 0.6) } else { (0.14 * vary, 0.55) } };
        let mut rng = Rng::new(seed as u64 ^ 0xf007);
        let pull = pull(pulls, rng.f() * TAU);
        // A pine has five roots, rarely six. With four, one often stands alone in front like a toe.
        let n = if oak { 5 + rng.int(2) } else { 5 + rng.chance(0.1) as usize };
        let loose = if oak { 0.27 } else { 0.20 };
        // One root goes where the tree pulls hardest, and the others share the rest of the round.
        let first = (0..72).map(|i| i as f32 / 72.0 * TAU).max_by(|a, b| pull(*a).total_cmp(&pull(*b))).unwrap() + rng.range(-0.2, 0.2);
        let mut at: Vec<(f32, f32)> = (0..n).map(|i| {
            let a = first + (i as f32 + vary * rng.range(-loose, loose)) / n as f32 * TAU;
            (a, pull(a) + rng.range(0.0, 0.35))
        }).collect();
        // The strongest pull feeds the strongest root. One or two are strong, one is weak.
        at.sort_by(|a, b| b.1.total_cmp(&a.1));
        let two = rng.chance(0.6);
        let forks = oak && vary > 0.0 && rng.chance(0.8);
        let bends = 1 + rng.int(2);
        let places: Vec<f32> = at.iter().map(|a| a.0).collect();
        // Above a setting of 1 an oak's roots grow only in step with it, or two that melt together run out without end.
        let much = if oak { roots.min(1.0) } else { roots };
        for (i, (angle, _)) in at.into_iter().enumerate() {
            let weak = i == n - 1;
            let big = if i == 0 { rng.range(1.3, 1.5) } else if weak { rng.range(0.35, 0.5) } else if i == 1 && two { rng.range(1.0, 1.25) } else { rng.range(0.65, 0.95) };
            let k = (big - 0.35) / 1.15;
            // A pine's side roots stay short: five long ones make the way round the soil so long that the bark stretches.
            let size = if oak { big } else {
                let (a, b) = if i == 0 { (1.0, 1.1) } else if weak { (0.32, 0.44) } else if i == 1 && two { (0.70, 0.82) } else { (0.42, 0.62) };
                rng.range(a, b)
            };
            let width = own(0.36, (if oak { 0.27 + 0.12 * k } else { 0.29 + 0.08 * k }) * rng.range(0.92, 1.08));
            let fork = if forks && i == 0 { 0.34 } else { 0.0 };
            let turned = i >= forks as usize && i < forks as usize + bends && !weak;
            // More than this, and the bark would fold over beside the root.
            let bend = rng.range(0.55, 0.8) * width * if rng.chance(0.5) { 1.0 } else { -1.0 } * if turned { vary } else { 0.0 };
            // On a pine it turns to the side with more room. Two roots that turn to each other melt into one flap.
            let room = |way: f32| places.iter().map(|b| ((b - angle) * way).rem_euclid(TAU)).filter(|d| *d > 1e-4).fold(TAU, f32::min);
            let bend = if oak { bend } else if room(1.0) > room(-1.0) { bend.abs() } else { -bend.abs() };
            let long = own(0.875, size) * roots * (1.75 + 1.6 * much) * (1.0 + if fork == 0.0 { foot.tongue.0 } else { 0.0 });
            foot.roots.push(Root { angle, width, height: FADE * own(1.25, (if oak { 0.95 + 0.65 * k } else { 1.15 + 0.5 * k }) * rng.range(0.9, 1.12)), reach: foot.core + long, dive: 1.0 / (SINK * (foot.core + long - 1.0)).max(0.01), fork, bend });
        }
        foot
    }
    /// Beech and birch: roots like fingers, laid against the stem and melted into it.
    fn laid(beech: bool, roots: f32, base: f32, pulls: &[(f32, f32)], seed: u32) -> Foot {
        let much = roots / 0.6;
        let (top, core, soft) = if beech { (5.0, 0.05, 0.30) } else { (4.0, 0.14, 0.42) };
        let mut foot = Foot { roots: vec![], base, depth: 0.6, top, core: 1.0 + core * much.min(1.3), soft: soft * much.min(1.0), flare: 0.0, tongue: (0.0, 1.0) };
        let mut rng = Rng::new(seed as u64 ^ 0xf007);
        let pull = pull(pulls, rng.f() * TAU);
        let (n, gap) = if beech { (5 + rng.int(3), 0.60) } else { (4 + rng.int(2), 0.75) };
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
            let (height, out, width) = if beech { (lerp(1.5, 3.6, s), lerp(0.75, 1.55, s), lerp(0.24, 0.44, s)) } else { (lerp(1.2, 2.8, s), lerp(0.50, 1.05, s), lerp(0.24, 0.40, s)) };
            let forks = rng.chance(0.75) && s > 0.5 && beech;
            foot.roots.push(Root {
                angle: *a,
                width,
                height: (height * much.sqrt() * rng.range(0.88, 1.12)).clamp(1.0, foot.top - 0.1),
                reach: 1.0 + out * much * rng.range(0.9, 1.1),
                dive: rng.range(2.2, 3.6),
                fork: if forks { width * rng.range(0.70, 1.0) } else { 0.0 },
                bend: rng.range(-0.32, 0.32),
            });
        }
        foot
    }
    /// How far out the back of a laid root is at height `y`.
    fn tip(&self, r: &Root, y: f32) -> f32 {
        let t = ((r.height - y.max(0.0)) / r.height).clamp(0.0, 1.0);
        // First a low rib on the stem, then the run outwards. A tall rib still runs out only near the soil, and there it lies down flat.
        let run = (r.height * RUN).max(1.8);
        let far = r.reach - INSIDE;
        let low = (far * 0.4).min(0.34);
        let rib = low * smoothstep(0.0, 0.5, t);
        let out = INSIDE + lerp(rib, far, lerp(t.powf(run), (-y.max(0.0) / FLAT).exp(), LAST));
        // At the soil line it turns down over a short knee, so it is gone soon on a slope too.
        let (level, steep, knee) = (((1.0 - LAST) * run / r.height + LAST / FLAT) * (far - low).max(0.0), 1.0 / r.dive.max(0.5), 0.22);
        let y = (-y).max(0.0);
        // A root that hardly leaves the stem doesn't run on under the soil either.
        let fade = ((r.reach - 1.0) / 0.4).clamp(0.0, 1.0);
        out + fade * (y * steep + (level - steep).max(0.0) * knee * (1.0 - (-y / knee).exp()))
    }
    /// The outline at height `y`: distance from the middle of the stem towards angle `a`.
    pub fn outline(&self, a: f32, y: f32) -> f32 {
        if y >= self.top || self.roots.is_empty() { return 1.0 }
        if self.flare > 0.0 { return self.swollen(a, y) }
        // A swelling keeps curving outwards into the soil.
        let mut out = 1.0 + (self.core - 1.0) * (1.0 - y / (self.top * 0.9)).max(0.0).powf(2.3);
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
                let d = (a - turn - arm * r.fork * smoothstep(0.5, 1.0, t) + PI).rem_euclid(TAU) - PI;
                out = blend(out, finger(d, long, wide), self.soft);
            }
        }
        lerp(out, 1.0, smoothstep(self.top - 0.5, self.top, y))
    }
    /// The outline of an oak or a pine. Every part of it only grows on the way down, so the stem never has a waist.
    fn swollen(&self, a: f32, y: f32) -> f32 {
        let (above, under) = (y.max(0.0), (-y).max(0.0));
        let part = |r: &Root, out: f32| {
            // It turns aside with the way out, not with the height: so a lower outline always holds the one above.
            let turn = r.angle + r.bend * (out - 1.0) / (r.reach - 1.0).max(1e-6);
            let d = (a - turn + PI).rem_euclid(TAU) - PI;
            let bell = |d: f32, wide: f32| (-(d / wide).powi(2)).exp();
            let e = (-above * FADE / r.height).exp();
            let main = (1.75 * e + 1.6 * self.flare * e * e) / (1.75 + 1.6 * self.flare) * bell(d, r.width);
            let long = r.reach - self.core;
            if r.fork > 0.0 {
                // Two arms part near the soil, and one is the lesser.
                long * (0.62 * main + (-above / 0.55).exp() * (0.61 * bell(d - r.fork, 0.17) + 0.44 * bell(d + r.fork * 1.1, 0.15)))
            } else {
                // The end lies down in a flat tongue.
                let (share, wide) = self.tongue;
                long * (main + share * (-above / 0.35).exp() * bell(d, r.width * wide)) / (1.0 + share)
            }
        };
        let fixed = 1.0 + (self.core - 1.0) * (-above / 1.25).exp() + self.roots.iter().filter(|r| r.bend == 0.0).map(|r| part(r, 1.0)).sum::<f32>();
        let bent = || self.roots.iter().filter(|r| r.bend != 0.0);
        let mut out = fixed;
        if bent().next().is_some() {
            let (mut lo, mut hi) = (fixed, fixed + bent().map(|r| (r.reach - self.core) * 1.01).sum::<f32>());
            for _ in 0..22 {
                let mid = (lo + hi) * 0.5;
                if fixed + bent().map(|r| part(r, mid)).sum::<f32>() > mid { lo = mid } else { hi = mid }
            }
            out = (lo + hi) * 0.5;
        }
        let out = ceiling(self.flare, out);
        // Under the soil it turns down over a short knee.
        let out = out + (out - 1.0) * (SINK * under + 0.12 * (1.0 - (-under / 0.12).exp()));
        lerp(out, 1.0, smoothstep(self.top - 1.0, self.top, y))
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
    /// Keep the whole flare in the unique piece. Unusually tall roots
    /// still fit by spreading the same rows over a longer surface.
    pub(super) fn bark_end(&self, oak: bool) -> f32 {
        let end = self.base * self.top;
        if oak { end } else { end.max(2.5) }
    }
    pub(super) fn bark_lengths(&self) -> [f32; 65] {
        let mut lengths = [0.; 65];
        let mut last = [Vec2::ZERO; 112];
        let step = self.bark_end(true) / 64.;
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
                // Large flares would spend too many rows on the toes.
                // Favour the middle of the flare with no change of pitch
                // at either end. The bake and all levels share this curve.
                let t = (j as f32 - 0.5) / 64.;
                let middle = smoothstep(0.10, 0.25, t) * (1. - smoothstep(0.55, 0.70, t));
                let weight = 1. + 0.32 * middle * smoothstep(0.36, 0.52, self.base);
                lengths[j] = lengths[j-1] + through[106] * weight;
            }
        }
        lengths
    }
    /// Metres along the bark from the top of the foot down to `y`, on the line of bark place `u`.
    pub fn along(&self, u: f32, y: f32) -> f32 {
        Surface::new(self).along(u, y)
    }
}
/// A laid root starts this deep inside the stem, so it swells out of the bark without a crease.
const INSIDE: f32 = 0.76;
/// How suddenly a laid root turns from the stem to the soil, for each stem radius of its height.
const RUN: f32 = 1.15;
/// Height over which a laid root lies down flat at the soil, and the share of its reach it gains there.
const FLAT: f32 = 0.35;
const LAST: f32 = 0.10;
/// Where a swelling leaves the stem to the eye, it has faded this many times by e.
const FADE: f32 = 3.6;
/// How far a swelling goes on outwards under the soil, for each radius down.
const SINK: f32 = 0.12;
/// Angle between two directions.
fn near(a: f32, b: f32) -> f32 { ((a - b + PI).rem_euclid(TAU) - PI).abs() }
/// How hard the tree pulls towards an angle. Wind rocks a tree on one line, so it feeds the roots at both ends of that line.
fn pull(pulls: &[(f32, f32)], wind: f32) -> impl Fn(f32) -> f32 + '_ {
    let most = pulls.iter().map(|p| p.1).fold(1e-6, f32::max);
    move |a| {
        let limbs = pulls.iter().map(|(at, w)| w / most * (-(near(a, *at) / 0.45).powi(2)).exp()).fold(0.0, f32::max);
        0.55 * limbs + 0.45 * (a - wind).cos().powi(2)
    }
}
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
    let k = k.max(1e-4);
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.max(b) + h * h * k * 0.25
}
/// The surface with its rings remembered: many corners share one height.
pub(super) struct Surface<'a> { foot: &'a Foot, rings: Kept<Ring>, lines: Kept<Vec<(Vec3, f32)>> }
type Kept<T> = std::cell::RefCell<std::collections::BTreeMap<u32, std::rc::Rc<T>>>;
impl<'a> Surface<'a> {
    pub fn new(foot: &'a Foot) -> Self { Surface { foot, rings: Default::default(), lines: Default::default() } }
    pub(super) fn at(&self, u: f32, y: f32) -> (f32, f32) {
        if y >= self.foot.top || self.foot.roots.is_empty() { return (u * TAU, 1.0) }
        let ring = self.rings.borrow_mut().entry(y.to_bits()).or_insert_with(|| self.foot.ring(y).into()).clone();
        let a = ring.angle(u);
        (a, self.foot.outline(a, y))
    }
    /// See `Foot::along`.
    pub fn along(&self, u: f32, y: f32) -> f32 {
        let top = self.foot.top;
        let place = |y: f32| { let (a, r) = self.at(u, y); Vec3::new(a.cos() * r, y, a.sin() * r) };
        // Every height is measured on the same line, in steps that get small near the soil. So two rings never disagree.
        let height = |i: usize| if i <= 64 { top * (1.0 - i as f32 / 64.0).powf(1.8) } else { (i - 64) as f32 * -0.1 };
        let line = self.lines.borrow_mut().entry(u.to_bits()).or_insert_with(|| {
            let mut line = vec![(place(top), 0.0f32)];
            for i in 1..=64 + (self.foot.depth / 0.1).ceil() as usize {
                let (p, (q, l)) = (place(height(i)), line[i - 1]);
                line.push((p, l + p.distance(q)));
            }
            line.into()
        }).clone();
        let i = line.partition_point(|(p, _)| p.y > y);
        if i == 0 { return (top - y) * self.foot.base }
        (line[i - 1].1 + line[i - 1].0.distance(place(y))) * self.foot.base
    }
}
/// Bends the low rings of a finished stem along the roots. The stem must be the only thing in the mesh.
/// `rings` holds middle and radius for each ring, bottom first. Returns how many rings it moved.
pub(super) fn shape(m: &mut MeshData, face: &Surface, rings: &[(Vec3, f32)], sides: usize, x: Vec3, give: &dyn Fn(Vec3) -> f32) -> usize {
    let foot = face.foot;
    if foot.roots.is_empty() { return 0 }
    let row = sides + 1;
    // The ring at the top belongs to the plain stem on every level, also when rounding puts it a hair lower. Bark is counted from there.
    let low = rings.iter().take_while(|r| r.0.y < foot.top * foot.base - 0.001).count().min(rings.len() - 1);
    for i in 0..low {
        for k in 0..row {
            let (p, n, t) = spot(face, rings, x, k as f32 / sides as f32, rings[i].0.y);
            let v = i * row + k;
            (m.pos[v], m.nrm[v], m.tan[v], m.aux[v].x) = (p, n, t, give(p));
        }
    }
    low
}
/// Place, normal and tangent of the finished surface.
fn spot(face: &Surface, rings: &[(Vec3, f32)], x: Vec3, u: f32, y: f32) -> (Vec3, Vec3, glam::Vec4) {
    let foot = face.foot;
    let middle = |y: f32| {
        let i = rings.partition_point(|r| r.0.y <= y).clamp(1, rings.len() - 1);
        let ((a, r), (b, s)) = (rings[i - 1], rings[i]);
        let t = (y - a.y) / (b.y - a.y).max(1e-6);
        (a.lerp(b, t), lerp(r, s, t))
    };
    let z = Vec3::Y.cross(x);
    let place = |u: f32, y: f32| {
        let (a, r) = face.at(u.rem_euclid(1.0), y / foot.base);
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
/// More columns near the soil, so a root is round. `more` holds how many times the stem's columns each ring gets, bottom first:
/// 4, 2 or 1, and never more than a step of two at once, so no strip has a gap. Returns bark place and ring of each new corner.
pub(super) fn refine(m: &mut MeshData, face: &Surface, rings: &[(Vec3, f32)], sides: usize, more: &[usize], x: Vec3, give: &dyn Fn(Vec3) -> f32) -> Vec<(u32, f32, usize)> {
    let strips = more.len() - 1;
    let old = std::mem::take(&mut m.idx);
    let cut = strips * sides * 6;
    m.idx.extend_from_slice(&old[cut..]);
    let mut made = std::collections::BTreeMap::new();
    let mut new = vec![];
    for (q, quad) in old[..cut].chunks_exact(6).enumerate() {
        let (ring, k) = (q / sides, q % sides);
        let mut edge = |m: &mut MeshData, a: u32, b: u32, ring: usize| -> Vec<u32> {
            let n = more[ring];
            (0..=n).map(|j| if j == 0 { a } else if j == n { b } else {
                *made.entry((a, b, j)).or_insert_with(|| {
                    let t = j as f32 / n as f32;
                    let u = (k as f32 + t) / sides as f32;
                    let (p, nn, tan) = spot(face, rings, x, u, rings[ring].0.y);
                    // V turns back below soil. Preserve the sign of this
                    // edge, including the buried copy of the soil ring.
                    let tan = tan.truncate().extend(m.tan[a as usize].w);
                    let i = m.push(p, nn, m.uv[a as usize].lerp(m.uv[b as usize], t), tan, Vec2::new(give(p), 1.0));
                    new.push((i, u, ring));
                    i
                })
            }).collect()
        };
        let (low, high) = (edge(m, quad[0], quad[1], ring), edge(m, quad[5], quad[2], ring + 1));
        for j in 0..high.len() - 1 {
            if low.len() == high.len() {
                // The shorter diagonal follows a crease instead of bridging it.
                let (a, b, c, d) = (low[j], low[j + 1], high[j + 1], high[j]);
                let far = |a: u32, b: u32| m.pos[a as usize].distance_squared(m.pos[b as usize]);
                m.idx.extend(if far(a, c) <= far(b, d) { [a, b, c, a, c, d] } else { [a, b, d, b, c, d] });
            } else {
                let l = &low[2 * j..];
                m.idx.extend([l[0], l[1], high[j], l[1], high[j + 1], high[j], l[1], l[2], high[j + 1]]);
            }
        }
    }
    new
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Without its variation the foot is the old one, which judges liked: five or so equal swellings, evenly round.
    #[test]
    fn the_ceiling_comes_in_softly() {
        for i in 0..=100 {
            let roots = 1.0 + i as f32 * 0.01;
            let (limit, mut last) = (1.05 + 5.0 * roots / 0.6, 0.0);
            for j in 0..=600 {
                let out = 1.0 + j as f32 * 0.05;
                let now = ceiling(roots, out);
                assert!(now > last || now == last && out > 2.0 * limit, "setting {roots}: {out} becomes {now}, not more than {last}");
                assert!(now <= out && (roots < 1.25 || now <= limit), "setting {roots}: {out} becomes {now}");
                // A hundredth more of the setting moves no foot by more than a twentieth.
                assert!((now - ceiling(roots + 0.01, out)).abs() < 0.05 * out, "setting {roots}: a foot of {now} jumps to {}", ceiling(roots + 0.01, out));
                last = now;
            }
        }
        assert_eq!(ceiling(1.0, 40.0), 40.0);
        assert_eq!(ceiling(0.6, 40.0), 40.0);
    }
    #[test]
    fn an_even_foot_is_the_old_foot() {
        for (oak, seed) in [(true, 1), (true, 2), (false, 1), (false, 2)] {
            for roots in [0.3f32, 0.6, 1.0] {
                let foot = Foot::flared(oak, roots, 0.3, &[(1.0, 1.0), (4.0, 0.5)], seed, 0.0);
                let n = foot.roots.len() as f32;
                let mut at: Vec<f32> = foot.roots.iter().map(|r| r.angle.rem_euclid(TAU)).collect();
                at.sort_by(f32::total_cmp);
                assert!(at.windows(2).all(|w| (w[1] - w[0] - TAU / n).abs() < 1e-3));
                for i in 0..360 {
                    for j in 0..=40 {
                        let (a, y) = (i as f32 / 360.0 * TAU, j as f32 / 10.0);
                        let t = (-y / 1.25).exp() * roots;
                        let lobe: f32 = at.iter().map(|b| 0.875 * (-(near(a, *b) / 0.36).powi(2)).exp()).sum();
                        let old = 1.0 + t * (0.38 + 1.75 * lobe) + t * t * 1.6 * lobe;
                        assert!((foot.outline(a, y) - old).abs() < 0.002, "{} instead of {old} at height {y}", foot.outline(a, y));
                    }
                }
            }
        }
    }
    /// With four roots, one of a pine's often stands alone in front like a toe. So there are five or six, and each one shows at the soil.
    #[test]
    fn a_pine_has_five_roots_or_six() {
        let mut six = 0;
        for seed in 0..1000 {
            let pulls = [(seed as f32, 1.0), (seed as f32 * 2.4, 0.7), (seed as f32 * 0.9, 0.4)];
            let foot = Foot::grow(TreeKind::Pine, [0.3, 0.6, 1.0, 1.5][seed % 4], 0.24, &pulls[..seed % 3 + 1], seed as u32);
            let n = foot.roots.len();
            assert!(n == 5 || n == 6, "seed {seed}: {n} roots");
            six += n - 5;
            let ring: Vec<f32> = (0..720).map(|i| foot.outline(i as f32 / 720.0 * TAU, 0.0)).collect();
            let backs = (0..720).filter(|i| ring[*i] > ring[(i + 719) % 720] && ring[*i] >= ring[(i + 1) % 720]).count();
            assert!(backs >= 5, "seed {seed}: only {backs} of {n} roots show at the soil");
        }
        assert!((50..200).contains(&six), "{six} of 1000 pines have six roots");
    }
}
