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
    limbs: &[Vec<usize>],
    load: &[f32],
    give: &dyn Fn(Vec3) -> f32,
) -> ([HungCards; 3], Fans) {
    let mut levels: [HungCards; 3] = Default::default();
    // Where the middle level draws each branch: straight from every second ring to the next, and it starts on the line of its parent.
    // The rings before and after, how far a node is between them, and how long one step is.
    let mut line = vec![None; nodes.len()];
    let (mut home, mut drawn) = (vec![0; nodes.len()], vec![vec![]; limbs.len()]);
    for (k, l) in limbs.iter().enumerate().skip(1) {
        l[1..].iter().for_each(|&i| home[i] = k);
        if load[l[1]] < 2. || names[l[1]] & 0xff00 != 0 { continue }
        let last = l.len() - 1;
        let mut pts: Vec<(Vec3, f32)> = l.iter().enumerate().filter(|(j, _)| j % 2 == 0 || *j == last).map(|(_, &i)| (nodes[i].p, 0.)).collect();
        if let Some(on) = seat(&drawn[home[l[0]]], pts[0].0) { pts[0] = on }
        for (j, &i) in l.iter().enumerate().skip(1) {
            let a = (j - 1) / 2;
            let steps = (a * 2 + 2).min(last) - a * 2;
            line[i] = Some((pts[a].0, pts[a + 1].0, (j - a * 2) as f32 / steps as f32, 1. / steps as f32));
        }
        drawn[k] = pts;
    }
    // Limbs from afar are silver grey, as the bark is.
    let fans = birch::fans(nodes, stem, &mut levels, give, Some(hex(0x6c7473)));
    for (i, &name) in names.iter().enumerate() {
        let fan = name & 255 == 2 && name & 0xff00 != 0;
        // The tip of the trunk stands above the crown. Without twigs on its last buds it looks like an antenna.
        let end = leafy_end(name);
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
            // The middle level draws these branches too. Bare they look like sticks. One twig on each ring, left and right in turn.
            if side_branch && j == 1 + (name & 1) && let Some((a, b, here, step)) = line[i] {
                // Dice of its own, so the near twigs stay as they are.
                let mut r = Rng::new((p.seed as u64) << 32 | (name + 48 + j) as u64);
                let at = a.lerp(b, here - step * r.range(0.1, 0.9));
                let wind = give(at);
                birch::winter::twig_card(&mut levels[1], at, along, Vec3::Y + r.dir() * 0.86, Vec2::new(size * 1.35, size * 1.32), r.int(4), [wind, wind + size * 0.05], 0.83);
                held(&mut levels[1], at);
            }
            // The end twig of the trunk runs along the trunk and hides on it, and its other twigs only grew near by. So on the middle level the tip was a bare rod.
            // Its rings lie on the true line of the trunk, so they start where the near ones do.
            if (30..=32).contains(&name) && j > 0 {
                let mut r = Rng::new((p.seed as u64) << 32 | (name + 48 + j) as u64);
                let wind = give(at);
                birch::winter::twig_card(&mut levels[1], at, along, Vec3::Y + r.dir() * 0.86, Vec2::new(size * 1.35, size * 1.32), r.int(4), [wind, wind + size * 0.05], 0.83);
                held(&mut levels[1], at);
            }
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

/// How solid a smaller copy of a sheet is at a place, blended between its pixels as a graphics card does it. 0.5 and more shows.
fn solid(sheet: &Tex, level: usize, p: Vec2) -> f32 {
    let n = (sheet.size as usize >> level).max(1);
    let q = p * n as f32 - 0.5;
    let (at, f) = (q.floor(), q - q.floor());
    let on = |x: f32, y: f32| sheet.mips[level][((at.y + y).clamp(0., n as f32 - 1.) as usize * n + (at.x + x).clamp(0., n as f32 - 1.) as usize) * 4 + 3] as f32 / 255.;
    lerp(lerp(on(0., 0.), on(1., 0.), f.x), lerp(on(0., 1.), on(1., 1.), f.x), f.y)
}
/// So many pixels across is the smallest copy of a twig picture whose whole twig the cut keeps.
pub(super) const SMALLEST: usize = 4;
/// The four corners round each of the four twig pictures, in the order of a card and as shares of it: across, then up from its foot. The rows are
/// level, the sides lean, and none leaves the card. A place between two copies blends them, so it shows only if one of the two does. Smaller copies
/// have thicker twigs and softer edges, so every copy from `least` pixels on counts.
pub(super) fn cuts(sheet: &Tex, least: usize) -> [[Vec2; 4]; 4] {
    std::array::from_fn(|k| {
        let (low, high) = (foliage::slot(k, -1., 0.), foliage::slot(k, 1., 1.));
        let on_card = |p: Vec2| ((p - low) / (high - low)).clamp(Vec2::ZERO, Vec2::ONE);
        let corner = Vec2::new((k % SIDE) as f32, (k / SIDE) as f32) / SIDE as f32;
        // The left and the right end of every row that shows something.
        let mut ends: Vec<(f32, f32, f32)> = vec![];
        for level in 0..sheet.mips.len() {
            let cell = (sheet.size as usize >> level) / SIDE;
            if cell < least.max(1) { break }
            // Large copies: every solid pixel, out to the middle of the next one, where the blend ends. Small ones: the blend itself, eight steps a pixel.
            let fine = if cell > 64 { 1 } else { 8 };
            let step = 1. / (cell * fine * SIDE) as f32;
            // The edge of a blend lies less than a step from the last place that shows.
            let reach = 1.;
            for y in 0..cell * fine {
                let place = |x: usize| corner + (Vec2::new(x as f32, y as f32) + 0.5) * step;
                let row = || (0..cell * fine).filter(|x| solid(sheet, level, place(*x)) >= 0.5);
                let (Some(a), Some(b)) = (row().next(), row().next_back()) else { continue };
                for up in [-reach, reach] { ends.push((on_card(place(a) + Vec2::Y * up * step).y, on_card(place(a) - Vec2::X * reach * step).x, on_card(place(b) + Vec2::X * reach * step).x)) }
            }
        }
        if ends.is_empty() { return [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE] }
        let (from, to) = ends.iter().fold((1f32, 0f32), |m, e| (m.0.min(e.0), m.1.max(e.0)));
        // Of all lines that keep a side's ends inside, the one that cuts off most. `way` is 1 on the left and -1 on the right.
        let side = |way: f32, at: &dyn Fn(&(f32, f32, f32)) -> f32| {
            (-40..=40).map(|s| s as f32 * 0.025).filter_map(|lean| {
                let foot = ends.iter().map(|e| (at(e) - lean * (e.0 - from)) * way).fold(f32::MAX, f32::min) * way;
                let top = foot + lean * (to - from);
                ((0. ..=1.).contains(&foot) && (0. ..=1.).contains(&top)).then_some((foot, top))
            }).max_by(|a, b| ((a.0 + a.1) * way).total_cmp(&((b.0 + b.1) * way))).unwrap_or(if way > 0. { (0., 0.) } else { (1., 1.) })
        };
        let (left, right) = (side(1., &|e| e.1), side(-1., &|e| e.2));
        [Vec2::new(left.0, from), Vec2::new(right.0, from), Vec2::new(left.1, to), Vec2::new(right.1, to)]
    })
}
/// The twig cards of the middle level before the last cut on this thread, so a test compares with the true ones.
#[cfg(test)]
thread_local! { pub(super) static UNCUT: std::cell::RefCell<Option<MeshData>> = const { std::cell::RefCell::new(None) } }
/// Cuts the air off the twig cards. They stay in their plane, so a twig stays where it is, and hangs where it hung.
pub(super) fn trim(m: &mut MeshData, hangs: &mut [Hang], cuts: &[[Vec2; 4]; 4]) {
    let before = m.pos.clone();
    for c in (0..m.pos.len()).step_by(4) {
        let mid = (m.uv[c] + m.uv[c + 3]) * 0.5 * SIDE as f32;
        let k = mid.y as usize * SIDE + mid.x as usize;
        let Some(cut) = cuts.get(k) else { continue };
        let (pos, uv, aux) = ([0, 1, 2, 3].map(|i| m.pos[c + i]), [0, 1, 2, 3].map(|i| m.uv[c + i]), [0, 1, 2, 3].map(|i| m.aux[c + i]));
        let below = (m.below.len() == m.pos.len()).then(|| [0, 1, 2, 3].map(|i| m.below[c + i]));
        for (i, q) in cut.iter().enumerate() {
            m.pos[c + i] = pos[0].lerp(pos[1], q.x).lerp(pos[2].lerp(pos[3], q.x), q.y);
            m.uv[c + i] = uv[0].lerp(uv[1], q.x).lerp(uv[2].lerp(uv[3], q.x), q.y);
            m.aux[c + i] = aux[0].lerp(aux[1], q.x).lerp(aux[2].lerp(aux[3], q.x), q.y);
            if let Some(b) = below { m.below[c + i] = lerp(lerp(b[0], b[1], q.x), lerp(b[2], b[3], q.x), q.y) }
        }
    }
    hang::follow(m, &before, hangs)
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
                            // The sides of a twig card lean.
                            let up = (p.y - uv[0].y) / (uv[2].y - uv[0].y);
                            q[0] + (q[2] - q[0]) * up + (q[1] - q[0]) * ((p.x - uv[0].x - (uv[2].x - uv[0].x) * up) / (uv[1].x - uv[0].x))
                        };
                        if sy * SIDE + sx < 4 {
                            // Measured where the painted twig begins, not at the edge of its card.
                            let (x, y) = *begins[sy * SIDE + sx].get_or_insert_with(|| {
                                // The foot of the whole card, before its air is cut off.
                                let foot = (foliage::slot(sy * SIDE + sx, 0., 0.) * SIDE as f32 - Vec2::new(sx as f32, sy as f32)) * cell as f32;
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

/// How much twig one sees round the wood of a bare crown, near by and on the middle level, where the one takes over from the other.
#[cfg(test)]
mod veil {
    use super::*;
    use crate::tree::hang::{HangsOn, Spot};
    use rayon::prelude::*;

    /// Pixels of the whole tree and of its wood alone, from three sides at the first change of level on a screen of 1080 lines.
    fn cover(t: &TreeAsset, wood: &MeshData, twigs: &MeshData) -> [f32; 2] {
        let h = t.params.height;
        let reach = h * 0.65;
        let n = (2. * reach * 540. / (h * 1.5 * 22.5f32.to_radians().tan())) as usize;
        let sheet = t.leaves.as_ref().unwrap();
        let mut sum = [0f32; 2];
        for k in 0..3 {
            let (sin, cos) = (k as f32 * std::f32::consts::PI / 3.).sin_cos();
            let view = (Vec3::new(cos, 0., -sin), Vec3::Y, Vec3::new(sin, 0., cos));
            for (s, parts) in sum.iter_mut().zip([&[(wood, &t.bark.tex), (twigs, sheet)][..], &[(wood, &t.bark.tex)]]) {
                *s += far::look(parts, view, Vec2::new(0., h * 0.5), Vec2::splat(reach), n).iter().filter(|d| d.0[3] > 0).count() as f32
            }
        }
        sum
    }
    fn bare(h: f32, seed: u32) -> TreeAsset {
        generate_tree(&TreeParams { leaves: 0., bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(TreeKind::Beech, h, seed) })
    }
    /// The same tree, and the twig cards of its middle level before the cut.
    fn bare_and_whole(h: f32, seed: u32) -> (TreeAsset, MeshData) {
        let t = bare(h, seed);
        let whole = UNCUT.take().expect("nothing was cut");
        let cut = &t.lods[1].leaves;
        assert!(whole.idx == cut.idx && whole.pos.iter().zip(&cut.pos).any(|(a, b)| a.distance(*b) > 0.01), "nothing was cut");
        (t, whole)
    }
    /// One stands close to the near twigs, and a foot is one or two pixels thick. The wind bends a card at its corners only, so with other corners a foot
    /// sways a little differently, and in pictures some came off their branch. So only the middle level is cut, and the last one has no such cards.
    #[test]
    fn near_twigs_keep_their_whole_cards() {
        for (h, seed) in [(6., 11), (12., 2), (20., 44)] {
            let t = bare(h, seed);
            let full = |m: &MeshData| (0..m.pos.len()).step_by(4).filter(|&c| {
                let mid = (m.uv[c] + m.uv[c + 3]) * 0.5 * SIDE as f32;
                let k = mid.y as usize * SIDE + mid.x as usize;
                k < 4 && [(-1., 0.), (1., 0.), (-1., 1.), (1., 1.)].into_iter().enumerate().all(|(i, (u, v))| m.uv[c + i].distance(foliage::slot(k, u, v)) < 1e-6)
            }).count();
            let cards = [0, 1].map(|l| t.lods[l].leaves.pos.len() / 4);
            assert_eq!([0, 1].map(|l| full(&t.lods[l].leaves)), [cards[0], 0], "{h} m seed {seed}: whole cards near by and on the middle level, of {cards:?}");
            let last = &t.lods[2].leaves;
            assert!((0..last.pos.len()).step_by(4).all(|c| { let mid = (last.uv[c] + last.uv[c + 3]) * 0.5 * SIDE as f32; mid.y as usize * SIDE + mid.x as usize >= 4 }), "twig cards on the last level");
        }
    }
    /// What the cut takes away of a twig as a graphics card shows it: blended between pixels and between two copies.
    #[test]
    fn a_cut_card_shows_the_whole_twig() {
        let mut bad = vec![];
        for (h, seed) in [(6., 1), (12., 2), (20., 23)] {
            let t = bare(h, seed);
            let sheet = &t.leaves.as_ref().unwrap().albedo;
            for least in [16, SMALLEST, 2] {
                let cuts = cuts(sheet, least);
                let area = cuts.iter().map(|c| (c[1].x - c[0].x + c[3].x - c[2].x) * 0.5 * (c[2].y - c[0].y)).sum::<f32>() / 4.;
                // For each size on the screen, in pixels across a picture: the share of the shown twig that the cut takes.
                let mut lost = vec![];
                let largest = (sheet.size as usize / SIDE) as f32;
                for half in 0..=(largest.log2() as usize * 2) {
                    let lod = half as f32 * 0.5;
                    let (mut shown, mut gone) = (0, 0);
                    for (k, c) in cuts.iter().enumerate() {
                        let (low, high) = (foliage::slot(k, -1., 0.), foliage::slot(k, 1., 1.));
                        for (x, y) in (0..192 * 192).map(|o| (o % 192, o / 192)) {
                            let p = (Vec2::new(x as f32, y as f32) + 0.5) / 192.;
                            let uv = low + (high - low) * p;
                            let (a, b) = (lod.floor() as usize, (lod.ceil() as usize).min(sheet.mips.len() - 1));
                            if lerp(solid(sheet, a, uv), solid(sheet, b, uv), lod.fract()) < 0.5 { continue }
                            shown += 1;
                            let up = (p.y - c[0].y) / (c[2].y - c[0].y);
                            if !(0. ..=1.).contains(&up) || p.x < lerp(c[0].x, c[2].x, up) || p.x > lerp(c[1].x, c[3].x, up) { gone += 1 }
                        }
                    }
                    let size = largest / 2f32.powf(lod);
                    lost.push((size, gone as f32 / shown.max(1) as f32));
                    if least == SMALLEST && size >= SMALLEST as f32 && gone > 0 { bad.push((h, size, gone, shown)) }
                }
                println!("cut down to {least} pixels, {h} m: {area:.2} of the cards is left; lost at a size of {}", lost.iter().filter(|l| l.1 > 0. || l.0 <= 8.).map(|l| format!("{:.1} px {:.1} %", l.0, l.1 * 100.)).collect::<Vec<_>>().join(", "));
            }
        }
        assert!(bad.is_empty(), "height, size, lost, shown: {bad:?}");
    }
    /// A cut takes the foot of a card, but the record still names the place where it hangs, and the card sways there as before.
    #[test]
    fn a_cut_card_hangs_where_it_hung() {
        let mut m = HungCards::default();
        birch::winter::twig_card(&mut m, Vec3::new(1., 2., 0.5), Vec3::new(0.3, 1., 0.2).normalize(), Vec3::Z, Vec2::new(0.4, 0.5), 1, [0.1, 0.13], 0.83);
        held(&mut m, Vec3::new(1., 2., 0.5));
        let (first, bud) = (0..m.idx.len(), (m.pos[2] + m.pos[3]) * 0.5);
        birch::winter::twig_card(&mut m, bud, Vec3::Y, Vec3::X, Vec2::new(0.3, 0.4), 2, [0.13, 0.15], 0.83);
        let to = m.idx.len();
        m.hang(first.end..to, bud, Some(first));
        let HungCards { mut mesh, mut hangs } = m;
        let sway = |m: &MeshData, s: &Spot| (0..3).map(|k| m.aux[s.corners[k] as usize].x * s.shares[k]).sum::<f32>();
        let spots = |h: &[Hang]| h.iter().flat_map(|h| [Some(h.by), if let HangsOn::Spray(s) = h.on { Some(s) } else { None }]).flatten().collect::<Vec<_>>();
        let look = |m: &MeshData, h: &[Hang]| spots(h).iter().map(|s| (s.at(&m.pos), sway(m, s))).collect::<Vec<_>>();
        let (before, old) = (look(&mesh, &hangs), mesh.pos.clone());
        trim(&mut mesh, &mut hangs, &[[Vec2::new(0.3, 0.1), Vec2::new(0.8, 0.1), Vec2::new(0.2, 0.9), Vec2::new(0.6, 0.9)]; 4]);
        assert!(before.len() == 3 && mesh.pos.iter().zip(&old).all(|(a, b)| a.distance(*b) > 0.01), "nothing was cut");
        for ((p, s), (q, r)) in before.iter().zip(look(&mesh, &hangs)) { assert!(p.distance(q) < 1e-5 && (s - r).abs() < 1e-5, "{p} {s}, now {q} {r}") }
    }
    /// Of the pixels that show the tree with whole cards, the share that is gone with cut ones, and the share that is new.
    fn flips(whole: impl Iterator<Item = bool>, cut: impl Iterator<Item = bool>) -> [f32; 2] {
        let (mut all, mut gone, mut new) = (0, 0, 0);
        for (a, b) in whole.zip(cut) {
            all += a as usize;
            gone += (a && !b) as usize;
            new += (b && !a) as usize
        }
        [gone, new].map(|v| v as f32 / all.max(1) as f32)
    }
    /// Set before these trees were looked at: in each single view the tree may grow or shrink by 1.5 percent, and 6 percent of its pixels may change.
    fn much([gone, new]: [f32; 2]) -> bool { (gone - new).abs() > 0.015 || gone + new > 0.06 }
    const TREES: [(f32, u32); 9] = [(6., 1), (12., 2), (20., 23), (6., 5), (6., 11), (12., 7), (12., 14), (20., 8), (20., 31)];

    /// The same tree with whole and with cut cards, as one sees it on level 1, and from where the sun stands. These pictures and the
    /// baked ones pick their copy of a sheet by the size of each triangle, and cut ones are smaller. So single pixels change both ways. A graphics
    /// card picks by the pixel and shows no difference, see the test above.
    #[test]
    fn a_bare_crown_looks_the_same_with_cut_cards() {
        let rows: Vec<_> = TREES.into_par_iter().flat_map_iter(|(h, seed)| {
            let (t, full) = bare_and_whole(h, seed);
            let (l, sheet) = (&t.lods[1], t.leaves.as_ref().unwrap());
            let mut out = vec![];
            for away in [1.6f32, 2.6, 4.] {
                let reach = h * 0.65;
                let n = (2. * reach * 540. / (h * away * 22.5f32.to_radians().tan())) as usize;
                for (name, eye) in [("side", Vec3::X), ("back", Vec3::new(0.5, 0.2, -1.)), ("sun", Vec3::new(-2., 3., 3.))] {
                    let eye = eye.normalize();
                    let right = Vec3::Y.cross(eye).normalize();
                    let see = |m: &MeshData| far::look(&[(&l.wood, &t.bark.tex), (m, sheet)], (right, eye.cross(right), eye), Vec2::new(0., h * 0.5 * eye.cross(right).y), Vec2::splat(reach), n);
                    let (a, b) = (see(&full), see(&l.leaves));
                    out.push((h, seed, 1, away, name, flips(a.iter().map(|d| d.0[3] > 0), b.iter().map(|d| d.0[3] > 0))));
                }
            }
            out
        }).collect();
        for r in &rows { println!("cut cards, {} m seed {}, level {} from {} heights, {}: {:.2} % gone, {:.2} % new", r.0, r.1, r.2, r.3, r.4, r.5[0] * 100., r.5[1] * 100.) }
        let bad: Vec<_> = rows.iter().filter(|r| much(r.5)).collect();
        assert!(bad.is_empty(), "{} of {} views change too much: {bad:.3?}", bad.len(), rows.len());
    }
    /// Each view of the turning picture on its own. It is baked from level 1 before the cards are cut, so the cut never shows there.
    #[test]
    fn a_far_picture_shows_as_much_with_cut_cards() {
        let mut bad = vec![];
        for (h, seed) in TREES {
            let (t, full) = bare_and_whole(h, seed);
            let l = &t.lods[1];
            let mut above = l.wood.clone();
            above.pos.iter_mut().for_each(|p| p.y = p.y.max(-0.04 - 0.38 * p.x.hypot(p.z)));
            let again = far::Turning::draw(&[(&above, &t.bark.tex), (&full, t.leaves.as_ref().unwrap())], 2048, 0., h * 4.);
            assert!((again.wide - t.turning.wide).abs() < 1e-3 * h && (again.tall - t.turning.tall).abs() < 1e-3 * h, "{h} m: another frame");
            let maps = [again.tex.albedo, t.turning.tex.albedo.clone()].map(|mut m| { m.unpack(); m });
            assert_eq!(maps[0].size, maps[1].size);
            let turns = far::TURNS as usize;
            let n = maps[0].size as usize;
            let cell = n / turns;
            let cells: Vec<[f32; 2]> = (0..turns * turns).map(|k| {
                let on = |i: usize| { let m = &maps[i].mips[0]; (0..cell * cell).map(move |o| m[((k / turns * cell + o / cell) * n + k % turns * cell + o % cell) * 4 + 3] >= 128) };
                flips(on(0), on(1))
            }).collect();
            let most = |f: &dyn Fn(&[f32; 2]) -> f32| cells.iter().map(f).fold(0., f32::max) * 100.;
            println!("cut cards, {h} m seed {seed}, turning picture, worst of {} views: together {:.2} %, difference {:.2} %", cells.len(), most(&|c| c[0] + c[1]), most(&|c| (c[0] - c[1]).abs()));
            bad.extend(cells.iter().enumerate().filter(|c| much(*c.1)).map(|(k, c)| (h, seed, k, *c)));
        }
        assert!(bad.is_empty(), "{} views change too much: {bad:.3?}", bad.len());
    }
    /// `tree_at` of wind.wesl in full wind, for a bare tree at the origin. The wind asks for the direction, the speed and `stretch`.
    /// The shader itself runs in `nothing_comes_off_a_tree_in_the_wind`.
    fn blown(p: Vec3, give: f32, t: f32, (dir, swings, stretch): (Vec2, f32, f32)) -> Vec3 {
        let across = Vec2::new(-dir.y, dir.x);
        let ground = Vec2::new(p.x, p.z) * stretch;
        let (q, c) = (ground.dot(dir), ground.dot(across));
        // Gusts in trees are slower and lower than in grass, whose wave is not stretched.
        let (pace, low, high) = if stretch < 1. { (0.4, 0.15, 0.6) } else { (1., 0.12, 0.88) };
        let u = t * pace;
        let long = (q * 0.55 - u * 1.3 + 1.2 * (c * 0.4 + u * 0.17).sin()).sin();
        let short = (q * 1.4 + c * 0.7 - u * 3.1).sin();
        let g = low + high * smoothstep(-0.8, 1.5, 0.75 * long + 0.25 * short + 0.5 * (u * 0.29 + q * 0.05).sin());
        let (w, at) = (6.2832 * swings * 0.8, ground.dot(SWING));
        let burst = 0.5 + 0.5 * (t * 0.7 + at * 3.1).sin();
        let push = g * 0.8 + (t * w + at).sin() * (0.02 + 0.13 * g * burst * burst);
        let side = (t * w * 0.87 + at * 1.7).sin() * (0.01 + 0.07 * g * burst);
        let d = dir * (push / (1. + 0.35 * push.abs())) + across * side;
        p + Vec3::new(d.x, -0.2 * d.length_squared(), d.y) * give
    }
    const SWING: Vec2 = Vec2::new(1.9, 1.3);
    /// The wave of grass, stretched to 0.75 of a wave over the height, and to 12 m at least. `tall` is half the height.
    fn stretch(t: &TreeAsset) -> f32 { (6.2832 / (SWING.length() * (2. * t.turning.tall / 0.75).max(12.))).min(1.) }
    /// The place on a triangle nearest to `q`, as shares of its corners.
    fn nearest(v: [Vec3; 3], q: Vec3) -> [f32; 3] {
        let (e, f, d) = (v[1] - v[0], v[2] - v[0], q - v[0]);
        let (ee, ef, ff, de, df) = (e.dot(e), e.dot(f), f.dot(f), d.dot(e), d.dot(f));
        let det = ee * ff - ef * ef;
        if det > 1e-14 {
            let (x, y) = ((ff * de - ef * df) / det, (ee * df - ef * de) / det);
            if x >= 0. && y >= 0. && x + y <= 1. { return [1. - x - y, x, y] }
        }
        (0..3).map(|i| {
            let j = (i + 1) % 3;
            let l = v[j] - v[i];
            let t = ((q - v[i]).dot(l) / l.length_squared().max(1e-14)).clamp(0., 1.);
            let mut out = [0.; 3];
            (out[i], out[j]) = (1. - t, t);
            out
        }).min_by(|a, b| { let far = |s: &[f32; 3]| (v[0] * s[0] + v[1] * s[1] + v[2] * s[2]).distance_squared(q); far(a).total_cmp(&far(b)) }).unwrap()
    }
    /// Which of the two triangles of a card shows a place of its picture, and the share of each corner. Beside the card one share is below 0.
    fn sit(uv: &[Vec2], q: Vec2) -> ([usize; 3], [f32; 3]) {
        let least = |s: &[f32; 3]| s.iter().copied().fold(f32::MAX, f32::min);
        [[0usize, 1, 3], [0, 3, 2]].into_iter().map(|f| {
            let [a, b, c] = f.map(|i| uv[i]);
            let (e, g, d) = (b - a, c - a, q - a);
            let (x, y) = (d.perp_dot(g) / e.perp_dot(g), e.perp_dot(d) / e.perp_dot(g));
            (f, [1. - x - y, x, y])
        }).max_by(|a, b| least(&a.1).total_cmp(&least(&b.1))).unwrap()
    }
    fn mix(pos: &[Vec3; 4], (f, s): &([usize; 3], [f32; 3])) -> Vec3 { pos[f[0]] * s[0] + pos[f[1]] * s[1] + pos[f[2]] * s[2] }
    /// Where a place of a twig picture is. A place just outside its card goes on from the nearer triangle.
    fn on_card(uv: &[Vec2], pos: &[Vec3; 4], q: Vec2) -> Vec3 { mix(pos, &sit(uv, q)) }
    /// The clear pixels between a twig and its branch in one view, with a whole card and with a cut one. The cut takes the twig off for sure if its
    /// whole foot is gone, or if the gap grows by more than a pixel.
    fn comes_off([whole, cut]: [f32; 2]) -> bool { cut > 1. && cut - whole > 1. }
    /// A gap of more than a pixel where there was none, but by a smaller step. It may be a hair over the line, so only a picture can tell.
    fn doubtful(view: [f32; 2]) -> bool { view[1] > 1. && view[0] <= 1. && !comes_off(view) }
    /// Each view is judged by itself, so no other view can hide it. Of those that fail the worst is kept.
    fn worst(kept: Option<[f32; 2]>, view: [f32; 2]) -> Option<[f32; 2]> {
        if comes_off(view) && kept.is_none_or(|k| view[1] - view[0] > k[1] - k[0]) { Some(view) } else { kept }
    }
    /// A doubtful view, with all that one needs to draw it: the first corner of the card, wind, moment, side, copy of the picture, clear pixels with
    /// a whole and a cut card, the size of a pixel in metres, and where the twig is.
    struct Flag { card: usize, dir: Vec2, time: f32, side: usize, copy: usize, view: [f32; 2], pixel: f32, at: Vec3 }
    #[test]
    fn no_view_hides_a_twig_that_came_off() {
        let (gone, off, new, wider, on) = ([0., f32::INFINITY], [0.9, 2.1], [0.9, 1.2], [1.2, 1.8], [0.2, 0.9]);
        assert!([gone, off, [1.5, 2.6]].into_iter().all(comes_off) && ![new, wider, on].into_iter().any(comes_off));
        assert!([new, [0.99, 1.01]].into_iter().all(doubtful) && ![gone, off, wider, on].into_iter().any(doubtful));
        for views in [[off, wider, new], [wider, off, on], [on, new, off]] { assert_eq!(views.into_iter().fold(None, worst), Some(off), "{views:?}") }
        for views in [[off, gone], [gone, off]] { assert_eq!(views.into_iter().fold(None, worst), Some(gone)) }
        assert_eq!([wider, new, on].into_iter().fold(None, worst), None);
    }
    /// How far a point is from a flat triangle. Inside it is 0.
    fn beside(v: [Vec2; 3], q: Vec2) -> f32 {
        let turn = |i: usize| (v[(i + 1) % 3] - v[i]).perp_dot(q - v[i]);
        let t = [0, 1, 2].map(turn);
        if t.iter().all(|t| *t >= 0.) || t.iter().all(|t| *t <= 0.) { return 0. }
        (0..3).map(|i| {
            let l = v[(i + 1) % 3] - v[i];
            (v[i] + l * ((q - v[i]).dot(l) / l.length_squared().max(1e-14)).clamp(0., 1.)).distance(q)
        }).fold(f32::MAX, f32::min)
    }
    /// Seeds nobody had looked at when the rule below was set.
    /// And these before the rule for doubtful views had met a picture.
    const UNSEEN: [(f32, u32); 6] = [(6., 201), (6., 202), (12., 203), (12., 204), (20., 205), (20., 206)];
    const FRESH: [(f32, u32); 6] = [(6., 41), (6., 57), (12., 42), (12., 68), (20., 44), (20., 73)];

    /// In full wind no twig comes off its branch because its card is cut. The branch is the drawn wood, whose corners bend and carry the rest along.
    ///
    /// The rule, by cx-check, set before the first run on the fresh seeds: the clear pixels between the lowest tenth of the twig and its own branch are
    /// counted, at every moment and from eight sides, from the nearest place where that level shows. It is wrong if the cut takes the whole foot, or
    /// widens the gap by more than a pixel. A smaller step over one pixel is a flag, and pictures of it decide. With `VEIL_FLAGS` they go to that file.
    /// At first only feet that slipped further than with a whole card were looked at. That missed a foot that
    /// slips as far another way, so now all are. Only what a triangle really shows counts, in the finest copy of the picture and in the one for that size.
    /// The wind of grass has to take some twig off a tall tree, or this sees nothing.
    #[test]
    fn a_cut_card_stays_on_its_branch_in_the_wind() {
        let (mut bad, mut seen, mut flags) = (vec![], 0, String::new());
        for (h, seed) in FRESH.into_iter().chain(TREES).chain(UNSEEN) {
            let (t, full) = bare_and_whole(h, seed);
            let sheet = &t.leaves.as_ref().unwrap().albedo;
            let at_height = 2. * 22.5f32.to_radians().tan() / 1080.;
            // For each copy, the lowest tenth of each twig picture as the filter shows it.
            let base: Vec<[Vec<Vec2>; 4]> = (0..sheet.mips.len()).map(|copy| std::array::from_fn(|k| {
                let (low, high) = (foliage::slot(k, -1., 0.), foliage::slot(k, 1., 1.));
                (0..128 * 13).map(|o| low + (high - low) * ((Vec2::new((o % 128) as f32, (o / 128) as f32) + 0.5) / 128.)).filter(|p| solid(sheet, copy, *p) >= 0.5).collect()
            })).collect();
            assert!(base[0].iter().all(|b| b.len() > 3), "a picture has no foot");
            let level = 1;
            let (wood, m) = (&t.lods[level].wood, &t.lods[level].leaves);
            let corners: Vec<[usize; 3]> = wood.idx.chunks_exact(3).map(|f| [f[0], f[1], f[2]].map(|i| i as usize)).collect();
            // Which triangles hang together: each limb is a tube of its own.
            let mut limb: Vec<usize> = (0..wood.pos.len()).collect();
            fn root(limb: &mut [usize], mut i: usize) -> usize { while limb[i] != i { limb[i] = limb[limb[i]]; i = limb[i] } i }
            for f in &corners { let a = root(&mut limb, f[0]); for i in [f[1], f[2]] { let b = root(&mut limb, i); limb[b] = a } }
            // The bark has seams, and there two corners share one place. Without this a branch falls apart into strips, and a foot is measured against one side of it.
            let mut places = std::collections::HashMap::<[u32; 3], usize>::new();
            for (i, p) in wood.pos.iter().enumerate() { let first = *places.entry(p.to_array().map(f32::to_bits)).or_insert(i); let (a, b) = (root(&mut limb, i), root(&mut limb, first)); limb[b] = a }
            let limb: Vec<usize> = (0..limb.len()).map(|i| root(&mut limb, i)).collect();
            let mut own = std::collections::HashMap::<usize, Vec<[usize; 3]>>::new();
            for f in &corners { own.entry(limb[f[0]]).or_default().push(*f) }
            for faces in own.values() {
                let (mut sum, mut area) = (Vec3::ZERO, 0.);
                for f in faces { let [a, b, c] = f.map(|i| wood.pos[i]); let n = (b - a).cross(c - a); sum += n; area += n.length() }
                assert!(sum.length() < 0.5 * area, "{h} m seed {seed}: a strip of bark that looks one way is no branch");
            }
            let inside = |v: [Vec3; 3], s: [f32; 3]| v[0] * s[0] + v[1] * s[1] + v[2] * s[2];
            let run = |stretch: f32| {
                let winds: Vec<(f32, (Vec2, f32, f32))> = [Vec2::new(0.8, 0.6), Vec2::new(-0.28, 0.96)].into_iter().flat_map(|dir| (0..60).map(move |i| (i as f32 * 1.04, (dir, 0.35, stretch)))).collect();
                let blow = |m: &MeshData, c: usize, (time, wind): (f32, (Vec2, f32, f32))| [0, 1, 2, 3].map(|i| blown(m.pos[c + i], m.aux[c + i].x, time, wind));
                // The most slip with a whole and with a cut card, how many views had a gap with the cut one, the most that a gap grew, and the worst that fails.
                (0..m.pos.len()).step_by(4).collect::<Vec<_>>().into_par_iter().map(|c| {
                    let mid = (m.uv[c] + m.uv[c + 3]) * 0.5 * SIDE as f32;
                    let k = mid.y as usize * SIDE + mid.x as usize;
                    let foot = foliage::slot(k, 0., 0.);
                    let cards = [&full, m];
                    let rest = on_card(&full.uv[c..c + 4], &[0, 1, 2, 3].map(|i| full.pos[c + i]), foot);
                    let hit = |f: &[usize; 3], q: Vec3| { let v = f.map(|i| wood.pos[i]); let s = nearest(v, q); (s, inside(v, s).distance_squared(q)) };
                    let (tri, at) = corners.iter().map(|f| { let (s, d) = hit(f, rest); (*f, s, d) }).min_by(|a, b| a.2.total_cmp(&b.2)).map(|b| (b.0, b.1)).unwrap();
                    let still = inside(tri.map(|i| wood.pos[i]), at);
                    let mut most = [0f32; 2];
                    for w in &winds {
                        let branch = inside(tri.map(|i| blown(wood.pos[i], wood.aux[i].x, w.0, w.1)), at) - still;
                        let slip = cards.map(|m| (on_card(&m.uv[c..c + 4], &blow(m, c, *w), foot) - rest - branch).length());
                        most = [most[0].max(slip[0]), most[1].max(slip[1])];
                    }
                    // From the trunk that level shows from here on, and the twig may stand on the near side of the crown.
                    let pixel = (h * 1.488 - rest.with_y(0.).length()) * at_height;
                    // Only the wood round the foot can touch it.
                    let near: Vec<&[usize; 3]> = own[&limb[tri[0]]].iter().filter(|f| **f == tri || hit(f, rest).1.sqrt() < 0.06 * h).collect();
                    // The copy of the picture that a card of this size shows.
                    let tall = (full.pos[c + 2] - full.pos[c]).length() / pixel;
                    let copy = ((sheet.size as usize / SIDE) as f32 / tall).log2().clamp(0., sheet.mips.len() as f32 - 1.) as usize;
                    let (mut gaps, mut grew, mut fails, mut doubts) = (0, 0f32, None, vec![]);
                    for copy in if copy == 0 { vec![0] } else { vec![0, copy] } {
                        let shown = cards.map(|m| base[copy][k].iter().map(|q| sit(&m.uv[c..c + 4], *q)).filter(|s| s.1.iter().all(|s| *s >= -1e-4)).collect::<Vec<_>>());
                        // Such a small copy may show no foot at all, with either card.
                        if shown[0].is_empty() { continue }
                        // The cut took the whole foot.
                        if shown[1].is_empty() { fails = worst(fails, [0., f32::INFINITY]); continue }
                        // One shown place of the cut card and the bark next to it. No picture makes their distance longer, so where that is a pixel or less there is no gap.
                        let flat_card = [0, 1, 2, 3].map(|i| m.pos[c + i]);
                        let pair = shown[1].iter().flat_map(|s| { let q = mix(&flat_card, s); near.iter().map(move |&f| (s, f, hit(f, q))) }).min_by(|a, b| a.2.1.total_cmp(&b.2.1)).map(|p| (p.0, p.1, p.2.0)).unwrap();
                        for w in &winds {
                            let cut = blow(m, c, *w);
                            let apart = mix(&cut, pair.0) - inside(pair.1.map(|i| blown(wood.pos[i], wood.aux[i].x, w.0, w.1)), pair.2);
                            if apart.length() <= pixel { continue }
                            let whole = blow(&full, c, *w);
                            let bent: Vec<[Vec3; 3]> = near.iter().map(|f| f.map(|i| blown(wood.pos[i], wood.aux[i].x, w.0, w.1))).collect();
                            for side in 0..8 {
                                let (sin, cos) = (side as f32 * std::f32::consts::TAU / 8.).sin_cos();
                                let flat = |p: Vec3| Vec2::new(p.x * cos - p.z * sin, p.y);
                                if flat(apart).length() <= pixel { continue }
                                let bent: Vec<[Vec2; 3]> = bent.iter().map(|v| v.map(flat)).collect();
                                // Stops as soon as the twig is within `enough` of the wood.
                                let clear = |pos: &[Vec3; 4], shown: &[([usize; 3], [f32; 3])], enough: f32| {
                                    let mut least = f32::MAX;
                                    for s in shown {
                                        let q = flat(mix(pos, s));
                                        least = bent.iter().map(|v| beside(*v, q)).fold(least, f32::min);
                                        if least <= enough { break }
                                    }
                                    least / pixel
                                };
                                let now = clear(&cut, &shown[1], pixel);
                                if now <= 1. { continue }
                                let view = [clear(&whole, &shown[0], 0.), now];
                                gaps += 1;
                                grew = grew.max(view[1] - view[0]);
                                fails = worst(fails, view);
                                if doubtful(view) { doubts.push(Flag { card: c, dir: w.1.0, time: w.0, side, copy, view, pixel, at: mix(&cut, pair.0) }) }
                            }
                        }
                    }
                    (most, gaps, grew, fails, doubts)
                }).collect::<Vec<([f32; 2], usize, f32, Option<[f32; 2]>, Vec<Flag>)>>()
            };
            let feet = run(stretch(&t));
            let most = |k: usize| feet.iter().map(|s| s.0[k]).fold(0., f32::max) * 1e3;
            let mean = |k: usize| feet.iter().map(|s| s.0[k]).sum::<f32>() / feet.len() as f32 * 1e3;
            let open: Vec<[f32; 2]> = feet.iter().filter_map(|f| f.3).collect();
            println!("wind, {h} m seed {seed}, level {level}: slip at most {:.1} mm with whole cards, {:.1} mm with cut ones, mean {:.2} and {:.2} mm; {} of {} feet have a gap in some view, {} views; gaps wider by at most {:.3} pixels, {} feet come off, {} are doubtful in {} views", most(0), most(1), mean(0), mean(1), feet.iter().filter(|f| f.1 > 0).count(), feet.len(), feet.iter().map(|f| f.1).sum::<usize>(), feet.iter().map(|f| f.2).fold(0., f32::max), open.len(), feet.iter().filter(|f| !f.4.is_empty()).count(), feet.iter().map(|f| f.4.len()).sum::<usize>());
            for f in feet.iter().flat_map(|f| &f.4) {
                flags += &format!("{h} {seed} {level} {} {} {} {} {} {} {} {} {} {} {} {}", f.card, f.dir.x, f.dir.y, f.time, f.side, f.copy, f.view[0], f.view[1], f.pixel, f.at.x, f.at.y, f.at.z);
                // The true corners of the whole card, which a finished tree no longer has.
                for i in f.card..f.card + 4 { for v in [full.pos[i].x, full.pos[i].y, full.pos[i].z, full.uv[i].x, full.uv[i].y, full.aux[i].x, full.aux[i].y] { flags += &format!(" {v}") } }
                flags.push('\n')
            }
            assert!(mean(1) <= mean(0), "{h} m seed {seed}, level {level}: cut cards slip more on the whole");
            if !open.is_empty() { bad.push((h, seed, level, open.len(), open.into_iter().max_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0]))).unwrap())) }
            if h == 20. && seen == 0 { seen = run(1.).iter().filter(|f| f.3.is_some()).count(); println!("wind of grass, {h} m seed {seed}, level {level}: {seen} feet come off") }
        }
        print!("{flags}");
        if let Ok(to) = std::env::var("VEIL_FLAGS") { std::fs::write(to, &flags).unwrap() }
        assert!(seen > 0, "no foot comes off in the wind of grass either, so this test sees nothing");
        assert!(bad.is_empty(), "height, seed, level, feet that come off, widest gap in pixels with a whole and a cut card: {bad:.2?}");
    }
    /// The near cards are not cut, so the test above has nothing to compare. Here no foot may slip further than a pixel from the bark it stands on, seen from one
    /// tree height away. Then no gap grows by more than a pixel either, from any side. The two buds under the top of the trunk got their twigs last.
    #[test]
    fn near_twigs_stay_on_their_branch_in_the_wind() {
        let (mut bad, mut seen) = (vec![], 0f32);
        for (h, seed) in FRESH.into_iter().chain(TREES).chain(UNSEEN) {
            let t = bare(h, seed);
            let (wood, m) = (&t.lods[0].wood, &t.lods[0].leaves);
            let corners: Vec<[usize; 3]> = wood.idx.chunks_exact(3).map(|f| [f[0], f[1], f[2]].map(|i| i as usize)).collect();
            let inside = |v: [Vec3; 3], s: [f32; 3]| v[0] * s[0] + v[1] * s[1] + v[2] * s[2];
            let at_height = 2. * 22.5f32.to_radians().tan() / 1080.;
            // For each foot: how high it is, how far it is from the bark in a calm, and the most it slips, in pixels.
            let run = |stretch: f32| (0..m.pos.len()).step_by(4).collect::<Vec<_>>().into_par_iter().map(|c| {
                let mid = (m.uv[c] + m.uv[c + 3]) * 0.5 * SIDE as f32;
                let foot = foliage::slot(mid.y as usize * SIDE + mid.x as usize, 0., 0.);
                let card = |place: &dyn Fn(usize) -> Vec3| on_card(&m.uv[c..c + 4], &[0, 1, 2, 3].map(|i| place(c + i)), foot);
                let rest = card(&|i| m.pos[i]);
                let (tri, at, off) = corners.iter().map(|f| { let v = f.map(|i| wood.pos[i]); let s = nearest(v, rest); (*f, s, inside(v, s).distance_squared(rest)) }).min_by(|a, b| a.2.total_cmp(&b.2)).unwrap();
                let still = inside(tri.map(|i| wood.pos[i]), at);
                let pixel = (h - rest.with_y(0.).length()) * at_height;
                let most = [Vec2::new(0.8, 0.6), Vec2::new(-0.28, 0.96)].into_iter().flat_map(|dir| (0..60).map(move |i| (i as f32 * 1.04, (dir, 0.35, stretch)))).map(|(time, wind)| {
                    let branch = inside(tri.map(|i| blown(wood.pos[i], wood.aux[i].x, time, wind)), at) - still;
                    (card(&|i| blown(m.pos[i], m.aux[i].x, time, wind)) - rest - branch).length()
                }).fold(0., f32::max);
                (rest.y, off.sqrt(), most / pixel)
            }).collect::<Vec<_>>();
            let feet = run(stretch(&t));
            let top = feet.iter().map(|f| f.0).fold(0., f32::max);
            let high: Vec<_> = feet.iter().filter(|f| f.0 > top - 0.12 * h).collect();
            let most = feet.iter().map(|f| f.2).fold(0., f32::max);
            println!("near twigs, {h} m seed {seed}: {} feet, slip at most {most:.3} pixels; {} of them at the top, at most {:.3} pixels and {:.1} mm from the bark in a calm", feet.len(), high.len(), high.iter().map(|f| f.2).fold(0., f32::max), high.iter().map(|f| f.1).fold(0., f32::max) * 1e3);
            if most > 1. { bad.push((h, seed, most)) }
            if h == 20. && seen <= 1. { seen = run(1.).iter().map(|f| f.2).fold(seen, f32::max) }
        }
        assert!(seen > 1., "no foot slips a pixel in the wind of grass either, so this test sees nothing");
        assert!(bad.is_empty(), "height, seed, most slip in pixels: {bad:.2?}");
    }
    /// Level 1 had twigs on the outer fans only. It showed 0.67 to 0.82 of the near ones, and the side branches stood there like sticks.
    #[test]
    fn a_bare_crown_keeps_its_veil() {
        let mut thin = vec![];
        for kind in [TreeKind::Beech, TreeKind::Birch] {
            for h in [6f32, 12., 20.] {
                let rows: Vec<_> = [1u32, 2, 3, 23].into_par_iter().map(|seed| {
                    let t = generate_tree(&TreeParams { leaves: 0., bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(kind, h, seed) });
                    let [near, middle] = [0, 1].map(|l| cover(&t, &t.lods[l].wood, &t.lods[l].leaves));
                    let veil = |c: [f32; 2]| c[0] - c[1];
                    let cards = [0, 1].map(|l| t.lods[l].leaves.pos.len() / 4);
                    (seed, veil(middle) / veil(near), middle[0] / near[0], middle[1] / near[1], cards)
                }).collect();
                for (seed, veil, all, wood, cards) in rows {
                    println!("veil {kind:?} {h} m seed {seed}: twigs {veil:.2} of near, whole tree {all:.2}, wood alone {wood:.2}; cards {cards:?}");
                    // The cards of a birch also carry limbs that level 1 does not draw, so only the whole tree would tell. It is printed.
                    if kind == TreeKind::Beech && !(0.85..=1.15).contains(&veil) { thin.push((h, seed, veil)) }
                }
            }
        }
        assert!(thin.is_empty(), "height, seed, twigs of level 1 against near: {thin:?}");
    }
}
