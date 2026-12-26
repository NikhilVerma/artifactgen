//! Real skies from .hdr panoramas. A panorama alone gives soft, weak sunlight without shadows, so the sun is taken
//! out of the picture and handed back as a proper light with the same colour and strength.
use crate::sky::cubemap;
use bevy::prelude::*;
use rayon::prelude::*;
use std::f32::consts::{PI, TAU};
use std::path::Path;

pub struct Hdri {
    w: usize,
    h: usize,
    /// Scaled so that the ground gets about as much light as on a sunny day. Thousands of cd/m2.
    px: Vec<Vec3>,
    /// Direction to the sun, its colour, and its strength in lux. None under cloud, in deep shade and at night.
    pub sun: Option<(Vec3, Color, f32)>,
    /// Mean light around the horizon, for fog.
    pub rim: Vec3,
}
fn lum(c: Vec3) -> f32 {
    c.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}
impl Hdri {
    pub fn load(path: &Path) -> Result<Hdri, String> {
        let b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Self::from_bytes(&b).map_err(|e| format!("{}: {e}", path.display()))
    }
    /// Reads a panorama that is already in memory.
    pub fn from_bytes(b: &[u8]) -> Result<Hdri, String> {
        let (w, h, mut px) = decode(b).ok_or("not a Radiance .hdr file")?;
        let area = |y: usize| (TAU / w as f32) * (PI / h as f32) * ((y as f32 + 0.5) / h as f32 * PI).sin();
        let dir = |i: usize| Self::dir((i % w) as f32 + 0.5, (i / w) as f32 + 0.5, w, h);
        // The sun is the brightest spot in the upper half.
        let top = (0..w * h / 2).max_by(|a, b| lum(px[*a]).total_cmp(&lum(px[*b]))).ok_or("empty picture")?;
        let peak = dir(top);
        let (mut ring, mut rw) = (Vec3::ZERO, 0.0);
        let mut near = vec![];
        for i in 0..w * h {
            let a = dir(i).dot(peak).clamp(-1.0, 1.0).acos().to_degrees();
            if a < 5.0 {
                near.push(i);
            } else if a < 9.0 {
                ring += px[i] * area(i / w);
                rw += area(i / w);
            }
        }
        let around = ring / rw.max(1e-6);
        let (mut glow, mut mid) = (Vec3::ZERO, Vec3::ZERO);
        for &i in &near {
            let more = (px[i] - around * 1.5).max(Vec3::ZERO) * area(i / w);
            glow += more;
            mid += dir(i) * lum(more);
        }
        let at = mid.normalize_or(peak);
        let sky: f32 = (0..w * h / 2).map(|i| lum(px[i]) * dir(i).y.max(0.0) * area(i / w)).sum();
        // Under cloud the bright patch is only cloud. It stays in the picture.
        let real = lum(glow) > 0.5 * (sky - lum(glow) * at.y).max(1e-6) && at.y > 0.01;
        if real {
            for &i in &near {
                px[i] = px[i].min(around * 1.5);
            }
        }
        let rest = if real { sky - lum(glow) * at.y } else { sky };
        // A camera adapts. Every sky is set to give the ground a sunny day's light; the exposure knob does the rest.
        let scale = 100.0 / (rest + if real { lum(glow) * at.y.max(0.35) } else { 0.0 }).max(1e-6);
        px.par_iter_mut().for_each(|c| *c *= scale);
        let sun = real.then(|| {
            let e = glow * scale * 1000.0;
            let m = e.max_element();
            (at, Color::linear_rgb(e.x / m, e.y / m, e.z / m), m)
        });
        let (a, b) = (h * 45 / 100, h * 49 / 100);
        let rim = px[a * w..b * w].iter().map(|c| c.min(Vec3::splat(40.0))).sum::<Vec3>() / ((b - a) * w) as f32;
        Ok(Hdri { w, h, px, sun, rim })
    }
    fn dir(x: f32, y: f32, w: usize, h: usize) -> Vec3 {
        let (a, t) = (x / w as f32 * TAU, y / h as f32 * PI);
        Vec3::new(t.sin() * a.sin(), t.cos(), -t.sin() * a.cos())
    }
    /// Light from direction `d`, in thousands of cd/m2.
    pub fn radiance(&self, d: Vec3) -> Vec3 {
        let u = d.x.atan2(-d.z).rem_euclid(TAU) / TAU * self.w as f32 - 0.5;
        let v = (d.y.clamp(-1.0, 1.0).acos() / PI * self.h as f32 - 0.5).clamp(0.0, self.h as f32 - 1.001);
        let (x, y) = (u.floor(), v.floor());
        let g = |i: f32, j: f32| self.px[(j as usize).min(self.h - 1) * self.w + (i as i64).rem_euclid(self.w as i64) as usize];
        g(x, y).lerp(g(x + 1.0, y), u - x).lerp(g(x, y + 1.0).lerp(g(x + 1.0, y + 1.0), u - x), v - y)
    }
    /// `turn` spins the whole world around, in degrees.
    pub fn cubemap(&self, size: u32, turn: f32) -> Image {
        let q = Quat::from_rotation_y(-turn.to_radians());
        // Stars in a brightened night are too bright for the texture format, and turn into specks on every surface.
        cubemap(size, |d| { let c = self.radiance(q * d); c * (400.0 / c.max_element().max(400.0)) })
    }
    /// The sun after the same turn.
    pub fn sun_dir(&self, turn: f32) -> Option<Vec3> {
        self.sun.map(|s| Quat::from_rotation_y(turn.to_radians()) * s.0)
    }
}

/// Radiance RGBE, plain or run-length coded.
fn decode(b: &[u8]) -> Option<(usize, usize, Vec<Vec3>)> {
    let mut at = 0;
    let mut line = || {
        let e = b[at..].iter().position(|c| *c == b'\n')?;
        let s = std::str::from_utf8(&b[at..at + e]).ok()?.trim().to_string();
        at += e + 1;
        Some(s)
    };
    if !line()?.starts_with("#?") {
        return None;
    }
    while !line()?.is_empty() {}
    let size = line()?;
    let s: Vec<&str> = size.split_whitespace().collect();
    if s.len() != 4 || s[0] != "-Y" || s[2] != "+X" {
        return None;
    }
    let (h, w): (usize, usize) = (s[1].parse().ok()?, s[3].parse().ok()?);
    if w == 0 || h < 2 || w > 32768 || h > 16384 {
        return None;
    }
    let mut out = Vec::with_capacity(w * h);
    let mut row = vec![0u8; w * 4];
    for _ in 0..h {
        let head = b.get(at..at + 4)?;
        if head[0] == 2 && head[1] == 2 && (head[2] as usize) << 8 | head[3] as usize == w {
            at += 4;
            for k in 0..4 {
                let mut x = 0;
                while x < w {
                    let n = *b.get(at)? as usize;
                    at += 1;
                    let run = if n > 128 { n - 128 } else { n };
                    if run == 0 || x + run > w {
                        return None;
                    }
                    for i in 0..run {
                        row[(x + i) * 4 + k] = *b.get(if n > 128 { at } else { at + i })?;
                    }
                    at += if n > 128 { 1 } else { run };
                    x += run;
                }
            }
        } else {
            row.copy_from_slice(b.get(at..at + w * 4)?);
            at += w * 4;
        }
        out.extend(row.chunks_exact(4).map(|p| if p[3] == 0 { Vec3::ZERO } else { Vec3::new(p[0] as f32, p[1] as f32, p[2] as f32) * 2f32.powi(p[3] as i32 - 136) }));
    }
    Some((w, h, out))
}
#[cfg(test)]
mod tests {
    use super::*;
    /// A small sun in a flat sky must come out as a light, in the right place, and leave the sky.
    #[test]
    fn finds_the_sun() {
        let (w, h) = (256usize, 128usize);
        let mut b = format!("#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {h} +X {w}\n").into_bytes();
        for y in 0..h {
            for x in 0..w {
                b.extend(if (30..32).contains(&y) && (100..102).contains(&x) { [128, 128, 100, 143] } else { [128, 128, 128, 128] });
            }
        }
        let f = std::env::temp_dir().join("artifactgen_sun_test.hdr");
        std::fs::write(&f, &b).unwrap();
        let s = Hdri::load(&f).unwrap();
        std::fs::remove_file(&f).ok();
        let (d, _, lux) = s.sun.expect("sun");
        assert!(d.dot(Hdri::dir(101.0, 31.0, w, h)) > 0.999 && lux > 10_000.0);
        assert!(s.radiance(d).max_element() < 100.0);
        let t = s.sun_dir(90.0).unwrap();
        assert!((t.y - d.y).abs() < 1e-4 && t.dot(d) < 0.9);
    }
}
