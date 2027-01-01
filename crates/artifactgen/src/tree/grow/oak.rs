//! The winter twigs of an oak. Its buds crowd at the end of each shoot, one big one with smaller ones close around it, and the buds further down mostly
//! sleep. So next year several shoots start from almost one spot. That makes the knots and the tufts, and where a side shoot goes on, the zigzag.
//! Judged from references/photos/oak_winter: limb_to_twigs.jpg, crown_top.jpg and the three close-ups of buds.
use super::*;

/// Young oak wood in winter is grey brown, its buds are red brown.
pub(in crate::tree) const TWIG: u32 = 0x62564a;
/// The last years are lighter.
const YOUNG: u32 = 0x877a66;
const BUD: u32 = 0x6e4a38;
/// How many pictures there are of each size, how large each size is for the height of the largest, and how many years it grew.
const EACH: usize = 4;
const SIZES: [(f32, usize); 3] = [(0.5, 3), (0.75, 4), (1.1, 6)];
/// How wide a picture is for its height.
const WIDE: f32 = 0.95;
/// Half the thickness of a twig at its foot, in thousandths of its length. The wood it goes on from ends as thick.
const FOOT: f32 = 10.;
/// Wood thicker than this, by half, is old. It carries only a rare shoot.
const OLD: f32 = 0.06;

/// How tall a twig picture of this tree is, in metres.
fn reach(h: f32) -> f32 { (0.055 * h).clamp(0.3, 1.0) }

/// One picture, `metres` tall, of a twig that grew for `years`. The oldest wood comes first, so a small copy can stop early and nothing hangs loose.
/// A young oak makes long shoots and few at a time, an old one short ones in tight tufts.
fn sprig(seed: u32, kind: usize, metres: f32, years: usize, old: f32) -> Vec<(Vec2, Vec2, f32, Vec3)> {
    struct Shoot { at: Vec2, turn: f32, long: f32, thick: f32, left: usize, main: bool }
    let mut r = Rng::new((seed as u64) << 32 ^ kind as u64 ^ 0x0a4b);
    let (wood, bud) = (hex(TWIG) * r.range(0.92, 1.08), hex(BUD));
    let way = |a: f32| Vec2::new(a.sin(), a.cos());
    // One way goes from the foot to the last tuft. It thins out evenly, so the eye can follow it.
    let (tip, foot) = (0.0016f32, FOOT * 0.001 * metres);
    let tone = |t: f32| wood.lerp(hex(YOUNG), smoothstep(0.006, 0.002, t));
    let (mut out, mut knots, mut buds) = (vec![], vec![], vec![]);
    let first_long = 0.5;
    let mut now = vec![Shoot { at: Vec2::ZERO, turn: r.range(-0.1, 0.1), long: first_long, thick: foot, left: years - 1, main: true }];
    while !now.is_empty() {
        let mut next = vec![];
        for s in now {
            // Within one year a shoot bows a little, and towards the light.
            let (mut at, mut turn, bow) = (s.at, s.turn, r.range(-0.16, 0.16));
            let end = lerp(tip, s.thick, s.left as f32 / (s.left + 1) as f32);
            let mut before = at;
            for j in 0..3 {
                turn = turn * 0.93 + bow * (1. - j as f32) + r.range(-0.1, 0.1) * (1. + old);
                before = at;
                at += way(turn) * s.long / 3.;
                let thick = lerp(s.thick, end, (j as f32 + 0.5) / 3.);
                out.push((before, at, thick, tone(thick)));
            }
            if s.left == 0 {
                // One big bud, and two to five smaller ones close around it.
                buds.push((at, at + way(turn) * 0.0026, 0.0012, bud));
                for _ in 0..2 + r.int(4) {
                    let a = turn + r.range(-0.9, 0.9);
                    buds.push((at, at + way(a) * 0.002, 0.0009, bud));
                }
                continue;
            }
            knots.push((at - way(turn) * end, at + way(turn) * end, 1.7 * end, tone(end)));
            // Each of these buds makes a shoot of its own length. One goes on for the twig, and often it is not the middle one.
            // On the lower part of the way most of them died long ago. So there is air between the tufts.
            let many = if s.main && s.left > 3 { 1 + !r.chance(0.12 * old) as usize } else { 2 + r.chance(lerp(0.5, 0.85, old)) as usize + r.chance(lerp(0.1, 0.5, old)) as usize };
            let side = if r.chance(0.5) { 1. } else { -1. };
            let lean = side * if r.chance(0.65) { r.range(0.25, 0.6) } else { r.range(0., 0.2) };
            for k in 0..many {
                let first = k == 0;
                let other = if k % 2 == 1 { -side } else { side };
                let a = turn + if first { lean } else { other * (r.range(0.45, 0.95) + 0.12 * k as f32) };
                let long = (s.long * if first { r.range(0.8, 1.08) } else { r.range(0.3, 0.9) }).max(0.55 * first_long);
                // Weak shoots soon stop.
                let left = if first { s.left - 1 } else { ((r.f() * s.left as f32 * 0.8 + 0.4) as usize).min(s.left - 1) };
                // The others start a little below the end, where the smaller buds sat.
                let from = if first { at } else { at.lerp(before, r.range(0.05, 0.75)) };
                next.push(Shoot { at: from, turn: a.clamp(-1.8, 1.8), long, thick: if first { end } else { (end * 0.7).max(tip) }, left, main: s.main && first });
            }
        }
        // Thick wood before thin, and a shoot never before the one it stands on.
        next.sort_by(|a, b| b.thick.total_cmp(&a.thick));
        now = next;
    }
    // It fills its picture. Only its lines get longer, not thicker.
    let all = || out.iter().map(|l: &(Vec2, Vec2, f32, Vec3)| l.1);
    let size = (0.475 * metres * WIDE / all().map(|p| p.x.abs()).fold(1e-3, f32::max)).min(0.97 * metres / all().map(|p| p.y).fold(1e-3, f32::max));
    let span = foliage::Leafage::Birch.span();
    let on = |p: Vec2| Vec2::new((p.x / metres / WIDE).clamp(-0.49, 0.49) * span.x, (p.y / metres).clamp(0., 0.99) * span.y);
    // A knot and a bud keep their size, and move with the place they sit on.
    let small = |(a, b, t, c): (Vec2, Vec2, f32, Vec3)| (a * size, a * size + (b - a), t, c);
    out.into_iter().map(|(a, b, t, c)| (a * size, b * size, t, c)).chain(knots.into_iter().map(small)).chain(buds.into_iter().map(small))
        .map(|(a, b, t, c)| (on(a), on(b), t / metres / WIDE * span.x, c)).collect()
}

/// Branches of 1 to 3 cm run from knot to knot in one piece, and their corners are hard. They bend softer here, and that takes no triangle. Thick limbs stay where
/// they are. In leaf the same wood keeps its corners, so there it lies a few centimetres beside this.
pub(super) fn soft(nodes: &mut [Node], limbs: &[Vec<usize>], gone: &[bool]) {
    // At most 6 cm.
    let most = 0.06;
    for l in limbs.iter().skip(1).filter(|l| !gone[l[1]]) {
        let from: Vec<Vec3> = l.iter().map(|i| nodes[*i].p).collect();
        let mut now = from.clone();
        for _ in 0..3 {
            let old = now.clone();
            for j in 1..l.len() - 1 {
                let much = smoothstep(0.036, 0.026, nodes[l[j]].r);
                now[j] = from[j] + (old[j].lerp((old[j - 1] + old[j + 1]) * 0.5, 0.4 * much) - from[j]).clamp_length_max(most);
            }
        }
        for (i, p) in l.iter().zip(now).skip(1) { nodes[*i].p = p }
    }
}

/// How many boughs a tree of 20 m gets. They are paid for by the wires that go.
const BOUGHS: f32 = 110.;
/// How many boughs an oak of this height gets, and how many places for one it has in its old age. By height alone, so no bough comes or goes for something
/// that happens elsewhere on the tree. From 17 m on there is so much other wood that the near level can only pay for fewer.
fn plenty(h: f32) -> f32 {
    let size = (h / 20.).clamp(0.4, 1.2);
    let young = BOUGHS * size * (size / 0.6).min(1.);
    (lerp(young, 60., smoothstep(16., 20., h)) - 10. * smoothstep(20., 24., h)) * (1. - aged(h))
}
/// From a young oak, 0, to an old one, 1.
fn aged(h: f32) -> f32 { smoothstep(7., 18., h) }
fn places(h: f32) -> f32 { ((1195. - 19.2 * h) * smoothstep(6.5, 11.5, h)).max(1.) }
/// Bent wood of 4 to 1.5 cm between the limbs and the twigs. It is added when all else has grown, so no limb moves for it.
pub(super) fn boughs(p: &TreeParams, nodes: &mut Vec<Node>, names: &mut Vec<u32>, leaf: &mut Vec<f32>, limbs: &mut Vec<Vec<usize>>, load: &mut Vec<f32>, gone: &mut Vec<bool>) {
    let (s, h) = (reach(p.height), p.height);
    let size = (h / 20.).clamp(0.4, 1.2);
    // Wood that only just gets thick enough, or too thick, seldom carries one.
    let fits = |r: f32| smoothstep(0.013 * size, 0.021 * size, r) * smoothstep(1.15 * OLD, 0.85 * OLD, r);
    let from: Vec<(usize, Vec3)> = limbs.iter().skip(1).filter(|l| !gone[l[1]] && l.len() > 2).flat_map(|l| l[1..].windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>())
        .filter(|(i, _)| fits(nodes[*i].r) > 0. && !nodes[*i].torn && nodes[*i].p.y > 0.15 * h)
        .map(|(i, on)| (i, (nodes[on].p - nodes[i].p).normalize_or(Vec3::Y))).collect();
    let share = plenty(h) / places(h);
    let middle = Vec3::Y * h * 0.45;
    for (i, d) in from {
        let mut r = Rng::new((p.seed as u64) << 32 | hash_u32(names[i] ^ 0xb0b0) as u64);
        let dice = r.f();
        let share = share * fits(nodes[i].r);
        if dice >= share { continue }
        // The last ones are still short. So a bough grows out of its limb when the tree can pay for one more, and does not pop up.
        let new = ((share - dice) / (0.3 * share)).min(1.);
        let out = (r.dir() * 0.8 + (nodes[i].p - middle).normalize_or(Vec3::Y) * 0.7 + Vec3::Y * 0.2).reject_from_normalized(d).normalize_or(Vec3::X);
        let mut way = (d + out * r.range(0.7, 1.2)).normalize();
        let bend = way.cross(r.dir()).normalize_or(Vec3::X);
        let (thick, long) = ((0.02 * size).min(nodes[i].r * 0.7) * new, s * r.range(1.1, 1.8) * new);
        let (mut at, mut up, mut limb) = (nodes[i].p, i, vec![i]);
        let side = if r.chance(0.5) { 1. } else { -1. };
        for j in 0..4 {
            // Straight out of the limb, then three bends, left and right.
            if j > 0 { way = (way + bend * side * if j % 2 == 0 { -1. } else { 1. } * r.range(0.4, 0.75) + Vec3::Y * 0.08).normalize() }
            at += way * long * r.range(0.2, 0.3);
            let n = nodes.len();
            nodes.push(Node { p: at, up, r: thick * [1., 0.8, 0.6, 0.4][j], torn: false, dead: 0. });
            names.push(hash_u32(names[i] ^ 0xb0b1 ^ (j as u32) << 20));
            leaf.push(0.);
            load.push(1.);
            gone.push(false);
            limb.push(n);
            up = n;
        }
        limbs.push(limb);
    }
}

/// The thin wood that is not drawn: short wires that a twig picture stands for, and shoots on old wood.
pub(super) fn wires(h: f32, nodes: &[Node], names: &[u32], limbs: &[Vec<usize>], home: &[usize], gone: &[bool], tip: f32, old_limbs: usize) -> Vec<bool> {
    let mut carries = vec![false; limbs.len()];
    for l in limbs.iter().skip(1).filter(|l| !gone[l[1]]) { carries[home[l[0]]] = true }
    let mut cut = vec![false; limbs.len()];
    for (k, l) in limbs.iter().enumerate().take(old_limbs).skip(1) {
        let (thick, on) = (nodes[l[1]].r, nodes[l[0]].r);
        let long = l.windows(2).map(|w| nodes[w[0]].p.distance(nodes[w[1]].p)).sum::<f32>();
        // In the shade at the foot of the big limbs thin shoots die, with all they carry. A limb comes after the one it stands on.
        cut[k] = cut[home[l[0]]] || on > OLD && thick < 1.25 * tip.max(0.011) || !carries[k] && thick < (1.1 * tip).max(0.012)
            && long < 1.5 * reach(h) && hash_u32(names[l[1]] ^ 0x3b1d) % 100 < lerp(80., 45., aged(h)) as u32;
    }
    cut
}

/// A limb thins out to the thickness of a twig, and no step in its thickness is hard. Nothing moves.
pub(super) fn taper(pts: &mut [(Vec3, f32)], h: f32) {
    let end = FOOT * 0.001 * reach(h);
    let n = pts.len();
    for _ in 0..2 {
        let old: Vec<f32> = pts.iter().map(|p| p.1.max(1e-4).ln()).collect();
        for i in 2..n.saturating_sub(1) { pts[i].1 = (0.25 * old[i - 1] + 0.5 * old[i] + 0.25 * old[i + 1]).exp() }
    }
    let long: f32 = pts.windows(2).map(|w| w[0].0.distance(w[1].0)).sum();
    let mut left = 0.;
    for i in (1..n).rev() {
        let t = (left / (0.45 * long).max(1e-4)).min(1.);
        pts[i].1 = pts[i].1.min(lerp(end.min(pts[i].1), pts[i].1, t));
        left += pts[i].0.distance(pts[i - 1].0);
    }
}

/// A corner takes one more ring for each time one sees this much of it: how thick the wood is, in metres, times how far it turns. It goes by this corner and
/// the height of the tree alone. Tall trees have more corners, so each gets less.
fn seen(h: f32) -> f32 { (0.096 * (h / 12.).powi(2)).max(0.06) }
/// A bend of this size, 8 degrees, needs no more rings.
const SMOOTH: f32 = 0.14;
/// The corners of a bare limb bend in even steps, the more the thicker it is. Thin wood keeps its one ring at each corner. There is no place where one
/// way of drawing ends and another begins, so a limb that gets thicker does not jump.
pub(super) fn round(raw: &[(Vec3, f32)], h: f32) -> Vec<(Vec3, f32)> {
    let mut out = vec![raw[0]];
    for w in raw.windows(3) { out.extend(bend(w[0], w[1], w[2], seen(h))) }
    out.push(*raw.last().unwrap());
    slim(&mut out);
    out
}
/// How far the curve of a corner reaches to each side, if there is room for it on the skin, and how many rings it would like to have.
fn span(left: f32, right: f32, r: f32) -> f32 { (1.6 * r).min(0.46 * left.min(right)) }
fn room(left: f32, right: f32, r: f32, turn: f32) -> f32 { smoothstep(0.9, 1.3, 2. * span(left, right, r) / (r * turn).max(1e-6)) }
fn need(r: f32, turn: f32, seen: f32) -> f32 { (turn / SMOOTH).min(2. * r * turn / seen).clamp(1., 8.) }
/// The rings of one corner. Each straight piece touches the curve, so all of them turn about the same. Between two whole numbers the new ring first lies
/// in the middle of a straight piece, where one does not see it. Then all slide to their new places, so nothing jumps while the tree grows.
fn bend(a: (Vec3, f32), b: (Vec3, f32), c: (Vec3, f32), seen: f32) -> Vec<(Vec3, f32)> {
    let mix = |a: (Vec3, f32), b: (Vec3, f32), t: f32| (a.0.lerp(b.0, t), lerp(a.1, b.1, t));
    let (left, right) = (b.0 - a.0, c.0 - b.0);
    let turn = left.normalize_or(Vec3::Y).angle_between(right.normalize_or(Vec3::Y));
    // An oak stays crooked: the curve is short. Where there is no room for it, the skin would fold on the inner side.
    let span = span(left.length(), right.length(), b.1);
    let need = 1. + (need(b.1, turn, seen) - 1.) * room(left.length(), right.length(), b.1, turn) * smoothstep(0.03, 0.07, b.1);
    if need <= 1. { return vec![b] }
    let shoulder = |q: (Vec3, f32)| mix(b, q, span / q.0.distance(b.0).max(1e-6));
    let (a, c) = (shoulder(a), shoulder(c));
    let at = |s: f32, t: f32| mix(mix(a, b, s), mix(b, c, s), t);
    let whole = |k: usize, n: usize| if n == 1 { b } else { at(k as f32 / n as f32, (k + 1) as f32 / n as f32) };
    let n = (need.ceil() as usize).max(2);
    let (few, new) = (n - 1, n / 2);
    // It takes its time: the budget of a tree can take a small step when a limb comes or goes, and then the rings must not pop.
    let ease = smoothstep(0., 1., need - few as f32);
    (0..n).map(|k| mix(match k.cmp(&new) {
        std::cmp::Ordering::Less => whole(k, few),
        std::cmp::Ordering::Equal => mix(whole(new - 1, few), if new < few { whole(new, few) } else { c }, 0.5),
        std::cmp::Ordering::Greater => whole(k - 1, few),
    }, whole(k, n), ease)).collect()
}
/// Thin wood that runs nearly straight gives rings back, as long as its line moves less than 3 mm.
fn slim(pts: &mut Vec<(Vec3, f32)>) {
    while pts.len() > 3 {
        let missed = |i: usize| {
            let (a, b, c) = (pts[i - 1].0, pts[i], pts[i + 1].0);
            let t = ((b.0 - a).dot(c - a) / (c - a).length_squared().max(1e-12)).clamp(0., 1.);
            b.0.distance(a.lerp(c, t))
        };
        let Some(least) = (1..pts.len() - 1).filter(|&i| pts[i].1 < 0.025).min_by(|&a, &b| missed(a).total_cmp(&missed(b))) else { return };
        if missed(least) > 0.003 { return }
        pts.remove(least);
    }
}

/// The twig pictures of the near level.
#[allow(clippy::too_many_arguments)]
pub(super) fn winter(p: &TreeParams, nodes: &[Node], names: &[u32], limbs: &[Vec<usize>], home: &[usize], gone: &[bool], cut: &[bool], old_limbs: usize, young: &[usize], much: &dyn Fn(usize) -> f32, mid: Vec3, rim: f32, give: &dyn Fn(Vec3) -> f32) -> (HungCards, Fans) {
    let s = reach(p.height);
    let age = aged(p.height);
    let fans = (0..SIZES.len() * EACH).map(|k| { let (size, years) = SIZES[k / EACH]; (s * size, sprig(p.seed, k, s * size, if years > 4 && age < 0.5 { 5 } else { years }, age)) }).collect();
    let mut m = HungCards::default();
    // A limb starts on the middle line of its parent. A twig there would grow out of the inside of the trunk.
    let free = |i: usize, at: Vec3| {
        let up = &nodes[nodes[i].up];
        up.r <= OLD || at.distance(up.p) > 1.5 * up.r + 0.1 * s
    };
    let mut hang = |at: Vec3, along: Vec3, size: f32, r: &mut Rng| {
        let (from, wind) = (m.idx.len(), give(at));
        // The picture begins a little above the edge of its card. Without this the twig would float beside thin wood.
        let at = at - along.normalize_or(Vec3::Y) * 0.025 * size;
        // The picture that fits this size best, so a small twig is a young one and not a shrunken old one. A card stands at any angle and shows both
        // sides, so each picture is also seen mirrored.
        let fit = (0..SIZES.len()).min_by(|a, b| { let off = |k: usize| (SIZES[k].0 * s / size).ln().abs(); off(*a).total_cmp(&off(*b)) }).unwrap();
        birch::winter::twig_card(&mut m, at, along.normalize_or(Vec3::Y), r.dir(), Vec2::new(WIDE, 1.) * size, 4 + fit * EACH + r.int(EACH), [wind, wind + 0.03 * size], 0.9);
        let to = m.idx.len();
        m.hang(from..to, at, None);
    };
    // `rim` is the one farthest twig. Half of all branches end within 0.6 of it, a quarter within 0.47.
    let edge = |at: Vec3| smoothstep(0.35, 0.65, at.distance(mid) / rim);
    let dice = |name: u32, k: u32| Rng::new((p.seed as u64) << 32 | hash_u32(name ^ k) as u64);
    for (k, l) in limbs.iter().enumerate().skip(1).filter(|(_, l)| !gone[l[1]]) {
        let (foot, end) = (nodes[l[0]].p, nodes[*l.last().unwrap()].p);
        let mut r = dice(names[l[1]], 0x71e5);
        if cut[home[l[0]]] { continue }
        if cut[k] {
            if nodes[l[0]].r > OLD && !r.chance(0.12) { continue }
            hang(foot, end - foot, (foot.distance(end) * 1.1).clamp(0.8 * s, 1.5 * s), &mut r);
            continue
        }
        // A short new bough carries small twigs.
        let s = if k >= old_limbs { s * (foot.distance(end) / (0.6 * s)).min(1.) } else { s };
        // Every limb goes on in a twig.
        let before = nodes[l[l.len() - 2]].p;
        // A thin branch ends in a small tuft.
        let tuft = lerp(1., lerp(0.55, 0.9, edge(end)), smoothstep(0.016, 0.01, nodes[l[1]].r) * age);
        hang(end, end - before, s * tuft * r.range(0.95, 1.25), &mut r);
        // A bough carries a twig at each of its bends.
        if k >= old_limbs {
            for w in l[1..].windows(2) {
                let (a, b) = (nodes[w[0]].p, nodes[w[1]].p);
                let d = (b - a).normalize_or(Vec3::Y);
                hang(a, d + (r.dir() + Vec3::Y * 0.2).reject_from_normalized(d).normalize_or(Vec3::X) * r.range(0.7, 1.2), s * r.range(0.7, 1.1), &mut r);
            }
            continue
        }
        // Short shoots also stand along the older wood.
        for &i in &l[1..] {
            if nodes[i].r < 0.014 || nodes[i].torn { continue }
            let mut r = dice(names[i], 0x0dd5);
            if !r.chance(if nodes[i].r > OLD { 0.03 } else { lerp(0.4, 0.15, age) }) { continue }
            let (a, b) = (nodes[nodes[i].up].p, nodes[i].p);
            let d = (b - a).normalize_or(Vec3::Y);
            let out = (r.dir() + Vec3::Y * 0.5).reject_from_normalized(d).normalize_or(Vec3::X);
            let at = a.lerp(b, r.range(0.1, 0.9));
            if !free(i, at) { continue }
            hang(at + out * nodes[i].r * 0.6, out + d * 0.8 + Vec3::Y * 0.2, s * r.range(0.7, 1.1), &mut r);
        }
    }
    // The places of the leaves, as they are on this tree in summer.
    for (i, j, mut r) in sprays_of(young, much, names, demand(p).clamp(700., 9000.) * 0.86, p.seed) {
        // One for each piece of wood, or they would stand in clumps.
        if j > 1 || cut[home[i]] || nodes[i].r > OLD { continue }
        let (a, b) = (nodes[nodes[i].up].p, nodes[i].p);
        let at = a.lerp(b, r.range(0.1, 1.));
        // The light is at the outer edge of an old crown. Inside most twigs have died.
        if r.f() > lerp(0.75, lerp(0.1, 0.9, edge(at)), age) || j == 1 && r.f() > 0.5 * edge(at) * age || !free(i, at) { continue }
        // It leaves its branch sideways and goes on with it.
        let d = (b - a).normalize_or(Vec3::Y);
        let out = (r.dir() + (at - mid) / rim * 0.6 + Vec3::Y * 0.25).reject_from_normalized(d).normalize_or(Vec3::X);
        hang(at, d + out * r.range(0.6, 1.3), s * r.range(0.8, 1.3), &mut r);
    }
    (m, fans)
}
