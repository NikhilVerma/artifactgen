//! Surfaces for shapes you already have. One set of materials feeds repeating tiles (`generate_sheet`) and
//! a mesh of your own (`weather`), so a cliff, the wall beside it and the rubble below look like one place.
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
pub use lay::{LAY_WGSL, Laying, Tap, meet};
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
use glam::Vec3;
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
    /// How high moss stands here, 0..1, before any texture.
    fn moss_at(&self, s: &Space, q: &Spot, grip: f32) -> f32 {
        if self.moss <= 0.0 {
            return 0.0;
        }
        let damp = 0.40 * (1.0 - q.open) + 0.45 * smoothstep(0.0, 0.8, q.n.y) + 0.40 * grip + 0.25 * smoothstep(1.2, 0.0, q.high) + 0.25 * q.drip;
        let patch = s.fbm(q.p, 0.75, 5, 0.65, 201);
        smoothstep(0.0, 0.16, patch + damp - lerp(1.45, -0.15, self.moss.min(1.0)))
    }
    /// Lays it all over a look. Returns the mask: grip, dirt, drips, moss.
    pub fn dress(&self, s: &Space, q: &Spot, l: &mut Look) -> [f32; 4] {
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
        let moss = self.moss_at(s, q, grip);
        if moss > 0.0 {
            // Cushions of shoots. Tips catch light, gaps stay dark, and thin moss at the rim dries out.
            let (gap, id, at) = s.cells(q.p, Vec3::splat(0.05), 204);
            let shoot = s.fbm(q.p, 0.0045f32.max(s.least * 1.5), 2, 0.5, 205);
            let dome = smoothstep(0.75, 0.0, at.length());
            let tone = 0.5 + 0.5 * s.fbm(q.p, 0.16, 4, 0.6, 206);
            let c = hex(0x252b12).lerp(hex(0x66702f), (0.05 + 0.60 * tone + 0.45 * shoot + 0.20 * unit(id)).clamp(0.0, 1.0)) * lerp(0.55, 1.05, dome);
            let c = c.lerp(hex(0x8a7436), 0.5 * (1.0 - moss) + 0.35 * smoothstep(0.62, 0.9, tone));
            l.color = l.color.lerp(c, smoothstep(0.15, 0.6, moss + 0.3 * shoot));
            l.height += moss * (0.006 + 0.012 * dome + 0.004 * smoothstep(0.0, 0.2, gap) + 0.0025 * shoot);
            l.rough = lerp(l.rough, 0.97, moss);
        }
        [grip, dirt.max(mud), run, moss]
    }
}
