// The shade a tree casts on itself, for where the sun's shadow maps end. Without it, every crown past that range lights up at once.
// It reads the depth pictures of `artifactgen::tree::Turning` from the sun's real direction, so nothing about the light is baked.
import bevy_pbr::render::{
    mesh_view_bindings::lights,
    view_transformations::position_world_to_view,
};

const VIEWS = 8.0;
const RIM = 6.0 / 256.0;

fn right_of(eye: vec3<f32>) -> vec3<f32> {
    let r = vec3<f32>(eye.z, 0.0, -eye.x);
    let l = length(r);
    return select(vec3<f32>(1.0, 0.0, 0.0), r / max(l, 1e-5), l > 1e-4);
}
// Where a look lies on the grid of pictures.
fn grid_of(eye: vec3<f32>) -> vec2<f32> {
    let p = eye.xz / (abs(eye.x) + abs(eye.y) + abs(eye.z));
    return (vec2<f32>(p.x + p.y, p.x - p.y) * 0.5 + 0.5) * (VIEWS - 1.0);
}
fn eye_of(cell: vec2<f32>) -> vec3<f32> {
    let q = cell / (VIEWS - 1.0) * 2.0 - 1.0;
    let p = vec2<f32>(q.x + q.y, q.x - q.y) * 0.5;
    return normalize(vec3<f32>(p.x, 1.0 - abs(p.x) - abs(p.y), p.y));
}
// `shape`: height of the middle, half the width, half the height, and how far the top moves in wind.
fn half_height(shape: vec4<f32>, eye: vec3<f32>) -> f32 {
    return shape.z * sqrt(max(1.0 - eye.y * eye.y, 0.0)) + shape.y * abs(eye.y);
}
fn half_depth(shape: vec4<f32>, eye: vec3<f32>) -> f32 {
    return shape.y * sqrt(max(1.0 - eye.y * eye.y, 0.0)) + shape.z * abs(eye.y);
}

// 1 in the sun, 0 behind other leaves. Inside the range of the shadow maps it is 1, since those do the work there.
fn own_shade(depths: texture_2d<f32>, way: sampler, shape: vec4<f32>, m: mat4x4<f32>, world: vec3<f32>) -> f32 {
    if shape.y <= 0.0 { return 1.0; }
    // Bevy takes one number for all suns that cast shadows. So with two of them this stays out of it.
    var sun_at = 0u;
    var suns = 0u;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        if lights.directional_lights[i].num_cascades > 0u { sun_at = i; suns += 1u; }
    }
    if suns != 1u { return 1.0; }
    let cascades = lights.directional_lights[sun_at].num_cascades;
    if -position_world_to_view(world).z < lights.directional_lights[sun_at].cascades[cascades - 1u].far_bound { return 1.0; }
    let to = lights.directional_lights[sun_at].direction_to_light;
    let d = world - m[3].xyz;
    let p = vec3<f32>(dot(m[0].xyz, d) / dot(m[0].xyz, m[0].xyz), dot(m[1].xyz, d) / dot(m[1].xyz, m[1].xyz), dot(m[2].xyz, d) / dot(m[2].xyz, m[2].xyz)) - vec3<f32>(0.0, shape.x, 0.0);
    var sun = normalize(vec3<f32>(dot(m[0].xyz, to), dot(m[1].xyz, to), dot(m[2].xyz, to)));
    // Nobody drew the tree from below, so the shade fades out as the sun sinks to the tree's own horizon.
    let up = smoothstep(0.0, 0.1, sun.y);
    if up <= 0.0 { return 1.0; }
    let g = grid_of(sun);
    let cell = clamp(floor(g), vec2<f32>(0.0), vec2<f32>(VIEWS - 2.0));
    let f = clamp(g - cell, vec2<f32>(0.0), vec2<f32>(1.0));
    // The four pictures round the sun, each by how near it is. So the shade moves smoothly with the sun.
    var lit = 0.0;
    for (var i = 0u; i < 4u; i++) {
        let o = vec2<f32>(f32(i & 1u), f32(i >> 1u));
        let e = eye_of(cell + o);
        let r = right_of(e);
        let uv = vec2<f32>(dot(p, r) / shape.y, -dot(p, cross(e, r)) / half_height(shape, e)) * (0.5 - RIM) + 0.5;
        let h = (textureSampleLevel(depths, way, (cell + o + clamp(uv, vec2<f32>(0.02), vec2<f32>(0.98))) / VIEWS, 0.0).b * 2.0 - 1.0) * half_depth(shape, e);
        let w = mix(1.0 - f, f, o);
        lit += w.x * w.y * (1.0 - smoothstep(0.02, 0.08, (h - dot(p, e)) / shape.y));
    }
    return mix(1.0, lit, up);
}
