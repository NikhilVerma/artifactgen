//! Frame time with 300 trees and with none, turn about, in one run. No window: 1920 x 1080 into a picture.
//! `cargo run --release -p bevy_artifactgen --example forest300 -- pine 1.0`
//!
//! Each frame waits for the graphics card. Without a window nothing else does: the processor then hands over frames faster than
//! the card draws them, they pile up, and the next stretch pays for the pile. Add `pile` to see that happen.
use bevy::{app::ScheduleRunnerPlugin, camera::{RenderTarget, ShadowLodOrigin}, core_pipeline::prepass::DepthPrepass, prelude::*, render::{Render, RenderApp, RenderSystems, render_resource::{PollType, TextureFormat}, renderer::RenderDevice}};
use bevy_artifactgen::artifactgen::{skin::TreeKind, thing::Thing, tree::*};
use bevy_artifactgen::*;
use std::time::Instant;

#[derive(Component)]
struct Wood;
#[derive(Resource, Default)]
struct Clock { last: Option<Instant>, phase: usize, frames: Vec<f32>, since: f32, off: Vec<f32>, on: Vec<f32> }

fn main() {
    let mut app = App::new();
    app.add_plugins((DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }), ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO), CoverPlugin))
        .init_resource::<Clock>()
        .add_systems(Startup, setup)
        .add_systems(Update, tick);
    if !std::env::args().any(|a| a == "pile") {
        app.sub_app_mut(RenderApp).add_systems(Render, wait.in_set(RenderSystems::Cleanup));
    }
    app.run();
}
fn wait(gpu: Res<RenderDevice>) {
    drain(&gpu);
}
/// Waits until the card has drawn all it was given, and says how long that took in milliseconds.
fn drain(gpu: &RenderDevice) -> f32 {
    let from = Instant::now();
    let _ = gpu.poll(PollType::wait_indefinitely());
    from.elapsed().as_secs_f32() * 1000.0
}
fn setup(mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>) {
    let kind = if std::env::args().any(|a| a == "pine") { TreeKind::Pine } else { TreeKind::Oak };
    let quality = std::env::args().filter_map(|a| a.parse::<f32>().ok()).next().unwrap_or(1.0);
    let all = cmd.spawn((Wood, Transform::default(), Visibility::Hidden)).id();
    let kinds: Vec<_> = (0..3).map(|s| {
        let from = Instant::now();
        let tree = Thing::Tree(TreeParams::fit(kind, 11.0, s + 1)).bake();
        println!("baked in {:.2} s", from.elapsed().as_secs_f32());
        if let Some(t) = &tree.turning { println!("far tree: {:.1} MB of texture", [&t.tex.albedo, &t.tex.normal, &t.tex.orm].iter().map(|t| t.bytes()).sum::<usize>() as f32 / 1e6) }
        upload_thing(&tree, &mut meshes, &mut leaf, &mut far, &mut images)
    }).collect();
    println!("{kind:?}, quality {quality}");
    for i in 0..300u32 {
        let (x, z) = ((i % 15) as f32, (i / 15) as f32);
        let jitter = |k: u32| ((i * 7919 + k * 104729) % 1000) as f32 / 1000.0 - 0.5;
        let place = Transform::from_xyz((x - 7.0) * 9.0 + jitter(1) * 6.0, 0.0, -6.0 - z * 9.0 + jitter(2) * 6.0).with_rotation(Quat::from_rotation_y(jitter(3) * 6.28));
        let e = spawn_thing(&mut cmd, &kinds[(i % 3) as usize], place, quality);
        cmd.entity(all).add_child(e);
    }
    cmd.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(500.0, 500.0))), MeshMaterial3d(mats.add(Color::srgb(0.2, 0.25, 0.1)))));
    let picture = images.add(Image::new_target_texture(1920, 1080, TextureFormat::Rgba8UnormSrgb, None));
    let mut cam = cmd.spawn((Camera3d::default(), ShadowLodOrigin, RenderTarget::Image(picture.into()), Transform::from_xyz(0.0, 1.8, 8.0).looking_at(Vec3::new(0.0, 4.0, -60.0), Vec3::Y)));
    // Leaves are lit once per pixel only when the camera draws depth first. Bevy does not do that by itself.
    if !std::env::args().any(|a| a == "no_prepass") { cam.insert(DepthPrepass); }
    // Bevy smooths edges with four samples a pixel unless told not to.
    if std::env::args().any(|a| a == "one_sample") { cam.insert(Msaa::Off); }
    cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(-2.0, 3.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
}
/// Six stretches of 4 s, none and all turn about. The first 1.5 s of each do not count.
fn tick(mut c: ResMut<Clock>, mut wood: Query<&mut Visibility, With<Wood>>, mut exit: MessageWriter<AppExit>, gpu: Res<RenderDevice>) {
    let now = Instant::now();
    let Some(last) = c.last.replace(now) else { return };
    let dt = (now - last).as_secs_f32();
    c.since += dt;
    if c.since > 1.5 { c.frames.push(dt * 1000.0) }
    if c.since < 4.0 { return }
    c.frames.sort_by(f32::total_cmp);
    let mid = c.frames.get(c.frames.len() / 2).copied().unwrap_or(0.0);
    let on = c.phase % 2 == 1;
    // Only looks at the pile, and leaves it for the next stretch unless asked to clear it.
    let pile = if std::env::args().any(|a| a == "clear") { format!(", then {:.0} ms until the card was done", drain(&gpu)) } else { String::new() };
    println!("{}: median {mid:.2} ms over {} frames{pile}", if on { "300 trees" } else { "none     " }, c.frames.len());
    if on { c.on.push(mid) } else { c.off.push(mid) }
    c.frames.clear();
    c.since = 0.0;
    c.phase += 1;
    for mut v in &mut wood { *v = if c.phase % 2 == 1 { Visibility::Inherited } else { Visibility::Hidden } }
    if c.phase == 6 {
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        println!("300 trees add {:.2} ms", mean(&c.on) - mean(&c.off));
        exit.write(AppExit::Success);
    }
}
