//! Earth that has gathered against the foot of a tree. It fills the hollows between the roots, closes over their ends and fades into the ground.
//! Lengths are in metres here, with the tree at the origin. Made for stems 2 cm to 3 m thick, on ground that rises up to 20 degrees, and
//! for wood drawn near. Coarse wood can leave a gap of some millimetres on a slope.
use super::*;
use crate::skin::TreeKind;
use std::cell::Cell;
use std::f32::consts::TAU;

/// How much earth lies against a foot.
#[derive(Clone, Debug, PartialEq)]
pub struct Earth {
    /// How high it climbs in a deep hollow.
    pub height: f32,
    /// How far it runs out there. Beside root backs it ends much sooner.
    pub reach: f32,
    pub seed: u32,
}
impl Default for Earth {
    fn default() -> Self {
        Earth { height: 0.115, reach: 0.6, seed: 1 }
    }
}
impl Earth {
    /// The right amount for this foot. Needles and flakes of bark pile up higher under a pine.
    pub fn fit(kind: TreeKind, foot: &Foot, seed: u32) -> Earth {
        let size = (foot.base / 0.33).clamp(0.1, 1.5);
        let (high, far) = if kind == TreeKind::Pine { (1.3 * size.powf(-0.4), 1.5) } else { (1.0, 1.0) };
        Earth { height: 0.115 * size * high, reach: 0.6 * size * far, seed }
    }
}
/// The earth round one foot, measured once.
#[derive(Clone, Debug)]
pub struct Mound {
    foot: Foot,
    reach: f32,
    /// Height of the earth for each cell, seen from above.
    table: Vec<f32>,
    side: usize,
    cell: f32,
    seed: u32,
}
/// Triangles of litter that keep one tree under 3,000, also while both strips show in the change from near to far. Give it to `strew`.
pub const LITTER: usize = 2230;
/// Steps round the wood when it is measured.
const ROUND: usize = 360;
/// Columns round the foot, how many times finer they stand along the wood, and the rings as shares of the reach. The first ring lies inside
/// the wood. The fine columns let the line on the wood run uneven, like soil.
const LEVELS: [(usize, usize, &[f32]); 2] = [(48, 3, &[0.0, 0.0, 0.34, 0.67, 1.0]), (24, 1, &[0.0, 0.40, 1.0])];

impl Foot {
    /// Measure how earth gathers here: where much wood stands around a place, it lies thick. So a hollow fills and a thin back stays nearly bare. It climbs over every root end, so the root dives in.
    pub fn mound(&self, earth: &Earth) -> Mound {
        // Settings beyond all measure would ask for a table without end. `clamp` lets NaN through, so that goes first.
        let sound = |v: f32, low: f32, high: f32| if v.is_nan() { low } else { v.clamp(low, high) };
        let earth = &Earth { height: sound(earth.height, 0.0, 5.0), reach: sound(earth.reach, 1e-3, 20.0), seed: earth.seed };
        let reach = earth.reach;
        let cell = reach / 12.0;
        let wood: Vec<f32> = (0..ROUND).map(|i| self.outline(i as f32 / ROUND as f32 * TAU, 0.0) * self.base).collect();
        let half = wood.iter().fold(0.0f32, |a, b| a.max(*b)) + reach * 1.3;
        let side = (2.0 * half / cell).ceil().clamp(2.0, 511.0) as usize + 1;
        let cell = 2.0 * half / (side - 1) as f32;
        let place = |i: usize| (i % side) as f32 * cell - half;
        let spot = |i: usize| Vec2::new(place(i), place(i / side));
        let mut near: Vec<f32> = (0..side * side).map(|i| {
            let p = spot(i);
            // A soft edge of one cell, so the coarse table still knows where the wood ends.
            ((ring(&wood, p.x.atan2(p.y)) - p.length()) / cell + 0.5).clamp(0.0, 1.0)
        }).collect();
        blur(&mut near, side, reach * 0.35 / cell);
        let ends = self.ends(&wood, earth);
        // Rain washes one flank of two or three roots nearly clean, so the earth is no even ring.
        let mut rng = Rng::new(earth.seed as u64 ^ 0xba2e);
        let clean: Vec<Vec2> = tips(&wood, 2 + rng.int(2)).into_iter().map(|i| {
            let side = rng.range(0.34, 0.50) * if rng.chance(0.5) { 1.0 } else { -1.0 };
            let a = i as f32 / ROUND as f32 * TAU + side;
            way(a) * ring(&wood, a)
        }).collect();
        let uneven = |p: Vec2, size: f32, k: u32| fbm(Vec3::new(p.x, k as f32 * 7.3, p.y) / (size * reach), 2, 0.6, earth.seed ^ (0x51 + k));
        let table = near.iter().enumerate().map(|(i, near)| {
            let p = spot(i);
            let k = (near * (1.0 + 0.6 * uneven(p, 0.8, 0)) - 0.07 + 0.07 * uneven(p, 0.4, 1)) / 0.70;
            let high = k.clamp(0.0, 1.0).powf(1.45);
            // Hollows and root ends flow into one apron: what lies between two ends gets from both.
            let sum = high.powf(1.5) + ends.iter().map(|e| (e.high(p) / earth.height.max(1e-6)).powf(1.5)).sum::<f32>();
            let high = sum.powf(1.0 / 1.5);
            let high = high / (1.0 + (high / 1.15).powi(4)).powf(0.25);
            let clean = clean.iter().map(|c| (-(p - *c).length_squared() / (0.27 * reach).powi(2)).exp()).fold(0.0, f32::max);
            let high = high * (1.0 - 0.75 * clean);
            // Small bays and tongues where it lies thick enough.
            let high = high + 0.18 * uneven(p, 0.25, 2) * smoothstep(0.0, 0.2, high);
            high.max(0.0) * earth.height
        }).collect();
        Mound { foot: self.clone(), reach, table, side, cell, seed: earth.seed }
    }
    /// The earth over each root end: it covers the last 15 to 25 cm, as far as it can climb.
    fn ends(&self, wood: &[f32], earth: &Earth) -> Vec<End> {
        let size = earth.reach / 0.6;
        let mut rng = Rng::new(earth.seed as u64 ^ 0xea47);
        tips(wood, 9).into_iter().filter_map(|i| {
            let long = rng.range(0.18, 0.28) * size;
            // How far this end stands out from the hollows beside it.
            let low = |s: usize| (0..ROUND / 7).map(|k| wood[(i + s * k) % ROUND]).fold(f32::MAX, f32::min);
            let out = wood[i] - low(1).max(low(ROUND - 1));
            if out < 0.05 * size { return None }
            let a = i as f32 / ROUND as f32 * TAU;
            // Follow the back of the root inwards and up.
            let mut end = (0.0, 0.0);
            for k in 1..=24 {
                let y = earth.height * 0.66 * k as f32 / 24.0;
                let back = wood[i] - self.outline(a, y / self.base) * self.base;
                if back > long.min(out) { break }
                end = (back, y);
            }
            let (back, high) = end;
            let wide = (0..ROUND / 7).take_while(|k| wood[(i + k) % ROUND] > wood[i] - back && wood[(i + ROUND - k) % ROUND] > wood[i] - back).count() as f32 / ROUND as f32 * TAU * wood[i];
            (high > 0.0).then(|| End { at: way(a) * (wood[i] - back), way: way(a), high: high + 0.012 * size, long: back + 0.62 * size, wide: wide * 0.6, side: 0.42 * size })
        }).collect()
    }
}
/// Earth over one root end: highest where the wood comes out of it, and running out beyond the end and to both sides.
struct End { at: Vec2, way: Vec2, high: f32, long: f32, wide: f32, side: f32 }
impl End {
    fn high(&self, p: Vec2) -> f32 {
        let d = p - self.at;
        let (along, across) = (d.dot(self.way), (d.perp_dot(self.way).abs() - self.wide).max(0.0) / self.side);
        let along = if along > 0.0 { along / self.long } else { -along / self.side };
        let t = along * along + across * across;
        if t < 1.0 { self.high * (1.0 - t).powi(2) } else { 0.0 }
    }
}
impl Mound {
    /// How many metres the earth stands above the ground at `at` (x and z). `slope` says how much the ground rises for each metre along x and z;
    /// zero is level. Earth gathers on the uphill side.
    ///
    /// Cheap: it only reads eight cells of a table. Grass, meadows and height maps may call it for every blade.
    pub fn rise(&self, at: Vec2, slope: Vec2) -> f32 {
        let up = slope.dot(at.normalize_or_zero());
        // Uphill it lies wide and flat, not as a dune.
        let high = if up > 0.0 { self.read(at).max(self.read(at * (1.0 - 0.45 * up.min(0.5)))) } else { self.read(at) };
        high * if up > 0.0 { 1.0 + 0.15 * up.min(0.6) } else { (1.0 + 1.6 * up).max(0.4) }
    }
    fn read(&self, at: Vec2) -> f32 {
        let p = at / self.cell + Vec2::splat((self.side - 1) as f32 * 0.5);
        let last = (self.side - 1) as f32;
        if !(p.x >= 0.0 && p.y >= 0.0 && p.x < last && p.y < last) { return 0.0 }
        let (x, y) = (p.x as usize, p.y as usize);
        let t = |x: usize, y: usize| self.table[y * self.side + x];
        lerp(lerp(t(x, y), t(x + 1, y), p.x.fract()), lerp(t(x, y + 1), t(x + 1, y + 1), p.x.fract()), p.y.fract())
    }
    /// Crumbs along the wood: the line goes up and down by 1 to 3 cm, with small tongues up into the furrows. None where there is no earth.
    fn crumbs(&self, p: Vec2, high: f32) -> f32 {
        let scale = self.reach / 0.6;
        let at = |size: f32, k: u32| noise(Vec3::new(p.x, k as f32 * 3.7, p.y) / (size * scale), self.seed ^ (0xc7 + k));
        (0.022 * at(0.17, 0) + 0.020 * at(0.085, 1) + 0.035 * (at(0.10, 2) - 0.15).max(0.0)) * scale * smoothstep(0.004, 0.03, high / scale)
    }
    /// Height of the finished earth.
    fn top(&self, ground: &impl Fn(Vec2) -> f32, p: Vec2) -> f32 {
        let step = self.cell * 0.6;
        let change = |v: Vec2| (ground(p + v * step) - ground(p - v * step)) / (2.0 * step);
        ground(p) + self.rise(p, Vec2::new(change(Vec2::X), change(Vec2::Y)))
    }
    /// True if the ground is known at every cell where earth lies.
    fn known(&self, ground: &impl Fn(Vec2) -> f32) -> bool {
        let half = (self.side - 1) as f32 * 0.5;
        self.table.iter().enumerate().all(|(i, high)| *high <= 0.0 || ground((Vec2::new((i % self.side) as f32, (i / self.side) as f32) - half) * self.cell).is_finite())
    }
    /// At most `count` places where fallen leaves and needles come to rest, with the direction the earth faces there: many in the hollows, few on
    /// root backs, and some just outside the earth. Give them to `strew`. `ground` is the same as for `lay`, and so is `None`.
    ///
    /// The height is approximate. The earth you see is made of triangles, so a piece can sink in a little or float a little.
    pub fn spots(&self, ground: impl Fn(Vec2) -> f32, count: usize, seed: u32) -> Option<Vec<(Vec3, Vec3)>> {
        let hole = Cell::new(!self.known(&ground));
        let ground = |p: Vec2| whole(ground(p), &hole);
        let (half, base) = ((self.side - 1) as f32 * 0.5 * self.cell, self.foot.base);
        let most = self.table.iter().fold(1e-6f32, |a, b| a.max(*b));
        let step = self.cell * 0.6;
        let mut rng = Rng::new(seed as u64 ^ 0x1eaf);
        let mut out = vec![];
        for _ in 0..count.saturating_mul(500) {
            if out.len() == count { break }
            let p = Vec2::new(rng.range(-half, half), rng.range(-half, half));
            let much = 1.5 * (self.rise(p, Vec2::ZERO) / most).powf(1.3) + 0.012;
            let luck = rng.f();
            if luck > much { continue }
            let high = self.top(&ground, p);
            let off = p.length() - self.foot.outline(p.x.atan2(p.y), (high / base).max(-self.foot.depth)) * base;
            // What slides down the bark stays right beside it.
            if off < 0.0 || luck > much * (0.45 + 0.55 * (-off / (0.2 * self.reach)).exp()) { continue }
            let tilt = |v: Vec2| (self.top(&ground, p - v * step) - self.top(&ground, p + v * step)) / (2.0 * step);
            out.push((Vec3::new(p.x, high, p.y), Vec3::new(tilt(Vec2::X), 1.0, tilt(Vec2::Y)).normalize()));
        }
        (!hole.get()).then_some(out)
    }
    /// As [Self::lay], with the normal map from [crate::cover::generate_ground].
    /// Its positive green follows increasing texture V, including on mirrored UVs.
    pub fn lay_on_soil(&self, ground: impl Fn(Vec2) -> f32, uv: impl Fn(Vec2) -> Vec2) -> Option<[MeshData; 2]> {
        let mut levels = self.lay(ground, uv)?;
        for mesh in &mut levels {
            for t in &mut mesh.tan {
                t.w = -t.w;
            }
        }
        Some(levels)
    }

    /// For sheets with positive green towards decreasing V. Use [Self::lay_on_soil] for raw soil.
    ///
    /// The earth as a mesh, the near level first. Beyond that nobody sees it. Draw it with the material of your ground.
    ///
    /// `ground` is the height of your ground at x and z, seen from the tree. `uv` is the texture place of your ground there, so the pattern runs on without a seam.
    ///
    /// Return NaN where your ground has a hole or ends. `None` means that a sample met a height or a texture place that is not finite: then draw no
    /// earth there. A hole of a few centimetres can slip between the samples, so keep trees at least `Earth::reach` away from holes.
    ///
    /// The outer edge lies below the ground at samples 1 to 2 cm apart. The step grows with the reach, and a narrower furrow can slip through.
    pub fn lay(&self, ground: impl Fn(Vec2) -> f32, uv: impl Fn(Vec2) -> Vec2) -> Option<[MeshData; 2]> {
        let hole = Cell::new(!self.known(&ground));
        if hole.get() { return None }
        let ground = |p: Vec2| whole(ground(p), &hole);
        let uv = |p: Vec2| { let t = uv(p); Vec2::new(whole(t.x, &hole), whole(t.y, &hole)) };
        let top = |p: Vec2| self.top(&ground, p);
        // Where the wood comes out of the earth. On a slope that is higher or lower than at the middle.
        let base = self.foot.base;
        let wood: Vec<f32> = (0..ROUND).map(|i| {
            let a = i as f32 / ROUND as f32 * TAU;
            // Come from outside, or a root end that sticks through would be missed.
            let free = |r: f32| self.foot.outline(a, (top(way(a) * r) / base).max(-self.foot.depth)) * base < r;
            let mut r = self.foot.outline(a, -self.foot.depth) * base;
            let low = ground(way(a) * r);
            r = r.min(self.foot.outline(a, (low / base).clamp(-self.foot.depth, 0.0)) * base * 1.02);
            let step = 0.05 * self.reach;
            for _ in 0..60 { if !free(r) || r < base * 0.5 { break } r -= step }
            let (mut lo, mut hi) = (r, r + step);
            for _ in 0..5 { let mid = (lo + hi) * 0.5; if free(mid) { hi = mid } else { lo = mid } }
            hi
        }).collect();
        let both = LEVELS.map(|level| self.strip(&wood, level, &ground, &top, &uv));
        (!hole.get()).then_some(both)
    }
    fn strip(&self, wood: &[f32], (coarse, fine, rings): (usize, usize, &[f32]), ground: &impl Fn(Vec2) -> f32, top: &impl Fn(Vec2) -> f32, uv: &impl Fn(Vec2) -> Vec2) -> MeshData {
        let columns = coarse * fine;
        // Columns stand evenly along the wood, so hollows and root ends get their share.
        let mut long = vec![0.0f32];
        for i in 0..ROUND {
            let (a, b) = (wood[i], wood[(i + 1) % ROUND]);
            long.push(long[i] + ((a + b) * 0.5 * TAU / ROUND as f32).hypot(b - a));
        }
        let turn: Vec<f32> = (0..columns).map(|c| {
            let want = c as f32 / columns as f32 * long[ROUND];
            let i = long.partition_point(|l| *l <= want).clamp(1, ROUND) - 1;
            (i as f32 + (want - long[i]) / (long[i + 1] - long[i]).max(1e-9)) / ROUND as f32 * TAU
        }).collect();
        let scale = self.reach / 0.6;
        // It runs out until nearly nothing is left of it.
        let out: Vec<f32> = turn.iter().map(|a| {
            let r = ring(wood, *a);
            let far = |i: i32| self.reach * 1.25 * i as f32 / 40.0;
            let left = |p: Vec2| top(p) - ground(p);
            (10..56).map(far).find(|d| left(way(*a) * (r + d)) < 0.002 * scale).unwrap_or(far(56))
        }).collect();
        let out: Vec<f32> = (0..columns).map(|c| {
            let far = |k: usize| out[(c + columns + k - 2 * fine) % columns] * (1.0 - (k as f32 / (2 * fine) as f32 - 1.0).abs());
            (0..=4 * fine).map(far).sum::<f32>() / (2 * fine) as f32
        }).collect();
        let step = if fine > 1 { 0.02 * scale } else { self.cell * 0.6 };
        // Only the fine columns can show crumbs.
        let near = |p: Vec2| { let y = top(p); if fine > 1 { y + self.crumbs(p, y - ground(p)) } else { y } };
        // On a thin stem the ring stays a ring and does not shrink to a point.
        let deep = |r: f32, hide: f32| (r - hide).max(0.15 * r);
        // The first ring hides in the wood, also halfway between two columns in a narrow hollow.
        let mut hide: Vec<f32> = turn.iter().map(|a| (0.03 * scale).min(0.5 * ring(wood, *a))).collect();
        let inner = |c: usize, hide: f32| {
            let p = way(turn[c]) * deep(ring(wood, turn[c]), hide);
            Vec3::new(p.x, near(p), p.y)
        };
        for _ in 0..60 {
            let mut calm = true;
            for c in 0..columns {
                let d = (c + 1) % columns;
                let (p, q) = (inner(c, hide[c]), inner(d, hide[d]));
                let open = (0..8).map(|i| p.lerp(q, i as f32 / 8.0)).map(|m| {
                    let base = self.foot.base;
                    m.x.hypot(m.z) - self.foot.outline(m.x.atan2(m.z), m.y / base) * base + 0.008 * scale
                }).fold(0.0, f32::max);
                if open > 0.0 {
                    calm = false;
                    hide[c] += open;
                    hide[d] += open;
                }
            }
            if calm { break }
        }
        // Where the columns thin out, the outer ring keeps clear of the inner one, also halfway between two columns.
        let mut push = vec![0.0f32; columns];
        let first = |c: usize| ring(wood, turn[c]) + 0.03 * scale;
        for _ in 0..if fine > 1 { 12 } else { 0 } {
            let mut calm = true;
            for c in (0..columns).step_by(fine) {
                let d = (c + fine) % columns;
                let [p, q] = [c, d].map(|c| way(turn[c]) * (ring(wood, turn[c]) + rings[2] * out[c] + push[c]));
                let short = (0..=fine).map(|i| {
                    let c = (c + i) % columns;
                    first(c) + 0.01 * scale - p.perp_dot(q) / way(turn[c]).perp_dot(q - p)
                }).fold(0.0, f32::max);
                calm &= short <= 0.0;
                push[c] += short;
                push[d] += short;
            }
            if calm { break }
        }
        // Few columns on a thick stem: the edge must not cut through a root end between two of them.
        for _ in 0..if fine > 1 { 0 } else { 12 } {
            let mut calm = true;
            for c in 0..columns {
                let d = (c + 1) % columns;
                let [p, q] = [c, d].map(|c| way(turn[c]) * (ring(wood, turn[c]) + out[c] + push[c]));
                let short = (1..16).map(|i| p.lerp(q, i as f32 / 16.0)).map(|m| {
                    // At the height of the ground the wood reaches further out than where it leaves the earth.
                    let base = self.foot.base;
                    self.foot.outline(m.x.atan2(m.y), (ground(m) / base).max(-self.foot.depth) - 0.03 * scale / base) * base + 0.01 * scale - m.length()
                }).fold(0.0, f32::max);
                calm &= short <= 0.0;
                push[c] += short;
                push[d] += short;
            }
            if calm { break }
        }
        let mut m = MeshData::default();
        for (k, share) in rings.iter().enumerate() {
            for c in (0..columns).step_by(if k < 2 { 1 } else { fine }) {
                let r = ring(wood, turn[c]);
                let p = way(turn[c]) * match k {
                    0 => deep(r, hide[c]),
                    1 if fine > 1 => first(c),
                    _ => r + share * out[c] + push[c],
                };
                let edge = k + 1 == rings.len();
                // The last ring lies under the ground and is lit like it.
                let high: &dyn Fn(Vec2) -> f32 = if edge { ground } else if k < 2 { &near } else { top };
                let tilt = |v: Vec2| (high(p - v * step) - high(p + v * step)) / (2.0 * step);
                let n = Vec3::new(tilt(Vec2::X), 1.0, tilt(Vec2::Y)).normalize();
                let y = high(p) - if edge { 0.02 * scale } else { 0.0 };
                m.push(Vec3::new(p.x, y, p.y), n, uv(p), Vec3::X.extend(1.0), Vec2::ZERO);
            }
        }
        m.aux.clear();
        // The outer edge stays in the ground along its whole length, also where a furrow runs across it.
        let last = m.pos.len() - coarse;
        let mut sink = vec![0.0f32; coarse];
        for c in 0..coarse {
            let d = (c + 1) % coarse;
            let (p, q) = (m.pos[last + c], m.pos[last + d]);
            let steps = (p.distance(q) / (0.01 * scale)).clamp(8.0, 256.0) as usize;
            // The highest edge of each short piece against its lowest ground, or a step between two samples would slip through.
            let along: Vec<(f32, f32)> = (0..=steps).map(|i| p.lerp(q, i as f32 / steps as f32)).map(|m| (m.y, ground(Vec2::new(m.x, m.z)))).collect();
            let bare = along.windows(2).map(|w| w[0].0.max(w[1].0) - w[0].1.min(w[1].1) + 0.01 * scale).fold(0.0, f32::max);
            sink[c] = sink[c].max(bare);
            sink[d] = sink[d].max(bare);
        }
        for (p, sink) in m.pos[last..].iter_mut().zip(sink) { p.y -= sink }
        let (mut a, mut n) = (0, columns);
        for k in 0..rings.len() - 1 {
            let b = a + n;
            let next = if k == 0 { columns } else { coarse };
            let (p, q) = (|c: usize| (a + c % n) as u32, |c: usize| (b + c % next) as u32);
            for c in 0..next {
                let each = n / next;
                // Where the columns thin out, the outer edge goes to the place that leaves the best triangles.
                let split = |at: usize| (0..each).map(move |i| [c * each + i, c + (i >= at) as usize, c * each + i + 1]);
                let area = |t: [u32; 3]| { let [a, b, c] = t.map(|i| m.pos[i as usize]); (b - a).cross(c - a).y };
                let worst = |at: usize| split(at).map(|[i, o, j]| area([p(i), q(o), p(j)])).fold(area([p(c * each + at), q(c), q(c + 1)]), f32::min);
                let at = (0..=each).max_by(|a, b| worst(*a).total_cmp(&worst(*b))).unwrap();
                m.idx.extend([p(c * each + at), q(c), q(c + 1)]);
                m.idx.extend(split(at).flat_map(|[i, o, j]| [p(i), q(o), p(j)]));
            }
            (a, n) = (b, next);
        }
        // Two columns can meet in one point beside a steep root. What is left there has no face.
        m.idx = m.idx.chunks_exact(3).filter(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
            (b - a).cross(c - a).length() > 1e-6 * (b - a).length().max((c - a).length()).powi(2)
        }).flatten().copied().collect();
        // Outside the wood each point faces the way its own triangles do. Bumps smaller than a triangle would only leave dark spots.
        // The tangents follow the texture on the same triangles.
        let (mut faces, mut along, mut down) = (vec![Vec3::ZERO; m.pos.len()], vec![Vec3::ZERO; m.pos.len()], vec![Vec3::ZERO; m.pos.len()]);
        for t in m.idx.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| t[k] as usize);
            let (e, f) = (m.pos[b] - m.pos[a], m.pos[c] - m.pos[a]);
            let (g, h) = (m.uv[b] - m.uv[a], m.uv[c] - m.uv[a]);
            let turned = g.perp_dot(h).signum();
            for k in [a, b, c] {
                faces[k] += e.cross(f);
                along[k] += (e * h.y - f * g.y) * turned;
                down[k] += (f * g.x - e * h.x) * turned;
            }
        }
        for i in 0..m.pos.len() {
            if (columns..last).contains(&i) { m.nrm[i] = faces[i].normalize_or(m.nrm[i]) }
            let n = m.nrm[i];
            let t = (along[i] - n * along[i].dot(n)).normalize_or(basis(n).0);
            // The same side as Bevy's plane and our own sheets, or the light falls on the bumps from the wrong side.
            m.tan[i] = t.extend(if n.cross(t).dot(down[i]) > 0.0 { -1.0 } else { 1.0 });
        }
        m
    }
}
/// Notes a number that is none, and goes on with zero.
fn whole(v: f32, hole: &Cell<bool>) -> f32 {
    if v.is_finite() { v } else { hole.set(true); 0.0 }
}
/// Direction of an angle, seen from above. Angles turn with the bark, from z to x.
fn way(a: f32) -> Vec2 {
    Vec2::new(a.sin(), a.cos())
}
/// Read a closed ring of values at an angle.
fn ring(values: &[f32], a: f32) -> f32 {
    let p = a.rem_euclid(TAU) / TAU * values.len() as f32;
    let i = p as usize;
    lerp(values[i % values.len()], values[(i + 1) % values.len()], p - i as f32)
}
/// The places round the wood where it runs out furthest, at most `count` and well apart.
fn tips(wood: &[f32], count: usize) -> Vec<usize> {
    let n = wood.len();
    let mut peaks: Vec<usize> = (0..n).filter(|i| wood[*i] > wood[(i + n - 1) % n] && wood[*i] >= wood[(i + 1) % n]).collect();
    peaks.sort_by(|a, b| wood[*b].total_cmp(&wood[*a]));
    let mut out: Vec<usize> = vec![];
    for i in peaks {
        if out.len() < count && out.iter().all(|o| { let d = i.abs_diff(*o); d.min(n - d) > n / 10 }) { out.push(i) }
    }
    out
}
/// Three passes of an even blur over a square table, each `wide` cells to both sides.
fn blur(t: &mut Vec<f32>, side: usize, wide: f32) {
    let n = wide.round().max(1.0) as usize;
    let mut sum = vec![0.0f64; side + 1];
    for _ in 0..6 {
        // Rows, then columns: each pass turns the table over.
        let mut turned = vec![0.0; t.len()];
        for y in 0..side {
            for x in 0..side { sum[x + 1] = sum[x] + t[y * side + x] as f64 }
            for x in 0..side {
                let (a, b) = (x.saturating_sub(n), (x + n + 1).min(side));
                turned[x * side + y] = ((sum[b] - sum[a]) / (2 * n + 1) as f64) as f32;
            }
        }
        *t = turned;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn foot(kind: TreeKind, base: f32, roots: f32, seed: u32) -> Foot {
        Foot::grow(kind, roots, base, &[(seed as f32, 1.0), (seed as f32 * 2.4, 0.7)], seed)
    }
    fn feet() -> impl Iterator<Item = (TreeKind, u32, Foot)> {
        TreeKind::ALL.into_iter().flat_map(|k| (1..=12).map(move |s| (k, s, foot(k, 0.3, 0.6, s))))
    }
    fn flat(_: Vec2) -> f32 { 0.0 }
    fn same(p: Vec2) -> Vec2 { p }
    /// No slit shows between wood and earth, and no edge stands up outside: level, on 20 degrees and on bumps.
    #[test]
    fn earth_starts_in_the_wood_and_ends_in_the_ground() {
        let slope = 20f32.to_radians().tan();
        let grounds: [(&str, &dyn Fn(Vec2) -> f32); 4] = [("level", &flat), ("slope x", &|p| p.x * slope), ("slope z", &|p| -p.y * slope), ("bumps", &|p| 0.05 * (p.x * 5.0).sin() * (p.y * 4.0).cos())];
        for (kind, seed, f) in feet() {
            let mound = f.mound(&Earth::fit(kind, &f, seed));
            for (name, ground) in &grounds {
                for (level, m) in mound.lay(ground, same).unwrap().iter().enumerate() {
                    let what = format!("{kind:?} {seed}, {name}, level {level}");
                    let (coarse, fine, _) = LEVELS[level];
                    let columns = coarse * fine;
                    assert!(m.tris() <= [672, 96][level] && m.tris() > [640, 90][level], "{what}: {} triangles", m.tris());
                    assert!(m.pos.iter().chain(&m.nrm).all(|p| p.is_finite()) && m.tan.iter().all(|t| t.is_finite()), "{what}");
                    for c in 0..columns {
                        let (p, q) = (m.pos[c], m.pos[(c + 1) % columns]);
                        for i in 0..8 {
                            let p = p.lerp(q, i as f32 / 8.0);
                            let wood = f.outline(p.x.atan2(p.z), p.y / f.base) * f.base;
                            assert!(p.x.hypot(p.z) < wood, "{what}: a slit of {} m between wood and earth", p.x.hypot(p.z) - wood);
                        }
                        let end = m.pos[m.pos.len() - coarse + c % coarse];
                        assert!(end.y < ground(Vec2::new(end.x, end.z)) - 0.01, "{what}: the edge stands up");
                    }
                    for t in m.idx.chunks_exact(3) {
                        let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
                        assert!((b - a).cross(c - a).y >= -1e-6, "{what}: a fold");
                    }
                }
            }
        }
    }
    /// Deep in the hollows, and thin beside the backs of the roots before it climbs over their ends.
    #[test]
    fn earth_fills_hollows_and_spares_the_backs() {
        for (kind, seed, f) in feet().filter(|f| f.0 != TreeKind::Birch) {
            let mound = f.mound(&Earth::fit(kind, &f, seed));
            let wood: Vec<f32> = (0..ROUND).map(|i| f.outline(i as f32 / ROUND as f32 * TAU, 0.0) * f.base).collect();
            let rise: Vec<f32> = (0..ROUND).map(|i| mound.rise(way(i as f32 / ROUND as f32 * TAU) * wood[i], Vec2::ZERO)).collect();
            let mut by: Vec<usize> = (0..ROUND).collect();
            by.sort_by(|a, b| wood[*a].total_cmp(&wood[*b]));
            let hollow = by[..60].iter().map(|i| rise[*i]).sum::<f32>() / 60.0;
            let (least, most) = rise.iter().fold((f32::MAX, 0.0f32), |(a, b), x| (a.min(*x), b.max(*x)));
            println!("{kind:?} {seed}: hollows {:.1} cm, least {:.1} cm, most {:.1} cm", hollow * 100.0, least * 100.0, most * 100.0);
            // Manager and judges asked for more under a pine, so its limit is higher.
            assert!(hollow > 1.5 * least && hollow > 0.03 && most < if kind == TreeKind::Pine { 0.20 } else { 0.15 }, "{kind:?} {seed}: hollows {hollow}, least {least}, most {most}");
        }
    }
    /// The end of every root that stands out lies under the earth, so the root dives in and does not lie on top.
    #[test]
    fn earth_covers_the_root_ends() {
        for (kind, seed, f) in feet().filter(|f| matches!(f.0, TreeKind::Oak | TreeKind::Pine)) {
            let earth = Earth::fit(kind, &f, seed);
            let mound = f.mound(&earth);
            let wood: Vec<f32> = (0..ROUND).map(|i| f.outline(i as f32 / ROUND as f32 * TAU, 0.0) * f.base).collect();
            let under: Vec<f32> = tips(&wood, 3).into_iter().map(|i| {
                let a = i as f32 / ROUND as f32 * TAU;
                (0..40).map(|k| k as f32 * 0.01).take_while(|d| { let r = wood[i] - d - 0.002; f.outline(a, mound.rise(way(a) * r, Vec2::ZERO) / f.base) * f.base < r }).last().unwrap_or(0.0)
            }).collect();
            println!("{kind:?} {seed}: under the earth {:?} cm", under.iter().map(|d| (d * 100.0).round()).collect::<Vec<_>>());
            assert!(under[0] > 0.10, "{kind:?} {seed}: {under:?}");
        }
    }
    #[test]
    fn raw_soil_ramp_runs_across_the_mound() {
        use crate::cover::{GroundParams, generate_ground};
        let ground = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 8, ..Default::default() });
        let mound = foot(TreeKind::Oak, 0.3, 0.6, 1).mound(&Earth::default());
        // Relief rises along V. Decode negative green through the supplied frame.
        let check = |mesh: &MeshData, sign: f32| {
            for (&n, t) in mesh.nrm.iter().zip(&mesh.tan) {
                let b = n.cross(t.truncate()) * t.w;
                let tilted = (n - b * 0.4).normalize();
                let down = Vec3::Z * sign;
                let along = (down - n * down.dot(n)).normalize_or_zero();
                if along.length_squared() > 0.5 && n.y > 0.7 {
                    assert!(tilted.dot(along) < -0.2, "wrong slope at {n} with {t}");
                }
            }
        };
        check(&ground.mesh, 1.);
        for sign in [1., -1.] {
            for m in mound.lay_on_soil(flat, |p| Vec2::new(p.x, sign * p.y)).unwrap() {
                check(&m, sign);
            }
        }
    }

    /// Sheet tangents match Bevy's level plane for UVs along X and Z.
    #[test]
    fn earth_is_lit_like_the_ground() {
        let f = foot(TreeKind::Oak, 0.3, 0.6, 1);
        for m in f.mound(&Earth::default()).lay(flat, same).unwrap() {
            assert!(m.tan.iter().all(|t| t.w == 1.0 && t.x > 0.5));
        }
        for m in f.mound(&Earth::default()).lay(flat, |p| Vec2::new(p.x, -p.y)).unwrap() {
            assert!(m.tan.iter().all(|t| t.w == -1.0 && t.x > 0.5));
        }
    }
    /// Litter lies on the earth and never in the wood, and most of it where the earth is thick.
    #[test]
    fn litter_gathers_in_the_hollows() {
        for (kind, seed, f) in feet() {
            let mound = f.mound(&Earth::fit(kind, &f, seed));
            let ground = |p: Vec2| p.x * 0.2;
            let spots = mound.spots(ground, 200, seed).unwrap();
            assert_eq!(spots.len(), 200, "{kind:?} {seed}");
            assert_eq!(spots, mound.spots(ground, 200, seed).unwrap());
            for (p, n) in &spots {
                assert!(p.x.hypot(p.z) >= f.outline(p.x.atan2(p.z), p.y / f.base) * f.base - 1e-4, "{kind:?} {seed}: litter in the wood");
                assert!(p.y >= ground(Vec2::new(p.x, p.z)) - 1e-4 && n.is_normalized() && n.y > 0.4, "{kind:?} {seed}: {p} {n}");
            }
            let thick = spots.iter().filter(|(p, _)| mound.rise(Vec2::new(p.x, p.z), Vec2::ZERO) > 0.02).count();
            assert!(thick > 100, "{kind:?} {seed}: only {thick} of 200 lie where the earth is thick");
        }
    }
    /// Every point outside the wood faces the way its triangles do, or dark spots show on the earth. And it lies as a flat apron, not as a ball.
    #[test]
    fn earth_is_smooth_and_flat() {
        let slope = 20f32.to_radians().tan();
        let grounds: [(&str, &dyn Fn(Vec2) -> f32); 2] = [("level", &flat), ("slope", &|p| p.x * slope)];
        let (mut worst, mut steepest) = ((0.0f32, String::new()), (0.0f32, String::new()));
        for (kind, seed, f) in feet() {
            for (name, ground) in &grounds {
                for level in [0, 1] {
                let m = &f.mound(&Earth::fit(kind, &f, seed)).lay(ground, same).unwrap()[level];
                let (coarse, fine, _) = LEVELS[level];
                let mut faces = vec![Vec3::ZERO; m.pos.len()];
                let mut steep = vec![];
                let plain = Vec3::new(ground(-Vec2::X * 0.5) - ground(Vec2::X * 0.5), 1.0, 0.0).normalize();
                for t in m.idx.chunks_exact(3) {
                    let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
                    let n = (b - a).cross(c - a);
                    for k in t { faces[*k as usize] += n }
                    if t.iter().all(|k| *k as usize >= coarse * fine) { steep.push((n.length(), n.normalize_or(plain).dot(plain).clamp(-1.0, 1.0).acos().to_degrees())) }
                }
                for i in coarse * fine..m.pos.len() - coarse {
                    let off = faces[i].normalize().dot(m.nrm[i]).clamp(-1.0, 1.0).acos().to_degrees();
                    if off > worst.0 { worst = (off, format!("{kind:?} {seed} {name}")) }
                }
                // The steepest tenth of the area.
                steep.sort_by(|a, b| b.1.total_cmp(&a.1));
                let all: f32 = steep.iter().map(|s| s.0).sum();
                let mut left = all * 0.1;
                let at = steep.iter().find(|s| { left -= s.0; left <= 0.0 }).unwrap().1;
                if at > steepest.0 { steepest = (at, format!("{kind:?} {seed} {name} {level}")) }
                }
            }
        }
        println!("off by at most {worst:?} degrees, steepest tenth from {steepest:?} degrees");
        assert!(worst.0 < 20.0, "{worst:?}");
        assert!(steepest.0 < 30.0, "{steepest:?}");
    }
    #[test]
    fn earth_gathers_uphill() {
        let f = foot(TreeKind::Oak, 0.3, 0.6, 1);
        let mound = f.mound(&Earth::default());
        for i in 0..36 {
            let p = way(i as f32 / 36.0 * TAU) * 0.6;
            let up = p.normalize() * 0.3;
            let [low, level, high] = [-up, Vec2::ZERO, up].map(|s| mound.rise(p, s));
            assert!(low <= level && level <= high);
        }
    }
    /// The same seed gives the same earth. Strange sizes and settings give a sound mesh.
    #[test]
    fn earth_is_steady_and_takes_any_foot() {
        for (base, roots) in [(0.004, 0.6), (0.3, 0.0), (0.3, 2.0), (1.5, 1.5)] {
            for kind in TreeKind::ALL {
                let f = foot(kind, base, roots, 3);
                let earth = Earth::fit(kind, &f, 3);
                let [a, b] = [0, 1].map(|_| f.mound(&earth).lay(flat, same).unwrap());
                for (a, b) in a.iter().zip(&b) {
                    assert!(a.pos == b.pos && a.nrm == b.nrm && a.pos.iter().all(|p| p.is_finite()), "{kind:?} {base} {roots}");
                }
            }
        }
        let f = foot(TreeKind::Oak, 0.3, 0.6, 1);
        for (height, reach) in [(0.0, 0.6), (0.1, 0.0), (0.1, 1e-9), (5.0, 9.0), (f32::MAX, f32::MAX), (f32::NAN, f32::NAN), (-1.0, -1.0), (0.1, f32::INFINITY)] {
            assert!(f.mound(&Earth { height, reach, seed: 1 }).lay(flat, same).unwrap()[0].pos.iter().all(|p| p.is_finite()));
        }
    }
    /// Meadows and height maps ask for every blade, so one answer only reads the table. Far away there is no earth.
    #[test]
    fn rise_is_cheap() {
        let f = foot(TreeKind::Oak, 0.3, 0.6, 1);
        let mound = f.mound(&Earth::default());
        let start = std::time::Instant::now();
        let mut sum = 0.0;
        for i in 0..1_000_000 { sum += mound.rise(Vec2::new((i % 1000) as f32 * 0.003 - 1.5, (i / 1000) as f32 * 0.003 - 1.5), Vec2::new(0.1, 0.0)) }
        println!("a million places in {:?}, sum {sum}, table {} x {}", start.elapsed(), mound.side, mound.side);
        // The limit is wide on purpose. It only catches a call that measures the foot again.
        assert!(sum > 0.0 && start.elapsed().as_secs_f32() < 3.0);
        assert!(mound.side <= 130, "{} cells a side", mound.side);
        assert_eq!(mound.rise(Vec2::splat(50.0), Vec2::ZERO), 0.0);
        assert_eq!(mound.rise(Vec2::splat(f32::NAN), Vec2::ZERO), 0.0);
    }
    /// A furrow 4 cm deep, or a step, may run across the outer edge anywhere. No lip hangs over it, near or far.
    #[test]
    fn the_outer_edge_stays_in_the_ground() {
        let furrow = |x: f32| -0.04 * (1.0 - ((x + 0.17).rem_euclid(0.34) - 0.17).abs() / 0.068).max(0.0);
        let grounds: [(&str, &dyn Fn(Vec2) -> f32); 4] = [("furrows x", &|p| furrow(p.x)), ("furrows z", &|p| furrow(p.y)), ("furrows on a slope", &|p| furrow(p.x + p.y) + p.x * 0.36), ("step", &|p| if p.x > 0.53 { -1.0 } else { 0.0 })];
        // Codex' stem without roots and earth comes first.
        let plain = (TreeKind::Oak, 0, foot(TreeKind::Oak, 0.33, 0.0, 1));
        for (kind, seed, f) in std::iter::once(plain).chain(feet()) {
            let earth = if seed == 0 { Earth { height: 0.0, ..Default::default() } } else { Earth::fit(kind, &f, seed) };
            for (name, ground) in &grounds {
                for (level, m) in f.mound(&earth).lay(ground, same).unwrap().iter().enumerate() {
                    let coarse = LEVELS[level].0;
                    let edge = &m.pos[m.pos.len() - coarse..];
                    for c in 0..coarse {
                        for i in 0..=300 {
                            let p = edge[c].lerp(edge[(c + 1) % coarse], i as f32 / 300.0);
                            let over = p.y - ground(Vec2::new(p.x, p.z));
                            assert!(over < 0.0, "{kind:?} {seed}, {name}, level {level}: the edge hangs {over} m over the ground");
                        }
                    }
                }
            }
        }
    }
    /// A hole in the ground gives no earth, and never a broken mesh. A hole far away does no harm.
    #[test]
    fn a_hole_gives_no_earth() {
        let f = foot(TreeKind::Oak, 0.33, 0.6, 1);
        let mound = f.mound(&Earth::fit(TreeKind::Oak, &f, 1));
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let half = |p: Vec2| if p.x > 0.1 { bad } else { 0.0 };
            let small = |p: Vec2| if p.distance(Vec2::new(0.9, 0.3)) < 0.1 { bad } else { 0.0 };
            let far = |p: Vec2| if p.x > 6.0 { bad } else { 0.0 };
            for hole in [&half as &dyn Fn(Vec2) -> f32, &small] {
                assert!(mound.lay(hole, same).is_none() && mound.spots(hole, 100, 1).is_none());
            }
            assert!(mound.lay(far, same).is_some() && mound.spots(far, 100, 1).is_some());
            assert!(mound.lay(flat, |p| Vec2::new(p.x, half(p))).is_none());
        }
    }
    /// The sizes we name: 2 cm to 3 m thick. No triangle without a face, no slit, and an edge in the ground.
    #[test]
    fn thin_and_thick_stems_get_sound_earth() {
        for kind in TreeKind::ALL {
            for base in [0.001, 0.01, 0.03, 0.1, 0.7, 1.5] {
                for roots in [0.0, 0.6] {
                    let f = foot(kind, base, roots, 3);
                    for (level, m) in f.mound(&Earth::fit(kind, &f, 3)).lay(flat, same).unwrap().iter().enumerate() {
                        let what = format!("{kind:?}, radius {base}, roots {roots}, level {level}");
                        let n = LEVELS[level].0 * LEVELS[level].1;
                        for t in m.idx.chunks_exact(3) {
                            let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
                            assert!((b - a).cross(c - a).length() > 0.0, "{what}: a triangle without a face");
                        }
                        assert!(m.tris() > [640, 90][level], "{what}: only {} triangles", m.tris());
                        for c in 0..n {
                            for i in 0..8 {
                                let p = m.pos[c].lerp(m.pos[(c + 1) % n], i as f32 / 8.0);
                                let wood = f.outline(p.x.atan2(p.z), p.y / f.base) * f.base;
                                assert!(p.x.hypot(p.z) < wood, "{what}: a slit of {} m", p.x.hypot(p.z) - wood);
                            }
                        }
                        // Seen from above, the edge lies outside the wood all the way.
                        let edge = &m.pos[m.pos.len() - LEVELS[level].0..];
                        for (c, p) in edge.iter().enumerate() {
                            let q = p.lerp(edge[(c + 1) % edge.len()], 0.5);
                            assert!(q.x.hypot(q.z) > f.outline(q.x.atan2(q.z), q.y / f.base) * f.base, "{what}: the edge runs into the wood");
                        }
                    }
                }
            }
        }
    }
    /// One tree stays under 3,000 triangles, also while both strips show.
    #[test]
    fn earth_and_litter_stay_in_their_budget() {
        use crate::cover::{CoverParams, Species, ecology::strew, generate_cover};
        // The most that both strips can have, whatever the tree, and the most litter.
        let [near, far] = LEVELS.map(|(coarse, fine, rings)| (1..rings.len()).map(|k| coarse * match k { 1 => 2 * fine, 2 => fine + 1, _ => 2 }).sum::<usize>());
        assert_eq!([near, far], [672, 96]);
        assert!(near + far + LITTER < 3000);
        for (kind, species, level) in [(TreeKind::Oak, Species::LeafLitter, 2), (TreeKind::Pine, Species::Needles, 3)] {
            let cover = generate_cover(&CoverParams { species, variants: 2, texture_size: 256, ..Default::default() });
            for seed in 1..=6 {
                let f = foot(kind, 0.33, 0.6, seed);
                let mound = f.mound(&Earth::fit(kind, &f, seed));
                let ground = |p: Vec2| p.x * 0.3;
                let [near, far] = mound.lay(ground, same).unwrap();
                let litter = strew(&cover, level, &mound.spots(ground, 900, seed).unwrap(), LITTER, seed);
                let all = near.tris() + far.tris() + litter.tris();
                assert!(all < 3000 && litter.tris() > LITTER - 100, "{kind:?} {seed}: {all}, litter {}", litter.tris());
            }
        }
    }
    /// The tangent follows the texture on the finished triangles, also where the texture lies askew or a bump hides between two points.
    #[test]
    fn tangents_follow_the_texture() {
        let f = foot(TreeKind::Oak, 0.33, 0.0, 1);
        let bump = |p: Vec2| 0.011 * ((p.x * 90.0).sin() + (p.y * 90.0).sin());
        for m in f.mound(&Earth { height: 0.0, ..Default::default() }).lay(flat, |p| Vec2::new(p.x + p.y, p.y)).unwrap() {
            // Only the way into the ground at the edge may tilt it. The texture itself would turn it by 45 degrees if the tangent went across it.
            let worst = m.tan.iter().map(|t| t.z.abs()).fold(0.0, f32::max);
            println!("aside by {worst}, least along x {}", m.tan.iter().map(|t| t.x).fold(1.0, f32::min));
            assert!(m.tan.iter().all(|t| t.w == 1.0) && worst < 0.1);
        }
        for (level, m) in f.mound(&Earth::default()).lay(bump, same).unwrap().iter().enumerate() {
            let (coarse, fine, _) = LEVELS[level];
            assert!(m.nrm.iter().zip(&m.tan).all(|(n, t)| n.dot(t.truncate()).abs() < 1e-3 && t.w == 1.0));
            // Up and down with the faces, not aside with a bump nobody sees. From the bump alone it would be up to 0.45.
            let worst = m.tan[coarse * fine..m.pos.len() - coarse].iter().map(|t| t.z.abs()).fold(0.0, f32::max);
            println!("bumps: aside by {worst}");
            assert!(worst < 0.2, "level {level}: {worst}");
        }
    }
}
