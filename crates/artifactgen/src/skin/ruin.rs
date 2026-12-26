//! How a wall comes down. A wall is two skins of laid stones with a packed core between them. Weather and shaking loosen the
//! stone that is held worst, then everything that rested on it follows. The outline is whatever is left standing.
use super::{space::Space, stuff::*};
use crate::util::*;
use glam::Vec3;
use rayon::prelude::*;
use std::collections::HashMap;

/// Who owns a place in the wall: the name of the stone, metres to its nearest joint, and whether it belongs to the core.
#[derive(Clone, Copy)]
pub(super) struct Owner {
    pub name: u32,
    pub d: f32,
    pub core: bool,
}
/// The stones of one wall, before anything falls.
pub(super) struct Laid<'a> {
    pub size: Vec3,
    /// Length and height of a common stone.
    pub block: glam::Vec2,
    pub mortar: f32,
    /// The stone of a face at this place. None where the wall has an opening.
    pub face: &'a (dyn Fn(&Space, Vec3) -> Option<Block> + Sync),
}
impl Laid<'_> {
    /// Size of the stones in the core.
    fn pack(&self) -> Vec3 {
        let s = (self.block.y * 0.8).clamp(0.09, 0.17).min(self.size.z * 0.4);
        Vec3::new(s * 1.35, s * 0.85, s * 1.2)
    }
    pub fn owner(&self, s: &Space, p: Vec3) -> Option<Owner> {
        let half = self.size.z * 0.5;
        // Just inside the outline, where every place belongs to a stone of the face.
        let rim = |v: f32, len: f32| { let e = len.min(0.008) * 0.5; v.clamp(e, len - e) };
        let q = Vec3::new(rim(p.x, self.size.x), rim(p.y, self.size.y), if p.z >= 0.0 { half } else { -half });
        let b = (self.face)(s, q)?;
        // Some stones reach far into the wall and tie it together.
        let r = unit(hash_u32(b.id ^ 0x71e5));
        let deep = (self.block.y * lerp(0.55, 1.1, r)).min(self.size.z * lerp(0.28, 0.42, r));
        let into = p.z.abs() - (half - deep);
        if into >= 0.0 {
            return Some(Owner { name: b.id | 1, d: b.d.min(into).max(0.0), core: false });
        }
        let c = self.pack();
        let (gap, id, _) = s.cells(p, c, 0xc03e);
        Some(Owner { name: id & !1, d: (gap * c.min_element()).min(-into).max(0.0), core: true })
    }
}
#[derive(Clone, Default)]
struct Stone {
    /// Middle, and how many cells it fills.
    mid: Vec3,
    cells: f32,
    lo: Vec3,
    hi: Vec3,
    core: bool,
    /// Rests on the ground.
    ground: bool,
    /// Neighbours: which one, and how many cell sides touch, for each of -x +x -y +y -z +z.
    near: Vec<(u32, [f32; 6])>,
    /// Cell sides that look out of the wall at the end or the top, and all its sides.
    out: f32,
    sides: f32,
}
/// A stone that came down: where it sat, and its size.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Loose {
    pub mid: Vec3,
    pub size: Vec3,
    pub core: bool,
}
pub(super) struct Ruin {
    lo: Vec3,
    cell: f32,
    n: [usize; 3],
    /// Metres to the edge of what stands. Below zero inside.
    dist: Vec<f32>,
    pub loose: Vec<Loose>,
}
impl Ruin {
    pub fn fall(w: &Laid, s: &Space, broken: f32, seed: u32) -> Ruin {
        let cell = (w.block.y * 0.22).clamp(0.012, 0.03).max((w.size.x * w.size.y * w.size.z / 1.2e6).cbrt());
        let n = [w.size.x, w.size.y, w.size.z].map(|v| (v / cell).ceil().max(2.0) as usize);
        let cells = n[0] * n[1] * n[2];
        let at = |i: usize| Vec3::new(((i % n[0]) as f32 + 0.5) * cell, ((i / n[0] % n[1]) as f32 + 0.5) * cell, ((i / (n[0] * n[1])) as f32 + 0.5 - n[2] as f32 * 0.5) * cell);
        let own: Vec<Option<Owner>> = (0..cells).into_par_iter().map(|i| w.owner(s, at(i))).collect();
        // Name the stones in the order they appear, so the result never depends on a hash map.
        let mut index = HashMap::new();
        let mut stones: Vec<Stone> = vec![];
        let id: Vec<u32> = own.iter().enumerate().map(|(i, o)| {
            let Some(o) = o else { return u32::MAX };
            let k = *index.entry(o.name).or_insert_with(|| { stones.push(Stone { lo: Vec3::MAX, hi: Vec3::MIN, core: o.core, ..Default::default() }); stones.len() as u32 - 1 });
            let (t, p) = (&mut stones[k as usize], at(i));
            (t.mid, t.cells, t.lo, t.hi) = (t.mid + p, t.cells + 1.0, t.lo.min(p), t.hi.max(p));
            k
        }).collect();
        for t in &mut stones { t.mid /= t.cells }
        let step = [1, n[0], n[0] * n[1]];
        for (i, &a) in id.iter().enumerate() {
            if a == u32::MAX { continue }
            let c = [i % n[0], i / n[0] % n[1], i / (n[0] * n[1])];
            for ax in 0..3 {
                for up in 0..2 {
                    let edge = if up == 1 { c[ax] + 1 == n[ax] } else { c[ax] == 0 };
                    let b = if edge { u32::MAX } else { id[if up == 1 { i + step[ax] } else { i - step[ax] }] };
                    if b == a { continue }
                    let t = &mut stones[a as usize];
                    t.sides += 1.0;
                    if b != u32::MAX {
                        let k = t.near.iter().position(|q| q.0 == b).unwrap_or_else(|| { t.near.push((b, [0.0; 6])); t.near.len() - 1 });
                        t.near[k].1[ax * 2 + up] += 1.0;
                    } else if edge && ax == 1 && up == 0 {
                        t.ground = true;
                    } else if ax == 1 || (ax == 0 && up == 1) {
                        // The far end and the top take the weather. The near end goes on into the next wall.
                        t.out += 1.0;
                    }
                }
            }
        }
        let mut up = vec![true; stones.len()];
        let goal = 0.62 * broken.clamp(0.0, 1.0) * stones.iter().map(|t| t.cells).sum::<f32>();
        // Heights from the top down, to add up what presses on each stone.
        let mut order: Vec<usize> = (0..stones.len()).collect();
        order.sort_by(|a, b| stones[*b].mid.y.total_cmp(&stones[*a].mid.y).then(a.cmp(b)));
        // Good mortar in one place, washed-out mortar in the next. Neighbours share their luck.
        let bond: Vec<f32> = stones.iter().enumerate().map(|(i, t)| {
            let own = unit(hash3(i as i32, 0, 0, seed ^ 0xb0d));
            let luck = s.noise(t.mid, w.size.y * 0.25, 97);
            (1.3 * (own - 0.5) + 3.5 * luck + 2.0 * s.noise(t.mid, w.block.x * 0.9, 100)).exp() * if t.core { 0.75 } else { 1.0 }
        }).collect();
        let reach = w.size.x * lerp(0.03, 0.135, broken);
        let mut gone = 0.0;
        // Every round takes at least one stone, so this ends.
        loop {
            // What rests on each stone: how high it is piled, how much it weighs, and where that weight pulls.
            let (mut load, mut pull) = (vec![0f32; stones.len()], vec![(0f32, 0f32); stones.len()]);
            for &i in &order {
                if !up[i] { continue }
                let t = &stones[i];
                load[i] = t.near.iter().filter(|q| up[q.0 as usize] && q.1[3] > 0.0).map(|q| load[q.0 as usize] + (stones[q.0 as usize].hi.y - t.hi.y).max(0.0)).fold(0.0, f32::max);
                pull[i] = (pull[i].0 + t.cells, pull[i].1 + t.cells * t.mid.x);
                let bed = t.near.iter().filter(|q| up[q.0 as usize]).map(|q| q.1[2]).sum::<f32>();
                for q in t.near.iter().filter(|q| up[q.0 as usize] && q.1[2] > 0.0) {
                    let (u, share) = (&stones[q.0 as usize], pull[i].0 * q.1[2] / bed);
                    let x = (u.lo.x.max(t.lo.x) + u.hi.x.min(t.hi.x)) * 0.5;
                    let d = &mut pull[q.0 as usize];
                    *d = (d.0 + share, d.1 + share * x);
                }
            }
            let holds = |up: &[bool], k: usize| holds(&stones, up, k, pull[k].1 / pull[k].0.max(1e-6), w.mortar, seed);
            let tips: Vec<usize> = (0..stones.len()).filter(|k| up[*k] && !holds(&up, *k)).collect();
            if tips.is_empty() && gone >= goal { break }
            let mut worst: Vec<(f32, usize)> = (0..stones.len()).into_par_iter().filter(|i| up[*i]).map(|i| {
                let t = &stones[i];
                let bare = t.out + t.near.iter().filter(|q| !up[q.0 as usize]).map(|q| q.1.iter().sum::<f32>()).sum::<f32>();
                // The shaking comes from the far end and fades. Weight holds a stone in its bed.
                // What fell before lies against the lowest courses and shelters them, so a low stump stays.
                let end = w.size.x - t.mid.x;
                // Rain and frost get in from above, where no stone covers the next one, and reach a course or two down. The near end stays whole,
                // so the next piece of wall fits.
                let frost = 0.15 * (-(w.size.y - t.mid.y) / (0.09 * w.size.y) - end / w.size.x).exp() * smoothstep(0.02, 0.2, t.mid.x / w.size.x);
                let shake = (-end / reach).exp() + frost;
                let hold = bond[i] * (0.25 + 0.3 * load[i] / w.size.y) * (1.0 + 30.0 * smoothstep(0.25, 0.11, t.mid.y / w.size.y + 0.10 * s.noise(t.mid, w.size.y * 0.5, 99)));
                ((bare / t.sides).min(0.25) * shake / hold, i)
            }).filter(|w| w.0 > 0.0).collect();
            if worst.is_empty() && tips.is_empty() { break }
            // One at a time, or a few at once in a wall of many thousand stones.
            let order = |a: &(f32, usize), b: &(f32, usize)| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1));
            if tips.is_empty() {
                let few = (1 + stones.len() / 4000).min(worst.len());
                worst.select_nth_unstable_by(few - 1, order);
                worst.truncate(few);
                worst.sort_by(order);
            } else {
                // First whatever can't keep its balance any more.
                worst = tips.into_iter().map(|k| (0.0, k)).collect();
            }
            let mut look: Vec<u32> = vec![];
            for (_, i) in worst {
                up[i] = false;
                gone += stones[i].cells;
                look.extend(stones[i].near.iter().map(|q| q.0));
            }
            while let Some(k) = look.pop() {
                let k = k as usize;
                if !up[k] || holds(&up, k) { continue }
                up[k] = false;
                gone += stones[k].cells;
                look.extend(stones[k].near.iter().map(|q| q.0));
            }
        }
        // Whatever has no way down to the ground came along.
        let mut safe = vec![false; stones.len()];
        let mut look: Vec<u32> = (0..stones.len() as u32).filter(|i| up[*i as usize] && stones[*i as usize].ground).collect();
        while let Some(k) = look.pop() {
            if std::mem::replace(&mut safe[k as usize], true) { continue }
            look.extend(stones[k as usize].near.iter().map(|q| q.0).filter(|q| up[*q as usize] && !safe[*q as usize]));
        }
        let stands = |i: usize| id[i] != u32::MAX && safe[id[i] as usize];
        // An opening is not a break, so it counts as neither.
        let (to_gone, to_kept) = (far(n, &|i| id[i] != u32::MAX && !stands(i)), far(n, &stands));
        let dist = (0..cells).map(|i| (if stands(i) { 0.5 - to_gone[i].sqrt() } else { to_kept[i].sqrt() - 0.5 }) * cell).collect();
        let loose = stones.iter().zip(&safe).filter(|t| !t.1).map(|(t, _)| Loose { mid: t.mid, size: t.hi - t.lo + cell, core: t.core }).collect();
        Ruin { lo: Vec3::new(0.0, 0.0, n[2] as f32 * -0.5 * cell), cell, n, dist, loose }
    }
    /// Metres to the edge of what stands, below zero inside. True to about half a cell.
    pub fn dist(&self, p: Vec3) -> f32 {
        let q = (p - self.lo) / self.cell - 0.5;
        // Never past the last pair of cells, however long the wall is.
        let i = q.max(Vec3::ZERO).as_uvec3().min(glam::UVec3::from(self.n.map(|n| n as u32 - 2)));
        let f = (q - i.as_vec3()).clamp(Vec3::ZERO, Vec3::ONE);
        let at = |x: u32, y: u32, z: u32| self.dist[((i.z + z) as usize * self.n[1] + (i.y + y) as usize) * self.n[0] + (i.x + x) as usize];
        let row = |y, z| lerp(at(0, y, z), at(1, y, z), f.x);
        lerp(lerp(row(0, 0), row(1, 0), f.y), lerp(row(0, 1), row(1, 1), f.y), f.z)
    }
    /// The nearest cell, for a sharp answer on which side of the break a place lies.
    pub fn stands(&self, p: Vec3) -> bool {
        let q = ((p - self.lo) / self.cell).max(Vec3::ZERO).as_uvec3();
        let c = [q.x, q.y, q.z].map(|v| v as usize);
        self.dist[(c[2].min(self.n[2] - 1) * self.n[1] + c[1].min(self.n[1] - 1)) * self.n[0] + c[0].min(self.n[0] - 1)] < 0.0
    }
}
/// Does the rest of the wall still carry this stone? `x` is where its own weight and all that rests on it pull.
fn holds(stones: &[Stone], up: &[bool], i: usize, x: f32, mortar: f32, seed: u32) -> bool {
    let t = &stones[i];
    if t.ground { return true }
    let on = |side: usize| t.near.iter().filter(|q| up[q.0 as usize]).map(|q| q.1[side]).sum::<f32>();
    let whole = |side: usize| t.near.iter().map(|q| q.1[side]).sum::<f32>().max(1.0);
    let under = on(2) / whole(2);
    let stuck = unit(hash3(i as i32, 1, 0, seed ^ 0x57c)) < mortar;
    // Where its bed ends against where the weight is.
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for q in t.near.iter().filter(|q| up[q.0 as usize] && q.1[2] > 0.0) {
        let b = &stones[q.0 as usize];
        (lo, hi) = (lo.min(b.lo.x.max(t.lo.x)), hi.max(b.hi.x.min(t.hi.x)));
    }
    // Mortar carries a little beyond that, and a thick stone more than a thin one.
    let size = t.hi - t.lo;
    let lean = if stuck || t.core { (0.2 * size.x).min(0.4 * size.y) } else { 0.0 };
    let level = x > lo - lean && x < hi + lean;
    if t.core {
        // Mortar binds the core into one lump. A stone in it hangs on while enough of it is still held.
        let held = t.near.iter().filter(|q| up[q.0 as usize]).map(|q| q.1.iter().sum::<f32>()).sum::<f32>() / t.sides;
        return (under > 0.3 && level) || (stuck && held > 0.5);
    }
    if under > 0.2 && level { return true }
    // Wedged from both sides, like a stone in an arch.
    on(0) > 0.0 && on(1) > 0.0 && (stuck || under > 0.0)
}
/// Squared cells to the nearest one that `is`, exact, one axis after the other (Felzenszwalb and Huttenlocher 2012).
fn far(n: [usize; 3], is: &(dyn Fn(usize) -> bool + Sync)) -> Vec<f32> {
    let mut v: Vec<f32> = (0..n[0] * n[1] * n[2]).map(|i| if is(i) { 0.0 } else { 1e9 }).collect();
    let step = [1, n[0], n[0] * n[1]];
    for ax in 0..3 {
        let m = n[ax];
        let (mut row, mut at, mut cut) = (vec![0f32; m], vec![0usize; m], vec![0f32; m + 1]);
        for start in 0..v.len() {
            if start / step[ax] % m != 0 { continue }
            for k in 0..m { row[k] = v[start + k * step[ax]] }
            let mut top = 0;
            at[0] = 0;
            (cut[0], cut[1]) = (f32::MIN, f32::MAX);
            for q in 1..m {
                let meet = |r: usize| ((row[q] - row[r]) + (q * q) as f32 - (r * r) as f32) / (2.0 * (q - r) as f32);
                let mut x = meet(at[top]);
                while top > 0 && x <= cut[top] { top -= 1; x = meet(at[top]) }
                top += 1;
                at[top] = q;
                (cut[top], cut[top + 1]) = (x, f32::MAX);
            }
            let mut k = 0;
            for q in 0..m {
                while cut[k + 1] < q as f32 { k += 1 }
                v[start + q * step[ax]] = (q as f32 - at[k] as f32).powi(2) + row[at[k]];
            }
        }
    }
    v
}
