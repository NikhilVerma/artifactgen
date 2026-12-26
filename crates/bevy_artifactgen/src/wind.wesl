struct Wind {
    // xy: direction, z: strength, w: time in seconds.
    now: vec4<f32>,
    // x: time one frame ago.
    before: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> wind: Wind;

fn gust(p: vec2<f32>, t: f32) -> f32 {
    let q = dot(p, wind.now.xy);
    let c = dot(p, vec2<f32>(-wind.now.y, wind.now.x));
    return 0.55 + 0.30 * sin(q * 1.3 - t * 1.7 + sin(c * 0.9) * 1.4) + 0.15 * sin(q * 5.1 + c * 2.3 - t * 4.3);
}
// `sway` is how far this point moves in full wind, in metres. `back` = 1 gives last frame, for motion vectors.
fn bend(p: vec3<f32>, sway: f32, back: f32) -> vec3<f32> {
    let t = mix(wind.now.w, wind.before.x, back);
    let g = gust(p.xz, t) * wind.now.z;
    let flutter = sin(t * 11.0 + p.x * 41.0 + p.z * 37.0) * 0.12 * wind.now.z;
    let push = wind.now.xy * g * sway + vec2<f32>(-wind.now.y, wind.now.x) * flutter * sway;
    // Bending keeps the stem's length, so the tip also drops.
    return p + vec3<f32>(push.x, -0.35 * g * g * sway, push.y);
}
