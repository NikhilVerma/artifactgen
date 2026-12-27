//! What a cliff shows from hundreds of metres. Few forms, strong ones, unevenly spread, with calm rock between them.
//! Real walls were the guide: limestone breaks at a few ledges and water stains hang from those; granite is nearly bare, with
//! long streaks, flakes and corners; slate breaks along steep slabs; basalt stands in columns.
use super::{space::Space, stuff::*};
use crate::rock::{RockKind, material::pal};
use crate::util::*;
use glam::{Vec2, Vec3};

fn r(id: u32, k: u32) -> f32 {
    unit(hash_u32(id ^ k))
}
/// Pieces of different height side by side: a step at each border, halfway between both, and never a groove.
/// `d`: metres to the lower and the upper border. `h`: height of the piece below, of ours, and of the one above.
fn step(d: [f32; 2], h: [f32; 3], soft: f32) -> f32 {
    h[1] + (h[0] - h[1]) * 0.5 * smoothstep(soft, 0.0, d[0]) + (h[2] - h[1]) * 0.5 * smoothstep(soft, 0.0, d[1])
}
impl Cliff {
    /// Slate splits along steep planes. How much a plane rises for each metre along the wall, so that it still fits the tile.
    pub(super) fn slant(&self, wrap: Option<Vec2>) -> f32 {
        const STEEP: f32 = 2.0;
        if self.kind != RockKind::Slate { return 0.0 }
        wrap.map_or(STEEP, |w| (STEEP * w.x / w.y).round().max(1.0) * w.y / w.x)
    }
    /// Metres of height, and the colour to multiply with.
    pub(super) fn forms(&self, s: &Space, q: &Spot) -> (f32, Vec3) {
        let b = self.block;
        let bent = q.p + Vec3::new(s.fbm(q.p, b * 3.0, 3, 1.1, 301) * 0.35, s.fbm(q.p, b * 8.0, 4, 1.0, 302) * 0.7, 0.0) * b;
        // Buttresses lean out between hollows.
        let bulge = s.fbm3(bent, Vec3::new(b * 8.0, b * 15.0, b * 8.0), 3, 1.1, 303) * b * 1.6;
        let (h, c) = match self.kind {
            RockKind::Granite => self.massive(s, q),
            RockKind::Slate => self.slabs(s, q, bent),
            RockKind::Basalt => self.columns(s, q, bent),
            _ => self.beds(s, q, bent),
        };
        // Rock that fell not long ago left clean, warm scars with sharp rims.
        let (gap, scar, _) = s.cells(bent + Vec3::Z * 3.0, Vec3::new(b * 3.4, b * 2.7, b * 3.4), 308);
        let warm = pal(self.kind).warm / pal(self.kind).base.max(Vec3::splat(0.02));
        ((bulge + h) * self.relief, c.lerp(c * warm * 1.1, smoothstep(0.93, 0.95, unit(scar)) * smoothstep(0.0, 0.05, gap) * 0.35))
    }
    /// Colours against the plain stone: pale, dark.
    fn shades(&self) -> (Vec3, Vec3) {
        let k = pal(self.kind);
        let base = k.base.max(Vec3::splat(0.02));
        (k.pale / base, k.dark / base)
    }
    fn beds(&self, s: &Space, q: &Spot, bent: Vec3) -> (f32, Vec3) {
        let b = self.block;
        let (pale, dark) = self.shades();
        let y = bent.y;
        let bed = |y: f32| s.stretch(y, b * 4.2, 0.95, 0.0, 0, 0x171, false, true);
        // A border belongs to the bed below it. Most are faint, a few are strong, and even those come and go.
        let ledge = |id: u32| self.ledges.sqrt() * lerp(0.10, 1.0, r(id, 31).powi(2)) * smoothstep(-0.45, 0.50, s.fbm(q.p.with_y(0.0) + Vec3::Z * r(id, 32) * 400.0, b * 5.0, 4, 0.8, 311));
        let (id, lo, hi) = bed(y);
        let under = ledge(bed(lo - b * 0.01).0);
        let soft = |d: f32| smoothstep(0.0, 0.10 * b, d);
        let mut h = b * 0.85 * under * soft(y - lo) * (-(y - lo) / (b * 1.8)).exp() - b * 0.30 * ledge(id) * soft(hi - y) * (-(hi - y) / (b * 0.35)).exp();
        // Whole beds stand forward or back, and wear off towards their upper rim.
        let set = |id: u32| (r(id, 36) - 0.5) * 0.9 * self.ledges;
        h += b * step([y - lo, hi - y], [set(bed(lo - b * 0.01).0), set(id), set(bed(hi + b * 0.01).0)], 0.16 * b);
        // Some beds split into thin ones, most stay whole.
        if r(id, 33) < 0.35 {
            let (thin, a, z) = s.stretch(y, b * 0.55, 0.95, 0.0, 0, 0x172, false, true);
            let on = smoothstep(-0.1, 0.4, s.fbm(q.p, b * 3.0, 2, 0.8, 312));
            h += b * 0.10 * on * (r(thin, 1) - 0.5) * smoothstep(0.0, 0.05 * b, (y - a).min(z - y));
        }
        // Joints stop at a bed. Few are open.
        let lean = bent.x + b * (0.8 * s.fbm(q.p, b * 4.0, 3, 0.9, 306) + 0.16 * s.fbm(q.p, b, 3, 0.7, 307));
        let joint = |len: f32, row: u32, salt: u32, wide: f32, share: f32| {
            let (id, a, z) = s.stretch(lean, len, 0.95, 0.0, row, salt, true, true);
            let (d, name) = if lean - a < z - lean { (lean - a, id) } else { (z - lean, s.stretch(z + len * 0.02, len, 0.95, 0.0, row, salt, true, true).0) };
            if r(name, 41) < share { smoothstep(1.0, 0.1, d / (wide * lerp(0.5, 1.5, r(name, 42)))) } else { 0.0 }
        };
        let crack = joint(b * 3.6, id, 0x173, 0.09 * b, 0.10 + 0.25 * self.cracks);
        // A gully or two cut through everything.
        let gully = joint(b * 15.0, 0, 0x174, 0.9 * b, 0.5) * smoothstep(-0.25, 0.25, s.fbm(q.p, b * 6.0, 3, 0.8, 308));
        h -= b * (0.10 * crack + 0.42 * gully * self.cracks);
        // Old rock is dark and young rock is pale, in large ragged patches that rain has pulled downwards.
        let comb = s.fbm3(q.p, Vec3::new(b * 0.22, b * 5.0, b * 0.22), 3, 0.5, 309);
        let old = s.fbm3(q.p, Vec3::new(b * 6.0, b * 7.0, b * 6.0), 6, 0.55, 310) + 0.20 * comb;
        let mut c = Vec3::ONE.lerp(pale, 0.60 * smoothstep(-0.02, -0.36, old)).lerp(dark, 0.85 * self.age.sqrt() * smoothstep(0.05, 0.28, old));
        c *= 1.0 + 0.16 * (r(id, 34) - 0.5);
        // Water seeps out below strong ledges, in groups, and dries on its way down.
        let mut wet = 0f32;
        let (mut name, mut from) = (id, hi);
        for _ in 0..3 {
            let line = q.p.with_y(0.0) + Vec3::Z * r(name, 35) * 700.0;
            let seep = smoothstep(-0.05, 0.30, s.fbm(line, b * 3.2, 3, 0.7, 313));
            let far = b * lerp(0.8, 7.0, smoothstep(-0.5, 0.6, s.fbm(line, b * 0.7, 3, 0.6, 314)));
            wet = wet.max(ledge(name).sqrt() * seep * (-(from - y) / far).exp() * smoothstep(-0.35, 0.15, comb));
            let up = bed(from + b * 0.01);
            (name, from) = (up.0, from + (up.2 - up.1));
        }
        c *= Vec3::ONE.lerp(Vec3::new(0.20, 0.20, 0.21), (wet * (0.70 + 0.6 * self.age)).min(0.95));
        (h, c)
    }
    fn massive(&self, s: &Space, q: &Spot) -> (f32, Vec3) {
        let b = self.block;
        let (pale, dark) = self.shades();
        let k = pal(self.kind);
        // Corners: whole pillars stand a little further out than their neighbours.
        let lean = q.p.x + b * (2.2 * s.fbm(q.p, b * 14.0, 2, 1.2, 321) + 0.09 * s.fbm(q.p, b * 1.6, 4, 0.8, 330));
        // A corner is sharp for a while and then grows blunt.
        let stand = smoothstep(-0.05, 0.40, s.fbm(q.p, b * 6.0, 2, 0.9, 333));
        let (_, a, z) = s.stretch(lean, b * 8.0, 0.95, 0.0, 0, 0x181, true, true);
        let out = |x: f32| (r(s.stretch(x, b * 8.0, 0.95, 0.0, 0, 0x181, true, true).0, 1) - 0.5) * 0.9;
        // A border may only be as blunt as the narrower of its two pillars, or the next pillar but one would show through.
        let blunt = b * lerp(1.8, 0.16, stand.sqrt());
        let wide = |x: f32| { let (_, a, z) = s.stretch(x, b * 8.0, 0.95, 0.0, 0, 0x181, true, true); z - a };
        let room = |x: f32| blunt.min(wide(x)).min(z - a).max(1e-4);
        let mut h = b * step([(lean - a) / room(a - b * 0.01), (z - lean) / room(z + b * 0.01)], [out(a - b * 0.01), out(lean), out(z + b * 0.01)], 1.0);
        // Flakes with curved rims, here and there.
        let curl = q.p + Vec3::new(s.fbm(q.p, b * 7.0, 2, 1.2, 322), s.fbm(q.p, b * 8.0, 2, 1.2, 323), 0.0) * b * 2.4;
        let (gap, flake, from) = s.cells(curl, Vec3::new(b * 3.4, b * 8.0, b * 3.4), 324);
        if unit(flake) < 0.22 {
            // It grew out of the wall on one side and stands off on the other, so its rim is never drawn all round.
            let off = smoothstep(-0.25, 0.35, from.truncate().dot(Vec2::from_angle(r(flake, 5) * std::f32::consts::TAU)));
            h += b * 0.24 * smoothstep(0.0, lerp(0.30, 0.05, off), gap) * lerp(0.4, 1.0, r(flake, 3));
        }
        // One long crack in a while, and hardly a ledge.
        let x = lean + 0.10 * b * s.fbm(q.p, b * 2.0, 3, 0.9, 325);
        let (thin, c0, c1) = s.stretch(x, b * 4.3, 0.95, 0.0, 7, 0x182, true, true);
        if c1 - c0 > b {
            let live = smoothstep(0.0, 0.3, s.fbm(q.p + Vec3::Z * r(thin, 4) * 300.0, b * 6.0, 2, 0.8, 326) - 0.05);
            // Return to the face at both lips so adjoining pillars still meet.
            let groove = smoothstep(0.05 * b, 0.0, (x - c0 - 0.05 * b).abs());
            h -= 0.08 * b * self.cracks * live * groove;
        }
        // Old and young rock lie in large ragged patches, a little taller than wide.
        let wide = s.fbm3(q.p, Vec3::new(b * 6.0, b * 7.0, b * 6.0), 6, 0.6, 327);
        let where_ = s.fbm(q.p, b * 9.0, 3, 0.9, 329);
        let mut c = Vec3::ONE * (1.0 + 0.10 * where_);
        c = c.lerp(k.warm / k.base.max(Vec3::splat(0.02)), 0.20 * smoothstep(0.10, 0.28, wide - 0.4 * where_));
        c = c.lerp(pale, 0.30 * smoothstep(0.13, 0.27, -wide));
        // Water comes out at some place, in groups, spreads, and dries on its way down.
        let comb = s.fbm3(q.p, Vec3::new(b * 0.30, b * 5.0, b * 0.30), 4, 0.5, 328);
        let mut wet = 0f32;
        for (len, salt) in [(b * 2.2, 0x183), (b * 1.0, 0x184)] {
            let x = q.p.x + 0.35 * b * s.fbm(q.p, b * 3.0, 3, 0.8, 331) + 0.4 * b * salt as f32;
            let (lane, a, z) = s.stretch(x, len, 0.95, 0.0, 0, salt, true, true);
            // Few lanes have springs, and those stand in groups. Its water may reach past the next one below.
            let tall = b * 11.0;
            let (mut spring, _, mut top) = s.stretch(q.p.y, tall, 0.95, 0.0, lane, salt ^ 0x40, false, true);
            for _ in 0..2 {
                let down = top - q.p.y;
                let live = smoothstep(0.72, 1.05, r(spring, 1) + 1.1 * s.fbm(Vec3::new(q.p.x, top, 0.0), b * 7.0, 2, 0.8, 332));
                let half = 0.5 * (z - a) * lerp(0.35, 1.0, smoothstep(0.0, b * 4.0, down)) * lerp(0.5, 1.0, r(spring, 2));
                let off = ((x - (a + z) * 0.5) / half).abs();
                let run = live * smoothstep(-0.1 * b, 0.8 * b, down + 0.5 * b * comb) * (-down.max(0.0) / (b * lerp(1.5, 8.0, r(spring, 3).powi(2)))).exp();
                wet = wet.max(run * smoothstep(1.0, 0.35, off + 0.5 * comb));
                let up = s.stretch(top + b * 0.01, tall, 0.95, 0.0, lane, salt ^ 0x40, false, true);
                (spring, top) = (up.0, up.2);
            }
        }
        c = c.lerp(dark, 0.70 * self.age.sqrt() * smoothstep(0.15, 0.75, 0.7 * where_ + 0.5 * wide + 0.25 * comb));
        c *= Vec3::ONE.lerp(Vec3::new(0.30, 0.29, 0.29), (wet * (0.6 + 0.6 * self.age)).min(0.9));
        (h, c)
    }
    fn slabs(&self, s: &Space, q: &Spot, bent: Vec3) -> (f32, Vec3) {
        let b = self.block;
        let (pale, dark) = self.shades();
        let k = self.slant(s.wrap);
        // Metres across the slabs, times `long`.
        let long = (1.0 + k * k).sqrt();
        let v = bent.y + k * q.p.x;
        let hold = |id: u32, cell: f32| smoothstep(-0.30, 0.15, s.fbm(q.p + Vec3::Z * r(id, 51) * 300.0, cell, 3, 0.8, 331));
        // Each slab leans out towards its upper rim and breaks off there. Some are thick, some split into thin ones.
        let (id, lo, hi) = s.stretch(v, b * 2.4 * long, 0.95, 0.0, 0, 0x191, false, true);
        let up = (v - lo) / (hi - lo);
        let power = smoothstep(0.25, 0.95, r(id, 52)) * hold(id, b * 7.0);
        let mut h = b * 0.75 * power * up * smoothstep(0.0, 0.07 * b * long, hi - v);
        if r(id, 53) < 0.45 {
            let (thin, a, z) = s.stretch(v, b * 0.42 * long, 0.95, 0.0, 0, 0x192, false, true);
            let on = hold(thin, b * 2.5) * r(thin, 54);
            h += b * 0.16 * on * (v - a) / (z - a) * smoothstep(0.0, 0.03 * b * long, z - v);
        }
        // Breaks across a slab stop at its rims, and leave steps like stairs.
        // Square to the slabs, unless the tile has to fit itself.
        let cross = q.p.y - if s.wrap.is_none() { q.p.x / k } else { 0.0 } + 0.15 * b * s.fbm(q.p, b, 3, 0.8, 332);
        let piece = |x: f32| s.stretch(x, b * 5.0, 0.95, 0.0, id, 0x193, false, true);
        let (part, a, z) = piece(cross);
        // Half the slabs run on without a break.
        let broken = b * 0.34 * smoothstep(0.45, 0.65, r(id, 60)) * hold(id, b * 4.0);
        let out = |p: u32| broken * (r(p, 55) - 0.5);
        h += step([cross - a, z - cross], [out(piece(a - b * 0.01).0), out(part), out(piece(z + b * 0.01).0)], 0.08 * b);
        let mut c = Vec3::ONE.lerp(pale, 0.35 * smoothstep(0.55, 0.95, r(id, 57)) * hold(id, b * 5.0)).lerp(dark, 0.40 * smoothstep(0.45, 0.05, r(id, 57))) * (1.0 + 0.5 * broken / b * (r(part, 58) - 0.5));
        // Iron runs out of a few slabs, and quartz fills a few cracks.
        let rust = smoothstep(0.10, 0.50, s.fbm3(q.p, Vec3::new(b * 1.1, b * 4.0, b * 1.1), 4, 0.6, 333) + 0.35 * s.fbm(q.p, b * 8.0, 2, 0.9, 334));
        c = c.lerp(c * Vec3::new(1.45, 0.92, 0.58), rust * self.age);
        let (vein, a, _) = s.stretch(v + 0.5 * b * s.fbm(q.p, b * 2.5, 3, 0.8, 335), b * 7.0 * long, 0.95, 0.0, 0, 0x194, false, true);
        let d = v + 0.5 * b * s.fbm(q.p, b * 2.5, 3, 0.8, 335) - a;
        c = c.lerp(Vec3::splat(2.3), 0.6 * (r(vein, 59) < 0.5) as u32 as f32 * hold(vein, b * 3.0) * smoothstep(0.06 * b * long, 0.02 * b * long, d));
        (h, c)
    }
    fn columns(&self, s: &Space, q: &Spot, bent: Vec3) -> (f32, Vec3) {
        let b = self.block;
        let (pale, dark) = self.shades();
        // Lava flows on top of each other. Each cooled into columns, or into rubble where water reached it.
        let (flow, lo, hi) = s.stretch(bent.y, b * 7.5, 0.95, 0.0, 0, 0x1a1, false, true);
        let neat = smoothstep(0.75, 0.55, (bent.y - lo) / (hi - lo) + 0.25 * s.fbm(q.p, b * 2.0, 3, 0.8, 341) + 0.3 * (r(flow, 61) - 0.5));
        let x = q.p.x + 0.5 * b * s.fbm(q.p, b * 5.0, 2, 1.0, 342);
        let (id, a, z) = s.stretch(x, b * 0.55, 0.6, 0.0, flow, 0x1a2, true, true);
        let t = ((x - a) / (z - a)) * 2.0 - 1.0;
        // Whole columns have broken off in places.
        let gone = smoothstep(0.62, 0.70, r(id, 62)) * smoothstep(0.0, 0.15, s.fbm(q.p + Vec3::Z * r(id, 63) * 200.0, b * 3.0, 2, 0.8, 343));
        let h = neat * b * (0.16 * (1.0 - t * t) - 0.30 * gone) + (1.0 - neat) * b * 0.35 * s.facets(q.p, Vec3::splat(b * 0.7), 0.03, 344) + b * 0.35 * smoothstep(0.0, 0.2 * b, bent.y - lo) * (-(bent.y - lo) / (b * 1.5)).exp();
        let mut c = Vec3::ONE * (1.0 + neat * 0.22 * (r(id, 64) - 0.5));
        let old = s.fbm(q.p, b * 6.0, 4, 0.8, 345);
        c = c.lerp(pale, 0.5 * smoothstep(0.0, 0.4, old)).lerp(dark, 0.5 * smoothstep(0.0, 0.4, -old));
        (h, c)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;
    #[test]
    fn pigment_flat_cliffs_ignore_crack_depth() {
        let s = Space { wrap: None, seed: 1, variant: 0, least: 0.1 };
        for kind in [RockKind::Limestone, RockKind::Granite] {
            let flat = Cliff { relief: 0.0, cracks: 0.0, ..Cliff::of(kind) };
            let split = Cliff { cracks: 1.5, ..flat.clone() };
            for i in 0..4096 {
                let q = Spot::flat((i % 128) as f32 * 0.39, (i / 128) as f32 * 1.35);
                assert_eq!(flat.forms(&s, &q), split.forms(&s, &q), "{kind:?} at {:?}", q.p);
            }
        }
    }

    #[test]
    fn pigment_no_band_at_base_of_lava_flow() {
        let c = Cliff { relief: 0.0, ..Cliff::of(RockKind::Basalt) };
        let s = Space { wrap: None, seed: 1, variant: 0, least: 0.1 };
        let q = Spot::flat(1.0, 2.0);
        let (_, lo, _) = s.stretch(q.p.y, c.block * 7.5, 0.95, 0.0, 0, 0x1a1, false, true);
        // Keep the same stone and column. Move the flow boundary under it.
        let at = |offset| c.columns(&s, &q, q.p.with_y(lo + c.block * offset)).1;
        assert_eq!(at(0.001), at(0.12));
    }

    /// Narrow pillars stand next to wide ones, and the wall must not jump between them.
    #[test]
    fn wide_granite_has_no_false_step() {
        let c = Cliff::of(RockKind::Granite);
        let far = (0..80u32).into_par_iter().map(|line| {
            let seed = [2686, 1, 2, 3][line as usize % 4];
            let s = Space { wrap: None, seed, variant: 0, least: 0.1 };
            let y = if line == 0 { 3.0 } else { line as f32 * 1.21 };
            let h = |i: u32| c.massive(&s, &Spot::flat(i as f32 * 0.001, y)).0;
            let mut last = h(0);
            (1..100_000).map(|i| { let v = h(i); let d = (v - last).abs(); last = v; (d, i as f32 * 0.001, y, seed) }).fold((0.0, 0.0, 0.0, 0), |a, b| if b.0 > a.0 { b } else { a })
        }).reduce(|| (0.0, 0.0, 0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
        assert!(far.0 < 0.02, "wall jumps by {} m at x {} y {} of seed {}", far.0, far.1, far.2, far.3);
    }
}
