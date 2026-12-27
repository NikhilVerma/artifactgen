// Lays one artifactgen tile over a large surface without a grid. `size` and `rule` come from `Laying::uniform`.
// Read colour, normal and orm at every tap with a weight, with textureSampleGrad and the slopes of lay_place(..).xy / size.xy,
// since uv jumps at the borders. Then blend them with lay_meet(weights, the red of orm at each tap).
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
    var i = i32(clamp(floor(x / len), -1e9, 1e9));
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
// The place in the bent bands (xy), and how much its depth changes for a metre along the surface and a metre down it (zw).
fn lay_place(at: vec2<f32>, size: vec4<f32>, rule: vec4<f32>) -> vec4<f32> {
    if size.w <= 0.0 { return vec4(at, 0.0, 0.0); }
    let a = at.x * 0.11;
    let b = at.x * 0.27 + at.y * 0.05 + 1.7;
    return vec4(at.x, at.y + rule.w * (sin(a) + 0.6 * sin(b)), rule.w * (0.11 * cos(a) + 0.162 * cos(b)), rule.w * 0.03 * cos(b));
}
// `at`: metres along the surface and down it.
fn lay_taps(at: vec2<f32>, size: vec4<f32>, rule: vec4<f32>) -> array<LayTap, 4> {
    let free = size.w > 0.0;
    let p = lay_place(at, size, rule).xy;
    // Metres along the bands and across them. Steep beds, such as slate, have steep bands.
    let tilt = select(0.0, rule.y, free);
    let q = vec2(p.x + tilt * p.y, p.y - tilt * p.x) / sqrt(1.0 + tilt * tilt);
    let rag = vec2(sin(q.y * 1.9) + 0.6 * sin(q.y * 4.7 + q.x), sin(q.x * 1.3) + 0.6 * sin(q.x * 3.7 + q.y)) * rule.z;
    var rise = 0.0;
    var side = 0.0;
    if !free && rule.w > 0.0 {
        rise = rule.w * lay_jag(p.x / rule.y);
        side = rule.w * lay_jag(-p.y / size.z);
    } else if !free && rule.y > 0.0 {
        let course = floor(-p.y / size.z * 2.0);
        side = rule.y * 0.5 * (course - 2.0 * floor(course * 0.5));
    }
    let row = lay_split(q.y + rag.y + rise, size.z, rule.z, 0);
    let rows = vec2<i32>(row.own, row.other);
    let row_weight = vec2(1.0 - row.weight, row.weight);
    var out: array<LayTap, 4>;
    for (var k = 0; k < 2; k++) {
        let end = i32(clamp(floor((p.x - side + lay_along(rows[k], 0, size.x, rule.y)) / size.x), -1e9, 1e9));
        var col = LaySplit(end, end, 0.0);
        // Steep rock splits lengthwise, so there a piece ends in a long point and not in a cut across.
        let lean = select(0.0, 5.0 - 10.0 * f32(rows[k] & 1), tilt > 0.0);
        if free { col = lay_split(q.x + rag.x + lean * q.y, size.w, rule.z * sqrt(1.0 + lean * lean), rows[k] * 7 + 3); }
        let cols = vec2<i32>(col.own, col.other);
        let col_weight = vec2(1.0 - col.weight, col.weight);
        for (var j = 0; j < 2; j++) {
            var shift = vec2(lay_along(rows[k], select(0, cols[j], free), size.x, select(rule.y, 0.0, free)), lay_hash(rows[k], 0, 4) * size.y);
            shift.y += tilt * shift.x;
            // Without a bond `rule.x` is how far each piece may move on its own.
            if free { shift.y += rule.x * lay_hash(rows[k], cols[j], 6); }
            if !free {
                let all = i32(round(size.y / rule.x));
                let stride = 1 + i32(lay_hash(rows[k], 0, 5) * f32(all - 1));
                let turn = ((cols[j] % all) + all) % all;
                shift.y = f32((i32(shift.y / rule.x) + turn * stride) % all) * rule.x;
            }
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
// Moss on the laid surface: linear colour, and how much there is. `damp`: blue of the wide layer's orm. `hold`: blue of the near tile's,
// blended like the rest. `px`: metres that a pixel covers.
fn lay_moss(damp: f32, hold: f32, px: f32) -> vec4<f32> {
    let soft = 0.10 + 0.32 * min(px / 0.06, 1.0);
    let much = smoothstep(-soft, soft, 1.15 * damp + 0.6 * hold - 1.0) * smoothstep(0.02, 0.12, damp);
    let green = mix(vec3(0.016, 0.022, 0.006), vec3(0.100, 0.115, 0.028), smoothstep(0.10, 1.0, hold));
    return vec4(mix(vec3(0.155, 0.120, 0.045), green, 0.35 + 0.65 * much), much);
}
