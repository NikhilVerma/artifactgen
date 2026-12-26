//! Finds what a ray meets on a mesh.
use glam::Vec3;

struct Node {
    lo: Vec3,
    hi: Vec3,
    /// First triangle and count, or the right child and 0. The left child always comes next.
    at: u32,
    n: u32,
}
pub struct Bvh {
    nodes: Vec<Node>,
    tris: Vec<[Vec3; 3]>,
    pub names: Vec<u32>,
}
impl Bvh {
    pub fn new(pos: &[Vec3], idx: &[u32]) -> Bvh {
        let mut all: Vec<(Vec3, u32, [Vec3; 3])> = idx.chunks_exact(3).enumerate().map(|(i, t)| { let v = [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]]; ((v[0] + v[1] + v[2]) / 3.0, i as u32, v) }).collect();
        let mut nodes = vec![];
        fn build(a: &mut [(Vec3, u32, [Vec3; 3])], from: u32, nodes: &mut Vec<Node>) {
            let (mut lo, mut hi, mut cl, mut ch) = (Vec3::MAX, Vec3::MIN, Vec3::MAX, Vec3::MIN);
            for t in a.iter() {
                for v in t.2 {
                    (lo, hi) = (lo.min(v), hi.max(v));
                }
                (cl, ch) = (cl.min(t.0), ch.max(t.0));
            }
            let me = nodes.len();
            nodes.push(Node { lo, hi, at: from, n: a.len() as u32 });
            if a.len() <= 4 {
                return;
            }
            let e = ch - cl;
            let k = if e.x >= e.y && e.x >= e.z { 0 } else if e.y >= e.z { 1 } else { 2 };
            let m = a.len() / 2;
            a.select_nth_unstable_by(m, |p, q| p.0[k].total_cmp(&q.0[k]));
            let (l, r) = a.split_at_mut(m);
            build(l, from, nodes);
            nodes[me].at = nodes.len() as u32;
            nodes[me].n = 0;
            build(r, from + m as u32, nodes);
        }
        if !all.is_empty() {
            build(&mut all, 0, &mut nodes);
        }
        Bvh { nodes, names: all.iter().map(|t| t.1).collect(), tris: all.into_iter().map(|t| t.2).collect() }
    }
    /// Distance and triangle of the first thing on the way, no further than `far`.
    pub fn hit(&self, o: Vec3, d: Vec3, far: f32) -> Option<(f32, u32)> {
        if self.nodes.is_empty() {
            return None;
        }
        let inv = d.recip();
        let mut best = (far, u32::MAX);
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let i = stack[top] as usize;
            let b = &self.nodes[i];
            let (a, c) = ((b.lo - o) * inv, (b.hi - o) * inv);
            let (near, end) = (a.min(c).max_element(), a.max(c).min_element());
            if near > end || end < 0.0 || near > best.0 {
                continue;
            }
            if b.n == 0 {
                stack[top] = b.at;
                stack[top + 1] = i as u32 + 1;
                top += 2;
                continue;
            }
            for k in b.at..b.at + b.n {
                let [p, q, r] = self.tris[k as usize];
                let (e, f) = (q - p, r - p);
                let h = d.cross(f);
                let det = e.dot(h);
                if det.abs() < 1e-12 {
                    continue;
                }
                let s = (o - p) / det;
                let u = s.dot(h);
                let g = s.cross(e);
                let v = d.dot(g);
                let t = f.dot(g);
                if u >= -1e-5 && v >= -1e-5 && u + v <= 1.00001 && t > 0.0 && t < best.0 {
                    best = (t, self.names[k as usize]);
                }
            }
        }
        (best.1 != u32::MAX).then_some(best)
    }
}
