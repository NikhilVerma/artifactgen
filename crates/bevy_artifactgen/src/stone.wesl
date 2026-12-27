// Lays the game's ground on a rock and adds fine grain. It only changes colour, roughness and normal: Bevy lights the result.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_bindings::{base_color_sampler, depth_map_texture, emissive_texture},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct Stone {
    ground: vec4<f32>,
    tint: vec4<f32>,
    amount: vec4<f32>,
    detail: vec4<f32>,
}
// No sampler of our own: Metal allows 16 and Bevy already uses most. The rock's one repeats, which suits them all.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> stone: Stone;
// Textures are as scarce. The mask sits where Bevy keeps depth and the ground where it keeps glow, and the grain is one texture with
// two layers: colour and normal.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var detail_map: texture_2d_array<f32>;

fn from_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, c <= vec3(0.04045));
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    var pbr = pbr_input_from_standard_material(in, is_front);
@if(VERTEX_UVS_A) {
    let mask = textureSample(depth_map_texture, base_color_sampler, in.uv);
    var color = pbr.material.base_color.rgb;
    // The tint keeps the rock's own light and dark.
    let grey = dot(color, vec3(0.2126, 0.7152, 0.0722));
    let aim = dot(stone.tint.rgb, vec3(0.2126, 0.7152, 0.0722));
    color = mix(color, stone.tint.rgb * grey / max(aim, 0.01), stone.tint.a);

    let fine = from_srgb(textureSample(detail_map, base_color_sampler, in.uv * stone.detail.x, 0).rgb);
    let bump = textureSample(detail_map, base_color_sampler, in.uv * stone.detail.x, 1).xy * 2.0 - 1.0;
    let grain = stone.detail.y * (1.0 - mask.a);
    color *= mix(vec3(1.0), fine * 2.0, grain);

    // Up in the world, not in the rock: a copy that lies tilted still catches ground on what is now its top.
    let up = smoothstep(0.45, 0.9, pbr.N.y) * 0.55 + smoothstep(0.55, 0.95, in.world_normal.y) * 0.45;
    let foot = smoothstep(0.0, 0.16, mask.r - 1.0 + stone.amount.x * 1.3) * step(0.001, stone.amount.x);
    let top = smoothstep(0.0, 0.30, up * (0.75 + 0.5 * mask.b) - 1.0 + stone.amount.y) * step(0.001, stone.amount.y);
    let lies = max(foot, top);
    // Always sampled, so the mip level is right on every pixel.
    let tile = max(stone.amount.z, 0.001);
    let n = abs(in.world_normal);
    let side = select(in.world_position.xy, in.world_position.zy, n.x > n.z);
    let flat_ground = textureSample(emissive_texture, base_color_sampler, in.world_position.xz / tile).rgb;
    let side_ground = textureSample(emissive_texture, base_color_sampler, side / tile).rgb;
    let ground = stone.ground.rgb * select(vec3(1.0), mix(side_ground, flat_ground, smoothstep(0.4, 0.7, n.y)), stone.amount.z > 0.0);
    pbr.material.base_color = vec4(mix(color, ground, lies), pbr.material.base_color.a);
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, stone.ground.a, lies);
@if(VERTEX_TANGENTS) {
    let t = in.world_tangent.xyz;
    let b = in.world_tangent.w * cross(in.world_normal, t);
    pbr.N = normalize(pbr.N + (t * bump.x + b * bump.y) * grain * (1.0 - lies));
}
    // Loose ground softens the relief below it.
    pbr.N = normalize(mix(pbr.N, normalize(in.world_normal), lies * 0.45));
}
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
