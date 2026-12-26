// A far tree: one card that turns to whoever looks, with a picture for each of 64 directions. `artifactgen::tree::Turning` describes them.
import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_bindings::{base_color_texture, base_color_sampler, normal_map_texture, metallic_roughness_texture},
};

// Height of the middle, half the width, half the height, and how far the top moves in full wind. All in metres, before scaling.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> shape: vec4<f32>;

const VIEWS = 8.0;
const RIM = 6.0 / 256.0;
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
fn right_of(eye: vec3<f32>) -> vec3<f32> {
    let r = vec3<f32>(eye.z, 0.0, -eye.x);
    let l = length(r);
    return select(vec3<f32>(1.0, 0.0, 0.0), r / max(l, 1e-5), l > 1e-4);
}
fn half_height(eye: vec3<f32>) -> f32 {
    return shape.z * sqrt(max(1.0 - eye.y * eye.y, 0.0)) + shape.y * eye.y;
}
// The sun sees with parallel rays, a camera or a lamp from one spot.
fn eye_in_world(middle: vec3<f32>) -> vec3<f32> {
    if view.clip_from_view[3].w == 1.0 { return normalize(view.world_from_view[2].xyz); }
    return normalize(view.world_position - middle);
}
fn turn(corner: vec2<f32>, world_from_local: mat4x4<f32>) -> Card {
    let to = eye_in_world((world_from_local * vec4<f32>(0.0, shape.x, 0.0, 1.0)).xyz);
    var eye = vec3<f32>(dot(world_from_local[0].xyz, to), dot(world_from_local[1].xyz, to), dot(world_from_local[2].xyz, to));
    // There is no picture from below.
    eye = normalize(eye);
    eye = normalize(vec3<f32>(eye.x, max(eye.y, 0.0), eye.z) + vec3<f32>(0.0, 1e-4, 0.0));
    let right = right_of(eye);
    var c: Card;
    c.eye = eye;
    c.flat_at = (corner * 2.0 - 1.0) * vec2<f32>(shape.y, half_height(eye));
    c.at = right * c.flat_at.x + cross(eye, right) * c.flat_at.y;
    return c;
}
// How far this height moves in full wind.
fn give_at(y: f32) -> f32 {
    return shape.w * clamp((y + shape.z) / (2.0 * shape.z), 0.0, 1.0);
}

// The nearest picture. Near a border the pixels change over one by one, so nothing jumps as the tree turns.
fn pick(eye: vec3<f32>, pixel: vec2<f32>) -> vec2<f32> {
    let p = eye.xz / (abs(eye.x) + abs(eye.y) + abs(eye.z));
    let g = (vec2<f32>(p.x + p.y, p.x - p.y) * 0.5 + 0.5) * (VIEWS - 1.0);
    let t = fract(52.9829189 * fract(dot(floor(pixel), vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
    let u = fract(t * 7.31 + 0.5) - 0.5;
    return clamp(floor(g + 0.5 + vec2<f32>(t, u) * BLEND), vec2<f32>(0.0), vec2<f32>(VIEWS - 1.0));
}
fn eye_of(cell: vec2<f32>) -> vec3<f32> {
    let q = cell / (VIEWS - 1.0) * 2.0 - 1.0;
    let p = vec2<f32>(q.x + q.y, q.x - q.y) * 0.5;
    return normalize(vec3<f32>(p.x, 1.0 - abs(p.x) - abs(p.y), p.y));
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
    s.level = max(log2(step * texels) + view.mip_bias, 0.0);
    let cell = pick(eye, pixel);
    s.e = eye_of(cell);
    s.r = right_of(s.e);
    s.u = cross(s.e, s.r);
    let right = right_of(eye);
    let q = right * at.x + cross(eye, right) * at.y;
    let size = vec2<f32>(shape.y, -half_height(s.e)) / (0.5 - RIM);
    s.deep = shape.y * sqrt(max(1.0 - s.e.y * s.e.y, 0.0)) + shape.z * s.e.y;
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
    s.uv = (cell + clamp(uv, vec2<f32>(0.004), vec2<f32>(0.996))) / VIEWS;
    return s;
}
fn is_leaf(s: Spot) -> bool {
    return s.inside && textureSampleLevel(base_color_texture, base_color_sampler, s.uv, s.level).a >= 0.5;
}
fn color_at(s: Spot) -> vec3<f32> {
    return textureSampleLevel(base_color_texture, base_color_sampler, s.uv, s.level).rgb;
}
// In the tree's own space.
fn normal_at(s: Spot) -> vec3<f32> {
    let n = textureSampleLevel(normal_map_texture, base_color_sampler, s.uv, s.level).xyz * 2.0 - 1.0;
    return normalize(s.r * n.x + s.u * n.y + s.e * n.z);
}
// Sky light, roughness, how far the leaf stands in front of the card towards the eye, and light let through.
fn surface_at(s: Spot) -> vec4<f32> {
    // This texture has half the size.
    let t = textureSampleLevel(metallic_roughness_texture, base_color_sampler, s.uv, max(s.level - 1.0, 0.0));
    return vec4<f32>(t.r, t.g, ((t.b * 2.0 - 1.0) * s.deep - s.off) / s.slant, t.a);
}
