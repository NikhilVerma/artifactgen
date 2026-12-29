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
        let pitch = lerp(a, -1.50, (bend * smoothstep(-0.13, 0.91, t)).min(1.));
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
            heading(angle + turn * t + r.range(-0.21, 0.21)) * tilt.sin() + Vec3::Y * tilt.cos();
        at = add(nodes, at, nodes[at].p + d * length / steps as f32);
        path.push(at);
    }
    let vigour = (length * 0.44).min(4.25);
    let hanging = (0.48 + 0.62 * old * lerp(1., 0.22, smoothstep(8., 0., elapsed)))
        * smoothstep(0.2, 2.8, elapsed);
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
            let pitch = up - bow * (s as f32 / 3.).powf(1.35) + b.range(-0.13, 0.13);
            let dir = heading(bearing + b.range(-0.25, 0.25)) * pitch.cos() + Vec3::Y * pitch.sin();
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
    // Keep the basal ring count independent of rounding in the
    // load exponent as the tree gains and loses terminal shoots.
    let base = 0.5 * p.height * p.girth;
    nodes[0].r = base;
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
                0.29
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

// Root direction belongs to the mature stem. Use its lean halfway
// up, before the high fork, independent of buds that come and go.
pub(super) fn lean(p: &TreeParams) -> Vec3 {
    let mature = TreeParams {
        height: 20.,
        age: Some(1.),
        ..p.clone()
    };
    let wood = grow(&mature);
    wood[stem_of(&wood) / 2].p
}

pub(super) fn grow(p: &TreeParams) -> Vec<Node> {
    // Time in leader extensions, independent of the final world scale.
    let years = p
        .age
        .filter(|v| v.is_finite())
        .unwrap_or_else(|| ((p.height - 6.) / 14.).clamp(0., 1.))
        .clamp(0., 1.);
    // At first height comes mainly from extending the leader.
    // More lateral buds open per metre as the crown broadens.
    let time = 10. + years * (13. + 9. * smoothstep(0., 0.9, years));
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
        if elapsed < 0.08 {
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
        // Preserve the lifetime draw before the draw for an empty site.
        let elapsed = if small {
            let life = bud.range(10., 15.);
            if elapsed >= life - 0.04 || (i > 7 && bud.chance(0.34)) {
                continue;
            }
            elapsed.min((life - elapsed) * 2.)
        } else {
            elapsed
        };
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
        if elapsed < 0.08 || elapsed >= life - 0.04 {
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
// correction over three more segments so the elbow stays round.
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
        for (step, weight) in [0.80, 0.46, 0.14].into_iter().enumerate() {
            nodes[i + 1 + step].p += shift * weight;
        }
    }
}

// A sample is a bud on an actual wand. Keep the same outermost buds at
// each distance. In the interior a bigger picture replaces several sprays.
struct Bud {
    at: Vec3,
    along: Vec3,
    front: Vec3,
    size: f32,
    id: usize,
    node: usize,
    parent: Option<usize>,
}
impl Bud {
    fn half(&self) -> Vec3 {
        self.along
            .cross(self.front)
            .normalize_or(basis(self.along).0)
            * (self.size * 0.11)
    }
    fn chord(&self) -> Vec3 {
        self.along * (self.size * 0.34)
    }
    fn support(&self, d: Vec3) -> f32 {
        self.at.dot(d) + self.half().dot(d).abs() + self.chord().dot(d).max(0.)
    }
}
pub(super) fn curtain(
    p: &TreeParams,
    nodes: &[Node],
    young: &[usize],
    load: &[f32],
    mid: Vec3,
    demand: f32,
    give: &dyn Fn(Vec3) -> f32,
    stem: usize,
    bends: &[Option<Bend>],
) -> ([MeshData; 3], Fans) {
    let mut levels = std::array::from_fn(|_| MeshData::default());
    if young.is_empty() {
        return (levels, vec![]);
    }
    let bare = p.leaves <= 0.;
    let age = p
        .age
        .filter(|a| a.is_finite())
        .unwrap_or((p.height - 6.) / 14.)
        .clamp(0., 1.);
    let want = (demand.clamp(700., 9000.) * p.leaves).clamp(0., 36000.);
    let count = if bare {
        lerp(595., 440., age) as usize
    } else {
        (lerp(1.07, 1.48, age) * want) as usize
    };
    if count == 0 {
        return (levels, vec![]);
    }

    let mut buds = Vec::with_capacity(count);
    // A bud's number belongs to its shoot. Rank the candidates separately
    // so opening one new arm cannot reassign the rest of the crown.
    let mut names: Vec<u32> = (0..nodes.len() as u32).collect();
    let mut light = vec![1.; nodes.len()];
    let mut axis = 0;
    let mut socket = vec![0u32; stem];
    for i in stem..nodes.len() {
        let up = nodes[i].up;
        if up < stem {
            axis = i;
            socket[up] += 1;
        }
        let at = nodes[axis].up;
        // A retiring lower shoot loses its leaves before it is
        // swallowed by the trunk. Keep the new leader buds in light.
        let reach = nodes[i].p.distance(nodes[at].p) / p.height;
        if nodes[at].p.y < 0.5 * p.height {
            let shade = smoothstep(0.24, 0.19, nodes[at].p.y / p.height);
            light[i] = smoothstep(0.014 + 0.065 * shade, 0.058 + 0.054 * shade, reach);
        }
        names[i] = ((socket[at] - 1) << 24) | ((at as u32) << 16) | (i - axis) as u32;
    }
    let mut order = Vec::new();
    for &i in young {
        if light[i] == 0. {
            continue;
        }
        let len = nodes[i].p.distance(nodes[nodes[i].up].p) / p.height;
        let weight =
            (0.18 + 0.82 * smoothstep(0.001, 0.018, len)) * if load[i] > 1. { 0.55 } else { 1. };
        for j in 0..(2 * count.div_ceil(young.len()) + 2) {
            let key = hash_u32(names[i] ^ p.seed) ^ hash_u32(j as u32);
            let rank = (j as f32 + unit(hash_u32(key))) / (weight * light[i]);
            order.push((rank, i, key))
        }
    }
    if order.is_empty() {
        return (levels, vec![]);
    }
    if order.len() > count {
        order.select_nth_unstable_by(count, |a, b| a.0.total_cmp(&b.0));
    }
    order.truncate(count);
    order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    for (_, i, key) in order {
        let mut r = Rng::new(((p.seed as u64) << 32) ^ key as u64 ^ 0x377);
        let a = nodes[nodes[i].up].p;
        let b = nodes[i].p;
        let d = (b - a).normalize_or(Vec3::Y);
        let at = attached_point(nodes, bends, i, 1. - r.f().powf(1.38));
        let along = (d * 0.65 + r.dir() * 0.91 - Vec3::Y * lerp(0.19, 0.89, age)).normalize_or(d);
        let front = r.dir();
        let size = if bare {
            r.range(1.19, 1.88) * p.height.min(12.) / 12.
        } else {
            1.26 * r.range(0.92, 1.08) * p.height.min(2.) / 2.
        };
        buds.push(Bud {
            at,
            along,
            front,
            size,
            id: r.int(4),
            node: i,
            parent: None,
        });
    }
    let attached = buds.len();
    if !bare {
        drape(&mut buds, p, nodes, stem, load, age, &names, bends);
    }
    let count = buds.len();
    let mut edge = vec![false; count];
    let mut limits = Vec::new();
    for d in (0..48)
        .map(|k| heading(k as f32 * std::f32::consts::TAU / 48.))
        .chain([Vec3::Y, -Vec3::Y])
    {
        let (j, max) = buds
            .iter()
            .enumerate()
            .map(|(j, b)| (j, b.support(d)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        edge[j] = true;
        limits.push((d, max));
    }
    for (level, m) in levels.iter_mut().enumerate() {
        let target = if level == 0 {
            count
        } else if bare {
            0
        } else {
            (want * [1., 0.34, 0.10][level]) as usize
        };
        if target == 0 {
            continue;
        }
        // A bud on a fine wand must keep the path back to its
        // attachment. Reserve these paths before sampling other buds.
        let mut keep = edge.clone();
        if level > 0 {
            let mut left = target.saturating_sub(keep.iter().filter(|&&v| v).count());
            for j in (attached..count).rev() {
                if keep[j] {
                    if let Some(k) = buds[j].parent {
                        if !keep[k] && left > 0 {
                            keep[k] = true;
                            left -= 1
                        }
                    }
                }
            }
            let mut allowance = (target / 6).min(left / 2);
            for j in attached..count {
                if allowance == 0 {
                    break;
                }
                if !keep[j] {
                    keep[j] = true;
                    allowance -= 1;
                    left -= 1;
                }
            }
            for flag in &mut keep[..attached] {
                if left == 0 {
                    break;
                }
                if !*flag {
                    *flag = true;
                    left -= 1;
                }
            }
        }
        for (j, b) in buds.iter().enumerate() {
            if level > 0 && !keep[j] {
                continue;
            }
            let mut slot = b.id;
            let mut at = b.at;
            if level > 0 && !edge[j] && j < attached {
                for group in (1..=level).rev() {
                    let k = 2 + 2 * group + b.id % 2;
                    let growth = birch_size(k) - 1.;
                    let shift = b.chord() * (0.52 * growth);
                    if limits.iter().all(|&(d, limit)| {
                        b.support(d) + growth * (b.support(d) - b.at.dot(d)) - shift.dot(d) <= limit
                    }) {
                        slot = k;
                        at -= shift;
                        break;
                    }
                }
            }
            let away = (b.at - mid).normalize_or(Vec3::Y);
            let wind = give(b.at);
            let size = Leafage::Birch.span() * b.size * birch_size(slot);
            card(
                m,
                at,
                b.along,
                b.front,
                size,
                slot,
                0.,
                1,
                away * 0.87 + Vec3::Y * 0.27,
                [wind, wind + 0.04 * size.y],
                0.78 + 0.20 * away.y,
            );
        }
    }
    let fans = fans(nodes, stem, &buds, &mut levels, give, bare);
    (levels, fans)
}

// Trace a small number of outer buds back to the leader. Each distant
// picture contains complete paths from one socket, never loose sticks.
fn fans(
    nodes: &[Node],
    stem: usize,
    buds: &[Bud],
    levels: &mut [MeshData; 3],
    give: &dyn Fn(Vec3) -> f32,
    bare: bool,
) -> Fans {
    let mut socket = vec![0; nodes.len()];
    for (i, site) in socket.iter_mut().enumerate().take(stem) {
        *site = i;
    }
    for i in stem..nodes.len() {
        let parent = nodes[i].up;
        socket[i] = if parent < stem {
            parent
        } else {
            socket[parent]
        };
    }
    let mut tips: Vec<_> = (stem..nodes.len()).map(|i| (i, nodes[i].p)).collect();
    if bare {
        tips.extend(buds.iter().map(|b| (b.node, b.at + b.chord() * 0.91)));
    }
    let horizontal = |p: Vec3| Vec3::new(p.x, 0., p.z);
    let mut ends = Vec::new();
    // Once the horizontal outline is secure, spend the remaining
    // winter pictures on the shoulders of the crown and the low tips.
    let directions = (0..72).map(|k| heading(k as f32 * std::f32::consts::TAU / 72.));
    for d in directions.clone().chain(
        directions
            .step_by(3)
            .flat_map(|v| [v + Vec3::Y * 0.65, v - Vec3::Y * 0.42]),
    ) {
        let &(i, q) = tips
            .iter()
            .max_by(|a, b| a.1.dot(d).total_cmp(&b.1.dot(d)))
            .unwrap();
        ends.push((d, i, q));
    }
    let first = if bare { 4 } else { 8 };
    // Always keep a path to the highest point before filling out the sides.
    let highest = tips
        .iter()
        .max_by(|a, b| a.1.y.total_cmp(&b.1.y))
        .copied()
        .unwrap();
    let mut rays = Vec::<Vec3>::new();
    let mut result = Vec::new();
    for _ in first..SLOTS {
        let gap = |(d, _, p): &(Vec3, usize, Vec3)| {
            p.dot(*d) - rays.iter().map(|v| v.dot(*d)).fold(0., f32::max)
        };
        let side_gap = ends[..72].iter().map(gap).fold(0., f32::max);
        let shoulders = bare && side_gap < nodes[stem - 1].p.y * 0.006;
        let &(_, j, end) = ends[..if shoulders { ends.len() } else { 72 }]
            .iter()
            .max_by(|a, b| gap(a).total_cmp(&gap(b)))
            .unwrap();
        let top = rays.is_empty() && bare;
        let (i, tip) = if top { highest } else { (j, end) };
        if rays.contains(&tip) {
            break;
        }
        rays.push(tip);
        let root = socket[i];
        let base = horizontal(nodes[root].p);
        let ray = horizontal(tip) - base;
        let width = ray.length();
        if width < 1e-6 {
            continue;
        }
        let axis = ray / width;
        let project = |p: Vec3| Vec2::new((p - base).dot(axis).clamp(0., width), p.y);
        let mut strokes = vec![];
        let mut visited = vec![false; nodes.len()];
        let mut points = vec![];
        let mut trace = |mut j: usize, end: Vec3| {
            if end != nodes[j].p {
                strokes.push((project(nodes[j].p), project(end), 0.002))
            }
            while j > root && !visited[j] {
                visited[j] = true;
                let n = &nodes[j];
                strokes.push((project(nodes[n.up].p), project(n.p), n.r));
                j = n.up;
            }
        };
        trace(i, tip);
        points.push(project(tip));
        // Keep widely spaced ends from this side of the same arm.
        let candidates: Vec<_> = tips
            .iter()
            .filter(|&&(j, q)| {
                socket[j] == socket[i] && horizontal(q - base).normalize_or(axis).dot(axis) > 0.60
            })
            .collect();
        for _ in 0..if bare { 16 } else { 5 } {
            let room = |q: Vec3| {
                points
                    .iter()
                    .map(|p| p.distance_squared(project(q)))
                    .fold(f32::INFINITY, f32::min)
            };
            let Some(&&(j, q)) = candidates
                .iter()
                .max_by(|a, b| room(a.1).total_cmp(&room(b.1)))
            else {
                break;
            };
            if room(q) < (width * 0.05).powi(2) {
                break;
            }
            trace(j, q);
            points.push(project(q));
        }
        let lo = strokes
            .iter()
            .map(|(a, b, _)| a.y.min(b.y))
            .fold(f32::INFINITY, f32::min);
        let hi = strokes
            .iter()
            .map(|(a, b, _)| a.y.max(b.y))
            .fold(f32::NEG_INFINITY, f32::max);
        // Keep the cutout clear of both edges. At winter distances
        // include the fine laterals lost when flattening to the midrib.
        let reach = if bare {
            1.019 + 0.11 / nodes[stem - 1].p.y.max(6.)
        } else {
            1.
        };
        let size = Vec2::new(width, (hi - lo).max(0.001));
        let ratio = Leafage::Birch.span() / size;
        for (a, b, r) in &mut strokes {
            let map = |p: Vec2| {
                let q = (p - Vec2::new(size.x * 0.5, lo)) * ratio;
                Vec2::new(q.x.max(-0.108), q.y)
            };
            *a = map(*a);
            *b = map(*b);
            *r *= ratio.x.min(ratio.y);
        }
        for m in &mut levels[if bare { 1 } else { 2 }..] {
            let origin = base + ray * (reach * 0.5) + Vec3::Y * lo;
            card(
                m,
                origin,
                Vec3::Y,
                axis.cross(Vec3::Y),
                Vec2::new(size.x * reach, size.y),
                first + result.len(),
                0.,
                1,
                axis * 0.5,
                [give(origin), give(origin + Vec3::Y * size.y)],
                0.8,
            );
        }
        result.push(strokes);
    }
    result
}
// The woody scaffold stops at the first hanging wands. Add finer
// ones along the lit sides of its inner branches, in connected runs.
// Keep enough of each run together to reach down into the next arch.
fn drape(
    buds: &mut Vec<Bud>,
    p: &TreeParams,
    nodes: &[Node],
    stem: usize,
    load: &[f32],
    age: f32,
    names: &[u32],
    bends: &[Option<Bend>],
) {
    let h = p.height;
    let count = (3000. * (h / 20.).min(1.).powi(2) * p.leaves.clamp(0., 1.)) as usize;
    let mut sites = Vec::new();
    let mut mass = 0.;
    let mut parent = vec![0; nodes.len()];
    for i in stem..nodes.len() {
        let j = nodes[i].up;
        parent[i] = if j < stem { j } else { parent[j] };
        if load[i] < 4. || j < stem {
            continue;
        }
        // A bud close to the leader gets little light. As the crown
        // widens the well-lit outer part of a branch carries more.
        let q = nodes[i].p - nodes[parent[i]].p;
        let light = smoothstep(
            0.016 + 0.06 * smoothstep(0.24, 0.19, nodes[parent[i]].p.y / h),
            0.105,
            q.x.hypot(q.z) / h,
        );
        // Give priority to the shoulders above a gap, where lateral
        // shoots can hang in open sky.
        let middle =
            smoothstep(0.4, 0.62, nodes[i].p.y / h) * smoothstep(0.94, 0.80, nodes[i].p.y / h);
        let weight = nodes[i].p.distance(nodes[j].p) * light * (1. + 6.0 * age * middle);
        if weight > 0. {
            mass += weight;
            sites.push((weight, i));
        }
    }
    if mass <= 0. {
        return;
    }
    // Give each pendant shoot its own stream too. When one twig
    // lengthens by a bud the next twig keeps its site and direction.
    let mut tickets = Vec::new();
    for &(weight, i) in &sites {
        let share = count as f32 * (weight / mass);
        for j in 0..share.ceil() as u32 {
            let key = hash_u32(names[i] ^ p.seed ^ 0x4649) ^ hash_u32(j);
            tickets.push(((j as f32 + unit(hash_u32(key))) / weight, i, key));
        }
    }
    tickets.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    let floor = lerp(0.20, 0.15, smoothstep(0., 0.43, age)) * h + 0.15;
    let mut low = Vec::new();
    for &(_, i) in &sites {
        let q = nodes[i].p - nodes[parent[i]].p;
        if q.x.hypot(q.z) < h * 0.075 {
            continue;
        }
        if !low.iter().any(|&k| parent[k] == parent[i]) {
            low.push(i)
        }
        if low.len() == 3 {
            break;
        }
    }
    let finish = buds.len() + count;
    for (strand, (_, site, key)) in tickets.into_iter().enumerate() {
        if buds.len() >= finish {
            break;
        }

        // A low bud carries a fan of short shoots. Only mature
        // trees have enough pendulous growth to reach the floor.
        let bundle = 3;
        let (i, key) = low
            .get(strand / bundle)
            .map_or((site, key), |&i| (i, hash_u32(strand as u32)));
        let mut r = Rng::new(((p.seed as u64) << 32) ^ key as u64 ^ 0x4649);
        let mut at = attached_point(nodes, bends, i, r.range(0.42, 1.));
        let q = at - nodes[parent[i]].p;
        let outward = heading(q.z.atan2(q.x) + r.range(-1.14, 1.14));
        let drop = if strand < low.len() * bundle {
            floor + r.f() * 0.025 * h
        } else {
            (at.y - h * r.range(0.058, lerp(0.13, 0.295, age))).max(floor + r.range(0., 0.1) * h)
        };
        let drop = drop.max(at.y - lerp(0.55, 4.8, age * age) * r.range(0.74, 1.22));
        let mut d = (outward + Vec3::Y * (r.range(-0.48, 0.53) - (1. - age) * 0.63)).normalize();
        let mut previous = None;
        for _ in 0..26 {
            if buds.len() == finish || at.y < drop + 0.23 {
                break;
            }
            let size = 1.26 * r.range(0.92, 1.08);
            d = (d + r.dir() * 0.28 - Vec3::Y * lerp(0.66, 0.31, age)).normalize_or(-Vec3::Y);
            let id = r.int(4);
            let front = r.dir();
            buds.push(Bud {
                at,
                along: d,
                front,
                size,
                id,
                node: i,
                parent: previous,
            });
            previous = Some(buds.len() - 1);
            // The spine is drawn through these exact knots.
            let side = d.cross(front).normalize_or(basis(d).0);
            let t: f32 = 5. * 0.91 / 7.;
            at +=
                d * size * 0.34 * t + side * size * 0.22 * birch_sway(p.seed, id) * (t * 4.).sin();
            if buds.len() < finish && r.chance(lerp(0.97, 0.62, age)) {
                let along = (d * 0.5 + r.dir()).normalize_or(d);
                buds.push(Bud {
                    at,
                    along,
                    front: r.dir(),
                    size,
                    id: r.int(4),
                    node: i,
                    parent: previous,
                });
            }
        }
    }
}

// Spend the near mesh on the most visible changes of direction. Keep
// the ends fixed and reseat the children on the curved parent.
pub(super) fn bends(
    limbs: &[Vec<usize>],
    nodes: &[Node],
    load: &[f32],
    h: f32,
) -> Vec<Option<Bend>> {
    let mut order = vec![];
    for l in &limbs[1..] {
        let cost = if load[l[1]] >= 9. { 10 } else { 6 };
        for w in l.windows(3) {
            let [a, b, c] = [w[0], w[1], w[2]].map(|i| nodes[i].p);
            let (left, right) = (b - a, c - b);
            let turn = 1. - left.normalize_or_zero().dot(right.normalize_or_zero());
            let reach = left.length().min(right.length());
            if turn > 0.047 && reach > nodes[w[1]].r * 2. {
                order.push((turn * reach * nodes[w[1]].r, w[1], w[2], cost));
            }
        }
    }
    order.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut chosen = vec![None; nodes.len()];
    let mut budget = (1500. * (h / 20.).min(1.).powi(2)) as usize;
    for (_, i, next, cost) in order {
        if budget < 2 * cost {
            continue;
        }
        budget -= 2 * cost;
        let n = &nodes[i];
        let left = &nodes[n.up];
        let right = &nodes[next];
        let span = 0.46 * left.p.distance(n.p).min(right.p.distance(n.p));
        let shoulder = |p: &Node| {
            let t = span / p.p.distance(n.p).max(1e-6);
            (n.p.lerp(p.p, t), lerp(n.r, p.r, t))
        };
        let (a, b) = (shoulder(left), shoulder(right));
        let mid = ((a.0 + 2. * n.p + b.0) * 0.25, (a.1 + 2. * n.r + b.1) * 0.25);
        chosen[i] = Some(Bend {
            rings: [a, mid, b],
            next,
        });
    }
    chosen
}

#[derive(Clone, Copy)]
pub(super) struct Bend {
    rings: [(Vec3, f32); 3],
    next: usize,
}

// Both a secondary branch and a spray start on the new arc. Only
// the continuation uses its outgoing shoulder.
fn attached_point(nodes: &[Node], bends: &[Option<Bend>], i: usize, t: f32) -> Vec3 {
    let j = nodes[i].up;
    let a = bends[j].map_or(nodes[j].p, |b| b.rings[1].0);
    let b = bends[i].map_or(nodes[i].p, |b| b.rings[1].0);
    let from = bends[j].filter(|k| k.next == i).map_or(a, |k| k.rings[2].0);
    let to = bends[i].map_or(b, |k| k.rings[0].0);
    let start = from.distance(a);
    let end = start + from.distance(to);
    let d = t * (end + to.distance(b));
    if d < start {
        a.lerp(from, d / start)
    } else if d > end {
        to.lerp(b, (d - end) / to.distance(b).max(1e-8))
    } else {
        from.lerp(to, (d - start) / (end - start).max(1e-8))
    }
}

pub(super) fn round(pts: &[(Vec3, f32)], l: &[usize], bends: &[Option<Bend>]) -> Vec<(Vec3, f32)> {
    let mut out = vec![pts[0]];
    for j in 1..pts.len() - 1 {
        if let Some(bend) = bends[l[j]] {
            out.extend(bend.rings)
        } else {
            out.push(pts[j])
        }
    }
    out.push(*pts.last().unwrap());
    if let Some(bend) = bends[l[0]] {
        out[0].0 = bend.rings[1].0
    }
    out
}

#[test]
fn a_hanging_birch_shoot_keeps_its_buds_and_side_fork_on_the_arc() {
    let mut nodes = vec![];
    add(&mut nodes, usize::MAX, Vec3::ZERO);
    add(&mut nodes, 0, Vec3::Y);
    add(&mut nodes, 1, Vec3::Y + Vec3::X);
    add(&mut nodes, 2, Vec3::X);
    add(&mut nodes, 2, Vec3::X + Vec3::Z);
    for node in &mut nodes {
        node.r = 0.01
    }
    let limbs = [vec![0, 1], vec![1, 2, 3], vec![2, 4]];
    let selected = bends(&limbs, &nodes, &[3., 3., 2., 1., 1.], 20.);
    let path = |l: &[usize]| {
        let pts: Vec<_> = l.iter().map(|&i| (nodes[i].p, nodes[i].r)).collect();
        round(&pts, l, &selected)
    };
    let arm = path(&limbs[1]);
    assert_eq!(arm.len(), 5);
    assert_eq!(path(&limbs[2])[0].0, arm[2].0);
    for i in 2..=4 {
        let line = if i == 4 { path(&limbs[2]) } else { arm.clone() };
        for k in 0..=20 {
            let p = attached_point(&nodes, &selected, i, k as f32 / 20.);
            assert!(seat(&line, p).unwrap().0.distance(p) < 1e-6);
        }
    }
}
