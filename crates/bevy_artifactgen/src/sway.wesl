// Ground cover: wind in the vertex stage, and light lost inside the canopy in the fragment stage.
// The occlusion touches ambient light only. Sun, lamps and shadows go through Bevy's own lighting untouched.
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    view_transformations::position_world_to_clip,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};
import bevy_artifactgen::wind::bend;

@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map::environment_map_light;
@if(ENVIRONMENT_MAP) import bevy_pbr::render::{
    clustered_forward as clustering,
    mesh_view_bindings::view,
    pbr_lighting::{LightingInput, LAYER_BASE},
    pbr_types::PbrInput,
    view_transformations::position_world_to_view,
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

@vertex
fn vertex(v: Vertex) -> VertexOutput {
    var out: VertexOutput;
    let vertex = decompress_vertex(v, v.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, v.instance_index);
    out.world_position = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
@if(VERTEX_UVS_B)
    out.world_position = vec4<f32>(bend(out.world_position.xyz, vertex.uv_b.x, 0.0), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, v.instance_index);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, world_from_local[3]);
    return out;
}

// Bevy adds sky light that passes through a leaf with no occlusion at all, so leaves deep in the canopy glow.
// This works out that same light, so the part the canopy blocks can be taken away again.
@if(ENVIRONMENT_MAP)
fn sky_through_leaf(pbr: PbrInput) -> vec3<f32> {
    let z = position_world_to_view(pbr.world_position.xyz).z;
    var ranges = clustering::unpack_clusterable_object_index_ranges(
        clustering::view_fragment_cluster_index(pbr.frag_coord.xy, z, pbr.is_orthographic));
    var i: LightingInput;
    i.diffuse_color = vec3(1.0);
    i.P = pbr.world_position.xyz;
    i.V = pbr.V;
    i.layers[LAYER_BASE].NdotV = 1.0;
    i.layers[LAYER_BASE].N = -pbr.N;
    i.layers[LAYER_BASE].R = -pbr.N;
    i.layers[LAYER_BASE].perceptual_roughness = 1.0;
    i.layers[LAYER_BASE].roughness = 1.0;
    i.F0_dielectric = vec3(1.0);
    i.F_ab = vec2(0.1);
    return environment_map_light(&i, &ranges, false).diffuse * pbr.material.base_color.rgb
        * pbr.material.diffuse_transmission * view.exposure;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    // Any discard here would make the GPU give up its early depth test, so there is none after a prepass.
@if(VISIBILITY_RANGE_DITHER && !ALREADY_CUT)
    visibility_range_dither(in.position, in.visibility_range_dither);
    var pbr = pbr_input_from_standard_material(in, is_front);
    // Leaf cards are cut out of their texture.
@if(MAY_DISCARD)
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
@if(ALREADY_CUT)
    pbr.material.base_color.a = 1.0;
@if(VERTEX_UVS_B) {
    pbr.diffuse_occlusion *= in.uv_b.y;
    pbr.specular_occlusion *= in.uv_b.y;
}
    var out: FragmentOutput;
    var color = apply_pbr_lighting(pbr);
@if(ENVIRONMENT_MAP)
    color = vec4(max(color.rgb - sky_through_leaf(pbr) * (1.0 - pbr.diffuse_occlusion), vec3(0.0)), color.a);
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
