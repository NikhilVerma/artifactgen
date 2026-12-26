//! Your own mesh dressed in stone, a ready-made ruin and a tree: cargo run --release -p bevy_artifactgen --example town
use bevy::prelude::*;
use bevy_artifactgen::artifactgen::{MeshData, glam, skin::*, thing::{Baked, Thing}, tree::*};
use bevy_artifactgen::*;

/// A plain box. Take the corners and triangles of your own mesh here, in metres.
fn my_mesh() -> MeshData {
    let mut m = MeshData::default();
    m.pos = (0..8).map(|i| glam::Vec3::new((i & 1) as f32 * 3.0, (i >> 1 & 1) as f32 * 2.4, (i >> 2) as f32 * 1.2)).collect();
    m.idx = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]].iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect();
    m
}
fn main() {
    App::new().add_plugins((DefaultPlugins, CoverPlugin)).add_systems(Startup, setup).run();
}
fn setup(mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>) {
    // In a game, bake in a task or a build step, as in the `game` example. This one waits, to stay short.
    let old = weather(&my_mesh(), &WeatherParams { growth: Growth { moss: 0.6, ..Default::default() }, texture_size: 1024, ..Default::default() }).unwrap();
    let mat = to_material(&old.tex, &mut images, false);
    cmd.spawn((Mesh3d(meshes.add(to_mesh(&old.mesh, false))), MeshMaterial3d(mats.add(mat)), Transform::from_xyz(-5.0, 0.0, 0.0)));

    let ruin = Thing::ready().into_iter().find(|t| t.0 == "Ruined wall").unwrap().1;
    let oak = Thing::Tree(TreeParams { moss: 0.4, ..TreeParams::fit(TreeKind::Oak, 9.0, 4) });
    let baked: Vec<Baked> = [ruin, oak].iter().map(Thing::bake).collect();
    for (b, at) in baked.iter().zip([Vec3::new(1.0, 0.0, 0.0), Vec3::new(4.0, 0.0, -7.0)]) {
        let h = upload_thing(b, &mut meshes, &mut leaf, &mut far, &mut images);
        spawn_thing(&mut cmd, &h, Transform::from_translation(at), 1.0);
    }
    cmd.spawn((Camera3d::default(), Transform::from_xyz(3.0, 2.2, 11.0).looking_at(Vec3::new(0.0, 1.8, 0.0), Vec3::Y)));
    cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(-2.0, 3.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
}
