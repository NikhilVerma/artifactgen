//! Repeating surfaces with real height, for walls, cliffs and trunks that a game already has.
use super::{Growth, space::Space, stuff::*};
use crate::mesh::*;
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SheetParams {
    pub material: Material,
    /// Width and height that one tile covers. For bark: round the trunk, and up it.
    pub metres: Vec2,
    pub seed: u32,
    /// Tiles with the same seed and another variant fit each other on every side, in any order.
    pub variant: u32,
    pub growth: Growth,
    /// Only broad shapes and patches, for beyond a hundred metres.
    pub far: bool,
    /// Pixels across. The height follows from `metres`, and is a power of two as well.
    pub texture_size: u32,
}
impl Default for SheetParams {
    fn default() -> Self {
        SheetParams { material: Material::Masonry(Masonry::default()), metres: Vec2::splat(4.0), seed: 1, variant: 0, growth: Growth::default(), far: false, texture_size: 2048 }
    }
}
/// Height in real metres, sixteen bits a pixel.
#[derive(Clone)]
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Heights {
    pub width: u32,
    pub height: u32,
    /// Metres at 0 and at 65535.
    pub low: f32,
    pub high: f32,
    pub data: Vec<u16>,
}
impl Heights {
    pub(super) fn new(width: u32, height: u32, h: &[f32]) -> Heights {
        let (low, high) = h.iter().filter(|v| v.is_finite()).fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
        let (low, high) = if low < high { (low, high) } else { (0.0, 1e-6) };
        Heights { width, height, low, high, data: h.iter().map(|v| if v.is_finite() { ((v - low) / (high - low) * 65535.0 + 0.5) as u16 } else { 0 }).collect() }
    }
    pub fn metres(&self, x: u32, y: u32) -> f32 {
        lerp(self.low, self.high, self.data[(y % self.height * self.width + x % self.width) as usize] as f32 / 65535.0)
    }
    /// The same as a grey texture, for engines that want eight bits.
    pub fn tex(&self) -> Tex {
        Tex::new(self.width, self.height, TexKind::Linear, self.data.iter().flat_map(|v| { let b = (v >> 8) as u8; [b, b, b, 255] }).collect())
    }
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct Sheet {
    pub params: SheetParams,
    pub tex: PbrTextures,
    pub height: Heights,
    /// Red: joints, cracks and furrows. Green: dirt. Blue: water stains. Alpha: moss.
    pub mask: Tex,
    pub ms: f32,
}

impl SheetParams {
    /// The wide, calm layer that hides repeats: the same material, broad shapes only, on a tile about seven times as large.
    /// Near by, multiply the colour of the near tile by this layer's colour divided by `Sheet::mean`, and add the x and y of
    /// both normals. With `laying` the near tile may stay at any distance. In a plain grid, fade it out from 40 m.
    pub fn broad(&self, texture_size: u32) -> Sheet {
        // Not a whole number, so the two grids never line up.
        self.broad_over(self.metres * 6.7, texture_size)
    }
    /// The wide layer for one surface of known size, such as a whole cliff. It covers all of it once, so it never repeats, and
    /// costs no more than `broad`. `whole` is its width and height in metres.
    pub fn broad_over(&self, whole: Vec2, texture_size: u32) -> Sheet {
        generate_sheet(&SheetParams { metres: whole, far: true, variant: 0, seed: self.seed ^ 0x5bd1, texture_size, ..self.clone() })
    }
}
impl Sheet {
    /// Its average colour, linear.
    pub fn mean(&self) -> Vec3 {
        let m = self.tex.albedo.mips.last().unwrap();
        Vec3::from([0, 1, 2].map(|k| hex((m[k] as u32) << 16).x))
    }
}
pub fn generate_sheet(p: &SheetParams) -> Sheet {
    let t = Clock::start();
    let w = p.texture_size.next_power_of_two().clamp(64, 8192) as usize;
    let h = ((w as f32 * p.metres.y / p.metres.x).log2().round().exp2() as usize).clamp(64, 8192);
    let px = p.metres / Vec2::new(w as f32, h as f32);
    let least = if p.far { (p.metres.max_element() / 40.0).max(px.x) } else { px.min_element() * 1.6 };
    let s = Space { wrap: Some(p.metres), seed: p.seed, variant: p.variant, least };
    let spot = |x: usize, y: usize| Spot::flat((x as f32 + 0.5) * px.x, p.metres.y - (y as f32 + 0.5) * px.y);
    let mut looks: Vec<Look> = (0..w * h).into_par_iter().map(|o| p.material.at(&s, &spot(o % w, o / w))).collect();
    let mut high: Vec<f32> = looks.par_iter().map(|l| l.height).collect();
    if p.far {
        soften(&mut high, w, h, (least * 0.5 / px.x) as usize);
        let mut c: Vec<Vec3> = looks.iter().map(|l| l.color).collect();
        for k in 0..3 {
            let mut one: Vec<f32> = c.iter().map(|c| c[k]).collect();
            soften(&mut one, w, h, (least * 0.25 / px.x) as usize);
            c.iter_mut().zip(one).for_each(|(c, v)| c[k] = v);
        }
        looks.iter_mut().zip(&c).zip(&high).for_each(|((l, c), h)| { l.color = *c; l.height = *h; });
        if let Material::Cliff(cliff) = &p.material {
            // Big forms keep their edges, or a cliff turns to fog from afar.
            let s = Space { least: px.max_element() * 2.0, ..s.clone() };
            looks.par_iter_mut().zip(&mut high).enumerate().for_each(|(o, (l, h))| {
                let (rise, tint) = cliff.forms(&s, &spot(o % w, o / w));
                *h += rise;
                l.height = *h;
                l.color *= tint;
            });
        }
    }
    let open = openness(&high, w, h, px);
    let grown: Vec<([f32; 4], f32)> = looks
        .par_iter_mut()
        .enumerate()
        .map(|(o, l)| {
            let q = Spot { open: open[o], ..spot(o % w, o / w) };
            let m = p.growth.dress(&s, &q, l);
            (m, l.height)
        })
        .collect();
    let high: Vec<f32> = grown.iter().map(|g| g.1).collect();
    let at = |x: i64, y: i64| high[y.rem_euclid(h as i64) as usize * w + x.rem_euclid(w as i64) as usize];
    let (mut al, mut no, mut or, mut ma) = (vec![0u8; w * h * 4], vec![0u8; w * h * 4], vec![0u8; w * h * 4], vec![0u8; w * h * 4]);
    al.par_chunks_mut(4).zip(no.par_chunks_mut(4)).zip(or.par_chunks_mut(4)).zip(ma.par_chunks_mut(4)).enumerate().for_each(|(o, (((al, no), or), ma))| {
        let (x, y) = ((o % w) as i64, (o / w) as i64);
        let l = &looks[o];
        // Rows run down the picture and the green channel points up it.
        let n = Vec3::new((at(x - 1, y) - at(x + 1, y)) / (2.0 * px.x), (at(x, y + 1) - at(x, y - 1)) / (2.0 * px.y), 1.0).normalize() * 0.5 + 0.5;
        al.copy_from_slice(&[to_srgb8(l.color.x), to_srgb8(l.color.y), to_srgb8(l.color.z), 255]);
        no.copy_from_slice(&[to_u8(n.x), to_u8(n.y), to_u8(n.z), 255]);
        or.copy_from_slice(&[to_u8(open[o]), to_u8(l.rough), to_u8(l.metal), 255]);
        ma.copy_from_slice(&grown[o].0.map(to_u8));
    });
    let (tw, th) = (w as u32, h as u32);
    let tex = PbrTextures { albedo: Tex::new(tw, th, TexKind::Color, al), normal: Tex::new(tw, th, TexKind::Normal, no), orm: Tex::new(tw, th, TexKind::Linear, or) };
    Sheet { params: p.clone(), tex, height: Heights::new(tw, th, &high), mask: Tex::new(tw, th, TexKind::Linear, ma), ms: t.ms() }
}
/// Three box blurs that wrap: close to a bell curve.
fn soften(v: &mut [f32], w: usize, h: usize, r: usize) {
    if r == 0 {
        return;
    }
    let r = r.min(w / 3).min(h / 3);
    let line = |src: &[f32]| -> Vec<f32> {
        let n = src.len();
        let mut s: f32 = (0..=2 * r).map(|i| src[(n + i - r) % n]).sum();
        (0..n).map(|i| { let o = s / (2 * r + 1) as f32; s += src[(i + r + 1) % n] - src[(n + i - r) % n]; o }).collect()
    };
    for _ in 0..3 {
        v.par_chunks_mut(w).for_each(|row| { let o = line(row); row.copy_from_slice(&o); });
        let cols: Vec<Vec<f32>> = (0..w).into_par_iter().map(|x| line(&(0..h).map(|y| v[y * w + x]).collect::<Vec<_>>())).collect();
        v.par_chunks_mut(w).enumerate().for_each(|(y, row)| row.iter_mut().enumerate().for_each(|(x, o)| *o = cols[x][y]));
    }
}
/// How much of the sky each spot sees: looks for the horizon in eight directions.
fn openness(high: &[f32], w: usize, h: usize, px: Vec2) -> Vec<f32> {
    const FAR: [f32; 7] = [1.0, 2.0, 4.0, 8.0, 16.0, 32.0, 64.0];
    (0..w * h)
        .into_par_iter()
        .map(|o| {
            let (x, y) = ((o % w) as i64, (o / w) as i64);
            let mut lost = 0.0;
            for k in 0..8 {
                let d = Vec2::from_angle((k as f32 + 0.5 * ((x + y) & 1) as f32) * std::f32::consts::FRAC_PI_4);
                let mut up = 0f32;
                for f in FAR {
                    let (i, j) = ((d.x * f).round() as i64, (d.y * f).round() as i64);
                    if i == 0 && j == 0 { continue }
                    let q = high[(y + j).rem_euclid(h as i64) as usize * w + (x + i).rem_euclid(w as i64) as usize];
                    up = up.max((q - high[o]) / (Vec2::new(i as f32, j as f32) * px).length());
                }
                // The share of light cut off by a horizon at this slope.
                lost += up * up / (1.0 + up * up);
            }
            1.0 - lost / 8.0
        })
        .collect()
}
