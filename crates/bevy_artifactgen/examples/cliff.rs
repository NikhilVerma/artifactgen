//! A limestone cliff of 200 x 60 m from one tile and one wide layer: cargo run --release -p bevy_artifactgen --example cliff
//! `-- wall` shows a plain box as a mossy stone wall instead, `-- cut` one of squared stones without moss.
//! `-- shot FOLDER [granite|slate|...] [wall|cut]` saves pictures at 10, 50 and 300 m. `-- time` compares the frame time with a plain tile.
use bevy::camera::RenderTarget;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy::render::render_resource::{PollType, TextureFormat};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy::render::{Render, RenderApp, RenderSystems, renderer::RenderDevice};
use bevy_artifactgen::artifactgen::{glam, rock::RockKind, skin::*};
use bevy_artifactgen::*;

const WHOLE: glam::Vec2 = glam::Vec2::new(200.0, 60.0);

/// What to do by itself: the views left, and where the pictures go. No folder: measure time.
#[derive(Resource)]
struct Tour {
    folder: Option<String>,
    name: String,
    step: usize,
    frame: u32,
    from: std::time::Instant,
    target: Handle<Image>,
    times: [Vec<f32>; 2],
}
#[derive(Component)]
struct Plain;
#[derive(Component)]
struct Shifted;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let kind = RockKind::ALL.into_iter().find(|k| args.iter().any(|a| format!("{k:?}").eq_ignore_ascii_case(a))).unwrap_or(RockKind::Limestone);
    let wall = [("wall", Style::Rubble), ("cut", Style::Cut)].into_iter().find(|w| args.iter().any(|a| a == w.0));
    assert!(!(wall.is_some() && args[0] == "time"), "only the cliff has a plain twin to compare with");
    let mut app = App::new();
    let tour = matches!(args.first().map(String::as_str), Some("shot" | "time"));
    if tour {
        app.add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }).disable::<bevy::winit::WinitPlugin>());
        app.add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO));
        let folder = (args[0] == "shot").then(|| args.get(1).cloned().unwrap_or("out/cliff".into()));
        if let Some(f) = &folder { std::fs::create_dir_all(f).unwrap() }
        app.insert_resource(Tour { folder, name: match wall { Some(("wall", _)) => "wall".into(), Some((n, _)) => format!("{kind:?}_{n}").to_lowercase(), None => format!("{kind:?}").to_lowercase() }, step: 0, frame: 0, from: std::time::Instant::now(), target: default(), times: default() }).add_systems(Update, drive);
        // Waits for the GPU after each frame, so times are true.
        app.sub_app_mut(RenderApp).add_systems(Render, (|d: Res<RenderDevice>| { let _ = d.poll(PollType::wait_indefinitely()); }).in_set(RenderSystems::Cleanup));
    } else {
        app.add_plugins(DefaultPlugins);
    }
    app.insert_resource(Kind(kind, wall.map(|w| w.1))).add_plugins(LaidPlugin).insert_resource(bevy::light::DirectionalLightShadowMap { size: 4096 }).add_systems(Startup, setup).run();
}
#[derive(Resource)]
struct Kind(RockKind, Option<Style>);

fn setup(mut cmd: Commands, kind: Res<Kind>, device: Res<RenderDevice>, tour: Option<ResMut<Tour>>, mut meshes: ResMut<Assets<Mesh>>, mut laid: ResMut<Assets<LaidMaterial>>, mut plain: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    cmd.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(900.0, 900.0))), MeshMaterial3d(plain.add(StandardMaterial { base_color: Color::srgb(0.30, 0.31, 0.20), perceptual_roughness: 1.0, ..default() }))));
    // Phones and some browsers cannot read packed textures.
    let packs = device.features().contains(bevy::render::settings::WgpuFeatures::TEXTURE_COMPRESSION_BC);
    if let Some(style) = kind.1 {
        // Any upright mesh will do, without UVs. This one is a box.
        let p = SheetParams { material: artifactgen::skin::Material::Masonry(Masonry::of(style, kind.0)), metres: glam::Vec2::new(20.0, 5.0), texture_size: 4096, growth: Growth { moss: if style == Style::Rubble { 0.45 } else { 0.0 }, ..default() }, ..default() };
        let mut stone = p.spread(glam::Vec2::new(30.0, 15.0), 2048).unwrap();
        if packs { stone.near.tex.compress_small(); stone.wide.tex.compress_small() }
        cmd.spawn((Shifted, Mesh3d(meshes.add(Cuboid::new(30.0, 15.0, 4.0))), MeshMaterial3d(upload_laid(&stone, Across::Box(Vec3::new(-15.0, -7.5, 2.0)), &mut laid, &mut images)), Transform::from_xyz(-14.0, 7.5, -2.0)));
    } else { cliff(kind.0, packs, tour.as_ref().is_some_and(|t| t.folder.is_none()), &mut cmd, &mut meshes, &mut laid, &mut plain, &mut images) }
    cmd.spawn((Sun, DirectionalLight { illuminance: 90_000.0, shadow_maps_enabled: true, ..default() }, CascadeShadowConfigBuilder { maximum_distance: 500.0, first_cascade_far_bound: 25.0, ..default() }.build(), sun(false)));
    let mut cam = cmd.spawn((Camera3d::default(), view(1, kind.1.is_some()), bevy::camera::Exposure { ev100: 14.3 }, Projection::from(PerspectiveProjection { fov: 0.75, far: 1000.0, ..default() }), AmbientLight { color: Color::srgb(0.75, 0.87, 1.0), brightness: 9_000.0, ..default() }, Camera { clear_color: Color::srgb(0.55, 0.68, 0.82).into(), ..default() }));
    if let Some(mut t) = tour {
        t.target = images.add(Image::new_target_texture(1920, 1080, TextureFormat::Rgba8UnormSrgb, None));
        cam.insert(RenderTarget::Image(t.target.clone().into()));
    }
}
#[allow(clippy::too_many_arguments)]
fn cliff(kind: RockKind, packs: bool, timing: bool, cmd: &mut Commands, meshes: &mut Assets<Mesh>, laid: &mut Assets<LaidMaterial>, plain: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) {
    // In a game, bake in a task or a build step, as in the `game` example.
    let mut cliff = SheetParams { material: artifactgen::skin::Material::Cliff(Cliff::of(kind)), metres: glam::Vec2::splat(32.0), texture_size: 2048, ..default() }.spread(WHOLE, 2048).unwrap();
    if packs { cliff.near.tex.compress_small(); cliff.wide.tex.compress_small() }
    // The wide layer also gives the shape, so ledges cast shadows.
    let mesh = cliff.wide.relief(800, 240);
    // The same mesh with the bare tile, only to compare times.
    let mut bare = mesh.clone();
    bare.uv.iter_mut().for_each(|u| *u = *u * WHOLE / 32.0);
    let near = to_material(&cliff.near.tex, images, true);
    cmd.spawn((Shifted, Mesh3d(meshes.add(to_mesh(&mesh, false))), MeshMaterial3d(upload_laid(&cliff, Across::Uv, laid, images))));
    if timing { cmd.spawn((Plain, Visibility::Hidden, Mesh3d(meshes.add(to_mesh(&bare, false))), MeshMaterial3d(plain.add(near)))); }
}
#[derive(Component)]
struct Sun;
fn sun(right: bool) -> Transform {
    Transform::from_translation(if right { Vec3::new(0.80, 0.55, 0.45) } else { Vec3::new(-0.55, 0.65, 0.55) }).looking_at(Vec3::ZERO, Vec3::Y)
}
/// 10, 50 and 300 m away. A wall is lower, and its foot matters.
fn view(i: usize, wall: bool) -> Transform {
    let (from, to) = if wall { [(Vec3::new(-20.0, 2.0, 10.0), Vec3::new(-19.0, 3.6, 0.0)), (Vec3::new(-10.0, 6.0, 50.0), Vec3::new(-13.0, 7.5, 0.0)), (Vec3::new(-60.0, 30.0, 290.0), Vec3::new(-14.0, 20.0, 0.0))][i] } else { [(Vec3::new(-20.0, 9.0, 11.0), Vec3::new(-19.0, 10.0, 0.0)), (Vec3::new(-14.0, 16.0, 51.0), Vec3::new(-8.0, 24.0, 0.0)), (Vec3::new(-60.0, 30.0, 290.0), Vec3::new(0.0, 36.0, 0.0))][i] };
    Transform::from_translation(from).looking_at(to, Vec3::Y)
}
fn drive(mut cmd: Commands, mut t: ResMut<Tour>, kind: Res<Kind>, mut cam: Query<&mut Transform, (With<Camera3d>, Without<Sun>)>, mut light: Query<&mut Transform, With<Sun>>, mut a: Query<&mut Visibility, (With<Shifted>, Without<Plain>)>, mut b: Query<&mut Visibility, With<Plain>>, mut exit: MessageWriter<AppExit>) {
    let Ok(mut cam) = cam.single_mut() else { return };
    t.frame += 1;
    const NAMES: [&str; 3] = ["10m", "50m", "300m"];
    if let Some(folder) = t.folder.clone() {
        if t.step == 6 { if t.frame > 60 { exit.write(AppExit::Success); } return }
        *cam = view(t.step / 2, kind.1.is_some());
        *light.single_mut().unwrap() = sun(t.step % 2 == 1);
        // Shaders compile and textures load during the first frames.
        if t.frame == if t.step == 0 { 240 } else { 20 } {
            let path = format!("{folder}/{}_{}_{}.png", t.name, NAMES[t.step / 2], ["left", "right"][t.step % 2]);
            cmd.spawn(Screenshot::image(t.target.clone())).observe(save_to_disk(path));
        }
        if t.frame >= if t.step == 0 { 246 } else { 26 } { t.step += 1; t.frame = 0; }
        return;
    }
    // Time: turn about, so a slow spell hits both alike. The cliff fills the picture in the first two views.
    let (v, turn) = (t.step / 20, t.step % 20);
    if v == 2 { exit.write(AppExit::Success); return }
    *cam = if v == 0 { Transform::from_xyz(-20.0, 20.0, 12.0).looking_at(Vec3::new(-19.0, 20.0, 0.0), Vec3::Y) } else { Transform::from_xyz(0.0, 30.0, 58.0).looking_at(Vec3::new(0.0, 30.0, 0.0), Vec3::Y) };
    let plain = turn % 2 == 0;
    *a.single_mut().unwrap() = if plain { Visibility::Hidden } else { Visibility::Visible };
    *b.single_mut().unwrap() = if plain { Visibility::Visible } else { Visibility::Hidden };
    let start = if t.step == 0 { 300 } else { 15 };
    if t.frame == start { t.from = std::time::Instant::now() }
    if t.frame == start + 100 {
        let ms = t.from.elapsed().as_secs_f32() * 10.0;
        t.times[!plain as usize].push(ms);
        t.step += 1;
        t.frame = 0;
        if turn == 19 {
            let mid = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); (v[0], (v[4] + v[5]) * 0.5, v[9]) };
            let [p, l] = &mut t.times;
            let (p, l) = (mid(p), mid(l));
            println!("{}: plain tile {:.2} ms ({:.2} to {:.2}), laid {:.2} ms ({:.2} to {:.2}), difference {:+.2}", ["12 m", "58 m"][v], p.1, p.0, p.2, l.1, l.0, l.2, l.1 - p.1);
            t.times = default();
        }
    }
}
