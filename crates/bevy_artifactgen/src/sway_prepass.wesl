import bevy_pbr::{
    prepass::{bindings as prepass_bindings, io::{Vertex, decompress_vertex}},
    render::{mesh_functions, view_transformations::position_world_to_clip},
};
import bevy_artifactgen::wind::bend;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::mesh_bindings::mesh;
@if(CUT_AND_FADE)
import bevy_pbr::{prepass::io::VertexOutput, render::pbr_prepass_functions::prepass_sample_color_and_alpha_discard};

// Bevy's `VertexOutput`, with a position that comes out the same to the last bit in both passes.
struct Placed {
    @invariant @builtin(position) position: vec4<f32>,
    @if(VERTEX_UVS_A)
    @location(0) uv: vec2<f32>,
    @if(VERTEX_UVS_B)
    @location(1) uv_b: vec2<f32>,
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    @location(2) world_normal: vec3<f32>,
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS && VERTEX_TANGENTS)
    @location(3) world_tangent: vec4<f32>,
    @location(4) world_position: vec4<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(6) unclipped_depth: f32,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(7) @interpolate(flat) instance_index: u32,
    @if(VERTEX_COLORS)
    @location(8) color: vec4<f32>,
    @if(VISIBILITY_RANGE_DITHER)
    @location(9) @interpolate(flat) visibility_range_dither: i32,
}

@if(VISIBILITY_RANGE_DITHER)
// How far this plant fades. Bevy takes one without distances for gone.
fn fading(instance_index: u32, at: vec4<f32>) -> i32 {
    if (mesh[instance_index].flags & 0xffffu) == 0xffffu { return 0; }
    return mesh_functions::get_visibility_range_dither_level(instance_index, at);
}

@vertex
fn vertex(v: Vertex) -> Placed {
    var out: Placed;
    let vertex = decompress_vertex(v, v.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let rest = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(vertex.position, 1.0));
    out.world_position = rest;
@if(VERTEX_UVS_B)
    out.world_position = vec4<f32>(bend(rest.xyz, vertex.uv_b.x, 0.0), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
@if(VERTEX_UVS_A)
    out.uv = vertex.uv;
@if(VERTEX_UVS_B)
    out.uv_b = vertex.uv_b;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS) {
@if(VERTEX_NORMALS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(vertex.normal, v.instance_index);
@if(VERTEX_TANGENTS)
    out.world_tangent = mesh_functions::mesh_tangent_local_to_world(world_from_local, vertex.tangent, v.instance_index);
}
@if(MOTION_VECTOR_PREPASS) {
    out.previous_world_position = mesh_functions::mesh_position_local_to_world(mesh_functions::get_previous_world_from_local(v.instance_index), vec4<f32>(vertex.position, 1.0));
@if(VERTEX_UVS_B)
    out.previous_world_position = vec4<f32>(bend(out.previous_world_position.xyz, vertex.uv_b.x, 1.0), 1.0);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = fading(v.instance_index, world_from_local[3]);
    return out;
}

@if(VISIBILITY_RANGE_DITHER)
@fragment
fn fade(in: Placed) {
    visibility_range_dither(in.position, in.visibility_range_dither);
}
@if(CUT_AND_FADE)
// Leaves in the sun's pass. Bevy's own fragment stage there does not fade.
@fragment
fn cut_and_fade(in: VertexOutput) {
    visibility_range_dither(in.position, in.visibility_range_dither);
    prepass_sample_color_and_alpha_discard(in);
}
