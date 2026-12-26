//! A tree for the distance: three crossed pictures of itself and one from above, with normals, so the sun still turns round it.
use super::{foliage::keep_cover, *};
use crate::rock::bake::bleed;
use rayon::prelude::*;

pub struct FarTree {
    /// Six triangles. Draw them double sided with an alpha cut at one half.
    pub mesh: MeshData,
    /// One more card with the view from above, for cameras that fly.
    pub above: MeshData,
    pub tex: PbrTextures,
}
impl FarTree {
    /// Draws the parts from three sides and from above into one texture. Anything works, not only trees.
    pub fn draw(parts: &[(&MeshData, &PbrTextures)], size: u32, give: &dyn Fn(Vec3) -> f32) -> FarTree {
        let n = size.next_power_of_two().clamp(128, 4096) as usize;
        let half = n / 2;
        let (lo, hi) = parts.iter().filter(|p| !p.0.pos.is_empty()).map(|p| p.0.bounds()).fold((Vec3::MAX, Vec3::MIN), |(a, b), c| (a.min(c.0), b.max(c.1)));
        let lo = Vec3::new(lo.x, lo.y.max(-0.02 * hi.y), lo.z);
        let wide = [lo.x, hi.x, lo.z, hi.z].iter().fold(0f32, |a, v| a.max(v.abs())) * 1.03;
        let (y0, y1) = (lo.y, hi.y + (hi.y - lo.y) * 0.01);
        // Right, up and towards the eye.
        let views: Vec<(Vec3, Vec3, Vec3)> = (0..3).map(|k| { let a = k as f32 * std::f32::consts::PI / 3.0; let x = Vec3::new(a.cos(), 0.0, a.sin()); (x, Vec3::Y, x.cross(Vec3::Y)) }).chain([(Vec3::X, Vec3::NEG_Z, Vec3::Y)]).collect();
        // The one from above lies apart: seen from the side it would draw a line through the crown.
        type Dot = ([u8; 4], [u8; 4], [u8; 4], f32);
        let pictures: Vec<Vec<Dot>> = views.par_iter().enumerate().map(|(k, (x, y, z))| {
            let mut out: Vec<Dot> = vec![([0; 4], [128, 128, 255, 255], [255, 200, 0, 0], f32::MIN); half * half];
            let (cy, sy) = if k == 3 { (0.0, wide) } else { ((y0 + y1) * 0.5, (y1 - y0) * 0.5) };
            // One texel of rim stays empty.
            let s = half as f32 * 0.5 - 1.5;
            for (m, t) in parts {
                let to = |p: Vec3| Vec3::new(p.dot(*x) / wide * s + half as f32 * 0.5, half as f32 * 0.5 - (p.dot(*y) - cy) / sy * s, p.dot(*z));
                let level = |t: &Tex, uv: f32, px: f32| { let r = (uv * t.size as f32 / px.max(0.5)).max(1.0).log2(); (r as usize).min(t.mips.len() - 1) };
                for i in m.idx.chunks_exact(3) {
                    let v = [0, 1, 2].map(|k| i[k] as usize);
                    let q = v.map(|v| to(m.pos[v]));
                    let area = (q[1] - q[0]).truncate().perp_dot((q[2] - q[0]).truncate());
                    if area.abs() < 1e-6 { continue }
                    let (a, b) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
                    let l = level(&t.albedo, m.uv[v[0]].distance(m.uv[v[1]]).max(m.uv[v[0]].distance(m.uv[v[2]])), (b - a).truncate().length());
                    let read = |t: &Tex, uv: Vec2| { let l = l.min(t.mips.len() - 1); let (w, h) = (((t.size >> l).max(1)) as f32, ((t.height >> l).max(1)) as f32); let o = ((uv.y.rem_euclid(1.0) * h) as usize).min(h as usize - 1) * w as usize + ((uv.x.rem_euclid(1.0) * w) as usize).min(w as usize - 1); std::array::from_fn::<u8, 4, _>(|c| t.mips[l][o * 4 + c]) };
                    for py in (a.y.floor().max(0.0) as usize)..=(b.y.ceil().min(half as f32 - 1.0).max(0.0) as usize) {
                        for px in (a.x.floor().max(0.0) as usize)..=(b.x.ceil().min(half as f32 - 1.0).max(0.0) as usize) {
                            let c = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
                            let w0 = (q[1].truncate() - c).perp_dot(q[2].truncate() - c) / area;
                            let w1 = (q[2].truncate() - c).perp_dot(q[0].truncate() - c) / area;
                            let w2 = 1.0 - w0 - w1;
                            if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 { continue }
                            let depth = q[0].z * w0 + q[1].z * w1 + q[2].z * w2;
                            let o = &mut out[py * half + px];
                            if depth <= o.3 { continue }
                            let uv = m.uv[v[0]] * w0 + m.uv[v[1]] * w1 + m.uv[v[2]] * w2;
                            let col = read(&t.albedo, uv);
                            if col[3] < 128 { continue }
                            let nn = (m.nrm[v[0]] * w0 + m.nrm[v[1]] * w1 + m.nrm[v[2]] * w2).normalize_or(*z);
                            let tt = m.tan[v[0]];
                            let nm = read(&t.normal, uv).map(|v| v as f32 / 127.5 - 1.0);
                            let bi = nn.cross(tt.truncate()) * tt.w;
                            let mut d = (tt.truncate() * nm[0] + bi * nm[1] + nn * nm[2].max(0.2)).normalize_or(nn);
                            if d.dot(*z) < 0.0 { d -= *z * d.dot(*z) * 1.8 }
                            let d = d.normalize_or(*z);
                            let e = Vec3::new(d.dot(*x), d.dot(*y), d.dot(*z)) * 0.5 + 0.5;
                            let r = read(&t.orm, uv);
                            // Deep in the crown it is dark.
                            let sky = m.aux.get(v[0]).map_or(1.0, |a| a.y);
                            *o = ([col[0], col[1], col[2], 255], [to_u8(e.x), to_u8(e.y), to_u8(e.z), 255], [to_u8(r[0] as f32 / 255.0 * sky), r[1], 0, if t.albedo.mips[0].iter().skip(3).step_by(4).take(4096).any(|a| *a < 128) { r[3] } else { 0 }], depth);
                        }
                    }
                }
            }
            out
        }).collect();
        let dot = |i: usize| { let (x, y) = (i % n, i / n); &pictures[y / half * 2 + x / half][y % half * half + x % half] };
        let mut maps = [vec![0u8; n * n * 4], vec![0u8; n * n * 4], vec![0u8; n * n * 4]];
        let mut full: Vec<bool> = (0..n * n).map(|i| dot(i).3 > f32::MIN).collect();
        let cut = full.clone();
        for i in 0..n * n {
            let d = dot(i);
            for (m, v) in maps.iter_mut().zip([d.0, d.1, d.2]) { m[i * 4..i * 4 + 4].copy_from_slice(&v) }
        }
        let [a, b, c] = &mut maps;
        bleed(&mut [a, b, c], &mut full, n);
        a.chunks_exact_mut(4).zip(&cut).for_each(|(t, c)| t[3] = if *c { 255 } else { 0 });
        let [a, b, c] = maps;
        let s = n as u32;
        let mut albedo = Tex::new(s, s, TexKind::Color, a);
        keep_cover(&mut albedo);
        let (mut mesh, mut above) = (MeshData::default(), MeshData::default());
        let rim = 1.5 / half as f32;
        for (k, (x, y, z)) in views.iter().enumerate() {
            let mesh = if k == 3 { &mut above } else { &mut mesh };
            let first = mesh.pos.len() as u32;
            for (u, v) in [(0.0f32, 0.0f32), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)] {
                let p = *x * (u * 2.0 - 1.0) * wide + if k == 3 { Vec3::Y * lerp(y0, y1, 0.62) + *y * (v * 2.0 - 1.0) * wide } else { Vec3::Y * lerp(y0, y1, v) };
                let uv = Vec2::new((k % 2) as f32 + lerp(rim, 1.0 - rim, u), (k / 2) as f32 + lerp(1.0 - rim, rim, v)) * 0.5;
                mesh.push(p, *z, uv, x.extend(1.0), Vec2::new(give(Vec3::Y * p.y), 1.0));
            }
            mesh.idx.extend([first, first + 1, first + 2, first, first + 2, first + 3]);
        }
        FarTree { mesh, above, tex: PbrTextures { albedo, normal: Tex::new(s, s, TexKind::Normal, b), orm: Tex::new(s, s, TexKind::Linear, c) } }
    }
}
