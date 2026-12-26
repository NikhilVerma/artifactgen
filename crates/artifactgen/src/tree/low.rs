//! Hedges and shrubs that fill a box, and reeds for shallow water.
use super::{foliage::*, *};
use serde::{Deserialize, Serialize};

/// A clipped hedge or a loose shrub that fills a box in metres. It stands on y = 0, centred in x and z.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hedge {
    pub size: Vec3,
    /// 1 is fresh from the shears, 0 is a wild round shrub.
    pub clipped: f32,
    pub triangles: u32,
    pub tint: Vec3,
    pub seed: u32,
    pub texture_size: u32,
}
impl Default for Hedge {
    fn default() -> Self {
        Hedge { size: Vec3::new(2.0, 1.2, 0.7), clipped: 0.8, triangles: 16_000, tint: Vec3::ONE, seed: 1, texture_size: 1024 }
    }
}
impl Hedge {
    pub fn fit(size: Vec3, seed: u32) -> Hedge {
        Hedge { size, seed, ..Default::default() }
    }
    pub fn grow(&self) -> Leaves {
        let mut rng = Rng::new(self.seed as u64 ^ 0x6ed6);
        let mut mesh = MeshData::default();
        let half = self.size * 0.5;
        let n = (self.triangles / 2).max(20) as usize;
        let area = 2.0 * (self.size.x * self.size.y + self.size.z * self.size.y) + self.size.x * self.size.z;
        let span = Leafage::Hedge.span();
        // Cards lie three deep. Few cards must be large ones, but never wider than a third of the hedge.
        let s = (area * 3.2 / (n as f32 * span.x * span.y)).sqrt().clamp(0.8, half.min_element() * 0.9 / span.y + 0.8);
        let round = half.min_element() * lerp(0.95, 0.16, self.clipped);
        let inset = span.y * s * 0.45;
        for _ in 0..n {
            // A spot on the box, by area, with rounded edges.
            let f = Vec3::new(half.y * half.z, half.x * half.z * 0.5, half.x * half.y);
            let t = rng.f() * f.element_sum();
            let k = if t < f.x { 0 } else if t < f.x + f.y { 1 } else { 2 };
            let mut q = Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));
            q[k] = if k == 1 || rng.chance(0.5) { 1.0 } else { -1.0 };
            let p = q * half;
            let core = (half - round).max(Vec3::ZERO);
            let c = Vec3::new(p.x.clamp(-core.x, core.x), p.y.clamp(-half.y, core.y), p.z.clamp(-core.z, core.z));
            let out = (p - c).normalize_or(Vec3::Y);
            let lump = lerp(1.3, 0.05, self.clipped) * fbm(p * 2.6, 3, 0.7, self.seed);
            let deep = rng.f().powi(2) * 0.40;
            let at = c + out * (round - inset - (deep + lump.max(-0.25) * 0.5) * half.min_element());
            let along = (out + Vec3::Y * 0.45 + rng.dir() * 0.75).normalize();
            let front = (out * 0.6 + Vec3::Y * 0.5 + rng.dir() * 0.7).normalize();
            let sway = 0.012 * (at.y / half.y + 1.0) * lerp(2.0, 1.0, self.clipped);
            card(&mut mesh, at + Vec3::Y * half.y, along, front, span * s * rng.range(0.75, 1.2), rng.int(SLOTS), 0.15, 1, out * 0.8, [sway * 0.6, sway], lerp(1.0, 0.22, (deep / 0.40).sqrt()) * lerp(0.6, 1.0, smoothstep(-1.0, 0.0, at.y / half.y)));
        }
        // Leaves reach past the sprigs' roots. Draw them all in until the hedge fills its box and no more.
        let (lo, hi) = mesh.bounds();
        let k = self.size / (hi - lo).max(Vec3::splat(1e-3));
        let foot = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
        mesh.pos.iter_mut().for_each(|p| *p = (*p - foot) * k);
        Leaves { mesh, tex: paint(Leafage::Hedge, self.seed, self.texture_size, self.tint) }
    }
}
/// A stand of reeds round the origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reeds {
    /// Width and depth of the stand, and height, in metres.
    pub size: Vec3,
    /// Stems for each square metre.
    pub density: f32,
    pub heads: f32,
    pub triangles: u32,
    pub tint: Vec3,
    pub seed: u32,
    pub texture_size: u32,
}
impl Default for Reeds {
    fn default() -> Self {
        Reeds { size: Vec3::new(1.6, 1.9, 1.2), density: 60.0, heads: 0.35, triangles: 12_000, tint: Vec3::ONE, seed: 1, texture_size: 1024 }
    }
}
impl Reeds {
    pub fn grow(&self) -> Leaves {
        let mut rng = Rng::new(self.seed as u64 ^ 0x4eed);
        let mut mesh = MeshData::default();
        // A stem costs about 66 triangles. When that is too many, fewer and wider ones stand in.
        let want = (self.size.x * self.size.z * std::f32::consts::FRAC_PI_4 * self.density).max(1.0);
        let n = want.min(self.triangles as f32 / 66.0).max(1.0);
        let fat = (want / n).powf(0.5).min(2.5);
        for i in 0..n as u32 {
            let q = rng.disc() * (0.85 + 0.15 * rng.f());
            let foot = Vec3::new(q.x * self.size.x * 0.5, 0.0, q.y * self.size.z * 0.5);
            let tall = self.size.y * rng.range(0.62, 1.0) * lerp(1.0, 0.75, q.length_squared());
            let lean = Vec3::new(q.x * 0.10 + rng.normal() * 0.05, 1.0, q.y * 0.10 + rng.normal() * 0.05).normalize();
            let strand = (i % 64) as f32;
            let give = |y: f32| (0.28 * self.size.y * (y / self.size.y).clamp(0.0, 1.0).powi(2)).min(0.9);
            let turn = rng.f() * std::f32::consts::TAU;
            let first = mesh.pos.len();
            for a in [turn, turn + 1.57] {
                card(&mut mesh, foot - Vec3::Y * 0.05, lean, Vec3::new(a.cos(), 0.0, a.sin()), Vec2::new(0.009 * fat, tall * 0.9), rng.int(12), 0.03, 3, Vec3::Y * 0.4, [0.0, give(tall * 0.9)], 0.8);
            }
            for l in 0..5 + rng.int(3) {
                let v = rng.range(0.12, 0.85);
                let a = turn + l as f32 * std::f32::consts::PI + rng.normal() * 0.4;
                let out = Vec3::new(a.cos(), 0.0, a.sin());
                let len = self.size.y * rng.range(0.20, 0.38);
                card(&mut mesh, foot + lean * tall * v, (lean + out * rng.range(0.3, 0.7)).normalize(), (Vec3::Y - out * 0.5).normalize(), Vec2::new(0.022 * fat, len), rng.int(12), rng.range(0.25, 0.7), 4, Vec3::Y * 0.3, [give(tall * v), (give(tall * v) + 0.12 * len).min(0.95)], lerp(0.45, 1.0, v));
            }
            if rng.chance(self.heads) {
                card(&mut mesh, foot + lean * tall * 0.86, (lean + Vec3::new(rng.normal(), 0.0, rng.normal()) * 0.2).normalize(), rng.dir(), Vec2::new(0.07, 0.24), 12 + rng.int(4), 0.35, 3, Vec3::Y * 0.3, [give(tall * 0.86), give(tall) + 0.02], 1.0);
            }
            mesh.aux[first..].iter_mut().for_each(|a| a.x += strand);
        }
        Leaves { mesh, tex: paint(Leafage::Reed, self.seed, self.texture_size, self.tint) }
    }
}
