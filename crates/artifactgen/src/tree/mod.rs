//! Trees, hedges, reeds and climbers. Limbs grow towards the light and take their thickness from what they carry.
mod bark;
mod climb;
mod earth;
mod far;
mod foliage;
mod foot;
mod grow;
pub mod hang;
mod life;
mod limbs;
mod low;
mod shade;

pub use climb::{Climber, Ivy, hanging_moss};
pub(crate) use climb::hanging_threads;
pub use earth::{Earth, LITTER, Mound};
pub use far::{FarTree, TURNS, Turning};
pub use foliage::Leafage;
pub use foot::{Foot, Root};
pub use grow::{TreeAsset, TreeLod, TreeParams, generate_tree};
pub use limbs::{RootParams, broken_limb, broken_limb_parts, root_flare, root_flare_on};
pub use low::{Hedge, Reeds};
use crate::mesh::*;
use crate::util::*;
use glam::{Vec2, Vec3};

/// Leaves of one plant: a mesh with cut-out pictures on it. Draw it double sided, with an alpha cut at one half.
pub struct Leaves {
    pub mesh: MeshData,
    pub tex: PbrTextures,
}
/// One bent card with a picture on it. `along` is where the picture's top points and `n` is its front.
#[allow(clippy::too_many_arguments)]
fn card(m: &mut MeshData, at: Vec3, along: Vec3, n: Vec3, size: Vec2, k: usize, bend: f32, rows: usize, soft: Vec3, give: [f32; 2], sky: f32) {
    let along = along.normalize_or(Vec3::Y);
    let side = along.cross(n).normalize_or(basis(along).0);
    let n = side.cross(along);
    let first = m.pos.len() as u32;
    for i in 0..=rows {
        let v = i as f32 / rows as f32;
        for u in [-1.0f32, 1.0] {
            let p = at + along * size.y * v + side * u * size.x * 0.5 - n * bend * size.y * v * v;
            let face = (n + along * bend * v * 2.0 + side * u * 0.25).normalize();
            // Seen as a whole, a crown is lit like a solid thing. So the card borrows some of its direction.
            let nn = (face + soft).normalize_or(face);
            let t = (side - nn * side.dot(nn)).normalize_or(basis(nn).0);
            m.push(p, nn, foliage::slot(k, u, v), t.extend(if nn.cross(t).dot(along) > 0.0 { -1.0 } else { 1.0 }), Vec2::new(lerp(give[0], give[1], v).clamp(0.0, 0.99), sky));
        }
    }
    for i in 0..rows as u32 {
        let a = first + i * 2;
        m.idx.extend([a, a + 1, a + 3, a, a + 3, a + 2]);
    }
}
/// A card folded along its middle like an open book. Seen edge on, one half still shows its face, so it never becomes a line. Four triangles.
#[allow(clippy::too_many_arguments)]
fn folded(m: &mut MeshData, at: Vec3, along: Vec3, n: Vec3, size: Vec2, k: usize, bend: f32, soft: Vec3, give: [f32; 2], sky: f32) {
    let along = along.normalize_or(Vec3::Y);
    let side = along.cross(n).normalize_or(basis(along).0);
    let n = side.cross(along);
    let first = m.pos.len() as u32;
    let (sin, cos) = 0.52f32.sin_cos();
    for v in [0.0f32, 1.0] {
        for u in [-1.0f32, 0.0, 1.0] {
            let p = at + along * size.y * v + (side * u * cos - n * u.abs() * sin) * size.x * 0.5 - n * bend * size.y * v * v;
            let face = (n + along * bend * v * 2.0 + side * u * sin).normalize();
            let nn = (face + soft).normalize_or(face);
            let t = (side - nn * side.dot(nn)).normalize_or(basis(nn).0);
            m.push(p, nn, foliage::slot(k, u, v), t.extend(if nn.cross(t).dot(along) > 0.0 { -1.0 } else { 1.0 }), Vec2::new(lerp(give[0], give[1], v).clamp(0.0, 0.99), sky));
        }
    }
    for a in [first, first + 1] { m.idx.extend([a, a + 1, a + 4, a, a + 4, a + 3]) }
}
/// A tube through points with a radius each. `round` whole repeats of the bark go round it.
struct Tube<'a> {
    pts: &'a [(Vec3, f32)],
    sides: u32,
    /// Metres one bark tile covers.
    tile: Vec2,
    round: f32,
    /// Extra radius by direction and point, for roots. 1 is none.
    swell: &'a dyn Fn(usize, f32) -> f32,
    give: &'a dyn Fn(Vec3) -> f32,
    /// A torn end instead of a tip.
    torn: Option<u32>,
}
/// Returns the first index after the bark sides.
fn tube(m: &mut MeshData, t: &Tube) -> usize {
    if t.pts.len() < 2 { return m.idx.len() }
    let first = m.pos.len() as u32;
    let mut x = basis((t.pts[1].0 - t.pts[0].0).normalize_or(Vec3::Y)).0;
    let mut v = 0.0;
    let n = t.pts.len();
    let row = t.sides + 1;
    let ring = |m: &mut MeshData, p: Vec3, r: f32, d: Vec3, x: Vec3, v: f32, i: usize, slope: f32| {
        let y = d.cross(x);
        for k in 0..=t.sides {
            let a = k as f32 / t.sides as f32 * std::f32::consts::TAU;
            let out = x * a.cos() + y * a.sin();
            let e = 0.06;
            let w = (t.swell)(i, a);
            let turn = ((t.swell)(i, a + e) - (t.swell)(i, a - e)) / (2.0 * e) / w;
            let round = y * a.cos() - x * a.sin();
            let nn = (out - round * turn - d * slope).normalize();
            let tt = (round - nn * round.dot(nn)).normalize();
            let q = p + out * r * w;
            m.push(q, nn, Vec2::new(k as f32 / t.sides as f32 * t.round, -v), tt.extend(if nn.cross(tt).dot(d) > 0.0 { -1.0 } else { 1.0 }), Vec2::new((t.give)(q), 1.0));
        }
    };
    for i in 0..n {
        let (p, r) = t.pts[i];
        let (a, b) = (t.pts[i.saturating_sub(1)], t.pts[(i + 1).min(n - 1)]);
        let d = (b.0 - a.0).normalize_or(Vec3::Y);
        x = (x - d * x.dot(d)).normalize_or(basis(d).0);
        if i > 0 {
            let r = ((r + t.pts[i - 1].1) * 0.5).max(t.pts[0].1 * 0.25);
            v += p.distance(t.pts[i - 1].0) * t.round * t.tile.x / (std::f32::consts::TAU * r) / t.tile.y;
        }
        ring(m, p, r, d, x, v, i, ((b.1 - a.1) / b.0.distance(a.0).max(1e-4)).clamp(-1.0, 1.0));
    }
    let mut join = |a: u32, b: u32| for k in 0..t.sides { m.idx.extend([a + k, a + k + 1, b + k + 1, a + k, b + k + 1, b + k]) };
    for i in 0..n as u32 - 1 { join(first + i * row, first + (i + 1) * row) }
    let bark_end = m.idx.len();
    // Close the end: a torn limb ends in splinters, a living one in a bud.
    let (p, r) = t.pts[n - 1];
    let d = (p - t.pts[n - 2].0).normalize_or(Vec3::Y);
    let last = first + (n as u32 - 1) * row;
    let y = d.cross(x);
    let base = m.pos.len() as u32;
    if let Some(seed) = t.torn {
        for k in 0..=t.sides {
            let a = (k % t.sides) as f32 / t.sides as f32 * std::f32::consts::TAU;
            let out = x * a.cos() + y * a.sin();
            let long = r * (0.2 + 2.6 * unit(hash_u32(seed ^ (k % t.sides) * 77)).powi(3) + 0.9 * (1.0 + (a + seed as f32).sin()));
            m.push(p + out * r * 0.72 + d * long, (out + d * 0.4).normalize(), Vec2::new(k as f32 / t.sides as f32 * t.round, -v - long / t.tile.y), (y * a.cos() - x * a.sin()).extend(-1.0), Vec2::new((t.give)(p), 0.8));
        }
        for k in 0..t.sides { m.idx.extend([last + k, last + k + 1, base + k + 1, last + k, base + k + 1, base + k]) }
        // The hollow between the splinters looks inwards, so it needs corners of its own.
        for k in 0..=t.sides {
            let a = (k % t.sides) as f32 / t.sides as f32 * std::f32::consts::TAU;
            let i = (base + k) as usize;
            let (p, uv, tan, aux) = (m.pos[i], m.uv[i], m.tan[i], m.aux[i]);
            m.push(p, (d * 0.5 - x * a.cos() - y * a.sin()).normalize(), uv, tan, aux);
        }
    }
    let rim = if t.torn.is_some() { base + row } else { last };
    let tip = m.push(if t.torn.is_some() { p - d * r * 0.1 } else { p + d * r }, d, Vec2::new(t.round * 0.5, -v - r / t.tile.y), x.extend(1.0), Vec2::new((t.give)(p), 0.7));
    for k in 0..t.sides { m.idx.extend([rim + k, rim + k + 1, tip]) }
    bark_end
}
