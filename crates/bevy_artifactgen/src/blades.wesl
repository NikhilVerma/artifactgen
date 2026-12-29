// Where a meadow's blades stand and how wide they are. `artifactgen::cover::meadow::Laws` has the same few lines.
import bevy_pbr::render::{mesh_functions, mesh_view_bindings::view};
import bevy_render::utils::decompress_vertex_normal;
import bevy_artifactgen::wind::bend_at;
import bevy_artifactgen::field::{broad, own, tufts, spot, Own};

struct Laws {
    // near, fall, thin, full. A negative `near` draws blades right up to the eye
    a: vec4<f32>,
    // fade from, fade to, up to where all ranks stand, how uneven the meadow is
    b: vec4<f32>,
    // sun lost in the canopy: factor and power; 1 for plants that stand alone; seed of the broad patches
    c: vec4<f32>,
    // The rectangle of the density picture: corner, size.
    area: vec4<f32>,
    // x: metres between two heights in `height_map`, or 0 where the mesh stands on the ground already. y: how much a blade faces up, as the
    // field does that it is part of. z, w: `low` and `waves` of `own`.
    ground: vec4<f32>,
    // What the ground comes to from afar: colour and occlusion; roughness, light that passes, from where to where blades turn into it.
    far: vec4<f32>,
    matter: vec4<f32>,
    // From how many metres on fewer and wider blades stand, and how fast that goes. z, w: how much of the ground white and yellow heads cover
    // in a full drift.
    spare: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> laws: Laws;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var density_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var density_way: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var height_map: texture_2d<f32>;
// How much of a full drift stands round a place, white and yellow. A cell is 2 m wide. The map repeats, and holds what lies round the eye.
@group(constants::MATERIAL_BIND_GROUP) @binding(105) var bloom_map: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(106) var bloom_way: sampler;

// A corner as the mesh has it: 52 bytes. `blades_mesh` packs it.
struct Packed {
    @builtin(instance_index) instance_index: u32,
    @location(0) position: vec3<f32>,
    @location(1) normal: vec2<f32>,
    @location(2) uv: vec2<f32>,
    // Sky light, and the blade's rank.
    @location(3) share: vec2<f32>,
    // The way it grows wide, and how: `Blade::rank.w`.
    @location(4) spread: vec4<f32>,
    // The plant's rank, swings a second, and `Blade::aux.x`. The first is also a seed, the second is multiplied by hours, and the last has a
    // number in front of its point: so these stay whole.
    @location(5) marks: vec3<f32>,
    // Whole too: the height of the ground is read here, and a quarter of a millimetre already shows at the edges of blades.
    @location(6) root: vec2<f32>,
}
struct Blade {
    instance_index: u32,
    position: vec3<f32>,
    normal: vec3<f32>,
    uv: vec2<f32>,
    aux: vec2<f32>,
    spread: vec3<f32>,
    // Rank, the plant's rank, swings a second, and how it grows: 1 to its sides, 0.5 in every direction, less for large leaves.
    // Flowers that stand in drifts have 2 more for the first kind, 4 for the second. Their heads have 0.4.
    rank: vec4<f32>,
    // Where its plant is rooted, x and z.
    root: vec2<f32>,
}
fn opened(p: Packed) -> Blade {
    // Half a number turns 0.4 into 0.3999. It is an exponent, and says what is a head, so it goes back to the round number that it was. Only
    // within its own rounding: plants that stand alone have numbers of all kinds there, and keep them.
    let round_one = round(p.spread.w * 20.0) / 20.0;
    let grows = select(p.spread.w, round_one, abs(p.spread.w - round_one) < p.spread.w * 0.0005);
    return Blade(p.instance_index, p.position, decompress_vertex_normal(p.normal), p.uv, vec2(p.marks.z, p.share.x), p.spread.xyz,
        vec4(p.share.y, p.marks.x, p.marks.y, grows), p.root);
}
fn density_at(p: vec2<f32>) -> f32 {
    return textureSampleLevel(density_map, density_way, (p - laws.area.xy) / laws.area.zw, 0.0).r;
}
fn wider(d: f32) -> f32 {
    if d > laws.spare.x && laws.spare.y > 0.0 { return pow(d / laws.spare.x, laws.spare.y); }
    return 1.0;
}
// Is this a sun's shadow map? Its view has no perspective.
fn is_shade() -> bool {
    return laws.c.z < 0.5 && view.clip_from_view[3][3] == 1.0;
}
// The share of all ranks that stands at `d` metres. Shadows come from four in ten of them, each twice as wide.
fn share_at(d: f32) -> f32 {
    return min(pow(laws.b.z / max(d, 1e-3), laws.a.y), 1.0) / wider(d) * select(1.0, 0.4, is_shade());
}
fn width(d: f32, rank: f32) -> f32 {
    let near = abs(laws.a.x);
    let share = share_at(d);
    let here = select(1.0, smoothstep(near * 0.85, near * 1.15, d), laws.a.x > 0.0);
    return clamp((share - rank) / (0.2 * share), 0.0, 1.0) * pow(max(d / laws.a.w, 1.0), laws.a.z) * wider(d) * here;
}
// Heads of flowers: all stand up to 45 m, they keep their size and never get smaller than a pixel, and beyond 90 m the ground has their
// colour. `Laws::head` has the same lines.
fn heads_at(d: f32) -> f32 {
    return min(45.0 / max(d, 1e-3), 1.0);
}
fn head_width(d: f32, rank: f32) -> f32 {
    let share = heads_at(d);
    let near = abs(laws.a.x);
    return sqrt(clamp((share - rank) / (0.2 * share), 0.0, 1.0)) * mix(1.0, 1.2, smoothstep(4.0, 20.0, d)) * max(d / 55.0, 1.0)
        * select(1.0, smoothstep(near * 0.85, near * 1.15, d), laws.a.x > 0.0) * select(0.0, 1.0, d < 90.0);
}
// How much of its own colour a head still has. The rest is the field's.
fn head_strength(d: f32) -> f32 {
    return min(3025.0 / (d * d), 1.0) * (1.0 - smoothstep(65.0, 90.0, d));
}
// How much white and yellow the flowers give a blade of a field where one no longer sees them one by one. Heads get fewer from 45 m on and
// end at 90 m: what they lose, this gives back, so there is no line. `down`: how steeply one looks at it, 1 from above. A low look meets more
// heads.
fn bloom_at(root: vec2<f32>, d: f32, down: f32) -> vec2<f32> {
    if d < 40.0 || laws.ground.x == 0.0 || laws.spare.z + laws.spare.w <= 0.0 { return vec2(0.0); }
    // Heads stand in flecks, and a flat wash would look like frost. The mean of all flecks is 1.
    let c = vec2<i32>(floor(root / 0.7));
    let spots = 2.67 * smoothstep(vec2(0.0), vec2(0.5), vec2(spot(c, 51u, u32(laws.c.w)), spot(c, 52u, u32(laws.c.w))));
    if spots.x + spots.y <= 0.0 { return vec2(0.0); }
    let lost = 1.0 - min(45.0 / d, 1.0) * (1.0 - smoothstep(60.0, 90.0, d));
    // Further off a pixel holds many drifts, and sees their mean.
    let here = mix(textureSampleLevel(bloom_map, bloom_way, (root * 0.5 + 0.5) / vec2<f32>(textureDimensions(bloom_map)), 0.0).rg, vec2(0.12, 0.2), smoothstep(120.0, 240.0, d));
    return min(vec2(0.8, 4.0) * laws.spare.zw * lost * min(1.0 / max(down, 0.05), 10.0) * spots * here, vec2(0.35, 0.5));
}
fn grown(d: f32, density: f32, plant: f32) -> f32 {
    let stand = density * (1.0 - smoothstep(laws.b.x, laws.b.y, d));
    return clamp((stand * 1.15 - plant) / 0.15, 0.0, 1.0);
}
// Height of the ground, for pieces so large that they cannot lie on it as a plane. There are two maps in one picture: heights `ground.x` metres
// apart for the whole meadow, and below them heights 1 m apart round the eye. Both repeat.
fn height_in(p: vec2<f32>, step: f32, row: i32) -> f32 {
    let q = p / step;
    let c = vec2<i32>(floor(q));
    let f = fract(q);
    let last = vec2<i32>(textureDimensions(height_map)).xx - 1;
    let o = vec2(0, row * (last.x + 1));
    let a = mix(textureLoad(height_map, (c & last) + o, 0).r, textureLoad(height_map, ((c + vec2(1, 0)) & last) + o, 0).r, f.x);
    let b = mix(textureLoad(height_map, ((c + vec2(0, 1)) & last) + o, 0).r, textureLoad(height_map, ((c + vec2(1, 1)) & last) + o, 0).r, f.x);
    return mix(a, b, f.y);
}
fn height_at(p: vec2<f32>) -> f32 {
    let far = smoothstep(100.0, 118.0, distance(p, view.lod_view_world_position.xz));
    if far <= 0.0 { return height_in(p, 1.0, 1); }
    if far >= 1.0 { return height_in(p, laws.ground.x, 0); }
    return mix(height_in(p, 1.0, 1), height_in(p, laws.ground.x, 0), far);
}
// How far a blade has turned into the field it is part of: 0 close by, at most half. The half is a limit we chose by eye, and there is no light in
// it. The colour of the field is that of a whole deep layer, and the shadows and the occlusion among the blades already do a part of what
// the layer does. With all of it the middle distance is a dark, flat carpet. The clean way: take those two out by the same share as the colour
// of the layer comes in. Then this limit can go.
fn merged(d: f32) -> f32 {
    // In doublings of distance: so it is one long slope on the screen, and no hilltop shows a step.
    return 0.5 * smoothstep(log2(laws.matter.z), log2(laws.matter.w), log2(max(d, 1e-3)));
}
// The way the ground faces.
fn slope_at(p: vec2<f32>) -> vec3<f32> {
    if laws.ground.x == 0.0 { return vec3(0.0, 1.0, 0.0); }
    let e = laws.ground.x;
    return normalize(vec3(height_at(p - vec2(e, 0.0)) - height_at(p + vec2(e, 0.0)), 2.0 * e, height_at(p - vec2(0.0, e)) - height_at(p + vec2(0.0, e))));
}
fn root_of(v: Blade, m: mat4x4<f32>) -> vec3<f32> {
    let r = mesh_functions::mesh_position_local_to_world(m, vec4<f32>(v.root.x, 0.0, v.root.y, 1.0)).xyz;
    if laws.ground.x > 0.0 { return vec3<f32>(r.x, height_at(r.xz), r.z); }
    return r;
}
// As the plant itself, so all its blades agree. Real plants close to the eye don't have it, so it comes up behind them.
fn own_of(v: Blade, root: vec3<f32>, away: f32) -> Own {
    return own(root.xz, away, v.rank.y, laws.b.w * smoothstep(0.8, 1.6, away), u32(laws.c.w), laws.ground.z, laws.ground.w);
}
// How far a head leans to the south, on top of its own way.
const SOUTH: f32 = 0.3;
struct Stood { p: vec3<f32>, root: vec3<f32>, away: f32, density: f32, own: Own, broad: f32, tuft: f32 }
fn stand(v: Blade, m: mat4x4<f32>, back: f32) -> vec3<f32> {
    return stood(v, m, back).p;
}
// Three small numbers in one, the same on all corners of a plant: age, broad patches, tufts.
fn pack(s: Stood) -> f32 {
    let q = round(clamp(vec3(s.own.age * 0.5 + 0.5, s.broad * 0.25 + 0.5, s.tuft * 0.5 + 0.5), vec3(0.0), vec3(64.0 / 63.0, 1.0, 1.0)) * vec3(63.0, 127.0, 127.0));
    return q.x * 16384.0 + q.y * 128.0 + q.z;
}
fn unpack(x: f32) -> vec3<f32> {
    let k = u32(round(x));
    let q = vec3(f32(k >> 14u) / 63.0, f32((k >> 7u) & 127u) / 127.0, f32(k & 127u) / 127.0);
    return vec3(q.x * 2.0 - 1.0, q.y * 4.0 - 2.0, q.z * 2.0 - 1.0);
}
// `back` = 1 gives last frame.
fn stood(v: Blade, m: mat4x4<f32>, back: f32) -> Stood {
    let root = root_of(v, m);
    var foot = mesh_functions::mesh_position_local_to_world(m, vec4<f32>(v.position, 1.0)).xyz;
    if laws.ground.x > 0.0 { foot.y += root.y; }
    // The camera, also while a sun's shadow map is drawn: so a blade is as wide in its shadow as it is in the picture.
    let eye = view.lod_view_world_position;
    let away = distance(root, eye);
    var up = 0.0;
    var tall = 1.0;
    var mine = Own(1.0, 1.0, vec2(0.0), 0.0);
    let density = density_at(root.xz);
    let kind = floor(v.rank.w * 0.5);
    let grows = v.rank.w - 2.0 * kind;
    var tone = 0.0;
    var tuft = 0.0;
    // Most blades of a mesh are there for its nearest edge. Those that have no width here, up to their tips, need no more thought: all
    // their corners fall on one point.
    let gone = laws.c.z < 0.5 && (density <= 0.0 || v.rank.x >= select(share_at(max(distance(foot, eye) - 1.0, 0.0)), heads_at(max(distance(foot, eye) - 1.0, 0.0)), kind > 0.0 && abs(grows - 0.4) < 0.01));
    if gone { return Stood(root, root, away, density, mine, 0.0, 0.0); }
    if laws.b.w > 0.0 {
        mine = own_of(v, root, away);
        // Flowers of a drift all come up into the light. An age above 1 says head, and that keeps its colour.
        if kind > 0.0 { mine = Own(1.05, 1.0, mine.bend * 0.4, select(select(0.0, 0.42, abs(grows - 0.9) < 0.01), 1.0 + 2.0 / 63.0, abs(grows - 0.4) < 0.01)); }
        // Patches end sooner or later, so that far off the blades don't stop at one line.
        let b = broad(root.xz, away, u32(laws.c.w)) * laws.b.w;
        tone = b.x / max(laws.b.w, 1e-3);
        tuft = tufts(root.xz, away, u32(laws.c.w));
        up = grown(away * (1.0 + 0.5 * max(0.4 * laws.b.w - b.y, 0.0)), density, v.rank.y);
        // The last ones sink into the ground's grain.
        tall = (1.0 + 0.6 * b.y) * (1.0 + laws.b.w * tuft) * mine.tall * mix(1.0, 0.25, smoothstep(laws.b.y * 0.6, laws.b.y, away));
    } else {
        up = grown(away, density, v.rank.y);
    }
    // In a meadow each blade counts for itself.
    var d = distance(foot, eye);
    var rank = v.rank.x;
    // A plant that stands alone counts as one, from its root and over its size: so whoever picks its mesh knows which blades stand. Its
    // tag brings its own share of a rank, so that not all of a kind lose the same blade at once.
    if laws.c.z > 0.5 {
        d = away / length(m[1].xyz);
        rank += bitcast<f32>(mesh_functions::get_tag(v.instance_index));
    }
    let shade = select(1.0, 2.0, is_shade());
    let low = vec3<f32>(v.position.x, v.position.y * mix(0.4, 1.0, up) * tall, v.position.z);
    let head = kind > 0.0 && abs(grows - 0.4) < 0.01;
    var p = mesh_functions::mesh_position_local_to_world(m, vec4<f32>(low, 1.0)).xyz;
    var off = (m * vec4<f32>(v.spread * up * select(pow(width(d, rank), grows) * mine.wide * shade, head_width(d, rank), head), 0.0)).xyz;
    // Flowers look to the south, +z, a little.
    if head { off.y -= SOUTH * off.z; }
    p += off;
    if laws.ground.x > 0.0 { p.y += root.y; }
    if laws.b.w > 0.0 {
        // It hangs over further up more than below, and keeps its length.
        let h = max(p.y - root.y, 0.0);
        let far = h * h / (h + 0.15);
        let over = mine.bend * far;
        p = vec3<f32>(p.x + over.x, p.y - 0.5 * dot(over, over) / max(h, 0.02), p.z + over.y);
    }
    return Stood(bend_at(p, v.aux.x, back, v.rank.z), root, away, density, mine, tone, tuft);
}
