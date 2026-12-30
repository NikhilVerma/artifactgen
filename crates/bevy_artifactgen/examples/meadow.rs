//! A meadow to the horizon, without a window: stills, walks and frame times at 1920 x 1080.
//! `cargo run --release -p bevy_artifactgen --example meadow -- <folder> [words]`
//!
//! - `mix=grass|clover|litter`  what grows
//! - `light=day|turned|low|against|grey`  one or more, with commas. `turned`: as `day`, the sun on the other side
//! - `see=near,10,30,100,down`  how far away the camera looks from 1.5 m
//! - `truth`  the plants themselves everywhere, no blades. Slow, and large: `half=` tiles to each side
//! - `plan`  adds up the memory and stops. Every run does the sum first, and draws nothing above `most=` GB, 4 at most
//! - `uneven=0.6`  broad patches, from 0, a lawn, to 1. Compare with `truth` at 0
//! - `clumps=0.3`  clumps on bare ground, this dense on average
//! - `walk=2.0:60`  metres and frames, saved one by one. `stand=60` stands still in the wind
//! - `flat`  level ground and a painted horizon. `time`, `truth`, `mask`, `clumps` and `blades=plain` have it too
//! - `hills`, `mask`  steeper hills; paths and bare spots
//! - `plain`, `average`  ground without the meadow on it; ground in one flat colour, as engines without the table have it
//! - `ground=mixed`  the ground that mixes soil and meadow, as with `mask`. Otherwise it is a `StandardMaterial`
//! - `blades=plain`  blades as ordinary meshes in a `StandardMaterial`, none of our shaders. Compare with `bare`. Level ground only
//! - `edges=four`  how edges get smooth: `taa` over many frames, `four` samples a pixel, `smaa`, `fxaa`, or `none`
//! - `cascades=4`  shadow maps of the sun, 2 otherwise
//! - `wind=0.5`  its strength
//! - `part=2/4`  with `walk`: only the second quarter of its pictures, for a long walk in several runs
//! - `windy`  with `walk`: in the wind, and each frame is a step, as in a game
//! - `rolling`  with `time`: on the rolling ground with its trees, not on level ground
//! - `time`  frame times: with nothing, ground, blades, and all. With `walk=40:600`: the times on a walk, and its slowest frames
//! - `again`  with `time` and `walk`: there, back and there once more, so what is slow only the first time shows. Says what came in slow frames,
//!   and when the mesh memory on the card grows
//! - `room=0`  no room for flowers at the start, see `FlowerRoom`
use bevy::{app::ScheduleRunnerPlugin, camera::{CameraMainTextureUsages, Exposure, Hdr, RenderTarget, ShadowLodOrigin}, core_pipeline::{Skybox, prepass::DepthPrepass, tonemapping::Tonemapping}, light::{CascadeShadowConfigBuilder, GeneratedEnvironmentMapLight, NotShadowCaster}, prelude::*, render::{Render, RenderApp, RenderSystems, render_resource::{PollType, TextureFormat, TextureUsages}, renderer::RenderDevice, view::screenshot::{Screenshot, save_to_disk}}};
use bevy_artifactgen::artifactgen::{MeshData, cover::{CoverAsset, CoverParams, Ground, GroundParams, Species, ecology::Layer, generate_cover, generate_ground, meadow::*}};
use bevy_artifactgen::*;
use std::{sync::Arc, time::Instant};

/// The words after the program's name. The ground asks for them at each place, so they are read once.
fn words() -> &'static [String] {
    static W: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    W.get_or_init(|| std::env::args().skip(1).collect())
}
fn word(k: &str) -> Option<String> {
    words().iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('=').map(String::from))
}
fn asked(k: &str) -> bool {
    words().iter().any(|a| a == k)
}
/// Pictures follow each other frame by frame, with wind.
fn moves() -> bool {
    word("stand").is_some() || asked("windy")
}
fn layers() -> Vec<Layer> {
    let l = |species, amount| Layer { amount, plant: CoverParams { species, texture_size: 1024, ..default() } };
    match word("mix").as_deref().unwrap_or("grass") {
        "clover" => vec![l(Species::Clover, 0.8), l(Species::Lawn, 0.6), l(Species::Dandelion, 0.5)],
        "litter" => vec![l(Species::LeafLitter, 0.7), l(Species::DryGrass, 0.4)],
        "flowers" => {
            let tall = |species, amount, height| Layer { amount, plant: CoverParams { species, height, flowers: 1.0, texture_size: 1024, ..default() } };
            vec![l(Species::Meadow, 0.9), l(Species::Clover, 0.3), l(Species::Lawn, 0.4), tall(Species::Daisy, 1.0, 2.4), tall(Species::Dandelion, 0.8, 1.6)]
        }
        "one" => vec![l(Species::Meadow, 1.0)],
        _ => vec![l(Species::Meadow, 0.9), l(Species::Clover, 0.3), l(Species::Lawn, 0.4)],
    }
}
/// Level ground under an empty sky, to measure on. Otherwise the meadow rolls, and its own ridge with trees is the far edge.
fn level() -> bool {
    ["flat", "truth", "mask", "blades=plain"].into_iter().any(asked) || asked("time") && !asked("rolling") || word("clumps").is_some()
}
fn hill(p: Vec2) -> f32 {
    if asked("hills") { return 1.6 * (p.x * 0.09).sin() * (p.y * 0.07 + 0.6).cos() + 0.35 * (p.x * 0.31 + p.y * 0.23).sin() }
    if level() { return 0.0 }
    use bevy_artifactgen::artifactgen::{glam::Vec3 as V, util::noise};
    let r = p.length();
    let away = p / r.max(1.0);
    let roll = 1.5 * noise(V::new(p.x / 34.0, p.y / 34.0, 0.5), 91) + 3.5 * noise(V::new(p.x / 90.0, p.y / 90.0, 2.5), 92) * (r / 60.0).min(1.0);
    let ridge = 15.0 + 9.0 * noise(V::new(away.x * 1.7, away.y * 1.7, 4.5), 93);
    let t = ((r - 70.0) / 200.0).clamp(0.0, 1.0);
    roll + ridge * t * t * (3.0 - 2.0 * t)
}
/// Our own trees along the ridge, in groups.
fn trees(cmd: &mut Commands, meshes: &mut Assets<Mesh>, leaf: &mut Assets<CoverMaterial>, far: &mut Assets<FarMaterial>, images: &mut Assets<Image>) {
    use bevy_artifactgen::artifactgen::{glam::Vec3 as V, skin::TreeKind, thing::Thing, tree::TreeParams, util::{hash3, noise, unit}};
    let kinds: Vec<_> = [(TreeKind::Oak, 12.0, 1), (TreeKind::Beech, 14.0, 2), (TreeKind::Birch, 10.0, 3)].into_iter().map(|(k, tall, seed)| upload_thing(&Thing::Tree(TreeParams::fit(k, tall, seed)).bake(), meshes, leaf, far, images)).collect();
    // These trees only stand in for a background. Until ours pass light on from leaf to leaf, their leaves are lighter here.
    for (_, m) in leaf.iter_mut().filter(|m| m.1.base.diffuse_transmission > 0.5) { m.base.base_color = Color::linear_rgb(2.2, 2.1, 1.7) }
    for (_, m) in far.iter_mut() { m.base.base_color = Color::linear_rgb(2.2, 2.1, 1.7) }
    let mut n = 0;
    for i in 0..420u32 {
        let chance = |k: i32| unit(hash3(i as i32, k, 0, 95));
        let turn = chance(1) * std::f32::consts::TAU;
        let r = 190.0 + 110.0 * chance(2);
        let p = Vec2::new(turn.cos(), turn.sin()) * r;
        if noise(V::new(p.x / 45.0, p.y / 45.0, 6.5), 94) + 0.35 * (chance(3) - 0.5) < 0.0 { continue }
        // Crowns come down to the grass at the edge of a wood, and bushes stand at its feet.
        let size = 0.7 + 0.7 * chance(5);
        let mut put = |p: Vec2, size: Vec3, down: f32, kind: f32| {
            let place = Transform::from_xyz(p.x, hill(p) - down, p.y).with_rotation(Quat::from_rotation_y(chance(4) * 6.28 + down)).with_scale(size);
            spawn_thing(cmd, &kinds[(kind * 3.0) as usize % 3], place, 1.0);
            n += 1;
        };
        put(p, Vec3::new(1.15, 0.85 + 0.35 * chance(7), 1.15) * size, 1.6 * size, chance(6));
        for b in 0..2 { if chance(8 + b) < 0.7 {
            let turn = chance(10 + b) * 6.28;
            let size = 0.28 + 0.22 * chance(12 + b);
            put(p + Vec2::new(turn.cos(), turn.sin()) * (3.0 + 5.0 * chance(14 + b)), Vec3::new(1.5, 1.0, 1.5) * size, 5.5 * size, chance(16 + b));
        } }
    }
    println!("{n} trees");
}
fn slope(p: Vec2) -> Vec3 {
    let e = 0.1;
    Vec3::new(hill(p - Vec2::X * e) - hill(p + Vec2::X * e), 2.0 * e, hill(p - Vec2::Y * e) - hill(p + Vec2::Y * e)).normalize()
}
fn thick(p: Vec2) -> f32 {
    // Clumps on bare ground, so many that the mean is about this.
    if let Some(mean) = word("clumps").and_then(|v| v.parse::<f32>().ok()) {
        use bevy_artifactgen::artifactgen::{glam::Vec3 as V, util::noise};
        let n = 0.5 + 0.5 * (noise(V::new(p.x * 1.1, p.y * 1.1, 0.5), 77) + 0.6 * noise(V::new(p.x * 3.1, p.y * 3.1, 4.5), 78)) / 0.55;
        return ((n - (1.0 - mean)) / 0.35 + 0.5).clamp(0.0, 1.0);
    }
    if !asked("mask") { return 1.0 }
    let path = ((p.x - 1.2 - 1.5 * (p.y * 0.12).sin()).abs() - 0.45) / 0.5;
    let spot = ((p - Vec2::new(-4.0, -9.0)).length() - 1.6) / 1.2;
    path.min(spot).clamp(0.0, 1.0)
}
#[derive(Resource)]
struct Plan { out: String, shots: Vec<(String, Transform, String)>, at: usize, frame: usize, target: Handle<Image>, last: Instant, took: Vec<f32>, set: usize }
/// Microseconds the last frame waited for the card.
static WAITED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Which frame the walk is at.
static STEP: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
#[derive(Component)]
struct Sun;
/// Triangles of each mesh. Once it is on the card, nobody can count them any more.
#[derive(Resource)]
struct Corners(std::collections::HashMap<AssetId<Mesh>, usize>);

fn main() {
    let mut app = App::new();
    app.add_plugins((DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }).disable::<bevy::winit::WinitPlugin>(), ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO), CoverPlugin, MeadowPlugin))
        .insert_resource(Wind { strength: if let Some(w) = word("wind") { w.parse().unwrap() } else if asked("time") || moves() { 0.5 } else { 0.0 }, ..default() })
        .insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f32(1.0 / 30.0)))
        .add_systems(Startup, setup)
        .add_systems(Update, if asked("time") && word("walk").is_some() { stroll.into_configs() } else if asked("time") { clock.into_configs() } else { shoot.into_configs() });
    // Without a window nothing else waits for the card, and frames pile up.
    app.sub_app_mut(RenderApp).add_systems(Render, (|gpu: Res<RenderDevice>| {
        let start = Instant::now();
        gpu.poll(PollType::wait_indefinitely()).expect("the graphics card stopped answering");
        WAITED.store(start.elapsed().as_micros() as u32, std::sync::atomic::Ordering::Relaxed);
    }).in_set(RenderSystems::Cleanup));
    if let Some(mb) = word("room").and_then(|w| w.parse().ok()) { app.insert_resource(FlowerRoom(mb)); }
    if asked("again") {
        app.sub_app_mut(RenderApp).add_systems(Render, (|a: Res<bevy::render::mesh::allocator::MeshAllocator>, p: Res<bevy::render::render_resource::PipelineCache>, mut was: Local<(u64, usize, usize)>| {
            let now = (a.slabs_size(), a.slab_count(), p.pipelines().count());
            if now != *was { println!("card: walk frame {}, meshes {:.1} MB in {} buffers, {} shaders, {} meshes moved, last wait {:.1} ms", STEP.load(std::sync::atomic::Ordering::Relaxed) as i32 - 150, now.0 as f64 / 1048576.0, now.1, now.2, a.meshes_displaced_by_slab_growth().count(), WAITED.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1e3); *was = now; }
        }).in_set(RenderSystems::Cleanup));
    }
    app.run();
}
fn view(see: &str, z: f32) -> Transform {
    let eye = Vec3::new(0.3, hill(Vec2::new(0.3, z)) + 1.5, z);
    let far = match see { "near" => 2.5, "down" => 0.6, n => n.parse::<f32>().unwrap_or(10.0) };
    Transform::from_translation(eye).looking_at(Vec3::new(0.3, hill(Vec2::new(0.3, z - far)), z - far), Vec3::Y)
}
#[allow(clippy::too_many_arguments)]
fn setup(mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut blades: ResMut<Assets<BladeMaterial>>, mut turfs: ResMut<Assets<TurfMaterial>>, mut plain: ResMut<Assets<StandardMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>) {
    if !level() { trees(&mut cmd, &mut meshes, &mut leaf, &mut far, &mut images) }
    let layers = layers();
    let t = Instant::now();
    let covers: Vec<Arc<CoverAsset>> = layers.iter().map(|l| Arc::new(generate_cover(&l.plant))).collect();
    let soil: Ground = generate_ground(&GroundParams { texture_size: 1024, ..default() });
    println!("plants and soil: {:.1} s", t.elapsed().as_secs_f32());
    let num = |k: &str, d: f32| word(k).and_then(|v| v.parse().ok()).unwrap_or(d);
    let p = MeadowParams { per_100m2: num("budget", MeadowParams::default().per_100m2), near: num("near", 1.1), fade: (num("fade", 400.0) * 0.53, num("fade", 400.0)), uneven: num("uneven", MeadowParams::default().uneven), ..default() };
    let m = Arc::new(meadow(&p, &layers, &covers, &soil));
    println!("meadow: {:.0} ms, {:?}, {:?}", m.ms, m.laws, m.far);
    for (i, t) in m.tiles.iter().enumerate() { println!("tile {i}: {} plants, levels {:?}", t.plants.len(), t.levels.iter().map(|(d, b)| (*d, b.tris())).collect::<Vec<_>>()) }
    if !m.tiles[0].flowers.is_empty() { println!("flowers of tile 0: {:?}, ground covered {:?}", m.tiles[0].flowers.iter().map(|(d, b)| (*d, b.tris())).collect::<Vec<_>>(), m.bloom) }
    if m.bloom != [0.0; 2] {
        // As the plugin lays them round an eye at the start: all, and those a camera that looks along -z may see.
        let mut sum = [0; 2];
        for x in -12..12 { for z in -12..12 {
            let (n, at) = (4, (Vec2::new(x as f32, z as f32) + 0.5) * 8.0);
            let d = (at.abs() - 4.0).max(Vec2::ZERO).extend(EYE).length();
            if d >= HEADS[2] { continue }
            let tris = m.flowers(x * n, z * n, n, d, |_| 1.0).tris();
            sum[0] += tris;
            if at.y < 0.0 && at.x.abs() < -at.y * 0.86 + 4.0 { sum[1] += tris }
        } }
        println!("triangles of flowers, all and in front: {sum:?}");
    }
    println!("meshes {:.1} MB, texture {:.1} MB", m.tiles.iter().flat_map(|t| &t.levels).map(|l| blades_bytes(&l.1)).sum::<usize>() as f32 / 1e6, [&m.tex.albedo, &m.tex.orm].iter().map(|t| t.bytes()).sum::<usize>() as f32 / 1e6);
    let density = Density::new(Vec2::splat(-60.0), Vec2::splat(120.0), (480, 480), thick);
    let truth = asked("truth");
    // The truth: whole tiles of real plants, each tile of the meadow a mesh that all its places share. Only where the camera looks.
    // Where the meadow is thin, each plant that stands is an entity with the plant's own mesh, so nothing is copied.
    let mut places: Vec<(IVec2, f32, bool)> = vec![];
    if truth {
        let half = num("half", 13.0) as i32;
        let walked = word("walk").and_then(|w| w.split_once(':').and_then(|w| w.0.parse::<f32>().ok())).unwrap_or(0.0);
        for x in -half..half { for z in -2 * half + 2..2 {
            let c = Vec2::new(x as f32 + 0.5, z as f32 + 0.5) * TILE;
            if c.x.abs() > (-c.y).max(0.0) * 0.87 + 4.0 { continue }
            let far = Vec2::new(c.x, c.y - c.y.clamp(-walked, 0.0)).length();
            let thin = (asked("mask") || word("clumps").is_some()) && (0..81).any(|k| thick(c + Vec2::new((k % 9) as f32 / 4.0 - 1.0, (k / 9) as f32 / 4.0 - 1.0)) < 1.0);
            places.push((IVec2::new(x, z), far, thin));
        } }
    }
    let stands = |at: IVec2, n: usize| {
        let (tile, turns) = m.at(at.x, at.y);
        let spin = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
        let p = (at.as_vec2() + 0.5) * TILE + (spin * m.tiles[tile].plants[n].pos).xz();
        m.laws.grown(0.0, thick(p) * m.drift(m.tiles[tile].plants[n].layer, p), m.tiles[tile].rank(n)) >= 0.5
    };
    let lighter = |far: f32| if far < 4.0 { 1 } else if far < 7.0 { 2 } else { 3 };
    // Add it all up before the first copy is made. A corner of a plant takes 56 bytes and its triangle 12, blades say it themselves. Pieces of
    // joined tiles and squares of flowers are not in here.
    let bytes = |g: &MeshData| (g.pos.len() * 56 + g.idx.len() * 4) as f64;
    let plant = |p: &artifactgen::cover::ecology::Plant, l: usize| { let v = &covers[p.layer].variants; bytes(&v[p.variant % v.len()][l]) };
    let shared: f64 = if places.iter().any(|p| !p.2) { m.tiles.iter().flat_map(|t| &t.plants).map(|p| (1..4).map(|l| plant(p, l)).sum::<f64>()).sum() } else { 0.0 };
    // An entity takes about 4 KB in all of Bevy's lists.
    let alone: usize = places.iter().filter(|p| p.2).map(|(at, ..)| (0..m.tiles[m.at(at.x, at.y).0].plants.len()).filter(|n| stands(*at, *n)).count()).sum();
    let own = alone as f64 * 4096.0;
    let kinds: f64 = covers.iter().map(|c| c.variants.iter().flatten().chain(&c.shadows).map(bytes).sum::<f64>() + [&c.tex.albedo, &c.tex.normal, &c.tex.orm].iter().map(|t| t.bytes() as f64).sum::<f64>()).sum();
    let blade: f64 = m.tiles.iter().flat_map(|t| &t.levels).map(|l| blades_bytes(&l.1) as f64).sum::<f64>() + [&m.tex.albedo, &m.tex.orm].into_iter().chain(m.above.iter().flat_map(|t| [&t.albedo, &t.normal])).map(|t| t.bytes() as f64).sum::<f64>();
    // As it starts, a mesh lives three times: as it is made, on its way, and on the card.
    let gb = |b: f64| b / 1e9;
    let (card, worst) = (shared + own + kinds + blade, 3.0 * (shared + own + kinds + blade));
    println!("memory: {:.2} GB on the card (plants {:.2}, blades {:.2}, {} places share {:.2}, {} plants alone {:.2}), {:.2} GB at the worst moment", gb(card), gb(kinds), gb(blade), places.iter().filter(|p| !p.2).count(), gb(shared), alone, gb(own), gb(worst));
    let most = num("most", 4.0).min(4.0) as f64;
    if gb(worst) > most { eprintln!("that is above {most} GB: nothing drawn. Try a smaller half="); std::process::exit(3) }
    if asked("plan") { std::process::exit(0) }
    let h = upload_meadow(&m, &density, &mut meshes, &mut blades, &mut images);
    cmd.insert_resource(Corners(meshes.iter().filter_map(|(id, g)| Some((id, g.indices()?.len() / 3))).collect()));
    // To try: how soft, how closed, how wavy.
    for (_, b) in blades.iter_mut() { let g = &mut b.extension.laws.ground; (g.y, g.z, g.w) = (num("soft", g.y), num("low", g.z), num("waves", g.w)); }
    let up: Vec<_> = covers.iter().map(|c| upload_cover(c, &mut meshes, &mut leaf, &mut images)).collect();
    if truth {
        let real: Vec<Vec<(f32, f32, usize, Handle<Mesh>)>> = if places.iter().all(|p| p.2) { vec![] } else { m.tiles.iter().map(|t| [(0.0, 4.0, 1), (4.0, 7.0, 2), (7.0, 400.0, 3)].into_iter().flat_map(|(a, b, l)| {
            let mut all = vec![MeshData::default(); covers.len()];
            for p in &t.plants { let v = &covers[p.layer].variants; all[p.layer].append(&v[p.variant % v.len()][l], |v| p.rot * (v * p.scale) + p.pos, |v| p.rot * v) }
            all.into_iter().enumerate().filter(|a| a.1.tris() > 0).map(|(k, g)| (a, b, k, meshes.add(to_mesh(&g, true)))).collect::<Vec<_>>()
        }).collect()).collect() };
        for (at, far, thin) in &places {
            let c = (at.as_vec2() + 0.5) * TILE;
            let (tile, turns) = m.at(at.x, at.y);
            if *thin {
                let spin = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
                for (_, p) in m.tiles[tile].plants.iter().enumerate().filter(|p| stands(*at, p.0)) {
                    let q = spin * p.pos + Vec3::new(c.x, 0.0, c.y);
                    let v = &up[p.layer].variants;
                    cmd.spawn((Mesh3d(v[p.variant % v.len()][lighter(*far)].clone()), MeshMaterial3d(up[p.layer].material.clone()), Transform { translation: q + Vec3::Y * hill(q.xz()), rotation: spin * p.rot, scale: Vec3::splat(1.0) * p.scale }));
                }
                continue;
            }
            let (o, i) = on_slope(Vec3::new(c.x, hill(c), c.y), slope(c), turns);
            cmd.spawn((o, Visibility::default())).with_children(|k| for (a, b, l, g) in &real[tile] {
                k.spawn((Mesh3d(g.clone()), MeshMaterial3d(up[*l].material.clone()), i, bevy::camera::visibility::VisibilityRange::abrupt(*a, *b)));
            });
        }
    }
    let mut in_view = [0f32; 2];
    for x in -40..40i32 { for z in -40..40i32 {
        let c = Vec2::new(x as f32 + 0.5, z as f32 + 0.5) * TILE;
        let d = (c.length_squared() + 2.25).sqrt();
        if d > p.fade.1 + 1.4 { continue }
        let n = m.tiles[m.at(x, z).0].levels.iter().rev().find(|l| l.0 <= apart(Vec3::Y * EYE, Vec3::new(c.x, 0.0, c.y), 0.0)).unwrap().1.tris() as f32;
        // How much of the tile lies within 5.64 m, a circle of 100 square metres.
        let part = (0..64).filter(|i| (c + (Vec2::new((i % 8) as f32, (i / 8) as f32) / 8.0 + 0.0625 - 0.5) * TILE).length() < 5.64).count() as f32 / 64.0;
        in_view[0] += n * part;
        if z < 0 && c.x.abs() < -c.y * 0.86 + 1.5 { in_view[1] += n }
    } }
    println!("blade triangles: {:.0} on 100 m2 round the eye, {:.0} in view", in_view[0], in_view[1]);
    let mixed = asked("mask") || word("clumps").is_some() || word("ground").as_deref() == Some("mixed");
    let g = hills(800, !asked("plain") && !asked("average") && !mixed);
    let soil = to_material(&soil.tex, &mut images, true);
    let c = m.far.color;
    let average = StandardMaterial { base_color: Color::linear_rgb(c.x, c.y, c.z), perceptual_roughness: 1.0, reflectance: 0.0, ..default() };
    let mut field = cmd.spawn((Mesh3d(meshes.add(to_mesh(&g, false))), NotShadowCaster, bevy::light::TransmittedShadowReceiver));
    match (asked("plain"), asked("average")) {
        (true, _) => field.insert(MeshMaterial3d(plain.add(soil))),
        (_, true) => field.insert(MeshMaterial3d(plain.add(average))),
        // Paths and bare spots need the material that mixes. All else is an ordinary one.
        _ if mixed => field.insert(MeshMaterial3d(turfs.add(h.turf(soil)))),
        _ => field.insert(MeshMaterial3d(plain.add(plain_ground(&m, 0, &mut images)))),
    };
    let plain_only = word("blades").as_deref() == Some("plain");
    if plain_only {
        // Up to the eye, as with `bare`. A mesh for every step of a sixth in distance.
        let laws = Laws { near: 0.01, ..m.laws };
        let mat = plain.add(plain_blades(&m, &mut images));
        let mut made: std::collections::HashMap<(usize, i32), Handle<Mesh>> = default();
        let reach = (m.laws.fade.1 / TILE) as i32 + 1;
        for x in -reach..=reach { for z in -reach..=reach {
            let c = (Vec2::new(x as f32, z as f32) + 0.5) * TILE;
            let k = (c.extend(EYE).length().max(1.0).ln() * 6.0).round() as i32;
            let d = (k as f32 / 6.0).exp();
            if d >= m.laws.fade.1 { continue }
            let (tile, turns) = m.at(x, z);
            let mesh = made.entry((tile, k)).or_insert_with(|| meshes.add(to_mesh(&m.tiles[tile].levels[0].1.open(&laws, d, 1.0), false))).clone();
            cmd.spawn((Mesh3d(mesh), MeshMaterial3d(mat.clone()), Transform::from_xyz(c.x, 0.0, c.y).with_rotation(Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2))));
        } }
        println!("plain blades: {} meshes", made.len());
    }
    if !truth && !plain_only { cmd.insert_resource(MeadowField { meadow: m, handles: h, covers: if asked("bare") { vec![] } else { up }, density, ground: Box::new(hill) }) }

    let mut picture = Image::new_target_texture(1920, 1080, TextureFormat::Rgba8UnormSrgb, None);
    picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let target = images.add(picture);
    let edges = word("edges").unwrap_or("four".into());
    let cam = cmd.spawn((Camera3d::default(), Walker, ShadowLodOrigin, (Hdr, if edges == "four" { Msaa::Sample4 } else { Msaa::Off }, DepthPrepass, Tonemapping::AcesFitted, CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING)), RenderTarget::Image(target.clone().into()), Projection::from(PerspectiveProjection { fov: 0.9, near: 0.05, ..default() }), view("10", 0.0))).id();
    match edges.as_str() {
        "taa" => { cmd.entity(cam).insert(bevy::anti_alias::taa::TemporalAntiAliasing::default()); }
        "smaa" => { cmd.entity(cam).insert(bevy::anti_alias::smaa::Smaa { preset: bevy::anti_alias::smaa::SmaaPreset::Ultra }); }
        "fxaa" => { cmd.entity(cam).insert(bevy::anti_alias::fxaa::Fxaa::default()); }
        "four" | "none" => {}
        e => panic!("edges={e}: taa, four, smaa, fxaa or none"),
    }
    cmd.spawn((Sun, DirectionalLight { shadow_maps_enabled: true, ..default() }, CascadeShadowConfigBuilder { num_cascades: num("cascades", 2.0) as usize, maximum_distance: num("shadow", if truth { 60.0 } else { 15.0 }), first_cascade_far_bound: 5.0, ..default() }.build(), Transform::default()));
    let mut shots = vec![];
    for l in word("light").unwrap_or("day".into()).split(',') {
        for s in word("see").unwrap_or("30".into()).split(',') {
            let name = format!("{l}_{s}");
            if let Some(w) = word("walk") {
                let (m, n) = w.split_once(':').unwrap();
                let (m, n) = (m.parse::<f32>().unwrap(), n.parse::<usize>().unwrap());
                let (k, of) = word("part").and_then(|p| p.split_once('/').map(|p| (p.0.parse::<usize>().unwrap(), p.1.parse::<usize>().unwrap()))).unwrap_or((1, 1));
                for i in n * (k - 1) / of..n * k / of { shots.push((format!("{name}_{i:03}"), view(s, -m * i as f32 / n as f32), l.to_string())) }
            } else {
                for i in 0..num("stand", 1.0) as usize { shots.push((format!("{name}_{i:03}"), view(s, 0.0), l.to_string())) }
            }
        }
    }
    let out = std::env::args().nth(1).unwrap_or("out".into());
    std::fs::create_dir_all(&out).unwrap();
    cmd.insert_resource(Plan { out, shots, at: 0, frame: 0, target, last: Instant::now(), took: vec![], set: 0 });
}
fn light(l: &str, cmd: &mut Commands, cam: Entity, sun: &mut (Mut<DirectionalLight>, Mut<Transform>), images: &mut Assets<Image>) {
    // The camera looks along -z. Turn 0 has the sun behind it.
    let (height, turn, cloud, ev) = match l { "low" => (12.0, 60.0, 0.2, 13.0), "against" => (18.0, 172.0, 0.2, 13.2), "turned" => (45.0, 230.0, 0.2, 14.2), "grey" => (45.0, 40.0, 1.0, 12.2), _ => (45.0, 50.0, 0.2, 14.2) };
    let s = sky::Sky { sun_height: height, sun_turn: turn, cloud, horizon: if level() { 0.6 } else { 0.0 }, ..default() };
    let (c, lux) = s.sun();
    (sun.0.color, sun.0.illuminance) = (c, lux);
    *sun.1 = Transform::default().looking_to(-s.sun_dir(), Vec3::Y);
    let map = images.add(s.cubemap(256));
    cmd.entity(cam).remove::<EnvironmentMapLight>().insert((Exposure { ev100: ev }, Skybox { image: Some(if level() { map.clone() } else { images.add(s.cubemap(1024)) }), brightness: 1000.0, ..default() }, GeneratedEnvironmentMapLight { environment_map: map, intensity: 1000.0, ..default() }));
}
#[allow(clippy::type_complexity)]
fn shoot(mut cmd: Commands, mut p: ResMut<Plan>, cam: Single<(Entity, &mut Transform), (With<Walker>, Without<Sun>)>, sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>, mut images: ResMut<Assets<Image>>, mut exit: MessageWriter<AppExit>, mut lit: Local<String>, mut late: Local<u32>) {
    let (e, mut t) = cam.into_inner();
    if p.at == p.shots.len() {
        *late += 1;
        if *late > 20 { exit.write(AppExit::Success); }
        return;
    }
    let (name, at, l) = p.shots[p.at].clone();
    let fresh = *lit != l;
    if fresh { light(&l, &mut cmd, e, &mut sun.into_inner(), &mut images); *lit = l; p.frame = 0 }
    *t = at;
    p.frame += 1;
    // The first picture of a light waits for shaders and the sky.
    let wait = if p.frame < if asked("truth") { 12 } else { 30 } && (p.at == 0 || name.ends_with("_000")) { if asked("truth") { 12 } else { 30 } } else if moves() { 1 } else { 3 };
    if p.frame >= wait {
        let to = format!("{}/{name}.png", p.out);
        cmd.spawn(Screenshot::image(p.target.clone())).observe(save_to_disk(to));
        p.at += 1;
        p.frame = if p.shots.get(p.at).is_some_and(|s| s.0.ends_with("_000")) { if asked("truth") { 6 } else { 20 } } else { 100 - if moves() { 0 } else { 99 } };
    }
}
/// Times on a walk. For the slowest frames it says how many meshes were made and how many things came to stand in them.
fn stroll(mut cmd: Commands, mut p: ResMut<Plan>, cam: Single<(Entity, &mut Transform), (With<Walker>, Without<Sun>)>, sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>, mut images: ResMut<Assets<Image>>, mut made: MessageReader<AssetEvent<Mesh>>, stood: Query<(&GlobalTransform, Option<&bevy::camera::primitives::Aabb>), Added<Mesh3d>>, mut came: Local<Vec<String>>, mut all: Local<Vec<(f32, usize, usize, usize, f32)>>, mut exit: MessageWriter<AppExit>) {
    let (e, mut t) = cam.into_inner();
    let see = word("see").unwrap_or("30".into());
    if p.frame == 0 { light("day", &mut cmd, e, &mut sun.into_inner(), &mut images) }
    let now = Instant::now();
    let dt = (now - p.last).as_secs_f32() * 1e3;
    p.last = now;
    p.frame += 1;
    STEP.store(p.frame as u32, std::sync::atomic::Ordering::Relaxed);
    let new = made.read().filter(|m| matches!(m, AssetEvent::Added { .. })).count();
    let (m, n) = word("walk").and_then(|w| w.split_once(':').map(|w| (w.0.parse::<f32>().unwrap(), w.1.parse::<usize>().unwrap()))).unwrap();
    const SETTLE: usize = 150;
    let i = p.frame.saturating_sub(SETTLE);
    let passes = if asked("again") { 3 } else { 1 };
    // There, back, and there.
    let way = |i: usize| { let x = i as f32 / n as f32; if (1.0..2.0).contains(&x) { 2.0 - x } else if x >= 2.0 { x - 2.0 } else { x } };
    *t = view(&see, -m * way(i));
    came.push(if passes == 1 { String::new() } else { stood.iter().map(|(at, size)| format!("{:.0},{:.0}:{:.0}", at.translation().x, at.translation().z, size.map_or(0.0, |b| 2.0 * b.half_extents.x))).collect::<Vec<_>>().join(" ") });
    if i > 1 { all.push((dt, i, new, stood.iter().count(), WAITED.load(std::sync::atomic::Ordering::Relaxed) as f32 / 1e3)) }
    if i < n * passes { return }
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let at = |q: f32| all[((all.len() - 1) as f32 * q) as usize].0;
    println!("walk: {:.2} ms in the middle, 95 % below {:.2}, 99 % below {:.2}, slowest {:.2}", at(0.5), at(0.95), at(0.99), at(1.0));
    let kinds: [(&str, fn(usize, usize) -> bool); 4] = [("with nothing new", |m, s| m == 0 && s == 0), ("with new things", |m, s| m == 0 && s > 0), ("with 1 or 2 new meshes", |m, _| m == 1 || m == 2), ("with more new meshes", |m, _| m > 2)];
    for (what, is) in kinds {
        let of: Vec<_> = all.iter().filter(|a| is(a.2, a.3)).collect();
        let mean = |f: fn(&(f32, usize, usize, usize, f32)) -> f32| of.iter().map(|a| f(a)).sum::<f32>() / of.len().max(1) as f32;
        println!("walk: {} frames {what}: {:.2} ms, {:.2} of them waiting for the card", of.len(), mean(|a| a.0), mean(|a| a.4));
    }
    for (dt, i, new, stood, wait) in all.iter().rev().take(6 * passes) {
        println!("slow: {dt:.2} ms at frame {i}, {wait:.2} waiting for the card, {new} meshes made, {stood} things new");
        if passes > 1 {
            println!("  pass {}, {:.2} m", (i - 1) / n + 1, m * way(*i));
            for k in 0..3 { if let Some(c) = came.get(i + SETTLE - 1 - k).filter(|c| !c.is_empty()) { println!("  {k} frames before: {}", c.chars().take(400).collect::<String>()) } }
        }
    }
    exit.write(AppExit::Success);
}
/// Turn about, twice: the ground alone; blades narrowed to nothing, which costs all but pixels; blades.
#[allow(clippy::type_complexity)]
fn clock(mut cmd: Commands, mut p: ResMut<Plan>, cam: Single<(Entity, &mut Transform), (With<Walker>, Without<Sun>)>, sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>, mut images: ResMut<Assets<Image>>, mut blades: ResMut<Assets<BladeMaterial>>, mut field: Query<&mut Visibility, (With<MeshMaterial3d<BladeMaterial>>, Without<Sun>)>, stands: Query<(&Mesh3d, &GlobalTransform, Has<bevy::camera::visibility::RenderLayers>), With<MeshMaterial3d<BladeMaterial>>>, corners: Res<Corners>, mut exit: MessageWriter<AppExit>, mut all: Local<[Vec<f32>; 3]>) {
    const WHAT: [&str; 3] = ["ground", "blades without pixels", "blades"];
    let (e, mut t) = cam.into_inner();
    if p.frame == 0 && p.set == 0 { light("day", &mut cmd, e, &mut sun.into_inner(), &mut images); *t = view(&word("see").unwrap_or("30".into()), 0.0) }
    let now = Instant::now();
    let dt = (now - p.last).as_secs_f32() * 1e3;
    p.last = now;
    p.frame += 1;
    let what = p.set % 3;
    let fade = word("fade").and_then(|v| v.parse().ok()).unwrap_or(400.0);
    // The first tiles come a frame late, so ask each time.
    let show = if what > 0 { Visibility::Inherited } else { Visibility::Hidden };
    for mut v in &mut field { if *v != show { *v = show } }
    if p.frame == 1 {
        for (_, m) in blades.iter_mut() { m.extension.laws.b.y = if what == 1 { 0.01 } else { fade }; m.extension.laws.b.x = if what == 1 { 0.0 } else { fade * 0.53 } }
    }
    let settle = if p.set == 0 { 120 } else { 25 };
    if p.frame > settle { p.took.push(dt) }
    if p.frame < settle + 60 { return }
    p.took.sort_by(f32::total_cmp);
    all[what].push(p.took[p.took.len() / 2]);
    p.took.clear();
    p.frame = 0;
    p.set += 1;
    if p.set == 6 {
        // All blades that stand, by the distance of the middle of their piece, and those a camera that looks along -z may see.
        let mut sum = [[0usize; 2]; 5];
        let mut shade = 0;
        for (g, at, only) in &stands {
            let Some(n) = corners.0.get(&g.0.id()) else { continue };
            if only { shade += n; continue }
            let d = at.translation().xz() - t.translation.xz();
            let ring = [6.0, 12.0, 45.0, 100.0].iter().filter(|r| d.length() > **r).count();
            sum[ring][0] += n;
            if d.y < 0.0 && d.x.abs() < -d.y * 0.86 + 4.0 { sum[ring][1] += n }
        }
        println!("triangles to 6, 12, 45, 100 m and beyond, [all, in front]: {sum:?}, together {} and {}, for shadows {shade}", sum.iter().map(|s| s[0]).sum::<usize>(), sum.iter().map(|s| s[1]).sum::<usize>());
        for (w, a) in WHAT.iter().zip(all.iter()) { println!("{w}: {a:.2?} ms") }
        exit.write(AppExit::Success);
    }
}


fn hills(n: u32, meadow_tile: bool) -> MeshData {
    // The meadow picture stores green towards -Z. Soil and the
    // soil underneath mixed turf store it towards +Z.
    let sign = if meadow_tile { 1.0 } else { -1.0 };
    let mut g = MeshData::default();
    for j in 0..=n { for i in 0..=n {
        let p = Vec2::new(i as f32 / n as f32 - 0.5, j as f32 / n as f32 - 0.5) * 1600.0 + Vec2::new(0.3, 0.0);
        g.push(Vec3::new(p.x, hill(p), p.y), slope(p), p / 2.0, Vec4::new(1.0, 0.0, 0.0, sign), Vec2::ZERO);
    } }
    for j in 0..n { for i in 0..n { let a = j * (n + 1) + i; let b = a + n + 1; g.idx.extend([a, b, b + 1, a, b + 1, a + 1]) } }
    g
}

#[test]
fn hills_light_the_same_ramp_on_soil_and_plain_meadow() {
    for tile in [false, true] {
        let mesh = hills(4, tile);
        for (n, t) in mesh.nrm.iter().zip(&mesh.tan) {
            // A slope facing -Z has positive green on the meadow tile.
            let b = n.cross(t.truncate()) * t.w;
            let exposed = b * if tile { 0.4 } else { -0.4 };
            assert!(exposed.z < -0.25, "tile {tile}, bitangent {b}");
        }
    }
}
