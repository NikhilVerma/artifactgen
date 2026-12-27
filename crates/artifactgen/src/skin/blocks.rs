//! A cliff as a heap of broken blocks. Each block is a small hull: a few tilted planes in front and steep sides towards its
//! neighbours. The wall is the highest hull at every spot, so joints are where blocks meet, and nothing is drawn on a plane.
use super::space::{Seed, Space};
use crate::util::*;
use glam::{Vec2, Vec3};

/// How one size of block lies in the wall. All in metres.
pub(super) struct Bed {
    pub cell: Vec3,
    pub salt: u32,
    /// Depth of a common face, and how far faces stray from it.
    pub depth: f32,
    pub stray: f32,
    /// How far faces tilt, as a slope.
    pub tilt: f32,
    /// How round the front is, and the lips.
    pub round: f32,
    pub lip: f32,
    /// Share of blocks that fell out.
    pub gone: f32,
    /// How often a block is split again, 0..1.
    pub split: f32,
    /// A cut runs up and down when the block is wider than this many heights.
    pub wide: f32,
    /// Which way the joints run, in radians from level.
    pub grain: f32,
    /// How far blocks stand apart, against how far they press into each other.
    pub apart: f32,
}
#[derive(Clone, Copy)]
pub(super) struct Hit {
    pub high: f32,
    pub id: u32,
    /// Metres down to the next hull below, small where two of them meet.
    pub over: f32,
}
impl Hit {
    fn top(self, o: Hit) -> Hit {
        let (a, b) = if self.high >= o.high { (self, o) } else { (o, self) };
        Hit { high: a.high, id: a.id, over: a.over.min(a.high - b.high) }
    }
}
fn r(id: u32, k: u32) -> f32 {
    unit(hash_u32(id ^ k.wrapping_mul(0x9e37)))
}
/// The lower of two, with a rounded edge `k` metres deep.
fn low(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k.max(1e-6);
    a.min(b) - h * h * k * 0.25
}
impl Bed {
    pub fn wall(&self, s: &Space, p: Vec3) -> Hit {
        let (size, seeds) = s.seeds(p, self.cell, self.salt);
        let best = seeds.iter().map(|q| q.off.length_squared()).fold(9.0, f32::min);
        let mut top = Hit { high: -1e3, id: 0, over: 1e3 };
        for q in &seeds {
            let far = q.off.length_squared();
            if far > best + 0.9 { continue }
            top = top.top(self.block(s, q, &seeds, far, size));
        }
        top
    }
    fn block(&self, s: &Space, q: &Seed, seeds: &[Seed], far: f32, size: Vec3) -> Hit {
        let id = q.own;
        let v = (q.off * size).truncate() + if s.wrap.is_none() { Vec2::splat(q.off.z * size.z * 0.8) } else { Vec2::ZERO };
        let depth = self.depth + self.stray * (2.0 * r(id, 1) - 1.0) - if r(id, 2) < self.gone { self.stray * 3.0 } else { 0.0 };
        // Sides: halfway to each neighbour, a little more where this block presses in and a little less where it stands apart.
        let out = self.cell.min_element() * lerp(-0.035 * self.apart, 0.075, r(id, 3));
        let lip = self.lip * lerp(0.15, 1.6, r(id, 4).powi(2));
        let mut side = 9f32;
        for o in seeds {
            let to = o.off - q.off;
            if to.length_squared() < 1e-9 { continue }
            let d = (o.off.length_squared() - far) / (2.0 * (to / size).length());
            // Seen from the block, the neighbour lies against `to`. Undersides are steep, upper sides lie back.
            let steep = lerp(1.6, 5.5, r(id ^ o.id, 5)) * if to.y > 0.0 { 1.3 } else { 0.8 };
            side = low(side, (d + out) * steep, lip);
        }
        if side < -1.5 { return Hit { high: depth + side, id, over: 1e3 } }
        self.piece(id, v, Vec2::ZERO, size.truncate() * 0.5, depth, side, 0, lip)
    }
    fn piece(&self, id: u32, v: Vec2, mid: Vec2, half: Vec2, depth: f32, side: f32, k: u32, lip: f32) -> Hit {
        if k < 3 && r(id, 11 + k) < self.split * [1.0, 0.8, 0.6][k as usize] {
            let level = half.x < half.y * self.wide;
            let n = Vec2::from_angle(self.grain + (r(id, 21) - 0.5) * 0.7 + if level { std::f32::consts::FRAC_PI_2 } else { 0.0 });
            let long = if level { half.y } else { half.x };
            let cut = (r(id, 22) - 0.5) * 0.9 * long;
            let x = (v - mid).dot(n) - cut;
            let (gap, steep) = (self.cell.min_element() * lerp(-0.02, 0.012, r(id, 23)) * self.apart, lerp(1.8, 5.5, r(id, 24)));
            let lip = lip * lerp(0.3, 1.0, r(id, 25));
            let halves = [1.0f32, -1.0].map(|w| {
                // Close to nothing of the other half shows. Skip it.
                let wall = low(side, (x * w + gap) * steep, lip);
                let name = hash_u32(id ^ if w > 0.0 { 0x51 } else { 0xa3 });
                let rest = 0.5 * (long - cut * w);
                let z = depth + self.stray * 0.55 * (2.0 * r(name, 1) - 1.0) * [1.0, 0.7, 0.5][k as usize];
                self.piece(name, v, mid + n * w * (cut * w + rest), if level { half.with_y(rest) } else { half.with_x(rest) }, z, wall, k + 1, lip)
            });
            return halves[0].top(halves[1]);
        }
        // The front: one main face, and one or two that broke off at an angle.
        let d = v - mid;
        let lean = |a: u32| (Vec2::new(r(id, a), r(id, a + 1)) - 0.5) * 2.0;
        let mut front = d.dot(lean(31) * self.tilt) - self.round * d.length_squared() / (half.length() + 0.05);
        for f in 0..2 {
            if r(id, 41 + f) < 0.65 {
                let n = Vec2::from_angle(r(id, 43 + f) * std::f32::consts::TAU);
                let slope = lerp(0.25, 1.1, r(id, 45 + f));
                front = low(front, (half.min_element() * lerp(0.15, 0.95, r(id, 47 + f)) - d.dot(n)) * slope + d.dot(lean(31) * self.tilt), lip * 0.6);
            }
        }
        Hit { high: depth + low(front, side, lip), id, over: 1e3 }
    }
}
/// Several sizes in one wall: the highest of all.
pub(super) fn heap(s: &Space, p: Vec3, beds: &[Bed]) -> Hit {
    beds.iter().map(|b| b.wall(s, p)).reduce(Hit::top).unwrap()
}
