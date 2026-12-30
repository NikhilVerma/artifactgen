//! A tree for the distance: three crossed pictures of itself and one from above, with normals, so the sun still turns round it.
use super::{foliage::keep_cover, *};
use crate::rock::bake::bleed;
use rayon::prelude::*;
#[cfg(feature = "job")]
use serde::{Deserialize, Serialize};

/// Colour, normal and surface of one texel, and how far it stands out towards the eye.
pub(super) type Dot = ([u8; 4], [u8; 4], [u8; 4], f32);
// The bark atlas is rectangular. Measure each edge in source texels.
fn picture_mip(t: &Tex, a: Vec2, b: Vec2, px: f32) -> usize {
    let size = Vec2::new(t.size as f32, t.height as f32);
    let span = (a * size).length().max((b * size).length());
    ((span / px.max(0.5)).max(1.).log2() as usize).min(t.mips.len() - 1)
}

/// Do these cut-out cards show bare twigs? Then no texel lets light through, and `picture` turns the round side of each twig to the eye.
fn bare_twigs(t: &PbrTextures) -> bool {
    t.orm.mips[0].iter().skip(3).step_by(4).all(|a| *a == 0)
}
/// The normal of a round twig on a flat card, as `twig.wesl` has it. `across` is what the normal map says beside the normal `n` of the card.
/// The way a slanting twig runs is only near, for the picture is not stretched alike both ways.
fn twig_normal(across: Vec3, n: Vec3, tangent: Vec3, eye: Vec3) -> Vec3 {
    let s = (across.length() / 0.9).min(0.98);
    let along = n.cross(if s > 0.1 { across } else { tangent }).normalize_or(Vec3::Y);
    let to_eye = (eye - along * eye.dot(along)).normalize_or(n);
    let side = along.cross(to_eye);
    side * if side.dot(across) < 0.0 { -s } else { s } + to_eye * (1.0 - s * s).sqrt()
}
/// How many pixels show a leaf, seen from three sides at half the size of the first change of level on a screen of 1080 lines. For a tree of height `h`.
pub(super) fn green(leaves: &MeshData, tex: &PbrTextures, h: f32) -> usize {
    (0..3).map(|k| {
        let (sin, cos) = (k as f32 * std::f32::consts::PI / 3.).sin_cos();
        let view = (Vec3::new(cos, 0., -sin), Vec3::Y, Vec3::new(sin, 0., cos));
        // Twigs let no light through, leaves do.
        picture(&[(leaves, tex)], view, Vec2::new(0., h * 0.5), Vec2::splat(h * 0.6), 512, 0., true).iter().filter(|d| d.0[3] > 0 && d.2[3] > 40).count()
    }).sum()
}
/// `picture` from the front, for tests elsewhere.
#[cfg(test)]
pub(super) fn look(parts: &[(&MeshData, &PbrTextures)], view: (Vec3, Vec3, Vec3), mid: Vec2, reach: Vec2, n: usize) -> Vec<Dot> { picture(parts, view, mid, reach, n, 0., true) }

#[test]
fn rectangular_mip_uses_both_dimensions() {
    let t = Tex::new(256, 156, TexKind::Linear, vec![0; 256 * 156 * 4]);
    assert_eq!(picture_mip(&t, Vec2::Y, Vec2::ZERO, 64.), 1);
    assert_eq!(picture_mip(&t, Vec2::ZERO, Vec2::X, 64.), 2);
}

/// What an open lower half is in the alpha of a turning picture's normals.
const LOWER: f32 = 0.9;
/// Draws the parts into `n` x `n` texels, without perspective. The view is right, up and towards the eye; `mid` and `reach` frame it in metres.
/// `true_sides` keeps the back of a leaf dark, as a renderer shows it. Otherwise every normal turns to the eye, for cards seen from both sides.
#[allow(clippy::too_many_arguments)]
fn picture(parts: &[(&MeshData, &PbrTextures)], (x, y, z): (Vec3, Vec3, Vec3), mid: Vec2, reach: Vec2, n: usize, rim: f32, true_sides: bool) -> Vec<Dot> {
    let mut out: Vec<Dot> = vec![([0; 4], [128, 128, 255, if true_sides { to_u8(LOWER) } else { 255 }], [255, 200, 0, 0], f32::MIN); n * n];
    let s = n as f32 * 0.5 - rim;
    for (m, t) in parts {
        let leafy = t.albedo.mips[0].iter().skip(3).step_by(4).take(4096).any(|a| *a < 128);
        let twigs = leafy && bare_twigs(t);
        let to = |p: Vec3| Vec3::new((p.dot(x) - mid.x) / reach.x * s + n as f32 * 0.5, n as f32 * 0.5 - (p.dot(y) - mid.y) / reach.y * s, p.dot(z));
        for i in m.idx.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| i[k] as usize);
            let q = v.map(|v| to(m.pos[v]));
            let area = (q[1] - q[0]).truncate().perp_dot((q[2] - q[0]).truncate());
            if area.abs() < 1e-6 { continue }
            let back = true_sides && leafy && (m.pos[v[1]] - m.pos[v[0]]).cross(m.pos[v[2]] - m.pos[v[0]]).dot(z) < 0.0;
            let (a, b) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
            let l = picture_mip(&t.albedo, m.uv[v[0]] - m.uv[v[1]], m.uv[v[0]] - m.uv[v[2]], (b - a).truncate().length());
            let read = |t: &Tex, uv: Vec2| { let l = l.min(t.mips.len() - 1); let (w, h) = (((t.size >> l).max(1)) as f32, ((t.height >> l).max(1)) as f32); let o = ((uv.y.rem_euclid(1.0) * h) as usize).min(h as usize - 1) * w as usize + ((uv.x.rem_euclid(1.0) * w) as usize).min(w as usize - 1); std::array::from_fn::<u8, 4, _>(|c| t.mips[l][o * 4 + c]) };
            for py in (a.y.floor().max(0.0) as usize)..=(b.y.ceil().min(n as f32 - 1.0).max(0.0) as usize) {
                for px in (a.x.floor().max(0.0) as usize)..=(b.x.ceil().min(n as f32 - 1.0).max(0.0) as usize) {
                    let c = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
                    let w0 = (q[1].truncate() - c).perp_dot(q[2].truncate() - c) / area;
                    let w1 = (q[2].truncate() - c).perp_dot(q[0].truncate() - c) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 { continue }
                    let depth = q[0].z * w0 + q[1].z * w1 + q[2].z * w2;
                    let o = &mut out[py * n + px];
                    if depth <= o.3 { continue }
                    let uv = m.uv[v[0]] * w0 + m.uv[v[1]] * w1 + m.uv[v[2]] * w2;
                    let col = read(&t.albedo, uv);
                    if col[3] < 128 { continue }
                    let nn = (m.nrm[v[0]] * w0 + m.nrm[v[1]] * w1 + m.nrm[v[2]] * w2).normalize_or(z);
                    let tt = m.tan[v[0]];
                    let nm = read(&t.normal, uv).map(|v| v as f32 / 127.5 - 1.0);
                    let bi = nn.cross(tt.truncate()) * tt.w;
                    let mut d = (tt.truncate() * nm[0] + bi * nm[1] + nn * nm[2].max(0.2)).normalize_or(nn);
                    if back { d = -d }
                    if twigs { d = twig_normal(tt.truncate() * nm[0] + bi * nm[1], nn, tt.truncate(), z) }
                    if !true_sides && d.dot(z) < 0.0 { d -= z * d.dot(z) * 1.8 }
                    let d = d.normalize_or(z);
                    let e = Vec3::new(d.dot(x), d.dot(y), d.dot(z)) * 0.5 + 0.5;
                    let r = read(&t.orm, uv);
                    // Deep in the crown it is dark.
                    let mean = |f: &dyn Fn(usize) -> f32| f(v[0]) * w0 + f(v[1]) * w1 + f(v[2]) * w2;
                    let above = |i: usize| m.aux.get(i).map_or(1.0, |a| a.y);
                    let sky = mean(&above);
                    // The lower half goes where a normal has no use for it, and keeps below the 1 that older pictures have there.
                    let low = if true_sides { to_u8(r[0] as f32 / 255.0 * mean(&|i| m.below.get(i).copied().unwrap_or(above(i))).clamp(0.0, 1.0) * LOWER) } else { 255 };
                    *o = ([col[0], col[1], col[2], 255], [to_u8(e.x), to_u8(e.y), to_u8(e.z), low], [to_u8(r[0] as f32 / 255.0 * sky), r[1], 0, if leafy { r[3] } else { 0 }], depth);
                }
            }
        }
    }
    out
}

pub struct FarTree {
    /// Six triangles. Draw them double sided with an alpha cut at one half.
    pub mesh: MeshData,
    /// One more card with the view from above, for cameras that fly.
    pub above: MeshData,
    pub tex: PbrTextures,
}
impl FarTree {
    /// Draws the parts from three sides and from above into one texture. Anything works, not only trees.
    pub fn draw(parts: &[(&MeshData, &PbrTextures)], size: u32, give: &dyn Fn(Vec3) -> f32) -> FarTree {
        let n = size.next_power_of_two().clamp(128, 4096) as usize;
        let half = n / 2;
        let (lo, hi) = parts.iter().filter(|p| !p.0.pos.is_empty()).map(|p| p.0.bounds()).fold((Vec3::MAX, Vec3::MIN), |(a, b), c| (a.min(c.0), b.max(c.1)));
        let (y0, y1) = (lo.y, hi.y + (hi.y - lo.y) * 0.01);
        // Right, up and towards the eye.
        let views: Vec<(Vec3, Vec3, Vec3)> = (0..3).map(|k| { let a = k as f32 * std::f32::consts::PI / 3.0; let x = Vec3::new(a.cos(), 0.0, a.sin()); (x, Vec3::Y, x.cross(Vec3::Y)) }).chain([(Vec3::X, Vec3::NEG_Z, Vec3::Y)]).collect();
        // As wide as the widest view, so a lopsided crown is not cut at a slant.
        let reach = parts.iter().flat_map(|p| &p.0.pos).flat_map(|q| views[..3].iter().map(|v| q.dot(v.0).abs())).fold(0f32, f32::max);
        let wide = [lo.x, hi.x, lo.z, hi.z].iter().fold(reach, |a, v| a.max(v.abs())) * 1.03;
        // The one from above lies apart: seen from the side it would draw a line through the crown.
        let pictures: Vec<Vec<Dot>> = views.par_iter().enumerate().map(|(k, v)| {
            let (cy, sy) = if k == 3 { (0.0, wide) } else { ((y0 + y1) * 0.5, (y1 - y0) * 0.5) };
            // One texel of rim stays empty.
            picture(parts, *v, Vec2::new(0.0, cy), Vec2::new(wide, sy), half, 1.5, false)
        }).collect();
        let dot = |i: usize| { let (x, y) = (i % n, i / n); &pictures[y / half * 2 + x / half][y % half * half + x % half] };
        let mut maps = [vec![0u8; n * n * 4], vec![0u8; n * n * 4], vec![0u8; n * n * 4]];
        let mut full: Vec<bool> = (0..n * n).map(|i| dot(i).3 > f32::MIN).collect();
        let cut = full.clone();
        for i in 0..n * n {
            let d = dot(i);
            for (m, v) in maps.iter_mut().zip([d.0, d.1, d.2]) { m[i * 4..i * 4 + 4].copy_from_slice(&v) }
        }
        let [a, b, c] = &mut maps;
        bleed(&mut [a, b, c], &mut full, n);
        a.chunks_exact_mut(4).zip(&cut).for_each(|(t, c)| t[3] = if *c { 255 } else { 0 });
        let [a, b, c] = maps;
        let s = n as u32;
        let mut albedo = Tex::new(s, s, TexKind::Color, a);
        keep_cover(&mut albedo);
        let (mut mesh, mut above) = (MeshData::default(), MeshData::default());
        let rim = 1.5 / half as f32;
        for (k, (x, y, z)) in views.iter().enumerate() {
            let mesh = if k == 3 { &mut above } else { &mut mesh };
            let first = mesh.pos.len() as u32;
            for (u, v) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let p = *x * (u * 2.0 - 1.0) * wide + if k == 3 { Vec3::Y * lerp(y0, y1, 0.62) + *y * (v * 2.0 - 1.0) * wide } else { Vec3::Y * lerp(y0, y1, v) };
                let uv = Vec2::new((k % 2) as f32 + lerp(rim, 1.0 - rim, u), (k / 2) as f32 + lerp(1.0 - rim, rim, v)) * 0.5;
                mesh.push(p, *z, uv, x.extend(1.0), Vec2::new(give(Vec3::Y * p.y), 1.0));
            }
            mesh.idx.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        }
        FarTree { mesh, above, tex: PbrTextures { albedo, normal: Tex::new(s, s, TexKind::Normal, b), orm: Tex::new(s, s, TexKind::Linear, c) } }
    }
}

/// How many views lie along each side of a `Turning` picture.
pub const TURNS: u32 = 8;
/// The same tree as one card that turns to whoever looks at it: a camera, or the sun when it draws shadows.
/// It is drawn from 64 sides over the upper half of the sky, with normals and depth but no light, so any sun may shine on it.
///
/// Views lie on a grid. For the view at column i and row j: `a = i / 7 * 2 - 1`, `b = j / 7 * 2 - 1`, `x = (a + b) / 2`, `z = (a - b) / 2`,
/// towards the eye is `normalize(x, 1 - |x| - |z|, z)`, right is `normalize(eye.z, 0, -eye.x)` and up is `eye x right`.
/// A view shows `wide` to each side, and `tall * cos + wide * sin` up and down, where `sin` is `eye.y`. The outer `RIM` of it is empty.
#[cfg_attr(feature = "job", derive(Serialize, Deserialize))]
#[derive(Clone)]
pub struct Turning {
    /// Colour with a cut at one half. Normals seen from each view, with a real z: the back of a leaf points away. Their alpha is 0.9 times the open share of the lower half, or 1 in older pictures, which
    /// know only one share. Red of the packed map is sky light from the upper half, green roughness, alpha light let through,
    /// and blue is depth: 0 to 1 from `-(wide * cos + tall * sin)` to plus that, towards the eye, counted from `centre`.
    /// The packed map has half the size of the others. All three come as BC7; `Tex::unpack` gives plain colours for a device that cannot read that.
    pub tex: PbrTextures,
    pub centre: Vec3,
    /// Half the width and half the height of the tree, in metres.
    pub wide: f32,
    pub tall: f32,
    /// How far the top moves in full wind, in metres. The foot stands still.
    pub give: f32,
    /// Draw it from this many metres on, instead of the levels.
    pub from: f32,
    /// Where the picture casts the sun's shadow on real leaves, move it nearer to the sun by this share of `wide`, 0 to 1; what is no number counts as 0. The picture is a skin,
    /// and real leaves also stand in front of it. Once only the picture shows, let it fade out over a third of `from`.
    pub nearer: f32,
    /// Light each place of the size of a leaf by a direction of its own, as leaves lie every which way. The picture knows only the soft direction of
    /// the crown.
    pub every_way: bool,
}
impl Turning {
    /// Share of a view left empty on each side, so neighbours do not run into each other in the distance.
    pub const RIM: f32 = 6.0 / 256.0;
    /// Right, up and towards the eye.
    fn view(i: u32, j: u32) -> (Vec3, Vec3, Vec3) {
        let [a, b] = [i, j].map(|v| v as f32 / (TURNS - 1) as f32 * 2.0 - 1.0);
        let (x, z) = ((a + b) * 0.5, (a - b) * 0.5);
        let eye = Vec3::new(x, 1.0 - x.abs() - z.abs(), z).normalize();
        let right = Vec3::new(eye.z, 0.0, -eye.x).normalize();
        (right, eye.cross(right), eye)
    }
    /// `size` is the width of the whole colour texture.
    pub fn draw(parts: &[(&MeshData, &PbrTextures)], size: u32, give: f32, from: f32) -> Turning {
        let n = size.next_power_of_two().clamp(512, 4096) as usize;
        let t = n / TURNS as usize;
        // The frame holds all of it, down to the lowest wood: a tree on a slope needs that on its downhill side.
        let all = || parts.iter().flat_map(|p| &p.0.pos);
        let wide = all().map(|p| p.x.hypot(p.z)).fold(0.05, f32::max) * 1.01;
        let (y0, y1) = all().fold((0f32, 0.05f32), |(a, b), p| (a.min(p.y), b.max(p.y)));
        let (centre, tall) = (Vec3::Y * (y0 + y1) * 0.5, (y1 - y0) * 0.505);
        let pictures: Vec<Vec<Dot>> = (0..TURNS * TURNS).into_par_iter().map(|k| {
            let v = Turning::view(k % TURNS, k / TURNS);
            let (sin, cos) = (v.2.y, (1.0 - v.2.y * v.2.y).max(0.0).sqrt());
            let deep = wide * cos + tall * sin;
            let mut p = picture(parts, v, Vec2::new(0.0, centre.dot(v.1)), Vec2::new(wide, tall * cos + wide * sin), t, Self::RIM * t as f32, true);
            for d in p.iter_mut().filter(|d| d.3 > f32::MIN) { d.2[2] = to_u8((d.3 - centre.dot(v.2)) / deep * 0.5 + 0.5) }
            // Beside the tree the nearest texel goes on, within this view only.
            let mut full: Vec<bool> = p.iter().map(|d| d.3 > f32::MIN).collect();
            let mut maps = [vec![0u8; t * t * 4], vec![0u8; t * t * 4], vec![0u8; t * t * 4]];
            for (i, d) in p.iter().enumerate() { for (m, v) in maps.iter_mut().zip([d.0, d.1, d.2]) { m[i * 4..i * 4 + 4].copy_from_slice(&v) } }
            let [a, b, c] = &mut maps;
            bleed(&mut [a, b, c], &mut full, t);
            for (i, d) in p.iter_mut().enumerate() {
                let get = |m: &[u8]| std::array::from_fn::<u8, 4, _>(|c| m[i * 4 + c]);
                (d.0, d.1, d.2) = (get(&maps[0]), get(&maps[1]), get(&maps[2]));
                d.0[3] = if d.3 > f32::MIN { 255 } else { 0 };
            }
            p
        }).collect();
        let map = |k: usize| (0..n * n).flat_map(|i| { let (x, y) = (i % n, i / n); let d = &pictures[y / t * TURNS as usize + x / t][y % t * t + x % t]; [d.0, d.1, d.2][k] }).collect::<Vec<u8>>();
        let half = |kind, base| { let mut t = Tex::new(n as u32, n as u32, kind, base); t.mips.remove(0); (t.size, t.height) = (t.size / 2, t.height / 2); t };
        let mut albedo = Tex::new(n as u32, n as u32, TexKind::Color, map(0));
        keep_cover(&mut albedo);
        let mut tex = PbrTextures { albedo, normal: Tex::new(n as u32, n as u32, TexKind::Normal, map(1)), orm: half(TexKind::Linear, map(2)) };
        // The normals need all three numbers, so this is not `PbrTextures::compress`.
        for t in [&mut tex.albedo, &mut tex.normal, &mut tex.orm] { t.compress(TexFormat::Bc7) }
        Turning { tex, centre, wide, tall, give, from, nearer: 0.0, every_way: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec4;

    #[test]
    fn a_far_picture_keeps_both_shares() {
        let fill = |t: [u8; 4]| t.repeat(64 * 64);
        let tex = PbrTextures { albedo: Tex::new(64, 64, TexKind::Color, fill([90, 120, 60, 255])), normal: Tex::new(64, 64, TexKind::Normal, fill([128, 128, 255, 255])), orm: Tex::new(64, 64, TexKind::Linear, fill([255, 200, 0, 0])) };
        let mut m = MeshData::default();
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 2.0), (-1.0, 2.0)] { m.push(Vec3::new(x, y, 0.0), Vec3::Z, Vec2::new(0.5, 0.5), Vec4::new(1.0, 0.0, 0.0, 1.0), Vec2::new(0.0, 0.2 + 0.3 * (x + 1.0))); }
        m.idx = vec![0, 1, 2, 0, 2, 3];
        m.below = m.aux.iter().map(|a| 1.0 - a.y).collect();
        let look = |m: &MeshData| {
            let mut t = Turning::draw(&[(m, &tex)], 1024, 0.0, 1.0).tex;
            t.normal.unpack();
            t.orm.unpack();
            t
        };
        // The view from the front lies at the lower left of the grid. Its middle holds the mean of the corners, not the first one.
        let t = look(&m);
        let at = |t: &Tex, level: usize, k: usize| { let n = t.size as usize >> level; let v = n / TURNS as usize; let (i, j) = (0..TURNS * TURNS).map(|k| (k % TURNS, k / TURNS)).max_by(|a, b| Turning::view(a.0, a.1).2.z.total_cmp(&Turning::view(b.0, b.1).2.z)).unwrap(); t.mips[level][((j as usize * v + v / 2) * n + i as usize * v + v / 2) * 4 + k] as f32 / 255.0 };
        for level in 0..4 {
            let (above, below) = (at(&t.orm, level, 0), at(&t.normal, level + 1, 3) / LOWER);
            assert!((above - 0.5).abs() < 0.05 && (below - 0.5).abs() < 0.05, "level {level}: {above:.2} above, {below:.2} below");
        }
        // Wide open below must not read as an older picture, on no level.
        m.below = vec![1.0; 4];
        let t = look(&m);
        for (l, mip) in t.normal.mips.iter().enumerate() { assert!(mip.iter().skip(3).step_by(4).all(|a| (*a as f32 / 255.0) < 0.95), "level {l} reads as old") }
    }
}
