// Far trees in the main pass. Bevy lights them like near leaves: the pictures hold no light.
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    pbr_bindings::{material, base_color_sampler, metallic_roughness_texture},
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    view_transformations::position_world_to_clip,
};
import bevy_artifactgen::turn::{turn, give_at, find, is_leaf, color_at, normal_at, surface_at, shape};
import bevy_artifactgen::crown::own_shade;
import bevy_artifactgen::wind::bend;

@if(ENVIRONMENT_MAP)
import bevy_artifactgen::leaf::sky_through_leaf;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct Out {
    // Both passes must land on the very same depth.
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) card: vec2<f32>,
    @location(2) @interpolate(flat) eye: vec4<f32>,
    @location(3) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(4) @interpolate(flat) visibility_range_dither: i32,
}

@vertex
fn vertex(v: Vertex) -> Out {
    var out: Out;
    let vertex = decompress_vertex(v, v.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let c = turn(vertex.uv, world_from_local);
    let rest = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(c.at + vec3<f32>(0.0, shape.x, 0.0), 1.0));
    out.world_position = vec4<f32>(bend(rest.xyz, give_at(c.at.y), 0.0), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.card = c.flat_at;
    out.eye = vec4<f32>(c.eye, 0.0);
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, world_from_local[3]);
    return out;
}

@fragment
fn fragment(in: Out) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER && !ALREADY_CUT)
    visibility_range_dither(in.position, in.visibility_range_dither);
    let spot = find(in.card, in.eye.xyz, in.position.xy);
@if(MAY_DISCARD)
    if !is_leaf(spot) { discard; }
    let surface = surface_at(spot);
    let m = mesh_functions::get_world_from_local(in.instance_index);
    let turned = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
    var v: VertexOutput;
    v.position = in.position;
    // Where the leaf really is, so shadows fall on the crown and not on a flat card.
    v.world_position = in.world_position + vec4<f32>(turned * (in.eye.xyz * surface.z), 0.0);
    v.world_normal = normalize(turned * normal_at(spot));
    v.instance_index = in.instance_index;
    var pbr = pbr_input_from_vertex_output(v, true, false);
    pbr.N = v.world_normal;
    pbr.material.flags = material.flags;
    pbr.material.base_color = vec4<f32>(material.base_color.rgb * color_at(spot), 1.0);
    pbr.material.reflectance = material.reflectance;
    pbr.material.metallic = 0.0;
    pbr.material.perceptual_roughness = surface.y;
    pbr.material.diffuse_transmission = surface.w;
    pbr.diffuse_occlusion = vec3<f32>(surface.x);
    pbr.specular_occlusion = surface.x;
    pbr.directional_shadow_factor = own_shade(metallic_roughness_texture, base_color_sampler, shape, m, v.world_position.xyz);
    var out: FragmentOutput;
    var color = apply_pbr_lighting(pbr);
@if(ENVIRONMENT_MAP)
    color = vec4(max(color.rgb - sky_through_leaf(pbr) * (1.0 - pbr.diffuse_occlusion), vec3(0.0)), color.a);
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
