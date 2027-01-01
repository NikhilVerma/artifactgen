//! The picture is measured in metres on the card. Larger pictures
//! carry more branchlets, with the same blades on every branchlet.
use super::*;

/// The bark of a thin twig, real wood and pictures alike: a dark, dull brown with a trace of purple that reflects 7 percent.
/// Judged from two photos in references/photos/birch_crown, old_bare_wide.jpg (cloud) and middle_bare_meadow.jpg, against the pale bark there.
pub(in crate::tree) const TWIG: u32 = 0x534748;

pub(in crate::tree) fn size(slot: usize) -> f32 {
    match slot {
        0..4 => 1.,
        4..6 => 2.15,
        _ => 3.16,
    }
}

/// `tone` is how dark the leaves of this spray are, 0 to 1. Without one the dice choose.
pub(super) fn spray(slot: usize, r: &mut Rng, tone: Option<f32>) -> Vec<Leaf> {
    let mut out = Vec::new();
    let mut blades = Vec::new();
    let twig = hex(0x49362a);
    let scale = size(slot);
    let span = Leafage::Birch.span();
    let factor = 1.26 * scale;
    let dice = r.f();
    let young = hex(0x829646).lerp(hex(0x506c2f), tone.unwrap_or(dice));
    let sway = r.range(-0.055, 0.055);
    let stem = |v: f32| Vec2::new(sway * (v * 4.).sin(), v) * span;
    let steps = (7. * scale) as usize;
    for i in 0..steps {
        let f = 0.91 / steps as f32;
        wood(
            &mut out,
            stem(i as f32 * f),
            stem((i + 1) as f32 * f),
            0.0018 * (1. - i as f32 * f * 0.68),
            twig,
        );
    }
    let count = (6. * scale) as usize;
    for i in 0..count {
        let sign = if i % 2 == 0 { 1. } else { -1. };
        let v = (i as f32 + r.range(0.05, 0.86)) / count as f32;
        let start = stem(v * 0.76);
        let tip = Vec2::new(
            sign * r.range(0.13, 0.5 - 0.33 / scale),
            (v * 0.76 + r.range(0.18, 0.44)).min(0.99 - 0.19 / scale),
        ) * span;
        let mut at = start;
        let n = (3.5 * scale + r.f()) as usize;
        let bend = r.range(0.04, 0.15);
        for j in 0..n {
            let t = (j + 1) as f32 / n as f32;
            let mut q = start.lerp(tip, t);
            q.x +=
                sign * span.x * (bend * (std::f32::consts::PI * t).sin() + r.range(-0.022, 0.022));
            wood(&mut out, at, q, lerp(0.0013, 0.00056, t) / scale, twig);
            at = q;
            let side = if j % 2 == 0 { sign } else { -sign };
            let a = r.range(0.27, 1.49) * side;
            let mut dir = Vec2::new(a.sin(), a.cos());
            let len = r.range(0.055, 0.069) / factor;
            let half = len * r.range(0.235, 0.37);
            if (q.x + dir.x * (len + 0.009 / factor)).abs() + half > span.x * 0.495 {
                dir.x = -q.x.signum() * dir.x.abs();
            }
            let root = q + dir * (0.009 / factor);
            wood(&mut out, q, root, 0.00057 / scale, twig);
            blades.push(Leaf {
                at: root,
                dir,
                len,
                half,
                color: young * r.range(0.79, 1.21),
                lean: Vec2::new(r.normal(), r.normal()) * 0.29,
                seed: r.u32(),
                line: false,
                wood: false,
            });
        }
    }
    out.extend(blades);
    out
}

#[test]
fn birch_sprays_keep_blade_length() {
    for seed in 0..32 {
        for k in 0..8 {
            let spray = spray(k, &mut Rng::new(seed), None);
            let blades = spray.iter().filter(|l| !l.line).collect::<Vec<_>>();
            assert!(blades.len() >= 18);
            for blade in blades {
                for jitter in [0.92, 1.08] {
                    let length = blade.len * size(k) * 1.26 * jitter;
                    assert!((0.05..=0.075).contains(&length));
                }
                let tip = blade.at + blade.dir * blade.len;
                let span = Leafage::Birch.span();
                assert!(tip.x.abs() <= span.x * 0.5 && tip.y <= span.y, "{tip}");
            }
        }
    }
}

/// A line of a winter picture, in shares of its width, y down: both ends, half its width, and its colour.
type Line = (Vec2, Vec2, f32, Vec3);

/// The near sprig of a bare birch. Behind each line stands the smallest picture that still shows it.
pub(in crate::tree) fn sprig(seed: u32, id: usize, twig: u32) -> Vec<(Line, usize)> {
    let sway = birch_sway(seed, id);
    let mut r = Rng::new((seed as u64) << 32 ^ id as u64 ^ 0xe0);
    let color = hex(twig) * r.range(0.88, 1.06);
    let stem = |j: usize| {
        let v = j as f32 * 0.91 / 10.;
        Vec2::new(0.5 + 0.94 * sway * (4. * v).sin(), 0.985 - v * 0.97)
    };
    let mut out: Vec<(Line, usize)> = (0..10).map(|j| ((stem(j), stem(j + 1), 0.007 - j as f32 * 0.00045, color), 0)).collect();
    for (rank, j) in [4f32, 6., 2., 8., 5., 3., 7., 1., 9., 2.5, 5.5, 1.4, 7.5, 3.6, 6.4, 0.7].into_iter().enumerate() {
        let side = if rank % 2 == 0 { 1. } else { -1. };
        let base = stem(j as usize).lerp(stem(j as usize + 1), j.fract());
        // No two side twigs are alike. Each leaves the stem at its own angle, then turns down with it, for the sprig hangs.
        let long = r.range(0.35, 1.);
        let (out_by, down) = (side * long * r.range(0.14, 0.42), long * r.range(0.20, 0.50));
        let on = |x: f32, y: f32| Vec2::new((base.x + out_by * x).clamp(0.04, 0.96), (base.y - down * y).max(0.055));
        let (mid, late, tip) = (on(0.55, r.range(0.22, 0.40)), on(0.88, 0.68), on(1., 1.));
        let end = mid + Vec2::new(-side * r.range(0.01, 0.06), -r.range(0.05, 0.15));
        // A small picture keeps a side twig for every 6 pixels of its width.
        let from = 6 * (rank + 1);
        out.extend([((base, mid, 0.0045, color), from), ((mid, late, 0.0035, color), from), ((late, tip, 0.0025, color), from.max(24)), ((mid, end.max(Vec2::splat(0.04)), 0.0025, color), from.max(48))]);
    }
    out
}

/// All pictures of a bare birch or beech, `n` pixels wide. Nothing but twigs: no leaf, no light through them, and one roughness.
pub(super) fn winter(seed: u32, n: usize, tint: Vec3, twig: u32, fans: &Fans) -> PbrTextures {
    // One colour all over, so its smaller sizes need no averaging.
    let plain = |kind, c: [u8; 4]| {
        let mut t = Tex::new(1, 1, kind, c.to_vec());
        (t.size, t.height) = (n as u32, n as u32);
        t.mips = (0..=n.ilog2()).map(|l| c.repeat((n >> l) * (n >> l))).collect();
        t
    };
    let [r, g, b] = (hex(twig) * tint).to_array().map(to_srgb8);
    let mut tex = PbrTextures { albedo: plain(TexKind::Color, [r, g, b, 0]), normal: plain(TexKind::Normal, [128, 128, 255, 255]), orm: plain(TexKind::Linear, [255, 179, 0, 0]) };
    winter_mips(&mut tex, seed, tint, twig, fans);
    tex
}

/// With this many pixels to the metre a limb's picture shows all its twigs. With half of them it shows a little more than half:
/// each stroke is twice as thick then, but more of them lie on top of each other.
const PIXELS: f32 = 172.;
// A coverage threshold on averaged lines keeps intersections and loses
// the twig between them. Thin by whole forks before drawing each mip.
pub(super) fn winter_mips(tex: &mut PbrTextures, seed: u32, tint: Vec3, twig: u32, fans: &Fans) {
    let span = Leafage::Birch.span();
    let on = |p: Vec2| Vec2::new(0.5 + p.x / span.x * 0.94, 0.985 - p.y / span.y * 0.97);
    let fans: Vec<(f32, Vec<Line>)> = fans.iter().map(|(metres, f)| (*metres, f.iter().map(|&(a, b, r, c)| (on(a), on(b), r / span.x * 0.94, c)).collect())).collect();
    let mut cell = tex.albedo.size as usize / SIDE;
    // An oak's pictures keep the share they cover at full size. Else a small copy, as the sun's shadow reads it, fills up like a leaf.
    let even = twig == crate::tree::grow::OAK_TWIG;
    let mut full = vec![0f32; fans.len()];
    for (pixels, normal) in tex.albedo.mips.iter_mut().zip(&mut tex.normal.mips) {
        if cell < 4 { break }
        // The first four show hanging birch twigs. An oak leaves them empty.
        for id in 0..if even { 0 } else { 4 } {
            let lines: Vec<Line> = sprig(seed, id, twig).into_iter().filter(|l| cell >= l.1).map(|l| l.0).collect();
            draw(pixels, normal, cell, id, &lines, hex(twig), tint)
        }
        for (k, (metres, lines)) in fans.iter().enumerate() {
            // The thickest come first, so a small picture stops early and nothing hangs loose.
            // What counts is how many pixels a metre gets: a large picture is shown larger from the same place.
            // It has to: no line gets thinner than a pixel and a half, so all of them together would look too dense.
            let count = (lines.len() as f32 * (cell as f32 / metres / PIXELS).min(1.).powf(0.8)).ceil() as usize;
            let mut count = count.max(lines.len().min(3));
            draw(pixels, normal, cell, 4 + k, &lines[..count], hex(twig), tint);
            if !even { continue }
            let share = |pixels: &[u8]| (0..cell * cell).filter(|i| pixels[4 * (((4 + k) / SIDE * cell + i / cell) * cell * SIDE + (4 + k) % SIDE * cell + i % cell) + 3] >= 128).count() as f32 / (cell * cell) as f32;
            if full[k] == 0. { full[k] = share(pixels); continue }
            while count > 3 && share(pixels) > full[k] {
                count = ((count as f32 * 0.85) as usize).max(3);
                draw(pixels, normal, cell, 4 + k, &lines[..count], hex(twig), tint);
            }
        }
        cell /= 2;
    }
    smallest(&mut tex.albedo);
}
/// Fills the sizes that are too small to draw a stroke. Each picture keeps the share it covers at four pixels, and never less than one pixel, or a small or slanting card would lose all its twigs.
fn smallest(t: &mut Tex) {
    let size = |m: &[u8]| (m.len() / 4).isqrt();
    let Some(first) = t.mips.iter().position(|m| size(m) < 4 * SIDE) else { return };
    let block = |m: &[u8], cell: usize, k: usize| -> Vec<usize> { let n = size(m); (0..cell * cell).map(|i| ((k / SIDE * cell + i / cell) * n + k % SIDE * cell + i % cell) * 4 + 3).collect() };
    let share: Vec<f32> = (0..SLOTS).map(|k| { let m = &t.mips[first - 1]; let b = block(m, 4, k); b.iter().filter(|i| m[**i] >= 128).count() as f32 / 16. }).collect();
    for l in first..t.mips.len() {
        let (before, now) = t.mips.split_at_mut(l);
        let (from, to) = (&before[l - 1], &mut now[0]);
        let (big, n) = (size(from), size(to));
        let mean = |i: usize| { let (x, y) = (i / 4 % n * 2, i / 4 / n * 2); [(0, 0), (1, 0), (0, 1), (1, 1)].iter().map(|(a, b)| from[((y + b) * big + x + a) * 4 + 3] as u32).sum::<u32>() };
        // Below one pixel for each picture they run together, and the whole texture counts as one.
        let cell = n / SIDE;
        let all: Vec<(f32, Vec<usize>)> = if cell > 0 { (0..SLOTS).map(|k| (share[k], block(to, cell, k))).collect() } else {
            let used = share.iter().filter(|s| **s > 0.).count().max(1);
            vec![(share.iter().sum::<f32>() / used as f32, (0..n * n).map(|i| i * 4 + 3).collect())]
        };
        for (share, mut b) in all {
            b.sort_by_key(|i| std::cmp::Reverse(mean(*i)));
            let keep = if share > 0. { ((share * b.len() as f32).round() as usize).max(1) } else { 0 };
            for (j, i) in b.into_iter().enumerate() { to[i] = if j < keep { 255 } else { 0 } }
        }
    }
}
/// Draws round twigs into one picture, `cell` pixels wide. No line gets thinner than a pixel and a half.
/// The normal turns across each twig from one side to the other, so a flat card takes the light like round wood.
fn draw(pixels: &mut [u8], normal: &mut [u8], cell: usize, slot: usize, lines: &[Line], twig: Vec3, tint: Vec3) {
    let n = cell as f32;
    let place = |x: usize, y: usize| 4 * ((slot / SIDE * cell + y) * cell * SIDE + slot % SIDE * cell + x);
    let empty = (twig * tint).to_array().map(to_srgb8);
    for y in 0..cell {
        for x in 0..cell {
            let i = place(x, y);
            pixels[i..i + 4].copy_from_slice(&[empty[0], empty[1], empty[2], 0]);
            normal[i..i + 4].copy_from_slice(&[128, 128, 255, 255]);
        }
    }
    for &(a, b, r, c) in lines {
        let (a, b) = (a * n, b * n);
        let ab = b - a;
        let half = (r * n).max(0.73);
        let lo = (a.min(b) - half - 1.).max(Vec2::ZERO).as_uvec2();
        let hi = (a.max(b) + half + 1.).min(Vec2::splat(n - 1.)).max(Vec2::ZERO).as_uvec2();
        let c = (c * tint).to_array().map(to_srgb8);
        for y in lo.y..=hi.y {
            for x in lo.x..=hi.x {
                let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                let t = (p.dot(ab) / ab.length_squared().max(1e-9)).clamp(0., 1.);
                let off = p - ab * t;
                let cover = to_u8(half + 0.5 - off.length());
                let i = place(x as usize, y as usize);
                if cover > pixels[i + 3] {
                    // The very rim is thinner than a pixel, so its normal does not lie quite flat.
                    let side = (off / half).clamp_length_max(1.) * 0.9;
                    // Both y point down here: that of the picture, and the bitangent of the card.
                    let round = Vec3::new(side.x, side.y, (1. - side.length_squared()).sqrt()) * 0.5 + 0.5;
                    pixels[i..i + 3].copy_from_slice(&c);
                    pixels[i + 3] = cover;
                    normal[i..i + 3].copy_from_slice(&round.to_array().map(to_u8));
                }
            }
        }
    }
}

/// The smallest copies of a real bare birch's pictures still show its twigs at the cut-off of the material, also half way between two sizes.
#[test]
fn no_copy_of_the_twig_pictures_is_empty() {
    use crate::skin::TreeKind::{Beech, Birch};
    for (kind, h, seed) in [Birch, Beech].into_iter().flat_map(|k| [(k, 6., 1), (k, 12., 3), (k, 20., 2)]) {
        let t = crate::tree::generate_tree(&TreeParams { leaves: 0., bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(kind, h, seed) });
        let sheet = &t.leaves.as_ref().unwrap().albedo;
        let (mips, full, last) = (&sheet.mips, sheet.size as usize, sheet.mips.len() - 1);
        assert!(full >= 512 && full >> last == 1);
        let used: Vec<usize> = (0..SLOTS).filter(|&k| { let n = full / SIDE; (0..n * n).any(|i| mips[0][((k / SIDE * n + i / n) * full + k % SIDE * n + i % n) * 4 + 3] >= 128) }).collect();
        assert!(used.len() > 8);
        let cover = |l: usize, k: usize, cut: f32, next: f32| {
            let n = full >> l;
            let cell = (n / SIDE).max(1);
            let at = |m: usize, x: usize, y: usize| { let s = full >> m; mips[m][((y >> (m - l)) * s + (x >> (m - l))) * 4 + 3] as f32 };
            let (x0, y0) = ((k % SIDE * n) / SIDE, (k / SIDE * n) / SIDE);
            let on = (0..cell * cell).filter(|i| { let (x, y) = (x0 + i % cell, y0 + i / cell); at(l, x, y) * (1. - next) + if next > 0. { at(l + 1, x, y) * next } else { 0. } >= cut }).count();
            on as f32 / (cell * cell) as f32
        };
        for &k in &used {
            let four = cover(last - 4, k, 127.5, 0.);
            for l in 0..=last - 2 { assert!(cover(l, k, 127.5, 0.) > 0., "{kind:?} {h} m, picture {k}, size {}", full >> l) }
            for l in last - 4..last - 2 { assert!(cover(l, k, 127.5, 0.5) > 0., "{kind:?} {h} m, picture {k}, between {} and {}", full >> l, full >> (l + 1)) }
            assert!((cover(last - 3, k, 127.5, 0.) - four).abs() <= 0.25, "{kind:?} {h} m, picture {k}: {four} at four pixels, {} at two", cover(last - 3, k, 127.5, 0.));
        }
        for l in last - 1..=last { assert!(mips[l].chunks_exact(4).any(|p| p[3] >= 128), "{kind:?} {h} m, size {}", full >> l) }
    }
}

#[test]
fn winter_forks_stay_connected_to_the_base() {
    for seed in [1, 2, 3, 23] {
        let blank = |kind| Tex::new(512, 512, kind, vec![0; 512 * 512 * 4]);
        let mut map = PbrTextures { albedo: blank(TexKind::Color), normal: blank(TexKind::Normal), orm: blank(TexKind::Linear) };
        winter_mips(&mut map, seed, Vec3::ONE, TWIG, &vec![]);
        // No picture is lighter than the twig itself, on any size, not even at its edges.
        let most = hex(TWIG) * 1.08;
        for mip in &map.albedo.mips[..5] {
            for p in mip.chunks_exact(4) { assert!((0..3).all(|c| hex(p[c] as u32).z <= most[c]), "a texel of {p:?}") }
        }
        for (level, mip) in map.albedo.mips.iter().enumerate() {
            let cell: usize = 128 >> level;
            if cell < 4 {
                break;
            }
            for id in 0..4 {
                let mut on: Vec<_> = (0..cell * cell)
                    .map(|k| mip[4 * ((k / cell * 4 + id) * cell + k % cell) + 3] >= 128)
                    .collect();
                let mut todo = vec![on.iter().rposition(|&v| v).unwrap()];
                assert!(todo[0] / cell >= cell * 9 / 10);
                while let Some(i) = todo.pop() {
                    if !on[i] {
                        continue;
                    }
                    on[i] = false;
                    let (x, y) = (i % cell, i / cell);
                    for b in y.saturating_sub(1)..=(y + 1).min(cell - 1) {
                        for a in x.saturating_sub(1)..=(x + 1).min(cell - 1) {
                            if on[b * cell + a] {
                                todo.push(b * cell + a)
                            }
                        }
                    }
                }
                assert!(
                    !on.contains(&true),
                    "loose piece in seed {seed}, slot {id}, mip {level}"
                );
            }
        }
    }
}
/// One diagonal twig on a card, seen from all round its own length, also at a slant and from behind: both sides lean outwards, as on round wood.
/// Without the turn to the eye the whole twig would lean to one side.
#[test]
fn a_slanting_twig_is_round_from_every_side() {
    let blank = |kind| Tex::new(512, 512, kind, vec![0; 512 * 512 * 4]);
    let span = Leafage::Birch.span();
    for tilt in [-1f32, 1.] {
        let ends = [Vec2::new(-0.07 * tilt, 0.08), Vec2::new(0.07 * tilt, 0.26)];
        let mut map = PbrTextures { albedo: blank(TexKind::Color), normal: blank(TexKind::Normal), orm: blank(TexKind::Linear) };
        winter_mips(&mut map, 1, Vec3::ONE, TWIG, &vec![(1., vec![(ends[0], ends[1], 0.012, hex(TWIG))])]);
        let mut m = MeshData::default();
        super::super::card(&mut m, Vec3::ZERO, Vec3::Y, Vec3::Z, span, 4, 0., 1, Vec3::ZERO, [0.; 2], 1.);
        // Flat, as the cards of a bare birch are.
        for (n, t) in m.nrm.iter_mut().zip(&mut m.tan) { (*n, *t) = (Vec3::Z, Vec3::X.extend(-1.)) }
        let along = (ends[1] - ends[0]).normalize().extend(0.);
        let mid = ((ends[0] + ends[1]) * 0.5).extend(0.);
        m.pos.iter_mut().for_each(|p| *p -= mid);
        for turn in [0f32, 0.5, 0.9, -0.9, 2.3, 3.14, 3.9] {
            let eye = Vec3::Z * turn.cos() + along.cross(Vec3::Z) * turn.sin();
            const N: usize = 300;
            let d = super::super::far::look(&[(&m, &map)], (along.cross(eye), along, eye), Vec2::ZERO, Vec2::splat(0.15), N);
            let mut rim = [(0f32, 0); 2];
            for i in N..N * (N - 1) {
                let on = |i: usize| d[i].0[3] > 0;
                if i % N == 0 || i % N == N - 1 || !on(i) { continue }
                let lean = d[i].1[0] as f32 / 127.5 - 1.;
                if !on(i + 1) && on(i - 1) { rim[0] = (rim[0].0 + lean, rim[0].1 + 1) }
                if !on(i - 1) && on(i + 1) { rim[1] = (rim[1].0 - lean, rim[1].1 + 1) }
            }
            let rim = rim.map(|(v, n)| { assert!(n > 50, "no twig in the picture"); v / n as f32 });
            println!("slanting twig {tilt}, turned by {turn}: its sides lean {rim:.2?} outwards");
            assert!(rim.iter().all(|v| *v > 0.3) && (rim[0] - rim[1]).abs() < 0.3, "{tilt}, {turn}: {rim:.2?}");
        }
    }
}
