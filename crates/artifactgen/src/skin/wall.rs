//! Pieces of real wall: stones that turn the corner, battlements, an arch, a broken end, and the blocks that fell off.
use super::{Growth, chip::chip, piece::*, ruin::*, space::Space, stuff::*};
use crate::mesh::MeshData;
use crate::rock::bake::smooth_shaded;
use crate::util::*;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[cfg(test)]
#[path = "seat.rs"]
mod seat;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WallParams {
    pub masonry: Masonry,
    pub growth: Growth,
    /// Length (x), height and thickness (z) in metres. It stands on y = 0 and starts at x = 0.
    pub size: Vec3,
    pub battlements: bool,
    /// Width and height of a round-topped opening in the middle.
    pub arch: Option<Vec2>,
    /// How much of the far end has fallen, 0..1.
    pub broken: f32,
    pub seed: u32,
    pub texture_size: u32,
    /// Triangles of the finest level.
    pub triangles: u32,
    pub lods: u32,
}
impl Default for WallParams {
    fn default() -> Self {
        WallParams { masonry: Masonry::default(), growth: Growth { moss: 0.3, ..Default::default() }, size: Vec3::new(4.0, 3.0, 0.6), battlements: false, arch: None, broken: 0.0, seed: 1, texture_size: 2048, triangles: 40_000, lods: 4 }
    }
}
struct Wall<'a> {
    p: &'a WallParams,
    /// Along the top: start and end of each raised part.
    teeth: Vec<(f32, f32)>,
    /// Height of the walk between them.
    walk: f32,
    /// Middle and radius of the arch, and the height where it starts to bend.
    arch: Option<(f32, f32, f32)>,
    ring: f32,
}
impl Wall<'_> {
    fn new(p: &WallParams) -> Wall<'_> {
        let s = p.size;
        let (mut teeth, mut walk) = (vec![], s.y);
        if p.battlements {
            let tall = (s.y * 0.28).clamp(0.35, 0.95);
            walk = s.y - tall;
            let n = ((s.x / (tall * 1.75)).round() as usize).max(1);
            let step = s.x / n as f32;
            teeth = (0..n).map(|i| { let c = (i as f32 + 0.5) * step; (c - step * 0.31, c + step * 0.31) }).collect();
        }
        let arch = p.arch.map(|a| { let r = (a.x * 0.5).clamp(0.2, s.x * 0.45); (s.x * 0.5, r, (a.y - r).min(walk - r - 0.3).max(0.0)) });
        Wall { p, teeth, walk, arch, ring: (p.masonry.block.y * 1.5).clamp(0.16, 0.42) }
    }
    /// Distance to the plain shape.
    fn plain(&self, p: Vec3) -> f32 {
        let s = self.p.size;
        let half = Vec3::new(s.x, self.walk, s.z) * 0.5;
        let mut d = boxed(p, Vec3::new(half.x, half.y, 0.0), half);
        for (a, b) in &self.teeth {
            let h = Vec3::new((b - a) * 0.5, (s.y - self.walk) * 0.5 + 0.1, half.z);
            d = d.min(boxed(p, Vec3::new((a + b) * 0.5, s.y - h.y, 0.0), h));
        }
        if let Some((x, r, y)) = self.arch {
            let q = Vec2::new(p.x - x, p.y - y);
            d = d.max(-if q.y > 0.0 { q.length() - r } else { q.x.abs() - r });
        }
        d
    }
    /// The upright outer edges, as x and whether the wall lies to the right of it.
    fn ends(&self, y: f32) -> Vec<(f32, bool)> {
        let mut e = if y > self.walk && !self.teeth.is_empty() { self.teeth.iter().flat_map(|t| [(t.0, true), (t.1, false)]).collect() } else { vec![(0.0, true), (self.p.size.x, false)] };
        if let Some((x, r, top)) = self.arch && y < top { e.extend([(x - r, false), (x + r, true)]) }
        e
    }
    fn spot(&self, s: &Space, p: Vec3, hint: Option<Vec3>) -> Spot {
        let e = 0.004;
        let g = |d: Vec3| self.plain(p + d * e) - self.plain(p - d * e);
        let out = Vec3::new(g(Vec3::X), g(Vec3::Y), g(Vec3::Z)).normalize_or(Vec3::Z);
        let gone = hint.is_some_and(|_| self.p.broken > 0.0 && self.plain(p) < -0.045);
        let see = if gone { hint.unwrap() } else { out };
        let t = self.p.size.z * 0.5;
        let front = if p.z >= 0.0 { 1.0 } else { -1.0 };
        let mut q = Spot { p, n: see, uv: Vec2::ZERO, edge: 9.0, nook: 9.0, corner: None, open: 1.0, drip: 0.0, high: p.y, stone: None };
        let ends = self.ends(p.y);
        let near = |x: f32| ends.iter().copied().filter(|e| (x - e.0) * if e.1 { 1.0 } else { -1.0 } > -0.05).min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()));
        let name = |x: f32| hash3((x * 64.0) as i32, front as i32, 0, 0x5151);
        let m = &self.p.masonry;
        if out.z.abs() > 0.7 || gone {
            q.uv = Vec2::new(p.x * front, p.y);
            if let Some((x, _)) = near(p.x) {
                q.corner = ((p.x - x).abs() < 1.2).then_some((name(x), (p.x - x).abs(), true));
                q.edge = (p.x - x).abs();
            }
            if !gone { q.n = Vec3::Z * front }
            q.edge = q.edge.min((self.top(p.x) - p.y).abs());
        } else if out.x.abs() > 0.7 && self.arch.is_none_or(|a| p.y < a.2 || (p.x - a.0).abs() > a.1 + 0.1) {
            q.uv = Vec2::new(p.z + 17.0, p.y);
            let x = near(p.x).map_or(0.0, |e| e.0);
            q.corner = Some((name(x), t - p.z.abs(), false));
            q.edge = t - p.z.abs();
            q.n = Vec3::X * out.x.signum();
        } else if out.y > 0.7 {
            // The top: one stone deep, laid side by side.
            q.uv = Vec2::new(p.x, p.z);
            let (id, a, b) = s.stretch(p.x, m.block.x * 1.25, 0.5, 0.0, 77, 0x2b, true, true);
            q.stone = Some(Block { id, d: (p.x - a).min(b - p.x), at: Vec2::new((p.x - a) / (b - a) * 2.0 - 1.0, p.z / t), mid: Vec2::new((a + b) * 0.5, p.y) });
            q.edge = t - p.z.abs();
            q.n = Vec3::Y;
        }
        q.drip = 0.7 * (-(self.top(p.x) - p.y).max(0.0) / 0.9).exp() * (1.0 - q.n.y.max(0.0));
        // Wedge stones round the arch, the same on the face and inside.
        if let Some((x, r, y)) = self.arch {
            let v = Vec2::new(p.x - x, p.y - y);
            let l = v.length();
            if v.y > 0.0 && l > r - 0.08 && l < r + self.ring {
                let n = ((std::f32::consts::PI * r / (m.block.y * 1.15)).round() as i32) | 1;
                let a = v.y.atan2(v.x) / std::f32::consts::PI * n as f32;
                let k = (a.floor() as i32).clamp(0, n - 1);
                let side = (a - k as f32).min(k as f32 + 1.0 - a) * std::f32::consts::PI * l / n as f32;
                let inside = out.z.abs() < 0.7;
                let end = if inside { t - p.z.abs() } else { r + self.ring - l };
                q.stone = Some(Block { id: hash3(k, front as i32, 0, 0xa7c4), d: side.min(if inside { 9.0 } else { end }), at: Vec2::new((a - k as f32) * 2.0 - 1.0, (l - r) / self.ring * 2.0 - 1.0), mid: Vec2::new(x, y + r) });
                q.edge = if inside { end } else { l - r };
                if inside { q.n = Vec3::new(-v.x, -v.y, 0.0) / l; q.uv = Vec2::new(a * 0.2, p.z) }
            } else if q.stone.is_none() && v.y > 0.0 && l >= r + self.ring && l < r + self.ring + 0.5 {
                let b = m.block(s, &q);
                q.stone = Some(Block { d: b.d.min(l - r - self.ring), ..b });
            }
        }
        q
    }
    fn top(&self, x: f32) -> f32 {
        if self.teeth.is_empty() || self.teeth.iter().any(|t| x > t.0 && x < t.1) { self.p.size.y } else { self.walk }
    }
    /// The stones of the two faces, for the wall to come down in.
    fn face(&self, s: &Space, p: Vec3) -> Option<Block> {
        (self.plain(p) < 0.03).then(|| self.p.masonry.block(s, &self.spot(s, p, None)))
    }
    fn laid<'a>(&self, face: &'a (dyn Fn(&Space, Vec3) -> Option<Block> + Sync)) -> Laid<'a> {
        Laid { size: self.p.size, block: self.p.masonry.block, mortar: self.p.masonry.mortar, arch: self.arch.map(|a| (Vec2::new(a.0, a.2), a.1 + self.ring)), face }
    }
}
/// Fine enough to give each joint a shadow of its own.
fn grain(p: &WallParams) -> f32 {
    (p.size.x * p.size.y / 45_000.0).sqrt().max(0.010).min(p.masonry.block.y * 0.16)
}
pub fn generate_wall(p: &WallParams) -> Piece {
    come_down(p).0
}
/// The wall and the stones it lost.
pub(crate) fn come_down(p: &WallParams) -> (Piece, Vec<Loose>) {
    let clock = Clock::start();
    let w = Wall::new(p);
    let m = &p.masonry;
    let cell = grain(p);
    let s = Space::solid(p.seed, cell * 2.0);
    let face = |s: &Space, v: Vec3| w.face(s, v);
    let laid = w.laid(&face);
    let ruin = (p.broken > 0.0).then(|| Ruin::fall(&laid, &s, p.broken, p.seed));
    // Between two broken stones the packing sits back this far.
    let (gap, back) = ((m.block.y * 0.06).clamp(0.006, 0.014), (m.block.y * 0.22).clamp(0.015, 0.05));
    let deep = m.block.y * 0.35 + 0.03;
    let solid = |v: Vec3| {
        let d = w.plain(v);
        if d.abs() > deep + cell * 2.0 && !(d < 0.0 && p.broken > 0.0) { return d }
        let q = w.spot(&s, v, None);
        let mut d = if d.abs() > deep + cell * 2.0 { d } else { d - m.at(&s, &q).height };
        if let Some(r) = &ruin {
            let far = r.dist(v);
            // A stone that stands keeps its own shape up to its joints. Only the skin of the break is opened, never the inside.
            let edge = match laid.owner(&s, v) {
                Some(o) if r.stands(v) => (gap - o.d).min(back + far),
                Some(o) => gap + o.d.max(far - cell),
                None => far,
            };
            let big = m.block.y.min(0.2);
            d = d.max(if far.abs() > back + big { far } else { edge + s.facets(v, Vec3::splat(big * 0.7), 0.05, 92) * big * 0.16 + s.fbm(v, big * 0.4, 3, 0.7, 98) * big * 0.05 });
        }
        d.max(-v.y)
    };
    let (lo, hi) = (Vec3::new(-deep, -cell, -p.size.z * 0.5 - deep), Vec3::new(p.size.x + deep, p.size.y + deep, p.size.z * 0.5 + deep));
    let mesh = |cell: f32, soft: u32| { let (pos, idx) = nets_soft(lo, hi, cell, soft, &solid); if ruin.is_some() { standing(pos, idx, cell * 1.5) } else { largest(pos, idx) } };
    let (pos, idx) = mesh(cell, 1);
    let mut meshes = levels(pos, idx, p.triangles as usize, p.lods.min(2));
    if p.lods > 2 {
        // From afar the joints close, so start again from a surface too coarse to hold them.
        let (pos, idx) = mesh((p.size.z * 0.09).clamp(cell * 1.6, 0.07), 1);
        meshes.extend(levels(pos, idx, p.triangles as usize / 16, p.lods - 2));
    }
    let fine = Space::solid(p.seed, 0.002);
    let piece = finish(meshes, p.texture_size, p.seed, &|v, n| w.spot(&fine, v, Some(n)), &|s, q| {
        let mut l = m.at(s, q);
        if p.broken > 0.0 && w.plain(q.p) < -0.045 {
            // The inside of a broken wall: each stone of the core for itself, and pale packing between them. The surface runs along
            // the joints, so look a little way in to see which stone it belongs to.
            let o = laid.owner(s, q.p - q.n * gap * 2.2).unwrap_or(Owner { name: 5, d: 0.0, core: true });
            let own = q.p + Vec3::Z * (o.name % 977) as f32 * 0.71;
            let (c, r) = inside(m, s, own, o.name);
            let sand = s.fbm(q.p, 0.02, 3, 0.6, 95);
            let bare = smoothstep(gap * 0.7, gap * 1.5, o.d + 0.004 * sand);
            // Mortar that tore loose with the next stone still sticks to some of them.
            let smear = 0.75 * m.mortar * smoothstep(0.10, 0.45, s.fbm(own, 0.10, 4, 0.6, 93));
            let t = (1.0 - bare).max(smear);
            let pack = m.mortar_color * lerp(0.55, 1.0, m.mortar) * (1.0 + 0.16 * sand);
            l = Look { color: (c * m.tint).lerp(pack, t), height: bare * (0.004 + s.facets(own, Vec3::splat(0.05), 0.05, 94) * 0.010) + sand * 0.003, rough: lerp(r, 0.95, t), metal: 0.0, grip: 0.7 * (1.0 - bare), ..Look::default() };
        }
        l
    }, &p.growth, 0.8, clock);
    (piece, ruin.map_or(vec![], |r| r.loose))
}
/// Colour and roughness of a stone or brick where it broke. `id` sets one apart from the next.
fn inside(m: &Masonry, s: &Space, p: Vec3, id: u32) -> (Vec3, f32) {
    if m.style == Style::Brick { (hex(0x8f5842) * lerp(0.75, 1.15, unit(hash_u32(id))) * (1.0 + 0.2 * s.fbm(p, 0.05, 4, 0.5, 40)), 0.9) } else { m.stone(s, p, id) }
}
/// What came down of this wall, without making its mesh.
fn came_down(p: &WallParams) -> Vec<Loose> {
    if p.broken <= 0.0 { return vec![] }
    let (w, s) = (Wall::new(p), Space::solid(p.seed, grain(p) * 2.0));
    let face = |s: &Space, v: Vec3| w.face(s, v);
    Ruin::fall(&w.laid(&face), &s, p.broken, p.seed).loose
}
/// A wall that lost no face stone still gets rubble if you ask for it: stones like its own, from a neighbour that is gone.
fn or_like_it(p: &WallParams, mut all: Vec<Loose>, count: u32) -> Vec<Loose> {
    let m = &p.masonry;
    if !all.iter().any(|l| !l.core) {
        let mut r = Rng::new(p.seed as u64 * 7919);
        all.extend((0..count).map(|_| {
            let h = m.block.y * r.range(0.8, 1.3);
            Loose { mid: Vec3::new(p.size.x + r.range(-0.2, 0.3), p.size.y * r.range(0.3, 1.0), if r.chance(0.72) { 0.3 } else { -0.3 } * p.size.z), size: Vec3::new(m.block.x * r.range(0.55, 1.1), h, (h * r.range(1.0, 1.7)).min(m.block.x)), core: false }
        }));
    }
    all
}
/// A few of the face stones that fell, the same ones every time.
fn picked(p: &WallParams, all: &[Loose], count: u32) -> Vec<Loose> {
    let mut r = Rng::new(p.seed as u64 * 6271 + 5);
    let mut face: Vec<Loose> = all.iter().filter(|l| !l.core && l.size.min_element() > p.masonry.block.y * 0.35).copied().collect();
    if face.is_empty() { face = all.to_vec() }
    (0..count.min(face.len() as u32)).map(|_| { let k = r.int(face.len()); face.swap_remove(k) }).collect()
}
/// Stones that fell from this wall, each of them once: at most `count`, and no more than it lost. They have the height they had
/// in it, long ones snapped, worn the same. Each lies on y = 0. `fallen` also says where.
pub fn fallen_blocks(p: &WallParams, count: u32) -> Vec<Piece> {
    use rayon::prelude::*;
    picked(p, &or_like_it(p, came_down(p), count), count).into_par_iter().enumerate().map(|(i, l)| block(p, &Lump::new(p, i as u64, l.size), glam::Quat::IDENTITY)).collect()
}
/// A fallen stone before it is carved: half its size, and how it was turned as it came down.
struct Lump {
    half: Vec3,
    turn: glam::Quat,
    /// Half its size as it lies, along itself, up and across, and which way it points.
    lies: Vec3,
    yaw: glam::Quat,
    rng: Rng,
}
impl Lump {
    fn new(p: &WallParams, i: u64, size: Vec3) -> Lump {
        let mut r = Rng::new(p.seed as u64 * 7919 + i);
        // No longer than a stone of its height can be without snapping when it lands.
        let h = size.y.max(0.03);
        let half = Vec3::new(size.x.min(h * r.range(1.6, 3.6)), h, size.z.min(h * 2.2)) * 0.5;
        // A stone tumbles until it lies on a broad face. Where two are about as broad, either will do.
        let ways = [glam::Quat::IDENTITY, glam::Quat::from_rotation_x(std::f32::consts::FRAC_PI_2), glam::Quat::from_rotation_z(std::f32::consts::FRAC_PI_2)];
        let tall = |k: usize| (ways[k] * half).y.abs();
        let least = (0..3).map(tall).fold(f32::MAX, f32::min);
        let fit: Vec<usize> = (0..3).filter(|k| tall(*k) < least * 1.12).collect();
        let up = ways[fit[r.int(fit.len())]];
        let yaw = glam::Quat::from_rotation_y(r.range(0.0, 6.28));
        Lump { half, turn: yaw * up, lies: (up * half).abs(), yaw, rng: r }
    }
    /// The ends of its two middle lines, seen from above.
    fn arms(&self) -> [Vec2; 2] {
        [Vec3::X * self.lies.x, Vec3::Z * self.lies.z].map(|v| { let v = self.yaw * v; Vec2::new(v.x, v.z) })
    }
}
/// `lean` tips it to the slope it lies on.
fn block(p: &WallParams, l: &Lump, lean: glam::Quat) -> Piece {
    let m = &p.masonry;
    let clock = Clock::start();
    let (half, h, mut r) = (l.half, l.half.y * 2.0, l.rng.clone());
    let id = r.u32();
    // Most lost a corner or two on the way down.
    let cuts: Vec<(Vec3, f32)> = (0..2 + r.int(4)).map(|_| { let n = (r.dir() / half.normalize()).normalize(); (n, (n.abs() * half).element_sum() * r.range(0.55, 0.92)) }).collect();
    let round = h * lerp(0.04, 0.14, m.age);
    let turn = lean * l.turn;
    let plain = |v: Vec3| cuts.iter().fold(boxed(v, Vec3::ZERO, half - round) - round, |d, (n, o)| smax(d, v.dot(*n) - o, round * 0.4));
    let big = h.min(0.22);
    let rough = |s: &Space, v: Vec3| {
        let v = v + Vec3::splat((id % 977) as f32 * 0.7);
        s.facets(v, Vec3::splat(big * 0.75), 0.04, 34) * big * 0.12 + s.facets(v, Vec3::splat(big * 0.22), 0.05, 35) * big * 0.04 + s.fbm(v, big * 0.35, 6, 0.7, 36) * big * 0.03
    };
    let cell = half.max_element() / 26.0;
    let s = Space::solid(p.seed, cell * 2.0);
    let (mut pos, idx) = nets(-half - big * 0.12, half + big * 0.12, cell, &|v| plain(v) - rough(&s, v));
    // Drop it on the floor as it lies.
    pos.iter_mut().for_each(|v| *v = turn * *v);
    let low = pos.iter().fold(f32::MAX, |a, v| a.min(v.y));
    pos.iter_mut().for_each(|v| v.y -= low);
    let meshes = levels(pos, idx, 5000, p.lods.min(3));
    let back = turn.inverse();
    finish(meshes, (p.texture_size / 4).max(256), p.seed, &|v, n| {
        let q = back * (v + Vec3::Y * low);
        Spot { p: v, n, uv: Vec2::new(q.x, q.y), edge: 9.0, nook: 9.0, corner: None, open: 1.0, drip: 0.0, high: v.y, stone: None }
    }, &|s, q| {
        let v = back * (q.p + Vec3::Y * low);
        let (c, ro) = inside(m, s, v + Vec3::splat((id % 97) as f32), id);
        let mortar = smoothstep(0.25, 0.45, s.fbm(v, 0.14, 5, 0.6, 96)) * m.mortar;
        Look { color: (c * m.tint).lerp(m.mortar_color, mortar), height: rough(s, v) + 0.003 * mortar, rough: lerp(ro, 0.95, mortar), metal: 0.0, grip: 0.0, ..Look::default() }
    }, &Growth { drips: 0.0, ..p.growth.clone() }, 0.3, clock)
}
/// Where a stone comes to rest: out from the face it sat in, further the higher it was, and a little towards the open end.
fn landing(p: &WallParams, l: &Loose, r: &mut Rng) -> Vec2 {
    let side = if l.mid.z.abs() > 0.1 * p.size.z { l.mid.z.signum() } else if r.chance(0.5) { 1.0 } else { -1.0 };
    let roll = l.mid.y * (0.06 + 0.36 * r.f().powi(2));
    Vec2::new(l.mid.x + l.mid.y * r.range(-0.08, 0.30), side * (p.size.z * 0.5 + roll + 0.04))
}
/// Dust, mortar and crumbs under the fallen stones: how high they lie.
struct Heap {
    lo: Vec2,
    n: [usize; 2],
    h: Vec<f32>,
    noise: Space,
}
impl Heap {
    const CELL: f32 = 0.06;
    fn new(p: &WallParams, all: &[Loose], share: f32) -> Heap {
        let wide = p.size.y * 0.45 + 1.0;
        let (lo, hi) = (Vec2::new(-1.0, -p.size.z * 0.5 - wide), Vec2::new(p.size.x + wide, p.size.z * 0.5 + wide));
        let n = ((hi - lo) / Self::CELL).ceil().as_uvec2() + 1;
        let n = [n.x as usize, n.y as usize];
        let mut h = vec![0f32; n[0] * n[1]];
        let mut r = Rng::new(p.seed as u64 * 977 + 3);
        const WIDE: f32 = 0.26;
        for l in all {
            // Half of it is stone that lies on top or was carried off.
            let high = share * l.size.element_product() * 0.3 / (std::f32::consts::TAU * WIDE * WIDE);
            let c = (landing(p, l, &mut r) - lo) / Self::CELL;
            let k = (WIDE * 3.0 / Self::CELL) as i32;
            for y in (c.y as i32 - k).max(0)..=(c.y as i32 + k).min(n[1] as i32 - 1) {
                for x in (c.x as i32 - k).max(0)..=(c.x as i32 + k).min(n[0] as i32 - 1) {
                    let d = (Vec2::new(x as f32, y as f32) - c) * Self::CELL;
                    h[y as usize * n[0] + x as usize] += high * (-d.length_squared() / (2.0 * WIDE * WIDE)).exp();
                }
            }
        }
        // A heap that grows too steep slides, so high ones spread instead.
        let most = p.size.y * 0.14;
        h.iter_mut().for_each(|v| *v = most * (1.0 - (-*v / most).exp()));
        Heap { lo, n, h, noise: Space::solid(p.seed, 0.07) }
    }
    fn at(&self, p: Vec2) -> f32 {
        let q = (p - self.lo) / Self::CELL;
        let i = q.max(Vec2::ZERO).as_uvec2().min(glam::UVec2::new(self.n[0] as u32 - 2, self.n[1] as u32 - 2));
        let f = (q - i.as_vec2()).clamp(Vec2::ZERO, Vec2::ONE);
        let v = |x: u32, y: u32| self.h[(i.y + y) as usize * self.n[0] + (i.x + x) as usize];
        lerp(lerp(v(0, 0), v(1, 0), f.x), lerp(v(0, 1), v(1, 1), f.x), f.y)
    }
}
impl Heap {
    /// The surface with its lumps. It frays into islands at the rim, where it dips below the ground.
    fn surface(&self, p: Vec2) -> f32 {
        let (h, q) = (self.at(p), Vec3::new(p.x, 0.0, p.y));
        let whole = h - 0.045 + (0.035 + 0.10 * h) * self.noise.fbm(q, 0.30, 3, 0.6, 151);
        // Past the rim lie single clods, fewer and lower the further out.
        let (gap, id, _) = self.noise.cells(q, Vec3::splat(0.15), 156);
        let some = smoothstep(0.002, 0.05, h);
        if unit(id) < 0.75 * some { whole.max((0.012 + 0.03 * some) * smoothstep(0.05, 0.40, gap) - 0.008) } else { whole }
    }
    /// What a stone lands on here: the heap or the ground.
    fn top(&self, p: Vec2) -> f32 {
        self.surface(p).max(0.0)
    }
}
/// Everything that lies at the foot of this wall and where, in the space of the wall: `count` of its face stones, then the
/// chips and the heap they lie in. Stones land below the place they fell from.
pub fn fallen(p: &WallParams, count: u32) -> Vec<(&'static str, Piece, Vec3)> {
    if count == 0 { return vec![] }
    laid_out(p, came_down(p), count)
}
pub(crate) fn laid_out(p: &WallParams, all: Vec<Loose>, count: u32) -> Vec<(&'static str, Piece, Vec3)> {
    use rayon::prelude::*;
    if count == 0 { return vec![] }
    let all = or_like_it(p, all, count);
    let heap = Heap::new(p, &all, (count as f32 / 8.0).min(1.5));
    let mut r = Rng::new(p.seed as u64 * 131);
    let mut lies: Vec<(Vec2, f32)> = vec![];
    let set: Vec<(Lump, glam::Quat, Vec3)> = picked(p, &all, count).into_iter().enumerate().map(|(i, l)| {
        let b = Lump::new(p, i as u64, l.size);
        let arms = b.arms();
        let half = arms[0].abs() + arms[1].abs();
        let wide = half.max_element();
        // It rolls on until it finds room.
        let room = |v: Vec2| lies.iter().map(|q| q.1 + wide - q.0.distance(v)).fold(p.size.z * 0.5 + half.y * 0.9 - v.y.abs(), f32::max).max(0.0);
        let at = (0..60).map(|k| { let v = landing(p, &l, &mut r); v + Vec2::new(r.range(-0.1, 0.2), v.y.signum() * (half.y * 0.8 + r.f() * 0.05 * k as f32)) }).min_by(|a, b| room(*a).total_cmp(&room(*b))).unwrap();
        lies.push((at, wide));
        // It lies on the slope below it, and a chip or two under one side tip it a little more.
        let ends = arms.map(|a| [heap.top(at - a), heap.top(at + a)]);
        let tip = |k: usize| (Vec3::new(arms[k].x, 0.0, arms[k].y) * 2.0 + Vec3::Y * (ends[k][1] - ends[k][0])).normalize();
        let (axis, angle) = glam::Quat::from_rotation_arc(Vec3::Y, tip(1).cross(tip(0)).normalize()).to_axis_angle();
        let lean = glam::Quat::from_axis_angle(r.dir(), r.range(0.02, 0.10)) * glam::Quat::from_axis_angle(axis, angle.min(0.4));
        // Where its lowest corner touches. The older the fall, the deeper it has sunk.
        let low = ends.iter().map(|e| e[0].min(e[1])).sum::<f32>() - ends.as_flattened().iter().sum::<f32>() * 0.25;
        let sunk = b.lies.y * 2.0 * r.range(0.06, 0.32);
        (b, lean, Vec3::new(at.x, low - sunk, at.y))
    }).collect();
    let mut out: Vec<_> = set.into_par_iter().map(|(b, lean, at)| ("block", block(p, &b, lean), at)).collect();
    let (chips, dust) = rayon::join(|| chips(p, &all, &heap, count * 28), || dust(p, &heap));
    out.extend([("chips", chips), ("heap", dust)].into_iter().filter_map(|(n, b)| Some((n, b?, Vec3::ZERO))));
    out
}
/// Broken corners and pieces of the core, most of them partly sunk. One mesh, each chip closed.
/// Further away the small ones are left out.
fn chips(p: &WallParams, all: &[Loose], heap: &Heap, count: u32) -> Option<Piece> {
    let clock = Clock::start();
    let m = &p.masonry;
    let mut r = Rng::new(p.seed as u64 * 4099 + 11);
    let size = (m.block.y * 0.38).clamp(0.035, 0.075);
    let mut made: Vec<(f32, Vec<Vec3>, Vec<u32>)> = vec![];
    let mut lie: Vec<(Vec3, glam::Quat, Vec3)> = vec![];
    for k in 0..if all.is_empty() { 0 } else { count + count / 3 } {
        // The last ones are crumbs that rolled on, past the rim of the heap.
        let stray = k >= count;
        let l = all[r.int(all.len())];
        // Splinters by the dozen, and a few as large as a head.
        let big = r.log_normal(size * 0.75, 0.7).clamp(0.018, 0.15) * if stray { 0.42 } else { 0.62 };
        let half = big * Vec3::new(r.range(0.9, 1.6), r.range(0.4, 0.95), r.range(0.7, 1.2));
        let mut at = landing(p, &l, &mut r) + r.disc() * if stray { 0.75 } else { 0.16 };
        // Never inside the wall.
        at.y = at.y.signum() * at.y.abs().max(p.size.z * 0.5 + half.x.max(half.z) * 0.8);
        let turn = glam::Quat::from_axis_angle(r.dir(), r.range(0.0, 0.6)) * glam::Quat::from_rotation_y(r.range(0.0, 6.28));
        let (v, t) = chip(half, &mut r);
        let up = heap.top(at) + half.y * r.range(-0.2, 0.6);
        lie.push((Vec3::new(at.x, up, at.y), turn.inverse(), half));
        made.push((big, v.into_iter().map(|v| turn * v + Vec3::new(at.x, up, at.y)).collect(), t));
    }
    let meshes: Vec<MeshData> = (0..p.lods.clamp(1, 3)).filter_map(|l| {
        let (mut pos, mut idx) = (vec![], vec![]);
        for (_, v, t) in made.iter().filter(|c| c.0 >= [0.0, 0.8, 1.6][l as usize] * size) {
            let first = pos.len() as u32;
            pos.extend(v);
            idx.extend(t.iter().map(|i| i + first));
        }
        (!idx.is_empty()).then(|| smooth_shaded(pos, idx))
    }).collect();
    if meshes.is_empty() { return None }
    Some(bake(meshes, true, (p.texture_size / 2).max(256), p.seed, &loose_spot, &|s, q| {
        // The chip this spot belongs to. Its beds and stains lie the way it was broken, not the way it fell.
        let (id, _, own) = lie.iter().enumerate().map(|(i, (at, back, half))| { let v = *back * (q.p - *at); (i as u32, (v / *half).length_squared(), v) }).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let id = hash_u32(id ^ 0x3c1b);
        let own = glam::Quat::from_axis_angle(Vec3::new(unit(id) - 0.5, 0.2, unit(hash_u32(id)) - 0.5).normalize(), unit(hash_u32(id ^ 7)) * 6.28) * own + Vec3::splat((id % 97) as f32);
        let (c, ro) = inside(m, s, own, id);
        let t = 0.8 * m.mortar * smoothstep(0.05, 0.4, s.fbm(q.p, 0.07, 4, 0.6, 142));
        Look { color: (c * m.tint).lerp(m.mortar_color, t), height: s.facets(own, Vec3::splat(0.045), 0.05, 144) * 0.005 + s.fbm(own, 0.016, 4, 0.7, 143) * 0.0022, rough: lerp(ro, 0.95, t), metal: 0.0, grip: 0.0, ..Look::default() }
    }, &Growth { drips: 0.0, moss: p.growth.moss * 0.7, ..p.growth.clone() }, 0.3, clock))
}
/// The heap itself. It thins out into the ground, and its underside lies below it.
fn dust(p: &WallParams, heap: &Heap) -> Option<Piece> {
    let clock = Clock::start();
    let m = &p.masonry;
    let top = heap.h.iter().copied().fold(0.0, f32::max) + 0.05;
    let cell = 0.035;
    let hi = heap.lo + Vec2::new(heap.n[0] as f32 - 1.0, heap.n[1] as f32 - 1.0) * Heap::CELL;
    const UNDER: f32 = 0.02;
    let (pos, idx) = nets(Vec3::new(heap.lo.x, -UNDER, heap.lo.y), Vec3::new(hi.x, top, hi.y), cell, &|v| {
        (v.y - heap.surface(Vec2::new(v.x, v.z))).max(-UNDER - v.y).max(heap.lo.x - v.x).max(heap.lo.y - v.z).max(v.x - hi.x).max(v.z - hi.y)
    });
    // Too little to show above the ground.
    if !pos.iter().any(|v| v.y > 0.01 && heap.at(Vec2::new(v.x, v.z)) > 0.045) { return None }
    let meshes = levels(pos, idx, p.triangles as usize / 10, p.lods.min(3));
    Some(finish(meshes, (p.texture_size / 2).max(256), p.seed, &loose_spot, &|s, q| {
        // Crumbs of two sizes in earth and lime.
        let crumbs = |size: f32, salt: u32, share: f32| { let (gap, id, _) = s.cells(q.p, Vec3::splat(size), salt); (if unit(id) < share { smoothstep(0.04, 0.22, gap) } else { 0.0 }, id) };
        let ((a, ia), (b, ib)) = (crumbs(0.055, 152, 0.45), crumbs(0.020, 153, 0.6));
        let (t, id) = if a > 0.0 { (a, ia) } else { (b, ib) };
        let (c, _) = inside(m, s, q.p, id);
        let broad = s.fbm(q.p, 0.35, 4, 0.6, 154);
        let earth = hex(0x5a4934).lerp(m.mortar_color, (0.35 + 0.45 * broad).clamp(0.0, 0.8) * m.mortar) * (1.0 + 0.2 * s.fbm(q.p, 0.03, 3, 0.6, 155));
        Look { color: earth.lerp(c * m.tint * 0.9, t), height: a * 0.012 + b * 0.004 + broad * 0.004, rough: 0.95, metal: 0.0, grip: 0.4 * (1.0 - t), ..Look::default() }
    }, &Growth { drips: 0.0, wear: 0.0, moss: p.growth.moss * 0.4, ..p.growth.clone() }, 0.3, clock))
}
fn loose_spot(p: Vec3, n: Vec3) -> Spot {
    Spot { p, n, uv: Vec2::new(p.x, p.z), edge: 9.0, nook: 9.0, corner: None, open: 1.0, drip: 0.0, high: p.y.max(0.0), stone: None }
}
