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
    // Only the remnant of a blow can still be planted in the soil.
    remnant: bool,
    splinter: bool,
    /// Part of a heap that [Blow::From] made.
    smashed: bool,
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
                Some(Piece { params: RockParams { part: i as u32, ..p.clone() }, at: (own - foot) * k, share, heft, middle, corners, out, remnant: false, splinter: false, smashed: false })
            })
            .collect())
    };
    let mut pieces = look(&rock, false)?;
    if pieces.is_empty() {
        return Err(RockError::WornAway);
    }
    let mut rest = pieces.remove(0);
    rest.remnant = true;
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
impl Piece {
    /// What is left of a rock may still be planted: beside later blows it then stands like the ground. Call this once its own fall has moved it.
    pub fn loose(self) -> Piece {
        Piece { remnant: false, ..self }
    }
    /// A piece of a heap that [Blow::From] made. Near such a neighbour each blow settles the heap the careful way it was made, also a
    /// hammer or a saw. Use it for chips that a rock in the ground loses beside a heap. [Struck::smashed] marks all pieces of one hit.
    pub fn smashed(self) -> Piece {
        Piece { smashed: true, ..self }
    }
    pub fn is_smashed(&self) -> bool {
        self.smashed
    }
    /// A small stone from [Struck::splinter]. Its levers describe it alone, not a part of the rock, and it is too small to break again.
    pub fn is_splinter(&self) -> bool {
        self.splinter
    }
}
impl Struck {
    /// Call this before the fall for a blow with [Blow::From], and for any hit on a piece that is smashed, or that has moved and lies in
    /// such a heap. Nothing of it stays planted then, and all its pieces are marked as [Piece::smashed]. Without it one touch can send a
    /// resting block sliding. Leave it out for a rock that still stands in the ground, or the ground pushes it out.
    pub fn smashed(mut self) -> Struck {
        for p in std::iter::once(&mut self.rest).chain(&mut self.pieces) {
            p.smashed = true;
        }
        self
    }
    /// Lets everything fall: first the rest of the rock, then each piece. `blow` is how they are thrown: a plain push in
    /// metres a second, or a [Blow] that drives them apart. `rot` and `shift` place the whole rock's frame in your world; `ground` is the height there.
    /// Pieces bounce off the ground, the rock that is left, and each other.
    /// The fall ends once the heap is supported and quiet, or after nine seconds.
    /// It waits as [Self::fall_with] does, so give it a thread of its own.
    pub fn fall(&self, blow: impl Into<Blow>, rot: Quat, shift: Vec3, ground: impl Fn(f32, f32) -> f32 + Sync, seed: u32) -> (Fall, Vec<Fall>) {
        let (rest, falls, _) = self.fall_with(blow, rot, shift, ground, seed, &[]);
        (rest, falls)
    }

    /// A blow in a heap. Supply every other piece of the same rock, in stable order,
    /// with its current world foot position and rotation. Exclude the part being split.
    /// Keep the original [Piece] alongside its last pose between blows.
    /// A remnant still standing on its foot acts as ground until hit again. If its path has
    /// more than one pose, it has moved: keep it as [Piece::loose]. For a heap that was blown apart
    /// see [Struck::smashed].
    /// **This waits until the whole fall is worked out.** Call it on a thread of its own, or your
    /// game stands still at the blow. Twelve blocks with 20 splinters took roughly a
    /// tenth of a second on a busy Mac, now and then a quarter. A larger heap takes longer.
    ///
    /// As in [Self::fall], `rot` and `shift` place the original rock frame for the
    /// part being split. For a part at `pos` use `shift = pos - rot * part.at`.
    /// The third result holds paths for the neighbours in input order. A single
    /// pose means the neighbour slept through the blow. Play all paths together.
    pub fn fall_with(
        &self,
        blow: impl Into<Blow>,
        rot: Quat,
        shift: Vec3,
        ground: impl Fn(f32, f32) -> f32 + Sync,
        seed: u32,
        neighbours: &[(&Piece, Vec3, Quat)],
    ) -> (Fall, Vec<Fall>, Vec<Fall>) {
        let world = |v: Vec3| rot * v + shift;
        let (push, burst) = match blow.into() {
            Blow::Along(push) => (push, None),
            Blow::From { at, speed } => (Vec3::ZERO, (speed > 0.0 && speed.is_finite() && at.is_finite()).then_some((at, speed.min(blow::MOST)))),
        };
        let heap = self.rest.smashed || neighbours.iter().any(|n| n.0.smashed);
        // Nothing of a rock that is blown apart stays planted. Nor does a block of
        // such a heap: others lean on its body, and would drop onto its real surface.
        // A rock beside the heap that never moved still stands in the ground.
        let holds = burst.is_none() && !self.rest.smashed && self.rest.holds(rot, shift, &ground, false);
        let mut anchors = Vec::new();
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
        if let Some((at, speed)) = burst {
            // Splinters must not change how the blocks fly.
            let stands = bodies.iter().filter(|b| !b.splinter).any(|b| b.corners.iter().map(|c| b.x + b.q * *c).any(|c| c.y < ground(c.x, c.z) + 0.03 * self.rock.size));
            blow::burst(&mut bodies, at, speed, seed, stands);
        }
        // The fixed remnant is absent from the moving bodies. Wake its
        // neighbours too, even for a cut that left no loose fragments.
        let fixed = (holds && !neighbours.is_empty()).then(|| Body::new(&self.rest, Vec3::ZERO, Vec3::ZERO, rot, shift, false));
        let fresh = bodies.len();
        for (slot, &(piece, pos, q)) in neighbours.iter().enumerate() {
            let origin = pos - q * piece.at;
            if piece.remnant && !piece.smashed && piece.holds(q, origin, &ground, true) {
                // Use the original surface, including hollows. A convex body
                // here would seal archways and climb out of the ground.
                anchors.push(contacts::Anchor {
                    slot, pos, rot: q, shift: origin,
                    cuts: piece.params.chops.iter().map(|c| Cell::new(c, self.foot, self.k)).collect(),
                });
                continue;
            }
            let mut body = Body::new(piece, Vec3::ZERO, Vec3::ZERO, q, Vec3::ZERO, holds);
            // Avoid a round trip through the original rock frame. The first
            // pose must agree exactly with the last pose from the previous hit.
            body.x = pos + q * piece.middle;
            body.path[0] = (pos, q);
            body.sleeping = !fixed.as_ref().is_some_and(|r| r.near(&body));
            bodies.push(body);
        }
        let mut paths = tumble(bodies, rot, shift, &ground, self, fresh, &anchors, burst.is_some() || heap);
        let mut old = paths.split_off(fresh);
        for a in anchors {
            old.insert(a.slot, vec![(a.pos, a.rot)]);
        }
        let rest = if holds { vec![(world(self.rest.at), rot)] } else { paths.remove(0) };
        (rest, paths, old)
    }
}
/// A stiff body that touches things with its corners.
#[derive(Clone)]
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
    splinter: bool,
    /// It bounces off the rock it came from.
    off_rock: bool,
    sleeping: bool,
    /// How long it has been quiet, in 240ths of a second.
    calm: f32,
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
        Body { x, q: rot, v, w, mass: p.heft.max(1e-6), middle: p.middle, corners, wrap, inv, reach, splinter: p.splinter, off_rock, sleeping: false, calm: 0.0, path: vec![(x - rot * p.middle, rot)] }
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
    fn inside(&self, p: Vec3, margin: f32, dirs: &[Vec3; WAYS]) -> Option<(f32, Vec3)> {
        let l = p - self.x;
        if l.length_squared() > (self.reach + margin).powi(2) {
            return None;
        }
        let l = self.q.inverse() * l;
        let mut best = (f32::MAX, 0);
        for i in 0..WAYS {
            let d = self.wrap[i] - dirs[i].dot(l);
            if d < -margin {
                return None;
            }
            if d < best.0 {
                best = (d, i);
            }
        }
        Some((best.0, self.q * dirs[best.1]))
    }
}
mod blow;
mod contacts;
mod crumbs;
pub use blow::Blow;
use contacts::tumble;
impl Piece {
    fn holds(&self, rot: Quat, shift: Vec3, ground: &impl Fn(f32, f32) -> f32, neighbour: bool) -> bool {
        // The rest only moves when nothing holds it: does its middle stand over what touches the ground?
        let world = |v: Vec3| rot * v + shift;
        let mut band = 0.03 * self.params.size;
        if neighbour {
            // The old cut remembers the original rock size. A chip can be
            // smaller than that entire band and rest on another stone.
            let mut low = f32::MAX;
            let mut high = f32::MIN;
            let mut touches = false;
            for &corner in &self.corners {
                let p = world(self.at + corner);
                low = low.min(p.y);
                high = high.max(p.y);
                touches |= p.y <= ground(p.x, p.z) + contacts::SKIN;
            }
            if !touches {
                return false;
            }
            band = band.min(0.1 * (high - low));
        }
        let feet: Vec<_> = self.corners.iter().map(|c| world(self.at + *c)).filter(|c| c.y < ground(c.x, c.z) + band).collect();
        let mid = world(self.at + self.middle);
        !feet.is_empty() && (0..16).all(|i| { let d = glam::Vec2::from_angle(i as f32 * 0.3927); feet.iter().map(|q| (q.x - mid.x) * d.x + (q.z - mid.z) * d.y).fold(f32::MIN, f32::max) > -0.02 * self.params.size })
    }

    /// Bakes this piece. It stands on its own foot; put it at `at` to see it where it came from.
    /// Its textures shrink with it, so a texel stays about as large as on the whole rock.
    pub fn generate(&self) -> Result<RockAsset, RockError> {
        generate(&self.params)
    }
}

#[cfg(test)]
mod tests {
    use super::super::bake::{PART_RES, generate, stand_in};
    use super::super::{presets, surface};
    use super::*;

    /// One block of this rock, half a metre wide, has its middle in a deep crack. Coarse grids close the crack, and the bake took the
    /// block for one too small to show.
    #[test]
    fn no_block_of_a_broken_rock_gets_lost() {
        let p = presets().into_iter().find(|p| p.0 == "Granite tor").unwrap().1;
        let p = RockParams { seed: 52, size: 1.26, shape: Vec3::new(1.0, 0.7, 0.7), texture_size: 64, mesh_resolution: 70, lods: 3, ..p };
        let s = p.shatter(12, 3).unwrap();
        // On the whole rock, so another block of the same size doesn't pass.
        let bounds = |at: Vec3, c: &mut dyn Iterator<Item = Vec3>| c.fold((Vec3::MAX, Vec3::MIN), |(a, b), c| (a.min(at + c), b.max(at + c)));
        let mut met = 0;
        for (i, b) in std::iter::once(&s.rest).chain(&s.pieces).enumerate() {
            let known = bounds(b.at, &mut b.corners.iter().copied());
            met += (known.1 - known.0).abs_diff_eq(Vec3::new(0.534, 0.511, 0.353), 0.01) as usize;
            let made = generate(&b.params).unwrap_or_else(|e| panic!("block {i} of {}: {e}", s.pieces.len() + 1));
            for (l, m) in made.lods.iter().enumerate() {
                let own = bounds(made.at, &mut m.mesh.pos.iter().copied());
                let off = (own.0 - known.0).abs().max((own.1 - known.1).abs()).max_element();
                eprintln!("block {i}, level {l}: its box is {:.1} cm off", off * 100.0);
                assert!(off < [0.03, 0.06, 0.06][l], "block {i}, level {l}: {own:?}, the fall has {known:?}");
            }
        }
        assert_eq!(met, 1, "the block that got lost is not among them");
    }
    /// A slab sawn 15 mm thick slips through coarse grids, wherever it lies between their corners.
    #[test]
    fn a_thin_slab_keeps_its_shape_on_every_level() {
        let p = presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1;
        let p = RockParams { texture_size: 64, mesh_resolution: 70, sim_resolution: 80, lods: 3, ..p };
        let mut missed = 0;
        for off in [0.0, 0.004, 0.008, 0.012] {
            let at = Vec3::new(off, p.extent().y * 0.5, 0.0);
            let thin = |s: Struck| { let wide = |b: &Piece| { let x = b.corners.iter().map(|c| c.x); x.clone().fold(f32::MIN, f32::max) - x.fold(f32::MAX, f32::min) }; std::iter::once(s.rest).chain(s.pieces).filter(|b| b.heft > 1e-3).min_by(|a, b| wide(a).total_cmp(&wide(b))).unwrap() };
            let half = p.halve(at, Vec3::X, false, 1).unwrap();
            let right = std::iter::once(half.rest).chain(half.pieces).max_by(|a, b| (a.at.x + a.middle.x).total_cmp(&(b.at.x + b.middle.x))).unwrap();
            let slab = thin(right.params.halve(at + Vec3::X * 0.015, Vec3::X, false, 2).unwrap());
            let (lo, hi) = slab.corners.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), c| (a.min(*c), b.max(*c)));
            assert!(hi.x - lo.x < 0.04, "not a thin slab: {}", hi - lo);

            let (mut f, _, k) = simulate_framed(&slab.params).unwrap();
            let mut all = surface::pieces(&f, PART_RES);
            let ours = all.swap_remove(slab.params.part as usize).pos;
            let others: Vec<Vec3> = all.iter().flat_map(|m| m.pos.iter().copied()).collect();
            f.part_from(&ours, &others);
            // As the bake asks: by the point nearest to the middle, and on the grids it really builds. Below `fine` it only joins corners.
            let mid = ours.iter().sum::<Vec3>() / ours.len() as f32;
            let mid = *ours.iter().min_by(|a, b| a.distance_squared(mid).total_cmp(&b.distance_squared(mid))).unwrap();
            let which = surface::Which::Known(surface::Known { mid, ours: &ours, others: &others });
            let (a, b) = ours.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let fine = (24.0 / (b - a).max_element()) as u32;
            assert!(fine <= 17, "this slab is too small, the bake builds no third grid for it: {fine}");
            let gaps: Vec<usize> = [70, 35, 20].into_iter().enumerate().filter(|(_, r)| surface::extract_part(&f, *r, which).0.idx.is_empty()).map(|g| g.0).collect();
            eprintln!("slab at {off}: grids that miss it: {gaps:?}, fine {fine}");
            missed += gaps.len();
            let first = stand_in(&f, None, which).unwrap();
            let next = stand_in(&f, Some(&first), which).unwrap();
            assert!(next.tris() > 0 && next.tris() < first.tris() / 2, "{} triangles, then {}", first.tris(), next.tris());

            let made = generate(&slab.params).unwrap();
            // Also the levels whose own grid misses the slab.
            assert_eq!(made.lods.len(), 3, "grids {gaps:?} miss the slab");
            for (l, m) in made.lods.iter().enumerate() {
                let own = m.mesh.bounds();
                let off = ((own.1 - own.0) - (hi - lo)).abs().max_element();
                // A grid may lose one of its cells on each side.
                let cell = surface::extract_part(&f, [70, 35, 20][l], which).1 * k.max_element();
                eprintln!("slab, level {l}: its box is {:.1} cm off, two cells are {:.1}", off * 100.0, cell * 200.0);
                assert!(off < 2.0 * cell, "level {l}: {} m, the fall has {}", own.1 - own.0, hi - lo);
            }
        }
        assert!(missed > 0, "every grid saw the slab, so nothing here had to stand in");
    }
}
