//! Writes pictures of repeating surfaces: cargo run --release --example sheets -- FOLDER [FILTER]
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::skin::*;
use artifactgen::rock::RockKind;
use artifactgen::util::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/sheets".into());
    let only = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let mut all: Vec<(String, SheetParams)> = vec![];
    let base = SheetParams { texture_size: 1024, ..Default::default() };
    for (st, k) in [(Style::Cut, RockKind::Sandstone), (Style::Rubble, RockKind::Quartzite), (Style::Slates, RockKind::Slate), (Style::Ashlar, RockKind::Limestone), (Style::Brick, RockKind::Sandstone)] {
        all.push((format!("masonry_{st:?}"), SheetParams { material: Material::Masonry(Masonry::of(st, k)), metres: Vec2::splat(if st == Style::Brick { 1.8 } else { 3.0 }), ..base.clone() }));
    }
    for k in [RockKind::Granite, RockKind::Sandstone, RockKind::Limestone, RockKind::Basalt, RockKind::Slate] {
        all.push((format!("cliff_{k:?}"), SheetParams { material: Material::Cliff(Cliff::of(k)), metres: Vec2::splat(10.0), ..base.clone() }));
    }
    all.push(("plaster".into(), SheetParams { material: Material::Plaster(Plaster::default()), metres: Vec2::splat(3.0), ..base.clone() }));
    all.push(("metal".into(), SheetParams { material: Material::Metal(Metal::default()), metres: Vec2::new(2.4, 1.8), ..base.clone() }));
    for t in TreeKind::ALL {
        all.push((format!("bark_{t:?}"), SheetParams { material: Material::Bark(Bark { tree: t, ..Default::default() }), metres: Vec2::splat(1.5), growth: Growth::NONE, ..base.clone() }));
    }
    for c in Cover::ALL {
        all.push((format!("roof_{c:?}"), SheetParams { material: Material::Roof(Roof::of(c)), metres: Vec2::splat(2.4), ..base.clone() }));
    }
    all.push(("road".into(), SheetParams { material: Material::Road(Road::default()), metres: Vec2::splat(4.0), growth: Growth::NONE, ..base.clone() }));
    all.push(("ice".into(), SheetParams { material: Material::Ice(Ice::default()), metres: Vec2::splat(6.0), growth: Growth::NONE, ..base.clone() }));
    for (n, p) in all.iter().filter(|a| a.0.to_lowercase().contains(&only)) {
        let s = generate_sheet(p);
        println!("{n}: {:.1} s, {}x{}, {:.0} mm deep", s.ms / 1e3, s.height.width, s.height.height, (s.height.high - s.height.low) * 1e3);
        // A flat board in low sun, lit by its own normals: colour, then light.
        let (w, h) = (s.height.width as usize, s.height.height as usize);
        let sun = Vec3::new(-0.62, 0.48, 0.62).normalize();
        let mut b = format!("P6 {w} {h} 255\n").into_bytes();
        for o in 0..w * h {
            let (c, nn, a) = (&s.tex.albedo.mips[0][o * 4..], &s.tex.normal.mips[0][o * 4..], s.tex.orm.mips[0][o * 4] as f32 / 255.0);
            let d = (Vec3::new(nn[0] as f32, nn[1] as f32, nn[2] as f32) / 127.5 - 1.0).normalize();
            // The sun is cut off by whatever stands up towards it.
            let (x, y) = ((o % w) as f32, (o / w) as f32);
            let px = p.metres.x / w as f32;
            let h0 = s.height.metres(x as u32, y as u32);
            let mut lit = 1f32;
            for i in 1..40 {
                let f = i as f32 * 1.25;
                let g = sun.truncate() / sun.z * f * px;
                let q = s.height.metres(((x + g.x / px).rem_euclid(w as f32)) as u32, ((y - g.y / px).rem_euclid(h as f32)) as u32);
                lit = lit.min(1.0 - ((q - h0 - f * px * 1.0) / (0.6 * px)).clamp(0.0, 1.0));
            }
            let l = 2.3 * d.dot(sun).max(0.0) * lit * Vec3::new(1.0, 0.95, 0.86) + a * (0.55 + 0.25 * d.y) * Vec3::new(0.75, 0.87, 1.0);
            for k in 0..3 {
                b.push(to_srgb8(hex((c[k] as u32) << 16).x * l[k] * 0.8));
            }
        }
        std::fs::write(format!("{dir}/{n}.ppm"), b).unwrap();
    }
}
