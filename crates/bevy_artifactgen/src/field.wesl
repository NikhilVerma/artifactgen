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
    let seen = 1.0 - smoothstep(0.3, 1.2, d * d / (1500.0 * size));
    if seen <= 0.0 { return 0.0; }
    let q = p / size;
    let c = vec2<i32>(floor(q));
    let f = fract(q);
    let w = f * f * (3.0 - 2.0 * f);
    let n = mix(mix(spot(c, k, seed), spot(c + vec2(1, 0), k, seed), w.x), mix(spot(c + vec2(0, 1), k, seed), spot(c + vec2(1, 1), k, seed), w.x), w.y);
    return n * seen;
}
// x: dry and pale above 0, lush and dark below. y: tall above 0, short below. Both about -1 to 1. `d`: metres from the eye.
fn broad(p: vec2<f32>, d: f32, seed: u32) -> vec2<f32> {
    let a = patches(p, d, 5.0, 11u, seed);
    let b = patches(p, d, 13.0, 12u, seed);
    let c = patches(p, d, 40.0, 13u, seed);
    return vec2(0.5 * a + 0.6 * b + 0.6 * c, 0.8 * b - 0.7 * a);
}
// Where a kind of flower stands, 0 to 1: `artifactgen::cover::meadow::drift` has the same lines.
fn drift(p: vec2<f32>, kind: u32, seed: u32) -> f32 {
    let k = select(107u, 155u, kind == 1u);
    let long = vec2(0.94 * p.x + 0.34 * p.y, (0.94 * p.y - 0.34 * p.x) / 3.0);
    // Most of a meadow lies in no drift, so the first look decides for most plants.
    let wide = 0.7 * patches(p, 0.0, 23.0, k + 1u, seed);
    if wide <= -0.58 { return 0.0; }
    let here = smoothstep(0.12, 0.6, 0.7 * patches(long, 0.0, 6.0, k, seed) + wide);
    if here <= 0.0 { return 0.0; }
    return here * smoothstep(-0.05, 0.45, patches(p, 0.0, 1.7, k + 2u, seed) + 0.5 * patches(p, 0.0, 0.8, k + 3u, seed));
}
// Tufts and hollows of a far meadow, about -1 to 1. They are half a metre wide at 20 m and grow with distance, so one sees them as large
// everywhere. None close by, where one sees the plants themselves.
fn tufts(p: vec2<f32>, d: f32, seed: u32) -> f32 {
    let l = max(log2(max(d, 1.0) / 40.0), -1.0);
    let k = floor(l);
    return mix(patches(p, 0.0, exp2(k), 41u, seed), patches(p, 0.0, exp2(k + 1.0), 41u, seed), l - k) * smoothstep(12.0, 50.0, d);
}
// How one plant differs from the next. Groups of about a metre stand tall. Between them the same plants stay short and young and lie
// over, so there is a low layer and no bare floor.
struct Own {
    // Factors for height and width.
    tall: f32,
    wide: f32,
    // How far its tip hangs over, as a share of its height, x and z.
    bend: vec2<f32>,
    // Below 0 young and light, 0 grown, 1 straw.
    age: f32,
}
// `low`: how much wider the short ones are, which close the floor. `waves`: how much groups differ in height.
fn own(root: vec2<f32>, away: f32, one: f32, uneven: f32, seed: u32, low: f32, waves: f32) -> Own {
    let group = patches(root, away, 1.3, 21u, seed) + 0.8 * patches(root, away, 4.0, 22u, seed);
    let dry = patches(root, away, 3.5, 23u, seed);
    let a = fract(one * 61.7);
    let b = fract(one * 173.3);
    let c = fract(one * 317.9);
    let u = min(uneven / 0.6, 1.5);
    // Under and between the tall ones stand short ones, upright and wide enough to close the floor.
    // Far off they would be wider than tall, and look like fallen leaves.
    let short = min(u * smoothstep(0.5, 0.6, c + 0.15 * group * waves), 1.0) * (1.0 - smoothstep(25.0, 80.0, away));
    let way = 6.2832 * (0.5 * patches(root, away, 3.1, 24u, seed) + 0.35 * (b - 0.5));
    let straw = 0.8 * smoothstep(0.92, 1.0, a) + 0.35 * b * smoothstep(0.0, 0.9, dry);
    return Own((1.0 + u * (0.3 * waves * group + 0.25 * (a - 0.4))) * mix(1.0, 0.32 + 0.16 * b, short), 1.0 + low * short,
        vec2(cos(way), sin(way)) * u * (0.06 + 0.2 * b * b) * (1.0 - 0.6 * short), clamp(u * (straw * (1.0 - short) - 0.5 * max(group, 0.0)), -1.0, 1.0));
}
// Colour of leaves at this age, for a leaf of this colour: young ones are light and fresh, old ones pale and brown.
fn aged(leaf: vec3<f32>, age: f32) -> vec3<f32> {
    let bright = dot(leaf, vec3(0.2126, 0.7152, 0.0722));
    let young = leaf * vec3(1.0, 1.2, 0.9);
    return mix(mix(leaf * vec3(0.86, 1.0, 0.92), young, max(-age, 0.0)), bright * vec3(1.55, 1.15, 0.55), smoothstep(0.0, 0.9, age));
}
// What the patches do to a colour.
fn broad_tint(tone: f32, uneven: f32) -> vec3<f32> {
    return 1.0 + tone * uneven * vec3(0.6, 0.38, 0.3);
}
