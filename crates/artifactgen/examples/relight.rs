//! CPU check of exported maps. Rows: albedo, left sun, right sun, sky, sky with occlusion.
//! Run with an output directory. Add `moss NAME` for a close crop and a five-metre view, one picture per light.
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
        println!("bake {:.0} ms, {} mm/texel", r.bake_ms, l.texel_mm);
        // Skin that got less than a quarter of its texels shows as streaks. The underside is meant to have fewer.
        let (mut thin, mut all) = (0., 0.);
        for v in l.mesh.idx.chunks_exact(3) {
            let [i, j, k] = [0, 1, 2].map(|q| v[q] as usize);
            let n = (l.mesh.pos[j] - l.mesh.pos[i]).cross(l.mesh.pos[k] - l.mesh.pos[i]);
            let uv = (l.mesh.uv[j] - l.mesh.uv[i]).perp_dot(l.mesh.uv[k] - l.mesh.uv[i]).abs();
            if n.y > -0.5 * n.length() {
                all += n.length();
                thin += if uv * (l.tex.albedo.size as f32 * l.texel_mm * 0.001).powi(2) < 0.25 * n.length() { n.length() } else { 0. };
            }
        }
        println!("stretched skin {:.2} %", 100. * thin / all);
        let tag = std::env::args().nth(3).unwrap_or("new".into());
        // One metre: 1080 lines and 60 degrees. Five metres: the same on a 4K screen.
        for (view, scale, side) in [("1m", 935., 900), ("5m", 374., 520)] {
            look(&l.mesh, &l.tex, scale, side, &format!("{dir}/{{}}_{view}_{tag}.png"));
        }
        // The same moss on a wall, 1.2 metres of it.
        let clock = std::time::Instant::now();
        let s = generate_sheet(&SheetParams { material: Material::Masonry(Masonry::default()), metres: Vec2::splat(1.2), texture_size: 1024, growth: Growth { moss: 0.6, ..Default::default() }, ..Default::default() });
        println!("sheet {:.0} ms", clock.elapsed().as_secs_f32() * 1e3);
        let lean = Mat3::from_rotation_x(-0.55);
        let corners = [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y];
        let wall = MeshData {
            pos: corners.map(|c| lean * Vec3::new(c.x - 0.5, 0.5 - c.y, 0.) * 1.2).to_vec(),
            nrm: vec![lean * Vec3::Z; 4],
            uv: corners.to_vec(),
            tan: vec![Vec3::X.extend(1.); 4],
            aux: vec![],
            below: vec![],
            flutter: vec![],
            idx: vec![0, 2, 1, 0, 3, 2],
        };
        look(&wall, &s.tex, 750., 900, &format!("{dir}/{{}}_wall_{tag}.png"));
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
        let hits = visible(m, &points, screen, W);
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

type Hit = Option<([usize; 3], Vec3)>;
/// The nearest triangle under each pixel, and where in it.
fn visible(m: &MeshData, points: &[Vec3], screen: impl Fn(usize) -> Vec2, side: usize) -> Vec<Hit> {
    let mut hits = vec![None; side * side];
    let mut depth = vec![f32::MIN; side * side];
    for tri in m.idx.chunks_exact(3) {
        let ids = [0, 1, 2].map(|k| tri[k] as usize);
        let [a, b, c] = ids.map(&screen);
        let area = (b - a).perp_dot(c - a);
        if area.abs() < 1e-7 {
            continue;
        }
        let lo = a.min(b).min(c).max(Vec2::ZERO).as_uvec2();
        let hi = a.max(b).max(c);
        if hi.min_element() < 0. {
            continue;
        }
        let hi = hi.min(Vec2::splat((side - 1) as f32)).as_uvec2();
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
                let i = y as usize * side + x as usize;
                if z > depth[i] {
                    depth[i] = z;
                    hits[i] = Some((ids, w))
                }
            }
        }
    }
    hits
}
/// Filtered pictures of one rock: pigment alone, sun, low sun and cloud. Occlusion dims only the sky.
/// Nine samples per pixel, as a game's anisotropic filter would take on a steep face. No cast shadows.
fn look(m: &MeshData, t: &PbrTextures, scale: f32, side: usize, path: &str) {
    const FINE: usize = 3;
    let n = side * FINE;
    let rot = Mat3::from_rotation_x(0.55);
    let (lo, hi) = m.bounds();
    let points: Vec<_> = m.pos.iter().map(|p| rot * (*p - (lo + hi) * 0.5)).collect();
    let px = scale * FINE as f32;
    let hits = visible(m, &points, |i| points[i].truncate() * Vec2::new(px, -px) + n as f32 * 0.5, n);
    let texel = {
        let (mut a, mut b) = (0., 0.);
        for v in m.idx.chunks_exact(3) {
            let [i, j, k] = [0, 1, 2].map(|q| v[q] as usize);
            a += (m.pos[j] - m.pos[i]).cross(m.pos[k] - m.pos[i]).length();
            b += (m.uv[j] - m.uv[i]).perp_dot(m.uv[k] - m.uv[i]).abs();
        }
        (a / b).sqrt() / t.albedo.size as f32
    };
    let mip = (1. / (px * texel)).log2().round().max(0.) as usize;
    let fetch = |t: &Tex, uv: Vec2, color: bool| {
        let w = (t.size >> mip) as usize;
        let q = (uv * w as f32 - 0.5).max(Vec2::ZERO);
        let (i, f) = (q.as_uvec2(), q.fract());
        let at = |x: usize, y: usize| {
            let o = 4 * (y.min(w - 1) * w + x.min(w - 1));
            let c = &t.mips[mip][o..o + 3];
            if color { hex((c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32) } else { Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 255. }
        };
        let (x, y) = (i.x as usize, i.y as usize);
        at(x, y).lerp(at(x + 1, y), f.x).lerp(at(x, y + 1).lerp(at(x + 1, y + 1), f.x), f.y)
    };
    let names = ["unlit", "sun", "low", "cloud"];
    let mut sums = vec![[Vec3::ZERO; 4]; side * side];
    let mut mean = (Vec3::ZERO, 0.);
    for (i, hit) in hits.into_iter().enumerate() {
        let to = &mut sums[i / n / FINE * side + i % n / FINE];
        let Some((ids, w)) = hit else {
            to.iter_mut().for_each(|s| *s += Vec3::new(0.10, 0.10, 0.10));
            continue;
        };
        let mix = |g: &dyn Fn(usize) -> Vec3| g(ids[0]) * w.x + g(ids[1]) * w.y + g(ids[2]) * w.z;
        let uv = mix(&|i| m.uv[i].extend(0.)).truncate();
        let nn = mix(&|i| m.nrm[i]);
        let tan = mix(&|i| m.tan[i].truncate());
        let frame = Mat3::from_cols(tan, nn.cross(tan) * m.tan[ids[0]].w, nn);
        let c = fetch(&t.albedo, uv, true);
        let orm = fetch(&t.orm, uv, false);
        let d = (rot * (frame * (fetch(&t.normal, uv, false) * 2. - 1.))).normalize();
        // A pale blue sky over brown ground, and a warm sun three to four times as strong.
        let up = 0.5 + 0.5 * (rot.transpose() * d).y;
        let sky = Vec3::new(0.20, 0.17, 0.13).lerp(Vec3::new(0.85, 0.95, 1.10), up) * orm.x;
        let sun = |v: Vec3| Vec3::new(1.05, 0.98, 0.86) * 2.6 * d.dot(rot * v.normalize()).max(0.);
        let lit = [
            Vec3::splat(2.),
            sky * 0.75 + sun(Vec3::new(-0.75, 0.80, 0.55)),
            sky * 0.75 + sun(Vec3::new(-1.0, 0.25, 0.35)),
            Vec3::new(0.32, 0.31, 0.29).lerp(Vec3::splat(1.), up) * orm.x * 2.4,
        ];
        lit.iter().zip(to).for_each(|(l, s)| *s += c * *l);
        mean.0 += c;
        mean.1 += 1.;
    }
    println!("{path}: mip {mip}, mean colour {:.4}", mean.0 / mean.1);
    for (k, name) in names.iter().enumerate() {
        let px = sums.iter().flat_map(|s| { let c = (s[k] / (FINE * FINE) as f32).to_array().map(to_srgb8); [c[0], c[1], c[2], 255] }).collect();
        std::fs::write(path.replace("{}", name), png(&Tex::new(side as u32, side as u32, TexKind::Color, px))).unwrap();
    }
}
