// Light in a crown, for near leaves and far trees alike.
import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_ambient::ambient_light,
    pbr_types::PbrInput,
};
@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map::environment_map_light;
@if(ENVIRONMENT_MAP) import bevy_pbr::render::{
    clustered_forward as clustering,
    pbr_lighting::{LightingInput, LAYER_BASE},
    view_transformations::position_world_to_view,
};

// Bevy adds sky light that passes through a leaf with no occlusion at all, so leaves deep in the canopy glow.
// This works out that same light, so the part the canopy blocks can be taken away again.
@if(ENVIRONMENT_MAP)
fn sky_through_leaf(pbr: PbrInput) -> vec3<f32> {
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
    return environment_map_light(&i, &ranges, false).diffuse * pbr.material.base_color.rgb
        * pbr.material.diffuse_transmission * view.exposure;
}

// Light of the sky that Bevy lets pass a leaf although other leaves hide that sky: take it away once. `pbr.diffuse_occlusion` says how much of
// the sky is seen.
fn hidden_sky_through_leaf(pbr: PbrInput) -> vec3<f32> {
    let hidden = 1.0 - pbr.diffuse_occlusion;
    if max(hidden.r, max(hidden.g, hidden.b)) < 0.03 || pbr.material.diffuse_transmission <= 0.0 { return vec3(0.0); }
    var light = ambient_light(pbr.world_position, -pbr.N, -pbr.V, 1.0, pbr.material.base_color.rgb * pbr.material.diffuse_transmission, vec3(0.0), 1.0, vec3(1.0)) * view.exposure;
@if(ENVIRONMENT_MAP) {
    light += sky_through_leaf(pbr);
}
    return light * hidden;
}
