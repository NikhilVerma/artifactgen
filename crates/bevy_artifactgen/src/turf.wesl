// Lays a meadow over any ground, as thick as the meadow is dense: how the plants as a whole answer the sun, from the table of
// `artifactgen::cover::meadow::Answer`, with a picture of them from above for what one sees between the blades.
import bevy_pbr::{
    render::{
        forward_io::{VertexOutput, FragmentOutput},
        mesh_types::MESH_FLAGS_SHADOW_RECEIVER_BIT,
        mesh_view_bindings::{view, lights},
        mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
        pbr_fragment::pbr_input_from_standard_material,
        pbr_functions::{alpha_discard, main_pass_post_lighting_processing},
        shadows::fetch_directional_shadow,
        view_transformations::position_world_to_view,
    },
};
import bevy_artifactgen::field::{hash, broad, broad_tint};
import bevy_artifactgen::leaf::light_leaf;
struct Turf {
    // How uneven the meadow is, how rough the field is from afar, metres that the picture spans, light that passes a leaf.
    b: vec4<f32>,
    // The rectangle of the density picture: corner, size.
    area: vec4<f32>,
    // Average leaf colour that low looks meet, and average of the pictures. The last numbers are the two halves of the meadow's seed.
    color: vec4<f32>,
    mean: vec4<f32>,
    // How much ground the white and the yellow of all flowers cover: `Meadow::bloom`. Then the metres between which the blades end.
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
    // Far off one sees no leaf by itself, and no picture of single leaves may be lit as if it were the field: those lean all ways and shine. A closed
    // field has one colour, faces the way the ground does, and hides no sky from itself that its colour does not know of already.
    // Near by the picture keeps its occlusion: there blades stand over the ground and hide sky from it, which is a shade of its own.
    let field = smoothstep(log2(30.0), log2(50.0), log2(max(d, 1e-3)));
    var above = vec4<f32>(turf.mean.rgb, 0.5);
    var matter = vec2<f32>(1.0, turf.b.y);
    var n = vec3<f32>(0.0, 1.0, 0.0);
    // The card needs these outside of any branch.
    let wide = dpdx(at);
    let deep = dpdy(at);
    if field < 1.0 {
        // A meadow keeps its grain as one looks flatter along it, since its plants stand up. So it blurs less than the look asks for.
        let crisp = mix(1.0, 0.4, smoothstep(15.0, 60.0, d));
        let dx = wide * crisp;
        let dy = deep * crisp;
        let one = doubling(at, dx, dy, floor(step));
        var two = one;
        if step > 0.0 { two = doubling(at, dx, dy, floor(step) + 1.0); }
        above = mix(mix(one.leaf, two.leaf, fract(step)), above, field);
        matter = mix(mix(one.matter, two.matter, fract(step)), matter, field);
        n = mix(mix(one.n, two.n, fract(step)), n, field);
    }
    // Alpha is the rank of the plant that one sees here: the ground thins out as the plants do. Far off, single plants blur into a share.
    // The first plants stand on bare soil. Low growth joins them where they stand closer, or it lies on the path like spilt paint.
    let grows = clamp((textureSampleLevel(density_map, density_way, (p.xz - turf.area.xy) / turf.area.zw, 0.0).r - 0.45) / 0.55, 0.0, 1.0);
    // The rim of a tuft is made of blades: bright ones reach out over the soil, and gaps open early.
    let blade = dot(above.rgb / max(turf.mean.rgb, vec3<f32>(1e-3)) - 1.0, vec3<f32>(0.2126, 0.7152, 0.0722));
    let rank = clamp(above.a - 0.3 * clamp(blade, -1.0, 1.0) * (1.0 - grows), 0.0, 1.0);
    let dense = mix(clamp((grows * 1.15 - rank) / 0.15, 0.0, 1.0), grows, smoothstep(6.0, 25.0, d));
    // Broad patches: drier or lusher leaves, so only the colour differs.
    var leaf = above.rgb * broad_tint(broad(p.xz, d, u32(turf.mean.w)).x, turf.b.x * smoothstep(1.0, 4.0, d));
    // Far blades carry the white and yellow of the flowers (`bloom_at` in `blades.wesl`). Where they thin out the ground takes it over, or one
    // would see a line. That far off it is the mean of all drifts. The two numbers are chosen by eye and by the mean colour of the field before
    // the line, from 8 and 15 m up. Three tenths: the rest one sees there is ground between the blades. And plain white over green turns grey,
    // so six tenths of the lightening keep the hue of the leaves.
    let look = max(normalize(view.world_position - p).y, 0.05);
    let bloom = 0.3 * smoothstep(turf.bloom.z, turf.bloom.w, d) * min(vec2(0.096, 0.8) * turf.bloom.xy * min(1.0 / look, 10.0), vec2(0.35, 0.5));
    let fresh = 0.79 * leaf / max(dot(leaf, vec3(0.2126, 0.7152, 0.0722)), 1e-3);
    leaf = mix(mix(leaf, mix(vec3(0.8, 0.79, 0.75), fresh, 0.6), bloom.x), vec3(0.85, 0.57, 0.02), bloom.y);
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
    let color = light_leaf(pbr);
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
