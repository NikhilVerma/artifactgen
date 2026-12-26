//! Leaf colour from chemistry: the plate model of Allen (1969) and Jacquemoud and Baret (1990), written from the published equations.
//! A leaf is N plates of cell wall. Pigments absorb; every surface splits light into reflected and passed-through.
use super::spectra::absorb;
use glam::Vec3;

/// What a leaf holds. Units: ug/cm2, except brown (0..1), water in cm and dry matter in g/cm2.
#[derive(Clone, Copy, Debug)]
pub struct Chem {
    /// Air gaps inside: 1 is a compact grass leaf, 2.5 a spongy or dead one.
    pub n: f32,
    pub chl: f32,
    pub car: f32,
    pub ant: f32,
    pub brown: f32,
    pub water: f32,
    pub dry: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Optics {
    /// Linear RGB, without the shine off the wax: the renderer adds that.
    pub reflect: Vec3,
    pub transmit: Vec3,
}

/// Exponential integral E1 (Abramowitz & Stegun 5.1.53 and 5.1.56).
fn e1(x: f64) -> f64 {
    if x <= 1.0 {
        -x.ln() - 0.57721566 + x * (0.99999193 + x * (-0.24991055 + x * (0.05519968 + x * (-0.00976004 + x * 0.00107857))))
    } else {
        let a = 0.2677737343 + x * (8.6347608925 + x * (18.0590169730 + x * (8.5733287401 + x)));
        let b = 3.9584969228 + x * (21.0996530827 + x * (25.6329561486 + x * (9.5733223454 + x)));
        (-x).exp() / x * a / b
    }
}
/// Mean share of light that enters a surface, over a cone of half-angle `alpha` (Stern 1964).
fn tav(alpha: f64, nr: f64) -> f64 {
    let n2 = nr * nr;
    let (np, nm) = (n2 + 1.0, n2 - 1.0);
    let a = (nr + 1.0).powi(2) / 2.0;
    let k = -nm * nm / 4.0;
    let sa = alpha.to_radians().sin();
    let b1 = if alpha < 90.0 { ((sa * sa - np / 2.0).powi(2) + k).max(0.0).sqrt() } else { 0.0 };
    let b = b1 - (sa * sa - np / 2.0);
    let ts = (k * k / (6.0 * b.powi(3)) + k / b - b / 2.0) - (k * k / (6.0 * a.powi(3)) + k / a - a / 2.0);
    let q = |x: f64| 2.0 * np * x - nm * nm;
    let tp = -2.0 * n2 * (b - a) / (np * np) - 2.0 * n2 * np * (b / a).ln() / (nm * nm)
        + n2 * (1.0 / b - 1.0 / a) / 2.0
        + 16.0 * n2 * n2 * (n2 * n2 + 1.0) * (q(b) / q(a)).ln() / (np.powi(3) * nm * nm)
        + 16.0 * n2.powi(3) * (1.0 / q(b) - 1.0 / q(a)) / np.powi(3);
    (ts + tp) / (2.0 * sa * sa)
}
/// Reflectance, transmittance and surface shine for one wavelength row.
fn plate(c: &Chem, s: &[f32; 7]) -> (f64, f64, f64) {
    let s = s.map(|v| v as f64);
    let n = c.n as f64;
    let k = (c.chl as f64 * s[1] + c.car as f64 * s[2] + c.ant as f64 * s[3] + c.brown as f64 * s[4] + c.water as f64 * s[5] + c.dry as f64 * s[6]) / n;
    let tau = if k > 0.0 { (1.0 - k) * (-k).exp() + k * k * e1(k) } else { 1.0 };
    let (talf, t12) = (tav(40.0, s[0]), tav(90.0, s[0]));
    let t21 = t12 / (s[0] * s[0]);
    let (r12, r21) = (1.0 - t12, 1.0 - t21);
    let den = 1.0 - r21 * r21 * tau * tau;
    let ta = talf * tau * t21 / den;
    let ra = 1.0 - talf + r21 * tau * ta;
    let t = t12 * tau * t21 / den;
    let r = r12 + r21 * tau * t;
    let (rs, ts) = if r + t >= 1.0 {
        let q = t / (t + (1.0 - t) * (n - 1.0));
        (1.0 - q, q)
    } else {
        let d = ((1.0 + r + t) * (1.0 + r - t) * (1.0 - r + t) * (1.0 - r - t)).sqrt();
        let a = (1.0 + r * r - t * t + d) / (2.0 * r);
        let b = ((1.0 - r * r + t * t + d) / (2.0 * t)).powf(n - 1.0);
        let q = a * a * b * b - 1.0;
        (a * (b * b - 1.0) / q, b * (a * a - 1.0) / q)
    };
    let d = 1.0 - rs * r;
    (ra + ta * rs * t / d, ta * ts / d, 1.0 - talf)
}
/// Daylight D65, 400-700 nm in 10 nm steps.
const D65: [f32; 31] = [
    82.75, 91.49, 93.43, 86.68, 104.86, 117.01, 117.81, 114.86, 115.92, 108.81, 109.35, 107.80, 104.79, 107.69, 104.41, 104.05, 100.0, 96.33, 95.79, 88.69, 90.01, 89.60, 87.70, 83.29, 83.70, 80.03, 80.21, 82.28, 78.28,
    69.72, 71.61,
];
/// CIE 1931 observer, fitted by Wyman, Sloan and Shirley 2013.
fn observer(l: f32) -> Vec3 {
    let g = |m: f32, a: f32, b: f32| { let t = (l - m) * if l < m { a } else { b }; (-0.5 * t * t).exp() };
    Vec3::new(
        0.362 * g(442.0, 0.0624, 0.0374) + 1.056 * g(599.8, 0.0264, 0.0323) - 0.065 * g(501.1, 0.0490, 0.0382),
        0.821 * g(568.8, 0.0213, 0.0247) + 0.286 * g(530.9, 0.0613, 0.0322),
        1.217 * g(437.0, 0.0845, 0.0278) + 0.681 * g(459.0, 0.0385, 0.0725),
    )
}
fn to_rgb(x: Vec3) -> Vec3 {
    Vec3::new(3.2406 * x.x - 1.5372 * x.y - 0.4986 * x.z, -0.9689 * x.x + 1.8758 * x.y + 0.0415 * x.z, 0.0557 * x.x - 0.2040 * x.y + 1.0570 * x.z)
}
/// Share of the surface light that rough wax and fine hairs scatter evenly. The rest is a sheen, left to the renderer.
const HAZE: f64 = 0.42;
pub fn leaf(c: &Chem) -> Optics {
    let (mut r, mut t, mut w) = (Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
    for i in 0..31 {
        let (a, b, shine) = plate(c, &absorb(400.0 + 10.0 * i as f32));
        let o = observer(400.0 + 10.0 * i as f32) * D65[i];
        r += o * (a - shine * (1.0 - HAZE)).max(0.0) as f32;
        t += o * b as f32;
        w += o;
    }
    let white = to_rgb(w);
    Optics { reflect: (to_rgb(r) / white).max(Vec3::splat(0.002)), transmit: (to_rgb(t) / white).max(Vec3::splat(0.0005)) }
}

/// Colours for every mix of green and brown a species shows, so textures can look them up per texel.
pub struct Palette {
    grid: Vec<Optics>,
}
const GX: usize = 14;
const GY: usize = 9;
const CHL_MAX: f32 = 80.0;
const BROWN_MAX: f32 = 4.5;
impl Palette {
    pub fn new(base: Chem) -> Palette {
        use rayon::prelude::*;
        let grid = (0..GX * GY)
            .into_par_iter()
            .map(|i| {
                let (x, y) = ((i % GX) as f32 / (GX - 1) as f32, (i / GX) as f32 / (GY - 1) as f32);
                let chl = x * x * CHL_MAX;
                // Ageing leaves lose green first, keep some yellow, then dry out and turn brown.
                leaf(&Chem { chl, car: base.car * (0.25 + 0.75 * (chl / base.chl.max(1.0)).min(1.4)), brown: y * y * BROWN_MAX, n: base.n + 0.7 * (y * 2.0).min(1.0), water: base.water * (1.0 - 0.8 * (y * 2.0).min(1.0)), ..base })
            })
            .collect();
        Palette { grid }
    }
    pub fn at(&self, chl: f32, brown: f32) -> Optics {
        let x = (chl / CHL_MAX).clamp(0.0, 1.0).sqrt() * (GX - 1) as f32;
        let y = (brown / BROWN_MAX).clamp(0.0, 1.0).sqrt() * (GY - 1) as f32;
        let (i, j) = ((x as usize).min(GX - 2), (y as usize).min(GY - 2));
        let (fx, fy) = (x - i as f32, y - j as f32);
        let g = |a: usize, b: usize| self.grid[b * GX + a];
        let m = |f: &dyn Fn(Optics) -> Vec3| f(g(i, j)).lerp(f(g(i + 1, j)), fx).lerp(f(g(i, j + 1)).lerp(f(g(i + 1, j + 1)), fx), fy);
        Optics { reflect: m(&|o| o.reflect), transmit: m(&|o| o.transmit) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const LEAF: Chem = Chem { n: 1.5, chl: 40.0, car: 8.0, ant: 0.0, brown: 0.0, water: 0.012, dry: 0.005 };
    #[test]
    fn no_light_is_made() {
        for chl in [0.0, 1.0, 20.0, 80.0] {
            for brown in [0.0, 1.0, 4.5] {
                for i in 0..31 {
                    let (r, t, shine) = plate(&Chem { chl, brown, ..LEAF }, &absorb(400.0 + 10.0 * i as f32));
                    assert!(r >= shine && t >= 0.0 && r + t <= 1.0 + 1e-6, "chl {chl} brown {brown} band {i}: {r} {t}");
                }
            }
        }
    }
    /// What any spectrometer shows for a healthy leaf: a green peak of a tenth to a fifth, and dark blue and red.
    #[test]
    fn a_healthy_leaf_is_green() {
        let at = |l: f32| plate(&LEAF, &absorb(l)).0;
        assert!((0.10..0.20).contains(&at(550.0)), "{}", at(550.0));
        assert!(at(450.0) < 0.06 && at(675.0) < 0.06);
    }
    #[test]
    fn chemistry_moves_colour_the_right_way() {
        let c = |c: Chem| leaf(&c).reflect;
        let (green, pale, red, dead) = (c(LEAF), c(Chem { chl: 12.0, ..LEAF }), c(Chem { chl: 8.0, ant: 12.0, ..LEAF }), c(Chem { chl: 0.5, car: 1.0, brown: 1.5, ..LEAF }));
        assert!(green.y > green.x && green.x > green.z);
        assert!(pale.y > green.y);
        assert!(red.x > red.y);
        assert!(dead.x > dead.y && dead.y > dead.z);
    }
}
