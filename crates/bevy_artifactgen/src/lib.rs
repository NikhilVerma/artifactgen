//! Hands artifactgen assets to Bevy as plain meshes and `StandardMaterial`s.
pub mod cover;
pub mod hdri;
pub mod laid;
pub mod meadow;
pub mod stone;
pub mod sky;
pub use cover::*;
pub use laid::*;
pub use meadow::*;
pub use stone::*;
pub use artifactgen;

use artifactgen::{MeshData, PbrTextures, Tex, TexFormat, rock::RockAsset};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{RenderLayers, VisibilityRange};
use bevy::light::NotShadowCaster;
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::material::OpaqueRendererMethod;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};

/// `sway` adds the wind and sky-visibility channel. Leave it off for ray tracing, which accepts only the four basic ones.
pub fn to_mesh(m: &MeshData, sway: bool) -> Mesh {
    let mut out = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, m.pos.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, m.nrm.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, m.uv.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, m.tan.iter().map(|v| v.to_array()).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32(m.idx.clone()));
    if sway && !(m.aux.is_empty() && m.below.is_empty()) { add_shares(&mut out, m, true) }
    // Bevy's ray tracing takes an empty mesh with these four for a real one, finds no data of it on the card, and stops the program.
    out.enable_raytracing = !m.idx.is_empty();
    out
}
/// For our own shaders. A tree without wind still shades itself, so it sends its shares, but no way to move. `tree`: the whole part of the wind's number
/// says how many millimetres the leaves flutter, as `tree_at` in `wind.wesl` reads it. A tree has only one stem to name.
fn to_grown_mesh(m: &MeshData, moves: bool, tree: bool) -> Mesh {
    let mut out = to_mesh(m, moves);
    if !moves && !m.below.is_empty() { add_shares(&mut out, m, false) }
    if moves && tree && !m.flutter.is_empty() && let Some(bevy::mesh::VertexAttributeValues::Float32x2(v)) = out.attribute_mut(Mesh::ATTRIBUTE_UV_1) {
        for (v, f) in v.iter_mut().zip(&m.flutter) { v[0] = v[0].fract() + (f.clamp(0.0, 0.2) * 1000.0).round() }
    }
    out
}
/// How far each place moves in wind, and its two shares of the sky. What a mesh does not say stands still in the open.
fn add_shares(out: &mut Mesh, m: &MeshData, moves: bool) {
    let of = |i: usize| m.aux.get(i).copied().unwrap_or(artifactgen::glam::Vec2::Y);
    out.insert_attribute(Mesh::ATTRIBUTE_UV_1, (0..m.pos.len()).map(|i| { let v = of(i); [if moves { v.x } else { 0.0 }, m.below.get(i).map_or(v.y, |b| both_shares(v.y, *b))] }).collect::<Vec<_>>());
}
/// Two shares in one number: `sway.wesl` takes them apart before they are blended over a triangle. Up to 1 it is one share for both halves.
fn both_shares(above: f32, below: f32) -> f32 { 2.0 + (below.clamp(0.0, 1.0) * 254.0).round() + above.clamp(0.0, 1.0) * 0.999 }

pub fn to_image(t: &Tex, repeat: bool) -> Image {
    let mut img = Image::new_uninit(
        Extent3d { width: t.size, height: t.height, depth_or_array_layers: 1 },
        TextureDimension::D2,
        match (t.format, t.srgb) {
            (TexFormat::Rgba8, true) => TextureFormat::Rgba8UnormSrgb,
            (TexFormat::Rgba8, false) => TextureFormat::Rgba8Unorm,
            (TexFormat::Bc7, true) => TextureFormat::Bc7RgbaUnormSrgb,
            (TexFormat::Bc7, false) => TextureFormat::Bc7RgbaUnorm,
            (TexFormat::Bc5, _) => TextureFormat::Bc5RgUnorm,
            (TexFormat::Bc1, true) => TextureFormat::Bc1RgbaUnormSrgb,
            (TexFormat::Bc1, false) => TextureFormat::Bc1RgbaUnorm,
            (TexFormat::Bc4, _) => TextureFormat::Bc4RUnorm,
        },
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(t.mips.concat());
    img.texture_descriptor.mip_level_count = t.mips.len() as u32;
    let mode = if repeat { ImageAddressMode::Repeat } else { ImageAddressMode::ClampToEdge };
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: mode,
        address_mode_v: mode,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    });
    img
}

pub fn to_material(t: &PbrTextures, images: &mut Assets<Image>, repeat: bool) -> StandardMaterial {
    let orm = images.add(to_image(&t.orm, repeat));
    StandardMaterial {
        base_color_texture: Some(images.add(to_image(&t.albedo, repeat))),
        normal_map_texture: Some(images.add(to_image(&t.normal, repeat))),
        metallic_roughness_texture: Some(orm.clone()),
        occlusion_texture: Some(orm),
        perceptual_roughness: 1.0,
        metallic: 0.0,
        ..default()
    }
}

/// Leaves lie at every angle, so full filtering costs a lot on them and shows little.
fn filter_less(m: &StandardMaterial, images: &mut Assets<Image>) {
    for h in [&m.base_color_texture, &m.normal_map_texture, &m.metallic_roughness_texture].into_iter().flatten() {
        if let Some(mut i) = images.get_mut(h) && let ImageSampler::Descriptor(d) = &mut i.sampler { d.anisotropy_clamp = 4 }
    }
}
/// Handles for one rock, ready to spawn as often as you like. `M` is `StandardMaterial` or `StoneMaterial`.
#[derive(Clone)]
pub struct RockHandles<M: Material = StandardMaterial> {
    pub lods: Vec<(Handle<Mesh>, Handle<M>)>,
    pub size: f32,
}
pub fn upload_rock(r: &RockAsset, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> RockHandles {
    let lods = r.lods.iter().map(|l| (meshes.add(to_mesh(&l.mesh, false)), { let m = to_material(&l.tex, images, false); mats.add(m) })).collect();
    RockHandles { lods, size: r.params.size }
}
/// Spawns every level of detail with cross-fading. `quality` stretches the switch distances.
///
/// If your main camera draws to an image, add Bevy's `ShadowLodOrigin` to it. Without that, Bevy 0.20 picks the
/// shadow's level of detail from another camera, and rocks can lose their shadow.
pub fn spawn_rock<M: Material>(cmd: &mut Commands, r: &RockHandles<M>, at: Transform, quality: f32) -> Entity {
    let s = r.size * at.scale.max_element() * quality;
    let step = |i: usize| s * 5.0 * 2.2f32.powi(i as i32);
    let n = r.lods.len();
    cmd.spawn((at, Visibility::default()))
        .with_children(|c| {
            for (i, (m, mat)) in r.lods.iter().enumerate() {
                let a = if i == 0 { 0.0 } else { step(i - 1) };
                let b = step(i);
                let start = if i == 0 { 0.0..0.0 } else { a * 0.9..a };
                let end = if i + 1 == n { 1e5..1e5 + 1.0 } else { b * 0.9..b };
                c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), VisibilityRange { start_margin: start, end_margin: end, use_aabb: false }));
            }
        })
        .id()
}

use artifactgen::cover::{CoverAsset, LEVELS, LOD_METRES};
/// Handles for one ground-cover species. `M` is `CoverMaterial` for raster or `StandardMaterial` for ray tracing.
#[derive(Clone)]
pub struct CoverHandles<M: Material> {
    /// `variants[i][lod]`
    pub variants: Vec<[Handle<Mesh>; LEVELS]>,
    /// What the near levels use to cast shadows.
    pub shadows: Vec<Handle<Mesh>>,
    /// What level 2 uses. Empty when the far levels cast their own shadow. See `CoverAsset::far_shadows`.
    pub far_shadows: Vec<Handle<Mesh>>,
    pub material: Handle<M>,
}
/// Leaves pass light through. The share comes from the leaf optics model.
pub fn cover_base(c: &CoverAsset, images: &mut Assets<Image>) -> StandardMaterial {
    let base = to_material(&c.tex, images, false);
    // The packed texture's alpha says how much light each texel lets through. `sway.wesl` reads it there.
    StandardMaterial { diffuse_transmission: 1.0, double_sided: true, cull_mode: None, reflectance: 0.45, occlusion_texture: None, ..base }
}
/// Raster path: wind and canopy shade.
pub fn upload_cover(c: &CoverAsset, meshes: &mut Assets<Mesh>, mats: &mut Assets<CoverMaterial>, images: &mut Assets<Image>) -> CoverHandles<CoverMaterial> {
    let base = cover_base(c, images);
    CoverHandles { variants: c.variants.iter().map(|v| v.each_ref().map(|m| meshes.add(to_mesh(m, true)))).collect(), shadows: c.shadows.iter().map(|m| meshes.add(to_mesh(m, true))).collect(), far_shadows: c.far_shadows.iter().map(|m| meshes.add(to_mesh(m, true))).collect(), material: mats.add(CoverMaterial { base, extension: Sway { wind: WindUniform { before: Vec4::new(0.0, c.params.species.give().1, 0.0, 0.0), ..default() }, shape: Vec4::X, ..default() } }) }
}
/// What the eye sees of thin sheets while rays meet `two_sided`: half the triangles, and no structure for rays, which would cost memory and time
/// for nothing. The material has to show both sides, see `seen_from_both`.
pub fn to_drawn_mesh(m: &MeshData) -> Mesh {
    let mut m = MeshData { aux: vec![], below: vec![], ..m.clone() };
    m.face_normals();
    let mut out = to_mesh(&m, false);
    out.enable_raytracing = false;
    out
}
/// The material for `to_drawn_mesh`. Rays don't ask about sides, so it serves both.
pub fn seen_from_both(m: &StandardMaterial) -> StandardMaterial { StandardMaterial { double_sided: true, cull_mode: None, ..m.clone() } }
/// Bevy's ray tracers shade a surface from its stored normal only, so a single sheet goes black from behind.
/// This gives the leaf a real second side, each with its own normal. A bump on one side is a dent on the other, so the whole frame turns round, as
/// Bevy does it when it draws the back of a double-sided material.
pub fn two_sided(m: &MeshData) -> MeshData {
    let n = m.pos.len() as u32;
    let mut o = MeshData { aux: vec![], below: vec![], flutter: vec![], ..m.clone() };
    o.pos.extend(m.pos.iter().zip(&m.nrm).map(|(p, d)| *p - *d * 0.00005));
    o.nrm.extend(m.nrm.iter().map(|d| -*d));
    o.uv.extend_from_slice(&m.uv);
    o.tan.extend(m.tan.iter().map(|t| -*t));
    o.idx.clear();
    for t in m.idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]];
        let [p, q, r] = [a, b, c].map(|i| m.pos[i as usize]);
        let up = m.nrm[a as usize] + m.nrm[b as usize] + m.nrm[c as usize];
        let (b, c) = if (q - p).cross(r - p).dot(up) >= 0.0 { (b, c) } else { (c, b) };
        o.idx.extend([a, b, c, a + n, c + n, b + n]);
    }
    o
}
/// Where each level of a plant shows. `q` stretches every distance.
pub fn cover_ranges(q: f32) -> [VisibilityRange; LEVELS] {
    let edge = |i: usize| if i == 0 { 0.0..0.0 } else { let d = if i == LEVELS { 60.0 } else { LOD_METRES[i - 1] } * q; d..d * 1.15 };
    std::array::from_fn(|l| VisibilityRange { start_margin: edge(l), end_margin: edge(l + 1), use_aabb: false })
}
/// Where each thickness of a carpet tile shows.
pub fn carpet_ranges() -> [VisibilityRange; 3] {
    let [a, b] = artifactgen::cover::ecology::CARPET_METRES;
    [(0.0..0.0, a..a * 1.2), (a..a * 1.2, b..b * 1.2), (b..b * 1.2, 60.0..70.0)].map(|(start_margin, end_margin)| VisibilityRange { start_margin, end_margin, use_aabb: false })
}
/// Shadow stand-ins live on this layer. Keep your cameras off it.
pub const SHADOW_ONLY: usize = 31;
/// Of the distance at which a tree's far card shows, the share up to which leaves cast its shadow: 26 of 44 m for an oak of 11 m.
/// The reach costs frame time: with 300 oaks on an Apple M3 Pro, the trees' whole light takes 1.19 ms a frame more than the old light, and 1.41 ms with leaves cast to 30 m.
const LEAVES_CAST: f32 = 0.59;
/// Which level of a part casts its shadow, from where to where. `levels`: is there a mesh, and up to where it shows, the first from 0 on. From
/// `card` on the far card casts. The first level casts for itself, and behind it the next lighter mesh does. On a `bare` tree every level casts
/// for itself: no leaves hide that the last one has only a few pictures of whole limbs, and their shadow looks like dark blobs. There are no gaps
/// and never two, whatever levels a game brings.
fn casters(levels: &[(bool, f32)], card: f32, bare: bool) -> Vec<(usize, f32, f32)> {
    let mut out: Vec<(usize, f32, f32)> = vec![];
    let mut from = 0.0;
    for (i, (mesh, until)) in levels.iter().enumerate() {
        // The last one goes on to the card.
        let to = if i + 1 == levels.len() { card } else { until.min(card) };
        if to <= from { continue }
        let lighter = || (i + 1..levels.len()).chain((0..=i).rev()).find(|k| levels[*k].0);
        let Some(who) = (if *mesh && (i == 0 || bare) { Some(i) } else { lighter() }) else { return out };
        match out.last_mut() {
            // The first level stays its own entity, since it shows as well.
            Some(l) if l.0 == who && who > 0 => l.2 = to,
            _ => out.push((who, from, to)),
        }
        from = to;
    }
    out
}
/// Every entity that makes up one plant. The two near levels cast no shadow; a light stand-in that only lights see does it
/// for them. Feather moss has a second one for level 2, and none at level 3. `spawn` also hears whether the part casts a shadow; if not, add `NotShadowCaster`. That more than halves the cost of a leafy scene. `CoverPlugin` lets every light see the stand-ins.
pub fn cover_parts<M: Material>(c: &CoverHandles<M>, variant: usize, q: f32, mut spawn: impl FnMut((Mesh3d, MeshMaterial3d<M>, VisibilityRange, RenderLayers), bool)) {
    let i = variant % c.variants.len();
    let r = cover_ranges(q);
    let (stand_in, far) = (c.shadows.get(i), c.far_shadows.get(i));
    for l in 0..LEVELS {
        spawn((Mesh3d(c.variants[i][l].clone()), MeshMaterial3d(c.material.clone()), r[l].clone(), RenderLayers::default()), if l >= 2 { far.is_none() } else { stand_in.is_none() });
    }
    if let Some(m) = stand_in {
        spawn((Mesh3d(m.clone()), MeshMaterial3d(c.material.clone()), VisibilityRange { end_margin: r[1].end_margin.clone(), ..r[0].clone() }, RenderLayers::layer(SHADOW_ONLY)), true);
    }
    if let Some(m) = far {
        spawn((Mesh3d(m.clone()), MeshMaterial3d(c.material.clone()), r[2].clone(), RenderLayers::layer(SHADOW_ONLY)), true);
    }
}
/// Spawns one plant with its levels of detail. `quality` stretches the switch distances: 1 suits a close camera.
pub fn spawn_cover<M: Material>(cmd: &mut Commands, c: &CoverHandles<M>, variant: usize, at: Transform, quality: f32) -> Entity {
    let q = scale_step(at.scale.max_element() * quality);
    cmd.spawn((at, Visibility::default()))
        .with_children(|k| {
            cover_parts(c, variant, q, |part, casts| {
                let mut e = k.spawn(part);
                if !casts {
                    e.insert(NotShadowCaster);
                }
            });
        })
        .id()
}
/// Ray-traced path: plain material and bare meshes. Real rays find the canopy shade by themselves.
pub fn upload_cover_rt(c: &CoverAsset, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> CoverHandles<StandardMaterial> {
    // They also ignore light passing through, so the leaf reflects all of it instead.
    let base = StandardMaterial { diffuse_transmission: 0.0, double_sided: false, cull_mode: Some(bevy::render::render_resource::Face::Back), ..cover_base(c, images) };
    CoverHandles { variants: c.variants.iter().map(|v| v.each_ref().map(|m| meshes.add(to_mesh(&two_sided(m), false)))).collect(), shadows: vec![], far_shadows: vec![], material: mats.add(base) }
}

use artifactgen::{thing::Baked, tree::Turning};
/// How far above a flat face of a tree's wood its shader looks for the sun, in metres at the size it was made. This brings back about half of the light that such
/// faces cut off. More hardly helps, and from 10 mm on real shadows get lost.
const LIFT: f32 = 0.005;
/// Handles for a wall, a tree or anything else from `artifactgen::thing`.
#[derive(Clone)]
pub struct ThingHandles {
    /// Place, then levels: mesh (none shows nothing), material, and how far it shows. The flag says if it is made of leaves.
    parts: Vec<(Vec3, bool, Vec<(Option<Handle<Mesh>>, Handle<CoverMaterial>, f32)>)>,
    /// For each part the leaves that cast behind the first level, if not the ones that show. See `WIDER`.
    wide: Vec<Option<Handle<Mesh>>>,
    /// A tree with bare twigs. See `casters`.
    bare: bool,
    /// A tree's far shape, and from where on it stands in for the whole tree.
    far: Option<(Handle<Mesh>, Handle<FarMaterial>, f32)>,
    /// Up to this many metres a tree's leaves cast its shadow, and from there on its far card does, which costs less and draws coarser
    /// patches. It counts at scale 1 and quality 1, like all distances here. With 0 the card takes over
    /// where the finest leaves end, in a tree with several kinds of leaves where the longest of them end. `f32::INFINITY` lets leaves cast as far as they show.
    pub leaves_cast_to: f32,
}
/// `Turning::nearer` as it may be. What is no number counts as 0.
fn shift(nearer: f32) -> f32 { if nearer.is_finite() { nearer.clamp(0.0, 1.0) } else { 0.0 } }
fn upload_far(t: &Turning, swings: f32, spread: f32, meshes: &mut Assets<Mesh>, mats: &mut Assets<FarMaterial>, images: &mut Assets<Image>) -> (Handle<Mesh>, Handle<FarMaterial>) {
    let mut tex = t.tex.clone();
    if !cover::READS_BC.load(std::sync::atomic::Ordering::Relaxed) { for t in [&mut tex.albedo, &mut tex.normal, &mut tex.orm] { t.unpack() } }
    let base = to_material(&tex, images, false);
    filter_less(&base, images);
    let base = StandardMaterial { opaque_render_method: OpaqueRendererMethod::Forward, alpha_mode: AlphaMode::Mask(0.5), diffuse_transmission: 1.0, double_sided: true, cull_mode: None, occlusion_texture: None, ..base };
    let nearer = shift(t.nearer);
    let nearer = if t.every_way { nearer } else { -1.0 - nearer };
    let shape = Vec4::new(t.centre.y, t.wide, t.tall, t.give);
    let mat = mats.add(FarMaterial { base, extension: Turn { wind: WindUniform { before: Vec4::new(0.0, swings, spread, nearer), ..default() }, shape, ..default() } });
    // The shader turns the card, so its corners here only span the space the tree takes. Bevy leaves out what it cannot see by that.
    let (w, a, b) = (t.wide, t.centre.y - t.tall, t.centre.y + t.tall);
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, vec![[-w, a, -w], [w, a, w], [w, b, w], [-w, b, -w]])
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 4])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]])
        .with_inserted_indices(Indices::U32(vec![0, 1, 2, 0, 2, 3]));
    (meshes.add(mesh), mat)
}
impl ThingHandles {
    /// Lights a forest a little faster. After the depth prepass the leaves are cut out a second time, and this leaves that out.
    ///
    /// Use it only where no two of these stand at the very same place. There a hole in one tree would show on a leaf of the other.
    pub fn cut_once(&self, leaves: &mut Assets<CoverMaterial>, far: &mut Assets<FarMaterial>) {
        for (_, m, _) in self.parts.iter().flat_map(|p| &p.2) {
            if let Some(mut m) = leaves.get_mut(m) { m.extension.cut_once = true }
        }
        if let Some(mut m) = self.far.as_ref().and_then(|f| far.get_mut(&f.1)) { m.extension.cut_once = true }
    }
}
/// How far the true directions of leaves spread round the soft direction of the crown that their cards share. Side by side, leaves that
/// point every way look dull together; with one direction they all shine at once, and a crown at the edge of a low sun looks frosted. So
/// the shader adds this to the roughness, as when a normal map is made smaller: the shorter the mean of all directions, the wider they
/// spread (von Mises-Fisher). 0 for leaves that have their own direction, and for a mesh that says nothing.
fn hidden_spread(leaves: &artifactgen::mesh::MeshData) -> f32 {
    let (mut sum, mut area) = (0.0, 0.0);
    for t in leaves.idx.chunks_exact(3) {
        let [Some(a), Some(b), Some(c)] = [t[0], t[1], t[2]].map(|i| Some((*leaves.pos.get(i as usize)?, *leaves.nrm.get(i as usize)?))) else { continue };
        let face = (b.0 - a.0).cross(c.0 - a.0);
        let part: f32 = [a, b, c].iter().map(|v| v.1.dot(face).abs()).sum();
        if !(part.is_finite() && face.length() > 1e-12) { continue }
        sum += part;
        area += face.length() * 3.0;
    }
    if area <= 0.0 { return 0.0 }
    let mean = (sum / area).clamp(0.05, 1.0);
    2.0 * (1.0 - mean * mean) / (3.0 * mean - mean.powi(3))
}
/// How much wider a tree's leaves cast than they are, behind the finest level. Coarser levels let more sun in: at noon an oak on its second
/// level is a fifth brighter than on its first, and in a path trace the finest oak is the darker one too.
const WIDER: f32 = 1.1;
/// Every card grown round its own middle.
fn wider(m: &MeshData, by: f32) -> MeshData {
    fn find(root: &mut [usize], mut i: usize) -> usize {
        while root[i] != i { root[i] = root[root[i]]; i = root[i] }
        i
    }
    let mut root: Vec<usize> = (0..m.pos.len()).collect();
    for t in m.idx.chunks_exact(3) { for k in 1..3 {
        if t.iter().any(|i| *i as usize >= m.pos.len()) { continue }
        let (a, b) = (find(&mut root, t[0] as usize), find(&mut root, t[k] as usize));
        root[a] = b;
    } }
    let own: Vec<usize> = (0..root.len()).map(|i| find(&mut root, i)).collect();
    let mut mid = vec![(crate::artifactgen::glam::Vec3::ZERO, 0.0f32); root.len()];
    for (p, o) in m.pos.iter().zip(&own) { mid[*o] = (mid[*o].0 + *p, mid[*o].1 + 1.0) }
    MeshData { pos: m.pos.iter().zip(&own).map(|(p, o)| { let c = mid[*o].0 / mid[*o].1; c + (*p - c) * by }).collect(), ..m.clone() }
}
/// Leaves that share a texture and a swing share a material, so the finest level of the first part speaks for all of them.
pub fn upload_thing(b: &Baked, meshes: &mut Assets<Mesh>, mats: &mut Assets<CoverMaterial>, far_mats: &mut Assets<FarMaterial>, images: &mut Assets<Image>) -> ThingHandles {
    upload_parts(b, false, meshes, mats, far_mats, images)
}
/// What `upload_solids_rt` leaves out: leaves, twigs and the far card, for the usual way of drawing.
pub fn upload_leaves(b: &Baked, meshes: &mut Assets<Mesh>, mats: &mut Assets<CoverMaterial>, far_mats: &mut Assets<FarMaterial>, images: &mut Assets<Image>) -> ThingHandles {
    upload_parts(b, true, meshes, mats, far_mats, images)
}
/// Half the height of a tree by its meshes, for the wind of one without a turning picture. 0 if it is no tree: only trees have a part named "wood"
/// or "twigs", and only their leaves flutter. Any part or level may be missing.
fn half_tall(b: &Baked) -> f32 {
    if !b.parts.iter().any(|p| p.name == "wood" || p.name == "twigs" || p.levels.iter().any(|l| !l.mesh.flutter.is_empty())) { return 0.0 }
    b.parts.iter().flat_map(|p| p.levels.iter().flat_map(|l| l.mesh.pos.iter().map(|v| v.y + p.at.y))).fold(0.0, f32::max) * 0.5
}
fn upload_parts(b: &Baked, only_leaves: bool, meshes: &mut Assets<Mesh>, mats: &mut Assets<CoverMaterial>, far_mats: &mut Assets<FarMaterial>, images: &mut Assets<Image>) -> ThingHandles {
    let shown = |p: &&artifactgen::thing::Part| (b.turning.is_none() || p.name != "far") && (p.leafy || !only_leaves);
    let mut made: Vec<((usize, bool, bool, u32), Handle<CoverMaterial>)> = vec![];
    let far = b.turning.as_ref().map(|t| {
        let spread = b.parts.iter().filter(|p| p.leafy).find_map(|p| p.levels.first()).map_or(0.0, |l| hidden_spread(&l.mesh));
        let (mesh, mat) = upload_far(t, b.parts.iter().map(|p| p.swings).fold(0.0, f32::max), spread, meshes, far_mats, images);
        (mesh, mat, t.from)
    });
    let mut own = far.as_ref().and_then(|f: &(_, Handle<FarMaterial>, _)| far_mats.get(&f.1)).map(|m| (m.extension.shape, m.base.metallic_roughness_texture.clone())).unwrap_or_default();
    if own.0.z <= 0.0 { own.0.z = half_tall(b) }
    // All parts of a tree must change at one distance, so they need one origin. A part that stands to the side brings its place in its mesh.
    let one_place = |p: &artifactgen::thing::Part, m: &MeshData| if far.is_some() { MeshData { pos: m.pos.iter().map(|v| *v + p.at).collect(), ..m.clone() } } else { m.clone() };
    // The turning picture replaces the crossed ones, which are there for engines without it.
    let parts = b.parts.iter().filter(shown).map(|p| {
        let levels = p.levels.iter().map(|l| {
            let twigs = p.name == "twigs";
            let key = (l.tex, p.leafy, twigs, p.swings.to_bits());
            let mat = made.iter().find(|m| m.0 == key).map(|m| m.1.clone()).unwrap_or_else(|| {
                let base = to_material(&b.tex[l.tex], images, !p.leafy);
                // Our shaders do the wind, and Bevy's deferred path would skip them.
                let base = StandardMaterial { opaque_render_method: OpaqueRendererMethod::Forward, depth_map: own.1.clone(), max_parallax_layer_count: 0.0, ..base };
                let base = if p.leafy {
                    filter_less(&base, images);
                    // `twig.wesl` knows bare twigs by this: they let no light through.
                    let through = if twigs { 0.0 } else { 1.0 };
                    StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), diffuse_transmission: through, double_sided: true, cull_mode: None, occlusion_texture: None, ..base }
                } else { base };
                let spread = if p.leafy { hidden_spread(&l.mesh) } else { 0.0 };
                own.0.w = if p.leafy { 0.0 } else { LIFT };
                let m = mats.add(CoverMaterial { base, extension: Sway { wind: WindUniform { before: Vec4::new(0.0, p.swings, spread, 0.0), ..default() }, shape: own.0, ..default() } });
                made.push((key, m.clone()));
                m
            });
            ((!l.mesh.idx.is_empty()).then(|| meshes.add(to_grown_mesh(&one_place(p, &l.mesh), p.swings > 0.0, own.0.z > 0.0))), mat, l.until)
        }).collect();
        (if far.is_some() { Vec3::ZERO } else { p.at }, p.leafy, levels)
    }).collect();
    let leaves_cast_to = far.as_ref().map_or(0.0, |f| f.2 * LEAVES_CAST);
    // The third level casts behind the first, see `casters`.
    let bare = b.parts.iter().any(|p| p.name == "twigs");
    let wide = b.parts.iter().filter(shown).map(|p| {
        let l = p.levels.get(2).filter(|l| p.leafy && !bare && far.is_some() && !l.mesh.idx.is_empty())?;
        Some(meshes.add(to_grown_mesh(&wider(&one_place(p, &l.mesh), WIDER), p.swings > 0.0, own.0.z > 0.0)))
    }).collect();
    ThingHandles { parts, wide, bare, far, leaves_cast_to }
}
/// One solid part of a thing as Bevy's ray tracing takes it.
#[derive(Clone)]
pub struct SolidRt {
    pub at: Vec3,
    pub mesh: Handle<Mesh>,
    pub material: Handle<StandardMaterial>,
    /// From here on the far card of a tree shows its wood too, at scale 1. `INFINITY` where there is no card.
    pub until: f32,
    pub triangles: usize,
}
/// Ray-traced path for walls, beams, and the wood of trees: plain material and bare meshes, always the finest level. Leaves are missing, because
/// Bevy's rays do not know cut-outs and would meet whole cards. Add `RaytracingMesh3d` yourself.
pub fn upload_solids_rt(b: &Baked, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> Vec<SolidRt> {
    let mut made: Vec<(usize, Handle<StandardMaterial>)> = vec![];
    // A first level without a mesh belongs to a stand-in for the distance.
    b.parts.iter().filter(|p| !p.leafy).filter_map(|p| p.levels.first().filter(|l| !l.mesh.idx.is_empty()).map(|l| (p, l))).map(|(p, l)| {
        let material = made.iter().find(|m| m.0 == l.tex).map(|m| m.1.clone()).unwrap_or_else(|| {
            let m = mats.add(to_material(&b.tex[l.tex], images, true));
            made.push((l.tex, m.clone()));
            m
        });
        SolidRt { at: p.at, mesh: meshes.add(to_mesh(&l.mesh, false)), material, until: b.turning.as_ref().map_or(f32::INFINITY, |t| t.from), triangles: l.mesh.tris() }
    }).collect()
}
/// Over which metres one level hands over to the next at `d`: the last 7 %, but never before the change in front of it is over. Two changes at
/// once would show two levels in full, or none.
fn change(d: f32, before: f32) -> std::ops::Range<f32> { if d == 0.0 { 0.0..0.0 } else { (d * 0.93).max(before)..d } }
/// Spawns a thing with all its levels of detail. `quality` stretches the switch distances.
///
/// A tree's leaves say from where on its far card casts the shadow. A part that is no leaf, like a fence round the trunk, follows them.
pub fn spawn_thing(cmd: &mut Commands, h: &ThingHandles, at: Transform, quality: f32) -> Entity {
    let q = at.scale.max_element() * quality;
    let card = h.far.as_ref().map(|f| f.2 * q);
    // Up to where each level of a part shows. The last one goes on to the card.
    let ends = |levels: &[(Option<Handle<Mesh>>, Handle<CoverMaterial>, f32)]| -> Vec<f32> {
        levels.iter().enumerate().map(|(i, l)| card.map_or(l.2 * q, |c| if i + 1 == levels.len() { c } else { c.min(l.2 * q) })).collect()
    };
    // The last change before `x` in any part. The card takes over from all parts at once, so it waits for that.
    let last_before = |x: f32, all: &mut dyn Iterator<Item = f32>| all.filter(|d| *d < x).fold(0.0, f32::max);
    let card_in = card.map(|c| change(c, last_before(c, &mut h.parts.iter().flat_map(|p| ends(&p.2)))));
    // The finest leaves cast as long as they show.
    let first = |leafy: bool| h.parts.iter().filter(|p| p.1 || !leafy).filter_map(|p| p.2.first().filter(|l| l.0.is_some()).map(|_| ends(&p.2)[0])).reduce(f32::max);
    let from_card = card.map(|c| (h.leaves_cast_to * q).max(first(true).or(first(false)).unwrap_or(0.0)).min(c));
    let who_casts = |levels: &[(Option<Handle<Mesh>>, Handle<CoverMaterial>, f32)], x: f32| casters(&levels.iter().map(|l| (l.0.is_some(), l.2 * q)).collect::<Vec<_>>(), x, h.bare);
    // The leaves hand their shadow over to the card little by little: over 5.2 m for an oak of 11 m, from 23.4 to 28.6 m.
    let hand_over = from_card.map_or(0.0..0.0, |x| {
        let before = last_before(x, &mut h.parts.iter().flat_map(|p| who_casts(&p.2, x)).map(|c| c.2));
        if x > first(true).or(first(false)).unwrap_or(0.0) && card.is_some_and(|c| x * 1.1 <= c) { (x * 0.9).max(before)..x * 1.1 } else { change(x, before) }
    });
    cmd.spawn((at, Visibility::default()))
        .with_children(|c| {
            for ((place, _, levels), wide) in h.parts.iter().zip(&h.wide) {
                // Bevy lets both levels cast in full while they fade, and each would shade the other's leaves. So behind the first level stand
                // casters that only lights see. They fade in the sun's pass, see `fade_in_sun`. They change over the same metres as the levels that
                // show, so each shadow lies on its own leaves.
                let casts: Vec<(usize, VisibilityRange)> = from_card.map_or(vec![], |x| who_casts(levels, x).into_iter().scan(0.0..0.0, |start: &mut std::ops::Range<f32>, (who, a, b)| {
                    let end = if b == x { hand_over.clone() } else { change(b, a) };
                    Some((who, VisibilityRange { start_margin: std::mem::replace(start, end.clone()), end_margin: end, use_aabb: false }))
                }).collect());
                let (mut from, mut start) = (0.0, 0.0..0.0);
                let mut itself = false;
                for (i, ((mesh, mat, _), to)) in levels.iter().zip(ends(levels)).enumerate() {
                    if to <= from { continue }
                    let end = match &card_in { Some(r) if Some(to) == card => r.clone(), None if i + 1 == levels.len() => to..to + 1.0, _ => change(to, from) };
                    let range = VisibilityRange { start_margin: std::mem::replace(&mut start, end.clone()), end_margin: end, use_aabb: false };
                    from = to;
                    let Some(m) = mesh else { continue };
                    let mut e = c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(*place)));
                    // The first level casts for itself if it shows exactly as far as it should cast.
                    if card.is_some() { if i == 0 && casts.first().is_some_and(|c| *c == (0, range.clone())) { itself = true } else { e.insert(NotShadowCaster); } }
                    if levels.len() > 1 || card.is_some() { e.insert(range); }
                }
                for (who, range) in casts.into_iter().skip(itself as usize) {
                    let (Some(m), mat, _) = &levels[who] else { continue };
                    let m = wide.as_ref().filter(|_| who == 2).unwrap_or(m);
                    c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(*place), range, RenderLayers::layer(SHADOW_ONLY)));
                }
            }
            if let (Some((mesh, mat, _)), Some(card), Some(card_in)) = (&h.far, card, card_in) {
                c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), VisibilityRange { start_margin: card_in, end_margin: 1e5..1e5 + 1.0, use_aabb: false }, NotShadowCaster));
                // The width of the end margin tells its shader from where the card shows, see `scatter_at`.
                // Over the real leaves of a near level its shadow lights the top of the crown in one patch and leaves the middle dark. So it casts
                // only from where leaves are too small on the screen to pay for their own.
                c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), VisibilityRange { start_margin: hand_over.clone(), end_margin: 1e5..1e5 + card, use_aabb: false }, RenderLayers::layer(SHADOW_ONLY)));
            }
        })
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artifactgen::glam::Vec3;

    #[test]
    fn one_caster_at_every_distance_whatever_levels_there_are() {
        let sets: [(&str, &[(bool, f32)], f32); 9] = [
            ("an oak", &[(true, 17.6), (true, 44.0), (true, 99.0)], 25.96),
            ("ends of its own", &[(true, 10.0), (true, 20.0), (true, 44.0)], 25.96),
            ("a long first", &[(true, 35.0), (true, 44.0)], 35.0),
            ("one level", &[(true, 44.0)], 44.0),
            ("one short level", &[(true, 9.0)], 44.0),
            ("an empty middle", &[(true, 10.0), (false, 20.0), (true, 44.0)], 30.0),
            ("an empty last", &[(true, 10.0), (true, 20.0), (false, 44.0)], 30.0),
            ("an empty first", &[(false, 10.0), (true, 44.0)], 30.0),
            ("only the first casts", &[(true, 17.6), (true, 44.0)], 17.6),
        ];
        for (what, levels, card) in sets {
            for bare in [false, true] {
                let all = casters(levels, card, bare);
                assert!(all.iter().all(|c| levels[c.0].0), "{what}: an empty level casts");
                let steps = levels.iter().map(|l| l.1).chain([card, 0.0]).flat_map(|d| [d - 0.001, d, d + 0.001]).chain((0..500).map(|i| i as f32 * 0.1));
                for d in steps.filter(|d| *d >= 0.0) {
                    let n = all.iter().filter(|c| c.1 <= d && d < c.2).count() + (d >= card) as usize;
                    assert_eq!(n, 1, "{what}, bare {bare}: {n} casters at {d} m: {all:?}");
                }
            }
        }
        assert!(casters(&[(false, 10.0), (false, 44.0)], 30.0, false).is_empty());
        // An oak takes one more entity for each part.
        assert_eq!(casters(&[(true, 17.6), (true, 44.0), (true, 99.0)], 25.96, false), [(0, 0.0, 17.6), (2, 17.6, 25.96)]);
        // Without leaves the middle level casts what one sees of it.
        assert_eq!(casters(&[(true, 17.6), (true, 44.0), (true, 99.0)], 25.96, true), [(0, 0.0, 17.6), (1, 17.6, 25.96)]);
    }
    /// Bevy's fade: is a mesh drawn at the pixel with this threshold, 0 to 15? The processor leaves it out before that.
    fn drawn(r: &VisibilityRange, d: f32, threshold: i32) -> bool {
        if !r.is_visible_at_all(d) { return false }
        let far = d >= r.end_margin.start;
        let b = if far { &r.end_margin } else { &r.start_margin };
        let level = if far { 0 } else { -16 } + (((d - b.start) / (b.end - b.start) * 16.0).round() as i32).clamp(0, 16);
        !(level <= -16 || level >= 16 || level > 0 && level + threshold >= 16 || level < 0 && 1 + level + threshold <= 0)
    }
    #[test]
    fn one_level_shows_and_one_casts_through_every_fade() {
        // A mesh of its own for each part and level, so an entity says what it is. A level: is there a mesh, and up to where.
        type Parts<'a> = &'a [(bool, &'a [(bool, f32)])];
        let sets: [(&str, Parts, f32); 10] = [
            ("a bare tree", &[(false, &[(true, 17.6), (true, 44.0), (true, 99.0)]), (true, &[(true, 17.6), (true, 44.0), (true, 99.0)])], 25.96),
            ("an oak", &[(false, &[(true, 17.6), (true, 44.0), (true, 99.0)]), (true, &[(true, 17.6), (true, 44.0), (true, 99.0)])], 25.96),
            ("a change just before the card", &[(true, &[(true, 10.0), (true, 25.0), (true, 50.0), (true, 70.0)])], 25.96),
            ("two changes close together", &[(true, &[(true, 10.0), (true, 10.2), (true, 43.9), (true, 70.0)])], 25.96),
            ("parts that change apart", &[(false, &[(true, 9.0), (true, 24.0), (true, 50.0)]), (true, &[(true, 17.6), (true, 43.0), (true, 99.0)])], 25.96),
            ("a fence of one level", &[(false, &[(true, 44.0)]), (true, &[(true, 17.6), (true, 44.0), (true, 99.0)])], 25.96),
            ("a solid that shows for long", &[(false, &[(true, 35.0), (true, 50.0)]), (true, &[(true, 17.6), (true, 44.0), (true, 99.0)])], 25.96),
            ("only the finest leaves cast", &[(false, &[(true, 44.0)]), (true, &[(true, 17.6), (true, 44.0), (true, 99.0)])], 0.0),
            ("leaves cast as far as they show", &[(true, &[(true, 17.6), (true, 44.0), (true, 99.0)])], f32::INFINITY),
            ("no leaves", &[(false, &[(true, 17.6), (true, 44.0), (true, 99.0)])], 25.96),
        ];
        for (what, parts, to) in sets {
            let (mut meshes, mut world) = (Assets::<Mesh>::default(), World::new());
            let mut own = std::collections::HashMap::new();
            let mut add = |part: usize| { let m = meshes.add(Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)); own.insert(m.id(), part); m };
            let h = ThingHandles {
                parts: parts.iter().enumerate().map(|(k, p)| (bevy::math::Vec3::ZERO, p.0, p.1.iter().map(|l| (l.0.then(|| add(k)), Handle::default(), l.1)).collect())).collect(),
                wide: parts.iter().map(|_| None).collect(), bare: what == "a bare tree", far: Some((add(99), Handle::default(), 44.0)), leaves_cast_to: to,
            };
            for quality in [1.0, 0.37] {
                let mut queue = bevy::ecs::world::CommandQueue::default();
                let tree = spawn_thing(&mut Commands::new(&mut queue, &world), &h, Transform::default(), quality);
                queue.apply(&mut world);
                let all: Vec<(usize, VisibilityRange, bool, bool)> = world.query::<(&ChildOf, &Mesh3d, &VisibilityRange, Has<RenderLayers>, Has<NotShadowCaster>)>().iter(&world).filter(|e| e.0.parent() == tree).map(|(_, m, r, hidden, quiet)| (own[&m.id()], r.clone(), !hidden, !quiet)).collect();
                let edges: Vec<f32> = all.iter().flat_map(|e| [e.1.start_margin.start, e.1.start_margin.end, e.1.end_margin.start, e.1.end_margin.end]).filter(|d| *d < 1e3).flat_map(|d| [d - 0.001, d, d + 0.001]).collect();
                for d in edges.into_iter().chain((1..4000).map(|i| i as f32 * 0.02)).filter(|d| *d > 0.0) { for t in 0..16 { for part in 0..parts.len() {
                    let n = |shows: bool| all.iter().filter(|e| (e.0 == part || e.0 == 99) && if shows { e.2 } else { e.3 } && drawn(&e.1, d, t)).count();
                    assert_eq!((n(true), n(false)), (1, 1), "{what}, part {part}, {d} m, threshold {t}: shown and casting, {:?}", all.iter().map(|e| (e.0, e.1.start_margin.clone(), e.1.end_margin.clone(), e.2, e.3)).collect::<Vec<_>>());
                } } }
                if quality == 1.0 && what == "an oak" { assert_eq!(all.len(), 8, "an oak takes more entities than it did") }
            }
        }
    }
    /// The multiplier itself, from a tree as a game uploads it: a caster of leaves ends where the card's begins.
    #[test]
    fn leaves_of_an_11_m_oak_cast_to_26_m() {
        use crate::artifactgen::{Tex, TexKind, thing::{Level, Part}};
        let leaf = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], uv: vec![Default::default(); 3], tan: vec![Default::default(); 3], idx: vec![0, 1, 2], ..Default::default() };
        let one = |k| Tex::new(64, 64, k, vec![255; 64 * 64 * 4]);
        let tex = PbrTextures { albedo: one(TexKind::Color), normal: one(TexKind::Normal), orm: one(TexKind::Linear) };
        let turning = Turning::draw(&[(&leaf, &tex)], 1024, 0.0, 44.0);
        let part = Part { name: "leaves".into(), at: Vec3::ZERO, levels: [17.6, 44.0, 99.0].map(|until| Level { mesh: leaf.clone(), tex: 0, until }).into(), leafy: true, swings: 0.0 };
        let h = upload_thing(&Baked { parts: vec![part], tex: vec![tex], turning: Some(turning), ms: 0.0 }, &mut Assets::default(), &mut Assets::default(), &mut Assets::default(), &mut Assets::default());
        let (mut world, mut queue) = (World::new(), bevy::ecs::world::CommandQueue::default());
        spawn_thing(&mut Commands::new(&mut queue, &world), &h, Transform::default(), 1.0);
        queue.apply(&mut world);
        let casts: Vec<VisibilityRange> = world.query_filtered::<&VisibilityRange, (With<RenderLayers>, Without<NotShadowCaster>)>().iter(&world).cloned().collect();
        let here = |r: &std::ops::Range<f32>| (r.start - 23.364).abs() < 0.01 && (r.end - 28.556).abs() < 0.01;
        assert_eq!((casts.iter().filter(|r| here(&r.end_margin)).count(), casts.iter().filter(|r| here(&r.start_margin)).count()), (1, 1), "leaves stop and the card starts: {:?}", casts.iter().map(|r| (r.start_margin.clone(), r.end_margin.clone())).collect::<Vec<_>>());
    }
    /// Behind the first level the net of twigs in the shadow stays, because the tree casts the very meshes one sees. In leaf the third level casts.
    #[test]
    fn a_bare_tree_casts_what_one_sees() {
        use crate::artifactgen::{skin::TreeKind, thing::Thing, tree::TreeParams};
        for kind in [TreeKind::Beech, TreeKind::Birch] { for leaves in [0.0, 1.0] {
            let b = Thing::Tree(TreeParams { leaves, texture_size: 512, bark_size: Some(256), ..TreeParams::fit(kind, 11.0, 1) }).bake();
            let names: Vec<String> = b.parts.iter().filter(|p| p.name != "far").map(|p| p.name.to_string()).collect();
            let mut meshes = Assets::<Mesh>::default();
            let h = upload_thing(&b, &mut meshes, &mut Assets::default(), &mut Assets::default(), &mut Assets::default());
            assert_eq!((h.bare, h.wide.iter().all(|w| w.is_none())), (leaves == 0.0, leaves == 0.0), "{kind:?}, leaves {leaves}: {names:?}");
            let (mut world, mut queue) = (World::new(), bevy::ecs::world::CommandQueue::default());
            spawn_thing(&mut Commands::new(&mut queue, &world), &h, Transform::default(), 1.0);
            queue.apply(&mut world);
            let all: Vec<_> = world.query::<(&Mesh3d, &VisibilityRange, Has<RenderLayers>, Has<NotShadowCaster>)>().iter(&world).map(|e| (e.0.id(), e.1.clone(), !e.2, !e.3)).collect();
            assert_eq!(names.len(), 2, "{names:?}");
            for ((part, name), wide) in h.parts.iter().zip(&names).zip(&h.wide) {
                let own: Vec<_> = part.2.iter().filter_map(|l| l.0.as_ref().map(|m| m.id())).collect();
                assert_eq!(own.len(), 3, "{kind:?} {name}: a level is empty");
                // In leaf the third level casts, and of the leaves its wider copy.
                let third = wide.as_ref().map_or(own[2], |w| w.id());
                let caster = if leaves == 0.0 { own[1] } else { third };
                // The first change is over at 17.6 m, and the far card starts to cast at 23.4 m.
                for d in (0..58).map(|i| 17.61 + i as f32 * 0.1) {
                    let at = |shows: bool| all.iter().filter(|e| (own.contains(&e.0) || e.0 == third) && if shows { e.2 } else { e.3 } && e.1.is_visible_at_all(d)).map(|e| e.0).collect::<Vec<_>>();
                    assert_eq!(at(true), [own[1]], "{kind:?} {name}, {d} m");
                    assert_eq!(at(false), [caster], "{kind:?} {name}, leaves {leaves}, {d} m: the wrong mesh casts");
                }
            }
        } }
    }
    #[test]
    fn a_part_to_the_side_changes_with_its_tree() {
        use crate::artifactgen::{Tex, TexKind, thing::{Level, Part}};
        let leaf = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], uv: vec![Default::default(); 3], tan: vec![Default::default(); 3], idx: vec![0, 1, 2], ..Default::default() };
        let one = |k| Tex::new(64, 64, k, vec![255; 64 * 64 * 4]);
        let tex = PbrTextures { albedo: one(TexKind::Color), normal: one(TexKind::Normal), orm: one(TexKind::Linear) };
        let turning = Turning::draw(&[(&leaf, &tex)], 1024, 0.0, 44.0);
        let part = Part { name: "side".into(), at: Vec3::X * 5.0, levels: vec![Level { mesh: leaf, tex: 0, until: 44.0 }], leafy: true, swings: 0.0 };
        let mut meshes = Assets::<Mesh>::default();
        let h = upload_thing(&Baked { parts: vec![part], tex: vec![tex], turning: Some(turning), ms: 0.0 }, &mut meshes, &mut Assets::default(), &mut Assets::default(), &mut Assets::default());
        assert_eq!(h.parts[0].0, bevy::math::Vec3::ZERO);
        let m = meshes.get(h.parts[0].2[0].0.as_ref().unwrap()).unwrap();
        assert_eq!(m.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap()[1], [6.0, 0.0, 0.0]);
    }
    /// Bevy's ray tracing takes a mesh only with exactly these four, in this order. See `is_mesh_raytracing_compatible` in `bevy_solari`.
    #[test]
    fn rays_get_a_trunk_with_the_four_basic_channels() {
        use crate::artifactgen::{skin::TreeKind, tree::{TreeParams, generate_tree}};
        let t = generate_tree(&TreeParams { texture_size: 512, ..TreeParams::fit(TreeKind::Oak, 6.0, 1) });
        let wood = &t.lods[0].wood;
        assert!(!wood.below.is_empty(), "this trunk has no shares, so it says nothing");
        let has = |m: Mesh| m.attributes().map(|a| a.0.id).collect::<Vec<_>>();
        let four = [Mesh::ATTRIBUTE_POSITION.id, Mesh::ATTRIBUTE_NORMAL.id, Mesh::ATTRIBUTE_UV_0.id, Mesh::ATTRIBUTE_TANGENT.id];
        assert_eq!(has(to_mesh(wood, false)), four);
        assert!(has(to_grown_mesh(wood, false, true)).contains(&Mesh::ATTRIBUTE_UV_1.id), "a still tree lost its shares");
    }
    #[test]
    fn both_sides_of_a_sheet_look_the_same_to_the_eye_and_to_rays() {
        use artifactgen::glam::{Vec2, Vec3, Vec4};
        // The second triangle is wound the wrong way round.
        let m = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::NEG_Z, Vec3::new(1.0, 0.0, -1.0)], nrm: vec![Vec3::Y; 4], uv: vec![Vec2::ZERO; 4], tan: vec![Vec4::new(0.6, 0.0, 0.8, 1.0); 4], idx: vec![0, 1, 2, 1, 2, 3], ..Default::default() };
        let (eye, two) = (to_drawn_mesh(&m), two_sided(&m));
        assert!(!eye.enable_raytracing && to_mesh(&two, false).enable_raytracing);
        assert_eq!((eye.indices().unwrap().len(), two.tris()), (6, 4));
        let up = |idx: &[u32]| idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| two.pos[i as usize]); (b - a).cross(c - a).y > 0.0 }).collect::<Vec<_>>();
        assert_eq!(up(&eye.indices().unwrap().iter().map(|i| i as u32).collect::<Vec<_>>()), [true, true]);
        assert_eq!(up(&two.idx), [true, false, true, false]);
        // A slope in the normal map, put into the world as Bevy does it.
        let slope = Vec3::new(0.6, 0.3, 0.74);
        let world = |n: Vec3, t: Vec4, s: Vec3| { let x = t.truncate(); x * s.x + n.cross(x) * t.w * s.y + n * s.z };
        for i in 0..4 {
            // The eye: Bevy turns the sample round on the back.
            let (front, back) = (world(m.nrm[i], m.tan[i], slope), world(m.nrm[i], m.tan[i], -slope));
            assert!(world(two.nrm[i], two.tan[i], slope).abs_diff_eq(front, 1e-6));
            assert!(world(two.nrm[i + 4], two.tan[i + 4], slope).abs_diff_eq(back, 1e-6), "the back bends the other way for rays");
        }
    }
    /// Wood and stone go to the rays with a plain material, leaves and empty first levels do not.
    #[test]
    fn rays_get_the_solid_parts_of_a_thing() {
        use crate::artifactgen::{Tex, TexKind, thing::{Level, Part}};
        let one = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], uv: vec![Default::default(); 3], tan: vec![Default::default(); 3], aux: vec![Default::default(); 3], below: vec![0.5; 3], flutter: vec![], idx: vec![0, 1, 2] };
        let flat = |k| Tex::new(4, 4, k, vec![255; 64]);
        let tex = PbrTextures { albedo: flat(TexKind::Color), normal: flat(TexKind::Normal), orm: flat(TexKind::Linear) };
        let part = |name: &str, leafy, first: MeshData| Part { name: name.into(), at: Vec3::X, levels: vec![Level { mesh: first, tex: 0, until: 9.0 }, Level { mesh: one.clone(), tex: 0, until: 44.0 }], leafy, swings: 0.0 };
        let b = Baked { parts: vec![part("wood", false, one.clone()), part("leaves", true, one.clone()), part("far", false, MeshData::default()), part("block", false, one.clone())], tex: vec![tex], turning: None, ms: 0.0 };
        let (mut meshes, mut mats) = (Assets::<Mesh>::default(), Assets::<StandardMaterial>::default());
        let got = upload_solids_rt(&b, &mut meshes, &mut mats, &mut Assets::default());
        let rest = upload_leaves(&b, &mut Assets::default(), &mut Assets::default(), &mut Assets::default(), &mut Assets::default());
        assert!(rest.parts.len() == 1 && rest.wide.len() == 1 && rest.parts[0].1, "the usual way of drawing keeps the leaves, and nothing stands there twice");
        assert_eq!(got.len(), 2, "the wood and the block, not the leaves and not the stand-in");
        assert_eq!(mats.len(), 1, "parts with one texture share a material");
        for s in &got {
            let m = meshes.get(&s.mesh).unwrap();
            assert!(m.enable_raytracing && s.at == bevy::math::Vec3::X && s.until == f32::INFINITY && s.triangles == 1);
            assert_eq!(m.attributes().count(), 4, "rays take only the four basic channels");
        }
    }
    /// A ground without plants has empty tiles. Ray tracing must leave them alone.
    #[test]
    fn rays_never_look_for_an_empty_mesh() {
        let full = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], uv: vec![Default::default(); 3], tan: vec![Default::default(); 3], idx: vec![0, 1, 2], ..Default::default() };
        for sway in [false, true] {
            assert!(!to_mesh(&MeshData::default(), sway).enable_raytracing, "rays look for an empty mesh, sway {sway}");
            assert!(to_mesh(&full, sway).enable_raytracing, "rays miss a real mesh, sway {sway}");
        }
        assert!(!to_grown_mesh(&MeshData::default(), true, true).enable_raytracing);
    }
    #[test]
    fn a_shift_that_is_no_number_does_nothing() {
        assert_eq!([f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0, 0.05, 7.0].map(shift), [0.0, 0.0, 0.0, 0.0, 0.05, 1.0]);
    }
    #[test]
    fn wider_cards_stay_where_they_are() {
        let two = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::X * 5.0, Vec3::X * 6.0, Vec3::X * 5.0 + Vec3::Y], idx: vec![0, 1, 2, 3, 4, 5], ..Default::default() };
        let w = wider(&two, 1.1);
        for t in 0..2 {
            let v = |m: &MeshData, k: usize| m.pos[t * 3 + k];
            let mid = |m: &MeshData| (v(m, 0) + v(m, 1) + v(m, 2)) / 3.0;
            assert!(mid(&w).distance(mid(&two)) < 1e-5 && (v(&w, 0).distance(v(&w, 1)) - 1.1).abs() < 1e-5);
        }
        assert!(wider(&MeshData::default(), 1.1).pos.is_empty());
    }
    #[test]
    fn a_tree_without_wind_keeps_its_shares() {
        use bevy::mesh::VertexAttributeValues::Float32x2;
        let sent = |m: &MeshData, sway| match to_grown_mesh(m, sway, false).attribute(Mesh::ATTRIBUTE_UV_1) { Some(Float32x2(v)) => Some(v.clone()), _ => None };
        let three = |aux: &[[f32; 2]], below: &[f32]| MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], aux: aux.iter().map(|a| (*a).into()).collect(), below: below.into(), idx: vec![0, 1, 2], ..Default::default() };
        let v = sent(&three(&[[0.3, 0.2]; 3], &[0.6; 3]), false).expect("a still tree lost its shares");
        assert!(v.iter().all(|v| v[0] == 0.0 && ((v[1].floor() - 2.0) / 254.0 - 0.6).abs() < 0.002 && (v[1].fract() / 0.999 - 0.2).abs() < 1e-4), "{v:?}");
        // Short data is filled up with a place in the open, and what never had shares gets none.
        let v = sent(&three(&[[0.3, 0.2]], &[0.6]), true).unwrap();
        assert_eq!((v.len(), v[1], v[2]), (3, [0.0, 1.0], [0.0, 1.0]));
        assert_eq!(sent(&three(&[], &[0.6; 3]), true).unwrap().len(), 3);
        assert!(sent(&three(&[[0.3, 0.2]; 3], &[]), false).is_none() && sent(&three(&[], &[]), true).is_none());
    }
    /// A tree that lacks its turning picture, its nearest wood or all of it keeps the long wave.
    #[test]
    fn a_tree_with_missing_parts_keeps_its_height() {
        use crate::artifactgen::{glam::Vec3, thing::{Level, Part}};
        let up = |y: f32, flutter: Vec<f32>| MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y * y], flutter, ..Default::default() };
        let part = |name: &str, meshes: Vec<MeshData>| Part { name: name.into(), at: Vec3::ZERO, levels: meshes.into_iter().map(|mesh| Level { mesh, tex: 0, until: 1.0 }).collect(), leafy: name != "wood", swings: 0.35 };
        let of = |parts| half_tall(&Baked { parts, tex: vec![], turning: None, ms: 0.0 });
        assert_eq!(of(vec![part("wood", vec![MeshData::default(), up(12.0, vec![])])]), 6.0);
        assert_eq!(of(vec![part("wood", vec![MeshData::default()]), part("leaves", vec![up(12.0, vec![0.0, 0.0, 0.03])])]), 6.0);
        assert_eq!(of(vec![part("leaves", vec![up(12.0, vec![0.0, 0.0, 0.03])])]), 6.0);
        assert_eq!(of(vec![part("twigs", vec![up(12.0, vec![])])]), 6.0);
        assert_eq!(of(vec![part("hedge", vec![up(2.0, vec![])])]), 0.0);
    }
    /// Only our own upload of a tree joins the wind and the flutter in one number.
    #[test]
    fn flutter_is_sent_for_trees_alone() {
        use bevy::mesh::VertexAttributeValues::Float32x2;
        let m = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], aux: vec![(0.25, 1.0).into(); 3], flutter: vec![0.0, 0.0302, 9.0], idx: vec![0, 1, 2], ..Default::default() };
        let sent = |g: Mesh| match g.attribute(Mesh::ATTRIBUTE_UV_1) { Some(Float32x2(v)) => v.iter().map(|v| v[0]).collect::<Vec<_>>(), _ => vec![] };
        assert_eq!(sent(to_grown_mesh(&m, true, true)), [0.25, 30.25, 200.25]);
        for g in [to_mesh(&m, true), to_grown_mesh(&m, true, false)] { assert_eq!(sent(g), [0.25; 3]) }
        assert_eq!(sent(to_grown_mesh(&MeshData { flutter: vec![], ..m.clone() }, true, true)), [0.25; 3]);
    }
    #[test]
    fn leaves_that_share_a_direction_get_rougher() {
        let card = |lean: f32| MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::new(lean.sin(), 0.0, lean.cos()); 3], idx: vec![0, 1, 2], ..Default::default() };
        assert!(hidden_spread(&card(0.0)) < 1e-5, "a leaf with its own direction keeps its gloss");
        let (some, more) = (hidden_spread(&card(0.3)), hidden_spread(&card(0.6)));
        assert!(0.05 < some && some < more, "{some} {more}");
        // The same direction seen from the back.
        assert!((hidden_spread(&card(0.3 + std::f32::consts::PI)) - some).abs() < 1e-3);
    }
    #[test]
    fn a_broken_mesh_keeps_its_gloss() {
        let good = MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], idx: vec![0, 1, 2], ..Default::default() };
        let broken = [
            MeshData::default(),
            MeshData { nrm: vec![Vec3::Z], ..good.clone() },
            MeshData { idx: vec![0, 1, 9], ..good.clone() },
            MeshData { idx: vec![0, 1], ..good.clone() },
            MeshData { nrm: vec![Vec3::NAN; 3], ..good.clone() },
            MeshData { pos: vec![Vec3::ONE; 3], ..good },
        ];
        for (i, m) in broken.iter().enumerate() { assert_eq!(hidden_spread(m), 0.0, "mesh {i}") }
    }
}
