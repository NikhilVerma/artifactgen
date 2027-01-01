//! Ground-cover material: Bevy's own `StandardMaterial` plus wind and canopy shade.
use bevy::asset::{embedded_asset, embedded_path};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MaterialPlugin, MeshPipelineKey};
use bevy::camera::visibility::RenderLayers;
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, CompareFunction, FragmentState, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, WgpuFeatures};
use bevy::render::renderer::RenderDevice;
use bevy::shader::ShaderRef;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct WindUniform {
    /// Direction in `xy`, strength in `z`. `CoverPlugin` and `MeadowPlugin` keep it in step with `Wind`. Time is no longer here: since
    /// the shaders read Bevy's clock (`globals.time`), `w` and `before.x` stay as they are and nothing reads them.
    pub now: Vec4,
    /// `y` holds how many times a second this kind of plant swings, `z` how far its leaves spread round their soft direction,
    /// `w` on a far picture `Turning::nearer`, or -1 less that
    /// where its leaves keep the soft direction.
    pub before: Vec4,
}
/// The wind and shade of leaves and wood. A tree's depth pictures sit in `StandardMaterial::depth_map`, with 0 parallax layers: that
/// slot is free, and WebGPU promises only 16 textures.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
#[bind_group_data(CutOnce)]
pub struct Sway {
    #[uniform(100)]
    pub wind: WindUniform,
    /// For trees, as in `Turn`: what they need to shade themselves past the range of the sun's shadow maps. Without a turning picture only `z` is set,
    /// half the tree's height: the wind runs over a tree in one long wave. `w` is for its wood alone, and 0 for leaves and twig pictures: how many metres above
    /// a flat face it looks for the sun, so that a face which turns away does not cut off the light its smooth neighbours still have.
    /// For what is no tree (`y` is 0), an `x` of 1 says that it stands in soil.
    #[uniform(101)]
    pub shape: Vec4,
    /// See `ThingHandles::cut_once`.
    pub cut_once: bool,
}
/// Whether a material leaves out the second cut. See `ThingHandles::cut_once`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(C)]
pub struct CutOnce(u32);
impl From<&Sway> for CutOnce {
    fn from(s: &Sway) -> Self {
        CutOnce(s.cut_once as u32)
    }
}
impl From<&Turn> for CutOnce {
    fn from(s: &Turn) -> Self {
        CutOnce(s.cut_once as u32)
    }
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
        light_once(d, key.mesh_key, key.bind_group_data);
        if fade_in_sun(d, key.mesh_key) && let Some(f) = &mut d.fragment {
            f.shader = d.vertex.shader.clone();
            f.shader_defs.push("CUT_AND_FADE".into());
            f.entry_point = Some("cut_and_fade".into());
        }
        // Bevy gives solid plants no fragment stage in the depth prepass. There they would leave the depth of all of them while they
        // fade between two levels, and the holes of the fade would show black.
        if d.fragment.is_none() && d.vertex.shader_defs.contains(&"PREPASS_PIPELINE".into()) && d.vertex.shader_defs.contains(&"VISIBILITY_RANGE_DITHER".into()) {
            d.fragment = Some(FragmentState { shader: d.vertex.shader.clone(), shader_defs: d.vertex.shader_defs.clone(), entry_point: Some("fade".into()), ..default() });
        }
        Ok(())
    }
}
/// Bevy fades between levels on the screen, but in shadow maps both would cast in full. The sun's pass knows how far away the camera is, so
/// there our shaders fade too. Lamps don't.
fn fade_in_sun(d: &mut RenderPipelineDescriptor, key: MeshPipelineKey) -> bool {
    let sun = key.contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO) && !key.contains(MeshPipelineKey::VISIBILITY_RANGE_DITHER);
    if sun {
        d.vertex.shader_defs.push("VISIBILITY_RANGE_DITHER".into());
        if let Some(f) = &mut d.fragment { f.shader_defs.push("VISIBILITY_RANGE_DITHER".into()) }
    }
    sun
}
fn light_once(d: &mut RenderPipelineDescriptor, key: MeshPipelineKey, cut: CutOnce) {
    let main = !d.vertex.shader_defs.contains(&"PREPASS_PIPELINE".into());
    if main && key.contains(MeshPipelineKey::DEPTH_PREPASS | MeshPipelineKey::MAY_DISCARD)
        && let Some(depth) = &mut d.depth_stencil
    {
        // Where two cards lie in one plane, a hole in one must not light the leaf of the other. So the cut stays, unless the game says
        // that this does not happen. A flat view can always do it.
        if cut.0 == 1 && key.intersection(MeshPipelineKey::VIEW_PROJECTION_RESERVED_BITS) != MeshPipelineKey::VIEW_PROJECTION_ORTHOGRAPHIC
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
#[bind_group_data(CutOnce)]
pub struct Turn {
    #[uniform(100)]
    pub wind: WindUniform,
    /// Height of the middle, half the width, half the height, and how far the top moves in full wind.
    #[uniform(101)]
    pub shape: Vec4,
    /// See `ThingHandles::cut_once`.
    pub cut_once: bool,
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
        light_once(d, key.mesh_key, key.bind_group_data);
        fade_in_sun(d, key.mesh_key);
        if key.mesh_key.contains(MeshPipelineKey::UNCLIPPED_DEPTH_ORTHO) && let Some(f) = &mut d.fragment {
            f.shader_defs.push("SUN_SHADOW".into());
            d.vertex.shader_defs.push("SUN_SHADOW".into());
        }
        Ok(())
    }
}
pub struct CoverPlugin;
impl Plugin for CoverPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "wind.wesl");
        bevy::shader::load_shader_library!(app, "range.wesl");
        bevy::shader::load_shader_library!(app, "leaf.wesl");
        bevy::shader::load_shader_library!(app, "twig.wesl");
        bevy::shader::load_shader_library!(app, "crown.wesl");
        bevy::shader::load_shader_library!(app, "turn.wesl");
        embedded_asset!(app, "far.wesl");
        embedded_asset!(app, "far_prepass.wesl");
        embedded_asset!(app, "sway.wesl");
        embedded_asset!(app, "sway_prepass.wesl");
        app.add_plugins((MaterialPlugin::<CoverMaterial>::default(), MaterialPlugin::<FarMaterial>::default())).init_resource::<Wind>().add_systems(PostUpdate, (blow.before(bevy::asset::AssetEventSystems), show_stand_ins.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility)));
    }
    fn finish(&self, app: &mut App) {
        let bc = app.world().get_resource::<RenderDevice>().is_none_or(|d| d.features().contains(WgpuFeatures::TEXTURE_COMPRESSION_BC));
        READS_BC.store(bc, Ordering::Relaxed);
    }
}
/// Whether this GPU reads packed textures. Some phones and tablets do not. One answer for the whole program: the last app that starts
/// decides. Before that, nothing is packed.
pub(crate) static READS_BC: AtomicBool = AtomicBool::new(false);
/// What every shader hears of the wind: direction and strength. Time is not in it, the shaders read Bevy's own clock.
pub(crate) fn heard(wind: &Wind) -> Vec4 {
    let d = wind.direction.normalize_or(Vec2::X);
    Vec4::new(d.x, d.y, wind.strength.max(0.0), 0.0)
}
/// Gives the wind to the materials that do not have it yet, and says how many. It touches no other: Bevy takes a touched material for a new
/// one and picks the pipeline of every mesh that wears it again. That was every plant in the scene, every frame.
pub(crate) fn tell<M: Asset>(mats: &mut impl std::ops::DerefMut<Target = Assets<M>>, now: Vec4, has: fn(&M) -> Vec4, set: fn(&mut M, Vec4)) -> usize {
    let stale: Vec<bevy::asset::AssetId<M>> = mats.iter().filter(|m| has(m.1) != now).map(|m| m.0).collect();
    for id in &stale {
        if let Some(mut m) = mats.get_mut(*id) { set(&mut *m, now) }
    }
    stale.len()
}
fn blow(wind: Res<Wind>, mut mats: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>) {
    let now = heard(&wind);
    tell(&mut mats, now, |m| m.extension.wind.now, |m, now| m.extension.wind.now = now);
    tell(&mut far, now, |m| m.extension.wind.now, |m, now| m.extension.wind.now = now);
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

#[cfg(test)]
mod tests {
    use super::*;
    /// A material that is touched counts as changed, and Bevy then picks the pipeline of every mesh with it anew.
    #[test]
    fn still_air_and_steady_wind_touch_no_material() {
        let mut world = World::new();
        world.insert_resource(Assets::<CoverMaterial>::default());
        let has = |m: &CoverMaterial| m.extension.wind.now;
        let set = |m: &mut CoverMaterial, now: Vec4| m.extension.wind.now = now;
        let leaf = || CoverMaterial { base: StandardMaterial::default(), extension: Sway { wind: WindUniform { before: Vec4::new(0.0, 1.5, 0.2, 0.0), ..default() }, ..default() } };
        let mut mats = world.resource_mut::<Assets<CoverMaterial>>();
        let (a, _b) = (mats.add(leaf()), mats.add(leaf()));
        let breeze = heard(&Wind::default());
        assert_eq!(tell(&mut mats, breeze, has, set), 2);
        for _ in 0..3 { assert_eq!(tell(&mut mats, breeze, has, set), 0, "a steady wind touched a material") }
        // One that comes later hears the wind in its first frame.
        let c = mats.add(leaf());
        assert_eq!(tell(&mut mats, breeze, has, set), 1);
        assert_eq!(mats.get(&c).unwrap().extension.wind.now, breeze);
        // What a kind of plant says of itself stays.
        assert_eq!(mats.get(&a).unwrap().extension.wind.before, Vec4::new(0.0, 1.5, 0.2, 0.0));
        let gale = heard(&Wind { strength: 1.0, ..default() });
        assert_eq!(tell(&mut mats, gale, has, set), 3);
        assert_eq!(tell(&mut mats, gale, has, set), 0);
    }
    #[test]
    fn a_wind_that_is_no_number_is_still_air() {
        for w in [Wind { strength: f32::NAN, ..default() }, Wind { strength: -2.0, ..default() }, Wind { direction: Vec2::NAN, strength: 0.0 }, Wind { direction: Vec2::ZERO, strength: 0.0 }] {
            let h = heard(&w);
            assert!(h.is_finite() && h.z == 0.0 && h == heard(&w), "{h}: this would touch every material in every frame");
        }
    }
}
