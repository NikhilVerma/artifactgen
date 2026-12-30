//! Low permanent limbs divide the load of the leader. Shoots on their
//! undersides spread sideways, those on top compete for the upper dome.
use super::*;

struct Crown {
    seed: u32,
    nodes: Vec<Node>,
    names: Vec<u32>,
    /// How crooked the arms and their laterals are. 1 is the usual beech.
    gnarl: f32,
    /// How far a bud of an arm stands off its bow, as a share of the way to the next one.
    kink: f32,
}

// One byte each for axis, lateral, fan and extension. Zero reserves the
// parent in each field. Adding buds never renumbers another axis.
impl Crown {
    fn random(&self, name: u32) -> Rng {
        Rng::new((self.seed as u64) << 32 | name as u64)
    }
    fn push(&mut self, up: usize, p: Vec3, name: u32) -> usize {
        let i = self.nodes.len();
        self.nodes.push(Node {
            up,
            p,
            r: 0.,
            torn: false,
            dead: 0.,
        });
        self.names.push(name);
        i
    }

    // Grow a bow in the plane of the light opening, with a sideways
    // sweep and shorter deviations where a new bud takes over.
    fn bow(&mut self, name: u32, from: usize, delta: Vec3, lift: f32, steps: usize) -> usize {
        let mut r = self.random(name | 255);
        let start = self.nodes[from].p;
        let side = Vec3::Y.cross(delta);
        let sweep = r.range(-0.23, 0.23);
        // The new leader reaches up at the crotch, sweeps out of
        // the parent's shade and turns up again towards open sky.
        let axis = Vec3::new(delta.x, 0., delta.z);
        let crook = if steps >= 5 {
            let amount = if steps == 10 { 0.070 } else { 0.045 };
            let steep = smoothstep(0.60, 1.35, delta.y / axis.length().max(1e-5));
            (Vec3::Y * axis.length() * (1. - steep) - axis * (0.55 - 0.98 * steep)
                + side * sweep.signum() * (0.67 + 0.63 * steep))
                * amount
        } else {
            Vec3::ZERO
        };
        // The short fans stay as they are, or their leaves would no longer lie in flat storeys.
        let gnarl = if steps >= 5 { self.gnarl } else { 1. };
        let crook = crook * (0.5 + 0.5 * gnarl);
        let mut i = from;
        for j in 1..=steps {
            let t = j as f32 / steps as f32;
            let bend = 4. * t * (1. - t);
            let wobble = r.dir() * (delta.length() * if steps >= 5 { self.kink } else { 0.28 } / steps as f32 * gnarl);
            let q = start
                + delta * t
                + (Vec3::Y * lift + side * sweep) * bend
                + crook * (bend * (1. - 2. * t) * 2.4)
                + wobble;
            i = self.push(i, q, name | j as u32);
        }
        i
    }
}

fn heading(a: f32) -> Vec3 {
    Vec3::new(a.cos(), 0., a.sin())
}

pub(super) fn grow(p: &TreeParams) -> (Vec<Node>, Vec<u32>) {
    shaped(p, true)
}

/// Before `today` the lowest side branches of an old tree hung lower, shoots stood up like posts from its low arms, and the arms had sharper kinks.
fn shaped(p: &TreeParams, today: bool) -> (Vec<Node>, Vec<u32>) {
    let age = p
        .age
        .filter(|x| x.is_finite())
        .map(|v| v.clamp(0., 1.))
        .unwrap_or(smoothstep(5., 17., p.height));
    let mut tree = Crown {
        seed: p.seed,
        nodes: vec![],
        names: vec![],
        gnarl: p.gnarl.clamp(0., 1.5) / 0.35,
        kink: if today { 0.16 } else { 0.28 },
    };
    let mut r = tree.random(0);
    let start = r.range(0., std::f32::consts::TAU);
    let lean = heading(start + 1.2) * lerp(0.017, 0.09, age);
    let low = 5 + r.int(2);
    let mut i = tree.push(0, Vec3::ZERO, 0);
    for j in 1..=32 {
        let t = j as f32 / 32.;
        let pos = Vec3::Y * t
            + lean * (t * t + 0.42 * (t * 13.).sin() * smoothstep(0.2, 0.55, t))
            + heading(start + j as f32 * 1.37) * 0.011 * t;
        i = tree.push(i, pos, j);
    }
    let width = lerp(0.252, 0.454, age);
    // The first six or so axes share the lower bole. Above them the
    // shorter axes fill the space over the forks and round off the top.
    for a in 0..16 {
        let name = ((a + 1) as u32) << 24;
        let mut r = tree.random(name);
        let basal = a < low;
        let from = if basal {
            5 + a
        } else {
            11 + (a - low) * 16 / (15 - low)
        };
        let at = tree.nodes[from].p;
        let angle = start + 2.399963 * a as f32 + r.range(-0.28, 0.28);
        let u = heading(angle);
        let vigour = r.f();
        let y = if basal {
            at.y + lerp(0.14 + 0.16 * vigour, 0.08 + 0.44 * vigour, age)
        } else {
            at.y + (1. - at.y) * r.range(0.17, 0.61)
        };
        let reach = width
            * lerp(
                1. - 0.93 * at.y,
                (1. - ((y - 0.48) / 0.55).powi(2)).max(0.06).sqrt(),
                age,
            )
            * r.range(0.76, 0.99);
        let end = tree.bow(
            name,
            from,
            u * reach + Vec3::Y * (y - at.y),
            r.range(0.06, 0.21) * reach,
            10,
        );
        for j in 1..=7 {
            let lateral = name | (j << 16);
            let mut r = tree.random(lateral);
            let branch = end - 8 + j as usize;
            let q = tree.nodes[branch].p;
            let side = if j % 2 == 0 { 1. } else { -1. };
            let dir = heading(angle + side * r.range(0.52, 1.35));
            let outer = if basal && j <= 2 {
                lerp(0.20, if today { 0.205 } else { 0.163 }, age) + 0.7 * (at.y - 0.155) + r.range(-0.008, 0.075)
            } else {
                q.y + (1. - q.y)
                    * if j % 3 == 0 {
                        r.range(0.22, 0.47)
                    } else {
                        r.range(-0.11, 0.23)
                    }
            };
            let mut run = (reach * r.range(0.32, 0.64)).min(0.87 * (1. - q.y));
            // Low lateral buds are shaded and send short fans along
            // the lower edge rather than running out past the dome.
            let floor = smoothstep(0.28, 0.155, outer) * age;
            run *= 1. - 0.28 * floor;
            // A shoot can only take over the leader in the open interior.
            // At the edge, sideways growth slows too. Limit the rise by
            // that remaining reach so an outer lateral stays a fan.
            let rim = smoothstep(0.22, 0.77, q.x.hypot(q.z) / width) * age;
            // The low arms lie nearly flat, so their shoots rise at 40 degrees at most.
            let steepest = if basal && today { lerp(1.72, 0.84, age) } else { 1.72 };
            let dy = (outer - q.y).clamp(-0.74 * run, run * lerp(steepest, 0.48, rim));
            let tip = tree.bow(
                lateral,
                branch,
                dir * run + Vec3::Y * dy,
                run * r.range(0.08, 0.26),
                5,
            );
            for k in 1..=4 {
                let fan = lateral | (k << 8);
                let mut r = tree.random(fan);
                let b = tip - 4 + k as usize;
                let s = if k % 2 == 0 { 1. } else { -1. };
                let heading = heading(angle + side * 0.82 + s * r.range(0.48, 1.28));
                let low = smoothstep(0.36, 0.21, tree.nodes[b].p.y) * age;
                let len = run * r.range(0.29, 0.62) * (1. - 0.63 * low);
                let rise = (dy * 0.28 + r.range(-0.28, 0.39) * len)
                    .clamp(-0.04, 0.076)
                    .max(-len * lerp(0.82, 0.08, low));
                tree.bow(fan, b, heading * len + Vec3::Y * rise, len * 0.14, 2);
            }
        }
    }
    for node in &mut tree.nodes {
        // Light competition shortens the outermost extensions.
        let reach = node.p.x.hypot(node.p.z) / width;
        if reach > 0.72 {
            let excess = reach - 0.72;
            let factor = (0.72 + excess / (1. + 2.3 * excess)) / reach;
            node.p.x *= factor;
            node.p.z *= factor;
        }
        node.p *= Vec3::new(p.spread / 0.75, 1., p.spread / 0.75) * p.height;
    }
    (tree.nodes, tree.names)
}

/// The last card, of two triangles, hangs on wood by its foot.
fn held(m: &mut HungCards, at: Vec3) {
    let to = m.idx.len();
    m.hang(to - 6..to, at, None)
}
// At the end of each flat fan the short shoots alternate along the
// extension. The pointed winter forks share the copper twig atlas.
pub(super) fn winter(
    p: &TreeParams,
    nodes: &[Node],
    names: &[u32],
    stem: usize,
    give: &dyn Fn(Vec3) -> f32,
) -> ([HungCards; 3], Fans) {
    let mut levels: [HungCards; 3] = Default::default();
    // Limbs from afar are silver grey, as the bark is.
    let fans = birch::fans(nodes, stem, &mut levels, give, Some(hex(0x6c7473)));
    for (i, &name) in names.iter().enumerate() {
        let fan = name & 255 == 2 && name & 0xff00 != 0;
        let end = ends_bare(name);
        // Twigs also stand along the outer half of the arms, and between the fans of their side branches.
        let side_branch = name & 0xff00 == 0 && name >> 24 != 0 && name & 255 > if name & 0xff_0000 == 0 { 5 } else { 1 } && !end;
        if !(fan || end || side_branch) {
            continue;
        }
        let tip = nodes[i].p;
        let axis = (tip - nodes[nodes[nodes[i].up].up].p).normalize_or(Vec3::Y);
        let cross = axis.cross(Vec3::Y).normalize_or(Vec3::X);
        let forks = if tip.y > p.height * 0.76 {
            4
        } else if tip.y < p.height * 0.28 {
            9
        } else {
            7
        };
        if fan && name & 0xff00 != 4 << 8 {
            // The middle level has no wood for the short side fans. One twig picture stands for each, on the ring it grows from.
            let from = nodes[nodes[i].up].up;
            let at = if name & 0xff00 == 2 << 8 { (nodes[from - 1].p + nodes[from + 1].p) * 0.5 } else { nodes[from].p };
            let reach = (tip - at).length() * 1.3;
            let mut r = Rng::new((p.seed as u64) << 32 | (name + 32) as u64);
            let wind = give(at);
            birch::winter::twig_card(&mut levels[1], at, (tip - at).normalize_or(axis), Vec3::Y + r.dir() * 0.86, Vec2::new(reach * 0.74, reach), r.int(4), [wind, wind + reach * 0.05], 0.83);
            held(&mut levels[1], at);
        }
        // A side branch goes on, so its twigs only stand beside it.
        for j in if side_branch { 1..3 } else { 0..forks } {
            let mut r = Rng::new((p.seed as u64) << 32 | (name + 16 + j) as u64);
            let side = if j % 2 == 0 { 1. } else { -1. };
            let at = if j == 0 || (5..=6).contains(&j) {
                tip
            } else {
                let k = i - (((j - 1) / 2) % 2) as usize;
                nodes[k].p.lerp(nodes[nodes[k].up].p, r.range(0.12, 0.96))
            };
            let along = (axis
                + cross * side * if j == 0 { 0. } else { r.range(0.59, 1.64) }
                + Vec3::Y * r.range(-0.45, 0.65))
            .normalize_or(axis);
            let size = p.height
                * r.range(0.032, 0.064)
                * lerp(1., 0.6, smoothstep(0.78, 1., at.y / p.height));
            let size = size * lerp(0.46, 1., smoothstep(0.13, 0.22, at.y / p.height));
            let wind = give(at);
            birch::winter::twig_card(
                &mut levels[0],
                at,
                along,
                Vec3::Y + r.dir() * 0.86,
                Vec2::new(size * 0.74, size),
                r.int(4),
                [wind, wind + size * 0.04],
                0.83,
            );
            held(&mut levels[0], at);
            // The outer fan continues the lateral at level one. Keep
            // its terminal buds and widen them to cover the short forks.
            if name & 0xff00 == 4 << 8 && matches!(j, 0 | 1 | 2 | 5) || end && matches!(j, 0 | 5) {
                // The middle mesh draws every second ring and the last
                // one. So the twigs start on the line between those.
                let bend = nodes[nodes[i].up].p;
                let shoulder = nodes[nodes[nodes[nodes[i].up].up].up].p;
                let at = if j == 1 || j == 2 {
                    let t = r.range(0.1, 0.9);
                    if j == 1 { shoulder.lerp(bend, t) } else { bend.lerp(tip, t) }
                } else {
                    tip
                };
                let wind = give(at);
                birch::winter::twig_card(
                    &mut levels[1],
                    at,
                    along,
                    Vec3::Y + r.dir() * 0.86,
                    Vec2::new(size * 1.55, size * 1.52),
                    r.int(4),
                    [wind, wind + size * 0.05],
                    0.83,
                );
                held(&mut levels[1], at);
            }
        }
    }
    (levels, fans)
}

// A long arm has the same number of forks as a short one but supports
// more wood. Share the area at each junction by length downstream.
/// No branch gets thinner than `least`.
pub(super) fn taper(nodes: &mut [Node], base: f32, least: f32) {
    // The mature reference starts directly from grow(), before the
    // general thickness pass. Its first radius must also carry load.
    nodes[0].r = base;
    let mut weight = vec![0.; nodes.len()];
    for i in (1..nodes.len()).rev() {
        let parent = nodes[i].up;
        weight[i] +=
            nodes[i].p.distance(nodes[parent].p) * (1.19 - nodes[i].p.y / nodes[32].p.y).max(0.2);
        weight[parent] += weight[i];
    }
    for i in 1..nodes.len() {
        let radius = base * (weight[i] / weight[0]).sqrt();
        // A wide shoulder where a low permanent axis shares the trunk.
        // Ease to the load-bearing radius over the first two extensions.
        let parent = nodes[i].up;
        let shoulder = if i > 32 && parent <= 32 {
            1.24
        } else if parent > 32 && nodes[parent].up <= 32 {
            1.09
        } else {
            1.
        };
        nodes[i].r = (radius * shoulder).max(least).min(nodes[parent].r);
    }
}

// Rank the roots once on the mature framework. Otherwise two almost
// equal limbs can exchange their roots as one overtakes the other.
pub(super) fn pulls(p: &TreeParams) -> Vec<(Vec3, f32)> {
    let old = TreeParams {
        height: 20.,
        age: Some(1.),
        // A stem of your own stays as much stouter or slimmer than usual.
        girth: p.girth * girth(20.) / girth(p.height),
        ..p.clone()
    };
    // The roots follow the arms as they once were, so no foot changes.
    let (mut wood, names) = shaped(&old, false);
    let stem = stem_of(&wood);
    let base = old.height * old.girth * 0.5;
    taper(&mut wood, base, 0.011 * 0.58);
    let pull = |v: Vec3, r: f32| (v, v.x.hypot(v.z) * r * r);
    let mut pulls = vec![pull(wood[stem / 2].p, base)];
    for i in stem..wood.len() {
        if wood[i].up >= stem {
            continue;
        }
        let at = wood[wood[i].up].p;
        let away = (i..wood.len())
            .take_while(|&k| names[k] >> 24 == names[i] >> 24)
            .map(|k| wood[k].p - at)
            .max_by(|a, b| a.x.hypot(a.z).total_cmp(&b.x.hypot(b.z)))
            .unwrap();
        pulls.push(pull(away, wood[i].r));
    }
    pulls
}

/// The trunk of a live beech as a share of its height. Above 10 m it gets stouter.
pub(super) fn girth(height: f32) -> f32 {
    0.040 * (1. + 0.2 * smoothstep(10., 20., height))
}

// Space buds a little further apart once a tree has reached its
// spray budget. The blades keep their length in the larger fan.
pub(super) fn reach(h: f32) -> f32 {
    1. + 0.74 * smoothstep(12., 20., h)
}

/// The end of an arm, and the top of the trunk. No fan grows there, so they need leaves and twigs of their own.
fn ends_bare(name: u32) -> bool {
    name & 0xff_ffff == 10 && name >> 24 != 0 || name == 32
}

/// Where leaves grow besides the fans. The tip of the trunk stands above the crown, so its last three buds carry leaves, or it looks like an antenna.
fn leafy_end(name: u32) -> bool {
    ends_bare(name) || (30..32).contains(&name)
}

/// Which sprays hide each other differs from tree to tree, so the same size for all left single trees a seventh less green at the first change of
/// level. Each tree counts the green one sees on both levels, and its middle sprays grow or shrink towards the near ones by a tenth at most.
pub(super) fn wider(p: &TreeParams, near: &MeshData, middle: &MeshData, tex: &PbrTextures) -> f32 {
    let [near, middle] = [near, middle].map(|m| far::green(m, tex, p.height).max(1) as f32);
    // With leaf pictures of 512 pixels the middle level of an old crown shows 7 to 11 percent less than this count says, with larger ones nothing less. So it aims in between.
    let near = near * (1. + 0.04 * smoothstep(12., 20., p.height));
    // The cover grows a little slower than the area, for sprays also grow over each other. A sparse crown has too few of them to count.
    lerp(1., (near / middle).powf(0.6).clamp(0.9, 1.1), smoothstep(0.2, 0.6, p.leaves))
}

// A fan has a permanent address. Traverse one extension per fan before
// returning to an address, so a sparse crown still keeps all its storeys.
#[allow(clippy::too_many_arguments)]
pub(super) fn summer(
    p: &TreeParams,
    nodes: &[Node],
    names: &[u32],
    gone: &[bool],
    level: usize,
    count: u32,
    give: &dyn Fn(Vec3) -> f32,
    scaffold: &MeshData,
    wide: f32,
) -> HungCards {
    let mut buds: Vec<_> = names
        .iter()
        .enumerate()
        .filter_map(|(i, &name)| ((name & 255 == 2 && name & 0xff00 != 0 || leafy_end(name)) && !gone[i]).then_some(i))
        .collect();
    let mut mesh = HungCards::default();
    if buds.is_empty() {
        return mesh;
    }
    buds.sort_unstable_by_key(|&i| hash_u32(names[i] ^ p.seed));

    // The six lowest axes cover much more ground than the
    // short axes at the top. Revisit their buds before another tier.
    let old = smoothstep(12., 20., p.height);
    let share = [1., 0.36 + 0.054 * old, 0.11][level];
    let per_fan = [4, 2, 2][level];
    let mut order = Vec::new();
    // The middle level may have fewer sprays than buds. So the ends of the wood it draws come first, or they stick out bare.
    if level == 1 {
        order.extend((0..buds.len()).filter(|&k| leafy_end(names[buds[k]]) || names[buds[k]] & 0xff00 == 4 << 8));
    }
    for (k, &i) in buds.iter().enumerate() {
        let weight = if leafy_end(names[i]) {
            3
        } else if names[i] >> 24 <= 6 {
            if unit(hash_u32(names[i] ^ 0x7130)) < old {
                2
            } else {
                3
            }
        } else {
            1
        };
        order.extend(std::iter::repeat_n(k, weight));
    }
    let mut next = vec![0; buds.len()];
    let mut ends = vec![Vec3::ZERO; buds.len() * per_fan];
    // The card that ends there.
    let mut last = vec![0..0; ends.len()];
    let edges: Vec<_> = if level > 0 {
        scaffold
            .idx
            .chunks_exact(3)
            .map(|q| {
                let a = scaffold.pos[q[0] as usize];
                let d = scaffold.pos[q[1] as usize] - a;
                (a, d, d / d.length_squared().max(1e-12))
            })
            .collect()
    } else {
        Vec::new()
    };
    // Keep the sampling budget of the original broadleaf tree. A crown
    // with only a few leaves keeps at least one spray on every level.
    let number = (0..count)
        .filter(|&j| {
            let mut draw = Rng::new((p.seed as u64) << 20 ^ j as u64);
            draw.u32();
            draw.f() <= share
        })
        .count()
        .max(count.min(1) as usize);
    // Young wood may stand a little off the chord drawn for it. More than
    // a pixel or two of air there, and a whole chain of sprays seems to float.
    let gap = 0.02 * (1. - old) * smoothstep(0., 0.2, p.leaves);
    let mut cards = Vec::new();
    // The trunk stays clear near the soil: a spray there stands alone. What would grow from it goes too.
    let clear = lerp(0.03, 0.13, old) * p.height * smoothstep(0., 0.2, p.leaves);
    let mut cut = vec![false; ends.len()];
    for accepted in 0..number {
        let bud = order[accepted % order.len()];
        let i = buds[bud];
        let ordinal = next[bud];
        next[bud] += 1;
        // A much larger old fan already spans the space beside
        // its neighbours. Start another side shoot on the wood instead
        // of stringing extensions along the outside of the dome.
        let spreading = level < 2 && unit(hash_u32(names[i] ^ 0x51ed)) < old;
        let chain = if spreading {
            if level == 0 { 3 } else { 2 }
        } else if level == 1 {
            4
        } else {
            8
        };
        let piece = (ordinal / per_fan) % chain;
        let fork = ordinal % per_fan + ordinal / (chain * per_fan) * per_fan;
        let joint = bud * per_fan + fork % per_fan;

        // Each short lateral owns a plane. Its next shoot starts at the
        // end of the painted axis, three quarters of the way up the card.
        let mut r = Rng::new((p.seed as u64) << 32 | ((names[i] & !255) | fork as u32) as u64);
        let tip = nodes[i].p;
        let elbow = nodes[nodes[i].up].p;
        let root = nodes[nodes[nodes[i].up].up].p;
        let axis = (tip - root).normalize_or(Vec3::X);
        let heading = axis.with_y(0.).normalize_or(Vec3::X);
        let side = heading.cross(Vec3::Y);
        // Trace the terminal fan back along its lateral to the arm.
        let mut shoulder = nodes[nodes[i].up].up;
        while names[shoulder] & 0xff_0000 != 0 {
            shoulder = nodes[shoulder].up;
        }
        let arm = nodes[shoulder].p;
        let turn = [0., 1.16, -1.16, 2.12, -2.12][fork % 5] + r.range(-0.48, 0.48);
        let stem = if spreading && fork >= per_fan {
            // Pick a joint along the lateral, favouring the outer half.
            let mut branch = nodes[nodes[i].up].up;
            let length = ((names[i] >> 8) & 255) as usize + 1;
            let back = r.int(length);
            for _ in 0..back.min(r.int(length)) {
                branch = nodes[branch].up;
            }
            nodes[branch].p.lerp(nodes[nodes[branch].up].p, r.f())
        } else {
            match fork % 5 {
                0 => tip,
                1 => {
                    if level == 1 {
                        arm.lerp(nodes[nodes[shoulder].up].p, r.f())
                    } else {
                        elbow.lerp(tip, r.range(0.18, 0.97))
                    }
                }
                2 => arm.lerp(nodes[nodes[shoulder].up].p, r.f()),
                4 => {
                    let mut branch = nodes[nodes[i].up].up;
                    for _ in 0..r.int(((names[i] >> 8) & 255) as usize + 1) {
                        branch = nodes[branch].up;
                    }
                    nodes[branch].p.lerp(nodes[nodes[branch].up].p, r.f())
                }
                _ => root.lerp(elbow, r.range(0.09, 0.92)),
            }
        };
        // A distant chord may omit the whole short twig. Re-seat
        // its first bud on the wood actually drawn at this level.
        let at = if piece != 0 {
            ends[joint]
        } else if level == 1 {
            let mut nearest = stem;
            let mut best = f32::MAX;
            for &(a, d, inv) in &edges {
                let q = a + d * (stem - a).dot(inv).clamp(0., 1.);
                let delta = stem.distance_squared(q);
                if delta < best {
                    nearest = q;
                    best = delta;
                }
                if best < 0.01 * (1. - old) {
                    break;
                }
            }
            nearest + (stem - nearest).clamp_length_max(gap)
        } else {
            stem
        };
        if piece == 0 {
            // Too little light reaches the inside of an old crown, so part of its shoots die there. That lets the light through to the others.
            let out = at.with_y(0.).length() / (0.6 * p.spread * p.height);
            let deep = smoothstep(0.75, 0.35, out.hypot((at.y / p.height - 0.58) / 0.42));
            cut[joint] = unit(hash_u32(names[i] ^ fork as u32 ^ 0x51ade)) < 0.55 * deep * old * smoothstep(0., 0.2, p.leaves);
        }
        cut[joint] |= at.y < clear;
        if cut[joint] {
            ends[joint] = at;
            continue;
        }
        let radial = at.with_y(0.).normalize_or(heading);
        // Seek light to either side of the arm. All fans facing
        // straight out would turn edge-on together at eye height.
        let turn_out = r.range(-1.54, 1.54);
        let light = radial * turn_out.cos() + radial.cross(Vec3::Y) * turn_out.sin();
        let paired = level == 1 && reach(p.height) >= 1.5;
        let tilt = r.range(0., if paired { 0.98 } else { 0.70 });
        let normal = Vec3::Y + light * tilt;
        let mut r = Rng::new(
            (p.seed as u64) << 32 | ((names[i] & !255) | ordinal as u32) as u64 ^ 0x7ee8_f020,
        );
        let turn = turn + r.range(-0.39, 0.39);
        let slot = match level {
            0 => r.int(NEAR),
            _ => NEAR + (level - 1) * 3 + r.int(3),
        };
        let young = if level == 1 {
            // The leaning sprays of a tree of middle height show a little more green than the near ones, those of an old one a little less. `wider` does the rest for each tree.
            lerp(0.837, 1., smoothstep(6., 10., p.height)) * (1. - 0.045 * smoothstep(6., 12., p.height) * smoothstep(20., 12., p.height) + 0.015 * old)
        } else if level == 2 {
            lerp(0.94, 1., smoothstep(6., 10., p.height))
        } else {
            1.
        };
        let span = if level == 2 {
            1. + 0.17 * old
        } else {
            reach(p.height)
        };
        let scale = (beech_scale(slot, span) * young * span * if level == 1 { wide } else { 1. }).min(0.8 * p.height);
        let size = Leafage::Beech.span() * scale;
        let mut flat = heading * turn.cos() + side * turn.sin();
        // Later extensions run sideways when they reach the rim.
        // Split the tier into left and right sprays rather than poles.
        let rim = smoothstep(0.41, 0.56, at.with_y(0.).length() / (p.height * p.spread));
        if flat.dot(radial) > 0. && piece > 0 {
            let across = radial.cross(Vec3::Y);
            let sign = if flat.dot(across) > 0. { 1. } else { -1. };
            flat = flat
                .lerp(across * sign, (0.94 - 0.55 * old) * rim)
                .normalize_or(across * sign);
        }
        // The uppermost twigs sit across the top of the dome. When a
        // long outer fork leans up it carries the next spray clear of it.
        let crest = old * smoothstep(0.74, 0.93, at.y / p.height);
        let slope = flat.dot(normal);
        let direction = (flat - Vec3::Y * lerp(slope, 0.09 + 0.33 * slope, crest)).normalize();
        // Each spray leans its own way, or they join into shelves. At the rim they lean more and hang, at the top they stand up.
        let top = smoothstep(0.72, 0.95, at.y / p.height);
        let steep = 1. + 0.7 * rim.max(top);
        let roll = r.range(0.09, 0.35) * steep * if r.chance(0.5) { 1. } else { -1. };
        let normal = glam::Quat::from_axis_angle(direction, roll) * normal;
        let across = direction.cross(normal).normalize_or(side);
        let pitch = r.range(-0.12, 0.20) + 0.24 * rim * (1. - top) - 0.50 * top * r.f();
        let turn = glam::Quat::from_axis_angle(across, -pitch);
        let (direction, normal) = (turn * direction, turn * normal);
        let wind = give(at);
        let away = (at / p.height - Vec3::Y * 0.55).normalize_or(Vec3::Y);
        let (start, from) = (mesh.pos.len(), mesh.idx.len());
        let wind = [wind, wind + size.y * 0.045];
        // The outer part yields to its own weight, low in the crown most of all, and both sides hang a little.
        let low = smoothstep(0.59, 0.25, at.y / p.height);
        let (arch, fall) = (r.range(0.19, 0.42) + 0.28 * low, r.range(0.14, 0.36));
        if level == 0 {
            ends[joint] = sagging(&mut mesh, at, direction, normal, size, slot, arch, fall, away * 0.21, wind);
        } else {
            // From afar two triangles must do. The whole card leans as far as the near spray hangs, and it folds along the line between its triangles.
            card(&mut mesh, at, direction, normal, size, slot, (1. - KNEE) * arch.sin(), 1, away * 0.21, wind, 1.);
            let fold = normal.normalize_or(Vec3::Y) * (size.x * 0.25 * fall);
            for (k, up) in [(0, 1.), (1, -1.), (2, -1.), (3, 1.)] {
                mesh.pos[start + k] += fold * up;
            }
        }
        let faces = from..mesh.idx.len();
        let before = std::mem::replace(&mut last[joint], faces.clone());
        mesh.hang(faces, at, (piece != 0).then_some(before));
        let end = mesh.pos.len();
        let middle = |n: usize| (mesh.pos[n] + mesh.pos[n + 1]) * 0.5;
        if level > 0 {
            // The painted bud lies three quarters up the middle of the card. There the fold lifts it off the straight line, onto this triangle.
            ends[joint] = (mesh.pos[start] + mesh.pos[start + 3] * 2. + mesh.pos[start + 2]) * 0.25;
        }
        if level == 2 {
            // Inside a full crown the leaves of its neighbours hide where a spray starts. At the rim and in a sparse crown one sees it, so there it moves.
            // An old crown has little drawn wood near its rim. Sprays moved there would stand alone, so they stay.
            let out = at.with_y(0.).length() / (0.6 * p.spread * p.height);
            let hidden = out.hypot((at.y / p.height - 0.58) / 0.42) < 0.8;
            let stays = (hidden || old > 0.5) && unit(hash_u32(names[i] ^ ordinal as u32 ^ 0x5ea7)) < smoothstep(0.05, 0.3, p.leaves);
            cards.push(Far { at, end: middle(end - 2), half: size.x * 0.5, long: size.y, stays });
        }
    }
    if level == 2 {
        hold(&mut mesh, &cards, &edges, 0.12f32.min(0.02 * p.height), give);
    }
    mesh
}

/// Where the ridge of a near spray bends, as a share of its length, and where its sides begin.
const KNEE: f32 = 0.43;
const SIDES: f32 = 0.18;

/// One near spray: five triangles, a roof along its twig that hangs towards the tip. `arch` is the angle of the outer part,
/// `fall` how far the sides drop for each metre across. Returns the bud where the next spray starts.
#[allow(clippy::too_many_arguments)]
fn sagging(m: &mut MeshData, at: Vec3, along: Vec3, n: Vec3, size: Vec2, k: usize, arch: f32, fall: f32, soft: Vec3, give: [f32; 2]) -> Vec3 {
    let side = along.cross(n).normalize_or(basis(along).0);
    let n = side.cross(along);
    let first = m.pos.len() as u32;
    let (sin, cos) = arch.sin_cos();
    let knee = along * size.y * KNEE;
    for (u, v) in [(0f32, 0f32), (-1., SIDES), (1., SIDES), (0., KNEE), (-1., 1.), (1., 1.)] {
        let outer = v > KNEE;
        let (along, up) = if outer { (along * cos - n * sin, n * cos + along * sin) } else { (along, n) };
        let p = at + if outer { knee + along * size.y * (v - KNEE) } else { along * size.y * v } + side * (u * size.x * 0.5) - up * (u.abs() * size.x * 0.5 * fall);
        let face = (up + side * (u * (fall + 0.12))).normalize();
        let nn = (face + soft).normalize_or(face);
        let t = (side - nn * side.dot(nn)).normalize_or(basis(nn).0);
        m.push(p, nn, foliage::slot(k, u, v), t.extend(if nn.cross(t).dot(along) > 0. { -1. } else { 1. }), Vec2::new(lerp(give[0], give[1], v).clamp(0., 0.99), 1.));
    }
    let v = |i: u32| m.pos[(first + i) as usize];
    let bud = v(3).lerp((v(4) + v(5)) * 0.5, (0.75 - KNEE) / (1. - KNEE));
    m.idx.extend([0, 2, 3, 0, 3, 1, 2, 5, 3, 3, 5, 4, 3, 4, 1].map(|i| first + i));
    bud
}

struct Far {
    at: Vec3,
    end: Vec3,
    half: f32,
    long: f32,
    stays: bool,
}

/// The last level draws no laterals, so a spray can start in the open air. In a sparse crown one sees that.
/// There, sprays that touch neither wood nor each other's leaves move to the nearest wood that is drawn, with all that hang on them.
fn hold(
    mesh: &mut MeshData,
    cards: &[Far],
    edges: &[(Vec3, Vec3, Vec3)],
    near: f32,
    give: &dyn Fn(Vec3) -> f32,
) {
    let wood = |q: Vec3| {
        edges
            .iter()
            .map(|&(a, d, inv)| a + d * (q - a).dot(inv).clamp(0., 1.))
            .min_by(|a, b| a.distance_squared(q).total_cmp(&b.distance_squared(q)))
            .unwrap_or(q)
    };
    // All sprays that start on one of these, or on one that does.
    let follow = |held: &mut [bool], mut todo: Vec<usize>| {
        let mut all = vec![];
        while let Some(i) = todo.pop() {
            all.push(i);
            let c = &cards[i];
            let axis = c.end - c.at;
            let inv = axis / axis.length_squared().max(1e-12);
            for (j, q) in cards.iter().enumerate() {
                if !held[j] && (c.at + axis * (q.at - c.at).dot(inv).clamp(0., 1.)).distance(q.at) < c.half {
                    held[j] = true;
                    todo.push(j);
                }
            }
        }
        all
    };
    let seats: Vec<Vec3> = cards.iter().map(|c| wood(c.at) - c.at).collect();
    let mut held: Vec<bool> = seats.iter().map(|d| d.length() <= near).collect();
    let first = (0..cards.len()).filter(|&i| held[i]).collect();
    follow(&mut held, first);
    while let Some(i) = (0..cards.len())
        .filter(|&i| !held[i])
        .min_by(|&a, &b| seats[a].length_squared().total_cmp(&seats[b].length_squared()))
    {
        held[i] = true;
        if cards[i].stays {
            continue;
        }
        for j in follow(&mut held, vec![i]) {
            let wind = give(cards[j].at + seats[i]);
            for k in 0..4 {
                mesh.pos[j * 4 + k] += seats[i];
                mesh.aux[j * 4 + k].x = (wind + cards[j].long * 0.045 * (k / 2) as f32).clamp(0., 0.99);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_flush_starts_on_the_first() {
        let p = TreeParams::fit(TreeKind::Beech, 20., 1);
        let (nodes, names) = grow(&p);
        let gone = vec![false; nodes.len()];
        let m = summer(
            &p,
            &nodes,
            &names,
            &gone,
            0,
            9000,
            &|_| 0.,
            &MeshData::default(),
            1.,
        );
        // Five for each spray, less those near the soil and in the shade inside the crown.
        assert!(m.tris() <= 45000 && m.tris() > 33000, "{}", m.tris());
        // The root of each fan lies on a wood segment or the
        // extension bud of a previously drawn short shoot.
        let mut tips: Vec<Vec3> = Vec::new();
        for shot in m.pos.chunks_exact(6) {
            let start = shot[0];
            let on_shoot = tips.iter().any(|tip| start.distance_squared(*tip) < 1e-10);
            if !on_shoot {
                assert!(
                    nodes.iter().skip(1).any(|n| {
                        let a = nodes[n.up].p;
                        let axis = n.p - a;
                        let t = (start - a).dot(axis) / axis.length_squared().max(1e-12);
                        start.distance_squared(a + axis * t.clamp(0., 1.)) < 1e-10
                    }),
                    "floating spray at {start}"
                );
            }
            tips.push(shot[3].lerp((shot[4] + shot[5]) * 0.5, (0.75 - KNEE) / (1. - KNEE)));
        }
    }
}

/// Leaves of a beech that stand free in the air, seen from eight sides just past the step to each far level. Counted as for a birch: spots of 80 pixels and more, on 13 trees, for each view.
/// Near by the bars are those of the birch. On the far levels we chose 0.35 and 0.27, for the eye accepts that: the trees on the pictures judges took 46 to 2
/// had 0.35, 0.31 and 0.29 on level 1 at 6, 12 and 20 m. The last level was on none of them; there it is the worst of the same day.
/// At 6 m the last level has 0.35: accepted for the green, not voted. Larger sprays there would hang together, but show too much green at the second change.
/// Loose far sprays stay on the list.
/// In a full crown many sprays of the last level start in the open air. Inside the crown the others hide that. This shows whether one sees it at the rim.
#[test]
fn a_beech_in_leaf_has_hardly_a_lone_spot() {
    use rayon::prelude::*;
    let mut bad = vec![];
    for (h, most) in [(6., [0.12, 0.35, 0.35]), (12., [0.15, 0.35, 0.27]), (20., [0.35, 0.35, 0.27])] {
        let all: Vec<[[usize; 2]; 3]> = (1..=13u32).into_par_iter().map(|seed| {
            let t = generate_tree(&TreeParams { bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(TreeKind::Beech, h, seed) });
            // The last level is seen from two and a half times as far, so the same tuft has 13 pixels there instead of 80.
            [(0, 1.6), (1, 1.6), (2, 4.)].map(|(l, away)| {
                let spots = birch::lone_spots(&t.lods[l].wood, &t.lods[l].leaves, &t, h * away);
                [80, 13].map(|size| spots.iter().filter(|s| **s >= size).count())
            })
        }).collect();
        for (l, step) in ["near", "level 1", "level 2"].into_iter().enumerate() {
            let [mean, small] = [0, 1].map(|k| all.iter().map(|n| n[l][k]).sum::<usize>() as f32 / 104.);
            println!("lone spots, beech of {h} m, {step}: {mean:.2} for each view, {small:.2} with those of 13 pixels");
            // From two and a half times as far a tuft of the same size has 13 pixels.
            let seen = if l == 2 { small } else { mean };
            if seen > most[l] { bad.push((h, step, seen, most[l])) }
        }
    }
    assert!(bad.is_empty(), "height, level, lone spots, allowed: {bad:?}");
}

/// `gnarl` makes the arms and laterals of a live beech crooked. The trunk and the short fans don't change.
#[test]
fn gnarl_bends_the_arms() {
    for h in [6., 12., 20.] {
        let mut bend = [0f32; 3];
        for seed in [1, 2, 3, 23] {
            let trees = [0., 0.35, 1.].map(|gnarl| grow(&TreeParams { gnarl, ..TreeParams::fit(TreeKind::Beech, h, seed) }));
            for (sum, (nodes, names)) in bend.iter_mut().zip(&trees) {
                assert!(nodes[..=32].iter().zip(&trees[1].0).all(|(a, b)| a.p == b.p), "the trunk moved");
                let low = nodes[33..].iter().map(|n| n.p.y).fold(f32::MAX, f32::min);
                assert!(low > 0.03 * h, "a branch {low} m above the soil at {h} m, seed {seed}");
                let turns: Vec<f32> = (33..nodes.len()).filter(|&i| names[i] & 0xff00 == 0 && names[i] & 255 > 1).map(|i| {
                    let up = nodes[i].up;
                    (nodes[i].p - nodes[up].p).angle_between(nodes[up].p - nodes[nodes[up].up].p)
                }).collect();
                *sum += turns.iter().sum::<f32>() / turns.len() as f32 / 4.;
            }
        }
        println!("{h} m: arms and laterals turn {bend:.3?} at each bud, for gnarl 0, 0.35 and 1");
        assert!(bend[0] < 0.8 * bend[1] && bend[2] > 1.3 * bend[1], "{h} m: {bend:?}");
    }
}

#[cfg(test)]
mod levels {
    use super::*;

    /// A crown with a few leaves keeps some on every level, and none of them hangs in the air.
    #[test]
    fn a_sparse_crown_hangs_on_its_wood() {
        let mut bad = vec![];
        for (h, seed, leaves) in [(20., 44, 0.0002), (20., 1, 0.0002), (12., 2, 0.0005), (6., 1, 0.002), (20., 3, 0.004), (12., 23, 0.01), (20., 2, 0.03), (6., 3, 0.05), (6., 1, 1.), (12., 2, 1.), (20., 3, 1.)] {
            let t = generate_tree(&TreeParams { leaves, bark_size: Some(256), texture_size: 256, ..TreeParams::fit(TreeKind::Beech, h, seed) });
            assert!(t.lods[0].leaves.tris() > 0);
            for level in [1, 2] {
                let m = &t.lods[level];
                let cards: Vec<(Vec3, Vec3, f32)> = m.leaves.pos.chunks_exact(4).map(|q| ((q[0] + q[1]) * 0.5, (q[2] + q[3]) * 0.5, q[0].distance(q[1]) * 0.5)).collect();
                let near = |a: Vec3, b: Vec3, q: Vec3| (a + (b - a) * ((q - a).dot(b - a) / a.distance_squared(b).max(1e-12)).clamp(0., 1.)).distance(q);
                let off: Vec<f32> = cards.iter().map(|c| m.wood.idx.chunks_exact(3).flat_map(|f| [(f[0], f[1]), (f[1], f[2])]).map(|(a, b)| near(m.wood.pos[a as usize], m.wood.pos[b as usize], c.0)).fold(f32::MAX, f32::min)).collect();
                // A few leaves alone must sit right on the wood.
                let mut held: Vec<bool> = off.iter().map(|d| *d < if leaves < 0.001 { 0.02 } else { 0.15 }).collect();
                let mut todo: Vec<usize> = (0..cards.len()).filter(|&i| held[i]).collect();
                while let Some(i) = todo.pop() {
                    for j in 0..cards.len() { if !held[j] && near(cards[i].0, cards[i].1, cards[j].0) < cards[i].2 * 1.01 { held[j] = true; todo.push(j) } }
                }
                let loose = held.iter().filter(|v| !**v).count();
                println!("{h} m seed {seed}, leaves {leaves}, level {level}: {} cards, {loose} loose, farthest from wood {:.2} m", cards.len(), off.iter().copied().fold(0., f32::max));
                // In a full crown the last level may start a spray among its neighbours. See `hold`.
                if cards.is_empty() || loose > 0 && (level == 1 || leaves <= 0.05) { bad.push((h, seed, leaves, level, cards.len(), loose)) }
            }
        }
        assert!(bad.is_empty(), "height, seed, leaves, level, cards, loose: {bad:?}");
    }

    fn sample(h: f32, seed: u32) -> TreeAsset {
        generate_tree(&TreeParams {
            bark_size: Some(256),
            texture_size: 512,
            ..TreeParams::fit(TreeKind::Beech, h, seed)
        })
    }

    #[test]
    fn three_links_to_drawn_wood() {
        for h in [6., 12., 20.] {
            for seed in [1, 2, 3, 23] {
                let t = sample(h, seed);
                let m = &t.lods[1];
                // Where the root and the bud of each picture lie on the triangles as they are drawn, found by their place in the picture.
                let twigs: Vec<_> = m
                    .leaves
                    .idx
                    .chunks_exact(6)
                    .map(|f| {
                        let first = *f.iter().min().unwrap() as usize;
                        let uv = &m.leaves.uv[first..first + 4];
                        let [root, bud] = [0., 0.75].map(|v| {
                            let want = ((uv[0] + uv[1]) * 0.5).lerp((uv[2] + uv[3]) * 0.5, v);
                            f.chunks_exact(3)
                                .find_map(|t| {
                                    let [a, b, c] = [t[0], t[1], t[2]].map(|i| (m.leaves.uv[i as usize], m.leaves.pos[i as usize]));
                                    let (ab, ac, aw) = (b.0 - a.0, c.0 - a.0, want - a.0);
                                    let whole = ab.perp_dot(ac);
                                    let (s, t) = (aw.perp_dot(ac) / whole, ab.perp_dot(aw) / whole);
                                    (s > -1e-3 && t > -1e-3 && s + t < 1.001).then(|| a.1 + (b.1 - a.1) * s + (c.1 - a.1) * t)
                                })
                                .expect("no triangle shows this place")
                        });
                        (root, bud)
                    })
                    .collect();
                let mut held: Vec<_> = twigs
                    .iter()
                    .map(|&(at, _)| {
                        m.wood.idx.chunks_exact(3).any(|f| {
                            let a = m.wood.pos[f[0] as usize];
                            let axis = m.wood.pos[f[1] as usize] - a;
                            let t = (at - a).dot(axis) / axis.length_squared().max(1e-12);
                            at.distance_squared(a + axis * t.clamp(0., 1.)) < 0.15 * 0.15
                        })
                    })
                    .collect();
                for _ in 0..3 {
                    let prior = held.clone();
                    for (i, &(a, _)) in twigs.iter().enumerate() {
                        if !held[i] {
                            held[i] = twigs
                                .iter()
                                .enumerate()
                                .any(|(j, &(_, b))| prior[j] && a.distance(b) < 5e-4)
                        }
                    }
                }
                assert!(
                    !held.is_empty() && held.iter().all(|&x| x),
                    "loose tuft at {h} m seed {seed}"
                );
            }
        }
    }

    #[test]
    fn green_at_first_switch() {
        for h in [6., 12., 20.] {
            let mut totals = [0usize; 2];
            for seed in [1, 2, 3, 23] {
                let t = sample(h, seed);
                // Both levels use one frame. Include the wood and
                // count the three side views, excluding the overhead tile.
                let mut frame = MeshData::default();
                frame.pos = vec![
                    Vec3::splat(-0.66 * h).with_y(-0.1 * h),
                    Vec3::splat(0.66 * h).with_y(1.1 * h),
                ];
                let green: [usize; 2] = std::array::from_fn(|l| {
                    let m = &t.lods[l];
                    let view = FarTree::draw(
                        &[
                            (&frame, &t.bark.tex),
                            (&m.wood, &t.bark.tex),
                            (&m.leaves, t.leaves.as_ref().unwrap()),
                        ],
                        1024,
                        &|_| 0.,
                    );
                    view.tex.albedo.mips[0]
                        .chunks_exact(4)
                        .enumerate()
                        .filter(|(i, c)| {
                            (*i / 1024 < 512 || *i % 1024 < 512)
                                && c[3] >= 128
                                && c[1] as u16 > c[0] as u16 + 10
                        })
                        .count()
                });
                let ratio = green[1] as f32 / green[0] as f32;
                println!("{h} m seed {seed}: {green:?}, {ratio:.3}");
                assert!((0.9..=1.1).contains(&ratio), "{h} m seed {seed}: {ratio}");
                for l in 0..2 {
                    totals[l] += green[l]
                }
            }
            let ratio = totals[1] as f32 / totals[0] as f32;
            println!("four seeds at {h} m: {ratio:.3}");
            assert!((0.9..=1.1).contains(&ratio), "{h} m, {ratio}");
        }
    }
}

/// `girth` is the girth one sees, in life and after death. A live tree of any height is as thick as it was when `fit` gave each beech 0.040 and its trunk quietly grew stouter above 10 m.
#[test]
fn girth_is_the_girth_one_sees() {
    // The last one is a girth somebody saved when `fit` still gave every beech 0.040.
    for (h, girth, metres) in [(6., None, 0.24), (10., None, 0.40), (15., None, 0.66), (20., None, 0.96), (28., None, 1.344), (20., Some(0.040), 0.80)] {
        let small = |p: TreeParams| generate_tree(&TreeParams { bark_size: Some(256), texture_size: 256, girth: girth.unwrap_or(p.girth), ..p });
        let live = small(TreeParams::fit(TreeKind::Beech, h, 2));
        let dead = small(TreeParams::fit(TreeKind::Beech, h, 2).dead());
        for (t, what) in [(&live, "live"), (&dead, "dead")] {
            assert!((t.trunk * 2. - t.params.height * t.params.girth).abs() < 1e-4, "{what}, {h} m: girth says {}, trunk is {}", h * t.params.girth, t.trunk * 2.);
            assert!((t.trunk * 2. - metres).abs() < 1e-4, "{what}, {h} m: {} m thick, not {metres}", t.trunk * 2.);
            // Measured on the wood itself, just above the roots.
            let y = t.trunk * t.foot.top;
            let ring: Vec<Vec3> = t.lods[0].wood.pos.iter().copied().filter(|p| p.x.hypot(p.z) < metres && (p.y - y).abs() < 0.04 * h).collect();
            let wide = |d: Vec3| { let v = ring.iter().map(|p| p.dot(d)); v.clone().fold(f32::MIN, f32::max) - v.fold(f32::MAX, f32::min) };
            let seen = (0..8).map(|k| wide(heading(k as f32 * 0.3927))).sum::<f32>() / 8.;
            println!("{what} beech of {h} m: {metres} m by its girth, {seen:.3} m measured above the roots");
            assert!((0.8..1.15).contains(&(seen / metres)), "{what}, {h} m: {seen} m seen, not {metres}");
        }
    }
}

#[cfg(test)]
mod bare {
    use super::*;
    use rayon::prelude::*;

    fn sample_params(h: f32, seed: u32) -> TreeParams {
        TreeParams { leaves: 0., bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(TreeKind::Beech, h, seed) }
    }
    fn sample(h: f32, seed: u32) -> TreeAsset {
        generate_tree(&sample_params(h, seed))
    }

    /// How far a point is from the wood of a mesh. Inside the wood it is 0.
    fn from_wood(m: &MeshData, q: Vec3) -> f32 {
        // Cut the wood at the height of the point, and count how often the cut runs round it.
        let (mut turns, mut gap) = (0f32, f32::MAX);
        for f in m.idx.chunks_exact(3) {
            let v = [f[0], f[1], f[2]].map(|i| m.pos[i as usize]);
            for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
                let d = b - a;
                gap = gap.min((a + d * ((q - a).dot(d) / d.length_squared().max(1e-12)).clamp(0., 1.)).distance(q));
            }
            let (mut into, mut out) = (None, None);
            for (a, b) in [(v[0], v[1]), (v[1], v[2]), (v[2], v[0])] {
                if (a.y < q.y) != (b.y < q.y) {
                    let p = a.lerp(b, (q.y - a.y) / (b.y - a.y));
                    if a.y < q.y { into = Some(p) } else { out = Some(p) }
                }
            }
            if let (Some(a), Some(b)) = (into, out) {
                let (a, b) = (Vec2::new(a.x - q.x, a.z - q.z), Vec2::new(b.x - q.x, b.z - q.z));
                turns += a.perp_dot(b).atan2(a.dot(b)) / std::f32::consts::TAU;
            }
        }
        if turns.abs() > 0.5 { 0. } else { gap }
    }

    /// Every twig of a bare beech starts on wood that its level draws, and so does every limb on the far pictures.
    #[test]
    fn no_winter_twig_hangs_in_the_air() {
        let mut bad = vec![];
        // The last ones are crooked, or have a thin trunk somebody set by hand.
        for (h, girth, gnarl) in [(6., 0.040, 0.35), (12., 0.0408, 0.35), (20., 0.048, 0.35), (12., 0.0408, 1.), (20., 0.015, 0.35)] {
            let seen: Vec<_> = [1, 2, 3, 23].into_par_iter().map(|seed| {
                let t = generate_tree(&TreeParams { girth, gnarl, ..sample_params(h, seed) });
                let sheet = &t.leaves.as_ref().unwrap().albedo;
                let (n, cell) = (sheet.size as usize, sheet.size as usize / SIDE);
                [0, 1, 2].map(|level| {
                    let l = &t.lods[level];
                    let (mut twigs, mut limbs) = (vec![], vec![]);
                    let mut begins = [None::<(usize, usize)>; 4];
                    for (q, uv) in l.leaves.pos.chunks_exact(4).zip(l.leaves.uv.chunks_exact(4)) {
                        let mid = (uv[0] + uv[3]) * 0.5 * SIDE as f32;
                        let (sx, sy) = (mid.x as usize, mid.y as usize);
                        // Where the limb starts: its first columns that are not see-through.
                        let on = &|x: usize, y: usize| sheet.mips[0][((sy * cell + y) * n + sx * cell + x) * 4 + 3] >= 128;
                        let place = &|x: usize, y: usize| {
                            let p = Vec2::new((sx * cell + x) as f32 + 0.5, (sy * cell + y) as f32 + 0.5) / n as f32;
                            q[0] + (q[1] - q[0]) * ((p.x - uv[0].x) / (uv[1].x - uv[0].x)) + (q[2] - q[0]) * ((p.y - uv[0].y) / (uv[2].y - uv[0].y))
                        };
                        if sy * SIDE + sx < 4 {
                            // Measured where the painted twig begins, not at the edge of its card.
                            let (x, y) = *begins[sy * SIDE + sx].get_or_insert_with(|| {
                                let foot = ((uv[0] + uv[1]) * 0.5 * SIDE as f32 - Vec2::new(sx as f32, sy as f32)) * cell as f32;
                                let far = |p: &(usize, usize)| Vec2::new(p.0 as f32 + 0.5, p.1 as f32 + 0.5).distance_squared(foot);
                                (0..cell * cell).map(|o| (o % cell, o / cell)).filter(|&(x, y)| on(x, y)).min_by(|a, b| far(a).total_cmp(&far(b))).unwrap()
                            });
                            twigs.push(from_wood(&l.wood, place(x, y)));
                            continue;
                        }
                        let columns: Vec<usize> = (0..cell).filter(|&x| (0..cell).any(|y| on(x, y))).collect();
                        let out = |x: usize| place(x, 0).with_y(0.).length();
                        let first = *[columns[0], *columns.last().unwrap()].iter().min_by(|a, b| out(**a).total_cmp(&out(**b))).unwrap();
                        // A branch that runs back past the trunk is painted flat on the first column, above or below the start. So look at the first fiftieth of the picture.
                        let start = columns.iter().filter(|x| x.abs_diff(first) <= cell / 50);
                        limbs.push(start.flat_map(|&x| (0..cell).filter(move |&y| on(x, y)).map(move |y| (x, y))).map(|(x, y)| from_wood(&l.wood, place(x, y))).fold(f32::MAX, f32::min));
                    }
                    (twigs, limbs)
                })
            }).collect();
            for level in 0..3 {
                let twigs: Vec<f32> = seen.iter().flat_map(|t| t[level].0.clone()).collect();
                let limbs: Vec<f32> = seen.iter().flat_map(|t| t[level].1.clone()).collect();
                let most = |v: &[f32]| v.iter().copied().fold(0., f32::max);
                println!("{h} m, girth {girth}, gnarl {gnarl}, level {level}: {} twigs, at most {:.3} m from wood; {} limbs on pictures, at most {:.3} m", twigs.len(), most(&twigs), limbs.len(), most(&limbs));
                // Four trees: each has thousands of twigs near by, hundreds on the middle level, and only whole limbs on the last. No other level has painted limbs, or each limb would stand there twice.
                assert!(twigs.len() > [4000, 400, 0][level] || level == 2, "{h} m, level {level}: only {} twigs", twigs.len());
                assert!(if level == 2 { limbs.len() >= 20 } else { limbs.is_empty() }, "{h} m, level {level}: only {} limbs", limbs.len());
                // The trunk of the last level has few rings, so it runs a little beside the real one. One sees that level from four tree heights on,
                // and from there this is two pixels.
                if most(&twigs) > 0.004 * h || most(&limbs) > [0.004, 0.004, 0.006][level] * h { bad.push((h, girth, gnarl, level, most(&twigs), most(&limbs))) }
            }
        }
        assert!(bad.is_empty(), "height, girth, gnarl, level, farthest twig, farthest limb: {bad:?}");
    }

    /// The limbs on the far pictures stay in one piece on every size, down to 8 pixels.
    #[test]
    fn limbs_on_winter_pictures_stay_in_one_piece() {
        let mut bad = vec![];
        for (h, seed) in [(6., 1), (12., 2), (20., 3), (20., 23)] {
            let t = sample(h, seed);
            let used: Vec<usize> = (4..SLOTS).filter(|k| t.lods[2].leaves.uv.chunks_exact(4).any(|c| {
                let q = (c[0] + c[3]) * 0.5 * SIDE as f32;
                q.y as usize * SIDE + q.x as usize == *k
            })).collect();
            assert!(used.len() > 5, "{h} m seed {seed} has only {} pictures", used.len());
            let sheet = &t.leaves.as_ref().unwrap().albedo;
            for (level, mip) in sheet.mips.iter().enumerate() {
                let cell = (sheet.size as usize / SIDE) >> level;
                if cell < 8 { break }
                for &k in &used {
                    let mut on: Vec<bool> = (0..cell * cell).map(|o| mip[4 * ((k / SIDE * cell + o / cell) * cell * SIDE + k % SIDE * cell + o % cell) + 3] >= 128).collect();
                    let mut pieces = 0;
                    while let Some(first) = on.iter().position(|v| *v) {
                        pieces += 1;
                        let mut todo = vec![first];
                        while let Some(i) = todo.pop() {
                            if !std::mem::take(&mut on[i]) { continue }
                            let (x, y) = (i % cell, i / cell);
                            for b in y.saturating_sub(1)..=(y + 1).min(cell - 1) { for a in x.saturating_sub(1)..=(x + 1).min(cell - 1) { todo.push(b * cell + a) } }
                        }
                    }
                    if pieces != 1 { bad.push((h, seed, k, cell, pieces)) }
                }
            }
        }
        assert!(bad.is_empty(), "height, seed, picture, its pixels, pieces: {bad:?}");
    }
}

/// Twigs of a bare beech whose branch one cannot see, from eight sides at one and a half tree heights.
#[test]
fn bare_twigs_hang_on_wood_one_can_see() {
    use rayon::prelude::*;
    for h in [6f32, 12., 20.] {
        let all: Vec<[usize; 2]> = (1..=13u32).into_par_iter().map(|seed| {
            let t = generate_tree(&TreeParams { leaves: 0., bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(TreeKind::Beech, h, seed) });
            let spots = birch::lone_spots(&t.lods[0].wood, &t.lods[0].leaves, &t, h * 1.5);
            [80, 30].map(|size| spots.iter().filter(|s| **s >= size).count())
        }).collect();
        println!("bare beech {h} m: {:.2?} loose spots for each view, of 80 pixels and of 30", [0, 1].map(|k| all.iter().map(|n| n[k]).sum::<usize>() as f32 / 104.));
    }
}
