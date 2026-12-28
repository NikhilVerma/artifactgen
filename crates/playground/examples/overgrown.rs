//! One bounded cliff, bare and grown over, in Bevy's plain standard materials and Bevy's own light.
//! cargo run --release -p playground --example overgrown -- FOLDER [limestone|granite] [SEED] [near,far,all,close,rich,touch] [low,turned,high,back,cloud,SKY.hdr] [AMOUNT]
//! TEST=time prints what a frame costs instead of drawing pictures: bare, with painted moss, with plants. Add nomoss, nofern or nobeard to
//! leave those plants out, and noshadow for a sun without shadows.
//! The view "walk" goes from 20 m to 1.5 m in 40 pictures, to see whether plants jump where their levels change.
use bevy::camera::{Exposure, Hdr, RenderTarget};
use bevy::core_pipeline::{core_3d::{AlphaMask3d, Opaque3d}, prepass::{AlphaMask3dPrepass, Opaque3dPrepass}, tonemapping::Tonemapping};
use bevy::pbr::Shadow;
use bevy::render::render_phase::ViewBinnedRenderPhases;
use bevy::camera::visibility::{RenderLayers, VisibilityRange};
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster, GeneratedEnvironmentMapLight, Skybox};
use bevy::prelude::*;
use bevy::render::render_resource::{PollType, TextureFormat};
use bevy::render::{Render, RenderApp, RenderSystems, renderer::RenderDevice};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use bevy_artifactgen::artifactgen::{glam, rock::{self, RockKind}, skin::{self, *}};
use bevy_artifactgen::{hdri::Hdri, sky::Sky, *};

/// Width and height of the cliff in metres. WIDE=30 makes it longer.
fn whole() -> glam::Vec2 { glam::Vec2::new(std::env::var("WIDE").map_or(16.0, |v| v.parse().unwrap()), 12.0) }
/// Draw calls in the last frame. A call that draws many meshes at once counts as one.
static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
fn calls<P: bevy::render::render_phase::BinnedPhaseItem>(p: &ViewBinnedRenderPhases<P>) -> u32 {
    p.values().map(|p| p.multidrawable_meshes.len() + p.batchable_meshes.len() + p.unbatchable_meshes.values().map(|u| u.entities.len()).sum::<usize>()).sum::<usize>() as u32
}
fn count(a: Res<ViewBinnedRenderPhases<Opaque3d>>, b: Res<ViewBinnedRenderPhases<AlphaMask3d>>, c: Res<ViewBinnedRenderPhases<Opaque3dPrepass>>, d: Res<ViewBinnedRenderPhases<AlphaMask3dPrepass>>, e: Res<ViewBinnedRenderPhases<Shadow>>) {
    CALLS.store(calls(&a) + calls(&b) + calls(&c) + calls(&d) + calls(&e), std::sync::atomic::Ordering::Relaxed);
}

/// Pictures on the way from far to close.
const WALK: u32 = 40;

#[derive(Resource, Clone)]
struct Plan { folder: String, name: String, kind: RockKind, seed: u32, amount: f32, shots: Vec<(String, String)> }
#[derive(Resource, Default)]
struct Tour { times: Vec<f32>, step: usize, frame: u32, target: Handle<Image>, spot: Vec3 }
/// False: only before. True: only after.
#[derive(Component)]
struct Side(bool);
/// A plant, and whether it is a tuft of moss: to measure the colour of tufts against the moss below them.
#[derive(Component, Clone, Copy)]
struct Part { moss: bool }
/// Our leaf material, or a plain one.
type Paint = Result<Handle<CoverMaterial>, Handle<StandardMaterial>>;
/// What one variant of a plant is drawn with.
struct Look { levels: Vec<Option<Handle<Mesh>>>, shadow: Option<Handle<Mesh>>, full: Paint, light: Option<Paint> }

/// Spawns one plant. `ends`: up to how many metres each level shows at its size. One mesh that only lights see casts its shadow at every
/// distance, so the shadow never doubles or goes out where levels switch: the light mesh of a fern, the light tuft of moss. `own`: tufts
/// cast with the levels you see, to compare.
fn plant(cmd: &mut Commands, look: &Look, ends: &[f32], at: Transform, own: bool) {
    let last = ends.len() - 1;
    let edge = |i: usize| if i == 0 { 0.0..0.0 } else { ends[i - 1]..ends[i - 1] * 1.15 };
    let part = Part { moss: look.light.is_some() };
    let put = |cmd: &mut Commands, m: &Handle<Mesh>, paint: &Paint, from: usize, to: usize| {
        let mut e = cmd.spawn((Side(true), part, at, Mesh3d(m.clone()), VisibilityRange { start_margin: edge(from), end_margin: edge(to), use_aabb: false }));
        match paint { Ok(own) => { e.insert(MeshMaterial3d(own.clone())); } Err(plain) => { e.insert(MeshMaterial3d(plain.clone())); } }
        e.id()
    };
    let caster = look.shadow.as_ref().map(|m| (m, &look.full)).or(look.light.as_ref().filter(|_| !own).and_then(|l| Some((look.levels[last].as_ref()?, l))));
    for (l, m) in look.levels.iter().enumerate() {
        let Some(m) = m else { continue };
        let e = put(cmd, m, look.light.as_ref().filter(|_| l == last).unwrap_or(&look.full), l, l + 1);
        if caster.is_some() { cmd.entity(e).insert(NotShadowCaster); }
    }
    if let Some((m, paint)) = caster {
        let e = put(cmd, m, paint, 0, last + 1);
        cmd.entity(e).insert(RenderLayers::layer(SHADOW_ONLY));
    }
}
#[derive(Component)]
struct Sun;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let get = |i: usize, or: &str| a.get(i).cloned().unwrap_or(or.into());
    let kind = RockKind::ALL.into_iter().find(|k| format!("{k:?}").eq_ignore_ascii_case(&get(1, "limestone"))).expect("a kind of rock");
    let (seed, views, lights) = (get(2, "1").parse().unwrap(), get(3, "near"), get(4, "low"));
    let shots = lights.split(',').flat_map(|l| views.split(',').flat_map(|v| if v == "walk" { (0..WALK).map(|i| format!("walk{i:02}")).collect() } else { vec![v.to_string()] }).map(move |v| (v, l.to_string()))).collect();
    let plan = Plan { folder: get(0, "out/overgrown"), name: format!("{}_{seed}", format!("{kind:?}").to_lowercase()), kind, seed, amount: get(5, "0.6").parse().unwrap(), shots };
    std::fs::create_dir_all(&plan.folder).unwrap();
    let mut app = App::new();
    app.add_plugins(DefaultPlugins.set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() }).disable::<bevy::winit::WinitPlugin>())
        .add_plugins((CoverPlugin, StonePlugin))
        .insert_resource(Wind { strength: 0.0, ..default() })
        .add_plugins(bevy::app::ScheduleRunnerPlugin::run_loop(std::time::Duration::ZERO))
        .insert_resource(bevy::light::DirectionalLightShadowMap { size: 4096 })
        .insert_resource(plan)
        .init_resource::<Tour>()
        .add_systems(Startup, setup)
        .add_systems(Update, drive);
    // A frame ends when the graphics card is done with it, so the time between frames is what it costs.
    if timing() { app.sub_app_mut(RenderApp).add_systems(Render, (|d: Res<RenderDevice>| { let _ = d.poll(PollType::wait_indefinitely()); }).in_set(RenderSystems::Cleanup)).add_systems(Render, count.in_set(RenderSystems::Render)); }
    app.run();
}
fn timing() -> bool { std::env::var("TEST").is_ok_and(|t| t.split(',').any(|t| t == "time")) }
fn setup(mut cmd: Commands, plan: Res<Plan>, mut tour: ResMut<Tour>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut covers: ResMut<Assets<CoverMaterial>>, mut stones: ResMut<Assets<StoneMaterial>>, mut images: ResMut<Assets<Image>>) {
    // Plants use our cover material and Bevy's screen-space occlusion, for the rock as well. "plain" and "bare_eye" leave those out,
    // and a number says how much light plain leaves let through.
    let test = std::env::var("TEST").unwrap_or_default();
    let has = |n: &str| test.split(',').any(|t| t == n);
    let through: Option<f32> = test.split(',').find_map(|t| t.parse().ok());
    let clock = std::time::Instant::now();
    let p = SheetParams { material: skin::Material::Cliff(Cliff::of(plan.kind)), metres: whole(), texture_size: std::env::var("TEX").map_or(4096, |v| v.parse().unwrap()), seed: plan.seed, growth: Growth { moss: 0.0, ..Growth::NONE }, ..default() };
    let sheet = generate_sheet(&p);
    let mesh = sheet.relief((whole().x * 20.0) as u32, 240);
    println!("bare cliff: {:.1} s, {} triangles", clock.elapsed().as_secs_f32(), mesh.tris());
    let clock = std::time::Instant::now();
    let bare = to_material(&sheet.tex, &mut images, false);
    let grown = overgrow(Host { mesh: &mesh, tex: sheet.tex.clone(), mask: Some(&sheet.mask) }, &Overgrown { amount: plan.amount, seed: plan.seed, ..default() }).unwrap();
    println!("grown over: {:.1} s", clock.elapsed().as_secs_f32());
    // Where ferns and hanging moss stand closest together: "rich" looks at it from 2 m.
    let big: Vec<&Stand> = grown.stands.iter().filter(|s| grown.kinds[s.kind as usize].light.is_none() && s.pos.y > 1.2).collect();
    tour.spot = big.iter().max_by_key(|a| big.iter().filter(|b| b.pos.distance(a.pos) < 0.8).map(|b| if grown.kinds[b.kind as usize].cutout { 1 } else { 3 }).sum::<u32>()).map_or(Vec3::Y * 4.0, |s| s.pos);
    // SPOT=x,y,z looks there instead, so that two versions show the same place.
    if let Ok(s) = std::env::var("SPOT") { let v: Vec<f32> = s.split(',').map(|v| v.parse().unwrap()).collect(); tour.spot = Vec3::from_slice(&v) }
    println!("spot {},{},{}", tour.spot.x, tour.spot.y, tour.spot.z);
    let shape = meshes.add(to_mesh(&mesh, false));
    cmd.spawn((Side(false), Mesh3d(shape.clone()), MeshMaterial3d(mats.add(bare))));
    if has("grain") {
        // The bare rock alone: before without the grain of its stone, after with it.
        let detail = upload_detail(&rock::generate_detail(plan.kind, plan.seed, 1024), &mut images);
        // "even": the grain on a sheet without bumps of its own, to see which of the two a mark comes from.
        let mut tex = sheet.tex.clone();
        if has("even") { tex.normal.mips.iter_mut().for_each(|m| m.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&[128, 128, 255, 255]))) }
        let grained = upload_grained(&tex, &sheet.mask, &detail, whole().x * 1000.0 / sheet.tex.albedo.size as f32, 5.0, &mut stones, &mut images);
        cmd.spawn((Side(true), Mesh3d(shape.clone()), MeshMaterial3d(grained)));
    }
    if has("plain") {
        let over = to_material(&grown.tex, &mut images, false);
        cmd.spawn((Side(true), Mesh3d(shape), MeshMaterial3d(mats.add(over))));
    } else if !has("grain") {
        // The grain of the stone, but not on moss: the alpha of the mask keeps it off.
        let mask = grown.moss.as_ref().map(|m| {
            let mut m = m.clone();
            m.mips.iter_mut().for_each(|l| l.chunks_exact_mut(4).for_each(|p| p[3] = p[0]));
            m
        });
        let detail = upload_detail(&rock::generate_detail(plan.kind, plan.seed, 1024), &mut images);
        let over = upload_grained(&grown.tex, mask.as_ref().unwrap_or(&sheet.mask), &detail, whole().x * 1000.0 / grown.tex.albedo.size as f32, 5.0, &mut stones, &mut images);
        cmd.spawn((Side(true), Mesh3d(shape), MeshMaterial3d(over)));
    }
    // What the plants take on the graphics card: 56 bytes a corner, 4 an index, and their maps unpacked.
    let shapes: usize = grown.kinds.iter().flat_map(|k| k.variants.iter().flatten().chain(&k.shadows)).map(|m| m.pos.len() * 56 + m.idx.len() * 4).sum();
    let maps: usize = grown.kinds.iter().flat_map(|k| [Some(&k.tex), k.light.as_ref().map(|l| &l.tex)]).flatten().map(|t| t.albedo.bytes() + t.normal.bytes() + t.orm.bytes()).sum();
    for k in &grown.kinds { for (what, t) in [("maps", Some(&k.tex)), ("light maps", k.light.as_ref().map(|l| &l.tex))] { if let Some(t) = t { println!("  {} {what}: 3 of {} x {}, {:.1} MB", k.name, t.albedo.size, t.albedo.height, (t.albedo.bytes() + t.normal.bytes() + t.orm.bytes()) as f32 / 1e6) } } }
    println!("memory: shapes {:.1} MB, maps {:.1} MB", shapes as f32 / 1e6, maps as f32 / 1e6);
    for (i, k) in grown.kinds.iter().enumerate() {
        let mine: Vec<&Stand> = grown.stands.iter().filter(|s| s.kind == i as u32 && !has("grain") && !has(if k.light.is_some() { "nomoss" } else if k.cutout { "nobeard" } else { "nofern" })).collect();
        println!("{}: {}", k.name, mine.len());
        println!("  triangles by level: {:?}, shadows {:?}", k.variants[0].iter().map(|m| m.tris()).collect::<Vec<_>>(), k.shadows.first().map(|m| m.tris()));
        let mut paint = |tex: &bevy_artifactgen::artifactgen::PbrTextures, through_all: f32, cutout: bool, light: bool| {
            let base = to_material(tex, &mut images, false);
            let occlusion_texture = base.occlusion_texture.clone().filter(|_| light);
            let cull_mode = light.then_some(bevy::render::render_resource::Face::Back);
            let alpha_mode = if cutout { AlphaMode::Mask(0.5) } else { AlphaMode::Opaque };
            if has("plain") { return Err(mats.add(StandardMaterial { double_sided: !light, cull_mode, occlusion_texture, diffuse_transmission: through.unwrap_or(through_all), alpha_mode, ..base })) }
            Ok(covers.add(CoverMaterial { base: StandardMaterial { diffuse_transmission: 1.0, double_sided: !light, cull_mode, reflectance: 0.45, occlusion_texture, alpha_mode, ..base }, extension: default() }))
        };
        let full = paint(&k.tex, k.transmission, k.cutout, false);
        let light = k.light.as_ref().map(|t| if has("plain") { paint(&t.plain(), t.transmission, true, true) } else { paint(&t.tex, t.transmission, true, true) });
        let mut mesh = |m: &bevy_artifactgen::artifactgen::MeshData| meshes.add(to_mesh(m, !has("plain")));
        let all: Vec<Vec<Handle<Mesh>>> = k.variants.iter().map(|v| v.iter().map(&mut mesh).collect()).collect();
        let shadows: Vec<Handle<Mesh>> = k.shadows.iter().map(&mut mesh).collect();
        let looks: Vec<Look> = k.variants.iter().zip(&all).enumerate().map(|(v, (m, h))| Look {
            levels: m.iter().zip(h).map(|(m, h)| (!m.idx.is_empty()).then(|| h.clone())).collect(),
            shadow: shadows.get(v).cloned(), full: full.clone(), light: light.clone(),
        }).collect();
        for s in mine {
            let ends: Vec<f32> = (0..k.ends.len()).map(|l| k.end(l, s.scale)).collect();
            // "own_shadow": tufts cast with the levels you see.
            plant(&mut cmd, &looks[s.variant as usize], &ends, Transform { translation: s.pos, rotation: s.rot, scale: Vec3::splat(s.scale) }, has("own_shadow"));
        }
    }
    if let Some(m) = &grown.moss {
        let px = &m.mips[0];
        println!("moss on {:.1} % of the map", px.chunks_exact(4).map(|c| c[0] as f32 / 2.55).sum::<f32>() / (px.len() / 4) as f32);
    }
    cmd.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(400.0, 400.0))), MeshMaterial3d(mats.add(StandardMaterial { base_color: Color::srgb(0.32, 0.30, 0.22), perceptual_roughness: 1.0, ..default() }))));
    cmd.spawn((Sun, DirectionalLight { shadow_maps_enabled: !has("noshadow"), ..default() }, CascadeShadowConfigBuilder { maximum_distance: 60.0, first_cascade_far_bound: 8.0, ..default() }.build()));
    // SIZE=2560x1440
    let size = std::env::var("SIZE").ok().and_then(|s| s.split_once('x').map(|(w, h)| (w.parse().unwrap(), h.parse().unwrap()))).unwrap_or((3200, 2200));
    tour.target = images.add(Image::new_target_texture(size.0, size.1, TextureFormat::Rgba8UnormSrgb, None));
    let mut eye = cmd.spawn((Camera3d::default(), Hdr, Tonemapping::AgX, RenderTarget::Image(tour.target.clone().into()), Projection::from(PerspectiveProjection { fov: 0.75, far: 500.0, ..default() })));
    if !has("bare_eye") { eye.insert((Msaa::Off, bevy::pbr::ScreenSpaceAmbientOcclusion { quality_level: bevy::pbr::ScreenSpaceAmbientOcclusionQualityLevel::Ultra, radius: 0.22, constant_object_thickness: 0.03 })); }
}
fn view(name: &str, spot: Vec3) -> Transform {
    let (from, to) = match name {
        "far" => (Vec3::new(-9.0, 5.0, 29.0), Vec3::new(0.0, 5.6, 0.0)),
        "rich" => (spot + Vec3::new(0.6, 0.15, 1.9), spot),
        // The same step of the eye each time: every picture is nearer by the same share.
        w if w.starts_with("walk") => (spot + Vec3::new(0.6, 0.15, 1.9).normalize() * 20.0 * (1.5f32 / 20.0).powf(w[4..].parse::<f32>().unwrap() / (WALK - 1) as f32), spot),
        "touch" => (spot + Vec3::new(0.15, 0.10, 0.50), spot),
        "close" => (Vec3::new(1.2, 4.6, 2.6), Vec3::new(0.2, 4.4, 0.0)),
        "teeth" => (Vec3::new(4.0, 9.2, 6.0), Vec3::new(3.6, 11.0, 0.0)),
        "all" => (Vec3::new(-4.0, 5.5, 14.5), Vec3::new(0.0, 5.8, 0.0)),
        _ => (Vec3::new(-2.8, 5.0, 5.2), Vec3::new(0.0, 5.0, 0.0)),
    };
    Transform::from_translation(from).looking_at(to, Vec3::Y)
}
#[allow(clippy::type_complexity)]
fn drive(mut cmd: Commands, mut t: ResMut<Tour>, plan: Res<Plan>, mut cam: Query<(Entity, &mut Transform), With<Camera3d>>, mut sun: Query<(&mut Transform, &mut DirectionalLight), (With<Sun>, Without<Camera3d>)>, mut sides: Query<(&Side, Option<&Part>, &mut Visibility)>, mut images: ResMut<Assets<Image>>, mut exit: MessageWriter<AppExit>, time: Res<Time<Real>>) {
    // "gap" as a last word on the line draws the moss alone, then with its tufts, then where the tufts are.
    let states: &[&str] = if std::env::args().next_back().is_some_and(|a| a == "gap") { &["painted", "tufts", "where"] } else if timing() { &["before", "painted", "after"] } else if plan.shots[0].0.starts_with("walk") { &["after"] } else { &["before", "after"] };
    let (Ok((eye, mut cam)), Ok((mut at, mut light))) = (cam.single_mut(), sun.single_mut()) else { return };
    let Some((v, l)) = plan.shots.get(t.step / states.len()) else { t.frame += 1; if t.frame > 200 { exit.write(AppExit::Success); } return };
    let state = states[t.step % states.len()];
    if t.frame == 0 {
        *cam = view(v, t.spot);
        for (s, part, mut show) in &mut sides { *show = if match state { "before" | "after" => s.0 == (state == "after"), "painted" => s.0 && part.is_none(), "where" => part.is_some_and(|p| p.moss), _ => s.0 && part.is_none_or(|p| p.moss) } { Visibility::Inherited } else { Visibility::Hidden } }
        if t.step == 0 || (t.step % states.len() == 0 && plan.shots[t.step / states.len() - 1].1 != *l) {
            let (map, dir, color, lux, ev) = if l.ends_with(".hdr") {
                let h = Hdri::load(std::path::Path::new(l)).unwrap();
                let (d, c, s) = h.sun.unwrap_or((Vec3::Y, Color::WHITE, 0.0));
                // Turned so that its sun looks at the cliff.
                let turn = if s > 0.0 { 0.6 - d.x.atan2(d.z) } else { 0.0 };
                (h.cubemap(256, turn), h.sun_dir(turn).unwrap_or(d), c, s, 14.0)
            } else {
                let (height, turn, cloud) = match l.as_str() { "cloud" => (45.0, 40.0, 1.0), "back" => (18.0, 65.0, 0.2), "turned" => (18.0, 30.0, 0.2), "high" => (62.0, -30.0, 0.2), _ => (18.0, -60.0, 0.2) };
                let s = Sky { sun_height: height, sun_turn: turn, cloud, ..default() };
                let (c, lux) = s.sun();
                (s.cubemap(256), s.sun_dir(), c, lux, if cloud == 1.0 { 11.2 } else { 13.6 })
            };
            let map = images.add(map);
            *at = Transform::from_translation(dir).looking_at(Vec3::ZERO, Vec3::Y);
            (light.color, light.illuminance) = (color, lux);
            cmd.entity(eye).remove::<bevy::light::EnvironmentMapLight>().insert((Exposure { ev100: ev }, Skybox { image: Some(map.clone()), brightness: 1000.0, ..default() }, GeneratedEnvironmentMapLight { environment_map: map, intensity: 1000.0, ..default() }));
        }
    }
    t.frame += 1;
    if timing() {
        if t.frame > if t.step < 3 { 200 } else { 60 } { t.times.push(time.delta_secs() * 1000.0) }
        if t.times.len() == 150 {
            t.times.sort_by(f32::total_cmp);
            println!("{v} {l} {state}: {:.2} ms (middle half {:.2} to {:.2}), {} draw calls", t.times[75], t.times[37], t.times[112], CALLS.load(std::sync::atomic::Ordering::Relaxed));
            t.times.clear();
            (t.step, t.frame) = (t.step + 1, 0);
        }
        return;
    }
    // Shaders compile and pictures load during the first frames.
    let wait = if t.step < 2 { 200 } else { 40 };
    if t.frame == wait {
        let light = std::path::Path::new(l).file_stem().unwrap().to_string_lossy().to_string();
        cmd.spawn(Screenshot::image(t.target.clone())).observe(save_to_disk(format!("{}/{}_{v}_{light}_{}.png", plan.folder, plan.name, state)));
    }
    if t.frame >= wait + 8 { t.step += 1; t.frame = 0; }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many meshes cast a shadow, and how many the camera sees, at each distance. Both sides of every switch and the middle of it.
    fn at_each_distance(look: &Look, ends: &[f32], own: bool) -> Vec<(f32, usize, usize)> {
        let mut world = World::new();
        plant(&mut world.commands(), look, ends, Transform::default(), own);
        world.flush();
        let parts: Vec<_> = world.query::<(&VisibilityRange, Option<&RenderLayers>, Has<NotShadowCaster>)>().iter(&world).map(|(r, l, quiet)| (r.start_margin.start, r.end_margin.end, l.cloned().unwrap_or_default(), quiet)).collect();
        // The lights of the scene see the layer of the shadows as well, the camera does not.
        let (lamp, eye) = (RenderLayers::from_layers(&[0, SHADOW_ONLY]), RenderLayers::default());
        let steps = ends.iter().flat_map(|e| [e * 0.99, e * 1.01, e * 1.07, e * 1.14, e * 1.16]);
        std::iter::once(0.1).chain(steps).map(|d| {
            let here = || parts.iter().filter(move |p| d >= p.0 && d < p.1);
            (d, here().filter(|p| !p.3 && p.2.intersects(&lamp)).count(), here().filter(|p| p.2.intersects(&eye)).count())
        }).collect()
    }
    #[test]
    fn one_mesh_casts_the_shadow_at_every_distance() {
        let (mesh, paint) = (|| Some(Handle::<Mesh>::default()), || Paint::Ok(Handle::default()));
        let fern = Look { levels: vec![mesh(), mesh(), mesh(), mesh()], shadow: mesh(), full: paint(), light: None };
        let tuft = Look { levels: vec![mesh(), mesh()], shadow: None, full: paint(), light: Some(paint()) };
        for (name, look, ends) in [("fern", &fern, vec![1.5, 4.0, 9.0, 40.0]), ("tuft", &tuft, vec![1.3, 8.5])] {
            for scale in [0.5, 1.0] {
                let ends: Vec<f32> = ends.iter().map(|e| e * scale).collect();
                let gone = ends.last().unwrap() * 1.15;
                for (d, casting, seen) in at_each_distance(look, &ends, false) {
                    assert_eq!(casting, (d < gone) as usize, "{name} of scale {scale}: {casting} shadows at {d} m");
                    assert_eq!(seen > 0, d < gone, "{name} of scale {scale}: {seen} levels at {d} m");
                }
            }
        }
        // The check can fail: with their own shadows two tufts cast while the levels switch.
        assert!(at_each_distance(&tuft, &[1.3, 8.5], true).iter().any(|t| t.1 == 2));
    }
}
