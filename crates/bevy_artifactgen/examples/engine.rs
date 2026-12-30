//! Our maps in a real engine and nothing else: Bevy's plain `StandardMaterial`, its shadow map, its screen-space occlusion, its
//! sky light and an HDR camera. A mossy rock, a mossy wall, a bare rock and a piece of limestone cliff.
//! cargo run --release -p artifactgen --example engine_maps -- FOLDER
//! cargo run --release -p bevy_artifactgen --example engine -- FOLDER OUT TAG [noon,low,cloud,SKY.hdr] [all,mossy,wall,plain,cliff] [plain settings: noao, nomap]
//! `noao` leaves out the engine's own occlusion, `nomap` ours.
use bevy::anti_alias::fxaa::Fxaa;
use bevy::camera::{Exposure, Hdr, RenderTarget};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{CascadeShadowConfigBuilder, EnvironmentMapLight, GeneratedEnvironmentMapLight, Skybox};
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy_artifactgen::artifactgen::{MeshData, PbrTextures, Tex, TexKind, glam};
use bevy_artifactgen::{hdri::Hdri, sky::Sky, *};

#[derive(Resource)]
struct Plan { from: String, out: String, tag: String, shots: Vec<(String, String)>, ao: bool, map: bool }
#[derive(Resource, Default)]
struct Tour { step: usize, frame: u32, target: Handle<Image> }
#[derive(Component)]
struct Sun;
/// Twice the size of the pictures, to smooth the edges when they are scaled down.
const SIZE: (u32, u32) = (3200, 2000);

fn load(path: &str) -> (MeshData, PbrTextures) {
    let b = std::fs::read(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut at = 0;
    let mut words = |n: usize| { let w: Vec<u32> = b[at..at + n * 4].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect(); at += n * 4; w };
    let head = words(4);
    let (v, i, w, h) = (head[0] as usize, head[1] as usize, head[2], head[3]);
    let mut floats = |n: usize| words(n).into_iter().map(f32::from_bits).collect::<Vec<_>>();
    let pos = floats(v * 3).chunks_exact(3).map(glam::Vec3::from_slice).collect();
    let nrm = floats(v * 3).chunks_exact(3).map(glam::Vec3::from_slice).collect();
    let uv = floats(v * 2).chunks_exact(2).map(glam::Vec2::from_slice).collect();
    let tan = floats(v * 4).chunks_exact(4).map(glam::Vec4::from_slice).collect();
    let idx = words(i);
    let mut tex = |kind| { let n = (w * h * 4) as usize; let t = Tex::new(w, h, kind, b[at..at + n].to_vec()); at += n; t };
    let tex = PbrTextures { albedo: tex(TexKind::Color), normal: tex(TexKind::Normal), orm: tex(TexKind::Linear) };
    (MeshData { pos, nrm, uv, tan, idx, aux: vec![], below: vec![], flutter: vec![] }, tex)
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |i: usize, or: &str| a.get(i).cloned().unwrap_or(or.into());
    let (lights, views, rest) = (get(3, "noon,low,cloud"), get(4, "all"), get(5, ""));
    let shots = lights.split(',').flat_map(|l| views.split(',').map(move |v| (v.to_string(), l.to_string()))).collect();
    let plan = Plan { from: get(0, "."), out: get(1, "."), tag: get(2, "new"), shots, ao: !rest.contains("noao"), map: !rest.contains("nomap") };
    std::fs::create_dir_all(&plan.out).unwrap();
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }).disable::<bevy::winit::WinitPlugin>())
        .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO))
        .insert_resource(bevy::light::DirectionalLightShadowMap { size: 4096 })
        .insert_resource(plan)
        .init_resource::<Tour>()
        .add_systems(Startup, setup)
        .add_systems(Update, drive)
        .run();
}
fn setup(mut cmd: Commands, plan: Res<Plan>, mut tour: ResMut<Tour>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    let mut bytes = 0;
    for (name, at, turn) in [("mossy", Vec3::new(-0.15, -0.04, 1.0), 0.0f32), ("wall", Vec3::new(-2.55, -0.02, 0.35), 0.35), ("plain", Vec3::new(2.05, -0.04, 0.7), -0.4), ("cliff", Vec3::new(0.0, -0.1, -2.2), 0.0)] {
        let (m, t) = load(&format!("{}/{name}.bin", plan.from));
        bytes += [&t.albedo, &t.normal, &t.orm].iter().map(|t| t.mips.iter().map(Vec::len).sum::<usize>()).sum::<usize>() + m.pos.len() * 48 + m.idx.len() * 4;
        let mut mat = to_material(&t, &mut images, false);
        if !plan.map { mat.occlusion_texture = None }
        cmd.spawn((Mesh3d(meshes.add(to_mesh(&m, false))), MeshMaterial3d(mats.add(mat)), Transform::from_translation(at).with_rotation(Quat::from_rotation_y(turn))));
    }
    println!("{} MB for the graphics card", bytes >> 20);
    assert!(bytes < 1 << 30, "too much for a shared machine");
    cmd.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(400.0, 400.0))), MeshMaterial3d(mats.add(StandardMaterial { base_color: Color::srgb(0.34, 0.31, 0.24), perceptual_roughness: 1.0, ..default() }))));
    cmd.spawn((Sun, DirectionalLight { shadow_maps_enabled: true, ..default() }, CascadeShadowConfigBuilder { maximum_distance: 30.0, first_cascade_far_bound: 6.0, ..default() }.build()));
    tour.target = images.add(Image::new_target_texture(SIZE.0, SIZE.1, TextureFormat::Rgba8UnormSrgb, None));
    let mut cam = cmd.spawn((Camera3d::default(), Hdr, Msaa::Off, Fxaa::default(), Tonemapping::AgX, RenderTarget::Image(tour.target.clone().into()), Projection::from(PerspectiveProjection { fov: 0.70, far: 500.0, ..default() })));
    if plan.ao { cam.insert(ScreenSpaceAmbientOcclusion::default()); }
}
fn view(name: &str) -> Transform {
    let (from, to) = match name {
        "mossy" => (Vec3::new(-0.35, 1.0, 2.9), Vec3::new(-0.15, 0.40, 1.0)),
        "wall" => (Vec3::new(-2.0, 1.2, 2.5), Vec3::new(-2.50, 0.75, 0.4)),
        "plain" => (Vec3::new(1.75, 1.0, 2.7), Vec3::new(2.05, 0.38, 0.7)),
        "cliff" => (Vec3::new(0.9, 2.9, 1.6), Vec3::new(0.7, 2.9, -2.2)),
        _ => (Vec3::new(0.25, 1.75, 6.6), Vec3::new(-0.1, 1.05, 0.0)),
    };
    Transform::from_translation(from).looking_at(to, Vec3::Y)
}
/// The turn of the painted sky that brings its sun nearest to this side.
fn sky(height: f32, cloud: f32, side: Vec3) -> Sky {
    (0..360).map(|d| Sky { sun_height: height, sun_turn: d as f32, cloud, ..default() }).max_by(|a, b| a.sun_dir().dot(side).total_cmp(&b.sun_dir().dot(side))).unwrap()
}
fn drive(mut cmd: Commands, mut t: ResMut<Tour>, plan: Res<Plan>, mut cam: Query<(Entity, &mut Transform), With<Camera3d>>, mut sun: Query<(&mut Transform, &mut DirectionalLight), (With<Sun>, Without<Camera3d>)>, mut images: ResMut<Assets<Image>>, mut exit: MessageWriter<AppExit>) {
    let (Ok((eye, mut cam)), Ok((mut at, mut light))) = (cam.single_mut(), sun.single_mut()) else { return };
    let Some((v, l)) = plan.shots.get(t.step) else { t.frame += 1; if t.frame > 200 { exit.write(AppExit::Success); } return };
    if t.frame == 0 {
        *cam = view(v);
        if t.step == 0 || plan.shots[t.step - 1].1 != *l {
            let (map, dir, color, lux, ev) = if l.ends_with(".hdr") {
                let h = Hdri::load(std::path::Path::new(l)).unwrap();
                println!("{l}: its own sun {:?}", h.sun);
                let (d, c, s) = h.sun.unwrap_or((Vec3::Y, Color::WHITE, 0.0));
                let turn = if s > 0.0 { (-0.7 - d.x.atan2(d.z)).to_degrees() } else { 0.0 };
                (h.cubemap(512, turn), h.sun_dir(turn).unwrap_or(d), c, s, 14.0)
            } else {
                // Noon stands high and to the left. The low sun stands behind the rocks, right of the cliff.
                let s = match l.as_str() { "cloud" => sky(50.0, 1.0, Vec3::new(-0.5, 0.0, 1.0)), "low" => sky(14.0, 0.15, Vec3::new(1.0, 0.0, -0.45)), _ => sky(60.0, 0.15, Vec3::new(-0.6, 0.0, 0.8)) };
                let (c, lux) = s.sun();
                (s.cubemap(512), s.sun_dir(), c, lux, match l.as_str() { "cloud" => 11.0, "low" => 12.4, _ => 13.7 })
            };
            println!("{l}: sun from {dir:.2}, {lux:.0} lux");
            let map = images.add(map);
            *at = Transform::from_translation(dir).looking_at(Vec3::ZERO, Vec3::Y);
            (light.color, light.illuminance) = (color, lux);
            cmd.entity(eye).remove::<EnvironmentMapLight>().insert((Exposure { ev100: ev }, Skybox { image: Some(map.clone()), brightness: 1000.0, ..default() }, GeneratedEnvironmentMapLight { environment_map: map, intensity: 1000.0, ..default() }));
        }
    }
    t.frame += 1;
    // Shaders compile and pictures load during the first frames.
    let wait = if t.step == 0 { 200 } else { 40 };
    if t.frame == wait {
        let light = std::path::Path::new(l).file_stem().unwrap().to_string_lossy().to_string();
        cmd.spawn(Screenshot::image(t.target.clone())).observe(save_to_disk(format!("{}/{light}_{v}_{}.png", plan.out, plan.tag)));
    }
    if t.frame >= wait + 8 { t.step += 1; t.frame = 0; }
}
