//! Bake each level of detail: mesh from the field, then every texel looked up on the true surface.
use super::lichen::{Growth, lichen};
use super::material::{Green, grain_height, shade};
use super::decimate::decimate;
use super::{RockError, RockField, RockParams, atlas, surface};
use crate::mesh::*;
use crate::moss::{Patch, REACH, dome};
use crate::util::*;
use glam::{Mat3, Vec2, Vec3};
use rayon::prelude::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct BakedLod {
    pub mesh: MeshData,
    pub tex: PbrTextures,
    /// Where a game can lay its own ground, half the size of the colour. Red: how readily soil or snow climbs from
    /// the foot (1 at the ground). Green: faces up. Blue: hollows and cracks. Alpha: moss.
    pub mask: Tex,
    /// Millimetres per texel.
    pub texel_mm: f32,
    /// Metres that the whole texture spans. Divide by `Detail::metres` to scale the UVs for a detail texture.
    pub uv_metres: f32,
}
#[derive(Clone)]
/// A finished rock. It stands on y = 0, in metres.
pub struct RockAsset {
    pub params: RockParams,
    pub lods: Vec<BakedLod>,
    /// Places with moss, for real moss tufts: position, normal, thickness in metres.
    pub moss_spots: Vec<(Vec3, Vec3, f32)>,
    /// How much each corner of the finest level lies on a face that a chop opened: 1 is fresh stone. Empty without chops.
    pub fresh: Vec<f32>,
    pub cracks: usize,
    /// The last small stretch that made the finest level fit its box. Near 1 on every side.
    pub stretch: Vec3,
    /// For a piece that came off: where its foot was on the whole rock. Zero otherwise.
    pub at: Vec3,
    pub sim_ms: f32,
    pub bake_ms: f32,
}

/// The last simulated rock. A rough preview and the final bake share it, so both show the same rock.
static LAST: Mutex<Option<(RockParams, Arc<RockField>)>> = Mutex::new(None);

/// Loose parts are counted at this mesh resolution, so every level agrees on which is which.
pub(super) const PART_RES: u32 = 110;

/// The simulated rock with its chops, and the frame it stands in: foot in field units, metres per field unit.
/// The frame comes from the whole rock, so pieces and rock share it.
pub(super) fn simulate_framed(p: &RockParams) -> Result<(RockField, Vec3, Vec3), RockError> {
    let mut f = simulate(p);
    let (foot, k) = match f.frame {
        Some(v) => v,
        None => {
            let (mut m, _) = surface::extract(&f, PART_RES);
            if m.idx.is_empty() {
                return Err(RockError::WornAway);
            }
            let v = stand(&mut m, p, f.scale);
            f.frame = Some((v.1, v.0 * f.scale));
            if let Some((k, kept)) = LAST.lock().unwrap().as_mut()
                && *k == key(p)
            {
                *kept = Arc::new(f.clone());
            }
            f.frame.unwrap()
        }
    };
    f.base = foot.y;
    f.chops = p.chops.iter().map(|c| super::chop::Cell::new(c, foot, k)).collect();
    Ok((f, foot, k))
}
fn key(p: &RockParams) -> RockParams {
    RockParams { mesh_resolution: 0, texture_size: 0, lods: 0, chops: vec![], part: 0, ..p.clone() }
}
fn simulate(p: &RockParams) -> RockField {
    // Mesh and texture size do not touch the simulation.
    let key = key(p);
    if let Some((k, f)) = LAST.lock().unwrap().as_ref()
        && *k == key
    {
        return (**f).clone();
    }
    let f = RockField::build(p);
    // Pebbles are small and many. They must not push out the big rock.
    if p.sim_resolution >= 96 {
        *LAST.lock().unwrap() = Some((key, Arc::new(f.clone())));
    }
    f
}

/// Makes the rock, or says why it cannot. It never returns an empty rock.
pub fn generate(p: &RockParams) -> Result<RockAsset, RockError> {
    generate_small(p, 64, &AtomicBool::new(false))
}
/// The same, but gives up with `RockError::Stopped` soon after `stop` turns true. For tools where the settings may change.
pub fn generate_unless(p: &RockParams, stop: &AtomicBool) -> Result<RockAsset, RockError> {
    generate_small(p, 64, stop)
}
/// `least` is the smallest texture side a far level may have.
pub(super) fn generate_small(p: &RockParams, least: u32, stop: &AtomicBool) -> Result<RockAsset, RockError> {
    p.check()?;
    let t = crate::util::Clock::start();
    let chopped = !p.chops.is_empty();
    let (mut f, frame) = if chopped { let (f, foot, k) = simulate_framed(p)?; (f, Some((foot, k))) } else { (simulate(p), None) };
    if p.kind == super::RockKind::Basalt && p.pitting > 0.0 && p.carve.is_none() {
        let chops = std::mem::take(&mut f.chops);
        let (skin, _) = surface::extract(&f, 110);
        f.chops = chops;
        f.bubbles = Some(super::bubbles::Bubbles::fill(p, &skin, f.scale, f.joints[0]));
    }
    let sim_ms = t.ms();
    let t = crate::util::Clock::start();
    let mut lods = vec![];
    let mut moss_spots = vec![];
    let mut fresh = vec![];
    let mut last: Option<MeshData> = None;
    let mut stretch = Vec3::ONE;
    let mut at = Vec3::ZERO;
    // Find our part among the loose ones once, and remember how it looks.
    let known: (Vec<Vec3>, Vec<Vec3>);
    let mut which = surface::Which::Nth(0);
    let mut tex = p.texture_size;
    let mut grid = p.mesh_resolution;
    // The smallest grid that still shows our part.
    let mut fine = 20;
    if chopped {
        let whole = p.extent().max_element();
        let mut all = surface::pieces(&f, PART_RES);
        if p.part as usize >= all.len() {
            return Err(RockError::WornAway);
        }
        let part = all.swap_remove(p.part as usize);
        let others: Vec<Vec3> = all.iter().flat_map(|m| m.pos.iter().copied()).collect();
        f.part_from(&part.pos, &others);
        let (lo, hi) = part.bounds();
        let mid = part.pos.iter().sum::<Vec3>() / part.pos.len() as f32;
        let mid = *part.pos.iter().min_by(|a, b| a.distance_squared(mid).total_cmp(&b.distance_squared(mid))).unwrap();
        known = (part.pos, others);
        which = surface::Which::Known(surface::Known { mid, ours: &known.0, others: &known.1 });
        // A crumb needs a finer grid than the rock, and its far levels come from the near one.
        let wide = (hi - lo).max_element().max(1e-3);
        fine = (24.0 / wide) as u32;
        grid = grid.max(fine.min(420));
        // A small piece needs a small texture for the same detail.
        let share = ((hi - lo) * frame.unwrap().1).length() / whole / 1.5;
        while tex > 256 && share * p.texture_size as f32 * 1.35 < tex as f32 * 0.5 {
            tex /= 2;
        }
    }
    for l in 0..p.lods.clamp(1, 6) {
        let res = grid >> l;
        // Near levels come from the rock itself. Far ones join corners of the level before, which keeps thin parts.
        let mut mesh = match &last {
            Some(m) if l >= 4 || res < fine => {
                if m.tris() < 360 {
                    break;
                }
                let goal = [m.tris() / 4, 1500, 300][if l >= 5 { 2 } else { (l >= 4) as usize }].min(m.tris() / 4).max(200);
                let (mut pos, mut idx) = decimate(&m.pos, &m.idx, goal);
                // Joining corners never closes a tunnel. A rock full of cracks starts again from a surface too coarse to show them.
                for res in [20, 14, 10] {
                    if idx.len() / 3 <= goal * 5 / 4 || res < fine && chopped {
                        break;
                    }
                    let c = surface::extract_part(&f, res, which).0;
                    let (p2, i2) = decimate(&c.pos, &c.idx, goal);
                    if !i2.is_empty() && i2.len() < idx.len() {
                        (pos, idx) = (p2, i2);
                    }
                }
                smooth_shaded(pos, idx)
            }
            _ => surface::extract_part(&f, res.max(20), which).0,
        };
        // This grid misses our part. The grid that found it shows it, and a level before can stand in for a coarser one.
        if mesh.idx.is_empty() && chopped {
            match stand_in(&f, last.as_ref(), which) {
                Some(m) => mesh = m,
                None => break,
            }
        }
        if mesh.idx.is_empty() {
            return Err(RockError::WornAway);
        }
        last = Some(mesh.clone());
        let l0 = l == 0;
        if l == 0 && !chopped {
            f.base = mesh.bounds().0.y;
        }
        let size = (tex >> l).clamp(least, 8192);
        if atlas::unwrap_steep(&mut mesh, size) <= 0.0 {
            return Err(RockError::NoRoom(size));
        }
        if l0 && chopped {
            fresh = mesh.pos.par_iter().map(|p| f.fresh(*p).0).collect();
        }
        let far = l >= 4;
        let (tex, mask) = bake(&f, &mesh, size, far, stop);
        if stop.load(Ordering::Relaxed) {
            return Err(RockError::Stopped);
        }
        if l == 0 && p.moss > 0.0 {
            let mut rng = Rng::new(p.seed as u64 ^ 0x3055);
            for _ in 0..40_000 {
                let i = rng.int(mesh.pos.len());
                let m = f.moss(mesh.pos[i]);
                if m > 0.25 {
                    moss_spots.push((i, m * 0.01));
                }
            }
        }
        if let Some((foot, k)) = frame {
            // A part keeps the size and place it had in the rock.
            let (lo, hi) = mesh.bounds();
            let own = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
            // The rock itself stays where it stands. Only what came off gets a foot of its own.
            if l == 0 && p.loose() {
                at = (own - foot) * k;
            }
            let own = at / k + foot;
            place(&mut mesh, own, k);
        } else {
            let (k, _) = stand(&mut mesh, p, f.scale);
            if l == 0 {
                stretch = k;
            }
        }
        // Measured last: filling the box stretched the mesh a little.
        let uv_metres = metres_per_uv(&mesh);
        lods.push(BakedLod { mesh, tex, mask, texel_mm: uv_metres / size as f32 * 1e3, uv_metres });
    }
    let near = &lods[0].mesh;
    let moss_spots = moss_spots.into_iter().map(|(i, m): (usize, f32)| (near.pos[i], near.nrm[i], m)).collect();
    Ok(RockAsset { params: p.clone(), lods, moss_spots, fresh, cracks: f.cracks.len(), stretch, at, sim_ms, bake_ms: t.ms() })
}

impl RockAsset {
    /// Packs all textures for the GPU: a quarter of the memory. Do it last; GLB export needs plain textures.
    pub fn compress(&mut self) {
        for l in &mut self.lods {
            l.tex.compress();
            l.mask.compress(TexFormat::Bc7);
        }
    }
    /// Convex shapes for physics: up to `most` hulls with up to `points` corners each. (1, 32) suits a rock that rolls.
    pub fn colliders(&self, most: usize, points: usize) -> Vec<super::hull::Hull> {
        let m = self.lods.iter().map(|l| &l.mesh).find(|m| m.tris() < 12_000).unwrap_or(&self.lods[self.lods.len() - 1].mesh);
        super::hull::colliders(m, most, points)
    }
    /// Puts the moss of `mask` into the unused metal channel (blue) of `orm`, so a game binds one texture less. Its shader must
    /// then read metal as zero. Call it before `compress`.
    pub fn pack_moss(&mut self) {
        self.lods.iter_mut().for_each(|l| moss_into(&mut l.tex.orm, &l.mask));
    }
    /// How far each level strays from the outline it was carved to: the furthest corner outside and inside, in metres.
    /// Empty without an outline.
    pub fn stray(&self) -> Vec<(f32, f32)> {
        let Some(c) = &self.params.carve else { return vec![] };
        let s = self.params.size * 0.5;
        let half = self.params.extent() * 0.5;
        let g = super::outline::Guide::new(&super::Carve { soften: 0.0, ..c.clone() }, half / s, s);
        self.lods.iter().map(|l| l.mesh.pos.par_iter().map(|p| g.d((*p - Vec3::Y * half.y) / s) * s).fold(|| (0f32, 0f32), |a, d| (a.0.max(d), a.1.max(-d))).reduce(|| (0.0, 0.0), |a, b| (a.0.max(b.0), a.1.max(b.1)))).collect()
    }
    /// How far to lower the rock so that uneven ground hides its flat underside. `ground` gives the height at x, z,
    /// seen from the rock's middle. Never more than a third of the rock's height.
    pub fn sink(&self, ground: impl Fn(f32, f32) -> f32) -> f32 {
        let m = &self.lods[self.lods.len() - 1].mesh;
        let top = m.bounds().1.y;
        m.pos.iter().filter(|p| p.y < top * 0.15).map(|p| p.y - ground(p.x, p.z)).fold(0.0, f32::max).min(top / 3.0)
    }
    /// Spots spread evenly over the old skin, for things that grow on it: place and outward direction, in metres.
    /// Faces that a blow or a saw opened stay bare. `each` is the area one spot stands for, in square metres.
    pub fn spots(&self, each: f32, seed: u32) -> Vec<(Vec3, Vec3)> {
        let m = &self.lods[0].mesh;
        let mut rng = Rng::new(seed as u64 ^ 0x5907);
        let mut out = vec![];
        for t in m.idx.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
            if self.fresh.get(a).is_some_and(|f| *f > 0.3) {
                continue;
            }
            let area = (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).length() * 0.5;
            let n = area / each + rng.f();
            for _ in 0..n as usize {
                let (mut u, mut v) = (rng.f(), rng.f());
                if u + v > 1.0 {
                    (u, v) = (1.0 - u, 1.0 - v);
                }
                out.push((m.pos[a] + (m.pos[b] - m.pos[a]) * u + (m.pos[c] - m.pos[a]) * v, (m.nrm[a] * (1.0 - u - v) + m.nrm[b] * u + m.nrm[c] * v).normalize_or(Vec3::Y)));
            }
        }
        out
    }
    pub fn texture_bytes(&self) -> usize {
        self.lods.iter().map(|l| [&l.tex.albedo, &l.tex.normal, &l.tex.orm, &l.mask].iter().map(|t| t.bytes()).sum::<usize>()).sum()
    }
}

pub(super) fn moss_into(orm: &mut Tex, mask: &Tex) {
    if orm.format != TexFormat::Rgba8 || mask.format != TexFormat::Rgba8 {
        return;
    }
    let (n, m) = (orm.size as usize, mask.size as usize);
    let (to, from) = (&mut orm.mips[0], &mask.mips[0]);
    for (i, t) in to.chunks_exact_mut(4).enumerate() {
        t[2] = from[((i / n * m / n) * m + i % n * m / n) * 4 + 3];
    }
    *orm = Tex::new(orm.size, orm.size, TexKind::Linear, std::mem::take(&mut orm.mips[0]));
}
/// From field units to metres, standing on y = 0 in the middle of x and z. The last small stretch makes the box exact.
fn stand(m: &mut MeshData, p: &RockParams, scale: f32) -> (Vec3, Vec3) {
    let (lo, hi) = m.bounds();
    let side = (hi - lo).max(Vec3::splat(1e-5));
    let k = if p.upright { p.extent() / side } else { Vec3::splat(if side.max_element() > 0.0 { p.size / side.max_element() } else { scale }) };
    let foot = Vec3::new((lo.x + hi.x) * 0.5, lo.y, (lo.z + hi.z) * 0.5);
    place(m, foot, k);
    (k / scale, foot)
}
fn place(m: &mut MeshData, foot: Vec3, k: Vec3) {
    m.pos.iter_mut().for_each(|q| *q = (*q - foot) * k);
    m.nrm.iter_mut().for_each(|n| *n = (*n / k).normalize());
    for (t, n) in m.tan.iter_mut().zip(&m.nrm) {
        let v = t.truncate() * k;
        *t = (v - *n * v.dot(*n)).normalize_or(basis(*n).0).extend(t.w);
    }
}
/// How many metres one whole picture would cover, over all of the mesh.
fn metres_per_uv(m: &MeshData) -> f32 {
    let (mut real, mut flat) = (0f64, 0f64);
    for t in m.idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
        real += (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).length() as f64;
        flat += (m.uv[b] - m.uv[a]).perp_dot(m.uv[c] - m.uv[a]).abs() as f64;
    }
    (real / flat.max(1e-12)).sqrt() as f32
}
pub(crate) fn smooth_shaded(pos: Vec<Vec3>, idx: Vec<u32>) -> MeshData {
    let mut nrm = vec![Vec3::ZERO; pos.len()];
    for t in idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
        let n = (pos[b] - pos[a]).cross(pos[c] - pos[a]);
        [a, b, c].iter().for_each(|i| nrm[*i] += n);
    }
    nrm.iter_mut().for_each(|n| *n = n.normalize_or(Vec3::Y));
    MeshData { uv: vec![Vec2::ZERO; pos.len()], tan: vec![], aux: vec![], below: vec![], flutter: vec![], pos, nrm, idx }
}

/// Shape only, for pebbles, previews and colliders. Metres, standing on y = 0.
pub fn generate_mesh_only(p: &RockParams, res: u32) -> Result<MeshData, RockError> {
    p.check()?;
    let f = RockField::build(p);
    let (mut m, _) = surface::extract(&f, res);
    if m.idx.is_empty() {
        return Err(RockError::WornAway);
    }
    stand(&mut m, p, f.scale);
    Ok(m)
}

struct Texel {
    albedo: Vec3,
    normal: Vec3,
    ao: f32,
    rough: f32,
    mask: [f32; 4],
}

fn bake(f: &RockField, m: &MeshData, size: u32, far: bool, stop: &AtomicBool) -> (PbrTextures, Tex) {
    bake_under(f, m, size, far, stop, &|p, n| f.sky(p, n))
}
/// `sky`: how much of it a place sees that faces this way.
fn bake_under(f: &RockField, m: &MeshData, size: u32, far: bool, stop: &AtomicBool, sky: &(dyn Fn(Vec3, Vec3) -> f32 + Sync)) -> (PbrTextures, Tex) {
    let s = size as usize;
    // Which triangle covers each texel.
    let mut owner = vec![u32::MAX; s * s];
    let (mut a3, mut a2) = (0f64, 0f64);
    for (t, v) in m.idx.chunks_exact(3).enumerate() {
        let q = [m.uv[v[0] as usize] * size as f32, m.uv[v[1] as usize] * size as f32, m.uv[v[2] as usize] * size as f32];
        let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
        a2 += area.abs() as f64;
        a3 += (m.pos[v[1] as usize] - m.pos[v[0] as usize]).cross(m.pos[v[2] as usize] - m.pos[v[0] as usize]).length() as f64;
        if area.abs() < 1e-9 {
            continue;
        }
        let lo = q[0].min(q[1]).min(q[2]).floor().max(Vec2::ZERO);
        let hi = q[0].max(q[1]).max(q[2]).ceil().min(Vec2::splat(size as f32 - 1.0));
        for y in lo.y as usize..=hi.y as usize {
            for x in lo.x as usize..=hi.x as usize {
                let c = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let w0 = (q[1] - c).perp_dot(q[2] - c) / area;
                let w1 = (q[2] - c).perp_dot(q[0] - c) / area;
                let lim = -0.02;
                if w0 >= lim && w1 >= lim && 1.0 - w0 - w1 >= lim {
                    owner[y * s + x] = t as u32;
                }
            }
        }
    }
    let texel = (a3 / a2.max(1e-9)).sqrt() as f32;
    let e = texel * 0.75;
    // Broad quantities change slowly, so the mesh vertices carry them.
    let broad: Vec<(Vec3, f32)> = m.pos.par_iter().map(|p| { let b = f.coarse_normal(*p); (b, sky(*p + b * 0.004, b)) }).collect();
    let grown = Growth::new(f, texel);
    // Moss counts in metres.
    let fine = texel * f.scale;
    let bed = crate::skin::Space::solid(f.p.seed, fine);
    let mut out: Vec<Option<Texel>> = Vec::with_capacity(s * s);
    owner
        .par_iter()
        .enumerate()
        .map(|(o, t)| {
            if *t == u32::MAX || stop.load(Ordering::Relaxed) {
                return None;
            }
            let v = &m.idx[*t as usize * 3..][..3];
            let c = Vec2::new((o % s) as f32 + 0.5, (o / s) as f32 + 0.5) / size as f32;
            let q = [m.uv[v[0] as usize], m.uv[v[1] as usize], m.uv[v[2] as usize]];
            let area = (q[1] - q[0]).perp_dot(q[2] - q[0]);
            let w = [(q[1] - c).perp_dot(q[2] - c) / area, (q[2] - c).perp_dot(q[0] - c) / area];
            let w = [w[0], w[1], 1.0 - w[0] - w[1]];
            let mix = |g: &dyn Fn(usize) -> Vec3| g(v[0] as usize) * w[0] + g(v[1] as usize) * w[1] + g(v[2] as usize) * w[2];
            let n = mix(&|i| m.nrm[i]);
            let tan = mix(&|i| m.tan[i].truncate());
            let sign = m.tan[v[0] as usize].w;
            let mut p = mix(&|i| m.pos[i]);
            let nn = n.normalize_or(Vec3::Y);
            // Walk to the detailed surface along the mesh normal.
            let (steps, reach) = if far { (5, 0.05) } else { (2, 0.02) };
            for _ in 0..steps {
                p -= nn * f.eval(p, texel).clamp(-reach, reach) * 0.9;
            }
            let g = f.gradient(p, e, texel).normalize_or(nn);
            // Grain is finer than the field, so tilt the normal by its slope.
            let (u, vv) = basis(g);
            let age = f.age(p);
            let big = mix(&|i| broad[i].0).normalize_or(nn);
            let much = f.moss(p);
            let green = (much > 0.0).then(|| {
                let m = Patch::new(&bed, p * f.scale, big, much, fine, REACH);
                let top = m.top(Vec2::ZERO);
                (m.cover(&bed, &top, fine), m, top)
            });
            let moss = green.as_ref().map_or(0.0, |g| g.0);
            let grows = |q: Vec3| lichen(f, &grown, q, big, texel, age.clamp(0.0, 1.0));
            let li = grows(p);
            let (mu, mv) = basis(big);
            // `top`: how high the tufts stand there, if that is known.
            let gh = |q: Vec3, li: &crate::rock::lichen::Lichen, top: Option<f32>| {
                let r = if moss < 1.0 { grain_height(f, q, texel, age, li) } else { 0.0 };
                match &green {
                    Some((_, m, _)) if moss > 0.0 => {
                        let by = (q - p) * f.scale;
                        let to = Vec2::new(by.dot(mu), by.dot(mv));
                        lerp(r, (top.unwrap_or_else(|| m.top(to).height) + m.shoots(&bed, to, fine) + dome(&bed, q * f.scale)) / f.scale, moss)
                    }
                    _ => r,
                }
            };
            let h0 = gh(p, &li, green.as_ref().map(|(_, _, top)| top.height));
            // Lobes and rims are relief too, so look again beside this spot.
            let near = |q: Vec3| gh(q, &grows(q), None);
            let (hu, hv) = ((near(p + u * texel) - h0) / texel, (near(p + vv * texel) - h0) / texel);
            let mut d = (g - u * hu.clamp(-1.4, 1.4) - vv * hv.clamp(-1.4, 1.4)).normalize();
            // Never let a texel point away from its triangle.
            if d.dot(nn) < 0.12 {
                d = (d + nn * (0.14 - d.dot(nn))).normalize();
            }
            let open = broad[v[0] as usize].1 * w[0] + broad[v[1] as usize].1 * w[1] + broad[v[2] as usize].1 * w[2];
            let pigment = green.as_ref().filter(|g| g.0 > 0.0).map_or(Vec3::ZERO, |(_, m, top)| m.pigment(&bed, top, fine));
            let sf = shade(f, p, d, big, texel, &li, Green { much, cover: moss, pigment });
            let frame = Mat3::from_cols(tan, n.cross(tan) * sign, n);
            let ts = (frame.inverse() * d).normalize_or(Vec3::Z);
            // How deep this texel sits below the smooth shape, plus what the whole rock blocks.
            let sunk = (f.eval(p + big * 0.018, texel) / 0.018).clamp(0.0, 1.0);
            let ao = open * lerp(0.35, 1.0, smoothstep(0.0, 0.8, sunk)) * (1.0 - 0.55 * li.cover * li.shut);
            let ao = match &green {
                Some((_, m, top)) if moss > 0.0 => ao * lerp(1.0, m.sky(&bed, top, fine), moss),
                _ => ao,
            };
            // Even a pit too small for the mesh can hide sky. Direct light belongs to the engine.
            let ao = if f.p.kind == super::RockKind::Basalt && f.p.pitting > 0.0 {
                ao * lerp(1.0, 0.08, smoothstep(0.10, 0.95, f.in_bubble(p, texel)))
            } else { ao };
            let hollow = (smoothstep(0.50, 0.36, f.air(p)) + 0.8 * (1.0 - smoothstep(0.1, 0.75, sunk)) + sf.dirt).min(1.0);
            let high = (p.y - f.base) / (f.p.extent().y / f.scale);
            let climb = 1.0 - high / 0.6 + 0.16 * fbm(p * 3.1, 4, 0.7, f.p.seed ^ 181) + 0.22 * hollow;
            Some(Texel { albedo: sf.albedo, normal: ts, ao, rough: sf.rough, mask: [climb, smoothstep(0.30, 0.90, d.y * 0.4 + big.y * 0.6), hollow, moss] })
        })
        .collect_into_vec(&mut out);
    let (mut al, mut no, mut or, mut ma) = (vec![0u8; s * s * 4], vec![0u8; s * s * 4], vec![0u8; s * s * 4], vec![0u8; s * s * 4]);
    let mut full = vec![false; s * s];
    for (o, t) in out.iter().enumerate() {
        if let Some(t) = t {
            let c = t.albedo;
            al[o * 4..][..4].copy_from_slice(&[to_srgb8(c.x), to_srgb8(c.y), to_srgb8(c.z), 255]);
            let n = t.normal * 0.5 + 0.5;
            no[o * 4..][..4].copy_from_slice(&[to_u8(n.x), to_u8(n.y), to_u8(n.z), 255]);
            or[o * 4..][..4].copy_from_slice(&[to_u8(t.ao), to_u8(t.rough), 0, 255]);
            ma[o * 4..][..4].copy_from_slice(&t.mask.map(to_u8));
            full[o] = true;
        }
    }
    drop(out);
    bleed(&mut [&mut al, &mut no, &mut or, &mut ma], &mut full, s);
    let mut mask = Tex::new(size, size, TexKind::Linear, ma);
    mask.mips.remove(0);
    (mask.size, mask.height) = (size / 2, size / 2);
    (PbrTextures { albedo: Tex::new(size, size, TexKind::Color, al), normal: Tex::new(size, size, TexKind::Normal, no), orm: Tex::new(size, size, TexKind::Linear, or) }, mask)
}

/// Fill empty texels from the nearest full one, so mips never pull in black.
pub(crate) fn bleed(maps: &mut [&mut Vec<u8>], full: &mut [bool], s: usize) {
    let mut near: Vec<u32> = (0..s * s).map(|o| if full[o] { o as u32 } else { u32::MAX }).collect();
    let mut step = s / 2;
    while step > 0 {
        let old = near.clone();
        near.par_iter_mut().enumerate().for_each(|(o, v)| {
            if full[o] {
                return;
            }
            let (x, y) = ((o % s) as i64, (o / s) as i64);
            let d = |q: u32| (q as i64 % s as i64 - x).pow(2) + (q as i64 / s as i64 - y).pow(2);
            let mut best = if *v == u32::MAX { i64::MAX } else { d(*v) };
            for (i, j) in [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (a, b) = (x + i * step as i64, y + j * step as i64);
                if a >= 0 && b >= 0 && a < s as i64 && b < s as i64 {
                    let q = old[(b as usize) * s + a as usize];
                    if q != u32::MAX && d(q) < best {
                        best = d(q);
                        *v = q;
                    }
                }
            }
        });
        step /= 2;
    }
    for m in maps {
        for o in 0..s * s {
            if !full[o] && near[o] != u32::MAX {
                let q = near[o] as usize * 4;
                m.copy_within(q..q + 4, o * 4);
            }
        }
    }
}

#[cfg(test)]
#[path = "moss_reference.rs"]
mod moss_reference;

/// The same rock under an open and under a shut sky: occlusion follows, and not one byte of colour does.
#[test]
fn rock_colour_knows_no_sky() {
    let p = RockParams { seed: 14, moss: 1.0, sim_resolution: 56, mesh_resolution: 72, texture_size: 256, ..super::presets().into_iter().find(|p| p.0 == "Mossy quartzite").unwrap().1 };
    let f = simulate(&p);
    let mut m = surface::extract(&f, 72).0;
    assert!(atlas::unwrap_steep(&mut m, 256) > 0.2);
    let under = |sky: f32| bake_under(&f, &m, 256, false, &AtomicBool::new(false), &|_, _| sky);
    let ((a, mask), (b, _)) = (under(1.0), under(0.3));
    assert!(a.albedo.mips == b.albedo.mips, "the sky is in the colour");
    let red = |t: &Tex| t.mips[0].iter().step_by(4).map(|v| *v as u64).sum::<u64>();
    assert!(red(&b.orm) * 2 < red(&a.orm), "the sky is not in the occlusion");
    assert!(mask.mips[0].chunks_exact(4).filter(|m| m[3] > 200).count() > 1000, "too little moss to say anything");
}
/// Under moss the slope of the relief changes nothing but the normal.
#[test]
fn rock_moss_colour_knows_no_relief() {
    let p = RockParams { moss: 1.0, sim_resolution: 40, ..Default::default() };
    let f = simulate(&p);
    let li = crate::rock::lichen::Lichen { cover: 0.0, color: Vec3::ZERO, tall: 0.0, shut: 0.0 };
    for i in 0..200 {
        let q = Vec3::new((i % 20) as f32 * 0.03 - 0.3, 0.4, (i / 20) as f32 * 0.06 - 0.3);
        let at = |n: Vec3| shade(&f, q, n, Vec3::Y, 0.002, &li, Green { much: 1.0, cover: 1.0, pigment: Vec3::new(0.05, 0.09, 0.03) }).albedo;
        assert_eq!(at(Vec3::Y), at(Vec3::new(0.7, 0.2, -0.4).normalize()));
    }
}
/// A game lays grain on a rock by `uv_metres`, and clamps the pictures at their edge.
#[cfg(test)]
fn uvs_are_true(m: &MeshData, uv_metres: f32, side: f32, what: &str) {
    let (mut real, mut flat) = (0f64, 0f64);
    for t in m.idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
        real += (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).length() as f64;
        flat += (m.uv[b] - m.uv[a]).perp_dot(m.uv[c] - m.uv[a]).abs() as f64;
    }
    assert!(flat * 0.5 > 0.05 * (side * side) as f64, "{what}: only {flat} of the texture is used");
    let is = (real / flat).sqrt() as f32;
    assert!((uv_metres / is - 1.0).abs() < 0.04, "{what}: uv_metres says {uv_metres}, the mesh {is}");
    assert!(m.uv.iter().all(|u| u.cmpge(Vec2::ZERO).all() && u.cmple(Vec2::ONE).all()), "{what}: UVs leave the picture");
}
#[test]
fn tiny_maps_keep_their_uvs() {
    let go = AtomicBool::new(false);
    for (name, p) in super::presets() {
        for (size, moss) in [(32, 0.0), (32, 1.0), (64, 0.0), (64, 1.0), (256, p.moss)] {
            let r = generate_small(&RockParams { moss, sim_resolution: 56, mesh_resolution: 72, texture_size: size, ..p.clone() }, 32, &go).unwrap();
            for (i, l) in r.lods.iter().enumerate() {
                uvs_are_true(&l.mesh, l.uv_metres, 1.0, &format!("{name}, {size} pixels, moss {moss}, level {i}"));
            }
        }
    }
}
#[test]
fn family_maps_keep_their_uvs() {
    let style = super::presets().into_iter().find(|p| p.0 == "Mossy quartzite").unwrap().1;
    let f = super::generate_family(&super::FamilyParams { style: RockParams { sim_resolution: 40, mesh_resolution: 48, ..style }, texture_size: 512, ..super::FamilyParams::new(super::RockKind::Quartzite, 3) }).unwrap();
    for (i, s) in f.stones.iter().enumerate() {
        for (l, (m, uv)) in s.lods.iter().zip(&s.uv_metres).enumerate() {
            // Each level fills only its own tile of the shared texture.
            let (lo, hi) = m.uv.iter().fold((Vec2::MAX, Vec2::MIN), |b, u| (b.0.min(*u), b.1.max(*u)));
            uvs_are_true(m, *uv, (hi - lo).max_element(), &format!("stone {i}, level {l}"));
        }
    }
}

/// For a level whose grid misses the part: the grid that found it, or the level before with fewer corners. None if that one is small enough
/// to be the last.
pub(super) fn stand_in(f: &RockField, last: Option<&MeshData>, which: surface::Which) -> Option<MeshData> {
    match last {
        None => Some(surface::extract_part(f, PART_RES, which).0),
        Some(m) if m.tris() < 360 => None,
        Some(m) => {
            let (pos, idx) = decimate(&m.pos, &m.idx, (m.tris() / 4).max(200));
            Some(smooth_shaded(pos, idx))
        }
    }
}
