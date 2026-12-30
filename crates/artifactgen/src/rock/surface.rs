//! Turn the field into triangles. Surface nets on sparse blocks, so empty space costs nothing.
use super::field::{EXT, RockField};
use crate::mesh::MeshData;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use std::collections::HashMap;

const S: usize = 8;

/// Which loose part to take: by size, or the one we know from another grid.
#[derive(Clone, Copy)]
pub enum Which<'a> {
    Nth(usize),
    Known(Known<'a>),
}
/// A part as one grid showed it, next to all the other parts there.
#[derive(Clone, Copy)]
pub struct Known<'a> {
    /// The point of its surface nearest to its middle.
    pub mid: Vec3,
    pub ours: &'a [Vec3],
    pub others: &'a [Vec3],
}
/// Points sorted into cells, to find the nearest one within `r`.
struct Cells {
    r: f32,
    at: std::collections::HashMap<glam::IVec3, Vec<Vec3>>,
}
impl Cells {
    fn new(points: impl Iterator<Item = Vec3>, r: f32) -> Cells {
        let mut at: std::collections::HashMap<glam::IVec3, Vec<Vec3>> = Default::default();
        points.for_each(|p| at.entry((p / r).floor().as_ivec3()).or_default().push(p));
        Cells { r, at }
    }
    /// The squared distance to the nearest point, or `f32::MAX` when none lies within `r`.
    fn near(&self, p: Vec3) -> f32 {
        let k = (p / self.r).floor().as_ivec3();
        let d = (0..27).filter_map(|i| self.at.get(&(k + glam::IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1)))).flatten().map(|q| q.distance_squared(p)).fold(f32::MAX, f32::min);
        if d <= self.r * self.r { d } else { f32::MAX }
    }
}
/// Up to 400 of them, spread evenly. More than half must agree.
fn most(n: usize, yes: impl Fn(usize) -> bool) -> bool {
    let asked = n.min(400);
    (0..asked).filter(|k| yes(k * n / asked)).count() * 2 > asked
}
impl Known<'_> {
    /// Finds the part again among the parts of another grid with cells of `h`. None if that grid misses it, or shows only a bit of it.
    fn find(&self, pos: &[Vec3], all: &[Vec<u32>], h: f32) -> Option<usize> {
        let r = h * 3.0;
        let (ours, others) = (Cells::new(self.ours.iter().copied(), r), Cells::new(self.others.iter().copied(), r));
        let is_ours = |i: usize| {
            let part = &all[i];
            // Most of its surface lies on ours, and nearer to ours than to any other. So two parts never claim the same one.
            most(part.len(), |k| { let p = pos[part[k] as usize]; let d = ours.near(p); d < f32::MAX && d < others.near(p) })
                // And it covers most of ours. Else a thick spot would stand for a whole thin slab.
                && { let own = Cells::new(part.iter().map(|v| pos[*v as usize]), r); most(self.ours.len(), |k| own.near(self.ours[k]) < f32::MAX) }
        };
        let far = |i: &Vec<u32>| i.iter().map(|v| pos[*v as usize].distance_squared(self.mid)).fold(f32::MAX, f32::min);
        let d: Vec<f32> = all.iter().map(far).collect();
        let first = (0..all.len()).min_by(|a, b| d[*a].total_cmp(&d[*b]))?;
        if d[first] <= r * r && is_ours(first) {
            return Some(first);
        }
        // The middle may lie deep in a crack that this grid closes. They come largest first.
        (0..all.len()).find(|i| is_ours(*i))
    }
}
pub fn extract(f: &RockField, res: u32) -> (MeshData, f32) {
    extract_part(f, res, Which::Nth(0))
}
/// Every loose part as bare triangles, largest first.
pub fn pieces(f: &RockField, res: u32) -> Vec<MeshData> {
    let (pos, idx, _) = raw(f, res);
    split(&pos, &idx).iter().map(|i| { let (pos, idx) = compact(&pos, i); MeshData { pos, idx, ..Default::default() } }).collect()
}
pub fn extract_part(f: &RockField, res: u32, near: Which) -> (MeshData, f32) {
    let (mut pos, idx, h) = raw(f, res);
    let mut all = split(&pos, &idx);
    let pick = match near {
        // Coarser levels must show the same part as the finest one. Too small for this grid: then all there is belongs to others.
        Which::Known(k) => k.find(&pos, &all, h).unwrap_or(all.len()),
        Which::Nth(i) => i,
    };
    if pick >= all.len() {
        return (MeshData::default(), h);
    }
    let idx = all.swap_remove(pick);
    let (pos2, idx) = compact(&pos, &idx);
    pos = pos2;
    // Pull vertices onto the true surface, then read the smooth normal there.
    let e = h * 0.7;
    let nrm: Vec<Vec3> = pos
        .par_iter_mut()
        .map(|p| {
            for _ in 0..2 {
                let g = f.gradient(*p, e, h * 1.15);
                let l = g.length_squared().max(0.15);
                *p -= (g * (f.eval(*p, h * 1.15) / l)).clamp_length_max(h * 0.45);
            }
            f.gradient(*p, e, h * 1.15).normalize_or(Vec3::Y)
        })
        .collect();
    let n = pos.len();
    (MeshData { pos, nrm, uv: vec![Vec2::ZERO; n], tan: vec![], aux: vec![], below: vec![], flutter: vec![], idx }, h)
}
fn raw(f: &RockField, res: u32) -> (Vec<Vec3>, Vec<u32>, f32) {
    let cells = ((res as f32 * EXT) as usize / S + 1) * S;
    let h = 2.0 * EXT / cells as f32;
    let blocks = cells / S;
    let bw = h * S as f32;
    let active: Vec<[usize; 3]> = (0..blocks * blocks * blocks)
        .into_par_iter()
        .filter_map(|i| {
            let b = [i % blocks, i / blocks % blocks, i / (blocks * blocks)];
            let c = Vec3::new(b[0] as f32 + 0.5, b[1] as f32 + 0.5, b[2] as f32 + 0.5) * bw - EXT;
            (f.coarse(c).abs() < bw * 0.95 + 0.05).then_some(b)
        })
        .collect();
    struct Block {
        b: [usize; 3],
        val: Vec<f32>,
        vert: Vec<u32>,
        pos: Vec<Vec3>,
    }
    const W: usize = S + 1;
    let fill = |b: [usize; 3]| {
            let mut val = vec![0f32; W * W * W];
            for k in 0..W {
                for j in 0..W {
                    for i in 0..W {
                        // Neighbours share these corners, so both must compute the very same point.
                        let p = Vec3::new((b[0] * S + i) as f32, (b[1] * S + j) as f32, (b[2] * S + k) as f32) * h - EXT;
                        // Close the box so the mesh stays sealed.
                        let edge = p.abs().max_element() - (EXT - 0.02);
                        val[(k * W + j) * W + i] = f.eval(p, h * 1.15).max(edge);
                    }
                }
            }
            let mut vert = vec![u32::MAX; S * S * S];
            let mut pos = Vec::new();
            for k in 0..S {
                for j in 0..S {
                    for i in 0..S {
                        let v = |c: usize| val[((k + (c >> 2)) * W + j + (c >> 1 & 1)) * W + i + (c & 1)];
                        let mask = (0..8).fold(0u32, |m, c| m | (((v(c) < 0.0) as u32) << c));
                        if mask == 0 || mask == 255 {
                            continue;
                        }
                        let (mut s, mut n) = (Vec3::ZERO, 0.0);
                        for a in 0..8usize {
                            for bit in [1usize, 2, 4] {
                                let b = a | bit;
                                if a & bit == 0 && (mask >> a & 1) != (mask >> b & 1) {
                                    let (va, vb) = (v(a), v(b));
                                    let t = va / (va - vb);
                                    let c = |q: usize| Vec3::new((q & 1) as f32, (q >> 1 & 1) as f32, (q >> 2) as f32);
                                    s += c(a).lerp(c(b), t);
                                    n += 1.0;
                                }
                            }
                        }
                        vert[(k * S + j) * S + i] = pos.len() as u32;
                        pos.push((Vec3::new((b[0] * S + i) as f32, (b[1] * S + j) as f32, (b[2] * S + k) as f32) + s / n) * h - EXT);
                    }
                }
            }
            Block { b, val, vert, pos }
    };
    let mut seen: std::collections::HashSet<[usize; 3]> = active.iter().copied().collect();
    let mut made: Vec<Block> = active.into_par_iter().map(fill).collect();
    // Deep cracks run on into blocks that looked empty. Follow the surface until it closes.
    let mut from = 0;
    while from < made.len() {
        let mut more = vec![];
        for m in &made[from..] {
            for ax in 0..3 {
                let (u, v) = ([1, 0, 0][ax], [2, 2, 1][ax]);
                for side in [0, S] {
                    let next = m.b[ax] as i64 + if side == 0 { -1 } else { 1 };
                    if next < 0 || next >= blocks as i64 {
                        continue;
                    }
                    let mut n = m.b;
                    n[ax] = next as usize;
                    if seen.contains(&n) {
                        continue;
                    }
                    let at = |i: usize, j: usize| { let mut q = [0; 3]; q[ax] = side; q[u] = i; q[v] = j; m.val[(q[2] * W + q[1]) * W + q[0]] < 0.0 };
                    let first = at(0, 0);
                    if (0..W * W).any(|k| at(k % W, k / W) != first) {
                        seen.insert(n);
                        more.push(n);
                    }
                }
            }
        }
        from = made.len();
        made.extend(more.into_par_iter().map(fill).collect::<Vec<_>>());
    }
    made.retain(|b| !b.pos.is_empty());
    let mut base = Vec::with_capacity(made.len());
    let mut lut = HashMap::new();
    let mut total = 0u32;
    for (i, b) in made.iter().enumerate() {
        base.push(total);
        total += b.pos.len() as u32;
        lut.insert(b.b, i);
    }
    let vid = |c: [i32; 3]| -> Option<u32> {
        if c.iter().any(|v| *v < 0) {
            return None;
        }
        let c = [c[0] as usize, c[1] as usize, c[2] as usize];
        let i = *lut.get(&[c[0] / S, c[1] / S, c[2] / S])?;
        let v = made[i].vert[((c[2] % S) * S + c[1] % S) * S + c[0] % S];
        (v != u32::MAX).then(|| v + base[i])
    };
    let idx: Vec<u32> = made
        .par_iter()
        .flat_map_iter(|b| {
            let mut out = Vec::new();
            for k in 0..S {
                for j in 0..S {
                    for i in 0..S {
                        let a = b.val[(k * W + j) * W + i];
                        let c = [(b.b[0] * S + i) as i32, (b.b[1] * S + j) as i32, (b.b[2] * S + k) as i32];
                        for ax in 0..3 {
                            let e = [(k * W + j) * W + i + 1, (k * W + j + 1) * W + i, ((k + 1) * W + j) * W + i][ax];
                            let d = b.val[e];
                            if (a < 0.0) == (d < 0.0) {
                                continue;
                            }
                            let (u, v) = ((ax + 1) % 3, (ax + 2) % 3);
                            let mut c1 = c;
                            c1[u] -= 1;
                            let mut c2 = c1;
                            c2[v] -= 1;
                            let mut c3 = c;
                            c3[v] -= 1;
                            if let (Some(q0), Some(q1), Some(q2), Some(q3)) = (vid(c), vid(c1), vid(c2), vid(c3)) {
                                if a < 0.0 {
                                    out.extend([q0, q1, q2, q0, q2, q3]);
                                } else {
                                    out.extend([q0, q2, q1, q0, q3, q2]);
                                }
                            }
                        }
                    }
                }
            }
            out
        })
        .collect();
    (made.iter().flat_map(|b| b.pos.iter().copied()).collect(), idx, h)
}

/// The connected pieces, largest first. Sealed pockets inside the stone are turned inside out; nobody can see them, so they go.
fn split(pos: &[Vec3], idx: &[u32]) -> Vec<Vec<u32>> {
    let mut par: Vec<u32> = (0..pos.len() as u32).collect();
    fn root(p: &mut [u32], mut a: u32) -> u32 {
        while p[a as usize] != a {
            p[a as usize] = p[p[a as usize] as usize];
            a = p[a as usize];
        }
        a
    }
    for t in idx.chunks_exact(3) {
        let a = root(&mut par, t[0]);
        for q in &t[1..] {
            let b = root(&mut par, *q);
            par[b as usize] = a;
        }
    }
    let mut slot = HashMap::new();
    let mut out: Vec<(f32, Vec<u32>)> = vec![];
    for t in idx.chunks_exact(3) {
        let i = *slot.entry(root(&mut par, t[0])).or_insert_with(|| { out.push((0.0, vec![])); out.len() - 1 });
        let [a, b, c] = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]];
        out[i].0 += a.dot(b.cross(c)) / 6.0;
        out[i].1.extend_from_slice(t);
    }
    out.retain(|o| o.0 > 0.0);
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out.into_iter().map(|o| o.1).collect()
}
fn compact(pos: &[Vec3], idx: &[u32]) -> (Vec<Vec3>, Vec<u32>) {
    let mut map = vec![u32::MAX; pos.len()];
    let mut out = Vec::new();
    let idx = idx
        .iter()
        .map(|i| {
            let m = &mut map[*i as usize];
            if *m == u32::MAX {
                *m = out.len() as u32;
                out.push(pos[*i as usize]);
            }
            *m
        })
        .collect();
    (out, idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat sheet of points, `wide` across, at this height.
    fn sheet(wide: f32, y: f32, step: f32) -> Vec<Vec3> {
        let n = (wide / step) as i32 / 2;
        (-n..=n).flat_map(|i| (-n..=n).map(move |k| Vec3::new(i as f32 * step, y, k as f32 * step))).collect()
    }
    fn slab(wide: f32, middle: f32, thick: f32, step: f32) -> Vec<Vec3> {
        [sheet(wide, middle - thick * 0.5, step), sheet(wide, middle + thick * 0.5, step)].concat()
    }
    /// Parts of a grid as `find` gets them. Every corner counts once.
    fn grid(parts: &[Vec<Vec3>]) -> (Vec<Vec3>, Vec<Vec<u32>>) {
        let mut n = 0;
        (parts.concat(), parts.iter().map(|p| { n += p.len() as u32; (n - p.len() as u32..n).collect() }).collect())
    }
    const COARSE: f32 = 0.02667;

    /// The coarse grid shows only the thick spot of a thin slab, or misses a wide rim. That is not the block: a finer grid has to show it.
    #[test]
    fn a_thick_spot_does_not_stand_for_the_slab() {
        let ours = [slab(1.0, 0.018, 0.012, 0.018), slab(0.1, 0.018, 0.08, 0.018)].concat();
        for (wide, thick) in [(0.1, 0.08), (0.4, 0.04)] {
            let (pos, all) = grid(&[slab(wide, 0.018, thick, COARSE)]);
            assert_eq!(Known { mid: Vec3::new(0.0, 0.058, 0.0), ours: &ours, others: &[] }.find(&pos, &all, COARSE), None, "{wide} wide");
        }
        // A slab that lost only its edge is still the slab.
        let (pos, all) = grid(&[slab(0.9, 0.018, 0.012, COARSE)]);
        assert_eq!(Known { mid: Vec3::new(0.0, 0.058, 0.0), ours: &ours, others: &[] }.find(&pos, &all, COARSE), Some(0));
    }
    /// The middle lies in a crack that the coarse grid closes.
    #[test]
    fn a_closed_crack_does_not_cost_the_block() {
        let ours = [slab(0.5, 0.0, 0.4, 0.018), vec![Vec3::ZERO]].concat();
        let (pos, all) = grid(&[slab(0.5, 0.0, 0.4, COARSE)]);
        assert_eq!(Known { mid: Vec3::ZERO, ours: &ours, others: &[] }.find(&pos, &all, COARSE), Some(0));
    }
    /// The coarse grid shows only the wider neighbour, less than three cells away. It belongs to the neighbour alone.
    #[test]
    fn two_blocks_never_claim_one_mesh() {
        let (thin, wide) = (slab(1.0, 0.018, 0.012, 0.018), slab(1.2, 0.1, 0.04, 0.018));
        let (pos, all) = grid(&[slab(1.2, 0.1, 0.04, COARSE)]);
        assert_eq!(Known { mid: Vec3::new(0.0, 0.024, 0.0), ours: &thin, others: &wide }.find(&pos, &all, COARSE), None);
        assert_eq!(Known { mid: Vec3::new(0.0, 0.08, 0.0), ours: &wide, others: &thin }.find(&pos, &all, COARSE), Some(0));
    }
}
