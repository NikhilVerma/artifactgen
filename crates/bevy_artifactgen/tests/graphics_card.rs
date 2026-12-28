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
#[derive(Resource)]
struct Photo(Vec<[u8; 3]>, usize);
/// What the target shows after some frames, or nothing if the device refused.
fn photo(mut app: App) -> Option<Photo> {
    while app.plugins_state() != bevy::app::PluginsState::Ready { std::thread::sleep(std::time::Duration::from_millis(5)) }
    app.finish();
    app.cleanup();
    for frame in 0..400 {
        app.update();
        if app.should_exit().is_some() { return None }
        if frame == 60 {
            let t = app.world().resource::<Target>().0.clone();
            app.world_mut().spawn(Screenshot::image(t)).observe(|shot: On<ScreenshotCaptured>, mut cmd: Commands| {
                let rgb = shot.image.clone().try_into_dynamic().unwrap().to_rgb8();
                cmd.insert_resource(Photo(rgb.pixels().map(|p| p.0).collect(), rgb.width() as usize));
            });
        }
        if let Some(p) = app.world_mut().remove_resource::<Photo>() { return Some(p) }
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
