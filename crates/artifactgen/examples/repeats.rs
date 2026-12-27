//! Lays tiles over a whole cliff or wall and looks at it from several distances under two suns, to find repeats by eye and with
//! `tools/repeats.py`. "grid" lays four fitting tiles in a square grid, the way it was before `Laying`, with as many pixels.
//! cargo run --release --example repeats -- FOLDER [cliff|granite|slate|basalt|sandstone|wall|rubble|mossy|brick] [grid]
use artifactgen::Tex;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
use artifactgen::util::*;
use rayon::prelude::*;
/// One texture at one place, smooth between its pixels.
fn read(t: &Tex, uv: Vec2, l: usize) -> Vec3 {
    let (w, h) = ((t.size >> l).max(1) as i32, (t.height >> l).max(1) as i32);
    let q = uv.rem_euclid(Vec2::ONE) * Vec2::new(w as f32, h as f32) - 0.5;
    let (f, m) = (q.floor(), &t.mips[l]);
    let d = q - f;
    let at = |i: i32, j: i32| { let o = (((f.y as i32 + j).rem_euclid(h) * w + (f.x as i32 + i).rem_euclid(w)) * 4) as usize; Vec3::new(m[o] as f32, m[o + 1] as f32, m[o + 2] as f32) / 255.0 };
    at(0, 0).lerp(at(1, 0), d.x).lerp(at(0, 1).lerp(at(1, 1), d.x), d.y)
}
fn look(s: &Sheet, uv: Vec2, px: f32) -> (Vec3, Vec3, Vec3) {
    let pixel = s.params.metres / Vec2::new(s.tex.albedo.size as f32, s.tex.albedo.height as f32);
    let l = ((px / pixel.max_element()).log2().round().max(0.0) as usize).min(s.tex.albedo.mips.len() - 1);
    let c = read(&s.tex.albedo, uv, l).to_array().map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    (Vec3::from(c), read(&s.tex.normal, uv, l) * 2.0 - 1.0, read(&s.tex.orm, uv, l))
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().cloned().unwrap_or("out/repeats".into());
    let grid = args.iter().any(|a| a == "grid");
    let only = args.get(1).filter(|a| *a != "grid").cloned().unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let cliff = SheetParams { material: Material::Cliff(Cliff::of(RockKind::Limestone)), metres: Vec2::splat(32.0), texture_size: 2048, ..Default::default() };
    // Wide and low, so a course runs far before it starts again.
    let wall = SheetParams { material: Material::Masonry(Masonry::of(Style::Cut, RockKind::Sandstone)), metres: Vec2::new(20.0, 5.0), texture_size: 4096, ..Default::default() };
    let other = |style, kind| SheetParams { material: Material::Masonry(Masonry::of(style, kind)), ..wall.clone() };
    let (rubble, brick) = (other(Style::Rubble, RockKind::Granite), other(Style::Brick, RockKind::Granite));
    let rock = |kind| SheetParams { material: Material::Cliff(Cliff::of(kind)), ..cliff.clone() };
    let far = || vec![("50m", 70.0, 0.85), ("300m", 200.0, 0.15)];
    let size = Vec2::new(200.0, 60.0);
    let (granite, slate, basalt, sandstone) = (rock(RockKind::Granite), rock(RockKind::Slate), rock(RockKind::Basalt), rock(RockKind::Sandstone));
    for (name, p, old, whole, views) in [("granite", granite, 16.0, size, far()), ("slate", slate, 16.0, size, far()), ("basalt", basalt, 16.0, size, far()), ("sandstone", sandstone, 16.0, size, far()), ("cliff", cliff, 16.0, Vec2::new(200.0, 60.0), vec![("10m", 14.0, 1.0), ("50m", 70.0, 0.85), ("300m", 200.0, 0.15)]), ("wall", wall, 5.0, Vec2::new(30.0, 15.0), vec![("10m", 14.0, 1.0), ("all", 30.0, 1.0)]), ("rubble", rubble.clone(), 5.0, Vec2::new(30.0, 15.0), vec![("10m", 14.0, 1.0)]), ("mossy", SheetParams { growth: Growth { moss: 0.55, ..Default::default() }, ..rubble.clone() }, 5.0, Vec2::new(30.0, 15.0), vec![("10m", 14.0, 1.0)]), ("brick", brick, 5.0, Vec2::new(30.0, 15.0), vec![("5m", 6.0, 1.0), ("all", 30.0, 1.0)])] {
        if !name.contains(&only) { continue }
        let small = SheetParams { metres: Vec2::splat(old), texture_size: 1024, ..p.clone() };
        let spread = (!grid).then(|| p.spread(whole, 2048).unwrap());
        let near: Vec<Sheet> = if grid { (0..4).map(|v| generate_sheet(&SheetParams { variant: v, ..small.clone() })).collect() } else { vec![] };
        let old_far = grid.then(|| small.broad(1024));
        let (near, far): (Vec<&Sheet>, &Sheet) = match &spread { Some(s) => (vec![&s.near], &s.wide), None => (near.iter().collect(), old_far.as_ref().unwrap()) };
        println!("{name}: near {:.1} s, wide layer {:.1} s", near.iter().map(|s| s.ms).sum::<f32>() / 1e3, far.ms / 1e3);
        let (mean, lay) = (spread.as_ref().map_or(far.mean(), |s| s.mean), p.laying().unwrap());
        for (view, across, keep) in views {
            // The grid had to fade out with distance. Without one the near tile stays, only softer.
            let keep = if grid { keep } else { lerp(1.0, 0.45, smoothstep(0.04, 0.13, across / 1500.0)) };
            let (w, h) = (1500usize, (1500.0 * (whole.y / whole.x).max(if across < whole.x { 0.6 } else { 0.0 })) as usize);
            let px = across / w as f32;
            let start = if across < whole.x { (whole - Vec2::new(w as f32, h as f32) * px).max(Vec2::ZERO) * 0.3 } else { Vec2::ZERO };
            for (side, sun) in [("left", Vec3::new(-0.55, 0.55, 0.63)), ("right", Vec3::new(0.80, 0.25, 0.55))] {
                let sun = sun.normalize();
                let one = |o: usize| -> ([u8; 3], u32) {
                    let at = Vec2::new((o % w) as f32, (o / w) as f32) * px + start;
                    let mut n = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
                    let mut reads = 1;
                    if grid {
                        let cell = (at / small.metres).floor();
                        n = look(near[(hash3(cell.x as i32, cell.y as i32, 0, 5) % 4) as usize], at / small.metres, px);
                    } else {
                        let taps = lay.taps(at);
                        let bend = lay.place(at).1;
                        let wide = px * (1.0 + bend.y).hypot(bend.x).max(1.0);
                        let got = taps.map(|t| if t.weight > 0.0 { look(near[0], t.uv, wide) } else { n });
                        reads = taps.iter().filter(|t| t.weight > 0.0).count() as u32;
                        for (g, w) in got.iter().zip(meet(taps.map(|t| t.weight), got.map(|g| g.2.x))) {
                            n = (n.0 + g.0 * w, n.1 + g.1 * w, n.2 + g.2 * w);
                        }
                        // The bands are bent, and the relief bends with them.
                        n.1 = Vec3::new(n.1.x - bend.x * n.1.y, n.1.y * (1.0 + bend.y), n.1.z);
                    }
                    let f = look(far, at / far.params.metres, px);
                    let green = if grid { (Vec3::ZERO, 0.0) } else { moss(f.2.z, n.2.z, px) };
                    let c = f.0.lerp(n.0 * f.0 / mean, keep).lerp(green.0, green.1);
                    let keep = keep * (1.0 - 0.4 * green.1);
                    // The wide layer tilts the near one.
                    let d = Vec3::new(n.1.x * keep + f.1.x, n.1.y * keep + f.1.y, n.1.z).normalize();
                    let light = 2.2 * d.dot(sun).max(0.0) * Vec3::new(1.0, 0.95, 0.86) + lerp(1.0, n.2.x, keep) * f.2.x * 0.6 * Vec3::new(0.75, 0.87, 1.0);
                    ((c * light * 0.8).to_array().map(to_srgb8), reads)
                };
                let all: Vec<_> = (0..w * h).into_par_iter().map(one).collect();
                let mut b = format!("P6 {w} {h} 255\n").into_bytes();
                b.extend(all.iter().flat_map(|a| a.0));
                std::fs::write(format!("{dir}/{name}_{view}_{side}.ppm"), b).unwrap();
                if side == "left" { println!("  {view}: {:.2} near taps a pixel", all.iter().map(|a| a.1 as f32).sum::<f32>() / all.len() as f32) }
            }
        }
    }
}
