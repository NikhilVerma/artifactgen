// What Bevy leaves out when it lights leaves among leaves. Sky light that does not arrive goes away, and what does arrive is
// passed on from leaf to leaf. Nothing here makes light: under a black sky there is nothing to pass on. Sunlight that bounces between
// leaves is up to the engine.
import bevy_pbr::render::{
    mesh_types::MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::view,
    pbr_ambient::ambient_light,
    pbr_functions::apply_pbr_lighting,
    pbr_types::PbrInput,
};
@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map::environment_map_light;
@if(ENVIRONMENT_MAP) import bevy_pbr::render::{
    clustered_forward as clustering,
    pbr_lighting::{LightingInput, LAYER_BASE},
    view_transformations::position_world_to_view,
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

// Light of the sky that Bevy lets pass a leaf although other leaves hide that sky: take it away once. Bevy occludes only what a leaf
// bounces and has no place to say so. `pbr.diffuse_occlusion` says how much of the sky is seen.
fn hidden_sky_through_leaf(pbr: PbrInput) -> vec3<f32> {
    let hidden = 1.0 - pbr.diffuse_occlusion;
    if max(hidden.r, max(hidden.g, hidden.b)) < 0.03 || pbr.material.diffuse_transmission <= 0.0 { return vec3(0.0); }
    return sky_through_leaf(pbr) * hidden;
}

// `sky`: the share of the sky that the plant itself leaves open here, from its mesh or its picture. `leaf`: this is a leaf, not wood or
// stone. `in.diffuse_occlusion` is what the engine knows of everything around, a wall too. The darker of the two counts: both see the
// leaves close by. That is how Bevy treats every baked occlusion, and it is the same near and far.
fn light_leaf(in: PbrInput, sky: f32, leaf: bool) -> vec4<f32> {
    var pbr = in;
    let open = saturate(sky);
    // Where the plant hides the sky stand leaves like this one. They bounce a part of their light and let a part through, together the
    // leaf's colour, and that comes on to this leaf, again and again: 1 + x + x² and so on. No more than the open sky gives, ever.
    // What hides the sky from wood is not wood, and a wall beside a leaf is no leaf, so neither gets this.
    let x = select(vec3(0.0), clamp(pbr.material.base_color.rgb, vec3(0.0), vec3(0.95)) * (1.0 - open), leaf);
    pbr.diffuse_occlusion = min(pbr.diffuse_occlusion, open / (1.0 - x));
    pbr.specular_occlusion = min(pbr.specular_occlusion, sky);
    // Sunlight through a leaf meets the engine's shadow map like all other sunlight.
    pbr.flags |= MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
    let color = apply_pbr_lighting(pbr).rgb;
    return vec4(max(color - hidden_sky_through_leaf(pbr), vec3(0.0)), pbr.material.base_color.a);
}

// The leaves of a crown share its soft direction. `spread` is how far their true directions lie around it: see `hidden_spread`.
fn rougher(own: f32, spread: f32) -> f32 {
    // Bevy squares its roughness twice before spreads add up.
    return min(sqrt(sqrt(own * own * own * own + spread)), 1.0);
}
