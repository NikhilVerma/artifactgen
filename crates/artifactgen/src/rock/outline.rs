//! A shape to aim for. The rock is cut to it, or breaks towards it. It is a distance to a surface, so any sealed form works.
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// What to make. Every outline is stretched to the box the rock fills; `Outline::shape` gives the box that keeps its looks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Outline {
    Heart,
    Arch,
    Star,
    Ring,
    Ball,
    Block,
    Teapot,
    Rabbit,
    /// Your own closed lines, seen from the front. A line inside another one is a hole.
    Lines(Vec<Vec<Vec2>>),
    /// Your own triangles. Holes get closed, and parts that cross become one.
    Mesh { pos: Vec<Vec3>, idx: Vec<u32> },
}
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum How {
    /// Sawn out of a solid block. The surface follows the outline exactly and shows what the rock looks like inside.
    Cut,
    /// The rock lost blocks along its own joints until it came near the outline.
    Broken,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Carve {
    pub outline: Outline,
    pub how: How,
    /// For broken rock: 0 only hints at the outline, 1 keeps close to it.
    pub strict: f32,
    /// How far flat outlines (heart, star, ring, lines) swell towards the middle. 0 is a slab.
    pub puff: f32,
    /// How long ago it was cut: 0 today, 1 as old as the rock.
    pub age: f32,
    /// Grooves that the saw left.
    pub marks: f32,
    /// Rounds the outline by about this many metres before the rock follows it. Hides the flat triangles of an old game mesh.
    pub soften: f32,
    /// The surface stays within this many metres of the outline, inside and outside. Joints and cracks that want more take
    /// less. Use it when players bump into the outline. `RockAsset::stray` measures what came out.
    pub within: Option<f32>,
}
impl Default for Carve {
    fn default() -> Self {
        Carve { outline: Outline::Heart, how: How::Cut, strict: 0.6, puff: 0.6, age: 0.0, marks: 0.5, soften: 0.0, within: None }
    }
}
impl Outline {
    pub const READY: [(&'static str, Outline); 8] = [("Heart", Outline::Heart), ("Arch", Outline::Arch), ("Star", Outline::Star), ("Ring", Outline::Ring), ("Ball", Outline::Ball), ("Block", Outline::Block), ("Teapot", Outline::Teapot), ("Rabbit", Outline::Rabbit)];
    /// Width, height and depth that suit this outline, longest side 1.
    pub fn shape(&self) -> Vec3 {
        let v = match self {
            Outline::Heart => Vec3::new(1.0, 0.92, 0.42),
            Outline::Arch => Vec3::new(1.0, 0.80, 0.34),
            Outline::Star => Vec3::new(1.0, 0.95, 0.34),
            Outline::Ring => Vec3::new(1.0, 1.0, 0.32),
            Outline::Ball => Vec3::ONE,
            Outline::Block => Vec3::new(1.0, 0.6, 0.7),
            Outline::Lines(l) => {
                let (lo, hi) = l.iter().flatten().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                (hi - lo).extend((hi - lo).max_element() * 0.35)
            }
            Outline::Mesh { pos, idx } => {
                let (lo, hi) = idx.iter().filter_map(|i| pos.get(*i as usize)).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                hi - lo
            }
            Outline::Teapot | Outline::Rabbit => {
                let (lo, hi) = form_box(self);
                hi - lo
            }
        };
        (v / v.max_element()).max(Vec3::splat(0.09))
    }
    /// Says what is wrong with an outline of your own.
    pub fn check(&self) -> Result<(), &'static str> {
        match self {
            Outline::Lines(l) if l.is_empty() || l.iter().any(|l| l.len() < 3) => Err("every line needs at least three corners"),
            Outline::Lines(l) if l.iter().flatten().any(|p| !p.is_finite()) => Err("a corner is not a number"),
            Outline::Mesh { pos, idx } => {
                if idx.len() < 12 || idx.len() % 3 != 0 || idx.iter().any(|i| *i as usize >= pos.len()) || pos.iter().any(|p| !p.is_finite()) {
                    return Err("the triangles are not usable");
                }
                let (lo, hi) = pos.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                if (hi - lo).min_element() <= 0.0 { Err("the mesh is flat") } else { Ok(()) }
            }
            _ => Ok(()),
        }
    }
}

/// The flat footprint of an outline on the ground, in metres, for planting beds. Its top points away, towards -z.
pub struct Footprint {
    guide: Guide,
    scale: f32,
}
impl Footprint {
    pub fn new(o: &Outline, size: f32) -> Footprint {
        let s = o.shape();
        Footprint { guide: Guide::new(&Carve { outline: o.clone(), puff: 0.0, ..Default::default() }, Vec3::new(s.x, s.y, 1.0), 1.0), scale: size * 0.5 }
    }
    /// Metres to the edge, negative inside, and the way out.
    pub fn edge(&self, p: Vec2) -> (f32, Vec2) {
        let d = |p: Vec2| self.guide.d(Vec3::new(p.x, -p.y, 0.0) / self.scale) * self.scale;
        let e = self.scale * 0.01;
        (d(p), Vec2::new(d(p + Vec2::X * e) - d(p - Vec2::X * e), d(p + Vec2::Y * e) - d(p - Vec2::Y * e)).normalize_or_zero())
    }
}

/// Things to measure against, sorted into cells. Each cell knows the few that could be nearest to a point in it.
#[derive(Clone)]
struct Near {
    n: usize,
    ext: f32,
    deep: bool,
    first: Vec<u32>,
    ids: Vec<u32>,
}
impl Near {
    fn new(n: usize, ext: f32, deep: bool, count: usize, dist: impl Fn(usize, Vec3) -> f32 + Sync) -> Near {
        let layers = if deep { n } else { 1 };
        let cw = 2.0 * ext / n as f32;
        let half = cw * if deep { 0.867 } else { 0.708 };
        let lists: Vec<Vec<u32>> = (0..n * n * layers)
            .into_par_iter()
            .map(|i| {
                let z = if deep { (i / (n * n)) as f32 + 0.5 } else { ext / cw };
                let c = Vec3::new((i % n) as f32 + 0.5, (i / n % n) as f32 + 0.5, z) * cw - ext;
                let d: Vec<f32> = (0..count).map(|k| dist(k, c)).collect();
                let best = d.iter().fold(f32::MAX, |a, b| a.min(*b));
                (0..count as u32).filter(|k| d[*k as usize] <= best + 2.0 * half + 1e-4).collect()
            })
            .collect();
        let mut first = vec![0u32];
        let mut ids = vec![];
        for l in lists {
            ids.extend(l);
            first.push(ids.len() as u32);
        }
        Near { n, ext, deep, first, ids }
    }
    fn at(&self, p: Vec3) -> &[u32] {
        let q = ((p + self.ext) * (self.n as f32 / (2.0 * self.ext))).clamp(Vec3::ZERO, Vec3::splat(self.n as f32 - 1.0));
        let z = if self.deep { q.z as usize } else { 0 };
        let i = (z * self.n + q.y as usize) * self.n + q.x as usize;
        &self.ids[self.first[i] as usize..self.first[i + 1] as usize]
    }
}

#[derive(Clone)]
struct Seg {
    a: Vec2,
    b: Vec2,
    /// Metres along the line where this piece starts, for saw marks.
    along: f32,
}
#[derive(Clone)]
struct Tri {
    v: [Vec3; 3],
    /// Outward directions of the face, its three edges and its three corners.
    n: [Vec3; 7],
}
#[derive(Clone)]
enum Form {
    /// Flat lines pulled into depth. `swell` is a soap film over the lines: 1 in the middle, 0 at the edge.
    Flat { segs: Vec<Seg>, near: Near, swell: Vec<f32>, depth: f32, puff: f32 },
    Mesh { tris: Vec<Tri>, near: Near },
    Ball(Vec3),
    Block(Vec3),
    Made { kind: Outline, mid: Vec3, k: Vec3 },
    /// Any of the others, blurred on a grid.
    Soft { d: Vec<f32> },
}
#[derive(Clone)]
pub struct Guide {
    form: Form,
    /// Half the box it fills, in field units.
    pub half: Vec3,
}
const FILM: usize = 128;
const FAR: f32 = 1.35;

impl Guide {
    /// `scale` is metres per unit of `half`.
    pub fn new(c: &Carve, half: Vec3, scale: f32) -> Guide {
        let flat = |lines: Vec<Vec<Vec2>>| -> Form {
            let (lo, hi) = lines.iter().flatten().fold((Vec2::MAX, Vec2::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
            let mid = (lo + hi) * 0.5;
            let k = half.truncate() * 2.0 / (hi - lo).max(Vec2::splat(1e-6));
            let mut segs = vec![];
            for l in &lines {
                let mut along = 0.0;
                for i in 0..l.len() {
                    let (a, b) = ((l[i] - mid) * k, (l[(i + 1) % l.len()] - mid) * k);
                    if a.distance(b) > 1e-6 {
                        segs.push(Seg { a, b, along });
                        along += a.distance(b);
                    }
                }
            }
            let near = Near::new(56, FAR, false, segs.len(), |i, p| seg_dist(&segs[i], p.truncate()).0);
            let swell = film(&segs);
            Form::Flat { segs, near, swell, depth: half.z, puff: c.puff.clamp(0.0, 1.0) }
        };
        let form = match &c.outline {
            Outline::Heart => flat(vec![(0..220).map(|i| {
                let t = i as f32 / 220.0 * std::f32::consts::TAU;
                Vec2::new(16.0 * t.sin().powi(3), 13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos())
            }).collect()]),
            Outline::Star => flat(vec![(0..10).map(|i| {
                let a = i as f32 * std::f32::consts::PI / 5.0;
                Vec2::new(a.sin(), a.cos()) * if i % 2 == 0 { 1.0 } else { 0.46 }
            }).collect()]),
            Outline::Ring => flat([1.0, 0.52].iter().map(|r| (0..160).map(|i| Vec2::from_angle(i as f32 / 160.0 * std::f32::consts::TAU) * *r).collect()).collect()),
            Outline::Arch => flat(vec![{
                // Two legs and a round head, with an opening that follows it.
                let side = |r: f32, y0: f32, back: bool| {
                    let mut v: Vec<Vec2> = vec![Vec2::new(r, 0.0)];
                    v.extend((0..=60).map(|i| { let a = i as f32 / 60.0 * std::f32::consts::PI; Vec2::new(a.cos() * r, y0 + a.sin() * r) }));
                    v.push(Vec2::new(-r, 0.0));
                    if back { v.reverse() }
                    v
                };
                let mut v = side(1.0, 0.62, false);
                v.extend(side(0.58, 0.56, true));
                v
            }]),
            Outline::Lines(l) => flat(l.clone()),
            Outline::Ball => Form::Ball(half),
            Outline::Block => Form::Block(half),
            Outline::Teapot | Outline::Rabbit => {
                let (lo, hi) = form_box(&c.outline);
                Form::Made { kind: c.outline.clone(), mid: (lo + hi) * 0.5, k: half * 2.0 / (hi - lo) }
            }
            Outline::Mesh { pos, idx } => {
                let (pos, idx) = &super::seal::seal(pos, idx);
                let (lo, hi) = pos.iter().fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(*p), b.max(*p)));
                let k = half * 2.0 / (hi - lo).max(Vec3::splat(1e-6));
                let tris = triangles(&pos.iter().map(|p| (*p - (lo + hi) * 0.5) * k).collect::<Vec<_>>(), idx);
                let near = Near::new(if tris.len() < 4000 { 32 } else { 48 }, FAR, true, tris.len(), |i, p| closest(&tris[i], p).0.distance(p));
                Form::Mesh { tris, near }
            }
        };
        let sharp = Guide { form, half };
        if c.soften > 0.0 { Guide { form: Form::Soft { d: soft(&sharp, c.soften / scale) }, half } } else { sharp }
    }
    /// Distance to the outline, negative inside.
    pub fn d(&self, p: Vec3) -> f32 {
        match &self.form {
            Form::Flat { segs, near, swell, depth, puff } => {
                let (d2, _) = lines(segs, near, p);
                let front = p.z.abs() - depth;
                if *puff <= 0.0 {
                    return smax(d2, front, 0.004);
                }
                // The face swells like a cushion: z² against the film below it.
                let q = p.truncate();
                let e = 0.02;
                let u = |q: Vec2| (1.0 - puff) + puff * film_at(swell, q);
                let (u0, ux, uy) = (u(q), u(q + Vec2::X * e) - u(q - Vec2::X * e), u(q + Vec2::Y * e) - u(q - Vec2::Y * e));
                let z = p.z / depth;
                let slope = Vec3::new(-ux / (2.0 * e), -uy / (2.0 * e), 2.0 * z / depth).length().max(0.8);
                smax(d2, (z * z - u0) / slope, 0.012)
            }
            Form::Mesh { tris, near } => {
                let mut best = (f32::MAX, 0.0);
                for i in near.at(p) {
                    let t = &tris[*i as usize];
                    let (c, part) = closest(t, p);
                    let v = p - c;
                    let d = v.length_squared();
                    if d < best.0 {
                        best = (d, v.dot(t.n[part]));
                    }
                }
                best.0.sqrt() * if best.1 < 0.0 { -1.0 } else { 1.0 }
            }
            Form::Ball(r) => {
                let (a, b) = ((p / r).length(), (p / (r * r)).length());
                if a < 1e-4 { -r.min_element() } else { a * (a - 1.0) / b }
            }
            Form::Block(h) => {
                let q = p.abs() - h;
                q.max(Vec3::ZERO).length() + q.max_element().min(0.0)
            }
            Form::Soft { d } => grid_at(d, p),
            Form::Made { kind, mid, k } => made(kind, p / k + mid) * k.min_element(),
        }
    }
    /// Share of the surface that faces along one of three directions: about 0.3 for a ball, more for walls and pillars.
    pub fn along(&self, axes: &[Vec3; 3]) -> f32 {
        let hits: Vec<bool> = (0..600).filter_map(|i| {
            let y = 1.0 - (i as f32 + 0.5) / 300.0;
            let (a, q) = (i as f32 * 2.399_963, (1.0 - y * y).sqrt());
            let d = Vec3::new(q * a.cos(), y, q * a.sin());
            let mut t = 2.0f32;
            while t > 0.05 {
                let v = self.d(d * t);
                if v < 0.004 {
                    let n = self.normal(d * t);
                    return Some(axes.iter().any(|x| x.dot(n).abs() > 0.906));
                }
                t -= (v * 0.8).max(0.004);
            }
            None
        }).collect();
        hits.iter().filter(|h| **h).count() as f32 / hits.len().max(1) as f32
    }
    pub fn normal(&self, p: Vec3) -> Vec3 {
        let e = 0.006;
        [Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::ONE].iter().map(|t| *t * self.d(p + *t * e)).sum::<Vec3>().normalize_or(Vec3::Y)
    }
    /// How far the saw has travelled at this spot. Its grooves lie across this direction.
    pub fn saw(&self, p: Vec3, n: Vec3) -> f32 {
        if let Form::Flat { segs, near, .. } = &self.form
            && n.z.abs() < 0.6
        {
            return lines(segs, near, p).1;
        }
        // A round blade sweeps over the broad faces.
        (p.truncate() - Vec2::new(-1.4, 2.6)).length()
    }
}
const SOFT: usize = 112;
/// The outline's distance on a grid, blurred by about `r` in each direction.
fn soft(g: &Guide, r: f32) -> Vec<f32> {
    let h = 2.0 * FAR / (SOFT - 1) as f32;
    let n = SOFT;
    let mut v: Vec<f32> = (0..n * n * n).into_par_iter().map(|i| g.d(Vec3::new((i % n) as f32, (i / n % n) as f32, (i / (n * n)) as f32) * h - FAR)).collect();
    let s = (r / h).max(0.5);
    let reach = (s * 2.5).ceil().min(24.0) as i32;
    let w: Vec<f32> = (-reach..=reach).map(|i| (-(i as f32 / s).powi(2) * 0.5).exp()).collect();
    let sum: f32 = w.iter().sum();
    for step in [1, n, n * n] {
        v = (0..v.len()).into_par_iter().map(|i| {
            let at = (i / step % n) as i32;
            (-reach..=reach).zip(&w).map(|(o, w)| v[(i as i64 + ((at + o).clamp(0, n as i32 - 1) - at) as i64 * step as i64) as usize] * w).sum::<f32>() / sum
        }).collect();
    }
    v
}
fn grid_at(f: &[f32], p: Vec3) -> f32 {
    let n = SOFT;
    let q = (p + FAR) * ((n - 1) as f32 / (2.0 * FAR));
    let b = (q + 0.5).floor().clamp(Vec3::ONE, Vec3::splat(n as f32 - 2.0));
    let t = (q - b).clamp(Vec3::splat(-0.5), Vec3::splat(0.5));
    let w = |t: f32| [0.5 * (0.5 - t) * (0.5 - t), 0.75 - t * t, 0.5 * (0.5 + t) * (0.5 + t)];
    let (x, y, z) = (w(t.x), w(t.y), w(t.z));
    let o = ((b.z as usize - 1) * n + b.y as usize - 1) * n + b.x as usize - 1;
    (0..27).map(|k| f[o + (k / 9 * n + k / 3 % 3) * n + k % 3] * x[k % 3] * y[k / 3 % 3] * z[k / 9]).sum()
}
fn seg_dist(s: &Seg, p: Vec2) -> (f32, f32) {
    let ab = s.b - s.a;
    let t = ((p - s.a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0);
    (p.distance(s.a + ab * t), s.along + ab.length() * t)
}
fn lines(segs: &[Seg], near: &Near, p: Vec3) -> (f32, f32) {
    let q = p.truncate();
    let mut best = (f32::MAX, 0.0);
    for i in near.at(p) {
        let d = seg_dist(&segs[*i as usize], q);
        if d.0 < best.0 {
            best = d;
        }
    }
    (if inside(segs, q) { -best.0 } else { best.0 }, best.1)
}
fn inside(segs: &[Seg], q: Vec2) -> bool {
    segs.iter().filter(|s| (s.a.y > q.y) != (s.b.y > q.y) && q.x < (s.b.x - s.a.x) * (q.y - s.a.y) / (s.b.y - s.a.y) + s.a.x).count() % 2 == 1
}
/// A soap film blown up over the lines: smooth everywhere, so the swollen face has no creases.
fn film(segs: &[Seg]) -> Vec<f32> {
    let h = 2.0 * FAR / (FILM - 1) as f32;
    let at = |i: usize| Vec2::new((i % FILM) as f32, (i / FILM) as f32) * h - FAR;
    let ins: Vec<bool> = (0..FILM * FILM).map(|i| inside(segs, at(i))).collect();
    let mut u = vec![0f32; FILM * FILM];
    for _ in 0..1500 {
        for i in FILM..FILM * (FILM - 1) {
            if ins[i] {
                let v = 0.25 * (u[i - 1] + u[i + 1] + u[i - FILM] + u[i + FILM] + h * h);
                u[i] += 1.8 * (v - u[i]);
            }
        }
    }
    let most = u.iter().fold(1e-6f32, |a, b| a.max(*b));
    // Beyond the edge the film dips below zero, so the slope carries on.
    (0..u.len()).map(|i| if ins[i] { u[i] / most } else { -segs.iter().map(|s| seg_dist(s, at(i)).0).fold(f32::MAX, f32::min) * 1.5 }).collect()
}
fn film_at(f: &[f32], p: Vec2) -> f32 {
    let q = (p + FAR) * ((FILM - 1) as f32 / (2.0 * FAR));
    let b = (q + 0.5).floor().clamp(Vec2::ONE, Vec2::splat(FILM as f32 - 2.0));
    let t = (q - b).clamp(Vec2::splat(-0.5), Vec2::splat(0.5));
    let w = |t: f32| [0.5 * (0.5 - t) * (0.5 - t), 0.75 - t * t, 0.5 * (0.5 + t) * (0.5 + t)];
    let (wx, wy) = (w(t.x), w(t.y));
    let o = (b.y as usize - 1) * FILM + b.x as usize - 1;
    (0..3).map(|j| (0..3).map(|i| f[o + j * FILM + i] * wx[i]).sum::<f32>() * wy[j]).sum()
}
fn triangles(pos: &[Vec3], idx: &[u32]) -> Vec<Tri> {
    use std::collections::HashMap;
    let key = |p: Vec3| p.to_array().map(f32::to_bits);
    let (mut edge, mut corner): (HashMap<_, Vec3>, HashMap<_, Vec3>) = Default::default();
    let mut tris: Vec<[Vec3; 3]> = idx.chunks_exact(3).map(|t| [pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]]).filter(|v| (v[1] - v[0]).cross(v[2] - v[0]).length() > 1e-12).collect();
    // Turned inside out? Then flip every triangle.
    if tris.iter().map(|v| v[0].dot(v[1].cross(v[2]))).sum::<f32>() < 0.0 {
        tris.iter_mut().for_each(|v| v.swap(1, 2));
    }
    let ek = |a: Vec3, b: Vec3| { let (a, b) = (key(a), key(b)); if a < b { (a, b) } else { (b, a) } };
    for v in &tris {
        let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize();
        for i in 0..3 {
            let (a, b, c) = (v[i], v[(i + 1) % 3], v[(i + 2) % 3]);
            *edge.entry(ek(a, b)).or_default() += n;
            *corner.entry(key(a)).or_default() += n * (b - a).angle_between(c - a);
        }
    }
    tris.into_iter().map(|v| {
        let n = (v[1] - v[0]).cross(v[2] - v[0]).normalize();
        Tri { v, n: [n, edge[&ek(v[0], v[1])], edge[&ek(v[1], v[2])], edge[&ek(v[2], v[0])], corner[&key(v[0])], corner[&key(v[1])], corner[&key(v[2])]] }
    }).collect()
}
/// Nearest point on a triangle, and whether it lies on the face (0), an edge (1..3) or a corner (4..6).
fn closest(t: &Tri, p: Vec3) -> (Vec3, usize) {
    let [a, b, c] = t.v;
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(ap), ac.dot(ap));
    if d1 <= 0.0 && d2 <= 0.0 { return (a, 4); }
    let bp = p - b;
    let (d3, d4) = (ab.dot(bp), ac.dot(bp));
    if d3 >= 0.0 && d4 <= d3 { return (b, 5); }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 { return (a + ab * (d1 / (d1 - d3)), 1); }
    let cp = p - c;
    let (d5, d6) = (ab.dot(cp), ac.dot(cp));
    if d6 >= 0.0 && d5 <= d6 { return (c, 6); }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 { return (a + ac * (d2 / (d2 - d6)), 3); }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && d4 - d3 >= 0.0 && d5 - d6 >= 0.0 { return (b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6))), 2); }
    let k = 1.0 / (va + vb + vc);
    (a + ab * (vb * k) + ac * (vc * k), 0)
}

// Two sculptures from simple parts, melted together where they meet.
fn egg(p: Vec3, c: Vec3, r: Vec3) -> f32 {
    let q = p - c;
    let (a, b) = ((q / r).length(), (q / (r * r)).length());
    if a < 1e-4 { -r.min_element() } else { a * (a - 1.0) / b }
}
/// A rod whose thickness changes from end to end.
fn rod(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    p.distance(a.lerp(b, t)) - lerp(ra, rb, t)
}
fn made(k: &Outline, p: Vec3) -> f32 {
    if *k == Outline::Teapot {
        let r = Vec2::new(p.x, p.z).length();
        // Body, foot, lid with its rim, and a knob.
        let mut d = egg(p, Vec3::new(0.0, 0.62, 0.0), Vec3::new(0.86, 0.60, 0.86));
        d = smax(d, 0.10 - p.y, 0.05);
        let disc = |y: f32, ro: f32, h: f32, soft: f32| { let q = Vec2::new(r - ro, (p.y - y).abs() - h); smax(q.x, q.y, soft) };
        d = smin(d, disc(0.07, 0.50, 0.07, 0.03), 0.05);
        d = smin(d, egg(p, Vec3::new(0.0, 1.10, 0.0), Vec3::new(0.50, 0.17, 0.50)), 0.02);
        d = smin(d, { let q = Vec2::new(r - 0.50, p.y - 1.13); q.length() - 0.045 }, 0.02);
        d = smin(d, rod(p, Vec3::new(0.0, 1.2, 0.0), Vec3::new(0.0, 1.33, 0.0), 0.06, 0.05), 0.04);
        d = smin(d, egg(p, Vec3::new(0.0, 1.38, 0.0), Vec3::new(0.12, 0.095, 0.12)), 0.03);
        // The spout sweeps up and out; the handle is a bent rod.
        let path = |v: &[(Vec3, f32)]| v.windows(2).map(|w| rod(p, w[0].0, w[1].0, w[0].1, w[1].1)).fold(f32::MAX, |a, b| smin(a, b, 0.05));
        let sp: Vec<(Vec3, f32)> = (0..=9).map(|i| { let t = i as f32 / 9.0; (Vec3::new(0.70 + 0.72 * t, 0.46 + 0.62 * smoothstep(0.05, 1.0, t) + 0.10 * t, 0.0), lerp(0.24, 0.095, t.powf(0.6))) }).collect();
        d = smin(d, path(&sp), 0.07);
        let hd: Vec<(Vec3, f32)> = (0..=12).map(|i| { let a = lerp(0.42, 1.62, i as f32 / 12.0) * std::f32::consts::PI; (Vec3::new(-0.82 + 0.52 * a.cos(), 0.68 + 0.34 * a.sin(), 0.0), 0.075) }).collect();
        return smin(d, path(&hd), 0.05);
    }
    // A rabbit that sits upright-ish, seen from the side, nose towards +x.
    let m = Vec3::new(p.x, p.y, p.z.abs());
    let v = Vec3::new;
    let mut d = egg(p, v(-0.18, 0.46, 0.0), v(0.56, 0.46, 0.40));
    d = smin(d, egg(p, v(0.22, 0.52, 0.0), v(0.32, 0.40, 0.29)), 0.16);
    d = smin(d, egg(m, v(-0.30, 0.28, 0.25), v(0.36, 0.29, 0.19)), 0.05);
    d = smin(d, rod(m, v(-0.30, 0.07, 0.30), v(0.12, 0.06, 0.32), 0.075, 0.065), 0.04);
    d = smin(d, rod(m, v(0.34, 0.40, 0.14), v(0.44, 0.07, 0.14), 0.11, 0.065), 0.06);
    d = smin(d, egg(p, v(0.52, 0.055, 0.0), v(0.13, 0.06, 0.22)), 0.03);
    d = smin(d, egg(p, v(0.44, 0.94, 0.0), v(0.27, 0.225, 0.20)), 0.11);
    d = smin(d, egg(p, v(0.62, 0.87, 0.0), v(0.145, 0.125, 0.125)), 0.07);
    d = smin(d, egg(m, v(0.56, 0.84, 0.09), v(0.10, 0.085, 0.07)), 0.04);
    // Ears lean back, each with a hollow on the front.
    let ear = { let (a, b) = (v(0.33, 1.08, 0.09), v(0.02, 1.66, 0.17)); let ax = (b - a).normalize(); let q = m - (a + b) * 0.5; let al = q.dot(ax); let w = v(0.0, 0.0, 1.0); let side = q.dot((w - ax * w.dot(ax)).normalize()); let t = (q - ax * al - (w - ax * w.dot(ax)).normalize() * side).dot(ax.cross(w).normalize()); let e = egg(v(al, side, t), Vec3::ZERO, v(0.37, 0.115, 0.062)); smax(e, -egg(v(al, side, t.abs()), v(0.02, 0.0, 0.085), v(0.27, 0.070, 0.050)), 0.02) };
    d = smin(d, ear, 0.035);
    d = smax(d, -egg(m, v(0.545, 0.985, 0.195), v(0.055, 0.050, 0.035)), 0.012);
    d = smin(d, egg(m, v(0.540, 0.985, 0.170), v(0.040, 0.038, 0.030)), 0.006);
    d = smin(d, egg(p, v(-0.76, 0.34, 0.0), v(0.15, 0.15, 0.15)), 0.03);
    smax(d, 0.005 - p.y, 0.02)
}
fn form_box(k: &Outline) -> (Vec3, Vec3) {
    // Known by measuring, so nothing has to search for it.
    static T: std::sync::OnceLock<[(Vec3, Vec3); 2]> = std::sync::OnceLock::new();
    let t = T.get_or_init(|| {
        [Outline::Teapot, Outline::Rabbit].map(|k| {
            let n = 150;
            (0..n * n * n).into_par_iter().filter_map(|i| {
                let p = Vec3::new((i % n) as f32, (i / n % n) as f32, (i / (n * n)) as f32) * (3.6 / n as f32) - Vec3::new(1.8, 0.4, 1.8);
                let d = made(&k, p);
                (d < 0.0).then_some((p + d.max(-0.012), p - d.max(-0.012)))
            }).reduce(|| (Vec3::MAX, Vec3::MIN), |a, b| (a.0.min(b.0), a.1.max(b.1)))
        })
    });
    t[(*k == Outline::Rabbit) as usize]
}
