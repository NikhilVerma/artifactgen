//! Cliffs and walls larger than any tile. One near tile is laid in shifted bands, so it never shows a grid, and one wide layer
//! over the whole surface brings the big forms, the stains and the moss. Bevy lights the result.
use crate::{to_image, to_material};
use artifactgen::skin::{LAY_WGSL, Spread};
use bevy::asset::{embedded_asset, embedded_path, io::embedded::EmbeddedAssetRegistry};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct LaidUniform {
    size: Vec4,
    rule: Vec4,
    /// The whole surface in metres, and where its lower left corner is in the world along x (or z) and y.
    whole: Vec4,
    /// Average colour of the wide layer. Alpha: 1 to find the place in the world, 0 from the mesh's UVs.
    mean: Vec4,
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Laid {
    #[uniform(100)]
    pub values: LaidUniform,
    #[texture(101)]
    pub color: Option<Handle<Image>>,
    #[texture(102)]
    pub normal: Option<Handle<Image>>,
    /// Occlusion, roughness and moss.
    #[texture(103)]
    pub orm: Option<Handle<Image>>,
}
/// The base's own texture slots hold the near tile. `base_color` tints everything. Other settings of the base count as usual.
pub type LaidMaterial = ExtendedMaterial<StandardMaterial, Laid>;
impl MaterialExtension for Laid {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(bevy::asset::AssetPath::from_path_buf(embedded_path!("laid.wesl")).with_source("embedded"))
    }
}
/// How a mesh says which place of the surface each point is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Across {
    /// The first UVs run from 0 to 1 over the whole surface, with v pointing down. `Sheet::relief` makes such a mesh. Needed for
    /// surfaces that bend.
    Uv,
    /// Along x or z, whichever the face looks away from, and down y. Any upright mesh will do, without UVs. This is the lower
    /// left corner of the surface in the world: along x (or z), and y. Where a wall turns a corner the pattern starts anew.
    World(Vec2),
}
/// Puts both layers on the GPU as one material. Six textures; the near tile is read once a pixel on walls and about 1.2 times on
/// cliffs. Compress the sheets first with `tex.compress_small()` on desktop.
pub fn upload_laid(s: &Spread, across: Across, mats: &mut Assets<LaidMaterial>, images: &mut Assets<Image>) -> Handle<LaidMaterial> {
    let whole = s.wide.params.metres;
    let (from, world) = match across { Across::Uv => (Vec2::ZERO, 0.0), Across::World(at) => (at, 1.0) };
    let [size, rule] = s.laying.uniform();
    let values = LaidUniform { size, rule, whole: Vec4::new(whole.x, whole.y, from.x, from.y), mean: s.mean.extend(world) };
    let mut put = |t| Some(images.add(to_image(t, true)));
    let extension = Laid { values, color: put(&s.wide.tex.albedo), normal: put(&s.wide.tex.normal), orm: put(&s.wide.tex.orm) };
    mats.add(LaidMaterial { base: to_material(&s.near.tex, images, true), extension })
}
/// Keeps the shared sums loaded for as long as the app runs.
#[derive(Resource)]
struct Sums(#[allow(dead_code)] Handle<Shader>);
pub struct LaidPlugin;
impl Plugin for LaidPlugin {
    fn build(&self, app: &mut App) {
        // The same file that `artifactgen` hands to other engines, under a name that Bevy lets shaders import.
        let name = std::path::Path::new("bevy_artifactgen/lay.wesl");
        app.world_mut().resource_mut::<EmbeddedAssetRegistry>().insert_asset(name.into(), name, LAY_WGSL.as_bytes());
        let sums = app.world().resource::<AssetServer>().load("embedded://bevy_artifactgen/lay.wesl");
        app.insert_resource(Sums(sums));
        embedded_asset!(app, "laid.wesl");
        app.add_plugins(MaterialPlugin::<LaidMaterial>::default());
    }
}
