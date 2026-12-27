//! Roofs, trodden roads and ice.
use super::{piece::*, space::Space, stuff::*};
use crate::rock::RockKind;
use crate::util::*;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Cover {
    Slate,
    Shingle,
    Thatch,
}
impl Cover {
    pub const ALL: [Cover; 3] = [Self::Slate, Self::Shingle, Self::Thatch];
}
/// Laid in rows that overlap like scales. Up the picture is up the roof.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Roof {
    pub cover: Cover,
    /// Width of a tile, and how much of each row shows, in metres.
    pub tile: Vec2,
    pub age: f32,
    pub tint: Vec3,
}
impl Default for Roof {
    fn default() -> Self {
        Roof::of(Cover::Slate)
    }
}
impl Roof {
    pub fn of(cover: Cover) -> Roof {
        let tile = match cover { Cover::Slate => Vec2::new(0.24, 0.17), Cover::Shingle => Vec2::new(0.13, 0.19), Cover::Thatch => Vec2::new(0.30, 0.42) };
        Roof { cover, tile, age: 0.5, tint: Vec3::ONE }
    }
    /// The tile that shows at a place: its name, metres above its lower edge, metres to its nearest side, how thick it is.
    fn tile(&self, s: &Space, uv: Vec2) -> (u32, f32, f32, f32) {
        let (w, e) = (self.tile.x, self.tile.y);
        // An even number, since every other row is shifted.
        let rows = s.wrap.map(|k| (k.y / e * 0.5).round().max(1.0) * 2.0); 
        let e = rows.map_or(e, |r| s.wrap.unwrap().y / r);
        let top = (uv.y / e).floor() as i32 + 1;
        for back in 0..4 {
            let row = top - back;
            let name = rows.map_or(row, |r| row.rem_euclid(r as i32)) as u32;
            let keep = rows.is_some_and(|r| name < 1 || name as f32 >= r - 1.0);
            let shift = (row & 1) as f32 * 0.5 + 0.2 * (unit(hash_u32(name ^ 0x3a1)) - 0.5);
            let loose = if self.cover == Cover::Shingle { 0.75 } else { 0.12 };
            let (id, x0, x1) = s.stretch(uv.x, w, loose, shift, hash_u32(name), 0x81, true, keep);
            let id = hash_u32(id ^ hash_u32(name));
            let r = |k: u32| unit(hash_u32(id ^ k));
            // Some have slipped, and each hangs a little askew.
            let slip = (r(1) - 0.5) * 0.14 * e + if r(2) < 0.05 * self.age { 0.35 * e } else { 0.0 } + (uv.x - (x0 + x1) * 0.5) * (r(3) - 0.5) * 0.10;
            let chip = s.fbm(uv.extend(id as f32 % 97.0), 0.04, 4, 0.7, 82) * 0.010 * (0.4 + self.age) + 0.010 * smoothstep(0.02, 0.0, (uv.x - x0).min(x1 - uv.x)) * r(4);
            let low = row as f32 * e - slip + chip;
            let side = (uv.x - x0).min(x1 - uv.x) - 0.0015 - 0.002 * r(5);
            if uv.y >= low && side > 0.0 && r(6) > 0.012 * self.age {
                return (id, uv.y - low, side, lerp(0.7, 1.3, r(7)));
            }
        }
        (0, 1.0, 0.0, 0.0)
    }
    /// How far whole rows of straw stray up and down.
    fn wander(&self, s: &Space, g: Vec3) -> f32 {
        s.fbm3(g, Vec3::new(0.8, 2.0, 1.0), 2, 0.8, 79) * 0.05
    }
    /// Thatch as a mesh can show it: rows that swell towards their foot, and soft bundles. It has no jumps, since a jump that
    /// is narrower than a few cells turns into pits. The ragged ends of the straw belong to the texture.
    fn swell(&self, s: &Space, uv: Vec2, z: f32) -> f32 {
        let g = uv.extend(z);
        let (_, lo, hi) = s.stretch(uv.y + self.wander(s, g), self.tile.y, 0.15, 0.0, 0, 0x85, false, true);
        let up = (uv.y + self.wander(s, g) - lo) / (hi - lo);
        // Falls all the way up the row, and climbs back onto the foot of the next.
        let foot = 1.0 - smoothstep(0.0, 0.72, up) + smoothstep(0.72, 1.0, up);
        0.010 + 0.022 * foot + 0.009 * s.fbm3(g, Vec3::new(0.11, 0.9, 1.0), 2, 0.7, 78)
    }
    /// The broad shape of thatch: height without single straws, how far up its row, the row, and the bundle.
    fn thatch(&self, s: &Space, uv: Vec2, g: Vec3) -> (f32, f32, u32, f32) {
        let bent = uv + Vec2::new(s.fbm3(g, Vec3::new(0.10, 0.5, 1.0), 3, 0.7, 83) * 0.03, s.fbm3(g, Vec3::new(0.05, 0.25, 1.0), 4, 0.5, 84) * 0.09 + self.wander(s, g));
        let (row, lo, hi) = s.stretch(bent.y, self.tile.y, 0.15, 0.0, 0, 0x85, false, true);
        let up = (bent.y - lo) / (hi - lo);
        let bunch = s.fbm3(g + Vec3::Z * (row % 89) as f32, Vec3::new(0.055, 0.45, 1.0), 3, 0.6, 87);
        (0.050 * (1.0 - up) + 0.012 * bunch, up, row, bunch)
    }
    /// The lower edge of a roof as a strip with real thickness, since it shows against the sky. It lies flat: x runs along
    /// the eave, y points out of the roof, and the roof goes on towards -z. Tiles hang over z = 0 by a few centimetres.
    pub fn eave(&self, length: f32, seed: u32, texture_size: u32, triangles: u32) -> Piece {
        let clock = Clock::start();
        let e = self.tile.y;
        let deep = if self.cover == Cover::Thatch { 0.5 } else { e * 1.6 };
        let under = if self.cover == Cover::Thatch { 0.22 } else { 0.004 };
        let cell = if self.cover == Cover::Thatch { 0.012 } else { 0.0035f32.max((length * deep / 90_000.0).sqrt()) };
        let s = Space::solid(seed, cell * 2.0);
        // Far enough up that no row starts below the edge. Straw rows wander, so there the edge cuts through the middle of one.
        let first = if self.cover == Cover::Thatch { e * 0.55 } else { e };
        let up = |p: Vec3| Vec2::new(p.x, -p.z + first);
        let field = |p: Vec3| {
            let uv = up(p);
            let q = Spot { p, n: Vec3::Y, uv, edge: 9.0, nook: 9.0, corner: None, open: 1.0, drip: 0.0, high: 9.0, stone: None };
            let (top, rim) = if self.cover == Cover::Thatch {
                // The mesh carries bundles; single straws are thinner than its cells and belong to the texture.
                // Trimmed with a knife, so the front is nearly flat and leans back towards its foot.
                let g = Vec3::new(p.x, p.y * 0.35, seed as f32);
                let rag = s.fbm(g, 0.12, 2, 0.5, 97) * 0.012 + s.fbm(g, 0.6, 2, 0.7, 98) * 0.03;
                (self.swell(&s, uv, 0.0), p.z - rag - (p.y + under).max(0.0) * 0.3 + p.y.max(0.0) * 0.55)
            } else {
                let t = self.tile(&s, uv);
                // Rows below the first are not there.
                let gone = t.3 == 0.0 || uv.y - t.1 < e * 0.7;
                (if t.3 == 0.0 { -under - 0.01 } else { self.at(&s, &q).height }, if gone { 0.006 } else { -(t.1.min(t.2)) })
            };
            (p.y - top).max(-under - p.y).max(rim).max(-p.x).max(p.x - length).max(-p.z - deep)
        };
        let (pos, idx) = nets_soft(Vec3::new(-0.01, -under - 0.01, -deep - 0.01), Vec3::new(length + 0.01, 0.12, e * 0.5 + 0.1), cell, if self.cover == Cover::Thatch { 1 } else { 0 }, &field);
        finish(levels(pos, idx, triangles as usize, 3), texture_size, seed, &|p, n| Spot { p, n: if n.y > 0.4 && self.cover != Cover::Thatch { Vec3::Y } else { n }, uv: up(p) + Vec2::new(0.0, p.y.min(0.0)), edge: 9.0, nook: 9.0, corner: None, open: 1.0, drip: 0.0, high: 9.0, stone: None }, &|s, q| {
            let mut l = self.at(s, q);
            if self.cover == Cover::Thatch {
                // Seen from the front, straw is a wall of cut ends.
                let end = s.fbm(q.p, 0.007, 2, 0.5, 98);
                let tuft = s.fbm(q.p, 0.05, 3, 0.6, 99);
                let front = smoothstep(0.62, 0.38, q.n.y);
                let c = hex(0xa08a60).lerp(hex(0x6f6452), self.age * 0.7) * (0.92 + 0.55 * end + 0.25 * tuft);
                // The mesh already has the broad shape.
                let fine = l.height - self.thatch(s, q.uv, q.uv.extend(q.p.z)).0;
                return Look { color: l.color.lerp(c.max(Vec3::splat(0.01)) * self.tint, front), height: lerp(fine, 0.003 * end, front), ..l };
            }
            if q.n.y < 0.5 { l.height = 0.0; if l.color == hex(0x1c1814) { l.color = hex(0x6b5a45) * self.tint } }
            l
        }, &super::Growth::NONE, 0.25, clock)
    }
    pub(super) fn at(&self, s: &Space, q: &Spot) -> Look {
        let g = q.uv.extend(q.p.z);
        if self.cover == Cover::Thatch {
            // Bundles of straw, combed down the roof. Each layer ends in a thick, ragged brush.
            let (base, up, row, bunch) = self.thatch(s, q.uv, g);
            let shade = (row % 89) as f32;
            let straw = s.fbm3(g + Vec3::Z * shade, Vec3::new(0.007, 0.28, 1.0), 3, 0.35, 86);
            let broad = s.fbm(g, 0.9, 4, 0.7, 88);
            let old = (self.age + 0.35 * broad).clamp(0.0, 1.0);
            let c = hex(0x9a8257).lerp(hex(0x7b7060), smoothstep(0.1, 0.8, old)).lerp(hex(0x4b443a), smoothstep(0.65, 1.1, old));
            let c = c * (1.0 + 0.38 * straw + 0.18 * bunch) * lerp(0.62, 1.0, smoothstep(0.0, 0.16, up));
            return Look { color: c * self.tint, height: base + 0.004 * straw, rough: 0.95, metal: 0.0, grip: smoothstep(0.85, 1.0, up) * 0.6, ..Look::default() };
        }
        let (id, up, side, thick) = self.tile(s, q.uv);
        if thick == 0.0 {
            // A lost tile: battens and dark.
            return Look { color: hex(0x1c1814), height: -0.012, rough: 0.95, metal: 0.0, grip: 0.4, ..Look::default() };
        }
        let r = |k: u32| unit(hash_u32(id ^ k));
        let own = g + Vec3::Z * ((id % 613) as f32 * 0.37);
        let (c, thickness, relief, rough);
        if self.cover == Cover::Slate {
            thickness = 0.009;
            // Slate splits in shells, so its face has low steps with curved rims.
            let shell = s.fbm(own, 0.10, 4, 0.7, 89) * 6.0;
            relief = (shell.floor() * 0.6 + smoothstep(0.8, 1.0, shell - shell.floor())) * 0.0006 + s.fbm(own, 0.03, 4, 0.6, 90) * 0.0008;
            let (k, ro) = stone(s, RockKind::Slate, own, id, 0.9);
            let spot = smoothstep(0.30, 0.50, s.fbm(g, 0.05, 4, 0.55, 91) + 0.25 * s.fbm(g, 0.6, 3, 0.7, 92));
            c = k.lerp(hex(0xa3a596), spot * self.age * 0.8);
            rough = lerp(ro * 0.85, 0.93, spot * self.age);
        } else {
            thickness = 0.013;
            let grain = s.fbm3(own, Vec3::new(0.005, 0.16, 1.0), 3, 0.5, 93);
            let split = smoothstep(0.55, 0.70, s.noise3(own, Vec3::new(0.022, 0.34, 1.0), 94)) * smoothstep(0.12, 0.0, up);
            relief = grain * 0.0011 - split * 0.004 + (r(8) - 0.5) * 0.10 * (q.uv.x * 0.0 + side.min(0.03)) + 0.004 * r(9) * smoothstep(0.08, 0.0, up);
            let wood = hex(0x8a6a48).lerp(hex(0x6b5644), r(10));
            let grey = hex(0x8b8880).lerp(hex(0x5f5a53), r(11));
            c = wood.lerp(grey, (0.35 + 0.75 * self.age + 0.25 * grain).clamp(0.0, 1.0)) * (1.0 + 0.22 * grain) * (1.0 - 0.6 * split);
            rough = 0.9;
        }
        // The lower end lies on two rows below, so every tile stands up a little towards its edge.
        let height = thickness * thick * (1.0 + 1.0 * (1.0 - up / (self.tile.y * 1.4)).clamp(0.0, 1.0)) + relief - 0.003 * smoothstep(0.004, 0.0, side);
        let wet = smoothstep(0.05, 0.0, up) * 0.30;
        Look { color: c * (1.0 - wet) * (1.0 + 0.14 * (r(12) - 0.5)) * self.tint, height, rough, metal: 0.0, grip: smoothstep(0.006, 0.0, side.min(up)), ..Look::default() }
    }
}

/// Earth that carts, hooves and feet have used for years. It runs up the picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Road {
    pub earth: Vec3,
    pub ruts: f32,
    /// Metres between the two wheels.
    pub track: f32,
    pub hooves: f32,
    pub stones: f32,
    pub stone_kind: RockKind,
    /// How high the water stands in the low places, 0..1.
    pub puddles: f32,
}
impl Default for Road {
    fn default() -> Self {
        Road { earth: hex(0x6a5540), ruts: 0.7, track: 1.4, hooves: 0.6, stones: 0.5, stone_kind: RockKind::Limestone, puddles: 0.5 }
    }
}
impl Road {
    pub(super) fn at(&self, s: &Space, q: &Spot) -> Look {
        let g = q.uv.extend(0.0);
        let mid = s.wrap.map_or(0.0, |w| w.x * 0.5);
        let sway = s.fbm3(g, Vec3::new(9.0, 2.2, 1.0), 3, 0.7, 301) * 0.10;
        let x = q.uv.x - mid + sway;
        let mut h = s.fbm(g, 0.8, 6, 0.8, 302) * 0.022 + s.fbm(g, 0.05, 4, 0.6, 303) * 0.0035;
        let mut packed = 0f32;
        for side in [-0.5, 0.5] {
            // Wheels never take quite the same line, so a rut is a bundle of smaller ones.
            for (k, w, deep) in [(0.0, 0.10, 0.055), (0.07, 0.045, 0.020), (-0.09, 0.04, 0.016)] {
                let off = x - side * self.track - k + s.noise3(g, Vec3::new(9.0, 1.1, 1.0), 304u32.wrapping_add_signed((k * 100.0) as i32) + (side > 0.0) as u32) * 0.05;
                let d = (off / w).abs();
                let live = 0.7 + 0.5 * s.noise3(g, Vec3::new(9.0, 1.7, 1.0), 309u32.wrapping_add_signed((k * 100.0) as i32));
                h += self.ruts * live * deep * (-(1.0 - smoothstep(0.75, 1.15, d)) + 0.45 * smoothstep(0.9, 1.2, d) * smoothstep(2.0, 1.3, d));
                packed = packed.max((1.0 - smoothstep(0.7, 1.1, d)) * live * self.ruts);
            }
        }
        // Hoof prints: a horseshoe pushed in, with a rim of mud squeezed out.
        let (_, id, at) = s.cells(g, Vec3::new(0.27, 0.33, 1e3), 312);
        let r = |k: u32| unit(hash_u32(id ^ k));
        let path = smoothstep(1.9, 0.6, x.abs() / self.track.max(0.1) * 2.0);
        if r(1) < self.hooves * lerp(0.25, 0.95, path) {
            let p = Vec2::from_angle((r(2) - 0.5) * 0.9).rotate(at.truncate() * Vec2::new(0.27, 0.33));
            let size = lerp(0.052, 0.066, r(3));
            let d = Vec2::new(p.x, p.y * if p.y < 0.0 { 0.75 } else { 0.92 }).length() / size;
            let frog = smoothstep(0.30, 0.10, (p.x.abs() / size) + 0.4 * (p.y / size + 0.3)) * smoothstep(0.9, 0.6, d);
            let deep = 0.022 * lerp(0.5, 1.2, r(4));
            h += deep * (-(1.0 - smoothstep(0.82, 1.0, d)) + 0.35 * frog + 0.35 * smoothstep(0.95, 1.1, d) * smoothstep(1.6, 1.15, d));
            packed = packed.max(0.7 * (1.0 - smoothstep(0.8, 1.0, d)));
        }
        let broad = s.fbm(g, 1.3, 4, 0.7, 313);
        let crumb = s.fbm(g, 0.012, 3, 0.5, 314);
        let mut c = self.earth * (1.0 + 0.20 * broad + 0.16 * crumb + 5.0 * h.clamp(-0.05, 0.03));
        let mut rough = lerp(0.95, 0.80, packed);
        // Stones trodden in until only their tops show.
        for (size, salt, share) in [(0.11, 315u32, 0.20), (0.05, 316, 0.35), (0.022, 317, 0.45)] {
            if size * 0.4 < s.least { continue }
            let (gap, id, _) = s.cells(g + Vec3::new(s.noise(g, size * 0.7, 318), s.noise(g, size * 0.7, 319), 0.0) * size * 0.15, Vec3::new(size, size, 1e3), salt);
            if unit(hash_u32(id ^ 1)) < share * self.stones * (1.0 + 0.8 * broad) {
                let d = (gap - lerp(0.05, 0.22, unit(hash_u32(id ^ 2)))) * size;
                let t = smoothstep(0.0, size * 0.10, d);
                let top = size * 0.10 * (d / (size * 0.3)).clamp(0.0, 1.0).powf(0.6);
                h = lerp(h, h * 0.7 + top, t);
                let (k, kr) = stone(s, self.stone_kind, q.p + Vec3::Z * (id % 71) as f32, id, 0.8);
                c = c.lerp(k.lerp(self.earth, 0.30 + 0.25 * crumb.max(0.0)), t);
                rough = lerp(rough, kr, t);
            }
        }
        let level = lerp(-0.075, 0.004, self.puddles) + 0.012 * broad;
        let deep = level - h;
        // Mud darkens before the water starts.
        let damp = smoothstep(-0.030, 0.0, deep);
        c = c.lerp(c * Vec3::new(0.48, 0.46, 0.44), damp);
        rough = lerp(rough, 0.45, damp);
        if deep > 0.0 && self.puddles > 0.0 {
            let w = smoothstep(0.0, 0.003, deep);
            c = c.lerp(self.earth * 0.30, w * smoothstep(0.0, 0.03, deep) * 0.7);
            h = lerp(h, level, w);
            rough = lerp(rough, 0.04, w);
        }
        Look { color: c, height: h, rough, metal: 0.0, grip: damp * 0.5, ..Look::default() }
    }
}

/// Frozen waterfall or glacier: blue where it is thick and clear, white where air is caught in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ice {
    /// How far running water has built it up in columns.
    pub flutes: f32,
    /// Clear and blue at 1, milky at 0.
    pub clear: f32,
    pub snow: f32,
}
impl Default for Ice {
    fn default() -> Self {
        Ice { flutes: 0.7, clear: 0.6, snow: 0.35 }
    }
}
impl Ice {
    pub(super) fn at(&self, s: &Space, q: &Spot) -> Look {
        let g = q.uv.extend(0.0);
        let w = Vec3::new(s.fbm(g, 1.1, 3, 0.7, 321) * 0.16, 0.0, 0.0);
        let ridge = |c: f32, k: u32| 1.0 - s.noise3(g + w, Vec3::new(c, c * 9.0, 1.0), k).abs() * 1.7;
        let col = 0.8 * ridge(0.55, 322) + 0.2 * ridge(0.2, 323);
        let lump = s.fbm(g, 0.35, 4, 0.7, 325);
        let (gap, id, _) = s.cells(q.p + Vec3::splat(0.05) * lump, Vec3::splat(0.75), 326);
        let crack = smoothstep(0.012, 0.0, gap) * smoothstep(0.4, 0.9, unit(id));
        let milk = (1.0 - self.clear + 0.55 * s.fbm(g, 0.9, 4, 0.9, 327) + 0.30 * smoothstep(0.6, 1.0, col)).clamp(0.0, 1.0);
        let deep = hex(0x2f6f8e).lerp(hex(0x7fb3c4), smoothstep(-0.4, 0.6, lump));
        let mut l = Look { color: deep.lerp(hex(0xcfdde0), milk * 0.85).lerp(hex(0xe6eef0), crack * 0.6), height: self.flutes * (0.8 * smoothstep(0.1, 1.0, ridge(0.55, 322)) + 0.16 * ridge(0.2, 323)) * 0.16 + lump * 0.03, rough: lerp(0.09, 0.35, milk) + 0.2 * crack, metal: 0.0, grip: 0.0, ..Look::default() };
        let snow = self.snow * smoothstep(0.35, 0.75, q.n.y + 0.55 * smoothstep(0.1, 0.6, s.fbm(g, 0.25, 5, 0.6, 328) - 0.4 * col));
        l.color = l.color.lerp(hex(0xeef1f3), snow);
        l.rough = lerp(l.rough, 0.9, snow);
        l.height += 0.012 * snow;
        l
    }
}

/// Snow that has lain for a while.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Powder {
    /// Ripples that wind has cut.
    pub ripples: f32,
    /// Needles, dust and soot on it.
    pub dirt: f32,
}
impl Default for Powder {
    fn default() -> Self {
        Powder { ripples: 0.4, dirt: 0.15 }
    }
}
impl Powder {
    pub(super) fn at(&self, s: &Space, q: &Spot) -> Look {
        let g = q.uv.extend(0.0);
        let broad = s.fbm(g, 0.7, 4, 0.8, 331);
        let wave = s.fbm3(g + Vec3::new(broad * 0.08, 0.0, 0.0), Vec3::new(0.09, 0.32, 1.0), 3, 0.7, 332);
        let grain = s.fbm(g, 0.0035f32.max(s.least), 2, 0.4, 333);
        let clump = s.fbm(g, 0.045, 4, 0.55, 334);
        let speck = smoothstep(0.62, 0.70, s.noise(g, 0.012, 335)) * self.dirt;
        let c = hex(0xe9edf1).lerp(hex(0xd5dde6), smoothstep(-0.2, 0.7, -clump) * 0.5);
        Look { color: c.lerp(hex(0x6b5d4c), speck) * (1.0 + 0.02 * grain), height: broad * 0.012 + wave * 0.008 * self.ripples + clump * 0.003 + grain * 0.0006, rough: 0.82 + 0.1 * grain, metal: 0.0, grip: 0.0, ..Look::default() }
    }
}
