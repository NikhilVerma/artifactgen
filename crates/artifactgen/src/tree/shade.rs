use super::foliage::{SIDE, SLOTS};
use crate::mesh::*;
use glam::Vec3;
use rayon::prelude::*;

/// Cells along the longest side of the crown, and looks at the sky from each.
const CELLS: f32 = 24.0;
const LOOKS: usize = 32;

/// How much of the sky a place inside a crown sees between the leaves. It comes from the leaves themselves: their area, their cut-outs
/// and where they hang, so it holds for every kind, size and season. No light is in it, only what stands in the way.
pub(super) struct Shade {
    low: Vec3,
    cell: f32,
    size: [usize; 3],
    /// The upper half and the lower one.
    open: Vec<[f32; 2]>,
}
/// The eight corners round a place, with their weights.
fn corners(size: [usize; 3], q: Vec3) -> [(usize, f32); 8] {
    let top = Vec3::new(size[0] as f32 - 1.0, size[1] as f32 - 1.0, size[2] as f32 - 1.0);
    let q = q.clamp(Vec3::ZERO, top);
    let base = q.floor().min(top - 1.0);
    let f = q - base;
    std::array::from_fn(|k| {
        let o = [k & 1, k >> 1 & 1, k >> 2];
        let w: f32 = (0..3).map(|a| if o[a] == 1 { f[a] } else { 1.0 - f[a] }).product();
        let at = [0, 1, 2].map(|a| base[a] as usize + o[a]);
        ((at[2] * size[1] + at[1]) * size[0] + at[0], w)
    })
}
/// How much of the whole sky's light reaches the ground round the tree, where the crown stands in between: 1 far away. In cells of `Shade`.
/// It knows nothing of the sun, so a low sun that shines in under the crown finds this ground too dark.
struct Floor { low: [f32; 2], step: [f32; 2], open: Vec<f32> }
impl Floor {
    const SIDE: usize = 48;
    fn of(end: Vec3, y: f32, light: impl Fn(Vec3) -> f32 + Sync) -> Floor {
        // One more crown to every side.
        let (low, step) = ([-end.x, -end.z], [end.x, end.z].map(|w| w * 3.0 / (Self::SIDE - 1) as f32));
        let open = (0..Self::SIDE * Self::SIDE).into_par_iter().map(|i| light(Vec3::new(low[0] + (i % Self::SIDE) as f32 * step[0], y, low[1] + (i / Self::SIDE) as f32 * step[1]))).collect();
        Floor { low, step, open }
    }
    fn at(&self, p: Vec3) -> f32 {
        let q = [(p.x - self.low[0]) / self.step[0], (p.z - self.low[1]) / self.step[1]];
        let last = (Self::SIDE - 1) as f32;
        if !q.iter().all(|q| (0.0..last).contains(q)) { return 1.0 }
        let (x, z) = (q[0] as usize, q[1] as usize);
        let (fx, fz) = (q[0].fract(), q[1].fract());
        let o = |a: usize, b: usize| self.open[(z + b) * Self::SIDE + x + a];
        (o(0, 0) * (1.0 - fx) + o(1, 0) * fx) * (1.0 - fz) + (o(0, 1) * (1.0 - fx) + o(1, 1) * fx) * fz
    }
}
impl Shade {
    /// `solid`: the share of each leaf picture that is not cut away.
    pub(super) fn of(leaves: &MeshData, solid: [f32; SLOTS]) -> Option<Shade> {
        // Down to the ground, for the trunk.
        let (a, b) = leaves.pos.iter().fold((Vec3::new(f32::INFINITY, 0.0, f32::INFINITY), Vec3::NEG_INFINITY), |(a, b), p| (a.min(*p), b.max(*p)));
        if leaves.idx.is_empty() || !(b - a).is_finite() || (b - a).max_element() <= 0.0 { return None }
        let cell = (b - a).max_element() / CELLS;
        let low = a - cell;
        let size = [0, 1, 2].map(|k| ((b - a)[k] / cell).ceil() as usize + 3);
        // Square metres of leaf in each cubic metre. A leaf that may face anywhere stands in the way with half its area.
        let mut thick = vec![0.0f32; size[0] * size[1] * size[2]];
        for t in leaves.idx.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| leaves.pos[i as usize]);
            // Near and far cards use different pictures.
            let uv = (leaves.uv[t[0] as usize] + leaves.uv[t[1] as usize] + leaves.uv[t[2] as usize]) / 3.0 * SIDE as f32;
            let area = (b - a).cross(c - a).length() * 0.5 * solid[(uv.y as usize).min(SIDE - 1) * SIDE + (uv.x as usize).min(SIDE - 1)];
            for (i, w) in corners(size, ((a + b + c) / 3.0 - low) / cell) { thick[i] += w * area * 0.5 / cell.powi(3) }
        }
        let looks: Vec<Vec3> = (0..LOOKS).map(|i| {
            let y = (i as f32 + 0.5) / LOOKS as f32;
            let (s, c) = (i as f32 * 2.399_963).sin_cos();
            Vec3::new(c * (1.0 - y * y).sqrt(), y, s * (1.0 - y * y).sqrt())
        }).collect();
        let end = Vec3::new(size[0] as f32 - 1.0, size[1] as f32 - 1.0, size[2] as f32 - 1.0);
        // The share of light that comes past the leaves on the way from here, in cells.
        let past = |from: Vec3, d: Vec3| {
            let (mut q, mut met) = (from, 0.0);
            while q.cmpge(Vec3::ZERO).all() && q.cmple(end).all() && met < 6.0 {
                met += corners(size, q).iter().map(|(i, w)| thick[*i] * w).sum::<f32>() * cell;
                q += d;
            }
            (-met).exp()
        };
        let ground = -low.y / cell;
        let floor = Floor::of(end, ground, |at| {
            // Flat ground takes the light from above in full and from the side hardly.
            looks.iter().map(|d| {
                // From outside, first to where the crown's box begins.
                let enter = [0, 1, 2].map(|a| if at[a] < 0.0 { -at[a] / d[a] } else if at[a] > end[a] { (end[a] - at[a]) / d[a] } else { 0.0 });
                let t = enter.iter().fold(0.0f32, |a, b| a.max(*b));
                let hits = enter.iter().all(|t| *t >= 0.0) && t.is_finite();
                d.y * if hits { past(at + *d * (t + 0.5), *d) } else { 1.0 }
            }).sum::<f32>() / looks.iter().map(|d| d.y).sum::<f32>()
        });
        let open = (0..thick.len()).into_par_iter().map(|i| {
            let at = Vec3::new((i % size[0]) as f32, (i / size[0] % size[1]) as f32, (i / size[0] / size[1]) as f32);
            [1.0, -1.0].map(|side| looks.iter().map(|d| {
                let d = Vec3::new(d.x, d.y * side, d.z);
                // A look down sees ground that the crown itself may keep dark.
                let lands = if side > 0.0 { 1.0 } else { floor.at(at + d * ((at.y - ground).max(0.0) / -d.y)) };
                past(at + d * 0.5, d) * lands
            }).sum::<f32>() / LOOKS as f32)
        }).collect();
        Some(Shade { low, cell, size, open })
    }
    /// The share of the upper half that this place sees, and of the lower one.
    pub(super) fn at(&self, p: Vec3) -> [f32; 2] {
        let c = corners(self.size, (p - self.low) / self.cell);
        [0, 1].map(|k| c.iter().map(|(i, w)| self.open[*i][k] * w).sum())
    }
    /// Writes it into leaves or wood, where the light through the canopy belongs.
    pub(super) fn cast(&self, m: &mut MeshData) {
        m.below = m.pos.iter().zip(&mut m.aux).map(|(p, aux)| { let [up, down] = self.at(*p); aux.y = up; down }).collect();
    }
}
/// The share of each leaf picture that is not cut away.
pub(super) fn solid(t: &Tex) -> [f32; SLOTS] {
    let cell = (t.size as usize / SIDE).max(1);
    let mut all = [0.0; SLOTS];
    for (i, c) in t.mips[0].chunks_exact(4).enumerate() {
        if c[3] >= 128 { all[(i / t.size as usize / cell).min(SIDE - 1) * SIDE + (i % t.size as usize / cell).min(SIDE - 1)] += 1.0 / (cell * cell) as f32 }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::*;
    use glam::Vec2;

    /// Small leaves facing every way, evenly in a ball two metres wide: `area` square metres of them.
    fn ball(area: f32) -> MeshData {
        let mut r = Rng::new(3);
        let mut m = MeshData::default();
        let n = 6000;
        let side = (area * 2.0 / n as f32).sqrt();
        for _ in 0..n {
            let at = r.dir() * r.f().cbrt();
            let (s, t) = basis(r.dir());
            for p in [at, at + s * side, at + t * side] { m.idx.push(m.pos.len() as u32); m.push(p, Vec3::Y, Vec2::ZERO, Vec3::X.extend(1.0), Vec2::ONE); }
        }
        m
    }
    #[test]
    fn the_middle_of_a_ball_of_leaves_sees_as_much_sky_as_the_sums_say() {
        // From the middle every look passes one metre of leaves: exp(-half the area in a cubic metre).
        for area in [2.0, 6.0, 12.0] {
            let (seen, sums) = (Shade::of(&ball(area), [1.0; SLOTS]).unwrap().at(Vec3::ZERO)[0], (-0.5 * area / (4.0 / 3.0 * std::f32::consts::PI)).exp());
            assert!((seen - sums).abs() < 0.05, "{area} m2: sees {seen:.2}, should see {sums:.2}");
        }
    }
    #[test]
    fn the_ground_counts_as_bright_as_the_crown_lets_it_be() {
        // Just above the ground, right under a ball of leaves with its middle this high. A dense ball takes 1 / height² of the light there.
        let seen = |area: f32, high: f32| { let mut m = ball(area); m.pos.iter_mut().for_each(|p| p.y += high); Shade::of(&m, [1.0; SLOTS]).unwrap().at(Vec3::Y * 0.02)[1] };
        for high in [1.5, 2.0, 4.0] {
            let (got, sums) = (seen(80.0, high), 1.0 - 1.0 / (high * high));
            assert!((got - sums).abs() < 0.08, "{high} m: {got:.2}, should be {sums:.2}");
        }
        assert!(seen(0.02, 2.0) > 0.98);
    }
    #[test]
    fn a_picture_with_more_holes_lets_more_sky_in() {
        let mut half = [1.0; SLOTS];
        half[0] = 0.5;
        // The ball's leaves all show picture 0.
        let (full, holes) = (Shade::of(&ball(12.0), [1.0; SLOTS]).unwrap().at(Vec3::ZERO)[0], Shade::of(&ball(12.0), half).unwrap().at(Vec3::ZERO)[0]);
        assert!((holes - full.sqrt()).abs() < 0.05, "{holes} {full}");
        let n = 64;
        let t = Tex::new(n, n, TexKind::Color, (0..n * n).flat_map(|i| [0, 0, 0, if i / n < 16 && i % n >= 16 && i % n < 24 { 255 } else { 0 }]).collect());
        let s = solid(&t);
        assert!((s[1] - 0.5).abs() < 1e-4 && s.iter().sum::<f32>() == s[1], "{s:?}");
    }
    #[test]
    fn top_and_foot_see_what_the_sums_say_and_a_lone_leaf_sees_all() {
        let s = Shade::of(&ball(12.0), [1.0; SLOTS]).unwrap();
        let (top, foot) = (s.at(Vec3::Y * 0.95)[0], s.at(Vec3::Y * -0.95)[0]);
        assert!(top > 0.8, "{top}");
        // From the lowest point a look upwards passes two metres of leaves, one to the side none. All looks together:
        let k = 0.5 * 12.0 / (4.0 / 3.0 * std::f32::consts::PI) * 2.0;
        let sums = (1.0 - (-k as f32).exp()) / k as f32;
        assert!((foot - sums).abs() < 0.05, "{foot} {sums}");
        let mut one = MeshData::default();
        for p in [Vec3::ZERO, Vec3::X, Vec3::Z * 1e-4] { one.idx.push(one.pos.len() as u32); one.push(p, Vec3::Y, Vec2::ZERO, Vec3::X.extend(1.0), Vec2::ONE); }
        assert!(Shade::of(&one, [1.0; SLOTS]).unwrap().at(Vec3::ZERO)[0] > 0.98);
        assert!(Shade::of(&MeshData::default(), [1.0; SLOTS]).is_none());
    }
}
