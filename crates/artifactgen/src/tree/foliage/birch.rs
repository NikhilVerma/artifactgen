//! The picture is measured in metres on the card. Larger pictures
//! carry more branchlets, with the same blades on every branchlet.
use super::*;

pub(in crate::tree) fn size(slot: usize) -> f32 {
    match slot {
        0..4 => 1.,
        4..6 => 1.74,
        _ => 3.16,
    }
}

pub(super) fn spray(slot: usize, r: &mut Rng) -> Vec<Leaf> {
    let mut out = Vec::new();
    let mut blades = Vec::new();
    let twig = hex(0x49362a);
    let scale = size(slot);
    let span = Leafage::Birch.span();
    let factor = 1.26 * scale;
    let young = hex(0x829646).lerp(hex(0x506c2f), r.f());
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
            let spray = spray(k, &mut Rng::new(seed));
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

// A coverage threshold on averaged lines keeps intersections and loses
// the twig between them. Thin by whole forks before drawing each mip.
pub(super) fn winter_mips(tex: &mut Tex, seed: u32, tint: Vec3) {
    let mut cell = tex.size as usize / SIDE;
    for pixels in &mut tex.mips {
        if cell < 4 {
            break;
        }
        for id in 0..4 {
            let sway = birch_sway(seed, id);
            let mut r = Rng::new((seed as u64) << 32 ^ id as u64 ^ 0xe0);
            let color = (hex(0x76575d) * tint * r.range(0.88, 1.06))
                .to_array()
                .map(to_srgb8);
            let n = cell as f32;
            let mut alpha = vec![0u8; cell * cell];
            let mut draw = |a: Vec2, b: Vec2, radius: f32| {
                let ab = b - a;
                let width = (n * radius).max(0.73);
                let lo = (a.min(b) - Vec2::splat(width + 1.)).as_uvec2();
                let hi = (a.max(b) + Vec2::splat(width + 1.))
                    .min(Vec2::splat(n - 1.))
                    .as_uvec2();
                for y in lo.y..=hi.y {
                    for x in lo.x..=hi.x {
                        let p = Vec2::new(x as f32 + 0.5, y as f32 + 0.5) - a;
                        let along = (p.dot(ab) / ab.length_squared().max(1e-9)).clamp(0., 1.);
                        let coverage = to_u8(width + 0.5 - (p - ab * along).length());
                        let j = y as usize * cell + x as usize;
                        alpha[j] = alpha[j].max(coverage);
                    }
                }
            };
            let stem = |j: usize| {
                let v = j as f32 * 0.91 / 10.;
                Vec2::new(0.5 + 0.94 * sway * (4. * v).sin(), 0.985 - v * 0.97) * n
            };
            for j in 0..10 {
                draw(stem(j), stem(j + 1), 0.007 - j as f32 * 0.00045);
            }
            for (rank, j) in [4, 6, 2, 8, 5, 3, 7, 1, 9].into_iter().enumerate() {
                let side = if rank % 2 == 0 { 1. } else { -1. };
                let base = stem(j);
                let tip = Vec2::new(
                    n * (0.5 + side * r.range(0.20, 0.39)),
                    (base.y - n * r.range(0.15, 0.33)).max(n * 0.055),
                );
                let mid =
                    base.lerp(tip, 0.49) + Vec2::new(n * side * 0.062, n * r.range(-0.01, 0.058));
                let end = mid + Vec2::new(-side * 0.036, -0.117) * n;
                if rank >= cell / 10 {
                    continue;
                }
                draw(base, mid, 0.005);
                draw(mid, tip, 0.004);
                if cell >= 64 {
                    draw(mid, end, 0.003)
                }
            }
            for (y, row) in alpha.chunks_exact(cell).enumerate() {
                for (x, &a) in row.iter().enumerate() {
                    let i = 4 * ((y * SIDE + id) * cell + x);
                    pixels[i..i + 3].copy_from_slice(&color);
                    pixels[i + 3] = a;
                }
            }
        }
        cell /= 2;
    }
}

#[test]
fn winter_forks_stay_connected_to_the_base() {
    for seed in [1, 2, 3, 23] {
        let mut map = Tex::new(512, 512, TexKind::Color, vec![0; 512 * 512 * 4]);
        winter_mips(&mut map, seed, Vec3::ONE);
        for (level, mip) in map.mips.iter().enumerate() {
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
