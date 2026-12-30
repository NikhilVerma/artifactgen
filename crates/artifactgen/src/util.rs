//! Seeded random numbers and the noise functions everything else is built on.
use glam::{Vec2, Vec3};

#[inline]
pub fn hash_u32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}
#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u32) -> u32 {
    hash_u32(
        (x as u32).wrapping_mul(0x8da6_b343)
            ^ (y as u32).wrapping_mul(0xd816_3841)
            ^ (z as u32).wrapping_mul(0xcb1a_b31f)
            ^ seed.wrapping_mul(0x9e37_79b9),
    )
}
#[inline]
pub fn unit(h: u32) -> f32 {
    (h >> 8) as f32 * (1.0 / 16_777_216.0)
}

/// Small fast PRNG (PCG-like). The same seed gives the same numbers on every platform. Sines and powers are the system's own, so assets can differ in the last digits.
#[derive(Clone)]
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        let mut r = Rng(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x1234_5678_9abc_def1);
        r.u32();
        r.u32();
        r
    }
    pub fn u32(&mut self) -> u32 {
        let old = self.0;
        self.0 = old.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let xs = (((old >> 18) ^ old) >> 27) as u32;
        xs.rotate_right((old >> 59) as u32)
    }
    pub fn f(&mut self) -> f32 {
        unit(self.u32())
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
    pub fn int(&mut self, n: usize) -> usize {
        (self.u32() as usize) % n.max(1)
    }
    pub fn normal(&mut self) -> f32 {
        let u = self.f().max(1e-7);
        (-2.0 * u.ln()).sqrt() * (std::f32::consts::TAU * self.f()).cos()
    }
    pub fn log_normal(&mut self, median: f32, sigma: f32) -> f32 {
        median * (self.normal().clamp(-2.5, 2.5) * sigma).exp()
    }
    pub fn dir(&mut self) -> Vec3 {
        let z = self.range(-1.0, 1.0);
        let a = self.range(0.0, std::f32::consts::TAU);
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * a.cos(), z, r * a.sin())
    }
    pub fn disc(&mut self) -> Vec2 {
        let a = self.range(0.0, std::f32::consts::TAU);
        Vec2::from_angle(a) * self.f().sqrt()
    }
    /// A direction scattered about `mean`, tighter for a higher `kappa` (Fisher statistics, as for joint sets).
    pub fn fisher(&mut self, mean: Vec3, kappa: f32) -> Vec3 {
        let kappa = kappa.max(0.05);
        let u = self.f().max(1e-6);
        let cos = (1.0 + (u + (1.0 - u) * (-2.0 * kappa).exp()).ln() / kappa).clamp(-1.0, 1.0);
        let (a, b) = basis(mean);
        let ph = self.range(0.0, std::f32::consts::TAU);
        let s = (1.0 - cos * cos).max(0.0).sqrt();
        (mean * cos + (a * ph.cos() + b * ph.sin()) * s).normalize()
    }
    pub fn fork(&mut self) -> Rng {
        Rng::new(((self.u32() as u64) << 32) | self.u32() as u64)
    }
}

pub fn basis(n: Vec3) -> (Vec3, Vec3) {
    let a = if n.y.abs() < 0.9 { Vec3::Y } else { Vec3::X };
    let u = a.cross(n).normalize();
    (u, n.cross(u))
}
#[inline]
pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
#[inline]
pub fn smax(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k.max(1e-9);
    a.max(b) + h * h * k * 0.25
}
#[inline]
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    -smax(-a, -b, k)
}

#[inline]
fn grad(h: u32, x: f32, y: f32, z: f32) -> f32 {
    let h = h & 15;
    let u = if h < 8 { x } else { y };
    let v = if h < 4 {
        y
    } else if h == 12 || h == 14 {
        x
    } else {
        z
    };
    (if h & 1 == 0 { u } else { -u }) + (if h & 2 == 0 { v } else { -v })
}
/// Gradient noise in about -1..1.
pub fn noise(p: Vec3, seed: u32) -> f32 {
    let f = p.floor();
    let (xi, yi, zi) = (f.x as i32, f.y as i32, f.z as i32);
    let d = p - f;
    let w = d * d * d * (d * (d * 6.0 - 15.0) + 10.0);
    let g = |i: i32, j: i32, k: i32| {
        grad(hash3(xi + i, yi + j, zi + k, seed), d.x - i as f32, d.y - j as f32, d.z - k as f32)
    };
    let x00 = lerp(g(0, 0, 0), g(1, 0, 0), w.x);
    let x10 = lerp(g(0, 1, 0), g(1, 1, 0), w.x);
    let x01 = lerp(g(0, 0, 1), g(1, 0, 1), w.x);
    let x11 = lerp(g(0, 1, 1), g(1, 1, 1), w.x);
    lerp(lerp(x00, x10, w.y), lerp(x01, x11, w.y), w.z)
}
/// Self-affine sum of octaves. `hurst` is the measured roughness exponent (granite 0.8, sandstone 0.5).
pub fn fbm(p: Vec3, octaves: u32, hurst: f32, seed: u32) -> f32 {
    let gain = 2f32.powf(-hurst);
    let (mut s, mut a, mut q) = (0.0, 1.0, p);
    for i in 0..octaves {
        s += a * noise(q, seed.wrapping_add(i * 101));
        a *= gain;
        q = q * 2.03 + Vec3::new(17.3, 9.1, 4.7);
    }
    s
}
pub struct Cell {
    pub f1: f32,
    pub f2: f32,
    pub id: u32,
    pub center: Vec3,
}
/// The 27 cells around a point, nearest kinds first: the middle, then sides, edges and corners.
const RING: [[i32; 3]; 27] = {
    let mut out = [[0; 3]; 27];
    let (mut n, mut far) = (0, 0);
    while far < 4 {
        let mut i = 0;
        while i < 27 {
            let c = [i % 3 - 1, i / 3 % 3 - 1, i / 9 - 1];
            if c[0] * c[0] + c[1] * c[1] + c[2] * c[2] == far {
                out[n] = c;
                n += 1;
            }
            i += 1;
        }
        far += 1;
    }
    out
};
/// Squared distance from a point, `d` into its own cell, to the box of a neighbour. Nothing in that box can be nearer.
#[inline]
fn box_gap(c: [i32; 3], d: Vec3) -> f32 {
    let g = |c: i32, d: f32| if c < 0 { d } else if c > 0 { 1.0 - d } else { 0.0 };
    let (x, y, z) = (g(c[0], d.x), g(c[1], d.y), g(c[2], d.z));
    x * x + y * y + z * z
}
/// Nearest and second nearest feature point.
pub fn worley(p: Vec3, seed: u32) -> Cell {
    let f = p.floor();
    let mut c = Cell { f1: 9.0, f2: 9.0, id: 0, center: p };
    let into = p - f;
    for o in RING {
        if box_gap(o, into) >= c.f2 {
            continue;
        }
        let (x, y, z) = (f.x as i32 + o[0], f.y as i32 + o[1], f.z as i32 + o[2]);
        let h = hash3(x, y, z, seed);
        let q = Vec3::new(x as f32 + unit(h), y as f32 + unit(hash_u32(h ^ 0x55)), z as f32 + unit(hash_u32(h ^ 0xaa1)));
        let d = q.distance_squared(p);
        if d < c.f1 {
            c.f2 = c.f1;
            c.f1 = d;
            c.id = h;
            c.center = q;
        } else if d < c.f2 {
            c.f2 = d;
        }
    }
    c.f1 = c.f1.sqrt();
    c.f2 = c.f2.sqrt();
    c
}

/// Relief made of flat, tilted faces that meet in soft creases: how brittle rock breaks. About -0.5..0.5.
/// `soft` is the crease width, 0.02 crisp .. 0.3 worn.
pub fn facets(p: Vec3, soft: f32, seed: u32) -> f32 {
    let f = p.floor();
    let into = p - f;
    // Planes further away than this no longer count.
    let soft = soft.max(0.01);
    let reach = 6.0 * soft;
    let mut near = [(0f32, 0u32, Vec3::ZERO); 27];
    let (mut n, mut best) = (0, 9f32);
    for o in RING {
        if box_gap(o, into) >= best + reach {
            continue;
        }
        let (x, y, z) = (f.x as i32 + o[0], f.y as i32 + o[1], f.z as i32 + o[2]);
        let h = hash3(x, y, z, seed);
        let q = p - Vec3::new(x as f32 + unit(h), y as f32 + unit(hash_u32(h ^ 0x55)), z as f32 + unit(hash_u32(h ^ 0xaa1)));
        let d = q.length_squared();
        if d < best + reach {
            near[n] = (d, h, q);
            n += 1;
            best = best.min(d);
        }
    }
    let (mut s, mut w) = (0.0, 0.0);
    for (d, h, q) in &near[..n] {
        let e = (d - best) / soft;
        if e < 6.0 {
            // Each cell carries a plane with its own tilt and step.
            let t = Vec3::new(unit(hash_u32(h ^ 3)) - 0.5, unit(hash_u32(h ^ 4)) - 0.5, unit(hash_u32(h ^ 5)) - 0.5);
            let g = (-e).exp();
            s += (q.dot(t) * 1.3 + (unit(hash_u32(h ^ 6)) - 0.5) * 0.55) * g;
            w += g;
        }
    }
    s / w
}

/// sRGB hex to linear reflectance.
pub fn hex(c: u32) -> Vec3 {
    let f = |v: u32| {
        let v = v as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    Vec3::new(f((c >> 16) & 255), f((c >> 8) & 255), f(c & 255))
}
pub fn to_srgb8(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.0031308 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (s * 255.0 + 0.5) as u8
}
pub fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The shortcuts must give what looking at every cell gives.
    #[test]
    fn skipping_far_cells_changes_nothing() {
        let mut r = Rng::new(3);
        for i in 0..20000u32 {
            let p = Vec3::new(r.f(), r.f(), r.f()) * 40.0 - 20.0;
            let soft = 0.02 + 0.28 * r.f();
            let f = p.floor();
            let mut all: Vec<(f32, f32, u32)> = vec![];
            for c in RING {
                let (x, y, z) = (f.x as i32 + c[0], f.y as i32 + c[1], f.z as i32 + c[2]);
                let h = hash3(x, y, z, i);
                let q = p - Vec3::new(x as f32 + unit(h), y as f32 + unit(hash_u32(h ^ 0x55)), z as f32 + unit(hash_u32(h ^ 0xaa1)));
                let t = Vec3::new(unit(hash_u32(h ^ 3)) - 0.5, unit(hash_u32(h ^ 4)) - 0.5, unit(hash_u32(h ^ 5)) - 0.5);
                all.push((q.length_squared(), q.dot(t) * 1.3 + (unit(hash_u32(h ^ 6)) - 0.5) * 0.55, h));
            }
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut s, mut w) = (0.0, 0.0);
            for (d, v, _) in &all {
                let e = (d - all[0].0) / soft;
                if e < 6.0 {
                    s += v * (-e).exp();
                    w += (-e).exp();
                }
            }
            assert!((facets(p, soft, i) - s / w).abs() < 1e-4);
            let c = worley(p, i);
            assert!((c.f1 - all[0].0.sqrt()).abs() < 1e-4 && (c.f2 - all[1].0.sqrt()).abs() < 1e-4 && c.id == all[0].2);
        }
    }
}

/// Milliseconds since it was made. Browsers give no clock to plain Rust, so there it always says 0.
#[derive(Clone, Copy)]
pub struct Clock(#[cfg(not(target_arch = "wasm32"))] std::time::Instant);
impl Clock {
    pub fn start() -> Clock {
        Clock(#[cfg(not(target_arch = "wasm32"))] std::time::Instant::now())
    }
    pub fn ms(self) -> f32 {
        #[cfg(not(target_arch = "wasm32"))]
        return self.0.elapsed().as_secs_f32() * 1e3;
        #[cfg(target_arch = "wasm32")]
        0.0
    }
}
