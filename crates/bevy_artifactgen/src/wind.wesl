struct Wind {
    // xy: direction, z: strength, w: time in seconds.
    now: vec4<f32>,
    // x: time one frame ago, y: swings per second of this kind of plant, z: how far leaves spread round their soft direction, for gloss.
    before: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: Wind;

// Gusts are metres long and travel with the wind, so a whole patch leans together, then the next. Between them it is nearly calm.
fn gust(p: vec2<f32>, t: f32) -> f32 {
    let q = dot(p, wind.now.xy);
    let c = dot(p, vec2<f32>(-wind.now.y, wind.now.x));
    let long = sin(q * 0.55 - t * 1.3 + 1.2 * sin(c * 0.4 + t * 0.17));
    let short = sin(q * 1.4 + c * 0.7 - t * 3.1);
    let lull = sin(t * 0.29 + q * 0.05);
    return 0.12 + 0.88 * smoothstep(-0.8, 1.5, 0.75 * long + 0.25 * short + 0.5 * lull);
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
    let t = mix(wind.now.w, wind.before.x, back);
    let own = fract(strand * 0.618);
    let g = gust(p.xz, t);
    // The wind pushes a stem over, and the stem springs around that lean at its own speed.
    let w = 6.2832 * swings * (0.8 + 0.4 * own);
    let at = strand * 2.4 + dot(p.xz, vec2<f32>(1.9, 1.3));
    // It dies down and starts again, since air pushes unevenly. A steady swing looks like a pendulum.
    let burst = 0.5 + 0.5 * sin(t * (0.7 + 0.5 * own) + at * 3.1);
    let spring = sin(t * w + at) * (0.02 + 0.13 * g * burst * burst);
    let across = sin(t * w * 0.87 + at * 1.7) * (0.01 + 0.07 * g * burst);
    // The further a stem leans, the less wind it catches.
    let push = wind.now.z * (g * (0.8 + 0.4 * own) + spring);
    let lean = push / (1.0 + 0.35 * abs(push));
    let d = wind.now.xy * lean + vec2<f32>(-wind.now.y, wind.now.x) * across * wind.now.z;
    // A stem keeps its length, so a leaning tip also drops.
    return p + vec3<f32>(d.x, -0.2 * dot(d, d), d.y) * give;
}

// Bevy fades one level of detail into the next: 0 to 16 on the way out, -16 to 0 on the way in. In the sun's shadow map two half trees would
// both shade both, and the crown would dip dark. So there the one casts up to the middle and the other from there on.
fn one_caster(fade: i32) -> i32 {
    return select(16, 0, fade >= -8 && fade < 8);
}
