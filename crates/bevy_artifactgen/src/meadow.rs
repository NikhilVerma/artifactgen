//! Draws `artifactgen::cover::meadow`: blades from arm's length to where they are too small to see, plants close to the eye, and
//! the meadow's average colour on the ground beyond.
use crate::{cover::*, to_image, to_material, CoverHandles, cover_parts};
use artifactgen::{cover::LEVELS, cover::single::{DISSOLVED, PlantBlades, Singles, level_at}, mesh::{PbrTextures, Tex}};
use artifactgen::cover::meadow::{Blades, Density, HEADS, Meadow, REPEAT, TILE};
use bevy::asset::{AssetEventSystems, RenderAssetUsages, embedded_asset, embedded_path};
use bevy::camera::{primitives::Aabb, visibility::{NoAutoAabb, RenderLayers, VisibilityRange, VisibilitySystems}};
use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::light::{NotShadowCaster, TransmittedShadowReceiver};
use bevy::mesh::{AttributeQuantization, Indices, MeshTag, MeshVertexAttribute, MeshVertexBufferLayoutRef, PrimitiveTopology, VertexFormat};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline, MaterialPlugin};
use bevy::prelude::*;
use bevy::transform::helper::TransformHelper;
use bevy::render::render_resource::{AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
use bevy::mesh::VertexBufferLayout;
use bevy::render::render_resource::DownlevelFlags;
use bevy::render::slab_allocator::SlabAllocatorSettings;
use bevy::render::renderer::{RenderAdapter, RenderDevice};
use bevy::shader::ShaderRef;
use bevy::platform::collections::HashMap;
use std::sync::Arc;

const SPREAD: MeshVertexAttribute = MeshVertexAttribute::new("Meadow_Spread", 0x6d65_6164_0001, VertexFormat::Float32x4);
// 2 was `Meadow_Rank`. Meshes from before these corners were packed lack this one, so Bevy refuses them and nothing looks wrong in silence.
const MARKS: MeshVertexAttribute = MeshVertexAttribute::new("Meadow_Marks", 0x6d65_6164_0007, VertexFormat::Float32x3);
const ROOT: MeshVertexAttribute = MeshVertexAttribute::new("Meadow_Root", 0x6d65_6164_0003, VertexFormat::Float32x2);

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct LawsUniform {
    /// Near, fall, thin and full. A negative near draws blades right up to the eye.
    pub a: Vec4,
    /// Fade from, fade to, up to where all ranks stand, how uneven the meadow is.
    pub b: Vec4,
    /// Sun lost in the canopy: factor and power. 1 for plants that stand alone. Seed of the broad patches.
    pub c: Vec4,
    pub area: Vec4,
    /// Metres between two heights, or 0 where the mesh stands on the ground already. Then `LOOK`.
    pub ground: Vec4,
    /// What the ground's picture comes to from afar: colour and occlusion.
    pub far: Vec4,
    /// Its roughness and the light that passes it: none, it is a deep layer. From where to where blades take all of that on.
    pub matter: Vec4,
    /// `Laws::spare`, and `Meadow::bloom`.
    pub spare: Vec4,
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
    #[texture(104, sample_type = "float", filterable = false, visibility(vertex))]
    pub heights: Option<Handle<Image>>,
    /// `Meadow::blooms` round the eye.
    #[texture(105, visibility(vertex))]
    #[sampler(106, visibility(vertex))]
    pub blooms: Option<Handle<Image>>,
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
        d.vertex.buffers = vec![blades_layout(layout)?];
        Ok(())
    }
}
#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct TurfUniform {
    b: Vec4,
    area: Vec4,
    color: Vec4,
    mean: Vec4,
    /// `Meadow::bloom`, and from where to where the blades end.
    bloom: Vec4,
}
/// Lies over any `StandardMaterial` ground: your own colours show where the meadow is thin.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Turf {
    #[uniform(101)]
    pub values: TurfUniform,
    #[texture(102)]
    #[sampler(103)]
    pub density: Option<Handle<Image>>,
    #[texture(104, dimension = "2d_array")]
    #[sampler(105)]
    pub above: Option<Handle<Image>>,
    #[texture(106, dimension = "2d_array")]
    pub shape: Option<Handle<Image>>,
}
pub type TurfMaterial = ExtendedMaterial<StandardMaterial, Turf>;
impl MaterialExtension for Turf {
    fn fragment_shader() -> ShaderRef {
        path(embedded_path!("turf.wesl"))
    }
}

/// Where `Packed` in `blades.wesl` finds what is in a corner of `blades_mesh`: for the vertex buffer of a material of your own.
pub fn blades_layout(layout: &MeshVertexBufferLayoutRef) -> Result<VertexBufferLayout, SpecializedMeshPipelineError> {
    Ok(layout.0.get_layout(&[Mesh::ATTRIBUTE_POSITION.at_shader_location(0), Mesh::ATTRIBUTE_NORMAL.at_shader_location(1), Mesh::ATTRIBUTE_UV_0.at_shader_location(2), Mesh::ATTRIBUTE_UV_1.at_shader_location(3), SPREAD.at_shader_location(4), MARKS.at_shader_location(5), ROOT.at_shader_location(6)])?)
}
/// Bytes of `blades_mesh` on the card.
pub fn blades_bytes(b: &Blades) -> usize {
    b.pos.len() * CORNER + if b.pos.len() > u16::MAX as usize { b.idx.len() * 4 } else { b.idx.len().next_multiple_of(6) * NUMBER }
}
/// Blades as a mesh for `BladeMaterial`, 52 bytes a corner. `Packed` in `blades.wesl` says what is in them, and `opened` unpacks them.
pub fn blades_mesh(b: &Blades) -> Mesh {
    use AttributeQuantization::*;
    // A buffer on the card is a multiple of 4 bytes long, and Bevy sees to that only where meshes share one. So an odd number of triangles, with
    // 16 bits for each corner, gets one without area.
    let mut idx = b.idx.clone();
    if b.pos.len() <= u16::MAX as usize { idx.resize(idx.len().next_multiple_of(6), 0) }
    let each = |f: fn(&Blades, usize) -> [f32; 2]| (0..b.pos.len()).map(|i| f(b, i)).collect::<Vec<_>>();
    let mut m = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.pos.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.nrm.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, each(|b, i| b.uv[i].to_array()))
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, each(|b, i| [b.aux[i].y, b.rank[i].x]))
        .with_inserted_attribute(SPREAD, b.spread.iter().zip(&b.rank).map(|(s, r)| s.extend(r.w).to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(MARKS, b.rank.iter().zip(&b.aux).map(|(r, a)| [r.y, r.z, a.x]).collect::<Vec<_>>())
        .with_inserted_attribute(ROOT, each(|b, i| b.root[i].to_array()))
        .with_inserted_indices(Indices::U32(idx));
    m.compress_normals().expect("blades have normals");
    for (what, how) in [(Mesh::ATTRIBUTE_UV_0, Unorm16), (Mesh::ATTRIBUTE_UV_1, Float16), (SPREAD, Float16)] {
        m.quantize_float32_attribute(what, how).expect("just put in");
    }
    m.compress_indices();
    m
}
/// Pieces of this many tiles, and from how many metres on they stand in for single tiles. Every mesh costs its share in the picture and in
/// each shadow map, so far off a few large ones do.
const JOINED: [(i32, f32); 3] = [(4, 12.0), (8, 28.0), (REPEAT, 90.0)];
/// A single tile ends where its square of four comes in, so on level ground nowhere further off than this. Up to there both must show the same
/// blades and shadows. On a cliff a corner may lie further off: a few thin shadows change places if the ground falls 12 m within such a
/// square, and blades themselves only from 41 m on.
const _: () = assert!(JOINED[0].1 + JOINED[0].0 as f32 * TILE * 1.4143 + 1.0 < artifactgen::cover::meadow::OWN);
/// Heights to each side in the map that large pieces stand on.
const HEIGHTS: i32 = 256;
/// A meadow on the graphics card.
#[derive(Clone)]
pub struct MeadowHandles {
    /// `tiles[i][level]`: from how many metres on, and the mesh.
    pub tiles: Vec<Vec<(f32, Handle<Mesh>)>>,
    pub material: Handle<BladeMaterial>,
    /// `pieces[size][x * n + z]`: the same for the joined tiles, and the material that puts them on the ground.
    pieces: Vec<Vec<Vec<(f32, Handle<Mesh>)>>>,
    far: Handle<BladeMaterial>,
    heights: Handle<Image>,
    blooms: Handle<Image>,
    pub density: Handle<Image>,
    /// Leaf colour of each tile from above, and rank.
    pub above: Handle<Image>,
    /// Normal (two numbers), occlusion and roughness of each tile from above.
    pub shape: Handle<Image>,
    turf: TurfUniform,
}
/// Metres between two heights: the map must hold all that the blades reach, and room to walk.
fn height_step(m: &Meadow) -> f32 {
    (m.laws.fade.1 / 100.0).max(2.0)
}
/// How much a blade far off faces up, as the field does that it is part of; how much wider the short blades are that close the floor; how
/// much groups differ in height.
const LOOK: Vec4 = Vec4::new(0.0, 0.85, 0.8, 1.2);
/// Between these distances blades turn into the field that they make: its colour, slope and occlusion. After that they may go, and nobody
/// sees where.
const MERGE: (f32, f32) = (6.0, 150.0);
pub fn upload_meadow(m: &Meadow, density: &Density, meshes: &mut Assets<Mesh>, mats: &mut Assets<BladeMaterial>, images: &mut Assets<Image>) -> MeadowHandles {
    // Where nothing can grow, the ground is all there is.
    let nothing = Density { data: vec![0], ..Density::full() };
    let density = if m.is_empty() { &nothing } else { density };
    let mut map = Image::new(Extent3d { width: density.cells.0, height: density.cells.1, depth_or_array_layers: 1 }, TextureDimension::D2, density.data.clone(), TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    map.sampler = ImageSampler::linear();
    let density_map = images.add(map);
    // The picture's own average, so that it evens out from afar.
    let mean = m.above.iter().map(|t| { let last = t.albedo.mips.last().unwrap(); Color::srgba_u8(last[0], last[1], last[2], last[3]).to_linear().to_vec3() }).sum::<Vec3>() / m.above.len().max(1) as f32;
    let matter = m.above.iter().map(|t| { let last = t.orm.mips.last().unwrap(); [last[0] as f32, last[1] as f32] }).fold([0.0; 2], |a, b| [a[0] + b[0], a[1] + b[1]]).map(|v| v / 255.0 / m.above.len().max(1) as f32);
    let l = m.laws;
    let uneven = m.params.uneven.clamp(0.0, 1.0);
    let laws = LawsUniform { a: Vec4::new(l.near, l.fall, l.thin, l.full), b: Vec4::new(l.fade.0, l.fade.1, l.crowd, uneven), c: Vec4::new(l.lost.0, l.lost.1, 0.0, (m.params.site.seed & 0xffff) as f32), area: Vec4::new(density.from.x, density.from.y, density.size.x, density.size.y), ground: LOOK, far: mean.extend(matter[0]), matter: Vec4::new(matter[1], 0.0, MERGE.0, MERGE.1), spare: Vec4::new(l.spare.0, l.spare.1, m.bloom[0], m.bloom[1]) };
    let base = blade_base(&m.tex, images);
    let mut heights = Image::new(Extent3d { width: HEIGHTS as u32, height: HEIGHTS as u32 * 2, depth_or_array_layers: 1 }, TextureDimension::D2, vec![0; (HEIGHTS * HEIGHTS * 8) as usize], TextureFormat::R32Float, RenderAssetUsages::all());
    heights.sampler = ImageSampler::nearest();
    let heights = images.add(heights);
    let wide = if !m.has_drifts() { 1 } else { HEIGHTS as u32 };
    let mut blooms = Image::new(Extent3d { width: wide, height: wide, depth_or_array_layers: 1 }, TextureDimension::D2, vec![0; (wide * wide * 2) as usize], TextureFormat::Rg8Unorm, RenderAssetUsages::all());
    blooms.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::Repeat, address_mode_v: ImageAddressMode::Repeat, ..ImageSamplerDescriptor::linear() });
    let blooms = images.add(blooms);
    // One layer for each tile.
    let stack = |first: &Tex, data: Vec<u8>| {
        let mut i = to_image(first, true);
        i.data = Some(data);
        i.texture_descriptor.size.depth_or_array_layers = m.above.len() as u32;
        i.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
        i
    };
    let above = stack(&m.above[0].albedo, m.above.iter().flat_map(|t| t.albedo.mips.iter().flatten().copied()).collect());
    // Normal, occlusion and roughness share one picture, so the ground needs two reads and not three.
    let shape = stack(&m.above[0].normal, m.above.iter().flat_map(|t| t.normal.mips.iter().flatten().zip(t.orm.mips.iter().flatten()).collect::<Vec<_>>().chunks_exact(4).flat_map(|c| [*c[0].0, *c[1].0, *c[0].1, *c[1].1]).collect::<Vec<_>>()).collect());
    // The shader picks the tiles as `Meadow::at` does. A float holds half of a seed's bits for sure.
    let seed = m.params.site.seed;
    MeadowHandles {
        tiles: m.tiles.iter().map(|t| t.levels.iter().map(|(from, b)| (*from, if b.idx.is_empty() { default() } else { meshes.add(blades_mesh(b)) })).collect()).collect(),
        pieces: JOINED.iter().map(|(n, from)| (0..REPEAT / n).flat_map(|x| (0..REPEAT / n).map(move |z| (x, z))).map(|(x, z)| {
            // Each level is a mesh of its own, so only those that save something.
            let mut all: Vec<(f32, Handle<Mesh>)> = vec![];
            let mut tris = usize::MAX;
            for d in m.tiles[0].levels.iter().map(|l| l.0.max(*from)) {
                let b = m.piece(x * n, z * n, *n, d);
                if b.idx.is_empty() || b.tris() * 5 > tris.saturating_mul(4) { continue }
                tris = b.tris();
                all.push((d, meshes.add(blades_mesh(&b))));
            }
            all
        }).collect()).collect(),
        far: mats.add(BladeMaterial { base: base.clone(), extension: Bladed { wind: default(), laws: LawsUniform { ground: laws.ground.with_x(height_step(m)), ..laws }, density: Some(density_map.clone()), heights: Some(heights.clone()), blooms: Some(blooms.clone()) } }),
        heights,
        blooms,
        material: mats.add(BladeMaterial { base, extension: Bladed { wind: default(), laws, density: Some(density_map.clone()), heights: None, blooms: None } }),
        density: density_map,
        above: images.add(above),
        shape: images.add(shape),
        turf: TurfUniform { b: Vec4::new(uneven, matter[1], TILE, 0.0), area: laws.area, color: m.ground.extend((seed >> 16) as f32), mean: mean.extend((m.params.site.seed & 0xffff) as f32), bloom: Vec4::new(m.bloom[0], m.bloom[1], l.fade.0, l.fade.0 + 0.9 * (l.fade.1 - l.fade.0).max(0.1)) },
    }
}
/// Single plants on the graphics card: `kinds[i][variant]`.
#[derive(Clone)]
pub struct SingleHandles {
    pub kinds: Vec<Vec<SingleHandle>>,
}
/// The blades of one variant.
#[derive(Clone)]
pub struct SingleHandle {
    pub levels: Arc<[(f32, Handle<Mesh>)]>,
    pub material: Handle<BladeMaterial>,
    /// The numbers, without the meshes.
    pub data: Arc<PlantBlades>,
}
impl SingleHandle {
    /// What `MeshTag` a plant needs, with its own fixed u, from 0 up to but not including 1.
    pub fn tag(&self, u: f32) -> MeshTag {
        MeshTag::new((u.clamp(0.0, 0.999) / self.data.pieces.max(1) as f32).to_bits())
    }
}
/// Picks the mesh for the eye that is nearest. `spawn_single` puts it on the blades.
#[derive(Component, Clone)]
pub struct SingleLevels(pub Arc<[(f32, Handle<Mesh>)]>);
fn pick_levels(eyes: Query<&GlobalTransform, With<Camera>>, mut plants: Query<(&GlobalTransform, &SingleLevels, &mut Mesh3d)>) {
    let eyes: Vec<Vec3> = eyes.iter().map(|e| e.translation()).collect();
    if eyes.is_empty() { return }
    plants.par_iter_mut().for_each(|(at, levels, mut mesh)| {
        let (scale, _, root) = at.to_scale_rotation_translation();
        let d = eyes.iter().map(|e| e.distance_squared(root)).fold(f32::MAX, f32::min).sqrt();
        let want = &levels.0[level_at(levels.0.iter().map(|l| l.0), d, scale.y)].1;
        if mesh.0 != *want { mesh.0 = want.clone() }
    });
}
/// How `spawn_single` draws a plant.
#[derive(Clone, Copy, Debug)]
pub struct SingleView {
    /// Stretches the distances at which the real plant's own levels change, as in `spawn_cover`.
    pub quality: f32,
    /// Metres up to which the plant casts a shadow. It thins out over the last half of the way. It comes from light meshes of its own, so
    /// the change to blades does not touch it. Shadows cost more than the blades themselves: to 40 m, blades and shadows cost more than
    /// real plants alone.
    pub shadow: f32,
}
impl Default for SingleView {
    fn default() -> Self {
        SingleView { quality: 1.0, shadow: 12.0 }
    }
}
/// A plant that `spawn_single` made: all it needs to build its parts anew when its size changes.
#[derive(Component, Clone)]
pub struct SinglePlant {
    real: [Handle<Mesh>; LEVELS],
    shade: Handle<Mesh>,
    material: Handle<CoverMaterial>,
    blades: SingleHandle,
    u: f32,
    view: SingleView,
    /// The scale in the world that its parts were built for, as `scale_step` gives it.
    built: f32,
}
#[derive(Component)]
struct SinglePart;
impl SinglePlant {
    /// `world`: where the plant stands, if that is known already.
    fn build(&self, plant: Entity, cmd: &mut Commands, world: GlobalTransform) {
        let data = &self.blades.data;
        let end = data.laws.fade;
        let seam = data.seam(self.built);
        // Each plant has its own `near`. On the steps they share a few ranges. Always the next step up: the real plant may stay a little
        // longer, but must not go before its blades have grown.
        let (from, to) = seam.map_or(end, |s| { let from = step_up(s.0); (from, from * DISSOLVED) });
        let mut part = |range: VisibilityRange| {
            let mut e = cmd.spawn((SinglePart, Transform::IDENTITY, world, range, ChildOf(plant)));
            e.insert(NotShadowCaster);
            e.id()
        };
        let mut parts = vec![];
        for (i, range) in crate::cover_ranges(scale_step(self.built * self.view.quality)).into_iter().enumerate() {
            if range.start_margin.end > from { break }
            // The level that stands in full where the seam begins is the one that dissolves. The lightest goes on as far as it must.
            let end_margin = if i == LEVELS - 1 || range.end_margin.end > from { from..to } else { range.end_margin.clone() };
            parts.push((part(VisibilityRange { end_margin, ..range }), self.real[i].clone()));
        }
        // Its shadow comes from meshes of its own: the stand-in near by, and further off the lightest level, which has a sixth of its
        // triangles. They change over well away from where the blades take over, and at a few distances only.
        let mut lighter = 2.0 * self.built.log2().round().max(0.0).exp2();
        while seam.is_some() && lighter < to && lighter * 1.15 > from * 0.77 { lighter *= 2.0 }
        let last = self.view.shadow * 0.5..self.view.shadow;
        let lighter = lighter..lighter * 1.15;
        let shades = if lighter.end < last.start {
            vec![(part(VisibilityRange { start_margin: 0.0..0.0, end_margin: lighter.clone(), use_aabb: false }), &self.shade), (part(VisibilityRange { start_margin: lighter, end_margin: last, use_aabb: false }), &self.real[LEVELS - 1])]
        } else {
            vec![(part(VisibilityRange { start_margin: 0.0..0.0, end_margin: last, use_aabb: false }), &self.shade)]
        };
        // Where the blades have no width, they need not be drawn.
        let blades = seam.map(|_| part(VisibilityRange::abrupt(from * 0.77, end.1)));
        for (e, mesh) in parts { cmd.entity(e).insert((Mesh3d(mesh), MeshMaterial3d(self.material.clone()))); }
        for (e, mesh) in shades { cmd.entity(e).remove::<NotShadowCaster>().insert((Mesh3d(mesh.clone()), MeshMaterial3d(self.material.clone()), RenderLayers::layer(crate::SHADOW_ONLY))); }
        if let Some(e) = blades { cmd.entity(e).insert((Mesh3d(self.blades.levels[0].1.clone()), SingleLevels(self.blades.levels.clone()), MeshMaterial3d(self.blades.material.clone()), self.blades.tag(self.u))); }
    }
}
/// A parent may be scaled, and a plant may grow: its distances follow its size in the world.
fn follow_size(mut cmd: Commands, mut plants: Query<(Entity, &GlobalTransform, &mut SinglePlant, Option<&Children>), Changed<GlobalTransform>>, parts: Query<(), With<SinglePart>>) {
    for (e, at, mut plant, children) in &mut plants {
        let now = scale_step(at.scale().y);
        if now == plant.built { continue }
        for c in children.into_iter().flatten().filter(|c| parts.contains(**c)) { cmd.entity(*c).despawn() }
        plant.built = now;
        plant.build(e, &mut cmd, *at);
    }
}
/// The nearest of a few sizes, eight for each doubling, so at most 4.4 % off.
///
/// Bevy keeps a slot for every `VisibilityRange` that differs from all before, up to 65,535, and never gives one back. Where a card has few
/// storage buffers, as in WebGL 2, there are 64. Plants that each have a size of their own would soon use them all.
pub fn scale_step(scale: f32) -> f32 {
    ((scale.abs().clamp(1e-3, 1e3).log2() * 8.0).round() / 8.0).exp2()
}
fn step_up(metres: f32) -> f32 {
    ((metres.log2() * 8.0 - 1e-3).ceil() / 8.0).exp2()
}
/// One plant among others: real near by, blades beyond, and both for a short way between, as `PlantBlades::seam` says. Scale it the same
/// in all directions. Its scale goes to the nearest `scale_step`, so that many plants share the same distances. It may change later, and
/// its parents may be scaled too: the distances follow. `u` is its own fixed number from 0 up to but not including 1. Needs `CoverPlugin`
/// and `MeadowPlugin`.
pub fn spawn_single(cmd: &mut Commands, real: &CoverHandles<CoverMaterial>, variant: usize, blades: &SingleHandle, at: Transform, u: f32, view: SingleView) -> Entity {
    let i = variant % real.variants.len();
    let levels = real.variants[i].clone();
    let built = scale_step(at.scale.y);
    let plant = SinglePlant { shade: real.shadows.get(i).unwrap_or(&levels[LEVELS - 1]).clone(), real: levels, material: real.material.clone(), blades: blades.clone(), u, view, built };
    let at = at.with_scale(Vec3::splat(built));
    let e = cmd.spawn((at, Visibility::default(), plant.clone())).id();
    plant.build(e, cmd, at.into());
    e
}
pub fn upload_singles(s: &Singles, meshes: &mut Assets<Mesh>, mats: &mut Assets<BladeMaterial>, images: &mut Assets<Image>) -> SingleHandles {
    let full = images.add(Image::new(Extent3d::default(), TextureDimension::D2, vec![255], TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD));
    let base = blade_base(&s.tex, images);
    SingleHandles { kinds: s.kinds.iter().map(|k| k.iter().map(|v| {
        let l = v.laws;
        let laws = LawsUniform { a: Vec4::new(l.near, l.fall, l.thin, l.full), b: Vec4::new(l.fade.0, l.fade.1, l.crowd, 0.0), c: Vec4::new(l.lost.0, l.lost.1, 1.0, 0.0), area: Vec4::new(0.0, 0.0, 1.0, 1.0), ..default() };
        let base = StandardMaterial { base_color: Color::linear_rgb(v.tint.x, v.tint.y, v.tint.z), ..base.clone() };
        SingleHandle {
            levels: v.levels.iter().map(|(from, b)| (*from, if b.idx.is_empty() { default() } else { meshes.add(blades_mesh(b)) })).collect(),
            material: mats.add(BladeMaterial { base, extension: Bladed { wind: default(), laws, density: Some(full.clone()), heights: None, blooms: None } }),
            data: Arc::new(PlantBlades { levels: vec![], ..*v }),
        }
    }).collect()).collect() }
}
fn blade_base(tex: &PbrTextures, images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial { normal_map_texture: None, occlusion_texture: None, diffuse_transmission: 1.0, double_sided: true, cull_mode: None, reflectance: 0.45, opaque_render_method: bevy::material::OpaqueRendererMethod::Forward, ..to_material(tex, images, false) }
}
impl MeadowHandles {
    /// Your ground with the meadow on it, for paths and bare spots: soil shows where the density is low, each tile lies where it stands, and
    /// the broad patches show. It only mixes materials; Bevy lights and shadows them. Where the meadow is full, `plain_ground` is cheaper.
    ///
    /// It always draws in the forward pass, also if your ground asks for the deferred one. So it is not in the G-buffer, and effects that read
    /// materials there do not see it. `diffuse_transmission` of your ground does nothing here.
    pub fn turf(&self, ground: StandardMaterial) -> TurfMaterial {
        // Only the forward pass draws with our shader. Left to itself, Bevy may pick the deferred one and lay your bare ground alone.
        let ground = StandardMaterial { opaque_render_method: bevy::material::OpaqueRendererMethod::Forward, ..ground };
        TurfMaterial { base: ground, extension: Turf { values: self.turf, density: Some(self.density.clone()), above: Some(self.above.clone()), shape: Some(self.shape.clone()) } }
    }
}
/// The ground of a full meadow as a `StandardMaterial`, without any shader of ours: one tile, whose picture is `TILE` metres wide. Give your
/// ground UVs of metres / `TILE`, and tangents.
pub fn plain_ground(m: &Meadow, tile: usize, images: &mut Assets<Image>) -> StandardMaterial {
    to_material(&m.above[tile], images, true)
}
/// The material for `Blades::open`, without any shader of ours: no wind, and you pick the mesh for each distance.
pub fn plain_blades(m: &Meadow, images: &mut Assets<Image>) -> StandardMaterial {
    StandardMaterial { diffuse_transmission: m.far.through, ..blade_base(&m.tex, images) }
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
/// Only what stands within reach of the eye is an entity: one for each tile of blades, further off for each of a few larger pieces, and a few for each plant close by.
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
/// Flowers stand on squares of so many tiles from so many metres on. Each square has its own mesh with what stands there, made anew when the
/// eye crosses one of `BED_STEPS`.
const BEDS: [(i32, f32); 3] = [(8, 26.1), (4, 6.8), (1, 0.0)];
const BED_STEPS: [f32; 8] = [0.0, 3.2, 6.8, 10.6, 16.7, 26.1, 40.9, 64.2];
/// Squares the eye leaves keep their finer mesh a little longer. So one who turns back and forth makes none.
const BED_SLACK: f32 = 1.2;
/// Making meshes stops for this frame after so many seconds or so many meshes, for the engine has work with each. The rest waits and the old
/// meshes stand until then: bare ground comes first, then what gets nearer, then what the eye leaves. Only a cut makes all at once.
const BED_TIME: f32 = 0.0003;
/// The same as a resource, so that tests don't depend on how busy the computer is.
#[derive(Resource)]
struct BedTime(f32);
impl Default for BedTime {
    fn default() -> Self {
        BedTime(BED_TIME)
    }
}
const BEDS_A_FRAME: usize = 2;
/// How much room on the graphics card `MeadowPlugin` takes for flowers once, at most, in megabytes of corners and triangles. 0 takes none.
///
/// Bevy keeps meshes with corners of one size in one buffer. When a new one no longer fits, the buffer grows and all of it is copied, and that
/// frame can be long. An eye that walks fast needs more and larger squares of flowers than one that stands. So when the first flowers of a
/// field stand, the plugin works out about how much a fast walk through the thickest drifts within 160 m needs, puts an empty mesh of that
/// size on the card, and lets it go four frames later. The buffer mostly keeps the room, so a long frame on the first walk is rarer. It is an
/// estimate, and other meshes may take the room.
///
/// The buffer may grow by more than this. If your game is short of memory, insert `FlowerRoom(0.0)` before the field. A change counts from the
/// next field on. Nothing is taken without flowers in drifts, on WebGL 2, where each mesh has a buffer of its own, or on a card whose largest
/// buffer is below 1 GB: there a buffer that grows could pass that limit.
#[derive(Resource, Clone, Copy, Debug)]
pub struct FlowerRoom(pub f32);
impl Default for FlowerRoom {
    fn default() -> Self {
        FlowerRoom(80.0)
    }
}
/// Bytes of one corner of a blade on the card, and of one number of its triangles.
const CORNER: usize = 52;
const NUMBER: usize = 2;
/// Bevy lets a shared buffer grow to 512 MB, whatever the card allows. A card with less than twice that gets no room.
const LARGE_BUFFER: u64 = 1 << 30;
/// How many corners and numbers of triangles to make room for: `more` corners, with triangles as `made` has them: corners and numbers. Never more
/// bytes than the setting, an eighth of the card's largest buffer, or what Bevy still puts into a shared buffer.
fn room_for(more: f32, made: (usize, usize), setting: f32, largest_buffer: u64, shared: bool) -> (usize, usize) {
    if !shared || largest_buffer < LARGE_BUFFER || made.0 == 0 || !(setting > 0.0 && more > 0.0) { return (0, 0) }
    let own = SlabAllocatorSettings::default().large_threshold - 1;
    // Turned into a whole number, infinity becomes the largest one.
    let most = ((setting as f64 * 1048576.0) as u64).min(largest_buffer / 8).min(own) as u128;
    let made = (made.0 as u128, made.1 as u128);
    let corners = (more as u128).min(most * made.0 / (CORNER as u128 * made.0 + NUMBER as u128 * made.1));
    (corners as usize, (corners * made.1 / made.0 / 6 * 6) as usize)
}
/// An empty mesh that takes as much room as blades with so many corners and numbers. Only the size of a corner counts, not what is in it.
fn empty_mesh(corners: usize, numbers: usize) -> Mesh {
    const REST: [MeshVertexAttribute; 3] = [
        MeshVertexAttribute::new("Meadow_Room_A", 0x6d65_6164_0004, VertexFormat::Float32x4),
        MeshVertexAttribute::new("Meadow_Room_B", 0x6d65_6164_0005, VertexFormat::Float32x4),
        MeshVertexAttribute::new("Meadow_Room_C", 0x6d65_6164_0006, VertexFormat::Float32x2),
    ];
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; corners])
        .with_inserted_attribute(REST[0], vec![[0.0f32; 4]; corners])
        .with_inserted_attribute(REST[1], vec![[0.0f32; 4]; corners])
        .with_inserted_attribute(REST[2], vec![[0.0f32; 2]; corners])
        .with_inserted_indices(Indices::U16(vec![0; numbers]))
}
/// Which squares of flowers an eye at `eye` wants: metres from it, size, place and step. `from_eye` says how far a square is. A `fast` eye wants no
/// smallest squares, and each square made for all steps of its size.
fn wanted(eye: Vec2, reach: f32, fast: bool, from_eye: impl Fn(i32, IVec2) -> f32) -> Vec<(f32, i32, IVec2, usize)> {
    let wide = BEDS[0].0 as f32 * TILE;
    let (lo, hi) = (((eye - reach) / wide).floor().as_ivec2(), ((eye + reach) / wide).floor().as_ivec2());
    let mut want = vec![];
    let mut open: Vec<(usize, IVec2)> = (lo.x..=hi.x).flat_map(|x| (lo.y..=hi.y).map(move |z| (0, IVec2::new(x, z)))).collect();
    while let Some((k, c)) = open.pop() {
        let (n, from) = BEDS[k];
        let d = from_eye(n, c);
        if d >= reach { continue }
        let d = (d - BED_LEAD).max(0.0);
        if d >= from || fast && k + 2 == BEDS.len() {
            let least = if !fast { d } else if d >= from { from } else { 0.0 };
            want.push((d, n, c, BED_STEPS.iter().rposition(|s| *s <= least).unwrap()));
            continue;
        }
        let parts = n / BEDS[k + 1].0;
        open.extend((0..parts).flat_map(|x| (0..parts).map(move |z| (k + 1, c * parts + IVec2::new(x, z)))));
    }
    want
}
/// A rough count of flower corners: how many the squares `made` have, and how many an eye may want that walks fast through the thickest drifts
/// within 160 m of `eye`.
fn count_flowers(m: &Meadow, density: &Density, eye: Vec2, reach: f32, made: &[(i32, IVec2, usize)]) -> (f32, f32) {
    // Drifts are worked out once for each square of the middle size.
    const SIZE: i32 = BEDS[1].0;
    let mut blooms: HashMap<IVec2, f32> = HashMap::default();
    let corners = BED_STEPS.map(|d| m.tiles.iter().filter_map(|t| t.flowers.iter().rfind(|l| l.0 <= d).or(t.flowers.first())).map(|l| l.1.pos.len() as f32).sum::<f32>());
    let mut square = |n: i32, c: IVec2, step: usize| {
        let parts = (n / SIZE).max(1);
        let first = (c * n).div_euclid(IVec2::splat(SIZE));
        let all = (0..parts * parts).map(|i| {
            let c = first + IVec2::new(i % parts, i / parts);
            *blooms.entry(c).or_insert_with(|| { let p = (c.as_vec2() + 0.5) * SIZE as f32 * TILE; m.blooms(p).iter().sum::<f32>() * density.at(p) })
        }).sum::<f32>();
        all / (parts * parts) as f32 * (n * n) as f32 * corners[step]
    };
    let here = made.iter().map(|(n, c, step)| square(*n, *c, *step)).sum();
    let most = (-5..=5).flat_map(|z| (-5..=5).map(move |x| eye + Vec2::new(x as f32, z as f32) * 32.0)).map(|eye| {
        let from_eye = |n: i32, c: IVec2| {
            let half = n as f32 * TILE * 0.5;
            ((eye - (c.as_vec2() * 2.0 + 1.0) * half).abs() - half).max(Vec2::ZERO).length()
        };
        wanted(eye, reach, true, from_eye).into_iter().map(|(_, n, c, step)| square(n, c, step)).sum::<f32>()
    }).fold(0.0, f32::max);
    (here, most)
}
/// When more than this many squares wait, flowers don't wait for the grass.
const BEDS_WAIT: usize = 16;
/// An eye that goes further than this in one frame runs or drives: 3.6 m a second at 60 frames. Sixteen small squares for each larger one would come too
/// late for it. So the larger one stays whole, and each is made once for all steps of its size.
const BED_FAST: f32 = 0.06;
/// Squares are made this many metres before they come within reach, so that they stand when their first flower shows. An eye that moves further
/// than this in one frame did not walk: that is a cut.
const BED_AHEAD: f32 = 4.0;
/// And their finer meshes this many metres before one needs them, about what one walks while a square falls apart into sixteen.
const BED_LEAD: f32 = 1.2;
/// Metres between two places in the map of `Meadow::blooms`, and how many it takes a frame.
const BLOOM_STEP: f32 = 2.0;
const BLOOMS_A_FRAME: usize = 200;
/// Metres between two heights near the eye, where one sees whether a flower stands on the ground. `blades.wesl` has the same number, and uses
/// these heights up to 118 m.
const FINE: f32 = 1.0;
/// The heights that large pieces stand on, as the card has them: one map for the whole meadow, and below it in the same picture a finer one round
/// the eye.
#[derive(Resource, Default)]
struct Heights {
    /// Did the grass change in this frame? Then flowers wait for the next one, but never twice in a row, and not at all when many are due.
    busy: bool,
    /// Metres between two heights, the cell in the middle, and the map. The far one, then the fine one.
    maps: [(f32, Option<IVec2>, Vec<f32>); 2],
}
impl Heights {
    /// Asks for all heights that are new round the eye. Says whether there were any.
    fn follow(&mut self, eye: Vec2, step: f32, ground: &dyn Fn(Vec2) -> f32, picture: &mut dyn FnMut(usize, f32)) -> bool {
        let half = HEIGHTS / 2;
        let mut any = false;
        for (row, step) in [step, FINE].into_iter().enumerate() {
            let (s, middle, map) = &mut self.maps[row];
            let cell = (eye / step).round().as_ivec2();
            if *s == step && middle.is_some_and(|o| (o - cell).abs().max_element() < 8) { continue }
            let old = middle.replace(cell).filter(|_| *s == step);
            *s = step;
            map.resize((HEIGHTS * HEIGHTS) as usize, 0.0);
            for z in -half..half { for x in -half..half {
                let c = cell + IVec2::new(x, z);
                if old.is_some_and(|o| { let d = c - o; d.min_element() >= -half && d.max_element() < half }) { continue }
                let at = slot(c);
                map[at] = ground(c.as_vec2() * step);
                picture(row * (HEIGHTS * HEIGHTS) as usize + at, map[at]);
            } }
            any = true;
        }
        any
    }
    /// Lowest and highest ground on a rectangle, from all heights that lie on it or just beside: the card draws nothing in between that is lower
    /// or higher. And whether the fine map holds all of it, so that the answer stays.
    fn span(&self, from: Vec2, to: Vec2) -> (f32, f32, bool) {
        let (mut lo, mut hi, mut all) = (f32::MAX, f32::MIN, false);
        for (step, middle, map) in &self.maps {
            let Some(middle) = middle else { continue };
            let (a, b) = ((from / step).floor().as_ivec2(), (to / step).ceil().as_ivec2());
            let (first, last) = (*middle - HEIGHTS / 2, *middle + HEIGHTS / 2 - 1);
            all = a.cmpge(first).all() && b.cmple(last).all();
            let (a, b) = (a.max(first), b.min(last));
            for z in a.y..=b.y { for x in a.x..=b.x {
                let h = map[slot(IVec2::new(x, z))];
                (lo, hi) = (lo.min(h), hi.max(h));
            } }
        }
        (lo, hi, all)
    }
}
/// Where the maps keep this cell. They repeat.
fn slot(c: IVec2) -> usize {
    (c.y.rem_euclid(HEIGHTS) * HEIGHTS + c.x.rem_euclid(HEIGHTS)) as usize
}
/// On all that must go when the meadow goes: tiles and plants, each with what hangs below it.
#[derive(Component)]
struct Root;
/// What stands: its root, the entity with the mesh, the one for its shadow, which tile or piece, its level, and the lowest and highest ground its
/// bounds were made for.
#[derive(Clone, Copy)]
struct Stand { root: Entity, blades: Entity, shade: Option<Entity>, tile: usize, level: usize, ground: (f32, f32) }
#[derive(Default)]
struct Standing {
    eye: Option<Vec3>,
    /// By size and place: 0 for a tile, or 1 + the row in `JOINED`.
    patches: HashMap<(usize, IVec2), Stand>,
    /// Lowest and highest ground below large pieces, and whether that is the last word.
    ground: HashMap<(usize, IVec2), (f32, f32, bool)>,
    plants: HashMap<(IVec2, u32), Entity>,
}
/// Tiles keep a margin for an eye that has moved this far since the last look.
const STEP: f32 = 0.2;
/// Plants close to the eye go to lighter levels sooner than by themselves: a whole field of them stands there.
const NEAR_QUALITY: f32 = 0.5;
/// Does the ground hide this square, up to the height `top`? Looks along the lines to its corners, sides and middle, and keeps half a metre to
/// spare, for an eye on the move and for hollows between the lines.
fn behind_a_hill(map: &[f32], step: f32, eye: Vec3, corner: Vec2, wide: f32, top: f32) -> bool {
    if map.is_empty() { return false }
    let height = |p: Vec2| {
        let c = (p / step).floor();
        let f = p / step - c;
        let at = |x: i32, z: i32| map[((c.y as i32 + z).rem_euclid(HEIGHTS) * HEIGHTS + (c.x as i32 + x).rem_euclid(HEIGHTS)) as usize];
        at(0, 0).lerp(at(1, 0), f.x).lerp(at(0, 1).lerp(at(1, 1), f.x), f.y)
    };
    (0..9).all(|i| {
        let to = (corner + Vec2::new((i % 3) as f32, (i / 3) as f32) * 0.5 * wide).extend(top).xzy();
        // Only as far as the square begins: its own ground hides nothing for sure.
        let far = (to.xz() - eye.xz()).length();
        let end = (1.0 - wide * 1.5 / far).max(0.0);
        let steps = (far * end / step).ceil().max(1.0) as i32;
        (1..=steps).any(|s| { let p = eye.lerp(to, end * s as f32 / steps as f32); height(p.xz()) > p.y + 0.5 })
    })
}
/// How tile `c` lies on the ground.
fn lie(f: &MeadowField, c: IVec2, turns: u32) -> (Transform, Transform) {
    let p = (c.as_vec2() + 0.5) * TILE;
    // The plane that lies best on the ground here.
    let r = TILE * 0.35;
    let h = [Vec2::ZERO, Vec2::X * r, -Vec2::X * r, Vec2::Y * r, -Vec2::Y * r].map(|o| (f.ground)(p + o));
    let normal = Vec3::new((h[2] - h[1]) / (2.0 * r), 1.0, (h[4] - h[3]) / (2.0 * r)).normalize();
    on_slope(Vec3::new(p.x, h.iter().sum::<f32>() / 5.0, p.y), normal, turns)
}
/// On all flowers, so they go with the meadow: how many tiles wide their square is, which one, and the step it was made for.
#[derive(Component)]
#[cfg_attr(not(test), allow(dead_code))]
struct Bed(i32, IVec2, usize);
/// Do two squares share ground? Each is a size in tiles and a place. Smaller ones lie whole in a larger one.
fn share_ground(a: (i32, IVec2), b: (i32, IVec2)) -> bool {
    let (large, small) = if a.0 >= b.0 { (a, b) } else { (b, a) };
    (small.1 * small.0).div_euclid(IVec2::splat(large.0)) == large.1
}
/// A square of flowers that is made: the step it was made for, and the entity, if any stand there. Hidden while an older square still stands on
/// its ground.
#[derive(Clone, Copy)]
struct Made { step: usize, up: Option<Entity>, hidden: bool }
#[derive(Default)]
struct Beds {
    eye: Option<Vec3>,
    /// By size and place.
    stand: HashMap<(i32, IVec2), Made>,
    /// Squares that are no longer wanted. They stand until all that takes their ground is made, or flowers would be gone for some frames.
    leaving: HashMap<(i32, IVec2), Made>,
    /// Still to be made, the most urgent last.
    todo: Vec<(i32, IVec2, usize)>,
    /// Where the eye was in the last frame, and whether it was fast at the last look.
    last: Option<Vec3>,
    fast: bool,
    /// Did they wait for the grass in the last frame?
    waited: bool,
    /// The middle of the map of blooms, the map, and what of it is still to be worked out.
    middle: Option<IVec2>,
    map: Vec<u8>,
    cells: Vec<IVec2>,
    /// Room is worked out once for each field, when its first flowers stand.
    asked: bool,
}
/// The mesh that takes room, see `FlowerRoom`, and for how many frames it stays: until it was on the card.
#[derive(Resource, Default)]
struct Room(Option<(Handle<Mesh>, u8)>);
/// Where the walker is in this frame. Bevy works out `GlobalTransform` later, so after a cut it would still name the old place.
fn place(helper: &TransformHelper, (e, last): (Entity, &GlobalTransform)) -> Vec3 {
    helper.compute_global_transform(e).as_ref().unwrap_or(last).translation()
}
fn stand_flowers(mut cmd: Commands, field: Option<Res<MeadowField>>, eye: Query<(Entity, &GlobalTransform), With<Walker>>, helper: TransformHelper, mut new: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut mats: ResMut<Assets<BladeMaterial>>, high: Res<Heights>, time: Res<BedTime>, card: (Option<Res<FlowerRoom>>, Option<Res<RenderDevice>>, Option<Res<RenderAdapter>>), mut held: ResMut<Room>, mut now: Local<Beds>, old: Query<Entity, With<Bed>>) {
    // Before all that may end this early: without an eye the room must go too.
    if held.0.is_some() { held.0 = held.0.take().and_then(|(h, n)| (n > 0).then(|| (h, n - 1))); }
    let f = field.filter(|f| f.meadow.has_drifts());
    if now.eye.is_some() && f.as_ref().is_none_or(|f| f.is_changed()) {
        old.iter().for_each(|e| cmd.entity(e).despawn());
        *now = default();
        held.0 = None;
    }
    let (Some(f), Ok(eye)) = (f, eye.single()) else { return };
    let (m, e, now) = (&f.meadow, place(&helper, eye), &mut *now);
    let reach = HEADS[2].min(m.laws.fade.1);
    let cell = (Vec2::new(e.x, e.z) / BLOOM_STEP).round().as_ivec2();
    if now.middle.is_none_or(|o| (o - cell).abs().max_element() >= 8) {
        let half = HEIGHTS / 2;
        let before = now.middle.replace(cell);
        now.map.resize((HEIGHTS * HEIGHTS * 2) as usize, 0);
        let inside = |c: IVec2, o: IVec2| { let d = c - o; d.min_element() >= -half && d.max_element() < half };
        now.cells.retain(|c| inside(*c, cell));
        now.cells.extend((-half..half).flat_map(|z| (-half..half).map(move |x| cell + IVec2::new(x, z))).filter(|c| before.is_none_or(|o| !inside(*c, o))));
    }
    if !now.cells.is_empty() {
        // On a walk the new cells lie at the rim and can wait. After a cut they lie in front of the eye.
        let far = now.cells.len() > (HEIGHTS * 24) as usize;
        let some = now.cells.len().saturating_sub(if far { usize::MAX } else { BLOOMS_A_FRAME });
        for c in now.cells.drain(some..) {
            let at = (c.y.rem_euclid(HEIGHTS) * HEIGHTS + c.x.rem_euclid(HEIGHTS)) as usize * 2;
            let b = m.blooms(c.as_vec2() * BLOOM_STEP);
            now.map[at..at + 2].copy_from_slice(&b.map(|b| (b * 255.0).round() as u8));
        }
        if now.cells.is_empty() {
            if let Some(mut i) = images.get_mut(&f.handles.blooms) { i.data = Some(now.map.clone()) }
            mats.get_mut(&f.handles.far);
        }
    }
    // How far the eye went in this one frame, and not since the last look. `None` is the first look, and that is like a cut.
    let went = now.last.replace(e).map(|o| o.distance(e));
    let cut = went.is_none_or(|d| d > BED_AHEAD);
    let fast = !cut && went.is_some_and(|d| d > BED_FAST);
    if cut || fast != now.fast || now.eye.is_none_or(|o| o.distance(e) >= STEP) {
        now.fast = fast;
        now.eye = Some(e);
        let from_eye = |n: i32, c: IVec2| {
            let half = n as f32 * TILE * 0.5;
            let mid = (c.as_vec2() * 2.0 + 1.0) * half;
            ((Vec2::new(e.x, e.z) - mid).abs() - half).max(Vec2::ZERO).extend((e.y - (f.ground)(mid)).max(0.0) * 0.7).length()
        };
        let want = wanted(Vec2::new(e.x, e.z), reach + BED_AHEAD, fast, from_eye);
        let mut had = std::mem::take(&mut now.stand);
        had.extend(now.leaving.drain());
        let mut late: Vec<(f32, i32, IVec2, usize)> = vec![];
        for (d, n, c, step) in &want {
            let have = had.remove(&(*n, *c));
            if let Some(h) = have { now.stand.insert((*n, *c), h); }
            // Blades past their step have no width, so a finer mesh than needed looks the same.
            let right = have.is_some_and(|h| h.step == *step || h.step < *step && *d < BED_STEPS[h.step + 1] * BED_SLACK);
            if !right { late.push((*d, *n, *c, *step)) }
        }
        for (k, h) in had {
            // Nobody has seen a hidden one.
            match h.up { Some(e) if h.hidden => cmd.entity(e).despawn(), Some(_) => { now.leaving.insert(k, h); } None => {} }
        }
        // Ground with nothing on it comes first, then squares that need more blades, then those that need fewer. An old square stands until all
        // its parts are made, so its parts come one after the other, and the old square nearest the eye first.
        let mut late: Vec<((u8, f32, i32, i32, f32), (f32, i32, IVec2, usize))> = late.into_iter().map(|l| {
            let own = now.stand.get(&(l.1, l.2)).map(|h| ((l.1, l.2), h.step));
            let old = own.into_iter().chain(now.leaving.iter().filter(|o| share_ground(*o.0, (l.1, l.2))).map(|o| (*o.0, o.1.step))).max_by_key(|o| (o.1, o.0.0));
            let Some(((n, c), step)) = old else { return ((0, l.0, 0, 0, 0.0), l) };
            ((if step > l.3 { 1 } else { 2 }, from_eye(n, c), c.x, c.y, l.0), l)
        }).collect();
        late.sort_by(|(a, _), (b, _)| (b.0, b.2, b.3).cmp(&(a.0, a.2, a.3)).then(b.4.total_cmp(&a.4)));
        late.sort_by(|(a, _), (b, _)| b.0.cmp(&a.0).then(b.1.total_cmp(&a.1)));
        now.todo = late.into_iter().map(|(_, l)| (l.1, l.2, l.3)).collect();
    }
    let start = bevy::platform::time::Instant::now();
    let mut made = 0;
    let mut size = (0, 0);
    let mut fresh = vec![];
    now.waited = high.busy && !cut && !now.waited && now.todo.len() <= BEDS_WAIT;
    while !now.waited && let Some((n, c, step)) = now.todo.pop() {
        let before = now.stand.remove(&(n, c));
        if let Some(e) = before.and_then(|b| b.up) { cmd.entity(e).despawn() }
        let hidden = now.leaving.keys().any(|l| share_ground(*l, (n, c)));
        let sight = if hidden { Visibility::Hidden } else { Visibility::Inherited };
        let b = m.flowers(c.x * n, c.y * n, n, BED_STEPS[step], |p| f.density.at(p));
        size = (size.0 + b.pos.len(), size.1 + b.idx.len());
        if !now.asked { fresh.push((n, c, step)) }
        let up = (!b.idx.is_empty()).then(|| {
            let mesh = Mesh3d(new.add(blades_mesh(&b)));
            if n == 1 {
                // It lies as the tile of grass does.
                let (outer, inner) = lie(&f, c, 0);
                let mat = MeshMaterial3d(f.handles.material.clone());
                if inner == Transform::IDENTITY { return cmd.spawn((Bed(n, c, step), Patch, TransmittedShadowReceiver, mesh, mat, outer, sight)).id() }
                return cmd.spawn((Bed(n, c, step), outer, sight)).with_child((Patch, TransmittedShadowReceiver, mesh, mat, inner)).id();
            }
            let half = n as f32 * TILE * 0.5;
            let mid = (c.as_vec2() * 2.0 + 1.0) * half;
            let (lo, hi, _) = high.span(mid - half, mid + half);
            let (lo, hi) = (lo - 0.5, hi + 1.5);
            let bounds = Aabb::from_min_max(Vec3::new(-half - 0.5, lo, -half - 0.5), Vec3::new(half + 0.5, hi, half + 0.5));
            cmd.spawn((Bed(n, c, step), Patch, TransmittedShadowReceiver, mesh, MeshMaterial3d(f.handles.far.clone()), Transform::from_xyz(mid.x, 0.0, mid.y), sight, bounds, NoAutoAabb)).id()
        });
        made += up.is_some() as usize;
        now.stand.insert((n, c), Made { step, up, hidden });
        if !cut && (made >= BEDS_A_FRAME || start.elapsed().as_secs_f32() > time.0) { break }
    }
    if size.0 > 0 && !now.asked && let (Some(room), Some(device), Some(adapter)) = card {
        now.asked = true;
        let shared = adapter.get_downlevel_capabilities().flags.contains(DownlevelFlags::BASE_VERTEX);
        let largest = device.limits().max_buffer_size;
        if room_for(1.0e9, size, room.0, largest, shared).0 > 0 {
            let (here, most) = count_flowers(m, &f.density, Vec2::new(e.x, e.z), reach + BED_AHEAD, &fresh);
            // A tenth more, for squares that stand until their parts are made. What stands already has its room.
            let more = if here > 0.0 { size.0 as f32 * (most * 1.1 / here - 1.0) } else { 0.0 };
            let (corners, numbers) = room_for(more, size, room.0, largest, shared);
            if corners > 0 { held.0 = Some((new.add(empty_mesh(corners, numbers)), 3)); }
        }
    }
    // Old squares go in the frame in which the last of what takes their ground is there, and that shows itself.
    if !now.leaving.is_empty() {
        let (todo, stand) = (&now.todo, &mut now.stand);
        now.leaving.retain(|l, h| {
            let waits = todo.iter().any(|t| share_ground(*l, (t.0, t.1)));
            if !waits && let Some(e) = h.up { cmd.entity(e).despawn() }
            waits
        });
        for (k, h) in stand.iter_mut().filter(|s| s.1.hidden) {
            if now.leaving.keys().any(|l| share_ground(*l, *k)) { continue }
            h.hidden = false;
            if let Some(e) = h.up { cmd.entity(e).insert(Visibility::Inherited); }
        }
    }
}
#[allow(clippy::type_complexity)]
fn stand_up(mut cmd: Commands, field: Option<Res<MeadowField>>, eye: Query<(Entity, &GlobalTransform), With<Walker>>, helper: TransformHelper, mut meshes: Query<&mut Mesh3d, With<Patch>>, mut mats: ResMut<Assets<BladeMaterial>>, mut images: ResMut<Assets<Image>>, mut high: ResMut<Heights>, mut now: Local<Standing>, old: Query<Entity, With<Root>>) {
    high.busy = false;
    let Some(f) = field else {
        if now.eye.take().is_some() { old.iter().for_each(|e| cmd.entity(e).despawn()); *now = default() }
        return;
    };
    if f.is_changed() {
        old.iter().for_each(|e| cmd.entity(e).despawn());
        *now = default();
        *high = default();
        // Without plants to take over close by, blades go on up to the eye. A negative near says so.
        for h in [&f.handles.material, &f.handles.far] { if let Some(mut m) = mats.get_mut(h) { m.extension.laws.a.x = f.meadow.laws.near * if f.covers.is_empty() { -1.0 } else { 1.0 } } }
    }
    if f.meadow.is_empty() { return }
    let Ok(eye) = eye.single() else { return };
    let e = place(&helper, eye);
    if now.eye.is_some_and(|o| o.distance(e) < STEP) { return }
    now.eye = Some(e);
    high.busy = true;
    let m = &f.meadow;
    let here = Vec2::new(e.x, e.z) / TILE;
    let middle = |c: IVec2| (c.as_vec2() + 0.5) * TILE;
    let within = |r: f32| {
        let n = (r / TILE).ceil() as i32 + 1;
        let c0 = here.floor().as_ivec2();
        (-n..=n).flat_map(move |x| (-n..=n).map(move |z| c0 + IVec2::new(x, z))).filter(move |c| (c.as_vec2() + 0.5 - here).length() * TILE < r)
    };
    // Heights round the eye, for the large pieces.
    let step = height_step(m);
    let mut new = vec![];
    if high.follow(Vec2::new(e.x, e.z), step, &*f.ground, &mut |at, h| new.push((at * 4, h))) {
        if let Some(mut map) = images.get_mut(&f.handles.heights) && let Some(data) = map.data.as_mut() { for (at, h) in new { data[at..at + 4].copy_from_slice(&h.to_le_bytes()) } }
        // Bevy binds the new picture only when the material asks again.
        mats.get_mut(&f.handles.far);
    }
    let reach = m.laws.fade.1;
    let size = |k: usize| if k == 0 { 1 } else { JOINED[k - 1].0 };
    // From the eye to the nearest point of a square of this many tiles.
    let gap = |k: usize, c: IVec2, lo: f32, hi: f32| {
        let half = size(k) as f32 * TILE * 0.5;
        let mid = (c.as_vec2() * 2.0 + 1.0) * half;
        let flat = ((Vec2::new(e.x, e.z) - mid).abs() - half).max(Vec2::ZERO);
        flat.extend((e.y - hi).max(lo - e.y).max(0.0)).length()
    };
    // The largest squares first. One that is too near falls apart into the next smaller ones.
    let mut want: Vec<(usize, IVec2, f32, f32)> = vec![];
    let mut open: Vec<(usize, IVec2)> = vec![];
    let top = JOINED.len();
    let wide = size(top) as f32 * TILE;
    let (from, to) = (((Vec2::new(e.x, e.z) - reach) / wide).floor().as_ivec2(), ((Vec2::new(e.x, e.z) + reach) / wide).floor().as_ivec2());
    for x in from.x..=to.x { for z in from.y..=to.y { open.push((top, IVec2::new(x, z))) } }
    if now.ground.len() > 4000 { now.ground.clear() }
    while let Some((k, c)) = open.pop() {
        let n = size(k);
        let a = c.as_vec2() * n as f32 * TILE;
        // Nothing grows here. A plant may be rooted anywhere on it.
        if f.density.most(a, a + n as f32 * TILE) <= 0.0 { continue }
        let known = now.ground.entry((k, c)).or_insert((0.0, 0.0, false));
        if !known.2 { *known = high.span(a, a + n as f32 * TILE) }
        let (lo, hi, _) = *known;
        let d = gap(k, c, lo, hi);
        if d > reach { continue }
        if k > 0 && d < JOINED[k - 1].1 {
            let parts = n / size(k - 1);
            for x in 0..parts { for z in 0..parts { open.push((k - 1, c * parts + IVec2::new(x, z))) } }
            continue;
        }
        if k == top && d > JOINED[k - 1].1 && behind_a_hill(&high.maps[0].2, step, e, a, n as f32 * TILE, hi + m.far.tall * 2.0) { continue }
        want.push((k, c, lo, hi));
    }
    // Shadows come from four in ten blades, as the shader has it. The mesh for 1.8 times the distance holds at least those.
    let shade_of = |levels: &[(f32, Handle<Mesh>)], l: usize| { let from = levels[l].0.max(1.5) * 1.8; levels.iter().rfind(|s| s.0 <= from).unwrap_or(&levels[0]).1.clone() };
    // The mesh lies flat and the card lifts it, so Bevy must hear how high it goes. Blades hang over the edge a little.
    let bounds = |k: usize, lo: f32, hi: f32| {
        let (half, more) = (size(k) as f32 * TILE * 0.5 + 1.0, 0.3);
        Aabb::from_min_max(Vec3::new(-half, lo - more, -half), Vec3::new(half, hi + more + m.far.tall * 2.0, half))
    };
    let mut left = std::mem::take(&mut now.patches);
    for (k, c, lo, hi) in want {
        let levels = |tile: usize| if k == 0 { &f.handles.tiles[tile] } else { &f.handles.pieces[k - 1][tile] };
        let level = |tile: usize| { let d = gap(k, c, lo, hi); levels(tile).iter().rposition(|l| l.0 <= d).unwrap_or(0) };
        if let Some(s) = left.remove(&(k, c)) {
            let l = level(s.tile);
            if l != s.level {
                if let Ok(mut mesh) = meshes.get_mut(s.blades) { mesh.0 = levels(s.tile)[l].1.clone() }
                if let Some(e) = s.shade && let Ok(mut mesh) = meshes.get_mut(e) { mesh.0 = shade_of(levels(s.tile), l) }
            }
            // Close by the ground has finer heights, and may go lower and higher than it seemed from afar.
            if k > 0 && s.ground != (lo, hi) { for e in [Some(s.root), s.shade].into_iter().flatten() { cmd.entity(e).insert(bounds(k, lo, hi)); } }
            now.patches.insert((k, c), Stand { level: l, ground: (lo, hi), ..s });
            continue;
        }
        let n = size(k);
        if k > 0 {
            let row = REPEAT / n;
            let tile = (c.x.rem_euclid(row) * row + c.y.rem_euclid(row)) as usize;
            if levels(tile).is_empty() { continue }
            let l = level(tile);
            let half = n as f32 * TILE * 0.5;
            let mid = (c.as_vec2() * 2.0 + 1.0) * half;
            let bounds = bounds(k, lo, hi);
            let root = cmd.spawn((Root, Patch, TransmittedShadowReceiver, Mesh3d(levels(tile)[l].1.clone()), MeshMaterial3d(f.handles.far.clone()), Transform::from_xyz(mid.x, 0.0, mid.y), bounds, NoAutoAabb)).id();
            // The largest pieces stand farther off than shadows usually reach, and cast their own.
            let shade = (k < top).then(|| {
                cmd.entity(root).insert(NotShadowCaster);
                cmd.spawn((Patch, Mesh3d(shade_of(levels(tile), l)), MeshMaterial3d(f.handles.far.clone()), Transform::IDENTITY, bounds, NoAutoAabb, RenderLayers::layer(crate::SHADOW_ONLY), ChildOf(root))).id()
            });
            now.patches.insert((k, c), Stand { root, blades: root, shade, tile, level: l, ground: (lo, hi) });
            continue;
        }
        let (tile, turns) = m.at(c.x, c.y);
        let l = level(tile);
        let (outer, inner) = lie(&f, c, turns);
        let blades = (Patch, TransmittedShadowReceiver, Mesh3d(levels(tile)[l].1.clone()), MeshMaterial3d(f.handles.material.clone()), NotShadowCaster);
        let shade = (Patch, Mesh3d(shade_of(levels(tile), l)), MeshMaterial3d(f.handles.material.clone()), RenderLayers::layer(crate::SHADOW_ONLY));
        // Level ground needs no second entity.
        let (root, blades) = if inner == Transform::IDENTITY { let id = cmd.spawn((Root, blades, outer)).id(); (id, id) } else {
            let up = cmd.spawn((Root, outer, Visibility::default())).id();
            (up, cmd.spawn((blades, inner, ChildOf(up))).id())
        };
        let shade = Some(cmd.spawn((shade, inner, ChildOf(root))).id());
        now.patches.insert((k, c), Stand { root, blades, shade, tile, level: l, ground: (lo, hi) });
    }
    for s in left.into_values() { cmd.entity(s.root).despawn() }

    let mut left = std::mem::take(&mut now.plants);
    let near = m.laws.near;
    let to = change_over(near);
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
                let up = m.laws.grown(0.0, f.density.at(at.xz()) * m.drift(q.layer, at.xz()), m.tiles[tile].rank(i));
                if up <= 0.0 { continue }
                let t = Transform { translation: at, rotation: spin * q.rot, scale: q.scale * Vec3::new(1.0, m.lift(tile, i) * (0.4 + 0.6 * up) * (1.0 + 0.6 * m.broad(at.xz(), at.distance(e)).y), 1.0) };
                let id = cmd.spawn((Root, t, Visibility::default())).with_children(|k| {
                    cover_parts(&f.covers[q.layer], q.variant, NEAR_QUALITY, |(mesh, mat, range, layer), casts| {
                        let Some(range) = real_until(range, &to) else { return };
                        let mut e = k.spawn((mesh, mat, range, layer));
                        e.insert(TransmittedShadowReceiver);
                        if !casts { e.insert(NotShadowCaster); }
                    });
                }).id();
                now.plants.insert(key, id);
            }
        }
    }
    for id in left.into_values() { cmd.entity(id).despawn() }
}
/// Bevy fades by leaving out pixels in a fixed pattern, and whoever stands still sees it. So the change-over is short, 8 cm at 1.1 m:
/// only a few plants are in it at a time, and at walking pace each one for a twelfth of a second. The blades grow in over a longer way.
fn change_over(near: f32) -> std::ops::Range<f32> {
    near * 1.01..near * 1.08
}
/// Where one level of a real plant shows, if the blades take over at `to`. None: this level never does. Only a level that is whole before `to`
/// counts, and the last of those stays until then, so no two levels go at once, wherever a game sets `near`.
fn real_until(level: VisibilityRange, to: &std::ops::Range<f32>) -> Option<VisibilityRange> {
    if level.start_margin.end > to.start { return None }
    let end_margin = if level.end_margin.end > to.start { to.clone() } else { level.end_margin.clone() };
    Some(VisibilityRange { end_margin, ..level })
}
pub struct MeadowPlugin;
impl Plugin for MeadowPlugin {
    fn build(&self, app: &mut App) {
        bevy::shader::load_shader_library!(app, "field.wesl");
        bevy::shader::load_shader_library!(app, "blades.wesl");
        embedded_asset!(app, "meadow.wesl");
        embedded_asset!(app, "meadow_prepass.wesl");
        embedded_asset!(app, "turf.wesl");
        app.add_plugins((MaterialPlugin::<BladeMaterial>::default(), MaterialPlugin::<TurfMaterial>::default())).init_resource::<Heights>().init_resource::<BedTime>().init_resource::<FlowerRoom>().init_resource::<Room>().add_systems(PostUpdate, ((stand_up, stand_flowers).chain().before(bevy::transform::TransformSystems::Propagate).before(AssetEventSystems), (follow_size, pick_levels).chain().after(bevy::transform::TransformSystems::Propagate).before(VisibilitySystems::CalculateBounds).before(VisibilitySystems::VisibilityPropagate))).add_systems(PostUpdate, blow);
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
        app.insert_resource(Assets::<BladeMaterial>::default()).insert_resource(Assets::<Image>::default()).init_resource::<Heights>().add_systems(Update, stand_up);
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
    /// Through the seam a plant is drawn twice, in the seam one real level only, and one mesh casts its shadow all the way.
    /// Waves that fit just between two heights of the far map. Near the eye the fine one holds them, and no crest sticks out of a piece's bounds.
    #[test]
    fn short_waves_of_the_ground_are_not_lost() {
        let ground = |p: Vec2| 0.5 * (p.x * std::f32::consts::FRAC_PI_4).sin();
        let mut h = Heights::default();
        for eye in [Vec2::ZERO, Vec2::new(37.0, -9.0), Vec2::new(-4000.0, 9000.0)] {
            assert!(h.follow(eye, 4.0, &ground, &mut |_, _| {}));
            assert!(!h.follow(eye + 1.0, 4.0, &ground, &mut |_, _| {}), "asks again for what it has");
            let at = |p: Vec2| {
                let c = (p / FINE).floor();
                let (f, c) = (p / FINE - c, c.as_ivec2());
                let h = |x, z| h.maps[1].2[slot(c + IVec2::new(x, z))];
                h(0, 0).lerp(h(1, 0), f.x).lerp(h(0, 1).lerp(h(1, 1), f.x), f.y)
            };
            for i in 0..4000 {
                let p = eye + Vec2::new((i % 63) as f32 * 3.77 - 117.0, (i / 63) as f32 * 3.71 - 117.0);
                assert!((at(p) - ground(p)).abs() < 0.05, "{} instead of {} at {p}", at(p), ground(p));
            }
            let (lo, hi, sure) = h.span(eye + 10.0, eye + 18.0);
            assert!(sure && lo < -0.49 && hi > 0.49, "{lo} to {hi}");
            assert!(!h.span(eye + 100.0, eye + 200.0).2);
        }
    }
    /// The room for flowers keeps to the setting with its triangles counted in, and is none on small cards and where meshes share no buffer.
    #[test]
    fn room_for_flowers_is_bounded() {
        const MB: u64 = 1 << 20;
        let bytes = |(corners, numbers): (usize, usize)| (corners * CORNER + numbers * NUMBER) as u64;
        for made in [(375, 498), (10, 16), (4, 6), (3, 9), (1_000_003, 1_600_005)] {
            for (setting, largest, most) in [(80.0, 4096 * MB, 80 * MB), (80.0, 1024 * MB, 80 * MB), (256.0, 1024 * MB, 128 * MB), (1200.0, 1024 * MB, 128 * MB), (f32::INFINITY, 65536 * MB, 256 * MB)] {
                let got = room_for(f32::MAX, made, setting, largest, true);
                assert!(bytes(got) <= most && bytes(got) + 200 > most && got.1 % 6 == 0, "{made:?} at {setting}: {got:?} is {} bytes", bytes(got));
            }
        }
        assert_eq!(room_for(1000.0, (10, 15), 80.0, 1024 * MB, true), (1000, 1500));
        for (setting, largest, shared) in [(80.0, 1023 * MB, true), (80.0, 256 * MB, true), (0.0, 4096 * MB, true), (-1.0, 4096 * MB, true), (f32::NAN, 4096 * MB, true), (80.0, 4096 * MB, false)] {
            assert_eq!(room_for(1.0e9, (10, 16), setting, largest, shared), (0, 0));
        }
        for more in [-5.0, 0.0, f32::NAN] { assert_eq!(room_for(more, (10, 16), 80.0, 4096 * MB, true), (0, 0)); }
        let one = |v| vec![v; 3];
        let b = Blades { pos: one(Vec3::ZERO), nrm: one(Vec3::Y), spread: one(Vec3::ZERO), uv: vec![default(); 3], aux: vec![default(); 3], root: vec![default(); 3], rank: vec![default(); 3], idx: vec![0, 1, 2], ..default() };
        assert_eq!((blades_mesh(&b).get_vertex_size() as usize, empty_mesh(3, 3).get_vertex_size() as usize), (CORNER, CORNER));
        // Triangles: 16 bits and a multiple of 4 bytes, or 32 bits where 16 cannot name all corners.
        let many = |corners: usize, tris: usize| Blades { pos: vec![Vec3::ZERO; corners], nrm: vec![Vec3::Y; corners], spread: vec![Vec3::ZERO; corners], uv: vec![default(); corners], aux: vec![default(); corners], root: vec![default(); corners], rank: vec![default(); corners], idx: [0, 1, 2].repeat(tris), ..default() };
        for (corners, tris, want) in [(3, 683, 684 * 6), (3, 684, 684 * 6), (65_535, 1, 12), (65_536, 1, 12)] {
            let (b, wide) = (many(corners, tris), corners > 65_535);
            let m = blades_mesh(&b);
            assert_eq!((m.get_index_buffer_bytes().unwrap().len(), matches!(m.indices(), Some(Indices::U32(_)))), (want, wide), "{corners} corners, {tris} triangles");
            assert_eq!(blades_bytes(&b), corners * CORNER + want);
        }
    }
    /// The mesh that took the room goes after a few frames, also when the eye is gone by then or there are two.
    #[test]
    fn room_goes_without_an_eye() {
        for eyes in [0, 1, 2] {
            let mut app = App::new();
            let mut meshes = Assets::<Mesh>::default();
            let held = meshes.add(empty_mesh(3, 3));
            let id = held.id();
            app.insert_resource(Assets::<BladeMaterial>::default()).insert_resource(Assets::<Image>::default()).insert_resource(meshes).init_resource::<Heights>().init_resource::<BedTime>();
            for _ in 0..eyes { app.world_mut().spawn((Walker, Transform::default(), GlobalTransform::default())); }
            // The system keeps the mesh in its own memory, so the test hands it over there.
            let mut held = Some(held);
            app.add_systems(Update, (move |mut b: ResMut<Room>| if let Some(h) = held.take() { b.0 = Some((h, 3)) }).before(stand_flowers)).init_resource::<Room>().add_systems(Update, stand_flowers);
            app.update();
            assert!(app.world().resource::<Room>().0.as_ref().is_some_and(|r| r.0.id() == id));
            for _ in 0..4 { app.update(); }
            assert!(app.world().resource::<Room>().0.is_none(), "{eyes} eyes: the room stays");
        }
    }
    /// What a corner holds packed is what the core worked out: nothing is cut off.
    #[test]
    fn packed_corners_keep_their_place() {
        use artifactgen::cover::Species;
        let layer = |species| Layer { amount: 1.0, plant: CoverParams { species, flowers: 1.0, texture_size: 256, variants: 1, ..Default::default() } };
        let layers = [layer(Species::Meadow), layer(Species::Dandelion), layer(Species::Daisy)];
        let covers: Vec<_> = layers.iter().map(|l| Arc::new(generate_cover(&l.plant))).collect();
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..Default::default() });
        let m = meadow(&MeadowParams { variants: 2, ..Default::default() }, &layers, &covers, &soil);
        // With how many metres an edge may move, as half a number is not exact: none by a tenth of a millimetre close by. There a short blade is
        // up to 1.8 times as wide, and a head of a flower 1.2 times. Far off they grow more, where a pixel is centimetres.
        const GRASS: f32 = 1e-5;
        const FLOWER: f32 = 8e-5;
        let mut all = vec![(GRASS, m.piece(0, 0, REPEAT, 90.0)), (GRASS, m.piece(4, 4, 4, 12.0)), (FLOWER, m.flowers(0, 0, 8, 26.1, |_| 1.0)), (FLOWER, m.flowers(0, 0, 4, 0.0, |_| 1.0))];
        all.extend(m.tiles.iter().map(|t| (GRASS, t.levels[0].1.clone())));
        for (limit, b) in &all {
            assert!(!b.pos.is_empty());
            let mut most = 0.0f32;
            for i in 0..b.pos.len() {
                let whole = [b.uv[i].x, b.uv[i].y, b.aux[i].y, b.rank[i].x];
                assert!(whole.iter().all(|x| (0.0..=1.0).contains(x)), "{whole:?} would be cut off");
                assert!((b.nrm[i].length() - 1.0).abs() < 1e-3, "normal {}", b.nrm[i]);
                most = most.max(Vec3::from(b.spread[i].to_array().map(|x| half::f16::from_f32(x).to_f32() - x)).length());
            }
            assert!(most < *limit, "an edge moves by {most} m");
        }
    }
    /// Flowers come a few in a frame, go when the eye leaves, and are the same when it comes back.
    #[test]
    fn flowers_come_a_few_at_a_time_and_go_again() {
        use artifactgen::cover::Species;
        let layers = [Layer { amount: 1.0, plant: CoverParams { species: Species::Dandelion, flowers: 1.0, texture_size: 256, variants: 1, ..Default::default() } }];
        let covers = [Arc::new(generate_cover(&layers[0].plant))];
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..Default::default() });
        let m = Arc::new(meadow(&MeadowParams { variants: 1, fade: (60.0, 100.0), ..Default::default() }, &layers, &covers, &soil));
        assert!(m.bloom[1] > 0.0);
        let here: Vec<_> = wanted(Vec2::ZERO, 94.0, false, |n, c| ((c.as_vec2() * 2.0 + 1.0) * n as f32 * TILE * 0.5).length()).into_iter().map(|w| (w.1, w.2, w.3)).collect();
        let (now, most) = count_flowers(&m, &Density::full(), Vec2::ZERO, 94.0, &here);
        assert!((1.2..20.0).contains(&(most / now)), "a fast walk needs {} times the room", most / now);
        assert_eq!(count_flowers(&m, &Density { data: vec![0], ..Density::full() }, Vec2::ZERO, 94.0, &here), (0.0, 0.0), "room where nothing grows");
        let mut app = App::new();
        app.insert_resource(Assets::<BladeMaterial>::default()).insert_resource(Assets::<Image>::default()).insert_resource(Assets::<Mesh>::default()).init_resource::<Heights>().init_resource::<Room>().insert_resource(BedTime(f32::INFINITY)).add_systems(Update, (stand_up, stand_flowers).chain());
        let density = Density::full();
        let (mut meshes, mut images) = (Assets::<Mesh>::default(), Assets::<Image>::default());
        let h = upload_meadow(&m, &density, &mut meshes, &mut app.world_mut().resource_mut::<Assets<BladeMaterial>>(), &mut images);
        // The eye sits on a body, and the body moves.
        let body = app.world_mut().spawn(Transform::default()).id();
        app.world_mut().spawn((Walker, Transform::from_xyz(0.0, 1.5, 0.0), ChildOf(body)));
        app.insert_resource(MeadowField { meadow: m.clone(), handles: h, covers: vec![], density, ground: Box::new(|_| 0.0) });
        // Each square is a mesh with a place.
        let stand = |app: &mut App| {
            let mut all: Vec<[i32; 3]> = app.world_mut().query_filtered::<&Transform, With<Bed>>().iter(app.world()).map(|t| (t.translation * 10.0).round().as_ivec3().to_array()).collect();
            all.sort();
            all
        };
        app.update();
        let first = stand(&mut app);
        assert!((20..400).contains(&first.len()), "{} squares", first.len());
        let mut last: std::collections::HashSet<Entity> = app.world_mut().query_filtered::<Entity, With<Bed>>().iter(app.world()).collect();
        let mut grow: HashMap<IVec2, bool> = HashMap::default();
        let mut most: HashMap<i32, f32> = HashMap::default();
        let mut go = |app: &mut App, x: f32, turn: f32, jump: bool, late: f32| {
            *app.world_mut().get_mut::<Transform>(body).unwrap() = Transform::from_xyz(x, 0.0, 0.0).with_rotation(Quat::from_rotation_y(turn));
            app.update();
            let now: std::collections::HashSet<Entity> = app.world_mut().query_filtered::<Entity, With<Bed>>().iter(app.world()).collect();
            let new = now.difference(&last).count();
            assert!(jump || new <= BEDS_A_FRAME, "{new} new squares in one frame at {x}");
            last = now;
            // Whatever grows near the eye is there in every frame, and only once.
            let beds: Vec<(i32, IVec2, usize)> = app.world_mut().query::<(&Bed, &Visibility)>().iter(app.world()).filter(|b| *b.1 != Visibility::Hidden).map(|b| (b.0.0, b.0.1, b.0.2)).collect();
            // How many metres too near a mesh is, for the blades it left out. After a cut none is.
            for (n, c, step) in &beds {
                let half = *n as f32 * TILE * 0.5;
                let mid = (c.as_vec2() * 2.0 + 1.0) * half;
                let d = ((Vec2::new(x, 0.0) - mid).abs() - half).max(Vec2::ZERO).extend(1.5 * 0.7).length();
                let lack = BED_STEPS[*step] - d;
                assert!(lack <= late, "flowers for {} m at {d} m, for an eye at {x}", BED_STEPS[*step]);
                let m = most.entry((late * 100.0) as i32).or_insert(0.0f32);
                *m = m.max(lack);
            }
            let seen: Vec<(i32, IVec2)> = beds.iter().map(|b| (b.0, b.1)).collect();
            let mid = (x / TILE).floor() as i32;
            for i in mid - 14..=mid + 14 { for j in -14..=14 {
                let c = IVec2::new(i, j);
                let there = seen.iter().filter(|s| share_ground(**s, (1, c))).count();
                assert!(there <= 1, "{there} squares on tile {c} for an eye at {x}");
                let grows = *grow.entry(c).or_insert_with(|| m.flowers(i, j, 1, HEADS[2], |_| 1.0).tris() > 0);
                assert!(there == 1 || !grows, "no flowers on tile {c} for an eye at {x}");
            } }
        };
        // The last number is how many metres late a mesh may be. The clock is off here, so each run gives the same.
        // There at a walk, back again backwards,
        for i in 0..=300 { go(&mut app, i as f32 * 0.05, 0.0, false, 0.25) }
        for i in (0..=300).rev() { go(&mut app, i as f32 * 0.05, 0.0, false, 0.25) }
        // The same at a run, and once more while the head turns fast.
        for i in 0..=300 { go(&mut app, i as f32 * 0.1, 0.0, false, 0.5) }
        for i in (0..=300).rev() { go(&mut app, i as f32 * 0.1, 0.0, false, 0.5) }
        for i in 0..=300 { go(&mut app, i as f32 * 0.07, i as f32 * 0.8, false, 0.5) }
        // So fast that the grass changes in every frame, and flowers never find a quiet one.
        for i in 0..=600 { go(&mut app, 21.0 - i as f32 * 0.25, 0.0, false, 0.5) }
        for i in 0..=600 { go(&mut app, -129.0 + i as f32 * 0.25, 0.0, false, 0.5) }
        // As fast as a car.
        for i in 0..=100 { go(&mut app, 21.0 + i as f32 * 0.5, 0.0, false, 10.0) }
        // Jumps, short and long, also in the middle of the work for the one before.
        for x in [80.0, 95.0, 60.0, 0.0, 5000.0, 5030.0, 0.0] {
            go(&mut app, x, 0.0, true, 0.0);
            for i in 1..4 { go(&mut app, x + i as f32 * 0.1, 0.0, false, 0.5) }
        }
        // Just below what counts as a cut, and just above, after a small step that the meadow does not look at.
        for (to, cut) in [(4.03, false), (-3.98, true)] {
            for _ in 0..100 { go(&mut app, 0.0, 0.0, false, 5.0) }
            go(&mut app, 0.05, 0.0, false, 0.5);
            go(&mut app, to, 0.0, cut, if cut { 0.0 } else { 5.0 });
            for _ in 0..100 { go(&mut app, to, 0.0, false, 5.0) }
            // Back in two steps, or that would be a cut too.
            go(&mut app, to * 0.5, 0.0, false, 5.0);
        }
        for _ in 0..400 { go(&mut app, 0.0, 0.0, false, 5.0) }
        println!("allowed (cm) and real (m) delay of a mesh: {most:?}");
        assert_eq!(stand(&mut app), first, "there and back again");
        app.world_mut().remove_resource::<MeadowField>();
        app.update();
        assert!(stand(&mut app).is_empty());
    }
    /// Where a meadow ends after a few metres, whole rows of small squares come into reach together. They are made ahead, two in a frame.
    #[test]
    fn a_short_meadow_makes_two_squares_a_frame() {
        use artifactgen::cover::Species;
        let layers = [Layer { amount: 1.0, plant: CoverParams { species: Species::Dandelion, flowers: 1.0, texture_size: 256, variants: 1, ..Default::default() } }];
        let covers = [Arc::new(generate_cover(&layers[0].plant))];
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..Default::default() });
        let m = Arc::new(meadow(&MeadowParams { variants: 1, fade: (2.0, 4.59), ..Default::default() }, &layers, &covers, &soil));
        let mut app = App::new();
        app.insert_resource(Assets::<BladeMaterial>::default()).insert_resource(Assets::<Image>::default()).insert_resource(Assets::<Mesh>::default()).init_resource::<Heights>().init_resource::<Room>().insert_resource(BedTime(f32::INFINITY)).add_systems(Update, (stand_up, stand_flowers).chain());
        let (mut meshes, mut images) = (Assets::<Mesh>::default(), Assets::<Image>::default());
        let h = upload_meadow(&m, &Density::full(), &mut meshes, &mut app.world_mut().resource_mut::<Assets<BladeMaterial>>(), &mut images);
        let eye = app.world_mut().spawn((Walker, Transform::from_xyz(0.0, 1.5, 0.0))).id();
        app.insert_resource(MeadowField { meadow: m.clone(), handles: h, covers: vec![], density: Density::full(), ground: Box::new(|_| 0.0) });
        app.update();
        let beds = |app: &mut App| app.world_mut().query::<(Entity, &Bed, &Visibility)>().iter(app.world()).map(|b| (b.0, b.1.0, b.1.1, *b.2 != Visibility::Hidden)).collect::<Vec<_>>();
        let mut last: std::collections::HashSet<Entity> = beds(&mut app).iter().map(|b| b.0).collect();
        assert!(!last.is_empty());
        for i in 1..400 {
            let x = i as f32 * 0.25;
            app.world_mut().get_mut::<Transform>(eye).unwrap().translation.x = x;
            app.update();
            let all = beds(&mut app);
            let now: std::collections::HashSet<Entity> = all.iter().map(|b| b.0).collect();
            assert!(now.difference(&last).count() <= BEDS_A_FRAME, "{} new squares at {x}", now.difference(&last).count());
            last = now;
            // Each tile within the meadow's reach has its flowers.
            let mid = (x / TILE).floor() as i32;
            for i in mid - 3..=mid + 3 { for j in -3..=3 {
                let c = IVec2::new(i, j);
                let d = ((Vec2::new(x, 0.0) - (c.as_vec2() + 0.5) * TILE).abs() - TILE * 0.5).max(Vec2::ZERO).extend(1.5).length();
                if d < 4.59 && m.flowers(i, j, 1, BED_STEPS[2], |_| 1.0).tris() > 0 { assert!(all.iter().any(|b| b.3 && share_ground((b.1, b.2), (1, c))), "tile {c} is bare for an eye at {x}") }
            } }
        }
    }
    /// On a computer so slow that the time is always up, one square is still made in each frame, and in the end all stand.
    #[test]
    fn a_slow_computer_still_makes_a_square_a_frame() {
        use artifactgen::cover::Species;
        let layers = [Layer { amount: 1.0, plant: CoverParams { species: Species::Dandelion, flowers: 1.0, texture_size: 256, variants: 1, ..Default::default() } }];
        let covers = [Arc::new(generate_cover(&layers[0].plant))];
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..Default::default() });
        let m = Arc::new(meadow(&MeadowParams { variants: 1, fade: (60.0, 100.0), ..Default::default() }, &layers, &covers, &soil));
        let mut app = App::new();
        app.insert_resource(Assets::<BladeMaterial>::default()).insert_resource(Assets::<Image>::default()).insert_resource(Assets::<Mesh>::default()).init_resource::<Heights>().init_resource::<Room>().insert_resource(BedTime(-1.0)).add_systems(Update, (stand_up, stand_flowers).chain());
        let (mut meshes, mut images) = (Assets::<Mesh>::default(), Assets::<Image>::default());
        let h = upload_meadow(&m, &Density::full(), &mut meshes, &mut app.world_mut().resource_mut::<Assets<BladeMaterial>>(), &mut images);
        let eye = app.world_mut().spawn((Walker, Transform::from_xyz(0.0, 1.5, 0.0))).id();
        app.insert_resource(MeadowField { meadow: m, handles: h, covers: vec![], density: Density::full(), ground: Box::new(|_| 0.0) });
        app.update();
        let beds = |app: &mut App| app.world_mut().query_filtered::<(Entity, &Visibility), With<Bed>>().iter(app.world()).map(|b| (b.0, *b.1 == Visibility::Hidden)).collect::<HashMap<_, _>>();
        // One step below a cut, and then the eye stands still.
        app.world_mut().get_mut::<Transform>(eye).unwrap().translation.x = 3.9;
        let mut last = beds(&mut app);
        let mut new = vec![];
        for _ in 0..400 {
            app.update();
            let now = beds(&mut app);
            new.push(now.keys().filter(|e| !last.contains_key(*e)).count());
            last = now;
        }
        println!("new squares, frame by frame: {:?}", &new[..60]);
        assert!(new.iter().all(|n| *n <= 1));
        assert!(new[..20].iter().sum::<usize>() >= 18, "the queue stands still");
        assert!(new[300..].iter().all(|n| *n == 0) && last.values().all(|hidden| !hidden), "it never comes to an end");
    }
    /// A piece first seen from afar knows only every fourth metre of its ground. Once the eye is near, its bounds hold the hollows between too.
    #[test]
    fn bounds_follow_the_finer_heights() {
        let (m, _) = baked();
        let (layers, covers) = ([Layer { amount: 1.0, plant: CoverParams { texture_size: 256, variants: 1, ..Default::default() } }], [baked().1]);
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..Default::default() });
        let m = Arc::new(meadow(&MeadowParams { fade: (212.0, 400.0), ..m.params.clone() }, &layers, &covers, &soil));
        let ground = |p: Vec2| 0.5 * (p.x * std::f32::consts::FRAC_PI_4).sin();
        let mut app = App::new();
        app.insert_resource(Assets::<BladeMaterial>::default()).insert_resource(Assets::<Image>::default()).init_resource::<Heights>().add_systems(Update, stand_up);
        let (mut meshes, mut images) = (Assets::<Mesh>::default(), Assets::<Image>::default());
        let h = upload_meadow(&m, &Density::full(), &mut meshes, &mut app.world_mut().resource_mut::<Assets<BladeMaterial>>(), &mut images);
        let eye = app.world_mut().spawn((Walker, Transform::from_xyz(0.0, 1.5, 0.0))).id();
        app.insert_resource(MeadowField { meadow: m, handles: h, covers: vec![], density: Density::full(), ground: Box::new(ground) });
        // The bounds that each piece had when it came.
        let mut first: HashMap<Entity, Aabb> = HashMap::default();
        let mut stayed = 0;
        for i in 0..=32 {
            let x = i as f32 * 2.0;
            app.world_mut().get_mut::<Transform>(eye).unwrap().translation.x = x;
            app.update();
            for (e, at, b) in app.world_mut().query_filtered::<(Entity, &Transform, &Aabb), With<Root>>().iter(app.world()) {
                let old = *first.entry(e).or_insert(*b);
                // All its ground up to 100 m off, where the card draws every metre of it.
                let half = b.half_extents.x as i32 - 1;
                let seen = (-half..=half).flat_map(|i| (-half..=half).map(move |j| Vec2::new(i as f32, j as f32))).map(|o| at.translation.xz() + o).filter(|p| p.distance(Vec2::new(x, 0.0)) < 100.0);
                let (lo, hi) = seen.map(&ground).fold((f32::MAX, f32::MIN), |a, h| (a.0.min(h), a.1.max(h)));
                if lo > hi { continue }
                assert!(b.min().y <= lo && b.max().y >= hi, "ground from {lo} to {hi}, bounds from {} to {} at {}, for an eye at {x}", b.min().y, b.max().y, at.translation);
                stayed += (old.min().y > lo) as usize;
            }
        }
        println!("{stayed} looks at pieces whose first bounds were too small");
        assert!(stayed > 0);
    }
    #[test]
    fn a_single_plant_is_never_missing_and_keeps_its_shadow() {
        use artifactgen::cover::{Species, single::{SingleParams, singles}};
        for (species, near) in [(Species::Meadow, 1.0), (Species::Meadow, 3.0), (Species::Meadow, 3.3), (Species::Meadow, 9.0), (Species::Fern, 3.0)] { for scale in [0.5, 1.0, 1.3, 40.0] {
            let cover = Arc::new(generate_cover(&CoverParams { species, texture_size: 256, variants: 1, ..Default::default() }));
            let s = singles(&SingleParams { near, ..Default::default() }, &[cover.clone()]);
            let (mut meshes, mut images, mut mats) = (Assets::<Mesh>::default(), Assets::<Image>::default(), Assets::<BladeMaterial>::default());
            let real = upload_cover(&cover, &mut meshes, &mut Assets::default(), &mut images);
            let blades = upload_singles(&s, &mut meshes, &mut mats, &mut images).kinds[0][0].clone();
            let mut world = World::new();
            spawn_single(&mut world.commands(), &real, 0, &blades, Transform::from_scale(Vec3::splat(scale)), 0.5, SingleView { shadow: 200.0, ..Default::default() });
            world.flush();
            let parts: Vec<(VisibilityRange, bool, bool)> = world.query::<(&VisibilityRange, Has<NotShadowCaster>, Has<SingleLevels>)>().iter(&world).map(|p| (p.0.clone(), p.1, p.2)).collect();
            let shades: Vec<_> = parts.iter().filter(|p| !p.1).collect();
            let shade = |d: f32| shades.iter().filter(|p| p.0.is_visible_at_all(d)).count();
            // The size it was given, to the nearest step.
            let size = world.query_filtered::<&Transform, With<SinglePlant>>().single(&world).unwrap().scale.y;
            assert!((size / scale - 1.0).abs() < 0.045, "{scale} became {size}");
            let near_here = s.kinds[0][0].laws.near * size;
            let seam = s.kinds[0][0].seam(size);
            assert_eq!(seam.is_none(), near_here * 1.2 > s.params.fade.0, "{species:?} {near} {scale}: {seam:?}");
            let (from, to) = seam.map_or(s.params.fade, |s| (step_up(s.0), step_up(s.0) * DISSOLVED));
            // One mesh casts its shadow through the whole seam, and there is always one.
            if seam.is_some() { for k in 0..=20 { let d = from * 0.77 + (to - from * 0.77) * k as f32 / 20.0; assert_eq!(shade(d), 1, "{species:?} {near} {scale}: the shadow changes at {d} m, in the seam from {from} to {to}") } }
            for k in 0..39 { assert!((1..=2).contains(&shade(k as f32)), "{species:?} {near} {scale}: {} shadows at {k} m", shade(k as f32)) }
            // How much of the real plant's dots a level draws, as Bevy does it.
            let part = |x: f32, r: &std::ops::Range<f32>| ((x - r.start) / (r.end - r.start).max(1e-6)).clamp(0.0, 1.0);
            let solid = |d: f32| parts.iter().filter(|p| p.1 && !p.2).map(|p| (if p.0.start_margin.end == 0.0 { 1.0 } else { part(d, &p.0.start_margin) }) * (1.0 - part(d, &p.0.end_margin))).fold((0.0f32, 0), |a, x| (a.0 + x, a.1 + (x > 0.0) as i32));
            for k in 1..200 {
                let d = k as f32 / 200.0 * from;
                assert!(solid(d).0 > 0.99, "{species:?} {near} {scale}: at {d} m {:?} of the real plant", solid(d));
            }
            assert_eq!(solid(from + (to - from) * 0.5).1, 1, "{species:?} {near} {scale}: levels change within the seam");
            assert_eq!(solid(to).0, 0.0);
            let grown: Vec<_> = parts.iter().filter(|p| p.2).collect();
            assert_eq!(grown.len(), seam.is_some() as usize);
            // They are drawn as soon as they have any width, and nine tenths grown when half of the real plant is gone.
            if let Some(b) = grown.first() { assert!(b.0.start_margin.start <= near_here * 0.85 && artifactgen::util::smoothstep(near_here * 0.85, near_here * 1.15, from * 1.1) > 0.9) }
        } }
    }
    /// At 1.2 the third level comes in just where the plants go. It must not flash up beside the second.
    #[test]
    fn one_level_of_a_real_plant_at_a_time_wherever_blades_begin() {
        let (_, h, _) = plant_app(artifactgen::cover::Species::Daisy, 1);
        assert!(!h.shadows.is_empty() && h.far_shadows.is_empty());
        // Only feather moss has a stand-in for the shadow of level 2 as well. Its level 3 casts none.
        let moss = CoverHandles { variants: h.variants.clone(), shadows: h.shadows.clone(), far_shadows: h.shadows.clone(), material: h.material.clone() };
        // How much of a level Bevy draws at a distance.
        let share = |r: &VisibilityRange, d: f32| {
            let up = |m: &std::ops::Range<f32>| if m.end > m.start { ((d - m.start) / (m.end - m.start)).clamp(0.0, 1.0) } else { f32::from(d >= m.end) };
            if d < r.end_margin.start { up(&r.start_margin) } else { 1.0 - up(&r.end_margin) }
        };
        for (h, near) in [&h, &moss].into_iter().flat_map(|h| [1.1, 1.2].into_iter().chain((6..80).map(|i| i as f32 * 0.05)).map(move |n| (h, n))) {
            let to = change_over(near);
            let (mut seen, mut shades) = (vec![], vec![]);
            cover_parts(h, 0, NEAR_QUALITY, |(_, _, range, layer), casts| {
                let Some(r) = real_until(range, &to) else { return };
                if casts { shades.push(r.clone()) }
                if layer != RenderLayers::layer(crate::SHADOW_ONLY) { seen.push(r) }
            });
            for (what, levels) in [("levels", &seen), ("shadows", &shades)] {
                let last = levels.iter().filter(|r| r.end_margin == to).count();
                assert!(last == 1 || last == 0 && what == "shadows" && !h.far_shadows.is_empty() && near > 3.0, "near {near}: {last} {what} go at the change-over");
                for i in 0..2000 {
                    let d = i as f32 * near * 1.1 / 2000.0;
                    let all: f32 = levels.iter().map(|r| share(r, d)).sum();
                    assert!(all < 1.001, "near {near}: {all} {what} at {d} m");
                    if last == 1 && d < to.start { assert!(all > 0.999, "near {near}: only {all} {what} at {d} m") }
                }
            }
        }
    }
    fn plant_app(species: artifactgen::cover::Species, variants: u32) -> (App, CoverHandles<CoverMaterial>, Vec<SingleHandle>) {
        use artifactgen::cover::single::{SingleParams, singles};
        let cover = Arc::new(generate_cover(&CoverParams { species, texture_size: 128, variants, ..Default::default() }));
        let s = singles(&SingleParams::default(), &[cover.clone()]);
        let (mut meshes, mut images, mut mats) = (Assets::<Mesh>::default(), Assets::<Image>::default(), Assets::<BladeMaterial>::default());
        let real = upload_cover(&cover, &mut meshes, &mut Assets::default(), &mut images);
        let blades = upload_singles(&s, &mut meshes, &mut mats, &mut images).kinds.remove(0);
        let mut app = App::new();
        app.add_plugins(bevy::transform::TransformPlugin);
        (app, real, blades)
    }
    /// Under a scaled parent, and when it grows or shrinks, a plant changes over where its real size asks for it.
    #[test]
    fn a_single_plant_follows_its_size_in_the_world() {
        let (mut app, real, blades) = plant_app(artifactgen::cover::Species::Meadow, 1);
        let up = app.world_mut().spawn(Transform::from_scale(Vec3::splat(2.0))).id();
        let e = spawn_single(&mut app.world_mut().commands(), &real, 0, &blades[0], Transform::from_xyz(1.0, 0.0, 0.0), 0.5, SingleView::default());
        app.world_mut().flush();
        app.world_mut().entity_mut(e).insert(ChildOf(up));
        // Something that the game hung on the plant.
        let own = app.world_mut().spawn((Transform::IDENTITY, ChildOf(e))).id();
        let starts = |app: &mut App| app.world_mut().query_filtered::<(&VisibilityRange, &GlobalTransform), With<SingleLevels>>().iter(app.world()).map(|r| (r.0.start_margin.start, r.1.scale().y)).collect::<Vec<_>>();
        app.update();
        // Without `follow_size` its blades would come at the distance for half its size.
        assert_eq!(starts(&mut app), [(step_up(3.0) * 0.77, 2.0)]);
        app.add_systems(PostUpdate, follow_size.after(bevy::transform::TransformSystems::Propagate));
        for (size, world) in [(1.0, 2.0), (0.5, 1.0), (0.25, 0.5)] {
            app.world_mut().get_mut::<Transform>(e).unwrap().scale = Vec3::splat(size);
            app.update();
            assert_eq!(starts(&mut app), [(step_up(3.0 * world) * 0.77, world)], "a size of {world}");
            assert_eq!(app.world_mut().query::<&SinglePart>().iter(app.world()).count(), 6);
        }
        assert!(app.world().get_entity(own).is_ok(), "the game's own child is gone");
    }
    /// One mesh serves all cameras, so it must do for the nearest.
    #[test]
    fn the_nearest_camera_picks_the_mesh() {
        let (mut app, real, blades) = plant_app(artifactgen::cover::Species::Meadow, 1);
        app.add_systems(PostUpdate, pick_levels.after(bevy::transform::TransformSystems::Propagate));
        spawn_single(&mut app.world_mut().commands(), &real, 0, &blades[0], Transform::IDENTITY, 0.5, SingleView::default());
        let far = app.world_mut().spawn((Camera::default(), Transform::from_xyz(0.0, 0.0, 50.0))).id();
        let near = app.world_mut().spawn((Camera::default(), Transform::from_xyz(4.0, 0.0, 0.0))).id();
        let mut level = |go: Option<Entity>| {
            if let Some(e) = go { app.world_mut().despawn(e); }
            app.update();
            let mesh = app.world_mut().query_filtered::<&Mesh3d, With<SingleLevels>>().single(app.world()).unwrap().0.clone();
            blades[0].levels.iter().position(|l| l.1 == mesh).unwrap()
        };
        assert_eq!(level(None), 0);
        assert!(level(Some(near)) > 5);
        // Without a camera it stays as it is.
        assert!(level(Some(far)) > 5);
    }
    /// Bevy never forgets a range, and some cards have room for 64.
    #[test]
    fn many_sizes_share_a_few_ranges() {
        use artifactgen::{cover::Species, util::{hash3, unit}};
        let mut all = std::collections::HashSet::new();
        for (species, variants) in [(Species::Meadow, 6), (Species::Clover, 6), (Species::Fern, 4)] {
            let (mut app, real, blades) = plant_app(species, variants);
            for i in 0..2000 { spawn_single(&mut app.world_mut().commands(), &real, i, &blades[i % blades.len()], Transform::from_scale(Vec3::splat(0.8 + 0.4 * unit(hash3(i as i32, 1, 2, 3)))), 0.5, SingleView::default()); }
            app.world_mut().flush();
            all.extend(app.world_mut().query::<&VisibilityRange>().iter(app.world()).cloned());
            println!("{species:?}: {} ranges so far, near {:?}", all.len(), blades.iter().map(|b| b.data.laws.near).collect::<Vec<_>>());
        }
        assert!(all.len() <= 64, "{} ranges", all.len());
    }
    #[test]
    fn a_narrow_strip_has_blades() {
        let strip = Density::new(Vec2::splat(-10.0), Vec2::splat(20.0), (200, 200), |p| if (0.3..0.7).contains(&p.x) { 1.0 } else { 0.0 });
        let (mut app, ..) = world(strip, 0.0, false);
        app.update();
        let n = app.world_mut().query_filtered::<(), (With<Patch>, Without<RenderLayers>)>().iter(app.world()).count();
        assert!((10..=12).contains(&n), "{n} tiles stand on a strip 40 cm wide");
        // Each has a second mesh for its shadow.
        assert_eq!(app.world_mut().query_filtered::<(), (With<Patch>, With<RenderLayers>)>().iter(app.world()).count(), n);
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
