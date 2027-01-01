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
import bevy_artifactgen::crown::{past_shadow_maps, right_of};
import bevy_artifactgen::wind::{tree_at, wind};

import bevy_artifactgen::leaf::{light_crown, rougher};
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::render::mesh_view_bindings::{view, screen_space_ambient_occlusion_texture};
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::render::pbr_lighting::perceptualRoughnessToRoughness;
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::ssao::utils::ssao_multibounce;
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::pbr_functions::visibility_range_dither;
@if(VISIBILITY_RANGE_DITHER)
import bevy_artifactgen::range::fading;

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
    out.world_position = vec4<f32>(tree_at(rest.xyz, give_at(c.at.y), 0.0, shape.z, world_from_local), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.card = c.flat_at;
    out.eye = vec4<f32>(c.eye, 0.0);
    out.instance_index = v.instance_index;
@if(VISIBILITY_RANGE_DITHER)
    out.visibility_range_dither = fading(v.instance_index, world_from_local[3]);
    return out;
}

// One number for each place of 12 cm, doubled `size` times. The soft direction jumps from leaf to leaf, and keeps the cells from showing as cubes.
fn chance(p: vec3<f32>, soft: vec3<f32>, size: f32) -> u32 {
    let c = vec3<u32>(vec3<i32>(floor(p / (0.12 * exp2(size)) + 0.7 * soft)));
    var h = (c.x * 1597334677u) ^ (c.y * 3812015801u) ^ (c.z * 2798796415u);
    h = (h ^ (h >> 15u)) * 2246822519u;
    h = (h ^ (h >> 13u)) * 3266489917u;
    return h ^ (h >> 16u);
}
// The picture knows only the soft direction of the crown. Lit by that, a whole side of the crown shines at once, 40 % too bright at noon. Real
// leaves lie every which way. So each place of the size of a leaf gets a direction of its own, spread as leaves are that lie evenly all round.
// Which place gets which number, and when it takes the next size, is fixed to the tree. The direction itself turns with the eye. `pixel`: metres.
fn one_leaf(p: vec3<f32>, soft: vec3<f32>, eye: vec3<f32>, pixel: f32) -> vec3<f32> {
    // Never under one and a half pixels, or it would shimmer in the distance.
    let doubled = log2(1.5 * pixel / 0.12);
    let size = max(ceil(doubled), 0.0);
    var h = chance(p, soft, size);
    // Doubled all at once, the whole crown would flash. So some places take the next size sooner, spread over the last third of the way to it.
    let sooner = max(ceil(doubled + 0.5 * f32(h >> 20u) / 4096.0), 0.0);
    if sooner > size { h = chance(p, soft, sooner); }
    // One sees more of a leaf that faces the eye.
    let across = f32(h & 0x3ffu) / 1024.0;
    let turn = f32((h >> 10u) & 0x3ffu) / 1024.0 * 6.2831853;
    let right = right_of(eye);
    return sqrt(across) * (cos(turn) * right + sin(turn) * cross(eye, right)) + sqrt(1.0 - across) * eye;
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
    // From above the picture also shows the roots that lie in the soil, and the soil would shade them black. So they look for the sun from a little over it.
    let high = shape.x + cross(in.eye.xyz, right_of(in.eye.xyz)).y * in.card.y + in.eye.y * surface.z;
    v.world_position += vec4<f32>(turned * vec3<f32>(0.0, max(0.05 * shape.z - high, 0.0), 0.0), 0.0);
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
    // Not for every kind, see `Turning::every_way`.
    if leaf && wind.before.w >= 0.0 {
        let right = right_of(in.eye.xyz);
        card = normalize(turned * one_leaf(right * in.card.x + cross(in.eye.xyz, right) * in.card.y + in.eye.xyz * surface.z, facing.xyz, in.eye.xyz, pixel));
    }
    // The gloss of a whole clump goes by its soft direction.
    let shine = vec4<f32>(pbr.N, pbr.material.perceptual_roughness);
    let past = past_shadow_maps(pbr, card, shine, true, metallic_roughness_texture, base_color_sampler, shape, m);
    let color = vec4<f32>(max(light_crown(pbr, vec2<f32>(select(facing.w, surface.x, facing.w < 0.0), surface.x), leaf, card, shine, true).rgb + past, vec3<f32>(0.0)), 1.0);
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
