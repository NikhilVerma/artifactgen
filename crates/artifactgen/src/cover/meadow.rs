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
use super::{CoverAsset, Ground, ecology::{Layer, Plant, Site, plant}};
use crate::{mesh::*, util::*};
use glam::{Quat, Vec2, Vec3, Vec3Swizzles, Vec4};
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
    /// Triangles of blades for the 100 square metres round one who stands. Closer to the ground there are more.
    pub per_100m2: f32,
    /// From this many metres on, blades stand in for the plants. At 1.1 one who stands never sees the change: only low cameras come
    /// that close.
    pub near: f32,
    /// Metres between which the blades thin out and the ground takes over.
    pub fade: (f32, f32),
    /// Width of the one texture that all blades share.
    pub texture_size: u32,
    /// How uneven the meadow is over several metres, from 0, a lawn, to 1: drier, darker, taller and lower patches. See `broad`.
    pub uneven: f32,
}
impl Default for MeadowParams {
    fn default() -> Self {
        MeadowParams { site: Site { gaps: 0.0, ..Site::default() }, variants: 4, per_100m2: 300_000.0, near: 1.1, fade: (212.0, 400.0), texture_size: 512, uneven: 0.6 }
    }
}
/// Side of a tile in metres.
pub const TILE: f32 = 2.0;
/// After this many tiles the order of the tiles begins anew.
pub const REPEAT: i32 = 16;
/// Up to this many metres every tile keeps the same blades wherever it lies. Further off each place keeps others of its tile, or the few that
/// are left would stand in rows, one bunch for each tile.
pub const OWN: f32 = 26.0;
/// Room for an eye on the move, between one look at the distances and the next.
const SLACK: f32 = 0.25;
/// How high the eye of one who stands is. The budget counts for it.
pub const EYE: f32 = 1.5;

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
    /// Beyond the first, in metres, `(first / d) ^ second` of the blades stand, each wider by as much: the same cover with fewer corners.
    pub spare: (f32, f32),
    pub fade: (f32, f32),
    /// How much sun the blades of a plant that stands alone take from each other, as `Laws::sunlit` uses it. In a meadow blades cast
    /// ordinary shadows, so there it is 0 and `sunlit` is 1.
    pub lost: (f32, f32),
}
impl Laws {
    /// The sun's share for a spot that sees this much of the sky, with the sine of the sun's height. The lower the sun, the more of the
    /// meadow its light has to pass. A renderer that draws the blades uses the same.
    pub fn sunlit(&self, sky: f32, sun_height: f32) -> f32 {
        sky.powf(self.lost.0 * sun_height.max(0.08).powf(-self.lost.1))
    }
    fn wider(&self, d: f32) -> f32 {
        (d / self.spare.0).max(1.0).powf(self.spare.1)
    }
    pub fn share(&self, d: f32) -> f32 {
        (self.crowd / d.max(1e-3)).powf(self.fall).min(1.0) / self.wider(d)
    }
    /// How wide a blade of this rank is at `d` metres, against its width in the mesh. 0 means gone.
    pub fn width(&self, d: f32, rank: f32) -> f32 {
        let s = self.share(d);
        ((s - rank) / (0.2 * s)).clamp(0.0, 1.0) * (d / self.full).max(1.0).powf(self.thin) * self.wider(d) * smoothstep(self.near * 0.85, self.near * 1.15, d)
    }
    /// The share of all heads that stands at `d` metres. They have ranks of their own, from 0 to 1.
    pub fn heads(&self, d: f32) -> f32 {
        (HEADS[0] / d.max(1e-3)).min(1.0)
    }
    /// How large the head of a flower is, against its true size. It hardly grows: where it gets smaller than a pixel it stays one, and its
    /// colour fades into the field, `(HEADS[1] / d) ^ 2` of it stays, down to none at `HEADS[2]`.
    pub fn head(&self, d: f32, rank: f32) -> f32 {
        let s = self.heads(d);
        ((s - rank) / (0.2 * s)).clamp(0.0, 1.0).sqrt() * lerp(1.0, 1.2, smoothstep(4.0, 20.0, d)) * (d / HEADS[1]).max(1.0) * smoothstep(self.near * 0.85, self.near * 1.15, d) * f32::from(d < HEADS[2])
    }
    /// How far a plant has come up, 0 to 1, where the meadow is `density` dense. Multiply the width by it and lower the plant with it.
    pub fn grown(&self, d: f32, density: f32, plant: f32) -> f32 {
        let stand = density * smoothstep(self.fade.1, self.fade.0, d);
        ((stand * 1.15 - plant) / 0.15).clamp(0.0, 1.0)
    }
}

fn patches(p: Vec2, d: f32, size: f32, k: i32, seed: u32) -> f32 {
    let q = p / size;
    let (c, f) = (q.floor().as_ivec2(), q - q.floor());
    let w = f * f * (3.0 - 2.0 * f);
    let spot = |x: i32, y: i32| (hash3(c.x + x, c.y + y, k, seed) >> 8) as f32 / 8_388_608.0 - 1.0;
    lerp(lerp(spot(0, 0), spot(1, 0), w.x), lerp(spot(0, 1), spot(1, 1), w.x), w.y) * (1.0 - smoothstep(0.3, 1.2, d * d / (1500.0 * size)))
}
/// Meadow flowers stand in drifts and leave the rest to the grass. Each kind has its own: 1 and 2. 0 grows everywhere.
fn drift_of(s: super::Species) -> u32 {
    match s { super::Species::Daisy => 1, super::Species::Dandelion => 2, _ => 0 }
}
/// The long shape of a drift, without its clumps. About three times as long as wide, so one also looks along it and not only across.
fn wide_drift(p: Vec2, kind: u32, seed: u32) -> f32 {
    let k = if kind == 1 { 155 } else { 107 };
    let long = Vec2::new(0.94 * p.x + 0.34 * p.y, (0.94 * p.y - 0.34 * p.x) / 3.0);
    smoothstep(0.25, 0.7, 0.6 * patches(long, 0.0, 6.0, k, seed) + 0.7 * patches(p, 0.0, 23.0, k + 1, seed) + 0.25 * patches(p, 0.0, 3.1, k + 3, seed))
}
/// Small loose groups beside the drifts, and where single flowers stand between them. Each 0 to 1.
fn loose_drift(p: Vec2, kind: u32, seed: u32) -> (f32, f32) {
    let k = if kind == 1 { 325 } else { 233 };
    let near = |size: f32, i: i32| patches(p, 0.0, size, k + i, seed);
    (0.8 * smoothstep(0.4, 0.9, near(4.5, 0) + 0.3 * near(1.9, 1)), smoothstep(-0.2, 0.5, near(9.0, 2)))
}
/// How dense single flowers stand. Dandelions sow themselves further.
const LONE: [f32; 2] = [0.1, 0.25];
/// How dense drift `kind` is at `p`, 0 to 1. The world decides and not the tile, so drifts don't repeat with the tiles.
fn drift(p: Vec2, kind: u32, seed: u32) -> f32 {
    if kind == 0 { return 1.0 }
    let k = if kind == 1 { 155 } else { 107 };
    // A drift is no carpet: it falls apart into clumps with gaps between them.
    let near = |size: f32, i: i32| patches(p, 0.0, size, k + i, seed);
    let (loose, lone) = loose_drift(p, kind, seed);
    let lone = LONE[kind as usize - 1] * lone;
    let wide = wide_drift(p, kind, seed).max(loose);
    if wide <= 0.0 { return lone }
    // Its edge is loose: the clumps get smaller and rarer, and do not all end at one line.
    (wide * smoothstep(0.0, 0.5, near(1.7, 2) + 0.5 * near(0.8, 3) + 0.45 * wide - 0.12)).max(lone)
}
/// Shaders know the head of a flower in a drift by this number in `rank.w`.
const HEAD: f32 = 0.4;
/// And the stem that carries it by this one.
const STALK: f32 = 0.9;
/// The same mesh, one plant after the other. `of`: the plant of each corner.
fn by_plant(m: &Blades, of: &[u32]) -> Blades {
    let mut order: Vec<u32> = (0..of.len() as u32).collect();
    order.sort_by_key(|i| of[*i as usize]);
    let mut to = vec![0; of.len()];
    for (new, old) in order.iter().enumerate() { to[*old as usize] = new as u32 }
    let mut tris: Vec<[u32; 3]> = m.idx.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect();
    tris.sort_by_key(|t| of[t[0] as usize]);
    fn pick<T: Copy>(v: &[T], order: &[u32]) -> Vec<T> { order.iter().map(|i| v[*i as usize]).collect() }
    let mut owner: Vec<(u32, u32, u32)> = vec![];
    for (n, i) in order.iter().enumerate() {
        let plant = of[*i as usize];
        match owner.last_mut() { Some(l) if l.0 == plant => l.1 = n as u32 + 1, _ => owner.push((plant, n as u32 + 1, 0)) }
    }
    let mut at = 0;
    for o in &mut owner {
        while at < tris.len() && of[tris[at][0] as usize] == o.0 { at += 1 }
        o.2 = at as u32 * 3;
    }
    Blades { pos: pick(&m.pos, &order), spread: pick(&m.spread, &order), nrm: pick(&m.nrm, &order), uv: pick(&m.uv, &order), aux: pick(&m.aux, &order), root: pick(&m.root, &order), rank: pick(&m.rank, &order),
        idx: tris.iter().flatten().map(|i| to[*i as usize]).collect(), owner }
}
/// Metres up to which all heads stand, up to which one is larger than a pixel, and from which on none are drawn: there the ground has
/// their colour.
pub const HEADS: [f32; 3] = [45.0, 55.0, 90.0];
/// How much taller a flower grows than its kind does on a lawn: some just reach the tips of the grass, some stand a hand above.
fn lift(kind: u32, plant: usize) -> f32 {
    unit(hash_u32(plant as u32 ^ 0x51f7)) * 0.7 + match kind { 0 => return 1.0, 1 => 0.85, _ => 1.15 }
}

/// The broad patches of a meadow. x: dry and pale above 0, lush and dark below. y: tall above 0, short below. Both about -1 to 1.
/// `d` is the distance from the eye: patches too small to see from there melt away. Give blades and ground the same, times
/// `MeadowParams::uneven`: colour `* (1 + x * [0.6, 0.38, 0.3])`, height `* (1 + 0.6 * y)`.
pub fn broad(p: Vec2, d: f32, seed: u32) -> Vec2 {
    let (a, b, c) = (patches(p, d, 5.0, 11, seed), patches(p, d, 13.0, 12, seed), patches(p, d, 40.0, 13, seed));
    Vec2::new(0.5 * a + 0.6 * b + 0.6 * c, 0.8 * b - 0.7 * a)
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
    /// w: raise `Laws::width` to this. Blades grow to their sides, 1. Leaves grow in every direction, 0.5. Plants of a drift have 2 more
    /// for the first kind and 4 more for the second. Their heads, 0.4, keep their own colour however far off.
    pub rank: Vec<Vec4>,
    pub idx: Vec<u32>,
    /// Which plant of its tile comes next, and up to where its corners and its `idx` go. Only for flowers of a drift, empty otherwise.
    pub owner: Vec<(u32, u32, u32)>,
}
impl Blades {
    pub fn tris(&self) -> usize {
        self.idx.len() / 3
    }
    /// Turns every face to look the way its normals do.
    pub(super) fn face_normals(&mut self) {
        for t in self.idx.chunks_exact_mut(3) {
            let [p, q, r] = [0, 1, 2].map(|k| self.pos[t[k] as usize] + self.spread[t[k] as usize]);
            if (q - p).cross(r - p).dot(self.nrm[t[0] as usize] + self.nrm[t[1] as usize] + self.nrm[t[2] as usize]) < 0.0 { t.swap(1, 2) }
        }
    }
    /// The blades as they stand `d` metres from the eye, as an ordinary mesh for an ordinary two-sided material: no shader needs to open
    /// them, and shadows work by themselves. Blades without width are left out. `density` as in `Laws::grown`.
    pub fn open(&self, laws: &Laws, d: f32, density: f32) -> MeshData {
        let mut m = MeshData::default();
        let mut new = vec![u32::MAX; self.pos.len()];
        for t in self.idx.chunks_exact(3) {
            let r = self.rank[t[0] as usize];
            if laws.width(d, r.x) * laws.grown(d, density, r.y) <= 0.0 { continue }
            for i in t.iter().map(|i| *i as usize) {
                if new[i] == u32::MAX {
                    let (r, n) = (self.rank[i], self.nrm[i]);
                    let up = laws.grown(d, density, r.y);
                    let low = self.pos[i] * Vec3::new(1.0, 0.4 + 0.6 * up, 1.0);
                    new[i] = m.push(low + self.spread[i] * if r.w > 2.0 && (r.w % 2.0 - HEAD).abs() < 0.01 { laws.head(d, r.x) } else { laws.width(d, r.x).powf(r.w % 2.0) } * up, n, self.uv[i], n.any_orthonormal_vector().extend(1.0), self.aux[i]);
                }
                m.idx.push(new[i]);
            }
        }
        m
    }
    pub fn bytes(&self) -> usize {
        self.pos.len() * 76 + self.idx.len() * 4
    }
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Tile {
    /// The plants of this tile, from its middle.
    pub plants: Vec<Plant>,
    /// Blades, and the metres from which on each mesh will do, from the eye to the nearest point of the tile (`apart`). The first holds
    /// all ranks. Each is the beginning of the one before, so one buffer of corners is enough for all.
    pub levels: Vec<(f32, Blades)>,
    /// All flowers of this tile that would stand in a full drift, up to `HEADS[2]` metres. `Meadow::flowers` picks those that do. Empty
    /// without such flowers.
    pub flowers: Vec<(f32, Blades)>,
}
impl Tile {
    /// The rank of a plant. Draw it where `Laws::grown` is above 0.
    pub fn rank(&self, plant: usize) -> f32 {
        rank_of(plant)
    }
}
/// Metres from the eye to the nearest point of a tile. `rise`: how much higher or lower than `middle` the ground gets on it.
pub fn apart(eye: Vec3, middle: Vec3, rise: f32) -> f32 {
    let d = (eye - middle).abs() - Vec3::new(TILE * 0.5, rise, TILE * 0.5);
    d.max(Vec3::ZERO).length()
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
/// One triangle of a real plant, for looking at a tile: place, normal, texture and sky light of each corner.
struct Facet { p: [Vec3; 3], n: [Vec3; 3], uv: [Vec2; 3], sky: [f32; 3], rank: f32 }
type Hit = (f32, u32, [f32; 3]);
struct Seen { n: Vec3, c: Vec3, rough: f32, sky: f32, rank: f32 }
impl Seen {
    /// Low growth in the gaps between the plants, in their own colour `c`. It lies as deep as the soil, but most of the sky reaches it: what gets lost among its own leaves is in the colour of the layer. A full
    /// meadow is laid over the ground as one, so what the gaps look like counts too.
    fn low(c: Vec3) -> Seen {
        Seen { n: Vec3::Y, c, rough: 1.0, sky: 0.9, rank: 1.0 }
    }
}
fn facets(tile: &Tile, covers: &[Arc<CoverAsset>], level: usize, place: &(dyn Fn(usize, Vec2) -> Vec2 + Sync)) -> Vec<Facet> {
    // Flowers in drifts are not everywhere, so the ground that lies everywhere has none.
    tile.plants.iter().enumerate().filter(|q| drift_of(covers[q.1.layer].params.species) == 0).flat_map(|(number, q)| {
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
            // Only the stretch of this row that the triangle crosses. Long thin shadows would cost a whole box.
            let (mut from, mut to) = (hi.x, lo.x);
            for (a, b) in [(q[0], q[1]), (q[1], q[2]), (q[2], q[0])] {
                let (t0, t1) = ((z as f32 - a.y) / (b.y - a.y), (z as f32 + 1.0 - a.y) / (b.y - a.y));
                let (t0, t1) = if a.y == b.y { (0.0, 1.0) } else { (t0.min(t1).max(0.0), t0.max(t1).min(1.0)) };
                if t0 > t1 { continue }
                let (x0, x1) = (a.x + (b.x - a.x) * t0, a.x + (b.x - a.x) * t1);
                (from, to) = (from.min(x0).min(x1), to.max(x0).max(x1));
            }
            for x in (from - 1.0).max(lo.x - 0.5).ceil() as i32..=to.min(hi.x - 0.5).floor() as i32 {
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
        Seen { n: if n.dot(eye) < 0.0 { -n } else { n }, c: linear(c), rough: r[1] as f32 / 255.0, sky: t.sky[0] * w[0] + t.sky[1] * w[1] + t.sky[2] * w[2], rank: t.rank }
    }))).collect()
}
/// Each tile from above, as an ordinary material `TILE` metres wide, and the average colour of all. No light is in it.
///
/// The fine drawing is what one sees from right above. But one who stands looks along the ground, and there tall plants hide the low ones
/// between them: a pale lawn among clover would show as bright patches that nobody sees. So over a hand's width the picture has the
/// leaf colour that low looks from all sides meet at that spot.
fn from_above(tiles: &[Vec<Facet>], tex: &PbrTextures, low: Vec3, tall: f32, through: f32) -> (Vec<PbrTextures>, Vec3) {
    // Many tiles share the room of four.
    let n = if tiles.len() <= 4 { 1024 } else { 512 };
    let all: Vec<_> = tiles.par_iter().map(|t| seen_from_above(t, tex, low, n, through)).collect();
    let map = |kind, a: &[Above], texel: &dyn Fn(&Above) -> [u8; 4]| Tex::new(n as u32, n as u32, kind, a.iter().flat_map(texel).collect());
    let count = all.len().max(1) as f32;
    (all.iter().map(|(a, _)| PbrTextures {
        albedo: as_a_field(map(TexKind::Color, a, &|s| [to_srgb8(s.c.x), to_srgb8(s.c.y), to_srgb8(s.c.z), to_u8(s.rank)]), all.iter().map(|a| a.1).sum::<Vec3>() / count),
        // The picture's right is x and its foot is z, so the green of a normal map points to -z.
        normal: map(TexKind::Normal, a, &|s| { let n = (s.n * Vec3::new(0.45, 1.0, 0.45)).normalize_or(Vec3::Y); [to_u8(n.x * 0.5 + 0.5), to_u8(-n.z * 0.5 + 0.5), to_u8(n.y * 0.5 + 0.5), 255] }),
        orm: spread_out(map(TexKind::Linear, a, &|s| [to_u8(s.sky), to_u8(s.rough), 0, to_u8(s.high / tall.max(1e-3))]), a, n),
    }).collect(), all.iter().map(|a| a.1).sum::<Vec3>() / count)
}
/// Where one dot of the picture is a hand wide or more, one looks from so far off that it stands for the whole field and not for what lies
/// between the blades: it has the mean colour of the whole layer, `field`.
fn as_a_field(mut t: Tex, field: Vec3) -> Tex {
    for (k, mip) in t.mips.iter_mut().enumerate() {
        // Quiet close by too: nothing down there should draw the eye.
        let far = lerp(0.6, 1.0, smoothstep(1.0, 5.0, k as f32));
        for p in mip.chunks_exact_mut(4) {
            let c = linear([p[0], p[1], p[2], 0]).lerp(field, far);
            p[..3].copy_from_slice(&c.to_array().map(to_srgb8));
        }
    }
    t
}
/// What a deep, closed layer of leaves gives back of the light that falls on it. Light gets caught between leaves, and each meeting takes its
/// part, so a layer gives back less than one leaf does, and is of a purer green. That is a property of the layer, as colour is of a leaf, and
/// the same in any light.
///
/// `leaf` is the share of light that a leaf reflects and lets through together, which is what the base colour of a material with
/// `diffuse_transmission` means, and `through` the part of that which goes through. Two streams of light, up and down, through many thin
/// layers with gaps (Kubelka and Munk): with `r` reflected and `t` let through, `R = (1 - t - sqrt((1 - t)^2 - r^2)) / r`. Where a leaf reflects
/// as much as it lets through that is the known `(1 - sqrt(1 - w)) / (1 + sqrt(1 - w))` with `w = r + t`.
pub fn deep_layer(leaf: Vec3, through: f32) -> Vec3 {
    let through = through.clamp(0.0, 0.95);
    Vec3::from_array(leaf.clamp(Vec3::ZERO, Vec3::ONE).to_array().map(|w| {
        let (r, a) = (w * (1.0 - through), 1.0 - w * through);
        // The same as above, without the loss of digits for dark leaves.
        r / (a + (a * a - r * r).max(0.0).sqrt()).max(1e-6)
    }))
}
/// Makes the smaller pictures as rough as the leaves in one spot are at odds: many small mirrors that face all ways are one dull surface.
/// The shorter their average normal, the wider they spread the light.
fn spread_out(mut orm: Tex, a: &[Above], mut n: usize) -> Tex {
    // For each spot the sum of normals and of the squares of what `alpha` is in GGX, roughness squared.
    let mut v: Vec<Vec4> = a.iter().map(|s| s.n.normalize_or(Vec3::Y).extend(s.rough.powi(4))).collect();
    for (k, mip) in orm.mips.iter_mut().enumerate().skip(1) {
        n /= 2;
        let far = smoothstep(2.0, 6.0, k as f32);
        v = (0..n * n).map(|i| { let (x, y) = (i % n * 2, i / n * 2); (v[y * n * 2 + x] + v[y * n * 2 + x + 1] + v[(y + 1) * n * 2 + x] + v[(y + 1) * n * 2 + x + 1]) * 0.25 }).collect();
        for (o, s) in mip.chunks_exact_mut(4).zip(&v) {
            let r = s.truncate().length().clamp(1e-3, 1.0);
            // How tightly normals with this average lie together (von Mises-Fisher), as GGX's `alpha` squared.
            let wide = (1.0 - r * r) / (r * (3.0 - r * r));
            o[1] = to_u8((s.w + wide).min(1.0).powf(0.25));
            // From afar the colour is that of the whole layer, and what leaves take from each other in there is already part of it. Only close
            // by, where blades stand over this ground, they hide some sky from it.
            o[0] = to_u8(lerp(o[0] as f32 / 255.0, 1.0, far));
        }
    }
    orm
}
/// What one spot of the ground is: leaf colour, the way the leaf faces, metres over the soil, share of the sky that reaches it.
struct Above { c: Vec3, n: Vec3, rough: f32, sky: f32, high: f32, rank: f32 }
fn seen_from_above(tile: &[Facet], tex: &PbrTextures, color: Vec3, n: usize, through: f32) -> (Vec<Above>, Vec3) {
    const SIDES: usize = 8;
    /// Sine of the angle at which one who stands sees the ground five metres off.
    const LOW: f32 = 0.3;
    /// Share of the sky, and of the height, that a leaf down in a gap has of a leaf in the open.
    const DEEP: f32 = 0.65;
    /// Share of the ground between the blades that is old, dead leaves.
    const THATCH: f32 = 0.1;
    let m = n / 2;
    let round = |k: usize, y: f32| { let a = (k as f32 + 0.3) / SIDES as f32 * std::f32::consts::TAU; Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt()) };
    let spots = |eye: Vec3, w: usize| -> Vec<(f32, Seen)> { look(tile, eye, w, tex).into_iter().map(|(high, s)| (high, s.unwrap_or_else(|| Seen::low(color)))).collect() };
    let top = spots(Vec3::Y, n);
    // In a gap one sees leaves too, further down: those of another place on the tile. Only where that is a gap as well the bare low
    // growth shows.
    let mut fine: Vec<Above> = (0..n * n).into_par_iter().map(|i| {
        let (high, s) = &top[i];
        if s.rank < 1.0 { return Above { c: s.c, n: s.n, rough: s.rough, sky: s.sky, high: *high, rank: s.rank } }
        let (x, z) = (i % n, i / n);
        let other = [(0.37, 0.61), (0.71, 0.23), (0.19, 0.83), (0.53, 0.47)].iter().map(|(a, b)| &top[(n - 1 - z + (a * n as f32) as usize) % n * n + (x + (b * n as f32) as usize) % n]).find(|t| t.1.rank < 1.0);
        // That place lies mirrored, so its leaves face the other way too.
        let (high, s, flip) = other.map_or((0.0, s, 1.0), |(h, o)| (*h, o, -1.0));
        Above { c: s.c, n: s.n * Vec3::new(1.0, 1.0, flip), rough: s.rough, sky: s.sky * DEEP, high: high * DEEP, rank: 1.0 }
    }).collect();
    let low: Vec<_> = (0..SIDES).map(|k| spots(round(k, LOW), m)).collect();
    let mean = low.iter().flatten().map(|s| s.1.c).sum::<Vec3>() / (SIDES * m * m) as f32;
    // The same for each colour: what low looks meet, against what one sees from above, both over a hand's width.
    let more: Vec<Vec<f32>> = (0..3).map(|c| {
        let met = blur((0..n * n).map(|i| { let k = i / n / 2 * m + i % n / 2; low.iter().map(|l| l[k].1.c[c]).sum::<f32>() / SIDES as f32 }).collect(), n, n / 40);
        let broad = blur(fine.iter().map(|s| s.c[c]).collect(), n, n / 40);
        met.iter().zip(broad).map(|(m, b)| (m / b.max(1e-4)).clamp(0.2, 2.0)).collect()
    }).collect();
    let thatch = Vec3::new(1.0, 0.82, 0.45) * mean.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    let ranks = even(fine.iter().map(|s| s.rank).collect(), n);
    for (i, s) in fine.iter_mut().enumerate() {
        let leaf = s.c * Vec3::new(more[0][i], more[1][i], more[2][i]);
        // The blades that stand on it show the tips. Between them one sees what lies below: old leaves, brown and dull, and a few green ones.
        // This ground is a closed low layer, and not one leaf.
        s.c = deep_layer(leaf.lerp(thatch, THATCH).min(Vec3::ONE), through);
        s.rank = ranks[i];
    }
    // From far off one sees the leaves that stand, all of them mixed. The dead ones lie below, out of sight.
    (fine, deep_layer(color, through))
}
/// The average over a square that reaches `r` cells to each side, twice, on a picture that repeats.
fn blur(mut v: Vec<f32>, n: usize, r: usize) -> Vec<f32> {
    for stride in [1, n, 1, n] {
        v = (0..n * n).into_par_iter().map(|i| {
            let along = i / stride % n;
            let first = i - along * stride;
            (0..=2 * r).map(|k| v[first + (along + n + k - r) % n * stride]).sum::<f32>() / (2 * r + 1) as f32
        }).collect();
    }
    v
}
/// Blends ranks over a centimetre or two, about what one sees as one spot, and spreads them evenly from 0 to 1 again. So where the
/// meadow is a third dense, a third of its ground is green.
fn even(mut rank: Vec<f32>, n: usize) -> Vec<f32> {
    rank = blur(rank, n, 5);
    let mut order: Vec<u32> = (0..rank.len() as u32).collect();
    order.par_sort_unstable_by(|a, b| rank[*a as usize].total_cmp(&rank[*b as usize]).then(a.cmp(b)));
    let last = (order.len() - 1) as f32;
    for (k, i) in order.into_iter().enumerate() { rank[i as usize] = k as f32 / last }
    rank
}
pub(super) fn texel(t: &Tex, uv: Vec2) -> [u8; 4] {
    let l = t.mips.len().min(3) - 1;
    let s = (t.size >> l) as usize;
    let o = ((uv.y * s as f32) as usize).min(s - 1) * s + ((uv.x * s as f32) as usize).min(s - 1);
    std::array::from_fn(|c| t.mips[l][o * 4 + c])
}
pub(super) fn linear(c: [u8; 4]) -> Vec3 {
    hex((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32)
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Meadow {
    pub params: MeadowParams,
    pub tiles: Vec<Tile>,
    pub laws: Laws,
    pub tex: PbrTextures,
    pub far: Far,
    /// Each tile from above, `TILE` metres wide, as an ordinary material for the ground between the blades: leaf colour, normals, and
    /// occlusion, roughness, no metal and height. No light is in it: your engine lights it like any other ground. The colour's alpha is
    /// the rank of the plant one sees there, so the ground thins out as the plants do. The height is 1 at `far.tall` metres. Lay the
    /// picture of the tile that `at` names, turned like it: one picture over and over would show as rows of bands.
    pub above: Vec<PbrTextures>,
    /// Colour of the closed field from afar, linear, without light: `deep_layer` of its leaves.
    pub ground: Vec3,
    /// The kind of plant of each layer.
    pub species: Vec<super::Species>,
    /// The share of the ground that heads cover from above where a drift is full: white ones, and yellow ones.
    pub bloom: [f32; 2],
    pub ms: f32,
}
impl Meadow {
    /// Nothing grows: no layers, or none with an amount. Draw your own ground alone.
    pub fn is_empty(&self) -> bool {
        self.tiles.iter().all(|t| t.plants.is_empty())
    }
    /// `broad` for this meadow.
    pub fn broad(&self, p: Vec2, d: f32) -> Vec2 {
        broad(p, d, self.params.site.seed & 0xffff) * self.params.uneven.clamp(0.0, 1.0)
    }
    /// How dense the plants of this layer stand at `p`, 0 to 1: daisies and dandelions grow in drifts, all others everywhere. Multiply the
    /// density of `Laws::grown` by it.
    pub fn drift(&self, layer: usize, p: Vec2) -> f32 {
        drift(p, drift_of(self.species[layer]), self.params.site.seed & 0xffff)
    }
    /// Are there flowers that stand in drifts? Only then is there anything in `flowers`.
    pub fn has_drifts(&self) -> bool {
        self.tiles.iter().any(|t| t.flowers.iter().any(|l| !l.1.idx.is_empty()))
    }
    /// How much of a full drift's flowers stand round `p`, white and yellow, clumps and gaps taken together. Times `bloom` it is the share of
    /// the ground they cover there: far off, where nobody sees them one by one, give the field so much of their colour.
    pub fn blooms(&self, p: Vec2) -> [f32; 2] {
        let seed = self.params.site.seed & 0xffff;
        [1, 2].map(|kind| {
            let (loose, lone) = loose_drift(p, kind, seed);
            let w = wide_drift(p, kind, seed).max(loose);
            (w * lerp(0.35, 0.85, w)).max(LONE[kind as usize - 1] * lone)
        })
    }
    /// The flowers of the drifts on `n` x `n` tiles from the tile `x`, `z` on, as one mesh for `from` metres and further. Places are from the
    /// middle of the piece. Unlike the tiles this does not repeat: it holds only the plants that stand at this place in the world, a few of
    /// a hundred, so make it when the eye comes near. `density` is how dense the meadow is at a place. Blades of a flower at the edge of its
    /// drift have a higher `rank.y`, so `Laws::grown` keeps them small. Nothing stands beyond `HEADS[2]`.
    pub fn flowers(&self, x: i32, z: i32, n: i32, from: f32, density: impl Fn(Vec2) -> f32) -> Blades {
        let mut all = Blades::default();
        for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
            let (tile, turns) = self.at(x + i, z + j);
            let t = &self.tiles[tile];
            let Some((_, b)) = t.flowers.iter().rfind(|l| l.0 <= from).or(t.flowers.first()) else { continue };
            let spin = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
            let world = Vec2::new((x + i) as f32 + 0.5, (z + j) as f32 + 0.5) * TILE;
            let mid = Vec3::new(i as f32 + 0.5 - n as f32 * 0.5, 0.0, j as f32 + 0.5 - n as f32 * 0.5) * TILE;
            // A plant at the edge lacks some of its place.
            let mut from = (0, 0);
            for (plant, corners, idx) in &b.owner {
                let (c, i) = (from.0..*corners as usize, from.1..*idx as usize);
                from = (c.end, i.end);
                let (q, rank) = (&t.plants[*plant as usize], t.rank(*plant as usize));
                let p = world + (spin * q.pos).xz();
                let most = density(p) * 1.15;
                if most <= rank { continue }
                let here = self.drift(q.layer, p);
                if here * most <= rank { continue }
                let shift = all.pos.len() as u32;
                // So that `Laws::grown` at this density lets it grow as it would at `density * here`.
                let lack = Vec4::Y * most * (1.0 - here);
                all.pos.extend(b.pos[c.clone()].iter().map(|v| spin * *v + mid));
                all.spread.extend(b.spread[c.clone()].iter().map(|v| spin * *v));
                all.nrm.extend(b.nrm[c.clone()].iter().map(|v| spin * *v));
                all.uv.extend_from_slice(&b.uv[c.clone()]);
                all.aux.extend_from_slice(&b.aux[c.clone()]);
                all.root.extend(b.root[c.clone()].iter().map(|r| (spin * Vec3::new(r.x, 0.0, r.y) + mid).xz()));
                all.rank.extend(b.rank[c.clone()].iter().map(|r| *r + lack));
                all.idx.extend(b.idx[i].iter().map(|k| k - c.start as u32 + shift));
            }
        }
        all
    }
    /// How much taller than its mesh to draw a real plant of a tile: flowers of a drift reach over the grass, all others are 1.
    pub fn lift(&self, tile: usize, plant: usize) -> f32 {
        lift(drift_of(self.species[self.tiles[tile].plants[plant].layer]), plant)
    }
    /// Which tile lies on a square of `TILE` metres, and how many quarter turns it has made.
    pub fn at(&self, x: i32, z: i32) -> (usize, u32) {
        let h = hash3(x.rem_euclid(REPEAT), z.rem_euclid(REPEAT), 5, self.params.site.seed);
        (h as usize % self.tiles.len(), (h >> 16) % 4)
    }
    /// The blades of a tile that stand from `from` metres on, with new ranks for those that stand at `OWN` metres in full width: the same ranks,
    /// dealt out anew for each place. Up to there no blade's width depends on them, and no shadow's either, which come from the first four
    /// in ten. So nobody sees the change.
    fn own_choice(&self, b: &Blades, from: f32, seed: u32) -> Blades {
        let full = self.laws.share(OWN) * 0.8 * 0.4;
        // Each blade once: its rank, and where it stands.
        let mut left: Vec<(f32, Vec2)> = b.idx.chunks_exact(3).map(|t| t[0] as usize).filter(|i| b.rank[*i].x < full).map(|i| (b.rank[i].x, b.pos[i].xz())).collect();
        left.sort_by(|a, b| a.0.total_cmp(&b.0));
        left.dedup_by(|b, a| b.0 == a.0);
        let ranks: Vec<f32> = left.iter().map(|l| l.0).collect();
        // The plants of a tile stand in tufts, and those are in the same spots wherever the tile lies. So the first ranks, which stand furthest
        // off, go to whoever is nearest to a spot picked at random anywhere on the tile.
        let mut dealt = vec![0.0; ranks.len()];
        for (k, rank) in ranks.iter().enumerate() {
            let spot = (Vec2::new(unit(hash3(k as i32, 0, 1, seed)), unit(hash3(k as i32, 0, 2, seed))) - 0.5) * TILE;
            let near = (0..left.len()).min_by(|a, b| left[*a].1.distance_squared(spot).total_cmp(&left[*b].1.distance_squared(spot))).unwrap();
            let was = left.remove(near).0;
            dealt[ranks.binary_search_by(|r| r.total_cmp(&was)).unwrap()] = *rank;
        }
        let mut out = b.clone();
        for r in &mut out.rank { if let Ok(i) = ranks.binary_search_by(|k| k.total_cmp(&r.x)) { r.x = dealt[i] } }
        if from <= OWN { return out }
        // Of the finer mesh only those stay that stand this far off.
        let most = self.laws.share(from - SLACK);
        let stays: Vec<bool> = out.rank.iter().map(|r| r.x < most).collect();
        let mut to = vec![0u32; stays.len()];
        let mut n = 0;
        for (t, s) in to.iter_mut().zip(&stays) { *t = n; n += *s as u32 }
        fn keep<T>(v: &mut Vec<T>, stays: &[bool]) { let mut s = stays.iter(); v.retain(|_| *s.next().unwrap()) }
        keep(&mut out.pos, &stays);
        keep(&mut out.spread, &stays);
        keep(&mut out.nrm, &stays);
        keep(&mut out.uv, &stays);
        keep(&mut out.aux, &stays);
        keep(&mut out.root, &stays);
        keep(&mut out.rank, &stays);
        out.idx = out.idx.chunks_exact(3).filter(|t| stays[t[0] as usize]).flatten().map(|i| to[*i as usize]).collect();
        out
    }
    /// The blades of `n` x `n` tiles as one mesh, from the tile `x`, `z` on, for `from` metres and further. Places are from the middle of
    /// the piece, on level ground. Up to `OWN` metres it shows what the single tiles show, so nothing jumps where one takes over from the
    /// other. Further off each place keeps other blades of its tile, as many as before. Tiles repeat after `REPEAT`, so a few pieces do
    /// for a whole field.
    pub fn piece(&self, x: i32, z: i32, n: i32, from: f32) -> Blades {
        let mut all = Blades::default();
        for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
            let (tile, turns) = self.at(x + i, z + j);
            let levels = &self.tiles[tile].levels;
            let b = &levels.iter().rfind(|l| l.0 <= from.min(OWN)).unwrap_or(&levels[0]).1;
            let b = &self.own_choice(b, from, hash3((x + i).rem_euclid(REPEAT), (z + j).rem_euclid(REPEAT), 9, self.params.site.seed));
            let spin = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
            let mid = Vec3::new(i as f32 + 0.5 - n as f32 * 0.5, 0.0, j as f32 + 0.5 - n as f32 * 0.5) * TILE;
            let first = all.pos.len() as u32;
            all.pos.extend(b.pos.iter().map(|p| spin * *p + mid));
            all.spread.extend(b.spread.iter().map(|p| spin * *p));
            all.nrm.extend(b.nrm.iter().map(|p| spin * *p));
            all.uv.extend(&b.uv);
            all.aux.extend(&b.aux);
            all.root.extend(b.root.iter().map(|r| (spin * Vec3::new(r.x, 0.0, r.y) + mid).xz()));
            all.rank.extend(&b.rank);
            all.idx.extend(b.idx.iter().map(|k| k + first));
        }
        all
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

/// The first ranks stand far off too, so they are as plain as can be: blades of one triangle, leaves of two. A rank keeps its shape at
/// every distance, or one would see it change.
const PLAIN: (f32, f32) = (0.05, 0.04);
/// In meshes for this many metres and more no blade bows: there a bow is a pixel or two.
const FLAT: f32 = 7.5;
/// Up to this rank blades bow. The many others fill in as single triangles.
const BOWED: f32 = 0.35;
/// Blades are this much wider than real ones, since there are fewer. Some stand for others and are wider still, up to `WIDEST`.
const WIDER: f32 = 1.1;
const WIDEST: f32 = 1.5;
/// Large leaves keep this share of their slope.
const LAID: f32 = 0.3;
/// A fallen leaf that shows less than this share of itself to low looks counts as covered.
const HIDDEN: f32 = 0.05;
/// How much more likely petals are to stay than leaves of the same size.
const FLOWERS: f32 = 6.0;
/// Triangles of a head. Close by it has petals. Farther off it is a few pixels wide: six corners, then four, then three, always with the same area.
fn corners_of_a_head(s: &Part, from: f32) -> usize {
    match s.head { Some(Head::Stem) => if from < FLAT { 4 } else { 2 }, Some(Head::Middle) if from > 14.0 => 0, _ if from > 35.0 => 1, _ if from > 16.0 => 2, _ if from > 6.0 => 4, Some(Head::Petals) => if from > 3.0 { 13 } else { 30 }, Some(Head::Whole) => if from > 3.0 { 36 } else { 112 }, _ => 8 }
}
/// Triangles that a piece takes.
fn triangles(s: &Part, rank: f32, from: f32) -> usize {
    if s.head.is_some() { return corners_of_a_head(s, from) }
    match (s.rim.is_some(), s.broad) {
        (true, _) => 6,
        (_, true) => if rank < PLAIN.1 || from > FLAT { 2 } else { 4 },
        _ => if from < FLAT && (PLAIN.0..BOWED).contains(&rank) { 3 } else { 1 },
    }
}
/// One blade or leaf, boiled down.
pub(super) struct Part {
    /// Foot, middle and tip: place, and half a width to one side.
    pub line: [(Vec3, Vec3); 3],
    pub nrm: Vec3,
    /// How much its two edges look away from each other.
    pub round: f32,
    pub uv: [Vec2; 3],
    pub half_u: f32,
    pub aux: [Vec2; 3],
    /// Half its width at one and two thirds of its length, against the middle.
    pub shape: [f32; 2],
    /// Broad leaves come to a point at both ends and grow in every direction.
    pub broad: bool,
    /// Large leaves, as they lie on the ground, keep their outline: on each side a lobe, a notch and a lobe. From the middle.
    pub rim: Option<[[(Vec3, Vec2); 3]; 2]>,
    /// The joined petals of a flower, or its middle.
    pub head: Option<Head>,
    /// Which head of its plant this belongs to.
    pub one: u32,
}
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Head {
    /// White petals round a middle.
    Petals,
    Middle,
    /// Yellow petals all over, as a dandelion has them.
    Whole,
    /// No head, but what carries it.
    Stem,
}
/// Leaves longer than this are known by their outline.
const LARGE: f32 = 0.02;
/// Joins the petals of each flower into one round piece, and its yellow middle into another. Few pieces of a plant stay, and a lone petal
/// is no flower.
fn heads((parts, mut whose): (Vec<Part>, Vec<u32>), tex: &Tex) -> (Vec<Part>, Vec<u32>) {
    // 1 for petals, 2 for the middle.
    let kind: Vec<u8> = parts.iter().map(|p| { let c = linear(texel(tex, p.uv[1])); if c.min_element() > 0.4 { 1 } else if c.x > 0.45 && c.x > c.y * 1.2 && c.z < 0.15 { 2 } else { 0 } }).collect();
    let mut found: Vec<(u8, Vec<usize>, Vec3)> = vec![];
    for (i, p) in parts.iter().enumerate().filter(|p| kind[p.0] > 0) {
        let at = p.line[1].0;
        match found.iter_mut().find(|f| f.0 == kind[i] && f.2.distance(at) < 0.035) {
            Some(f) => { f.1.push(i); f.2 = f.1.iter().map(|i| parts[*i].line[1].0).sum::<Vec3>() / f.1.len() as f32 }
            None => found.push((kind[i], vec![i], at)),
        }
    }
    found.retain(|f| f.1.len() > 3);
    let mut to: Vec<u32> = vec![u32::MAX; parts.len()];
    let joined: Vec<bool> = (0..parts.len()).map(|i| found.iter().any(|f| f.1.contains(&i))).collect();
    // A yellow middle belongs to the white petals round it, and lies right on them.
    let petals_of = |mid: Vec3| found.iter().enumerate().filter(|f| f.1.0 == 1).min_by(|a, b| a.1.2.distance(mid).total_cmp(&b.1.2.distance(mid)));
    let made: Vec<Part> = found.iter().enumerate().map(|(i, (k, all, mid))| {
        let far = all.iter().flat_map(|i| parts[*i].line.iter().map(|l| l.0.distance(*mid))).fold(0.0, f32::max);
        // It looks up, and a little to its side.
        let n = (Vec3::Y * 1.5 + all.iter().map(|i| parts[*i].nrm * parts[*i].nrm.y.signum()).sum::<Vec3>() / all.len() as f32).normalize();
        let x = n.any_orthonormal_vector() * far;
        let (id, mid) = petals_of(*mid).map_or((i, *mid), |p| (p.0, p.1.2));
        let one = &parts[all[0]];
        Part { line: [(mid - x, Vec3::ZERO), (mid, n.cross(x)), (mid + x, Vec3::ZERO)], nrm: n, round: 0.0, uv: [one.uv[1]; 3], half_u: 0.0, aux: one.aux, shape: [0.85, 0.85], broad: true, rim: None, one: id as u32, head: Some(if *k == 1 { Head::Petals } else if found.iter().any(|f| f.0 == 1) { Head::Middle } else { Head::Whole }) }
    }).collect();
    let mut out: Vec<Part> = vec![];
    for (i, p) in parts.into_iter().enumerate() { if !joined[i] { to[i] = out.len() as u32; out.push(p) } }
    for (f, p) in found.iter().zip(made) { for i in &f.1 { to[*i] = out.len() as u32 } out.push(p) }
    // What reaches up to a head carries it.
    let tops: Vec<Vec3> = out.iter().filter(|p| p.head.is_some()).map(|p| p.line[1].0).collect();
    for p in out.iter_mut().filter(|p| p.head.is_none() && !p.broad) {
        let (foot, tip) = (p.line[0].0, p.line[2].0);
        if let Some(i) = tops.iter().position(|t| t.distance(tip) < 0.02 && t.y > foot.y * 2.0 + 0.02) { (p.head, p.one, p.line[2].0) = (Some(Head::Stem), i as u32, tops[i]) }
    }
    for w in &mut whose { if *w != u32::MAX { *w = to[*w as usize] } }
    (out, whose)
}
/// Splits a plant's mesh into the pieces it was built from. Also says to which piece each triangle belongs.
pub(super) fn parts(m: &MeshData) -> (Vec<Part>, Vec<u32>) {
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
        let rim = (broad && len > LARGE).then(|| [-1.0f32, 1.0].map(|hand| {
            // The point furthest out in each twelfth of the length.
            let edge: Vec<(f32, u32)> = (0..12).map(|k| g.iter().filter(|v| ((t(v.1) * 12.0) as usize).min(11) == k).map(|v| ((at(v.1) - a).dot(side) * hand, v.1)).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap_or((0.0, g[0].1))).collect();
            let most = |from: usize, to: usize| (from..to).max_by(|a, b| edge[*a].0.total_cmp(&edge[*b].0)).unwrap();
            let notch = (4..8).max_by(|a, b| { let deep = |k: usize| edge[most(1, k)].0.min(edge[most(k + 1, 11)].0) - edge[k].0; deep(*a).total_cmp(&deep(*b)) }).unwrap();
            [most(1, notch), notch, most(notch + 1, 11)].map(|k| (at(edge[k].1) - ends[1].0, m.uv[edge[k].1 as usize]))
        }));
        for v in g { number[v.1 as usize] = count }
        count += 1;
        Some(Part { head: None, one: 0, line, nrm, round, uv: ends.map(|e| e.1), half_u, aux: ends.map(|e| e.2), shape: { let at = |c: f32| (g.iter().filter(|v| (t(v.1) - c).abs() < 0.17).map(|v| (at(v.1) - ends[1].0).dot(side).abs()).fold(0.0, f32::max) / across.max(1e-5)).clamp(0.3, 1.0); [at(0.3), at(0.72)] }, broad, rim })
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
    // Grass closes up between flowers and leaves no hole where a drift ends. So they grow without knowing of each other.
    let only = |flowers: bool| -> Vec<Layer> { layers.iter().map(|l| if (drift_of(l.plant.species) > 0) == flowers { l.clone() } else { Layer { amount: -9.0, ..l.clone() } }).collect() };
    let mut field = plant(&site, &only(false), ground, &[]);
    if layers.iter().any(|l| drift_of(l.plant.species) > 0) { field.extend(plant(&Site { seed: site.seed ^ 0xf10, ..site.clone() }, &only(true), ground, &[])) }
    let mut own: Vec<Vec<Plant>> = vec![vec![]; count as usize];
    for mut q in field {
        let at = Vec2::new(q.pos.x, q.pos.z) + wide * 0.5;
        if at.min_element() < 0.0 || at.x >= wide.x || at.y >= wide.y { continue }
        let c = (at / TILE).floor();
        let k = c.y as u32 * cols + c.x as u32;
        if k >= count { continue }
        let mid = (c + 0.5) * TILE - wide * 0.5;
        q.pos = Vec3::new(q.pos.x - mid.x, q.pos.y - ground.height(q.pos.x, q.pos.z), q.pos.z - mid.y);
        // The daisy of a lawn would drown in a meadow. The one that grows there has heads twice as wide.
        if layers[q.layer].plant.species == super::Species::Daisy { q.scale *= 2.0 }
        own[k as usize].push(q);
    }
    let shapes: Vec<Vec<(Vec<Part>, Vec<u32>)>> = covers.par_iter().map(|c| c.variants.par_iter().map(|v| { let p = parts(&v[1]); if matches!(c.params.species, super::Species::Daisy | super::Species::Dandelion) { heads(p, &c.tex.albedo) } else { p } }).collect()).collect();
    let (mut tex, side) = sheet(covers, p.texture_size);
    for c in tex.albedo.mips.iter_mut().flat_map(|m| m.chunks_exact_mut(4)) {
        let mixed = in_a_field(linear([c[0], c[1], c[2], 0]));
        c[..3].copy_from_slice(&mixed.to_array().map(to_srgb8));
    }
    let place = |l: usize, uv: Vec2| (Vec2::new((l % side) as f32, (l / side) as f32) + uv) / side as f32;

    let near = p.near.max(0.3);
    let laws = Laws { near, crowd: near.max(1.5), fall: 1.4, full: 4.0, thin: 0.9, spare: (8.0, 0.12), fade: p.fade, lost: (0.0, 1.0) };
    let mut starts = vec![0.0, laws.crowd + SLACK];
    while starts.last().unwrap() * 1.35 < p.fade.1 * 0.8 { starts.push(starts.last().unwrap() * 1.35) }
    // The budget counts with these. The meshes come in finer steps between them, and leave out more.
    let fine: Vec<f32> = std::iter::once(0.0).chain(starts[1..].iter().flat_map(|s| [*s, *s * 1.162])).collect();
    let holds = |from: f32| laws.share((from - SLACK).max(1e-3));
    // Of the 100 square metres round one who stands, how many each mesh covers, on average over all places on a tile.
    let edge = (100.0 / std::f32::consts::PI).sqrt();
    let mut covers_m2 = vec![0f32; starts.len()];
    for i in 0..16 {
        let eye = Vec2::new((i % 4) as f32 + 0.5, (i / 4) as f32 + 0.5) / 4.0 * TILE;
        for c in 0..100 {
            let mid = Vec2::new((c % 10) as f32 - 4.5, (c / 10) as f32 - 4.5) * TILE;
            let inside = (0..64).filter(|k| (mid + (Vec2::new((k % 8) as f32, (k / 8) as f32) / 8.0 - 0.4375) * TILE - eye).length() < edge).count() as f32 / 64.0;
            covers_m2[starts.iter().rposition(|s| *s <= apart(eye.extend(EYE).xzy(), mid.extend(0.0).xzy(), 0.0)).unwrap()] += inside * TILE * TILE / 16.0;
        }
    }

    struct Kept { plant: usize, layer: usize, part: usize, key: f32, seen: f32, stands_for: f32, head: bool, rank: f32 }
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
        // What large leaves would show to low looks if nothing stood before them, and what they do show.
        let mut bare: Vec<Vec<(f32, f32)>> = seen.iter().map(|s| vec![(0.0, 0.0); s.len()]).collect();
        for (k, y) in [0.15f32, 0.4, 0.8].into_iter().enumerate() {
            let a = k as f32 * 2.1;
            let eye = Vec3::new(a.cos() * (1.0 - y * y).sqrt(), y, a.sin() * (1.0 - y * y).sqrt());
            for h in hits(corners.iter().copied(), eye, 512) { if let Some((i, p)) = whose.get(h.1 as usize) {
                seen[*i as usize][*p as usize] += 1.0;
                if k < 2 { bare[*i as usize][*p as usize].1 += 1.0 }
            } }
            if k < 2 { for (t, (i, p)) in corners.iter().zip(&whose) {
                let q = t.map(|p| (Vec2::new(p.x, p.z) - Vec2::new(eye.x, eye.z) * (p.y / eye.y)) / TILE * 512.0);
                bare[*i as usize][*p as usize].0 += (q[1] - q[0]).perp_dot(q[2] - q[0]).abs() * 0.5;
            } }
        }
        let mut all = vec![];
        for (i, q) in plants.iter().enumerate() {
            let shapes = &shapes[q.layer][q.variant % shapes[q.layer].len()].0;
            // Plants that stand in a thin meadow too have more blades, or it would be single blades there and no tufts.
            let dense = lerp(2.4, 0.55, rank_of(i).sqrt());
            for (k, n) in seen[i].iter().enumerate().filter(|s| *s.1 > 0.0) {
                // Few blades hide little. So a fallen leaf that the real plants mostly hide stays away.
                if shapes[k].rim.is_some() && bare[i][k].1 < bare[i][k].0 * HIDDEN { continue }
                let u = unit(hash3(i as i32, k as i32, q.layer as i32, 0x51)).max(1e-6);
                // Petals and seed heads are small, but they are the light points one looks for.
                let c = linear(texel(&covers[q.layer].tex.albedo, shapes[k].uv[1]));
                let head = matches!(layers[q.layer].plant.species, super::Species::Daisy | super::Species::Dandelion | super::Species::Plantain) && shapes[k].line[1].0.y > covers[q.layer].variants[q.variant % covers[q.layer].variants.len()][1].bounds().1.y * 0.85;
                let flower = head || c.x > 0.5 && (c.z > 0.4 || c.z < 0.03);
                let n = n * dense * if flower { FLOWERS } else { 1.0 };
                // The heads of a drift are what one sees from afar, so they go last. A head and its middle go together.
                let first = shapes[k].head.is_some() && drift_of(layers[q.layer].plant.species) > 0;
                let (u, n) = if first { (unit(hash3(i as i32, 7, q.layer as i32, 0x51)).max(1e-6), 1.0) } else { (u, n) };
                all.push(Kept { plant: i, layer: q.layer, part: k, key: -u.ln() / n, seen: n, stands_for: 1.0, head: first, rank: 0.0 });
            }
        }
        all.sort_by(|a, b| a.key.total_cmp(&b.key));
        let (mut heads, mut all): (Vec<_>, Vec<_>) = all.into_iter().partition(|k| k.head);
        // As many pieces as the budget pays for, best first.
        let kinds: Vec<&Part> = all.iter().map(|k| { let q = &plants[k.plant]; &shapes[q.layer][q.variant % shapes[q.layer].len()].0[k.part] }).collect();
        let cost = |count: usize| starts.iter().zip(&covers_m2).map(|(from, m2)| {
            let stand = ((count as f32 * holds(*from)).ceil() as usize).min(count);
            kinds[..stand].iter().enumerate().map(|(r, s)| triangles(s, r as f32 / count as f32, *from)).sum::<usize>() as f32 / (TILE * TILE) * m2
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
        // Heads have ranks of their own, from the lowest on, and take none from the grass: so both last as far as they should.
        let count = all.len() as f32;
        let tops = heads.len() as f32;
        for (r, k) in heads.iter_mut().enumerate() {
            k.rank = r as f32 / tops;
            // Stems show close by. Far off they would stand there as a pale fringe.
            let q = &plants[k.plant];
            if shapes[k.layer][q.variant % shapes[k.layer].len()].0[k.part].head == Some(Head::Stem) { k.rank *= 0.16 }
        }
        for (r, k) in all.iter_mut().enumerate() { k.rank = r as f32 / count }
        all.extend(heads);
        all.sort_by(|a, b| a.rank.total_cmp(&b.rank));
        all
    }).collect();
    let tiles = own.into_iter().zip(&picked).map(|(plants, kept)| {
        let one = |from: f32, flowers: bool| -> (f32, Blades) {
            let most = holds(from);
            let mut m = Blades::default();
            let mut of = vec![];
            for k in kept {
                if (drift_of(layers[k.layer].plant.species) > 0) != flowers { continue }
                let rank = k.rank;
                let k_plant = k.plant as i32;
                let bloom = k.head && shapes[k.layer][plants[k.plant].variant % shapes[k.layer].len()].0[k.part].head != Some(Head::Stem);
                if rank >= if bloom { laws.heads((from - SLACK).max(1e-3)) } else { most } { continue }
                let q = &plants[k.plant];
                let s = &shapes[k.layer][q.variant % shapes[k.layer].len()].0[k.part];
                let plain = triangles(s, rank, from) == 1;
                let turn = |v: Vec3| q.rot * v;
                let grows = Vec3::new(1.0, if k.head { lift(drift_of(layers[k.layer].plant.species), k.plant) } else { 1.0 }, 1.0);
                // One knows the size of a fallen leaf, so only small things grow.
                let large = s.rim.is_some();
                let more = if large { 1.0 } else { if s.broad { k.stands_for.sqrt() } else { (WIDER * k.stands_for.powf(0.8)).min(WIDEST) } };
                let mut line = s.line.map(|(c, w)| (turn(c * q.scale * grows) + q.pos, turn(w * q.scale) * more));
                let mut nrm = turn(s.nrm);
                // A fallen leaf is crumpled, and some of it always faces the sky. As one flat plate it would turn all black against the sun.
                if large {
                    let mid = line[1].0.y;
                    for (c, w) in &mut line { c.y = mid + (c.y - mid) * LAID; w.y *= LAID }
                    nrm = Vec3::new(nrm.x * LAID, nrm.y, nrm.z * LAID).normalize_or(Vec3::Y);
                }
                let row = Vec4::new(rank, rank_of(k.plant), layers[k.layer].plant.species.give().1, if k.head { if s.head == Some(Head::Stem) { STALK } else { HEAD } } else if large { 0.2 } else if s.broad { 0.5 } else { 1.0 } + 2.0 * drift_of(layers[k.layer].plant.species) as f32);
                let mut put = |c: Vec3, off: Vec3, n: Vec3, uv: Vec2, aux: Vec2| {
                    m.pos.push(c);
                    m.spread.push(off);
                    m.nrm.push(n.normalize_or(nrm));
                    m.uv.push(place(k.layer, uv));
                    m.aux.push(aux);
                    m.root.push(Vec2::new(q.pos.x, q.pos.z));
                    m.rank.push(row);
                    of.push(k.plant as u32);
                    m.pos.len() as u32 - 1
                };
                let u = Vec2::new(s.half_u, 0.0);
                if s.head == Some(Head::Stem) {
                    // It carries a head, so it does not end in a point. A stalk is round and thin: one sees its width, not half its skin.
                    let rows: &[(usize, f32)] = if from < FLAT { &[(0, 0.5), (1, 0.45), (2, 0.38)] } else { &[(0, 0.5), (2, 0.38)] };
                    let x = line[0].1.normalize_or(Vec3::X) * s.round;
                    let ends: Vec<[u32; 2]> = rows.iter().map(|(r, w)| [-1.0, 1.0].map(|side| put(line[*r].0, line[0].1 * side * *w, nrm + x * side, s.uv[*r] + u * side, s.aux[*r]))).collect();
                    for e in ends.windows(2) { m.idx.extend([e[0][0], e[0][1], e[1][1], e[0][0], e[1][1], e[1][0]]) }
                } else if let Some(head) = s.head {
                    let (c, n) = (line[1].0, corners_of_a_head(s, from));
                    // No two look the same way: most lean by 10 to 50 degrees, a few hang, some are half shut.
                    let own = |i: i32| unit(hash3(k_plant, i, s.one as i32, 0x2f1));
                    let (hangs, shut) = (own(1) < 0.04, own(2) < 0.16);
                    let lean = if hangs { lerp(1.6, 2.2, own(3)) } else { lerp(0.17, 0.87, own(3)) };
                    let way = own(4) * std::f32::consts::TAU;
                    let nrm = Quat::from_axis_angle(Vec3::new(way.cos(), 0.0, way.sin()), lean) * Vec3::Y;
                    let size = lerp(0.9, 1.18, own(5));
                    // A dandelion is 3.5 to 4.5 cm wide.
                    let long = size * if head == Head::Whole { 0.0190 * q.scale } else { (line[2].0 - c).length() };
                    let x = nrm.any_orthonormal_vector() * long;
                    let z = nrm.cross(x);
                    let lift = nrm * long;
                    let round = |i: f32, n: usize| { let (sin, cos) = (i / n as f32 * std::f32::consts::TAU).sin_cos(); x * cos + z * sin };
                    // Daisies are shallow cups round a raised middle, dandelions are domes. `rim`: how far the edge stands above the middle.
                    let (wide, rim) = match head { Head::Middle => (if shut { 0.8 } else { 1.0 }, -0.5), _ if shut => (0.5, 0.9), Head::Petals => (1.0, lerp(0.1, 0.35, own(6))), _ => (1.0, -0.5) };
                    let c = if head == Head::Middle { c + lift * 0.85 } else { c };
                    if n == 0 {
                    } else if n <= 4 {
                        let (corners, same) = (n + 2, [1.555, 1.253, 1.15, 1.1][n - 1]);
                        let edge: Vec<u32> = (0..corners).map(|i| put(c, round(i as f32, corners) * wide * same, nrm, s.uv[1], s.aux[1])).collect();
                        for i in 1..=n { m.idx.extend([edge[0], edge[i], edge[i + 1]]) }
                    } else if n <= 8 {
                        let mid = put(c, lift * (-rim).max(0.0), nrm, s.uv[1], s.aux[1]);
                        let edge: Vec<u32> = (0..n).map(|i| { let way = round(i as f32, n) * wide; put(c, way + lift * rim.max(0.0), nrm - way / long * rim * 1.4, s.uv[1], s.aux[1]) }).collect();
                        for i in 0..n { m.idx.extend([mid, edge[i], edge[(i + 1) % n]]) }
                    } else {
                        // Close by it has petals. A dandelion is a dome of narrow florets in rings, upright in the middle and flat at the rim,
                        // as the plant itself has them (`species.rs`). A daisy has one ring.
                        let one = |i: usize, ring: usize, k: i32| unit(hash3(i as i32, ring as i32 * 8 + k, k_plant, 0x77)) - 0.5;
                        let closed = if shut { 0.45 } else { 1.0 };
                        if head == Head::Whole {
                            // Unopened florets close the middle.
                            let mid = put(c, lift * 0.62 , nrm, s.uv[1], s.aux[1]);
                            let bed: Vec<u32> = (0..8).map(|i| { let way = round(i as f32, 8) * 0.55 * closed; put(c, way + lift * 0.24, nrm + way / long * 1.2, s.uv[1], s.aux[1] * Vec2::new(1.0, 0.8)) }).collect();
                            for i in 0..8 { m.idx.extend([mid, bed[i], bed[(i + 1) % 8]]) }
                        }
                        let mut floret = |a: f32, foot: (f32, f32), open: f32, reach: f32, half: f32, tilt: f32| {
                            let (sin, cos) = a.sin_cos();
                            let out = (x * cos + z * sin) / long;
                            let dir = out * open.sin() + nrm * open.cos();
                            let side = nrm.cross(out);
                            let base = (out * foot.0 + nrm * foot.1) * long;
                            let end = base + dir * reach * long;
                            let n = nrm * open.sin() - out * open.cos() + side * tilt;
                            let n = if head == Head::Whole { n + out * 0.8 * open.sin() } else { n };
                            let (i, l, r) = (put(c, base, n, s.uv[1], s.aux[1] * Vec2::new(1.0, 0.7)), put(c, end - side * half * long, n, s.uv[1], s.aux[1]), put(c, end + side * half * long, n, s.uv[1], s.aux[1]));
                            m.idx.extend([i, l, r]);
                        };
                        if head == Head::Whole {
                            let rings: &[usize] = if n > 60 { &[5, 8, 11, 14, 18, 22, 26] } else { &[5, 9, 14] };
                            for (ring, count) in rings.iter().enumerate() {
                                let q = ring as f32 / (rings.len() - 1) as f32;
                                for i in 0..*count {
                                    let a = (i as f32 + 0.5 * one(i, ring, 0) + 0.37 * ring as f32) / *count as f32 * std::f32::consts::TAU;
                                    let half = std::f32::consts::PI * (0.12 + 0.88 * q) / *count as f32 * 1.02;
                                    floret(a, (0.04 + 0.21 * q, 0.32 - 0.26 * q), (0.09 + 1.24 * q + 0.22 * one(i, ring, 1)) * closed, lerp(0.37, 0.76, q) * (1.0 + 0.14 * one(i, ring, 2)), half, 0.9 * one(i, ring, 3));
                                }
                            }
                        } else {
                            for i in 0..n {
                                let open = (1.5 - rim.max(0.0) - 0.14 * (i % 2) as f32 + 0.2 * one(i, 0, 1)) * if shut { 0.55 } else { 1.0 };
                                floret((i as f32 + 0.3 * one(i, 0, 0)) / n as f32 * std::f32::consts::TAU, (0.2, 0.0), open, 0.8 * (1.0 + 0.18 * one(i, 0, 2)), std::f32::consts::PI / n as f32 * 0.92, 0.6 * one(i, 0, 3));
                            }
                        }
                    }
                } else if s.broad {
                    // It grows from its middle in every direction.
                    let c = line[1].0;
                    let w = line[1].1;
                    let x = w.normalize_or(Vec3::X) * s.round;
                    let a = put(c, (line[0].0 - c) * more, nrm, s.uv[0], s.aux[0]);
                    let b = put(c, (line[2].0 - c) * more, nrm, s.uv[2], s.aux[2]);
                    if let Some(rim) = &s.rim {
                        // Lobes and notches run on to the same place on the picture.
                        let [l, r] = [&rim[0], &rim[1]].map(|side| side.map(|(off, uv)| { let mut off = turn(off * q.scale); off.y *= LAID; put(c, off, nrm, uv, s.aux[1]) }));
                        m.idx.extend([a, r[0], l[0], l[0], r[0], r[1], l[0], r[1], l[1], l[1], r[1], r[2], l[1], r[2], l[2], l[2], r[2], b]);
                    } else if triangles(s, rank, from) == 4 {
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
                    let l = put(line[0].0, -line[0].1, nrm - x, s.uv[0] - u, s.aux[0]);
                    let r = put(line[0].0, line[0].1, nrm + x, s.uv[0] + u, s.aux[0]);
                    let (l2, r2) = if plain { (l, r) } else {
                        let (l2, r2) = (put(line[1].0, -line[1].1, nrm - x, s.uv[1] - u, s.aux[1]), put(line[1].0, line[1].1, nrm + x, s.uv[1] + u, s.aux[1]));
                        m.idx.extend([l, r, r2, l, r2, l2]);
                        (l2, r2)
                    };
                    let b = put(line[2].0, Vec3::ZERO, nrm, s.uv[2], s.aux[2]);
                    m.idx.extend([l2, r2, b]);
                }
            }
            // Renderers turn the normal of a face seen from behind. So faces must look the way their normals do.
            m.face_normals();
            (from, if flowers { by_plant(&m, &of) } else { m })
        };
        let bake = |flowers: bool| -> Vec<(f32, Blades)> {
        let mut levels: Vec<(f32, Blades)> = fine.iter().filter(|f| !flowers || **f < HEADS[2]).map(|&from| one(from, flowers)).collect();
        // Close by all blades stand, whichever the step.
        levels.dedup_by(|b, a| b.1.tris() == a.1.tris());
        levels };
        let levels = bake(false);
        if !layers.iter().any(|l| drift_of(l.plant.species) > 0) { return (Tile { plants, levels, flowers: vec![] }, [0.0; 2]) }
        let flowers = bake(true);
        // How much ground heads cover from above, measured on plain ones, which hide nothing of themselves. Heads lean, so about half of what
        // they have shows, and two tenths of a head is its middle. A meadow that ends at a few metres has the same heads.
        let (_, b) = one(8.0, true);
        let heads = [1.0, 2.0].map(|kind| b.idx.chunks_exact(3).filter(|t| { let w = b.rank[t[0] as usize].w; (w / 2.0).floor() == kind && (w % 2.0 - HEAD).abs() < 0.01 }).map(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| b.spread[t[k] as usize]);
            (b - a).cross(c - a).length() * 0.25
        }).sum::<f32>() / (TILE * TILE));
        (Tile { plants, levels, flowers }, heads)
    }).collect::<Vec<_>>();
    let bloom = [0, 1].map(|k| tiles.iter().map(|t| t.1[k]).sum::<f32>() / tiles.len().max(1) as f32);
    let tiles: Vec<Tile> = tiles.into_iter().map(|t| t.0).collect();

    // Each part counts by how much of it one sees.
    let (mut far, mut sum) = (Far { color: Vec3::ZERO, rough: 0.0, through: 0.0, sky: 0.0, tall: 0.0 }, 0f32);
    for b in tiles.iter().map(|t| &t.levels[0].1) {
        for t in b.idx.chunks_exact(3).filter(|t| b.rank[t[0] as usize].w < 2.0) {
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
    // Seedlings have the colour of the plants above them.
    let (above, ground) = from_above(&tiles.iter().map(|t| real(t, 2)).collect::<Vec<_>>(), &tex, far.color, far.tall, far.through);
    Meadow { params: p.clone(), tiles, laws, tex, far, above, ground, bloom, species: layers.iter().map(|l| l.plant.species).collect(), ms: t0.ms() }
}
/// A leaf's green as it is on average in a field of many kinds and ages: less yellow and less pure than that of one fresh leaf. Straw and
/// petals stay as they are.
fn in_a_field(c: Vec3) -> Vec3 {
    let green = smoothstep(0.05, 0.3, (c.y - c.x.max(c.z)) / c.y.max(1e-4));
    let bright = c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    c.lerp(c.lerp(bright * Vec3::new(0.7, 1.05, 0.6), 0.2) * Vec3::new(0.93, 1.0, 1.0), green)
}
/// All sheets side by side, small. Returns how many lie along each side.
pub(super) fn sheet(covers: &[Arc<CoverAsset>], size: u32) -> (PbrTextures, usize) {
    if covers.is_empty() {
        let blank = |kind| Tex::new(1, 1, kind, vec![128; 4]);
        return (PbrTextures { albedo: blank(TexKind::Color), normal: blank(TexKind::Normal), orm: blank(TexKind::Linear) }, 1);
    }
    let side = (1..).find(|s| s * s >= covers.len()).unwrap();
    let cell = (size.clamp(64, 8192).next_power_of_two() as usize / side.next_power_of_two()).max(32);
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

#[cfg(test)]
mod tests {
    use super::*;
    /// Pale low growth between tall dark plants: from right above it is half of the picture, but who stands hardly sees it.
    #[test]
    fn low_growth_between_tall_plants_does_not_shine() {
        let blank = |kind, v: [u8; 4]| Tex::new(8, 8, kind, v.repeat(64));
        // Left half dark, right half pale.
        let albedo = Tex::new(8, 8, TexKind::Color, (0..64).flat_map(|i| if i % 8 < 4 { [40, 60, 20, 255] } else { [180, 190, 90, 255] }).collect());
        let tex = PbrTextures { albedo, normal: blank(TexKind::Normal, [128, 128, 255, 255]), orm: blank(TexKind::Linear, [255, 200, 0, 80]) };
        let plate = |x: f32, wide: f32, y: f32, u: f32| [[0usize, 1, 2], [0, 2, 3]].map(|i| {
            let p = [Vec3::new(x, y, -1.0), Vec3::new(x, y, 1.0), Vec3::new(x + wide, y, 1.0), Vec3::new(x + wide, y, -1.0)];
            Facet { p: i.map(|i| p[i]), n: [Vec3::Y; 3], uv: [Vec2::new(u, 0.5); 3], sky: [1.0; 3], rank: 0.5 }
        });
        let wall = |x: f32, tall: f32| [[0usize, 1, 2], [0, 2, 3]].map(|i| {
            let p = [Vec3::new(x, 0.0, -1.0), Vec3::new(x, 0.0, 1.0), Vec3::new(x, tall, 1.0), Vec3::new(x, tall, -1.0)];
            Facet { p: i.map(|i| p[i]), n: [Vec3::X; 3], uv: [Vec2::new(0.2, 0.5); 3], sky: [1.0; 3], rank: 0.5 }
        });
        // Stripes of 20 cm, the dark ones `tall` metres high.
        let shine = |tall: f32| {
            let f: Vec<Facet> = (0..5).flat_map(|k| { let x = k as f32 * 0.4 - 1.0; [plate(x, 0.2, tall, 0.2), wall(x, tall), wall(x + 0.2, tall), plate(x + 0.2, 0.2, 0.01, 0.8)] }).flatten().collect();
            let (c, _) = seen_from_above(&f, &tex, Vec3::splat(0.05), 256, 0.0);
            let mean = |pale: bool| { let v: Vec<f32> = c.iter().enumerate().filter(|(i, _)| ((i % 256) as f32 / 256.0 * 10.0) as usize % 2 == pale as usize).map(|(_, s)| s.c.y).collect(); v.iter().sum::<f32>() / v.len() as f32 };
            (mean(true), mean(false))
        };
        let (flat, tall) = (shine(0.011), shine(0.25));
        println!("pale and dark stripes: {flat:.4?} where all is flat, {tall:.4?} between tall plants");
        assert!(flat.0 > flat.1 * 5.0);
        // The pale stripe against itself. Against the dark one it would say less: a tenth of the ground is dead leaves, and those lift the dark
        // stripe where all is flat, so their colour would move the limit.
        assert!(tall.0 < flat.0 * 0.25, "the pale stripes keep {:.2} of their light between tall plants", tall.0 / flat.0);
        assert!(tall.0 / tall.1 < flat.0 / flat.1, "and stand out more than where all is flat");
    }
}
