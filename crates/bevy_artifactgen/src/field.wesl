// The broad patches of a meadow, several metres wide: `artifactgen::cover::meadow::broad` has the same lines. Blades and ground ask
// here, so both are dry, dark or tall in the same places.
fn hash(a: u32) -> u32 {
    var x = a;
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    return x ^ (x >> 16u);
}
fn spot(c: vec2<i32>, k: u32, seed: u32) -> f32 {
    let u = bitcast<vec2<u32>>(c);
    return f32(hash((u.x * 0x8da6b343u) ^ (u.y * 0xd8163841u) ^ (k * 0xcb1ab31fu) ^ (seed * 0x9e3779b9u)) >> 8u) / 8388608.0 - 1.0;
}
// Noise with patches of `size` metres. It goes where one pixel far off would see several patches at once.
fn patches(p: vec2<f32>, d: f32, size: f32, k: u32, seed: u32) -> f32 {
    let q = p / size;
    let c = vec2<i32>(floor(q));
    let f = fract(q);
    let w = f * f * (3.0 - 2.0 * f);
    let n = mix(mix(spot(c, k, seed), spot(c + vec2(1, 0), k, seed), w.x), mix(spot(c + vec2(0, 1), k, seed), spot(c + vec2(1, 1), k, seed), w.x), w.y);
    return n * (1.0 - smoothstep(0.3, 1.2, d * d / (1500.0 * size)));
}
// x: dry and pale above 0, lush and dark below. y: tall above 0, short below. Both about -1 to 1. `d`: metres from the eye.
fn broad(p: vec2<f32>, d: f32, seed: u32) -> vec2<f32> {
    let a = patches(p, d, 5.0, 11u, seed);
    let b = patches(p, d, 13.0, 12u, seed);
    let c = patches(p, d, 40.0, 13u, seed);
    return vec2(0.5 * a + 0.6 * b + 0.6 * c, 0.8 * b - 0.7 * a);
}
// What the patches do to a colour.
fn broad_tint(tone: f32, uneven: f32) -> vec3<f32> {
    return 1.0 + tone * uneven * vec3(0.6, 0.38, 0.3);
}
