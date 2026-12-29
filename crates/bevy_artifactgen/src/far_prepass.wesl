// Far trees in the depth prepass, and as shadows for every tree that is not close by.
import bevy_pbr::{
    prepass::io::{Vertex, decompress_vertex},
    render::{mesh_functions, view_transformations::position_world_to_clip},
};
import bevy_artifactgen::turn::{turn, give_at, find, is_leaf, normal_at, surface_at, shape};
import bevy_artifactgen::wind::{bend, one_caster};

@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::render::pbr_prepass_functions::calculate_motion_vector;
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
    @if(MOTION_VECTOR_PREPASS)
    @location(5) previous_world_position: vec4<f32>,
}
@if(NORMAL_PREPASS || MOTION_VECTOR_PREPASS || SUN_SHADOW)
struct Drawn {
    @if(NORMAL_PREPASS)
    @location(0) normal: vec4<f32>,
    @if(MOTION_VECTOR_PREPASS)
    @location(1) motion_vector: vec2<f32>,
    @if(SUN_SHADOW)
    @builtin(frag_depth) depth: f32,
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
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.position.z = min(out.position.z, 1.0);
    out.card = c.flat_at;
    out.eye = vec4<f32>(c.eye, 0.0);
    out.instance_index = v.instance_index;
@if(MOTION_VECTOR_PREPASS)
    // The card turns with the camera, the tree does not. So only wind and moving the tree itself count as motion.
    out.previous_world_position = vec4<f32>(bend(mesh_functions::mesh_position_local_to_world(mesh_functions::get_previous_world_from_local(v.instance_index), vec4<f32>(c.at + vec3<f32>(0.0, shape.x, 0.0), 1.0)).xyz, give_at(c.at.y), 1.0), 1.0);
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, world_from_local[3]);
@if(VISIBILITY_RANGE_DITHER && SUN_SHADOW)
    out.visibility_range_dither = one_caster(out.visibility_range_dither);
    return out;
}

@if(NORMAL_PREPASS || MOTION_VECTOR_PREPASS || SUN_SHADOW)
@fragment
fn fragment(in: Out) -> Drawn {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    let spot = find(in.card, in.eye.xyz, in.position.xy);
    if !is_leaf(spot) { discard; }
    let m = mesh_functions::get_world_from_local(in.instance_index);
    let turned = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
    var out: Drawn;
@if(NORMAL_PREPASS)
    out.normal = vec4<f32>(normalize(turned * normal_at(spot)) * 0.5 + 0.5, 1.0);
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
@if(SUN_SHADOW)
    // The shadow starts at the leaf, not at the card.
    out.depth = clamp(position_world_to_clip(in.world_position.xyz + turned * (in.eye.xyz * surface_at(spot).z)).z, 0.0, 1.0);
    return out;
}
@else
@fragment
fn fragment(in: Out) {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    if !is_leaf(find(in.card, in.eye.xyz, in.position.xy)) { discard; }
}
