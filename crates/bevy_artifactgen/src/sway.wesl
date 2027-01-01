// Ground cover: wind in the vertex stage, and light lost inside the canopy in the fragment stage.
// The occlusion touches ambient light only. Sun, lamps and shadows go through Bevy's own lighting untouched.
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::view,
    pbr_bindings::{base_color_sampler, depth_map_texture, metallic_roughness_texture},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_OCCLUSION_TEXTURE_BIT,
};
import bevy_artifactgen::crown::past_shadow_maps;
import bevy_artifactgen::wind::{tree_at, wind};

import bevy_artifactgen::leaf::{card_normal, leaned, light_crown, light_leaf, rougher, unpushed};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;
@if(VISIBILITY_RANGE_DITHER)
import bevy_artifactgen::range::fading;

// A tree's size as in `turn.wesl`. A width of 0 means it is none, and then an `x` of 1 says that the plant stands in soil. Their depth pictures sit in Bevy's own slot for
// a depth map, because some devices allow only 16 textures and Bevy already uses most.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> shape: vec4<f32>;

// Bevy's `VertexOutput`, with a position that comes out the same to the last bit in both passes.
struct Placed {
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @if(VERTEX_UVS_A)
    @location(2) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_TANGENTS)
    @location(4) world_tangent: vec4<f32>,
    @if(VERTEX_COLORS)
    @location(5) color: vec4<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(7) @interpolate(flat) visibility_range_dither: i32,
}

@vertex
fn vertex(v: Vertex) -> Placed {
    var out: Placed;
    let vertex = decompress_vertex(v, v.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, v.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
@if(VERTEX_UVS_B)
    out.world_position = vec4<f32>(tree_at(out.world_position.xyz, vertex.uv_b.x, 0.0, shape.z, world_from_local), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    // From here on the sky's share below and above. Wind is done. Two shares come packed in one number, see `both_shares`.
    out.uv_b = select(vec2<f32>(vertex.uv_b.y), vec2<f32>((floor(vertex.uv_b.y) - 2.0) / 254.0, fract(vertex.uv_b.y) / 0.999), vertex.uv_b.y >= 2.0);
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, v.instance_index);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = fading(v.instance_index, world_from_local[3]);
    return out;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER && !ALREADY_CUT)
    visibility_range_dither(in.position, in.visibility_range_dither);
    var pbr = pbr_input_from_standard_material(in, is_front);
@if(VERTEX_TANGENTS)
    pbr.N = bevy_artifactgen::twig::twig_normal(pbr, in.world_normal, in.world_tangent.xyz, is_front);
    // Leaf cards are cut out of their texture.
@if(MAY_DISCARD)
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
@if(ALREADY_CUT)
    pbr.material.base_color.a = 1.0;
    var sky = vec2<f32>(1.0);
    // Whole cards: a twig between leaves counts as one of them. Wood and walls let nothing through.
    let leaf = pbr.material.diffuse_transmission > 0.0;
@if(VERTEX_UVS_A) {
    // The packed texture's alpha says how much light each texel lets through. Bevy's own way of reading it costs three more textures.
    // No `if` around it: browsers refuse a texture read that only some pixels do.
    let packed = textureSampleBias(metallic_roughness_texture, base_color_sampler, in.uv, view.mip_bias);
    pbr.material.diffuse_transmission *= packed.a;
    if (pbr.material.flags & STANDARD_MATERIAL_FLAGS_OCCLUSION_TEXTURE_BIT) != 0u { sky = vec2<f32>(packed.r); }
}
    // Where the triangle itself looks, without the bumps of its picture.
    let face = card_normal(in.world_position.xyz, pbr.V);
    var card = face;
@if(LIGHTMAP)
    // There Bevy's own sun through the leaf stays, and it goes by the soft direction.
    card = pbr.N;
    if !leaf { card = pbr.N; }
    var color: vec4<f32>;
    if shape.y > 0.0 {
        var shine = vec4<f32>(leaned(card, normalize(pbr.world_normal), pbr.N, pbr.V), pbr.material.perceptual_roughness);
        pbr.material.perceptual_roughness = rougher(pbr.material.perceptual_roughness, wind.before.z);
@if(LIGHTMAP)
        shine = vec4<f32>(pbr.N, pbr.material.perceptual_roughness);
        if !leaf { shine = vec4<f32>(pbr.N, pbr.material.perceptual_roughness); }
        pbr.world_normal = unpushed(pbr.world_normal, leaf);
@if(VERTEX_UVS_B)
        sky *= in.uv_b;
        // A flat face of the wood can turn away from the sun and shade itself while its smooth light still sees some of it. Then the light would stop along
        // the straight edge of that face. So look for the sun from a little above it, and not at all where the two directions agree: from
        // 10 degrees between them on it is the whole way. All that follows asks there.
        if !leaf {
            let up = normalize(pbr.world_normal);
            let scale = length(mesh_functions::get_world_from_local(in.instance_index)[0].xyz);
            pbr.world_position = vec4<f32>(pbr.world_position.xyz + up * shape.w * scale * min(6.0 * length(cross(face, up)), 1.0), pbr.world_position.w);
        }
        let past = past_shadow_maps(pbr, card, shine, false, depth_map_texture, base_color_sampler, shape, mesh_functions::get_world_from_local(in.instance_index));
        let lit = light_crown(pbr, sky, leaf, card, shine, false);
        color = vec4<f32>(max(lit.rgb + past, vec3<f32>(0.0)), lit.a);
    } else {
        // No tree: the same light as the blades of a meadow, which take over from these plants further off.
@if(VERTEX_UVS_B) {
        pbr.diffuse_occlusion *= in.uv_b.y;
        pbr.specular_occlusion *= in.uv_b.y;
}
        // Only what stands in soil has soil at its foot, see `off_the_soil`. Ivy, hedges and moss on rocks keep Bevy's own push.
        pbr.world_normal = unpushed(pbr.world_normal, leaf && shape.x > 0.0);
        color = light_leaf(pbr);
    }
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
