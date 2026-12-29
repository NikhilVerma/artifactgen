//! OBJ comparison stage. All distances are in metres except inside the horizon scan.
use super::*;
use std::fs::{write, File};
use std::io::{BufWriter, Write};
use std::path::Path;
pub const LENGTH: f32 = 3.;
pub const HIGH: f32 = 6.5;
pub fn pieces(oak: bool) -> &'static [(&'static str, f32)] {
    if oak {
        &[("oak_foot", 0.)]
    } else {
        &[("pine_foot", 0.), ("pine_high", HIGH)]
    }
}

// A study mesh stores the original axis height in V. Main has a repeating
// map, so recover its ring heights before clipping. Interpolate both cuts.
pub fn obj(path: &Path, m: &MeshData, bottom: f32, study: bool) {
    let n = m.idx[2] as usize - 2;
    let mut rings = Vec::new();
    for seg in m.idx.chunks_exact(6 * n) {
        let (a, b) = (seg[0] as usize, seg[5] as usize);
        if rings.is_empty() {
            rings.push(a)
        }
        rings.push(b);
    }
    let heights: Vec<f32> = rings
        .iter()
        .map(|&i| {
            if study {
                12. * (1. - m.uv[i].y)
            } else {
                m.pos[i..i + n].iter().map(|p| p.y).sum::<f32>() / n as f32
            }
        })
        .collect();
    let mut levels = vec![bottom];
    levels.extend(
        heights
            .iter()
            .copied()
            .filter(|&y| y > bottom + 0.0005 && y < bottom + LENGTH - 0.0005),
    );
    levels.push(bottom + LENGTH);
    assert!(
        levels.len() >= 3
            && heights[0] < bottom + 0.01
            && *heights.last().unwrap() >= bottom + LENGTH
    );
    let mut f =
        BufWriter::with_capacity(1 << 20, File::create(path.with_extension("obj")).unwrap());
    let mut vertices = Vec::with_capacity(levels.len() * (n + 1));
    for &y in &levels {
        let j = heights
            .partition_point(|&h| h < y)
            .clamp(1, rings.len() - 1);
        let t = ((y - heights[j - 1]) / (heights[j] - heights[j - 1])).clamp(0., 1.);
        let (a, b) = (rings[j - 1], rings[j]);
        let start = vertices.len();
        let mut centre = Vec3::ZERO;
        for k in 0..=n {
            let p = m.pos[a + k].lerp(m.pos[b + k], t);
            let normal = m.nrm[a + k].lerp(m.nrm[b + k], t).normalize();
            let uv = if study {
                Vec2::new(k as f32 / n as f32, (y - bottom) / LENGTH)
            } else {
                let v = m.uv[a + k].lerp(m.uv[b + k], t);
                Vec2::new(v.x, 1. - v.y)
            };
            if k < n {
                centre += p
            }
            vertices.push((p, uv, normal));
        }
        centre /= n as f32;
        // Recentre the ring without flattening its relief or flared outline.
        let end_weight = smoothstep(0., 0.60, (y - bottom).min(bottom + LENGTH - y));
        for (p, _, _) in &mut vertices[start..] {
            *p -= centre;
            p.y = (y - bottom + p.y * end_weight).clamp(0., LENGTH);
        }
    }
    for &(p, _, _) in &vertices {
        writeln!(f, "v {:.7} {:.7} {:.7}", p.x, p.y, p.z).unwrap()
    }
    for &(_, uv, _) in &vertices {
        writeln!(f, "vt {:.8} {:.8}", uv.x, uv.y).unwrap()
    }
    for &(_, _, n) in &vertices {
        writeln!(f, "vn {:.7} {:.7} {:.7}", n.x, n.y, n.z).unwrap()
    }
    for j in 0..levels.len() - 1 {
        for i in 0..n {
            let a = 1 + j * (n + 1) + i;
            let b = a + 1;
            let c = a + n + 1;
            let d = c + 1;
            writeln!(
                f,
                "f {a}/{a}/{a} {b}/{b}/{b} {d}/{d}/{d}\nf {a}/{a}/{a} {d}/{d}/{d} {c}/{c}/{c}"
            )
            .unwrap();
        }
    }
    f.flush().unwrap();
    println!(
        "{}  {} vertices  {} triangles",
        path.display(),
        vertices.len(),
        2 * n * (levels.len() - 1)
    );
}
pub fn image(path: &Path, kind: &str, w: u32, h: u32, data: Vec<u8>) {
    assert_eq!(data.len(), w as usize * h as usize * 4);
    let tex = mesh::Tex::new(w, h, mesh::TexKind::Linear, data);
    write(
        path.with_file_name(format!(
            "{}_{kind}.png",
            path.file_name().unwrap().to_str().unwrap()
        )),
        png(&tex),
    )
    .unwrap();
}

// Each ray retains the largest rise over run. Integrating cosine-weighted
// visibility from that horizon to zenith gives cos²(elevation). No light
// direction, albedo or artistic darkening enters this map.
fn visibility(s: &[Skin], dx: f32, first: usize, rows: usize) -> Vec<u8> {
    let dy = 12000. / H as f32;
    let rays: Vec<_> = (0..16)
        .map(|k| {
            let dir = Vec2::from_angle(k as f32 * std::f32::consts::TAU / 16.);
            let mut ray = Vec::new();
            for mm in [
                0.85, 1.5, 2.25, 3., 4., 5.5, 7., 9., 12., 16., 21., 28., 37., 49., 65., 84.,
            ] {
                let x = (dir.x * mm / dx).round() as isize;
                let y = (dir.y * mm / dy).round() as isize;
                if x != 0 || y != 0 {
                    ray.push((x, y, 1. / (x as f32 * dx).hypot(y as f32 * dy)))
                }
            }
            ray.dedup();
            ray
        })
        .collect();
    let z: Vec<_> = s.iter().map(|p| p.z).collect();
    let mut sky = vec![0; rows * W];
    sky.par_chunks_mut(W).enumerate().for_each(|(line, row)| {
        let y = first + rows - 1 - line;
        for (x, value) in row.iter_mut().enumerate() {
            let base = z[y * W + x];
            let mut visible = 0.;
            for dir in &rays {
                let mut hill = 0f32;
                for &(i, j, inv) in dir {
                    let a = (x as isize + i) as usize & (W - 1);
                    let b = (y as isize + j).clamp(0, H as isize - 1) as usize;
                    hill = hill.max((z[b * W + a] - base) * inv);
                }
                visible += 1. / (1. + hill * hill);
            }
            *value = (255. * visible / rays.len() as f32).round() as u8;
        }
    });
    sky
}

fn study(path: &Path, m: &MeshData, bottom: f32, s: &[Skin], dx: f32) {
    obj(path, m, bottom, true);
    if std::env::args().any(|v| v == "mesh-only") {
        return;
    }
    let first = (bottom * H as f32 / 12.).round() as usize;
    let rows = (LENGTH * H as f32 / 12.).round() as usize;
    let sky = visibility(s, dx, first, rows);
    let mut bins = [(0u64, 0u64); 2];
    let mut images: [Vec<u8>; 4] = std::array::from_fn(|_| Vec::with_capacity(W * rows * 4));
    for (o, &ao) in sky.iter().enumerate() {
        let i = (first + rows - 1 - o / W) * W + o % W;
        let p = s[i];
        let bin = &mut bins[usize::from(p.z < -5.)];
        bin.0 += ao as u64;
        bin.1 += 1;
        // OBJ has positive V up. The internal texture coordinates run down.
        let n = normal(s, i, dx) * Vec3::new(1., -1., 1.);
        let rough = (p.rough * 255.).round() as u8;
        let rgb = [
            p.colour.to_array().map(to_srgb8),
            (0.5 * n + 0.5).to_array().map(|k| (k * 255.).round() as u8),
            [rough; 3],
            [ao; 3],
        ];
        for (map, c) in images.iter_mut().zip(rgb) {
            map.extend(c);
            map.push(255)
        }
    }
    println!(
        "{} sky 0..255 {:?} min {} max {}",
        path.display(),
        bins.map(|(sum, n)| (n, sum as f64 / n.max(1) as f64)),
        sky.iter().min().unwrap(),
        sky.iter().max().unwrap()
    );
    for (kind, buf) in ["color", "normal", "rough", "ao"].into_iter().zip(images) {
        image(path, kind, W as u32, rows as u32, buf);
    }
}

pub fn run(dir: &str) {
    for oak in [false, true] {
        let mut tree = Trunk::new(oak);
        for y in 1..=120 {
            tree.year(y)
        }
        let skin = tree.raster(120, H);
        let (base, _) = tree_part(oak);
        let mesh = surface(&base, &skin);
        for &(name, bottom) in pieces(oak) {
            study(
                &Path::new(dir).join(name),
                &mesh,
                bottom,
                &skin,
                tree.girth / W as f32,
            );
        }
    }
}
