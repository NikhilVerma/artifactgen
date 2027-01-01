//! Bark grown on the leader and packed into full-width strips.
use super::*;
mod paper;
use crate::skin::{Heights, Sheet, SheetParams};
pub(super) use paper::{Scar, age, paper_lengths};
// Physical units in mm. A ring keeps its height for its whole life.
// u follows a piece of the circumference as the radius increases.
const N: usize = 256;
const ROWS: usize = 1200;

fn index(x: i32, y: usize) -> usize {
    y * N + (x as usize & (N - 1))
}
fn start(y: usize) -> usize {
    (y as f32 * 0.078) as usize
}
fn size(age: usize) -> f32 {
    0.04 + 0.96 * (age as f32 / 120.).powf(0.68)
}
#[derive(Clone, Copy, Default)]
struct Break {
    id: u32,
    u: f32,
    row: usize,
    born: usize,
    width: f32,
    share: f32,
    depth: f32,
    tip: f32,
    inner_pull: f32,
    seam: f32,
}
struct Shell {
    u: f32,
    row: usize,
    year: usize,
    shed: usize,
    rx: f32,
    ry: f32,
    lean: f32,
    curl: f32,
    id: u32,
}
// The crown expresses development, not a measured date. Use eight to
// 120 growing seasons. A row starts when the leader first reaches it.
// Diameter is measured along the complete leader, before LOD pruning.
struct GrowthProfile {
    oak: bool,
    years: usize,
    rings: [f32; 121],
    rows: Vec<(usize, f32)>,
}
impl GrowthProfile {
    fn new(oak: bool, age: f32, cm: &[f32], diameter: &dyn Fn(usize, f32) -> f32) -> Self {
        let years = (8. + 112. * age).round() as usize;
        let rows = (0..ROWS)
            .map(|i| {
                let born = start(i) * years / 120;
                let row = i as f32;
                let band = cm.partition_point(|&end| end < row).min(cm.len() - 1);
                let from = if band == 0 { 0. } else { cm[band - 1] };
                let mm =
                    diameter(band, ((row - from) / (cm[band] - from)).min(1.)).clamp(5., 2000.);
                (born, mm)
            })
            .collect();
        // All the cuts of a given age use the same growth increment.
        let rings = std::array::from_fn(size);
        Self {
            oak,
            years,
            rings,
            rows,
        }
    }

    fn diameter(&self, y: usize, year: usize) -> f32 {
        let (born, mm) = self.rows[y];
        mm * self.rings[year.saturating_sub(born)] / self.rings[self.years - born]
    }

    fn thick(&self, y: usize, year: usize) -> f32 {
        let local = year.saturating_sub(self.rows[y].0) as f32;
        let mm = self.diameter(y, year);
        if self.oak {
            // Older field oaks retain deeper banks of cork on large rings.
            let extra = 1. + 0.32 * smoothstep(670., 1080., mm);
            return (1. + 0.29 * local).min(1. + 0.079 * mm) * extra;
        }
        let plates =
            smoothstep(145., 270., mm).max(smoothstep(25., 57., local) * smoothstep(95., 195., mm));
        let cork = (1. + 0.072 * mm).min(1. + 0.38 * local);
        lerp(1. + 0.009 * mm, cork, plates)
    }
}

struct Trunk {
    leader_height: f32,
    growth: GrowthProfile,
    oak: bool,
    shaded: f32,
    girth: f32,
    rng: Rng,
    strain: Vec<f32>,
    weak: Vec<f32>,
    relief: Vec<f32>,
    cuts: Vec<Break>,
    closed: Vec<u8>,
    ends: Vec<(CrossCrack, usize)>,
    shells: Vec<Shell>,
    turn: Vec<f32>,
    scars: Vec<(f32, usize, f32)>,
}
impl Trunk {
    fn new(oak: bool, seed: u32, foot: &Foot, growth: GrowthProfile) -> Self {
        let mut rng = Rng::new(seed as u64 ^ if oak { 1980 } else { 2855 });
        let mut turn = vec![0.; N * ROWS];
        // Trace the flanks of each actual root. Across a hollow the
        // neighbouring radii rise to either side, releasing the outer ribs.
        let mut pull = vec![1.; N * ROWS];
        let mut radius = [1.; N];
        let mut previous = [1.; N];
        let top = foot.base * foot.top;
        // These paths share all their root rings. Build each outline once.
        let surface = super::foot::Surface::new(foot);
        let stretch: Vec<_> = (0..32)
            .map(|i| surface.along(i as f32 / 32., 0.) / top.max(0.01))
            .collect();
        for y in (0..((top * 100.).ceil() as usize).min(ROWS)).rev() {
            foot.radii(y as f32 * 0.01 / foot.base, &mut radius);
            for x in 0..N {
                let i = index(x as i32, y);
                let left = radius[(x + N - 3) % N];
                let right = radius[(x + 3) % N];
                let slope = (right - left) * N as f32 / (6. * std::f32::consts::TAU);
                let fall = (radius[x] - previous[x]) * foot.base * 100.;
                let length = lerp(
                    stretch[x / 8],
                    stretch[(x / 8 + 1) % 32],
                    (x % 8) as f32 / 8.,
                );
                // Oak U already bends along the flare. A second deflection
                // from the widening root would turn the splits across it.
                let limit = if oak { 0.085 } else { 0.84 };
                turn[i] = (slope * fall / (1. + slope * slope) * 1.35).clamp(-limit, limit);
                pull[i] = (1.
                    + 0.33 * (length - 1.) * (1. - y as f32 * 0.01 / top)
                    + 0.9 * (left + right - 2. * radius[x]))
                    .clamp(0.75, 1.48);
            }
            previous = radius;
        }
        let mut scars = Vec::new();
        for _ in 0..65 {
            let x = rng.int(N) as i32;
            let y = 110 + rng.int(ROWS - 160) as i32;
            // Lost shoots at the same whorl leave a loose cluster.
            // A whorl occupies a few cm in its former year's extension.
            let y = if !oak && y > 475 && growth.years >= 85 {
                let ring = y / 48;
                ring * 48 + 9 + (hash_u32(seed ^ ring as u32) % 28) as i32 + x % 7
            } else {
                y
            };
            let r = 10. + 16. * unit(hash3(x, y, 0, 12));
            scars.push((x as f32 / N as f32, y as usize, r));
            for dy in -25..26 {
                for dx in -18..19 {
                    let p = Vec2::new(dx as f32, dy as f32 * 0.55);
                    turn[index(x + dx, (y + dy) as usize)] -=
                        0.038 * p.x * p.y * (-p.length_squared() * 0.013).exp();
                }
            }
        }
        let weak = (0..N * ROWS)
            .map(|i| rng.range(0.67, 1.42) / pull[i])
            .collect();
        let old = !oak && growth.years > 50;
        Self {
            leader_height: 0.,
            growth,
            oak,
            shaded: unit(hash_u32(seed ^ 0xd914)) * std::f32::consts::TAU,
            girth: (foot.base * std::f32::consts::TAU * 1000.).clamp(240., 6400.),
            rng,
            weak,
            turn,
            scars,
            strain: vec![0.; N * ROWS],
            relief: vec![0.; N * ROWS],
            cuts: vec![],
            closed: if old {vec![0;ROWS*N]} else {vec![]},
            ends: vec![],
            shells: vec![],
        }
    }
    fn wide_oak(&self) -> f32 {
        if self.oak {
            smoothstep(2200., 3300., self.girth)
        } else {
            0.
        }
    }
    fn year(&mut self, yr: usize) {
        // A step in columns covers more wood on a wider trunk. Keep the
        // sideways drift and the exclusion gap in physical units. The
        // extra girth opens more longitudinal splits instead.
        let wide = self.wide_oak();
        let spacing = lerp(1., 2120. / self.girth, wide);
        let old_pine = if self.oak {
            0.
        } else {
            smoothstep(50., 89., self.growth.years as f32)
        };
        let wander = spacing * lerp(1., 0.33, wide);
        let start = |y: usize| self.growth.rows[y].0;
        let rows = self.growth.rows.partition_point(|r| r.0 < yr);
        let rings = &self.growth.rings;
        let du = self.girth / N as f32 / rings[self.growth.years];
        self.relief.fill(0.);
        let mut opened = vec![Vec::<f32>::new(); ROWS];
        for b in &mut self.cuts {
            let age = yr - start(b.row);
            let stretch = rings[age] - rings[age - 1];
            // A compliant split takes up growth on either side. As its floor
            // accumulates new cork, some of the pull returns to the floor.
            let t = self.growth.thick(b.row, yr);
            b.width += stretch * b.share * b.tip;
            b.depth = (b.depth + 0.135 * b.tip).min(t * 0.86);
            // A compliant split relieves a wider strip for its whole life.
            // Its neighbours can keep growing closer on the stiffer banks.
            let release = 1. + wide * (unit(hash_u32(b.id ^ 0x52d)) - 0.5) * 0.93;
            // The thick basal plates carry the tension further. A split
            // releases a wider strip than it does in the thin upper cork.
            let bank = old_pine * (1. - smoothstep(115., 510., b.row as f32));
            let reach = release * (t * (1.38 + 0.45 * bank) + 4.) / du / rings[age];
            let x = b.u * N as f32;
            opened[b.row].push(x);
            if yr - b.born > 22 {
                b.inner_pull += stretch * b.share;
                if b.inner_pull > 1.35 {
                    b.seam += stretch * b.share * b.tip
                }
            }
            for k in x.floor() as i32 - reach.ceil() as i32..=x.ceil() as i32 + reach.ceil() as i32
            {
                let free = (1. - ((k as f32 - x) / reach).abs()).max(0.) * b.tip;
                let j = index(k, b.row);
                self.relief[j] = self.relief[j].max(free);
            }
        }
        for y in 0..rows {
            let age = yr.saturating_sub(start(y));
            if age < 4 {
                continue;
            }
            let delta = (rings[age] / rings[age - 1] - 1.) * smoothstep(3., 18., age as f32);
            // Young skin stretches. A little strain remains when the first
            // thick cork stops stretching and the stem begins to split.
            let delta = if !self.oak {
                delta * lerp(0.18, 1.45, smoothstep(2., 4., self.growth.thick(y, yr)))
            } else {
                delta
            };
            for i in y * N..(y + 1) * N {
                let strain = &mut self.strain[i];
                *strain = (*strain + delta) * (0.974 - 0.76 * self.relief[i]);
            }
        }
        for _ in 0..rows * 2 {
            let row = self.rng.int(rows);
            let x = self.rng.int(N);
            let j = row * N + x;
            if self.strain[j] < 0.34 * self.weak[j] || self.growth.thick(row, yr) < 3. {
                continue;
            }
            let age = yr - start(row);
            let thickness0 = self.growth.thick(row, yr);
            let reach = (thickness0 * 1.50 + 4.) / du / rings[age];
            let share = self.rng.range(0.6, 1.52) * (thickness0 * 1.36 + 5.);
            let run = self
                .rng
                .range(7. + 36. * wide, if self.oak { 83. } else { 22. })
                * (0.7 + thickness0 * 0.045)
                * (1. + 0.33 * old_pine * (1. - smoothstep(115., 510., row as f32)));
            let drift = self.rng.range(-0.18, 0.18);
            let mut arms = Vec::new();
            for sign in [-1, 1] {
                let n = (run * self.rng.range(0.45, 1.65)) as i32;
                let mut pos = x as f32;
                let mut slope = drift * sign as f32;
                let first = arms.len();
                let mut met = false;
                for k in (if sign == 1 { 1 } else { 0 })..n {
                    let y = (row as i32 + sign * k) as usize;
                    if y >= rows || start(y) + 2 >= yr {
                        break;
                    }
                    let i = index(pos.round() as i32, y);
                    // Stop at the first existing free edge, even if it
                    // opened earlier in this same year. Limit each step so
                    // the tip cannot leap across that edge between rings.
                    let nearest = opened[y]
                        .iter()
                        .map(|v| (*v - pos + 128.).rem_euclid(256.) - 128.)
                        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
                        .unwrap_or(256.);
                    if nearest.abs() < (2.7 - 0.36 * wide) * spacing {
                        if k < 2 {
                            break;
                        }
                        pos += nearest;
                        met = true;
                    } else if k > 6 && wide > 0. && nearest.abs() < 3.4 * spacing {
                        // Only the last part turns into a neighbouring split.
                        pos += 0.16 * wide * nearest;
                    }
                    if !met && k > 2 && self.strain[i] < 0.017 {
                        break;
                    }
                    let tip = 1.;
                    arms.push(Break {
                        id: self.cuts.len() as u32,
                        inner_pull: 0.,
                        seam: 0.,
                        u: (pos / N as f32).rem_euclid(1.),
                        row: y,
                        born: yr,
                        width: 0.32 * tip,
                        share,
                        depth: 0.45,
                        tip,
                    });
                    if met {
                        break;
                    }
                    let a = pos.round() as i32;
                    let toward = self.relief[index(a + 2, y)] - self.relief[index(a - 2, y)];
                    for d in -(reach as i32)..=reach as i32 {
                        self.strain[index(a + d, y)] *= (d as f32 / reach).abs().min(1.);
                    }
                    slope = 0.73 * slope
                        + self.rng.range(-0.32, 0.32)
                        + 0.16 * toward
                        + 0.14 * (self.weak[index(a - 1, y)] - self.weak[index(a + 1, y)]);
                    pos +=
                        wander * (slope + (drift + self.turn[i]) * sign as f32).clamp(-1.15, 1.15);
                }
                let len = arms.len() - first;
                for (j, b) in arms[first..].iter_mut().enumerate() {
                    let remaining = (len - j) as f32;
                    let tip = smoothstep(0., (len as f32 * 0.62).max(3.), remaining);
                    b.tip = if met { 0.55 + tip * 0.45 } else { tip };
                }
            }
            if arms.len() > 3 {
                for b in &arms {
                    opened[b.row].push(b.u * N as f32);
                }
                self.cuts.extend(arms);
            }
        }
        // Each new shell has its own lifetime. Short-lived scales uncover
        // younger cork, especially on the thinner, higher pine stem.
        for _ in 0..rows * (if self.oak { 1 } else { 3 }) {
            let row = self.rng.int(rows);
            let age = yr.saturating_sub(start(row));
            if age < 2 || !self.rng.chance(rings[age]) {
                continue;
            }
            let u = self.rng.f();
            let i = index((u * N as f32) as i32, row);
            let t = self.growth.thick(row, yr);
            let life = if self.oak {
                self.rng.range(25., 95.)
            } else {
                self.rng.range(2., 14.) + 0.53 * t
            };
            // The upper skin sheds small pieces before they can build
            // into thick plates. Keep the same sequence of growth sites.
            let paper = if self.oak {
                0.
            } else {
                smoothstep(520., 670., row as f32)
            };
            let scale = self.rng.range(5., 21.)
                * if self.oak {
                    1.
                } else {
                    lerp(0.56, 1., smoothstep(18., 56., age as f32))
                };
            let rx = (scale + 0.09 * t) * (1. + paper * (0.12 + 1.12 * smoothstep(9., 21., scale)));
            let juvenile = if self.oak {
                0.
            } else {
                1. - smoothstep(22., 45., self.growth.years as f32)
            };
            let rx = rx * (1. - 0.36 * juvenile);
            let rx = lerp(rx, 1.02 * scale, old_pine * paper);
            let ry = rx
                * self.rng.range(
                    1.1 + 0.94 * juvenile,
                    if self.oak { 4.6 } else { 2.9 + 0.85 * juvenile },
                );
            let ry = ry * (1. - 0.36 * old_pine * paper);
            self.shells.push(Shell {
                u,
                row,
                year: yr,
                shed: yr + (life * (1. - 0.42 * self.relief[i])) as usize,
                rx,
                ry,
                lean: self.turn[i] + self.rng.range(-0.32, 0.32),
                curl: self.rng.range(0.3, 1.65),
                id: self.rng.u32(),
            });
            // Neighbouring pieces lift from the same drying sheet. Lower
            // edges overlap and only the free margin casts a shadow.
            if juvenile > 0. {
                let parent = self.shells.last().unwrap();
                let mut patches = Rng::new(parent.id as u64);
                let turn = parent.lean;
                let count = (patches.range(1., 5.) * juvenile) as usize;
                for j in 0..count {
                    let r = patches.range(0.38, 0.92) * rx;
                    self.shells.push(Shell {
                        u: (u + (patches.range(-1.1, 1.1) + turn * j as f32) * rx / self.girth)
                            .rem_euclid(1.),
                        row: (row + (j + 1) * (ry / 13.).ceil() as usize).min(ROWS - 1),
                        year: yr,
                        shed: yr + 2 + patches.int(8),
                        rx: r,
                        ry: r * patches.range(1.8, 3.6),
                        lean: turn + patches.range(-0.18, 0.18),
                        curl: patches.range(0.2, 0.75),
                        id: patches.u32(),
                    });
                }
            }
        }
        if !self.closed.is_empty() && yr>50 && yr.is_multiple_of(6) {
            self.close_plates(yr);
        }
    }
    // Old outer cork also shrinks along the grain. Follow each piece
    // between the same two open margins. A transverse tear completes
    // one plate and becomes the start of the next. The neighbouring
    // pair has its own load and does not inherit this tear.
    fn close_plates(&mut self, year: usize) {
        #[derive(Default)]
        struct Run {
            banks: Vec<(Break, Break)>,
            load: f32,
            joined: bool,
        }
        let mut rows = vec![Vec::new(); ROWS];
        for b in &self.cuts {
            if b.depth >= 2. && b.width > 1. {
                rows[b.row].push(*b);
            }
        }
        let mut previous = Vec::<Run>::new();
        let mut next = Vec::new();

        let distance = |a: f32, b: f32| ((a - b + 0.5).rem_euclid(1.) - 0.5).abs() * self.girth;
        for (y, row) in rows.iter_mut().enumerate() {
            let cork = self.growth.thick(y, year);
            let ready = smoothstep(23.5, 29., cork) * smoothstep(50., 89., year as f32);
            if ready <= 0. || row.len() < 2 {
                previous.clear();
                continue;
            }
            row.sort_unstable_by(|a, b| a.u.total_cmp(&b.u));
            next.clear();
            for (i, &left) in row.iter().enumerate() {
                let right = row[(i + 1) % row.len()];
                let key = hash3(left.id as i32, right.id as i32, 0, 0x154d);
                if ready < unit(hash_u32(key)) {
                    continue;
                }
                let du = (right.u - left.u).rem_euclid(1.);
                let span = du * self.girth;
                let centre = index(((left.u + du * 0.5) * N as f32) as i32, y);
                if span < 10. || span > 170. || self.closed[centre] != 0 {
                    continue;
                }
                // The margin can continue through a junction onto the
                // next split. Hand on the strain once, to the closest pair.
                let score = |p: &Run| {
                    let &(a, b) = p.banks.last().unwrap();
                    if a.id == left.id && b.id == right.id {
                        return 0.;
                    }
                    let d = distance(a.u, left.u).max(distance(b.u, right.u));
                    if a.id == left.id || b.id == right.id {
                        d
                    } else {
                        d * 2.
                    }
                };
                let mut best = (0, 16.);
                for (j, p) in previous.iter().enumerate() {
                    let d = score(p);
                    if d < best.1 {
                        best = (j, d);
                    }
                    if d == 0. {
                        break;
                    }
                }
                let mut run = if best.1 < 16. {
                    previous.swap_remove(best.0)
                } else {
                    Run::default()
                };
                run.banks.push((left, right));
                let from = run.banks[0].0.row;
                let limit = 2.
                    + 1.5
                        * unit(hash_u32(
                            run.banks[0].0.id ^ (from as u32).wrapping_mul(197),
                        ));
                let clear = span - (left.width + right.width) * 0.56;
                run.load += 10. / clear.max(self.girth * 0.015);
                let weak_tip = left.tip.min(right.tip);
                if run.load >= limit.min(2. + 2. * weak_tip) && y >= from + 5 {
                    let len = run.banks.len();
                    let ends = [0, len - 1];
                    for &j in &ends[run.joined as usize..] {
                        let (a, b) = run.banks[j];
                        let salt = hash_u32(key ^ a.row as u32);
                        // A wide bridge has room to tear at a slight slant.
                        // Start at the loaded end and turn into the plate.
                        let span = (b.u - a.u).rem_euclid(1.) * self.girth;
                        let dy = if span > 66. && unit(salt) < 0.68 {
                            let rise = (span * 0.031).clamp(1., 4.)
                                * (0.45 + 0.55 * unit(hash_u32(salt ^ 83)));
                            if j == 0 { rise } else { -rise }
                        } else {
                            (unit(salt) - 0.5) * (span * 0.10).min(6.)
                        };
                        let to = (j as f32 + dy).round().clamp(0., (len - 1) as f32) as usize;
                        let mut b = run.banks[to].1;
                        if (b.u - a.u).rem_euclid(1.) > 0.35 {
                            b = run.banks[j].1;
                        }
                        let length = (b.u - a.u).rem_euclid(1.) * self.girth;
                        // A bridge flanked by tight margins can close a plate
                        // without opening a deep cleft.
                        let parting = smoothstep(2., 17., a.width.min(b.width));
                        let opening = (0.39 * cork).min(13.)
                            * (0.39 + 0.61 * parting)
                            * (0.69 + 0.31 * unit(hash_u32(salt ^ 155)));
                        self.ends.push((
                            (
                                a.u,
                                length,
                                a.row as f32,
                                b.row as f32 - a.row as f32,
                                opening,
                                salt,
                            ),
                            year,
                        ));
                    }
                    for &(a, b) in &run.banks[..len - 1] {
                        let x = (a.u * N as f32) as i32;
                        let n = ((b.u - a.u).rem_euclid(1.) * N as f32).round() as i32;
                        for j in x..x + n {
                            self.closed[index(j, a.row)] = year as u8;
                        }
                    }

                    run.banks.clear();
                    run.banks.push((left, right));
                    run.load = 0.;
                    run.joined = true;
                }
                next.push(run);
            }
            std::mem::swap(&mut previous, &mut next);
        }
    }
}
use rayon::prelude::*;
#[derive(Clone, Copy, Default)]
struct Skin {
    weathering: f32,
    z: f32,
    colour: Vec3,
    rough: f32,
    // Signed normal slopes in texture space and a roughness offset.
    detail: Vec3,
}
fn grain(x: f32, y: f32, period: i32, seed: u32) -> f32 {
    let i = x.floor() as i32;
    let j = y.floor() as i32;
    let h = |a: i32, b: i32| {
        unit(hash_u32(
            (a.rem_euclid(period) as u32) ^ ((b as u32).wrapping_mul(314159)) ^ seed,
        )) - 0.5
    };
    let t = smoothstep(0., 1., x - i as f32);
    lerp(
        lerp(h(i, j), h(i + 1, j), t),
        lerp(h(i, j + 1), h(i + 1, j + 1), t),
        smoothstep(0., 1., y - j as f32),
    )
}
// Mean of 1 - smoothstep(inner, outer, |x|) across the footprint
// projected perpendicular to a split. Integrate both banks, including
// when the entire opening lies between two texel centres.
fn cut_cover(d: f32, inner: f32, outer: f32, pitch: f32) -> f32 {
    let half = pitch * 0.5;
    if d >= outer + half {
        return 0.;
    }
    let area = |x: f32| {
        let width = outer - inner;
        let t = ((x.abs() - inner) / width).clamp(0., 1.);
        x.signum() * (x.abs().min(inner) + width * (t - t * t * t * (1. - 0.5 * t)))
    };
    (area(d + half) - area(d - half)) / pitch
}

// A rolled edge rises sharply from its underside and settles back
// gradually. Integrate its slope over the texel projected onto the
// inward direction. Opposite slopes can cancel within a coarse row.
fn curled_edge(gradient: Vec2, edge: f32, pitch: Vec2, shoulder: f32, lift: f32) -> Vec3 {
    let inward = gradient.normalize_or_zero();
    let d = edge / gradient.length().max(0.001);
    let span = (inward * pitch).length().max(0.01);
    let rise = 0.8;
    let lip = |at: f32| ((at / rise).min(1. - (at - rise) / shoulder)).clamp(0., 1.);
    let slope = lift * (lip(d + span * 0.5) - lip(d - span * 0.5)) / span;
    let underside = 1. - smoothstep(0., rise + 0.5 * span, d.abs());
    let unresolved = smoothstep(1., 5., span) * lip(d);
    Vec3::new(
        -inward.x * slope,
        inward.y * slope,
        lift * (0.12 * underside + 0.06 * unresolved),
    )
}

// Sample a bundle across the actual footprint. The shell's local axes
// already follow the pull of the roots. V runs down the map.
fn bundle_slope(at: Vec2, pitch: Vec2, lean: f32, scale: Vec2, id: u32) -> Vec2 {
    let sample = |x: f32, y: f32| {
        grain(
            (at.x + x - lean * y) / scale.x,
            (at.y + y) / scale.y,
            257,
            id,
        )
    };
    let half = pitch * 0.5;
    Vec2::new(
        sample(-half.x, 0.) - sample(half.x, 0.),
        sample(0., half.y) - sample(0., -half.y),
    ) / pitch
}

// Growth rows are centimetres of bark, not centimetres above the soil.
// Invert the same length table as leader_uv before measuring a ring.
#[cfg(test)]
const ROOT_ROWS: usize = 65;
struct Outline([f32; N + 1]);
impl Outline {
    // Cumulative length in units of one unflared circumference.
    fn arc(&self, u: f32) -> f32 {
        let x = u.rem_euclid(1.) * N as f32;
        let i = (x as usize).min(N - 1);
        lerp(self.0[i], self.0[i + 1], x - i as f32) + u.floor() * self.0[N]
    }
    fn scale(&self, u: f32, gap: f32) -> f32 {
        let span = gap.max(0.5 / N as f32);
        ((self.arc(u + span) - self.arc(u)) / span).max(0.5)
    }
}

fn ring_stretch(foot: &Foot, lengths: &[f32; 65], row: usize) -> Outline {
    let distance = lengths[64] * row as f32 / (foot.bark_end(true) * 100.).min(900.);
    let i = lengths.partition_point(|&d| d <= distance).clamp(1, 64);
    let fraction = (distance - lengths[i - 1]) / (lengths[i] - lengths[i - 1]);
    let y = (i as f32 - 1. + fraction) * (foot.bark_end(true) / 64.) / foot.base;
    // Measure in the same mixed arc/angle coordinates as the mesh.
    let surface = super::foot::Surface::new(foot);
    let point = |i| {
        let (a, r) = surface.at(i as f32 / N as f32, y);
        Vec2::from_angle(a) * r
    };
    let mut last = point(0);
    let mut arc = [0.; N + 1];
    for i in 1..=N {
        let p = point(i % N);
        arc[i] = arc[i - 1] + p.distance(last) / std::f32::consts::TAU;
        last = p;
    }
    Outline(arc)
}

type CrossCrack = (f32, f32, f32, f32, f32, u32);

// The mesh columns already follow the roots. Continue the stem splits
// down those columns, limiting lateral travel in millimetres. Steering by
// the radial slope again would take them sideways around each toe.
fn root_splits(
    cuts: &mut [Vec<(Break, Break)>],
    cross: &mut [Vec<CrossCrack>],
    stretch: &[Outline],
    year: usize,
    girth: f32,
    seed: u32,
) {
    let mut above: Vec<_> = cuts[stretch.len()].iter().map(|pair| pair.0).collect();
    if above.len() < 2 {
        return;
    }
    let mut rng = Rng::new(seed as u64 ^ 305);
    // Stem IDs count upwards and late hairlines count down from u32::MAX.
    const NEW: u32 = 1 << 31;
    // A daughter is young, but the ridge on its far side is as old
    // as the one on its near side. Keep its history when dividing it.
    struct Fork {
        across: f32,
        since: usize,
    }
    let mut forks = Vec::<Fork>::new();
    // The first centimetre below the shoulder still carries the old
    // banks. Hold each one until its own grain gives, then let the
    // stretched ridge narrow it. New forks start in stretched bark.
    let shoulder = (stretch.len() as f32).min(112.);
    let release = |id: u32, y: usize| {
        if id >= NEW {
            return 1.;
        }
        let hold = shoulder * (0.03 + 0.22 * unit(hash_u32(id ^ seed ^ 0x3265)));
        smoothstep(hold, hold + (shoulder * 0.3).min(14.), (stretch.len() - y) as f32)
    };
    for y in (0..stretch.len()).rev() {
        let outline = &stretch[y];
        cuts[y].clear();
        above.sort_by(|a, b| a.u.total_cmp(&b.u));
        let mut survivors = 0;
        for (j, &b) in above.iter().enumerate() {
            let right = above[(j + 1) % above.len()];
            let left = above[(j + above.len() - 1) % above.len()];
            let gap = (right.u - b.u).rem_euclid(1.);
            let back = (b.u - left.u).rem_euclid(1.);
            let scale = outline.scale(b.u, gap);
            let span = gap * scale * girth;
            let family = b.id.wrapping_sub(NEW) as usize;
            let since = forks.get(family).map_or(b.born, |fork| fork.since).min(year);
            // The flare lengthens this sector over and above the
            // increase of the plain stem. Allocate that pull by arc
            // length to both sides of a fork as it opens.
            let gain = 1. - size(since) / (size(year) * scale.max(1.));
            let cork = 1. + 0.29 * year as f32;
            let extension = span * gain;
            let opened = (extension * 0.24).min(cork * 0.38);
            let load = extension - opened;
            let noise = grain(y as f32 * 0.105, 0., 512, b.id);
            let mut step =
                (noise * 0.003 + 0.0008 * rng.range(-1., 1.)) / scale * (2120. / girth).min(1.);
            let mut c = b;
            // Open a Y gradually before returning to the grain.
            if let Some(fork) = forks.get_mut(family) {
                let drift = fork.across.min(5.1).min(span * 0.21);
                step += drift / (scale * girth);
                fork.across -= drift;
            }
            c.row = y;
            c.u = (b.u + step.clamp(-7. / (outline.0[N] * girth), 7. / (outline.0[N] * girth)).clamp(-back * 0.16, gap * 0.16)).rem_euclid(1.);
            let weak = grain(y as f32 * 0.052, b.share, 512, b.id ^ 487);
            let strength = 0.55 + 0.84 * unit(hash_u32(b.id ^ 43));
            let target = strength * (0.50 + 0.65 * smoothstep(-0.41, 0.28, weak));
            let depth = (0.62 * opened + 0.14 * cork).min(cork * 0.65);
            let width = (opened + 0.13 * cork).min(span * 0.38);
            let easing = release(b.id, y);
            c.depth = lerp(c.depth, target * depth * (1. + noise * 0.54), 0.15 * easing);
            c.width = lerp(c.width, target * width / scale, 0.16 * easing);
            c.seam = lerp(c.seam, target * width * 0.091 / scale, 0.12 * easing);
            // Some splits die out before reaching the soil. Taper the
            // same split over five rows, independent of sampling order.
            let stop = hash_u32(seed ^ b.id ^ 0x625a);
            if stop.is_multiple_of(5) && above.len() > 3 {
                let end = (stop / 5 % 24) as usize;
                if y < end + 5 {
                    let fade = (y.saturating_sub(end)) as f32 / 5.;
                    c.width *= fade;
                    c.depth *= fade;
                    c.seam *= fade;
                }
            }
            cuts[y].push((c, b));
            if c.depth > 0. {
                survivors += 1;
            }
            let key = hash_u32(b.id ^ seed ^ 99);
            let threshold = (42. + 43. * unit(key)) * (1. + 0.50 * weak);
            let opening = |cut: Break| forks.get(cut.id.wrapping_sub(NEW) as usize)
                .is_some_and(|fork| fork.across > 0.);
            if above.len() - j + survivors < N && c.depth > 0. && !opening(c)
                && !opening(right) && load > threshold && span > 67.
                && y + 3 < stretch.len()
            {
                let travel = span * (0.32 + 0.32 * unit(hash_u32(key)));
                let first = (5. / (scale * girth)).min(0.18 * gap);
                let id = NEW + forks.len() as u32;
                let child = Break {
                    id,
                    u: (c.u + first).rem_euclid(1.),
                    row: y,
                    born: (since..=year).find(|&a| {
                        span * (size(a) / size(year) - size(since) / (size(year) * scale.max(1.)))
                            >= threshold + opened
                    }).unwrap_or(year),
                    share: b.share,

                    depth: c.depth * 0.65,
                    width: c.width * 0.65,
                    seam: c.seam * 0.65,
                    ..Default::default()
                };
                cuts[y].push((child, Break { id, ..b }));
                survivors += 1;
                forks.push(Fork { across: travel - first * scale * girth, since });
            } else if y > 2 && y + 3 < stretch.len() && c.depth == 0. && b.depth > 0. {
                let rise = if key & 1 == 0 { 2. } else { -2. };
                let crack = (b.u, 0.65 * gap * girth, y as f32, rise, 3.6, key);
                for row in &mut cross[y - 2..=y + 2] {
                    row.push(crack);
                }
            }
        }
        // The two slopes share the gap with the ridge between them.
        // Limit their nominal footprint, including the widening due
        // to depth. Use the new spacing, after forks and tip movement.
        let row = &mut cuts[y];
        let arc: Vec<_> = row.iter().map(|(a, _)| a.u).collect();
        for (j, (cut, prev)) in row.iter_mut().enumerate() {
            let left = arc[(j + arc.len() - 1) % arc.len()];
            let right = arc[(j + 1) % arc.len()];
            let pitch = if arc.len() > 2 {
                (right - left).rem_euclid(1.) * 0.5 * girth
            } else {
                girth / arc.len() as f32
            };
            let limit = 0.5 * 4.9 / (7. + 4.9) * pitch;
            let half = 0.61 * cut.width + 0.56 * cut.depth;
            if half > limit {
                let t = release(cut.id, y);
                let f = lerp(1., limit / half, t * t);
                // A new neighbour can halve the pitch in a single row.
                // Let an inherited bank narrow over several centimetres
                // even then. Leave the final, dying tips free to close.
                let min_scale = if cut.id < NEW && y >= 29 {
                    ((prev.depth - 3.5) / cut.depth.max(0.001))
                        .max((prev.width - 5.) / cut.width.max(0.001))
                        .min(1.)
                } else {
                    0.
                };
                let f = f.max(min_scale);
                cut.width *= f;
                cut.depth *= f;
                cut.seam *= f;
            }
        }
        above.clear();
        above.extend(row.iter().map(|p| p.0).filter(|b| b.depth > 0.));
    }
}

#[test]
fn oak_splits_follow_the_widening_foot() {
    let foot = Foot::grow(crate::skin::TreeKind::Oak, 0.6, 0.33, &[], 1);
    let lengths = foot.bark_lengths();
    let stretch: [Outline; ROOT_ROWS] = std::array::from_fn(|i| ring_stretch(&foot, &lengths, i));
    assert!(stretch[0].0[N] > stretch[ROOT_ROWS - 1].0[N] && stretch[ROOT_ROWS - 1].0[N] > 1.);
    let trace = |seed| {
        let mut cuts = vec![vec![]; ROOT_ROWS + 1];
        // A ring of mature splits, including one at the wrap.
        for id in 0..32 {
            let b = Break {
                id,
                u: id as f32 / 32.,
                row: ROOT_ROWS,
                depth: 9.,
                ..Default::default()
            };
            cuts[ROOT_ROWS].push((b, b));
        }
        root_splits(
            &mut cuts,
            &mut vec![vec![]; ROOT_ROWS],
            &stretch,
            120,
            2120.,
            seed,
        );
        cuts
    };
    let paths = trace(1);
    let mut ends = 0;
    let mut forks = 0;
    for (y, row) in paths[..ROOT_ROWS].iter().enumerate() {
        for &(a, b) in row {
            let joined = row.iter().any(|&(_, c)| c.id != b.id && c.u == b.u);
            if b.id >= 1 << 31 && !paths[y + 1].iter().any(|(parent, _)| parent.id == b.id) {
                assert!(joined, "new split {} starts in mid-plate at row {y}", b.id);
            }
            if joined {
                forks += 1;
            } else {
                let across = ((a.u - b.u + 0.5).rem_euclid(1.) - 0.5).abs() * stretch[y].0[N] * 2120.;
                assert!(across < 9., "split moved {across} mm in one cm at row {y}");
            }
            if a.depth == 0. && b.depth > 0. {
                ends += 1;
            }
        }
    }
    // At a single late fork the new opening must not discard the
    // remaining pull. A daughter can itself split on the same flare.
    let mut again = 0;
    for (y, row) in paths[..ROOT_ROWS].iter().enumerate() {
        for &(a,b) in row {
            if a.id >= 1 << 31 && !paths[y+1].iter().any(|(p,_)| p.id == a.id)
                && row.iter().any(|&(_,c)| c.id != b.id && c.id >= 1 << 31 && c.u == b.u) {
                again += 1;
            }
        }
    }
    println!("{} incoming, {} at soil, {again} later forks", paths[ROOT_ROWS].len(), paths[0].len());
    // Sum of nominal valley widths in bark coordinates. A photo
    // gives about 4.9 units of furrow per 7 of ridge.
    let width = paths[0].iter().map(|(a,_)| 2. * (0.61*a.width + 0.56*a.depth)).sum::<f32>();
    println!("nominal ground share {}", width / 2120.);
    assert!(width <= 2120. * 4.9 / (7. + 4.9));
    assert!(again > 0, "only the original furrows can fork");
    assert!(ends > 0 && forks > 0);
    assert_ne!(paths[0][0].0.u, trace(2)[0][0].0.u);
}

impl Trunk {
    fn fractures(
        &self,
        year: usize,
        roots: Option<(&[Outline], u32)>,
    ) -> (Vec<Vec<(Break, Break)>>, Vec<Vec<CrossCrack>>) {
        let mut cuts = vec![vec![]; ROWS];
        let mut transverse = vec![vec![]; ROWS];
        // Reunite both arms at the point of rupture. Sideways tears can
        // run from a tip into the next weakened margin, across a ridge.

        for path in self.cuts.chunk_by(|a, b| a.id == b.id) {
            let mut arm = path.to_vec();
            arm.sort_by_key(|b| b.row);

            for ab in arm.windows(2) {
                let b=ab[0];
                if !self.closed.is_empty() {
                    let relieved=self.closed[index((b.u*N as f32) as i32,b.row)] as usize;
                    if relieved>0 && b.born>relieved {continue}
                }
                cuts[b.row].push((b, ab[1]));
            }
        }
        // Let tears bridge the final neighbours, including the rows
        // where the stem starts to fork over the flare.
        if let Some((stretch, seed)) = roots {
            root_splits(&mut cuts, &mut transverse, stretch, year, self.girth, seed);
        }
        // Older margins part crosswise only later. Follow adjacent pairs
        // for several rings. Reject any tear with another split in its way.
        let wide = self.wide_oak();
        let mature = if self.oak {
            0.
        } else {
            smoothstep(50., 89., year as f32)
        };
        let mut bridges = Vec::new();
        for row in 1..ROWS - 4 {
            for (b, _) in &cuts[row] {
                let seed = hash3(b.id as i32, row as i32, b.born as i32, 387);
                if unit(hash_u32(seed)) > if self.oak { 0.51 - 0.47 * wide } else { 0.16 } {
                    continue;
                }
                let rise = if self.oak {
                    // Some old ridges resist transverse splitting for a run
                    // of twenty centimetres or more.
                    if unit(hash3(b.id as i32, (row / 23) as i32, 0, 902)) < 0.11 {
                        continue;
                    }
                    (unit(hash_u32(seed ^ 3)) * 2.45) as usize
                } else {
                    1 + (unit(hash_u32(seed ^ 3)) * 3.) as usize
                };
                let end = row + rise;
                let Some((c, _)) =
                    cuts[end]
                        .iter()
                        .filter(|(c, _)| c.id != b.id)
                        .min_by(|(a, _), (c, _)| {
                            (a.u - b.u)
                                .rem_euclid(1.)
                                .total_cmp(&(c.u - b.u).rem_euclid(1.))
                        })
                else {
                    continue;
                };
                let span = (c.u - b.u).rem_euclid(1.) * self.girth;
                if !(21.0..89.).contains(&span) {
                    continue;
                }
                let born = b.born.max(c.born) + 10 + (unit(hash_u32(seed ^ 11)) * 32.) as usize;
                if born >= year {
                    continue;
                }
                let blocked = cuts[row..=end].iter().flatten().any(|(d, _)| {
                    let f = (d.u - b.u).rem_euclid(1.) * self.girth;
                    d.id != b.id && d.id != c.id && f < span
                });
                if !blocked {
                    bridges.push((born, row, seed, b.u, span, rise, b.depth.min(c.depth)))
                }
            }
        }
        bridges.sort_by_key(|b| b.0);
        let mut taken = vec![false; ROWS * N];
        for (born, row, seed, u, span, rise, depth) in bridges {
            let first = (u * N as f32) as i32;
            let len = (span * N as f32 / self.girth) as i32;
            if (first..=first + len).any(|x| taken[index(x, row)]) {
                continue;
            }
            if !self.closed.is_empty() {
                let thick = smoothstep(23.5,29.,self.growth.thick(row,year))*mature;
                let discarded = unit(hash_u32(seed ^ 0x81fd)) <
                    mature * (1. - smoothstep(245., 420., row as f32)) / 3.;
                if (thick > 0. && discarded) || thick > unit(hash_u32(seed^0x767)) ||
                    self.closed[index(first+len/2,row)]!=0 {
                    continue;
                }
            }
            // Short oak blocks shrink across the grain. Leave an unbroken
            // length on each side before another cross crack can open.
            let free = if self.oak {
                1 + (hash_u32(seed ^ 781) % 6) as usize
            } else {
                10
            };
            for y in row.saturating_sub(free)..=(row + rise + free).min(ROWS - 1) {
                for x in first + 1..first + len {
                    taken[index(x, y)] = true
                }
            }
            // A thick bank can take up transverse strain without tearing.
            // Keep the relieved area above, or a nearby split replaces it.
            let basal = mature * (1. - smoothstep(245., 420., row as f32));
            if unit(hash_u32(seed ^ 0x81fd)) < basal / 3. {
                continue;
            }
            let power =
                (depth * (if self.oak { 0.62 } else { 0.72 })).min((year - born) as f32 * 0.17);
            for r in row.saturating_sub(2)..=(row + rise + 2).min(ROWS - 1) {
                transverse[r].push((u, span, row as f32, rise as f32, power, seed));
            }
        }
        for &(mut tear,born) in &self.ends {
            let y = tear.2 as usize;
            let to = (tear.2+tear.3) as usize;
            tear.4 *= 0.44 + 0.56*smoothstep(0.,22.,(year-born) as f32);
            for r in y.min(to).saturating_sub(2)..=(y.max(to)+2).min(ROWS-1) {
                transverse[r].push(tear);
            }
        }
        // New tears in the last few years can only start on wide, intact
        // faces. Grow into the least constrained neighbouring strip and stop
        // before meeting a margin or crossing a transverse tear.
        let mut rng = Rng::new(if self.oak { 6137 } else { 8416 });
        for late in 0..480 {
            let row = 2 + rng.int(241);
            let x = rng.int(N);
            let born = 98 + rng.int(22);
            if year <= born || self.weak[index(x as i32, row)] > 1.02 {
                continue;
            }
            let distance = |p: f32, a: f32| ((p - a + 0.5).rem_euclid(1.) - 0.5).abs() * self.girth;
            let pos = x as f32 / N as f32;
            let intact = |p: f32, y: usize, r: f32| {
                if !self.closed.is_empty() && self.closed[index((p*N as f32) as i32,y)]!=0 {return false;}
                let clear = cuts[y]
                    .iter()
                    .all(|(b, _)| distance(p, b.u) > r + 0.45 * b.width);
                clear
                    && transverse[y].iter().all(|&(u, span, _, _, _, _)| {
                        distance(p, u + span * 0.5 / self.girth) > span.abs() * 0.5 + 1.
                    })
            };
            if !intact(pos, row, 26.) {
                continue;
            }
            let mut crack = vec![(row, pos)];
            let slope = rng.range(-0.29, 0.29);
            for dir in [-1, 1] {
                let mut u = pos;
                for k in 1..=rng.int(8) + 2 {
                    let y = (row as i32 + dir * k as i32) as usize;
                    if y >= ROWS {
                        break;
                    }
                    let idx = index((u * N as f32) as i32, y);
                    u = (u
                        + (rng.range(-0.24, 0.24) + dir as f32 * (slope + self.turn[idx]))
                            / N as f32)
                        .rem_euclid(1.);
                    if !intact(u, y, 12.) {
                        break;
                    }
                    crack.push((y, u));
                }
            }
            if crack.len() < 5 {
                continue;
            }
            crack.sort_by_key(|p| p.0);
            let share = rng.f();
            let at = |j: usize| {
                let (row, u) = crack[j];
                let tip = (std::f32::consts::PI * j as f32 / (crack.len() - 1) as f32)
                    .sin()
                    .max(0.);
                let age = (year - born) as f32;
                Break {
                    id: u32::MAX - late,
                    u,
                    row,
                    share,
                    tip,
                    born,
                    width: 0.115 * age * tip,
                    depth: 0.20 * age * tip,
                    ..Default::default()
                }
            };
            for j in 0..crack.len() - 1 {
                cuts[crack[j].0].push((at(j), at(j + 1)))
            }
        }
        (cuts, transverse)
    }

    fn raster(
        &self,
        year: usize,
        w: usize,
        samples: &[f32],
        steps: &[f32],
        limits: &[(usize, usize)],
        roots: Option<(&[Outline], u32)>,
    ) -> Vec<Skin> {
        let height = samples.len();
        let mut layers = vec![vec![]; ROWS];
        let wide = self.wide_oak();
        let mature = if self.oak { 0. } else { smoothstep(50., 89., year as f32) };
        let (cuts, transverse) = self.fractures(year, roots);
        for s in &self.shells {
            if s.shed + 20 < year {
                continue;
            }
            let r = (s.ry * 0.13) as usize + 2;
            for events in &mut layers[s.row.saturating_sub(r)..=(s.row + r).min(ROWS - 1)] {
                events.push(s)
            }
        }
        let mut skin = vec![Skin::default(); height * w];
        skin.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let fy = samples[y];
            let iy = fy as usize;

            // Old pine carries thicker plates and darker inner cork near the soil.
            let basal = if !self.oak {
                1. - smoothstep(138., 460., fy)
            } else {
                0.
            };
            let basal_cork = mature * basal;
            let upper_skin = mature * smoothstep(450., 680., fy);
            // Deepen the cleft without taking more surface from the
            // ridge. Keep the existing width and width of the shoulder.
            let deepening = roots.map_or(1., |(rings, _)| {
                1. + 0.34 * wide * smoothstep(0., 0.80, 1. - fy / (rings.len().max(1) as f32))
            });
            let thick = self.growth.thick(iy, year);
            let plated = basal_cork * smoothstep(23.5,29.,thick);
            let thin = if self.oak {
                0.
            } else {
                1. - smoothstep(2.4, 14., thick)
            };
            let relief = if self.oak {
                lerp(0.08, 1., smoothstep(3., 29., thick))
            } else {
                1. - thin * 0.89
            };
            // Newly exposed cork weathers gradually. The youngest flakes
            // have little difference in pigment from the skin beneath.
            let local_age = year.saturating_sub(self.growth.rows[iy].0) as f32;
            let new_skin = thin * (1. - smoothstep(8., 38., local_age));
            let paper = if self.oak {
                0.
            } else {
                1. - smoothstep(28., 75., local_age)
            };
            let mut bright = vec![0.; w];
            let flat = if self.oak {
                0.
            } else {
                1. - smoothstep(45., 85., year as f32)
            };
            let plates = flat * smoothstep(22., 42., year as f32);
            let dx = self.girth / w as f32;
            // Old neighbouring splits bound the piece of exposed bark.
            // Keep the same weathering bias along it until a new crack starts.
            let mut plate = vec![0f32; w];
            let mut borders: Vec<_> = cuts[iy]
                .iter()
                .filter(|(b, _)| b.born < 95 && b.depth > 1.2)
                .map(|(b, c)| {
                    let u = b.u + ((c.u - b.u + 0.5).rem_euclid(1.) - 0.5) * fy.fract();
                    (
                        (u.rem_euclid(1.) * w as f32) as usize,
                        unit(hash_u32(b.id)) - 0.5,
                    )
                })
                .collect();
            borders.sort_by_key(|p| p.0);
            for i in 0..borders.len() {
                let (x, hue) = borders[i];
                let end = if i + 1 < borders.len() {
                    borders[i + 1].0
                } else {
                    borders[0].0 + w
                };
                for j in x..end {
                    plate[j % w] = hue
                }
            }
            let mut lost = vec![0f32; w];
            let mut chip = vec![0f32; w];
            let mut grain1 = vec![0f32; w];
            let mut grain2 = vec![0f32; w];
            let mut outer = vec![0f32; w];
            let mut remnants = vec![0f32; w];
            let mut fractured = vec![0f32; w];
            let mut splinters = vec![0f32; w];
            let mut rim = vec![0f32; w];
            let mut birth = vec![0f32; w];
            for x in 0..w {
                let a = x as f32 / w as f32;
                grain1[x] =
                    grain(a * 128., fy * 0.62, 128, 31) + 0.48 * grain(a * 512., fy * 2.4, 512, 64);
                grain2[x] = grain(a * 512., fy * 1.25, 512, 325)
                    + 0.55 * grain(a * 1024., fy * 5., 1024, 11);
            }
            let pitch = Vec2::new(dx, steps[y]);
            let mut slit = vec![0f32; w];
            for &(b, c) in &cuts[iy] {
                let t = fy.fract();
                let drift = (c.u - b.u + 0.5).rem_euclid(1.) - 0.5;
                let u = b.u + drift * t;
                let footprint = dx.hypot(pitch.y * drift * self.girth / 10.);
                let width = lerp(b.width, c.width, t);
                let depth = lerp(b.depth, c.depth, t);
                let seam = lerp(b.seam, c.seam, t);
                // Variable resistance along the two banks. A bank runs
                // right to the cleft, including as the tip tapers out.
                let key = b.id;
                let weak = grain(fy * 0.137, b.share, 4096, key);
                let bias = grain(fy * 0.069, b.share, 4096, key ^ 49);
                let opening = lerp(
                    0.38 + 1.04 * smoothstep(-0.39, 0.39, weak),
                    0.73 + 0.22 * weak,
                    wide,
                );
                let opening = opening * lerp(1., 0.64 + 0.43 * smoothstep(2., 20., width), plated);
                let depth = depth * lerp(1., 0.44 + 0.56 * smoothstep(2., 20., width), plated);
                let reach = (width * 0.61 + depth * 0.56)
                    * opening
                    * if self.oak {
                        1.39
                    } else {
                        1. + 0.095 * basal + 0.38 * basal_cork
                    };
                let depth = depth * (1. + 0.19 * wide * smoothstep(12., 28., reach));
                let cx = u * w as f32;
                let shoulder = if self.oak {
                    (depth * 0.82).min(12.)
                } else {
                    0.
                };
                let depth = depth * deepening;
                let r = ((reach + shoulder + 1.) * 2. / dx) as i32 + 6;
                for j in cx as i32 - r..=cx as i32 + r {
                    let x = j.rem_euclid(w as i32) as usize;
                    let across =
                        (j as f32 - cx) * dx + grain1[x] * width.min(7.) * 0.69 + grain2[x] * 0.79;
                    let bank =
                        (1. + across.signum() * (0.20 + bias * 0.65) + grain1[x] * 0.36).max(0.25);
                    let q = (across.abs() / (0.68 + reach * bank)).min(1.);
                    let face = (1. - q)
                        * depth
                        * (0.54 + opening * 0.41)
                        * if self.oak { 1.16 } else { 1. };
                    // On an old oak a raised ridge rounds off towards each
                    // split. Ease out the shoulder beyond the steep V.
                    let face = if self.oak {
                        let run = 0.68 + reach * bank;
                        let d = across.abs() / (run + shoulder);
                        face * 0.76 + depth * 0.31 * (1. - smoothstep(0., 1., d))
                    } else {
                        face
                    };
                    let gap = cut_cover(
                        across.abs(),
                        0.,
                        0.9 + (0.16 * width + 0.20 * seam) * opening,
                        footprint,
                    );
                    let tear = gap * depth * smoothstep(-0.43, 0.06, weak + 0.31 * grain2[x]);
                    slit[x] = slit[x].max(tear);
                    lost[x] = lost[x].max((face + tear * 0.47) * (1. + 0.24 * basal));
                }
            }
            for &(u, span, y0, dy, power, key) in &transverse[iy] {
                let first = (u * w as f32) as i32;
                let run = span.abs() / dx;
                let draw = |salt| unit(hash_u32(key ^ salt));
                // A transverse tear can run out of pull before crossing
                // the ridge. Start those tears on either bank.
                let partial = self.oak && draw(418) < 0.43;
                let length = if partial { 0.34 + 0.39 * draw(16) } else { 1. };
                let reverse = partial && draw(136) < 0.5;
                let power = if self.oak {
                    power * (0.53 + 0.81 * draw(120))
                } else {
                    power
                };
                let width = if self.oak {
                    0.63 + 0.92 * draw(45)
                } else {
                    1. - 0.22 * basal_cork
                };
                let kink = if self.oak { 1.2 * draw(78).powi(2) } else { 1. };
                let path = |t: f32| {
                    let bend = 1.41 * grain(t * 3., 0., 3, key)
                        + 0.38 * grain(t * 9., 0., 9, key)
                        + if self.oak {
                            t * (1. - t) * 3.5 * grain(t * 7., 1., 7, key ^ 767)
                        } else {
                            0.
                        };
                    y0 + dy * t + kink * bend
                };
                for j in 0..=run as i32 {
                    let x = (first + j * span.signum() as i32).rem_euclid(w as i32) as usize;
                    let t = j as f32 / run;
                    let progress = if reverse { 1. - t } else { t };
                    if progress > length {
                        continue;
                    }
                    let tip = if partial {
                        1. - smoothstep(0.54, 1., progress / length)
                    } else {
                        1.
                    };
                    // Follow the local slant of the torn centreline when
                    // integrating a hairline cut across a rectangular texel.
                    let slope = (path(t + 0.5 / run) - path(t - 0.5 / run)) * 10.;
                    let across = Vec2::new(-slope, dx).normalize_or_zero();
                    let footprint = (pitch * across).length().max(0.01);
                    // Both banks share one torn centreline. Sampling the
                    // jitter at the receiving row breaks a thin cut into dots.
                    let at = path(t);
                    let a = x as f32 / w as f32;
                    let ragged = grain(a * 128., at * 0.62, 128, 31) * 3.
                        + grain(a * 512., at * 1.25, 512, 325) * 1.5;
                    let d =
                        ((fy - at) * 10. + ragged * (0.33 + 0.67 * kink)).abs() * across.y.abs();
                    let depth = power * tip * (1. + 0.32 * grain1[x]);
                    let hit = cut_cover(d, 0.3, (depth * 0.19 + 0.6) * width, footprint) * depth;
                    slit[x] = slit[x].max(hit);
                    lost[x] = lost[x].max(
                        hit + cut_cover(
                            d,
                            0.,
                            (depth * 0.97 + 1.) * (1. - 0.26 * basal_cork),
                            footprint,
                        ) * depth
                            * 0.43,
                    );
                }
            }
            // A broad plate can retain a pale face well away from its
            // furrows. Measure clearance on both sides in millimetres.
            let mut clearance = vec![0f32; w];
            if basal_cork > 0. {
                let reach = (44. / dx).ceil() as usize;
                for reverse in [false, true] {
                    let mut clear = 44_f32;
                    for j in 0..w + reach {
                        let i = (j + w - reach) % w;
                        let x = if reverse { w - 1 - i } else { i };
                        clear = (clear + dx).min(44. * (1. - smoothstep(1., 7., lost[x])));
                        if j >= reach {
                            clearance[x] = if reverse {
                                clear.min(clearance[x])
                            } else {
                                clear
                            };
                        }
                    }
                }
            }
            let mut detail = vec![Vec3::ZERO; w];
            let mut flakes = vec![0f32; w];
            let foot = 1. - smoothstep(360., 490., fy);
            for s in &layers[iy] {
                let dy = (fy - s.row as f32) * 10.;
                let v = dy / s.ry;
                let cx = s.u * w as f32 + dy * s.lean / dx;
                let r = (s.rx * 1.4 / dx) as i32 + 1;
                let age = (year - s.year) as f32;
                let hue = unit(hash_u32(s.id));
                for j in cx as i32 - r..=cx as i32 + r {
                    let x = j.rem_euclid(w as i32) as usize;
                    let u = (j as f32 - cx) * dx / s.rx;
                    let edge = 1. - v * v - u * u
                        + 0.59 * grain(u * 1.8, v * 2.3, 11, s.id)
                        + 0.43 * grain1[x]
                        + 0.09 * grain2[x]
                        + u * v * (hue - 0.5);
                    let edge = if flat > 0. {
                        edge + flat
                            * (0.55 * grain(u * 2.3, v * 4.7, 29, s.id ^ 811)
                                + 0.38 * (v * v - v * v * v * v))
                    } else {
                        edge
                    };
                    let cover = smoothstep(0., (1.65 / s.rx).max(0.035), edge);
                    if !self.oak {
                        let du = (-2. * u + v * (hue - 0.5)) / s.rx;
                        let dv = (-2. * v + u * (hue - 0.5)) / s.ry - s.lean * du;
                        let shoulder = 2. + 3. * (hue + 0.44 * grain1[x]).clamp(0., 1.);
                        let lift = (0.2 + 0.25 * s.curl + 0.24 * grain2[x]).clamp(0.2, 0.6);
                        let exposed = smoothstep(-0.12, 0.6, v + 0.4 * grain1[x]);
                        let lip = curled_edge(Vec2::new(du, dv), edge, pitch, shoulder, lift)
                            * (1. - flat * (1. - 0.46 * exposed));
                        if s.shed <= year {
                            let fresh = (-0.36 * (year - s.shed) as f32).exp();
                            detail[x] += lip * (0.48 * fresh * smoothstep(-0.24, 0.16, grain1[x]));
                            detail[x].z -= 0.05 * fresh * cover;
                        } else {
                            detail[x] *= 1. - cover*(1.-0.30*plated);
                            let exposed = 0.6 + 0.4 * smoothstep(0., 5., age);
                            detail[x] += lip * exposed;
                            if upper_skin > 0. {
                                // Brittle orange paper curls outwards on the free side.
                                // The wider shoulder survives integration over a 4 mm row.
                                let free = smoothstep(-0.55, 0.48, v + 0.47 * grain1[x]);
                                let lift = upper_skin * (0.85 + 2.25 * s.curl) * (0.34 + free);
                                let grad = Vec2::new(du, dv);
                                detail[x] += curled_edge(grad, edge, pitch, shoulder + 3., lift);
                                // Parts of the two younger laminae are still
                                // bonded. Their torn edges retreat separately.
                                if edge > -0.36 {
                                    let step = 0.32 + 0.11 * hue;
                                    let torn = 0.18 * grain1[x] + 0.12 * u;
                                    let next = edge - step + torn;
                                    let mut curl =
                                        curled_edge(grad, next, pitch, shoulder, lift * 0.72);
                                    if s.rx > 10. && hue < 0.6 {
                                        curl += curled_edge(
                                            grad,
                                            edge - 1.75 * step - torn,
                                            pitch,
                                            shoulder,
                                            lift * 0.58,
                                        );
                                    }
                                    detail[x] += curl;
                                    // The height field carries the lip into the
                                    // normal and sky visibility, never the pigment.
                                    flakes[x] = lerp(
                                        flakes[x],
                                        lift * (0.25
                                            + 0.52 * (1. - smoothstep(0., 0.37, next.abs()))),
                                        cover,
                                    );
                                }
                            }
                            // Flat scales overlap. The upper edge can catch the light
                            // while the far edge is still bonded to the lower layer.
                            if paper > 0. {
                                let loose = smoothstep(-0.5, 0.55, v + 0.35 * grain1[x]);
                                bright[x] = lerp(
                                    bright[x],
                                    loose * (1. - smoothstep(0., 0.46, edge)),
                                    cover,
                                );
                                detail[x] += lip * (paper * loose);
                            }
                            if foot > 0. && flat < 1. {
                                // Older cork splits into overlapping, smaller
                                // scales. One edge lifts while the far side
                                // stays bonded to the parent. Keep the large
                                // paper sheets above the grey foot intact.
                                let peel = smoothstep(-0.32, 0.32, grain1[x] + 0.24 * v);
                                // Sections of one rim remain bonded. A second
                                // flake has its own line of attachment.
                                let bonded = smoothstep(
                                    -0.36,
                                    0.04,
                                    grain(u * 2.1, v * 2.8, 17, s.id ^ 277),
                                );
                                let lip = lip * (0.16 + 0.84 * bonded) * (1. + 0.44 * basal_cork);
                                detail[x].x += lip.x * foot * (2. + peel);
                                detail[x].y += lip.y * foot * (2. + peel);
                                // A new sheet covers the lower one but its lifted
                                // margin retains part of the step underneath.
                                flakes[x] *= 1. - (0.78-0.26*plated) * cover;
                                if cover > 0. {
                                    let offset = 0.68 * (hue - 0.5);
                                    let a = (u - offset) * 1.52;
                                    let b = (v + 0.21 - offset) * 1.84;
                                    let torn = grain(a * 1.7, b * 2.1, 19, s.id ^ 307);
                                    let margin =
                                        1. - a * a - b * b + 0.93 * torn + 0.56 * grain1[x];
                                    let du = -3.04 * a / s.rx;
                                    let grad = Vec2::new(du, -3.68 * b / s.ry - s.lean * du);
                                    let lift = (1. + 1.12 * s.curl + 0.55 * torn).clamp(1., 3.);
                                    let loose = curled_edge(grad, margin, pitch, shoulder, lift);
                                    let weight = foot
                                        * cover
                                        * exposed
                                        * (0.16
                                            + 0.84
                                                * smoothstep(
                                                    -0.36,
                                                    0.01,
                                                    grain(a * 2., b * 1.9, 19, s.id ^ 27),
                                                ));
                                    detail[x].x += loose.x * weight;
                                    detail[x].y += loose.y * weight;
                                    // Keep a real step under the lifted rim.
                                    let span = (grad * pitch).length().max(0.12);
                                    let scale = smoothstep(-0.5 * span, 0.5 * span, margin);
                                    flakes[x] +=
                                        weight * (0.65 + (0.53 + 0.24 * basal_cork) * lift * scale);
                                }
                            }
                        }
                    }
                    if edge < 0. {
                        continue;
                    }
                    if self.oak {
                        let weak = grain(u * s.rx / 8., dy / 13., 257, s.id ^ 37);
                        let torn = smoothstep(-0.21, 0.27, weak + 0.28 * grain1[x]);
                        let end = smoothstep(0.1, 2., slit[x]).max(1. - torn);
                        let at = Vec2::new(u * s.rx + 1.6 * grain1[x], dy);
                        let scale = Vec2::new(2. + 3. * hue, 8. + 17. * torn);
                        let slope = bundle_slope(at, pitch, s.lean, scale, s.id);
                        let tooth = bundle_slope(at, pitch, s.lean, Vec2::new(2., 4.), s.id ^ 891);
                        let relief = slope * (1.65 - end) + tooth * (0.32 + 0.72 * end);
                        let finish = 0.06 * end - 0.06 * torn;
                        detail[x] = detail[x].lerp(relief.extend(finish), cover);
                    }
                    let high = if self.oak {
                        0.
                    } else {
                        smoothstep(510., 655., fy)
                    };
                    if s.shed <= year {
                        let fresh = (year - s.shed) as f32;
                        chip[x] = chip[x].max(cover * (-fresh * (0.36 - 0.14 * high)).exp());
                        // The oak cap fractures locally as an old sheet
                        // loosens. A broken patch exposes another step.
                        if self.oak {
                            fractured[x] += cover * (0.7 + 1.3 * hue);
                            // Persistent oak fibres tear lengthwise when an
                            // overlying shell is lost. A few bundles stay raised.
                            let bundle =
                                grain((u + 0.18 * grain1[x]) * s.rx / 4.5, v * 5.7, 257, s.id);
                            splinters[x] += cover
                                * (smoothstep(0.04, 0.31, bundle) * 3.8
                                    - smoothstep(0.18, 0.42, -bundle) * 2.2);
                        }
                        continue;
                    }
                    // Laminae separate first at their exposed ends.
                    let rolled = 1. - smoothstep(0., (5.8 / s.rx).clamp(0.13, 0.52), edge);
                    let peel = rolled * s.curl * (0.73 + 0.33 * v);
                    let lip = if self.oak {
                        0.42
                    } else {
                        (1.78 + 1.85 * high) * (1. - 0.88 * paper) * (1. - 0.56 * upper_skin)
                    };
                    let attached = smoothstep(1.5, 7., age) * smoothstep(0.05, 0.54, hue);
                    // A retained grey lamina remains on the outside. Its raised
                    // torn edge separates it from the younger orange cork.
                    rim[x] = lerp(
                        rim[x],
                        peel * lip * (1. + high * 0.46 * attached)
                            + high * attached * (1.35 + 0.58 * rolled),
                        cover,
                    );
                    // Old attached scales remain grey until the shell drops.

                    remnants[x] = lerp(remnants[x], attached, cover * 0.83);
                    outer[x] += cover * (0.29 + 0.11 * edge) * (1. - 0.57 * high);
                    chip[x] *= 1. - (0.31 - 0.13 * high) * cover;
                    if self.oak {
                        fractured[x] += cover * rolled * (1. - hue) * 1.3;
                        if age > 12. {
                            let weak = grain(u * s.rx / 4.3, v * 1.8, 257, s.id);
                            let split = smoothstep(0.13, 0.38, weak + 0.14 * grain1[x]);
                            splinters[x] +=
                                cover * split * (rolled * 2.1 - 1.45) * smoothstep(12., 38., age);
                        }
                    }
                    birth[x] = lerp(birth[x], hue - 0.5 + 0.36 * (-age / 7.).exp(), cover);
                }
            }
            for x in 0..w {
                // The weather side holds old cork longest. Longitudinal
                // differences in attachment keep tongues on the banks
                // even after windows open in the surrounding plates.
                let papery = if self.oak || fy <= 449. {
                    0.
                } else if fy >= 824. {
                    1.
                } else {
                    let u = x as f32 / w as f32;
                    let aspect = (u * std::f32::consts::TAU - self.shaded).cos();
                    let ridge = grain(u * 15. + 0.17 * grain1[x], fy * 0.009, 15, 714);
                    let split = smoothstep(0.3, 4.5, lost[x]);
                    let adhesion = 104. * aspect + 103. * ridge + 38. * plate[x] + 39. * split;
                    let shed = 64. * (chip[x] - 0.22) - 45. * birth[x] - 28. * remnants[x];
                    let exposed = fy - 619. - adhesion + shed;
                    let window = smoothstep(-18., 17., exposed);
                    lerp(
                        smoothstep(456., 505., fy) * window,
                        1.,
                        smoothstep(779., 822., fy),
                    )
                };
                let papery = papery.max(thin);
                let a = x as f32 / w as f32;
                let cloud = if mature > 0. {
                    let warp = grain(a * 13., fy * 0.068, 13, 387);
                    grain(a * 6. + 0.64 * warp, fy * 0.032, 6, 967) + 0.51 * warp
                } else {
                    0.
                };
                let furrow = (1. + 0.46 * wide + 0.42 * plates)
                    * lost[x]
                    * (1. - 0.98 * papery)
                    * if self.oak { 1.57 } else { 1. };
                let furrow = furrow * (1. + 0.46 * basal_cork);
                let side = smoothstep(0.15, 3.2, furrow);
                let torn = smoothstep(0.4, 6.5, slit[x] * (1. - 0.98 * papery));
                let grit = unit(hash3(x as i32, y as i32, 0, 141)) - 0.5;
                let old = if self.oak {
                    hex(0x68645f).lerp(hex(0x79685d), chip[x])
                } else {
                    hex(0x837467)
                };
                let grey = old.lerp(hex(0xb57b50), chip[x] * if self.oak { 0.08 } else { 0.65 });
                // Retained older sheets vary with the age of their outer layer.
                let retained =
                    (remnants[x] * 1.27 + 0.29 * smoothstep(0.52, 1.6, outer[x])).clamp(0., 1.);
                let rusty = hex(0x81523a)
                    .lerp(
                        hex(0xc78750),
                        (0.19 + 0.56 * chip[x] + 0.35 * birth[x]).clamp(0., 1.),
                    )
                    .lerp(hex(0x907967), retained);
                // The same material continues down each bank. Only the
                // inner exposed fibres have a distinct pigment.
                let rusty = if upper_skin > 0. {
                    let warm = hex(0x95482a).lerp(hex(0xc38750), (0.5 + cloud).clamp(0., 1.));
                    // Weathered paper persists in sheltered patches spanning
                    // many flakes. A single raised edge need not change hue.
                    let shelter = grain(a * 9. + cloud, fy * 0.091, 9, 851);
                    let old = smoothstep(0.13, 0.65, shelter + 0.21 * retained - 0.14 * cloud);
                    rusty.lerp(warm.lerp(hex(0x907762), old), 0.88 * upper_skin)
                } else {
                    rusty
                };
                let c = grey
                    .lerp(rusty, papery)
                    .lerp(hex(0x73604f), side * 0.34)
                    .lerp(hex(0x4f392b), torn * 0.89);
                let c = if basal > 0. {
                    let exposed = smoothstep(3., 18., furrow);
                    let fresh = chip[x] * (1. - side);
                    let pigment =
                        Vec3::new(0.78, 0.76, 0.75) + Vec3::new(0.08, -0.025, -0.02) * fresh;
                    let aged = Vec3::new(0.77, 0.72, 0.68) + Vec3::new(0.25, 0.08, -0.03) * cloud;
                    let c = c
                        * Vec3::ONE.lerp(pigment * (1. - 0.23 * exposed), basal)
                        * Vec3::ONE.lerp(aged * (1. - 0.39 * exposed), basal_cork);
                    let broad = smoothstep(19., 38., clearance[x]);
                    let dry = smoothstep(0.07, 0.42, cloud + 0.18 * birth[x] + 0.12 * grain1[x]);
                    c.lerp(hex(0xb19d88), 0.72 * basal_cork * broad * dry)
                } else {
                    c
                };
                let upward = smoothstep(30., 235., fy);
                let sapling = hex(0x726c54).lerp(hex(0x855c40), upward);
                let young = hex(0x71685f).lerp(hex(0xa36941), upward);
                let young = sapling.lerp(young, smoothstep(7., 20., local_age));
                let c = c * (1. - 0.55 * plates * smoothstep(0.15, 1.55, furrow));
                let c = c * (1. - 0.31 * wide * smoothstep(3., 26., furrow));
                let c = c.lerp(young, 0.87 * new_skin) * (1. + 0.24 * bright[x] * paper);
                let weather = smoothstep(2., 22., thick);
                let crumble = if self.oak {
                    weather * smoothstep(0., 1.55, fractured[x])
                } else {
                    0.
                };
                let broken = if self.oak {
                    (0.57 + 0.28 * crumble).max(side) * weather
                } else {
                    side
                };
                // Each lip cuts through several layers. Their thickness
                // differs along the face, so the steps end in torn edges.
                let mut fibre = grain(a * 512. + grain1[x] * 0.61, fy * 0.29, 512, 753);
                // A loose oak bundle breaks where it crosses a weak patch.
                // Short torn ends keep adjacent fibres from making a comb.
                if self.oak {
                    let weak = grain(a * 163. + grain1[x], fy * 0.74, 163, 958);
                    let ends = grain(a * 827. + grain1[x] * 1.4, fy * 1.12, 827, 919);
                    fibre = fibre * (0.28 + 0.48 * weak) + 0.69 * ends;
                    splinters[x] *= 0.32 * smoothstep(-0.34, 0.28, weak);
                }
                // Bundles of cork swell between the main splits. They follow
                // the grain and break off where a transverse tear opens.
                let (rib, c) = if self.oak {
                    let drift = grain(a * 74., fy * 0.115, 74, 728);
                    let strand = grain(
                        a * 247. + 0.45 * drift + 0.15 * grain1[x],
                        fy * 0.23,
                        247,
                        186,
                    );
                    let bundle = smoothstep(-0.31, 0.38, strand + 0.15 * fibre);
                    let intact = weather * (1. - smoothstep(0.8, 8., furrow));
                    let rib = intact * (bundle - 0.35) * (2.1 + 1.5 * crumble + drift);
                    let dust = smoothstep(
                        0.09,
                        0.43,
                        grain(a * 35., fy * 0.11, 35, 667) + 0.38 * grain2[x],
                    );
                    let pigment = c
                        .lerp(hex(0x493930), smoothstep(4., 16., furrow) * 0.66)
                        .lerp(hex(0x7b8070), dust * intact * (0.16 + 0.47 * bundle));
                    (rib, pigment)
                } else {
                    (0., c)
                };
                let layer = if self.oak {
                    fibre + 0.25 * grain2[x]
                } else {
                    grain1[x] + 0.5 * grain2[x]
                };
                // Uneven laminae end in long torn lips. No periodic
                // quantisation of a noisy height field into little pits.
                let mut ledges = 0.;
                if side > 0. {
                    let grain_along = grain(a * 234. + grain1[x] * 0.23, fy * 0.22, 234, 731);
                    let cut = furrow + grain_along * 1.4 + 0.17 * outer[x];
                    for (edge, thickness) in
                        [(1.4, 2.2), (4.2, 3.5), (8.8, 4.1), (14.6, 5.8), (22., 6.)]
                    {
                        let shift = grain(a * 88., fy * 0.14, 88, edge as u32 + 103);
                        let d = (cut - edge) / thickness + 0.52 * shift;
                        ledges +=
                            thickness * (smoothstep(-0.19, 0.19, d) - smoothstep(-0.8, 0.8, d));
                    }
                    ledges *= side * (1. + 0.6 * basal_cork);
                    if self.oak {
                        ledges *=
                            0.88 * smoothstep(-0.39, 0.29, grain(a * 97., fy * 0.41, 97, 707));
                    }
                }
                let z = (outer[x] + rim[x]) * (1. - side * 0.74) * if self.oak { 0.4 } else { 1. }
                    + grain1[x] * (0.33 + broken * 1.15)
                    + grain2[x] * (0.20 + broken * 0.42)
                    + grit * (0.12 + broken * 0.21)
                    + fibre * broken * 2.45
                    + layer * broken * 0.69
                    - furrow
                    - ledges
                    - fractured[x] * weather * 0.89;
                // The densely sampled normal holds thin tears, fibres and
                // steps. Keep only the slower change of depth on the mesh.
                let z =
                    z + rib + splinters[x] * weather * (1. - 0.76 * side) + flakes[x] * (1. - side)*(1.+0.40*plated);
                // The tips of blind splits are not boundaries in the pigment
                // of an old pine.
                let exposure = if mature > 0. {
                    lerp(plate[x], cloud, mature)
                } else {
                    plate[x]
                };
                let c = if mature == 1. {
                    let strength = 1. - smoothstep(420., 540., fy);
                    c * (Vec3::ONE + Vec3::new(0.61, 0.93, 1.19) * (cloud * (1. - thin) * strength))
                } else {
                    c
                };
                // Weathered dead scales bleach almost neutral. The warm
                // inner sheet is visible only where its predecessor shed.
                let c = if plated>0. {
                    let fresh = smoothstep(0.19,0.57,chip[x]);
                    // Weathered faces and brown cork between scales. The
                    // lower strip averages roughly 15% visible reflectance.
                    let worn = smoothstep(-0.40, 0.04, birth[x] + 0.37 * cloud);
                    let scale = hex(0x6b5b4e).lerp(hex(0x79746e), worn).lerp(hex(0x986944),fresh);
                    let bank = hex(0x574538);
                    // Old outer cork persists on the shoulder. Deep
                    // cuts expose younger, dark inner layers.
                    let cut=smoothstep(2.5,16.,furrow);
                    let cork=scale.lerp(bank,cut);
                    c.lerp(cork*0.85*(1.+0.44*cloud+0.37*birth[x]+0.07*remnants[x]),plated)
                }else{c};
                row[x] = Skin {
                    detail: detail[x] * (1.+0.55*plated) * (1. - 0.88 * side) * relief.max(0.64 * paper),
                    weathering: exposure * (1. - thin),
                    z: (z * (1. - 0.74 * plates) - 0.74 * plates * furrow) * relief
                        + paper * (0.12 * outer[x] + bright[x] * 0.16),
                    colour: c
                        * (1.
                            + (if self.oak {
                                0.28
                            } else {
                                0.55 - 0.44 * new_skin - 0.27 * mature * (1. - new_skin)
                            }) * birth[x]
                                * (1. - 0.36 * side)
                            + 0.16 * grain1[x]
                            + 0.14 * grain2[x]
                            + (0.08 + 0.16 * broken) * grit
                            + 0.24 * layer * broken),
                    rough: lerp(
                        0.84 - 0.22 * chip[x] + 0.10 * broken,
                        0.91 - 0.06 * chip[x],
                        upper_skin,
                    ) + 0.09 * fibre
                        + 0.05 * grit,
                };
            }
            // Continue the spacing of the juvenile crown's fourteen
            // whorls below the lowest surviving one. Only short healed
            // arcs remain where a ring of branches once pulled the skin.
            if !self.oak && year < 24 && fy < 250. {
                let step = self.leader_height * 61. / 13.;
                let ring = (fy - self.leader_height * 31.) / step;
                let fade = 1. - smoothstep(8., 24., year as f32);
                for (x, a) in row.iter_mut().enumerate() {
                    let u = x as f32 / w as f32;
                    let phase = grain(u * 5., ring.round(), 5, 15);
                    let d = ((ring - ring.round()) * step + 0.72 * phase).abs();
                    let bump =
                        fade * smoothstep(-0.38, 0.36, phase) * (1. - smoothstep(0.1, 1.3, d));
                    a.z += 0.75 * bump;
                    a.colour *= 1. - 0.28 * bump;
                }
            }
            // The same sites that deflected the splits retain a broken
            // dark stump at the centre of a swollen, closing collar.
            if !self.oak && fy > 475. {
                for &(u, site, r) in &self.scars {
                    let dy = (fy - site as f32) * 10.;
                    if dy.abs() > 2.4 * r || year <= self.growth.rows[site].0 + 7 {
                        continue;
                    }
                    let cx = u * w as f32;
                    let n = (r * 2.3 / dx).ceil() as i32;
                    for j in cx as i32 - n..=cx as i32 + n {
                        let x = j.rem_euclid(w as i32) as usize;
                        let a = (j as f32 - cx) * dx / r;
                        let d = a.hypot((dy / r + 0.22 * a) * 0.9)
                            + 0.26 * grain1[x]
                            + 0.09 * grain2[x];
                        let exposed = 1. - smoothstep(0.41, 0.73, d);
                        let ring = 1. - smoothstep(0., 0.84, (d - 1.).abs());
                        row[x].z += r * (0.32 * ring - 0.38 * exposed);
                        row[x].colour = row[x]
                            .colour
                            .lerp(hex(0x5f4937), 0.58 * ring)
                            .lerp(hex(0x382820) * (1. + 0.8 * grain2[x]), exposed);
                    }
                }
            }
        });
        // The old pine has continuous pigment, with no split endpoints
        // to blur. Keep that variation across the full width of a plate.
        if mature == 1. {
            return skin;
        }
        // Feather short discontinuities where a tip ends. This varies
        // pigmentation only, independently of relief and visibility.
        let patina: Vec<_> = skin.iter().map(|p| p.weathering).collect();
        skin.par_chunks_mut(w).enumerate().for_each(|(y, row)| {
            let strength = 1. - smoothstep(420., 540., samples[y]);
            if strength == 0. {
                return;
            }
            for (x, p) in row.iter_mut().enumerate() {
                let mut shade = 0.;
                for j in -14i32..=14 {
                    let (lo, hi) = limits[y];
                    let yy = (y as i32 + j).clamp(lo as i32, hi as i32 - 1) as usize;
                    shade += patina[yy * w + x] * (15 - j.abs()) as f32 / 225.;
                }
                let tint = if self.oak {
                    Vec3::new(1.08, 0.94, 0.79)
                } else {
                    Vec3::new(0.61, 0.93, 1.19)
                };
                p.colour *= Vec3::ONE + tint * (shade * strength);
            }
        });
        skin
    }
}

// Units of 1/256 of the width. The first 126 rows are full width.
// Above them oak has two half-width columns. Pine runs the stem
// sideways along the map. Its change of skin gets 960 samples over
// 4.2 m, instead of just 144. The tangent frame still follows the
// circumference and the leader, as do the two normal components.
// The extra unit on each side repeats the neighbouring edge for filtering.

const FOOT: usize = 126;
const COLUMN: usize = 30;
const ROWS_IN_MAP: usize = FOOT + COLUMN;
pub(super) const CHEST: f32 = 1.8;
const DENSE: f32 = 107.;
const FOOT_ROWS: f32 = 124.;

fn upper(oak: bool) -> &'static [(usize, usize)] {
    if oak {
        &[(1, 28), (31, 28)]
    } else {
        &[(1, 32), (35, 32), (69, 120), (191, 30), (223, 32)]
    }
}

fn foot_height(oak: bool, row: f32) -> f32 {
    if oak {
        row * 2.5 / FOOT_ROWS
    } else if row <= DENSE {
        row * CHEST / DENSE
    } else {
        CHEST + (row - DENSE) * (2.5 - CHEST) / (FOOT_ROWS - DENSE)
    }
}

pub(super) fn uv(oak: bool, band: usize, u: f32, t: f32) -> Vec2 {
    let (x, y) = if band == 0 {
        let h = t * 2.5;
        let row = if oak {
            t * FOOT_ROWS
        } else if h <= CHEST {
            h * DENSE / CHEST
        } else {
            DENSE + (h - CHEST) * (FOOT_ROWS - DENSE) / (2.5 - CHEST)
        };
        (u, 1. + row)
    } else {
        let (a, n) = upper(oak)[band - 1];
        if !oak {
            return Vec2::new(
                (a as f32 + n as f32 * t) / 256.,
                (1. + 28. * u) / ROWS_IN_MAP as f32,
            );
        }
        let column = a / COLUMN;
        (
            column as f32 * 0.5 + (1. + 126. * u) / 256.,
            (FOOT + a % COLUMN) as f32 + n as f32 * t,
        )
    };
    Vec2::new(x, 1. - y / ROWS_IN_MAP as f32)
}

// A branch emerges through the carved surface, often partway between two
// rings. Sample the triangle it actually pierces, including the UV wrap.
struct Collar {
    at: Vec3,
    normal: Vec3,
    tangent: Vec3,
    band: usize,
    u: f32,
    t: f32,
    distance: f32,
}

fn collar(
    m: &MeshData,
    stem: usize,
    pts: &[(Vec3, f32)],
    oak: bool,
    column: Option<(usize, usize)>,
) -> Option<Collar> {
    let mut distance = 0.;
    for (ring, pair) in pts.windows(2).enumerate() {
        let (a, b) = if let Some((first, row)) = column {
            let i = first + ring * row;
            (m.pos[i], m.pos[i + row])
        } else {
            (pair[0].0, pair[1].0)
        };
        let d = b - a;
        let mut best = 1.0001;
        let mut hit = None;
        for tri in m.idx[..stem].chunks_exact(3) {
            let [i, j, k] = [tri[0], tri[1], tri[2]].map(|i| i as usize);
            let p = m.pos[i];
            if p.y.min(m.pos[j].y).min(m.pos[k].y) > a.y.max(b.y)
                || p.y.max(m.pos[j].y).max(m.pos[k].y) < a.y.min(b.y)
            {
                continue;
            }
            let e = m.pos[j] - p;
            let f = m.pos[k] - p;
            let n = e.cross(f);
            let den = d.dot(n);
            if den <= 1e-12 {
                continue;
            }
            let q = a - p;
            let t = -q.dot(n) / den;
            if !(0.0..=1.).contains(&t) || t >= best {
                continue;
            }
            let u = q.cross(f).dot(d) / den;
            let v = e.cross(q).dot(d) / den;
            if u < 0. || v < 0. || u + v > 1. {
                continue;
            }
            let w = 1. - u - v;
            let uv0 = m.uv[i] * w + m.uv[j] * u + m.uv[k] * v;
            let normal = (m.nrm[i] * w + m.nrm[j] * u + m.nrm[k] * v).normalize_or(m.nrm[i]);
            let tangent = (m.tan[i] * w + m.tan[j] * u + m.tan[k] * v)
                .truncate()
                .normalize_or(m.tan[i].truncate());
            for band in 0..=upper(oak).len() {
                let lo = uv(oak, band, 0., 0.);
                let hi = uv(oak, band, 1., 1.);
                let local = (uv0 - lo) / (hi - lo);
                let local = if !oak && band > 0 {
                    Vec2::new(local.y, local.x)
                } else {
                    local
                };
                if local.min_element() >= -0.0001 && local.max_element() <= 1.0001 {
                    best = t;
                    hit = Some(Collar {
                        at: a + d * t,
                        normal,
                        tangent,
                        band,
                        u: local.x.clamp(0., 1.),
                        t: local.y.clamp(0., 1.),
                        distance: distance + pair[0].0.distance(pair[1].0) * t,
                    });
                    break;
                }
            }
        }
        if hit.is_some() {
            return hit;
        }
        distance += pair[0].0.distance(pair[1].0);
    }
    None
}

pub(super) fn branch_exit(m: &MeshData, a: Vec3, b: Vec3) -> Option<Vec2> {
    let hit = collar(m, m.idx.len(), &[(a, 0.), (b, 0.)], true, None)?;
    (hit.at.y > 0. && hit.band == 0).then(|| uv(true, 0, hit.u, hit.t))
}

// A complete strip is about a metre of wood. Put each change of strip on
// the closest existing ring, copying just its corners for the other UVs.
pub(super) fn limb(
    m: &mut MeshData,
    stem: usize,
    first: usize,
    indices: usize,
    sides: usize,
    pts: &[(Vec3, f32)],
    // How far the bark of each corner moved along the limb, or nothing.
    slid: &[f32],
    oak: bool,
    base: f32,
    border: f32,
    whorl: f32,
    seed: u32,
    silver: bool,
    parts: &[Part],
) {
    let row = sides + 1;
    let end = m.pos.len();
    let last = pts.len() - 1;
    let mut dist = Vec::with_capacity(pts.len());
    dist.push(0.);
    for pair in pts.windows(2) {
        dist.push(dist.last().unwrap() + pair[0].0.distance(pair[1].0));
    }
    let site = if stem > 0 {
        collar(m, stem, pts, oak, None)
    } else {
        None
    };
    // On a sloping bough the lower and upper edges can leave the
    // parent a whole ring apart. Use the skin under each edge.
    let mut edges = Vec::new();
    if let Some(hit) = &site {
        if pts[0].1 > 0.025 {
            let count = dist.partition_point(|&s| s <= hit.distance + 0.42);
            for j in 0..sides {
                edges.push(collar(
                    m,
                    stem,
                    &pts[..(count + 1).min(pts.len())],
                    oak,
                    Some((first + j, row)),
                ));
            }
        }
    }
    let mut band = site
        .as_ref()
        .map_or(if !oak && pts[0].0.y > whorl { 4 } else { 1 }, |s| s.band);
    // The parent's tangent can point towards either end of the
    // unrolled half-ring. Match it before blending or the grain folds.
    let reverse = site
        .as_ref()
        .is_some_and(|s| (m.pos[first] - pts[0].0).dot(s.tangent) > 0.);
    let phase = site.as_ref().map_or_else(|| unit(hash_u32(seed)), |s| s.u);
    let span = |band: usize| {
        if oak {
            [border, 1.05, 1.05][band]
        } else {
            [border, 0.99, 0.99, 3.78, 1.06, 1.06][band]
        }
    };
    let mut from = site.as_ref().map_or(0., |s| s.distance - s.t * span(band));
    let mut a = 0;
    loop {
        let target = from + span(band);
        let mut b = a + 1;
        while b < last && (dist[b] + dist[b + 1]) * 0.5 < target {
            b += 1
        }
        // The branch starts inside its parent. Never spend a whole strip
        // inside the trunk, even if the exit lies just below a strip edge.
        if let Some(s) = &site {
            while b < last && dist[b] < s.distance + 0.09 {
                b += 1
            }
        }
        // A strip ends where the bark kept its place. In a hard bend it would leave a piece out.
        let kept = |b: usize| slid.get(b * row..(b + 1) * row).is_none_or(|r| r.iter().all(|s| s.abs() < 0.005));
        if let Some(c) = (b..last).take_while(|&c| dist[c] < target + 0.35 * span(band)).find(|&c| kept(c)) { b = c }
        let start = from.min(dist[a]);
        let length = if b == last {
            (dist[b] + 2. * pts[b].1 - start).max(span(band))
        } else {
            dist[b] - start
        };
        let length = length.max(1e-6);
        let copy = m.pos.len();
        let until = if b == last {
            end
        } else {
            first + (b + 1) * row
        };
        for i in first + a * row..until {
            let ring = ((i - first) / row).min(last);
            let j = (i - first) % row;
            let radius = pts[ring].1;
            let cap = i >= first + pts.len() * row;
            let s = dist[ring]
                + if cap {
                    if i == end - 1 { 2. * radius } else { radius }
                } else {
                    0.
                };
            // Where one strip ends and the next begins, both keep the length of the limb.
            let edge = cap || ring == 0 || ring == a || ring == b;
            let s = s + if edge { 0. } else { slid.get(i - first).copied().unwrap_or(0.) };
            let t = ((s - start) / length).clamp(0., 1.);
            // Borrow a narrow piece of the strip for thinner wood. Turn
            // back on the opposite side to close it without a vertical seam.
            let half = sides / 2;
            let turn = if j <= half {
                j as f32 / half as f32
            } else {
                (sides - j) as f32 / (sides - half) as f32
            };
            let turn = if reverse { 1. - turn } else { turn };
            let width = (0.78 * radius / base).clamp(0.007, 1.);
            let mid = phase.clamp(0.5 * width, 1. - 0.5 * width);
            let mut u = if i == end - 1 {
                mid
            } else {
                mid + (turn - 0.5) * width
            };
            let mut v = t;
            let mut n = m.nrm[i];
            let mut tan = m.tan[i];
            if (j > half) != reverse {
                tan = -tan;
            }
            let edge = edges.get(j % sides).and_then(Option::as_ref);
            if let Some(site) = edge.or(site.as_ref()) {
                let blend = 1. - smoothstep(0., 0.42, s - site.distance);
                let grain = blend * (1. - 0.62 * smoothstep(0., 0.17, s - site.distance));
                if blend > 0. {
                    let delta = m.pos[i] - site.at;
                    let along = site.normal.cross(site.tangent);
                    // Project across the collar at the exit, then let the
                    // grain run along the limb as it turns away.
                    let projected =
                        site.u + delta.dot(site.tangent) / (std::f32::consts::TAU * base);
                    if (u - projected).abs() < 0.5 {
                        u = lerp(u, projected.clamp(0., 1.), 0.92 * grain);
                    }
                    if a == 0 && site.band == band {
                        let p = site.t + delta.dot(along) / span(band);
                        v = lerp(
                            t,
                            p.clamp(0., 1.),
                            0.87 * grain * (1. - smoothstep(0.84, 1., t)),
                        );
                    }
                    let w = blend * 0.95 * smoothstep(-0.98, -0.60, n.dot(site.normal));
                    n = n.lerp(site.normal, w).normalize_or(n);
                    let axis = tan.truncate().lerp(site.tangent, w);
                    tan = (axis - n * axis.dot(n))
                        .normalize_or(basis(n).0)
                        .extend(tan.w);
                }
            }
            let tex = if silver {
                let young = smoothstep(0.030, 0.008, radius);
                // Continue the lip onto the underside of the arm.
                let grain = 0.706 + 0.045 * u + 0.17 * young;
                let lip = edge.or(site.as_ref()).map_or(0., |site| {
                    parts.iter().map(|&part| sleeve(part, pts[0].1, m.nrm[i].y, s - site.distance)).fold(0., f32::max)
                });
                uv(true, band.max(1), lerp(grain, 0.989, lip), v)
            } else { uv(oak, band, u, v) };
            if ring == b && b < last {
                m.push(m.pos[i], n, tex, tan, m.aux[i]);
            } else {
                m.uv[i] = tex;
                m.nrm[i] = n;
                m.tan[i] = tan;
            }
        }
        if b == last {
            break;
        }
        let offset = indices + (b - 1) * sides * 6;
        for index in &mut m.idx[offset..offset + sides * 6] {
            if *index as usize >= first + b * row {
                *index += (copy - first - b * row) as u32
            }
        }
        a = b;
        from = dist[b];
        band = match band {
            0 | 2 => 1,
            1 => 2,
            3 | 5 => 4,
            _ => 5,
        };
    }
    // Texture direction reverses at the fold. The two faces there
    // need opposite tangents, as at the cut along the first column.
    let mut previous = None;
    for segment in 0..last {
        let offset = indices + (segment * sides + sides / 2) * 6;
        for k in [0, 5] {
            let i = m.idx[offset + k] as usize;
            let copy = match previous {
                Some((p, c)) if p == i => c,
                _ => m.push(m.pos[i], m.nrm[i], m.uv[i], -m.tan[i], m.aux[i]),
            };
            m.idx[offset + k] = copy;
            if k == 0 {
                m.idx[offset + 3] = copy;
            }
            previous = Some((i, copy));
        }
    }
}

// Every boundary is a multiple of one guard width. Until the guard is
// one pixel wide, every 2x2 reduction therefore belongs to one strip.
// Reconcile the two edge rows at each scale. Below that `distant` goes on
// halving, strip by strip.
fn atlas(width: usize, oak: bool, kind: TexKind, data: Vec<u8>, vertical: usize) -> Tex {
    let h = ROWS_IN_MAP * (width / 256) * vertical;
    let mut map = Tex::new(width as u32, h as u32, kind, data);
    let last = (width / 256).ilog2() as usize;
    // (band index, upper end). Each group meets at one growth ring.
    let groups: &[&[(usize, bool)]] = if oak {
        &[
            &[(1, false), (2, true), (0, true)],
            &[(1, true), (2, false)],
        ]
    } else {
        &[
            &[(1, false), (2, true), (3, false), (0, true)],
            &[(1, true), (2, false)],
            &[(3, true), (4, false), (5, true)],
            &[(4, true), (5, false)],
        ]
    };
    for level in 0..=last {
        let w = width >> level;
        let g = w / 256;
        let n = if oak { 126 * g } else { 28 * g };
        let index = |x: usize, y: usize, len: usize| {
            if !oak && len == n {
                x * w + y
            } else {
                y * w + x
            }
        };
        let pixels = &mut map.mips[level];
        let edge = |(band, top): (usize, bool)| {
            if band == 0 {
                return (0, w, (ROWS_IN_MAP - FOOT + 1) * g * vertical);
            }
            let (a, len) = upper(oak)[band - 1];
            if !oak {
                return (g, n, (a + if top { len } else { 0 }) * g);
            }
            let y = FOOT + a % COLUMN + if top { len } else { 0 };
            (
                (1 + 128 * (a / COLUMN)) * g,
                n,
                (ROWS_IN_MAP - y) * g * vertical,
            )
        };
        for &group in groups {
            let (start, _, y) = edge(group[0]);
            // Use the same slice on both sides. At the change in density
            // smooth the common row before resampling it around the foot.
            let mut line: Vec<[u8; 4]> = (0..n)
                .map(|i| {
                    let x = start + i;
                    std::array::from_fn(|c| {
                        let a = pixels[4 * index(x, y - 1, n) + c] as u16;
                        let b = pixels[4 * index(x, y, n) + c] as u16;
                        ((a + b + 1) / 2) as u8
                    })
                })
                .collect();
            if group.iter().any(|&(b, _)| b == 0) {
                // Reduce the frequency jump without washing out the shared
                // row. Colour already lost fine contrast in the foot fade.
                let passes = if kind == TexKind::Color { 2 } else { 6 };
                for _ in 0..passes {
                    let src = line.clone();
                    for (i, p) in line.iter_mut().enumerate() {
                        *p = std::array::from_fn(|c| {
                            ((src[(i + n - 1) % n][c] as u16
                                + 2 * src[i][c] as u16
                                + src[(i + 1) % n][c] as u16
                                + 2)
                                / 4) as u8
                        });
                    }
                }
            }
            if kind == TexKind::Normal {
                for p in &mut line {
                    unit_normal(p)
                }
            }
            for &band in group {
                let (start, len, y) = edge(band);
                let pad = if len == w { 0 } else { g };
                for x in start - pad..start + len + pad {
                    let mut value = if len == n {
                        line[(x + n - start) % n]
                    } else {
                        let u = (x as f32 + 0.5) * n as f32 / w as f32 - 0.5;
                        let i = (u.floor() as i32).rem_euclid(n as i32) as usize;
                        std::array::from_fn(|c| {
                            let near = [n - 1, 0, 1, 2].map(|k| line[(i + k) % n][c] as f32);
                            curve(near, u - u.floor()).round() as u8
                        })
                    };
                    if kind == TexKind::Normal && len != n {
                        unit_normal(&mut value)
                    }
                    let forward = !oak && len == n;
                    let inner = if band.1 != forward { y } else { y - 1 };
                    let outer = 2 * y - 1 - inner;
                    let mut pair = [value; 2];
                    if kind == TexKind::Normal && group.iter().any(|&(b, _)| b == 0) {
                        // Two flat copies of a filtered row made a visible belt.
                        // Split the shared normal into equal and opposite turns,
                        // towards the original surface sample and its reflection.
                        // The midpoint still filters to the same direction and
                        // length on every strip, even at a change in resolution.
                        let decode = |p: &[u8]| {
                            (Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) - Vec3::splat(127.5))
                                .normalize_or(Vec3::Z)
                        };
                        let axis = decode(&value);
                        let src = decode(&pixels[4 * index(x, inner, len)..]);
                        let mut tangent = sideways(axis, src);
                        if tangent.z.abs() * 0.34 > axis.z {
                            let along = Vec3::Z.cross(axis).normalize_or(Vec3::X);
                            tangent = if along.dot(src) < 0. { -along } else { along };
                        }
                        for (p, k) in pair.iter_mut().zip([0.20, -0.20]) {
                            let n = (axis + tangent * k).normalize();
                            p[..3].copy_from_slice(&n.to_array().map(|x| to_u8(0.5 * x + 0.5)));
                        }
                    }
                    if kind == TexKind::Color && group.iter().any(|&(b, _)| b == 0) {
                        // Carry the pigment variation up to the join. Opposite
                        // offsets preserve the same bilinear midpoint on both sides.
                        let src = &pixels[4 * index(x, inner, len)..];
                        for c in 0..3 {
                            let v = value[c] as i16;
                            let limit = v.min(255 - v);
                            let d = ((src[c] as i16 - v) * 3 / 4).clamp(-limit, limit);
                            pair[0][c] = (v + d) as u8;
                            pair[1][c] = (v - d) as u8;
                        }
                    }
                    for (row, pixel) in [inner, outer].into_iter().zip(pair) {
                        let j = 4 * index(x, row, len);
                        pixels[j..j + 4].copy_from_slice(&pixel);
                    }
                }
            }
        }
    }
    distant(&mut map, last, oak, kind, vertical);
    map
}

/// Which strip a texel belongs to, guard included, on the size where a guard
/// is one texel wide.
fn owner(oak: bool, x: usize, y: usize) -> usize {
    if y >= COLUMN {
        return 0;
    }
    if oak {
        return 1 + x / 128;
    }
    1 + upper(oak)
        .iter()
        .position(|&(a, n)| x < a + n + 1)
        .unwrap_or(upper(oak).len() - 1)
}

/// The sizes below the last one with whole guards. One texel can lie across
/// two strips there, so each takes its colour only from the strip under its
/// middle. The two sides of a join no longer read exactly the same here, but
/// they differ no more than any two neighbours on the bark, so no step shows.
fn distant(map: &mut Tex, last: usize, oak: bool, kind: TexKind, vertical: usize) {
    let (w0, h0) = (256, ROWS_IN_MAP * vertical);
    let (near, far) = map.mips.split_at_mut(last + 1);
    let colour = |c: usize| kind == TexKind::Color && c < 3;
    let light: Vec<[f32; 4]> = near[last]
        .chunks_exact(4)
        .map(|p| {
            std::array::from_fn(|c| {
                if colour(c) {
                    hex(p[c] as u32).z
                } else {
                    p[c] as f32 / 255.
                }
            })
        })
        .collect();
    // Texels of the last whole size under one texel, with the share of each.
    let under = |i: usize, n: usize, n0: usize| {
        let step = n0 as f32 / n as f32;
        let (lo, hi) = (i as f32 * step, (i + 1) as f32 * step);
        (lo as usize..(hi.ceil() as usize).min(n0))
            .map(move |j| (j, (hi.min(j as f32 + 1.) - lo.max(j as f32)).max(0.)))
    };
    for (k, level) in far.iter_mut().enumerate() {
        let (w, h) = ((w0 >> (k + 1)).max(1), (h0 >> (k + 1)).max(1));
        // The upper strips have no texels of their own any more.
        let whole = w < 8;
        for (o, texel) in level.chunks_exact_mut(4).enumerate() {
            let (x, y) = (o % w, o / w);
            let own = |x: usize, y: usize| owner(oak, x, y / vertical);
            let middle = own((2 * x + 1) * w0 / (2 * w), (2 * y + 1) * h0 / (2 * h));
            let mut sum = [0f32; 4];
            let mut total = 0.;
            let mut add = |i: usize, j: usize, part: f32| {
                total += part;
                for c in 0..4 {
                    sum[c] += part * light[j * w0 + i][c];
                }
            };
            if whole {
                for (o, _) in light.iter().enumerate() {
                    add(o % w0, o / w0, 1.);
                }
            } else {
                for (j, b) in under(y, h, h0) {
                    for (i, a) in under(x, w, w0) {
                        if own(i, j) == middle {
                            add(i, j, a * b)
                        }
                    }
                }
            }
            let mean: [f32; 4] = std::array::from_fn(|c| sum[c] / total);
            let mut p: [u8; 4] =
                std::array::from_fn(|c| if colour(c) { to_srgb8(mean[c]) } else { to_u8(mean[c]) });
            if kind == TexKind::Normal {
                unit_normal(&mut p)
            }
            texel.copy_from_slice(&p);
        }
    }
}

/// A curve through four points, read between the two middle ones. A straight
/// blend cuts the slopes beside a crack, and then the two sides of a join
/// differ. It never leaves the range of the two middle points.
fn curve([p, q, r, s]: [f32; 4], t: f32) -> f32 {
    let bend = 2. * p - 5. * q + 4. * r - s + t * (3. * (q - r) + s - p);
    (q + 0.5 * t * (r - p + t * bend)).clamp(q.min(r), q.max(r))
}

/// The way `src` leans away from `axis`. Where both agree only rounding noise
/// is left, and it can point along the axis. Then any fixed way aside will do.
fn sideways(axis: Vec3, src: Vec3) -> Vec3 {
    let aside = src - axis * src.dot(axis);
    if aside.length_squared() > 1e-6 {
        aside.normalize()
    } else {
        basis(axis).0
    }
}

fn unit_normal(p: &mut [u8; 4]) {
    let n = (Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) - Vec3::splat(127.5))
        .normalize_or(Vec3::Z);
    p[..3].copy_from_slice(&n.to_array().map(|x| to_u8(0.5 * x + 0.5)));
}

pub(super) fn bake(
    p: &SheetParams,
    foot: &Foot,
    oak: bool,
    tint: Vec3,
    lengths: &[f32; 65],
    leader_height: f32,
    diameter: &dyn Fn(usize, f32) -> f32,
    thin: Option<(bool, u32, &[Scar])>,
) -> Sheet {
    let clock = Clock::start();
    let width = p.texture_size as usize;
    let vertical = if thin.is_some() { 2 } else { 1 };
    let guard = width / 256;
    let g = guard * vertical;
    let h = ROWS_IN_MAP * g;
    let crate::skin::Material::Bark(material) = &p.material else {
        unreachable!()
    };
    // The atlas size is fixed. Above the tallest modelled foot, stretch
    // the schedule rather than indexing beyond the simulated growth rows.
    let border =
        (100. * foot.bark_end(oak && thin.is_none())).clamp(40., if oak { 900. } else { 370. });
    let cm = if oak {
        [0., 105., 210., 0., 0., 0.]
    } else {
        [0., 99., 198., 576., 682., 788.]
    }
    .map(|v| v + border);
    let paper = thin.map(|(birch, years, scars)| paper::grow(birch, p.seed, foot, scars, years,*lengths));
    let trunk = paper.is_none().then(|| {
        let growth = GrowthProfile::new(oak, material.age, &cm[..upper(oak).len() + 1], diameter);
        let years = growth.years;
        let mut trunk = Trunk::new(oak, p.seed, foot, growth);
        trunk.leader_height = leader_height;
        for year in 1..=years {
            trunk.year(year)
        }
        trunk
    });
    let girth = trunk
        .as_ref()
        .map_or_else(|| paper::surface_girth(foot), |t| t.girth);
    let shaded = unit(hash_u32(p.seed ^ 0xd914)) * std::f32::consts::TAU;
    let mut albedo = vec![255; 4 * width * h];
    let mut normal = albedo.clone();
    let mut orm = albedo.clone();
    let mut mask = vec![0; 4 * width * h];
    let mut height = vec![0.; width * h];
    for below in [true, false] {
        let sideways = !below && !oak;
        let (w, rows) = if below {
            (width, FOOT * g)
        } else if sideways {
            ((COLUMN - 2) * g, width)
        } else {
            (width / 2 - 2 * guard, 2 * COLUMN * g)
        };
        let bands = upper(oak);
        // Half-open storage bounds of each physical continuation, including
        // the filtering margins and each independently evaluated splice.
        let mut limits = vec![(0, rows); rows];
        let mut samples = vec![0.; rows];
        let mut dy = vec![0.; rows];
        if below {
            for y in 0..rows {
                let row = y as f32 / g as f32 - 1.;
                samples[y] = (border / 2.5) * foot_height(oak, row + 0.5 / g as f32).max(0.);
                dy[y] =
                    (border * 4.) * (foot_height(oak, row + 1. / g as f32) - foot_height(oak, row));
            }
        } else {
            for (i, &(a, n)) in bands.iter().enumerate() {
                let pitch = (cm[i + 1] - cm[i]) / (n * g) as f32;
                let bounds = ((a - 1) * g, (a + n + 1) * g);
                limits[bounds.0..bounds.1].fill(bounds);
                for y in bounds.0..bounds.1 {
                    samples[y] = cm[i] + (y as f32 + 0.5 - (a * g) as f32) * pitch;
                    dy[y] = pitch * 10.;
                }
            }
        }
        let mut splices = Vec::new();
        // Carry an actual neighbouring piece over the wrap, tapering the
        // splice along the torn margins instead of cutting a horizontal line.
        for &(from, to) in if below {
            &[][..]
        } else if oak {
            &[(0, 1)][..]
        } else {
            &[(0, 1), (0, 2), (3, 4)][..]
        } {
            let edge = if to == 2 {
                bands[to].0 * g
            } else {
                (bands[to].0 + bands[to].1) * g
            };
            let first = samples.len();
            let origin = cm[from];
            let span = bands[to].1 * g / 4;
            for y in edge.saturating_sub(span).max((bands[to].0 - 1) * g)
                ..(edge + span).min((bands[to].0 + bands[to].1 + 1) * g)
            {
                // Evaluate a second slice of the grown stem at the spacing
                // of the receiving band, including its filtering margin.
                dy.push(dy[y]);
                splices.push((y, samples.len(), edge, span));
                samples.push(origin + (y as f32 + 0.5 - edge as f32) * dy[y] * 0.1);
            }
            limits.resize(samples.len(), (first, samples.len()));
        }
        let stretch = (below && oak && paper.is_none() && !foot.roots.is_empty()).then(|| {
            (0..(border * 0.34) as usize)
                .map(|row| ring_stretch(foot, lengths, row))
                .collect::<Vec<_>>()
        });
        let mut skin = if let Some(paper) = &paper {
            paper.surface(w, &samples, &dy, below)
        } else {
            let trunk = trunk.as_ref().unwrap();
            trunk.raster(
                trunk.growth.years,
                w,
                &samples,
                &dy,
                &limits,
                stretch.as_deref().map(|s| (s, p.seed)),
            )
        };
        for (y, source, edge, span) in splices {
            for x in 0..w {
                let q = skin[source * w + x];
                let a = &mut skin[y * w + x];
                let t = 1.
                    - smoothstep(
                        0.20,
                        0.96 + 0.26 * grain(x as f32 * 32. / w as f32, 1., 32, 56),
                        (y as f32 + 0.5 - edge as f32).abs() / span as f32,
                    );
                a.detail = a.detail.lerp(q.detail, t);
                a.z = lerp(a.z, q.z, t);
                a.colour = a.colour.lerp(q.colour, t);
                a.rough = lerp(a.rough, q.rough, t);
            }
        }
        let dx = girth / w as f32;
        let stride = if below {
            width
        } else if sideways {
            COLUMN * g
        } else {
            width / 2
        };
        let range = if below {
            COLUMN * g * width..h * width
        } else {
            0..COLUMN * g * width
        };
        let bytes = range.start * 4..range.end * 4;
        albedo[bytes.clone()]
            .par_chunks_mut(stride * 4)
            .zip(normal[bytes.clone()].par_chunks_mut(stride * 4))
            .zip(orm[bytes.clone()].par_chunks_mut(stride * 4))
            .zip(mask[bytes].par_chunks_mut(stride * 4))
            .zip(height[range].par_chunks_mut(stride))
            .enumerate()
            .for_each(|(line, ((((rgb, nrm), orm), mask), height))| {
                let y = if below {
                    rows - 1 - line
                } else if sideways {
                    line
                } else {
                    (1 + line % 2) * COLUMN * g - 1 - line / 2
                };
                let step = dy[y];
                let (lo, hi) = limits[y];
                for col in 0..stride {
                    let x = if below { col } else { (col + w - guard) % w };
                    let i = y * w + x;
                    let mut a = skin[i];
                    let at = |u: i32, v: usize| {
                        let col = if below {
                            u as usize & (w - 1)
                        } else {
                            u.rem_euclid(w as i32) as usize
                        };
                        skin[v * w + col]
                    };
                    let z = |u: i32, v: usize| at(u, v).z;
                    let ix = x as i32;
                    let slope = |u: i32, v: usize, s: Skin| {
                        Vec3::new(
                            (z(u - 1, v) - z(u + 1, v)) / (2. * dx) + s.detail.x,
                            (z(u, (v + 1).min(hi - 1)) - z(u, v.saturating_sub(1).max(lo)))
                                / (2. * step)
                                + s.detail.y,
                            1.,
                        )
                        .normalize()
                    };
                    let mut normal = slope(ix, y, a);
                    if below && samples[y] > (border - 65.).max(0.64 * border) {
                        // The next band has half as many columns around oak
                        // and about one in nine around pine. Reconstruct its
                        // footprint from the cork without another map.
                        // Stagger the transition along the actual cork margins.
                        let edge = border - 50_f32.min(0.28 * border)
                            + 16. * a.weathering
                            + 7. * grain(x as f32 * 32. / w as f32, samples[y] * 0.045, 32, p.seed);
                        let fade = smoothstep(edge.min(border - 5.), border - 3., samples[y]);
                        // Averaging nine columns removes nearly all of the
                        // fine grain. Keep a little of it on the last scales
                        // until the two sides actually meet.
                        let fade = if oak {
                            fade
                        } else {
                            fade * (0.77 + 0.23 * smoothstep(border - 8., border, samples[y]))
                        };
                        let width = if oak { 2 } else { 9 };
                        let count = width;
                        let centre = (x as f32 + 0.5) / width as f32 - 0.5;
                        let left = centre.floor() as i32;
                        let tx = centre - left as f32;
                        let mut colour = Vec3::ZERO;
                        let mut n = Vec3::ZERO;
                        let mut h = 0.;
                        let mut rough = 0.;
                        for (u, factor) in [(left, 1. - tx), (left + 1, tx)] {
                            let weight = factor / count as f32;
                            for j in 0..count {
                                let k = u * width + j;
                                let s = at(k, y);
                                colour += s.colour * weight;
                                n += slope(k, y, s) * weight;
                                h += s.z * weight;
                                rough += s.rough * weight;
                            }
                        }
                        a.colour = a.colour.lerp(colour, fade);
                        a.z = lerp(a.z, h, fade);
                        a.rough = lerp(a.rough, rough, fade);
                        normal = normal.lerp(n, fade).normalize_or(Vec3::Z);
                    }
                    let mut sky = 0.;
                    for (u, v) in [
                        (-1i32, 0i32),
                        (1, 0),
                        (0, 1),
                        (0, -1),
                        (-1, -1),
                        (-1, 1),
                        (1, -1),
                        (1, 1),
                    ] {
                        let mut slope = 0f32;
                        let pitch = ((dx * u as f32).powi(2) + (step * v as f32).powi(2)).sqrt();
                        for d in [1, 2, 4, 8, 16, 32, 64] {
                            if pitch * d as f32 > 80. {
                                break;
                            }
                            let j = (y as i32 + v * d) as usize;
                            if j < lo || j >= hi {
                                break;
                            }
                            slope = slope.max((z(ix + u * d, j) - a.z) / (pitch * d as f32));
                        }
                        sky += 1. / (1. + slope * slope);
                    }
                    // Algae spread over damp patches, including the tops of
                    // the plates. Depth affects the lighting, never the mask.
                    let u = x as f32 / w as f32;
                    let shade = (u * std::f32::consts::TAU - shaded).cos();
                    let wet = p.growth.moss.clamp(0., 1.);
                    let h = samples[y];
                    let moss = if h < 204. && wet > 0. {
                        // Old plates differ in how long they stay wet. Retain
                        // that difference across an entire plate. Fine patches
                        // spread from those damp spots, not along the clefts.
                        let damp = grain(u * 5., h * 0.026, 5, p.seed ^ 412);
                        let tuft = grain(u * 21., h * 0.116, 21, p.seed ^ 910);
                        let dust = grain(u * 57., h * 0.31, 57, p.seed ^ 818);
                        let broken = grain(u * 131., h * 0.73, 131, p.seed ^ 427);
                        let cover = 0.58 * wet
                            + 0.23 * shade
                            + 0.29 * damp
                            + 0.40 * a.weathering
                            + 0.36 * tuft
                            + 0.23 * dust
                            + 0.14 * broken;
                        let strength =
                            smoothstep(0., 0.25, wet) * (0.57 + 0.43 * smoothstep(0.25, 0.90, wet));
                        strength * (1. - smoothstep(0., 204., h)) * smoothstep(0.115, 0.73, cover)
                    } else {
                        0.
                    };
                    let c = if paper.is_some() {
                        a.colour
                    } else {
                        a.colour * Vec3::new(0.96, 0.91, 0.86)
                    };
                    // Even dense growth follows the light and dark of the
                    // plate, but has its own pigment over the orange cork.
                    let value = c.dot(Vec3::new(0.213, 0.715, 0.072));
                    // Leave the quiet film alone. Only thick colonies turn olive.
                    let pigment = Vec3::new(0.61, 0.89, 0.52)
                        .lerp(Vec3::new(0.68, 0.78, 0.31), smoothstep(0.25, 1., wet));
                    let algae = value.min(c.y * 1.07) * pigment;
                    let j = col * 4;
                    rgb[j..j + 3]
                        .copy_from_slice(&(c.lerp(algae, moss) * tint).to_array().map(to_srgb8));
                    nrm[j..j + 3].copy_from_slice(
                        &normal.to_array().map(|v| (127.5 + 127.5 * v).round() as u8),
                    );
                    let change = a.detail.z.clamp(-0.07, 0.07);
                    let rough = a.rough + change.min(0.5 * (1. - a.rough).max(0.));
                    orm[j..j + 3].copy_from_slice(&[
                        (255. * sky / 8.).round() as u8,
                        (255. * rough).round() as u8,
                        0,
                    ]);
                    mask[j] = (smoothstep(0.5, 8., -a.z) * 255.) as u8;
                    mask[j + 3] = (moss * 255.) as u8;
                    height[col] = a.z * 0.001;
                }
            });
    }
    if !oak {
        // Pack each upper strip sideways after shading in physical axes.
        let rows = COLUMN * g;
        let count = rows * width;
        let mut tmp = vec![0; count * 4];
        for map in [&mut albedo, &mut normal, &mut orm, &mut mask] {
            tmp.par_chunks_mut(width * 4)
                .enumerate()
                .for_each(|(y, row)| {
                    for (x, sample) in row.chunks_exact_mut(4).enumerate() {
                        let i = (x * rows + y) * 4;
                        sample.copy_from_slice(&map[i..i + 4]);
                    }
                });
            map[..count * 4].copy_from_slice(&tmp);
        }
        let src = height[..count].to_vec();
        height[..count]
            .par_chunks_mut(width)
            .enumerate()
            .for_each(|(y, row)| {
                for (x, sample) in row.iter_mut().enumerate() {
                    *sample = src[x * rows + y];
                }
            });
    }
    let tex = |k, data| atlas(width, oak, k, data, vertical);
    let mut albedo = tex(TexKind::Color, albedo);
    if matches!(thin, Some((true, _, _))) {
        birch_branches(&mut albedo, tint, p.seed);
    }
    Sheet {
        params: p.clone(),
        tex: PbrTextures {
            albedo,
            normal: tex(TexKind::Normal, normal),
            orm: tex(TexKind::Linear, orm),
        },
        mask: tex(TexKind::Linear, mask),
        height: Heights::new(width as u32, h as u32, &height),
        ms: clock.ms(),
    }
}
// One extra point on each long horizontal edge. Shared by both adjacent
// triangles, it tracks the most recessed part of a split in the middle
// half of that edge. Only the low-frequency part reaches the silhouette.
pub(super) fn carve(
    m: &mut MeshData,
    sheet: &Sheet,
    oak: bool,
    base: f32,
    border: f32,
    pts: &[(Vec3, f32)],
    distances: &[f32],
    detail: bool,
) {
    let map = &sheet.height;
    let w = map.width as usize;
    let height = |uv: Vec2| {
        let x = (uv.x.rem_euclid(1.) * w as f32) as usize;
        let y = (uv.y * map.height as f32) as usize;
        let r = (w / 384).max(1);
        let mut sum = 0.;
        for dx in [w - r, w, w + r] {
            for dy in [y - r / 2, y, y + r / 2] {
                sum += map.metres(((x + dx) % w) as u32, dy as u32)
            }
        }
        sum / 9.
    };
    let foot_y = |uv: Vec2| foot_height(oak, (1. - uv.y) * ROWS_IN_MAP as f32 - 1.);
    let mut inserted = Vec::new();
    if detail {
        let mut made = std::collections::BTreeMap::new();
        let mut idx = Vec::with_capacity(m.idx.len() + 6000);
        for tri in std::mem::take(&mut m.idx).chunks_exact(3) {
            let edge = (0..3).find(|&j| {
                let (a, b) = (tri[j] as usize, tri[(j + 1) % 3] as usize);
                let h = foot_y(m.uv[a]);
                m.uv[a].y == m.uv[b].y
                    && h > 0.001
                    && h < 2.499
                    && m.pos[a].y > 0.
                    && m.pos[b].y > 0.
            });
            let Some(j) = edge else {
                idx.extend_from_slice(tri);
                continue;
            };
            let (a, b, c) = (tri[j], tri[(j + 1) % 3], tri[(j + 2) % 3]);
            let key = (a.min(b), a.max(b));
            if made.len() >= 1000 && !made.contains_key(&key) {
                idx.extend_from_slice(tri);
                continue;
            }
            let (ia, ib) = (key.0 as usize, key.1 as usize);
            let t = [0.5, 0.375, 0.625, 0.25, 0.75]
                .into_iter()
                .min_by(|&u, &v| {
                    height(m.uv[ia].lerp(m.uv[ib], u))
                        .total_cmp(&height(m.uv[ia].lerp(m.uv[ib], v)))
                })
                .unwrap();
            // A face through the middle of a plate already follows the
            // surface. Split only across a cleft that the chord bridges.
            if oak {
                let chord = lerp(height(m.uv[ia]), height(m.uv[ib]), t);
                let floor = height(m.uv[ia].lerp(m.uv[ib], t));
                if chord - floor < 0.00055 * (base / 0.24).min(1.) {
                    idx.extend_from_slice(tri);
                    continue;
                }
            }
            let mid = *made.entry(key).or_insert_with(|| {
                let (a, b) = (ia, ib);
                inserted.push((m.pos.len(), a, b, t));
                let n = m.nrm[a].lerp(m.nrm[b], t).normalize_or(m.nrm[a]);
                let tangent = m.tan[a]
                    .truncate()
                    .lerp(m.tan[b].truncate(), t)
                    .normalize_or(m.tan[a].truncate());
                m.push(
                    m.pos[a].lerp(m.pos[b], t),
                    n,
                    m.uv[a].lerp(m.uv[b], t),
                    tangent.extend(m.tan[a].w),
                    m.aux[a].lerp(m.aux[b], t),
                )
            });
            idx.extend([a, mid, c, mid, b, c]);
        }
        m.idx = idx;
    }
    // Move radially, keeping every ring at the same height. The seam
    // and both ends of the unique strip keep the original surface.
    #[cfg(test)]
    let original = m.pos.clone();
    let mut radial = vec![Vec3::ZERO; m.pos.len()];
    for (i, p) in m.pos.iter_mut().enumerate() {
        let h = foot_y(m.uv[i]);
        if !(0. ..=2.5001).contains(&h) {
            continue;
        }
        let y = if p.y < 0. || oak {
            p.y
        } else {
            h * (border / 2.5)
        };
        let k = distances
            .partition_point(|d| *d < y)
            .clamp(1, pts.len() - 1);
        let t =
            ((y - distances[k - 1]) / (distances[k] - distances[k - 1]).max(1e-6)).clamp(0., 1.);
        let centre = pts[k - 1].0.lerp(pts[k].0, t);
        let dir = (*p - centre).with_y(0.).normalize_or(Vec3::X);
        radial[i] = dir;
        if detail && p.y > 0. && h < 2.499 {
            let fade = smoothstep(0., 0.14, h) * (1. - smoothstep(2.18, 2.5, h));
            let depth = (height(m.uv[i]) * 0.65)
                .clamp(-0.016 - 0.005 * smoothstep(0.34, 0.53, base), 0.004);
            *p += dir * (depth * fade * (base / 0.24).min(1.));
        }
    }
    // Bound the extra dip relative to the displaced chord. A deep
    // valley common to both ends keeps its depth. A narrow cut cannot
    // turn a quarter-edge into a steep facet for the whole ring interval.
    for (i, a, b, t) in inserted {
        let chord = m.pos[a].lerp(m.pos[b], t);
        let short = m.pos[a].distance(m.pos[b]) * t.min(1. - t);
        let dip = (chord - m.pos[i]).dot(radial[i]);
        m.pos[i] += radial[i] * (dip - 0.16 * short).max(0.);
    }
    #[cfg(test)]
    if detail {
        // Compare to the undisplaced surface independently of lighting normals.
        for tri in m.idx.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|v| v as usize);
            let face = |p: &[Vec3]| (p[b] - p[a]).cross(p[c] - p[a]);
            let before = face(&original);
            if before.length_squared() > 1e-16 {
                assert!(
                    before.dot(face(&m.pos)) > 0.,
                    "reversed face {tri:?} at {:?}",
                    original[a]
                );
            }
        }
    }
    // A sharp hollow can turn through more than a right angle between
    // samples. Preserve winding and ease only the affected lighting normals.
    for _ in 0..6 {
        let mut clean = true;
        for tri in m.idx.chunks_exact(3) {
            let [a, b, c] = [tri[0], tri[1], tri[2]].map(|v| v as usize);
            if radial[a] == Vec3::ZERO {
                continue;
            }
            let face = (m.pos[b] - m.pos[a])
                .cross(m.pos[c] - m.pos[a])
                .normalize_or_zero();
            if face.dot(m.nrm[a] + m.nrm[b] + m.nrm[c]) <= 0.03 {
                clean = false;
                for i in [a, b, c] {
                    let n = (m.nrm[i] + face * 0.55).normalize_or(radial[i]);
                    let t = m.tan[i].truncate();
                    m.nrm[i] = n;
                    m.tan[i] = (t - n * t.dot(n))
                        .normalize_or(basis(n).0)
                        .extend(m.tan[i].w);
                }
            }
        }
        if clean {
            break;
        }
    }
}

#[test]
fn a_curve_at_a_hard_crack_stays_between_its_neighbours() {
    let steps = [0., 40., 128., 255.];
    for i in 0..256 {
        let near: [f32; 4] = std::array::from_fn(|k| steps[i >> (2 * k) & 3]);
        let (low, high) = (near[1].min(near[2]), near[1].max(near[2]));
        assert!((curve(near, 0.) - near[1]).abs() < 0.01 && (curve(near, 1.) - near[2]).abs() < 0.01);
        assert!((0..=20).all(|t| (low..=high).contains(&curve(near, t as f32 / 20.))), "{near:?}");
    }
}
#[test]
fn a_normal_equal_to_its_join_still_turns_aside() {
    // Every direction near the surface that a map can store, against itself.
    for x in 64..=191 {
        for y in 64..=191 {
            let flat = Vec3::new(x as f32 - 127.5, y as f32 - 127.5, 0.) / 127.5;
            let z = ((1. - flat.length_squared()).max(0.).sqrt() * 127.5 + 127.5).round();
            let n = (Vec3::new(x as f32, y as f32, z) - Vec3::splat(127.5)).normalize();
            let t = sideways(n, n);
            assert!(
                t.dot(n).abs() < 1e-3 && (t.length() - 1.).abs() < 1e-3,
                "{x} {y}: {t}"
            );
        }
    }
}
#[test]
fn a_split_between_rows_keeps_its_area() {
    // The two smooth banks together have the area of one full bank.
    for pitch in [4.22, 2.11, 1.52, 0.76] {
        for (inner, outer) in [(0., 0.9), (0.3, 1.8), (0., 7.)] {
            for phase in [0., 0.25, 0.5, 0.75] {
                let area: f32 = (-12..=12)
                    .map(|i| {
                        let d = ((i as f32 + phase) * pitch).abs();
                        cut_cover(d, inner, outer, pitch) * pitch
                    })
                    .sum();
                assert!((area - inner - outer).abs() < 1e-4);
            }
        }
    }
}

#[test]
fn long_limbs_repeat_by_distance_and_leave_the_parent_skin_gradually() {
    for oak in [true, false] {
        let mut mesh = MeshData::default();
        // A flat piece of the trunk, crossed normally at 20 cm.
        for (x, y) in [(-0.5, -0.5), (0.5, -0.5), (0., 0.5)] {
            mesh.push(
                Vec3::new(x, y, 0.2),
                Vec3::Z,
                uv(oak, 1, 0.5 + x / std::f32::consts::TAU, 0.5 + y),
                Vec3::X.extend(-1.),
                Vec2::ZERO,
            );
        }
        mesh.idx.extend([0, 1, 2]);
        let pts: Vec<_> = (0..=60)
            .map(|i| (Vec3::Z * (i as f32 * 0.1), 0.05))
            .collect();
        let sides = 8;
        tube(
            &mut mesh,
            &Tube {
                pts: &pts,
                sides,
                tile: Vec2::ONE,
                round: 1.,
                swell: &|_, _| 1.,
                give: &|_| 0.,
                torn: None,
            },
        );
        let before = mesh.tris();
        limb(
            &mut mesh,
            3,
            3,
            3,
            sides as usize,
            &pts,
            &[],
            oak,
            1.,
            2.5,
            6.,
            123, false, &[],
        );
        assert_eq!(mesh.tris(), before);
        let corner = |ring: usize| 3 + ring * (sides as usize + 1);
        let at = corner(2);
        assert!(mesh.nrm[at].z > 0.95);
        assert!(mesh.uv[at].distance(uv(oak, 1, 0.5 + 0.05 / std::f32::consts::TAU, 0.5)) < 0.003);
        assert!(mesh.nrm[corner(4)].z > 0.3 && mesh.nrm[corner(4)].z < 0.95);
        assert!(mesh.nrm[corner(7)].z.abs() < 0.001);
        let pitch = if oak { 1.05 } else { 0.99 };
        // Project along the strip. Pine's upper strips run along U.
        let along = |p: Vec2| if oak { p.y } else { p.x };
        let distance = |a: Vec2, b: Vec2, band| {
            pitch * along(b - a) / along(uv(oak, band, 0., 1.) - uv(oak, band, 0., 0.))
        };
        let collar = distance(mesh.uv[at], mesh.uv[corner(4)], 1);
        println!("oak={oak}, 20 cm collar uses {collar:.3} m of bark");
        assert!((0.15..0.25).contains(&collar));
        let mut wraps = 0;
        let mut metres = 0.;
        let strip = |pos: Vec2| {
            (1..=2)
                .find(|&k| {
                    let a = uv(oak, k, 0., 0.);
                    let b = uv(oak, k, 1., 1.);
                    pos.cmpge(a.min(b)).all() && pos.cmple(a.max(b)).all()
                })
                .unwrap()
        };
        for (ring, block) in mesh.idx[3..].chunks_exact(6 * sides as usize).enumerate() {
            let a = mesh.uv[block[0] as usize];
            let b = mesh.uv[block[5] as usize];
            let band = strip(a);
            assert_eq!(strip(b), band);
            if ring >= 7 {
                metres += distance(a, b, band);
            }
            if b != mesh.uv[corner(ring + 1)] {
                let next = mesh.uv[corner(ring + 1)];
                assert_eq!(strip(next), 3 - band);
                assert_eq!(along(b), along(uv(oak, band, 0., 1.)));
                assert_eq!(along(next), along(uv(oak, 3 - band, 0., 0.)));
                wraps += 1;
            }
        }
        assert!(
            wraps >= 5 && (metres - 5.3).abs() < 0.32,
            "{wraps} wraps, {metres} m"
        );
    }
}

#[test]
fn strips_of_different_tone_do_not_mix_from_afar() {
    // A black foot under strips that go from grey to white.
    for (oak, vertical) in [(true, 1), (false, 1), (false, 2)] {
        for width in [256, 512, 1024] {
            let g = width / 256;
            let tone = |band: usize| if band == 0 { 20. } else { 120. + 25. * band as f32 };
            let data: Vec<u8> = (0..width * ROWS_IN_MAP * g * vertical)
                .flat_map(|o| {
                    let v = tone(owner(oak, o % width / g, o / width / (g * vertical))) as u8;
                    [v, v, v, 255]
                })
                .collect();
            let map = atlas(width, oak, TexKind::Linear, data, vertical);
            let last = g.ilog2() as usize;
            for level in last..=last + 3 {
                let (w, h) = (width >> level, (ROWS_IN_MAP * g * vertical) >> level);
                for band in 0..=upper(oak).len() {
                    // The texel under the middle of the strip.
                    let at = uv(oak, band, 0.5, 0.5) * Vec2::new(w as f32, h as f32);
                    let v = map.mips[level][4 * (at.y as usize * w + at.x as usize)] as f32;
                    assert!(
                        (v - tone(band)).abs() < 20.,
                        "oak {oak}, rows x {vertical}, width {width}, size {level}: strip {band} is {v}, not {}",
                        tone(band)
                    );
                }
            }
        }
    }
}

// The leader and large arms sample the white part. The outer edge
// carries the brown of thin twigs and the split skin of the collar.
const BOLE: f32 = 0.69;

fn birch_branches(map: &mut Tex, tint: Vec3, seed: u32) {
    let width = map.size as usize;
    let h = map.height as usize;
    let mut r = Rng::new(seed as u64 ^ 0x7b29);
    let marks = [
        (0.21, r.range(0.25, 0.60), 0.052),
        (0.51, r.range(0.64, 0.90), 0.023),
        (1.41, r.range(0.27, 0.69), 0.045),
    ];
    // Continue the pigment through the guards after filtering. Otherwise
    // the common seam would carry the twig colour onto the trunk.
    for (level, pixels) in map.mips.iter_mut().enumerate() {
        let w = width >> level;
        if w < 16 {
            break;
        }
        let rows = (h >> level) * 30 / 156;
        for (y, row) in pixels.chunks_exact_mut(w * 4).take(rows).enumerate() {
            let v = (y as f32 + 0.5) / rows as f32;
            for (x, p) in row.chunks_exact_mut(4).enumerate() {
                let t = (x as f32 + 0.5) / (w / 2) as f32;
                let u = t.fract();
                let texture = p[1] as f32 / 255.;
                let ink = smoothstep(0.757, 0.886, u);
                if ink > 0. {
                    let chip = grain(t * 296., v * 52., 512, seed);
                    let torn = smoothstep(0.934, 0.958, u + 0.065 * chip + 0.04 * (0.62 - texture));
                    let c =
                        hex(0x503c39).lerp(hex(0x2b2724) * (1. + chip), torn) * tint * (0.61 + 0.56 * texture);
                    for j in 0..3 {
                        p[j] = lerp(p[j] as f32, to_srgb8(c[j]) as f32, ink) as u8
                    }
                } else {
                    for (center, at, size) in marks {
                        let a = (t - center) / size;
                        let b = (v - at) / (size * 0.74) + 0.21 * a;
                        let edge = a.abs() + b.abs() + 0.5 * (texture - 0.64);
                        let shade = 0.86 * (1. - smoothstep(0.48, 1.19, edge));
                        if shade > 0. {
                            for c in &mut p[..3] {
                                *c = (*c as f32 * (1. - shade)) as u8
                            }
                        }
                    }
                }
            }
        }
    }
}

// Divide the two upper strips by turn so a living socket has its own
// patch of bark. Beyond four pairs the thin top reuses the last lane.
// Allow two texels between neighbouring turns even at a 256 wide mip.
const GUARD: f32 = 0.05;
pub(super) fn birch_u(pairs: usize, pair: usize, u: f32) -> f32 {
    BOLE * (pair.min(3) as f32 + lerp(GUARD, 1. - GUARD, u)) / pairs.clamp(1, 4) as f32
}

// Closing the seam over a mark smears it into a flat rectangle. So the paper is closed first and wide, then come the
// marks, which run round the trunk by themselves. A turn is no whole number of pixels, so their two ends can still
// differ by a pixel of the tear. That takes just the pixels at the very edge.
pub(super) fn finish(sheet: &mut Sheet, pairs: usize, brows: Vec<Brow>, tint: Vec3) {
    close_turns(sheet, pairs);
    for brow in brows { brow.paint(&mut sheet.tex.albedo, tint) }
    close_map(&mut sheet.tex.albedo, pairs, |_| 1.5);
}

// Each turn uses just a slice of the paper. The two ends of that
// slice meet on the stem. Close them after mip filtering.
fn close_turns(sheet: &mut Sheet, pairs: usize) {
    let tex = &mut sheet.tex;
    for map in [&mut tex.albedo, &mut tex.normal, &mut tex.orm, &mut sheet.mask] { close_map(map, pairs, |turn| (0.10 * turn).clamp(3., 12.)) }
}
/// `reach` tells how many pixels on each side blend, for a turn of so many pixels.
fn close_map(map: &mut Tex, pairs: usize, reach: impl Fn(f32) -> f32) {
    for (level, pixels) in map.mips.iter_mut().enumerate() {
        let w = (map.size >> level) as usize;
        if w < 256 { break }
        let rows = (map.height >> level) as usize * COLUMN / ROWS_IN_MAP;
        for band in 1..=2 {
            for turn in 0..pairs.clamp(1, 4) {
                let end = |u| uv(true, band, birch_u(pairs, turn, u), 0.).x * w as f32;
                let (a, b) = (end(0.), end(1.));
                let span = reach(b - a);
                let pad = GUARD * (b - a) / (1. - 2. * GUARD);
                let left = 4 * a.floor() as usize;
                let right = 4 * b.floor() as usize;
                // Each turn owns its padding. Compute the fringe once
                // for every row, including the bilinear footprint.
                let mut fringe = Vec::new();
                for x in [a, b] {
                    let lo = (x - span).max((a - pad).round()) as usize;
                    let hi = (x + span).ceil().min((b + pad).round()) as usize;
                    for col in lo..hi {
                        let d = (col as f32 + 0.5 - x).abs();
                        fringe.push((4 * col, smoothstep(1., span, d)));
                    }
                }
                for row in pixels.chunks_exact_mut(w * 4).take(rows) {
                    for channel in 0..4 {
                        let join = 0.5 * (row[left + channel] as f32 + row[right + channel] as f32);
                        for &(offset, weight) in &fringe {
                            let pixel = &mut row[offset + channel];
                            *pixel = lerp(join, *pixel as f32, weight).round() as u8;
                        }
                    }
                }
            }
        }
    }
}

// The leader extension survives changes to the lateral shoot list.
pub(super) fn socket_key(seed: u32, root: usize) -> u32 {
    hash_u32(hash_u32(seed) ^ root as u32)
}

// A thin arm has a hanging lip below it. A thick one is a fork of the trunk, with dark bark in the crotch: a lip looked
// like a sharp, pointed collar there. An arm of `r` metres radius is this much of a fork. The trunk, the foot and the
// sleeve of the arm all ask here, so none of them changes alone.
fn fork_share(r: f32) -> f32 { smoothstep(0.04, 0.06, r) }

/// One mark at the start of an arm. `gone` runs from 0, whole, to 1, no longer there.
#[derive(Clone, Copy)]
pub(super) struct Part { pub key: u32, pub fork: bool, pub gone: f32 }

// A mark does not turn pale as it goes. It gets thinner from its edge, like a wound that closes.
pub(super) fn parts(seed: u32, root: usize, r: f32) -> Vec<Part> {
    let share = fork_share(r);
    let (key, tears) = fork_key(seed, root);
    let lip = (share < 1.).then(|| Part { key: socket_key(seed, root), fork: false, gone: share });
    let crotch = (share > 0. && tears).then_some(Part { key, fork: true, gone: 1. - share });
    lip.into_iter().chain(crotch).collect()
}
// The dice of a fork, and whether its skin tears. One in three stays whole.
fn fork_key(seed: u32, root: usize) -> (u32, bool) {
    let site = root as u32;
    let id = socket_key(seed, root);
    let intact = if (5..=26).contains(&site) && (site - 5) % 3 == 0 {
        let arm = (site - 5) / 3;
        arm % 3 == hash_u32(seed ^ (arm / 3) ^ 0x7127aa3) % 3
    } else {
        id % 3 == 0
    };
    ((id & !1) | intact as u32, !intact)
}
fn fork_tear(v: Vec2, pixel: Vec2, key: u32, gone: f32) -> (f32, f32) {
    // A pixel is some 15 mm wide and 6 mm high, so an arm gets only four to ten of them across. One point of a fine
    // tear for each made a flight of stairs. So take the mean around the pixel, twice as wide as it is, or the steps
    // still show from close by. The tear runs round the wood, as birch bark peels.
    let (mut ink, mut tone) = (0., 0.);
    for i in 0..24 {
        let v = v + pixel * (Vec2::new((i % 6) as f32 + 0.5, (i / 6) as f32 + 0.5) / Vec2::new(3., 2.) - 1.);
        let wing = v.x.abs();
        let rag = grain(v.x * 1.6, v.y * 2.2, 64, key);
        let tear = grain(v.x * 3., v.y * 11., 128, key ^ 13);
        let fine = grain(v.x * 6., v.y * 16., 128, key ^ 29);
        let d = v.y - 1.82 + 0.51 * wing + 0.72 * rag + 0.5 * tear;
        let low = 0.55 + 0.75 * (1. - smoothstep(0.5, 1.3, wing));
        let edge = if d > 0. { d / 0.55 } else { -d / low } + 0.12 * wing + 0.55 * tear + 0.35 * fine + 1.6 * gone;
        let w = (1. - smoothstep(0.8, 1.15, edge)) * (1. - smoothstep(2.1, 3.5, wing + 0.9 * tear));
        ink += w;
        tone += w * (1. + 0.9 * tear + 0.55 * rag);
    }
    (ink / 24., if ink > 0. { tone / ink } else { 1. })
}

// How brown the start of an arm is, `on` metres past the skin of the stem, `up` the height of its normal. The brown of
// a lip is below. The skin of a fork tears above the socket and closes sooner underneath.
fn sleeve(part: Part, radius: f32, up: f32, on: f32) -> f32 {
    let side = if part.fork { up } else { -up }.max(0.);
    let on = on / radius.max(1e-5);
    (0.45 + 0.14 + 1.08 * side - on - part.gone * (1.7 - on.min(0.))).clamp(0., 1.) * (0.27 + 1.65 * side).min(1.)
}

// Distances in arm radii, positive upwards. The paper catches under the
// collar and the two ends of the tear run out along the growing ring.
fn silver_tear(v: Vec2, key: u32, healed: bool, gone: f32) -> (f32, f32) {
    let rag = grain(v.x * 4., v.y * 3., 64, key);
    let tear = grain(v.x * 12., v.y * 7., 128, key ^ 13);
    let wing = v.x.abs();
    let slope = 0.21 + 0.17 * unit(hash_u32(key ^ 51));
    let lean = 0.19 * (unit(hash_u32(key ^ 173)) - 0.5);
    // A closing wound draws the centre up. Both wings stay behind.
    let bend = if healed { (0.36 + slope) * wing - 0.48 } else { 1.15 - slope * wing };
    let line = v.y + bend + lean * v.x + 0.59 * rag + 0.36 * tear;
    let edge = line.abs() + 0.145 * wing + 0.33 * tear + 1.1 * gone;
    let weight = (1. - smoothstep(0.47, 0.75, edge)) * (1. - smoothstep(2.1, 3.6, wing));
    (weight, (1. + 1.25 * tear + 0.55 * rag).max(0.18))
}

pub(super) struct Brow {
    center: Vec2,
    scale: Vec2,
    strip: usize,
    pairs: usize,
    part: Part,
}

pub(super) fn brow(
    skin: &MeshData,
    a: Vec3,
    b: Vec3,
    stem: f32,
    r: f32,
    pairs: usize,
    part: Part,
) -> Option<Brow> {
    let hit = collar(skin, skin.idx.len(), &[(a, 0.), (b, 0.)], true, None)?;
    if hit.band == 0 {
        return None;
    }
    let lane = BOLE / pairs.clamp(1, 4) as f32;
    let i = (hit.u / lane).floor() as usize;
    if pairs > 4 && i >= 3 {
        return None;
    }
    Some(Brow {
        center: Vec2::new((hit.u / lane - i as f32 - GUARD) / (1. - 2. * GUARD), hit.t),
        scale: mark_size(stem, r, part),
        strip: 2 * i + hit.band - 1,
        pairs,
        part,
    })
}
fn mark_size(stem: f32, r: f32, part: Part) -> Vec2 {
    let size = r * (0.96 + 0.32 * unit(hash_u32(part.key ^ 342)));
    // The dark core reaches roughly 2.5 radii each way.
    // At a front-facing joint, sin(0.80) spans 71% of the stem.
    if part.fork { Vec2::splat(size) / Vec2::new(std::f32::consts::TAU * stem, 1.15) } else { Vec2::new((size * 1.45 / stem).min(0.32) / std::f32::consts::TAU, size / 1.15) }
}

impl Brow {
    // A tear wraps round the trunk and continues into the next strip
    // if the joint was close to its edge. Leave the repeating tip clean.
    pub(super) fn paint(self, map: &mut Tex, tint: Vec3) {
        let end = if self.pairs > 4 { 6 } else { 2 * self.pairs };
        for strip in self.strip.saturating_sub(1)..end.min(self.strip + 2) {
            let at = |t| uv(true, 1 + strip % 2, birch_u(self.pairs, strip / 2, t), t);
            let span = at(1.) - at(0.);
            let center =
                at(0.) + span * (self.center + Vec2::Y * (self.strip as f32 - strip as f32));
            let mut size = Vec2::new(map.size as f32, map.height as f32);
            for pixels in &mut map.mips {
                let r = self.scale * span * size;
                if r.x.min(-r.y) < 0.48 {
                    break;
                }
                let c = center * size;
                let period = span.x * size.x;
                let (above, below) = if self.part.fork { (3.8, 1.6) } else { (2.2, 3.1) };
                let y0 = (at(1.).y * size.y - 0.5).max(c.y + above * r.y) as usize;
                let y1 = (at(0.).y * size.y + 0.5).min(c.y - below * r.y).ceil() as usize;
                for y in y0..y1 {
                    // The padding too, so that the filter finds the mark there.
                    let pad = GUARD * period / (1. - 2. * GUARD);
                    for x in (at(0.).x * size.x - pad).round() as usize..(at(1.).x * size.x + pad).round() as usize {
                        let mut dx = x as f32 + 0.5 - c.x;
                        dx -= period * (dx / period).round();
                        let v = Vec2::new(dx, y as f32 + 0.5 - c.y) / r;
                        if v.x.abs() > 3.65 {
                            continue;
                        }
                        let (weight, tone) = if self.part.fork { fork_tear(v, r.recip().abs(), self.part.key, self.part.gone) } else { silver_tear(v, self.part.key, false, self.part.gone) };
                        if weight > 0. {
                            let ink = hex(0x2b2724) * tint * tone;
                            let idx = 4 * (y as usize * size.x as usize + x as usize);
                            for j in 0..3 {
                                pixels[idx + j] =
                                    lerp(pixels[idx + j] as f32, to_srgb8(ink[j]) as f32, weight)
                                        as u8;
                            }
                        }
                    }
                }
                size = (size * 0.5).floor();
            }
        }
    }
}

#[test]
fn oak_shoulders_carry_the_deep_banks_into_the_flare() {
    let foot = Foot::grow(crate::skin::TreeKind::Oak, 0.6, 0.56, &[], 1);
    let lengths = foot.bark_lengths();
    let n = (foot.bark_end(true) * 34.) as usize;
    let stretch: Vec<_> = (0..n).map(|i| ring_stretch(&foot, &lengths, i)).collect();
    let mut cuts = vec![vec![]; n + 1];
    for id in 0..48 {
        let b = Break {
            id,
            u: id as f32 / 48.,
            row: n,
            depth: 20.,
            width: 30.,
            seam: 2.4,
            born: 21,
            ..Default::default()
        };
        cuts[n].push((b,b));
    }
    root_splits(&mut cuts, &mut vec![vec![]; n], &stretch, 120, 3520., 1);
    let mut ends = vec![];
    for id in 0..48 {
        let mut prev = 20.;
        let mut end = None;
        for j in 1..=55 {
            let a = cuts[n-j].iter().find(|p| p.0.id == id).unwrap().0;
            if j <= 4 {
                assert!(a.depth > 18. && a.width > 27., "row {j}, cut {id}: {} by {}", a.width, a.depth);
            }
            if end.is_none() && a.depth < 14. { end = Some(j) }
            assert!(prev - a.depth < 4., "abrupt end at row {j}, cut {id}");
            prev = a.depth;
        }
        if let Some(j) = end { ends.push(j) }
    }
    ends.sort();
    assert!(ends.len() > 24);
    let spread = ends[ends.len()*3/4] - ends[ends.len()/4];
    println!("middle half of inherited bank lengths spans {spread} cm");
    assert!(spread >= 6);
}

#[test]
fn oak_cross_tears_continue_below_the_shoulder() {
    // Give both sides of the boundary the same old banks. Count each
    // tear at its origin, not the margins it covers while filtering.
    for (base, age) in [(0.16, 0.36), (0.56, 1.), (0.68, 1.)] {
        let foot = Foot::grow(crate::skin::TreeKind::Oak, 0.6, base, &[], 1);
        let lengths = foot.bark_lengths();
        let n = (foot.bark_end(true) * 34.) as usize;
        let stretch: Vec<_> = (0..n).map(|i| ring_stretch(&foot, &lengths, i)).collect();
        let growth = GrowthProfile::new(true, age, &[1200.], &|_, _| base * 2000.);
        let year = growth.years;
        let mut trunk = Trunk::new(true, 1, &foot, growth);
        let count = (trunk.girth / 55.) as u32;
        for id in 0..count {
            for row in 0..n+25 {
                trunk.cuts.push(Break {
                    id, row, u: id as f32 / count as f32,
                    width: 17., depth: 11., born: 1, ..Default::default()
                });
            }
        }
        let (cuts, cross) = trunk.fractures(year, Some((&stretch, 1)));
        let tears = |from: usize| (from..from+16).map(|y| {
            cross[y].iter().filter(|t| t.2 == y as f32 && t.4 > 0.).count()
        }).sum::<usize>();
        let mean = |y: usize| cuts[y].iter().filter(|p| p.0.id < count)
            .map(|p| p.0.width).sum::<f32>() / count as f32;
        let (upper, lower) = (tears(n), tears(n - 16));
        println!("radius {base}: cross tears {upper} to {lower}, width {} to {}", mean(n), mean(n-1));
        assert!(upper > 0 && lower * 4 >= upper);
        assert!(mean(n-1) >= 0.95 * mean(n));
    }
}

#[test]
fn silver_lip_below_the_socket_on_both_strips() {
    for strip in [0, 1] {
        let mut map = Tex::new(1024, 1024, TexKind::Color, vec![255; 4 * 1024 * 1024]);
        let y = uv(true, 1 + strip, birch_u(1, 0, 0.5), 0.5).y;
        Brow {
            center: Vec2::splat(0.5),
            scale: Vec2::new(0.04, 0.05),
            strip,
            pairs: 1,
            part: Part { key: 17, fork: false, gone: 0. },
        }.paint(&mut map, Vec3::ONE);
        let mut ink = [0usize; 2];
        for (i, px) in map.mips[0].chunks_exact(4).enumerate() {
            ink[((i / 1024) as f32 + 0.5 > y * 1024.) as usize] += (255 - px[0]) as usize;
        }
        assert!(ink[1] > 4 * ink[0], "above, below {ink:?}");
    }
}

#[test]
fn birch_socket_chevron_drops_on_both_sides() {
    for key in [1, 2, 3, 23] {
        let peak = |x| {
            let mut sum = Vec2::ZERO;
            for row in -80..=80 {
                let y = row as f32 / 20.;
                let weight = silver_tear(Vec2::new(x, y), key, true, 0.).0;
                sum += Vec2::new(y, 1.) * weight;
            }
            sum.x / sum.y
        };
        for side in [-2., 2.] {
            assert!(peak(side) < peak(0.) - 0.6, "key {key}, side {side}");
        }
    }
}

#[test]
fn birch_socket_trunk_closes_at_the_mesh_seam() {
    let tree = generate_tree(&TreeParams {
        leaves: 0.,
        ..TreeParams::fit(crate::skin::TreeKind::Birch, 12., 23)
    });
    let m = &tree.lods[0].wood;
    // Find the split seam vertices of the actual leader above the foot.
    let mut seam = None;
    for i in 0..m.pos.len().min(1600) {
        if !(2.6..3.9).contains(&m.pos[i].y) { continue }
        for j in i+1..(i+48).min(m.pos.len()) {
            if m.pos[i].distance(m.pos[j]) < 0.0001 && (m.uv[i].y-m.uv[j].y).abs() < 1e-5
                && (m.uv[i].x-m.uv[j].x).abs() > 0.06 {
                seam = Some((m.uv[i].x,m.uv[j].x));
                break;
            }
        }
        if seam.is_some() { break }
    }
    let (a,b) = seam.expect("leader seam");
    for (name,t) in [("colour",&tree.bark.tex.albedo),("normal",&tree.bark.tex.normal),("orm",&tree.bark.tex.orm)] {
        for level in 0..=2 {
            let w = (t.size >> level) as usize;
            let h = (t.height >> level) as usize;
            let mut worst = 0.;
            for y in 0..h*30/156 {
                for c in 0..3 {
                    let sample = |u: f32| {
                        let x = u * w as f32 - 0.5;
                        let i = 4*(y*w+x.floor() as usize)+c;
                        lerp(t.mips[level][i] as f32, t.mips[level][i+4] as f32, x.fract())
                    };
                    worst = f32::max(worst,(sample(a)-sample(b)).abs());
                }
            }
            println!("{name} mip {level}: max seam step {worst}");
            assert!(worst <= 2., "{name} mip {level}, {a} to {b}, worst {worst}");
        }
    }
}

#[test]
fn a_thick_birch_fork_has_no_brown_sleeve() {
    let brown = |r: f32, up, on| parts(7, 9, r).iter().map(|&p| sleeve(p, r, up, on)).fold(0., f32::max);
    for step in 0..40 {
        for up in [-1., -0.5] { assert!(brown(0.10, up, 0.02 + 0.01 * step as f32) < 0.15, "{up} {step}") }
    }
    // A thin arm keeps its lip below, and it ends within three radii.
    assert!(brown(0.02, -1., 0.) > 0.9);
    assert_eq!(brown(0.02, -1., 0.06), 0.);
}

#[test]
fn an_arm_grows_into_a_fork_without_a_jump() {
    for root in [5, 6, 7, 8, 9] {
        let look = |mm: f32| {
            let r = mm / 1000.;
            let mut map = Tex::new(1024, 1024, TexKind::Color, vec![255; 4 * 1024 * 1024]);
            let parts = parts(4807, root, r);
            for &part in &parts {
                Brow { center: Vec2::splat(0.5), scale: mark_size(0.19, r, part), strip: 0, pairs: 1, part }.paint(&mut map, Vec3::ONE);
            }
            let mut brown = vec![];
            for up in [-1f32, -0.5, 0., 0.5, 1.] { for on in 0..12 {
                brown.push(parts.iter().map(|&p| sleeve(p, r, up, r * (on as f32 * 0.25 - 0.5))).fold(0., f32::max));
            } }
            (map.mips.swap_remove(0), brown)
        };
        let ink = |a: &[u8]| a.chunks_exact(4).map(|p| 255. - p[0] as f32).sum::<f32>();
        let (mut before, mut most, mut sleeves) = (look(35.), 0f32, 0f32);
        let whole = ink(&before.0).max(ink(&look(65.).0));
        for i in 1..=60 {
            let now = look(35. + 0.5 * i as f32);
            let step = before.0.chunks_exact(4).zip(now.0.chunks_exact(4)).map(|(a, b)| (a[0] as f32 - b[0] as f32).abs()).sum::<f32>() / whole;
            most = most.max(step);
            sleeves = before.1.iter().zip(&now.1).map(|(a, b): (&f32, &f32)| (a - b).abs()).fold(sleeves, f32::max);
            before = now;
        }
        println!("root {root}: half a millimetre changes at most {most:.3} of the mark and {sleeves:.3} of the sleeve");
        assert!(most < 0.20 && sleeves < 0.15, "root {root}: {most} {sleeves}");
    }
}

/// How dark the trunk is above and below the exit of an arm, 0 to 1. None where the exit is in the foot.
#[cfg(test)]
pub(super) fn exit_ink(skin: &MeshData, a: Vec3, b: Vec3, stem: f32, r: f32, pairs: usize, map: &Tex) -> Option<[f32; 2]> {
    let plain = Part { key: 0, fork: true, gone: 0. };
    let brow = brow(skin, a, b, stem, r, pairs, plain)?;
    let at = |t| uv(true, 1 + brow.strip % 2, birch_u(pairs, brow.strip / 2, t), t);
    let size = Vec2::new(map.size as f32, map.height as f32);
    let span = at(1.) - at(0.);
    let c = (at(0.) + span * brow.center) * size;
    let px = Vec2::new(r / (std::f32::consts::TAU * stem), r / 1.15) * span * size;
    let (from, turn) = (at(0.).x * size.x, span.x * size.x);
    let mut dark = [0., 0.];
    for (i, sum) in dark.iter_mut().enumerate() {
        let mut n = 0.;
        for y in 0..12 { for x in 0..9 {
            let up = (0.9 + 0.13 * y as f32) * if i == 0 { 1. } else { -1. };
            let y = c.y + up * px.y;
            // Only as far as this strip goes.
            if y >= at(0.).y * size.y || y < at(1.).y * size.y { continue }
            let x = from + (c.x + (x as f32 / 4. - 1.) * px.x - from).rem_euclid(turn);
            n += 1.;
            if map.mips[0][4 * (y as usize * map.size as usize + x as usize)] < 110 { *sum += 1. }
        } }
        if n < 60. { return None }
        *sum /= n;
    }
    Some(dark)
}

#[test]
fn a_birch_fork_is_dark_in_the_crotch_and_has_no_lip_below() {
    let mut map = Tex::new(1024, 1024, TexKind::Color, vec![255; 4 * 1024 * 1024]);
    let y = uv(true, 1, birch_u(1, 0, 0.5), 0.5).y;
    Brow { center: Vec2::splat(0.5), scale: Vec2::new(0.04, 0.05), strip: 0, pairs: 1, part: Part { key: 17, fork: true, gone: 0. } }.paint(&mut map, Vec3::ONE);
    let mut ink = [0usize; 2];
    for (i, px) in map.mips[0].chunks_exact(4).enumerate() {
        ink[((i / 1024) as f32 + 0.5 > y * 1024.) as usize] += (255 - px[0]) as usize;
    }
    assert!(ink[0] > 4 * ink[1], "above, below {ink:?}");
}

#[test]
fn a_mark_on_the_seam_looks_like_one_beside_it() {
    let blank = || {
        let mut s = crate::skin::generate_sheet(&SheetParams { texture_size: 1024, ..Default::default() });
        s.tex.albedo = Tex::new(1024, 1024, TexKind::Color, vec![255; 4 * 1024 * 1024]);
        s
    };
    // How much neighbouring pixels differ in the 12 columns round the middle of the mark. A flat bar has nothing there.
    let rough = |fork, x: f32, late: bool| {
        let brow = Brow { center: Vec2::new(x, 0.5), scale: Vec2::new(0.11, 0.05), strip: 0, pairs: 4, part: Part { key: 17, fork, gone: 0. } };
        let mut s = blank();
        if late { finish(&mut s, 4, vec![brow], Vec3::ONE) } else { brow.paint(&mut s.tex.albedo, Vec3::ONE); close_turns(&mut s, 4) }
        let end = |u| uv(true, 1, birch_u(4, 0, u), 0.).x * 1024.;
        let (a, b) = (end(0.), end(1.));
        let mut sum = 0.;
        for row in s.tex.albedo.mips[0].chunks_exact(4 * 1024) {
            for c in a.ceil() as usize..b.floor() as usize - 1 {
                let d = (c as f32 + 1. - a) / (b - a) - x;
                if (d - d.round()).abs() * (b - a) < 6. { sum += (row[4 * c] as f32 - row[4 * c + 4] as f32).abs() }
            }
        }
        sum
    };
    for fork in [false, true] {
        let beside = rough(fork, 0.5, true);
        let (now, smeared) = (rough(fork, 1., true) / beside, rough(fork, 1., false) / beside);
        println!("fork {fork}: a mark on the seam keeps {now:.2} of its grain, closed after it {smeared:.2}");
        // A mark closed after it is painted must be clearly worse, or this test proves nothing. Measured on 1 January 2027:
        // a thin arm 0.98 and 0.53, a thick fork 0.97 and 0.75.
        assert!(now > 0.8 && smeared < now - 0.15, "fork {fork}: {now} {smeared}");
    }
}

#[test]
fn pine_plates_relieve_the_strip_until_the_next_open_bank() {
    let foot = Foot::grow(crate::skin::TreeKind::Pine, 0.6, 0.3, &[], 1);
    let growth = GrowthProfile::new(false, 1., &[1200.], &|_, _| 600.);
    let mut tree = Trunk::new(false, 1, &foot, growth);
    // An isolated 10 cm strip. Only thickness and the length of its
    // banks should decide whether the plate can close.
    for row in 0..90 {
        for (id, u) in [(1, 0.25), (2, 0.25 + 100. / tree.girth)] {
            tree.cuts.push(Break {
                id,
                row,
                u,
                width: 10.,
                depth: 8.,
                tip: 1.,
                ..Default::default()
            });
        }
    }
    tree.close_plates(42);
    assert!(tree.ends.is_empty());
    tree.close_plates(114);
    let count = tree.ends.len();
    assert!(count >= 3);
    let first = tree.ends[0].0.2 as usize;
    let stop = tree.ends[1].0.2 as usize;
    let x = ((0.25 + 50. / tree.girth) * N as f32) as i32;
    assert!(stop > first + 10);
    assert_eq!(tree.closed[index(x, (first + stop) / 2)], 114);
    tree.close_plates(120);
    assert!(
        tree.ends[count..]
            .iter()
            .all(|(tear, _)| tear.2 as usize >= stop)
    );
}
