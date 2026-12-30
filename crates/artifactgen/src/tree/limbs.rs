//! Loose parts for an existing trunk. Use a repeating bark sheet at one metre
//! per tile. For a living pine, use `generate_sheet(&tree.bark.params)` here.
//! Its tree atlas has separate colours for the lower and upper stem.
use super::*;
use std::f32::consts::{PI, TAU};

fn horizontal(p: Vec3) -> Vec2 {
    Vec2::new(p.x, p.z)
}
fn at(p: Vec2, y: f32) -> Vec3 {
    Vec3::new(p.x, y, p.y)
}

/// Where a level plane meets a mesh: loose segments, each with the bark normal at its ends.
struct Cut(Vec<[(Vec2, Vec3); 2]>);
impl Cut {
    fn new(mesh: &MeshData, y: f32) -> Option<Self> {
        let normal = |i: u32| mesh.nrm.get(i as usize).copied().unwrap_or(Vec3::ZERO);
        let mut segments = Vec::new();
        for tri in mesh.idx.chunks_exact(3) {
            let mut ends = [None; 2];
            for k in 0..3 {
                let (i, j) = (tri[k], tri[(k + 1) % 3]);
                let (a, b) = (*mesh.pos.get(i as usize)?, *mesh.pos.get(j as usize)?);
                let up = b.y > y;
                if (a.y > y) == up {
                    continue;
                }
                // Always from the low corner, so both triangles of an edge get the same point to the last bit.
                let (i, j, a, b) = if up { (i, j, a, b) } else { (j, i, b, a) };
                let t = (y - a.y) / (b.y - a.y);
                ends[up as usize] = Some((horizontal(a.lerp(b, t)), normal(i).lerp(normal(j), t)));
            }
            if let [Some(a), Some(b)] = ends {
                if a.0.is_finite() && b.0.is_finite() {
                    segments.push([a, b])
                }
            }
        }
        (!segments.is_empty()).then_some(Self(segments))
    }
    fn center(&self) -> Vec2 {
        middle(self.0.iter().flatten().map(|e| e.0))
    }
    /// Distance to the outside of the stem around `center`, and the bark normal there. A hollow stem
    /// gives its outer wall, crossing stems their joint outline. Another stem further out is left alone.
    fn edge(&self, center: Vec2, dir: Vec2) -> Option<(f32, Vec3)> {
        let mut hits: Vec<(f32, i32, Vec3)> = self
            .0
            .iter()
            .filter_map(|&[(a, na), (b, nb)]| {
                let (sa, sb) = (dir.perp_dot(a - center), dir.perp_dot(b - center));
                if (sa > 0.0) == (sb > 0.0) {
                    return None;
                }
                let t = sa / (sa - sb);
                let r = dir.dot(a.lerp(b, t) - center);
                (r > 0.0).then_some((r, if sa > 0.0 { 1 } else { -1 }, na.lerp(nb, t)))
            })
            .collect();
        hits.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The last wall leads out, whichever way the mesh is wound.
        let &(far, out, n) = hits.last()?;
        let mut depth: i32 = hits.iter().map(|h| h.1 * out).sum();
        for &(r, side, n) in &hits {
            depth -= side * out;
            if depth == 0 && side == out {
                return Some((r, n));
            }
        }
        Some((far, n))
    }
    /// Moves the centre to the middle of the one stem around it. None when too little bark surrounds it.
    fn stem(&self, mut center: Vec2) -> Option<(Vec2, f32)> {
        let mut seen = 0;
        let mut width = 0.0;
        for _ in 0..4 {
            let hits: Vec<_> = (0..64)
                .filter_map(|i| {
                    let dir = Vec2::from_angle(TAU * i as f32 / 64.0);
                    self.edge(center, dir).map(|e| center + dir * e.0)
                })
                .collect();
            seen = hits.len();
            if seen == 0 {
                return None;
            }
            center = middle(hits.iter().copied());
            width = hits.iter().map(|p| p.distance(center)).fold(f32::MAX, f32::min);
        }
        (seen >= 48).then_some((center, width))
    }
}
fn middle(points: impl Iterator<Item = Vec2>) -> Vec2 {
    let (lo, hi) = points.fold((Vec2::MAX, Vec2::MIN), |(lo, hi), p| (lo.min(p), hi.max(p)));
    (lo + hi) * 0.5
}

#[derive(Clone, Debug)]
pub struct RootParams {
    /// No root goes further than this from the centre of the trunk at the ground, measured level, in metres.
    pub reach: f32,
    pub seed: u32,
    /// Most triangles for the finest level. Each next level has a quarter, but never fewer than 96.
    pub triangles: u32,
    pub lods: u32,
}
impl Default for RootParams {
    fn default() -> Self {
        RootParams { reach: 1.0, seed: 1, triangles: 2000, lods: 3 }
    }
}

/// Fits roots to a trunk in mesh coordinates, finest level first. Supply terrain height in those
/// coordinates. The trunk may end a little above the ground. Roots stop at a ledge, a wall or a hole
/// (a height that is not finite). Returns None when no single stem stands there, or the reach ends
/// inside it. Pass two stems that stand apart one at a time.
pub fn root_flare_on(trunk: &MeshData, ground: impl Fn(f32, f32) -> f32, p: &RootParams) -> Option<Vec<MeshData>> {
    let (lo, hi) = trunk.bounds();
    if hi.y <= lo.y || !p.reach.is_finite() || p.reach <= 0.0 {
        return None;
    }
    // Just above the lowest corner, where a trunk with a ragged end still has all its sides.
    let foot = lo.y + (hi.y - lo.y) * 0.001;
    // Refine the estimate at the foot so a leaning crown cannot shift the origin uphill.
    let mut center = horizontal((lo + hi) * 0.5);
    let mut y = ground(center.x, center.y);
    let mut radius = 0.0;
    for _ in 0..3 {
        let cut = Cut::new(trunk, y.max(foot))?;
        (center, radius) = cut.stem(cut.center())?;
        y = ground(center.x, center.y);
    }
    let base = Cut::new(trunk, y.max(foot))?;
    let mut rise = (radius * 0.85).min((hi.y - y) * 0.95);
    // A stem that forks low gets a lower skirt.
    for _ in 0..3 {
        if rise <= 0.0 || foot > y + rise * 0.4 {
            return None;
        }
        let upper = [0.5, 1.0].map(|k| {
            let cut = Cut::new(trunk, y + rise * k)?;
            let c = cut.stem(center)?.0;
            Some((cut, c))
        });
        if let [Some((mid, b)), Some((top, c))] = upper {
            let axis = [Vec2::ZERO, b - center, c - center];
            let edges = |d| Some([base.edge(center, d)?, mid.edge(b, d)?, top.edge(c, d)?]);
            return Some(Skirt::new(center, axis, &ground, p.reach, p.seed, rise, edges)?.levels(p.triangles, p.lods));
        }
        rise *= 0.6;
    }
    None
}

/// Closed roots for a round upright trunk centred at the origin on flat ground. Reach is measured
/// from the centre (at least 1.5 radii). At most 2000 triangles. For lighter levels, taper, lean,
/// uneven ground or a strict limit use [root_flare_on].
pub fn root_flare(trunk_width: f32, reach: f32, seed: u32) -> MeshData {
    let r = (trunk_width * 0.5).max(0.02);
    let edges = |d| Some([(r, at(d, 0.0)); 3]);
    let skirt = Skirt::new(Vec2::ZERO, [Vec2::ZERO; 3], &|_, _| 0.0, reach.max(1.5 * r), seed, 1.45 * r, edges);
    skirt.map(|s| s.mesh(2000)).unwrap_or_default()
}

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
        // The broad base stops early. Only narrow ridges continue out over the ground,
        // so a fork leaves a hollow between its two toes.
        let w = self.width * (0.46 + 0.46 * t);
        let broad = (0.68 - 0.36 * smoothstep(0.5, 0.95, t)) * (-0.5 * (d / w).powi(2)).exp();
        let tip = 0.72 * (-0.5 * (d / 0.080).powi(2)).exp();
        let branch = if self.strength > 0.5 {
            let b = d + self.bend.signum() * 0.40 * smoothstep(0.35, 0.95, t);
            0.80 * (-0.5 * (b / 0.070).powi(2)).exp()
        } else {
            0.0
        };
        self.strength * (broad + (tip + branch) * t.powi(3))
    }
}

/// Directions measured around the trunk. Every level samples the same surface.
const FINE: usize = 288;
/// Steps down the bark in the table of buttresses.
const STEPS: usize = 56;

/// The trunk and the ground in one direction. Heights count from the ground at the centre.
#[derive(Clone, Copy, Default)]
struct Ray {
    bark: [f32; 3],
    normal: [Vec3; 3],
    /// Where the bark meets the ground, and the height there.
    toe: f32,
    floor: f32,
    /// How far a root may go here, and the ground heights it passes.
    end: f32,
    low: f32,
    high: f32,
}
impl Ray {
    fn mix(&self, o: &Ray, t: f32) -> Ray {
        let l = |a: f32, b: f32| lerp(a, b, t);
        Ray {
            bark: std::array::from_fn(|k| l(self.bark[k], o.bark[k])),
            normal: std::array::from_fn(|k| self.normal[k].lerp(o.normal[k], t)),
            toe: l(self.toe, o.toe),
            floor: l(self.floor, o.floor),
            end: l(self.end, o.end),
            low: l(self.low, o.low),
            high: l(self.high, o.high),
        }
    }
}
/// A value given at the ground, half way up and at the top, carried on in a straight line below.
fn along<T: Copy + std::ops::Add<Output = T> + std::ops::Sub<Output = T> + std::ops::Mul<f32, Output = T>>(v: [T; 3], y: f32) -> T {
    if y < 0.5 { v[0] + (v[1] - v[0]) * (y * 2.0) } else { v[1] + (v[2] - v[1]) * (y * 2.0 - 1.0) }
}

/// One surface around the whole trunk: `point` gives it for any direction, from the bark (t = 0) to the soil (t = 1).
struct Skirt<'a, G> {
    center: Vec2,
    axis: [Vec2; 3],
    ground: &'a G,
    height: f32,
    reach: f32,
    rise: f32,
    rays: Vec<Ray>,
    /// Bulge and drift of all buttresses together, one row of FINE for each step.
    ridges: Vec<Vec2>,
}
impl<'a, G: Fn(f32, f32) -> f32> Skirt<'a, G> {
    fn new(center: Vec2, axis: [Vec2; 3], ground: &'a G, reach: f32, seed: u32, rise: f32, edges: impl Fn(Vec2) -> Option<[(f32, Vec3); 3]>) -> Option<Self> {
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
        let mut ridges: Vec<Vec2> = Vec::with_capacity(FINE * (STEPS + 1));
        for j in 0..=STEPS {
            let t = j as f32 / STEPS as f32;
            for i in 0..FINE {
                let weights = roots.iter().map(|r| (r.profile(TAU * i as f32 / FINE as f32, t), r.bend));
                let (sum, drift) = weights.fold((0.0, 0.0), |(s, d), (w, bend)| (s + w, d + w * bend));
                let bulge = (0.07 + 0.92 * sum) * t * t * (2.35 - 1.35 * t);
                // A root that bends away must not leave a hollow under itself: the bark would fold over.
                let above = if j == 0 { 0.0 } else { ridges[(j - 1) * FINE + i].x };
                ridges.push(Vec2::new(bulge.max(above), drift * t * t));
            }
        }
        let known: Vec<(usize, Ray)> = (0..FINE)
            .filter_map(|i| {
                let e = edges(Vec2::from_angle(TAU * i as f32 / FINE as f32))?;
                Some((i, Ray { bark: e.map(|e| e.0), normal: e.map(|e| e.1), ..Default::default() }))
            })
            .collect();
        let nearest = known.iter().map(|r| r.1.bark[0]).min_by(f32::total_cmp)?;
        if nearest >= reach {
            return None;
        }
        // Bridge holes in a partial scan gradually. A jump to the axis at a single
        // missing ray gives a vertical slit even after the two caps are added.
        let mut rays = vec![Ray::default(); FINE];
        for (k, &(a, left)) in known.iter().enumerate() {
            let (b, right) = known[(k + 1) % known.len()];
            let span = if b > a { b - a } else { FINE + b - a };
            for step in 0..span {
                let t = step as f32 / span as f32;
                let mut ray = left.mix(&right, t);
                ray.bark = ray.bark.map(|r| r * (1.0 - 0.25 * (PI * t).sin() * (span > 1) as u32 as f32));
                rays[(a + step) % FINE] = ray;
            }
        }
        let height = ground(center.x, center.y);
        let mut s = Skirt { center, axis, ground, height, reach, rise, rays: vec![], ridges };
        for (i, ray) in rays.iter_mut().enumerate() { s.survey(ray, Vec2::from_angle(TAU * i as f32 / FINE as f32)) }
        s.rays = rays;
        Some(s)
    }
    fn terrain(&self, p: Vec2) -> Option<f32> {
        let y = (self.ground)(p.x, p.y) - self.height;
        y.is_finite().then_some(y)
    }
    /// Finds the toe of the bark, then walks out over the ground until it breaks off.
    fn survey(&self, ray: &mut Ray, dir: Vec2) {
        let foot = ray.bark[0];
        ray.toe = foot;
        let place = |y: f32, r: f32| self.center + along(self.axis, y / self.rise) + dir * r;
        for _ in 0..5 {
            // On a steep hill the soil can stand above the skirt, which then ends inside the hill.
            ray.floor = self.terrain(place(ray.floor, ray.toe)).unwrap_or(0.0).clamp(-2.0 * self.rise, 0.85 * self.rise);
            ray.toe = along(ray.bark, ray.floor / self.rise).clamp(foot * 0.45, foot * 1.6);
        }
        (ray.low, ray.high, ray.end) = (ray.floor, ray.floor, ray.toe);
        let step = foot * 1.4 / 24.0;
        let mut last = ray.floor;
        for k in 1..=24 {
            let r = ray.toe + step * k as f32;
            let Some(y) = self.terrain(place(ray.floor, r)) else { break };
            let jump = 2.0 * step + 0.1 * self.rise;
            if y < last - jump { break }
            ray.end = r;
            // Run into the foot of a wall, not up its face.
            if y > last + jump { break }
            last = y;
            ray.low = ray.low.min(y);
            ray.high = ray.high.max(y);
        }
    }
    fn ray(&self, turn: f32) -> Ray {
        let x = turn.rem_euclid(1.0) * FINE as f32;
        let i = x as usize;
        self.rays[i % FINE].mix(&self.rays[(i + 1) % FINE], x - i as f32)
    }
    fn ridge(&self, turn: f32, t: f32) -> Vec2 {
        let (x, y) = (turn.rem_euclid(1.0) * FINE as f32, t * STEPS as f32);
        let (i, j) = (x as usize, (y as usize).min(STEPS - 1));
        let row = |j: usize| self.ridges[j * FINE + i % FINE].lerp(self.ridges[j * FINE + (i + 1) % FINE], x - i as f32);
        row(j).lerp(row(j + 1), y - j as f32)
    }
    /// The place, and how far the grain has turned with the roots.
    fn point(&self, turn: f32, t: f32) -> (Vec3, f32) {
        let ray = self.ray(turn);
        let dir = Vec2::from_angle(TAU * turn);
        let foot = ray.bark[0];
        // Falls fast along the bark, then runs out flat, so a root sinks into the soil at a low angle.
        let fall = |soil: f32| lerp(soil, self.rise, (1.0 - t).powf(1.5)) - 0.032 * self.rise * t;
        let y = fall(ray.floor);
        let body = along(ray.bark, y / self.rise).min(foot * 1.6);
        let axis = along(self.axis, y / self.rise);
        // The furthest radius from the leaning axis that keeps within reach of the centre.
        let side = axis.dot(dir);
        let most = (side * side + self.reach * self.reach - axis.length_squared()).max(0.0).sqrt() - side;
        let uphill = 1.0 - smoothstep(0.55, 0.85, ray.floor / self.rise);
        let room = (most.min(ray.end) - ray.toe).max(0.0) * uphill;
        // Strong roots near the limit round off below it, instead of ending in a wall.
        let Vec2 { x, y: drift } = self.ridge(turn, t);
        let bulge = room * x / (1.0 + x.powi(10)).powf(0.1);
        let radius = (body + bulge - ray.bark[2] * 0.0007).min(most).max(0.001 * foot);
        let q = self.center + axis + dir * radius;
        let soil = self.terrain(q).unwrap_or(ray.floor).clamp(ray.low, ray.high);
        // Every column only ever goes down, up to the steepest hill: the bark cannot fold.
        (at(q, self.height + fall(soil.min(0.85 * self.rise))), drift)
    }
    fn levels(&self, triangles: u32, lods: u32) -> Vec<MeshData> {
        let mut out: Vec<MeshData> = vec![];
        for l in 0..lods.clamp(1, 8) {
            let m = self.mesh(triangles >> (2 * l));
            if out.last().is_some_and(|o| m.tris() >= o.tris()) { break }
            out.push(m);
        }
        out
    }
    /// A grid of columns down the bark, closer together where the outline turns out over a root.
    fn mesh(&self, triangles: u32) -> MeshData {
        let faces = triangles.max(96) as usize / 2;
        let rows = ((faces as f32 / 5.0).sqrt().round() as usize).max(4) - 1;
        let sides = faces / (rows + 1);
        let outline = |t: f32| -> Vec<f32> { self.share(|a, b| self.point(a, t).0.distance(self.point(b, t).0)) };
        let spread: Vec<_> = [0.65, 0.85, 1.0].into_iter().map(outline).collect();
        let mix: Vec<f32> = (0..=FINE).map(|i| 0.25 * (i as f32 / FINE as f32 + spread[0][i] + spread[1][i] + spread[2][i])).collect();
        let turns: Vec<f32> = (0..=sides).map(|i| find(&mix, i as f32 / sides as f32)).collect();

        let mut m = MeshData::default();
        let ring = sides + 1;
        let index = |j: usize, i: usize| j * ring + i;
        let nearest = self.rays.iter().map(|r| r.bark[0]).fold(f32::MAX, f32::min);
        let repeats = (nearest * TAU).round().max(1.0);
        let down = |j: usize| j as f32 / rows as f32;
        for j in 0..=rows {
            let t = down(j);
            for (i, &turn) in turns.iter().enumerate() {
                let (p, drift) = self.point(if i == sides { 0.0 } else { turn }, t);
                let v = if j == 0 { -self.rise } else { m.uv[index(j - 1, i)].y + p.distance(m.pos[index(j - 1, i)]) };
                m.push(p, Vec3::ZERO, Vec2::new(repeats * (turn - 0.5 * drift / TAU), v), Default::default(), Vec2::Y);
            }
        }
        for j in 0..=rows {
            let t = down(j);
            for (i, &turn) in turns.iter().enumerate() {
                let a = index(j, i);
                let turn = if i == sides { 0.0 } else { turn };
                let (da, dt) = (0.5 / FINE as f32, 0.02);
                let across = self.point(turn + da, t).0 - self.point(turn - da, t).0;
                let along_t = self.point(turn, (t + dt).min(1.0)).0 - self.point(turn, (t - dt).max(0.0)).0;
                let own = across.cross(along_t).normalize_or(Vec3::Y);
                // Start with the light of the bark itself, so a trunk of few sides shows no line.
                let bark = along(self.ray(turn).normal, 1.0 - t).normalize_or(own);
                let bark = if bark.dot(own) > 0.5 { bark } else { own };
                let n = bark.lerp(own, smoothstep(0.05, 0.45, t)).normalize();
                m.nrm[a] = n;
            }
        }
        for j in 0..rows {
            for i in 0..sides {
                let [a, b, c, d] = [index(j, i), index(j, i + 1), index(j + 1, i + 1), index(j + 1, i)].map(|i| i as u32);
                // Of the two ways to split, take the one that lies closer to the surface.
                let fit = |t: [u32; 3]| {
                    let [p, q, r] = t.map(|i| m.pos[i as usize]);
                    (q - p).cross(r - p).normalize_or_zero().dot(t.iter().map(|i| m.nrm[*i as usize]).sum())
                };
                let (one, two) = ([[a, b, c], [a, c, d]], [[a, b, d], [b, c, d]]);
                let score = |s: [[u32; 3]; 2]| fit(s[0]).min(fit(s[1]));
                m.idx.extend(if score(two) > score(one) + 1e-3 { two } else { one }.as_flattened());
            }
        }
        // On a sharp crease the smooth normal can face away from a triangle. Use the triangles around it there.
        let mut around = vec![Vec3::ZERO; m.pos.len()];
        let mut wrong = vec![false; m.pos.len()];
        for t in m.idx.chunks_exact(3) {
            let t = [0, 1, 2].map(|k| t[k] as usize);
            let face = (m.pos[t[1]] - m.pos[t[0]]).cross(m.pos[t[2]] - m.pos[t[0]]).normalize_or_zero();
            let away = face.dot(t.iter().map(|i| m.nrm[*i]).sum()) <= 0.0;
            for i in t {
                // Both ends of a ring are the same place.
                let i = if i % ring == sides { i - sides } else { i };
                around[i] += face;
                wrong[i] |= away;
            }
        }
        for j in 0..=rows {
            for i in 0..=sides {
                let (a, one) = (index(j, i), index(j, i % sides));
                if wrong[one] { m.nrm[a] = around[one].normalize_or(m.nrm[a]) }
                let n = m.nrm[a];
                // The way u grows on the finished grid, over the seam too.
                let (l, r) = (if i == 0 { sides - 1 } else { i - 1 }, if i == sides { 1 } else { i + 1 });
                let (l, r) = (index(j, l), index(j, r));
                let (o, u) = (index(j.saturating_sub(1), i), index((j + 1).min(rows), i));
                let turned = if i == 0 || i == sides { repeats } else { 0.0 };
                let (ua, ub) = (m.uv[r] - m.uv[l] + Vec2::X * turned, m.uv[u] - m.uv[o]);
                let x = (m.pos[r] - m.pos[l]) * ub.y - (m.pos[u] - m.pos[o]) * ua.y;
                let x = if x.dot(m.pos[r] - m.pos[l]) > 0.0 { x } else { m.pos[r] - m.pos[l] };
                // The sheet runs down the roots, green back up the slope.
                m.tan[a] = (x - n * n.dot(x)).normalize_or(basis(n).0).extend(-1.0);
            }
        }
        // Close both rings inside the bark and beneath the soil, with separate cap normals.
        for j in [0, rows] {
            let (normal, hub) = if j == 0 { (Vec3::Y, at(self.center + self.axis[2], self.height + self.rise * 0.98)) } else { (-Vec3::Y, at(self.center, self.height - self.rise * 0.1)) };
            let hub = m.push(hub, normal, Vec2::ZERO, Vec3::X.extend(1.0), Vec2::Y);
            for i in 0..sides {
                let p = m.pos[index(j, i)];
                m.push(p, normal, horizontal(p), Vec3::X.extend(1.0), Vec2::Y);
                let a = hub + 1 + i as u32;
                let b = hub + 1 + ((i + 1) % sides) as u32;
                m.idx.extend(if j == 0 { [hub, b, a] } else { [hub, a, b] })
            }
        }
        m
    }
    /// Running share of a length around the trunk, from 0 to 1.
    fn share(&self, length: impl Fn(f32, f32) -> f32) -> Vec<f32> {
        let mut sum = vec![0.0; FINE + 1];
        for i in 0..FINE { sum[i + 1] = sum[i] + length(i as f32 / FINE as f32, (i + 1) as f32 / FINE as f32) }
        let all = sum[FINE].max(1e-9);
        sum.iter().map(|s| s / all).collect()
    }
}
/// Where a growing table reaches `y`, from 0 to 1.
fn find(table: &[f32], y: f32) -> f32 {
    let i = table.partition_point(|v| *v <= y).clamp(1, table.len() - 1);
    let (a, b) = (table[i - 1], table[i]);
    ((i - 1) as f32 + ((y - a) / (b - a).max(1e-9)).clamp(0.0, 1.0)) / (table.len() - 1) as f32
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
    let sides = 14;
    let start = tube(
        &mut m,
        &Tube {
            pts: &pts,
            sides,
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
    let outer_end = start + 6 * sides as usize;
    for i in (start..m.idx.len()).step_by(3) {
        let ids = [0, 1, 2].map(|k| m.idx[i + k] as usize);
        let [a, b, c] = ids.map(|v| m.pos[v]);
        let n = (b - a).cross(c - a).normalize();
        // A steep torn face can turn past the ring tangent. Follow its own
        // increasing U instead. The sheet's green points towards decreasing V.
        let outer = (i < outer_end).then(|| {
            let [u, v, w] = ids.map(|v| m.uv[v]);
            let (ab, ac) = (v - u, w - u);
            let sign = ab.perp_dot(ac).signum();
            let along = ((b - a) * ac.y - (c - a) * ab.y) * sign;
            along.normalize_or(basis(n).0).extend(-sign)
        });
        for (k, v) in ids.into_iter().enumerate() {
            let tangent = outer.unwrap_or_else(|| {
                let t = m.tan[v].truncate();
                (t - n * t.dot(n)).normalize_or(basis(n).0).extend(m.tan[v].w)
            });
            m.idx[i + k] = m.push(m.pos[v], n, m.uv[v], tangent, m.aux[v]);
        }
    }
    // The break now has separate vertices. Orient only the sheet bark.
    for t in &mut m.tan[..pts.len() * (sides as usize + 1)] { t.w = -t.w }
    let end = m.idx.len();
    (m, start..end)
}
