// Far trees in the main pass. Bevy lights them like near leaves: the pictures hold no light.
import bevy_pbr::render::{
    forward_io::{Vertex, VertexOutput, FragmentOutput, decompress_vertex},
    mesh_functions,
    pbr_bindings::{material, base_color_sampler, metallic_roughness_texture},
    pbr_fragment::pbr_input_from_vertex_output,
    pbr_functions::main_pass_post_lighting_processing,
    view_transformations::position_world_to_clip,
};
import bevy_artifactgen::turn::{turn, give_at, find, is_leaf, color_at, normal_at, surface_at, shape};
import bevy_artifactgen::crown::past_shadow_maps;
import bevy_artifactgen::wind::{bend, wind};

import bevy_artifactgen::leaf::{light_crown, rougher};
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::render::mesh_view_bindings::{view, screen_space_ambient_occlusion_texture};
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::render::pbr_lighting::perceptualRoughnessToRoughness;
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::ssao::utils::ssao_multibounce;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;

struct Out {
    // Both passes must land on the very same depth.
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) card: vec2<f32>,
    @location(2) @interpolate(flat) eye: vec4<f32>,
    @location(3) @interpolate(flat) instance_index: u32,
    @if(VISIBILITY_RANGE_DITHER)
    @location(4) @interpolate(flat) visibility_range_dither: i32,
}

@vertex
fn vertex(v: Vertex) -> Out {
    var out: Out;
    let vertex = decompress_vertex(v, v.instance_index);
    let world_from_local = mesh_functions::get_world_from_local(v.instance_index);
    let c = turn(vertex.uv, world_from_local);
    let rest = mesh_functions::mesh_position_local_to_world(world_from_local, vec4<f32>(c.at + vec3<f32>(0.0, shape.x, 0.0), 1.0));
    out.world_position = vec4<f32>(bend(rest.xyz, give_at(c.at.y), 0.0), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.card = c.flat_at;
    out.eye = vec4<f32>(c.eye, 0.0);
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = mesh_functions::get_visibility_range_dither_level(v.instance_index, world_from_local[3]);
    return out;
}

// The picture knows only the soft direction of the crown and a smooth depth. Lit by those, a whole side of the crown shines through at once, and
// its shade has hard edges. Real leaves lie every which way and stand now deeper, now nearer. So each place of the size of a leaf gets a
// direction of its own, spread as leaves are that lie evenly all round, and a depth from -1 to 1. Both stay with the tree. `pixel`: metres.
fn one_leaf(p: vec3<f32>, soft: vec3<f32>, eye: vec3<f32>, pixel: f32) -> vec4<f32> {
    // Never under one and a half pixels, or it would shimmer in the distance.
    let size = 0.12 * exp2(ceil(max(log2(1.5 * pixel / 0.12), 0.0)));
    // The soft direction jumps from leaf to leaf. It keeps the cells from showing as cubes.
    let c = vec3<u32>(vec3<i32>(floor(p / size + 0.7 * soft)));
    var h = (c.x * 1597334677u) ^ (c.y * 3812015801u) ^ (c.z * 2798796415u);
    h = (h ^ (h >> 15u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    h = h ^ (h >> 16u);
    // One sees more of a leaf that faces the eye.
    let across = f32(h & 0x3ffu) / 1024.0;
    let turn = f32((h >> 10u) & 0x3ffu) / 1024.0 * 6.2831853;
    let right = normalize(vec3<f32>(eye.z, 0.0, -eye.x));
    let way = sqrt(across) * (cos(turn) * right + sin(turn) * cross(eye, right)) + sqrt(1.0 - across) * eye;
    return vec4<f32>(way, f32(h >> 20u) / 2047.5 - 1.0);
}

@fragment
fn fragment(in: Out) -> FragmentOutput {
    let pixel = max(length(dpdx(in.card)), length(dpdy(in.card)));
@if(VISIBILITY_RANGE_DITHER && !ALREADY_CUT)
    visibility_range_dither(in.position, in.visibility_range_dither);
    let spot = find(in.card, in.eye.xyz, in.position.xy);
@if(MAY_DISCARD)
    if !is_leaf(spot) { discard; }
    let surface = surface_at(spot);
    let m = mesh_functions::get_world_from_local(in.instance_index);
    let turned = mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
    var v: VertexOutput;
    v.position = in.position;
    // Where the leaf really is, so shadows fall on the crown and not on a flat card.
    v.world_position = in.world_position + vec4<f32>(turned * (in.eye.xyz * surface.z), 0.0);
    let facing = normal_at(spot);
    v.world_normal = normalize(turned * facing.xyz);
    v.instance_index = in.instance_index;
    var pbr = pbr_input_from_vertex_output(v, true, false);
    pbr.N = v.world_normal;
    pbr.material.flags = material.flags;
    pbr.material.base_color = vec4<f32>(material.base_color.rgb * color_at(spot), 1.0);
    pbr.material.reflectance = material.reflectance;
    pbr.material.metallic = 0.0;
    // Wood lets nothing through, a pine needle a tenth. Halfway the picture blends the two.
    let leaf = surface.w > 0.05;
    pbr.material.perceptual_roughness = rougher(surface.y * material.perceptual_roughness, select(0.0, wind.before.z, leaf));
    pbr.material.diffuse_transmission = surface.w;
    // Bevy's push along the normal stays, unlike on real leaves: the smooth depth of the picture would shade itself in lines.
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) {
    // As Bevy does it for every near mesh, so nothing changes where a tree switches.
    let near = textureLoad(screen_space_ambient_occlusion_texture, vec2<i32>(in.position.xy - view.viewport.xy), 0i).r;
    pbr.diffuse_occlusion = ssao_multibounce(near, pbr.material.base_color.rgb);
    let rough = perceptualRoughnessToRoughness(pbr.material.perceptual_roughness);
    pbr.specular_occlusion = saturate(pow(max(dot(pbr.N, pbr.V), 0.0001) + near, exp2(-16.0 * rough - 1.0)) - 1.0 + near);
}
    var out: FragmentOutput;
    var card = pbr.N;
    var deep = 0.0;
    if leaf {
        let right = normalize(vec3<f32>(in.eye.z, 0.0, -in.eye.x));
        let own = one_leaf(right * in.card.x + cross(in.eye.xyz, right) * in.card.y + in.eye.xyz * surface.z, facing.xyz, in.eye.xyz, pixel);
        let strength = floor(wind.before.w) / 100.0;
        if strength > 0.0 { card = normalize(turned * own.xyz); deep = own.w * (strength - 0.01) * shape.y * length(m[1].xyz); }
    }
    let past = past_shadow_maps(pbr, card, deep, metallic_roughness_texture, base_color_sampler, shape, m);
    let color = vec4<f32>(max(light_crown(pbr, vec2<f32>(select(facing.w, surface.x, facing.w < 0.0), surface.x), leaf, card, deep).rgb + past, vec3<f32>(0.0)), 1.0);
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
