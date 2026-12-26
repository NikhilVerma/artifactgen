//! Loose parts for a trunk that a game already has. They hide where it meets the ground, and break up a smooth pole.
//! Use bark of the same kind on them: `Material::Bark` over 1 x 1 m, or the trunk's own sheet at that size.
use super::*;
use std::f32::consts::TAU;

const TILE: Vec2 = Vec2::ONE;
/// Roots that leave a trunk of this width and dive into the ground. Stand it at the foot, on y = 0. `reach` is the metres
/// from the middle to the longest root's end.
pub fn root_flare(trunk_width: f32, reach: f32, seed: u32) -> MeshData {
    let mut rng = Rng::new(seed as u64 ^ 0x2007);
    let r = (trunk_width * 0.5).max(0.02);
    let reach = reach.max(r * 1.5);
    let mut m = MeshData::default();
    let n = 5 + rng.int(3);
    for i in 0..n {
        let mut a = (i as f32 + rng.range(-0.28, 0.28)) / n as f32 * TAU;
        let long = (reach - r * 0.5) * rng.range(0.6, 1.0);
        let (thick, high) = (r * rng.range(0.30, 0.46), r * rng.range(1.1, 2.0));
        let bend = rng.range(-0.5, 0.5);
        let rows = 12;
        let mut p = Vec2::from_angle(a) * r * 0.5;
        let pts: Vec<(Vec3, f32)> = (0..=rows).map(|k| {
            let t = k as f32 / rows as f32;
            if k > 0 { a += bend / rows as f32; p += Vec2::from_angle(a) * long / rows as f32 }
            // Steep at the trunk, then along the ground, and under it at the end.
            let w = thick * lerp(1.0, 0.22, t.powf(0.8));
            (Vec3::new(p.x, high * (-5.5 * t).exp() + w * 0.35 - w * 1.6 * smoothstep(0.55, 1.0, t), p.y), w)
        }).collect();
        // A root is higher than it is wide.
        let swell = |k: usize, b: f32| 1.0 + 0.10 * (b * 2.0 + k as f32 * 0.4 + i as f32).sin();
        tube(&mut m, &Tube { pts: &pts, sides: 10, tile: TILE, round: (TAU * thick / TILE.x).round().max(1.0), swell: &swell, give: &|_| 0.0, torn: None });
    }
    m
}
/// The stump of a limb that a storm took. It starts at the origin, points along +z and ends in splinters.
/// Push the start a little into the trunk.
pub fn broken_limb(width: f32, length: f32, seed: u32) -> MeshData {
    let mut rng = Rng::new(seed as u64 ^ 0x11b0);
    let r = (width * 0.5).max(0.005);
    let rows = ((length / r / 1.5) as usize).clamp(4, 24);
    let mut d = Vec3::Z;
    let mut p = Vec3::ZERO;
    let pts: Vec<(Vec3, f32)> = (0..=rows).map(|k| {
        let t = k as f32 / rows as f32;
        if k > 0 { d = (d + rng.dir() * 0.14).normalize(); p += d * length / rows as f32 }
        // A collar where it leaves the trunk.
        (p, r * (lerp(1.0, 0.8, t) + 0.35 * (-t * length / r * 0.9).exp()))
    }).collect();
    let mut m = MeshData::default();
    tube(&mut m, &Tube { pts: &pts, sides: 14, tile: TILE, round: (TAU * r / TILE.x).round().max(1.0), swell: &|_, _| 1.0, give: &|_| 0.0, torn: Some(seed) });
    m
}
