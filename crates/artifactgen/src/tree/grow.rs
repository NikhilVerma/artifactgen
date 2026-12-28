use super::{far::*, foliage::*, *};
use crate::skin::{Bark, Growth, Material, Sheet, SheetParams, TreeKind, generate_sheet};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct TreeParams {
    pub kind: TreeKind,
    /// Metres.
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
    /// `aged` sets it together with the width and the stem that go with it.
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
    /// The same pine at another age, from 0 (young) to 1 (old), with the crown and the stem that go with it.
    pub fn aged(self, age: f32) -> TreeParams {
        let age = age.clamp(0.0, 1.0);
        if self.kind != TreeKind::Pine { return self }
        TreeParams { age: Some(age), spread: lerp(0.42, 0.60, age), girth: lerp(0.021, 0.030, age), ..self }
    }
    fn ripe(&self) -> f32 {
        if self.kind != TreeKind::Pine || self.dead { return 0.0 }
        self.age.unwrap_or(ripe(self.height)).clamp(0.0, 1.0)
    }
    /// The same tree after it died: no leaves, half its limbs gone.
    pub fn dead(self) -> TreeParams {
        TreeParams { dead: true, leaves: 0.0, gnarl: (self.gnarl + 0.3).min(1.0), ..self }
    }
}
/// How old a pine of this height looks.
fn ripe(height: f32) -> f32 { smoothstep(8.0, 14.0, height) }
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
    fill(&mut nodes, air, step, foot * 0.7, droop, p.gnarl, rng);
    nodes
}
/// Twigs grow towards free air until every spot of it has one near.
fn fill(nodes: &mut Vec<Node>, mut air: Vec<Vec3>, step: f32, low: f32, droop: f32, gnarl: f32, rng: &mut Rng) {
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
            let d = (v.normalize_or(Vec3::Y) + was * 0.75 + Vec3::Y * droop + rng.dir() * (0.15 + 0.40 * gnarl)).normalize();
            let q = nodes[n].p + d * step;
            if q.y > low { nodes.push(Node { p: q, up: n, r: 0.0, torn: false, dead: 0.0 }) }
        }
        let new: Vec<Vec3> = nodes[before..].iter().map(|n| n.p).collect();
        air.retain(|a| new.iter().all(|n| n.distance_squared(*a) > (step * 1.7).powi(2)));
        if nodes.len() > 9000 { break }
    }
}
/// A young pine is a closed cone with a ring of limbs for every year. With age it loses its lower limbs and its point. A few heavy limbs bend up to the light and carry loose plates of needles.
fn live_pine(p: &TreeParams, age: f32, rng: &mut Rng) -> Vec<Node> {
    let h = p.height;
    let step = h * 0.020;
    let wide = h * p.spread * 0.5;
    let node = |p: Vec3, up: usize| Node { p, up, r: 0.0, torn: false, dead: 0.0 };
    let mut nodes = vec![node(Vec3::ZERO, usize::MAX)];
    // Whatever fades with age draws from its own numbers, so an old tree does not depend on it.
    let mut yr = Rng::new(p.seed as u64 ^ 0x9a5e);
    let bare = lerp(0.31, rng.range(0.42, 0.52), age);
    let end = lerp(0.93, 0.83, age);
    // Some lean, some got a bend where a storm took the old top, one in five ends in two leaders.
    let tilt = rng.disc() * if rng.chance(0.35) { 0.13 } else { 0.05 } * age;
    let bend = rng.disc() * if rng.chance(0.40) { 0.55 } else { 0.15 } * age;
    let twin = if rng.chance(0.20 * smoothstep(0.4, 0.8, age)) { rng.range(0.64, 0.70) } else { 9.0 };
    let climb = |nodes: &mut Vec<Node>, from: usize, first: Vec3, pull: Vec3, stop: f32, rng: &mut Rng| {
        let (mut d, mut path) = (first, vec![from]);
        while nodes[*path.last().unwrap()].p.y < h * stop {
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
    let trunk = climb(&mut nodes, 0, Vec3::new(tilt.x, 1.0, tilt.y).normalize(), Vec3::new(bend.x + tilt.x, 0.0, bend.y + tilt.y), end, rng);
    let near = |nodes: &[Node], t: &[usize], y: f32| *t.iter().min_by(|a, b| (nodes[**a].p.y - y).abs().total_cmp(&(nodes[**b].p.y - y).abs())).unwrap();
    let mut leaders = vec![trunk];
    if twin < 1.0 {
        let from = near(&nodes, &leaders[0], twin * h);
        let a = rng.f() * std::f32::consts::TAU;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let path = climb(&mut nodes, from, (out * 0.75 + Vec3::Y).normalize(), out * 0.5, end - 0.03, rng);
        leaders.push(path);
    }
    let mut turn = rng.f() * std::f32::consts::TAU;
    // Dead stubs under the crown.
    let mut y = lerp(0.16, 0.24, age);
    while y < bare {
        turn += 2.399 + rng.normal() * 0.5;
        let mut d = Vec3::new(turn.cos(), rng.range(-0.3, 0.2), turn.sin()).normalize();
        let mut at = near(&nodes, &leaders[0], y * h);
        // A young stem has no dead wood yet.
        if yr.f() > smoothstep(0.15, 0.7, age) { y += rng.range(0.022, 0.060); continue }
        for _ in 0..1 + rng.int(3) {
            d = (d + rng.dir() * 0.12).normalize();
            nodes.push(Node { torn: true, ..node(nodes[at].p + d * step, at) });
            at = nodes.len() - 1;
        }
        y += rng.range(0.022, 0.060);
    }
    // One or two whole limbs died too and still hang there.
    for _ in 0..if age > 0.5 { 1 + rng.int(2) } else { 0 } {
        turn += 2.399 + rng.normal() * 0.5;
        let mut d = Vec3::new(turn.cos(), rng.range(-0.25, 0.15), turn.sin()).normalize();
        let mut at = near(&nodes, &leaders[0], h * (bare - rng.range(0.01, 0.07)));
        let n = 5 + rng.int(6);
        for k in 0..n {
            d = (d + rng.dir() * 0.30 + Vec3::Y * 0.03).normalize();
            nodes.push(Node { dead: lerp(7.0, 2.2, k as f32 / n as f32), ..node(nodes[at].p + d * step, at) });
            at = nodes.len() - 1;
            if k > 1 && rng.chance(0.4) {
                let e = (d + d.cross(Vec3::Y).normalize_or(Vec3::X) * rng.range(-1.2, 1.2)).normalize();
                nodes.push(Node { dead: 2.2, ..node(nodes[at].p + e * step, at) });
                let b = nodes.len() - 1;
                nodes.push(Node { dead: 2.0, ..node(nodes[b].p + (e + rng.dir() * 0.4).normalize() * step, b) });
            }
        }
    }
    // A limb bends its way to a place in the light. Returns its nodes.
    let limb = |nodes: &mut Vec<Node>, from: usize, first: Vec3, goal: Vec3, rng: &mut Rng| {
        let (mut d, mut at, mut path) = (first.normalize_or(Vec3::Y), from, vec![]);
        let far = nodes[from].p.distance(goal);
        for _ in 0..(far / step * 1.7) as usize + 2 {
            let to = goal - nodes[at].p;
            if to.length() < step * 0.8 { break }
            // It leaves the stem flat and turns up on its way, so it sags first and rises late.
            let late = 1.0 - (to.length() / far).min(1.0);
            let sag = 0.55 * smoothstep(3.0, 8.0, far / step);
            let aim = (to.normalize() - Vec3::Y * sag * (0.5 - late).max(0.0)).normalize();
            d = (d * 1.2 + aim * lerp(0.45, 0.75, late) + rng.dir() * 0.62 * (0.4 + p.gnarl)).normalize();
            nodes.push(node(nodes[at].p + d * step, at));
            at = nodes.len() - 1;
            path.push(at);
        }
        path
    };
    // The outline above a place. Young ones are a cone, old ones nearly flat, with a few high and low sides.
    let lumps = [rng.f() * 6.28, rng.f() * 6.28];
    let roof = |q: Vec3| {
        let (r, a) = ((q.x.hypot(q.z) / wide).min(1.1), q.z.atan2(q.x));
        let lump = 0.045 * (2.0 * a + lumps[0]).sin() + 0.035 * (3.0 * a + lumps[1]).sin();
        h * lerp(1.0 - 0.55 * r, 0.985 - 0.17 * r.powi(3) - (0.04 - lump) * r.min(1.0), age)
    };
    // A place too high moves in towards the stem, not only down. Otherwise its limb would climb over the roof and hang.
    let under = |mut q: Vec3, gap: f32| {
        for _ in 0..24 {
            if q.y <= roof(q) - h * gap { break }
            q = Vec3::new(q.x * 0.93, q.y - h * 0.004, q.z * 0.93);
        }
        q.with_y(q.y.min(roof(q) - h * gap))
    };
    // Where the needles are: flat plates, each with its middle and its radius.
    let mut plates: Vec<(Vec3, f32)> = vec![];
    let plate = |rng: &mut Rng, big: f32| h * big * lerp(0.55, 1.0, age) * rng.range(0.80, 1.22);
    let count = lerp(14.0, 8.5 + rng.f() * 3.0, age).round() as u32;
    for k in 0..count {
        let t = ((k as f32 + rng.range(-0.3, 0.3) * lerp(0.15, 1.0, age)) / (count - 1) as f32).clamp(0.0, 1.0);
        let y = h * lerp(bare, end - 0.01, t);
        // The rings of a young tree: four to six even limbs from one place. Fewer are left with every year, until single heavy ones remain.
        let heavy = yr.f() < smoothstep(0.10, 0.65, age);
        let ring = ((5.0 + yr.range(-0.8, 0.8)) * (1.0 - smoothstep(0.0, 0.75, age))).round() as u32;
        let first = yr.f() * std::f32::consts::TAU;
        for i in 0..ring {
            let a = first + (i as f32 + yr.range(-0.15, 0.15) * (1.0 + 2.0 * age)) * std::f32::consts::TAU / ring as f32;
            let len = (wide * (1.0 - t).powf(0.80) * yr.range(1.0 - 0.10 - 0.5 * age, 1.04)).max(h * 0.022);
            let mut d = Vec3::new(a.cos(), lerp(-0.05, 1.1, t.powf(1.3)) + yr.range(-0.06, 0.06), a.sin()).normalize();
            let mut at = near(&nodes, &leaders[0], y);
            let steps = (len / step).ceil().max(1.0) as usize;
            for s in 0..steps {
                d = (d + yr.dir() * lerp(0.07, 0.16, age) + Vec3::Y * (0.012 + 0.11 * (s as f32 / steps as f32).powi(2))).normalize();
                nodes.push(node(nodes[at].p + d * step.min(len), at));
                at = nodes.len() - 1;
                if s + 1 >= steps.max(3) || s == 0 { continue }
                for sg in [-1.0, 1.0] {
                    if yr.chance(0.22) { continue }
                    let left = (steps - s) as f32 / steps as f32;
                    let mut e = (d * 0.8 + d.cross(Vec3::Y).normalize_or(Vec3::X) * sg + Vec3::Y * yr.range(-0.12, 0.32)).normalize();
                    let mut b = at;
                    for _ in 0..((left * steps as f32 * 0.55) as usize).clamp(1, 6) {
                        e = (e + yr.dir() * 0.16 + Vec3::Y * 0.07).normalize();
                        nodes.push(node(nodes[b].p + e * step * 0.8, b));
                        b = nodes.len() - 1;
                    }
                }
            }
        }
        if !heavy { continue }
        let stem = if leaders.len() > 1 && y > h * (twin + 0.03) { rng.int(2) as usize } else { 0 };
        let from = near(&nodes, &leaders[stem], y);
        turn += 2.399 + rng.normal() * 0.45;
        let out = Vec3::new(turn.cos(), 0.0, turn.sin());
        // Some limbs win, some stay short. That makes the outline uneven.
        let luck = if rng.chance(0.22 * age) { rng.range(0.40, 0.60) } else { rng.range(0.78, 1.10) };
        let r = (wide * luck * lerp((1.0 - t.powf(1.55)).max(0.0).powf(0.7), lerp(0.92, 0.55, t * t), age)).max(h * 0.03);
        // No limb climbs over the roof and hangs down again: it ends where the roof is still above it.
        let mut r = r;
        while r > h * 0.03 && roof(out * r) - h * 0.03 < y - r * lerp(0.15, 0.0, age) { r *= 0.9 }
        let top = roof(out * r);
        let old = lerp(y + r * rng.range(0.05, 0.42), top - h * 0.035, smoothstep(0.15, 0.85, t));
        let high = lerp(y + r * lerp(-0.15, 0.9, t.powf(1.45)), old, age);
        let goal = under(Vec3::new(nodes[from].p.x, 0.0, nodes[from].p.z) + out * r + Vec3::Y * high, 0.03);
        let path = limb(&mut nodes, from, out + Vec3::Y * lerp(0.0, 0.9, t), goal, rng);
        let Some(&end) = path.last() else { continue };
        // Near the tip of a young tree there is only room for small ones.
        let room = lerp((r / (wide * 0.5)).clamp(0.4, 1.0), 1.0, age);
        plates.push((nodes[end].p, plate(rng, 0.092) * room));
        let mut sg = if rng.chance(0.5) { 1.0 } else { -1.0 };
        // Close to the stem it forks: the second arm is nearly as strong.
        if r > wide * 0.55 && rng.chance(0.75 * age) {
            let at = path[(path.len() as f32 * rng.range(0.22, 0.42)) as usize];
            let way = (out + out.cross(Vec3::Y) * sg * rng.range(0.6, 1.1)).normalize();
            sg = -sg;
            let q = under(nodes[at].p + way * r * rng.range(0.45, 0.65) + Vec3::Y * h * rng.range(0.05, 0.13), 0.03);
            let arm = limb(&mut nodes, at, way + Vec3::Y * 0.5, q, rng);
            if let Some(&end) = arm.last() { plates.push((nodes[end].p, plate(rng, 0.080))) }
        }
        // Side limbs carry plates of their own, a little higher or lower.
        for v in [0.46, 0.66, 0.84] {
            if r < wide * 0.45 && v < 0.5 || rng.chance(0.22) { continue }
            let at = path[((path.len() - 1) as f32 * (v + rng.range(-0.07, 0.07))) as usize];
            let way = (out.cross(Vec3::Y) * sg + out * rng.range(0.2, 0.9)).normalize();
            sg = -sg;
            let q = under(nodes[at].p + way * r * rng.range(0.26, 0.46) + Vec3::Y * h * rng.range(0.0, 0.075), 0.03);
            let side = limb(&mut nodes, at, way + Vec3::Y * 0.4, q, rng);
            if let Some(&end) = side.last() { plates.push((nodes[end].p, plate(rng, 0.070) * room)) }
        }
    }
    // The shoot of this year.
    if age < 0.4 {
        let mut at = *leaders[0].last().unwrap();
        for _ in 0..2 { nodes.push(node(nodes[at].p + Vec3::Y * step * 0.8, at)); at = nodes.len() - 1 }
    }
    // What is left of each leader splits into a few arms under the roof.
    for leader in &leaders {
        let top = *leader.last().unwrap();
        if age >= 0.25 { plates.push((nodes[top].p, plate(rng, 0.055))) }
        for _ in 0..if age < 0.4 { 0 } else if leaders.len() > 1 { 2 } else { 3 } {
            turn += 2.1 + rng.normal() * 0.3;
            let out = Vec3::new(turn.cos(), 0.0, turn.sin());
            let q = nodes[top].p + out * wide * rng.range(0.12, 0.34) * age;
            let q = q.with_y((roof(q) - h * rng.range(0.035, 0.07)).max(nodes[top].p.y + h * 0.02));
            let path = limb(&mut nodes, top, out * 0.5 + Vec3::Y, q, rng);
            if let Some(&end) = path.last() { plates.push((nodes[end].p, plate(rng, 0.080))) }
        }
    }
    let mut air = vec![];
    for (c, r) in plates {
        // A plate is a handful of tufts with air between them, so its rim is ragged and light falls through.
        for k in 0..6 {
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
    }
    fill(&mut nodes, air, step * 0.8, h * bare * 0.8, 0.22, p.gnarl, rng);
    nodes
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
    let mut rng = Rng::new(p.seed as u64 ^ 0x7ee5);
    let age = p.ripe();
    let mut nodes = if p.kind == TreeKind::Pine && !p.dead { live_pine(p, age, &mut rng) } else if p.kind == TreeKind::Pine { pine(p, &mut rng) } else { broad(p, &mut rng) };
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
        // Fewer but larger cards cover the same sky.
        let big = natural * (1.0 / share as f32).powf(0.44);
        // Old pines let the light through.
        for j in 0..(want * p.leaves * lerp(1.0, 0.80, age)) as u32 {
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
                // Let the broader middle-distance spray straddle its bud.
                // Extending only outward would expand the whole silhouette.
                let at = if p.kind == TreeKind::Pine && level == 1 {
                    let side = along.cross(front).normalize_or(basis(along).0);
                    let chord = along - side.cross(along) * bend;
                    at - chord * (0.31 * span.y * s)
                } else { at };
                // Close by, two crossed cards stand on each bud. Further away one of the two stays, so the light falls the same way.
                let front = if p.kind == TreeKind::Pine && r.chance(0.5) { along.cross(front).normalize_or(basis(along).0) } else { front };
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
