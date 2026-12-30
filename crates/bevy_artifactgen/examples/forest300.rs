//! Frame time with 300 trees and with none, turn about, in one run. No window: 1920 x 1080 into a picture.
//! `cargo run --release -p bevy_artifactgen --example forest300 -- pine 1.0`
//! The first word is `oak`, `pine`, `beech` or `birch`. `bare` takes the leaves off.
//!
//! Each frame waits for the graphics card. Without a window nothing else does: the processor then hands over frames faster than
//! the card draws them, they pile up, and the next stretch pays for the pile. Two words show that:
//! - `pile` waits for nothing, so the pile runs on into the next stretch
//! - `pile clear` clears the pile between two stretches and says how long that took
//!
//! The camera draws depth first and takes one sample a pixel. `no_prepass` and `four_samples` undo that. `cut_once` calls
//! `ThingHandles::cut_once`. `reach=300` lets the sun's shadow maps end at 300 m, not at Bevy's 150.
//! `low` puts the sun 14 degrees high. `one` plants a single tree, 30 m away. `wide` plants 3000 of them, 60 to 360 m away.
//! `soft` lights far trees by the soft direction of the crown alone, as without `Turning::every_way`.
//! It also says what the processor does for one frame, apart from waiting: `game` is Bevy's main schedule, `render` its render schedule.
//! `card` is what the graphics card still needs once the frame is handed over. It is the one to compare when the processor is busy.
use bevy::{app::ScheduleRunnerPlugin, camera::{RenderTarget, ShadowLodOrigin}, core_pipeline::prepass::DepthPrepass, prelude::*, render::{Render, RenderApp, RenderSystems, render_resource::{PollType, TextureFormat}, renderer::RenderDevice}};
use bevy_artifactgen::artifactgen::{skin::TreeKind, thing::Thing, tree::*};
use bevy_artifactgen::*;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Instant;

#[derive(Component)]
struct Wood;
#[derive(Resource, Default)]
struct Clock { began: Option<Instant>, game: Vec<f32>, render: Vec<f32>, card: Vec<f32>, card_on: Vec<f32>, card_off: Vec<f32>, last: Option<Instant>, phase: usize, frames: Vec<f32>, since: f32, off: Vec<f32>, on: Vec<f32>, done: String }

fn asked(what: &str) -> bool {
    std::env::args().any(|a| a == what)
}
fn main() {
    let mut app = App::new();
    app.add_plugins((DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }), ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO), CoverPlugin))
        .init_resource::<Clock>()
        .add_systems(Startup, setup)
        .add_systems(First, |mut c: ResMut<Clock>| c.began = Some(Instant::now()))
        .add_systems(Update, tick)
        .add_systems(Last, |mut c: ResMut<Clock>| if let Some(t) = c.began && c.since > 1.5 {
            c.game.push(t.elapsed().as_secs_f32() * 1000.0);
            c.render.push(RENDERED.load(Ordering::Relaxed) as f32 / 1000.0);
            c.card.push(CARD.load(Ordering::Relaxed) as f32 / 1000.0);
        });
    app.sub_app_mut(RenderApp)
        .add_systems(Render, (|| *RENDER_BEGAN.lock().unwrap() = Some(Instant::now())).in_set(RenderSystems::ExtractCommands))
        .add_systems(Render, wait.in_set(RenderSystems::Cleanup));
    app.run();
}
/// Frames to go until the render world clears the pile. Bevy draws a frame while the next one is worked out, so the last frames of a
/// stretch are handed over only after it has ended.
static CLEAR_IN: AtomicU32 = AtomicU32::new(0);
/// Microseconds the last clearing took, plus one. 0 while it is still to come.
static CLEARED: AtomicU32 = AtomicU32::new(0);
static RENDER_BEGAN: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
/// Microseconds from the start of the last render schedule until its frame was handed over.
static RENDERED: AtomicU32 = AtomicU32::new(0);
/// Microseconds the card took for the last frame after that.
static CARD: AtomicU32 = AtomicU32::new(0);
/// Runs after each frame was handed to the card.
fn wait(gpu: Res<RenderDevice>) {
    let from = Instant::now();
    if let Some(t) = *RENDER_BEGAN.lock().unwrap() { RENDERED.store((from - t).as_micros() as u32, Ordering::Relaxed) }
    let drain = || gpu.poll(PollType::wait_indefinitely()).expect("the graphics card stopped answering");
    match CLEAR_IN.load(Ordering::Relaxed) {
        0 => { if !asked("pile") { drain(); CARD.store(from.elapsed().as_micros() as u32, Ordering::Relaxed); } }
        1 => {
            drain();
            CLEAR_IN.store(0, Ordering::Relaxed);
            CLEARED.store(from.elapsed().as_micros() as u32 + 1, Ordering::Release);
        }
        n => CLEAR_IN.store(n - 1, Ordering::Relaxed),
    }
}
fn setup(mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>) {
    let kind = [("pine", TreeKind::Pine), ("beech", TreeKind::Beech), ("birch", TreeKind::Birch)].into_iter().find(|k| asked(k.0)).map_or(TreeKind::Oak, |k| k.1);
    let quality = std::env::args().filter_map(|a| a.parse::<f32>().ok()).next().unwrap_or(1.0);
    let all = cmd.spawn((Wood, Transform::default(), Visibility::Hidden)).id();
    let kinds: Vec<_> = (0..3).map(|s| {
        let from = Instant::now();
        let tree = Thing::Tree(TreeParams { leaves: if asked("bare") { 0.0 } else { 1.0 }, ..TreeParams::fit(kind, 11.0, s + 1) }).bake();
        println!("baked in {:.2} s", from.elapsed().as_secs_f32());
        if let Some(t) = &tree.turning { println!("far tree: {:.1} MB of texture", [&t.tex.albedo, &t.tex.normal, &t.tex.orm].iter().map(|t| t.bytes()).sum::<usize>() as f32 / 1e6) }
        let h = upload_thing(&tree, &mut meshes, &mut leaf, &mut far, &mut images);
        if asked("cut_once") { h.cut_once(&mut leaf, &mut far) }
        h
    }).collect();
    println!("{kind:?}{}, quality {quality}", if asked("bare") { " without leaves" } else { "" });
    if asked("one") {
        let e = spawn_thing(&mut cmd, &kinds[1], Transform::from_xyz(0.0, 0.0, -22.0), quality);
        cmd.entity(all).add_child(e);
    }
    if asked("soft") { for (_, m) in far.iter_mut() { let w = &mut m.extension.wind.before.w; if *w >= 0.0 { *w = -1.0 - *w } } }
    for i in 0..if asked("wide") { 3000u32 } else { 0 } {
        let (x, z) = ((i % 60) as f32, (i / 60) as f32);
        let e = spawn_thing(&mut cmd, &kinds[(i % 3) as usize], Transform::from_xyz((x - 29.5) * 6.0, 0.0, -52.0 - z * 6.0).with_rotation(Quat::from_rotation_y(i as f32)), quality);
        cmd.entity(all).add_child(e);
    }
    for i in 0..if asked("one") || asked("wide") { 0 } else { 300u32 } {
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
    if !asked("no_prepass") { cam.insert(DepthPrepass); }
    // Bevy smooths edges with four samples a pixel unless told not to.
    if !asked("four_samples") { cam.insert(Msaa::Off); }
    let reach = std::env::args().find_map(|a| a.strip_prefix("reach=")?.parse::<f32>().ok()).unwrap_or(150.0);
    let cascades = bevy::light::CascadeShadowConfigBuilder { maximum_distance: reach, ..default() }.build();
    cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, cascades, Transform::from_translation(if asked("low") { Vec3::new(-3.0, 0.8, 1.0) } else { Vec3::new(-2.0, 3.0, 3.0) }).looking_at(Vec3::ZERO, Vec3::Y)));
}
/// Six stretches of 4 s, none and all turn about. The first 1.5 s of each do not count.
fn tick(mut c: ResMut<Clock>, mut wood: Query<&mut Visibility, With<Wood>>, drawn: Query<(), With<Mesh3d>>, mut exit: MessageWriter<AppExit>) {
    if !c.done.is_empty() {
        // Between two stretches. The clock stands still until the card has nothing left to draw.
        let took = CLEARED.swap(0, Ordering::Acquire);
        if took == 0 { return }
        println!("{}, then {:.0} ms until the card was done", std::mem::take(&mut c.done), (took - 1) as f32 / 1e3);
        next(&mut c, &mut wood, &mut exit);
        return;
    }
    let now = Instant::now();
    let Some(last) = c.last.replace(now) else { return };
    let dt = (now - last).as_secs_f32();
    c.since += dt;
    if c.since > 1.5 { c.frames.push(dt * 1000.0) }
    if c.since < 4.0 { return }
    c.frames.sort_by(f32::total_cmp);
    let mid = c.frames.get(c.frames.len() / 2).copied().unwrap_or(0.0);
    let on = c.phase % 2 == 1;
    let line = format!("{}: median {mid:.2} ms over {} frames", if on { "300 trees" } else { "none     " }, c.frames.len());
    let middle = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); v.get(v.len() / 2).copied().unwrap_or(0.0) };
    let (game, render, card) = (middle(&mut c.game), middle(&mut c.render), middle(&mut c.card));
    println!("{}, processor: game {game:.2} ms, render {render:.2} ms, card {card:.2} ms, {} entities with a mesh", if on { "trees" } else { "none" }, drawn.iter().count());
    if on { c.on.push(mid); c.card_on.push(card) } else { c.off.push(mid); c.card_off.push(card) }
    if asked("pile") && !asked("clear") {
        println!("{line}");
        next(&mut c, &mut wood, &mut exit);
        // As the clock would run if nobody knew of the pile.
        c.last = Some(now);
    } else {
        c.done = line;
        CLEAR_IN.store(3, Ordering::Relaxed);
    }
}
/// Shows or hides the trees and starts the clock anew.
fn next(c: &mut Clock, wood: &mut Query<&mut Visibility, With<Wood>>, exit: &mut MessageWriter<AppExit>) {
    c.frames.clear();
    c.game.clear();
    c.render.clear();
    c.card.clear();
    (c.since, c.last) = (0.0, None);
    c.phase += 1;
    for mut v in wood { *v = if c.phase % 2 == 1 { Visibility::Inherited } else { Visibility::Hidden } }
    if c.phase == 6 {
        let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
        println!("300 trees add {:.2} ms", mean(&c.on) - mean(&c.off));
        println!("on the card {:.2} ms", mean(&c.card_on) - mean(&c.card_off));
        exit.write(AppExit::Success);
    }
}
