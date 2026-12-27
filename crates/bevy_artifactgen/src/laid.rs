//! Cliffs and walls larger than any tile. One near tile is laid in shifted bands, so it never shows a grid, and one wide layer
//! over the whole surface brings the big forms, the stains and the moss. Bevy lights the result.
use crate::{to_image, to_material};
use artifactgen::skin::{LAY_WGSL, Spread};
use bevy::asset::{embedded_asset, embedded_path, io::embedded::EmbeddedAssetRegistry};
use bevy::material::OpaqueRendererMethod;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::{Shader, ShaderRef};

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct LaidUniform {
    size: Vec4,
    rule: Vec4,
    /// The whole surface in metres, and whether moss grows on it.
    whole: Vec4,
    /// The lower left corner of a box's front, in metres from the mesh's origin.
    corner: Vec4,
    /// Average colour of the wide layer. Alpha: 1 to find the place on a box, 0 from the mesh's UVs.
    mean: Vec4,
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Laid {
    #[uniform(100)]
    pub values: LaidUniform,
}
/// The base's own texture slots hold the near tile. Its slots for light, occlusion and depth hold the wide layer's colour, its
/// occlusion with roughness and damp, and its normal, because WebGPU promises only 16 textures and Bevy already uses most. `base_color` tints everything. Draw it forward: Bevy's deferred pass and its
/// normal prepass know nothing of the bands, so with SSAO the fine relief is missing there.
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
    /// surfaces that bend, such as a round tower: let u run once round it. Its stones are cut at the one line where u starts anew.
    Uv,
    /// For walls and square towers that are boxes, without UVs. The stones keep their size and hold on to the mesh at any angle, scale
    /// or place, moving or not, so many walls can share one material. This is the lower left corner of the front (which looks along
    /// +z), in metres from the mesh's origin along its own axes: `(-x / 2, -y / 2, z / 2)` for a `Cuboid`. The pattern runs on round
    /// both front corners and starts anew at the back and on top. Not for smooth or round meshes.
    Box(Vec3),
}
/// Puts both layers on the GPU as one material. Six textures; the near tile is read once a pixel on walls and about 1.2 times on
/// cliffs. Compress the sheets first with `tex.compress_small()` on desktop.
pub fn upload_laid(s: &Spread, across: Across, mats: &mut Assets<LaidMaterial>, images: &mut Assets<Image>) -> Handle<LaidMaterial> {
    let whole = s.wide.params.metres;
    let (corner, world) = match across { Across::Uv => (Vec4::ZERO, 0.0), Across::Box(corner) => (corner.extend(0.0), 1.0) };
    let [size, rule] = s.laying.uniform();
    let values = LaidUniform { size, rule, whole: Vec4::new(whole.x, whole.y, (s.wide.params.growth.moss > 0.0) as u32 as f32, 0.0), corner, mean: s.mean.extend(world) };
    let mut put = |t| Some(images.add(to_image(t, true)));
    let (color, normal, orm) = (put(&s.wide.tex.albedo), put(&s.wide.tex.normal), put(&s.wide.tex.orm));
    let base = StandardMaterial { opaque_render_method: OpaqueRendererMethod::Forward, emissive_texture: color, occlusion_texture: orm, depth_map: normal, max_parallax_layer_count: 0.0, ..to_material(&s.near.tex, images, true) };
    mats.add(LaidMaterial { base, extension: Laid { values } })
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
