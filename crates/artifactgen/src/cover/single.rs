//! PlantBlades plants as a few triangles each, for games that place their plants one by one: tufts, flowers and ferns among other grass.
//!
//! Each variant is looked at alone, from all sides. Its pieces then come in order, the one first that fills most of what is still
//! missing in the outline. Flower heads and other spots with a colour of their own count more. So any beginning of the list is the best
//! plant for that many triangles, and levels are only cuts of it. `Laws` say how many pieces stand at a distance, as in `meadow`.
use super::{CoverAsset, meadow::{Blades, Laws, Part, linear, parts, sheet, texel}};
use crate::{mesh::*, util::*};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SingleParams {
    /// Triangles of a plant close by. A frond of a fern counts as one piece, so ferns take up to `fronds` times as many.
    pub triangles: f32,
    pub fronds: f32,
    /// Real plants up to about here, blades from here on.
    pub near: f32,
    /// All pieces stand up to this many metres. Beyond, fewer do, and those are wider, so that a plant covers as much as before.
    pub full: f32,
    /// Metres between which the plants shrink away.
    pub fade: (f32, f32),
    /// Blades of every variant must cover at least this share of what the real plant covers, from the side where they cover least. Else the
    /// whole kind keeps its real meshes (`PlantBlades::seam` gives nothing). Leaf litter does: few triangles cannot follow leaves that lie
    /// flat. 0 takes all blades as they are.
    pub least: f32,
    /// Width of the one texture that all plants share.
    pub texture_size: u32,
}
impl Default for SingleParams {
    fn default() -> Self {
        SingleParams { triangles: 120.0, fronds: 1.25, near: 3.0, full: 8.0, fade: (60.0, 80.0), least: 0.7, texture_size: 512 }
    }
}
impl SingleParams {
    /// The same, with every number one that can be drawn: what is no number becomes the default, and what is too small or too large the
    /// nearest that works. `Singles::params` says what was used.
    pub fn checked(&self) -> SingleParams {
        let d = SingleParams::default();
        let fit = |x: f32, usual: f32, lo: f32, hi: f32| if x.is_nan() { usual } else { x.clamp(lo, hi) };
        let from = fit(self.fade.0, d.fade.0, 0.5, 1e4);
        SingleParams {
            triangles: fit(self.triangles, d.triangles, 0.0, 5000.0),
            fronds: fit(self.fronds, d.fronds, 0.0, 10.0),
            near: fit(self.near, d.near, 0.1, 1e4),
            full: fit(self.full, d.full, 0.1, 1e4),
            fade: (from, fit(self.fade.1, d.fade.1, 0.0, 2e4).max(from * 1.05)),
            least: fit(self.least, d.least, 0.0, 1.0),
            texture_size: self.texture_size.clamp(64, 8192),
        }
    }
}
/// How well the blades stand in for the plant, seen from all sides at the seam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Seam {
    /// What the blades cover against what the plant covers. From the worst side: `worst_area`.
    pub area: f32,
    pub worst_area: f32,
    /// From the side where they cover least.
    pub least_area: f32,
    /// Share of the plant's outline that the blades fill.
    pub filled: f32,
    /// Average colour with sky light, linear: the plant's and the blades'.
    pub plant: Vec3,
    pub blades: Vec3,
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct PlantBlades {
    /// Metres from the eye to the plant, over its size, from which on each mesh will do. Each is the beginning of the one before.
    /// `rank.x` is i / n. Add u / n, with a fixed u from 0 to 1 for each plant that stands.
    pub levels: Vec<(f32, Blades)>,
    /// n, the number of pieces.
    pub pieces: u32,
    /// Multiply the colour by this: few pieces cannot carry every shade of the plant.
    pub tint: Vec3,
    /// For this plant when it stands alone. `near` is where its blades may begin: ferns need more room, as their leaflets are finer than
    /// any blade. `lost` comes from its own shadows.
    pub laws: Laws,
    pub seam: Seam,
    /// Whether blades of this kind are good enough to take over: see `SingleParams::least`.
    pub good: bool,
}
impl PlantBlades {
    /// Metres between which the real plant dissolves, for a plant of this size (its scale, the same in all directions). It stands in full
    /// up to the first, and is gone at the second. Its blades have grown in behind it by then: they start at 0.85 times the first and are
    /// complete at 1.15 times.
    ///
    /// Nothing: draw the real plant as far as you see it. Then its blades are not good enough, or there are none, or the plant is so large that the change would come
    /// after `Laws::fade` has begun.
    pub fn seam(&self, scale: f32) -> Option<(f32, f32)> {
        let from = self.laws.near * scale;
        (self.good && self.pieces > 0 && scale > 0.0 && from * DISSOLVED <= self.laws.fade.0).then_some((from, from * DISSOLVED))
    }
    /// Which of `levels` to draw `d` metres from the eye to the root of a plant of this size. With several eyes take the nearest: a finer
    /// mesh is right for all of them.
    pub fn level(&self, d: f32, scale: f32) -> usize {
        level_at(self.levels.iter().map(|l| l.0), d, scale)
    }
}
/// As `PlantBlades::level`, for those who keep only the distances.
pub fn level_at(from: impl DoubleEndedIterator<Item = f32> + ExactSizeIterator, d: f32, scale: f32) -> usize {
    from.enumerate().rev().find(|(_, f)| *f <= d / scale).map_or(0, |l| l.0)
}
/// The real plant is gone at this many times `near`.
pub const DISSOLVED: f32 = 1.2;
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Singles {
    pub params: SingleParams,
    pub tex: PbrTextures,
    /// `kinds[i][variant]`, in the order of the plants given.
    pub kinds: Vec<Vec<PlantBlades>>,
    pub ms: f32,
}
/// Room for u, and for an eye on the move.
const SLACK: f32 = 0.25;
/// Slender blades are at most this much wider than real ones.
const WIDEST: f32 = 1.15;
/// Metres on a side of what one pixel sees of a plant, about as at three metres.
const PIXEL: f32 = 0.002;
/// Most pixels of one look at a plant. Plants larger than about a metre get larger pixels.
const CELLS: f32 = 300_000.0;
/// Metres from the eye at which a gap of one metre is as wide as a pixel, on a screen 1080 high with a view of 52 degrees.
const SHARP: f32 = 1118.0;
/// Pieces that still stand here, in units of `full`, keep the simplest shape they have. A piece never changes its shape, so what makes a
/// plant cheap far off must be cheap from the start.
const LAST: f32 = 5.0;
/// `Laws::fall` and `Laws::thin` for plants of thin blades, and for those of large leaves. A tuft that loses its blades soon and widens the
/// rest shows a few dark bars at 20 m, so it keeps more of them, and narrower.
const THIN: (f32, f32) = (1.25, 0.65);
const LEAFY: (f32, f32) = (2.0, 0.9);
/// Light that gets past a thin leaf, as in `meadow`.
const PAST: f32 = 0.18;
/// Share of the triangles that is gone before a seed stalk may come.
const STALKS: f32 = 0.8;
/// Share of the triangles that goes to the body of a plant before its outline.
const BODY: f32 = 0.3;
/// Sides from which a plant is looked at, and how steeply, as sines.
const SIDES: usize = 6;
const STEEP: [f32; 3] = [0.08, 0.35, 0.75];

/// One way to draw a piece.
#[derive(Clone)]
struct Form { v: Vec<Corner>, idx: Vec<u32> }
#[derive(Clone, Copy)]
struct Corner { pos: Vec3, off: Vec3, nrm: Vec3, uv: Vec2, aux: Vec2, grows: f32 }
/// Far off a leaf gets wider and hardly longer, or the plant would outgrow itself.
const LONG: f32 = 0.1;
const ACROSS: f32 = 0.9;
/// A piece can be drawn in several ways, but only once.
struct Choice { piece: usize, form: Form, color: Vec3 }

fn forms(s: &Part) -> Vec<Form> {
    let u = Vec2::new(s.half_u, 0.0);
    let c = |pos: Vec3, off: Vec3, nrm: Vec3, uv: Vec2, aux: Vec2, grows: f32| Corner { pos, off, nrm: nrm.normalize_or(s.nrm), uv, aux, grows };
    let [foot, mid, tip] = s.line;
    if s.broad {
        let x = mid.1.normalize_or(Vec3::X) * s.round;
        let (a, b) = (c(mid.0, foot.0 - mid.0, s.nrm, s.uv[0], s.aux[0], LONG), c(mid.0, tip.0 - mid.0, s.nrm, s.uv[2], s.aux[2], LONG));
        return vec![Form { v: vec![a, b, c(mid.0, -mid.1, s.nrm - x, s.uv[1] - u, s.aux[1], ACROSS), c(mid.0, mid.1, s.nrm + x, s.uv[1] + u, s.aux[1], ACROSS)], idx: vec![0, 3, 2, 2, 3, 1] }];
    }
    [1.0, 1.0 / WIDEST].iter().flat_map(|thin| {
        let x = foot.1.normalize_or(Vec3::X) * s.round;
        let w = |k: usize, wide: f32| s.line[k].1 * wide * WIDEST * *thin;
        let pair = |k: usize, wide: f32| [c(s.line[k].0, -w(k, wide), s.nrm - x, s.uv[k] - u, s.aux[k], 1.0), c(s.line[k].0, w(k, wide), s.nrm + x, s.uv[k] + u, s.aux[k], 1.0)];
        let end = c(tip.0, Vec3::ZERO, s.nrm, s.uv[2], s.aux[2], 1.0);
        let start = c(foot.0, Vec3::ZERO, s.nrm, s.uv[0], s.aux[0], 1.0);
        let ([fl, fr], [ml, mr]) = (pair(0, 1.0), pair(1, 1.0));
        [
            // A spike; a kite that follows the bend; a band with a point.
            Form { v: vec![fl, fr, end], idx: vec![0, 1, 2] },
            Form { v: vec![start, mr, ml, end], idx: vec![0, 1, 2, 2, 1, 3] },
            Form { v: vec![fl, fr, ml, mr, end], idx: vec![0, 1, 3, 0, 3, 2, 2, 3, 4] },
        ]
    }).collect()
}
/// A cut across a blade: its middle, which way it looks, its place on the picture, `aux`, and how far along the blade it is, from 0 to 1.
#[derive(Clone, Copy)]
struct Cut { at: Vec3, nrm: Vec3, uv: Vec2, aux: Vec2, along: f32 }
/// Cuts from foot to tip, along the blade itself: how far a corner sways tells how far along it is, however much the blade curls.
/// Gives the cuts and the length of the blade.
fn spine(m: &MeshData, corners: &[u32]) -> Option<(Vec<Cut>, f32)> {
    const CUTS: usize = 9;
    let sway = |i: &u32| m.aux[*i as usize].x.fract();
    let (lo, hi) = corners.iter().map(sway).fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
    if corners.len() < 4 || hi - lo < 1e-4 { return None }
    let mut sorted = corners.to_vec();
    sorted.sort_by(|a, b| sway(a).total_cmp(&sway(b)).then(a.cmp(b)));
    // As many corners in each: a blade has its rows closer where it bends more.
    let first = m.nrm[sorted[0] as usize];
    let mut cuts: Vec<Cut> = sorted.chunks(sorted.len().div_ceil(CUTS).max(2)).map(|g| {
        let n = g.len() as f32;
        let mean = |f: &dyn Fn(usize) -> Vec3| g.iter().map(|i| f(*i as usize)).sum::<Vec3>() / n;
        let flat = mean(&|i| Vec3::new(m.uv[i].x, m.uv[i].y, m.aux[i].y));
        Cut { at: mean(&|i| m.pos[i]), nrm: mean(&|i| if m.nrm[i].dot(first) < 0.0 { -m.nrm[i] } else { m.nrm[i] }).normalize_or(first), uv: Vec2::new(flat.x, flat.y), aux: Vec2::new(m.aux[g[0] as usize].x, flat.z), along: 0.0 }
    }).collect();
    // The ends themselves, not the middle of the last cut.
    let last = m.pos[sorted[sorted.len() - 1] as usize];
    let n = cuts.len();
    if n < 3 { return None }
    cuts[n - 1].at = last;
    let mut long = 0.0;
    for k in 1..n { long += cuts[k].at.distance(cuts[k - 1].at); cuts[k].along = long }
    if long < 1e-4 { return None }
    for c in &mut cuts { c.along /= long }
    Some((cuts, long))
}
/// A slender blade along its real bend, in one to three stretches, or as a kite. Its width comes from its area and its real length:
/// measured straight from foot to tip, a blade that hangs over or curls would come out short and broad.
fn bow(m: &MeshData, corners: &[u32], area: f32, s: &Part, cuts: &[Cut], long: f32) -> Vec<Form> {
    let at = |v: f32| {
        let k = cuts.iter().position(|c| c.along >= v).unwrap_or(cuts.len() - 1).max(1);
        let (a, b) = (cuts[k - 1], cuts[k]);
        let f = ((v - a.along) / (b.along - a.along).max(1e-6)).clamp(0.0, 1.0);
        let way = (b.at - a.at).normalize_or(Vec3::Y);
        let nrm = a.nrm.lerp(b.nrm, f).normalize_or(s.nrm);
        (Cut { at: a.at.lerp(b.at, f), nrm, uv: a.uv.lerp(b.uv, f), aux: a.aux.lerp(b.aux, f), along: v }, way.cross(nrm).normalize_or(basis(way).0))
    };
    // A stalk is a closed tube, and most of its skin looks away: it is never wider than it measures across.
    let (mid, side) = at(0.45);
    let across = corners.iter().map(|i| m.pos[*i as usize] - mid.at).filter(|d| d.length() < long * 0.12).map(|d| d.dot(side).abs()).fold(0.0, f32::max);
    // A band with a point has the area of about three quarters of its length.
    let mut half = area / (long * 0.75) * 0.5;
    if across > 1e-5 { half = half.min(across * 1.1) }
    [&[][..], &[0.5], &[0.33, 0.68]].into_iter().flat_map(|stations| [1.0, WIDEST].into_iter().flat_map(move |wide| {
        let mut v = vec![];
        let mut before: Option<Vec3> = None;
        for (k, w) in std::iter::once((0.0, 0.85)).chain(stations.iter().map(|k| (*k, if *k < 0.6 { 1.1 } else { 0.8 }))) {
            let (c, mut side) = at(k);
            // The two edges must not swap on the way up.
            if before.is_some_and(|b| b.dot(side) < 0.0) { side = -side }
            before = Some(side);
            let u = Vec2::new(s.half_u, 0.0);
            for hand in [-1.0, 1.0] { v.push(Corner { pos: c.at, off: side * hand * half * wide * w, nrm: (c.nrm + side * hand * s.round).normalize_or(c.nrm), uv: c.uv + u * hand, aux: c.aux, grows: 1.0 }) }
        }
        let (tip, foot) = (at(1.0).0, at(0.0).0);
        v.push(Corner { pos: tip.at, off: Vec3::ZERO, nrm: tip.nrm, uv: tip.uv, aux: tip.aux, grows: 1.0 });
        let n = stations.len() as u32;
        let mut idx: Vec<u32> = (0..n).flat_map(|k| [0, 1, 3, 0, 3, 2].map(|i| i + k * 2)).collect();
        idx.extend([n * 2, n * 2 + 1, n * 2 + 2]);
        // With one bend a point at the foot saves a triangle.
        let kite = (n == 1).then(|| {
            let mut v = v.clone();
            (v[0].off, v[0].nrm, v[0].uv) = (Vec3::ZERO, foot.nrm, foot.uv);
            v.remove(1);
            for c in &mut v[1..3] { c.off *= 1.2 }
            Form { v, idx: vec![0, 2, 1, 1, 2, 3] }
        });
        [Some(Form { v, idx }), kite].into_iter().flatten()
    })).collect()
}
/// A leaf with `n` points on each side, where its real outline turns most, and `ribs` points along its middle: a dead leaf is curled like a
/// boat, and without them it would get a lid.
fn leaf(m: &MeshData, corners: &[u32], area: f32, s: &Part, n: usize, ribs: usize) -> Form {
    const CUTS: usize = 24;
    let at = |i: u32| m.pos[i as usize];
    let (a, mid, b) = (s.line[0].0, s.line[1].0, s.line[2].0);
    let axis = b - a;
    let t = |i: u32| (at(i) - a).dot(axis) / axis.length_squared();
    let side = s.line[1].1.normalize_or(Vec3::X);
    let edge = [-1.0f32, 1.0].map(|hand| {
        // The corner furthest out in each short stretch.
        let mut out: Vec<Option<u32>> = vec![None; CUTS];
        for i in corners {
            let k = ((t(*i) * CUTS as f32) as usize).min(CUTS - 1);
            if out[k].is_none_or(|o| (at(*i) - at(o)).dot(side) * hand > 0.0) { out[k] = Some(*i) }
        }
        let line: Vec<u32> = out.into_iter().flatten().filter(|i| (0.02..0.98).contains(&t(*i))).collect();
        // Again and again the point that lies furthest from the outline so far.
        let mut taken: Vec<usize> = vec![];
        while taken.len() < n.min(line.len()) {
            let far = (0..line.len()).filter(|k| !taken.contains(k)).map(|k| {
                let before = taken.iter().rev().find(|j| **j < k).map_or(a, |j| at(line[*j]));
                let after = taken.iter().find(|j| **j > k).map_or(b, |j| at(line[*j]));
                let (d, p) = (after - before, at(line[k]) - before);
                (p.distance(d * (p.dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0)), k)
            }).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1))).unwrap();
            taken.push(far.1);
            taken.sort_unstable();
        }
        taken.into_iter().map(|k| line[k]).collect::<Vec<_>>()
    });
    let c = |p: Vec3, uv: Vec2, aux: Vec2, hand: f32| Corner { pos: mid, off: p - mid, nrm: (s.nrm + side * hand * s.round).normalize_or(s.nrm), uv, aux, grows: 0.5 };
    let mut v = vec![c(a, s.uv[0], s.aux[0], 0.0), c(b, s.uv[2], s.aux[2], 0.0)];
    let hands = [0, 1].map(|h| { let first = v.len() as u32; v.extend(edge[h].iter().map(|i| c(at(*i), m.uv[*i as usize], m.aux[*i as usize], h as f32 * 2.0 - 1.0))); (first, edge[h].len() as u32) });
    let wide = s.line[1].1.length();
    let rib: Vec<(u32, f32)> = (0..ribs).filter_map(|k| {
        let at_t = (k + 1) as f32 / (ribs + 1) as f32;
        let near = |i: &&u32| ((t(**i) - at_t) / 0.08).powi(2) + ((at(**i) - a.lerp(b, t(**i))).dot(side) / wide.max(1e-5)).powi(2);
        let i = *corners.iter().min_by(|x, y| near(x).total_cmp(&near(y)))?;
        v.push(c(at(i), m.uv[i as usize], m.aux[i as usize], 0.0));
        Some((v.len() as u32 - 1, at_t))
    }).collect();
    let [left, right] = [0, 1].map(|h| (0..hands[h].1).map(|k| (hands[h].0 + k, t(edge[h][k as usize]))).collect::<Vec<_>>());
    let mut idx = vec![];
    // Up both sides of a strip at once, always on the side that lies further back.
    let mut strip = |one: &[(u32, f32)], two: &[(u32, f32)]| {
        let (mut l, mut r, mut kl, mut kr) = (0u32, 0u32, 0, 0);
        while l != 1 || r != 1 {
            let (nl, nr) = (one.get(kl).copied().unwrap_or((1, 1.0)), two.get(kr).copied().unwrap_or((1, 1.0)));
            if r == 1 || (l != 1 && nl.1 <= nr.1) {
                if l != r && nl.0 != r { idx.extend([l, r, nl.0]) }
                (l, kl) = (nl.0, kl + 1);
            } else {
                if l != r && nr.0 != l { idx.extend([l, r, nr.0]) }
                (r, kr) = (nr.0, kr + 1);
            }
        }
    };
    if rib.is_empty() { strip(&left, &right) } else { strip(&left, &rib); strip(&rib, &right) }
    // Few corners bridge the gaps between lobes. The leaf shrinks for it, or it would look larger than it is.
    let p = |i: u32| v[i as usize].off;
    let mine: f32 = idx.chunks_exact(3).map(|t| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length() * 0.5).sum();
    let fit = (area / mine.max(1e-9)).sqrt().clamp(0.7, 1.05);
    for c in &mut v { c.off *= fit }
    Form { v, idx }
}
/// A stem with many leaflets, the frond of a fern, in slices from foot to tip: each a triangle to the left and one to the right, with gaps
/// between, as the leaflets have them.
fn frond(m: &MeshData, corners: &[u32], slices: usize) -> Vec<Form> {
    let at = |i: u32| m.pos[i as usize];
    // From the point nearest the plant's middle to the one furthest from that.
    let Some(foot) = corners.iter().map(|i| at(*i)).min_by(|a, b| a.length_squared().total_cmp(&b.length_squared())) else { return vec![] };
    let tip = corners.iter().map(|i| at(*i)).max_by(|a, b| a.distance_squared(foot).total_cmp(&b.distance_squared(foot))).unwrap();
    let along = (tip - foot).normalize_or_zero();
    let len = foot.distance(tip);
    if len < 0.03 { return vec![] }
    let up = corners.iter().map(|i| { let n = m.nrm[*i as usize]; if n.y < 0.0 { -n } else { n } }).sum::<Vec3>().normalize_or(Vec3::Y);
    let side = along.cross(up).normalize_or(basis(along).0);
    let t = |i: u32| (at(i) - foot).dot(along) / len;
    // The bend of the stem: the middle of what lies near.
    let stem = |v: f32| {
        let (mut p, mut w) = (Vec3::ZERO, 1e-6);
        for i in corners { let k = (-((t(*i) - v) / 0.05).powi(2)).exp(); p += at(*i) * k; w += k }
        p / w
    };
    (0..slices).flat_map(|k| {
        let (a, b) = (k as f32 / slices as f32, (k + 1) as f32 / slices as f32);
        let (p, q) = (stem(a), stem(a + (b - a) * 0.8));
        let mid = (p + q) * 0.5;
        [-1.0f32, 1.0].into_iter().filter_map(move |hand| {
            // The leaflet that reaches out furthest here.
            let out = corners.iter().copied().filter(|i| (a..b).contains(&t(*i))).max_by(|i, j| ((at(*i) - mid).dot(side) * hand).total_cmp(&((at(*j) - mid).dot(side) * hand)))?;
            let near = corners.iter().copied().min_by(|i, j| at(*i).distance_squared(mid.lerp(at(out), 0.5)).total_cmp(&at(*j).distance_squared(mid.lerp(at(out), 0.5))))?;
            let n = (up + side * hand * 0.25).normalize();
            let c = |p: Vec3, i: u32| Corner { pos: mid, off: p - mid, nrm: n, uv: m.uv[near as usize], aux: m.aux[i as usize], grows: 0.6 };
            Some(Form { v: vec![c(p, near), c(q, near), c(at(out), out)], idx: vec![0, 1, 2] })
        }).collect::<Vec<_>>()
    }).collect()
}
/// A stalk with many small parts at its top, a seed spike or a flower head: a thin stem and a slim head. `mids` are the middles of the parts.
/// Each comes with its area.
fn spike(m: &MeshData, corners: &[u32], mids: &[(Vec3, f32)]) -> Option<Form> {
    let at = |i: u32| m.pos[i as usize];
    let foot = corners.iter().map(|i| at(*i)).min_by(|a, b| a.y.total_cmp(&b.y))?;
    let mut far: Vec<f32> = mids.iter().map(|p| p.0.distance(foot)).collect();
    far.sort_by(f32::total_cmp);
    // The stem is made of a few parts, the head of all others.
    let from = far[far.len() / 6];
    let head: Vec<u32> = corners.iter().copied().filter(|i| at(*i).distance(foot) >= from).collect();
    let neck = head.iter().map(|i| at(*i)).min_by(|a, b| a.distance_squared(foot).total_cmp(&b.distance_squared(foot)))?;
    let tip = head.iter().map(|i| at(*i)).max_by(|a, b| a.distance_squared(foot).total_cmp(&b.distance_squared(foot)))?;
    let along = (tip - neck).normalize_or_zero();
    if along == Vec3::ZERO { return None }
    let away = |p: Vec3| (p - neck) - along * (p - neck).dot(along);
    let mut off: Vec<f32> = head.iter().map(|i| away(at(*i)).length()).collect();
    off.sort_by(f32::total_cmp);
    // Husks sit loose with air between them, so the head is as wide as they fill, not as far as they reach. Part of a husk looks away.
    let filled = mids.iter().filter(|p| p.0.distance(foot) >= from).map(|p| p.1).sum::<f32>() * 0.7 / neck.distance(tip);
    let wide = off[off.len() * 7 / 10].min(filled).max(4e-4);
    let mid = head.iter().map(|i| at(*i)).sum::<Vec3>() / head.len() as f32;
    let near = |p: Vec3, all: &[u32]| all.iter().copied().min_by(|a, b| at(*a).distance_squared(p).total_cmp(&at(*b).distance_squared(p)));
    let (seed, stalk) = (near(mid, &head)?, near(foot.lerp(neck, 0.5), corners)?);
    // It faces up a little, so that it shows its width from every side a person sees it from.
    let side = along.cross(Vec3::new(0.35, 0.2, 0.9)).normalize_or(Vec3::X);
    let n = side.cross(along).normalize_or(Vec3::Y);
    let c = |p: Vec3, off: Vec3, uv: u32, hand: f32| Corner { pos: p, off, nrm: (n + side * hand * 0.5).normalize(), uv: m.uv[uv as usize], aux: near(p, corners).map_or(Vec2::ZERO, |i| m.aux[i as usize]), grows: 0.6 };
    let thin = side * (wide * 0.3).min(0.0015);
    let v = vec![c(foot, -thin, stalk, -1.0), c(foot, thin, stalk, 1.0), c(mid, Vec3::ZERO, stalk, 0.0), c(neck, Vec3::ZERO, seed, 0.0), c(mid, side * wide, seed, 1.0), c(mid, -side * wide, seed, -1.0), c(tip, Vec3::ZERO, seed, 0.0)];
    Some(Form { v, idx: vec![0, 1, 2, 3, 4, 5, 5, 4, 6] })
}
/// A few leaflets round one point, as clover has them: a triangle through their tips.
fn fan(m: &MeshData, corners: &[u32], wide: f32) -> Option<Form> {
    let at = |i: u32| m.pos[i as usize];
    let c = corners.iter().map(|i| at(*i)).sum::<Vec3>() / corners.len() as f32;
    let up = corners.iter().map(|i| { let n = m.nrm[*i as usize]; if n.y < 0.0 { -n } else { n } }).sum::<Vec3>().normalize_or(Vec3::Y);
    let far = |f: &dyn Fn(Vec3) -> f32| corners.iter().copied().max_by(|a, b| f(at(*a)).total_cmp(&f(at(*b))));
    let a = far(&|p| p.distance_squared(c))?;
    let b = far(&|p| (p - at(a)).length_squared())?;
    let d = far(&|p| (at(b) - at(a)).cross(p - at(a)).length_squared())?;
    let mid = (at(a) + at(b) + at(d)) / 3.0;
    let mean = corners.iter().map(|i| m.uv[*i as usize]).sum::<Vec2>() / corners.len() as f32;
    let spot = corners.iter().map(|i| m.uv[*i as usize]).min_by(|a, b| a.distance_squared(mean).total_cmp(&b.distance_squared(mean)))?;
    let v = [a, b, d].map(|i| Corner { pos: mid, off: (at(i) - mid) * wide, nrm: (up + (at(i) - mid).normalize_or_zero() * 0.25).normalize(), uv: spot, aux: m.aux[i as usize], grows: 0.5 }).to_vec();
    Some(Form { v, idx: vec![0, 1, 2] })
}

/// A look at a plant from one side, on a grid of pixels.
struct Side { right: Vec3, up: Vec3, back: Vec3, from: Vec2, n: (usize, usize), pixel: f32 }
impl Side {
    fn all(m: &MeshData) -> Vec<Side> {
        (0..SIDES * STEEP.len()).map(|i| {
            let (a, y) = (((i % SIDES) as f32 + 0.5 * (i / SIDES) as f32) / SIDES as f32 * std::f32::consts::TAU, STEEP[i / SIDES]);
            let flat = (1.0 - y * y).sqrt();
            Side::new(m, Vec3::new(a.cos() * flat, y, a.sin() * flat))
        }).collect()
    }
    fn new(m: &MeshData, back: Vec3) -> Side {
        let right = Vec3::Y.cross(back).normalize();
        let up = back.cross(right);
        let (lo, hi) = m.pos.iter().map(|p| Vec2::new(p.dot(right), p.dot(up))).fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(p), b.max(p)));
        let pixel = PIXEL.max(((hi - lo).element_product() / CELLS).sqrt()).max((hi - lo).max_element() / CELLS);
        let n = ((hi - lo) / pixel).ceil() + 9.0;
        Side { right, up, back, from: lo - pixel * 4.0, n: (n.x as usize, n.y as usize), pixel }
    }
    fn pixel(&self, p: Vec3) -> Option<usize> {
        let q = (Vec2::new(p.dot(self.right), p.dot(self.up)) - self.from) / self.pixel;
        (q.min_element() >= 0.0 && (q.x as usize) < self.n.0 && (q.y as usize) < self.n.1).then(|| q.y as usize * self.n.0 + q.x as usize)
    }
    /// Calls `f(pixel, how near, weights of the corners)` for each pixel whose middle a triangle covers.
    fn draw(&self, t: [Vec3; 3], mut f: impl FnMut(usize, f32, [f32; 3])) {
        let q = t.map(|p| (Vec2::new(p.dot(self.right), p.dot(self.up)) - self.from) / self.pixel);
        let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
        if area.abs() < 1e-9 { return }
        let (lo, hi) = (q[0].min(q[1]).min(q[2]).max(Vec2::ZERO), q[0].max(q[1]).max(q[2]).min(Vec2::new(self.n.0 as f32, self.n.1 as f32)));
        for y in (lo.y - 0.5).ceil().max(0.0) as usize..(hi.y + 0.5).floor().max(0.0) as usize {
            for x in (lo.x - 0.5).ceil().max(0.0) as usize..(hi.x + 0.5).floor().max(0.0) as usize {
                let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w = [(q[1] - c).perp_dot(q[2] - c) / area, (q[2] - c).perp_dot(q[0] - c) / area];
                let w = [w[0], w[1], 1.0 - w[0] - w[1]];
                if w.iter().all(|w| *w >= 0.0) && x < self.n.0 && y < self.n.1 { f(y * self.n.0 + x, (t[0] * w[0] + t[1] * w[1] + t[2] * w[2]).dot(self.back), w) }
            }
        }
    }
}
/// Overcast light on a leaf that looks this way: what falls on the side one sees, and part of what falls on the other.
fn overcast(n: Vec3, back: Vec3) -> f32 {
    let y = n.normalize_or_zero().y * if n.dot(back) < 0.0 { -1.0 } else { 1.0 };
    0.75 + 0.25 * y
}
/// Colour with sky light of what each pixel sees of a mesh.
fn seen(side: &Side, count: usize, corner: impl Fn(usize) -> [(Vec3, Vec2, f32, Vec3); 3], tex: &PbrTextures) -> Vec<Option<Vec3>> {
    let mut top: Vec<(f32, Option<Vec3>)> = vec![(f32::MIN, None); side.n.0 * side.n.1];
    for t in 0..count {
        let c = corner(t);
        side.draw(c.map(|c| c.0), |i, near, w| if near > top[i].0 {
            let (uv, sky) = (c[0].1 * w[0] + c[1].1 * w[1] + c[2].1 * w[2], c[0].2 * w[0] + c[1].2 * w[1] + c[2].2 * w[2]);
            top[i] = (near, Some(linear(texel(&tex.albedo, uv)) * sky * overcast(c[0].3 * w[0] + c[1].3 * w[1] + c[2].3 * w[2], side.back)));
        });
    }
    top.into_iter().map(|t| t.1).collect()
}
/// For each pixel of the plant 1 where all round it is plant too, up to 3 where it is nearly alone.
fn lonely(n: (usize, usize), real: &[Option<Vec3>]) -> Vec<f32> {
    const ROUND: usize = 12;
    // Sums over all above and to the left, so that any square is four look-ups.
    let mut sum = vec![0u32; (n.0 + 1) * (n.1 + 1)];
    for y in 0..n.1 { for x in 0..n.0 { sum[(y + 1) * (n.0 + 1) + x + 1] = real[y * n.0 + x].is_some() as u32 + sum[y * (n.0 + 1) + x + 1] + sum[(y + 1) * (n.0 + 1) + x] - sum[y * (n.0 + 1) + x] } }
    (0..real.len()).map(|i| {
        let (x, y) = (i % n.0, i / n.0);
        let (a, b, c, d) = (x.saturating_sub(ROUND), y.saturating_sub(ROUND), (x + ROUND + 1).min(n.0), (y + ROUND + 1).min(n.1));
        let at = |x: usize, y: usize| sum[y * (n.0 + 1) + x] as f32;
        let full = (at(c, d) - at(a, d) - at(c, b) + at(a, b)) / ((2 * ROUND + 1) * (2 * ROUND + 1)) as f32;
        1.0 + 2.0 * (1.0 - full * 3.0).max(0.0)
    }).collect()
}
/// What the plant shows within two pixels of an empty one.
fn beside(real: &[Option<Vec3>], n: (usize, usize), i: usize) -> Option<Vec3> {
    let (x, y) = ((i % n.0) as i32, (i / n.0) as i32);
    [(1, 0), (-1, 0), (0, 1), (0, -1), (2, 0), (-2, 0), (0, 2), (0, -2)].into_iter().filter(|(a, b)| x + a >= 0 && y + b >= 0 && x + a < n.0 as i32 && y + b < n.1 as i32).find_map(|(a, b)| real[(y + b) as usize * n.0 + (x + a) as usize])
}
/// Sky light and place of what each side sees of a mesh.
fn spots(sides: &[Side], count: usize, corner: &(dyn Fn(usize) -> [(Vec3, f32); 3] + Sync)) -> Vec<(Vec3, f32)> {
    sides.par_iter().flat_map_iter(|s| {
        let mut top = vec![(f32::MIN, Vec3::ZERO, 0.0f32); s.n.0 * s.n.1];
        for t in 0..count {
            let c = corner(t);
            s.draw(c.map(|c| c.0), |i, near, w| if near > top[i].0 { top[i] = (near, c[0].0 * w[0] + c[1].0 * w[1] + c[2].0 * w[2], c[0].1 * w[0] + c[1].1 * w[1] + c[2].1 * w[2]) });
        }
        top.into_iter().filter(|t| t.0 > f32::MIN).map(|t| (t.1, t.2)).collect::<Vec<_>>()
    }).collect()
}
/// Heights of the sun, as sines, at which shadows are cast.
const SUNS: [f32; 4] = [0.2, 0.4, 0.7, 0.95];
/// `Laws::lost` for a plant alone: its blades get as much sun on average as the real plant does in its own shadow.
fn sun_lost(m: &MeshData, real: &[(Vec3, f32)], ours: &[(Vec3, f32)]) -> (f32, f32) {
    if real.is_empty() || ours.is_empty() { return (0.0, 0.0) }
    let points: Vec<Vec2> = SUNS.par_iter().map(|y| {
        let lit: f32 = (0..3).map(|k| {
            let (a, flat) = (k as f32 / 3.0 * std::f32::consts::TAU + 0.3, (1.0 - y * y).sqrt());
            let sun = Side::new(m, Vec3::new(a.cos() * flat, *y, a.sin() * flat));
            let mut top = vec![f32::MIN; sun.n.0 * sun.n.1];
            for t in m.idx.chunks_exact(3) { sun.draw([0, 1, 2].map(|k| m.pos[t[k] as usize]), |i, near, _| top[i] = top[i].max(near)) }
            // A spot shades itself no more than a pixel's slope can explain.
            real.iter().map(|(p, _)| if sun.pixel(*p).is_some_and(|i| top[i] > p.dot(sun.back) + sun.pixel * 3.0) { PAST } else { 1.0 }).sum::<f32>() / real.len() as f32
        }).sum::<f32>() / 3.0;
        // The power of the sky light that gives the same average.
        let (mut lo, mut hi) = (0.0f32, 8.0f32);
        for _ in 0..24 {
            let e = (lo + hi) * 0.5;
            if ours.iter().map(|(_, sky)| sky.max(1e-3).powf(e)).sum::<f32>() / ours.len() as f32 > lit { lo = e } else { hi = e }
        }
        Vec2::new(-y.ln(), lo.max(1e-3).ln())
    }).collect();
    // A straight line through the logarithms.
    let mean = points.iter().sum::<Vec2>() / points.len() as f32;
    let slope = (points.iter().map(|p| (p.x - mean.x) * (p.y - mean.y)).sum::<f32>() / points.iter().map(|p| (p.x - mean.x).powi(2)).sum::<f32>()).clamp(0.0, 2.0);
    ((mean.y - slope * mean.x).exp(), slope)
}
/// The first pieces are the largest and hide each other least, so the rest must grow less than the rule says. Gives how much faster or
/// slower the pieces should grow, so that far off the plant covers what the real one does. Looks at the plant as it stands there.
fn evenly(b: &Blades, laws: &Laws, sides: &[Side], real: f32) -> f32 {
    const FAR: [f32; 5] = [1.4, 2.0, 2.8, 4.0, 6.0];
    let last = b.rank.last().map_or(0.0, |r| r.x);
    // Half a piece further, as for a plant whose u is in the middle.
    let half = 0.5 * b.rank.iter().map(|r| r.x).find(|x| *x > 0.0).unwrap_or(1.0 - last);
    let error = |faster: f32| FAR.par_iter().map(|far| {
        let at: Vec<Vec3> = (0..b.pos.len()).map(|i| b.pos[i] + b.spread[i] * laws.width((far * laws.full).min(laws.fade.0 * 0.75), b.rank[i].x + half).powf(b.rank[i].w * faster)).collect();
        let shown: usize = sides.iter().step_by(2).map(|s| {
            let mut met = vec![false; s.n.0 * s.n.1];
            for t in b.idx.chunks_exact(3) { s.draw([0, 1, 2].map(|k| at[t[k] as usize]), |i, _, _| met[i] = true) }
            met.iter().filter(|m| **m).count()
        }).sum();
        (shown as f32 / real).max(1e-3).ln()
    }).sum::<f32>();
    if b.pos.is_empty() || real <= 0.0 { return 1.0 }
    let (mut lo, mut hi) = (0.2f32, 1.3f32);
    for _ in 0..8 { let f = (lo + hi) * 0.5; if error(f) < 0.0 { lo = f } else { hi = f } }
    lo
}
fn single(m: &MeshData, p: &SingleParams, laws: &Laws, tex: &PbrTextures, place: &(dyn Fn(Vec2) -> Vec2 + Sync), swings: f32) -> PlantBlades {
    if m.idx.is_empty() || !m.pos.iter().all(|p| p.is_finite()) {
        return PlantBlades { levels: vec![(0.0, Blades::default())], pieces: 0, tint: Vec3::ONE, laws: *laws, seam: Seam::default(), good: false };
    }
    let sides = Side::all(m);
    let real: Vec<Vec<Option<Vec3>>> = sides.par_iter().map(|s| seen(s, m.idx.len() / 3, |t| [0, 1, 2].map(|k| { let i = m.idx[t * 3 + k] as usize; (m.pos[i], place(m.uv[i]), m.aux[i].y, m.nrm[i]) }), tex)).collect();
    let met: Vec<Vec3> = real.iter().flatten().flatten().copied().collect();
    let mean = met.iter().sum::<Vec3>() / met.len().max(1) as f32;
    // The same without the sky's share.
    let bare: Vec3 = sides.iter().map(|s| seen(s, m.idx.len() / 3, |t| [0, 1, 2].map(|k| { let i = m.idx[t * 3 + k] as usize; (m.pos[i], place(m.uv[i]), 1.0, s.back * 1e3 + Vec3::Y) }), tex).into_iter().flatten().sum::<Vec3>()).sum::<Vec3>() / 0.75;
    // How much a pixel matters: more where the colour is not the plant's usual one.
    let odd = |c: Vec3| 1.0 + 2.5 * ((c - mean).length() / (mean.length() * 1.5).max(1e-3) - 0.4).clamp(0.0, 1.0);

    let (all, owner) = parts(m);
    // Corners and area of each piece.
    let mut own = vec![(vec![], 0.0f32); all.len()];
    for (t, piece) in m.idx.chunks_exact(3).zip(&owner).filter(|t| *t.1 != u32::MAX) {
        let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
        let o = &mut own[*piece as usize];
        o.0.extend_from_slice(t);
        o.1 += (b - a).cross(c - a).length() * 0.5;
    }
    for o in &mut own { o.0.sort_unstable(); o.0.dedup() }
    let paint = |f: &Form| { let uv = f.v.iter().map(|c| c.uv).sum::<Vec2>() / f.v.len() as f32; linear(texel(&tex.albedo, place(uv))) * f.v.iter().map(|c| c.aux.y).sum::<f32>() / f.v.len() as f32 * 0.8 };
    let mut choices: Vec<Choice> = all.iter().enumerate().flat_map(|(piece, s)| {
        let (corners, area) = &own[piece];
        let along = spine(m, corners);
        // A blade has little area for its length, however it curls.
        let slender = along.as_ref().filter(|a| a.1 > 0.03 && *area < 0.12 * a.1 * a.1);
        let ways = if let Some((cuts, long)) = slender { bow(m, corners, *area, s, cuts, *long) }
            else if s.rim.is_some() { [(2, 0), (3, 1), (4, 0), (4, 1), (6, 2)].iter().map(|(n, ribs)| leaf(m, corners, *area, s, *n, *ribs)).collect() }
            else { forms(s) };
        ways.into_iter().filter(|f| !f.idx.is_empty()).map(move |form| (piece, form))
    }).map(|(piece, form)| Choice { piece, color: paint(&form), form }).collect();
    // Stems with many leaflets.
    let mut strands = std::collections::BTreeMap::<i32, (Vec<u32>, std::collections::BTreeSet<u32>, Vec<u32>, std::collections::BTreeSet<u32>)>::new();
    for (t, piece) in m.idx.chunks_exact(3).zip(&owner).filter(|t| *t.1 != u32::MAX) {
        let s = strands.entry(m.aux[t[0] as usize].x.floor() as i32).or_default();
        s.0.extend(t);
        s.3.insert(*piece);
        if all[*piece as usize].broad { s.1.insert(*piece); s.2.extend(t); }
    }
    // Leaflets of one leaf touch in the middle. Husks along a stem do not.
    let close = |leaflets: &std::collections::BTreeSet<u32>| {
        let mids: Vec<Vec3> = leaflets.iter().map(|i| all[*i as usize].line[1].0).collect();
        let long = leaflets.iter().map(|i| { let l = &all[*i as usize].line; l[0].0.distance(l[2].0) }).sum::<f32>() / mids.len() as f32;
        let mid = mids.iter().sum::<Vec3>() / mids.len() as f32;
        mids.iter().all(|p| p.distance(mid) < long)
    };
    let leafy: usize = strands.values().filter(|s| s.3.len() >= 14).map(|s| s.0.len()).sum();
    // Seed spikes have many small parts too, but a tuft is mostly blades.
    // One large flower head on a small clover is no frond either: on a fern most stems have leaflets.
    let fronds = leafy * 2 > m.idx.len() && strands.values().filter(|s| s.3.len() >= 14).count() * 3 > strands.len();
    // From one leaflet of a frond to the next.
    let gap = if fronds {
        let many: Vec<f32> = strands.values().filter(|s| s.3.len() >= 14).map(|s| { let far = |p: Vec3| s.0.iter().map(|i| m.pos[*i as usize]).max_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p))).unwrap(); let a = far(Vec3::ZERO); a.distance(far(a)) / s.3.len() as f32 * 2.0 }).collect();
        many.iter().sum::<f32>() / many.len().max(1) as f32
    } else { 0.0 };
    // The tangle below comes first, seed stalks last, unless they carry a flower. Far off nobody sees them.
    let mut stalks = std::collections::BTreeSet::new();
    for (k, (mut corners, leaflets, mut leaves, pieces)) in strands.into_values().enumerate() {
        for c in [&mut corners, &mut leaves] { c.sort_unstable(); c.dedup() }
        let mut add = |piece: usize, form: Form| choices.push(Choice { piece, color: paint(&form), form });
        // No piece has a number above those of the parts, a hundred to a strand.
        let first = all.len() + k * 100;
        if pieces.len() >= 14 && !fronds {
            let mids: Vec<(Vec3, f32)> = pieces.iter().map(|i| (all[*i as usize].line[1].0, own[*i as usize].1)).collect();
            stalks.extend(pieces.iter().map(|i| *i as usize).chain([first]));
            spike(m, &corners, &mids).into_iter().for_each(|f| add(first, f));
            continue;
        }
        match if pieces.len() >= 14 { 14 } else { leaflets.len() } {
            // Fine slices and wide ones. What one fills, the other gains nothing by.
            14.. => [9, 6, 4].iter().flat_map(|slices| frond(m, &corners, *slices)).enumerate().for_each(|(i, f)| add(first + i, f)),
            3..=5 if close(&leaflets) => [1.0, 1.25].iter().filter_map(|wide| fan(m, &leaves, *wide)).for_each(|f| add(first, f)),
            _ => {}
        }
    }
    // What stands out alone makes the outline: a stalk above the tuft, a blade that hangs to the side.
    let alone: Vec<f32> = sides.par_iter().zip(&real).map(|(s, real)| lonely(s.n, real)).collect::<Vec<_>>().concat();
    // Which pixels each would cover, and how much each is worth: the plant's own, if about the right colour. Beyond the outline it costs.
    let covers: Vec<Vec<(u32, f32)>> = choices.par_iter().map(|c| {
        let mut out = vec![];
        let mut first = 0u32;
        for (s, real) in sides.iter().zip(&real) {
            for t in c.form.idx.chunks_exact(3) {
                s.draw([0, 1, 2].map(|k| { let v = &c.form.v[t[k] as usize]; v.pos + v.off }), |i, _, _| out.push((first + i as u32, match real[i] {
                    Some(r) => odd(r) * (1.0 - ((r - c.color).length() / (mean.length() * 2.0).max(1e-3)).min(0.9)),
                    // A few millimetres beside the real blade is as good to the eye, and lets few triangles follow a bend.
                    None => match beside(real, s.n, i) {
                        Some(r) => 0.4 * odd(r) * (1.0 - ((r - c.color).length() / (mean.length() * 2.0).max(1e-3)).min(0.9)),
                        None => -1.6,
                    },
                })));
            }
            first += real.len() as u32;
        }
        out
    }).collect();
    let mut open = vec![true; real.iter().map(|r| r.len()).sum()];
    let mut free = vec![true; choices.len()];
    let most = p.triangles * if fronds { p.fronds } else { 1.0 };
    let (mut order, mut used, mut late) = (vec![], 0usize, false);
    loop {
        // The first pieces are all that is left far off, and there only the body of the plant shows. The later ones draw its outline.
        let outline = used as f32 > most * BODY;
        // Ties go to the first, so the same plant always gives the same blades.
        let best = (0..choices.len()).into_par_iter()
            .filter(|c| late || used as f32 > most * STALKS || !stalks.contains(&choices[*c].piece) || odd(choices[*c].color) > 1.8)
            .filter(|c| free[*c] && used + choices[*c].form.idx.len() / 3 <= most as usize).map(|c| {
            let gain: f32 = covers[c].iter().map(|(i, w)| if !open[*i as usize] { 0.0 } else if outline && *w > 0.0 { *w * alone[*i as usize] } else { *w }).sum();
            // What stays far off gives the plant its colour there. A flower may differ.
            let off = (choices[c].color - mean).length() / mean.length().max(1e-3);
            // Slender blades are no flowers.
            let flower = odd(choices[c].color) > 1.8 && choices[c].form.v[0].grows != 1.0;
            let fits = if outline || flower || gain < 0.0 { 1.0 } else { 1.0 / (1.0 + 3.0 * off) };
            (gain * fits / (choices[c].form.idx.len() / 3) as f32, c)
        }).max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)));
        let Some((_, c)) = best.filter(|b| b.0 > 0.0) else {
            // A plant of few leaves is done early. Then its stalks may come.
            if late { break }
            late = true;
            continue;
        };
        for (i, _) in &covers[c] { open[*i as usize] = false }
        for (k, f) in free.iter_mut().enumerate() { if choices[k].piece == choices[c].piece { *f = false } }
        used += choices[c].form.idx.len() / 3;
        order.push(c);
    }
    // The cheapest way to draw a piece came first. What is left over makes shapes finer, where that helps most for each triangle.
    let worth: Vec<f32> = covers.iter().map(|c| c.iter().map(|c| c.1).sum()).collect();
    let last = (order.len() as f32 * LAST.powf(-laws.fall)).ceil() as usize;
    loop {
        let size = |c: usize| choices[c].form.idx.len() / 3;
        let best = order.iter().enumerate().skip(last).flat_map(|(i, now)| (0..choices.len()).filter(|c| choices[*c].piece == choices[*now].piece && size(*c) > size(*now) && used + size(*c) - size(*now) <= most as usize).map(move |c| (i, *now, c)))
            .map(|(i, now, c)| ((worth[c] - worth[now]) / (size(c) - size(now)) as f32, i, c)).max_by(|a, b| a.0.total_cmp(&b.0).then((b.1, b.2).cmp(&(a.1, a.2))));
        let Some((gain, i, c)) = best else { break };
        if gain <= 0.0 { break }
        used += size(c) - size(order[i]);
        order[i] = c;
    }
    let n = order.len();
    // Large leaves show longer than thin blades, so they may stay longer, and need not grow so soon.
    let wide = {
        let (mut sum, mut all_of) = (0.0, 1e-9);
        for c in &order {
            let f = &choices[*c].form;
            let p = |i: u32| f.v[i as usize].pos + f.v[i as usize].off;
            let area: f32 = f.idx.chunks_exact(3).map(|t| (p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).length() * 0.5).sum();
            let long = f.v.iter().map(|a| f.v.iter().map(|b| (a.pos + a.off).distance(b.pos + b.off)).fold(0.0, f32::max)).fold(1e-4, f32::max);
            sum += area * area / long;
            all_of += area;
        }
        sum / all_of
    };
    let mut laws = *laws;
    if fronds { laws.near = laws.near.max(gap * SHARP) }
    let longer = (wide / 0.005).sqrt().clamp(1.0, 2.5);
    laws.full = (laws.full * longer).max(laws.near);
    laws.crowd = laws.full;
    // Large leaves stand longer already, and few of them still look like leaves.
    let leafy = smoothstep(1.0, 1.25, longer);
    (laws.fall, laws.thin) = (lerp(THIN.0, LEAFY.0, leafy), lerp(THIN.1, LEAFY.1, leafy));
    // The thin blades that stay longest carry the mean of the plant: far off, chance would choose its colour otherwise.
    let plain = {
        // One spot has no size on the screen, so a card reads it from the sharpest picture, while the bake looks at a softer one. Both must
        // fit, with the light they let through.
        let step = 1.0 / tex.albedo.size as f32;
        let round = |uv: Vec2| (0..9).map(|k| {
            let at = place(uv) + Vec2::new((k % 3) as f32 - 1.0, (k / 3) as f32 - 1.0) * step;
            let sharp = |t: &Tex| { let n = t.size as usize; let o = ((at.y * n as f32) as usize).min(n - 1) * n + ((at.x * n as f32) as usize).min(n - 1); std::array::from_fn(|c| t.mips[0][o * 4 + c]) };
            let light = |t: [u8; 4]| t[3] as f32 / 255.0;
            [linear(sharp(&tex.albedo)).extend(light(sharp(&tex.orm))), linear(texel(&tex.albedo, at)).extend(light(texel(&tex.orm, at)))]
        }).fold([Vec4::ZERO; 2], |a, b| [a[0] + b[0] / 9.0, a[1] + b[1] / 9.0]);
        let every: Vec<(u32, [Vec4; 2])> = own.iter().flat_map(|o| o.0.iter()).map(|i| (*i, round(m.uv[*i as usize]))).collect();
        let through = every.iter().map(|e| e.1[1].w).sum::<f32>() / every.len().max(1) as f32;
        let bare = bare / met.len().max(1) as f32;
        let wish = bare.extend(through * bare.length());
        let off = |e: &(u32, [Vec4; 2])| e.1.iter().map(|c| Vec4::new(c.x, c.y, c.z, c.w * bare.length()).distance_squared(wish)).sum::<f32>();
        let uv = every.iter().min_by(|a, b| off(a).total_cmp(&off(b)).then(a.0.cmp(&b.0))).map_or(Vec2::ZERO, |i| m.uv[i.0 as usize]);
        (uv, mean.element_sum() / bare.element_sum().max(1e-4) / 0.75)
    };
    let build = |order: &[usize], count: usize, faster: f32, (wider, larger): (f32, f32)| {
        let mut b = Blades::default();
        for (i, c) in order[..count].iter().enumerate() {
            let f = &choices[*c].form;
            let first = b.pos.len() as u32;
            for v in &f.v {
                b.pos.push(v.pos);
                b.spread.push(if v.grows == 1.0 { v.off * wider } else { v.off * larger });
                b.nrm.push(v.nrm);
                let usual = if v.grows == 1.0 { smoothstep(0.4, 0.2, i as f32 / n as f32) } else { 0.0 };
                // One picture spot or the other: between the two lie other leaves.
                b.uv.push(place(if usual > 0.5 { plain.0 } else { v.uv }));
                b.aux.push(Vec2::new(v.aux.x, lerp(v.aux.y, plain.1, usual)));
                b.root.push(Vec2::ZERO);
                b.rank.push(Vec4::new(i as f32 / n as f32, 0.0, swings, v.grows * faster));
            }
            b.idx.extend(f.idx.iter().map(|i| first + i));
        }
        b.face_normals();
        b
    };
    let count = |v: &[Option<Vec3>]| v.iter().flatten().count().max(1) as f32;
    let look = |b: &Blades| sides.par_iter().map(|s| seen(s, b.tris(), |t| [0, 1, 2].map(|k| { let i = b.idx[t * 3 + k] as usize; (b.pos[i] + b.spread[i], b.uv[i], b.aux[i].y, b.nrm[i]) }), tex)).collect::<Vec<_>>();
    // Few blades may be a little wider for those that are missing, and leaves of few corners as large as makes up for the rest.
    let area: f32 = look(&build(&order, n, 1.0, (1.0, 1.0))).iter().zip(&real).map(|(a, b)| count(a) / count(b)).sum::<f32>() / sides.len() as f32;
    let miss = 1.0 / area.max(1e-3);
    let (wider, larger) = (miss.clamp(1.0, 1.15), miss.clamp(0.7, 1.4).sqrt());
    let average = |v: &[Vec<Option<Vec3>>]| v.iter().flatten().flatten().sum::<Vec3>() / v.iter().flatten().flatten().count().max(1) as f32;
    let ways = (wider, larger);
    let first = build(&order, n, 1.0, ways);
    let b = &first;
    let ours = look(b);
    let ratio: Vec<f32> = ours.iter().zip(&real).map(|(a, b)| count(a) / count(b)).collect();
    let both = ours.iter().flatten().zip(real.iter().flatten()).filter(|(a, b)| a.is_some() && b.is_some()).count() as f32;
    let seam = Seam {
        area: ratio.iter().sum::<f32>() / ratio.len() as f32,
        worst_area: ratio.iter().copied().max_by(|a, b| a.max(1.0 / a).total_cmp(&b.max(1.0 / b))).unwrap_or(1.0),
        least_area: ratio.iter().copied().fold(f32::MAX, f32::min),
        filled: both / met.len().max(1) as f32,
        plant: average(&real),
        blades: average(&ours),
    };
    let faster = evenly(b, &laws, &sides, real.iter().step_by(2).map(|r| r.iter().flatten().count() as f32).sum());
    let mut levels = vec![(0.0, build(&order, n, faster, ways))];
    let mut from = laws.crowd + SLACK;
    while from < p.fade.1 {
        // With any u, a piece may still stand while i / n is below the share.
        let count = ((n as f32 * laws.share(from - SLACK)).ceil() as usize).min(n);
        let level = build(&order, count, faster, ways);
        if levels.last().is_some_and(|l: &(f32, Blades)| level.tris() < l.1.tris()) { levels.push((from, level)) }
        from *= 1.12;
    }
    let place_of = |side: &MeshData, t: usize| [0, 1, 2].map(|k| { let i = side.idx[t * 3 + k] as usize; (side.pos[i], side.aux[i].y) });
    let lost = sun_lost(m, &spots(&sides, m.idx.len() / 3, &|t| place_of(m, t)), &spots(&sides, b.tris(), &|t| [0, 1, 2].map(|k| { let i = b.idx[t * 3 + k] as usize; (b.pos[i] + b.spread[i], b.aux[i].y) })));
    let tint = (seam.plant / seam.blades.max(Vec3::splat(1e-3))).clamp(Vec3::splat(0.6), Vec3::splat(1.6));
    PlantBlades { levels, pieces: n as u32, tint: if n == 0 { Vec3::ONE } else { tint }, seam, laws: Laws { lost, ..laws }, good: n > 0 }
}
/// Bakes blades for every variant of these plants. Give the plants you have baked already.
pub fn singles(p: &SingleParams, covers: &[Arc<CoverAsset>]) -> Singles {
    let t0 = Clock::start();
    let p = &p.checked();
    let laws = Laws { near: p.near, crowd: p.full, fall: THIN.0, full: p.full, thin: THIN.1, spare: (1.0, 0.0), fade: p.fade, lost: (0.6, 0.8) };
    let (tex, side) = sheet(covers, p.texture_size);
    let kinds = covers.iter().enumerate().map(|(l, c)| {
        let place = |uv: Vec2| (Vec2::new((l % side) as f32, (l / side) as f32) + uv) / side as f32;
        let mut kind: Vec<PlantBlades> = c.variants.par_iter().map(|v| single(&v[1], p, &laws, &tex, &place, c.params.species.give().1)).collect();
        // All variants or none: side by side, one would see which are real.
        if kind.iter().any(|v| v.pieces > 0 && v.seam.least_area < p.least) { for v in &mut kind { v.good = false } }
        kind
    }).collect();
    Singles { params: p.clone(), tex, kinds, ms: t0.ms() }
}
