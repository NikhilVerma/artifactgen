// The blades of a meadow. Bevy lights them like the plants they stand in for, and they cast and catch ordinary shadows. Only the blades
// of plants that stand alone cast none: the sun they take from each other is worked out here, from how deep a spot lies in the plant and
// how high the sun stands.
import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_functions,
    view_transformations::position_world_to_clip,
    mesh_view_bindings::{view, lights},
    pbr_bindings::{base_color_sampler, metallic_roughness_texture},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};
import bevy_artifactgen::blades::{Blade, SOUTH, head_strength, stood, laws, merged, slope_at, share_at, bloom_at, pack, unpack};
import bevy_artifactgen::field::{broad_tint, aged};

@if(ENVIRONMENT_MAP)
import bevy_artifactgen::leaf::sky_through_leaf;

// Bevy's `VertexOutput`, with a position that comes out the same to the last bit in both passes, and how much of a far drift's white and
// yellow lies here.
struct Placed {
    @invariant @builtin(position) position: vec4<f32>,
    @location(0) world_position: vec4<f32>,
    @location(1) world_normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) uv_b: vec2<f32>,
    @if(VERTEX_OUTPUT_INSTANCE_INDEX)
    @location(6) @interpolate(flat) instance_index: u32,
    @location(8) bloom: vec2<f32>,
}
@vertex
fn vertex(v: Blade) -> Placed {
    var out: Placed;
    let m = mesh_functions::get_world_from_local(v.instance_index);
    let s = stood(v, m, 0.0);
    out.world_position = vec4<f32>(s.p, 1.0);
    out.position = position_world_to_clip(out.world_position.xyz);
    out.world_normal = mesh_functions::mesh_normal_local_to_world(v.normal, v.instance_index);
    out.uv = v.uv;
    out.bloom = vec2(0.0);
    // Blades that are gone have no pixels to colour.
    if laws.c.z < 0.5 && s.away > 40.0 && v.rank.x < share_at(s.away - 2.0) { out.bloom = bloom_at(s.root.xz, s.away, normalize(view.world_position - s.p).y); }
    // Where few plants stand, they take little light from each other.
    out.uv_b = vec2<f32>(v.aux.x, pow(v.aux.y, s.density));
    // How a blade sways is of no use to its colour. How old its plant is, is.
    if laws.b.w > 0.0 {
        let d = s.away;
        out.uv_b.x = pack(s);
        // Its face to the eye first: turned the other way it would pull the shared normal away from the light. Blades too thin to see one by
        // one shade like the field they make.
        let head = s.own.age > 1.01;
        if head { out.world_normal = normalize(out.world_normal + vec3(0.0, 0.0, SOUTH * out.world_normal.y)); }
        let leaf = out.world_normal * select(-1.0, 1.0, dot(out.world_normal, view.world_position - out.world_position.xyz) > 0.0);
        out.world_normal = normalize(mix(leaf, slope_at(s.root.xz), max(laws.ground.y * smoothstep(1.0, 6.0, d), merged(d)) * select(1.0, 0.4, head)));
    }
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
fn fragment(got: Placed, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var in: VertexOutput;
    in.position = got.position;
    in.world_position = got.world_position;
    in.world_normal = got.world_normal;
    in.uv = got.uv;
    in.uv_b = got.uv_b;
@if(VERTEX_OUTPUT_INSTANCE_INDEX)
    in.instance_index = got.instance_index;
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color.a = 1.0;
    var plant = vec3(0.0);
    if laws.b.w > 0.0 { plant = unpack(in.uv_b.x); }
    // The head of a flower stays white or yellow in any patch, and does not turn into the field.
    let head = plant.x > 1.01;
    if laws.b.w > 0.0 && !head {
        let d = distance(in.world_position.xyz, view.world_position);
        // The plants at arm's length have their own colour, so the patches come up behind them.
        pbr.material.base_color = vec4(mix(pbr.material.base_color.rgb, aged(pbr.material.base_color.rgb, plant.x), smoothstep(0.8, 1.6, d)) * broad_tint(plant.y, laws.b.w * smoothstep(1.0, 4.0, d)), 1.0);
    }
    if laws.b.w > 0.0 {
        let d = distance(in.world_position.xyz, view.world_position);
        let soft = laws.ground.y * smoothstep(1.0, 6.0, d);
        pbr.N = normalize(in.world_normal);
        // Leaves that face all ways are no mirror together. With one normal and their own gloss they would shine like a sheet.
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, laws.matter.x, soft);
    }
    pbr.material.diffuse_transmission *= textureSampleBias(metallic_roughness_texture, base_color_sampler, in.uv, view.mip_bias).a;
    // The further off, the flatter the look, and there a full meadow hides the dark feet that these few blades show.
    // A plant that stands alone hides nothing: there `c.z` is 1.
    let sky = 1.0 - (1.0 - in.uv_b.y) * max(min(laws.a.w / distance(in.world_position.xyz, view.world_position), 1.0), laws.c.z);
    pbr.diffuse_occlusion *= sky;
    pbr.specular_occlusion *= sky;
    if head { pbr.material.base_color = vec4(mix(laws.far.rgb, pbr.material.base_color.rgb, head_strength(distance(in.world_position.xyz, view.world_position))), 1.0); }
    if laws.c.z < 0.5 && !head {
        // A field from afar is one surface, and the ground lies there with this same colour: so blades can end without a line.
        let d = distance(in.world_position.xyz, view.world_position);
        let far = merged(d);
        pbr.material.base_color = vec4(mix(pbr.material.base_color.rgb, laws.far.rgb, far) * (1.0 + laws.b.w / 0.6 * plant.z * vec3(0.55, 0.45, 0.25)), 1.0);
        // The blades hide the ground there, so they carry the colour of the drifts as it does.
        pbr.material.base_color = vec4(mix(mix(pbr.material.base_color.rgb, vec3(0.8, 0.79, 0.75), got.bloom.x), vec3(0.85, 0.57, 0.02), got.bloom.y), 1.0);
        pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, laws.matter.x, far);
        pbr.material.diffuse_transmission = mix(pbr.material.diffuse_transmission, laws.matter.y, far);
        pbr.diffuse_occlusion = mix(pbr.diffuse_occlusion, vec3(laws.far.w), far);
        pbr.specular_occlusion = mix(pbr.specular_occlusion, laws.far.w, far);
    }
    if laws.c.z > 0.5 { pbr.directional_shadow_factor = pow(sky, laws.c.x * pow(max(sun_height(), 0.08), -laws.c.y)); }
    var out: FragmentOutput;
    var color = apply_pbr_lighting(pbr);
@if(ENVIRONMENT_MAP)
    // Only for plants that stand alone, as near plants have it. One more look at the sky, so only where leaves above take some of it.
    if laws.c.z > 0.5 && sky < 0.97 { color = vec4(max(color.rgb - sky_through_leaf(pbr) * (1.0 - pbr.diffuse_occlusion), vec3(0.0)), color.a); }
    out.color = main_pass_post_lighting_processing(pbr, color);
    return out;
}
