//! Bevy filters a sky's light again every frame, though a sky that stands still never changes. This does it once and keeps the result.
use bevy::light::GeneratedEnvironmentMapLight;
use bevy::pbr::generate::{GeneratorBindGroups, GeneratorPipelines, IntermediateTextures, RenderEnvironmentMap};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_asset::RenderAssets;
use bevy::render::render_resource::PipelineCache;
use bevy::render::sync_world::RenderEntity;
use bevy::render::texture::GpuImage;
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderSystems};
use std::sync::{Arc, Mutex};

/// A sky, and the map its light goes into. A new sky has another of either.
type Sky = (AssetId<Image>, AssetId<Image>);
/// How many frames each sky was filtered, by the entity that holds it. Both worlds share it.
#[derive(Resource, Clone, Default)]
struct Filtered(Arc<Mutex<HashMap<Entity, (Sky, u32)>>>);
/// In the render world: the sky that Bevy filters for this entity in this frame.
#[derive(Component)]
struct Filtering(Entity, Sky);
/// One frame is enough. A few more cost nothing and forgive a late texture.
const ENOUGH: u32 = 8;

pub struct SkyOncePlugin;
impl Plugin for SkyOncePlugin {
    fn build(&self, app: &mut App) {
        let shared = Filtered::default();
        app.insert_resource(shared.clone()).add_systems(PostUpdate, keep);
        if let Some(r) = app.get_sub_app_mut(RenderApp) {
            r.insert_resource(shared).add_systems(ExtractSchedule, note).add_systems(Render, count.in_set(RenderSystems::Cleanup));
        }
    }
}
/// Give a new sky a new `GeneratedEnvironmentMapLight`, and remove the old `EnvironmentMapLight` with it: Bevy keeps the old one's
/// size, and a sky of another size crashes it.
fn keep(mut cmd: Commands, done: Res<Filtered>, skies: Query<(Entity, &GeneratedEnvironmentMapLight, &EnvironmentMapLight)>, cur: Option<Res<crate::stage::Current>>) {
    if cur.is_some_and(|c| c.0.off.iter().any(|o| o == "sky_once")) {
        return;
    }
    let mut done = done.0.lock().unwrap();
    for (e, from, to) in &skies {
        if done.get(&e).is_some_and(|d| d.0 == (from.environment_map.id(), to.specular_map.id()) && d.1 >= ENOUGH) {
            // `EnvironmentMapLight` stays, and with it the filtered light.
            cmd.entity(e).remove::<GeneratedEnvironmentMapLight>();
            done.remove(&e);
        }
    }
}
/// Bevy skips a sky whose pictures are not on the card yet, and may then still filter the one before. Such a frame must not count.
fn note(mut cmd: Commands, skies: Extract<Query<(Entity, RenderEntity, &GeneratedEnvironmentMapLight, &EnvironmentMapLight)>>, images: Res<RenderAssets<GpuImage>>) {
    for (main, e, from, to) in &skies {
        let ready = [&from.environment_map, &to.diffuse_map, &to.specular_map].iter().all(|i| images.get(*i).is_some());
        let mut e = cmd.entity(e);
        if ready { e.insert(Filtering(main, (from.environment_map.id(), to.specular_map.id()))); } else { e.remove::<Filtering>(); }
    }
}
#[allow(clippy::type_complexity)]
fn count(mut cmd: Commands, cache: Res<PipelineCache>, pipelines: Option<Res<GeneratorPipelines>>, filtered: Res<Filtered>, live: Query<&Filtering, (With<GeneratorBindGroups>, With<RenderEnvironmentMap>)>, done: Query<Entity, (Or<(With<GeneratorBindGroups>, With<IntermediateTextures>, With<Filtering>)>, Without<RenderEnvironmentMap>)>) {
    if pipelines.is_some_and(|p| [p.copy, p.downsample_first, p.downsample_second, p.radiance, p.irradiance].iter().all(|p| cache.get_compute_pipeline(*p).is_some())) {
        let mut all = filtered.0.lock().unwrap();
        for f in &live {
            let n = all.entry(f.0).or_insert((f.1, 0));
            *n = (f.1, if n.0 == f.1 { n.1 + 1 } else { 1 });
        }
    }
    // These hold large textures that nobody needs any more: 64 MB for a sky of 1024.
    for e in &done {
        cmd.entity(e).remove::<(GeneratorBindGroups, IntermediateTextures, Filtering)>();
    }
}
