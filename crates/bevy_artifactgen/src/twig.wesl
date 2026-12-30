// The twigs of a bare birch. A twig is round, and its card is flat. The normal map makes it round towards the side where the card faces, so
// whole cards would be black or bright by chance. Here the half that one sees faces the one who looks, as on real wood.
import bevy_pbr::render::{
    pbr_functions::winding_corrected_front_facing,
    pbr_types::{PbrInput, STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT},
};

// The way a slanting twig runs is only near: the picture is not stretched alike both ways, and in the middle of a twig, where the map says nothing, it counts as upright.
// The normal to light this pixel with. Everything that is no bare twig keeps its own.
fn twig_normal(pbr: PbrInput, card_normal: vec3<f32>, tangent: vec3<f32>, is_front: bool) -> vec3<f32> {
    // Only bare twigs are drawn from both sides and let no light through at all.
    if (pbr.material.flags & STANDARD_MATERIAL_FLAGS_DOUBLE_SIDED_BIT) == 0u || pbr.material.diffuse_transmission > 0.0 { return pbr.N; }
    let card = normalize(card_normal);
    // Bevy turns the whole normal round on the back of a card.
    let mapped = select(-pbr.N, pbr.N, winding_corrected_front_facing(pbr.flags, is_front));
    let across = mapped - card * dot(mapped, card);
    // The picture keeps the rim at 0.9, see `draw` in `foliage/birch.rs`.
    let s = min(length(across) / 0.9, 0.98);
    let along = normalize(cross(card, select(tangent, across, s > 0.1)));
    let flat_eye = pbr.V - along * dot(pbr.V, along);
    // Whoever looks straight along the twig sees no side of it.
    if dot(flat_eye, flat_eye) < 1e-6 { return pbr.N; }
    let to_eye = normalize(flat_eye);
    let side = cross(along, to_eye);
    return normalize(side * select(s, -s, dot(side, across) < 0.0) + to_eye * sqrt(1.0 - s * s));
}
