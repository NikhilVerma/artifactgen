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
                // A ray through a shared corner can round just past both segments.
                let u = (a - center).perp_dot(dir) / det;
                let r = (a - center).perp_dot(b - a) / det;
                (r > 0.0 && (-0.0001..=1.0001).contains(&u)).then_some(r)
            })
            .min_by(f32::total_cmp)
    }
}

/// Fits roots to a single trunk in mesh coordinates. Supply terrain height in those coordinates.
/// Reach is the maximum horizontal distance from the centre of the ground cut, including root width.
/// Missing directions are recessed. Returns None without a usable section or room for roots.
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

// A horizontal ring for each step down the bark. The last column repeats the UV seam.
const SIDES: usize = 144;
const ROWS: usize = 28;

struct Buttress {
    angle: f32,
    strength: f32,
    width: f32,
    bend: f32,
}
impl Buttress {
    fn profile(&self, angle: f32, t: f32) -> f32 {
        let bend = self.bend * t * t;
        let delta = angle - self.angle - bend;
        let d = delta.sin().atan2(delta.cos());
        // The broad base stops early. Only the two narrow ridges continue out over
        // the ground, so the fork leaves a hollow between the two toes.
        let w = self.width * (0.46 + 0.46 * t);
        let broad = 0.68 * (-0.5 * (d / w).powi(2)).exp();
        let tip = 0.41 * (-0.5 * (d / 0.087).powi(2)).exp();
        let branch = if self.strength > 0.75 {
            let b = d + self.bend.signum() * 0.32 * smoothstep(0.43, 0.95, t);
            0.59 * (-0.5 * (b / 0.076).powi(2)).exp()
        } else {
            0.0
        };
        self.strength * (broad + (tip + branch) * t.powi(3))
    }
}

fn flare(
    center: Vec2,
    ground: &impl Fn(f32, f32) -> f32,
    reach: f32,
    seed: u32,
    rise: f32,
    edges: impl Fn(Vec2) -> Option<[f32; 3]>,
) -> MeshData {
    let mut rng = Rng::new(seed as u64 ^ 0x2007);
    let count = 6 + rng.int(3);
    let phase = rng.range(0.0, TAU);
    let roots: Vec<_> = (0..count)
        .map(|i| Buttress {
            angle: phase + (i as f32 + rng.range(-0.28, 0.28)) * TAU / count as f32,
            strength: if i == 0 {
                1.0
            } else if i == count / 2 {
                0.85
            } else {
                rng.range(0.26, 0.7)
            },
            width: rng.range(0.16, 0.26),
            bend: rng.range(-0.30, 0.30),
        })
        .collect();
    let mut m = MeshData::default();
    let height = ground(center.x, center.y);
    let mut sections: Vec<_> = (0..SIDES).map(|i| edges(Vec2::from_angle(TAU * i as f32 / SIDES as f32))).collect();
    let Some(nearest) = sections.iter().flatten().map(|r| r[0]).min_by(f32::total_cmp) else { return m };
    if nearest >= reach {
        return m;
    }
    // Bridge holes in a partial scan gradually. A jump to the axis at a single
    // missing ray gives a vertical slit even after the two caps are added.
    let known: Vec<_> = sections.iter().enumerate().filter_map(|(i, s)| s.map(|r| (i, r))).collect();
    for (&(a, left), &(b, right)) in known.iter().zip(known.iter().cycle().skip(1)) {
        let span = if b > a { b - a } else { SIDES + b - a };
        for step in 1..span {
            let t = step as f32 / span as f32;
            let inset = 1.0 - 0.25 * (std::f32::consts::PI * t).sin();
            sections[(a + step) % SIDES] = Some([0, 1, 2].map(|k| lerp(left[k], right[k], t) * inset));
        }
    }
    let repeats = (nearest * TAU).round().max(1.0);
    let index = |j: usize, i: usize| j * (SIDES + 1) + i;
    let mut toes = [(0.0, 0.0); SIDES];
    for j in 0..=ROWS {
        let t = j as f32 / ROWS as f32;
        for i in 0..=SIDES {
            let angle = TAU * (i % SIDES) as f32 / SIDES as f32;
            let dir = Vec2::from_angle(angle);
            let [foot, mid, top] = sections[i % SIDES].unwrap();
            let terrain = |r: f32| {
                let q = center + dir * r;
                ground(q.x, q.y) - height
            };
            let bark = |y: f32| {
                let u = y / rise * 2.0;
                if u < 1.0 { lerp(foot, mid, u) } else { lerp(mid, top, u - 1.0) }
            };
            // Locate the toe on this ray, including the extra width downhill on a cone.
            if j == 0 && i < SIDES {
                let mut toe = foot;
                for _ in 0..4 {
                    toe = bark(terrain(toe)).clamp(foot * 0.45, foot * 1.6)
                }
                toes[i] = (toe, terrain(toe));
            }
            let (toe, floor) = toes[i % SIDES];
            let y = lerp(rise, floor - rise * 0.032, t);
            let body = bark(y);
            let mut ridges = 0.0;
            let mut drift = 0.0;
            for root in &roots {
                let weight = root.profile(angle, t);
                ridges += weight;
                drift += weight * root.bend;
            }
            let room = (reach - toe).max(0.0).min(foot * 1.25);
            let bulge = room * (0.07 + 0.92 * ridges) * t * t * (2.35 - 1.35 * t);
            let radius = (body + bulge - top * 0.0007).clamp(0.001 * reach.min(1.0), reach);
            let y = y + (terrain(radius) - floor) * smoothstep(0.25, 1.0, t);
            let p = at(center + dir * radius, height + y);
            let v = if j == 0 {
                -rise
            } else {
                let prev = index(j - 1, i);
                m.uv[prev].y + p.distance(m.pos[prev])
            };
            m.push(
                p,
                Vec3::ZERO,
                Vec2::new(repeats * (i as f32 / SIDES as f32 - 0.5 * drift * t * t / TAU), v),
                Default::default(),
                Vec2::Y,
            );
        }
    }
    for j in 0..=ROWS {
        for i in 0..=SIDES {
            let a = index(j, i);
            let tangent = (m.pos[index(j, (i + 1) % SIDES)] - m.pos[index(j, (i + SIDES - 1) % SIDES)]).normalize();
            let down = m.pos[index((j + 1).min(ROWS), i)] - m.pos[index(j.saturating_sub(1), i)];
            m.nrm[a] = tangent.cross(down).normalize();
            m.tan[a] = tangent.extend(1.0);
            if j < ROWS && i < SIDES {
                let (a, b) = (a as u32, index(j + 1, i) as u32);
                m.idx.extend([a, a + 1, b + 1, a, b + 1, b]);
            }
        }
    }
    // Close both rings inside the bark and beneath the soil, with separate cap normals.
    for j in [0, ROWS] {
        let normal = if j == 0 { Vec3::Y } else { -Vec3::Y };
        let hub =
            m.push(at(center, height + if j == 0 { rise * 0.98 } else { -rise * 0.1 }), normal, Vec2::ZERO, Vec3::X.extend(1.0), Vec2::Y);
        for i in 0..SIDES {
            let p = m.pos[index(j, i)];
            m.push(p, normal, horizontal(p), Vec3::X.extend(1.0), Vec2::Y);
            let a = hub + 1 + i as u32;
            let b = hub + 1 + ((i + 1) % SIDES) as u32;
            if j == 0 { m.idx.extend([hub, b, a]) } else { m.idx.extend([hub, a, b]) }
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
