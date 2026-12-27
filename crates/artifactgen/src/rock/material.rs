//! What the rock is made of, and what lives on it. Colours are linear reflectance with no light or shadow in them.
use super::field::{RockField, bed_coord};
use super::fracture::Role;
use super::lichen::Lichen;
use super::{RockKind, RockParams};
use crate::util::*;
use glam::Vec3;

pub struct Surface {
    pub albedo: Vec3,
    pub rough: f32,
    /// Crack mouths full of soil.
    pub dirt: f32,
}

/// Palette in sRGB hex: base, warm, dark, accent.
pub(crate) struct Pal {
    pub base: Vec3,
    pub warm: Vec3,
    pub dark: Vec3,
    pub pale: Vec3,
}
pub(crate) fn pal(k: RockKind) -> Pal {
    let p = |a, b, c, d| Pal { base: hex(a), warm: hex(b), dark: hex(c), pale: hex(d) };
    match k {
        RockKind::Granite => p(0x9a938a, 0xa98a74, 0x35322f, 0xc4beb4),
        RockKind::Sandstone => p(0xb1916a, 0xa8683f, 0x6d4a33, 0xcdb898),
        RockKind::Limestone => p(0x8a8c8c, 0x978a76, 0x55565a, 0xa6a7a3),
        RockKind::Basalt => p(0x464341, 0x5a4638, 0x262423, 0x6e6a64),
        RockKind::Slate => p(0x5d6266, 0x7a6857, 0x33373a, 0x82868a),
        RockKind::Quartzite => p(0x968f86, 0xb08a70, 0x6e665f, 0xcfcac2),
    }
}

/// Grain relief in field units. Hard crystals stand proud of soft ones.
pub fn grain_height(f: &RockField, p: Vec3, texel: f32, age: f32, l: &Lichen) -> f32 {
    let k = &f.p;
    let mm = 0.001 / f.scale;
    let g = (k.grain * mm).max(texel * 1.6);
    let fresh_polish = (1.0 - k.polish * 0.92) * lerp(0.5, 1.0, age);
    let mut h = match k.kind {
        RockKind::Granite => {
            // Crystals stand at different heights. Seams between them are tight, not grooves.
            let w = worley(p / g, k.seed ^ 81);
            let hard = unit(hash_u32(w.id ^ 1));
            let step = smoothstep(0.0, 0.5, w.f2 - w.f1);
            g * (0.15 * hard * step + 0.10 * noise(p / (g * 0.45).max(texel * 1.5), k.seed ^ 80)) * (0.5 + k.pitting)
        }
        RockKind::Quartzite => {
            // Sand grains fused solid: it breaks through the grains, so the face is sugary, with small conchoidal steps.
            let s = (1.2 * mm).max(texel * 1.6);
            s * 0.20 * noise(p / s, k.seed ^ 80) + 1.1 * mm * facets(p / (13.0 * mm).max(texel * 5.0), 0.08, k.seed ^ 79) + 0.7 * mm * fbm(p / (5.0 * mm).max(texel * 3.0), 3, 0.6, k.seed ^ 78) * (0.5 + k.pitting)
        }
        RockKind::Sandstone => {
            let g = (0.6 * mm).max(texel * 1.5);
            g * 0.42 * noise(p / g, k.seed ^ 82) + 1.4 * mm * noise(p / (5.0 * mm).max(texel * 3.0), k.seed ^ 83) * k.pitting
        }
        RockKind::Limestone => {
            0.9 * mm * fbm(p / (6.0 * mm).max(texel * 3.0), 3, 0.5, k.seed ^ 84) * (0.4 + k.pitting)
        }
        RockKind::Basalt => 0.8 * mm * fbm(p / (4.0 * mm).max(texel * 3.0), 2, 0.6, k.seed ^ 85) * (0.4 + k.pitting),
        RockKind::Slate => {
            let b = f.bed_normal;
            let q = p + b * p.dot(b) * 9.0;
            // Fine mica grain on split faces, and splinters along the leaves on broken ones. Neither is a smooth wave.
            let g = (2.2 * mm).max(texel * 1.8);
            0.30 * mm * fbm(q / (7.0 * mm).max(texel * 3.0), 2, 0.7, k.seed ^ 86) + 0.16 * mm * noise(p / g, k.seed ^ 89) + 0.9 * mm * facets(q / (16.0 * mm).max(texel * 6.0), 0.03, k.seed ^ 88)
        }
    } * fresh_polish;
    let sawn = f.sawn(p, f.fresh(p));
    if sawn > 0.0 {
        // The blade planes the grain flat and leaves its own grooves.
        h = lerp(h, h * 0.22 + f.grooves(p, f.coarse_normal(p), texel), sawn);
    }
    // A crust smooths the rock under it.
    h = lerp(h, h * 0.4 + l.tall * mm, l.cover);
    h
}

/// Everything at one point on the finished surface. `texel` is the texel size in field units.
pub fn shade(f: &RockField, p: Vec3, n: Vec3, big: Vec3, texel: f32, li: &Lichen) -> Surface {
    let k: &RockParams = &f.p;
    let mm = 0.001 / f.scale;
    let age = f.age(p).clamp(0.0, 1.0);
    let air = f.air(p);
    let pl = pal(k.kind);
    let blotch = fbm(p * 2.2, 4, 0.6, k.seed ^ 101);
    let mid = fbm(p * 9.0, 3, 0.5, k.seed ^ 102);
    let mc = k.mineral_contrast;
    let (mut c, mut rough);
    match k.kind {
        RockKind::Granite | RockKind::Quartzite => {
            let g = (k.grain * mm).max(texel * 1.4);
            let wp = p + Vec3::new(noise(p / g, 7), noise(p / g, 8), noise(p / g, 9)) * g * 0.35;
            let w = worley(wp / g, k.seed ^ 81);
            let (r, tone) = (unit(w.id), unit(hash_u32(w.id ^ 2)));
            if k.kind == RockKind::Granite {
                // Measured average modes: quartz 31, K-feldspar 26, plagioclase 31, mica 10.
                let (m, rr) = if r < 0.31 {
                    (hex(0x8d8a86) * lerp(0.75, 1.15, tone), 0.45)
                } else if r < 0.57 {
                    (pl.warm.lerp(hex(0xb9a797), tone) * lerp(0.9, 1.15, tone), 0.62)
                } else if r < 0.89 {
                    (hex(0xc2bdb4) * lerp(0.82, 1.08, tone), 0.66)
                } else {
                    (hex(0x24211f) * lerp(0.7, 1.7, tone), 0.42)
                };
                // Biotite also comes as fine flakes.
                let s = worley(p / (g * 0.42), k.seed ^ 103);
                let m = if unit(s.id) < 0.09 { m * 0.38 } else { m };
                // Texels larger than a crystal see the average of many.
                let mix = (hex(0x8d8a86) * 0.295 + (pl.warm + hex(0xb9a797)) * 0.133 + hex(0xc2bdb4) * 0.304 + hex(0x24211f) * 0.13) * 0.944;
                let m = mix.lerp(m, (k.grain * mm / (texel * 0.75)).powi(2).min(1.0));
                c = pl.base.lerp(m, mc);
                rough = lerp(0.72, rr, mc * 0.7);
            } else {
                let s = (1.6 * mm).max(texel * 1.4);
                c = pl.base * (1.0 + mc * (0.13 * noise(p / s, k.seed ^ 77) + 0.10 * noise(p / (s * 4.0), k.seed ^ 76)));
                c = c.lerp(pl.warm, smoothstep(0.1, 0.9, blotch) * 0.5);
                rough = 0.55;
            }
        }
        RockKind::Sandstone => {
            let s = bed_coord(p, f.bed_normal, k.seed);
            let fr = k.bedding;
            let b = noise(Vec3::new(s * fr * 1.1, 0.0, 1.0), k.seed ^ 111) * 0.9 + noise(Vec3::new(s * fr * 4.3, 2.0, 1.0), k.seed ^ 112) * 0.5 + noise(Vec3::new(s * fr * 13.0, 4.0, 1.0), k.seed ^ 113) * 0.28;
            c = pl.base.lerp(pl.warm, smoothstep(-0.2, 0.9, b) * (0.25 + 0.75 * k.bedding_visible));
            c = c.lerp(pl.pale, smoothstep(0.1, 0.9, -b) * (0.2 + 0.7 * k.bedding_visible));
            let g = (0.7 * mm).max(texel);
            c *= 1.0 + 0.20 * mc * noise(p / g, k.seed ^ 114) + 0.10 * mc * noise(p / (g * 2.7), k.seed ^ 115);
            rough = 0.90;
        }
        RockKind::Limestone => {
            c = pl.base.lerp(pl.pale, smoothstep(-0.5, 0.7, blotch + 0.5 * mid));
            let s = bed_coord(p, f.bed_normal, k.seed) * k.bedding * 2.0;
            c = c.lerp(pl.warm, 0.35 * smoothstep(0.1, 0.7, noise(Vec3::new(s, 0.0, 3.0), k.seed ^ 116)));
            // Shell crumbs.
            let w = worley(p / (7.0 * mm).max(texel * 2.0), k.seed ^ 117);
            if unit(w.id) < 0.22 && w.f1 < 0.33 {
                c = c.lerp(pl.pale * 1.05, 0.5 * mc);
            }
            c *= 1.0 + 0.12 * mc * noise(p / (2.0 * mm).max(texel), k.seed ^ 118);
            rough = 0.82;
        }
        RockKind::Basalt => {
            c = pl.base * (1.0 + 0.25 * blotch);
            let w = worley(p / (4.0 * mm).max(texel * 1.8), k.seed ^ 119);
            let r = unit(w.id);
            if w.f1 < 0.34 {
                if r < 0.03 {
                    c = c.lerp(hex(0x6e6b3a), mc); // olivine
                } else if r < 0.30 {
                    c = c.lerp(pl.pale, 0.7 * mc); // plagioclase laths
                }
            }
            c *= 1.0 + 0.16 * mc * noise(p / (1.5 * mm).max(texel), k.seed ^ 120);
            rough = 0.74;
        }
        RockKind::Slate => {
            let s = f.bed(p);
            let b = noise(Vec3::new(s * k.bedding * 3.0, 0.0, 4.0), k.seed ^ 121);
            c = pl.base.lerp(pl.pale, smoothstep(0.0, 0.8, b) * 0.6).lerp(pl.dark, smoothstep(0.0, 0.8, -b) * 0.5);
            // Pyrite in slate rusts, and the stain spreads over whole split faces.
            c = c.lerp(pl.warm, smoothstep(0.0, 0.7, blotch + 0.6 * mid) * (0.15 + 0.6 * k.iron_stain));
            c *= 1.0 + 0.10 * mc * noise(p / (1.2 * mm).max(texel), k.seed ^ 122);
            // Leaves split to a silky mica face.
            rough = lerp(0.72, 0.46, smoothstep(0.75, 0.98, n.dot(f.bed_normal).abs()));
        }
    }
    let raw = match k.kind {
        RockKind::Limestone => inner_limestone(f, p, texel, blotch, mid),
        RockKind::Slate => inner_slate(f, p, texel, blotch),
        RockKind::Sandstone => inner_sandstone(f, p, texel, blotch, mid),
        _ => c,
    };
    let raw = if k.kind == RockKind::Basalt {
        // Inside it never met the air: blue-grey, and darker than the rusty skin.
        raw * Vec3::new(0.80, 0.86, 0.90)
    } else {
        raw
    };
    let raw_rough = rough;

    // Weathering rind: iron oxidises, feldspar turns to chalk, contrast fades.
    let rind = age * (0.35 + 0.65 * k.weathering);
    let lum = c.dot(Vec3::new(0.21, 0.72, 0.07));
    let flat = pl.base * lerp(0.8, 1.05, 0.5 + 0.5 * mid);
    c = c.lerp(flat.lerp(Vec3::splat(lum), 0.35), rind * 0.34);
    let iron = k.iron_stain * smoothstep(0.0, 1.0, 0.45 + 0.75 * blotch + 0.35 * mid) * rind;
    c = c.lerp(c * Vec3::new(1.10, 0.74, 0.47), iron.min(1.0) * 0.85);

    // Each broken face was open to water for a different time, so stains change at the edges between faces.
    if k.blockiness > 0.0 {
        let id = f.face(p);
        let (a, b) = (unit(hash_u32(id ^ 21)), unit(hash_u32(id ^ 22)));
        c *= 1.0 + 0.22 * (a - 0.5) * k.blockiness;
        let rust = smoothstep(0.78, 0.98, b) * (0.35 + 0.65 * k.iron_stain) * smoothstep(-0.5, 0.4, mid + 0.4 * blotch);
        c = c.lerp(c * Vec3::new(1.12, 0.76, 0.50), rust * 0.8);
    }

    // Broad patches. Sun and wind bleach the tops, the foot stays damp, and rust gathers where rain never rinses.
    if k.patches > 0.0 {
        let w = k.patches * smoothstep(0.1, 0.7, age);
        let (one, two) = (fbm(p * 1.15 + 5.0, 3, 0.7, k.seed ^ 145), fbm(p * 1.7 - 3.0, 4, 0.6, k.seed ^ 146));
        let high = (p.y - f.base) * f.scale / k.extent().y;
        c *= 1.0 + 0.60 * w * one;
        c = c.lerp(c * Vec3::new(1.10, 0.97, 0.80), (w * smoothstep(0.0, 0.6, two)).min(1.0) * 0.7);
        let sun = smoothstep(0.15, 0.85, big.y) * smoothstep(0.30, 0.75, high + 0.35 * one) * smoothstep(0.44, 0.53, air);
        let grey = c.dot(Vec3::new(0.21, 0.72, 0.07));
        c = c.lerp(c.lerp(Vec3::splat(grey), 0.45) * 1.38, (w * sun).min(1.0) * 0.75);
        let damp = (w * (1.15 * smoothstep(0.46, 0.04, high + 0.30 * two + 0.03 * mid) + 0.45 * smoothstep(0.47, 0.36, air) * smoothstep(-0.2, 0.5, one))).min(1.0);
        c = c.lerp(c * Vec3::new(0.46, 0.47, 0.44), damp);
        rough = lerp(rough, rough * 0.80, damp);
        let dry = smoothstep(0.10, -0.35, big.y) * smoothstep(-0.25, 0.45, two + 0.3 * mid);
        c = c.lerp(c * Vec3::new(1.18, 0.74, 0.44), (w * dry * (0.35 + k.iron_stain)).min(1.0));
    }

    // Cracks: rust creeps out from the walls, dark soil sits in the mouth.
    let mut dirt = 0f32;
    let tight = f.tight(p);
    for cr in f.near_cracks(p) {
        let Some(h) = cr.hit(p, 0.10) else { continue };
        let open = if cr.role == Role::Vein { h.open } else { f.hairline(h.open, tight) }.max(1e-4);
        if cr.role == Role::Vein {
            let v = smoothstep(1.0, 0.75, h.d.abs() / (open * 0.5).max(texel * 0.7));
            if v > 0.0 {
                let col = if k.kind == RockKind::Basalt { hex(0x8f8468) } else if matches!(k.kind, RockKind::Limestone) { hex(0xd9d5cc) } else { hex(0xc9c5bd) };
                let tone = 1.0 + 0.12 * noise(p / (3.0 * mm).max(texel), k.seed ^ 131);
                c = c.lerp(col * tone, v * 0.85);
                rough = lerp(rough, 0.42, v);
            }
            continue;
        }
        let halo = (-h.d.abs() / (8.0 * mm + open * 1.5)).exp() * (1.0 - h.along * 0.6);
        c = c.lerp(c * Vec3::new(1.0, 0.72, 0.48), halo * (0.25 + 0.6 * k.iron_stain) * rind);
        let w = (open * (0.6 + 0.8 * k.weathering)).max(texel * 0.55);
        // A crack thinner than a texel only covers part of it.
        let part = (open * (1.0 + 1.6 * k.weathering) / (texel * 1.1)).min(1.0);
        dirt = dirt.max(smoothstep(1.0, 0.35, h.d.abs() / w) * part);
    }

    // Rain carries algae and dust down the same paths for years.
    let flow = f.flow(p);
    let streak = 0.55 + 0.9 * fbm(Vec3::new(p.x * 13.0, p.y * 1.7, p.z * 13.0), 3, 0.5, k.seed ^ 132);
    let steep = smoothstep(0.95, 0.45, big.y);
    let run = k.runoff * smoothstep(0.25, 0.85, flow * (0.6 + 0.8 * streak)) * (0.35 + 0.65 * steep) * age;
    c = c.lerp(c * Vec3::new(0.40, 0.40, 0.37), run.min(1.0) * 0.9);

    if li.cover > 0.0 {
        c = c.lerp(li.color * (1.0 + 0.10 * noise(p / (4.0 * mm), k.seed ^ 133)), li.cover * 0.97);
        rough = lerp(rough, 0.92, li.cover);
    }

    // Freshly broken rock shows its real colour.
    let fresh = 1.0 - smoothstep(0.1, 0.8, age);
    c = c.lerp(raw * 1.06, fresh);
    rough = lerp(rough, raw_rough, fresh);

    // Polish and scratches.
    rough = lerp(rough, rough * 0.72, k.polish);
    let scr = f.scratches(p, texel);
    if scr != 0.0 {
        let t = (scr.abs() / (0.7 * mm)).min(1.0);
        c = c.lerp(raw * 1.18, t * 0.35);
        rough = lerp(rough, (rough + 0.12).min(1.0), t);
    }

    // Soil fills cracks and hollows and splashes up from the ground.
    let hollow = smoothstep(0.50, 0.36, air) * smoothstep(-0.2, 0.7, big.y + 0.4);
    let height = (p.y - f.base) * f.scale;
    let foot = (0.12 * k.extent().y).min(0.16);
    let splash = smoothstep(foot, 0.0, height + 0.4 * foot * mid) * 0.75;
    let earth = hex(0x57452f) * (1.0 + 0.3 * mid + 0.2 * noise(p / (2.5 * mm).max(texel), k.seed ^ 134));
    let s = (1.0 - f.fresh(p).0) * (k.soil * (hollow * (0.7 + 0.6 * mid) + splash * (0.8 + 0.5 * blotch))).clamp(0.0, 0.92);
    c = c.lerp(earth, s);
    c = c.lerp(earth * 0.45, dirt * 0.88);
    rough = lerp(rough, 0.95, s.max(dirt));
    let dust = k.dust * smoothstep(0.55, 0.95, n.y) * (0.45 + 0.5 * mid) * age;
    c = c.lerp(hex(0x9c8c74), dust.clamp(0.0, 0.7) * 0.55);

    // Moss. The cushion itself is already in the mesh.
    let moss = f.moss(p);
    if moss > 0.0 {
        let t = moss_cover(f, p, texel);
        let m = moss_pigment(f, p, texel, mid, moss);
        c = c.lerp(m, t);
        rough = lerp(rough, 1.0, t);
    }

    c = c * k.tint * k.brightness;
    if k.wet > 0.0 {
        // Water in the pores traps light and lays a smooth film.
        let w = k.wet * smoothstep(-0.6, 0.6, 0.5 + mid + flow);
        c *= 1.0 - 0.5 * w * (1.0 - moss.min(1.0) * 0.5);
        rough = lerp(rough, 0.16, w * 0.85);
    }
    Surface { albedo: c.clamp(Vec3::splat(0.008), Vec3::splat(0.88)), rough: rough.clamp(0.08, 1.0), dirt }
}
/// Sandstone on the inside: old dunes cut by younger ones. Fine lines slope inside each bed and stop at the next one, and
/// every grain of sand shows.
fn inner_sandstone(f: &RockField, p: Vec3, texel: f32, blotch: f32, mid: f32) -> Vec3 {
    let k = &f.p;
    let mm = 0.001 / f.scale;
    let s = bed_coord(p, f.bed_normal, k.seed);
    // Beds of uneven thickness; their floors sag where the wind scoured them.
    let t = s * k.bedding * 0.55 + 0.35 * noise(p * 1.9, k.seed ^ 521) + 0.6 * noise(Vec3::new(s * 2.0, 0.0, 0.0), k.seed ^ 522);
    let (i, u) = (t.floor(), t - t.floor());
    let h = hash_u32(i as i32 as u32 ^ k.seed ^ 0x5a4d);
    let (a, b) = basis(f.bed_normal);
    let turn = unit(h) * 6.283;
    let lee = a * turn.cos() + b * turn.sin();
    // The slope of a dune flattens towards its foot.
    let run = s + p.dot(lee) * lerp(0.10, 0.42, unit(hash_u32(h ^ 1))) * smoothstep(0.0, 0.7, u) + 0.004 * noise(p * 9.0, k.seed ^ 523);
    let mut c = hex(0xa58a68).lerp(hex(0xa9764f), 0.45 * unit(hash_u32(h ^ 2)) + 0.25 * smoothstep(0.0, 0.8, blotch));
    for (gap, much, seed) in [(17.0f32, 0.07f32, 524u32), (6.0, 0.08, 525), (2.4, 0.06, 526)] {
        if gap * mm > texel * 2.0 {
            c *= 1.0 + much * noise(Vec3::new(run / (gap * mm), i, 0.5), k.seed ^ seed);
        }
    }
    c *= lerp(0.90, 1.0, smoothstep(0.0, 0.05, u)) * (1.0 + 0.06 * mid);
    // Coarse and fine sand settled in patches, and iron gathered in small knots.
    c *= 1.0 + 0.10 * noise(p / (4.5 * mm).max(texel * 1.5), k.seed ^ 528) + 0.09 * noise(p / (14.0 * mm), k.seed ^ 529);
    let knot = worley(p / (26.0 * mm), k.seed ^ 530);
    if unit(knot.id) < 0.16 {
        c = c.lerp(hex(0x74452b), 0.55 * smoothstep(lerp(0.08, 0.20, unit(hash_u32(knot.id))), 0.03, knot.f1));
    }
    // Grains: clear quartz, rusty ones, a few dark.
    let g = worley(p / (0.9 * mm).max(texel * 1.3), k.seed ^ 527);
    let r = unit(g.id);
    let fade = (0.9 * mm / (texel * 1.3)).min(1.0);
    c *= 1.0 + fade.max(0.35) * if r < 0.05 { -0.55 } else if r < 0.35 { 0.20 } else { 0.22 * (r - 0.7) };
    c
}
/// Slate on the inside: mud pressed into blue-grey leaves, with thin ribbons of paler silt, and now and then a speck of
/// pyrite. Rust only comes once air gets in.
fn inner_slate(f: &RockField, p: Vec3, texel: f32, blotch: f32) -> Vec3 {
    let k = &f.p;
    let mm = 0.001 / f.scale;
    // The old mud layers were folded before the leaves formed, so ribbons cross the leaves at an angle.
    let old = (f.bed_normal + Vec3::new(0.32, 0.0, 0.18)).normalize();
    let s = (p.dot(old) + 0.035 * noise(p * 1.7, k.seed ^ 501) + 0.006 * noise(p * 7.0, k.seed ^ 502)) / mm;
    let mut c = hex(0x545a5e) * (1.0 + 0.07 * blotch);
    for (gap, seed, much) in [(55.0f32, 503u32, 0.16f32), (13.0, 504, 0.10), (3.4, 505, 0.07)] {
        if gap * mm > texel * 2.0 {
            c *= 1.0 + much * noise(Vec3::new(s / gap, 0.0, 0.5), k.seed ^ seed);
        }
    }
    let n = (s / 70.0).floor();
    let h = hash_u32(n as i32 as u32 ^ k.seed ^ 0x51a7);
    if unit(h) < 0.4 {
        let wide = lerp(1.0, 5.0, unit(hash_u32(h ^ 1)).powi(3));
        let off = (s - (n + 0.2 + 0.6 * unit(hash_u32(h ^ 2))) * 70.0).abs();
        c = c.lerp(hex(0x7f817d), 0.45 * smoothstep(wide, wide * 0.5, off));
    }
    c *= 1.0 + 0.09 * noise(p / (1.1 * mm).max(texel), k.seed ^ 506);
    let v = worley(p / (11.0 * mm), k.seed ^ 507);
    if unit(v.id) < 0.06 {
        c = c.lerp(hex(0x8f8352), 0.7 * smoothstep(0.10, 0.06, v.f1));
    }
    c
}
/// Limestone on the inside: lime mud in beds, shell crumbs and whole shells cut across, and dark seams where the rock
/// dissolved under its own weight. Everything runs through the stone, so any cut shows its own slice of it.
fn inner_limestone(f: &RockField, p: Vec3, texel: f32, blotch: f32, mid: f32) -> Vec3 {
    let k = &f.p;
    let mm = 0.001 / f.scale;
    let s = bed_coord(p, f.bed_normal, k.seed);
    // Each bed settled in its own water: some pale and fine, some grey, some full of shells.
    let t = s * k.bedding * 0.9 + 0.10 * mid;
    let (i, u) = (t.floor(), t - t.floor());
    let bed = |i: f32| { let h = hash_u32(i as i32 as u32 ^ k.seed ^ 0x11e5); (hex(0x968b76).lerp(hex(0x7f7d77), unit(h)).lerp(hex(0xa89b82), unit(hash_u32(h)).powi(2)), unit(hash_u32(h ^ 9))) };
    let (a, b) = (bed(i), bed(i + 1.0));
    let w = smoothstep(0.86, 1.0, u);
    let (mut c, shells) = (a.0.lerp(b.0, w), lerp(a.1, b.1, w));
    c *= 1.0 + 0.10 * blotch + 0.07 * mid + 0.06 * noise(Vec3::new(s * 60.0, 1.0, 0.0), k.seed ^ 481);
    // Burrows of small animals, filled with darker mud.
    let q = p + f.bed_normal * p.dot(f.bed_normal) * 0.9;
    c *= 1.0 - 0.16 * smoothstep(0.30, 0.55, fbm(q / (32.0 * mm), 3, 0.5, k.seed ^ 482));
    // Shells: thin curved plates, seen as arcs and rings. The larger ones are filled with clear crystal.
    for (size, share, seed) in [(24.0, 0.30, 483u32), (10.0, 0.45, 484), (4.5, 0.55, 485)] {
        let g = size * mm;
        if g < texel * 2.5 {
            continue;
        }
        let v = worley(p / g, k.seed ^ seed);
        let h = hash_u32(v.id);
        if unit(h) > share * (0.35 + 0.9 * shells) {
            continue;
        }
        let r = lerp(0.18, 0.40, unit(hash_u32(h ^ 1)));
        // Only part of the plate is left.
        let dir = Rng::new(h as u64).dir();
        let part = noise(p / (g * 0.45) + dir * 9.0, h) + lerp(-0.45, 0.10, unit(hash_u32(h ^ 2)));
        // No shell is a perfect ring: it was squashed, bent and chipped before it was buried.
        let bent = v.f1 * (1.0 + 0.55 * noise(p / (g * 0.42) - dir * 5.0, h ^ 4) + 0.25 * noise(p / (g * 0.17), h ^ 5));
        let rim = smoothstep(0.065, 0.02, (bent - r).abs() - texel / g * 0.3) * smoothstep(-0.05, 0.10, part) * lerp(0.35, 1.0, unit(hash_u32(h ^ 6)));
        let fill = smoothstep(r, r - 0.06, bent) * if unit(hash_u32(h ^ 3)) < 0.35 { 0.45 } else { 0.0 };
        c = c.lerp(hex(0x77736c), fill * 0.8);
        c = c.lerp(hex(0xc4bba9), rim * 0.75);
    }
    // Sand-sized crumbs of the same.
    c *= 1.0 + 0.13 * noise(p / (1.3 * mm).max(texel), k.seed ^ 486) + 0.07 * noise(p / (3.5 * mm).max(texel * 1.5), k.seed ^ 487);
    // Pressure seams: jagged dark lines along some beds, like a heartbeat on paper.
    let z = s + (8.0 * facets(p / (13.0 * mm), 0.02, k.seed ^ 488) + 5.0 * noise(p / (6.0 * mm), k.seed ^ 489) + 14.0 * noise(p / (90.0 * mm), k.seed ^ 490)) * mm;
    let gap = 0.21;
    let n = (z / gap).floor();
    let h = hash_u32(n as i32 as u32 ^ k.seed ^ 0x57f1);
    if unit(h) < 0.75 {
        let at = (n + 0.2 + 0.6 * unit(hash_u32(h))) * gap;
        let thick = (0.7 * mm).max(texel * 0.7) * (1.0 + 0.8 * noise(p / (30.0 * mm), k.seed ^ 491)).max(0.15);
        c = c.lerp(hex(0x54432f), 0.75 * smoothstep(thick * 1.6, thick * 0.4, (z - at).abs()));
    }
    c
}
/// Share of this spot that moss hides. The rim breaks up into single shoots.
pub fn moss_cover(f: &RockField, p: Vec3, texel: f32) -> f32 {
    let moss = f.moss(p);
    if moss <= 0.0 {
        return 0.0;
    }
    let mm = 0.001 / f.scale;
    let tuft = worley(p / (6.5 * mm).max(texel * 2.2), f.p.seed ^ 135);
    smoothstep(0.0, 0.22, moss + 0.10 - 0.42 * tuft.f1 * (1.0 - smoothstep(0.3, 1.1, moss)) + 0.10 * noise(p / (28.0 * mm), f.p.seed ^ 149))
}
// Below two samples per feature, fade relief instead of inflating it to fit the grid.
fn resolved(width: f32, texel: f32) -> f32 {
    smoothstep(1.0, 2.0, width / texel)
}

/// Millimetre shoots on tufts and cushions. Both normal and sky taps sample this surface.
pub fn moss_height(f: &RockField, p: Vec3, texel: f32) -> f32 {
    let mm = 0.001 / f.scale;
    let layer = |width: f32, top: f32, salt| {
        let weight = resolved(width * mm, texel);
        if weight == 0.0 { return 0.0 }
        weight * (top - worley(p / (width * mm), f.p.seed ^ salt).f1)
    };
    // Match the height spread of LOD0 star and feather moss at 1.54 mm per texel.
    // These are amplitudes of the cell fields, not the height of a whole shoot.
    layer(3.2, 0.9, 136) * 9.4 * mm + layer(15.0, 0.8, 138) * 21.0 * mm + layer(38.0, 0.8, 144) * 4.6 * mm
}

pub(super) fn moss_pigment(f: &RockField, p: Vec3, texel: f32, mid: f32, moss: f32) -> Vec3 {
    let k = &f.p;
    let mm = 0.001 / f.scale;
    let shoot = worley(p / (3.2 * mm), k.seed ^ 136);
    let tone = 0.5 + 0.5 * fbm(p * 7.0, 3, 0.6, k.seed ^ 137);
    // A few centimetres of intergrowth. No whole cell changes species at its edge.
    let patch = noise(p * (f.scale / 0.075), k.seed ^ 142);
    let kind = 0.35 * patch + 0.675 + 0.9 * noise(p * (f.scale / 0.45), k.seed ^ 147);
    let tuft = worley(p / (15.0 * mm).max(texel * 2.0), k.seed ^ 138);
    let dry = smoothstep(0.25, 0.75, noise(p * (f.scale / 0.16), k.seed ^ 148) + 0.35 * mid) + 0.5 * (1.0 - smoothstep(0.1, 0.6, moss));
    moss_color(kind, tone, dry, shoot, tuft, resolved(3.2 * mm, texel))
}

fn moss_color(kind: f32, tone: f32, dry: f32, shoot: Cell, tuft: Cell, detail: f32) -> Vec3 {
    let mix = smoothstep(0.39, 0.71, kind);
    let deep = hex(0x222d10).lerp(hex(0x343d14), mix);
    let young = hex(0x567029).lerp(hex(0x838d36), mix);
    // Different shoots expose different proportions of new tips and old brown leaves.
    // Both traits belong to the shoot, independent of the depth of the gap around it.
    let age = (unit(shoot.id) - 0.5) * detail;
    let hue = (unit(hash_u32(shoot.id ^ 143)) - 0.5) * detail;
    let green = deep.lerp(young, (0.375 + 0.55 * tone) * 0.45);
    let tip = Vec3::new(0.24, 0.54, 0.64);
    let ochre = Vec3::new(0.40, -0.10, -0.20);
    let m = green * 0.68 * lerp(0.92, 1.08, unit(tuft.id)) * (Vec3::ONE - age * tip + hue * ochre);
    m.lerp(hex(0x8a6f36) * 0.64, dry.min(1.0) * 0.6)
}

#[test]
fn pigment_same_moss_in_gap_and_on_top() {
    let cell = |f1| Cell { f1, id: 42, center: Vec3::ZERO, f2: 1.0 };
    let at = |d| moss_color(0.7, 0.4, 0.1, cell(d), cell(d), 1.0);
    assert_eq!(at(0.1), at(0.9));
}

#[test]
fn moss_species_mix_and_unresolved_shoots_fade() {
    let at = |kind, id, detail| {
        let cell = || Cell { f1: 0.2, id: 42, center: Vec3::ZERO, f2: 1.0 };
        moss_color(kind, 0.4, 0.1, Cell { id, ..cell() }, cell(), detail)
    };
    assert!(at(0.549, 0, 1.0).distance(at(0.551, 0, 1.0)) < 0.001);
    assert_ne!(at(0.55, 0, 1.0), at(0.55, u32::MAX, 1.0));
    assert_eq!(at(0.55, 0, resolved(3.2, 4.0)), at(0.55, u32::MAX, resolved(3.2, 4.0)));
}

#[test]
fn pigment_bubble_depth_only_affects_shape_and_sky() {
    let mut f = RockField::build(&super::RockParams { kind: RockKind::Basalt, sim_resolution: 40, pitting: 1.0, ..Default::default() });
    let li = Lichen { cover: 0.0, color: Vec3::ZERO, tall: 0.0, shut: 0.0 };
    let cell = 0.001 / f.scale;
    for i in 0..4096 {
        let mut p = Vec3::new((i%64) as f32 * 0.01 - 0.32, 0.9, (i/64) as f32 * 0.01 - 0.32);
        for _ in 0..12 { p.y -= f.skin(p, cell); }
        p.y -= 2.0 * cell;
        if f.in_bubble(p, cell) > 0.3 {
            let color = |f: &RockField| shade(f, p, Vec3::Y, Vec3::Y, cell, &li).albedo;
            let inside = color(&f);
            f.p.pitting = 0.0;
            assert_eq!(inside, color(&f));
            return;
        }
    }
    panic!("no bubble sampled");
}
