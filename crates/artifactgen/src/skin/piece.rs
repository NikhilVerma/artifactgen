//! Turns a solid that knows its own material into meshes and textures. Walls and loose blocks are made this way.
use super::{Growth, bvh::Bvh, dress::*, space::Space, stuff::*};
use crate::mesh::*;
use crate::rock::{atlas, bake::smooth_shaded, decimate::decimate};
use crate::util::*;
use glam::{Mat3, Vec3};
use rayon::prelude::*;

pub struct PieceLod {
    pub mesh: MeshData,
    pub tex: PbrTextures,
    /// Red: joints, cracks and grain. Green: dirt. Blue: water stains. Alpha: moss.
    pub mask: Tex,
    pub texel_mm: f32,
}
pub struct Piece {
    /// Finest first. Metres, Y up.
    pub lods: Vec<PieceLod>,
    pub ms: f32,
}
/// Says what lies at a place on or near the surface. `n` is the way the finished mesh looks there.
pub(super) type Where<'a> = dyn Fn(Vec3, Vec3) -> Spot + Sync + 'a;
pub(super) type Stuff<'a> = dyn Fn(&Space, &Spot) -> Look + Sync + 'a;

/// Surface nets over a box of cells. `f` is below zero inside.
pub(crate) fn nets(lo: Vec3, hi: Vec3, cell: f32, f: &(dyn Fn(Vec3) -> f32 + Sync)) -> (Vec<Vec3>, Vec<u32>) {
    nets_soft(lo, hi, cell, 0, f)
}
/// The same, after `soft` rounds of smoothing. A field that jumps from stone to stone would fold the surface over itself.
pub(super) fn nets_soft(lo: Vec3, hi: Vec3, cell: f32, soft: u32, f: &(dyn Fn(Vec3) -> f32 + Sync)) -> (Vec<Vec3>, Vec<u32>) {
    let lo = lo - cell * 1.5;
    let n = ((hi - lo) / cell).ceil().as_uvec3() + 2;
    let (w, h, d) = (n.x as usize, n.y as usize, n.z as usize);
    let mut val: Vec<f32> = (0..w * h * d).into_par_iter().map(|i| f(lo + Vec3::new((i % w) as f32, (i / w % h) as f32, (i / (w * h)) as f32) * cell)).collect();
    for _ in 0..soft {
        for (step, n) in [(1, w), (w, h), (w * h, d)] {
            // Jumps count no more than a few cells, or one far value would drown the near ones.
            let c = |v: f32| v.clamp(-3.0 * cell, 3.0 * cell);
            val = (0..val.len()).into_par_iter().map(|i| { let k = i / step % n; if k == 0 || k == n - 1 { val[i] } else { 0.5 * c(val[i]) + 0.25 * (c(val[i - step]) + c(val[i + step])) } }).collect();
        }
    }
    let at = |x: usize, y: usize, z: usize| val[(z * h + y) * w + x];
    let mut id = vec![u32::MAX; w * h * d];
    let mut pos = vec![];
    for z in 0..d - 1 {
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                let v: [f32; 8] = std::array::from_fn(|c| at(x + (c & 1), y + (c >> 1 & 1), z + (c >> 2)));
                let mask = (0..8).filter(|c| v[*c] < 0.0).count();
                if mask == 0 || mask == 8 { continue }
                let corner = |c: usize| Vec3::new((c & 1) as f32, (c >> 1 & 1) as f32, (c >> 2) as f32);
                let (mut s, mut k) = (Vec3::ZERO, 0.0);
                for a in 0..8usize {
                    for bit in [1usize, 2, 4] {
                        let b = a | bit;
                        if a & bit == 0 && (v[a] < 0.0) != (v[b] < 0.0) {
                            s += corner(a).lerp(corner(b), v[a] / (v[a] - v[b]));
                            k += 1.0;
                        }
                    }
                }
                id[(z * h + y) * w + x] = pos.len() as u32;
                pos.push(lo + (Vec3::new(x as f32, y as f32, z as f32) + s / k) * cell);
            }
        }
    }
    let mut idx = vec![];
    for z in 1..d - 1 {
        for y in 1..h - 1 {
            for x in 1..w - 1 {
                let a = at(x, y, z) < 0.0;
                for (ax, b) in [at(x + 1, y, z), at(x, y + 1, z), at(x, y, z + 1)].into_iter().enumerate() {
                    if a == (b < 0.0) { continue }
                    let g = |i: usize, j: usize| { let mut c = [x, y, z]; c[(ax + 1) % 3] -= i; c[(ax + 2) % 3] -= j; id[(c[2] * h + c[1]) * w + c[0]] };
                    let q = [g(0, 0), g(1, 0), g(1, 1), g(0, 1)];
                    if a { idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]]) } else { idx.extend([q[0], q[2], q[1], q[0], q[3], q[2]]) }
                }
            }
        }
    }
    (pos, idx)
}
/// Drops every loose part but the largest, so no crumbs hang in the air.
pub(super) fn largest(pos: Vec<Vec3>, idx: Vec<u32>) -> (Vec<Vec3>, Vec<u32>) {
    parts(pos, idx, None)
}
/// Keeps every part that reaches down to this height, such as both piers of an arch that fell in.
pub(super) fn standing(pos: Vec<Vec3>, idx: Vec<u32>, foot: f32) -> (Vec<Vec3>, Vec<u32>) {
    parts(pos, idx, Some(foot))
}
fn parts(pos: Vec<Vec3>, idx: Vec<u32>, foot: Option<f32>) -> (Vec<Vec3>, Vec<u32>) {
    let mut up: Vec<u32> = (0..pos.len() as u32).collect();
    fn root(up: &mut [u32], mut a: u32) -> u32 {
        while up[a as usize] != a {
            up[a as usize] = up[up[a as usize] as usize];
            a = up[a as usize];
        }
        a
    }
    for t in idx.chunks_exact(3) {
        let a = root(&mut up, t[0]);
        for q in &t[1..] {
            let b = root(&mut up, *q);
            up[b as usize] = a;
        }
    }
    let mut count = std::collections::BTreeMap::new();
    for t in idx.chunks_exact(3) { *count.entry(root(&mut up, t[0])).or_insert(0) += 1 }
    let Some(best) = count.iter().max_by_key(|c| c.1).map(|c| *c.0) else { return (pos, idx) };
    let keep: std::collections::BTreeSet<u32> = match foot {
        None => [best].into(),
        Some(y) => {
            let down: std::collections::BTreeSet<u32> = idx.iter().filter(|i| pos[**i as usize].y < y).map(|i| root(&mut up, *i)).collect();
            // Crumbs of a few triangles are no wall.
            count.iter().filter(|c| *c.1 > 40 && down.contains(c.0)).map(|c| *c.0).collect()
        }
    };
    let mut name = vec![u32::MAX; pos.len()];
    let mut out = vec![];
    let idx = idx.chunks_exact(3).filter(|t| keep.contains(&root(&mut up, t[0]))).flatten().map(|i| { let k = &mut name[*i as usize]; if *k == u32::MAX { *k = out.len() as u32; out.push(pos[*i as usize]) } *k }).collect();
    (out, idx)
}
/// The fine mesh and lighter ones: the first has at most `most` triangles, each next one a quarter.
pub(super) fn levels(pos: Vec<Vec3>, idx: Vec<u32>, most: usize, count: u32) -> Vec<MeshData> {
    let mut out: Vec<MeshData> = vec![];
    let (mut p, mut i) = (pos, idx);
    for l in 0..count.max(1) {
        let goal = (most >> (2 * l)).max(60);
        if i.len() / 3 > goal { (p, i) = decimate(&p, &i, goal) }
        if i.is_empty() || out.last().is_some_and(|m| m.tris() <= i.len() / 3) { break }
        out.push(smooth_shaded(p.clone(), i.clone()));
    }
    out
}
/// Bakes every level. The textures carry the relief that the mesh is too coarse for.
#[allow(clippy::too_many_arguments)]
pub(super) fn finish(meshes: Vec<MeshData>, size: u32, seed: u32, spot: &Where, stuff: &Stuff, growth: &Growth, reach: f32, clock: Clock) -> Piece {
    bake(meshes, false, size, seed, spot, stuff, growth, reach, clock)
}
/// Gives every flat face corners of its own, so its edges stay sharp.
fn sharpen(m: &mut MeshData) {
    let mut out = MeshData::default();
    let mut name = std::collections::HashMap::new();
    for t in m.idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]);
        let n = (b - a).cross(c - a).normalize_or(m.nrm[t[0] as usize]);
        let key = (n * 500.0).round().as_ivec3();
        for &i in t {
            let k = *name.entry((i, key)).or_insert_with(|| {
                let i = i as usize;
                let x = m.tan[i].truncate();
                out.push(m.pos[i], n, m.uv[i], (x - n * n.dot(x)).normalize_or(basis(n).0).extend(m.tan[i].w), m.aux.get(i).copied().unwrap_or_default())
            });
            out.idx.push(k);
        }
    }
    *m = out;
}
/// `sharp` is for many small solids with flat faces in one mesh.
#[allow(clippy::too_many_arguments)]
pub(super) fn bake(meshes: Vec<MeshData>, sharp: bool, size: u32, seed: u32, spot: &Where, stuff: &Stuff, growth: &Growth, reach: f32, clock: Clock) -> Piece {
    let lods = meshes.into_iter().enumerate().map(|(l, mut m)| {
        let size = (size >> l).clamp(64, 8192);
        let s = size as usize;
        atlas::unwrap_folding(&mut m, size, if sharp { 0.1 } else { 1.0 });
        if sharp { sharpen(&mut m) }
        let (owner, texel) = cover(&m, s);
        let bvh = Bvh::new(&m.pos, &m.idx);
        let sky: Vec<f32> = m.pos.par_iter().zip(&m.nrm).enumerate().map(|(i, (p, n))| open(&bvh, *p + *n * 0.003, *n, reach, i as u32)).collect();
        let sp = Space::solid(seed, texel * 1.5);
        let (tex, _, mask) = paint(&owner, s, &|t, o| {
            let w = weights(&m, t, o, s);
            let v = [0, 1, 2].map(|k| m.idx[t * 3 + k] as usize);
            let p = m.pos[v[0]] * w[0] + m.pos[v[1]] * w[1] + m.pos[v[2]] * w[2];
            let n = (m.nrm[v[0]] * w[0] + m.nrm[v[1]] * w[1] + m.nrm[v[2]] * w[2]).normalize_or(Vec3::Y);
            let light = sky[v[0]] * w[0] + sky[v[1]] * w[1] + sky[v[2]] * w[2];
            let look = |p: Vec3| { let q = Spot { open: light, ..spot(p, n) }; let mut l = stuff(&sp, &q); let k = growth.dress(&sp, &q, &mut l); (l, k, q.n) };
            let (l, mask, face) = look(p);
            // The relief stands on the plain shape, so its slope is taken there and then seen from the mesh.
            let (a, b) = basis(face);
            let slope = |d: Vec3| ((look(p + d * texel).0.height - l.height) / texel).clamp(-3.0, 3.0);
            let mut d = (face - a * slope(a) - b * slope(b)).normalize();
            if d.dot(n) < 0.15 { d = (d + n * (0.18 - d.dot(n))).normalize() }
            let (x, y) = across(&m, t, n);
            Texel { look: l, normal: (Mat3::from_cols(x, y, n).inverse() * d).normalize_or(Vec3::Z), open: light * (1.0 - 0.45 * mask[0]), mask }
        });
        PieceLod { mesh: m, tex, mask, texel_mm: texel * 1e3 }
    }).collect();
    Piece { lods, ms: clock.ms() }
}
pub(super) fn boxed(p: Vec3, mid: Vec3, half: Vec3) -> f32 {
    let d = (p - mid).abs() - half;
    d.max(Vec3::ZERO).length() + d.max_element().min(0.0)
}
