// The shade a tree casts on itself, for where the sun's shadow maps end. Without it, every crown past that range lights up at once.
// A game that lets its shadow maps reach the last tree never needs it. It reads the depth pictures of `artifactgen::tree::Turning`
// from each sun's real direction, so nothing about the light is baked.
import bevy_pbr::render::{
    mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{lights, view},
    mesh_view_types::{DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT, DIRECTIONAL_LIGHT_FLAGS_CONTACT_SHADOWS_ENABLED_BIT, DIRECTIONAL_LIGHT_FLAGS_AFFECTS_LIGHTMAPPED_MESH_DIFFUSE_BIT},
    pbr_functions::{calculate_diffuse_color, calculate_F0_dielectric},
    pbr_lighting::{LightingInput, LAYER_BASE, F_AB, perceptualRoughnessToRoughness, directional_light},
    pbr_types::PbrInput,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_view,
};

@if(CONTACT_SHADOWS && DEPTH_PREPASS) import bevy_pbr::render::{mesh_view_bindings::contact_shadows_settings, pbr_functions::calculate_contact_shadow};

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

// 1 in the light of a sun that stands towards `to`, 0 behind other leaves of the same tree.
fn own_shade(to: vec3<f32>, depths: texture_2d<f32>, way: sampler, shape: vec4<f32>, m: mat4x4<f32>, world: vec3<f32>) -> f32 {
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

// What to add to Bevy's light so that each sun keeps its shade past its shadow maps, on both sides of a leaf. Never above zero: it can
// only take away sunlight that Bevy has let through, so a real shadow stays a shadow. It fades in over the last fifth of their range,
// so there is no edge to walk through. `card`: as in `light_crown`.
fn past_shadow_maps(pbr: PbrInput, card: vec3<f32>, depths: texture_2d<f32>, way: sampler, shape: vec4<f32>, m: mat4x4<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    if shape.y * shape.z <= 0.0 || (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) == 0u { return sum; }
    let z = position_world_to_view(pbr.world_position.xyz).z;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let flags = lights.directional_lights[i].flags;
        let cascades = lights.directional_lights[i].num_cascades;
        if cascades == 0u || (flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u { continue; }
        let end = lights.directional_lights[i].cascades[cascades - 1u].far_bound;
        if -z < 0.8 * end { continue; }
        let to = lights.directional_lights[i].direction_to_light;
        let hidden = (1.0 - own_shade(to, depths, way, shape, m, pbr.world_position.xyz)) * smoothstep(0.8 * end, end, -z);
        if hidden <= 0.0 { continue; }
        // What Bevy lets through on either side. Past its maps it takes everything for lit.
        var there = vec2<f32>(fetch_directional_shadow(i, pbr.world_position, pbr.world_normal, z, pbr.frag_coord.xy) * pbr.directional_shadow_factor,
            fetch_directional_shadow(i, pbr.world_position, -pbr.world_normal, z, pbr.frag_coord.xy));
@if(CONTACT_SHADOWS && DEPTH_PREPASS) {
        if contact_shadows_settings.linear_steps > 0u && there.x > 0.0 && (flags & DIRECTIONAL_LIGHT_FLAGS_CONTACT_SHADOWS_ENABLED_BIT) != 0u {
            there.x *= calculate_contact_shadow(pbr.world_position.xyz, pbr.frag_coord.xy, to, contact_shadows_settings.linear_steps);
        }
}
@if(LIGHTMAP)
        let diffuse = (flags & DIRECTIONAL_LIGHT_FLAGS_AFFECTS_LIGHTMAPPED_MESH_DIFFUSE_BIT) != 0u;
@else
        let diffuse = true;
        // The two sides of a leaf, set up as Bevy does it.
        var front: LightingInput;
        front.P = pbr.world_position.xyz;
        front.V = pbr.V;
        front.layers[LAYER_BASE].N = pbr.N;
        front.layers[LAYER_BASE].R = reflect(-pbr.V, pbr.N);
        front.layers[LAYER_BASE].NdotV = max(dot(pbr.N, pbr.V), 0.0001);
        front.layers[LAYER_BASE].perceptual_roughness = pbr.material.perceptual_roughness;
        front.layers[LAYER_BASE].roughness = perceptualRoughnessToRoughness(pbr.material.perceptual_roughness);
        front.diffuse_color = calculate_diffuse_color(pbr.material.base_color.rgb, 0.0, 0.0, pbr.material.diffuse_transmission);
        front.F0_dielectric = calculate_F0_dielectric(pbr.material.reflectance);
        front.F_ab = F_AB(pbr.material.perceptual_roughness, front.layers[LAYER_BASE].NdotV);
        var back: LightingInput;
        back.P = pbr.world_position.xyz;
        back.V = -pbr.V;
        back.layers[LAYER_BASE].N = -card;
        back.layers[LAYER_BASE].NdotV = 1.0;
        back.layers[LAYER_BASE].perceptual_roughness = 1.0;
        back.layers[LAYER_BASE].roughness = 1.0;
        back.diffuse_color = pbr.material.base_color.rgb * pbr.material.diffuse_transmission;
        back.F_ab = vec2<f32>(0.1);
        sum -= (directional_light(i, &front, diffuse) * there.x + directional_light(i, &back, diffuse) * there.y) * hidden;
    }
    return sum * view.exposure;
}
