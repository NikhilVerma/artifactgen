// Light in a crown, for near leaves and far trees alike.
import bevy_pbr::render::{
    clustered_forward as clustering,
    mesh_types::{MESH_FLAGS_SHADOW_RECEIVER_BIT, MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT},
    mesh_view_bindings::{view, lights},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_ambient::ambient_light,
    pbr_functions::apply_pbr_lighting,
    pbr_lighting::{LightingInput, LAYER_BASE, directional_light},
    pbr_types::PbrInput,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_view,
};
@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map::environment_map_light;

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

// `apply_pbr_lighting` for thin leaves, with what Bevy leaves out: sky that other leaves hide does not pass a leaf either.
//
// To look at the sky once more and take that part away is right, but dear: grass has many pixels, and each look walks over all light probes.
// So Bevy gets a leaf that lets less light through and gives back as much as before. That dims the sky behind it as it should, and the
// sun too, which it should not. Sunlight needs no picture, so its missing part is worked out and added. A sun stands before a thin leaf or
// behind it, never both, so one look into its shadow map is enough. The light is the same as with the two dear looks.
fn light_leaf(leaf: PbrInput) -> vec4<f32> {
    var pbr = leaf;
    let through = pbr.material.diffuse_transmission;
    let z = position_world_to_view(pbr.world_position.xyz).z;
    let near = clustering::unpack_clusterable_object_index_ranges(
        clustering::view_fragment_cluster_index(pbr.frag_coord.xy, z, pbr.is_orthographic));
    // Lamps may stand on any side and have shadows of their own: near them the dear way.
    let lamps = near.first_point_light_index_offset < near.first_rect_light_index_offset;
    var more = vec3(0.0);
    if lamps { more = -hidden_sky_through_leaf(pbr); }
    if !lamps && through > 0.0 {
        // At the edge of a triangle four samples a pixel may carry it a little beyond.
        let seen = saturate(dot(pbr.diffuse_occlusion, vec3(1.0 / 3.0)));
        let all = max(1.0 - through + through * seen, 1e-4);
        pbr.material.base_color = vec4(pbr.material.base_color.rgb * all, pbr.material.base_color.a);
        pbr.material.diffuse_transmission = through * seen / all;
        var flags = pbr.flags;
        more = sun_through_leaf(leaf, z, seen, &flags) * view.exposure;
        pbr.flags = flags;
    }
    // In one place only: it is large, and each call is a copy of it.
    let color = apply_pbr_lighting(pbr);
    return vec4(max(color.rgb + more, vec3(0.0)), color.a);
}
// Sunlight through a leaf with its shadow, less what Bevy adds without a shadow and dimmed by `seen`. It takes the looks into shadow maps that
// Bevy need not do any more out of `flags`.
fn sun_through_leaf(leaf: PbrInput, z: f32, seen: f32, flags: ptr<function, u32>) -> vec3<f32> {
    const BOTH = MESH_FLAGS_SHADOW_RECEIVER_BIT | MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
    let shaded = (leaf.flags & BOTH) == BOTH;
    // The far side of the leaf, as Bevy lights it.
    let back = leaf.world_position - vec4(leaf.world_normal * leaf.material.thickness, 0.0);
    var l: LightingInput;
    l.P = back.xyz;
    l.V = -leaf.V;
    l.diffuse_color = leaf.material.base_color.rgb * (1.0 - leaf.material.metallic) * (1.0 - leaf.material.specular_transmission) * leaf.material.diffuse_transmission;
    l.layers[LAYER_BASE].NdotV = 1.0;
    l.layers[LAYER_BASE].N = -leaf.N;
    l.layers[LAYER_BASE].perceptual_roughness = 1.0;
    l.layers[LAYER_BASE].roughness = 1.0;
    l.F_ab = vec2(0.1);
    var sun = vec3(0.0);
    var before = false;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let casts = (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u;
        if dot(leaf.N, lights.directional_lights[i].direction_to_light) > 0.0 { before = before || casts; continue; }
        var open = 1.0;
        if shaded && casts { open = fetch_directional_shadow(i, back, -leaf.world_normal, z, leaf.frag_coord.xy); }
        sun += directional_light(i, &l, true) * (open - seen);
    }
    if shaded {
        *flags &= ~MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
        if !before { *flags &= ~MESH_FLAGS_SHADOW_RECEIVER_BIT; }
    }
    return sun;
}
