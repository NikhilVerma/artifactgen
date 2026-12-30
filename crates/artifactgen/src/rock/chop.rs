//! Parting a finished rock. A chop is a region of the rock with faces that run through solid stone. The rock without the
//! region and the region itself share those faces, so the two always fit back together.
use super::{Carve, RockAsset, RockError, RockField, RockKind, RockParams, bake::simulate_framed, generate};
use crate::mesh::MeshData;
use crate::util::*;
use glam::{Quat, Vec3};
use serde::{Deserialize, Serialize};

/// One face, in metres on the whole rock as it stands on y = 0. The region lies behind it, against `n`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChopFace {
    pub at: Vec3,
    pub n: Vec3,
    /// The region lies on the other side. Two regions that share a face differ only here.
    pub flip: bool,
    /// How uneven the break is, in metres. 0 is a saw cut.
    pub bump: f32,
    /// Width of the broadest bumps in metres.
    pub wave: f32,
    /// Bend of the face, 1 over its radius in metres. Glassy rock breaks along shells.
    pub curve: f32,
    pub seed: u32,
    /// For a face between two pieces of many: the seed of the piece on the far side. Every piece pulls the crack its own
    /// way, so where three of them meet there is neither a gap nor an overlap. 0 for a face on its own.
    pub other: u32,
}
impl Default for ChopFace {
    fn default() -> Self {
        ChopFace { at: Vec3::ZERO, n: Vec3::Y, flip: false, bump: 0.0, wave: 0.2, curve: 0.0, seed: 1, other: 0 }
    }
}
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Chop {
    pub faces: Vec<ChopFace>,
    /// Keep this region and lose the rest. Off: lose the region.
    pub keep: bool,
}

/// The same in field units.
#[derive(Clone)]
pub(super) struct Cell {
    faces: Vec<(ChopFace, f32)>,
    keep: bool,
}
impl Cell {
    pub fn new(c: &Chop, foot: Vec3, k: Vec3) -> Cell {
        let s = 1.0 / (k.x * k.y * k.z).cbrt();
        Cell {
            keep: c.keep,
            faces: c.faces.iter().map(|f| (ChopFace { at: f.at / k + foot, n: (f.n * k).normalize_or(Vec3::Y), bump: f.bump * s, wave: (f.wave * s).max(1e-4), curve: f.curve / s, ..f.clone() }, if f.bump > 0.0 { 0.0 } else { 1.0 })).collect(),
        }
    }
    /// Distance to what stays: positive where this chop took the rock. Then 1 where the nearest face is a saw cut, and
    /// 1 or -1 for the side of the face we are on. A bump on one side must be a dent on the other.
    /// Nothing if this chop cannot matter here, because the surface already lies further out at `now`.
    pub fn d(&self, p: Vec3, now: f32) -> Option<(f32, f32, f32)> {
        // Flat faces first. Bumps are dear, and only the outermost faces need them.
        let flat = |f: &ChopFace| {
            let q = p - f.at;
            let h = q.dot(f.n);
            (h + f.curve * 0.5 * (q - f.n * h).length_squared().min(4.0)) * if f.flip { -1.0 } else { 1.0 }
        };
        const MOST: f32 = 3.0;
        let (mut low, mut high) = (f32::MIN, f32::MIN);
        for (f, _) in &self.faces {
            let v = flat(f);
            low = low.max(v - f.bump * MOST);
            high = high.max(v + f.bump * MOST);
        }
        if (if self.keep { high } else { -low }) < now {
            return None;
        }
        let mut out = (f32::MIN, 0.0, 1.0);
        for (f, sawn) in &self.faces {
            if flat(f) + f.bump * MOST < low {
                continue;
            }
            let q = p - f.at;
            let h = q.dot(f.n);
            let mut v = h + f.curve * 0.5 * (q - f.n * h).length_squared().min(4.0);
            if f.bump > 0.0 && v.abs() < f.bump * 3.0 + 0.1 {
                // Read the bumps on the face itself, so both halves see the same ones.
                let bumps = |u: Vec3, s: u32| 0.9 * noise(u, s) + 0.24 * noise(u * 2.9, s ^ 4) + 0.07 * noise(u * 7.3, s ^ 7) + 0.85 * facets(u * 1.4, 0.04, s ^ 5) + 0.40 * facets(u * 3.7, 0.03, s ^ 6);
                v += f.bump * if f.other == 0 { bumps((p - f.n * h) / f.wave, f.seed) } else { bumps(p / f.wave, f.seed) - bumps(p / f.wave, f.other) };
            }
            if f.flip {
                v = -v;
            }
            if v > out.0 {
                out = (v, *sawn, if f.flip { -1.0 } else { 1.0 });
            }
        }
        Some(if self.keep { out } else { (-out.0, out.1, -out.2) })
    }
}

/// A piece that came off, with the levers that make it. `at` is where it sat: the middle of its foot on the whole rock.
#[derive(Clone)]
pub struct Piece {
    pub params: RockParams,
    pub at: Vec3,
    /// Its share of the volume of the rock that was hit. All shares of one blow add up to 1, but for grit.
    pub share: f32,
    /// Its volume against half the box of the rock. How far it flies and what counts as grit go by this.
    heft: f32,
    /// Its middle and some corners, measured from its foot.
    middle: Vec3,
    corners: Vec<Vec3>,
    /// It broke out of the rock, rather than being part of it that lost its hold.
    out: bool,
}
/// What a blow does: the rock that is left, and everything that came off.
pub struct Struck {
    pub rock: RockParams,
    /// The rock that is left as a piece. Knock away its foot and it can fall too.
    pub rest: Piece,
    pub pieces: Vec<Piece>,
    field: RockField,
    foot: Vec3,
    k: Vec3,
}
/// Where a falling piece is at each 60th of a second: place and turn of its foot.
pub type Fall = Vec<(Vec3, Quat)>;

/// How each stone breaks: unevenness, bend, and how strongly breaks follow the beds.
fn habit(k: RockKind) -> (f32, f32, f32) {
    match k {
        RockKind::Granite => (0.075, 0.0, 0.0),
        RockKind::Sandstone => (0.050, 0.0, 0.5),
        RockKind::Limestone => (0.042, 0.35, 0.45),
        RockKind::Basalt => (0.042, 0.6, 0.0),
        RockKind::Slate => (0.018, 0.0, 0.95),
        RockKind::Quartzite => (0.035, 0.9, 0.0),
    }
}
/// Turns a direction towards the nearest weak plane of the rock.
fn weak(dir: Vec3, beds: Vec3, pull: f32) -> Vec3 {
    let c = dir.dot(beds);
    if c.abs() > 0.5 { dir.lerp(beds * c.signum(), pull).normalize_or(dir) } else { (dir - beds * c * pull).normalize_or(dir) }
}
/// Planes halfway between spots: the pieces they part fill the space without gaps. Beds pull the pieces flat.
fn part(spots: &[Vec3], size: f32, kind: RockKind, beds: Vec3, seed: u32) -> Vec<Vec<ChopFace>> {
    let (bump, _, pull) = habit(kind);
    (0..spots.len())
        .map(|i| {
            (0..spots.len())
                .filter(|j| *j != i)
                .map(|j| {
                    let (a, b) = (i.min(j), i.max(j));
                    // Distance counts more across the beds, so more faces run along them. The same yardstick for every
                    // pair keeps the pieces tight.
                    let v = spots[b] - spots[a];
                    let v = v + beds * v.dot(beds) * pull * pull * 9.0;
                    let far = v.length().max(1e-6);
                    let own = |i: usize| hash_u32(seed ^ i as u32 ^ 0x77) | 1;
                    ChopFace { at: (spots[a] + spots[b]) * 0.5, n: v / far, flip: i > j, bump: bump * size * 0.75 * size / far, wave: size * 0.55, curve: 0.0, seed: own(a), other: own(b) }
                })
                .collect()
        })
        .collect()
}

impl RockParams {
    /// Shape this rock to an outline. The box keeps the outline's looks; call `in_box` after this for another one.
    pub fn carved(self, carve: Carve, size: f32) -> RockParams {
        RockParams { shape: carve.outline.shape(), size, upright: true, flat_back: false, carve: Some(carve), ..self }
    }
    /// A hammer blow. `at` is the spot that was hit and `dir` the way the hammer moved, in metres on the whole rock as it
    /// stands on y = 0. `size` is how wide a piece it takes. Works again and again on what is left.
    pub fn strike(&self, at: Vec3, dir: Vec3, size: f32, seed: u32) -> Result<Struck, RockError> {
        let (f, foot, k) = simulate_framed(self)?;
        let mut rng = Rng::new(seed as u64 ^ 0xb10e);
        let (bump, bend, pull) = habit(self.kind);
        let to = |p: Vec3| p / k + foot;
        // Hit the skin itself, even if the caller's spot is a little off.
        let mut p = to(at);
        for _ in 0..12 {
            p -= f.coarse_normal(p) * f.coarse(p) * 0.8;
        }
        let at = (p - foot) * k;
        let out = (f.coarse_normal(p) / k).normalize_or(-dir);
        let beds = (f.bed_normal / k).normalize_or(Vec3::Y);
        // The crack runs in, then turns along the surface, so it leaves a flake wider than deep. At an edge it takes the corner.
        let down = weak((-out * 1.1 + dir.normalize_or(-out) * 0.5 + rng.dir() * 0.18).normalize(), beds, pull);
        let deep = size * rng.range(0.26, 0.42);
        let seed0 = rng.u32();
        let mut faces = vec![ChopFace { at: at + down * deep, n: down, flip: false, bump: bump * size, wave: size * 0.6, curve: bend / size, seed: seed0, other: 0 }];
        let (u, v) = basis(-down);
        let sides = 4 + rng.int(3);
        let turn = rng.range(0.0, 6.283);
        for i in 0..sides {
            let a = turn + (i as f32 + rng.range(-0.28, 0.28)) / sides as f32 * std::f32::consts::TAU;
            let side = u * a.cos() + v * a.sin();
            // Sides open outwards, or the piece could not leave.
            // On a broad face the crack runs shallow, so the hollow is a bowl and not a box.
            let n = weak((side + down * rng.range(0.7, 2.2)).normalize(), beds, pull * 0.8);
            faces.push(ChopFace { at: at + side * size * rng.range(0.34, 0.66), n, flip: false, bump: bump * size * 1.25, wave: size * rng.range(0.28, 0.5), curve: bend * 0.6 / size, seed: rng.u32(), other: 0 });
        }
        let chunk = Chop { faces, keep: true };
        let mut rock = self.clone();
        rock.part = 0;
        rock.chops.push(Chop { keep: false, ..chunk.clone() });
        // The flake itself often snaps on the way out.
        let n = if self.kind == RockKind::Slate { 2 + rng.int(3) } else { 1 + rng.int(3) };
        let spots: Vec<Vec3> = (0..n).map(|_| { let q = rng.disc() * size * 0.42; at + u * q.x + v * q.y + down * deep * rng.range(0.0, 0.7) }).collect();
        let bits = part(&spots, size, self.kind, beds, rng.u32());
        let mut wish = vec![];
        for b in bits {
            let mut q = RockParams { part: 0, ..self.clone() };
            q.chops.push(chunk.clone());
            if !b.is_empty() {
                q.chops.push(Chop { faces: b, keep: true });
            }
            wish.push(q);
        }
        settle(self, rock, wish)
    }
    /// Breaks the whole rock into about `count` pieces that fit together. The first and largest comes back as `rock`.
    pub fn shatter(&self, count: usize, seed: u32) -> Result<Struck, RockError> {
        let (f, foot, k) = simulate_framed(self)?;
        let mut rng = Rng::new(seed as u64 ^ 0x5a77);
        let beds = (f.bed_normal / k).normalize_or(Vec3::Y);
        let e = self.extent();
        let mut spots: Vec<Vec3> = vec![];
        // Spots inside the stone, kept apart. Pieces vary in size because the spots do not form a grid.
        let mut gap = 0.9 * (e.x * e.y * e.z / count.max(2) as f32).cbrt();
        let mut tries = 0;
        while spots.len() < count.clamp(2, 40) && tries < 60_000 {
            tries += 1;
            if tries % 400 == 0 {
                gap *= 0.9;
            }
            let q = Vec3::new(rng.f() - 0.5, rng.f(), rng.f() - 0.5) * e;
            if f.coarse(q / k + foot) < -0.01 && spots.iter().all(|s| s.distance(q) > gap * rng.range(0.6, 1.1)) {
                spots.push(q);
            }
        }
        let size = (e.x * e.y * e.z / spots.len().max(1) as f32).cbrt();
        let mut wish: Vec<RockParams> = part(&spots, size, self.kind, beds, rng.u32()).into_iter().map(|b| { let mut q = RockParams { part: 0, ..self.clone() }; q.chops.push(Chop { faces: b, keep: true }); q }).collect();
        if wish.is_empty() {
            return Err(RockError::WornAway);
        }
        let first = wish.remove(0);
        settle(self, first, wish)
    }
    /// Parts the rock along one plane, in metres on the whole rock. `rough` breaks it, otherwise a saw goes through.
    pub fn halve(&self, at: Vec3, n: Vec3, rough: bool, seed: u32) -> Result<Struck, RockError> {
        let bump = if rough { habit(self.kind).0 * self.size * 0.45 } else { 0.0 };
        let face = ChopFace { at, n: n.normalize_or(Vec3::X), flip: false, bump, wave: self.size * 0.3, curve: 0.0, seed, other: 0 };
        let (mut a, mut b) = (self.clone(), self.clone());
        a.chops.push(Chop { faces: vec![face.clone()], keep: true });
        b.chops.push(Chop { faces: vec![ChopFace { flip: true, ..face }], keep: true });
        settle(self, a, vec![b])
    }
}
/// Looks at each wish: which loose parts it falls into, how big they are, and where they sit. Nothing vanishes unless it is dust.
fn settle(before: &RockParams, rock: RockParams, wish: Vec<RockParams>) -> Result<Struck, RockError> {
    // The levers still describe the whole rock, so parts that left long ago show up again. Only count what lies inside
    // the part that was hit.
    let (f, _, k) = simulate_framed(before)?;
    let old = super::surface::pieces(&f, super::bake::PART_RES).into_iter().nth(before.part as usize).ok_or(RockError::WornAway)?;
    let full = { let e = before.extent(); e.x * e.y * e.z * 0.5 };
    let all = volume(&old, k).max(f32::MIN_POSITIVE);
    let look = |p: &RockParams, out: bool| -> Result<Vec<Piece>, RockError> {
        let (f, foot, _) = simulate_framed(p)?;
        Ok(super::surface::pieces(&f, super::bake::PART_RES)
            .into_iter()
            .enumerate()
            .filter_map(|(i, m)| {
                let own = volume(&m, k);
                let (share, heft) = (own / all, own / full);
                // Smaller than this is grit.
                if heft < 3e-5 || !within(&m, &old, &f) {
                    return None;
                }
                let (lo, hi) = m.bounds();
                let own = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
                let middle = (m.pos.iter().sum::<Vec3>() / m.pos.len() as f32 - own) * k;
                // The outermost point in each direction: enough corners to roll on.
                let corners = (0..90).map(|i| { let y = 1.0 - (i as f32 + 0.5) / 45.0; let a = i as f32 * 2.399_963; let d = Vec3::new((1.0 - y * y).sqrt() * a.cos(), y, (1.0 - y * y).sqrt() * a.sin()); (*m.pos.iter().max_by(|a, b| a.dot(d).total_cmp(&b.dot(d))).unwrap() - own) * k }).collect();
                Some(Piece { params: RockParams { part: i as u32, ..p.clone() }, at: (own - foot) * k, share, heft, middle, corners, out })
            })
            .collect())
    };
    let mut pieces = look(&rock, false)?;
    if pieces.is_empty() {
        return Err(RockError::WornAway);
    }
    let rest = pieces.remove(0);
    for w in &wish {
        pieces.extend(look(w, true)?);
    }
    pieces.sort_by(|a, b| b.share.total_cmp(&a.share));
    let (field, foot, k) = simulate_framed(&rest.params)?;
    Ok(Struck { rock: rest.params.clone(), rest, pieces, field, foot, k })
}
/// Cubic metres.
fn volume(m: &MeshData, k: Vec3) -> f32 {
    m.idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| (m.pos[i as usize] - m.pos[0]) * k); a.dot(b.cross(c)) / 6.0 }).sum()
}
/// Does this part lie inside the older one? A few spots just under its skin vote.
fn within(m: &MeshData, old: &MeshData, f: &RockField) -> bool {
    let n = m.tris();
    let mut vote = 0i32;
    for i in 0..9 {
        let t = &m.idx[(i * n / 9) * 3..][..3];
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]);
        let q = (a + b + c) / 3.0 - (b - a).cross(c - a).normalize_or(Vec3::Y) * 0.012;
        if f.coarse(q) > 0.0 {
            continue;
        }
        // Count how often a ray from here leaves the old part.
        let ray = Vec3::new(0.5377, 0.8339, 0.1231).normalize();
        let hits = old.idx.chunks_exact(3).filter(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| old.pos[i as usize]); let (e1, e2) = (b - a, c - a); let h = ray.cross(e2); let d = e1.dot(h); if d.abs() < 1e-14 { return false } let s = q - a; let u = s.dot(h) / d; let w = s.cross(e1); let v = ray.dot(w) / d; u >= 0.0 && v >= 0.0 && u + v <= 1.0 && e2.dot(w) / d > 0.0 }).count();
        vote += if hits % 2 == 1 { 1 } else { -1 };
    }
    vote >= 0
}
impl Struck {
    /// Lets everything fall: first the rest of the rock, then each piece. `push` is how the blow throws the pieces, in
    /// metres a second. `rot` and `shift` place the whole rock's frame in your world; `ground` is the height there.
    /// Pieces bounce off the ground, the rock that is left, and each other. They may roll for up to six seconds. What still
    /// creeps in a heap then slows down to a stop over the last one and a half. Only a piece that nothing carries yet falls
    /// on, for up to three seconds more.
    pub fn fall(&self, push: Vec3, rot: Quat, shift: Vec3, ground: impl Fn(f32, f32) -> f32 + Sync, seed: u32) -> (Fall, Vec<Fall>) {
        // The rest only moves when nothing holds it: does its middle stand over what touches the ground?
        let world = |v: Vec3| rot * v + shift;
        let foot = |p: &Piece| -> Vec<Vec3> { p.corners.iter().map(|c| world(p.at + *c)).filter(|c| c.y < ground(c.x, c.z) + 0.03 * self.rock.size).collect() };
        let feet = foot(&self.rest);
        let mid = world(self.rest.at + self.rest.middle);
        let holds = !feet.is_empty() && (0..16).all(|i| { let d = glam::Vec2::from_angle(i as f32 * 0.3927); feet.iter().map(|q| (q.x - mid.x) * d.x + (q.z - mid.z) * d.y).fold(f32::MIN, f32::max) > -0.02 * self.rock.size });
        let mut bodies: Vec<Body> = vec![];
        if !holds {
            bodies.push(Body::new(&self.rest, Vec3::ZERO, Vec3::ZERO, rot, shift, false));
        }
        for (i, p) in self.pieces.iter().enumerate() {
            let mut rng = Rng::new((seed ^ (i as u32 * 7919)) as u64);
            // Light pieces fly, heavy ones only slide off.
            let v = if p.out { push * (0.0008 / p.heft.max(1e-5)).powf(0.25).clamp(0.25, 1.4) * rng.range(0.6, 1.2) + rng.dir() * push.length() * 0.25 } else { Vec3::ZERO };
            let spin = if p.out { rng.dir() * push.length() * 3.0 } else { Vec3::ZERO };
            bodies.push(Body::new(p, v, spin, rot, shift, p.out && holds));
        }
        let mut paths = tumble(bodies, rot, shift, &ground, self);
        let rest = if holds { vec![(world(self.rest.at), rot)] } else { paths.remove(0) };
        (rest, paths)
    }
}
/// A stiff body that touches things with its corners.
struct Body {
    x: Vec3,
    q: Quat,
    v: Vec3,
    w: Vec3,
    mass: f32,
    middle: Vec3,
    corners: Vec<Vec3>,
    /// How far it reaches along each of the directions in `ways`: a snug convex wrap.
    wrap: [f32; WAYS],
    inv: Vec3,
    reach: f32,
    /// It bounces off the rock it came from.
    off_rock: bool,
    calm: u32,
    /// The last step in which the ground or the rock bore it, straight or through other pieces.
    held: i32,
    /// How much of its motion is left while it comes to rest: 1 is all, 0 lies still.
    left: f32,
    path: Fall,
}
const WAYS: usize = 42;
fn way(i: usize) -> Vec3 {
    let y = 1.0 - (i as f32 + 0.5) / (WAYS / 2) as f32;
    let a = i as f32 * 2.399_963;
    let r = (1.0 - y * y).max(0.0).sqrt();
    Vec3::new(r * a.cos(), y, r * a.sin())
}
impl Body {
    fn new(p: &Piece, v: Vec3, w: Vec3, rot: Quat, shift: Vec3, off_rock: bool) -> Body {
        let corners: Vec<Vec3> = p.corners.iter().map(|c| *c - p.middle).collect();
        let reach = corners.iter().map(|c| c.length()).fold(1e-3, f32::max);
        // A box of the same size turns about the same way.
        let (lo, hi) = corners.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), c| (a.min(*c), b.max(*c)));
        let e = (hi - lo) * (hi - lo) / 12.0;
        let inv = 1.0 / Vec3::new(e.y + e.z, e.x + e.z, e.x + e.y).max(Vec3::splat(reach * reach * 0.03));
        let wrap = std::array::from_fn(|i| corners.iter().map(|c| c.dot(way(i))).fold(f32::MIN, f32::max));
        let x = rot * (p.at + p.middle) + shift;
        Body { x, q: rot, v, w, mass: p.heft.max(1e-6), middle: p.middle, corners, wrap, inv, reach, off_rock, calm: 0, held: -1000, left: 1.0, path: vec![(x - rot * p.middle, rot)] }
    }
    fn turn(&self, l: Vec3) -> Vec3 {
        self.q * ((self.q.inverse() * l) * self.inv)
    }
    /// How easily a push along `n` at arm `r` moves it, per unit of mass.
    fn give(&self, r: Vec3, n: Vec3) -> f32 {
        (1.0 + self.turn(r.cross(n)).cross(r).dot(n)) / self.mass
    }
    fn knock(&mut self, r: Vec3, push: Vec3) {
        self.v += push / self.mass;
        self.w += self.turn(r.cross(push)) / self.mass;
    }
    fn speed(&self, r: Vec3) -> Vec3 {
        self.v + self.w.cross(r)
    }
    /// How deep a point sits in the wrap, and the way out.
    fn inside(&self, p: Vec3, dirs: &[Vec3; WAYS]) -> Option<(f32, Vec3)> {
        let l = p - self.x;
        if l.length_squared() > self.reach * self.reach {
            return None;
        }
        let l = self.q.inverse() * l;
        let mut best = (f32::MAX, 0);
        for i in 0..WAYS {
            let d = self.wrap[i] - dirs[i].dot(l);
            if d <= 0.0 {
                return None;
            }
            if d < best.0 {
                best = (d, i);
            }
        }
        Some((best.0, self.q * dirs[best.1]))
    }
}
/// The knock that stops two things from closing in on each other, with friction.
fn knock(vc: Vec3, n: Vec3, give: impl Fn(Vec3) -> f32) -> Option<Vec3> {
    let vn = vc.dot(n);
    if vn >= 0.0 {
        return None;
    }
    let back = if vn < -0.4 { 0.22 } else { 0.0 };
    let j = -(1.0 + back) * vn / give(n);
    let slide = vc - n * vn;
    let t = slide.normalize_or_zero();
    let jt = if t == Vec3::ZERO { 0.0 } else { (slide.length() / give(t)).min(0.65 * j) };
    Some(n * j - t * jt)
}
fn tumble(mut b: Vec<Body>, rot0: Quat, shift: Vec3, ground: &(impl Fn(f32, f32) -> f32 + Sync), rock: &Struck) -> Vec<Fall> {
    use rayon::prelude::*;
    let dirs: [Vec3; WAYS] = std::array::from_fn(way);
    let n = b.len();
    // Pieces fit into each other at the start, and hollow ones always seem to overlap a little. Only what goes deeper counts.
    let mut slack = vec![0f32; n * n];
    for i in 0..n {
        for j in 0..n {
            if i != j {
                slack[i * n + j] = b[i].corners.iter().filter_map(|c| b[j].inside(b[i].x + b[i].q * *c, &dirs)).map(|h| h.0).fold(0.0, f32::max);
            }
        }
    }
    let dt = 1.0 / 240.0;
    // Seconds in which the fall fades out, once it does. Until then every piece goes at full speed.
    let mut fade = 0.0;
    for step in 1..=240 * 9 {
        // The ground and the rock that stays: each piece for itself.
        b.par_iter_mut().for_each(|b| {
            if b.calm > 50 && fade == 0.0 || b.left <= 0.0 {
                b.held = step;
                return;
            }
            // A piece that comes to rest has slower and slower time of its own.
            let pace = b.left * b.left;
            let dt = dt * pace;
            b.v.y -= 9.81 * dt;
            b.x += b.v * dt;
            b.q = (Quat::from_scaled_axis(b.w * dt) * b.q).normalize();
            let (mut deepest, mut shove) = (0f32, Vec3::ZERO);
            for i in 0..b.corners.len() {
                let r = b.q * b.corners[i];
                let at = b.x + r;
                let mut hit = (ground(at.x, at.z) - at.y, Vec3::Y);
                if b.off_rock {
                    // The rock is a distance field, so a corner knows at once how deep it is and which way is out.
                    let l = (rot0.inverse() * (at - shift)) / rock.k + rock.foot;
                    if l.abs().max_element() < 1.2 {
                        let d = -rock.field.coarse(l) * rock.k.min_element();
                        // Give it room at the start: it still sits in its own hole.
                        let room = 0.012 * rock.rock.size * (1.0 - step as f32 / 120.0).max(0.0);
                        if d - room > hit.0 {
                            hit = (d - room, rot0 * (rock.field.coarse_normal(l) / rock.k).normalize_or(Vec3::Y));
                        }
                    }
                }
                if hit.0 <= 0.0 {
                    continue;
                }
                if hit.1.y > 0.2 {
                    b.held = step;
                }
                if hit.0 > deepest {
                    deepest = hit.0;
                    shove = hit.1 * hit.0;
                }
                if let Some(p) = knock(b.speed(r), hit.1, |d| b.give(r, d)) {
                    b.knock(r, p);
                }
            }
            b.x += shove.clamp_length_max(b.reach * 0.2) * 0.4 * pace;
            if deepest > 0.0 {
                // Soil gives a little and takes the last of the roll.
                b.w *= 1.0 - 2.5 * dt;
                b.v *= 1.0 - 0.6 * dt;
            }
        });
        // Then piece against piece.
        for i in 0..n {
            for j in 0..n {
                if i == j || (b[i].calm > 50 && b[j].calm > 50 && fade == 0.0) || (b[i].left <= 0.0 && b[j].left <= 0.0) || b[i].x.distance(b[j].x) > b[i].reach + b[j].reach {
                    continue;
                }
                let mut worst: Option<(f32, Vec3, Vec3)> = None;
                for k in 0..b[i].corners.len() {
                    let at = b[i].x + b[i].q * b[i].corners[k];
                    let Some((d, way)) = b[j].inside(at, &dirs) else { continue };
                    let d = d - slack[i * n + j] - 0.001;
                    if d > 0.0 && worst.is_none_or(|w| d > w.0) {
                        worst = Some((d, way, at));
                    }
                }
                let Some((d, way, at)) = worst else { continue };
                // The lower one passes on when it was last borne itself. So two that fall together never bear each other.
                if way.y > 0.2 {
                    b[i].held = b[i].held.max(b[j].held);
                } else if way.y < -0.2 {
                    b[j].held = b[j].held.max(b[i].held);
                }
                let (ri, rj) = (at - b[i].x, at - b[j].x);
                if let Some(p) = knock(b[i].speed(ri) - b[j].speed(rj), way, |d| b[i].give(ri, d) + b[j].give(rj, d)) {
                    b[i].knock(ri, p);
                    b[j].knock(rj, -p);
                    if b[i].v.length().max(b[j].v.length()) > 0.15 {
                        (b[i].calm, b[j].calm) = (0, 0);
                    }
                }
                let part = b[j].mass / (b[i].mass + b[j].mass);
                let out = way * d.min(0.02 * rock.rock.size) * 0.3;
                let (pi, pj) = (b[i].left * b[i].left, b[j].left * b[j].left);
                b[i].x += out * part * pi;
                b[j].x -= out * (1.0 - part) * pj;
            }
        }
        for b in &mut b {
            b.w = b.w.clamp_length_max(25.0);
            b.calm = if b.v.length() < 0.07 && b.w.length() * b.reach < 0.07 { b.calm + 1 } else if b.calm > 50 { b.calm } else { 0 };
            if fade > 0.0 {
                let borne = (step - b.held) as f32 * b.left * b.left <= 24.0;
                let slow = b.v.length().max(b.w.length() * b.reach) < 0.3 || step > 240 * 15 / 2;
                if !borne {
                    b.left = 1.0;
                } else if b.left < 1.0 || slow {
                    b.left = (b.left - 1.0 / (240.0 * fade)).max(0.0);
                }
                if b.left <= 0.0 {
                    (b.v, b.w) = (Vec3::ZERO, Vec3::ZERO);
                }
            }
            if step % 4 == 0 {
                b.path.push((b.x - b.q * b.middle, b.q));
            }
        }
        if step % 4 == 0 && b.iter().all(|b| b.left <= 0.0) {
            break;
        }
        // Calm pieces need only a moment. A heap in which some creep on gets the last second and a half of its six.
        if fade == 0.0 {
            fade = if b.iter().all(|b| b.calm > 50) { 0.5 } else if step == 240 * 9 / 2 { 1.5 } else { 0.0 };
        }
    }
    b.into_iter().map(|b| b.path).collect()
}
impl Piece {
    /// Bakes this piece. It stands on its own foot; put it at `at` to see it where it came from.
    /// Its textures shrink with it, so a texel stays about as large as on the whole rock.
    pub fn generate(&self) -> Result<RockAsset, RockError> {
        generate(&self.params)
    }
}
