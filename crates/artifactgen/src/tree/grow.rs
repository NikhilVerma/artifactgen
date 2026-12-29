use super::{far::*, foliage::*, *};
use crate::skin::{Bark, Growth, Material, Sheet, SheetParams, TreeKind, generate_sheet};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TreeParams {
    pub kind: TreeKind,
    /// Metres, from 0.3 to 150. `generate_tree` takes the nearest height it can grow.
    pub height: f32,
    /// Width of the crown as a share of the height.
    pub spread: f32,
    /// Trunk width at chest height as a share of the height.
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
    /// `None` takes it from the height, from 8 m (young) to 14 m (old). Only live pines use it.
    /// `aged` sets it together with the width and the stem that go with it. Setting it alone, or changing the height later, leaves those two as they are.
    pub age: Option<f32>,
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
        let tree = TreeParams { kind, height, spread, girth, dead: false, leaves: 1.0, gnarl, roots: 0.6, moss: 0.25, tint: Vec3::ONE, seed, texture_size: 1024, age: None };
        if kind == TreeKind::Pine { TreeParams { age: None, ..tree.aged(ripe(height)) } } else { tree }
    }
    /// The same pine at another age, from 0 (young) to 1 (old), with the crown and the stem that go with it. Dead pines and other trees stay as they are.
    pub fn aged(self, age: f32) -> TreeParams {
        if self.kind != TreeKind::Pine || self.dead { return self }
        let age = age.clamp(0.0, 1.0);
        let (spread, girth) = figure(age);
        TreeParams { age: Some(age), spread, girth, ..self }
    }
    /// The nearest size that can grow. Everything else stays as asked.
    fn grown_up(&self) -> TreeParams {
        let within = |v: f32, lo: f32, hi: f32, or: f32| if v.is_finite() { v.clamp(lo, hi) } else { or };
        let usual = TreeParams::fit(self.kind, 12.0, 0);
        TreeParams {
            height: within(self.height, 0.3, 150.0, usual.height),
            spread: within(self.spread, 0.02, 3.0, usual.spread),
            girth: within(self.girth, 0.002, 0.5, usual.girth),
            age: self.age.filter(|a| a.is_finite()),
            ..self.clone()
        }
    }
    fn ripe(&self) -> f32 {
        if self.kind != TreeKind::Pine || self.dead { return 0.0 }
        self.age.unwrap_or(ripe(self.height)).clamp(0.0, 1.0)
    }
    /// The same tree after it died: no leaves, half its limbs gone.
    pub fn dead(self) -> TreeParams {
        // A dead pine is an old one that lost its crown, whatever its height. A width or stem you chose yourself stays.
        let own = figure(self.ripe());
        if self.kind == TreeKind::Pine && !self.dead && (self.spread, self.girth) == own {
            return TreeParams { spread: 0.46, girth: 0.030, age: None, ..self }.wither()
        }
        self.wither()
    }
    fn wither(self) -> TreeParams {
        TreeParams { dead: true, leaves: 0.0, gnarl: (self.gnarl + 0.3).min(1.0), ..self }
    }
}
/// How old a pine of this height looks.
fn ripe(height: f32) -> f32 { smoothstep(8.0, 14.0, height) }
/// Width of the crown and of the stem of a live pine at this age.
fn figure(age: f32) -> (f32, f32) { (lerp(0.42, 0.60, age), lerp(0.021, 0.030, age)) }
pub struct TreeLod {
    pub wood: MeshData,
    /// Empty on a bare tree.
    pub leaves: MeshData,
    /// Draw this level up to this many metres away.
    pub until: f32,
}
pub struct TreeAsset {
    pub params: TreeParams,
    /// Living pines use a bark atlas matched to their UVs. For loose limbs,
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
    let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
    // The trunk: up to the first fork, and on through the crown for trees that keep a leader.
    let top = h * match p.kind { TreeKind::Oak => 0.34, TreeKind::Beech => 0.62, _ => 0.90 };
    let mut d = (Vec3::Y + Vec3::new(rng.normal(), 0.0, rng.normal()) * 0.06).normalize();
    while nodes.last().unwrap().p.y < top {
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
/// One leader with whorls of limbs. The lower ones died in the shade and left stubs.
fn pine(p: &TreeParams, rng: &mut Rng) -> Vec<Node> {
    let h = p.height;
    let step = h * 0.020;
    let mut nodes = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
    let mut trunk = vec![0usize];
    let mut d = Vec3::Y;
    while nodes[*trunk.last().unwrap()].p.y < h * 0.985 {
        d = (d + rng.dir() * 0.05 * (0.4 + p.gnarl) + Vec3::Y * 0.12).normalize();
        let l = *trunk.last().unwrap();
        nodes.push(Node { p: nodes[l].p + d * step, up: l, r: 0.0, torn: false, dead: 0.0 });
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
            let steps = (len / step).ceil() as usize;
            for s in 0..steps.max(1) {
                let lift = if live { 0.012 + 0.11 * (s as f32 / steps as f32).powi(2) } else { 0.035 };
                d = (d + rng.dir() * 0.16 * (0.5 + p.gnarl) + Vec3::Y * lift).normalize();
                nodes.push(Node { p: nodes[at].p + d * step.min(len), up: at, r: 0.0, torn: false, dead: 0.0 });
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
/// The stem is the first tube. Its rings run bottom to top. Double the
/// vertices at both changes of strip, so no triangle samples the gutter.
/// One repeat between the two rings carries the patchy change of colour.
fn pine_stem_uv(m: &mut MeshData, ys: &[f32], sides: usize, round: f32, joins: [f32; 2], lower: &[(f32, f32)]) {
    let row = sides + 1;
    let nearest = |y: f32| (0..ys.len()).min_by(|&a, &b| (ys[a] - y).abs().total_cmp(&(ys[b] - y).abs())).unwrap();
    let lo = nearest(joins[0]).clamp(1, ys.len() - 2);
    let hi = nearest(joins[1]).max(lo + 1);
    let along = |v: f32| v * 0.31 + 0.07 * (v * 2.1).sin();
    let bottom = lower.last().unwrap().1;
    let top = along(m.uv[hi * row].y);
    // Stay inside the ends of the transition tile so filtering cannot mix
    // orange into grey across the vertical repeat.
    let margin = 0.04;
    for (i, uv) in m.uv.iter_mut().enumerate() {
        let ring = i / row;
        let v = along(uv.y);
        let (strip, y) = if ring < lo {
            // Interpolate the same V between shared rings, even on the flare.
            let h = ys[ring];
            let j = lower.partition_point(|&(y, _)| y < h).clamp(1, lower.len() - 1);
            let ((a, u), (b, v)) = (lower[j - 1], lower[j]);
            (0, lerp(u, v, (h - a) / (b - a)) - bottom - margin)
        } else if ring < hi {
            (1, lerp(-margin, margin - 1.0, (ys[ring] - ys[lo]) / (ys[hi] - ys[lo])))
        } else {
            (2, v - top + margin - 1.0)
        };
        *uv = Vec2::new(SheetParams::pine_u(strip, uv.x / round), y);
    }
    for (ring, strip) in [(lo, 0), (hi, 1)] {
        let first = ring * row;
        let copy = m.pos.len();
        for i in first..first + row {
            let u = SheetParams::pine_u(strip, (i - first) as f32 / sides as f32);
            m.push(m.pos[i], m.nrm[i], Vec2::new(u, m.uv[i].y), m.tan[i], m.aux[i]);
        }
        for index in &mut m.idx[(ring - 1) * sides * 6..ring * sides * 6] {
            if *index as usize >= first { *index += (copy - first) as u32 }
        }
    }
}
pub fn generate_tree(p: &TreeParams) -> TreeAsset {
    let clock = Clock::start();
    let p = &p.grown_up();
    let mut rng = Rng::new(p.seed as u64 ^ 0x7ee5);
    let age = p.ripe();
    let alive = p.kind == TreeKind::Pine && !p.dead;
    // Only live pines name their nodes.
    let (mut nodes, names) = if alive { live_pine(p, age) } else if p.kind == TreeKind::Pine { (pine(p, &mut rng), vec![]) } else { (broad(p, &mut rng), vec![]) };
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
    let tip = (p.height * 0.00055).max(0.0035);
    let power = load[0].max(2.0).ln() / (base / tip).ln();
    for i in 0..nodes.len() {
        nodes[i].r = tip * load[i].powf(1.0 / power);
        // The few limbs of an old pine have grown for a century longer than their twigs.
        if age > 0.0 { nodes[i].r *= 1.0 + 0.45 * age * smoothstep(6.0, 40.0, load[i]) * smoothstep(0.55, 0.25, load[i] / load[0]) }
    }
    if p.kind == TreeKind::Pine && !p.dead {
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
    let bark_params = SheetParams { relief: if p.kind == TreeKind::Pine && !p.dead { 0.62 } else { 1.0 }, material: Material::Bark(Bark { tree: p.kind, age: smoothstep(0.08, 0.9, base * 2.0).max(0.25), dead: p.dead as u32 as f32, tint: p.tint }), metres: Vec2::new(1.0, 1.0), seed: p.seed, texture_size: p.texture_size, growth: Growth { moss: p.moss, soil: 0.0, drips: 0.0, ..Default::default() }, ..Default::default() };
    let tile = bark_params.metres;
    let lobes: Vec<(f32, f32)> = { let n = 4 + rng.int(3); (0..n).map(|i| ((i as f32 + rng.range(-0.25, 0.25)) / n as f32 * std::f32::consts::TAU, rng.range(0.55, 1.2))).collect() };
    // Only every fourth stem node survives at all three levels. Hang the
    // same two changes of bark on those nodes before simplifying the wood.
    let pine_joins = if p.kind == TreeKind::Pine && !p.dead {
        let stem = &limbs[0];
        let nearest = |y: f32| (0..stem.len()).step_by(4)
            .min_by(|&a, &b| (nodes[stem[a]].p.y - y).abs().total_cmp(&(nodes[stem[b]].p.y - y).abs())).unwrap();
        let lo = nearest(h * 0.54).max(4).min(stem.len() - 1);
        let bottom = nodes[stem[lo]].p.y;
        let hi = nearest(bottom + 1.5f32.min(h * 0.3)).max(lo + 4).min(stem.len() - 1);
        // Integrate distance over the unsimplified stem once. Recomputing
        // it from each tube's shorter chords shifts the bark even with
        // matching joins. Only store knots common to every level.
        let round = (std::f32::consts::TAU * base / tile.x).round().max(1.);
        let mut v = -0.6 * round / std::f32::consts::TAU;
        let mut lower = Vec::new();
        for j in 0..=lo {
            let node = &nodes[stem[j]];
            if j > 0 {
                let prev = &nodes[stem[j - 1]];
                let radius = (0.5 * (node.r + prev.r)).max(0.25 * base);
                v -= node.p.distance(prev.p) * round / (std::f32::consts::TAU * radius);
            }
            if j % 4 == 0 || j == lo {
                lower.push((node.p.y, 0.43 * v + 0.07 * (2.1 * v).sin()));
            }
        }
        Some(([bottom, nodes[stem[hi]].p.y], lower))
    } else { None };
    let wood = |level: usize| {
        let mut m = MeshData::default();
        let thin = [0.0, tip * 1.9, tip * 5.0][level];
        for (k, l) in limbs.iter().enumerate() {
            let r0 = nodes[l[if k == 0 { 0 } else { 1 }]].r;
            let stub = pine_joins.is_some() && k != 0 && nodes[l[1]].torn;
            // The shaped stub starts at 3.2 tips or thicker, not the
            // provisional 1.85 tips assigned during growth.
            let radius = if stub { 3.2 * tip } else { r0 };
            if radius < thin { continue }
            let mut pts: Vec<(Vec3, f32)> = l.iter().enumerate().map(|(j, i)| (nodes[*i].p, if j == 0 && k > 0 { (r0 * 1.25).min(nodes[*i].r * 0.9) } else { nodes[*i].r })).collect();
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
            if level > 0 {
                // Fewer rings where a limb runs straight.
                let every = [1, 2, 4][level];
                let n = pts.len();
                pts = pts.into_iter().enumerate().filter(|(i, _)| i % every == 0 || i + 1 == n).map(|p| p.1).collect();
            }
            if pts.last().unwrap().1 < thin { let keep = pts.iter().position(|p| p.1 < thin).unwrap().max(1) + 1; pts.truncate(keep) }
            let mut low = 0;
            if k == 0 {
                // The foot needs rings of its own, and it goes on under the ground.
                let up = pts.iter().position(|q| q.0.y > base * 4.5).unwrap_or(pts.len() - 1).max(1);
                let (a, b) = (pts[0], pts[up]);
                let n = [9, 5, 2][level];
                let mut v: Vec<(Vec3, f32)> = vec![(a.0 - Vec3::Y * base * 0.6, a.1)];
                v.extend((0..n).map(|i| { let t = (i as f32 / n as f32).powf(1.5); (a.0.lerp(b.0, t), lerp(a.1, b.1, t)) }));
                low = v.len();
                v.extend_from_slice(&pts[up..]);
                pts = v;
            }
            let ys: Vec<f32> = pts.iter().map(|q| q.0.y).collect();
            let swell = |i: usize, a: f32| {
                if k > 0 || i > low + 1 { return 1.0 }
                let t = (-(ys[i].max(-0.2 * base)) / (base * 1.25)).exp() * p.roots;
                let lobe: f32 = lobes.iter().map(|(at, big)| { let d = (a - at + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI; big * (-(d / 0.36).powi(2)).exp() }).sum();
                if matches!(p.kind, TreeKind::Oak | TreeKind::Pine) && !p.dead {
                    1.0 + t * (0.38 + 1.75 * lobe) + t * t * 1.6 * lobe
                } else { 1.0 + t * (0.22 + 1.15 * lobe) }
            };
            let sides = [(4.0 + 11.0 * (r0 / base).sqrt() + if k == 0 { 13.0 } else { 0.0 }) as u32, (3.0 + 7.0 * (r0 / base).sqrt() + if k == 0 { 4.0 } else { 0.0 }) as u32, if k == 0 { 6 } else { 3 }][level];
            let sides = if stub && level == 1 { 3 } else { sides };
            let end = !stub && nodes[*l.last().unwrap()].torn && pts.last().unwrap().1 > tip * 1.5;
            let start = m.pos.len();
            let round = (std::f32::consts::TAU * r0 / tile.x).round().max(1.0);
            tube(&mut m, &Tube { pts: &pts, sides, tile, round, swell: &swell, give: &give, torn: end.then_some(p.seed ^ k as u32 * 31) });
            if stub {
                // Flatten the bud cap to leave a blunt break.
                let tip = m.pos.last_mut().unwrap();
                *tip = tip.lerp(pts.last().unwrap().0, 0.94);
            }
            if let Some((joins, lower)) = &pine_joins {
                if k == 0 {
                    pine_stem_uv(&mut m, &ys, sides as usize, round, *joins, lower);
                } else {
                    for uv in &mut m.uv[start..] { uv.x = SheetParams::pine_u(3, uv.x / round) }
                }
            }
        }
        m
    };
    let leafage = match p.kind { TreeKind::Pine => Leafage::Pine, TreeKind::Oak => Leafage::Oak, TreeKind::Beech => Leafage::Beech, TreeKind::Birch => Leafage::Birch };
    let full = !p.dead && p.leaves > 0.0;
    // Sprigs sit on wood that is thin enough to be young.
    let young: Vec<usize> = (1..nodes.len()).filter(|&i| {
        !gone[i] && !nodes[i].torn && if p.kind == TreeKind::Pine {
            load[i] <= 2.5 && nodes[i].dead == 0.0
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
        // A spray never outgrows the crown of a seedling.
        let natural = if alive { natural.min(0.30 * h / span.y) } else { natural };
        // Fewer but larger cards cover the same sky.
        let big = natural * (1.0 / share as f32).powf(0.44);
        // Old pines let the light through.
        let want = want * p.leaves * lerp(1.0, 0.80, age);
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
                    s * [1.04, 0.98, 0.94][level] * lerp(1.0, reach, rim)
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
                let slot = if level == 0 { slot } else { NEAR + slot };
                card(&mut m, at, along, front, span * s, slot, bend, if level == 0 { 2 } else { 1 }, soft, wind, sky);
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
    let bark_sheet = || if p.kind == TreeKind::Pine && !p.dead { bark_params.pine_bark() } else { generate_sheet(&bark_params) };
    let (bark, tex) = rayon::join(bark_sheet, || full.then(|| paint(leafage, p.seed, p.texture_size, p.tint)));
    let lods: Vec<TreeLod> = (0..3).map(|l| TreeLod { wood: wood(l), leaves: leaves(l), until: h * [1.6, 4.0, 9.0][l] }).collect();
    let whole = [(&lods[1].wood, &bark.tex), (&lods[0].leaves, tex.as_ref().unwrap_or(&bark.tex))];
    let far = FarTree::draw(&whole, (p.texture_size).max(512), &give);
    // The turning picture takes over from level 1 in a cross-fade. A pine made of the near tufts would look different and show the fade as speckle.
    let whole = if p.kind == TreeKind::Pine { [whole[0], (&lods[1].leaves, whole[1].1)] } else { whole };
    let turning = Turning::draw(&whole, p.texture_size * 2, give(Vec3::Y * h), h * 4.0);
    TreeAsset { params: p.clone(), bark, leaves: tex, lods, far, turning, trunk: base, ms: clock.ms() }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn dead_pine_limbs_are_straight_and_far_apart() {
        let mut pairs = 0;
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
                    // No live wood runs along its outer half.
                    let half = nodes[at].p - chord * 0.4;
                    let next = nodes[1..].iter().filter(|n| n.dead == 0.0 && !n.torn).map(|n| n.p.distance(half).min(n.p.distance(nodes[at].p))).fold(9.0, f32::min);
                    assert!(next > 16.0 * 0.02, "seed {seed} at age {age}: a live limb runs {next:.2} m beside a dead one");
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
    }
}
