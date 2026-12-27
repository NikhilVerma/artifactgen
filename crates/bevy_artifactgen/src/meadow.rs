//! Draws `artifactgen::cover::meadow`: blades from arm's length to where they are too small to see, plants close to the eye, and
//! the meadow's average colour on the ground beyond.
use crate::{cover::*, to_image, to_material, CoverHandles, cover_parts};
use artifactgen::cover::meadow::{Blades, Density, Meadow, SUN_LOST, SUNS, TILE, TURNS, VIEWS};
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

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct LawsUniform {
    /// Near, fall, thin and full. A negative near draws blades right up to the eye.
    pub a: Vec4,
    /// Fade from, fade to, up to where all ranks stand, sun lost in the canopy.
    pub b: Vec4,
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
        d.vertex.buffers = vec![layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1), Mesh::ATTRIBUTE_UV_0.at_shader_location(2), Mesh::ATTRIBUTE_UV_1.at_shader_location(3), SPREAD.at_shader_location(4), RANK.at_shader_location(5)])?];
        Ok(())
    }
}
#[derive(Clone, Copy, ShaderType, Debug)]
pub struct TurfUniform {
    b: Vec4,
    area: Vec4,
    color: Vec4,
    answer: [Vec4; SUNS * TURNS * VIEWS],
}
impl Default for TurfUniform {
    fn default() -> Self {
        TurfUniform { b: Vec4::ZERO, area: Vec4::ONE, color: Vec4::ZERO, answer: [Vec4::ZERO; SUNS * TURNS * VIEWS] }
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
        .with_inserted_indices(Indices::U32(b.idx.clone()))
}
/// Light left on what one sees between the blades close by, against the meadow as a whole.
const GAPS: f32 = 0.85;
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
    let mut map = Image::new(Extent3d { width: density.cells.0, height: density.cells.1, depth_or_array_layers: 1 }, TextureDimension::D2, density.data.clone(), TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    map.sampler = ImageSampler::linear();
    let density_map = images.add(map);
    let l = m.laws;
    let laws = LawsUniform { a: Vec4::new(l.near, l.fall, l.thin, l.full), b: Vec4::new(l.fade.0, l.fade.1, l.crowd, SUN_LOST), area: Vec4::new(density.from.x, density.from.y, density.size.x, density.size.y) };
    let base = StandardMaterial { normal_map_texture: None, occlusion_texture: None, diffuse_transmission: 1.0, double_sided: true, cull_mode: None, reflectance: 0.45, opaque_render_method: bevy::material::OpaqueRendererMethod::Forward, ..to_material(&m.tex, images, false) };
    // The picture's own average, so that it evens out from afar.
    let last = m.above.mips.last().unwrap();
    let mean = Color::srgba_u8(last[0], last[1], last[2], last[3]).to_linear().to_vec4();
    MeadowHandles {
        tiles: m.tiles.iter().map(|t| t.levels.iter().map(|(from, b)| (*from, meshes.add(blades_mesh(b)))).collect()).collect(),
        material: mats.add(BladeMaterial { base, extension: Bladed { wind: default(), laws, density: Some(density_map.clone()) } }),
        density: density_map,
        above: images.add(to_image(&m.above, true)),
        turf: TurfUniform { b: Vec4::new(l.fade.0, l.fade.1, TILE, GAPS), area: laws.area, color: mean, answer: std::array::from_fn(|i| Vec4::from_array(m.answer.cells[i])) },
    }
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
struct Patch(usize);
#[derive(Component)]
struct NearPlant;
#[derive(Default)]
struct Standing {
    eye: Option<Vec3>,
    patches: HashMap<IVec2, (Entity, usize, usize)>,
    plants: HashMap<(IVec2, u32), Entity>,
}
/// Tiles keep a margin for an eye that has moved this far since the last look.
const STEP: f32 = 0.2;
/// Plants close to the eye go to lighter levels sooner than by themselves: a whole field of them stands there.
const NEAR_QUALITY: f32 = 0.5;
#[allow(clippy::type_complexity)]
fn stand_up(mut cmd: Commands, field: Option<Res<MeadowField>>, eye: Query<&GlobalTransform, With<Walker>>, mut meshes: Query<&mut Mesh3d, With<Patch>>, mut now: Local<Standing>, old: Query<Entity, Or<(With<Patch>, With<NearPlant>)>>) {
    let Some(f) = field else {
        if now.eye.take().is_some() { old.iter().for_each(|e| cmd.entity(e).despawn()); *now = default() }
        return;
    };
    if f.is_changed() { old.iter().for_each(|e| cmd.entity(e).despawn()); *now = default() }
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
        let level = |y: f32, tile: usize| { let d = Vec3::new(p.x, y, p.y).distance(e); f.handles.tiles[tile].iter().rposition(|l| l.0 <= d).unwrap_or(0) };
        if let Some((id, tile, was)) = left.remove(&c) {
            // The height matters only near by, where it changes which mesh is fine enough.
            let l = level((f.ground)(p), tile);
            if l != was && let Ok(mut mesh) = meshes.get_mut(id) { mesh.0 = f.handles.tiles[tile][l].1.clone() }
            now.patches.insert(c, (id, tile, l));
            continue;
        }
        // The plane that lies best on the ground here.
        let r = TILE * 0.35;
        let h = [Vec2::ZERO, Vec2::X * r, -Vec2::X * r, Vec2::Y * r, -Vec2::Y * r].map(|o| (f.ground)(p + o));
        let normal = Vec3::new((h[2] - h[1]) / (2.0 * r), 1.0, (h[4] - h[3]) / (2.0 * r)).normalize();
        let y = h.iter().sum::<f32>() / 5.0;
        // Nothing grows here.
        if [-1.0, 0.0, 1.0].iter().all(|x| [-1.0, 0.0, 1.0].iter().all(|z| f.density.at(p + Vec2::new(*x, *z) * TILE * 0.5) <= 0.0)) { continue }
        let (tile, turns) = m.at(c.x, c.y);
        let l = level(y, tile);
        let (outer, inner) = on_slope(Vec3::new(p.x, y, p.y), normal, turns);
        let blades = (Patch(tile), Mesh3d(f.handles.tiles[tile][l].1.clone()), MeshMaterial3d(f.handles.material.clone()), NotShadowCaster);
        // Level ground needs no second entity.
        let id = if inner == Transform::IDENTITY { cmd.spawn((blades, outer)).id() } else {
            let up = cmd.spawn((outer, Visibility::default())).id();
            cmd.spawn((blades, inner, ChildOf(up))).id()
        };
        now.patches.insert(c, (id, tile, l));
    }
    for (id, ..) in left.into_values() { cmd.entity(id).despawn() }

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
                let id = cmd.spawn((NearPlant, t, Visibility::default())).with_children(|k| {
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
