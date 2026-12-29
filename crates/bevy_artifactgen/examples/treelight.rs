//! Our trees and ferns in Bevy's light: near, middle and far, under several skies.
//! cargo run --release -p bevy_artifactgen --example treelight -- OUT TAG LIGHTS VIEWS [words]
//! Lights: noon, low, cloud, colour (orange from one side, blue from the other, no sun), suns (two of them), or a SKY.hdr.
//! Views: fern, near, canopy, middle, thirty (one oak 30 m away, sun from the side), far, floor and leaves (shadows on the ground), row, walk0 to walk9 (68 to 50 m from a tree),
//! leafin0 and leafout0 (a leaf from a metre away, the low sun behind it or behind you, the number is centimetres to the side).
//! Words: `noao` without the engine's occlusion. `seed=5` grows other trees, `pine`, `beech` or `birch` puts one where the near oak and the one 30 m away stand, with `all` in place of every oak.
//! `time` takes no picture and prints milliseconds a frame, each frame waited for.
//! `big` draws at double size and without FXAA: shrink the picture by half for smooth edges.
//! `hd` draws 1920 by 1080, `lens=0.785` takes a game's usual lens (the angle from top to bottom) for every view.
//! `dull` takes the gloss off leaves, near and far. `faces` gives every leaf the direction of its own face, not the soft one of the crown.
//! `ground` lights the lower half of the sky map like the ground of this scene: by its real suns and sky. The painted one gets about a
//! third of the noon sun.
//! `soft` lights far trees by the soft direction of the crown alone, as without `Turning::every_way`.
//! `sunonly` takes the sky's light away and leaves the sun.
//! `nofloor` takes the light from the lower half of the sky map away.
//! `quality=100` keeps the finest mesh and its own shadows at every distance.
//! `pair=12` shows level 1 of every tree at any distance, and level 2 casts its shadow. No far card then.
//! `lawn` puts grass where the ferns stand.
//! `rough=1.5` makes leaves that much rougher.
//! `map=4096` sets the size of the sun's shadow maps, `bias=0.5` how many of their texels Bevy looks away from the leaf (1.8 otherwise).
//! `reach=300` lets the sun's shadow maps end at 300 m, not 60. `bare` takes the sky value out of every mesh and far picture.
//! Pictures go through Bevy's own tone curve, with `agx` through AgX, which makes the shade in a crown nearly black.
//! `raw` writes linear light as 32-bit floats. `truth` does too, and replaces the sky by 240 small suns that all cast shadows: slow,
//! but Bevy's own lighting then gives the right occlusion on both sides of a leaf. It holds no light that bounces between leaves.
//! `open` with `truth`: the same suns without shadows. truth / open is the share of the sky that arrives. Bevy shades suns and skies
//! by slightly different formulas, so lay that share over `raw noao bare`, which is Bevy's sky light with nothing in its way.
use bevy::anti_alias::fxaa::Fxaa;
use bevy::camera::{Exposure, Hdr, RenderTarget, ShadowLodOrigin, visibility::RenderLayers};
use bevy::core_pipeline::{prepass::DepthPrepass, tonemapping::Tonemapping};
use bevy::light::{CascadeShadowConfigBuilder, EnvironmentMapLight, GeneratedEnvironmentMapLight, NotShadowCaster, Skybox};
use bevy::pbr::ScreenSpaceAmbientOcclusion;
use bevy::prelude::*;
use bevy::render::render_resource::{PollType, TextureFormat};
use bevy::render::{Render, RenderApp, RenderSystems, renderer::RenderDevice};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured, save_to_disk};
use bevy_artifactgen::artifactgen::{cover::{CoverParams, Species, generate_cover}, skin::TreeKind, thing::Thing, tree::*};
use bevy_artifactgen::{hdri::Hdri, sky::{Sky, cubemap}, *};

const SIZE: (u32, u32) = (1600, 1000);
const GROUND: Color = Color::srgb(0.30, 0.31, 0.20);
/// Small suns for the sky, and how many at once. Bevy takes ten.
const SUNS: usize = 240;
const ONCE: usize = 8;

#[derive(Resource)]
struct Plan { out: String, tag: String, shots: Vec<(String, String)>, words: Vec<String> }
impl Plan {
    fn says(&self, w: &str) -> bool { self.words.iter().any(|x| x == w) }
    fn number(&self, name: &str, or: f32) -> f32 { self.words.iter().find_map(|w| w.strip_prefix(name)?.parse().ok()).unwrap_or(or) }
    fn linear(&self) -> bool { self.says("raw") || self.says("truth") }
}
#[derive(Resource, Default)]
struct Tour { step: usize, frame: u32, batch: usize, waits: bool, sum: Vec<f32>, sky: Vec<(Vec3, Vec3)>, target: Handle<Image>, last: Option<std::time::Instant>, ms: Vec<f32> }
#[derive(Component)]
struct Sun(usize);

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |i: usize, or: &str| a.get(i).cloned().unwrap_or(or.into());
    let (lights, views) = (get(2, "cloud"), get(3, "near"));
    let shots = lights.split(',').flat_map(|l| views.split(',').map(move |v| (v.to_string(), l.to_string()))).collect();
    let plan = Plan { out: get(0, "out/treelight"), tag: get(1, "new"), shots, words: a.iter().skip(4).cloned().collect() };
    std::fs::create_dir_all(&plan.out).unwrap();
    let timed = plan.says("time");
    let map = plan.number("map=", 2048.0) as usize;
    let mut app = App::new();
    app
        .add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }).disable::<bevy::winit::WinitPlugin>())
        .add_plugins((bevy::app::ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO), CoverPlugin))
        .insert_resource(bevy::light::DirectionalLightShadowMap { size: map })
        .insert_resource(Wind { strength: 0.0, ..default() })
        // Or Bevy adds a little light of its own to every picture.
        .insert_resource(bevy::light::GlobalAmbientLight::NONE)
        .insert_resource(plan)
        .init_resource::<Tour>()
        .add_systems(Startup, setup)
        .add_systems(Update, (one_pair, drive).chain());
    if timed { app.sub_app_mut(RenderApp).add_systems(Render, (|d: Res<RenderDevice>| { let _ = d.poll(PollType::wait_indefinitely()); }).in_set(RenderSystems::Cleanup)); }
    app.run();
}
#[allow(clippy::too_many_arguments)]
fn setup(mut cmd: Commands, plan: Res<Plan>, mut tour: ResMut<Tour>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaves: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>) {
    let bare = plan.says("bare") || plan.says("truth");
    let other = if plan.says("beech") { TreeKind::Beech } else if plan.says("birch") { TreeKind::Birch } else { TreeKind::Pine };
    let near = if ["pine", "beech", "birch", "all"].iter().any(|k| plan.says(k)) { other } else { TreeKind::Oak };
    let trees = [if plan.says("all") { other } else { TreeKind::Oak }, other].map(|k| {
        let mut t = Thing::Tree(TreeParams::fit(k, 11.0, plan.number("seed=", 2.0) as u32)).bake();
        if k == near && let Some(leaf) = sunny_leaf(&t) { let _ = LEAF.set(leaf); }
        // The far picture holds the same shade as the mesh.
        if bare && let Some(far) = &mut t.turning {
            far.tex.orm.unpack();
            for m in &mut far.tex.orm.mips { m.chunks_exact_mut(4).for_each(|t| t[0] = 255) }
            // The share from below, see `Turning::tex`.
            far.tex.normal.unpack();
            for m in &mut far.tex.normal.mips { m.chunks_exact_mut(4).for_each(|t| t[3] = 255) }
        }
        upload_thing(&t, &mut meshes, &mut leaves, &mut far, &mut images)
    });
    let fern = upload_cover(&generate_cover(&CoverParams { species: if plan.says("lawn") { Species::Lawn } else { Species::Fern }, variants: 4, ..default() }), &mut meshes, &mut leaves, &mut images);
    let bytes = images.iter().map(|i| i.1.data.as_ref().map_or(0, Vec::len)).sum::<usize>() + meshes.iter().map(|m| m.1.get_vertex_buffer_size() + m.1.get_index_buffer_bytes().map_or(0, <[u8]>::len)).sum::<usize>();
    println!("{} MB for the graphics card", bytes >> 20);
    assert!(bytes < 1 << 31, "too much for a shared machine");
    // To take the gloss of leaves apart. Before the sky value goes, which marks our meshes.
    for (_, m) in leaves.iter_mut() {
        if plan.says("dull") { m.base.reflectance = 0.0 }
        if m.extension.wind.before.z > 0.0 { println!("leaves spread {:.3} round their soft direction", m.extension.wind.before.z) }
        m.base.perceptual_roughness *= plan.number("rough=", 1.0);
    }
    if plan.says("faces") {
        for (_, m) in meshes.iter_mut().filter(|m| m.1.contains_attribute(Mesh::ATTRIBUTE_UV_1)) {
            m.remove_attribute(Mesh::ATTRIBUTE_NORMAL);
            m.compute_smooth_normals();
        }
    }
    // The canopy shade that comes with the mesh. There is no wind here, which sits beside it.
    if bare { for (_, m) in meshes.iter_mut() { m.remove_attribute(Mesh::ATTRIBUTE_UV_1); } }
    for (_, m) in far.iter_mut() {
        let w = &mut m.extension.wind.before.w;
        if plan.says("soft") && *w >= 0.0 { *w = -1.0 - *w }
        if plan.says("dull") { m.base.reflectance = 0.0 }
        m.base.perceptual_roughness *= plan.number("rough=", 1.0);
    }
    // Once `dull` missed the far cards, and glossy cards were measured against dull leaves for days.
    let glossy = leaves.iter().map(|m| m.1.base.reflectance).chain(far.iter().map(|m| m.1.base.reflectance)).filter(|r| *r != 0.0).count();
    if plan.says("dull") { assert!(!leaves.is_empty() && !far.is_empty() && glossy == 0, "dull left {glossy} materials with gloss"); }
    let turned = |x: f32, z: f32| Transform::from_xyz(x, 0.0, z).with_rotation(Quat::from_rotation_y(x * 1.7 + z));
    for (kind, x, z) in [(["pine", "beech", "birch"].iter().any(|k| plan.says(k)) as usize, 6.5, -13.0), (1, -9.0, -34.0), (0, 1.0, -36.0), (1, 9.5, -33.0)] { spawn_thing(&mut cmd, &trees[kind], turned(x, z), plan.number("quality=", 1.0)); }
    if plan.shots.iter().any(|s| s.0 == "thirty") { spawn_thing(&mut cmd, &trees[["pine", "beech", "birch"].iter().any(|k| plan.says(k)) as usize], turned(60.0, -36.0), plan.number("quality=", 1.0)); }
    for i in 0..14 { spawn_thing(&mut cmd, &trees[i % 2], turned(i as f32 * 8.0 - 52.0 + (i * 5 % 3) as f32, -112.0 - (i * 7 % 5) as f32 * 4.0), plan.number("quality=", 1.0)); }
    for i in 0..26 {
        let (a, r) = (i as f32 * 2.4, 0.26 * (i as f32).sqrt());
        spawn_cover(&mut cmd, &fern, i, turned(a.cos() * r - 1.0, a.sin() * r - 3.0), 2.0);
    }
    let mut ground = cmd.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(600.0, 600.0))), MeshMaterial3d(mats.add(StandardMaterial { base_color: GROUND, perceptual_roughness: 1.0, reflectance: 0.0, ..default() }))));
    // Bevy's sky light does not know of the ground either.
    if plan.says("truth") { ground.insert(NotShadowCaster); }
    let suns = if plan.says("truth") { ONCE + 2 } else { 2 };
    // Far trees must stay clear of the last fifth, where our own shade begins. The reference is Bevy's light alone.
    let reach = plan.number("reach=", if plan.says("truth") { 400.0 } else { 60.0 });
    for i in 0..suns {
        cmd.spawn((Sun(i), DirectionalLight { shadow_maps_enabled: true, illuminance: 0.0, shadow_normal_bias: plan.number("bias=", DirectionalLight::DEFAULT_SHADOW_NORMAL_BIAS), ..default() }, CascadeShadowConfigBuilder { maximum_distance: reach, first_cascade_far_bound: 7.0, ..default() }.build(), Transform::default()));
    }
    let big = if plan.says("big") { 2 } else { 1 };
    let size = if plan.says("hd") { (1920, 1080) } else { SIZE };
    tour.target = images.add(Image::new_target_texture(size.0 * big, size.1 * big, if plan.linear() { TextureFormat::Rgba16Float } else { TextureFormat::Rgba8UnormSrgb }, None));
    let mut cam = cmd.spawn((Camera3d::default(), Hdr, Msaa::Off, DepthPrepass, ShadowLodOrigin, RenderTarget::Image(tour.target.clone().into()), Camera { clear_color: Color::BLACK.into(), ..default() }, if plan.linear() { Tonemapping::None } else if plan.says("agx") { Tonemapping::AgX } else { Tonemapping::default() }));
    if !plan.linear() && big == 1 { cam.insert(Fxaa::default()); }
    if !plan.says("noao") && !plan.says("truth") { cam.insert(ScreenSpaceAmbientOcclusion::default()); }
}
/// The near tree's outermost leaf card towards the low sun, between 2 and 4 m up. A tall pine has none there.
static LEAF: std::sync::OnceLock<Vec3> = std::sync::OnceLock::new();
const LOW_SUN: Vec3 = Vec3::new(1.0, 0.0, -0.45);
fn sunny_leaf(oak: &bevy_artifactgen::artifactgen::thing::Baked) -> Option<Vec3> {
    let turn = Quat::from_rotation_y(6.5 * 1.7 - 13.0);
    oak.parts.iter().filter(|p| p.leafy && p.name != "far").flat_map(|p| {
        let m = &p.levels[0].mesh;
        m.idx.chunks_exact(3).map(move |t| { let v = (m.pos[t[0] as usize] + m.pos[t[1] as usize] + m.pos[t[2] as usize]) / 3.0 + p.at; turn * Vec3::new(v.x, v.y, v.z) + Vec3::new(6.5, 0.0, -13.0) })
    }).filter(|v| (2.0..4.0).contains(&v.y)).max_by(|a, b| a.dot(LOW_SUN).total_cmp(&b.dot(LOW_SUN)))
}
fn view(name: &str) -> (Transform, f32) {
    // One leaf from a metre away, the sun behind it or behind the camera, so many centimetres to the side.
    if let Some((side, cm)) = name.strip_prefix("leafin").map(|c| (-1.0, c)).or(name.strip_prefix("leafout").map(|c| (1.0, c))) {
        let (leaf, sun) = (*LEAF.get().expect("this tree has no leaf between 2 and 4 m up"), LOW_SUN.normalize());
        let step = sun.cross(Vec3::Y) * cm.parse::<f32>().unwrap_or(0.0) * 0.01;
        return (Transform::from_translation(leaf + sun * side + step).looking_at(leaf + step, Vec3::Y), 0.6);
    }
    let (from, to, fov) = match name {
        "fern" => (Vec3::new(-0.7, 1.15, -0.9), Vec3::new(-1.0, 0.28, -3.0), 0.75),
        // Shadows on the ground: a fern's from 3 m, the oak's from 12.
        "floor" => (Vec3::new(1.4, 1.5, -0.6), Vec3::new(-0.6, 0.0, -2.8), 0.5),
        "leaves" => (Vec3::new(1.0, 1.7, 0.0), Vec3::new(5.4, 0.0, -11.5), 0.35),
        "row" => (Vec3::new(0.0, 1.7, 0.0), Vec3::new(-20.0, 5.0, -118.0), 0.45),
        // Ten steps through the end of a shadow range of 60 m, towards the row.
        w if w.starts_with("walk") => {
            let far = 68.0 - 2.0 * w[4..].parse::<f32>().unwrap();
            (Vec3::new(-52.0, 1.7, -112.0 + far), Vec3::new(-52.0, 5.5, -112.0), 0.26)
        }
        "edge" => (Vec3::new(0.0, 1.7, 0.0), Vec3::new(5.6, 6.0, -35.0), 0.16),
        "canopy" => (Vec3::new(4.9, 1.5, -10.6), Vec3::new(6.9, 7.0, -13.4), 1.0),
        // An oak on its own, 30 m away, with the sun from the side.
        "thirty" => (Vec3::new(78.0, 1.7, -12.0), Vec3::new(60.0, 5.2, -36.0), 0.45),
        "middle" => (Vec3::new(0.0, 1.7, 0.0), Vec3::new(-2.6, 5.4, -35.0), 0.40),
        "far" => (Vec3::new(0.0, 1.7, 0.0), Vec3::new(-51.0, 6.0, -114.0), 0.17),
        _ => (Vec3::new(0.0, 1.7, 1.0), Vec3::new(5.4, 5.4, -13.0), 0.85),
    };
    (Transform::from_translation(from).looking_at(to, Vec3::Y), fov)
}
/// `pair=12`: throws every other level of the trees away, whatever the distance.
fn one_pair(plan: Res<Plan>, mut done: Local<bool>, mut cmd: Commands, trees: Query<(Entity, &Children)>, leaf: Query<(&Mesh3d, &MeshMaterial3d<CoverMaterial>, &Transform, &bevy::camera::visibility::VisibilityRange, Has<RenderLayers>)>, card: Query<(), With<MeshMaterial3d<FarMaterial>>>) {
    let pair = plan.number("pair=", -1.0);
    if *done || pair < 0.0 || trees.is_empty() { return }
    *done = true;
    let (shown, caster) = (pair as usize / 10, pair as usize % 10);
    for (tree, kids) in &trees {
        if !kids.iter().any(|k| card.contains(k)) { continue }
        // Each part starts with the level that shows from 0 m on.
        let mut parts: Vec<Vec<_>> = vec![];
        for k in kids.iter() {
            let Ok((mesh, mat, at, range, casts)) = leaf.get(k) else { continue };
            if range.start_margin.end == 0.0 && !casts { parts.push(vec![]) }
            if let Some(p) = parts.last_mut() { p.push((mesh.clone(), mat.clone(), *at)) }
        }
        for k in kids.iter() { cmd.entity(k).despawn(); }
        println!("pair {shown}{caster}: {:?} levels in the parts of a tree", parts.iter().map(|p| p.len()).collect::<Vec<_>>());
        cmd.entity(tree).with_children(|c| for p in &parts {
            c.spawn((p.get(shown).expect("no such level").clone(), NotShadowCaster));
            c.spawn((p.get(caster).expect("no such level").clone(), RenderLayers::layer(SHADOW_ONLY)));
        });
    }
}
/// The turn of the painted sky that brings its sun nearest to this side.
fn sky(height: f32, cloud: f32, side: Vec3) -> Sky {
    (0..360).map(|d| Sky { sun_height: height, sun_turn: d as f32, cloud, ..default() }).max_by(|a, b| a.sun_dir().dot(side).total_cmp(&b.sun_dir().dot(side))).unwrap()
}
type Light = Box<dyn Fn(Vec3) -> Vec3 + Sync>;
/// Light by direction in thousands of cd/m2, the suns, and the exposure. Under cloud it follows photos of real oaks in fields; that noon needs
/// the same stop more is an assumption.
fn light(l: &str) -> (Light, Vec<(Vec3, Color, f32)>, f32) {
    if l.ends_with(".hdr") {
        let h = Hdri::load(std::path::Path::new(l)).unwrap();
        let suns = h.sun.into_iter().collect();
        return (Box::new(move |d| h.radiance(d)), suns, 13.6);
    }
    if l == "colour" {
        return (Box::new(|d: Vec3| Vec3::new(9.0, 3.0, 0.6).lerp(Vec3::new(0.5, 2.5, 9.0), 0.5 + 0.5 * d.x)), vec![], 11.8);
    }
    let s = match l { "cloud" => sky(50.0, 1.0, Vec3::new(-0.5, 0.0, 1.0)), "low" => sky(14.0, 0.15, Vec3::new(1.0, 0.0, -0.45)), _ => sky(58.0, 0.15, Vec3::new(-0.6, 0.0, 0.8)) };
    let (c, lux) = s.sun();
    let mut suns = if lux > 0.0 { vec![(s.sun_dir(), c, lux)] } else { vec![] };
    if l == "suns" { suns.push((Vec3::new(0.9, 0.45, -0.1).normalize(), Color::srgb(1.0, 0.62, 0.38), 60_000.0)); }
    (Box::new(move |d| s.radiance(d)), suns, match l { "cloud" => 10.2, "low" => 12.6, _ => 12.6 })
}
/// The same light, with our own ground below in place of the painted one.
fn over_real_ground((of, suns, ev): (Light, Vec<(Vec3, Color, f32)>, f32)) -> (Light, Vec<(Vec3, Color, f32)>, f32) {
    let turn = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    // Lux on flat ground, in thousands: the upper half in equal pieces, then the suns.
    let mut lux = (0..4000).map(|i| { let y = (i as f32 + 0.5) / 4000.0; let (s, c) = (i as f32 * turn).sin_cos(); let q = (1.0 - y * y).sqrt(); of(Vec3::new(c * q, y, s * q)) * y }).sum::<Vec3>() * std::f32::consts::TAU / 4000.0;
    for (d, c, l) in &suns { let c = c.to_linear(); lux += Vec3::new(c.red, c.green, c.blue) * *l * d.y.max(0.0) / 1000.0 }
    let g = GROUND.to_linear();
    let back = Vec3::new(g.red, g.green, g.blue) * lux / std::f32::consts::PI;
    println!("ground: {:.0} thousand lux", lux.y);
    (Box::new(move |d| of(d).lerp(back, (-d.y * 50.0).clamp(0.0, 1.0))), suns, ev)
}
/// The sky in equal pieces, each with its mean light.
fn pieces(of: &Light) -> Vec<(Vec3, Vec3)> {
    let turn = std::f32::consts::PI * (3.0 - 5f32.sqrt());
    let at = |i: f32, n: f32| { let y = 1.0 - 2.0 * (i + 0.5) / n; let (s, c) = (i * turn).sin_cos(); let r = (1.0 - y * y).sqrt(); Vec3::new(c * r, y, s * r) };
    let dirs: Vec<Vec3> = (0..SUNS).map(|i| at(i as f32, SUNS as f32)).collect();
    let mut sum = vec![(Vec3::ZERO, 0.0); SUNS];
    for i in 0..SUNS * 60 {
        let d = at(i as f32, SUNS as f32 * 60.0);
        let k = (0..SUNS).max_by(|a, b| dirs[*a].dot(d).total_cmp(&dirs[*b].dot(d))).unwrap();
        sum[k].0 += of(d);
        sum[k].1 += 1.0;
    }
    // Lux: light times the part of the sphere it comes from.
    let share = 4.0 * std::f32::consts::PI / (SUNS as f32 * 60.0) * 1000.0;
    dirs.into_iter().zip(sum).map(|(d, s)| (d, s.0 * share)).collect()
}
fn half(b: [u8; 2]) -> f32 {
    let h = u16::from_le_bytes(b) as u32;
    let (s, e, m) = (if h >> 15 == 1 { -1.0 } else { 1.0 }, (h >> 10) & 31, (h & 1023) as f32);
    s * match e { 0 => m * 2f32.powi(-24), 31 => 65504.0, _ => (1.0 + m / 1024.0) * 2f32.powi(e as i32 - 15) }
}
#[allow(clippy::type_complexity)]
fn drive(mut cmd: Commands, mut t: ResMut<Tour>, plan: Res<Plan>, mut cam: Query<(Entity, &mut Transform, &mut Projection), With<Camera3d>>, mut suns: Query<(&Sun, &mut Transform, &mut DirectionalLight), Without<Camera3d>>, mut images: ResMut<Assets<Image>>, mut exit: MessageWriter<AppExit>) {
    let Ok((eye, mut at, mut lens)) = cam.single_mut() else { return };
    let Some((v, l)) = plan.shots.get(t.step).cloned() else { t.frame += 1; if t.frame > 200 { exit.write(AppExit::Success); } return };
    let truth = plan.says("truth");
    let (radiance, real, ev) = if t.frame == 0 || truth && !t.waits { if plan.says("ground") { over_real_ground(light(&l)) } else { light(&l) } } else { (Box::new(|_: Vec3| Vec3::ZERO) as Light, vec![], 0.0) };
    let radiance: Light = if plan.says("sunonly") { Box::new(|_: Vec3| Vec3::ZERO) } else { radiance };
    let radiance: Light = if plan.says("nofloor") { Box::new(move |d: Vec3| if d.y < 0.0 { Vec3::ZERO } else { radiance(d) }) } else { radiance };
    if t.frame == 0 {
        let (place, fov) = view(&v);
        let fov = plan.number("lens=", fov);
        *at = place;
        *lens = Projection::from(PerspectiveProjection { fov, far: 500.0, ..default() });
        if t.step == 0 || plan.shots[t.step - 1].1 != l {
            cmd.entity(eye).insert(Exposure { ev100: ev });
            if truth { t.sky = pieces(&radiance) } else {
                let map = images.add(cubemap(256, &radiance));
                cmd.entity(eye).remove::<EnvironmentMapLight>().insert((Skybox { image: Some(map.clone()), brightness: 1000.0, ..default() }, GeneratedEnvironmentMapLight { environment_map: map, intensity: 1000.0, ..default() }));
            }
        }
    }
    // The real suns shine on the first of the pictures that are added up.
    if t.frame == 0 || truth && !t.waits {
        for (s, mut at, mut light) in &mut suns {
            let (dir, colour, lux) = if s.0 < 2 { if t.batch == 0 { real.get(s.0).copied().unwrap_or((Vec3::Y, Color::WHITE, 0.0)) } else { (Vec3::Y, Color::WHITE, 0.0) } } else {
                let (d, e) = t.sky[t.batch * ONCE + s.0 - 2];
                let m = e.max_element().max(1e-6);
                (d, Color::linear_rgb(e.x / m, e.y / m, e.z / m), m)
            };
            *at = Transform::from_translation(dir).looking_at(Vec3::ZERO, if dir.y.abs() > 0.99 { Vec3::X } else { Vec3::Y });
            (light.color, light.illuminance, light.shadow_maps_enabled) = (colour, lux, lux > 0.0 && !plan.says("open"));
        }
    }
    t.frame += 1;
    // Shaders compile and pictures load during the first frames.
    let wait = if t.step == 0 && t.batch == 0 { 260 } else if t.batch > 0 { 3 } else { 45 };
    let path = format!("{}/{v}_{}_{}", plan.out, std::path::Path::new(&l).file_stem().unwrap().to_string_lossy(), plan.tag);
    if plan.says("time") {
        let now = std::time::Instant::now();
        let last = t.last.replace(now);
        if t.frame > wait { t.ms.push((now - last.unwrap()).as_secs_f32() * 1000.0); }
        if t.ms.len() == 200 {
            t.ms.sort_by(f32::total_cmp);
            println!("{} {v} {l}: {:.2} ms", plan.tag, t.ms[100]);
            t.ms.clear();
            (t.step, t.frame) = (t.step + 1, 0);
        }
        return;
    }
    if !plan.linear() {
        if t.frame == wait { cmd.spawn(Screenshot::image(t.target.clone())).observe(save_to_disk(format!("{path}.png"))); }
        if t.frame >= wait + 8 { t.step += 1; t.frame = 0; }
        return;
    }
    if t.waits && t.frame > wait { return }
    t.waits = true;
    if t.frame < wait { return }
    cmd.spawn(Screenshot::image(t.target.clone())).observe(move |shot: On<ScreenshotCaptured>, mut t: ResMut<Tour>, plan: Res<Plan>| {
        let one = shot.image.data.as_ref().unwrap();
        if t.sum.is_empty() { t.sum = vec![0.0; one.len() / 2] }
        assert_eq!(one.len(), t.sum.len() * 2);
        for (s, b) in t.sum.iter_mut().zip(one.chunks_exact(2)) { *s += half([b[0], b[1]]) }
        t.batch += 1;
        (t.waits, t.frame) = (false, 1);
        if !plan.says("truth") || t.batch == SUNS / ONCE {
            std::fs::write(format!("{path}.f32"), std::mem::take(&mut t.sum).iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).unwrap();
            println!("{path}");
            (t.batch, t.frame) = (0, 0);
            t.step += 1;
        }
    });
}
