use artifactgen::{
    export::png,
    glam::{Mat3, Vec2, Vec3},
    util::*,
    *,
};
use glam::Vec4;

// Match bevy_artifactgen::upload_thing. Approximate the anisotropic
// footprint by a row of trilinear taps along its major axis.
struct Footprint {
    step: Vec2,
    taps: usize,
    lod: f32,
}
impl Footprint {
    fn new(dx: Vec2, dy: Vec2, size: Vec2, limit: f32, bias: f32) -> Self {
        let (x, y) = (dx * size, dy * size);
        let (a, b, c) = (x.length_squared(), x.dot(y), y.length_squared());
        let delta = (a - c).hypot(2. * b);
        let major = ((a + c + delta) * 0.5).sqrt();
        let minor = x.perp_dot(y).abs() / major.max(1e-8);
        let width = minor.max(major / limit).max(1.);
        let taps = (major / width).ceil().clamp(1., limit) as usize;
        let (s, c) = (0.5 * (2. * b).atan2(a - c)).sin_cos();
        Self {
            step: (dx * c + dy * s) / taps as f32,
            taps,
            lod: (width.log2() + bias).max(0.),
        }
    }
    fn sample(&self, tex: &mesh::Tex, uv: Vec2, repeat: bool, lut: &[f32; 256]) -> Vec4 {
        let last = tex.mips.len() - 1;
        let l = (self.lod as usize).min(last);
        let fraction = self.lod.fract();
        let bilinear = |uv: Vec2, level: usize| {
            let (w, h) = (
                (tex.size >> level).max(1) as i32,
                (tex.height >> level).max(1) as i32,
            );
            let p = uv * Vec2::new(w as f32, h as f32) - 0.5;
            let f = p - p.floor();
            let q = p.floor().as_ivec2();
            let address = |i: i32, n: i32| {
                if repeat {
                    i.rem_euclid(n)
                } else {
                    i.clamp(0, n - 1)
                }
            };
            let read = |x, y| {
                let i = 4 * (address(q.y + y, h) * w + address(q.x + x, w)) as usize;
                let v = &tex.mips[level][i..i + 4];
                let channel = |k: usize| {
                    if tex.srgb {
                        lut[v[k] as usize]
                    } else {
                        v[k] as f32 / 255.
                    }
                };
                Vec4::new(channel(0), channel(1), channel(2), v[3] as f32 / 255.)
            };
            read(0, 0)
                .lerp(read(1, 0), f.x)
                .lerp(read(0, 1).lerp(read(1, 1), f.x), f.y)
        };
        let mut sum = Vec4::ZERO;
        for i in 0..self.taps {
            let p = uv + self.step * (i as f32 + 0.5 - 0.5 * self.taps as f32);
            let a = bilinear(p, l);
            sum += if fraction > 0. && l < last {
                a.lerp(bilinear(p, l + 1), fraction)
            } else {
                a
            };
        }
        sum / self.taps as f32
    }
}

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
impl View {
    fn fragments(
        m: &MeshData,
        pts: &[Vec3],
        w: usize,
        mut visit: impl FnMut([usize; 3], [f32; 3], f32, usize, Vec2, Vec2),
    ) {
        for tri in m.idx.chunks_exact(3) {
            let [i, j, k] = [0, 1, 2].map(|n| tri[n] as usize);
            let [a, b, c] = [i, j, k].map(|n| pts[n].truncate());
            let det = (b - a).perp_dot(c - a);
            if det.abs() < 1e-7 {
                continue;
            }
            let (ab, ac) = (b - a, c - a);
            let (du, dv) = (m.uv[j] - m.uv[i], m.uv[k] - m.uv[i]);
            let dx = (du * ac.y - dv * ab.y) / det;
            let dy = (dv * ab.x - du * ac.x) / det;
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
                    visit([i, j, k], [u, v, q], z, y as usize * w + x as usize, dx, dy);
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
        Self::fragments(m, &pts, w, |_, _, h, i, _, _| {
            if h >= 0. {
                mask[i] = mask[i].max((-h / 0.32).exp());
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
        blur(mask.clone(), 0.05)
            .into_iter()
            .zip(blur(mask, 0.18))
            .map(|(a, b)| 0.55 * a + 0.38 * b)
            .collect()
    }
    fn draw(&self, parts: &[(&MeshData, &PbrTextures)], path: &str) {
        let s = self.size;
        let ss = 2;
        let w = s * ss;
        let mut hit: Vec<_> = (0..w * w)
            .map(|_| Hit {
                z: f32::MIN,
                c: Vec3::ZERO,
                n: Vec3::ZERO,
            })
            .collect();
        let lut = std::array::from_fn(|i| hex(i as u32).z);
        let bias = std::env::var("MIP_BIAS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.);
        for (part, &(m, t)) in parts.iter().enumerate() {
            let wood = part == 0;
            let legacy = path.contains("_nearest_");
            let mut bins = [0u64; 16];
            let mut last = None;
            let mut fp = Footprint::new(Vec2::ZERO, Vec2::ZERO, Vec2::ONE, 1., bias);
            let pts: Vec<_> = m
                .pos
                .iter()
                .map(|p| {
                    let v = self.rot * *p;
                    ((v.truncate() - self.origin) * Vec2::new(1., -1.) * (self.scale * ss as f32)
                        + w as f32 * 0.5)
                        .extend(v.z)
                })
                .collect();
            Self::fragments(m, &pts, w, |[i, j, k], [u, v, q], z, index, dx, dy| {
                let h = &mut hit[index];
                if z <= h.z || m.pos[i].y * u + m.pos[j].y * v + m.pos[k].y * q < 0. {
                    return;
                }
                let uv = m.uv[i] * u + m.uv[j] * v + m.uv[k] * q;
                if last != Some([i, j, k]) {
                    // Gradients must span a final screen pixel, not one of
                    // the nine sub-pixel coverage samples.
                    fp = Footprint::new(
                        dx * ss as f32,
                        dy * ss as f32,
                        Vec2::new(t.albedo.size as f32, t.albedo.height as f32),
                        if wood { 16. } else { 4. },
                        bias,
                    );
                    last = Some([i, j, k]);
                }
                bins[(fp.lod.round() as usize).min(15)] += 1;
                let sample = |tex: &mesh::Tex| {
                    if !legacy {
                        return fp.sample(tex, uv, wood, &lut);
                    }
                    let xy = (uv.rem_euclid(Vec2::ONE) * tex.size as f32).as_uvec2();
                    let o = 4 * (xy.y * tex.size + xy.x) as usize;
                    Vec4::from_array(std::array::from_fn(|k| {
                        let c = tex.mips[0][o + k];
                        if tex.srgb && k < 3 {
                            lut[c as usize]
                        } else {
                            c as f32 / 255.
                        }
                    }))
                };
                let color = sample(&t.albedo);
                if !wood && color.w < 0.5 {
                    return;
                }
                h.z = z;
                h.c = color.truncate();
                let n = (m.nrm[i] * u + m.nrm[j] * v + m.nrm[k] * q).normalize_or(Vec3::Y);
                let a = m.tan[i] * u + m.tan[j] * v + m.tan[k] * q;
                let b = a.truncate().normalize_or(Vec3::X);
                let nt = sample(&t.normal).truncate() * 2. - Vec3::ONE;
                h.n = (Mat3::from_cols(b, n.cross(b) * a.w, n) * nt).normalize_or(n);
            });
            if !wood {
                println!("{path} requested mip bins {bins:?}")
            }
        }
        let shadow = self.contact(parts[0].0);
        let sun = Vec3::new(-1., 0.85, 0.46).normalize();
        for (k, light) in ["sun", "cloud"].iter().enumerate() {
            let mut bytes = Vec::new();
            for i in 0..s * s {
                let ground = if (i / s) as f32
                    > s as f32 * 0.5 + self.origin.y * self.scale - 0.04 * s as f32
                {
                    hex(0x776a51) * (1. - shadow[i])
                } else if k == 0 {
                    hex(0xaccbe0)
                } else {
                    hex(0xd4dade)
                };
                let mut c = Vec3::ZERO;
                for y in 0..ss {
                    let o = (i / s * ss + y) * w + i % s * ss;
                    for h in &hit[o..o + ss] {
                        c += if h.z == f32::MIN {
                            ground
                        } else if k == 0 {
                            h.c * (0.32 + 1.8 * sun.dot(h.n).max(0.))
                        } else {
                            h.c * (0.85 + 0.35 * h.n.y)
                        };
                    }
                }
                bytes.extend((c / (ss * ss) as f32).to_array().map(to_srgb8));
                bytes.push(255);
            }
            std::fs::write(
                path.replace("{}", light),
                png(&mesh::Tex::new(
                    s as u32,
                    s as u32,
                    mesh::TexKind::Color,
                    bytes,
                )),
            )
            .unwrap();
        }
    }
}
use artifactgen::{skin::TreeKind, tree::*};
fn views(m: &MeshData, tex: &PbrTextures, field: &str, y: f32, folder: &str, quick: bool) {
    let centre = m
        .pos
        .iter()
        .filter(|p| (p.y - y).abs() < 0.32)
        .fold(Vec4::ZERO, |v, p| v + p.extend(1.));
    let centre = (centre.truncate() / centre.w).with_y(y);
    for (label, tilt) in [("face", 0.), ("slant", 0.70)] {
        for d in [1, 3, 8] {
            if quick && (label != "face" || d != 1) {
                continue;
            }
            let rot = Mat3::from_rotation_x(tilt) * Mat3::from_rotation_y(0.25);
            let mut origin = (rot * centre).truncate();
            if tilt > 0. {
                origin.y -= tilt.sin() * if y > 6. { 0.16 } else { 0.25 }
            }
            let v = View {
                rot,
                origin,
                size: 768,
                scale: 900. / d as f32,
            };
            v.draw(
                &[(m, tex)],
                &format!("{folder}/{field}_{label}_{d}m_{{}}.png"),
            );
        }
    }
}
fn tree_part(oak: bool) -> (MeshData, PbrTextures) {
    let p = if oak {
        TreeParams::fit(TreeKind::Oak, 12., 1)
    } else {
        TreeParams::fit(TreeKind::Pine, 16., 2)
    };
    let mut t = generate_tree(&p);
    let mut m = std::mem::take(&mut t.lods[0].wood);
    let end = m
        .idx
        .chunks_exact(6)
        .take_while(|tri| tri[2] != tri[5])
        .count()
        * 6;
    m.idx.truncate(end);
    let n = *m.idx.iter().max().unwrap() as usize + 1;
    m.pos.truncate(n);
    (m, t.bark.tex)
}

// Step A, physical units in mm. A ring keeps its height for its whole life.
// u follows a piece of the circumference as the radius increases.
const N: usize = 256;
const ROWS: usize = 1200;
const W: usize = 2048;
const H: usize = 8192;
fn index(x: i32, y: usize) -> usize {
    y * N + (x as usize & (N - 1))
}
fn start(y: usize) -> usize {
    (y as f32 * 0.078) as usize
}
fn size(age: usize) -> f32 {
    0.04 + 0.96 * (age as f32 / 120.).powf(0.68)
}
fn thickness(y: usize, yr: usize, oak: bool) -> f32 {
    let age = yr.saturating_sub(start(y)) as f32;
    let t = if oak {
        1.
    } else {
        1. - 0.89 * smoothstep(480., 650., y as f32)
    };
    (1. + 0.29 * age) * t
}
#[derive(Clone, Copy, Default)]
struct Break {
    u: f32,
    row: usize,
    born: usize,
    width: f32,
    share: f32,
    depth: f32,
    tip: f32,
    inner_pull: f32,
    seam: f32,
}
struct Shell {
    u: f32,
    row: usize,
    year: usize,
    shed: usize,
    rx: f32,
    ry: f32,
    lean: f32,
    curl: f32,
    id: u32,
}
struct Trunk {
    oak: bool,
    girth: f32,
    rng: Rng,
    strain: Vec<f32>,
    weak: Vec<f32>,
    relief: Vec<f32>,
    cuts: Vec<Break>,
    shells: Vec<Shell>,
    turn: Vec<f32>,
    scars: Vec<(f32, usize, f32)>,
}
impl Trunk {
    fn new(oak: bool) -> Self {
        let mut rng = Rng::new(if oak { 1981 } else { 2853 });
        let mut turn = vec![0.; N * ROWS];
        // The growth direction bends around the roots and old attachment scars.
        for y in 0..ROWS {
            for x in 0..N {
                let a = x as f32 * std::f32::consts::TAU / N as f32;
                turn[y * N + x] =
                    0.48 * (5. * a + 0.7 * (2. * a).sin()).sin() * (-(y as f32) / 46.).exp();
            }
        }
        let mut scars = Vec::new();
        for _ in 0..65 {
            let x = rng.int(N) as i32;
            let y = 110 + rng.int(ROWS - 160) as i32;
            let r = 10. + 16. * unit(hash3(x, y, 0, 12));
            scars.push((x as f32 / N as f32, y as usize, r));
            for dy in -25..26 {
                for dx in -18..19 {
                    let p = Vec2::new(dx as f32, dy as f32 * 0.55);
                    turn[index(x + dx, (y + dy) as usize)] -=
                        0.038 * p.x * p.y * (-p.length_squared() * 0.013).exp();
                }
            }
        }
        let weak = (0..N * ROWS).map(|_| rng.range(0.67, 1.42)).collect();
        Self {
            oak,
            girth: if oak { 2120. } else { 1560. },
            rng,
            weak,
            turn,
            scars,
            strain: vec![0.; N * ROWS],
            relief: vec![0.; N * ROWS],
            cuts: vec![],
            shells: vec![],
        }
    }
    fn year(&mut self, yr: usize) {
        let rows = ROWS.min(1 + (yr as f32 / 0.078) as usize);
        let du = self.girth / N as f32;
        self.relief.fill(0.);
        let mut opened = vec![Vec::<f32>::new(); ROWS];
        for b in &mut self.cuts {
            let age = yr - start(b.row);
            let stretch = size(age) - size(age - 1);
            // A compliant split takes up growth on either side. As its floor
            // accumulates new cork, some of the pull returns to the floor.
            let t = thickness(b.row, yr, self.oak);
            b.width += stretch * b.share * b.tip;
            b.depth = (b.depth + 0.135 * b.tip).min(t * 0.86);
            let reach = (t * 1.38 + 4.) / du / size(age);
            let x = b.u * N as f32;
            opened[b.row].push(x);
            if yr - b.born > 22 {
                b.inner_pull += stretch * b.share;
                if b.inner_pull > 1.35 {
                    b.seam += stretch * b.share * b.tip
                }
            }
            for k in x.floor() as i32 - reach.ceil() as i32..=x.ceil() as i32 + reach.ceil() as i32
            {
                let free = (1. - ((k as f32 - x) / reach).abs()).max(0.) * b.tip;
                let j = index(k, b.row);
                self.relief[j] = self.relief[j].max(free);
            }
        }
        for y in 0..rows {
            let age = yr.saturating_sub(start(y));
            if age < 4 {
                continue;
            }
            let delta = (size(age) / size(age - 1) - 1.) * smoothstep(3., 18., age as f32);
            for i in y * N..(y + 1) * N {
                let strain = &mut self.strain[i];
                *strain = (*strain + delta) * (0.974 - 0.76 * self.relief[i]);
            }
        }
        for _ in 0..rows * 2 {
            let row = self.rng.int(rows);
            let x = self.rng.int(N);
            let j = row * N + x;
            if self.strain[j] < 0.34 * self.weak[j] {
                continue;
            }
            let age = yr - start(row);
            let thickness0 = thickness(row, yr, self.oak);
            let reach = (thickness0 * 1.50 + 4.) / du / size(age);
            let share = self.rng.range(0.6, 1.52) * (thickness0 * 1.36 + 5.);
            let run =
                self.rng.range(7., if self.oak { 83. } else { 22. }) * (0.7 + thickness0 * 0.045);
            let drift = self.rng.range(-0.18, 0.18);
            let mut arms = Vec::new();
            for sign in [-1, 1] {
                let n = (run * self.rng.range(0.45, 1.65)) as i32;
                let mut pos = x as f32;
                let mut slope = drift * sign as f32;
                let first = arms.len();
                let mut met = false;
                for k in (if sign == 1 { 1 } else { 0 })..n {
                    let y = (row as i32 + sign * k) as usize;
                    if y >= rows || start(y) + 2 >= yr {
                        break;
                    }
                    let i = index(pos.round() as i32, y);
                    // Stop at the first existing free edge, even if it
                    // opened earlier in this same year. Limit each step so
                    // the tip cannot leap across that edge between rings.
                    let nearest = opened[y]
                        .iter()
                        .map(|v| (*v - pos + 128.).rem_euclid(256.) - 128.)
                        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                        .unwrap_or(256.);
                    if nearest.abs() < 2.7 {
                        if k < 2 {
                            break;
                        }
                        pos += nearest;
                        met = true;
                    }
                    if !met && k > 2 && self.strain[i] < 0.017 {
                        break;
                    }
                    let tip = 1.;
                    arms.push(Break {
                        inner_pull: 0.,
                        seam: 0.,
                        u: (pos / N as f32).rem_euclid(1.),
                        row: y,
                        born: yr,
                        width: 0.32 * tip,
                        share,
                        depth: 0.45,
                        tip,
                    });
                    if met {
                        break;
                    }
                    let a = pos.round() as i32;
                    let toward = self.relief[index(a + 2, y)] - self.relief[index(a - 2, y)];
                    for d in -(reach as i32)..=reach as i32 {
                        self.strain[index(a + d, y)] *= (d as f32 / reach).abs().min(1.);
                    }
                    slope = 0.73 * slope
                        + self.rng.range(-0.32, 0.32)
                        + 0.16 * toward
                        + 0.14 * (self.weak[index(a - 1, y)] - self.weak[index(a + 1, y)]);
                    pos += (slope + (drift + self.turn[i]) * sign as f32).clamp(-1.15, 1.15);
                }
                let len = arms.len() - first;
                for (j, b) in arms[first..].iter_mut().enumerate() {
                    let remaining = (len - j) as f32;
                    let tip = smoothstep(0., (len as f32 * 0.62).max(3.), remaining);
                    b.tip = if met { 0.55 + tip * 0.45 } else { tip };
                }
            }
            if arms.len() > 3 {
                for b in &arms {
                    opened[b.row].push(b.u * N as f32);
                }
                self.cuts.extend(arms);
            }
        }
        // Each new shell has its own lifetime. Short-lived scales uncover
        // younger cork, especially on the thinner, higher pine stem.
        for _ in 0..rows * (if self.oak { 1 } else { 3 }) {
            let row = self.rng.int(rows);
            let age = yr.saturating_sub(start(row));
            if age < 2 || !self.rng.chance(size(age)) {
                continue;
            }
            let u = self.rng.f();
            let i = index((u * N as f32) as i32, row);
            let t = thickness(row, yr, self.oak);
            let life = if self.oak {
                self.rng.range(25., 95.)
            } else {
                self.rng.range(2., 14.) + 0.53 * t
            };
            // In the upper pine the thin papery cork separates in larger sheets.
            let paper = if self.oak {
                0.
            } else {
                smoothstep(520., 670., row as f32)
            };
            let scale = self.rng.range(5., 21.);
            let rx = (scale + 0.09 * t) * (1. + paper * (0.12 + 1.12 * smoothstep(9., 21., scale)));
            let ry = rx * self.rng.range(1.1, if self.oak { 4.6 } else { 2.9 });
            self.shells.push(Shell {
                u,
                row,
                year: yr,
                shed: yr + (life * (1. - 0.42 * self.relief[i])) as usize,
                rx,
                ry,
                lean: self.turn[i] + self.rng.range(-0.32, 0.32),
                curl: self.rng.range(0.3, 1.65),
                id: self.rng.u32(),
            });
        }
    }
}
use rayon::prelude::*;
#[derive(Clone, Copy, Default)]
struct Skin {
    profile: f32,
    weathering: f32,
    z: f32,
    colour: Vec3,
    rough: f32,
}
fn grain(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let i = x.floor() as i32;
    let j = y.floor() as i32;
    let h = |a: i32, b: i32| {
        unit(hash_u32(
            (a.rem_euclid(period) as u32) ^ ((b as u32).wrapping_mul(314159)) ^ seed,
        )) - 0.5
    };
    let t = smoothstep(0., 1., x - i as f32);
    lerp(
        lerp(h(i, j), h(i + 1, j), t),
        lerp(h(i, j + 1), h(i + 1, j + 1), t),
        smoothstep(0., 1., y - j as f32),
    )
}
impl Trunk {
    fn raster(&self, year: usize, height: usize) -> Vec<Skin> {
        let mut cuts = vec![vec![]; ROWS];
        let mut layers = vec![vec![]; ROWS];
        let mut transverse = vec![vec![]; ROWS];
        // Reunite both arms at the point of rupture. Sideways tears can
        // run from a tip into the next weakened margin, across a ridge.

        for path in self
            .cuts
            .chunk_by(|a, b| a.share == b.share && a.born == b.born)
        {
            let mut arm = path.to_vec();
            arm.sort_by_key(|b| b.row);

            for ab in arm.windows(2) {
                cuts[ab[0].row].push((ab[0], ab[1]));
            }
        }
        // Older margins part crosswise only later. Follow adjacent pairs
        // for several rings. Reject any tear with another split in its way.
        let mut bridges = Vec::new();
        for row in 1..ROWS - 4 {
            for (b, _) in &cuts[row] {
                let seed = b.u.to_bits() ^ b.born as u32;
                if unit(hash_u32(seed)) > 0.16 {
                    continue;
                }
                let rise = if self.oak {
                    1
                } else {
                    1 + (unit(hash_u32(seed ^ 3)) * 3.) as usize
                };
                let end = row + rise;
                let Some((c, _)) = cuts[end].iter().filter(|(c, _)| c.share != b.share).min_by(
                    |(a, _), (c, _)| {
                        (a.u - b.u)
                            .rem_euclid(1.)
                            .total_cmp(&(c.u - b.u).rem_euclid(1.))
                    },
                ) else {
                    continue;
                };
                let span = (c.u - b.u).rem_euclid(1.) * self.girth;
                if !(21.0..89.).contains(&span) {
                    continue;
                }
                let born = b.born.max(c.born) + 10 + (unit(hash_u32(seed ^ 11)) * 32.) as usize;
                if born >= year {
                    continue;
                }
                let blocked = cuts[row..=end].iter().flatten().any(|(d, _)| {
                    let f = (d.u - b.u).rem_euclid(1.) * self.girth;
                    d.share != b.share && d.share != c.share && f < span
                });
                if !blocked {
                    bridges.push((born, row, seed, b.u, span, rise, b.depth.min(c.depth)))
                }
            }
        }
        bridges.sort_by_key(|b| b.0);
        let mut taken = vec![false; ROWS * N];
        for (born, row, seed, u, span, rise, depth) in bridges {
            let first = (u * N as f32) as i32;
            let len = (span * N as f32 / self.girth) as i32;
            if (first..=first + len).any(|x| taken[index(x, row)]) {
                continue;
            }
            let free = if self.oak { 8 } else { 10 };
            for y in row.saturating_sub(free)..=(row + rise + free).min(ROWS - 1) {
                for x in first + 1..first + len {
                    taken[index(x, y)] = true
                }
            }
            let power =
                (depth * (if self.oak { 0.48 } else { 0.72 })).min((year - born) as f32 * 0.17);
            for r in row.saturating_sub(2)..=(row + rise + 2).min(ROWS - 1) {
                transverse[r].push((u, span, row as f32, rise as f32, power, seed));
            }
        }
        // New tears in the last few years can only start on wide, intact
        // faces. Grow into the least constrained neighbouring strip and stop
        // before meeting a margin or crossing a transverse tear.
        let mut rng = Rng::new(if self.oak { 6137 } else { 8416 });
        for _ in 0..480 {
            let row = 2 + rng.int(241);
            let x = rng.int(N);
            let born = 98 + rng.int(22);
            if year <= born || self.weak[index(x as i32, row)] > 1.02 {
                continue;
            }
            let distance = |p: f32, a: f32| ((p - a + 0.5).rem_euclid(1.) - 0.5).abs() * self.girth;
            let pos = x as f32 / N as f32;
            let intact = |p: f32, y: usize, r: f32| {
                let clear = cuts[y]
                    .iter()
                    .all(|(b, _)| distance(p, b.u) > r + 0.45 * b.width);
                clear
                    && transverse[y].iter().all(|&(u, span, _, _, _, _)| {
                        distance(p, u + span * 0.5 / self.girth) > span.abs() * 0.5 + 1.
                    })
            };
            if !intact(pos, row, 26.) {
                continue;
            }
            let mut crack = vec![(row, pos)];
            let slope = rng.range(-0.29, 0.29);
            for dir in [-1, 1] {
                let mut u = pos;
                for k in 1..=rng.int(8) + 2 {
                    let y = (row as i32 + dir * k as i32) as usize;
                    if y >= ROWS {
                        break;
                    }
                    let idx = index((u * N as f32) as i32, y);
                    u = (u
                        + (rng.range(-0.24, 0.24) + dir as f32 * (slope + self.turn[idx]))
                            / N as f32)
                        .rem_euclid(1.);
                    if !intact(u, y, 12.) {
                        break;
                    }
                    crack.push((y, u));
                }
            }
            if crack.len() < 5 {
                continue;
            }
            crack.sort_by_key(|p| p.0);
            let share = rng.f();
            let at = |j: usize| {
                let (row, u) = crack[j];
                let tip = (std::f32::consts::PI * j as f32 / (crack.len() - 1) as f32)
                    .sin()
                    .max(0.);
                let age = (year - born) as f32;
                Break {
                    u,
                    row,
                    share,
                    tip,
                    born,
                    width: 0.115 * age * tip,
                    depth: 0.20 * age * tip,
                    ..Default::default()
                }
            };
            for j in 0..crack.len() - 1 {
                cuts[crack[j].0].push((at(j), at(j + 1)))
            }
        }
        for s in &self.shells {
            if s.shed + 20 < year {
                continue;
            }
            let r = (s.ry * 0.13) as usize + 2;
            for events in &mut layers[s.row.saturating_sub(r)..=(s.row + r).min(ROWS - 1)] {
                events.push(s)
            }
        }
        let mut skin = vec![Skin::default(); height * W];
        skin.par_chunks_mut(W).enumerate().for_each(|(y, row)| {
            let fy = y as f32 * ROWS as f32 / H as f32;
            let iy = fy as usize;

            let thick = thickness(iy, year, self.oak);
            let dx = self.girth / W as f32;
            // Old neighbouring splits bound the piece of exposed bark.
            // Keep the same weathering bias along it until a new crack starts.
            let mut plate = [0f32; W];
            let mut borders: Vec<_> = cuts[iy]
                .iter()
                .filter(|(b, _)| b.born < 95 && b.depth > 1.2)
                .map(|(b, c)| {
                    let u = b.u + ((c.u - b.u + 0.5).rem_euclid(1.) - 0.5) * fy.fract();
                    (
                        (u.rem_euclid(1.) * W as f32) as usize,
                        unit(hash_u32(b.share.to_bits())) - 0.5,
                    )
                })
                .collect();
            borders.sort_by_key(|p| p.0);
            for i in 0..borders.len() {
                let (x, hue) = borders[i];
                let end = if i + 1 < borders.len() {
                    borders[i + 1].0
                } else {
                    borders[0].0 + W
                };
                for j in x..end {
                    plate[j % W] = hue
                }
            }
            let mut wall = [0f32; W];
            let mut lost = [0f32; W];
            let mut chip = [0f32; W];
            let mut grain1 = [0f32; W];
            let mut grain2 = [0f32; W];
            let mut outer = [0f32; W];
            let mut remnants = [0f32; W];
            let mut fractured = [0f32; W];
            let mut splinters = [0f32; W];
            let mut rim = [0f32; W];
            let mut birth = [0f32; W];
            for x in 0..W {
                let a = x as f32 / W as f32;
                grain1[x] =
                    grain(a * 128., fy * 0.62, 128, 31) + 0.48 * grain(a * 512., fy * 2.4, 512, 64);
                grain2[x] = grain(a * 512., fy * 1.25, 512, 325)
                    + 0.55 * grain(a * 1024., fy * 5., 1024, 11);
            }
            let mut slit = [0f32; W];
            for &(b, c) in &cuts[iy] {
                let t = fy.fract();
                let u = b.u + ((c.u - b.u + 0.5).rem_euclid(1.) - 0.5) * t;
                let width = lerp(b.width, c.width, t);
                let depth = lerp(b.depth, c.depth, t);
                let seam = lerp(b.seam, c.seam, t);
                // Variable resistance along the two banks. A bank runs
                // right to the cleft, including as the tip tapers out.
                let key = b.share.to_bits();
                let weak = grain(fy * 0.137, b.share, 4096, key);
                let bias = grain(fy * 0.069, b.share, 4096, key ^ 49);
                let opening = 0.38 + 1.04 * smoothstep(-0.39, 0.39, weak);
                let reach =
                    (width * 0.61 + depth * 0.56) * opening * if self.oak { 1.14 } else { 1. };
                let cx = u * W as f32;
                let r = ((reach + 1.) * 2. / dx) as i32 + 6;
                for j in cx as i32 - r..=cx as i32 + r {
                    let x = j as usize & (W - 1);
                    let across =
                        (j as f32 - cx) * dx + grain1[x] * width.min(7.) * 0.69 + grain2[x] * 0.79;
                    let bank =
                        (1. + across.signum() * (0.20 + bias * 0.65) + grain1[x] * 0.36).max(0.25);
                    let q = (across.abs() / (0.68 + reach * bank)).min(1.);
                    let face = (1. - q)
                        * depth
                        * (0.54 + opening * 0.41)
                        * if self.oak { 1.16 } else { 1. };
                    let gap = 1.
                        - smoothstep(
                            0.,
                            0.9 + (0.16 * width + 0.20 * seam) * opening,
                            across.abs(),
                        );
                    let tear = gap * depth * smoothstep(-0.43, 0.06, weak + 0.31 * grain2[x]);
                    wall[x] = wall[x].max(face);
                    slit[x] = slit[x].max(tear);
                    lost[x] = lost[x].max(face + tear * 0.47);
                }
            }
            for &(u, span, y0, dy, power, key) in &transverse[iy] {
                let first = (u * W as f32) as i32;
                let run = span.abs() / dx;
                for j in 0..=run as i32 {
                    let x = (first + j * span.signum() as i32) as usize & (W - 1);
                    let t = j as f32 / run;
                    let rise = dy * t
                        + 1.41 * grain(t * 3., 0., 3, key)
                        + 0.38 * grain(t * 9., 0., 9, key);
                    let d = ((fy - y0 - rise) * 10. + grain1[x] * 3. + grain2[x] * 1.5).abs()
                        / (1. + (dy * 10. / span).powi(2)).sqrt();
                    let depth = power * (1. + 0.32 * grain1[x]);
                    let hit = (1. - smoothstep(0.3, depth * 0.19 + 0.6, d)) * depth;
                    slit[x] = slit[x].max(hit);
                    lost[x] = lost[x]
                        .max(hit + (1. - smoothstep(0., depth * 0.97 + 1., d)) * depth * 0.43);
                }
            }
            for s in &layers[iy] {
                let dy = (fy - s.row as f32) * 10.;
                let v = dy / s.ry;
                let cx = s.u * W as f32 + dy * s.lean / dx;
                let r = (s.rx * 1.4 / dx) as i32 + 1;
                let age = (year - s.year) as f32;
                let hue = unit(hash_u32(s.id));
                for j in cx as i32 - r..=cx as i32 + r {
                    let x = j as usize & (W - 1);
                    let u = (j as f32 - cx) * dx / s.rx;
                    let edge = 1. - v * v - u * u
                        + 0.59 * grain(u * 1.8, v * 2.3, 11, s.id)
                        + 0.43 * grain1[x]
                        + 0.09 * grain2[x]
                        + u * v * (hue - 0.5);
                    if edge < 0. {
                        continue;
                    }
                    let cover = smoothstep(0., (1.65 / s.rx).max(0.035), edge);
                    let high = if self.oak {
                        0.
                    } else {
                        smoothstep(510., 655., fy)
                    };
                    if s.shed <= year {
                        let fresh = (year - s.shed) as f32;
                        chip[x] = chip[x].max(cover * (-fresh * (0.36 - 0.14 * high)).exp());
                        // The oak cap fractures locally as an old sheet
                        // loosens. A broken patch exposes another step.
                        if self.oak {
                            fractured[x] += cover * (0.7 + 1.3 * hue);
                            // Persistent oak fibres tear lengthwise when an
                            // overlying shell is lost. A few bundles stay raised.
                            let bundle =
                                grain((u + 0.14 * grain1[x]) * s.rx / 3.2, v * 2.1, 257, s.id);
                            splinters[x] += cover
                                * (smoothstep(0.04, 0.31, bundle) * 3.8
                                    - smoothstep(0.18, 0.42, -bundle) * 2.2);
                        }
                        continue;
                    }
                    // Laminae separate first at their exposed ends.
                    let rolled = 1. - smoothstep(0., (5.8 / s.rx).clamp(0.13, 0.52), edge);
                    let peel = rolled * s.curl * (0.73 + 0.33 * v);
                    let lip = if self.oak { 0.42 } else { 1.78 + 1.85 * high };
                    let attached = smoothstep(1.5, 7., age) * smoothstep(0.05, 0.54, hue);
                    // A retained grey lamina remains on the outside. Its raised
                    // torn edge separates it from the younger orange cork.
                    rim[x] = lerp(
                        rim[x],
                        peel * lip * (1. + high * 0.46 * attached)
                            + high * attached * (1.35 + 0.58 * rolled),
                        cover,
                    );
                    // Old attached scales remain grey until the shell drops.

                    remnants[x] = lerp(remnants[x], attached, cover * 0.83);
                    outer[x] += cover * (0.29 + 0.11 * edge) * (1. - 0.57 * high);
                    chip[x] *= 1. - (0.31 - 0.13 * high) * cover;
                    if self.oak {
                        fractured[x] += cover * rolled * (1. - hue) * 1.3;
                        if age > 12. {
                            let weak = grain(u * s.rx / 4.3, v * 1.8, 257, s.id);
                            let split = smoothstep(0.13, 0.38, weak + 0.14 * grain1[x]);
                            splinters[x] +=
                                cover * split * (rolled * 2.1 - 1.45) * smoothstep(12., 38., age);
                        }
                    }
                    birth[x] = lerp(birth[x], hue - 0.5 + 0.36 * (-age / 7.).exp(), cover);
                }
            }
            for x in 0..W {
                let papery = if self.oak {
                    0.
                } else {
                    smoothstep(430., 490., fy)
                        * (1. - smoothstep(10., 14., thick + 3.6 * birth[x] + 0.31 * outer[x]))
                };
                let furrow = lost[x] * (1. - 0.98 * papery) * if self.oak { 1.57 } else { 1. };
                let side = smoothstep(0.15, 3.2, furrow);
                let torn = smoothstep(0.4, 6.5, slit[x] * (1. - 0.98 * papery));
                let grit = unit(hash3(x as i32, y as i32, 0, 141)) - 0.5;
                let old = if self.oak {
                    hex(0x7b7267).lerp(hex(0x89735e), chip[x])
                } else {
                    hex(0x837467)
                };
                let grey = old.lerp(hex(0xb57b50), chip[x] * if self.oak { 0.08 } else { 0.65 });
                // Retained older sheets vary with the age of their outer layer.
                let retained =
                    (remnants[x] * 1.27 + 0.29 * smoothstep(0.52, 1.6, outer[x])).clamp(0., 1.);
                let rusty = hex(0x81523a)
                    .lerp(
                        hex(0xc78750),
                        (0.19 + 0.56 * chip[x] + 0.35 * birth[x]).clamp(0., 1.),
                    )
                    .lerp(hex(0x907967), retained);
                // The same material continues down each bank. Only the
                // inner exposed fibres have a distinct pigment.
                let c = grey
                    .lerp(rusty, papery)
                    .lerp(hex(0x73604f), side * 0.34)
                    .lerp(hex(0x4f392b), torn * 0.89);
                let weather = smoothstep(2., 22., thick);
                let crumble = if self.oak {
                    weather * smoothstep(0., 1.55, fractured[x])
                } else {
                    0.
                };
                let broken = if self.oak {
                    (0.57 + 0.28 * crumble).max(side) * weather
                } else {
                    side
                };
                // Each lip cuts through several layers. Their thickness
                // differs along the face, so the steps end in torn edges.
                let a = x as f32 / W as f32;
                let fibre = grain(a * 512. + grain1[x] * 0.61, fy * 0.29, 512, 753);
                let layer = if self.oak {
                    fibre + 0.25 * grain2[x]
                } else {
                    grain1[x] + 0.5 * grain2[x]
                };
                // Uneven laminae end in long torn lips. No periodic
                // quantisation of a noisy height field into little pits.
                let mut ledges = 0.;
                if side > 0. {
                    let grain_along = grain(a * 234. + grain1[x] * 0.23, fy * 0.22, 234, 731);
                    let cut = furrow + grain_along * 1.4 + 0.17 * outer[x];
                    for (edge, thickness) in
                        [(1.4, 2.2), (4.2, 3.5), (8.8, 4.1), (14.6, 5.8), (22., 6.)]
                    {
                        let shift = grain(a * 88., fy * 0.14, 88, edge as u32 + 103);
                        let d = (cut - edge) / thickness + 0.52 * shift;
                        ledges +=
                            thickness * (smoothstep(-0.19, 0.19, d) - smoothstep(-0.8, 0.8, d));
                    }
                    ledges *= side;
                }
                let z = (outer[x] + rim[x]) * (1. - side * 0.74) * if self.oak { 0.4 } else { 1. }
                    + grain1[x] * (0.33 + broken * 1.15)
                    + grain2[x] * (0.20 + broken * 0.42)
                    + grit * (0.12 + broken * 0.21)
                    + fibre * broken * 2.45
                    + layer * broken * 0.69
                    - furrow
                    - ledges
                    - fractured[x] * weather * 0.89;
                // The densely sampled normal holds thin tears, fibres and
                // steps. Keep only the slower change of depth on the mesh.
                let z = z + splinters[x] * weather * (1. - 0.76 * side);
                let profile = outer[x] * (1. - side * 0.75)
                    - wall[x] * (1. - papery) * if self.oak { 1.14 } else { 0.76 }
                    - fractured[x] * weather * 0.42;
                row[x] = Skin {
                    profile,
                    weathering: plate[x],
                    z,
                    colour: c
                        * (1.
                            + (if self.oak { 0.28 } else { 0.55 }) * birth[x] * (1. - 0.36 * side)
                            + 0.16 * grain1[x]
                            + 0.14 * grain2[x]
                            + (0.08 + 0.16 * broken) * grit
                            + 0.24 * layer * broken),
                    rough: 0.84 - 0.22 * chip[x] + 0.10 * broken,
                };
            }
            // The same sites that deflected the splits retain a broken
            // dark stump at the centre of a swollen, closing collar.
            if !self.oak && fy > 475. {
                for &(u, site, r) in &self.scars {
                    let dy = (fy - site as f32) * 10.;
                    if dy.abs() > 2.4 * r || year <= start(site) + 7 {
                        continue;
                    }
                    let cx = u * W as f32;
                    let n = (r * 2.3 / dx).ceil() as i32;
                    for j in cx as i32 - n..=cx as i32 + n {
                        let x = j as usize & (W - 1);
                        let a = (j as f32 - cx) * dx / r;
                        let d = a.hypot((dy / r + 0.22 * a) * 0.9)
                            + 0.26 * grain1[x]
                            + 0.09 * grain2[x];
                        let exposed = 1. - smoothstep(0.41, 0.73, d);
                        let ring = 1. - smoothstep(0., 0.84, (d - 1.).abs());
                        row[x].profile += r * (0.32 * ring - 0.38 * exposed);
                        row[x].z += r * (0.32 * ring - 0.38 * exposed);
                        row[x].colour = row[x]
                            .colour
                            .lerp(hex(0x5f4937), 0.58 * ring)
                            .lerp(hex(0x382820) * (1. + 0.8 * grain2[x]), exposed);
                    }
                }
            }
        });
        // Feather short discontinuities where a tip ends. This varies
        // pigmentation only, independently of relief and visibility.
        let patina: Vec<_> = skin.iter().map(|p| p.weathering).collect();
        skin.par_chunks_mut(W).enumerate().for_each(|(y, row)| {
            let strength = 1. - smoothstep(420., 540., y as f32 * ROWS as f32 / H as f32);
            if strength == 0. {
                return;
            }
            for (x, p) in row.iter_mut().enumerate() {
                let mut shade = 0.;
                for j in -14i32..=14 {
                    let yy = (y as i32 + j).clamp(0, height as i32 - 1) as usize;
                    shade += patina[yy * W + x] * (15 - j.abs()) as f32 / 225.;
                }
                let tint = if self.oak {
                    Vec3::new(0.84, 0.74, 0.57)
                } else {
                    Vec3::new(0.61, 0.93, 1.19)
                };
                p.colour *= Vec3::ONE + tint * (shade * strength);
            }
        });
        skin
    }
}
fn normal(s: &[Skin], i: usize, dx: f32) -> Vec3 {
    let x = i % W;
    // The central gradient of a steep wall can change sign over
    // one texel. Use the longer chord for the broad wall, keeping
    // the local derivative of the exposed cork on top of it.
    let across = |d: usize| s[i - x + ((x + d) % W)];
    let along = |d: isize| s[(i as isize + d * W as isize).clamp(0, s.len() as isize - 1) as usize];
    let fine = |p: Skin| p.z - p.profile;
    let a = fine(across(W - 1)) + across(W - 4).profile * 0.25;
    let b = fine(across(1)) + across(4).profile * 0.25;
    let c = fine(along(-1)) + along(-3).profile / 3.;
    let d = fine(along(1)) + along(3).profile / 3.;
    Vec3::new((a - b) / (2. * dx), (d - c) * (H as f32 / 24000.), 1.).normalize()
}
fn save(path: &str, w: usize, h: usize, rgba: Vec<u8>) {
    std::fs::write(
        path,
        png(&mesh::Tex::new(
            w as u32,
            h as u32,
            mesh::TexKind::Color,
            rgba,
        )),
    )
    .unwrap();
}
fn swatch(s: &[Skin], dx: f32, path: &str) {
    let mut data = Vec::new();
    for y in (12..908).rev() {
        for x in 700..1212 {
            let i = y * W + x;
            let n = normal(s, i, dx);
            let a = 0.38 + 1.36 * n.dot(Vec3::new(-0.75, -0.53, 0.50).normalize()).max(0.);
            data.extend((s[i].colour * a).to_array().map(to_srgb8));
            data.push(255)
        }
    }
    save(path, 512, 896, data);
}
fn maps(s: &[Skin], dx: f32) -> PbrTextures {
    let make = |kind, mode| {
        let mut data = vec![0u8; W * H * 4];
        data.par_chunks_mut(W * 4).enumerate().for_each(|(y, row)| {
            for (x, px) in row.chunks_exact_mut(4).enumerate() {
                let i = (H - 1 - y) * W + x;
                let rgb = match mode {
                    0 => s[i].colour.to_array().map(to_srgb8),
                    1 => (normal(s, i, dx) * 0.5 + 0.5)
                        .to_array()
                        .map(|v| (v * 255.).round() as u8),
                    _ => [255, (s[i].rough * 255.) as u8, 0],
                };
                px[..3].copy_from_slice(&rgb);
                px[3] = 255
            }
        });
        mesh::Tex::new(W as u32, H as u32, kind, data)
    };
    PbrTextures {
        albedo: make(mesh::TexKind::Color, 0),
        normal: make(mesh::TexKind::Normal, 1),
        orm: make(mesh::TexKind::Linear, 2),
    }
}
// Subdivide the existing stem for this study. Keep its lean, flare and taper.
fn surface(base: &MeshData, s: &[Skin]) -> MeshData {
    let sides = base.idx[2] as usize - 2;
    let mut m = MeshData::default();
    let w = sides * 29;
    let mut rows = 0;
    for seg in base.idx.chunks_exact(sides * 6) {
        let a = seg[0] as usize;
        let b = seg[5] as usize;
        let axis = |i| base.pos[i..i + sides].iter().map(|v| v.y).sum::<f32>() / sides as f32;
        let (lo, hi) = (axis(a), axis(b));
        let count = ((hi - lo) * 365.).ceil().max(1.) as usize;
        for j in 0..count {
            let t = j as f32 / count as f32;
            let y = lerp(lo, hi, t);
            if !(0.0..11.985).contains(&y) {
                continue;
            }
            for x in 0..=w {
                let f = (x % w) as f32 * sides as f32 / w as f32;
                let k = f as usize;
                let at = |r: usize| r + k;
                let mix = |p: &[Vec3]| {
                    let row = |r| p[at(r)].lerp(p[at(r) + 1], f.fract());
                    row(a).lerp(row(b), t)
                };
                let p = mix(&base.pos);
                let n = mix(&base.nrm).normalize();
                let u = x as f32 / w as f32;
                // Sample the continuous large-scale profile at the
                // vertex. Sub-resolution crumbs belong in the normal map.
                let sx = u * W as f32 - 0.5;
                let sy = y / 12. * H as f32 - 0.5;
                let mut height = 0.;
                let mut weight = 0.;
                for j in sy.floor() as i32 - 4..=sy.floor() as i32 + 5 {
                    let wy = (5. - (j as f32 - sy).abs()).max(0.);
                    let row = j.clamp(0, H as i32 - 1) as usize * W;
                    for i in sx.floor() as i32 - 6..=sx.floor() as i32 + 7 {
                        let wt = wy * (7. - (i as f32 - sx).abs()).max(0.);
                        height += s[row + (i as usize & (W - 1))].profile * wt;
                        weight += wt;
                    }
                }
                let height = height / weight;
                m.pos.push(p + n * (height * 0.00078));
                m.nrm.push(n);
                m.tan.push(base.tan[at(a)].lerp(base.tan[at(b)], t));
                m.uv.push(Vec2::new(u, 1. - y / 12.));
                if rows > 0 && x > 0 {
                    let i = (m.pos.len() - 1) as u32;
                    let prev = i - w as u32 - 1;
                    m.idx.extend([prev - 1, prev, i, prev - 1, i, i - 1]);
                }
            }
            rows += 1;
        }
    }
    m
}
#[path = "bark_grown/stage.rs"]
mod stage;
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let dir = &args[1];
    if args.iter().any(|a| a == "obj") {
        return stage::run(dir);
    }
    println!("A3 · broken fibres");
    let quick = args.iter().any(|s| s == "quick");
    for oak in [false, true] {
        let mut trunk = Trunk::new(oak);
        let name = if oak { "oak" } else { "pine" };
        let dx = trunk.girth / W as f32;
        for y in 1..=120 {
            trunk.year(y);
            if [10, 30, 60, 120].contains(&y) {
                println!(
                    "{name} year {y}, {} split segments, {} shells",
                    trunk.cuts.len(),
                    trunk.shells.len()
                );
                if y < 120 {
                    swatch(&trunk.raster(y, 1200), dx, &format!("{dir}/{name}_{y}.png"))
                }
            }
        }
        let skin = trunk.raster(120, H);
        swatch(&skin, dx, &format!("{dir}/{name}_120.png"));
        let (base, _) = tree_part(oak);
        let m = surface(&base, &skin);
        let tex = maps(&skin, dx);
        views(&m, &tex, name, 1.23, dir, quick);
        if !oak {
            views(&m, &tex, "upper", 8., dir, quick)
        }
    }
}
