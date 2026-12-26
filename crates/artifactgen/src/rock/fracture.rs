//! Cracks grow here. Each crack starts at a flaw and a front moves out through the rock.
//!
//! At every step the front checks the stress intensity K = s * sqrt(pi * a) against the local toughness:
//!   - speed follows Charles' law for slow cracks, v = (K / Kc)^n, so arrival times record how it grew
//!   - an open crack is a free surface, so it shields its neighbours (stress shadow) and stops cracks that meet it
//!   - near a free surface the pull lines up along that surface, so a new crack bends to meet it at a right angle
//!   - the surface it leaves is smooth near the flaw and rough far out (mirror, mist, hackle), with rib marks
//!
//! Lengths are in rock half-sizes: the finished rock spans about -1..1.
use crate::util::*;
use glam::{Mat3, Vec3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

pub const N: usize = 72;

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    /// Cuts the block out of the bedrock.
    Bounding,
    /// Stays inside the rock as an open crack.
    Internal,
    /// An old crack that minerals sealed: a vein.
    Vein,
}

#[derive(Clone)]
pub struct Crack {
    pub center: Vec3,
    /// Columns are u, v, normal.
    pub frame: Mat3,
    pub half: f32,
    /// Height of the crack surface over its plane.
    h: Vec<f32>,
    /// When the front arrived. Infinite where the rock never broke.
    t: Vec<f32>,
    /// Distance from the flaw to the front's end, for the opening profile.
    pub reach: f32,
    /// Full opening at the flaw.
    pub aperture: f32,
    pub role: Role,
    pub seed: u32,
    pub rough: f32,
    pub hurst: f32,
}

pub struct CrackHit {
    /// Signed distance to the crack surface.
    pub d: f32,
    /// Opening here: an ellipse from flaw to tip, as linear elasticity gives.
    pub open: f32,
    /// 0 at the flaw, 1 at the tip.
    pub along: f32,
    pub uv: (f32, f32),
}

impl Crack {
    /// Turn and scale the crack along with its rock.
    pub fn place(&mut self, r: Mat3, fit: Vec3, shift: Vec3) {
        let s = (fit.x * fit.y * fit.z).cbrt();
        self.center = r * (self.center - shift) * fit;
        self.frame = r * self.frame;
        self.half *= s;
        self.reach *= s;
        self.aperture *= s;
        self.h.iter_mut().for_each(|h| *h *= s);
    }
    #[inline]
    pub fn local(&self, p: Vec3) -> Vec3 {
        self.frame.transpose() * (p - self.center)
    }
    #[inline]
    fn sample(&self, l: Vec3) -> Option<(f32, bool)> {
        let s = (N - 1) as f32 / (2.0 * self.half);
        let (x, y) = ((l.x + self.half) * s, (l.y + self.half) * s);
        if x < 0.0 || y < 0.0 || x >= (N - 1) as f32 || y >= (N - 1) as f32 {
            return None;
        }
        let (i, j) = (x as usize, y as usize);
        let (fx, fy) = (x - i as f32, y - j as f32);
        let o = j * N + i;
        let g = |a: &Vec<f32>| lerp(lerp(a[o], a[o + 1], fx), lerp(a[o + N], a[o + N + 1], fx), fy);
        let near = (j + (fy > 0.5) as usize) * N + i + (fx > 0.5) as usize;
        Some((g(&self.h), self.t[near].is_finite()))
    }
    /// Which side of the crack `p` is on, or None where the rock is unbroken.
    #[inline]
    pub fn side(&self, p: Vec3) -> Option<f32> {
        let l = self.local(p);
        match self.sample(l) {
            Some((h, true)) => Some(l.z - h),
            _ => None,
        }
    }
    /// Could the crack pass within `r` of `p`? Checks the surface at a few spots around it.
    pub fn near(&self, p: Vec3, r: f32) -> bool {
        let l = self.local(p);
        let lim = self.half * 0.999;
        [(0.0, 0.0), (0.7, 0.7), (-0.7, 0.7), (0.7, -0.7), (-0.7, -0.7)].iter().any(|(a, b)| {
            let q = Vec3::new((l.x + a * r).clamp(-lim, lim), (l.y + b * r).clamp(-lim, lim), l.z);
            self.sample(q).is_some_and(|(h, _)| (l.z - h).abs() < r * 1.6 + 0.05)
        })
    }
    /// Full detail: fine roughness included. `band` limits the work.
    pub fn hit(&self, p: Vec3, band: f32) -> Option<CrackHit> {
        let l = self.local(p);
        if l.z.abs() > band + self.half * 0.4 {
            return None;
        }
        let (h, broken) = self.sample(l)?;
        if !broken || (l.z - h).abs() > band {
            return None;
        }
        let r = l.truncate().length();
        let along = (r / self.reach).min(1.0);
        Some(CrackHit {
            d: l.z - h - self.micro(l, along),
            // The walls never match perfectly, and grit falls out, so the gap swells and pinches.
            open: self.aperture * (1.0 - along * along).max(0.0).sqrt() * (1.0 + 0.75 * noise(Vec3::new(l.x, l.y, 7.0) * 9.0, self.seed ^ 9) + 0.35 * noise(Vec3::new(l.x, l.y, 9.0) * 31.0, self.seed ^ 10)).max(0.12),
            along,
            uv: (l.x, l.y),
        })
    }
    /// Fractography: hackle runs away from the flaw and grows with the stress intensity; ribs mark pauses.
    pub fn micro(&self, l: Vec3, along: f32) -> f32 {
        let r = l.truncate().length();
        let a = l.y.atan2(l.x);
        let grow = smoothstep(0.08, 0.7, along);
        let f = self.rough * (0.25 + grow);
        let base = fbm(Vec3::new(l.x, l.y, 0.0) * 7.0, 4, self.hurst, self.seed) * 0.022;
        let hack = noise(Vec3::new(a.cos() * 9.0, a.sin() * 9.0, r * 2.2), self.seed ^ 77) * 0.012 * grow;
        let rib = (r * 24.0 + 2.5 * noise(Vec3::new(l.x, l.y, 3.0) * 2.0, self.seed ^ 5)).sin() * 0.0025 * (1.0 - grow * 0.5);
        f * (base + hack + rib)
    }
}

#[derive(PartialEq)]
struct Front {
    t: f32,
    c: usize,
    from: usize,
}
impl Eq for Front {}
impl Ord for Front {
    fn cmp(&self, o: &Self) -> Ordering {
        o.t.total_cmp(&self.t).then(o.c.cmp(&self.c))
    }
}
impl PartialOrd for Front {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}

pub struct Growth {
    pub center: Vec3,
    pub normal: Vec3,
    pub half: f32,
    /// Remote pull across the crack plane, in units of toughness.
    pub stress: f32,
    /// How uneven the rock's toughness is, 0..1.
    pub hetero: f32,
    /// Bedding normal and strength: weak layers steer and stop cracks.
    pub bedding: Option<(Vec3, f32, f32)>,
    pub bend: f32,
    pub rough: f32,
    pub hurst: f32,
    pub aperture: f32,
    pub role: Role,
    pub seed: u32,
}

/// Grow one crack through rock that already holds `prior` cracks.
pub fn grow(g: &Growth, prior: &[Crack]) -> Option<Crack> {
    let (u, v) = basis(g.normal);
    let spin = unit(hash_u32(g.seed)) * std::f32::consts::TAU;
    let (u, v) = (u * spin.cos() + v * spin.sin(), v * spin.cos() - u * spin.sin());
    let frame = Mat3::from_cols(u, v, g.normal);
    let cell = 2.0 * g.half / (N - 1) as f32;
    let mut h = vec![0f32; N * N];
    let mut t = vec![f32::INFINITY; N * N];
    let mut slope = vec![(0f32, 0f32); N * N];
    let mut heap = BinaryHeap::new();
    let start = (N / 2) * N + N / 2;
    heap.push(Front { t: 0.0, c: start, from: start });
    let bounding = g.role == Role::Bounding;
    let mut reach = 0f32;
    let mut count = 0;
    let pos = |c: usize, hh: f32| {
        let (i, j) = (c % N, c / N);
        let (x, y) = (i as f32 * cell - g.half, j as f32 * cell - g.half);
        (x, y, g.center + u * x + v * y + g.normal * hh)
    };
    while let Some(Front { t: time, c, from }) = heap.pop() {
        if t[c].is_finite() {
            continue;
        }
        let (px, py, _) = pos(from, 0.0);
        let (x, y, _) = pos(c, 0.0);
        let (sx, sy) = slope[from];
        let height = h[from] + sx * (x - px) + sy * (y - py);
        let p = pos(c, height).2;
        // Stress at the tip: remote pull, less what open neighbours have already released.
        let r = (x * x + y * y).sqrt();
        let mut s = g.stress;
        let (mut tx, mut ty) = (0.0, 0.0);
        let mut stop = false;
        let pp = pos(from, h[from]).2;
        for k in prior.iter().filter(|k| k.role != Role::Vein) {
            let l = k.local(p);
            let rad = l.truncate().length();
            if rad > k.half * 1.42 || l.z.abs() > k.reach {
                continue;
            }
            if let (Some(a), Some(b)) = (k.side(p), k.side(pp)) {
                if a * b <= 0.0 && c != start {
                    stop = true; // it met a free surface
                    break;
                }
                let align = g.normal.dot(k.frame.z_axis);
                // The joints that freed the block relieve only its skin: frost, heat and swelling load it from inside.
                let span = if k.role == Role::Bounding { 0.12 } else { k.reach.max(0.05) };
                let d = a.abs() / span;
                // Relief on the axis of a penny-shaped crack.
                let relief = 1.0 - (d * d * d) / (d * d + 0.35).powf(1.5);
                s *= 1.0 - relief * align * align * if bounding { 0.0 } else { 0.95 };
                // Turn to meet the free surface squarely.
                let w = (-d * 5.0).exp() * align * g.bend * 1.6;
                tx += w * k.frame.z_axis.dot(u);
                ty += w * k.frame.z_axis.dot(v);
            }
        }
        if stop {
            continue;
        }
        let mut tough = 1.0 + g.hetero * 0.9 * fbm(p * 3.1, 3, 0.6, 9001);
        if let Some((bn, freq, strength)) = g.bedding {
            tough *= 1.0 + strength * 0.8 * noise(Vec3::new(p.dot(bn) * freq, 0.3, 0.7), 4242);
        }
        // Pull fades away from the flaw that gathered it, so tips die out raggedly.
        let fade = if bounding { 1.0 } else { 1.0 - 0.75 * (r / g.half).powi(2) };
        let ki = s * fade * (std::f32::consts::PI * (r + 0.10)).sqrt();
        let ratio = ki / tough.max(0.15);
        if !bounding && ratio < 0.72 {
            continue; // below the stress-corrosion limit: the crack rests
        }
        t[c] = time;
        h[c] = height;
        reach = reach.max(r);
        count += 1;
        // The front prefers the weak side: tilt towards falling toughness, then relax to the pull direction.
        let e = cell * 2.0;
        let up = fbm((p + g.normal * e) * 2.4, 3, 0.7, 31337);
        let dn = fbm((p - g.normal * e) * 2.4, 3, 0.7, 31337);
        let kick = (dn - up) / (2.0 * e) * 0.05 * g.hetero;
        let dir = glam::Vec2::new(x, y).normalize_or(glam::Vec2::X);
        let nx = noise(p * 2.0, 551) * 0.5;
        slope[c] = (
            ((sx * 0.86 + tx * 0.14) + kick * dir.x + nx * 0.06 * g.hetero).clamp(-1.1, 1.1),
            ((sy * 0.86 + ty * 0.14) + kick * dir.y + nx * 0.06 * g.hetero).clamp(-1.1, 1.1),
        );
        let speed = ratio.clamp(0.5, 3.0).powi(6);
        let (i, j) = (c % N, c / N);
        for (di, dj) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
            let (a, b) = (i as i32 + di, j as i32 + dj);
            if a < 0 || b < 0 || a >= N as i32 || b >= N as i32 {
                continue;
            }
            let o = b as usize * N + a as usize;
            if !t[o].is_finite() {
                let len = ((di * di + dj * dj) as f32).sqrt() * cell;
                heap.push(Front { t: time + len / speed, c: o, from: c });
            }
        }
    }
    if count < 40 {
        return None; // the flaw never opened
    }
    // Neighbouring paths arrive with slightly different heights. Knit them, and carry heights past the tip
    // so sampling at the rim stays smooth.
    for pass in 0..10 {
        let src = h.clone();
        for j in 1..N - 1 {
            for i in 1..N - 1 {
                let o = j * N + i;
                let live = t[o].is_finite();
                if live && pass > 2 {
                    continue;
                }
                let (mut sum, mut w) = (0.0, 0.0);
                for q in [o - 1, o + 1, o - N, o + N, o - N - 1, o - N + 1, o + N - 1, o + N + 1] {
                    if t[q].is_finite() || src[q] != 0.0 {
                        sum += src[q];
                        w += 1.0;
                    }
                }
                if w > 0.0 {
                    h[o] = if live { lerp(src[o], sum / w, 0.6) } else { sum / w };
                }
            }
        }
    }
    Some(Crack { center: g.center, frame, half: g.half, h, t, reach: reach.max(0.02), aperture: g.aperture, role: g.role, seed: g.seed, rough: g.rough, hurst: g.hurst })
}
