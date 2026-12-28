// Lays the game's ground on a rock and adds fine grain. It only changes colour, roughness and normal: Bevy lights the result.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_bindings::{base_color_sampler, depth_map_texture, emissive_sampler, emissive_texture},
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
// No sampler of our own: Metal allows 16 and Bevy already uses most. The rock's one repeats, which suits them all. A sheet's one
// does not, so there the grain borrows the sampler of the ground.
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

    var grain = stone.detail.y * (1.0 - mask.a);
    // Which way the grain tips the normal, in the world.
    var lean = vec3(0.0);
    if stone.detail.z > 0.0 {
        // A sheet stretches on steep places. So its grain is laid from three sides, by its place in the world.
        let p = in.world_position.xyz * stone.detail.x;
        // Asked for outside the `if`, because only near pixels go in there. Far off the grain costs nothing.
        let sx = dpdx(p);
        let sy = dpdy(p);
        grain *= 1.0 - smoothstep(0.5 * stone.detail.z, stone.detail.z, distance(view.world_position, in.world_position.xyz));
        if grain > 0.001 {
            // The real surface decides, not the corners: a sheet keeps its slopes in the normal map, and every corner of it looks ahead.
            // Most places need one side only.
            var w = pow(abs(normalize(cross(sx, sy) + vec3(0.0, 0.0, 1e-20))), vec3(6.0));
            w = max(w / (w.x + w.y + w.z) - 0.04, vec3(0.0));
            w /= w.x + w.y + w.z;
            // Rows run down the picture, so up in the world is minus V. Red and green say which way the grain falls along U and V.
            // The sheet's own sampler stops at its rim. This one repeats.
            let up = vec2(1.0, -1.0);
            var fine = vec3(0.0);
            if w.x > 0.0 {
                fine += from_srgb(textureSampleGrad(detail_map, emissive_sampler, p.zy * up, 0, sx.zy * up, sy.zy * up).rgb) * w.x;
                let b = textureSampleGrad(detail_map, emissive_sampler, p.zy * up, 1, sx.zy * up, sy.zy * up).xy * 2.0 - 1.0;
                lean += vec3(0.0, -b.y, b.x) * w.x;
            }
            if w.y > 0.0 {
                fine += from_srgb(textureSampleGrad(detail_map, emissive_sampler, p.xz, 0, sx.xz, sy.xz).rgb) * w.y;
                let b = textureSampleGrad(detail_map, emissive_sampler, p.xz, 1, sx.xz, sy.xz).xy * 2.0 - 1.0;
                lean += vec3(b.x, 0.0, b.y) * w.y;
            }
            if w.z > 0.0 {
                fine += from_srgb(textureSampleGrad(detail_map, emissive_sampler, p.xy * up, 0, sx.xy * up, sy.xy * up).rgb) * w.z;
                let b = textureSampleGrad(detail_map, emissive_sampler, p.xy * up, 1, sx.xy * up, sy.xy * up).xy * 2.0 - 1.0;
                lean += vec3(b.x, -b.y, 0.0) * w.z;
            }
            color *= mix(vec3(1.0), fine * 2.0, grain);
            // What is finer than the grain itself scatters light: a little rougher, not more bumps.
            pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 1.0, 0.35 * grain);
        }
    } else {
        let fine = from_srgb(textureSample(detail_map, base_color_sampler, in.uv * stone.detail.x, 0).rgb);
        let bump = textureSample(detail_map, base_color_sampler, in.uv * stone.detail.x, 1).xy * 2.0 - 1.0;
        color *= mix(vec3(1.0), fine * 2.0, grain);
@if(VERTEX_TANGENTS) {
        let t = in.world_tangent.xyz;
        lean = t * bump.x + in.world_tangent.w * cross(in.world_normal, t) * bump.y;
}
    }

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
    pbr.N = normalize(pbr.N + lean * grain * (1.0 - lies));
    // Loose ground softens the relief below it.
    pbr.N = normalize(mix(pbr.N, normalize(in.world_normal), lies * 0.45));
}
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
