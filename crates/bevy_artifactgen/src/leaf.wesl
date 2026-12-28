// What Bevy leaves out when it lights leaves among leaves. No light of our own: every light here is one of the scene, taken from Bevy.
import bevy_pbr::render::{
    mesh_types::MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT,
    mesh_view_bindings::{lights, view},
    mesh_view_types::DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT,
    pbr_bindings::{material, base_color_texture, base_color_sampler},
    pbr_functions::apply_pbr_lighting,
    pbr_types::PbrInput,
};
@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map::environment_map_light;
@if(ENVIRONMENT_MAP) import bevy_pbr::render::{
    clustered_forward as clustering,
    pbr_lighting::{LightingInput, LAYER_BASE},
    view_transformations::position_world_to_view,
};

// The sky light that shines through a leaf, as Bevy works it out for this very sky.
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

// `sky`: the share of the sky that reaches this leaf between the others, from its mesh or its picture. A tree's value covers the whole
// crown, and Bevy's screen-space occlusion only what is near, so the two multiply. In low plants both see the same few leaves, so the
// darker one counts.
fn light_leaf(in: PbrInput, sky: f32, tree: bool) -> vec4<f32> {
    var pbr = in;
    // The share of light that a neighbour sends on, bounced and let through together: the colour of the average leaf, which is what the
    // smallest picture in the texture holds.
    let others = material.base_color.rgb * textureSampleLevel(base_color_texture, base_color_sampler, vec2(0.5), 99.0).rgb;
    // The value in a tree's mesh ends at 0.35. Real shade deep in a crown is about a tenth: measured against 240 suns with shadows.
    let open = select(min(pbr.diffuse_occlusion, vec3(sky)), pbr.diffuse_occlusion * sky * sky, tree);
    // Where the sky is hidden stand other leaves. Light that hits them comes on to this one, again and again: 1 + x + x² and so on.
    let shut = 1.0 - open;
    let again = 1.0 / (1.0 - others * shut);
    pbr.diffuse_occlusion = open * again;
    pbr.specular_occlusion *= select(sky, sky * sky, tree);
    // Sunlight through a leaf meets the engine's shadow map like all other sunlight.
    pbr.flags |= MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
    var color = apply_pbr_lighting(pbr).rgb;
@if(ENVIRONMENT_MAP)
    // Bevy occludes the sky light a leaf bounces, but not what it lets through, and has no place to say so. This makes it that light
    // times the same occlusion: it is in `color` once already.
    color += sky_through_leaf(pbr) * (pbr.diffuse_occlusion - 1.0);
    // The same for sunlight, which the shadow map ends at the first leaf. Neighbours catch it at every angle, on average at half
    // its strength, and stand in the light as often as this place sees the sky.
    var suns = vec3(0.0);
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        if (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
            // A sun below the ground reaches no neighbour. It fades over the last few degrees, so dusk has no jump.
            suns += lights.directional_lights[i].color.rgb * smoothstep(0.0, 0.1, lights.directional_lights[i].direction_to_light.y);
        }
    }
    color += suns * 0.5 * sky * others * shut * again * pbr.material.base_color.rgb / 3.14159265 * view.exposure;
    return vec4(color, pbr.material.base_color.a);
}
