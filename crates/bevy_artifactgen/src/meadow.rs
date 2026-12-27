//! Draws `artifactgen::cover::meadow`: blades from arm's length to where they are too small to see, plants close to the eye, and
//! the meadow's average colour on the ground beyond.
use crate::{cover::*, to_image, to_material, CoverHandles, cover_parts};
use artifactgen::{cover::single::Singles, mesh::PbrTextures};
use artifactgen::cover::meadow::{apart, Blades, Density, Meadow, SUNS, TILE, TURNS, VIEWS};
use bevy::asset::{RenderAssetUsages, embedded_asset, embedded_path};
use bevy::camera::visibility::VisibilityRange;
use bevy::image::ImageSampler;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexFormat};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::platform::collections::HashMap;
use std::sync::Arc;

const SPREAD: MeshVertexAttribute = MeshVertexAttribute::new("Meadow_Spread", 0x6d65_6164_0001, VertexFormat::Float32x3);
const RANK: MeshVertexAttribute = MeshVertexAttribute::new("Meadow_Rank", 0x6d65_6164_0002, VertexFormat::Float32x4);
const ROOT: MeshVertexAttribute = MeshVertexAttribute::new("Meadow_Root", 0x6d65_6164_0003, VertexFormat::Float32x2);

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct LawsUniform {
    /// Near, fall, thin and full. A negative near draws blades right up to the eye.
    pub a: Vec4,
    /// Fade from, fade to, up to where all ranks stand.
    pub b: Vec4,
    /// Sun lost in the canopy: factor and power.
    pub c: Vec4,
    pub area: Vec4,
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Bladed {
    #[uniform(100)]
    pub wind: WindUniform,
    #[uniform(101)]
    pub laws: LawsUniform,
    #[texture(102, visibility(vertex, fragment))]
    #[sampler(103, visibility(vertex, fragment))]
    pub density: Option<Handle<Image>>,
}
pub type BladeMaterial = ExtendedMaterial<StandardMaterial, Bladed>;
fn path(p: std::path::PathBuf) -> ShaderRef {
    ShaderRef::Path(bevy::asset::AssetPath::from_path_buf(p).with_source("embedded"))
}
impl MaterialExtension for Bladed {
    fn vertex_shader() -> ShaderRef {
        path(embedded_path!("meadow.wesl"))
    }
    fn fragment_shader() -> ShaderRef {
        path(embedded_path!("meadow.wesl"))
    }
    fn prepass_vertex_shader() -> ShaderRef {
        path(embedded_path!("meadow_prepass.wesl"))
    }
    fn specialize(_: &MaterialExtensionPipeline, d: &mut RenderPipelineDescriptor, layout: &MeshVertexBufferLayoutRef, _: MaterialExtensionKey<Self>) -> Result<(), SpecializedMeshPipelineError> {
        d.vertex.buffers = vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1), Mesh::ATTRIBUTE_UV_0.at_shader_location(2), Mesh::ATTRIBUTE_UV_1.at_shader_location(3), SPREAD.at_shader_location(4), RANK.at_shader_location(5), ROOT.at_shader_location(6)])?];
        Ok(())
    }
}
#[derive(Clone, Copy, ShaderType, Debug)]
pub struct TurfUniform {
    b: Vec4,
    area: Vec4,
    color: Vec4,
    mean: Vec4,
    answer: [Vec4; SUNS * TURNS * VIEWS],
}
impl Default for TurfUniform {
    fn default() -> Self {
        TurfUniform { b: Vec4::ZERO, area: Vec4::ONE, color: Vec4::ZERO, mean: Vec4::ZERO, answer: [Vec4::ZERO; SUNS * TURNS * VIEWS] }
    }
}
/// Lies over any `StandardMaterial` ground: your own colours show where the meadow is thin.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Turf {
    #[uniform(101)]
    pub values: TurfUniform,
    #[texture(102)]
    #[sampler(103)]
    pub density: Option<Handle<Image>>,
    #[texture(104)]
    #[sampler(105)]
    pub above: Option<Handle<Image>>,
}
pub type TurfMaterial = ExtendedMaterial<StandardMaterial, Turf>;
impl MaterialExtension for Turf {
    fn fragment_shader() -> ShaderRef {
        path(embedded_path!("turf.wesl"))
    }
}

pub fn blades_mesh(b: &Blades) -> Mesh {
    fn list<const N: usize, T: Copy + Into<[f32; N]>>(v: &[T]) -> Vec<[f32; N]> {
        v.iter().map(|v| (*v).into()).collect()
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, list::<3, _>(&b.pos))
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, list::<3, _>(&b.nrm))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, list::<2, _>(&b.uv))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, list::<2, _>(&b.aux))
        .with_inserted_attribute(SPREAD, list::<3, _>(&b.spread))
        .with_inserted_attribute(RANK, list::<4, _>(&b.rank))
        .with_inserted_attribute(ROOT, list::<2, _>(&b.root))
        .with_inserted_indices(Indices::U32(b.idx.clone()))
}
/// Light left on what one sees between the blades close by, against the meadow as a whole.
const GAPS: f32 = 0.95;
/// A meadow on the graphics card.
#[derive(Clone)]
pub struct MeadowHandles {
    /// `tiles[i][level]`: from how many metres on, and the mesh.
    pub tiles: Vec<Vec<(f32, Handle<Mesh>)>>,
    pub material: Handle<BladeMaterial>,
    pub density: Handle<Image>,
    pub above: Handle<Image>,
    turf: TurfUniform,
}
pub fn upload_meadow(m: &Meadow, density: &Density, meshes: &mut Assets<Mesh>, mats: &mut Assets<BladeMaterial>, images: &mut Assets<Image>) -> MeadowHandles {
    // Where nothing can grow, the ground is all there is.
    let nothing = Density { data: vec![0], ..Density::full() };
    let density = if m.is_empty() { &nothing } else { density };
    let mut map = Image::new(Extent3d { width: density.cells.0, height: density.cells.1, depth_or_array_layers: 1 }, TextureDimension::D2, density.data.clone(), TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    map.sampler = ImageSampler::linear();
    let density_map = images.add(map);
    let l = m.laws;
    let laws = LawsUniform { a: Vec4::new(l.near, l.fall, l.thin, l.full), b: Vec4::new(l.fade.0, l.fade.1, l.crowd, 0.0), c: Vec4::new(l.lost.0, l.lost.1, 0.0, 0.0), area: Vec4::new(density.from.x, density.from.y, density.size.x, density.size.y) };
    let base = blade_base(&m.tex, images);
    // The picture's own average, so that it evens out from afar.
    let last = m.above.mips.last().unwrap();
    let mean = Color::srgba_u8(last[0], last[1], last[2], last[3]).to_linear().to_vec4();
    MeadowHandles {
        tiles: m.tiles.iter().map(|t| t.levels.iter().map(|(from, b)| (*from, if b.idx.is_empty() { default() } else { meshes.add(blades_mesh(b)) })).collect()).collect(),
        material: mats.add(BladeMaterial { base, extension: Bladed { wind: default(), laws, density: Some(density_map.clone()) } }),
        density: density_map,
        above: images.add(to_image(&m.above, true)),
        turf: TurfUniform { b: Vec4::new(l.fade.0, l.fade.1, TILE, GAPS), area: laws.area, color: m.ground.extend(1.0), mean, answer: std::array::from_fn(|i| Vec4::from_array(m.answer.cells[i])) },
    }
}
/// Single plants on the graphics card: `kinds[i][variant]`, with the material of that variant.
#[derive(Clone)]
pub struct SingleHandles {
    pub kinds: Vec<Vec<(Vec<(f32, Handle<Mesh>)>, Handle<BladeMaterial>)>>,
}
pub fn upload_singles(s: &Singles, meshes: &mut Assets<Mesh>, mats: &mut Assets<BladeMaterial>, images: &mut Assets<Image>) -> SingleHandles {
    let l = s.laws;
    let full = images.add(Image::new(Extent3d::default(), TextureDimension::D2, vec![255], TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD));
    let laws = LawsUniform { a: Vec4::new(l.near, l.fall, l.thin, l.full), b: Vec4::new(l.fade.0, l.fade.1, l.crowd, 0.0), c: Vec4::new(l.lost.0, l.lost.1, 0.0, 0.0), area: Vec4::new(0.0, 0.0, 1.0, 1.0) };
    let base = blade_base(&s.tex, images);
    SingleHandles { kinds: s.kinds.iter().map(|k| k.iter().map(|v| {
        let base = StandardMaterial { base_color: Color::linear_rgb(v.tint.x, v.tint.y, v.tint.z), ..base.clone() };
        (v.levels.iter().map(|(from, b)| (*from, meshes.add(blades_mesh(b)))).collect(), mats.add(BladeMaterial { base, extension: Bladed { wind: default(), laws: LawsUniform { c: Vec4::new(v.lost.0, v.lost.1, 1.0, 0.0), ..laws.clone() }, density: Some(full.clone()) } }))
    }).collect()).collect() }
}
fn blade_base(tex: &PbrTextures, images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial { normal_map_texture: None, occlusion_texture: None, diffuse_transmission: 1.0, double_sided: true, cull_mode: None, reflectance: 0.45, opaque_render_method: bevy::material::OpaqueRendererMethod::Forward, ..to_material(tex, images, false) }
}
impl MeadowHandles {
    /// Your ground with the meadow's distance on it.
    pub fn turf(&self, ground: StandardMaterial) -> TurfMaterial {
        TurfMaterial { base: ground, extension: Turf { values: self.turf, density: Some(self.density.clone()), above: Some(self.above.clone()) } }
    }
}
/// Where a tile stands on a slope: `height` and the ground's `normal` at the tile's middle, after `turns` quarter turns.
///
/// Plants stay upright and the ground tilts below them. That is a shear, and Bevy builds one from two turns with a stretch between.
pub fn on_slope(at: Vec3, normal: Vec3, turns: u32) -> (Transform, Transform) {
    let spin = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
    // Rise per metre, and the way it goes up.
    let up = Vec2::new(-normal.x, -normal.z) / normal.y.max(0.1);
    let s = up.length();
    if s < 1e-4 { return (Transform::from_translation(at).with_rotation(spin), Transform::IDENTITY) }
    // In the plane of `up` and y the shear is [1 0; s 1] = turn by `a`, stretch, turn back by `b`.
    let k = ((s * s + 4.0).sqrt() + s) * 0.5;
    let (b, a) = ((1.0f32).atan2(k), (k).atan2(1.0));
    let side = Quat::from_rotation_y((-up.y).atan2(up.x));
    (Transform { translation: at, rotation: side * Quat::from_rotation_z(a), scale: Vec3::new(k, 1.0 / k, 1.0) }, Transform::from_rotation(Quat::from_rotation_z(-b) * side.inverse() * spin))
}
/// Put this on the camera that walks through the meadow. One camera at a time.
#[derive(Component)]
pub struct Walker;
/// A whole meadow. Insert it as a resource: tiles and plants then come and go round the `Walker`, without end.
///
/// Only what stands within reach of the eye is an entity: one for each tile of blades, and a few for each plant close by.
#[derive(Resource)]
pub struct MeadowField {
    pub meadow: Arc<Meadow>,
    pub handles: MeadowHandles,
    /// The plants themselves, in the order of the meadow's layers. Empty: blades up to the eye.
    pub covers: Vec<CoverHandles<CoverMaterial>>,
    /// The same as in `upload_meadow`.
    pub density: Density,
    /// Height of the ground.
    pub ground: Box<dyn Fn(Vec2) -> f32 + Send + Sync>,
}
#[derive(Component)]
struct Patch;
/// On all that must go when the meadow goes: tiles and plants, each with what hangs below it.
#[derive(Component)]
struct Root;
/// A tile that stands: its root, the entity with the mesh, which tile, its height and its level.
#[derive(Clone, Copy)]
struct Stand { root: Entity, blades: Entity, tile: usize, y: f32, rise: f32, level: usize }
#[derive(Default)]
struct Standing {
    eye: Option<Vec3>,
    patches: HashMap<IVec2, Stand>,
    plants: HashMap<(IVec2, u32), Entity>,
}
/// Tiles keep a margin for an eye that has moved this far since the last look.
const STEP: f32 = 0.2;
/// Plants close to the eye go to lighter levels sooner than by themselves: a whole field of them stands there.
const NEAR_QUALITY: f32 = 0.5;
#[allow(clippy::type_complexity)]
fn stand_up(mut cmd: Commands, field: Option<Res<MeadowField>>, eye: Query<&GlobalTransform, With<Walker>>, mut meshes: Query<&mut Mesh3d, With<Patch>>, mut mats: ResMut<Assets<BladeMaterial>>, mut now: Local<Standing>, old: Query<Entity, With<Root>>) {
    let Some(f) = field else {
        if now.eye.take().is_some() { old.iter().for_each(|e| cmd.entity(e).despawn()); *now = default() }
        return;
    };
    if f.is_changed() {
        old.iter().for_each(|e| cmd.entity(e).despawn());
        *now = default();
        // Without plants to take over close by, blades go on up to the eye. A negative near says so.
        if let Some(mut m) = mats.get_mut(&f.handles.material) { m.extension.laws.a.x = f.meadow.laws.near * if f.covers.is_empty() { -1.0 } else { 1.0 } }
    }
    if f.meadow.is_empty() { return }
    let Ok(eye) = eye.single() else { return };
    let e = eye.translation();
    if now.eye.is_some_and(|o| o.distance(e) < STEP) { return }
    now.eye = Some(e);
    let m = &f.meadow;
    let here = Vec2::new(e.x, e.z) / TILE;
    let middle = |c: IVec2| (c.as_vec2() + 0.5) * TILE;
    let within = |r: f32| {
        let n = (r / TILE).ceil() as i32 + 1;
        let c0 = here.floor().as_ivec2();
        (-n..=n).flat_map(move |x| (-n..=n).map(move |z| c0 + IVec2::new(x, z))).filter(move |c| (c.as_vec2() + 0.5 - here).length() * TILE < r)
    };
    let reach = m.laws.fade.1 + TILE * 0.71;
    let mut left = std::mem::take(&mut now.patches);
    for c in within(reach) {
        let p = middle(c);
        let level = |y: f32, rise: f32, tile: usize| { let d = apart(e, Vec3::new(p.x, y, p.y), rise); f.handles.tiles[tile].iter().rposition(|l| l.0 <= d).unwrap_or(0) };
        if let Some(s) = left.remove(&c) {
            let l = level(s.y, s.rise, s.tile);
            if l != s.level && let Ok(mut mesh) = meshes.get_mut(s.blades) { mesh.0 = f.handles.tiles[s.tile][l].1.clone() }
            now.patches.insert(c, Stand { level: l, ..s });
            continue;
        }
        // Nothing grows here. A plant may be rooted anywhere on the tile.
        if f.density.most(p - TILE * 0.5, p + TILE * 0.5) <= 0.0 { continue }
        // The plane that lies best on the ground here.
        let r = TILE * 0.35;
        let h = [Vec2::ZERO, Vec2::X * r, -Vec2::X * r, Vec2::Y * r, -Vec2::Y * r].map(|o| (f.ground)(p + o));
        let normal = Vec3::new((h[2] - h[1]) / (2.0 * r), 1.0, (h[4] - h[3]) / (2.0 * r)).normalize();
        let y = h.iter().sum::<f32>() / 5.0;
        let (tile, turns) = m.at(c.x, c.y);
        let rise = Vec2::new(normal.x, normal.z).abs().element_sum() / normal.y * TILE * 0.5;
        let l = level(y, rise, tile);
        let (outer, inner) = on_slope(Vec3::new(p.x, y, p.y), normal, turns);
        let blades = (Patch, Mesh3d(f.handles.tiles[tile][l].1.clone()), MeshMaterial3d(f.handles.material.clone()), NotShadowCaster);
        // Level ground needs no second entity.
        let (root, blades) = if inner == Transform::IDENTITY { let id = cmd.spawn((Root, blades, outer)).id(); (id, id) } else {
            let up = cmd.spawn((Root, outer, Visibility::default())).id();
            (up, cmd.spawn((blades, inner, ChildOf(up))).id())
        };
        now.patches.insert(c, Stand { root, blades, tile, y, rise, level: l });
    }
    for s in left.into_values() { cmd.entity(s.root).despawn() }

    let mut left = std::mem::take(&mut now.plants);
    let near = m.laws.near;
    let to = near * 0.9..near * 1.2;
    if !f.covers.is_empty() {
        for c in within(to.end + STEP + TILE * 0.71) {
            let (tile, turns) = m.at(c.x, c.y);
            let spin = Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
            let p = middle(c);
            for (i, q) in m.tiles[tile].plants.iter().enumerate() {
                let at = spin * q.pos + Vec3::new(p.x, 0.0, p.y);
                if Vec2::new(at.x - e.x, at.z - e.z).length() > to.end + STEP { continue }
                let at = at + Vec3::Y * (f.ground)(at.xz());
                if at.distance(e) > to.end + STEP { continue }
                let key = (c, i as u32);
                if let Some(id) = left.remove(&key) { now.plants.insert(key, id); continue }
                let up = m.laws.grown(0.0, f.density.at(at.xz()), m.tiles[tile].rank(i));
                if up <= 0.0 { continue }
                let t = Transform { translation: at, rotation: spin * q.rot, scale: q.scale * Vec3::new(1.0, 0.4 + 0.6 * up, 1.0) };
                let id = cmd.spawn((Root, t, Visibility::default())).with_children(|k| {
                    cover_parts(&f.covers[q.layer], q.variant, NEAR_QUALITY, |(mesh, mat, range, layer), casts| {
                        if range.start_margin.start >= to.start { return }
                        let end = if range.end_margin.end > to.start { to.clone() } else { range.end_margin.clone() };
                        let mut e = k.spawn((mesh, mat, VisibilityRange { end_margin: end, ..range }, layer));
                        if !casts { e.insert(NotShadowCaster); }
                    });
                }).id();
                now.plants.insert(key, id);
            }
        }
    }
    for id in left.into_values() { cmd.entity(id).despawn() }
}
pub struct MeadowPlugin;
impl Plugin for MeadowPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "blades.wesl");
        embedded_asset!(app, "meadow.wesl");
        embedded_asset!(app, "meadow_prepass.wesl");
        embedded_asset!(app, "turf.wesl");
        app.add_plugins((MaterialPlugin::<BladeMaterial>::default(), MaterialPlugin::<TurfMaterial>::default())).add_systems(PostUpdate, stand_up.before(bevy::transform::TransformSystems::Propagate)).add_systems(PostUpdate, blow);
    }
}
fn blow(time: Res<Time>, wind: Res<Wind>, mut mats: ResMut<Assets<BladeMaterial>>) {
    if wind.strength <= 0.0 && !wind.is_changed() { return }
    let d = wind.direction.normalize_or(Vec2::X);
    let t = time.elapsed_secs_wrapped();
    for (_, m) in mats.iter_mut() {
        m.extension.wind = WindUniform { now: Vec4::new(d.x, d.y, wind.strength, t), before: Vec4::new(t - time.delta_secs(), 0.0, 0.0, 0.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use artifactgen::cover::{CoverAsset, CoverParams, GroundParams, ecology::Layer, generate_cover, generate_ground, meadow::{MeadowParams, meadow}};
    use crate::upload_cover;
    use std::sync::OnceLock;

    fn baked() -> (Arc<Meadow>, Arc<CoverAsset>) {
        static M: OnceLock<(Arc<Meadow>, Arc<CoverAsset>)> = OnceLock::new();
        M.get_or_init(|| {
            let layers = [Layer { amount: 1.0, plant: CoverParams { texture_size: 256, variants: 1, ..Default::default() } }];
            let covers = [Arc::new(generate_cover(&layers[0].plant))];
            let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..Default::default() });
            (Arc::new(meadow(&MeadowParams { variants: 1, fade: (6.0, 10.0), ..Default::default() }, &layers, &covers, &soil)), covers[0].clone())
        }).clone()
    }
    /// The streaming alone, without a graphics card.
    fn world(density: Density, slope: f32, near: bool) -> (App, Entity, Handle<BladeMaterial>) {
        let mut app = App::new();
        app.insert_resource(Assets::<BladeMaterial>::default()).add_systems(Update, stand_up);
        let (m, cover) = baked();
        let (mut meshes, mut images) = (Assets::<Mesh>::default(), Assets::<Image>::default());
        let h = upload_meadow(&m, &density, &mut meshes, &mut app.world_mut().resource_mut::<Assets<BladeMaterial>>(), &mut images);
        let eye = app.world_mut().spawn((Walker, GlobalTransform::from_xyz(0.0, 1.5, 0.0))).id();
        let material = h.material.clone();
        let covers = if near { vec![upload_cover(&cover, &mut meshes, &mut Assets::default(), &mut images)] } else { vec![] };
        app.insert_resource(MeadowField { meadow: m, handles: h, covers, density, ground: Box::new(move |p| p.x * slope) });
        (app, eye, material)
    }
    fn entities(app: &mut App) -> usize {
        app.world_mut().query::<Entity>().iter(app.world()).count()
    }
    #[test]
    fn a_walk_over_hills_leaves_no_entities_behind() {
        let (mut app, eye, _) = world(Density::full(), 0.3, false);
        let go = |app: &mut App, x: f32| {
            *app.world_mut().get_mut::<GlobalTransform>(eye).unwrap() = GlobalTransform::from_xyz(x, 1.5 + x * 0.3, 0.0);
            app.update();
        };
        go(&mut app, 0.0);
        let first = entities(&mut app);
        for _ in 0..3 {
            for i in 0..=20 { go(&mut app, i as f32) }
            for i in (0..=20).rev() { go(&mut app, i as f32) }
            assert_eq!(entities(&mut app), first, "there and back again");
        }
        app.world_mut().remove_resource::<MeadowField>();
        app.update();
        let roots = app.world_mut().query_filtered::<Entity, With<Transform>>().iter(app.world()).filter(|e| *e != eye).count();
        assert_eq!(roots, 0, "entities stay when the meadow goes");
    }
    #[test]
    fn a_narrow_strip_has_blades() {
        let strip = Density::new(Vec2::splat(-10.0), Vec2::splat(20.0), (200, 200), |p| if (0.3..0.7).contains(&p.x) { 1.0 } else { 0.0 });
        let (mut app, ..) = world(strip, 0.0, false);
        app.update();
        let n = app.world_mut().query::<&Patch>().iter(app.world()).count();
        assert!((10..=12).contains(&n), "{n} tiles stand on a strip 40 cm wide");
    }
    #[test]
    fn blades_reach_the_eye_where_no_plants_take_over() {
        for near in [true, false] {
            let (mut app, _, material) = world(Density::full(), 0.0, near);
            app.update();
            let x = app.world().resource::<Assets<BladeMaterial>>().get(&material).unwrap().extension.laws.a.x;
            assert_eq!(x > 0.0, near, "near is {x}");
        }
    }
}
