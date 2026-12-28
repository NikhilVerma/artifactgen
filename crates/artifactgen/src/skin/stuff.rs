//! What a wall, a cliff, a plate or a trunk is made of. Each material gives a colour, a height in metres and a roughness for a
//! point in space. The height never follows a stain, so rust and dirt stay flat.
use super::{blocks::*, more::*, sheet::around, space::Space};
use crate::rock::{RockKind, material::pal};
use crate::util::*;
use glam::{Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// A point on the shape, and what its surroundings do to it.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub p: Vec3,
    pub n: Vec3,
    /// Metres along the wall and up it. For bark and wood: across the grain and along it.
    pub uv: Vec2,
    /// Metres to the nearest outer edge, and to the nearest inner corner.
    pub edge: f32,
    pub nook: f32,
    /// The nearest upright outer corner: its name, metres to it, and which of its two sides this is.
    pub corner: Option<(u32, f32, bool)>,
    /// How much of the sky and surroundings this spot sees, 0..1.
    pub open: f32,
    /// Water that runs down here from a ledge or a wall top, 0..1.
    pub drip: f32,
    /// Metres above the foot of the shape.
    pub high: f32,
    /// A stone that was placed by hand, such as one in an arch.
    pub stone: Option<Block>,
}
impl Spot {
    /// A spot on a flat wall with nothing around it.
    pub fn flat(x: f32, y: f32) -> Spot {
        Spot { p: Vec3::new(x, y, 0.0), n: Vec3::Z, uv: Vec2::new(x, y), edge: 9.0, nook: 9.0, corner: None, open: 1.0, drip: 0.0, high: 9.0, stone: None }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Look {
    pub color: Vec3,
    /// Metres above the shape itself. Negative is a hollow.
    pub height: f32,
    pub rough: f32,
    pub metal: f32,
    /// How well things grow or gather here: 1 in joints and furrows, 0 on smooth faces.
    pub grip: f32,
}
impl Look {
    fn over(self, top: Look, t: f32) -> Look {
        Look { color: self.color.lerp(top.color, t), height: lerp(self.height, top.height, t), rough: lerp(self.rough, top.rough, t), metal: lerp(self.metal, top.metal, t), grip: lerp(self.grip, top.grip, t) }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Material {
    Cliff(Cliff),
    Masonry(Masonry),
    Plaster(Plaster),
    Metal(Metal),
    Bark(Bark),
    Roof(Roof),
    Road(Road),
    Ice(Ice),
    Powder(Powder),
}
impl Material {
    /// Knobs below zero have no meaning, and no square root. Blocks without a size, or without an end, cannot be counted.
    pub(super) fn tidy(&self) -> Material {
        match self {
            Self::Cliff(c) => {
                // More than this does nothing for a wall of blocks. The other rocks keep theirs open.
                let most = if c.blocky() { [4.0, 3.0, 1.0] } else { [f32::INFINITY; 3] };
                Self::Cliff(Cliff { block: c.block.max(0.01).min(100.0), ledges: c.ledges.max(0.0).min(most[0]), cracks: c.cracks.max(0.0).min(most[1]), age: c.age.max(0.0).min(most[2]), relief: c.relief.max(0.0).min(10.0), ..c.clone() })
            }
            Self::Masonry(m) => Self::Masonry(m.tidy()),
            Self::Plaster(p) => Self::Plaster(Plaster { under: p.under.tidy(), ..p.clone() }),
            m => m.clone(),
        }
    }
    pub fn at(&self, s: &Space, q: &Spot) -> Look {
        match self {
            Self::Cliff(m) => m.at(s, q),
            Self::Masonry(m) => m.at(s, q),
            Self::Plaster(m) => m.at(s, q),
            Self::Metal(m) => m.at(s, q),
            Self::Bark(m) => m.at(s, q),
            Self::Roof(m) => m.at(s, q),
            Self::Road(m) => m.at(s, q),
            Self::Ice(m) => m.at(s, q),
            Self::Powder(m) => m.at(s, q),
        }
    }
}

/// The colour of a stone, the same as the rocks of its kind have. `id` sets one block apart from the next.
pub fn stone(s: &Space, kind: RockKind, p: Vec3, id: u32, vary: f32) -> (Vec3, f32) {
    let k = pal(kind);
    let (a, b, c) = (unit(hash_u32(id ^ 11)), unit(hash_u32(id ^ 12)), unit(hash_u32(id ^ 13)));
    let blotch = s.fbm(p, 0.42, 4, 0.6, 101);
    let mid = s.fbm(p, 0.10, 3, 0.5, 102);
    let mut col = k.base.lerp(k.warm, (smoothstep(0.45, 1.0, a) * vary * 0.6 + 0.35 * smoothstep(-0.1, 0.7, blotch)).min(1.0));
    col = col.lerp(k.pale, (smoothstep(0.55, 1.0, b) * vary * 0.8 + 0.30 * smoothstep(0.1, 0.8, -blotch + 0.4 * mid)).min(1.0));
    col = col.lerp(k.dark, (smoothstep(0.80, 1.0, c) * vary * 0.45).min(1.0));
    col *= 1.0 + 0.10 * mid;
    // Grain, as fine as a pixel allows.
    let g = |mm: f32| (mm * 0.001).max(s.least);
    let rough = match kind {
        RockKind::Granite => {
            let (gap, id, _) = s.cells(p, Vec3::splat(g(5.0)), 81);
            let r = unit(id);
            let show = (0.005 / s.least.max(1e-5)).min(1.0).powi(2) * smoothstep(0.0, 0.1, gap + 0.05);
            let m = if r < 0.31 { 0.80 } else if r < 0.89 { 1.18 } else { 0.32 };
            col *= lerp(1.0, m, show);
            0.70
        }
        RockKind::Sandstone => {
            let bed = s.noise3(p, Vec3::new(1.4, 0.030, 1.4), 111) + 0.6 * s.noise3(p, Vec3::new(0.8, 0.011, 0.8), 112);
            col = col.lerp(k.warm, 0.35 * smoothstep(0.1, 0.9, bed)) * (1.0 + 0.10 * s.noise(p, g(1.4), 114));
            0.90
        }
        RockKind::Slate => {
            col *= 1.0 + 0.10 * s.noise3(p, Vec3::new(0.12, 0.006f32.max(s.least), 0.12), 121);
            0.62
        }
        _ => {
            col *= 1.0 + 0.12 * s.noise(p, g(2.5), 118);
            0.80
        }
    };
    (col, rough)
}

/// Bare rock face, metres to tens of metres wide.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cliff {
    pub kind: RockKind,
    pub tint: Vec3,
    /// Size of the largest blocks in metres.
    pub block: f32,
    /// How far the beds stand out as ledges.
    pub ledges: f32,
    /// How far cracks have opened.
    pub cracks: f32,
    /// How rounded the edges are, and how stained the face is.
    pub age: f32,
    /// How deep the whole relief is. 1 is natural.
    pub relief: f32,
}
impl Default for Cliff {
    fn default() -> Self {
        Cliff { kind: RockKind::Granite, tint: Vec3::ONE, block: 2.4, ledges: 0.5, cracks: 0.6, age: 0.5, relief: 1.0 }
    }
}
impl Cliff {
    pub fn of(kind: RockKind) -> Cliff {
        let (block, ledges, cracks) = match kind {
            RockKind::Granite => (2.6, 0.25, 0.7),
            RockKind::Sandstone => (3.0, 0.9, 0.45),
            RockKind::Limestone => (2.4, 0.8, 0.6),
            RockKind::Basalt => (1.6, 0.2, 0.8),
            RockKind::Slate => (1.8, 0.35, 0.8),
            RockKind::Quartzite => (2.2, 0.5, 0.7),
        };
        Cliff { kind, block, ledges, cracks, ..Default::default() }
    }
    fn at(&self, s: &Space, q: &Spot) -> Look {
        if matches!(self.kind, RockKind::Limestone | RockKind::Granite) { return self.calm(s, q) }
        let b = self.block;
        // Joints run nearly straight. Folding of the rock bends them a little.
        let w = Vec3::new(s.fbm(q.p, b * 0.9, 3, 0.8, 1), s.fbm(q.p, b * 0.9, 3, 0.8, 2), 0.0) * b * 0.10;
        // Slate breaks along steep planes.
        let slant = Vec3::Y * (self.slant(s.wrap) * q.p.x);
        let p = q.p + w + slant;
        // Rock breaks in places. Between them it stays calm.
        let busy = lerp(0.22, 1.0, smoothstep(0.22, -0.16, s.fbm(q.p, b * 2.6, 3, 0.9, 14)));
        let soft = lerp(0.015, 0.07, self.age);
        let (tall, deep) = match self.kind { RockKind::Basalt => (1.7, 0.8), RockKind::Slate => (1.5, 0.7), _ => (0.62, 1.0) };
        // Three generations of breaks: blocks, slabs and hand-sized chips.
        let one = s.facets(p, Vec3::new(b, b * tall, b), soft, 3) * b * 0.34 * deep;
        let two = s.facets(p, Vec3::new(b * 0.30, b * 0.30 * tall, b * 0.3), soft * 1.4, 4) * b * 0.115 * busy;
        let three = s.facets(p, Vec3::new(b * 0.085, b * 0.07, b * 0.085), soft * 2.0, 5) * b * 0.026 * busy;
        // Beds wear at their own speed, so hard ones stand out as ledges with a shaded gap below.
        let y = p.y + 0.05 * b * s.noise(q.p, b * 1.7, 6);
        let bed = |len: f32, salt: u32| {
            let (id, lo, hi) = s.stretch(y, len, 0.8, 0.0, 0, salt, false, true);
            let e = (y - lo).min(hi - y);
            ((unit(hash_u32(id ^ 5)) - 0.5) * smoothstep(0.0, 0.05 * b, e + 0.012 * b), smoothstep(0.035 * b, 0.0, e) * unit(hash_u32(id ^ 6)), id)
        };
        let (l1, n1, id1) = bed(b * 0.55, 0x71);
        let (l2, n2, _) = bed(b * 0.16, 0x72);
        let ledge = self.ledges * b * (0.30 * l1 * busy.sqrt() + 0.075 * l2 * busy - 0.05 * n1 * busy - 0.016 * n2 * busy);
        // Open joints. Each runs for a while, closes, and opens again.
        let run = |cell: Vec3, wide: f32, salt: u32, most: f32| {
            let (gap, id, _) = s.cells(p, cell, salt);
            let d = gap * cell.min_element();
            let live = smoothstep(0.0, 0.4, s.fbm(p, cell.x * 2.2, 3, 0.7, salt ^ 9) + 0.55 * self.cracks - if salt == 4 { 0.42 } else { 0.10 });
            let half = wide * lerp(0.5, 1.4, unit(hash_u32(id ^ 8)));
            (smoothstep(half * 2.2, half * 0.4, d) * live * most, live * (-d / (half * 7.0)).exp(), id)
        };
        let (c1, halo1, block) = run(Vec3::new(b, b * tall, b), 0.012 * b, 3, 1.0);
        let (c2, halo2, slab) = run(Vec3::new(b * 0.30, b * 0.30 * tall, b * 0.3), (0.004 * b).max(s.least * 0.6), 4, 0.7);
        let crack = c1.max(c2 * busy) * self.cracks * busy.sqrt();
        let hand = s.fbm(q.p, b * 0.05, 6, 0.75, 7) * b * 0.0085;
        let grain = s.fbm(q.p, 0.012, 3, 0.6, 8) * 0.0011;
        let (mut c, rough) = stone(s, self.kind, q.p, block ^ id1, 0.55);
        let (_, _) = (slab, halo1);
        let k = pal(self.kind);
        // Broad stains: sheltered rock rusts, wet rock darkens, sunny faces bleach.
        let broad = s.fbm(q.p, b * 1.3, 4, 0.7, 12);
        let face = unit(hash_u32(slab ^ 21));
        c *= 1.0 + 0.26 * (face - 0.5);
        c = c.lerp(c * Vec3::new(1.14, 0.78, 0.52), (self.age * (smoothstep(0.0, 0.7, broad) * 0.55 + 0.7 * smoothstep(0.72, 0.95, unit(hash_u32(slab ^ 22))))).min(1.0));
        c = c.lerp(c * Vec3::new(1.05, 0.76, 0.55), (halo1 * 0.5 + halo2 * 0.35).min(1.0) * self.age);
        let run = s.fbm3(q.p, Vec3::new(b * 0.10, b * 1.6, b * 0.10), 4, 0.6, 13) + 0.5 * broad;
        c = c.lerp(k.dark * 0.8, smoothstep(0.25, 0.85, run + 0.6 * q.drip) * self.age * 0.55);
        let low = -(two + three) / (b * 0.05);
        c *= lerp(1.0, 0.80, smoothstep(0.2, 1.0, low) * self.age);
        c = c.lerp(hex(0x2a231b), crack.min(1.0) * 0.75);
        Look { color: c * self.tint, height: (one + two + three + ledge + hand + grain - crack * (0.05 * b)) * self.relief, rough: lerp(rough, 0.95, crack), metal: 0.0, grip: crack.max(smoothstep(0.3, 1.2, low) * 0.6).max(n1 * self.ledges) }
    }
}

impl Cliff {
    /// Limestone and granite: blocks that broke apart, each with faces of its own. The smaller ones lie deeper and show in the gaps.
    fn calm(&self, s: &Space, q: &Spot) -> Look {
        let b = self.block;
        let granite = self.kind == RockKind::Granite;
        // Long joints wander over many metres, and every edge is ragged close up.
        let wander = Vec3::new(s.fbm(q.p, b * 3.6, 2, 1.0, 31), s.fbm(q.p, b * 3.6, 2, 1.0, 32), 0.0) * b * 0.42;
        // The finest wobbles of an edge would run straight back into the rock below it, like corrugated iron.
        let wobble = if granite { 5 } else { 3 };
        let p = q.p + wander + Vec3::new(s.fbm(q.p, b * 0.9, wobble, 0.70, 1), s.fbm(q.p, b * 0.9, wobble, 0.70, 2), 0.0) * b * 0.060;
        // More than this only makes holes.
        let (cracks, ledge) = (self.cracks.min(3.0), self.ledges.min(4.0) * b);
        let apart = if granite { 0.034 } else { 0.018 } * b * (cracks + 0.35 * cracks * cracks);
        let open = 0.22 * (cracks.min(2.0) - 0.6);
        // Old rock has worn lips.
        let worn_lip = lerp(0.45, 1.55, self.age.min(1.0));
        let bed = |cell: Vec3, salt: u32, depth: f32, stray: f32| Bed {
            cell: cell * b, salt, depth: depth * b, stray: stray * b, tilt: 0.10, round: 0.05, lip: 0.075 * b, gone: 0.06, proud: 0.10, lift: 1.2, split: 0.62, again: 0.66, press: 0.055, zone: 1.0, crush: 0.0, thin: 0.05 * b, roll: 0.0, worn: 0.34, sink: 0.02 * b, soft: !granite, part: 0.6, wide: 1.5, apart, floor: -0.5 * b, size: b,
        };
        let (beds, joints) = if granite {
            ([
                Bed { tilt: 0.075, round: 0.075, lip: 0.17 * b, gone: 0.05, proud: 0.12, split: 0.45, again: 0.34, wide: 1.0, zone: 0.8, thin: 0.13 * b, roll: 0.16 * b, ..bed(Vec3::new(2.4, 2.5, 2.4), 3, 0.0, 0.045) },
                Bed { tilt: 0.16, round: 0.10, lip: 0.07 * b, split: 0.4, again: 0.3, press: 0.25, crush: 0.4, thin: 0.06 * b, roll: 0.07 * b, ..bed(Vec3::new(0.80, 0.72, 0.80), 4, -0.13, 0.035) },
                Bed { tilt: 0.25, round: 0.12, lip: 0.025 * b, split: 0.0, thin: 0.0, apart: apart * 0.3, ..bed(Vec3::new(0.24, 0.20, 0.24), 5, -0.25, 0.025) },
            ], [
                Joints { way: [2, 1], far: b * 2.6, live: 0.62, long: b * 3.4, step: 0.035 * b, salt: 0x61 },
                Joints { way: [-1, 1], far: b * 3.4, live: 0.50, long: b * 3.4, step: 0.030 * b, salt: 0x62 },
                Joints { way: [0, 1], far: b * 3.0, live: 0.40, long: b * 2.6, step: 0.005 * b + 0.060 * ledge, salt: 0x63 },
            ])
        } else {
            ([
                Bed { tilt: 0.09, round: 0.012, roll: 0.025 * b, sink: 0.02 * b, part: 1.0, thin: 0.075 * b, ..bed(Vec3::new(1.9, 1.30, 1.9), 3, 0.0, 0.10) },
                Bed { tilt: 0.18, round: 0.015, roll: 0.006 * b, sink: 0.02 * b, proud: 0.10, lift: 1.0, lip: 0.008 * b, split: 0.5, again: 0.45, thin: 0.05 * b, press: 0.30, crush: 0.4, ..bed(Vec3::new(0.52, 0.24, 0.52), 4, -0.11, 0.045) },
                Bed { tilt: 0.20, round: 0.12, roll: 0.03 * b, sink: 0.008 * b, lip: 0.014 * b, split: 0.0, thin: 0.0, apart: apart * 0.3, ..bed(Vec3::new(0.16, 0.11, 0.16), 5, -0.20, 0.020) },
            ], [
                Joints { way: [0, 1], far: b * 1.35, live: 0.70, long: b * 3.6, step: 0.008 * b + 0.065 * ledge, salt: 0x61 },
                Joints { way: [1, 0], far: b * 2.1, live: 0.48, long: b * 2.6, step: 0.025 * b, salt: 0x62 },
                Joints { way: [1, 1], far: b * 4.2, live: 0.44, long: b * 3.0, step: 0.020 * b, salt: 0x63 },
            ])
        };
        let same = Space { variant: 0, ..s.clone() };
        let beds = beds.map(|b| Bed { lip: b.lip * worn_lip, roll: b.roll * worn_lip, ..b });
        let net = net(&same, p, joints, open, b, !granite);
        let hit = Self::hit(s, &same, q, p, b, &beds, &net);
        #[cfg(test)]
        tests::FOUND.set((hit.id, hit.high, hit.over));
        // Dirt fills the deepest gaps, so nothing shows of the blocks down there.
        let dry = if granite { 1.0 } else { smoothstep(-(FILL - 0.005) * b, -(FILL - 0.05) * b, hit.high) };
        // Grain and stains go through the stone at the depth of its block, so they do not smear down the steep sides. That is the depth
        // before `relief`, smoothing and big forms, so where those stretch the wall the grain stretches with it.
        let on = if granite || s.wrap.is_none() { q.p } else { q.p + Vec3::Z * hit.high };
        // Lips crumble in some places, in no pattern.
        let worn = (-hit.over / (0.030 * b)).exp() * smoothstep(0.10 * b, 0.05 * b, hit.over) * dry;
        let crumble = if worn <= 0.0 { 0.0 } else { worn * smoothstep(0.0, 0.5, s.fbm(q.p, b * 0.16, 4, 0.55, 14) + 0.35 * s.fbm(q.p, b * 0.9, 2, 0.8, 15)) };
        let coarse = smoothstep(-0.3, 0.4, s.fbm(q.p, b * 0.55, 3, 0.7, 20));
        let split = plates(&same, p, Vec3::new(0.24, 0.16, 0.24) * b, if granite { 0.09 } else { 0.04 }, 18) * b * if granite { 0.010 } else { 0.022 } * coarse;
        // Worn shoulders end in a real joint. It narrows to a hair, and opens a few centimetres further on.
        let near = smoothstep(0.10 * b, 0.05 * b, hit.over) * dry;
        let crack = if granite || near <= 0.0 { 0.0 } else {
            let ajar = smoothstep(-0.30, 0.45, s.fbm(q.p, b * 0.42, 4, 0.75, 33) + 0.45 * s.fbm(q.p, b * 1.4, 2, 0.8, 34) + 0.25 * (cracks - 0.6));
            lerp(0.25, 1.0, ajar) * (-hit.over / ((0.009 + 0.031 * ajar) * b)).exp() * near
        };
        // Level beds run on through one block after another. Some stand a little proud, and the parting between two shows for a few metres.
        let (bed_step, parting) = if granite { (0.0, 0.0) } else {
            let y = p.y + 0.035 * b * s.fbm(q.p, b * 0.8, 3, 0.8, 35);
            let (id, lo, hi) = s.stretch(y, b * 0.27, 0.8, 0.0, 0, 0x36, false, true);
            let near = (y - lo).min(hi - y);
            let shows = smoothstep(-0.05, 0.40, s.fbm3(q.p, Vec3::new(b * 2.4, b * 0.35, b * 2.4), 3, 0.8, 37) + 0.16 * self.ledges);
            (self.ledges.min(2.0) * shows * (unit(hash_u32(id ^ 0x37)) - 0.4) * smoothstep(0.0, 0.055 * b, near), shows * (-near / (0.007 * b)).exp())
        };
        // Down between steep shoulders the gap is there already. A second cut in it would show as two lines.
        let cut = smoothstep(-0.22 * b, -0.04 * b, hit.high);
        let skin = split + bed_step * b * 0.022 - parting * b * 0.010 - crack * cut * (0.020 * b).min(0.18 * hit.size) - crumble * b * 0.016 + s.fbm(on, b * 0.11, 6, 0.80, 7) * b * lerp(0.0030, 0.0062, coarse) * if granite { 1.0 } else { 0.8 } + s.fbm(on, 0.012, 3, 0.6, 8) * 0.0009;
        // Colour with a cause, and no light in it. Old faces wear a grey crust that darkens with age and wet. What broke off lately is
        // warm and pale. Iron bleeds from seams, lichen sits on old open faces, dirt gathers deep between the blocks.
        let (mut c, rough) = stone(s, self.kind, on, 0, 0.0);
        let kk = pal(self.kind);
        let age = self.age.min(1.0) * 2.0;
        let broad = s.fbm(on, b * 1.3, 4, 0.7, 12);
        let own = |a: u32| { let own = unit(hash_u32(hit.id ^ a)); if granite { own } else { lerp(0.5, own, dry) } };
        let deep = smoothstep(if granite { -0.12 } else { -0.16 } * b, -0.30 * b, hit.high);
        let grey = |c: Vec3| Vec3::splat(c.dot(Vec3::new(0.3, 0.6, 0.1)));
        // How long ago this face broke. Some blocks are young all over, corners often are.
        let young = (hit.fresh * dry).max(0.8 * smoothstep(0.82, 0.92, own(23)));
        c = c.lerp(grey(c) * Vec3::new(0.98, 0.98, 0.97), 0.55 * (1.0 - young));
        c *= 1.0 + 0.26 * (own(21) - 0.5);
        c = c.lerp(kk.warm.lerp(kk.pale, 0.45) * 1.08, young * lerp(0.35, 0.70, coarse));
        // The crust breaks up into patches of a hand and of a metre, and is thin where the face is young.
        let patchy = s.fbm(on, b * 0.32, 5, 0.78, 17);
        let crust = smoothstep(-0.10, 0.50, patchy + 0.42 * broad + 0.5 * (own(22) - 0.5)) * (1.0 - 0.85 * young);
        c *= Vec3::ONE.lerp(Vec3::new(0.52, 0.53, 0.54), (0.80 * age * crust).min(0.95));
        // Water runs the same way for metres, over one face after another: dark where it stays wet, clean and pale beside it.
        let run = s.fbm3(on, Vec3::new(b * 0.16, b * 2.2, b * 0.16), 4, 0.62, 13) + 0.7 * broad;
        c *= Vec3::ONE.lerp(Vec3::new(0.42, 0.42, 0.43), (age * 0.62 * smoothstep(0.18, 0.72, run + 0.6 * q.drip)).min(0.9));
        c *= 1.0 + 0.20 * age * smoothstep(-0.20, -0.65, run) * (1.0 - crust);
        // Iron comes out of the seams and spreads a hand wide.
        let seam = (-hit.over / (0.06 * b)).exp() * smoothstep(0.14 * b, 0.07 * b, hit.over) * dry;
        let iron = smoothstep(0.12, 0.55, s.fbm(on, b * 0.75, 4, 0.75, 16) + 0.22 * seam) * lerp(0.45, 1.0, seam);
        c = c.lerp(c * Vec3::new(1.20, 0.88, 0.58), (0.62 * age * iron).min(0.9));
        // Lichen in spots of a coin to a hand, where the stone is old and open.
        let spots = s.fbm(on, 0.085, 3, 0.55, 24) + 0.55 * s.fbm(on, b * 0.6, 3, 0.7, 25);
        let lichen = smoothstep(0.34, 0.50, spots) * (1.0 - young) * (1.0 - deep) * age.min(1.3);
        c = c.lerp(grey(c) * 0.5 + Vec3::new(0.21, 0.21, 0.165), 0.55 * lichen);
        // Fine grain: pits hold dirt.
        c *= 1.0 + 0.26 * s.fbm(on, 0.035, 3, 0.8, 26);
        let gap = deep.max(if granite { worn * 0.40 } else { worn * 0.12 + crack * 0.7 + parting * 0.35 });
        // The colour of damp soil, not of shade: how dark a gap looks is up to the light and to occlusion.
        let (soil, most) = if granite { (hex(0x3a3024), 0.55) } else { (Vec3::new(0.120, 0.093, 0.064), 0.60) };
        c = c.lerp(soil, (gap * most * age.sqrt()).min(0.9));
        let c = c.max(Vec3::splat(0.004));
        Look { color: c * self.tint, height: (hit.high + skin) * self.relief, rough: lerp(rough, 0.95, deep), metal: 0.0, grip: deep.max(worn * 0.4).max(crack).max(parting * 0.5) }
    }
    /// Which block shows at `p`, how high it stands and how far the next one lies below. Before any colour. `p` is `q.p`, warped a little.
    fn hit(s: &Space, same: &Space, q: &Spot, p: Vec3, b: f32, beds: &[Bed], net: &Net) -> Hit {
        // Tiles of every variant end with the same blocks. Further in, others rise through those, and only then those sink away.
        let rim = s.wrap.map_or(0.0, |w| q.p.x.min(w.x - q.p.x).min(q.p.y).min(w.y - q.p.y));
        // Smoothing looks a few pixels further.
        let edge = 0.06 * b + 3.0 * s.least;
        let (rise, sink) = (smoothstep(edge + 0.8 * b, edge, rim) * 1.1 * b, smoothstep(edge + 0.7 * b, edge + 1.5 * b, rim) * 1.1 * b);
        if s.wrap.is_none() || s.variant == 0 { heap(same, p, beds, net, -1e3) }
            else if sink >= 1.1 * b && !whole() { heap(s, p, beds, net, -1e3) }
            else {
                let old = heap(same, p, beds, net, -1e3).sunk(sink);
                if whole() { return old.top(heap(s, p, beds, net, -1e3).sunk(rise)) }
                // Dirt lifts what lies deep, so down there a block may count that looks lost.
                let beat = old.high + rise;
                let beat = if !beds[0].soft { beat } else if beat < -0.10 * b { -1e3 } else { beat - 0.03 * b };
                if rise >= 1.1 * b { old } else { old.top(heap(s, p, beds, net, beat).sunk(rise)) }
            }
    }
    /// Made of blocks, see `blocks.rs`.
    pub(super) fn blocky(&self) -> bool {
        matches!(self.kind, RockKind::Limestone | RockKind::Granite)
    }
    /// Damp and dirt under ledges, and faint streaks that run down from them. `high`: metres of height, row by row from the top.
    pub(super) fn streaks(&self, s: &Space, high: &[f32], w: usize, h: usize, px: Vec2, once: bool) -> Option<Vec<f32>> {
        if !self.blocky() || self.age <= 0.0 { return None }
        let look = ((0.05 * self.block / px.y) as usize).max(1);
        let cols: Vec<Vec<f32>> = (0..w).into_par_iter().map(|x| {
            let at = |y: i64| high[around(y, h, once) * w + x];
            let mut out = vec![0.0; h];
            let mut run = 0f32;
            // Twice round, so a streak goes on from the foot of the tile at its top.
            for y in 0..if once { h } else { 2 * h } {
                let y = y % h;
                let p = Vec3::new((x as f32 + 0.5) * px.x, (h - y) as f32 * px.y, 0.0);
                let ledge = smoothstep(0.02, 0.10, (at(y as i64 - look as i64) - at(y as i64)) / self.block);
                if ledge > 0.0 { run = run.max(ledge * smoothstep(-0.25, 0.45, s.fbm3(p, Vec3::new(0.10, 0.8, 0.10) * self.block, 3, 0.6, 41) + 0.6 * s.noise(p, self.block * 1.6, 42))) }
                run *= (-px.y / (0.55 * self.block)).exp();
                out[y] = run;
            }
            out
        }).collect();
        Some((0..w * h).into_par_iter().map(|o| cols[o % w][o / w] * self.age.min(1.0)).collect())
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Style {
    /// Stones as found, fitted together.
    Rubble,
    /// Thin flat stones in uneven rows.
    Slates,
    /// Squared stones of two heights in level courses.
    Cut,
    /// Smooth blocks, all alike, with fine joints.
    Ashlar,
    Brick,
}
impl Style {
    pub const ALL: [Style; 5] = [Self::Rubble, Self::Slates, Self::Cut, Self::Ashlar, Self::Brick];
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Masonry {
    /// Not used for brick.
    pub kind: RockKind,
    pub style: Style,
    /// Width and height of a common stone in metres.
    pub block: Vec2,
    /// 0 crooked, 1 laid with a string.
    pub regular: f32,
    /// How full the joints are: 0 dry stone, 1 flush.
    pub mortar: f32,
    pub mortar_color: Vec3,
    pub age: f32,
    /// Share of stones that have fallen out.
    pub missing: f32,
    pub tint: Vec3,
    /// How much the colour differs from stone to stone: 0 all from one bed, 1 from many quarries. `tint` moves them all together.
    /// Settings saved before this came load as 1, which is how they looked.
    #[serde(default = "mixed")]
    pub vary: f32,
}
fn mixed() -> f32 {
    1.0
}
impl Default for Masonry {
    fn default() -> Self {
        Masonry::of(Style::Cut, RockKind::Sandstone)
    }
}
/// A crooked line that repeats after 1 and strays by about 1. `lay.wgsl` has the same.
pub(super) fn jag(x: f32) -> f32 {
    let a = x * std::f32::consts::TAU;
    0.5 * a.sin() + 0.4 * (a * 3.0 + 1.0).sin() + 0.3 * (a * 5.0 + 2.0).sin()
}
/// One stone in a wall.
#[derive(Clone, Copy, Debug)]
pub struct Block {
    pub id: u32,
    /// Metres to the nearest joint.
    pub d: f32,
    /// Where we are in the block, -1..1.
    pub at: Vec2,
    /// Its middle, in metres along the wall and up it.
    pub mid: Vec2,
}
impl Masonry {
    pub fn of(style: Style, kind: RockKind) -> Masonry {
        let (block, regular, mortar, age) = match style {
            Style::Rubble => (Vec2::new(0.34, 0.20), 0.25, 0.45, 0.5),
            Style::Slates => (Vec2::new(0.36, 0.065), 0.4, 0.25, 0.5),
            Style::Cut => (Vec2::new(0.52, 0.20), 0.7, 0.6, 0.5),
            Style::Ashlar => (Vec2::new(0.70, 0.34), 0.95, 0.85, 0.35),
            Style::Brick => (Vec2::new(0.225, 0.075), 0.85, 0.7, 0.5),
        };
        Masonry { kind, style, block, regular, mortar, mortar_color: hex(0x8d8270), age, missing: 0.0, tint: Vec3::ONE, vary: if style == Style::Brick { 1.0 } else { 0.3 } }
    }
    fn tidy(&self) -> Masonry {
        Masonry { block: Vec2::from(self.block.to_array().map(|b| b.max(0.005).min(100.0))), ..self.clone() }
    }
    /// How many level bands a tile holds. Between two bands every joint runs straight, as
    /// where masons levelled up a day's work. A shader may shift each band along, and no stone is ever cut.
    pub(super) fn bands(&self, metres: Vec2) -> u32 {
        let tall = self.course() * self.lift() as f32;
        (metres.y / tall).round().max(1.0) as u32
    }
    /// Between uneven stones a level line wanders. It repeats after this many metres, and strays this far.
    pub(super) fn wander(&self, metres: Vec2) -> Option<(f32, f32)> {
        (self.style == Style::Rubble).then(|| (metres.x / (metres.x / (self.block.x * 6.0)).round().max(1.0), self.block.y * 0.55))
    }
    fn course(&self) -> f32 {
        self.block.y * if self.style == Style::Cut { 2.0 } else { 1.0 }
    }
    /// Courses in a band. Uneven stones need more of them before a mason can level up.
    fn lift(&self) -> i32 {
        match self.style { Style::Rubble => 5, Style::Slates => 12, _ => 2 }
    }
    pub(super) fn block(&self, s: &Space, q: &Spot) -> Block {
        if let Some(b) = q.stone {
            return b;
        }
        let Vec2 { x: w, y: h } = self.block;
        let loose = 1.0 - self.regular;
        let sag = Vec2::new(s.fbm(q.p, h * 2.6, 2, 0.6, 21), s.fbm3(q.p, Vec3::new(w * 2.5, h * 3.0, w * 2.5), 2, 0.6, 22)) * h * if self.style == Style::Slates { 0.62 } else { 0.16 } * loose;
        // On a tile, metres to the nearest level line.
        let band = s.wrap.map(|w| w.y / self.bands(w) as f32);
        let (long, stray) = s.wrap.and_then(|k| self.wander(k)).unwrap_or((1.0, 0.0));
        let level_jag = |x: f32| stray * jag(x / long);
        let far_jag = |y: f32, b: f32| stray * jag(y / b);
        let (rise, side) = (level_jag(q.uv.x), band.map_or(0.0, |b| far_jag(q.uv.y, b)));
        // In a bond the lower and the upper course of a band turn into others by themselves, so both lie level and true there.
        let bond = matches!(self.style, Style::Brick | Style::Ashlar);
        let level = band.map(|b| if bond { b * 0.5 } else { b }).map_or(9.0, |b| { let y = (q.uv.y - rise).rem_euclid(b); y.min(b - y) });
        // And to the ends of the tile, where every course has an upright joint: there a band may go on as another one.
        let end = s.wrap.map_or(9.0, |k| { let far = |at: f32| { let x = (q.uv.x - side - at).rem_euclid(k.x); x.min(k.x - x) }; if bond { far(0.0).min(far(w * 0.5)) } else { far(0.0) } });
        let uv = q.uv + sag * Vec2::new(smoothstep(0.0, w, end), smoothstep(0.0, h * 1.5, level));
        let deep = q.uv.extend(0.0);
        if self.style == Style::Rubble && q.corner.is_none_or(|c| c.1 > w) {
            let cell = Vec3::new(w * 1.05, h * 1.05, 1e3);
            let ragged = Vec3::new(s.noise(deep, h * 0.6, 23), s.noise(deep, h * 0.6, 24), 0.0) * h * 0.10;
            // Only seeds on our own side of the level line and of the tile's end count, so stones are built up to it and never cut.
            let (gap, id, at) = match (s.wrap, band) {
                (Some(k), Some(b)) => {
                    let row = ((q.uv.y - rise) / b).floor();
                    let over = |x: f32| { let x = x.rem_euclid(k.x); if x > k.x * 0.5 { x - k.x } else { x } };
                    let here = over(q.uv.x - side);
                    s.cells_where(uv.extend(0.0) + ragged, cell, 25, |d| {
                        let (x, y) = (q.uv.x + d.x, q.uv.y + d.y);
                        let there = over(x - far_jag(y, b));
                        ((y - level_jag(x)) / b).floor() == row && (here.abs().max(there.abs()) > k.x * 0.25 || (here < 0.0) == (there < 0.0))
                    })
                }
                _ => s.cells(uv.extend(0.0) + ragged, cell, 25),
            };
            let mid = uv - at.truncate() * cell.truncate();
            return Block { id, d: (gap * h * 1.25).min(level).min(end), at: at.truncate() * 1.6, mid };
        }
        let cut = matches!(self.style, Style::Cut);
        let jy = match self.style { Style::Slates => 0.75, Style::Cut => 0.35 * loose + 0.12, Style::Rubble => 0.5, _ => 0.05 * loose };
        let n = self.lift();
        let tall = band.map_or(self.course(), |b| b / n as f32);
        let (row, y0, y1, course) = match s.wrap {
            None => { let (row, a, b) = s.stretch(uv.y, tall, jy, 0.0, 0, 0x26, false, true); (row, a, b, (uv.y / tall).floor() as i32) }
            Some(w) => {
                let all = (w.y / tall).round() as i32;
                let name = |i: i32| hash3(i.rem_euclid(all), 0, 0, s.seed.wrapping_mul(0x9e37_79b1) ^ 0x26);
                let edge = |i: i32| (i as f32 + if bond || i.rem_euclid(n) == 0 { 0.0 } else { jy * 0.9 * (unit(hash_u32(name(i) ^ 0x31)) - 0.5) }) * tall;
                let mut i = (uv.y / tall).floor() as i32;
                if uv.y < edge(i) { i -= 1 } else if uv.y >= edge(i + 1) { i += 1 }
                (name(i), edge(i), edge(i + 1), i)
            }
        };
        // Corner stones reach round the corner: long on one side, short on the other, turn about.
        let mut end = None;
        if let Some((name, d, side)) = q.corner {
            let odd = (course & 1 == 0) ^ side;
            let reach = if self.style == Style::Brick { if odd { w } else { w * 0.5 } } else { h.max(w * 0.42) * if odd { 1.9 } else { 1.05 } };
            if d < reach {
                let e = (reach - d).min(uv.y - y0).min(y1 - uv.y);
                return Block { id: hash_u32(name ^ row), d: e, at: Vec2::new(d / reach, ((uv.y - y0) / (y1 - y0)) * 2.0 - 1.0), mid: Vec2::new(uv.x, (y0 + y1) * 0.5) };
            }
            end = Some(d - reach);
        }
        let shift = match self.style { Style::Brick | Style::Ashlar => (course & 1) as f32 * 0.5 + if s.wrap.is_some() { 0.0 } else { (unit(row) - 0.5) * 0.12 * loose }, _ if s.wrap.is_some() => 0.5, _ => unit(hash_u32(row ^ 3)) };
        let (len, jx) = match self.style { Style::Slates => (w * lerp(0.7, 1.3, unit(hash_u32(row ^ 4))), 0.95), Style::Cut => (w * lerp(0.85, 1.25, unit(hash_u32(row ^ 4))), 0.7), Style::Rubble => (w, 0.8), // On a tile the bond is exact: that is where a band may turn into another one.
            _ => (w, if s.wrap.is_some() { 0.0 } else { 0.10 * loose }) };
        let (id, mut x0, mut x1) = s.stretch(uv.x, len, jx, shift, row, 0x27, true, s.wrap.is_some_and(|w| y0 < tall * 1.2 || y1 > w.y - tall * 1.2));
        // A bond runs on over the end of the tile. Other stones stop there.
        if let Some(k) = s.wrap.filter(|_| !bond) {
            if x0 < 0.0 && x1 > 0.0 { if uv.x < 0.0 { x1 = 0.0 } else { x0 = 0.0 } }
            if x0 < k.x && x1 > k.x { if uv.x < k.x { x1 = k.x } else { x0 = k.x } }
        }
        // Halves on both sides of the end are two stones.
        let id = id ^ s.wrap.filter(|_| !bond).map_or(0, |k| ((x0 == 0.0 || x0 == k.x) as u32) << 7);
        let (mut id, mut lo, mut hi) = (hash_u32(id ^ row.rotate_left(9)), y0, y1);
        if cut {
            // Tall stones tie two courses together. The rest are laid two high, and some of those are pairs.
            let r = unit(hash_u32(id ^ 7));
            if r > 0.38 {
                let m = lerp(y0, y1, lerp(0.40, 0.60, unit(hash_u32(row ^ 8))));
                if uv.y < m { hi = m } else { lo = m };
                id = hash_u32(id ^ (uv.y < m) as u32 ^ 0x51);
                if unit(hash_u32(id ^ 9)) < 0.42 && x1 - x0 > h * 1.7 {
                    let m = lerp(x0, x1, lerp(0.35, 0.65, unit(hash_u32(id ^ 10))));
                    let left = uv.x < m;
                    if left { x1 = m } else { x0 = m };
                    id = hash_u32(id ^ left as u32 ^ 0x52);
                }
            }
        }
        let mut d = (uv.x - x0).min(x1 - uv.x).min(uv.y - lo).min(hi - uv.y);
        if let Some(end) = end {
            // Next to a corner stone the wall stone ends early.
            d = d.min(end);
        }
        Block { id, d, at: Vec2::new((uv.x - x0) / (x1 - x0), (uv.y - lo) / (hi - lo)) * 2.0 - 1.0, mid: Vec2::new(x0 + x1, lo + hi) * 0.5 }
    }
    /// The colour and roughness of one stone of this wall. In real walls the stones of one kind differ in how light they are, and
    /// hardly in hue.
    pub(super) fn stone(&self, s: &Space, p: Vec3, id: u32) -> (Vec3, f32) {
        let v = self.vary.max(0.0);
        let (c, rough) = stone(s, self.kind, p, id, 0.75 * v);
        (c * (1.0 + 0.35 * (1.0 - v).max(0.0) * v.min(1.0).sqrt() * (unit(hash_u32(id ^ 14)) - 0.5)), rough)
    }
    pub(super) fn at(&self, s: &Space, q: &Spot) -> Look {
        let h = self.block.y;
        let b = self.block(s, q);
        let brick = self.style == Style::Brick;
        let smooth = matches!(self.style, Style::Ashlar | Style::Brick);
        let r = |k: u32| unit(hash_u32(b.id ^ k));
        // Blocks have worn corners: joints widen where three of them meet.
        let ragged = s.fbm(q.p, h * 0.35, 4, 0.7, 31) * h * if brick { 0.075 } else { 0.05 } * lerp(0.4, 1.3, self.age);
        let joint = match self.style { Style::Brick => 0.0055, Style::Ashlar => 0.004, Style::Slates => 0.004, Style::Cut => 0.008, Style::Rubble => 0.010 };
        let worn = h * lerp(0.03, 0.12, self.age) * if smooth { 0.45 } else { 1.0 };
        let d = b.d - joint + ragged;
        let t = smoothstep(-worn * 0.15, worn, d);
        // The stone itself.
        let out = (r(1) - 0.35) * h * if smooth { 0.03 * (1.0 - self.regular) + 0.012 } else { 0.16 * lerp(1.3, 0.6, self.regular) };
        let tilt = b.at.dot(Vec2::new(r(2) - 0.5, r(3) - 0.5)) * h * if smooth { 0.012 } else { 0.10 };
        // Each stone was split on its own, so its face does not continue on the next.
        let own = q.p + Vec3::new(0.0, 0.0, (b.id % 977) as f32 * 0.71);
        let face = if smooth {
            s.fbm(own, h * 0.30, 5, 0.6, 33) * h * if brick { 0.030 } else { 0.012 } * lerp(0.5, 2.0, self.age)
        } else {
            let big = h.min(0.22);
            s.facets(own, Vec3::splat(big * 0.75), 0.04, 34) * big * 0.17 + s.facets(own, Vec3::splat(big * 0.22), 0.05, 35) * big * 0.045 + s.fbm(own, big * 0.35, 6, 0.7, 36) * big * 0.035
        };
        let dome = (1.0 - b.at.length_squared().min(1.0)) * h * if smooth { 0.0 } else { 0.05 };
        let gone = r(5) < self.missing + if brick { 0.05 * smoothstep(0.6, 1.0, self.age) } else { 0.0 };
        let depth = if smooth { 0.006 + 0.010 * (1.0 - self.mortar) } else { lerp(0.055, 0.012, self.mortar) };
        let fill = -depth * lerp(0.7, 1.4, smoothstep(-0.5, 0.5, s.fbm(q.p, 0.35, 3, 0.6, 37))) + s.fbm(q.p, 0.018, 4, 0.6, 38) * 0.0028;
        let mut top = out + tilt + face + dome - worn * 0.35 * (1.0 - smoothstep(0.0, worn * 2.5, d));
        if gone {
            top = -h.min(0.12) * 0.75 + s.fbm(q.p, 0.05, 4, 0.6, 39) * 0.012;
        }
        let (mut c, mut rough) = if brick {
            // Clay takes its colour from its place in the kiln.
            let (a, k, v) = (r(6), r(7), self.vary.max(0.0));
            let mut c = hex(0x87503c).lerp(hex(0x9f6b50), (0.5 + (a - 0.5) * v).clamp(0.0, 1.0)).lerp(hex(0x5c3a33), (smoothstep(0.7, 1.0, k) * 0.8 * v).min(1.0)).lerp(hex(0xb08d6c), (smoothstep(0.80, 1.0, r(8)) * 0.8 * v).min(1.0));
            // Lime, soot and lost skin, brick by brick.
            let sick = s.fbm(own, 0.05, 5, 0.6, 45) + 0.5 * v * (r(9) - 0.5);
            c = c.lerp(hex(0xa79c8c), smoothstep(0.15, 0.7, sick) * 0.55 * self.age).lerp(hex(0x3a302b), smoothstep(0.15, 0.7, -sick) * 0.50 * self.age);
            c *= 1.0 + 0.12 * s.fbm(own, 0.06, 4, 0.5, 40) + 0.10 * s.noise(own, 0.003f32.max(s.least), 41);
            (c, 0.88)
        } else {
            self.stone(s, own, b.id)
        };
        c *= self.tint;
        if gone {
            c = c.lerp(hex(0x4a3f33), 0.75);
        }
        // Weather greys the face, and soot and algae sit in what is low.
        let broad = s.fbm(q.p, 1.3, 4, 0.7, 42);
        c *= 1.0 + 0.16 * broad * self.age;
        let low = smoothstep(0.012, -0.018, top - out);
        c = c.lerp(c * Vec3::new(0.55, 0.54, 0.50), low * 0.55 * self.age);
        let sand = s.fbm(q.p, 0.05, 4, 0.5, 43);
        let mut m = self.mortar_color * (1.0 + 0.14 * sand + 0.10 * s.noise(q.p, 0.0025f32.max(s.least), 44)) * (1.0 + 0.20 * broad);
        m = m.lerp(hex(0x4b4238), (self.age * smoothstep(-0.3, 0.6, -sand + 0.3 * broad) * 0.55 + smoothstep(0.35, 0.0, self.mortar) * 0.8).min(1.0));
        // Dry stone shows dark gaps. Mortar shows itself.
        let cover = smoothstep(0.0, 0.004 + s.least, lerp(fill, top, t) - fill);
        rough = lerp(0.95, rough, cover);
        Look { color: m.lerp(c, cover), height: lerp(fill, top, t).max(fill), rough, metal: 0.0, grip: 1.0 - cover * 0.9 }
    }
}

/// Lime plaster over a wall, coming off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plaster {
    pub under: Masonry,
    pub color: Vec3,
    /// How much of the plaster is left, 0..1.
    pub left: f32,
    /// Its thickness in metres.
    pub thick: f32,
    pub age: f32,
}
impl Default for Plaster {
    fn default() -> Self {
        Plaster { under: Masonry::of(Style::Brick, RockKind::Sandstone), color: hex(0xb8ab94), left: 0.65, thick: 0.014, age: 0.6 }
    }
}
impl Plaster {
    fn at(&self, s: &Space, q: &Spot) -> Look {
        let wall = self.under.at(s, q);
        // It lets go where water gets behind it: at edges, at the foot, below ledges. It breaks along straight little cracks.
        let hurt = 0.45 * smoothstep(0.35, 0.0, q.edge) + 0.40 * smoothstep(0.7, 0.0, q.high) + 0.30 * q.drip;
        let chip = s.facets(q.p, Vec3::splat(0.16), 0.02, 51) * 0.42 + s.facets(q.p, Vec3::splat(0.045), 0.03, 52) * 0.14;
        let hold = s.fbm(q.p, 1.25, 4, 0.75, 53) + chip * 0.8 - hurt;
        // Half of the noise lies above zero, so this makes `left` close to a real share.
        let need = lerp(0.95, -0.95, self.left.clamp(0.0, 1.0)) * if self.left >= 1.0 { 9.0 } else { 1.0 };
        let rim = hold - need;
        // Two coats. The thin top one breaks back further than the rough one below.
        let coat = smoothstep(0.0, 0.012 + s.least * 2.0, rim);
        let skin = smoothstep(0.045, 0.057 + s.least * 2.0, rim + 0.05 * s.noise(q.p, 0.06, 54));
        let lumps = s.fbm(q.p, 0.55, 4, 0.7, 55) * 0.0035;
        let trowel = s.fbm3(q.p, Vec3::new(0.14, 0.05, 0.14), 4, 0.55, 56) * 0.0009;
        let sand = s.fbm(q.p, 0.006f32.max(s.least), 2, 0.5, 57);
        // Long cracks, thin as a hair, wander from one weak spot to the next.
        let bent = q.p + Vec3::new(s.fbm(q.p, 0.25, 4, 0.7, 58), s.fbm(q.p, 0.25, 4, 0.7, 59), 0.0) * 0.07;
        let (gap, _, _) = s.cells(bent, Vec3::splat(0.85), 60);
        let live = smoothstep(0.05, 0.5, s.fbm(q.p, 0.8, 3, 0.7, 61) + 0.45 * self.age);
        let hair = smoothstep(0.0022 + s.least * 0.8, 0.0, gap * 0.85) * live * self.age;
        let broad = s.fbm(q.p, 0.9, 5, 0.7, 62);
        let mut c = self.color * (1.0 + 0.13 * broad + 0.035 * sand);
        // Damp lifts the lime out as pale bloom, and dirt settles on what is rough.
        c = c.lerp(self.color * Vec3::new(0.60, 0.56, 0.48), smoothstep(0.05, 0.8, s.fbm(q.p, 0.38, 5, 0.65, 63) + 0.35 * broad) * self.age * 0.75);
        c = c.lerp(Vec3::splat(0.60), smoothstep(0.35, 0.9, s.fbm(q.p, 0.6, 4, 0.7, 64)) * self.age * 0.35);
        c = c.lerp(hex(0x3a332a), hair * 0.7);
        let rough_coat = hex(0x8c7c66) * (1.0 + 0.18 * s.fbm(q.p, 0.02, 3, 0.5, 65) + 0.08 * broad);
        let face = wall.height.max(-0.004);
        let base = Look { color: rough_coat, height: face * 0.35 + self.thick * 0.62 + lumps + s.fbm(q.p, 0.012, 3, 0.6, 66) * 0.0012, rough: 0.96, metal: 0.0, grip: 0.5 };
        let top = Look { color: c, height: face * 0.15 + self.thick + lumps + trowel + sand * 0.00018 - hair * 0.0015, rough: 0.88, metal: 0.0, grip: hair * 0.6 };
        // Plaster dust stays on bricks that were covered.
        let dusty = smoothstep(-0.30, 0.0, rim) * smoothstep(-0.2, 0.5, s.fbm(q.p, 0.07, 4, 0.6, 67) + 0.25);
        let wall = Look { color: wall.color.lerp(rough_coat, dusty * 0.6), grip: 0.6 + 0.4 * wall.grip, ..wall };
        wall.over(base, coat).over(top, skin * coat)
    }
}

/// Painted steel plates with rivets, losing their paint to rust.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Metal {
    pub paint: Vec3,
    /// Share of the surface that has rusted, 0..1.
    pub rust: f32,
    /// Plate size in metres. Zero for one sheet without seams or rivets.
    pub plate: Vec2,
    pub dents: f32,
}
impl Default for Metal {
    fn default() -> Self {
        Metal { paint: hex(0x7f9a98), rust: 0.55, plate: Vec2::new(1.2, 0.9), dents: 0.5 }
    }
}
impl Metal {
    /// How far the paint has let go here: above 0 it is gone.
    fn lost(&self, s: &Space, p: Vec3, uv: Vec2) -> f32 {
        let (seam, rivet) = self.seams(s, uv);
        let k = s.fbm(p, 0.55, 5, 0.62, 71) + 0.35 * s.fbm(p, 0.045, 4, 0.55, 72);
        k + 0.30 * smoothstep(0.05, 0.0, seam) + 0.35 * smoothstep(0.022, 0.008, rivet) - lerp(1.15, -0.75, self.rust.clamp(0.0, 1.0))
    }
    /// Metres to the nearest seam and to the middle of the nearest rivet.
    fn seams(&self, s: &Space, uv: Vec2) -> (f32, f32) {
        if self.plate.min_element() <= 0.0 {
            return (9.0, 9.0);
        }
        let (row, y0, y1) = s.stretch(uv.y, self.plate.y, 0.0, 0.0, 0, 0x73, false, true);
        let odd = ((uv.y / self.plate.y).floor() as i32 & 1) as f32 * 0.5;
        let (_, x0, x1) = s.stretch(uv.x, self.plate.x, 0.0, odd, row, 0x74, true, true);
        let (dx, dy) = ((uv.x - x0).min(x1 - uv.x), (uv.y - y0).min(y1 - uv.y));
        const PITCH: f32 = 0.075;
        let beat = |v: f32, lo: f32, hi: f32| { let n = ((hi - lo) / PITCH).round().max(1.0); let k = (hi - lo) / n; let f = (v - lo) / k; (f - f.floor() - 0.5) * k };
        let r = Vec2::new(beat(uv.x, x0, x1), dy - 0.028).length().min(Vec2::new(dx - 0.028, beat(uv.y, y0, y1)).length());
        (dx.min(dy), r)
    }
    fn at(&self, s: &Space, q: &Spot) -> Look {
        let (seam, rivet) = self.seams(s, q.uv);
        let wear = 0.5 * smoothstep(0.03, 0.0, q.edge) + 0.25 * q.drip + 0.25 * smoothstep(0.4, 0.0, q.high);
        let lost = self.lost(s, q.p, q.uv) + wear;
        let bare = smoothstep(0.0, 0.03 + s.least * 6.0, lost);
        // Rusty water runs down from every bare spot above and fades on its way.
        let mut run = 0f32;
        let sway = 0.006 * s.noise3(q.p, Vec3::new(0.05, 0.3, 0.05), 75);
        for i in 1..=9 {
            let up = 0.016 * 1.55f32.powi(i);
            let o = Vec3::new(sway, up, 0.0);
            let src = smoothstep(0.02, 0.30, self.lost(s, q.p + o, q.uv + Vec2::new(sway, up)));
            run = run.max(src * (-up / 0.45).exp());
        }
        let lane = smoothstep(-0.35, 0.55, s.fbm3(q.p, Vec3::new(0.030, 0.9, 0.030), 4, 0.6, 76));
        run = (run * lane + 0.35 * q.drip * lane).min(1.0);
        // Rust goes from orange dust at the rim to nearly black scale in the middle.
        let old = smoothstep(0.0, 0.7, lost) + 0.35 * s.fbm(q.p, 0.09, 5, 0.6, 77);
        let speck = s.fbm(q.p, 0.012, 3, 0.5, 78);
        let mut rust = hex(0xa8602c).lerp(hex(0x7a3a1c), smoothstep(0.05, 0.5, old)).lerp(hex(0x3f2118), smoothstep(0.55, 1.1, old));
        rust *= 1.0 + 0.22 * speck + 0.10 * s.fbm(q.p, 0.3, 3, 0.7, 79);
        let chalk = s.fbm(q.p, 0.8, 4, 0.7, 80);
        let mut paint = self.paint * (1.0 + 0.10 * chalk + 0.03 * speck);
        paint = paint.lerp(Vec3::splat(paint.dot(Vec3::new(0.21, 0.72, 0.07))) * 1.12, 0.30 * smoothstep(0.0, 0.6, chalk));
        paint = paint.lerp(hex(0x8a4a22), run * 0.80);
        // Thin rust along the rim of each chip creeps under the paint.
        paint = paint.lerp(hex(0x9a5a2c), smoothstep(-0.10, 0.0, lost) * 0.55);
        let dent = s.fbm(q.p, 0.5, 2, 0.8, 81);
        let lap = if self.plate.min_element() > 0.0 { smoothstep(0.004 + s.least, 0.0, seam) } else { 0.0 };
        let head = (1.0 - (rivet / 0.0095).powi(2)).max(0.0).sqrt() * 0.0045;
        let height = dent * dent.abs() * 0.010 * self.dents - lap * 0.0025 + head - bare * 0.00035 + bare * speck * 0.00025;
        let c = paint.lerp(rust, bare).lerp(hex(0x1c1512), lap * 0.8);
        Look { color: c, height, rough: lerp(0.48 + 0.12 * chalk + 0.25 * run, 0.90, bare), metal: 0.0, grip: lap.max(bare) }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum TreeKind {
    Pine,
    Oak,
    Beech,
    Birch,
}
impl TreeKind {
    pub const ALL: [TreeKind; 4] = [Self::Pine, Self::Oak, Self::Beech, Self::Birch];
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bark {
    pub tree: TreeKind,
    /// 0 young and smooth, 1 old with deep furrows.
    pub age: f32,
    /// Dead wood: grey, with no life on it.
    pub dead: f32,
    pub tint: Vec3,
}
impl Default for Bark {
    fn default() -> Self {
        Bark { tree: TreeKind::Oak, age: 0.7, dead: 0.0, tint: Vec3::ONE }
    }
}
impl Bark {
    fn at(&self, s: &Space, q: &Spot) -> Look {
        self.sample(s, q, None)
    }
    pub(super) fn pine_at(&self, s: &Space, q: &Spot, strip: usize) -> Look {
        self.sample(s, q, Some(strip))
    }
    fn sample(&self, s: &Space, q: &Spot, strip: Option<usize>) -> Look {
        let lower_pine = matches!(strip, Some(0..=2));
        // Everything here is drawn along the trunk: x across the grain, y with it.
        let g = q.uv.extend(0.0);
        let old = self.age.clamp(0.0, 1.0);
        let fine = |salt| s.fbm3(g, Vec3::new(0.006, 0.03, 1.0), 3, 0.6, salt);
        let broad = s.fbm(g, 0.7, 4, 0.7, 91);
        let mut l = match self.tree {
            TreeKind::Pine => {
                // Plates like jigsaw pieces, each a stack of thin flakes. Orange where a flake has just gone.
                let w = Vec3::new(s.fbm(g, 0.09, 3, 0.6, 92), s.fbm(g, 0.09, 3, 0.6, 93), 0.0) * 0.022;
                let mut cell = Vec3::new(lerp(0.035, 0.085, old), lerp(0.07, 0.20, old), 1e3);
                if lower_pine {
                    // 3/8 of the tile instead of 3/5, and twice as many plates around the stem.
                    cell.x *= 0.3125;
                    cell.y *= 0.62;
                }
                let w = if lower_pine { w * Vec3::new(0.42, 0.82, 1.0) } else { w };
                let (gap, id, at) = s.cells(g + w, cell, 94);
                let d = gap * cell.x * 1.4;
                let deep = lerp(0.003, 0.020, old);
                let plate = if lower_pine {
                    let split = s.fbm3(g, Vec3::new(0.013, 0.045, 1.0), 3, 0.6, 102);
                    let width = lerp(0.001, 0.0045, smoothstep(-0.48, 0.45, split));
                    smoothstep(0.0, width.max(s.least), d)
                } else { smoothstep(0.0, lerp(0.006, 0.018, old), d - 0.0005) };
                let flake = if lower_pine { Vec3::new(0.008, 0.019, 1e3) } else { Vec3::new(0.030, 0.045, 1e3) };
                let flakes = s.facets(g + w * 0.5, flake, 0.03, 95) + 0.5 * s.fbm(g, 0.035, 3, 0.6, 96) + 0.4 * at.y;
                let step = (flakes * 4.0).floor() * 0.25;
                let lip = flakes * 4.0 - (flakes * 4.0).floor();
                let r = unit(hash_u32((step * 8.0) as i32 as u32 ^ id));
                let c = hex(0x75604f).lerp(hex(0x94694f), r * r).lerp(hex(0x8d857a), smoothstep(-0.45, 0.5, broad + 0.7 * (unit(id) - 0.5)) * 0.85);
                let c = c * (1.0 + 0.10 * fine(97)) * lerp(0.80, 1.0, smoothstep(0.0, 0.25, lip));
                let furrow = hex(0x352419) * (1.0 + 0.3 * s.fbm(g, 0.02, 3, 0.6, 98));
                let mut pigment = furrow.lerp(c, plate);
                if let Some(strip) = strip {
                    // Fissures expose brown fibre. Fresh flakes appear plate by
                    // plate over one vertical repeat, before tint and growth.
                    let warmth = match strip {
                        1 => {
                            let change = (0.5 + 0.39 * (unit(hash_u32(id ^ 41)) - 0.5) + 0.24 * broad).clamp(0.2, 0.8);
                            smoothstep(change - 0.12, change + 0.12, q.uv.y)
                        }
                        2 => 1.0,
                        _ => 0.0,
                    };
                    pigment = pigment.lerp(hex(0x69523e), 0.66 * (1.0 - plate))
                        * Vec3::ONE.lerp(Vec3::new(1.36, 1.17, 0.99), warmth);
                }
                let height = if lower_pine {
                    // Rolled shoulders and lifted flake edges belong in relief, not pigment.
                    let shoulder = smoothstep(0.0, 0.45 * cell.x, d);
                    let lift = 0.0025 * step + 0.0014 * lip + 0.0013 * shoulder;
                    deep * 0.42 * (plate - 0.6) + plate * lift + fine(99) * 0.0008
                } else { plate * deep + plate * (step * 0.0045 + lip * 0.0006) + fine(99) * 0.0005 - deep * 0.6 };
                Look { color: pigment, height, rough: 0.9, metal: 0.0, grip: 1.0 - plate }
            }
            TreeKind::Oak => {
                // Ridges that split and join. A furrow opens because the trunk outgrows its skin.
                let w = Vec3::new(s.fbm3(g, Vec3::new(0.12, 0.26, 1.0), 3, 0.7, 100), 0.0, 0.0) * 0.045;
                let wide = lerp(0.022, 0.048, old);
                let a = s.noise3(g + w, Vec3::new(wide, wide * 7.0, 1.0), 101);
                let b = s.noise3(g + w * 1.4, Vec3::new(wide * 0.62, wide * 4.0, 1.0), 102);
                let v = (a.abs() * 1.5).min(b.abs() * 1.9 + 0.16);
                let ridge = smoothstep(0.02, 0.42, v);
                // Ridges break across into short blocks.
                let (gap, id, _) = s.cells(g + w, Vec3::new(wide * 1.5, wide * 2.2, 1e3), 103);
                let cross = smoothstep(0.10, 0.0, gap) * smoothstep(0.3, 0.8, ridge) * lerp(0.2, 0.8, unit(id));
                let deep = lerp(0.004, 0.026, old);
                let rough = s.fbm3(g, Vec3::new(0.014, 0.040, 1.0), 4, 0.65, 104);
                let c = hex(0x6e6357).lerp(hex(0x9a9184), smoothstep(-0.3, 0.7, broad + 0.5 * rough)) * (1.0 + 0.16 * rough + 0.12 * (unit(id) - 0.5));
                let floor = hex(0x33271d).lerp(hex(0x5a4130), smoothstep(-0.2, 0.6, rough));
                Look { color: floor.lerp(c, smoothstep(0.15, 0.75, ridge)) * (1.0 - 0.35 * cross), height: deep * (ridge - 0.6) - deep * 0.22 * cross + rough * 0.0022, rough: 0.93, metal: 0.0, grip: 1.0 - ridge }
            }
            TreeKind::Beech => {
                // Smooth grey skin that keeps every scar, and wrinkles round the trunk.
                let ring = s.fbm3(g, Vec3::new(0.30, 0.020, 1.0), 4, 0.6, 105);
                let lump = s.fbm3(g, Vec3::new(0.22, 0.34, 1.0), 3, 0.8, 106);
                let (_, id, at) = s.cells(g, Vec3::new(0.020, 0.026, 1e3), 107);
                let wart = if unit(id) < 0.22 { smoothstep(0.22, 0.05, at.truncate().length()) } else { 0.0 };
                let patch = 0.55 * smoothstep(-0.5, 0.8, s.fbm(g, 0.35, 5, 0.75, 108)) + 0.45 * smoothstep(-0.1, 0.7, s.fbm(g, 0.09, 5, 0.6, 116));
                let c = hex(0x7f7f78).lerp(hex(0xa9aaa3), patch * 0.75).lerp(hex(0x6a7258), smoothstep(0.1, 0.7, broad) * 0.45) * (1.0 + 0.10 * ring + 0.06 * fine(109));
                Look { color: c * (1.0 - 0.25 * wart), height: lump * 0.005 * (0.4 + old) + ring * 0.0010 * (0.4 + old) + wart * 0.0009 + fine(110) * 0.0002, rough: 0.78, metal: 0.0, grip: 0.15 }
            }
            TreeKind::Birch => {
                // White paper with dark breathing slits, and black rough diamonds low on old trunks.
                let slit = s.noise3(g, Vec3::new(0.075, 0.011, 1.0), 111);
                let band = s.fbm3(g, Vec3::new(0.45, 0.05, 1.0), 4, 0.6, 112);
                let mark = smoothstep(0.42, 0.62, slit);
                let split = s.noise3(g + Vec3::X * 0.03 * band, Vec3::new(0.11, 0.24, 1.0), 113) + 0.45 * s.fbm(g, 0.03, 4, 0.6, 114);
                let black = smoothstep(0.0, 0.16, split - lerp(1.1, 0.62, old));
                let c = hex(0xc4beb2).lerp(hex(0xa08c78), smoothstep(-0.1, 0.8, band) * 0.6).lerp(hex(0x9aa09a), smoothstep(0.1, 0.8, broad) * 0.4);
                let c = c.lerp(hex(0x2e2a27), mark * 0.85).lerp(hex(0x27221f) * (1.0 + 0.4 * split), black);
                Look { color: c, height: band * 0.0010 + mark * 0.0008 + black * s.fbm(g, 0.03, 4, 0.7, 115) * 0.010 * old, rough: lerp(0.62, 0.95, black), metal: 0.0, grip: black }
            }
        };
        let grey = l.color.dot(Vec3::new(0.21, 0.72, 0.07));
        l.color = l.color.lerp(Vec3::splat(grey) * Vec3::new(1.16, 1.13, 1.06), self.dead * 0.8) * self.tint;
        l
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    thread_local! { pub(super) static FOUND: std::cell::Cell<(u32, f32, f32)> = const { std::cell::Cell::new((0, 0.0, 0.0)) }; }
    /// The search leaves out blocks and sides that can't matter. Compares it with one that leaves out nothing, in both heaps: the
    /// same block has to win, as high, and the next one has to lie as far below, as far as that is ever looked at.
    #[test]
    fn no_block_is_lost_in_the_search() {
        let mut cases = vec![];
        for wrap in [Some(Vec2::splat(16.0)), Some(Vec2::new(4.0, 8.0)), Some(Vec2::new(7.3, 5.1)), None] {
            for age in [0.0, 0.5, 1.0] { for cracks in [0.0, 0.6, 3.0] { for ledges in [0.0, 0.8, 4.0] { for block in [0.5, 2.4, 9.0] {
                cases.push((wrap, Cliff { age, cracks, ledges, block, ..Cliff::of(RockKind::Limestone) }));
            } } } }
        }
        let spots = 1600u32;
        let wrong: Vec<String> = cases.par_iter().enumerate().flat_map_iter(|(n, (wrap, cliff))| {
            let s = Space { wrap: *wrap, seed: n as u32 % 7 + 1, variant: if n % 2 == 0 { 0 } else { 7 }, least: 0.01 };
            let w = wrap.unwrap_or(Vec2::splat(20.0));
            (0..spots).filter_map(move |k| {
                let r = |a: u32| unit(hash3((k / 2) as i32, n as i32, a as i32, 5));
                let mut q = Spot::flat(r(1) * w.x, r(2) * w.y);
                // Half of them lie along the four rims and as deep as the two variants meet.
                if k % 4 >= 2 {
                    let deep = r(4) * 1.7 * cliff.block;
                    match k / 4 % 4 { 0 => q.p.x = deep, 1 => q.p.x = w.x - deep, 2 => q.p.y = deep, _ => q.p.y = w.y - deep }
                    q.p = q.p.clamp(Vec3::ZERO, w.extend(0.0));
                }
                if wrap.is_none() { q.p.z = r(3) * 20.0 - 10.0 }
                // Every other spot is the last one's neighbour across the side of a cell.
                if k % 2 == 1 {
                    let cell = s.fitted(Vec3::new(0.52, 0.24, 0.52) * cliff.block);
                    q.p.x = ((q.p.x / cell.x).round() * cell.x + 1e-4 * if r(5) < 0.5 { 1.0 } else { -1.0 }).clamp(0.0, w.x);
                }
                let look = |all: bool| { WHOLE.set(all); let l = cliff.at(&s, &q); WHOLE.set(false); (l, FOUND.get()) };
                let ((fast, f), (all, a)) = (look(false), look(true));
                let far = |over: f32| over.min(0.14 * cliff.block);
                let sound = [f.1, f.2, a.1, a.2, fast.height, all.height, fast.rough, fast.grip].iter().all(|v| v.is_finite()) && fast.color.is_finite();
                // Two blocks may tie, and then either may win.
                let same = (f.0 == a.0 || far(a.2) < 1e-5) && (f.1 - a.1).abs() < 1e-5 && (far(f.2) - far(a.2)).abs() < 1e-5;
                // Below the dirt nobody sees which block it is.
                let buried = a.1 < -(FILL - 0.005) * cliff.block;
                (!sound || !(same || buried) || (fast.height - all.height).abs() > 1e-5 || (fast.color - all.color).abs().max_element() > 1e-4).then(|| format!("{:?} {:?} {:?} variant {}: {:?} for {:?}", wrap, (cliff.age, cliff.cracks, cliff.ledges, cliff.block), q.p, s.variant, f, a))
            })
        }).collect();
        assert!(wrong.is_empty(), "{} of {} spots differ, such as\n{}", wrong.len(), cases.len() * spots as usize, wrong[..wrong.len().min(12)].join("\n"));
    }
}
