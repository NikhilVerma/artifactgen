//! Bare ground, laid down grain by grain. Crumbs, stones and dead fibres land one at a time and rest on what is already there.
//! The tile repeats without seams.
use crate::mesh::*;
use crate::rock::RockKind;
use crate::util::*;
use glam::{Vec2, Vec3, Vec4};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GroundParams {
    pub seed: u32,
    /// Tile side in metres.
    pub size: f32,
    /// Black leaf mould at 1, pale mineral soil at 0.
    pub organic: f32,
    pub sand: f32,
    /// Volcanic ash and rock flour instead of brown soil.
    pub ash: f32,
    pub crumbs: f32,
    pub clods: f32,
    pub stones: f32,
    pub stone_kind: RockKind,
    /// Dead stalks and root threads.
    pub fibres: f32,
    pub bumps: f32,
    pub wet: f32,
    pub texture_size: u32,
    pub mesh_cells: u32,
}
impl Default for GroundParams {
    fn default() -> Self {
        GroundParams { seed: 1, size: 2.0, organic: 0.55, sand: 0.0, ash: 0.0, crumbs: 0.7, clods: 0.45, stones: 0.35, stone_kind: RockKind::Granite, fibres: 0.5, bumps: 0.5, wet: 0.15, texture_size: 4096, mesh_cells: 250 }
    }
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Ground {
    pub params: GroundParams,
    pub mesh: MeshData,
    /// The same tile with few triangles, for distance.
    pub mesh_far: MeshData,
    pub tex: PbrTextures,
    heights: Vec<f32>,
    pub ms: f32,
}
impl Ground {
    /// Height at any point; the tile repeats forever.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let c = self.params.mesh_cells as usize;
        let f = |v: f32| (v / self.params.size + 0.5).rem_euclid(1.0) * c as f32;
        let (x, z) = (f(x), f(z));
        let (i, j) = ((x as usize).min(c - 1), (z as usize).min(c - 1));
        let g = |a: usize, b: usize| self.heights[b * (c + 1) + a];
        lerp(lerp(g(i, j), g(i + 1, j), x - i as f32), lerp(g(i, j + 1), g(i + 1, j + 1), x - i as f32), z - j as f32)
    }
    pub fn normal(&self, x: f32, z: f32) -> Vec3 {
        let e = self.params.size / self.params.mesh_cells as f32;
        Vec3::new(self.height(x - e, z) - self.height(x + e, z), 2.0 * e, self.height(x, z - e) - self.height(x, z + e)).normalize()
    }
}

/// Noise that repeats every `period` cells.
fn tile_noise(p: Vec2, period: i32, seed: u32) -> f32 {
    let f = p.floor();
    let d = p - f;
    let w = d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
    let g = |i: i32, j: i32| {
        let h = hash3((f.x as i32 + i).rem_euclid(period), (f.y as i32 + j).rem_euclid(period), 0, seed);
        let a = unit(h) * std::f32::consts::TAU;
        Vec2::from_angle(a).dot(d - Vec2::new(i as f32, j as f32)) * 1.5
    };
    lerp(lerp(g(0, 0), g(1, 0), w.x), lerp(g(0, 1), g(1, 1), w.x), w.y)
}
fn tile_fbm(uv: Vec2, freq: i32, oct: u32, gain: f32, seed: u32) -> f32 {
    let (mut s, mut a, mut f) = (0.0, 1.0, freq);
    for i in 0..oct {
        s += a * tile_noise(uv * f as f32, f, seed + i * 31);
        a *= gain;
        f *= 2;
    }
    s
}

struct Bed {
    n: usize,
    px: f32,
    h: Vec<f32>,
    c: Vec<Vec3>,
    r: Vec<f32>,
}
impl Bed {
    fn id(&self, x: i32, y: i32) -> usize {
        let n = self.n as i32;
        (y.rem_euclid(n) * n + x.rem_euclid(n)) as usize
    }
    /// Drops a lump. `facets` makes it a stone; otherwise it is a soft crumb.
    #[allow(clippy::too_many_arguments)]
    fn lump(&mut self, at: Vec2, r: f32, flat: f32, sink: f32, col: Vec3, rough: f32, facets: bool, rng: &mut Rng) {
        let rp = r / self.px;
        let k = (rp * 1.5).ceil() as i32;
        let (cx, cy) = (at.x as i32, at.y as i32);
        // It comes to rest on the ground under its rim, not only under its middle.
        let q = (rp * 0.5) as i32;
        let rest = [(0, 0), (q, 0), (-q, 0), (0, q), (0, -q)].iter().map(|(a, b)| self.h[self.id(cx + a, cy + b)]).sum::<f32>() / 5.0;
        let top = r * flat;
        let z0 = rest + top * (1.0 - 2.0 * sink);
        let rot = Vec2::from_angle(rng.range(0.0, 6.28));
        let stretch = rng.range(0.65, 1.0);
        let seed = rng.u32();
        let planes: Vec<(Vec3, f32)> = if facets { (0..9).map(|_| { let mut d = rng.dir(); d.y = d.y.abs(); (d.normalize(), rng.range(0.62, 0.95)) }).collect() } else { vec![] };
        for y in -k..=k {
            for x in -k..=k {
                let p = rot.rotate(Vec2::new(x as f32 - at.x.fract() + 0.5, y as f32 - at.y.fract() + 0.5)) / rp;
                let p = Vec2::new(p.x, p.y / stretch);
                let wob = 1.0 + 0.24 * noise(Vec3::new(p.x * 1.7, p.y * 1.7, seed as f32 % 91.0), seed);
                let d2 = p.length_squared() * wob;
                if d2 >= 1.0 {
                    continue;
                }
                let mut z = (1.0 - d2).sqrt();
                if facets {
                    for (n, o) in &planes {
                        if n.y > 0.05 {
                            z = z.min((o - n.x * p.x - n.z * p.y) / n.y);
                        }
                    }
                    z += 0.03 * noise(Vec3::new(p.x * 6.0, p.y * 6.0, 2.0), seed);
                } else {
                    z += 0.20 * noise(Vec3::new(p.x * 3.5, p.y * 3.5, 1.0), seed) + 0.10 * noise(Vec3::new(p.x * 9.0, p.y * 9.0, 1.0), seed);
                }
                let v = z0 + z * top;
                let o = self.id(cx + x, cy + y);
                if v > self.h[o] {
                    self.h[o] = v;
                    let tone = 1.0 + 0.16 * noise(Vec3::new(p.x * 5.0, p.y * 5.0, 4.0), seed);
                    // Fine soil clings to the lower edge.
                    self.c[o] = self.c[o].lerp(col * tone, smoothstep(1.0, 0.72, d2));
                    self.r[o] = rough;
                }
            }
        }
    }
    fn fibre(&mut self, at: Vec2, len: f32, w: f32, col: Vec3, rng: &mut Rng) {
        let dir = Vec2::from_angle(rng.range(0.0, 6.28)) * len / self.px;
        let side = dir.perp() * rng.normal() * 0.16;
        let steps = (dir.length() * 1.2) as i32 + 2;
        let wp = (w / self.px).max(0.6);
        // A stiff stalk spans bumps: it rests on the high points beneath it.
        let hs: Vec<f32> = (0..=steps).map(|i| { let t = i as f32 / steps as f32; let p = at + dir * (t - 0.5) + side * (4.0 * t * (1.0 - t)); self.h[self.id(p.x as i32, p.y as i32)] }).collect();
        let win = (steps / 5).max(1) as usize;
        for i in 0..=steps as usize {
            let t = i as f32 / steps as f32;
            let p = at + dir * (t - 0.5) + side * (4.0 * t * (1.0 - t));
            let (a, b) = (i.saturating_sub(win), (i + win).min(steps as usize));
            let s = &hs[a..=b];
            let base = lerp(s.iter().sum::<f32>() / s.len() as f32, s.iter().fold(f32::MIN, |a, b| a.max(*b)), 0.35);
            let k = wp.ceil() as i32 + 1;
            for y in -k..=k {
                for x in -k..=k {
                    let d = Vec2::new(x as f32 + 0.5 - p.x.fract(), y as f32 + 0.5 - p.y.fract()).length() / wp;
                    if d < 1.0 {
                        let o = self.id(p.x as i32 + x, p.y as i32 + y);
                        let v = base + w * (1.0 - d * d).sqrt();
                        if v > self.h[o] {
                            self.h[o] = v;
                            self.c[o] = self.c[o].lerp(col * lerp(1.05, 0.7, d), smoothstep(1.0, 0.6, d));
                            self.r[o] = 0.75;
                        }
                    }
                }
            }
        }
    }
}

pub fn generate_ground(p: &GroundParams) -> Ground {
    let t0 = Clock::start();
    let n = p.texture_size.clamp(256, 4096) as usize;
    let px = p.size / n as f32;
    let mut rng = Rng::new(p.seed as u64 ^ 0x9d);
    let dry = 1.0 - 0.5 * p.wet;
    let soil = hex(0x857150).lerp(hex(0x3e3020), p.organic).lerp(hex(0xb79c70), p.sand).lerp(hex(0xa39d93), p.ash) * dry;
    let base: Vec<(f32, Vec3)> = (0..n * n)
        .into_par_iter()
        .map(|i| {
            let uv = Vec2::new((i % n) as f32, (i / n) as f32) / n as f32;
            let big = tile_fbm(uv, 2, 4, 0.5, p.seed ^ 501);
            let fine = tile_fbm(uv, 96, 4, 0.62, p.seed ^ 502);
            let tone = tile_fbm(uv, 5, 5, 0.6, p.seed ^ 503);
            let grit = unit(hash_u32(i as u32 ^ p.seed)) - 0.5;
            let grain = unit(hash_u32(i as u32 ^ 0x51ed ^ p.seed));
            let mut c = soil * (1.0 + 0.22 * tone + 0.14 * fine + 0.30 * grit);
            // Sand is a mix: clear quartz, white feldspar, dark ore.
            if p.sand > 0.0 {
                let m = if grain < 0.10 { hex(0x4a4037) } else if grain < 0.32 { hex(0xd8cdb8) } else { c * (0.8 + 0.5 * grain) };
                c = c.lerp(m, 0.6 * p.sand);
            }
            (0.045 * p.bumps * big + 0.0016 * fine + lerp(0.0004, 0.0009, p.sand) * grit, c)
        })
        .collect();
    let mut bed = Bed { n, px, h: base.iter().map(|b| b.0).collect(), c: base.iter().map(|b| b.1).collect(), r: vec![0.96; n * n] };
    drop(base);
    let area = p.size * p.size;
    // Crumb sizes follow a power law, as in tilled soil: many fine, few coarse. Coarse ones land first.
    let crumbs = (110_000.0 * p.crumbs * area) as usize;
    let mut lumps: Vec<(f32, u8)> = (0..crumbs).map(|_| ((0.0009 * rng.f().max(0.0004).powf(-0.40)).min(0.013) * lerp(0.7, 1.5, p.clods), 0)).collect();
    lumps.extend((0..(150.0 * p.stones * area) as usize).map(|_| ((0.0034 * rng.f().max(0.002).powf(-0.42)).min(0.032), 1)));
    lumps.extend((0..(18.0 * p.clods * area) as usize).map(|_| (rng.range(0.010, 0.026), 0)));
    lumps.sort_by(|a, b| b.0.total_cmp(&a.0));
    let stone = stone_colors(p.stone_kind);
    for (r, kind) in lumps {
        let at = Vec2::new(rng.f(), rng.f()) * n as f32;
        if kind == 1 {
            let col = hex(stone[rng.int(4)]) * rng.range(0.72, 1.1) * dry;
            let (flat, sink) = (rng.range(0.45, 0.8), rng.range(0.15, 0.6));
            bed.lump(at, r, flat, sink, col.lerp(soil, 0.18), 0.78, true, &mut rng);
        } else {
            let col = soil * rng.range(0.60, 1.40);
            let (flat, sink) = (rng.range(0.65, 0.95), rng.range(0.10, 0.42));
            bed.lump(at, r, flat, sink, col, 0.97, false, &mut rng);
        }
    }
    for _ in 0..(3400.0 * p.fibres * area) as usize {
        let at = Vec2::new(rng.f(), rng.f()) * n as f32;
        let age = rng.f();
        let col = hex(0xb8a47c).lerp(hex(0x5c4936), age * age.sqrt()) * rng.range(0.7, 1.1) * dry;
        let (len, w) = (rng.log_normal(0.022, 0.6), rng.range(0.0004, 0.0013));
        bed.fibre(at, len, w, col, &mut rng);
    }
    // Mesh heights are cell averages. The normal map holds what is left.
    let c = p.mesh_cells.clamp(8, 512) as usize;
    let sample = |x: f32, y: f32| -> f32 {
        let r = (n / c / 2).max(1) as i32;
        let (i, j) = ((x * n as f32) as i32, (y * n as f32) as i32);
        let mut s = 0.0;
        for b in -r..=r {
            for a in -r..=r {
                s += bed.h[bed.id(i + a, j + b)];
            }
        }
        s / ((2 * r + 1) * (2 * r + 1)) as f32
    };
    let heights: Vec<f32> = (0..(c + 1) * (c + 1)).into_par_iter().map(|i| sample((i % (c + 1)) as f32 / c as f32, (i / (c + 1)) as f32 / c as f32)).collect();
    let g = |i: i32, j: i32| heights[(j.rem_euclid(c as i32) as usize) * (c + 1) + i.rem_euclid(c as i32) as usize];
    let grid = |skip: usize| {
        let mut m = MeshData::default();
        let (w, k) = ((c / skip) as i32, skip as i32);
        let e = p.size / w as f32;
        for j in 0..=w {
            for i in 0..=w {
                // Always ends exactly on the tile's edge, so neighbours meet.
                let (a, b) = (i * c as i32 / w, j * c as i32 / w);
                let nn = Vec3::new(g(a - k, b) - g(a + k, b), 2.0 * e, g(a, b - k) - g(a, b + k)).normalize();
                let t = (Vec3::X - nn * nn.x).normalize();
                let uv = Vec2::new(a as f32, b as f32) / c as f32;
                m.push(Vec3::new((uv.x - 0.5) * p.size, g(a, b), (uv.y - 0.5) * p.size), nn, uv, Vec4::new(t.x, t.y, t.z, -1.0), Vec2::new(0.0, 1.0));
            }
        }
        for j in 0..w as u32 {
            for i in 0..w as u32 {
                let a = j * (w as u32 + 1) + i;
                let b = a + w as u32 + 1;
                m.idx.extend([a, b, b + 1, a, b + 1, a + 1]);
            }
        }
        m
    };
    let (mesh, mesh_far) = (grid(1), grid((c / 22).max(1)));
    let smooth = |x: usize, y: usize| {
        let (fx, fy) = (x as f32 / n as f32 * c as f32, y as f32 / n as f32 * c as f32);
        let (i, j) = (fx as i32, fy as i32);
        lerp(lerp(g(i, j), g(i + 1, j), fx.fract()), lerp(g(i, j + 1), g(i + 1, j + 1), fx.fract()), fy.fract())
    };
    let rest: Vec<f32> = (0..n * n).into_par_iter().map(|o| bed.h[o] - smooth(o % n, o / n)).collect();
    let wrap = |x: i32, y: i32| (y.rem_euclid(n as i32) * n as i32 + x.rem_euclid(n as i32)) as usize;
    let px_out: Vec<([u8; 4], [u8; 4], [u8; 4])> = (0..n * n)
        .into_par_iter()
        .map(|o| {
            let (x, y) = ((o % n) as i32, (o / n) as i32);
            let d = |a: i32, b: i32| rest[wrap(x + a, y + b)];
            // A grain's edge is a cliff between two pixels. Real grains are round there, so ease the slope off.
            let slope = Vec2::new(d(1, 0) - d(-1, 0) + 0.5 * (d(1, 1) - d(-1, 1) + d(1, -1) - d(-1, -1)), d(0, 1) - d(0, -1) + 0.5 * (d(1, 1) - d(1, -1) + d(-1, 1) - d(-1, -1))) / (4.0 * px);
            let slope = slope / (1.0 + slope.length() * 0.75);
            let nn = Vec3::new(-slope.x, -slope.y, 1.0).normalize() * 0.5 + 0.5;
            // Sky a grain can see past its neighbours. Ambient light only.
            let mut hide = 0.0;
            for (k, w) in [(2, 0.5), (5, 0.9), (12, 0.8)] {
                for (a, b) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)] {
                    let q = (bed.h[wrap(x + a * k, y + b * k)] - bed.h[o]) / (k as f32 * px);
                    hide += w * q.clamp(0.0, 1.5) / 8.0;
                }
            }
            let damp = p.wet * smoothstep(0.001, -0.006, rest[o]);
            let c = bed.c[o].clamp(Vec3::splat(0.004), Vec3::splat(0.8)) * (1.0 - 0.45 * damp);
            (
                [to_srgb8(c.x), to_srgb8(c.y), to_srgb8(c.z), 255],
                [to_u8(nn.x), to_u8(nn.y), to_u8(nn.z), 255],
                [to_u8((-hide * 1.1f32).exp()), to_u8(lerp(bed.r[o], 0.35, damp * 0.8)), 0, 255],
            )
        })
        .collect();
    let s = n as u32;
    let tex = PbrTextures {
        albedo: Tex::new(s, s, TexKind::Color, px_out.iter().flat_map(|p| p.0).collect()),
        normal: Tex::new(s, s, TexKind::Normal, px_out.iter().flat_map(|p| p.1).collect()),
        orm: Tex::new(s, s, TexKind::Linear, px_out.iter().flat_map(|p| p.2).collect()),
    };
    Ground { params: p.clone(), mesh, mesh_far, tex, heights, ms: t0.ms() }
}

pub fn stone_colors(k: RockKind) -> [u32; 4] {
    match k {
        RockKind::Granite => [0x9c958b, 0xb0a79a, 0x7a746d, 0x8f7c6c],
        RockKind::Sandstone => [0xa98760, 0x99663f, 0xbfa67f, 0x84583a],
        RockKind::Limestone => [0xb0aa9d, 0xc3beb2, 0x968f82, 0xa39a86],
        RockKind::Basalt => [0x54514d, 0x3f3d3b, 0x6b655e, 0x5e4f43],
        RockKind::Slate => [0x646a6e, 0x4c5154, 0x7c8083, 0x71655a],
        RockKind::Quartzite => [0xbab3a8, 0xa39a90, 0xb39c88, 0xd0cac1],
    }
}
