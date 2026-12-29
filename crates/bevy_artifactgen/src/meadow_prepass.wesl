import bevy_pbr::{
    prepass::bindings as prepass_bindings,
    render::{mesh_functions, view_transformations::position_world_to_clip},
};
import bevy_artifactgen::blades::{Packed, opened, stand};

// Bevy's `VertexOutput`, with a position that comes out the same to the last bit in both passes.
struct Placed {
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) uv_b: vec2<f32>,
    @if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    @location(2) world_normal: vec3<f32>,
    @location(4) world_position: vec4<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
    @if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    @location(6) unclipped_depth: f32,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(7) @interpolate(flat) instance_index: u32,
}
@vertex
fn vertex(packed: Packed) -> Placed {
    let v = opened(packed);
    var out: Placed;
    out.world_position = vec4<f32>(stand(v, mesh_functions::get_world_from_local(v.instance_index), 0.0), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION) {
    out.unclipped_depth = out.position.z;
    out.position.z = min(out.position.z, 1.0);
}
    out.uv = v.uv;
    out.uv_b = v.aux;
@if(NORMAL_PREPASS_OR_DEFERRED_PREPASS)
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
@if(MOTION_VECTOR_PREPASS)
    out.previous_world_position = vec4<f32>(stand(v, mesh_functions::get_previous_world_from_local(v.instance_index), 1.0), 1.0);
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
