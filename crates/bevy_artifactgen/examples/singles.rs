//! Single plants beside their blades, without a window: stills at 1920 x 1080 from 1.5 m, the plant left, its blades right.
//! `cargo run --release -p bevy_artifactgen --example singles -- <folder> [words]`
//!
//! - `far=3,5,10,20,40`  metres to the plants
//! - `kind=meadow,rough,dry,clover,plantain,dandelion,fern,litter`, `variant=0`
//! - `light=day,grey`
//! - `patch=meadow|forest`  10 x 10 m with a mix of them, first all real, then as a game draws them: real near by, blades beyond
//! - `seam`  no pictures. Real plants against blades alone, not the way from one to the other: draws each variant alone at `far` metres (2, 3, 4) from four sides, by day and overcast, a millimetre a pixel, and counts.
//!   The real plant has the level a game shows there: the finest to 3.1 m, the second to 7.6, then the lightest. `u=0.5` is the same for all, or a list
//!   `each` adds the worst of each variant. `level=1` takes this level of the real plant at every distance. Fails if a picture is missing
//! - `film`  frames of a walk through the change-over and back, drawn as in a game, then with real plants only: a meadow tuft, dry grass and
//!   a dandelion from 4 m to 2 m, and a fern through its own seam, four times as large
//! - `fine`  each kind alone, 4 times as large as on a screen, for averaging down: plant and blades side by side
//! - `plain`  light ground without soil, to see dark leaves
//! - `triangles=120`  for each plant
//! - `time`  no pictures: the meadow's mix on every 100 square metres to 27 m, as nothing, as real plants, and as a game draws them, in turn, in ms a frame. With shadows, and with both where one takes over. `shadow=40`  metres up to which plants with blades cast one
//! - `table`  only numbers: triangles for each level, and how well the outline and the colour match
use bevy::{app::ScheduleRunnerPlugin, camera::{CameraMainTextureUsages, Exposure, Hdr, RenderTarget}, core_pipeline::{Skybox, prepass::DepthPrepass, tonemapping::Tonemapping}, light::{CascadeShadowConfigBuilder, GeneratedEnvironmentMapLight, NotShadowCaster}, prelude::*, render::{Render, RenderApp, RenderSystems, renderer::RenderDevice, render_resource::{PollType, TextureFormat, TextureUsages}, view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk}}};
use bevy_artifactgen::artifactgen::{cover::{CoverAsset, CoverParams, GroundParams, Species, generate_cover, generate_ground, single::*}, util::{hash3, unit}};
use bevy_artifactgen::*;
use std::sync::Arc;

fn word(k: &str) -> Option<String> {
    std::env::args().find_map(|a| a.strip_prefix(&format!("{k}=")).map(String::from))
}
fn asked(k: &str) -> bool {
    std::env::args().any(|a| a == k)
}
/// Plants as a game grows them, and how many stand on 100 square metres of meadow and of forest.
fn plants() -> Vec<(&'static str, CoverParams, [f32; 2])> {
    let p = |species, seed| CoverParams { species, seed, texture_size: 1024, ..default() };
    vec![
        ("meadow", CoverParams { dryness: 0.35, flowers: 1.0, ..p(Species::Meadow, 3) }, [75.0, 0.0]),
        ("rough", CoverParams { dryness: 0.4, rust: 0.2, ..p(Species::RoughGrass, 5) }, [22.0, 26.0]),
        ("dry", p(Species::DryGrass, 6), [15.0, 0.0]),
        ("clover", CoverParams { flowers: 0.3, ..p(Species::Clover, 2) }, [13.0, 0.0]),
        ("plantain", p(Species::Plantain, 4), [5.0, 3.0]),
        ("dandelion", CoverParams { flowers: 0.4, ..p(Species::Dandelion, 7) }, [3.0, 0.0]),
        ("fern", CoverParams { variants: 4, density: 1.3, width: 1.3, vigor: 1.1, dryness: 0.7, damage: 0.7, ..p(Species::Fern, 8) }, [0.0, 1.5]),
        ("litter", p(Species::LeafLitter, 9), [0.0, 105.0]),
    ]
}
#[derive(Resource)]
struct Plan { out: String, shots: Vec<Shot>, at: usize, frame: usize, target: Handle<Image> }
#[derive(Clone)]
struct Shot { name: String, light: String, kind: usize, far: f32, blades: bool, variant: usize, side: usize, u: f32 }
/// Frames of a walk in one direction.
const FILM: usize = 50;
/// Pixels on a side for the seam, a millimetre each.
const LOOK: i32 = 960;
/// Of each shot of the seam: pixels of the plant, their colour, and which.
#[derive(Resource, Default)]
struct Counted(std::collections::BTreeMap<usize, (Vec<bool>, Vec3)>);
#[derive(Component)]
struct Sun;
#[derive(Component)]
struct Stood;
#[derive(Resource)]
struct Made { covers: Vec<CoverHandles<CoverMaterial>>, singles: SingleHandles }

fn main() {
    let all = plants();
    let covers: Vec<Arc<CoverAsset>> = all.iter().map(|p| Arc::new(generate_cover(&p.1))).collect();
    let triangles = word("triangles").and_then(|t| t.parse().ok()).unwrap_or(SingleParams::default().triangles);
    let s = singles(&SingleParams { triangles, ..default() }, &covers);
    let bytes: usize = s.kinds.iter().flatten().flat_map(|v| &v.levels).map(|l| blades_bytes(&l.1)).sum();
    let real: usize = covers.iter().map(|c| c.variants.iter().flatten().map(|m| m.pos.len() * 56 + m.idx.len() * 4).sum::<usize>() + [&c.tex.albedo, &c.tex.normal, &c.tex.orm].iter().map(|t| t.bytes()).sum::<usize>()).sum();
    println!("{:.0} ms for {} plants; blades {:.2} MB, their picture {:.1} MB; the real plants {:.0} MB", s.ms, s.kinds.iter().flatten().count(), bytes as f32 / 1e6, (s.tex.albedo.bytes() + s.tex.orm.bytes()) as f32 / 1e6, real as f32 / 1e6);
    for (k, p) in s.kinds.iter().zip(&all) {
        let tris = |d: f32| k.iter().map(|v| v.levels.iter().rev().find(|l| l.0 <= d).unwrap().1.tris() as f32).sum::<f32>() / k.len() as f32;
        let off = |v: &PlantBlades| ((v.seam.blades * v.tint - v.seam.plant).abs() / v.seam.plant).max_element();
        let raw = |v: &PlantBlades| ((v.seam.blades - v.seam.plant).abs() / v.seam.plant).y;
        let most = |f: &dyn Fn(&PlantBlades) -> f32| k.iter().map(f).fold(f32::MIN, f32::max);
        let mean = |f: &dyn Fn(&PlantBlades) -> f32| k.iter().map(f).sum::<f32>() / k.len() as f32;
        println!("{:9} from {:4.1} m, all to {:4.1} m, triangles at 2, 5, 10, 20, 40 m: {:3.0} {:3.0} {:3.0} {:3.0} {:3.0} | covers {:.2} (worst side {:.2}) | fills {:.2} (worst {:.2}) | green off {:.2} (worst {:.2}), after tint {:.2}", p.0, mean(&|v| v.laws.near), mean(&|v| v.laws.full), tris(2.0), tris(5.0), tris(10.0), tris(20.0), tris(40.0), mean(&|v| v.seam.area), k.iter().map(|v| v.seam.worst_area).max_by(|a, b| a.max(1.0 / a).total_cmp(&b.max(1.0 / b))).unwrap(), mean(&|v| v.seam.filled), -most(&|v| -v.seam.filled), mean(&raw), most(&raw), most(&off));
    }
    if asked("table") { return }
    let mut app = App::new();
    app
        .add_plugins((DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }).disable::<bevy::winit::WinitPlugin>(), ScheduleRunnerPlugin::run_loop(std::time::Duration::from_millis(1)), CoverPlugin, MeadowPlugin))
        .insert_resource(Wind { strength: 0.0, ..default() })
        .add_systems(Startup, move |mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut blades: ResMut<Assets<BladeMaterial>>, mut plain: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>| {
            let soil = generate_ground(&GroundParams { texture_size: 1024, ..default() });
            if !asked("seam") { cmd.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0).build().with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0, 0.0, 0.0, -1.0]; 4]))), MeshMaterial3d(plain.add(if asked("plain") { StandardMaterial { base_color: Color::srgb(0.75, 0.75, 0.72), perceptual_roughness: 1.0, ..default() } } else { StandardMaterial { uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(80.0)), ..to_material(&soil.tex, &mut images, true) } })))); }
            cmd.insert_resource(Made { covers: covers.iter().map(|c| upload_cover(c, &mut meshes, &mut leaf, &mut images)).collect(), singles: upload_singles(&s, &mut meshes, &mut blades, &mut images) });
            let (w, h) = if asked("seam") { (LOOK as u32, LOOK as u32) } else if asked("fine") { (2560, 1440) } else { (1920, 1080) };
            let mut picture = Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None);
            picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
            let target = images.add(picture);
            cmd.spawn((Camera3d::default(), Camera { clear_color: if asked("seam") { Color::linear_rgb(60.0, 0.0, 60.0).into() } else { default() }, ..default() }, (Hdr, Msaa::Off, DepthPrepass, if asked("seam") { Tonemapping::None } else { Tonemapping::AcesFitted }, CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING)), RenderTarget::Image(target.clone().into()), Projection::from(PerspectiveProjection { fov: 0.9, near: 0.05, ..default() })));
            cmd.spawn((Sun, DirectionalLight { shadow_maps_enabled: true, ..default() }, CascadeShadowConfigBuilder { maximum_distance: 60.0, first_cascade_far_bound: 5.0, ..default() }.build(), Transform::default()));
            let mut shots = vec![];
            let seam = asked("seam");
            for light in ["day", "grey"].into_iter().filter(|l| seam && word("light").is_none_or(|w| w.split(',').any(|w| w == *l))) {
                for (kind, p) in plants().iter().enumerate().filter(|p| word("kind").is_none_or(|k| k.split(',').any(|k| k == p.1.0))) { for variant in 0..covers[kind].variants.len() { for far in word("far").unwrap_or("2,3,4".into()).split(',').map(|f| f.parse::<f32>().unwrap()) { for side in 0..4 { for u in word("u").unwrap_or("0.5".into()).split(',').map(|u| u.parse::<f32>().unwrap()) { for blades in [false, true] {
                    shots.push(Shot { name: p.0.into(), light: light.into(), kind, far, blades, variant, side, u });
                } } } } } }
            }
            if asked("film") { for (kind, from, to) in [(0, 4.0, 2.0), (6, 20.0, 12.0)] { for blades in [true, false] { for i in 0..=FILM * 2 {
                let part = 1.0 - (i as f32 / FILM as f32 - 1.0).abs();
                shots.push(Shot { name: format!("film_{}_{}_{i:03}", plants()[kind].0, if blades { "game" } else { "real" }), light: "day".into(), kind, far: from + (to - from) * part, blades, variant: 0, side: 0, u: 0.5 });
            } } } }
            for light in word("light").unwrap_or("day".into()).split(',').filter(|_| !seam && !asked("film")) {
                if let Some(p) = word("patch") {
                    for blades in [false, true] { shots.push(Shot { name: format!("{p}_{light}_{}", if blades { "blades" } else { "plants" }), light: light.into(), kind: (p == "forest") as usize, far: 0.0, blades, variant: 0, side: 0, u: 0.5 }) }
                    continue;
                }
                for (kind, p) in plants().iter().enumerate().filter(|p| word("kind").is_none_or(|k| k.split(',').any(|k| k == p.1.0))) {
                    for f in word("far").unwrap_or("3,5,10,20,40".into()).split(',') { shots.push(Shot { name: format!("{}_{light}_{f}", p.0), light: light.into(), kind, far: f.parse().unwrap(), blades: false, variant: word("variant").and_then(|v| v.parse().ok()).unwrap_or(0), side: 0, u: 0.5 }) }
                }
            }
            let out = std::env::args().nth(1).unwrap_or("out".into());
            std::fs::create_dir_all(&out).unwrap();
            cmd.insert_resource(Plan { out, shots, at: 0, frame: 0, target });
        })
        .init_resource::<Counted>()
        .add_systems(Update, if asked("time") { clock.into_configs() } else { shoot.into_configs() });
    // Without a window nothing else waits for the card, and frames pile up.
    app.sub_app_mut(RenderApp).add_systems(Render, (|gpu: Res<RenderDevice>| { gpu.poll(PollType::wait_indefinitely()).expect("the graphics card stopped answering"); }).in_set(RenderSystems::Cleanup));
    app.run();
}
/// For each kind and distance: how much the blades cover against the plant, how much of its outline they fill (within a pixel), and how
/// bright they are against it. Mean, and the worst of all variants and sides.
fn report(p: &Plan, all: &Counted) -> bool {
    let mut whole = true;
    let mut rows = std::collections::BTreeMap::<(String, usize, u32), Vec<([f32; 4], String)>>::new();
    for i in (0..p.shots.len()).step_by(2) {
        let (Some(a), Some(b)) = (all.0.get(&i), all.0.get(&(i + 1))) else { println!("shot {i} is missing"); whole = false; continue };
        if a.0.iter().all(|x| !x) || a.0.iter().all(|x| *x) { println!("shot {i} shows no plant"); whole = false; continue }
        let count = |m: &[bool]| m.iter().filter(|x| **x).count() as f32;
        let near = |m: &[bool], k: usize| [0i32, -1, 1, -2, 2, -LOOK, LOOK, -2 * LOOK, 2 * LOOK, -LOOK - 1, -LOOK + 1, LOOK - 1, LOOK + 1].iter().any(|o| m.get((k as i32 + o) as usize).copied().unwrap_or(false));
        let (na, nb) = (count(&a.0), count(&b.0));
        let filled = (0..a.0.len()).filter(|k| a.0[*k] && near(&b.0, *k)).count() as f32 / na;
        let (ca, cb) = (a.1 / na, b.1 / nb.max(1.0));
        let light = |c: Vec3| c.dot(Vec3::new(0.21, 0.72, 0.07));
        let (ha, hb) = (ca / ca.element_sum(), cb / cb.element_sum());
        rows.entry((p.shots[i].light.clone(), p.shots[i].kind, p.shots[i].far as u32)).or_default().push(([nb / na, filled, light(cb) / light(ca), (ha - hb).abs().max_element()], format!("v{} side {} u {}", p.shots[i].variant, p.shots[i].side, p.shots[i].u)));
    }
    println!("light kind       m | covers mean worst | fills mean worst | brightness mean worst | hue off mean worst");
    for ((light, kind, far), v) in rows {
        let metres = far;
        let mean = |k: usize| v.iter().map(|r| r.0[k]).sum::<f32>() / v.len() as f32;
        let ratio = |k: usize| { let w = v.iter().max_by(|a, b| a.0[k].max(1.0 / a.0[k]).total_cmp(&b.0[k].max(1.0 / b.0[k]))).unwrap(); (w.0[k], w.1.clone(), v.iter().filter(|r| (r.0[k] - 1.0).abs() > 0.25).count() as f32 / v.len() as f32 * 100.0) };
        // What a whole variant covers, all its sides together.
        let whole = (0..6).filter_map(|n| { let w: Vec<f32> = v.iter().filter(|r| r.1.starts_with(&format!("v{n} "))).map(|r| r.0[0]).collect(); (!w.is_empty()).then(|| w.iter().sum::<f32>() / w.len() as f32) }).max_by(|a, b| a.max(1.0 / a).total_cmp(&b.max(1.0 / b))).unwrap();
        println!("{light:5} {:9} {far} | {:.2} {:.2} (variant {whole:.2}) | {:.2} {:.2} | {:.2} {:.2} ({}, {:.0} % of looks over 25 off) | {:.3} {:.3}", plants()[kind].0, mean(0), ratio(0).0, mean(1), v.iter().map(|r| r.0[1]).fold(1.0, f32::min), mean(2), ratio(2).0, ratio(2).1, ratio(2).2, mean(3), v.iter().map(|r| r.0[3]).fold(0.0, f32::max));
        if asked("each") { for n in 0..covers_of(&v) {
            let own: Vec<_> = v.iter().filter(|r| r.1.starts_with(&format!("v{n} "))).collect();
            let far = |k: usize| own.iter().max_by(|a, b| a.0[k].max(1.0 / a.0[k]).total_cmp(&b.0[k].max(1.0 / b.0[k]))).unwrap();
            println!("each {light} {} {metres} v{n} | covers {:.2} | fills {:.2} | bright {:.2} ({}) | hue {:.3}", plants()[kind].0, far(0).0[0], own.iter().map(|r| r.0[1]).fold(1.0, f32::min), far(2).0[2], far(2).1, own.iter().map(|r| r.0[3]).fold(0.0, f32::max));
        } }
    }
    whole
}
fn covers_of(v: &[([f32; 4], String)]) -> usize {
    v.iter().map(|r| r.1[1..].split(' ').next().unwrap().parse::<usize>().unwrap() + 1).max().unwrap_or(0)
}
/// Three ways in turn, each again and again, so that whatever else the machine does falls on all of them.
fn clock(mut cmd: Commands, made: Res<Made>, cam: Single<&mut Transform, With<Camera3d>>, old: Query<Entity, With<Stood>>, mut exit: MessageWriter<AppExit>, mut frame: Local<usize>, mut last: Local<Option<std::time::Instant>>, mut took: Local<[Vec<f32>; 3]>) {
    const TURN: usize = 60;
    let (way, step) = (*frame / TURN % 3, *frame % TURN);
    let now = std::time::Instant::now();
    if let Some(last) = *last && step > 15 { took[way].push((now - last).as_secs_f32() * 1000.0) }
    *last = Some(now);
    if step == 0 {
        old.iter().for_each(|e| cmd.entity(e).despawn());
        let eye = Vec3::new(0.0, 1.5, 0.0);
        *cam.into_inner() = Transform::from_translation(eye).looking_at(Vec3::new(0.0, 0.0, -8.0), Vec3::Y);
        const HALF: f32 = 27.0;
        if way > 0 { for (kind, p) in plants().iter().enumerate() { for i in 0..(p.2[0] * HALF * HALF * 4.0 / 100.0) as i32 {
            let r = |k: i32| unit(hash3(i, kind as i32, k, 78));
            let at = Vec3::new((r(0) * 2.0 - 1.0) * HALF, 0.0, (r(1) * 2.0 - 1.0) * HALF);
            if at.length() > HALF { continue }
            grow(&mut cmd, &made, kind, i as usize, Transform::from_translation(at).with_rotation(Quat::from_rotation_y(r(2) * 6.3)).with_scale(Vec3::splat(0.8 + 0.4 * r(3))), way == 2, r(4));
        } } }
    }
    *frame += 1;
    if *frame == TURN * 3 * 5 {
        let middle = |v: &Vec<f32>| { let mut v = v.clone(); v.sort_by(f32::total_cmp); (v[v.len() / 4], v[v.len() / 2]) };
        let (none, real, ours) = (middle(&took[0]), middle(&took[1]), middle(&took[2]));
        println!("ms a frame, quick quarter and middle: nothing {none:.2?}, real plants {real:.2?}, real and blades {ours:.2?}");
        exit.write(AppExit::Success);
    }
}
/// One plant among others: real at any distance, or real near by and blades beyond.
fn grow(cmd: &mut Commands, made: &Made, kind: usize, variant: usize, at: Transform, blades: bool, u: f32) {
    let c = &made.covers[kind];
    let e = if blades { let k = &made.singles.kinds[kind]; spawn_single(cmd, c, variant, &k[variant % k.len()], at, u, SingleView { shadow: word("shadow").map_or(SingleView::default().shadow, |s| s.parse().unwrap()), ..default() }) } else { spawn_cover(cmd, c, variant, at, 1.0) };
    cmd.entity(e).insert(Stood);
}
/// One plant alone, all real or all blades whatever the distance, to compare the two.
fn stand(cmd: &mut Commands, made: &Made, kind: usize, variant: usize, at: Transform, eye: Vec3, blades: bool, u: f32) {
    let d = at.translation.distance(eye);
    if blades {
        let k = &made.singles.kinds[kind];
        let b = &k[variant % k.len()];
        cmd.spawn((Stood, Mesh3d(b.levels[level_at(b.levels.iter().map(|l| l.0), d, at.scale.x)].1.clone()), MeshMaterial3d(b.material.clone()), at, b.tag(u), NotShadowCaster));
    } else {
        let c = &made.covers[kind];
        let v = variant % c.variants.len();
        let level = word("level").and_then(|l| l.parse().ok());
        cmd.spawn((Stood, Mesh3d(c.variants[v][if let Some(l) = level { l } else if d < 3.1 { 0 } else if d < 7.6 { 1 } else { 3 }].clone()), MeshMaterial3d(c.material.clone()), at));
    }
}
#[allow(clippy::type_complexity, clippy::too_many_arguments)]
fn shoot(mut cmd: Commands, mut p: ResMut<Plan>, made: Res<Made>, cam: Single<(Entity, &mut Transform, &mut Projection), (With<Camera3d>, Without<Sun>)>, sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>, old: Query<Entity, With<Stood>>, counted: Res<Counted>, mut blades: ResMut<Assets<BladeMaterial>>, mut images: ResMut<Assets<Image>>, mut exit: MessageWriter<AppExit>, mut lit: Local<String>) {
    let (e, mut t, mut lens) = cam.into_inner();
    p.frame += 1;
    if p.at == p.shots.len() { if p.frame == 200 { exit.write(if !asked("seam") || report(&p, &counted) { AppExit::Success } else { AppExit::error() }); } return }
    let s = p.shots[p.at].clone();
    if p.frame == 1 {
        // A walk goes past plants that stay.
        let stay = asked("film") && p.at > 0 && (p.shots[p.at - 1].kind, p.shots[p.at - 1].blades) == (s.kind, s.blades);
        if !stay { old.iter().for_each(|e| cmd.entity(e).despawn()) }
        // To compare: blades up to the eye, so that the pictures show them and not how they grow. A patch is drawn as in a game.
        if s.far > 0.0 && !asked("film") { for (_, m) in blades.iter_mut() { m.extension.laws.a.x = -m.extension.laws.a.x.abs() } }
        let variant = s.variant;
        if let Projection::Perspective(l) = &mut *lens {
            if asked("seam") { l.fov = 2.0 * (LOOK as f32 * 0.0005 / s.far).atan() }
            // Four pixels for each of a screen 1080 high.
            if asked("film") && s.kind == 6 { l.fov = 2.0 * (0.45f32.tan() / 4.0).atan() }
            if asked("fine") { l.fov = 2.0 * (0.45f32.tan() * 1440.0 / 4.0 / 1080.0).atan() }
        }
        if asked("seam") {
            // Alone before one colour that no plant has.
            let a = s.side as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
            let eye = Vec3::new(0.0, 1.5, (s.far * s.far - 1.69f32).max(0.5).sqrt());
            *t = Transform::from_translation(eye).looking_at(Vec3::Y * 0.2, Vec3::Y);
            stand(&mut cmd, &made, s.kind, variant, Transform::from_rotation(Quat::from_rotation_y(a)), eye, s.blades, s.u);
        } else if asked("film") {
            let eye = Vec3::new(0.0, 1.5, (s.far * s.far - 2.25).sqrt());
            *t = Transform::from_translation(eye).looking_at(Vec3::Y * 0.15, Vec3::Y);
            let row: &[(usize, f32)] = if s.kind == 0 { &[(0, -0.55), (2, 0.0), (5, 0.5)] } else { &[(6, 0.0)] };
            if !stay { for (kind, x) in row { grow(&mut cmd, &made, *kind, variant, Transform::from_xyz(*x, 0.0, 0.0), s.blades, s.u) } }
        } else if s.far > 0.0 {
            let eye = Vec3::new(0.0, 1.5, (s.far * s.far - 1.69f32).max(0.5).sqrt());
            *t = Transform::from_translation(eye).looking_at(Vec3::Y * 0.12, Vec3::Y);
            let apart = if asked("fine") { 0.33 } else { 0.4 };
            for (x, b) in [(-apart, false), (apart, true)] { stand(&mut cmd, &made, s.kind, variant, Transform::from_xyz(x, 0.0, 0.0), eye, b, 0.5) }
        } else {
            let eye = Vec3::new(0.0, 1.5, 7.5);
            *t = Transform::from_translation(eye).looking_at(Vec3::new(0.0, 0.0, 1.0), Vec3::Y);
            for (kind, p) in plants().iter().enumerate() { for i in 0..p.2[s.kind].round() as i32 {
                let r = |k: i32| unit(hash3(i, kind as i32, k, 77));
                let at = Transform::from_xyz(r(0) * 10.0 - 5.0, 0.0, r(1) * 10.0 - 5.0).with_rotation(Quat::from_rotation_y(r(2) * 6.3)).with_scale(Vec3::splat(0.8 + 0.4 * r(3)));
                grow(&mut cmd, &made, kind, i as usize, at, s.blades, r(4));
            } }
        }
        if *lit != s.light {
            let sky = if s.light == "grey" { sky::Sky { sun_height: 45.0, sun_turn: 40.0, cloud: 1.0, ..default() } } else { sky::Sky { sun_height: 45.0, sun_turn: 50.0, cloud: 0.2, ..default() } };
            let (c, lux) = sky.sun();
            let (mut l, mut to) = sun.into_inner();
            (l.color, l.illuminance) = (c, lux);
            *to = Transform::default().looking_to(-sky.sun_dir(), Vec3::Y);
            let map = images.add(sky.cubemap(256));
            cmd.entity(e).remove::<EnvironmentMapLight>().insert((Exposure { ev100: if s.light == "grey" { 10.4 } else { 14.2 } }, GeneratedEnvironmentMapLight { environment_map: map, intensity: 1000.0, ..default() }));
            if !asked("seam") { cmd.entity(e).insert(Skybox { image: Some(images.add(sky.cubemap(256))), brightness: 1000.0, ..default() }); }
            *lit = s.light.clone();
        }
    }
    // A new light waits for shaders and the sky.
    let wait = if p.at == 0 || p.shots[p.at - 1].light != s.light { 40 } else if asked("film") { 4 } else { 6 };
    if p.frame == wait {
        if asked("seam") {
            let n = p.at;
            cmd.spawn(Screenshot::image(p.target.clone())).observe(move |shot: On<ScreenshotCaptured>, mut all: ResMut<Counted>| {
                let rgb = shot.image.clone().try_into_dynamic().unwrap().to_rgb8();
                let empty = rgb.get_pixel(0, 0).0;
                let mut sum = Vec3::ZERO;
                let mask: Vec<bool> = rgb.pixels().map(|p| { let c = p.0; let plant = (0..3).any(|k| c[k].abs_diff(empty[k]) > 6); if plant { sum += Color::srgb_u8(c[0], c[1], c[2]).to_linear().to_vec3() } plant }).collect();
                all.0.insert(n, (mask, sum));
            });
        } else { cmd.spawn(Screenshot::image(p.target.clone())).observe(save_to_disk(format!("{}/{}.png", p.out, s.name))); }
        p.at += 1;
        p.frame = 0;
    }
}
