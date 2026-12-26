//! The smallest game scene: one rock baked in the background, then spawned with clover around it.
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy_artifactgen::artifactgen::cover::{CoverAsset, CoverParams, Species, generate_cover};
use bevy_artifactgen::artifactgen::rock::{RockAsset, RockKind, RockParams, generate};
use bevy_artifactgen::*;

#[derive(Resource)]
struct Baking(Task<(RockAsset, CoverAsset)>);

fn main() {
    App::new().add_plugins((DefaultPlugins, CoverPlugin)).add_systems(Startup, setup).add_systems(Update, spawn.run_if(resource_exists::<Baking>)).run();
}
fn setup(mut cmd: Commands) {
    cmd.spawn((Camera3d::default(), Transform::from_xyz(1.6, 0.9, 1.6).looking_at(Vec3::Y * 0.2, Vec3::Y)));
    cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(2.0, 3.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    // Baking takes seconds, so it runs while the loading screen shows.
    cmd.insert_resource(Baking(AsyncComputeTaskPool::get().spawn(async {
        (generate(&RockParams { seed: 7, kind: RockKind::Granite, texture_size: 1024, ..default() }).unwrap(), generate_cover(&CoverParams { species: Species::Clover, ..default() }))
    })));
}
fn spawn(mut cmd: Commands, mut job: ResMut<Baking>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut images: ResMut<Assets<Image>>) {
    let Some((rock, clover)) = block_on(poll_once(&mut job.0)) else { return };
    let rock = upload_rock(&rock, &mut meshes, &mut mats, &mut images);
    spawn_rock(&mut cmd, &rock, Transform::default(), 1.0);
    let c = upload_cover(&clover, &mut meshes, &mut leaf, &mut images);
    for i in 0..200 {
        let (a, r) = (i as f32 * 2.4, 0.6 + 0.1 * (i as f32).sqrt());
        spawn_cover(&mut cmd, &c, i, Transform::from_xyz(a.cos() * r, 0.0, a.sin() * r), 1.0);
    }
    cmd.remove_resource::<Baking>();
}
