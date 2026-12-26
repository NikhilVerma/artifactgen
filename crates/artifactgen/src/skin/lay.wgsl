// Lays one artifactgen tile over a large surface without a grid. `size` and `rule` come from `Laying::uniform`.
// Read colour, normal and orm at every tap with a weight, with textureSampleGrad and the slopes of at / size.xy, since uv jumps
// at the borders. Then blend them with lay_meet(weights, the red of orm at each tap).
struct LayTap { uv: vec2<f32>, weight: f32 }
struct LaySplit { own: i32, other: i32, weight: f32 }

fn lay_hash(a: i32, b: i32, c: i32) -> f32 {
    var x = (u32(a) * 0x8da6b343u) ^ (u32(b) * 0xd8163841u) ^ (u32(c) * 0xcb1ab31fu);
    x ^= x >> 16u;
    x *= 0x7feb352du;
    x ^= x >> 15u;
    x *= 0x846ca68bu;
    x ^= x >> 16u;
    return f32(x >> 8u) / 16777216.0;
}
fn lay_edge(i: i32, len: f32, blend: f32, salt: i32) -> f32 {
    return (f32(i) + select(0.0, 0.6 * (lay_hash(i, salt, 1) - 0.5), blend > 0.0)) * len;
}
fn lay_split(x: f32, len: f32, blend: f32, salt: i32) -> LaySplit {
    var i = i32(floor(x / len));
    if x < lay_edge(i, len, blend, salt) { i -= 1; } else if x >= lay_edge(i + 1, len, blend, salt) { i += 1; }
    let a = x - lay_edge(i, len, blend, salt);
    let b = lay_edge(i + 1, len, blend, salt) - x;
    return LaySplit(i, select(i + 1, i - 1, a < b), select(0.0, 0.5 * max(1.0 - min(a, b) / max(blend, 1e-6), 0.0), blend > 0.0));
}
fn lay_along(row: i32, piece: i32, width: f32, stone: f32) -> f32 {
    let x = lay_hash(row, piece, 3) * width;
    if stone > 0.0 { return floor(x / stone) * stone; }
    return x;
}
fn lay_jag(x: f32) -> f32 {
    let a = x * 6.2831853;
    return 0.5 * sin(a) + 0.4 * sin(a * 3.0 + 1.0) + 0.3 * sin(a * 5.0 + 2.0);
}
// `at`: metres along the surface and down it.
fn lay_taps(at: vec2<f32>, size: vec4<f32>, rule: vec4<f32>) -> array<LayTap, 4> {
    let free = size.w > 0.0;
    let p = at + vec2(0.0, select(0.0, rule.w, free) * (sin(at.x * 0.11) + 0.6 * sin(at.x * 0.27 + at.y * 0.05 + 1.7)));
    let rag = vec2(sin(p.y * 1.9) + 0.6 * sin(p.y * 4.7 + p.x), sin(p.x * 1.3) + 0.6 * sin(p.x * 3.7 + p.y)) * rule.z;
    var rise = 0.0;
    var side = 0.0;
    if !free && rule.w > 0.0 {
        rise = rule.w * lay_jag(p.x / rule.y);
        side = rule.w * lay_jag(-p.y / size.z);
    }
    let row = lay_split(p.y + rag.y + rise, size.z, rule.z, 0);
    let rows = vec2<i32>(row.own, row.other);
    let row_weight = vec2(1.0 - row.weight, row.weight);
    var out: array<LayTap, 4>;
    for (var k = 0; k < 2; k++) {
        let end = i32(floor((p.x - side + lay_along(rows[k], 0, size.x, rule.y)) / size.x));
        var col = LaySplit(end, end, 0.0);
        if free { col = lay_split(p.x + rag.x, size.w, rule.z, rows[k] * 7 + 3); }
        let cols = vec2<i32>(col.own, col.other);
        let col_weight = vec2(1.0 - col.weight, col.weight);
        for (var j = 0; j < 2; j++) {
            var shift = vec2(lay_along(rows[k], select(0, cols[j], free), size.x, rule.y), lay_hash(rows[k], select(cols[j], 0, free), 4) * size.y);
            if !free { shift.y = floor(shift.y / rule.x) * rule.x; }
            out[k * 2 + j] = LayTap((p + shift) / size.xy, row_weight[k] * col_weight[j]);
        }
    }
    return out;
}
fn lay_meet(weight: vec4<f32>, open: vec4<f32>) -> vec4<f32> {
    let h = select(vec4(0.0), weight + 0.5 * open * min(weight, vec4(0.25)) * 4.0, weight > vec4(0.0));
    let w = max(h - (max(max(h.x, h.y), max(h.z, h.w)) - 0.12), vec4(0.0));
    return w / dot(w, vec4(1.0));
}
