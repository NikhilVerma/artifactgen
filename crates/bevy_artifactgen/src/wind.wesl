// Time comes from Bevy's own clock, which every pass of a frame shares: the picture, the depth pass and each shadow map. So a material only
// changes when the wind does. The depth and shadow passes bind the clock but Bevy's shader module for them does not name it.
@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@if(!PREPASS_PIPELINE)
import bevy_pbr::render::mesh_view_bindings::globals;

@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

struct Wind {
    // xy: direction, z: strength. w is free: it held the time.
    now: vec4<f32>,
    // x is free: it held the time one frame ago. y: swings per second of this kind of plant, z: how far leaves spread round their soft
    // direction, for gloss, w: on a far picture how far it casts nearer to the sun, or -1 less that where its leaves keep the soft direction.
    before: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: Wind;
// Seconds, wrapped after an hour as Bevy does it. `back` = 1 gives last frame's, for motion vectors.
fn clock(back: f32) -> f32 { return globals.time - back * globals.delta_time; }

// Gusts are metres long and travel with the wind, so a whole patch leans together, then the next. Between them it is nearly calm.
// 0 in a lull and 1 in the middle of a gust.
fn gust(p: vec2<f32>, t: f32) -> f32 {
    let q = dot(p, wind.now.xy);
    let c = dot(p, vec2<f32>(-wind.now.y, wind.now.x));
    let long = sin(q * 0.55 - t * 1.3 + 1.2 * sin(c * 0.4 + t * 0.17));
    let short = sin(q * 1.4 + c * 0.7 - t * 3.1);
    let lull = sin(t * 0.29 + q * 0.05);
    return smoothstep(-0.8, 1.5, 0.75 * long + 0.25 * short + 0.5 * lull);
}
// `part`: its fraction is how far this point moves in full wind, in metres. Its whole part names the blade or stem.
// Time and place only ever set one lean for the whole stem. How that spreads from root to tip is in the mesh, so nothing ripples.
// `back` = 1 gives last frame, for motion vectors.
fn bend(p: vec3<f32>, part: f32, back: f32) -> vec3<f32> {
    return bend_at(p, part, back, wind.before.y);
}
// `swings`: how many times a second this plant swings by itself.
fn bend_at(p: vec3<f32>, part: f32, back: f32, swings: f32) -> vec3<f32> {
    let strand = floor(part);
    let give = part - strand;
    if give <= 0.0 || wind.now.z <= 0.0 { return p; }
    return p + moved(leaning(p.xz, strand, clock(back), GRASS, swings).d, give);
}
const SWING = vec2<f32>(1.9, 1.3);
const GRASS = vec3<f32>(1.0, 0.12, 0.88);
struct Lean { d: vec2<f32>, gust: f32 }
// How a stem leans that asks the wind at the place `q` on the ground.
// `gusts`: how fast they come and go, how much of the wind is left in a lull, and how much a gust brings.
fn leaning(q: vec2<f32>, strand: f32, t: f32, gusts: vec3<f32>, swings: f32) -> Lean {
    let own = fract(strand * 0.618);
    let g = gusts.y + gusts.z * gust(q, t * gusts.x);
    // The wind pushes a stem over, and the stem springs around that lean at its own speed.
    let w = 6.2832 * swings * (0.8 + 0.4 * own);
    let at = strand * 2.4 + dot(q, SWING);
    // It dies down and starts again, since air pushes unevenly. A steady swing looks like a pendulum.
    let burst = 0.5 + 0.5 * sin(t * (0.7 + 0.5 * own) + at * 3.1);
    let spring = sin(t * w + at) * (0.02 + 0.13 * g * burst * burst);
    let across = sin(t * w * 0.87 + at * 1.7) * (0.01 + 0.07 * g * burst);
    // The further a stem leans, the less wind it catches.
    let push = wind.now.z * (g * (0.8 + 0.4 * own) + spring);
    let lean = push / (1.0 + 0.35 * abs(push));
    return Lean(wind.now.xy * lean + vec2<f32>(-wind.now.y, wind.now.x) * across * wind.now.z, g);
}
// A stem keeps its length, so a leaning tip also drops.
fn moved(d: vec2<f32>, give: f32) -> vec3<f32> { return vec3<f32>(d.x, -0.2 * dot(d, d), d.y) * give; }

// How many swings run over the height of a tree at one time. Between two rings its wood is straight, so where the rings swing out of step a twig in the
// middle comes off its branch: with a wave as short as in grass, up to seven on a tall tree, by several pixels. With less than one it stays, and the limbs still
// move apart. Gusts don't shrink with the tree, so a small one sways more as one: no wave of the main
// sway is shorter than this, in metres. The swing across and the bursts are shorter, 7 m and 3.9 m at the least.
const WAVES = 0.75;
const SHORTEST = 12.0;
// With the pace of grass a gust would run along the longer wave at some 14 m a second, even in a light breeze, and the whole crown would swell at once.
// A gust also reaches the whole crown, so it is lower than in grass, or the tree is restless.
const CROWN = vec3<f32>(0.4, 0.15, 0.6);
// For all parts of a tree, near and far. `half_tall` is half its height before scaling. 0 means it is no tree, and it bends like any plant.
// On a tree the whole part of `part` is no stem: it says how far a leaf flutters here on top, in millimetres of full wind. It is 0 where a
// spray hangs and where another one hangs on it, so nothing comes off.
fn tree_at(p: vec3<f32>, part: f32, back: f32, half_tall: f32, world_from_local: mat4x4<f32>) -> vec3<f32> {
    if half_tall <= 0.0 { return bend(p, part, back); }
    if part <= 0.0 || wind.now.z <= 0.0 { return p; }
    let much = floor(part);
    let foot = world_from_local[3].xz;
    let t = clock(back);
    let wave = max(2.0 * half_tall * length(world_from_local[1].xyz) / WAVES, SHORTEST);
    // The wave of grass, stretched to that length.
    let l = leaning(foot + (p.xz - foot) * min(6.2832 / (length(SWING) * max(wave, 1e-3)), 1.0), 0.0, t, CROWN, wind.before.y);
    let q = p + moved(l.d, part - much);
    if much <= 0.0 { return q; }
    let at = dot(p, vec3<f32>(2.1, 1.7, 2.6));
    let turn = (sin(t * 3.1 + at) + 0.4 * sin(t * 5.0 + at * 1.6)) * 0.7;
    return q + vec3<f32>(wind.now.x * 0.5, 0.8, wind.now.y * 0.5) * (much * 0.001 * min(wind.now.z, 1.5) * (0.35 + 0.65 * l.gust) * turn);
}
