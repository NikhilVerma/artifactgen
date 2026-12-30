//! A tree that stands in the ground: earth in the hollows of its foot, leaves or needles on the earth, and grass that knows both.
//! `cargo run --release -p bevy_artifactgen --example foot -- [pine] [picture.png]`  With a picture name it saves one and ends.
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::VisibilityRange;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy_artifactgen::artifactgen::{cover::{ecology::strew, *}, skin::TreeKind, tree::*};
use bevy_artifactgen::*;

/// Metres that one tile of the ground's texture covers.
const TILE: f32 = 2.0;
/// Where the tree stands, seen from above.
const TREE: Vec2 = Vec2::new(0.4, -0.3);

fn main() {
    App::new().add_plugins((DefaultPlugins, CoverPlugin)).add_systems(Startup, setup).add_systems(Update, picture).run();
}
/// The game's own ground: a gentle slope with bumps.
fn ground(p: Vec2) -> f32 {
    p.x * 0.12 + 0.06 * (p.x * 1.7).sin() * (p.y * 1.3).cos()
}
fn setup(mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut images: ResMut<Assets<Image>>) {
    let seed = 4;
    let kind = if std::env::args().any(|a| a == "pine") { TreeKind::Pine } else { TreeKind::Oak };
    // A real game bakes in the background, as the example `game` does.
    let tree = generate_tree(&TreeParams { leaves: 0.0, ..TreeParams::fit(kind, 12.0, seed) });
    let soil = mats.add(to_material(&generate_ground(&GroundParams { size: TILE, organic: 0.3, sand: 0.4, ..default() }).tex, &mut images, true));
    let bark = mats.add(to_material(&tree.bark.tex, &mut images, true));
    let stand = Vec3::new(TREE.x, ground(TREE), TREE.y);
    cmd.spawn((Mesh3d(meshes.add(land())), MeshMaterial3d(soil.clone())));
    cmd.spawn((Mesh3d(meshes.add(to_mesh(&tree.lods[0].wood, false))), MeshMaterial3d(bark), Transform::from_translation(stand)));

    // The earth takes the material of the ground, at the same texture place, so no seam shows.
    let mound = tree.foot.mound(&Earth::fit(kind, &tree.foot, seed));
    let height = |p: Vec2| ground(TREE + p) - stand.y;
    // `None` would mean a hole in the ground here. This ground has none.
    let [near, far] = mound.lay_on_soil(height, |p| (TREE + p) / TILE).expect("ground everywhere");
    let places = mound.spots(height, 900, seed).expect("ground everywhere");
    let shows = |from: f32, to: f32| VisibilityRange { start_margin: from..from * 1.1, end_margin: to..to * 1.1, use_aabb: false };
    for (earth, range) in [(near, shows(0.0, 12.0)), (far, shows(12.0, 40.0))] {
        cmd.spawn((Mesh3d(meshes.add(to_mesh(&earth, false))), MeshMaterial3d(soil.clone()), Transform::from_translation(stand), range));
    }
    // Single leaves or needles, most of them in the hollows. Needles are drawn wider than real ones, or nobody sees them.
    let (fallen, level) = match kind {
        TreeKind::Pine => (CoverParams { species: Species::Needles, height: 1.5, width: 2.4, ..default() }, 3),
        _ => (CoverParams { species: Species::LeafLitter, tree: Some(Tree::Oak), ..default() }, 2),
    };
    let fallen = generate_cover(&fallen);
    let litter = strew(&fallen, level, &places, LITTER, seed);
    let look = upload_cover(&fallen, &mut meshes, &mut leaf, &mut images).material;
    cmd.spawn((Mesh3d(meshes.add(to_mesh(&litter, true))), MeshMaterial3d(look), Transform::from_translation(stand), shows(0.0, 20.0)));

    // Grass stands on the earth, not in it. None grows in the wood.
    let grass = upload_cover(&generate_cover(&CoverParams { species: Species::Fescue, texture_size: 1024, ..default() }), &mut meshes, &mut leaf, &mut images);
    for i in 30..160 {
        let (a, r) = (i as f32 * 2.4, 0.3 * (i as f32).sqrt());
        let p = Vec2::new(a.sin(), a.cos()) * r;
        let slope = Vec2::new(height(p + Vec2::X * 0.1) - height(p - Vec2::X * 0.1), height(p + Vec2::Y * 0.1) - height(p - Vec2::Y * 0.1)) / 0.2;
        let y = height(p) + mound.rise(p, slope);
        if r > tree.foot.outline(p.x.atan2(p.y), y / tree.foot.base) * tree.foot.base + 0.1 {
            spawn_cover(&mut cmd, &grass, i, Transform::from_translation(stand + Vec3::new(p.x, y, p.y)), 1.0);
        }
    }
    cmd.spawn((Camera3d::default(), AmbientLight { brightness: 900.0, ..default() }, Transform::from_translation(stand + Vec3::new(1.5, 1.7, 5.0)).looking_at(stand + Vec3::Y * 0.6, Vec3::Y)));
    cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(-3.0, 3.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
}
/// The ground as a mesh, 16 m on a side.
fn land() -> Mesh {
    const N: u32 = 128;
    let at = |i: u32| Vec2::new((i % (N + 1)) as f32, (i / (N + 1)) as f32) / N as f32 * 16.0 - 8.0;
    let all = 0..(N + 1) * (N + 1);
    let idx = (0..N * N).flat_map(|i| { let a = i / N * (N + 1) + i % N; [a, a + N + 1, a + 1, a + 1, a + N + 1, a + N + 2] }).collect();
    let mut mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, all.clone().map(|i| { let p = at(i); [p.x, ground(p), p.y] }).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, all.map(|i| (at(i) / TILE).to_array()).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32(idx))
        .with_computed_smooth_normals();
    // Same frame as generate_ground and lay_on_soil. The UVs run with X,Z.
    let Some(bevy::mesh::VertexAttributeValues::Float32x3(ns)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else { unreachable!() };
    let tangents: Vec<_> = ns.iter().map(|&v| {
        let n = Vec3::from(v);
        (Vec3::X - n * n.x).normalize().extend(-1.).to_array()
    }).collect();
    mesh.insert_attribute(Mesh::ATTRIBUTE_TANGENT, tangents);
    mesh
}
fn picture(mut cmd: Commands, mut frame: Local<u32>) {
    *frame += 1;
    if *frame == 60 && let Some(name) = std::env::args().find(|a| a.ends_with(".png")) {
        cmd.spawn(Screenshot::primary_window()).observe(save_to_disk(name)).observe(|_: On<ScreenshotCaptured>, mut exit: MessageWriter<AppExit>| { exit.write(AppExit::Success); });
    }
}

#[test]
fn land_uses_the_raw_soil_green_axis() {
    use bevy::mesh::VertexAttributeValues::{Float32x3, Float32x4};
    let mesh = land();
    let Some(Float32x3(ns)) = mesh.attribute(Mesh::ATTRIBUTE_NORMAL) else { panic!() };
    let Some(Float32x4(ts)) = mesh.attribute(Mesh::ATTRIBUTE_TANGENT) else { panic!() };
    for (&n, &t) in ns.iter().zip(ts) {
        let b = Vec3::from(n).cross(Vec4::from(t).truncate()) * t[3];
        assert!(b.z > 0.8, "raw soil bitangent {b}");
    }
}
