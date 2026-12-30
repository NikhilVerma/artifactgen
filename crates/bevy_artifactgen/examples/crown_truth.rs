//! What light really does in the trees of `treelight`: a small path tracer on the processor, for the view `near`. Leaves are flat cards
//! cut out of their own texture. They bounce a part of the light and let a part through, evenly to all sides, again and again.
//! cargo run --release -p bevy_artifactgen --example crown_truth -- OUT.f32 noon|cloud|low [paths a pixel] [green=0.177 red=.. blue=.. through=0.66]
//! [seed=2] [pine] [size=400x250] [rows=0..250]. `pine` puts a pine where the near oak and the one 30 m away stand.
//! `thirty` takes that view of `treelight`, one oak 30 m away, and counts its leaves in place of the near tree's.
//! `walk=21.5` takes that walk of `treelight` to the first oak of the row, `lens=0.55` its lens, and counts that oak's leaves.
//! `level=1` takes that tree on its second mesh level: the engine shows an 11 m oak so from 17.6 m on.
//! `seventy=left` and `seventy=right` take the oak 70 m away of `tests/graphics_card.rs`, alone under a black sky without ground, with that one of its suns.
//! Light adds up, so both pictures together are the oak in both suns. Use `size=300x300`.
//! `canopy` looks up from under the near tree, as `treelight` does.
//! `gloss` adds the sheen of leaves and wood, with the engine's own numbers: 4 % seen from the front (GGX and Schlick), roughness and normals
//! from the textures. What it does not mirror goes on as before.
//! Each pixel has 25 numbers: all light; straight from the sun; straight from the sky; sun by way of leaves; sky by way of
//! leaves; anything that touched the ground (three colours each); how much of the pixel is the near tree's leaves, how much of that the sun reaches,
//! and the mean share of the upper sky those leaves see, and of the whole sphere. Last the sunlight that shines straight through a leaf
//! (three colours): it is part of `straight from the sun`.
use bevy::math::Vec3;
use bevy_artifactgen::artifactgen::{self, skin::TreeKind, thing::Thing, tree::TreeParams};
use bevy_artifactgen::sky::Sky;
use rayon::prelude::*;

const OUT: usize = 25;
const BOUNCES: usize = 24;

struct Skin { rgba: Vec<u8>, pass: Vec<u8>, rough: Vec<u8>, turn: Vec<[i8; 2]>, w: usize, h: usize, leaf: bool }
/// `axes`: does red of the normal map lean to the right of the picture (1) or to the left (-1), and green up (1) or down (-1)? From the tangents of the mesh.
struct Tri { p: [Vec3; 3], uv: [[f32; 2]; 3], axes: [f32; 2], skin: u16, near: bool }
/// Right and up of the picture on a triangle with the sides `e` and `f`, if its corners show any picture at all.
fn picture(uv: &[[f32; 2]; 3], e: Vec3, f: Vec3) -> Option<(Vec3, Vec3)> {
    let (a, b) = ([0, 1].map(|i| uv[1][i] - uv[0][i]), [0, 1].map(|i| uv[2][i] - uv[0][i]));
    let det = a[0] * b[1] - a[1] * b[0];
    // The picture's rows run down.
    (det.abs() > 1e-12).then(|| (((e * b[1] - f * a[1]) / det).normalize_or_zero(), ((f * a[0] - e * b[0]) / -det).normalize_or_zero()))
}
struct Node { lo: Vec3, hi: Vec3, at: u32, n: u32 }
struct Scene { tris: Vec<Tri>, nodes: Vec<Node>, skins: Vec<Skin>, tint: Option<([f32; 3], f32)>, mean: Vec<[f32; 3]>, linear: [f32; 256] }
struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
    fn round(&mut self) -> Vec3 { let (y, a) = (1.0 - 2.0 * self.f(), self.f() * std::f32::consts::TAU); let r = (1.0 - y * y).max(0.0).sqrt(); Vec3::new(r * a.cos(), y, r * a.sin()) }
}
fn build(t: &mut [Tri], from: u32, nodes: &mut Vec<Node>) {
    let (mut lo, mut hi, mut a, mut b) = (Vec3::MAX, Vec3::MIN, Vec3::MAX, Vec3::MIN);
    let mid = |t: &Tri| t.p[0] + t.p[1] + t.p[2];
    for t in t.iter() { for p in t.p { (lo, hi) = (lo.min(p), hi.max(p)) } (a, b) = (a.min(mid(t)), b.max(mid(t))) }
    let me = nodes.len();
    nodes.push(Node { lo, hi, at: from, n: t.len() as u32 });
    if t.len() <= 4 { return }
    let e = b - a;
    let k = if e.x >= e.y && e.x >= e.z { 0 } else if e.y >= e.z { 1 } else { 2 };
    let m = t.len() / 2;
    t.select_nth_unstable_by(m, |p, q| mid(p)[k].total_cmp(&mid(q)[k]));
    let (l, r) = t.split_at_mut(m);
    build(l, from, nodes);
    (nodes[me].at, nodes[me].n) = (nodes.len() as u32, 0);
    build(r, from + m as u32, nodes);
}
impl Scene {
    fn texel(&self, t: &Tri, u: f32, v: f32) -> (usize, &Skin) {
        let s = &self.skins[t.skin as usize];
        let at = |k: usize| t.uv[0][k] * (1.0 - u - v) + t.uv[1][k] * u + t.uv[2][k] * v;
        let (x, y) = ((at(0).rem_euclid(1.0) * s.w as f32) as usize, (at(1).rem_euclid(1.0) * s.h as f32) as usize);
        (y.min(s.h - 1) * s.w + x.min(s.w - 1), s)
    }
    /// The first thing on the way that is not cut out. `any`: is there one at all.
    fn hit(&self, o: Vec3, d: Vec3, any: bool) -> Option<(f32, u32, usize)> {
        let inv = d.recip();
        let mut best = (f32::MAX, u32::MAX, 0);
        let mut stack = [0u32; 64];
        let mut top = 1;
        while top > 0 {
            top -= 1;
            let i = stack[top];
            let n = &self.nodes[i as usize];
            let (a, b) = ((n.lo - o) * inv, (n.hi - o) * inv);
            let (near, far) = (a.min(b).max_element().max(0.0), a.max(b).min_element());
            if near > far || near > best.0 { continue }
            if n.n == 0 { stack[top] = n.at; stack[top + 1] = i + 1; top += 2; continue }
            for j in n.at..n.at + n.n {
                let t = &self.tris[j as usize];
                let (e, f) = (t.p[1] - t.p[0], t.p[2] - t.p[0]);
                let p = d.cross(f);
                let det = e.dot(p);
                if det.abs() < 1e-12 { continue }
                let s = (o - t.p[0]) / det;
                let u = s.dot(p);
                let q = s.cross(e);
                let (v, l) = (d.dot(q), f.dot(q));
                if u < 0.0 || v < 0.0 || u + v > 1.0 || l < 1e-4 || l >= best.0 { continue }
                let (x, skin) = self.texel(t, u, v);
                if skin.leaf && skin.rgba[x * 4 + 3] < 128 { continue }
                best = (l, j, x);
                if any { return Some(best) }
            }
        }
        (best.1 != u32::MAX).then_some(best)
    }
    /// Colour of light passed on, both ways together, and the share of it that goes through.
    fn passes(&self, j: u32, x: usize) -> (Vec3, f32) {
        let k = self.tris[j as usize].skin as usize;
        let s = &self.skins[k];
        let c = [0, 1, 2].map(|c| self.linear[s.rgba[x * 4 + c] as usize]);
        if !s.leaf { return (Vec3::from(c), 0.0) }
        // Another mean colour, with the same differences from leaf to leaf.
        match self.tint { Some((to, through)) => (Vec3::from([0, 1, 2].map(|i| (c[i] / self.mean[k][i] * to[i]).min(0.95))), through), None => (Vec3::from(c), s.pass[x] as f32 / 255.0) }
    }
}
/// `way`: 1 straight from the sun, 2 straight from the sky, 3 sun by leaves, 4 sky by leaves, 5 by the ground.
fn add(sum: &mut [f64; OUT], light: Vec3, way: usize) { for c in 0..3 { sum[c] += light[c] as f64; sum[way * 3 + c] += light[c] as f64 } }
fn about(n: Vec3, r: &mut Rng) -> Vec3 { (n + r.round() * 0.9999).normalize_or(n) }
/// What leaves and wood of a tree mirror when one looks straight at them. `upload_thing` keeps Bevy's own reflectance of 0.5, and Bevy's rule
/// is 0.16 r². The 0.45 of `cover_base` is for small plants only.
const MIRROR: f32 = 0.16 * 0.5 * 0.5;
/// The way a dull mirror with this roughness faces, as seen along `d`, and how much light it gives back that way (Schlick).
fn facet(n: Vec3, d: Vec3, alpha: f32, r: &mut Rng) -> (Vec3, f32) {
    // Heitz 2018, "Sampling the GGX Distribution of Visible Normals".
    let t = n.any_orthonormal_vector();
    let b = n.cross(t);
    let v = Vec3::new(-d.dot(t) * alpha, -d.dot(b) * alpha, (-d.dot(n)).max(1e-3)).normalize();
    let l = (v.x * v.x + v.y * v.y).sqrt();
    let t1 = if l > 1e-6 { Vec3::new(-v.y, v.x, 0.0) / l } else { Vec3::X };
    let t2 = v.cross(t1);
    let (q, a) = (r.f().sqrt(), r.f() * std::f32::consts::TAU);
    let (x, y) = (q * a.cos(), q * a.sin());
    let s = 0.5 * (1.0 + v.z);
    let y = (1.0 - s) * (1.0 - x * x).max(0.0).sqrt() + s * y;
    let m = t1 * x + t2 * y + v * (1.0 - x * x - y * y).max(0.0).sqrt();
    let m = Vec3::new(m.x * alpha, m.y * alpha, m.z.max(1e-6)).normalize();
    let m = (t * m.x + b * m.y + n * m.z).normalize();
    (m, MIRROR + (1.0 - MIRROR) * (1.0 + d.dot(m)).clamp(0.0, 1.0).powi(5))
}
/// Smith's share of facets that others do not hide, for one way.
fn seen(cos: f32, alpha: f32) -> f32 { 2.0 * cos / (cos + (alpha * alpha + (1.0 - alpha * alpha) * cos * cos).sqrt()) }
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let number = |n: &str| a.iter().find_map(|w| w.strip_prefix(n)?.parse::<f32>().ok());
    let size: (usize, usize) = a.iter().find_map(|w| { let (x, y) = w.strip_prefix("size=")?.split_once('x')?; Some((x.parse().ok()?, y.parse().ok()?)) }).unwrap_or((400, 250));
    // Big pictures in strips, so that no run takes long.
    let rows = a.iter().find_map(|w| { let (x, y) = w.strip_prefix("rows=")?.split_once("..")?; Some(x.parse::<usize>().ok()?..y.parse::<usize>().ok()?) }).unwrap_or(0..size.1);
    let paths: u32 = a.get(2).and_then(|p| p.parse().ok()).unwrap_or(64);
    let tint = number("green=").map(|g| ([number("red=").unwrap(), g, number("blue=").unwrap()], number("through=").unwrap()));
    let find = |height: f32, cloud: f32, side: Vec3| (0..360).map(|d| Sky { sun_height: height, sun_turn: d as f32, cloud, ..Default::default() }).max_by(|a, b| a.sun_dir().dot(side).total_cmp(&b.sun_dir().dot(side))).unwrap();
    // As in `treelight`.
    let (sky, ev) = match a[1].as_str() { "cloud" => (find(50.0, 1.0, Vec3::new(-0.5, 0.0, 1.0)), 10.2f32), "low" => (find(14.0, 0.15, Vec3::new(1.0, 0.0, -0.45)), 12.6), _ => (find(58.0, 0.15, Vec3::new(-0.6, 0.0, 0.8)), 12.6) };
    // As `oak_at_70_m` in the tests: Bevy's own sun and exposure.
    let seventy = a.iter().find_map(|w| match w.strip_prefix("seventy=")? { "left" => Some(Vec3::new(-3.0, 2.0, 1.0)), "right" => Some(Vec3::new(3.0, 2.0, 1.0)), other => panic!("`seventy=` takes left or right, not {other}") });
    let (colour, lux) = if seventy.is_some() { (bevy::color::Color::WHITE, 10_000.0) } else { sky.sun() };
    let c = colour.to_linear();
    let sun = Vec3::new(c.red, c.green, c.blue) * lux;
    let to_sun = seventy.map_or(sky.sun_dir(), |s| s.normalize());
    let show = 1.0 / (2f32.powf(if seventy.is_some() { 9.7 } else { ev }) * 1.2);
    let g = bevy::color::Color::srgb(0.30, 0.31, 0.20).to_linear();
    let ground = Vec3::new(g.red, g.green, g.blue);
    // The sky once, on a fine map: its clouds are slow to work out.
    const MAP: usize = 512;
    let map: Vec<Vec3> = (0..MAP * MAP / 2).into_par_iter().map(|i| { let (x, y) = ((i % MAP) as f32 + 0.5, (i / MAP) as f32 + 0.5); let (h, w) = (y / (MAP / 2) as f32, x / MAP as f32 * std::f32::consts::TAU); let r = (1.0 - h * h).sqrt(); if seventy.is_some() { Vec3::ZERO } else { sky.radiance(Vec3::new(r * w.cos(), h, r * w.sin())) * 1000.0 } }).collect();
    let over = |d: Vec3| map[((d.y.max(0.0) * (MAP / 2) as f32) as usize).min(MAP / 2 - 1) * MAP + ((d.z.atan2(d.x) / std::f32::consts::TAU).rem_euclid(1.0) * MAP as f32) as usize % MAP];
    let mut s = Scene { tris: vec![], nodes: vec![], skins: vec![], tint, mean: vec![], linear: std::array::from_fn(|i| { let v = i as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }) };
    let baked: Vec<_> = if seventy.is_some() { vec![Thing::Tree(TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Oak, 6.0, 1).aged(1.0) }).bake()] } else {
        [TreeKind::Oak, TreeKind::Pine].map(|k| Thing::Tree(TreeParams::fit(k, 11.0, number("seed=").unwrap_or(2.0) as u32)).bake()).into()
    };
    let mut first = vec![];
    for b in &baked {
        first.push(s.skins.len());
        for (i, t) in b.tex.iter().enumerate() {
            let (mut c, mut o) = (t.albedo.clone(), t.orm.clone());
            c.unpack();
            o.unpack();
            let leaf = b.parts.iter().any(|p| p.leafy && p.levels[0].tex == i);
            let (w, h) = (c.size as usize, c.height as usize);
            let pass = (0..w * h).map(|j| { let (x, y) = (j % w * o.size as usize / w, j / w * o.height as usize / h); o.mips[0][(y * o.size as usize + x) * 4 + 3] }).collect();
            let rough = (0..w * h).map(|j| { let (x, y) = (j % w * o.size as usize / w, j / w * o.height as usize / h); o.mips[0][(y * o.size as usize + x) * 4 + 1] }).collect();
            let mut bump = t.normal.clone();
            bump.unpack();
            let turn = (0..w * h).map(|j| { let (x, y) = (j % w * bump.size as usize / w, j / w * bump.height as usize / h); let i = (y * bump.size as usize + x) * 4; [0, 1].map(|k| (bump.mips[0][i + k] as i32 - 128).clamp(-127, 127) as i8) }).collect();
            let rgba = c.mips[0].clone();
            let solid: Vec<_> = rgba.chunks_exact(4).filter(|t| !leaf || t[3] >= 128).collect();
            let mean = [0, 1, 2].map(|k| solid.iter().map(|t| s.linear[t[k] as usize]).sum::<f32>() / solid.len().max(1) as f32);
            if leaf { println!("leaves pass on {mean:.3?} on average") }
            s.mean.push(mean);
            s.skins.push(Skin { rgba, pass, rough, turn, w, h, leaf });
        }
    }
    let mut stand = vec![(a.iter().any(|w| w == "pine") as usize, 6.5f32, -13.0f32), (1, -9.0, -34.0), (0, 1.0, -36.0), (1, 9.5, -33.0)];
    stand.extend((0..14usize).map(|i| (i % 2, i as f32 * 8.0 - 52.0 + (i * 5 % 3) as f32, -112.0 - (i * 7 % 5) as f32 * 4.0)));
    let thirty = a.iter().any(|w| w == "thirty");
    let level = number("level=").unwrap_or(0.0) as usize;
    let walk = number("walk=").map(|n| 68.0 - 2.0 * n);
    assert!(walk.is_some() as u8 + thirty as u8 + seventy.is_some() as u8 <= 1, "`walk=`, `thirty` and `seventy=` are different views: name one");
    if walk.is_some() { let oak = stand.remove(4); stand.insert(0, oak) }
    if thirty { stand.insert(0, (stand[0].0, 60.0, -36.0)) }
    if seventy.is_some() { stand = vec![(0, 0.0, 0.0)] }
    let mut ways = [[0usize; 2]; 2];
    for (n, (kind, x, z)) in stand.into_iter().enumerate() {
        let turn = bevy::math::Quat::from_rotation_y(x * 1.7 + z);
        for p in baked[kind].parts.iter().filter(|p| p.name != "far") {
            // The nearest tree on the level that the engine shows at this distance.
            let l = &p.levels[if n == 0 { level.min(p.levels.len() - 1) } else { 0 }];
            for t in l.mesh.idx.chunks_exact(3) {
                let at = |i: u32| { let v: artifactgen::glam::Vec3 = l.mesh.pos[i as usize] + p.at; turn * Vec3::new(v.x, v.y, v.z) + Vec3::new(x, 0.0, z) };
                let uv = |i: u32| { let u = l.mesh.uv[i as usize]; [u.x, u.y] };
                let (p3, uv3) = ([at(t[0]), at(t[1]), at(t[2])], [uv(t[0]), uv(t[1]), uv(t[2])]);
                let (normal, tangent) = (l.mesh.nrm[t[0] as usize], l.mesh.tan[t[0] as usize]);
                let world = |v: artifactgen::glam::Vec3| turn * Vec3::new(v.x, v.y, v.z);
                let across = normal.cross(tangent.truncate()) * tangent.w;
                let axes = picture(&uv3, p3[1] - p3[0], p3[2] - p3[0]).map_or([1.0, -1.0], |(right, up)| [world(tangent.truncate()).dot(right), world(across).dot(up)].map(|d| if d < 0.0 { -1.0 } else { 1.0 }));
                if n == 0 && p.leafy { ways[(axes[0] < 0.0) as usize][(axes[1] < 0.0) as usize] += 1 }
                s.tris.push(Tri { p: p3, uv: uv3, axes, skin: (first[kind] + l.tex) as u16, near: n == 0 && p.leafy });
            }
        }
    }
    let mut nodes = vec![];
    build(&mut s.tris, 0, &mut nodes);
    s.nodes = nodes;
    println!("{} triangles, {paths} paths a pixel; on the near leaves green leans up on {} and down on {}, red to the left on {}", s.tris.len(), ways[0][0] + ways[1][0], ways[0][1] + ways[1][1], ways[1][0] + ways[1][1]);
    let (eye, to, fov) = if seventy.is_some() { (Vec3::new(0.0, 3.0, 70.0), Vec3::new(0.0, 3.0, 0.0), 0.12) } else if let Some(far) = walk { (Vec3::new(-52.0, 1.7, far - 112.0), Vec3::new(-52.0, 5.5, -112.0), number("lens=").unwrap_or(0.26)) } else if thirty { (Vec3::new(78.0, 1.7, -12.0), Vec3::new(60.0, 5.2, -36.0), 0.45f32) } else if a.iter().any(|w| w == "canopy") { (Vec3::new(4.9, 1.5, -10.6), Vec3::new(6.9, 7.0, -13.4), 1.0) } else { (Vec3::new(0.0, 1.7, 1.0), Vec3::new(5.4, 5.4, -13.0), 0.85) };
    let front = (to - eye).normalize();
    let right = front.cross(Vec3::Y).normalize();
    let up = right.cross(front);
    let tall = (fov * 0.5).tan();
    let gloss = a.iter().any(|w| w == "gloss");
    let start = std::time::Instant::now();
    let out: Vec<f32> = (rows.start * size.0..rows.end * size.0).into_par_iter().flat_map_iter(|i| {
        let mut r = Rng(0x9e37_79b9_7f4a_7c15 ^ (i as u64 + 1).wrapping_mul(0xbf58_476d_1ce4_e5b9));
        for _ in 0..4 { r.f(); }
        let mut sum = [0f64; OUT];
        for _ in 0..paths {
            let (x, y) = ((i % size.0) as f32 + r.f(), (i / size.0) as f32 + r.f());
            let mut d = (front + right * ((x / size.0 as f32 * 2.0 - 1.0) * tall * size.0 as f32 / size.1 as f32) + up * ((1.0 - y / size.1 as f32 * 2.0) * tall)).normalize();
            let (mut o, mut w, mut soil) = (eye, Vec3::ONE, false);
            let mut near = false;
            for step in 0..=BOUNCES {
                let hit = s.hit(o, d, false);
                let floor = if d.y < -1e-6 && seventy.is_none() { -o.y / d.y } else { f32::MAX };
                let (l, n, colour, through) = match hit {
                    Some((l, j, x)) if l < floor => {
                        let t = &s.tris[j as usize];
                        let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalize_or(Vec3::Y);
                        let (c, p) = s.passes(j, x);
                        if step == 0 { near = t.near }
                        (l, if n.dot(d) > 0.0 { -n } else { n }, c, p)
                    }
                    _ if floor < f32::MAX => { if step > 0 { soil = true } (floor, Vec3::Y, ground, 0.0) }
                    _ => { add(&mut sum, w * over(d) * show, if soil { 5 } else if step <= 1 { 2 } else { 4 }); break }
                };
                let at = o + d * l;
                if step == 0 && near {
                    sum[18] += 1.0;
                    for (k, up_only) in [(20, true), (21, false)] {
                        let mut e = r.round();
                        if up_only { e.y = e.y.abs() }
                        let side = if n.dot(e) > 0.0 { n } else { -n };
                        if s.hit(at + side * 1e-3, e, true).is_none() { sum[k] += 1.0 }
                    }
                }
                if gloss && let Some((l, j, x)) = hit && l < floor {
                    // The way the picture says this spot leans. Right and up on it follow from the corners.
                    let (t, k) = (&s.tris[j as usize], &s.skins[s.tris[j as usize].skin as usize]);
                    let (e, f) = (t.p[1] - t.p[0], t.p[2] - t.p[0]);
                    let mut lean = n;
                    if let Some((right, up)) = picture(&t.uv, e, f) {
                        // Seen from behind, a bump is a dent and leans the other way.
                        let side = if e.cross(f).dot(n) < 0.0 { -1.0 } else { 1.0 };
                        let [x, y] = [0, 1].map(|i| k.turn[x][i] as f32 / 127.0 * t.axes[i] * side);
                        lean = (right * x + up * y + n * (1.0 - x * x - y * y).max(0.05).sqrt()).normalize();
                        if lean.dot(d) > -0.02 { lean = n }
                    }
                    let alpha = (k.rough[x] as f32 / 255.0).max(0.089).powi(2);
                    let (m, mirrors) = facet(lean, d, alpha, &mut r);
                    // The sun is too small to meet by chance.
                    let (nl, nv) = (lean.dot(to_sun), -lean.dot(d));
                    if lux > 0.0 && nl > 0.0 && n.dot(to_sun) > 0.0 && nv > 0.0 && s.hit(at + n * 1e-3, to_sun, true).is_none() {
                        let h = (to_sun - d).normalize();
                        let (nh, a2) = (lean.dot(h), alpha * alpha);
                        let spread = a2 / (std::f32::consts::PI * (nh * nh * (a2 - 1.0) + 1.0).powi(2));
                        let fresnel = MIRROR + (1.0 - MIRROR) * (1.0 - to_sun.dot(h)).clamp(0.0, 1.0).powi(5);
                        add(&mut sum, w * sun * (spread * fresnel * seen(nl, alpha) * seen(nv, alpha) / (4.0 * nv) * show), if soil { 5 } else if step == 0 { 1 } else { 3 });
                    }
                    if r.f() < mirrors {
                        let out = d - m * (2.0 * d.dot(m));
                        if out.dot(n) <= 0.0 || out.dot(lean) <= 0.0 { break }
                        w *= seen(out.dot(lean), alpha);
                        (o, d) = (at + n * 1e-3, out);
                        continue;
                    }
                }
                w *= colour;
                // The sun, straight.
                let cos = n.dot(to_sun);
                let share = if cos > 0.0 { 1.0 - through } else { through };
                if lux > 0.0 && share > 0.0 {
                    let side = if cos > 0.0 { n } else { -n };
                    if s.hit(at + side * 1e-3, to_sun, true).is_none() {
                        if step == 0 && near { sum[19] += 1.0 }
                        let light = w * sun * (cos.abs() * share / std::f32::consts::PI * show);
                        if step == 0 && cos <= 0.0 { for c in 0..3 { sum[22 + c] += light[c] as f64 } }
                        add(&mut sum, light, if soil { 5 } else if step == 0 { 1 } else { 3 });
                    }
                }
                let side = if r.f() < through { -n } else { n };
                (o, d) = (at + side * 1e-3, about(side, &mut r));
                if step > 3 { let keep = w.max_element().clamp(0.05, 1.0); if r.f() > keep { break } w /= keep }
            }
        }
        sum.map(|v| (v / paths as f64) as f32)
    }).collect();
    println!("{:.0} s", start.elapsed().as_secs_f32());
    std::fs::write(&a[0], out.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
}
