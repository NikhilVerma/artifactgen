//! Rock material that settles a rock into its place: the game's own ground climbs its foot and lies on its flat tops,
//! and a small repeating texture keeps big rocks sharp up close. All of it goes into colour, roughness and normal before
//! any lighting, so it holds in every light.
use crate::{RockHandles, to_image, to_material, to_mesh};
use artifactgen::rock::{Detail, RockAsset, RockFamily};
use bevy::asset::{embedded_asset, embedded_path};
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType, TextureViewDescriptor, TextureViewDimension};
use bevy::shader::ShaderRef;

#[derive(Clone, Copy, ShaderType, Debug, Default)]
pub struct StoneUniform {
    ground: Vec4,
    tint: Vec4,
    /// Foot, top, metres per ground texture (0: none), up-facing limit.
    amount: Vec4,
    /// UV scale and strength of the detail texture. Third: 0 to use the rock's UVs, or how many metres off it is gone when it is laid by
    /// place, and then the scale is in repeats per metre.
    detail: Vec4,
}
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug, Default)]
pub struct Stone {
    #[uniform(100)]
    pub values: StoneUniform,
    /// Two layers: colour, then normal.
    #[texture(101, dimension = "2d_array")]
    pub detail: Option<Handle<Image>>,
}
/// WebGPU promises only 16 textures and Bevy uses most. So the mask sits in `StandardMaterial::depth_map`, with 0 parallax layers, and
/// the ground in `emissive_texture`, below a black `emissive`.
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
    both: Handle<Image>,
    metres: f32,
}
pub fn upload_detail(d: &Detail, images: &mut Assets<Image>) -> DetailHandles {
    // One texture with two layers takes one slot. Its colour is decoded in the shader, because the normal must stay as it is.
    let flat = |t: &artifactgen::Tex| { let mut t = t.clone(); t.unpack(); t.srgb = false; to_image(&t, true) };
    let (mut both, normal) = (flat(&d.tex.albedo), flat(&d.tex.normal));
    assert_eq!(both.texture_descriptor.format, normal.texture_descriptor.format, "upload the detail as it was made, not compressed");
    if let (Some(a), Some(b)) = (&mut both.data, normal.data) { a.extend(b) }
    both.texture_descriptor.size.depth_or_array_layers = 2;
    both.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    DetailHandles { both: images.add(both), metres: d.metres }
}
fn stone(base: StandardMaterial, place: &Place, mask: Handle<Image>, detail: Option<&DetailHandles>, uv_metres: f32, texel_mm: f32) -> StoneMaterial {
    let (g, t) = (place.ground.to_linear(), place.tint.to_linear());
    let extension = Stone {
        values: StoneUniform {
            ground: Vec4::new(g.red, g.green, g.blue, place.roughness),
            tint: t.to_vec4(),
            amount: Vec4::new(place.foot, place.top, place.texture.as_ref().map_or(0.0, |t| t.1), 0.0),
            detail: detail.map_or(Vec4::ZERO, |d| Vec4::new(uv_metres / d.metres, Detail::strength(texel_mm), 0.0, 0.0)),
        },
        detail: detail.map(|d| d.both.clone()),
    };
    let base = StandardMaterial { depth_map: Some(mask), max_parallax_layer_count: 0.0, emissive: LinearRgba::BLACK, emissive_texture: place.texture.as_ref().map(|t| t.0.clone()), ..base };
    StoneMaterial { base, extension }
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
            (meshes.add(to_mesh(&l.mesh, false)), mats.add(stone(base, place, mask, detail, l.uv_metres, r.lods[0].texel_mm)))
        })
        .collect();
    RockHandles { lods, size: r.params.size }
}
/// A cliff sheet or another large picture that stands still, with the grain of its stone for when the player stands close. The grain is
/// laid from three sides by its place in the world, so it does not stretch where the sheet does, and it fades out until `far` metres, 5
/// for most. `tex` covers the mesh once, with UVs from 0 to 1. The alpha of `mask` keeps it off moss, as in `Sheet::mask`. `texel_mm`: how much one pixel of `tex` covers.
#[allow(clippy::too_many_arguments)]
pub fn upload_grained(tex: &artifactgen::PbrTextures, mask: &artifactgen::Tex, detail: &DetailHandles, texel_mm: f32, far: f32, mats: &mut Assets<StoneMaterial>, images: &mut Assets<Image>) -> Handle<StoneMaterial> {
    // The picture ends at its rim. The grain repeats, with the sampler of a ground that is only one white pixel.
    let mask = images.add(to_image(mask, false));
    let white = images.add(to_image(&artifactgen::Tex::new(1, 1, artifactgen::TexKind::Color, vec![255; 4]), true));
    let bare = Place { foot: 0.0, top: 0.0, texture: Some((white, 1.0)), ..default() };
    let mut m = stone(to_material(tex, images, false), &bare, mask, Some(detail), 1.0, texel_mm);
    m.extension.values.detail.z = far;
    mats.add(m)
}
/// One entry per stone of the family. All of them share one set of textures on the GPU.
pub fn upload_family(f: &RockFamily, place: &Place, detail: Option<&DetailHandles>, meshes: &mut Assets<Mesh>, mats: &mut Assets<StoneMaterial>, images: &mut Assets<Image>) -> Vec<RockHandles<StoneMaterial>> {
    let mask = images.add(to_image(&f.mask, false));
    let base = to_material(&f.tex, images, true);
    f.stones
        .iter()
        .map(|s| {
            let lods = s.lods.iter().zip(&s.uv_metres).map(|(m, uv)| (meshes.add(to_mesh(m, false)), mats.add(stone(base.clone(), place, mask.clone(), detail, *uv, s.texel_mm)))).collect();
            RockHandles { lods, size: s.params.size }
        })
        .collect()
}
/// Ray-traced path for loose stones: the finest level of each, with one plain material, without the grain and the soil of `StoneMaterial`.
pub fn upload_family_rt(f: &RockFamily, meshes: &mut Assets<Mesh>, mats: &mut Assets<StandardMaterial>, images: &mut Assets<Image>) -> Vec<RockHandles> {
    let m = to_material(&f.tex, images, true);
    let m = mats.add(m);
    f.stones.iter().map(|s| RockHandles { lods: s.lods.iter().take(1).map(|l| (meshes.add(to_mesh(l, false)), m.clone())).collect(), size: s.params.size }).collect()
}
pub struct StonePlugin;
impl Plugin for StonePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "stone.wesl");
        app.add_plugins(MaterialPlugin::<StoneMaterial>::default());
    }
}
