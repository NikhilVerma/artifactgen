//! Ivy that climbs what you give it, and moss that hangs from it.
use super::{foliage::*, *};
use crate::skin::Bvh;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ivy {
    /// Metres of stem in all. This sets the cost: about 90 leaves a metre at `leaves` 1.
    pub metres: f32,
    /// How much it wants to go up rather than sideways.
    pub climb: f32,
    pub leaves: f32,
    /// Triangles it may cost. Fewer leaves then grow larger, up to twice their size.
    pub triangles: u32,
    pub seed: u32,
}
impl Default for Ivy {
    fn default() -> Self {
        Ivy { metres: 40.0, climb: 0.5, leaves: 1.0, triangles: 20_000, seed: 1 }
    }
}
/// What grew: stems with bark, and leaves with cut-out pictures.
pub struct Climber {
    pub stems: MeshData,
    pub leaves: Leaves,
}
impl Ivy {
    /// Grows over `mesh`, starting at the surface nearest to `from`. It follows walls round corners and over ledges.
    /// The mesh is in metres, Y up. Use a bark sheet with green towards smaller V, one tile a metre.
    pub fn climb(&self, mesh: &MeshData, from: Vec3, texture_size: u32) -> Climber {
        let bvh = Bvh::new(&mesh.pos, &mesh.idx);
        let face = |t: u32| { let v = [0, 1, 2].map(|k| mesh.pos[mesh.idx[t as usize * 3 + k] as usize]); (v[1] - v[0]).cross(v[2] - v[0]).normalize_or(Vec3::Y) };
        // Which way a wall faces is the side we look at it from, so meshes with mixed windings work too.
        let look = |o: Vec3, d: Vec3, far: f32| bvh.hit(o, d, far).map(|(t, i)| { let n = face(i); (o + d * t, if n.dot(d) > 0.0 { -n } else { n }) });
        let mut rng = Rng::new(self.seed as u64 ^ 0x1779);
        let root = (0..400).filter_map(|i| { let y = 1.0 - (i as f32 + 0.5) / 200.0; let (a, q) = (i as f32 * 2.399_963, (1.0 - y * y).sqrt()); look(from, Vec3::new(q * a.cos(), y, q * a.sin()), 3.0) }).filter(|h| h.1.y < 0.8).min_by(|a, b| a.0.distance_squared(from).total_cmp(&b.0.distance_squared(from)));
        let mut stems = MeshData::default();
        let mut spots: Vec<(Vec3, Vec3, Vec3, f32)> = vec![];
        const STEP: f32 = 0.03;
        let mut left = self.metres;
        if let Some((p, n)) = root {
            let ground = p.y;
            // Place, wall, heading, and how thick this shoot starts.
            let mut buds = std::collections::VecDeque::new();
            for _ in 0..9 { buds.push_back((p, n, (Vec3::Y + rng.dir() * 0.8).normalize(), 0.011f32)) }
            let mut busy: HashMap<glam::IVec3, u32> = HashMap::new();
            while let Some((mut p, mut n, mut h, r0)) = buds.pop_front() {
                if left <= 0.0 { break }
                let most = lerp(0.5, 4.5, rng.f()) * (r0 / 0.008).clamp(0.4, 1.6);
                let mut path = vec![p];
                let mut far = 0.0;
                while far < most && left > 0.0 {
                    h = h + rng.dir() * 0.20 + Vec3::Y * self.climb * 0.10;
                    h = (h - n * h.dot(n)).normalize_or(n.cross(Vec3::X).normalize_or(Vec3::Y));
                    let next = if let Some(w) = look(p + n * 0.025, h, STEP + 0.02) {
                        // Another wall stands in the way: climb onto it.
                        h = (h - w.1 * h.dot(w.1) + n * 0.8 + Vec3::Y * 0.2).normalize();
                        Some(w)
                    } else if let Some(w) = look(p + h * STEP + n * 0.03, -n, 0.09) {
                        Some(w)
                    } else {
                        // Past an edge. The other side lies back under us.
                        let w = look(p + h * STEP - n * 0.03, -h, STEP * 2.0);
                        if let Some(w) = w { h = (h * 0.1 - n).normalize_or(h); let _ = w; }
                        w
                    };
                    let Some((q, m)) = next else { break };
                    if q.y < ground - 0.05 { break }
                    // Crowded places are left to those who came first.
                    let c = busy.entry((q / 0.07).floor().as_ivec3()).or_default();
                    *c += 1;
                    if *c > 3 { break }
                    (p, n) = (q, m);
                    path.push(p + n * 0.004);
                    let old = 1.0 - far / most;
                    for _ in 0..(STEP * 90.0 * self.leaves).floor() as usize + rng.chance((STEP * 90.0 * self.leaves).fract()) as usize { spots.push((p, n, h, old)) }
                    if rng.chance(0.11) {
                        let side = n.cross(h) * if rng.chance(0.5) { 1.0 } else { -1.0 };
                        buds.push_back((p, n, (h * rng.range(0.2, 1.2) + side).normalize(), (r0 * (0.45 + 0.4 * old)).max(0.0016)));
                    }
                    far += STEP;
                    left -= STEP;
                }
                if path.len() > 2 {
                    let l = path.len() as f32;
                    let pts: Vec<(Vec3, f32)> = path.iter().enumerate().filter(|(i, _)| i % 2 == 0 || *i + 1 == path.len()).map(|(i, p)| (*p, r0 * lerp(1.0, 0.25, i as f32 / l))).collect();
                    let first = stems.tan.len();
                    tube(&mut stems, &Tube { pts: &pts, sides: if r0 > 0.006 { 5 } else { 3 }, tile: Vec2::ONE, round: 1.0, swell: &|_, _| 1.0, give: &|_| 0.0, torn: None });
                    // Sheet bark faces up the stem. Leave the bud centre alone.
                    let end = stems.tan.len() - 1;
                    for t in &mut stems.tan[first..end] { t.w = -t.w }
                }
                if buds.is_empty() && left > 0.0 && !spots.is_empty() {
                    // Start again from somewhere that is already grown over.
                    let s = spots[rng.int(spots.len())];
                    if rng.chance(0.985) { buds.push_back((s.0, s.1, rng.dir(), 0.004)) }
                }
            }
        }
        // Stems take what they need; the leaves share the rest.
        let room = (self.triangles as usize).saturating_sub(stems.tris()) / 4;
        let keep = (room as f32 / spots.len().max(1) as f32).min(1.0);
        let big = keep.max(0.05).powf(-0.45).min(2.0);
        let span = Leafage::Ivy.span();
        let mut mesh = MeshData::default();
        for (p, n, h, old) in spots {
            if rng.f() > keep { continue }
            // A leaf stands off on its stalk, faces the light and lets its tip hang.
            let side = n.cross(h);
            let at = p + side * rng.normal() * 0.05 + n * rng.range(0.008, 0.045) * big.sqrt();
            let down = (Vec3::NEG_Y * 0.9 + rng.dir() * 0.65 + n * 0.25).normalize();
            let front = (n + Vec3::Y * 0.45 + rng.dir() * 0.35).normalize();
            let s = lerp(0.45, 1.15, old.powf(0.6)) * rng.range(0.7, 1.25) * big;
            let sway = 0.006 * s;
            card(&mut mesh, at - down * span.y * s * 0.2, down, front, span * s, rng.int(SLOTS), 0.12, 2, n * 0.5, [sway * 0.4, sway], 0.85);
        }
        Climber { stems, leaves: Leaves { mesh, tex: paint(Leafage::Ivy, self.seed, texture_size, Vec3::ONE) } }
    }
}
/// Beard moss along the underside of limbs or ledges. Give the edge it hangs from, in metres.
pub fn hanging_moss(edge: &[Vec3], longest: f32, amount: f32, seed: u32, texture_size: u32) -> Leaves {
    Leaves { mesh: hanging_threads(edge, longest, amount, seed), tex: paint(Leafage::Beard, seed, texture_size, Vec3::ONE) }
}
/// Its mesh alone, for many that share one picture.
pub(crate) fn hanging_threads(edge: &[Vec3], longest: f32, amount: f32, seed: u32) -> MeshData {
    let mut mesh = MeshData::default();
    let mut rng = Rng::new(seed as u64 ^ 0xbea2);
    let span = Leafage::Beard.span();
    let mut run = 0.0;
    for e in edge.windows(2) {
        let l = e[0].distance(e[1]);
        let mut x = rng.f() * 0.05;
        while x < l {
            let rich = 0.5 + 0.9 * fbm(Vec3::new((run + x) * 1.6, 0.0, 0.0), 3, 0.7, seed);
            if rng.f() < rich {
                let len = longest * (rich * rng.range(0.3, 1.0)).clamp(0.08, 1.0);
                let s = len / span.y;
                let a = rng.f() * std::f32::consts::TAU;
                for t in [0.0, 1.45] {
                    let front = Vec3::new((a + t).cos(), 0.0, (a + t).sin());
                    card(&mut mesh, e[0].lerp(e[1], x / l) + Vec3::Y * 0.01, (Vec3::NEG_Y + rng.dir() * 0.06).normalize(), front, Vec2::new(span.x * s.sqrt().max(0.4), len), rng.int(SLOTS), 0.03, 3, Vec3::ZERO, [0.0, (len * 0.30).min(0.5)], 0.9);
                }
            }
            x += rng.range(0.02, 0.09) / amount.max(0.05);
        }
        run += l;
    }
    mesh
}
