//! Noise that knows whether it lives on a repeating tile or on a real shape, so one material serves both.
use crate::util::*;
use glam::{Vec2, Vec3};

#[derive(Clone, Debug)]
pub struct Space {
    /// The tile in metres. None for a real shape, which never repeats.
    pub wrap: Option<Vec2>,
    pub seed: u32,
    /// Tiles with the same seed and another variant differ in the middle and agree along every edge.
    pub variant: u32,
    /// The smallest thing worth showing, in metres. Anything finer than a pixel only makes it flicker.
    pub least: f32,
}
/// One seed of a grid of cells.
pub(super) struct Seed {
    pub id: u32,
    /// Where it lies, in cells from the corner of the cell that was asked for.
    pub at: Vec3,
    /// From the seed to the place that was asked for, in cells.
    pub off: Vec3,
    /// Where it lies, in metres on the tile, and how many tiles further on this copy is.
    pub seat: Vec3,
    pub turn: [i32; 2],
}
struct Grid {
    cell: Vec3,
    n: [i32; 2],
}
impl Space {
    pub fn solid(seed: u32, least: f32) -> Space {
        Space { wrap: None, seed, variant: 0, least }
    }
    fn grid(&self, cell: Vec3) -> Grid {
        match self.wrap {
            None => Grid { cell, n: [0, 0] },
            Some(w) => {
                let n = (w / cell.truncate()).round().max(Vec2::ONE);
                Grid { cell: (w / n).extend(cell.z), n: [n.x as i32, n.y as i32] }
            }
        }
    }
    fn hash(&self, g: &Grid, c: [i32; 3], salt: u32) -> u32 {
        let base = self.seed.wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca6b);
        if g.n[0] == 0 {
            return hash3(c[0], c[1], c[2], base);
        }
        let (x, y) = (c[0].rem_euclid(g.n[0]), c[1].rem_euclid(g.n[1]));
        let rim = |i: i32, n: i32| { let w = (n / 8).max(1); i <= w || i >= n - w };
        let own = if rim(x, g.n[0]) || rim(y, g.n[1]) { 0 } else { hash_u32(self.variant) };
        hash3(x, y, c[2], base ^ own)
    }
    /// Smooth noise in about -1..1 with a cell of its own size on each axis.
    pub fn noise3(&self, p: Vec3, cell: Vec3, salt: u32) -> f32 {
        let g = self.grid(cell);
        let q = p / g.cell;
        let f = q.floor();
        let d = q - f;
        let w = d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
        let at = |i: i32, j: i32, k: i32| {
            let h = self.hash(&g, [f.x as i32 + i, f.y as i32 + j, f.z as i32 + k], salt);
            const S: f32 = 1.0;
            const V: [[f32; 3]; 12] = [[S, S, 0.0], [-S, S, 0.0], [S, -S, 0.0], [-S, -S, 0.0], [S, 0.0, S], [-S, 0.0, S], [S, 0.0, -S], [-S, 0.0, -S], [0.0, S, S], [0.0, -S, S], [0.0, S, -S], [0.0, -S, -S]];
            let v = V[(h % 12) as usize];
            v[0] * (d.x - i as f32) + v[1] * (d.y - j as f32) + v[2] * (d.z - k as f32)
        };
        let row = |j, k| lerp(at(0, j, k), at(1, j, k), w.x);
        lerp(lerp(row(0, 0), row(1, 0), w.y), lerp(row(0, 1), row(1, 1), w.y), w.z)
    }
    pub fn noise(&self, p: Vec3, cell: f32, salt: u32) -> f32 {
        self.noise3(p, Vec3::splat(cell), salt)
    }
    /// Octaves from `cell` down to what a pixel can show.
    pub fn fbm3(&self, p: Vec3, cell: Vec3, oct: u32, hurst: f32, salt: u32) -> f32 {
        let (mut s, mut c, gain, mut a) = (0.0, cell, 2f32.powf(-hurst), 1.0);
        for o in 0..oct {
            if c.min_element() < self.least && o > 0 {
                break;
            }
            // Each octave starts elsewhere in depth, so their zeros never line up.
            s += a * self.noise3(p + Vec3::Z * c.z * 0.37 * o as f32, c, salt.wrapping_add(o * 101));
            a *= gain;
            c *= 0.5;
        }
        s
    }
    pub fn fbm(&self, p: Vec3, cell: f32, oct: u32, hurst: f32, salt: u32) -> f32 {
        self.fbm3(p, Vec3::splat(cell), oct, hurst, salt)
    }
    fn points(&self, p: Vec3, cell: Vec3, salt: u32, mut each: impl FnMut(u32, Vec3)) -> Grid {
        let g = self.grid(cell);
        let q = p / g.cell;
        let f = q.floor();
        for k in -1..=1 {
            for j in -1..=1 {
                for i in -1..=1 {
                    let c = f + Vec3::new(i as f32, j as f32, k as f32);
                    let h = self.hash(&g, [c.x as i32, c.y as i32, c.z as i32], salt);
                    each(h, q - c - Vec3::new(unit(h), unit(hash_u32(h ^ 0x55)), unit(hash_u32(h ^ 0xaa1))));
                }
            }
        }
        g
    }
    /// Seeds within `reach` metres of `p`, near the plane through it that faces `n`: a name, and the way there in metres.
    pub(crate) fn near(&self, p: Vec3, cell: f32, reach: f32, n: Vec3, salt: u32, mut each: impl FnMut(u32, Vec3)) {
        let g = self.grid(Vec3::splat(cell));
        let q = p / g.cell;
        let f = q.floor();
        let into = q - f;
        let wide = (reach / g.cell.min_element()).ceil() as i32;
        for k in -wide..=wide {
            for j in -wide..=wide {
                for i in -wide..=wide {
                    let c = Vec3::new(i as f32, j as f32, k as f32);
                    // Half the diagonal of a cell, and what the caller calls near.
                    if (c + 0.5 - into).dot(n).abs() > 1.49 {
                        continue;
                    }
                    let h = self.hash(&g, [f.x as i32 + i, f.y as i32 + j, f.z as i32 + k], salt);
                    each(h, (c + Vec3::new(unit(h), unit(hash_u32(h ^ 0x55)), unit(hash_u32(h ^ 0xaa1))) - into) * g.cell);
                }
            }
        }
    }
    /// The size of a cell in metres after it was fitted to the tile.
    pub(super) fn fitted(&self, cell: Vec3) -> Vec3 {
        self.grid(cell).cell
    }
    /// The seeds round a place, and the size of a cell in metres after it was fitted to the tile.
    /// On a tile they lie in one plane, and every seed nearer than two cells is among them. On a real shape it is one cell.
    pub(super) fn seeds(&self, p: Vec3, cell: Vec3, salt: u32) -> (Vec3, Vec<Seed>) {
        let g = self.grid(cell);
        let q = p / g.cell;
        let f = q.floor();
        // Every variant has its own seeds everywhere. Whoever asks takes care of the rim.
        let base = self.seed.wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca6b) ^ if self.variant == 0 { 0 } else { hash_u32(self.variant) };
        let (deep, wide) = if self.wrap.is_some() { (0, 2) } else { (1, 1) };
        let mut all = Vec::with_capacity(27);
        for k in -deep..=deep {
            for j in -wide..=wide {
                for i in -wide..=wide {
                    let c = f + Vec3::new(i as f32, j as f32, k as f32);
                    let mut n = [c.x as i32, c.y as i32, c.z as i32];
                    let mut turn = [0, 0];
                    if deep == 0 {
                        turn = [n[0].div_euclid(g.n[0]), n[1].div_euclid(g.n[1])];
                        (n[0], n[1]) = (n[0].rem_euclid(g.n[0]), n[1].rem_euclid(g.n[1]));
                    }
                    let h = hash3(n[0], n[1], n[2], base);
                    // Away from the corners of its cell, so no two seeds touch.
                    let r = |k: u32| lerp(0.18, 0.82, unit(hash_u32(h ^ k)));
                    let at = Vec3::new(r(0x51), r(0x55), if deep == 0 { q.z - f.z } else { r(0xaa1) });
                    let seat = (Vec3::new(n[0] as f32, n[1] as f32, if deep == 0 { 0.0 } else { n[2] as f32 }) + if deep == 0 { at.with_z(0.0) } else { at }) * g.cell;
                    all.push(Seed { id: h, at: c - f + at, off: q - c - at, seat, turn });
                }
            }
        }
        (g.cell, all)
    }
    /// The nearest seed: distance to the border with the next one (cell units), its name, and where we are from it (cell units).
    pub fn cells(&self, p: Vec3, cell: Vec3, salt: u32) -> (f32, u32, Vec3) {
        self.cells_where(p, cell, salt, |_| true)
    }
    /// The same, but only seeds count whose offset from us, in metres, passes `keep`.
    pub fn cells_where(&self, p: Vec3, cell: Vec3, salt: u32, keep: impl Fn(Vec3) -> bool) -> (f32, u32, Vec3) {
        let size = self.grid(cell).cell;
        let mut near = [(9f32, 0u32, Vec3::ZERO); 27];
        let mut n = 0;
        let mut best = 0;
        self.points(p, cell, salt, |h, d| {
            near[n] = (d.length_squared() + if keep(-d * size) { 0.0 } else { 1e3 }, h, d);
            if near[n].0 < near[best].0 {
                best = n;
            }
            n += 1;
        });
        let b = near[best];
        let mut gap = 9f32;
        for (i, q) in near.iter().enumerate() {
            let between = q.2 - b.2;
            if i != best && between.length_squared() > 1e-9 {
                gap = gap.min((q.0 - b.0) / (2.0 * between.length()));
            }
        }
        (gap, b.1, b.2)
    }
    /// Flat tilted faces that meet in creases, the way brittle stone breaks. About -0.5..0.5.
    pub fn facets(&self, p: Vec3, cell: Vec3, soft: f32, salt: u32) -> f32 {
        let mut near = [(9f32, 0f32); 27];
        let mut n = 0;
        self.points(p, cell, salt, |h, d| {
            let t = Vec3::new(unit(hash_u32(h ^ 3)), unit(hash_u32(h ^ 4)), unit(hash_u32(h ^ 5))) - 0.5;
            near[n] = (d.length_squared(), d.dot(t) * 1.3 + (unit(hash_u32(h ^ 6)) - 0.5) * 0.55);
            n += 1;
        });
        let best = near.iter().fold(9f32, |a, b| a.min(b.0));
        let (s, w) = near.iter().fold((0.0, 0.0), |(s, w), (d, v)| { let g = (-(d - best) / soft).exp(); (s + v * g, w + g) });
        s / w
    }
    /// Cuts a line into stretches of about `len`: the number of the stretch, its start and its end.
    /// `row` picks the pattern. Tiles that differ in the middle still agree near their left and right edge, and all along if `keep`.
    pub fn stretch(&self, x: f32, len: f32, jitter: f32, shift: f32, row: u32, salt: u32, across: bool, keep: bool) -> (u32, f32, f32) {
        let side = self.wrap.map(|w| if across { w.x } else { w.y });
        let n = side.map_or(0, |s| (s / len).round().max(1.0) as i32);
        let len = side.map_or(len, |s| s / n as f32);
        let x = x / len - shift;
        let name = |i: i32| {
            let k = if n > 0 { i.rem_euclid(n) } else { i };
            // Only what lies well inside the tile may change with the variant.
            let at = (k as f32 + shift + 0.5).rem_euclid(n.max(1) as f32);
            let own = if n > 6 && across && !keep && at > 2.5 && at < n as f32 - 2.5 { hash_u32(self.variant) } else { 0 };
            hash3(k, row as i32, across as i32, self.seed.wrapping_mul(0x9e37_79b1) ^ salt ^ own)
        };
        let edge = |i: i32| i as f32 + jitter * (unit(hash_u32(name(i) ^ 0x31)) - 0.5) * 0.9;
        let mut i = x.floor() as i32;
        if x < edge(i) {
            i -= 1;
        } else if x >= edge(i + 1) {
            i += 1;
        }
        (name(i), (edge(i) + shift) * len, (edge(i + 1) + shift) * len)
    }
}
