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

/// A near oak 70 m away, in the light of these suns, each with the range of its shadow maps. `own`: with the shade it casts on itself
/// past them.
fn oak_at_70_m(suns: &'static [(Vec3, f32)], own: bool) -> Vec<[u8; 3]> {
    let mut app = app(16);
    app.add_systems(Startup, move |mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut leaves: ResMut<Assets<CoverMaterial>>, mut far: ResMut<Assets<FarMaterial>>, mut images: ResMut<Assets<Image>>| {
        let mut picture = Image::new_target_texture(300, 300, TextureFormat::Rgba8UnormSrgb, None);
        picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = images.add(picture);
        cmd.spawn((Camera3d::default(), Msaa::Off, bevy::core_pipeline::prepass::DepthPrepass, Projection::from(PerspectiveProjection { fov: 0.12, ..default() }), RenderTarget::Image(picture.clone().into()), Transform::from_xyz(0.0, 3.0, 70.0).looking_at(Vec3::Y * 3.0, Vec3::Y)));
        cmd.insert_resource(Target(picture));
        for (from, range) in suns {
            cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, bevy::light::CascadeShadowConfigBuilder { maximum_distance: *range, ..default() }.build(), Transform::from_translation(*from).looking_at(Vec3::ZERO, Vec3::Z)));
        }
        let oak = Thing::Tree(TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Oak, 6.0, 1) }).bake();
        let h = upload_thing(&oak, &mut meshes, &mut leaves, &mut far, &mut images);
        // A crown without width in its pictures has nothing to read. It must stay a tree, or its sky light would change too.
        if !own { for (_, m) in leaves.iter_mut() { m.extension.shape.z = 0.0 } }
        spawn_thing(&mut cmd, &h, Transform::default(), 1000.0);
    });
    app.insert_resource(Wind { strength: 0.0, ..default() });
    photo(app).expect("the device refused").0
}
#[test]
#[ignore = "needs a graphics card"]
fn past_the_shadow_maps_a_tree_keeps_its_shade_under_every_sun() {
    const LEFT: Vec3 = Vec3::new(-3.0, 2.0, 1.0);
    const RIGHT: Vec3 = Vec3::new(3.0, 2.0, 1.0);
    let light = |p: &[[u8; 3]]| p.iter().map(|c| c.iter().map(|v| *v as f32).sum::<f32>()).sum::<f32>();
    // The oak is 70 m away. Shadow maps that reach 150 m say how it should look.
    const CASES: [(&str, &[(Vec3, f32)], &[(Vec3, f32)]); 3] = [
        ("one sun", &[(LEFT, 40.0)], &[(LEFT, 150.0)]),
        ("two suns", &[(LEFT, 40.0), (RIGHT, 40.0)], &[(LEFT, 150.0), (RIGHT, 150.0)]),
        ("one of two past its maps", &[(LEFT, 40.0), (RIGHT, 150.0)], &[(LEFT, 150.0), (RIGHT, 150.0)]),
    ];
    for (what, short, long) in CASES {
        let (bare, own, maps) = (light(&oak_at_70_m(short, false)), light(&oak_at_70_m(short, true)), light(&oak_at_70_m(long, true)));
        let kept = (bare - own) / (bare - maps);
        println!("{what}: {kept:.2} of the shade that shadow maps give");
        assert!((0.6..1.4).contains(&kept), "{what}: {kept:.2} of the shade that shadow maps give");
    }
    // Within the maps it must stay out of it, and nobody drew the tree from below.
    const NONE: [(&str, &[(Vec3, f32)]); 2] = [("within the maps", &[(LEFT, 150.0)]), ("a sun below the ground", &[(Vec3::new(-3.0, -1.0, 1.0), 40.0)])];
    for (what, suns) in NONE {
        let n = oak_at_70_m(suns, true).iter().zip(&oak_at_70_m(suns, false)).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 8)).count();
        assert!(n < 20, "{what}: {n} pixels changed");
    }
}
