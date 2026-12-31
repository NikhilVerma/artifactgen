// Far trees in the depth prepass, and as shadows for every tree that is not close by.
import bevy_pbr::{
    prepass::io::{Vertex, decompress_vertex},
    render::{mesh_functions, view_transformations::position_world_to_clip},
};
@if(SUN_SHADOW)
import bevy_artifactgen::crown::VIEWS;
import bevy_artifactgen::turn::{turn, give_at, find, is_leaf, normal_at, surface_at, shape};
import bevy_artifactgen::wind::{tree_at, wind};

@if(MOTION_VECTOR_PREPASS)
import bevy_pbr::render::pbr_prepass_functions::calculate_motion_vector;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;
@if(VISIBILITY_RANGE_DITHER)
import bevy_artifactgen::range::fading;
@if(VISIBILITY_RANGE_DITHER && SUN_SHADOW)
import bevy_artifactgen::range::{far_end, has_range};
@if(VISIBILITY_RANGE_DITHER && SUN_SHADOW)
import bevy_pbr::render::mesh_view_bindings::view;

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

@if(SUN_SHADOW)
// The picture mixes the depths of neighbours into a smooth skin, and that would light whole patches of a crown and darken others. In
// truth the first leaf that a sunbeam meets lies now here, now deeper: mostly near the sunny side, seldom far in. The mean stays 0, or the
// whole crown would turn brighter or darker. One number for each place of the size of a leaf, fixed to the picture, so nothing crawls.
fn scattered(uv: vec2<f32>) -> f32 {
    let leaf = 0.12 / (2.0 * shape.y) / VIEWS;
    let c = vec2<u32>(uv / leaf);
    var h = (c.x * 1597334677u) ^ (c.y * 3812015801u);
    h = (h ^ (h >> 15u)) * 2246822519u;
    h = h ^ (h >> 13u);
    // The cut at 0.02 lifts the mean of the logarithm from -1 to -0.98.
    return 0.98 + log(max(f32(h & 0xffffu) / 65536.0, 0.02));
}

@if(SUN_SHADOW)
// How far behind its skin wood casts, by half the width of the tree: 0.2 m for an oak of 11 m.
const BEHIND = 0.03;

@if(VISIBILITY_RANGE_DITHER && SUN_SHADOW)
// How much the depth is scattered and moved: in full as far as real leaves show, and less and less over the 16 m behind that, for an oak of
// 11 m. Any sooner, and the last real leaves stand in too much sun. On the far picture its own smooth depth crosses the scattered one again and
// again, and each crossing draws a line. One sees those only in an enlargement. `spawn_thing` hides the distance from which it shows in the far end of
// the caster's range.
fn scatter_at(instance_index: u32, at: vec3<f32>) -> f32 {
    if !has_range(instance_index) { return 0.0; }
    let end = far_end(instance_index);
    let shows = end.y - end.x;
    return 1.0 - smoothstep(shows, 1.364 * shows, length(view.lod_view_world_position.xyz - at));
}

@vertex
fn vertex(v: Vertex) -> Out {
    var out: Out;
    let vertex = decompress_vertex(v, v.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let c = turn(vertex.uv, world_from_local);
    let rest = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(c.at + vec3<f32>(0.0, shape.x, 0.0), 1.0));
    out.world_position = vec4<f32>(tree_at(rest.xyz, give_at(c.at.y), 0.0, shape.z, world_from_local), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
@if(UNCLIPPED_DEPTH_ORTHO_EMULATION)
    out.position.z = min(out.position.z, 1.0);
    out.card = c.flat_at;
    out.eye = vec4<f32>(c.eye, 0.0);
@if(VISIBILITY_RANGE_DITHER && SUN_SHADOW)
    out.eye.w = scatter_at(v.instance_index, world_from_local[3].xyz);
    out.instance_index = v.instance_index;
@if(MOTION_VECTOR_PREPASS) {
    // The card turns with the camera, the tree does not. So only wind and moving the tree itself count as motion.
    let before = mesh_functions::get_previous_world_from_local(v.instance_index);
    let was = mesh_functions::mesh_position_local_to_world(before, vec4<f32>(c.at + vec3<f32>(0.0, shape.x, 0.0), 1.0));
    out.previous_world_position = vec4<f32>(tree_at(was.xyz, give_at(c.at.y), 1.0, shape.z, before), 1.0);
}
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = fading(v.instance_index, world_from_local[3]);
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
    out.normal = vec4<f32>(normalize(turned * normal_at(spot).xyz) * 0.5 + 0.5, 1.0);
@if(MOTION_VECTOR_PREPASS)
    out.motion_vector = calculate_motion_vector(in.world_position, in.previous_world_position);
@if(SUN_SHADOW) {
    // The shadow starts at the leaf, not at the card.
    let surface = surface_at(spot);
    let deep = surface.z;
    // One step along the look, in the world: as long as the tree is large.
    let along = turned * in.eye.xyz;
    let y = in.world_position.y + along.y * deep - m[3].y;
    let nearer = select(wind.before.w, -1.0 - wind.before.w, wind.before.w < 0.0);
    // An eighth of half the width: 0.8 m for an oak of 11 m. There the patches of its crown at noon are as strong as under real leaves.
    let loose = (scattered(spot.uv) * 0.125 + nearer) * shape.y * in.eye.w;
    // Wood lets no light through and has a skin of its own. Scattered like leaves, a trunk would shade itself in squares. It casts from a little
    // behind that skin, as the picture nearest to the sun looks at it a few degrees askew. Needles let through a tenth, and they are leaves.
    let aim = mix(-BEHIND * shape.y, loose, smoothstep(0.02, 0.08, surface.w));
    // Neither goes more than half its height down, or a foot would cast from under the ground and lose its shadow there.
    let place = max(aim, -0.5 * max(y, 0.0) / max(along.y, 0.05 * length(along)));
    out.depth = clamp(position_world_to_clip(in.world_position.xyz + along * (deep + place)).z, 0.0, 1.0);
}
    return out;
}
@else
@fragment
fn fragment(in: Out) {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    if !is_leaf(find(in.card, in.eye.xyz, in.position.xy)) { discard; }
}
