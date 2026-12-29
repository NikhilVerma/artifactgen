mod birch;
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
    /// 0 is young and pointed, 1 is old: a long bare trunk, few heavy limbs and a flat, open crown.
    /// `None` takes it from the height, from 8 m (young) to 14 m (old). Other living trees infer bark age from diameter when omitted. On live birch age also sets the crown shape (6 to 20 m when omitted). On both birch and beech it controls the loss of weak low limbs.
    /// `aged` sets it together with the width and the stem that go with it. Setting it alone, or changing the height later, leaves those two as they are.
    pub age: Option<f32>,
    /// Living oak and pine round bark width up to a power of two in 256..=4096.
    /// By default these trees use twice the leaf width up to 2048. Others use
    /// the leaf width. Read the effective width from `tree.bark.params.texture_size`.
    /// Living beech and birch round up in 256..=1024 with double rows.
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
            TreeKind::Pine => (0.60, 0.030, 0.25),
            TreeKind::Oak => (0.95, 0.055, 0.8),
            TreeKind::Beech => (0.75, 0.040, 0.35),
            TreeKind::Birch => (0.42, 0.022, 0.45),
        };
        let tree = TreeParams { kind, height, spread, girth, dead: false, leaves: 1.0, gnarl, roots: 0.6, moss: 0.25, tint: Vec3::ONE, seed, texture_size: 1024, bark_size: None, age: None };
        match kind {
            TreeKind::Pine => TreeParams { age: None, ..tree.aged(ripe(height)) },
            TreeKind::Oak => { let (spread, girth) = oak_figure(height); TreeParams { spread, girth, ..tree } }
            _ => tree,
        }
    }
    /// The same pine at another age, from 0 (young) to 1 (old), with the crown and the stem that go with it. Dead pines and other trees stay as they are.
    pub fn aged(self, age: f32) -> TreeParams {
        if self.kind != TreeKind::Pine || self.dead { return self }
        let age = age.clamp(0.0, 1.0);
        let (spread, girth) = figure(age);
        TreeParams { age: Some(age), spread, girth, ..self }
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
    fn ripe(&self) -> f32 {
        if self.kind != TreeKind::Pine || self.dead { return 0.0 }
        self.age.filter(|a| a.is_finite()).unwrap_or(ripe(self.height)).clamp(0.0, 1.0)
    }
    /// The same tree after it died: no leaves, half its limbs gone.
    pub fn dead(self) -> TreeParams {
        // A dead pine is an old one that lost its crown, whatever its height. A width or stem you chose yourself stays.
        let own = figure(self.ripe());
        if self.kind == TreeKind::Pine && !self.dead && (self.spread, self.girth) == own {
            return TreeParams { spread: 0.46, girth: 0.030, age: None, ..self }.wither()
        }
        if self.kind == TreeKind::Oak && !self.dead && (self.spread, self.girth) == oak_figure(self.height) {
            return TreeParams { spread: 0.95, girth: 0.055, ..self }.wither()
        }
        self.wither()
    }
    fn wither(self) -> TreeParams {
        TreeParams { dead: true, leaves: 0.0, gnarl: (self.gnarl + 0.3).min(1.0), ..self }
    }
}
/// How old a pine of this height looks.
fn ripe(height: f32) -> f32 { smoothstep(8.0, 14.0, height) }
/// Width of the crown and of the stem of a live oak of this height, as shares of it. A tall one stands in a field and is old: broader than high, with a stem of a metre.
/// By J. White's table (Forestry Commission Information Note 12, 1998) an oak on an average site is 1.0 m thick after about 150 years and 1.2 m after about 200.
fn oak_figure(height: f32) -> (f32, f32) {
    let old = smoothstep(5.0, 12.0, height);
    // Above 12 m the stem gets thicker more slowly than the tree gets higher.
    let tall = (height / 12.0).max(1.0);
    (lerp(0.95, 1.17, old) / tall.powf(0.25), lerp(0.055, 0.088, old) / tall.sqrt())
}
/// Width of the crown and of the stem of a live pine at this age.
fn figure(age: f32) -> (f32, f32) { (lerp(0.42, 0.60, age), lerp(0.021, 0.030, age)) }
pub struct TreeLod {
    pub wood: MeshData,
    /// Winter birches keep twig pictures. Other bare trees have none.
    pub leaves: MeshData,
    /// Draw this level up to this many metres away.
    pub until: f32,
}
pub struct TreeAsset {
    pub params: TreeParams,
    /// Living trees use a bark atlas matched to their UVs. For loose limbs,
    /// stumps or roots, `generate_sheet(&tree.bark.params)` gives the plain
    /// repeating bark tile without growth along the stem.
    pub bark: Sheet,
    /// Cut-out pictures: draw them double sided with an alpha cut at one half. Winter birches keep twig pictures. Other bare trees have none.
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
    /// Thickness of a dead limb in twigs, 0 if it lives.
    dead: f32,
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
/// Buds reach for free air. Each spot of air calls the nearest twig, and falls silent once a twig arrives.
fn broad(p: &TreeParams, rng: &mut Rng) -> Vec<Node> {
    let h = p.height;
    let foot = h * match p.kind { TreeKind::Oak => 0.20, TreeKind::Birch => 0.26, _ => 0.24 };
    let wide = h * p.spread * 0.5;
    let mut air = vec![];
    let lobes = rng.u32();
    while air.len() < 1700 {
        let t = rng.f();
        let q = rng.disc();
        let w = crown(p.kind, t);
        // A crown is a heap of smaller crowns with sky between them.
        let v = Vec3::new(q.x * w * wide, foot + t * (h - foot), q.y * w * wide);
        if q.length() > 0.25 && noise(v * (4.2 / h), lobes) + 0.4 * noise(v * (9.0 / h), lobes ^ 1) > -0.02 || rng.chance(0.04) { air.push(v) }
    }
    let step = h * 0.021;
    let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
    // The trunk: up to the first fork, and on through the crown for trees that keep a leader.
    let top = h * match p.kind { TreeKind::Oak => 0.34, TreeKind::Beech => 0.62, _ => 0.90 };
    let mut d = (Vec3::Y + Vec3::new(rng.normal(), 0.0, rng.normal()) * 0.06).normalize();
    while nodes.last().unwrap().p.y < top && nodes.len() < 128 {
        d = (d + rng.dir() * 0.10 * p.gnarl + Vec3::Y * 0.10).normalize();
        let l = nodes.last().unwrap().p;
        nodes.push(Node { p: l + d * step, up: nodes.len() - 1, r: 0.0, torn: false, dead: 0.0 });
    }
    // Wood is stiff, light is above, and weight pulls the long limbs down.
    let droop = if p.kind == TreeKind::Birch { -0.25 } else { 0.10 };
    let live = (0..nodes.len()).collect();
    fill(&mut nodes, live, air, step, foot * 0.7, droop, p.gnarl, rng);
    nodes
}
/// Twigs grow towards free air until every spot of it has one near.
/// Only the nodes in `live` and what grows from them can branch.
#[allow(clippy::too_many_arguments)]
fn fill(nodes: &mut Vec<Node>, mut live: Vec<usize>, mut air: Vec<Vec3>, step: f32, low: f32, droop: f32, gnarl: f32, rng: &mut Rng) {
    let reach = step * 9.0;
    for _ in 0..90 {
        let near: Vec<Option<usize>> = air.par_iter().map(|a| live.iter().map(|&i| (nodes[i].p.distance_squared(*a), i)).min_by(|a, b| a.0.total_cmp(&b.0)).filter(|b| b.0 < reach * reach * 4.0).map(|b| b.1)).collect();
        let mut pull = std::collections::BTreeMap::<usize, Vec3>::new();
        for (a, n) in air.iter().zip(&near) {
            if let Some(n) = n { *pull.entry(*n).or_default() += (*a - nodes[*n].p).normalize_or_zero() }
        }
        if pull.is_empty() { break }
        let before = nodes.len();
        for (n, v) in pull {
            let was = if nodes[n].up < nodes.len() { (nodes[n].p - nodes[nodes[n].up].p).normalize_or(Vec3::Y) } else { Vec3::Y };
            let d = (v.normalize_or(Vec3::Y) + was * 0.75 + Vec3::Y * droop + rng.dir() * (0.15 + 0.40 * gnarl)).normalize();
            let q = nodes[n].p + d * step;
            if q.y > low { nodes.push(Node { p: q, up: n, r: 0.0, torn: false, dead: 0.0 }) }
        }
        live.extend(before..nodes.len());
        let new: Vec<Vec3> = nodes[before..].iter().map(|n| n.p).collect();
        air.retain(|a| new.iter().all(|n| n.distance_squared(*a) > (step * 1.7).powi(2)));
        if nodes.len() > 9000 { break }
    }
}
/// Grows from a place towards a goal and returns its nodes. It leaves the stem flat and turns up on its way, so it sags first and rises late.
fn bough(nodes: &mut Vec<Node>, from: usize, first: Vec3, goal: Vec3, step: f32, wild: f32, rng: &mut Rng) -> Vec<usize> {
    let (mut d, mut at, mut path) = (first.normalize_or(Vec3::Y), from, vec![]);
    let far = nodes[from].p.distance(goal);
    for _ in 0..(far / step * 1.7) as usize + 2 {
        let to = goal - nodes[at].p;
        if to.length() < step * 0.8 { break }
        let late = 1.0 - (to.length() / far).min(1.0);
        let sag = 0.55 * smoothstep(3.0, 8.0, far / step);
        let aim = (to.normalize() - Vec3::Y * sag * (0.5 - late).max(0.0)).normalize();
        d = (d * 1.2 + aim * lerp(0.45, 0.75, late) + rng.dir() * wild).normalize();
        nodes.push(Node { p: nodes[at].p + d * step, up: at, r: 0.0, torn: false, dead: 0.0 });
        at = nodes.len() - 1;
        path.push(at);
    }
    path
}
/// The place on a drawn limb that is nearest to `q`, and how thick the limb is there.
fn seat(pts: &[(Vec3, f32)], q: Vec3) -> Option<(Vec3, f32)> {
    pts.windows(2).map(|w| {
        let d = w[1].0 - w[0].0;
        let t = ((q - w[0].0).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0);
        (w[0].0 + d * t, lerp(w[0].1, w[1].1, t))
    }).min_by(|a, b| a.0.distance(q).total_cmp(&b.0.distance(q)))
}
/// A side limb runs along with its parent first, then turns away, with a thicker foot, as living wood does. Without that it stands there like a post on a beam.
fn collared(pts: &mut Vec<(Vec3, f32)>, parent: &[(Vec3, f32)]) {
    let mut far = vec![0.0];
    for w in pts.windows(2) { far.push(far.last().unwrap() + w[0].0.distance(w[1].0)) }
    let long = *far.last().unwrap();
    let on = |s: f32| {
        let i = far.partition_point(|f| *f <= s).clamp(1, far.len() - 1);
        let t = ((s - far[i - 1]) / (far[i] - far[i - 1]).max(1e-6)).clamp(0.0, 1.0);
        (pts[i - 1].0.lerp(pts[i].0, t), lerp(pts[i - 1].1, pts[i].1, t))
    };
    // Where the middle of the limb comes out of the parent.
    let step = pts[0].1 * 0.2;
    let Some((out, thick)) = (1..60).map(|i| i as f32 * step).take_while(|s| *s < long * 0.5).find_map(|s| {
        let q = on(s).0;
        seat(parent, q).filter(|(at, r)| at.distance(q) > r * 0.9).map(|(_, r)| (s, r))
    }) else { return };
    let r = on(out).1;
    // It starts further back in its parent, runs along with it, and then turns away.
    let mut back = 2.2 * thick;
    let k = parent.windows(2).enumerate().min_by(|a, b| {
        let near = |w: &[(Vec3, f32)]| seat(w, pts[0].0).unwrap().0.distance(pts[0].0);
        near(a.1).total_cmp(&near(b.1))
    }).unwrap().0;
    let mut from = pts[0].0;
    let mut root = pts[0].1;
    for i in (0..=k).rev() {
        let long = from.distance(parent[i].0);
        // Never back to the parent's own open start.
        let step = back.min(if i == 0 { long * 0.5 } else { long });
        from += (parent[i].0 - from).normalize_or_zero() * step;
        root = root.min(parent[i].1 * 0.8);
        back -= step;
        if back <= 1e-4 { break }
    }
    let turn = (out + 2.2 * r).min(long * 0.6);
    let (seat, end) = (pts[0].0, on(turn));
    let mut path = vec![(from, root)];
    for q in [0.3, 0.5, 0.7, 0.85, 1.0] {
        let at = from.lerp(seat, q).lerp(seat.lerp(end.0, q), q);
        let wide = lerp(root, end.1, q) * (1.0 + 0.8 * q * (1.0 - q));
        path.push((at, wide.min((thick * 0.9).max(end.1))));
    }
    path.extend(far.iter().zip(pts.iter()).filter(|(s, _)| **s > turn + 0.4 * r).map(|k| *k.1));
    *pts = path;
}
/// The arc that takes the place of the corner at `b`, from 0 to 1. None where the wood runs nearly straight: under 12 degrees nobody sees a corner.
fn arc((a, ra): (Vec3, f32), (b, r): (Vec3, f32), (c, rc): (Vec3, f32)) -> Option<impl Fn(f32) -> (Vec3, f32)> {
    let (to, on) = (b - a, c - b);
    if to.normalize_or(Vec3::Y).dot(on.normalize_or(Vec3::Y)) > 0.978 { return None }
    let cut = |long: f32| (1.6 * r / long.max(1e-6)).min(0.48);
    let (s, t) = (cut(to.length()), cut(on.length()));
    let (from, end) = ((b - to * s, lerp(r, ra, s)), (b + on * t, lerp(r, rc, t)));
    Some(move |q: f32| (from.0.lerp(b, q).lerp(b.lerp(end.0, q), q), lerp(from.1, end.1, q)))
}
/// Wood grows round a kink, it does not fold there: put a short arc in place of each sharp corner.
fn rounded(pts: &[(Vec3, f32)]) -> Vec<(Vec3, f32)> {
    let mut out = vec![pts[0]];
    for w in pts.windows(3) {
        match arc(w[0], w[1], w[2]) {
            Some(at) => out.extend([0.0, 0.33, 0.67, 1.0].map(at)),
            None => out.push(w[1]),
        }
    }
    out.push(*pts.last().unwrap());
    out
}
/// Leave out rings until `keep` are left, always the one that is missed least: it bends the limb little, and the limb is thin there. So a far limb keeps its kinks, and straight pieces pay for the round ones.
/// The first `hold` metres keep their rings as long as others are left: there the bark of the stem turns into the bark of the limb.
fn fewer(pts: &mut Vec<(Vec3, f32)>, keep: usize, hold: f32) {
    let root = pts[0].0;
    while pts.len() > keep.max(2) {
        let bend = |i: usize| {
            let (a, b, c) = (pts[i - 1].0, pts[i].0, pts[i + 1].0);
            let t = ((b - a).dot(c - a) / (c - a).length_squared().max(1e-12)).clamp(0.0, 1.0);
            let turn = (b - a).normalize_or(Vec3::Y).dot((c - b).normalize_or(Vec3::Y)).clamp(-1.0, 1.0).acos();
            b.distance(a.lerp(c, t)) + 0.35 * turn * pts[i].1 + if b.distance(root) < hold { 1e3 } else { 0.0 }
        };
        let least = (1..pts.len() - 1).min_by(|a, b| bend(*a).total_cmp(&bend(*b))).unwrap();
        pts.remove(least);
    }
}
/// A crooked limb: short, slightly bowed pieces with a kink of up to 50 degrees between them, mostly about 35, where a side shoot took over. Every piece goes on towards the goal, so it never turns back.
fn crooked(nodes: &mut Vec<Node>, from: usize, goal: Vec3, step: f32, rng: &mut Rng) -> Vec<usize> {
    let (mut at, mut path) = (from, vec![]);
    let far = nodes[from].p.distance(goal);
    let mut round = rng.f() * std::f32::consts::TAU;
    let mut was: Option<Vec3> = None;
    while path.len() < 80 {
        let to = goal - nodes[at].p;
        let left = to.length();
        if left < step * 0.6 { break }
        let aim = to / left;
        // The last piece goes straight home. Before it, pieces lean to one side of the way and then to another.
        let last = left < step * 3.5;
        let mut lean = if last { 0.0 } else { rng.range(0.16, 0.36) };
        round += std::f32::consts::PI + rng.range(-0.9, 0.9);
        let (x, y) = basis(aim);
        let side = x * round.cos() + y * round.sin();
        let long = if last { left } else { (far * rng.range(0.18, 0.34)).clamp(step * 2.0, left * 0.6) };
        let n = (long / step).round().max(1.0);
        // Between two kinks the wood bows and wavers a little. A dead straight piece looks like a pipe.
        let (mut bow, mut wave) = (0.048 * (round * 7.0).sin(), 0.022 * (round * 11.0).sin());
        let place = |lean: f32, bow: f32, wave: f32, t: f32| {
            let d = aim * lean.cos() + side * lean.sin();
            let across = aim.cross(side);
            (d * t + (side - d * side.dot(d)) * bow * (std::f32::consts::PI * t).sin() + across * wave * (std::f32::consts::TAU * t).sin()) * long
        };
        // Where the kink would be too sharp, the piece leans and bows less.
        for _ in 0..12 {
            if was.is_none_or(|w| w.dot(place(lean, bow, wave, 1.0 / n).normalize()) > 0.67) { break }
            (lean, bow, wave) = (lean * 0.8, bow * 0.8, wave * 0.8);
        }
        let start = nodes[at].p;
        for i in 1..=n as usize {
            let p = start + place(lean, bow, wave, i as f32 / n);
            was = Some((p - nodes[at].p).normalize());
            nodes.push(Node { p, up: at, r: 0.0, torn: false, dead: 0.0 });
            at = nodes.len() - 1;
            path.push(at);
        }
        if last { break }
    }
    path
}
/// How far a place is from the axis of the stem, level with it. Above the stem the axis goes straight up.
fn off_axis(trunk: &[Vec3], q: Vec3) -> f32 {
    let i = trunk.partition_point(|p| p.y < q.y).min(trunk.len() - 1);
    (q.x - trunk[i].x).hypot(q.z - trunk[i].z)
}
/// How many nodes the stem of a live oak has. They come first, each on the one before.
fn stem_of(nodes: &[Node]) -> usize { (1..nodes.len()).find(|&i| nodes[i].up + 1 != i).unwrap_or(nodes.len()) }
/// The wood of a live oak gets its shape from what it carries, but not step by step: the stem tapers smoothly past its limbs, heavy limbs are thicker than their twigs ask for, and no wood is thicker than the wood it grows from.
fn oak_wood(nodes: &mut [Node], load: &[f32], stem: usize) {
    for _ in 0..30 {
        let old: Vec<f32> = nodes[..stem].iter().map(|n| n.r).collect();
        for i in 1..stem - 1 { nodes[i].r = old[i] * 0.5 + (old[i - 1] + old[i + 1]) * 0.25 }
    }
    // Its top thins out bit by bit too.
    for i in 1..stem { nodes[i].r = nodes[i].r.max(nodes[i - 1].r * 0.78) }
    for i in stem..nodes.len() {
        let share = load[i] / load[0];
        let up = nodes[i].up;
        let most = nodes[up].r * if up < stem { 0.80 } else { 1.0 };
        nodes[i].r = (nodes[i].r * (1.0 + 0.45 * smoothstep(0.008, 0.05, share) * smoothstep(0.60, 0.30, share))).min(most);
    }
}
/// How many twigs each piece of wood carries, and how far it is from there outwards to the nearest leaves. Leaves stand on living wood with two twigs at most.
fn leafless(nodes: &[Node]) -> (Vec<f32>, Vec<f32>) {
    let (mut load, mut bare) = (vec![0f32; nodes.len()], vec![f32::MAX; nodes.len()]);
    for i in (1..nodes.len()).rev() {
        load[i] = load[i].max(1.0);
        if load[i] <= 2.0 && nodes[i].dead == 0.0 { bare[i] = 0.0 }
        let up = nodes[i].up;
        load[up] += load[i];
        bare[up] = bare[up].min(bare[i] + nodes[i].p.distance(nodes[up].p));
    }
    (load, bare)
}
/// The stem of an oak goes on into the crown and is its middle. Limbs leave it one above the other, low ones nearly level, high ones steep.
/// They carry many small clouds of leaves in layers, all inside one broad round dome, with small gaps everywhere.
fn live_oak(p: &TreeParams, rng: &mut Rng) -> Vec<Node> {
    let h = p.height;
    let step = h * 0.028;
    // No two domes are alike: wider one way than the other, leaning, and two in three lost a limb.
    let wide = Vec2::new(rng.range(0.88, 1.08), rng.range(0.88, 1.08)) * h * p.spread * 0.5;
    let tilt = rng.disc() * 0.20;
    let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
    let mut d = Vec3::new(tilt.x, 1.0, tilt.y).normalize();
    let mut turn = rng.f() * std::f32::consts::TAU;
    // A young stem grows up with gentle bends. The kinks come with age.
    let most = lerp(0.14, 0.42, smoothstep(5.0, 12.0, h));
    while nodes.last().unwrap().p.y < h * 0.78 && nodes.len() < 200 {
        let l = nodes.last().unwrap().p;
        // In the crown the stem has kinks too: each limb that leaves pushes it to the other side.
        if nodes.len() % 4 == 0 {
            turn += 2.399;
            let crook = lerp(0.06, most, smoothstep(0.14, 0.32, l.y / h)) * (0.4 + 0.6 * p.gnarl);
            d = (Vec3::new(tilt.x, 1.0, tilt.y) + Vec3::new(turn.cos(), 0.0, turn.sin()) * crook).normalize();
        }
        nodes.push(Node { p: l + d * step, up: nodes.len() - 1, r: 0.0, torn: false, dead: 0.0 });
    }
    let stem = nodes.len();
    // The dome, seen from its middle: broad, with full shoulders, a round peak a little off the middle, and hills and dips. Some crowns hang nearly to the ground.
    let middle = Vec3::new(tilt.x * 0.44, 0.44, tilt.y * 0.44) * h;
    let lumps = [rng.f() * 6.28, rng.f() * 6.28, rng.f() * 6.28];
    let peak = { let a = rng.f() * 6.28; Vec2::new(a.cos(), a.sin()) * rng.range(0.12, 0.38) };
    let hang = if rng.chance(0.4) { 0.335 } else { 0.275 };
    let dome = |d: Vec3| {
        let a = d.z.atan2(d.x);
        let crest = 0.84 + 0.22 * (-(Vec2::new(d.x, d.z) - peak).length_squared() / 0.40).exp();
        let hill = 1.0 + 0.085 * (2.0 * a + lumps[0]).sin() + 0.070 * (3.0 * a + lumps[1] + 2.0 * d.y).sin() + 0.045 * (5.0 * a + lumps[2] - 4.0 * d.y).sin();
        let square = (d.x.hypot(d.z).powf(2.2) + d.y.abs().powf(2.2)).powf(-1.0 / 2.2);
        let q = d * square * Vec3::new(wide.x, h * if d.y > 0.0 { 0.49 * crest } else { hang }, wide.y) * hill;
        // The tree is as high as asked, whatever the hills.
        q.with_y(q.y.min(h * 0.50))
    };
    let count = 9 + rng.int(3);
    let start = rng.f() * std::f32::consts::TAU;
    let broken = if rng.chance(0.67) { 2 + rng.int(count - 4) } else { count };
    let mut hole = None;
    // The inner part of the limbs, which one sees from below and from the side.
    let mut beam: Vec<usize> = vec![];
    for k in 0..count {
        let t = k as f32 / (count - 1) as f32;
        let y = h * (lerp(0.17, 0.64, t) + rng.range(-0.015, 0.015));
        let from = (1..stem).min_by(|a, b| (nodes[*a].p.y - y).abs().total_cmp(&(nodes[*b].p.y - y).abs())).unwrap();
        let a = start + k as f32 * 2.399 + rng.normal() * 0.25;
        // The lowest three or four reach far out and sink towards the ground.
        let rise = lerp(-0.34, 1.15, t.powf(0.95)) + rng.range(-0.10, 0.10);
        let way = (Vec3::new(a.cos(), 0.0, a.sin()) * rise.cos() + Vec3::Y * rise.sin()).normalize();
        let reach = lerp(0.88, 0.74, t) * rng.range(0.94, 1.04);
        let gone = k == broken;
        let goal = if gone { nodes[from].p + way * h * 0.13 } else { middle + dome(way) * reach };
        let path = crooked(&mut nodes, from, goal, step, rng);
        if !gone { beam.extend(&path[1.min(path.len())..path.len() * 2 / 3]) }
        if gone {
            // A storm took this limb. A short dead stump, as thick as the limb was, and a dent in the dome stay.
            let thick = h * p.girth * 0.5 / (h * 0.00055).max(0.0035);
            for (j, i) in path.iter().enumerate() { nodes[*i].dead = thick * lerp(0.27, 0.20, j as f32 / path.len() as f32) }
            if let Some(i) = path.last() { nodes[*i].torn = true }
            hole = Some(way);
        }
    }
    // Leaves stand in masses, each on the end of a limb or a strong fork. Between them lie dark hollows.
    let flat = Vec3::new(1.0, 1.0 / 0.74, 1.0);
    let mut masses: Vec<(Vec3, Vec3, f32)> = vec![];
    for _ in 0..4000 {
        let (d, big) = (rng.dir(), h * rng.range(0.100, 0.165));
        let rim = dome(d);
        // Under the crown it is dark. Only the outer limbs keep leaves there.
        if d.y < -0.12 && d.x.hypot(d.z) < 0.75 || hole.is_some_and(|w: Vec3| w.dot(d) > 0.93) { continue }
        let c = middle + rim * (1.0 - 0.85 * big / rim.length()).max(0.2);
        if masses.iter().all(|(o, _, s)| ((*o - c) * flat).length() > (big + s) * 0.98) { masses.push((c, d, big)) }
    }
    // A mass is a heap of small clouds, a metre or so wide on a grown tree, over its outer and upper side.
    let mut clouds: Vec<(Vec3, f32)> = vec![];
    for _ in 0..9000 {
        if clouds.len() >= 178 { break }
        let (c, out, big) = masses[rng.int(masses.len())];
        let (q, r) = (rng.dir(), h * rng.range(0.030, 0.056));
        if q.dot(out + Vec3::Y * 0.5) < -0.25 { continue }
        // The edge of a mass is uneven: some clumps stand out, some lie back.
        let c = c + q / flat * (big * rng.range(0.80, 1.14) - r * 0.6);
        if c.y < h * 0.09 { continue }
        if clouds.iter().all(|(o, s)| ((*o - c) * flat).length() > (r + s) * 0.70) { clouds.push((c, r)) }
    }
    // Deep in the hollows some leaves close the crown, so no sky shows through its top.
    let mut deep = 0;
    for _ in 0..3000 {
        if deep >= 46 { break }
        let (d, r) = (rng.dir(), h * rng.range(0.050, 0.075));
        if d.y < -0.25 { continue }
        let c = middle + dome(d) * rng.range(0.50, 0.74);
        if clouds.iter().all(|(o, s)| ((*o - c) * flat).length() > (r + s) * 0.85) { clouds.push((c, r)); deep += 1 }
    }
    // Inner ones first, so the way to the outer ones is short. Each hangs on the nearest wood that lies further in.
    clouds.sort_by(|a, b| (a.0 - middle).length().total_cmp(&(b.0 - middle).length()));
    let mut forks = vec![0u32; nodes.len()];
    let trunk: Vec<Vec3> = nodes[..stem].iter().map(|n| n.p).collect();
    for (c, r) in clouds {
        let foot = c - Vec3::Y * r * 0.35;
        let deep = foot.distance(middle);
        // A shoot goes on the way its limb was going. Forks lie apart along a limb, so it gets thinner bit by bit and never ends in a thick stump.
        let ahead = |i: usize| (nodes[i].p - nodes[nodes[i].up].p).normalize_or(Vec3::Y);
        // Wood does not turn back to its own stem: a cloud close to the stem hangs on the stem or on wood that is just as close.
        let near = off_axis(&trunk, foot);
        let cost = |i: usize| {
            let (way, far) = (foot - nodes[i].p, nodes[i].p.distance(foot));
            let back = if i < stem { 0.0 } else { (off_axis(&trunk, nodes[i].p) - near - h * 0.03).max(0.0) };
            far * (1.0 + 3.0 * (0.75 - ahead(i).dot(way.normalize_or(Vec3::Y))).max(0.0)) + 1.2 * (nodes[i].p.distance(middle) - deep + r).max(0.0) + h * 0.05 * forks[i] as f32 + 8.0 * back
        };
        let Some(at) = (1..nodes.len()).filter(|&i| nodes[i].p.y > h * 0.15 && nodes[i].dead == 0.0).min_by(|a, b| cost(*a).total_cmp(&cost(*b))) else { continue };
        forks[at] += 1;
        let path = crooked(&mut nodes, at, foot, step, rng);
        forks.resize(nodes.len(), 0);
        let mut live: Vec<usize> = path.into_iter().rev().take(3).collect();
        if live.is_empty() { live.push(at) }
        let mut air = vec![];
        for _ in 0..(70.0 * (r / (h * 0.1)).powi(2)).max(7.0) as u32 {
            // Leaves stand on the outside of a cloud, in the light. Its inside and its shaded floor are nearly empty.
            let q = rng.dir() * rng.range(0.70, 1.0);
            if q.y > -0.20 { air.push(c + q * r / flat) }
        }
        fill(&mut nodes, live, air, h * 0.022, h * 0.07, 0.10, p.gnarl, rng);
        // The twigs inside a cloud carry leaves, no further limbs.
        forks.resize(nodes.len(), 3);
    }
    // A limb with only one cloud at its end stays thin, and would look like a wire. A thick one looks like a beam near the stem. Old oaks grow short leafy shoots on such wood.
    let (load, bare) = leafless(&nodes);
    let mut since = vec![0u32; nodes.len()];
    for i in 1..load.len() {
        since[i] = since[nodes[i].up] + 1;
        let wire = load[i] < 16.0 && bare[i] >= h * 0.05;
        if nodes[i].dead > 0.0 || since[i] < 3 || !wire && !beam.contains(&i) { continue }
        since[i] = 0;
        let ahead = (nodes[i].p - nodes[nodes[i].up].p).normalize_or(Vec3::Y);
        let side = ahead.cross(rng.dir()).normalize_or(Vec3::X);
        let mut d = (ahead * 0.5 + side + Vec3::Y * 0.4).normalize();
        let mut at = i;
        for _ in 0..2 + rng.int(2) {
            nodes.push(Node { p: nodes[at].p + d * h * 0.020, up: at, r: 0.0, torn: false, dead: 0.0 });
            at = nodes.len() - 1;
            d = (d + rng.dir() * 0.35 + Vec3::Y * 0.1).normalize();
        }
    }
    nodes
}
/// The parts of a pine. Each one has random numbers of its own, so a part that comes or goes with age leaves all others as they are.
#[derive(Clone, Copy)]
enum Part { Trunk, Twin, Stub, Dead, Ring, Limb, Fork, Side, Arm, Top }
/// A young pine is a closed cone with a ring of limbs for every year. With age it loses its lower limbs and its point. A few heavy limbs bend up to the light and carry loose plates of needles.
/// Nothing switches on or off at an age: parts grow out of the stem or shrink back into it.
/// Returns a name for every node as well. It stays the same while the tree ages, so its needles can stay too.
fn live_pine(p: &TreeParams, age: f32) -> (Vec<Node>, Vec<u32>) {
    let h = p.height;
    let step = h * 0.020;
    let wide = h * p.spread * 0.5;
    let wild = 0.62 * (0.4 + p.gnarl);
    let name = |part: Part, i: usize| hash_u32(((part as u32 + 1) << 20 | i as u32) ^ p.seed.rotate_left(11));
    let own = |part: Part, i: usize| Rng::new((p.seed as u64) << 32 | name(part, i) as u64);
    // How far a part has come between two ages.
    let since = |a: f32, b: f32| smoothstep(a, b, age);
    let node = |p: Vec3, up: usize| Node { p, up, r: 0.0, torn: false, dead: 0.0 };
    let mut nodes = vec![node(Vec3::ZERO, usize::MAX)];
    let mut names = vec![0u32];
    // Names all nodes that came since the last call.
    let sign = |names: &mut Vec<u32>, nodes: &[Node], part: Part, i: usize| {
        let (id, first) = (name(part, i), names.len());
        names.extend((0..nodes.len() - first).map(|k| hash_u32(id ^ (k as u32).wrapping_mul(0x9e37_79b9))));
    };
    let mut rng = own(Part::Trunk, 0);
    let bare = lerp(0.31, rng.range(0.42, 0.52), age);
    let end = lerp(0.93, 0.83, age);
    // Some lean, some got a bend where a storm took the old top, one in five ends in two leaders.
    let tilt = rng.disc() * if rng.chance(0.35) { 0.13 } else { 0.05 } * age;
    let bend = rng.disc() * if rng.chance(0.40) { 0.55 } else { 0.15 } * age;
    let twin = rng.chance(0.20).then(|| rng.range(0.64, 0.70));
    let lumps = [rng.f() * 6.28, rng.f() * 6.28];
    let (lost, skip, spin) = (2 + rng.int(4), rng.f(), rng.f() * std::f32::consts::TAU);
    let climb = |nodes: &mut Vec<Node>, from: usize, first: Vec3, pull: Vec3, stop: f32, rng: &mut Rng| {
        let (mut d, mut path) = (first, vec![from]);
        while nodes[*path.last().unwrap()].p.y < h * stop && path.len() < 200 {
            let l = *path.last().unwrap();
            // Straight while it stood among others, crooked since it carries its crown.
            let crown = smoothstep(bare - 0.04, bare + 0.10, nodes[l].p.y / h);
            let wild = lerp(0.05, lerp(0.05, 0.22, age), crown);
            d = (d + rng.dir() * wild * (0.4 + p.gnarl) + (Vec3::Y + pull * crown * (1.0 - crown) * 4.0) * 0.12).normalize();
            nodes.push(node(nodes[l].p + d * step, l));
            path.push(nodes.len() - 1);
        }
        path
    };
    let trunk = climb(&mut nodes, 0, Vec3::new(tilt.x, 1.0, tilt.y).normalize(), Vec3::new(bend.x + tilt.x, 0.0, bend.y + tilt.y), end, &mut rng);
    sign(&mut names, &nodes, Part::Trunk, 0);
    let near = |nodes: &[Node], t: &[usize], y: f32| *t.iter().min_by(|a, b| (nodes[**a].p.y - y).abs().total_cmp(&(nodes[**b].p.y - y).abs())).unwrap();
    let mut leaders = vec![trunk];
    // The second leader starts as a side shoot and catches up.
    let second = since(0.35, 0.85);
    if let Some(low) = twin.filter(|_| second > 0.0) {
        let mut rng = own(Part::Twin, 0);
        let from = near(&nodes, &leaders[0], low * h);
        let a = rng.f() * std::f32::consts::TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let path = climb(&mut nodes, from, (out * 0.75 + Vec3::Y).normalize(), out * 0.5, lerp(low, end - 0.03, second), &mut rng);
        if path.len() > 1 { leaders.push(path) }
        sign(&mut names, &nodes, Part::Twin, 0);
    }
    // Dead stubs under the crown, counted from the crown down. A young stem has no dead wood yet.
    let mut y = bare;
    for i in 0..12 {
        let mut rng = own(Part::Stub, i);
        y -= rng.range(0.022, 0.060);
        if y < lerp(0.16, 0.24, age) { break }
        if rng.f() > since(0.15, 0.7) { continue }
        let turn = i as f32 * 2.399 + rng.f() * 1.6 + lumps[0];
        let mut d = Vec3::new(turn.cos(), rng.range(-0.3, 0.2), turn.sin()).normalize();
        let mut at = near(&nodes, &leaders[0], y * h);
        for _ in 0..1 + rng.int(3) {
            d = (d + rng.dir() * 0.12).normalize();
            nodes.push(Node { torn: true, ..node(nodes[at].p + d * step, at) });
            at = nodes.len() - 1;
        }
        sign(&mut names, &nodes, Part::Stub, i);
    }
    const YEARS: usize = 14;
    let weak = |k: usize| (0..lost).any(|i| ((i as f32 + skip) * YEARS as f32 / lost as f32) as usize == k);
    // The start of a live limb: how its place on the stem differs, from which age it gets heavy, whether it may stand on the second leader, and its way.
    let limb = |k: usize| {
        let mut rng = own(Part::Limb, k);
        let (shift, from_age, other) = (rng.range(-0.3, 0.3), rng.range(0.05, 0.35), rng.chance(0.5));
        let turn = spin + k as f32 * 2.399 + rng.normal() * 0.45;
        (shift, from_age, other, turn, rng)
    };
    // One or two whole limbs died too and still hang there: straight, bare and broken off.
    // Each hangs in the widest gap between the lowest live limbs, and the second far round from the first.
    let low: Vec<f32> = (0..5).filter(|&k| !weak(k)).map(|k| limb(k).3).collect();
    let mut hung: Option<f32> = None;
    for i in 0..2 {
        let mut rng = own(Part::Dead, i);
        let grown = since(0.35 + 0.1 * i as f32, 0.85);
        if grown <= 0.0 || i == 1 && rng.chance(0.5) { continue }
        let apart = |a: f32, b: f32| ((a - b + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI).abs();
        // A limb further up counts less.
        let room = |a: f32| low.iter().enumerate().map(|(k, b)| apart(a, *b) + 0.35 * k as f32).fold(9.0, f32::min);
        let ways = (0..48).map(|j| spin + j as f32 * std::f32::consts::TAU / 48.0).filter(|a| hung.is_none_or(|b| apart(*a, b) > 2.0));
        let turn = ways.max_by(|a, b| room(*a).total_cmp(&room(*b))).unwrap_or(spin);
        hung = Some(turn);
        let mut d = Vec3::new(turn.cos(), rng.range(-0.35, -0.05), turn.sin()).normalize();
        let mut at = near(&nodes, &leaders[0], h * (bare - rng.range(0.025, 0.08)));
        // Only the first is long.
        let n = if i == 0 { 5 + rng.int(4) } else { 3 + rng.int(2) };
        let (seg, thick) = (step * lerp(0.15, 1.0, grown), lerp(0.4, 1.0, grown));
        for k in 0..n {
            d = (d + rng.dir() * 0.10).normalize();
            // The last piece is torn and still thick: the thin end fell off long ago.
            nodes.push(Node { dead: lerp(7.0, 3.6, k as f32 / n as f32) * thick, torn: k + 1 == n, ..node(nodes[at].p + d * seg, at) });
            at = nodes.len() - 1;
            // Of its twigs only short snags are left.
            if k > 0 && k + 2 < n && rng.chance(0.4) {
                let e = (d * 0.6 + d.cross(Vec3::Y).normalize_or(Vec3::X) * if rng.chance(0.5) { 1.0 } else { -1.0 } + Vec3::Y * rng.range(-0.3, 0.3)).normalize();
                nodes.push(Node { torn: true, dead: 2.4 * thick, ..node(nodes[at].p + e * seg * 0.7, at) });
            }
        }
        sign(&mut names, &nodes, Part::Dead, i);
    }
    // The outline above a place. Young ones are a cone, old ones nearly flat, with a few high and low sides.
    let roof = |q: Vec3| {
        let (r, a) = ((q.x.hypot(q.z) / wide).min(1.1), q.z.atan2(q.x));
        let lump = 0.045 * (2.0 * a + lumps[0]).sin() + 0.035 * (3.0 * a + lumps[1]).sin();
        h * lerp(1.0 - 0.55 * r, 0.985 - 0.17 * r.powi(3) - (0.04 - lump) * r.min(1.0), age)
    };
    // A place too high moves in towards the stem, not only down. Otherwise its limb would climb over the roof and hang.
    let under = |mut q: Vec3, gap: f32| {
        for _ in 0..120 {
            if q.y <= roof(q) - h * gap { break }
            q = Vec3::new(q.x * 0.985, q.y - h * 0.0008, q.z * 0.985);
        }
        q.with_y(q.y.min(roof(q) - h * gap))
    };
    // Where the needles are: flat plates, each on its own limb, with its radius.
    let mut plates: Vec<(Vec<usize>, f32, Part, usize)> = vec![];
    let plate = |rng: &mut Rng, big: f32| h * big * lerp(0.55, 1.0, age) * rng.range(0.80, 1.22);
    // Fourteen years of limbs. An old tree keeps nine to twelve heavy ones: the others never grew strong, and lie well apart.
    for k in 0..YEARS {
        let (shift, from_age, other, turn, mut rng) = limb(k);
        let t = ((k as f32 + shift * lerp(0.15, 1.0, age)) / (YEARS - 1) as f32).clamp(0.0, 1.0);
        let y = h * lerp(bare, end - 0.01, t);
        // The ring of a young tree: four to six even limbs from one place. One after the other dies back.
        let mut yr = own(Part::Ring, k);
        let ring = 4 + (yr.f() * 2.6) as usize;
        let first = yr.f() * std::f32::consts::TAU;
        for i in 0..ring {
            let mut yr = own(Part::Ring, YEARS + k * 8 + i);
            let gone = yr.range(0.30, 0.75);
            let left = 1.0 - since(gone - 0.28, gone);
            let a = first + (i as f32 + yr.range(-0.15, 0.15) * (1.0 + 2.0 * age)) * std::f32::consts::TAU / ring as f32;
            let len = (wide * (1.0 - t).powf(0.80) * yr.range(1.0 - 0.10 - 0.5 * age, 1.04)).max(h * 0.022) * left;
            let mut d = Vec3::new(a.cos(), lerp(-0.05, 1.1, t.powf(1.3)) + yr.range(-0.06, 0.06), a.sin()).normalize();
            if len < h * 0.004 { continue }
            let mut at = near(&nodes, &leaders[0], y);
            let steps = (len / step).ceil().clamp(1.0, 90.0) as usize;
            let seg = len / steps as f32;
            for s in 0..steps {
                let mut yr = own(Part::Ring, (1 + k * 8 + i) << 7 | s);
                d = (d + yr.dir() * lerp(0.07, 0.16, age) + Vec3::Y * (0.012 + 0.11 * (s as f32 / steps as f32).powi(2))).normalize();
                nodes.push(node(nodes[at].p + d * seg, at));
                at = nodes.len() - 1;
                if s + 1 < steps.max(3) && s > 0 {
                    for sg in [-1.0, 1.0] {
                        if yr.chance(0.22) { continue }
                        let left = (steps - s) as f32 / steps as f32;
                        let mut e = (d * 0.8 + d.cross(Vec3::Y).normalize_or(Vec3::X) * sg + Vec3::Y * yr.range(-0.12, 0.32)).normalize();
                        let mut b = at;
                        for _ in 0..((left * steps as f32 * 0.55) as usize).clamp(1, 6) {
                            e = (e + yr.dir() * 0.16 + Vec3::Y * 0.07).normalize();
                            nodes.push(node(nodes[b].p + e * seg * 0.8, b));
                            b = nodes.len() - 1;
                        }
                    }
                }
                sign(&mut names, &nodes, Part::Ring, (1 + k * 8 + i) << 7 | s);
            }
        }
        if weak(k) { continue }
        // From year to year one more limb gets heavy.
        let mut grown = since(from_age, from_age + 0.40);
        let mut stem = 0;
        if twin.is_some_and(|low| y > h * (low + 0.03)) && other {
            if leaders.len() < 2 { continue }
            stem = 1;
            grown *= second;
        }
        let from = near(&nodes, &leaders[stem], y);
        let out = Vec3::new(turn.cos(), 0.0, turn.sin());
        // Some limbs win, some stay short. That makes the outline uneven.
        let luck = lerp(rng.range(0.78, 1.10), rng.range(0.40, 0.60), if rng.chance(0.22) { age } else { 0.0 });
        let mut r = (wide * luck * lerp((1.0 - t.powf(1.55)).max(0.0).powf(0.7), lerp(0.92, 0.55, t * t), age)).max(h * 0.03);
        // No limb climbs over the roof and hangs down again: it ends where the roof is still above it.
        while r > h * 0.03 && roof(out * r) - h * 0.03 < y - r * lerp(0.15, 0.0, age) { r *= 0.985 }
        r *= grown;
        let (lift, big, coin) = (rng.range(0.05, 0.42), plate(&mut rng, 0.092), rng.chance(0.5));
        if r < h * 0.012 { continue }
        let top = roof(out * r);
        let old = lerp(y + r * lift, top - h * 0.035, smoothstep(0.15, 0.85, t));
        let high = lerp(y + r * lerp(-0.15, 0.9, t.powf(1.45)), old, age);
        let goal = under(Vec3::new(nodes[from].p.x, 0.0, nodes[from].p.z) + out * r + Vec3::Y * lerp(y, high, grown), 0.03);
        let path = bough(&mut nodes, from, out + Vec3::Y * lerp(0.0, 0.9, t), goal, step, wild, &mut rng);
        sign(&mut names, &nodes, Part::Limb, k);
        if path.is_empty() { continue }
        // Near the tip of a young tree there is only room for small ones.
        let room = lerp((r / (wide * 0.5)).clamp(0.4, 1.0), 1.0, age) * lerp(0.4, 1.0, grown);
        plates.push((path.clone(), big * room, Part::Limb, k));
        let sg = if coin { 1.0 } else { -1.0 };
        // Close to the stem it forks: the second arm is nearly as strong.
        let mut rng = own(Part::Fork, k);
        let reach = r * rng.range(0.45, 0.65) * smoothstep(0.45, 0.65, r / wide) * since(0.30, 0.75);
        if rng.chance(0.75) && reach > h * 0.012 {
            let at = path[(path.len() as f32 * rng.range(0.22, 0.42)) as usize];
            let way = (out + out.cross(Vec3::Y) * sg * rng.range(0.6, 1.1)).normalize();
            let small = (reach / (r * 0.45)).min(1.0);
            let big = plate(&mut rng, 0.080) * lerp(0.4, 1.0, small);
            let q = under(nodes[at].p + way * reach + Vec3::Y * h * rng.range(0.05, 0.13) * small, 0.03);
            let arm = bough(&mut nodes, at, way + Vec3::Y * 0.5, q, step, wild, &mut rng);
            sign(&mut names, &nodes, Part::Fork, k);
            if !arm.is_empty() { plates.push((arm, big, Part::Fork, k)) }
        }
        // Side limbs carry plates of their own, a little higher or lower.
        for (j, v) in [0.46, 0.66, 0.84].into_iter().enumerate() {
            let mut rng = own(Part::Side, k * 4 + j);
            let small = if j == 0 { smoothstep(0.35, 0.55, r / wide) } else { 1.0 };
            let (gone, v) = (rng.chance(0.22), v + rng.range(-0.07, 0.07));
            let reach = r * rng.range(0.26, 0.46) * small;
            let big = plate(&mut rng, 0.070) * room * lerp(0.4, 1.0, small);
            if gone || reach < h * 0.006 { continue }
            let at = path[((path.len() - 1) as f32 * v) as usize];
            let way = (out.cross(Vec3::Y) * if j == 1 { sg } else { -sg } + out * rng.range(0.2, 0.9)).normalize();
            let q = under(nodes[at].p + way * reach + Vec3::Y * h * rng.range(0.0, 0.075) * small * grown, 0.03);
            let side = bough(&mut nodes, at, way + Vec3::Y * 0.4, q, step, wild, &mut rng);
            sign(&mut names, &nodes, Part::Side, k * 4 + j);
            if !side.is_empty() { plates.push((side, big, Part::Side, k * 4 + j)) }
        }
    }
    // The shoot of this year. Old trees hardly grow any more.
    let shoot = step * 0.8 * (1.0 - since(0.15, 0.45));
    if shoot > step * 0.05 {
        let mut at = *leaders[0].last().unwrap();
        for _ in 0..2 { nodes.push(node(nodes[at].p + Vec3::Y * shoot, at)); at = nodes.len() - 1 }
        sign(&mut names, &nodes, Part::Top, 0);
    }
    // What is left of each leader splits into a few arms under the roof.
    let split = since(0.30, 0.70);
    for (l, leader) in leaders.iter().enumerate() {
        let top = *leader.last().unwrap();
        let mut rng = own(Part::Top, 1 + l);
        let cap = plate(&mut rng, 0.055) * since(0.10, 0.45);
        if cap > h * 0.008 { plates.push((vec![top], cap, Part::Top, 1 + l)) }
        if split <= 0.0 { continue }
        for i in 0..if twin.is_some() { 2 } else { 3 } {
            let mut rng = own(Part::Arm, l * 4 + i);
            let turn = spin + 1.0 + l as f32 + i as f32 * 2.1 + rng.normal() * 0.3;
            let out = Vec3::new(turn.cos(), 0.0, turn.sin());
            let big = plate(&mut rng, 0.080) * lerp(0.4, 1.0, split);
            let q = nodes[top].p + out * wide * rng.range(0.12, 0.34) * age * split;
            let q = q.with_y(lerp(nodes[top].p.y, (roof(q) - h * rng.range(0.035, 0.07)).max(nodes[top].p.y + h * 0.02), split));
            let path = bough(&mut nodes, top, out * 0.5 + Vec3::Y, q, step, wild, &mut rng);
            sign(&mut names, &nodes, Part::Arm, l * 4 + i);
            if !path.is_empty() { plates.push((path, big, Part::Arm, l * 4 + i)) }
        }
    }
    for (path, r, part, i) in plates {
        let mut rng = own(part, i | 1 << 19);
        let c = nodes[*path.last().unwrap()].p;
        let mut air = vec![];
        // A plate is a handful of tufts with air between them, so its rim is ragged and light falls through.
        for k in 0..6 {
            let mut rng = own(part, i | (k + 2) << 16);
            let a = (k as f32 + rng.f()) * 2.399;
            let far = r * (k as f32 / 5.0).sqrt() * rng.range(0.80, 1.15);
            let size = r * rng.range(0.26, 0.42);
            let tuft = c + Vec3::new(a.cos() * far, r * (0.34 * (1.0 - (far / r).powi(2)) + rng.range(-0.08, 0.16)), a.sin() * far);
            for _ in 0..(13.0 * (size / (h * 0.03)).powi(2)).clamp(5.0, 30.0) as u32 {
                let q = tuft + rng.dir() * size * Vec3::new(1.0, 0.62, 1.0) * rng.f().cbrt();
                // Nothing grows above the roof. Pushing it down instead would let it hang from the rim.
                if q.y < roof(q) + h * rng.range(0.0, 0.025) { air.push(q) }
            }
        }
        // Only the limb of this plate feeds it. So no green can start on dead wood.
        fill(&mut nodes, path, air, step * 0.8, h * bare * 0.8, 0.22, p.gnarl, &mut rng);
        sign(&mut names, &nodes, part, i | 1 << 19);
    }
    debug_assert_eq!(nodes.len(), names.len());
    (nodes, names)
}
/// A dead pine: one leader with whorls of limbs. The lower ones died first, in the shade, and left stubs.
fn dead_pine(p: &TreeParams, rng: &mut Rng) -> Vec<Node> {
    let h = p.height;
    let step = h * 0.020;
    let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
    let mut trunk = vec![0usize];
    let mut d = Vec3::Y;
    while nodes[*trunk.last().unwrap()].p.y < h * 0.985 && trunk.len() < 128 {
        d = (d + rng.dir() * 0.05 * (0.4 + p.gnarl) + Vec3::Y * 0.12).normalize();
        let l = *trunk.last().unwrap();
        nodes.push(Node { p: nodes[l].p + d * step, up: l, r: 0.0, torn: false, dead: 0.0 });
        trunk.push(nodes.len() - 1);
    }
    let foot = 0.42;
    let mut turn = rng.f() * 6.28;
    let mut i = (trunk.len() as f32 * 0.16) as usize;
    while i < trunk.len() - 1 {
        let y = nodes[trunk[i]].p.y / h;
        let t = (y - foot) / (1.0 - foot);
        let n = if t < 0.0 { 1 + rng.int(2) } else { 4 + rng.int(3) };
        for _ in 0..n {
            turn += 2.399 + rng.normal() * 0.35;
            let stub = t < 0.0;
            let len = if stub { h * rng.range(0.015, 0.09) } else { (h * p.spread * 0.5 * crown(TreeKind::Pine, t.max(0.03)) * rng.range(0.65, 1.12)).max(h * 0.03) };
            let rise = if stub { rng.range(-0.3, 0.2) } else { lerp(-0.12, 0.95, t.powf(1.4)) };
            let mut d = Vec3::new(turn.cos(), rise, turn.sin()).normalize();
            let mut at = trunk[i];
            let steps = ((len / step).ceil() as usize).min(64);
            for s in 0..steps.max(1) {
                d = (d + rng.dir() * 0.16 * (0.5 + p.gnarl) + Vec3::Y * 0.035).normalize();
                nodes.push(Node { p: nodes[at].p + d * step.min(len), up: at, r: 0.0, torn: false, dead: 0.0 });
                at = nodes.len() - 1;
                // Side shoots spread on both sides of the whorl.
                if !stub && s >= 1 && s + 1 < steps.max(3) {
                    for sg in [-1.0, 1.0] {
                        if rng.chance(0.25) { continue }
                        let left = (steps - s) as f32 / steps as f32;
                        let mut e = (d * 0.8 + d.cross(Vec3::Y).normalize_or(Vec3::X) * sg + Vec3::Y * rng.range(0.0, 0.4)).normalize();
                        let mut b = at;
                        for _ in 0..((left * steps as f32 * 0.55) as usize).clamp(1, 6) {
                            e = (e + rng.dir() * 0.2 + Vec3::Y * 0.07).normalize();
                            nodes.push(Node { p: nodes[b].p + e * step * 0.8, up: b, r: 0.0, torn: false, dead: 0.0 });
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
    fn new(stem: &[Vec3], h: f32, whorl: f32, seed: u32, lengths: &[f32; 65], border: f32) -> Self {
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
        let mut bands = vec![(border, 0)];
        let mut rng = Rng::new(seed as u64 ^ 0x812);
        let span = (h * 0.30).min(4.20);
        let change = (whorl - span * 0.6).max(border);
        let before = if whorl > 0. { change.min(top) } else { top };
        // At most 32 pairs per region, even for kilometre-scale input.
        for (start, finish, band) in [(border, before, 1), (change + span, top, 4)] {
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
            (i as f32 - 1. + (target - lengths[i - 1]) / (lengths[i] - lengths[i - 1])) * border / 64.
        } else {
            bark::CHEST * border / 2.5
        };
        Self { axis, bands, chest }
    }

    fn rings(
        &self,
        stem: &[(Vec3, f32)],
        h: f32,
        foot: &Foot,
        level: usize,
        silver: bool,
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
                } else if silver && band == 0 && pin > n / 2 && j <= pin {
                    // Keep the same samples on the roots as the trunk grows.
                    // The remaining rings bridge the gap to the bark seam.
                    let root = (foot.top * foot.base).min(0.72 * self.chest);
                    let k = n / 2;
                    if j <= k {
                        root * (j as f32 / k as f32).powf(1.6)
                    } else {
                        lerp(root, self.chest, (j-k) as f32 / (pin-k) as f32)
                    }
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
                let mut center = a.lerp(b, t);
                if silver && band == 0 {
                    let bend = smoothstep(2. * foot.base, 6. * foot.base, height);
                    center.x *= bend;
                    center.z *= bend;
                }
                pts.push((center, lerp(r, s, t)));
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
fn leader_uv(m: &mut MeshData, ys: &[f32], sides: usize, joins: &[Join], oak: bool, lengths: &[f32;65], silver: bool) {
    let row = sides + 1;
    let cap = m.pos.len() - 1;
    for (i, pair) in joins.windows(2).enumerate() {
        let (a, Join {ring:b, band, length}) = (pair[0].ring, pair[1]);
        for ring in a..=b {
            let t = (ys[ring] - ys[a]) / length;
            let t = if i == 0 {
                -ys[ring] / length.max(0.625) * 0.25
            } else if band == 0 && oak && lengths[64]>0. {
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
                let wave = (ys[ring] - joins[2].length).max(0.);
                let u = u + 0.042 * wave.sin() * (std::f32::consts::TAU * u).sin();
                let u = if silver && band > 0 {
                    bark::birch_u(joins.len().saturating_sub(3).div_ceil(2), (i-2)/2, u)
                } else { u };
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

// Broadleaf growth uses a fixed fraction of tree height for each step.
// Replay the first crown at sapling scale below today's living limbs. Its
// branch angles and spacings come from this tree, including empty sectors.
fn sapling_sites(
    skin: &MeshData,
    p: &TreeParams,
    limbs: &[Vec<usize>],
    nodes: &[Node],
    age: u32,
    border: f32,
    scars: &mut Vec<bark::Scar>,
) {
    if age < 24 {
        return;
    }
    let leader = &limbs[0];
    let mut sites: Vec<_> = limbs[1..]
        .iter()
        .filter(|l| leader.contains(&l[0]))
        .collect();
    sites.sort_by(|a, b| nodes[a[0]].p.y.total_cmp(&nodes[b[0]].p.y));
    let scale = (4.6 / p.height).min(0.50);
    let base = 0.5 * p.height * p.girth;
    let ceiling = sites.first().map_or(0., |l| nodes[l[0]].p.y).min(border);
    let mut used: Vec<(f32, f32)> = Vec::new();
    let beech = p.kind == TreeKind::Beech;
    let limit = if beech { (age / 21).clamp(1, 5) as usize } else { 9 };
    for l in sites {
        let y = nodes[l[0]].p.y * scale;
        if y >= ceiling - 0.12 || used.len() >= limit {
            break;
        }
        let Some(ab) = leader
            .windows(2)
            .find(|ab| nodes[ab[0]].p.y <= y && nodes[ab[1]].p.y > y)
        else {
            continue;
        };
        let (a, b) = (nodes[ab[0]].p, nodes[ab[1]].p);
        let origin = a.lerp(b, (y - a.y) / (b.y - a.y));
        let d = nodes[l[(l.len() - 1).min(3)]].p - nodes[l[0]].p;
        let Some(dir) = Vec3::new(d.x, 0., d.z).try_normalize() else {
            continue;
        };
        let Some(uv) = bark::branch_exit(skin, origin, origin + dir * base * 5.) else {
            continue;
        };
        let radius = (nodes[l[1]].r * scale).min(0.023);
        if radius < (if !beech && age > 30 { 0.003 } else { 0.006 })
            || used.iter().any(|&(h, u)| {
                let du = (uv.x - u + 0.5).rem_euclid(1.) - 0.5;
                (h - y).hypot(du * base * std::f32::consts::TAU) < radius * 5.
            })
        {
            continue;
        }
        if let Some(scar) = bark::Scar::at(uv, radius, (l[1] as u32) | 0x80000000, age, border) {
            used.push((y, uv.x));
            scars.push(scar);
        }
    }
}

/// Retire only weak branches below the rising live crown.
fn prune_lower(
    skin: &MeshData,
    p: &TreeParams,
    limbs: &[Vec<usize>],
    nodes: &[Node],
    kids: &[Vec<usize>],
    load: &[f32],
    gone: &mut [bool],
    age:u32,
    border:f32,
) -> Vec<bark::Scar> {
    let mut scars = Vec::new();
    if age < 18 {
        return scars;
    }
    let crown = p.height
        * if p.kind == TreeKind::Birch {
            0.26
        } else {
            0.24
        };
    // Preserve major forks, keep the old load in the trunk and roots,
    // and never remove more than three percent of all terminal shoots.
    let mut remaining = (load[0] * 0.03).floor();
    for l in &limbs[1..] {
        let root = l[1];
        if !limbs[0].contains(&l[0])
            || nodes[l[0]].p.y >= crown
            || load[root] > remaining.min(4.)
            || nodes[root].r > nodes[l[0]].r * 0.23
        {
            continue;
        }
        let Some(uv) = l
            .windows(2)
            .find_map(|ab| bark::branch_exit(skin, nodes[ab[0]].p, nodes[ab[1]].p))
        else {
            continue;
        };
        let Some(scar) = bark::Scar::at(uv, nodes[root].r, root as u32, age, border) else {
            continue;
        };
        remaining -= load[root];
        let mut stack = vec![root];
        while let Some(i) = stack.pop() {
            gone[i] = true;
            stack.extend(kids[i].iter().copied());
        }
        scars.push(scar);
        if remaining < 1. || scars.len() >= 12 {
            break;
        }
    }
    scars
}

/// Panics on invalid dimensions. For external input call [TreeParams::validate] first.
pub fn generate_tree(p: &TreeParams) -> TreeAsset {
    generate_tree_inner(p, true)
}

/// How many sprays the crown would like. The card count stops growing at 9000 before the species
/// multiplier. Beyond that point only the area of each card grows.
fn demand(p: &TreeParams) -> f32 {
    let h = p.height;
    h * h * h * p.spread * p.spread * if p.kind == TreeKind::Pine { 15.0 } else { 7.5 }
}
/// How much larger than usual the cards of a tall oak are. Its pictures show leaves that much smaller.
pub(super) fn oak_scale(p: &TreeParams) -> f32 {
    if p.kind == TreeKind::Oak { (demand(p) / 9000.).cbrt().clamp(1., 2.1) } else { 1. }
}
fn generate_tree_inner(p: &TreeParams, carve_detail: bool) -> TreeAsset {
    p.validate().expect("invalid tree parameters");
    let clock = Clock::start();
    let mut rng = Rng::new(p.seed as u64 ^ 0x7ee5);
    let age = p.ripe();
    let alive = p.kind == TreeKind::Pine && !p.dead;
    let silver = p.kind == TreeKind::Birch && !p.dead;
    // Only live pines name their nodes.
    let (mut nodes, names) = if alive { live_pine(p, age) } else if p.kind == TreeKind::Pine { (dead_pine(p, &mut rng), vec![]) } else if p.kind == TreeKind::Oak && !p.dead { (live_oak(p, &mut rng), vec![]) } else if silver { (birch::grow(p), vec![]) } else { (broad(p, &mut rng), vec![]) };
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
    let oak = p.kind == TreeKind::Oak && !p.dead;
    let power = load[0].max(2.0).ln() / (base / tip).ln();
    for i in 0..nodes.len() {
        nodes[i].r = tip * load[i].powf(1.0 / power);
        // The few limbs of an old pine have grown for a century longer than their twigs.
        if age > 0.0 { nodes[i].r *= 1.0 + 0.45 * age * smoothstep(6.0, 40.0, load[i]) * smoothstep(0.55, 0.25, load[i] / load[0]) }
    }
    let stem = if oak || silver { stem_of(&nodes) } else { 0 };
    if silver { birch::taper(&mut nodes, stem, p, &load, &kids) }
    if oak { oak_wood(&mut nodes, &load, stem) }
    if !p.dead {
        for node in &mut nodes {
            if node.torn { node.r = tip * 1.85 }
            if node.dead > 0.0 { node.r = tip * node.dead }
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
    // The way on is the heaviest child. On an oak a big limb can carry more than the rest of the stem, but the stem stays the stem.
    let next = |at: usize| if at + 1 < stem { Some(at + 1) } else { kids[at].iter().copied().max_by(|a, b| load[*a].total_cmp(&load[*b])) };
    // Steps make corners; growing wood does not.
    // An oak is the exception: its limbs keep their kinks.
    let soft = if oak { 0.12 } else if silver { 0.41 } else { 0.5 };
    for _ in 0..if oak { 1 } else if silver { 3 } else { 2 } {
        let old: Vec<Vec3> = nodes.iter().map(|n| n.p).collect();
        for i in 1..nodes.len() {
            // On slender birch axes a heavy side shoot can turn almost
            // square to the advancing tip. Round along the continuation.
            let onward = if silver && i >= stem {
                let axis = (old[i] - old[nodes[i].up]).normalize_or(Vec3::Y);
                let score = |j:usize| axis.dot((old[j]-old[i]).normalize_or(axis)) + 0.48*load[j]/load[i];
                kids[i].iter().copied().max_by(|a,b| score(*a).total_cmp(&score(*b)))
            } else { next(i) };
            if let Some(k) = onward {
                nodes[i].p = old[i] * (1.0 - soft) + (old[nodes[i].up] + old[k]) * (soft * 0.5);
            }
        }
    }
    if silver { birch::elbows(&mut nodes, stem) }
    // Follow the thickest child for as long as there is one; every other child starts a limb.
    let mut limbs: Vec<Vec<usize>> = vec![];
    let mut start: Vec<(usize, Option<usize>)> = vec![(0, None)];
    while let Some((i, from)) = start.pop() {
        let mut l: Vec<usize> = from.into_iter().collect();
        let mut at = i;
        loop {
            l.push(at);
            let Some(best) = next(at) else { break };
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
    let paper = !p.dead && matches!(p.kind, TreeKind::Beech | TreeKind::Birch);
    let paired = oak || paper;
    let grown = live_pine || (oak && !p.dead) || paper;
    let bark_width = p.bark_size.unwrap_or(if grown && !paper { p.texture_size.saturating_mul(2).min(2048) } else { p.texture_size });
    let bark_width = if grown { bark_width.clamp(256,if paper {1024} else {4096}).next_power_of_two() } else { bark_width };
    // A field oak can reach the mature bark stage at 66 cm and keep
    // adding girth afterwards. The crown age control still belongs to pine.
    let years = if paper {
        p.age.filter(|a| a.is_finite()).map(|a| (8. + 112.*a.clamp(0.,1.)).round() as u32)
            .unwrap_or_else(|| bark::age(p.kind==TreeKind::Birch, 2.*base).max(8))
    } else {0};
    let bark_age = if paper { (years as f32-8.)/112. } else if oak {
        p.age.filter(|a| a.is_finite()).unwrap_or((2. * base - 0.05) / 0.61).clamp(0., 1.)
    } else { age };
    let bark_params = SheetParams { relief: if p.kind == TreeKind::Pine && !p.dead { 0.62 } else { 1.0 }, material: Material::Bark(Bark { tree: p.kind, age: if grown {bark_age} else {smoothstep(0.08, 0.9, base * 2.0).max(0.25)}, dead: p.dead as u32 as f32, tint: p.tint }), metres: Vec2::new(1.0, 1.0), seed: p.seed, texture_size: bark_width, growth: Growth { moss: p.moss, soil: 0.0, drips: 0.0, ..Default::default() }, ..Default::default() };
    let tile = bark_params.metres;
    // The stem's own frame: every level starts its bark at the same side.
    let side = basis(Vec3::Y).0;
    let foot = {
        // A limb pulls with its thickness and its reach. The lean of the stem pulls too.
        let turn = |v: Vec3| v.dot(Vec3::Y.cross(side)).atan2(v.dot(side));
        let pulls = if silver { vec![(turn(birch::lean(p)), 1.)] } else {
            let mut pulls: Vec<(f32, f32)> = limbs[1..].iter().filter(|l| limbs[0].contains(&l[0])).map(|l| {
                let away = l.iter().map(|i| nodes[*i].p - nodes[l[0]].p).max_by(|a, b| a.x.hypot(a.z).total_cmp(&b.x.hypot(b.z))).unwrap();
                (turn(away), away.x.hypot(away.z) * nodes[l[1]].r.powi(2))
            }).collect();
            let lean = nodes[limbs[0][limbs[0].len() / 2]].p;
            pulls.push((turn(lean), lean.x.hypot(lean.z) * base * base));
            pulls
        };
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
    let lengths = if grown && oak { foot.bark_lengths() } else if paper { bark::paper_lengths(&foot) } else { [0.;65] };
    let leader = grown.then(|| {
        let stem: Vec<_> = limbs[0].iter().map(|&i| nodes[i].p).collect();
        Leader::new(&stem,h,whorl,p.seed,&lengths,foot.bark_end(oak))
    });
    // Which limb each node belongs to, not counting where it only starts.
    let mut home = vec![0; nodes.len()];
    for (k, l) in limbs.iter().enumerate() { for i in &l[(k > 0) as usize..] { home[*i] = k } }
    let bends = if silver { birch::bends(&limbs,&nodes,&load,h) } else { vec![] };
    let wood = |level: usize, bark: Option<&Sheet>, gone:&[bool]| {
        let face = Surface::new(&foot);
        let mut m = MeshData::default();
        // From the middle distance on, clouds hide the twigs of a live oak.
        let thin = [0.0, tip * if p.kind == TreeKind::Oak && !p.dead { 2.6 } else { 1.9 }, tip * 5.0][level];
        let mut stem_indices = 0;
        // The limbs as this level draws them, with their number of sides.
        let mut drawn: Vec<(Vec<(Vec3, f32)>, u32)> = vec![(vec![], 0); limbs.len()];
        for (k, l) in limbs.iter().enumerate() {
            if k != 0 && bark.is_none() {break}
            if paper && k != 0 && gone[l[1]] {continue}
            let r0 = nodes[l[if k == 0 { 0 } else { 1 }]].r;
            // A very small tree is thinner than the limit for twigs, but its leader always stays.
            let thin = if k == 0 { thin.min(r0 * 0.5) } else { thin };
            // Stubs of the stem only. The short snags on a dead limb are torn too, and keep the length and the thickness they grew with.
            let stub = live_pine && k != 0 && nodes[l[1]].torn && nodes[l[1]].dead == 0.0;
            // The shaped stub starts at 3.2 tips or thicker, not the
            // provisional 1.85 tips assigned during growth.
            let radius = if stub { 3.2 * tip } else { r0 };
            if silver && k > 0 && (level == 2 || (level == 1 && load[l[1]] < 12.)) {continue}
            if radius < thin && !(grown && k == 0) { continue }
            let mut pts: Vec<(Vec3, f32)> = l.iter().enumerate().map(|(j, i)| (nodes[*i].p, if j == 0 && k > 0 { (r0 * 1.25).min(nodes[*i].r * 0.9) } else { nodes[*i].r })).collect();
            if silver && level == 0 && k > 0 && pts.len() == 3 && load[l[1]] == 1. {
                // Save the middle ring only where it lies inside the
                // straight branch. The bark still encloses its buds.
                let (a,b,c) = (pts[0].0,pts[1].0,pts[2].0);
                let axis = c-a;
                let t = ((b-a).dot(axis)/axis.length_squared().max(1e-12)).clamp(0.,1.);
                if b.distance(a.lerp(c,t)) < 0.7*pts[1].1 { pts.remove(1); }
            }
            if silver && level == 0 && k > 0 {
                pts=birch::round(&pts,l,&bends);
            }
            if stub {
                // Reshape only the dead wood, after growth. Keep the random
                // sequence and the attachments of all live shoots unchanged.
                let mut r = Rng::new((p.seed as u64) << 32 | names[l[1]] as u64);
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
            // The limbs of a live oak bend in arcs, with as many rings as before.
            if oak && !p.dead && k > 0 && pts.len() > 2 {
                let n = pts.len();
                let from = nodes[l[0]].r;
                // Its open end hides inside its parent: on the line this level draws it along, and thinner than the parent's flat sides.
                let (parent, sides) = &drawn[home[l[0]]];
                if let Some((at, r)) = seat(parent, pts[0].0) {
                    pts[0] = (at, pts[0].1.min(r * 0.85 * (std::f32::consts::PI / *sides as f32).cos()));
                }
                pts = rounded(&pts);
                fewer(&mut pts, (n - 1).div_ceil([1, 2, 4][level]) + 1, if limbs[0].contains(&l[0]) && level == 0 { from + 0.45 } else { 0.0 });
                if level == 0 && home[l[0]] > 0 && pts[0].1 > 0.025 { collared(&mut pts, &drawn[home[l[0]]].0) }
            } else if level > 0 && !(grown && k == 0) {
                // Fewer rings where a limb runs straight.
                let every = [1, 2, 4][level];
                let n = pts.len();
                pts = pts.into_iter().enumerate().filter(|(i, _)| i % every == 0 || i + 1 == n).map(|p| p.1).collect();
            }
            if !(silver && k == 0) && radius >= thin && pts.last().unwrap().1 < thin { let keep = pts.iter().position(|p| p.1 < thin).unwrap().max(1) + 1; pts.truncate(keep) }
            let mut distances=vec![];
            let mut joins = Vec::new();
            if grown && k == 0 {
                (pts, joins,distances) = leader.as_ref().unwrap().rings(&pts, h, &foot, level, silver);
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
            let sides = [(if oak && !p.dead && k > 0 { 3.0 } else { 4.0 } + 11.0 * (r0 / base).sqrt() + if k == 0 { 13.0 } else { 0.0 }) as u32, (3.0 + 7.0 * (r0 / base).sqrt() + if k == 0 { 4.0 } else { 0.0 }) as u32, if k == 0 { 6 } else { 3 }][level].min(32);
            let sides = if silver && k > 0 {
                if level > 0 || load[l[1]] < 9. {3} else {5}
            } else if silver && level == 2 { 3 } else if silver && level == 1 { sides - 1 } else {sides};
            // Trade facets for the vertical wraps on long distant trunks.
            let sides = if stub && level == 1 { 3 }
                else if !silver && level == 2 && joins.len() > 16 { 4 }
                else { sides };
            if oak && !p.dead { drawn[k] = (pts.clone(), sides) }
            let end = !stub && nodes[*l.last().unwrap()].torn && pts.last().unwrap().1 > tip * 1.5;
            let start = m.pos.len();
            let indices = m.idx.len();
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
                    leader_uv(&mut m, &distances, sides as usize, &joins, paired, &lengths, silver);
                } else {
                    let stem = if limbs[0].contains(&l[0]) { stem_indices } else { 0 };
                    bark::limb(&mut m, stem, start, indices, sides as usize, &pts, paired, base, foot.bark_end(oak), whorl, if silver {bark::socket_key(p.seed,l[0])} else {p.seed ^ l[1] as u32}, silver);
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
                if !paper { bark::carve(&mut m, bark.unwrap(), oak, base, foot.bark_end(oak), &pts, &distances, carve_detail && level == 0); }
                stem_indices = m.idx.len();
            }
        }
        m
    };
    let mut brows=vec![];
    let scars=if paper {
        let skin=wood(0,None,&gone);
        if silver {
            // Once the last twigs have withdrawn into the lower trunk,
            // drop the entire little spur, including its winter cards.
            let mut reach=vec![0.0f32;stem];
            let mut at=vec![0;nodes.len()];
            for i in stem..nodes.len() {
                let j=nodes[i].up;
                let root=if j<stem {j} else {at[j]};
                at[i]=root;
                reach[root]=reach[root].max(nodes[i].p.distance(nodes[root].p));
            }
            for i in stem..nodes.len() {
                let root=at[i];
                if nodes[root].p.y<0.20*h && reach[root]<3.*nodes[root].r {gone[i]=true}
            }
        }
        let mut scars=prune_lower(&skin,p,&limbs,&nodes,&kids,&load,&mut gone,years,foot.bark_end(false));
        sapling_sites(&skin,p,&limbs,&nodes,years,foot.bark_end(false),&mut scars);
        if silver {
            let pairs=leader.as_ref().unwrap().bands.len()/2;
            for l in &limbs[1..] {
                let root=l[0];
                if root>=stem || gone[l[1]] {continue}
                let key=bark::socket_key(p.seed,root);
                if !bark::split_skin(key) {continue}
                if let Some(brow)=l.windows(2).find_map(|w|bark::brow(&skin,nodes[w[0]].p,nodes[w[1]].p,nodes[root].r,nodes[l[1]].r,key,pairs)) {
                    brows.push(brow);
                }
            }
        }
        if p.kind == TreeKind::Beech || silver {
            for l in limbs[1..].iter().filter(|l| !gone[l[1]] && limbs[0].contains(&l[0]) && nodes[l[0]].p.y < foot.bark_end(false)).take(24) {
                if silver && !bark::split_skin(bark::socket_key(p.seed,l[0])) {continue}
                if let Some(uv) = l.windows(2).find_map(|ab| bark::branch_exit(&skin,nodes[ab[0]].p,nodes[ab[1]].p)) {
                    if let Some(site) = bark::Scar::live(uv,nodes[l[1]].r,l[1] as u32,foot.bark_end(false)) {
                        scars.push(site);
                    }
                }
            }
        }
        scars
    }else{Vec::new()};
    let leafage = match p.kind { TreeKind::Pine => Leafage::Pine, TreeKind::Oak => Leafage::Oak, TreeKind::Beech => Leafage::Beech, TreeKind::Birch => Leafage::Birch };
    let full = !p.dead && p.leaves > 0.0;
    // Sprigs sit on wood that is thin enough to be young.
    let young: Vec<usize> = (1..nodes.len()).filter(|&i| {
        !gone[i] && !nodes[i].torn && if p.kind == TreeKind::Pine {
            load[i] <= 2.5 && nodes[i].dead == 0.0
        } else {
            // An oak drops the leaves inside its crown, where no light comes. Only the last twigs keep them.
            load[i] <= if p.kind == TreeKind::Oak { 2.0 } else { 5.0 } && nodes[i].dead == 0.0 && nodes[i].p.y > h * if p.kind == TreeKind::Oak { 0.07 } else { 0.12 }
        }
    }).collect();
    let mid = young.iter().map(|i| nodes[*i].p).sum::<Vec3>() / young.len().max(1) as f32;
    let rim = young.iter().map(|i| nodes[*i].p.distance(mid)).fold(0.1, f32::max);
    let demand = demand(p);
    let oak_scale = oak_scale(p);
    let (mut curtain, fans) = if silver { birch::curtain(p,&nodes,&young,&load,mid,demand,&give,stem,&bends) } else { Default::default() };
    let mut leaves = |level: usize| {
        if silver { return std::mem::take(&mut curtain[level]) }
        let mut m = MeshData::default();
        if !full || young.is_empty() { return m }
        let mut span = leafage.span();
        if p.kind == TreeKind::Pine && level == 1 { span.x *= 1.13 }
        // Enough sprigs for the space the crown fills, whatever the tree's size.
        let want = demand.clamp(700.0, 9000.0);
        let share = if p.kind == TreeKind::Pine && level == 1 { 0.375 } else { [1.0, 0.36, 0.11][level] };
        let natural = (demand / want).max(1.0).cbrt() * if p.kind == TreeKind::Pine { 1.25 } else { 1.35 };
        // A spray never outgrows the crown of a seedling.
        let natural = if alive { natural.min(0.30 * h / span.y) } else { natural };
        // Fewer but larger cards cover the same sky.
        let big = natural * (1.0 / share as f32).powf(0.44);
        // Old pines let the light through.
        let want = (want * p.leaves * if p.kind == TreeKind::Oak { 0.86 } else { lerp(1.0, 0.80, age) }).min(36000.0);
        // The sprays of a live pine belong to their twig, so they stay in place when another twig comes or goes. Other trees draw a twig for each.
        let sprays: Vec<(usize, Rng)> = if alive {
            let each = want / young.len() as f32;
            young.iter().flat_map(|&i| {
                let n = (each + unit(hash_u32(names[i] ^ 0x51ed))) as u32;
                (0..n).map(move |j| (i, j))
            }).map(|(i, j)| (i, Rng::new((p.seed as u64) << 32 | hash_u32(names[i] ^ (j + 1).wrapping_mul(0x9e37_79b9)) as u64))).collect()
        } else {
            (0..want as u32).map(|j| { let mut r = Rng::new((p.seed as u64) << 20 ^ j as u64); (young[r.int(young.len())], r) }).collect()
        };
        for (i, mut r) in sprays {
            if r.f() > share { continue }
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
                    s * [1.10, 0.86, 0.97][level] * lerp(1.0, reach, rim)
                },
                _ => s,
            };
            let sky = lerp(0.35, 1.0, smoothstep(0.25, 0.95, away.length() + 0.25 * away.y));
            let g = give(at);
            let soft = away.normalize_or(Vec3::Y) * 1.1 + Vec3::Y * 0.25;
            // A far pine is a dark soft mass: its few cards must not flash one by one.
            let soft = if p.kind == TreeKind::Pine && level > 0 { soft * 1.1 } else { soft };
            let wind = [g, g + 0.02 * s];
            if p.kind == TreeKind::Oak {
                // A small group of ageing leaves belongs to one twig, not every spray.
                let slot = if hash_u32(i as u32 ^ p.seed) % 90 == 0 && r.chance(0.42) { 0 } else { 1 + r.int(if level == 0 { NEAR } else { SLOTS - NEAR } - 1) };
                let slot = if level == 0 { slot } else if oak_scale > 1. {
                    // Reserve the last three sprays for the largest cards.
                    NEAR + (level - 1) * 3 + r.int(3)
                } else { NEAR + slot };
                if level == 0 { folded(&mut m, at, along, front, span * s, slot, bend, soft, wind, sky) } else { card(&mut m, at, along, front, span * s, slot, bend, 1, soft, wind, sky) }
            } else if p.kind == TreeKind::Pine && level == 0 {
                // Cross two planes through each bud for the price of one bent card.
                let across = along.cross(front).normalize_or(basis(along).0);
                for face in [front, across] {
                    card(&mut m, at, along, face, span * s, r.int(NEAR), 0.08, 1, soft, wind, sky);
                }
            } else {
                // Close by, two crossed cards stand on each bud. Further away one of the two stays, so the light falls the same way.
                let front = if p.kind == TreeKind::Pine && r.chance(0.5) { along.cross(front).normalize_or(basis(along).0) } else { front };
                // Let the broader spray straddle its bud, measured on the card that stays.
                // Extending only outward would expand the whole silhouette.
                let at = if p.kind == TreeKind::Pine {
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
    // A repeating band has one history. Average its occurrences over
    // the complete leader so thinning a level never changes the samples.
    let diameter = |band: usize, t: f32| {
        let plan = leader.as_ref().unwrap();
        let (mut start, mut sum, mut count) = (0., 0., 0);
        for &(end, id) in &plan.bands {
            if id == band {
                let y = lerp(start, end, t);
                let i = plan.axis.partition_point(|&a| a < y).clamp(1, plan.axis.len() - 1);
                let f = ((y - plan.axis[i-1]) / (plan.axis[i] - plan.axis[i-1]).max(1e-6)).clamp(0., 1.);
                let r = |j: usize| nodes[limbs[0][j]].r;
                sum += 2000. * lerp(r(i-1), r(i), f);
                count += 1;
            }
            start = end;
        }
        if count == 0 { 2000. * base * 0.25 } else { sum / count as f32 }
    };
    let bark_sheet = || if grown {
        bark::bake(&bark_params, &foot, paired, p.tint, &lengths, h, &diameter, paper.then_some((p.kind == TreeKind::Birch,years,scars.as_slice())))
    } else { generate_sheet(&bark_params) };
    let (mut bark, tex) = rayon::join(bark_sheet, || (full || silver).then(|| paint_sprays(leafage, p.seed, p.texture_size.min(if full {4096} else {512}), p.tint, oak_scale, silver.then_some((!full,&fans)))));
    for brow in brows { brow.paint(&mut bark.tex.albedo,p.tint); }
    let lods: Vec<TreeLod> = (0..3).map(|l| TreeLod { wood: wood(l, Some(&bark),&gone), leaves: leaves(l), until: h * [1.6, 4.0, 9.0][l] }).collect();
    // Show only the buried wood a 20 degree slope can expose.
    let mut above = lods[1].wood.clone();
    above.pos.iter_mut().for_each(|p| p.y = p.y.max(-0.04 - 0.38 * p.x.hypot(p.z)));
    let whole = [(&above, &bark.tex), (&lods[0].leaves, tex.as_ref().unwrap_or(&bark.tex))];
    let far = FarTree::draw(&whole, p.texture_size.clamp(512,4096), &give);
    // The turning picture takes over from level 1 in a cross-fade. Made of the near tufts, a pine would look different and show the fade as speckle. The small leaves of an oak's far twigs keep their grain, where near sprays melt into patches.
    let whole = if matches!(p.kind, TreeKind::Pine | TreeKind::Oak) { [whole[0], (&lods[1].leaves, whole[1].1)] } else { whole };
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
            let plan = Leader::new(&stem, 1e9, whorl, 42, &[0.; 65], 2.5);
            assert!(plan.bands.len() <= 130);
            let foot = Foot::grow(TreeKind::Pine, 0., 1., &[], 42);
            let (p, _, axis) = plan.rings(&pts, 1e9, &foot, 0, false);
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
                let plan = Leader::new(&stem, h, if oak { 0. } else { h * 0.56 }, 11, &lengths, foot.bark_end(oak));
                let wood = stem.map(|p| (p, 0.31));
                for level in 0..3 {
                    let truncated = &wood[..4 - level];
                    let (pts, joins, axis) = plan.rings(truncated, h, &foot, level, false);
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
                    leader_uv(&mut m, &axis, 8, &joins, oak, &lengths, false);
                    if end >= plan.chest {
                        let j = axis.iter().position(|&x| x == plan.chest).unwrap();
                        let expected = bark::uv(oak,0,0.,bark::CHEST/2.5);
                        assert!((m.uv[j * 9].y - expected.y).abs() < 1e-5);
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
    #[test]
    fn no_green_starts_on_dead_wood() {
        for seed in 1..=8 {
            for age in [0.4, 0.6, 1.0] {
                let p = TreeParams::fit(TreeKind::Pine, 16.0, seed).aged(age);
                let (nodes, names) = live_pine(&p, age);
                assert_eq!(nodes.len(), names.len());
                for n in &nodes[1..] {
                    let up = &nodes[n.up];
                    assert!(!(up.torn || up.dead > 0.0) || n.torn || n.dead > 0.0, "seed {seed} at age {age}: a live twig on a dead limb at {}", n.p);
                }
                let mut each = names;
                each.sort_unstable();
                each.dedup();
                assert!(each.len() + 3 > nodes.len(), "seed {seed}: twigs share a name");
            }
        }
    }
    #[test]
    fn oak_limbs_have_kinks_and_never_turn_back() {
        for seed in 1..=400 {
            let mut rng = Rng::new(seed);
            let goal = Vec3::new(3.0, 1.5, 0.5) * rng.range(0.3, 1.5);
            let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
            crooked(&mut nodes, 0, goal, 0.3, &mut rng);
            assert!(nodes.last().unwrap().p.distance(goal) < 0.2, "limb {seed} misses its goal");
            assert!(nodes.windows(2).all(|n| n[1].p.distance(goal) < n[0].p.distance(goal)), "limb {seed} turns back");
            let ways: Vec<Vec3> = nodes.windows(2).map(|n| (n[1].p - n[0].p).normalize()).collect();
            let kinks: Vec<f32> = ways.windows(2).map(|w| w[0].dot(w[1]).clamp(-1.0, 1.0).acos().to_degrees()).collect();
            assert!(kinks.iter().all(|k| *k < 51.0), "limb {seed} has a hook: {kinks:?}");
            assert!(goal.length() < 1.5 || kinks.iter().any(|k| *k > 10.0), "limb {seed} is straight");
        }
    }
    #[test]
    fn an_oak_stem_tapers_smoothly_and_goes_up() {
        for h in [3.0, 5.0, 9.0, 12.0, 20.0] {
            for seed in 1..=20 {
                let p = TreeParams::fit(TreeKind::Oak, h, seed);
                let mut nodes = live_oak(&p, &mut Rng::new(seed as u64 ^ 0x7ee5));
                let (load, stem) = (leafless(&nodes).0, stem_of(&nodes));
                assert!(nodes[stem - 1].p.y > h * 0.75, "seed {seed}, {h} m: the stem ends at {:.2} m", nodes[stem - 1].p.y);
                for (n, l) in nodes.iter_mut().zip(&load) { n.r = l.powf(0.55) }
                oak_wood(&mut nodes, &load, stem);
                for i in 1..stem {
                    let (a, b) = (nodes[i - 1].r, nodes[i].r);
                    assert!(b <= a * 1.0001 && b > a * 0.72, "seed {seed}, {h} m: the stem goes from {a:.2} to {b:.2} in one step, at {:.2} m", nodes[i].p.y);
                }
                assert!((stem..nodes.len()).all(|i| nodes[i].r <= nodes[nodes[i].up].r), "seed {seed}, {h} m: wood thicker than what it grows from");
                // A young stem stands straight or leans gently, 17 degrees at most.
                let lean = nodes[stem - 1].p.x.hypot(nodes[stem - 1].p.z) / nodes[stem - 1].p.y;
                assert!(h > 5.0 || lean < 0.30, "seed {seed}, {h} m: the stem leans {lean:.2}");
            }
        }
    }
    #[test]
    fn no_oak_limb_turns_back_to_its_stem() {
        let mut worst = (0f32, 0, 0.0);
        for h in [5.0, 12.0, 20.0] {
            for seed in 1..=20 {
                let p = TreeParams::fit(TreeKind::Oak, h, seed);
                let nodes = live_oak(&p, &mut Rng::new(seed as u64 ^ 0x7ee5));
                let (load, stem) = (leafless(&nodes).0, stem_of(&nodes));
                let trunk: Vec<Vec3> = nodes[..stem].iter().map(|n| n.p).collect();
                // The farthest out this wood has been since it left the stem.
                let mut out = vec![0f32; nodes.len()];
                for i in stem..nodes.len() {
                    let here = off_axis(&trunk, nodes[i].p);
                    out[i] = out[nodes[i].up].max(here);
                    if load[i] < 8.0 { continue }
                    let back = (out[i] - here) / h;
                    if back > worst.0 { worst = (back, seed, h) }
                }
            }
        }
        // Without the limit the worst of these limbs came back by 8 percent of the height, with it by 5.3.
        assert!(worst.0 < 0.065, "seed {}, {} m: a limb comes back to its stem by {:.1} percent of the height", worst.1, worst.2, worst.0 * 100.0);
    }
    #[test]
    fn the_kinks_of_an_oak_limb_are_round() {
        let (mut sharp, mut before) = (0, 0);
        for seed in 1..=400 {
            let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
            crooked(&mut nodes, 0, Vec3::new(5.0, 0.4, 0.5), 0.34, &mut Rng::new(seed));
            let n = nodes.len();
            let old: Vec<(Vec3, f32)> = nodes.iter().enumerate().map(|(i, q)| (q.p, lerp(0.20, 0.08, i as f32 / n as f32))).collect();
            let mut pts = rounded(&old);
            fewer(&mut pts, n, 0.0);
            assert_eq!((pts.len(), pts[0].0, pts[n - 1].0), (n, old[0].0, old[n - 1].0));
            let corners = |v: &[(Vec3, f32)]| v.windows(3).filter(|w| (w[1].0 - w[0].0).angle_between(w[2].0 - w[1].0).to_degrees() > 30.0).count();
            sharp += corners(&pts);
            before += corners(&old);
            // Side shoots start at the old places, which must stay inside the wood.
            for (q, r) in &old {
                let near = pts.windows(2).map(|w| { let d = w[1].0 - w[0].0; q.distance(w[0].0 + d * ((*q - w[0].0).dot(d) / d.length_squared()).clamp(0.0, 1.0)) }).fold(f32::MAX, f32::min);
                assert!(near < r * 0.7, "seed {seed}: the limb moved {near:.3} m away, it is {r:.3} m thick");
            }
        }
        assert!(before > 400 && sharp * 20 < before, "{sharp} sharp corners of {before}");
    }
    #[test]
    fn no_piece_of_an_oak_limb_is_a_pipe() {
        let mut straight = 0;
        for seed in 1..=400 {
            let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
            crooked(&mut nodes, 0, Vec3::new(5.0, 0.4, 0.5), 0.34, &mut Rng::new(seed));
            // Five steps in a line are 1.7 m of pipe on a grown oak.
            straight += nodes.windows(6).filter(|n| {
                let d = (n[5].p - n[0].p).normalize();
                n.iter().all(|q| (q.p - n[0].p).cross(d).length() < 0.02)
            }).count();
            let mut pts: Vec<(Vec3, f32)> = nodes.iter().map(|n| (n.p, 0.1)).collect();
            let half = (pts.len() - 1).div_ceil(2) + 1;
            fewer(&mut pts, half, 0.0);
            assert_eq!(pts.len(), half);
            assert_eq!((pts[0].0, pts[half - 1].0), (nodes[0].p, nodes.last().unwrap().p));
        }
        assert!(straight < 40, "{straight} straight pieces on 400 limbs");
    }
    #[test]
    fn dead_pine_limbs_are_straight_and_far_apart() {
        let (mut pairs, mut close) = (0, vec![]);
        for seed in 1..=40 {
            for age in [0.6, 1.0] {
                let p = TreeParams::fit(TreeKind::Pine, 16.0, seed).aged(age);
                let (nodes, _) = live_pine(&p, age);
                let mut ways = vec![];
                for first in (1..nodes.len()).filter(|&i| nodes[i].dead > 0.0 && nodes[nodes[i].up].dead == 0.0) {
                    // Along the limb. Its snags are torn at their first piece, so the limb is the child that goes on, or the last torn one.
                    let (mut at, mut long) = (first, nodes[first].p.distance(nodes[nodes[first].up].p));
                    while let Some(next) = (at + 1..nodes.len()).rfind(|&i| nodes[i].up == at) {
                        long += nodes[next].p.distance(nodes[at].p);
                        at = next;
                    }
                    let chord = nodes[at].p - nodes[nodes[first].up].p;
                    assert!(nodes[at].torn, "seed {seed}: a dead limb with a whole tip");
                    assert!(chord.length() > long * 0.95, "seed {seed} at age {age}: a dead limb is bent, {:.2} of its length", chord.length() / long);
                    // No live wood but the stem is near its outer half. The stem comes first in the list, each node on the one before.
                    let half = nodes[at].p - chord * 0.4;
                    let stem = (1..nodes.len()).take_while(|&i| nodes[i].up == i - 1).count() + 1;
                    let next = nodes[stem..].iter().filter(|n| n.dead == 0.0 && !n.torn).map(|n| n.p.distance(half).min(n.p.distance(nodes[at].p))).fold(9.0, f32::min);
                    if next < 16.0 * 0.02 { close.push(format!("seed {seed} at age {age}: {next:.2} m")) }
                    ways.push(chord.with_y(0.0).normalize());
                }
                assert!(ways.len() <= 2);
                if let [a, b] = ways[..] {
                    pairs += 1;
                    assert!(a.dot(b) < -0.17, "seed {seed} at age {age}: two dead limbs on one side");
                }
            }
        }
        assert!(pairs > 10, "too few pairs to say anything");
        assert!(close.is_empty(), "live wood runs beside a dead limb: {}", close.join(", "));
    }
    /// The finished wood, piece by piece: every limb is a tube of its own.
    fn pieces(m: &MeshData) -> Vec<Vec<Vec3>> {
        let mut up: Vec<usize> = (0..m.pos.len()).collect();
        fn root(up: &mut [usize], mut i: usize) -> usize { while up[i] != i { up[i] = up[up[i]]; i = up[i] } i }
        for t in m.idx.chunks_exact(3) {
            for k in [1, 2] { let (a, b) = (root(&mut up, t[0] as usize), root(&mut up, t[k] as usize)); up[a] = b }
        }
        let mut all = std::collections::BTreeMap::<usize, Vec<Vec3>>::new();
        for i in 0..m.pos.len() { let r = root(&mut up, i); all.entry(r).or_default().push(m.pos[i]) }
        all.into_values().collect()
    }
    #[test]
    fn dead_wood_is_built_as_it_grew() {
        let found: Vec<(usize, Vec<String>)> = (1..=12u32).into_par_iter().flat_map(|seed| [0.6, 1.0].into_par_iter().map(move |age| {
            let p = TreeParams { leaves: 0.0, texture_size: 64, bark_size: Some(256), ..TreeParams::fit(TreeKind::Pine, 16.0, seed).aged(age) };
            let (nodes, _) = live_pine(&p, age);
            let stem = (1..nodes.len()).take_while(|&i| nodes[i].up == i - 1).count() + 1;
            let wood = pieces(&generate_tree_inner(&p, true).lods[0].wood);
            // What a piece is, by the grown node next to its far end: 0 the stem and its stubs, 1 dead, 2 live.
            let sort = |w: &Vec<Vec3>| {
                let far = *w.iter().max_by(|a, b| a.x.hypot(a.z).total_cmp(&b.x.hypot(b.z))).unwrap();
                let i = (1..nodes.len()).min_by(|a, b| nodes[*a].p.distance_squared(far).total_cmp(&nodes[*b].p.distance_squared(far))).unwrap();
                if nodes[i].dead > 0.0 { 1 } else if i < stem || nodes[i].torn { 0 } else { 2 }
            };
            let kinds: Vec<i32> = wood.iter().map(sort).collect();
            let (mut snags, mut bad) = (0, vec![]);
            // A snag is a torn end beside the piece that goes on.
            for i in (1..nodes.len()).filter(|&i| nodes[i].torn && nodes[i].dead > 0.0 && nodes.iter().skip(i + 1).any(|n| n.up == nodes[i].up)) {
                let (root, end) = (nodes[nodes[i].up].p, nodes[i].p);
                let grown = root.distance(end);
                // The piece that ends nearest to the end of the snag, and starts at its root.
                let long = wood.iter().filter(|w| w.iter().any(|q| q.distance(root) < 0.12))
                    .map(|w| w.iter().map(|q| q.distance(root)).fold(0.0, f32::max)).fold(f32::MAX, f32::min);
                snags += 1;
                if !(grown * 0.6..grown + 0.10).contains(&long) { bad.push(format!("seed {seed} at age {age}: a snag of {grown:.2} m is built {long:.2} m long")) }
            }
            // The outer half of the dead wood stays clear of live wood.
            let live: Vec<Vec3> = wood.iter().zip(&kinds).filter(|(_, k)| **k == 2).flat_map(|(w, _)| w.iter().copied()).collect();
            for (w, _) in wood.iter().zip(&kinds).filter(|(_, k)| **k == 1) {
                let at = |q: &Vec3| { let s = (1..stem).map(|i| nodes[i].p).min_by(|a, b| (a.y - q.y).abs().total_cmp(&(b.y - q.y).abs())).unwrap(); (q.x - s.x).hypot(q.z - s.z) };
                let reach = w.iter().map(at).fold(0.0, f32::max);
                let near = w.iter().filter(|q| at(q) > reach * 0.5).flat_map(|q| live.iter().map(move |l| l.distance(*q))).fold(f32::MAX, f32::min);
                if near < 0.15 { bad.push(format!("seed {seed} at age {age}: live wood {near:.2} m from dead wood")) }
            }
            (snags, bad)
        })).collect();
        assert!(found.iter().map(|f| f.0).sum::<usize>() > 10, "too few snags to say anything");
        let bad: Vec<&String> = found.iter().flat_map(|f| &f.1).collect();
        assert!(bad.is_empty(), "{bad:#?}");
    }
    #[test]
    fn no_oak_twig_is_a_bare_wire() {
        let mut bad = vec![];
        for seed in 1..=30 {
            for h in [6.0, 12.0, 20.0] {
                let p = TreeParams::fit(TreeKind::Oak, h, seed);
                let nodes = live_oak(&p, &mut Rng::new(seed as u64 ^ 0x7ee5));
                let (load, bare) = leafless(&nodes);
                let long = (1..nodes.len()).filter(|&i| nodes[i].dead == 0.0 && load[i] < 12.0).map(|i| bare[i]).fold(0.0, f32::max);
                if long > h * 0.12 { bad.push(format!("seed {seed}, {h} m: thin wood without a leaf for {long:.2} m")) }
                let from = nodes.iter().position(|n| n.dead > 0.0).map(|i| nodes[nodes[i].up].p);
                let stump = from.map_or(0.0, |q| nodes.iter().filter(|n| n.dead > 0.0).map(|n| n.p.distance(q)).fold(0.0, f32::max));
                if stump > h * 0.20 { bad.push(format!("seed {seed}, {h} m: a dead stump of {stump:.2} m")) }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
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

#[cfg(test)]
mod paper_tests {
    use super::*;

    #[test]
    fn a_cut_hits_the_mesh_uv_even_at_a_wrap() {
        let mut m = MeshData::default();
        m.pos.extend([Vec3::ZERO, Vec3::X, Vec3::Y]);
        m.uv.extend([Vec2::new(0.95, 0.8), Vec2::new(1., 0.8), Vec2::new(0.95, 0.6)]);
        m.idx.extend([0,1,2]);
        m.nrm=vec![Vec3::Z;3];
        m.tan=vec![Vec3::X.extend(-1.);3];
        let start=Vec3::new(0.4,0.25,-1.);
        let uv=bark::branch_exit(&m,start,start+Vec3::Z*2.).unwrap();
        assert!(uv.distance(Vec2::new(0.97,0.75))<1e-5);
        assert!(bark::branch_exit(&m,start,start+Vec3::Z*0.5).is_none());
    }

    #[test]
    fn thin_bark_has_one_bounded_sheet_for_all_levels() {
        for kind in [TreeKind::Beech, TreeKind::Birch] {
            let tree=generate_tree(&TreeParams{
                texture_size:128,bark_size:Some(4096),leaves:0.,
                ..TreeParams::fit(kind,16.,7)
            });
            let mut maps=tree.bark.tex;
            assert_eq!((maps.normal.size,maps.normal.height),(1024,1248));
            maps.compress();
            assert_eq!(maps.albedo.bytes()+maps.normal.bytes()+maps.orm.bytes(),5_112_432);
            for level in &tree.lods {
                assert!(level.wood.uv.iter().all(|uv| uv.is_finite()
                    && uv.min_element()>=0. && uv.max_element()<=1.));
            }
        }
    }
}
