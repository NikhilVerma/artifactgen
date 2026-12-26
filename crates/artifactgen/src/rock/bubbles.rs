//! Gas bubbles in lava. Each one is placed once and knows its mouth, belly and depth, so thousands cost little to look up.
use super::RockParams;
use super::field::EXT;
use crate::mesh::MeshData;
use crate::util::*;
use glam::Vec3;

#[derive(Clone)]
struct Bubble {
    /// Middle of the mouth, on the skin.
    c: Vec3,
    up: Vec3,
    /// Radius of the mouth, radius of the belly, and how far the belly's middle lies below the skin.
    a: f32,
    r: f32,
    deep: f32,
    seed: u32,
}
#[derive(Clone)]
pub struct Bubbles {
    list: Vec<Bubble>,
    /// Bubble ids sorted by cell; `first[i]..first[i + 1]` belongs to cell i.
    ids: Vec<u32>,
    first: Vec<u32>,
    n: usize,
    flow: Vec3,
}
/// Bubbles that fill the whole rock, for faces that run through it. Round gas pockets of every size in jittered lattices:
/// nothing is stored, and any cut slices them where they are. Returns the same pair as `Bubbles::carve`.
pub fn pores(k: &RockParams, p: Vec3, skin: f32, least: f32, mm: f32, flow: Vec3) -> (f32, f32) {
    let (mut d, mut inside) = (skin, 0f32);
    let zone = (0.5 + 0.85 * noise(p * 1.7, k.seed ^ 56) + 0.40 * noise(p * 5.0, k.seed ^ 57)).clamp(0.0, 1.0);
    let share = k.pitting.min(1.2) * lerp(0.30, 1.15, zone);
    // Gas pockets were drawn out while the lava still crept.
    let q0 = p - flow * p.dot(flow) * 0.22;
    for (i, (r, full)) in [(9.0f32, 0.26f32), (5.2, 0.42), (3.0, 0.55), (1.75, 0.62), (1.0, 0.62), (0.6, 0.55)].iter().enumerate() {
        let r = r * mm;
        if r < least || -skin > r * 2.0 {
            continue;
        }
        let g = r * 2.05;
        // Each size has its own turned lattice, so no rows line up.
        let a = i as f32 * 1.13 + 0.4;
        let (s, c) = a.sin_cos();
        let q = Vec3::new(q0.x * c - q0.z * s, q0.y, q0.x * s + q0.z * c);
        let q = Vec3::new(q.x, q.y * c - q.z * s, q.y * s + q.z * c) / g;
        let b = (q - 0.5).floor();
        for j in 0..8 {
            let cell = b + Vec3::new((j & 1) as f32, (j >> 1 & 1) as f32, (j >> 2) as f32);
            let h = hash3(cell.x as i32, cell.y as i32, cell.z as i32, k.seed ^ (571 + i as u32));
            if unit(h) > full * share {
                continue;
            }
            let at = cell + Vec3::new(unit(hash_u32(h ^ 1)), unit(hash_u32(h ^ 2)), unit(hash_u32(h ^ 3)));
            let big = r * lerp(0.58, 1.0, unit(hash_u32(h ^ 4)));
            let v = (q - at) * g;
            if v.length_squared() > big * big * 1.5 {
                continue;
            }
            let far = v.length() * (1.0 + 0.13 * noise(v * (1.2 / big) + Vec3::splat(unit(h) * 90.0), h));
            let cut = big - far;
            d = smax(d, cut, big * 0.06);
            if cut > 0.0 {
                inside = inside.max(-skin / big);
            }
        }
    }
    (d, inside)
}
impl Bubbles {
    /// `skin` is the rock without bubbles. The bubbles do not depend on mesh or texture size, only on the rock.
    pub fn fill(p: &RockParams, skin: &MeshData, scale: f32, flow: Vec3) -> Bubbles {
        let mm = 0.001 / scale;
        let mut rng = Rng::new(p.seed as u64 ^ 0xb0b);
        let tri = |t: usize| [0, 1, 2].map(|k| skin.idx[t * 3 + k] as usize);
        let mut sum = 0f64;
        let areas: Vec<f64> = (0..skin.idx.len() / 3)
            .map(|t| {
                let [a, b, c] = tri(t);
                sum += 0.5 * (skin.pos[b] - skin.pos[a]).cross(skin.pos[c] - skin.pos[a]).length() as f64;
                sum
            })
            .collect();
        let lo = 0.8 * mm;
        let n = ((2.0 * EXT / (9.0 * mm)) as usize).clamp(16, 150);
        let cell = 2.0 * EXT / n as f32;
        let key = |q: Vec3| ((q + EXT) / cell).clamp(Vec3::ZERO, Vec3::splat(n as f32 - 1.0)).as_ivec3();
        let mut grid: Vec<Vec<u32>> = vec![vec![]; n * n * n];
        let mut list: Vec<Bubble> = vec![];
        // Keep adding until bubbles take up their share of the skin. Many are small, few are large.
        let (mut open, goal) = (0f64, sum * 0.62 * p.pitting.min(1.2) as f64);
        let mut tries = 0;
        while open < goal && tries < 1_500_000 {
            tries += 1;
            let spot = rng.f() as f64 * sum;
            let t = areas.partition_point(|a| *a < spot).min(areas.len() - 1);
            let [i, j, k] = tri(t);
            let (mut u, mut v) = (rng.f(), rng.f());
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let c = skin.pos[i] + (skin.pos[j] - skin.pos[i]) * u + (skin.pos[k] - skin.pos[i]) * v;
            let up = (skin.nrm[i] * (1.0 - u - v) + skin.nrm[j] * u + skin.nrm[k] * v).normalize_or(Vec3::Y);
            // Gas gathered in some places and left others dense.
            let zone = 0.5 + 0.85 * noise(c * 1.7, p.seed ^ 56) + 0.40 * noise(c * 5.0, p.seed ^ 57);
            let a = lo * rng.f().max(1e-5).powf(-0.43) * lerp(0.85, 1.25, zone.clamp(0.0, 1.0));
            // The rare giants burst before the lava set.
            if a > 11.0 * mm {
                continue;
            }
            let near = {
                let (x, y) = (key(c - a - 4.0 * mm), key(c + a + 4.0 * mm));
                let mut hit = false;
                for z in x.z..=y.z {
                    for yy in x.y..=y.y {
                        for xx in x.x..=y.x {
                            hit |= grid[(z as usize * n + yy as usize) * n + xx as usize].iter().any(|i| list[*i as usize].c.distance(c) < 1.02 * (list[*i as usize].a + a));
                        }
                    }
                }
                hit
            };
            // Neighbours press flat against each other. Only a few burst into one.
            if near && !rng.chance(0.16) || !rng.chance(0.10 + 1.0 * zone.clamp(0.0, 1.0)) {
                continue;
            }
            let r = a * rng.range(1.02, 1.55);
            let deep = (r * r - a * a).sqrt() * if rng.chance(0.14) { -0.8 } else { 1.0 };
            let id = list.len() as u32;
            let end = c - up * (r + deep.max(0.0));
            let (x, y) = (key(c.min(end) - a * 1.6), key(c.max(end) + a * 1.6));
            for z in x.z..=y.z {
                for yy in x.y..=y.y {
                    for xx in x.x..=y.x {
                        grid[(z as usize * n + yy as usize) * n + xx as usize].push(id);
                    }
                }
            }
            open += (std::f32::consts::PI * a * a) as f64;
            list.push(Bubble { c, up, a, r, deep, seed: rng.u32() });
        }
        let mut first = Vec::with_capacity(grid.len() + 1);
        let mut ids = vec![];
        for g in &grid {
            first.push(ids.len() as u32);
            ids.extend(g);
        }
        first.push(ids.len() as u32);
        Bubbles { list, ids, first, n, flow }
    }
    /// Carves bubbles into `skin`, the distance to the rock without them. Also says how deep inside a hole this is,
    /// in mouth radii. Holes with a mouth below `least` are left out.
    pub fn carve(&self, p: Vec3, skin: f32, least: f32) -> (f32, f32) {
        let q = ((p + EXT) * (self.n as f32 / (2.0 * EXT))).clamp(Vec3::ZERO, Vec3::splat(self.n as f32 - 1.0));
        let o = (q.z as usize * self.n + q.y as usize) * self.n + q.x as usize;
        let (mut d, mut inside) = (skin, 0f32);
        for i in &self.ids[self.first[o] as usize..self.first[o + 1] as usize] {
            let b = &self.list[*i as usize];
            if b.a < least {
                continue;
            }
            let v = p - b.c;
            if v.length_squared() > (b.a * 1.45 + b.r + b.deep.max(0.0)).powi(2) {
                continue;
            }
            // The lava still moved, so mouths are drawn out along the flow, each a little differently.
            let mut flat = v - b.up * v.dot(b.up);
            flat -= self.flow * (flat.dot(self.flow) * lerp(0.0, 0.20, unit(b.seed)));
            let side = flat.length() * (1.0 + 0.24 * noise(p * (1.3 / b.a), b.seed) + 0.10 * noise(p * (3.4 / b.a), b.seed ^ 3));
            if side > b.a * 1.05 {
                continue;
            }
            let floor = b.deep + (b.r * b.r - side * side).max(0.0).sqrt();
            // The belly is wider than the mouth, so the wall drops straight in.
            let cut = ((b.a - side) * 2.6).min(skin + floor);
            d = smax(d, cut, b.a * 0.05);
            if side < b.a {
                inside = inside.max(-skin / b.a);
            }
        }
        (d, inside)
    }
}
