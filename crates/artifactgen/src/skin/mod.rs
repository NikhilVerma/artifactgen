//! Surfaces for shapes you already have. One set of materials feeds repeating tiles (`generate_sheet`) and
//! a mesh of your own (`weather`), so a cliff, the wall beside it and the rubble below look like one place.
mod blocks;
mod bvh;
mod chip;
mod dress;
mod forms;
mod lay;
mod more;
mod piece;
mod ruin;
mod space;
mod sheet;
mod snow;
mod stuff;
mod timber;
mod wall;

pub use dress::{WeatherError, WeatherParams, Weathered, weather};
pub use lay::{LAY_WGSL, Laying, Tap, meet, moss};
pub use more::{Cover, Ice, Powder, Road, Roof};
pub use snow::{SNOW_METRES, Snow, ice_sheet, icicles, snow_sheet};
pub(crate) use bvh::Bvh;
pub(crate) use piece::nets;
pub use piece::{Piece, PieceLod};
pub use timber::{Cut, Timber, generate_timber};
pub use wall::{WallParams, fallen, fallen_blocks, generate_wall};
pub(crate) use wall::{come_down, laid_out};
pub use sheet::{Heights, Sheet, SheetParams, Spread, generate_sheet};
pub use space::Space;
pub use stuff::{Bark, Block, Cliff, Look, Masonry, Material, Metal, Plaster, Spot, Style, TreeKind};
use crate::util::*;
use crate::moss::{Patch, dome};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// What settles on a surface over the years. None of it is a hole, so all of it stays flat, except moss, which has cushions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Growth {
    /// Paler, rubbed outer edges.
    pub wear: f32,
    /// Dirt in corners, joints and hollows.
    pub dirt: f32,
    /// Dark runs below ledges and wall tops.
    pub drips: f32,
    pub moss: f32,
    /// Soil splashed up at the foot.
    pub soil: f32,
}
impl Default for Growth {
    fn default() -> Self {
        Growth { wear: 0.5, dirt: 0.5, drips: 0.5, moss: 0.0, soil: 0.5 }
    }
}
impl Growth {
    pub const NONE: Growth = Growth { wear: 0.0, dirt: 0.0, drips: 0.0, moss: 0.0, soil: 0.0 };
    /// How well moss could live here, 0..1. Damp has causes: soil at the foot, water that runs down, shade below a ledge, a face
    /// that looks up. Where none of them is near, the wall stays bare unless `moss` is high.
    fn damp(&self, s: &Space, q: &Spot) -> f32 {
        if self.moss <= 0.0 {
            return 0.0;
        }
        let m = self.moss.min(1.0);
        let line = q.p.with_y(0.0);
        // It climbs higher in some places than in others. A tile does not know where its foot is, so it takes a middle way.
        let foot = if s.wrap.is_some() { 0.4 } else { smoothstep(2.0, 0.0, q.high / ((0.20 + 1.7 * m) * (2.3 * s.fbm(line, 4.5, 4, 0.75, 207)).exp2())) };
        let dry = (1.0 - 0.75 * foot) * (1.0 - 0.8 * q.drip) * (1.0 - 0.5 * smoothstep(0.1, 0.7, 1.0 - q.open)) * (1.0 - 0.6 * smoothstep(0.0, 0.8, q.n.y));
        (0.9 * (1.0 - dry) + 0.22 * s.fbm(q.p, 2.4, 3, 0.8, 201) + 0.17 * s.fbm(q.p, 0.6, 5, 0.6, 208) + lerp(-0.30, 0.85, m.powf(1.3))).clamp(0.0, 1.0)
    }
    /// How well moss can hold on here, 0..1: joints, cracks and the upper rims of stones. `up`: how much the relief looks up.
    /// Faces are a little uneven, so cushions have ragged rims.
    fn hold(s: &Space, q: &Spot, grip: f32, up: f32) -> f32 {
        (0.48 * grip + 0.28 * smoothstep(0.2, 1.2, up) + 0.26 + 0.34 * s.fbm(q.p, 0.07, 5, 0.45, 209)).clamp(0.0, 1.0)
    }
    /// Water on a wall of this height: it comes over the top here and there, and out of a few leaks further down. 0..1.
    fn water(s: &Space, q: &Spot, tall: f32) -> f32 {
        let line = q.p.with_y(0.0);
        let sway = 0.10 * s.fbm(q.p, 0.8, 3, 0.7, 211);
        // Most of the top stays dry. The more water comes, the further it runs.
        let over = smoothstep(0.0, 0.55, s.fbm(line, 2.6, 4, 0.7, 210) + 0.4 * sway);
        let mut wet = over * (-(tall - q.high).max(0.0) / lerp(0.25, 0.16 * tall.min(30.0), over)).exp();
        let (id, a, b) = s.stretch(q.p.x + sway, 2.8, 0.9, 0.0, 0, 0x2f1, true, true);
        let r = |k: u32| unit(hash_u32(id ^ k));
        if r(1) < 0.45 {
            let down = tall * lerp(0.25, 0.92, r(2)) - q.high;
            // It spreads and thins out on its way.
            let wide = lerp(0.10, 0.35, r(4)) + 0.06 * down.max(0.0);
            let off = (q.p.x + sway - lerp(a, b, 0.5)) / wide;
            wet = wet.max(smoothstep(-0.04, 0.10, down) * (-down.max(0.0) / lerp(0.6, 4.0, r(3).powi(2))).exp() * (-off * off).exp());
        }
        wet
    }
    /// How much moss there is, 0..1. `up`: how much the relief looks up, 0 where nobody knows.
    fn moss_at(&self, s: &Space, q: &Spot, grip: f32, up: f32) -> f32 {
        if self.moss > 0.0 { lay::amount(self.damp(s, q), Self::hold(s, q, grip, up), 0.0) } else { 0.0 }
    }
    /// Lays that moss over a look. `broad`: how much there is within a few centimetres, so a small patch stays low and plain and only
    /// a wide one swells. `deep`: the strength of the relief, which cushions are part of. Returns how much is left.
    fn cushions(&self, s: &Space, q: &Spot, l: &mut Look, moss: f32, broad: f32, deep: f32) -> f32 {
        if moss <= 0.0 {
            return 0.0;
        }
        // In a joint it sinks and thins out here and there.
        let worn = smoothstep(-0.05, 0.45, s.fbm(q.p, 0.13, 3, 0.6, 212)) * smoothstep(0.2, 0.7, l.grip);
        let moss = moss * (1.0 - 0.58 * worn);
        let wide = smoothstep(0.55, 0.95, broad) * (1.0 - 0.7 * worn);
        // A small patch is a scatter of crumbs with stone between them. Each one stands up on its own and none shares a rim.
        let shoot = s.fbm(q.p, 0.0045f32.max(s.least * 1.5), 2, 0.5, 205);
        let (gap, _, at) = s.cells(q.p, Vec3::splat(0.05), 204);
        let crumbs = moss * (0.006 + 0.012 * smoothstep(0.75, 0.0, at.length()) + 0.004 * smoothstep(0.0, 0.2, gap) + 0.0025 * shoot);
        // A wide one is the same moss as on rocks.
        let n = if q.n == Vec3::ZERO { Vec3::Z } else { q.n };
        let m = Patch::new(s, q.p, n, moss, 1.0 - wide, s.least, 0.0);
        let mut top = m.top(Vec2::ZERO);
        let whole = m.cover(s, &top, s.least);
        let cushion = whole * moss * (0.002 + top.height + 0.45 * dome(s, q.p) + m.shoots(s, Vec2::ZERO, s.least));
        let cover = lerp(smoothstep(0.15, 0.6, moss + 0.3 * shoot), whole, wide);
        // The tip of a crumb is its young growth.
        top.young = lerp((0.42 + 0.75 * shoot).clamp(0.0, 1.0), top.young, wide);
        let c = m.pigment(s, &top, s.least);
        // Drier than on a rock: more olive, less green.
        let c = c.lerp(hex(0x565330) * lerp(0.75, 1.25, smoothstep(0.03, 0.18, c.y)), 0.30);
        l.color = l.color.lerp(c, cover);
        l.height += deep * lerp(crumbs, cushion, wide);
        l.rough = lerp(l.rough, 0.97, cover);
        moss
    }
    /// Lays it all over a look. Returns the mask: grip, dirt, drips, moss.
    pub fn dress(&self, s: &Space, q: &Spot, l: &mut Look) -> [f32; 4] {
        let grip = l.grip;
        let [a, b, c] = self.stain(s, q, l);
        let moss = self.moss_at(s, q, grip, 0.0);
        // Nobody knows the neighbours here. Where it is damp enough without the ragged part, the patch is a wide one.
        let broad = if moss > 0.0 { lay::amount(self.damp(s, q), 0.26 + 0.48 * grip, 0.0) } else { 0.0 };
        [a, b, c, self.cushions(s, q, l, moss, broad, 1.0)]
    }
    /// The flat part of it: grip, dirt and drips.
    fn stain(&self, s: &Space, q: &Spot, l: &mut Look) -> [f32; 3] {
        let patch = s.fbm(q.p, 0.30, 4, 0.6, 202);
        let grip = l.grip;
        // Edges: dust-pale where hands, carts and weather rub.
        let rub = self.wear * smoothstep(0.035, 0.004, q.edge + 0.012 * patch);
        let grey = l.color.dot(Vec3::new(0.21, 0.72, 0.07));
        l.color = l.color.lerp(l.color.lerp(Vec3::splat(grey), 0.35) * 1.45, rub * 0.75);
        // Dirt: whatever rain cannot rinse.
        let shut = smoothstep(0.85, 0.35, q.open) + 0.6 * smoothstep(0.14, 0.0, q.nook) + 0.35 * grip;
        let dirt = (self.dirt * shut * (0.75 + 0.6 * patch)).clamp(0.0, 0.9);
        l.color = l.color.lerp(hex(0x3d342a) * (1.0 + 0.2 * patch), dirt * 0.65);
        // Runs of algae, soot and lime.
        let lane = s.fbm3(q.p, Vec3::new(0.055, 1.9, 0.055), 4, 0.6, 203);
        let run = (self.drips * q.drip * smoothstep(-0.45, 0.45, lane)).min(1.0);
        l.color = l.color.lerp(l.color * Vec3::new(0.34, 0.34, 0.31), run * 0.85);
        l.rough = lerp(l.rough, l.rough * 0.88, run);
        let foot = 0.16 + 0.10 * patch + 0.05 * lane;
        let mud = self.soil * smoothstep(foot * 1.8, 0.0, q.high) * (0.75 + 0.5 * patch).min(1.0);
        l.color = l.color.lerp(hex(0x5a4934) * (1.0 + 0.25 * patch), mud * 0.85);
        l.rough = lerp(l.rough, 0.96, mud.max(dirt));
        [grip, dirt.max(mud), run]
    }
}
