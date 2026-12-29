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
    // A tree without wind still shades itself. What a mesh does not say stands still in the open.
    if sway && !m.aux.is_empty() || !m.below.is_empty() {
        let of = |i: usize| m.aux.get(i).copied().unwrap_or(artifactgen::glam::Vec2::Y);
        out.insert_attribute(Mesh::ATTRIBUTE_UV_1, (0..m.pos.len()).map(|i| { let v = of(i); [if sway { v.x } else { 0.0 }, m.below.get(i).map_or(v.y, |b| both_shares(v.y, *b))] }).collect::<Vec<_>>());
    }
    out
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
    CoverHandles { variants: c.variants.iter().map(|v| v.each_ref().map(|m| meshes.add(to_mesh(m, true)))).collect(), shadows: c.shadows.iter().map(|m| meshes.add(to_mesh(m, true))).collect(), far_shadows: c.far_shadows.iter().map(|m| meshes.add(to_mesh(m, true))).collect(), material: mats.add(CoverMaterial { base, extension: Sway { wind: WindUniform { before: Vec4::new(0.0, c.params.species.give().1, 0.0, 0.0), ..default() }, ..default() } }) }
}
/// Bevy's ray tracers shade a surface from its stored normal only, so a single sheet goes black from behind.
/// This gives the leaf a real second side, each with its own normal.
pub fn two_sided(m: &MeshData) -> MeshData {
    let n = m.pos.len() as u32;
    let mut o = MeshData { aux: vec![], below: vec![], ..m.clone() };
    o.pos.extend(m.pos.iter().zip(&m.nrm).map(|(p, d)| *p - *d * 0.00005));
    o.nrm.extend(m.nrm.iter().map(|d| -*d));
    o.uv.extend_from_slice(&m.uv);
    o.tan.extend(m.tan.iter().map(|t| artifactgen::glam::Vec4::new(t.x, t.y, t.z, -t.w)));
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
/// Of the distance at which a tree's far card shows, the share up to which leaves cast its shadow: 30 of 44 m for an oak of 11 m.
const LEAVES_CAST: f32 = 0.68;
/// Which level of a part casts its shadow, from where to where. `levels`: is there a mesh, and up to where it shows, the first from 0 on. From
/// `card` on the far card casts. The first level casts for itself, and behind it the next lighter mesh does. There are no gaps and never two,
/// whatever levels a game brings.
fn casters(levels: &[(bool, f32)], card: f32) -> Vec<(usize, f32, f32)> {
    let mut out: Vec<(usize, f32, f32)> = vec![];
    let mut from = 0.0;
    for (i, (mesh, until)) in levels.iter().enumerate() {
        // The last one goes on to the card.
        let to = if i + 1 == levels.len() { card } else { until.min(card) };
        if to <= from { continue }
        let lighter = || (i + 1..levels.len()).chain((0..=i).rev()).find(|k| levels[*k].0);
        let Some(who) = (if i == 0 && *mesh { Some(0) } else { lighter() }) else { return out };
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
/// Handles for a wall, a tree or anything else from `artifactgen::thing`.
#[derive(Clone)]
pub struct ThingHandles {
    /// Place, then levels: mesh (none shows nothing), material, and how far it shows. The flag says if it is made of leaves.
    parts: Vec<(Vec3, bool, Vec<(Option<Handle<Mesh>>, Handle<CoverMaterial>, f32)>)>,
    /// For each part the leaves that cast behind the first level, if not the ones that show. See `WIDER`.
    wide: Vec<Option<Handle<Mesh>>>,
    /// A tree's far shape, and from where on it stands in for the whole tree.
    far: Option<(Handle<Mesh>, Handle<FarMaterial>, f32)>,
    /// Up to this many metres a tree's leaves cast its shadow, and from there on its far card does, which costs less and draws coarser
    /// patches. It counts at scale 1 and quality 1, like all distances here. 0 turns it off: then only the finest leaves cast for themselves,
    /// up to where they end. `f32::INFINITY` lets leaves cast as far as they show.
    pub leaves_cast_to: f32,
}
fn upload_far(t: &Turning, swings: f32, spread: f32, meshes: &mut Assets<Mesh>, mats: &mut Assets<FarMaterial>, images: &mut Assets<Image>) -> (Handle<Mesh>, Handle<FarMaterial>) {
    let mut tex = t.tex.clone();
    if !cover::READS_BC.load(std::sync::atomic::Ordering::Relaxed) { for t in [&mut tex.albedo, &mut tex.normal, &mut tex.orm] { t.unpack() } }
    let base = to_material(&tex, images, false);
    filter_less(&base, images);
    let base = StandardMaterial { opaque_render_method: OpaqueRendererMethod::Forward, alpha_mode: AlphaMode::Mask(0.5), diffuse_transmission: 1.0, double_sided: true, cull_mode: None, occlusion_texture: None, ..base };
    let shape = Vec4::new(t.centre.y, t.wide, t.tall, t.give);
    let mat = mats.add(FarMaterial { base, extension: Turn { wind: WindUniform { before: Vec4::new(0.0, swings, spread, t.nearer), ..default() }, shape, ..default() } });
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
    let mut made: Vec<((usize, bool, u32), Handle<CoverMaterial>)> = vec![];
    let far = b.turning.as_ref().map(|t| {
        let spread = b.parts.iter().filter(|p| p.leafy).find_map(|p| p.levels.first()).map_or(0.0, |l| hidden_spread(&l.mesh));
        let (mesh, mat) = upload_far(t, b.parts.iter().map(|p| p.swings).fold(0.0, f32::max), spread, meshes, far_mats, images);
        (mesh, mat, t.from)
    });
    let own = far.as_ref().and_then(|f: &(_, Handle<FarMaterial>, _)| far_mats.get(&f.1)).map(|m| (m.extension.shape, m.base.metallic_roughness_texture.clone())).unwrap_or_default();
    // The turning picture replaces the crossed ones, which are there for engines without it.
    let parts = b.parts.iter().filter(|p| b.turning.is_none() || p.name != "far").map(|p| {
        let levels = p.levels.iter().map(|l| {
            let key = (l.tex, p.leafy, p.swings.to_bits());
            let mat = made.iter().find(|m| m.0 == key).map(|m| m.1.clone()).unwrap_or_else(|| {
                let base = to_material(&b.tex[l.tex], images, !p.leafy);
                // Our shaders do the wind, and Bevy's deferred path would skip them.
                let base = StandardMaterial { opaque_render_method: OpaqueRendererMethod::Forward, depth_map: own.1.clone(), max_parallax_layer_count: 0.0, ..base };
                let base = if p.leafy {
                    filter_less(&base, images);
                    StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), diffuse_transmission: 1.0, double_sided: true, cull_mode: None, occlusion_texture: None, ..base }
                } else { base };
                let spread = if p.leafy { hidden_spread(&l.mesh) } else { 0.0 };
                let m = mats.add(CoverMaterial { base, extension: Sway { wind: WindUniform { before: Vec4::new(0.0, p.swings, spread, 0.0), ..default() }, shape: own.0, ..default() } });
                made.push((key, m.clone()));
                m
            });
            ((!l.mesh.idx.is_empty()).then(|| meshes.add(to_mesh(&l.mesh, p.swings > 0.0))), mat, l.until)
        }).collect();
        (p.at, p.leafy, levels)
    }).collect();
    let leaves_cast_to = far.as_ref().map_or(0.0, |f| f.2 * LEAVES_CAST);
    // The third level casts behind the first, see `casters`.
    let wide = b.parts.iter().filter(|p| b.turning.is_none() || p.name != "far").map(|p| {
        let l = p.levels.get(2).filter(|l| p.leafy && far.is_some() && !l.mesh.idx.is_empty())?;
        Some(meshes.add(to_mesh(&wider(&l.mesh, WIDER), p.swings > 0.0)))
    }).collect();
    ThingHandles { parts, wide, far, leaves_cast_to }
}
/// Spawns a thing with all its levels of detail. `quality` stretches the switch distances.
pub fn spawn_thing(cmd: &mut Commands, h: &ThingHandles, at: Transform, quality: f32) -> Entity {
    let q = at.scale.max_element() * quality;
    let edge = |d: f32| if d == 0.0 { 0.0..0.0 } else { d * 0.93..d };
    let card = h.far.as_ref().map(|f| f.2 * q);
    // The finest leaves cast as long as they show.
    let first = h.parts.iter().filter_map(|p| p.2.first().filter(|l| l.0.is_some()).map(|l| if p.2.len() == 1 { f32::MAX } else { l.2 * q })).fold(0.0, f32::max);
    let from_card = card.map(|c| (h.leaves_cast_to * q).max(first).min(c));
    // The leaves hand their shadow over to the card little by little: 6 m for an oak of 11 m.
    let hand_over = from_card.map_or(0.0..0.0, |x| if x * 0.9 >= first && card.is_some_and(|c| x * 1.1 <= c) { x * 0.9..x * 1.1 } else { edge(x) });
    // Elsewhere casters change over the same metres as the levels that show, so each shadow lies on its own leaves.
    let casts = |a: f32, b: f32| VisibilityRange { start_margin: edge(a), end_margin: if Some(b) == from_card { hand_over.clone() } else { edge(b) }, use_aabb: false };
    cmd.spawn((at, Visibility::default()))
        .with_children(|c| {
            for ((place, _, levels), wide) in h.parts.iter().zip(&h.wide) {
                let mut from = 0.0;
                for (i, (mesh, mat, until)) in levels.iter().enumerate() {
                    let last = i + 1 == levels.len();
                    let to = card.map_or(*until * q, |c| if last { c } else { c.min(until * q) });
                    if let Some(m) = mesh && to > from {
                        let mut e = c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(*place)));
                        if levels.len() > 1 || card.is_some() { e.insert(VisibilityRange { start_margin: edge(from), end_margin: if last && card.is_none() { to..to + 1.0 } else { edge(to) }, use_aabb: false }); }
                        if i > 0 && card.is_some() { e.insert(NotShadowCaster); }
                    }
                    from = to;
                }
                // Bevy lets both levels cast in full while they fade, and each would shade the other's leaves. So behind the first level stand
                // casters that only lights see. They fade in the sun's pass, see `fade_in_sun`.
                let Some(end) = from_card else { continue };
                for (who, a, b) in casters(&levels.iter().map(|l| (l.0.is_some(), l.2 * q)).collect::<Vec<_>>(), end) {
                    let (Some(m), mat, _) = &levels[who] else { continue };
                    let m = wide.as_ref().filter(|_| who == 2).unwrap_or(m);
                    if a > 0.0 || who > 0 { c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(*place), casts(a, b), RenderLayers::layer(SHADOW_ONLY))); }
                }
            }
            if let (Some((mesh, mat, _)), Some(card), Some(_)) = (&h.far, card, from_card) {
                c.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), VisibilityRange { start_margin: edge(card), end_margin: 1e5..1e5 + 1.0, use_aabb: false }, NotShadowCaster));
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
            ("an oak", &[(true, 17.6), (true, 44.0), (true, 99.0)], 29.92),
            ("ends of its own", &[(true, 10.0), (true, 20.0), (true, 44.0)], 29.92),
            ("a long first", &[(true, 35.0), (true, 44.0)], 35.0),
            ("one level", &[(true, 44.0)], 44.0),
            ("one short level", &[(true, 9.0)], 44.0),
            ("an empty middle", &[(true, 10.0), (false, 20.0), (true, 44.0)], 30.0),
            ("an empty last", &[(true, 10.0), (true, 20.0), (false, 44.0)], 30.0),
            ("an empty first", &[(false, 10.0), (true, 44.0)], 30.0),
            ("only the first casts", &[(true, 17.6), (true, 44.0)], 17.6),
        ];
        for (what, levels, card) in sets {
            let all = casters(levels, card);
            assert!(all.iter().all(|c| levels[c.0].0), "{what}: an empty level casts");
            let steps = levels.iter().map(|l| l.1).chain([card, 0.0]).flat_map(|d| [d - 0.001, d, d + 0.001]).chain((0..500).map(|i| i as f32 * 0.1));
            for d in steps.filter(|d| *d >= 0.0) {
                let n = all.iter().filter(|c| c.1 <= d && d < c.2).count() + (d >= card) as usize;
                assert_eq!(n, 1, "{what}: {n} casters at {d} m: {all:?}");
            }
        }
        assert!(casters(&[(false, 10.0), (false, 44.0)], 30.0).is_empty());
        // An oak takes one more entity for each part.
        assert_eq!(casters(&[(true, 17.6), (true, 44.0), (true, 99.0)], 29.92), [(0, 0.0, 17.6), (2, 17.6, 29.92)]);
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
        let sent = |m: &MeshData, sway| match to_mesh(m, sway).attribute(Mesh::ATTRIBUTE_UV_1) { Some(Float32x2(v)) => Some(v.clone()), _ => None };
        let three = |aux: &[[f32; 2]], below: &[f32]| MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::Z; 3], aux: aux.iter().map(|a| (*a).into()).collect(), below: below.into(), idx: vec![0, 1, 2], ..Default::default() };
        let v = sent(&three(&[[0.3, 0.2]; 3], &[0.6; 3]), false).expect("a still tree lost its shares");
        assert!(v.iter().all(|v| v[0] == 0.0 && ((v[1].floor() - 2.0) / 254.0 - 0.6).abs() < 0.002 && (v[1].fract() / 0.999 - 0.2).abs() < 1e-4), "{v:?}");
        // Short data is filled up with a place in the open, and what never had shares gets none.
        let v = sent(&three(&[[0.3, 0.2]], &[0.6]), true).unwrap();
        assert_eq!((v.len(), v[1], v[2]), (3, [0.0, 1.0], [0.0, 1.0]));
        assert_eq!(sent(&three(&[], &[0.6; 3]), true).unwrap().len(), 3);
        assert!(sent(&three(&[[0.3, 0.2]; 3], &[]), false).is_none() && sent(&three(&[], &[]), true).is_none());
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
