//! Shows one plain cliff tile the way a game draws it close by: on a wall that leans back and turns away from the world's axes,
//! laid from those axes, 3 to 8 m from the eye. So blocks come out slanted and long. Three pictures for each light: normals only,
//! then with relief that is 0.58 m and 1.17 m from its lowest to its highest point, whatever the real range of the tile is. So all
//! tiles can be compared. The real range is printed. The walk through the relief takes few steps, as games do.
//! cargo run --release --example leaning -- FOLDER [SEED,SEED,...] [TEXTURE] [limestone|granite|...] [sun_half|cloud|...]
use artifactgen::Tex;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
use artifactgen::util::*;
use rayon::prelude::*;

/// A picture that repeats: colour in linear light, normals, occlusion, and height in metres from its middle.
struct Maps {
    size: usize,
    metres: f32,
    color: Vec<Vec3>,
    normal: Vec<Vec3>,
    open: Vec<f32>,
    high: Vec<f32>,
    /// Joints and gaps, 0..1. Empty if unknown.
    joint: Vec<f32>,
}
impl Maps {
    fn of(s: &Sheet) -> Maps {
        let n = s.tex.albedo.size as usize;
        let rgb = |t: &Tex| -> Vec<Vec3> { t.mips[0].chunks_exact(4).map(|c| Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255.0).collect() };
        let mid = 0.5 * (s.height.low + s.height.high);
        Maps {
            size: n,
            metres: s.params.metres.x,
            color: rgb(&s.tex.albedo).iter().map(|c| Vec3::from(c.to_array().map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }))).collect(),
            normal: rgb(&s.tex.normal).iter().map(|n| *n * 2.0 - 1.0).collect(),
            open: rgb(&s.tex.orm).iter().map(|o| o.x).collect(),
            high: (0..n * n).map(|o| s.height.metres((o % n) as u32, (o / n) as u32) - mid).collect(),
            joint: rgb(&s.mask).iter().map(|m| m.x).collect(),
        }
    }
    /// Smooth between pixels. `at`: metres along the world's x, and up.
    fn read<T: Copy + std::ops::Mul<f32, Output = T> + std::ops::Add<Output = T>>(&self, map: &[T], at: Vec2) -> T {
        let n = self.size as i32;
        let q = Vec2::new(at.x, -at.y) / self.metres * n as f32 - 0.5;
        let f = q.floor();
        let (x, y, d) = (f.x as i32, f.y as i32, q - f);
        let one = |i: i32, j: i32| map[((y + j).rem_euclid(n) * n + (x + i).rem_euclid(n)) as usize];
        (one(0, 0) * (1.0 - d.x) + one(1, 0) * d.x) * (1.0 - d.y) + (one(0, 1) * (1.0 - d.x) + one(1, 1) * d.x) * d.y
    }
}
/// Out of the wall: it leans back 18 degrees and turns 34 away from the axis its picture is laid from.
fn wall() -> Vec3 {
    let (lean, turn) = (18f32.to_radians(), 34f32.to_radians());
    Vec3::new(turn.sin() * lean.cos(), lean.sin(), turn.cos() * lean.cos())
}
const EYE_STEPS: i32 = 18;
const SUN_STEPS: i32 = 10;
/// Where the line of sight meets the relief, and how much sun gets there. `deep`: metres from the lowest to the highest, against the real ones.
fn walk(m: &Maps, pos: Vec3, n: Vec3, eye: Vec3, sun: Vec3, deep: f32, half: f32, noise: f32) -> (Vec3, f32) {
    let high = |p: Vec3| m.read(&m.high, p.truncate()) * deep;
    let up = eye.dot(n).max(0.4);
    let along = (eye - n * eye.dot(n)) / up;
    let step = 2.0 * half / EYE_STEPS as f32;
    let mut line = half;
    let mut gap = line - high(pos + along * line);
    line -= step * noise;
    for _ in 0..EYE_STEPS {
        let g = line - high(pos + along * line);
        if g <= 0.0 { line += step * (g / (g - gap).min(-1e-5)).clamp(0.0, 1.0); break }
        gap = g;
        line -= step;
    }
    line = line.max(-half);
    // A drop like a wall would show one narrow strip many times.
    let reach = 0.08 * half;
    let drop = (high(pos + along * (line - reach)) - high(pos + along * (line + reach))) / (2.0 * reach);
    line /= 1.0 + (drop - 0.7).max(0.0);
    let shift = along * line;
    let ground = high(pos + shift);
    let rise = sun.dot(n);
    if rise <= 0.0 { return (shift, 1.0) }
    let climb = rise.max(0.12);
    let away = (sun - n * rise) / climb;
    let mut over = 0f32;
    for i in 0..SUN_STEPS {
        let s = (i as f32 + 0.3 + 0.7 * noise) / SUN_STEPS as f32;
        let r = (half - ground) * s * s;
        over = over.max((high(pos + shift + away * r) - ground - r) * (1.0 - 0.6 * s));
    }
    (shift, 1.0 - smoothstep(0.04, 0.3, over / half))
}
/// `metres`: from the lowest to the highest point of the relief. 0: normals only.
fn view(m: &Maps, path: &str, metres: f32, light: &str) {
    let (w, h) = (1280usize, 1080usize);
    let n = wall();
    // The eye stands 3.2 m from the wall and looks along it, so it sees 3 to 8 m of it at a slant.
    let level = Vec3::Y.cross(n).normalize();
    let eye = n * 3.2 + Vec3::new(4.0, 6.0, 0.0);
    let front = (level * 0.62 - n * 0.80 + Vec3::Y * 0.04).normalize();
    let right = front.cross(Vec3::Y).normalize();
    let up = right.cross(front);
    let cloud = light != "sun" && light != "low";
    // "low" comes from the other side, late in the day.
    let sun = if light == "low" { n * 0.34 + Vec3::Y * 0.16 + level * 0.92 } else { n * 0.52 + Vec3::Y * 0.42 - level * 0.72 }.normalize();
    let (low, top) = m.high.iter().fold((0f32, 0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
    let deep = metres / (top - low);
    let half = 0.5 * metres;
    let tan = 27f32.to_radians().tan();
    let all: Vec<[u8; 3]> = (0..w * h).into_par_iter().map(|o| {
        let mut sum = Vec3::ZERO;
        for k in 0..8u32 {
            let j = |a: u32| unit(hash3(o as i32, k as i32, a as i32, 77));
            let x = ((o % w) as f32 + j(1) - w as f32 * 0.5) / (h as f32 * 0.5) * tan;
            let y = -((o / w) as f32 + j(2) - h as f32 * 0.5) / (h as f32 * 0.5) * tan;
            let d = (front + right * x + up * y).normalize();
            let t = (Vec3::new(4.0, 6.0, 0.0) - eye).dot(n) / d.dot(n);
            if !(0.0..60.0).contains(&t) { sum += Vec3::new(0.45, 0.50, 0.55); continue }
            let pos = eye + d * t;
            let (shift, lit) = if deep > 0.0 { walk(m, pos, n, -d, sun, deep, half, j(3)) } else { (Vec3::ZERO, 1.0) };
            let at = (pos + shift).truncate();
            let (c, bump, open) = (m.read(&m.color, at), m.read(&m.normal, at), if light == "bare" { 1.0 } else { m.read(&m.open, at) });
            // The slopes count from the world's axes as well. What points out of the wall drops away.
            let bump = Vec3::new(bump.x, bump.y, 0.0) / bump.z.max(0.3);
            let s = (n + bump - n * n.dot(bump)).normalize();
            let sky = lerp(0.45, 1.0, 0.5 + 0.5 * s.y) * open;
            sum += c * if cloud { 1.9 * sky * Vec3::new(0.95, 0.98, 1.0) } else { 2.6 * s.dot(sun).max(0.0) * lit * Vec3::new(1.0, 0.93, 0.82) + 0.6 * sky * Vec3::new(0.75, 0.87, 1.0) };
        }
        (sum / 8.0).to_array().map(to_srgb8)
    }).collect();
    let mut b = format!("P6 {w} {h} 255\n").into_bytes();
    b.extend(all.iter().flatten());
    std::fs::write(path, b).unwrap();
}
/// How uneven the wall is at each size of shape, in centimetres, and how much of it is steep.
fn numbers(m: &Maps) {
    let n = m.size;
    // Means over squares of 1/64 to 1/4 of a metre and up, by halving.
    let mut levels = vec![(n, m.high.clone())];
    while levels.last().unwrap().0 > 4 {
        let (w, h) = levels.last().unwrap();
        let half = w / 2;
        let next = (0..half * half).map(|o| { let (x, y) = (o % half * 2, o / half * 2); (h[y * w + x] + h[y * w + x + 1] + h[(y + 1) * w + x] + h[(y + 1) * w + x + 1]) / 4.0 }).collect();
        levels.push((half, next));
    }
    let (low, top) = m.high.iter().fold((f32::MAX, f32::MIN), |a, v| (a.0.min(*v), a.1.max(*v)));
    println!("  range {:.2} m, a pixel is {:.1} mm", top - low, m.metres / n as f32 * 1000.0);
    let mut line = String::from("  uneven, cm:");
    for two in levels.windows(2) {
        let ((w, h), (half, broad)) = (&two[0], &two[1]);
        let size = m.metres / *w as f32;
        if !(0.05..3.0).contains(&size) { continue }
        let sum: f32 = (0..w * w).map(|o| (h[o] - broad[o / w / 2 * half + o % w / 2]).powi(2)).sum();
        line += &format!(" {:.2} m {:.1},", size, (sum / (w * w) as f32).sqrt() * 100.0);
    }
    // Slopes over about 2 cm.
    let far = ((0.02 / m.metres * n as f32) as usize).max(1);
    let px = m.metres / n as f32 * far as f32;
    let steep = |least: f32, joints: Option<bool>| {
        let all = (0..n * n).into_par_iter().filter(|o| joints.is_none_or(|j| (m.joint[*o] > 0.25) == j)).filter(|o| { let (x, y) = (o % n, o / n); let h = m.high[*o]; Vec2::new(m.high[y * n + (x + far) % n] - h, m.high[(y + far) % n * n + x] - h).length() / px > least }).count();
        all as f32 / (n * n) as f32 * 100.0
    };
    let mean = m.color.iter().copied().sum::<Vec3>() / (n * n) as f32;
    let grey = |c: &Vec3| c.element_sum() / 3.0;
    let spread = (m.color.iter().map(|c| (grey(c) - grey(&mean)).powi(2)).sum::<f32>() / (n * n) as f32).sqrt() / grey(&mean);
    // Colour must not hold shade. Dirt lies in gaps, so some of it is fair.
    let by = |low: f32, top: f32| { let (s, k) = m.color.iter().zip(&m.open).filter(|(_, o)| **o >= low && **o < top).fold((0.0, 0.0), |a, (c, _)| (a.0 + grey(c), a.1 + 1.0)); s / k / grey(&mean) };
    println!("  brightness of the colour where the sky is shut out {:.2}, half open {:.2}, open {:.2}", by(0.0, 0.5), by(0.5, 0.85), by(0.85, 2.0));
    println!("  colour {:.3} {:.3} {:.3}, spread {spread:.2}", mean.x, mean.y, mean.z);
    println!("{line} steeper than 0.5, 1, 2, 4: {:.1} {:.1} {:.1} {:.1} %", steep(0.5, None), steep(1.0, None), steep(2.0, None), steep(4.0, None));
    if !m.joint.is_empty() {
        let share = m.joint.iter().filter(|j| **j > 0.25).count() as f32 / (n * n) as f32 * 100.0;
        println!("  joints cover {share:.1} %. Steeper than 2 in them {:.1} %, elsewhere {:.1} %. Steeper than 4: {:.1}, {:.1} %", steep(2.0, Some(true)), steep(2.0, Some(false)), steep(4.0, Some(true)), steep(4.0, Some(false)));
    }
}
/// The mean over a square of `wide` pixels round each pixel. The picture repeats.
fn blur(map: &[f32], n: usize, wide: f32) -> Vec<f32> {
    // Along the rows, and what comes out lies on its side. Twice is all of it, the right way up.
    let pass = |map: &[f32]| -> Vec<f32> {
        let mut rows = vec![0f32; n * n];
        rows.par_chunks_mut(n).zip(map.par_chunks(n)).for_each(|(out, row)| {
            let mut sum = vec![0f64; n + 1];
            for x in 0..n { sum[x + 1] = sum[x] + row[x] as f64 }
            let to = |x: f64| { let turn = (x / n as f64).floor(); let q = x - turn * n as f64; let i = (q as usize).min(n - 1); turn * sum[n] + sum[i] + (q - i as f64) * row[i] as f64 };
            let half = wide as f64 * 0.5;
            for (x, o) in out.iter_mut().enumerate() { *o = ((to(x as f64 + 0.5 + half) - to(x as f64 + 0.5 - half)) / wide as f64) as f32 }
        });
        (0..n * n).into_par_iter().map(|o| rows[o % n * n + o / n]).collect()
    };
    pass(&pass(map))
}
/// How strong the shapes of each size are: slope, and brightness against its mean. In metres, so two tiles can be compared.
fn sizes(m: &Maps) {
    let n = m.size;
    let px = m.metres / n as f32;
    let grey: Vec<f32> = m.color.iter().map(|c| c.element_sum() / 3.0).collect();
    let mean = grey.iter().sum::<f32>() / (n * n) as f32;
    let rms = |v: &(dyn Fn(usize) -> f32 + Sync)| ((0..n * n).into_par_iter().map(|o| v(o) as f64).sum::<f64>() / (n * n) as f64).sqrt();
    let mut size = 0.02f32;
    let mut fine = [blur(&m.high, n, size / px), blur(&grey, n, size / px)];
    let (mut a, mut b, mut c) = (String::from("  size, m   "), String::from("  slope, %  "), String::from("  bright, % "));
    while size < 3.0 {
        let broad = [blur(&m.high, n, 2.0 * size / px), blur(&grey, n, 2.0 * size / px)];
        let step = ((size * 0.5 / px).round() as usize).max(1);
        let band = |o: usize| fine[0][o] - broad[0][o];
        let slope = rms(&|o| { let (x, y) = (o % n, o / n); let h = band(o); Vec2::new(band(y * n + (x + step) % n) - h, band((y + step) % n * n + x) - h).length_squared() / (step as f32 * px).powi(2) });
        let bright = rms(&|o| ((fine[1][o] - broad[1][o]) / mean).powi(2));
        a += &format!("{size:>6.2}"); b += &format!("{:>6.1}", slope * 100.0); c += &format!("{:>6.1}", bright * 100.0);
        fine = broad;
        size *= 2.0;
    }
    println!("{a}\n{b}\n{c}");
}
fn show(m: &Maps, name: &str) {
    sizes(m);
    numbers(m);
    let only = std::env::args().nth(5).unwrap_or_default();
    // "bare" is the cloud again, for an engine that leaves the occlusion map out.
    for light in ["sun", "low", "cloud", "bare"] {
        for (way, deep) in [("flat", 0.0), ("half", 0.58), ("full", 1.17)] {
            if !format!("{light}_{way}").contains(&only) { continue }
            view(m, &format!("{name}_{light}_{way}.ppm"), deep, light)
        }
    }
}
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = args.first().cloned().unwrap_or("out/leaning".into());
    std::fs::create_dir_all(&dir).unwrap();
    let texture_size = args.get(2).map_or(4096, |a| a.parse().unwrap());
    let kind = RockKind::ALL.into_iter().find(|k| args.get(3).is_some_and(|a| format!("{k:?}").eq_ignore_ascii_case(a))).unwrap_or(RockKind::Limestone);
    for seed in args.get(1).map_or("1,2,3", |a| a.as_str()).split(',') {
        let p = SheetParams { material: Material::Cliff(Cliff::of(kind)), metres: Vec2::splat(16.0), seed: seed.parse().unwrap(), texture_size, growth: Growth::NONE, ..Default::default() };
        let s = generate_sheet(&p);
        println!("{kind:?} {seed}: {:.2} s, {:.2} m deep", s.ms / 1e3, s.height.high - s.height.low);
        show(&Maps::of(&s), &format!("{dir}/{}_{seed}", format!("{kind:?}").to_lowercase()));
    }
}
