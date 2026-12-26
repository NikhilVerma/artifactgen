//! Makes a usable body out of an old game mesh: open undersides, split edges, parts that run through each other.
use crate::skin::nets;
use glam::Vec3;
use std::collections::HashMap;

/// Joins corners that lie in the same spot and drops triangles without area.
fn weld(pos: &[Vec3], idx: &[u32]) -> (Vec<Vec3>, Vec<u32>) {
    // Corners that no triangle uses must not count for the size.
    let used: Vec<u32> = { let mut u = idx.to_vec(); u.sort_unstable(); u.dedup(); u };
    let (lo, hi) = used.iter().map(|i| pos[*i as usize]).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)));
    let q = 1.0 / ((hi - lo).max_element() * 2e-5).max(1e-9);
    let (mut out, mut seen) = (vec![], HashMap::new());
    let name: HashMap<u32, u32> = used.iter().map(|i| (*i, pos[*i as usize])).map(|(i, p)| (i, *seen.entry(((p - lo) * q).round().as_ivec3()).or_insert_with(|| { out.push(p); out.len() as u32 - 1 }))).collect();
    let mut done = std::collections::HashSet::new();
    let idx = idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| name[&t[k]])).filter(|t| t[0] != t[1] && t[1] != t[2] && t[0] != t[2]).filter(|t| {
        // The same triangle twice, or front and back of one sheet, holds no space.
        let mut k = *t;
        k.sort_unstable();
        done.insert(k)
    }).flatten().collect();
    (out, idx)
}
/// Sides that only one triangle uses, in the direction that triangle walks them.
fn rim(idx: &[u32]) -> Vec<(u32, u32)> {
    let mut n: HashMap<(u32, u32), i32> = HashMap::new();
    let sides = || idx.chunks_exact(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]);
    sides().for_each(|(a, b)| *n.entry((a.min(b), a.max(b))).or_default() += 1);
    sides().filter(|(a, b)| n[&(*a.min(b), *a.max(b))] == 1).collect()
}
/// Walks each open rim once round and spans it with a fan.
fn cap(pos: &mut Vec<Vec3>, idx: &mut Vec<u32>) {
    let mut next: HashMap<u32, Vec<u32>> = HashMap::new();
    let open = rim(idx);
    open.iter().for_each(|(a, b)| next.entry(*a).or_default().push(*b));
    for (from, _) in open {
        let mut line = vec![from];
        let mut at = from;
        while let Some(b) = next.get_mut(&at).and_then(|v| v.pop()) {
            if b == from {
                break;
            }
            line.push(b);
            at = b;
        }
        if line.len() < 3 {
            continue;
        }
        let mid = pos.len() as u32;
        pos.push(line.iter().map(|i| pos[*i as usize]).sum::<Vec3>() / line.len() as f32);
        for k in 0..line.len() {
            idx.extend([line[(k + 1) % line.len()], line[k], mid]);
        }
    }
}
/// Do two loose parts share any space?
fn crossed(pos: &[Vec3], idx: &[u32]) -> bool {
    let mut up: Vec<u32> = (0..pos.len() as u32).collect();
    fn root(up: &mut [u32], mut a: u32) -> u32 {
        while up[a as usize] != a {
            up[a as usize] = up[up[a as usize] as usize];
            a = up[a as usize];
        }
        a
    }
    for t in idx.chunks_exact(3) {
        let a = root(&mut up, t[0]);
        for k in &t[1..] {
            let b = root(&mut up, *k);
            up[b as usize] = a;
        }
    }
    let mut boxes: HashMap<u32, (Vec3, Vec3)> = HashMap::new();
    for i in idx {
        let b = boxes.entry(root(&mut up, *i)).or_insert((Vec3::MAX, Vec3::MIN));
        *b = (b.0.min(pos[*i as usize]), b.1.max(pos[*i as usize]));
    }
    let b: Vec<_> = boxes.into_values().collect();
    (0..b.len()).any(|i| (0..i).any(|j| b[i].0.cmplt(b[j].1).all() && b[j].0.cmplt(b[i].1).all()))
}
/// How often the surface wraps round a point: near 1 inside, near 0 outside, even when the surface has holes.
fn wraps(tris: &[[Vec3; 3]], p: Vec3) -> f32 {
    tris.iter().map(|t| {
        let [a, b, c] = t.map(|v| v - p);
        let (la, lb, lc) = (a.length(), b.length(), c.length());
        2.0 * a.dot(b.cross(c)).atan2(la * lb * lc + a.dot(b) * lc + b.dot(c) * la + c.dot(a) * lb)
    }).sum::<f32>() / (4.0 * std::f32::consts::PI)
}
/// The same shape, sealed. A sound mesh comes back as it was.
pub fn seal(pos: &[Vec3], idx: &[u32]) -> (Vec<Vec3>, Vec<u32>) {
    let (mut p, mut i) = weld(pos, idx);
    cap(&mut p, &mut i);
    let sound = |i: &[u32]| {
        let mut n: HashMap<(u32, u32), i32> = HashMap::new();
        i.chunks_exact(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).for_each(|e| *n.entry(e).or_default() += 1);
        n.iter().all(|((a, b), k)| *k == 1 && n.get(&(*b, *a)) == Some(&1))
    };
    if sound(&i) && !crossed(&p, &i) {
        return (p, i);
    }
    // Build it again from the space it wraps. Its edges round by about a hundredth of its size.
    let (lo, hi) = p.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
    let tris: Vec<[Vec3; 3]> = i.chunks_exact(3).map(|t| [0, 1, 2].map(|k| p[t[k] as usize])).collect();
    let turned = tris.iter().map(|v| (v[0] - lo).dot((v[1] - lo).cross(v[2] - lo))).sum::<f32>() < 0.0;
    let most = if tris.len() > 3000 { 48.0 } else { 80.0 };
    let cell = (hi - lo).max_element() / most;
    let near = |q: Vec3| tris.iter().map(|t| away(t, q)).fold(f32::MAX, f32::min).sqrt();
    // Closest to a surface, the sign alone would round to whole cells, so real distance goes in too.
    let f = |q: Vec3| { let w = wraps(&tris, q) * if turned { -1.0 } else { 1.0 }; near(q).min(cell * 2.0) * if w > 0.5 { -1.0 } else { 1.0 } };
    let (p, i) = nets(lo, hi, cell, &f);
    if i.is_empty() { (pos.to_vec(), idx.to_vec()) } else { (p, i) }
}
fn away(t: &[Vec3; 3], p: Vec3) -> f32 {
    let n = (t[1] - t[0]).cross(t[2] - t[0]);
    let inside = (0..3).all(|k| (t[(k + 1) % 3] - t[k]).cross(p - t[k]).dot(n) >= 0.0);
    if inside && n != Vec3::ZERO {
        return (p - t[0]).dot(n).powi(2) / n.length_squared();
    }
    (0..3).map(|k| { let (a, b) = (t[k], t[(k + 1) % 3]); let s = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-20)).clamp(0.0, 1.0); p.distance_squared(a.lerp(b, s)) }).fold(f32::MAX, f32::min)
}
