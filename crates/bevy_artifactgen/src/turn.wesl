// A far tree: one card that turns to whoever looks, with a picture for each of 64 directions. `artifactgen::tree::Turning` describes them.
import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_bindings::{base_color_texture, base_color_sampler, normal_map_texture, metallic_roughness_texture},
};

import bevy_artifactgen::crown::{VIEWS, RIM, right_of, grid_of, eye_of, half_height, half_depth};

// Height of the middle, half the width, half the height, and how far the top moves in full wind. All in metres, before scaling.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> shape: vec4<f32>;

// How much of the way from one picture to the next they share.
const BLEND = 0.25;

struct Card {
    // In the tree's own space, without its middle.
    at: vec3<f32>,
    // Metres to the right and up on the card.
    flat_at: vec2<f32>,
    // Towards the one who looks.
    eye: vec3<f32>,
}
// The sun sees with parallel rays, a camera or a lamp from one spot.
fn eye_in_world(middle: vec3<f32>) -> vec3<f32> {
    if view.clip_from_view[3].w == 1.0 { return normalize(view.world_from_view[2].xyz); }
    let to = view.world_position - middle;
    return to / max(length(to), 1e-4);
}
fn turn(corner: vec2<f32>, world_from_local: mat4x4<f32>) -> Card {
    let to = eye_in_world((world_from_local * vec4<f32>(0.0, shape.x, 0.0, 1.0)).xyz);
    var eye = vec3<f32>(dot(world_from_local[0].xyz, to), dot(world_from_local[1].xyz, to), dot(world_from_local[2].xyz, to));
    // The small lift keeps the length above zero.
    eye = normalize(eye / max(length(eye), 1e-6) + vec3<f32>(0.0, 1e-4, 0.0));
    let right = right_of(eye);
    var c: Card;
    c.eye = eye;
    c.flat_at = (corner * 2.0 - 1.0) * vec2<f32>(shape.y, half_height(shape, eye));
    c.at = right * c.flat_at.x + cross(eye, right) * c.flat_at.y;
    return c;
}
// How far this height moves in full wind.
fn give_at(y: f32) -> f32 {
    return shape.w * clamp((y + shape.z) / (2.0 * shape.z), 0.0, 1.0);
}

// A number for each pixel. Temporal antialiasing and its kin set a mip bias. They mix the last few frames, so there the pattern moves
// and melts into a soft blend. The prepass and the main pass see the same view, so both get the same number.
fn grain(pixel: vec2<f32>) -> f32 {
    let p = floor(pixel) + select(0.0, 5.588238 * f32(view.frame_count % 64u), view.mip_bias < 0.0);
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}
// The nearest picture. Near a border the pixels change over one by one, so nothing jumps as the tree turns.
fn pick(eye: vec3<f32>, pixel: vec2<f32>) -> vec2<f32> {
    let g = grid_of(eye);
    let t = grain(pixel) - 0.5;
    let u = fract(t * 7.31 + 0.5) - 0.5;
    return clamp(floor(g + 0.5 + vec2<f32>(t, u) * BLEND), vec2<f32>(0.0), vec2<f32>(VIEWS - 1.0));
}
// Where a look at the card meets the crown, in one of the pictures.
struct Spot {
    uv: vec2<f32>,
    level: f32,
    inside: bool,
    // The picture's right, up and towards its eye.
    r: vec3<f32>,
    u: vec3<f32>,
    e: vec3<f32>,
    // -1 when the picture is seen from behind.
    face: f32,
    deep: f32,
    slant: f32,
    // How far the card itself lies in front of the middle, along `e`.
    off: f32,
}
fn find(at: vec2<f32>, eye: vec3<f32>, pixel: vec2<f32>) -> Spot {
    var s: Spot;
    let texels = f32(textureDimensions(base_color_texture).x) / VIEWS;
    // The card faces the one who looks, so it shrinks alike both ways and needs no slanted filter.
    let step = max(length(dpdx(at)), length(dpdy(at))) / (2.0 * shape.y);
    // Below eight texels a view would run into its neighbours.
    s.level = clamp(log2(step * texels) + view.mip_bias, 0.0, log2(texels / 8.0));
    // Nobody drew the tree from below. A little below, as from the ground to a crown, its side will do. From far below, the outline
    // is the one from the opposite side above, mirrored, so that picture serves, turned inside out. It shows no trunk.
    let below = eye.y < -0.35 - 0.1 * grain(pixel + 17.0);
    let side = normalize(vec3<f32>(eye.x, max(eye.y, 0.0) + 1e-4, eye.z));
    let cell = pick(select(side, -eye, below), pixel);
    s.e = eye_of(cell);
    s.r = right_of(s.e);
    s.u = cross(s.e, s.r);
    // From here on `e` points to the one who looks, right and up stay with the picture.
    s.e = select(s.e, -s.e, below);
    s.face = select(1.0, -1.0, below);
    let right = right_of(eye);
    let q = right * at.x + cross(eye, right) * at.y;
    let size = vec2<f32>(shape.y, -half_height(shape, s.e)) / (0.5 - RIM);
    s.deep = half_depth(shape, s.e);
    s.slant = max(dot(eye, s.e), 0.3);
    s.off = dot(q, s.e);
    // Walk along the look until it meets the crown. Its rough shape is enough: single leaves would tear.
    let flat_on = q - eye * s.off / s.slant;
    let first = vec2<f32>(dot(flat_on, s.r), dot(flat_on, s.u)) / size + 0.5;
    let rough = log2(texels / 32.0);
    let h = textureSampleLevel(metallic_roughness_texture, base_color_sampler, (cell + clamp(first, vec2<f32>(0.04), vec2<f32>(0.96))) / VIEWS, rough).b;
    let p = q + eye * ((h * 2.0 - 1.0) * s.deep - s.off) / s.slant;
    let uv = vec2<f32>(dot(p, s.r), dot(p, s.u)) / size + 0.5;
    s.inside = all(uv > vec2<f32>(0.004)) && all(uv < vec2<f32>(0.996));
    // The packed texture has half the size, so half of its texel counts even at the finest level.
    let edge = max(0.5 * exp2(max(ceil(s.level), 1.0)) / texels, 0.004);
    s.uv = (cell + clamp(uv, vec2<f32>(edge), vec2<f32>(1.0 - edge))) / VIEWS;
    return s;
}
fn is_leaf(s: Spot) -> bool {
    return s.inside && textureSampleLevel(base_color_texture, base_color_sampler, s.uv, s.level).a >= 0.5;
}
fn color_at(s: Spot) -> vec3<f32> {
    return textureSampleLevel(base_color_texture, base_color_sampler, s.uv, s.level).rgb;
}
// In the tree's own space. The fourth number is the share of the lower half that is open, below 0 in pictures from before it was in there.
fn normal_at(s: Spot) -> vec4<f32> {
    let t = textureSampleLevel(normal_map_texture, base_color_sampler, s.uv, s.level);
    let n = t.xyz * 2.0 - 1.0;
    // The back of a leaf looks the other way in all three directions, and `e` is turned round already.
    return vec4<f32>(normalize((s.r * n.x + s.u * n.y) * s.face + s.e * n.z), select(t.a / 0.9, -1.0, t.a > 0.95));
}
// Sky light, roughness, how far the leaf stands in front of the card towards the eye, and light let through.
fn surface_at(s: Spot) -> vec4<f32> {
    // This texture has half the size.
    let t = textureSampleLevel(metallic_roughness_texture, base_color_sampler, s.uv, max(s.level - 1.0, 0.0));
    return vec4<f32>(t.r, t.g, ((t.b * 2.0 - 1.0) * s.deep - s.off) / s.slant, t.a);
}
