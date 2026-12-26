//! Rock material that settles a rock into its place: the game's own ground climbs its foot and lies on its flat tops,
//! and a small repeating texture keeps big rocks sharp up close. All of it goes into colour, roughness and normal before
//! any lighting, so it holds in every light.
use crate::{RockHandles, to_image, to_material, to_mesh};
use artifactgen::rock::{Detail, RockAsset, RockFamily};
use bevy::asset::{embedded_asset, embedded_path};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct StoneUniform {
    ground: Vec4,
    tint: Vec4,
    /// Foot, top, metres per ground texture (0: none), up-facing limit.
    amount: Vec4,
    /// UV scale and strength of the detail texture.
    detail: Vec4,
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Stone {
    #[uniform(100)]
    pub values: StoneUniform,
    #[texture(101)]
    pub mask: Option<Handle<Image>>,
    #[texture(103)]
    pub detail_color: Option<Handle<Image>>,
    #[texture(105)]
    pub detail_normal: Option<Handle<Image>>,
    #[texture(106)]
    pub ground: Option<Handle<Image>>,
}
pub type StoneMaterial = ExtendedMaterial<StandardMaterial, Stone>;
impl MaterialExtension for Stone {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Path(bevy::asset::AssetPath::from_path_buf(embedded_path!("stone.wesl")).with_source("embedded"))
    }
}
/// What the rock stands in. Bake the rock with `.bare()`, so its own soil does not show as well.
#[derive(Clone, Debug)]
pub struct Place {
    /// Colour of the ground: soil, sand, snow or moss. It multiplies `texture`.
    pub ground: Color,
    pub roughness: f32,
    /// The game's own repeating ground texture (sRGB, wrap mode repeat), and the metres it covers.
    pub texture: Option<(Handle<Image>, f32)>,
    /// How high the ground climbs, 0 to 1. Hollows fill first.
    pub foot: f32,
    /// How much of the ground lies on flat tops, 0 to 1.
    pub top: f32,
    /// Pulls the rock's colour toward the stone around it. Alpha is the strength.
    pub tint: Color,
}
impl Default for Place {
    fn default() -> Self {
        Place { ground: Color::srgb_u8(0x57, 0x45, 0x2f), roughness: 0.95, texture: None, foot: 0.35, top: 0.15, tint: Color::NONE }
    }
}
/// A detail texture on the GPU. One per kind of stone serves every rock of that kind.
#[derive(Clone)]
pub struct DetailHandles {
    color: Handle<Image>,
    normal: Handle<Image>,
    metres: f32,
}
pub fn upload_detail(d: &Detail, images: &mut Assets<Image>) -> DetailHandles {
    DetailHandles { color: images.add(to_image(&d.tex.albedo, true)), normal: images.add(to_image(&d.tex.normal, true)), metres: d.metres }
}
fn stone(place: &Place, mask: Handle<Image>, detail: Option<&DetailHandles>, uv_metres: f32, texel_mm: f32) -> Stone {
    let (g, t) = (place.ground.to_linear(), place.tint.to_linear());
    Stone {
        values: StoneUniform {
            ground: Vec4::new(g.red, g.green, g.blue, place.roughness),
            tint: t.to_vec4(),
            amount: Vec4::new(place.foot, place.top, place.texture.as_ref().map_or(0.0, |t| t.1), 0.0),
            detail: detail.map_or(Vec4::ZERO, |d| Vec4::new(uv_metres / d.metres, Detail::strength(texel_mm), 0.0, 0.0)),
        },
        mask: Some(mask),
        detail_color: detail.map(|d| d.color.clone()),
        detail_normal: detail.map(|d| d.normal.clone()),
        ground: place.texture.as_ref().map(|t| t.0.clone()),
    }
}
/// Like `upload_rock`, and settles the rock into its place.
pub fn upload_stone(r: &RockAsset, place: &Place, detail: Option<&DetailHandles>, meshes: &mut Assets<Mesh>, mats: &mut Assets<StoneMaterial>, images: &mut Assets<Image>) -> RockHandles<StoneMaterial> {
    let lods = r
        .lods
        .iter()
        .map(|l| {
            let mask = images.add(to_image(&l.mask, false));
            // Repeating, because the ground and the grain borrow this sampler.
            let base = to_material(&l.tex, images, true);
            (meshes.add(to_mesh(&l.mesh, false)), mats.add(StoneMaterial { base, extension: stone(place, mask, detail, l.uv_metres, r.lods[0].texel_mm) }))
        })
        .collect();
    RockHandles { lods, size: r.params.size }
}
/// One entry per stone of the family. All of them share one set of textures on the GPU.
pub fn upload_family(f: &RockFamily, place: &Place, detail: Option<&DetailHandles>, meshes: &mut Assets<Mesh>, mats: &mut Assets<StoneMaterial>, images: &mut Assets<Image>) -> Vec<RockHandles<StoneMaterial>> {
    let mask = images.add(to_image(&f.mask, false));
    let base = to_material(&f.tex, images, true);
    f.stones
        .iter()
        .map(|s| {
            let lods = s.lods.iter().zip(&s.uv_metres).map(|(m, uv)| (meshes.add(to_mesh(m, false)), mats.add(StoneMaterial { base: base.clone(), extension: stone(place, mask.clone(), detail, *uv, s.texel_mm) }))).collect();
            RockHandles { lods, size: s.params.size }
        })
        .collect()
}
pub struct StonePlugin;
impl Plugin for StonePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "stone.wesl");
        app.add_plugins(MaterialPlugin::<StoneMaterial>::default());
    }
}
