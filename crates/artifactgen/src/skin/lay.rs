//! Lays one tile over a large surface without a grid. Each band of the surface takes its own shift out of the tile, so nothing
//! returns at a fixed distance. Beds and courses run level, so a border between two bands looks like one more of them.
use super::{SheetParams, stuff::*};
use crate::util::*;
use glam::{Vec2, Vec3, Vec4};
use serde::{Deserialize, Serialize};

/// The same sums for a shader. `examples/repeats.rs` runs them in Rust.
pub const LAY_WGSL: &str = include_str!("lay.wgsl");

/// All in metres. Hand it to the shader as two `vec4`, see [`Laying::uniform`].
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Laying {
    /// What the tile covers.
    pub metres: Vec2,
    /// Height of a band.
    pub band: f32,
    /// How far to go along a band before it takes another shift. 0: only where the tile ends, so no stone is ever cut.
    pub patch: f32,
    /// Height of one band in the tile, when shifts up and down must be whole bands. 0: any shift will do.
    pub step: f32,
    /// Width of one stone where stones lie in a regular bond, such as brick: shifts along are whole stones. 0: any shift.
    pub stone: f32,
    /// Half the width in which two pieces meet. 0 for a plain cut along a joint.
    pub blend: f32,
    /// How steeply the bands run, in metres down for each metre along. 0 for level beds. Slate is laid along its splits.
    pub tilt: f32,
    /// How far each piece of a band may move up or down on its own, in metres. Only where `patch` is above 0.
    #[serde(default)]
    pub slip: f32,
    /// How far the bands bend up and down. For rubble: how far the joint between two bands strays.
    pub fold: f32,
}
/// One place to read the tile, and how much it counts.
#[derive(Clone, Copy, Debug)]
pub struct Tap {
    pub uv: Vec2,
    pub weight: f32,
}
impl SheetParams {
    /// How to lay this tile over something large. None for materials that must keep their order, such as roofs and roads, and for
    /// tiles too small to give two bands different stones: a wall tile needs two bands, about a metre each for rubble.
    pub fn laying(&self) -> Option<Laying> {
        let m = self.metres;
        let good = |v: f32| v.is_finite() && v > 0.0;
        if !(good(m.x) && good(m.y)) { return None }
        if let Material::Cliff(Cliff { block, .. }) = &self.material && !good(*block) { return None }
        if let Material::Masonry(k) = &self.material && !(good(k.block.x) && good(k.block.y)) { return None }
        let lay = match &self.material {
            Material::Cliff(c) => {
                let (band, patch) = ((c.block * 2.2).min(m.y * 0.5), if c.slant(Some(m)) > 0.0 { m.x * 0.5 } else { (c.block * 4.0).min(m.x * 0.5) });
                // Two borders may lie 0.4 of a band apart, so half of that is all the room a blend has.
                Laying { metres: m, band, patch, step: 0.0, stone: 0.0, slip: if c.blocky() { m.y } else { 0.0 }, tilt: c.slant(Some(m)), blend: (c.block * if c.slant(Some(m)) > 0.0 { 0.07 } else { 0.16 }).min(band.min(patch) * 0.2), fold: c.block * 0.22 }
            }
            Material::Masonry(k) => {
                let bands = k.bands(m);
                let (stone, fold) = match k.style {
                    Style::Brick | Style::Ashlar => (m.x / (m.x / k.block.x).round().max(1.0), 0.0),
                    // The line repeats after so many metres, so shifts keep it in place.
                    _ => k.wander(m).unwrap_or((0.0, 0.0)),
                };
                Laying { metres: m, stone, band: m.y / bands as f32, patch: 0.0, step: m.y / bands as f32, slip: 0.0, tilt: 0.0, blend: 0.0, fold }
            }
            _ => return None,
        };
        // Bands that can only repeat themselves hide nothing. More than some thousands no longer count safely in 32 bits.
        (m.y / lay.band < 1e4 && m.x / lay.patch.max(lay.stone).max(1e-3 * m.x) < 1e4 && (lay.step == 0.0 || (m.y / lay.band > 1.5 && (lay.stone == 0.0 || m.x / lay.stone > 1.5)))).then_some(lay)
    }
}
/// Cuts a line into uneven pieces: ours, the nearest other one, and how much that one counts here.
fn split(x: f32, len: f32, blend: f32, salt: i32) -> (i32, i32, f32) {
    let edge = |i: i32| if blend > 0.0 { (i as f32 + 0.6 * (unit(hash3(i, salt, 1, 0)) - 0.5)) * len } else { i as f32 * len };
    // Far beyond any world, so the count always fits.
    let mut i = (x / len).floor().clamp(-1e9, 1e9) as i32;
    if x < edge(i) { i -= 1 } else if x >= edge(i + 1) { i += 1 }
    let (a, b) = (x - edge(i), edge(i + 1) - x);
    (i, if a < b { i - 1 } else { i + 1 }, if blend > 0.0 { 0.5 * (1.0 - a.min(b) / blend.max(1e-6)).max(0.0) } else { 0.0 })
}
impl Laying {
    /// The slip that counts, here and in the shader. Below zero or without an end it means none.
    fn slips(&self) -> f32 {
        if self.slip.is_finite() { self.slip.max(0.0) } else { 0.0 }
    }
    pub fn uniform(&self) -> [Vec4; 2] {
        [Vec4::new(self.metres.x, self.metres.y, self.band, self.patch), Vec4::new(if self.patch > 0.0 { self.slips() } else { self.step }, if self.patch > 0.0 { self.tilt } else { self.stone }, self.blend, self.fold)]
    }
    fn along(&self, row: i32, piece: i32) -> f32 {
        let x = unit(hash3(row, piece, 3, 0)) * self.metres.x;
        if self.stone > 0.0 { (x / self.stone).floor() * self.stone } else { x }
    }
    /// The place in the bent bands, and how much its depth changes for a metre along the surface and a metre down it. It has no
    /// jumps: take the slopes for the mip level from here.
    pub fn place(&self, at: Vec2) -> (Vec2, Vec2) {
        if self.patch <= 0.0 { return (at, Vec2::ZERO) }
        let (a, b) = (at.x * 0.11, at.x * 0.27 + at.y * 0.05 + 1.7);
        (at + Vec2::new(0.0, self.fold * (a.sin() + 0.6 * b.sin())), self.fold * Vec2::new(0.11 * a.cos() + 0.162 * b.cos(), 0.03 * b.cos()))
    }
    /// Where to read the tile for a place on the surface, in metres along it and down it. Keep places within some ten
    /// kilometres of zero, or `f32` gets coarse: in a large world give each cliff an origin of its own. Most places need one tap, borders
    /// need two and corners up to four. Skip those that weigh nothing.
    pub fn taps(&self, at: Vec2) -> [Tap; 4] {
        let free = self.patch > 0.0;
        let (p, _) = self.place(at);
        // Up in the tile is down here, so the crooked lines turn over.
        let (rise, side) = if !free && self.fold > 0.0 { (self.fold * jag(p.x / self.stone), self.fold * jag(-p.y / self.band)) }
            // In a bond every other course has its joint half a stone further on, and there it turns into another one.
            else if !free && self.stone > 0.0 { (0.0, self.stone * 0.5 * (-p.y / self.band * 2.0).floor().rem_euclid(2.0)) }
            else { (0.0, 0.0) };
        // Metres along the bands and across them.
        let tilt = if free { self.tilt } else { 0.0 };
        let q = Vec2::new(p.x + tilt * p.y, p.y - tilt * p.x) / (1.0 + tilt * tilt).sqrt();
        // Borders wander, so they never show as straight lines.
        let rag = Vec2::new((q.y * 1.9).sin() + 0.6 * (q.y * 4.7 + q.x).sin(), (q.x * 1.3).sin() + 0.6 * (q.x * 3.7 + q.y).sin()) * self.blend;
        let (r0, r1, wr) = split(q.y + rag.y + rise, self.band, self.blend, 0);
        let mut out = [Tap { uv: Vec2::ZERO, weight: 0.0 }; 4];
        for (k, (r, w)) in [(r0, 1.0 - wr), (r1, wr)].into_iter().enumerate() {
            // Steep rock splits lengthwise, so there a piece ends in a long point and not in a cut across.
            let lean = if tilt > 0.0 { 5.0 - 10.0 * (r & 1) as f32 } else { 0.0 };
            let (c0, c1, wc) = if free { split(q.x + rag.x + lean * q.y, self.patch, self.blend * (1.0 + lean * lean).sqrt(), r.wrapping_mul(7) + 3) } else { { let c = ((p.x - side + self.along(r, 0)) / self.metres.x).floor().clamp(-1e9, 1e9) as i32; (c, c, 0.0) } };
            for (j, (c, v)) in [(c0, 1.0 - wc), (c1, wc)].into_iter().enumerate() {
                // The whole band moves across its beds together, so they go on from piece to piece.
                // Without patches a band goes on as another one wherever the tile ends, since every course has a joint there.
                let mut shift = Vec2::new(self.along(r, if free { c } else { 0 }), unit(hash3(r, 0, 4, 0)) * self.metres.y);
                // Whoever moves along a steep bed moves down as well.
                shift.y += tilt * shift.x;
                if free { shift.y += self.slips() * unit(hash3(r, c, 6, 0)) }
                if !free {
                    // Step by step through the bands, so a piece never follows itself.
                    let all = (self.metres.y / self.step).round() as i32;
                    let stride = 1 + (unit(hash3(r, 0, 5, 0)) * (all - 1) as f32) as i32;
                    shift.y = ((shift.y / self.step) as i32 + c.rem_euclid(all) * stride).rem_euclid(all) as f32 * self.step;
                }
                out[k * 2 + j] = Tap { uv: (p + shift) / self.metres, weight: w * v };
            }
        }
        out
    }
}
/// How much moss there is, 0..1. `px`: metres that one pixel covers. From afar joints blur into their stones, so the border between
/// moss and stone has to blur as well, or thin moss would vanish.
pub(super) fn amount(damp: f32, hold: f32, px: f32) -> f32 {
    let soft = 0.10 + 0.32 * (px / 0.06).min(1.0);
    smoothstep(-soft, soft, 1.15 * damp + 0.6 * hold - 1.0) * smoothstep(0.02, 0.12, damp)
}
/// The moss on a laid surface: its linear colour, and how much there is. `damp` is the blue of the wide layer's `orm`, `hold` the blue
/// of the near tile's. So moss sits in the joints of the very stones one sees, wherever their band has moved. `px`: metres a pixel covers.
pub fn moss(damp: f32, hold: f32, px: f32) -> (Vec3, f32) {
    let much = amount(damp, hold, px);
    // Thin moss dries out and turns brown.
    let green = Vec3::new(0.016, 0.022, 0.006).lerp(Vec3::new(0.100, 0.115, 0.028), smoothstep(0.10, 1.0, hold));
    (Vec3::new(0.155, 0.120, 0.045).lerp(green, 0.35 + 0.65 * much), much)
}
/// Two pieces meet along cracks and hollows and do not fade into each other. `open` is the red of `tex.orm` at each tap.
pub fn meet(weight: [f32; 4], open: [f32; 4]) -> [f32; 4] {
    let h: [f32; 4] = std::array::from_fn(|i| if weight[i] > 0.0 { weight[i] + 0.5 * open[i] * weight[i].min(0.25) * 4.0 } else { 0.0 });
    let top = h.iter().fold(0f32, |a, b| a.max(*b)) - 0.12;
    let w = h.map(|h| (h - top).max(0.0));
    let sum: f32 = w.iter().sum();
    w.map(|w| w / sum)
}
