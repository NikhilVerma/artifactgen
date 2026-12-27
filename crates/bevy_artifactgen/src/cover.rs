//! Ground-cover material: Bevy's own `StandardMaterial` plus wind and canopy shade.
use bevy::asset::{embedded_asset, embedded_path};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MaterialPlugin, MeshPipelineKey};
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, CompareFunction, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, WgpuFeatures};
use bevy::render::renderer::RenderDevice;
use bevy::shader::ShaderRef;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct WindUniform {
    pub now: Vec4,
    /// `y` holds how many times a second this kind of plant swings.
    pub before: Vec4,
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Sway {
    #[uniform(100)]
    pub wind: WindUniform,
    /// For trees, as in `Turn`: what they need to shade themselves past the range of the sun's shadow maps.
    #[uniform(101)]
    pub shape: Vec4,
    #[texture(102)]
    pub depths: Option<Handle<Image>>,
}
pub type CoverMaterial = ExtendedMaterial<StandardMaterial, Sway>;

/// Set this to change the wind everywhere. 0.35 is a light breeze, 1 is a strong wind. Each kind of plant gives in its own way: `Species::give`.
#[derive(Resource, Clone, Copy)]
pub struct Wind {
    pub direction: Vec2,
    pub strength: f32,
}
impl Default for Wind {
    fn default() -> Self {
        Wind { direction: Vec2::new(0.8, 0.6), strength: 0.35 }
    }
}
fn path(p: std::path::PathBuf) -> ShaderRef {
    ShaderRef::Path(bevy::asset::AssetPath::from_path_buf(p).with_source("embedded"))
}
impl MaterialExtension for Sway {
    fn vertex_shader() -> ShaderRef {
        path(embedded_path!("sway.wesl"))
    }
    fn fragment_shader() -> ShaderRef {
        path(embedded_path!("sway.wesl"))
    }
    fn prepass_vertex_shader() -> ShaderRef {
        path(embedded_path!("sway_prepass.wesl"))
    }
    /// The depth prepass already cut the leaves out. So the main pass draws only where the depth is equal, and lights each
    /// pixel once. Without this it also lights every hole of every card in front, only to throw the result away.
    fn specialize(_: &MaterialExtensionPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        cut_once(d, key.mesh_key);
        Ok(())
    }
}
fn cut_once(d: &mut RenderPipelineDescriptor, key: MeshPipelineKey) {
    let main = !d.vertex.shader_defs.contains(&"PREPASS_PIPELINE".into());
    if main && key.contains(MeshPipelineKey::DEPTH_PREPASS | MeshPipelineKey::MAY_DISCARD)
        && let Some(depth) = &mut d.depth_stencil
    {
        // A flat view can put two cards in one plane, and then a hole must not light the leaf behind it. So the cut stays there.
        // Any other view sees two cards meet along a line at most, and cutting twice makes a forest a sixth dearer.
        if key.intersection(MeshPipelineKey::VIEW_PROJECTION_RESERVED_BITS) != MeshPipelineKey::VIEW_PROJECTION_ORTHOGRAPHIC
            && let Some(f) = &mut d.fragment
        {
            f.shader_defs.retain(|s| *s != "MAY_DISCARD".into());
            f.shader_defs.push("ALREADY_CUT".into());
        }
        (depth.depth_compare, depth.depth_write_enabled) = (Some(CompareFunction::Equal), Some(false));
    }
}
/// Trees in the distance, and the shadows of trees that are not close by. See `artifactgen::tree::Turning`.
///
/// Its limits: scale trees evenly, since a stretched one gets the wrong view. Something that stands inside a far crown cuts it
/// along a flat plane, and lamps see that plane too; only the sun sees the real depth. From far below it has no trunk.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Turn {
    #[uniform(100)]
    pub wind: WindUniform,
    /// Height of the middle, half the width, half the height, and how far the top moves in full wind.
    #[uniform(101)]
    pub shape: Vec4,
}
pub type FarMaterial = ExtendedMaterial<StandardMaterial, Turn>;
impl MaterialExtension for Turn {
    fn vertex_shader() -> ShaderRef {
        path(embedded_path!("far.wesl"))
    }
    fn fragment_shader() -> ShaderRef {
        path(embedded_path!("far.wesl"))
    }
    fn prepass_vertex_shader() -> ShaderRef {
        path(embedded_path!("far_prepass.wesl"))
    }
    fn prepass_fragment_shader() -> ShaderRef {
        path(embedded_path!("far_prepass.wesl"))
    }
    fn specialize(_: &MaterialExtensionPipeline, d: &mut RenderPipelineDescriptor, _: &MeshVertexBufferLayoutRef, key: MaterialExtensionKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        cut_once(d, key.mesh_key);
        if key.mesh_key.contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO) && let Some(f) = &mut d.fragment {
            f.shader_defs.push("SUN_SHADOW".into());
        }
        Ok(())
    }
}
pub struct CoverPlugin;
impl Plugin for CoverPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "wind.wesl");
        bevy::shader::load_shader_library!(app, "leaf.wesl");
        bevy::shader::load_shader_library!(app, "crown.wesl");
        bevy::shader::load_shader_library!(app, "turn.wesl");
        embedded_asset!(app, "far.wesl");
        embedded_asset!(app, "far_prepass.wesl");
        embedded_asset!(app, "sway.wesl");
        embedded_asset!(app, "sway_prepass.wesl");
        app.add_plugins((MaterialPlugin::<CoverMaterial>::default(), MaterialPlugin::<FarMaterial>::default())).init_resource::<Wind>().add_systems(PostUpdate, (blow, show_stand_ins.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)));
    }
    fn finish(&self, app: &mut App) {
        let bc = app.world().get_resource::<RenderDevice>().is_none_or(|d| d.features().contains(WgpuFeatures::TEXTURE_COMPRESSION_BC));
        READS_BC.store(bc, Ordering::Relaxed);
    }
}
/// Whether this GPU reads packed textures. Some phones and tablets do not.
pub(crate) static READS_BC: AtomicBool = AtomicBool::new(true);
fn blow(time: Res<Time>, wind: Res<Wind>, mut mats: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>) {
    if wind.strength <= 0.0 && !wind.is_changed() {
        return;
    }
    let d = wind.direction.normalize_or(Vec2::X);
    let t = time.elapsed_secs_wrapped();
    for w in mats.iter_mut().map(|m| &mut m.1.extension.wind).chain(far.iter_mut().map(|m| &mut m.1.extension.wind)) {
        *w = WindUniform { now: Vec4::new(d.x, d.y, wind.strength, t), before: Vec4::new(t - time.delta_secs(), w.before.y, 0.0, 0.0) };
    }
}
/// Every light must see the shadow stand-ins, or near plants would cast no shadow.
fn show_stand_ins(mut cmd: Commands, lights: Query<(Entity, Option<&RenderLayers>), Or<(Added<DirectionalLight>, Added<PointLight>, Added<SpotLight>, (Changed<RenderLayers>, Or<(With<DirectionalLight>, With<PointLight>, With<SpotLight>)>))>>) {
    for (e, layers) in &lights {
        let l = layers.cloned().unwrap_or_default();
        if !l.intersects(&RenderLayers::layer(crate::SHADOW_ONLY)) {
            cmd.entity(e).insert(l.with(crate::SHADOW_ONLY));
        }
    }
}
