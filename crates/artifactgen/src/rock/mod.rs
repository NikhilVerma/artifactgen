//! A rock is made the way nature makes one: joints cut a block, impacts chip it, weather rounds it,
//! then water, lichen, moss and soil move in.
pub(crate) mod atlas;
pub(crate) mod bake;
mod bubbles;
mod chop;
pub(crate) mod decimate;
mod detail;
mod family;
mod field;
mod fit;
mod hull;
pub mod fracture;
pub mod lichen;
pub(crate) mod material;
mod outline;
mod presets;
mod seal;
mod shade;
mod solid;
mod store;
mod surface;

pub use bake::{BakedLod, RockAsset, generate, generate_mesh_only, generate_unless};
pub use field::RockField;
pub use detail::{Detail, generate_detail};
pub use family::{FamilyParams, Placed, RockFamily, Stone, generate_family, generate_together};
pub use fit::RockError;
pub use hull::Hull;
pub use chop::{Blow, Chop, ChopFace, Fall, Piece, Struck};
pub use outline::{Carve, Footprint, How, Outline};
pub use shade::{GroundShade, ground_shade, proud};
pub use store::generate_cached;
use bake::generate_small;
pub use presets::*;
use glam::Vec3;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum RockKind {
    Granite,
    Sandstone,
    Limestone,
    Basalt,
    Slate,
    Quartzite,
}
impl RockKind {
    pub const ALL: [RockKind; 6] = [Self::Granite, Self::Sandstone, Self::Limestone, Self::Basalt, Self::Slate, Self::Quartzite];
}

/// Every lever. Values run 0..1 unless noted. All of them act on the simulation, none on the lighting.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RockParams {
    pub seed: u32,
    pub kind: RockKind,
    /// Longest side in metres.
    pub size: f32,
    /// Proportions of the finished rock: x, height, z. The rock fills this box.
    pub shape: Vec3,
    /// Stand as shaped. When off, the rock rolls until it rests, and only its longest side is certain.
    pub upright: bool,
    /// The side towards -z is one flat cut, to stand against a wall.
    pub flat_back: bool,

    // Joints: how the block broke out of the bedrock.
    /// How far the joints have opened, so the rock stands in stacked blocks. For outcrops and cliffs.
    pub stacking: f32,
    /// Distance between those open joints in metres.
    pub joint_spacing: f32,
    /// Extra joints that cut corners off the block.
    pub joint_cuts: u32,
    /// How far whole faces slant away from the box: wedges, slabs and broken corners. 0 gives upright blocks.
    pub slant: f32,
    /// How parallel each joint set is. High is blocky, low is irregular.
    pub joint_order: f32,

    // Cracks: what still runs through it.
    /// Flaws that try to grow.
    pub flaws: u32,
    /// Remote pull. More stress grows longer cracks.
    pub stress: f32,
    /// Uneven toughness: makes cracks wander.
    pub toughness_variation: f32,
    /// How hard cracks bend near other cracks.
    pub crack_bend: f32,
    /// Crack opening in millimetres. Small stones get thinner cracks, or they would fall apart.
    pub crack_width: f32,
    /// How far the two sides of a crack stand apart in height. One side has slipped or lost a slab.
    pub crack_step: f32,
    /// Share of old cracks sealed by minerals.
    pub veins: f32,
    /// Roughness of broken faces.
    pub face_roughness: f32,

    // Damage.
    /// Exact breaks: how many blocks of every size have come off. 0 leaves an old, smooth stone.
    pub breaks: f32,
    /// Blocks that dropped out along the joints and left steps. Only used without `breaks`.
    pub ledges: u32,
    pub ledge_size: f32,
    /// Smaller blocks lost along the same joints, from forearm size down to fingernail size.
    pub blockiness: f32,
    /// Flat breaks: corners and edges that snapped off along one clean plane.
    pub flat_breaks: u32,
    /// Impact scars along edges.
    pub chips: u32,
    pub chip_size: f32,
    /// How recently the chips broke off: 1 shows clean rock.
    pub chip_freshness: f32,

    // Weathering.
    /// Time spent in the weather.
    pub weathering: f32,
    /// Reach of the rounding: small softens edges, large turns blocks into boulders.
    pub rounding: f32,
    /// Difference between hard and soft layers.
    pub layer_contrast: f32,
    /// Lumps and hollows between the size of the block and the size of a hand.
    pub relief: f32,
    /// Rain that dissolves channels into the rock. Channels gather more rain and deepen themselves.
    pub dissolve: f32,
    /// Hollows that eat inwards.
    pub cavernous: f32,
    /// Fine pitting and grain loss.
    pub pitting: f32,
    /// Water smoothing: a river cobble is 1.
    pub polish: f32,

    // Layers in the rock.
    /// How far slate has split open along its sheets.
    pub splits: f32,
    /// Layers per rock height.
    pub bedding: f32,
    pub bedding_tilt: f32,
    pub bedding_visible: f32,
    /// Crystal or grain size in millimetres.
    pub grain: f32,

    // Scratches.
    /// Glacial scratches.
    pub scratches: f32,
    pub scratch_depth: f32,
    pub scratch_angle: f32,

    // Colour, all from what the rock is made of and what sticks to it.
    pub iron_stain: f32,
    /// Broad patches: sun-bleached tops, damp feet, rust in sheltered spots.
    pub patches: f32,
    pub mineral_contrast: f32,
    pub tint: Vec3,
    pub brightness: f32,

    // Living layers and dirt.
    pub lichen: f32,
    /// 0 grey and white, 1 yellow and orange.
    pub lichen_color: f32,
    pub lichen_scale: f32,
    pub moss: f32,
    pub moss_thickness: f32,
    pub runoff: f32,
    pub soil: f32,
    pub dust: f32,
    pub wet: f32,

    // Shape on purpose.
    /// Cut or break the rock to an outline. Without it the rock takes a shape of its own.
    pub carve: Option<Carve>,
    /// Parts taken off afterwards, by saw or by hammer. They show fresh stone. See `strike`, `shatter` and `halve`.
    pub chops: Vec<Chop>,
    /// Which loose part to make when chops leave more than one: 0 is the largest.
    pub part: u32,

    // Quality.
    /// Weathering grid cells per side.
    pub sim_resolution: u32,
    /// Mesh cells along the longest side at LOD 0.
    pub mesh_resolution: u32,
    pub texture_size: u32,
    /// Most levels of detail to make. The last ones have about 1,500 and 300 triangles.
    pub lods: u32,
}

impl Default for RockParams {
    fn default() -> Self {
        RockParams {
            seed: 1,
            kind: RockKind::Granite,
            size: 1.2,
            shape: Vec3::new(1.0, 0.72, 0.85),
            upright: true,
            flat_back: false,
            stacking: 0.0,
            joint_spacing: 1.5,
            joint_cuts: 5,
            slant: 0.0,
            joint_order: 0.6,
            flaws: 14,
            stress: 0.5,
            toughness_variation: 0.5,
            crack_bend: 0.6,
            crack_width: 5.0,
            crack_step: 0.0,
            veins: 0.15,
            face_roughness: 0.6,
            breaks: 0.6,
            ledges: 14,
            ledge_size: 0.4,
            blockiness: 0.5,
            flat_breaks: 22,
            chips: 12,
            chip_size: 0.35,
            chip_freshness: 0.15,
            weathering: 0.32,
            rounding: 0.28,
            layer_contrast: 0.2,
            relief: 0.35,
            dissolve: 0.05,
            cavernous: 0.0,
            pitting: 0.4,
            polish: 0.0,
            splits: 0.0,
            bedding: 6.0,
            bedding_tilt: 0.15,
            bedding_visible: 0.0,
            grain: 5.0,
            scratches: 0.0,
            scratch_depth: 0.5,
            scratch_angle: 0.4,
            iron_stain: 0.3,
            patches: 0.6,
            mineral_contrast: 0.7,
            tint: Vec3::ONE,
            brightness: 1.0,
            lichen: 0.3,
            lichen_color: 0.2,
            lichen_scale: 0.5,
            moss: 0.0,
            moss_thickness: 0.5,
            runoff: 0.35,
            soil: 0.35,
            dust: 0.2,
            wet: 0.0,
            carve: None,
            chops: vec![],
            part: 0,
            sim_resolution: 112,
            mesh_resolution: 200,
            texture_size: 2048,
            lods: 6,
        }
    }
}
