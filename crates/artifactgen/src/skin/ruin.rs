//! How a wall comes down. A wall is two skins of laid stones with a packed core between them. Weather and shaking loosen the
//! stone that is held worst, then everything that rested on it follows. The outline is whatever is left standing.
use super::{space::Space, stuff::*};
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;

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
    pub block: Vec2,
    pub mortar: f32,
    /// Middle of the bend of an arch, and how far out its wedge stones reach.
    pub arch: Option<(Vec2, f32)>,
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
    /// Its underside: how many cells, and the sum of their places (x and z).
    bed: (f32, Vec2),
    /// For each neighbour in `near`, the part that lies on it: two corners and the sum of its places.
    seat: Vec<[Vec2; 3]>,
    /// The part that lies on the ground: how many cells, and the same three.
    floor: (f32, [Vec2; 3]),
    /// Where it sits in the ring of an arch, as an angle from the right.
    ring: Option<f32>,
    /// Cell sides that look out of the wall at the end or the top, and all its sides.
    out: f32,
    sides: f32,
}
/// The cells of the wall, each with the number of its stone.
struct Grid {
    n: [usize; 3],
    cell: f32,
    id: Vec<u32>,
}
impl Grid {
    fn at(&self, i: usize) -> Vec3 {
        let n = self.n;
        Vec3::new((i % n[0]) as f32 + 0.5, (i / n[0] % n[1]) as f32 + 0.5, (i / (n[0] * n[1])) as f32 + 0.5 - n[2] as f32 * 0.5) * self.cell
    }
    /// Adds the sides of one cell to the stone it belongs to.
    fn touch(&self, i: usize, t: &mut Stone) {
        let (n, cell, a) = (self.n, self.cell, self.id[i]);
        let step = [1, n[0], n[0] * n[1]];
        let c = [i % n[0], i / n[0] % n[1], i / (n[0] * n[1])];
        let p = self.at(i);
        let p = Vec2::new(p.x, p.z);
        let grow = |s: [Vec2; 3]| [s[0].min(p - cell * 0.5), s[1].max(p + cell * 0.5), s[2] + p];
        for ax in 0..3 {
            for up in 0..2 {
                let edge = if up == 1 { c[ax] + 1 == n[ax] } else { c[ax] == 0 };
                let b = if edge { u32::MAX } else { self.id[if up == 1 { i + step[ax] } else { i - step[ax] }] };
                if b == a { continue }
                t.sides += 1.0;
                let under = ax == 1 && up == 0;
                if under { t.bed = (t.bed.0 + 1.0, t.bed.1 + p) }
                if b != u32::MAX {
                    let k = t.near.iter().position(|q| q.0 == b).unwrap_or_else(|| { t.near.push((b, [0.0; 6])); t.seat.push(NOWHERE); t.near.len() - 1 });
                    t.near[k].1[ax * 2 + up] += 1.0;
                    if under { t.seat[k] = grow(t.seat[k]) }
                } else if edge && under {
                    t.ground = true;
                    t.floor = (t.floor.0 + 1.0, grow(t.floor.1));
                } else if ax == 1 || (ax == 0 && up == 1) {
                    // The far end and the top take the weather. The near end goes on into the next wall.
                    t.out += 1.0;
                }
            }
        }
    }
    /// The cells of stone `k`.
    fn cells(&self, t: &Stone, k: usize) -> Vec<usize> {
        let n = self.n;
        let mid = Vec3::Z * n[2] as f32 * 0.5;
        let a = (t.lo / self.cell + mid).round().max(Vec3::ZERO).as_uvec3();
        let b = (t.hi / self.cell + mid).round().as_uvec3();
        let (b, mut out) = ([b.x as usize, b.y as usize, b.z as usize], vec![]);
        for z in a.z as usize..b[2].min(n[2]) { for y in a.y as usize..b[1].min(n[1]) { for x in a.x as usize..b[0].min(n[0]) {
            let i = (z * n[1] + y) * n[0] + x;
            if self.id[i] == k as u32 { out.push(i) }
        } } }
        out
    }
    /// Measures a stone again after it or one beside it broke. `was` says what it was.
    fn stone(&self, cells: &[usize], was: &Stone) -> Stone {
        let mut t = Stone { lo: Vec3::MAX, hi: Vec3::MIN, floor: (0.0, NOWHERE), core: was.core, ring: was.ring, ..Default::default() };
        for &i in cells {
            let p = self.at(i);
            (t.mid, t.cells, t.lo, t.hi) = (t.mid + p, t.cells + 1.0, t.lo.min(p - self.cell * 0.5), t.hi.max(p + self.cell * 0.5));
            self.touch(i, &mut t);
        }
        t.mid /= t.cells.max(1.0);
        t
    }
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
    pub cell: f32,
    pub n: [usize; 3],
    /// Metres to the edge of what stands. Below zero inside.
    dist: Vec<f32>,
    pub loose: Vec<Loose>,
    /// For each cell the number of the stone that stands there, and whether it is core.
    #[cfg(test)]
    pub parts: Vec<Option<(u32, bool)>>,
}
impl Ruin {
    pub fn fall(w: &Laid, s: &Space, broken: f32, seed: u32) -> Ruin {
        let cell = (w.block.y * 0.22).clamp(0.012, 0.03).max((w.size.x * w.size.y * w.size.z / 2.4e6).cbrt());
        let n = [w.size.x, w.size.y, w.size.z].map(|v| (v / cell).ceil().max(2.0) as usize);
        let cells = n[0] * n[1] * n[2];
        let at = |i: usize| Vec3::new(((i % n[0]) as f32 + 0.5) * cell, ((i / n[0] % n[1]) as f32 + 0.5) * cell, ((i / (n[0] * n[1])) as f32 + 0.5 - n[2] as f32 * 0.5) * cell);
        let own: Vec<Option<Owner>> = (0..cells).into_par_iter().map(|i| w.owner(s, at(i))).collect();
        // A stone is one piece. Two that share a name by chance, far apart, must not fall together. Numbered in the order they appear.
        let mut stones: Vec<Stone> = vec![];
        let mut id = vec![u32::MAX; cells];
        let step = [1, n[0], n[0] * n[1]];
        let mut look = vec![];
        for first in 0..cells {
            let Some(o) = own[first] else { continue };
            if id[first] != u32::MAX { continue }
            let mut t = Stone { lo: Vec3::MAX, hi: Vec3::MIN, floor: (0.0, NOWHERE), core: o.core, ..Default::default() };
            id[first] = stones.len() as u32;
            look.push(first);
            while let Some(i) = look.pop() {
                let p = at(i);
                (t.mid, t.cells, t.lo, t.hi) = (t.mid + p, t.cells + 1.0, t.lo.min(p), t.hi.max(p));
                for ax in 0..3 {
                    let c = i / step[ax] % n[ax];
                    for j in [(c > 0).then(|| i - step[ax]), (c + 1 < n[ax]).then(|| i + step[ax])].into_iter().flatten() {
                        if id[j] == u32::MAX && own[j].is_some_and(|q| q.name == o.name) { id[j] = id[first]; look.push(j) }
                    }
                }
            }
            stones.push(t);
        }
        let mut g = Grid { n, cell, id };
        for t in &mut stones {
            t.mid /= t.cells;
            t.ring = w.arch.map(|a| (t.mid.truncate() - a.0, a.1)).filter(|(v, r)| v.y > 0.0 && v.length() < *r).map(|(v, _)| v.y.atan2(v.x));
        }
        for i in 0..cells { if g.id[i] != u32::MAX { g.touch(i, &mut stones[g.id[i] as usize]) } }
        let mut up = vec![true; stones.len()];
        let goal = 0.62 * broken.clamp(0.0, 1.0) * stones.iter().map(|t| t.cells).sum::<f32>();
        // Heights from the top down, to add up what presses on each stone.
        let mut order: Vec<usize> = (0..stones.len()).collect();
        order.sort_by(|a, b| stones[*b].mid.y.total_cmp(&stones[*a].mid.y).then(a.cmp(b)));
        // Good mortar in one place, washed-out mortar in the next. Neighbours share their luck.
        let mut bond: Vec<f32> = stones.iter().enumerate().map(|(i, t)| {
            let own = unit(hash3(i as i32, 0, 0, seed ^ 0xb0d));
            let luck = s.noise(t.mid, w.size.y * 0.25, 97);
            (1.3 * (own - 0.5) + 2.0 * luck + 2.0 * s.noise(t.mid, w.block.x * 0.9, 100)).exp() * if t.core { 0.75 } else { 1.0 }
        }).collect();
        let reach = w.size.x * lerp(0.03, 0.135, broken);
        for t in &mut stones { (t.lo, t.hi) = (t.lo - cell * 0.5, t.hi + cell * 0.5) }
        // The stones that lie well enough to carry others. One that only sticks in the mortar carries nothing.
        let mut firm = up.clone();
        let mut gone = 0.0;
        // Every round takes at least one stone, so this ends.
        loop {
            // What rests on each stone: how much it weighs with the stone itself, where that weight pulls, and how high the pile is.
            let (mut pull, mut top) = (vec![(0f32, Vec2::ZERO); stones.len()], stones.iter().map(|t| t.hi.y).collect::<Vec<_>>());
            for &i in &order {
                if !up[i] { continue }
                let t = &stones[i];
                pull[i] = (pull[i].0 + t.cells, pull[i].1 + t.cells * Vec2::new(t.mid.x, t.mid.z));
                let bed = t.near.iter().filter(|q| firm[q.0 as usize]).map(|q| q.1[2]).sum::<f32>();
                for (q, s) in t.near.iter().zip(&t.seat).filter(|(q, _)| firm[q.0 as usize] && q.1[2] > 0.0) {
                    let share = pull[i].0 * q.1[2] / bed;
                    if q.1[2] > 0.3 * bed { top[q.0 as usize] = top[q.0 as usize].max(top[i]) }
                    let d = &mut pull[q.0 as usize];
                    *d = (d.0 + share, d.1 + share * s[2] / q.1[2]);
                }
            }
            // One that loses its seat takes the seat from the next, up to the top.
            let mut look: Vec<usize> = (0..stones.len()).filter(|k| firm[*k]).collect();
            while let Some(k) = look.pop() {
                if !firm[k] || sits(&stones, &firm, k, pull[k].1 / pull[k].0.max(1e-6), top[k]) { continue }
                if let Some((lo, hi)) = snaps(&stones, &firm, k) {
                    // Its end breaks off and falls. What lies on the rest stays.
                    let (new, old) = (stones.len(), std::mem::take(&mut stones[k]));
                    let all = g.cells(&old, k);
                    let (off, rest): (Vec<usize>, Vec<usize>) = all.iter().partition(|i| { let x = at(**i).x; x < lo || x > hi });
                    off.iter().for_each(|i| g.id[*i] = new as u32);
                    stones[k] = g.stone(&rest, &old);
                    let end = g.stone(&off, &old);
                    gone += end.cells;
                    let mut beside: Vec<usize> = old.near.iter().map(|q| q.0 as usize).collect();
                    beside.push(k);
                    stones.push(end);
                    (up.push(false), firm.push(false), bond.push(1.0), top.push(0.0), pull.push((0.0, Vec2::ZERO)));
                    for &b in &beside[..beside.len() - 1] { let of = g.cells(&stones[b], b); stones[b] = g.stone(&of, &stones[b]) }
                    pull[k] = (stones[k].cells, stones[k].cells * Vec2::new(stones[k].mid.x, stones[k].mid.z));
                    look.extend(beside);
                    continue;
                }
                firm[k] = false;
                look.extend(stones[k].near.iter().map(|q| q.0 as usize));
            }
            let tips: Vec<usize> = (0..stones.len()).filter(|k| up[*k] && !firm[*k] && !(unit(hash3(*k as i32, 1, 0, seed ^ 0x57c)) < w.mortar && sticks(&stones, &firm, *k))).collect();
            if tips.is_empty() && gone >= goal { break }
            let mut worst: Vec<(f32, usize)> = (0..stones.len()).into_par_iter().filter(|i| up[*i]).map(|i| {
                let t = &stones[i];
                let bare = t.out + t.near.iter().filter(|q| !up[q.0 as usize]).map(|q| q.1.iter().sum::<f32>()).sum::<f32>();
                // The shaking comes from the far end and fades. A stone with one side open is as
                // loose as one with two, or the top would wear faster than the end and the break would turn into stairs.
                // What fell before lies against the lowest courses and shelters them, so a low stump stays.
                let end = w.size.x - t.mid.x;
                // Rain and frost get in from above, where no stone covers the next one, and reach a course or two down. The near end stays whole,
                // so the next piece of wall fits.
                let frost = 0.15 * (-(w.size.y - t.mid.y) / (0.09 * w.size.y) - end / w.size.x).exp() * smoothstep(0.02, 0.2, t.mid.x / w.size.x);
                let shake = (-end / reach).exp() + frost;
                let hold = bond[i] * 0.35 * (1.0 + 30.0 * smoothstep(0.25, 0.11, t.mid.y / w.size.y + 0.10 * s.noise(t.mid, w.size.y * 0.5, 99)));
                ((bare / t.sides).min(0.06) * shake / hold, i)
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
            for (_, i) in worst {
                (up[i], firm[i]) = (false, false);
                gone += stones[i].cells;
            }
        }
        // Whatever has no way down to the ground came along.
        let mut safe = vec![false; stones.len()];
        let mut look: Vec<u32> = (0..stones.len() as u32).filter(|i| up[*i as usize] && stones[*i as usize].ground).collect();
        while let Some(k) = look.pop() {
            if std::mem::replace(&mut safe[k as usize], true) { continue }
            look.extend(stones[k as usize].near.iter().map(|q| q.0).filter(|q| up[*q as usize] && !safe[*q as usize]));
        }
        let id = g.id;
        let stands = |i: usize| id[i] != u32::MAX && safe[id[i] as usize];
        // An opening is not a break, so it counts as neither.
        let (to_gone, to_kept) = (far(n, &|i| id[i] != u32::MAX && !stands(i)), far(n, &stands));
        let dist = (0..cells).map(|i| (if stands(i) { 0.5 - to_gone[i].sqrt() } else { to_kept[i].sqrt() - 0.5 }) * cell).collect();
        let loose = stones.iter().zip(&safe).filter(|t| !t.1).map(|(t, _)| Loose { mid: t.mid, size: t.hi - t.lo, core: t.core }).collect();
        Ruin { lo: Vec3::new(0.0, 0.0, n[2] as f32 * -0.5 * cell), cell, n, dist, loose, #[cfg(test)] parts: (0..cells).map(|i| stands(i).then(|| (id[i], stones[id[i] as usize].core))).collect() }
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
/// No cells yet: the corners and the sum of a seat.
const NOWHERE: [Vec2; 3] = [Vec2::MAX, Vec2::MIN, Vec2::ZERO];
/// The least of its underside that must lie on something, and the most of its length and its depth that may reach out past that.
const SEAT: f32 = 0.46;
const REACH: Vec2 = Vec2::new(0.20, 0.30);
/// Metres a small stone may always reach out, up to half of it: half a brick. If it could not, each brick that falls would take the two
/// above it along, and every break would end as an even slope.
const TOOTH: f32 = 0.12;
/// Metres the weight may lie past the seat. That much old mortar still holds.
const HOLD: f32 = 0.01;
/// How many times its width a stone may be high and stand alone, with all that is piled on it.
const SLIM: f32 = 2.0;
/// Does this stone lie well on others that do? `pull` is where its own weight and all that rests on it press down, in x and z,
/// and `top` the height of that pile.
fn sits(stones: &[Stone], firm: &[bool], i: usize, pull: Vec2, top: f32) -> bool {
    let t = &stones[i];
    // Nothing beside it has gone, and the whole wall stood.
    if t.near.iter().all(|q| firm[q.0 as usize]) { return true }
    let on = || t.near.iter().zip(&t.seat).filter(|(q, _)| firm[q.0 as usize]);
    if let Some(a) = t.ring {
        // A wedge stone of an arch leans on the next one on either side, and the lowest on the pier.
        let next = |side: f32| on().any(|(q, _)| match stones[q.0 as usize].ring { Some(b) => (b - a) * side > 0.02, None => q.1[2] > 0.0 }) || t.floor.0 > 0.0;
        if next(1.0) && next(-1.0) { return true }
    }
    let (mut under, mut mid, mut lo, mut hi) = (0.0, Vec2::ZERO, Vec2::MAX, Vec2::MIN);
    for (n, s) in on().map(|(q, s)| (q.1[2], *s)).chain([t.floor]) {
        (under, mid) = (under + n, mid + s[2]);
        // A sliver at a joint carries nothing.
        if n > 0.08 * t.bed.0 { (lo, hi) = (lo.min(s[0]), hi.max(s[1])) }
    }
    // A stone that reaches out by a tenth has the middle of its seat a twentieth off. Read that way round, a thin strip along
    // one side can't pass for a seat.
    let out = (mid / under.max(1.0) - t.bed.1 / t.bed.0.max(1.0)).abs() * 2.0;
    let whole = under >= 0.98 * t.bed.0;
    let size = Vec2::new(t.hi.x - t.lo.x, t.hi.z - t.lo.z);
    let far = (REACH * size).max((size * 0.52).min(Vec2::new(TOOTH, 0.0)));
    let ends = (lo - Vec2::new(t.lo.x, t.lo.z)).max(Vec2::new(t.hi.x, t.hi.z) - hi);
    // A slim pile can't stand alone. Something has to stand beside it.
    let beside = |side: usize| on().map(|(q, _)| q.1[side] + q.1[side + 1]).sum::<f32>() > 0.0;
    let slim = |wide: f32, side: usize| top - t.lo.y > SLIM * wide && !beside(side);
    if slim(size.x, 0) || slim(size.y, 4) { return false }
    whole || under >= SEAT * t.bed.0 && out.cmple(far).all() && ends.cmple(far * 1.3 + 0.01).all() && pull.cmpge(lo - HOLD).all() && pull.cmple(hi + HOLD).all()
}
/// A long stone that lost one end of its bed breaks where its seat ends, if enough of it is left there. From where to where it stays.
fn snaps(stones: &[Stone], firm: &[bool], i: usize) -> Option<(f32, f32)> {
    let t = &stones[i];
    if t.core || t.ring.is_some() { return None }
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for (n, s) in t.near.iter().zip(&t.seat).filter(|(q, _)| firm[q.0 as usize]).map(|(q, s)| (q.1[2], *s)).chain([t.floor]) {
        if n > 0.08 * t.bed.0 { (lo, hi) = (lo.min(s[0].x), hi.max(s[1].x)) }
    }
    let (long, high) = (t.hi.x - t.lo.x, t.hi.y - t.lo.y);
    let left = hi - lo;
    // A little stays past the seat, never the same.
    let past = left * 0.15 * unit(hash3(i as i32, 2, t.cells as i32, 0x5a9));
    let (lo, hi) = (lo - past, hi + past);
    (left > (0.3 * long).max(0.5 * high) && (t.lo.x < lo - 0.04 || t.hi.x > hi + 0.04)).then_some((lo, hi))
}
/// Mortar binds the core into one lump. A stone in it stays while most of it is held by others that lie well.
fn sticks(stones: &[Stone], firm: &[bool], i: usize) -> bool {
    let t = &stones[i];
    t.core && t.near.iter().filter(|q| firm[q.0 as usize]).map(|q| q.1.iter().sum::<f32>()).sum::<f32>() > 0.62 * t.sides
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
