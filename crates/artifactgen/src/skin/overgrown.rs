//! Lets a finished cliff grow over. One field, measured on the triangles, says how damp, sheltered and well held each spot is. The
//! moss in the maps and every plant read that same field, so nothing grows where it could not live, and bare rock stays between.
use super::*;
use crate::cover::{CoverParams, Species, generate_cover};
use crate::tree::{hanging_moss, hanging_threads};
use crate::{MeshData, PbrTextures, Tex, TexFormat, TexKind};
use glam::{Quat, Vec2};
use rayon::prelude::*;
use std::collections::HashMap;

/// How a cliff grows over. With `amount` 0, the default, `overgrow` hands everything back as it came.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Overgrown {
    /// 0 bare .. 1 all that can live here.
    pub amount: f32,
    pub seed: u32,
    /// Most plants of each kind. Past some 4000 square metres they also stand further apart, as the places tried on one cliff have a limit.
    pub most: u32,
}
impl Default for Overgrown {
    fn default() -> Self {
        Overgrown { amount: 0.0, seed: 1, most: 6000 }
    }
}
/// The bare cliff: its final triangles in metres, Y up, and its maps before they are packed. Bake it without moss of its own.
///
/// UVs from 0 to 1, no repeats. Flattened faces and conflicting patches stay bare. Specks up to four texels share the first surface.
/// Panels that meet have to come as one mesh, or water, moss and plants stop at the joint.
pub struct Host<'a> {
    pub mesh: &'a MeshData,
    pub tex: PbrTextures,
    /// Red says where roots find a crack, as in `Sheet::mask`. None: only the shape counts.
    pub mask: Option<&'a Tex>,
}
/// Why a host cannot grow over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GrowError {
    /// Positions, UVs or triangles do not belong together, or are not numbers.
    Mesh,
    /// A UV lies outside 0 to 1. A picture that repeats would show the same moss everywhere.
    Repeats,
    /// No face can be painted, or more than a fifth of the surface has collapsed UVs.
    Collapsed,
    /// Share of surface lost to collapsed UVs and conflicting overlaps together, 0..1.
    Overlaps(f32),
    /// More than two million triangles. Hand over a lighter mesh, or grow parts of the cliff that do not touch.
    Large,
    /// Maps or mask are packed or compressed, or the maps are not of one size.
    Maps,
}
impl std::fmt::Display for GrowError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            GrowError::Mesh => write!(f, "the mesh is broken: every corner needs a position and a UV that are numbers, and every triangle three corners that exist"),
            GrowError::Repeats => write!(f, "UVs have to stay between 0 and 1: moss grows into the picture, so the picture cannot repeat"),
            GrowError::Collapsed => write!(f, "too little room for moss: unwrap the mesh so at least 80% of its surface has area in the picture"),
            GrowError::Overlaps(s) => write!(f, "{:.1} % of the surface has collapsed or conflicting UVs: unwrap the mesh so that each face has its own spot", s * 100.0),
            GrowError::Large => write!(f, "more than {LIMIT} triangles: use a lighter mesh, or grow parts of the cliff that do not touch"),
            GrowError::Maps => write!(f, "grow over the maps before they are packed or compressed: RGBA with 8 bits, all three of one size"),
        }
    }
}
impl std::error::Error for GrowError {}
// A thread left by an atlas cut still shelters its neighbours, but has no place for moss or roots.
fn face_cross(m: &MeshData, t: &[u32]) -> Vec3 {
    let p = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
    (p[1] - p[0]).cross(p[2] - p[0])
}
fn has_room(m: &MeshData, t: &[u32]) -> bool {
    let u = [0, 1, 2].map(|k| m.uv[t[k] as usize]);
    let long = (u[1] - u[0]).length().max((u[2] - u[1]).length()).max((u[0] - u[2]).length());
    (u[1] - u[0]).perp_dot(u[2] - u[0]).abs() > long * 3e-7
}
// The same buffer first records the host face at each texel, then the
// growth triangle. A shared texel stays bare through both passes and padding.
const BARE: u32 = u32::MAX - 1;
// The growth field has at most LIMIT triangles. Use the spare high byte
// for distance during padding, then for the remaining tilt during paint.
// Store the complement so untouched triangle indices mean full coverage.
const INDEX: u32 = 0x00ff_ffff;
const _: () = assert!(LIMIT < INDEX as usize - 1);
fn triangle(sample: u32) -> usize { (sample & INDEX) as usize }
fn strength(sample: u32) -> u8 { 255 - (sample >> 24) as u8 }
fn with_strength(sample: u32, value: u8) -> u32 { (sample & INDEX) | ((255 - value as u32) << 24) }
struct Layout {
    usable: Vec<bool>,
    piece: Vec<u32>,
    pixels: Vec<u32>,
    width: usize,
    height: usize,
    skipped_area: f32,
    skipped_share: f32,
}
impl Layout {
    // Distance to a conflict in 200ths of the maximum fade width. Two sweeps along the
    // surface, stopping at chart edges. Start halfway to a blocked sample.
    fn fringe(&mut self, mesh: &MeshData, field: &GrowthField) {
        if !self.pixels.contains(&BARE) { return }
        let w = self.width;
        let size = Vec2::new(w as f32, self.height as f32);
        // At most 0.5% of the longest dimension, capped at 2 cm.
        let (low, high) = mesh.bounds();
        let units_per_metre = 200. / (0.005 * (high - low).max_element()).min(0.02);
        let len = self.pixels.len();
        let mut visit = |o: usize, x: Option<usize>, y: Option<usize>| {
            let Some(bit) = field.bits.get(triangle(self.pixels[o])) else { return };
            let face = bit.of as usize;
            let from = |i: usize| {
                let other = self.pixels[i];
                if other == BARE { 0 }
                else if other < BARE && strength(other) < 200 && self.piece[field.bits[triangle(other)].of as usize] == self.piece[face] { strength(other) }
                else { 255 }
            };
            let (a, b) = (x.map_or(255, from), y.map_or(255, from));
            let d = strength(self.pixels[o]);
            if a.min(b) >= d { return }
            let ids = [0, 1, 2].map(|k| mesh.idx[3 * face + k] as usize);
            let [p, q, r] = ids.map(|i| mesh.pos[i]);
            let [t, u, v] = ids.map(|i| mesh.uv[i] * size);
            let (u, v) = (u - t, v - t);
            let units = units_per_metre / u.perp_dot(v).abs();
            let step = |d: u8, axis: Vec3| {
                let length = axis.length() * units * if d == 0 { 0.5 } else { 1. };
                d.saturating_add((length.round() as u8).max(1))
            };
            let d = d.min(step(a, (q - p) * v.y - (r - p) * u.y)).min(step(b, (r - p) * u.x - (q - p) * v.x));
            self.pixels[o] = with_strength(self.pixels[o], d);
        };
        for i in 0..len {
            visit(i, (!i.is_multiple_of(w)).then(|| i - 1), i.checked_sub(w));
        }
        for i in (0..len).rev() {
            visit(i, (i % w + 1 < w).then_some(i + 1), (i + w < len).then_some(i + w));
        }
    }
    fn pixel(&self, uv: Vec2) -> usize {
        let x = ((uv.x * self.width as f32) as usize).min(self.width - 1);
        let y = ((uv.y * self.height as f32) as usize).min(self.height - 1);
        y * self.width + x
    }
}
fn taper(d: u8, q: Vec3, seed: u32) -> f32 {
    if d >= 200 { return 1. }
    let width = 155. + 45. * fbm(q * 86., 3, 0.65, seed ^ 0x316).clamp(-1., 1.);
    smoothstep(0., width, d as f32)
}
impl Layout {
    fn growth(&self, uv: Vec2, at: Vec3, seed: u32) -> f32 {
        let pixel = self.pixel(uv);
        if self.pixels[pixel] == BARE { return 0. }
        if self.pixels[pixel] == u32::MAX { return 1. }
        taper(strength(self.pixels[pixel]), at, seed)
    }
    // A hanging tuft's pad can land on a different face from the tuft.
    fn pad_growth(&self, m: &MeshData, tri: u32, at: Vec3, seed: u32) -> f32 {
        if !self.usable[tri as usize] { return 0. }
        let ids = [0, 1, 2].map(|k| m.idx[3 * tri as usize + k] as usize);
        let [a, b, c] = ids.map(|v| m.pos[v]);
        let n = (b - a).cross(c - a);
        let [u, v, w] = ids.map(|v| m.uv[v]);
        let q = at - a;
        let uv = u + ((v - u) * q.cross(c - a).dot(n) + (w - u) * (b - a).cross(q).dot(n)) / n.length_squared();
        self.growth(uv, at, seed)
    }
}
// Twice the area of the triangle inside one texel. Clipping a triangle to
// four half planes leaves at most seven vertices, even for a thin sliver.
fn inside_texel(t: [glam::DVec2; 3], x: usize, y: usize) -> f64 {
    use glam::DVec2;
    let mut polygon = [DVec2::ZERO; 8];
    polygon[..3].copy_from_slice(&t);
    let mut len = 3;
    let centre = DVec2::new(x as f64, y as f64);
    for axis in [DVec2::X, DVec2::NEG_X, DVec2::Y, DVec2::NEG_Y] {
        let old = polygon;
        let mut a = old[len - 1];
        let mut da = (a - centre).dot(axis) - 0.5;
        let input = &old[..len];
        len = 0;
        for &b in input {
            let db = (b - centre).dot(axis) - 0.5;
            if da * db < 0. {
                polygon[len] = a.lerp(b, da / (da - db));
                len += 1;
            }
            if db <= 0. { polygon[len] = b; len += 1 }
            (a, da) = (b, db);
        }
        if len < 3 { return 0. }
    }
    let a = polygon[0];
    polygon[1..len].windows(2).map(|e| (e[0] - a).perp_dot(e[1] - a).abs()).sum()
}
fn samples(t: [Vec2; 3], width: usize, height: usize, margin: f32, mut visit: impl FnMut(usize, Vec2, Vec3)) {
    let lo = t[0].min(t[1]).min(t[2]).ceil().max(Vec2::ZERO);
    let hi = t[0].max(t[1]).max(t[2]).floor().min(Vec2::new(width as f32, height as f32) - 1.);
    for y in lo.y as i64..=hi.y as i64 { for x in lo.x as i64..=hi.x as i64 {
        let p = Vec2::new(x as f32, y as f32);
        if let Some(w) = weights(t, p).filter(|w| w.min_element() >= -margin) {
            visit(y as usize * width + x as usize, p, w)
        }
    } }
}
impl Layout {
    // Stop searching as soon as a fifth touching texel is found. Count
    // diagonal neighbours too, so a slanting cut is not a row of specks.
    fn release_speck(&mut self, start: usize) {
        let mut group = [start; 4];
        let (mut count, mut next) = (1, 0);
        while next < count {
            let (x, y) = (group[next] % self.width, group[next] / self.width);
            next += 1;
            for row in y.saturating_sub(1)..=(y + 1).min(self.height - 1) {
                for col in x.saturating_sub(1)..=(x + 1).min(self.width - 1) {
                    let i = row * self.width + col;
                    if self.pixels[i] != BARE || group[..count].contains(&i) { continue }
                    if count == group.len() { return }
                    group[count] = i;
                    count += 1;
                }
            }
        }
        // Raster fills these in original face order, first owner wins.
        for &i in &group[..count] { self.pixels[i] = u32::MAX }
    }
    // Returns twice the estimated world area lost to conflicts, in the same units as face_cross.
    fn overlaps(&mut self, m: &MeshData) -> f64 {
        let (lo, hi) = m.bounds();
        let reach = SPACING.min((hi - lo).max_element() * 0.1);
        let size = Vec2::new(self.width as f32, self.height as f32);
        let face = |i: usize| &m.idx[3*i..3*i+3];
        let uv = |i: usize| [0, 1, 2].map(|k| m.uv[face(i)[k] as usize] * size - 0.5);
        let at = |i: usize, w: Vec3| {
            let p = [0, 1, 2].map(|k| m.pos[face(i)[k] as usize]);
            p[0] * w.x + p[1] * w.y + p[2] * w.z
        };
        let normal = |i| face_cross(m, face(i)).normalize();
        let mut any = false;
        for (i, &ok) in self.usable.iter().enumerate() {
            if !ok { continue }
            samples(uv(i), self.width, self.height, 0., |o, p, w| {
                let first = self.pixels[o];
                if first == u32::MAX { self.pixels[o] = i as u32; return }
                if first == BARE { return }
                let j = first as usize;
                let v = weights(uv(j), p).unwrap();
                let distance = at(i, w).distance(at(j, v));
                // Adjacent triangles can both own a sample on their common edge.
                if w.min_element() <= 1e-6 && v.min_element() <= 1e-6 && distance < 1e-5 { return }
                if self.piece[i] != self.piece[j] || distance > reach || normal(i).dot(normal(j)) < -0.5 {
                    self.pixels[o] = BARE;
                    any = true;
                }
            });
        }
        if !any { return 0. }
        for o in 0..self.pixels.len() {
            if self.pixels[o] == BARE { self.release_speck(o) }
        }
        if !self.pixels.contains(&BARE) { return 0. }
        // Both sides lose surface. Weight texels within each face by its own
        // world area, so a stretched island cannot win by taking more pixels.
        let mut lost = 0.;
        for (i, &ok) in self.usable.iter().enumerate() {
            if !ok { continue }
            let t = uv(i).map(|p| p.as_dvec2());
            let lo = (t[0].min(t[1]).min(t[2]) + 0.5).floor();
            let hi = (t[0].max(t[1]).max(t[2]) + 0.5).ceil();
            let mut bare = 0.;
            for y in lo.y as usize..(hi.y as usize).min(self.height) { for x in lo.x as usize..(hi.x as usize).min(self.width) {
                if self.pixels[y * self.width + x] == BARE { bare += inside_texel(t, x, y) }
            } }
            let area = (t[1] - t[0]).perp_dot(t[2] - t[0]).abs();
            if bare > 0. && area > 0. { lost += face_cross(m, face(i)).as_dvec3().length() * (bare / area).min(1.) }
        }
        lost
    }
}
impl Host<'_> {
    fn check(&self) -> Result<Layout, GrowError> {
        let m = self.mesh;
        let n = m.pos.len();
        if m.tris() > LIMIT { return Err(GrowError::Large) }
        if m.uv.len() != n || m.idx.len() % 3 != 0 || m.idx.iter().any(|i| *i as usize >= n) || m.pos.iter().any(|p| !p.is_finite()) || m.uv.iter().any(|u| !u.is_finite()) { return Err(GrowError::Mesh) }
        if m.uv.iter().any(|u| u.min_element() < -1e-4 || u.max_element() > 1.0001) { return Err(GrowError::Repeats) }
        let t = &self.tex;
        let whole = |t: &Tex| t.format == TexFormat::Rgba8 && t.mips.first().is_some_and(|m| m.len() == t.size as usize * t.height as usize * 4 && !m.is_empty());
        if ![&t.albedo, &t.normal, &t.orm].iter().all(|o| whole(o) && o.size == t.albedo.size && o.height == t.albedo.height) || !self.mask.is_none_or(whole) { return Err(GrowError::Maps) }
        // Twice the area in world space. Many tiny slivers may cost less than one broad face.
        let (mut kept, mut lost) = (0f64, 0f64);
        let usable: Vec<_> = m.idx.chunks_exact(3).map(|t| {
            let cross = face_cross(m, t);
            if !grows(cross) { return false }
            let area = cross.as_dvec3().length();
            let ok = has_room(m, t);
            if ok { kept += area } else { lost += area }
            ok
        }).collect();
        if kept == 0. || lost * 4. > kept { return Err(GrowError::Collapsed) }
        let piece = pieces(m, &usable);
        let (width, height) = (t.albedo.size as usize, t.albedo.height as usize);
        let mut layout = Layout { usable, piece, width, height, pixels: vec![u32::MAX; width * height], skipped_area: 0., skipped_share: 0. };
        let total = kept + lost;
        lost += layout.overlaps(m);
        layout.skipped_area = (lost * 0.5) as f32;
        layout.skipped_share = (lost / total).min(1.) as f32;
        if layout.skipped_share > 0.2 { return Err(GrowError::Overlaps(layout.skipped_share)) }
        Ok(layout)
    }
}
/// What one point of the surface offers. All 0..1 but `slope` and `ledge`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Habitat {
    /// 1 looks up, 0 is upright, -1 hangs over.
    pub slope: f32,
    /// Metres of flat support at the narrowest. A wall behind counts as support.
    pub ledge: f32,
    /// How much rock stands close around it.
    pub shelter: f32,
    pub damp: f32,
    pub crack: f32,
    /// Share of the upper sky it sees.
    pub day: f32,
    /// How near a damp ledge, crack or streak above is, from where moss creeps down a face.
    pub root: f32,
}
impl Habitat {
    fn mix(p: [&Habitat; 3], w: Vec3) -> Habitat {
        let m = |f: fn(&Habitat) -> f32| f(p[0]) * w.x + f(p[1]) * w.y + f(p[2]) * w.z;
        Habitat { slope: m(|p| p.slope), ledge: m(|p| p.ledge), shelter: m(|p| p.shelter), damp: m(|p| p.damp), crack: m(|p| p.crack), day: m(|p| p.day), root: m(|p| p.root) }
    }
    /// How well something can hold on here.
    fn hold(&self) -> f32 {
        // A smooth slab that only leans back holds nothing: water takes the moss with it.
        smoothstep(0.07, 0.18, self.ledge).max(0.85 * self.crack).max(0.55 * smoothstep(0.40, 0.80, self.slope))
    }
    /// How well moss does here, 0..1. It wants water and something to hold on to, both. Total darkness kills it.
    pub fn fit(&self) -> f32 {
        let dry = 0.45 * smoothstep(0.45, 0.85, self.day) * (1.0 - self.shelter);
        ((0.32 * self.root).max(self.hold()).max(0.02 + 0.20 * smoothstep(0.55, 0.85, self.damp)) * (self.damp + 0.25 * self.shelter * self.damp.sqrt() - dry * (1.0 - self.damp)) * smoothstep(0.0, 0.10, self.day)).clamp(0.0, 1.0)
    }
}
/// One small triangle of the field.
#[derive(Clone, Copy)]
struct Bit {
    nodes: [u32; 3],
    /// The triangle of the host it is part of, and where its corners lie on that.
    of: u32,
    at: [Vec3; 3],
}
/// The field over a host mesh: samples no more than `SPACING` apart, joined along the surface and never through it.
pub struct GrowthField {
    /// Metres between points, at the most. 0.09 on most cliffs. More means that the host was too large, or its triangles too long and
    /// thin, for the limit of two million pieces: small ledges and thin wet streaks may be missed.
    pub spacing: f32,
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub places: Vec<Habitat>,
    bits: Vec<Bit>,
    bvh: Bvh,
}
/// Metres between samples, at the most.
const SPACING: f32 = 0.09;
/// Samples it aims at. A larger host gets them further apart.
const MOST: usize = 600_000;
/// Small triangles it never goes beyond, and the most a host may bring along itself. Long thin triangles fall into many more pieces than
/// their area says, so the pieces are counted while they are cut.
const LIMIT: usize = 2_000_000;

/// A mesh that every plant of a kind shares.
pub struct Kind {
    pub name: &'static str,
    /// `variants[i][level]`, finest first.
    pub variants: Vec<Vec<MeshData>>,
    /// Up to how many metres each level shows, for a plant of scale 1. After the last one the plant is gone, and the moss in the maps
    /// carries on. Fade over about a seventh of the distance.
    pub ends: Vec<f32>,
    /// One light mesh for each variant that casts the shadow in place of all levels. Empty for moss with `light`: there the last level casts it at every distance.
    /// Empty and no `light`: every level casts its own.
    pub shadows: Vec<MeshData>,
    /// Maps of the last level, where it has its own.
    pub light: Option<LightMaps>,
    pub tex: PbrTextures,
    /// Share of light that comes through a leaf.
    pub transmission: f32,
    /// True for pictures cut out by alpha: draw them with an alpha cut at one half.
    pub cutout: bool,
}
impl Kind {
    /// Up to how many metres a level shows on a plant of this size. Sizes are rounded to a few steps, because an engine may keep a table
    /// of all distances in use: Bevy has room for 65 535, and never forgets one.
    pub fn end(&self, level: usize, scale: f32) -> f32 {
        self.ends[level] * 2f32.powf((scale.max(1e-3).log2() * 4.0).round() * 0.25)
    }
}
/// Maps of a light tuft. Cut them out by alpha at one half and draw front faces only. Let this mesh cast the shadow of the full tuft as well.
#[derive(Clone)]
pub struct LightMaps {
    /// Red dims sky light, and so does `aux.y` of the mesh. Use both. A material that knows nothing of `aux.y` takes `plain`.
    pub tex: PbrTextures,
    /// Share of light that comes out through the leaves, on average. Less than in the full tuft, where the next leaf takes most of it.
    pub transmission: f32,
    /// What `aux.y` holds for each variant: seen from above, and from the side.
    pub(super) sky: Vec<[f32; 2]>,
}
impl LightMaps {
    /// The same maps with all of the sky shade in red, for plain materials.
    pub fn plain(&self) -> PbrTextures {
        let mut tex = self.tex.clone();
        let (w, h) = (tex.orm.size as usize, tex.orm.height as usize);
        let mut px = std::mem::take(&mut tex.orm.mips[0]);
        px.par_chunks_mut(4).enumerate().for_each(|(o, p)| {
            // Two tufts side by side, two rows of them from above and two from the side.
            let (n, row) = (o % w * 2 / w, o / w * 4 / h);
            if let Some(s) = self.sky.get(n + row % 2 * 2) { p[0] = to_u8(p[0] as f32 / 255.0 * s[row / 2]) }
        });
        tex.orm = Tex::new(w as u32, h as u32, TexKind::Linear, px);
        tex
    }
}
/// One plant: which mesh, and where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub kind: u32,
    pub variant: u32,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: f32,
    /// A box round all its levels, in the space of the host.
    pub low: Vec3,
    pub high: Vec3,
    /// The host triangle that holds it.
    pub on: u32,
}
pub struct Grown {
    /// Estimated square metres left bare by collapsed or conflicting UVs. Zero when growth was not requested.
    pub skipped_area: f32,
    /// The same loss as a fraction of the whole surface, 0..1.
    pub skipped_share: f32,
    pub tex: PbrTextures,
    /// Red: moss, 0..1. Green: how wet the stone is. None where nothing was asked for.
    pub moss: Option<Tex>,
    /// Only kinds that stand somewhere.
    pub kinds: Vec<Kind>,
    pub stands: Vec<Stand>,
    pub field: Option<GrowthField>,
}

/// Bilinear, 0..1, clamped at the rim.
fn read(t: &Tex, uv: Vec2, k: usize) -> f32 {
    let (w, h) = (t.size as i32, t.height as i32);
    let p = uv * Vec2::new(w as f32, h as f32) - 0.5;
    let (x, y) = (p.x.floor(), p.y.floor());
    let at = |i: i32, j: i32| t.mips[0][(((y as i32 + j).clamp(0, h - 1) * w + (x as i32 + i).clamp(0, w - 1)) * 4) as usize + k] as f32 / 255.0;
    lerp(lerp(at(0, 0), at(1, 0), p.x - x), lerp(at(0, 1), at(1, 1), p.x - x), p.y - y)
}
impl GrowthField {
    pub fn new(mesh: &MeshData, mask: Option<&Tex>, seed: u32) -> GrowthField {
        Self::build(mesh, mask, seed, &[])
    }
    fn build(mesh: &MeshData, mask: Option<&Tex>, seed: u32, usable: &[bool]) -> GrowthField {
        let (points, normals, bits, spacing) = split(mesh, LIMIT, usable);
        let bvh = Bvh::new(&mesh.pos, &mesh.idx);
        let mut f = GrowthField { spacing, places: vec![Habitat::default(); points.len()], points, normals, bits, bvh };
        let mut grip = vec![0f32; f.points.len()];
        if let Some(t) = mask {
            // Cracks are thinner than the field is wide. So each point takes the deepest one in the area nearest to it, not only what
            // lies right under it.
            const FINE: i32 = 8;
            let found: Vec<[f32; 3]> = f.bits.par_iter().map(|b| {
                let mut most = [0f32; 3];
                for i in 0..=FINE { for j in 0..=FINE - i {
                    let w = Vec3::new(i as f32, j as f32, (FINE - i - j) as f32) / FINE as f32;
                    let k = w.max_position();
                    most[k] = most[k].max(read(t, f.uv(mesh, b, b.at[0] * w.x + b.at[1] * w.y + b.at[2] * w.z), 0));
                } }
                most
            }).collect();
            for (b, m) in f.bits.iter().zip(found) { for k in 0..3 { let g = &mut grip[b.nodes[k] as usize]; *g = g.max(m[k]) } }
        }
        f.places = (0..f.points.len()).into_par_iter().map(|i| f.look(i, grip[i])).collect();
        f.water(seed);
        f
    }
    fn uv(&self, mesh: &MeshData, b: &Bit, at: Vec3) -> Vec2 {
        let t = [0, 1, 2].map(|k| mesh.uv[mesh.idx[b.of as usize * 3 + k] as usize]);
        t[0] * at.x + t[1] * at.y + t[2] * at.z
    }
    /// The shape round one point, by rays.
    fn look(&self, i: usize, grip: f32) -> Habitat {
        let (p, n) = (self.points[i], self.normals[i]);
        let o = p + n * 0.012;
        let free = |d: Vec3, far: f32| self.bvh.hit(o, d, far).map_or(far, |h| h.0);
        // Even directions over the upper half, the same for every point, so neighbours agree.
        let (mut sky, mut all) = (0.0, 0.0);
        for k in 0..24 {
            let y = (k as f32 + 0.5) / 24.0;
            let (s, c) = (k as f32 * 2.399_963).sin_cos();
            let d = Vec3::new(c * (1.0 - y * y).sqrt(), y, s * (1.0 - y * y).sqrt());
            all += y;
            if d.dot(n) > 0.0 && free(d, 60.0) >= 60.0 { sky += y }
        }
        let (a, b) = basis(n);
        let mut shut = 0.0;
        for k in 0..12 {
            let y = 0.15 + 0.7 * (k as f32 + 0.5) / 12.0;
            let (s, c) = (k as f32 * 2.399_963).sin_cos();
            shut += 1.0 - free(n * y + (a * c + b * s) * (1.0 - y * y).sqrt(), 0.5) / 0.5;
        }
        let shelter = smoothstep(0.05, 0.55, shut / 12.0);
        let mut ledge = 0.0;
        if n.y > 0.3 {
            let reach = |d: Vec3| {
                let from = p + Vec3::Y * 0.06;
                let wall = self.bvh.hit(from, d, 0.32).map_or(9.0, |h| h.0);
                let mut far = 0.0;
                for s in [0.03, 0.06, 0.10, 0.15, 0.22, 0.32] {
                    if s > wall { return 0.32 }
                    if self.bvh.hit(from + d * s, Vec3::NEG_Y, 0.10 + 0.55 * s).is_none() { break }
                    far = s;
                }
                far
            };
            ledge = (0..4).map(|k| { let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos(); let d = Vec3::new(c, 0.0, s); reach(d) + reach(-d) }).fold(9f32, f32::min) * smoothstep(0.3, 0.6, n.y);
        }
        // A joint in the map alone holds less than one that the shape shows too.
        Habitat { slope: n.y, ledge, shelter, damp: 0.0, crack: smoothstep(0.35, 0.9, grip) * lerp(0.45, 1.0, shelter), day: sky / all, root: 0.0 }
    }
    /// Rain runs down the surface, joins, drips from lips and stays in nooks.
    fn water(&mut self, seed: u32) {
        let n = self.points.len();
        let mut next: Vec<Vec<u32>> = vec![vec![]; n];
        let mut area = vec![0f32; n];
        for b in &self.bits {
            let [p, q, r] = b.nodes.map(|i| self.points[i as usize]);
            let a = (q - p).cross(r - p).length() / 6.0;
            for k in 0..3 { area[b.nodes[k] as usize] += a; next[b.nodes[k] as usize].extend([b.nodes[(k + 1) % 3], b.nodes[(k + 2) % 3]]) }
        }
        next.par_iter_mut().for_each(|v| { v.sort_unstable(); v.dedup() });
        let foot = self.points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        // Where water that leaves a point in the air comes down.
        let mut corner: HashMap<u32, Vec<u32>> = HashMap::new();
        for (i, b) in self.bits.iter().enumerate() { corner.entry(b.of).or_default().push(i as u32) }
        let land = |i: usize| {
            let m = self.normals[i];
            let out = Vec3::new(m.x, 0.0, m.z).normalize_or_zero();
            let o = self.points[i] + m * 0.01 + out * if m.y > 0.0 { 0.12 } else { 0.0 } + if m.y > 0.0 { Vec3::Y * 0.03 } else { Vec3::ZERO };
            let (t, tri) = self.bvh.hit(o, Vec3::NEG_Y, 30.0)?;
            let q = o - Vec3::Y * t;
            corner.get(&tri)?.iter().flat_map(|b| self.bits[*b as usize].nodes).min_by(|a, b| self.points[*a as usize].distance_squared(q).total_cmp(&self.points[*b as usize].distance_squared(q)).then(a.cmp(b))).filter(|j| self.points[*j as usize].y < self.points[i].y)
        };
        let falls: Vec<Option<u32>> = (0..n).into_par_iter().map(|i| {
            let stuck = !next[i].iter().any(|j| self.points[*j as usize].y < self.points[i].y - 1e-4);
            (stuck || self.normals[i].y < -0.25).then(|| land(i)).flatten()
        }).collect();
        // A few joints weep all year. The rest is rain.
        let mut flow: Vec<f32> = (0..n).map(|i| {
            let (p, l) = (self.points[i], &self.places[i]);
            let spring = rich(p, seed).powi(2) * smoothstep(0.10, 0.6, l.crack);
            area[i] * (0.05 + l.slope.max(0.0) * smoothstep(0.05, 0.5, l.day) + 14.0 * spring)
        }).collect();
        let mut order: Vec<u32> = (0..n as u32).collect();
        order.par_sort_unstable_by(|a, b| self.points[*b as usize].y.total_cmp(&self.points[*a as usize].y).then(a.cmp(b)));
        for i in &order {
            let i = *i;
            let i = i as usize;
            if let Some(j) = falls[i] { flow[j as usize] += flow[i] * 0.85; continue }
            let p = self.points[i];
            let down = |j: &u32| { let q = self.points[*j as usize]; ((p.y - q.y).max(0.0) / p.distance(q).max(1e-5)).powi(3) };
            let sum: f32 = next[i].iter().map(down).sum();
            if sum <= 0.0 { continue }
            for j in &next[i] { flow[*j as usize] += flow[i] * 0.97 * down(j) / sum }
        }
        let mut wet: Vec<f32> = (0..n).map(|i| {
            let l = &self.places[i];
            // Water over each metre of width.
            let run = flow[i] / area[i].max(1e-6).sqrt();
            let stay = smoothstep(0.05, 0.3, l.ledge) * (0.25 + 0.35 * l.shelter);
            let ground = 0.5 * smoothstep(0.9, 0.0, self.points[i].y - foot);
            1.0 - (1.0 - smoothstep(0.15, 3.2, run.max(0.0).sqrt())) * (1.0 - stay) * (1.0 - ground) * (1.0 - 0.18 * l.shelter) * (1.0 - 0.45 * l.crack * lerp(0.3, 1.0, rich(self.points[i], seed))) * (1.0 - 0.48 * rich(self.points[i], seed).powi(2) * smoothstep(-0.5, 0.1, l.slope))
        }).collect();
        // Stone and soil draw it a little to the side.
        for _ in 0..4 {
            wet = (0..n).into_par_iter().map(|i| { let v = &next[i]; if v.is_empty() { return wet[i] } wet[i] * 0.55 + 0.45 * v.iter().map(|j| wet[*j as usize]).sum::<f32>() / v.len() as f32 }).collect();
        }
        self.places.iter_mut().zip(wet).for_each(|(l, w)| l.damp = w.clamp(0.0, 1.0));
        // Moss on a sheer face starts at something that holds it, and thins out below.
        let mut root: Vec<f32> = self.places.iter().map(|l| l.hold() * smoothstep(0.15, 0.5, l.damp)).collect();
        // At a sharp edge every face has a point of its own in the same place. Moss creeps over it all the same.
        let mut twins: HashMap<[u32; 3], Vec<u32>> = HashMap::new();
        for (i, p) in self.points.iter().enumerate() { twins.entry((*p + 0.0).to_array().map(f32::to_bits)).or_default().push(i as u32) }
        let twins: Vec<Vec<u32>> = twins.into_values().filter(|t| t.len() > 1).collect();
        for _ in 0..3 {
            for t in &twins {
                let most = t.iter().map(|i| root[*i as usize]).fold(0.0, f32::max);
                for i in t { root[*i as usize] = most }
            }
            for i in &order {
                let i = *i as usize;
                let (p, l) = (self.points[i], &self.places[i]);
                // Where water keeps running it reaches further.
                let reach = lerp(0.16, 0.70, smoothstep(0.3, 0.9, l.damp));
                for j in &next[i] {
                    let q = self.points[*j as usize];
                    if q.y < p.y { root[*j as usize] = root[*j as usize].max(root[i] * (-p.distance(q) / reach).exp()) }
                }
            }
        }
        for _ in 0..2 {
            root = (0..n).into_par_iter().map(|i| { let v = &next[i]; if v.is_empty() { return root[i] } root[i] * 0.6 + 0.4 * v.iter().map(|j| root[*j as usize]).sum::<f32>() / v.len() as f32 }).collect();
        }
        self.places.iter_mut().zip(root).for_each(|(l, r)| l.root = r);
    }
    fn place(&self, b: &Bit, w: Vec3) -> Habitat {
        Habitat::mix(b.nodes.map(|i| &self.places[i as usize]), w)
    }
}
/// Whether a face is large enough to count, by the cross product of two sides. The check of the host and the field both ask here: a face that
/// can carry plants needs a place in the picture.
fn grows(cross: Vec3) -> bool {
    cross.length_squared() >= 1e-16
}
/// Cuts a mesh until no edge is longer than the spacing. Corners in one place share a point, unless the faces there look apart.
fn split(mesh: &MeshData, limit: usize, usable: &[bool]) -> (Vec<Vec3>, Vec<Vec3>, Vec<Bit>, f32) {
    let mut ids: HashMap<[i32; 3], u32> = HashMap::new();
    let weld: Vec<u32> = mesh.pos.iter().map(|p| { let n = ids.len() as u32; *ids.entry((*p * 20_000.0).round().as_ivec3().to_array()).or_insert(n) }).collect();
    let tris: Vec<[usize; 3]> = mesh.idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| t[k] as usize)).collect();
    // Keep the original face numbers for UV lookups. An empty filter means a geometry-only field.
    let face = |i: usize| {
        if usable.get(i) == Some(&false) { return Vec3::ZERO }
        let t = tris[i];
        (mesh.pos[t[1]] - mesh.pos[t[0]]).cross(mesh.pos[t[2]] - mesh.pos[t[0]])
    };
    let mut round: Vec<Vec<u32>> = vec![vec![]; ids.len()];
    for (i, t) in tris.iter().enumerate() { for v in t { round[weld[*v] as usize].push(i as u32) } }
    let (mut points, mut normals, mut bits) = (vec![], vec![], vec![]);
    let mut nodes: HashMap<(u32, [i32; 3]), u32> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        let f = face(i);
        if !grows(f) { continue }
        let one = f.normalize();
        let own = t.map(|v| {
            let w = weld[v];
            let m = round[w as usize].iter().map(|j| face(*j as usize)).filter(|g| g.normalize_or_zero().dot(one) > 0.2).sum::<Vec3>().normalize_or(one);
            *nodes.entry((w, (m * 500.0).round().as_ivec3().to_array())).or_insert_with(|| { points.push(mesh.pos[v]); normals.push(m); points.len() as u32 - 1 })
        });
        bits.push(Bit { nodes: own, of: i as u32, at: [Vec3::X, Vec3::Y, Vec3::Z] });
    }
    let whole: f32 = (0..tris.len()).map(|i| face(i).length() * 0.5).sum();
    let mut far = SPACING.max((whole / MOST as f32).sqrt() * 1.6);
    let limit = limit.max(bits.len());
    loop {
        if let Some((points, normals, bits)) = cut(&points, &normals, &bits, far, limit) { return (points, normals, bits, far) }
        far *= 1.5;
    }
}
/// Halves sides until none is longer than `far`. None where that takes more than `limit` pieces.
fn cut(points: &[Vec3], normals: &[Vec3], bits: &[Bit], far: f32, limit: usize) -> Option<(Vec<Vec3>, Vec<Vec3>, Vec<Bit>)> {
    let (mut points, mut normals, mut bits) = (points.to_vec(), normals.to_vec(), bits.to_vec());
    // Kept over all rounds: a neighbour may come to a shared side later.
    let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
    loop {
        let mut cut = false;
        let mut out = Vec::with_capacity(bits.len());
        let mut left = bits.len();
        for b in bits {
            left -= 1;
            // The longest side is cut first, and both triangles at a side cut it in the same place.
            let side = |k: usize| points[b.nodes[k] as usize].distance(points[b.nodes[(k + 1) % 3] as usize]);
            let k = (0..3).max_by(|i, j| side(*i).total_cmp(&side(*j))).unwrap();
            if side(k) <= far { out.push(b); continue }
            // Two pieces for this one, and at least one for each that is left.
            if out.len() + 2 + left > limit { return None }
            cut = true;
            let (i, j, o) = (k, (k + 1) % 3, (k + 2) % 3);
            let (p, q) = (b.nodes[i], b.nodes[j]);
            let m = *mid.entry((p.min(q), p.max(q))).or_insert_with(|| {
                points.push((points[p as usize] + points[q as usize]) * 0.5);
                normals.push((normals[p as usize] + normals[q as usize]).normalize_or(normals[p as usize]));
                points.len() as u32 - 1
            });
            let half = (b.at[i] + b.at[j]) * 0.5;
            out.push(Bit { nodes: [b.nodes[o], p, m], of: b.of, at: [b.at[o], b.at[i], half] });
            out.push(Bit { nodes: [b.nodes[o], m, q], of: b.of, at: [b.at[o], half, b.at[j]] });
        }
        bits = out;
        if !cut { return Some((points, normals, bits)) }
    }
}
/// How rich a stretch of wall is, 0..1. Life gathers in a few spots metres wide and leaves the rest nearly bare.
fn rich(p: Vec3, seed: u32) -> f32 {
    smoothstep(-0.14, 0.24, fbm(p * Vec3::new(0.38, 0.50, 0.38), 3, 0.55, seed ^ 0x30b))
}
/// Width of the loose cushions in metres.
const LOOSE: [f32; 2] = [0.075, 0.034];
/// Moss at one point, 0..1. The maps, the shoots and the ferns all ask here. The closed mat, and the loose cushions round it, large and small. A mat has no cut edge: over 10 to 30 cm it breaks up into cushions that stand
/// further and further apart. Where it is only just damp enough, along streaks and cracks, there are cushions and no mat.
fn mat(l: &Habitat, p: Vec3, amount: f32, seed: u32) -> (f32, [f32; 2]) {
    let fit = l.fit();
    if fit <= 0.02 { return (0.0, [0.0; 2]) }
    let fray = 0.09 * fbm(p * 1.7, 4, 0.7, seed ^ 0x30c) + 0.10 * fbm(p * 14.0, 4, 0.7, seed ^ 0x30d);
    let rim = lerp(0.38, 0.14, amount) + lerp(0.26, -0.11, rich(p, seed));
    let mat = smoothstep(rim, rim + 0.20, fit + fray);
    let near = smoothstep(rim - 0.17, rim + 0.08, fit + 0.6 * fray);
    if mat >= 1.0 || near <= 0.0 { return (mat, [0.0; 2]) }
    // They keep each other wet, so they stand in groups.
    let near = near * smoothstep(-0.16, 0.22, fbm(p * 5.5, 2, 0.6, seed ^ 0x315) + 0.30 * near);
    let loose = [(LOOSE[0], 0x30e, 0.95), (LOOSE[1], 0x30f, 0.40)].map(|(size, salt, most)| {
        let c = worley(p / size, seed ^ salt);
        if unit(hash_u32(c.id ^ 0x1f)) > most * near { return 0.0 }
        // No two of one size, and none quite round.
        let wide = lerp(0.32, 0.70, unit(hash_u32(c.id ^ 0x2e)));
        smoothstep(wide, 0.35 * wide, c.f1 + 0.16 * fbm(p / size * 2.3, 2, 0.6, seed ^ 0x310))
    });
    (mat, loose)
}
/// Grows moss into the maps of `host` and finds the places of its plants. With `amount` 0 it hands back what it got, unchecked.
pub fn overgrow(host: Host, p: &Overgrown) -> Result<Grown, GrowError> {
    let amount = if p.amount > 0.0 { p.amount.min(1.0) } else { 0.0 };
    if amount == 0.0 || host.mesh.idx.is_empty() {
        return Ok(Grown { skipped_area: 0., skipped_share: 0., tex: host.tex, moss: None, kinds: vec![], stands: vec![], field: None });
    }
    let mut layout = host.check()?;
    let field = GrowthField::build(host.mesh, host.mask, p.seed, &layout.usable);
    // Use exactly the paint samples for the fade, including the narrow
    // tolerance where two triangles meet. Plant roots see the same edge.
    layout.pixels = raster(&field, host.mesh, layout.width, layout.height, layout.pixels);
    layout.fringe(host.mesh, &field);
    let (kinds, mut stands) = settle(&field, host.mesh, amount, p, &layout);
    let (skipped_area, skipped_share) = (layout.skipped_area, layout.skipped_share);
    let (tex, cover) = paint(&field, &host, &stands, amount, p.seed, layout);
    // Kinds without a place are gone, so the others move up.
    let mut name = [0u32; KINDS];
    let kinds = kinds.into_iter().enumerate().filter_map(|(i, k)| stands.iter().any(|s| s.kind == i as u32).then_some((i, k?))).enumerate().map(|(to, (i, k))| { name[i] = to as u32; k }).collect();
    stands.iter_mut().for_each(|s| s.kind = name[s.kind as usize]);
    Ok(Grown { skipped_area, skipped_share, tex, moss: Some(cover), kinds, stands, field: Some(field) })
}
/// Which small triangle each pixel lies on. The first one wins.
fn raster(f: &GrowthField, mesh: &MeshData, w: usize, h: usize, mut own: Vec<u32>) -> Vec<u32> {
    for i in &mut own { if *i != BARE { *i = u32::MAX } }
    let size = Vec2::new(w as f32, h as f32);
    for (i, b) in f.bits.iter().enumerate() {
        let t = b.at.map(|a| f.uv(mesh, b, a) * size - 0.5);
        samples(t, w, h, 1e-4, |o, _, _| {
            if own[o] == u32::MAX { own[o] = i as u32 }
        });
    }
    own
}
/// Pixels that moss runs on past the rim of a piece of the picture.
const RIM: usize = 12;
/// For each triangle, which connected piece of the picture it lies in.
fn pieces(m: &MeshData, usable: &[bool]) -> Vec<u32> {
    let mut ids: HashMap<([i32; 3], [i32; 2]), u32> = HashMap::new();
    let name: Vec<u32> = m.pos.iter().zip(&m.uv).map(|(p, u)| { let n = ids.len() as u32; *ids.entry(((*p * 20_000.0).round().as_ivec3().to_array(), (*u * 65_536.0).round().as_ivec2().to_array())).or_insert(n) }).collect();
    let mut up: Vec<u32> = (0..ids.len() as u32).collect();
    fn top(up: &mut [u32], mut i: u32) -> u32 { while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize] } i }
    for (t, &use_face) in m.idx.chunks_exact(3).zip(usable) { if !use_face { continue } for k in 1..3 { let (a, b) = (top(&mut up, name[t[0] as usize]), top(&mut up, name[t[k] as usize])); up[a.max(b) as usize] = a.min(b) } }
    m.idx.chunks_exact(3).map(|t| top(&mut up, name[t[0] as usize])).collect()
}
fn weights(t: [Vec2; 3], p: Vec2) -> Option<Vec3> {
    let d = (t[1] - t[0]).perp_dot(t[2] - t[0]);
    if d.abs() < 1e-9 { return None }
    let (a, b) = ((t[1] - p).perp_dot(t[2] - p) / d, (t[2] - p).perp_dot(t[0] - p) / d);
    Some(Vec3::new(a, b, 1.0 - a - b))
}
fn paint(f: &GrowthField, host: &Host, stands: &[Stand], amount: f32, seed: u32, layout: Layout) -> (PbrTextures, Tex) {
    let tex = &host.tex;
    let (w, h) = (tex.albedo.size as usize, tex.albedo.height as usize);
    let mut own = layout.pixels;
    // Moss runs on past the rim of each piece of the picture, or smaller copies would mix bare stone into the seam.
    for _ in 0..RIM {
        if !own.contains(&u32::MAX) { break }
        let old = own.clone();
        let source = |o: usize| {
            let (x, y) = (o % w, o / w);
            let near = [(x > 0).then(|| o - 1), (x + 1 < w).then(|| o + 1), (y > 0).then(|| o - w), (y + 1 < h).then(|| o + w)];
            near.into_iter().flatten().find(|&i| old[i] < BARE)
        };
        own.par_iter_mut().enumerate().filter(|(_, b)| **b == u32::MAX).for_each(|(o, b)| {
            if let Some(i) = source(o) { *b = old[i] }
        });
    }
    let size = Vec2::new(w as f32, h as f32);
    let spot = |o: usize, sample: u32| -> Option<(Vec3, Habitat)> {
        let b = f.bits.get(triangle(sample))?;
        let k = weights(b.at.map(|a| f.uv(host.mesh, b, a) * size - 0.5), Vec2::new((o % w) as f32, (o / w) as f32))?;
        let q = b.nodes.map(|i| f.points[i as usize]);
        let inside = k.max(Vec3::ZERO);
        Some((q[0] * k.x + q[1] * k.y + q[2] * k.z, f.place(b, inside / inside.element_sum())))
    };
    // Moss, the height of its cushions, how wet the stone looks, and the colour's tone.
    let solid = Space::solid(seed, 0.001);
    // A bunch that hangs down grows out of a pad, and the pad is moss in the map as well.
    const PAD: f32 = 0.15;
    let cell = |p: Vec3| (p / PAD).floor().as_ivec3();
    let mut pads: HashMap<glam::IVec3, Vec<Vec3>> = HashMap::new();
    for s in stands.iter().filter(|s| s.kind == BEARD) {
        let p = s.pos + Vec3::Y * 0.02;
        for k in 0..27 { pads.entry(cell(p) + glam::IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1)).or_default().push(p) }
    }
    let pad = |q: Vec3| pads.get(&cell(q)).map_or(0.0, |v| {
        // Never a round disc: its rim frays outwards, and it is wider than high.
        let fray = (0.09 * fbm(q * 22.0, 3, 0.65, seed ^ 0x316)).clamp(-0.045, 0.0);
        v.iter().map(|p| smoothstep(0.100, 0.070, ((q - *p) * Vec3::new(1.0, 1.35, 1.0)).length() + fray)).fold(0.0, f32::max)
    });
    let grown: Vec<([f32; 4], Vec3)> = own.par_iter_mut().enumerate().map(|(o, sample)| {
        let Some((q, l)) = spot(o, *sample) else { return ([0.0; 4], Vec3::ZERO) };
        let (inner, [big, small]) = mat(&l, q, amount, seed);
        let inner = inner.max(pad(q));
        let edge = taper(strength(*sample), q, seed);
        *sample = with_strength(*sample, to_u8(edge));
        let cover = inner.max(big).max(small);
        let m = cover * edge;
        // Water finds the same ways down for years, so what it wets are streaks.
        let streak = fbm(q * Vec3::new(5.0, 0.55, 5.0), 4, 0.65, seed ^ 0x314);
        let wet = edge * smoothstep(0.16, 0.52, l.damp + 0.55 * streak * smoothstep(0.05, 0.25, l.damp));
        if m <= 0.0 { return ([0.0, 0.0, wet, 0.0], Vec3::ZERO) }
        let swell = 0.5 + 0.5 * fbm(q * 9.0, 3, 0.7, seed ^ 0x311);
        let shoot = fbm(q * 160.0, 2, 0.5, seed ^ 0x312);
        let tone = 0.5 + 0.5 * fbm(q * 4.0, 4, 0.6, seed ^ 0x313);
        // A fade in coverage is not a cliff. Differentiate the full
        // cushion, then attenuate just its tilt in finish.
        let high = (inner * (0.006 + 0.022 * swell)).max(big * 0.13 * LOOSE[0]).max(small * 0.10 * LOOSE[1]) + cover * 0.0022 * shoot;
        ([m, high, wet, tone],
            // The same green as moss on rocks and walls. A tip is young growth.
            crate::moss::pigment(&solid, q, 0.5 + 0.5 * solid.noise(q, 0.02, 213), lerp(0.60, 0.42, inner) + 0.75 * shoot, m, smoothstep(0.4, 0.9, l.crack)))
    }).collect();
    finish(f, host, &own, &grown, amount, &layout.piece)
}

// Combine cushion heights with the grain of the host.
fn finish(f: &GrowthField, host: &Host, own: &[u32], grown: &[([f32; 4], Vec3)], amount: f32, piece: &[u32]) -> (PbrTextures, Tex) {
    let tex = &host.tex;
    let (w, h) = (tex.albedo.size as usize, tex.albedo.height as usize);
    let size = Vec2::new(w as f32, h as f32);
    let piece = |o: usize| f.bits.get(triangle(own[o])).map(|b| piece[b.of as usize]);
    let (mut al, mut no, mut or, mut co) = (tex.albedo.mips[0].clone(), tex.normal.mips[0].clone(), tex.orm.mips[0].clone(), vec![0u8; w * h * 4]);
    al.par_chunks_mut(4).zip(no.par_chunks_mut(4)).zip(or.par_chunks_mut(4)).zip(co.par_chunks_mut(4)).enumerate().for_each(|(o, (((al, no), or), co))| {
        let ([m, _, wet, tone], green) = grown[o];
        co.copy_from_slice(&[to_u8(m), to_u8(wet), 0, 255]);
        let Some(b) = f.bits.get(triangle(own[o])) else { return };
        // Water darkens stone and makes it smoother. That is the stone itself, not a shadow.
        let wet = amount.sqrt() * wet * (1.0 - m);
        if m <= 0.0 && wet <= 0.0 { return }
        let old = Vec3::from([0, 1, 2].map(|k| hex((al[k] as u32) << 16).x));
        let c = old * (1.0 - 0.50 * wet);
        // It thins out into single cushions over a few centimetres.
        let c = c.lerp(green, smoothstep(0.25, 0.75, m * 0.9 + 0.55 * (tone - 0.5) * (1.0 - m)));
        for k in 0..3 { al[k] = to_srgb8(c[k]) }
        or[1] = to_u8(lerp(or[1] as f32 / 255.0 * (1.0 - 0.24 * wet), 0.96, m));
        if m > 0.0 {
            // Metres that one pixel spans here, so cushions are as steep on a stretched ledge as on a face.
            let (t, q) = (b.at.map(|a| f.uv(host.mesh, b, a) * size), b.nodes.map(|i| f.points[i as usize]));
            let (e, g, d) = (t[1] - t[0], t[2] - t[0], (t[1] - t[0]).perp_dot(t[2] - t[0]));
            let (du, dv) = (((q[1] - q[0]) * g.y - (q[2] - q[0]) * e.y) / d, ((q[2] - q[0]) * e.x - (q[1] - q[0]) * g.x) / d);
            let (x, y) = (o % w, o / w);
            // The next pixel may belong to another part of the cliff. Then this side counts alone.
            let mine = piece(o);
            let rise = |back: Option<usize>, on: Option<usize>| {
                // A one-sided difference across a cut can be steeper than
                // the original central difference. Keep only the other axis.
                if [back, on].into_iter().flatten().any(|i| own[i] == BARE) { return 0. }
                let [a, b] = [back, on].map(|n| n.filter(|n| piece(*n) == mine));
                (grown[b.unwrap_or(o)].0[1] - grown[a.unwrap_or(o)].0[1]) / (a.is_some() as u32 + b.is_some() as u32).max(1) as f32
            };
            let slope = Vec2::new(rise((x > 0).then(|| o - 1), (x + 1 < w).then(|| o + 1)) / du.length().max(1e-5), rise((y > 0).then(|| o - w), (y + 1 < h).then(|| o + w)) / dv.length().max(1e-5));
            let n = Vec3::new(no[0] as f32, no[1] as f32, no[2] as f32) / 127.5 - 1.0;
            // Only the new cushion slope needs orienting. Compare the
            // host's bitangent with V here, including mirrored islands.
            // Without a frame retain the original up-green sheet convention.
            let mesh = host.mesh;
            let face = b.of as usize * 3;
            let mut bitangent = Vec3::ZERO;
            for &i in &mesh.idx[face..face + 3] {
                if let (Some(n), Some(t)) = (mesh.nrm.get(i as usize), mesh.tan.get(i as usize)) {
                    bitangent += n.cross(t.truncate()) * t.w;
                }
            }
            let green = if bitangent.dot(dv) > 0. { -slope.y } else { slope.y };
            let tilt = strength(own[o]) as f32 / 255.;
            let s = Vec2::new(n.x, n.y) / n.z.max(0.1) * (1.0 - 0.6 * m) + tilt * Vec2::new(-slope.x, green).clamp(Vec2::splat(-1.6), Vec2::splat(1.6));
            let n = Vec3::new(s.x, s.y, 1.0).normalize() * 0.5 + 0.5;
            for k in 0..3 { no[k] = to_u8(n[k]) }
        }
    });
    let (tw, th) = (w as u32, h as u32);
    (PbrTextures { albedo: Tex::new(tw, th, TexKind::Color, al), normal: Tex::new(tw, th, TexKind::Normal, no), orm: Tex::new(tw, th, TexKind::Linear, or) }, Tex::new(tw, th, TexKind::Linear, co))
}
const STAR: u32 = 0;
const FEATHER: u32 = 1;
const FERN: u32 = 2;
const BEARD: u32 = 3;
const KINDS: usize = 4;
/// Variants of the fern: green ones first, then last year's crowns, half brown. They share one set of maps.
const GREEN: u32 = 6;
const OLD: u32 = 4;
/// Lengths of the hanging tufts in metres, longest first, and how many of each.
const BEARDS: [f32; 4] = [0.55, 0.36, 0.22, 0.12];
const EACH: u32 = 3;
/// Half the width of a hanging tuft.
const HALF: f32 = 0.06;
/// Maps without their largest copies, `most` pixels wide at the widest.
fn smaller(mut t: PbrTextures, most: u32) -> PbrTextures {
    for t in [&mut t.albedo, &mut t.normal, &mut t.orm] {
        while t.size > most && t.mips.len() > 1 {
            t.mips.remove(0);
            (t.size, t.height) = ((t.size / 2).max(1), (t.height / 2).max(1));
        }
    }
    t
}
fn make(kind: u32, seed: u32) -> Kind {
    let plant = |name, species, variants, height, dryness| {
        let c = generate_cover(&CoverParams { species, seed, variants, height, dryness, ..Default::default() });
        let shadows = c.variants.iter().map(|v| v[3].clone()).collect();
        Kind { name, variants: c.variants.into_iter().map(Vec::from).collect(), ends: vec![0.8, 1.8, 5.0, 60.0], shadows, light: None, tex: c.tex, transmission: c.transmission, cutout: false }
    };
    // Moss: every leaf that shows for a face close by, and from a step back a small relief with a picture of the leaves. Beyond that the
    // moss in the maps is enough.
    let moss = |name, species, from: usize| {
        let k: Kind = plant(name, species, 4, 1.0, 0.15);
        let (small, light) = tuft::light(&k.variants.iter().map(|v| &v[0]).collect::<Vec<_>>(), &k.tex);
        let variants = k.variants.par_iter().zip(small).map(|(v, s)| vec![tuft::thin(&v[from], 4500), s]).collect();
        Kind { variants, ends: vec![1.3, 8.5], shadows: vec![], light: Some(light), tex: smaller(k.tex, 512), ..k }
    };
    match kind {
        STAR => return moss("star moss", Species::StarMoss, 0),
        FEATHER => return moss("feather moss", Species::FeatherMoss, 1),
        FERN => {
            let mut fern = plant("fern", Species::Fern, GREEN, 1.0, 0.10);
            let old = plant("old fern", Species::Fern, OLD, 1.0, 0.65);
            fern.variants.extend(old.variants);
            fern.shadows.extend(old.shadows);
            fern.tex = smaller(fern.tex, 1024);
            return fern;
        }
        _ => {}
    }
    // A bunch: threads of unequal length from one root, long in the middle and short at the hem. Not a row along an edge, that reads
    // as a comb.
    let bunch = |i: u32| {
        let long = BEARDS[(i / EACH) as usize];
        let mut r = Rng::new((seed as u64) << 20 ^ i as u64 ^ 0xb0b);
        let mut out = MeshData::default();
        for k in 0..11u32 {
            let far = (k as f32 / 11.0).sqrt();
            let (s, c) = (k as f32 * 2.399_963 + r.f()).sin_cos();
            // Its foot is an oval, flat against the rock behind.
            let at = Vec3::new(c * far * HALF * 0.62, 0.014 - 0.012 * far, s * far * 0.020);
            let len = long * lerp(1.0, 0.30, far) * r.range(0.72, 1.0);
            let turn = (0..8).map(|t| hanging_threads(&[at, at + Vec3::X * 0.006], len, 3.0, seed ^ (i * 77 + k * 13 + t * 1009))).max_by(|a, b| b.bounds().0.y.total_cmp(&a.bounds().0.y)).unwrap();
            out.append(&turn, |p| p, |n| n);
        }
        out
    };
    let mut tex = hanging_moss(&[Vec3::X * -HALF, Vec3::X * HALF], BEARDS[0], 1.5, seed, 1024).tex;
    // Moss that hangs from wet rock is olive. The grey one grows on dry branches.
    let tint = hex(0x5d6a2a) / hex(0x7c8768);
    for m in &mut tex.albedo.mips { m.chunks_exact_mut(4).for_each(|p| for k in 0..3 { p[k] = to_srgb8(hex((p[k] as u32) << 16).x * tint[k]) }) }
    let meshes: Vec<_> = (0..BEARDS.len() as u32 * EACH).map(|i| vec![bunch(i)]).collect();
    Kind { name: "beard moss", variants: meshes, ends: vec![60.0], shadows: vec![], light: None, tex, transmission: 0.3, cutout: true }
}
/// Real points of a plant, to see whether it fits a place.
struct Body { low: Vec3, high: Vec3, feet: Vec<Vec3>, tips: Vec<Vec3> }
impl Body {
    fn new(k: &Kind, kind: u32, v: usize) -> Body {
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for m in k.variants[v].iter().chain(k.shadows.get(v)) { let (a, b) = m.bounds(); (low, high) = (low.min(a), high.max(b)) }
        let some = |n: usize, pick: &dyn Fn(&Vec3) -> bool| { let all: Vec<Vec3> = k.variants[v][0].pos.iter().copied().filter(pick).collect(); all.iter().copied().step_by((all.len() / n).max(1)).collect::<Vec<_>>() };
        let (feet, tips) = match kind {
            FERN => (some(8, &|p| p.y.abs() < 0.004 && p.length() < 0.012), some(70, &|p| p.y > 0.04)),
            // Its first centimetres come out of the rock. A bunch that is no longer than that has no tips, and nothing is asked of it.
            BEARD => (vec![], some(90, &|p| p.y < -0.045)),
            _ => (some(14, &|p| p.y < 0.001), some(30, &|p| p.y > 0.007)),
        };
        Body { low, high, feet, tips }
    }
}
/// Keeps what comes first and drops what stands too close to it.
struct Crowd {
    cell: f32,
    at: HashMap<[i32; 3], Vec<Vec3>>,
}
impl Crowd {
    fn new(cell: f32) -> Crowd { Crowd { cell, at: HashMap::new() } }
    fn take(&mut self, p: Vec3, r: f32) -> bool {
        let c = (p / self.cell).floor().as_ivec3();
        for x in -1..=1 { for y in -1..=1 { for z in -1..=1 {
            if self.at.get(&(c + glam::IVec3::new(x, y, z)).to_array()).is_some_and(|v| v.iter().any(|q| q.distance_squared(p) < r * r)) { return false }
        } } }
        self.at.entry(c.to_array()).or_default().push(p);
        true
    }
}
/// A place that looks right before anyone asks which plant fits it.
enum Idea {
    Fern { at: Vec3, away: Vec3, lean: f32, turn: f32, size: f32, variant: u32 },
    /// The lengths that have room, longest first, and the pad round its root.
    Beard { pos: Vec3, away: Vec3, side: Vec3, fits: Vec<u32>, which: u32, pad: Vec<(Stood, u32)> },
    Tuft(Stood),
}
/// A plant: kind, variant, place, turn and size. `flat`: how it lies when it only follows the rock.
#[derive(Clone, Copy)]
struct Stood { kind: u32, variant: u32, pos: Vec3, rot: Quat, scale: f32, flat: Quat }
struct Try { first: f32, id: u32, on: u32, idea: Idea }
/// Places tried on each square metre, and on a whole cliff at the most.
const TRIES: f32 = 700.0;
const MOST_TRIES: f32 = 3e6;
fn settle(f: &GrowthField, mesh: &MeshData, amount: f32, p: &Overgrown, layout: &Layout) -> (Vec<Option<Kind>>, Vec<Stand>) {
    let ideas = ideas(f, mesh, amount, p, layout);
    // Only what is asked for gets made.
    let kinds: Vec<Option<Kind>> = (0..KINDS as u32).map(|k| ideas.iter().any(|t| match &t.idea { Idea::Fern { .. } => k == FERN, Idea::Beard { .. } => k == BEARD || k == FEATHER, Idea::Tuft(s) => k == s.kind }).then(|| make(k, p.seed))).collect();
    let bodies: Vec<Vec<Body>> = kinds.iter().enumerate().map(|(i, k)| k.iter().flat_map(|k| (0..k.variants.len()).map(move |v| Body::new(k, i as u32, v))).collect()).collect();
    let body = |s: &Stood| &bodies[s.kind as usize][s.variant as usize];
    let free = |a: Vec3, b: Vec3| { let d = b - a; let far = d.length(); far < 1e-5 || f.bvh.hit(a, d / far, far).is_none() };
    let share = |all: &[Vec3], s: &Stood, bad: &dyn Fn(Vec3) -> bool| all.iter().filter(|q| bad(s.pos + s.rot * (**q * s.scale))).count() as f32 / all.len().max(1) as f32;
    // Its stems reach the rock, and its leaves are not inside it.
    let stands = |s: &Stood, lift: f32, buried: f32| {
        let up = s.rot * Vec3::Y;
        share(&body(s).feet, s, &|q| free(q + up * 0.03, q - up * 0.010)) <= 0.20 && share(&body(s).tips, s, &|q| !free(s.pos + up * lift, q)) <= buried
    };
    // Where a leaning tuft does not fit, it lies flatter. Where that does not help, it is a smaller one.
    let tuft = |s: Stood| [(0.0, 1.0), (0.6, 1.0), (1.0, 1.0), (1.0, 0.8), (1.0, 0.62), (1.0, 0.48)].into_iter().map(|(flat, size)| Stood { rot: s.rot.slerp(s.flat, flat), scale: s.scale * size, ..s }).find(|s| stands(s, 0.012, 0.14));
    let boxed = |s: Stood, on: u32| {
        let b = body(&s);
        let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
        for c in 0..8 { let v = s.pos + s.rot * (Vec3::new(if c & 1 == 0 { b.low.x } else { b.high.x }, if c & 2 == 0 { b.low.y } else { b.high.y }, if c & 4 == 0 { b.low.z } else { b.high.z }) * s.scale); low = low.min(v); high = high.max(v) }
        Stand { kind: s.kind, variant: s.variant, pos: s.pos, rot: s.rot, scale: s.scale, low, high, on }
    };
    let found: Vec<(f32, u32, Stand, Vec<Stand>)> = ideas.into_par_iter().flat_map_iter(|t| {
        let mut out = vec![];
        match t.idea {
            Idea::Fern { at, away, lean, turn, size, variant } => {
                // It leans out from the wall as far as it must, and is smaller where that does not help.
                let mut size = size;
                'fits: while size > 0.4 {
                    for more in [1.0, 1.7, 2.6] {
                        let up = (Vec3::Y + away * lean * more).normalize();
                        let s = Stood { kind: FERN, variant, pos: at - up * 0.008, rot: Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(turn), scale: size, flat: Quat::IDENTITY };
                        if stands(&s, 0.03, 0.10) { out.push((t.first, t.id, boxed(s, t.on), vec![])); break 'fits }
                    }
                    size *= 0.8;
                }
            }
            Idea::Beard { pos, away, side, fits, which, pad } => {
                // Turned about the plumb line only, so it always hangs straight down.
                let rot = Quat::from_rotation_arc(Vec3::X, side);
                let hung = fits.into_iter().map(|j| Stood { kind: BEARD, variant: j * EACH + which, pos, rot, scale: 1.0, flat: rot }).find(|s| {
                    // Each thread: open in front, and nothing between it and its root.
                    share(&body(s).tips, s, &|q| !free(q + away * 0.12, q) || !free(Vec3::new(q.x, pos.y - 0.045, q.z), q)) == 0.0
                });
                if let Some(s) = hung {
                    out.push((t.first, t.id, boxed(s, t.on), pad.into_iter().filter_map(|(s, on)| Some(boxed(tuft(s)?, on))).collect()));
                }
            }
            Idea::Tuft(s) => out.extend(tuft(s).map(|s| (t.first, t.id, boxed(s, t.on), vec![]))),
        }
        out
    }).collect();
    let mut out = vec![];
    // The pads of the bunches that found a place. They come before all other feather moss, and pads of the others never do.
    let mut pads: Vec<(f32, u32, Stand)> = vec![];
    for (kind, room) in [(FERN, 0.24f32), (BEARD, 0.09), (STAR, 0.042), (FEATHER, 0.055)] {
        let mut mine: Vec<(f32, u32, &Stand, &[Stand])> = found.iter().filter(|t| t.2.kind == kind).map(|t| (t.0, t.1, &t.2, &t.3[..])).collect();
        if kind == FEATHER { mine.extend(pads.iter().map(|t| (t.0, t.1, &t.2, &[][..]))) }
        mine.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut crowd = Crowd::new(room * 1.4);
        let taken: Vec<_> = mine.into_iter().filter(|t| crowd.take(t.2.pos, room * t.2.scale.min(1.3))).take(p.most as usize).collect();
        out.extend(taken.iter().map(|t| *t.2));
        let more: Vec<_> = taken.iter().flat_map(|t| t.3.iter().map(|s| (t.0 - 4.0, t.1, *s))).collect();
        pads.extend(more);
    }
    // A corner of the host always holds it, so nobody needs the maps to find its place.
    debug_assert!(out.iter().all(|s| (s.on as usize) < mesh.tris()));
    (kinds, out)
}
fn ideas(f: &GrowthField, mesh: &MeshData, amount: f32, p: &Overgrown, layout: &Layout) -> Vec<Try> {
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let free = |o: Vec3, d: Vec3, far: f32| f.bvh.hit(o, d, far).is_none();
    let foot = f.points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let solid = Space::solid(p.seed, 0.001);
    let whole: f32 = f.bits.iter().map(|b| { let q = b.nodes.map(|k| f.points[k as usize]); (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5 }).sum();
    let tries = TRIES.min(MOST_TRIES / whole.max(1e-6));
    f.bits.par_iter().enumerate().flat_map_iter(|(i, b)| {
        // Its own dice, so the order of work changes nothing.
        let mut r = Rng::new(((p.seed as u64) << 32) ^ i as u64 ^ 0x0b5e);
        let q = b.nodes.map(|k| f.points[k as usize]);
        let area = (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5;
        let want = area * tries;
        let count = want as usize + r.chance(want.fract()) as usize;
        let mut out = vec![];
        for k in 0..count {
            let (u, v) = (r.f().sqrt(), r.f());
            let w = Vec3::new(1.0 - u, u * (1.0 - v), u * v);
            let at = q[0] * w.x + q[1] * w.y + q[2] * w.z;
            let l = f.place(b, w);
            let n = (f.normals[b.nodes[0] as usize] * w.x + f.normals[b.nodes[1] as usize] * w.y + f.normals[b.nodes[2] as usize] * w.z).normalize_or(Vec3::Y);
            let (dice, turn, sort, big) = (r.f(), r.range(0.0, std::f32::consts::TAU), r.f(), r.log_normal(1.0, 0.16));
            let (inner, [cushion, _]) = mat(&l, at, amount, p.seed);
            // The smallest cushions are only painted.
            let m = inner.max(cushion);
            let id = (i as u32).wrapping_mul(64).wrapping_add(k as u32);
            // Keep drawing the same dice for the rest of the face.
            let edge = layout.growth(f.uv(mesh, b, b.at[0] * w.x + b.at[1] * w.y + b.at[2] * w.z), at, p.seed);
            let blocked = edge < 0.2;
            let mut add = |first: f32, idea: Idea| if !blocked { out.push(Try { first, id, on: b.of, idea }) };
            let away = flat(n).normalize_or_zero();
            // Ferns: rare, on a damp shelf or in a real crack, with room over them.
            let soil = (smoothstep(0.10, 0.28, l.ledge) * smoothstep(0.35, 0.6, l.slope)).max(0.8 * smoothstep(0.5, 0.9, l.crack) * smoothstep(0.35, 0.8, l.shelter) * smoothstep(-0.15, 0.1, l.slope));
            let lush = rich(at, p.seed);
            let fern = soil * smoothstep(0.2, 0.5, l.damp) * smoothstep(0.03, 0.12, l.day) * smoothstep(0.1, 0.4, m) * lerp(0.35, 1.0, lush);
            if dice < 0.16 * amount && fern > 0.2 {
                let lean = 0.55 * (1.0 - l.slope.max(0.0) * 0.6);
                let up = (Vec3::Y + away * lean).normalize();
                // A crown is 54 cm wide at size 1. Shelves in rich spots carry full ones, cracks and dry spots small ones.
                let mut size = big * big * lerp(0.45, 1.25, smoothstep(0.25, 0.8, fern));
                let (s, c) = basis(up);
                while size > 0.4 {
                    // Leaves must not end up inside the rock. A few may touch the wall behind.
                    let shut = (0..10).filter(|k| { let (y, x) = (*k as f32 * 0.628).sin_cos(); let d = (up * 0.55 + (s * x + c * y) * 0.85).normalize(); !free(at + up * 0.03, d, 0.27 * size) }).count();
                    if shut <= 3 && free(at + up * 0.03, Vec3::Y, 0.30 * size) { break }
                    size *= 0.8;
                }
                let old = r.chance(0.14);
                if size > 0.4 { let variant = if old { GREEN + r.int(OLD as usize) as u32 } else { r.int(GREEN as usize) as u32 }; add(sort * 0.6 + 1.0 - fern, Idea::Fern { at, away, lean, turn, size, variant }) }
                continue;
            }
            // Beard moss: under a lip, where the rock draws back and there is air below.
            if dice > 0.72 && m.max(l.root) > 0.18 && l.slope < 0.45 && l.slope > -0.75 && l.damp > lerp(0.45, 0.14, rich(at, p.seed)) && away != Vec3::ZERO {
                let side = away.cross(Vec3::Y);
                let holds = |x: f32| !free(at + side * x + away * 0.05 + Vec3::Y * 0.02, -away, 0.11);
                let back = |y: f32| free(at + away * 0.04 - Vec3::Y * y, -away, 0.04 + 0.5 * y);
                if holds(-0.7 * HALF) && holds(0.7 * HALF) && back(0.07) && back(0.14) {
                    let pos = at - away * 0.004;
                    // Swept over its whole width and depth, down and across, so no edge slips through between. It ends above the ground.
                    let room = |far: f32| pos.y - far > foot
                        && [-1.3, -1.0, -0.5, 0.0, 0.5, 1.0, 1.3].iter().all(|x| [0.0, 0.018, 0.05].iter().all(|z| free(pos + side * (*x * HALF) + away * (0.012 + z) - Vec3::Y * 0.03, Vec3::NEG_Y, far)))
                        && (0..=6).all(|k| free(pos - side * (1.3 * HALF) + away * 0.03 - Vec3::Y * (0.03 + (far - 0.03) * k as f32 / 6.0), side, 2.6 * HALF));
                    let first = if rich(at, p.seed) > 0.4 { r.int(2) } else { 1 + r.int(3) };
                    let fits: Vec<u32> = (first..BEARDS.len()).filter(|j| room(BEARDS[*j] * 1.1 + 0.05)).map(|j| j as u32).collect();
                    if !fits.is_empty() {
                        let which = r.int(EACH as usize) as u32;
                        // It hangs from a pad of moss that sits on the edge and hides the root.
                        let mut pad = vec![];
                        for k in 0..9 {
                            let (s, c) = (k as f32 * 2.399_963).sin_cos();
                            let far = (k as f32 / 9.0).sqrt();
                            let o = at + side * (c * far * HALF * 1.1) + Vec3::Y * (0.022 + s * far * 0.030) + away * 0.10;
                            let Some((d, tri)) = f.bvh.hit(o, -away, 0.16) else { continue };
                            let variant = r.int(4) as u32;
                            let fringe = layout.pad_growth(mesh, tri, o - away * d, p.seed);
                            if fringe < 0.2 { continue }
                            let c = [0, 1, 2].map(|k| mesh.pos[mesh.idx[tri as usize * 3 + k] as usize]);
                            let n = (c[1] - c[0]).cross(c[2] - c[0]).normalize_or(away);
                            pad.push((Stood { kind: FEATHER, variant, pos: o - away * d - n * 0.004, rot: Quat::from_rotation_arc(Vec3::Y, (n + Vec3::Y * 0.3).normalize_or(n)) * Quat::from_rotation_y(k as f32 * 1.7), scale: fringe * lerp(1.0, 0.6, far), flat: Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(k as f32 * 1.7) }, tri));
                        }
                        add(sort, Idea::Beard { pos, away, side, fits, which, pad });
                    }
                }
                continue;
            }
            // Shoots stand only well inside the patch that the maps show.
            if (inner > 0.75 || cushion > 0.9) && dice < 0.72 {
                let kind = if fbm(at * 2.2, 2, 0.6, p.seed ^ 0x77) > 0.05 { STAR } else { FEATHER };
                // Shoots make a cushion together: long at its crown, short at its hem, and leaning out from its middle.
                let swell = |q: Vec3| crate::moss::dome(&solid, q) / 0.0198;
                let here = swell(at);
                let (s, c) = basis(n);
                let fall = s * (here - swell(at + s * 0.015)) + c * (here - swell(at + c * 0.015));
                let up = (n + Vec3::Y * 0.15 + fall.clamp_length_max(0.8)).normalize_or(n);
                add(sort + 1.0 - here, Idea::Tuft(Stood { kind, variant: r.int(4) as u32, pos: at - n * 0.004, rot: Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(turn), scale: edge * big * lerp(0.50, 1.20, here.clamp(0.0, 1.0)) * lerp(0.55, 1.0, inner), flat: Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(turn) }));
            }
        }
        out
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn moss_ramp_follows_the_hosts_green_axis() {
        // A vertical panel with +V down, then up. Give each the two
        // tangent conventions in turn. The ramp grows towards the bottom.
        for down in [-1., 1.] {
            for w in [1., -1.] {
                let mut mesh = MeshData::default();
                for (x, y) in [(0., 0.), (1., 0.), (0., 1.), (1., 1.)] {
                    let v = if down < 0. { 1. - y } else { y };
                    mesh.push(Vec3::new(x, y, 0.) * 0.04, Vec3::Z, Vec2::new(x, v), Vec3::X.extend(w), Vec2::ZERO);
                }
                mesh.idx.extend([0, 1, 2, 1, 3, 2]);
                let field = GrowthField::new(&mesh, None, 1);
                let own = raster(&field, &mesh, 8, 8, vec![u32::MAX; 64]);
                let map = |kind, c: [u8; 4]| Tex::new(8, 8, kind, c.repeat(64));
                let tex = PbrTextures {
                    albedo: map(TexKind::Color, [80, 80, 80, 255]),
                    normal: map(TexKind::Normal, [128, 150, 251, 255]),
                    orm: map(TexKind::Linear, [255, 200, 0, 0]),
                };
                let host = Host { mesh: &mesh, tex, mask: None };
                // Five mm per pixel. Rise 1 mm right, 2 mm down.
                let grown: Vec<_> = (0..64).map(|i| {
                    let y = if down < 0. { i / 8 } else { 7 - i / 8 };
                    ([1., (i % 8 + 2 * y) as f32 * 0.001, 0., 0.], Vec3::ZERO)
                }).collect();
                let (out, _) = finish(&field, &host, &own, &grown, 1., &pieces(host.mesh, &vec![true; host.mesh.tris()]));
                let pixel = &out.normal.mips[0][4 * 18..];
                let n = Vec3::from([0, 1, 2].map(|i| pixel[i] as f32 / 127.5 - 1.));
                let t = mesh.tan[0];
                let face = mesh.nrm[0];
                let world = t.truncate() * n.x + face.cross(t.truncate()) * t.w * n.y + face * n.z;
                // The host grain keeps its own tilt even where moss covers it.
                let expected = Vec3::new(-0.2, 0.4 + w * 0.4 * 22.5 / 123.5, 1.).normalize();
                assert!(world.distance(expected) < 0.012, "V {down}, w {w}, normal {world}");
                for side in [1., -1.] {
                    let red = (side * face + Vec3::Y).normalize();
                    let blue = (side * face - Vec3::Y).normalize();
                    let lit = world * side;
                    assert!((lit.dot(red) - lit.dot(blue)) * side > 0.35);
                }
            }
        }
    }

    /// Long thin triangles beside even ones, with room for a few hundred pieces only. The field gets coarser and says so, and no part of
    /// the host is lost.
    #[test]
    fn a_small_limit_makes_the_field_coarser_and_loses_nothing() {
        let mut m = MeshData::default();
        for i in 0..=10 { for y in [0.0, 6.0, 6.5] { m.push(Vec3::new(i as f32 * if y > 0.0 { 0.3 } else { 0.02 }, y, 0.0), Vec3::Z, Vec2::new(i as f32 * 0.1, y / 6.5), Vec3::X.extend(1.0), Vec2::ONE); } }
        for i in 0..10u32 { for k in 0..2 { let a = i * 3 + k; m.idx.extend([a, a + 3, a + 1, a + 1, a + 3, a + 4]) } }
        let area = |points: &[Vec3], bits: &[Bit]| bits.iter().map(|b| { let q = b.nodes.map(|k| points[k as usize]); (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5 }).sum::<f32>();
        let (points, _, bits, free) = split(&m, LIMIT, &[]);
        assert_eq!(free, SPACING);
        let whole = area(&points, &bits);
        assert!(bits.len() > 1000, "only {} pieces", bits.len());
        for limit in [30, 300, 1000] {
            let (points, normals, bits, far) = split(&m, limit, &[]);
            assert!(bits.len() <= limit.max(m.tris()), "{} pieces, allowed {limit}", bits.len());
            assert!(far > SPACING && points.len() == normals.len());
            for t in 0..m.tris() as u32 { assert!(bits.iter().any(|b| b.of == t), "triangle {t} is gone") }
            assert!((area(&points, &bits) / whole - 1.0).abs() < 1e-3);
            for b in &bits { for k in 0..3 { assert!(points[b.nodes[k] as usize].distance(points[b.nodes[(k + 1) % 3] as usize]) <= far) } }
        }
    }
}
