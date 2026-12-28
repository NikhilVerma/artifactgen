//! Hands artifactgen assets to Bevy as plain meshes and `StandardMaterial`s.
pub mod cover;
pub mod hdri;
pub mod laid;
pub mod stone;
pub mod sky;
pub use cover::*;
pub use laid::*;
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
    if sway && m.aux.len() == m.pos.len() {
        out.insert_attribute(Mesh::ATTRIBUTE_UV_1, m.aux.iter().map(|v| v.to_array()).collect::<Vec<_>>());
    }
    out
}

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
    CoverHandles { variants: c.variants.iter().map(|v| v.each_ref().map(|m| meshes.add(to_mesh(m, true)))).collect(), shadows: c.shadows.iter().map(|m| meshes.add(to_mesh(m, true))).collect(), material: mats.add(CoverMaterial { base, extension: Sway { wind: WindUniform { before: Vec4::new(0.0, c.params.species.give().1, 0.0, 0.0), ..default() }, ..default() } }) }
}
/// Bevy's ray tracers shade a surface from its stored normal only, so a single sheet goes black from behind.
/// This gives the leaf a real second side, each with its own normal.
pub fn two_sided(m: &MeshData) -> MeshData {
    let n = m.pos.len() as u32;
    let mut o = MeshData { aux: vec![], ..m.clone() };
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
/// Every entity that makes up one plant. The two near levels cast no shadow; a light stand-in that only lights see does it
/// for them. `spawn` also hears whether the part casts a shadow; if not, add `NotShadowCaster`. That more than halves the cost of a leafy scene. `CoverPlugin` lets every light see the stand-ins.
pub fn cover_parts<M: Material>(c: &CoverHandles<M>, variant: usize, q: f32, mut spawn: impl FnMut((Mesh3d, MeshMaterial3d<M>, VisibilityRange, RenderLayers), bool)) {
    let i = variant % c.variants.len();
    let r = cover_ranges(q);
    let stand_in = c.shadows.get(i);
    for l in 0..LEVELS {
        spawn((Mesh3d(c.variants[i][l].clone()), MeshMaterial3d(c.material.clone()), r[l].clone(), RenderLayers::default()), l >= 2 || stand_in.is_none());
    }
    if let Some(m) = stand_in {
        spawn((Mesh3d(m.clone()), MeshMaterial3d(c.material.clone()), VisibilityRange { end_margin: r[1].end_margin.clone(), ..r[0].clone() }, RenderLayers::layer(SHADOW_ONLY)), true);
    }
}
/// Spawns one plant with its levels of detail. `quality` stretches the switch distances: 1 suits a close camera.
pub fn spawn_cover<M: Material>(cmd: &mut Commands, c: &CoverHandles<M>, variant: usize, at: Transform, quality: f32) -> Entity {
    let q = at.scale.max_element() * quality;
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
    CoverHandles { variants: c.variants.iter().map(|v| v.each_ref().map(|m| meshes.add(to_mesh(&two_sided(m), false)))).collect(), shadows: vec![], material: mats.add(base) }
}

use artifactgen::{thing::Baked, tree::Turning};
/// Handles for a wall, a tree or anything else from `artifactgen::thing`.
#[derive(Clone)]
pub struct ThingHandles {
    /// Place, then levels: mesh (none shows nothing), material, and how far it shows. The flag says if it is made of leaves.
    parts: Vec<(Vec3, bool, Vec<(Option<Handle<Mesh>>, Handle<CoverMaterial>, f32)>)>,
    /// A tree's far shape, and from where on it stands in for the shadow and for the whole tree.
    far: Option<(Handle<Mesh>, Handle<FarMaterial>, f32, f32)>,
}
fn upload_far(t: &Turning, swings: f32, rougher: f32, meshes: &mut Assets<Mesh>, mats: &mut Assets<FarMaterial>, images: &mut Assets<Image>) -> (Handle<Mesh>, Handle<FarMaterial>) {
    let mut tex = t.tex.clone();
    if !cover::READS_BC.load(std::sync::atomic::Ordering::Relaxed) { for t in [&mut tex.albedo, &mut tex.normal, &mut tex.orm] { t.unpack() } }
    let base = to_material(&tex, images, false);
    filter_less(&base, images);
    let base = StandardMaterial { opaque_render_method: OpaqueRendererMethod::Forward, alpha_mode: AlphaMode::Mask(0.5), diffuse_transmission: 1.0, double_sided: true, cull_mode: None, occlusion_texture: None, perceptual_roughness: rougher, ..base };
    let shape = Vec4::new(t.centre.y, t.wide, t.tall, t.give);
    let mat = mats.add(FarMaterial { base, extension: Turn { wind: WindUniform { before: Vec4::new(0.0, swings, 0.0, 0.0), ..default() }, shape, ..default() } });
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
/// How much rougher leaves must be, because their cards share the soft direction of the crown. Side by side, leaves that point every
/// way look dull together; with one direction they all shine at once, and a crown at the edge of a low sun looks frosted. The spread
/// that the soft direction hides goes into the roughness, as when a normal map is made smaller: the shorter the mean of all directions,
/// the wider they spread (von Mises-Fisher).
fn hidden_spread(leaves: &artifactgen::mesh::MeshData, orm: &artifactgen::mesh::Tex) -> f32 {
    let (mut sum, mut area) = (0.0, 0.0);
    for t in leaves.idx.chunks_exact(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| leaves.pos[i as usize]);
        let face = (b - a).cross(c - a);
        let size = face.length();
        if size < 1e-12 { continue }
        for i in t {
            sum += leaves.nrm[*i as usize].dot(face).abs();
            area += size;
        }
    }
    let mut small = orm.clone();
    small.unpack();
    let own = small.mips.last().map_or(0.55, |m| m[1] as f32 / 255.0).max(0.05);
    let mean = if area > 0.0 { f32::clamp(sum / area, 0.05, 1.0) } else { 1.0 };
    let spread = 2.0 * (1.0 - mean * mean) / (3.0 * mean - mean.powi(3));
    // Bevy squares its roughness twice before spreads add up.
    (1.0 + spread / own.powi(4)).powf(0.25).min(1.0 / own)
}
pub fn upload_thing(b: &Baked, meshes: &mut Assets<Mesh>, mats: &mut Assets<CoverMaterial>, far_mats: &mut Assets<FarMaterial>, images: &mut Assets<Image>) -> ThingHandles {
    let mut made: Vec<((usize, bool, u32), Handle<CoverMaterial>)> = vec![];
    let far = b.turning.as_ref().map(|t| {
        let rougher = b.parts.iter().filter(|p| p.leafy).find_map(|p| p.levels.first()).map_or(1.0, |l| hidden_spread(&l.mesh, &b.tex[l.tex].orm));
        let (mesh, mat) = upload_far(t, b.parts.iter().map(|p| p.swings).fold(0.0, f32::max), rougher, meshes, far_mats, images);
        (mesh, mat, b.parts[0].levels[0].until, t.from)
    });
    let own = far.as_ref().and_then(|f: &(_, Handle<FarMaterial>, _, _)| far_mats.get(&f.1)).map(|m| (m.extension.shape, m.base.metallic_roughness_texture.clone())).unwrap_or_default();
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
                    StandardMaterial { alpha_mode: AlphaMode::Mask(0.5), diffuse_transmission: 1.0, double_sided: true, cull_mode: None, occlusion_texture: None, perceptual_roughness: hidden_spread(&l.mesh, &b.tex[l.tex].orm), ..base }
                } else { base };
                let m = mats.add(CoverMaterial { base, extension: Sway { wind: WindUniform { before: Vec4::new(0.0, p.swings, 0.0, 0.0), ..default() }, shape: own.0, ..default() } });
                made.push((key, m.clone()));
                m
            });
            ((!l.mesh.idx.is_empty()).then(|| meshes.add(to_mesh(&l.mesh, p.swings > 0.0))), mat, l.until)
        }).collect();
        (p.at, p.leafy, levels)
    }).collect();
    ThingHandles { parts, far }
}
/// Spawns a thing with all its levels of detail. `quality` stretches the switch distances.
pub fn spawn_thing(cmd: &mut Commands, h: &ThingHandles, at: Transform, quality: f32) -> Entity {
    let q = at.scale.max_element() * quality;
    let edge = |d: f32| if d == 0.0 { 0.0..0.0 } else { d * 0.93..d };
    cmd.spawn((at, Visibility::default()))
        .with_children(|c| {
            for (place, _, levels) in &h.parts {
                let mut from = 0.0;
                for (i, (mesh, mat, until)) in levels.iter().enumerate() {
                    let to = h.far.as_ref().map_or(*until, |f| until.min(f.3)) * q;
                    if let Some(m) = mesh && to > from {
                        let mut e = c.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), Transform::from_translation(*place)));
                        if levels.len() > 1 { e.insert(VisibilityRange { start_margin: edge(from), end_margin: if i + 1 == levels.len() && h.far.is_none() { to..to + 1.0 } else { edge(to) }, use_aabb: false }); }
                        if i > 0 && h.far.is_some() { e.insert(NotShadowCaster); }
                    }
                    from = to;
                }
            }
            if let Some((mesh, mat, shadow, from)) = &h.far {
                let part = |from: f32, layer| (Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), VisibilityRange { start_margin: edge(from * q), end_margin: 1e5..1e5 + 1.0, use_aabb: false }, layer);
                c.spawn((part(*from, RenderLayers::default()), NotShadowCaster));
                // Behind the first level this one card casts the shadow. Many cut-out leaves, each drawn into every shadow map, cost more than all the rest.
                c.spawn(part(*shadow, RenderLayers::layer(SHADOW_ONLY)));
            }
        })
        .id()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::artifactgen::{glam::Vec3, mesh::TexKind};

    #[test]
    fn leaves_that_share_a_direction_get_rougher() {
        let orm = Tex::new(4, 4, TexKind::Linear, [255, 140, 0, 255].repeat(16));
        let card = |lean: f32| MeshData { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y], nrm: vec![Vec3::new(lean.sin(), 0.0, lean.cos()); 3], idx: vec![0, 1, 2], ..Default::default() };
        assert!((hidden_spread(&card(0.0), &orm) - 1.0).abs() < 1e-3, "a leaf with its own direction keeps its gloss");
        let (some, more) = (hidden_spread(&card(0.3), &orm), hidden_spread(&card(0.6), &orm));
        assert!(1.1 < some && some < more, "{some} {more}");
        assert!(hidden_spread(&card(1.5), &orm) * 140.0 / 255.0 < 1.001, "nothing is rougher than 1");
        // The same direction seen from the back.
        assert!((hidden_spread(&card(0.3 + std::f32::consts::PI), &orm) - some).abs() < 1e-3);
    }
}
