//! Pieces of real wall: stones that turn the corner, battlements, an arch, a broken end, and the blocks that fell off.
use super::{Growth, piece::*, space::Space, stuff::*};
use crate::util::*;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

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
        let arch = p.arch.map(|a| { let r = (a.x * 0.5).clamp(0.2, s.x * 0.45); (s.x * 0.5, r, (a.y - r).clamp(0.0, walk - r - 0.3)) });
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
    /// Whole stones are missing beyond a stepped line. Below zero the stone is still there.
    fn fallen(&self, s: &Space, p: Vec3) -> f32 {
        let size = self.p.size;
        let q = self.spot(s, Vec3::new(p.x, p.y, if p.z >= 0.0 { size.z * 0.5 } else { -size.z * 0.5 }), None);
        let b = self.p.masonry.block(s, &q);
        let h = (b.mid.y / size.y).clamp(0.0, 1.0);
        // The higher, the more is gone, so nothing hangs in the air.
        let line = size.x * (1.0 - self.p.broken * (0.12 + 0.88 * h.powf(0.75)));
        let line = line + 0.22 * size.x * self.p.broken * s.noise(Vec3::new(0.0, b.mid.y, p.z.signum() * 0.35), 0.8, 91);
        let mid = if q.corner.is_some_and(|c| c.1 < 0.5 && q.stone.is_none()) && b.mid == Vec2::ZERO { p.x } else { b.mid.x.abs() };
        if mid > line { b.d.max(0.028) } else { -b.d.max(1e-4) }
    }
}
pub fn generate_wall(p: &WallParams) -> Piece {
    let clock = Clock::start();
    let w = Wall::new(p);
    let m = &p.masonry;
    // Fine enough to give each joint a shadow of its own.
    let cell = (p.size.x * p.size.y / 45_000.0).sqrt().clamp(0.010, m.block.y * 0.16);
    let s = Space::solid(p.seed, cell * 2.0);
    let deep = m.block.y * 0.35 + 0.03;
    let solid = |v: Vec3| {
        let d = w.plain(v);
        if d.abs() > deep + cell * 2.0 && !(d < 0.0 && p.broken > 0.0) { return d }
        let q = w.spot(&s, v, None);
        let mut d = if d.abs() > deep + cell * 2.0 { d } else { d - m.at(&s, &q).height };
        if p.broken > 0.0 && v.x > p.size.x * (0.9 - p.broken) {
            d = d.max(w.fallen(&s, v) + 0.012 * s.fbm(v, 0.12, 3, 0.7, 92));
        }
        d.max(-v.y)
    };
    let (lo, hi) = (Vec3::new(-deep, -cell, -p.size.z * 0.5 - deep), Vec3::new(p.size.x + deep, p.size.y + deep, p.size.z * 0.5 + deep));
    let mesh = |cell: f32, soft: u32| { let (pos, idx) = nets_soft(lo, hi, cell, soft, &solid); largest(pos, idx) };
    let (pos, idx) = mesh(cell, 1);
    let mut meshes = levels(pos, idx, p.triangles as usize, p.lods.min(2));
    if p.lods > 2 {
        // From afar the joints close, so start again from a surface too coarse to hold them.
        let (pos, idx) = mesh((p.size.z * 0.09).clamp(cell * 1.6, 0.07), 1);
        meshes.extend(levels(pos, idx, p.triangles as usize / 16, p.lods - 2));
    }
    let fine = Space::solid(p.seed, 0.002);
    finish(meshes, p.texture_size, p.seed, &|v, n| w.spot(&fine, v, Some(n)), &|s, q| {
        let mut l = m.at(s, q);
        if p.broken > 0.0 && w.plain(q.p) < -0.045 {
            // The inside of a broken wall: rough stone with old mortar on it.
            let (c, r) = stone(s, m.kind, q.p, 5, 0.5);
            let t = smoothstep(-0.1, 0.35, s.fbm(q.p, 0.10, 4, 0.6, 93));
            l = Look { color: (if m.style == Style::Brick { hex(0x8a5440) } else { c }).lerp(m.mortar_color * 0.9, t), height: s.facets(q.p, Vec3::splat(0.07), 0.05, 94) * 0.012 + s.fbm(q.p, 0.02, 3, 0.6, 95) * 0.003, rough: lerp(r, 0.95, t), metal: 0.0, grip: 0.3 };
        }
        l
    }, &p.growth, 0.8, clock)
}
/// Stones that fell from this wall: same stone, same size, worn the same. Each lies on y = 0.
pub fn fallen_blocks(p: &WallParams, count: u32) -> Vec<Piece> {
    use rayon::prelude::*;
    let m = &p.masonry;
    (0..count).into_par_iter().map(|i| {
        let clock = Clock::start();
        let mut r = Rng::new(p.seed as u64 * 7919 + i as u64);
        let h = m.block.y * r.range(0.8, 1.3);
        let half = Vec3::new(m.block.x * r.range(0.55, 1.1), h, (h * r.range(1.0, 1.7)).min(m.block.x)) * 0.5;
        let id = r.u32();
        // Most lost a corner or two on the way down.
        let cuts: Vec<(Vec3, f32)> = (0..2 + r.int(3)).map(|_| { let n = (r.dir() / half.normalize()).normalize(); (n, (n.abs() * half).element_sum() * r.range(0.62, 0.92)) }).collect();
        let round = h * lerp(0.04, 0.14, m.age);
        let turn = glam::Quat::from_axis_angle(r.dir(), if r.chance(0.35) { r.range(0.2, 0.6) } else { 0.04 }) * glam::Quat::from_rotation_y(r.range(0.0, 6.28));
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
            let (c, ro) = if m.style == Style::Brick { (hex(0x8f5842) * (1.0 + 0.2 * s.fbm(v, 0.05, 4, 0.5, 40)), 0.9) } else { stone(s, m.kind, v + Vec3::splat((id % 97) as f32), id, 0.75) };
            let mortar = smoothstep(0.25, 0.45, s.fbm(v, 0.14, 5, 0.6, 96)) * m.mortar;
            Look { color: (c * m.tint).lerp(m.mortar_color, mortar), height: rough(s, v) + 0.003 * mortar, rough: lerp(ro, 0.95, mortar), metal: 0.0, grip: 0.0 }
        }, &Growth { drips: 0.0, ..p.growth.clone() }, 0.3, clock)
    }).collect()
}
