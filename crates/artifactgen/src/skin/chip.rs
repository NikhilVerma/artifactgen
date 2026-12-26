//! Broken stone: a block with flat breaks and sharp edges. Cut exactly, so a chip costs a few dozen triangles.
use crate::util::*;
use glam::Vec3;
use std::collections::HashMap;

/// What is left of a box after each plane (direction, distance) took what lies beyond it. Sealed, or empty if nothing is left.
fn cut(half: Vec3, planes: &[(Vec3, f32)]) -> (Vec<Vec3>, Vec<u32>) {
    let mut pos: Vec<Vec3> = (0..8).map(|i| half * Vec3::new((i & 1) as f32 * 2.0 - 1.0, (i >> 1 & 1) as f32 * 2.0 - 1.0, (i >> 2) as f32 * 2.0 - 1.0)).collect();
    let mut faces: Vec<Vec<u32>> = vec![vec![0, 2, 3, 1], vec![4, 5, 7, 6], vec![0, 1, 5, 4], vec![2, 6, 7, 3], vec![0, 4, 6, 2], vec![1, 3, 7, 5]];
    for (n, o) in planes {
        let out: Vec<bool> = pos.iter().map(|p| p.dot(*n) > *o).collect();
        // Both faces along an edge share the new corner, so nothing opens.
        let mut made: HashMap<(u32, u32), u32> = HashMap::new();
        let mut next: HashMap<u32, u32> = HashMap::new();
        let mut kept = vec![];
        for f in &faces {
            let mut g = vec![];
            let (mut leave, mut enter) = (None, None);
            for (k, &a) in f.iter().enumerate() {
                let b = f[(k + 1) % f.len()];
                if !out[a as usize] { g.push(a) }
                if out[a as usize] == out[b as usize] { continue }
                let key = (a.min(b), a.max(b));
                let c = *made.entry(key).or_insert_with(|| {
                    let (p, q) = (pos[key.0 as usize], pos[key.1 as usize]);
                    pos.push(p.lerp(q, ((o - p.dot(*n)) / (q - p).dot(*n)).clamp(0.0, 1.0)));
                    pos.len() as u32 - 1
                });
                g.push(c);
                if out[b as usize] { leave = Some(c) } else { enter = Some(c) }
            }
            // The lid runs the other way round.
            if let (Some(l), Some(e)) = (leave, enter) { next.insert(e, l); }
            if g.len() > 2 { kept.push(g) }
        }
        if let Some(&first) = next.keys().min() {
            let mut lid = vec![first];
            while let Some(&k) = next.get(lid.last().unwrap()) && k != first && lid.len() <= next.len() { lid.push(k) }
            if lid.len() > 2 { kept.push(lid) }
        }
        faces = kept;
    }
    let mut name = vec![u32::MAX; pos.len()];
    let (mut p, mut t) = (vec![], vec![]);
    for f in &faces {
        let f: Vec<u32> = f.iter().map(|i| { let k = &mut name[*i as usize]; if *k == u32::MAX { *k = p.len() as u32; p.push(pos[*i as usize]) } *k }).collect();
        for k in 1..f.len() - 1 { t.extend([f[0], f[k], f[k + 1]]) }
    }
    (p, t)
}
/// One chip that fills about `half` to each side.
pub(super) fn chip(half: Vec3, r: &mut Rng) -> (Vec<Vec3>, Vec<u32>) {
    // Six faces, none square to another, then the corners that snapped.
    let mut planes: Vec<(Vec3, f32)> = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z].into_iter().map(|n| ((n + r.dir() * r.range(0.1, 0.45)).normalize(), r.range(0.62, 1.0))).collect();
    planes.extend((0..1 + r.int(4)).map(|_| (r.dir(), r.range(0.55, 0.95))));
    let (pos, _) = cut(Vec3::splat(1.3), &planes);
    // Its edges and corners are nicked all round, a large one more often.
    let nicks: Vec<(Vec3, f32)> = (0..3 + (half.x * 130.0) as usize).map(|_| {
        let n = r.dir();
        (n, pos.iter().map(|p| p.dot(n)).fold(f32::MIN, f32::max) - r.range(0.02, 0.16))
    }).collect();
    planes.extend(nicks);
    let (pos, idx) = cut(Vec3::splat(1.3), &planes);
    (pos.into_iter().map(|p| p * half).collect(), idx)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn chips_are_sealed_and_face_out() {
        let mut r = Rng::new(3);
        for _ in 0..500 {
            let (p, t) = chip(Vec3::new(0.05, 0.03, 0.04), &mut r);
            let mut e: Vec<(u32, u32)> = t.chunks(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).collect();
            e.sort_unstable();
            assert!(t.len() >= 12 && e.windows(2).all(|w| w[0] != w[1]) && e.iter().all(|(a, b)| e.binary_search(&(*b, *a)).is_ok()));
            let volume: f32 = t.chunks(3).map(|t| p[t[0] as usize].dot(p[t[1] as usize].cross(p[t[2] as usize]))).sum();
            assert!(volume > 0.0);
        }
    }
}
