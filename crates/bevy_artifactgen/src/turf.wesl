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
import bevy_artifactgen::field::{hash, broad, broad_tint};
const SUNS = 5u;
const TURNS = 5u;
const VIEWS = 4u;
const STRETCH = 1.6;
const STRETCH_NEAR = 1.35;
const GLINT = 0.3;
struct Turf {
    // How uneven the meadow is, nothing, metres that the picture spans, light left between the blades.
    b: vec4<f32>,
    // The rectangle of the density picture: corner, size.
    area: vec4<f32>,
    // Average colour before shade, and average of the pictures, which have the shade in them. The last numbers are the two halves of the
    // meadow's seed.
    color: vec4<f32>,
    mean: vec4<f32>,
    answer: array<vec4<f32>, 100>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> turf: Turf;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var density_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var density_way: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var above_map: texture_2d_array<f32>;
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

// The picture at this spot, and its average over a hand's width.
struct Above { fine: vec4<f32>, wide: vec3<f32> }
fn doubling(at: vec2<f32>, dx: vec2<f32>, dy: vec2<f32>, k: f32) -> Above {
    let s = exp2(-k);
    let p = at * s + 0.37 * k;
    // The tile that stands here, turned as it is: `artifactgen::cover::meadow::Meadow::at`.
    let c = bitcast<vec2<u32>>(vec2<i32>(floor(p)));
    let h = hash((c.x * 0x8da6b343u) ^ (c.y * 0xd8163841u) ^ (5u * 0xcb1ab31fu) ^ (((u32(turf.color.w) << 16u) | u32(turf.mean.w)) * 0x9e3779b9u));
    let turn = array<vec2<f32>, 4>(vec2(1.0, 0.0), vec2(0.0, 1.0), vec2(-1.0, 0.0), vec2(0.0, -1.0))[(h >> 16u) % 4u];
    let back = mat2x2<f32>(turn.x, turn.y, -turn.y, turn.x);
    let uv = back * (fract(p) - 0.5) + 0.5;
    let layer = h % textureNumLayers(above_map);
    // Sixteen spots for a tile.
    let small = f32(textureNumLevels(above_map)) - 5.0;
    return Above(textureSampleGrad(above_map, above_way, uv, layer, back * dx * s, back * dy * s), textureSampleLevel(above_map, above_way, uv, layer, small).rgb);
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
    let above = mix(one.fine, two.fine, fract(step));
    let wide = mix(one.wide, two.wide, fract(step));
    // Alpha is the rank of the plant that one sees here: the ground thins out as the plants do. Far off, single plants blur into a share.
    // The first plants stand on bare soil. Low growth joins them where they stand closer, or it lies on the path like spilt paint.
    let grows = clamp((textureSampleLevel(density_map, density_way, (p.xz - turf.area.xy) / turf.area.zw, 0.0).r - 0.45) / 0.55, 0.0, 1.0);
    // The rim of a tuft is made of blades: bright ones reach out over the soil, and gaps open early.
    let blade = dot((above.rgb - wide) / max(turf.mean.rgb, vec3<f32>(1e-3)), vec3<f32>(0.2126, 0.7152, 0.0722));
    let rank = clamp(above.a - 0.3 * clamp(blade, -1.0, 1.0) * (1.0 - grows), 0.0, 1.0);
    let dense = mix(clamp((grows * 1.15 - rank) / 0.15, 0.0, 1.0), grows, smoothstep(6.0, 25.0, d));
    // How this spot differs from the average. Between the blades one looks deeper down.
    // Patches as wide as a hand stand out less than they do in the picture: one looks across them, not down on them.
    let mean = max(turf.mean.rgb, vec3<f32>(1e-3));
    let calm = mix(vec3<f32>(1.0), wide / mean, 0.6);
    let far = 1.0 - 0.6 * smoothstep(100.0, 300.0, d);
    // Thin tufts let one see down to their dark feet.
    let gaps = mix(turf.b.w, 1.0, smoothstep(2.0, 12.0, d)) * mix(0.6, 1.0, grows);
    let fine = (above.rgb - wide) / mean * far;
    let patch_tint = broad_tint(broad(p.xz, d, u32(turf.mean.w)).x, turf.b.x * smoothstep(1.0, 4.0, d));
    // The picture has the small shadows of a sun in it. The sky lights gaps as well, so there half of the drawing is enough.
    let soft = max(calm + 0.6 * fine, vec3<f32>(0.0)) * gaps;
    // In the sun real leaves go from black to a white glint within a finger's width. The picture shows them from above and a little
    // blurred, so its drawing is stretched. A flat ground would also look darker than the plants with just as much light.
    // At one's feet the picture is sharp enough by itself.
    let more = smoothstep(2.0, 10.0, d);
    let sharp = max(calm + mix(STRETCH_NEAR, STRETCH, more) * fine, vec3<f32>(0.0)) * gaps;
    let glint = GLINT * mix(0.4, 1.0, more) * max(dot(calm + fine, vec3<f32>(0.2126, 0.7152, 0.0722)) - 1.3, 0.0);
    // This colour answers the sky and lamps only. Blades pass sky light on to each other, and their wax mirrors some of it.
    let soil = pbr.material.base_color.rgb;
    pbr.material.base_color = vec4<f32>(mix(pbr.material.base_color.rgb, turf.color.rgb * soft * patch_tint * 1.35 + 0.06, dense), pbr.material.base_color.a);
    pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 1.0, dense);
    let up = normalize(pbr.world_normal);
    pbr.N = normalize(mix(pbr.N, up, dense));
    let sky = mix(1.0, sky_back(pbr.V.y), dense);
    pbr.diffuse_occlusion *= sky;
    pbr.specular_occlusion *= mix(1.0, 0.0, dense);
    // The table brings the meadow's sun, so Bevy's own share of it goes.
    // At a rim soil and meadow share a spot, and only the soil's part takes the sun this way. Else the rim would shine.
    pbr.directional_shadow_factor = (1.0 - dense) * min((soil.g + 1e-3) / (pbr.material.base_color.g + 1e-3), 1.0);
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
            let back = answer(pbr.V.y, to.y, turn);
            color += vec4<f32>((back * sharp * patch_tint + back.g * glint) * lights.directional_lights[i].color.rgb * lit * dense * view.exposure, 0.0);
        }
    }
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
