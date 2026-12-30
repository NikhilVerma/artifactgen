//! Paints sprigs, leaves, reeds and beard moss into one cut-out texture. A tree has too many leaves to model each.
mod beech;
pub(super) use beech::{TWIG as BEECH_TWIG, scale as beech_scale};
mod birch;
pub(super) use birch::{TWIG, size as birch_size};
#[cfg(test)]
pub(super) use birch::sprig as birch_sprig;
pub(super) fn birch_sway(seed: u32, id: usize) -> f32 {
    let mut r = Rng::new((seed as u64) << 8 ^ id as u64 ^ 0x1eaf);
    r.f(); // The first draw sets the colour of this spray.
    r.range(-0.055, 0.055)
}
use super::{TreeParams, grow::oak_scale};
use crate::mesh::*;
use crate::rock::bake::bleed;
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Leafage {
    Pine,
    Oak,
    Beech,
    Birch,
    /// Small glossy leaves for hedges and shrubs.
    Hedge,
    /// One leaf in each picture.
    Ivy,
    /// Blades (slots 0..12) and seed heads (12..16).
    Reed,
    /// Hanging threads of moss and beard lichen.
    Beard,
}
/// Pictures on one texture: four across and four down.
pub(super) const SIDE: usize = 4;
pub(super) const SLOTS: usize = SIDE * SIDE;
/// Pine and oak keep the first ten pictures for close by. The other six show
/// a whole twig, for the few large cards of a tree further away.
pub(super) const NEAR: usize = 10;
impl Leafage {
    /// Width and length of what one picture shows, in metres.
    pub(super) fn span(self) -> Vec2 {
        match self {
            Self::Pine => Vec2::new(0.225, 0.30),
            Self::Oak => Vec2::new(0.47, 0.46),
            Self::Beech => Vec2::new(0.58, 0.44),
            Self::Birch => Vec2::new(0.22, 0.34),
            Self::Hedge => Vec2::new(0.13, 0.17),
            Self::Ivy => Vec2::new(0.075, 0.075),
            Self::Reed => Vec2::new(0.026, 0.9),
            Self::Beard => Vec2::new(0.11, 0.40),
        }
    }
    fn colors(self) -> (Vec3, Vec3, f32) {
        // Young, old, and the share of the light a leaf passes on that goes through it; the rest it bounces. 0.65 for the broad leaves of
        // trees is measured, in green and without gloss: ANGERS 0.66 (93 leaves), LOPEX 0.61 and 0.65 (31 leaves).
        match self {
            Self::Pine => (hex(0x677d49), hex(0x44583e), 0.10),
            Self::Oak => (hex(0x5f7534), hex(0x3f5527), 0.65),
            Self::Beech => (hex(0x64803a), hex(0x40602a), 0.65),
            Self::Birch => (hex(0x71863c), hex(0x4f6a2e), 0.65),
            Self::Hedge => (hex(0x55702f), hex(0x2f4a20), 0.20),
            Self::Ivy => (hex(0x4b662f), hex(0x263f1f), 0.14),
            Self::Reed => (hex(0x75803f), hex(0x9a8a5c), 0.25),
            Self::Beard => (hex(0x7c8768), hex(0x596344), 0.30),
        }
    }
}
/// Texture coordinates in slot `k`. `u` runs -1..1 across, `v` 0..1 from the root up.
pub(super) fn slot(k: usize, u: f32, v: f32) -> Vec2 {
    Vec2::new((k % SIDE) as f32 + 0.5 + 0.47 * u, (k / SIDE) as f32 + 0.985 - 0.97 * v) / SIDE as f32
}
/// How rough the blade of a tree's leaf is, as engines count it: the root of the roughness that a gloss formula takes. That is 0.35 for beech,
/// after Bousquet and others (2005), read in excerpts only. For oak and birch we found no value, so they take the same.
const BLADE: f32 = 0.592;
#[derive(Clone)]
struct Leaf {
    at: Vec2,
    dir: Vec2,
    len: f32,
    half: f32,
    color: Vec3,
    /// How the blade leans, seen from the front.
    lean: Vec2,
    seed: u32,
    line: bool,
    /// A twig or a stalk, no leaf.
    wood: bool,
}
/// Preserve broad rounded lobes while there are pixels to separate them.
/// A small blade carries fewer, deeper sinuses than a close-up blade.
fn oak_width(v: f32, side: f32, seed: u32, pixels: f32) -> f32 {
    let apex = 0.54 + 0.14 * unit(hash_u32(seed));
    let x = if v < apex { v / apex } else { (1. - v) / (1. - apex) };
    let envelope = (x.clamp(0., 1.) * std::f32::consts::FRAC_PI_2).sin().sqrt();
    let detail = smoothstep(4., 28., pixels);
    let lobes = lerp(1.4, 3. + (seed % 3) as f32, detail).round();
    let drift = 0.09 * (v * 10. + unit(seed) * 6. + side * 0.5).sin();
    let phase = ((v - 0.06) / 0.86 * lobes + side * 0.065 + drift) * std::f32::consts::TAU;
    let depth = lerp(0.56, 0.36, detail) + 0.06 * (unit(seed) - 0.5);
    let notch = (0.5 + 0.5 * phase.cos()).powf(1.35);
    envelope * (1. - depth * notch * smoothstep(0.97, 0.84, v))
}

/// Half width of a leaf at `v` from stalk to tip, widest 1.
fn shape(k: Leafage, v: f32, side: f32, seed: u32) -> f32 {
    let bell = |peak: f32, a: f32| { let x = if v < peak { v / peak } else { (1.0 - v) / (1.0 - peak) }; (x.clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2).sin().powf(a) };
    match k {
        Leafage::Oak => oak_width(v, side, seed, 32.),
        Leafage::Birch => bell(0.28, 0.85) * (0.94 + 0.06 * (v * 60.0).sin()),
        Leafage::Beech => bell(0.42, lerp(0.57, 1.05, v)) * (0.963 + 0.036 * (v * 44. + unit(seed) * 6. + side).sin()),
        Leafage::Hedge => bell(0.55, 0.60),
        _ => bell(0.4, 0.8),
    }
}
/// Strokes are drawn with y up. The bitangent of a card points down its picture, and green goes along that.
fn down(lean: Vec3) -> Vec3 { Vec3::new(lean.x, -lean.y, lean.z) }
fn line(out: &mut Vec<Leaf>, a: Vec2, b: Vec2, half: f32, color: Vec3) {
    out.push(Leaf { at: a, dir: (b - a).normalize_or(Vec2::Y), len: a.distance(b), half, color, lean: Vec2::ZERO, seed: 0, line: true, wood: false });
}
/// How much smaller things are on a far twig, so that they keep their true size on its larger card.
fn far_scale(k: Leafage) -> f32 { if k == Leafage::Pine { 0.54 } else { 0.49 } }
/// The emptiest of a few places for a new bud on a whole twig.
fn bud(tips: &[Vec2], low: Vec2, high: Vec2, span: Vec2, r: &mut Rng) -> Option<Vec2> {
    let mut best = (-1f32, Vec2::ZERO);
    for _ in 0..12 {
        let q = Vec2::new(r.range(low.x, high.x), r.range(low.y, high.y));
        // The twig is narrow at its root and round at its end.
        let wide = 0.44 * (((q.y + 0.06) * 1.02).clamp(0.0, 1.0) * std::f32::consts::PI).sin().max(0.0).sqrt();
        if q.x.abs() > wide { continue }
        let q = q * span;
        let room = tips.iter().map(|t| t.distance(q)).fold(1.0, f32::min);
        if room > best.0 { best = (room, q) }
    }
    (best.0 > 0.0).then_some(best.1)
}
/// A whole twig of a pine with many small tufts, spread evenly with a ragged rim.
fn far_twig(r: &mut Rng, out: &mut Vec<Leaf>) {
    let k = Leafage::Pine;
    let span = k.span();
    let (young, old, _) = k.colors();
    let twig = hex(0x54432f);
    let small = far_scale(k);
    let mut tips: Vec<Vec2> = vec![];
    for _ in 0..9 { tips.extend(bud(&tips, Vec2::new(-0.42, 0.30), Vec2::new(0.42, 0.93), span, r)) }
    tips.sort_by(|a, b| a.y.total_cmp(&b.y));
    let age = r.f();
    let mut blades = vec![];
    // One leader carries all side twigs.
    let lean = r.range(-0.07, 0.07);
    let leader = |y: f32| Vec2::new(lean * span.x * (y / span.y * 2.6).sin(), y);
    for s in 0..5 { wood(out, leader(span.y * 0.15 * s as f32), leader(span.y * 0.15 * (s + 1) as f32), 0.0011, twig) }
    for tip in tips {
        let fork = leader((tip.y - tip.x.abs() * 0.75).clamp(tip.y * 0.25, span.y * 0.75));
        let axis = ((tip - fork).normalize_or(Vec2::Y) + Vec2::Y * 0.35).normalize();
        // The end of a pine shoot turns up. Its needles grow on that end, so the twig follows it.
        let long = r.range(0.070, 0.110);
        let root = tip - axis * long.min(tip.y / axis.y.max(0.2) * 0.9);
        wood(out, fork, root, 0.0007, twig);
        wood(out, root, tip, 0.0007, twig);
        let flush = young.lerp(old, (0.55 + 0.35 * (age - 0.5) + r.range(-0.12, 0.12)).clamp(0.0, 1.0));
        // A pine carries its needles at the ends of its shoots: long soft brushes, with air and bare twig between them.
        let n = 38 + r.int(8);
        for q in 0..n {
            let v = (q as f32 + r.f()) / n as f32;
            let side = if q % 2 == 0 { 1.0 } else { -1.0 };
            let d = axis.rotate(Vec2::from_angle(side * lerp(0.95, 0.12, v * v) * r.range(0.7, 1.15)));
            let len = small * r.range(0.036, 0.056) * lerp(1.0, 0.8, v);
            let at = root.lerp(tip, v);
            if at.y > 0.0 && inside(at, d, len, span) {
                line(&mut blades, at, at + d * len, 0.00095, flush * r.range(0.79, 1.08));
                // Needles stand all round the shoot, so each side faces its own way.
                let round = axis.perp() * side * r.range(0.35, 1.25) + Vec2::new(r.normal(), r.normal()) * 0.25;
                if let Some(l) = blades.last_mut() { l.lean = round }
            }
        }
    }
    out.extend(blades);
}
/// Does a leaf end inside its picture?
fn inside(at: Vec2, d: Vec2, len: f32, span: Vec2) -> bool {
    let end = at + d * len;
    end.x.abs() < span.x * 0.485 && end.y > 0.0 && end.y < span.y * 0.985
}
/// How large the leaf cards of an oak of 13.5 m are, `growth` below. Its far pictures are the pattern for all others.
fn pattern() -> f32 { oak_scale(&TreeParams::fit(crate::skin::TreeKind::Oak, 13.5, 0)) }
/// Between these sizes the sprays of a growing oak move, one after the other, to the far pictures of tall trees.
const FAR_MOVE: (f32, f32) = (1.0, 1.2);
/// How far that move has got when far picture `i` is drawn anew. No spray shows it just before or after. Two pictures never change, and guests find room there.
fn redrawn(i: usize) -> Option<f32> { [Some(0.2), None, None, Some(0.25), Some(0.5), Some(0.75)][i - NEAR] }
fn far_move(growth: f32) -> f32 { (growth - FAR_MOVE.0) / (FAR_MOVE.1 - FAR_MOVE.0) }
/// The size at which near picture `i` changes from three shoots to seven. They take turns, all above the oak of 13.5 m.
fn near_turn(i: usize) -> f32 { 1.43 + 0.015 * if i == 0 { 4.0 } else { (i - 1) as f32 } }
/// The time in which the sprays leave a near picture before its turn, and in which they come back.
const AWAY: f32 = 0.02;
/// For so long before and after its turn nobody shows it. That is more than one step of 0.001 of the age.
const EMPTY: f32 = 0.004;
/// Which picture a spray of an oak shows on a level. `golden` ones show the picture with old leaves. Each spray has dice of its own, so while the tree grows they change one by one.
pub(super) fn oak_slot(level: usize, golden: bool, r: &mut Rng, growth: f32) -> usize {
    let count = if level == 0 { NEAR } else { SLOTS - NEAR };
    let first = if golden { 0 } else { 1 + r.int(count - 1) };
    if level == 0 {
        let (u, v) = (r.f(), r.f());
        let turn = near_turn(first);
        if growth < turn - EMPTY - AWAY * u || growth >= turn + EMPTY + AWAY * v { return first }
        // A guest of a picture whose own turn is far off. The golden picture has its turn together with the fifth.
        let place = if golden { 5 } else { first };
        return 1 + (place - 1 + if u < 0.5 { 4 } else { 5 }) % (NEAR - 1)
    }
    if growth <= 1.0 { return NEAR + first }
    // Reserve the last three sprays for the largest cards.
    let (first, last) = (NEAR + first, NEAR + (level - 1) * 3 + r.int(3));
    let (u, v, t) = (r.f(), r.f(), far_move(growth));
    let empty = EMPTY / (FAR_MOVE.1 - FAR_MOVE.0);
    let leave = redrawn(first).map(|at| at - empty - 0.17 * u);
    let arrive = match redrawn(last) { Some(at) => lerp(at + empty, 1.0, v), None => leave.unwrap_or(1.0).min(v) };
    if t >= arrive || t >= 1.0 { last } else if leave.is_some_and(|at| t >= at) { NEAR + 1 + (v * 64.0) as usize % 2 } else { first }
}
/// A whole twig of an oak with many small rosettes. Larger cards carry more and smaller ones.
/// Each shoot keeps its place and its leaves while the tree grows, so a new one leaves the others as they are.
fn oak_twig(i: usize, r: &mut Rng, out: &mut Vec<Leaf>, growth: f32) {
    let k = Leafage::Oak;
    let span = k.span();
    let (young, old, _) = k.colors();
    let twig = hex(0x54432f);
    // Hold blade length close to ten centimetres. Extra shoots
    // compensate for the smaller footprint of each rosette.
    let new = redrawn(i).is_some_and(|at| far_move(growth) >= at);
    let dense = i >= NEAR + 3 && new;
    let thick = |growth: f32| if dense { growth * 1.24 } else { (growth / 1.45).max(1.) };
    let (density, usual) = (thick(growth), thick(if dense { pattern() } else { 1.0 }));
    // Stalks keep a minimum pixel width. Their share of a dense spray
    // grows faster than blade area, so use slightly fewer than density squared.
    let shoots = |density: f32| (15. * density.powf(1.74)).round() as usize;
    let (n, known) = (shoots(density), shoots(usual));
    let (low, high) = (Vec2::new(-0.40, 0.11), Vec2::new(0.40, 0.89));
    // The shoots of the pattern come first, in the order they were found. Then more, if the tree is larger.
    let mut tips: Vec<Vec2> = vec![];
    for _ in 0..known { tips.extend(bud(&tips, low, high, span, r)) }
    let known = tips.len();
    let own = r.clone().u32();
    for q in known..n { tips.extend(bud(&tips, low, high, span, &mut Rng::new((own ^ hash_u32(q as u32)) as u64))) }
    let mut order: Vec<usize> = (0..known).collect();
    order.sort_by(|a, b| tips[*a].y.total_cmp(&tips[*b].y));
    let age = r.f();
    // One leader carries all side twigs.
    let lean = r.range(-0.07, 0.07);
    let leader = |y: f32| Vec2::new(lean * span.x * (y / span.y * 2.6).sin(), y);
    for s in 0..5 { wood(out, leader(span.y * 0.15 * s as f32), leader(span.y * 0.15 * (s + 1) as f32), 0.0011, twig) }
    let shoot = |j: usize, tip: Vec2, r: &mut Rng, name: u32| {
        let (mut stalks, mut blades) = (vec![], vec![]);
        let fork = leader((tip.y - tip.x.abs() * 0.75).clamp(tip.y * 0.25, span.y * 0.75));
        let axis = ((tip - fork).normalize_or(Vec2::Y) + Vec2::Y * 0.35).normalize();
        wood(&mut stalks, fork, tip, 0.0007, twig);
        let flush = if i == NEAR && j % 5 == 2 && !new { hex(0x968143) } else { young.lerp(old, (age + r.range(-0.3, 0.3)).clamp(0.0, 1.0)) };
        let n = 7 + r.int(3);
        for q in 0..n {
            let a = 4.6 * ((q as f32 + r.f()) / n as f32 - 0.5);
            let dir = axis.rotate(Vec2::from_angle(a));
            // The cards differ in size too. On a tree of 12 m that makes leaves of 5 to 12 cm.
            let (large, broad, off) = (r.range(0.74, 1.10), r.range(0.020, 0.028), r.range(0.004, 0.020));
            let leaf = |density: f32, wide: f32| {
                let size = far_scale(k) / density * large;
                let (len, half) = (size * 0.084, size * broad * wide);
                let at = tip + dir * off / density;
                (at, len, half, inside(at, dir, len + half * 0.5, span))
            };
            let (at, len, half, fits) = leaf(density, if i < NEAR + 3 { 1. + 0.05 * smoothstep(1.39, 1.52, growth) } else { 1. });
            // The pattern has no dice for a leaf that does not fit on it. Such a leaf brings its own.
            // Nothing in this question may depend on the size of the tree, or one leaf at the edge shifts the dice of the whole twig.
            let mut spare = Rng::new(hash_u32(name ^ hash_u32(q as u32)) as u64);
            let r = if leaf(usual, 1.).3 { &mut *r } else { &mut spare };
            let blade = Leaf { at, dir, len, half, color: flush * r.range(0.82, 1.20),
                lean: Vec2::new(r.normal(), r.normal()) * 0.50, seed: r.u32(), line: false, wood: false };
            if !fits { continue }
            wood(&mut stalks, tip, at, 0.0006, twig);
            blades.push(blade);
        }
        (tip.y, stalks, blades)
    };
    // A shoot that is left out still uses up its dice.
    let mut all = vec![];
    for (j, &q) in order.iter().enumerate() { let one = shoot(j, tips[q], r, own ^ hash_u32(q as u32 ^ 0x51)); if q < n { all.push(one) } }
    for q in known..tips.len() { let name = own ^ hash_u32(q as u32 ^ 0x51); all.push(shoot(0, tips[q], &mut Rng::new(name as u64), name)) }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut top = vec![];
    for (_, stalks, blades) in all { out.extend(stalks); top.extend(blades) }
    out.extend(top);
}
// Seven shoots instead of three once a near card exceeds about a metre.
fn oak_fan(r: &mut Rng, i: usize, growth: f32) -> Vec<Leaf> {
    let mut out = Vec::new();
    let mut blades = vec![];
    let (young, old, _) = Leafage::Oak.colors();
    let twig = hex(0x54432f);
    let start = Vec2::new(r.range(-0.019, 0.019), r.range(0.057, 0.093));
    wood(&mut out, Vec2::ZERO, start, 0.002, twig);
    let age = r.f();
    for side in [-1f32, 0., 1.] {
        let joint = start
            + Vec2::new(
                0.077 * side + r.range(-0.018, 0.018),
                if side == 0. { 0.142 } else { 0.071 },
            );
        wood(&mut out, start, joint, 0.0013, twig);
        for q in 0..if side == 0. { 3 } else { 2 } {
            let tip = if side == 0. {
                Vec2::new((q as f32 - 1.) * 0.061, if q == 1 { 0.369 } else { 0.304 })
            } else {
                Vec2::new(
                    side * if q == 0 { 0.155 } else { 0.122 },
                    if q == 0 { 0.177 } else { 0.256 },
                )
            } + Vec2::new(r.range(-0.009, 0.009), r.range(-0.016, 0.016));
            wood(&mut out, joint, tip, 0.00105, twig);
            let flush = if i == 0 && side > 0. && q == 0 {
                hex(0x968143)
            } else {
                young.lerp(old, (age + r.range(-0.22, 0.22)).clamp(0., 1.))
            };
            let scale = 1.92 / growth;
            // Every leaf has dice and a direction of its own, so a new one leaves the others as they are.
            let (own, turn) = (r.u32(), r.f());
            let n = (17. / (scale * scale) + r.range(-0.5, 2.5)).round() as u32;
            for j in 0..n {
                let r = &mut Rng::new((own ^ hash_u32(j)) as u64);
                let a = (tip.x - joint.x).atan2(tip.y - joint.y)
                    + 4.25 * ((turn + j as f32 * 0.618_034).fract() - 0.5);
                let dir = Vec2::new(a.sin(), a.cos());
                let base = joint.lerp(tip, r.range(0.36, 1.));
                let at = base + dir * r.range(0.005, 0.013);
                let len = r.range(0.027, 0.040) * scale;
                let half = len * r.range(0.24, 0.34);
                wood(&mut out, base, at, 0.00060, twig);
                blades.push(Leaf {
                    at,
                    dir,
                    len,
                    half,
                    color: flush * r.range(0.85, 1.17),
                    lean: Vec2::new(r.normal(), r.normal()) * 0.50,
                    seed: r.u32(),
                    line: false,
                    wood: false,
                });
            }
        }
    }
    out.extend(blades);
    out
}

fn wood(out: &mut Vec<Leaf>, a: Vec2, b: Vec2, half: f32, color: Vec3) {
    line(out, a, b, half, color);
    if let Some(l) = out.last_mut() { l.wood = true }
}
/// What one picture holds, in metres: x across, y up from the root. Later things lie on top.
fn arrange(k: Leafage, i: usize, r: &mut Rng, growth: f32) -> Vec<Leaf> {
    let span = k.span();
    let (young, old, _) = k.colors();
    let mut out = vec![];
    let twig = hex(0x54432f);
    let sway = r.normal() * 0.10;
    let spine = |v: f32| Vec2::new(sway * span.x * (v * 2.6).sin(), v * span.y);
    let grown = |r: &mut Rng| { let t = r.f(); young.lerp(old, t) * r.range(0.82, 1.18) };
    match k {
        Leafage::Pine if i >= NEAR => far_twig(r, &mut out),
        Leafage::Oak if i >= NEAR => oak_twig(i, r, &mut out, growth),
        Leafage::Oak if growth >= near_turn(i) => return oak_fan(r, i, growth),
        Leafage::Pine => {
            // A leader and three side shoots. Each is a round brush: its needles stand all round it, and we see them from the side.
            let fork = spine(r.range(0.14, 0.20));
            wood(&mut out, Vec2::ZERO, fork, 0.0024, twig);
            let sg = if r.chance(0.5) { 1.0 } else { -1.0 };
            let ends = [
                Vec2::new(sg * r.range(0.050, 0.064), r.range(0.215, 0.240)),
                Vec2::new(-r.range(0.056, 0.068), r.range(0.130, 0.165)),
                Vec2::new(r.range(0.056, 0.068), r.range(0.130, 0.165)),
                Vec2::new(-sg * r.range(0.004, 0.022), r.range(0.250, 0.266)),
            ];
            for tip in ends {
                let axis = ((tip - fork).normalize_or(Vec2::Y) + Vec2::Y * 0.30).normalize();
                let root = tip - axis * r.range(0.070, 0.088);
                wood(&mut out, fork, root, 0.0015, twig);
                wood(&mut out, root, tip, 0.0013, twig);
                let flush = grown(r);
                let n = 64 + r.int(12);
                // How far each needle stands towards us comes first, so that the front ones cover the back ones.
                let mut needles: Vec<(f32, Leaf)> = (0..n).filter_map(|q| {
                    let v = (q as f32 + r.f()) / n as f32;
                    let (sin, cos) = (lerp(1.15, 0.35, v * v) * r.range(0.85, 1.12)).sin_cos();
                    let (across, front) = (r.f() * std::f32::consts::TAU).sin_cos();
                    let d = axis * cos + axis.perp() * (sin * across);
                    let len = r.range(0.038, 0.050) * lerp(1.0, 0.85, v);
                    let at = root.lerp(tip, v);
                    let end = at + d * len;
                    if end.x.abs() > span.x * 0.48 || end.y > span.y * 0.985 || end.y < 0.0 { return None }
                    let color = old.lerp(flush.lerp(grown(r), 0.45), smoothstep(0.0, 0.7, v));
                    // The brush is round, so a needle at its side faces sideways.
                    let lean = axis.perp() * across * 1.1 + Vec2::new(r.normal(), r.normal()) * 0.15;
                    Some((front, Leaf { at, dir: d.normalize_or(axis), len: d.length() * len, half: 0.00102, color, lean, seed: 0, line: true, wood: false }))
                }).collect();
                needles.sort_by(|a, b| a.0.total_cmp(&b.0));
                out.extend(needles.into_iter().map(|n| n.1));
            }
        }
        Leafage::Oak => {
            // A short fork with a loose rosette at the end of each shoot.
            let fork = spine(r.range(0.12, 0.25));
            wood(&mut out, Vec2::ZERO, fork, 0.002, twig);
            let mut blades = Vec::new();
            let age = r.f();
            for side in [-1.0f32, 0.0, 1.0] {
                let y = if side == 0.0 { r.range(0.27, 0.34) } else { r.range(0.17, 0.27) };
                let tip = Vec2::new(side * r.range(0.090, 0.130) + fork.x * 0.25, y);
                wood(&mut out, fork, tip, 0.0013, twig);
                let flush = if i == 0 && side == 1.0 { hex(0x968143) } else {
                    young.lerp(old, (age + r.range(-0.22, 0.22)).clamp(0.0, 1.0))
                };
                let n = 16 + r.int(3);
                for j in 0..n {
                    let a = side * 0.65 + 3.8 * ((j as f32 + r.f()) / n as f32 - 0.5);
                    let dir = Vec2::new(a.sin(), a.cos());
                    let base = fork.lerp(tip, r.range(0.50, 1.0));
                    let at = base + dir * r.range(0.012, 0.026);
                    wood(&mut out, base, at, 0.00075, twig);
                    // A leaf of a common oak is 7 to 14 cm long. The card shows the picture about 1.9 times larger.
                    let size = r.range(0.72, 1.14) * 0.53;
                    let half = size * r.range(0.025, 0.037);
                    let mut len = size * 0.105;
                    // Allow for the leaf's width even when it turns almost sideways.
                    let pad = dir.perp().abs() * half;
                    let room = Vec2::new(span.x * 0.5, span.y) - pad - at;
                    let lower = Vec2::new(-span.x * 0.5, 0.0) + pad - at;
                    for axis in 0..2 {
                        if dir[axis] > 0.0 { len = len.min(room[axis] / dir[axis]) }
                        if dir[axis] < 0.0 { len = len.min(lower[axis] / dir[axis]) }
                    }
                    blades.push(Leaf { at, dir, len, half, color: flush * r.range(0.85, 1.17),
                        lean: Vec2::new(r.normal(), r.normal()) * 0.50, seed: r.u32(), line: false, wood: false });
                }
            }
            out.extend(blades);
        }
        Leafage::Beech => return beech::summer(i, r, if i>=NEAR+3 { beech::far_reach(growth) } else { growth }),
        Leafage::Birch | Leafage::Hedge => {
            let (len, wide, n) = match k { Leafage::Birch => (0.055, 0.020, 20), _ => (0.030, 0.0095, 30) };
            let mut blades = vec![];
            for s in 0..8 { wood(&mut out, spine(s as f32 / 9.0), spine((s + 1) as f32 / 9.0), lerp(0.0020, 0.0009, s as f32 / 8.0) * if k == Leafage::Hedge { 0.6 } else { 1.0 }, twig) }
            for j in 0..n {
                let v = 0.10 + 0.68 * j as f32 / (n - 1) as f32;
                let side = if j % 2 == 0 { 1.0 } else { -1.0 };
                let a = if j == n - 1 { r.normal() * 0.2 } else { side * r.range(0.55, 1.35) };
                // Side twigs carry some of the leaves further out.
                let away = if r.chance(0.55) { r.range(0.06, 0.24) * span.x } else { 0.0 };
                let dir = Vec2::new(a.sin(), a.cos());
                let at = spine(v) + dir * away;
                wood(&mut out, spine(v), at + dir * len * 0.1, 0.0007, twig);
                let s = r.log_normal(1.0, 0.16);
                let color = if r.chance(0.03) { hex(0x9a8a42) } else { grown(r) };
                blades.push(Leaf { at: at + dir * len * 0.08, dir: (dir + Vec2::new(r.normal(), r.normal()) * 0.15).normalize(), len: len * s, half: wide * s * r.range(0.6, 1.0), color, lean: Vec2::new(r.normal(), r.normal()) * 0.28, seed: r.u32(), line: false, wood: false });
            }
            out.extend(blades);
        }
        Leafage::Ivy => out.push(Leaf { at: Vec2::ZERO, dir: Vec2::Y, len: span.y, half: span.x * 0.5, color: grown(r), lean: Vec2::ZERO, seed: r.u32(), line: false, wood: false }),
        Leafage::Reed if i < 12 => out.push(Leaf { at: Vec2::ZERO, dir: Vec2::Y, len: span.y, half: span.x * 0.46, color: young.lerp(old, r.f().powf(1.6)) * r.range(0.8, 1.1), lean: Vec2::ZERO, seed: r.u32(), line: false, wood: false }),
        Leafage::Reed => {
            // A seed head: brown-purple when young, a grey brush in winter. All in the narrow picture, so it is drawn stretched.
            let c = hex(0x6a5446).lerp(hex(0x8f8271), r.f());
            line(&mut out, Vec2::ZERO, Vec2::new(0.0, span.y * 0.9), 0.0007, c * 0.7);
            for j in 0..150 {
                let v = 0.02 + 0.86 * j as f32 / 150.0;
                let side = if j % 2 == 0 { 1.0 } else { -1.0 };
                let reach = span.x * 0.44 * (v * 3.0).min(1.0) * (1.05 - v).sqrt() * r.range(0.3, 1.0);
                line(&mut out, Vec2::new(0.0, v * span.y), Vec2::new(side * reach, (v + r.range(0.03, 0.10)) * span.y), 0.0006, c * r.range(0.7, 1.25));
            }
        }
        Leafage::Beard => {
            for _ in 0..46 {
                let mut p = Vec2::new(r.normal() * 0.22 * span.x, 0.0);
                let len = r.range(0.25, 0.97) * span.y;
                let (c, w) = (grown(r), r.range(0.0006, 0.0014));
                let mut d = 0.0;
                for _ in 0..12 {
                    d = d * 0.7 + r.normal() * 0.16;
                    let q = p + Vec2::new(d, 1.0) * len / 12.0;
                    let q = Vec2::new(q.x.clamp(-0.45 * span.x, 0.45 * span.x), q.y);
                    line(&mut out, p, q, w, c);
                    if r.chance(0.5) { line(&mut out, q, q + Vec2::new(r.normal() * 0.7, r.range(0.3, 1.0)) * 0.018, w * 0.7, c * 1.1) }
                    p = q;
                }
            }
        }
    }
    out
}
/// An ivy leaf: five lobes round the end of the stalk. Returns how far inside (0..1) and how near a vein.
fn ivy(p: Vec2, seed: u32) -> (f32, f32) {
    let q = p - Vec2::new(0.0, 0.24);
    let a = q.x.atan2(q.y);
    let r = q.length();
    let old = unit(hash_u32(seed));
    let mut reach = 0.20f32;
    let mut vein = 0f32;
    for (at, len) in [(0.0f32, 0.74), (1.05, lerp(0.50, 0.40, old)), (-1.05, lerp(0.50, 0.40, old)), (2.15, 0.30), (-2.15, 0.30)] {
        let len = len * (1.0 + 0.10 * (unit(hash_u32(seed ^ (at * 100.0) as i32 as u32)) - 0.5));
        let off = (a - at).abs();
        reach = smax(reach, len * (1.0 - (off / 0.80).powf(1.35)).max(0.0), 0.10);
        let v = Vec2::from_angle(std::f32::consts::FRAC_PI_2 - at);
        if q.dot(v) > 0.0 { vein = vein.max(smoothstep(0.022, 0.006, q.perp_dot(v).abs()) * smoothstep(len, len * 0.4, r)) }
    }
    // The stalk.
    let stalk = if q.y < 0.0 && p.y > 0.0 { smoothstep(0.022, 0.016, p.x.abs()) } else { 0.0 };
    (((reach - r) / reach.max(0.05)).max(stalk * 0.5), vein.max(stalk))
}
/// Thin strokes keep one colour from edge to edge: the normal shades them. This is the mean of the shade that was once painted here.
const FLAT: f32 = 0.875;
/// Nothing drawn.
const NONE: u16 = u16::MAX;
/// All sixteen pictures of one kind. Cut-out, for an alpha cut at one half: alpha is 1 on the leaf and 0 beside it. Only along a twig does it fall softly, over one pixel of the full size. The packed map's alpha says how much light passes.
pub(super) fn paint(k: Leafage, seed: u32, size: u32, tint: Vec3) -> PbrTextures {
    paint_tree(k, seed, size, tint, 1.)
}
pub(super) fn paint_tree(k: Leafage, seed: u32, size: u32, tint: Vec3, growth: f32) -> PbrTextures {
    paint_sprays(k,seed,size,tint,growth,None)
}
/// The strokes of each picture: both ends, half the width, and the colour.
/// One picture of a limb: how many metres it shows, and its strokes.
pub(super) type Fans = Vec<(f32, Vec<(Vec2,Vec2,f32,Vec3)>)>;
/// `branches` holds the limbs seen from afar. A bare tree adds the colour of its twigs, a hex number.
pub(super) fn paint_sprays(k: Leafage, seed: u32, size: u32, tint: Vec3, growth: f32, branches: Option<(Option<u32>,&Fans)>) -> PbrTextures {
    let n = size.next_power_of_two().clamp(256, 4096) as usize;
    let cell = n / SIDE;
    let span = k.span();
    let through = k.colors().2;
    if let Some((Some(twig), fans)) = branches { return birch::winter(seed, n, tint, twig, fans) }
    let things: Vec<Vec<Leaf>> = (0..SLOTS).map(|i| {
        let mut rng = Rng::new((seed as u64) << 8 ^ i as u64 ^ 0x1eaf);
        if let Some((_,fans)) = branches {
            let start = 8;
            if i < start {
                // The four near sprays each have a tone of their own. The far ones take the mean, or the tree would change its green on the way.
                let mean = (0..4).map(|i| Rng::new((seed as u64) << 8 ^ i ^ 0x1eaf).f()).sum::<f32>() / 4.;
                return birch::spray(i,&mut rng,(i >= 4).then_some(mean))
            }
            let mut strokes=Vec::new();
            if let Some((_,lines))=fans.get(i-start) {
                for &(a,b,r,c) in lines {wood(&mut strokes,a,b,r,c)}
            }
            strokes
        } else { arrange(k,i,&mut rng,growth) }
    }).collect();
    let texel = (span.x / 0.94 / cell as f32).max(span.y / 0.97 / cell as f32);
    let dots: Vec<([u8; 4], [u8; 4], [u8; 4], u16)> = (0..n * n).into_par_iter().map(|o| {
        let (x, y) = (o % n, o / n);
        let i = y / cell * SIDE + x / cell;
        let u = (((x % cell) as f32 + 0.5) / cell as f32 - 0.5) / 0.47;
        let v = (0.985 - ((y % cell) as f32 + 0.5) / cell as f32) / 0.97;
        let p = Vec2::new(u * span.x * 0.5, v * span.y);
        let mut hit = None;
        let mut owner = NONE;
        let mut wood_alpha = 0u8;
        if u.abs() <= 1.0 && (0.0..=1.0).contains(&v) {
            if k == Leafage::Beech && i >= NEAR+3 { hit = beech::interior(i, p, seed, &things[i], growth); }
            for (j, l) in things[i].iter().enumerate() {
                let q = p - l.at;
                let along = q.dot(l.dir) / l.len.max(1e-5);
                if !(-0.03..=1.03).contains(&along) { continue }
                let side = l.dir.perp_dot(q) * -1.0;
                if l.line {
                    // A thread thinner than a texel still has to show.
                    let half = l.half.max(texel * 0.55);
                    let half = if k == Leafage::Pine {
                        half * smoothstep(1.0, 0.90, along)
                    } else { half };
                    if l.wood && half > 0. {
                        // A one-texel ramp across the edge of a twig.
                        // Keep the same side of the cut even at a tie.
                        let a = to_u8(0.5 + (half - side.abs()) / texel);
                        wood_alpha = wood_alpha.max(if side.abs() < half { a.max(128) } else { a.min(127) });
                    }
                    if side.abs() < half {
                        let t = side / half;
                        let across = Vec2::new(l.dir.y, -l.dir.x) * t * 0.7;
                        hit = Some((l.color * FLAT, (across + l.lean).extend(0.7).normalize(), 0.7));
                        owner = j as u16;
                    }
                    continue;
                }
                if side.abs() > l.half { continue }
                if k == Leafage::Ivy {
                    let (deep, vein) = ivy(Vec2::new(u * 0.5, v), l.seed);
                    if deep > 0.0 {
                        let patch = fbm(Vec3::new(u * 1.5, v * 3.0, i as f32 * 5.0), 4, 0.6, seed ^ 5);
                        let c = l.color * (1.0 + 0.22 * patch) * (1.0 - 0.18 * smoothstep(0.12, 0.0, deep));
                        hit = Some((c.lerp(hex(0x9aa87c), vein * 0.55), Vec3::new(noise(Vec3::new(u * 2.0, v * 4.0, i as f32), seed) * 0.35 - vein * 0.05, noise(Vec3::new(u * 2.0, v * 4.0, i as f32 + 40.0), seed) * 0.35, 1.0).normalize(), 0.42 + 0.1 * patch));
                    }
                    continue;
                }
                if k == Leafage::Reed {
                    let w = (1.0 - ((v - 0.25).max(0.0) / 0.75).powf(1.8)).max(0.0) * lerp(0.7, 1.0, smoothstep(0.0, 0.2, v));
                    if u.abs() < w * 0.92 {
                        let rib = (u * 26.0 + unit(l.seed) * 6.0).cos();
                        let dry = smoothstep(0.55, 1.0, v + 0.35 * fbm(Vec3::new(u * 2.0, v * 7.0, i as f32 * 3.0), 3, 0.6, seed) + 0.5 * (unit(hash_u32(l.seed)) - 0.5));
                        hit = Some((l.color.lerp(hex(0x8f7d58), dry) * (1.0 + 0.10 * rib) * 0.955, Vec3::new(-u.signum() * 0.35 + 0.15 * rib, 0.0, 1.0).normalize(), 0.62));
                    }
                    continue;
                }
                let s = side / l.half;
                if along > 0.0 && along < 1.0 && s.abs() < shape(k, along, s.signum(), l.seed) {
                    let mid = smoothstep(0.14, 0.03, s.abs());
                    let rib = ((along * if k == Leafage::Oak { 7.0 } else { 9.0 } - s.abs() * 1.4) * std::f32::consts::TAU).cos();
                    let vein = mid.max(smoothstep(0.90, 1.0, rib) * 0.5);
                    // Each half of the blade folds up a little from the midrib and puffs between its veins.
                    let across = Vec2::new(l.dir.y, -l.dir.x);
                    let tilt = across * (-s.signum() * 0.28 * (1.0 - mid)) + l.dir * (0.12 * (along * 2.0 - 1.0) + 0.06 * (rib + 1.0).sin()) + l.lean;
                    let tilt = if k == Leafage::Oak {
                        let curl = unit(l.seed) - 0.5;
                        tilt + l.dir * (curl * 1.6 * along.powi(3)) + across * (curl * s * s + 0.18 * s)
                    } else { tilt };
                    let c = l.color * (1.0 + 0.10 * noise(Vec3::new(p.x * 90.0, p.y * 90.0, i as f32), seed)) * (1.0 - 0.12 * smoothstep(0.7, 1.0, along));
                    let c = if k == Leafage::Beech { beech::margin(l, along, s, c) } else { c };
                    hit = Some((c.lerp(c * 1.5 + 0.02, vein * 0.5), tilt.extend(1.0).normalize(), if k == Leafage::Hedge { 0.42 } else { BLADE }));
                    owner = j as u16;
                }
            }
        }
        match hit {
            Some((c, m, r)) => {
                let wood = owner != NONE && things[i][owner as usize].wood;
                let alpha = if wood { wood_alpha } else { 255 };
                let through = if k == Leafage::Beech && wood { 0. } else { through };
                let c = c * tint;
                let m = down(m) * 0.5 + 0.5;
                ([to_srgb8(c.x), to_srgb8(c.y), to_srgb8(c.z), alpha], [to_u8(m.x), to_u8(m.y), to_u8(m.z), 255], [255, to_u8(r), 0, to_u8(through)], owner)
            }
            None => ([0, 0, 0, wood_alpha], [128, 128, 255, 255], [255, 150, 0, 0], NONE),
        }
    }).collect();
    // Build every smaller mip from the original solid mask, so a thin
    // twig cannot lose its place in the distance through averaging.
    let coverage: Vec<_> = dots.iter().map(|d| d.0[3]).collect();
    let mut full: Vec<bool> = coverage.iter().map(|&a| a >= 128).collect();
    let owner: Vec<u16> = dots.iter().map(|d| d.3).collect();
    let mut maps = [0, 1, 2].map(|k| dots.iter().flat_map(|d| [d.0, d.1, d.2][k]).collect::<Vec<u8>>());
    let [a, b, c] = &mut maps;
    bleed(&mut [a, b, c], &mut full, n);
    a.chunks_exact_mut(4).zip(&dots).for_each(|(t, d)| t[3] = if d.0[3] >= 128 { 255 } else { 0 });
    let [a, b, c] = maps;
    let mut tex = PbrTextures {
        albedo: Tex::new(n as u32, n as u32, TexKind::Color, a),
        normal: Tex::new(n as u32, n as u32, TexKind::Normal, b),
        orm: Tex::new(n as u32, n as u32, TexKind::Linear, c),
    };
    if matches!(k, Leafage::Pine | Leafage::Oak) { spray_mips(&mut tex, k, &things, &owner, tint) } else {
        rough_mips(&mut tex, &coverage);
        keep_cover(&mut tex.albedo)
    }
    for (p, d) in tex.albedo.mips[0].chunks_exact_mut(4).zip(coverage) {
        p[3] = d;
    }
    if k == Leafage::Beech {
        beech::cover(&mut tex.albedo, growth);
        beech::hold(&mut tex, &things, tint);
    }
    tex
}
/// A real leaf is bent, so its glint is spread. In a smaller copy of the picture the bends of a leaf average to flat, and it would flash like a
/// scrap of paper. What the mean direction lost in length says how far the directions under it spread (von Mises-Fisher), and that much
/// rougher the copy has to be. `mean` is the plain mean of unit directions. The same sum as for the leaves of a crown in `bevy_artifactgen`.
fn rougher(own: f32, mean: Vec3) -> f32 {
    let m = mean.length().clamp(0.05, 1.0);
    (own.powi(4) + 2.0 * (1.0 - m * m) / (3.0 * m - m.powi(3))).sqrt().sqrt().min(1.0)
}
/// That for pictures whose smaller copies are plain averages. `solid`: the cut-out of the full picture.
fn rough_mips(tex: &mut PbrTextures, solid: &[u8]) {
    // Direction, roughness and count, summed over solid pixels.
    type Sum = (Vec3, f32, f32);
    fn four(wide: usize, at: impl Fn(usize) -> Sum) -> Vec<Sum> {
        let n = wide / 2;
        (0..n * n).map(|o| [0, 1, wide, wide + 1].iter().map(|k| at((o / n * wide + o % n) * 2 + k)).fold((Vec3::ZERO, 0.0, 0.0), |t, s| (t.0 + s.0, t.1 + s.1, t.2 + s.2))).collect()
    }
    let mut wide = tex.normal.size as usize;
    let (base, copies) = tex.orm.mips.split_first_mut().unwrap();
    let bump = &tex.normal.mips[0];
    // The full picture is read pixel by pixel. Sums of its size would take 320 MiB at 4096.
    let full = |o: usize| {
        if solid[o] < 128 { return (Vec3::ZERO, 0.0, 0.0) }
        let n = Vec3::new(bump[o * 4] as f32, bump[o * 4 + 1] as f32, bump[o * 4 + 2] as f32) / 127.5 - 1.0;
        (n.normalize_or(Vec3::Z), base[o * 4 + 1] as f32 / 255.0, 1.0)
    };
    let mut sums = vec![];
    for (level, m) in copies.iter_mut().enumerate() {
        let n = wide / 2;
        sums = if level == 0 { four(wide, full) } else { four(wide, |o| sums[o]) };
        for (p, s) in m.chunks_exact_mut(4).zip(&sums).filter(|(_, s)| s.2 > 0.0) { p[1] = to_u8(rougher(s.1 / s.2, s.0 / s.2)) }
        wide = n;
    }
}
/// Which stroke shows in each pixel of picture `i`, `cell` pixels wide, and how deep inside it the pixel lies, in pixels.
/// As in the full picture, later strokes cover earlier ones.
fn strokes(kind: Leafage, i: usize, spray: &[Leaf], cell: usize) -> Vec<(f32, u16)> {
    let mut out = vec![(-100f32, NONE); cell * cell];
    let scale = Vec2::new(0.94, 0.97) * cell as f32 / kind.span();
    let (foot, far) = (Vec2::new(0.5, 0.985) * cell as f32, i >= NEAR);
    for (j, l) in spray.iter().enumerate() {
        let thin = kind == Leafage::Pine && !l.wood;
        // Needles closer than a pixel join into lobes. Draw fewer of them the smaller the picture is.
        if thin && unit(hash_u32((i * 1024 + j) as u32 ^ 0x62b7)) > if far { 0.022 } else { 0.0052 } * cell as f32 { continue }
        let a = foot + l.at * Vec2::new(scale.x, -scale.y);
        let d = l.dir * l.len * Vec2::new(scale.x, -scale.y);
        // Give a needle a little extra reach when its tip would be swallowed by its neighbours.
        let d = if thin { d + d.normalize_or_zero() * (0.90 * unit(hash_u32(j as u32 ^ 713))).min(d.length() * 0.25) } else { d };
        let len = d.length().max(1e-4);
        let dir = d / len;
        let half = l.half * scale.x;
        let pad = half + 1.5;
        let (lo, hi) = ((a.min(a + d) - pad).max(Vec2::ZERO).as_uvec2(), (a.max(a + d) + pad).min(Vec2::splat(cell as f32 - 1.0)).max(Vec2::ZERO).as_uvec2());
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let p = Vec2::new(x as f32, y as f32) + 0.5 - a;
                let (along, across) = (p.dot(dir), dir.perp_dot(p));
                let v = (along / len).clamp(0.0, 1.0);
                let value = if thin {
                    half.max(0.5) + 0.04 - 0.08 * v - (p - d * v).length()
                } else if l.line {
                    // From afar the leaves come first; bare wood would turn the crown brown.
                    let shy = if kind == Leafage::Oak && (far || cell <= 32) { 0.45 } else { 0.0 };
                    half.max(if kind == Leafage::Pine { 0.39 } else { 0.30 }) - shy - (p - d * v).length()
                } else {
                    (half * oak_width(v, across.signum(), l.seed, l.len * scale.y) - across.abs()).min(along).min(len - along)
                };
                let o = &mut out[y * cell + x];
                if value > 0.0 || value > o.0 { *o = (value.max(o.0), j as u16) }
            }
        }
    }
    // A stroke must not touch the next picture when the engine blends pixels. Keep a rim free.
    for (o, v) in out.iter_mut().enumerate() {
        if o % cell == 0 || o % cell + 1 == cell || o / cell == 0 || o / cell + 1 == cell { *v = (-100.0, NONE) }
    }
    out
}
/// A plain average joins needles thinner than a pixel into lobes, and a pine turns into a maple. So each smaller copy
/// is drawn anew from the same strokes. Every picture keeps its own share of green, and colour, normal and roughness
/// of a pixel all come from the stroke one sees there.
fn spray_mips(tex: &mut PbrTextures, kind: Leafage, sprays: &[Vec<Leaf>], owner: &[u16], tint: Vec3) {
    let side = tex.albedo.size as usize;
    let whole = side / SIDE;
    let lut: Vec<f32> = (0..256).map(|i| hex(i as u32).z).collect();
    // The maps end where a picture is 8 pixels wide. In smaller ones there is no room for a rim, and neighbours run into each other.
    let last = (whole / 8).ilog2() as usize;
    for m in [&mut tex.albedo.mips, &mut tex.normal.mips, &mut tex.orm.mips] { m.truncate(last + 1) }
    let (a, b, c) = (&mut tex.albedo.mips, &mut tex.normal.mips, &mut tex.orm.mips);
    let ((base, small), (bump, bumps), (pack, packs)) = (a.split_first_mut().unwrap(), b.split_first_mut().unwrap(), c.split_first_mut().unwrap());
    let (base, bump, pack) = (&*base, &*bump, &*pack);
    // Sums over some pixels of the full picture: colour, normal, roughness, how many.
    type Sum = (Vec3, Vec3, f32, f32);
    let add = |t: &mut Sum, o: usize| {
        t.0 += Vec3::new(lut[base[o] as usize], lut[base[o + 1] as usize], lut[base[o + 2] as usize]);
        t.1 += Vec3::new(bump[o] as f32, bump[o + 1] as f32, bump[o + 2] as f32) / 127.5 - 1.0;
        t.2 += pack[o + 1] as f32;
        t.3 += 1.0;
    };
    let through = to_u8(kind.colors().2);
    // What each stroke looks like as a whole, for the places where the full picture hides it.
    let own: Vec<(Vec<Sum>, Sum)> = (0..SLOTS).into_par_iter().map(|i| {
        let mut sums = vec![(Vec3::ZERO, Vec3::ZERO, 0f32, 0f32); sprays[i].len()];
        // The mean of the picture counts only what one sees, so it comes before the stand-ins below.
        let mut seen: Sum = (Vec3::ZERO, Vec3::ZERO, 0.0, 0.0);
        for y in 0..whole {
            for x in 0..whole {
                let o = (i / SIDE * whole + y) * side + i % SIDE * whole + x;
                if owner[o] != NONE { add(&mut sums[owner[o] as usize], o * 4); add(&mut seen, o * 4) }
            }
        }
        for (t, l) in sums.iter_mut().zip(&sprays[i]).filter(|(t, _)| t.3 == 0.0) {
            *t = (l.color * tint * if l.line { FLAT } else { 1.0 }, down(l.lean.extend(if l.line { 0.7 } else { 1.0 }).normalize()), if l.line { 178.0 } else { BLADE * 255.0 }, 1.0);
        }
        (sums, seen)
    }).collect();
    for (level, ((colors, bumps), packs)) in small.iter_mut().zip(bumps).zip(packs).enumerate() {
        let step = 2usize << level;
        let n = side / step;
        let cell = n / SIDE;
        // How many pixels each picture gets. What rounding leaves over goes to the next one, so the sum stays true.
        let mut due = 0f64;
        let share: Vec<usize> = own.iter().map(|(_, seen)| {
            due += seen.3 as f64 / (step * step) as f64;
            let take = due.round();
            due -= take;
            take as usize
        }).collect();
        // Colour, normal, packed map of one pixel, or only its alpha where no stroke is near.
        type Dot = (Option<(Vec3, [u8; 3], u8)>, u8);
        let pictures: Vec<Vec<Dot>> = (0..SLOTS).into_par_iter().map(|i| {
            let corner = |o: usize| ((i / SIDE * cell + o / cell) * step * side) + (i % SIDE * cell + o % cell) * step;
            // Pixels of the full picture under pixel `o` that show stroke `j`.
            let under = |o: usize, j: u16| {
                let mut t: Sum = (Vec3::ZERO, Vec3::ZERO, 0.0, 0.0);
                for y in 0..step {
                    let row = corner(o) + y * side;
                    for q in row..row + step { if owner[q] == j { add(&mut t, q * 4) } }
                }
                t
            };
            let look = |t: Sum| {
                let bump = t.1.normalize_or(Vec3::Z) * 0.5 + 0.5;
                (t.0 / t.3, bump.to_array().map(to_u8), to_u8(rougher(t.2 / t.3 / 255.0, t.1 / t.3)))
            };
            let (score, mut looks): (Vec<f32>, Vec<_>) = strokes(kind, i, &sprays[i], cell).into_iter().enumerate().map(|(o, (value, j))| (value, (j != NONE).then(|| {
                let t = under(o, j);
                look(if t.3 > 0.0 { t } else { own[i].0[j as usize] })
            }))).unzip();
            let mut alpha = vec![0u8; cell * cell];
            let take = share[i];
            if take >= alpha.len() { alpha.fill(255) } else if take > 0 {
                // Exactly the nearest area one can show. The slope lets the engine blend on both sides of the cut.
                let gain = if kind == Leafage::Pine { 1.85 } else { 1.4 };
                let mut order: Vec<usize> = (0..alpha.len()).collect();
                let edge = { let (_, pivot, _) = order.select_nth_unstable_by(take, |&a, &b| score[b].total_cmp(&score[a]).then(a.cmp(&b))); score[*pivot] };
                for (rank, o) in order.into_iter().enumerate() {
                    let v = to_u8(0.5 + (score[o] - edge) * gain);
                    alpha[o] = if rank < take { v.max(128) } else { v.min(127) };
                }
            }
            // A few strokes stand for all of them. Even out what they are brighter or darker than the full picture.
            let seen = own[i].1;
            let shown = looks.iter().zip(&alpha).filter(|(_, a)| **a >= 128).filter_map(|(l, _)| l.as_ref()).fold((Vec3::ZERO, 0.0), |t, l| (t.0 + l.0, t.1 + 1.0));
            if seen.3 > 0.0 && shown.1 > 0.0 {
                let even = (seen.0 / seen.3 / (shown.0 / shown.1).max(Vec3::splat(1e-4))).clamp(Vec3::splat(0.75), Vec3::splat(1.33));
                for l in looks.iter_mut().flatten() { l.0 *= even }
            }
            looks.into_iter().zip(alpha).collect()
        }).collect();
        for (i, picture) in pictures.iter().enumerate() {
            for (o, (look, alpha)) in picture.iter().enumerate() {
                let q = ((i / SIDE * cell + o / cell) * n + i % SIDE * cell + o % cell) * 4;
                if let Some((color, bump, rough)) = look {
                    colors[q..q + 3].copy_from_slice(&color.to_array().map(to_srgb8));
                    bumps[q..q + 3].copy_from_slice(bump);
                    packs[q..q + 4].copy_from_slice(&[255, *rough, 0, through]);
                }
                colors[q + 3] = *alpha;
            }
        }
    }
}

/// Smaller copies of a cut-out blur its alpha, and the tree goes bald in the distance. This keeps the share above one half.
pub(super) fn keep_cover(t: &mut Tex) {
    let share = |m: &[u8], cut: f32| m.chunks_exact(4).filter(|p| p[3] as f32 >= cut).count() as f32 * 4.0 / m.len() as f32;
    let want = share(&t.mips[0], 128.0);
    for m in t.mips.iter_mut().skip(1).filter(|m| m.len() >= 64) {
        let (mut lo, mut hi) = (1.0f32, 255.0f32);
        for _ in 0..10 {
            let c = (lo + hi) * 0.5;
            if share(m, c) > want { lo = c } else { hi = c }
        }
        let k = 128.0 / hi;
        m.chunks_exact_mut(4).for_each(|p| p[3] = (p[3] as f32 * k).min(255.0) as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{skin::TreeKind, tree::generate_tree};
    /// What a smaller copy of a bent leaf loses in bends it must gain in roughness, or whole leaves flash white.
    #[test]
    fn a_smaller_picture_of_a_bent_leaf_is_rougher() {
        assert!((rougher(0.55, Vec3::Z) - 0.55).abs() < 1e-6, "a flat leaf changes");
        // Two halves folded up by 0.28 each, with a leaf's own roughness: by hand from the formula.
        let fold = (Vec3::new(0.28, 0.0, 1.0).normalize() + Vec3::new(-0.28, 0.0, 1.0).normalize()) * 0.5;
        let m = 1.0 / (1.0f32 + 0.28 * 0.28).sqrt();
        let want = (0.55f32.powi(4) + 2.0 * (1.0 - m * m) / (3.0 * m - m * m * m)).powf(0.25);
        assert!((rougher(0.55, fold) - want).abs() < 1e-5 && want > 0.62 && want < 0.66, "{want}");
        let mut wrong = vec![];
        for k in [Leafage::Oak, Leafage::Pine, Leafage::Beech, Leafage::Birch, Leafage::Hedge, Leafage::Ivy, Leafage::Reed, Leafage::Beard] {
            let t = paint_tree(k, 3, 512, Vec3::ONE, 1.0);
            let mean = |i: usize| {
                let v: Vec<f32> = t.orm.mips[i].chunks_exact(4).zip(t.albedo.mips[i].chunks_exact(4)).filter(|(_, a)| a[3] >= 128).map(|(p, _)| p[1] as f32 / 255.0).collect();
                v.iter().sum::<f32>() / v.len() as f32
            };
            let all: Vec<f32> = (0..5).map(mean).collect();
            println!("{k:?}: {all:.3?}");
            // The blades of trees have the roughness of a beech leaf, and most of their full picture is blade.
            if matches!(k, Leafage::Oak | Leafage::Beech | Leafage::Birch) {
                let blade = t.orm.mips[0].chunks_exact(4).zip(t.albedo.mips[0].chunks_exact(4)).filter(|(p, a)| a[3] >= 128 && p[1] == 151).count();
                let solid = t.albedo.mips[0].chunks_exact(4).filter(|a| a[3] >= 128).count();
                if blade * 2 < solid { wrong.push(k) }
            }
            // The leaf of an ivy is almost flat, and the two halves of a reed stay apart even in small copies. They have little to lose.
            let least = if matches!(k, Leafage::Ivy | Leafage::Reed) { 0.005 } else { 0.015 };
            if !(all.windows(2).all(|w| w[1] > w[0] - 0.01) && all[4] > all[0] + least && all[4] < 0.95) { wrong.push(k) }
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }
    /// What the normal map says at a pixel, turned by the card it hangs on: right, up and towards the eye.
    fn on_card(card: &MeshData, bump: &[u8]) -> Vec3 {
        let (n, t) = (card.nrm[0], card.tan[0]);
        let b = [0, 1, 2].map(|c| bump[c] as f32 / 127.5 - 1.0);
        t.truncate() * b[0] + n.cross(t.truncate()) * t.w * b[1] + n * b[2]
    }
    /// A round stroke leans outwards from its middle and the two halves of a blade lean inwards, upright and lying alike. Once every lean went
    /// the wrong way along the height of the picture, and the upper rim of a needle took its light from below.
    #[test]
    fn leaves_and_strokes_lean_the_way_they_are_drawn() {
        let seed = 3u32;
        let mut wrong = vec![];
        // A birch in leaf as its tree paints it: sprays of its own, and whole limbs in the pictures behind them.
        let limb = |i: usize| { let x = (i as f32 - 3.5) * 0.02; (1.0, vec![(Vec2::new(-0.08, 0.10 + x), Vec2::new(0.08, 0.10 - x), 0.004, Vec3::ONE), (Vec2::new(x, 0.02), Vec2::new(-x, 0.30), 0.004, Vec3::ONE)]) };
        let limbs: Fans = (0..SLOTS - 8).map(limb).collect();
        let dice = |i: usize| Rng::new((seed as u64) << 8 ^ i as u64 ^ 0x1eaf);
        let tone = (0..4).map(|i| dice(i).f()).sum::<f32>() / 4.0;
        let kinds = [Leafage::Oak, Leafage::Pine, Leafage::Beech, Leafage::Birch, Leafage::Hedge, Leafage::Reed, Leafage::Beard, Leafage::Ivy].map(|k| (k, false));
        for (k, real) in kinds.into_iter().chain([(Leafage::Birch, true)]) {
            let t = if real { paint_sprays(k, seed, 2048, Vec3::ONE, 1.0, Some((None, &limbs))) } else { paint_tree(k, seed, 2048, Vec3::ONE, 1.0) };
            let (n, cell, span) = (2048, 2048 / SIDE, k.span());
            // Against the drawing, right and up: blades, then strokes. After that each smaller copy against the full picture.
            let mut fill = [(0f32, 0f32); 2];
            let (mut sums, mut copies) = ([[(0f32, 0f32); 2]; 2], [[(0f32, 0f32); 2]; 3]);
            for i in 0..SLOTS {
                let mut card = MeshData::default();
                super::super::card(&mut card, Vec3::ZERO, Vec3::Y, Vec3::Z, span, i, 0.0, 1, Vec3::ZERO, [0.0; 2], 1.0);
                for (n, t) in card.nrm.iter_mut().zip(&mut card.tan) { (*n, *t) = (Vec3::Z, Vec3::X.extend(t.w)) }
                let (low, high) = (card.uv[0], card.uv[3]);
                let things = match i {
                    _ if !real => arrange(k, i, &mut dice(i), 1.0),
                    0..8 => birch::spray(i, &mut dice(i), (i >= 4).then_some(tone)),
                    _ => { let mut s = vec![]; for &(a, b, r, c) in &limbs[i - 8].1 { wood(&mut s, a, b, r, c) } s }
                };
                let solid = |o: usize| t.albedo.mips[0][o * 4 + 3] >= 128;
                let place = |x: usize, y: usize| (i / SIDE * cell + y) * n + i % SIDE * cell + x;
                for (x, y) in (0..cell * cell).map(|o| (o % cell, o / cell)).filter(|(x, y)| solid(place(*x, *y))) {
                    let o = place(x, y);
                    // The card itself says which place of the world shows this pixel.
                    let uv = (Vec2::new((o % n) as f32, (o / n) as f32) + 0.5) / n as f32;
                    let share = (uv - low) / (high - low);
                    let p = card.pos[0].lerp(card.pos[3], share.x).with_y(lerp(card.pos[0].y, card.pos[3].y, share.y)).truncate();
                    let lean = on_card(&card, &t.normal.mips[0][o * 4..]);
                    if k == Leafage::Ivy {
                        // No side of its waves is the upper one, so only the drawing can say.
                        let up = noise(Vec3::new(p.x / span.x * 4.0, p.y / span.y * 4.0, i as f32 + 40.0), seed) * 0.35;
                        sums[1][1] = (sums[1][1].0 + lean.y * up, sums[1][1].1 + up * up);
                        continue;
                    }
                    if k == Leafage::Reed && i < 12 {
                        if t.normal.mips[0][o * 4 + 1] != 128 { wrong.push(format!("the blade of a reed leans at {x} {y}")); break }
                        continue;
                    }
                    let texel = (span.x / 0.94).max(span.y / 0.97) / cell as f32;
                    let across = |l: &Leaf| l.dir.y * (p - l.at).x - l.dir.x * (p - l.at).y;
                    let along = |l: &Leaf| (p - l.at).dot(l.dir) / l.len.max(1e-5);
                    let Some(l) = things.iter().rev().find(|l| {
                        let (a, s) = (along(l), across(l).abs());
                        if l.line { (-0.03..=1.03).contains(&a) && s < l.half.max(texel * 0.55) } else { a > 0.0 && a < 1.0 && s / l.half < shape(k, a, across(l).signum(), l.seed) }
                    }) else {
                        // The fill of a far beech has waves and no upper side either.
                        if k == Leafage::Beech && i >= NEAR + 3 && let Some((_, drawn, _)) = beech::interior(i, p, seed, &things, 1.0) {
                            for c in 0..2 { fill[c] = (fill[c].0 + lean[c] * drawn[c], fill[c].1 + drawn[c] * drawn[c]) }
                        }
                        continue
                    };
                    let out = Vec2::new(l.dir.y, -l.dir.x) * across(l).signum();
                    for c in 0..2 { let s = &mut sums[l.line as usize][c]; *s = (s.0 + lean[c] * out[c], s.1 + out[c] * out[c]) }
                }
                for (level, sum) in copies.iter_mut().enumerate() {
                    let step = 2usize << level;
                    for (x, y) in (0..(cell / step).pow(2)).map(|o| (o % (cell / step), o / (cell / step))) {
                        let under: Vec<usize> = (0..step * step).map(|q| place(x * step + q % step, y * step + q / step)).filter(|o| solid(*o)).collect();
                        let small = (i / SIDE * cell / step + y) * (n / step) + i % SIDE * cell / step + x;
                        if under.len() * 2 < step * step || t.albedo.mips[level + 1][small * 4 + 3] < 128 { continue }
                        let full = under.iter().map(|o| on_card(&card, &t.normal.mips[0][o * 4..])).sum::<Vec3>() / under.len() as f32;
                        let lean = on_card(&card, &t.normal.mips[level + 1][small * 4..]);
                        for c in 0..2 { sum[c] = (sum[c].0 + lean[c] * full[c], sum[c].1 + full[c] * full[c]) }
                    }
                }
            }
            let share = |s: [(f32, f32); 2]| s.map(|(a, b)| if b > 1.0 { a / b } else { f32::NAN });
            let ([blades, strokes], copies) = (sums.map(share), copies.map(share));
            println!("{k:?}{}, right and up: blades {blades:.2?}, strokes {strokes:.2?}, smaller copies against the full picture {copies:.2?}", if real { " on its tree" } else { "" });
            if k == Leafage::Beech {
                let fill = share(fill);
                println!("Beech, the fill of its far pictures: {fill:.2?}");
                if !fill.iter().all(|v| (0.9..1.1).contains(v)) { wrong.push(format!("the fill of a far beech leans another way, {fill:.2?}")) }
            }
            // Each kind has to show what it has. No number is wrong too, so every check asks for what is right.
            let has_blades = matches!(k, Leafage::Oak | Leafage::Beech | Leafage::Birch | Leafage::Hedge);
            if has_blades && !blades.iter().all(|v| *v < -0.05) { wrong.push(format!("{k:?}: its blades do not lean inwards, {blades:.2?}")) }
            let strokes = if k == Leafage::Ivy { &strokes[1..] } else { &strokes[..] };
            if !strokes.iter().all(|v| *v > 0.2) { wrong.push(format!("{k:?}: its strokes do not lean outwards, {strokes:.2?}")) }
            if !copies.iter().flatten().all(|v| *v > 0.4) { wrong.push(format!("{k:?}: a smaller copy leans another way, {copies:.2?}")) }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }
    /// A stroke that the full picture hides has no pixels to take its lean from. A smaller copy that shows it goes by the stroke itself.
    #[test]
    fn a_hidden_stroke_leans_right_in_a_smaller_copy() {
        const N: usize = 512;
        let fill = |c: [u8; 4], kind| Tex::new(N as u32, N as u32, kind, c.repeat(N * N));
        let mut t = PbrTextures { albedo: fill([0; 4], TexKind::Color), normal: fill([128, 128, 255, 255], TexKind::Normal), orm: fill([255, 150, 0, 0], TexKind::Linear) };
        let (span, cell) = (Leafage::Oak.span(), N / SIDE);
        // Two alike side by side. The right one lies flat and shows, so there is something to draw. The left one is hidden and leans.
        let sprays: Vec<Vec<Leaf>> = (0..SLOTS).map(|_| {
            let mut s = vec![];
            for x in [-0.2, 0.2] { line(&mut s, Vec2::new(x, 0.1) * span, Vec2::new(x, 0.9) * span, 0.02, Vec3::ONE) }
            s[0].lean = Vec2::new(0.3, 0.6);
            s
        }).collect();
        let owner: Vec<u16> = (0..N * N).map(|o| {
            let (u, v) = ((((o % N % cell) as f32 + 0.5) / cell as f32 - 0.5) / 0.47, (0.985 - ((o / N % cell) as f32 + 0.5) / cell as f32) / 0.97);
            if (u * 0.5 - 0.2).abs() * span.x < 0.02 && (0.1..0.9).contains(&v) { 1 } else { NONE }
        }).collect();
        spray_mips(&mut t, Leafage::Oak, &sprays, &owner, Vec3::ONE);
        let mut card = MeshData::default();
        super::super::card(&mut card, Vec3::ZERO, Vec3::Y, Vec3::Z, span, 0, 0.0, 1, Vec3::ZERO, [0.0; 2], 1.0);
        for (n, t) in card.nrm.iter_mut().zip(&mut card.tan) { (*n, *t) = (Vec3::Z, Vec3::X.extend(t.w)) }
        for level in 1..t.normal.mips.len() {
            let half = N >> level;
            // Only what one sees, left and right of the middle of each picture.
            let mut seen = [vec![], vec![]];
            for (o, (bump, color)) in t.normal.mips[level].chunks_exact(4).zip(t.albedo.mips[level].chunks_exact(4)).enumerate() {
                if color[3] >= 128 { seen[(o % half % (half / SIDE) * 2 >= half / SIDE) as usize].push(on_card(&card, bump)) }
            }
            println!("copy {level}: one sees {} pixels of the hidden stroke, the first leans {:.2?}, and {} of the other", seen[0].len(), seen[0].first(), seen[1].len());
            assert!(!seen[0].is_empty() && seen[0].iter().all(|l| l.x > 0.2 && l.y > 0.4), "copy {level}: {:.2?}", seen[0].first());
            assert!(!seen[1].is_empty() && seen[1].iter().all(|l| l.truncate().length() < 0.02), "copy {level}: the flat stroke leans, {:.2?}", seen[1].first());
        }
    }
    /// The cards of an oak grow with the tree, but its leaves must not: once a 20 m oak had leaves of 14 cm.
    #[test]
    fn leaves_of_tall_oaks_keep_their_size() {
        for height in [12.0, 16.0, 20.0] {
            let p = TreeParams { bark_size: Some(256), texture_size: 256, ..TreeParams::fit(TreeKind::Oak, height, 1) };
            // Six corners make a near card, folded by 0.52 on both sides of its middle.
            let tree = generate_tree(&p);
            let mut cards: Vec<f32> = tree.lods[0].leaves.pos.chunks_exact(6).map(|c| c[0].distance(c[2]) / 0.52f32.cos()).collect();
            cards.sort_by(f32::total_cmp);
            let metres = cards[cards.len() / 2] / Leafage::Oak.span().x;
            let blades: Vec<f32> = (0..NEAR)
                .flat_map(|i| arrange(Leafage::Oak, i, &mut Rng::new((p.seed as u64) << 8 ^ i as u64 ^ 0x1eaf), oak_scale(&p)))
                .filter(|l| !l.wood)
                .map(|l| l.len)
                .collect();
            let long = blades.iter().sum::<f32>() / blades.len() as f32 * metres;
            assert!((0.07..0.12).contains(&long), "leaves of an oak of {height} m are {:.1} cm long", long * 100.0);
        }
    }
    /// The leaves of a growing oak stay where they are, so their pictures must not all change at one step. Once every picture of a level was drawn anew whenever its number of shoots went up by one.
    #[test]
    fn a_growing_oak_changes_its_leaves_one_by_one() {
        let mut bad = vec![];
        for h in [12.0f32, 13.5, 16.0, 20.0, 25.0] {
            // For each step of 0.001 the share of leaves on each level that come, go or move in their picture.
            // Three dozen trees. On seed 25 one leaf at the edge of a picture once shifted the dice of its whole twig.
            let trees: Vec<(Vec<[f32; 3]>, Vec<String>)> = (1..=36u32).into_par_iter().map(|seed| {
                let size = |k: usize| oak_scale(&TreeParams::fit(TreeKind::Oak, h, seed).aged(k as f32 / 1000.0));
                let leaves = |growth: f32| (0..SLOTS).map(|i| arrange(Leafage::Oak, i, &mut Rng::new((seed as u64) << 8 ^ i as u64 ^ 0x1eaf), growth).iter().filter(|l| !l.wood).map(|l| (l.seed, l.dir)).collect::<Vec<_>>()).collect::<Vec<_>>();
                let shows = |growth: f32| [0, 1, 2].map(|level| (0..[3000u32, 1500, 1000][level]).map(|q| oak_slot(level, q % 214 == 0, &mut Rng::new((seed as u64) << 32 | hash_u32(q * 3 + level as u32) as u64), growth)).collect::<Vec<_>>());
                let (mut was, mut pictures, mut shown) = (size(0), leaves(size(0)), shows(size(0)));
                let mut seen = vec![];
                let shares = (1..=1000).map(|k| {
                    let now = size(k);
                    if now == was { return [0.0; 3] }
                    let (new, shows) = (leaves(now), shows(now));
                    // Of the leaves of a picture, the share that is not there before and after at the same turn.
                    let other: Vec<f32> = pictures.iter().zip(&new).map(|(a, b)| {
                        let same = a.iter().filter(|x| b.iter().any(|y| y.0 == x.0 && y.1.dot(x.1) > 0.999)).count() as f32;
                        1.0 - same / a.len().max(b.len()) as f32
                    }).collect();
                    // A picture that a spray shows before or after this step may get a leaf or a shoot, no more.
                    for i in 0..SLOTS { if other[i] > 0.12 && shown.iter().chain(&shows).any(|s| s.contains(&i)) { seen.push(format!("{h} m, seed {seed}, growth {was} to {now}: {:.2} of picture {i} is new in plain sight", other[i])) } }
                    let out = [0, 1, 2].map(|level| shown[level].iter().zip(&shows[level]).map(|(a, b)| if a == b { other[*a] } else { 1.0 }).sum::<f32>() / shows[level].len() as f32);
                    (was, pictures, shown) = (now, new, shows);
                    out
                }).collect();
                (shares, seen)
            }).collect();
            bad.extend(trees.iter().flat_map(|t| t.1.iter().cloned()));
            for level in 0..3 {
                let mean = trees.chunks_exact(12).flat_map(|dozen| (0..1000).map(|k| dozen.iter().map(|t| t.0[k][level]).sum::<f32>() / 12.0)).fold(0.0, f32::max);
                let most = trees.iter().flat_map(|t| &t.0).map(|t| t[level]).fold(0.0, f32::max);
                println!("oak of {h} m, level {level}: at one step at most {mean:.4} of the leaves change on the mean of twelve trees, {most:.4} on one tree");
                if mean > 0.12 || most > 0.15 { bad.push(format!("{h} m, level {level}: {mean:.3}, {most:.3}")) }
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
    /// Tall oaks got new dice for their leaves so that they can grow leaf by leaf. They must look as they did before: here are the cover and the mean colour their pictures had then, close by, on the middle level and on the farthest.
    /// The mean of twelve trees counts. Single pictures always differed, by about 4 percent in cover and 8 in colour, for each has dice of its own.
    /// The colour may differ by 2 percent close by and by 4 further away, where only three pictures count.
    #[test]
    fn tall_oaks_kept_their_look_with_new_dice() {
        let was = [
        (14.5, [[0.1651, 82.67, 101.95, 47.95], [0.2526, 81.06, 99.34, 47.28], [0.2482, 81.90, 96.64, 47.37]]),
        (16., [[0.1604, 82.34, 101.49, 47.81], [0.2617, 80.32, 98.42, 47.00], [0.2455, 80.44, 94.50, 46.72]]),
        (20., [[0.1486, 82.46, 101.25, 47.85], [0.2497, 81.76, 98.85, 47.48], [0.2494, 82.54, 94.82, 47.43]]),
        (25., [[0.1426, 82.44, 101.00, 47.81], [0.2564, 78.56, 95.17, 46.18], [0.2517, 81.18, 92.53, 46.84]]),
        ];
        for (h, was) in was {
            let trees: Vec<[[f64; 4]; 3]> = (1..=12u32).into_par_iter().map(|seed| {
                let a = paint_tree(Leafage::Oak, seed, 1024, Vec3::ONE, oak_scale(&TreeParams::fit(TreeKind::Oak, h, seed))).albedo;
                [1..NEAR, NEAR..NEAR + 3, NEAR + 3..SLOTS].map(|which| {
                    let (mut green, mut colour, count) = (0f64, [0f64; 3], which.len() * 256 * 256);
                    for i in which { for o in 0..256 * 256 {
                        let q = &a.mips[0][((i / SIDE * 256 + o / 256) * 1024 + i % SIDE * 256 + o % 256) * 4..][..4];
                        if q[3] >= 128 { green += 1.0; for k in 0..3 { colour[k] += q[k] as f64 } }
                    } }
                    [green / count as f64, colour[0] / green, colour[1] / green, colour[2] / green]
                })
            }).collect();
            for level in 0..3 {
                let off = [0, 1, 2, 3].map(|k| trees.iter().map(|t| t[level][k]).sum::<f64>() / 12.0 / was[level][k] - 1.0);
                println!("oak of {h} m, level {level}: cover and colour against the former pictures {off:+.4?}");
                // From 14 to 15 m an oak stands in the middle of the move to larger twigs, and part of its pictures still show the smaller ones. They cover 6 percent less. Before, all changed at one size.
                let cover = if h == 14.5 && level == 0 { 0.07 } else { 0.02 };
                assert!(off[0].abs() < cover && off[1..].iter().all(|c| c.abs() < if level == 0 { 0.02 } else { 0.04 }), "an oak of {h} m, level {level}: {off:+.4?}");
            }
        }
    }
    /// No spray shows a picture just before or just after it is drawn anew, not one, and the golden ones are no exception.
    #[test]
    fn a_picture_is_drawn_anew_only_while_no_spray_shows_it() {
        for i in 0..SLOTS {
            let turn = if i < NEAR { near_turn(i) } else if let Some(at) = redrawn(i) { lerp(FAR_MOVE.0, FAR_MOVE.1, at) } else { continue };
            // A step of 0.001 of the age is less than 0.0025 of the size, so it cannot jump over this stretch.
            for off in [-0.0038, -0.002, -0.0005, 0.0005, 0.002, 0.0038] {
                for level in if i < NEAR { 0..1 } else { 1..3 } { for golden in [false, true] {
                    let shown = (0..20_000u32).filter(|q| oak_slot(level, golden, &mut Rng::new(hash_u32(*q) as u64), turn + off) == i).count();
                    assert_eq!(shown, 0, "of 20000 sprays, golden: {golden}, show picture {i} on level {level} at {} from its turn", off);
                } }
            }
        }
        for h in [12.0f32, 13.5, 14.5, 16.0, 20.0, 25.0, 30.0, 40.0] { for k in 0..1000 {
            let size = |k: usize| oak_scale(&TreeParams::fit(TreeKind::Oak, h, 1).aged(k as f32 / 1000.0));
            assert!((size(k + 1) - size(k)).abs() < 0.0025, "an oak of {h} m grows by {} at age {k}", size(k + 1) - size(k));
        } }
    }
}
