//! Dresses a mesh somebody else made. The shape stays as it is; the textures know its edges, corners, ledges and foot.
use super::{Growth, bvh::Bvh, sheet::Heights, space::Space, stuff::*};
use crate::mesh::*;
use crate::rock::{atlas, bake::bleed};
use crate::util::*;
use glam::{Mat3, Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WeatherParams {
    pub material: Material,
    pub growth: Growth,
    pub seed: u32,
    pub texture_size: u32,
    /// Two faces that meet at more than this many degrees make an edge.
    pub crease: f32,
    /// How far things shade each other, in metres.
    pub reach: f32,
    /// Where the ground is. None takes the lowest point of the mesh.
    pub ground: Option<f32>,
}
impl Default for WeatherParams {
    fn default() -> Self {
        WeatherParams { material: Material::Masonry(Masonry::default()), growth: Growth::default(), seed: 1, texture_size: 2048, crease: 32.0, reach: 1.2, ground: None }
    }
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum WeatherError {
    /// No triangles, or a corner that is not a number.
    BadMesh,
}
impl std::fmt::Display for WeatherError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "the mesh has no triangles, or a corner that is not a number")
    }
}
impl std::error::Error for WeatherError {}

pub struct Weathered {
    /// The same triangles in the same order, with new UVs and tangents. Corners are split where the texture has a border.
    pub mesh: MeshData,
    pub tex: PbrTextures,
    /// Real metres above or below the given shape.
    pub height: Heights,
    /// Red: joints, cracks and furrows. Green: dirt. Blue: water stains. Alpha: moss.
    pub mask: Tex,
    /// Millimetres that one texel covers.
    pub texel_mm: f32,
    pub ms: f32,
}

/// What the shape itself says about a place.
struct Shape {
    pos: Vec<Vec3>,
    idx: Vec<u32>,
    flat: Vec<Vec3>,
    /// Metres across and along, for each corner of each triangle.
    uv: Vec<[Vec2; 3]>,
    edges: Vec<Edge>,
    grid: HashMap<[i32; 3], Vec<u32>>,
}
struct Edge {
    a: Vec3,
    b: Vec3,
    outer: bool,
    /// Upright, so a wall turns here: its name, and the direction that tells its two sides apart.
    corner: Option<(u32, Vec3)>,
    /// The way its two faces look.
    faces: [Vec3; 2],
}
const CELL: f32 = 0.9;
/// Points this close are the same corner. Game meshes split corners for their textures.
fn weld(pos: &[Vec3], ext: f32) -> Vec<u32> {
    let q = 1.0 / (ext * 2e-5).max(1e-5);
    let mut seen = HashMap::new();
    pos.iter().enumerate().map(|(i, p)| *seen.entry((*p * q).round().to_array().map(|v| v as i64)).or_insert(i as u32)).collect()
}
impl Shape {
    fn new(m: &MeshData, crease: f32, along: bool) -> Shape {
        let (lo, hi) = m.bounds();
        let name = weld(&m.pos, (hi - lo).max_element());
        let pos = m.pos.clone();
        let idx: Vec<u32> = m.idx.iter().map(|i| name[*i as usize]).collect();
        let nt = idx.len() / 3;
        let flat: Vec<Vec3> = idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| pos[i as usize]); (b - a).cross(c - a).normalize_or_zero() }).collect();
        let mut sides: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for (t, v) in idx.chunks_exact(3).enumerate() {
            for k in 0..3 {
                let (a, b) = (v[k], v[(k + 1) % 3]);
                if a != b {
                    sides.entry((a.min(b), a.max(b))).or_default().push(t as u32);
                }
            }
        }
        let sharp = crease.to_radians().cos();
        let mut near = vec![[u32::MAX; 3]; nt];
        let mut edges = vec![];
        let mut keys: Vec<_> = sides.keys().copied().collect();
        keys.sort_unstable();
        for (a, b) in keys {
            let [s, t] = sides[&(a, b)][..] else { continue };
            let (n, k) = (flat[s as usize], flat[t as usize]);
            if n.dot(k) >= sharp || n == Vec3::ZERO || k == Vec3::ZERO {
                for (x, y) in [(s, t), (t, s)] {
                    if let Some(q) = near[x as usize].iter_mut().find(|q| **q == u32::MAX) { *q = y }
                }
                continue;
            }
            let (p, q) = (pos[a as usize], pos[b as usize]);
            let mid = |t: u32| idx[t as usize * 3..][..3].iter().map(|i| pos[*i as usize]).sum::<Vec3>() / 3.0;
            let outer = (mid(t) - p).dot(n) < 0.0;
            let up = (q - p).normalize_or_zero().y.abs() > 0.80 && n.y.abs() < 0.5 && k.y.abs() < 0.5;
            // Pieces of one upright corner share a name, wherever it was cut into triangles.
            let c = (p + q) * 0.5;
            let corner = (outer && up).then(|| (hash3((c.x * 3.0).round() as i32, 0, (c.z * 3.0).round() as i32, 9), (n + k).cross(Vec3::Y).normalize_or(Vec3::X)));
            edges.push(Edge { a: p, b: q, outer, corner, faces: [n, k] });
        }
        let mut grid: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (i, e) in edges.iter().enumerate() {
            let n = ((e.b - e.a).length() / (CELL * 0.5)).ceil() as i32;
            for k in 0..=n {
                let c = (e.a.lerp(e.b, k as f32 / n.max(1) as f32) / CELL).floor();
                for o in 0..27 {
                    let l = grid.entry([c.x as i32 + o % 3 - 1, c.y as i32 + o / 3 % 3 - 1, c.z as i32 + o / 9 - 1]).or_default();
                    if l.last() != Some(&(i as u32)) { l.push(i as u32) }
                }
            }
        }
        let axis = if along { limbs(&pos, &idx, &flat, &near) } else { vec![Vec3::Y; nt] };
        let uv = unroll(&pos, &idx, &flat, &near, &axis);
        Shape { pos, idx, flat, uv, edges, grid }
    }
    fn edges(&self, p: Vec3, n: Vec3) -> (f32, f32, Option<(u32, f32, bool)>) {
        let (mut out, mut nook, mut corner) = (9f32, 9f32, None::<(u32, f32, bool)>);
        let c = (p / CELL).floor();
        for i in self.grid.get(&[c.x as i32, c.y as i32, c.z as i32]).into_iter().flatten() {
            let e = &self.edges[*i as usize];
            let l = e.b - e.a;
            let t = ((p - e.a).dot(l) / l.length_squared().max(1e-12)).clamp(0.0, 1.0);
            let d = (e.a + l * t).distance(p);
            if e.outer { out = out.min(d) } else { nook = nook.min(d) }
            // Only a corner of this very wall counts, not one of a ledge that sticks out of it.
            if let Some((name, side)) = e.corner
                && e.faces.iter().any(|f| f.dot(n) > 0.95 && (p - e.a).dot(*f).abs() < 0.02)
                && p.y > e.a.y.min(e.b.y) - 0.01
                && p.y < e.a.y.max(e.b.y) + 0.01
            {
                // Measured level, so a stone at a leaning corner keeps its length.
                let up = (p.y - e.a.y) / l.y;
                let d = (e.a + l * up).distance(p);
                if corner.is_none_or(|c| d < c.1) { corner = Some((name, d, n.dot(side) > 0.0)) }
            }
        }
        (out, nook, corner)
    }
}
/// The direction a limb grows in at each triangle: the one its normals all avoid.
fn limbs(pos: &[Vec3], idx: &[u32], flat: &[Vec3], near: &[[u32; 3]]) -> Vec<Vec3> {
    let nt = flat.len();
    let area: Vec<f32> = idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| pos[i as usize]); (b - a).cross(c - a).length() }).collect();
    let mut m: Vec<Mat3> = (0..nt).map(|t| { let n = flat[t]; Mat3::from_cols(n * n.x, n * n.y, n * n.z) * area[t] }).collect();
    // Look about once round the limb, however finely it was cut.
    for _ in 0..((nt as f32).sqrt() as usize).clamp(4, 40) {
        m = (0..nt).into_par_iter().map(|t| near[t].iter().filter(|a| **a != u32::MAX).fold(m[t], |s, a| s + m[*a as usize]) * 0.25).collect();
    }
    let mut ax: Vec<Vec3> = (0..nt)
        .into_par_iter()
        .map(|t| {
            // The weakest axis: power steps on (trace - M).
            let k = m[t];
            let tr = k.x_axis.x + k.y_axis.y + k.z_axis.z;
            let b = Mat3::from_diagonal(Vec3::splat(tr.max(1e-12))) - k;
            let mut v = Vec3::new(0.13, 0.98, 0.11);
            for _ in 0..24 { v = (b * v).normalize_or(Vec3::Y) }
            if v.y < 0.0 { -v } else { v }
        })
        .collect();
    for _ in 0..6 {
        ax = (0..nt).map(|t| near[t].iter().filter(|a| **a != u32::MAX).fold(ax[t] * 1.5, |s, a| { let b = ax[*a as usize]; s + if b.dot(ax[t]) < 0.0 { -b } else { b } }).normalize_or(Vec3::Y)).collect();
    }
    ax
}
/// Rolls each smooth part of the shape out flat: metres round it, and metres along `axis`.
fn unroll(pos: &[Vec3], idx: &[u32], flat: &[Vec3], near: &[[u32; 3]], axis: &[Vec3]) -> Vec<[Vec2; 3]> {
    let nt = flat.len();
    let mut uv = vec![[Vec2::splat(f32::NAN); 3]; nt];
    let frame = |t: usize| {
        let n = flat[t];
        // On a floor there is no up. Any steady direction will do.
        let v = (axis[t] - n * axis[t].dot(n)).try_normalize().filter(|_| axis[t].dot(n).abs() < 0.95).unwrap_or((Vec3::NEG_Z - n * -n.z).normalize_or(Vec3::X));
        (v.cross(n), v)
    };
    for s in 0..nt {
        if !uv[s][0].x.is_nan() {
            continue;
        }
        let p = pos[idx[s * 3] as usize];
        let (u, v) = frame(s);
        // Walls keep their real height, so courses run level round every corner.
        let first = Vec2::new(p.dot(u), if axis[s] == Vec3::Y && v.y > 0.3 { p.y / v.y } else { p.dot(v) });
        let mut queue = std::collections::VecDeque::from([(s, 0usize, first)]);
        while let Some((t, k, at)) = queue.pop_front() {
            if !uv[t][0].x.is_nan() {
                continue;
            }
            let (u, v) = frame(t);
            let v3 = [0, 1, 2].map(|i| pos[idx[t * 3 + i] as usize]);
            uv[t] = v3.map(|q| at + Vec2::new((q - v3[k]).dot(u), (q - v3[k]).dot(v)));
            for a in near[t].iter().filter(|a| **a != u32::MAX) {
                let a = *a as usize;
                if uv[a][0].x.is_nan() && let Some((i, j)) = (0..3).flat_map(|i| (0..3).map(move |j| (i, j))).find(|(i, j)| idx[t * 3 + i] == idx[a * 3 + j]) {
                    queue.push_back((a, j, uv[t][i]));
                }
            }
        }
    }
    uv
}

/// Dresses `mesh`: metres, Y up, triangles that face outwards. Normals are used if given.
pub fn weather(mesh: &MeshData, p: &WeatherParams) -> Result<Weathered, WeatherError> {
    if mesh.idx.len() < 3 || mesh.idx.iter().any(|i| *i as usize >= mesh.pos.len()) || mesh.pos.iter().any(|v| !v.is_finite()) {
        return Err(WeatherError::BadMesh);
    }
    let clock = Clock::start();
    let shape = Shape::new(mesh, p.crease, matches!(p.material, Material::Bark(_)));
    let size = p.texture_size.next_power_of_two().clamp(64, 8192);
    let s = size as usize;
    let base = p.ground.unwrap_or(mesh.bounds().0.y);
    // Every corner of every triangle gets its own normal: hard at edges, smooth elsewhere.
    let nrm = if mesh.nrm.len() == mesh.pos.len() { mesh.nrm.clone() } else { normals(&shape, p.crease) };
    let split = nrm.len() != mesh.pos.len();
    let mut m = if split {
        MeshData { pos: shape.idx.iter().map(|i| shape.pos[*i as usize]).collect(), nrm, idx: (0..shape.idx.len() as u32).collect(), ..Default::default() }
    } else {
        MeshData { pos: mesh.pos.clone(), nrm, idx: mesh.idx.clone(), ..Default::default() }
    };
    m.uv = vec![Vec2::ZERO; m.pos.len()];
    // Charts follow the welded shape, so give the packer shared corners where the normals agree.
    join(&mut m);
    atlas::unwrap(&mut m, size);
    let (owner, texel) = cover(&m, s);
    let bvh = Bvh::new(&shape.pos, &shape.idx);
    // Light and water change slowly, so a quarter of the pixels is enough for them.
    let q = (s / 4).max(16);
    let (small, _) = cover(&m, q);
    let mut slow: Vec<[f32; 2]> = small.par_iter().enumerate().map(|(o, t)| {
        if *t == u32::MAX { return [f32::NAN; 2] }
        let (pt, n, _) = place(&m, &shape, *t as usize, o, q);
        [open(&bvh, pt, n, p.reach, hash_u32(o as u32)), drip(&bvh, &shape, pt, n)]
    }).collect();
    smooth(&mut slow, &small, &shape, q);
    let sp = Space::solid(p.seed, texel * 1.5);
    let done = paint(&owner, s, &|t, o| {
        let (pt, n, uv) = place(&m, &shape, t, o, s);
        let (edge, nook, corner) = shape.edges(pt, shape.flat[t]);
        let [open, drip] = sample(&slow, q, (o % s) as f32 + 0.5, (o / s) as f32 + 0.5, s);
        let spot = Spot { p: pt, n, uv, edge, nook, corner, open, drip, high: pt.y - base, stone: None };
        let look = |spot: &Spot| { let mut l = p.material.at(&sp, spot); let mask = p.growth.dress(&sp, spot, &mut l); (l, mask) };
        let (l, mask) = look(&spot);
        // The slope of the relief along the texture's own two directions.
        let (x, y) = across(&m, t, n);
        let (gu, gv) = grad(&shape, t);
        let beside = |d: Vec3| {
            let pt = pt + d * texel;
            let (edge, nook, corner) = shape.edges(pt, shape.flat[t]);
            look(&Spot { p: pt, uv: uv + Vec2::new(d.dot(gu), d.dot(gv)) * texel, edge, nook, corner, high: pt.y - base, ..spot }).0.height
        };
        let slope = Vec2::new(beside(x) - l.height, beside(y) - l.height) / texel;
        // Outer edges are never razor sharp. Turn the normal a little towards the face round the corner.
        let bevel = 0.35 * smoothstep(0.012, 0.0, edge) * p.growth.wear;
        let round = if bevel > 0.0 { let d = shape.away(pt); Vec2::new(d.dot(x), d.dot(y)) * bevel } else { Vec2::ZERO };
        let normal = (Vec2::new(-slope.x, -slope.y).clamp_length_max(2.5) + round).extend(1.0).normalize();
        Texel { look: l, normal, open: open * (1.0 - 0.45 * mask[0]), mask }
    });
    Ok(Weathered { mesh: m, tex: done.0, height: done.1, mask: done.2, texel_mm: texel * 1e3, ms: clock.ms() })
}
/// One finished pixel. The normal is in the texture's own frame.
pub(super) struct Texel {
    pub look: Look,
    pub normal: Vec3,
    pub open: f32,
    pub mask: [f32; 4],
}
/// The texture's two directions on triangle `t`, as steps along the surface.
pub(super) fn across(m: &MeshData, t: usize, n: Vec3) -> (Vec3, Vec3) {
    let tan = m.tan[m.idx[t * 3] as usize];
    let x = (tan.truncate() - n * n.dot(tan.truncate())).normalize_or(basis(n).0);
    (x, n.cross(x) * tan.w)
}
/// Runs `at(triangle, pixel)` for every covered pixel and packs the answers into textures.
pub(super) fn paint(owner: &[u32], s: usize, at: &(dyn Fn(usize, usize) -> Texel + Sync)) -> (PbrTextures, Heights, Tex) {
    let size = s as u32;
    let out: Vec<Option<Texel>> = owner.par_iter().enumerate().map(|(o, t)| (*t != u32::MAX).then(|| at(*t as usize, o))).collect();
    let (mut al, mut no, mut or, mut ma, mut full) = (vec![0u8; s * s * 4], vec![0u8; s * s * 4], vec![0u8; s * s * 4], vec![0u8; s * s * 4], vec![false; s * s]);
    let mut high = vec![f32::NAN; s * s];
    for (o, t) in out.iter().enumerate() {
        let Some(t) = t else { continue };
        al[o * 4..][..4].copy_from_slice(&[to_srgb8(t.look.color.x), to_srgb8(t.look.color.y), to_srgb8(t.look.color.z), 255]);
        let n = t.normal * 0.5 + 0.5;
        no[o * 4..][..4].copy_from_slice(&[to_u8(n.x), to_u8(n.y), to_u8(n.z), 255]);
        or[o * 4..][..4].copy_from_slice(&[to_u8(t.open), to_u8(t.look.rough), to_u8(t.look.metal), 255]);
        ma[o * 4..][..4].copy_from_slice(&t.mask.map(to_u8));
        high[o] = t.look.height;
        full[o] = true;
    }
    drop(out);
    let height = Heights::new(size, size, &high);
    let mut he: Vec<u8> = height.data.iter().flat_map(|v| [(v >> 8) as u8, *v as u8, 0, 0]).collect();
    bleed(&mut [&mut al, &mut no, &mut or, &mut ma, &mut he], &mut full, s);
    let height = Heights { data: he.chunks_exact(4).map(|c| (c[0] as u16) << 8 | c[1] as u16).collect(), ..height };
    (PbrTextures { albedo: Tex::new(size, size, TexKind::Color, al), normal: Tex::new(size, size, TexKind::Normal, no), orm: Tex::new(size, size, TexKind::Linear, or) }, height, Tex::new(size, size, TexKind::Linear, ma))
}
impl Shape {
    /// The way out over the nearest outer edge.
    fn away(&self, p: Vec3) -> Vec3 {
        let c = (p / CELL).floor();
        let mut best = (0.02f32, Vec3::ZERO);
        for i in self.grid.get(&[c.x as i32, c.y as i32, c.z as i32]).into_iter().flatten() {
            let e = &self.edges[*i as usize];
            let l = e.b - e.a;
            let q = e.a + l * ((p - e.a).dot(l) / l.length_squared().max(1e-12)).clamp(0.0, 1.0);
            if e.outer && q.distance(p) < best.0 {
                best = (q.distance(p), (q - p).normalize_or_zero());
            }
        }
        best.1
    }
}
fn normals(s: &Shape, crease: f32) -> Vec<Vec3> {
    let mut at: Vec<Vec<u32>> = vec![vec![]; s.pos.len()];
    for (t, v) in s.idx.chunks_exact(3).enumerate() {
        v.iter().for_each(|i| at[*i as usize].push(t as u32));
    }
    let sharp = crease.to_radians().cos();
    s.idx.iter().enumerate().map(|(k, i)| { let n = s.flat[k / 3]; at[*i as usize].iter().map(|t| s.flat[*t as usize]).filter(|q| q.dot(n) > sharp).sum::<Vec3>().normalize_or(Vec3::Y) }).collect()
}
/// Shares corners that have the same place and normal.
fn join(m: &mut MeshData) {
    let mut seen = HashMap::new();
    let mut out = MeshData::default();
    let (lo, hi) = m.bounds();
    let q = 1.0 / ((hi - lo).max_element() * 2e-5).max(1e-5);
    m.idx = m.idx.iter().map(|i| {
        let (p, n) = (m.pos[*i as usize], m.nrm[*i as usize]);
        *seen.entry(((p * q).round().to_array().map(|v| v as i64), (n * 200.0).round().to_array().map(|v| v as i32))).or_insert_with(|| { out.pos.push(p); out.nrm.push(n); out.uv.push(Vec2::ZERO); out.pos.len() as u32 - 1 })
    }).collect();
    (m.pos, m.nrm, m.uv) = (out.pos, out.nrm, out.uv);
}
/// Which triangle covers each texel, and how many metres a texel is wide.
pub(super) fn cover(m: &MeshData, s: usize) -> (Vec<u32>, f32) {
    let mut owner = vec![u32::MAX; s * s];
    let (mut a3, mut a2) = (0f64, 0f64);
    for (t, v) in m.idx.chunks_exact(3).enumerate() {
        let q = [0, 1, 2].map(|k| m.uv[v[k] as usize] * s as f32);
        let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
        a2 += area.abs() as f64;
        a3 += (m.pos[v[1] as usize] - m.pos[v[0] as usize]).cross(m.pos[v[2] as usize] - m.pos[v[0] as usize]).length() as f64;
        if area.abs() < 1e-9 { continue }
        let lo = q[0].min(q[1]).min(q[2]).floor().max(Vec2::ZERO);
        let hi = q[0].max(q[1]).max(q[2]).ceil().min(Vec2::splat(s as f32 - 1.0));
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = (q[1] - c).perp_dot(q[2] - c) / area;
                let w1 = (q[2] - c).perp_dot(q[0] - c) / area;
                let inside = w0.min(w1).min(1.0 - w0 - w1);
                if inside >= 0.0 || inside >= -0.02 && owner[y * s + x] == u32::MAX { owner[y * s + x] = t as u32 }
            }
        }
    }
    (owner, (a3 / a2.max(1e-9)).sqrt() as f32)
}
pub(super) fn weights(m: &MeshData, t: usize, o: usize, s: usize) -> [f32; 3] {
    let v = &m.idx[t * 3..][..3];
    let c = Vec2::new((o % s) as f32 + 0.5, (o / s) as f32 + 0.5) / s as f32;
    let q = [0, 1, 2].map(|k| m.uv[v[k] as usize]);
    let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
    let (a, b) = ((q[1] - c).perp_dot(q[2] - c) / area, (q[2] - c).perp_dot(q[0] - c) / area);
    [a, b, 1.0 - a - b]
}
fn place(m: &MeshData, shape: &Shape, t: usize, o: usize, s: usize) -> (Vec3, Vec3, Vec2) {
    let w = weights(m, t, o, s);
    let v = &m.idx[t * 3..][..3];
    let mix = |f: &dyn Fn(usize) -> Vec3| f(0) * w[0] + f(1) * w[1] + f(2) * w[2];
    let uv = shape.uv[t];
    (mix(&|k| m.pos[v[k] as usize]), mix(&|k| m.nrm[v[k] as usize]).normalize_or(shape.flat[t]), uv[0] * w[0] + uv[1] * w[1] + uv[2] * w[2])
}
/// How the rolled-out position changes as we move over triangle `t`.
fn grad(s: &Shape, t: usize) -> (Vec3, Vec3) {
    let v = [0, 1, 2].map(|k| s.pos[s.idx[t * 3 + k] as usize]);
    let (e, f) = (v[1] - v[0], v[2] - v[0]);
    let n = e.cross(f);
    let l = n.length_squared().max(1e-18);
    let (a, b) = (f.cross(n) / l, n.cross(e) / l);
    let d = [s.uv[t][1] - s.uv[t][0], s.uv[t][2] - s.uv[t][0]];
    (a * d[0].x + b * d[1].x, a * d[0].y + b * d[1].y)
}
pub(super) fn open(b: &Bvh, p: Vec3, n: Vec3, reach: f32, seed: u32) -> f32 {
    let (x, y) = basis(n);
    let turn = unit(seed);
    const N: usize = 28;
    let o = p + n * (reach * 0.002);
    let mut lost = 0.0;
    for i in 0..N {
        let r = ((i as f32 + 0.5) / N as f32).sqrt() * 0.985;
        let a = i as f32 * 2.399_963 + turn * std::f32::consts::TAU;
        let d = x * (r * a.cos()) + y * (r * a.sin()) + n * (1.0 - r * r).sqrt();
        if let Some((t, _)) = b.hit(o, d, reach) { lost += 1.0 - t / reach }
    }
    1.0 - lost / N as f32
}
/// Water comes off ledges and over the tops of walls, and fades on its way down.
fn drip(b: &Bvh, s: &Shape, p: Vec3, n: Vec3) -> f32 {
    if n.y > 0.8 || n.y < -0.5 {
        return 0.0;
    }
    let out = Vec3::new(n.x, 0.0, n.z).normalize_or(Vec3::X);
    // A ledge that sticks out above. A deep one keeps the wall dry.
    if let Some((d, t)) = b.hit(p + out * 0.012, Vec3::Y, 5.0) && s.flat[t as usize].y < -0.3 {
        let deep = b.hit(p + out * 0.30, Vec3::Y, 5.0).is_some_and(|h| h.0 < d + 0.1);
        return (-d / 1.4).exp() * if deep { 0.35 } else { 1.0 };
    }
    // The top of this very wall, seen from inside it.
    match b.hit(p - out * 0.012, Vec3::Y, 8.0) {
        Some((d, t)) if s.flat[t as usize].y > 0.3 => 0.85 * (-d / 1.1).exp(),
        _ => 0.0,
    }
}
/// Evens out the noise of few rays, but never across an edge or a texture border.
fn smooth(v: &mut Vec<[f32; 2]>, own: &[u32], shape: &Shape, s: usize) {
    for _ in 0..3 {
        *v = (0..s * s).into_par_iter().map(|o| {
            if own[o] == u32::MAX { return v[o] }
            let (x, y) = ((o % s) as i32, (o / s) as i32);
            let n = shape.flat[own[o] as usize];
            let (mut a, mut w) = ([0f32; 2], 0.0);
            for (i, j, k) in [(0, 0, 2.0), (1, 0, 1.0), (-1, 0, 1.0), (0, 1, 1.0), (0, -1, 1.0), (1, 1, 0.6), (-1, 1, 0.6), (1, -1, 0.6), (-1, -1, 0.6)] {
                let (a2, b2) = (x + i, y + j);
                if a2 < 0 || b2 < 0 || a2 >= s as i32 || b2 >= s as i32 { continue }
                let q = b2 as usize * s + a2 as usize;
                if own[q] != u32::MAX && shape.flat[own[q] as usize].dot(n) > 0.9 {
                    a = [a[0] + v[q][0] * k, a[1] + v[q][1] * k];
                    w += k;
                }
            }
            a.map(|v| v / w)
        }).collect();
    }
    // Fill the borders, so reading between pixels never meets an empty one.
    for _ in 0..3 {
        let old = v.clone();
        v.par_iter_mut().enumerate().filter(|(_, v)| v[0].is_nan()).for_each(|(o, v)| {
            let (x, y) = ((o % s) as i32, (o / s) as i32);
            let (mut a, mut n) = ([0f32; 2], 0.0);
            for (i, j) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, -1), (1, -1), (-1, 1)] {
                let (p, q) = (x + i, y + j);
                if p >= 0 && q >= 0 && p < s as i32 && q < s as i32 && !old[q as usize * s + p as usize][0].is_nan() {
                    let k = old[q as usize * s + p as usize];
                    a = [a[0] + k[0], a[1] + k[1]];
                    n += 1.0;
                }
            }
            if n > 0.0 { *v = a.map(|v| v / n) }
        });
    }
}
fn sample(v: &[[f32; 2]], q: usize, x: f32, y: f32, s: usize) -> [f32; 2] {
    let k = q as f32 / s as f32;
    let (x, y) = ((x * k - 0.5).clamp(0.0, q as f32 - 1.001), (y * k - 0.5).clamp(0.0, q as f32 - 1.001));
    let (i, j) = (x as usize, y as usize);
    let (mut a, mut w) = ([0f32; 2], 0.0);
    for (di, dj, g) in [(0, 0, (1.0 - x.fract()) * (1.0 - y.fract())), (1, 0, x.fract() * (1.0 - y.fract())), (0, 1, (1.0 - x.fract()) * y.fract()), (1, 1, x.fract() * y.fract())] {
        let t = v[(j + dj) * q + i + di];
        if !t[0].is_nan() { a = [a[0] + t[0] * g, a[1] + t[1] * g]; w += g }
    }
    if w > 1e-4 { a.map(|v| v / w) } else { [1.0, 0.0] }
}
