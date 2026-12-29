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

pub(super) fn spray(slot: usize, r: &mut Rng, winter: bool) -> Vec<Leaf> {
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
    let count = if winter { 9 } else { (6. * scale) as usize };
    for i in 0..count {
        let sign = if i % 2 == 0 { 1. } else { -1. };
        let v = (i as f32 + r.range(0.05, 0.86)) / count as f32;
        let start = stem(v * 0.76);
        let tip = Vec2::new(
            sign * r.range(0.13, if winter { 0.33 } else { 0.5 - 0.33 / scale }),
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
            if winter {
                // Alternate fine short forks, with no leaf stalks in winter.
                if j > 0 && j + 1 < n {
                    let end = q + Vec2::new(side * r.range(0.012, 0.029), r.range(0.023, 0.058));
                    if end.x.abs() < span.x * 0.49 && end.y < span.y {
                        wood(&mut out, q, end, 0.0007, twig);
                    }
                }
                continue;
            }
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
    // A winter picture covers several leaf sprays. The stem and main
    // laterals need more than one texel before the first reduction.
    if winter {
        for l in &mut out {
            l.half = (l.half * 1.85).max(0.00172);
        }
    }
    out.extend(blades);
    out
}

#[test]
fn birch_sprays_keep_blade_length_and_drop_blades_in_winter() {
    for seed in 0..32 {
        for k in 0..8 {
            let spray = spray(k, &mut Rng::new(seed), false);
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
            if k < 4 {
                assert!(
                    self::spray(k, &mut Rng::new(seed), true)
                        .iter()
                        .all(|l| l.wood)
                );
            }
        }
    }
}
