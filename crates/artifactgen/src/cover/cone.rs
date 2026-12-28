//! Fallen cones and needles. A cone is an axis with woody scales on a spiral.
//!
//! The growth rule (one scale after another round an axis, tilting up and changing size towards the tip) is ported from
//! Infinigen's `pinecone.py` and `growth.py` (Copyright (c) 2023, Princeton University, BSD 3-Clause, by Lingjie Mei).
//! See THIRD_PARTY.md. Scale shapes, opening with the weather, squirrel damage and colours are ours.
use super::leaf::Tissue;
use super::parts::Builder;
use super::species::CoverParams;
use crate::util::*;
use glam::{Quat, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Cone {
    /// Scots pine: thick scales that end in a woody diamond.
    Pine,
    /// Norway spruce: long, with thin overlapping scales.
    Spruce,
    /// Larch: small, with round papery scales.
    Larch,
}
impl Cone {
    pub const ALL: [Cone; 3] = [Self::Pine, Self::Spruce, Self::Larch];
}
/// Metres, for a grown cone.
struct Habit {
    len: f32,
    core: f32,
    count: usize,
    scale: f32,
    /// Half width, and half thickness at the thick end.
    wide: f32,
    thick: f32,
    /// Size of the scales at the foot, the middle and the tip.
    curve: [f32; 3],
    /// Angle above level, radians: at the foot and tip when dry and open, then when wet and shut.
    open: (f32, f32),
    shut: (f32, f32),
}
fn habit(c: Cone) -> Habit {
    match c {
        Cone::Pine => Habit { len: 0.043, core: 0.0042, count: 82, scale: 0.0165, wide: 0.0058, thick: 0.0038, curve: [0.66, 1.0, 0.40], open: (-0.10, 1.12), shut: (1.05, 1.45) },
        Cone::Spruce => Habit { len: 0.118, core: 0.0040, count: 165, scale: 0.0235, wide: 0.0083, thick: 0.00050, curve: [0.62, 1.0, 0.50], open: (0.62, 1.10), shut: (1.18, 1.42) },
        Cone::Larch => Habit { len: 0.027, core: 0.0024, count: 52, scale: 0.0130, wide: 0.0052, thick: 0.00040, curve: [0.70, 1.0, 0.55], open: (0.38, 1.10), shut: (1.15, 1.42) },
    }
}
/// Slots: 0-11 the side of a scale that faces the foot, 12-23 the side that faces the tip, 24-27 axis and stalk, 28-31 broken wood.
const INNER: usize = 12;
const AXIS: usize = 24;
const TORN: usize = 28;
/// Share of a scale's length where the thick end begins.
const END: f32 = 0.70;

pub fn build(p: &CoverParams, rng: &mut Rng, b: &mut Builder, radius: f32) {
    b.sway = 0.0;
    let n = p.density.round().max(1.0) as usize;
    for i in 0..n {
        let mut r = rng.fork();
        let at = if n == 1 { Vec2::ZERO } else { r.disc() * radius };
        b.flip(i as u32 ^ p.seed);
        cone(p, r, b, Vec3::new(at.x, 0.0, at.y));
    }
}

fn cone(p: &CoverParams, mut r: Rng, b: &mut Builder, at: Vec3) {
    let h = habit(p.cone);
    let (long, fat) = (p.height * r.log_normal(1.0, 0.13), p.width * r.log_normal(1.0, 0.09));
    let len = h.len * long;
    // Scales open as they dry and shut when it rains.
    let open = (p.open + 0.12 * r.normal()).clamp(0.0, 1.0);
    let count = (h.count as f32 * long.sqrt()).round() as usize;
    let bow = Vec3::new(r.normal(), 0.0, r.normal()) * len * 0.035;
    let axis = |v: f32| Vec3::Y * (len * v) + bow * (v * PI).sin();
    // Squirrels strip a cone from the foot and leave the tip.
    let gnawed = if r.chance(p.damage * 0.22) { r.range(0.45, 0.85) } else { 0.0 };
    // The side it has lain on is crushed and worn.
    let press = r.range(0.0, TAU);
    let first = b.m.pos.len();
    let q = b.detail.sqrt();
    let n = |x: f32, least: usize| ((x * q).round() as usize).max(least);
    let sd = r.range(0.0, 90.0);
    let core = h.core * fat;
    b.surface(n(12.0, 4), n(10.0, 3), if gnawed > 0.0 { TORN } else { AXIS }, Vec3::ZERO, &|x, v| {
        let a = x * TAU;
        let c = Vec3::new(a.cos(), 0.0, a.sin());
        let rr = core * (1.0 - v.powi(6)).max(0.05).sqrt() * (1.0 + 0.25 * noise(c * 1.6 + Vec3::Y * (v * 9.0 + sd), 661));
        (axis(v * 0.97) + c * rr, Vec2::new(x * 2.0 - 1.0, v), if v < gnawed { 0.8 } else { 0.25 })
    });
    // The stalk snapped off short.
    let stalk = r.range(0.004, 0.010) * long;
    let lean = Vec3::new(r.normal(), 0.0, r.normal()) * 0.25;
    b.surface(n(9.0, 4), n(4.0, 2), AXIS + 1, Vec3::ZERO, &|x, v| {
        let a = x * TAU;
        let c = Vec3::new(a.cos(), 0.0, a.sin());
        (axis(0.0) + (lean - Vec3::Y) * (stalk * v) + c * (core * lerp(0.75, 0.55, v) * if v > 0.98 { 0.05 } else { 1.0 }), Vec2::new(x * 2.0 - 1.0, v), 0.7)
    });
    for i in 0..count {
        let mut s = r.fork();
        let v = (i as f32 + 0.5) / count as f32;
        // Bracts crowd at the foot, where the axis is short of room.
        let up = v.powf(0.92) * 0.97;
        let a = i as f32 * 2.399_963 + s.normal() * 0.035;
        let grow = if v < 0.5 { lerp(h.curve[0], h.curve[1], (v * PI).sin()) } else { lerp(h.curve[2], h.curve[1], (v * PI).sin()) } * s.log_normal(1.0, 0.05);
        let crushed = 0.5 * p.damage * smoothstep(0.5, 1.0, (a - press).cos());
        // Scales at the foot are sterile and open least.
        let dry = (open * lerp(0.62, 1.0, smoothstep(0.0, 0.16, v)) + 0.05 * s.normal() - crushed).clamp(0.0, 1.0);
        let tilt = lerp(lerp(h.shut.0, h.shut.1, v), lerp(h.open.0, h.open.1, v), dry) + s.normal() * 0.04;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let side = Vec3::new(-a.sin(), 0.0, a.cos());
        let dir = (out * tilt.cos() + Vec3::Y * tilt.sin() + side * s.normal() * 0.04).normalize();
        let face = (Vec3::Y * tilt.cos() - out * tilt.sin()).normalize();
        let side = dir.cross(face).normalize();
        let gone = v < gnawed && s.chance(0.96);
        let snapped = gone || s.chance(0.05 * p.damage);
        let cut = if gone { s.range(0.10, 0.24) } else if snapped { s.range(0.35, 0.75) } else { 1.0 };
        let l = h.scale * fat * grow;
        let (wide, thick) = (h.wide * fat * grow * s.log_normal(1.0, if h.thick > 0.002 { 0.10 } else { 0.05 }), h.thick * fat * grow.sqrt() * s.log_normal(1.0, 0.13));
        // Each end is worn to its own shape: the keel sits off centre and the corners are rubbed down.
        let (skew, worn) = (s.normal() * 0.16, s.range(0.30, 0.85));
        let curl = s.range(-0.09, 0.09) + match p.cone { Cone::Pine => -0.10, Cone::Spruce => 0.10, Cone::Larch => -0.12 };
        let split = s.range(-0.4, 0.4);
        let key = s.range(0.0, 90.0);
        let slot = s.int(12);
        let root = axis(up) + out * core * 0.7;
        let kind = p.cone;
        // A ring round the scale at `t` along it; `c` is the angle, 0 at one edge, a quarter turn on the upper face.
        let skin = |t: f32, c: f32| -> Vec3 {
            let (x, z) = (c.cos(), c.sin());
            let (w, up, down, y);
            match kind {
                Cone::Pine => {
                    if t < END {
                        let k = t / END;
                        w = lerp(0.42, 1.0, smoothstep(0.0, 0.95, k));
                        up = lerp(0.20, 0.62, k * k);
                        down = lerp(0.20, 1.0, k * k * k);
                        y = k * 0.93;
                    } else {
                        // The end is a low pyramid with a knob in the middle, and its rim is a soft diamond.
                        let k = 1.0 - (t - END) / (1.0 - END);
                        let knob = smoothstep(0.34, 0.12, k);
                        w = k;
                        up = 0.62 * k;
                        down = k;
                        y = 0.93 + 0.055 * (1.0 - k.powf(1.5)) + 0.075 * knob;
                    }
                }
                Cone::Spruce => {
                    // Widest past the middle, then a blunt tip that is often notched.
                    w = lerp(0.40, 1.0, smoothstep(0.0, 0.52, t)) * (1.0 - 0.42 * smoothstep(0.55, 0.98, t)) * (1.0 - ((t - 0.76).max(0.0) / 0.245).powf(2.6)).max(0.0).sqrt().max(0.02);
                    up = lerp(2.2, 0.55, smoothstep(0.0, 0.8, t));
                    down = up;
                    y = t;
                }
                Cone::Larch => {
                    w = lerp(0.38, 1.0, smoothstep(0.0, 0.5, t)) * (1.0 - ((t - 0.6).max(0.0) / 0.41).powf(2.4)).max(0.0).sqrt().max(0.02);
                    up = lerp(2.2, 0.6, smoothstep(0.0, 0.8, t));
                    down = up;
                    y = t;
                }
            }
            // Diamond and ellipse, blended.
            let dia = 1.0 / (x.abs() + z.abs());
            let k = lerp(1.0, dia, if kind == Cone::Pine { worn } else { 0.0 } * smoothstep(0.3, 0.7, t));
            let (px, pz) = (x * k * w * wide, (z * k * if z > 0.0 { up } else { down } + if kind == Cone::Pine { skew * x * w } else { 0.0 }) * thick);
            let warp = noise(Vec3::new(px / wide * 1.3, y * 2.2, key), 662);
            let cup = if kind == Cone::Pine { 0.03 } else if kind == Cone::Spruce { 0.13 } else { 0.16 } * (px / wide).abs().powf(2.6) * wide;
            let ruffle = if kind == Cone::Pine { 0.0 } else { (if kind == Cone::Spruce { 0.09 } else { 0.24 }) * wide * noise(Vec3::new(px / wide * 2.0, y * 3.0, key + 5.0), 663) * smoothstep(0.5, 1.0, t) };
            let y = y * (1.0 + if kind != Cone::Pine { 0.12 * noise(Vec3::new(px / wide * 4.5, 1.0, key), 664) * smoothstep(0.6, 1.0, t) - 0.03 * split * px / wide } else { 0.0 });
            let y = y * cut * (1.0 + if snapped { 0.22 * noise(Vec3::new(px / wide * 4.0, 3.0, key), 665) * t } else { 0.0 });
            root + dir * (y * l) + side * (px * (1.0 + 0.06 * warp)) + face * (pz * (1.0 + 0.12 * warp) + cup + ruffle + curl * l * y * y)
        };
        let env = core + l * 0.98 * tilt.cos().max(0.12);
        for upper in [false, true] {
            // The far levels only keep what shows from outside.
            if upper && b.detail < 0.2 && tilt > 1.0 {
                continue;
            }
            let slot = if snapped { TORN + slot % 4 } else { slot + if upper { INNER } else { 0 } };
            b.surface(n(if kind == Cone::Pine { 8.0 } else { 7.0 }, 2), n(if kind == Cone::Pine { 11.0 } else { 7.0 }, 3), slot, if upper { face } else { -face }, &|x, t| {
                // Rows fall on the crease where the thick end starts.
                let c = if upper { x * PI } else { -x * PI };
                let t = if kind == Cone::Pine { if t < 0.4 { t / 0.4 * END } else { lerp(END, 1.0, (t - 0.4) / 0.6) } } else { t };
                let pos = skin(t, c);
                let far = (pos - axis(up)).dot(out);
                // Deep between the scales little sky is left.
                let deep = smoothstep(0.15, 1.0, far / env);
                (pos, Vec2::new(c.cos() * 0.97, t), lerp(0.12, 1.0, deep.powf(1.4)) * if upper && kind != Cone::Pine { 0.8 } else { 1.0 })
            });
        }
    }
    // It lies on its side and rolls until it finds rest.
    let lie = PI * 0.5 + r.normal() * 0.10;
    let turn = Quat::from_rotation_y(r.range(0.0, TAU)) * Quat::from_rotation_z(lie) * Quat::from_rotation_y(-press);
    let m = &mut b.m;
    for i in first..m.pos.len() {
        m.pos[i] = turn * m.pos[i];
        m.nrm[i] = turn * m.nrm[i];
        m.tan[i] = (turn * m.tan[i].truncate()).extend(m.tan[i].w);
    }
    let (lo, hi) = m.pos[first..].iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    // A few tips press into the litter.
    let drop = lo.y + (hi.y - lo.y) * 0.07;
    let mid = (lo + hi) * 0.5;
    let tall = hi.y - lo.y;
    for i in first..m.pos.len() {
        m.pos[i] += at - Vec3::new(mid.x, drop, mid.z);
        m.aux[i].y *= lerp(0.45, 1.0, smoothstep(-0.05, 0.6, m.pos[i].y / tall));
    }
}

pub fn aspect(p: &CoverParams, slot: usize) -> f32 {
    let h = habit(p.cone);
    if slot < AXIS { h.scale / (2.0 * h.wide) } else { 4.0 }
}
pub fn tissue(p: &CoverParams, full: usize, u: f32, v: f32) -> Tissue {
    let slot = full % 32;
    let id = hash3(full as i32, p.seed as i32, 7, 666);
    let (r0, r1, r2) = (unit(id), unit(hash_u32(id ^ 1)), unit(hash_u32(id ^ 2)));
    let z = full as f32 * 5.3;
    let q = Vec3::new(u, v * aspect(p, slot), z);
    let blot = fbm(q * 1.4, 4, 0.6, 667);
    let fine = fbm(q * 9.0, 3, 0.6, 668);
    // Wood fibres run along the scale.
    let grain = fbm(Vec3::new(u * 16.0, v * 2.6, z), 3, 0.55, 669);
    // An old cone bleaches grey from outside.
    let years = smoothstep(0.1, 1.0, p.dryness + 0.35 * (r0 - 0.5));
    let mut t;
    if slot >= AXIS {
        let torn = slot >= TORN;
        let c = if torn { hex(0xa8764a).lerp(hex(0x7c4c2c), 0.5 + blot) } else { hex(0x5d4632).lerp(hex(0x7a634c), r0) };
        t = Tissue::paint(c * (1.0 + 0.28 * grain + 0.10 * fine), 0.88);
        t.height = 0.05 * grain + 0.01 * fine;
        return t;
    }
    let inner = slot >= INNER;
    match p.cone {
        Cone::Pine => {
            let wood = hex(0x6a3f25).lerp(hex(0x84573a), 0.5 + blot);
            let mut c = wood * (1.0 + 0.13 * grain + 0.10 * fine) * lerp(0.78, 1.18, r1);
            let mut height = 0.004 * grain + 0.003 * fine;
            let mut rough = 0.68;
            // Two winged seeds lay on the upper face and left pale prints.
            if inner {
                let x = (u.abs() - 0.42) / 0.36;
                let print = smoothstep(1.0, 0.8, x * x + ((v - 0.40) / 0.30).powi(2));
                c = c.lerp(hex(0xa57f58), 0.55 * print);
                height -= 0.008 * print;
            } else {
                c *= 0.82;
            }
            if v > END - 0.12 {
                // The weathered end: a keel across the diamond, wrinkles towards the knob, and a dark knob with a tip.
                let k = (1.0 - (v - END) / (1.0 - END)).min(1.0);
                let on = smoothstep(END - 0.07, END + 0.035, v + 0.030 * fine + 0.03 * blot);
                let knob = smoothstep(0.36, 0.26, k);
                let face = hex(0x5e4329).lerp(hex(0x7a6143), 0.45 + 0.8 * blot).lerp(hex(0x6d6554), 0.75 * years);
                let ray = 0.6 * noise(Vec3::new(u * 9.0, z, k * 1.6), 670) + 0.5 * noise(Vec3::new(u * 23.0, z, k * 5.0), 675);
                let pit = fbm(Vec3::new(u * 26.0, k * 11.0, z), 3, 0.7, 676);
                let mut e = face * (1.0 + 0.34 * ray + 0.26 * fine + 0.22 * pit) * lerp(0.75, 1.20, r0) * lerp(0.72, 1.08, smoothstep(0.0, 0.25, 1.0 - k));
                e = e.lerp(hex(0x5b4634).lerp(hex(0x9a907f), 0.6 * years), 0.8 * knob);
                e = e.lerp(hex(0x4a3324), 0.55 * smoothstep(0.86, 1.0, k));
                // Dried resin.
                let resin = smoothstep(0.75, 0.95, blot + 0.3 * r2) * 0.35;
                e = e.lerp(hex(0xb5a88c), resin);
                c = c.lerp(e, on);
                height = lerp(height, 0.020 * ray * smoothstep(0.2, 0.5, k) + 0.010 * fine + 0.006 * pit, on);
                rough = lerp(rough, 0.80 - 0.35 * resin, on);
            }
            t = Tissue::paint(c, rough);
            t.height = height;
        }
        Cone::Spruce | Cone::Larch => {
            let larch = p.cone == Cone::Larch;
            let (a, b, edge) = if larch { (0x4f3726, 0x6d5039, 0x7f654b) } else { (0x6a4128, 0x90643e, 0xa17c54) };
            let line = fbm(Vec3::new(u * 24.0, v * 1.6, z), 3, 0.55, 671);
            let mut c = hex(a).lerp(hex(b), smoothstep(-0.2, 1.0, v + 0.5 * blot + 0.3 * (r1 - 0.5)));
            c = c.lerp(hex(edge), 0.65 * smoothstep(0.80, 1.0, v + 0.06 * blot));
            c = c.lerp(hex(0x8f877a), 0.65 * years * smoothstep(0.35, 1.0, v + 0.3 * blot));
            c *= (1.0 + 0.11 * line + 0.09 * fine) * lerp(0.74, 1.22, r2);
            if inner {
                let x = (u.abs() - 0.36) / 0.32;
                c = c.lerp(hex(0xb48c60), 0.45 * smoothstep(1.0, 0.8, x * x + ((v - 0.35) / 0.32).powi(2)));
            } else {
                c *= lerp(0.70, 1.0, smoothstep(0.35, 0.75, v));
            }
            // Drying opens hairline cracks along the fibres.
            let crack = smoothstep(0.045, 0.0, noise(Vec3::new(u * 11.0, v * 1.3, z), 677).abs()) * smoothstep(0.0, 0.5, blot + 0.2);
            c *= 1.0 - 0.45 * crack;
            // Mould and dirt.
            c = c.lerp(hex(0x33271d), 0.6 * smoothstep(0.55, 0.9, blot + 0.3 * p.damage));
            t = Tissue::paint(c, 0.52 + 0.10 * blot + 0.25 * years);
            t.height = 0.0045 * line + 0.004 * fine - 0.006 * crack;
            t.pass = 0.05;
        }
    }
    t
}

/// Pine needles fall in pairs, still joined at the foot.
pub fn needles(p: &CoverParams, rng: &mut Rng, b: &mut Builder, radius: f32) {
    b.sway = 0.0;
    let simple = super::LOD_DETAIL[1..].contains(&b.detail);
    let middle = b.detail == super::LOD_DETAIL[1];
    if simple { b.share = 1.0; }
    for i in 0..(62.0 * p.density).round().max(1.0) as usize {
        let mut r = rng.fork();
        let at = r.disc() * radius * 1.1;
        let len = r.log_normal(0.052, 0.20) * p.height;
        let turn = r.range(0.0, TAU);
        let y = 0.0010 + 0.0075 * r.f().powi(2);
        // A needle rests on those below it, so it lies nearly level.
        let tilt = r.normal() * 0.030;
        let apart = r.range(0.04, 0.42);
        let slot = r.int(24);
        let single = r.chance(0.18 + 0.4 * p.damage);
        let bows = [r.normal() * 0.35, r.normal() * 0.35];
        let twists = [r.range(0.0, TAU), r.range(0.0, TAU)];
        let lens = [1.0, r.range(0.86, 1.03) * if r.chance(p.damage * 0.4) { r.range(0.3, 0.8) } else { 1.0 }];
        if !b.keep(i as u32) {
            continue;
        }
        b.flip(i as u32);
        let k = b.fat();
        for j in 0..if single { 1 } else { 2 } {
            let sg = if j == 0 { 1.0 } else { -1.0 };
            let m = if b.detail > 0.9 { 11 } else if b.detail == super::LOD_DETAIL[2] { 6 } else if b.detail > 0.3 { 4 } else { 2 };
            let path: Vec<Vec3> = (0..=m)
                .map(|s| {
                    let v = s as f32 / m as f32;
                    let a = turn + sg * apart * 0.5 * (1.0 - 0.4 * v) + bows[j] * v;
                    let d = v * len * lens[j];
                    Vec3::new(at.x + a.cos() * d - turn.cos() * len * 0.5, (y + tilt * d + 0.0010 * (v * 5.0 + twists[j]).sin()).max(0.0007), at.y + a.sin() * d - turn.sin() * len * 0.5)
                })
                .collect();
            if simple && !middle {
                b.fallen_needle(&path, p.width, slot);
            } else if simple {
                // The last span now covers a quarter of the needle.
                // Blunt the taper so the silhouette keeps its width.
                b.tube(&path[..m], 0.00059 * p.width, 0.00055 * p.width, slot, 3);
                b.tube(&path[m - 1..], 0.00055 * p.width, 0.00039 * p.width, slot, 3);
            } else {
                b.tube(&path[..m], 0.00050 * p.width * k, 0.00046 * p.width * k, slot, 5);
                b.tube(&path[m - 1..], 0.00046 * p.width * k, 0.00006 * p.width, slot, 5);
            }
        }
        if b.detail > 0.5 {
            // The papery sheath that holds a pair.
            let (c, d) = (Vec3::new(at.x - turn.cos() * len * 0.5, y, at.y - turn.sin() * len * 0.5), Vec3::new(turn.cos(), tilt, turn.sin()));
            if middle {
                b.tube(&[c - d * 0.0026, c + d * 0.0030], 0.00035 * p.width, 0.00097 * p.width, 28 + slot % 4, 3);
            } else {
                b.tube(&[c - d * 0.0026, c - d * 0.0010, c + d * 0.0030], 0.00030 * p.width, 0.00085 * p.width, 28 + slot % 4, 5);
            }
        }
    }
}
pub fn needle_tissue(p: &CoverParams, full: usize, u: f32, v: f32) -> Tissue {
    let slot = full % 32;
    let id = hash3(full as i32, p.seed as i32, 7, 672);
    let (r0, r1) = (unit(id), unit(hash_u32(id ^ 1)));
    let z = full as f32 * 5.3;
    if slot >= 28 {
        return Tissue::paint(hex(0x4c382a).lerp(hex(0x7d6a55), r0) * (1.0 + 0.25 * noise(Vec3::new(u * 5.0, v * 3.0, z), 673)), 0.85);
    }
    let blot = fbm(Vec3::new(u * 0.8, v * 9.0, z), 3, 0.6, 674);
    // Fresh ones are orange, old ones grey-brown, and a few still green.
    let mut c = hex(0x8c5e3a).lerp(hex(0x64452f), r0).lerp(hex(0x74685a), smoothstep(0.30, 0.95, 0.8 * r1 + 0.7 * p.dryness + 0.4 * blot) * 0.85);
    if slot == 7 && r0 < 0.6 * p.vigor {
        // One in a hundred came down green.
        c = hex(0x6a6a3c);
    }
    c = c.lerp(hex(0x4a3020), 0.5 * smoothstep(0.88, 1.0, v));
    // Rows of breathing pores make fine pale lines.
    let line = (u * 26.0).cos();
    let mut t = Tissue::paint(c * (1.0 + 0.20 * blot + 0.07 * line), 0.48 + 0.2 * r1);
    t.height = 0.012 * line;
    t.pass = 0.05;
    t
}
