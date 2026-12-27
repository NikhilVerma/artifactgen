// Lays one tile over a large cliff or wall without a grid, below one wide layer. It only changes colour, roughness, occlusion and
// normal: Bevy lights the result.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_bindings::{material, base_color_texture, base_color_sampler, normal_map_texture, metallic_roughness_texture},
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
    mesh_functions::get_world_from_local,
    pbr_types::STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT,
};
import bevy_artifactgen::lay::{lay_place, lay_taps, lay_meet, lay_moss};

@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct Laid {
    size: vec4<f32>,
    rule: vec4<f32>,
    whole: vec4<f32>,
    corner: vec4<f32>,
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
    pbr.material.base_color = alpha_discard(material.flags, material.alpha_cutoff, tint);

    // This normal already looks at us, on the back of a two-sided face as well.
    let up = normalize(pbr.world_normal);
    let world = in.world_position.xyz;
    let world_x = dpdx(world);
    let world_y = dpdy(world);
    // Metres along the surface and down it, and how both change from pixel to pixel.
    var at = vec2(0.0);
    var at_x = vec2(0.0);
    var at_y = vec2(0.0);
@if(VERTEX_UVS_A) {
    at = in.uv * laid.whole.xy;
    at_x = dpdx(at);
    at_y = dpdy(at);
}
@if(VERTEX_OUTPUT_INSTANCE_INDEX) {
    if laid.mean.a > 0.5 {
        // In the wall's own frame, but in metres, so the stones turn and travel with it and scale does not stretch them.
        let own = get_world_from_local(in.instance_index);
        let frame = mat3x3(normalize(own[0].xyz), normalize(own[1].xyz), normalize(own[2].xyz));
        let spot = (world - own[3].xyz) * frame - laid.corner.xyz;
        let looks = up * frame;
        let size = abs(looks);
        // Which way is along and which is down on this face. The pattern runs on round both front corners.
        var along = vec3(1.0, 0.0, 0.0);
        var down = vec3(0.0, -1.0, 0.0);
        var start = vec2(0.0, laid.whole.y);
        if size.y > max(size.x, size.z) { down = vec3(0.0, 0.0, 1.0); start.y = 0.0; }
        else if size.x > size.z {
            along = vec3(0.0, 0.0, -sign(looks.x));
            if looks.x > 0.0 { start.x = laid.whole.x; }
        } else if looks.z < 0.0 { along.x = -1.0; start.x = laid.whole.x; }
        at = start + vec2(dot(spot, along), dot(spot, down));
        let spot_x = world_x * frame;
        let spot_y = world_y * frame;
        at_x = vec2(dot(spot_x, along), dot(spot_x, down));
        at_y = vec2(dot(spot_y, along), dot(spot_y, down));
    }
}
    // The bands bend, and the slopes with them.
    let place = lay_place(at, laid.size, laid.rule);
    let near_x = vec2(at_x.x, at_x.y + dot(place.zw, at_x)) / laid.size.xy;
    let near_y = vec2(at_y.x, at_y.y + dot(place.zw, at_y)) / laid.size.xy;
    // The sampler repeats, for the near tile's sake. The wide layer must not see its own far rim, so past a rim it turns back like a
    // mirror. That has no jumps, so plain reads find the right mip level. They are much cheaper than reads with given slopes.
    let part = at / laid.whole.xy;
    let rim = min(max(0.5 / vec2<f32>(textureDimensions(wide_color)), 0.5 * (abs(at_x) + abs(at_y)) / laid.whole.xy), vec2(0.5));
    let uv = clamp(abs(part - 2.0 * round(part * 0.5)), rim, 1.0 - rim);
    let wide = textureSample(wide_color, base_color_sampler, uv).rgb;
    let wide_n = unpack(textureSample(wide_normal, base_color_sampler, uv).xy);
    let wide_o = textureSample(wide_orm, base_color_sampler, uv).xyz;

    let taps = lay_taps(at, laid.size, laid.rule);
    var color: array<vec3<f32>, 4>;
    var normal: array<vec3<f32>, 4>;
    var orm: array<vec3<f32>, 4>;
    for (var k = 0; k < 4; k++) {
        if taps[k].weight > 0.0 {
            color[k] = textureSampleGrad(base_color_texture, base_color_sampler, taps[k].uv, near_x, near_y).rgb;
            normal[k] = unpack(textureSampleGrad(normal_map_texture, base_color_sampler, taps[k].uv, near_x, near_y).xy);
            orm[k] = textureSampleGrad(metallic_roughness_texture, base_color_sampler, taps[k].uv, near_x, near_y).xyz;
        }
    }
    let w = lay_meet(vec4(taps[0].weight, taps[1].weight, taps[2].weight, taps[3].weight), vec4(orm[0].x, orm[1].x, orm[2].x, orm[3].x));
    let near = color[0] * w.x + color[1] * w.y + color[2] * w.z + color[3] * w.w;
    let near_n = normal[0] * w.x + normal[1] * w.y + normal[2] * w.z + normal[3] * w.w;
    let near_o = orm[0] * w.x + orm[1] * w.y + orm[2] * w.z + orm[3] * w.w;

    // From afar the fine cracks calm down and the big forms speak. Moss grows where it is damp and where it can hold on, and
    // softens the stone below it.
    let px = length(at_x);
    let calm = mix(1.0, 0.45, smoothstep(60.0, 250.0, px * 1500.0));
    var keep = calm;
    var stone = mix(wide, near * wide / laid.mean.rgb, calm);
    var rough = mix(wide_o.y, near_o.y, calm);
    if laid.whole.z > 0.0 {
        let moss = lay_moss(wide_o.z, near_o.z, px);
        keep *= 1.0 - 0.4 * moss.a;
        stone = mix(stone, moss.rgb, moss.a);
        rough = mix(rough, 0.97, moss.a);
    }
    pbr.material.base_color = vec4(stone * tint.rgb, pbr.material.base_color.a);
    pbr.material.perceptual_roughness = clamp(rough * material.perceptual_roughness, 0.05, 1.0);
    pbr.diffuse_occlusion = vec3(mix(1.0, near_o.x, keep) * wide_o.x);

    // The relief as metres of height for each metre along and down. The bands are bent, and the relief bends with them.
    // Each layer gives its own slope. Neither may be steeper than about five to one.
    let fine = near_n.xy / max(near_n.z, 0.2) * keep;
    let bent = vec2(fine.x - place.z * fine.y, fine.y * (1.0 + place.w)) + wide_n.xy / max(wide_n.z, 0.2);
    let slope = vec2(-bent.x, bent.y);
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
