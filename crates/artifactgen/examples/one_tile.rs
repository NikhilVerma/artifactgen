//! Shows a cliff the way a game with room for one tile layer does: one near tile, plain repeating UVs, no wide layer, no variants.
//! A flat wall from 8 m and a round hill 20 m high from 50 and 120 m, each in a low side sun and under an overcast sky. Also a
//! square wall seen straight on, for `tools/repeats.py`, and the bake time.
//! cargo run --release --example one_tile -- FOLDER [limestone,granite,...] [METRES] [SEED] [TEXTURE]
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
/// Between two levels of detail as well, as a graphics card does.
fn soft(t: &Tex, uv: Vec2, l: f32) -> Vec3 {
    let l = l.clamp(0.0, t.mips.len() as f32 - 1.0);
    let a = l.floor() as usize;
    read(t, uv, a).lerp(read(t, uv, (a + 1).min(t.mips.len() - 1)), l.fract())
}
#[derive(Clone, Copy)]
enum Light {
    Sun(Vec3),
    Cloud,
}
/// The colour of one spot. `at`: metres along the surface and down it. `px`: metres a pixel covers. `frame`: along, up, out.
/// `lay`: how to lay the tile without a grid, or none to repeat it.
fn shade(s: &Sheet, lay: Option<&Laying>, at: Vec2, px: f32, frame: [Vec3; 3], light: Light) -> Vec3 {
    let l = (px * s.tex.albedo.size as f32 / s.params.metres.x).log2();
    let look = |uv: Vec2| {
        let c = Vec3::from(soft(&s.tex.albedo, uv, l).to_array().map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }));
        (c, soft(&s.tex.normal, uv, l) * 2.0 - 1.0, soft(&s.tex.orm, uv, l).x)
    };
    let (c, n, open) = match lay {
        None => look(at / s.params.metres),
        Some(lay) => {
            let taps = lay.taps(at);
            let got = taps.map(|t| if t.weight > 0.0 { look(t.uv) } else { (Vec3::ZERO, Vec3::ZERO, 0.0) });
            got.iter().zip(meet(taps.map(|t| t.weight), got.map(|g| g.2))).fold((Vec3::ZERO, Vec3::ZERO, 0.0), |a, (g, w)| (a.0 + g.0 * w, a.1 + g.1 * w, a.2 + g.2 * w))
        }
    };
    let n = (frame[0] * n.x + frame[1] * n.y + frame[2] * n.z).normalize();
    let sky = lerp(0.45, 1.0, 0.5 + 0.5 * n.y) * open;
    let l = match light {
        Light::Sun(sun) => 2.5 * n.dot(sun).max(0.0) * Vec3::new(1.0, 0.93, 0.82) + 0.55 * sky * Vec3::new(0.75, 0.87, 1.0),
        Light::Cloud => 1.7 * sky * Vec3::new(0.95, 0.98, 1.0),
    };
    c * l
}
fn save(path: &str, w: usize, h: usize, one: impl Fn(f32, f32) -> Vec3 + Sync) {
    // Four looks at each pixel.
    let all: Vec<[u8; 3]> = (0..w * h).into_par_iter().map(|o| {
        let mut sum = Vec3::ZERO;
        for (a, b) in [(0.125, 0.375), (0.375, 0.875), (0.625, 0.125), (0.875, 0.625)] { sum += one((o % w) as f32 + a, (o / w) as f32 + b) }
        (sum / 4.0).to_array().map(to_srgb8)
    }).collect();
    let mut b = format!("P6 {w} {h} 255\n").into_bytes();
    b.extend(all.iter().flatten());
    std::fs::write(path, b).unwrap();
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().cloned().unwrap_or("out/one_tile".into());
    let only = args.get(1).cloned().unwrap_or("limestone".into());
    let metres: f32 = args.get(2).map_or(16.0, |a| a.parse().unwrap());
    let seed: u32 = args.get(3).map_or(1, |a| a.parse().unwrap());
    let texture_size: u32 = args.get(4).map_or(2048, |a| a.parse().unwrap());
    std::fs::create_dir_all(&dir).unwrap();
    for kind in RockKind::ALL {
        let name = format!("{kind:?}").to_lowercase();
        if only != "all" && !only.split(',').any(|o| o == name) { continue }
        let p = SheetParams { material: Material::Cliff(Cliff::of(kind)), metres: Vec2::splat(metres), seed, texture_size, growth: Growth::NONE, ..Default::default() };
        let s = generate_sheet(&p);
        println!("{name}: {:.2} s, {:.2} m deep", s.ms / 1e3, s.height.high - s.height.low);
        for (way, lay) in [("", None), ("_laid", p.laying())] {
        for (sky, light) in [("sun", Light::Sun(Vec3::new(-0.80, 0.38, 0.46).normalize())), ("cloud", Light::Cloud)] {
            let (w, h) = (1500usize, 900usize);
            let flat = [Vec3::X, Vec3::Y, Vec3::Z];
            // The game's camera: 50 degrees tall.
            let tan = 25f32.to_radians().tan();
            let near = 8.0 * 2.0 * tan / h as f32;
            save(&format!("{dir}/{name}_8m_{sky}{way}.ppm"), w, h, |x, y| shade(&s, lay.as_ref(), Vec2::new(x, y) * near + metres * 0.2, near * 0.5, flat, light));
            // The size of picture that `repeats.py` wants: 70 m across.
            let px = 70.0 / 1500.0;
            save(&format!("{dir}/{name}_70m_{sky}{way}.ppm"), w, h, |x, y| shade(&s, lay.as_ref(), Vec2::new(x, y) * px, px * 0.5, flat, light));
            // A round hill: 20 m high, 24 m across, steep at its foot. UVs run round it and down it in metres.
            for far in [50.0, 120.0] {
                let eye = Vec3::new(0.0, 6.0, far);
                let (w, h) = (1000usize, 800usize);
                // Zoomed in, so both distances fill the picture. A pixel of the game covers more, and that sets the detail.
                let zoom = 13.0 / far;
                let game = far * 2.0 * tan / 1080.0;
                let (tall, wide) = (20.0f32, 12.0f32);
                let round = |y: f32| wide * (1.0 - (y / tall).max(0.0).powf(2.6)).max(0.0).powf(0.5);
                save(&format!("{dir}/{name}_hill{far}_{sky}{way}.ppm"), w, h, |x, y| {
                    let d = Vec3::new((x - w as f32 / 2.0) / (h as f32 / 2.0) * zoom, -(y - h as f32 / 2.0) / (h as f32 / 2.0) * zoom + 4.0 / far, -1.0).normalize();
                    let inside = |t: f32| { let q = eye + d * t; q.y < 0.0 || (q.y < tall && q.x.hypot(q.z) < round(q.y)) };
                    // Long strides until something is near, then short ones.
                    let mut t = far - wide - 1.0;
                    while t < far + wide && !inside(t + 0.4) { t += 0.4 }
                    while t < far + wide {
                        let q = eye + d * t;
                        let r = q.x.hypot(q.z);
                        if q.y < 0.0 { return Vec3::new(0.12, 0.13, 0.06) }
                        if q.y < tall && r < round(q.y) {
                            let slope = (round(q.y - 0.05) - round(q.y + 0.05)) / 0.1;
                            let out = Vec3::new(q.x / r, slope, q.z / r).normalize();
                            let along = Vec3::new(q.z / r, 0.0, -q.x / r);
                            let around = q.x.atan2(q.z) * wide;
                            let up = out.cross(along);
                            let lean = out.dot(-d).max(0.25).sqrt();
                            return shade(&s, lay.as_ref(), Vec2::new(around, tall - q.y), game * 0.5 / lean, [along, up, out], light);
                        }
                        t += 0.04;
                    }
                    Vec3::new(0.45, 0.50, 0.55)
                });
            }
        }
        }
    }
}
