//! CPU check of exported maps. Rows: albedo, left sun, right sun, sky, sky with occlusion.
//! Run with an output directory. Add `moss` for a close crop and five-metre view.
//! Join matching strips from different runs horizontally.
use artifactgen::{
    export::png,
    glam::{Mat3, Vec2, Vec3},
    rock::*,
    skin::*,
    util::*,
    *,
};
const W: usize = 384;

fn main() {
    let dir = std::env::args().nth(1).expect("output directory");
    std::fs::create_dir_all(&dir).unwrap();
    // Compare a centre crop at one metre with the full rock at five metres.
    if std::env::args().nth(2).as_deref() == Some("moss") {
        let (_, p) = presets()
            .into_iter()
            .find(|(name, _)| *name == "Mossy quartzite")
            .unwrap();
        let r = generate(&RockParams {
            sim_resolution: 64,
            mesh_resolution: 96,
            texture_size: 2048,
            lods: 1,
            ..p
        })
        .unwrap();
        let l = &r.lods[0];
        for distance in [1., 5.] {
            // Orthographic equivalent of a 1080p camera with 60 degree vertical field of view.
            let scale = 540. / (distance * 30f32.to_radians().tan());
            let mip = (1000. / (scale * l.texel_mm)).log2().round().max(0.) as usize;
            println!(
                "{distance} m: {scale} px/m, {} mm/texel, mip {mip}",
                l.texel_mm
            );
            let mut view = View::new();
            view.mip = mip;
            view.rock(&l.mesh, &l.tex, Some(scale));
            view.write(&dir, &format!("{distance}m"));
        }
        return;
    }
    let sheet = |name: &str, material, metres, far, growth| {
        let s = generate_sheet(&SheetParams {
            material,
            metres: Vec2::splat(metres),
            far,
            growth,
            texture_size: W.next_power_of_two() as u32,
            ..Default::default()
        });
        let mut view = View::new();
        for i in 0..W * W {
            view.sample(
                i,
                &s.tex,
                Vec2::new((i % W) as f32 + 0.5, (i / W) as f32 + 0.5) / W as f32,
                Mat3::IDENTITY,
            );
        }
        view.write(&dir, name);
    };
    for kind in RockKind::ALL {
        sheet(
            &format!("{kind:?}"),
            Material::Cliff(Cliff::of(kind)),
            36.,
            true,
            Growth::NONE,
        );
    }
    sheet(
        "moss",
        Material::Masonry(Masonry::default()),
        1.2,
        false,
        Growth {
            moss: 1.,
            ..Growth::NONE
        },
    );
    sheet(
        "control",
        Material::Masonry(Masonry::default()),
        1.2,
        false,
        Growth::NONE,
    );
    for cover in Cover::ALL {
        sheet(
            &format!("{cover:?}-roof"),
            Material::Roof(Roof::of(cover)),
            1.6,
            false,
            Growth::NONE,
        );
    }
    for (name, p) in presets() {
        if !matches!(p.kind, RockKind::Basalt | RockKind::Quartzite) {
            continue;
        }
        let r = generate(&RockParams {
            sim_resolution: 64,
            mesh_resolution: 96,
            texture_size: 512,
            lods: 1,
            ..p
        })
        .unwrap();
        let l = &r.lods[0];
        let mut view = View::new();
        view.rock(&l.mesh, &l.tex, None);
        view.write(&dir, name);
    }
}
struct View {
    pixels: Vec<u8>,
    sum: f64,
    count: usize,
    mip: usize,
}
impl View {
    fn new() -> Self {
        Self {
            pixels: [60, 60, 60, 255].repeat(W * W * 5),
            sum: 0.,
            count: 0,
            mip: 0,
        }
    }
    fn sample(&mut self, i: usize, t: &PbrTextures, uv: Vec2, frame: Mat3) {
        let w = (t.albedo.size >> self.mip) as usize;
        let [x, y] = (uv * w as f32)
            .as_uvec2()
            .to_array()
            .map(|a| (a as usize).min(w - 1));
        let o = 4 * (y * w + x);
        let rgb = |t: &Tex| Vec3::from_array([0, 1, 2].map(|k| t.mips[self.mip][o + k] as f32));
        let c = rgb(&t.albedo).map(|v| hex((v as u32) << 16).x);
        self.sum += c.dot(Vec3::new(0.2126, 0.7152, 0.0722)) as f64;
        self.count += 1;
        let n = (frame * (rgb(&t.normal) / 127.5 - 1.)).normalize();
        let sky = 0.85 + 0.35 * n.y;
        let sun = |x| 0.25 + 2.1 * n.dot(Vec3::new(x, 0.18, 0.32).normalize()).max(0.);
        for (row, gain) in [1., sun(-1.), sun(1.), sky, sky * rgb(&t.orm).x / 255.]
            .into_iter()
            .enumerate()
        {
            let at = 4 * (row * W * W + i);
            self.pixels[at..at + 3].copy_from_slice(&(c * gain).to_array().map(to_srgb8));
        }
    }
    // Orthographic view from slightly above. Resolve visibility before measuring mean albedo.
    fn rock(&mut self, m: &MeshData, t: &PbrTextures, scale: Option<f32>) {
        let rot = Mat3::from_rotation_x(0.55);
        let (lo, hi) = m.bounds();
        let points: Vec<_> = m.pos.iter().map(|p| rot * (*p - (lo + hi) * 0.5)).collect();
        let scale = scale.unwrap_or_else(|| {
            W as f32 * 0.47
                / points
                    .iter()
                    .map(|p| p.truncate().abs().max_element())
                    .fold(0., f32::max)
        });
        let screen = |i: usize| {
            points[i].truncate() * Vec2::new(scale, -scale) + Vec2::splat(W as f32 * 0.5)
        };
        let mut hits = vec![None; W * W];
        let mut depth = vec![f32::MIN; W * W];
        for tri in m.idx.chunks_exact(3) {
            let ids = [0, 1, 2].map(|k| tri[k] as usize);
            let [a, b, c] = ids.map(screen);
            let area = (b - a).perp_dot(c - a);
            if area.abs() < 1e-7 {
                continue;
            }
            let lo = a.min(b).min(c).as_uvec2();
            let hi = a.max(b).max(c).min(Vec2::splat((W - 1) as f32)).as_uvec2();
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let p = Vec2::new(x as f32, y as f32) + 0.5;
                    let u = (b - p).perp_dot(c - p) / area;
                    let v = (c - p).perp_dot(a - p) / area;
                    let w = Vec3::new(u, v, 1. - u - v);
                    if w.min_element() < 0. {
                        continue;
                    }
                    let z = w.dot(Vec3::from_array(ids.map(|i| points[i].z)));
                    let i = y as usize * W + x as usize;
                    if z > depth[i] {
                        depth[i] = z;
                        hits[i] = Some((ids, w))
                    }
                }
            }
        }
        for (i, hit) in hits.into_iter().enumerate() {
            let Some(([a, b, c], w)) = hit else { continue };
            let uv = m.uv[a] * w.x + m.uv[b] * w.y + m.uv[c] * w.z;
            let n = m.nrm[a] * w.x + m.nrm[b] * w.y + m.nrm[c] * w.z;
            let tan = m.tan[a] * w.x + m.tan[b] * w.y + m.tan[c] * w.z;
            let frame = Mat3::from_cols(tan.truncate(), n.cross(tan.truncate()) * tan.w, n);
            self.sample(i, t, uv, rot * frame);
        }
    }
    fn write(self, dir: &str, name: &str) {
        println!("{name} {:.7}", self.sum / self.count as f64);
        let tex = Tex::new(W as u32, (5 * W) as u32, TexKind::Color, self.pixels);
        std::fs::write(format!("{dir}/{name}.png"), png(&tex)).unwrap();
    }
}
