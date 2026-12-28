// What Bevy leaves out when it lights leaves among leaves. Sky light that does not arrive goes away, and light that provably arrives is
// passed on from leaf to leaf. Nothing here makes light: under a black sky or a closed roof there is nothing to pass on.
import bevy_pbr::render::{
    mesh_types::{MESH_FLAGS_SHADOW_RECEIVER_BIT, MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT},
    mesh_view_bindings::{lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_ambient::ambient_light,
    pbr_functions::apply_pbr_lighting,
    pbr_types::PbrInput,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_view,
};
@if(SCREEN_SPACE_AMBIENT_OCCLUSION) import bevy_pbr::render::mesh_view_bindings::screen_space_ambient_occlusion_texture;
@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map::environment_map_light;
@if(ENVIRONMENT_MAP) import bevy_pbr::render::{
    clustered_forward as clustering,
    pbr_lighting::{LightingInput, LAYER_BASE},
};

// The light from all sides that shines through a leaf, as Bevy works it out for this very scene.
fn sky_through_leaf(pbr: PbrInput) -> vec3<f32> {
    let color = pbr.material.base_color.rgb * (1.0 - pbr.material.metallic) * pbr.material.diffuse_transmission;
    var light = ambient_light(pbr.world_position, -pbr.N, -pbr.V, 1.0, color, vec3(0.0), 1.0, vec3(1.0));
@if(ENVIRONMENT_MAP) {
    let z = position_world_to_view(pbr.world_position.xyz).z;
    var ranges = clustering::unpack_clusterable_object_index_ranges(
        clustering::view_fragment_cluster_index(pbr.frag_coord.xy, z, pbr.is_orthographic));
    var i: LightingInput;
    i.diffuse_color = vec3(1.0);
    i.P = pbr.world_position.xyz;
    i.V = pbr.V;
    i.layers[LAYER_BASE].NdotV = 1.0;
    i.layers[LAYER_BASE].N = -pbr.N;
    i.layers[LAYER_BASE].R = -pbr.N;
    i.layers[LAYER_BASE].perceptual_roughness = 1.0;
    i.layers[LAYER_BASE].roughness = 1.0;
    i.F0_dielectric = vec3(1.0);
    i.F_ab = vec2(0.1);
    light += environment_map_light(&i, &ranges, false).diffuse * color;
}
    return light * view.exposure;
}

// Four places round a leaf where its neighbours hang, 0.3 to 0.8 of the reach away.
const RING = array<vec3<f32>, 4>(vec3(0.17, 0.17, 0.17), vec3(-0.27, -0.27, 0.27), vec3(-0.35, 0.35, -0.35), vec3(0.46, -0.46, -0.46));

// Sunlight that lands on the neighbours of a leaf, as a share of white light: the engine's own shadow maps say where it lands, so under
// a roof there is none. Past the maps nobody can say, and it fades out over the last fifth of their range.
fn sun_on_neighbours(pbr: PbrInput, reach: f32) -> vec3<f32> {
    var sum = vec3(0.0);
    if reach <= 0.0 || (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) == 0u { return sum; }
    let z = position_world_to_view(pbr.world_position.xyz).z;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let cascades = lights.directional_lights[i].num_cascades;
        if cascades == 0u || (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) == 0u { continue; }
        let end = lights.directional_lights[i].cascades[cascades - 1u].far_bound;
        let known = 1.0 - smoothstep(0.8 * end, end, -z);
        if known <= 0.0 { continue; }
        var lit = 0.0;
        for (var k = 0u; k < 4u; k++) {
            let at = pbr.world_position + vec4(RING[k] * reach, 0.0);
            lit += 0.25 * fetch_directional_shadow(i, at, pbr.world_normal, z, pbr.frag_coord.xy);
        }
        sum += lights.directional_lights[i].color.rgb * lit * known;
    }
    return sum;
}

// `sky`: the share of the sky that reaches this place between the leaves, from its mesh or its picture, times the occlusion in its
// texture. It knows all of its own plant, near leaves too, so against Bevy's screen-space occlusion the darker one counts. That is how
// Bevy treats every baked occlusion, and it is the same near and far. `reach`: how far off the neighbours hang that pass on sunlight.
fn light_leaf(in: PbrInput, sky: f32, reach: f32) -> vec4<f32> {
    var pbr = in;
    var open = saturate(sky);
    // Bevy has let this light bounce off the leaf already. We need the plain share, for our own sum below.
@if(SCREEN_SPACE_AMBIENT_OCCLUSION)
    open = min(open, textureLoad(screen_space_ambient_occlusion_texture, vec2<i32>(pbr.frag_coord.xy - view.viewport.xy), 0i).r);
    // Where the sky is hidden stand leaves like this one. They bounce a part of their light and let a part through, together the
    // leaf's colour, and that comes on to this leaf, again and again: 1 + x + x² and so on. No more than the open sky gives, ever.
    let x = clamp(pbr.material.base_color.rgb, vec3(0.0), vec3(0.95)) * (1.0 - open);
    pbr.diffuse_occlusion = open / (1.0 - x);
    pbr.specular_occlusion = min(pbr.specular_occlusion, sky);
    // Sunlight through a leaf meets the engine's shadow map like all other sunlight.
    pbr.flags |= MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
    let color = apply_pbr_lighting(pbr).rgb;
    // Bevy occludes the sky light a leaf bounces, but not what it lets through, and has no place to say so. This makes it that light
    // times the same occlusion: it is in `color` once already.
    let hidden = sky_through_leaf(pbr) * (1.0 - pbr.diffuse_occlusion);
    // Neighbours in the sun catch it at every angle, half of it on average, and send it off to both sides: a quarter to each. This leaf
    // never gets more from them than a leaf in the sun gets itself.
    let passed = min(0.25 * x / (1.0 - x), vec3(0.5));
    var sun = vec3(0.0);
    if any(passed > vec3(0.0)) { sun = sun_on_neighbours(pbr, reach) * passed * pbr.material.base_color.rgb / 3.14159265 * view.exposure; }
    return vec4(max(color - hidden, vec3(0.0)) + sun, pbr.material.base_color.a);
}

// The leaves of a crown share its soft direction. `spread` is how far their true directions lie around it: see `hidden_spread`.
fn rougher(own: f32, spread: f32) -> f32 {
    // Bevy squares its roughness twice before spreads add up.
    return min(sqrt(sqrt(own * own * own * own + spread)), 1.0);
}
