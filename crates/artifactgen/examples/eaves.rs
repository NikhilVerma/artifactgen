//! Draws the lower edge of a thatched roof from above and from the front, lit from two sides, and counts its dents.
//! cargo run --release --example eaves -- FOLDER
use artifactgen::glam::Vec3;
use artifactgen::skin::*;
use artifactgen::util::*;
use rayon::prelude::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/eaves".into());
    std::fs::create_dir_all(&dir).unwrap();
    for seed in 1..=3 {
        let piece = Roof::of(Cover::Thatch).eave(2.0, seed, 1024, 30_000);
        let l = &piece.lods[0];
        let m = &l.mesh;
        let (w, h) = (1400usize, 620usize);
        // Down onto the roof from the front.
        let (right, back) = (Vec3::X, Vec3::new(0.0, 0.75, 0.66).normalize());
        let up = back.cross(right);
        let px = 2.1 / w as f32;
        let mid = Vec3::new(1.0, -0.06, -0.2);
        let mut z = vec![(f32::MIN, usize::MAX, [0f32; 3]); w * h];
        // The top as a height map with cells of 1 cm, for the dents.
        let (gw, gh) = (200usize, 50usize);
        let mut top = vec![f32::MIN; gw * gh];
        let fill = |p: [(f32, f32, f32); 3], w: usize, h: usize, put: &mut dyn FnMut(usize, f32, [f32; 3])| {
            let area = (p[1].0 - p[0].0) * (p[2].1 - p[0].1) - (p[2].0 - p[0].0) * (p[1].1 - p[0].1);
            if area.abs() < 1e-9 { return }
            let lim = |k: fn(&(f32, f32, f32)) -> f32, n: usize| (p.iter().map(k).fold(f32::MAX, f32::min).ceil().max(0.0) as usize, (p.iter().map(k).fold(f32::MIN, f32::max).floor().min(n as f32 - 1.0) + 1.0).max(0.0) as usize);
            for y in lim(|a| a.1, h).0..lim(|a| a.1, h).1 {
                for x in lim(|a| a.0, w).0..lim(|a| a.0, w).1 {
                    let (fx, fy) = (x as f32, y as f32);
                    let e = |a: usize, b: usize| ((p[b].0 - p[a].0) * (fy - p[a].1) - (fx - p[a].0) * (p[b].1 - p[a].1)) / area;
                    let c = [e(1, 2), e(2, 0), e(0, 1)];
                    if c.iter().all(|v| *v >= -1e-5) { put(y * w + x, c[0] * p[0].2 + c[1] * p[1].2 + c[2] * p[2].2, c) }
                }
            }
        };
        for (t, v) in m.idx.chunks_exact(3).enumerate() {
            let q = [0, 1, 2].map(|k| m.pos[v[k] as usize]);
            let see = q.map(|a| { let a = a - mid; (a.dot(right) / px + w as f32 * 0.5, h as f32 * 0.5 - a.dot(up) / px, a.dot(back)) });
            fill(see, w, h, &mut |o, d, c| if d > z[o].0 { z[o] = (d, t, c) });
            fill(q.map(|a| (a.x * 100.0, -a.z * 100.0, a.y)), gw, gh, &mut |o, d, _| top[o] = top[o].max(d));
        }
        // A dent lies more than 6 mm below the mean of a ring 5 cm round it, on the roof itself and not at its rims.
        let at = |x: i32, y: i32| top[y as usize * gw + x as usize];
        let (mut dents, mut all, mut deep) = (0, 0, 0f32);
        for y in 12..gh as i32 - 6 { for x in 8..gw as i32 - 8 {
            let ring = (0..12).map(|k| { let a = k as f32 * 0.5236; at(x + (a.cos() * 5.0).round() as i32, y + (a.sin() * 5.0).round() as i32) }).sum::<f32>() / 12.0;
            all += 1;
            deep = deep.max(ring - at(x, y));
            if ring - at(x, y) > 0.006 { dents += 1 }
        } }
        println!("seed {seed}: {} triangles, dents {:.2}% of the top, deepest {:.0} mm", m.tris(), dents as f32 / all as f32 * 100.0, deep * 1e3);
        for (side, sun) in [("left", Vec3::new(-0.75, 0.5, 0.35)), ("right", Vec3::new(0.6, 0.45, 0.75))] {
            let sun = sun.normalize();
            let n = l.tex.albedo.size as usize;
            let mut b = format!("P6 {w} {h} 255\n").into_bytes();
            b.extend(z.par_iter().flat_map_iter(|(_, t, c)| {
                if *t == usize::MAX { return [150u8, 165, 180] }
                let v = [0, 1, 2].map(|k| m.idx[t * 3 + k] as usize);
                let mix = |f: &dyn Fn(usize) -> Vec3| f(v[0]) * c[0] + f(v[1]) * c[1] + f(v[2]) * c[2];
                let uv = mix(&|i| m.uv[i].extend(0.0)) * n as f32;
                let o = ((uv.y as usize).min(n - 1) * n + (uv.x as usize).min(n - 1)) * 4;
                let (nn, tt) = (mix(&|i| m.nrm[i]).normalize(), mix(&|i| m.tan[i].truncate()));
                let bt = nn.cross(tt) * m.tan[v[0]].w;
                let e = &l.tex.normal.mips[0][o..];
                let e = Vec3::new(e[0] as f32, e[1] as f32, e[2] as f32) / 127.5 - 1.0;
                let d = (tt * e.x + bt * e.y + nn * e.z).normalize();
                let a = &l.tex.albedo.mips[0][o..];
                let light = Vec3::new(1.0, 0.95, 0.86) * 2.2 * d.dot(sun).max(0.0) + Vec3::new(0.75, 0.87, 1.0) * 0.6 * l.tex.orm.mips[0][o] as f32 / 255.0;
                [0, 1, 2].map(|k| to_srgb8(hex((a[k] as u32) << 16).x * light[k] * 0.9))
            }).collect::<Vec<u8>>());
            std::fs::write(format!("{dir}/thatch_{seed}_{side}.ppm"), b).unwrap();
        }
    }
}
