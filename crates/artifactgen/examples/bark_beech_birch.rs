//! Standalone material study. Run with an output directory, seed, then
//! optional ages in increasing order. No dependency on the tree generator.
use artifactgen::{
    export::png,
    glam::Vec3,
    mesh::{Tex, TexKind},
    util::{hash3, hex, lerp, smoothstep, to_srgb8, unit, Rng},
};
use rayon::prelude::*;
use std::{
    f32::consts::TAU,
    fs::{self, File},
    io::{BufWriter, Write},
    path::Path,
    time::Instant,
};

const W: usize = 1024;
const H: usize = 1536;
const DY: f32 = 3000. / H as f32;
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
#[derive(Clone, Copy)]
struct Shoulder {
    u: f32,
    reach: f32,
    width: f32,
}
impl Shoulder {
    fn load(self, u: f32, y: f32) -> f32 {
        let d = wrap(u - self.u) / self.width;
        (-d * d - y / self.reach).exp()
    }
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
        drop: u32,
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
struct Stem {
    birch: bool,
    seed: u32,
    year: u32,
    rng: Rng,
    roots: Vec<Shoulder>,
    events: Vec<Event>,
}
impl Stem {
    fn new(birch: bool, seed: u32) -> Self {
        let mut rng = Rng::new(seed as u64);
        let roots = (0..6)
            .map(|i| Shoulder {
                u: (i as f32 + rng.range(-0.36, 0.36)) / 6.,
                reach: rng.range(230., 590.),
                width: rng.range(0.026, 0.066),
            })
            .collect();
        let mut events = vec![];
        for i in 0..7 {
            let at = Site {
                u: (0.43 + i as f32 * 0.382 + rng.range(-0.08, 0.08)).fract(),
                y: 580. + i as f32 * 385. + rng.range(-135., 135.),
            };
            let born = 2 + i;
            events.push(Event {
                at,
                born,
                id: rng.u32(),
                mark: Mark::Collar {
                    radius: rng.range(15., 56.),
                    drop: born + 6 + rng.int(26) as u32,
                },
            });
        }
        Self {
            birch,
            seed,
            year: 0,
            rng,
            roots,
            events,
        }
    }
    fn girth(&self, year: u32) -> f32 {
        80. + (if self.birch { 1480. } else { 2410. }) * (1. - (-(year as f32) / 74.).exp())
    }
    fn grow(&mut self) {
        self.year += 1;
        let year = self.year;
        let girth = self.girth(year);
        let delta = girth - self.girth(year - 1);
        let rng = &mut self.rng;
        // New lenticels occupy new circumference. Old ones keep their
        // positions and stretch to varying degrees with the surrounding skin.
        for _ in 0..(delta * if self.birch { 0.56 } else { 0.21 }).round() as usize {
            let at = Site {
                u: rng.f(),
                y: rng.range(10., 3000.),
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
        for _ in 0..(girth / 112.) as usize {
            let at = Site {
                u: rng.f(),
                y: rng.range(0., 3000.),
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
        if year < 25 {
            return;
        }
        for _ in 0..12 {
            let at = Site {
                u: rng.f(),
                y: rng.range(0., 3000.),
            };
            let load = self.roots.iter().map(|r| r.load(at.u, at.y)).sum::<f32>();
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
#[derive(Clone, Copy, Default)]
struct Skin {
    colour: Vec3,
    z: f32,
    profile: f32,
    rough: f32,
}
impl Stem {
    fn surface(&self) -> Vec<Skin> {
        let girth = self.girth(self.year);
        let dx = girth / W as f32;
        let mut field = vec![Skin::default(); W * H];
        // Bin sites vertically. A photo at another age sees the same sites.
        let mut rows = vec![vec![]; H];
        for e in &self.events {
            if e.born > self.year {
                continue;
            }
            let age = self.year - e.born;
            let stretch = (girth / self.girth(e.born)).powf(0.62);
            let (rx, ry) = match e.mark {
                Mark::Collar { radius, .. } => (radius * 4.8, radius * 3.4),
                Mark::Pore { half, .. } => ((half * stretch).min(76.) + 5., 13.),
                Mark::Sheet {
                    length,
                    width,
                    life,
                } if age <= life => (length / 2. + 6., width + 16.),
                Mark::Split { up, down, open, .. } => (open * 2. + 95., up.max(down) + 8.),
                _ => continue,
            };
            let a = ((e.at.y - ry) / DY) as usize;
            let b = (((e.at.y + ry) / DY) as usize + 1).min(H);
            for row in &mut rows[a..b] {
                row.push((e, stretch, rx))
            }
        }
        field.par_chunks_mut(W).enumerate().for_each(|(j, row)| {
            let y = (j as f32 + 0.5) * DY;
            let mut cracks = [0f32; W];
            let mut weathered = [0f32; W];
            let mut grain = [0f32; W];
            let mut bend = [0f32; W];
            for (x, p) in row.iter_mut().enumerate() {
                let u = (x as f32 + 0.5) / W as f32;
                let broad = noise(u, y / 305., 9, self.seed);
                let fine = noise(u, y / 5.3, 325, self.seed ^ 123);
                let mottled = noise(u + 0.007 * broad, y / 48., 36, 473);
                grain[x] = fine;
                let mut gathering = 0.;
                for r in &self.roots {
                    let q = r.load(u, y);
                    gathering += 4. * q * (1. - q);
                }
                let warp = 21. * broad + 6. * mottled + 14. * gathering;
                bend[x] = warp;
                let crease = noise(u, (y + warp) / 9., 19, 521);
                let local_age = self.year as f32 - y / 480.;
                if self.birch {
                    let white = smoothstep(5., 16., local_age + 3. * broad);
                    p.colour = hex(0x765039).lerp(hex(0xd6d2c5), white);
                    p.rough = 0.64 + 0.13 * mottled;
                    p.z = 0.18 * crease + 0.13 * fine;
                } else {
                    p.colour = hex(0x776654).lerp(hex(0x88847b), smoothstep(3., 18., local_age));
                    p.rough = 0.78 + 0.1 * mottled;
                    let fold = noise(u, (y + warp) / 48., 14, 39) * gathering;
                    p.profile = fold * 8.;
                    p.z = p.profile + crease * (0.39 + gathering * 1.6) + 0.115 * fine;
                }
                p.colour *= 1. + 0.29 * broad + 0.23 * mottled + 0.086 * fine + 0.07 * crease;
            }
            for &(e, stretch, rx) in &rows[j] {
                let age = (self.year - e.born) as f32;
                let dy = y - e.at.y;
                let centre = e.at.u * W as f32 - 0.5;
                let r = ((rx / dx).ceil() as i32).min(W as i32 / 2 - 1);
                for i in centre.round() as i32 - r..=centre.round() as i32 + r {
                    let x = i.rem_euclid(W as i32) as usize;
                    let d = (i as f32 - centre) * dx;
                    let p = &mut row[x];
                    let rag = noise(d / 210., dy / 11., 23, e.id);
                    match e.mark {
                        Mark::Pore { half, thick } => {
                            let t = d / (half * stretch).min(76.);
                            if t.abs() >= 1. {
                                continue;
                            }
                            let width = thick
                                * (1. - t * t).sqrt()
                                * if self.birch { 1.6 + rag } else { 1. };
                            let off = dy - 0.055 * t * half - 1.6 * rag - 0.07 * bend[x];
                            let gap = (1. - smoothstep(0., width + DY * 0.5, off.abs()))
                                * (1. - t.abs().powi(6));
                            let lip = 1. - smoothstep(0., 1.8, (off.abs() - width - 0.6).abs());
                            let dark = if self.birch { 0.91 } else { 0.28 };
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
                            let closed = smoothstep(
                                0.,
                                radius / 1.9,
                                (self.year as f32 - drop as f32).max(0.),
                            );
                            let radius = radius * smoothstep(-6., 13., age);
                            let a = d / radius;
                            let b = (dy + rag * 2.) / radius;
                            let ellipse = a.hypot(b * 1.24);
                            let lean = unit(e.id) - 0.5;
                            let opening = 1. - closed * (0.66 + 0.24 * lean);
                            let rim = 1. - smoothstep(0., 0.48, (ellipse - opening).abs());
                            let socket = 1. - smoothstep(opening * 0.5, opening, ellipse);
                            let wing = (a.abs() - 0.22).max(0.);
                            let sweep = 1. - (-wing * (0.74 + lean * 0.41)).exp();
                            let trail = b + sweep * (0.91 + 0.44 * lean) + 0.09 * wing
                                - 0.38
                                - 0.19 * lean * a
                                + 0.10 * rag;
                            let reach = 1.1 + (1.95 + lean * a.signum()) * closed;
                            let arm = (1. - smoothstep(0., 0.14, trail.abs()))
                                * smoothstep(0., 0.32, wing)
                                * (1. - smoothstep(0.6, reach, wing))
                                * if self.birch { 0.36 } else { 1. };
                            let collar =
                                radius * (0.16 * rim - 0.14 * socket) * (1. - 0.58 * closed);
                            p.profile += collar;
                            p.z += collar - 1.65 * arm;
                            let scar = (arm * 0.64 + socket + 0.22 * rim).min(1.);
                            p.colour = p.colour.lerp(hex(0x463830), scar);
                            if self.birch {
                                cracks[x] = cracks[x].max(
                                    1. - smoothstep(
                                        0.18,
                                        0.95,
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
                            let width = open * taper;
                            let cover = 1. - smoothstep(0., width + dx, centre.abs());
                            cracks[x] = cracks[x].max(cover);
                            // A strip of old exposed cork widens on both banks.
                            // Adjacent strips can join without joining the cuts.
                            let spread = open * (1.6 + 1.15 * (1. - smoothstep(0., 900., y)));
                            let bank = (1. - smoothstep(0., spread, centre.abs())) * taper.sqrt();
                            weathered[x] = (weathered[x] + bank).min(1.);
                        }
                    }
                }
            }
            for (x, p) in row.iter_mut().enumerate() {
                let q = cracks[x];
                if q > 0. || weathered[x] > 0. {
                    let u = x as f32 / W as f32;
                    let coarse = noise(u, y / 38., 95, 702);
                    let broken = noise(u, y / 13., 222, self.seed);
                    let broken_edge = noise(u, y / 87., 39, self.seed ^ 913);
                    let old = smoothstep(
                        0.06,
                        0.26,
                        weathered[x] * (1. + broken_edge + 0.72 * coarse),
                    );
                    let plate =
                        hex(0x665748) * (1. + 0.86 * coarse + 0.56 * broken + 0.36 * grain[x]);
                    p.colour = p.colour.lerp(plate, old);
                    p.z += old * (2.7 * coarse + 1.9 * broken + grain[x]);
                    p.rough = lerp(p.rough, 0.88, old);
                    let colour = hex(0x352f2a) * (1. + 0.67 * coarse + 0.48 * grain[x]);
                    p.colour = p.colour.lerp(colour, smoothstep(0., 0.25, q));
                    p.rough = lerp(p.rough, 0.91, q.sqrt());
                    let relief = q * (coarse * 6. - 8.);
                    p.profile += relief;
                    p.z += relief + q * (4.4 * broken + 2.7 * grain[x]);
                }
            }
        });
        field
    }
}

// The OBJ carries the lower-frequency displacement. Store the smooth
// support frame so the complete slope in the normal map is applied once.
fn save_obj(path: &Path, stem: &Stem, s: &[Skin]) {
    let mut f = BufWriter::new(File::create(path.with_extension("obj")).unwrap());
    let radius = stem.girth(stem.year) / TAU;
    let base = |u: f32, y: f32| {
        let wave = stem.roots.iter().map(|r| r.load(u, y)).sum::<f32>();
        let a = u * TAU;
        let r = radius * (1. - 0.000024 * y + 0.46 * wave + 0.021 * (a * 3. + 0.0006 * y).sin());
        Vec3::new(r * a.sin(), y, r * a.cos())
    };
    const N: usize = 128;
    const M: usize = 256;
    for j in 0..=M {
        let v = j as f32 / M as f32;
        let y = v * 3000.;
        for i in 0..=N {
            let u = i as f32 / N as f32;
            let a = if i == N { 0. } else { u };
            let t = base(a + 0.001, y) - base(a - 0.001, y);
            let axis = base(a, y + 2.) - base(a, y - 2.);
            let normal = t.cross(axis).normalize();
            let mut relief = 0.;
            for dy in -2..2 {
                let row = (j as i32 * (H / M) as i32 + dy).clamp(0, H as i32 - 1) as usize;
                for dx in -3..3 {
                    let col = (i as i32 * (W / N) as i32 + dx).rem_euclid(W as i32) as usize;
                    relief += s[row * W + col].profile;
                }
            }
            let p = (base(a, y) + normal * relief / 24.) * 0.001;
            writeln!(
                f,
                "v {} {} {}\nvt {u} {v}\nvn {} {} {}",
                p.x, p.y, p.z, normal.x, normal.y, normal.z
            )
            .unwrap();
        }
    }
    for j in 0..M {
        for i in 0..N {
            let a = j * (N + 1) + i + 1;
            for [x, y, z] in [[a, a + 1, a + N + 1], [a + 1, a + N + 2, a + N + 1]] {
                writeln!(f, "f {x}/{x}/{x} {y}/{y}/{y} {z}/{z}/{z}").unwrap();
            }
        }
    }
    f.flush().unwrap();
}
fn material(s: &[Skin], dx: f32) -> [Vec<u8>; 4] {
    let mut maps: [Vec<u8>; 4] = std::array::from_fn(|_| vec![255; W * H * 4]);
    let [rgb, normal, rough, ao] = &mut maps;
    rgb.par_chunks_mut(4 * W)
        .zip(normal.par_chunks_mut(4 * W))
        .zip(rough.par_chunks_mut(4 * W))
        .zip(ao.par_chunks_mut(4 * W))
        .enumerate()
        .for_each(|(line, (((rgb, nrm), r), sky))| {
            let y = (H - 1 - line) as i32;
            for x in 0..W {
                let p = s[y as usize * W + x];
                let z = |a: i32, b: i32| {
                    s[(y + b).clamp(0, H as i32 - 1) as usize * W
                        + ((x as i32 + a) as usize & (W - 1))]
                        .z
                };
                let n = Vec3::new(
                    (z(-1, 0) - z(1, 0)) / (2. * dx),
                    (z(0, -1) - z(0, 1)) / (2. * DY),
                    1.,
                )
                .normalize();
                let mut visibility = 0.;
                for (a, b) in [
                    (-1, 0),
                    (1, 0),
                    (0, 1),
                    (0, -1),
                    (1, 1),
                    (1, -1),
                    (-1, 1),
                    (-1, -1),
                ] {
                    let pitch = (a as f32 * dx).hypot(b as f32 * DY);
                    let mut slope = 0f32;
                    for d in [1, 2, 4, 8, 16, 32] {
                        slope = slope.max((z(a * d, b * d) - p.z) / (pitch * d as f32));
                    }
                    visibility += 1. / (1. + slope * slope);
                }
                let bytes = x * 4..x * 4 + 3;
                rgb[bytes.clone()].copy_from_slice(&p.colour.to_array().map(to_srgb8));
                nrm[bytes.clone()]
                    .copy_from_slice(&n.to_array().map(|v| (127.5 + 127.5 * v).round() as u8));
                r[bytes.clone()].fill((255. * p.rough).round() as u8);
                sky[bytes].fill((255. * visibility / 8.).round() as u8);
            }
        });
    maps
}
fn export(dir: &Path, stem: &Stem) {
    let name = if stem.birch {
        "birch_foot"
    } else {
        "beech_foot"
    };
    let path = dir.join(name);
    let t = Instant::now();
    let s = stem.surface();
    let maps = material(&s, stem.girth(stem.year) / W as f32);
    let bake = t.elapsed();
    let dark = s.iter().filter(|p| p.colour.max_element() < 0.12).count();
    let splits = stem
        .events
        .iter()
        .filter(|e| matches!(e.mark, Mark::Split { .. }))
        .count();
    save_obj(&path, stem, &s);
    for (key, bytes) in ["color", "normal", "rough", "ao"].into_iter().zip(maps) {
        let tex = Tex::new(W as u32, H as u32, TexKind::Linear, bytes);
        fs::write(dir.join(format!("{name}_{key}.png")), png(&tex)).unwrap();
    }
    println!("{name} year {} girth {:.0} mm, {splits} splits, {:.1}% dark, field and maps {:.0?}, write {:.0?}",stem.year,stem.girth(stem.year),dark as f32*100./s.len() as f32,bake,t.elapsed()-bake);
}
fn main() {
    let mut args = std::env::args().skip(1);
    let folder = args.next().expect("output directory");
    let seed = args.next().map(|s| s.parse().unwrap()).unwrap_or(7);
    let mut ages: Vec<u32> = args.map(|s| s.parse().unwrap()).collect();
    if ages.is_empty() {
        ages = vec![10, 30, 60, 100]
    }
    let mut stems = [Stem::new(false, seed), Stem::new(true, seed)];
    for year in ages {
        assert!(year > stems[0].year && year <= 200);
        let dir = Path::new(&folder).join(format!("seed_{seed}_{year}"));
        fs::create_dir_all(&dir).unwrap();
        for stem in &mut stems {
            let t = Instant::now();
            while stem.year < year {
                stem.grow()
            }
            println!("growth to {year}: {:?}", t.elapsed());
            export(&dir, stem);
        }
    }
}

#[test]
fn only_old_birch_splits_and_sites_persist() {
    for birch in [false, true] {
        let mut stem = Stem::new(birch, 7);
        for _ in 0..20 {
            stem.grow()
        }
        assert!(stem
            .events
            .iter()
            .all(|e| !matches!(e.mark, Mark::Split { .. })));
        let positions: Vec<_> = stem.events.iter().map(|e| (e.at.u, e.at.y)).collect();
        for _ in 20..100 {
            stem.grow()
        }
        assert!(positions
            .iter()
            .zip(&stem.events)
            .all(|(p, e)| *p == (e.at.u, e.at.y)));
        assert_eq!(
            stem.events
                .iter()
                .any(|e| matches!(e.mark, Mark::Split { .. })),
            birch
        );
    }
}
