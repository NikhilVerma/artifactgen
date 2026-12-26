//! Simple shapes for physics: one convex hull, or a few that follow the rock more closely.
use glam::{DVec3, Vec3};

/// A closed convex shape in metres, in the same place as the rock's mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Hull {
    pub points: Vec<Vec3>,
    /// Triangles that face outwards.
    pub idx: Vec<u32>,
}
impl Hull {
    pub fn volume(&self) -> f32 {
        self.idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| self.points[i as usize]); a.dot(b.cross(c)) / 6.0 }).sum()
    }
}
/// The hull of the points that stick out furthest in `most` directions.
fn hull(pts: &[Vec3], most: usize) -> Option<Hull> {
    let mut pick: Vec<usize> = (0..most)
        .filter_map(|i| {
            let y = 1.0 - (i as f32 + 0.5) * 2.0 / most as f32;
            let (a, q) = (i as f32 * 2.399_963, (1.0 - y * y).sqrt());
            let d = Vec3::new(q * a.cos(), y, q * a.sin());
            (0..pts.len()).max_by(|a, b| pts[*a].dot(d).total_cmp(&pts[*b].dot(d)))
        })
        .collect();
    pick.sort_unstable();
    pick.dedup();
    let mut p: Vec<DVec3> = pick.iter().map(|i| pts[*i].as_dvec3()).collect();
    if p.len() < 4 {
        return None;
    }
    // Start from the widest tetrahedron.
    let far = |f: &dyn Fn(DVec3) -> f64, p: &[DVec3]| (0..p.len()).max_by(|a, b| f(p[*a]).total_cmp(&f(p[*b]))).unwrap();
    let o = p[0];
    let i = far(&|q| q.distance(o), &p);
    p.swap(1, i);
    let l = p[1];
    let i = far(&|q| (q - o).cross(l - o).length(), &p);
    p.swap(2, i);
    let n = (p[1] - o).cross(p[2] - o).normalize_or_zero();
    let i = far(&|q| (q - o).dot(n).abs(), &p);
    p.swap(3, i);
    let size = l.distance(o);
    if n == DVec3::ZERO || (p[3] - o).dot(n).abs() < size * 1e-4 {
        return None;
    }
    let mut faces: Vec<[usize; 3]> = if (p[3] - o).dot(n) < 0.0 { vec![[0, 1, 2], [0, 3, 1], [1, 3, 2], [2, 3, 0]] } else { vec![[0, 2, 1], [0, 1, 3], [1, 2, 3], [2, 0, 3]] };
    for k in 4..p.len() {
        let sees = |f: &[usize; 3]| (p[f[1]] - p[f[0]]).cross(p[f[2]] - p[f[0]]).normalize_or_zero().dot(p[k] - p[f[0]]) > size * 1e-6;
        let (lit, kept): (Vec<[usize; 3]>, Vec<[usize; 3]>) = faces.iter().partition(|f| sees(f));
        if lit.is_empty() {
            continue;
        }
        let edges: Vec<(usize, usize)> = lit.iter().flat_map(|f: &[usize; 3]| [(f[0], f[1]), (f[1], f[2]), (f[2], f[0])]).collect();
        faces = kept;
        faces.extend(edges.iter().filter(|(a, b)| !edges.contains(&(*b, *a))).map(|(a, b)| [*a, *b, k]));
    }
    let mut map = vec![u32::MAX; p.len()];
    let mut points = vec![];
    let idx = faces.iter().flatten().map(|v| { if map[*v] == u32::MAX { map[*v] = points.len() as u32; points.push(p[*v].as_vec3()); } map[*v] }).collect();
    Some(Hull { points, idx })
}
/// Cuts the surface with a plane and returns the points on each side, with the cut line on both.
fn split(pts: &[Vec3], tris: &[[Vec3; 3]], n: Vec3, o: f32) -> [(Vec<Vec3>, Vec<[Vec3; 3]>); 2] {
    let mut cut = vec![];
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let (da, db) = (a.dot(n) - o, b.dot(n) - o);
            if (da < 0.0) != (db < 0.0) {
                cut.push(a.lerp(b, da / (da - db)));
            }
        }
    }
    [-1.0, 1.0].map(|s| {
        let on = |q: &Vec3| (q.dot(n) - o) * s >= 0.0;
        (pts.iter().filter(|q| on(q)).copied().chain(cut.iter().copied()).collect(), tris.iter().filter(|t| t.iter().any(on)).copied().collect())
    })
}
/// Up to `most` hulls with up to `points` corners each. A cut stays only where it fits the rock clearly better.
pub fn colliders(m: &crate::MeshData, most: usize, points: usize) -> Vec<Hull> {
    let points = points.clamp(8, 255);
    let tris: Vec<[Vec3; 3]> = m.idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]].map(|i| m.pos[i as usize])).collect();
    let Some(h) = hull(&m.pos, points) else { return vec![] };
    let mut done = vec![(h, m.pos.clone(), tris)];
    while done.len() < most {
        let mut best: Option<(f32, usize, Vec<(Hull, Vec<Vec3>, Vec<[Vec3; 3]>)>)> = None;
        for (i, (h, pts, tris)) in done.iter().enumerate() {
            let (lo, hi) = pts.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            for ax in Vec3::AXES {
                for at in [0.35, 0.5, 0.65] {
                    let parts: Vec<_> = split(pts, tris, ax, lo.lerp(hi, at).dot(ax)).into_iter().filter_map(|(p, t)| hull(&p, points).map(|h| (h, p, t))).collect();
                    let saved = h.volume() - parts.iter().map(|p| p.0.volume()).sum::<f32>();
                    if parts.len() == 2 && saved > 0.05 * h.volume() && best.as_ref().is_none_or(|b| saved > b.0) {
                        best = Some((saved, i, parts));
                    }
                }
            }
        }
        let Some((_, i, parts)) = best else { break };
        done.swap_remove(i);
        done.extend(parts);
    }
    done.into_iter().map(|d| d.0).collect()
}
