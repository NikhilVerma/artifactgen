//! One leader sets lateral buds as it extends. Young shoots reach up.
//! The heavy wood holds its arch while the new slender tips bend down.
use super::*;

fn add(nodes: &mut Vec<Node>, up: usize, p: Vec3) -> usize {
    let at = nodes.len();
    nodes.push(Node {
        p,
        up,
        r: 0.,
        torn: false,
        dead: 0.,
    });
    at
}

fn heading(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0., angle.sin())
}

fn shoot(nodes: &mut Vec<Node>, from: usize, angle: f32, length: f32, old: f32, rng: &mut Rng) {
    let dir = heading(angle);
    let bend = old * rng.range(0.71, 1.18);
    let mut i = from;
    let mut fork = from;
    let mut a = rng.range(0.24, 0.99);
    let steps = 3;
    let sideways = heading(angle + 1.57);
    let curve = rng.range(-0.3, 0.3);
    for s in 0..steps {
        let t = (s as f32 + 0.5) / steps as f32;
        a += rng.range(-0.16, 0.16);
        let pitch = lerp(a, -1.50, (bend * smoothstep(-0.09, 0.78, t)).min(1.));
        let d = dir * pitch.cos()
            + Vec3::Y * pitch.sin()
            + sideways * (curve * t + rng.range(-0.09, 0.09));
        i = add(nodes, i, nodes[i].p + d * (length / steps as f32));
        if s == 0 {
            fork = i;
        }
    }
    // The side bud turns out of the plane of the arch. Keep it even
    // in winter. A clump of fine tips hangs from each older shoot.
    {
        let sign = if rng.chance(0.5) { 1. } else { -1. };
        let reach = length * rng.range(0.24, 0.47);
        let axis = heading(angle + sign * rng.range(0.52, 1.35));
        let q = nodes[fork].p + (axis + Vec3::Y * (rng.range(0.12, 0.88) - bend)) * reach;
        let j = add(nodes, fork, q);
        let d = axis * (1. - bend * 0.73) + Vec3::Y * (0.57 - 1.67 * bend);
        add(nodes, j, q + d * reach);
    }
}

// Each arm and each side bud has its own stream. Extra growth at one
// tip must not change the position or fate of any other bud.
fn arm(
    nodes: &mut Vec<Node>,
    root: usize,
    key: u64,
    azimuth: f32,
    elapsed: f32,
    old: f32,
    fork: f32,
    small: bool,
) {
    let mut r = Rng::new(key);
    let angle = azimuth + r.range(-0.14, 0.14);
    let divergence = r.range(0.62, 0.89) - 0.34 * fork;
    let turn = r.range(-0.43, 0.43);
    let growth = 1. - (-elapsed / 11.).exp();
    let span = if small { 8.9 } else { 12.5 + 5.1 * fork };
    let length = growth * span * r.range(0.96, 1.12);
    let arch = lerp(r.range(0.82, 1.46), 0.48, fork);
    let steps = if small { 6 } else { 9 };
    let mut path = vec![root];
    let mut at = root;
    for s in 0..steps {
        let t = (s as f32 + 0.5) / steps as f32;
        let tilt = divergence + arch * t * t * growth + r.range(-0.29, 0.29) * t;
        let d =
            heading(angle + turn * t + r.range(-0.31, 0.31)) * tilt.sin() + Vec3::Y * tilt.cos();
        at = add(nodes, at, nodes[at].p + d * length / steps as f32);
        path.push(at);
    }
    let vigour = (length * 0.44).min(4.25);
    let hanging = (0.48 + 0.62 * old) * smoothstep(0.2, 2.8, elapsed);
    shoot(
        nodes,
        at,
        angle + turn,
        vigour * r.range(0.5, 1.1),
        hanging,
        &mut r,
    );
    // Alternate banks along the arm. Every side arm carries four pairs
    // of wands, with the inboard pair starting well before the apex.
    let count = if small { 2 } else { 4 + r.int(2) };
    let bank = if r.chance(0.5) { 1. } else { -1. };
    for k in 0..count {
        let j = 2 + k * (steps - 2) / count;
        let mut b = Rng::new(key ^ (j as u64 * 0xa124ce5));
        let side = if k % 2 == 0 { bank } else { -bank };
        let t = j as f32 / steps as f32;
        let bearing = angle + turn * t + side * b.range(0.87, 1.96);
        let reach = length * b.range(0.53, 0.93) * (1.17 - 0.58 * t);
        let up = b.range(0.42, 1.20) - t * growth * 0.29;
        let bow = b.range(0.79, 1.61) * growth;
        let mut twig = path[j];
        for s in 0..4 {
            let pitch = up - bow * (s as f32 / 3.).powi(2) + b.range(-0.19, 0.19);
            let dir = heading(bearing + b.range(-0.43, 0.43)) * pitch.cos() + Vec3::Y * pitch.sin();
            twig = add(nodes, twig, nodes[twig].p + dir * reach * 0.25);
            if !small || s % 2 == 1 || (old < 0.8 && s == 2) {
                let a = bearing + side * [-1.32, 1.16, -0.88, 0.][s];
                let len = vigour * b.range(0.54, 1.13);
                shoot(
                    nodes,
                    twig,
                    a,
                    len,
                    hanging,
                    &mut Rng::new(key ^ (j as u64 * 1337 + s as u64)),
                );
            }
        }
    }
}

fn division(seed: u32) -> usize {
    17 + 3 * Rng::new(seed as u64 ^ 0x4a2d).int(2)
}

pub(super) fn taper(
    nodes: &mut [Node],
    stem: usize,
    p: &TreeParams,
    load: &[f32],
    kids: &[Vec<usize>],
) {
    let split = division(p.seed);
    let share = smoothstep(21., 26., stem as f32 - 1.);
    let base = nodes[0].r;
    let top = nodes[stem - 1].p.y;
    for i in 1..nodes.len() {
        let j = nodes[i].up;
        if i < stem {
            let remaining = 1. - nodes[i].p.y / top;
            let divided = if i > split { 1. - 0.28 * share } else { 1. };
            nodes[i].r = (base * remaining * divided).max(base * 0.018);
        } else {
            let collar = if j == split { 0.65 * share } else { 0. };
            let scale = if kids[i].is_empty() {
                0.60
            } else if load[i] == 1. {
                1.38
            } else {
                1.72
            };
            nodes[i].r = (nodes[i].r * scale).clamp(
                nodes[j].r * collar,
                nodes[j].r * if j < stem { 0.66 } else { 0.98 },
            );
        }
    }
}

pub(super) fn grow(p: &TreeParams) -> Vec<Node> {
    // Time in leader extensions, independent of the final world scale.
    let years = p
        .age
        .filter(|v| v.is_finite())
        .unwrap_or_else(|| ((p.height - 6.) / 14.).clamp(0., 1.))
        .clamp(0., 1.);
    let time = 10. + years * 22.;
    let old = smoothstep(9., 28., time);
    let seed = ((p.seed as u64) << 32) ^ 0xb47c;
    let mut r = Rng::new(seed);
    let mut nodes = Vec::new();
    add(&mut nodes, usize::MAX, Vec3::ZERO);
    let lean = heading(r.f() * std::f32::consts::TAU) * r.range(0.04, 0.13);
    let phase = r.f() * std::f32::consts::TAU;
    let divide = division(p.seed);
    let opposite = phase + ((divide - 5) / 3) as f32 * 2.39996 + std::f32::consts::PI;
    let twice = r.chance(0.5);
    let split = smoothstep(21., 26., time);
    let mut drift = Vec3::ZERO;
    for i in 1..=time.ceil() as usize {
        drift = drift * 0.76 + heading(r.f() * std::f32::consts::TAU) * p.gnarl * 0.56;
        let wind = lean * (1. + old)
            + drift
            + heading(opposite)
                * if i > divide {
                    split * (0.69 - 0.044 * (i - divide) as f32)
                } else {
                    0.
                };
        let step = (time - i as f32 + 1.).min(1.);
        let q = nodes[i - 1].p + (Vec3::Y + wind * smoothstep(0., 5., i as f32)) * step;
        add(&mut nodes, i - 1, q);
    }
    let stem = nodes.len();
    for i in 2..stem {
        let elapsed = time - i as f32;
        if elapsed < 0.7 {
            continue;
        }
        let fork = if i == divide {
            split
        } else if twice && i == divide + 3 {
            0.72 * split
        } else {
            0.
        };
        let main = i >= 5 && (i - 5) % 3 == 0 && i <= 26;
        let small = !main;
        let key = seed ^ (i as u64 * 0x7127aa3);
        let mut bud = Rng::new(key ^ 77);
        if small && (elapsed > bud.range(10., 15.) || (i > 7 && bud.chance(0.34))) {
            continue;
        }
        let angle = if main {
            // Vigorous arms take turns on opposite sides of the trunk.
            phase + ((i - 5) / 3) as f32 * 2.39996
        } else {
            phase + i as f32 * 2.39996
        };
        let first = nodes.len();
        arm(&mut nodes, i, key, angle, elapsed, old, fork, small);
        // As the lateral becomes a leader, buds on its upper half
        // have space to develop in the newly open crook.
        if i == divide && split > 0. {
            for (k, offset) in [2.05, -2.21, 1.14, -0.97].into_iter().enumerate() {
                let site = first + 4 + k;
                arm(
                    &mut nodes,
                    site,
                    key ^ ((k as u64 + 1) * 0x34487),
                    angle + offset,
                    elapsed * split * (0.9 - k as f32 * 0.13),
                    old,
                    0.,
                    true,
                );
            }
        }
    }
    // Lower side buds still lit on young stems die back in shade.
    // Each has a fixed site and lifetime, independent of the other arms.
    for i in [3, 5, 7, 10, 12, 14] {
        let elapsed = time - i as f32;
        let key = seed ^ (i as u64 * 0x361ae51);
        let mut bud = Rng::new(key);
        let life = bud.range(12., 17.);
        if elapsed < 1. || elapsed >= life - 1. {
            continue;
        }
        arm(
            &mut nodes,
            i,
            key,
            phase + i as f32 * 2.39996 + 2.75,
            elapsed.min((life - elapsed) * 2.),
            old,
            0.,
            true,
        );
    }
    let high = nodes.iter().map(|n| n.p.y).fold(time, f32::max);
    let mut lo = Vec3::ZERO;
    let mut hi = Vec3::ZERO;
    for n in &nodes {
        lo = lo.min(n.p);
        hi = hi.max(n.p);
    }
    let span = hi - lo;
    let width = (span.x + span.z) * 0.5;
    let radial = p.height * p.spread * lerp(0.85, 1.28, old) / width.max(0.01);
    for n in &mut nodes {
        n.p *= Vec3::new(radial, p.height / high, radial);
    }
    nodes
}

// Measure from the local stem after smoothing and scaling. Ease the
// correction into the second segment so the elbow stays round.
pub(super) fn elbows(nodes: &mut [Node], stem: usize) {
    for i in stem..nodes.len() {
        let j = nodes[i].up;
        if !(5..=26).contains(&j) || j + 1 >= stem || (j - 5) % 3 != 0 {
            continue;
        }
        let axis = (nodes[j + 1].p - nodes[j - 1].p).normalize_or(Vec3::Y);
        let d = nodes[i].p - nodes[j].p;
        let radial = (d - axis * d.dot(axis)).normalize_or(Vec3::X);
        let a = d
            .normalize_or(axis)
            .dot(axis)
            .clamp(-1., 1.)
            .acos()
            .clamp(0.53, 0.866);
        let shift = (radial * a.sin() + axis * a.cos()) * d.length() - d;
        nodes[i].p += shift;
        nodes[i + 1].p += shift * 0.57;
    }
}
