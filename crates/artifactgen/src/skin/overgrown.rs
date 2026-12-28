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
    /// Most plants of each kind.
    pub most: u32,
}
impl Default for Overgrown {
    fn default() -> Self {
        Overgrown { amount: 0.0, seed: 1, most: 6000 }
    }
}
/// The bare cliff: its final triangles in metres, Y up, and its maps before they are packed. Bake it without moss of its own.
pub struct Host<'a> {
    pub mesh: &'a MeshData,
    pub tex: PbrTextures,
    /// Red says where roots find a crack, as in `Sheet::mask`. None: only the shape counts.
    pub mask: Option<&'a Tex>,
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
struct Bit {
    nodes: [u32; 3],
    /// The triangle of the host it is part of, and where its corners lie on that.
    of: u32,
    at: [Vec3; 3],
}
/// The field over a host mesh: samples no more than `SPACING` apart, joined along the surface and never through it.
pub struct GrowthField {
    pub points: Vec<Vec3>,
    pub normals: Vec<Vec3>,
    pub places: Vec<Habitat>,
    bits: Vec<Bit>,
    bvh: Bvh,
}
/// Metres between samples, at the most.
const SPACING: f32 = 0.09;
/// Samples it may take. A larger host gets them further apart.
const MOST: usize = 600_000;

/// A mesh that every plant of a kind shares.
pub struct Kind {
    pub name: &'static str,
    /// `variants[i][level]`, finest first.
    pub variants: Vec<Vec<MeshData>>,
    /// Up to how many metres each level shows, for a plant of scale 1. After the last one the plant is gone, and the moss in the maps
    /// carries on. Fade over about a seventh of the distance.
    pub ends: Vec<f32>,
    /// Two light meshes for each variant that cast the shadow in place of the levels: one up to the second of `ends`, one beyond. Empty:
    /// every level casts its own.
    pub shadows: Vec<[MeshData; 2]>,
    /// Maps of the last level, where it has its own. Cut them out by alpha at one half, draw front faces only, and dim
    /// sky light by red and by `aux.y`. Let this level cast no shadow: it is too small to see and costs more than the tuft.
    pub light: Option<PbrTextures>,
    pub tex: PbrTextures,
    /// Share of light that comes through a leaf.
    pub transmission: f32,
    /// True for pictures cut out by alpha: draw them with an alpha cut at one half.
    pub cutout: bool,
}
/// One plant: which mesh, and where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub kind: u32,
    pub variant: u32,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: f32,
    /// A box round it, in the space of the host.
    pub low: Vec3,
    pub high: Vec3,
    /// The host triangle that holds it.
    pub on: u32,
}
pub struct Grown {
    pub tex: PbrTextures,
    /// Red: moss, 0..1. Green: how wet the stone is. None where nothing was asked for.
    pub moss: Option<Tex>,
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
        let (points, normals, bits) = split(mesh);
        let bvh = Bvh::new(&mesh.pos, &mesh.idx);
        let mut f = GrowthField { places: vec![Habitat::default(); points.len()], points, normals, bits, bvh };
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
/// Cuts a mesh until no edge is longer than the spacing. Corners in one place share a point, unless the faces there look apart.
fn split(mesh: &MeshData) -> (Vec<Vec3>, Vec<Vec3>, Vec<Bit>) {
    let mut ids: HashMap<[i32; 3], u32> = HashMap::new();
    let weld: Vec<u32> = mesh.pos.iter().map(|p| { let n = ids.len() as u32; *ids.entry((*p * 20_000.0).round().as_ivec3().to_array()).or_insert(n) }).collect();
    let tris: Vec<[usize; 3]> = mesh.idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| t[k] as usize)).collect();
    let face = |t: &[usize; 3]| (mesh.pos[t[1]] - mesh.pos[t[0]]).cross(mesh.pos[t[2]] - mesh.pos[t[0]]);
    let mut round: Vec<Vec<u32>> = vec![vec![]; ids.len()];
    for (i, t) in tris.iter().enumerate() { for v in t { round[weld[*v] as usize].push(i as u32) } }
    let (mut points, mut normals, mut bits) = (vec![], vec![], vec![]);
    let mut nodes: HashMap<(u32, [i32; 3]), u32> = HashMap::new();
    for (i, t) in tris.iter().enumerate() {
        let f = face(t);
        if f.length_squared() < 1e-16 { continue }
        let one = f.normalize();
        let own = t.map(|v| {
            let w = weld[v];
            let m = round[w as usize].iter().map(|j| face(&tris[*j as usize])).filter(|g| g.normalize_or_zero().dot(one) > 0.2).sum::<Vec3>().normalize_or(one);
            *nodes.entry((w, (m * 500.0).round().as_ivec3().to_array())).or_insert_with(|| { points.push(mesh.pos[v]); normals.push(m); points.len() as u32 - 1 })
        });
        bits.push(Bit { nodes: own, of: i as u32, at: [Vec3::X, Vec3::Y, Vec3::Z] });
    }
    let whole: f32 = tris.iter().map(|t| face(t).length() * 0.5).sum();
    let far = SPACING.max((whole / MOST as f32).sqrt() * 1.6);
    loop {
        let mut mid: HashMap<(u32, u32), u32> = HashMap::new();
        let mut out = Vec::with_capacity(bits.len());
        for b in bits {
            // The longest side is cut first, and both triangles at a side cut it in the same place.
            let side = |k: usize| points[b.nodes[k] as usize].distance(points[b.nodes[(k + 1) % 3] as usize]);
            let k = (0..3).max_by(|i, j| side(*i).total_cmp(&side(*j))).unwrap();
            if side(k) <= far { out.push(b); continue }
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
        if mid.is_empty() { break }
    }
    (points, normals, bits)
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
/// Grows moss into the maps of `host` and finds the places of its plants.
pub fn overgrow(host: Host, p: &Overgrown) -> Grown {
    let amount = if p.amount > 0.0 { p.amount.min(1.0) } else { 0.0 };
    if amount == 0.0 || host.mesh.idx.is_empty() {
        return Grown { tex: host.tex, moss: None, kinds: vec![], stands: vec![], field: None };
    }
    let field = GrowthField::new(host.mesh, host.mask, p.seed);
    let kinds = kinds(p.seed);
    let stands = settle(&field, host.mesh, &kinds, amount, p);
    let (tex, cover) = paint(&field, &host, &stands, amount, p.seed);
    Grown { tex, moss: Some(cover), kinds, stands, field: Some(field) }
}
/// Which small triangle each pixel lies on. The first one wins.
fn raster(f: &GrowthField, mesh: &MeshData, w: usize, h: usize) -> Vec<u32> {
    let mut own = vec![u32::MAX; w * h];
    let size = Vec2::new(w as f32, h as f32);
    for (i, b) in f.bits.iter().enumerate() {
        let t = b.at.map(|a| f.uv(mesh, b, a) * size - 0.5);
        let (lo, hi) = (t[0].min(t[1]).min(t[2]).ceil().max(Vec2::ZERO), t[0].max(t[1]).max(t[2]).floor().min(size - 1.0));
        for y in lo.y as i64..=hi.y as i64 { for x in lo.x as i64..=hi.x as i64 {
            let o = y as usize * w + x as usize;
            if own[o] == u32::MAX && weights(t, Vec2::new(x as f32, y as f32)).is_some_and(|w| w.min_element() >= -1e-4) { own[o] = i as u32 }
        } }
    }
    own
}
fn weights(t: [Vec2; 3], p: Vec2) -> Option<Vec3> {
    let d = (t[1] - t[0]).perp_dot(t[2] - t[0]);
    if d.abs() < 1e-9 { return None }
    let (a, b) = ((t[1] - p).perp_dot(t[2] - p) / d, (t[2] - p).perp_dot(t[0] - p) / d);
    Some(Vec3::new(a, b, 1.0 - a - b))
}
fn paint(f: &GrowthField, host: &Host, stands: &[Stand], amount: f32, seed: u32) -> (PbrTextures, Tex) {
    let tex = &host.tex;
    assert!([&tex.albedo, &tex.normal, &tex.orm].iter().all(|t| t.format == TexFormat::Rgba8 && t.size == tex.albedo.size && t.height == tex.albedo.height), "grow over the maps before they are packed");
    let (w, h) = (tex.albedo.size as usize, tex.albedo.height as usize);
    let own = raster(f, host.mesh, w, h);
    let size = Vec2::new(w as f32, h as f32);
    let spot = |o: usize| -> Option<(Vec3, Habitat)> {
        let b = f.bits.get(own[o] as usize)?;
        let k = weights(b.at.map(|a| f.uv(host.mesh, b, a) * size - 0.5), Vec2::new((o % w) as f32, (o / w) as f32))?;
        let q = b.nodes.map(|i| f.points[i as usize]);
        Some((q[0] * k.x + q[1] * k.y + q[2] * k.z, f.place(b, k)))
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
    let grown: Vec<([f32; 4], Vec3)> = (0..w * h).into_par_iter().map(|o| {
        let Some((q, l)) = spot(o) else { return ([0.0; 4], Vec3::ZERO) };
        let (inner, [big, small]) = mat(&l, q, amount, seed);
        let inner = inner.max(pad(q));
        let m = inner.max(big).max(small);
        // Water finds the same ways down for years, so what it wets are streaks.
        let streak = fbm(q * Vec3::new(5.0, 0.55, 5.0), 4, 0.65, seed ^ 0x314);
        let wet = smoothstep(0.16, 0.52, l.damp + 0.55 * streak * smoothstep(0.05, 0.25, l.damp));
        if m <= 0.0 { return ([0.0, 0.0, wet, 0.0], Vec3::ZERO) }
        let swell = 0.5 + 0.5 * fbm(q * 9.0, 3, 0.7, seed ^ 0x311);
        let shoot = fbm(q * 160.0, 2, 0.5, seed ^ 0x312);
        let tone = 0.5 + 0.5 * fbm(q * 4.0, 4, 0.6, seed ^ 0x313);
        // A small cushion is a low one.
        let high = (inner * (0.006 + 0.022 * swell)).max(big * 0.13 * LOOSE[0]).max(small * 0.10 * LOOSE[1]) + m * 0.0022 * shoot;
        ([m, high, wet, tone],
            // The same green as moss on rocks and walls. A tip is young growth.
            crate::moss::pigment(&solid, q, 0.5 + 0.5 * solid.noise(q, 0.02, 213), lerp(0.60, 0.42, inner) + 0.75 * shoot, m, smoothstep(0.4, 0.9, l.crack)))
    }).collect();
    let (mut al, mut no, mut or, mut co) = (tex.albedo.mips[0].clone(), tex.normal.mips[0].clone(), tex.orm.mips[0].clone(), vec![0u8; w * h * 4]);
    al.par_chunks_mut(4).zip(no.par_chunks_mut(4)).zip(or.par_chunks_mut(4)).zip(co.par_chunks_mut(4)).enumerate().for_each(|(o, (((al, no), or), co))| {
        let ([m, _, wet, tone], green) = grown[o];
        co.copy_from_slice(&[to_u8(m), to_u8(wet), 0, 255]);
        let Some(b) = f.bits.get(own[o] as usize) else { return };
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
            let at = |i: usize, j: usize| grown[j * w + i].0[1];
            let slope = Vec2::new((at((x + 1).min(w - 1), y) - at(x.max(1) - 1, y)) * 0.5 / du.length().max(1e-5), (at(x, (y + 1).min(h - 1)) - at(x, y.max(1) - 1)) * 0.5 / dv.length().max(1e-5));
            let n = Vec3::new(no[0] as f32, no[1] as f32, no[2] as f32) / 127.5 - 1.0;
            // A cushion hides the grain below it. Rows run down the picture, green points up it.
            let s = Vec2::new(n.x, n.y) / n.z.max(0.1) * (1.0 - 0.6 * m) + Vec2::new(-slope.x, slope.y).clamp(Vec2::splat(-1.6), Vec2::splat(1.6));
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
fn kinds(seed: u32) -> Vec<Kind> {
    let plant = |name, species, variants, height, dryness| {
        let c = generate_cover(&CoverParams { species, seed, variants, height, dryness, ..Default::default() });
        let shadows = c.variants.par_iter().map(|v| [v[3].clone(), tuft::thin(&v[3], 2500)]).collect();
        Kind { name, variants: c.variants.into_iter().map(Vec::from).collect(), ends: vec![0.8, 1.8, 5.0, 60.0], shadows, light: None, tex: c.tex, transmission: c.transmission, cutout: false }
    };
    // Moss: every leaf that shows for a face close by, and from a step back a small relief with a picture of the leaves. Beyond that the
    // moss in the maps is enough.
    let moss = |name, species, from: usize| {
        let k: Kind = plant(name, species, 4, 1.0, 0.15);
        let (small, tex) = tuft::light(&k.variants.iter().map(|v| &v[0]).collect::<Vec<_>>(), &k.tex);
        let variants = k.variants.par_iter().zip(small).map(|(v, s)| vec![tuft::thin(&v[from], 4500), s]).collect();
        Kind { variants, ends: vec![1.3, 8.5], shadows: vec![], light: Some(tex), tex: smaller(k.tex, 512), ..k }
    };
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
    let mut fern = plant("fern", Species::Fern, GREEN, 1.0, 0.10);
    let old = plant("old fern", Species::Fern, OLD, 1.0, 0.65);
    fern.variants.extend(old.variants);
    fern.shadows.extend(old.shadows);
    fern.tex = smaller(fern.tex, 1024);
    vec![moss("star moss", Species::StarMoss, 0), moss("feather moss", Species::FeatherMoss, 1), fern, Kind { name: "beard moss", variants: meshes, ends: vec![60.0], shadows: vec![], light: None, tex, transmission: 0.3, cutout: true }]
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
fn settle(f: &GrowthField, mesh: &MeshData, kinds: &[Kind], amount: f32, p: &Overgrown) -> Vec<Stand> {
    /// Places tried on each square metre.
    const TRIES: f32 = 700.0;
    struct Try { first: f32, id: u32, stand: Stand }
    let boxes: Vec<Vec<(Vec3, Vec3)>> = kinds.iter().map(|k| k.variants.iter().map(|v| v[0].bounds()).collect()).collect();
    let flat = |v: Vec3| Vec3::new(v.x, 0.0, v.z);
    let free = |o: Vec3, d: Vec3, far: f32| f.bvh.hit(o, d, far).is_none();
    let foot = f.points.iter().map(|p| p.y).fold(f32::MAX, f32::min);
    let solid = Space::solid(p.seed, 0.001);
    let found: Vec<Try> = f.bits.par_iter().enumerate().flat_map_iter(|(i, b)| {
        // Its own dice, so the order of work changes nothing.
        let mut r = Rng::new(((p.seed as u64) << 32) ^ i as u64 ^ 0x0b5e);
        let q = b.nodes.map(|k| f.points[k as usize]);
        let area = (q[1] - q[0]).cross(q[2] - q[0]).length() * 0.5;
        let want = area * TRIES;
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
            let mut add = |kind: u32, variant: u32, pos: Vec3, rot: Quat, scale: f32, first: f32, on: u32| {
                let (lo, hi) = boxes[kind as usize][variant as usize];
                let (mut low, mut high) = (Vec3::MAX, Vec3::MIN);
                for c in 0..8 { let v = pos + rot * (Vec3::new(if c & 1 == 0 { lo.x } else { hi.x }, if c & 2 == 0 { lo.y } else { hi.y }, if c & 4 == 0 { lo.z } else { hi.z }) * scale); low = low.min(v); high = high.max(v) }
                out.push(Try { first, id, stand: Stand { kind, variant, pos, rot, scale, low, high, on } });
            };
            let away = flat(n).normalize_or_zero();
            // Ferns: rare, on a damp shelf or in a real crack, with room over them.
            let soil = (smoothstep(0.10, 0.28, l.ledge) * smoothstep(0.35, 0.6, l.slope)).max(0.8 * smoothstep(0.5, 0.9, l.crack) * smoothstep(0.35, 0.8, l.shelter) * smoothstep(-0.15, 0.1, l.slope));
            let lush = rich(at, p.seed);
            let fern = soil * smoothstep(0.2, 0.5, l.damp) * smoothstep(0.03, 0.12, l.day) * smoothstep(0.1, 0.4, m) * lerp(0.35, 1.0, lush);
            if dice < 0.16 * amount && fern > 0.2 {
                let up = (Vec3::Y + away * 0.55 * (1.0 - l.slope.max(0.0) * 0.6)).normalize();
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
                if size > 0.4 { add(FERN, if old { GREEN + r.int(OLD as usize) as u32 } else { r.int(GREEN as usize) as u32 }, at - up * 0.008, Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(turn), size, sort * 0.6 + 1.0 - fern, b.of) }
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
                    if let Some(j) = (first..BEARDS.len()).find(|j| room(BEARDS[*j] * 1.1 + 0.05)) {
                        // Turned about the plumb line only, so it always hangs straight down.
                        add(BEARD, j as u32 * EACH + r.int(EACH as usize) as u32, pos, Quat::from_rotation_arc(Vec3::X, side), 1.0, sort, b.of);
                        // It hangs from a pad of moss that sits on the edge and hides the root.
                        for k in 0..9 {
                            let (s, c) = (k as f32 * 2.399_963).sin_cos();
                            let far = (k as f32 / 9.0).sqrt();
                            let o = at + side * (c * far * HALF * 1.1) + Vec3::Y * (0.022 + s * far * 0.030) + away * 0.10;
                            let Some((d, tri)) = f.bvh.hit(o, -away, 0.16) else { continue };
                            let c = [0, 1, 2].map(|k| mesh.pos[mesh.idx[tri as usize * 3 + k] as usize]);
                            let n = (c[1] - c[0]).cross(c[2] - c[0]).normalize_or(away);
                            add(FEATHER, r.int(4) as u32, o - away * d - n * 0.004, Quat::from_rotation_arc(Vec3::Y, (n + Vec3::Y * 0.3).normalize_or(n)) * Quat::from_rotation_y(k as f32 * 1.7), lerp(1.0, 0.6, far), sort - 4.0, tri);
                        }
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
                add(kind, r.int(4) as u32, at - n * 0.004, Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(turn), big * lerp(0.50, 1.20, here.clamp(0.0, 1.0)) * lerp(0.55, 1.0, inner), sort + 1.0 - here, b.of);
            }
        }
        out
    }).collect();
    let mut out = vec![];
    for (kind, room) in [(FERN, 0.24f32), (BEARD, 0.09), (STAR, 0.042), (FEATHER, 0.055)] {
        let mut mine: Vec<&Try> = found.iter().filter(|t| t.stand.kind == kind).collect();
        mine.sort_unstable_by(|a, b| a.first.total_cmp(&b.first).then(a.id.cmp(&b.id)));
        let mut crowd = Crowd::new(room * 1.4);
        out.extend(mine.into_iter().filter(|t| crowd.take(t.stand.pos, room * t.stand.scale.min(1.3))).take(p.most as usize).map(|t| t.stand));
    }
    // A corner of the host always holds it, so nobody needs the maps to find its place.
    debug_assert!(out.iter().all(|s| (s.on as usize) < mesh.tris()));
    out
}
