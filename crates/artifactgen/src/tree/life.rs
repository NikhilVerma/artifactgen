//! How an oak gets old. It grows step by step from its seed and stops at its age, so a young oak is the old one earlier in its life.
//! A leader goes up and sets limbs, and all of them grow towards the light. Buds at the top die, and the leader gives way to its limbs. Strong limbs push weak ones out. The few that are left reach far, sink, and carry a dome of leaves each.
use super::{grow::{Node, between, fill, stem_of, thick_oak}, *};
use crate::skin::TreeKind;
use rayon::prelude::*;
use std::f32::consts::TAU;

/// Random numbers that belong to one limb at one step, whatever the others do.
fn own(id: u32, step: usize, what: u32) -> f32 { unit(hash_u32(hash_u32(id ^ (step as u32) << 8) ^ what.wrapping_mul(0x9e37_79b9))) }
fn dir(id: u32, step: usize, what: u32) -> Vec3 { let (a, z) = (own(id, step, what) * TAU, own(id, step, what + 1) * 2.0 - 1.0); let r = (1.0 - z * z).sqrt(); Vec3::new(a.cos() * r, z, a.sin() * r) }

struct Limb { id: u32, from: Option<(usize, usize)>, born: usize, order: u32, vigour: f32, way: f32, tip: Vec3, d: Vec3, segs: Vec<(Vec3, usize)>, dark: u32, died: Option<usize>, heir: bool, low: bool, great: bool, foot: f32, major: usize }
const STEPS: usize = 24;
/// Metres of an oak that grows as most do, from a sapling to an old tree.
fn height(t: f32) -> f32 { 0.6 + 12.9 * (1.0 - (-1.5 * t).exp()) / (1.0 - (-1.5f32).exp()) }
/// Width of the crown as a share of the height.
fn broad(age: f32) -> f32 { if age < 0.2 { 0.50 + 0.70 * age } else if age < 0.5 { lerp(0.64, 1.0, (age - 0.2) / 0.3) } else { lerp(1.0, 1.17, age * 2.0 - 1.0) } }
/// How old an oak of this height looks.
fn ripe(height: f32) -> f32 { smoothstep(6.0, 13.0, height) }
/// The age that gives a live oak its shape, from 0 to 1.
pub(super) fn age(p: &TreeParams) -> f32 { p.age.filter(|a| a.is_finite()).unwrap_or(ripe(p.height)).clamp(0.0, 1.0) }
/// Width of the crown and of the stem of a live oak, as shares of its height.
/// By J. White's table (Forestry Commission Information Note 12, 1998) an oak on an average site is 1.0 m thick after about 150 years and 1.2 m after about 200.
pub(super) fn figure(height: f32, age: Option<f32>) -> (f32, f32) {
    let age = age.unwrap_or(ripe(height));
    // Above 12 m the stem gets thicker more slowly than the tree gets higher.
    let tall = lerp(1.0, (height / 12.0).max(1.0), age);
    let stem = if age < 0.2 { 0.022 + 0.056 * age } else if age < 0.5 { lerp(0.0332, 0.068, (age - 0.2) / 0.3) } else { lerp(0.068, 0.097, age * 2.0 - 1.0) };
    (broad(age) / tall.powf(0.25), stem / tall.sqrt())
}
fn age_at(t: f32) -> f32 { ((t - 0.25) / 0.75).clamp(0.0, 1.0) }
struct Wood { p: Vec3, up: usize, limb: usize, mark: Mark }
/// What a piece of wood is, besides its place. `own` is how much of it is there and `bear` how much it counts as an end that bears leaves, both from 0 to 1. `shoot` is how well a short shoot can stand on it. `limb` and `at` say which limb it belongs to and how many years along it, or which clump if it is on no limb, `stem` how much it is part of the stem.
#[derive(Clone, Copy)]
struct Mark { name: u32, own: f32, bear: f32, shoot: f32, limb: usize, at: f32, stem: f32 }
/// All that ever happened to a tree, from its seed to its old age. Every age reads the same history up to its year.
struct History { me: u32, gnarl: f32, lost: usize, next: usize, limbs: Vec<Limb>, unborn: Vec<Part> }
/// The grown limbs of a tree at one age. `limb` says whose node each one is.
struct Laid { nodes: Vec<Node>, marks: Vec<Mark>, stem: usize }
/// The name of part `k` of something named `id`. It stays the same while the tree ages.
fn name(id: u32, k: usize) -> u32 { hash_u32(id ^ (k as u32 + 1).wrapping_mul(0x9e37_79b9)) }

/// Grows an oak through all its years.
fn history(p: &TreeParams) -> History {
    debug_assert!(p.kind == TreeKind::Oak);
    let gnarl = 0.4 + 0.75 * p.gnarl.clamp(0.0, 1.5);
    let me = hash_u32(p.seed ^ 0x0a6b);
    let r = |k: u32| own(me, 0, 100 + k);
    let keeps = r(0) < 0.15;
    let lost = if keeps { usize::MAX } else { ((0.25 + 0.75 * lerp(0.23, 0.38, r(1))) * STEPS as f32) as usize };
    let (lumps, turn) = ([r(2) * TAU, r(3) * TAU, r(4) * TAU], r(5) * TAU);
    let lean = Vec2::from_angle(r(6) * TAU) * 0.10 * r(7);
    let reaches = r(8) < 0.2;
    // Three in four of those that lose their leader hand the stem over to one limb, and lean.
    let hands = r(13) < 0.75;
    let mut next = 0;
    let new = |id, from, born, order, vigour, way, tip, d, low| Limb { id, from, born, order, vigour, way, tip, d, segs: vec![], dark: 0, died: None, heir: false, low, great: false, foot: 0.0, major: 0 };
    let mut limbs = vec![new(me, None, 0, 0, 1.0, 0.0, Vec3::ZERO, Vec3::Y, false)];
    let mut rings = 0;
    for step in 1..=STEPS {
        let t = step as f32 / STEPS as f32;
        let a = age_at(t);
        let (h, was) = (height(t), height(t - 1.0 / STEPS as f32));
        // Below this height nothing green stays: too dark, and cattle and deer eat it.
        let clear = lerp(0.35, 2.0, smoothstep(0.1, 0.8, t));
        let wide = h * broad(a) * 0.5;
        // How wide the crown may be at a height: an egg when young, a dome with full shoulders when old.
        let edge = |q: Vec3| {
            let y = ((q.y - clear * 0.75) / (h - clear * 0.75)).clamp(0.0, 1.0);
            let round = lerp(2.0, 2.5, a);
            let belly = lerp(0.34, 0.30, a);
            let s = if y > belly { (y - belly) / (1.0 - belly) } else { (belly - y) / belly * lerp(0.80, 0.50, a) };
            let b = q.z.atan2(q.x);
            let hill = 1.0 + a * (0.10 * (2.0 * b + lumps[0]).sin() + 0.10 * (3.0 * b + lumps[1] + 3.0 * y).sin());
            wide * (1.0 - s.powf(round)).max(0.0).powf(1.0 / round) * hill
        };
        let axis = |y: f32| lean * y;
        // The top is round too: how high the crown may be over a place.
        let roof = |at: Vec3| { let q = at.x.hypot(at.z); let b = at.z.atan2(at.x); let dip = 1.0 - a * 0.13 * (0.5 + 0.5 * (2.0 * b + lumps[2]).sin()) * (q / wide / 0.3).min(1.0); let (b, p) = (clear * 0.75, 2.1); b + (h - b) * (0.30 + 0.70 * (1.0 - (q / wide).min(1.0).powf(p)).powf(1.0 / p)) * dip };
        // The masses of leaves at the living ends make the shade.
        let puff = lerp(0.16, 1.05, a);
        let ends: Vec<(usize, Vec3)> = limbs.iter().enumerate().filter(|(_, l)| l.died.is_none()).map(|(i, l)| (i, l.tip)).collect();
        if step == lost {
            // The leader gives way. Two to four strong limbs near the top take over.
            let mut near: Vec<usize> = (1..limbs.len()).filter(|&i| limbs[i].order == 1 && limbs[i].died.is_none() && limbs[i].foot > 2.6 && limbs[i].foot < 5.6 && !limbs[i].great).collect();
            near.sort_by(|a, b| (limbs[*b].vigour * limbs[*b].tip.y).total_cmp(&(limbs[*a].vigour * limbs[*a].tip.y)));
            let mut ways: Vec<f32> = vec![];
            for i in near { if ways.len() < 2 + (r(9) * 3.0) as usize && ways.iter().all(|w| (w - limbs[i].way).cos() < 0.45) { if ways.is_empty() && hands { next = i }
                ways.push(limbs[i].way); limbs[i].heir = true; limbs[i].vigour = if i == next { 1.4 } else { 1.2 } } }
        }
        // Two to four low limbs hold a gap of their own at the rim, in full light. They become the great limbs of the old tree.
        if step == 8 {
            let fan = r(12) < 0.15;
            let many = if fan { 5 } else { 3 + (r(11) * 1.7) as usize };
            let (lo, hi, apart) = if fan { (0.9, 3.0, 0.60) } else { (1.9, 4.0, 0.25) };
            let mut near: Vec<usize> = (1..limbs.len()).filter(|&i| limbs[i].order == 1 && limbs[i].died.is_none() && limbs[i].foot > lo && limbs[i].foot < hi).collect();
            near.sort_by(|a, b| limbs[*b].vigour.total_cmp(&limbs[*a].vigour));
            let mut ways: Vec<f32> = vec![];
            for i in near { if ways.len() < many && ways.iter().all(|w| (w - limbs[i].way).cos() < apart) {
                if ways.is_empty() && reaches { limbs[i].low = true }
                ways.push(limbs[i].way); limbs[i].great = true; limbs[i].vigour = lerp(1.05, 1.30, own(limbs[i].id, 0, 8));
            } }
        }
        // The leader above them has lost: its limbs go one by one, the highest last.
        if step > lost.saturating_add(1) {
            let fork = limbs.iter().filter(|l| l.heir).map(|l| l.foot).fold(0.0, f32::max);
            let above = (1..limbs.len()).filter(|&i| fork > 0.0 && limbs[i].order == 1 && !limbs[i].heir && limbs[i].died.is_none() && limbs[i].foot > fork + 0.05).min_by(|a, b| limbs[*a].foot.total_cmp(&limbs[*b].foot));
            if let Some(i) = above { limbs[i].died = Some(step) }
        }
        let grown = limbs.len();
        let mut young: Vec<Limb> = vec![];
        for i in 0..grown {
            let l = &limbs[i];
            if l.died.is_some() || l.order == 0 && step > lost.saturating_add(1) { continue }
            let (mut shade, mut push) = (0.0, Vec3::ZERO);
            for &(k, e) in &ends {
                if k == i { continue }
                let v = l.tip - e;
                let far = v.length().max(0.01);
                if far < puff * 2.2 { push += v / far * (1.0 - far / (puff * 2.2)) }
                let above = e.y - l.tip.y;
                let off = Vec2::new(v.x, v.z).length();
                if above > 0.1 * puff && off < puff * 0.9 + above * 0.45 { shade += 1.0 / (1.0 + (above / puff) * 0.30) }
            }
            let main = l.order == 0;
            let leads = main && step < lost;
            let light = 1.0 / (1.0 + if l.great { 0.05 } else if limbs[l.major].great { 0.09 } else { 0.13 } * shade);
            let round = Vec3::new(l.tip.x - axis(l.tip.y).x, 0.0, l.tip.z - axis(l.tip.y).y);
            // Straight up when young. With the years each flush turns a little more.
            let wild = lerp(0.10, 0.85, smoothstep(0.25, 0.8, t)) * if main { 0.85 } else { 1.0 } * gnarl;
            // Every second or third flush the end bud dies and a side bud goes on: a real kink.
            let kink = dir(l.id, step, 1) * wild * if own(l.id, step, 9) < 0.35 { 1.7 } else { 0.5 };
            let (mut d, long);
            if leads {
                d = (Vec3::Y + Vec3::new(lean.x, 0.0, lean.y) + kink * 0.55).normalize();
                // Good years and bad ones: no two leaders set their limbs at the same heights.
                long = (h * (1.0 + lerp(0.34, 0.03, (t * 2.2).min(1.0)) * (own(me, step, 40) - 0.5)) - l.tip.y).max((h - was) * 0.35);
            } else {
                let out = Vec3::new(l.way.cos(), 0.0, l.way.sin());
                // A limb first rises steeply. The low ones have to go far out for their light.
                let tall = (l.tip.y / h).clamp(0.0, 1.0);
                let rise = if l.low { lerp(0.6, 0.0, smoothstep(0.3, 0.7, t)) } else if l.great { lerp(0.85, -0.10, smoothstep(0.26, 0.55, t)) + 0.40 * smoothstep(0.80, 1.0, t) } else if l.heir || main { lerp(1.15, 0.50, a) } else { lerp(0.05, 1.05, smoothstep(0.15, 0.75, tall)) + 0.45 * (1.0 - a) };
                let aim = if l.order <= 1 { out * rise.cos() + Vec3::Y * rise.sin() } else { (l.d * 0.6 + round.normalize_or_zero() * 0.5 + Vec3::Y * if limbs[l.major].great { lerp(0.35, -0.22, a) } else { 0.35 }).normalize_or(Vec3::Y) };
                d = (l.d * 0.75 + aim * 0.55 + push.clamp_length_max(1.0) * 0.55 + kink).normalize_or(l.d);
                // Wood does not double back: no elbow over 50 degrees, and a limb does not come home to its stem.
                let away = round.normalize_or_zero();
                if l.order <= 1 && !main {
                    d = (d - away * (d.dot(away) - 0.05).min(0.0)).normalize_or(l.d);
                    // And it keeps its way: it wavers, but it does not go round in a loop.
                    d = (d - out * (d.dot(out) - 0.30).min(0.0)).normalize_or(l.d);
                }
                if l.order == 2 { d = (d - away * (d.dot(away) + 0.10).min(0.0)).normalize_or(l.d) }
                let bend = d.dot(l.d);
                if bend < 0.64 { d = (l.d * 0.64 + (d - l.d * bend).normalize_or_zero() * 0.768).normalize() }
                let room = edge(l.tip + d * 0.2) - round.length();
                let top = (roof(round) - l.tip.y).max(0.0);
                let free = if d.y > 0.0 { (top / d.y).min(9.0) } else { 9.0 };
                let want = ((h - was) * 1.25 + wide * 0.09) * if l.great { 1.35 } else { 1.0 };
                let room = if l.major != i && l.order > 1 {
                    let m = &limbs[l.major];
                    let big = wide * if m.great { 0.60 } else if m.heir { 0.62 } else { 0.48 };
                    let mid = m.tip - Vec3::new(m.way.cos(), 0.0, m.way.sin()) * big * 0.35 + Vec3::Y * big * 0.10;
                    let v = (l.tip - mid) * Vec3::new(1.0, 1.25, 1.0);
                    let far = v.length();
                    // Going back towards the middle of the dome is free.
                    let own = if v.dot(d) < 0.0 { 9.0 } else { big - far };
                    lerp(room, room.min(own), smoothstep(0.30, 0.65, a))
                } else { room };
                let spent = if main { 0.45 } else { 1.0 };
                long = (want * spent * l.vigour * light.powf(0.6)).min(room.max(0.0) * 1.1 + 0.02).min(free * 0.9) ;
            }
            let dark = light < lerp(0.42, 0.50, a) || (l.tip.y < clear && !l.low && !l.great);
            // The sides: a pair of shoots at some flushes, on one side and then on the other.
            let n = if main && (leads || step < lost + 1 || keeps) { if own(l.id, step, 5) < 0.55 { 2 } else { 1 } } else if l.order < 4 && own(l.id, step, 6) < if limbs[l.major].great { [0.0, 1.0, 0.85, lerp(0.55, 0.35, a)] } else { [0.0, 0.85, lerp(0.62, 0.46, a), lerp(0.45, 0.12, a)] }[l.order.min(3) as usize] { 1 + (limbs[l.major].great && l.order == 1 && own(l.id, step, 7) < 0.5) as usize } else { 0 };
            let tip = l.tip + d * long;
            let (id, order, vig, low, great) = (l.id, l.order, l.vigour, l.low, limbs[l.major].great);
            if long > 0.05 { for k in 0..n {
                let kid = hash_u32(id ^ hash_u32((step * 8 + k) as u32 + 77));
                if order == 0 {
                    rings += 1;
                    let way = turn + rings as f32 * 2.399 + (own(kid, 0, 1) - 0.5) * 0.7;
                    let up = lerp(0.75, 1.05, own(kid, 0, 2));
                    let d = Vec3::new(way.cos() * up.cos(), up.sin(), way.sin() * up.cos());
                    let vigour = lerp(0.62, 1.15, own(kid, 0, 3).powf(1.3));
                    young.push(new(kid, Some((i, limbs[i].segs.len())), step, 1, vigour, way, tip, d, false));
                    young.last_mut().unwrap().foot = tip.y;
                } else {
                    let side = d.cross(Vec3::Y).normalize_or(Vec3::X) * if (step + k + (id & 1) as usize) % 2 == 0 { 1.0 } else { -1.0 };
                    let e = (d * 0.65 + side * lerp(0.65, 1.15, own(kid, 0, 2)) + Vec3::Y * lerp(if great { -0.55 } else { -0.10 }, 0.45, own(kid, 0, 4))).normalize();
                    young.push(new(kid, Some((i, limbs[i].segs.len())), step, order + 1, vig * lerp(0.62, 0.95, own(kid, 0, 3)), e.z.atan2(e.x), tip, e, low));
                    young.last_mut().unwrap().foot = tip.y;
                }
            } }
            let l = &mut limbs[i];
            l.segs.push((d * long, step));
            (l.tip, l.d) = (tip, d);
            // A limb that has carried for a century is in the light by its own reach.
            l.dark = if dark && !main && !l.great && !l.heir { l.dark + 1 } else { 0 };
            if l.dark >= 3 { l.died = Some(step) }
        }
        for y in young {
            let k = limbs.len(); let u = y.from.unwrap().0;
            let major = if y.order == 1 { k } else { limbs[u].major };
            limbs.push(Limb { major, ..y });
        }
        // A limb that has carried next to nothing for years dies.
        if t > 0.42 {
            let mut ends = vec![0u32; limbs.len()];
            for i in (1..limbs.len()).rev() { if limbs[i].died.is_none() { ends[i] += 1 } let e = ends[i]; ends[limbs[i].from.unwrap().0] += e; }
            for i in 1..limbs.len() { let l = &limbs[i]; if l.died.is_none() && !l.great && !l.heir && l.order <= 2 && ends[i] < [0, 5, 2][l.order as usize] && l.born + 6 < step { limbs[i].died = Some(step) } }
        }
        // Strong limbs push weak ones out. Many thin limbs when young, a handful when old.
        let room = lerp(17.0, 9.0 + 3.0 * r(10), smoothstep(0.30, 0.95, t)) as usize;
        let mut on: Vec<usize> = (1..limbs.len()).filter(|&i| limbs[i].order == 1 && limbs[i].died.is_none() && limbs[i].born + 2 < step).collect();
        let mut out = 0;
        while on.len() > room && out < 3 {
            let worth = |i: usize| {
                let l = &limbs[i];
                let rival = on.iter().filter(|&&k| k != i && limbs[k].vigour > l.vigour).map(|&k| (1.0 + (limbs[k].way - l.way).cos()) * 0.5 / (1.0 + (limbs[k].segs.first().map_or(0.0, |s| s.0.y) + limbs[k].tip.y - l.tip.y).abs() / h * 4.0)).fold(0.0, f32::max);
                l.vigour - 0.55 * rival + if l.heir || l.great { 9.0 } else { 0.0 }
            };
            let k = (0..on.len()).min_by(|a, b| worth(on[*a]).total_cmp(&worth(on[*b]))).unwrap();
            limbs[on.remove(k)].died = Some(step); out += 1;
        }
        let weak: Vec<bool> = limbs.iter().map(|l| l.order >= 1 && l.died == Some(step)).collect();
        let mut cut = weak.clone();
        for i in 1..limbs.len() { if cut[limbs[i].from.unwrap().0] { cut[i] = true; limbs[i].died.get_or_insert(step); } }
    }
    History { me, gnarl, lost, next, limbs, unborn: vec![] }
}
/// How far each limb gave way to others, by the years along it.
type Told = Vec<Vec<(f32, Vec3)>>;
/// Which side a limb gives way to is found anew each time, and could flip between two close ages. So it is asked for at a few fixed ages only, and glides in between.
enum Gave<'a> { Ask(std::cell::RefCell<Told>), Know(&'a Told, &'a Told, f32) }
/// The fixed ages lie this far apart.
const KEYS: f32 = 8.0;
fn told(limb: &[(f32, Vec3)], at: f32) -> Vec3 {
    if limb.is_empty() { return Vec3::ZERO }
    let k = limb.partition_point(|x| x.0 < at).min(limb.len() - 1);
    let (a, b) = (if k > 0 { limb[k - 1] } else { (0.0, Vec3::ZERO) }, limb[k]);
    a.1.lerp(b.1, ((at - a.0) / (b.0 - a.0).max(1e-6)).clamp(0.0, 1.0))
}
/// Lays out the limbs of a tree at this age, in place and scaled, before any clump or shoot. Nothing switches here: what a year decided happens bit by bit over the next ones.
fn lay(p: &TreeParams, history: &History, age: f32, full: f32, gave: &Gave) -> Laid {
    let &History { me, gnarl, lost, next, .. } = history;
    let t_end = 0.25 + 0.75 * age;
    let last = (t_end * STEPS as f32).ceil() as usize;
    let part = t_end * STEPS as f32 - (last as f32 - 1.0);
    // The history as far as this year.
    let limbs: Vec<Limb> = history.limbs.iter().take_while(|l| l.born <= last).map(|l| Limb { segs: l.segs.iter().copied().filter(|s| s.1 <= last).collect(), died: l.died.filter(|d| *d <= last), ..*l }).collect();
    let now = t_end * STEPS as f32;
    let since = |step: usize, over: f32| ((now - (step as f32 - 1.0)) / over).clamp(0.0, 1.0);
    let left: Vec<f32> = limbs.iter().enumerate().map(|(i, l)| {
        if history.unborn.contains(&Part::Limb(i)) { return 0.0 }
        let small = if l.order > 2 { ((unit(hash_u32(l.id ^ 0x3b)) * 0.7 + 0.3 - full) / 0.3).clamp(0.0, 1.0) } else { 1.0 };
        small * l.died.map_or(1.0, |d| 1.0 - since(d, 3.0))
    }).collect();
    // How many years' shoots of each limb stand. A dying limb draws back from its end, and what it carries goes when the end comes by.
    let grown: Vec<f32> = limbs.iter().map(|l| l.segs.len() as f32 - if l.segs.last().is_some_and(|s| s.1 == last) { 1.0 - part } else { 0.0 }).collect();
    let mut long = grown.clone();
    let mut size = vec![1f32; limbs.len()];
    // How much of a limb and of all it stands on is alive.
    let mut alive = left.clone();
    for i in 1..limbs.len() {
        let (u, s) = limbs[i].from.unwrap();
        alive[i] *= alive[u];
        // What stands on a dying limb starts to go well before the end comes by.
        size[i] = left[i] * ((long[u] - s as f32) / (1.0 + 5.0 * (1.0 - alive[u]))).clamp(0.0, 1.0);
        long[i] *= size[i];
    }
    // Lay the wood out. Heavy limbs sink with the years, their ends turn up again.
    let mut nodes = vec![Wood { p: Vec3::ZERO, up: usize::MAX, limb: 0, mark: Mark { name: name(me, 0), own: 1.0, bear: 1.0, shoot: 0.0, limb: 0, at: 0.0, stem: 1.0 } }];
    let mut at: Vec<Vec<usize>> = vec![vec![]; limbs.len()];
    let mut sink = vec![0f32; limbs.len()];
    let scale = 1.0 / height(t_end);
    let mut foot: Vec<Option<(usize, Vec3)>> = vec![None; limbs.len()];
    // Between which two pieces of the stem a limb stands, and how far from the first. What moves them moves the limb.
    let mut seat: Vec<Option<(usize, usize, f32)>> = vec![None; limbs.len()];
    let spread_out = smoothstep(0.2, 0.5, age);
    for i in 0..limbs.len() {
        if i == 1 {
            // Shoots leave the leader in pairs. As the stem thickens, only one of each pair becomes a big limb there: the big ones stand 5 to 9 percent of the height apart.
            let mut big: Vec<usize> = (1..limbs.len()).filter(|&k| limbs[k].order == 1 && size[k] > 0.0 && at[0].len() > limbs[k].from.unwrap().1).collect();
            big.sort_by(|a, b| limbs[*a].foot.total_cmp(&limbs[*b].foot).then(limbs[*a].id.cmp(&limbs[*b].id)));
            let mut free = 0.0f32;
            // The leader that lost stands as high as its last living limb.
            let mut end = 0.0f32;
            for k in big {
                let l = &limbs[k];
                let y = nodes[at[0][l.from.unwrap().1]].p.y;
                let want = lerp(y, y.max(free), spread_out * since(l.born, 3.0) * size[k]);
                let strong = if l.great { since(8, 3.0) } else if l.heir { since(lost, 3.0) } else { 0.0 };
                free = free.max(want + lerp(0.035, lerp(0.050, 0.090, own(l.id, 0, 70)), strong) * size[k] * since(l.born, 3.0));
                let top = (1..nodes.len()).find(|&n| nodes[n].p.y >= want).unwrap_or(nodes.len() - 1).max(1);
                let (a, b) = (nodes[top - 1].p, nodes[top].p);
                let along = ((want - a.y) / (b.y - a.y).max(1e-6)).clamp(0.0, 1.0);
                foot[k] = Some((if along < 0.5 { top - 1 } else { top }, a.lerp(b, along)));
                seat[k] = Some((top - 1, top, along));
                end = lerp(end, end.max(want), size[k]);
            }
            let tip = nodes[nodes.len() - 1].p.y;
            let end = lerp(tip, (end + 0.004).min(tip), if lost == usize::MAX { 0.0 } else { since(lost + 1, 2.0) });
            while nodes.len() > 3 && nodes[nodes.len() - 2].p.y >= end { nodes.pop(); }
            let last = nodes.len() - 1;
            let (a, b) = (nodes[last - 1].p, nodes[last].p);
            if b.y > end {
                let x = ((end - a.y) / (b.y - a.y).max(1e-6)).clamp(0.0, 1.0);
                nodes[last].p = a.lerp(b, x);
                nodes[last].mark.own *= x;
                nodes[last].mark.at = lerp(nodes[last - 1].mark.at, nodes[last].mark.at, x);
            }
            // A dying limb above its end comes down with it.
            let tip = nodes[last].p;
            foot.iter_mut().flatten().for_each(|f| if f.1.y > tip.y { *f = (last, tip) } else { f.0 = f.0.min(last) });
            seat.iter_mut().flatten().for_each(|s| (s.0, s.1) = (s.0.min(last), s.1.min(last)));
        }
        let l = &limbs[i];
        let (from, root) = match l.from {
            None => (0, Vec3::ZERO),
            Some((u, s)) => { if long[i] <= 0.0 || at[u].len() <= s { continue } foot[i].unwrap_or((at[u][s], nodes[at[u][s]].p)) }
        };
        let years = (t_end - l.born as f32 / STEPS as f32).max(0.0);
        let great = if l.great { since(8, 3.0) } else { 0.0 };
        let heir = if l.heir { since(lost, 3.0) } else { 0.0 };
        // How much this limb is one of the crown, and not the stem.
        let limb = if l.order != 1 { 1.0 } else if i == next { 1.0 - since(lost, 3.0) } else { 1.0 };
        let low = (1.0 - root.y).clamp(0.0, 1.0);
        sink[i] = match l.from {
            None => 0.0,
            Some((u, _)) => sink[u] + if l.order == 1 { low * (lerp(0.22, 0.46, great) * years * age * (1.0 - heir) + 0.28 * smoothstep(0.2, 0.5, age) * limb) } else { 0.0 },
        };
        let mut here = from;
        let mut start = root;
        for (k, (v, step)) in l.segs.iter().enumerate() {
            let f = (long[i] - k as f32).min(1.0);
            if f <= 0.0 { break }
            // The straight shoots of its youth get crooked as the wood thickens and bears.
            let bent = *v + dir(l.id, *step, 60) * v.length() * [0.10, 0.30, 0.40, 0.30][l.order.min(3) as usize] * if l.order == 1 { smoothstep(0.0, 4.0, k as f32) } else { 1.0 } * gnarl * smoothstep(0.2, 0.5, age);
            // Its first metre has a kink of its own, to one side and back.
            let aside = v.cross(Vec3::Y).normalize_or_zero() * if l.id & 4 == 0 { 1.0 } else { -1.0 };
            let first = if l.order == 1 && k < 3 { (aside * [0.24, -0.42, 0.28][k] + Vec3::Y * [0.10, -0.08, 0.04][k]) * v.length() * smoothstep(0.2, 0.5, age) * lerp(0.6, 1.2, own(l.id, 0, 71)) * limb } else { Vec3::ZERO };
            let v = (bent + first).normalize_or_zero() * v.length();
            let turn = sink[i] * (1.0 - 0.9 * (k as f32 / grown[i].max(1.0)).min(1.0).powi(2));
            let (s, c) = (-turn).sin_cos();
            // It sinks along its own way, also where a piece of it stands upright.
            let v = if i == 0 { v } else { let o = Vec3::new(l.way.cos(), 0.0, l.way.sin()); let (x, y) = (v.dot(o), v.y); v - o * x - Vec3::Y * y + o * (x * c - y * s) + Vec3::Y * (x * s + y * c) } * scale;
            // A kink never leads a big limb back to its stem.
            let v = if l.order > 0 && l.order < 3 {
                let trunk = nodes.iter().take_while(|n| n.limb == 0).count();
                let above = (1..trunk).find(|&n| nodes[n].p.y >= start.y).unwrap_or(trunk - 1).max(1);
                let (a, b) = (nodes[above - 1].p, nodes[above].p);
                let axis = a.lerp(b, ((start.y - a.y) / (b.y - a.y).max(1e-6)).clamp(0.0, 1.0));
                let out = (start - axis) * Vec3::new(1.0, 0.0, 1.0);
                let away = out.normalize_or_zero();
                v - away * v.dot(away).min(0.0) * limb * smoothstep(0.0, 0.04, out.length())
            } else { v };
            // Thin wood is short and nearly straight, so it needs fewer pieces. They double, and the new ones in between get their leaves bit by bit.
            let fine = (v.length() / [0.03, 0.036, 0.07, 0.10][l.order.min(3) as usize]).log2().clamp(0.0, 6.0);
            let pieces = 1usize << fine.ceil() as u32;
            let new = 1.0 - (fine.ceil() - fine);
            let end = f * pieces as f32;
            for j in 1..=end.ceil() as usize {
                let own = (end - (j as f32 - 1.0)).min(1.0) * if j % 2 == 1 && pieces > 1 { new } else { 1.0 };
                let shoot = own * if j == pieces { 1.0 } else if j * 2 == pieces { smoothstep(0.055, 0.085, v.length()) } else { 0.0 };
                let mark = Mark { name: name(l.id, k * 64 + j * (64 / pieces) - 1), own, bear: long[i].min(1.0), shoot: shoot * long[i].min(1.0), limb: i, at: k as f32 + (j as f32).min(end) / pieces as f32, stem: 0.0 };
                nodes.push(Wood { p: start + v * ((j as f32).min(end) / pieces as f32), up: here, limb: i, mark });
                here = nodes.len() - 1;
            }
            start = nodes[here].p;
            at[i].push(here);
        }
    }
    // The stem goes on in the limb it handed over to, as far as that goes up. The bend between them is soft.
    let mut path: Vec<usize> = (0..nodes.len()).take_while(|&i| nodes[i].limb == 0).collect();
    let given = smoothstep(lost as f32 + 2.0, lost as f32 + 9.0, t_end * STEPS as f32);
    // How much each piece belongs to the stem.
    let mut fork = usize::MAX;
    let mut firm: Vec<f32> = nodes.iter().map(|n| if n.limb == 0 { 1.0 } else { 0.0 }).collect();
    if next > 0 && given > 0.0 && let Some(first) = nodes.iter().position(|n| n.limb == next) {
        fork = nodes[first].up;
        path.truncate(fork + 1);
        for (i, n) in nodes.iter().enumerate() { if n.limb == 0 && i > fork { firm[i] = 1.0 - given } else if n.limb == next { firm[i] = given } }
        path.extend((first..nodes.len()).take_while(|&i| nodes[i].limb == next));
        let old: Vec<Vec3> = path.iter().map(|i| nodes[*i].p).collect();
        // Measured along the wood, not in pieces: a new piece at the end or in between changes nothing.
        let mut far = vec![0f32; old.len()];
        for k in 1..old.len() { far[k] = far[k - 1] + old[k].distance(old[k - 1]) }
        let all = far[far.len() - 1];
        let place = |s: f32| { let k = far.partition_point(|f| *f < s).clamp(1, far.len() - 1); old[k - 1].lerp(old[k], ((s - far[k - 1]) / (far[k] - far[k - 1]).max(1e-6)).clamp(0.0, 1.0)) };
        let soft: Vec<Vec3> = far.iter().map(|&s| {
            let wide = s.min(all - s).min(0.30);
            (-7..=7).map(|j| place(s + wide * j as f32 / 8.0) * (8 - (j as i32).abs()) as f32).sum::<Vec3>() / 64.0
        }).collect();
        let mut moved = vec![Vec3::ZERO; nodes.len()];
        let mut on = vec![false; nodes.len()];
        for (k, i) in path.iter().enumerate() { moved[*i] = (soft[k] - old[k]) * given; on[*i] = true }
        for i in 1..nodes.len() { if !on[i] { moved[i] = carried(&nodes, &seat, &moved, i) } }
        for (n, m) in nodes.iter_mut().zip(moved) { n.p += m }
    }
    let mut shift = vec![Vec3::ZERO; nodes.len()];
    match gave {
        Gave::Ask(out) => {
            let was: Vec<Vec3> = nodes.iter().map(|n| n.p).collect();
            apart(&mut nodes, &limbs, &firm, &size, &seat, fork);
            // Each limb tells how far it gave way at each of its years, without what the wood below it did.
            let moved: Vec<Vec3> = nodes.iter().zip(&was).map(|(n, w)| n.p - *w).collect();
            let mut foot = vec![Vec3::ZERO; nodes.len()];
            let mut told = vec![vec![]; history.limbs.len()];
            for i in 1..nodes.len() {
                let u = nodes[i].up;
                foot[i] = if nodes[u].limb == nodes[i].limb { foot[u] } else { carried(&nodes, &seat, &moved, i) };
                told[nodes[i].limb].push((nodes[i].mark.at, moved[i] - foot[i]));
            }
            *out.borrow_mut() = told;
        }
        Gave::Know(a, b, x) => {
            let mut foot = vec![Vec3::ZERO; nodes.len()];
            for i in 1..nodes.len() {
                let u = nodes[i].up;
                foot[i] = if nodes[u].limb == nodes[i].limb { foot[u] } else { carried(&nodes, &seat, &shift, i) };
                let (l, at) = (nodes[i].limb, nodes[i].mark.at);
                shift[i] = foot[i] + told(&a[l], at).lerp(told(&b[l], at), *x);
            }
            for (n, m) in nodes.iter_mut().zip(&shift) { n.p += *m }
        }
    }
    // As high and as wide as asked, whatever died at the top.
    // An old one has no single top. So the size does not hang on one limb, which may be dying.
    let top = {
        let (sum, all) = nodes.iter().fold((0.0, 0.0), |(s, a), n| { let w = n.mark.bear * n.mark.own; (s + w * n.p.y.max(0.0).powi(16), a + w) });
        lerp(nodes.iter().map(|n| n.p.y).fold(0.0, f32::max), (sum / all).powf(1.0 / 16.0) * 1.16, full)
    };
    let scale = Vec3::new(p.spread / broad(age), 1.0, p.spread / broad(age)) * p.height / top;
    let end = (1..path.len()).find(|&k| { let v = nodes[path[k]].p - nodes[path[k - 1]].p; v.y < v.length() * 0.35 || nodes[path[k]].p.y > top * lerp(0.92, 0.86, age) }).unwrap_or(path.len()).max(3).min(path.len());
    path.truncate(end);
    // Two pieces of the stem can lie in the same place where it goes on in a limb. They become one.
    let mut gone = vec![false; nodes.len()];
    let mut stem = vec![path[0]];
    for &i in &path[1..] {
        let u = stem[stem.len() - 1];
        if nodes[i].p.y - nodes[u].p.y > 0.003 { nodes[i].up = u; stem.push(i) } else { gone[i] = true; nodes[i].up = u }
    }
    let path = stem;
    let end = path.len();
    for i in 1..nodes.len() { while gone[nodes[i].up] { nodes[i].up = nodes[nodes[i].up].up } }
    let mut on = vec![false; nodes.len()];
    path.iter().for_each(|i| on[*i] = true);
    let mut order = path.clone();
    let rest: Vec<usize> = (0..nodes.len()).filter(|i| !on[*i] && !gone[*i]).collect();
    // The first node after the stem grows from another place than its end, which tells where the stem stops.
    let other = rest.iter().position(|i| nodes[*i].up != path[end - 1] && on[nodes[*i].up]);
    if let Some(k) = other { order.push(rest[k]) }
    order.extend(rest.iter().enumerate().filter(|(k, _)| Some(*k) != other).map(|(_, i)| *i));
    let mut to = vec![0; nodes.len()];
    for (k, i) in order.iter().enumerate() { to[*i] = k }
    let out: Vec<Node> = order.iter().map(|&i| { let n = &nodes[i]; Node { p: n.p * scale, up: if i == 0 { usize::MAX } else { to[n.up] }, r: 0.0, torn: false, dead: 0.0 } }).collect();
    let cut = lerp(0.92, 0.86, age);
    let marks: Vec<Mark> = order.iter().map(|&i| Mark { stem: firm[i] * ((cut - nodes[i].p.y / top) / 0.06).clamp(0.0, 1.0), ..nodes[i].mark }).collect();
    Laid { nodes: out, marks, stem: path.len() }
}
/// The wood of a live oak of this age, the stem first, each node after the one it grows from. And for every node a name, which it keeps through the years, and how many leaves it has, from 0 to 1. Last, how hard the limbs of its old age pull at the foot, and which way.
pub(super) fn oak(p: &TreeParams, age: f32) -> (Vec<Node>, Vec<u32>, Vec<f32>, Vec<(Vec3, f32)>) {
    debug_assert!(p.kind == TreeKind::Oak);
    let mut history = history(p);
    let old = { let (spread, girth) = figure(13.5, Some(1.0)); TreeParams { spread, girth, ..p.clone() } };
    let ask = |history: &History, p: &TreeParams, k: f32| { let g = Gave::Ask(Default::default()); let l = lay(p, history, k / KEYS, full(k / KEYS), &g); let Gave::Ask(t) = g else { unreachable!() }; (l, t.into_inner()) };
    let half = TreeParams { spread: broad(0.5), ..p.clone() };
    let low = (age * KEYS).floor().min(KEYS - 1.0);
    // They do not need each other.
    let all = |history: &History| rayon::join(|| rayon::join(|| ask(history, &old, KEYS).0, || ask(history, &half, KEYS * 0.5).0), || rayon::join(|| ask(history, p, low).1, || ask(history, p, low + 1.0).1));
    let (mut z, mut ab) = all(&history);
    // Where two big parts of the old tree go through each other, the weaker one was never born, at no age.
    let whole = dress(&old, &history, 1.0, Laid { nodes: z.0.nodes.clone(), marks: z.0.marks.clone(), stem: z.0.stem }, &z.0, &z.1);
    // Its clumps end a little under the height one asks for. The upper crown makes up for it, by the same share at every age.
    let rise = (0.96 * old.height / whole.0.iter().map(|n| n.p.y).fold(0.0, f32::max) - 1.0).clamp(0.0, 0.09);
    let wood = thick_oak(whole.0, &old);
    // The roots follow its limbs, so they have one place and one share at every age.
    let pulls = pulls(&wood, &whole.1);
    history.unborn = crossed(&old, &wood, &whole.1);
    if !history.unborn.is_empty() { (z, ab) = all(&history) }
    let today = lay(p, &history, age, full(age), &Gave::Know(&ab.0, &ab.1, age * KEYS - low));
    let (mut nodes, marks) = dress(p, &history, age, today, &z.0, &z.1);
    raise(&mut nodes, p.height, rise * full(age).powi(2));
    let leaf = leaves(&nodes, &marks, full(age)).0;
    (nodes, marks.iter().map(|m| m.name).collect(), leaf, pulls)
}
/// Stretches the upper crown by this share.
fn raise(nodes: &mut [Node], h: f32, by: f32) {
    for n in nodes { n.p.y *= 1.0 + by * smoothstep(0.3, 0.75, n.p.y / h) }
}
/// How hard each limb on the stem pulls at the foot, and which way: with its thickness and its reach. The lean of the stem pulls too.
fn pulls(n: &[Node], marks: &[Mark]) -> Vec<(Vec3, f32)> {
    let stem = stem_of(n);
    let flat = |v: Vec3| v * Vec3::new(1.0, 0.0, 1.0);
    let mut out: Vec<(Vec3, f32)> = (stem..n.len()).filter(|&i| n[i].up < stem && marks[i].limb != NONE).map(|i| {
        let foot = n[n[i].up].p;
        let away = (i..n.len()).filter(|&k| marks[k].limb == marks[i].limb).map(|k| flat(n[k].p - foot)).max_by(|a, b| a.length().total_cmp(&b.length())).unwrap();
        (away, away.length() * n[i].r.powi(2))
    }).collect();
    let lean = flat(n[stem / 2].p);
    out.push((lean, lean.length() * n[0].r.powi(2)));
    out
}
/// From middle age on the small wood is not grown one by one. Clumps of leaves hang on the limbs instead. This is how far that has got.
fn full(age: f32) -> f32 { ((age - 0.16) / 0.34).clamp(0.0, 1.0) }
/// Hangs the clumps and the shoots on the limbs of a tree at this age. `old` and `mid` have the limbs of the same tree in its old age and in middle age.
fn dress(p: &TreeParams, history: &History, age: f32, today: Laid, old: &Laid, mid: &Laid) -> (Vec<Node>, Vec<Mark>) {
    let Laid { mut nodes, mut marks, mut stem } = today;
    let full = full(age);
    if full > 0.0 { stem = clouds(&mut nodes, &mut marks, stem, p, age, full, old, mid, history) }
    let trunk = axis(&nodes[..stem], p.height);
    // Limbs grow short leafy shoots with the years, the big ones on their inner parts, well up in the crown and away from the stem.
    let inner: Vec<f32> = nodes.iter().zip(&marks).map(|(n, m)| {
        if m.limb == 0 || m.limb == NONE || history.limbs[m.limb].order > 2 { return 0.0 }
        smoothstep(0.30, 0.38, n.p.y / p.height) * smoothstep(0.10, 0.14, aside(&trunk, n.p) / p.height)
    }).collect();
    shoots(&mut nodes, &mut marks, &inner, &trunk, p.height, full);
    (nodes, marks)
}
/// The weaker of each two parts that go through each other where one sees it: both thicker than 1 percent of the height, sharing more than a third of the thinner one, and more than 0.2 of the height from their fork along the wood.
fn crossed(p: &TreeParams, n: &[Node], marks: &[Mark]) -> Vec<Part> {
    let h = p.height;
    let mut long = vec![0f32; n.len()];
    for i in 1..n.len() { long[i] = long[n[i].up] + n[i].p.distance(n[n[i].up].p) }
    // A short shoot is no part of its own.
    let big: Vec<usize> = (1..n.len()).filter(|&i| n[i].r > h * 0.005 && marks[i].shoot >= 0.0).collect();
    let part = |i: usize| if marks[i].limb == NONE { Part::Clump(marks[i].at as usize) } else { Part::Limb(marks[i].limb) };
    // How thick a part is where it starts.
    let foot = |mut i: usize| { while i > 0 && part(n[i].up) == part(i) { i = n[i].up } n[i].r };
    let mut out = vec![];
    for (k, &a) in big.iter().enumerate() { for &b in &big[..k] {
        let wide = n[a].r + n[b].r;
        if n[a].p.distance(n[b].p) > wide + n[a].p.distance(n[n[a].up].p) + n[b].p.distance(n[n[b].up].p) { continue }
        if wide - between((n[n[a].up].p, n[a].p), (n[n[b].up].p, n[b].p)) <= n[a].r.min(n[b].r) * 2.0 / 3.0 { continue }
        let (mut i, mut j) = (a, b);
        while i != j { if i > j { i = n[i].up } else { j = n[j].up } }
        if long[a] + long[b] - 2.0 * long[i] <= (h * 0.2).max(wide * 4.0 + h * 0.04) { continue }
        let weak = part(if foot(a) < foot(b) { a } else { b });
        if weak != Part::Limb(0) && !out.contains(&weak) { out.push(weak) }
    } }
    out
}
/// A part of the tree that can be left out with all it carries.
#[derive(Clone, Copy, PartialEq)]
enum Part { Limb(usize), Clump(usize) }
/// Wood that belongs to no grown limb.
const NONE: usize = usize::MAX;
/// How many leaves each piece of wood has, how many ends it carries, and how far it is from there outwards to the nearest leaves. Wood with up to two ends has all its leaves, with five it has none. Nothing here is yes or no, so no leaf jumps as the tree ages.
fn leaves(nodes: &[Node], marks: &[Mark], full: f32) -> (Vec<f32>, Vec<f32>, Vec<f32>) {
    let n = nodes.len();
    // A young tree keeps them a little longer.
    let most = lerp(5.0, 4.5, full);
    let far = 0.15 * nodes.iter().map(|n| n.p.y).fold(0.0, f32::max);
    let (mut leaf, mut load, mut bare) = (vec![0f32; n], vec![0f32; n], vec![far; n]);
    for i in (0..n).rev() {
        // A short shoot does not take the leaves from the wood it stands on.
        load[i] = load[i].max(marks[i].bear);
        leaf[i] = marks[i].own * ((most - load[i]) / (most - 2.0)).clamp(0.0, 1.0);
        // Just a few leaves do not hide it, least of all on a young tree, where each twig stands alone.
        bare[i] *= 1.0 - smoothstep(lerp(0.30, 0.15, full), 0.45, leaf[i]);
        if i == 0 { break }
        let u = nodes[i].up;
        if marks[i].shoot >= 0.0 { load[u] += load[i] }
        bare[u] = bare[u].min(bare[i] + nodes[i].p.distance(nodes[u].p));
    }
    (leaf, load, bare)
}
/// A limb with only one cloud at its end stays thin, and would look like a wire. A thick one looks like a beam near the stem. Short leafy shoots grow on such wood.
fn shoots(nodes: &mut Vec<Node>, marks: &mut Vec<Mark>, inner: &[f32], trunk: &[Vec3], h: f32, full: f32) {
    let (leaf, load, bare) = leaves(nodes, marks, full);
    for i in 1..load.len() {
        let wire = 1.0 - smoothstep(12.0, 24.0, load[i]);
        // None low at the stem.
        let clear = smoothstep(0.135, 0.17, nodes[i].p.y / h).max(smoothstep(0.11, 0.15, aside(trunk, nodes[i].p) / h));
        // On a young tree only where the wood is bare for a tenth of the height.
        let pole = smoothstep(lerp(0.035, 0.055, full), 0.085, bare[i] / h) * wire;
        let much = marks[i].shoot * (1.0 - leaf[i]) * (full * (inner[i] * 0.5).max(wire)).max(pole) * clear;
        if much <= 0.0 { continue }
        // Its numbers come from the wood it stands on, so it stays the same shoot while others come and go.
        let id = hash_u32(marks[i].name ^ 0x5407);
        let rng = &mut Rng::new(id as u64);
        let ahead = (nodes[i].p - nodes[nodes[i].up].p).normalize_or(Vec3::Y);
        // It keeps its direction when the wood turns a little.
        let mut d = (rng.dir() + Vec3::Y * 0.4).normalize_or(ahead);
        let mut at = i;
        let long = 2 + rng.int(2);
        for k in 0..long {
            let own = (much * long as f32 - k as f32).min(1.0);
            if own <= 0.0 { break }
            // Half the leaves of a twig at the rim: the masses stay the fullest.
            marks.push(Mark { name: name(id, k), own: own * 0.5, bear: own, shoot: -1.0, limb: NONE, at: 0.0, stem: 0.0 });
            nodes.push(Node { p: nodes[at].p + d * h * 0.020, up: at, r: 0.0, torn: false, dead: 0.0 });
            at = nodes.len() - 1;
            d = (d + rng.dir() * 0.35 + Vec3::Y * 0.1).normalize();
        }
    }
}
/// The line of the stem up to a fixed height, so it does not matter where the stem ends.
fn axis(stem: &[Node], h: f32) -> Vec<Vec3> {
    let top = h * 0.6;
    let k = (1..stem.len()).find(|&k| stem[k].p.y >= top).unwrap_or(stem.len() - 1).max(1);
    let (a, b) = (stem[k - 1].p, stem[k].p);
    stem[..k].iter().map(|n| n.p).chain([a.lerp(b, ((top - a.y) / (b.y - a.y).max(1e-6)).clamp(0.0, 1.0))]).collect()
}
/// How far a place is from that line, level with it. Above its end the line goes straight up.
fn aside(line: &[Vec3], q: Vec3) -> f32 {
    let i = line.partition_point(|p| p.y < q.y).clamp(1, line.len() - 1);
    let (a, b) = (line[i - 1], line[i]);
    let at = a.lerp(b, ((q.y - a.y) / (b.y - a.y).max(1e-6)).clamp(0.0, 1.0));
    (q.x - at.x).hypot(q.z - at.z)
}
/// How far the wood moved on which node `i` stands.
fn carried(nodes: &[Wood], seat: &[Option<(usize, usize, f32)>], moved: &[Vec3], i: usize) -> Vec3 {
    let u = nodes[i].up;
    match seat[nodes[i].limb] { Some((a, b, x)) if nodes[u].limb != nodes[i].limb => moved[a].lerp(moved[b], x), _ => moved[u] }
}
/// Big limbs do not grow through each other: where two come close, both give way, more the further they are from their feet. The stem stays, `firm` says what belongs to it.
fn apart(nodes: &mut [Wood], limbs: &[Limb], firm: &[f32], size: &[f32], seat: &[Option<(usize, usize, f32)>], fork: usize) {
    // How far each place is from the foot of its limb.
    let mut far = vec![0f32; nodes.len()];
    for i in 1..nodes.len() { let u = nodes[i].up; far[i] = nodes[i].p.distance(nodes[u].p) + if nodes[u].limb == nodes[i].limb && !(nodes[i].limb == 0 && u == fork) { far[u] } else { 0.0 } }
    let order = |i: usize| limbs[nodes[i].limb].order;
    let big: Vec<usize> = (1..nodes.len()).filter(|&i| order(i) <= 2).collect();
    let kind: Vec<usize> = big.iter().map(|&i| order(i).max(1) as usize - 1).collect();
    // A twig end that is just growing pushes only as much as it is there.
    let own: Vec<f32> = nodes.iter().map(|n| n.mark.own).collect();
    let free: Vec<f32> = big.iter().map(|&i| own[i] * lerp(smoothstep(0.02, 0.09, far[i]), 1.0, firm[i])).collect();
    // The pieces before and after each one on the same limb.
    let (mut before, mut after) = (vec![usize::MAX; nodes.len()], vec![usize::MAX; nodes.len()]);
    for &i in &big { let u = nodes[i].up; if nodes[u].limb == nodes[i].limb { before[i] = u; after[u] = i } }
    let owner: Vec<usize> = big.iter().map(|&i| nodes[i].limb).collect();
    for _ in 0..40 {
        let place: Vec<Vec3> = big.iter().map(|&i| nodes[i].p).collect();
        let given: Vec<Vec3> = (0..big.len()).into_par_iter().map(|a| {
            let mut sum = Vec3::ZERO;
            for b in 0..big.len() {
                let v = place[a] - place[b];
                if v.y.abs() > 0.085 || owner[a] == owner[b] { continue }
                let room = [0.085, 0.070, 0.055][kind[a] + kind[b]] * size[owner[a]].min(size[owner[b]]) * free[a].min(free[b]);
                let d = v.length();
                if d < room { sum += v.normalize_or(if owner[a] > owner[b] { Vec3::Y } else { -Vec3::Y }) * (room - d) * 0.35 }
            }
            sum
        }).collect();
        let mut push = vec![Vec3::ZERO; nodes.len()];
        for (k, &i) in big.iter().enumerate() { push[i] = given[k] }
        // The whole piece around the place gives way, so no new elbow comes in.
        for _ in 0..3 {
            let was = push.clone();
            // A piece that is only half there lets half of the next one through.
            let look = |i: usize, next: &[usize]| {
                let (mut sum, mut left, mut at) = (Vec3::ZERO, 1.0, next[i]);
                for _ in 0..2 { if at == usize::MAX { break } sum += was[at] * own[at] * left; left *= 1.0 - own[at]; at = next[at] }
                (sum, 1.0 - left)
            };
            for &i in &big { let (a, b) = (look(i, &before), look(i, &after)); push[i] = (was[i] * 2.0 + a.0 + b.0) / (2.0 + a.1 + b.1) }
        }
        // A limb goes along with the wood it stands on.
        let mut foot = vec![Vec3::ZERO; nodes.len()];
        let mut moved = vec![Vec3::ZERO; nodes.len()];
        for i in 1..nodes.len() {
            let u = nodes[i].up;
            foot[i] = if nodes[u].limb == nodes[i].limb { foot[u] } else { carried(nodes, seat, &moved, i) };
            moved[i] = foot[i] + (push[i] * Vec3::new(1.0, 0.4, 1.0)).clamp_length_max(0.02) * (1.0 - firm[i]) * smoothstep(0.01, 0.07, far[i]);
        }
        for (n, m) in nodes.iter_mut().zip(moved) { n.p += m }
    }
}
/// The outline of an old crown, in heights of the tree, seen from its middle.
struct Dome { wide: Vec2, middle: Vec3, lumps: [f32; 3], peak: Vec2, hang: f32, down: f32 }
impl Dome {
    fn rim(&self, d: Vec3) -> Vec3 {
        let a = d.z.atan2(d.x);
        let l = self.lumps;
        let crest = 0.84 + 0.22 * (-(Vec2::new(d.x, d.z) - self.peak).length_squared() / 0.40).exp();
        // In middle age some limbs are ahead of the others.
        let hill = 1.0 + (0.095 * (2.0 * a + l[0]).sin() + 0.085 * (3.0 * a + l[1] + 2.0 * d.y).sin() + 0.055 * (5.0 * a + l[2] - 4.0 * d.y).sin()) * lerp(1.6, 1.0, self.down);
        let square = (d.x.hypot(d.z).powf(2.2) + d.y.abs().powf(2.2)).powf(-1.0 / 2.2);
        let up = (1.0 - self.middle.y) * 0.89;
        let q = d * square * Vec3::new(self.wide.x, if d.y > 0.0 { up * crest } else { self.hang }, self.wide.y) * hill;
        q.with_y(q.y.min(up * 1.02))
    }
    /// The middle of a mass of leaves of this size, just inside the rim.
    fn mass(&self, d: Vec3, big: f32) -> Vec3 { let rim = self.rim(d); self.middle + rim * (1.0 - 0.85 * big / rim.length().max(1e-4)).max(0.2) }
}
/// Where a small cloud of leaves belongs: on a mass, or deeper in the crown.
enum Home { Mass(Vec3, f32, Vec3), Deep(Vec3) }
struct Cloud { id: u32, home: Home, r: f32 }
impl Cloud {
    fn place(&self, dome: &Dome) -> Vec3 { match self.home { Home::Mass(d, big, off) => dome.mass(d, big) + off, Home::Deep(d) => dome.middle + dome.rim(d.normalize_or(Vec3::Y)) * d.length() } }
}
/// A crooked twig from a place at a node to another place, with two or three soft kinks. It keeps its shape and only stretches when its ends move. Its nodes are counted from the far end.
fn way(nodes: &mut Vec<Node>, from: usize, start: Vec3, to: Vec3, step: f32, id: u32) {
    let long = start.distance(to);
    let many = 3 + (own(id, 0, 90) * 2.0) as usize;
    // Where the kinks are, and how far each one stands off the straight way.
    let kink = |k: usize| if k == 0 || k == many { (k as f32 / many as f32, Vec3::ZERO) } else { ((k as f32 + 0.5 * (own(id, k, 91) - 0.5)) / many as f32, dir(id, k, 92) * 0.12) };
    let place = |t: f32| {
        let k = (1..many).find(|&k| kink(k).0 >= t).unwrap_or(many);
        let (a, b) = (kink(k - 1), kink(k));
        let x = ((t - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        start.lerp(to, t) + a.1.lerp(b.1, lerp(x, x * x * (3.0 - 2.0 * x), 0.5)) * long
    };
    let mut up = from;
    for k in (0..(long / step).ceil().max(1.0) as usize).rev() {
        nodes.push(Node { p: place((1.0 - k as f32 * step / long.max(1e-6)).max(0.0)), up, r: 0.0, torn: false, dead: 0.0 });
        up = nodes.len() - 1;
    }
}
/// Leaves stand in masses, each a heap of small clouds, over the inside of one broad uneven dome. Each cloud hangs on the nearest wood that lies further in. Three windows between them show the limbs.
/// The clouds are chosen once, for the old tree. A younger one has the same ones: they move with its dome, and each comes and goes twig by twig.
/// Wood that grew out of the dome is cut back. Returns how many nodes the stem has after that.
#[allow(clippy::too_many_arguments)]
fn clouds(nodes: &mut Vec<Node>, marks: &mut Vec<Mark>, stem: usize, p: &TreeParams, age: f32, full: f32, grown: &Laid, mid: &Laid, history: &History) -> usize {
    let limbs = &history.limbs;
    let h = p.height;
    let step = h * 0.028;
    let rng = &mut Rng::new(p.seed as u64 ^ 0x7ee5);
    let wide = Vec2::new(rng.range(0.88, 1.08), rng.range(0.88, 1.08)) * 0.5;
    let tilt = rng.disc() * 0.20;
    rng.f();
    let lumps = [rng.f() * 6.28, rng.f() * 6.28, rng.f() * 6.28];
    let peak = { let a = rng.f() * 6.28; Vec2::new(a.cos(), a.sin()) * rng.range(0.12, 0.38) };
    let hang = if rng.chance(0.4) { 0.32 } else { 0.265 };
    // An egg on a clear stem in middle age, an old one sinks towards the ground.
    let shape = |down: f32, spread: f32| Dome { wide: wide * spread, middle: Vec3::new(tilt.x * 0.44, lerp(0.54, 0.45, down), tilt.y * 0.44), lumps, peak, hang: hang * lerp(0.92, 1.0, down), down };
    let down = smoothstep(0.4, 0.95, age);
    let (dome, old) = (shape(down, p.spread), shape(1.0, broad(1.0)));
    // A window opens over the inner part of a big limb, where one sees it from the side.
    let turn = rng.f() * TAU;
    let windows: Vec<Vec3> = (0..3).map(|k| { let (a, y) = (turn + k as f32 * TAU / 3.0 + rng.normal() * 0.3, rng.range(-0.30, 0.20)); Vec3::new(a.cos(), y, a.sin()).normalize() }).collect();
    let open = |d: Vec3| windows.iter().any(|w| w.dot(d) > 0.94);
    let flat = Vec3::new(1.0, 1.0 / 0.74, 1.0);
    let floor = lerp(2.4 / 9.5, 0.13, down);
    let middle = dome.middle * h;
    // What stands out of the leaves is cut back, from its end to the first wood inside. The stem stays.
    let edge = lerp(1.6, 0.86, full);
    let all_wood: Vec<(Vec3, usize, usize, f32)> = nodes.iter().zip(marks.iter()).map(|(n, m)| (n.p, n.up, m.limb, m.at)).collect();
    let mut keep = vec![false; nodes.len()];
    let mut back = vec![0f32; nodes.len()];
    for i in (0..nodes.len()).rev() {
        let q = nodes[i].p - middle;
        let rim = dome.rim(q.normalize_or(Vec3::Y)).length() * h * edge;
        let inside = ((rim + h * 0.01 - q.length()) / (h * 0.055)).clamp(0.0, 1.0) * ((nodes[i].p.y - floor * h * full) / (h * 0.04)).clamp(0.0, 1.0);
        // The stem stands, as far as it is one already.
        let inside = lerp(inside, 1.0, marks[i].stem);
        marks[i].own *= inside;
        marks[i].bear *= inside;
        // Wood that leaves the dome and comes back in stays, and gets its shoots.
        // What is only just growing holds the wood below it only as much as it is there.
        let there = marks[i].own * marks[i].bear;
        marks[i].shoot *= back[i].max(inside);
        back[i] = back[i].max(inside * there);
        if back[i] > 0.0 || i < 4 { keep[i] = true }
        if i > 0 { let u = nodes[i].up; back[u] = back[u].max(back[i]) }
    }
    // Wood that is cut back slides in to the place of the cut, with all that hangs on it. What has no length left is gone.
    let mut hold: Vec<Vec3> = all_wood.iter().map(|w| w.0).collect();
    for i in 1..hold.len() {
        let mut u = all_wood[i].1;
        while !keep[u] { u = all_wood[u].1 }
        hold[i] = if keep[i] { hold[u].lerp(hold[i], back[i]) } else { hold[u] };
        if i >= 4 && hold[i].distance(hold[u]) < h * 0.0015 { keep[i] = false; hold[i] = hold[u] }
        nodes[i].p = hold[i];
        nodes[i].up = u;
    }
    // The stem ends where the last of its wood is cut. The first node after it grows from another place than its end, which tells where it stops.
    let mut kept: Vec<usize> = (0..nodes.len()).filter(|&i| keep[i]).collect();
    let stem = kept.partition_point(|i| *i < stem);
    if let Some(k) = (stem..kept.len()).find(|&k| nodes[kept[k]].up < kept[stem - 1]) { kept[stem..=k].rotate_right(1) }
    let mut to = vec![0; nodes.len()];
    for (k, i) in kept.iter().enumerate() { to[*i] = k }
    *nodes = kept.iter().map(|&i| Node { up: if i == 0 { usize::MAX } else { to[nodes[i].up] }, ..nodes[i].clone() }).collect();
    *marks = kept.iter().map(|&i| marks[i]).collect();
    // The choice, in heights of the tree, on the dome of the old one.
    let mut masses: Vec<(Vec3, f32)> = vec![];
    for _ in 0..4000 {
        let (d, big) = (rng.dir(), rng.range(0.100, 0.165));
        if d.y < -0.12 && d.x.hypot(d.z) < 0.75 || open(d) { continue }
        let c = old.mass(d, big);
        if masses.iter().all(|(o, s)| ((old.mass(*o, *s) - c) * flat).length() > (big + s) * 0.98) { masses.push((d, big)) }
    }
    if masses.is_empty() { return stem }
    let id = |k: usize| hash_u32(p.seed.rotate_left(9) ^ hash_u32(k as u32 + 0x0c10));
    let mut all: Vec<(Cloud, Vec3)> = vec![];
    for k in 0..9000 {
        if all.len() >= 152 { break }
        let (out, big) = masses[rng.int(masses.len())];
        let (q, r, far) = (rng.dir(), rng.range(0.030, 0.056), rng.range(0.80, 1.14));
        if q.dot(out + Vec3::Y * 0.5) < -0.25 { continue }
        let cloud = Cloud { id: id(k), home: Home::Mass(out, big, q / flat * (big * far - r * 0.6)), r };
        let c = cloud.place(&old);
        if c.y < 0.13 { continue }
        if all.iter().all(|(o, s)| ((*s - c) * flat).length() > (r + o.r) * 0.70) { all.push((cloud, c)) }
    }
    let mut deep = 0;
    for k in 9000..12000 {
        if deep >= 40 { break }
        let (d, r, far) = (rng.dir(), rng.range(0.050, 0.075), rng.range(0.50, 0.74));
        if d.y < -0.25 || open(d) { continue }
        let cloud = Cloud { id: id(k), home: Home::Deep(d * far), r };
        let c = cloud.place(&old);
        if all.iter().all(|(o, s)| ((*s - c) * flat).length() > (r + o.r) * 0.85) { all.push((cloud, c)); deep += 1 }
    }
    all.sort_by(|a, b| (a.1 - old.middle).length().total_cmp(&(b.1 - old.middle).length()));
    // Who hangs on whom is chosen once too: most clouds stand on the way to a cloud further in, only the inner ones look for a limb.
    let mut on: Vec<Option<usize>> = vec![];
    let mut other: Vec<Option<(f32, usize)>> = vec![];
    let mut many = vec![0; all.len()];
    for (i, (cloud, c)) in all.iter().enumerate() {
        let best = (0..i).filter(|&j| many[j] < 3).map(|j| {
            let o = all[j].1;
            let ahead = (o - on[j].map_or(old.middle, |k: usize| all[k].1)).normalize_or(Vec3::Y);
            let (way, far) = (*c - o, c.distance(o));
            // No twig leads back in to the stem.
            let side = |q: Vec3| (q.x - old.middle.x).hypot(q.z - old.middle.z);
            let home = (side(o) - side(*c) - 0.02).max(0.0) * 8.0;
            (home + far * (1.0 + 3.0 * (0.75 - ahead.dot(way.normalize_or(Vec3::Y))).max(0.0)) + 1.2 * (o.distance(old.middle) - c.distance(old.middle) + cloud.r).max(0.0), j)
        }).min_by(|a, b| a.0.total_cmp(&b.0));
        other.push(best);
        let best = best.filter(|b| b.0 < 0.17);
        if let Some((_, j)) = best { many[j] += 1 }
        on.push(best.map(|b| b.1));
    }
    // The inner ones choose their place on the limbs once, where it suits the old tree and the one of middle age together. At every age they hang on the same limb, as many years along it.
    let hook: Vec<Option<(f32, (usize, f32))>> = {
        let g = &grown.nodes;
        let trunk = axis(&g[..grown.stem], h);
        let middle = old.middle * h;
        let fit: Vec<f32> = g.iter().zip(&grown.marks).enumerate().map(|(i, (n, m))| {
            let q = n.p - middle;
            let inside = if i <= grown.stem { 1.0 } else { ((old.rim(q.normalize_or(Vec3::Y)).length() * h * 0.86 - q.length()) / (h * 0.02)).clamp(0.0, 1.0) };
            m.own.max(m.shoot) * m.bear * inside
        }).collect();
        // The same places on the tree of middle age: where each one is, which way its wood goes, how far it is off the stem and how well it fits.
        let halfway = shape(smoothstep(0.4, 0.95, 0.5), broad(0.5));
        let centre = halfway.middle * h;
        let line = axis(&mid.nodes[..mid.stem], h);
        let mut parts: Vec<Vec<usize>> = vec![vec![]; limbs.len()];
        for (i, m) in mid.marks.iter().enumerate() { parts[m.limb].push(i) }
        for w in &mut parts { w.sort_by(|a, b| mid.marks[*a].at.total_cmp(&mid.marks[*b].at)) }
        let then: Vec<(Vec3, Vec3, f32, f32)> = grown.marks.iter().map(|m| {
            let (mut limb, mut years) = (m.limb, m.at);
            while parts[limb].is_empty() { let (u, s) = limbs[limb].from.unwrap(); (limb, years) = (u, s as f32 + 1.0) }
            let w = &parts[limb];
            let i = w[w.partition_point(|&i| mid.marks[i].at < years - 1e-3).min(w.len() - 1)];
            let p = mid.nodes[i].p;
            let q = p - centre;
            let inside = ((halfway.rim(q.normalize_or(Vec3::Y)).length() * h * 0.86 - q.length()) / (h * 0.02)).clamp(0.0, 1.0);
            (p, (p - if i > 0 { mid.nodes[mid.nodes[i].up].p } else { Vec3::ZERO }).normalize_or(Vec3::Y), if i < mid.stem { 0.0 } else { aside(&line, p) }, inside)
        }).collect();
        all.iter().zip(&on).map(|((cloud, c), on)| {
            if on.is_some() { return None }
            let foot2 = cloud.place(&halfway) * h - Vec3::Y * cloud.r * 0.35 * h;
            let (near2, deep2) = (aside(&line, foot2), foot2.distance(centre));
            let cost2 = |i: usize| {
                let (p, ahead, side, fit) = then[i];
                p.distance(foot2) * (1.0 + 3.0 * (0.75 - ahead.dot((foot2 - p).normalize_or(Vec3::Y))).max(0.0)) + 1.2 * (p.distance(centre) - deep2 + cloud.r * h).max(0.0) + (side - near2 - h * 0.03).max(0.0) * 8.0 + h * 0.35 * (1.0 - fit)
            };
            let foot = (*c - Vec3::Y * cloud.r * 0.35) * h;
            let (near, deep) = (aside(&trunk, foot), foot.distance(middle));
            let cost = |i: usize| {
                let (way, far) = (foot - g[i].p, g[i].p.distance(foot));
                let ahead = (g[i].p - g[g[i].up].p).normalize_or(Vec3::Y);
                // The end of the stem carries leaves too, or it would stand there like a post.
                let back = if i + 3 >= grown.stem && i < grown.stem { -h * 0.04 } else if i < grown.stem { h * 0.05 } else { (aside(&trunk, g[i].p) - near - h * 0.03).max(0.0) * 8.0 };
                far * (1.0 + 3.0 * (0.75 - ahead.dot(way.normalize_or(Vec3::Y))).max(0.0)) + 1.2 * (g[i].p.distance(middle) - deep + cloud.r * h).max(0.0) + back + h * 0.35 * (1.0 - fit[i])
            };
            (1..g.len()).filter(|&i| g[i].p.y > h * 0.15).map(|i| (cost(i) + cost2(i), i)).min_by(|a, b| a.0.total_cmp(&b.0)).map(|(cost, i)| (cost * 0.5 / h, (grown.marks[i].limb, grown.marks[i].at)))
        }).collect()
    };
    // One that is far from any wood would hang on a long wire. It takes the next cloud instead, and if that is far too, it does not grow.
    let hook: Vec<Option<(usize, f32)>> = hook.into_iter().enumerate().map(|(i, place)| {
        let (cost, place) = place?;
        if cost < 0.30 { return Some(place) }
        match other[i] { Some((c, j)) if c < cost => { on[i] = Some(j); None } _ => (cost < 0.50).then_some(place) }
    }).collect();
    // Where such a place is today, and the node next to it that still stands. Before the limb was born it is the place where it will grow.
    let mut whose: Vec<Vec<usize>> = vec![vec![]; limbs.len()];
    for (i, w) in all_wood.iter().enumerate() { whose[w.2].push(i) }
    for w in &mut whose { w.sort_by(|a, b| all_wood[*a].3.total_cmp(&all_wood[*b].3)) }
    let spot = |(mut limb, mut years): (usize, f32)| {
        while whose[limb].is_empty() { let (u, s) = limbs[limb].from.unwrap(); (limb, years) = (u, s as f32 + 1.0) }
        let w = &whose[limb];
        let next = w.partition_point(|&i| all_wood[i].3 < years).min(w.len() - 1);
        let b = all_wood[w[next]];
        // The first piece starts at the wood the limb stands on.
        let (a, from) = if next > 0 { (w[next - 1], all_wood[w[next - 1]].3) } else if b.1 == usize::MAX { (w[0], 0.0) } else { (b.1, 0.0) };
        let x = ((years - from) / (b.3 - from).max(1e-6)).clamp(0.0, 1.0);
        let mut at = if x > 0.5 { w[next] } else { a };
        while !keep[at] { at = all_wood[at].1 }
        (to[at], hold[a].lerp(hold[w[next]], x))
    };
    // How much of each cloud is there, and the node its twigs start from.
    let mut hangs: Vec<(f32, usize)> = vec![(0.0, 0); all.len()];
    let trunk = axis(&nodes[..stem], p.height);
    for (i, (cloud, _)) in all.iter().enumerate() {
        if history.unborn.contains(&Part::Clump(i)) { continue }
        let clump = i as f32;
        let (c, r) = (cloud.place(&dome) * h, cloud.r * h);
        let foot = c - Vec3::Y * r * 0.35;
        let near = aside(&trunk, foot);
        // How much of it is there. Low clouds wait until the crown sinks, and none hangs in front of the stem.
        let here = ((full - unit(hash_u32(cloud.id ^ 0x77)) * 0.7) / 0.3).clamp(0.0, 1.0) * smoothstep(floor - 0.05, floor + 0.01, c.y / h) * smoothstep(0.17, 0.22, c.y / h).max(smoothstep(0.10, 0.17, near / h));
        // It cannot be there before the one it stands on.
        let here = on[i].map_or(here, |j| here.min(hangs[j].0 * 1.2));
        if here <= 0.0 { continue }
        let (at, start) = match (on[i], hook[i]) { (Some(j), _) => (hangs[j].1, nodes[hangs[j].1].p), (None, Some(place)) => spot(place), _ => continue };
        let rng = &mut Rng::new((p.seed as u64) << 32 | cloud.id as u64);
        // Its twigs grow in their own small world, so they are the same wherever the cloud hangs.
        let mut air = vec![];
        for _ in 0..(70.0 * (r / (h * 0.1)).powi(2)).max(7.0) as u32 {
            let q = rng.dir() * rng.range(0.70, 1.0);
            if q.y > -0.20 { air.push(q * r / flat + Vec3::Y * r * 0.35) }
        }
        let mut twigs = vec![Node { p: Vec3::ZERO, up: usize::MAX, r: 0.0, torn: false, dead: 0.0 }];
        fill(&mut twigs, vec![0], air, h * 0.022, f32::NEG_INFINITY, 0.10, p.gnarl.clamp(0.0, 1.5), rng);
        let foot = start.lerp(foot, here);
        let before = nodes.len();
        way(nodes, at, start, foot, step, cloud.id);
        let there = here;
        marks.extend((before..nodes.len()).map(|i| { let k = nodes.len() - i; Mark { name: name(cloud.id, 5000 + k), own: if k <= 2 { there } else { 0.0 }, bear: there, shoot: if k % 2 == 0 { there } else { 0.0 }, limb: NONE, at: clump, stem: 0.0 } }));
        let end = nodes.len() - 1;
        let first = nodes.len();
        for (k, t) in twigs[1..].iter().enumerate() {
            let own = ((twigs.len() - 1) as f32 * here - k as f32).min(1.0);
            if own <= 0.0 { break }
            marks.push(Mark { name: name(cloud.id, k), own, bear: own, shoot: 0.0, limb: NONE, at: clump, stem: 0.0 });
            nodes.push(Node { p: foot + t.p, up: if t.up == 0 { end } else { first + t.up - 1 }, r: 0.0, torn: false, dead: 0.0 });
        }
        hangs[i] = (here, end);
    }
    stem
}
