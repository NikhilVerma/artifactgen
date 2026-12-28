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
        TreeParams { kind, height, spread, girth, dead: false, leaves: 1.0, gnarl, roots: 0.6, moss: 0.25, tint: Vec3::ONE, seed, texture_size: 1024 }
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
    /// Repeats round and up the trunk. Trees of one kind can share it.
    pub bark: Sheet,
    /// Cut-out pictures: draw them double sided with an alpha cut at one half. Empty on a bare tree.
    pub leaves: Option<PbrTextures>,
    /// Finest first. `aux` holds the wind, as for ground cover: use `SWINGS` with the same shader.
    pub lods: Vec<TreeLod>,
    /// For beyond the last level.
    pub far: FarTree,
    /// The better far shape, for engines that can turn a card in the shader. It looks right from every side, so it can take over sooner.
    pub turning: Turning,
    /// Radius of the trunk at chest height, for a collider.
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
    while nodes.last().unwrap().p.y < top {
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
    while nodes[*trunk.last().unwrap()].p.y < h * 0.985 {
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
            let steps = (len / step).ceil() as usize;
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
pub fn generate_tree(p: &TreeParams) -> TreeAsset {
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
    let tip = (p.height * 0.00055).max(0.0035);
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
    let bark_params = SheetParams { relief: if p.kind == TreeKind::Pine && !p.dead { 0.62 } else { 1.0 }, material: Material::Bark(Bark { tree: p.kind, age: smoothstep(0.08, 0.9, base * 2.0).max(0.25), dead: p.dead as u32 as f32, tint: p.tint }), metres: Vec2::new(1.0, 1.0), seed: p.seed, texture_size: p.texture_size, growth: Growth { moss: p.moss, soil: 0.0, drips: 0.0, ..Default::default() }, ..Default::default() };
    let tile = bark_params.metres;
    let lobes: Vec<(f32, f32)> = { let n = 4 + rng.int(3); (0..n).map(|i| ((i as f32 + rng.range(-0.25, 0.25)) / n as f32 * std::f32::consts::TAU, rng.range(0.55, 1.2))).collect() };
    let wood = |level: usize| {
        let mut m = MeshData::default();
        let thin = [0.0, tip * 1.9, tip * 5.0][level];
        for (k, l) in limbs.iter().enumerate() {
            let r0 = nodes[l[if k == 0 { 0 } else { 1 }]].r;
            if r0 < thin { continue }
            let mut pts: Vec<(Vec3, f32)> = l.iter().enumerate().map(|(j, i)| (nodes[*i].p, if j == 0 && k > 0 { (r0 * 1.25).min(nodes[*i].r * 0.9) } else { nodes[*i].r })).collect();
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
            let end = nodes[*l.last().unwrap()].torn && pts.last().unwrap().1 > tip * 1.5;
            let start = m.pos.len();
            let round = (std::f32::consts::TAU * r0 / tile.x).round().max(1.0);
            tube(&mut m, &Tube { pts: &pts, sides, tile, round, swell: &swell, give: &give, torn: end.then_some(p.seed ^ k as u32 * 31) });
            if p.kind == TreeKind::Pine && !p.dead {
                // The flakier orange bark occupies the right of the same tile.
                // Keep the vertical repeat and narrow the strip as the trunk tapers.
                for (uv, pos) in m.uv[start..].iter_mut().zip(&m.pos[start..]) {
                    let (start, span) = if k == 0 { SheetParams::PINE_FOOT } else { SheetParams::PINE_BRANCH };
                    let t = if k == 0 { smoothstep(0.5, 0.75, pos.y / h) } else { 0.0 };
                    uv.x = lerp(start, 0.68, t) + uv.x / round * lerp(span, 0.32, t);
                    // Stretch plates along the lower stem at varying intervals.
                    if k == 0 {
                        uv.y = uv.y * 0.31 + 0.07 * (uv.y * 2.1).sin();
                    }
                }
            }
        }
        m
    };
    let leafage = match p.kind { TreeKind::Pine => Leafage::Pine, TreeKind::Oak => Leafage::Oak, TreeKind::Beech => Leafage::Beech, TreeKind::Birch => Leafage::Birch };
    let full = !p.dead && p.leaves > 0.0;
    // Sprigs sit on wood that is thin enough to be young.
    let young: Vec<usize> = (1..nodes.len()).filter(|i| !gone[*i] && load[*i] <= if p.kind == TreeKind::Pine { 2.5 } else { 5.0 } && nodes[*i].p.y > h * if p.kind == TreeKind::Pine { 0.26 } else { 0.12 } && !nodes[*i].torn).collect();
    let mid = young.iter().map(|i| nodes[*i].p).sum::<Vec3>() / young.len().max(1) as f32;
    let rim = young.iter().map(|i| nodes[*i].p.distance(mid)).fold(0.1, f32::max);
    let leaves = |level: usize| {
        let mut m = MeshData::default();
        if !full || young.is_empty() { return m }
        let span = leafage.span();
        // Enough sprigs for the space the crown fills, whatever the tree's size.
        let want = (h * h * h * p.spread * p.spread * if p.kind == TreeKind::Pine { 15.0 } else { 7.5 }).clamp(700.0, 9000.0);
        let share = [1.0, 0.36, 0.11][level];
        let natural = (h * h * h * p.spread * p.spread * if p.kind == TreeKind::Pine { 15.0 } else { 7.5 } / want).max(1.0).cbrt() * if p.kind == TreeKind::Pine { 1.25 } else { 1.35 };
        // Fewer but larger cards cover the same sky.
        let big = natural * (1.0 / share as f32).powf(0.44);
        for j in 0..(want * p.leaves) as u32 {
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
                TreeKind::Pine => s * [1.0, 1.11, 1.19][level],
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
            let wind = [g, g + 0.02 * s];
            if p.kind == TreeKind::Oak {
                // A small group of ageing leaves belongs to one twig, not every spray.
                let slot = if hash_u32(i as u32 ^ p.seed) % 90 == 0 && r.chance(0.42) { 0 } else { 1 + r.int(SLOTS - 1) };
                card(&mut m, at, along, front, span * s, slot, bend, if level == 0 { 2 } else { 1 }, soft, wind, sky);
            } else if p.kind == TreeKind::Pine && level == 0 {
                // Cross two planes through each bud for the price of one bent card.
                let across = along.cross(front).normalize_or(basis(along).0);
                for face in [front, across] {
                    card(&mut m, at, along, face, span * s, r.int(SLOTS), 0.08, 1, soft, wind, sky);
                }
            } else {
                card(&mut m, at, along, front, span * s, r.int(SLOTS), bend, if level == 0 { 2 } else { 1 }, soft, wind, sky);
            }
        }
        m
    };
    let bark_sheet = || if p.kind == TreeKind::Pine && !p.dead { bark_params.pine_bark() } else { generate_sheet(&bark_params) };
    let (mut bark, tex) = rayon::join(bark_sheet, || full.then(|| paint(leafage, p.seed, p.texture_size, p.tint)));
    if p.kind == TreeKind::Pine && !p.dead {
        let map = &mut bark.tex.albedo;
        let mut pixels = std::mem::take(&mut map.mips[0]);
        for row in pixels.chunks_exact_mut(4 * map.size as usize) {
            for (x, pixel) in row.chunks_exact_mut(4).enumerate() {
                let warmth = smoothstep(0.61, 0.75, x as f32 / map.size as f32);
                // Brown fibre in the fissures, paler flakes above the first live branches.
                let fibre = smoothstep(105.0, 42.0, pixel[0] as f32);
                let brown = hex(0x69523e) * p.tint;
                for (channel, gain) in [1.36, 1.17, 0.99].into_iter().enumerate() {
                    let c = hex(pixel[channel] as u32).z;
                    let pigment = lerp(c, brown[channel], 0.66 * fibre);
                    pixel[channel] = to_srgb8(pigment * lerp(1.0, gain, warmth));
                }
            }
        }
        *map = Tex::new(map.size, map.height, TexKind::Color, pixels);
    }
    let lods: Vec<TreeLod> = (0..3).map(|l| TreeLod { wood: wood(l), leaves: leaves(l), until: h * [1.6, 4.0, 9.0][l] }).collect();
    let whole = [(&lods[1].wood, &bark.tex), (&lods[0].leaves, tex.as_ref().unwrap_or(&bark.tex))];
    let far = FarTree::draw(&whole, (p.texture_size).max(512), &give);
    let turning = Turning::draw(&whole, p.texture_size * 2, give(Vec3::Y * h), h * 4.0);
    TreeAsset { params: p.clone(), bark, leaves: tex, lods, far, turning, trunk: base, ms: clock.ms() }
}
