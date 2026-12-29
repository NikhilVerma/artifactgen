//! What only a graphics card can answer: `cargo test --release -p bevy_artifactgen --test graphics_card -- --ignored`
//! Run it for this package alone. Others switch on parts of Bevy that take a texture more.
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::camera::{CameraMainTextureUsages, Hdr, RenderTarget};
use bevy::light::{GeneratedEnvironmentMapLight, ShadowFilteringMethod};
use bevy::pbr::{ContactShadows, ScreenSpaceAmbientOcclusion};
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages, WgpuLimits};
use bevy::render::settings::{WgpuFeatures, WgpuSettings};
use bevy::render::view::screenshot::{Screenshot, ScreenshotCaptured};
use bevy_artifactgen::artifactgen::{cover::*, rock::*, skin::*, thing::Thing, tree::*};
use bevy_artifactgen::*;

const THINGS: [&str; 5] = ["settled rock", "grass", "near tree", "far tree", "laid wall"];
#[derive(Resource)]
struct Target(Handle<Image>);

#[allow(clippy::too_many_arguments)]
fn setup(mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut stones: ResMut<Assets<StoneMaterial>>, mut leaves: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut laid: ResMut<Assets<LaidMaterial>>, mut images: ResMut<Assets<Image>>) {
    let mut picture = Image::new_target_texture(1000, 200, TextureFormat::Rgba8UnormSrgb, None);
    picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    let picture = images.add(picture);
    let sky = images.add(sky::Sky { sun_height: 40.0, sun_turn: 0.0, cloud: 0.3, haze: 0.3, horizon: 0.6, seed: 1 }.cubemap(64));
    cmd.spawn((
        Camera3d::default(),
        Camera { clear_color: Color::srgb(1.0, 0.0, 1.0).into(), ..default() },
        (Hdr, Msaa::Off, CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING), TemporalAntiAliasing::default(), ShadowFilteringMethod::Temporal, ContactShadows::default(), ScreenSpaceAmbientOcclusion::default(), DistanceFog::default()),
        GeneratedEnvironmentMapLight { environment_map: sky, intensity: 1000.0, ..default() },
        Projection::from(OrthographicProjection { scaling_mode: bevy::camera::ScalingMode::Fixed { width: 10.0, height: 2.0 }, ..OrthographicProjection::default_3d() }),
        RenderTarget::Image(picture.clone().into()),
        Transform::from_xyz(0.0, 1.0, 10.0).looking_at(Vec3::Y, Vec3::Y),
    ));
    cmd.insert_resource(Target(picture));
    cmd.spawn((DirectionalLight { shadow_maps_enabled: true, contact_shadows_enabled: true, ..default() }, Transform::from_xyz(1.0, 2.0, 3.0).looking_at(Vec3::ZERO, Vec3::Y)));
    let at = |i: f32| Transform::from_xyz(i * 2.0 - 4.0, 0.0, 0.0);

    let rock = generate(&RockParams { sim_resolution: 48, mesh_resolution: 48, texture_size: 256, lods: 1, ..RockParams::fit(RockKind::Granite, bevy_artifactgen::artifactgen::glam::Vec3::splat(1.6), 1).unwrap() }).unwrap();
    let soil = images.add(to_image(&rock.lods[0].tex.albedo, true));
    let grain = upload_detail(&generate_detail(RockKind::Granite, 1, 256), &mut images);
    let h = upload_stone(&rock, &Place { texture: Some((soil, 1.0)), ..default() }, Some(&grain), &mut meshes, &mut stones, &mut images);
    spawn_rock(&mut cmd, &h, at(0.0).with_translation(Vec3::new(-4.0, 1.0, 0.0)), 1.0);

    let h = upload_cover(&generate_cover(&CoverParams { species: Species::Clover, variants: 1, ..default() }), &mut meshes, &mut leaves, &mut images);
    for i in 0..200 { spawn_cover(&mut cmd, &h, 0, at(1.0).with_translation(Vec3::new(-2.5 + (i % 20) as f32 * 0.05, 0.6 + (i / 20) as f32 * 0.08, 0.0)), 100.0); }

    let oak = Thing::Tree(TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Oak, 6.0, 1) }).bake();
    let h = upload_thing(&oak, &mut meshes, &mut leaves, &mut far, &mut images);
    spawn_thing(&mut cmd, &h, at(2.0).with_scale(Vec3::splat(0.3)), 1000.0);
    spawn_thing(&mut cmd, &h, at(3.0).with_scale(Vec3::splat(0.3)), 0.01);

    let p = SheetParams { material: bevy_artifactgen::artifactgen::skin::Material::Masonry(Masonry::of(Style::Rubble, RockKind::Limestone)), metres: bevy_artifactgen::artifactgen::glam::Vec2::splat(4.0), texture_size: 256, ..default() };
    let wall = p.spread(bevy_artifactgen::artifactgen::glam::Vec2::new(8.0, 8.0), 256).unwrap();
    cmd.spawn((Mesh3d(meshes.add(Cuboid::new(1.6, 1.6, 0.4))), MeshMaterial3d(upload_laid(&wall, Across::Box(Vec3::new(-0.8, -0.8, 0.2)), &mut laid, &mut images)), at(4.0).with_translation(Vec3::new(4.0, 1.0, 0.0))));
}
/// An app without a window, on a device with this many textures in a shader.
fn app(most: u32) -> App {
    let mut app = App::new();
    let limits = WgpuLimits { max_sampled_textures_per_shader_stage: most, max_samplers_per_shader_stage: 16, ..WgpuLimits::unlimited() };
    let lists = WgpuFeatures::TEXTURE_BINDING_ARRAY | WgpuFeatures::BUFFER_BINDING_ARRAY | WgpuFeatures::PARTIALLY_BOUND_BINDING_ARRAY | WgpuFeatures::SAMPLED_TEXTURE_AND_STORAGE_BUFFER_ARRAY_NON_UNIFORM_INDEXING;
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin { primary_window: None, exit_condition: bevy::window::ExitCondition::DontExit, ..default() })
            .set(bevy::render::RenderPlugin { render_creation: WgpuSettings { constrained_limits: Some(limits), disabled_features: Some(lists), ..default() }.into(), synchronous_pipeline_compilation: true, ..default() })
            .disable::<bevy::log::LogPlugin>()
            .disable::<bevy::winit::WinitPlugin>(),
    );
    app.add_plugins((CoverPlugin, StonePlugin, LaidPlugin));
    app
}
struct Photo(Vec<[u8; 3]>, usize);
#[derive(Resource)]
struct Shot(Image);
/// What the target shows after some frames, or nothing if the device refused.
fn photo(app: App) -> Option<Photo> {
    let rgb = shot(app)?.try_into_dynamic().unwrap().to_rgb8();
    Some(Photo(rgb.pixels().map(|p| p.0).collect(), rgb.width() as usize))
}
fn shot(mut app: App) -> Option<Image> {
    while app.plugins_state() != bevy::app::PluginsState::Ready { std::thread::sleep(std::time::Duration::from_millis(5)) }
    app.finish();
    app.cleanup();
    for frame in 0..400 {
        app.update();
        if app.should_exit().is_some() { return None }
        if frame == 60 {
            let t = app.world().resource::<Target>().0.clone();
            app.world_mut().spawn(Screenshot::image(t)).observe(|shot: On<ScreenshotCaptured>, mut cmd: Commands| {
                cmd.insert_resource(Shot(shot.image.clone()));
            });
        }
        if let Some(p) = app.world_mut().remove_resource::<Shot>() { return Some(p.0) }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("no picture came back")
}
/// WebGPU promises 16 textures in one shader, and Bevy uses most of them. This draws every material on a device that has no more,
/// with all that the web playground turns on. Says for each if it is in the picture.
fn draw(most: u32) -> Option<Vec<bool>> {
    let mut app = app(most);
    app.add_systems(Startup, setup);
    let p = photo(app)?;
    // Where nothing was drawn it is still pink.
    let drawn = |i: usize| p.0.iter().enumerate().filter(|(k, c)| k % p.1 / 200 == i && !(c[0] > 150 && c[2] > 150 && c[1] < 90)).count();
    Some((0..5).map(|i| drawn(i) > 3000).collect())
}
#[test]
#[ignore = "needs a graphics card"]
fn every_material_draws_with_sixteen_textures() {
    let seen = draw(16).expect("a device with 16 textures refused a material");
    for (name, seen) in THINGS.iter().zip(seen) { assert!(seen, "the {name} is missing") }
    // One less must fail. If it does not, the limit was never asked for and the test above says nothing.
    assert!(draw(15).is_none(), "15 textures are enough now: lower the number in this test");
}

/// A sun: where it stands, how far its shadow maps reach (0: it has none), and whether a wall hides the tree from it.
type Sun = (Vec3, f32, bool);
/// An oak 70 m away under these suns. `quality` 1000 draws the near mesh, 1 the far picture.
fn oak_at_70_m(suns: &[Sun], quality: f32) -> Vec<f32> {
    let suns = suns.to_vec();
    let mut app = app(16);
    app.add_systems(Startup, move |mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut plain: ResMut<Assets<StandardMaterial>>, mut leaves: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>| {
        let mut picture = Image::new_target_texture(300, 300, TextureFormat::Rgba8UnormSrgb, None);
        picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = images.add(picture);
        cmd.spawn((Camera3d::default(), Msaa::Off, bevy::core_pipeline::prepass::DepthPrepass, Projection::from(PerspectiveProjection { fov: 0.12, ..default() }), RenderTarget::Image(picture.clone().into()), Transform::from_xyz(0.0, 3.0, 70.0).looking_at(Vec3::Y * 3.0, Vec3::Y)));
        cmd.insert_resource(Target(picture));
        for (from, range, wall) in &suns {
            cmd.spawn((DirectionalLight { shadow_maps_enabled: *range > 0.0, ..default() }, bevy::light::CascadeShadowConfigBuilder { maximum_distance: range.max(1.0), ..default() }.build(), Transform::from_translation(*from).looking_at(Vec3::ZERO, Vec3::Z)));
            // Outside the picture.
            if *wall { cmd.spawn((Mesh3d(meshes.add(Cuboid::new(14.0, 14.0, 1.0))), MeshMaterial3d(plain.add(StandardMaterial::default())), Transform::from_translation(Vec3::Y * 3.0 + from.normalize() * 16.0).looking_at(Vec3::Y * 3.0, Vec3::Z))); }
        }
        let oak = Thing::Tree(TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Oak, 6.0, 1) }).bake();
        let h = upload_thing(&oak, &mut meshes, &mut leaves, &mut far, &mut images);
        spawn_thing(&mut cmd, &h, Transform::default(), quality);
    });
    app.insert_resource(Wind { strength: 0.0, ..default() });
    photo(app).expect("the device refused").0.iter().map(|c| c.iter().map(|v| *v as f32).sum()).collect()
}
const LEFT: Vec3 = Vec3::new(-3.0, 2.0, 1.0);
const RIGHT: Vec3 = Vec3::new(3.0, 2.0, 1.0);
/// Mean over the places `which` picks.
fn mean(p: &[f32], which: &[bool]) -> f32 {
    p.iter().zip(which).filter(|x| *x.1).map(|x| x.0).sum::<f32>() / which.iter().filter(|w| **w).count().max(1) as f32
}
/// The oak past the maps of its suns, against maps that reach it. Lit and shaded places are taken apart, so a crown that is dark all
/// over, or on the wrong side, fails.
fn keeps_its_shade(what: &str, quality: f32, short: &[Sun]) {
    let bare = oak_at_70_m(&short.iter().map(|s| if s.1 < 87.0 { (s.0, 0.0, s.2) } else { *s }).collect::<Vec<_>>(), quality);
    let own = oak_at_70_m(short, quality);
    let maps = oak_at_70_m(&short.iter().map(|s| (s.0, 150.0, s.2)).collect::<Vec<_>>(), quality);
    let shaded: Vec<bool> = bare.iter().zip(&maps).map(|(b, m)| b - m > 45.0).collect();
    // The corner shows what lies behind the tree.
    let lit: Vec<bool> = bare.iter().zip(&maps).map(|(b, m)| (b - bare[0]).abs() > 12.0 && (b - m).abs() < 10.0).collect();
    let count = |w: &[bool]| w.iter().filter(|x| **x).count();
    let (dark, light) = (mean(&bare, &shaded) - mean(&maps, &shaded), mean(&bare, &lit) - mean(&own, &lit));
    let kept = (mean(&bare, &shaded) - mean(&own, &shaded)) / dark;
    println!("{what}: {} shaded places keep {kept:.2} of their shade, {} lit ones lose {:.2} of it", count(&shaded), count(&lit), light / dark);
    assert!(count(&shaded) > 1000 && count(&lit) > 1000, "{what}: the maps shade {} places and leave {} lit, too few to tell", count(&shaded), count(&lit));
    assert!((0.5..1.3).contains(&kept), "{what}: shaded places keep {kept:.2} of their shade");
    assert!(light / dark < 0.45 && light / dark < kept * 0.6, "{what}: lit places lose {:.2}", light / dark);
}
#[test]
#[ignore = "needs a graphics card"]
fn past_the_shadow_maps_a_near_tree_keeps_its_shade() {
    keeps_its_shade("one sun", 1000.0, &[(LEFT, 40.0, false)]);
    keeps_its_shade("two suns", 1000.0, &[(LEFT, 40.0, false), (RIGHT, 40.0, false)]);
    // Whichever comes first.
    keeps_its_shade("the first past its maps", 1000.0, &[(LEFT, 40.0, false), (RIGHT, 150.0, false)]);
    keeps_its_shade("the second past its maps", 1000.0, &[(RIGHT, 150.0, false), (LEFT, 40.0, false)]);
}
#[test]
#[ignore = "needs a graphics card"]
fn past_the_shadow_maps_a_far_tree_keeps_its_shade() {
    keeps_its_shade("far picture, one sun", 1.0, &[(LEFT, 40.0, false)]);
    // Maps that end at 80 m fade over from 64 m on.
    keeps_its_shade("far picture, in the fade", 1.0, &[(LEFT, 80.0, false)]);
}
#[test]
#[ignore = "needs a graphics card"]
fn our_shade_only_ever_takes_light_away() {
    for quality in [1000.0, 1.0] {
        // In the fade a wall's shadow stays as dark as with maps that reach far.
        let (fade, maps, open) = (oak_at_70_m(&[(LEFT, 80.0, true)], quality), oak_at_70_m(&[(LEFT, 150.0, true)], quality), oak_at_70_m(&[(LEFT, 150.0, false)], quality));
        let sunny: Vec<bool> = open.iter().map(|o| o - open[0] > 60.0).collect();
        assert!(sunny.iter().filter(|s| **s).count() > 2000 && mean(&maps, &sunny) < mean(&open, &sunny) * 0.5, "the wall shades nothing: {} to {}", mean(&open, &sunny), mean(&maps, &sunny));
        let brighter = fade.iter().zip(&maps).filter(|(f, m)| **f > **m + 12.0).count();
        println!("quality {quality}: {brighter} places brighter in the fade than in the wall's shadow");
        assert!(brighter < 90, "quality {quality}: {brighter} places got sunlight back behind a wall");
        // A sun below the ground: nobody drew the tree from below, so it takes nothing.
        let under = Vec3::new(-3.0, -1.0, 1.0);
        let (none, own) = (oak_at_70_m(&[(under, 0.0, false)], quality), oak_at_70_m(&[(under, 40.0, false)], quality));
        let changed = none.iter().zip(&own).filter(|(a, b)| (*a - *b).abs() > 24.0).count();
        assert!(changed < 20, "quality {quality}: a sun below the ground changed {changed} places");
    }
}

/// A flat square of 2 m that faces one axis, seen from 2 m, with a grain that is one even slope over 4 m along U or V.
/// `normal`: what its corners say, `lights`: where the light comes from, in the world. Brightness of 100 x 100 pixels.
fn slope(axis: usize, along_v: bool, normal: Vec3, light: Vec3, host: Option<[u8; 2]>) -> Vec<f32> {
    use bevy_artifactgen::artifactgen::{MeshData, PbrTextures, Tex, TexKind, glam};
    const N: usize = 64;
    // Height rises along the picture. Colour shows the height, and the normal is made the way `generate_detail` makes its own.
    let fill = |f: &dyn Fn(usize, usize) -> [u8; 4], kind| Tex::new(N as u32, N as u32, kind, (0..N * N).flat_map(|o| f(o % N, o / N)).collect());
    let tilt = if along_v { [128, 55, 230, 255] } else { [55, 128, 230, 255] };
    let shade = |x: usize, y: usize| { let c = 60 + if along_v { y } else { x } as u8 * 2; [c, c, c, 255] };
    let grain = Detail { tex: PbrTextures { albedo: fill(&shade, TexKind::Color), normal: fill(&|_, _| tilt, TexKind::Normal), orm: fill(&|_, _| [128, 128, 0, 255], TexKind::Linear) }, metres: 4.0 };
    let half = |x: usize| host.map_or(180, |h| h[(x >= N / 2) as usize]);
    let sheet = PbrTextures { albedo: fill(&|x, _| [half(x), half(x), half(x), 255], TexKind::Color), normal: fill(&|_, _| [128, 128, 255, 255], TexKind::Normal), orm: fill(&|_, _| [255, 255, 0, 255], TexKind::Linear) };
    let mask = fill(&|_, _| [0, 0, 0, if host.is_some() { 255 } else { 0 }], TexKind::Linear);
    // Right and up of the square as the camera sees it. It lies in 0 to 2 m of the world, so no repeat of the grain ends on it.
    let (out, right, up) = [(Vec3::X, Vec3::NEG_Z, Vec3::Y), (Vec3::Y, Vec3::X, Vec3::NEG_Z), (Vec3::Z, Vec3::X, Vec3::Y)][axis];
    let mid = Vec3::splat(1.0);
    let mut m = MeshData::default();
    for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
        let p = mid + right * x + up * y;
        m.push(glam::Vec3::from_array(p.to_array()), glam::Vec3::from_array(normal.to_array()), glam::Vec2::new(x * 0.5 + 0.5, 0.5 - y * 0.5), glam::Vec4::new(1.0, 0.0, 0.0, 1.0), glam::Vec2::ONE);
    }
    m.idx.extend([0, 1, 2, 0, 2, 3]);
    let mut app = app(16);
    app.add_systems(Startup, move |mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut stones: ResMut<Assets<StoneMaterial>>, mut images: ResMut<Assets<Image>>| {
        let mut picture = Image::new_target_texture(100, 100, TextureFormat::Rgba8UnormSrgb, None);
        picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = images.add(picture);
        cmd.spawn((Camera3d::default(), Msaa::Off, bevy::core_pipeline::tonemapping::Tonemapping::None, Projection::from(OrthographicProjection { scaling_mode: bevy::camera::ScalingMode::Fixed { width: 2.0, height: 2.0 }, ..OrthographicProjection::default_3d() }), RenderTarget::Image(picture.clone().into()), Transform::from_translation(mid + out * 2.0).looking_at(mid, up)));
        cmd.insert_resource(Target(picture));
        cmd.spawn((DirectionalLight { illuminance: 4000.0, ..default() }, Transform::from_translation(light).looking_at(Vec3::ZERO, Vec3::new(0.3, 1.0, 0.2))));
        let detail = upload_detail(&grain, &mut images);
        let stone = upload_grained(&sheet, &mask, &detail, 100.0, 5.0, &mut stones, &mut images);
        cmd.spawn((Mesh3d(meshes.add(to_mesh(&m, false))), MeshMaterial3d(stone)));
    });
    photo(app).expect("the device refused").0.iter().map(|p| (p[1] as f32 / 255.0).powf(2.2)).collect()
}
/// How much brighter the right and the upper half are, as a share.
fn rises(p: &[f32]) -> [f32; 2] {
    let half = |f: &dyn Fn(usize) -> bool| p.iter().enumerate().filter(|(o, _)| f(*o)).map(|(_, v)| *v).sum::<f32>();
    let (r, l, u, d) = (half(&|o| o % 100 >= 50), half(&|o| o % 100 < 50), half(&|o| o < 5000), half(&|o| o >= 5000));
    [(r - l) / (r + l), (u - d) / (u + d)]
}
/// The grain of a cliff lies on every side of it. Where its colour says that it rises, its light has to say so too.
#[test]
#[ignore = "needs a graphics card"]
fn grain_lies_right_on_all_three_sides() {
    const SIDES: [(Vec3, Vec3, Vec3); 3] = [(Vec3::X, Vec3::NEG_Z, Vec3::Y), (Vec3::Y, Vec3::X, Vec3::NEG_Z), (Vec3::Z, Vec3::X, Vec3::Y)];
    let mut wrong = vec![];
    for (axis, (out, right, up)) in SIDES.into_iter().enumerate() {
        for along_v in [false, true] {
            // Every corner of a sheet says +Z, on a shelf as well. The grain still has to be seen there, in the direction it has.
            let shown = rises(&slope(axis, along_v, Vec3::Z, Vec3::ONE, None));
            let way = shown[along_v as usize];
            println!("side {axis}, along V {along_v}: colour rises {shown:.3?}");
            if way.abs() < 0.08 || shown[1 - along_v as usize].abs() > 0.02 { wrong.push(format!("side {axis}, along V {along_v}: the grain is stretched, {shown:.3?}")) }
            // Lit from where it rises to, a slope is darker than lit from the other end.
            let true_way = rises(&slope(axis, along_v, out, out, None))[along_v as usize];
            let to = [right, up][along_v as usize] * true_way.signum();
            let light = |l: Vec3| slope(axis, along_v, out, l, None).iter().sum::<f32>();
            let (from_top, from_foot) = (light(out + to * 0.8), light(out - to * 0.8));
            println!("  lit from the high end {from_top:.0}, from the low end {from_foot:.0}");
            if from_foot < from_top * 1.1 { wrong.push(format!("side {axis}, along V {along_v}: the bumps are inside out")) }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
/// The picture of a cliff ends at its rim. Its left rim must not take colour from the right one.
#[test]
#[ignore = "needs a graphics card"]
fn a_cliff_does_not_wrap_round() {
    let p = slope(2, false, Vec3::Z, Vec3::Z, Some([10, 250]));
    let column = |x: usize| (0..100).map(|y| p[y * 100 + x]).sum::<f32>() / 100.0;
    println!("left rim {:.4}, beside it {:.4}, right rim {:.4}, beside it {:.4}", column(0), column(20), column(99), column(80));
    assert!((column(0) - column(20)).abs() < 0.02 && (column(99) / column(80) - 1.0).abs() < 0.03);
}

/// White leaves of a near oak in linear light: suns of 1000 lux with maps that reach them, light from all sides, a roof over the tree.
#[derive(Clone, Default)]
struct White { suns: Vec<Vec3>, around: f32, roof: bool, open: bool }
/// What 1000 lux on a white, dull surface look like through this camera.
const FULL: f32 = 1000.0 / std::f32::consts::PI / (1.2 * 831.7);
fn white_oak(w: White) -> Vec<f32> {
    let mut app = app(16);
    app.insert_resource(bevy::light::GlobalAmbientLight { brightness: w.around, ..default() });
    app.insert_resource(Wind { strength: 0.0, ..default() });
    app.add_systems(Startup, move |mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut plain: ResMut<Assets<StandardMaterial>>, mut leaves: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>| {
        let mut picture = Image::new_target_texture(300, 300, TextureFormat::Rgba8UnormSrgb, None);
        picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = images.add(picture);
        cmd.spawn((Camera3d::default(), Camera { clear_color: Color::BLACK.into(), ..default() }, Msaa::Off, bevy::core_pipeline::prepass::DepthPrepass, bevy::core_pipeline::tonemapping::Tonemapping::None, bevy::camera::Exposure { ev100: 9.7 }, Projection::from(PerspectiveProjection { fov: 0.12, ..default() }), RenderTarget::Image(picture.clone().into()), Transform::from_xyz(0.0, 3.0, 70.0).looking_at(Vec3::Y * 3.0, Vec3::Y)));
        cmd.insert_resource(Target(picture));
        for from in &w.suns {
            cmd.spawn((DirectionalLight { shadow_maps_enabled: true, illuminance: 1000.0, ..default() }, bevy::light::CascadeShadowConfigBuilder { maximum_distance: 150.0, ..default() }.build(), Transform::from_translation(*from).looking_at(Vec3::ZERO, Vec3::Z)));
        }
        if w.roof { cmd.spawn((Mesh3d(meshes.add(Cuboid::new(60.0, 1.0, 30.0))), MeshMaterial3d(plain.add(StandardMaterial::default())), Transform::from_xyz(0.0, 12.0, 0.0))); }
        let oak = Thing::Tree(TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Oak, 6.0, 1) }).bake();
        let h = upload_thing(&oak, &mut meshes, &mut leaves, &mut far, &mut images);
        for (_, m) in leaves.iter_mut() { m.base.reflectance = 0.0 }
        // Every leaf texel white; its cut-out stays.
        for i in leaves.iter().filter_map(|m| m.1.base.base_color_texture.clone()).collect::<std::collections::HashSet<_>>() {
            let mut i = images.get_mut(&i).unwrap();
            assert_eq!(i.texture_descriptor.format, TextureFormat::Rgba8UnormSrgb, "a packed texture cannot be painted white");
            i.data.as_mut().unwrap().chunks_exact_mut(4).for_each(|t| t[..3].fill(255));
        }
        if w.open { for (_, m) in meshes.iter_mut() { m.remove_attribute(Mesh::ATTRIBUTE_UV_1); } }
        spawn_thing(&mut cmd, &h, Transform::default(), 1000.0);
    });
    photo(app).expect("the device refused").0.iter().map(|c| { let v = c[1] as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).collect()
}
#[test]
#[ignore = "needs a graphics card"]
fn leaves_pass_on_light_but_never_make_any() {
    let near = White::default();
    let top = |p: &[f32]| p.iter().copied().fold(0.0, f32::max);
    // White leaves, no light: black.
    assert_eq!(top(&white_oak(near.clone())), 0.0, "leaves shine under a black sky");
    // White leaves under an even sky: never brighter than a leaf that nothing hides.
    let (crown, lone) = (white_oak(White { around: 400.0, ..near.clone() }), white_oak(White { around: 400.0, open: true, ..near.clone() }));
    let over = crown.iter().zip(&lone).filter(|(c, l)| **c > **l + 0.01).count();
    println!("even sky: crown {:.3}, lone leaves {:.3}, {over} places over", crown.iter().sum::<f32>() / 9e4, lone.iter().sum::<f32>() / 9e4);
    assert!(top(&lone) > 0.05 && top(&lone) < 0.99 && over == 0, "{over} places are brighter than the open sky makes them");
    // A closed roof: the suns above it change nothing.
    let sums = |p: &[f32]| p.iter().sum::<f32>();
    let high = [Vec3::new(-0.3, 2.0, 0.1), Vec3::new(0.4, 2.0, 0.1)];
    let (roofed, free) = (white_oak(White { suns: high.to_vec(), roof: true, ..near.clone() }), white_oak(White { suns: high.to_vec(), ..near.clone() }));
    println!("roof: {:.4} of the light in the open", sums(&roofed) / sums(&free));
    assert!(sums(&free) > 500.0 && sums(&roofed) < 0.005 * sums(&free), "light leaks through the roof: {:.4}", sums(&roofed) / sums(&free));
    // Two suns give what each gives alone, and no leaf in a crown gets more of one than a leaf without neighbours.
    let [a, b, both] = [vec![LEFT], vec![RIGHT], vec![LEFT, RIGHT]].map(|suns| white_oak(White { suns, ..near.clone() }));
    let off = a.iter().zip(&b).zip(&both).filter(|((a, b), t)| **t < 0.98 && (**a + **b - **t).abs() > 0.03).count();
    // Bevy's dull surfaces give back more than a plain white wall where the light grazes them. Leaves without neighbours show how much.
    let alone = [LEFT, RIGHT].map(|s| top(&white_oak(White { suns: vec![s], open: true, ..near.clone() }))).into_iter().fold(0.0, f32::max);
    let most = top(&a).max(top(&b));
    println!("suns: {:.3} + {:.3} = {:.3}, {off} places off; brightest {most:.3}, leaves without neighbours {alone:.3}, a white wall facing the sun {FULL:.3}", sums(&a) / 9e4, sums(&b) / 9e4, sums(&both) / 9e4);
    assert!(off < 50, "{off} places do not add up");
    assert!(most <= alone + 0.01, "a leaf gives back more than it gets");
}

/// One upright card, 2 m wide, of a known colour that sees a known share of the sky.
#[derive(Clone, Copy)]
struct Card { made: Made, open: f32, rubbed: u8, through: u8, sky_map: bool, wall: bool }
#[derive(Clone, Copy, PartialEq)]
enum Made { Leaf, Wood, FarLeaf, FarWood, Bevy }
const TINT: [u8; 3] = [230, 160, 90];
/// The middle of the card in linear light, all three colours.
fn card(c: Card) -> Vec<[f32; 3]> {
    use bevy_artifactgen::artifactgen::{glam, mesh::*, thing::*};
    let mut app = app(16);
    app.insert_resource(bevy::light::GlobalAmbientLight { brightness: if c.sky_map { 0.0 } else { 400.0 }, ..default() });
    app.insert_resource(Wind { strength: 0.0, ..default() });
    app.add_systems(Startup, move |mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut plain: ResMut<Assets<StandardMaterial>>, mut leaves: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>| {
        let mut picture = Image::new_target_texture(200, 200, TextureFormat::Rgba16Float, None);
        picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = images.add(picture);
        let mut cam = cmd.spawn((Camera3d::default(), Hdr, Msaa::Off, bevy::core_pipeline::prepass::DepthPrepass, bevy::core_pipeline::tonemapping::Tonemapping::None, bevy::core_pipeline::tonemapping::DebandDither::Disabled, bevy::camera::Exposure { ev100: 9.7 }, Projection::from(PerspectiveProjection { fov: 0.2, ..default() }), RenderTarget::Image(picture.clone().into()), Transform::from_xyz(0.0, 1.0, 10.0).looking_at(Vec3::Y, Vec3::Y)));
        if c.sky_map {
            let sky = images.add(sky::Sky { sun_height: 40.0, sun_turn: 0.0, cloud: 0.3, haze: 0.3, horizon: 0.6, seed: 1 }.cubemap(64));
            cam.insert(GeneratedEnvironmentMapLight { environment_map: sky, intensity: 1000.0, ..default() });
        }
        if c.wall {
            cam.insert(ScreenSpaceAmbientOcclusion::default());
            // A black wall at its side. It is there without the engine's occlusion too, but then it changes nothing on the card.
            cmd.spawn((Mesh3d(meshes.add(Cuboid::new(0.5, 6.0, 2.0))), MeshMaterial3d(plain.add(StandardMaterial { base_color: Color::BLACK, reflectance: 0.0, ..default() })), Transform::from_xyz(0.85, 1.0, 1.0)));
        }
        cmd.insert_resource(Target(picture));

        let leafy = matches!(c.made, Made::Leaf | Made::FarLeaf);
        let fill = |t: [u8; 4]| t.repeat(64 * 64);
        let mut color = fill([TINT[0], TINT[1], TINT[2], 255]);
        // A cut-out picture has a hole somewhere. The card does not show it.
        if leafy { for t in color[..64 * 4 * 4].chunks_exact_mut(4) { t[3] = 0 } }
        let tex = PbrTextures { albedo: Tex::new(64, 64, TexKind::Color, color), normal: Tex::new(64, 64, TexKind::Normal, fill([128, 128, 255, 255])), orm: Tex::new(64, 64, TexKind::Linear, fill([c.rubbed, 255, 0, c.through])) };
        let mut mesh = MeshData::default();
        for (x, y) in [(-1.0, 0.0), (1.0, 0.0), (1.0, 2.0), (-1.0, 2.0)] {
            mesh.push(glam::Vec3::new(x, y, 0.0), glam::Vec3::Z, glam::Vec2::new(0.5 + x * 0.2, 0.7 - y * 0.2), glam::Vec4::new(1.0, 0.0, 0.0, 1.0), glam::Vec2::new(0.0, c.open));
        }
        mesh.idx = vec![0, 1, 2, 0, 2, 3];
        if c.made == Made::Bevy {
            let m = StandardMaterial { reflectance: 0.0, ..to_material(&tex, &mut images, true) };
            cmd.spawn((Mesh3d(meshes.add(to_mesh(&mesh, false))), MeshMaterial3d(plain.add(m))));
            return;
        }
        let turning = matches!(c.made, Made::FarLeaf | Made::FarWood).then(|| Turning::draw(&[(&mesh, &tex)], 1024, 0.0, 1.0));
        let part = Part { name: "card".into(), at: glam::Vec3::ZERO, levels: vec![Level { mesh, tex: 0, until: 1e4 }], leafy, swings: 0.001 };
        let h = upload_thing(&Baked { parts: vec![part], tex: vec![tex], turning, ms: 0.0 }, &mut meshes, &mut leaves, &mut far, &mut images);
        for (_, m) in leaves.iter_mut() { m.base.reflectance = 0.0 }
        for (_, m) in far.iter_mut() { m.base.reflectance = 0.0 }
        spawn_thing(&mut cmd, &h, Transform::default(), 1.0);
    });
    let image = shot(app).expect("the device refused");
    let v: Vec<f32> = image.data.as_ref().unwrap().chunks_exact(2).map(|b| half::f16::from_le_bytes([b[0], b[1]]).to_f32()).collect();
    assert_eq!(v.len(), 200 * 200 * 4);
    // The card fills the picture. Its wall, if it has one, stands right of this.
    (60..140).flat_map(|y| (40..120).map(move |x| (y * 200 + x) * 4)).map(|i| [v[i], v[i + 1], v[i + 2]]).collect()
}
/// A place in a crown that sees the share `v` of the sky gets `v / (1 - w (1 - v))` of its light: `w` is the leaf's colour, and what a
/// leaf does not bounce it lets through. Wood gets `v`. And beside a wall the engine's own occlusion counts, for both.
#[test]
#[ignore = "needs a graphics card"]
fn leaves_bounce_sky_light_and_wood_and_walls_do_not() {
    let linear = TINT.map(|c| ((c as f32 / 255.0 + 0.055) / 1.055).powf(2.4));
    let bounced = |v: f32| linear.map(|w| v / (1.0 - w * (1.0 - v)));
    let mean = |p: &[[f32; 3]]| std::array::from_fn::<f32, 3, _>(|k| p.iter().map(|p| p[k]).sum::<f32>() / p.len() as f32);
    let mut wrong = vec![];
    let mut check = |name: String, got: [f32; 3], want: [f32; 3]| {
        println!("{name}: {got:.3?}, should be {want:.3?}");
        if (0..3).any(|k| (got[k] - want[k]).abs() > 0.015) { wrong.push(name) }
    };
    for sky_map in [false, true] {
        for made in [Made::Leaf, Made::FarLeaf, Made::Wood, Made::FarWood] {
            let leaf = matches!(made, Made::Leaf | Made::FarLeaf);
            let c = Card { made, open: 1.0, rubbed: 255, through: if leaf { 128 } else { 0 }, sky_map, wall: false };
            let open = mean(&card(c));
            assert!(open.iter().all(|v| *v > 0.005), "the card is black: {open:?}");
            for v in [0.4, 0.0] {
                let seen = mean(&card(Card { open: v, ..c }));
                check(format!("{} {}, {v} open, {}", if matches!(made, Made::Leaf | Made::Wood) { "near" } else { "far" }, if leaf { "leaf" } else { "wood" }, if sky_map { "sky map" } else { "even light" }), std::array::from_fn(|k| seen[k] / open[k]), if leaf { bounced(v) } else { [v; 3] });
            }
        }
        // Beside a black wall. Bevy's own material says what the engine takes away, pixel by pixel.
        let bevy = Card { made: Made::Bevy, open: 1.0, rubbed: 255, through: 0, sky_map, wall: true };
        let (shut, free) = (card(bevy), mean(&card(Card { wall: false, ..bevy })));
        let took: Vec<[f32; 3]> = shut.iter().map(|p| std::array::from_fn(|k| p[k] / free[k])).collect();
        let least = took.iter().map(|p| p[2]).fold(1.0, f32::min);
        println!("the engine leaves {least:.3} beside the wall");
        assert!(least < 0.8, "the engine's occlusion is off, so this says nothing");
        for (name, made, open, rubbed, own) in [("leaf", Made::Leaf, 1.0, 255, [1.0; 3]), ("leaf", Made::Leaf, 0.6, 255, bounced(0.6)), ("wood", Made::Wood, 1.0, 255, [1.0; 3]), ("wood", Made::Wood, 0.8, 204, [0.64; 3])] {
            let seen = card(Card { made, open, rubbed, ..bevy });
            let off = seen.iter().zip(&took).filter(|(s, t)| (0..3).any(|k| (s[k] / free[k] - t[k].min(own[k])).abs() > 0.02)).count();
            println!("{name} beside a wall, {open} open: {off} of {} places off", seen.len());
            if off > 60 { wrong.push(format!("{name} beside a wall, {open} open, sky map {sky_map}: {off} places")) }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
