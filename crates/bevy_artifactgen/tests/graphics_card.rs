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
    app.add_plugins((CoverPlugin, StonePlugin, LaidPlugin, MeadowPlugin));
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

/// A near oak 70 m away, past every shadow map, in the light of these suns. `own`: with the shade it casts on itself.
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
        if !own { for (_, m) in leaves.iter_mut() { m.extension.shape = Vec4::ZERO } }
        spawn_thing(&mut cmd, &h, Transform::default(), 1000.0);
    });
    app.insert_resource(Wind { strength: 0.0, ..default() });
    photo(app).expect("the device refused").0
}
#[test]
#[ignore = "needs a graphics card"]
fn a_tree_shades_itself_only_for_one_sun_above_the_ground() {
    const LEFT: Vec3 = Vec3::new(-3.0, 2.0, 1.0);
    let apart = |suns| {
        let (a, b) = (oak_at_70_m(suns, true), oak_at_70_m(suns, false));
        a.iter().zip(&b).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 8)).count()
    };
    let one = apart(&[(LEFT, 40.0)]);
    assert!(one > 2000, "the shade is missing: only {one} pixels changed");
    const RIGHT: Vec3 = Vec3::new(3.0, 2.0, 1.0);
    const CASES: [(&str, &[(Vec3, f32)]); 3] = [
        ("two suns", &[(LEFT, 40.0), (RIGHT, 150.0)]),
        ("two suns the other way round", &[(RIGHT, 150.0), (LEFT, 40.0)]),
        ("a sun below the ground", &[(Vec3::new(-3.0, -1.0, 1.0), 40.0)]),
    ];
    for (what, suns) in CASES {
        let n = apart(suns);
        println!("{what}: {n} pixels changed, one sun: {one}");
        assert!(n < 20, "{what}: {n} pixels changed");
    }
}

/// Blades and ground of a meadow, with TAA, so motion vectors too, on a device that promises 16 textures.
/// The left half has no meadow: the soil must show there, and nothing else.
fn field(blades: bool) -> Vec<[u8; 3]> {
    use bevy_artifactgen::artifactgen::cover::{ecology::Layer, meadow::*};
    let mut app = app(16);
    app.add_systems(Startup, move |mut cmd: Commands, mut meshes: ResMut<Assets<Mesh>>, mut leaves: ResMut<Assets<BladeMaterial>>, mut turf: ResMut<Assets<TurfMaterial>>, mut images: ResMut<Assets<Image>>| {
        let layers = [Layer { amount: 1.0, plant: CoverParams { texture_size: 256, variants: 2, ..default() } }];
        let covers = [std::sync::Arc::new(generate_cover(&layers[0].plant))];
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..default() });
        let m = meadow(&MeadowParams { variants: 1, ..default() }, &layers, &covers, &soil);
        let density = Density::new(Vec2::splat(-8.0), Vec2::splat(16.0), (64, 64), |p| if p.x > 0.0 { 1.0 } else { 0.0 });
        let h = upload_meadow(&m, &density, &mut meshes, &mut leaves, &mut images);
        cmd.spawn((Mesh3d(meshes.add(Plane3d::default().mesh().size(200.0, 200.0))), MeshMaterial3d(turf.add(h.turf(StandardMaterial { base_color: Color::srgb(1.0, 0.0, 0.0), perceptual_roughness: 1.0, ..default() })))));
        if blades { cmd.insert_resource(MeadowField { meadow: std::sync::Arc::new(m), handles: h, covers: vec![], density, ground: Box::new(|_| 0.0) }) }
        let mut picture = Image::new_target_texture(400, 200, TextureFormat::Rgba8UnormSrgb, None);
        picture.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        let picture = images.add(picture);
        cmd.spawn((Camera3d::default(), Walker, (Hdr, Msaa::Off, TemporalAntiAliasing::default(), ScreenSpaceAmbientOcclusion::default(), CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING)), RenderTarget::Image(picture.clone().into()), Transform::from_xyz(0.0, 1.5, 0.0).looking_at(Vec3::new(0.0, 0.0, -4.0), Vec3::Y)));
        cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(1.0, 3.0, 2.0).looking_at(Vec3::ZERO, Vec3::Y)));
        cmd.insert_resource(Target(picture));
    });
    photo(app).expect("the device refused").0
}
#[test]
#[ignore = "needs a graphics card"]
fn a_meadow_draws_and_keeps_to_its_density() {
    let (with, without) = (field(true), field(false));
    let red = |p: &[[u8; 3]], left: bool| p.iter().enumerate().filter(|(i, c)| (i % 400 < 170) == left && (i % 400 < 170 || i % 400 > 230) && i / 400 > 40 && c[0] > c[1].saturating_mul(2)).count();
    let one_side = 170 * 159;
    for p in [&with, &without] {
        assert!(red(p, true) > one_side * 9 / 10, "the bare side is not bare: {}", red(p, true));
        assert!(red(p, false) < one_side / 10, "the soil shows through the meadow: {}", red(p, false));
    }
    let changed = with.iter().zip(&without).filter(|(a, b)| a.iter().zip(*b).any(|(x, y)| x.abs_diff(*y) > 10)).count();
    println!("{changed} pixels changed by the blades");
    assert!(changed > 5000, "the blades are missing: {changed} pixels changed");
}
/// A tile on a slope: its corners lie on the slope's plane, and what stands up still stands up.
#[test]
fn a_tile_leans_with_the_ground_and_its_plants_do_not() {
    for (n, turns) in [(Vec3::new(0.3, 1.0, -0.5), 0), (Vec3::new(-0.7, 1.0, 0.1), 3), (Vec3::Y, 1), (Vec3::new(0.0, 1.0, 0.9), 2)] {
        let n = n.normalize();
        let (outer, inner) = on_slope(Vec3::new(3.0, 2.0, 1.0), n, turns);
        let m = outer.compute_affine() * inner.compute_affine();
        let spin = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
        for c in [Vec3::new(1.0, 0.0, 1.0), Vec3::new(-1.0, 0.0, 0.4)] {
            let (p, flat) = (m.transform_point3(c) - Vec3::new(3.0, 2.0, 1.0), spin * c);
            assert!(p.dot(n).abs() < 1e-4 && p.xz().distance(flat.xz()) < 1e-4, "{p} for {flat} on {n}");
        }
        assert!(m.transform_vector3(Vec3::Y).distance(Vec3::Y) < 1e-4);
    }
}
