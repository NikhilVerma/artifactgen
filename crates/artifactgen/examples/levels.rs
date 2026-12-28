//! CPU silhouettes and matched diffuse views, e.g. levels DIR Fern.
//! With ROW=old or ROW=new, writes unlabelled handover rows beside DIR.
//! Distance sets the orthographic pixel footprint at 1440p and 60 degrees vertically.
use artifactgen::{
    cover::*,
    export::png,
    glam::{Mat3, Vec2, Vec3},
    util::*,
    *,
};
use std::{
    collections::hash_map::DefaultHasher,
    fs,
    hash::{Hash, Hasher},
};

const F: f32 = 1247.077;
struct View {
    rot: Mat3,
    origin: Vec2,
    size: usize,
    scale: f32,
}
struct Hit {
    z: f32,
    c: Vec3,
    n: Vec3,
}
struct Image {
    area: f32,
    c: Vec3,
    mask: Vec<f32>,
    lights: [Vec<u8>; 2],
}
impl View {
    fn new(m: &MeshData, variant: usize, dist: f32) -> Self {
        let rot = Mat3::from_rotation_x(0.61) * Mat3::from_rotation_y(variant as f32 * 1.9 + 0.25);
        let (lo, hi) = m
            .pos
            .iter()
            .map(|p| (rot * *p).truncate())
            .fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
        let scale = F / dist;
        let size = (((hi - lo).max_element() * 1.25 * scale).ceil() as usize + 10).max(64);
        Self {
            rot,
            origin: (lo + hi) * 0.5,
            size,
            scale,
        }
    }
    fn draw(&self, m: &MeshData, t: &Tex, picture: bool) -> Image {
        self.raster(m, t, picture, false)
    }
    fn fragments(
        m: &MeshData,
        pts: &[Vec3],
        w: usize,
        mut visit: impl FnMut([usize; 3], [f32; 3], f32, usize),
    ) {
        for tri in m.idx.chunks_exact(3) {
            let [i, j, k] = [0, 1, 2].map(|n| tri[n] as usize);
            let [a, b, c] = [i, j, k].map(|n| pts[n].truncate());
            let det = (b - a).perp_dot(c - a);
            if det.abs() < 1e-7 {
                continue;
            }
            let lo = a.min(b).min(c).as_uvec2();
            let hi = a.max(b).max(c).min(Vec2::splat((w - 1) as f32)).as_uvec2();
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let p = Vec2::new(x as f32, y as f32) + 0.5;
                    let u = (b - p).perp_dot(c - p) / det;
                    let v = (c - p).perp_dot(a - p) / det;
                    let q = 1. - u - v;
                    if u.min(v).min(q) < 0. {
                        continue;
                    }
                    let z = pts[i].z * u + pts[j].z * v + pts[k].z * q;
                    visit([i, j, k], [u, v, q], z, y as usize * w + x as usize);
                }
            }
        }
    }

    // Comparison stage only. Project onto soil, fading with clearance.
    fn contact(&self, m: &MeshData) -> Vec<f32> {
        let w = self.size;
        let pts: Vec<_> = m
            .pos
            .iter()
            .map(|p| {
                let v = self.rot * Vec3::new(p.x, 0., p.z);
                ((v.truncate() - self.origin) * Vec2::new(1., -1.) * self.scale + w as f32 * 0.5)
                    .extend(p.y)
            })
            .collect();
        let mut mask = vec![0f32; w * w];
        Self::fragments(m, &pts, w, |_, _, h, i| {
            if h >= 0. {
                mask[i] = mask[i].max((-h / 0.045).exp());
            }
        });
        let blur = |mut a: Vec<f32>, radius: f32| {
            let mut tmp = vec![0.; w * w];
            // Two separable box passes. Transpose on write.
            for scale in [1., 0.57, 1., 0.57] {
                let r = (radius * self.scale * scale).round().max(1.) as usize;
                for (y, row) in a.chunks_exact(w).enumerate() {
                    let mut sum = row[..r].iter().sum::<f32>();
                    for x in 0..w {
                        if x + r < w {
                            sum += row[x + r];
                        }
                        if x > r {
                            sum -= row[x - r - 1];
                        }
                        tmp[x * w + y] = sum / (2 * r + 1) as f32;
                    }
                }
                std::mem::swap(&mut a, &mut tmp);
            }
            a
        };
        blur(mask.clone(), 0.0025)
            .into_iter()
            .zip(blur(mask, 0.016))
            .map(|(a, b)| 0.55 * a + 0.38 * b)
            .collect()
    }
    fn raster(&self, m: &MeshData, t: &Tex, picture: bool, soil: bool) -> Image {
        let s = self.size;
        // Resolve even subpixel blades before comparing covered fractions.
        let ss = (3500. / self.scale).ceil().clamp(1., 32.) as usize;
        let ss = if soil && s > 1280 { ss.min(4) } else { ss };
        let w = s * ss;
        assert!(w <= 6400, "oversized CPU view");
        let project = |p: Vec3| {
            let v = self.rot * p;
            ((v.truncate() - self.origin) * Vec2::new(1., -1.) * (self.scale * ss as f32)
                + w as f32 * 0.5)
                .extend(v.z)
        };
        let pts: Vec<_> = m.pos.iter().copied().map(project).collect();
        let mut hit: Vec<_> = (0..w * w)
            .map(|_| Hit {
                z: f32::MIN,
                c: Vec3::ZERO,
                n: Vec3::ZERO,
            })
            .collect();
        Self::fragments(m, &pts, w, |[i, j, k], [u, v, q], z, index| {
            let h = &mut hit[index];
            if z <= h.z {
                return;
            }
            if soil && m.pos[i].y * u + m.pos[j].y * v + m.pos[k].y * q < 0. {
                return;
            }
            h.z = z;
            let uv = m.uv[i] * u + m.uv[j] * v + m.uv[k] * q;
            let at = (uv * t.size as f32)
                .clamp(Vec2::ZERO, Vec2::splat((t.size - 1) as f32))
                .as_uvec2();
            let o = 4 * (at.y * t.size + at.x) as usize;
            h.c = Vec3::from_array([0, 1, 2].map(|k| hex((t.mips[0][o + k] as u32) << 16).x));
            if picture {
                let n =
                    (self.rot * (m.nrm[i] * u + m.nrm[j] * v + m.nrm[k] * q)).normalize_or(Vec3::Z);
                h.n = if n.z < 0. { -n } else { n };
            }
        });
        let shadow = soil.then(|| self.contact(m));
        let mut lights = [Vec::new(), Vec::new()];
        let mut mask = vec![0.; s * s];
        let mut total = [0f64; 3];
        let mut count = 0;
        let sun = Vec3::new(-1., 0.18, 0.36).normalize();
        for (i, alpha) in mask.iter_mut().enumerate() {
            let mut col = [Vec3::ZERO; 2];
            for y in 0..ss {
                let o = (i / s * ss + y) * w + i % s * ss;
                for h in &hit[o..o + ss] {
                    if h.z == f32::MIN {
                        continue;
                    }
                    *alpha += 1.;
                    count += 1;
                    for k in 0..3 {
                        total[k] += h.c[k] as f64;
                    }
                    if picture {
                        col[0] += h.c * (0.22 + 1.8 * sun.dot(h.n).max(0.));
                        col[1] += h.c * (0.85 + 0.35 * h.n.y);
                    }
                }
            }
            let samples = (ss * ss) as f32;
            *alpha /= samples;
            if picture {
                for k in 0..2 {
                    let ground = if let Some(mask) = &shadow {
                        hex(0x675443) * (1. - mask[i])
                    } else {
                        Vec3::splat(0.055)
                    };
                    let c = col[k] / samples + ground * (1. - *alpha);
                    lights[k].extend(c.to_array().map(to_srgb8));
                    lights[k].push(255);
                }
            }
        }
        Image {
            area: count as f32 / (ss * ss) as f32,
            c: Vec3::from_array(total.map(|v| (v / count.max(1) as f64) as f32)),
            mask,
            lights,
        }
    }
}
fn iou(a: &Image, b: &Image) -> f32 {
    let common = a
        .mask
        .iter()
        .zip(&b.mask)
        .map(|(a, b)| a.min(*b) as f64)
        .sum::<f64>() as f32;
    common / (a.area + b.area - common).max(1e-5)
}
fn fingerprint(m: &MeshData) -> u64 {
    let mut h = DefaultHasher::new();
    m.idx.hash(&mut h);
    for v in &m.pos {
        v.to_array().map(f32::to_bits).hash(&mut h)
    }
    for v in &m.nrm {
        v.to_array().map(f32::to_bits).hash(&mut h)
    }
    for v in &m.uv {
        v.to_array().map(f32::to_bits).hash(&mut h)
    }
    for v in &m.tan {
        v.to_array().map(f32::to_bits).hash(&mut h)
    }
    for v in &m.aux {
        v.to_array().map(f32::to_bits).hash(&mut h)
    }
    h.finish()
}
fn asset(species: Species) -> CoverAsset {
    generate_cover(&CoverParams {
        species,
        variants: 3,
        ..Default::default()
    })
}
// Same plant either side of each crossing. Crop only the empty margin, keeping
// the actual pixel footprint and a common baseline throughout the row.
fn row(a: &CoverAsset, dir: &str, name: &str, stage: &str) {
    // Use a flowering variant on both sides of the rosette comparisons.
    let variant = if matches!(a.params.species, Species::Daisy | Species::Plantain) {
        0
    } else {
        1
    };
    let meshes = &a.variants[variant];
    let mut tiles = vec![];
    for d in [0.5, 0.88, 0.92, 1.6, 2.35, 2.45, 4., 5.9, 6.1, 8., 10.] {
        let level = LOD_METRES.iter().filter(|&&cut| d >= cut).count();
        let v = View::new(&meshes[0], variant, d);
        let reference = v.draw(&meshes[0], &a.tex.albedo, false);
        let mut left = v.size;
        let mut right = 0;
        for (i, alpha) in reference.mask.iter().enumerate() {
            if *alpha > 0. {
                left = left.min(i % v.size);
                right = right.max(i % v.size);
            }
        }
        let ground = (v.size as f32 * 0.5 + v.origin.y * v.scale).round() as usize;
        let pad = ((right - left) / 10).max(9);
        tiles.push((
            v.size,
            left.saturating_sub(pad),
            (right + 1 + pad).min(v.size),
            ground,
            v.draw(&meshes[level], &a.tex.albedo, true).lights,
        ));
    }
    let width = 24 + tiles.iter().map(|t| t.2 - t.1 + 6).sum::<usize>();
    let top = tiles.iter().map(|t| t.3).max().unwrap();
    let height = top + tiles.iter().map(|t| t.0 - t.3).max().unwrap();
    for (k, light) in ["sun", "cloud"].iter().enumerate() {
        let bg = to_srgb8(0.055);
        let mut bytes = [bg, bg, bg, 255].repeat(width * height);
        let mut x = 12;
        for (size, left, right, ground, images) in &tiles {
            for y in 0..*size {
                let dst = ((y + top - ground) * width + x) * 4;
                bytes[dst..dst + 4 * (right - left)]
                    .copy_from_slice(&images[k][(y * size + left) * 4..(y * size + right) * 4]);
            }
            x += right - left + 6;
        }
        let tex = Tex::new(width as u32, height as u32, TexKind::Color, bytes);
        let round = if name == "Fern" { "r3" } else { "r2" };
        fs::write(
            format!("{dir}/../{round}_{name}_{light}_{stage}.png"),
            png(&tex),
        )
        .unwrap();
    }
}

// Keep the same world frame across revisions, including the soil plane at y=0.
fn closeup(a: &CoverAsset, dir: &str, name: &str, stage: &str) {
    let fern = name == "Fern";
    let footprint = match name {
        "Fern" => 0.43,
        "Clover" => 0.17,
        "Heather" => 0.24,
        "DryGrass" => 0.26,
        "Daisy" | "Cranesbill" => 0.105,
        "Lawn" | "Fescue" | "StarMoss" | "FeatherMoss" => 0.085,
        "Meadow" | "RoughGrass" | "Oxtongue" => 0.15,
        _ => 0.21,
    };
    let tips = std::env::var_os("C5").is_some();
    if tips && !matches!(name, "Dandelion" | "Cranesbill") {
        return;
    }
    let polish = std::env::var_os("C4").is_some();
    if polish && !matches!(name, "Cranesbill" | "Dandelion" | "Heather") {
        return;
    }
    let round = if std::env::var_os("F1").is_some() {
        "f1"
    } else if std::env::var_os("D1").is_some() {
        "d1"
    } else if tips {
        "c5"
    } else if polish {
        "c4"
    } else {
        "c3"
    };
    for group in [false, true] {
        if tips && group {
            continue;
        }
        let mut scene = MeshData::default();
        let poses = [
            (
                if matches!(name, "Daisy" | "Plantain") {
                    0
                } else {
                    1
                },
                0.,
                0.,
                2.15,
            ),
            (2, -1.05, 0.45, 0.7),
            (0, 1.05, 0.42, 3.3),
            (1, -0.57, -0.8, 4.5),
            (2, 0.6, -0.85, 5.2),
        ];
        for &(i, x, z, angle) in &poses[..if group { 5 } else { 1 }] {
            let r = Mat3::from_rotation_y(angle);
            scene.append(
                &a.variants[i][group as usize],
                |p| r * p + Vec3::new(x, 0., z) * footprint,
                |v| r * v,
            );
        }
        let (kind, dist, size) = match (group, fern) {
            (true, false) if matches!(name, "Daisy" | "Cranesbill") => ("group", 1.5, 380),
            (false, false) if matches!(name, "Daisy" | "Cranesbill") => ("near", 0.40, 570),
            (true, false) if matches!(name, "Heather" | "DryGrass" | "Plantain") => {
                ("group", 1.5, 940)
            }
            (false, false) if matches!(name, "Heather" | "DryGrass" | "Plantain") => {
                ("near", 0.55, 1240)
            }
            (false, _) if matches!(name, "StarMoss" | "FeatherMoss") => ("near", 0.20, 900),
            (false, _) if name == "Lawn" => ("near", 0.35, 1150),
            (false, _) if name == "Fescue" => ("near", 0.55, 1320),
            (false, _) if matches!(name, "Gravel" | "Cones" | "LeafLitter") => ("near", 0.14, 860),
            (false, _) if matches!(name, "Meadow" | "RoughGrass") => ("near", 0.45, 1280),
            (true, _) if name == "Fescue" => ("group", 1.5, 850),
            (true, _) if matches!(name, "Meadow" | "RoughGrass") => ("group", 1.5, 900),
            (true, true) => ("group", 1.5, 1420),
            (true, false) => ("group", 1.5, 680),
            (false, true) => ("near", 0.60, 1520),
            (false, false) => ("near", 0.40, 1000),
        };
        let height = match name {
            "Fern" | "Heather" => 0.075,
            "Plantain" => 0.135,
            "DryGrass" => 0.12,
            "Clover" | "Cranesbill" | "Daisy" => 0.03,
            "Meadow" => 0.11,
            "Fescue" => 0.09,
            "LeafLitter" | "Gravel" | "Cones" => 0.01,
            "RoughGrass" => 0.09,
            "Lawn" | "StarMoss" | "FeatherMoss" | "Oxtongue" => 0.015,
            _ => 0.045,
        };
        let view = View {
            rot: Mat3::from_rotation_x(0.61),
            origin: Vec2::new(
                if !group && name == "Dandelion" {
                    0.030
                } else {
                    0.
                },
                height,
            ),
            size,
            scale: F / dist,
        };
        let view = if !group && matches!(name, "Gravel" | "Cones" | "LeafLitter") {
            let (lo, hi) = scene
                .pos
                .iter()
                .map(|p| (view.rot * *p).truncate())
                .fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
            View {
                origin: (lo + hi) * 0.5,
                scale: size as f32 * 0.8 / (hi - lo).max_element(),
                ..view
            }
        } else {
            view
        };
        let image = view.raster(&scene, &a.tex.albedo, true, true);
        for (light, bytes) in ["sun", "cloud"].into_iter().zip(image.lights) {
            if (round == "f1" && !group && light == "cloud")
                || ((tips || polish) && group != (light == "cloud"))
            {
                continue;
            }
            let tex = Tex::new(size as u32, size as u32, TexKind::Color, bytes);
            fs::write(
                format!("{dir}/../{round}_{name}_{kind}_{light}_{stage}.png"),
                png(&tex),
            )
            .unwrap();
        }
    }
}

fn main() {
    let dir = std::env::args().nth(1).expect("output directory");
    fs::create_dir_all(&dir).unwrap();
    let only: Vec<_> = std::env::args().skip(2).collect();
    for species in Species::ALL {
        let name = format!("{species:?}");
        if !only.is_empty() && !only.contains(&name) {
            continue;
        }
        let a = asset(species);
        let mut rows = String::from(
            "species,variant,level,metres,tris,hash,area_px,area_ratio,iou,next_iou,r,g,b\n",
        );
        for (variant, lods) in a.variants.iter().enumerate() {
            for (l, m) in lods.iter().enumerate() {
                let d = LOD_METRES[l.saturating_sub(1)];
                for dist in [d, d * 0.5] {
                    let view = View::new(&lods[0], variant, dist);
                    let zero = view.draw(&lods[0], &a.tex.albedo, false);
                    let current = view.draw(m, &a.tex.albedo, false);
                    let next = if l + 1 < LEVELS {
                        iou(&current, &view.draw(&lods[l + 1], &a.tex.albedo, false))
                    } else {
                        1.
                    };
                    let [r, g, b] = (current.c / zero.c.max(Vec3::splat(1e-6))).to_array();
                    rows += &format!(
                        "{name},{variant},{l},{dist},{},{:016x},{:.3},{:.5},{:.5},{next:.5},{r:.5},{g:.5},{b:.5}\n",
                        m.tris(),
                        fingerprint(m),
                        current.area,
                        current.area / zero.area,
                        iou(&zero, &current)
                    );
                }
            }
            println!("{name} {variant}: {:?}", lods.each_ref().map(|m| m.tris()));
        }
        fs::write(format!("{dir}/{name}.csv"), rows).unwrap();
        if let Ok(stage) = std::env::var("CLOSE") {
            closeup(&a, &dir, &name, &stage);
        } else if let Ok(stage) = std::env::var("ROW") {
            row(&a, &dir, &name, &stage);
        } else if !only.is_empty() && std::env::var_os("TABLE_ONLY").is_none() {
            for d in [1, 2, 4, 8] {
                let view = View::new(&a.variants[0][0], 0, d as f32);
                for (l, m) in a.variants[0].iter().enumerate() {
                    for (k, bytes) in view
                        .draw(m, &a.tex.albedo, true)
                        .lights
                        .into_iter()
                        .enumerate()
                    {
                        let tex =
                            Tex::new(view.size as u32, view.size as u32, TexKind::Color, bytes);
                        fs::write(format!("{dir}/{name}-{d}-{l}-{k}.png"), png(&tex)).unwrap();
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_cover(species: Species, level: usize, overlap: [f32; 2]) {
        let a = asset(species);
        for (v, m) in a.variants.iter().enumerate() {
            for (d, overlap) in [LOD_METRES[level - 1], LOD_METRES[level - 1] * 0.5]
                .into_iter()
                .zip(overlap)
            {
                let view = View::new(&m[0], v, d);
                let base = view.draw(&m[0], &a.tex.albedo, false);
                let far = view.draw(&m[level], &a.tex.albedo, false);
                let area = far.area / base.area;
                let rgb = far.c / base.c;
                let outline = iou(&base, &far);
                assert!(
                    (area - 1.).abs() <= 0.05
                        && (rgb - 1.).abs().max_element() <= 0.05
                        && outline >= overlap,
                    "{species:?} {v} L{level} at {d}m: area {area}, RGB {rgb}, silhouette IoU {outline}"
                );
            }
        }
    }
    fn check_cost(species: Species) {
        for levels in asset(species).variants {
            for i in 2..LEVELS {
                let (a, b) = (levels[i - 1].tris(), levels[i].tris());
                assert!(a * 10 >= 18 * b, "{species:?} L{i}: {a} to {b}");
            }
        }
    }
    #[test]
    fn fern_level_two_keeps_leaflets() {
        check_cover(Species::Fern, 2, [0.75; 2])
    }
    #[test]
    fn fern_level_three_keeps_leaflets() {
        check_cover(Species::Fern, 3, [0.75; 2])
    }
    #[test]
    fn fern_budget() {
        check_cost(Species::Fern)
    }
    #[test]
    fn distant_plants_keep_cover() {
        for species in [Species::Heather, Species::StarMoss, Species::Gravel] {
            for level in [2, 3] {
                check_cover(species, level, [0.5; 2]);
            }
        }
    }
    #[test]
    fn distant_plants_fit_budget() {
        for species in [Species::Heather, Species::StarMoss, Species::Gravel] {
            check_cost(species)
        }
    }
    #[test]
    fn handovers_keep_the_whole_plant() {
        for species in [
            Species::Meadow,
            Species::RoughGrass,
            Species::DryGrass,
            Species::Clover,
            Species::Dandelion,
        ] {
            for level in 1..LEVELS {
                // At half distance even a subpixel shift at handover can move
                // a thin blade by its own width. Keep the area and RGB limits.
                check_cover(species, level, [0.65, 0.55]);
            }
        }
    }
    #[test]
    fn handovers_fit_existing_budgets() {
        // Triangle counts from 282fbbf for default variants, levels 1–3.
        for (species, limits) in [
            (
                Species::Meadow,
                [[4428, 1580, 464], [4464, 1580, 464], [5028, 1724, 608]],
            ),
            (
                Species::RoughGrass,
                [[5624, 2020, 616], [5228, 2020, 616], [5300, 2020, 616]],
            ),
            (
                Species::DryGrass,
                [[2668, 1416, 448], [2704, 1416, 448], [2596, 1416, 448]],
            ),
            (
                Species::Clover,
                [[11728, 2592, 816], [22376, 5968, 1884], [11728, 2592, 816]],
            ),
            (
                Species::Dandelion,
                [[2520, 1920, 272], [4010, 3080, 916], [4010, 3080, 916]],
            ),
            // Round two, second batch. Original costs from 64e37dc.
            (
                Species::Plantain,
                [[1384, 714, 244], [960, 384, 48], [1392, 706, 244]],
            ),
            (
                Species::Daisy,
                [[1578, 1002, 662], [832, 312, 36], [1578, 1002, 662]],
            ),
            (
                Species::FeatherMoss,
                [
                    [16832, 10862, 5220],
                    [16752, 10944, 5220],
                    [16948, 10966, 5220],
                ],
            ),
            (
                Species::Twigs,
                [[416, 312, 114], [376, 282, 84], [296, 222, 54]],
            ),
            (
                Species::LeafLitter,
                [[688, 236, 84], [536, 180, 44], [568, 188, 48]],
            ),
            (
                Species::Heather,
                [
                    [21258, 10263, 5411],
                    [23040, 10738, 5522],
                    [22446, 10651, 5492],
                ],
            ),
            // Last five, before 4ac7a83 is modified.
            (Species::Oxtongue, [[3536, 1360, 220]; 3]),
            (Species::Cranesbill, [[4264, 1012, 256]; 3]),
            (
                Species::Needles,
                [[3264, 1392, 408], [3200, 1344, 408], [3232, 1344, 408]],
            ),
            (
                Species::Lawn,
                [[3380, 1660, 384], [3508, 1660, 384], [3540, 1660, 384]],
            ),
            (
                Species::Fescue,
                [[5628, 3408, 984], [5976, 3552, 984], [5628, 3408, 984]],
            ),
        ] {
            for (v, levels) in asset(species).variants.iter().enumerate() {
                for i in 1..LEVELS {
                    let cost = levels[i].tris();
                    assert!(
                        cost * 10 <= limits[v][i - 1] * 11,
                        "{species:?} {v} L{i}: {cost}"
                    );
                    if i >= 2 {
                        assert!(
                            levels[i - 1].tris() * 10 >= 18 * cost,
                            "{species:?} {v} L{i}: {cost}"
                        );
                    }
                }
            }
        }
    }

    /// Drops, flowers and dense tufts cost most. Triangles before the levels kept every part (155896c), and how many percent
    /// of them each may cost now.
    #[test]
    fn budgets_hold_away_from_the_defaults() {
        let d = CoverParams { variants: 2, ..Default::default() };
        for (p, limits, percent) in [
            (CoverParams { species: Species::Fescue, dew: 1.0, ..d.clone() }, [[14563, 3408, 984], [14996, 3552, 984]], 110),
            (CoverParams { species: Species::Heather, flowers: 1.0, height: 2.0, ..d.clone() }, [[37316, 27508, 8132], [40186, 28214, 8716]], 115),
            (CoverParams { species: Species::Lawn, density: 2.0, ..d.clone() }, [[6608, 3332, 768], [6896, 3332, 768]], 110),
            (CoverParams { species: Species::Lawn, density: 2.0, dryness: 1.0, width: 0.7, ..d }, [[6468, 3716, 900], [6468, 3716, 900]], 110),
        ] {
            for (levels, limits) in generate_cover(&p).variants.iter().zip(limits) {
                for (i, limit) in (1..LEVELS).zip(limits) {
                    let cost = levels[i].tris();
                    assert!(cost * 100 <= limit * percent, "{:?} L{i}: {cost}, before {limit}", p.species);
                }
            }
        }
    }
    /// Scales follow the height of heather. Triangles of the taller shrub it replaced (52394f8), and at height 3 at most
    /// half as many again as at height 1.
    #[test]
    fn low_and_tall_heather_fit_their_budget() {
        let at = |height| generate_cover(&CoverParams { species: Species::Heather, height, variants: 3, ..Default::default() }).variants;
        let normal = at(1.0);
        for (height, limits) in [
            (0.3, [[19872, 10559, 5129, 3743], [20206, 10841, 5304, 3806], [20202, 10794, 5293, 3778]]),
            (3.0, [[74278, 47960, 24829, 10021], [79924, 51947, 26925, 10821], [79964, 52085, 26850, 10749]]),
        ] {
            for (v, levels) in at(height).iter().enumerate() {
                for (i, m) in levels.iter().enumerate() {
                    let (cost, one) = (m.tris(), normal[v][i].tris());
                    assert!(cost * 10 <= limits[v][i] * 11, "height {height}, {v} L{i}: {cost}, before {}", limits[v][i]);
                    assert!(cost * 2 <= one * 3, "height {height}, {v} L{i}: {cost}, at height 1 {one}");
                }
            }
        }
    }
    #[test]
    fn fern_and_heather_keep_the_near_shape() {
        for s in [Species::Fern, Species::Heather] {
            check_cover(s, 1, [0.75, 0.70]);
        }
    }
    #[test]
    fn fern_resolves_the_upright_fronds_within_budget() {
        for m in asset(Species::Fern).variants {
            assert!(m[1].tris() <= 13_000, "{}", m[1].tris());
        }
    }
    #[test]
    fn ground_cover_survives_the_handovers() {
        for species in [
            Species::Plantain,
            Species::FeatherMoss,
            Species::Twigs,
            Species::LeafLitter,
            Species::Daisy,
        ] {
            for level in 1..LEVELS {
                check_cover(species, level, [0.65, 0.55]);
            }
        }
    }

    #[test]
    fn small_leaves_and_blades_keep_cover() {
        for species in [
            Species::Oxtongue,
            Species::Cranesbill,
            Species::Needles,
            Species::Lawn,
            Species::Fescue,
        ] {
            for level in 1..LEVELS {
                check_cover(species, level, [0.65, 0.55]);
            }
        }
    }
}
