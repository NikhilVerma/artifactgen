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
import bevy_artifactgen::field::{hash, broad, broad_tint, wide_drift};
struct Turf {
    // How uneven the meadow is, nothing, metres that the picture spans, light that passes a leaf.
    b: vec4<f32>,
    // The rectangle of the density picture: corner, size.
    area: vec4<f32>,
    // Average leaf colour that low looks meet, and average of the pictures. The last numbers are the two halves of the meadow's seed.
    color: vec4<f32>,
    mean: vec4<f32>,
    // The share of the ground that white and yellow heads cover in a full drift.
    bloom: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> turf: Turf;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var density_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var density_way: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var above_map: texture_2d_array<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var above_way: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var shape_map: texture_2d_array<f32>;

// What lies at this spot: leaf colour and rank, the way it faces in the world, occlusion and roughness. No light.
struct Above { leaf: vec4<f32>, n: vec3<f32>, matter: vec2<f32> }
fn doubling(at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, k: f32) -> Above {
    let s = exp2(-k);
    let p = at * s + 0.37 * k;
    // The tile that stands here, turned as it is: `artifactgen::cover::meadow::Meadow::at`.
    let c = bitcast<vec2<u32>>(vec2<i32>(floor(p))) & vec2(15u);
    let h = hash((c.x * 0x8da6b343u) ^ (c.y * 0xd8163841u) ^ (5u * 0xcb1ab31fu) ^ (((u32(turf.color.w) << 16u) | u32(turf.mean.w)) * 0x9e3779b9u));
    let turn = array<vec2<f32>, 4>(vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(0.0, -1.0))[(h >> 16u) % 4u];
    let back = mat2x2<f32>(turn.x, turn.y, -turn.y, turn.x);
    let uv = back * (fract(p) - 0.5) + 0.5;
    let layer = h % textureNumLayers(above_map);
    let s4 = textureSampleGrad(shape_map, above_way, uv, layer, back * dx * s, back * dy * s);
    // Green points to -z of the tile. The tile lies turned, and its leaves with it.
    let f = s4.xy * 2.0 - 1.0;
    let side = transpose(back) * vec2<f32>(f.x, -f.y);
    let n = vec3<f32>(side.x, sqrt(max(1.0 - dot(f, f), 0.0)), side.y);
    return Above(textureSampleGrad(above_map, above_way, uv, layer, back * dx * s, back * dy * s), n, s4.zw);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    let p = in.world_position.xyz;
    let d = distance(p, view.world_position);
    // The picture grows with distance, one doubling at a time, so its grain keeps about the size on the screen that blades have there.
    // It lies still on the ground, and the doublings melt into each other.
    // Each doubling has its own size and its own place, whichever of the two it comes in as. So nothing jumps where they change turns.
    let step = max(log2(d / 6.0), 0.0);
    let at = p.xz / turf.b.z;
    // Far off one looks flat along the ground, and the picture would blur into one colour. A meadow keeps its grain there, since its
    // plants stand up. So it blurs less than the look asks for.
    let crisp = mix(1.0, 0.4, smoothstep(15.0, 60.0, d));
    let dx = dpdx(at) * crisp;
    let dy = dpdy(at) * crisp;
    let one = doubling(at, dx, dy, floor(step));
    var two = one;
    if step > 0.0 { two = doubling(at, dx, dy, floor(step) + 1.0); }
    let above = mix(one.leaf, two.leaf, fract(step));
    let matter = mix(one.matter, two.matter, fract(step));
    let n = mix(one.n, two.n, fract(step));
    // Alpha is the rank of the plant that one sees here: the ground thins out as the plants do. Far off, single plants blur into a share.
    // The first plants stand on bare soil. Low growth joins them where they stand closer, or it lies on the path like spilt paint.
    let grows = clamp((textureSampleLevel(density_map, density_way, (p.xz - turf.area.xy) / turf.area.zw, 0.0).r - 0.45) / 0.55, 0.0, 1.0);
    // The rim of a tuft is made of blades: bright ones reach out over the soil, and gaps open early.
    let blade = dot(above.rgb / max(turf.mean.rgb, vec3<f32>(1e-3)) - 1.0, vec3<f32>(0.2126, 0.7152, 0.0722));
    let rank = clamp(above.a - 0.3 * clamp(blade, -1.0, 1.0) * (1.0 - grows), 0.0, 1.0);
    let dense = mix(clamp((grows * 1.15 - rank) / 0.15, 0.0, 1.0), grows, smoothstep(6.0, 25.0, d));
    // Broad patches: drier or lusher leaves, so only the colour differs.
    var leaf = above.rgb * broad_tint(broad(p.xz, d, u32(turf.mean.w)).x, turf.b.x * smoothstep(1.0, 4.0, d));
    // Far off, flowers are too small to draw, and only their colour is left. A low look meets more heads than one from above.
    if d > 40.0 && turf.bloom.x + turf.bloom.y > 0.0 {
        let low = smoothstep(40.0, 90.0, d) * min(2.0 / max(normalize(view.world_position - p).y, 0.05), 8.0);
        if turf.bloom.x > 0.0 { leaf = mix(leaf, vec3(0.8, 0.79, 0.75), min(turf.bloom.x * low * wide_drift(p.xz, 1u, u32(turf.mean.w)), 0.5)); }
        if turf.bloom.y > 0.0 { leaf = mix(leaf, vec3(0.85, 0.57, 0.02), min(turf.bloom.y * low * wide_drift(p.xz, 2u, u32(turf.mean.w)), 0.5)); }
    }
    let soil = pbr.material.base_color.rgb;
    let up = normalize(pbr.world_normal);
    // Plants stand upright on a slope, and what lies low leans with it.
    let lean = normalize(vec3<f32>(n.x + up.x * n.y, n.y * up.y, n.z + up.z * n.y));
    pbr.material.base_color = vec4<f32>(mix(soil, leaf, dense), pbr.material.base_color.a);
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, matter.y, dense);
    pbr.material.metallic *= 1.0 - dense;
    // Leaf wax mirrors 4 %, as most things do.
    pbr.material.reflectance = mix(pbr.material.reflectance, vec3<f32>(0.5), dense);
    pbr.material.diffuse_transmission = turf.b.w * dense;
    pbr.N = normalize(mix(pbr.N, lean, dense));
    // Occlusion dims the sky's light alone.
    pbr.diffuse_occlusion = mix(pbr.diffuse_occlusion, vec3<f32>(matter.x), dense);
    pbr.specular_occlusion = mix(pbr.specular_occlusion, matter.x, dense);
    var color = apply_pbr_lighting(pbr);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
