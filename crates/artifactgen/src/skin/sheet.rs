//! Repeating surfaces with real height, for walls, cliffs and trunks that a game already has.
use super::{Growth, Laying, space::Space, stuff::*};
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
    /// How strong the relief is: 1 natural, 0 flat, 10 the most. Height, normals and occlusion follow it together.
    pub relief: f32,
    /// Only broad shapes and patches, for beyond a hundred metres.
    pub far: bool,
    /// Pixels across. The height follows from `metres`, and is a power of two as well.
    pub texture_size: u32,
}
impl Default for SheetParams {
    fn default() -> Self {
        SheetParams { material: Material::Masonry(Masonry::default()), metres: Vec2::splat(4.0), seed: 1, variant: 0, growth: Growth::default(), relief: 1.0, far: false, texture_size: 2048 }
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
    // Start and span in 64ths, with a gutter on both sides. Keep the
    // widest repeat for the foot where individual plates fill the view.
    const PINE_STRIPS: [(usize, usize); 4] = [(1, 24), (27, 14), (43, 14), (59, 4)];
    pub(crate) fn pine_u(strip: usize, u: f32) -> f32 {
        let (start, width) = Self::PINE_STRIPS[strip];
        (start as f32 + u * width as f32) / 64.0
    }

    pub(crate) fn pine_bark(&self) -> Sheet {
        let clock = Clock::start();
        let n = self.texture_size.clamp(64, 8192).next_power_of_two();
        let strips = [0, 1, 2, 3].map(|i| {
            let metres = Vec2::new(if i == 3 { 0.60 } else { 0.375 }, 1.0);
            bake(&SheetParams { metres, texture_size: n, ..self.clone() }, Layer::PineBark(i))
        });
        let gutter = n as usize / 64;
        let pack = |maps: [&Tex; 4], kind| {
            let mut pixels = Vec::with_capacity(n as usize * n as usize * 4);
            for y in 0..n as usize {
                for map in maps {
                    let width = map.size as usize;
                    let row = &map.mips[0][y * width * 4..(y + 1) * width * 4];
                    pixels.extend_from_slice(&row[(width - gutter) * 4..]);
                    pixels.extend_from_slice(row);
                    pixels.extend_from_slice(&row[..gutter * 4]);
                }
            }
            Tex::new(n, n, kind, pixels)
        };
        let tex = PbrTextures {
            albedo: pack(strips.each_ref().map(|s| &s.tex.albedo), TexKind::Color),
            normal: pack(strips.each_ref().map(|s| &s.tex.normal), TexKind::Normal),
            orm: pack(strips.each_ref().map(|s| &s.tex.orm), TexKind::Linear),
        };
        let mask = pack(strips.each_ref().map(|s| &s.mask), TexKind::Linear);
        let mut heights = Vec::with_capacity(n as usize * n as usize);
        for y in 0..n {
            for strip in &strips {
                let width = strip.height.width as usize;
                for x in 0..width + 2 * gutter {
                    heights.push(strip.height.metres(((x + width - gutter) % width) as u32, y));
                }
            }
        }
        let height = Heights::new(n, n, &heights);
        Sheet { params: self.clone(), tex, mask, height, ms: clock.ms() }
    }

    /// The wide, calm layer that hides repeats: the same material, broad shapes only, on a tile about seven times as large.
    /// Near by, multiply the colour of the near tile by this layer's colour divided by `Sheet::mean`, and add the x and y of
    /// both normals. With `laying` the near tile may stay at any distance. In a plain grid, fade it out from 40 m.
    pub fn broad(&self, texture_size: u32) -> Sheet {
        // Not a whole number, so the two grids never line up.
        bake(&SheetParams { metres: self.metres * 6.7, far: true, variant: 0, seed: self.seed ^ 0x5bd1, texture_size, ..self.clone() }, Layer::Tile)
    }
    /// The wide layer for one surface of known size, such as a whole cliff. It covers all of it once, so it never repeats.
    /// `texture_size` is its width in pixels; the height follows, to the next power of two. `whole` is its width and height in metres.
    pub fn broad_over(&self, whole: Vec2, texture_size: u32) -> Sheet {
        bake(&SheetParams { metres: whole, far: true, variant: 0, seed: self.seed ^ 0x5bd1, texture_size, ..self.clone() }, Layer::Whole)
    }
}
/// What a picture is made for.
#[derive(Clone, Copy, PartialEq)]
enum Layer {
    Tile,
    PineBark(usize),
    /// Used a single time, so its forms need not fit each other at the rims.
    Whole,
    /// The two halves of a `Spread`. Moss is not painted on either: the near tile knows where it can hold, the wide one where it is damp.
    Near,
    Wide,
}
/// A near tile, the wide layer over it, and the rule that lays the tile. Everything a shader needs for one large cliff or wall.
pub struct Spread {
    /// The blue of its `orm` says how well moss can hold on, most of all in joints. See `moss`.
    pub near: Sheet,
    /// Covers the whole surface once. The blue of its `orm` says how damp it is there: at the foot, below ledges, and where water runs.
    pub wide: Sheet,
    pub laying: Laying,
    /// Average colour of the wide layer, linear. Never quite 0, since shaders divide by it.
    pub mean: Vec3,
}
impl SheetParams {
    /// `whole`: width and height of the surface in metres. `metres` stays the size of the near tile: 32 x 32 for a cliff and
    /// 20 x 5 for a wall are good. None where `laying` gives none, or for a size that makes no sense.
    pub fn spread(&self, whole: Vec2, wide_texture: u32) -> Option<Spread> {
        if !(whole.is_finite() && whole.min_element() > 0.0) { return None }
        let laying = self.laying()?;
        let near = bake(self, Layer::Near);
        let wide = bake(&SheetParams { metres: whole, far: true, variant: 0, seed: self.seed ^ 0x5bd1, texture_size: wide_texture, ..self.clone() }, Layer::Wide);
        let (mut sum, mut all) = (Vec3::ZERO, 0.0);
        for c in wide.tex.albedo.mips[0].chunks_exact(4) {
            sum += Vec3::from([0, 1, 2].map(|k| hex((c[k] as u32) << 16).x));
            all += 1.0;
        }
        let mean = divisor(sum / all);
        Some(Spread { near, wide, laying, mean })
    }
}
impl Sheet {
    /// The surface as a mesh with its real relief, standing on y = 0, middle at x = 0, looking to +z. Its normals stay plain,
    /// because the normal map holds the slopes. Made for a wide layer: ledges then catch the light and cast shadows.
    pub fn relief(&self, across: u32, up: u32) -> MeshData {
        let (across, up) = (across.max(1), up.max(1));
        let m = self.params.metres;
        let mut out = MeshData::default();
        let (w, h) = (self.height.width as f32, self.height.height as f32);
        // Each corner takes the mean of the pixels round it, so a steep rim does not turn into saw teeth.
        let half = Vec2::new(w / across as f32, h / up as f32) * 0.5;
        let mean = |uv: Vec2| {
            let at = uv * Vec2::new(w, h);
            let pixel = |v: f32, n: f32| v.clamp(0.0, n - 1.0) as u32;
            let mut s = 0.0;
            for a in [-0.75, -0.25, 0.25, 0.75] { for b in [-0.75, -0.25, 0.25, 0.75] { s += self.height.metres(pixel(at.x + a * half.x, w), pixel(at.y + b * half.y, h)); } }
            s / 16.0
        };
        for j in 0..=up {
            for i in 0..=across {
                let uv = Vec2::new(i as f32 / across as f32, j as f32 / up as f32);
                out.push(Vec3::new((uv.x - 0.5) * m.x, (1.0 - uv.y) * m.y, mean(uv)), Vec3::Z, uv, Vec3::X.extend(1.0), Vec2::new(0.0, 1.0));
            }
        }
        for j in 0..up {
            for i in 0..across {
                let a = j * (across + 1) + i;
                let b = a + across + 1;
                // Split each square along its flatter diagonal.
                let z = |i: u32| out.pos[i as usize].z;
                let flat = (z(b) - z(a + 1)).abs() <= (z(a) - z(b + 1)).abs();
                out.idx.extend(if flat { [a, b, a + 1, a + 1, b, b + 1] } else { [a, b, b + 1, a, b + 1, a + 1] });
            }
        }
        out
    }
    /// Its average colour, linear. Never quite 0, since shaders divide by it.
    pub fn mean(&self) -> Vec3 {
        let m = self.tex.albedo.mips.last().unwrap();
        divisor(Vec3::from([0, 1, 2].map(|k| hex((m[k] as u32) << 16).x)))
    }
}
fn divisor(c: Vec3) -> Vec3 {
    c.max(Vec3::splat(1e-4))
}
pub fn generate_sheet(p: &SheetParams) -> Sheet {
    bake(p, Layer::Tile)
}
fn bake(p: &SheetParams, layer: Layer) -> Sheet {
    let once = matches!(layer, Layer::Whole | Layer::Wide);
    // Sizes and strengths that make no sense go to the nearest that do. `max` first: it also catches what is not a number.
    let p = &SheetParams { material: p.material.tidy(), metres: Vec2::from(p.metres.to_array().map(|m| m.max(0.01).min(1e5))), relief: p.relief.max(0.0).min(10.0), texture_size: p.texture_size.clamp(64, 8192), ..p.clone() };
    let t = Clock::start();
    let w = p.texture_size.next_power_of_two() as usize;
    let h = ((w as f32 * p.metres.y / p.metres.x).log2().round().exp2() as usize).clamp(64, 8192);
    let (w, h) = if let Layer::PineBark(i) = layer { (w * SheetParams::PINE_STRIPS[i].1 / 64, w) } else { (w, h) };
    let px = p.metres / Vec2::new(w as f32, h as f32);
    let least = if p.far { (p.metres.max_element() / 40.0).max(px.x) } else { px.min_element() * 1.6 };
    let s = Space { wrap: Some(p.metres), seed: p.seed, variant: p.variant, least };
    let spot = |x: usize, y: usize| Spot::flat((x as f32 + 0.5) * px.x, p.metres.y - (y as f32 + 0.5) * px.y);
    let mut looks: Vec<Look> = (0..w * h).into_par_iter().map(|o| {
        let q = spot(o % w, o / w);
        if let (Layer::PineBark(strip), Material::Bark(bark)) = (layer, &p.material) {
            bark.pine_at(&s, &q, strip)
        } else { p.material.at(&s, &q) }
    }).collect();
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
            let s = Space { least: px.max_element() * 2.0, wrap: if once { None } else { s.wrap }, ..s.clone() };
            looks.par_iter_mut().zip(&mut high).enumerate().for_each(|(o, (l, h))| {
                let (rise, tint) = cliff.forms(&s, &spot(o % w, o / w));
                *h += rise;
                l.height = *h;
                l.color *= tint;
            });
        }
    }
    if matches!(layer, Layer::PineBark(0..=2)) {
        smooth_steps(&mut high, w, h, px, false);
        for (l, &height) in looks.iter_mut().zip(&high) { l.height = height }
    }
    if let (Material::Cliff(c), false) = (&p.material, p.far) && c.blocky() {
        smooth_steps(&mut high, w, h, px, once);
        // Normals and the height that goes out are made from the looks.
        looks.iter_mut().zip(&high).for_each(|(l, h)| l.height = *h);
    }
    // Before the light is measured, so occlusion and dirt follow.
    let deep = p.relief;
    if deep != 1.0 { looks.iter_mut().zip(&mut high).for_each(|(l, h)| { *h *= deep; l.height = *h; }) }
    if let (Material::Cliff(c), false) = (&p.material, p.far) && let Some(run) = c.streaks(&s, &high, w, h, px, once) {
        looks.par_iter_mut().zip(run).for_each(|(l, r)| { l.color *= Vec3::ONE.lerp(Vec3::new(0.50, 0.48, 0.44), 0.75 * r); });
    }
    // How much the relief looks up. Rows run down the picture.
    let up = |o: usize| { let (x, y) = (o % w, (o / w) as i64); (high[around(y + 1, h, once) * w + x] - high[around(y - 1, h, once) * w + x]) / (2.0 * px.y) };
    // What grows on it is finer than the broad shapes.
    let fine = Space { least: if once { px.max_element() * 2.0 } else { s.least }, ..s.clone() };
    // A block that stands half a metre out hides the sky from a metre away, however fine the picture is.
    let reach = if let Material::Cliff(c) = &p.material && c.kind == crate::rock::RockKind::Limestone && !p.far { 1.0 } else { 0.0 };
    let open = openness(&high, w, h, px, once, reach);
    // A surface that is there once knows its foot and its top. Only moss asks: stains stay as they are on the tile.
    let place = Space { wrap: if once { None } else { s.wrap }, ..fine.clone() };
    let grown: Vec<([f32; 4], f32)> = looks
        .par_iter_mut()
        .enumerate()
        .map(|(o, l)| {
            let q = Spot { open: open[o], ..spot(o % w, o / w) };
            let grip = l.grip;
            let [a, b, c] = p.growth.stain(&fine, &q, l);
            let q = if once && p.growth.moss > 0.0 { let q = Spot { high: q.p.y, ..q }; Spot { drip: Growth::water(&place, &q, p.metres.y), ..q } } else { q };
            let moss = match layer {
                Layer::Near => 0.0,
                Layer::Wide => {
                    let damp = p.growth.damp(&place, &q);
                    // Where moss lives, algae and wet darken the stone around it.
                    l.color *= Vec3::ONE.lerp(Vec3::new(0.60, 0.64, 0.52), 0.8 * smoothstep(0.15, 0.9, damp));
                    l.metal = damp;
                    0.0
                }
                Layer::PineBark(i) if p.growth.moss > 0.25 && i < 3 => {
                    // On a stem, damp follows a sheltered side and the seams
                    // between plates. Even a wet tree has exposed ridges.
                    let side = (std::f32::consts::TAU * q.uv.x / p.metres.x + 0.4).cos();
                    let patch = place.fbm3(q.p, Vec3::new(0.052, 0.13, 1.), 4, 0.65, 234);
                    let hold = 0.56 * grip + 0.27 * side + 0.54 * patch + 0.36 * p.growth.moss;
                    let shelter = smoothstep(0.25, 0.7, p.growth.moss);
                    let cover = lerp(1.0, smoothstep(0.46, 0.74, hold), shelter);
                    let bare = *l;
                    // The same narrow strip wraps the broad flare. Keep
                    // individual shoots short across the grain there.
                    let stretch = Vec2::new(1.0 + 1.5 * shelter, 1.0 - 0.22 * shelter);
                    let shoots = Space { wrap: Some(p.metres * stretch), ..place.clone() };
                    let spot = Spot { p: q.p * stretch.extend(1.), ..q };
                    let moss = p.growth.cushions(&shoots, &spot, l, grip, up(o), deep * lerp(1.0, 0.08, shelter));
                    l.color = bare.color.lerp(l.color, cover);
                    l.height = lerp(bare.height, l.height, cover);
                    l.rough = lerp(bare.rough, l.rough, cover);
                    moss * cover
                }
                _ => p.growth.cushions(&place, &q, l, grip, up(o), deep),
            };
            ([a, b, c, moss], l.height)
        })
        .collect();
    let high: Vec<f32> = grown.iter().map(|g| g.1).collect();
    // Growth sees bare stone. The exported sky mask sees the final cushions as well.
    let open = if deep > 0.0 && grown.iter().any(|g| g.0[3] > 0.0) { openness(&high, w, h, px, once, reach) } else { open };
    let at = |x: i64, y: i64| high[around(y, h, once) * w + around(x, w, once)];
    let (mut al, mut no, mut or, mut ma) = (vec![0u8; w * h * 4], vec![0u8; w * h * 4], vec![0u8; w * h * 4], vec![0u8; w * h * 4]);
    al.par_chunks_mut(4).zip(no.par_chunks_mut(4)).zip(or.par_chunks_mut(4)).zip(ma.par_chunks_mut(4)).enumerate().for_each(|(o, (((al, no), or), ma))| {
        let (x, y) = ((o % w) as i64, (o / w) as i64);
        let l = &looks[o];
        // Rows run down the picture and the green channel points up it.
        let n = Vec3::new((at(x - 1, y) - at(x + 1, y)) / (2.0 * px.x), (at(x, y + 1) - at(x, y - 1)) / (2.0 * px.y), 1.0).normalize() * 0.5 + 0.5;
        al.copy_from_slice(&[to_srgb8(l.color.x), to_srgb8(l.color.y), to_srgb8(l.color.z), 255]);
        no.copy_from_slice(&[to_u8(n.x), to_u8(n.y), to_u8(n.z), 255]);
        let blue = if layer == Layer::Near && p.growth.moss > 0.0 { Growth::hold(&s, &spot(o % w, o / w), l.grip, up(o)) } else { l.metal };
        or.copy_from_slice(&[to_u8(open[o]), to_u8(l.rough), to_u8(blue), 255]);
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
/// An edge steeper than the grid can show turns into a row of teeth. Such spots take the mean of their neighbours.
fn smooth_steps(high: &mut Vec<f32>, w: usize, h: usize, px: Vec2, once: bool) {
    for _ in 0..2 {
        let old = &*high;
        *high = (0..w * h).into_par_iter().map(|o| {
            let (x, y) = ((o % w) as i64, (o / w) as i64);
            let at = |i: i64, j: i64| old[around(y + j, h, once) * w + around(x + i, w, once)];
            let (l, r, u, d, m) = (at(-1, 0), at(1, 0), at(0, -1), at(0, 1), at(0, 0));
            let bend = ((l + r - 2.0 * m).abs() / px.x).max((u + d - 2.0 * m).abs() / px.y);
            let part = smoothstep(0.5, 1.6, bend);
            if part <= 0.0 { return m }
            let mean = 0.25 * m + 0.125 * (l + r + u + d) + 0.0625 * (at(-1, -1) + at(1, -1) + at(-1, 1) + at(1, 1));
            lerp(m, mean, part)
        }).collect();
    }
}
/// Past the rim comes the other side, or the rim itself.
pub(super) fn around(i: i64, n: usize, once: bool) -> usize {
    if once { i.clamp(0, n as i64 - 1) as usize } else { i.rem_euclid(n as i64) as usize }
}
/// Where to look for the horizon from a pixel: how many pixels along and down, and how many metres that is.
/// Eight directions, each from near to far: steps that double up to 64 pixels, or to `reach` metres if that is more. A reach also
/// looks at its very end, and nowhere further than half the tile.
fn horizon(w: usize, h: usize, px: Vec2, reach: f32, turn: f32) -> [Vec<(i64, i64, f32)>; 8] {
    std::array::from_fn(|k| {
        let d = Vec2::from_angle((k as f32 + turn) * std::f32::consts::FRAC_PI_4);
        // In pixels, and the two sides of a pixel may differ.
        let half = (w as f32 * 0.5 / d.x.abs().max(1e-6)).min(h as f32 * 0.5 / d.y.abs().max(1e-6));
        let end = (reach / (d * px).length()).min(half);
        let most = if reach > 0.0 { half } else { f32::MAX };
        let far = (0..16).map(|k| (k as f32).exp2()).filter(|f| (*f <= 64.0 || *f < end) && *f <= most).chain((reach > 0.0).then_some(end));
        let mut to: Vec<(i64, i64)> = far.map(|f| ((d.x * f).round() as i64, (d.y * f).round() as i64)).filter(|o| *o != (0, 0)).collect();
        to.sort_by_key(|(i, j)| i * i + j * j);
        to.dedup();
        to.into_iter().map(|(i, j)| (i, j, (Vec2::new(i as f32, j as f32) * px).length())).collect()
    })
}
/// How much of the sky each spot sees: the horizon in eight directions, turned a little for every other pixel.
fn openness(high: &[f32], w: usize, h: usize, px: Vec2, once: bool, reach: f32) -> Vec<f32> {
    let ways = [0.0, 0.5].map(|turn| horizon(w, h, px, reach, turn));
    let most = ways.iter().flatten().flatten().fold((0, 0), |m, o| (m.0.max(o.0.abs()), m.1.max(o.1.abs())));
    (0..w * h)
        .into_par_iter()
        .map(|o| {
            let (x, y) = ((o % w) as i64, (o / w) as i64);
            // Most spots never look past the rim.
            let inside = x >= most.0 && x + most.0 < w as i64 && y >= most.1 && y + most.1 < h as i64;
            let mut lost = 0.0;
            for way in &ways[((x + y) & 1) as usize] {
                let mut up = 0f32;
                for &(i, j, long) in way {
                    let q = if inside { high[(o as i64 + j * w as i64 + i) as usize] } else { high[around(y + j, h, once) * w + around(x + i, w, once)] };
                    up = up.max((q - high[o]) / long);
                }
                // The share of light cut off by a horizon at this slope.
                lost += up * up / (1.0 + up * up);
            }
            1.0 - lost / 8.0
        })
        .collect()
}

/// How it was worked out before there were tables. The bytes must stay.
#[cfg(test)]
fn openness_before(high: &[f32], w: usize, h: usize, px: Vec2, once: bool) -> Vec<f32> {
    let far: Vec<f32> = (0..7).map(|k| (k as f32).exp2()).collect();
    (0..w * h)
        .into_par_iter()
        .map(|o| {
            let (x, y) = ((o % w) as i64, (o / w) as i64);
            let mut lost = 0.0;
            for k in 0..8 {
                let d = Vec2::from_angle((k as f32 + 0.5 * ((x + y) & 1) as f32) * std::f32::consts::FRAC_PI_4);
                let mut up = 0f32;
                for &f in &far {
                    let (i, j) = ((d.x * f).round() as i64, (d.y * f).round() as i64);
                    if i == 0 && j == 0 { continue }
                    let q = high[around(y + j, h, once) * w + around(x + i, w, once)];
                    up = up.max((q - high[o]) / (Vec2::new(i as f32, j as f32) * px).length());
                }
                // The share of light cut off by a horizon at this slope.
                lost += up * up / (1.0 + up * up);
            }
            1.0 - lost / 8.0
        })
        .collect()
}

#[test]
fn tables_leave_the_sky_mask_alone() {
    for (w, h) in [(256usize, 256usize), (300, 90)] {
        let high: Vec<f32> = (0..w * h).map(|o| unit(hash_u32(o as u32 ^ 0x51)) * 0.1).collect();
        for once in [false, true] {
            let px = Vec2::new(0.01, 0.013);
            let bits = |v: Vec<f32>| v.into_iter().map(f32::to_bits).collect::<Vec<_>>();
            assert!(bits(openness(&high, w, h, px, once, 0.0)) == bits(openness_before(&high, w, h, px, once)), "{w} by {h}, once {once}");
        }
    }
}
/// A strip of rock that stands a metre away takes sky, whatever the tile and the picture measure, and across the border too.
#[test]
fn occlusion_reaches_a_metre() {
    for (long, wide) in [(16.0, 16.0), (18.0, 18.0), (18.0, 9.0), (18.0, 6.5), (9.0, 18.0)] {
        // As `bake` picks them, so pixels are not always square.
        for w in [1024usize, 2048] {
            let h = (w as f32 * wide / long).log2().round().exp2() as usize;
            let px = Vec2::new(long / w as f32, wide / h as f32);
            for upright in [true, false] {
                let (n, size) = if upright { (w, px.x) } else { (h, px.y) };
                for (once, middle) in [(false, 0.0), (false, 4.0), (true, 4.0)] {
                    // Metres past the middle of the strip, the short way round.
                    let to = |o: usize| { let d = (if upright { o % w } else { o / w }) as f32 * size - middle; d - (d / (n as f32 * size)).round() * n as f32 * size };
                    let high: Vec<f32> = (0..w * h).map(|o| if to(o).abs() < 0.2 { 0.5 } else { 0.0 }).collect();
                    let open = openness(&high, w, h, px, once, 1.0);
                    let least = |a: f32, b: f32| (0..w * h).filter(|o| (a..b).contains(&to(*o).abs())).map(|o| 1.0 - open[o]).fold((1f32, 0f32), |m, v| (m.0.min(v), m.1.max(v)));
                    let what = format!("{long} by {wide} m, {w} by {h}, upright {upright}, once {once}, strip at {middle}");
                    assert!(least(0.97, 1.03).0 > 0.01, "{what}: no shade a metre away");
                    // 64 pixels are always looked at, and they may be more than a metre.
                    let past = (64.0 * px.max_element()).max(1.0) + 0.25;
                    if past < 3.0 { assert!(least(past, 3.5).1 == 0.0, "{what}: shade from too far away") }
                }
            }
        }
    }
}
/// A ridge a few centimetres wide, a metre away on the other side of the border. A picture that does not repeat must not see it.
#[test]
fn occlusion_finds_a_narrow_ridge_past_every_border() {
    for (metres, n) in [(16.0f32, 1024usize), (18.0, 1024), (18.0, 2048), (30.0, 1024), (9.0, 256)] {
        let px = Vec2::splat(metres / n as f32);
        // Pixels to a metre, and the ridge one pixel to each side of it.
        let long = (1.0 / px.x).round() as usize;
        for upright in [true, false] {
            for low in [true, false] {
                // Standing 10 pixels from the border and looking across it.
                let stand = if low { 10 } else { n - 11 };
                let ridge = if low { stand + n - long } else { stand + long - n };
                let high: Vec<f32> = (0..n * n).map(|o| if (if upright { o % n } else { o / n }).abs_diff(ridge) <= 1 { 0.5 } else { 0.0 }).collect();
                let shade = |once: bool| {
                    let open = openness(&high, n, n, px, once, 1.0);
                    // Every other pixel looks straight along the rows and columns. The rest look past at an angle.
                    (0..n).filter(|k| (k + stand) % 2 == 0).map(|k| 1.0 - open[if upright { k * n + stand } else { stand * n + k }]).fold(1f32, f32::min)
                };
                let what = format!("{metres} m, {n} pixels, upright {upright}, low {low}");
                assert!(shade(false) > 0.01, "{what}: the ridge is not seen");
                assert!(shade(true) == 0.0, "{what}: seen across a border that is an end");
            }
        }
    }
}
#[test]
fn horizon_steps_are_sound() {
    for (w, h, metres) in [(64usize, 64usize, 2.0f32), (64, 64, 18.0), (1024, 512, 18.0), (2048, 2048, 16.0), (32, 256, 1.0)] {
        let px = Vec2::new(metres / w as f32, metres / h as f32);
        for turn in [0.0, 0.5] {
            for way in horizon(w, h, px, 1.0, turn) {
                assert!(!way.is_empty() && way.windows(2).all(|s| s[0].2 < s[1].2), "steps that repeat or go back: {way:?}");
                assert!(way.iter().all(|s| s.0.unsigned_abs() as usize <= w / 2 && s.1.unsigned_abs() as usize <= h / 2), "past half the tile: {way:?}");
            }
        }
    }
}
/// Under thick moss, relief and sky must not reach the colour: the bake itself is asked, so a shadow laid on afterwards shows too.
#[test]
fn sheet_moss_colour_knows_no_relief_and_no_sky() {
    let bake = |relief: f32| generate_sheet(&SheetParams { metres: Vec2::splat(1.0), texture_size: 256, relief, growth: Growth { moss: 1.0, ..Growth::NONE }, ..Default::default() });
    let (a, b) = (bake(0.4), bake(2.0));
    let at = |t: &Tex, o: usize| [t.mips[0][o * 4], t.mips[0][o * 4 + 1], t.mips[0][o * 4 + 2], t.mips[0][o * 4 + 3]];
    let (mut same, mut shaded) = (0, 0);
    for o in 0..256 * 256 {
        // Both wholly under moss, so nothing of the stone shows.
        if at(&a.mask, o)[3] < 255 || at(&b.mask, o)[3] < 255 { continue }
        assert_eq!(at(&a.tex.albedo, o), at(&b.tex.albedo, o), "pixel {o}");
        same += 1;
        shaded += (at(&a.tex.orm, o)[0].abs_diff(at(&b.tex.orm, o)[0]) > 12) as usize;
    }
    assert!(same > 3000 && shaded > 1000, "{same} pixels under moss, {shaded} with another sky");
}
#[test]
fn pigment_sky_mask_follows_grown_height() {
    let p = SheetParams { metres: Vec2::splat(0.6), texture_size: 128, growth: Growth { moss: 1.0, ..Growth::NONE }, ..Default::default() };
    let sheet = generate_sheet(&p);
    let bare = generate_sheet(&SheetParams { growth: Growth::NONE, ..p });
    let red = |s: &Sheet| s.tex.orm.mips[0].iter().step_by(4).copied().collect::<Vec<_>>();
    assert!(red(&sheet) != red(&bare));
    let heights: Vec<_> = (0..128*128).map(|i| sheet.height.metres(i%128, i/128)).collect();
    for (a, b) in red(&sheet).into_iter().zip(openness(&heights, 128, 128, p.metres / 128.0, false, 0.0)) {
        assert!(a.abs_diff(to_u8(b)) <= 1);
    }
}
