//! Snow that lands on what is there, drifts that gather against it, and icicles that hang from it.
use super::{bvh::Bvh, more::{Ice, Powder}, sheet::*, stuff::*};
use crate::mesh::MeshData;
use crate::rock::bake::smooth_shaded;
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{BinaryHeap, HashMap};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Snow {
    /// Metres of snow on open, level ground.
    pub depth: f32,
    /// Where the wind blows to, and how hard: length 0 is still, 1 strips the windward side.
    pub wind: Vec2,
    /// The steepest slope that holds snow, in degrees.
    pub steepest: f32,
    /// Side of the largest triangle, in metres. Smaller is rounder.
    pub cell: f32,
    pub seed: u32,
}
impl Default for Snow {
    fn default() -> Self {
        Snow { depth: 0.12, wind: Vec2::new(0.4, 0.0), steepest: 52.0, cell: 0.05, seed: 1 }
    }
}
/// Gives UVs in metres seen from above, for `snow_sheet`, and smooth normals.
fn cloak(pos: Vec<Vec3>, idx: Vec<u32>) -> MeshData {
    let mut m = smooth_shaded(pos, idx);
    m.uv = m.pos.iter().map(|p| Vec2::new(p.x, p.z) / SNOW_METRES).collect();
    // On an upward face the sheet's green points towards -Z.
    // An overhanging rim reverses the projected UV frame.
    m.tan = m.nrm.iter().map(|n| {
        let t = (Vec3::X - *n * n.x).normalize_or(Vec3::Z);
        t.extend(if n.y < 0.0 { -1.0 } else { 1.0 })
    }).collect();
    m
}
/// One repeat of `snow_sheet` covers this many metres.
pub const SNOW_METRES: f32 = 2.0;
impl Snow {
    /// Caps for everything on `mesh` that looks up and has open sky. The caps are a mesh of their own, with round rims that hang over a little.
    pub fn settle(&self, mesh: &MeshData) -> MeshData {
        let bvh = Bvh::new(&mesh.pos, &mesh.idx);
        let (lo, hi) = if mesh.pos.is_empty() { return MeshData::default() } else { mesh.bounds() };
        let q = 1.0 / ((hi - lo).max_element() * 2e-5).max(1e-5);
        let (mut pos, mut seen): (Vec<Vec3>, HashMap<[i64; 3], u32>) = (vec![], HashMap::new());
        let mut add = |p: Vec3, pos: &mut Vec<Vec3>| *seen.entry((p * q).round().to_array().map(|v| v as i64)).or_insert_with(|| { pos.push(p); pos.len() as u32 - 1 });
        let steep = self.steepest.to_radians().cos();
        // Cut everything that can hold snow into small triangles. Neighbours cut their shared side alike, so no gaps open.
        let mut tris: Vec<[u32; 3]> = vec![];
        for t in mesh.idx.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| mesh.pos[t[k] as usize]);
            let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize_or_zero();
            if n.y < steep { continue }
            let mut work = vec![v.map(|p| add(p, &mut pos))];
            while let Some(t) = work.pop() {
                let l = [0, 1, 2].map(|k| pos[t[k] as usize].distance(pos[t[(k + 1) % 3] as usize]));
                let k = if l[0] >= l[1] && l[0] >= l[2] { 0 } else if l[1] >= l[2] { 1 } else { 2 };
                if l[k] <= self.cell * 1.5 || tris.len() + work.len() > 400_000 { tris.push(t); continue }
                let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
                let m = add((pos[a as usize] + pos[b as usize]) * 0.5, &mut pos);
                work.extend([[a, m, c], [m, b, c]]);
            }
        }
        // Long thin triangles split unevenly along shared sides, so match them up until nothing is left hanging.
        loop {
            let mut more = false;
            let mut out = Vec::with_capacity(tris.len());
            for t in &tris {
                let mid = (0..3).find_map(|k| {
                    let (a, b) = (pos[t[k] as usize], pos[t[(k + 1) % 3] as usize]);
                    seen.get(&((a + b) * 0.5 * q).round().to_array().map(|v| v as i64)).filter(|m| **m != t[0] && **m != t[1] && **m != t[2]).map(|m| (k, *m))
                });
                if let Some((k, m)) = mid { out.extend([[t[k], m, t[(k + 2) % 3]], [m, t[(k + 1) % 3], t[(k + 2) % 3]]]); more = true } else { out.push(*t) }
            }
            tris = out;
            if !more { break }
        }
        // Snow falls where the sky is open. Rays lean with the wind.
        let lean = Vec3::new(-self.wind.x, 1.6, -self.wind.y);
        let sky: Vec<f32> = pos.par_iter().map(|p| {
            let o = *p + Vec3::Y * 0.01;
            let free = [Vec3::Y, lean, lean + Vec3::X * 0.5, lean + Vec3::Z * 0.5, lean - Vec3::X * 0.5, lean - Vec3::Z * 0.5].iter().filter(|d| bvh.hit(o, d.normalize(), 6.0).is_none()).count();
            free as f32 / 6.0
        }).collect();
        tris.retain(|t| t.iter().map(|i| sky[*i as usize]).sum::<f32>() > 0.75);
        // Metres to the rim, walking over the surface.
        let mut sides: HashMap<(u32, u32), (u32, Vec3)> = HashMap::new();
        let mut near: Vec<Vec<u32>> = vec![vec![]; pos.len()];
        for t in &tris {
            let mid = t.iter().map(|i| pos[*i as usize]).sum::<Vec3>() / 3.0;
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let e = sides.entry((a.min(b), a.max(b))).or_insert((0, mid));
                e.0 += 1;
                near[a as usize].push(b);
                near[b as usize].push(a);
            }
        }
        let mut far = vec![f32::MAX; pos.len()];
        let mut away = vec![Vec3::ZERO; pos.len()];
        #[derive(PartialEq)]
        struct Step(f32, u32);
        impl Eq for Step {}
        impl PartialOrd for Step { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } }
        impl Ord for Step { fn cmp(&self, o: &Self) -> std::cmp::Ordering { o.0.total_cmp(&self.0).then(o.1.cmp(&self.1)) } }
        let mut heap = BinaryHeap::new();
        // In a fixed order: where four sides of the rim meet, the last digit of the sum depends on it, and a hash map has another order in every run.
        let mut rim: Vec<_> = sides.iter().filter(|s| s.1.0 == 1).collect();
        rim.sort_unstable_by_key(|s| *s.0);
        for ((a, b), (_, mid)) in rim {
            let (p, r) = (pos[*a as usize], pos[*b as usize]);
            let along = (r - p).normalize_or_zero();
            let out = p - mid;
            let out = (out - along * out.dot(along)).normalize_or_zero();
            for v in [a, b] {
                away[*v as usize] += out;
                if far[*v as usize] > 0.0 { far[*v as usize] = 0.0; heap.push(Step(0.0, *v)) }
            }
        }
        while let Some(Step(d, v)) = heap.pop() {
            if d > far[v as usize] { continue }
            for w in &near[v as usize] {
                let e = d + pos[v as usize].distance(pos[*w as usize]);
                if e < far[*w as usize] { far[*w as usize] = e; heap.push(Step(e, *w)) }
            }
        }
        let blow = Vec3::new(self.wind.x, 0.0, self.wind.y);
        let top: Vec<Vec3> = pos.iter().enumerate().map(|(i, p)| {
            let lump = fbm(*p * 1.7, 3, 0.8, self.seed) * 0.35 + fbm(*p * 7.0, 2, 0.7, self.seed ^ 5) * 0.06;
            let full = self.depth * sky[i] * (1.0 + lump).max(0.2);
            // Small ledges hold less: snow stands no higher than it is wide.
            let round = (full * 0.9).max(self.cell * 0.5);
            let t = (far[i] / round).min(1.0);
            let h = full * (1.0 - (1.0 - t).powi(2)).max(0.0).sqrt();
            let bulge = away[i].normalize_or_zero() * full * 0.12;
            *p + Vec3::Y * (h + 0.002) + bulge - Vec3::Y * if far[i] == 0.0 { 0.008 } else { 0.0 } + blow * h * 0.10
        }).collect();
        // Keep only corners in use.
        let mut name = vec![u32::MAX; pos.len()];
        let mut out = vec![];
        let idx = tris.iter().flatten().map(|i| { let k = &mut name[*i as usize]; if *k == u32::MAX { *k = out.len() as u32; out.push(top[*i as usize]) } *k }).collect();
        cloak(out, idx)
    }
    /// A drift on the ground round the foot of `mesh`. It leans against it, higher in the lee, and runs out to nothing.
    pub fn drift(&self, mesh: &MeshData, ground: f32, reach: f32) -> MeshData {
        if mesh.pos.is_empty() { return MeshData::default() }
        let bvh = Bvh::new(&mesh.pos, &mesh.idx);
        let (lo, hi) = mesh.bounds();
        let cell = self.cell.max(reach / 40.0);
        let (a, b) = (Vec2::new(lo.x, lo.z) - reach * 1.7, Vec2::new(hi.x, hi.z) + reach * 1.7);
        let n = ((b - a) / cell).ceil().as_uvec2() + 1;
        let (w, h) = (n.x as usize, n.y as usize);
        let high: Vec<f32> = (0..w * h).into_par_iter().map(|i| {
            let p = a + Vec2::new((i % w) as f32, (i / w) as f32) * cell;
            let o = Vec3::new(p.x, ground + (self.depth * 0.6).max(0.05), p.y);
            let mut rise = 0f32;
            const N: usize = 96;
            for k in 0..N {
                let d = Vec2::from_angle(k as f32 / N as f32 * std::f32::consts::TAU);
                if let Some((t, _)) = bvh.hit(o, Vec3::new(d.x, 0.0, d.y), reach * 1.6) {
                    // The wall lies this way. If the wind comes from there, we are in its lee.
                    let lee = 1.0 + 1.6 * -d.dot(self.wind);
                    let k = 1.0 - t / (reach * lee.clamp(0.25, 1.6));
                    rise = rise.max(k.max(0.0).powf(1.7) * lee.clamp(0.2, 1.8));
                }
            }
            let q = Vec3::new(p.x, 0.0, p.y);
            // It must die out before its own edge, whatever the lumps do.
            let lump = 1.0 + 0.35 * fbm(q * 1.4, 3, 0.8, self.seed ^ 9);
            self.depth * 2.2 * rise * lump - 0.012
        }).collect();
        // Snow has no ridges: slide it until it lies smooth.
        let mut high = high;
        for _ in 0..4 {
            high = (0..w * h).into_par_iter().map(|i| {
                let (x, y) = (i % w, i / w);
                if x == 0 || y == 0 || x == w - 1 || y == h - 1 { return high[i] }
                (high[i] * 2.0 + high[i - 1] + high[i + 1] + high[i - w] + high[i + w]) / 6.0
            }).collect();
        }
        let at = |x: usize, y: usize| Vec3::new(a.x + x as f32 * cell, ground + high[y * w + x], a.y + y as f32 * cell);
        let (mut pos, mut idx, mut name) = (vec![], vec![], HashMap::new());
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                let c = [(x, y), (x, y + 1), (x + 1, y + 1), (x + 1, y)];
                if c.iter().all(|c| high[c.1 * w + c.0] <= -0.011) { continue }
                let i = c.map(|c| *name.entry(c).or_insert_with(|| { pos.push(at(c.0, c.1)); pos.len() as u32 - 1 }));
                idx.extend([i[0], i[1], i[2], i[0], i[2], i[3]]);
            }
        }
        cloak(pos, idx)
    }
}
/// Icicles along an edge you give, in metres. Longer where more water comes, in groups with gaps.
/// UVs fit an `ice_sheet`.
pub fn icicles(edge: &[Vec3], longest: f32, amount: f32, seed: u32) -> MeshData {
    let mut m = MeshData::default();
    let mut r = Rng::new(seed as u64 ^ 0x1c1c);
    let mut run = 0.0;
    for e in edge.windows(2) {
        let l = e[0].distance(e[1]);
        let mut x = 0.0;
        while x < l {
            let place = run + x;
            let wet = 0.5 + 0.8 * fbm(Vec3::new(place * 0.9, 0.0, 0.0), 3, 0.7, seed);
            let len = longest * (wet * r.range(0.25, 1.0)).clamp(0.05, 1.0).powf(1.6);
            let base = (len * r.range(0.045, 0.075)).max(0.004);
            x += base * r.range(1.0, 3.2) / amount.max(0.05);
            if r.f() > wet + 0.25 { continue }
            let root = e[0].lerp(e[1], (x / l).min(1.0));
            let (sides, rows) = (7u32, 9u32);
            let turn = r.range(0.0, 6.28);
            let sway = Vec3::new(r.normal(), 0.0, r.normal()) * len * 0.02;
            let first = m.pos.len() as u32;
            for i in 0..=rows {
                let v = i as f32 / rows as f32;
                // Ribs form because the film of water freezes unevenly.
                let rib = 1.0 + 0.10 * (v * len / 0.011 + turn).sin() * smoothstep(0.0, 0.2, v);
                let w = base * ((1.0 - v).powf(0.75) * rib + 0.5 * (-v * 14.0).exp()) + 0.0006;
                let c = root - Vec3::Y * (v * len) + Vec3::Y * 0.006 + sway * v * v;
                for k in 0..=sides {
                    let a = turn + k as f32 / sides as f32 * std::f32::consts::TAU;
                    let d = Vec3::new(a.cos(), 0.0, a.sin());
                    m.pos.push(c + d * w);
                    m.nrm.push((d + Vec3::NEG_Y * (base / len)).normalize());
                    // V grows down the icicle. Green points back to the eave.
                    m.tan.push(Vec3::new(-a.sin(), 0.0, a.cos()).extend(-1.0));
                    m.uv.push(Vec2::new(k as f32 / sides as f32 * 0.05 + (place * 0.37).fract(), v * len * 0.25));
                }
            }
            let n = sides + 1;
            for i in 0..rows {
                for k in 0..sides {
                    let (a, b) = (first + i * n + k, first + (i + 1) * n + k);
                    m.idx.extend([a, a + 1, b, a + 1, b + 1, b]);
                }
            }
        }
        run += l;
    }
    m
}
/// Snow crust and grain, 2 m a tile, for the caps and drifts.
pub fn snow_sheet(seed: u32, texture_size: u32) -> Sheet {
    generate_sheet(&SheetParams { material: Material::Powder(Powder::default()), metres: Vec2::splat(SNOW_METRES), seed, texture_size, growth: super::Growth::NONE, ..Default::default() })
}
/// Clear ice, 4 m a tile, for icicles.
pub fn ice_sheet(seed: u32, texture_size: u32) -> Sheet {
    generate_sheet(&SheetParams { material: Material::Ice(Ice { snow: 0.0, clear: 0.8, flutes: 0.2 }), metres: Vec2::splat(4.0), seed, texture_size, growth: super::Growth::NONE, ..Default::default() })
}
