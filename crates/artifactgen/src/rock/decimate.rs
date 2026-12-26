//! Fewer triangles for far away: joins the two corners whose merging moves the surface least (Garland and Heckbert 1997).
//! A closed mesh stays closed.
use glam::{DVec3, Vec3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Sum of squared distances to planes: a symmetric 3x3, a vector and a constant.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);
impl Quadric {
    fn plane(n: DVec3, d: f64, w: f64) -> Self {
        Quadric([n.x * n.x, n.x * n.y, n.x * n.z, n.y * n.y, n.y * n.z, n.z * n.z, n.x * d, n.y * d, n.z * d, d * d].map(|v| v * w))
    }
    fn plus(mut self, o: &Self) -> Self {
        self.0.iter_mut().zip(o.0).for_each(|(a, b)| *a += b);
        self
    }
    fn cost(&self, p: DVec3) -> f64 {
        let q = &self.0;
        q[0] * p.x * p.x + q[3] * p.y * p.y + q[5] * p.z * p.z + 2.0 * (q[1] * p.x * p.y + q[2] * p.x * p.z + q[4] * p.y * p.z + q[6] * p.x + q[7] * p.y + q[8] * p.z) + q[9]
    }
    fn best(&self) -> Option<DVec3> {
        let q = &self.0;
        let m = glam::DMat3::from_cols(DVec3::new(q[0], q[1], q[2]), DVec3::new(q[1], q[3], q[4]), DVec3::new(q[2], q[4], q[5]));
        let size = q[0] + q[3] + q[5];
        (m.determinant().abs() > 1e-4 * size.powi(3)).then(|| m.inverse() * -DVec3::new(q[6], q[7], q[8]))
    }
}
struct Join {
    cost: f64,
    a: u32,
    b: u32,
    stamp: (u32, u32),
    to: DVec3,
}
impl PartialEq for Join {
    fn eq(&self, o: &Self) -> bool {
        self.cmp(o) == Ordering::Equal
    }
}
impl Eq for Join {}
impl PartialOrd for Join {
    fn partial_cmp(&self, o: &Self) -> Option<Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Join {
    fn cmp(&self, o: &Self) -> Ordering {
        // Cheapest first. Ties break by index, so every machine picks the same.
        o.cost.total_cmp(&self.cost).then((o.a, o.b).cmp(&(self.a, self.b)))
    }
}

pub fn decimate(pos: &[Vec3], idx: &[u32], target: usize) -> (Vec<Vec3>, Vec<u32>) {
    let mut p: Vec<DVec3> = pos.iter().map(|v| v.as_dvec3()).collect();
    let mut tris: Vec<[u32; 3]> = idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    let mut alive = vec![true; tris.len()];
    let mut around: Vec<Vec<u32>> = vec![vec![]; p.len()];
    let mut quad = vec![Quadric::default(); p.len()];
    for (i, t) in tris.iter().enumerate() {
        let [a, b, c] = t.map(|v| p[v as usize]);
        let n = (b - a).cross(c - a);
        let area = n.length();
        for v in t {
            around[*v as usize].push(i as u32);
            if area > 0.0 {
                quad[*v as usize] = quad[*v as usize].plus(&Quadric::plane(n / area, -(n / area).dot(a), area));
            }
        }
    }
    let mut stamp = vec![0u32; p.len()];
    let near = |v: u32, around: &[Vec<u32>], tris: &[[u32; 3]]| -> Vec<u32> {
        let mut o: Vec<u32> = around[v as usize].iter().flat_map(|t| tris[*t as usize]).filter(|q| *q != v).collect();
        o.sort_unstable();
        o.dedup();
        o
    };
    let offer = |a: u32, b: u32, p: &[DVec3], quad: &[Quadric], stamp: &[u32]| -> Join {
        let (a, b) = (a.min(b), a.max(b));
        let (pa, pb) = (p[a as usize], p[b as usize]);
        let q = quad[a as usize].plus(&quad[b as usize]);
        let mid = (pa + pb) * 0.5;
        let len = pa.distance(pb);
        let to = q.best().filter(|v| v.distance(mid) < len).unwrap_or_else(|| [mid, pa, pb].into_iter().min_by(|x, y| q.cost(*x).total_cmp(&q.cost(*y))).unwrap());
        // Short edges go first where the surface is flat.
        Join { cost: q.cost(to).max(0.0) + 1e-6 * len.powi(4), a, b, stamp: (stamp[a as usize], stamp[b as usize]), to }
    };
    let mut heap = BinaryHeap::new();
    for t in &tris {
        for k in 0..3 {
            if t[k] < t[(k + 1) % 3] {
                heap.push(offer(t[k], t[(k + 1) % 3], &p, &quad, &stamp));
            }
        }
    }
    let mut left = tris.len();
    while left > target {
        let Some(j) = heap.pop() else { break };
        let (a, b) = (j.a, j.b);
        if (stamp[a as usize], stamp[b as usize]) != j.stamp {
            continue;
        }
        let (na, nb) = (near(a, &around, &tris), near(b, &around, &tris));
        let shared = na.iter().filter(|v| nb.binary_search(v).is_ok()).count();
        let pair = around[a as usize].iter().filter(|t| tris[**t as usize].contains(&b)).count();
        // Anything else would pinch the surface or open it.
        if shared != 2 || pair != 2 || na.len() + nb.len() < 8 {
            continue;
        }
        let folds = [(a, b), (b, a)].iter().any(|(v, w)| {
            around[*v as usize].iter().any(|t| {
                let t = tris[*t as usize];
                if t.contains(w) {
                    return false;
                }
                let [x, y, z] = t.map(|q| p[q as usize]);
                let old = (y - x).cross(z - x);
                let [x, y, z] = t.map(|q| if q == *v { j.to } else { p[q as usize] });
                let new = (y - x).cross(z - x);
                new.dot(old) <= 0.25 * new.length() * old.length()
            })
        });
        if folds {
            continue;
        }
        p[a as usize] = j.to;
        quad[a as usize] = quad[a as usize].plus(&quad[b as usize]);
        for t in std::mem::take(&mut around[b as usize]) {
            let tri = &mut tris[t as usize];
            if tri.contains(&a) {
                alive[t as usize] = false;
                left -= 1;
                for v in *tri {
                    around[v as usize].retain(|q| *q != t);
                }
            } else {
                tri.iter_mut().filter(|v| **v == b).for_each(|v| *v = a);
                around[a as usize].push(t);
            }
        }
        stamp[a as usize] += 1;
        stamp[b as usize] = u32::MAX;
        for v in near(a, &around, &tris) {
            heap.push(offer(a, v, &p, &quad, &stamp));
        }
    }
    let mut map = vec![u32::MAX; p.len()];
    let mut out = vec![];
    let idx = tris
        .iter()
        .zip(alive)
        .filter(|(_, l)| *l)
        .flat_map(|(t, _)| *t)
        .map(|v| {
            if map[v as usize] == u32::MAX {
                map[v as usize] = out.len() as u32;
                out.push(p[v as usize].as_vec3());
            }
            map[v as usize]
        })
        .collect();
    (out, idx)
}
