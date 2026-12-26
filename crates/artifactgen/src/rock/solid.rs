//! The broken shape, kept exact. A block comes out of the bedrock along joints; then smaller blocks drop off its edges,
//! and knocks take shell-shaped chips. Every break is a plane or a ball, so its edge stays as sharp as its age allows.
//! A grid would round all of them to the size of its cells.
use super::outline::{Guide, How};
use super::{RockKind, RockParams};
use crate::util::*;
use glam::{Mat3, Vec3};
use rayon::prelude::*;

const B: usize = 24;
const EXT: f32 = super::field::EXT;

#[derive(Clone)]
struct Plane {
    n: Vec3,
    o: f32,
    seed: u32,
}
#[derive(Clone)]
enum Cut {
    /// A lost block: the space above all of these planes.
    Block(Vec<Plane>),
    /// A chip: a ball that bit into the edge.
    Shell(Vec3, f32),
}
#[derive(Clone)]
struct Break {
    cut: Cut,
    /// Everything it removed lies within this ball.
    c: Vec3,
    r: f32,
    /// 0 broke off today, 1 as old as the rock.
    age: f32,
    soft: f32,
    id: u32,
    size: f32,
}
#[derive(Clone)]
pub struct Solid {
    /// A saw followed this outline. It takes the place of the joints in `hull`.
    guide: Option<Guide>,
    cut_age: f32,
    hull: Vec<Plane>,
    hull_soft: f32,
    breaks: Vec<Break>,
    bins: Vec<Vec<u16>>,
    relief: f32,
    seed: u32,
    /// From the resting rock back to where it broke.
    back: Mat3,
    fit: Vec3,
    shift: Vec3,
    /// Open joints: direction and spacing of each set, bedding first.
    sets: Vec<(Vec3, f32)>,
    stacking: f32,
    stack_soft: f32,
    /// How wide joints open, in field units.
    gape: f32,
    core: f32,
    flat_back: bool,
    /// Nothing breaks off below: the weight of the rock holds it.
    upright: bool,
    /// Spots inside the outline, if there is one.
    inner: Vec<Vec3>,
}
/// What the surface is at one point.
#[derive(Clone, Copy)]
pub struct Face {
    pub d: f32,
    pub id: u32,
    pub age: f32,
    /// 1 on a face that a saw left.
    pub sawn: f32,
}

impl Solid {
    /// `hull` holds the joints that freed the block: outward normal and distance.
    /// `thin` shrinks the lost blocks for slabs and pillars, so a break takes an edge and not the rock.
    pub fn build(p: &RockParams, hull: &[(Vec3, f32)], axes: &[Vec3; 3], thin: f32, guide: Option<Guide>, rng: &mut Rng) -> Solid {
        let worn = p.weathering * (0.25 + 0.75 * p.rounding);
        let how = p.carve.as_ref().map(|c| c.how);
        let sawn = how == Some(How::Cut);
        let mut s = Solid {
            guide: None,
            cut_age: p.carve.as_ref().map_or(1.0, |c| c.age),
            hull: hull.iter().map(|(n, o)| Plane { n: *n, o: *o, seed: rng.u32() }).collect(),
            hull_soft: lerp(0.004, 0.16, worn) * thin,
            breaks: vec![],
            bins: vec![],
            relief: if sawn { 0.0 } else if guide.is_some() { p.relief * 0.5 } else { p.relief },
            seed: p.seed,
            back: Mat3::IDENTITY,
            fit: Vec3::ONE,
            shift: Vec3::ZERO,
            sets: if p.stacking > 0.0 && !sawn {
                let gap = (p.joint_spacing / (p.size * 0.5)).max(0.22);
                vec![(axes[1], gap * 0.72), (axes[0], gap * 1.1), (axes[2], gap * 1.4)]
            } else {
                vec![]
            },
            stacking: if sawn { 0.0 } else { p.stacking },
            // Slate snaps: its blocks keep knife edges where other rocks round off.
            stack_soft: lerp(0.02, 0.11, worn.sqrt()) * if p.kind == RockKind::Slate { 0.22 } else { 1.0 },
            gape: if p.kind == RockKind::Slate { 0.0085 } else { 0.016 },
            core: 0.14 * thin.sqrt(),
            flat_back: p.flat_back,
            upright: p.upright,
            inner: vec![],
        };
        // Beds and cleavage make slabs; massive rock makes chunks.
        let form = match p.kind {
            RockKind::Slate => Vec3::new(1.0, 0.16, 1.0),
            RockKind::Sandstone | RockKind::Limestone => Vec3::new(1.0, 0.42, 1.0),
            _ => Vec3::new(1.0, 0.75, 1.0),
        };
        let mut k = p.breaks;
        if let Some(g) = guide {
            if sawn {
                // The saw took everything else. Only edges get knocked, on the way out of the yard and after.
                s.guide = Some(g.clone());
                k = 0.0;
            } else {
                // Straight joints wrap a round thing like the skin of a pineapple. There the rock peels along its outline.
                let square = smoothstep(0.34, 0.50, g.along(axes));
                s.stacking *= square;
                s.break_to(p, &g, axes, form, square, rng);
                // The outline sets the large breaks. Small ones still happen everywhere.
                k *= 0.6;
            }
            s.inner = (0..4000).map(|_| Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)) * g.half).filter(|q| g.d(*q) < -0.03).collect();
        }
        let carved = !s.inner.is_empty();
        let tight = lerp(40.0, 900.0, p.joint_order);
        for (count, lo, hi, old) in [(7.0, 0.34, 0.80, 0.9), (22.0, 0.13, 0.34, 0.75), (90.0, 0.045, 0.13, 0.6), (170.0, 0.018, 0.045, 0.45)] {
            let count = if carved && hi > 0.14 { 0 } else { (count * k) as usize };
            // Look at the rock again after every few losses, so later blocks fall from the new edges.
            let mut left = count;
            while left > 0 {
                let round = left.min((count / 4).max(3));
                left -= round;
                let skin = s.skin(rng, 1500);
                for _ in 0..round {
                    let size = lo * (hi / lo as f32).powf(rng.f()) * thin;
                    s.lose_block(p, &skin, axes, form, tight, size, old, rng);
                }
            }
        }
        let skin = s.skin(rng, 2500);
        for _ in 0..(p.chips.min(80) as f32 * (0.5 + 2.0 * k)) as usize {
            s.lose_chip(p, &skin, thin, rng);
        }
        s.index();
        s
    }
    /// Blocks come away along the joints wherever the outline has no use for them: big ones first, then smaller ones that
    /// fit what is left. Each grows from a spot outside until it meets the outline, so it is as large as the rock lets it be.
    fn break_to(&mut self, p: &RockParams, g: &Guide, axes: &[Vec3; 3], form: Vec3, square: f32, rng: &mut Rng) {
        let strict = p.carve.as_ref().map_or(0.6, |c| c.strict).clamp(0.0, 1.0);
        // How far a block may bite into the outline, and how much may stay standing beyond it.
        let (bite, spare) = (lerp(0.055, 0.010, strict), lerp(0.100, 0.014, strict));
        let bedded = square >= 0.5 && matches!(p.kind, RockKind::Slate | RockKind::Limestone | RockKind::Sandstone);
        let mut spots: Vec<Vec3> = (0..36_000).map(|_| Vec3::new(rng.range(-1.0, 1.0), rng.range(-1.0, 1.0), rng.range(-1.0, 1.0)) * g.half * 1.04).collect();
        // Look closer near the outline.
        let more: Vec<Vec3> = spots.iter().filter(|q| g.d(**q).abs() < 0.12).flat_map(|q| [*q; 3]).collect();
        spots.extend(more.into_iter().map(|q| q + rng.dir() * 0.03));
        let deep: Vec<(Vec3, f32)> = spots.par_iter().map(|q| (*q, g.d(*q))).collect();
        // Some corners of the rock hold on longer than others, or every step would come out the same size.
        let slack = |q: Vec3| lerp(0.25, 2.1, smoothstep(-0.55, 0.55, noise(q * 2.6, p.seed ^ 471)));
        let stone: Vec<Vec3> = deep.iter().filter(|q| q.1 < -bite * slack(q.0)).map(|q| q.0).collect();
        let mut left: Vec<(Vec3, f32)> = deep.into_iter().filter(|q| q.1 > spare * slack(q.0 + 7.0)).collect();
        let e = 0.010;
        for _ in 0..1500 {
            if left.is_empty() {
                break;
            }
            // The rock lets go of what stands out furthest.
            let (c, _) = (0..24).map(|_| left[rng.int(left.len())]).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
            let n = g.normal(c);
            // Weak rock follows its joints. Rock without any breaks where the strain is, along the outline.
            let follow = strict * lerp(1.0, 0.35, p.joint_order) * if bedded { 0.75 } else { 1.0 };
            let follow = lerp(1.0, follow, square);
            let mut ax = *axes;
            let near = (0..3).filter(|i| !(bedded && *i == 1)).max_by(|a, b| ax[*a].dot(n).abs().total_cmp(&ax[*b].dot(n).abs())).unwrap();
            for (i, a) in ax.iter_mut().enumerate() {
                let bed = bedded && i == 1;
                if i == near && a.dot(n).abs() > 0.35 && rng.chance(0.35 + 0.65 * follow) {
                    let to = if bedded { (n - axes[1] * n.dot(axes[1])).normalize_or(*a) } else { n };
                    *a = a.lerp(to * a.dot(n).signum(), follow).normalize_or(*a);
                }
                if square < 0.5 && i != near {
                    // The other sides of the flake stand square to it.
                    *a = (*a - n * a.dot(n)).normalize_or(*a);
                }
                *a = rng.fisher(*a, if bed { 1500.0 } else { lerp(60.0, 500.0, p.joint_order) });
            }
            let most = 0.10 * 9f32.powf(rng.f().sqrt());
            let at = |q: Vec3| { let v = q - c; Vec3::new(v.dot(ax[0]), v.dot(ax[1]), v.dot(ax[2])) };
            let near: Vec<Vec3> = stone.iter().map(|q| at(*q)).filter(|q| q.abs().max_element() < most + 0.05).collect();
            let (mut lo, mut hi) = (Vec3::splat(-0.004), Vec3::splat(0.004));
            let mut step = most * 0.25;
            while step > 0.003 {
                let mut order = [0, 1, 2, 3, 4, 5];
                for i in (1..6).rev() {
                    order.swap(i, rng.int(i + 1));
                }
                for o in order {
                    let (i, up) = (o / 2, o % 2 == 0);
                    let (mut a, mut b) = (lo, hi);
                    if up { b[i] += step } else { a[i] -= step }
                    if b[i] - a[i] < most * form[i] * 1.6 && !near.iter().any(|q| q.cmpgt(a).all() && q.cmplt(b).all()) {
                        (lo, hi) = (a, b);
                    }
                }
                step *= 0.72;
            }
            let size = (hi - lo).min_element().max(0.012);
            let mut planes = vec![];
            for i in 0..3 {
                for (sg, off) in [(1.0, lo[i]), (-1.0, -hi[i])] {
                    let n = ax[i] * sg;
                    planes.push(Plane { n, o: n.dot(c) + off - e, seed: rng.u32() });
                }
            }
            let before = left.len();
            left.retain(|q| { let v = at(q.0); !(v.cmpgt(lo - e).all() && v.cmplt(hi + e).all()) });
            if left.len() == before {
                // Nothing came loose: do not try this spot for ever.
                left.swap_remove(rng.int(before));
            }
            let reach = lo.abs().max(hi).length();
            let age = (0.45 + 0.55 * rng.f()).max(1.0 - p.weathering * 2.0) * if rng.chance(0.3 * p.chip_freshness) { 0.25 } else { 1.0 };
            let soft = (size * 0.35).min(lerp(0.0015, 0.09, p.weathering * (0.15 + 0.85 * p.rounding) * age * age));
            self.breaks.push(Break { cut: Cut::Block(planes), c, r: reach + 0.05, age, soft, id: rng.u32(), size: size.min(0.35) });
        }
    }
    /// Points spread over the present surface.
    fn skin(&self, rng: &mut Rng, n: usize) -> Vec<Vec3> {
        // Rings and arches have air in the middle, so aim at spots known to be stone.
        let aims: Vec<(Vec3, Vec3)> = (0..n).map(|_| (if self.inner.is_empty() { Vec3::ZERO } else { self.inner[rng.int(self.inner.len())] }, rng.dir())).collect();
        aims.into_par_iter()
            .filter_map(|(o, d)| {
                // March in from outside; stop at the first rock.
                let mut t = if self.inner.is_empty() { 1.9f32 } else { 2.6 };
                while t > 0.05 {
                    let v = self.raw(o + d * t, true, false).d;
                    if v < 0.0015 {
                        return Some(o + d * t);
                    }
                    t -= (v * 0.7).max(0.0015);
                }
                None
            })
            .collect()
    }
    /// Which way is open, and how open it is, looking `r` far.
    fn open(&self, c: Vec3, r: f32) -> (Vec3, f32) {
        let (mut out, mut free) = (Vec3::ZERO, 0.0);
        for i in 0..26 {
            let y = 1.0 - (i as f32 + 0.5) / 13.0;
            let a = i as f32 * 2.399_963;
            let q = (1.0 - y * y).sqrt();
            let d = Vec3::new(q * a.cos(), y, q * a.sin());
            if self.raw(c + d * r, true, false).d > 0.0 {
                out += d;
                free += 1.0 / 26.0;
            }
        }
        (out.normalize_or(Vec3::Y), free)
    }
    #[allow(clippy::too_many_arguments)]
    fn lose_block(&mut self, p: &RockParams, skin: &[Vec3], axes: &[Vec3; 3], form: Vec3, tight: f32, size: f32, old: f32, rng: &mut Rng) {
        for _ in 0..12 {
            let c = skin[rng.int(skin.len())];
            let (out, free) = self.open(c, size * 0.5);
            // Only edges and corners can let go: flat faces are held from all sides.
            if free < 0.60 || (self.flat_back && out.z < -0.15) || (self.upright && out.y < -0.05) {
                continue;
            }
            let mut order = [0, 1, 2];
            order.sort_by(|a, b| axes[*b].dot(out).abs().total_cmp(&axes[*a].dot(out).abs()));
            let mut planes = vec![];
            for (i, a) in order.iter().enumerate() {
                let sg = if axes[*a].dot(out) < 0.0 { -1.0 } else { 1.0 };
                let deep = size * form[*a];
                let mut face = |sg: f32, back: f32, rng: &mut Rng| {
                    let n = rng.fisher(axes[*a] * sg, tight);
                    planes.push(Plane { n, o: n.dot(c) - back, seed: rng.u32() });
                };
                if i < 2 {
                    face(sg, deep * rng.range(0.22, 0.62), rng);
                } else {
                    // Along the edge a block nearly always slides out to a free side. Held at both ends it would have stayed.
                    let shut = rng.chance(0.12);
                    face(-sg, if shut { deep * rng.range(0.3, 1.5) } else { 3.0 }, rng);
                    face(sg, deep * rng.range(0.3, 1.5), rng);
                }
            }
            let inside = |q: Vec3| planes.iter().all(|f| f.n.dot(q) > f.o);
            let lost: Vec<Vec3> = skin.iter().filter(|q| inside(**q)).copied().collect();
            let reach = lost.iter().fold(size * 0.8, |a, q| a.max(q.distance(c)));
            // A plane that nearly follows a face would skin it. Real blocks are chunks.
            if reach > (size * 2.6).max(size + 0.55) || lost.len() * 7 > skin.len() {
                continue;
            }
            let age = (1.0 - (1.0 - old) * 2.0 * rng.f()).clamp(0.0, 1.0) * if rng.chance(0.25 * p.chip_freshness + 0.08) { 0.25 } else { 1.0 };
            let soft = (size * 0.35).min(lerp(0.0015, 0.09, p.weathering * (0.15 + 0.85 * p.rounding) * age * age));
            self.breaks.push(Break { cut: Cut::Block(planes), c, r: reach * 1.25 + size * 0.5, age, soft, id: rng.u32(), size });
            return;
        }
    }
    fn lose_chip(&mut self, p: &RockParams, skin: &[Vec3], thin: f32, rng: &mut Rng) {
        for _ in 0..12 {
            let c = skin[rng.int(skin.len())];
            let size = p.chip_size * rng.log_normal(0.13, 0.6).min(0.4) * thin;
            let (out, free) = self.open(c, size * 0.5);
            if free < 0.60 || (self.flat_back && out.z < -0.15) || (self.upright && out.y < -0.05) {
                continue;
            }
            let deep = size * rng.range(0.10, 0.24);
            let r = (size * size * 0.25 + deep * deep) / (2.0 * deep);
            let dir = (out + rng.dir() * 0.5).normalize();
            let age = 1.0 - p.chip_freshness * rng.range(0.5, 1.0);
            let soft = lerp(0.0012, 0.02, p.weathering * age);
            self.breaks.push(Break { cut: Cut::Shell(c + dir * (r - deep), r), c, r: size * 1.3, age, soft, id: rng.u32(), size });
            return;
        }
    }
    fn index(&mut self) {
        let bs = 2.0 * EXT / B as f32;
        self.bins = (0..B * B * B)
            .into_par_iter()
            .map(|i| {
                let c = Vec3::new((i % B) as f32 + 0.5, (i / B % B) as f32 + 0.5, (i / (B * B)) as f32 + 0.5) * bs - EXT;
                self.breaks.iter().enumerate().filter(|(_, b)| b.c.distance(c) < b.r + bs * 0.87).map(|(i, _)| i as u16).collect()
            })
            .collect();
    }
    fn raw(&self, p: Vec3, all: bool, waves: bool) -> Face {
        // Old outer faces are uneven: big creased facets with smaller ones on top.
        let wave = if self.relief > 0.0 && waves {
            let w = p + Vec3::new(noise(p * 1.9, self.seed ^ 151), noise(p * 1.9, self.seed ^ 152), noise(p * 1.9, self.seed ^ 153)) * 0.22;
            self.relief * (0.24 * facets(w * 1.5, 0.03, self.seed ^ 154) + 0.13 * facets(w * 3.3, 0.03, self.seed ^ 155) + 0.07 * facets(w * 7.0, 0.04, self.seed ^ 156))
        } else {
            0.0
        };
        let mut f = Face { d: f32::MIN, id: 0, age: 1.0, sawn: 0.0 };
        if let Some(g) = &self.guide {
            f = Face { d: g.d(p), id: 0, age: self.cut_age, sawn: 1.0 };
        }
        for h in self.hull.iter().filter(|_| self.guide.is_none()) {
            let v = h.n.dot(p) - h.o;
            if v > f.d {
                f.id = h.seed;
            }
            f.d = if f.d == f32::MIN { v } else { smax(f.d, v, self.hull_soft) };
        }
        f.d += wave;
        let near: &mut dyn Iterator<Item = usize> = if all {
            &mut (0..self.breaks.len())
        } else {
            let g = ((p + EXT) * (B as f32 / (2.0 * EXT))).clamp(Vec3::ZERO, Vec3::splat(B as f32 - 1.0));
            &mut self.bins[(g.z as usize * B + g.y as usize) * B + g.x as usize].iter().map(|i| *i as usize)
        };
        // Bare planes first. They cost little and show which few breaks shape the rock here; only those need their relief.
        let mut some = [(0f32, 0usize); 96];
        let (mut many, mut sure) = (0, f.d);
        let mut rest: Vec<&Break> = vec![];
        for i in near {
            let b = &self.breaks[i];
            if b.c.distance_squared(p) > b.r * b.r {
                continue;
            }
            if let Cut::Block(planes) = &b.cut {
                let low = planes.iter().fold(f32::MAX, |m, h| m.min(h.n.dot(p) - h.o));
                sure = sure.max(low - 0.10 * b.size);
                if low + 0.10 * b.size < sure - b.soft {
                    continue;
                }
                if many < some.len() {
                    some[many] = (low + 0.10 * b.size + b.soft, i);
                    many += 1;
                    continue;
                }
            } else if many < some.len() {
                some[many] = (f32::MAX, i);
                many += 1;
                continue;
            }
            rest.push(b);
        }
        let mut apply = |b: &Break| {
            let v = match &b.cut {
                // Cheap test first: most breaks nearby do not reach this point.
                Cut::Block(planes) if planes.iter().any(|h| h.n.dot(p) - h.o + 0.09 * b.size < f.d - b.soft) => return,
                Cut::Block(planes) => {
                    let first = (0..planes.len()).min_by(|a, b| (planes[*a].n.dot(p) - planes[*a].o).total_cmp(&(planes[*b].n.dot(p) - planes[*b].o))).unwrap_or(0);
                    planes[first..first + 1].iter().chain(&planes[..first]).chain(&planes[first + 1..]).fold(f32::MAX, |m, h| {
                    // Joint faces are flat, with a slow sway and a few hairline steps.
                    let v = h.n.dot(p) - h.o;
                    if v > m + 0.05 * b.size { m } else { m.min(v + b.size * 0.055 * noise(p * (1.7 / b.size), h.seed) + b.size * 0.03 * facets(p * (2.6 / b.size), 0.03, h.seed ^ 5)) }
                })
                }
                Cut::Shell(c, r) => {
                    // Ripples run out from where it was struck.
                    if r - c.distance(p) + 0.03 * b.size < f.d - b.soft {
                        return;
                    }
                    let q = b.c.distance(p) / b.size;
                    r - c.distance(p) + b.size * (0.006 * (q * 38.0).sin() * smoothstep(0.05, 0.4, q) + 0.012 * noise(p * (5.0 / b.size), b.id))
                }
            };
            // A break that only grazes the surface leaves no clean face, so its colour fades in with its depth.
            if v > f.d + 0.006 {
                f.id = b.id;
            }
            let take = smoothstep(0.0, 0.014, v - f.d);
            f.age = lerp(f.age, b.age, take);
            f.sawn *= 1.0 - take;
            f.d = smax(f.d, v, b.soft);
        };
        some[..many].iter().filter(|q| q.0 >= sure).for_each(|q| apply(&self.breaks[q.1]));
        rest.into_iter().for_each(&mut apply);
        if self.stacking > 0.0 && waves && f.d.abs() < 0.3 {
            self.stack(p, &mut f);
        }
        f
    }
    /// Joints that water and frost have opened. Each block between them has shifted a little and rounded at the rim.
    fn stack(&self, p: Vec3, f: &mut Face) {
        let sway = p + Vec3::new(noise(p * 1.4, self.seed ^ 171), noise(p * 1.4, self.seed ^ 172), noise(p * 1.4, self.seed ^ 173)) * 0.07;
        let mut block = 0u32;
        let mut near = [(f32::MAX, 0f32); 3];
        for (k, (n, gap)) in self.sets.iter().enumerate() {
            // Upright joints stop at the flat ones, so rows sit like brickwork.
            let row = if k == 0 { self.seed } else { hash_u32(block ^ (k as u32 * 77)) };
            let u = n.dot(sway) / gap + unit(hash_u32(row ^ 9));
            let i = u.floor() as i32;
            let mut below = i - 3;
            for j in i - 2..=i + 1 {
                let id = hash3(j, k as i32, 3, row);
                let at = j as f32 + 0.05 + 0.9 * unit(id);
                // Blocks on both sides of a closed joint are one block.
                if u > at && (k == 0 || unit(hash_u32(id ^ 5)) >= 0.45) {
                    below = j;
                }
                let d = (u - at).abs() * gap;
                if d < near[k].0 {
                    // Some joints gape, others are hairlines.
                    // Many upright joints never opened. Without those gaps in the pattern it looks like laid brick.
                    let open = unit(hash_u32(id ^ 5));
                    near[k] = (d, if k > 0 && open < 0.45 { 0.0 } else { 0.2 + 1.5 * open * open });
                }
            }
            block = hash3(below, k as i32, 8, row);
            if k == 0 {
                block = hash_u32(block);
            }
        }
        let rock = f.d + self.stacking * 0.085 * (unit(hash_u32(block ^ 31)) - 0.35);
        f.d = rock;
        for (k, (d, wide)) in near.into_iter().enumerate() {
            if wide == 0.0 {
                continue;
            }
            // A joint gapes in one place and pinches shut in another.
            let wide = wide * (0.75 + 1.1 * noise(p * 3.1, self.seed ^ (181 + k as u32))).max(0.1);
            let open = self.gape * wide * self.stacking;
            let groove = open * (1.0 + (rock / self.core).min(0.6)) - d;
            f.d = smax(f.d, groove, self.stack_soft * (0.4 + 0.6 * wide.min(1.0)));
        }
    }
    /// The box around the broken shape.
    pub fn bounds(&self) -> (Vec3, Vec3) {
        let pts: Vec<Vec3> = (0..2400)
            .into_par_iter()
            .map(|i| {
                let y = 1.0 - (i as f32 + 0.5) / 1200.0;
                let (a, q) = (i as f32 * 2.399_963, (1.0 - y * y).sqrt());
                let d = Vec3::new(q * a.cos(), y, q * a.sin());
                let mut t = 1.9f32;
                while t > 0.02 {
                    let v = self.raw(d * t, false, false).d;
                    if v < 0.002 {
                        break;
                    }
                    t -= (v * 0.7).max(0.002);
                }
                d * t
            })
            .collect();
        pts.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)))
    }
    /// The rock has rolled over, or been stretched to fill its box.
    pub fn place(&mut self, back: Mat3, fit: Vec3, shift: Vec3) {
        (self.back, self.fit, self.shift) = (back, fit, shift);
    }
    /// Which face this is and how old, without the exact distance.
    pub fn face(&self, p: Vec3) -> Face {
        self.raw(self.back * (p / self.fit) + self.shift, false, false)
    }
    pub fn at(&self, p: Vec3) -> Face {
        let mut f = self.raw(self.back * (p / self.fit) + self.shift, false, true);
        f.d *= (self.fit.x * self.fit.y * self.fit.z).cbrt();
        f
    }
}
