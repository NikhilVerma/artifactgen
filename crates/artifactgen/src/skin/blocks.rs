//! A cliff as a heap of broken blocks. Each block is a small hull: a few tilted planes in front and steep sides towards its
//! neighbours. The wall is the highest hull at every spot, so joints are where blocks meet, and nothing is drawn on a plane.
//! Long joints run through the wall. Blocks line up along them, and a block on one side never reaches the other.
use super::space::{Seed, Space};
use crate::util::*;
use glam::{Vec2, Vec3};

fn r(id: u32, k: u32) -> f32 {
    unit(hash_u32(id ^ k.wrapping_mul(0x9e37)))
}
/// The lower of two, with a rounded edge `k` metres deep.
fn low(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k.max(1e-6);
    a.min(b) - h * h * k * 0.25
}
/// One family of long joints, all with nearly the same direction.
#[derive(Clone, Copy)]
pub(super) struct Joints {
    /// How many times a joint crosses the tile before it meets itself, along and up. (0, 1) runs level, (1, 0) upright.
    pub way: [i32; 2],
    /// Metres from one to the next.
    pub far: f32,
    /// How many of them live, 0..1, and for how many metres.
    pub live: f32,
    pub long: f32,
    /// Metres that rock between two joints stands forward or back as a whole.
    pub step: f32,
    pub salt: u32,
}
/// A joint near a spot.
#[derive(Clone, Copy)]
struct Line {
    name: i32,
    /// Metres to it. Above zero on the side with higher numbers.
    d: f32,
    live: f32,
}
/// The joints of one family round a spot, counted from `first`.
struct Lines {
    lines: [Line; 6],
    /// Across the joints, one metre long.
    across: Vec2,
    count: i32,
    of: Joints,
}
impl Joints {
    /// Metres across the family are `at / scale`. Numbers go round after `count`.
    fn frame(&self, s: &Space) -> (Vec2, i32) {
        let way = Vec2::new(self.way[0] as f32, self.way[1] as f32);
        match s.wrap {
            Some(w) => (way / w, (1.0 / (way / w).length() / self.far).round().max(1.0) as i32),
            None => (way.normalize() / self.far, 0),
        }
    }
    fn edge(&self, s: &Space, i: i32, count: i32) -> f32 {
        let k = if count > 0 { i.rem_euclid(count) } else { i };
        (i as f32 + 0.7 * (unit(hash3(k, 7, 0, s.seed ^ self.salt)) - 0.5)) / count.max(1) as f32
    }
    fn between(&self, s: &Space, at: f32, count: i32) -> i32 {
        let i = (at * count.max(1) as f32).floor() as i32;
        if at < self.edge(s, i, count) { i - 1 } else if at >= self.edge(s, i + 1, count) { i + 1 } else { i }
    }
    /// Between which two joints a seed lies. Worked out from its own place, so every spot gets the same answer.
    fn home(&self, s: &Space, q: &Seed) -> i32 {
        let (way, count) = self.frame(s);
        self.between(s, flat(s, q.seat).dot(way), count) + count * (q.turn[0] * self.way[0] + q.turn[1] * self.way[1])
    }
    fn round(&self, s: &Space, p: Vec3, open: f32, b: f32) -> Lines {
        let (way, count) = self.frame(s);
        let at = flat(s, p).dot(way);
        let first = self.between(s, at, count) - 2;
        let lines = std::array::from_fn(|k| {
            let name = first + k as i32;
            let d = (at - self.edge(s, name, count)) / way.length();
            // Far off, a joint can't change what stands here.
            let near = smoothstep(0.95 * b, 0.75 * b, d.abs());
            if near <= 0.0 { return Line { name, d, live: 0.0 } }
            let id = hash3(if count > 0 { name.rem_euclid(count) } else { name }, 9, 0, s.seed ^ self.salt);
            let along = s.fbm3(p + Vec3::Z * (r(id, 1) * 300.0), Vec3::splat(self.long), 2, 0.9, self.salt);
            // Some run right through, most live for a while.
            let live = smoothstep(-0.12, 0.12, along + 0.75 * (r(id, 2) - 0.5) + self.live - 0.5 + open);
            Line { name, d, live: live * near }
        });
        Lines { lines, across: way.normalize(), count, of: *self }
    }
}
/// A spot on the wall as the joints count it. On a real shape they have to cross faces of every direction.
fn flat(s: &Space, p: Vec3) -> Vec2 {
    if s.wrap.is_some() { p.truncate() } else { Vec2::new(p.x + 0.8 * p.z, p.y) }
}
impl Lines {
    /// How far rock between two joints stands out.
    fn stand(&self, s: &Space, home: i32) -> f32 {
        let k = if self.count > 0 { home.rem_euclid(self.count) } else { home };
        self.of.step * (2.0 * unit(hash3(k, 11, 0, s.seed ^ self.of.salt)) - 1.0)
    }
}

/// How one size of block lies in the wall. All in metres.
pub(super) struct Bed {
    pub cell: Vec3,
    pub salt: u32,
    /// Depth of a common face, and how far faces stray from it.
    pub depth: f32,
    pub stray: f32,
    /// How far faces tilt, as a slope.
    pub tilt: f32,
    /// How much a face bulges, and how round the lips are worn.
    pub round: f32,
    pub lip: f32,
    /// Share of blocks that fell out, and of those that lean out of the wall.
    pub gone: f32,
    pub proud: f32,
    /// How far those lean out, against `stray`.
    pub lift: f32,
    /// How often a block is split, and how often its parts are split again, 0..1.
    pub split: f32,
    pub again: f32,
    /// How far a block may press into its neighbours, against its cell. More gives more uneven sizes.
    pub press: f32,
    /// How much more a block is split and lost where the wall is broken, and how much less elsewhere, 0..1.
    pub zone: f32,
    /// How much more a block breaks in such a zone than it would without zones. Large blocks: 0.
    pub crush: f32,
    /// Slivers thinner than this many metres sink away.
    pub thin: f32,
    /// How gently a worn shoulder rolls over, in metres. 0 for none.
    pub roll: f32,
    /// Share of shoulders that roll over where `soft` does not decide, and how many metres they lie below the face where two blocks meet.
    pub worn: f32,
    pub sink: f32,
    /// Shoulders are worn at joints and cuts too, and roll further where a gap stands open. Without it they stay sharp there.
    pub soft: bool,
    /// How far the parts of a split block differ in depth, against `stray`.
    pub part: f32,
    /// A cut runs up and down when the block is wider than this many heights.
    pub wide: f32,
    /// Metres that blocks stand apart.
    pub apart: f32,
    /// Metres of depth where hulls end. Below that something else shows.
    pub floor: f32,
    /// Metres of a common large block: what everything is measured against.
    pub size: f32,
}
#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub high: f32,
    pub id: u32,
    /// Metres down to the next hull below, small where two of them meet.
    pub over: f32,
    /// 1 where a corner broke off not long ago.
    pub fresh: f32,
    /// Metres from the middle of the piece to its nearer side. Where two pieces meet, the smaller one counts on both sides.
    pub size: f32,
}
const NOTHING: Hit = Hit { high: -1e3, id: 0, over: 1e3, fresh: 0.0, size: 0.0 };
impl Hit {
    pub fn top(self, o: Hit) -> Hit {
        let (a, b) = if self.high >= o.high { (self, o) } else { (o, self) };
        Hit { over: a.over.min(a.high - b.high), size: a.size.min(b.size + 4.0 * (a.high - b.high)), ..a }
    }
    pub fn sunk(self, by: f32) -> Hit {
        Hit { high: self.high - by, ..self }
    }
}
/// The sides that come close to a spot. Where two of them face each other, what is left between them is a sliver.
#[derive(Default)]
struct Near {
    sides: [(f32, Vec2); 24],
    n: usize,
    /// Metres behind a side where it stops counting. 0: never. Worn blocks reach far out, and too many sides would come together.
    behind: f32,
}
impl Near {
    fn add(&mut self, d: f32, way: Vec2, thin: f32) {
        if d < thin && (self.behind == 0.0 || d > -self.behind) && self.n < self.sides.len() { self.sides[self.n] = (d, way); self.n += 1 }
    }
    fn sliver(&self, thin: f32) -> f32 {
        let mut much = 0f32;
        for (i, (a, u)) in self.sides[..self.n].iter().enumerate() {
            for (b, v) in &self.sides[..i] {
                let wide = a.max(0.0) + b.max(0.0);
                if wide < thin { much = much.max(smoothstep(-0.3, -0.75, u.dot(*v)) * smoothstep(thin, 0.3 * thin, wide) * if self.behind > 0.0 { smoothstep(-self.behind, -0.5 * self.behind, a.min(*b)) } else { 1.0 }) }
            }
        }
        much
    }
}
/// How gaps and shoulders change from place to place.
#[derive(Clone, Copy)]
struct Air {
    /// How far gaps stand open here: they pinch shut and open again.
    gape: f32,
    /// Turns each shoulder's width and slope up or down along its way.
    sway: Vec2,
}
/// How round the edge between face and side is, once another side comes in. Every side has to tell, or one far away would leave its mark.
fn bent(bend: f32, side: f32, new: f32, k: f32) -> f32 {
    lerp(bend, k, (0.5 + 0.5 * (side - new) / k.max(1e-6)).clamp(0.0, 1.0))
}
// Tests ask for a search that leaves nothing out, to compare with.
#[cfg(test)]
thread_local! { pub(super) static WHOLE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
#[cfg(test)]
pub(super) fn whole() -> bool { WHOLE.get() }
#[cfg(not(test))]
pub(super) const fn whole() -> bool { false }
/// How deep dirt fills the gaps of worn rock, in common blocks.
pub(super) const FILL: f32 = 0.29;
/// How far a dead joint gives way, in common blocks.
const FREE: f32 = 1.05;
/// How far below the top a hull still counts, in common blocks. Lips are worn where another hull comes close.
const CLOSE: f32 = 0.15;
/// How far a worn side falls for each metre out, at the least.
const SLOPE: f32 = 0.7;
/// How far parts of parts may add up, against one: 1 + 0.75 + 0.75² + 0.75³.
const PARTS: f32 = 2.74;
/// The widest shoulder, against `roll`.
const WIDEST: f32 = 1.4;
/// The seeds round one cell, and between which joints each lies.
struct Patch {
    key: (u64, [i32; 3]),
    size: Vec3,
    seeds: Vec<Seed>,
    homes: Vec<[i32; 3]>,
    /// How broken the wall is where each seed lies, 0..1.
    broken: Vec<f32>,
}
thread_local! {
    /// Neighbouring spots ask for the same cells. Each thread keeps the last few.
    static PATCHES: std::cell::RefCell<Vec<Option<Patch>>> = std::cell::RefCell::new((0..512).map(|_| None).collect());
}
/// Hands over the seeds round a place. `name` stands for everything they depend on, apart from the cell.
fn patch<T>(s: &Space, p: Vec3, cell: Vec3, salt: u32, name: u64, home: impl Fn(&Seed) -> ([i32; 3], f32), then: impl FnOnce(&Patch) -> T) -> T {
    let q = p / s.fitted(cell);
    let f = q.floor();
    let key = (name, [f.x as i32, f.y as i32, if s.wrap.is_some() { 0 } else { f.z as i32 }]);
    let slot = (hash3(key.1[0], key.1[1], key.1[2], name as u32) % 512) as usize;
    PATCHES.with_borrow_mut(|all| {
        if all[slot].as_ref().is_none_or(|o| o.key != key) {
            let (size, seeds) = s.seeds(p, cell, salt);
            let (homes, broken) = seeds.iter().map(home).unzip();
            all[slot] = Some(Patch { key, size, seeds, homes, broken });
        }
        let patch = all[slot].as_mut().unwrap();
        for o in &mut patch.seeds { o.off = q - f - o.at }
        then(patch)
    })
}
/// Small flat planes that break a face, about -0.5 to 0.5. `Space::facets` drops seeds that still count, and then a face tears.
pub(super) fn plates(s: &Space, p: Vec3, cell: Vec3, soft: f32, salt: u32) -> f32 {
    let wrap = s.wrap.unwrap_or(Vec2::ZERO);
    let name = tag(&[s.seed, s.variant, wrap.x.to_bits(), wrap.y.to_bits(), cell.x.to_bits(), cell.y.to_bits(), cell.z.to_bits(), salt, 0xface]);
    patch(s, p, cell, salt, name, |_| ([0; 3], 0.0), |patch| {
        let best = patch.seeds.iter().map(|q| q.off.length_squared()).fold(9.0, f32::min);
        let (sum, all) = patch.seeds.iter().fold((0.0, 0.0), |(sum, all), q| {
            let g = (-(q.off.length_squared() - best) / soft).exp();
            if g < 1e-7 { return (sum, all) }
            let t = Vec3::new(r(q.id, 3), r(q.id, 4), if s.wrap.is_some() { 0.5 } else { r(q.id, 5) }) - 0.5;
            (sum + g * (q.off.dot(t) * 1.3 + (r(q.id, 6) - 0.5) * 0.55), all + g)
        });
        sum / all
    })
}
fn tag(parts: &[u32]) -> u64 {
    parts.iter().fold(0xcbf2_9ce4_8422_2325, |h, p| (h ^ *p as u64).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23))
}
impl Bed {
    /// How round one lip is, against `lip`. Sharp ones are common in fresh rock and rare in worn rock.
    fn edge<const SOFT: bool>(&self, r: f32, least: f32, most: f32) -> f32 {
        self.lip * if SOFT { lerp(0.3, most, r) } else { lerp(least, most, r.powi(2)) }
    }
    /// Whether a block breaks at all. Whole ones lie beside heaps of small ones.
    fn breaks(&self, id: u32, k: u32, broken: Option<f32>) -> bool {
        r(id, 11 + k) < if k == 0 { self.split } else { self.again } * broken.map_or(1.0, |v| lerp(1.0, lerp(0.45, 1.0 + self.crush, v), self.zone))
    }
    /// A side `d` metres away, and `free` more, that can't touch what is left of a block, however worn it is.
    fn beyond(&self, d: f32, free: f32, side: f32) -> bool {
        !whole() && d > 0.0 && d * SLOPE + free > side + WIDEST * (self.roll + 2.0 * self.sink)
    }
    /// The worn shoulder of a side `d` metres away: how high it leaves the block, and how round it is. None for a sharp one.
    /// It widens and steepens along its way, so no edge looks planed. `up`: 1 for the top edge of a block, -1 for its underside, 0
    /// for an upright side. Rain and frost wear tops round. Undersides break off and overhang. Of the two upright sides at a joint
    /// mostly one crumbles and the other stays sharp: `pair` names the joint, the same from both sides, and `one` tells them apart.
    fn shoulder<const SOFT: bool>(&self, name: u32, (pair, one): (u32, bool), d: f32, up: f32, air: Air, most: f32) -> Option<(f32, f32)> {
        if !SOFT { return None }
        let dice = r(name, 8);
        let worn = if up > 0.5 { dice < 0.88 } else if up < -0.5 { dice < 0.12 } else { (r(pair, 8) < 0.5) == one && dice < 0.85 || dice < 0.08 };
        if !worn { return None }
        let sway = air.sway.dot(Vec2::new(r(name, 12), r(name, 13)) * 2.4 - 1.2);
        let wide = lerp(0.35, 1.25, r(name, 9)) * lerp(0.55, 1.15, (air.gape * 0.5).min(1.0)) * (1.0 + 1.1 * sway).clamp(0.3, 1.8);
        let wide = wide.min(WIDEST) * lerp(0.55, 1.0, smoothstep(0.3, 0.8, up.abs()));
        let slope = lerp(SLOPE, 1.7, (r(name, 10) - 0.8 * sway).clamp(0.0, 1.0));
        // A metre out it drops away, or a block would still show where the search has lost its joints.
        let far = 4.0 * (d + 0.4 * self.size).min(0.0);
        Some((d * slope + far - (self.sink * wide * air.gape).min(0.4 * most), (self.roll * wide).min(most)))
    }
    fn wall<const SOFT: bool>(&self, s: &Space, p: Vec3, joints: &[Lines; 3], air: Air, name: u64, beat: f32) -> Hit {
        patch(s, p, self.cell, self.salt, name, |q| (std::array::from_fn(|k| joints[k].of.home(s, q)), smoothstep(0.02, 0.30, s.noise(q.seat, self.size * 1.5, 0x77))), |patch| {
            let mut top = Hit { high: beat, ..NOTHING };
            let mut real = NOTHING;
            // The nearest first: it mostly wins, and then the others drop out early.
            let first = (0..patch.seeds.len()).min_by(|a, b| patch.seeds[*a].off.length_squared().total_cmp(&patch.seeds[*b].off.length_squared())).unwrap();
            for i in std::iter::once(first).chain((0..patch.seeds.len()).filter(|i| *i != first)) {
                if patch.seeds[i].off.length_squared() > if s.wrap.is_some() { 3.1 } else { 1.39 } && !whole() { continue }
                let hit = self.block::<SOFT>(s, i, first, patch, joints, air, top.high - CLOSE * self.size);
                top.high = top.high.max(hit.high);
                real = real.top(hit);
            }
            real
        })
    }
    fn block<const SOFT: bool>(&self, s: &Space, i: usize, first: usize, patch: &Patch, joints: &[Lines; 3], air: Air, beat: f32) -> Hit {
        let Patch { seeds, homes, size, broken, .. } = patch;
        let (size, broken) = (*size, broken[i]);
        let apart = self.apart * air.gape;
        let mut near = Near { behind: if SOFT { 0.25 * self.size } else { 0.0 }, ..Default::default() };
        let q = &seeds[i];
        let id = q.id;
        let far = q.off.length_squared();
        let proud = r(id, 6) < self.proud;
        let mut depth = self.depth + self.stray * (2.0 * r(id, 1) - 1.0) - if r(id, 2) < self.gone * lerp(1.0, 2.2 * broken, self.zone) { self.stray * 2.5 } else if proud { -self.lift * self.stray } else { 0.0 };
        // It ends well before the search loses it.
        let mut side = (if s.wrap.is_some() { 1.58 } else { 1.0 } - far.sqrt()) * 4.5 * self.size;
        // Parts of a split block may stand higher than the block did.
        let lost = if whole() { f32::MIN } else { beat.max(self.floor) - if SOFT && self.breaks(id, 0, if proud { None } else { Some(broken) }) { PARTS * self.part * self.stray } else { 0.0 } };
        let mut bend = 0.0;
        for (k, j) in joints.iter().enumerate() { depth += j.stand(s, homes[i][k]) }
        let v = (q.off * size).truncate() + if s.wrap.is_none() { Vec2::new(q.off.z * size.z * 0.8, 0.0) } else { Vec2::ZERO };
        // Its face can't rise above its tilt, wherever its middle ended up.
        if SOFT {
            let wide = if self.split > 0.0 { 0.5 * (size.x + size.y) } else { 0.0 };
            if depth + self.tilt * 2.2 * if proud { 1.6 } else { 1.0 } * (v.length() + wide) < lost { return NOTHING }
        }
        // A block that stands far out would else still show there.
        if SOFT { side -= depth.max(0.0) }
        for (k, j) in joints.iter().enumerate() {
            let home = homes[i][k];
            // Every joint between here and the block holds it back, not only the two next to it.
            for l in &j.lines {
                let gap = l.name - home;
                let sign = if gap <= 0 { 1.0 } else { -1.0 };
                let d = l.d * sign - apart * 0.5;
                let free = (1.0 - l.live) * FREE * self.size;
                near.add(d + free, j.across * sign, self.thin);
                if SOFT && d * 2.0 + free > side + 2.0 * self.lip && self.beyond(d, free, side) { continue }
                let own = hash_u32(id ^ (gap as u32).wrapping_mul(0x51f1) ^ k as u32);
                let worn = self.shoulder::<SOFT>(own, (hash_u32(k as u32 ^ if j.count > 0 { l.name.rem_euclid(j.count) } else { l.name } as u32 ^ 0x5e1f), sign > 0.0), d, -sign * j.across.y, air, 1e3).map(|(z, k)| (z + free, k));
                // Too far away to touch it, or already lost.
                if d > 0.0 && d * 2.0 + free > side + 2.0 * self.lip && worn.is_none_or(|(z, k)| z > side + k) && !whole() { continue }
                if d < 0.0 && depth + d * if SOFT { SLOPE } else { 2.0 } + free < lost { return NOTHING }
                let (z, k) = worn.unwrap_or_else(|| (d * lerp(2.0, if SOFT { 4.0 } else { 6.0 }, r(own, 51)) + free, self.edge::<SOFT>(r(own, 61), 0.15, 2.0)));
                (side, bend) = (low(side, z, k), if SOFT { bent(bend, side, z, k) } else { 0.0 });
                if depth + side < lost { return NOTHING }
            }
        }
        if depth + side < lost { return NOTHING }
        // Sides: halfway to each neighbour, a little more where this block presses in and a little less where it stands apart.
        let out = self.cell.min_element() * self.press * r(id, 3) - apart * r(id, 7);
        // The nearest is asked first, but only whether this block is lost. Rounded edges depend on their order, so that stays the same.
        for (turn, n) in std::iter::once(first).chain(0..seeds.len()).enumerate() {
            if n == i { continue }
            let o = &seeds[n];
            let to = o.off - q.off;
            let long = (to / size).length();
            let d = (o.off.length_squared() - far) / (2.0 * long);
            // Most neighbours are too far off to touch it.
            if d + out > self.thin && (d + out) * 1.2 > side + 2.0 * self.lip.max(self.roll) && (!SOFT || self.beyond(d + out, 0.0, side)) { continue }
            // A neighbour behind a live joint is no concern: the joint keeps the two apart.
            let mut behind = 0f32;
            for (k, j) in joints.iter().enumerate() {
                let (a, b) = (homes[i][k], homes[n][k]);
                if a == b { continue }
                for l in &j.lines { if l.name > a.min(b) && l.name <= a.max(b) { behind = behind.max(l.live) } }
            }
            let free = FREE * self.size * behind / (1.02 - behind);
            let d = d + out;
            if turn > 0 { near.add(d + free, -(to / size).truncate().normalize_or_zero(), self.thin) }
            if depth + d * if d > 0.0 { 6.9 } else if SOFT { SLOPE } else { 1.2 } + free < lost { return NOTHING }
            if turn == 0 { continue }
            if SOFT && d * 1.2 + free > side + 2.0 * self.lip && self.beyond(d, free, side) { continue }
            let name = hash_u32(id ^ o.id.rotate_left(9));
            // Seen from the block, the neighbour lies against `to`. Undersides are steep, upper sides lie back.
            let steep = lerp(1.5, if SOFT { 3.5 } else { 5.5 }, r(name, 5)) * if to.y > 0.0 { 1.25 } else { 0.8 };
            // Some shoulders are worn right round, and then no upright side is left.
            let (z, k) = self.shoulder::<SOFT>(name, (id ^ o.id, id < o.id), d, if SOFT { -to.y / size.y / long } else { 0.0 }, air, 1e3).unwrap_or_else(|| (d * steep, self.edge::<SOFT>(r(name, 4), 0.12, 2.0)));
            (side, bend) = (low(side, z + free, k), if SOFT { bent(bend, side, z + free, k) } else { 0.0 });
            // It only gets lower from here.
            if depth + side < lost { return NOTHING }
            if !SOFT && self.roll > 0.0 && r(name, 8) < self.worn { side = low(side, d * 0.9 + free - self.sink, self.roll) }
        }
        side -= near.sliver(self.thin) * 4.0 * self.thin;
        if depth + side < lost { return NOTHING }
        self.piece::<SOFT>(id, v, Vec2::ZERO, size.truncate() * 0.5, depth, (side, bend), 0, if proud { 1.6 } else { 1.0 }, if proud { None } else { Some(broken) }, air, &mut near)
    }
    fn piece<const SOFT: bool>(&self, id: u32, v: Vec2, mid: Vec2, half: Vec2, depth: f32, (side, bend): (f32, f32), k: u32, lean: f32, broken: Option<f32>, air: Air, near: &mut Near) -> Hit {
        // Once a block breaks, it breaks again: so whole ones lie beside heaps of small ones.
        if k < 4 && half.min_element() > 0.12 * self.cell.min_element() && self.breaks(id, k, broken) {
            let level = half.x < half.y * self.wide;
            let n = Vec2::from_angle((r(id, 21) - 0.5) * lerp(0.55, 1.1, (self.crush * 2.5).min(1.0) * broken.unwrap_or(0.0)) + if level { std::f32::consts::FRAC_PI_2 } else { 0.0 });
            let long = if level { half.y } else { half.x };
            let cut = (r(id, 22) - 0.5) * 1.1 * long;
            let x = (v - mid).dot(n) - cut;
            let (gap, steep) = (self.cell.min_element() * 0.010 * r(id, 26) - self.apart * air.gape * 0.35 * r(id, 23), lerp(1.8, 5.5, r(id, 24)));
            let mut top = NOTHING;
            for w in [1.0f32, -1.0] {
                let name = hash_u32(id ^ if w > 0.0 { 0x51 } else { 0xa3 });
                // Its two sides know of this cut, and nobody after them.
                let sides = near.n;
                near.add(x * w + gap, n * w, self.thin);
                let (out, soft) = self.shoulder::<SOFT>(name, (id, w > 0.0), x * w + gap, -n.y * w, air, 0.5 * half.min_element()).unwrap_or_else(|| ((x * w + gap) * steep, self.edge::<SOFT>(r(name, 25), 0.1, 1.5)));
                let (wall, bend) = (low(side, out, soft), if SOFT { bent(bend, side, out, soft) } else { 0.0 });
                let wall = wall - near.sliver(self.thin) * 2.0 * self.thin;
                let rest = 0.5 * (long - cut * w);
                let mut step = self.stray * self.part * (2.0 * r(name, 1) - 1.0) * 0.75f32.powi(k as i32);
                // A small piece does not stand far out: the gap beside it would be deeper than wide.
                if SOFT { let most = 0.30 * half.min_element().min(rest); step = step.clamp(-most, most) }
                let z = depth + step;
                top = top.top(self.piece::<SOFT>(name, v, mid + n * w * (cut * w + rest), if level { half.with_y(rest) } else { half.with_x(rest) }, z, (wall, bend), k + 1, lean, broken, air, near));
                near.n = sides;
            }
            return top;
        }
        // The front bulges and leans: most a little, some a lot. One or two corners broke off at an angle.
        let d = v - mid;
        let way = |a: u32| Vec2::from_angle(r(id, a) * std::f32::consts::TAU);
        let tilt = way(31) * self.tilt * lean * lerp(0.25, 2.2, r(id, 32).powf(1.6));
        let bulge = self.round * lerp(0.4, 1.8, r(id, 33)) / (half.length() + 0.05);
        let main = d.dot(tilt) - bulge * d.length_squared();
        let (mut front, mut fresh) = (main, 0f32);
        for f in 0..2 {
            if r(id, 41 + f) < 0.62 {
                let chop = (half.min_element() * lerp(0.15, 0.95, r(id, 47 + f)) - d.dot(way(43 + f))) * lerp(0.25, 1.1, r(id, 45 + f)) + main;
                if r(id, 49 + f) < 0.5 { fresh = fresh.max(smoothstep(0.0, 0.02, front - chop)) }
                front = low(front, chop, self.lip * lerp(0.1, 1.2, r(id, 53 + f)));
            }
        }
        Hit { high: depth + low(front, side, (self.lip * lerp(0.3, 1.4, r(id, 34))).max(if SOFT { 0.65 * bend } else { 0.0 })), id, over: 1e3, fresh: fresh * smoothstep(0.0, 0.04, side - front), size: half.min_element() }
    }
}
/// The long joints round a spot. They are the same in all variants, or they would end where two tiles meet.
pub(super) struct Net {
    lines: [Lines; 3],
    joints: [Joints; 3],
    air: Air,
}
pub(super) fn net(same: &Space, p: Vec3, joints: [Joints; 3], open: f32, size: f32, soft: bool) -> Net {
    let gape = 0.25 + 1.75 * smoothstep(-0.35, 0.45, same.fbm(p, size * 1.1, 2, 0.8, 0x78));
    Net { lines: std::array::from_fn(|k| joints[k].round(same, p, open, size)), joints, air: Air { gape, sway: Vec2::from([0x79, 0x7a].map(|salt| if soft { same.fbm(p, size * 0.6, 2, 0.8, salt) } else { 0.0 })) } }
}
/// Several sizes in one wall: the highest of all. What stays well below `beat` is left out.
pub(super) fn heap(s: &Space, p: Vec3, beds: &[Bed], net: &Net, beat: f32) -> Hit {
    let size = beds[0].size;
    let wrap = s.wrap.unwrap_or(Vec2::ZERO);
    let mut parts = vec_of(&net.joints);
    parts[..4].copy_from_slice(&[s.seed, s.variant, wrap.x.to_bits(), wrap.y.to_bits()]);
    let hit = beds.iter().fold(NOTHING, |top, b| {
        let high = top.high.max(beat);
        // A small block never stands this far over its bed.
        if !b.soft && high > b.depth + 6.0 * b.stray + CLOSE * size { return top }
        [parts[16], parts[17], parts[18], parts[19]] = [b.cell.x.to_bits(), b.cell.y.to_bits(), b.cell.z.to_bits(), b.salt];
        top.top(if b.soft { b.wall::<true>(s, p, &net.lines, net.air, tag(&parts), high) } else { b.wall::<false>(s, p, &net.lines, net.air, tag(&parts), high) })
    });
    // Dirt fills the deepest gaps, so there is a ground everywhere.
    let (fill, soft) = if beds[0].soft { (FILL, 0.10) } else { (0.38, 0.12) };
    Hit { high: -low(-hit.high, fill * size, soft * size), ..hit }
}
fn vec_of(joints: &[Joints; 3]) -> [u32; 20] {
    let mut out = [0; 20];
    for (k, j) in joints.iter().enumerate() { out[4 + 4 * k..8 + 4 * k].copy_from_slice(&[j.way[0] as u32, j.way[1] as u32, j.far.to_bits(), j.salt]) }
    out
}
