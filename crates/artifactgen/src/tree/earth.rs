//! Earth that has gathered against the foot of a tree. It fills the hollows between the roots, thins out on their backs and fades into the ground.
//! Lengths are in metres here, with the tree at the origin.
use super::*;
use std::f32::consts::TAU;

/// How much earth lies against a foot.
#[derive(Clone, Debug, PartialEq)]
pub struct Earth {
    /// How high it climbs in a deep hollow.
    pub height: f32,
    /// How far it runs out there. On root backs it ends much sooner.
    pub reach: f32,
    pub seed: u32,
}
impl Default for Earth {
    fn default() -> Self {
        Earth { height: 0.115, reach: 0.6, seed: 1 }
    }
}
impl Earth {
    /// The right amount for the size of this foot.
    pub fn fit(foot: &Foot, seed: u32) -> Earth {
        let size = (foot.base / 0.33).clamp(0.1, 1.5);
        Earth { height: 0.115 * size, reach: 0.6 * size, seed }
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
}
/// Steps round the wood when it is measured.
const ROUND: usize = 360;
/// Columns round the foot, and the rings from the wood outwards as shares of the reach. The first ring lies inside the wood.
const LEVELS: [(usize, &[f32]); 2] = [(48, &[0.0, 0.10, 0.34, 0.67, 1.0]), (24, &[0.0, 0.40, 1.0])];

impl Foot {
    /// Measure how earth gathers here: where much wood stands around a place, it lies thick. So a hollow fills, and a thin root end stays nearly bare.
    pub fn mound(&self, earth: &Earth) -> Mound {
        let reach = earth.reach.max(1e-3);
        let cell = reach / 12.0;
        let wood: Vec<f32> = (0..ROUND).map(|i| self.outline(i as f32 / ROUND as f32 * TAU, 0.0) * self.base).collect();
        let half = wood.iter().fold(0.0f32, |a, b| a.max(*b)) + reach * 1.3;
        let side = ((2.0 * half / cell).ceil() as usize + 1).min(512);
        let cell = 2.0 * half / (side - 1) as f32;
        let place = |i: usize| (i % side) as f32 * cell - half;
        let spot = |i: usize| Vec2::new(place(i), place(i / side));
        let mut near: Vec<f32> = (0..side * side).map(|i| {
            let p = spot(i);
            // A soft edge of one cell, so the coarse table still knows where the wood ends.
            ((ring(&wood, p.x.atan2(p.y)) - p.length()) / cell + 0.5).clamp(0.0, 1.0)
        }).collect();
        blur(&mut near, side, reach * 0.35 / cell);
        // The ends of two or three strong roots stay nearly bare.
        let mut rng = Rng::new(earth.seed as u64 ^ 0xea47);
        let bare: Vec<Vec2> = tips(&wood, 2 + rng.int(2)).into_iter().map(|i| way(i as f32 / ROUND as f32 * TAU) * wood[i] * 0.95).collect();
        let uneven = |p: Vec2, size: f32, k: u32| fbm(Vec3::new(p.x, k as f32 * 7.3, p.y) / (size * reach), 2, 0.6, earth.seed ^ (0x51 + k));
        let table = near.iter().enumerate().map(|(i, near)| {
            let p = spot(i);
            let bare = bare.iter().map(|b| (-(p - *b).length_squared() / (0.37 * reach).powi(2)).exp()).fold(0.0, f32::max);
            let k = (near * (1.0 + 0.6 * uneven(p, 0.8, 0)) - 0.07 - 0.10 * bare + 0.07 * uneven(p, 0.4, 1)) / 0.70;
            let high = k.clamp(0.0, 1.0).powf(1.45) * (1.0 - 0.85 * bare);
            // Small bays and tongues where it lies thick enough.
            let high = high + 0.18 * uneven(p, 0.25, 2) * smoothstep(0.0, 0.2, high);
            high.max(0.0) * earth.height
        }).collect();
        Mound { foot: self.clone(), reach, table, side, cell }
    }
}
impl Mound {
    /// How many metres the earth stands above the ground at `at` (x and z). `slope` says how much the ground rises for each metre along x and z;
    /// zero is level. Earth gathers on the uphill side.
    ///
    /// Cheap: it only reads four cells of a table. Grass, meadows and height maps may call it for every blade.
    pub fn rise(&self, at: Vec2, slope: Vec2) -> f32 {
        let p = at / self.cell + Vec2::splat((self.side - 1) as f32 * 0.5);
        let last = (self.side - 1) as f32;
        if !(p.x >= 0.0 && p.y >= 0.0 && p.x < last && p.y < last) { return 0.0 }
        let (x, y) = (p.x as usize, p.y as usize);
        let t = |x: usize, y: usize| self.table[y * self.side + x];
        let high = lerp(lerp(t(x, y), t(x + 1, y), p.x.fract()), lerp(t(x, y + 1), t(x + 1, y + 1), p.x.fract()), p.y.fract());
        high * (1.0 + 1.6 * slope.dot(at.normalize_or_zero())).clamp(0.4, 1.6)
    }
    /// The earth as a mesh, the near level first. Beyond that nobody sees it. Draw it with the material of your ground.
    ///
    /// `ground` is the height of your ground at x and z, seen from the tree. `uv` is the texture place of your ground there, so the pattern runs on without a seam.
    pub fn lay(&self, ground: impl Fn(Vec2) -> f32, uv: impl Fn(Vec2) -> Vec2) -> [MeshData; 2] {
        let step = self.cell * 0.6;
        let slope = |p: Vec2| Vec2::new(ground(p + Vec2::X * step) - ground(p - Vec2::X * step), ground(p + Vec2::Y * step) - ground(p - Vec2::Y * step)) / (2.0 * step);
        let top = |p: Vec2| ground(p) + self.rise(p, slope(p));
        // Where the wood comes out of the earth. On a slope that is higher or lower than at the middle.
        let base = self.foot.base;
        let wood: Vec<f32> = (0..ROUND).map(|i| {
            let a = i as f32 / ROUND as f32 * TAU;
            let mut r = self.foot.outline(a, 0.0) * base;
            for _ in 0..5 { r = (r + self.foot.outline(a, (top(way(a) * r) / base).max(-self.foot.depth)) * base) * 0.5 }
            r
        }).collect();
        LEVELS.map(|(columns, rings)| self.strip(&wood, columns, rings, &ground, &top, &uv))
    }
    fn strip(&self, wood: &[f32], columns: usize, rings: &[f32], ground: &impl Fn(Vec2) -> f32, top: &impl Fn(Vec2) -> f32, uv: &impl Fn(Vec2) -> Vec2) -> MeshData {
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
            (2..40).map(far).find(|d| self.rise(way(*a) * (r + d), Vec2::ZERO) < 0.002 * scale).unwrap_or(far(40))
        }).collect();
        let out: Vec<f32> = (0..columns).map(|c| (out[(c + columns - 1) % columns] + 2.0 * out[c] + out[(c + 1) % columns]) * 0.25).collect();
        // The first ring hides in the wood, also halfway between two columns in a narrow hollow.
        let mut hide = vec![0.03 * scale; columns];
        let inner = |c: usize, hide: f32| {
            let p = way(turn[c]) * (ring(wood, turn[c]) - hide).max(0.0);
            Vec3::new(p.x, top(p), p.y)
        };
        for _ in 0..12 {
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
        let mut m = MeshData::default();
        let step = self.cell * 0.6;
        for (k, share) in rings.iter().enumerate() {
            for c in 0..columns {
                let r = ring(wood, turn[c]);
                let p = way(turn[c]) * if k == 0 { (r - hide[c]).max(0.0) } else { r + share * out[c] };
                let edge = k + 1 == rings.len();
                // The last ring lies under the ground and is lit like it.
                let high: &dyn Fn(Vec2) -> f32 = if edge { ground } else { top };
                let tilt = |v: Vec2| (high(p - v * step) - high(p + v * step)) / (2.0 * step);
                let n = Vec3::new(tilt(Vec2::X), 1.0, tilt(Vec2::Y)).normalize();
                let change = |v: Vec2| (uv(p + v * step) - uv(p - v * step)) / (2.0 * step);
                let (x, z) = (change(Vec2::X), change(Vec2::Y));
                let u = Vec3::new(x.x, 0.0, z.x);
                let t = (u - n * u.dot(n)).normalize_or(basis(n).0);
                // The same side as Bevy's plane and our own sheets, or the light falls on the bumps from the wrong side.
                let hand = if n.cross(t).dot(Vec3::new(x.y, 0.0, z.y)) > 0.0 { -1.0 } else { 1.0 };
                let y = high(p) - if edge { 0.02 * scale } else { 0.0 };
                m.push(Vec3::new(p.x, y, p.y), n, uv(p), t.extend(hand), Vec2::ZERO);
            }
        }
        m.aux.clear();
        for k in 0..rings.len() - 1 {
            for c in 0..columns {
                let at = |k: usize, c: usize| (k * columns + c % columns) as u32;
                m.idx.extend([at(k, c), at(k + 1, c), at(k + 1, c + 1), at(k, c), at(k + 1, c + 1), at(k, c + 1)]);
            }
        }
        m
    }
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
    use crate::skin::TreeKind;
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
            let mound = f.mound(&Earth::fit(&f, seed));
            for (name, ground) in &grounds {
                for (level, m) in mound.lay(ground, same).iter().enumerate() {
                    let what = format!("{kind:?} {seed}, {name}, level {level}");
                    let (columns, rings) = LEVELS[level];
                    assert_eq!(m.tris(), columns * (rings.len() - 1) * 2);
                    assert!(m.pos.iter().chain(&m.nrm).all(|p| p.is_finite()) && m.tan.iter().all(|t| t.is_finite()), "{what}");
                    for c in 0..columns {
                        let (p, q) = (m.pos[c], m.pos[(c + 1) % columns]);
                        for i in 0..8 {
                            let p = p.lerp(q, i as f32 / 8.0);
                            let wood = f.outline(p.x.atan2(p.z), p.y / f.base) * f.base;
                            assert!(p.x.hypot(p.z) < wood, "{what}: a slit of {} m between wood and earth", p.x.hypot(p.z) - wood);
                        }
                        let end = m.pos[m.pos.len() - columns + c];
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
    /// Deep in the hollows, thin on the backs, and never a ring of one height.
    #[test]
    fn earth_fills_hollows_and_spares_the_backs() {
        for (kind, seed, f) in feet().filter(|f| f.0 != TreeKind::Birch) {
            let mound = f.mound(&Earth::fit(&f, seed));
            let mut at: Vec<(f32, f32)> = (0..360).map(|i| {
                let a = i as f32 / 360.0 * TAU;
                let r = f.outline(a, 0.0);
                (r, mound.rise(way(a) * r * f.base, Vec2::ZERO))
            }).collect();
            at.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mean = |v: &[(f32, f32)]| v.iter().map(|x| x.1).sum::<f32>() / v.len() as f32;
            let (hollow, back) = (mean(&at[..60]), mean(&at[330..]));
            let most = at.iter().map(|x| x.1).fold(0.0, f32::max);
            println!("{kind:?} {seed}: hollows {:.1} cm, backs {:.1} cm, most {:.1} cm", hollow * 100.0, back * 100.0, most * 100.0);
            assert!(hollow > 1.5 * back && hollow > 0.03 && most < 0.15, "{kind:?} {seed}: hollows {hollow}, backs {back}, most {most}");
        }
    }
    /// Its tangents point like those of Bevy's level plane, where the pattern runs with x and z.
    #[test]
    fn earth_is_lit_like_the_ground() {
        let f = foot(TreeKind::Oak, 0.3, 0.6, 1);
        for m in f.mound(&Earth::default()).lay(flat, same) {
            assert!(m.tan.iter().all(|t| t.w == 1.0 && t.x > 0.5));
        }
        for m in f.mound(&Earth::default()).lay(flat, |p| Vec2::new(p.x, -p.y)) {
            assert!(m.tan.iter().all(|t| t.w == -1.0 && t.x > 0.5));
        }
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
                let earth = Earth::fit(&f, 3);
                let [a, b] = [0, 1].map(|_| f.mound(&earth).lay(flat, same));
                for (a, b) in a.iter().zip(&b) {
                    assert!(a.pos == b.pos && a.nrm == b.nrm && a.pos.iter().all(|p| p.is_finite()), "{kind:?} {base} {roots}");
                }
            }
        }
        let f = foot(TreeKind::Oak, 0.3, 0.6, 1);
        for (height, reach) in [(0.0, 0.6), (0.1, 0.0), (0.1, 1e-9), (5.0, 9.0)] {
            assert!(f.mound(&Earth { height, reach, seed: 1 }).lay(flat, same)[0].pos.iter().all(|p| p.is_finite()));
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
}
