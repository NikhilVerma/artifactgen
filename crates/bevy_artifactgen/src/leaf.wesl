// What Bevy leaves out when it lights leaves among leaves. Sky light that does not arrive goes away, and what does arrive is
// passed on from leaf to leaf. Nothing here makes light: under a black sky there is nothing to pass on. Sunlight that bounces between
// leaves is up to the engine.
import bevy_pbr::render::{
    clustered_forward as clustering,
    mesh_types::{MESH_FLAGS_SHADOW_RECEIVER_BIT, MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT},
    mesh_view_bindings::{view, lights},
    mesh_view_types::{DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT, DIRECTIONAL_LIGHT_FLAGS_CONTACT_SHADOWS_ENABLED_BIT},
    pbr_ambient::ambient_light,
    pbr_functions::{apply_pbr_lighting, calculate_F0_dielectric},
    pbr_lighting::{LightingInput, LAYER_BASE, F_AB, directional_light, perceptualRoughnessToRoughness},
    pbr_types::PbrInput,
    shadows::fetch_directional_shadow,
    view_transformations::position_world_to_view,
};
@if(ENVIRONMENT_MAP) import bevy_pbr::light_probe::environment_map::environment_map_light;
@if(CONTACT_SHADOWS && DEPTH_PREPASS) import bevy_pbr::render::{mesh_view_bindings::contact_shadows_settings, pbr_functions::calculate_contact_shadow};

// The light from all sides that shines through a leaf, as Bevy works it out for this very scene.
fn sky_through_leaf(pbr: PbrInput) -> vec3<f32> {
    return light_from(pbr, -pbr.N, pbr.material.base_color.rgb * pbr.material.diffuse_transmission);
}
// The light from all sides that a dull surface of this colour gives back here if it faces along `n`.
fn light_from(pbr: PbrInput, n: vec3<f32>, color: vec3<f32>) -> vec3<f32> {
    var light = ambient_light(pbr.world_position, n, n, 1.0, color, vec3(0.0), 1.0, vec3(1.0));
@if(ENVIRONMENT_MAP) {
    let z = position_world_to_view(pbr.world_position.xyz).z;
    var ranges = clustering::unpack_clusterable_object_index_ranges(
        clustering::view_fragment_cluster_index(pbr.frag_coord.xy, z, pbr.is_orthographic));
    var i: LightingInput;
    i.diffuse_color = vec3(1.0);
    i.P = pbr.world_position.xyz;
    i.V = pbr.V;
    i.layers[LAYER_BASE].NdotV = 1.0;
    i.layers[LAYER_BASE].N = n;
    i.layers[LAYER_BASE].R = n;
    i.layers[LAYER_BASE].perceptual_roughness = 1.0;
    i.layers[LAYER_BASE].roughness = 1.0;
    i.F0_dielectric = vec3(1.0);
    i.F_ab = vec2(0.1);
    light += environment_map_light(&i, &ranges, false).diffuse * color;
}
    return light * view.exposure;
}

// How much of the sky a leaf sees, for light that passes it: one grey number, though Bevy tints the occlusion that it finds on the screen.
// Both ways to light a leaf ask here, so nothing changes where one takes over from the other.
fn seen_sky(pbr: PbrInput) -> f32 {
    // At the edge of a triangle four samples a pixel may carry it a little beyond.
    let seen = saturate(dot(pbr.diffuse_occlusion, vec3(1.0 / 3.0)));
    return select(seen, 1.0, seen > 0.97);
}

// Light of the sky that Bevy lets pass a leaf although other leaves hide that sky: take it away once.
fn hidden_sky_through_leaf(pbr: PbrInput) -> vec3<f32> {
    let hidden = 1.0 - seen_sky(pbr);
    if hidden <= 0.0 || pbr.material.diffuse_transmission <= 0.0 { return vec3(0.0); }
    return sky_through_leaf(pbr) * hidden;
}

// Is there a lamp near this place, or a window (a lamp that is a rectangle)?
fn lamp_near(pbr: PbrInput, z: f32) -> bool {
    let near = clustering::unpack_clusterable_object_index_ranges(
        clustering::view_fragment_cluster_index(pbr.frag_coord.xy, z, pbr.is_orthographic));
    // Points, spots and rectangles lie one after the other. WebGL 2 has no room for rectangles there and counts them for the whole view.
    return near.first_point_light_index_offset < near.first_reflection_probe_index_offset || lights.n_rect_lights > 0u;
}

// `apply_pbr_lighting` for thin leaves, with what Bevy leaves out: sky that other leaves hide does not pass a leaf either.
//
// To look at the sky once more and take that part away is right, but dear: grass has many pixels, and each look walks over all light probes.
// So Bevy gets a leaf that lets less light through and gives back as much as before. That dims the sky behind it as it should, and the
// sun too, which it should not. Sunlight needs no picture, so its missing part is worked out and added. A sun stands before a thin leaf or
// behind it, never both, so one look into its shadow map is enough. The light is the same as with the two dear looks, but for less than a
// thousandth of the even ambient light: Bevy adds a part to it that does not depend on the leaf's colour, and that part stays.
fn light_leaf(leaf: PbrInput) -> vec4<f32> {
    var pbr = leaf;
    let through = pbr.material.diffuse_transmission;
    let z = position_world_to_view(pbr.world_position.xyz).z;
    // The dear way near lamps, which may stand on any side and have shadows of their own, and for what mirrors in its own colour or is glass:
    // there the colour does more than give back light.
    var dear = lamp_near(pbr, z) || pbr.material.metallic > 0.0 || pbr.material.specular_transmission > 0.0;
@if(LIGHTMAP) {
    // Some suns are in the light map already.
    dear = true;
}
    var more = vec3(0.0);
    if dear { more = -hidden_sky_through_leaf(pbr); }
    if !dear && through > 0.0 {
        let seen = seen_sky(pbr);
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
// The far side of a leaf that faces us along `n`, as Bevy lights it.
fn far_side(leaf: PbrInput, at: vec3<f32>, n: vec3<f32>) -> LightingInput {
    var l: LightingInput;
    l.P = at;
    l.V = -leaf.V;
    l.diffuse_color = leaf.material.base_color.rgb * (1.0 - leaf.material.metallic) * (1.0 - leaf.material.specular_transmission) * leaf.material.diffuse_transmission;
    l.layers[LAYER_BASE].NdotV = 1.0;
    l.layers[LAYER_BASE].N = -n;
    l.layers[LAYER_BASE].perceptual_roughness = 1.0;
    l.layers[LAYER_BASE].roughness = 1.0;
    l.F_ab = vec2(0.1);
    return l;
}
// Sunlight through a leaf with its shadow, less what Bevy adds without a shadow and dimmed by `seen`. It takes the looks into shadow maps that
// Bevy need not do any more out of `flags`.
fn sun_through_leaf(leaf: PbrInput, z: f32, seen: f32, flags: ptr<function, u32>) -> vec3<f32> {
    const BOTH = MESH_FLAGS_SHADOW_RECEIVER_BIT | MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
    let shaded = (leaf.flags & BOTH) == BOTH;
    let back = leaf.world_position - vec4(leaf.world_normal * leaf.material.thickness, 0.0);
    var l = far_side(leaf, back.xyz, leaf.N);
    var sun = vec3(0.0);
    var before = false;
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let casts = (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u;
        let contact = (lights.directional_lights[i].flags & DIRECTIONAL_LIGHT_FLAGS_CONTACT_SHADOWS_ENABLED_BIT) != 0u;
        let to_sun = lights.directional_lights[i].direction_to_light;
        let front = dot(leaf.N, to_sun) > 0.0;
@if(STANDARD_MATERIAL_CLEARCOAT) {
        // A coat of varnish has a normal of its own.
        before = before || ((casts || contact) && dot(leaf.clearcoat_N, to_sun) > 0.0);
}
        if front { before = before || casts || contact; continue; }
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

// How much of its light a side facing `n` keeps, if the plant leaves the share `open.y` of the upper half free and `open.x` of the lower.
// Each half counts by how bright the engine says it is: `down` and `up` are what a surface facing straight down or up would get. Where that
// says nothing, under a black sky or in a colour that the sky lacks, both halves count alike: a light volume may shine there.
fn kept(open: vec2<f32>, n: vec3<f32>, down: vec3<f32>, up: vec3<f32>, own: vec3<f32>) -> vec3<f32> {
    let above = (up + 1e-20) * (0.5 + 0.5 * n.y);
    let below = (down + 1e-20) * (0.5 - 0.5 * n.y);
    // The leaf sum of `light_crown`, for each half.
    let hidden = vec2<f32>(1.0) - open;
    return (above * open.y / (1.0 - own * hidden.y) + below * open.x / (1.0 - own * hidden.x)) / (above + below);
}

// The true direction of the triangle at this pixel, on the side that we see. Call it where every pixel comes by: browsers insist.
fn card_normal(world: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let n = cross(dpdx(world), dpdy(world));
    return n * (select(-1.0, 1.0, dot(n, v) >= 0.0) / max(length(n), 1e-20));
}

// The near side of a leaf that faces us along `n`, dull and without gloss, as Bevy lights it.
fn near_side(leaf: PbrInput, n: vec3<f32>) -> LightingInput {
    var l: LightingInput;
    l.P = leaf.world_position.xyz;
    l.V = leaf.V;
    l.diffuse_color = leaf.material.base_color.rgb * (1.0 - leaf.material.metallic) * (1.0 - leaf.material.specular_transmission) * (1.0 - leaf.material.diffuse_transmission);
    l.layers[LAYER_BASE].NdotV = max(dot(n, leaf.V), 0.0001);
    l.layers[LAYER_BASE].N = n;
    l.layers[LAYER_BASE].R = reflect(-leaf.V, n);
    l.layers[LAYER_BASE].perceptual_roughness = leaf.material.perceptual_roughness;
    l.layers[LAYER_BASE].roughness = perceptualRoughnessToRoughness(leaf.material.perceptual_roughness);
    l.F_ab = vec2(0.1);
    return l;
}
// The same with its gloss. `n`: the direction, and how rough the leaf is from there.
fn glossy_side(leaf: PbrInput, n: vec4<f32>) -> LightingInput {
    var l = near_side(leaf, n.xyz);
    l.layers[LAYER_BASE].perceptual_roughness = n.w;
    l.layers[LAYER_BASE].roughness = perceptualRoughnessToRoughness(n.w);
    l.F0_dielectric = calculate_F0_dielectric(leaf.material.reflectance);
    l.F_ab = F_AB(n.w, l.layers[LAYER_BASE].NdotV);
    return l;
}
// A card shows many leaves, and in its normal map each leans its own way off the soft direction. This is the same lean off the card itself.
// `mesh`: the direction of the mesh here, `mapped`: with the normal map, `v`: to the eye.
fn leaned(card: vec3<f32>, mesh: vec3<f32>, mapped: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    // On the back of a card Bevy turns `mapped` round, but not the direction of the mesh.
    let soft = mesh * select(-1.0, 1.0, dot(mesh, mapped) >= 0.0);
    // The shortest turn that takes `soft` to `card`.
    let both = soft + card;
    let n = mapped - both * (dot(both, mapped) / max(1.0 + dot(soft, card), 0.01)) + card * (2.0 * dot(soft, mapped));
    let l = length(n);
    // No leaf that we see faces away.
    return select(card, n / max(l, 1e-5), l > 1e-3 && dot(n, v) > 0.02 * l);
}
// How much of a sun reaches the near side and the far side, as Bevy finds it.
fn sun_seen(pbr: PbrInput, i: u32, z: f32) -> vec2<f32> {
    if (pbr.flags & MESH_FLAGS_SHADOW_RECEIVER_BIT) == 0u { return vec2(1.0); }
    let flags = lights.directional_lights[i].flags;
    var seen = vec2(1.0);
    if (flags & DIRECTIONAL_LIGHT_FLAGS_SHADOWS_ENABLED_BIT) != 0u {
        seen.x = fetch_directional_shadow(i, pbr.world_position, pbr.world_normal, z, pbr.frag_coord.xy);
        // Without the push both sides look at the same place.
        if any(pbr.world_normal != vec3(0.0)) { seen.y = fetch_directional_shadow(i, pbr.world_position, -pbr.world_normal, z, pbr.frag_coord.xy); } else { seen.y = seen.x; }
        seen.x *= pbr.directional_shadow_factor;
    }
@if(CONTACT_SHADOWS && DEPTH_PREPASS) {
    if contact_shadows_settings.linear_steps > 0u && seen.x > 0.0 && (flags & DIRECTIONAL_LIGHT_FLAGS_CONTACT_SHADOWS_ENABLED_BIT) != 0u {
        seen.x *= calculate_contact_shadow(pbr.world_position.xyz, pbr.frag_coord.xy, lights.directional_lights[i].direction_to_light, contact_shadows_settings.linear_steps);
    }
}
    return seen;
}
// One sun on a leaf. It stands before the leaf or behind it, never both, and only before it does the leaf shine. `card`: the leaf's own
// direction. `shine`: the direction and roughness of its gloss. `seen`: how much of the sun reaches the near side and the far one.
// `clump`: this is a picture of many leaves, and some of them always face the sun.
fn sun_on_leaf(leaf: PbrInput, i: u32, card: vec3<f32>, shine: vec4<f32>, clump: bool, seen: vec2<f32>, diffuse: bool) -> vec3<f32> {
    let before = dot(card, lights.directional_lights[i].direction_to_light) > 0.0;
    var sum = vec3<f32>(0.0);
    if seen.x > 0.0 && (before || clump) {
        var gloss = glossy_side(leaf, shine);
        sum = directional_light(i, &gloss, false);
        if before {
            var dull = near_side(leaf, card);
            sum += directional_light(i, &dull, diffuse);
        }
        sum *= seen.x;
    }
    if seen.y > 0.0 && !before {
        var back = far_side(leaf, leaf.world_position.xyz, card);
        sum += directional_light(i, &back, diffuse) * seen.y;
    }
    return sum;
}
// Sunlight on the leaf of a crown, less what Bevy adds for it. A crown lends its leaves a soft direction, so that it looks round under the
// sky and in the gloss of the sky. But on which side of a leaf the sun stands, and how squarely, only its own card knows. With the soft one a
// leaf in low sun lost a fifth of its glow, a crown gave back up to a third more sun than it got, and leaves with the sun behind them had a
// grey sheen. Takes out of `flags` the looks into shadow maps that Bevy need not do any more.
fn sun_by_card(leaf: PbrInput, card: vec3<f32>, shine: vec4<f32>, clump: bool, z: f32, flags: ptr<function, u32>) -> vec3<f32> {
    var soft = glossy_side(leaf, vec4(leaf.N, leaf.material.perceptual_roughness));
    var soft_far = far_side(leaf, leaf.world_position.xyz, leaf.N);
    var sun = vec3(0.0);
    // Bevy's lamps need its flags. So near them its suns keep their looks too, and only the difference is added. Without lamps one look is
    // enough: Bevy takes every leaf for lit, and all of that goes out again.
    let lamps = lamp_near(leaf, z);
    if !lamps { *flags &= ~(MESH_FLAGS_SHADOW_RECEIVER_BIT | MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT); }
    for (var i = 0u; i < lights.n_directional_lights; i++) {
        let seen = sun_seen(leaf, i, z);
        let bevy = select(vec2(1.0), seen, lamps);
        sun += sun_on_leaf(leaf, i, card, shine, clump, seen, true) - directional_light(i, &soft, true) * bevy.x - directional_light(i, &soft_far, true) * bevy.y;
    }
    return sun;
}

// Light for a tree, near and far. `card`, `shine` and `clump`: for sunlight, as in `sun_on_leaf`.
// `sky`: the share of the lower half and of the upper one that the plant itself leaves open here, from its mesh or its picture. `leaf`: this is a leaf, not wood or
// stone. `in.diffuse_occlusion` is what the engine knows of everything around, a wall too. The darker of the two counts: both see the
// leaves close by. That is how Bevy treats every baked occlusion, and it is the same near and far.
fn light_crown(in: PbrInput, sky: vec2<f32>, leaf: bool, card: vec3<f32>, shine: vec4<f32>, clump: bool) -> vec4<f32> {
    var pbr = in;
    let open = saturate(sky);
    // Where the plant hides the sky stand leaves like this one. They bounce a part of their light and let a part through, together the
    // leaf's colour, and that comes on to this leaf, again and again: 1 + x + x² and so on. No more than the open sky gives, ever.
    // What hides the sky from wood is not wood, and a wall beside a leaf is no leaf, so neither gets this.
    let own = select(vec3(0.0), clamp(pbr.material.base_color.rgb, vec3(0.0), vec3(0.95)), leaf);
    let engine = pbr.diffuse_occlusion;
    let up = light_from(pbr, vec3<f32>(0.0, 1.0, 0.0), vec3(1.0));
    let down = light_from(pbr, vec3<f32>(0.0, -1.0, 0.0), vec3(1.0));
    pbr.diffuse_occlusion = min(engine, kept(open, pbr.N, down, up, own));
    pbr.specular_occlusion = min(pbr.specular_occlusion, mix(open.x, open.y, 0.5 + 0.5 * reflect(-pbr.V, pbr.N).y));
    // Sunlight through a leaf meets the engine's shadow map like all other sunlight.
    pbr.flags |= MESH_FLAGS_TRANSMITTED_SHADOW_RECEIVER_BIT;
    var more = vec3(0.0);
@if(!LIGHTMAP) {
    if leaf {
        var flags = pbr.flags;
        more = sun_by_card(pbr, card, shine, clump, position_world_to_view(pbr.world_position.xyz).z, &flags) * view.exposure;
        pbr.flags = flags;
    }
}
    let color = apply_pbr_lighting(pbr).rgb + more;
    // What a leaf lets through comes from its other side.
    pbr.diffuse_occlusion = min(engine, kept(open, -pbr.N, down, up, own));
    return vec4(max(color - sky_through_leaf(pbr) * (vec3(1.0) - pbr.diffuse_occlusion), vec3(0.0)), pbr.material.base_color.a);
}

// The leaves of a crown share its soft direction. `spread` is how far their true directions lie around it: see `hidden_spread`.
fn rougher(own: f32, spread: f32) -> f32 {
    // Bevy squares its roughness twice before spreads add up.
    return min(sqrt(sqrt(own * own * own * own + spread)), 1.0);
}

// Bevy looks for shadows a few texels off the surface, along `world_normal`, and uses that normal for nothing else. In a crown those few
// centimetres lead from a fleck of sun to the shadow of some other leaf: an oak in low sun lost a quarter of its light. So a leaf looks from
// where it is. Everything solid keeps the push, or it would shade itself in stripes.
fn unpushed(world_normal: vec3<f32>, leaf: bool) -> vec3<f32> {
    return select(world_normal, vec3<f32>(0.0), leaf);
}
