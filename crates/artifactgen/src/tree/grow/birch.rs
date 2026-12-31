//! One leader sets lateral buds as it extends. Young shoots reach up.
//! The heavy wood holds its arch while the new slender tips bend down.
use super::*;
pub(super) mod winter;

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
#[derive(Clone)]
struct Bud {
    at: Vec3,
    along: Vec3,
    front: Vec3,
    size: f32,
    id: usize,
    node: usize,
    parent: Option<usize>,
    /// How far along its shoot it, or the strand it belongs to, starts.
    seat: f32,
}
impl Bud {
    /// The twig in the middle of its picture, as far up as the next spray of a strand hangs.
    fn twig(&self) -> (Vec3, Vec3) {
        (self.at, self.at + self.along * (self.size * 0.34 * 0.7))
    }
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
    // The curve of the near level. Its cards sit on it.
    near_bends: &[Option<Bend>],
    limbs: &[Vec<usize>],
    gone: &[bool],
    winter: Option<&winter::Plan>,
) -> ([HungCards; 3], Fans, Drawn) {
    let mut levels: [HungCards; 3] = Default::default();
    let mut drawn = Held::new(p, nodes, limbs, load, gone);
    if young.is_empty() {
        return (levels, vec![], drawn.lines());
    }
    let bare = p.leaves <= 0.;
    let age = p
        .age
        .filter(|a| a.is_finite())
        .unwrap_or((p.height - 6.) / 14.)
        .clamp(0., 1.);
    let want = (demand.clamp(700., 9000.) * p.leaves).clamp(0., 36000.);
    // How many sprigs the near tree has for each one in the far pictures. Set by real pictures, so that the crown keeps its brown at the step: 10 percent fewer at 12 m, 13 more at 20 m.
    let near = if bare { lerp(0.90, 1.13, smoothstep(12., 20., p.height)) } else { 1. };
    let count = if bare {
        // The older the crown, the more room its veil of twigs has to fill.
        (lerp(850., 2600., age * age) * near.max(1.)) as usize
    } else {
        (lerp(1.07, 1.48, age) * want) as usize
    };
    if count == 0 {
        return (levels, vec![], drawn.lines());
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
    // Where each limb leaves the stem, and how far its twigs reach from there.
    let mut home: Vec<usize> = (0..nodes.len()).collect();
    let mut longest = vec![0f32; stem];
    for i in stem..nodes.len() {
        home[i] = home[nodes[i].up];
        let s = home[i];
        longest[s] = longest[s].max(nodes[i].p.distance(nodes[s].p));
    }
    let mut order = Vec::new();
    for &i in young {
        if light[i] == 0. {
            continue;
        }
        let len = nodes[i].p.distance(nodes[nodes[i].up].p) / p.height;
        let weight =
            (0.18 + 0.82 * smoothstep(0.001, 0.018, len)) * if load[i] > 1. { 0.55 } else { 1. };
        // The veil of a bare birch hangs from the outer half of its arms. At the top many short shoots stand close together, so each carries less.
        let weight = if bare {
            let s = home[i];
            let out = nodes[i].p.distance(nodes[s].p) / longest[s].max(1e-3);
            weight * lerp(0.3, 1., smoothstep(0.25, 0.6, out)) * lerp(1., 0.5, smoothstep(0.65, 0.85, nodes[i].p.y / p.height))
        } else { weight };
        for j in 0..(2 * count.div_ceil(young.len()) + 2) {
            let key = hash_u32(names[i] ^ p.seed) ^ hash_u32(j as u32);
            let rank = (j as f32 + unit(hash_u32(key))) / (weight * light[i]);
            order.push((rank, i, key))
        }
    }
    if order.is_empty() {
        return (levels, vec![], drawn.lines());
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
        let seat = 1. - r.f().powf(1.38);
        let at = attached_point(nodes, bends, i, seat);
        let along = (d * 0.65 + r.dir() * 0.91 - Vec3::Y * lerp(0.19, 0.89, age)).normalize_or(d);
        let front = r.dir();
        let size = if bare {
            // 0.4 to 0.64 m at 12 m, 0.3 to 1 m on an old one.
            lerp(r.range(1.19, 1.88) * p.height.min(12.) / 12., 0.9 + 2. * r.f().powf(1.4), smoothstep(12., 20., p.height))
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
            seat,
        });
    }
    let attached = buds.len();
    if !bare {
        drape(&mut buds, p, nodes, stem, load, age, &names, bends);
    }
    let count = buds.len();
    // The place of each spray in its strand, 0 for the first.
    let mut deep = vec![0; count];
    for j in 0..count {
        if let Some(k) = buds[j].parent { deep[j] = deep[k] + 1 }
    }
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
    // A tall crown needs more limbs at level 1 to hang its sprays on, and pays for them with sprays.
    let (grown, tall) = (smoothstep(6., 12., p.height), smoothstep(12., 20., p.height));
    // Which picture a spray takes on a level, and how far back it starts then, in lengths of its chord.
    let pick = |level: usize, j: usize, b: &Bud| {
        // At level 2 few sprays are left, and most of them stand on the outline. Those grow too, but inwards: their tips stay where they are.
        if level == 2 || level > 0 && !edge[j] && j < attached {
            for group in (1..=level).rev() {
                let k = 2 + 2 * group + b.id % 2;
                let growth = birch_size(k) - 1.;
                for inwards in [0.52, 1.] {
                    let shift = b.chord() * (inwards * growth);
                    let over = if level == 2 { 0.012 * p.height } else { 0. };
                    if limits.iter().all(|&(d, limit)| b.support(d) + growth * (b.support(d) - b.at.dot(d)) - shift.dot(d) <= limit + over) {
                        return (k, inwards * growth);
                    }
                    if level == 1 { break }
                }
            }
        }
        (b.id, 0.)
    };
    for (level, m) in levels.iter_mut().enumerate() {
        let target = if level == 0 {
            (count as f32 * near.min(1.)) as usize
        } else if bare {
            0
        } else {
            // The far sprays are larger, with more leaves of the same size, so the crown keeps its green.
            // A crown with leaves near by has some on every level.
            ((want * [1., lerp(0.36, 0.33, tall), 0.114][level]) as usize).max(1)
        };
        if target == 0 {
            continue;
        }
        // A bud on a fine wand must keep the path back to its
        // attachment. Reserve these paths before sampling other buds.
        let mut keep = edge.clone();
        if level == 1 {
            // Each piece of a strand is a flat card, and seen edge on it leaves a gap. So from afar a strand is short, or its end seems to hang from nothing.
            for (k, d) in keep.iter_mut().zip(&deep) { *k &= *d < STRAND }
        }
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
            let mut allowance = (target / 12).min(left / 2);
            for j in attached..count {
                if allowance == 0 {
                    break;
                }
                if !keep[j] && (level > 1 || deep[j] < STRAND) {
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
        // At level 1 no tuft hangs in the air: its limb is drawn, or it grows from the nearest one that is.
        let (mut held, mut picked, mut by) = (vec![], vec![], vec![]);
        if level == 1 {
            held = buds.clone();
            // A spray keeps its picture when it moves.
            picked = buds.iter().enumerate().map(|(j, b)| pick(level, j, b)).collect::<Vec<_>>();
            let wide: Vec<f32> = buds.iter().zip(&picked).map(|(b, k)| Leafage::Birch.span().x * b.size * birch_size(k.0) * 0.5).collect();
            by = drawn.hold(tall, grown, &mut held, &keep, &edge, &wide)
        }
        if level == 0 {
            // A strand moves as a whole.
            held = buds.clone();
            for j in 0..count {
                let shift = match buds[j].parent {
                    Some(k) => held[k].at - buds[k].at,
                    None => attached_point(nodes, near_bends, buds[j].node, buds[j].seat) - attached_point(nodes, bends, buds[j].node, buds[j].seat),
                };
                held[j].at += shift
            }
        }
        let buds = if level < 2 { &held } else { &buds };
        #[cfg(test)]
        let mut shown = vec![None; count];
        let mut cards = vec![None; count];
        for (j, b) in buds.iter().enumerate() {
            if level == 0 && j >= target || level > 0 && !keep[j] {
                continue;
            }
            #[cfg(test)]
            if level == 1 {
                shown[j] = Some(m.pos.len() / 4);
                HUNG.with_borrow_mut(|v| v.push(b.parent.and_then(|k| shown[k])));
            }
            let (slot, back) = picked.get(j).copied().unwrap_or_else(|| pick(level, j, b));
            let at = b.at - b.chord() * back;
            let away = (b.at - mid).normalize_or(Vec3::Y);
            let wind = give(b.at);
            let size = Leafage::Birch.span() * b.size * birch_size(slot);
            let sky = 0.78 + 0.20 * away.y;
            let sway = [wind, wind + 0.04 * size.y];
            let from = m.idx.len();
            if bare {
                winter::twig_card(m, at, b.along, b.front, size, slot, sway, sky);
                cards[j] = Some(from..m.idx.len());
                continue;
            }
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
                sway,
                sky,
            );
            cards[j] = Some(from..m.idx.len());
        }
        for (j, b) in buds.iter().enumerate() {
            let Some(faces) = cards[j].clone() else { continue };
            // At level 1 `hold` chose what holds each spray. On the others it is the one before it in its strand, or wood.
            let on = match by.get(j) {
                Some(on) => *on,
                None => Some(b.parent.map_or(On::Wood, |k| On::Spray(k, b.at))),
            };
            let on = match on {
                Some(On::Wood) => Some((None, b.at)),
                Some(On::Spray(k, q)) => cards[k].clone().map(|f| (Some(f), q)),
                None => None,
            };
            match on {
                Some((on, q)) => m.hang(faces, q, on),
                // The far level leaves out most sprays, sometimes the one this hangs on.
                None => m.loose(faces, b.at),
            }
        }
    }
    let fans = match winter {
        Some(plan) => winter::hang(plan, nodes, stem, limbs, load, gone, &buds[..(count as f32 / near.max(1.)) as usize], mid, give, &mut levels),
        None => fans(nodes, stem, &mut levels, give, None),
    };
    (levels, fans, drawn.lines())
}

/// The middle line of each limb as a level draws it, if it does.
pub(super) type Drawn = Vec<Option<Vec<(Vec3, f32)>>>;
/// What holds a spray: drawn wood, or another spray, and there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum On {
    Wood,
    Spray(usize, Vec3),
}
/// For each spray what holds it. That is written down when it gets its link, and what holds it had its own link before. So every spray leads to wood.
type By = Vec<Option<On>>;
/// The point of a line nearest to `q`.
fn on_line(q: Vec3, a: Vec3, b: Vec3) -> Vec3 {
    a + (b - a) * ((q - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0., 1.)
}
/// A spray this close to a piece of wood hangs on it, in metres.
const NEAR: f32 = 0.10;
/// A spray hangs on another one if its twig comes among the leaves there: this near to the other twig, as a share of half the width of that picture. One stands closer to a tree of 6 m than to one of 12 m, and sees smaller gaps.
const AMONG: [f32; 2] = [0.5, 0.8];
/// So many sprays hang below one another at level 1.
const STRAND: usize = 3;
/// How many links there may be from a spray to drawn wood: the first spray hangs on wood, the next one on it, and one more.
const LINKS: usize = 3;
/// The limbs of a birch in leaf at level 1. `to` is the last node of each one that is drawn, 0 for none.
struct Held<'a> {
    nodes: &'a [Node],
    limbs: &'a [Vec<usize>],
    /// The limb of each node, and its place there.
    home: Vec<(usize, usize)>,
    to: Vec<usize>,
    /// The heavy ones, which are always drawn.
    main: Vec<bool>,
    among: f32,
}
impl<'a> Held<'a> {
    fn new(p: &TreeParams, nodes: &'a [Node], limbs: &'a [Vec<usize>], load: &[f32], gone: &[bool]) -> Self {
        let mut home = vec![(0, 0); nodes.len()];
        for (k, l) in limbs.iter().enumerate() {
            for (j, &i) in l.iter().enumerate().skip((k > 0) as usize) {
                home[i] = (k, j)
            }
        }
        let thin = twig(p) * 1.9;
        let to: Vec<usize> = limbs.iter().enumerate().map(|(k, l)| {
            if k == 0 { return l.len() - 1 }
            if gone[l[1]] || load[l[1]] < 10. || nodes[l[1]].r < thin { return 0 }
            (1..l.len()).find(|&j| nodes[l[j]].r < thin && (j % 2 == 0 || j + 1 == l.len())).unwrap_or(l.len() - 1)
        }).collect();
        Held { nodes, limbs, home, main: to.iter().map(|to| *to > 0).collect(), to, among: lerp(AMONG[0], AMONG[1], smoothstep(6., 12., p.height)) }
    }
    /// Every second node and the last one. A thin limb has one bend at most.
    fn rings(&self, k: usize, to: usize) -> impl Iterator<Item = usize> + use<> {
        let step = if self.main[k] { 2 } else if to < 4 { to } else { to.div_ceil(2) };
        (0..to).step_by(step.max(1)).chain([to])
    }
    fn cost(&self, k: usize, to: usize) -> usize {
        if to == 0 { 0 } else { 6 * (self.rings(k, to).count() - 1) }
    }
    fn lines(&self) -> Drawn {
        self.limbs.iter().zip(&self.to).enumerate().map(|(k, (l, &to))| {
            (k > 0 && to > 0).then(|| {
                let mut pts: Vec<_> = self.rings(k, to).map(|j| (self.nodes[l[j]].p, self.nodes[l[j]].r)).collect();
                pts[0].1 = (self.nodes[l[1]].r * 1.25).min(pts[0].1 * 0.9);
                pts
            })
        }).collect()
    }
    /// The nearest place on drawn wood.
    fn nearest(&self, at: Vec3) -> Vec3 {
        let mut best = (f32::INFINITY, at);
        for (k, (l, &to)) in self.limbs.iter().zip(&self.to).enumerate().filter(|(_, (_, to))| **to > 0) {
            let mut a = self.nodes[l[0]].p;
            for j in self.rings(k, to).skip(1) {
                let b = self.nodes[l[j]].p;
                let q = on_line(at, a, b);
                if q.distance_squared(at) < best.0 { best = (q.distance_squared(at), q) }
                a = b;
            }
        }
        best.1
    }
    /// How many links lie between each spray and drawn wood: 1 hangs on wood, 2 on a spray that does. 0 hangs in the air, or needs more than `LINKS`.
    /// And what gave each its link.
    fn links(&self, buds: &[Bud], keep: &[bool], below: &[Vec<usize>], wide: &[f32]) -> (Vec<usize>, By) {
        const CELL: f32 = 0.7;
        let cell = |p: Vec3| (p / CELL).floor().as_ivec3();
        let mut near = std::collections::HashMap::<_, Vec<usize>>::new();
        for j in (0..buds.len()).filter(|&j| keep[j]) { near.entry(cell(buds[j].at)).or_default().push(j) }
        let mut links: Vec<usize> = buds.iter().zip(keep).map(|(b, k)| (*k && self.nearest(b.at).distance(b.at) < NEAR) as usize).collect();
        let mut by: By = links.iter().map(|l| (*l > 0).then_some(On::Wood)).collect();
        let mut row: Vec<usize> = (0..buds.len()).filter(|&j| links[j] > 0).collect();
        for link in 1..=LINKS {
            // A strand hangs on its first spray, near by as well as here. It is one link, however long.
            let mut i = 0;
            while i < row.len() {
                for &k in &below[row[i]] {
                    if links[k] == 0 {
                        links[k] = link;
                        by[k] = Some(On::Spray(row[i], buds[k].at));
                        row.push(k)
                    }
                }
                i += 1
            }
            if link == LINKS { break }
            let mut next = vec![];
            for &j in &row {
                let (a, b) = buds[j].twig();
                let at = cell(a);
                for x in -1..=1 { for y in -1..=1 { for z in -1..=1 {
                    for &k in near.get(&(at + glam::IVec3::new(x, y, z))).into_iter().flatten() {
                        if links[k] > 0 { continue }
                        let (c, d) = buds[k].twig();
                        let touch = [0., 0.5, 1.].map(|t| { let q = c.lerp(d, t); (on_line(q, a, b).distance(q), q) }).into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
                        if touch.0 < self.among * wide[j] {
                            by[k] = Some(On::Spray(j, touch.1));
                            links[k] = link + 1;
                            next.push(k)
                        }
                    }
                } } }
            }
            row = next
        }
        (links, by)
    }
    /// Draws the limbs whose sprays would hang in the air, those on the outline first, as many as the level can pay for.
    /// The sprays that are left start on the nearest wood, or on a spray that hangs there, and point to their old tip. So the leaves stay about where they were.
    /// Says what holds each spray then.
    fn hold(&mut self, tall: f32, grown: f32, buds: &mut [Bud], keep: &[bool], edge: &[bool], wide: &[f32]) -> By {
        let mut below = vec![vec![]; buds.len()];
        for j in (0..buds.len()).filter(|&j| keep[j]) {
            if let Some(k) = buds[j].parent { below[k].push(j) }
        }
        let links = self.links(buds, keep, &below, wide).0;
        // For each limb how far its sprays reach.
        let mut wants = vec![0; self.limbs.len()];
        // Each spray that hangs in the air: how much it counts, and how far drawn wood is.
        let mut air: Vec<(Vec3, f32, f32)> = vec![];
        for j in (0..buds.len()).filter(|&j| keep[j] && links[j] == 0) {
            // What hangs on a loose spray comes along with it.
            if buds[j].parent.is_some_and(|k| keep[k]) { continue }
            let (k, at) = self.home[buds[j].node];
            wants[k] = wants[k].max(at);
            air.push((buds[j].at, if edge[j] { 3. } else { 1. }, self.nearest(buds[j].at).distance(buds[j].at)))
        }
        // A limb needs the one it grows from.
        let path = |to: &[usize], mut k: usize, mut at: usize| {
            let mut path = vec![];
            while k > 0 && to[k] < at {
                path.push((k, at));
                (k, at) = self.home[self.limbs[k][0]];
            }
            path
        };
        let price = |to: &[usize], path: &[(usize, usize)]| path.iter().map(|&(k, at)| self.cost(k, at).saturating_sub(self.cost(k, to[k]))).sum::<usize>();
        let mut to = self.to.clone();
        // How far each spray is from the wood once this path is drawn too.
        let closer = |air: &[(Vec3, f32, f32)], path: &[(usize, usize)]| -> Vec<f32> {
            let lines: Vec<(Vec3, Vec3)> = path.iter().flat_map(|&(k, at)| {
                let p: Vec<Vec3> = self.rings(k, at).map(|j| self.nodes[self.limbs[k][j]].p).collect();
                p.windows(2).map(|w| (w[0], w[1])).collect::<Vec<_>>()
            }).collect();
            air.iter().map(|&(q, _, far)| lines.iter().map(|&(a, b)| on_line(q, a, b).distance_squared(q)).fold(far * far, f32::min).sqrt()).collect()
        };
        // What a triangle of this path is worth. Sprays this near to wood reach it by themselves or through others.
        const REACH: f32 = 0.3;
        let worth = |to: &[usize], air: &[(Vec3, f32, f32)], k: usize| {
            let path = path(to, k, wants[k]);
            let gain: f32 = air.iter().zip(closer(air, &path)).map(|(a, d)| a.1 * ((a.2 - REACH).max(0.) - (d - REACH).max(0.))).sum();
            gain / price(to, &path).max(1) as f32
        };
        let mut order: Vec<(f32, usize)> = (1..wants.len()).filter(|&k| wants[k] > to[k]).map(|k| (worth(&to, &air, k), k)).collect();
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut room = (lerp(300., 200., grown) + 470. * tall) as usize;
        while let Some((_, k)) = order.pop() {
            // Each limb that is drawn takes some of the worth of its neighbours. It can only fall, so the first one that still leads is the best.
            let now = worth(&to, &air, k);
            if now <= 0. { continue }
            if order.last().is_some_and(|o| o.0 > now) {
                let at = order.partition_point(|o| o.0 < now);
                order.insert(at, (now, k));
                continue
            }
            let path = path(&to, k, wants[k]);
            let price = price(&to, &path);
            if price <= room {
                room -= price;
                let near = closer(&air, &path);
                air.iter_mut().zip(near).for_each(|(a, d)| a.2 = d);
                for (k, at) in path { to[k] = at }
            }
        }
        self.to = to;
        let (mut links, mut by) = self.links(buds, keep, &below, wide);
        let mut loose: Vec<(f32, usize)> = (0..buds.len()).filter(|&j| keep[j] && links[j] == 0 && buds[j].parent.is_none_or(|k| !keep[k])).map(|j| (self.nearest(buds[j].at).distance(buds[j].at), j)).collect();
        // The nearest ones first, so others can hang on them.
        loose.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (far, j) in loose {
            let was = buds[j].twig().1;
            let mut best = (far, self.nearest(buds[j].at), 1, None);
            for k in (0..buds.len()).filter(|&k| (1..LINKS).contains(&links[k])) {
                let (a, b) = buds[k].twig();
                let q = on_line(buds[j].at, a, b);
                // Among the leaves of the other one is near enough.
                let far = q.distance(buds[j].at);
                let d = (far - self.among * wide[k]).max(0.);
                if d < best.0 { best = (d, q + (buds[j].at - q) * ((self.among * wide[k]) / far.max(1e-6)).min(1.), links[k] + 1, Some(k)) }
            }
            let b = &mut buds[j];
            let tip = b.at + b.along * (b.size * 0.34);
            b.along = (tip - best.1).normalize_or(b.along);
            b.at = best.1;
            links[j] = best.2;
            by[j] = Some(best.3.map_or(On::Wood, |k| On::Spray(k, best.1)));
            // What hangs in the air below it comes along. A spray that is held never moves, for others may hang on it. So no support is ever lost, and the links need no second look.
            let shift = b.twig().1 - was;
            let mut row: Vec<_> = below[j].iter().map(|k| (j, *k)).collect();
            while let Some((up, k)) = row.pop() {
                if links[k] > 0 { continue }
                buds[k].at += shift;
                links[k] = best.2;
                by[k] = Some(On::Spray(up, buds[k].at));
                row.extend(below[k].iter().map(|n| (k, *n)))
            }
        }
        by
    }
}
/// The lower one of a strand touches wood, and the tip of the upper one reaches it. So the upper one hangs on the lower one, not each on the other.
#[test]
fn no_two_sprays_hold_each_other() {
    let node = |p: Vec3, up: usize| Node { p, up, r: 0.05, torn: false, dead: 0. };
    let nodes = [node(Vec3::ZERO, usize::MAX), node(Vec3::X * 3., 0)];
    let limbs = [vec![0, 1]];
    let mut drawn = Held { nodes: &nodes, limbs: &limbs, home: vec![(0, 0), (0, 1)], to: vec![1], main: vec![true], among: AMONG[1] };
    let mut buds: Vec<Bud> = (0..2).map(|j| Bud { at: Vec3::Y * 0.278 * (1 - j) as f32, along: -Vec3::Y, front: Vec3::Z, size: 1.26, id: 0, node: 1, parent: (j > 0).then(|| j - 1), seat: 0. }).collect();
    let by = drawn.hold(0., 1., &mut buds, &[true; 2], &[false; 2], &[Leafage::Birch.span().x * 1.26 * 0.5; 2]);
    assert!(by[1] == Some(On::Wood) && matches!(by[0], Some(On::Spray(1, _))), "{by:?}");
}
/// Four sprays hang on one another down a strand, and only the last one touches wood. The first is one link too far away and moves. It must not take the others along, on which it hangs itself.
#[test]
fn a_spray_never_pulls_away_what_it_hangs_on() {
    let node = |p: Vec3, up: usize| Node { p, up, r: 0.05, torn: false, dead: 0. };
    // The wood runs off to the side.
    let nodes = [node(Vec3::ZERO, usize::MAX), node(Vec3::X * 3., 0)];
    let limbs = [vec![0, 1]];
    let mut drawn = Held { nodes: &nodes, limbs: &limbs, home: vec![(0, 0), (0, 1)], to: vec![1], main: vec![true], among: AMONG[1] };
    let mut buds: Vec<Bud> = (0..4).map(|j| Bud { at: Vec3::Y * 0.278 * (3 - j) as f32, along: -Vec3::Y, front: Vec3::Z, size: 1.26, id: 0, node: 1, parent: (j > 0).then(|| j - 1), seat: 0. }).collect();
    let (keep, wide) = ([true; 4], [Leafage::Birch.span().x * 1.26 * 0.5; 4]);
    let below = [vec![1], vec![2], vec![3], vec![]];
    assert_eq!(drawn.links(&buds, &keep, &below, &wide).0, [0, 3, 2, 1]);
    let was = buds.clone();
    let by = drawn.hold(0., 1., &mut buds, &keep, &[false; 4], &wide);
    for mut j in 0..4 {
        for _ in 0..4 { if let Some(On::Spray(k, _)) = by[j] { j = k } }
        assert_eq!(by[j], Some(On::Wood), "a spray that leads to no wood: {by:?}");
    }
    assert!(buds[0].at.distance(was[0].at) > 0.1 && (1..4).all(|j| buds[j].at == was[j].at), "the wrong ones moved");
    // Its strand must not count here: each one has to be held where it is now.
    let alone = [vec![], vec![], vec![], vec![]];
    let reach = |j: usize, k: usize| { let (a, b) = buds[k].twig(); on_line(buds[j].at, a, b).distance(buds[j].at) };
    let links = drawn.links(&buds, &keep, &alone, &wide).0;
    assert!(links[1..] == [3, 2, 1] && (2..4).any(|k| reach(0, k) < wide[k]), "{links:?}");
}
#[cfg(test)]
thread_local! {
    /// For each spray of level 1 the one above it on the same strand, if any.
    static HUNG: std::cell::RefCell<Vec<Option<usize>>> = const { std::cell::RefCell::new(vec![]) };
}
/// At level 1 no tuft hangs in the air. Every spray has its twig within 15 cm of drawn wood, or among the leaves of a spray that hangs there: nearer to its twig than half the width of its picture. In three links at most. A hanging strand is one link, as it grows from one place near by too. Measured on the finished mesh.
#[test]
fn no_tuft_hangs_in_the_air() {
    let mut bad = vec![];
    for (h, seed) in [6., 12., 20.].into_iter().flat_map(|h| (1..=12).map(move |s| (h, s))) {
        HUNG.take();
        let t = generate_tree(&TreeParams { bark_size: Some(256), texture_size: 256, ..TreeParams::fit(TreeKind::Birch, h, seed) });
        let (l, above) = (&t.lods[1], HUNG.take());
        assert_eq!(above.len() * 4, l.leaves.pos.len());
        assert!(above.len() > 100, "{h} m, seed {seed}: hardly a leaf");
        let off = |q: Vec3, a: Vec3, b: Vec3| on_line(q, a, b).distance(q);
        // The twig in the middle of each card, as far up as the next spray of a chain hangs.
        let twigs: Vec<[Vec3; 2]> = l.leaves.pos.chunks_exact(4).map(|c| {
            let (a, b) = ((c[0] + c[1]) * 0.5, (c[2] + c[3]) * 0.5);
            [a, a.lerp(b, 0.7)]
        }).collect();
        let wide: Vec<f32> = l.leaves.pos.chunks_exact(4).map(|c| c[0].distance(c[1]) * 0.5).collect();
        let along = |t: &[Vec3; 2]| { let t = *t; (0..=6).map(move |i| t[0].lerp(t[1], i as f32 / 6.)) };
        let edges: Vec<[Vec3; 2]> = l.wood.idx.chunks_exact(3).flat_map(|q| [(0, 1), (1, 2), (2, 0)].map(|(a, b)| [l.wood.pos[q[a] as usize], l.wood.pos[q[b] as usize]])).collect();
        let mut held: Vec<bool> = twigs.iter().map(|t| along(t).any(|q| edges.iter().any(|e| off(q, e[0], e[1]) < 0.15))).collect();
        let on_wood = held.iter().filter(|h| **h).count();
        for link in 1..=3 {
            // The one above comes first in the list.
            for k in 0..held.len() { held[k] |= above[k].is_some_and(|i| held[i] && off(twigs[k][0], twigs[i][0], twigs[i][1]) < wide[i].max(0.15)) }
            if link == 3 { break }
            let was = held.clone();
            for k in (0..held.len()).filter(|&k| !was[k]) {
                held[k] = (0..held.len()).any(|i| was[i] && twigs[k][0].distance_squared(twigs[i][0]) < 2.2 && along(&twigs[k]).any(|q| off(q, twigs[i][0], twigs[i][1]) < wide[i]))
            }
        }
        let loose = held.iter().filter(|h| !**h).count();
        println!("held {h} m, seed {seed}: {loose} of {} sprays loose, {on_wood} on wood, {} + {} triangles", held.len(), l.wood.tris(), l.leaves.tris());
        if loose > 0 { bad.push(format!("{h} m, seed {seed}: {loose}")) }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
/// The thinnest crown that has a leaf near by has one on every level.
#[test]
fn a_few_leaves_stay_on_every_level() {
    for (h, leaves) in [(30., 0.00023), (12., 0.0005), (6., 0.001)] {
        let t = generate_tree(&TreeParams { spread: 2., leaves, bark_size: Some(256), texture_size: 256, ..TreeParams::fit(TreeKind::Birch, h, 1) });
        // Four pictures in a row. Those from the ninth on show limbs, no leaves.
        let n: Vec<usize> = t.lods.iter().map(|l| l.leaves.uv.chunks_exact(4).filter(|c| {
            let q = (c[0] + c[3]) * 2.;
            q.y as usize * 4 + (q.x as usize) < 8
        }).count()).collect();
        println!("sparse {h} m: {n:?} sprays");
        assert!(n.iter().all(|n| *n > 0), "{h} m: {n:?}");
    }
}

// Trace a small number of outer buds back to the leader. Each distant
// picture contains complete paths from one socket, never loose sticks.
// `bare` is the bark of a beech in winter. It has more pictures and more
// twigs on each.
pub(super) fn fans(
    nodes: &[Node],
    stem: usize,
    levels: &mut [HungCards; 3],
    give: &dyn Fn(Vec3) -> f32,
    bare: Option<Vec3>,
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
    let tips: Vec<_> = (stem..nodes.len()).map(|i| (i, nodes[i].p)).collect();
    let horizontal = |p: Vec3| Vec3::new(p.x, 0., p.z);
    let mut ends = Vec::new();
    // Once the horizontal outline is secure, spend the remaining
    // winter pictures on the shoulders of the crown and the low tips.
    let directions = (0..72).map(|k| heading(k as f32 * std::f32::consts::TAU / 72.));
    let slopes = directions
        .clone()
        .step_by(3)
        .flat_map(|v| [v + Vec3::Y * 0.65, v - Vec3::Y * 0.42])
        .filter(|_| bare.is_some());
    for d in directions.chain(slopes) {
        let &(i, q) = tips
            .iter()
            .max_by(|a, b| a.1.dot(d).total_cmp(&b.1.dot(d)))
            .unwrap();
        ends.push((d, i, q));
    }
    let first = if bare.is_some() { 4 } else { 8 };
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
        let shoulders = side_gap < nodes[stem - 1].p.y * 0.006;
        let &(_, j, end) = ends[..if shoulders { ends.len() } else { 72 }]
            .iter()
            .max_by(|a, b| gap(a).total_cmp(&gap(b)))
            .unwrap();
        let top = rays.is_empty() && bare.is_some();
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
                strokes.push((project(nodes[j].p), project(end), 0.002, hex(0xa3998c)))
            }
            while j > root && !visited[j] {
                visited[j] = true;
                let n = &nodes[j];
                strokes.push((project(nodes[n.up].p), project(n.p), n.r, hex(0xa3998c)));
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
        for _ in 0..if bare.is_some() { 16 } else { 5 } {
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
        if let Some(bark) = bare {
            // A small picture stops early. So the thickest come first, and
            // each after the one it grows from. Then nothing hangs loose.
            strokes = nodes
                .iter()
                .zip(&visited)
                .filter(|v| *v.1)
                .map(|(n, _)| (project(nodes[n.up].p), project(n.p), n.r, bark))
                .collect();
            strokes.sort_by(|a, b| b.2.total_cmp(&a.2));
        }
        let lo = strokes
            .iter()
            .map(|(a, b, ..)| a.y.min(b.y))
            .fold(f32::INFINITY, f32::min);
        let hi = strokes
            .iter()
            .map(|(a, b, ..)| a.y.max(b.y))
            .fold(f32::NEG_INFINITY, f32::max);
        let size = Vec2::new(width, (hi - lo).max(0.001));
        let ratio = Leafage::Birch.span() / size;
        for (a, b, r, _) in &mut strokes {
            let map = |p: Vec2| {
                let q = (p - Vec2::new(size.x * 0.5, lo)) * ratio;
                Vec2::new(q.x.max(-0.108), q.y)
            };
            *a = map(*a);
            *b = map(*b);
            *r *= ratio.x.min(ratio.y);
        }
        let slot = first + result.len();
        if bare.is_some() {
            // Keep the cutout clear of both edges. At winter distances
            // include the fine laterals lost when flattening to the midrib.
            let reach = 1.019 + 0.11 / nodes[stem - 1].p.y.max(6.);
            // The first stroke is painted a little inside the edge of the picture, so the picture starts as much further in.
            // Otherwise a limb begins up to 9 cm beside a thin trunk.
            let edge = (0.11 - 0.108) / 0.22;
            let origin = base + ray * (reach * (0.5 - edge)) + Vec3::Y * lo;
            let wind = [give(origin), give(origin + Vec3::Y * size.y)];
            let size = Vec2::new(size.x * reach, size.y);
            // Only for the last level. The one before draws its limbs as wood, and there each limb would stand twice.
            for m in &mut levels[2..] {
                winter::twig_card(m, origin, Vec3::Y, axis.cross(Vec3::Y), size, slot, wind, 0.8);
            }
        } else {
            let origin = base + ray * 0.5 + Vec3::Y * lo;
            card(
                &mut levels[2],
                origin,
                Vec3::Y,
                axis.cross(Vec3::Y),
                size,
                slot,
                0.,
                1,
                axis * 0.5,
                [give(origin), give(origin + Vec3::Y * size.y)],
                0.8,
            );
        }
        result.push(((size.x * size.y).sqrt(), strokes));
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
        let seat = r.range(0.42, 1.);
        let mut at = attached_point(nodes, bends, i, seat);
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
            // Each piece stands across the one above, or a view along both would leave a gap of two.
            let front = previous.map_or(r.dir(), |k: usize| { r.dir(); d.cross(buds[k].front).normalize_or(basis(d).0) });
            buds.push(Bud {
                at,
                along: d,
                front,
                size,
                id,
                node: i,
                parent: previous,
                seat,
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
                    seat,
                });
            }
        }
    }
}

/// Under this turn, 12 degrees, nobody sees a corner.
const CORNER: f32 = 0.2095;
/// What one sees of a corner is how thick the wood is there times how far it turns. Smaller ones than this, in metres, stay.
/// Bare limbs show all their corners. In leaf most are hidden, and a tall tree has no triangles to spare: there the least that counts grows with the height, and each corner still decides alone.
/// So the step from the last leaf to none rounds some corners more. Every limb still ends at the same place.
fn least_seen(h: f32, bare: bool) -> f32 { if bare { 0.008 } else { (h * 0.0012).max(0.008) } }
/// The near level rounds the corners one sees. Each turns into as many small ones as it needs, along the curve that touches the limb before and after the
/// corner. The ends stay where they are, and what grows on the limb sits on the curve.
/// Nothing appears at once: how round a corner is glides with its turn, its thickness and the room beside it.
pub(super) fn curves(limbs: &[Vec<usize>], nodes: &[Node], h: f32, bare: bool) -> Vec<Option<Bend>> {
    let seen = least_seen(h, bare);
    let mut chosen: Vec<Option<Bend>> = vec![None; nodes.len()];
    let mut corners: Vec<(usize, usize, bool)> = limbs[1..].iter().flat_map(|l| l.windows(3).enumerate().map(|(k, w)| (w[1], w[2], k == 0))).collect();
    // A limb starts on the curve of the wood it stands on, so that one comes first.
    corners.sort_unstable();
    for (i, next, first) in corners {
        let up = &nodes[nodes[i].up];
        let a = if first { (chosen[nodes[i].up].map_or(up.p, |b| b.mid.0), socket(nodes[i].r, up.r)) } else { (up.p, up.r) };
        let (b, c) = ((nodes[i].p, nodes[i].r), (nodes[next].p, nodes[next].r));
        let (left, right) = (b.0 - a.0, c.0 - b.0);
        let turn = left.normalize_or(Vec3::Y).angle_between(right.normalize_or(Vec3::Y));
        let need = (turn / CORNER).min(2. * b.1 * turn / seen);
        let need = 1. + (need - 1.) * smoothstep(2., 2.5, left.length().min(right.length()) / b.1.max(1e-6));
        if need > 1. { chosen[i] = Some(Bend::new(a, b, c, next, need)) }
    }
    chosen
}
/// Where the twig cards of the middle and the far level sit: on the curve of the hardest corners.
pub(super) fn bends(limbs: &[Vec<usize>], nodes: &[Node], load: &[f32], h: f32) -> Vec<Option<Bend>> {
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
        chosen[i] = Some(Bend::old(nodes, i, next));
    }
    chosen
}

/// Bark bands run round a limb. On five flat sides they break into a V, so thick limbs near by get more.
pub(super) fn sides(r: f32) -> u32 {
    // From 10 mm of radius on one side more for each 10 mm, up to ten sides.
    5 + ((r * 1000. - 10.) / 10.).ceil().clamp(0., 5.) as u32
}
const RINGS: usize = 5;
#[derive(Clone, Copy)]
pub(super) struct Bend {
    rings: [(Vec3, f32); RINGS],
    n: usize,
    /// The middle of the curve. Whatever grows at this place starts here.
    mid: (Vec3, f32),
    next: usize,
}
impl Bend {
    fn ends(nodes: &[Node], i: usize, next: usize) -> [(Vec3, f32); 3] {
        let n = &nodes[i];
        let (left, right) = (&nodes[n.up], &nodes[next]);
        let span = 0.46 * left.p.distance(n.p).min(right.p.distance(n.p));
        let shoulder = |p: &Node| {
            let t = span / p.p.distance(n.p).max(1e-6);
            (n.p.lerp(p.p, t), lerp(n.r, p.r, t))
        };
        [shoulder(left), (n.p, n.r), shoulder(right)]
    }
    /// Where a limb that stands here starts.
    pub(super) fn middle(&self) -> Vec3 { self.mid.0 }
    /// Each piece touches the curve in its middle, so all corners turn about the same. `need` is how many rings the corner needs. Between two whole numbers
    /// the new ring first lies in the middle of a straight piece, where one does not see it. Then all of them slide to their new places.
    fn new(a: (Vec3, f32), b: (Vec3, f32), c: (Vec3, f32), next: usize, need: f32) -> Bend {
        let mix = |a: (Vec3, f32), b: (Vec3, f32), t: f32| (a.0.lerp(b.0, t), lerp(a.1, b.1, t));
        let span = 0.46 * a.0.distance(b.0).min(c.0.distance(b.0));
        let shoulder = |q: (Vec3, f32)| mix(b, q, span / q.0.distance(b.0).max(1e-6));
        let (a, c) = (shoulder(a), shoulder(c));
        let at = |s: f32, t: f32| mix(mix(a, b, s), mix(b, c, s), t);
        let whole = |k: usize, n: usize| if n == 1 { b } else { at(k as f32 / n as f32, (k + 1) as f32 / n as f32) };
        let n = (need.ceil() as usize).clamp(2, RINGS);
        let (few, new) = (n - 1, n / 2);
        let ease = smoothstep(0., 0.08, need - few as f32);
        let mut rings = [c; RINGS];
        for (k, ring) in rings[..n].iter_mut().enumerate() {
            let before = match k.cmp(&new) {
                std::cmp::Ordering::Less => whole(k, few),
                std::cmp::Ordering::Equal => mix(whole(new - 1, few), if new < few { whole(new, few) } else { c }, 0.5),
                std::cmp::Ordering::Greater => whole(k - 1, few),
            };
            *ring = mix(before, whole(k, n), ease)
        }
        let mid = if n % 2 == 1 { rings[n / 2] } else { mix(rings[n / 2 - 1], rings[n / 2], 0.5 * ease) };
        Bend { rings, n, mid, next }
    }
    fn old(nodes: &[Node], i: usize, next: usize) -> Bend {
        let [a, b, c] = Self::ends(nodes, i, next);
        let mid = ((a.0 + 2. * b.0 + c.0) * 0.25, (a.1 + 2. * b.1 + c.1) * 0.25);
        Bend { rings: [a, mid, c, c, c], n: 3, mid, next }
    }
}

// Both a secondary branch and a spray start on the new arc. Only
// the continuation uses its outgoing shoulder.
fn attached_point(nodes: &[Node], bends: &[Option<Bend>], i: usize, t: f32) -> Vec3 {
    let j = nodes[i].up;
    let a = bends[j].map_or(nodes[j].p, |b| b.mid.0);
    let b = bends[i].map_or(nodes[i].p, |b| b.mid.0);
    // Along the drawn line: out of the curve at its foot, and into the one at its end.
    let mut line = vec![a];
    match bends[j].filter(|k| k.next == i) { Some(k) => line.extend(k.rings[k.n.div_ceil(2)..k.n].iter().map(|r| r.0)), None => line.push(a) }
    match bends[i] { Some(k) => line.extend(k.rings[..k.n / 2].iter().map(|r| r.0)), None => line.push(b) }
    line.push(b);
    let mut far = vec![0.];
    for w in line.windows(2) { far.push(far.last().unwrap() + w[0].distance(w[1])) }
    let last = line.len() - 2;
    let d = t * far[last + 1];
    let k = (0..last).find(|&k| d < far[k + 1]).unwrap_or(last);
    let long = if k == last { line[k].distance(line[k + 1]) } else { far[k + 1] - far[k] };
    line[k].lerp(line[k + 1], (d - far[k]) / long.max(1e-8))
}

pub(super) fn round(pts: &[(Vec3, f32)], l: &[usize], bends: &[Option<Bend>]) -> Vec<(Vec3, f32)> {
    let mut out = vec![pts[0]];
    for j in 1..pts.len() - 1 {
        if let Some(bend) = bends[l[j]] {
            out.extend(&bend.rings[..bend.n])
        } else {
            out.push(pts[j])
        }
    }
    out.push(*pts.last().unwrap());
    if let Some(bend) = bends[l[0]] {
        out[0].0 = bend.mid.0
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

/// A corner one sees becomes small ones of at most 12 degrees, and what grows there sits on the drawn line.
#[test]
fn a_corner_one_sees_is_round_and_carries_its_twigs() {
    for (degrees, rings) in [(8f32, 1), (22., 2), (30., 3), (45., 4)] {
        let mut nodes = vec![];
        let turn = degrees.to_radians();
        let on = Vec3::Y + Vec3::new(turn.sin(), turn.cos(), 0.);
        for (up, p) in [(usize::MAX, Vec3::NEG_Y), (0, Vec3::ZERO), (1, Vec3::Y), (2, on), (2, Vec3::Y + Vec3::Z)] { add(&mut nodes, up, p); }
        for node in &mut nodes { node.r = 0.03 }
        let limbs = [vec![0, 1], vec![1, 2, 3], vec![2, 4]];
        let curve = curves(&limbs, &nodes, 4., true);
        let path = |l: &[usize]| round(&l.iter().map(|&i| (nodes[i].p, nodes[i].r)).collect::<Vec<_>>(), l, &curve);
        let arm = path(&limbs[1]);
        assert_eq!(arm.len(), 2 + rings, "{degrees}");
        assert!(arm.windows(3).all(|w| (w[1].0 - w[0].0).angle_between(w[2].0 - w[1].0) < CORNER + 1e-3), "{degrees}");
        for i in 2..=4 { for k in 0..=20 {
            let p = attached_point(&nodes, &curve, i, k as f32 / 20.);
            let line = if i == 4 { path(&limbs[2]) } else { arm.clone() };
            assert!(seat(&line, p).unwrap().0.distance(p) < 1e-5, "{degrees}, shoot {i}")
        } }
    }
}

/// A birch in leaf is as green from afar as near by, and of the same colour. It is looked at from where one level hands over to the next.
/// Dice choose the sprays that stay, so the mean of twelve trees counts.
#[test]
fn a_birch_in_leaf_keeps_its_green() {
    use rayon::prelude::*;
    let mut bad = vec![];
    for (kind, h) in [TreeKind::Birch, TreeKind::Beech].into_iter().flat_map(|k| [6., 12., 20.].map(|h| (k, h))) {
        let all: Vec<[[f32; 4]; 4]> = (1..=12u32).into_par_iter().map(|seed| {
            let t = generate_tree(&TreeParams { bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(kind, h, seed) });
            // Without the bare trunk below.
            let crown = |m: &MeshData| {
                let mut m = m.clone();
                m.idx = m.idx.chunks_exact(3).filter(|q| m.pos[q[0] as usize].y > h * 0.35).flatten().copied().collect();
                m
            };
            // Share of the frame where one sees leaves, and the mean colour of the whole crown in linear light. The far pictures show the arms too, so the wood counts.
            let look = |level: usize, away: f32| {
                let n = (h * 1.2 * 540. / (away * 22.5f32.to_radians().tan())) as usize;
                let mut sum = [0f32; 5];
                for k in 0..4 {
                    let (sin, cos) = (k as f32 * std::f32::consts::TAU / 8.).sin_cos();
                    let view = (Vec3::new(cos, 0., -sin), Vec3::Y, Vec3::new(sin, 0., cos));
                    for d in far::look(&[(&crown(&t.lods[level].wood), &t.bark.tex), (&t.lods[level].leaves, t.leaves.as_ref().unwrap())], view, Vec2::new(0., h * 0.5), Vec2::splat(h * 0.6), n) {
                        if d.0[3] > 0 {
                            sum[3] += 1.;
                            // Only leaves let light through.
                            sum[4] += (d.2[3] > 40) as u32 as f32;
                            (0..3).for_each(|c| sum[c] += hex(d.0[c] as u32).z)
                        }
                    }
                }
                [sum[0] / sum[3], sum[1] / sum[3], sum[2] / sum[3], sum[4] / (n * n * 4) as f32]
            };
            [look(0, h * 1.6), look(1, h * 1.6), look(1, h * 4.), look(2, h * 4.)]
        }).collect();
        let tris: Vec<usize> = generate_tree(&TreeParams { bark_size: Some(256), texture_size: 256, ..TreeParams::fit(kind, h, 1) }).lods.iter().map(|l| l.wood.tris() + l.leaves.tris()).collect();
        let mean: Vec<[f32; 4]> = (0..4).map(|k| std::array::from_fn(|c| all.iter().map(|t| t[k][c]).sum::<f32>() / 12.)).collect();
        for (a, b, step) in [(0, 1, "level 0 to 1"), (2, 3, "level 1 to 2")] {
            let green = mean[b][3] / mean[a][3];
            // As a screen shows it, 0 to 255. Percent would mislead: a crown has hardly any blue, and a few white limbs double it.
            let [near, far] = [a, b].map(|k| std::array::from_fn::<i32, 3, _>(|c| to_srgb8(mean[k][c]) as i32));
            let each = all.iter().map(|t| t[b][3] / t[a][3]);
            let (thin, full) = (each.clone().fold(f32::MAX, f32::min), each.fold(0., f32::max));
            println!("leafy {kind:?} {h} m, {step}, {tris:?} triangles: {green:.2} times the green one sees, single trees {thin:.3} to {full:.3}, colour {near:?} then {far:?}");
            // A mean can hide one bad tree. `far_cards_show_whole_twigs` adds up all cards of a birch, tree by tree. The cards of a beech hide each other,
            // so that sum says too much there: 1.26 where one sees 1.09. So each single beech has its bar here, on what one sees. The bars stand
            // just outside the worst trees of the day this was written: 0.949 and 1.113 at the first switch, 0.841 and 1.135 at the second.
            let [low, high] = if a > 0 { [0.84, 1.14] } else { [0.94, 1.12] };
            if kind == TreeKind::Beech && !(thin >= low && full <= high) { bad.push(format!("{kind:?} {h} m {step}: a single tree, {thin:.3} to {full:.3}")) }
            // The step one sees close by is the stricter one. At 20 m 0.90 would cost 8619 triangles at level 1, 9 percent more than before, and side by side at 40 m one sees no difference.
            // Level 2 is a little less blue there. Bevy never shows that level.
            let least = if a > 0 || h == 20. { 0.85 } else { 0.9 };
            let most = if a > 0 && h == 20. { 10 } else { 8 };
            if !(least..1.15).contains(&green) || (0..3).any(|c| (near[c] - far[c]).abs() > most) { bad.push(format!("{kind:?} {h} m {step}")) }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Spots of the crown that touch nothing, as one sees them from eight sides: the pixels of each. Gaps of up to `GAP` pixels do not count.
#[cfg(test)]
pub(super) fn lone_spots(wood: &MeshData, leaves: &MeshData, t: &TreeAsset, away: f32) -> Vec<usize> {
    const GAP: i32 = 3;
    let h = t.params.height;
    let reach = h * 0.65;
    // 1080 lines and 45 degrees.
    let n = (2. * reach * 540. / (away * 22.5f32.to_radians().tan())) as usize;
    let mut out = vec![];
    for k in 0..8 {
        let (sin, cos) = (k as f32 * std::f32::consts::TAU / 8.).sin_cos();
        let view = (Vec3::new(cos, 0., -sin), Vec3::Y, Vec3::new(sin, 0., cos));
        let mut on: Vec<bool> = far::look(&[(wood, &t.bark.tex), (leaves, t.leaves.as_ref().unwrap())], view, Vec2::new(0., h * 0.5), Vec2::splat(reach), n).iter().map(|d| d.0[3] > 0).collect();
        // The largest piece is the tree itself.
        let mut spots = vec![];
        for i in 0..on.len() {
            if !on[i] { continue }
            let (mut open, mut size) = (vec![i], 0);
            let first = i;
            on[i] = false;
            while let Some(i) = open.pop() {
                size += 1;
                let (x, y) = ((i % n) as i32, (i / n) as i32);
                for b in (y - GAP - 1).max(0)..=(y + GAP + 1).min(n as i32 - 1) {
                    for a in (x - GAP - 1).max(0)..=(x + GAP + 1).min(n as i32 - 1) {
                        let j = b as usize * n + a as usize;
                        if on[j] { on[j] = false; open.push(j) }
                    }
                }
            }
            spots.push((size, first))
        }
        spots.sort_unstable();
        spots.pop();
        out.extend(spots.iter().map(|s| s.0));
    }
    out
}
/// Seen from eight sides just past the step to level 1, hardly a tuft stands free in the air. Counted are spots of 80 pixels and more, on 13 trees, for each view.
#[test]
fn a_birch_in_leaf_has_hardly_a_lone_spot() {
    use rayon::prelude::*;
    // Before strands got short and their pieces crossed, it was 0.06, 0.17 and 0.54 near by and 0.23, 0.10 and 0.42 at level 1.
    for (h, most) in [(6., [0.12, 0.15]), (12., [0.15, 0.12]), (20., [0.35, 0.05])] {
        let all: Vec<[usize; 2]> = (1..=13u32).into_par_iter().map(|seed| {
            let t = generate_tree(&TreeParams { bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(TreeKind::Birch, h, seed) });
            [0, 1].map(|l| lone_spots(&t.lods[l].wood, &t.lods[l].leaves, &t, h * 1.6).iter().filter(|s| **s >= 80).count())
        }).collect();
        let mean = [0, 1].map(|l| all.iter().map(|n| n[l]).sum::<usize>() as f32 / 104.);
        println!("lone spots {h} m: {mean:.2?} for each view, near and level 1");
        assert!((0..2).all(|l| mean[l] <= most[l]), "{h} m: {mean:.2?}");
    }
}
/// An arm of two pieces with one corner, on a thick stem, and a shoot on the corner. Gives the drawn arm, and places on arm and shoot where buds sit.
#[cfg(test)]
fn one_corner(turn: f32, r: f32, long: f32) -> (Vec<(Vec3, f32)>, Vec<Vec3>) {
    let mut nodes = vec![];
    let corner = Vec3::Y * long;
    for (up, p) in [(usize::MAX, Vec3::NEG_Y), (0, Vec3::ZERO), (1, corner), (2, corner + Vec3::new(turn.sin(), turn.cos(), 0.) * long), (2, corner + Vec3::Z * long)] { add(&mut nodes, up, p); }
    for (k, node) in nodes.iter_mut().enumerate() { node.r = if k < 2 { 0.12 } else { r } }
    let limbs = [vec![0, 1], vec![1, 2, 3], vec![2, 4]];
    let curve = curves(&limbs, &nodes, 6., true);
    let start = |l: &[usize]| l.iter().enumerate().map(|(k, &i)| (nodes[i].p, if k == 0 { (r * 1.25).min(nodes[i].r * 0.9) } else { nodes[i].r })).collect::<Vec<_>>();
    let mut buds = vec![round(&start(&limbs[2]), &limbs[2], &curve)[0].0];
    for i in 2..=4 { for k in 0..=10 { buds.push(attached_point(&nodes, &curve, i, k as f32 / 10.)) } }
    (round(&start(&limbs[1]), &limbs[1], &curve), buds)
}
/// A limb gets round while it grows, by thickness, by its turn and by its length. Nothing on it may jump on the way: not its line, not the shoot, not a bud.
#[test]
fn no_corner_gets_round_at_once() {
    type Way = (&'static str, fn(f32) -> (f32, f32, f32));
    let ways: [Way; 3] = [
        ("thickness", |t| (0.5236, lerp(0.002, 0.06, t), 0.4)),
        ("turn", |t| (lerp(0.07, 1.6, t), 0.03, 0.4)),
        ("length", |t| (0.7, 0.03, lerp(0.03, 0.4, t))),
    ];
    let mut bad = vec![];
    for (name, way) in ways {
        let at = |k: usize| { let (turn, r, long) = way(k as f32 / 6000.); one_corner(turn, r, long) };
        let mut last = at(0);
        for k in 1..=6000 {
            let now = at(k);
            let off = |a: &[(Vec3, f32)], b: &[(Vec3, f32)]| a.iter().map(|q| seat(b, q.0).unwrap().0.distance(q.0)).fold(0., f32::max);
            let gap = off(&last.0, &now.0).max(off(&now.0, &last.0)).max(last.1.iter().zip(&now.1).map(|(a, b)| a.distance(*b)).fold(0., f32::max));
            if gap > 0.001 { bad.push((name, way(k as f32 / 6000.), gap)) }
            last = now;
        }
    }
    assert!(bad.is_empty(), "{} jumps, turn, thickness, length and how far: {:?}", bad.len(), bad);
}
/// The first corner of a thin limb reads the limb's own start, not the thick wood it stands on, and starts where the limb is drawn.
#[test]
fn a_thin_limb_does_not_swell_behind_its_foot() {
    for degrees in [15f32, 22., 30., 45., 80.] {
        let turn = degrees.to_radians();
        let (arm, _) = one_corner(turn, 0.03, 0.4);
        assert!(arm.len() > 3, "{degrees}");
        assert!(arm.iter().all(|q| q.1 <= 0.0375 + 1e-6 && q.1 >= 0.03 - 1e-6), "{degrees}: {:.4?}", arm.iter().map(|q| q.1).collect::<Vec<_>>());
        // The same on a thick arm that is round itself, so the foot is not at its old corner.
        let mut nodes = vec![];
        let (corner, side) = (Vec3::Y, Vec3::Y + Vec3::Z * 0.4);
        for (up, p) in [(usize::MAX, Vec3::NEG_Y), (0, Vec3::ZERO), (1, corner), (2, corner + Vec3::new(1., 1., 0.)), (2, side), (4, side + Vec3::new(0., turn.sin(), turn.cos()) * 0.4)] { add(&mut nodes, up, p); }
        for (k, node) in nodes.iter_mut().enumerate() { node.r = if k < 4 { 0.12 } else { 0.03 } }
        let limbs = [vec![0, 1], vec![1, 2, 3], vec![2, 4, 5]];
        let curve = curves(&limbs, &nodes, 6., true);
        let arm = round(&[(corner, 0.0375), (side, 0.03), (nodes[5].p, 0.03)], &limbs[2], &curve);
        assert!(arm[0].0.distance(corner) > 0.05, "the thick arm is not round");
        assert!(seat(&[arm[0], (side, 0.03)], arm[1].0).unwrap().0.distance(arm[1].0) < 1e-5, "{degrees}: the limb does not leave its foot straight");
        assert!(arm.iter().all(|q| q.1 <= 0.0375 + 1e-6), "{degrees}");
    }
}
