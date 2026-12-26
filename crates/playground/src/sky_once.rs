//! Bevy filters a sky's light again every frame, though a sky that stands still never changes. This does it once and keeps the result.
use bevy::light::GeneratedEnvironmentMapLight;
use bevy::pbr::generate::{GeneratorBindGroups, GeneratorPipelines, RenderEnvironmentMap};
use bevy::prelude::*;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};
use std::sync::atomic::{AtomicU32, Ordering};

/// Frames filtered since the last new sky. It counts only once every shader is ready.
static FILTERED: AtomicU32 = AtomicU32::new(0);
/// The render world may lag a frame or two behind and still count the sky before.
const ENOUGH: u32 = 8;

pub struct SkyOncePlugin;
impl Plugin for SkyOncePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(PostUpdate, keep);
        if let Some(r) = app.get_sub_app_mut(RenderApp) {
            r.add_systems(Render, count.in_set(RenderSystems::Cleanup));
        }
    }
}
/// Call this when the sky changes. Also remove `EnvironmentMapLight` then: Bevy keeps the old one's size, and a sky of another size crashes it.
pub fn again() {
    FILTERED.store(0, Ordering::Relaxed);
}
fn keep(mut cmd: Commands, skies: Query<Entity, With<GeneratedEnvironmentMapLight>>, cur: Option<Res<crate::stage::Current>>) {
    if FILTERED.load(Ordering::Relaxed) < ENOUGH || cur.is_some_and(|c| c.0.off.iter().any(|o| o == "sky_once")) {
        return;
    }
    // `EnvironmentMapLight` stays, and with it the filtered light.
    for e in &skies {
        cmd.entity(e).remove::<GeneratedEnvironmentMapLight>();
    }
}
fn count(mut cmd: Commands, cache: Res<PipelineCache>, pipelines: Option<Res<GeneratorPipelines>>, live: Query<(), (With<GeneratorBindGroups>, With<RenderEnvironmentMap>)>, done: Query<Entity, (With<GeneratorBindGroups>, Without<RenderEnvironmentMap>)>) {
    let ready = pipelines.is_some_and(|p| [p.copy, p.downsample_first, p.downsample_second, p.radiance, p.irradiance].iter().all(|p| cache.get_compute_pipeline(*p).is_some()));
    if ready && !live.is_empty() {
        FILTERED.fetch_add(1, Ordering::Relaxed);
    }
    // These hold large textures that nobody needs any more.
    for e in &done {
        cmd.entity(e).remove::<GeneratorBindGroups>();
    }
}
