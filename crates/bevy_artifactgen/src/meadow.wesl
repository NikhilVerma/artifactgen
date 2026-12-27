// The blades of a meadow. Bevy lights them like the plants they stand in for. They cast no shadow, so the sun they take from each
// other is worked out here, from how deep a spot lies in the canopy and how high the sun stands.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::{view, lights},
    pbr_bindings::{base_color_sampler, metallic_roughness_texture},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};
import bevy_artifactgen::blades::{Blade, stand, laws, density_at, root_of};
import bevy_artifactgen::field::{broad, broad_tint};

@if(ENVIRONMENT_MAP)
import bevy_artifactgen::leaf::sky_through_leaf;

// Bevy's `VertexOutput`, with a position that comes out the same to the last bit in both passes.
struct Placed {
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
}
@vertex
fn vertex(v: Blade) -> Placed {
    var out: Placed;
    let m = mesh_functions::get_world_from_local(v.instance_index);
    out.world_position = vec4<f32>(stand(v, m, 0.0), 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
    out.uv = v.uv;
    // Where few plants stand, they take little light from each other.
    out.uv_b = vec2<f32>(v.aux.x, pow(v.aux.y, density_at(root_of(v, m).xz)));
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    out.instance_index = v.instance_index;
    return out;
}
// The strongest sun counts. Bevy takes one number for all of them.
fn sun_height() -> f32 {
    var best = 0.0;
    var y = 1.0;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let s = dot(lights.directional_lights[i].color.rgb, vec3<f32>(1.0));
        if s > best { best = s; y = lights.directional_lights[i].direction_to_light.y; }
    }
    return y;
}
@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color.a = 1.0;
    if laws.b.w > 0.0 {
        let d = distance(in.world_position.xyz, view.world_position);
        // The plants at arm's length have their own colour, so the patches come up behind them.
        pbr.material.base_color = vec4(pbr.material.base_color.rgb * broad_tint(broad(in.world_position.xz, d, u32(laws.c.w)).x, laws.b.w * smoothstep(1.0, 4.0, d)), 1.0);
    }
    pbr.material.diffuse_transmission *= textureSampleBias(metallic_roughness_texture, base_color_sampler, in.uv, view.mip_bias).a;
    // The further off, the flatter the look, and there a full meadow hides the dark feet that these few blades show.
    // A plant that stands alone hides nothing: there `c.z` is 1.
    let sky = 1.0 - (1.0 - in.uv_b.y) * max(min(laws.a.w / distance(in.world_position.xyz, view.world_position), 1.0), laws.c.z);
    pbr.diffuse_occlusion *= sky;
    pbr.specular_occlusion *= sky;
    let lit = pow(sky, laws.c.x * pow(max(sun_height(), 0.08), -laws.c.y));
    // Among others a blade is lit or it is not, with little between. On average it gets as much.
    pbr.directional_shadow_factor = select(mix(lit, smoothstep(0.1, 0.9, lit), 0.6), lit, laws.c.z > 0.5);
    var out: FragmentOutput;
    var color = apply_pbr_lighting(pbr);
@if(ENVIRONMENT_MAP)
    // One more look at the sky, so only where leaves above take some of it.
    if sky < 0.97 { color = vec4(max(color.rgb - sky_through_leaf(pbr) * (1.0 - pbr.diffuse_occlusion), vec3(0.0)), color.a); }
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
