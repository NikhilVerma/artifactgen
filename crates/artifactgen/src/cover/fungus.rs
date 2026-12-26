//! Mushrooms. A cap is an outline spun round an axis, then warped by growth.
//!
//! The nine cap outlines, the gill layout, the stem outline and the way a clump is pushed apart are ported from Infinigen
//! (Copyright (c) 2023, Princeton University, BSD 3-Clause, by Lingjie Mei). See THIRD_PARTY.md.
//! Ageing, colours, sizes, pores, warts and slug bites are ours.
use super::leaf::Tissue;
use super::parts::Builder;
use super::species::CoverParams;
use crate::util::*;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Fungus {
    /// Boletus edulis: a brown bun on a fat stem, pores below.
    PennyBun,
    /// Amanita muscaria: scarlet with white warts.
    FlyAgaric,
    /// Cantharellus cibarius: a yellow funnel with ridges that run down the stem.
    Chanterelle,
    /// Mycena galericulata: small grey bells on thin stems.
    Bonnet,
    /// Hypholoma fasciculare: crowded yellow clumps.
    SulphurTuft,
    /// Macrolepiota procera: tall, scaly, with a ring.
    Parasol,
}
impl Fungus {
    pub const ALL: [Fungus; 6] = [Self::PennyBun, Self::FlyAgaric, Self::Chanterelle, Self::Bonnet, Self::SulphurTuft, Self::Parasol];
}

/// Outline of a cap, as mycologists name them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Cap {
    Campanulate,
    Conical,
    Convex,
    Depressed,
    Flat,
    Funnel,
    Ovate,
    Umbilicate,
    Umbonate,
}
impl Cap {
    pub const ALL: [Cap; 9] = [Self::Campanulate, Self::Conical, Self::Convex, Self::Depressed, Self::Flat, Self::Funnel, Self::Ovate, Self::Umbilicate, Self::Umbonate];
    /// Anchors from rim to crown: distance from the axis and height, as shares of the rim's radius.
    fn anchors(self, r: &mut Rng) -> Vec<(f32, f32)> {
        let k = 1.0 / 0.15;
        let mut g = |a: f32, b: f32| r.range(a, b) * k;
        match self {
            Self::Campanulate => vec![(1.0, 0.0), (0.98, g(0.03, 0.05)), (0.60, g(0.10, 0.12)), (0.30, g(0.16, 0.19)), (0.0, 0.2 * k)],
            Self::Conical => { let z = g(0.2, 0.3); vec![(1.0, 0.0), (0.07, z), (0.0, z)] }
            Self::Convex => { let z = g(0.14, 0.16); vec![(1.0, 0.0), (0.955, 0.30 * z), (0.80, g(0.60, 0.68) / k * z), (0.45, 0.91 * z), (0.0, z)] }
            Self::Depressed => { let z = g(0.03, 0.05); vec![(1.0, 0.0), (0.80, g(0.06, 0.08)), (0.0, z)] }
            Self::Flat => { let z = g(0.05, 0.07); vec![(1.0, 0.0), (0.80, z), (0.0, z)] }
            Self::Funnel => { let z = g(0.05, 0.09); vec![(1.0, 0.0), (0.93, g(0.005, 0.01)), (0.50, -0.42 * z), (0.0, -z)] }
            Self::Ovate => { let z = g(0.2, 0.3); vec![(1.0, 0.0), (0.60, 0.8 * z), (0.07, z), (0.0, z)] }
            Self::Umbilicate => { let z = g(0.03, 0.05); vec![(1.0, 0.0), (0.80, g(0.02, 0.04)), (0.13, z - 0.02 * k), (0.0, z - 0.04 * k)] }
            Self::Umbonate => { let z = g(0.05, 0.07); let top = z + g(0.02, 0.04); vec![(1.0, 0.0), (0.80, z - 0.01 * k), (0.40, z), (0.13, top), (0.0, top)] }
        }
    }
    /// The outline as evenly spaced points, crown first.
    fn outline(self, r: &mut Rng) -> [Vec2; N + 1] {
        let mut a: Vec<Vec2> = self.anchors(r).into_iter().rev().map(Vec2::from).collect();
        // The far side of the cap mirrors this one, which makes the crown smooth.
        a.insert(0, Vec2::new(-a[1].x, a[1].y));
        a.push(a[a.len() - 1] * 2.0 - a[a.len() - 2]);
        let mut fine = vec![];
        for w in a.windows(4) {
            let knot = |p: Vec2, q: Vec2| p.distance(q).sqrt().max(1e-3);
            let (d0, d1, d2) = (knot(w[0], w[1]), knot(w[1], w[2]), knot(w[2], w[3]));
            // Tangents of a centripetal curve: it never loops, however uneven the anchors.
            let m1 = (w[2] - w[1]) + ((w[1] - w[0]) / d0 - (w[2] - w[0]) / (d0 + d1)) * d1;
            let m2 = (w[2] - w[1]) + ((w[3] - w[2]) / d2 - (w[3] - w[1]) / (d1 + d2)) * d1;
            for i in 0..24 {
                let t = i as f32 / 24.0;
                let (t2, t3) = (t * t, t * t * t);
                fine.push(w[1] * (2.0 * t3 - 3.0 * t2 + 1.0) + m1 * (t3 - 2.0 * t2 + t) + w[2] * (3.0 * t2 - 2.0 * t3) + m2 * (t3 - t2));
            }
        }
        fine.push(Vec2::new(1.0, 0.0));
        let mut len = vec![0f32];
        for w in fine.windows(2) {
            len.push(len[len.len() - 1] + w[0].distance(w[1]));
        }
        let all = len[len.len() - 1];
        std::array::from_fn(|i| {
            let s = all * i as f32 / N as f32;
            let k = len.partition_point(|l| *l < s).clamp(1, len.len() - 1);
            fine[k - 1].lerp(fine[k], ((s - len[k - 1]) / (len[k] - len[k - 1]).max(1e-6)).clamp(0.0, 1.0)).max(Vec2::new(0.0, -9.0))
        })
    }
}
const N: usize = 40;

/// How one kind grows. Lengths in metres, for a full-grown one.
struct Habit {
    young: (Cap, f32),
    old: (Cap, f32),
    radius: f32,
    stem: f32,
    /// Stem radius at the top and at the foot.
    thick: (f32, f32),
    clump: (usize, usize),
    gills: usize,
    /// Gill depth, and how far they run down the stem, as shares of the cap radius.
    depth: f32,
    run: f32,
    /// How wavy the rim gets with age, and how uneven the outline.
    wave: f32,
    lobes: f32,
    rim: f32,
}
fn habit(f: Fungus) -> Habit {
    use Cap::*;
    match f {
        Fungus::PennyBun => Habit { young: (Convex, 0.92), old: (Convex, 0.60), radius: 0.056, stem: 0.085, thick: (0.0165, 0.0255), clump: (1, 2), gills: 0, depth: 0.20, run: 0.0, wave: 0.14, lobes: 0.26, rim: 0.034 },
        Fungus::FlyAgaric => Habit { young: (Convex, 1.05), old: (Convex, 0.36), radius: 0.055, stem: 0.125, thick: (0.0062, 0.0105), clump: (1, 3), gills: 120, depth: 0.15, run: 0.0, wave: 0.13, lobes: 0.15, rim: 0.045 },
        Fungus::Chanterelle => Habit { young: (Umbilicate, 0.9), old: (Funnel, 0.9), radius: 0.029, stem: 0.036, thick: (0.0056, 0.0042), clump: (2, 5), gills: 52, depth: 0.050, run: 0.80, wave: 0.46, lobes: 0.62, rim: 0.050 },
        Fungus::Bonnet => Habit { young: (Campanulate, 0.95), old: (Campanulate, 0.58), radius: 0.0165, stem: 0.070, thick: (0.0014, 0.0018), clump: (3, 8), gills: 40, depth: 0.20, run: 0.0, wave: 0.10, lobes: 0.10, rim: 0.018 },
        Fungus::SulphurTuft => Habit { young: (Convex, 0.95), old: (Convex, 0.55), radius: 0.0195, stem: 0.062, thick: (0.0025, 0.0030), clump: (10, 22), gills: 70, depth: 0.15, run: 0.0, wave: 0.24, lobes: 0.30, rim: 0.045 },
        Fungus::Parasol => Habit { young: (Ovate, 0.85), old: (Umbonate, 0.72), radius: 0.088, stem: 0.205, thick: (0.0052, 0.0072), clump: (1, 1), gills: 150, depth: 0.12, run: 0.0, wave: 0.07, lobes: 0.06, rim: 0.022 },
    }
}

pub const COLS: usize = 4;
// Slots: 0-5 cap seen from above, 6-7 underside as a disc (young, old), 8-9 gill, 10-12 stem, 13 ring, 14 wart, 15 flesh.
const UNDER: usize = 6;
const GILL: usize = 8;
const STEM: usize = 10;
const RING: usize = 13;
const WART: usize = 14;

/// 1 where a slug has eaten the skin. The mesh and the picture ask the same question, so dent and colour agree.
fn bite(p: &CoverParams, full: usize, d: Vec2) -> f32 {
    let n = noise(Vec3::new(d.x * 2.3, d.y * 2.3, full as f32 * 5.1 + p.seed as f32 % 97.0), 611) + 0.07 * noise(Vec3::new(d.x * 11.0, d.y * 11.0, full as f32), 612);
    smoothstep(0.0, 0.07, n - 0.86 + 0.42 * p.damage)
}

/// One cap, in shares of its radius. Height 0 is the rim.
struct Shape {
    top: [Vec2; N + 1],
    h: Habit,
    /// Stem radius where it meets the cap.
    foot: f32,
    old: f32,
}
impl Shape {
    /// 0 crown .. 1 rim. Beyond 1 the margin rolls under.
    fn skin(&self, t: f32) -> Vec2 {
        if t > 1.0 {
            let q = ((t - 1.0) / ROLL).min(1.0) * PI;
            return Vec2::new(1.0 + 0.4 * self.h.rim * q.sin(), -0.5 * self.h.rim * (1.0 - q.cos()));
        }
        let f = t.max(0.0) * N as f32;
        let k = (f as usize).min(N - 1);
        self.top[k].lerp(self.top[k + 1], f - k as f32)
    }
    fn over(&self, r: f32) -> f32 {
        let k = self.top.partition_point(|q| q.x < r).clamp(1, N);
        let (a, b) = (self.top[k - 1], self.top[k]);
        lerp(a.y, b.y, ((r - a.x) / (b.x - a.x).max(1e-5)).clamp(0.0, 1.0))
    }
    /// Edge of the gills or mouth of the pores, and the flesh they hang from.
    fn under(&self, r: f32) -> (f32, f32) {
        let x = ((1.0 - r) / (1.0 - self.foot)).clamp(0.0, 1.0);
        let flesh = 0.018 + 0.16 * x * x;
        let deep = self.h.depth * smoothstep(0.0, 0.22, x) * if self.h.run > 0.0 { smoothstep(1.02, 0.80, x) } else { lerp(1.0, 0.45, smoothstep(0.72, 1.0, x)) };
        let hang = if self.h.run > 0.0 { self.h.run * (0.45 * x.powf(1.2) + 0.55 * x.powi(5)) } else { self.h.depth * lerp(0.25, if self.h.gills == 0 { 0.8 } else { 0.35 }, self.old) * (x * PI).sin() - 0.05 * x };
        let low = (-self.h.rim - hang).min(self.over(r) - flesh - deep);
        (low, low + deep)
    }
}
/// The part of the cap's texture radius that the rolled margin takes.
const ROLL: f32 = 0.07;

struct One {
    at: Vec3,
    root: Vec3,
    age: f32,
    size: f32,
    tall: f32,
    rng: Rng,
}
/// Mushrooms of one clump come from one spot, at different ages. Caps push each other aside.
fn clump(p: &CoverParams, h: &Habit, rng: &mut Rng) -> Vec<One> {
    let n = ((h.clump.0 + rng.int(h.clump.1 - h.clump.0 + 1)) as f32 * p.density).round().max(1.0) as usize;
    let old = rng.range(0.25, 0.75);
    let mut all: Vec<One> = (0..n)
        .map(|i| {
            let mut r = rng.fork();
            let age = (old + if h.clump.1 > 6 { 0.30 } else { 0.24 } * r.normal() + 0.5 * (p.dryness - 0.25)).clamp(0.02, 1.0);
            let size = h.radius * p.width * lerp(0.42, 1.08, age.powf(0.7)) * r.log_normal(1.0, 0.13);
            let tall = h.stem * p.height * lerp(0.55, 1.05, age.sqrt()) * r.log_normal(1.0, 0.13);
            let turn = i as f32 * 2.4 + r.normal() * 0.5;
            let d = Vec3::new(turn.cos(), 0.0, turn.sin());
            let at = d * h.radius * 0.9 * (i as f32).sqrt() * r.range(0.6, 1.0) + Vec3::Y * tall;
            One { at, root: Vec3::ZERO, age, size, tall, rng: r }
        })
        .collect();
    for _ in 0..40 {
        for i in 0..n {
            for k in 0..i {
                let gap = all[i].at - all[k].at;
                // Caps at different heights may overlap, as roof tiles do.
                let need = (all[i].size + all[k].size) * if gap.y.abs() > 0.45 * all[i].size.min(all[k].size) { 0.78 } else { 1.04 };
                let flat = Vec3::new(gap.x, 0.0, gap.z);
                let d = flat.length();
                if d < need {
                    let push = flat / d.max(1e-5) * (need - d) * 0.5;
                    all[i].at += push;
                    all[k].at -= push;
                }
            }
        }
    }
    let mid = all.iter().map(|o| Vec3::new(o.at.x, 0.0, o.at.z)).sum::<Vec3>() / n as f32;
    // Tufted kinds share one foot. Others stand on their own.
    let close = if h.clump.1 > 6 { 0.05 } else { 0.88 };
    for o in &mut all {
        o.at -= mid;
        let flat = Vec3::new(o.at.x, 0.0, o.at.z);
        o.root = flat * close + Vec3::new(o.rng.normal(), 0.0, o.rng.normal()) * h.thick.1 * 0.5;
        // A crowded cap further out sits lower.
        o.at.y = (o.tall * o.tall - (flat - o.root).length_squared()).max(o.tall * o.tall * 0.3).sqrt();
    }
    all
}

pub fn build(p: &CoverParams, rng: &mut Rng, b: &mut Builder) {
    b.cols = COLS;
    b.sway = 0.0;
    let h = habit(p.fungus);
    for (i, o) in clump(p, &h, rng).into_iter().enumerate() {
        b.flip(i as u32 ^ p.seed);
        mushroom(p, o, b);
    }
}

fn mushroom(p: &CoverParams, o: One, b: &mut Builder) {
    let mut r = o.rng;
    let h = habit(p.fungus);
    let (young, old) = (p.cap.unwrap_or(h.young.0).outline(&mut r), p.cap.unwrap_or(h.old.0).outline(&mut r));
    // No two open alike: some stay domed, some flatten early.
    let open = (smoothstep(0.1, 0.95, o.age) + 0.16 * r.normal()).clamp(-0.1, 1.25);
    let squash = r.log_normal(1.0, 0.13);
    let top: [Vec2; N + 1] = std::array::from_fn(|i| Vec2::new(young[i].x, young[i].y * h.young.1).lerp(Vec2::new(old[i].x, old[i].y * h.old.1), open) * Vec2::new(1.0, squash));
    // A young stem is as thick as a grown one, so it looks stout.
    let grow = lerp(0.78, 1.0, o.age) * (o.size / (h.radius * lerp(0.42, 1.08, o.age.powf(0.7)))) * p.width.sqrt() / p.width;
    let (thin, foot) = (h.thick.0 * grow * r.log_normal(1.0, 0.1), h.thick.1 * grow * r.log_normal(1.0, 0.12) * if p.fungus == Fungus::PennyBun { lerp(1.35, 1.0, o.age) } else { 1.0 });
    // A trumpet widens into its cap.
    let throat = if h.run > 0.0 { 1.45 } else { 1.0 };
    let s = Shape { top, foot: (thin * throat / o.size).min(0.6), h, old: o.age };
    let h = &s.h;
    let size = o.size;
    // The stem leaves the ground at a slant and then turns up. The cap stays nearly level, so its spores can fall.
    let bend = Vec3::new(o.at.x, o.at.y * r.range(0.35, 0.6), o.at.z) + Vec3::new(r.normal(), 0.0, r.normal()) * o.tall * 0.085;
    let base = o.root - Vec3::Y * 0.012;
    let curve = |v: f32| base * ((1.0 - v) * (1.0 - v)) + bend * (2.0 * v * (1.0 - v)) + o.at * (v * v);
    let axis = |v: f32| ((bend - base) * (1.0 - v) + (o.at - bend) * v).normalize_or(Vec3::Y);
    let up = (axis(1.0) * 0.45 + Vec3::Y * 0.55 + Vec3::new(r.normal(), 0.0, r.normal()) * 0.10 * lerp(0.5, 1.3, o.age)).normalize();
    let (ux, uz) = basis(up);
    let (_, joint) = s.under(s.foot);
    let mid = o.at - up * (joint * size);
    let sd = r.range(0.0, 90.0);
    let slot = r.int(6);
    let full = slot + b.page * COLS * super::leaf::ROWS;
    let spin = r.range(0.0, TAU);
    let (press, knock) = (r.range(0.0, TAU), 1.6 * r.f().powi(2));
    // A few rims split as they spread.
    let tears: Vec<(f32, f32)> = (0..r.int(4)).map(|_| (r.range(0.0, TAU), r.range(0.05, 0.24) * o.age * (0.5 + p.damage))).collect();
    // Growth is uneven all the way round. Everything on the cap goes through this.
    let warp = |a: f32, r: f32, y: f32| -> Vec3 {
        let c = Vec3::new(a.cos(), a.sin(), sd);
        let lob = 1.0 + (h.lobes * noise(c * Vec3::new(1.1, 1.1, 1.0), 613) + 0.35 * h.lobes * noise(c * Vec3::new(2.7, 2.7, 1.0), 614)) * r * r;
        let wave = (h.wave * noise(c * Vec3::new(1.5, 1.5, 1.0) + Vec3::Z * 7.0, 615) + 0.4 * h.wave * noise(c * Vec3::new(3.6, 3.6, 1.0) + Vec3::Z * 7.0, 616)) * r.powi(3) * lerp(0.25, 1.0, o.age);
        let split = tears.iter().map(|(at, deep)| { let d = ((a - at + PI).rem_euclid(TAU) - PI).abs(); deep * (1.0 - d / 0.09).max(0.0) }).fold(0f32, f32::max) * smoothstep(0.6, 1.0, r);
        let shag = if p.fungus == Fungus::Parasol { 0.035 * noise(c * Vec3::new(17.0, 17.0, 1.0), 651) * smoothstep(0.92, 1.0, r) } else { 0.0 };
        let lob = lob * (1.0 - split + shag);
        mid + (ux * a.cos() + uz * a.sin()) * (r * lob * size) + up * ((y + wave) * size)
    };
    let skin = |t: f32, a: f32| {
        let q = s.skin(t);
        let rho = t / (1.0 + ROLL);
        let d = Vec2::new((a - spin).cos(), (a - spin).sin()) * rho;
        let dent = 0.030 * noise(Vec3::new(q.x * a.cos() * 1.9, q.x * a.sin() * 1.9, sd), 617) + 0.0022 * noise(Vec3::new(q.x * a.cos() * 7.0, q.x * a.sin() * 7.0, sd), 618);
        // Something leaned on it, or it grew against a neighbour.
        let lean = (q.x * (a - press).cos() - 0.62).max(0.0);
        let dent = dent - knock * lean * lean;
        (warp(a, q.x, q.y + (dent - 0.055 * bite(p, full, d)) * smoothstep(1.02, 0.85, t)), d)
    };
    let q = b.detail.sqrt();
    let n = |x: f32, least: usize| ((x * q).round() as usize).max(least);
    // A wavy rim needs more points.
    let around = n((if size < 0.03 { 34.0 } else { 48.0 }) * (1.0 + 1.6 * h.wave), 9);
    b.surface(around, n(if size < 0.03 { 16.0 } else { 22.0 }, 5), slot, up, &|x, y| {
        // More rows near the rim, where the skin turns under.
        let (pos, d) = skin((1.0 + ROLL) * (1.0 - (1.0 - y).powf(1.35)), x * TAU);
        (pos, Vec2::new(d.x, 0.5 + 0.5 * d.y), 1.0)
    });
    let lamella = h.gills > 0 && b.detail > 0.5;
    let below = UNDER + (o.age > 0.55) as usize;
    b.surface(around, n(9.0, 3), below, -up, &|x, y| {
        let (a, r) = (x * TAU, lerp(1.0, s.foot * 0.8, y));
        let (low, flesh) = s.under(r);
        let d = Vec2::new(a.cos(), a.sin()) * r;
        (warp(a, r, if lamella { flesh } else { low }), Vec2::new(d.x, 0.5 + 0.5 * d.y), if lamella && h.run == 0.0 { 0.22 } else if h.run > 0.0 { lerp(0.6, 1.0, smoothstep(0.4, 1.0, y)) } else { lerp(0.72, 0.5, y) })
    });
    if lamella {
        let count = ((h.gills as f32 * (size / h.radius).powf(0.35)) / 4.0).round() as usize * 4;
        for i in 0..count {
            let id = hash3(i as i32, slot as i32, (sd * 100.0) as i32, 619);
            let a0 = (i as f32 + if h.run > 0.0 { 1.0 } else { 0.4 } * (unit(id) - 0.5)) / count as f32 * TAU;
            // One in two reaches the stem. The rest fill the widening gaps.
            let from = if h.run > 0.0 { [s.foot * 0.9, 0.52, 0.36, 0.58] } else { [s.foot * 0.9, 0.72, 0.45, 0.74] }[i % 4] + if i % 4 > 0 { 0.10 * (unit(hash_u32(id)) - 0.5) } else { 0.0 };
            let forked = h.run > 0.0 && i % 2 == 1;
            let m = n(7.0, 4);
            b.surface(m, 1, GILL + (o.age > 0.55) as usize, ux * -a0.sin() + uz * a0.cos(), &|x, y| {
                let r = lerp(from, 0.992, x);
                let (low, flesh) = s.under(r);
                let end = if from > s.foot { smoothstep(0.0, if h.run > 0.0 { 0.5 } else { 0.16 }, x) } else { 1.0 };
                let sway = if h.run > 0.0 { 0.050 } else { 0.018 } * noise(Vec3::new(r * 5.0, i as f32 * 0.35, sd), 620) / r.max(0.2);
                // Chanterelle ridges fork: the short ones lean into a neighbour.
                let lean = if forked { TAU / count as f32 * smoothstep(0.35, 0.0, x) * 0.9 } else { 0.0 };
                (warp(a0 + sway + lean, r, lerp(flesh + 0.004, lerp(flesh, low, end * if h.run > 0.0 { 0.55 + 0.6 * unit(hash_u32(id ^ 9)) } else { 1.0 }), y)), Vec2::new(y * 1.8 - 0.9, x), if h.run > 0.0 { lerp(1.0, lerp(0.55, 0.75, y), smoothstep(s.foot, s.foot + 0.45, r)) } else { lerp(0.25, 0.68, y) })
            });
        }
    }
    let bulb = p.fungus == Fungus::FlyAgaric || p.fungus == Fungus::Parasol;
    let belly = r.log_normal(1.12, 0.12);
    let stem_r = |v: f32| {
        let mut t = lerp(foot, thin, smoothstep(0.0, 1.0, v.powf(0.7)));
        if p.fungus == Fungus::PennyBun {
            t *= 1.0 + (belly - 0.9) * (v * PI).sin() * (1.0 - v);
        }
        if bulb {
            t += foot * 0.95 * (-((v - 0.09) / 0.075).powi(2)).exp();
        }
        if p.fungus == Fungus::FlyAgaric {
            // The veil leaves broken rings on the bulb.
            t += foot * 0.16 * (v * 150.0).sin().max(0.0) * smoothstep(0.24, 0.18, v) * smoothstep(0.08, 0.12, v);
        }
        t * lerp(1.0, 0.72, smoothstep(0.05, 0.0, v)) * lerp(1.0, throat, smoothstep(0.35, 1.0, v).powi(2))
    };
    let tube = STEM + r.int(3);
    let stem_at = |v: f32, a: f32, more: f32| {
        let d = axis(v);
        let e = (Vec3::X - d * d.x).normalize_or(Vec3::Z);
        let f = d.cross(e);
        let c = Vec3::new(a.cos(), a.sin(), v * o.tall / foot * 0.35 + sd);
        curve(v) + (e * a.cos() + f * a.sin()) * (stem_r(v) * (1.0 + (0.12 * noise(c, 621) + 0.05 * noise(c * Vec3::new(2.5, 2.5, 1.0), 622)) * smoothstep(1.0, 0.8, v)) * lerp(1.0, 0.94, smoothstep(0.9, 1.0, v)) + more)
    };
    b.surface(n(if foot > 0.004 { 22.0 } else { 10.0 }, 5), n(if bulb { 34.0 } else { 16.0 }, 5), tube, Vec3::ZERO, &|x, v| {
        // Dark just under the cap and at the soil.
        let shade = lerp(0.45, 1.0, smoothstep(0.0, 0.18, v)) * lerp(1.0, if h.run > 0.0 { 1.0 } else { 0.55 }, smoothstep(0.62, 1.0, v));
        (stem_at(v, x * TAU, 0.0), Vec2::new(x * 2.0 - 1.0, v), shade)
    });
    if h.run > 0.0 && b.detail > 0.5 {
        // The ridges run on down the stem, each as far as it likes, and lean into one another.
        let count = (h.gills as f32 * (size / h.radius).powf(0.35) / 4.0).round() as usize * 4;
        for i in 0..count {
            let id = hash3(i as i32, slot as i32, (sd * 100.0) as i32, 619);
            let a0 = (i as f32 + unit(id) - 0.5) / count as f32 * TAU;
            let far = lerp(0.08, 0.50, unit(hash_u32(id ^ 5)).powi(2));
            let lean = (unit(hash_u32(id ^ 6)) - 0.5) * 0.5;
            let tall = 0.045 * size * lerp(0.5, 1.2, unit(hash_u32(id ^ 7)));
            b.surface(n(7.0, 3), 2, GILL, ux * -a0.sin() + uz * a0.cos(), &|x, y| {
                let v = 1.0 - far * x;
                let a = a0 + lean * x + (y - 0.5) * 0.10;
                let d = axis(v);
                let e = ux * a.cos() + uz * a.sin();
                let e = (e - d * e.dot(d)).normalize_or(ux);
                // It starts level with the gill it continues, swells a little and fades.
                let up = 0.26 * tall * (x.clamp(0.0, 1.0).powf(0.55) * PI).sin() * (1.0 - (2.0 * y - 1.0).powi(2));
                (curve(v) + e * (stem_r(v) * lerp(0.94, 1.0, smoothstep(1.0, 0.9, v)) + up), Vec2::new(y * 1.8 - 0.9, x), 1.0)
            });
        }
    }
    if bulb && o.age > 0.22 {
        // The veil that covered the gills hangs down the stem as a skirt.
        let (from, drop, flare) = if p.fungus == Fungus::Parasol { (0.68, 0.008, 0.0095) } else { (0.80, 0.021, 0.0050) };
        let g = size / h.radius;
        let (from, drop, flare) = (from + r.normal() * 0.03, drop * r.log_normal(1.0, 0.28), flare * r.log_normal(1.0, 0.30));
        let (droop, tip) = (r.range(0.0, TAU), r.range(0.0, 0.5));
        for inside in [false, true] {
            b.surface(n(40.0, 9), n(6.0, 2), RING, Vec3::ZERO, &|x, y| {
                let a = x * TAU;
                let c = Vec3::new(a.cos(), a.sin(), sd);
                let rag = 1.0 + 0.55 * noise(c * Vec3::new(1.6, 1.6, 1.0), 623) + 0.16 * noise(c * Vec3::new(6.0, 6.0, 1.0), 624) * y + tip * (a - droop).cos() * y;
                let out = flare * g * y.powf(0.75) * (1.0 + if p.fungus == Fungus::Parasol { 0.5 } else { 1.0 } * noise(c * Vec3::new(1.7, 1.7, 1.0) + Vec3::Z * (1.6 * y), 625)) - if inside { 0.0005 } else { 0.0 };
                (stem_at(from, a, 0.0004 + out) - axis(from) * (drop * g * y * rag), Vec2::new(x * 2.0 - 1.0, 1.0 - y), if inside { 0.4 } else { 0.8 })
            });
        }
    }
    if p.fungus == Fungus::Parasol {
        // The skin tears into shingles that lift and curl at their outer edge.
        for i in 0..270 {
            let mut w = Rng::new(((sd * 1e4) as u64) << 8 | i as u64);
            // The last ones hang from the rim as a woolly fringe.
            let rim = i >= 210;
            let t = if rim { w.range(0.955, 1.0) } else { lerp(0.17, 0.96, ((i as f32 + w.f()) / 210.0).powf(0.62)) };
            let a = i as f32 * 2.399_963 + w.normal() * 0.3;
            let wide = w.log_normal(lerp(0.060, 0.034, t), 0.32) * lerp(0.75, 1.0, open.clamp(0.0, 1.0));
            let (long, lift, key) = (wide * w.range(0.70, 1.25), w.range(0.10, 0.42), w.range(0.0, 90.0));
            if w.chance(0.10 + 0.25 * p.damage * t) {
                continue;
            }
            let c = skin(t, a).0;
            let (dt, da) = ((skin(t + 0.01, a).0 - c).normalize_or(ux), (skin(t, a + 0.02).0 - c).normalize_or(uz));
            let out = da.cross(dt).normalize_or(up);
            let out = if out.dot(up) < 0.0 && t < 0.9 { -out } else { out };
            b.surface(n(6.0, 3), n(4.0, 2), WART, out, &|x, y| {
                let across = x * 2.0 - 1.0;
                let e = Vec3::new(across * 2.6, y * 1.5, key);
                let half = (1.0 - (1.0 - y).powi(3) * 0.75) * (1.0 - 0.45 * y.powi(4)) * (1.0 + 0.3 * noise(e, 654));
                // A torn edge is fringed.
                let len = y * (1.0 + 0.40 * noise(Vec3::new(across * 6.0, 2.0, key), 655) * y);
                let high = 0.004 + (lift * y * y * long + 0.10 * wide * noise(e * 1.7, 656) * y).max(-0.002);
                (c + (da * (across * half * wide * 0.8) + dt * (len * 1.3 * long) + out * high) * size, Vec2::new(across * 0.85, 0.05 + 0.9 * y), lerp(1.0, 0.85, y))
            });
        }
    }
    if p.fungus == Fungus::FlyAgaric {
        // The egg's skin tears into patches as the cap grows. Rain washes some off.
        let m = 118;
        for i in 0..m {
            let mut w = Rng::new(((sd * 1e4) as u64) << 8 | i as u64);
            let t = ((i as f32 + 0.6) / m as f32).sqrt() * 0.985;
            let a = i as f32 * 2.399_963 + w.normal() * 0.16;
            let gone = w.chance(0.10 + 0.45 * p.damage * o.age);
            let wide = w.log_normal(lerp(0.050, 0.024, t * t), 0.42) * lerp(1.55, 1.0, open);
            let tall = wide * w.range(0.22, 0.60) * lerp(1.0, 0.6, t);
            let key = w.range(0.0, 90.0);
            if gone {
                continue;
            }
            let c = skin(t, a).0;
            let (dt, da) = ((skin(t + 0.01, a).0 - c).normalize_or(ux), (skin(t, a + 0.02).0 - c).normalize_or(uz));
            let out = da.cross(dt).normalize_or(up);
            let out = if out.dot(up) < 0.0 && t < 0.9 { -out } else { out };
            b.surface(n(15.0, 5), n(6.0, 2), WART, out, &|x, y| {
                let g = x * TAU;
                let e = Vec3::new(g.cos(), g.sin(), key);
                let edge = 1.0 + 0.55 * noise(e * Vec3::new(1.4, 1.4, 1.0), 626) + 0.25 * noise(e * Vec3::new(3.6, 3.6, 1.0), 627);
                let lump = (1.0 - y.powf(2.6)) * (1.0 + 0.7 * noise(Vec3::new(g.cos() * y * 2.2, g.sin() * y * 2.2, key), 628) + 1.1 * facets(Vec3::new(g.cos() * y * 2.4, g.sin() * y * 2.4, key), 0.03, 652)) - 0.10 * y;
                (c + out * (0.008 * size) + (dt * g.cos() + da * g.sin()) * (wide * y * edge * size) + out * (tall * lump * size), Vec2::new(g.cos() * y * 0.9, 0.5 + 0.45 * g.sin() * y), lerp(1.0, 0.75, y))
            });
        }
    }
}

pub fn aspect(p: &CoverParams, slot: usize) -> f32 {
    let h = habit(p.fungus);
    match slot {
        8 | 9 => 1.0 / h.depth,
        STEM..RING => h.stem / (TAU * (h.thick.0 + h.thick.1) * 0.5),
        RING => 0.35,
        _ => 1.0,
    }
}
/// The look of every part. Discs are mapped flat from above, so they have no seam; stems wrap round, so noise is asked on a circle.
pub fn tissue(p: &CoverParams, full: usize, u: f32, v: f32) -> Tissue {
    let slot = full % (COLS * super::leaf::ROWS);
    let id = hash3(full as i32, p.seed as i32, 7, 629);
    let (r0, r1) = (unit(id), unit(hash_u32(id ^ 1)));
    let d = Vec2::new(u, v * 2.0 - 1.0);
    let (rho, a) = (d.length(), d.y.atan2(d.x));
    let z = full as f32 * 3.7;
    let q = Vec3::new(d.x, d.y, z);
    let round = Vec3::new(d.x / rho.max(1e-3), d.y / rho.max(1e-3), z);
    let blot = fbm(q * 2.2, 4, 0.6, 630);
    let fine = fbm(q * 22.0, 3, 0.6, 631);
    let grain = noise(q * 95.0, 632);
    let rim = rho * (1.0 + ROLL);
    let f = p.fungus;
    if slot < UNDER {
        // Fibres run from the crown outwards.
        let silk = noise(Vec3::new(round.x * 34.0, round.y * 34.0, z + rho * 2.5), 633) * smoothstep(0.05, 0.4, rho);
        let lines = |n: f32| (a * n + 1.2 * noise(round * Vec3::new(3.0, 3.0, 1.0), 634)).cos();
        let (mut c, mut rough, mut height, mut pass);
        match f {
            Fungus::PennyBun => {
                c = hex(0x5c3820).lerp(hex(0x8f6540), smoothstep(0.15, 1.0, rho + 0.35 * blot)).lerp(hex(0x472a19), 0.45 * r0 * smoothstep(0.7, 0.0, rho));
                c = c.lerp(hex(0xc2ab84), 0.45 * smoothstep(0.985, 1.015, rim + 0.012 * blot));
                c *= 1.0 + 0.07 * fine + 0.04 * silk + 0.04 * grain;
                rough = 0.43 + 0.10 * blot + 0.05 * fine;
                height = 0.004 * blot + 0.0006 * fine + 0.0003 * grain;
                pass = 0.0;
            }
            Fungus::FlyAgaric => {
                c = hex(0x7d0b07).lerp(hex(0x9c1a0c), smoothstep(0.25, 1.0, rho + 0.30 * blot) * (0.35 + 0.65 * r0)).lerp(hex(0xc45a1c), 0.6 * r1.powi(4) * smoothstep(0.45, 1.0, rho + 0.3 * blot));
                c = c.lerp(hex(0xc2621a), 0.55 * r0 * smoothstep(0.80, 1.0, rho + 0.10 * blot));
                c *= 1.0 + 0.035 * silk + 0.05 * fine;
                let comb = lines(74.0) * smoothstep(0.86, 0.98, rim);
                c *= 1.0 + 0.07 * comb;
                rough = 0.30 + 0.10 * blot + 0.05 * fine;
                height = 0.004 * blot + 0.0002 * silk + 0.0008 * comb;
                pass = 0.02;
            }
            Fungus::Chanterelle => {
                c = hex(0xb06f14).lerp(hex(0xc98f2a), 0.5 + 0.8 * blot).lerp(hex(0xd0a552), 0.40 * r0);
                c = c.lerp(hex(0x9a5f16), 0.35 * smoothstep(0.90, 1.0, rim) * r1);
                c *= 1.0 + 0.07 * fine + 0.06 * silk;
                rough = 0.72 + 0.08 * fine;
                height = 0.010 * blot + 0.0016 * fine + 0.0004 * grain;
                pass = 0.06;
            }
            Fungus::Bonnet => {
                // Thin flesh lets each gill show through as a line.
                let line = lines(40.0) * smoothstep(0.30, 0.75, rho);
                c = hex(0x4a3d32).lerp(hex(0x85786a), smoothstep(0.05, 0.95, rho + 0.25 * blot)) * lerp(0.85, 1.15, r0);
                c *= 1.0 + 0.17 * line + 0.07 * silk + 0.05 * fine;
                rough = 0.42 + 0.10 * blot;
                height = 0.0050 * line + 0.003 * blot;
                pass = 0.22 * smoothstep(0.2, 0.9, rho);
            }
            Fungus::SulphurTuft => {
                c = hex(0x8a4a1c).lerp(hex(0xa67c42), smoothstep(0.05, 0.62, rho + 0.30 * blot + 0.3 * (r0 - 0.5))).lerp(hex(0xaf9c5e), smoothstep(0.55, 1.0, rho + 0.15 * blot));
                // Shreds of the veil darken with spores at the rim.
                c = c.lerp(hex(0x57492a), 0.60 * smoothstep(0.92, 1.0, rim) * smoothstep(-0.2, 0.5, noise(round * Vec3::new(9.0, 9.0, 1.0), 635)));
                c *= 1.0 + 0.03 * silk + 0.07 * fine;
                rough = 0.48 + 0.10 * blot;
                height = 0.004 * blot + 0.0009 * silk;
                pass = 0.08;
            }
            Fungus::Parasol => {
                // The brown skin stays whole on the crown and tears into rings of scales as the cap spreads.
                let base = hex(0x856848).lerp(hex(0x9b8461), smoothstep(0.1, 0.9, rho + 0.2 * blot)) * (1.0 + 0.07 * silk + 0.20 * fine);
                let bent = rho + 0.020 * blot + 0.006 * fine;
                let mut left = smoothstep(0.21, 0.17, bent + 0.03 * noise(round * Vec3::new(4.0, 4.0, 1.0), 636));
                let mut tone = 0.4;
                // Each ring holds as many scales as fit; every scale is torn off at its outer edge.
                for near in 0..2 {
                    let at = bent * 13.0 + near as f32 * 0.5;
                    let ring = at.floor();
                    if ring < 2.0 {
                        continue;
                    }
                    let many = (ring * 3.4).round();
                    let turn = (a / TAU + 0.5) * many + unit(hash3(ring as i32, near, full as i32, 637)) * many;
                    let cell = hash3(turn.floor().rem_euclid(many) as i32, ring as i32, near + 2 * full as i32, 638);
                    let (x, y) = ((turn - turn.floor()) * 2.0 - 1.0 + 0.5 * (unit(cell) - 0.5), at - ring - 0.45 + 0.3 * (unit(hash_u32(cell ^ 3)) - 0.5));
                    let size = lerp(1.10, 0.34, smoothstep(0.15, 1.0, rho)) * lerp(0.40, 1.15, unit(hash_u32(cell ^ 1)));
                    let e = (x / 0.75).powi(2) + (y / 0.36).powi(2) + 0.55 * fine + 0.5 * silk;
                    let on = smoothstep(size, size * 0.62, e) * if unit(hash_u32(cell ^ 2)) < lerp(1.0, 0.62, rho) { 1.0 } else { 0.0 };
                    if on > left {
                        left = on;
                        tone = unit(hash_u32(cell ^ 5));
                    }
                }
                let brown = hex(0x553a22).lerp(hex(0x785536), tone) * (1.0 + 0.22 * silk + 0.14 * fine);
                c = base.lerp(brown, if rho < 0.2 { 0.85 } else { 0.42 } * left);
                rough = 0.80;
                height = 0.010 * left + 0.0005 * silk + 0.004 * fine;
                pass = 0.03;
            }
        }
        // Eaten through the skin: pale flesh, browned at the edge.
        let b = bite(p, full, d);
        let flesh = match f { Fungus::Chanterelle => hex(0xead08a), Fungus::SulphurTuft => hex(0xcdb85e), _ => hex(0xbfae8c) } * (1.0 + 0.16 * fine);
        c = c.lerp(flesh, b).lerp(hex(0x7a5c3c), 0.55 * (4.0 * b * (1.0 - b)));
        height -= 0.012 * b - 0.006 * b * fine;
        rough = lerp(rough, 0.85, b);
        pass = lerp(pass, 0.05, b);
        // Specks of soil and bits blown on.
        let speck = smoothstep(0.60, 0.72, noise(q * 26.0, 637) - 0.20 + 0.10 * p.damage + 0.9 * noise(q * 2.6, 653));
        c = c.lerp(hex(0x43321f), 0.45 * speck);
        height += 0.004 * speck;
        let mut t = Tissue::paint(c, rough);
        t.height = height;
        t.pass = pass;
        return t;
    }
    let late = slot % 2 == 1;
    let gill = match f {
        Fungus::PennyBun => if late { hex(0x8f8450) } else { hex(0xb9ad84) },
        Fungus::FlyAgaric => hex(0xcfc3a8),
        Fungus::Chanterelle => hex(0xc69a42),
        Fungus::Bonnet => if late { hex(0xb39a8e) } else { hex(0xaba294) },
        Fungus::SulphurTuft => if late { hex(0x6b6636) } else { hex(0xb9b04a) },
        Fungus::Parasol => hex(0xa38f6c),
    };
    match slot {
        UNDER | 7 => {
            let mut t;
            if f == Fungus::PennyBun {
                let w = worley(q * 46.0 + Vec3::Z * 0.0, 638);
                let hole = smoothstep(0.42, 0.18, w.f1);
                t = Tissue::paint(gill * (1.0 + 0.16 * blot) * lerp(1.0, 0.55, hole), 0.8);
                t.height = -0.010 * hole + 0.004 * blot;
            } else {
                let n = habit(f).gills as f32;
                let line = (a * n + 0.8 * noise(q * 3.0, 639)).cos();
                t = Tissue::paint(gill * lerp(0.62, 1.0, 0.5 + 0.5 * line) * (1.0 + 0.10 * blot), 0.75);
                t.height = 0.45 / n * line;
            }
            t.pass = 0.05;
            t
        }
        GILL | 9 => {
            let along = noise(Vec3::new(u * 3.0, v * 9.0, z), 640);
            let mut t = Tissue::paint(gill * (1.0 + 0.10 * along) * lerp(0.86, 1.06, 0.5 + 0.5 * u), 0.72);
            if late {
                t.paint = t.paint.lerp(hex(0x6e5c40), 0.35 * smoothstep(0.35, 0.75, noise(Vec3::new(u * 1.5, v * 4.0, z), 641)));
            }
            t.height = 0.01 * along;
            t.pass = 0.20;
            t
        }
        STEM..RING => {
            let (s, c) = (u * PI).sin_cos();
            let ring = Vec3::new(c, s, z);
            let long = aspect(p, slot) * TAU;
            let w = Vec3::new(c, s, v * long + z);
            let blot = fbm(w * 1.3, 4, 0.6, 642);
            let fibre = fbm(Vec3::new(c * 9.0, s * 9.0, v * long * 0.9 + z), 3, 0.6, 643);
            let fine = noise(w * 14.0, 644);
            let soft = if f == Fungus::Chanterelle { 0.35 } else { 1.0 };
            let mut height = 0.004 * fibre * soft + 0.0010 * fine;
            let (mut col, mut rough) = match f {
                Fungus::PennyBun => {
                    // A raised pale net, finest near the cap.
                    let x = u * 30.0 + 1.1 * noise(w * 4.0, 645);
                    let y = v * long * 30.0 / TAU * 0.55 + 1.1 * noise(w * 4.0 + Vec3::X * 9.0, 645);
                    let net = ((x + y) * PI).sin().abs().min(((x - y) * PI).sin().abs());
                    let line = smoothstep(0.34, 0.06, net) * smoothstep(0.25, 0.85, v);
                    height += 0.0012 * line + 0.005 * blot;
                    (hex(0xa5875f).lerp(hex(0xb8a27c), 0.5 + blot).lerp(hex(0xc9bb9c), 0.50 * line), 0.75)
                }
                Fungus::FlyAgaric => (hex(0xc9bfa6).lerp(hex(0xb39f78), 0.5 * smoothstep(0.35, 0.0, v)), 0.75),
                Fungus::Chanterelle => {
                    // The ridges fade out down the stem.
                    let ridge = (u * PI * 22.0 + 1.5 * noise(w * 1.5, 650)).cos() * smoothstep(0.75, 1.0, v) * 0.3;
                    height += 0.004 * ridge;
                    (hex(0xc69a42).lerp(hex(0xcdbb8c), smoothstep(0.8, 0.1, v + 0.25 * blot)) * (1.0 + 0.10 * ridge), 0.72)
                }
                Fungus::Bonnet => (hex(0x968a78).lerp(hex(0x573f2a), smoothstep(0.75, 0.05, v)), 0.40),
                Fungus::SulphurTuft => (hex(0xa8984a).lerp(hex(0x7a4a22), smoothstep(0.72, 0.12, v + 0.2 * blot)), 0.60),
                Fungus::Parasol => {
                    // The skin of a stretching stem splits into a snakeskin of zigzag bands.
                    let band = (v * long * 4.6 + 5.0 * noise(Vec3::new(c * 2.2, s * 2.2, v * long * 0.8 + z), 646) + 4.0 * noise(Vec3::new(c * 5.5, s * 5.5, v * long * 2.4 + z), 647)).sin();
                    let skin = smoothstep(-0.05, 0.35, band);
                    height += 0.004 * skin;
                    (hex(0x97805c).lerp(hex(0x6e5238), 0.78 * skin * (0.55 + 0.45 * smoothstep(-0.3, 0.3, blot)) * smoothstep(1.0, 0.8, v)), 0.78)
                }
            };
            col *= 1.0 + 0.13 * fibre * soft + 0.10 * blot + 0.04 * fine;
            // Handled by rain, soil and beetles: stains first, then earth at the foot.
            col = col.lerp(hex(0x8a6a44), 0.38 * smoothstep(0.25, 0.80, blot + 0.25 * r0 + 0.2 * p.damage));
            let earth = smoothstep(0.30, 0.10, v + 0.14 * blot + 0.07 * fbm(ring * Vec3::new(5.0, 5.0, 1.0) + Vec3::Z * v * long * 4.0, 2, 0.6, 648));
            col = col.lerp(hex(0x3d2c1c), 0.85 * earth);
            rough = lerp(rough, 0.92, earth);
            height += 0.006 * earth * fine;
            let mut t = Tissue::paint(col, rough);
            t.height = height;
            t.pass = if f == Fungus::Bonnet { 0.18 } else { 0.03 };
            t
        }
        RING => {
            let (s, c) = (u * PI).sin_cos();
            let pleat = noise(Vec3::new(c * 7.0, s * 7.0, v * 2.2 + z), 649) + 0.4 * noise(Vec3::new(c * 21.0, s * 21.0, v * 2.0 + z), 649);
            let base = if f == Fungus::Parasol { hex(0x9f8d6d).lerp(hex(0x6a4f38), 0.6 * smoothstep(0.35, 0.0, v)) } else { hex(0xcdc2a6).lerp(hex(0xc2a857), 0.35 * smoothstep(0.25, 0.0, v)) };
            let mut t = Tissue::paint(base * (1.0 + 0.10 * pleat + 0.08 * fine), 0.75);
            t.height = 0.0022 * pleat + 0.001 * fine;
            t.pass = 0.18;
            t
        }
        _ if f == Fungus::Parasol => {
            let thread = noise(Vec3::new(u * 13.0, v * 2.0, z), 657);
            let mut t = Tissue::paint(hex(0x7a5d3e).lerp(hex(0x5f432a), smoothstep(0.15, 0.85, v + 0.4 * blot)) * (1.0 + 0.25 * thread + 0.14 * fine), 0.85);
            t.height = 0.012 * thread;
            t
        }
        _ => {
            let mut t = Tissue::paint(hex(0xc9bd9f).lerp(hex(0xa3865a), 0.55 * smoothstep(0.1, 0.9, blot + 0.4)) * (1.0 + 0.14 * fine), 0.88);
            t.height = 0.020 * fine + 0.004 * grain;
            t.pass = 0.05;
            t
        }
    }
}
