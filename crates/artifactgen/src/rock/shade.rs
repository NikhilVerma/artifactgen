//! The shade a thing throws on the ground round its foot. Without it a rock looks pasted on, and grass hides it from
//! screen-space effects.
use super::hull::Hull;
use crate::mesh::*;
use crate::skin::Bvh;
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;

/// Lay it flat on the ground, centred on `mid`, and multiply the ground and the lower part of any grass by it.
/// It is white at the rim, so it needs no blending edge.
pub struct GroundShade {
    /// How much sky each spot sees, 255 for all of it. The same value in red, green, blue, and one minus it in alpha.
    pub tex: Tex,
    /// Width (x) and depth (z) it covers, in metres. u runs along +x and v along +z.
    pub metres: Vec2,
    pub mid: Vec2,
}
/// Works for anything that stands on y = 0: rocks, walls, tree trunks. Give it a far level of detail; it only needs the shape.
/// It reaches about half a width beyond each side.
pub fn ground_shade(m: &MeshData, pixels: u32) -> GroundShade {
    let n = pixels.clamp(16, 1024) as usize;
    let (lo, hi) = if m.pos.is_empty() { (Vec3::ZERO, Vec3::ONE) } else { m.bounds() };
    let (a, b) = (Vec2::new(lo.x, lo.z), Vec2::new(hi.x, hi.z));
    let reach = ((b - a).max_element().min((hi.y - lo.y) * 1.6) * 0.5).max(1e-3);
    let (mid, metres) = ((a + b) * 0.5, b - a + reach * 2.0);
    let bvh = Bvh::new(&m.pos, &m.idx);
    let far = reach * 6.0;
    // The mesh dips under the ground, so look from a little above it.
    let up = (hi.y - lo.y) * 0.004;
    const RAYS: usize = 96;
    let sky: Vec<f32> = (0..n * n).into_par_iter().map(|i| {
        let uv = (Vec2::new((i % n) as f32, (i / n) as f32) + 0.5) / n as f32;
        let p = mid + (uv - 0.5) * metres;
        let turn = unit(hash_u32(i as u32)) * std::f32::consts::TAU;
        let open = (0..RAYS).filter(|k| {
            // Even ground gathers most light from above.
            let r2 = (*k as f32 + 0.5) / RAYS as f32;
            let (r, t) = (r2.sqrt(), *k as f32 * 2.399_963 + turn);
            bvh.hit(Vec3::new(p.x, up, p.y), Vec3::new(r * t.cos(), (1.0 - r2).sqrt(), r * t.sin()), far).is_none()
        }).count() as f32 / RAYS as f32;
        let e = (uv.min(1.0 - uv) * metres).min_element() / reach;
        lerp(1.0, open, smoothstep(0.0, 0.7, e))
    }).collect();
    // A soft pass takes the grain of the rays out.
    let at = |x: i32, y: i32| sky[y.clamp(0, n as i32 - 1) as usize * n + x.clamp(0, n as i32 - 1) as usize];
    let data = (0..n * n).flat_map(|i| {
        let (x, y) = ((i % n) as i32, (i / n) as i32);
        let v = (0..25i32).map(|k| { let (u, v) = (k % 5 - 2, k / 5 - 2); let w = (3 - u.abs()) * (3 - v.abs()); at(x + u, y + v) * w as f32 }).sum::<f32>() / 81.0;
        let v = (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [v, v, v, 255 - v]
    }).collect();
    GroundShade { tex: Tex::new(n as u32, n as u32, TexKind::Linear, data), metres, mid }
}
impl Hull {
    /// How far a point lies outside this shape: metres to its nearest face plane, 0 inside.
    fn beyond(&self, p: Vec3) -> f32 {
        self.idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| self.points[i as usize]); (p - a).dot((b - a).cross(c - a).normalize_or_zero()) }).fold(0.0, f32::max)
    }
}
/// How far a mesh stands out of its colliders at worst, in metres.
pub fn proud(m: &MeshData, hulls: &[Hull]) -> f32 {
    m.pos.par_iter().map(|p| hulls.iter().map(|h| h.beyond(*p)).fold(f32::MAX, f32::min)).reduce(|| 0.0, f32::max)
}
