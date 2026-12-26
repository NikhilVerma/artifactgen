// Lays one tile over a large cliff or wall without a grid, below one wide layer. It only changes colour, roughness, occlusion and
// normal: Bevy lights the result.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_bindings::{material, base_color_texture, base_color_sampler, normal_map_texture, metallic_roughness_texture},
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
    pbr_types::STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT,
};
import bevy_artifactgen::lay::{lay_place, lay_taps, lay_meet};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct Laid {
    size: vec4<f32>,
    rule: vec4<f32>,
    whole: vec4<f32>,
    mean: vec4<f32>,
}
// The near tile sits in the base's own slots and its sampler serves all six textures, since both are scarce.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> laid: Laid;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var wide_color: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var wide_normal: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var wide_orm: texture_2d<f32>;

// Some packed formats keep only two channels.
fn unpack(c: vec2<f32>) -> vec3<f32> {
    let n = c * 2.0 - 1.0;
    return vec3(n, sqrt(max(1.0 - dot(n, n), 0.0)));
}
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
@if(VISIBILITY_RANGE_DITHER)
    visibility_range_dither(in.position, in.visibility_range_dither);
    var pbr = pbr_input_from_vertex_output(in, is_front, (material.flags & STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT) != 0u);
    let tint = pbr.material.base_color * material.base_color;
    pbr.material = material;

    // Metres along the surface and down it.
    let up = normalize(in.world_normal);
    let world = in.world_position.xyz;
    let sideways = abs(up.x) > abs(up.z);
    let along = select(world.x * select(-1.0, 1.0, up.z > 0.0), world.z * select(1.0, -1.0, up.x > 0.0), sideways);
    var at = vec2(along - laid.whole.z, laid.whole.w + laid.whole.y - world.y);
@if(VERTEX_UVS_A)
    at = select(in.uv * laid.whole.xy, at, laid.mean.a > 0.5);

    // All slopes are taken here, before any branch and from values without jumps.
    let place = lay_place(at, laid.size, laid.rule);
    let near_x = dpdx(place.xy) / laid.size.xy;
    let near_y = dpdy(place.xy) / laid.size.xy;
    let world_x = dpdx(world);
    let world_y = dpdy(world);
    let at_x = dpdx(at);
    let at_y = dpdy(at);
    let uv = at / laid.whole.xy;
    let wide = textureSample(wide_color, base_color_sampler, uv).rgb;
    let wide_n = unpack(textureSample(wide_normal, base_color_sampler, uv).xy);
    let wide_o = textureSample(wide_orm, base_color_sampler, uv).xyz;

    let taps = lay_taps(at, laid.size, laid.rule);
    var color: array<vec3<f32>, 4>;
    var normal: array<vec3<f32>, 4>;
    var orm: array<vec2<f32>, 4>;
    for (var k = 0; k < 4; k++) {
        if taps[k].weight > 0.0 {
            color[k] = textureSampleGrad(base_color_texture, base_color_sampler, taps[k].uv, near_x, near_y).rgb;
            normal[k] = unpack(textureSampleGrad(normal_map_texture, base_color_sampler, taps[k].uv, near_x, near_y).xy);
            orm[k] = textureSampleGrad(metallic_roughness_texture, base_color_sampler, taps[k].uv, near_x, near_y).xy;
        }
    }
    let w = lay_meet(vec4(taps[0].weight, taps[1].weight, taps[2].weight, taps[3].weight), vec4(orm[0].x, orm[1].x, orm[2].x, orm[3].x));
    let near = color[0] * w.x + color[1] * w.y + color[2] * w.z + color[3] * w.w;
    let near_n = normal[0] * w.x + normal[1] * w.y + normal[2] * w.z + normal[3] * w.w;
    let near_o = orm[0] * w.x + orm[1] * w.y + orm[2] * w.z + orm[3] * w.w;

    // From afar the fine cracks calm down and the big forms speak. Moss hides the stone.
    let moss = wide_o.z;
    let keep = mix(1.0, 0.45, smoothstep(60.0, 250.0, length(at_x) * 1500.0)) * (1.0 - moss);
    pbr.material.base_color = vec4(mix(wide, near * wide / laid.mean.rgb, keep) * tint.rgb, tint.a);
    pbr.material.perceptual_roughness = clamp(mix(wide_o.y, near_o.y, keep) * material.perceptual_roughness, 0.05, 1.0);
    pbr.diffuse_occlusion = vec3(mix(1.0, near_o.x, keep) * wide_o.x);

    // The relief as metres of height for each metre along and down. The bands are bent, and the relief bends with them.
    let bent = vec2(near_n.x - place.z * near_n.y, near_n.y * (1.0 + place.w)) * keep + wide_n.xy;
    let slope = vec2(-bent.x, bent.y) / max(near_n.z, 0.2);
    // Which way those metres run in the world, from how both change across the screen. No tangents needed.
    let a = cross(world_y, up);
    let b = cross(up, world_x);
    let area = dot(world_x, a);
    let rise = (a * dot(slope, at_x) + b * dot(slope, at_y)) / select(area, 1e-12, abs(area) < 1e-12);
    pbr.N = normalize(up - rise);

    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, apply_pbr_lighting(pbr));
    return out;
}
