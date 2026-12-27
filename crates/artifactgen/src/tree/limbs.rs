//! Loose parts for an existing trunk. Use its bark sheet at one metre per tile.
use super::*;
use std::f32::consts::TAU;

fn horizontal(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}
fn at(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

// Keep the segments, including the diagonal splits of coarse quads. No closed contour required.
struct Cut(Vec<(Vec2, Vec2)>);
impl Cut {
    fn new(mesh: &MeshData, y: f32) -> Option<Self> {
        let mut segments = Vec::new();
        for tri in mesh.idx.chunks_exact(3) {
            let mut first = None;
            for k in 0..3 {
                let a = *mesh.pos.get(tri[k] as usize)?;
                let b = *mesh.pos.get(tri[(k + 1) % 3] as usize)?;
                if (a.y > y) == (b.y > y) {
                    continue;
                }
                let p = horizontal(a.lerp(b, (y - a.y) / (b.y - a.y)));
                if let Some(q) = first {
                    if p != q {
                        segments.push((q, p))
                    }
                }
                first = Some(p);
            }
        }
        (!segments.is_empty()).then_some(Self(segments))
    }
    fn bounds(&self) -> (Vec2, Vec2) {
        self.0.iter().fold((Vec2::MAX, Vec2::MIN), |(lo, hi), &(a, b)| (lo.min(a).min(b), hi.max(a).max(b)))
    }
    fn edge(&self, center: Vec2, dir: Vec2) -> Option<f32> {
        self.0
            .iter()
            .filter_map(|&(a, b)| {
                let det = dir.perp_dot(b - a);
                let u = (a - center).perp_dot(dir) / det;
                let r = (a - center).perp_dot(b - a) / det;
                (r > 0.0 && (0.0..=1.0).contains(&u)).then_some(r)
            })
            .min_by(f32::total_cmp)
    }
}

/// Fits roots to a single trunk in mesh coordinates. Supply terrain height in those coordinates.
/// Reach is the maximum horizontal distance from the centre of the ground cut, including root width.
/// Missing directions are skipped. Returns None without a usable section or room for roots.
pub fn root_flare_on(trunk: &MeshData, ground: impl Fn(f32, f32) -> f32, reach: f32, seed: u32) -> Option<MeshData> {
    let (lo, hi) = trunk.bounds();
    if hi.y <= lo.y || !reach.is_finite() || reach <= 0.0 {
        return None;
    }
    // Refine the estimate at the foot so a leaning crown cannot shift the origin uphill.
    let mut center = horizontal((lo + hi) * 0.5);
    let mut y = ground(center.x, center.y);
    for _ in 0..3 {
        let (a, b) = Cut::new(trunk, y.max(lo.y))?.bounds();
        center = (a + b) * 0.5;
        y = ground(center.x, center.y);
    }
    let base = Cut::new(trunk, y)?;
    let (a, b) = base.bounds();
    center = (a + b) * 0.5;
    let radius = (b - a).min_element() * 0.5;
    let rise = (radius * 0.85).min((hi.y - y) * 0.95);
    if rise <= 0.0 {
        return None;
    }
    let mid = Cut::new(trunk, y + rise * 0.5)?;
    let top = Cut::new(trunk, y + rise)?;
    let m = flare(center, &ground, reach, seed, rise, |d| Some([base.edge(center, d)?, mid.edge(center, d)?, top.edge(center, d)?]));
    (!m.idx.is_empty()).then_some(m)
}

/// Closed roots for a round upright trunk centred at the origin on flat ground. Reach is measured
/// from the centre (at least 1.5 radii). For taper, lean, uneven ground or a strict limit use [root_flare_on].
pub fn root_flare(trunk_width: f32, reach: f32, seed: u32) -> MeshData {
    let r = (trunk_width * 0.5).max(0.02);
    flare(Vec2::ZERO, &|_, _| 0.0, reach.max(1.5 * r), seed, 1.45 * r, |_| Some([r; 3]))
}

const SIDES: usize = 12;
const ROWS: usize = 16;
fn flare(
    center: Vec2,
    ground: &impl Fn(f32, f32) -> f32,
    reach: f32,
    seed: u32,
    rise: f32,
    edges: impl Fn(Vec2) -> Option<[f32; 3]>,
) -> MeshData {
    let mut rng = Rng::new(seed as u64 ^ 0x2007);
    let mut m = MeshData::default();
    let count = 5 + rng.int(3);
    for i in 0..count {
        let dir = Vec2::from_angle((i as f32 + rng.range(-0.24, 0.24)) * TAU / count as f32);
        let side = -dir.perp();
        let Some([foot, mid, top]) = edges(dir) else { continue };
        if foot >= reach {
            continue;
        }
        let neck = foot.min(mid).min(top);
        let start = neck * 0.68;
        let width = neck * rng.range(0.27, 0.41);
        let bend = rng.range(-0.7, 0.7) * width;
        let end = foot + (reach - foot) * rng.range(0.68, 1.0);
        let ceiling = ground(center.x, center.y) + rise * rng.range(0.85, 1.0);
        let origin = center + dir * start;
        let high = (ceiling - ground(origin.x, origin.y) - width * 0.84).max(0.0);
        let first = m.pos.len();
        let mut v = 0.0;
        // Vertical sections keep the underside buried even where the ridge drops steeply.
        let mut prev = Vec3::ZERO;
        for j in 0..=ROWS {
            let t = j as f32 / ROWS as f32;
            let w = width * (1.0 - 0.87 * t);
            let offset = bend * (t * 4.0).sin() * t;
            let limit = (reach.powi(2) - (offset.abs() + w).powi(2)).sqrt();
            let dist = lerp(start, end, t).min(limit);
            let p = center + dir * dist + side * offset;
            let crest = high * (1.0 - t).powi(2) + w * (0.84 - 1.15 * smoothstep(0.68, 1.0, t));
            let ridge = at(p, ground(p.x, p.y) + crest);
            if j > 0 {
                v += ridge.distance(prev)
            }
            prev = ridge;
            for k in 0..=SIDES {
                let u = k as f32 / SIDES as f32;
                let (s, c) = (TAU * ((k % SIDES) as f32 / SIDES as f32)).sin_cos();
                let q = p + side * (w * c);
                let h = lerp(-w * 0.8, crest, (1.0 + s) * 0.5);
                m.push(
                    at(q, ground(q.x, q.y) + h),
                    Vec3::ZERO,
                    Vec2::new(u * (width * TAU).round().max(1.0), v),
                    Default::default(),
                    Vec2::Y,
                );
            }
        }
        let index = |j, k| first + j * (SIDES + 1) + k;
        for j in 0..=ROWS {
            for k in 0..=SIDES {
                let a = index(j, k);
                let tangent = (m.pos[index(j, (k + 1) % SIDES)] - m.pos[index(j, (k + SIDES - 1) % SIDES)]).normalize();
                let along = m.pos[index((j + 1).min(ROWS), k)] - m.pos[index(j.saturating_sub(1), k)];
                m.nrm[a] = tangent.cross(along).normalize();
                m.tan[a] = tangent.extend(1.0);
                if j < ROWS && k < SIDES {
                    let (a, b) = (a as u32, index(j + 1, k) as u32);
                    m.idx.extend([a, a + 1, b + 1, a, b + 1, b]);
                }
            }
        }
        for j in [0, ROWS] {
            let normal = at(dir, 0.0) * if j == 0 { -1.0 } else { 1.0 };
            let base = m.pos.len() as u32;
            for k in 0..SIDES {
                let a = index(j, k);
                m.push(m.pos[a], normal, m.uv[a], at(side, 0.0).extend(1.0), Vec2::Y);
            }
            for k in 1..SIDES as u32 - 1 {
                if j == 0 { m.idx.extend([base, base + k + 1, base + k]) } else { m.idx.extend([base, base + k, base + k + 1]) }
            }
        }
    }
    m
}

/// A snapped limb from z = 0 to z = length, splinters included. Embed the base in the trunk.
/// Use [broken_limb_parts] to give the exposed wood its own material.
pub fn broken_limb(width: f32, length: f32, seed: u32) -> MeshData {
    broken_limb_parts(width, length, seed).0
}

/// As [broken_limb], plus the range in mesh.idx for exposed wood. All earlier indices are bark.
pub fn broken_limb_parts(width: f32, length: f32, seed: u32) -> (MeshData, std::ops::Range<usize>) {
    let mut rng = Rng::new(seed as u64 ^ 0x11b0);
    let r = (width * 0.5).max(0.005);
    let length = length.max(0.0001);
    let rows = ((length / r / 1.5) as usize).clamp(4, 24);
    let mut p = Vec3::ZERO;
    let mut d = Vec3::Z;
    let pts: Vec<_> = (0..=rows)
        .map(|k| {
            let t = k as f32 / rows as f32;
            if k > 0 {
                if k > 1 {
                    d = (d + rng.dir() * (0.14_f32.min(length / r / rows as f32 * 0.3))).normalize()
                }
                p += d * length / rows as f32;
            }
            (p, r * (lerp(1.0, 0.8, t) + 0.35 * (-t * length / r * 0.9).exp()))
        })
        .collect();
    let mut m = MeshData::default();
    let start = tube(
        &mut m,
        &Tube {
            pts: &pts,
            sides: 14,
            tile: Vec2::ONE,
            round: (TAU * r).round().max(1.0),
            swell: &|_, _| 1.0,
            give: &|_| 0.0,
            torn: Some(seed),
        },
    );
    let scale = length / m.bounds().1.z;
    for ((p, n), t) in m.pos.iter_mut().zip(&mut m.nrm).zip(&mut m.tan) {
        p.z *= scale;
        n.z /= scale;
        *n = n.normalize();
        t.z *= scale;
        *t = t.truncate().normalize().extend(t.w);
    }
    // Adjacent splinters can differ by several radii. Their sharp facets cannot share
    // radial bark normals, especially on the short side of the diagonal.
    for i in (start..m.idx.len()).step_by(3) {
        let ids = [0, 1, 2].map(|k| m.idx[i + k] as usize);
        let [a, b, c] = ids.map(|v| m.pos[v]);
        let n = (b - a).cross(c - a).normalize();
        for (k, v) in ids.into_iter().enumerate() {
            let t = m.tan[v].truncate();
            let tangent = (t - n * t.dot(n)).normalize_or(basis(n).0);
            m.idx[i + k] = m.push(m.pos[v], n, m.uv[v], tangent.extend(m.tan[v].w), m.aux[v]);
        }
    }
    let end = m.idx.len();
    (m, start..end)
}
