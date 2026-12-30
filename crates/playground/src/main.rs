//! The artifactgen playground.
//!   playground                          open the window
//!   playground --smoke out.png [n]      open the window on scene n, time it, save a picture, close
//!                                       with --clicks it hits the rock three times first
//!   playground --time in.json          print frame times at 1920x1080, without a window
//!   playground --shot in.json out.png   render without a window; in.json holds one spec or a list; --quick for half size
mod rt;
mod sky_once;
mod smash;
mod spec;
mod stage;
mod ui;
#[cfg(target_arch = "wasm32")]
mod web;

use bevy::app::ScheduleRunnerPlugin;
use bevy::prelude::*;
use bevy::window::ExitCondition;
use bevy::winit::WinitPlugin;
use spec::Spec;

/// The exit value goes out to the shell, so a run that failed does not look like a good one.
fn main() -> AppExit {
    let args: Vec<String> = std::env::args().collect();
    let shot = args.iter().position(|a| a == "--shot" || a == "--time" || a == "--film");
    let mut app = App::new();
    let log = bevy::log::LogPlugin { filter: "error,playground=info".into(), ..default() };
    // `TEXTURES=16` asks for a device that promises no more than WebGPU does: 16 textures in a shader, and no lists of textures.
    let gpu = if let Some(most) = std::env::var("TEXTURES").ok().and_then(|n| n.parse().ok()) {
        let few = bevy::render::render_resource::WgpuLimits { max_sampled_textures_per_shader_stage: most, max_samplers_per_shader_stage: 16, ..bevy::render::render_resource::WgpuLimits::unlimited() };
        use bevy::render::render_resource::WgpuFeatures as F;
        bevy::render::settings::WgpuSettings { constrained_limits: Some(few), disabled_features: Some(F::TEXTURE_BINDING_ARRAY | F::BUFFER_BINDING_ARRAY | F::PARTIALLY_BOUND_BINDING_ARRAY | F::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING), ..default() }
    } else { default() };
    let gpu = bevy::render::RenderPlugin { render_creation: gpu.into(), ..default() };
    if let Some(i) = shot {
        let text = std::fs::read_to_string(&args[i + 1]).expect("shot file");
        let v: serde_json::Value = serde_json::from_str(&text).expect("shot json");
        let list: Vec<serde_json::Value> = if let Some(a) = v.as_array() { a.clone() } else { vec![v] };
        let specs: Vec<(String, Spec)> = list.into_iter().map(stage::read_shot).collect();
        let out = args.get(i + 2).cloned().unwrap_or_default();
        app.add_plugins(
            DefaultPlugins
                .set(log)
                .set(gpu)
                .set(WindowPlugin { primary_window: None, exit_condition: ExitCondition::DontExit, ..default() })
                .disable::<WinitPlugin>(),
        )
        .add_plugins(ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO))
        .insert_resource({
            let mut s = stage::Shots::new(specs, out, args.iter().any(|a| a == "--quick"), args[i] == "--time");
            s.film = if args[i] == "--film" { std::env::var("FRAMES").ok().and_then(|n| n.parse().ok()).unwrap_or(120) } else { 0 };
            s
        });
    } else {
        app.add_plugins(DefaultPlugins.set(log).set(gpu).set(WindowPlugin {
            primary_window: Some(Window { title: "artifactgen playground".into(), resolution: (1600, 950).into(), present_mode: if args.iter().any(|a| a == "--smoke") { bevy::window::PresentMode::AutoNoVsync } else { bevy::window::PresentMode::AutoVsync }, canvas: Some("#view".into()), fit_canvas_to_parent: true, ..default() }),
            ..default()
        }));
        let scenes: Vec<serde_json::Value> = serde_json::from_str(include_str!("../scenes.json")).expect("built-in scenes");
        let smoke = args.iter().position(|a| a == "--smoke");
        let n = smoke.and_then(|i| args.get(i + 2)).and_then(|n| n.parse().ok()).unwrap_or(2usize);
        #[cfg(target_arch = "wasm32")]
        let n = { let want = web::scene(); scenes.iter().position(|s| s["name"].as_str().is_some_and(|x| x.eq_ignore_ascii_case(&want))).unwrap_or(1.min(n)) };
        app.insert_resource(stage::Current(stage::read_shot(scenes[n % scenes.len()].clone()).1)).add_plugins(ui::UiPlugin);
        if args.iter().any(|a| a == "--clicks") {
            app.insert_resource(ui::Robot { at: vec![Vec2::new(760.0, 330.0), Vec2::new(900.0, 400.0), Vec2::new(800.0, 560.0)], wait: 1.0, asked: None });
        }
        if let Some(i) = smoke {
            app.insert_resource(stage::Smoke::new(args[i + 1].clone())).add_systems(Update, stage::smoke);
        }
    }
    app.add_plugins(stage::StagePlugin).run()
}
