//! Live beech and silver birch. All distances in the surface field are mm.
use super::{Foot, ROWS_IN_MAP, Skin, foot_height};
use crate::util::{Rng, hash3, hex, lerp, smoothstep, unit};
use glam::Vec2;
use rayon::prelude::*;
use std::f32::consts::TAU;

// Invert the study's saturating growth curves. This is a maturity proxy,
// not a measured age. Clamp both effort and the range of the simulation.
pub(in crate::tree) fn age(birch: bool, diameter: f32) -> u32 {
    let gain = if birch { 1480. } else { 2410. };
    let fraction = ((diameter * 1000. * std::f32::consts::PI - 80.) / gain).clamp(0., 0.8);
    (-74. * (1. - fraction).ln()).round().clamp(1., 120.) as u32
}

// The first strip can run past the root shoulders on a slim tree.
// Continue the measured path at unit slope up to that shared border.
pub(in crate::tree) fn paper_lengths(foot: &Foot) -> [f32; 65] {
    let path = foot.bark_lengths();
    let top = foot.bark_end(true);
    let border = foot.bark_end(false);
    std::array::from_fn(|i| {
        let y = i as f32 * border / 64.;
        if y >= top {
            return path[64] + (y - top);
        }
        let t = y * 64. / top;
        let j = (t as usize).min(63);
        lerp(path[j], path[j + 1], t - j as f32)
    })
}
fn elevation(foot: &Foot, path: &[f32; 65], mm: f32) -> f32 {
    let border = foot.bark_end(false) * 1000.;
    let s = mm * path[64] / border.min(9000.);
    let i = path.partition_point(|&a| a <= s).clamp(1, 64);
    let fraction = (s - path[i - 1]) / (path[i] - path[i - 1]);
    (i as f32 - 1. + fraction) * (border / 64.)
}

pub(in crate::tree) struct Scar {
    at: Site,
    radius: f32,
    id: u32,
    drop: Option<u32>,
}
impl Scar {
    pub(in crate::tree) fn live(uv: Vec2, radius: f32, id: u32, border: f32) -> Option<Self> {
        let mut s = Self::at(uv, radius.min(0.095), id, u32::MAX, border)?;
        s.drop = None;
        Some(s)
    }
    pub(in crate::tree) fn at(
        uv: Vec2,
        radius: f32,
        id: u32,
        year: u32,
        border: f32,
    ) -> Option<Self> {
        let y = 400. * border * foot_height(true, (1. - uv.y) * ROWS_IN_MAP as f32 - 1.);
        let radius = radius * 1000.;
        // A scar in a repeating band would also appear on branches.
        if y <= 3.4 * radius || y + 3.4 * radius >= 1000. * border {
            return None;
        }
        let drop = ((y / 480.).ceil() as u32 + 3 + (radius * 0.55) as u32).max(6);
        (drop < year).then_some(Self {
            at: Site {
                u: uv.x.rem_euclid(1.),
                y,
            },
            radius,
            id,
            drop: Some(drop),
        })
    }
}
fn wrap(u: f32) -> f32 {
    (u + 0.5).rem_euclid(1.) - 0.5
}
fn noise(u: f32, y: f32, count: i32, key: u32) -> f32 {
    let x = u * count as f32;
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let g = |a: i32, b| unit(hash3(a.rem_euclid(count), b, 0, key)) - 0.5;
    let t = smoothstep(0., 1., x - i as f32);
    lerp(
        lerp(g(i, j), g(i + 1, j), t),
        lerp(g(i, j + 1), g(i + 1, j + 1), t),
        smoothstep(0., 1., y - j as f32),
    )
}
#[derive(Clone, Copy)]
struct Site {
    u: f32,
    y: f32,
}
enum Mark {
    Pore {
        half: f32,
        thick: f32,
    },
    Sheet {
        length: f32,
        width: f32,
        life: u32,
    },
    Collar {
        radius: f32,
        drop: Option<u32>,
    },
    Split {
        down: f32,
        up: f32,
        open: f32,
        drift: f32,
    },
}
struct Event {
    at: Site,
    born: u32,
    id: u32,
    mark: Mark,
}
pub(super) struct Stem<'a> {
    birch: bool,
    seed: u32,
    year: u32,
    maturity: u32,
    rng: Rng,
    foot: &'a Foot,
    events: Vec<Event>,
    path: [f32; 65],
}
impl<'a> Stem<'a> {
    fn new(
        birch: bool,
        seed: u32,
        foot: &'a Foot,
        scars: &[Scar],
        maturity: u32,
        path: [f32; 65],
    ) -> Self {
        let events = scars
            .iter()
            .map(|s| Event {
                at: s.at,
                born: (s.at.y / 480.).ceil() as u32,
                id: crate::util::hash_u32(s.id ^ seed),
                mark: Mark::Collar {
                    // A rolled lip expands with the cambium after the shoot is gone.
                    radius: if !birch && s.drop.is_some() {
                        let grown = smoothstep(24., 110., maturity as f32);
                        (13. + s.radius
                            * (1.35 + 5.75 * grown)
                            * (0.76 + 0.69 * unit(crate::util::hash_u32(s.id ^ seed ^ 163))))
                        .min(96.)
                        .min(0.08 * surface_girth(foot))
                    } else {
                        s.radius
                    },
                    drop: s.drop,
                },
            })
            .collect();
        let mut stem = Self {
            birch,
            seed,
            year: 0,
            maturity,
            rng: Rng::new(seed as u64 ^ 0x571a),
            foot,
            events,
            path,
        };
        while stem.year < maturity {
            stem.grow()
        }
        stem
    }
    fn girth(&self, year: u32) -> f32 {
        // Fit the growth curve to the actual final circumference.
        let gain = |y: u32| 1. - (-(y as f32) / 74.).exp();
        80. + (surface_girth(self.foot) - 80.) * gain(year) / gain(self.maturity)
    }
    fn grow(&mut self) {
        self.year += 1;
        let year = self.year;
        let girth = self.girth(year);
        let delta = girth - self.girth(year - 1);
        let rng = &mut self.rng;
        // New lenticels occupy new circumference. Old ones keep their
        // positions and stretch to varying degrees with the surrounding skin.
        for _ in 0..(delta * if self.birch { 0.88 } else { 0.33 }).round() as usize {
            let at = Site {
                u: rng.f(),
                y: rng.range(10., 4700.),
            };
            if at.y > year as f32 * 480. {
                continue;
            }
            self.events.push(Event {
                at,
                born: year,
                id: rng.u32(),
                mark: Mark::Pore {
                    half: rng.range(2., 13.),
                    thick: rng.range(0.55, 2.1),
                },
            });
        }
        if !self.birch || year < 9 {
            return;
        }
        let peel =
            smoothstep(9., 35., year as f32) * (1. - 0.87 * smoothstep(50., 92., year as f32));
        for _ in 0..(peel * girth / 72.) as usize {
            let at = Site {
                u: rng.f(),
                y: rng.range(0., 4700.),
            };
            self.events.push(Event {
                at,
                born: year,
                id: rng.u32(),
                mark: Mark::Sheet {
                    length: rng.range(32., 170.),
                    width: rng.range(6., 33.),
                    life: 2 + rng.int(5) as u32,
                },
            });
        }
        // Propagate existing splits first. The two tips advance at different
        // rates and stop where another split has relieved the pull.
        let mut occupied = vec![];
        for e in &self.events {
            if let Mark::Split { up, down, open, .. } = e.mark {
                occupied.push((e.at, e.id, up, down, open))
            }
        }
        let free = |u: f32, y: f32, id: u32| {
            occupied.iter().all(|&(p, k, up, down, open)| {
                k == id
                    || y > p.y + up + 24.
                    || y < p.y - down - 24.
                    || wrap(u - p.u).abs() * girth > 24. + open
            })
        };
        for e in &mut self.events {
            if let Mark::Split {
                up,
                down,
                open,
                drift,
            } = &mut e.mark
            {
                let gain = delta * 0.098;
                *open = (*open + gain).min(57.);
                for (tip, sign) in [(up, 1.), (down, -1.)] {
                    let y = e.at.y + sign * *tip;
                    if *tip < 275. && free(e.at.u + sign * *drift * *tip / girth, y, e.id) {
                        *tip += gain * rng.range(2., 11.);
                    }
                }
            }
        }
        if year < 55 || girth < 825. {
            return;
        }
        for _ in 0..12 {
            let at = Site {
                u: rng.f(),
                y: 1750. * rng.f().powf(1.48),
            };
            let load = if self.foot.roots.is_empty() {
                0.
            } else {
                let (_, radius) = self.foot.at(
                    at.u,
                    elevation(self.foot, &self.path, at.y) / (1000. * self.foot.base),
                );
                (radius - 1.).clamp(0., 1.)
            };
            let resistance = 0.21 + at.y / 2760. + 0.38 * noise(at.u, at.y / 440., 6, self.seed);
            let tension = (girth - 450.) / 980. + 0.24 * load;
            if tension > resistance && free(at.u, at.y, 0) && rng.chance(0.36) {
                self.events.push(Event {
                    at,
                    born: year,
                    id: rng.u32(),
                    mark: Mark::Split {
                        down: rng.range(9., 37.),
                        up: rng.range(13., 49.),
                        open: 0.9,
                        drift: rng.range(-0.16, 0.16),
                    },
                });
                break;
            }
        }
    }
}

impl Stem<'_> {
    pub(super) fn surface(
        &self,
        w: usize,
        samples: &[f32],
        steps: &[f32],
        below: bool,
    ) -> Vec<Skin> {
        let girth = surface_girth(self.foot);
        let dx = girth / w as f32;
        let old = if self.birch {
            smoothstep(55., 95., self.year as f32) * smoothstep(825., 1120., girth)
        } else {
            0.
        };
        // Old lenticels can tear open along the grain of the paper.
        let torn = |e: &Event| {
            old * smoothstep(0.72, 0.93, unit(e.id))
                * smoothstep(8., 43., (self.year - e.born) as f32)
        };
        let mut field = vec![Skin::default(); w * samples.len()];
        let mut rows = vec![vec![]; samples.len()];
        for e in &self.events {
            if e.born > self.year
                || (!below && matches!(e.mark, Mark::Collar { .. } | Mark::Split { .. }))
            {
                continue;
            }
            let age = self.year - e.born;
            let stretch = (self.girth(self.year) / self.girth(e.born)).powf(0.62);
            let (rx, ry) = match e.mark {
                Mark::Collar { radius, .. } => (radius * 4.8, radius * 3.4),
                Mark::Pore { half, .. } => (
                    (half * stretch).min(76.) + 5. + 44. * torn(e),
                    13. + 15. * torn(e),
                ),
                Mark::Sheet {
                    length,
                    width,
                    life,
                } if age <= life => (length / 2. + 6., width + 16.),
                Mark::Split { up, down, open, .. } => (open * 3. + 110., up.max(down) + 8.),
                _ => continue,
            };
            for (row, &sample) in rows.iter_mut().zip(samples) {
                if (sample * 10. - e.at.y).abs() <= ry {
                    row.push((e, stretch, rx))
                }
            }
        }
        field.par_chunks_mut(w).enumerate().for_each(|(j, row)| {
            let y = samples[j] * 10.;
            let height = elevation(self.foot, &self.path, y);
            let mut radius = vec![1.; w];
            if below
                && !self.foot.roots.is_empty()
                && height < self.foot.top * self.foot.base * 1000.
            {
                self.foot
                    .radii(height / (1000. * self.foot.base), &mut radius);
            }
            let mut cracks = vec![0f32; w];
            let mut weathered = vec![0f32; w];
            let mut grain = vec![0f32; w];
            let mut bend = vec![0f32; w];
            // Follow one continuous wrinkle through the compressed skin.
            // Lift over a healed eye, gather below a living limb.
            let mut lift = vec![0f32; w];
            let mut pressure = vec![0f32; w];
            if !self.birch {
                for &(e, _, _) in &rows[j] {
                    let Mark::Collar { radius: r, drop } = e.mark else {
                        continue;
                    };
                    let sign = if drop.is_some() { 1. } else { -1. };
                    let b = sign * (y - e.at.y) / r;
                    for x in 0..w {
                        let a = wrap((x as f32 + 0.5) / w as f32 - e.at.u) * girth / r;
                        let spread = (-0.39 * a * a).exp();
                        let influence = spread * (1. - smoothstep(0., 2.7, (b - 0.65).abs()));
                        lift[x] += sign * r * 1.06 * influence;
                        pressure[x] =
                            pressure[x].max(spread * (1. - smoothstep(0., 1.95, (b - 1.21).abs())));
                    }
                }
            }
            for (x, p) in row.iter_mut().enumerate() {
                let u = (x as f32 + 0.5) / w as f32;
                // Drift the pigment with the skin. Two independent, periodic
                // offsets keep the axes of the colour field from showing.
                let wobble = noise(u, y / 164., 12, self.seed ^ 762);
                let drift = noise(u, y / 105., 17, self.seed ^ 43);
                let v = u + 0.045 * wobble + 0.009 * drift;
                let h = y + 98. * drift + 29. * wobble;
                let broad = 0.68 * noise(v, h / 305., 8, self.seed)
                    + 0.42 * noise(v + 0.00015 * h, h / 183., 13, 707);
                let fine = noise(u, y / 5.3, 325, self.seed ^ 123);
                let mottled = 0.58 * noise(v + 0.007 * broad, h / 68., 27, 473)
                    + 0.42 * noise(v - h * 0.00035, h / 34., 47, 198);
                grain[x] = fine;
                // Heights and forks come from the actual root outline, in
                // arc-length U. Compression peaks on a shoulder's flanks.
                let step = (w / 100).max(1);
                let flank = (radius[(x + w - step) % w] - radius[(x + step) % w]).abs();
                let gathering = smoothstep(0.02, if self.birch { 0.44 } else { 0.19 }, flank);
                let warp = 21. * broad + 6. * mottled + 14. * gathering;
                bend[x] = warp;
                let crease = noise(u, (y + warp) / 9., 19, 521);
                let local_age = self.year as f32 - y / 480.;
                if self.birch {
                    if below && old > 0. {
                        // At the foot the banks meet. Their upper margins
                        // follow different vertical strips of old cork.
                        let front = old
                            * (563.
                                + 650. * noise(u, y / 384., 9, self.seed ^ 503)
                                + 309. * noise(u, y / 121., 39, 167)
                                + 110. * mottled
                                + 34. * fine
                                + 127. * (radius[x] - 1.).clamp(0., 1.));
                        weathered[x] = old * (1. - smoothstep(-dx, dx, height - front));
                    }
                    let white = smoothstep(5., 16., local_age + 3. * broad);
                    p.colour = hex(0x765039).lerp(hex(0xd6d2c5), white);
                    p.rough = 0.64 + 0.13 * mottled;
                    p.z = 0.18 * crease + 0.13 * fine;
                } else {
                    let grown = smoothstep(12., 100., local_age);
                    let film = smoothstep(-0.03, 0.31, broad + 0.56 * mottled + 0.09 * fine);
                    let silver = hex(0x92918d).lerp(hex(0x73795e), film * (0.32 + 0.36 * grown));
                    let spot = noise(v + fine * 0.001, y / 22., (girth / 24.) as i32, 812);
                    let lichen = smoothstep(0.38, 0.59, spot + 0.57 * mottled + 0.14 * fine);
                    p.colour = hex(0x776654)
                        .lerp(silver, smoothstep(3., 18., local_age))
                        .lerp(hex(0xa1ad9f), lichen * 0.35 * grown);
                    p.rough = 0.77 + 0.1 * mottled + 0.07 * lichen;
                    let force = (pressure[x] + 0.62 * gathering).min(1.);
                    let h = y + 0.56 * warp + 24. * noise(u, y / 221., 9, self.seed ^ 91) - lift[x];
                    let fold = noise(u, h / 31., 12, 39);
                    let fine_fold = noise(u, h / 5.1, 10, 511);
                    let seam = smoothstep(0.04, 0.43, fine_fold + 0.12 * fold + 0.06 * fine)
                        * (3.3 / steps[j]).min(1.);
                    let wrinkle = seam * (0.14 + 0.36 * grown + 1.48 * force);
                    p.z = fold * (0.52 + 6.9 * force) + crease * 0.31 + 0.19 * fine - wrinkle;
                    p.colour *= (1. + 0.39 * broad + 0.24 * mottled) * (1. - 0.32 * wrinkle);
                }
                p.colour *= 1. + 0.24 * broad + 0.15 * mottled + 0.086 * fine + 0.07 * crease;
            }
            for &(e, stretch, rx) in &rows[j] {
                let age = (self.year - e.born) as f32;
                let dy = y - e.at.y;
                let centre = e.at.u * w as f32 - 0.5;
                let r = ((rx / dx).ceil() as i32).min(w as i32 / 2 - 1);
                for i in centre.round() as i32 - r..=centre.round() as i32 + r {
                    let x = i.rem_euclid(w as i32) as usize;
                    let d = (i as f32 - centre) * dx;
                    let p = &mut row[x];
                    let rag = noise(d / 210., dy / 11., 23, e.id);
                    match e.mark {
                        Mark::Pore { half, thick } => {
                            let rip = torn(e);
                            let t = d
                                / ((half * stretch).min(76.)
                                    + (12. + 32. * unit(crate::util::hash_u32(e.id))) * rip);
                            if t.abs() >= 1. {
                                continue;
                            }
                            let width = thick
                                * (1. - t * t).sqrt()
                                * if self.birch { 1.6 + rag } else { 1. };
                            let off = dy - 0.055 * t * half - 1.6 * rag - 0.07 * bend[x];
                            if rip > 0. {
                                let edge = (off
                                    + rip
                                        * (t.abs()
                                            * 19.
                                            * unit(crate::util::hash_u32(e.id ^ 471))
                                            - 3.
                                            + t * (5. * unit(e.id) - 3.))
                                    + rag * 8.)
                                    .abs()
                                    + grain[x] * 4.;
                                let strip = rip
                                    * (1.
                                        - smoothstep(
                                            -dx,
                                            dx,
                                            edge - (1. - t * t)
                                                * (width
                                                    + (2.
                                                        + 10.
                                                            * unit(crate::util::hash_u32(
                                                                e.id ^ 17,
                                                            )))
                                                        * rip),
                                        ));
                                p.colour = p.colour.lerp(hex(0x39342f), strip);
                                p.z -= strip * (1.6 + rag);
                            }
                            let gap = (width / steps[j]).min(1.)
                                * (1. - smoothstep(0., width + steps[j] * 0.5, off.abs()))
                                * (1. - t.abs().powi(6));
                            let lip = 1. - smoothstep(0., 1.8, (off.abs() - width - 0.6).abs());
                            let dark = if self.birch { 0.91 } else { 0.53 };
                            let intact = smoothstep(-0.5, -0.12, rag + 0.35 * grain[x]);
                            p.colour = p.colour.lerp(hex(0x44362d), dark * gap * intact);
                            p.z += intact * (0.36 * lip - 0.74 * gap);
                            p.rough += gap * 0.12;
                        }
                        Mark::Sheet {
                            length,
                            width,
                            life,
                        } => {
                            let t = 2. * d / length;
                            if t.abs() >= 1. {
                                continue;
                            }
                            let tip = 1. - smoothstep(0.28, 1., t.abs());
                            let travel = age / life as f32;
                            let margin =
                                dy - width * (travel - 0.5) - 5.2 * rag - 0.24 * bend[x] - 3. * t;
                            let peeled = tip
                                * smoothstep(-width * tip, -width * tip + 3., margin)
                                * (1. - smoothstep(-1., 1., margin));
                            let curl = tip * (1. - smoothstep(0., 4., (margin - 1.6).abs()));
                            p.z += curl * (0.6 + travel * 1.45) - peeled * 0.5;
                            p.colour = p.colour.lerp(hex(0xb88a60), peeled * 0.23);
                            p.rough -= 0.09 * peeled;
                        }
                        Mark::Collar { radius, drop } => {
                            let Some(drop) = drop else { continue };
                            let closed = smoothstep(
                                0.,
                                radius / 1.9,
                                (self.year as f32 - drop as f32).max(0.),
                            );
                            let radius = radius * smoothstep(-6., 13., age);
                            let a = d / radius;
                            let b = (dy + rag * 2.) / radius;
                            let ellipse = (a + b * (unit(e.id) - 0.5) * 0.48)
                                .hypot(b * (1.05 + 0.63 * unit(e.id ^ 0x7582_51fc)));
                            let lean = unit(e.id) - 0.5;
                            if !self.birch {
                                let edge = ellipse
                                    + 0.08 * noise(a / 4., b * 2., 10, e.id)
                                    + 0.033 * rag
                                    + 0.025 * grain[x];
                                let rim = 1. - smoothstep(0., 0.25, (edge - 0.96).abs());
                                let face = 1. - smoothstep(0.49, 0.96, edge);
                                let centre = 1. - smoothstep(0., 0.27, edge);
                                let brow =
                                    smoothstep(0., 0.66, b) * (1. - smoothstep(1., 1.68, edge));
                                let roll = 0.5 + 0.5 * ((edge + 0.022 * rag) * 33.).cos();
                                p.z += radius * (0.05 * rim - 0.02 * face)
                                    - centre * 2.4
                                    - brow * roll * 2.;
                                p.colour *= 1.
                                    - 0.18 * rim * (1. + 0.62 * b.clamp(-1., 1.))
                                    - 0.14 * face
                                    - 0.33 * centre
                                    - 0.49 * brow * roll;
                                continue;
                            }
                            let opening = 1. - closed * (0.56 + 0.20 * lean);
                            let rim = 1. - smoothstep(0., 0.48, (ellipse - opening).abs());
                            let socket = 1. - smoothstep(opening * 0.5, opening, ellipse);
                            let wing = (a.abs() - 0.22).max(0.);
                            let sweep = 1. - (-wing * (0.74 + lean * 0.41)).exp();
                            let trail = b + sweep * (0.91 + 0.44 * lean) + 0.09 * wing
                                - 0.38
                                - 0.19 * lean * a
                                + 0.10 * rag;
                            let reach = 1.1 + (1.95 + lean * a.signum()) * closed;
                            let arm = (1. - smoothstep(0., 0.24, trail.abs()))
                                * smoothstep(0., 0.32, wing)
                                * (1. - smoothstep(0.6, reach, wing))
                                * (0.36 + 0.64 * old);
                            let collar =
                                radius * (0.16 * rim - 0.14 * socket) * (1. - 0.58 * closed);

                            p.z += collar - 1.65 * arm;
                            let scar = (arm * 0.83 + socket + 0.38 * rim).min(1.);
                            p.colour = p.colour.lerp(hex(0x463830), scar);
                            {
                                cracks[x] = cracks[x].max(
                                    1. - smoothstep(
                                        0.57,
                                        0.72,
                                        (a + b * lean * 0.57).abs()
                                            + b.abs() * (0.78 + 0.25 * lean)
                                            + rag * 0.48,
                                    ),
                                );
                            }
                        }
                        Mark::Split {
                            up,
                            down,
                            open,
                            drift,
                        } => {
                            let taper = 1. - (dy / if dy > 0. { up } else { down }).abs();
                            if taper <= 0. {
                                continue;
                            }
                            let centre = d - dy * drift
                                + rag * 7.
                                + 0.31 * bend[x]
                                + 11. * noise(0., dy / 45., 1, e.id);
                            // Old paper tears away in strips. A crack opens
                            // inside a much broader pair of banks. Each bank
                            // loses layers independently, often at a lenticel.
                            let width = open * taper;
                            let flank = if centre > 0. { e.id } else { e.id ^ 725 };
                            let pull = noise(0., dy / 34., 1, flank);
                            let strip = noise(0., dy / 13., 1, flank ^ 67);
                            let lip = width * (0.31 + 0.36 * pull + 0.14 * strip);
                            let torn = 2.8 * grain[x] + 3.9 * rag;
                            let edge = centre.abs() + torn;
                            let fissure = 1. - smoothstep(-dx, dx, edge - lip);
                            let depth = (1. - centre.abs() / (lip + dx)).max(0.);
                            cracks[x] =
                                cracks[x].max(fissure * (0.32 + 0.68 * depth) * taper.sqrt());
                            let spread = open * (1.28 + 0.76 * (1. - smoothstep(0., 900., y)));
                            // A strip of outer paper can hang on after its neighbour
                            // has torn free. Follow the grain up the stem, with
                            // abrupt stops where the strip tears across.
                            let sheet = noise((centre + 2. * rag) / 260., dy / 53., 18, flank ^ 72);
                            let bank = spread
                                * smoothstep(0., 0.59, taper)
                                * (0.91 + 0.36 * pull + 0.105 * strip);
                            let margin =
                                edge + 4. * rag + 2. * grain[x] - bank * (1. + 0.77 * sheet);
                            let old = 1. - smoothstep(-dx, dx, margin);
                            weathered[x] = weathered[x].max(old);
                        }
                    }
                }
            }
            for (x, p) in row.iter_mut().enumerate() {
                let q = cracks[x];
                if q > 0. || weathered[x] > 0. {
                    let u = x as f32 / w as f32;
                    let coarse = noise(u, y / 38., 95, 702);
                    let broken = noise(u, y / 13., 222, self.seed);
                    // Longitudinal strain opens the old banks along the grain.
                    // Keep short tears discontinuous across neighbouring ribs.
                    let old = weathered[x];
                    let n = (girth / 21.).round().max(4.) as i32;
                    let drift = noise(u, y / 137., (n / 3).max(2), self.seed ^ 742);
                    let grain_u =
                        u + (17. * drift + 5. * coarse + 2. * broken + 1.2 * grain[x]) / girth;
                    let fibre = noise(grain_u, y / 51., n * 3, 819);
                    let offset = 106. * noise(u, 0., (n / 4).max(2), self.seed ^ 65);
                    let split = noise(
                        grain_u,
                        (y + offset + 18. * coarse) / 151.,
                        n,
                        self.seed ^ 911,
                    ) + 0.26 * fibre
                        + 0.11 * broken
                        + 0.058 * grain[x];
                    let cross = noise(
                        u + 0.005 * broken,
                        (y + 15. * drift + 11. * coarse) / 29.,
                        (n / 2).max(1),
                        541,
                    );
                    let cut = (1. - smoothstep(0.004, 0.099, split.abs()))
                        * smoothstep(-0.38, 0.04, fibre + 0.19 * coarse);
                    let bite = (1. - smoothstep(0.008, 0.082, cross.abs()))
                        * smoothstep(0.03, 0.33, fibre + 0.23 * broken);
                    let tear = cut.max(0.68 * bite);
                    // Remnants of paper cling to high ground. Both sides
                    // of a split darken as the cork falls into the cleft.
                    let crest =
                        smoothstep(0.035, 0.34, split.abs() + 0.12 * coarse + 0.09 * grain[x])
                            * (1. - smoothstep(0., 0.48, q))
                            * (1. - tear);
                    let paper = crest
                        * smoothstep(
                            -0.12,
                            0.32,
                            fibre + 0.46 * broken + 0.39 * grain[x] + 0.08 * crest,
                        );
                    let pigment = hex(0x3b342f)
                        .lerp(hex(0x67635e), crest)
                        .lerp(hex(0xaaa9a4), paper)
                        * (1. + 0.52 * coarse + 0.52 * broken + 0.59 * grain[x])
                        * (1. - 0.81 * tear);
                    p.colour = p.colour.lerp(pigment, old);
                    p.z += old
                        * (1.3
                            + 3.8 * coarse
                            + 2.3 * broken
                            + grain[x]
                            + 5.1 * crest
                            + 2.2 * fibre
                            + 1.2 * paper
                            - 5.2 * tear);
                    p.rough = lerp(p.rough, 0.88, old);
                    let colour = hex(0x352f2a).lerp(hex(0x1a1613), old * smoothstep(0., 0.55, q))
                        * (1. + 0.67 * coarse + 0.48 * grain[x]);
                    p.colour = p.colour.lerp(colour, smoothstep(0., 0.25, q));
                    p.rough = lerp(p.rough, 0.91, q.sqrt());
                    let relief = q * (coarse * 6. - 8. - 3.5 * old);

                    p.z += relief + q * (4.4 * broken + 2.7 * grain[x]);
                }
            }
        });
        field
    }
}

pub(super) fn surface_girth(foot: &Foot) -> f32 {
    (TAU * foot.base * 1000.).clamp(100., 6000.)
}
pub(super) fn grow<'a>(
    birch: bool,
    seed: u32,
    foot: &'a Foot,
    scars: &[Scar],
    years: u32,
    path: [f32; 65],
) -> Stem<'a> {
    Stem::new(birch, seed, foot, scars, years, path)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::skin::TreeKind;
    #[test]
    fn young_skin_and_empty_pruning_record() {
        for seed in [1, 7, 34] {
            let foot = Foot::grow(TreeKind::Birch, 0., 0.085, &[], seed);
            let stem = Stem::new(
                true,
                seed,
                &foot,
                &[],
                age(true, 2. * foot.base),
                paper_lengths(&foot),
            );
            assert!(stem.year < 55);
            assert!(
                !stem
                    .events
                    .iter()
                    .any(|e| matches!(e.mark, Mark::Split { .. } | Mark::Collar { .. }))
            );
        }
    }
    #[test]
    fn one_wound_and_no_wound_in_the_repeat() {
        let foot = Foot::grow(TreeKind::Birch, 0., 0.19, &[], 7);
        let site = super::super::uv(true, 0, 0.28, 0.55);
        let scar = Scar::at(site, 0.016, 3, 90, 2.5).unwrap();
        assert!((scar.at.y - 1375.).abs() < 0.01);
        assert!(Scar::at(super::super::uv(true, 1, 0.5, 0.5), 0.01, 4, 90, 2.5).is_none());
        let s = Stem::new(true, 7, &foot, &[scar], 100, paper_lengths(&foot));
        let plain = Stem::new(true, 7, &foot, &[], 100, paper_lengths(&foot));
        assert!(
            s.events
                .iter()
                .any(|e| matches!(e.mark, Mark::Split { .. }))
        );
        let sample = |stem: &Stem<'_>, below| stem.surface(256, &[137.5], &[2.], below);
        let same = |below| {
            sample(&s, below)
                .iter()
                .zip(sample(&plain, below))
                .all(|(a, b)| a.z == b.z && a.colour == b.colour)
        };
        assert!(same(false));
        assert!(!same(true));
    }
    #[test]
    fn birch_changes_from_white_to_rough_at_the_foot_first() {
        for seed in [1, 7, 34] {
            let foot = Foot::grow(TreeKind::Birch, 0., 0.19, &[], seed);
            // Bleached plate tops can be light grey. Check rough cork
            // coverage independently of its range from deep crack to cap.
            let section = |age, y| {
                let stem = Stem::new(true, seed, &foot, &[], age, paper_lengths(&foot));
                stem.surface(512, &[y], &[2.], true)
            };
            let cork = |row: &[Skin]| row.iter().filter(|s| s.rough >= 0.86).count();
            let base = section(100, 25.);
            let mut pigment: Vec<_> = base.iter().map(|s| s.colour.y).collect();
            pigment.sort_by(f32::total_cmp);
            println!(
                "birch seed {seed} at 25 cm, rough cork {}/512, linear green p05 {:.3}, median {:.3}, p95 {:.3}",
                cork(&base),
                pigment[25],
                pigment[256],
                pigment[486]
            );
            assert!(cork(&section(40, 25.)) < 64);
            assert!(cork(&base) > 440);
            assert!(cork(&section(100, 165.)) < 192);
            assert!(pigment[25] < 0.04 && pigment[256] < 0.16 && pigment[486] > 0.18);
        }
    }

    #[test]
    fn a_living_beech_limb_gathers_skin_but_has_no_wound() {
        let foot = Foot::grow(TreeKind::Beech, 0., 0.33, &[], 7);
        let uv = super::super::uv(true, 0, 0.5, 0.4);
        let live = Scar::live(uv, 0.065, 2, 2.5).unwrap();
        let plain = Stem::new(false, 7, &foot, &[], 110, paper_lengths(&foot));
        let socket = Stem::new(false, 7, &foot, &[live], 110, paper_lengths(&foot));
        let row = |s: &Stem<'_>| s.surface(512, &[92.], &[2.], true);
        let (a, b) = (row(&plain), row(&socket));
        assert!((246..266).any(|x| (a[x].z - b[x].z).abs() > 0.2));
        assert_eq!(a[0].z, b[0].z);
        assert!(
            socket
                .events
                .iter()
                .all(|e| !matches!(e.mark, Mark::Collar { drop: Some(_), .. }))
        );
    }
}
