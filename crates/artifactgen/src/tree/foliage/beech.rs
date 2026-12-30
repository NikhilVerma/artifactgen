//! A beech carries its leaves in one plane, alternately left and right.
//! Atlas slots 0..10 show single shoots, 10..13 and 13..16 hold the
//! larger fans. Level one groups four small fans or two full-grown fans.
use super::*;

/// The bark of a thin winter twig, a dull copper.
pub(in crate::tree) const TWIG: u32 = 0x76645a;

pub(in crate::tree) fn scale(i: usize, reach: f32) -> f32 {
    if i < NEAR {
        1.
    } else if i < NEAR + 3 {
        if reach >= 1.5 { 1.52 } else { 1.78 }
    } else {
        3.
    }
}

// ANGERS and LOPEX93, 35–70 µg/cm² chlorophyll, D65, 124 samples.
// Combined diffuse RGB after removing 0.04 gloss is (0.086, 0.142, 0.007).
// Allow for the veins, dry margins and tip pigment added when rasterising.
// With so little blue the crown looks like neon, and black in the shade. On a birch
// 22 of 23 judges voted against it. So red and green are as measured, and blue is
// that of our oak, 0.030 on the painted leaf.
const GREEN: Vec3 = Vec3::new(0.0795, 0.1355, 0.029);

// Standard deviations of luminance and red minus blue are 0.039 and 0.027.
// Lighter leaves also tend to be yellower. Share part of this variation
// across a shoot, retaining the original draws for the geometry.
pub(super) fn summer(i: usize, r: &mut Rng, reach: f32) -> Vec<Leaf> {
    let mut fan = spray(i, r, reach);
    // Grouped sprays replace some of the grey branches. Carry their
    // young bark (`bark/paper.rs`) on the long supporting axes only, leaving the tips brown.
    if i >= NEAR {
        for axis in fan.iter_mut().filter(|l| l.wood && l.len > 0.07) {
            if i >= NEAR + 3 {
                axis.half *= 1.35;
                axis.color = hex(0x695e50);
            } else if reach < 1.5 {
                axis.color = axis.color.lerp(hex(0x695e50), 0.35);
            }
        }
    }
    let mut flush = 0.;
    for (j, leaf) in fan.iter_mut().filter(|l| !l.line).enumerate() {
        let key = hash_u32(leaf.seed ^ j as u32);
        if j % 17 == 0 {
            flush = unit(hash_u32(key ^ 0xbee1)) - 0.5;
        }
        // The two existing pigment draws both average 0.985.
        let base = leaf.color.y / GREEN.y - 0.985 * 0.985;
        let tone = 4.3 * base + 1.87 * flush + 2.35 * (unit(hash_u32(key ^ 0xbee2)) - 0.5);
        let yellow = 0.020 * (unit(hash_u32(key ^ 0xbee3)) - 0.5);
        // Blue varies little from leaf to leaf, so none of them looks grey.
        leaf.color = Vec3::new(
            GREEN.x + 0.025 * tone + yellow,
            GREEN.y + 0.045 * tone,
            GREEN.z * (0.7 + 0.6 * unit(key)),
        )
        .max(Vec3::splat(0.001));
    }
    fan
}

// A few margins dry from the tip back. Use the actual wavy outline.
pub(super) fn margin(leaf: &Leaf, along: f32, side: f32, color: Vec3) -> Vec3 {
    if unit(hash_u32(leaf.seed ^ 0xd12)) > 0.10 {
        return color;
    }
    let edge = shape(Leafage::Beech, along, side.signum(), leaf.seed) - side.abs();
    let width = 0.045 + 0.14 * along * along;
    color.lerp(hex(0x916637), smoothstep(width, 0., edge) * 0.85)
}

fn spray(i: usize, r: &mut Rng, reach: f32) -> Vec<Leaf> {
    if (NEAR..NEAR + 3).contains(&i) {
        // Two mature fans already carry eight shoots. Stagger their
        // forks to leave sky between the tips. Compose before
        // rasterising, so the smaller silhouettes are filtered only once.
        let mut out = Vec::new();
        let ratio = scale(i, reach);
        let mut blades = Vec::new();
        let pair = reach >= 1.5;
        let sign = if pair && r.chance(0.5) { -1. } else { 1. };
        for j in 0..if pair { 2 } else { 4 } {
            let (offset, angle) = if pair {
                let side = if j == 0 { sign } else { -sign };
                let rise = if j == 0 { 0.056 } else { 0.188 };
                (
                    Vec2::new(side * r.range(0.153, 0.180), rise),
                    side * r.range(0.04, 0.13),
                )
            } else {
                match j {
                    0 => (Vec2::ZERO, 0.),
                    1 | 2 => {
                        let side = if j == 1 { -1. } else { 1. };
                        (
                            Vec2::new(side * r.range(0.137, 0.176), r.range(0.108, 0.166)),
                            -side * r.range(0.07, 0.20),
                        )
                    }
                    _ => (Vec2::new(0., 0.33 * ratio - 0.33), 0.),
                }
            };
            let rot = Vec2::from_angle(angle);
            if pair || j == 1 || j == 2 {
                wood(
                    &mut out,
                    Vec2::Y * 0.055 / ratio,
                    offset / ratio,
                    if pair { 0.0031 } else { 0.0013 },
                    hex(0x605043),
                );
            }
            for mut l in spray(j, r, reach) {
                l.at = (offset + rot.rotate(l.at)) / ratio;
                l.dir = rot.rotate(l.dir);
                l.lean = rot.rotate(l.lean);
                l.len /= ratio;
                l.half /= ratio;
                if l.wood { out.push(l) } else { blades.push(l) }
            }
        }
        if reach > 1. {
            // Connect the fans to their parent, even after the
            // smaller mips lose the finest lines in the picture.
            let thickness = 0.0037 * smoothstep(1., 1.64, reach);
            wood(
                &mut out,
                Vec2::ZERO,
                Vec2::Y * 0.33,
                thickness,
                hex(0x605043),
            );
        }
        out.extend(blades);
        return out;
    }
    // Beyond the card limit the next three buds open on the same
    // piece of wood. One lengthens the leader, two fork sideways.
    // At the start of growth all four have the same leaf positions.
    if i < NEAR && reach > 1. {
        let mut sister = r.clone();
        let side = if sister.chance(0.5) { 1. } else { -1. };
        let mut out = Vec::new();
        let mut blades = Vec::new();
        let shoot = spray(i, r, 1.);
        let gain = reach - 1.;
        let joint = Vec2::new(
            side * gain * sister.range(0.19, 0.239),
            gain * sister.range(0.14, 0.25),
        );
        wood(
            &mut out,
            Vec2::Y * joint.y * 0.3 / reach,
            joint / reach,
            0.0018,
            hex(0x605043),
        );
        let other = Vec2::new(-joint.x * 0.9, gain * sister.range(0.115, 0.246));
        wood(
            &mut out,
            Vec2::Y * other.y * 0.31 / reach,
            other / reach,
            0.0018,
            hex(0x605043),
        );
        for (offset, angle) in [
            (Vec2::ZERO, 0.),
            (Vec2::Y * 0.33 * gain, 0.),
            (joint, -side * gain * 0.20),
            (other, side * gain * 0.28),
        ] {
            let rot = Vec2::from_angle(angle);
            for source in &shoot {
                let mut l = source.clone();
                l.at = (offset + rot.rotate(l.at)) / reach;
                l.dir = rot.rotate(l.dir);
                l.lean = rot.rotate(l.lean);
                l.len /= reach;
                l.half /= reach;
                if l.wood { out.push(l) } else { blades.push(l) }
            }
        }
        out.extend(blades);
        return out;
    }
    let twig = hex(0x605043);
    let green = GREEN * r.range(0.85, 1.12);
    let mut out = Vec::new();
    let mut blades = Vec::new();
    let scale = scale(i, reach);
    // Four oblique forks in the plane of the shoot, with the
    // extension bud on the axis at three quarters of the card.
    for j in 0..5 {
        let sign = if j % 2 == 0 { 1. } else { -1. };
        let (base, tip) = match j {
            0 => (Vec2::ZERO, Vec2::new(0., 0.33)),
            1 | 2 => (
                Vec2::new(0., r.range(0.021, 0.072)),
                Vec2::new(sign * r.range(0.171, 0.188), r.range(0.146, 0.188)),
            ),
            _ => (
                Vec2::new(0., r.range(0.116, 0.169)),
                Vec2::new(sign * r.range(0.087, 0.132), r.range(0.246, 0.30)),
            ),
        };
        wood(
            &mut out,
            base,
            tip,
            if j == 0 { 0.0026 } else { 0.0019 },
            twig,
        );
        let axis = (tip - base).normalize();
        let n = if j == 0 { 5 } else { 3 };
        for m in 0..n {
            let side = if m % 2 == 0 { -sign } else { sign };
            let angle = if m == n - 1 {
                r.range(-0.26, 0.26)
            } else {
                side * r.range(0.83, 1.23)
            };
            let dir = axis.rotate(Vec2::from_angle(angle));
            let along = if j == 0 {
                0.25 + 0.1875 * m as f32
            } else {
                [0.47, 0.85, 1.][m]
            };
            let bud = base.lerp(tip, along);
            let at = bud + dir * 0.008;
            wood(&mut out, bud, at + dir * 0.003, 0.0008, twig);
            let len = r.range(0.077, 0.088) / (scale * reach);
            blades.push(Leaf {
                at,
                dir,
                len,
                half: len * r.range(0.336, 0.393),
                color: green * r.range(0.83, 1.14),
                lean: Vec2::new(r.normal(), r.normal()) * 0.24,
                seed: r.u32(),
                line: false,
                wood: false,
            });
        }
    }
    out.extend(blades);
    out
}

pub(super) fn far_reach(growth: f32) -> f32 {
    1. + (growth - 1.) * (0.2 / 0.74)
}

// Distant fans collect the coverage of neighbouring shoots along
// each side twig separately. Leave openings between the forks.
pub(super) fn interior(
    i: usize,
    p: Vec2,
    seed: u32,
    spray: &[Leaf],
    growth: f32,
) -> Option<(Vec3, Vec3, f32)> {
    let mut distance = f32::MAX;
    for branch in spray.iter().filter(|l| l.wood && l.len > 0.05) {
        let q = p - branch.at;
        let along = q.dot(branch.dir).clamp(0.38 * branch.len, branch.len);
        distance = distance.min((q - branch.dir * along).length());
    }
    if distance > 0.103 {
        return None;
    }
    let key = seed ^ hash_u32(i as u32);
    let point = p.extend(0.);
    let edge = noise(point * 39., key);
    let grain = noise(point * (42. * scale(i, 1.)), key ^ 173);
    // The hidden shoots cover the area of the near fans they replace,
    // divided by the area of this card. At full growth the near fans
    // have spread 1.74 times and the far card only 1.20 times.
    let area = (growth / far_reach(growth)).powi(2);
    let reach = 0.055 * area / (1.74_f32 / 1.20).powi(2);
    if distance > reach + 0.063 * edge + 0.061 * grain {
        return None;
    }
    Some((
        GREEN * (1. + 0.26 * grain + 0.17 * edge),
        Vec3::new(edge, grain, 1.).normalize(),
        BLADE,
    ))
}

// Flattened fans lose thin branches and the ends of leaves together
// when filtered obliquely. The distant slots already carry groups of
// shoots. Only the more open single shoots need the stronger correction.
pub(super) fn cover(tex: &mut Tex, reach: f32) {
    let size = tex.size as usize;
    for (m, pixels) in tex.mips.iter_mut().enumerate().skip(1) {
        let n = size >> m;
        if n < SIDE {
            break;
        }
        for (index, pixel) in pixels.chunks_exact_mut(4).enumerate() {
            let slot = (index % n) * SIDE / n + (index / n * SIDE / n) * SIDE;
            let gain = if slot < NEAR {
                2.30
            } else if slot < NEAR + 3 {
                // At 32 pixels across the four shoots begin to
                // merge. Keep openings between the middle forks.
                match n / SIDE {
                    0..=16 => 1.,
                    32 if reach >= 1.5 => 1.14,
                    32 => 1.39,
                    _ => 1.74,
                }
            } else {
                1.
            };
            pixel[3] = (pixel[3] as f32 * gain) as u8;
        }
    }
}

/// The next spray of a chain grows from the axis of this one. In a small copy that axis is thinner than a pixel and vanishes, and the
/// next spray floats in the air. So it stays a pixel and a half wide, behind the leaves.
pub(super) fn hold(tex: &mut PbrTextures, things: &[Vec<Leaf>], tint: Vec3) {
    let size = tex.albedo.size as usize;
    let span = Leafage::Beech.span();
    for m in 1..tex.albedo.mips.len() {
        let n = size >> m;
        let cell = n / SIDE;
        if cell < 8 {
            break;
        }
        for (i, fan) in things.iter().enumerate() {
            for l in fan.iter().filter(|l| l.wood && l.at.x.abs() < 1e-4 && l.dir.x.abs() < 1e-3) {
                let c = cell as f32;
                let x = 0.5 * c;
                let [low, high] = [l.at.y, l.at.y + l.len].map(|y| (0.985 - 0.97 * y / span.y) * c);
                let half = (l.half / span.x * 0.94 * c).max(0.75);
                let color = (l.color * FLAT * tint).to_array().map(to_srgb8);
                for py in high.max(0.) as usize..(low.ceil() as usize).min(cell) {
                    for px in (x - half).round() as usize..((x + half).round() as usize).min(cell) {
                        let o = ((i / SIDE * cell + py) * n + i % SIDE * cell + px) * 4;
                        if tex.albedo.mips[m][o + 3] < 128 {
                            tex.albedo.mips[m][o..o + 3].copy_from_slice(&color);
                            tex.albedo.mips[m][o + 3] = 255;
                            // No light goes through a twig, and it is as rough as in the full picture.
                            tex.orm.mips[m][o + 1] = 178;
                            tex.orm.mips[m][o + 3] = 0;
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blade_pigment_tracks_the_measured_summer_spread() {
        for (slot, reach) in [(0, 1.), (10, 1.), (0, 1.74), (10, 1.74)] {
            let mut leaves = Vec::new();
            for seed in 0..64 {
                let fan = summer(slot, &mut Rng::new(seed), reach);
                leaves.extend(fan.into_iter().filter(|l| !l.line).map(|l| l.color));
            }
            let n = leaves.len() as f32;
            let mean = leaves.iter().copied().sum::<Vec3>() / n;
            assert!((mean - GREEN).abs().max_element() < 0.012);
            let spread = |axis: Vec3| {
                (leaves
                    .iter()
                    .map(|c| (*c - mean).dot(axis).powi(2))
                    .sum::<f32>()
                    / n)
                    .sqrt()
            };
            assert!((0.030..0.046).contains(&spread(Vec3::new(0.2126, 0.7152, 0.0722))));
            assert!((0.020..0.034).contains(&spread(Vec3::X - Vec3::Z)));
        }
    }

    /// What is really painted, with veins and dry margins: as bright as the measured leaves, with the blue of the oak. Near and far alike.
    #[test]
    fn painted_leaves_have_the_brightness_measured_and_the_blue_of_the_oak() {
        for reach in [1., 1.74] {
            let tex = paint_sprays(Leafage::Beech, 3, 1024, Vec3::ONE, reach, None);
            for (what, slots) in [("near", 0..NEAR), ("level 1", NEAR..NEAR + 3), ("level 2", NEAR + 3..SLOTS)] {
                let (mut sum, mut n) = (Vec3::ZERO, 0.);
                for (i, (c, o)) in tex.albedo.mips[0].chunks_exact(4).zip(tex.orm.mips[0].chunks_exact(4)).enumerate() {
                    // Only leaves let light through.
                    if c[3] >= 128 && o[3] > 40 && slots.contains(&(i / 1024 / 256 * SIDE + i % 1024 / 256)) {
                        sum += hex((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32);
                        n += 1.;
                    }
                }
                let mean = sum / n;
                println!("painted beech leaves, reach {reach}, {what}: {mean:.4}, sRGB {:?}", mean.to_array().map(to_srgb8));
                let bright = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
                assert!((bright(mean) / bright(Vec3::new(0.086, 0.142, 0.007)) - 1.).abs() < 0.08, "{what}: {mean}");
                assert!((0.026..0.034).contains(&mean.z), "{what}: {mean}");
            }
        }
    }

    #[test]
    fn distant_fill_shares_the_blade_pigment() {
        for slot in NEAR + 3..SLOTS {
            let fan = summer(slot, &mut Rng::new(23), 1.2);
            let mut samples = 0;
            for twig in fan.iter().filter(|l| l.wood && l.len > 0.05) {
                let p = twig.at + twig.dir * (twig.len * 0.7);
                if let Some((colour, normal, _)) = interior(slot, p, 23, &fan, 1.) {
                    // Undo the local variation using the two grain samples
                    // carried by the normal, then compare all three channels.
                    let gain = 1. + (0.26 * normal.y + 0.17 * normal.x) / normal.z;
                    assert!((colour / gain - GREEN).abs().max_element() < 1e-6);
                    samples += 1;
                }
            }
            assert!(samples > 0);
        }
    }

    #[test]
    fn no_giant_blades_on_distant_fans() {
        for i in 0..SLOTS {
            for seed in 0..48 {
                let reach = if seed % 2 == 0 || i >= NEAR + 3 {
                    1.
                } else {
                    1.74
                };
                let mut r = Rng::new(seed);
                let spray = spray(i, &mut r, reach);
                let blades = spray.iter().filter(|l| !l.line);
                assert_eq!(
                    blades.clone().count(),
                    (if (NEAR..NEAR + 3).contains(&i) {
                        if reach >= 1.5 { 34 } else { 68 }
                    } else {
                        17
                    }) * if reach > 1. { 4 } else { 1 }
                );
                for leaf in blades {
                    // Steepest chord of the bent card stretches by less than 2%.
                    let length = leaf.len * scale(i, reach) * reach;
                    assert!(length * 0.837 >= 0.05 && length * 1.02 <= 0.09);
                    for step in 0..=32 {
                        let v = step as f32 / 32.;
                        for side in [-1., 1.] {
                            let edge = shape(Leafage::Beech, v, side, leaf.seed);
                            let point = leaf.at
                                + leaf.dir * leaf.len * v
                                + leaf.dir.perp() * side * leaf.half * edge;
                            assert!(
                                point.x.abs() <= 0.29 && (0.0..=0.44).contains(&point.y),
                                "{i} {seed} {point}"
                            );
                        }
                    }
                }
            }
        }
    }
}
