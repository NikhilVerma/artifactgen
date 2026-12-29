use super::{far::*, foliage::*, foot::*, *};
use crate::skin::{Bark, Growth, Material, Sheet, SheetParams, TreeKind, generate_sheet};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TreeParams {
    pub kind: TreeKind,
    /// Metres, positive and at most 10,000.
    pub height: f32,
    /// Width of the crown as a share of the height, positive and at most 2.
    pub spread: f32,
    /// Trunk width at chest height as a share of the height, positive and at most 0.25.
    pub girth: f32,
    /// Bare, grey and broken.
    pub dead: bool,
    /// How many leaves: 0 is winter, 1 is a full crown.
    pub leaves: f32,
    /// Crooked limbs.
    pub gnarl: f32,
    /// How far the trunk spreads where it meets the ground.
    pub roots: f32,
    pub moss: f32,
    pub tint: Vec3,
    pub seed: u32,
    pub texture_size: u32,
    /// Living oak and pine round bark width up to a power of two in 256..=4096.
    /// By default these trees use twice the leaf width up to 2048. Others use
    /// the leaf width. Read the effective width from `tree.bark.params.texture_size`.
    pub bark_size: Option<u32>,
}
impl Default for TreeParams {
    fn default() -> Self {
        TreeParams::fit(TreeKind::Oak, 12.0, 1)
    }
}
impl TreeParams {
    pub fn fit(kind: TreeKind, height: f32, seed: u32) -> TreeParams {
        let (spread, girth, gnarl) = match kind {
            TreeKind::Pine => (0.46, 0.030, 0.25),
            TreeKind::Oak => (0.95, 0.055, 0.8),
            TreeKind::Beech => (0.75, 0.040, 0.35),
            TreeKind::Birch => (0.42, 0.022, 0.45),
        };
        TreeParams { kind, height, spread, girth, dead: false, leaves: 1.0, gnarl, roots: 0.6, moss: 0.25, tint: Vec3::ONE, seed, texture_size: 1024, bark_size: None }
    }
    /// Reject invalid world dimensions before allocating mesh or material data.
    pub fn validate(&self) -> Result<(), &'static str> {
        let h = self.height;
        // The weighted crown volume can overflow even when each dimension cubed fits.
        if !(h > 0. && h <= 10_000.) {
            return Err("tree height must be positive and at most 10,000 metres");
        }
        if !(self.spread > 0. && self.spread <= 2.) {
            return Err("tree spread must be positive and at most 2 times the height");
        }
        if !(self.girth > 0. && self.girth <= 0.25) {
            return Err("tree girth must be positive and at most 0.25 times the height");
        }
        let diameter = h * self.girth;
        let width = h * self.spread;
        if [h, diameter, width].iter().any(|&v| !v.is_normal() || v <= 0. || !(v*v*v).is_normal()) || !(h*0.02).is_normal() {
            return Err("tree height, diameter and spread must be positive and representable");
        }
        if self.texture_size == 0 || self.bark_size == Some(0) {
            return Err("tree texture dimensions must be positive");
        }
        if ![self.leaves,self.gnarl,self.moss,self.roots].iter().all(|v|v.is_finite()) || !self.tint.is_finite() {
            return Err("tree growth and tint must be finite");
        }
        Ok(())
    }
    /// The same tree after it died: no leaves, half its limbs gone.
    pub fn dead(self) -> TreeParams {
        TreeParams { dead: true, leaves: 0.0, gnarl: (self.gnarl + 0.3).min(1.0), ..self }
    }
}
pub struct TreeLod {
    pub wood: MeshData,
    /// Empty on a bare tree.
    pub leaves: MeshData,
    /// Draw this level up to this many metres away.
    pub until: f32,
}
pub struct TreeAsset {
    pub params: TreeParams,
    /// Living pines and oaks use a bark atlas matched to their UVs. For loose limbs,
    /// stumps or roots, `generate_sheet(&tree.bark.params)` gives the plain
    /// repeating bark tile without the orange upper stem.
    pub bark: Sheet,
    /// Cut-out pictures: draw them double sided with an alpha cut at one half. Empty on a bare tree.
    pub leaves: Option<PbrTextures>,
    /// Finest first. `aux` holds the wind, as for ground cover: use `SWINGS` with the same shader.
    pub lods: Vec<TreeLod>,
    /// For beyond the last level.
    pub far: FarTree,
    /// The better far shape, for engines that can turn a card in the shader. It looks right from every side, so it can take over sooner.
    pub turning: Turning,
    /// Nominal collider radius. The flared foot and roots can extend well
    /// beyond it, even at chest height on a very tall tree.
    pub trunk: f32,
    /// The main roots, and the surface of the foot they make. Its lengths are in stem radii.
    pub foot: Foot,
    pub ms: f32,
}
impl TreeAsset {
    /// How often a tree swings by itself, per second.
    pub const SWINGS: f32 = 0.35;
}
struct Node {
    p: Vec3,
    up: usize,
    r: f32,
    /// Lost its end in a storm.
    torn: bool,
}
/// The shape of the crown: how wide it is at a height, both as shares.
fn crown(k: TreeKind, t: f32) -> f32 {
    match k {
        TreeKind::Pine => (t.max(0.0).powf(0.45) * (1.0 - t).max(0.0).powf(0.55) * 1.75).min(1.0),
        TreeKind::Oak => (1.0 - (t * 2.0 - 0.85).abs().powf(2.4) * 0.8).max(0.0).sqrt() * smoothstep(1.02, 0.9, t),
        TreeKind::Beech => (1.0 - (t * 2.0 - 0.9).abs().powf(2.2) * 0.85).max(0.0).sqrt() * smoothstep(1.02, 0.85, t),
        TreeKind::Birch => (t.max(0.0).powf(0.5) * (1.0 - t).max(0.0).powf(0.7) * 2.0).min(1.0),
    }
}
/// Eight overlapping limbs and a shorter spread of shoots above the fork.
/// Each limb has a different skirt height and reaches into its neighbours.
fn oak_air(h: f32, wide: f32, rng: &mut Rng) -> Vec<Vec3> {
    let mut air = Vec::new();
    let start = rng.f() * std::f32::consts::TAU;
    for i in 0..9 {
        let angle = start + i as f32 * std::f32::consts::FRAC_PI_4 + rng.range(-0.14, 0.14);
        let out = Vec3::new(angle.cos(), 0.0, angle.sin());
        let side = out.cross(Vec3::Y);
        let (reach, height, radius, depth) = if i == 8 {
            (0.07, 0.79, 0.53, 0.20)
        } else if i % 2 == 0 {
            (rng.range(0.70, 0.80), rng.range(0.38, 0.48), rng.range(0.39, 0.52), 0.21)
        } else {
            (rng.range(0.54, 0.68), rng.range(0.55, 0.69), rng.range(0.46, 0.57), 0.25)
        };
        let centre = out * (reach * wide) + Vec3::Y * (height * h);
        let skirt = rng.range(0.18, 0.25) * h;
        // Some shoots start partway along the limb and rise into the gaps.
        for j in 0..17 {
            let inner = j < 4 && i < 8;
            let d = rng.dir() * rng.range(0.42, 0.86);
            let offset = out * (if inner { -0.38 } else { d.x * radius })
                + side * d.z * radius;
            let cluster = centre + offset * wide + Vec3::Y * (d.y * depth * h);
            for _ in 0..10 {
                let q = cluster + rng.dir() * Vec3::new(wide, 0.48 * h, wide) * rng.range(0.08, 0.24);
                if q.y > skirt && q.y < h && q.x.hypot(q.z) < wide * 1.22 { air.push(q) }
            }
        }
    }
    air
}
/// Buds reach for free air. Each spot of air calls the nearest twig, and falls silent once a twig arrives.
fn broad(p: &TreeParams, rng: &mut Rng) -> Vec<Node> {
    let h = p.height;
    let foot = h * match p.kind { TreeKind::Oak => 0.20, TreeKind::Birch => 0.26, _ => 0.24 };
    let wide = h * p.spread * 0.5;
    let oak = p.kind == TreeKind::Oak && !p.dead;
    let mut air = if oak { oak_air(h, wide, rng) } else { vec![] };
    let lobes = rng.u32();
    while !oak && air.len() < 1700 {
        let t = rng.f();
        let q = rng.disc();
        let w = crown(p.kind, t);
        // A crown is a heap of smaller crowns with sky between them.
        let v = Vec3::new(q.x * w * wide, foot + t * (h - foot), q.y * w * wide);
        if q.length() > 0.25 && noise(v * (4.2 / h), lobes) + 0.4 * noise(v * (9.0 / h), lobes ^ 1) > -0.02 || rng.chance(0.04) { air.push(v) }
    }
    let step = h * 0.021;
    let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false }];
    // The trunk: up to the first fork, and on through the crown for trees that keep a leader.
    let top = h * match p.kind { TreeKind::Oak => 0.34, TreeKind::Beech => 0.62, _ => 0.90 };
    let mut d = (Vec3::Y + Vec3::new(rng.normal(), 0.0, rng.normal()) * 0.06).normalize();
    while nodes.last().unwrap().p.y < top && nodes.len() < 128 {
        d = (d + rng.dir() * 0.10 * p.gnarl + Vec3::Y * 0.10).normalize();
        let l = nodes.last().unwrap().p;
        nodes.push(Node { p: l + d * step, up: nodes.len() - 1, r: 0.0, torn: false });
    }
    let reach = step * 9.0;
    for _ in 0..90 {
        let near: Vec<Option<usize>> = air.par_iter().map(|a| nodes.iter().enumerate().map(|(i, n)| (n.p.distance_squared(*a), i)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 < reach * reach * 4.0).map(|b| b.1)).collect();
        let mut pull = std::collections::BTreeMap::<usize, Vec3>::new();
        for (a, n) in air.iter().zip(&near) {
            if let Some(n) = n { *pull.entry(*n).or_default() += (*a - nodes[*n].p).normalize_or_zero() }
        }
        if pull.is_empty() { break }
        let before = nodes.len();
        for (n, v) in pull {
            let was = if nodes[n].up < nodes.len() { (nodes[n].p - nodes[nodes[n].up].p).normalize_or(Vec3::Y) } else { Vec3::Y };
            // Wood is stiff, light is above, and weight pulls the long limbs down.
            let droop = if p.kind == TreeKind::Birch { -0.25 } else { 0.10 };
            let d = (v.normalize_or(Vec3::Y) + was * 0.75 + Vec3::Y * droop + rng.dir() * (0.15 + 0.40 * p.gnarl)).normalize();
            let q = nodes[n].p + d * step;
            if q.y > foot * 0.7 { nodes.push(Node { p: q, up: n, r: 0.0, torn: false }) }
        }
        let new: Vec<Vec3> = nodes[before..].iter().map(|n| n.p).collect();
        air.retain(|a| new.iter().all(|n| n.distance_squared(*a) > (step * 1.7).powi(2)));
        if nodes.len() > 9000 { break }
    }
    nodes
}
/// One leader with whorls of limbs. The lower ones died in the shade and left stubs.
fn pine(p: &TreeParams, rng: &mut Rng) -> Vec<Node> {
    let h = p.height;
    let step = h * 0.020;
    let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false }];
    let mut trunk = vec![0usize];
    let mut d = Vec3::Y;
    while nodes[*trunk.last().unwrap()].p.y < h * 0.985 && trunk.len() < 128 {
        d = (d + rng.dir() * 0.05 * (0.4 + p.gnarl) + Vec3::Y * 0.12).normalize();
        let l = *trunk.last().unwrap();
        nodes.push(Node { p: nodes[l].p + d * step, up: l, r: 0.0, torn: false });
        trunk.push(nodes.len() - 1);
    }
    let foot = if p.dead { 0.42 } else { 0.34 };
    let mut turn = rng.f() * 6.28;
    let mut i = (trunk.len() as f32 * 0.16) as usize;
    while i < trunk.len() - 1 {
        let y = nodes[trunk[i]].p.y / h;
        let t = (y - foot) / (1.0 - foot);
        let n = if t < 0.0 { 1 + rng.int(2) } else if p.dead { 4 + rng.int(3) } else { 4 + rng.int(2) };
        for _ in 0..n {
            turn += 2.399 + rng.normal() * 0.35;
            let stub = t < 0.0;
            let len = if stub { h * rng.range(0.015, 0.09) } else { (h * p.spread * 0.5 * crown(TreeKind::Pine, t.max(0.03)) * rng.range(0.65, 1.12)).max(h * 0.03) };
            let rise = if stub { rng.range(-0.3, 0.2) } else { lerp(-0.12, 0.95, t.powf(1.4)) };
            let live = !stub && !p.dead;
            let (len, rise) = if live {
                // Old whorls reach wide, sag under their own weight, then lift at the tips.
                let width = (1.0 - t.powf(1.55)).max(0.0).powf(0.7);
                let len = h * p.spread * 0.5 * width * rng.range(0.65, 1.02);
                (len.max(h * 0.03), lerp(-0.30, 0.91, t.powf(1.45)) + rng.range(-0.13, 0.13))
            } else { (len, rise) };
            let mut d = Vec3::new(turn.cos(), rise, turn.sin()).normalize();
            let mut at = trunk[if live { i + rng.int(3) - 1 } else { i }];
            let steps = ((len / step).ceil() as usize).min(64);
            for s in 0..steps.max(1) {
                let lift = if live { 0.012 + 0.11 * (s as f32 / steps as f32).powi(2) } else { 0.035 };
                d = (d + rng.dir() * 0.16 * (0.5 + p.gnarl) + Vec3::Y * lift).normalize();
                nodes.push(Node { p: nodes[at].p + d * step.min(len), up: at, r: 0.0, torn: false });
                at = nodes.len() - 1;
                if stub && !p.dead { nodes[at].torn = true }
                // Side shoots spread on both sides of the whorl.
                if !stub && s >= 1 && s + 1 < steps.max(3) {
                    for sg in [-1.0, 1.0] {
                        if rng.chance(if live { 0.34 } else { 0.25 }) { continue }
                        let left = (steps - s) as f32 / steps as f32;
                        let mut e = (d * 0.8 + d.cross(Vec3::Y).normalize_or(Vec3::X) * sg + Vec3::Y * rng.range(if live { -0.18 } else { 0.0 }, 0.4)).normalize();
                        let mut b = at;
                        for _ in 0..((left * steps as f32 * 0.55) as usize).clamp(1, 6) {
                            e = (e + rng.dir() * 0.2 + Vec3::Y * 0.07).normalize();
                            nodes.push(Node { p: nodes[b].p + e * step * 0.8, up: b, r: 0.0, torn: false });
                            b = nodes.len() - 1;
                        }
                    }
                }
            }
            nodes[at].torn = stub;
        }
        i += if t < 0.0 { 2 + rng.int(3) } else { 1 + rng.int(2) };
    }
    nodes
}
/// Rings under the soil, lowest first.
fn foot_ends((at, radius): (Vec3, f32), foot: &Foot, level: usize) -> Vec<(Vec3, f32)> {
    let deep: &[f32] = [&[1.0, 0.5, 0.15][..], &[1.0, 0.3], &[1.0]][level];
    deep.iter().map(|d| (at - Vec3::Y * d * foot.depth * foot.base, radius)).collect()
}
/// The schedule is measured once on the complete leader. A thinner level
/// can stop inside a band, but it cannot move that band's original end.
struct Leader {
    axis: Vec<f32>,
    bands: Vec<(f32, usize)>,
    chest: f32,
}

#[derive(Clone, Copy)]
struct Join {
    ring: usize,
    band: usize,
    length: f32,
}

impl Leader {
    fn new(stem: &[Vec3], h: f32, whorl: f32, seed: u32, lengths: &[f32; 65]) -> Self {
        let mut axis = vec![0.];
        for ab in stem.windows(2) {
            let (a, b) = (ab[0], ab[1]);
            let ds = if whorl == 0. && a.y > h * 0.23 {
                b.distance(a)
            } else {
                (b.y - a.y).max(0.0001)
            };
            axis.push(axis.last().unwrap() + ds);
        }
        let top = *axis.last().unwrap();
        let mut bands = vec![(2.5, 0)];
        let mut rng = Rng::new(seed as u64 ^ 0x812);
        let span = (h * 0.30).min(4.20);
        let change = (whorl - span * 0.6).max(2.5);
        let before = if whorl > 0. { change.min(top) } else { top };
        // At most 32 pairs per region, even for kilometre-scale input.
        for (start, finish, band) in [(2.5, before, 1), (change + span, top, 4)] {
            if band == 4 {
                if whorl == 0. || change >= top {
                    break;
                }
                // A colour transition on a short tree ends at its tip.
                let end = (change + span).min(top);
                if end > change {
                    bands.push((end, 3))
                }
            }
            if finish <= start {
                continue;
            }
            let count = (((finish - start) / 2.35).round() as usize).clamp(1, 32);
            let mut a = start;
            for i in 1..=count {
                let b = if i == count {
                    finish
                } else {
                    lerp(
                        start,
                        finish,
                        (i as f32 + rng.range(-0.13, 0.13)) / count as f32,
                    )
                };
                let mid = lerp(a, b, rng.range(0.38, 0.62));
                if mid > a && b > mid && (b - a) > 1e-5 {
                    bands.extend([(mid, band), (b, band + 1)]);
                    a = b;
                }
            }
        }
        // Invert the oak's measured arc length at the atlas density break.
        let chest = if lengths[64] > 0. {
            let target = lengths[64] * bark::CHEST / 2.5;
            let i = lengths
                .partition_point(|&length| length < target)
                .clamp(1, 64);
            (i as f32 - 1. + (target - lengths[i - 1]) / (lengths[i] - lengths[i - 1])) * 2.5 / 64.
        } else {
            bark::CHEST
        };
        Self { axis, bands, chest }
    }

    fn rings(
        &self,
        stem: &[(Vec3, f32)],
        h: f32,
        foot: &Foot,
        level: usize,
    ) -> (Vec<(Vec3, f32)>, Vec<Join>, Vec<f32>) {
        let top = self.axis[stem.len() - 1];
        let mut pts = foot_ends(stem[0], foot, level);
        let mut joins = vec![
            Join {
                ring: 0,
                band: 0,
                length: 0.,
            },
            Join {
                ring: pts.len(),
                band: 0,
                length: -pts[0].0.y,
            },
        ];
        pts.push(stem[0]);
        let mut distances: Vec<f32> = pts.iter().map(|q| q.0.y).collect();
        let mut at = 1;
        let mut y = 0.;
        for &(end, band) in &self.bands {
            let next = end.min(top);
            if next <= y {
                continue;
            }
            let n = if band == 0 {
                [15, 8, 4][level]
            } else {
                (((next - y) / (h * [0.021, 0.044, 0.083][level])).round() as usize).clamp(1, 64)
            };
            let pin = if band == 0 && next > self.chest {
                // Replace the nearest interior ring. Keep both endpoints.
                ((self.chest / next).powf(1. / 1.6) * n as f32)
                    .round()
                    .clamp(1., (n - 1) as f32) as usize
            } else {
                0
            };
            for j in 1..=n {
                let f = j as f32 / n as f32;
                let height = if j == n {
                    next
                } else if j == pin {
                    self.chest
                } else {
                    lerp(y, next, if band == 0 { f.powf(1.6) } else { f })
                };
                if height <= *distances.last().unwrap() {
                    continue;
                }
                while at + 1 < stem.len() && self.axis[at] < height {
                    at += 1
                }
                let ((a, r), (b, s)) = (stem[at - 1], stem[at]);
                let t = ((height - self.axis[at - 1])
                    / (self.axis[at] - self.axis[at - 1]).max(f32::MIN_POSITIVE))
                .clamp(0., 1.);
                distances.push(height);
                pts.push((a.lerp(b, t), lerp(r, s, t)));
            }
            joins.push(Join {
                ring: pts.len() - 1,
                band,
                length: end - y,
            });
            y = next;
            if next == top {
                break;
            }
        }
        (pts, joins, distances)
    }
}
fn leader_uv(m: &mut MeshData, ys: &[f32], sides: usize, joins: &[Join], oak: bool, lengths: &[f32;65]) {
    let row = sides + 1;
    let cap = m.pos.len() - 1;
    for (i, pair) in joins.windows(2).enumerate() {
        let (a, Join {ring:b, band, length}) = (pair[0].ring, pair[1]);
        for ring in a..=b {
            let t = (ys[ring] - ys[a]) / length;
            let t = if i == 0 {
                -ys[ring] / length.max(0.625) * 0.25
            } else if band == 0 && oak {
                let k = t * 64.;
                let i = (k as usize).min(63);
                lerp(lengths[i], lengths[i+1], k-i as f32) / lengths[64]
            } else {
                t
            };
            let split = ring == b && b + 1 < ys.len();
            let copy = m.pos.len();
            for j in 0..row {
                let k = ring * row + j;
                // Vary the grain without sliding the seam outside its column.
                let u = j as f32 / sides as f32;
                let wave = (ys[ring] - 2.5).max(0.);
                let u = u + 0.042 * wave.sin() * (std::f32::consts::TAU * u).sin();
                let uv = bark::uv(oak, band, u, t);
                if split {
                    let mut tangent = m.tan[k];
                    if i == 0 { tangent.w = -tangent.w; }
                    m.push(m.pos[k], m.nrm[k], uv, tangent, m.aux[k]);
                } else {
                    if i == 0 { m.tan[k].w = -m.tan[k].w; }
                    m.uv[k] = uv
                }
            }
            if split {
                for index in &mut m.idx[(b - 1) * sides * 6..b * sides * 6] {
                    if *index as usize >= b * row {
                        *index += (copy - b * row) as u32
                    }
                }
            }
        }
    }
    m.uv[cap] = m.uv[cap - row + sides / 2];
}

/// Panics on invalid dimensions. For external input call [TreeParams::validate] first.
pub fn generate_tree(p: &TreeParams) -> TreeAsset {
    generate_tree_inner(p, true)
}

fn generate_tree_inner(p: &TreeParams, carve_detail: bool) -> TreeAsset {
    p.validate().expect("invalid tree parameters");
    let clock = Clock::start();
    let mut rng = Rng::new(p.seed as u64 ^ 0x7ee5);
    let mut nodes = if p.kind == TreeKind::Pine { pine(p, &mut rng) } else { broad(p, &mut rng) };
    let mut kids: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    (1..nodes.len()).for_each(|i| kids[nodes[i].up].push(i));
    // Each limb carries its twigs. Parents always come before their children.
    let mut load = vec![0f32; nodes.len()];
    let weigh = |kids: &Vec<Vec<usize>>, load: &mut Vec<f32>, gone: &[bool]| for i in (0..kids.len()).rev() {
        load[i] = if gone[i] { 0.0 } else { kids[i].iter().map(|k| load[*k]).sum::<f32>().max(1.0) };
    };
    let mut gone = vec![false; nodes.len()];
    weigh(&kids, &mut load, &gone);
    let base = p.height * p.girth * 0.5;
    // Keep taper positive on saplings thinner than the nominal twig.
    let tip = (p.height * 0.00055).max(0.0035).min(base * 0.9);
    let power = load[0].max(2.0).ln() / (base / tip).ln();
    for i in 0..nodes.len() { nodes[i].r = tip * load[i].powf(1.0 / power) }
    if p.kind == TreeKind::Pine && !p.dead {
        for node in &mut nodes {
            if node.torn { node.r = tip * 1.85 }
        }
    }
    if p.dead {
        // Storms take the thin wood first, and now and then a limb.
        for i in 1..nodes.len() {
            let r = nodes[i].r / base;
            let chance = if r > 0.55 { 0.0 } else { lerp(0.075, 0.007, smoothstep(0.03, 0.25, r)) };
            if gone[nodes[i].up] || rng.chance(chance) {
                if !gone[nodes[i].up] { let u = nodes[i].up; nodes[u].torn = true }
                gone[i] = true;
            }
        }
        kids.iter_mut().for_each(|k| k.retain(|i| !gone[*i]));
    }
    // Steps make corners; growing wood does not.
    for _ in 0..2 {
        let old: Vec<Vec3> = nodes.iter().map(|n| n.p).collect();
        for i in 1..nodes.len() {
            if let Some(k) = kids[i].iter().max_by(|a, b| load[**a].total_cmp(&load[**b])) {
                nodes[i].p = old[i] * 0.5 + (old[nodes[i].up] + old[*k]) * 0.25;
            }
        }
    }
    if p.kind == TreeKind::Oak && !p.dead {
        // Flatten the tallest tips into a low dome while retaining local bumps.
        for node in &mut nodes {
            let radius = node.p.x.hypot(node.p.z) / (p.height * p.spread).max(0.01);
            let shoulder = p.height * (0.89 - 0.58 * radius * radius);
            node.p.y -= (node.p.y - shoulder).max(0.0) * 0.56;
        }
    }
    // Follow the thickest child for as long as there is one; every other child starts a limb.
    let mut limbs: Vec<Vec<usize>> = vec![];
    let mut start: Vec<(usize, Option<usize>)> = vec![(0, None)];
    while let Some((i, from)) = start.pop() {
        let mut l: Vec<usize> = from.into_iter().collect();
        let mut at = i;
        loop {
            l.push(at);
            let Some(best) = kids[at].iter().copied().max_by(|a, b| load[*a].total_cmp(&load[*b])) else { break };
            start.extend(kids[at].iter().filter(|k| **k != best).map(|k| (*k, Some(at))));
            at = best;
        }
        if l.len() > 1 { limbs.push(l) }
    }
    let h = p.height;
    let sway = (h * 0.030).min(0.75);
    // Everything at one place moves alike, so limbs never leave the trunk.
    let give = |q: Vec3| (sway * (q.y / h).max(0.0).powf(1.6) + 0.10 * (q.x.hypot(q.z) / h).powi(2) * sway).min(0.95);
    let live_pine = p.kind == TreeKind::Pine && !p.dead;
    let oak=p.kind==TreeKind::Oak;
    let grown=live_pine || (oak && !p.dead);
    let bark_width = p.bark_size.unwrap_or(if grown { p.texture_size.saturating_mul(2).min(2048) } else { p.texture_size });
    let bark_width = if grown { bark_width.clamp(256,4096).next_power_of_two() } else { bark_width };
    let bark_params = SheetParams { relief: if p.kind == TreeKind::Pine && !p.dead { 0.62 } else { 1.0 }, material: Material::Bark(Bark { tree: p.kind, age: smoothstep(0.08, 0.9, base * 2.0).max(0.25), dead: p.dead as u32 as f32, tint: p.tint }), metres: Vec2::new(1.0, 1.0), seed: p.seed, texture_size: bark_width, growth: Growth { moss: p.moss, soil: 0.0, drips: 0.0, ..Default::default() }, ..Default::default() };
    let tile = bark_params.metres;
    // The stem's own frame: every level starts its bark at the same side.
    let side = basis(Vec3::Y).0;
    let foot = {
        // A limb pulls with its thickness and its reach. The lean of the stem pulls too.
        let turn = |v: Vec3| v.dot(Vec3::Y.cross(side)).atan2(v.dot(side));
        let mut pulls: Vec<(f32, f32)> = limbs[1..].iter().filter(|l| limbs[0].contains(&l[0])).map(|l| {
            let away = l.iter().map(|i| nodes[*i].p - nodes[l[0]].p).max_by(|a, b| a.x.hypot(a.z).total_cmp(&b.x.hypot(b.z))).unwrap();
            (turn(away), away.x.hypot(away.z) * nodes[l[1]].r.powi(2))
        }).collect();
        let lean = nodes[limbs[0][limbs[0].len() / 2]].p;
        pulls.push((turn(lean), lean.x.hypot(lean.z) * base * base));
        Foot::grow(p.kind, p.roots, base, &pulls, p.seed)
    };
    let whorl = if live_pine {
        limbs[0].iter().filter(|&&i| kids[i].len() > 1).map(|&i| nodes[i].p.y)
            .filter(|&y| y >= 0.5 * h)
            .min_by(|a, b| (a - h * 0.55).abs().total_cmp(&(b - h * 0.55).abs())).unwrap_or(h * 0.55)
    } else { 0. };
    let anchor = {
        let stem = &limbs[0];
        let y = (base * foot.top).min(nodes[*stem.last().unwrap()].p.y * 0.9);
        let j = stem.iter().position(|&i| nodes[i].p.y > y).unwrap_or(stem.len() - 1).max(1);
        let (a, b) = (&nodes[stem[j - 1]], &nodes[stem[j]]);
        let t = ((y - a.p.y) / (b.p.y - a.p.y).max(1e-6)).clamp(0.0, 1.0);
        (a.p.lerp(b.p, t), lerp(a.r, b.r, t))
    };
    let lengths = if grown && oak { foot.bark_lengths() } else { [0.;65] };
    let leader = grown.then(|| {
        let stem: Vec<_> = limbs[0].iter().map(|&i| nodes[i].p).collect();
        Leader::new(&stem,h,whorl,p.seed,&lengths)
    });
    let wood = |level: usize, bark: &Sheet| {
        let face = Surface::new(&foot);
        let mut m = MeshData::default();
        let thin = [0.0, tip * 1.9, tip * 5.0][level];
        for (k, l) in limbs.iter().enumerate() {
            let r0 = nodes[l[if k == 0 { 0 } else { 1 }]].r;
            // A very small tree is thinner than the limit for twigs, but its leader always stays.
            let thin = if k == 0 { thin.min(r0 * 0.5) } else { thin };
            let stub = live_pine && k != 0 && nodes[l[1]].torn;
            // The shaped stub starts at 3.2 tips or thicker, not the
            // provisional 1.85 tips assigned during growth.
            let radius = if stub { 3.2 * tip } else { r0 };
            if radius < thin && !(grown && k == 0) { continue }
            let mut pts: Vec<(Vec3, f32)> = l.iter().enumerate().map(|(j, i)| (nodes[*i].p, if j == 0 && k > 0 { (r0 * 1.25).min(nodes[*i].r * 0.9) } else { nodes[*i].r })).collect();
            if stub {
                // Reshape only the dead wood, after growth. Keep the random
                // sequence and the attachments of all live shoots unchanged.
                let mut r = Rng::new((p.seed as u64) << 32 | k as u64);
                let (start, radius) = (pts[0].0, nodes[l[0]].r);
                let axis = (pts.last().unwrap().0 - start).normalize_or(Vec3::X);
                let broken = r.chance(0.42);
                let length = h * if broken { r.range(0.004, 0.013) } else { r.range(0.018, 0.043) };
                let bend = if r.chance(0.55) { -1.0 } else { 1.0 };
                let curve = axis.cross(Vec3::Y) * r.range(-0.23, 0.23) + Vec3::Y * bend * r.range(0.18, 0.36);
                let thick = tip * r.range(3.2, 4.3);
                let end = thick * if broken { 0.72 } else { 0.48 };
                let foot = start + axis * (radius * 0.96);
                pts = vec![(start, thick), (foot, thick * 1.55)];
                for j in 1..=4 {
                    let t = j as f32 * 0.25;
                    let swell = 1.0 + 0.55 * (1.0 - t).powi(5);
                    pts.push((foot + (axis + curve * t) * (length * t), lerp(thick, end, t) * swell));
                }
            }
            if level > 0 && !(grown && k == 0) {
                // Fewer rings where a limb runs straight.
                let every = [1, 2, 4][level];
                let n = pts.len();
                pts = pts.into_iter().enumerate().filter(|(i, _)| i % every == 0 || i + 1 == n).map(|p| p.1).collect();
            }
            if radius >= thin && pts.last().unwrap().1 < thin { let keep = pts.iter().position(|p| p.1 < thin).unwrap().max(1) + 1; pts.truncate(keep) }
            let mut distances=vec![];
            let mut joins = Vec::new();
            if grown && k == 0 {
                (pts, joins,distances) = leader.as_ref().unwrap().rings(&pts, h, &foot, level);
            } else if k == 0 {
                // The foot needs rings of its own, and it goes on under the ground.
                // The plain stem begins at one height on every level, so the bark stays in place when the level changes.
                let up = pts.iter().position(|q| q.0.y > base * foot.top + 0.001).unwrap_or(pts.len() - 1).max(1);
                let (a, b) = (pts[0], anchor);
                // Beech and birch have a smaller foot, so it takes fewer rings.
                let n = if matches!(p.kind, TreeKind::Beech | TreeKind::Birch) { [8, 4, 2] } else { [11, 5, 2] }[level];
                let mut v = foot_ends(a, &foot, level);
                v.extend((0..n).map(|i| { let t = (i as f32 / n as f32).powf(1.8); (a.0.lerp(b.0, t), lerp(a.1, b.1, t)) }));
                v.push(b);
                // Level 2 has no triangles to spare for one more ring.
                v.extend_from_slice(&pts[if level == 2 && up + 2 < pts.len() { up + 1 } else { up }..]);
                pts = v;
            }
            let ys: Vec<f32> = pts.iter().map(|q| q.0.y).collect();
            let sides = [(4.0 + 11.0 * (r0 / base).sqrt() + if k == 0 { 13.0 } else { 0.0 }) as u32, (3.0 + 7.0 * (r0 / base).sqrt() + if k == 0 { 4.0 } else { 0.0 }) as u32, if k == 0 { 6 } else { 3 }][level].min(32);
            // Trade facets for the vertical wraps on long distant trunks.
            let sides = if stub && level == 1 { 3 }
                else if level == 2 && joins.len() > 16 { 4 }
                else { sides };
            let end = !stub && nodes[*l.last().unwrap()].torn && pts.last().unwrap().1 > tip * 1.5;
            let start = m.pos.len();
            let round = (std::f32::consts::TAU * r0 / tile.x).round().max(1.0);
            tube(&mut m, &Tube { pts: &pts, sides, tile, round, swell: &|_, _| 1.0, give: &give, torn: end.then_some(p.seed ^ k as u32 * 31) });
            if stub {
                // Flatten the bud cap to leave a blunt break.
                let tip = m.pos.last_mut().unwrap();
                *tip = tip.lerp(pts.last().unwrap().0, 0.94);
            }
            let low = if k == 0 { shape(&mut m, &face, &pts, sides as usize, side, &give) } else { 0 };
            if k == 0 && !grown {
                // V is the real length of the bark, counted from the plain stem down. So all levels agree.
                let row = sides as usize + 1;
                let from = m.uv[low * row].y;
                let scale = round * tile.x / (std::f32::consts::TAU * r0) / tile.y;
                for (i, uv) in m.uv.iter_mut().enumerate() {
                    uv.y -= from;
                    if i < low * row { uv.y = (face.along((i % row) as f32 / sides as f32, ys[i / row] / base) - (foot.top * base - ys[low]).min(0.0)) * scale }
                }
            }
            if grown {
                if k == 0 {
                    leader_uv(&mut m, &distances, sides as usize, &joins, oak, &lengths);
                } else {
                    // One complete periodic turn, even for a limb whose tube
                    // originally wrapped several times. Include torn tips.
                    let last = m.uv[start..].iter().map(|uv| uv.y).fold(-1., f32::min);
                    for uv in &mut m.uv[start..] {
                        *uv = bark::uv(oak, 1, uv.x / round, uv.y / last);
                    }
                }
            }
            if k == 0 && low > 0 && level < 2 {
                // The first two strips of level 1 lie under the soil, so it takes two more. A birch has no triangles to spare.
                // On a stout leader the next ring can still cut across the
                // spreading toes. Carry the extra columns up to the knee.
                let far = if p.kind == TreeKind::Birch { 0 } else {
                    low.min(4.max(ys.iter().take_while(|&&y| y < 0.4 * base).count()))
                };
                let more: Vec<usize> = (0..=if level == 0 { low } else { far }).map(|i| {
                    let y = ys[i] / base;
                    // Four times where the roots lie down, twice up to the plain stem.
                    if level == 0 { if y < (if p.kind == TreeKind::Beech { 0.4 } else { 0.7 }) && p.kind != TreeKind::Birch && i + 1 < low { 4 } else if i < low { 2 } else { 1 } }
                    else if i < far { 2 } else { 1 }
                }).collect();
                let new = refine(&mut m, &face, &pts, sides as usize, &more, side, &give);
                if !grown {
                    let scale = round * tile.x / (std::f32::consts::TAU * r0) / tile.y;
                    for (i, u, ring) in new { m.uv[i as usize].y = (face.along(u, ys[ring] / base) - (foot.top * base - ys[low]).min(0.0)) * scale }
                }
            }
            if k == 0 && grown {
                bark::carve(&mut m, bark, oak, base, &pts, &distances, carve_detail && level == 0);
            }
        }
        m
    };
    let leafage = match p.kind { TreeKind::Pine => Leafage::Pine, TreeKind::Oak => Leafage::Oak, TreeKind::Beech => Leafage::Beech, TreeKind::Birch => Leafage::Birch };
    let full = !p.dead && p.leaves > 0.0;
    // Sprigs sit on wood that is thin enough to be young.
    let young: Vec<usize> = (1..nodes.len()).filter(|&i| {
        !gone[i] && !nodes[i].torn && if p.kind == TreeKind::Pine {
            load[i] <= 2.5
        } else {
            load[i] <= 5.0 && nodes[i].p.y > h * 0.12
        }
    }).collect();
    let mid = young.iter().map(|i| nodes[*i].p).sum::<Vec3>() / young.len().max(1) as f32;
    let rim = young.iter().map(|i| nodes[*i].p.distance(mid)).fold(0.1, f32::max);
    let leaves = |level: usize| {
        let mut m = MeshData::default();
        if !full || young.is_empty() { return m }
        let mut span = leafage.span();
        if p.kind == TreeKind::Pine && level == 1 { span.x *= 1.13 }
        // Enough sprigs for the space the crown fills, whatever the tree's size.
        let want = (h * h * h * p.spread * p.spread * if p.kind == TreeKind::Pine { 15.0 } else { 7.5 }).clamp(700.0, 9000.0);
        let share = if p.kind == TreeKind::Pine && level == 1 { 0.375 } else { [1.0, 0.36, 0.11][level] };
        let natural = (h * h * h * p.spread * p.spread * if p.kind == TreeKind::Pine { 15.0 } else { 7.5 } / want).max(1.0).cbrt() * if p.kind == TreeKind::Pine { 1.25 } else { 1.35 };
        // Fewer but larger cards cover the same sky.
        let big = natural * (1.0 / share as f32).powf(0.44);
        for j in 0..(want * p.leaves).min(36000.) as u32 {
            let mut r = Rng::new((p.seed as u64) << 20 ^ j as u64);
            let (pick, stay) = (r.int(young.len()), r.f());
            if stay > share { continue }
            let i = young[pick];
            let (a, b) = (nodes[nodes[i].up].p, nodes[i].p);
            let d = (b - a).normalize_or(Vec3::Y);
            let at = if p.kind == TreeKind::Pine {
                a.lerp(b, r.range(0.55, 1.0))
            } else { a.lerp(b, r.range(0.1, 1.0)) };
            let away = (at - mid) / rim;
            let hang = match p.kind { TreeKind::Birch => -0.75, TreeKind::Pine => 0.45, _ => 0.05 };
            let along = (d * 0.8 + r.dir() * 0.75 + Vec3::Y * hang + away * 0.4).normalize();
            // Terminal forks spread sideways even on a vertical leader.
            let along = if p.kind == TreeKind::Oak {
                let horizontal = Vec3::new(along.x, 0.0, along.z).normalize_or(Vec3::X);
                (horizontal + Vec3::Y * (along.y * 0.62 + r.range(-0.33, 0.47))).normalize()
            } else { along };
            let bend = if p.kind == TreeKind::Oak { r.range(0.18, 0.52) } else { 0.22 };
            let roll = match p.kind { TreeKind::Oak => 0.92, TreeKind::Pine => 1.35, _ => 0.55 };
            let front = (Vec3::Y * 0.7 + away * 0.6 + r.dir() * roll).normalize_or(Vec3::Y);
            let s = big * r.range(0.8, 1.25);
            let s = match p.kind {
                TreeKind::Pine => s * [1.0, 1.16, 1.19][level],
                TreeKind::Oak => {
                    // Pull neighbouring sprays back together in shallow patches.
                    // Inner shoots stay in place behind each opening.
                    let patch = noise(at * 0.83, p.seed ^ 0x75ab);
                    let rim = smoothstep(0.55, 0.90, away.length());
                    let reach = lerp(0.63, 1.16, smoothstep(-0.30, 0.29, patch));
                    s * [1.04, 0.98, 0.94][level] * lerp(1.0, reach, rim)
                },
                _ => s,
            };
            let sky = lerp(0.35, 1.0, smoothstep(0.25, 0.95, away.length() + 0.25 * away.y));
            let g = give(at);
            let soft = away.normalize_or(Vec3::Y) * 1.1 + Vec3::Y * 0.25;
            // A far pine is a dark soft mass: its few cards must not flash one by one.
            let soft = if p.kind == TreeKind::Pine && level > 0 { soft * 2.4 } else { soft };
            let wind = [g, g + 0.02 * s];
            if p.kind == TreeKind::Oak {
                // A small group of ageing leaves belongs to one twig, not every spray.
                let slot = if hash_u32(i as u32 ^ p.seed) % 90 == 0 && r.chance(0.42) { 0 } else { 1 + r.int(if level == 0 { NEAR } else { SLOTS - NEAR } - 1) };
                let slot = if level == 0 { slot } else { NEAR + slot };
                card(&mut m, at, along, front, span * s, slot, bend, if level == 0 { 2 } else { 1 }, soft, wind, sky);
            } else if p.kind == TreeKind::Pine && level == 0 {
                // Cross two planes through each bud for the price of one bent card.
                let across = along.cross(front).normalize_or(basis(along).0);
                for face in [front, across] {
                    card(&mut m, at, along, face, span * s, r.int(NEAR), 0.08, 1, soft, wind, sky);
                }
            } else {
                // Let the broader middle-distance spray straddle its bud.
                // Extending only outward would expand the whole silhouette.
                let at = if p.kind == TreeKind::Pine && level == 1 {
                    let side = along.cross(front).normalize_or(basis(along).0);
                    let chord = along - side.cross(along) * bend;
                    at - chord * (0.31 * span.y * s)
                } else { at };
                let slot = if p.kind == TreeKind::Pine { NEAR + r.int(SLOTS - NEAR) } else { r.int(SLOTS) };
                card(&mut m, at, along, front, span * s, slot, bend, if level == 0 { 2 } else { 1 }, soft, wind, sky);
            }
        }
        m
    };
    let bark_sheet = || if grown { bark::bake(&bark_params,&foot,oak,p.tint,&lengths) } else { generate_sheet(&bark_params) };
    let (bark, tex) = rayon::join(bark_sheet, || full.then(|| paint(leafage, p.seed, p.texture_size.min(4096), p.tint)));
    let lods: Vec<TreeLod> = (0..3).map(|l| TreeLod { wood: wood(l, &bark), leaves: leaves(l), until: h * [1.6, 4.0, 9.0][l] }).collect();
    // Show only the buried wood a 20 degree slope can expose.
    let mut above = lods[1].wood.clone();
    above.pos.iter_mut().for_each(|p| p.y = p.y.max(-0.04 - 0.38 * p.x.hypot(p.z)));
    let whole = [(&above, &bark.tex), (&lods[0].leaves, tex.as_ref().unwrap_or(&bark.tex))];
    let far = FarTree::draw(&whole, p.texture_size.clamp(512,4096), &give);
    // The turning picture takes over from level 1 in a cross-fade. A pine made of the near tufts would look different and show the fade as speckle.
    let whole = if p.kind == TreeKind::Pine { [whole[0], (&lods[1].leaves, whole[1].1)] } else { whole };
    let turning = Turning::draw(&whole, p.texture_size.min(2048) * 2, give(Vec3::Y * h), h * 4.0);
    TreeAsset { params: p.clone(), bark, leaves: tex, lods, far, turning, trunk: base, foot, ms: clock.ms() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leader_work_is_bounded_even_on_a_billion_metre_stem() {
        for whorl in [0., 5.5e8] {
            let stem = [Vec3::ZERO, Vec3::Y * 1e9];
            let pts = stem.map(|p| (p, 1.));
            let plan = Leader::new(&stem, 1e9, whorl, 42, &[0.; 65]);
            assert!(plan.bands.len() <= 130);
            let foot = Foot::grow(TreeKind::Pine, 0., 1., &[], 42);
            let (p, _, axis) = plan.rings(&pts, 1e9, &foot, 0);
            assert!(p.len() < 256);
            assert_eq!(axis.last(), Some(&1e9));
            assert!(axis.windows(2).all(|ab| ab[1] > ab[0]));
        }
    }

    #[test]
    fn every_clipped_band_uses_the_full_leader_fraction() {
        for kind in [TreeKind::Pine, TreeKind::Oak] {
            let oak = kind == TreeKind::Oak;
            let foot = Foot::grow(kind, 0.6, 0.31, &[], 17);
            let lengths = if oak { foot.bark_lengths() } else { [0.; 65] };
            for h in [2.05, 2.5001, 13., 27.] {
                let stem = [0., h * 0.52, h * 0.81, h].map(|y| Vec3::Y * y);
                let plan = Leader::new(&stem, h, if oak { 0. } else { h * 0.56 }, 11, &lengths);
                let wood = stem.map(|p| (p, 0.31));
                for level in 0..3 {
                    let truncated = &wood[..4 - level];
                    let (pts, joins, axis) = plan.rings(truncated, h, &foot, level);
                    let end = truncated.last().unwrap().0.y;
                    let expected: Vec<_> = plan
                        .bands
                        .iter()
                        .enumerate()
                        .take_while(|&(j, _)| j == 0 || plan.bands[j - 1].0 < end)
                        .collect();
                    assert_eq!(joins.len() - 2, expected.len());
                    let mut m = MeshData::default();
                    tube(
                        &mut m,
                        &Tube {
                            pts: &pts,
                            sides: 8,
                            tile: Vec2::ONE,
                            round: 1.,
                            swell: &|_, _| 1.,
                            give: &|_| 0.,
                            torn: None,
                        },
                    );
                    leader_uv(&mut m, &axis, 8, &joins, oak, &lengths);
                    if end >= plan.chest {
                        let j = axis.iter().position(|&x| x == plan.chest).unwrap();
                        assert!((m.uv[j * 9].y - (1. - 108. / 156.)).abs() < 1e-5);
                    }
                    for ((i, &(stop, band)), join) in expected.into_iter().zip(&joins[2..]) {
                        let start = if i == 0 { 0. } else { plan.bands[i - 1].0 };
                        assert_eq!(join.band, band);
                        assert!((axis[join.ring] - end.min(stop)).abs() < 1e-5);
                        if band == 0 {
                            continue;
                        }
                        let begin = joins[i + 1].ring;
                        for j in begin..=join.ring {
                            let t = (axis[j] - start) / (stop - start);
                            // At a join the lower strip ends on a duplicate ring.
                            let vertex = if j == join.ring && j + 1 < pts.len() {
                                m.idx[(j - 1) * 8 * 6 + 5] as usize
                            } else {
                                j * 9
                            };
                            assert!(m.uv[vertex].distance(bark::uv(oak, band, 0., t)) < 1e-5);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn carving_only_adds_a_bounded_number_of_faces_to_level_zero() {
    for (kind, height, seed) in [(TreeKind::Pine, 16., 2), (TreeKind::Oak, 12., 1), (TreeKind::Oak, 16., 2)] {
        let p = TreeParams {
            leaves: 0.,
            texture_size: 128,
            ..TreeParams::fit(kind, height, seed)
        };
        let plain = generate_tree_inner(&p, false);
        let relief = generate_tree_inner(&p, true);
        for (level, (a, b)) in plain.lods.iter().zip(&relief.lods).enumerate() {
            let extra = b.wood.tris() - a.wood.tris();
            println!("{kind:?} {height} m level {level}: {} plain wood triangles, +{extra} carved",a.wood.tris());
            if level == 0 {
                assert!((1..=2000).contains(&extra))
            } else {
                assert_eq!(extra, 0)
            }
        }
    }
}
