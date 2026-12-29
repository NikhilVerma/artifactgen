//! How an oak gets old. It grows step by step from its seed and stops at its age, so a young oak is the old one earlier in its life.
//! A leader goes up and sets limbs, and all of them grow towards the light. Buds at the top die, and the leader gives way to its limbs. Strong limbs push weak ones out. The few that are left reach far, sink, and carry a dome of leaves each.
use super::{grow::{Node, crooked, fill, off_axis, shoots}, *};
use crate::skin::TreeKind;
use std::f32::consts::TAU;

/// Random numbers that belong to one limb at one step, whatever the others do.
fn own(id: u32, step: usize, what: u32) -> f32 { unit(hash_u32(hash_u32(id ^ (step as u32) << 8) ^ what.wrapping_mul(0x9e37_79b9))) }
fn dir(id: u32, step: usize, what: u32) -> Vec3 { let (a, z) = (own(id, step, what) * TAU, own(id, step, what + 1) * 2.0 - 1.0); let r = (1.0 - z * z).sqrt(); Vec3::new(a.cos() * r, z, a.sin() * r) }

struct Limb { id: u32, from: Option<(usize, usize)>, born: usize, order: u32, vigour: f32, way: f32, tip: Vec3, d: Vec3, segs: Vec<(Vec3, usize)>, dark: u32, died: Option<usize>, heir: bool, low: bool, great: bool, foot: f32, major: usize }
const STEPS: usize = 24;
/// The most living limbs and twigs an oak keeps.
const MOST: usize = 900;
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
struct Wood { p: Vec3, up: usize, limb: usize, dead: f32 }

/// The wood of a live oak of this age, the stem first, each node after the one it grows from.
pub(super) fn oak(p: &TreeParams, age: f32) -> Vec<Node> {
    debug_assert!(p.kind == TreeKind::Oak);
    let gnarl = 0.4 + 0.75 * p.gnarl;
    let me = hash_u32(p.seed ^ 0x0a6b);
    let t_end = 0.25 + 0.75 * age;
    let last = (t_end * STEPS as f32).ceil() as usize;
    let part = t_end * STEPS as f32 - (last as f32 - 1.0);
    let r = |k: u32| own(me, 0, 100 + k);
    let keeps = r(0) < 0.15;
    let lost = if keeps { usize::MAX } else { ((0.25 + 0.75 * lerp(0.23, 0.38, r(1))) * STEPS as f32) as usize };
    let (lumps, turn) = ([r(2) * TAU, r(3) * TAU, r(4) * TAU], r(5) * TAU);
    let lean = Vec2::from_angle(r(6) * TAU) * 0.10 * r(7);
    let reaches = r(8) < 0.2;
    // Half of those that lose their leader hand the stem over to one limb, and lean.
    let hands = r(13) < 0.75;
    let mut next = 0;
    let new = |id, from, born, order, vigour, way, tip, d, low| Limb { id, from, born, order, vigour, way, tip, d, segs: vec![], dark: 0, died: None, heir: false, low, great: false, foot: 0.0, major: 0 };
    let mut limbs = vec![new(me, None, 0, 0, 1.0, 0.0, Vec3::ZERO, Vec3::Y, false)];
    let mut rings = 0;
    for step in 1..=last {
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
        // A dead limb takes its side limbs with it, and falls after two more steps.
        for i in 1..limbs.len() {
            let u = limbs[i].from.unwrap().0;
            if let (Some(d), None) = (limbs[u].died, limbs[i].died) { if limbs[u].segs.len() <= limbs[i].from.unwrap().1 + 1 || limbs[u].order > 0 && false { limbs[i].died = Some(d) } }
        }
    }
    // From middle age on the small wood is not grown one by one. Clumps of leaves hang on the limbs instead.
    let full = smoothstep(0.24, 0.45, age);
    for l in &mut limbs { if l.died.is_none() && (l.order > 2 && unit(hash_u32(l.id ^ 0x3b)) < full) { l.died = Some(0) } }
    for i in 1..limbs.len() { if limbs[i].from.is_some_and(|f| f.0 > 0 && limbs[f.0].died == Some(0)) { limbs[i].died = Some(0) } }
    // A very dense crown gives up some of its last little twigs, so no oak costs far more than the others.
    let mut busy = vec![false; limbs.len()];
    for l in &limbs { if let (None, Some((u, _))) = (l.died, l.from) { busy[u] = true } }
    let living = limbs.iter().filter(|l| l.died.is_none()).count();
    let mut spare: Vec<usize> = (1..limbs.len()).filter(|&i| limbs[i].died.is_none() && !busy[i] && limbs[i].order > 2).collect();
    spare.sort_by_key(|i| hash_u32(limbs[*i].id));
    for i in spare.into_iter().take(living.saturating_sub(MOST)) { limbs[i].died = Some(0) }
    // Lay the wood out. Heavy limbs sink with the years, their ends turn up again.
    let mut alive = vec![false; limbs.len()];
    // A dead limb breaks off piece by piece, from its end.
    let left = |l: &Limb| l.died.map_or(1.0, |d| if l.order > 1 { 0.0 } else { 1.0 - ((t_end * STEPS as f32 - d as f32 + 1.0) / 3.0).clamp(0.0, 1.0) });
    for i in (0..limbs.len()).rev() {
        if left(&limbs[i]) > 0.0 { alive[i] = true }
        if alive[i] && let Some((u, _)) = limbs[i].from { alive[u] = true }
    }
    let mut nodes = vec![Wood { p: Vec3::ZERO, up: usize::MAX, limb: 0, dead: 0.0 }];
    let mut at: Vec<Vec<usize>> = vec![vec![]; limbs.len()];
    let mut kids: Vec<Vec<usize>> = vec![vec![]; limbs.len()];
    for i in 1..limbs.len() { kids[limbs[i].from.unwrap().0].push(i) }
    let mut sink = vec![0f32; limbs.len()];
    let scale = 1.0 / height(t_end);
    let mut foot = vec![0usize; limbs.len()];
    let spread_out = smoothstep(0.2, 0.5, age);
    for i in 0..limbs.len() {
        if i == 1 && spread_out > 0.0 {
            // Shoots leave the leader in pairs. As the stem thickens, only one of each pair becomes a big limb there: the big ones stand 3 to 8 percent of the height apart.
            let stem: Vec<usize> = (1..nodes.len()).filter(|&k| nodes[k].limb == 0).collect();
            let mut big: Vec<usize> = (1..limbs.len()).filter(|&k| alive[k] && limbs[k].order == 1 && limbs[k].died.is_none() && at[0].len() > limbs[k].from.unwrap().1).collect();
            big.sort_by(|a, b| limbs[*a].foot.total_cmp(&limbs[*b].foot).then(limbs[*a].id.cmp(&limbs[*b].id)));
            let mut free = 0.0f32;
            for k in big {
                let y = nodes[at[0][limbs[k].from.unwrap().1]].p.y;
                let want = lerp(y, y.max(free), spread_out);
                free = want + lerp(0.035, 0.080, own(limbs[k].id, 0, 70)) * if limbs[k].great || limbs[k].heir { 1.0 } else { 0.4 };
                if let Some(&n) = stem.iter().min_by(|a, b| (nodes[**a].p.y - want).abs().total_cmp(&(nodes[**b].p.y - want).abs())) { foot[k] = n }
            }
        }
        let l = &limbs[i];
        let from = match l.from { None => 0, Some((u, s)) => { if !alive[i] || at[u].len() <= s { continue } if foot[i] > 0 { foot[i] } else { at[u][s] } } };
        let years = (t_end - l.born as f32 / STEPS as f32).max(0.0);
        sink[i] = match l.from { None => 0.0, Some((u, _)) => sink[u] + if l.order == 1 && !l.heir { (if l.great { 0.46 } else { 0.22 }) * years * (1.0 - nodes[from].p.y).clamp(0.0, 1.0) * age } else { 0.0 } + if l.order == 1 && i != next { 0.28 * smoothstep(0.2, 0.5, age) * (1.0 - nodes[from].p.y).clamp(0.0, 1.0) } else { 0.0 } };
        let mut here = from;
        let n = l.segs.len();
        // Ends that lost all their leaves are gone; the wood up to the last living side limb stays.
        let bound = kids[i].iter().filter(|k| alive[**k] && limbs[**k].died.is_none()).map(|k| limbs[*k].from.unwrap().1 + 1).max().unwrap_or(0) as f32;
        let keep = if l.order == 0 && t_end * STEPS as f32 > lost as f32 { bound } else if l.died.is_some() {
            // Of a dead limb only a short stump stays, a tenth of the height. A long one looks like a spear.
            let (mut far, mut most) = (0.0, n as f32);
            for (k, (v, _)) in l.segs.iter().enumerate() { let long = v.length() * scale; if far + long > 0.10 { most = k as f32 + (0.10 - far) / long; break } far += long; }
            (left(l) * most).max(bound)
        } else { n as f32 };
        for (k, (v, step)) in l.segs.iter().enumerate() {
            if k as f32 >= keep { break }
            let f = (if *step == last { part } else { 1.0 }) * (keep - k as f32).min(1.0);
            // The straight shoots of its youth get crooked as the wood thickens and bears.
            let bent = *v + dir(l.id, *step, 60) * v.length() * [0.10, 0.30, 0.40, 0.30][l.order.min(3) as usize] * if l.order == 1 { smoothstep(0.0, 4.0, k as f32) } else { 1.0 } * gnarl * smoothstep(0.2, 0.5, age);
            // Its first metre has a kink of its own, to one side and back.
            let aside = v.cross(Vec3::Y).normalize_or_zero() * if l.id & 4 == 0 { 1.0 } else { -1.0 };
            let first = if l.order == 1 && i != next && k < 3 { (aside * [0.24, -0.42, 0.28][k] + Vec3::Y * [0.10, -0.08, 0.04][k]) * v.length() * smoothstep(0.2, 0.5, age) * lerp(0.6, 1.2, own(l.id, 0, 71)) } else { Vec3::ZERO };
            let bent = bent + first;
            let v = &(bent.normalize_or_zero() * v.length());
            let flat = Vec3::new(v.x, 0.0, v.z);
            let turn = sink[i] * (1.0 - 0.9 * (k as f32 / n as f32).powi(2));
            let (s, c) = (-turn).sin_cos();
            let v = if flat.length() > 1e-4 { let o = flat.normalize(); let (x, y) = (flat.length(), v.y); o * (x * c - y * s) + Vec3::Y * (x * s + y * c) } else { *v } * f * scale;
            // A kink never leads a big limb back to its stem.
            let v = if l.order > 0 && l.order < 3 && i != next {
                let q = nodes[here].p;
                let axis = nodes.iter().take_while(|n| n.limb == 0).min_by(|a, b| (a.p.y - q.y).abs().total_cmp(&(b.p.y - q.y).abs())).map_or(Vec3::ZERO, |n| n.p);
                let away = ((q - axis) * Vec3::new(1.0, 0.0, 1.0)).normalize_or_zero();
                v - away * v.dot(away).min(0.0)
            } else { v };
            // Thin wood is short and nearly straight, so it needs fewer pieces.
            if v.length() < 1e-3 { at[i].push(here); continue }
            let pieces = (v.length() / [0.03, 0.036, 0.07, 0.10][l.order.min(3) as usize]).ceil().max(1.0) as usize;
            let start = nodes[here].p;
            for j in 1..=pieces { nodes.push(Wood { p: start + v * (j as f32 / pieces as f32), up: here, limb: i, dead: if l.died.is_some() && k as f32 >= bound { 0.10 + 0.08 * l.vigour } else { 0.0 } }); here = nodes.len() - 1 }
            at[i].push(here);
        }
    }
    // The stem goes on in the limb it handed over to, as far as that goes up. The bend between them is soft.
    let mut path: Vec<usize> = (0..nodes.len()).take_while(|&i| nodes[i].limb == 0).collect();
    let given = smoothstep(lost as f32 + 2.0, lost as f32 + 9.0, t_end * STEPS as f32);
    if next > 0 && given > 0.0 && let Some(first) = nodes.iter().position(|n| n.limb == next) {
        path.truncate(nodes[first].up + 1);
        path.extend((first..nodes.len()).take_while(|&i| nodes[i].limb == next && nodes[i].dead == 0.0));
        let old: Vec<Vec3> = path.iter().map(|i| nodes[*i].p).collect();
        let mut soft = old.clone();
        for _ in 0..40 { let was = soft.clone(); for i in 1..soft.len() - 1 { soft[i] = was[i] * 0.5 + (was[i - 1] + was[i + 1]) * 0.25 } }
        let mut moved = vec![Vec3::ZERO; nodes.len()];
        let mut on = vec![false; nodes.len()];
        for (k, i) in path.iter().enumerate() { moved[*i] = (soft[k] - old[k]) * given; on[*i] = true }
        for i in 1..nodes.len() { if !on[i] { moved[i] = moved[nodes[i].up] } }
        for (n, m) in nodes.iter_mut().zip(moved) { n.p += m }
    }
    // As high and as wide as asked, whatever died at the top.
    let top = nodes.iter().map(|n| n.p.y).fold(0.0, f32::max);
    let scale = Vec3::new(p.spread / broad(age), 1.0, p.spread / broad(age)) * p.height / top;
    let end = (1..path.len()).find(|&k| { let v = nodes[path[k]].p - nodes[path[k - 1]].p; v.y < v.length() * 0.35 || nodes[path[k]].p.y > top * 0.86 }).unwrap_or(path.len()).max(3).min(path.len());
    path.truncate(end);
    let mut on = vec![false; nodes.len()];
    path.iter().for_each(|i| on[*i] = true);
    let mut order = path.clone();
    let rest: Vec<usize> = (0..nodes.len()).filter(|i| !on[*i]).collect();
    // The first node after the stem grows from another place than its end, which tells where the stem stops.
    let other = rest.iter().position(|i| nodes[*i].up != path[end - 1] && on[nodes[*i].up]);
    if let Some(k) = other { order.push(rest[k]) }
    order.extend(rest.iter().enumerate().filter(|(k, _)| Some(*k) != other).map(|(_, i)| *i));
    let mut to = vec![0; nodes.len()];
    for (k, i) in order.iter().enumerate() { to[*i] = k }
    let thick = p.height * p.girth * 0.5 / (p.height * 0.00055).max(0.0035);
    let mut last = vec![true; nodes.len()];
    for n in &nodes[1..] { last[n.up] = false }
    let mut out: Vec<Node> = order.iter().map(|&i| { let n = &nodes[i]; Node { p: n.p * scale, up: if i == 0 { usize::MAX } else { to[n.up] }, r: 0.0, torn: n.dead > 0.0 && last[i], dead: n.dead * thick } }).collect();
    if full > 0.0 {
        let kept = clouds(&mut out, path.len(), p, age, full);
        order = kept.into_iter().map(|k| order[k]).collect();
    }
    // Old limbs grow short leafy shoots on their inner parts, well up in the crown and away from the stem.
    let trunk: Vec<Vec3> = out[..path.len()].iter().map(|n| n.p).collect();
    let inner: Vec<bool> = order.iter().enumerate().map(|(k, &i)| nodes[i].limb > 0 && limbs[nodes[i].limb].order <= 2 && out[k].p.y > p.height * 0.34 && off_axis(&trunk, out[k].p) > p.height * 0.12).collect();
    shoots(&mut out, &|i| inner.get(i).copied().unwrap_or(false), p.height, &mut Rng::new((p.seed as u64) << 32 ^ 0x51c0));
    out
}
/// Leaves stand in masses, each a heap of small clouds, over the inside of one broad uneven dome. Each cloud hangs on the nearest wood that lies further in. Three windows between them show the limbs.
/// Returns which of the old nodes stay: twigs that grew out of the dome are cut back.
fn clouds(nodes: &mut Vec<Node>, stem: usize, p: &TreeParams, age: f32, full: f32) -> Vec<usize> {
    let h = p.height;
    let step = h * 0.028;
    let rng = &mut Rng::new(p.seed as u64 ^ 0x7ee5);
    let wide = Vec2::new(rng.range(0.88, 1.08), rng.range(0.88, 1.08)) * h * p.spread * 0.5;
    let tilt = rng.disc() * 0.20;
    rng.f();
    // An egg on a clear stem in middle age, an old one sinks towards the ground.
    let down = smoothstep(0.4, 0.95, age);
    let middle = Vec3::new(tilt.x * 0.44, lerp(0.54, 0.45, down), tilt.y * 0.44) * h;
    let lumps = [rng.f() * 6.28, rng.f() * 6.28, rng.f() * 6.28];
    let peak = { let a = rng.f() * 6.28; Vec2::new(a.cos(), a.sin()) * rng.range(0.12, 0.38) };
    let hang = if rng.chance(0.4) { 0.32 } else { 0.265 } * lerp(0.92, 1.0, down);
    let dome = |d: Vec3| {
        let a = d.z.atan2(d.x);
        let crest = 0.84 + 0.22 * (-(Vec2::new(d.x, d.z) - peak).length_squared() / 0.40).exp();
        // In middle age some limbs are ahead of the others.
        let hill = 1.0 + (0.095 * (2.0 * a + lumps[0]).sin() + 0.085 * (3.0 * a + lumps[1] + 2.0 * d.y).sin() + 0.055 * (5.0 * a + lumps[2] - 4.0 * d.y).sin()) * lerp(1.6, 1.0, down);
        let square = (d.x.hypot(d.z).powf(2.2) + d.y.abs().powf(2.2)).powf(-1.0 / 2.2);
        let up = (h - middle.y) * 0.89;
        let q = d * square * Vec3::new(wide.x, if d.y > 0.0 { up * crest } else { h * hang }, wide.y) * hill;
        q.with_y(q.y.min(up * 1.02))
    };
    // A window opens over the inner part of a big limb, where one sees it from the side.
    let turn = rng.f() * TAU;
    let many = 3;
    let windows: Vec<Vec3> = (0..many).map(|k| { let (a, y) = (turn + k as f32 * TAU / many as f32 + rng.normal() * 0.3, rng.range(-0.30, 0.20)); Vec3::new(a.cos(), y, a.sin()).normalize() }).collect();
    let open = |d: Vec3| windows.iter().any(|w| w.dot(d) > 0.94);
    let flat = Vec3::new(1.0, 1.0 / 0.74, 1.0);
    let floor = lerp(2.4 / 9.5, 0.13, down) * h;
    // What stands out of the leaves is cut back, from its end to the first wood inside. The stem stays, and dead stumps low in the crown.
    let edge = lerp(1.6, 0.86, full);
    let mut keep = vec![false; nodes.len()];
    for i in (0..nodes.len()).rev() {
        let q = nodes[i].p - middle;
        let inside = q.length() < dome(q.normalize_or(Vec3::Y)).length() * edge && nodes[i].p.y > floor * full;
        if i <= stem || if nodes[i].dead > 0.0 { nodes[i].p.y < h * 0.45 } else { inside } { keep[i] = true }
        if keep[i] && i > 0 { keep[nodes[i].up] = true }
    }
    let kept: Vec<usize> = (0..nodes.len()).filter(|&i| keep[i]).collect();
    let mut to = vec![0; nodes.len()];
    for (k, i) in kept.iter().enumerate() { to[*i] = k }
    let mut i = 0;
    nodes.retain(|_| { i += 1; keep[i - 1] });
    for n in &mut nodes[1..] { n.up = to[n.up] }
    let mut masses: Vec<(Vec3, Vec3, f32)> = vec![];
    for _ in 0..4000 {
        let (d, big) = (rng.dir(), h * rng.range(0.100, 0.165));
        let rim = dome(d);
        if d.y < -0.12 && d.x.hypot(d.z) < 0.75 || open(d) { continue }
        let c = middle + rim * (1.0 - 0.85 * big / rim.length()).max(0.2);
        if masses.iter().all(|(o, _, s)| ((*o - c) * flat).length() > (big + s) * 0.98) { masses.push((c, d, big)) }
    }
    let mut clouds: Vec<(Vec3, f32)> = vec![];
    if masses.is_empty() { return kept }
    for _ in 0..9000 {
        if clouds.len() >= 152 { break }
        let (c, out, big) = masses[rng.int(masses.len())];
        let (q, r) = (rng.dir(), h * rng.range(0.030, 0.056));
        if q.dot(out + Vec3::Y * 0.5) < -0.25 { continue }
        let c = c + q / flat * (big * rng.range(0.80, 1.14) - r * 0.6);
        if c.y < floor { continue }
        if clouds.iter().all(|(o, s)| ((*o - c) * flat).length() > (r + s) * 0.70) { clouds.push((c, r)) }
    }
    let mut deep = 0;
    for _ in 0..3000 {
        if deep >= 40 { break }
        let (d, r) = (rng.dir(), h * rng.range(0.050, 0.075));
        if d.y < -0.25 || open(d) { continue }
        let c = middle + dome(d) * rng.range(0.50, 0.74);
        if clouds.iter().all(|(o, s)| ((*o - c) * flat).length() > (r + s) * 0.85) { clouds.push((c, r)); deep += 1 }
    }
    clouds.retain(|c| unit(hash_u32((c.0.x * 977.0 / h) as i32 as u32 ^ ((c.0.z * 613.0 / h) as i32 as u32) << 12)) < full);
    clouds.sort_by(|a, b| (a.0 - middle).length().total_cmp(&(b.0 - middle).length()));
    let mut forks = vec![0u32; nodes.len()];
    let trunk: Vec<Vec3> = nodes[..stem].iter().map(|n| n.p).collect();
    for (c, r) in clouds {
        let foot = c - Vec3::Y * r * 0.35;
        let deep = foot.distance(middle);
        let ahead = |i: usize| (nodes[i].p - nodes[nodes[i].up].p).normalize_or(Vec3::Y);
        let near = off_axis(&trunk, foot);
        let cost = |i: usize| {
            let (way, far) = (foot - nodes[i].p, nodes[i].p.distance(foot));
            // The end of the stem carries leaves too, or it would stand there like a post.
            let back = if i + 3 >= stem && i < stem { -h * 0.04 } else if i < stem { h * 0.05 } else { (off_axis(&trunk, nodes[i].p) - near - h * 0.03).max(0.0) * 8.0 };
            far * (1.0 + 3.0 * (0.75 - ahead(i).dot(way.normalize_or(Vec3::Y))).max(0.0)) + 1.2 * (nodes[i].p.distance(middle) - deep + r).max(0.0) + h * 0.05 * forks[i] as f32 + back
        };
        let Some(at) = (1..nodes.len()).filter(|&i| nodes[i].p.y > h * 0.15 && nodes[i].dead == 0.0).min_by(|a, b| cost(*a).total_cmp(&cost(*b))) else { continue };
        forks[at] += 1;
        let path = crooked(nodes, at, foot, step, rng);
        forks.resize(nodes.len(), 0);
        let mut live: Vec<usize> = path.into_iter().rev().take(3).collect();
        if live.is_empty() { live.push(at) }
        let mut air = vec![];
        for _ in 0..(70.0 * (r / (h * 0.1)).powi(2)).max(7.0) as u32 {
            let q = rng.dir() * rng.range(0.70, 1.0);
            if q.y > -0.20 { air.push(c + q * r / flat) }
        }
        fill(nodes, live, air, h * 0.022, h * 0.07, 0.10, p.gnarl, rng);
        forks.resize(nodes.len(), 3);
    }
    kept
}
