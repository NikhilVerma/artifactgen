// Lays a meadow over any ground, as thick as the meadow is dense: how the plants as a whole answer the sun, from the table of
// `artifactgen::cover::meadow::Answer`, with a picture of them from above for what one sees between the blades.
import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
        mesh_view_bindings::{view, lights},
        mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
        shadows::fetch_directional_shadow,
        view_transformations::position_world_to_view,
    },
};
const SUNS = 5u;
const TURNS = 5u;
const VIEWS = 4u;
struct Turf {
    // Fade from, fade to, metres that the picture spans, light left between the blades.
    b: vec4<f32>,
    // The rectangle of the density picture: corner, size.
    area: vec4<f32>,
    // Average colour, and average sky light in the picture.
    color: vec4<f32>,
    answer: array<vec4<f32>, 100>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> turf: Turf;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var density_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var density_way: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var above_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var above_way: sampler;

// `y`: how high the eye and the sun stand, as sines. `turn`: 0 with the sun behind, 1 against it.
fn answer(view_y: f32, sun_y: f32, turn: f32) -> vec3<f32> {
    let p = vec3<f32>(sqrt(clamp(sun_y, 0.0, 1.0)) * f32(SUNS - 1u), clamp(turn, 0.0, 1.0) * f32(TURNS - 1u), sqrt(clamp(view_y, 0.0, 1.0)) * f32(VIEWS - 1u));
    let c = min(vec3<u32>(p), vec3<u32>(SUNS - 2u, TURNS - 2u, VIEWS - 2u));
    let f = p - vec3<f32>(c);
    var out = vec3<f32>(0.0);
    for (var i = 0u; i < 8u; i++) {
        let o = vec3<u32>(i & 1u, (i >> 1u) & 1u, i >> 2u);
        let w = mix(1.0 - f, f, vec3<f32>(o));
        let k = c + o;
        out += turf.answer[k.x + SUNS * (k.y + TURNS * k.z)].rgb * w.x * w.y * w.z;
    }
    return out;
}
fn sky_back(view_y: f32) -> f32 {
    let p = sqrt(clamp(view_y, 0.0, 1.0)) * f32(VIEWS - 1u);
    let c = min(u32(p), VIEWS - 2u);
    return mix(turf.answer[SUNS * TURNS * c].a, turf.answer[SUNS * TURNS * (c + 1u)].a, p - f32(c));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    let p = in.world_position.xyz;
    let d = distance(p, view.world_position);
    // The picture grows with distance, one doubling at a time, so its grain keeps about the size on the screen that blades have there.
    // It lies still on the ground, and the doublings melt into each other.
    let step = max(log2(d / 6.0), 0.0);
    let at = p.xz / turf.b.z;
    let above = mix(textureSample(above_map, above_way, at * exp2(-floor(step))), textureSample(above_map, above_way, at * exp2(-floor(step) - 1.0) + 0.37), fract(step));
    // Where the meadow thins out, its low growth goes first, spot by spot, and leaves the soil bare between the last plants.
    let grows = textureSampleLevel(density_map, density_way, (p.xz - turf.area.xy) / turf.area.zw, 0.0).r;
    let dense = smoothstep(0.0, 0.35, grows * 1.35 - (1.0 - above.a * above.a));
    // How this spot differs from the average. Between the blades one looks deeper down.
    let tint = mix(above.rgb / turf.color.rgb * (above.a / turf.color.a), vec3<f32>(1.0), 0.6 * smoothstep(100.0, 300.0, d)) * mix(turf.b.w, 1.0, smoothstep(2.0, turf.b.y, d));
    // This colour answers the sky and lamps only. Blades pass sky light on to each other, and their wax mirrors some of it.
    pbr.material.base_color = vec4<f32>(mix(pbr.material.base_color.rgb, turf.color.rgb * tint * 1.2 + 0.03, dense), pbr.material.base_color.a);
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 1.0, dense);
    let up = normalize(pbr.world_normal);
    pbr.N = normalize(mix(pbr.N, up, dense));
    let sky = mix(1.0, sky_back(pbr.V.y), dense);
    pbr.diffuse_occlusion *= sky;
    pbr.specular_occlusion *= mix(1.0, 0.0, dense);
    // The table brings the meadow's sun, so Bevy's own share of it goes.
    pbr.directional_shadow_factor = 1.0 - dense;
    var color = apply_pbr_lighting(pbr);
    if dense > 0.0 {
        let z = position_world_to_view(p).z;
        for (var i = 0u; i < lights.n_directional_lights; i++) {
            let to = lights.directional_lights[i].direction_to_light;
            if to.y <= 0.0 { continue; }
            var lit = 1.0;
            if (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) != 0u && (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
                lit = fetch_directional_shadow(i, in.world_position, up, z, pbr.frag_coord.xy);
            }
            let a = normalize(pbr.V.xz + vec2<f32>(1e-5, 0.0));
            let b = normalize(to.xz + vec2<f32>(1e-5, 0.0));
            let turn = acos(clamp(dot(a, b), -1.0, 1.0)) / 3.14159265;
            color += vec4<f32>(answer(pbr.V.y, to.y, turn) * lights.directional_lights[i].color.rgb * tint * lit * dense * view.exposure, 0.0);
        }
    }
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
