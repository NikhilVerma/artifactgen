//! Lighter stand-ins for a tuft of moss. A real cushion has thousands of leaves, and most of them hide behind others.
use crate::util::*;
use crate::{MeshData, PbrTextures, Tex, TexKind};
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;

/// What one pixel of a picture sees: the triangle and the spot on it.
type Seen = Option<(u32, Vec3)>;
/// A flat picture of a mesh, seen along `-eye`. It covers `mid` and `half` metres to each side.
fn picture(m: &MeshData, right: Vec3, down: Vec3, eye: Vec3, mid: Vec3, half: f32, size: usize) -> Vec<Seen> {
    let mut out = vec![None; size * size];
    let mut near = vec![f32::MIN; size * size];
    let k = size as f32 / (2.0 * half);
    for (i, t) in m.idx.chunks_exact(3).enumerate() {
        let p = [0, 1, 2].map(|j| m.pos[t[j] as usize] - mid);
        let q = p.map(|p| Vec2::new((p.dot(right) + half) * k - 0.5, (p.dot(down) + half) * k - 0.5));
        let deep = p.map(|p| p.dot(eye));
        let d = (q[1] - q[0]).perp_dot(q[2] - q[0]);
        if d.abs() < 1e-9 { continue }
        let (lo, hi) = (q[0].min(q[1]).min(q[2]).ceil().max(Vec2::ZERO), q[0].max(q[1]).max(q[2]).floor().min(Vec2::splat(size as f32 - 1.0)));
        for y in lo.y as i64..=hi.y as i64 { for x in lo.x as i64..=hi.x as i64 {
            let o = Vec2::new(x as f32, y as f32);
            let (a, b) = ((q[1] - o).perp_dot(q[2] - o) / d, (q[2] - o).perp_dot(q[0] - o) / d);
            let w = Vec3::new(a, b, 1.0 - a - b);
            let z = deep[0] * w.x + deep[1] * w.y + deep[2] * w.z;
            let at = y as usize * size + x as usize;
            if w.min_element() >= -1e-4 && z > near[at] { near[at] = z; out[at] = Some((i as u32, w)) }
        } }
    }
    out
}
/// Which leaf each triangle belongs to: triangles that share a corner are one leaf.
fn leaves(m: &MeshData) -> Vec<u32> {
    let mut up: Vec<u32> = (0..m.pos.len() as u32).collect();
    fn top(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i { up[i as usize] = up[up[i as usize] as usize]; i = up[i as usize] }
        i
    }
    for t in m.idx.chunks_exact(3) { for k in 1..3 { let (a, b) = (top(&mut up, t[0]), top(&mut up, t[k])); up[a.max(b) as usize] = a.min(b) } }
    m.idx.chunks_exact(3).map(|t| top(&mut up, t[0])).collect()
}
/// Drops whole leaves until no more than `most` triangles are left, those first that show least from any side a player can stand on.
pub(super) fn thin(m: &MeshData, most: usize) -> MeshData {
    if m.tris() <= most { return m.clone() }
    let of = leaves(m);
    let (lo, hi) = m.bounds();
    let (mid, half) = ((lo + hi) * 0.5, (hi - lo).length() * 0.5);
    let mut shows = vec![0u32; m.pos.len()];
    for k in 0..13 {
        let (turn, high) = if k == 0 { (0.0, 1.55f32) } else { ((k % 6) as f32 * 1.047 + if k > 6 { 0.5 } else { 0.0 }, if k > 6 { 0.35 } else { 0.95 }) };
        let eye = Vec3::new(turn.cos() * high.cos(), high.sin(), turn.sin() * high.cos());
        let right = eye.cross(Vec3::Y).normalize();
        for (t, _) in picture(m, right, eye.cross(right), eye, mid, half, 224).into_iter().flatten() { shows[of[t as usize] as usize] += 1 }
    }
    let mut size = vec![0u32; m.pos.len()];
    for l in &of { size[*l as usize] += 1 }
    let mut order: Vec<u32> = (0..m.pos.len() as u32).filter(|l| shows[*l as usize] > 0).collect();
    order.sort_by(|a, b| {
        let worth = |l: u32| shows[l as usize] as f32 / size[l as usize] as f32;
        worth(*b).total_cmp(&worth(*a)).then(a.cmp(b))
    });
    let (mut keep, mut left) = (vec![false; m.pos.len()], most);
    for l in order {
        let n = size[l as usize] as usize;
        if n <= left { keep[l as usize] = true; left -= n }
    }
    let mut out = MeshData::default();
    let mut new = vec![u32::MAX; m.pos.len()];
    for (t, l) in m.idx.chunks_exact(3).zip(&of) {
        if !keep[*l as usize] { continue }
        for v in t {
            let i = *v as usize;
            if new[i] == u32::MAX { new[i] = out.push(m.pos[i], m.nrm[i], m.uv[i], m.tan[i], m.aux.get(i).copied().unwrap_or(Vec2::Y)) }
            out.idx.push(new[i]);
        }
    }
    out
}
/// How open each spot of a picture lies between the leaves around it, 0..1, from how far they rise over it. `step`: metres a pixel spans.
fn open(m: &MeshData, seen: &[Seen], eye: Vec3, size: usize, step: f32) -> Vec<f32> {
    let deep: Vec<f32> = seen.iter().map(|s| s.map_or(f32::MIN, |(t, w)| (0..3).map(|k| m.pos[m.idx[t as usize * 3 + k] as usize].dot(eye) * w[k]).sum())).collect();
    (0..size * size).into_par_iter().map(|o| {
        if seen[o].is_none() { return 1.0 }
        let mut sum = 0.0;
        for k in 0..12 {
            let (s, c) = (k as f32 * std::f32::consts::TAU / 12.0).sin_cos();
            // The highest rise over the horizon this way, over the next centimetre and a half.
            let mut rise = 0f32;
            for far in [0.0008f32, 0.0016, 0.003, 0.005, 0.009, 0.015] {
                let (x, y) = ((o % size) as f32 + c * far / step, (o / size) as f32 + s * far / step);
                if x < 0.0 || y < 0.0 || x >= size as f32 || y >= size as f32 { break }
                let d = deep[y as usize * size + x as usize];
                if d > f32::MIN { rise = rise.max((d - deep[o]) / far) }
            }
            // The share of an even sky that is left above that rise.
            sum += 1.0 / (1.0 + rise * rise);
        }
        sum / 12.0
    }).collect()
}
/// Pixels along one side of a tuft's picture, and how many finer ones make up each.
const SIDE: usize = 128;
const FINE: usize = 3;
/// Metres that one pixel of the screen covers where the light tuft takes over.
const PIXEL: f32 = 0.0009;
/// Share of the light through a leaf that leaves the cushion again.
const OUT: f32 = 0.25;
/// Quads along one side of a light tuft.
const GRID: usize = 8;
/// Upright pictures that stand in a light tuft, across and along, each with a front and a back.
const CARDS: usize = 2;
/// How far they stand apart, as a share of half the tuft's width.
const APART: f32 = 0.52;
/// Tufts of about 120 triangles: a small relief with the shape of the cushion, and a few upright pictures for its ragged outline, all cut
/// out by alpha. One set of maps serves four of them at most, baked from the leaves: colour, normal, roughness and how much sky a spot
/// sees, which `aux.y` and red share between them: use both. No light is in the colour. Draw front faces only.
pub(super) fn light(tufts: &[&MeshData], tex: &PbrTextures) -> (Vec<MeshData>, super::overgrown::LightMaps) {
    assert!(tufts.len() <= 4, "one picture has room for four tufts");
    // A leaf is a few pixels on the screen, so a graphics card reads its picture from a small copy. The same copy is read here, or the
    // light tuft gets a brighter green than the full one.
    let read = |t: &Tex, uv: Vec2, small: usize| -> [f32; 4] {
        let small = small.min(t.mips.len() - 1);
        let (wide, high) = ((t.size >> small).max(1), (t.height >> small).max(1));
        let w = |v: f32, n: u32| ((v - v.floor()) * n as f32).min(n as f32 - 1.0) as usize;
        let o = (w(uv.y, high) * wide as usize + w(uv.x, wide)) * 4;
        let c = &t.mips[small][o..o + 4];
        let rgb = if t.srgb { hex((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32) } else { Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0 };
        [rgb.x, rgb.y, rgb.z, c[3] as f32 / 255.0]
    };
    struct Dot { cover: f32, color: Vec3, normal: Vec3, rough: f32, through: f32, sky: f32, high: f32 }
    // Seen from above in the upper half, from the side in the lower.
    let (wide, tall) = (SIDE * 2, SIDE * 4);
    let (mut al, mut no, mut or) = (vec![0u8; wide * tall * 4], vec![0u8; wide * tall * 4], vec![0u8; wide * tall * 4]);
    let mut meshes = vec![];
    let mut sky = vec![];
    let mut out = (0.0, 0.0);
    for (n, m) in tufts.iter().enumerate() {
        let (lo, hi) = m.bounds();
        let half = lo.x.abs().max(hi.x).max(lo.z.abs()).max(hi.z) * 1.04;
        let big = SIDE * FINE;
        let above_seen = picture(m, Vec3::X, Vec3::Z, Vec3::Y, Vec3::ZERO, half, big);
        // Its foot is a little above the lower rim of the picture.
        let mid = half * 0.96;
        let beside_seen = picture(m, Vec3::X, Vec3::NEG_Y, Vec3::Z, Vec3::Y * mid, half, big);
        let step = 2.0 * half / big as f32;
        let look = |seen: &[Seen], eye: Vec3, open: Vec<f32>| -> Vec<Dot> { (0..SIDE * SIDE).into_par_iter().map(|o| {
            let mut d = Dot { cover: 0.0, color: Vec3::ZERO, normal: Vec3::ZERO, rough: 0.0, through: 0.0, sky: 0.0, high: 0.0 };
            for j in 0..FINE * FINE {
                let at = (o / SIDE * FINE + j / FINE) * big + o % SIDE * FINE + j % FINE;
                let Some((t, w)) = seen[at] else { continue };
                let v = [0, 1, 2].map(|k| m.idx[t as usize * 3 + k] as usize);
                let uv = m.uv[v[0]] * w.x + m.uv[v[1]] * w.y + m.uv[v[2]] * w.z;
                let nrm = (m.nrm[v[0]] * w.x + m.nrm[v[1]] * w.y + m.nrm[v[2]] * w.z).normalize_or(Vec3::Y);
                let (e, g) = (m.uv[v[1]] - m.uv[v[0]], m.uv[v[2]] - m.uv[v[0]]);
                let real = (m.pos[v[1]] - m.pos[v[0]]).cross(m.pos[v[2]] - m.pos[v[0]]).length().max(1e-12);
                let small = ((e.perp_dot(g).abs() * (tex.albedo.size * tex.albedo.height) as f32 / real).sqrt() * PIXEL).max(1.0).log2().round() as usize;
                let (c, r) = (read(&tex.albedo, uv, small), read(&tex.orm, uv, small));
                d.cover += 1.0;
                // Engines reflect what does not go through. Here that light stays in the cushion instead, so the colour takes it up.
                d.color += Vec3::new(c[0], c[1], c[2]) * (1.0 - r[3]) / (1.0 - r[3] * OUT);
                d.normal += if nrm.dot(eye) < 0.0 { -nrm } else { nrm };
                d.rough += r[1];
                // What comes through a leaf in a cushion lands on the next one. Only a little finds its way out.
                d.through += r[3] * OUT;
                // The leaves know the shade of the cushion already, so the gaps between them count only where they are darker still.
                d.sky += open[at].min(m.aux.get(v[0]).map_or(1.0, |_| m.aux[v[0]].y * w.x + m.aux[v[1]].y * w.y + m.aux[v[2]].y * w.z));
                d.high += m.pos[v[0]].y * w.x + m.pos[v[1]].y * w.y + m.pos[v[2]].y * w.z;
            }
            if d.cover > 0.0 {
                let k = 1.0 / d.cover;
                (d.color, d.normal, d.rough, d.through, d.sky, d.high) = (d.color * k, d.normal * k, d.rough * k, d.through * k, d.sky * k, d.high * k);
            }
            d.cover /= (FINE * FINE) as f32;
            d
        }).collect() };
        let (mut dots, mut side) = (
            look(&above_seen, Vec3::Y, open(m, &above_seen, Vec3::Y, big, step)),
            // An upright picture is looked at from above as well, where its rim stands out of the relief. So its leaves turn to an eye a
            // little above, and see as much sky as the leaves say. Gaps seen from the side say nothing about the sky overhead: counted
            // here, they made the rims a net of dark lines under a cloudy sky.
            look(&beside_seen, Vec3::new(0.0, 0.42, 0.91), vec![1.0; big * big]),
        );
        // Leaves on one side lean every way. Seen from there, all of them turn to the eye, and as a whole they would catch the sun like a
        // wall. So the lean that they share comes off, and the lean of each against the others stays.
        for dots in [&mut dots, &mut side] {
            let (s, w) = dots.iter().fold((Vec3::ZERO, 0.0), |(s, w), d| (s + d.normal * d.cover, w + d.cover));
            let lean = s / f32::max(w, 1e-6) * Vec3::new(1.0, 0.0, 1.0);
            dots.iter_mut().filter(|d| d.cover > 0.0).for_each(|d| d.normal -= lean);
        }
        // The rim of an upright picture stands right in front of the relief. Under a cloudy sky the eye sees every difference there as a
        // line. So the rim gets as bright as the relief along the lines where the uprights stand.
        let mean = |all: &mut dyn Iterator<Item = &Dot>| { let (s, w) = all.filter(|d| d.cover >= 0.5).fold((0.0, 0.0), |(s, w), d| (s + d.color.y * d.sky * (0.5 + 0.5 * d.normal.y.clamp(0.0, 1.0)), w + 1.0)); s / f32::max(w, 1.0) };
        let rim = mean(&mut (0..SIDE).flat_map(|x| (0..SIDE).map(move |y| y * SIDE + x).filter(|o| side[*o].cover >= 0.5).take(6).collect::<Vec<_>>()).map(|o| &side[o]));
        let line = |k: usize| ((1.0 + ((k as f32) - (CARDS - 1) as f32 * 0.5) * APART) * 0.5 * SIDE as f32) as usize;
        let behind = mean(&mut (0..CARDS).flat_map(|k| (0..SIDE).flat_map(move |x| [line(k) * SIDE + x, x * SIDE + line(k)])).map(|o| &dots[o]));
        let even = if rim > 0.0 && behind > 0.0 { (behind / rim).clamp(0.4, 1.3) } else { 1.0 };
        side.iter_mut().for_each(|d| d.sky = (d.sky * even).min(1.0));
        // How much sky a spot sees goes to two places: what a whole picture has in common to `aux`, the rest to red. An engine that dims
        // the shine by its own occlusion alone still hears of the first.
        let [above, beside] = [&mut dots, &mut side].map(|dots| {
            let (s, w) = dots.iter().fold((0.0, 0.0), |(s, w), d| (s + d.sky * d.cover, w + d.cover));
            let most = (1.5 * s / f32::max(w, 1e-6)).clamp(0.05, 1.0);
            dots.iter_mut().for_each(|d| d.sky = (d.sky / most).min(1.0));
            most
        });
        sky.push([above, beside]);
        for d in dots.iter().chain(&side) { out = (out.0 + d.through * d.cover, out.1 + d.cover) }
        let whole = |f: fn(&Dot) -> Vec3| { let (s, w) = dots.iter().fold((Vec3::ZERO, 0.0), |(s, w), d| (s + f(d) * d.cover, w + d.cover)); s / w.max(1e-6) };
        let (color, more) = (whole(|d| d.color), whole(|d| Vec3::new(d.rough, d.through, d.sky)));
        // The relief. Its corners take the height of the leaves around them, and sink to the ground where there are none.
        let mut mesh = MeshData::default();
        let cell = SIDE as f32 / GRID as f32;
        for j in 0..=GRID { for i in 0..=GRID {
            let c = Vec2::new(i as f32, j as f32) * cell;
            let (mut w, mut high, mut all) = (0.0, 0.0, 0.0);
            let from = |v: f32| (v - cell * 0.6).max(0.0) as usize;
            let to = |v: f32| ((v + cell * 0.6) as usize).min(SIDE);
            for y in from(c.y)..to(c.y) { for x in from(c.x)..to(c.x) {
                let d = &dots[y * SIDE + x];
                (w, high, all) = (w + d.cover, high + d.high * d.cover, all + 1.0);
            } }
            let y = high / f32::max(w, 1e-6) * smoothstep(0.05, 0.5, w / f32::max(all, 1.0));
            let uv = (Vec2::new((n % 2) as f32, (n / 2) as f32) + c / SIDE as f32) * Vec2::new(0.5, 0.25);
            let at = (c / SIDE as f32 * 2.0 - 1.0) * half;
            // The normals of the leaves are in the map, so the relief itself looks straight up.
            mesh.push(Vec3::new(at.x, y, at.y), Vec3::Y, uv, Vec4::new(1.0, 0.0, 0.0, 1.0), Vec2::new(0.0, above));
        } }
        for j in 0..GRID { for i in 0..GRID {
            let c = SIDE / GRID;
            if !(0..c * c).any(|k| dots[(j * c + k / c) * SIDE + i * c + k % c].cover >= 0.5) { continue }
            let a = (j * (GRID + 1) + i) as u32;
            let (b, d, e) = (a + 1, a + GRID as u32 + 1, a + GRID as u32 + 2);
            mesh.idx.extend([a, d, b, b, d, e]);
        } }
        mesh.face_normals();
        // The upright pictures. Their normals are in the map as well, so they take the light as the relief does.
        let top = (side.iter().position(|d| d.cover >= 0.5).unwrap_or(0) / SIDE) as f32 / SIDE as f32;
        for k in 0..CARDS * 2 {
            let along = if k < CARDS { Vec3::X } else { Vec3::Z };
            let out = along.cross(Vec3::Y);
            let off = out * half * ((k % CARDS) as f32 - (CARDS - 1) as f32 * 0.5) * APART;
            for back in [false, true] {
                // Seen from behind, the picture runs the other way.
                let along = if back { -along } else { along };
                let at = [(0.0, top), (1.0, top), (0.0, 0.98), (1.0, 0.98)].map(|(u, v): (f32, f32)| {
                    let p = off + along * (u * 2.0 - 1.0) * half + Vec3::Y * (mid - (v * 2.0 - 1.0) * half);
                    mesh.push(p, Vec3::Y, (Vec2::new((n % 2) as f32, (n / 2 + 2) as f32) + Vec2::new(u, v)) * Vec2::new(0.5, 0.25), along.extend(1.0), Vec2::new(0.0, beside))
                });
                mesh.idx.extend([at[0], at[2], at[1], at[1], at[2], at[3]]);
            }
        }
        meshes.push(mesh);
        // Colour runs on under the cut, or smaller pictures get a rim.
        for d in dots.iter_mut().chain(&mut side) { if d.cover == 0.0 { (d.color, d.normal, d.rough, d.through, d.sky) = (color, Vec3::Y, more.x, more.y, more.z) } }
        for (o, d, row) in dots.iter().enumerate().map(|(o, d)| (o, d, n / 2)).chain(side.iter().enumerate().map(|(o, d)| (o, d, n / 2 + 2))) {
            let to = ((row * SIDE + o / SIDE) * wide + n % 2 * SIDE + o % SIDE) * 4;
            al[to..to + 4].copy_from_slice(&[to_srgb8(d.color.x), to_srgb8(d.color.y), to_srgb8(d.color.z), to_u8(d.cover)]);
            // Rows run along z, and green points up the picture.
            let v = Vec3::new(d.normal.x, -d.normal.z, d.normal.y) * 0.5 + 0.5;
            no[to..to + 4].copy_from_slice(&[to_u8(v.x), to_u8(v.y), to_u8(v.z), 255]);
            or[to..to + 4].copy_from_slice(&[to_u8(d.sky), to_u8(d.rough), 0, to_u8(d.through)]);
        }
    }
    let (w, h) = (wide as u32, tall as u32);
    let mut albedo = Tex::new(w, h, TexKind::Color, al);
    // Smaller pictures cover as much as the first one, or tufts would melt away with distance.
    let part = |m: &[u8], k: f32| m.chunks_exact(4).filter(|p| p[3] as f32 * k >= 127.5).count() as f32 / (m.len() / 4) as f32;
    let aim = part(&albedo.mips[0], 1.0);
    for m in &mut albedo.mips[1..] {
        let (mut a, mut b) = (0.25f32, 6.0f32);
        for _ in 0..14 { let k = (a + b) * 0.5; if part(m, k) < aim { a = k } else { b = k } }
        m.chunks_exact_mut(4).for_each(|p| p[3] = (p[3] as f32 * b).min(255.0) as u8);
    }
    // Many leaves in one pixel lean all ways, and their mean would look straight up and catch too much light. So each pixel, in every size
    // of the picture, looks up as much as its leaves do, and leans to one side with the rest.
    let mut normal = Tex::new(w, h, TexKind::Linear, no);
    for p in normal.mips.iter_mut().flat_map(|m| m.chunks_exact_mut(4)) {
        let v = Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) / 127.5 - 1.0;
        let up = v.z.clamp(0.05, 1.0);
        let side = Vec2::new(v.x, v.y).normalize_or(Vec2::X) * (1.0 - up * up).sqrt();
        for (p, v) in p.iter_mut().zip([side.x, side.y, up]) { *p = to_u8(v * 0.5 + 0.5) }
    }
    let tex = PbrTextures { albedo, normal, orm: Tex::new(w, h, TexKind::Linear, or) };
    (meshes, super::overgrown::LightMaps { tex, transmission: out.0 / f32::max(out.1, 1e-6), sky })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cover::{CoverParams, Species, generate_cover};

    /// What a tuft sends to the eye under an even white sky without a sun, on a picture of 160 x 160. None where nothing is.
    fn under_white_sky(m: &MeshData, eye: Vec3, half: f32, mid: Vec3, at: &(dyn Fn(Vec2, f32, Vec3) -> Option<(f32, f32, Vec3)> + Sync)) -> Vec<Option<f32>> {
        const N: usize = 160;
        let right = Vec3::Y.cross(eye).normalize_or(Vec3::X);
        let down = right.cross(eye);
        // Pictures with holes: try the triangles one by one, nearest first.
        let mut out = vec![(f32::MIN, None); N * N];
        for t in m.idx.chunks_exact(3) {
            let v = [0, 1, 2].map(|k| t[k] as usize);
            let p = v.map(|i| { let q = m.pos[i] - mid; Vec2::new(q.dot(right), q.dot(down)) / half * (N as f32 * 0.5) + N as f32 * 0.5 });
            let (e, g) = (m.pos[v[1]] - m.pos[v[0]], m.pos[v[2]] - m.pos[v[0]]);
            let front = e.cross(g).dot(eye) > 0.0;
            let d = (p[1] - p[0]).perp_dot(p[2] - p[0]);
            if d.abs() < 1e-6 { continue }
            let (lo, hi) = (p[0].min(p[1]).min(p[2]).ceil().max(Vec2::ZERO), p[0].max(p[1]).max(p[2]).floor().min(Vec2::splat(N as f32 - 1.0)));
            for y in lo.y as i64..=hi.y as i64 { for x in lo.x as i64..=hi.x as i64 {
                let q = Vec2::new(x as f32, y as f32);
                let (a, b) = ((p[1] - q).perp_dot(p[2] - q) / d, (p[2] - q).perp_dot(p[0] - q) / d);
                let w = Vec3::new(a, b, 1.0 - a - b);
                if w.min_element() < 0.0 { continue }
                let deep = (0..3).map(|k| m.pos[v[k]].dot(eye) * w[k]).sum::<f32>();
                let o = y as usize * N + x as usize;
                if deep <= out[o].0 { continue }
                let uv = m.uv[v[0]] * w.x + m.uv[v[1]] * w.y + m.uv[v[2]] * w.z;
                let nrm = (m.nrm[v[0]] * w.x + m.nrm[v[1]] * w.y + m.nrm[v[2]] * w.z).normalize_or(Vec3::Y);
                let sky = (0..3).map(|k| m.aux[v[k]].y * w[k]).sum::<f32>();
                let Some((light, sky, n)) = at(uv, sky, if front { nrm } else { -nrm }) else { continue };
                // Half of an even sky over a level ground without light of its own.
                out[o] = (deep, Some(light * sky * (0.5 + 0.5 * n.y)));
            } }
        }
        out.into_iter().map(|o| o.1).collect()
    }
    /// Under a sky without a sun nothing but the shade between the leaves makes a tuft dark. So the light tuft may show no line and no
    /// patch that is much darker than the full tuft in the same place.
    #[test]
    fn no_dark_net_under_an_even_sky() {
        for species in [Species::StarMoss, Species::FeatherMoss] {
            let c = generate_cover(&CoverParams { species, seed: 7, variants: 2, height: 1.0, dryness: 0.15, ..Default::default() });
            let full: Vec<&MeshData> = c.variants.iter().map(|v| &v[0]).collect();
            let (small, maps) = light(&full, &c.tex);
            let texel = |t: &Tex, l: usize, uv: Vec2| { let (w, h) = (t.size >> l, t.height >> l); let i = |v: f32, n: u32| ((v - v.floor()) * n as f32).min(n as f32 - 1.0) as usize; let o = (i(uv.y, h) * w as usize + i(uv.x, w)) * 4; [0, 1, 2, 3].map(|k| t.mips[l][o + k]) };
            let green = |p: [u8; 4]| hex((p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).y;
            for (name, high) in [("above", 1.5f32), ("50 degrees", 0.87), ("25 degrees", 0.44)] {
                // Each block of 5 x 5 pixels, light against full.
                let (mut blocks, mut sums, mut rims) = (vec![], [0.0f32; 2], [0.0f32; 2]);
                for (full, small) in full.iter().zip(&small) { for k in 0..4 {
                    let turn = k as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
                    let eye = Vec3::new(turn.cos() * high.cos(), high.sin(), turn.sin() * high.cos());
                    let (lo, hi) = full.bounds();
                    let (mid, half) = ((lo + hi) * 0.5, (hi - lo).length() * 0.5);
                    // What a leaf lets through counts as well: a quarter of it leaves the cushion.
                    let a = under_white_sky(full, eye, half, mid, &|uv, sky, n| { let through = texel(&c.tex.orm, 3, uv)[3] as f32 / 255.0; Some((green(texel(&c.tex.albedo, 3, uv)) * (1.0 - through * (1.0 - OUT)), sky, if n.dot(eye) < 0.0 { -n } else { n })) });
                    let look = |m: &MeshData| under_white_sky(m, eye, half, mid, &|uv, sky, _| {
                        let p = texel(&maps.tex.albedo, 0, uv);
                        let v = texel(&maps.tex.normal, 0, uv).map(|v| v as f32 / 127.5 - 1.0);
                        (p[3] >= 128).then(|| (green(p), sky * texel(&maps.tex.orm, 0, uv)[0] as f32 / 255.0, Vec3::new(v[0], v[2], -v[1])))
                    });
                    let b = look(small);
                    // Where an upright picture stands in front of the relief.
                    let mut low = small.clone();
                    low.idx.truncate(small.idx.len() - CARDS * 2 * 2 * 6);
                    for (with, without) in b.iter().zip(look(&low)) { if let (Some(a), Some(b)) = (with, without) { if *a != b { rims = [rims[0] + a, rims[1] + b] } } }
                    for y in 0..32 { for x in 0..32 {
                        let mean = |p: &[Option<f32>]| { let all: Vec<f32> = (0..25).filter_map(|k| p[(y * 5 + k / 5) * 160 + x * 5 + k % 5]).collect(); (all.len() > 15).then(|| all.iter().sum::<f32>() / all.len() as f32) };
                        if let (Some(a), Some(b)) = (mean(&a), mean(&b)) { blocks.push(b / a); sums = [sums[0] + a, sums[1] + b] }
                    } }
                } }
                blocks.sort_by(f32::total_cmp);
                let at = |p: f32| blocks[(blocks.len() as f32 * p) as usize];
                println!("{species:?} {name}: light against full {:.2}, darkest 2 % {:.2}, 10 % {:.2}, middle {:.2}, brightest 2 % {:.2}, uprights against the relief behind {:.2}", sums[1] / sums[0], at(0.02), at(0.1), at(0.5), at(0.98), rims[0] / rims[1]);
                // The full tuft has no shade between its leaves here, only that inside the cushion, so it is a bit too bright all over.
                assert!((0.6..1.2).contains(&(sums[1] / sums[0])), "{species:?} {name}: the whole tuft is {:.2} times as bright", sums[1] / sums[0]);
                assert!(at(0.02) > 0.55 * at(0.5), "{species:?} {name}: dark patches, {:.2} where the tuft has {:.2}", at(0.02), at(0.5));
                assert!((0.8..1.3).contains(&(rims[0] / rims[1])), "{species:?} {name}: the uprights draw lines, {:.2} times as bright as what they cover", rims[0] / rims[1]);
            }
        }
    }
}
