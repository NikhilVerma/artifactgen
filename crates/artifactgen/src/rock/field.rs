//! The rock as a field: distance to the surface, negative inside. Built once, then sampled for the mesh and every texel.
use super::fracture::{Crack, Growth, Role, grow};
use super::bubbles::{Bubbles, pores};
use super::chop::Cell;
use super::outline::{Carve, Guide, How};
use super::solid::Solid;
use super::{RockKind, RockParams};
use crate::util::*;
use glam::Vec3;
use rayon::prelude::*;

/// The simulation box spans -EXT..EXT on each axis.
pub const EXT: f32 = 1.28;

#[derive(Clone)]
pub struct RockField {
    pub p: RockParams,
    pub n: usize,
    phi: Vec<f32>,
    /// The exact broken shape, and how much weather has taken off it.
    solid: Option<Solid>,
    pub bubbles: Option<Bubbles>,
    wear: Vec<f32>,
    /// Share of open air nearby: 0.5 on a flat face, higher on edges, lower in hollows.
    air: Vec<f32>,
    /// How long this spot has been exposed, 0 fresh .. 1 old.
    age: Vec<f32>,
    /// Moss thickness in field units, and rain gathered from above (0..1).
    moss: Vec<f32>,
    flow: Vec<f32>,
    pub cracks: Vec<Crack>,
    /// Cracks near each coarse bin.
    bins: Vec<Vec<u8>>,
    pub bed_normal: Vec3,
    /// The three joint directions, turned with the rock.
    pub joints: [Vec3; 3],
    /// Planes where corners snapped off: outward normal and distance. Kept exact, because a grid would blur their edges.
    cuts: Vec<(Vec3, f32)>,
    cut_soft: f32,
    pub scratch_dir: Vec3,
    pub scratch_side: Vec3,
    /// Real metres per field unit.
    pub scale: f32,
    pub hurst: f32,
    /// How deep cracks may go before they would cut a thin rock in two.
    core: f32,
    /// Lowest point after meshing, in field units.
    pub base: f32,
    pub chips: usize,
    /// Regions taken off after the weather was done with it.
    pub(super) chops: Vec<Cell>,
    /// Where our part all but touches another one: points on our skin and on theirs. See `apart`.
    pub(super) seam: (Vec<Vec3>, Vec<Vec3>),
    /// The outline a saw followed.
    guide: Option<Guide>,
    /// The outline the surface may not leave, and how far it may stray, in field units.
    limit: Option<(Guide, f32)>,
    /// Where the whole rock stands: its foot in field units, and metres per field unit on each side.
    pub(super) frame: Option<(Vec3, Vec3)>,
}
const B: usize = 20;
/// Parts closer than this may look joined on another grid. About three cells of the grid that tells parts apart.
const SEAM: f32 = 0.055;
/// Half the longest side of a finished rock, in field units.
const FULL: f32 = 1.1;
/// Sizes of cracks, channels and roughness are set against this, so a finer grid sharpens a rock and changes nothing else.
const REF: f32 = 2.0 * EXT / 111.0;

#[inline]
pub(crate) fn slices<T: Send>(v: &mut [T], n: usize) -> impl IndexedParallelIterator<Item = (usize, &mut [T])> {
    v.par_chunks_mut(n * n).enumerate()
}

fn blur(src: &[f32], n: usize, r: usize) -> Vec<f32> {
    // Two box passes per axis: close to a round bubble and independent of radius.
    let mut a = src.to_vec();
    let line = |buf: &mut [f32], tmp: &mut Vec<f32>| {
        let l = buf.len();
        for _ in 0..2 {
            tmp.clear();
            tmp.extend_from_slice(buf);
            let w = 1.0 / (2 * r + 1) as f32;
            let at = |i: isize| tmp[i.clamp(0, l as isize - 1) as usize];
            let mut s: f32 = (-(r as isize)..=r as isize).map(at).sum();
            for i in 0..l {
                buf[i] = s * w;
                s += at((i + r + 1) as isize) - at(i as isize - r as isize);
            }
        }
    };
    a.par_chunks_mut(n * n).for_each(|sl| {
        let (mut tmp, mut col) = (Vec::with_capacity(n), vec![0f32; n]);
        for row in sl.chunks_mut(n) {
            line(row, &mut tmp);
        }
        for x in 0..n {
            for y in 0..n {
                col[y] = sl[y * n + x];
            }
            line(&mut col, &mut tmp);
            for y in 0..n {
                sl[y * n + x] = col[y];
            }
        }
    });
    // z axis: transpose x<->z, run, transpose back.
    let mut b = vec![0f32; n * n * n];
    slices(&mut b, n).for_each(|(x, sl)| {
        let (mut tmp, mut col) = (Vec::with_capacity(n), vec![0f32; n]);
        for y in 0..n {
            for z in 0..n {
                col[z] = a[(z * n + y) * n + x];
            }
            line(&mut col, &mut tmp);
            sl[y * n..(y + 1) * n].copy_from_slice(&col);
        }
    });
    slices(&mut a, n).for_each(|(z, sl)| {
        for y in 0..n {
            for x in 0..n {
                sl[y * n + x] = b[(x * n + y) * n + z];
            }
        }
    });
    a
}

/// Fast sweeping: turn the field back into true distance. Keeps the cells next to the surface.
fn redistance(phi: &mut [f32], n: usize, h: f32) {
    let old = phi.to_vec();
    let id = |x: usize, y: usize, z: usize| (z * n + y) * n + x;
    let mut fixed = vec![false; phi.len()];
    for z in 0..n {
        for y in 0..n {
            for x in 0..n {
                let o = id(x, y, z);
                let c = old[o];
                let mut inv = 0.0;
                for (a, st) in [(x, 1), (y, n), (z, n * n)] {
                    let mut best = f32::MAX;
                    if a > 0 && (old[o - st] < 0.0) != (c < 0.0) {
                        best = best.min(c.abs() / (c - old[o - st]).abs().max(1e-9));
                    }
                    if a + 1 < n && (old[o + st] < 0.0) != (c < 0.0) {
                        best = best.min(c.abs() / (c - old[o + st]).abs().max(1e-9));
                    }
                    if best < f32::MAX {
                        inv += 1.0 / (best * h).max(1e-5).powi(2);
                    }
                }
                if inv > 0.0 {
                    phi[o] = 1.0 / inv.sqrt();
                    fixed[o] = true;
                } else {
                    phi[o] = 1e3;
                }
            }
        }
    }
    for s in 0..8 {
        let r = |rev: bool, i: usize| if rev { n - 1 - i } else { i };
        for k in 0..n {
            let z = r(s & 4 != 0, k);
            for j in 0..n {
                let y = r(s & 2 != 0, j);
                for i in 0..n {
                    let x = r(s & 1 != 0, i);
                    let o = id(x, y, z);
                    if fixed[o] {
                        continue;
                    }
                    let m = |a: usize, st: usize| {
                        let l = if a > 0 { phi[o - st] } else { 1e3 };
                        let g = if a + 1 < n { phi[o + st] } else { 1e3 };
                        l.min(g)
                    };
                    let mut q = [m(x, 1), m(y, n), m(z, n * n)];
                    q.sort_by(f32::total_cmp);
                    let mut d = q[0] + h;
                    if d > q[1] {
                        d = 0.5 * (q[0] + q[1] + (2.0 * h * h - (q[0] - q[1]).powi(2)).max(0.0).sqrt());
                        if d > q[2] {
                            let s = q[0] + q[1] + q[2];
                            d = (s + (s * s - 3.0 * (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] - h * h)).max(0.0).sqrt()) / 3.0;
                        }
                    }
                    if d < phi[o] {
                        phi[o] = d;
                    }
                }
            }
        }
    }
    for (a, b) in phi.iter_mut().zip(&old) {
        if *b < 0.0 {
            *a = -*a;
        }
    }
}

/// The box around the space between these planes.
fn around(hull: &[(Vec3, f32)]) -> (Vec3, Vec3) {
    (0..2000).map(|i| {
        let y = 1.0 - (i as f32 + 0.5) / 1000.0;
        let (a, q) = (i as f32 * 2.399_963, (1.0 - y * y).sqrt());
        let d = Vec3::new(q * a.cos(), y, q * a.sin());
        d * hull.iter().filter(|h| h.0.dot(d) > 1e-4).map(|h| h.1 / h.0.dot(d)).fold(2.0, f32::min)
    }).fold((Vec3::MAX, Vec3::MIN), |(a, b), p| (a.min(p), b.max(p)))
}
/// The block as it came out of the bedrock.
struct Broken {
    cracks: Vec<Crack>,
    axes: [Vec3; 3],
    solid: Option<Solid>,
    rng: Rng,
    bed_normal: Vec3,
    hurst: f32,
    hull: Vec<(Vec3, f32)>,
}

impl RockField {
    /// `dry` tries the breaks without growing cracks, to see what size is left.
    fn break_out(p: &RockParams, shape: Vec3, scale: f32, thin: f32, dry: bool) -> Broken {
        let mut rng = Rng::new(p.seed as u64);
        let hurst = match p.kind {
            RockKind::Sandstone | RockKind::Limestone => 0.5,
            _ => 0.8,
        };
        let bed_normal = rng.fisher(Vec3::Y, lerp(200.0, 4.0, p.bedding_tilt));
        let bedded = matches!(p.kind, RockKind::Sandstone | RockKind::Slate | RockKind::Limestone);

        // 1. Joints cut the block. Three sets, each with a face on both sides, then stray cuts across corners.
        let kappa = lerp(6.0, 260.0, p.joint_order);
        let mut axes = [Vec3::X, Vec3::Y, Vec3::Z];
        let skew = (1.0 - p.joint_order) * 0.45;
        for a in &mut axes {
            *a = (*a + rng.dir() * skew).normalize();
        }
        if bedded {
            axes[1] = bed_normal;
        }
        let mut cracks: Vec<Crack> = Vec::new();
        let bedding = bedded.then_some((bed_normal, p.bedding * 0.5, 0.3 + 0.7 * p.layer_contrast));
        let bound = |rng: &mut Rng, normal: Vec3, dist: f32, cracks: &mut Vec<Crack>, rough: f32| {
            let g = Growth {
                center: normal * dist + { let d = rng.dir() * 0.25; d - normal * d.dot(normal) },
                normal,
                half: 2.3,
                stress: 3.0,
                hetero: p.toughness_variation,
                bedding: None,
                bend: 0.0,
                rough,
                hurst,
                aperture: 0.0,
                role: Role::Bounding,
                seed: rng.u32(),
            };
            if !dry {
                cracks.extend(grow(&g, &[]));
            }
        };
        let mut hull: Vec<(Vec3, f32)> = vec![];
        // A big rock stands on a broad foot, so its sides lean in as they rise. Small stones have rolled and may curve under.
        let footed = |n: Vec3| if p.upright && p.breaks > 0.0 && n.y < 0.0 { Vec3::new(n.x, -n.y * 0.6, n.z).normalize() } else { n };
        for (i, a) in axes.iter().enumerate() {
            for s in [-1.0, 1.0] {
                let mut nrm = rng.fisher(*a * s, kappa);
                // A rock that stands as shaped needs a foot to stand on.
                if p.upright && i == 1 && s < 0.0 {
                    nrm = (nrm * 0.06 - Vec3::Y).normalize();
                }
                if p.upright {
                    // Slabs and pillars broke along straight joints, or they would be wedges.
                    nrm = Vec3::AXES[i].lerp(nrm * s, thin.sqrt()).normalize() * s;
                }
                if i != 1 {
                    nrm = footed(nrm);
                }
                if p.slant > 0.0 && !(i == 1 && s < 0.0) {
                    // Real stones are wedges: no two faces run alike, and tall sides lean in more often than out.
                    let lean = Vec3::AXES[(i + 1) % 3] * rng.normal() + Vec3::AXES[(i + 2) % 3] * rng.normal();
                    let lean = if i == 1 { lean } else { Vec3::new(lean.x, lean.y.abs() * if rng.chance(0.8) { 1.0 } else { -0.5 }, lean.z) };
                    nrm = (nrm + (lean * 0.29 * p.slant).clamp_length_max(0.6) * thin.sqrt()).normalize();
                }
                if p.flat_back && i == 2 && s < 0.0 {
                    nrm = Vec3::NEG_Z;
                }
                let d = shape[i] * if p.breaks > 0.0 { rng.range(0.66, 1.0) } else { rng.range(0.80, 0.98) };
                hull.push((nrm, d));
                bound(&mut rng, nrm, d, &mut cracks, p.face_roughness);
            }
        }
        for _ in 0..p.joint_cuts {
            // Oblique joints bisect two of the sets, as conjugate shear joints do.
            let i = rng.int(3);
            let j = (i + 1 + rng.int(2)) % 3;
            let k = 3 - i - j;
            let (si, sj) = (if rng.chance(0.5) { 1.0 } else { -1.0 }, if rng.chance(0.5) { 1.0 } else { -1.0 });
            let m = axes[i] * si * rng.range(0.5, 1.1) + axes[j] * sj * rng.range(0.5, 1.1) + axes[k] * rng.range(-0.6, 0.6);
            let nrm = footed(m.normalize());
            let sup = (nrm * shape).length();
            let d = sup * if p.breaks > 0.0 { rng.range(0.62, 0.92) } else { rng.range(0.80, 1.06) };
            hull.push((nrm, d));
            bound(&mut rng, nrm, d, &mut cracks, p.face_roughness);
        }

        if p.slant > 0.0 {
            // One or two broken faces run right through, at angles of their own.
            for _ in 0..1 + rng.chance(0.6 * p.slant) as u32 {
                let a = rng.f() * std::f32::consts::TAU;
                let nrm = Vec3::new(a.cos(), rng.range(0.25, 1.3), a.sin()).normalize();
                if p.flat_back && nrm.z < 0.0 {
                    continue;
                }
                let d = (nrm * shape).length() * lerp(0.95, rng.range(0.42, 0.72), p.slant);
                hull.push((nrm, d));
                bound(&mut rng, nrm, d, &mut cracks, p.face_roughness);
            }
        }

        // 2. Flaws grow into the block, largest first. Bigger cracks stop smaller ones.
        let stress = lerp(0.5, 2.4, p.stress);
        let n_flaws = p.flaws.min(60) as usize;
        // A gap that suits a boulder would split a pebble in two.
        let crack_mm = p.crack_width.min(10.0 * p.size.powf(1.5));
        for i in 0..n_flaws {
            let q = (i as f32 + 0.5) / n_flaws.max(1) as f32;
            // Flaw sizes follow a power law, so a few cracks dominate.
            let size = (0.16 * q.powf(-0.62)).min(1.25) * lerp(0.7, 1.3, p.stress);
            let vein = rng.chance(p.veins);
            let mut c = rng.dir() * shape * rng.range(0.25, 0.95);
            let set = if bedded && rng.chance(0.55) { 1 } else { rng.int(3) };
            let mut nrm = rng.fisher(axes[set], kappa * 0.35);
            if !bedded && rng.chance(0.3) {
                // Sheeting: slabs that peel parallel to the outside when the load above comes off.
                nrm = rng.fisher((c / shape).normalize_or(Vec3::Y), 24.0);
                c *= 0.92;
            }
            let g = Growth {
                center: c,
                normal: nrm,
                half: size,
                stress: stress * rng.range(0.9, 1.5) / size.max(0.2).sqrt(),
                hetero: p.toughness_variation,
                bedding,
                bend: p.crack_bend,
                rough: p.face_roughness * 0.8 + 0.2,
                hurst,
                aperture: crack_mm * 0.001 / scale * rng.log_normal(1.0, 0.5) * size.min(1.0).sqrt() * if vein { 1.6 } else { 1.0 + 7.0 * p.dissolve },
                role: if vein { Role::Vein } else { Role::Internal },
                seed: rng.u32(),
            };
            if !dry {
                let made = grow(&g, &cracks[..]);
                cracks.extend(made);
            }
        }

        // 3. Break it. The exact shape keeps every edge; the grid below only wears it down.
        let guide = p.carve.as_ref().map(|c| Guide::new(c, shape, scale));
        if guide.is_some() {
            // The quarry block fits the outline closely; what stands beyond it falls away next.
            hull = Vec3::AXES.iter().zip(shape.to_array()).flat_map(|(a, d)| [1.0, -1.0].map(|s| (*a * s, d * 1.004))).collect();
        }
        let solid = (p.breaks > 0.0 || guide.is_some()).then(|| Solid::build(p, &hull, &axes, thin, guide, &mut rng));
        Broken { cracks, axes, solid, rng, bed_normal, hurst, hull }
    }
    pub fn build(p: &RockParams) -> RockField {
        let n = p.sim_resolution.clamp(48, 224) as usize;
        let h = 2.0 * EXT / (n - 1) as f32;
        let want = p.shape / p.shape.max_element();
        let scale = p.size * 0.5;
        // Slabs and pillars lose smaller pieces and weather less deeply.
        let thin = if p.upright { (want.min_element() / 0.5).clamp(0.16, 1.0) } else { 1.0 };
        // Breaks eat into every side. Start from a block that is larger by just that much.
        let mut shape = want;
        if p.upright && (p.breaks > 0.0 || p.slant > 0.0) && p.carve.is_none() {
            for _ in 0..2 {
                let out = Self::break_out(p, shape, scale, thin, true);
                let (lo, hi) = out.solid.map_or_else(|| around(&out.hull), |s| s.bounds());
                shape = (shape * (want * 2.0 / (hi - lo).max(Vec3::splat(0.02))).clamp(Vec3::splat(0.6), Vec3::splat(1.6))).min(Vec3::splat(1.2));
            }
        }
        let Broken { mut cracks, axes, mut solid, mut rng, bed_normal, hurst, .. } = Self::break_out(p, shape, scale, thin, false);
        // 3. Find the block: flood out from the middle, with cracks as walls.
        let at = |i: usize| -EXT + i as f32 * h;
        let nn = n * n * n;
        let mut walls = vec![0u8; nn];
        slices(&mut walls, n).for_each(|(z, sl)| {
            if solid.is_some() {
                return;
            }
            for c in cracks.iter().filter(|c| c.role != Role::Vein) {
                let nr = c.frame.z_axis;
                for y in 0..n {
                    for x in 0..n {
                        let q = Vec3::new(at(x), at(y), at(z));
                        if (q - c.center).dot(nr).abs() > c.half * 0.55 {
                            continue;
                        }
                        let Some(a) = c.side(q) else { continue };
                        if a.abs() > h * 2.5 {
                            continue;
                        }
                        for (b, e) in [Vec3::X, Vec3::Y, Vec3::Z].iter().enumerate() {
                            if let Some(o) = c.side(q + *e * h)
                                && (a < 0.0) != (o < 0.0)
                            {
                                sl[y * n + x] |= 1 << b;
                            }
                        }
                    }
                }
            }
        });
        let mut inside = vec![false; nn];
        if let Some(s) = &solid {
            slices(&mut inside, n).for_each(|(z, sl)| sl.iter_mut().enumerate().for_each(|(i, v)| *v = s.at(Vec3::new(at(i % n), at(i / n), at(z))).d < 0.0));
        }
        let mid = n / 2;
        let mut start = (mid * n + mid) * n + mid;
        // The middle voxel may sit in a sliver. Try a few seeds and keep the largest block.
        let mut best = 0;
        for k in 0..if solid.is_some() { 0 } else { 12 } {
            let q = if k == 0 { Vec3::ZERO } else { rng.dir() * shape * 0.35 };
            let g = |v: f32| ((v + EXT) / h).round().clamp(1.0, n as f32 - 2.0) as usize;
            let s = (g(q.z) * n + g(q.y)) * n + g(q.x);
            if inside[s] {
                continue;
            }
            let mut mark = vec![false; nn];
            let mut stack = vec![s];
            mark[s] = true;
            let mut count = 0usize;
            while let Some(o) = stack.pop() {
                count += 1;
                let (x, y, z) = (o % n, o / n % n, o / (n * n));
                let mut go = |ok: bool, q: usize| {
                    if ok && !mark[q] {
                        mark[q] = true;
                        stack.push(q);
                    }
                };
                go(x + 2 < n && walls[o] & 1 == 0, o + 1);
                go(y + 2 < n && walls[o] & 2 == 0, o + n);
                go(z + 2 < n && walls[o] & 4 == 0, o + n * n);
                go(x > 1 && walls[o - 1] & 1 == 0, o.wrapping_sub(1));
                go(y > 1 && walls[o - n] & 2 == 0, o.wrapping_sub(n));
                go(z > 1 && walls[o - n * n] & 4 == 0, o.wrapping_sub(n * n));
            }
            if count > best && count < nn * 8 / 10 {
                best = count;
                inside = mark;
                start = s;
            }
        }
        let _ = start;

        // 4. Distance to the walls of that block.
        let band = h * 3.0;
        let mut phi = vec![0f32; nn];
        slices(&mut phi, n).for_each(|(z, sl)| {
            for y in 0..n {
                for x in 0..n {
                    let o = (z * n + y) * n + x;
                    sl[y * n + x] = if inside[o] { -band } else { band };
                }
            }
            if let Some(s) = &solid {
                sl.iter_mut().enumerate().for_each(|(i, v)| *v = s.at(Vec3::new(at(i % n), at(i / n), at(z))).d);
                return;
            }
            for c in cracks.iter().filter(|c| c.role != Role::Vein) {
                let nr = c.frame.z_axis;
                for y in 0..n {
                    for x in 0..n {
                        let q = Vec3::new(at(x), at(y), at(z));
                        if (q - c.center).dot(nr).abs() > c.half * 0.55 {
                            continue;
                        }
                        let Some(d) = c.side(q) else { continue };
                        if d.abs() > band {
                            continue;
                        }
                        let m = q - nr * (d + d.signum() * h * 0.8);
                        let g = |v: f32| ((v + EXT) / h).round().clamp(0.0, n as f32 - 1.0) as usize;
                        let o = (z * n + y) * n + x;
                        if inside[(g(m.z) * n + g(m.y)) * n + g(m.x)] != inside[o] {
                            let v = &mut sl[y * n + x];
                            *v = if inside[o] { v.max(-d.abs()) } else { v.min(d.abs()) };
                        }
                    }
                }
            }
        });
        redistance(&mut phi, n, h);

        // Blocks drop out along the joints and leave steps behind.
        let ledges = if solid.is_some() { 0 } else { p.ledges.min(60) };
        let early = ledges * 2 / 3;
        ledge(p, early, &mut phi, n, h, &axes, &mut rng);
        if p.relief > 0.0 && solid.is_none() {
            // Broad unevenness left by the bedrock: creases, not bubbles.
            slices(&mut phi, n).for_each(|(z, sl)| {
                for y in 0..n {
                    for x in 0..n {
                        let v = &mut sl[y * n + x];
                        if v.abs() < 0.4 {
                            let q = Vec3::new(at(x), at(y), at(z));
                            let w = q + Vec3::new(noise(q * 1.9, p.seed ^ 151), noise(q * 1.9, p.seed ^ 152), noise(q * 1.9, p.seed ^ 153)) * 0.22;
                            // Big faces, then smaller ones on top, each at half the size.
                            let r = 0.62 * facets(w * 1.5, 0.05, p.seed ^ 154) + 0.34 * facets(w * 3.3, 0.05, p.seed ^ 155) + 0.17 * facets(w * 7.0, 0.05, p.seed ^ 156);
                            *v += p.relief * (0.42 * r + 0.06 * fbm(q * 3.0, 3, 0.7, p.seed ^ 157));
                        }
                    }
                }
            });
            redistance(&mut phi, n, h);
        }

        // 5. Weather it. Each spot loses rock by how much air surrounds it and how soft it is.
        let hard: Vec<f32> = {
            let mut v = vec![0f32; nn];
            slices(&mut v, n).for_each(|(z, sl)| {
                for y in 0..n {
                    for x in 0..n {
                        let q = Vec3::new(at(x), at(y), at(z));
                        if phi[(z * n + y) * n + x].abs() > 0.5 {
                            sl[y * n + x] = 1.0;
                            continue;
                        }
                        let s = bed_coord(q, bed_normal, p.seed) * p.bedding * 0.5;
                        let layer = noise(Vec3::new(s, 1.7, 0.0), p.seed ^ 11) + 0.6 * noise(Vec3::new(s * 2.7, 5.1, 0.0), p.seed ^ 12);
                        let lumps = fbm(q * 2.3, 3, 0.7, p.seed ^ 13);
                        let mut soft = 1.0 + p.layer_contrast * 2.6 * layer + 0.55 * lumps;
                        // Water sits in cracks and rots the rock beside them.
                        for c in cracks.iter().filter(|c| c.role == Role::Internal) {
                            if let Some(hit) = c.hit(q, REF * 3.0) {
                                // In a slab or pillar this would rot straight through.
                                soft += (5.0 + 14.0 * p.dissolve) * thin * thin * (-(hit.d / (REF * 1.3)).powi(2)).exp() * (1.0 - hit.along * 0.7);
                            }
                        }
                        if p.cavernous > 0.0 {
                            let w = worley(q * 2.6 + 3.0, p.seed ^ 14);
                            soft += p.cavernous * 7.0 * smoothstep(0.42, 0.1, w.f1) * if unit(w.id) < 0.6 { 1.0 } else { 0.0 };
                        }
                        sl[y * n + x] = soft.max(0.04);
                    }
                }
            });
            v
        };
        let steps = 14;
        let radius = lerp(0.045, 0.30, p.rounding) * thin.sqrt();
        // Weather only works on a sawn face from the day it was sawn.
        let since = p.carve.as_ref().filter(|c| c.how == How::Cut).map_or(1.0, |c| c.age.clamp(0.0, 1.0));
        let budget = since * p.weathering * lerp(0.10, 0.34, p.rounding) * thin * thin;
        let occupancy = |phi: &Vec<f32>| -> Vec<f32> { phi.par_iter().map(|d| (d / h + 0.5).clamp(0.0, 1.0)).collect() };
        let mut age = vec![1f32; nn];
        let chip_step = (steps as f32 * (1.0 - p.chip_freshness * 0.95)) as i32;
        let mut chip_count = 0;
        for step in 0..=steps {
            if step == steps * 3 / 5 {
                ledge(p, ledges - early, &mut phi, n, h, &axes, &mut rng);
            }
            if step == chip_step.min(steps) && p.chips > 0 && solid.is_none() {
                chip_count = chip(p, &mut phi, &mut age, n, h, radius, &mut rng, 1.0 - step as f32 / steps as f32);
            }
            if step == steps || p.weathering <= 0.0 {
                continue;
            }
            let r = ((radius / h) * 0.6).round().max(1.0) as usize;
            let air = blur(&occupancy(&phi), n, r);
            let dt = budget / steps as f32;
            phi.par_iter_mut().enumerate().for_each(|(o, v)| {
                if v.abs() < radius * 1.5 {
                    // A flat face reads 0.5 at the surface. Correct for depth, then let convex spots go fastest.
                    let bend = air[o] - 0.5 - (*v / radius).clamp(-1.0, 1.0) * 0.42;
                    let rate = (0.12 + 5.0 * bend).clamp(0.0, 2.2) + p.cavernous * 0.6 * (hard[o] - 2.5).max(0.0);
                    *v += rate * hard[o] * dt;
                }
            });
            if step % 5 == 4 {
                redistance(&mut phi, n, h);
            }
        }
        redistance(&mut phi, n, h);
        // 6. Let it roll until it rests, then let water and life move in from the new "up".
        let (turn, fit, shift) = if p.upright {
            // It stands as asked. Stretch what the weather left to the box it should fill.
            let (mut lo, mut hi) = (Vec3::MAX, Vec3::MIN);
            for (o, d) in phi.iter().enumerate().filter(|(_, d)| **d < 0.0) {
                let q = Vec3::new(at(o % n), at(o / n % n), at(o / (n * n)));
                let d = d.max(-h);
                (lo, hi) = (lo.min(q + d), hi.max(q - d));
            }
            if lo.x > hi.x { (glam::Mat3::IDENTITY, Vec3::ONE, Vec3::ZERO) } else { (glam::Mat3::IDENTITY, want * 2.0 * FULL / (hi - lo).max(Vec3::splat(h)), (lo + hi) * 0.5) }
        } else {
            let (turn, fit) = rest_pose(&phi, n, h);
            (turn, Vec3::splat(fit), Vec3::ZERO)
        };
        let mean = (fit.x * fit.y * fit.z).cbrt();
        let back = turn.transpose();
        let spin = |g: &Vec<f32>| -> Vec<f32> {
            let mut v = vec![0f32; nn];
            slices(&mut v, n).for_each(|(z, sl)| {
                for y in 0..n {
                    for x in 0..n {
                        let q = (back * (Vec3::new(at(x), at(y), at(z)) / fit) + shift + EXT) / h;
                        let c = q.clamp(Vec3::ZERO, Vec3::splat(n as f32 - 1.001));
                        let (i, f) = (c.floor(), c.fract());
                        let o = (i.z as usize * n + i.y as usize) * n + i.x as usize;
                        let l = |o: usize| lerp(lerp(g[o], g[o + 1], f.x), lerp(g[o + n], g[o + n + 1], f.x), f.y);
                        sl[y * n + x] = lerp(l(o), l(o + n * n), f.z);
                    }
                }
            });
            v
        };
        let mut phi = spin(&phi);
        phi.par_iter_mut().for_each(|v| *v *= mean);
        let age = spin(&age);
        for c in &mut cracks {
            c.place(turn, fit, shift);
        }
        if let Some(s) = &mut solid {
            s.place(back, fit, shift);
        }
        let bed_normal = turn * bed_normal;
        let joints = axes.map(|a| turn * a);
        redistance(&mut phi, n, h);
        // Metres per field unit, so that the longest side comes out as asked.
        let old = scale;
        let scale = if p.upright {
            old / FULL
        } else {
            let (lo, hi) = phi.iter().enumerate().filter(|(_, d)| **d < 0.0).fold((Vec3::MAX, Vec3::MIN), |(lo, hi), (o, d)| {
                let q = Vec3::new(at(o % n), at(o / n % n), at(o / (n * n)));
                (lo.min(q + d.max(-h)), hi.max(q - d.max(-h)))
            });
            p.size / (hi - lo).max_element().max(0.1)
        };
        for c in &mut cracks {
            c.aperture *= old / (mean * scale);
        }
        // Corners break off along flat planes, mostly near the joint directions. Each one bites a little into what sticks out.
        let cut_soft = lerp(0.002, 0.035, p.weathering * (0.25 + 0.75 * p.rounding));
        let skin: Vec<Vec3> = (0..nn).filter(|o| phi[*o] < 0.0 && phi[*o] > -h * 1.8).map(|o| Vec3::new(at(o % n), at(o / n % n), at(o / (n * n)))).collect();
        let mut cuts: Vec<(Vec3, f32)> = vec![];
        for _ in 0..if solid.is_some() { 0 } else { p.flat_breaks.min(80) } {
            let j = joints[rng.int(3)] * if rng.chance(0.5) { 1.0 } else { -1.0 };
            let dir = if p.kind == RockKind::Slate { rng.fisher(j, 60.0) } else if rng.chance(0.55) { rng.fisher(j, 7.0) } else { rng.dir() };
            let reach = skin.iter().map(|q| q.dot(dir)).fold(f32::MIN, f32::max);
            // An earlier break may already have taken this corner.
            let left = skin.iter().filter(|q| cuts.iter().all(|(n, o)| n.dot(**q) < *o)).map(|q| q.dot(dir)).fold(f32::MIN, f32::max);
            let bite = 0.012 + 0.11 * rng.f().powf(2.2);
            // Corners and edges snap; whole faces do not. A break that would skin a face bites less until it takes only a corner.
            let (mut bite, top) = (bite, left.max(reach - 0.3));
            while bite > 0.004 && skin.iter().filter(|q| q.dot(dir) > top - bite).count() * 40 > skin.len() {
                bite *= 0.6;
            }
            if bite > 0.004 {
                cuts.push((dir, top - bite));
            }
        }
        slices(&mut phi, n).for_each(|(z, sl)| {
            for y in 0..n {
                for x in 0..n {
                    let q = Vec3::new(at(x), at(y), at(z));
                    let v = &mut sl[y * n + x];
                    *v = cuts.iter().fold(*v, |d, (n, o)| d.max(n.dot(q) - o));
                }
            }
        });
        let air = blur(&occupancy(&phi), n, ((0.10 / h).round() as usize).max(2));

        if p.dissolve * since > 0.0 {
            for _ in 0..7 {
                let flow = rain(&phi, n, h);
                phi.par_iter_mut().zip(&flow).for_each(|(v, f)| {
                    if v.abs() < REF * 5.0 {
                        *v += since * p.dissolve * REF * 1.5 * (smoothstep(0.30, 0.95, *f) - 0.12);
                    }
                });
            }
            redistance(&mut phi, n, h);
        }
        let flow = rain(&phi, n, h);
        // What the weather took, on top of the exact shape. It changes slowly, so the grid can carry it.
        let wear = solid.as_ref().map(|s| {
            let mut w = vec![0f32; nn];
            slices(&mut w, n).for_each(|(z, sl)| {
                for (i, v) in sl.iter_mut().enumerate() {
                    let d = phi[z * n * n + i];
                    if d.abs() < 0.22 {
                        *v = (d - s.at(Vec3::new(at(i % n), at(i / n), at(z))).d).clamp(-0.01, 0.35);
                    }
                }
            });
            blur(&w, n, 1)
        });
        // Moss wants shade, a ledge to sit on, and water.
        let mut moss = vec![0f32; nn];
        if p.moss > 0.0 {
            let thick = (lerp(6.0, 60.0, p.moss_thickness) * 0.001).min(p.size * 0.035) / scale;
            slices(&mut moss, n).for_each(|(z, sl)| {
                for y in 1..n - 1 {
                    for x in 1..n - 1 {
                        let o = (z * n + y) * n + x;
                        if z == 0 || z == n - 1 || phi[o].abs() > h * 6.0 {
                            continue;
                        }
                        let q = Vec3::new(at(x), at(y), at(z));
                        let g = Vec3::new(phi[o + 1] - phi[o - 1], phi[o + n] - phi[o - n], phi[o + n * n] - phi[o - n * n]).normalize_or(Vec3::Y);
                        let up = smoothstep(-0.25, 0.75, g.y + 0.25 * g.z);
                        let cosy = smoothstep(0.62, 0.40, air[o]);
                        let patch = 0.5 + 0.8 * fbm(q * 2.6, 3, 0.7, p.seed ^ 141);
                        let v = up * (0.40 + 0.60 * cosy) + 0.3 * flow[o] + 1.0 * patch - lerp(1.85, 0.45, p.moss);
                        sl[y * n + x] = (v * 2.2).clamp(0.0, 1.0) * thick * (0.6 + 0.6 * patch.clamp(0.0, 1.0));
                    }
                }
            });
        }

        let mut bins = vec![Vec::new(); B * B * B];
        let bs = 2.0 * EXT / B as f32;
        bins.par_iter_mut().enumerate().for_each(|(i, list)| {
            let c = Vec3::new((i % B) as f32 + 0.5, (i / B % B) as f32 + 0.5, (i / (B * B)) as f32 + 0.5) * bs - EXT;
            for (k, cr) in cracks.iter().enumerate() {
                if cr.role != Role::Bounding && k < 255 {
                    let l = cr.local(c);
                    // Slopes stay below ~1.1, so this bound is safe.
                    if l.truncate().length() < cr.half * 1.42 + bs && cr.near(c, bs * 1.6) {
                        list.push(k as u8);
                    }
                }
            }
        });
        let a = p.scratch_angle * std::f32::consts::PI;
        let scratch_dir = Vec3::new(a.cos(), 0.12, a.sin()).normalize();
        RockField { bubbles: None, solid, wear: wear.unwrap_or_default(), p: p.clone(), n, phi, air, age, moss, flow, cracks, bins, bed_normal, joints, cuts, cut_soft, scratch_dir, scratch_side: scratch_dir.cross(Vec3::Y).normalize(), scale, hurst, core: want.min_element() * FULL * 0.40, base: -1.0, chips: chip_count, chops: vec![], seam: (vec![], vec![]), frame: None, guide: p.carve.as_ref().filter(|c| c.how == How::Cut).map(|c| Guide::new(c, want * FULL, scale / FULL)), limit: p.carve.as_ref().and_then(|c| c.within.map(|w| (Guide::new(&Carve { soften: 0.0, ..c.clone() }, want * FULL, scale / FULL), w.max(0.0) / scale * FULL))) }
    }

    /// Smooth (quadratic B-spline) lookup, so no grid facets show in the normals.
    fn smooth(&self, g: &[f32], p: Vec3) -> f32 {
        let q = (p + EXT) * ((self.n - 1) as f32 / (2.0 * EXT));
        let b = (q + 0.5).floor().clamp(Vec3::ONE, Vec3::splat(self.n as f32 - 2.0));
        let f = (q - b).clamp(Vec3::splat(-0.5), Vec3::splat(0.5));
        let w = |t: f32| [0.5 * (0.5 - t) * (0.5 - t), 0.75 - t * t, 0.5 * (0.5 + t) * (0.5 + t)];
        let (wx, wy, wz) = (w(f.x), w(f.y), w(f.z));
        let o = ((b.z as usize - 1) * self.n + b.y as usize - 1) * self.n + b.x as usize - 1;
        let mut s = 0.0;
        for k in 0..3 {
            for j in 0..3 {
                let r = &g[o + (k * self.n + j) * self.n..][..3];
                s += (r[0] * wx[0] + r[1] * wx[1] + r[2] * wx[2]) * wy[j] * wz[k];
            }
        }
        s
    }
    pub fn coarse(&self, p: Vec3) -> f32 {
        self.coarse_with(p, &self.chops)
    }
    // A standing neighbour has the same original field, with different cuts.
    pub(super) fn coarse_with(&self, p: Vec3, chops: &[Cell]) -> f32 {
        Self::chopped(p, self.whole(p), chops).0
    }
    /// What the chops leave, and whether the nearest face is a saw cut.
    fn chopped(p: Vec3, d: f32, chops: &[Cell]) -> (f32, f32, f32) {
        let mut out = (d, 0.0, 1.0);
        for c in chops {
            if let Some(v) = c.d(p, out.0)
                && v.0 > out.0
            {
                out = v;
            }
        }
        out
    }
    /// How far this spot lies on a face that a chop opened: 0 on the old skin, 1 on fresh stone. Then 1 if a saw did it,
    /// the depth below the old skin, and which side of the face this is: 1 or -1.
    pub fn fresh(&self, p: Vec3) -> (f32, f32, f32, f32) {
        if self.chops.is_empty() { (0.0, 0.0, 0.0, 1.0) } else { self.fresh_at(p, self.whole(p)).1 }
    }
    /// The distance after the chops, and `fresh`, for a spot whose distance to the whole rock is known.
    fn fresh_at(&self, p: Vec3, d: f32) -> (f32, (f32, f32, f32, f32)) {
        if self.chops.is_empty() {
            return (d, (0.0, 0.0, 0.0, 1.0));
        }
        let c = Self::chopped(p, d, &self.chops);
        let deep = c.0 - d;
        (c.0, (smoothstep(0.0, 0.010, deep), if deep > 0.0 { c.1 } else { 0.0 }, deep, c.2))
    }
    /// 1 where a saw left the face and weather has not yet eaten it.
    pub fn sawn(&self, p: Vec3, fresh: (f32, f32, f32, f32)) -> f32 {
        let own = match &self.solid {
            Some(s) if self.guide.is_some() => s.face(p).sawn * smoothstep(0.012, 0.002, self.smooth(&self.wear, p)),
            _ => 0.0,
        };
        lerp(own, fresh.1, fresh.0)
    }
    /// Cracks inside the stone are still hairlines. Only weather opens them. `tight` is 1 on a face made today.
    pub fn hairline(&self, open: f32, tight: f32) -> f32 {
        lerp(open, (open * 0.22).min(0.0011 / self.scale), tight)
    }
    /// How much this spot is a face made today.
    pub fn tight(&self, p: Vec3) -> f32 {
        let f = self.fresh(p);
        f.0.max(self.sawn(p, f) * (1.0 - self.age(p)))
    }
    /// Relief of the saw grooves in field units, on sawn faces only.
    pub fn grooves(&self, p: Vec3, n: Vec3, texel: f32) -> f32 {
        let Some(c) = self.p.carve.as_ref().filter(|c| c.marks > 0.0) else { return 0.0 };
        let s = match &self.guide {
            Some(g) => g.saw(p, n),
            None => p.dot(basis(n).0),
        } + 0.004 * noise(p * 3.0, self.p.seed ^ 463);
        let mm = 0.001 / self.scale;
        // The blade wanders: fine grooves everywhere, a deeper one now and then.
        let g = (2.6 * mm).max(texel * 3.0);
        c.marks * mm * (0.16 * noise(Vec3::new(s / g, 0.0, 0.5), self.p.seed ^ 461) + 0.55 * noise(Vec3::new(s / (g * 5.0), 3.0, 0.5), self.p.seed ^ 462).powi(3)) * (0.6 + 0.8 * noise(p * 4.0, self.p.seed ^ 464)).clamp(0.0, 1.2)
    }
    /// The rock before anything was chopped off.
    fn whole(&self, p: Vec3) -> f32 {
        self.whole_face(p).0
    }
    /// The same, with what the exact shape knows about this spot. Working that out is dear, so callers share it.
    fn whole_face(&self, p: Vec3) -> (f32, Option<super::solid::Face>) {
        let (d, f) = self.free_face(p);
        (self.hold(p, d), f)
    }
    /// Keeps the surface as close to the outline as `Carve::within` asks. The stretch to the exact box still adds a
    /// little afterwards, so this aims lower.
    fn hold(&self, p: Vec3, d: f32) -> f32 {
        match &self.limit {
            Some((g, w)) => { let g = g.d(p); smax(smin(d, g + 0.68 * w, 0.1 * w), g - 0.45 * w, 0.1 * w) }
            None => d,
        }
    }
    fn free_face(&self, p: Vec3) -> (f32, Option<super::solid::Face>) {
        let d = self.smooth(&self.phi, p);
        if d.abs() > 0.25 {
            return (d, None);
        }
        if let Some(s) = &self.solid {
            let f = s.at(p);
            return (f.d + self.smooth(&self.wear, p), Some(f));
        }
        (self.cuts.iter().fold(d, |d, (n, o)| smax(d, n.dot(p) - o, self.cut_soft)), None)
    }
    pub fn air(&self, p: Vec3) -> f32 {
        lerp(self.smooth(&self.air, p), 0.5, self.fresh(p).0)
    }
    pub fn age(&self, p: Vec3) -> f32 {
        self.age_at(p, self.solid.as_ref().map_or(1.0, |s| s.face(p).age), self.fresh(p))
    }
    fn age_at(&self, p: Vec3, own: f32, fresh: (f32, f32, f32, f32)) -> f32 {
        let a = self.smooth(&self.age, p) * own;
        // Weather soaks a little way in, so a break shows a stained rim around clean stone.
        let (new, _, deep, _) = fresh;
        if new > 0.0 { a * lerp(1.0, 0.65 * (-deep / (0.011 / self.scale) * (1.0 + 0.6 * noise(p * 9.0, self.p.seed ^ 465))).exp(), new) } else { a }
    }
    /// Names the broken face at this spot, so each face can carry its own stain.
    pub fn face(&self, p: Vec3) -> u32 {
        if let Some(s) = &self.solid { s.face(p).id } else { self.blocks(p, 0.05).1 }
    }
    /// Moss thickness, scaled so 1 is 10 mm.
    pub fn moss(&self, p: Vec3) -> f32 {
        if self.p.moss <= 0.0 { 0.0 } else { self.smooth(&self.moss, p) * self.scale * 100.0 * (1.0 - self.fresh(p).0) }
    }
    pub fn flow(&self, p: Vec3) -> f32 {
        self.smooth(&self.flow, p) * (1.0 - self.fresh(p).0)
    }
    /// Height through the layers. Cleavage in slate runs dead straight; beds that settled in water sway.
    pub fn bed(&self, p: Vec3) -> f32 {
        if self.p.kind == RockKind::Slate { p.dot(self.bed_normal) + 0.006 * noise(p * 1.3, self.p.seed ^ 71) } else { bed_coord(p, self.bed_normal, self.p.seed) }
    }
    pub fn near_cracks(&self, p: Vec3) -> impl Iterator<Item = &Crack> {
        let g = ((p + EXT) * (B as f32 / (2.0 * EXT))).clamp(Vec3::ZERO, Vec3::splat(B as f32 - 1.0));
        self.bins[(g.z as usize * B + g.y as usize) * B + g.x as usize].iter().map(|k| &self.cracks[*k as usize])
    }

    /// Full surface at a level of detail. `cell` is the finest feature worth adding, in field units.
    pub fn eval(&self, p: Vec3, cell: f32) -> f32 {
        let d = self.skin(p, cell);
        self.holes(p, d, cell * if cell * self.scale > 0.0015 { 2.2 } else { 1.0 }).0.max(self.apart(p))
    }
    /// How far inside a bubble this spot sits, in mouth radii.
    pub fn in_bubble(&self, p: Vec3, cell: f32) -> f32 {
        self.holes(p, self.skin(p, cell), 0.0).1
    }
    /// Loose parts are told apart on one fixed grid. A finer grid may still see a thread of stone between them; it snaps
    /// halfway: positive where another part is nearer than ours.
    fn apart(&self, p: Vec3) -> f32 {
        let near = |v: &[Vec3]| v.iter().map(|q| q.distance_squared(p)).fold(f32::MAX, f32::min).sqrt();
        if self.seam.1.is_empty() {
            return f32::MIN;
        }
        let other = near(&self.seam.1);
        if other > SEAM * 1.5 { f32::MIN } else { (near(&self.seam.0) - other) * 0.5 }
    }
    /// Remembers where our part comes close to the others.
    pub(super) fn part_from(&mut self, ours: &[Vec3], others: &[Vec3]) {
        let key = |p: &Vec3| (*p / SEAM).floor().as_ivec3();
        let close = |a: &[Vec3], b: &[Vec3]| -> Vec<Vec3> {
            let mut cells: std::collections::HashMap<glam::IVec3, Vec<Vec3>> = Default::default();
            b.iter().for_each(|p| cells.entry(key(p)).or_default().push(*p));
            a.par_iter().filter(|p| { let k = key(p); (0..27).any(|i| cells.get(&(k + glam::IVec3::new(i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1))).is_some_and(|c| c.iter().any(|q| q.distance_squared(**p) < SEAM * SEAM))) }).copied().collect()
        };
        self.seam = (close(ours, others), close(others, ours));
    }
    fn holes(&self, p: Vec3, d: f32, least: f32) -> (f32, f32) {
        if self.p.kind != RockKind::Basalt || self.p.pitting <= 0.0 || d.abs() > 0.1 {
            return (d, 0.0);
        }
        match &self.bubbles {
            // Skin that cooled in the open air has its own bubbles. A face through the rock slices the ones inside.
            Some(b) if self.fresh(p).0 < 0.5 => b.carve(p, d, least),
            _ => pores(&self.p, p, d, least, 0.001 / self.scale, self.joints[0]),
        }
    }
    /// The surface without its gas bubbles.
    pub fn skin(&self, p: Vec3, cell: f32) -> f32 {
        let (whole, face) = self.whole_face(p);
        let (mut d, new) = self.fresh_at(p, whole);
        // Both sides of a break share one relief, so on one of them it runs inwards.
        let side = lerp(1.0, new.3, new.0);
        let smooth_d = d;
        if d.abs() > 0.16 {
            return d;
        }
        let k = &self.p;
        let age = self.age_at(p, face.map_or(1.0, |f| f.age), new);
        // Broken faces are self-affine. Weather and water wear the fine end away first.
        let h = REF;
        let oct = ((h * 4.0 / cell).log2().floor() as i32).clamp(0, 6) as u32;
        let own = match face {
            Some(f) if self.guide.is_some() && f.sawn > 0.0 => f.sawn * smoothstep(0.012, 0.002, self.smooth(&self.wear, p)),
            _ => 0.0,
        };
        let sawn = lerp(own, new.1, new.0);
        let rough = 1.0 - sawn;
        let worn = k.polish.max(sawn);
        if oct > 0 && worn < 1.0 {
            let amp = 0.0105 * (0.35 + k.face_roughness) * (1.0 - 0.5 * k.dissolve) * (1.0 - 0.93 * worn) * lerp(1.15, 0.8, age);
            let f = 1.0 / (h * 5.0);
            let mut q = p * f;
            if k.kind == RockKind::Slate {
                // Splits along the leaves: stretch the relief flat.
                let b = self.bed_normal;
                q += b * q.dot(b) * 5.0;
            }
            let v = fbm(q, oct, self.hurst.min(0.75), k.seed ^ 21);
            let soft = lerp(0.04, 0.22, k.weathering * age);
            let mut r = facets(q * 0.55, soft, k.seed ^ 22) * 2.4;
            if oct > 1 {
                r += facets(q * 1.5, soft, k.seed ^ 23) * 1.1;
            }
            if oct > 3 {
                r += facets(q * 4.2, soft * 1.5, k.seed ^ 24) * 0.45;
            }
            // Slate splits clean, so its faces carry far less of this.
            let amp = if k.kind == RockKind::Slate && self.solid.is_some() { amp * 0.30 } else { amp };
            d += side * amp * (v * 0.42 + r);
        }
        if k.pitting > 0.0 && worn < 0.95 && new.0 < 0.5 {
            let mm = 0.001 / self.scale;
            for (size, s) in [(26.0, 31), (10.0, 32)] {
                let size = size * mm;
                if size > cell * 2.2 {
                    let w = worley(p / size, k.seed ^ s);
                    let rad = 0.42 * unit(w.id).powf(1.6) * (0.5 + k.pitting * 0.7);
                    if rad > 0.08 {
                        d += (1.0 - (w.f1 / rad).powi(2)).max(0.0) * rad * size * 0.55 * k.pitting * (1.0 - worn) * age;
                    }
                }
            }
        }
        if k.blockiness > 0.0 && self.solid.is_none() {
            // Blocks fall from edges, where nothing holds them in. Flat faces and hollows keep theirs.
            let loose = lerp(0.22, 1.0, smoothstep(0.47, 0.60, self.air(p)));
            d += self.blocks(p, cell).0 * loose;
        }
        // A blade runs straight through hard and soft beds alike.
        if rough > 0.0 {
            d += side * rough * (self.layers(p, d, cell, age) - d);
        }
        let tight = new.0.max(sawn * (1.0 - age));
        for c in self.near_cracks(p) {
            let Some(hit) = c.hit(p, 0.09) else { continue };
            if c.role == Role::Vein {
                // Vein minerals outlast the rock around them.
                if matches!(k.kind, RockKind::Granite | RockKind::Slate | RockKind::Basalt | RockKind::Limestone) {
                    d -= hit.open.max(cell) * 0.35 * smoothstep(1.0, 0.4, hit.d.abs() / (hit.open * 0.5).max(cell * 0.5)) * k.weathering;
                }
                continue;
            }
            // The two sides never line up again. The lower side rises back to the old face further out.
            let low = if c.seed & 1 == 0 { hit.d } else { -hit.d };
            if low > 0.0 && k.crack_step > 0.0 {
                // Only cracks that cut into the rock can part it. One that runs along the surface would tear it into a comb.
                let across = 1.0 - smoothstep(0.35, 0.75, self.coarse_normal(p).dot(c.frame.z_axis).abs());
                let drop = k.crack_step * 0.055 * (0.35 + unit(hash_u32(c.seed ^ 41))) * (1.0 - hit.along * hit.along);
                let uneven = 1.0 + 0.5 * noise(p * 4.0, c.seed ^ 42);
                d += across * drop * uneven * (1.0 - smoothstep(0.015, 0.09, low));
            }
            // Water opens the mouth of the crack, so it narrows inwards.
            let mut open = hit.open * (1.0 + 1.6 * k.weathering);
            if tight > 0.0 {
                open = self.hairline(open, tight);
                // On a clean cut a crack that runs along the face would open as a slot. Inside the stone it is still tight.
                open *= smoothstep(0.92, 0.6, self.broad_normal(p).dot(c.frame.z_axis).abs());
            }
            if open < cell * 0.6 {
                continue;
            }
            // The core holds: a crack that went through would leave two rocks.
            let depth = (open * 16.0).max(0.03).min(self.core);
            let v = open * 0.5 * (1.0 + (d / depth).min(0.6)) - hit.d.abs();
            d = smax(d, v, open * (0.35 + 0.8 * k.weathering));
        }
        d -= self.scratches(p, cell);
        if k.moss > 0.0 {
            let t = self.smooth(&self.moss, p) * (1.0 - new.0);
            if t > 0.0 {
                // Cushions grow as domes that touch. They bridge cracks and pits, and thin out at the rim.
                let dome = worley(p * (self.scale / crate::moss::CUSHION), k.seed ^ crate::moss::CUSHION_SALT);
                // The rim is no feather edge: it stands up from the stone within a finger's width.
                let t = t + (0.007 / self.scale).min(0.02) * smoothstep(0.08, 0.40, t * self.scale * 100.0);
                let lump = 0.50 + 0.75 * (1.0 - dome.f1 * dome.f1).max(0.0) + 0.16 * noise(p * (self.scale / 0.021), k.seed ^ 143);
                d = smin(d, smooth_d - t * lump * lerp(0.75, 1.25, unit(dome.id)), t * 0.35);
            }
        }
        // A face that a chop opened is no part of the outline.
        if new.0 > 0.0 { d } else { self.hold(p, d) }
    }

    /// Rock breaks along its joints at every scale. Each lattice cell either kept its outer slab or lost it.
    /// Returns depth lost and a number that names the face, so stains can differ from face to face.
    pub fn blocks(&self, p: Vec3, cell: f32) -> (f32, u32) {
        let k = &self.p;
        let (mut sum, mut face) = (0.0, 0);
        let q = Vec3::new(p.dot(self.joints[0]), p.dot(self.joints[1]), p.dot(self.joints[2]));
        for (i, (size, amp, keep)) in [(0.46f32, 0.050f32, 0.55f32), (0.21, 0.026, 0.6), (0.095, 0.0125, 0.62), (0.042, 0.0056, 0.6), (0.018, 0.0024, 0.55)].iter().enumerate() {
            if size * 0.25 < cell {
                break;
            }
            let seed = k.seed ^ (161 + i as u32);
            // Joints wander a little, and blocks are never cubes.
            let w = Vec3::new(noise(q / size * 0.8, seed ^ 7), noise(q / size * 0.8, seed ^ 8), noise(q / size * 0.8, seed ^ 9)) * 0.34;
            let u = q / (*size * Vec3::new(1.0, 0.72, 1.35)) + w;
            let c = u.floor();
            // Rows shift against each other like brickwork.
            let u = u + Vec3::new(unit(hash3(c.y as i32, c.z as i32, 1, seed)), 0.0, unit(hash3(c.y as i32, 0, 2, seed)));
            let c = u.floor();
            let f = u - c - 0.5;
            // Worn rock has wider, softer steps.
            let soft = (0.05 + 0.20 * k.weathering * k.rounding.sqrt()).max(cell / size * 0.8).min(0.45);
            let val = |x: i32, y: i32, z: i32| {
                let h = hash3(c.x as i32 + x, c.y as i32 + y, c.z as i32 + z, seed);
                let v = ((unit(h) - keep) / (1.0 - keep)).max(0.0);
                let t = Vec3::new(unit(hash_u32(h ^ 1)) - 0.5, unit(hash_u32(h ^ 2)) - 0.5, unit(hash_u32(h ^ 3)) - 0.5);
                (v + 0.35 * t.dot(f - Vec3::new(x as f32, y as f32, z as f32)), h)
            };
            // Blend only next to a wall, so faces stay flat and edges stay crisp.
            let g = |v: f32| (v.signum() as i32, 0.5 * smoothstep(0.5 - soft * 0.5, 0.5, v.abs()));
            let (sx, sy, sz) = (g(f.x), g(f.y), g(f.z));
            let own = val(0, 0, 0);
            let mut v = own.0;
            if sx.1 + sy.1 + sz.1 > 0.0 {
                let e = |x: bool, y: bool, z: bool| val(if x { sx.0 } else { 0 }, if y { sy.0 } else { 0 }, if z { sz.0 } else { 0 }).0;
                let a = lerp(lerp(own.0, e(true, false, false), sx.1), lerp(e(false, true, false), e(true, true, false), sx.1), sy.1);
                let b = lerp(lerp(e(false, false, true), e(true, false, true), sx.1), lerp(e(false, true, true), e(true, true, true), sx.1), sy.1);
                v = lerp(a, b, sz.1);
            }
            let wear = if i > 1 { 1.0 - 0.55 * k.weathering } else { 1.0 };
            sum += v * amp * wear;
            if i == 1 {
                face = own.1;
            }
        }
        (sum * k.blockiness * 2.0 * (1.0 - k.polish), face)
    }

    fn layers(&self, p: Vec3, d: f32, cell: f32, age: f32) -> f32 {
        let k = &self.p;
        let s = self.bed(p);
        match k.kind {
            RockKind::Sandstone => {
                // Thin laminae stand out or recede by their hardness.
                let f = k.bedding * 3.2;
                let l = noise(Vec3::new(s * f, 0.0, 9.0), k.seed ^ 41) + 0.6 * noise(Vec3::new(s * f * 2.6, 3.0, 9.0), k.seed ^ 42);
                let fade = 0.55 + 0.45 * noise(p * 3.0, k.seed ^ 43);
                d + 0.011 * k.layer_contrast * l * fade * age * (1.0 - k.polish)
            }
            RockKind::Slate => {
                // Cleavage: sheets of uneven thickness, each broken back by its own amount.
                let warp = if self.solid.is_some() { 0.02 } else { 0.10 } * fbm(p * 1.6, 2, 0.7, k.seed ^ 44);
                let mut out = d;
                let mut slots = f32::MIN;
                // Splits open on broken edges. On a flat cleavage face they would only tear it into combs.
                // The normal is dear, so ask for it only beside an open split, and once.
                let mut edge = None;
                // Upright joints part the rock into columns, and each column broke back to other leaves. So no line runs on
                // across a joint.
                let across = |a: Vec3, o: u32| (p.dot(a) / 0.37 + 0.35 * noise(p * 1.9, k.seed ^ o) + 0.6 * noise(Vec3::new(s * 2.3, o as f32, 0.0), k.seed)).floor() as i32;
                let column = hash3(across(self.joints[0], 451), across(self.joints[2], 452), 0, k.seed) as i32;
                // Some bands split into paper, others stay one solid slab with a clean broken face.
                let fissile = 0.55 * noise(p * 2.7, k.seed ^ 454) + 0.30 * noise(p * 8.0, k.seed ^ 455);
                // A piece only falls out where the air can reach behind it. In the middle of a face it is held on all sides.
                let loose = lerp(0.12, 1.0, smoothstep(0.50, 0.60, self.air(p)));
                for (f, amp, seed, wide) in [(k.bedding * 1.1, if self.solid.is_some() { 0.016 } else { 0.050 }, 441, 0.62), (k.bedding * 2.9, 0.0100, 442, 0.23), (k.bedding * 9.0, 0.0036, 443, 0.11)] {
                    if 0.4 / f < cell {
                        break;
                    }
                    let col = if seed == 441 { 0 } else { hash3(column, seed as i32, 0, k.seed) };
                    let paper = if seed == 441 { 1.0 } else { 1.7 * smoothstep(-0.05, 0.40, 0.75 * noise(Vec3::new(s * k.bedding * 0.55, unit(col) * 40.0, 7.0), k.seed ^ 453) + fissile) };
                    let amp = amp * paper;
                    let q = s * f + unit(hash_u32(col ^ 3)) + warp * f * 0.12 + 0.8 * noise(Vec3::new(s * f * 0.4, 0.0, seed as f32), k.seed);
                    let i = q.floor();
                    let own = hash_u32(i as i32 as u32 ^ k.seed.wrapping_mul(31) ^ seed ^ col);
                    // Each sheet snaps along the joints, so it is missing in straight-sided pieces.
                    let piece = |a: Vec3, o: u32| (p.dot(a) / wide + 9.0 * unit(hash_u32(own ^ o)) + 0.10 * noise(p * 5.0, k.seed ^ o)).floor() as i32;
                    let snap = ((unit(hash3(piece(self.joints[0], 5), piece(self.joints[2], 6), own as i32, k.seed)) - 0.5) * 2.0).max(0.0);
                    let t = q - i;
                    let joint = smoothstep(0.0, 0.05, t.min(1.0 - t));
                    // Frost opens some of the splits. The gap is widest at the edge and closes inside the rock.
                    if k.splits * 0.011 > cell * 0.35 && seed != 443 {
                        let near = q.round();
                        let id = hash3(near as i32, seed as i32, 5, k.seed);
                        let most = k.splits * if seed == 441 { 0.011 } else { 0.005 };
                        let off = (q - near).abs() / f;
                        if off > most + cell * 2.0 || d < -self.core {
                        } else {
                        let run = noise(p * 2.6 + Vec3::splat(unit(id) * 50.0), k.seed ^ 48) + 0.9 * unit(hash_u32(id)) - 0.55;
                        let edge = *edge.get_or_insert_with(|| 1.0 - smoothstep(0.45, 0.75, self.broad_normal(p).dot(self.bed_normal).abs()));
                        let wide_open = most * edge * smoothstep(0.0, 0.5, run);
                        let reach = (wide_open * 11.0).min(self.core);
                        if wide_open > cell * 0.35 && d > -reach {
                            slots = slots.max(wide_open * (1.0 + d.min(0.0) / reach) - off);
                        }
                        }
                    }
                    out += amp * ((1.7 * unit(hash_u32(own)).powi(3) - 0.42) * 0.9 + 0.95 * snap * loose + 0.30 * (1.0 - joint)) * (0.3 + k.layer_contrast) * (1.0 - k.polish);
                }
                out.max(slots)
            }
            RockKind::Limestone => {
                // Rain dissolves pale rock into flutes and pans.
                let w = worley(p * 5.5 + noise(p * 4.0, k.seed ^ 45) * 0.5, k.seed ^ 46);
                let l = noise(Vec3::new(s * k.bedding * 2.0, 0.0, 2.0), k.seed ^ 47);
                d + age * (0.016 * k.pitting * smoothstep(0.5, 0.05, w.f1) + 0.008 * k.layer_contrast * l)
            }
            _ => d,
        }
    }

    /// Glacial scratches: long parallel grooves cut by stones frozen in moving ice. Returns depth.
    pub fn scratches(&self, p: Vec3, cell: f32) -> f32 {
        let k = &self.p;
        if k.scratches <= 0.0 {
            return 0.0;
        }
        let mm = 0.001 / self.scale;
        let face = self.air(p); // hollows stay untouched
        let reach = smoothstep(0.40, 0.52, face);
        let (mut total, cross, run) = (0.0, p.dot(self.scratch_side) + 0.35 * p.y, p.dot(self.scratch_dir));
        for (i, (gap, width)) in [(60.0, 9.0), (22.0, 3.2), (9.0, 1.4)].iter().enumerate() {
            let (gap, width) = (gap * mm, width * mm);
            if width * 1.5 < cell {
                break;
            }
            let drift = 0.05 * noise(Vec3::new(run * 0.6, cross * 0.8, i as f32), k.seed ^ 61);
            let c = cross + drift;
            let lane = (c / gap).floor();
            for o in -1..=1 {
                let l = lane + o as f32;
                let id = hash3(l as i32, i as i32, 0, k.seed ^ 62);
                let slant = (unit(id ^ 0x77) - 0.5) * 0.12;
                let len = 0.25 + 0.9 * unit(hash_u32(id));
                let x = run / len + unit(hash_u32(id ^ 3)) * 7.0;
                let part = hash_u32(id ^ (x.floor() as i32 as u32));
                if unit(part) > 0.25 + 0.75 * k.scratches {
                    continue;
                }
                let t = x - x.floor();
                let fade = smoothstep(0.0, 0.25, t) * smoothstep(1.0, 0.8, t);
                let mid = (l + 0.15 + 0.7 * unit(hash_u32(part ^ 5))) * gap + slant * (t - 0.5) * len;
                let w = width * (0.5 + unit(hash_u32(part ^ 6)));
                let u = (c - mid).abs() / w;
                if u < 1.6 {
                    // A groove with small ridges thrown up beside it.
                    let cut = (1.0 - u * u).max(0.0) - 0.22 * (-(u - 1.15).powi(2) * 18.0).exp();
                    total += cut * w * 0.32 * fade;
                }
            }
        }
        // The field grows inside the rock's air side, so a groove is a positive offset.
        -total * reach * k.scratch_depth * 2.0
    }

    pub fn gradient(&self, p: Vec3, e: f32, cell: f32) -> Vec3 {
        // Four taps on a tetrahedron.
        let (a, b, c, d) = (Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::ONE);
        (a * self.eval(p + a * e, cell) + b * self.eval(p + b * e, cell) + c * self.eval(p + c * e, cell) + d * self.eval(p + d * e, cell)) / (4.0 * e)
    }
    /// Which way the rock faces here, from the weathering grid alone. Far cheaper than `coarse_normal`, and rougher.
    fn broad_normal(&self, p: Vec3) -> Vec3 {
        let (a, e) = (Vec3::new(1.0, -1.0, -1.0), 0.02);
        [a, Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::ONE].iter().map(|t| *t * self.smooth(&self.phi, p + *t * e)).sum::<Vec3>().normalize_or(Vec3::Y)
    }
    pub fn coarse_normal(&self, p: Vec3) -> Vec3 {
        self.normal_with(p, &self.chops)
    }
    pub(super) fn normal_with(&self, p: Vec3, chops: &[Cell]) -> Vec3 {
        let distance = |at| self.coarse_with(at, chops);
        let e = 2.0 * EXT / self.n as f32;
        let (a, b, c, d) = (Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::ONE);
        (a * distance(p + a * e) + b * distance(p + b * e) + c * distance(p + c * e) + d * distance(p + d * e)).normalize_or(Vec3::Y)
    }
    /// Share of the sky a point can see through the rock itself. Goes to the occlusion channel only.
    pub fn sky(&self, p: Vec3, n: Vec3) -> f32 {
        let (u, v) = basis(n);
        let mut sum = 0.0;
        let mut w = 0.0;
        for (i, dir) in [n, (n + u).normalize(), (n - u).normalize(), (n + v).normalize(), (n - v).normalize()].iter().enumerate() {
            let k = if i == 0 { 1.0 } else { 0.7 };
            let mut open = 1f32;
            let mut t = 0.03;
            while t < 0.5 {
                open = open.min(0.5 + 0.5 * self.coarse(p + *dir * t) / (t * 0.55));
                t *= 1.8;
            }
            sum += open.clamp(0.0, 1.0) * k;
            w += k;
        }
        sum / w
    }
}

/// Rain falls on every spot and runs to its lower neighbours. Counts how much passes through.
fn rain(phi: &[f32], n: usize, h: f32) -> Vec<f32> {
    let mut skin: Vec<u32> = (0..phi.len() as u32).filter(|o| phi[*o as usize].abs() < h * 1.1).collect();
    skin.sort_by_key(|o| (std::cmp::Reverse(*o as usize / n % n), *o));
    let mut water = vec![0f32; phi.len()];
    for o in skin {
        let o = o as usize;
        let (x, y, z) = (o % n, o / n % n, o / (n * n));
        if x < 2 || y < 2 || z < 2 || x + 2 >= n || y + 2 >= n || z + 2 >= n {
            continue;
        }
        let up = (phi[o + n] - phi[o - n]) / (2.0 * h);
        water[o] += up.max(0.0);
        // Same level first towards the steepest drop, then straight down.
        let mut out = [(0usize, 0f32); 9];
        let mut sum = 0.0;
        for (i, slot) in out.iter_mut().enumerate() {
            let (dx, dz) = (i % 3, i / 3);
            let q = o - n + dx - 1 + dz * n * n - n * n;
            if phi[q].abs() < h * 1.1 {
                let w = if dx == 1 && dz == 1 { 2.0 } else { 1.0 };
                *slot = (q, w);
                sum += w;
            }
        }
        if sum > 0.0 {
            for (q, w) in out {
                if w > 0.0 {
                    water[q] += water[o] * w / sum;
                }
            }
        }
    }
    let most = 0.35 / h;
    let v: Vec<f32> = water.iter().map(|w| (w / most).min(1.5).sqrt()).collect();
    // Spread along the skin so lookups between voxels stay smooth.
    let b = blur(&v, n, 1);
    let m = blur(&phi.iter().map(|d| (d.abs() < h * 1.1) as u32 as f32).collect::<Vec<_>>(), n, 1);
    b.iter().zip(m).map(|(a, m)| (a / m.max(0.08)).min(1.0)).collect()
}

/// Height through the layers, gently folded.
pub fn bed_coord(p: Vec3, n: Vec3, seed: u32) -> f32 {
    p.dot(n) + 0.05 * noise(p * 1.3, seed ^ 71) + 0.012 * noise(p * 5.0, seed ^ 72)
}

/// The rock rolls downhill until its weight sits over its base. Returns the turn and a scale that keeps it in the box.
fn rest_pose(phi: &[f32], n: usize, h: f32) -> (glam::Mat3, f32) {
    let at = |o: usize| Vec3::new((o % n) as f32, (o / n % n) as f32, (o / (n * n)) as f32) * h - EXT;
    let (mut com, mut m) = (Vec3::ZERO, 0.0);
    let mut skin = vec![];
    for (o, d) in phi.iter().enumerate() {
        if *d < 0.0 {
            com += at(o);
            m += 1.0;
            if *d > -h * 1.2 {
                skin.push(at(o));
            }
        }
    }
    if m == 0.0 {
        return (glam::Mat3::IDENTITY, 1.0);
    }
    com /= m;
    // Thin the skin: only outer points can touch the ground.
    let far = skin.iter().fold(0f32, |a, p| a.max(p.distance(com)));
    skin.retain(|p| p.distance(com) > far * 0.35);
    let step = (skin.len() / 9000).max(1);
    let pts: Vec<Vec3> = skin.iter().step_by(step).map(|p| *p - com).collect();
    let roll = |start: Vec3| {
        let mut down = start;
        let (mut best, mut best_h) = (down, f32::MAX);
        for i in 0..70 {
            let (mut hi, mut low) = (f32::MIN, Vec3::ZERO);
            for p in &pts {
                let d = down.dot(*p);
                if d > hi {
                    hi = d;
                    low = *p;
                }
            }
            if hi < best_h {
                best_h = hi;
                best = down;
            }
            // The contact point pushes; the rock turns to lower its weight.
            let pull = low - down * low.dot(down);
            down = (down - pull * 0.45 / (1.0 + i as f32 * 0.12)).normalize();
        }
        (best, best_h)
    };
    // It was knocked about on the way, so try a few starts and keep the deepest rest near the first.
    let starts = [Vec3::NEG_Y, Vec3::new(0.6, -0.8, 0.0), Vec3::new(-0.6, -0.8, 0.0), Vec3::new(0.0, -0.8, 0.6), Vec3::new(0.0, -0.8, -0.6), Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z];
    let (best, _) = starts.par_iter().map(|s| roll(*s)).collect::<Vec<_>>().into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let turn = glam::Mat3::from_quat(glam::Quat::from_rotation_arc(best, Vec3::NEG_Y));
    let big = skin.iter().fold(0f32, |a, p| a.max((turn * *p).abs().max_element()));
    (turn, (1.12 / big.max(0.1)).min(1.3))
}

/// Joint-bounded blocks fall out at edges. What stays is a step with faces parallel to the joint sets.
fn ledge(p: &RockParams, count: u32, phi: &mut [f32], n: usize, h: f32, axes: &[Vec3; 3], rng: &mut Rng) {
    let at = |i: usize| -EXT + i as f32 * h;
    let (mut occ, mut air);
    air = vec![];
    for i in 0..count {
        if i % 4 == 0 {
            occ = phi.par_iter().map(|d| (d / h + 0.5).clamp(0.0, 1.0)).collect::<Vec<f32>>();
            air = blur(&occ, n, 5);
        }
        let edges: Vec<usize> = (0..phi.len()).filter(|&o| phi[o] < 0.0 && phi[o] > -h * 1.2 && air[o] > 0.60).collect();
        if edges.is_empty() {
            return;
        }
        let o = edges[rng.int(edges.len())];
        let c = Vec3::new(at(o % n), at(o / n % n), at(o / (n * n)));
        let (x, y, z) = (o % n, o / n % n, o / (n * n));
        if x < 2 || y < 2 || z < 2 || x + 2 >= n || y + 2 >= n || z + 2 >= n {
            continue;
        }
        let out = Vec3::new(air[o + 1] - air[o - 1], air[o + n] - air[o - n], air[o + n * n] - air[o - n * n]).normalize_or(Vec3::Y);
        let mut order = [0, 1, 2];
        order.sort_by(|a, b| axes[*b].dot(out).abs().total_cmp(&axes[*a].dot(out).abs()));
        let size = p.ledge_size * rng.log_normal(0.42, 0.6);
        // Two joints make a step along an edge; the third closes one end.
        let faces: Vec<(Vec3, f32, u32)> = order
            .iter()
            .enumerate()
            .map(|(i, a)| {
                let s = if axes[*a].dot(out) < 0.0 { -1.0 } else { 1.0 };
                let nrm = rng.fisher(axes[*a] * s, lerp(18.0, 220.0, p.joint_order));
                let deep = if i < 2 { size * rng.range(0.25, 1.0) } else { size * rng.range(0.4, 2.6) };
                (nrm, nrm.dot(c) - deep * if i < 2 { 0.7 } else { 1.0 }, rng.u32())
            })
            .collect();
        phi.par_chunks_mut(n * n).enumerate().for_each(|(z, sl)| {
            for y in 0..n {
                for x in 0..n {
                    let q = Vec3::new(at(x), at(y), at(z));
                    let mut d = f32::MAX;
                    for (nrm, off, seed) in &faces {
                        d = d.min(nrm.dot(q) - off + 0.05 * p.face_roughness * fbm(q * 2.7, 3, 0.8, *seed));
                    }
                    let v = &mut sl[y * n + x];
                    *v = v.max(d);
                }
            }
        });
    }
    redistance(phi, n, h);
}

/// Impacts knock flakes off proud edges. Each scar is a shallow shell-shaped hollow, as Hertz cones leave.
fn chip(p: &RockParams, phi: &mut [f32], age: &mut [f32], n: usize, h: f32, radius: f32, rng: &mut Rng, fresh: f32) -> usize {
    let occ: Vec<f32> = phi.par_iter().map(|d| (d / h + 0.5).clamp(0.0, 1.0)).collect();
    let air = blur(&occ, n, ((radius / h) as usize).clamp(3, 9));
    let mut edges: Vec<(usize, f32)> = (0..phi.len()).filter(|&o| phi[o] < 0.0 && phi[o] > -h * 1.2 && air[o] > 0.56).map(|o| (o, air[o])).collect();
    if edges.is_empty() {
        return 0;
    }
    edges.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    let at = |i: usize| -EXT + i as f32 * h;
    let pick = |rng: &mut Rng| {
        let k = (rng.f().powf(1.6) * edges.len() as f32) as usize;
        let o = edges[k.min(edges.len() - 1)].0;
        (o, Vec3::new(at(o % n), at(o / n % n), at(o / (n * n))))
    };
    let mut done = 0;
    for _ in 0..p.chips.min(80) {
        let (o, c) = pick(rng);
        let (x, y, z) = (o % n, o / n % n, o / (n * n));
        if x < 2 || y < 2 || z < 2 || x + 2 >= n || y + 2 >= n || z + 2 >= n {
            continue;
        }
        let out = Vec3::new(air[o + 1] - air[o - 1], air[o + n] - air[o - n], air[o + n * n] - air[o - n * n]).normalize_or(Vec3::Y);
        let dir = (out + rng.dir() * 0.55).normalize();
        let size = p.chip_size * rng.log_normal(0.30, 0.55);
        let depth = size * rng.range(0.10, 0.24);
        // A sphere of this radius leaves a scar `size` wide and `depth` deep.
        let rad = (size * size * 0.25 + depth * depth) / (2.0 * depth);
        let center = c + dir * (rad - depth);
        let seed = rng.u32();
        let reach = size * 0.9;
        let (lo, hi) = ((c - reach + EXT) / h, (c + reach + EXT) / h);
        let r = |v: f32| (v.max(0.0) as usize).min(n - 1);
        for z in r(lo.z)..=r(hi.z) {
            for y in r(lo.y)..=r(hi.y) {
                for x in r(lo.x)..=r(hi.x) {
                    let q = Vec3::new(at(x), at(y), at(z));
                    let wob = 0.10 * depth * noise(q * 6.0 / size.max(0.1), seed) + 0.03 * depth * ((q.distance(c) / size) * 40.0).sin();
                    let cut = rad - q.distance(center) + wob;
                    let o = (z * n + y) * n + x;
                    if cut > phi[o] - h {
                        let a = smoothstep(-h, h, cut - phi[o]);
                        age[o] = lerp(age[o], 1.0 - fresh, a);
                    }
                    if cut > phi[o] {
                        phi[o] = cut;
                    }
                }
            }
        }
        done += 1;
    }
    redistance(phi, n, h);
    done
}
