//! A meadow that carries on to the horizon: square tiles of plants, each with a mesh of blades for everything past arm's length,
//! and plain numbers for the ground beyond.
//!
//! Three layers stand on the same plants in the same places. Close to the eye: the plants themselves (`Tile::plants`). From
//! `Laws::near` on: `Tile::levels`, the same blades and leaves with one to three triangles each. From `Laws::fade` on the
//! blades thin out, and the ground takes their colour (`Far`).
//!
//! Nothing pops, because every blade has a rank. The further away, the fewer ranks stand. That shows little: far off one looks along
//! the ground, so the eye still meets as many blades on its way down. Blades keep their real width as long as it is more than about a
//! pixel and grow from there on, so they never flicker. A blade narrows to nothing before its rank goes, so a coarser mesh leaves out
//! only what is gone already.
use super::{CoverAsset, Ground, LEVELS, ecology::{Layer, Plant, Site, plant}};
use crate::{mesh::*, util::*};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MeadowParams {
    /// Moisture, shade, gaps and seed count here. Radius, paths and beds do not: `Density` says where the meadow grows.
    /// Gaps in a tile come back wherever the tile does, so leave them at 0 and use `Density`.
    pub site: Site,
    /// Different tiles. Each can also lie in four directions.
    pub variants: u32,
    /// Triangles of blades for the 100 square metres round the eye.
    pub per_100m2: f32,
    /// From this many metres on, blades stand in for the plants. At 1.1 one who stands never sees the change: only low cameras come
    /// that close.
    pub near: f32,
    /// Metres between which the blades thin out and the ground takes over.
    pub fade: (f32, f32),
    /// Width of the one texture that all blades share.
    pub texture_size: u32,
}
impl Default for MeadowParams {
    fn default() -> Self {
        MeadowParams { site: Site { gaps: 0.0, ..Site::default() }, variants: 4, per_100m2: 200_000.0, near: 1.1, fade: (32.0, 60.0), texture_size: 512 }
    }
}
/// Side of a tile in metres.
pub const TILE: f32 = 2.0;
/// The nearest corner of a tile is closer to the eye than its middle, by this much at most. A little of it is for an eye on the move.
const SLACK: f32 = TILE * 0.7072 + 0.25;

/// How blades change with distance. A vertex shader needs these numbers and the few lines in `Laws::width`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Laws {
    pub near: f32,
    /// All ranks stand up to this many metres. Beyond, the share of them that stands is `(crowd / d) ^ fall`.
    pub crowd: f32,
    pub fall: f32,
    /// Up to this many metres blades have their real width. Beyond, they are `(d / full) ^ thin` times as wide.
    pub full: f32,
    pub thin: f32,
    pub fade: (f32, f32),
}
impl Laws {
    pub fn share(&self, d: f32) -> f32 {
        (self.crowd / d.max(1e-3)).powf(self.fall).min(1.0)
    }
    /// How wide a blade of this rank is at `d` metres, against its width in the mesh. 0 means gone.
    pub fn width(&self, d: f32, rank: f32) -> f32 {
        let s = self.share(d);
        ((s - rank) / (0.2 * s)).clamp(0.0, 1.0) * (d / self.full).max(1.0).powf(self.thin) * smoothstep(self.near * 0.85, self.near * 1.15, d)
    }
    /// How far a plant has come up, 0 to 1, where the meadow is `density` dense. Multiply the width by it and lower the plant with it.
    pub fn grown(&self, d: f32, density: f32, plant: f32) -> f32 {
        let stand = density * smoothstep(self.fade.1, self.fade.0, d);
        ((stand * 1.15 - plant) / 0.15).clamp(0.0, 1.0)
    }
}

/// Blades and leaves as few opaque triangles. A corner stands at `pos + spread * width ^ rank.w`.
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Default)]
pub struct Blades {
    /// The point on the blade's middle line, in metres from the middle of the tile.
    pub pos: Vec<Vec3>,
    pub spread: Vec<Vec3>,
    pub nrm: Vec<Vec3>,
    pub uv: Vec<Vec2>,
    /// Wind and sky light, as in `MeshData::aux`.
    pub aux: Vec<Vec2>,
    /// Where the blade's plant is rooted: x and z. A plant thins out as one, so ask for the density there.
    pub root: Vec<Vec2>,
    /// x: the blade's rank, for distance. y: its plant's rank, for density. z: swings per second in the wind.
    /// w: raise `Laws::width` to this. Blades grow to their sides, 1. Leaves grow in every direction, 0.5.
    pub rank: Vec<Vec4>,
    pub idx: Vec<u32>,
}
impl Blades {
    pub fn tris(&self) -> usize {
        self.idx.len() / 3
    }
    pub fn bytes(&self) -> usize {
        self.pos.len() * 76 + self.idx.len() * 4
    }
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Tile {
    /// The plants of this tile, from its middle.
    pub plants: Vec<Plant>,
    /// Blades, and the metres from which on each mesh will do. The first holds all ranks.
    pub levels: Vec<(f32, Blades)>,
}
impl Tile {
    /// The rank of a plant. Draw it where `Laws::grown` is above 0.
    pub fn rank(&self, plant: usize) -> f32 {
        rank_of(plant)
    }
}
fn rank_of(plant: usize) -> f32 {
    unit(hash_u32(plant as u32 ^ 0x6d2b))
}
/// What the meadow looks like when single blades are too small to see.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Far {
    /// Linear, bounced and passed light together, as in the plant textures.
    pub color: Vec3,
    pub rough: f32,
    /// Share of the light that passes through a leaf.
    pub through: f32,
    /// Share of the sky that reaches what one sees.
    pub sky: f32,
    /// Height of the canopy in metres.
    pub tall: f32,
}
/// How the meadow answers light from the sun, seen as a whole: brighter against a low sun, whose light comes through the blades, and
/// darker where one looks into their shade. Measured on the tiles' own plants. It holds for any sun, so no light is baked in.
///
/// `cells[sun + SUNS * (turn + TURNS * view)]`: colour that comes back for each unit of sunlight on a surface that faces the sun.
/// The sun's height is `(sun / (SUNS - 1))^2` and the view's `(view / (VIEWS - 1))^2`, both as the sine of the angle over the ground.
/// `turn` goes from 0, the sun behind the one who looks, in even steps to a half turn, looking against it.
/// The fourth number of each view's first cell is the share of the sky's light on flat ground that comes back, before colour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    pub cells: Vec<[f32; 4]>,
}
pub const SUNS: usize = 5;
pub const TURNS: usize = 5;
pub const VIEWS: usize = 4;
/// Exponent on sky light that gives the sun's share, times the sine of its height: how much sun blades take from each other.
/// A renderer that draws the blades uses the same: `sky.powf(SUN_LOST / sun_height)`.
pub const SUN_LOST: f32 = 0.6;
/// One triangle of a real plant, for looking at a tile: place, normal, texture and sky light of each corner.
struct Facet { p: [Vec3; 3], n: [Vec3; 3], uv: [Vec2; 3], sky: [f32; 3], rank: f32 }
type Hit = (f32, u32, [f32; 3]);
struct Seen { n: Vec3, c: Vec3, rough: f32, through: f32, sky: f32, rank: f32 }
fn facets(tile: &Tile, covers: &[Arc<CoverAsset>], level: usize, place: &(dyn Fn(usize, Vec2) -> Vec2 + Sync)) -> Vec<Facet> {
    tile.plants.iter().enumerate().flat_map(|(number, q)| {
        let v = &covers[q.layer].variants;
        let m = &v[q.variant % v.len()][level];
        m.idx.chunks_exact(3).map(move |t| {
            let i = [t[0] as usize, t[1] as usize, t[2] as usize];
            Facet { p: i.map(|i| q.rot * (m.pos[i] * q.scale) + q.pos), n: i.map(|i| q.rot * m.nrm[i]), uv: i.map(|i| place(q.layer, m.uv[i])), sky: i.map(|i| m.aux[i].y), rank: rank_of(number) }
        })
    }).collect()
}
/// What one sees of a tile from `eye`, far away, on `n` x `n` cells of its soil. Tiles repeat, so what leaves on one side comes in on
/// the other.
fn hits(corners: impl Iterator<Item = [Vec3; 3]>, eye: Vec3, n: usize) -> Vec<Hit> {
    let mut top: Vec<Hit> = vec![(0.0, u32::MAX, [0.0; 3]); n * n];
    for (k, t) in corners.enumerate() {
        // Every corner slides along the look down to the soil.
        let q = t.map(|p| (Vec2::new(p.x, p.z) - Vec2::new(eye.x, eye.z) * (p.y / eye.y) + TILE * 0.5) / TILE * n as f32);
        let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
        if area.abs() < 1e-7 { continue }
        let (lo, hi) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
        for z in (lo.y - 0.5).ceil() as i32..=(hi.y - 0.5).floor() as i32 {
            for x in (lo.x - 0.5).ceil() as i32..=(hi.x - 0.5).floor() as i32 {
                let c = Vec2::new(x as f32 + 0.5, z as f32 + 0.5);
                let w = [(q[1] - c).perp_dot(q[2] - c) / area, (q[2] - c).perp_dot(q[0] - c) / area];
                let w = [w[0], w[1], 1.0 - w[0] - w[1]];
                if w.iter().any(|w| *w < 0.0) { continue }
                let high = t[0].y * w[0] + t[1].y * w[1] + t[2].y * w[2];
                let o = &mut top[z.rem_euclid(n as i32) as usize * n + x.rem_euclid(n as i32) as usize];
                if high > o.0 { *o = (high, k as u32, w) }
            }
        }
    }
    top
}
fn look(facets: &[Facet], eye: Vec3, n: usize, tex: &PbrTextures) -> Vec<(f32, Option<Seen>)> {
    hits(facets.iter().map(|t| t.p), eye, n).into_iter().map(|(high, k, w)| (high, facets.get(k as usize).map(|t| {
        let uv = t.uv[0] * w[0] + t.uv[1] * w[1] + t.uv[2] * w[2];
        let n = (t.n[0] * w[0] + t.n[1] * w[1] + t.n[2] * w[2]).normalize_or(Vec3::Y);
        let (c, r) = (texel(&tex.albedo, uv), texel(&tex.orm, uv));
        Seen { n: if n.dot(eye) < 0.0 { -n } else { n }, c: linear(c), rough: r[1] as f32 / 255.0, through: r[3] as f32 / 255.0, sky: t.sky[0] * w[0] + t.sky[1] * w[1] + t.sky[2] * w[2], rank: t.rank }
    }))).collect()
}
impl Answer {
    fn measure(tiles: &[Vec<Facet>], tex: &PbrTextures) -> Answer {
        const N: usize = 128;
        const SIDES: usize = 3;
        let cells: Vec<_> = (0..VIEWS * SIDES * tiles.len()).into_par_iter().map(|job| {
            let (v, side, tile) = (job / (SIDES * tiles.len()), job / tiles.len() % SIDES, &tiles[job % tiles.len()]);
            let y = (v as f32 / (VIEWS - 1) as f32).powi(2).max(0.03);
            let a = (side as f32 + 0.3) / SIDES as f32 * std::f32::consts::TAU;
            let eye = Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt());
            let mut out = vec![[0f32; 4]; SUNS * TURNS];
            let mut met = 0f32;
            for (_, s) in look(tile, eye, N, tex) {
                // Soil that shows through is the soil's own business.
                let Some(s) = s else { continue };
                met += 1.0;
                let (n, t) = (s.n, s.through);
                // The sky lights a face by how much it looks up. The meadow below gives a little back.
                out[0][3] += s.sky * ((1.0 - t) * (0.5 + 0.5 * n.y) + t * (0.5 - 0.5 * n.y) + 0.1 * (0.5 - 0.5 * n.y));
                for (k, o) in out.iter_mut().enumerate() {
                    let h = ((k % SUNS) as f32 / (SUNS - 1) as f32).powi(2).max(0.02);
                    let lit = s.sky.powf(SUN_LOST / h.max(0.08));
                    for hand in [1.0, -1.0] {
                        let az = a + hand * (k / SUNS) as f32 / (TURNS - 1) as f32 * std::f32::consts::PI;
                        let l = Vec3::new(az.cos() * (1.0 - h * h).sqrt(), h, az.sin() * (1.0 - h * h).sqrt());
                        let nl = n.dot(l);
                        let mut c = s.c / std::f32::consts::PI * if nl > 0.0 { nl * (1.0 - t) } else { -nl * t };
                        if nl > 0.0 { c += Vec3::splat(shine(n, eye, l, s.rough) * nl) }
                        for (o, c) in o.iter_mut().zip(c.to_array()) { *o += c * lit * 0.5 }
                    }
                }
            }
            for c in out.iter_mut().flatten() { *c /= met.max(1.0) }
            (v, out)
        }).collect();
        let mut sum = vec![[0f32; 4]; SUNS * TURNS * VIEWS];
        let k = 1.0 / (SIDES * tiles.len()) as f32;
        for (v, c) in cells {
            for (o, c) in sum[v * SUNS * TURNS..].iter_mut().zip(c) { for (o, c) in o.iter_mut().zip(c) { *o += c * k } }
        }
        Answer { cells: sum }
    }
}
/// A tile from above, as a texture that repeats every `TILE` metres, and its average colour before shade.
fn from_above(tile: &[Facet], tex: &PbrTextures, far: &Far) -> (Tex, Vec3) {
    let n = 1024;
    let seen = look(tile, Vec3::Y, n, tex);
    // Between the plants the low growth goes first.
    let spots: Vec<_> = seen.iter().map(|(_, s)| s.as_ref().map_or((far.color * 0.8, 0.3, 1.0), |s| (s.c, s.sky, s.rank))).collect();
    let mean = spots.iter().map(|s| s.0).sum::<Vec3>() / spots.len() as f32;
    let ranks = even(spots.iter().map(|s| s.2).collect(), n);
    (Tex::new(n as u32, n as u32, TexKind::Color, spots.iter().zip(&ranks).flat_map(|((c, sky, _), rank)| {
        let c = *c * *sky;
        [to_srgb8(c.x), to_srgb8(c.y), to_srgb8(c.z), to_u8(*rank)]
    }).collect()), mean)
}
/// Blends ranks over a centimetre or two, about what one sees as one spot, and spreads them evenly from 0 to 1 again. So where the
/// meadow is a third dense, a third of its ground is green.
fn even(mut rank: Vec<f32>, n: usize) -> Vec<f32> {
    const R: usize = 5;
    for stride in [1, n, 1, n] {
        rank = (0..n * n).into_par_iter().map(|i| {
            let along = i / stride % n;
            let first = i - along * stride;
            (0..=2 * R).map(|k| rank[first + (along + n + k - R) % n * stride]).sum::<f32>()
        }).collect();
    }
    let mut order: Vec<u32> = (0..rank.len() as u32).collect();
    order.par_sort_unstable_by(|a, b| rank[*a as usize].total_cmp(&rank[*b as usize]).then(a.cmp(b)));
    let last = (order.len() - 1) as f32;
    for (k, i) in order.into_iter().enumerate() { rank[i as usize] = k as f32 / last }
    rank
}
/// The shine of a leaf's wax, as Bevy and most engines work it out (GGX), for a reflectance of 0.45.
fn shine(n: Vec3, v: Vec3, l: Vec3, rough: f32) -> f32 {
    let h = (v + l).normalize_or(n);
    let a = (rough * rough).max(0.002);
    let (nh, nv, nl, lh) = (n.dot(h).max(0.0), n.dot(v).max(1e-4), n.dot(l).max(1e-4), l.dot(h).max(0.0));
    let d = a * a / (std::f32::consts::PI * (nh * nh * (a * a - 1.0) + 1.0).powi(2));
    let vis = 0.5 / (nl * (nv * nv * (1.0 - a * a) + a * a).sqrt() + nv * (nl * nl * (1.0 - a * a) + a * a).sqrt());
    let f0 = 0.16 * 0.45 * 0.45;
    d * vis * (f0 + (1.0 - f0) * (1.0 - lh).powi(5))
}
fn texel(t: &Tex, uv: Vec2) -> [u8; 4] {
    let l = t.mips.len().min(3) - 1;
    let s = (t.size >> l) as usize;
    let o = ((uv.y * s as f32) as usize).min(s - 1) * s + ((uv.x * s as f32) as usize).min(s - 1);
    std::array::from_fn(|c| t.mips[l][o * 4 + c])
}
fn linear(c: [u8; 4]) -> Vec3 {
    hex((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Meadow {
    pub params: MeadowParams,
    pub tiles: Vec<Tile>,
    pub laws: Laws,
    pub tex: PbrTextures,
    pub far: Far,
    pub answer: Answer,
    /// The plants from above, `TILE` metres wide, for the ground between the blades: colour times sky light. Alpha is the rank of the
    /// plant one sees there, so the ground thins out as the plants do.
    pub above: Tex,
    /// Average colour of the plants from above, linear, before any shade.
    pub ground: Vec3,
    pub ms: f32,
}
impl Meadow {
    /// Nothing grows: no layers, or none with an amount. Draw your own ground alone.
    pub fn is_empty(&self) -> bool {
        self.tiles.iter().all(|t| t.plants.is_empty())
    }
    /// Which tile lies on a square of `TILE` metres, and how many quarter turns it has made.
    pub fn at(&self, x: i32, z: i32) -> (usize, u32) {
        let h = hash3(x, z, 5, self.params.site.seed);
        (h as usize % self.tiles.len(), (h >> 16) % 4)
    }
}

/// Where the meadow grows: 0 bare to 1 full, on a grid over a rectangle.
#[derive(Clone)]
pub struct Density {
    pub from: Vec2,
    pub size: Vec2,
    pub cells: (u32, u32),
    pub data: Vec<u8>,
}
impl Density {
    pub fn new(from: Vec2, size: Vec2, cells: (u32, u32), f: impl Fn(Vec2) -> f32 + Sync) -> Density {
        let data = (0..cells.0 * cells.1).into_par_iter().map(|i| to_u8(f(from + (Vec2::new((i % cells.0) as f32, (i / cells.0) as f32) + 0.5) / Vec2::new(cells.0 as f32, cells.1 as f32) * size))).collect();
        Density { from, size, cells, data }
    }
    pub fn full() -> Density {
        Density { from: Vec2::ZERO, size: Vec2::ONE, cells: (1, 1), data: vec![255] }
    }
    /// As a graphics card reads it: blended between cells, and the rim goes on for ever.
    pub fn at(&self, p: Vec2) -> f32 {
        let (w, h) = (self.cells.0 as usize, self.cells.1 as usize);
        let q = ((p - self.from) / self.size * Vec2::new(w as f32, h as f32) - 0.5).clamp(Vec2::ZERO, Vec2::new(w as f32 - 1.0, h as f32 - 1.0));
        let (i, j) = (q.x as usize, q.y as usize);
        let g = |a: usize, b: usize| self.data[b.min(h - 1) * w + a.min(w - 1)] as f32 / 255.0;
        lerp(lerp(g(i, j), g(i + 1, j), q.x.fract()), lerp(g(i, j + 1), g(i + 1, j + 1), q.x.fract()), q.y.fract())
    }
    /// The densest that `at` gets on a rectangle, or a little more. 0 means that nothing grows there.
    pub fn most(&self, from: Vec2, to: Vec2) -> f32 {
        let (w, h) = (self.cells.0 as usize, self.cells.1 as usize);
        let last = Vec2::new(w as f32 - 1.0, h as f32 - 1.0);
        let cell = |p: Vec2| ((p - self.from) / self.size * Vec2::new(w as f32, h as f32) - 0.5).clamp(Vec2::ZERO, last);
        let (a, b) = (cell(from).floor(), cell(to).ceil());
        (a.y as usize..=b.y as usize).flat_map(|y| &self.data[y * w + a.x as usize..=y * w + b.x as usize]).max().map_or(0.0, |m| *m as f32 / 255.0)
    }
}

/// Up to this many metres broad leaves are round.
const ROUND: f32 = 4.0;
/// Share of the ranks that bow.
const BOWED: f32 = 0.2;
/// Blades are this much wider than real ones, since there are fewer.
const WIDER: f32 = 1.1;
/// Large leaves keep this share of their slope.
const LAID: f32 = 0.3;
/// Triangles that a piece takes in the mesh for `from` metres on.
fn triangles(broad: bool, rank: f32, from: f32) -> usize {
    match broad {
        true => if from < ROUND { 4 } else { 2 },
        false => if rank > BOWED || from >= 12.0 { 1 } else { 3 },
    }
}
/// One blade or leaf, boiled down.
struct Part {
    /// Foot, middle and tip: place, and half a width to one side.
    line: [(Vec3, Vec3); 3],
    nrm: Vec3,
    /// How much its two edges look away from each other.
    round: f32,
    uv: [Vec2; 3],
    half_u: f32,
    aux: [Vec2; 3],
    /// Half its width at one and two thirds of its length, against the middle.
    shape: [f32; 2],
    /// Broad leaves come to a point at both ends and grow in every direction.
    broad: bool,
}
/// Splits a plant's mesh into the pieces it was built from. Also says to which piece each triangle belongs.
fn parts(m: &MeshData) -> (Vec<Part>, Vec<u32>) {
    let mut up: Vec<u32> = (0..m.pos.len() as u32).collect();
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            up[i as usize] = up[up[i as usize] as usize];
            i = up[i as usize];
        }
        i
    }
    for t in m.idx.chunks_exact(3) {
        let a = root(&mut up, t[0]);
        for k in 1..3 {
            let b = root(&mut up, t[k]);
            up[b as usize] = a;
        }
    }
    let mut of: Vec<(u32, u32)> = (0..m.pos.len() as u32).map(|i| (root(&mut up, i), i)).collect();
    of.sort_unstable();
    let mut area = vec![0f32; m.pos.len()];
    for t in m.idx.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
        area[up[t[0] as usize] as usize] += (b - a).cross(c - a).length() * 0.5;
    }
    // Path compression may have moved roots, so look them up by the sorted list only.
    let mut sum = std::collections::HashMap::<u32, f32>::new();
    for (i, a) in area.iter().enumerate().filter(|a| *a.1 > 0.0) {
        *sum.entry(root(&mut up, i as u32)).or_default() += a;
    }
    let mut number = vec![u32::MAX; m.pos.len()];
    let mut count = 0;
    let all = of.chunk_by(|a, b| a.0 == b.0).filter_map(|g| {
        let area = sum.get(&g[0].0).copied().unwrap_or(0.0);
        if area < 1e-8 { return None }
        let n = g.len() as f32;
        let at = |i: u32| m.pos[i as usize];
        let mid = g.iter().map(|v| at(v.1)).sum::<Vec3>() / n;
        // The long axis: the point furthest from the middle, then the one furthest from that.
        let far = |from: Vec3| g.iter().map(|v| at(v.1)).max_by(|a, b| a.distance_squared(from).total_cmp(&b.distance_squared(from))).unwrap();
        let a = far(mid);
        let b = far(a);
        let (a, b) = if a.y <= b.y { (a, b) } else { (b, a) };
        let axis = b - a;
        let len = axis.length();
        if len < 1e-5 { return None }
        let along = axis / len;
        // Normals of both faces, all turned to one side.
        let first = m.nrm[g[0].1 as usize];
        let nrm = g.iter().map(|v| { let d = m.nrm[v.1 as usize]; if d.dot(first) < 0.0 { -d } else { d } }).sum::<Vec3>().normalize_or(first);
        let round = (1.0 - g.iter().map(|v| m.nrm[v.1 as usize].dot(nrm).abs()).sum::<f32>() / n).clamp(0.0, 0.6);
        let side = along.cross(nrm).normalize_or(basis(along).0);
        let t = |i: u32| (at(i) - a).dot(along) / len;
        let near = |c: f32| {
            let (mut w, mut p, mut uv, mut aux) = (0.0, Vec3::ZERO, Vec2::ZERO, Vec2::ZERO);
            let strand = m.aux[g[0].1 as usize].x.floor();
            for v in g {
                let k = (-((t(v.1) - c) / 0.14).powi(2)).exp() + 1e-6;
                (w, p, uv) = (w + k, p + at(v.1) * k, uv + m.uv[v.1 as usize] * k);
                aux += Vec2::new(m.aux[v.1 as usize].x - strand, m.aux[v.1 as usize].y) * k;
            }
            let aux = aux / w;
            (p / w, uv / w, Vec2::new(strand + aux.x.clamp(0.0, 0.99), aux.y))
        };
        let wide = |c: f32| {
            let (lo, hi) = g.iter().filter(|v| (t(v.1) - c).abs() < 0.3).map(|v| at(v.1).dot(side)).fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
            (hi - lo).max(1e-5) * 0.5
        };
        let ends = [near(0.0), near(0.5), near(1.0)];
        let across = wide(0.5);
        let broad = across * 2.0 > len * 0.28;
        let half_u = g.iter().map(|v| (m.uv[v.1 as usize].x - ends[1].1.x).abs()).fold(0.0, f32::max) * 0.7;
        // The few triangles get the area of the many.
        let w = if broad { area / len } else { area / (len * 0.75) / 2.0 };
        // A closed pod or stem has a back that nobody sees at the same time.
        let w = w.min(across * 1.6);
        let line = [(a, side * w), (ends[1].0, side * w), (b, Vec3::ZERO)];
        for v in g { number[v.1 as usize] = count }
        count += 1;
        Some(Part { line, nrm, round, uv: ends.map(|e| e.1), half_u, aux: ends.map(|e| e.2), shape: { let at = |c: f32| (g.iter().filter(|v| (t(v.1) - c).abs() < 0.17).map(|v| (at(v.1) - ends[1].0).dot(side).abs()).fold(0.0, f32::max) / across.max(1e-5)).clamp(0.3, 1.0); [at(0.3), at(0.72)] }, broad })
    }).collect();
    (all, m.idx.chunks_exact(3).map(|t| number[t[0] as usize]).collect())
}

/// Bakes the tiles. `covers` are the baked plants of `layers`, in the same order.
pub fn meadow(p: &MeadowParams, layers: &[Layer], covers: &[Arc<CoverAsset>], ground: &Ground) -> Meadow {
    let t0 = Clock::start();
    assert_eq!(layers.len(), covers.len(), "one baked plant for each layer");
    let count = p.variants.max(1);
    let cols = (count as f32).sqrt().ceil() as u32;
    let rows = count.div_ceil(cols);
    let wide = Vec2::new(cols as f32, rows as f32) * TILE;
    // One planted field, cut into squares, so clones and gaps run on from the soil's point of view.
    let site = Site { radius: wide.length() * 0.5 + 0.05, trample: 0.0, bed: None, ..p.site.clone() };
    let field = plant(&site, layers, ground, &[]);
    let mut own: Vec<Vec<Plant>> = vec![vec![]; count as usize];
    for mut q in field {
        let at = Vec2::new(q.pos.x, q.pos.z) + wide * 0.5;
        if at.min_element() < 0.0 || at.x >= wide.x || at.y >= wide.y { continue }
        let c = (at / TILE).floor();
        let k = c.y as u32 * cols + c.x as u32;
        if k >= count { continue }
        let mid = (c + 0.5) * TILE - wide * 0.5;
        q.pos = Vec3::new(q.pos.x - mid.x, q.pos.y - ground.height(q.pos.x, q.pos.z), q.pos.z - mid.y);
        own[k as usize].push(q);
    }
    let shapes: Vec<Vec<(Vec<Part>, Vec<u32>)>> = covers.par_iter().map(|c| c.variants.par_iter().map(|v| parts(&v[1])).collect()).collect();
    let (tex, side) = sheet(covers, p.texture_size);
    let place = |l: usize, uv: Vec2| (Vec2::new((l % side) as f32, (l / side) as f32) + uv) / side as f32;

    let near = p.near.max(0.3);
    let laws = Laws { near, crowd: near.max(1.5), fall: 1.4, full: 4.0, thin: 0.9, fade: p.fade };
    let mut starts = vec![0.0, laws.crowd + SLACK];
    while starts.last().unwrap() * 1.5 < p.fade.1 * 0.8 { starts.push(starts.last().unwrap() * 1.5) }
    let holds = |from: f32| laws.share((from - SLACK).max(1e-3));
    // Of the 100 square metres round the eye, how many each mesh covers.
    let edge = (100.0 / std::f32::consts::PI).sqrt();
    let mut covers_m2 = vec![0f32; starts.len()];
    for i in 0..200 {
        let (a, b) = (i as f32 * edge / 200.0, (i + 1) as f32 * edge / 200.0);
        covers_m2[starts.iter().rposition(|s| *s <= b).unwrap()] += std::f32::consts::PI * (b * b - a * a);
    }

    struct Kept { plant: usize, layer: usize, part: usize, key: f32, seen: f32, stands_for: f32 }
    let picked: Vec<Vec<Kept>> = own.par_iter().map(|plants| {
        // What one sees of each piece among all the others, from three heights. That decides how likely it is to stay.
        let mut whose: Vec<(u32, u32)> = vec![];
        let mut corners: Vec<[Vec3; 3]> = vec![];
        for (i, q) in plants.iter().enumerate() {
            let v = q.variant % shapes[q.layer].len();
            let m = &covers[q.layer].variants[v][1];
            for (t, part) in m.idx.chunks_exact(3).zip(&shapes[q.layer][v].1).filter(|t| *t.1 != u32::MAX) {
                corners.push([0, 1, 2].map(|k| q.rot * (m.pos[t[k] as usize] * q.scale) + q.pos));
                whose.push((i as u32, *part));
            }
        }
        let mut seen: Vec<Vec<f32>> = plants.iter().map(|q| vec![0.0; shapes[q.layer][q.variant % shapes[q.layer].len()].0.len()]).collect();
        for (k, y) in [0.15f32, 0.4, 0.8].into_iter().enumerate() {
            let a = k as f32 * 2.1;
            let eye = Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt());
            for h in hits(corners.iter().copied(), eye, 512) { if let Some((i, p)) = whose.get(h.1 as usize) { seen[*i as usize][*p as usize] += 1.0 } }
        }
        let mut all = vec![];
        for (i, q) in plants.iter().enumerate() {
            for (k, n) in seen[i].iter().enumerate().filter(|s| *s.1 > 0.0) {
                let u = unit(hash3(i as i32, k as i32, q.layer as i32, 0x51)).max(1e-6);
                all.push(Kept { plant: i, layer: q.layer, part: k, key: -u.ln() / n, seen: *n, stands_for: 1.0 });
            }
        }
        all.sort_by(|a, b| a.key.total_cmp(&b.key));
        // As many pieces as the budget pays for, best first.
        let is_broad: Vec<bool> = all.iter().map(|k| { let q = &plants[k.plant]; shapes[q.layer][q.variant % shapes[q.layer].len()].0[k.part].broad }).collect();
        let cost = |count: usize| starts.iter().zip(&covers_m2).map(|(from, m2)| {
            let stand = ((count as f32 * holds(*from)).ceil() as usize).min(count);
            is_broad[..stand].iter().enumerate().map(|(r, b)| triangles(*b, r as f32 / count as f32, *from)).sum::<usize>() as f32 / (TILE * TILE) * m2
        }).sum::<f32>();
        let (mut blades, mut over) = (0, all.len() + 1);
        while over - blades > 1 {
            let mid = (blades + over) / 2;
            if cost(mid) <= p.per_100m2 { blades = mid } else { over = mid }
        }
        // A piece that had little chance to stay stands for many like it, so it shows larger. Seed heads would be missing otherwise.
        let last = all.get(blades).map_or(f32::MAX, |k| k.key);
        all.truncate(blades);
        for k in &mut all { k.stands_for = (1.0 / (1.0 - (-k.seen * last).exp()).max(1e-3)).min(3.0) }
        all
    }).collect();
    let tiles = own.into_iter().zip(&picked).map(|(plants, kept)| {
        let levels = starts.iter().map(|&from| {
            let most = holds(from);
            let mut m = Blades::default();
            for (r, k) in kept.iter().enumerate() {
                let rank = r as f32 / kept.len() as f32;
                // The first ranks show how blades bow. The many others fill in as single triangles, and from 12 m on nobody can tell.
                let plain = triangles(false, rank, from) == 1;
                if rank >= most { break }
                let q = &plants[k.plant];
                let s = &shapes[k.layer][q.variant % shapes[k.layer].len()].0[k.part];
                let turn = |v: Vec3| q.rot * v;
                // One knows the size of a fallen leaf, so only small things grow.
                let large = s.broad && s.line[0].0.distance(s.line[2].0) > 0.02;
                let more = if large { 1.0 } else { k.stands_for.powf(if s.broad { 0.5 } else { 0.8 }) };
                let mut line = s.line.map(|(c, w)| (turn(c * q.scale) + q.pos, turn(w * q.scale) * more));
                let mut nrm = turn(s.nrm);
                // A fallen leaf is crumpled, and some of it always faces the sky. As one flat plate it would turn all black against the sun.
                if large {
                    let mid = line[1].0.y;
                    for (c, w) in &mut line { c.y = mid + (c.y - mid) * LAID; w.y *= LAID }
                    nrm = Vec3::new(nrm.x * LAID, nrm.y, nrm.z * LAID).normalize_or(Vec3::Y);
                }
                let row = Vec4::new(rank, rank_of(k.plant), layers[k.layer].plant.species.give().1, if large { 0.2 } else if s.broad { 0.5 } else { 1.0 });
                let mut put = |c: Vec3, off: Vec3, n: Vec3, uv: Vec2, aux: Vec2| {
                    m.pos.push(c);
                    m.spread.push(off);
                    m.nrm.push(n.normalize_or(nrm));
                    m.uv.push(place(k.layer, uv));
                    m.aux.push(aux);
                    m.root.push(Vec2::new(q.pos.x, q.pos.z));
                    m.rank.push(row);
                    m.pos.len() as u32 - 1
                };
                let u = Vec2::new(s.half_u, 0.0);
                if s.broad {
                    // It grows from its middle in every direction.
                    let c = line[1].0;
                    let w = line[1].1;
                    let x = w.normalize_or(Vec3::X) * s.round;
                    let a = put(c, (line[0].0 - c) * more, nrm, s.uv[0], s.aux[0]);
                    let b = put(c, (line[2].0 - c) * more, nrm, s.uv[2], s.aux[2]);
                    if triangles(true, rank, from) == 4 {
                        // Close by a leaf has six corners, and those keep the area of the whole.
                        let k = 2.0 / (1.0 + s.shape[0] + s.shape[1]).max(1.2);
                        let mut rim = |t: f32, wide: f32, sign: f32| {
                            let (at, i) = (if t < 0.5 { line[0].0.lerp(c, t * 2.0) } else { c.lerp(line[2].0, t * 2.0 - 1.0) }, if t < 0.5 { 0 } else { 2 });
                            put(c, (at - c) * more + w * sign * wide * k, nrm + x * sign, s.uv[i].lerp(s.uv[1], 1.0 - (2.0 * t - 1.0).abs()) + u * sign * wide, s.aux[1])
                        };
                        let (l1, r1) = (rim(0.3, s.shape[0], -1.0), rim(0.3, s.shape[0], 1.0));
                        let (l2, r2) = (rim(0.72, s.shape[1], -1.0), rim(0.72, s.shape[1], 1.0));
                        m.idx.extend([a, r1, l1, l1, r1, r2, l1, r2, l2, l2, r2, b]);
                    } else {
                        let l = put(c, -w, nrm - x, s.uv[1] - u, s.aux[1]);
                        let r = put(c, w, nrm + x, s.uv[1] + u, s.aux[1]);
                        m.idx.extend([a, r, l, l, r, b]);
                    }
                } else {
                    let x = line[0].1.normalize_or(Vec3::X) * s.round;
                    let w = WIDER * if plain { 1.5 } else { 1.0 };
                    let l = put(line[0].0, -line[0].1 * w, nrm - x, s.uv[0] - u, s.aux[0]);
                    let r = put(line[0].0, line[0].1 * w, nrm + x, s.uv[0] + u, s.aux[0]);
                    let (l2, r2) = if plain { (l, r) } else {
                        let (l2, r2) = (put(line[1].0, -line[1].1 * w, nrm - x, s.uv[1] - u, s.aux[1]), put(line[1].0, line[1].1 * w, nrm + x, s.uv[1] + u, s.aux[1]));
                        m.idx.extend([l, r, r2, l, r2, l2]);
                        (l2, r2)
                    };
                    let b = put(line[2].0, Vec3::ZERO, nrm, s.uv[2], s.aux[2]);
                    m.idx.extend([l2, r2, b]);
                }
            }
            // Renderers turn the normal of a face seen from behind. So faces must look the way their normals do.
            for t in m.idx.chunks_exact_mut(3) {
                let [p, q, r] = [0, 1, 2].map(|k| m.pos[t[k] as usize] + m.spread[t[k] as usize]);
                if (q - p).cross(r - p).dot(m.nrm[t[0] as usize] + m.nrm[t[1] as usize] + m.nrm[t[2] as usize]) < 0.0 { t.swap(1, 2) }
            }
            (from, m)
        }).collect();
        Tile { plants, levels }
    }).collect::<Vec<_>>();

    // Each part counts by how much of it one sees.
    let (mut far, mut sum) = (Far { color: Vec3::ZERO, rough: 0.0, through: 0.0, sky: 0.0, tall: 0.0 }, 0f32);
    for b in tiles.iter().map(|t| &t.levels[0].1) {
        for t in b.idx.chunks_exact(3) {
            let i = t[2] as usize;
            let [p, q, r] = [0, 1, 2].map(|k| b.pos[t[k] as usize] + b.spread[t[k] as usize]);
            let w = (q - p).cross(r - p).length() * b.aux[i].y;
            let uv = (b.uv[t[0] as usize] + b.uv[t[1] as usize] + b.uv[i]) / 3.0;
            let (c, o) = (texel(&tex.albedo, uv), texel(&tex.orm, uv));
            far.color += w * linear(c);
            far.rough += w * o[1] as f32 / 255.0;
            far.through += w * o[3] as f32 / 255.0;
            far.sky += w * b.aux[i].y;
            far.tall += w * p.y.max(r.y);
            sum += w;
        }
    }
    let k = 1.0 / sum.max(1e-9);
    let far = Far { color: far.color * k, rough: far.rough * k, through: far.through * k, sky: far.sky * k, tall: far.tall * k * 1.3 };
    let real = |tile: &Tile, level: usize| facets(tile, covers, level, &place);
    // In a sparse mix a tile may be bare. The fullest speak for all.
    let mut full: Vec<&Tile> = tiles.iter().collect();
    full.sort_by_key(|t| std::cmp::Reverse(t.plants.len()));
    let (answer, (above, ground)) = rayon::join(|| Answer::measure(&full.iter().take(2).map(|t| real(t, LEVELS - 1)).collect::<Vec<_>>(), &tex), || from_above(&real(full[0], 2), &tex, &far));
    Meadow { params: p.clone(), tiles, laws, tex, far, answer, above, ground, ms: t0.ms() }
}
/// All sheets side by side, small. Returns how many lie along each side.
fn sheet(covers: &[Arc<CoverAsset>], size: u32) -> (PbrTextures, usize) {
    if covers.is_empty() {
        let blank = |kind| Tex::new(1, 1, kind, vec![128; 4]);
        return (PbrTextures { albedo: blank(TexKind::Color), normal: blank(TexKind::Normal), orm: blank(TexKind::Linear) }, 1);
    }
    let side = (1..).find(|s| s * s >= covers.len()).unwrap();
    let cell = (size.next_power_of_two().max(64) as usize / side.next_power_of_two()).max(32);
    let side = side.next_power_of_two();
    let map = |get: &dyn Fn(&CoverAsset) -> &Tex| {
        let mut mips = vec![];
        let mut c = cell;
        // Below this, one plant's colour would run into the next.
        while c >= if side == 1 { 1 } else { 16 } {
            let n = c * side;
            let mut out = vec![0u8; n * n * 4];
            for (k, a) in covers.iter().enumerate() {
                let t = get(a);
                let from = &t.mips[(t.size as usize / c).max(1).ilog2() as usize];
                let w = ((from.len() / 4) as f32).sqrt() as usize;
                for y in 0..c {
                    for x in 0..c {
                        let (i, o) = (((y * w / c) * w + x * w / c) * 4, ((k / side * c + y) * n + k % side * c + x) * 4);
                        out[o..o + 4].copy_from_slice(&from[i..i + 4]);
                    }
                }
            }
            mips.push(out);
            c /= 2;
        }
        let n = (cell * side) as u32;
        Tex { size: n, height: n, srgb: get(&covers[0]).srgb, format: TexFormat::Rgba8, mips }
    };
    (PbrTextures { albedo: map(&|c| &c.tex.albedo), normal: map(&|c| &c.tex.normal), orm: map(&|c| &c.tex.orm) }, side)
}
