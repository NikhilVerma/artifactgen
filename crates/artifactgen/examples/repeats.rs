//! Lays tiles over a whole cliff or wall and looks at it from several distances, to find repeats by eye.
//! cargo run --release --example repeats -- FOLDER
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
use artifactgen::util::*;
use rayon::prelude::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/repeats".into());
    std::fs::create_dir_all(&dir).unwrap();
    let cliff = SheetParams { material: Material::Cliff(Cliff::of(RockKind::Limestone)), metres: Vec2::splat(16.0), texture_size: 1024, ..Default::default() };
    let wall = SheetParams { material: Material::Masonry(Masonry::of(Style::Cut, RockKind::Sandstone)), metres: Vec2::splat(5.0), texture_size: 1024, ..Default::default() };
    for (name, p, whole, views) in [("cliff", cliff, Vec2::new(200.0, 60.0), vec![("10m", 14.0), ("50m", 70.0), ("300m", 200.0)]), ("wall", wall, Vec2::new(30.0, 15.0), vec![("all", 30.0)])] {
        let near: Vec<Sheet> = (0..4).map(|v| generate_sheet(&SheetParams { variant: v, ..p.clone() })).collect();
        // One wide, calm layer over all of it. Its size shares no factor with the near tile.
        let far = p.broad(1024);
        let mean = far.mean();
        for (view, across) in views {
            // How much of the near tile is left: all of it to 40 m, none beyond 250.
            let keep = match view { "50m" => 0.85, "300m" => 0.15, _ => 1.0 };
            let (w, h) = (1500usize, (1500.0 * (whole.y / whole.x).max(if across < whole.x { 0.6 } else { 0.0 })) as usize);
            let px = across / w as f32;
            let sun = Vec3::new(-0.55, 0.55, 0.63).normalize();
            let row = |y: usize| -> Vec<u8> { (0..w).flat_map(|x| {
                let at = Vec2::new(x as f32, y as f32) * px + whole * 0.21 * (across < whole.x) as u32 as f32;
                let look = |s: &Sheet, at: Vec2| {
                    let l = ((px / (s.params.metres.x / s.tex.albedo.size as f32)).log2().round().max(0.0) as usize).min(s.tex.albedo.mips.len() - 1);
                    let (tw, th) = ((s.tex.albedo.size >> l).max(1) as f32, (s.tex.albedo.height >> l).max(1) as f32);
                    let uv = (at / s.params.metres).fract();
                    let o = ((uv.y * th) as usize * tw as usize + (uv.x * tw) as usize) * 4;
                    let (c, n) = (&s.tex.albedo.mips[l][o..], &s.tex.normal.mips[l][o..]);
                    (Vec3::from([0, 1, 2].map(|k| hex((c[k] as u32) << 16).x)), Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32) / 127.5 - 1.0, s.tex.orm.mips[l][o] as f32 / 255.0)
                };
                let cell = (at / p.metres).floor();
                let n = look(&near[(hash3(cell.x as i32, cell.y as i32, 0, 5) % 4) as usize], at);
                let f = look(&far, at);
                let c = f.0.lerp(n.0 * f.0 / mean, keep);
                // The wide layer tilts the near one.
                let d = Vec3::new(n.1.x * keep + f.1.x, n.1.y * keep + f.1.y, n.1.z).normalize();
                let a = lerp(1.0, n.2, keep) * f.2;
                let light = 2.2 * d.dot(sun).max(0.0) * Vec3::new(1.0, 0.95, 0.86) + a * 0.6 * Vec3::new(0.75, 0.87, 1.0);
                (c * light * 0.8).to_array().map(to_srgb8)
            }).collect() };
            let mut b = format!("P6 {w} {h} 255\n").into_bytes();
            b.extend((0..h).into_par_iter().flat_map_iter(row).collect::<Vec<u8>>());
            std::fs::write(format!("{dir}/{name}_{view}.ppm"), b).unwrap();
        }
    }
}
