//! A bare birch from further away. Its heavy limbs stay real wood, and every
//! twig that is not drawn any more hangs in a picture on the limb it grows from.
use super::*;

/// A piece of twig: both ends, its radius and how much it carries.
type Twig = (Vec3, Vec3, f32, f32);

/// The twigs one card shows, from the place where they leave the drawn wood.
struct Group {
    /// The limb on the stem it belongs to.
    #[cfg(test)]
    arm: usize,
    base: Vec3,
    /// Level, away from the base, where the twigs reach.
    axis: Vec3,
    twigs: Vec<Twig>,
    /// The corners round the twigs, seen from the side and counted from the base.
    lo: Vec2,
    hi: Vec2,
}
pub(in crate::tree) struct Plan {
    /// The middle line of each limb as levels 1 and 2 draw it. `None` hangs in a picture.
    pub wood: [Vec<Option<Vec<(Vec3, f32)>>>; 2],
    /// How many more cards level 2 can pay for. They go to its drawn limbs, which carry the most twigs.
    spare: usize,
}
/// Triangles a bare birch of this height may take at levels 1 and 2.
fn most(h: f32) -> [usize; 2] {
    [lerp(1400., 1550., smoothstep(6., 12., h)) as usize, (124. + 4.3 * h.clamp(0., 24.)) as usize]
}

/// Draw the heaviest limbs first, as many as the level can pay for. `trunk` is what the stem costs there.
pub(in crate::tree) fn plan(nodes: &[Node], stem: usize, limbs: &[Vec<usize>], load: &[f32], gone: &[bool], trunk: [usize; 2], h: f32) -> Plan {
    let mut home = vec![0; nodes.len()];
    for (k, l) in limbs.iter().enumerate() {
        for &i in &l[(k > 0) as usize..] {
            home[i] = k
        }
    }
    let up = |k: usize| home[limbs[k][0]];
    let mut kids = vec![vec![]; limbs.len()];
    for k in 1..limbs.len() {
        if !gone[limbs[k][1]] {
            kids[up(k)].push(k)
        }
    }
    let tall = h > 12.;
    let mut spare = 0;
    let wood = std::array::from_fn(|level| {
        let mut wood: Vec<Option<Vec<(Vec3, f32)>>> = vec![None; limbs.len()];
        // Every limb on the stem has one card at least. A drawn one has a card for its own tip, and at level 1 one for each twig on it.
        let mut cost = trunk[level] + 2 * kids[0].len();
        let mut open = kids[0].clone();
        while let Some(at) = (0..open.len()).max_by(|&a, &b| load[limbs[open[a]][1]].total_cmp(&load[limbs[open[b]][1]])) {
            let k = open.swap_remove(at);
            let l = &limbs[k];
            let main = l[0] < stem;
            // An arm that hangs over in a wide arch gets one joint more, or it shows a corner.
            let turns: f32 = l.windows(3).map(|w| (nodes[w[1]].p - nodes[w[0]].p).angle_between(nodes[w[2]].p - nodes[w[1]].p)).sum();
            let arch = (tall && turns > 1.2) as usize;
            let keep = l.len().min(match (level, main) { (0, true) => 6 + tall as usize + arch, (0, false) if tall => 4 + arch, _ => 3 });
            // Three sides, and three triangles close the tip.
            let more = 6 * (keep - 1) + 3 + if level == 0 { 2 * kids[k].len() } else { 0 };
            if load[l[1]] < 2. || cost + more > most(h)[level] {
                continue;
            }
            cost += more;
            let mut pts: Vec<(Vec3, f32)> = l.iter().map(|&i| (nodes[i].p, nodes[i].r)).collect();
            pts[0].1 = (pts[1].1 * 1.25).min(pts[0].1 * 0.9);
            if let Some((at, _)) = wood[up(k)].as_ref().and_then(|w| seat(w, pts[0].0)) {
                pts[0].0 = at
            }
            fewer(&mut pts, keep, 0.);
            wood[k] = Some(pts);
            if level == 0 {
                open.extend(&kids[k])
            }
        }
        let h = h.clamp(0., 20.);
        spare = (((124. + 4.5 * h).max(99. + 6.6 * h)) as usize).saturating_sub(cost) / 2;
        wood
    });
    Plan { wood, spare }
}

/// The sprig of the near tree, with the few forks one can still tell apart. Each has its own length and angle, gets thinner in steps, and its tips hang.
fn sprig(b: &Bud, out: &mut Vec<Twig>) {
    let mut r = Rng::new((b.node as u64) << 32 ^ b.at.x.to_bits() as u64);
    let (side, tip) = (b.half().normalize_or(Vec3::X), b.chord());
    let (long, reach) = (tip.length(), r.range(0.78, 1.05));
    let stem = |t: f32| b.at + tip * (t * reach) - Vec3::Y * (0.16 * long * t * t);
    for (from, to, thick, carries) in [(0., 0.35, 0.004, 0.9), (0.35, 0.7, 0.003, 0.85), (0.7, 1., 0.002, 0.8)] {
        out.push((stem(from), stem(to), thick, carries))
    }
    for i in 0..5 {
        let at = stem(0.08 + (i as f32 + r.f()) * 0.15);
        let turn = r.range(0.3, 1.1) * if (i % 2 == 0) == (b.id % 2 == 0) { 1. } else { -1. };
        // Many short ones and a few long ones.
        let size = long * lerp(0.14, 0.60, r.f().powf(1.5));
        let dir = b.along * turn.cos() + side * turn.sin();
        let mid = at + dir * (size * 0.45);
        let end = mid + (dir - Vec3::Y * r.range(0.4, 1.3)).normalize_or(dir) * (size * 0.55);
        let carries = 0.3 + 0.4 * size / long;
        out.push((at, mid, 0.002, carries));
        out.push((mid, end, 0.0012, carries - 0.01));
    }
}
/// Everything a level does not draw as wood, one group for each card.
fn groups(plan: &[Option<Vec<(Vec3, f32)>>], spare: usize, level: usize, nodes: &[Node], stem: usize, limbs: &[Vec<usize>], load: &[f32], gone: &[bool], buds: &[Bud]) -> Vec<Group> {
    // The card each limb belongs to: that of the limb nearest to the stem that is not drawn. Twigs on a drawn limb of level 2 share its card.
    let mut home = vec![0; nodes.len()];
    let mut card = vec![0; limbs.len()];
    for (k, l) in limbs.iter().enumerate() {
        for &i in &l[(k > 0) as usize..] {
            home[i] = k
        }
    }
    // Follow each limb down to the stem, for a limb can come before the one it grows from.
    for k in 1..limbs.len() {
        let mut j = k;
        card[k] = k;
        while limbs[j][0] >= stem {
            j = home[limbs[j][0]];
            if level == 1 || plan[j].is_none() {
                card[k] = j
            }
        }
    }
    // Each piece remembers the fork it is part of: the limb or the sprig that leaves the card's own limb, with everything on it. A fork stays together.
    const OWN: usize = usize::MAX;
    let fork = |k: usize, sprig: usize| {
        let (c, mut j) = (card[k], k);
        while j != c && home[limbs[j][0]] != c { j = home[limbs[j][0]] }
        if j != c { j } else if plan[c].is_some() { sprig } else { OWN }
    };
    let mut twigs: Vec<Vec<(Twig, usize)>> = vec![vec![]; limbs.len()];
    for k in 1..limbs.len() {
        if gone[limbs[k][1]] || plan[k].is_some() {
            continue;
        }
        for w in limbs[k].windows(2) {
            // One more than any sprig carries, for a limb has to stay longer than what hangs on it.
            twigs[card[k]].push(((nodes[w[0]].p, nodes[w[1]].p, nodes[w[1]].r, 1. + load[w[1]]), fork(k, OWN)))
        }
    }
    let mut pieces = vec![];
    for (i, b) in buds.iter().enumerate() {
        let k = home[b.node];
        if k == 0 {
            continue;
        }
        pieces.clear();
        sprig(b, &mut pieces);
        // It sits on the bent limb, but the picture draws the limb straight.
        let straight = seat(&[(nodes[nodes[b.node].up].p, 0.), (nodes[b.node].p, 0.)], b.at).unwrap().0;
        if plan[k].is_none() && straight.distance(b.at) > 0.01 { pieces.push((straight, b.at, 0.002, 0.95)) }
        twigs[card[k]].extend(pieces.iter().map(|t| (*t, fork(k, limbs.len() + i))));
    }
    let mut twigs: Vec<(usize, Vec<(Twig, usize)>)> = twigs.into_iter().enumerate().filter(|t| !t.1.is_empty()).collect();
    // One flat card is a poor picture of a broad limb. Split the fullest ones down the middle, seen from above.
    for _ in 0..spare {
        let Some(i) = (0..twigs.len()).filter(|&i| plan[twigs[i].0].is_some()).max_by_key(|&i| twigs[i].1.len()) else { break };
        let (k, all) = &twigs[i];
        let (k, base) = (*k, nodes[limbs[*k][0]].p);
        let far: Vec3 = all.iter().map(|(t, _)| (t.1 - base).with_y(0.) * t.0.distance(t.1)).sum();
        let mut side = std::collections::BTreeMap::<usize, f32>::new();
        for (t, f) in all { *side.entry(*f).or_default() += far.cross((t.0 + t.1) * 0.5 - base).y * t.0.distance(t.1) }
        let (left, right): (Vec<_>, Vec<_>) = all.iter().partition(|t| side[&t.1] > 0.);
        if left.is_empty() || right.is_empty() { break }
        twigs[i].1 = left;
        twigs.push((k, right));
    }
    let mut out = vec![];
    for (k, forks) in twigs {
        let mut twigs: Vec<Twig> = forks.iter().map(|t| t.0).collect();
        // The limb of this card is drawn as wood. Its forks leave it at many places, so a thin twig runs along it from the lowest one and holds them all.
        let mut base = nodes[limbs[k][0]].p;
        if plan[k].is_some() {
            let mut along = vec![0f32; limbs[k].len()];
            for i in 1..along.len() { along[i] = along[i - 1] + nodes[limbs[k][i]].p.distance(nodes[limbs[k][i - 1]].p) }
            // Where each fork starts, how far out on the limb, and how much it carries.
            let mut starts = std::collections::BTreeMap::<usize, (f32, Vec3, f32)>::new();
            for (t, f) in &forks {
                let start = starts.entry(*f).or_insert_with(|| {
                    let (at, node) = if *f < limbs.len() { (nodes[limbs[*f][0]].p, limbs[*f][0]) } else { let b = &buds[*f - limbs.len()]; (b.at, nodes[b.node].up) };
                    let i = limbs[k].iter().position(|&n| n == node).unwrap_or(0);
                    (along[i] + at.distance(nodes[limbs[k][i]].p), at, 0.)
                });
                start.2 = start.2.max(t.3);
            }
            let mut starts: Vec<_> = starts.into_values().collect();
            starts.sort_by(|a, b| a.0.total_cmp(&b.0));
            base = starts[0].1;
            let mut path: Vec<(Vec3, f32)> = starts.iter().map(|s| (s.1, 0.002)).collect();
            if path.len() > 1 {
                fewer(&mut path, 6, 0.);
                // Where a fork meets the path: on which piece, and the place.
                let meets: Vec<(usize, Vec3)> = starts.iter().map(|s| (0..path.len() - 1).map(|i| (i, seat(&path[i..i + 2], s.1).unwrap().0)).min_by(|a, b| a.1.distance(s.1).total_cmp(&b.1.distance(s.1))).unwrap()).collect();
                for (i, w) in path.windows(2).enumerate() {
                    // It carries more than anything further out, so a small picture never drops the path before the fork.
                    let carries = starts.iter().zip(&meets).filter(|(_, m)| m.0 >= i).map(|(s, _)| s.2).fold(0., f32::max) + 0.01 * (path.len() - i) as f32;
                    twigs.push((w[0].0, w[1].0, 0.002, carries));
                }
                for (s, m) in starts.iter().zip(&meets) {
                    if m.1.distance(s.1) > 0.02 { twigs.push((m.1, s.1, 0.002, s.2 + 0.005)) }
                }
            }
        }
        let shift = match (&plan[k], &plan[home[limbs[k][0]]]) {
            (Some(w), _) | (None, Some(w)) => seat(w, base).map_or(Vec3::ZERO, |s| s.0 - base),
            _ => Vec3::ZERO,
        };
        let flat = |v: Vec3| Vec3::new(v.x, 0., v.z);
        let far: Vec3 = twigs.iter().map(|t| flat(t.1 - base) * t.0.distance(t.1)).sum();
        let axis = far.normalize_or(flat(nodes[limbs[k][1]].p - base).normalize_or(Vec3::X));
        let on = |p: Vec3| Vec2::new((p - base).dot(axis), p.y - base.y);
        let (mut lo, mut hi) = (Vec2::ZERO, Vec2::ZERO);
        for t in &twigs {
            lo = lo.min(on(t.0)).min(on(t.1));
            hi = hi.max(on(t.0)).max(on(t.1));
        }
        // A bundle that hangs straight down still needs some width.
        let slack = ((hi - lo).max_element() * 0.2 - (hi - lo)).max(Vec2::splat(1e-3)) * 0.5;
        // The thickest first, so a small picture can stop anywhere and nothing hangs loose.
        twigs.sort_by(|a, b| b.3.total_cmp(&a.3));
        #[cfg(test)]
        let arm = { let mut j = k; while limbs[j][0] >= stem { j = home[limbs[j][0]] } j };
        out.push(Group { #[cfg(test)] arm, base: base + shift, axis, twigs: twigs.into_iter().map(|t| (t.0 + shift, t.1 + shift, t.2, t.3)).collect(), lo: lo - slack, hi: hi + slack });
    }
    out
}

/// What makes two groups look alike, where the base sits, how broad they are, how full and how large. A small limb stretched over a large card would grow arms far too thick.
fn looks(g: &Group) -> [f32; 5] {
    let size = g.hi - g.lo;
    [2. * g.lo.x / size.x, 2. * g.lo.y / size.y, (size.x / size.y).ln(), (g.twigs.len() as f32).ln(), (size.x * size.y).sqrt().ln()]
}
fn unlike(a: &[f32; 5], b: &[f32; 5]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum()
}
/// The groups that stand for all others, at most `n`.
fn models(groups: &[Group], n: usize) -> Vec<usize> {
    let all: Vec<_> = groups.iter().map(looks).collect();
    if all.len() <= n {
        return (0..all.len()).collect();
    }
    let mut middle: Vec<[f32; 5]> = (0..n).map(|i| all[i * all.len() / n]).collect();
    let near = |a: &[f32; 5], middle: &[[f32; 5]]| (0..n).min_by(|&i, &j| unlike(a, &middle[i]).total_cmp(&unlike(a, &middle[j]))).unwrap();
    for _ in 0..8 {
        let mut sum = vec![([0f32; 5], 0f32); n];
        for a in &all {
            let s = &mut sum[near(a, &middle)];
            s.1 += 1.;
            (0..5).for_each(|c| s.0[c] += a[c]);
        }
        for (m, s) in middle.iter_mut().zip(&sum) {
            if s.1 > 0. {
                *m = s.0.map(|v| v / s.1)
            }
        }
    }
    let mut out: Vec<usize> = middle.iter().map(|m| (0..all.len()).min_by(|&i, &j| unlike(&all[i], m).total_cmp(&unlike(&all[j], m))).unwrap()).collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// A card with twigs on it. Its normal is that of the card and nothing else, for an engine turns it round when it shows the back.
/// The picture itself turns it across each twig.
#[allow(clippy::too_many_arguments)]
pub(in crate::tree) fn twig_card(m: &mut MeshData, at: Vec3, along: Vec3, n: Vec3, size: Vec2, k: usize, give: [f32; 2], sky: f32) {
    let first = m.pos.len();
    card(m, at, along, n, size, k, 0., 1, Vec3::ZERO, give, sky);
    let (side, up) = ((m.pos[first + 1] - m.pos[first]).normalize_or(Vec3::X), (m.pos[first + 2] - m.pos[first]).normalize_or(Vec3::Y));
    let n = side.cross(up);
    for i in first..m.pos.len() {
        m.nrm[i] = n;
        m.tan[i] = side.extend(if n.cross(side).dot(up) > 0. { -1. } else { 1. });
    }
}

/// From this radius on a stroke is wider than the pixel and a half that every stroke gets.
const THICK: f32 = 0.005;

/// Hangs the cards of levels 1 and 2, and returns the pictures on them.
#[allow(clippy::too_many_arguments)]
pub(super) fn hang(plan: &Plan, nodes: &[Node], stem: usize, limbs: &[Vec<usize>], load: &[f32], gone: &[bool], buds: &[Bud], mid: Vec3, give: &dyn Fn(Vec3) -> f32, levels: &mut [HungCards; 3]) -> Fans {
    let mut fans = vec![];
    let span = Leafage::Birch.span();
    for (level, slots) in [(0, 6), (1, 6)] {
        let groups = groups(&plan.wood[level], if level == 1 { plan.spare } else { 0 }, level, nodes, stem, limbs, load, gone, buds);
        let models = models(&groups, slots);
        let first = 4 + fans.len();
        // For each picture: how many metres of twig its limbs carry, and how many it would show on them.
        let mut metres = vec![(0f32, 0f32); models.len()];
        // The same for its thick wood, in square metres.
        let mut thick = vec![(0f32, 0f32); models.len()];
        for g in &groups {
            let l = looks(g);
            let pick = (0..models.len()).min_by(|&i, &j| unlike(&l, &looks(&groups[models[i]])).total_cmp(&unlike(&l, &looks(&groups[models[j]])))).unwrap();
            let q = &groups[models[pick]];
            // The base of the picture lies on the base of the twigs, and both reach equally far out.
            let foot = -q.lo / (q.hi - q.lo);
            let size = Vec2::new(g.hi.x / (1. - foot.x), g.hi.y - g.lo.y);
            // Never far more one way than the other, or a side twig becomes a long straight wire.
            let stretch = size / (q.hi - q.lo);
            let size = stretch.min(Vec2::splat(stretch.min_element() * 1.5)) * (q.hi - q.lo);
            let at = g.base + g.axis * (size.x * (0.5 - foot.x)) - Vec3::Y * (size.y * foot.y);
            // A stroke is a pixel and a half wide at least, whichever way the card is stretched. So what it covers goes with its length in the picture.
            #[cfg(test)]
            if tests::CARDS.with_borrow(|v| v.is_some()) {
                // What the card really shows: the strokes of its picture, laid on the card in space, in the order a small picture drops them from the end.
                let stretch = size / (q.hi - q.lo);
                let lay = |p: Vec3| { let v = Vec2::new((p - q.base).dot(q.axis), p.y - q.base.y) * stretch; g.base + g.axis * v.x + Vec3::Y * v.y };
                let wood: Vec<Vec<(Vec3, f32)>> = std::iter::once(nodes[..stem].iter().map(|n| (n.p, n.r)).collect()).chain(plan.wood[level].iter().flatten().cloned()).collect();
                tests::CARDS.with_borrow_mut(|v| v.as_mut().unwrap().push((level + 1, q.twigs.iter().map(|t| (lay(t.0), lay(t.1))).collect(), wood)));
            }
            let long = |of: &Group, on: Vec2| of.twigs.iter().map(|t| (Vec2::new((t.1 - t.0).dot(of.axis), t.1.y - t.0.y) / on).length()).sum::<f32>();
            metres[pick].0 += long(g, Vec2::ONE);
            metres[pick].1 += long(q, q.hi - q.lo) * size.min_element();
            let wood = |of: &Group| of.twigs.iter().filter(|t| t.2 > THICK).map(|t| t.0.distance(t.1) * t.2).sum::<f32>();
            thick[pick].0 += wood(g);
            thick[pick].1 += wood(q) * (size / (q.hi - q.lo)).element_product();
            let away = (at + Vec3::Y * size.y * 0.5 - mid).normalize_or(Vec3::Y);
            let wind = give(g.base);
            twig_card(&mut levels[level + 1], at, Vec3::Y, g.axis.cross(Vec3::Y), size, first + pick, [wind, wind + 0.04 * size.y], 0.78 + 0.20 * away.y);
            // The base of its picture lies on the wood, not the foot of the card.
            let to = levels[level + 1].idx.len();
            levels[level + 1].hang(to - 6..to, g.base, None);
            #[cfg(test)]
            {
                let cm = |of: &Group, stretch: Vec2| of.twigs.iter().map(|t| (Vec2::new((t.1 - t.0).dot(of.axis), t.1.y - t.0.y) * stretch).length() * 100.).sum::<f32>() as usize;
                tests::SHOWN.with_borrow_mut(|v| v.push((level + 1, g.arm, cm(q, size / (q.hi - q.lo)), cm(g, Vec2::ONE))));
            }
        }
        for ((&i, (real, shown)), wood) in models.iter().zip(metres).zip(thick) {
            // Stretched wood gets thicker, so it is drawn thinner by as much.
            let slim = (wood.0 / wood.1.max(1e-6)).min(1.);
            let g = &groups[i];
            let scale = span / (g.hi - g.lo);
            let on = |p: Vec3| {
                let v = Vec2::new((p - g.base).dot(g.axis), p.y - g.base.y) - g.lo;
                Vec2::new(v.x * scale.x - span.x * 0.5, v.y * scale.y)
            };
            let size = g.hi - g.lo;
            // A picture that shows more than its limbs carry counts as a larger one, so it leaves out more. That is a rule for how much brown one sees, not an exact measure of thickness.
            let counts = size.max_element() * shown / real.max(1e-3);
            fans.push((counts, g.twigs.iter().map(|&(a, b, r, _)| (on(a), on(b), r * scale.min_element() * if r > THICK { slim } else { 1. }, bark_of(r))).collect()));
        }
    }
    fans
}
/// Thin twigs are brown, and thick wood is white, as on the tree near by.
fn bark_of(r: f32) -> Vec3 {
    hex(TWIG).lerp(hex(0xcfc9c0), smoothstep(0.010, 0.026, r))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rayon::prelude::*;

    /// How a bare birch looks from `away` metres, at 1080 lines and 45 degrees: how much of each square of a 12th of its height is covered.
    fn seen(t: &TreeAsset, level: usize, away: f32, turn: f32) -> Vec<f32> {
        const SIDE: usize = 14;
        let h = t.params.height;
        let (sin, cos) = turn.sin_cos();
        let view = (Vec3::new(cos, 0., -sin), Vec3::Y, Vec3::new(sin, 0., cos));
        let reach = h * SIDE as f32 / 24.;
        let n = (2. * reach * 540. / (away * 22.5f32.to_radians().tan())) as usize / SIDE * SIDE;
        let l = &t.lods[level];
        let dots = far::look(&[(&l.wood, &t.bark.tex), (&l.leaves, t.leaves.as_ref().unwrap())], view, Vec2::new(0., h * 0.5), Vec2::splat(reach), n);
        let cell = n / SIDE;
        let mut out = vec![0.; SIDE * SIDE];
        for (i, d) in dots.iter().enumerate() {
            if d.0[3] > 0 {
                out[i / n / cell * SIDE + i % n / cell] += 1. / (cell * cell) as f32
            }
        }
        out
    }
    /// How different two looks are, as a share of what the first one covers. And how much more the second one covers.
    fn apart(a: &[f32], b: &[f32]) -> (f32, f32) {
        let all: f32 = a.iter().sum();
        (a.iter().zip(b).map(|(a, b)| (a - b).abs()).sum::<f32>() / all, b.iter().sum::<f32>() / all - 1.)
    }
    fn bare(h: f32, seed: u32) -> TreeAsset {
        generate_tree(&TreeParams { leaves: 0., bark_size: Some(256), texture_size: 1024, ..TreeParams::fit(TreeKind::Birch, h, seed) })
    }

    /// One card of this level, laid flat before the eye: its side goes right and its length goes up.
    fn laid(t: &TreeAsset, level: usize, which: usize) -> MeshData {
        let (m, i) = (&t.lods[level].leaves, which * 4);
        let (x, n) = (m.tan[i].truncate(), m.nrm[i]);
        let turn = |v: Vec3| Vec3::new(v.dot(x), v.dot(n.cross(x)), v.dot(n));
        let mid = (m.pos[i] + m.pos[i + 3]) * 0.5;
        let c = i..i + 4;
        MeshData {
            pos: m.pos[c.clone()].iter().map(|p| turn(*p - mid)).collect(),
            nrm: m.nrm[c.clone()].iter().map(|v| turn(*v)).collect(),
            tan: m.tan[c.clone()].iter().map(|v| turn(v.truncate()).extend(v.w)).collect(),
            uv: m.uv[c.clone()].to_vec(),
            aux: m.aux[c].to_vec(),
            below: vec![],
            flutter: vec![],
            idx: vec![0, 1, 3, 0, 3, 2],
        }
    }
    /// The upper rim of a twig faces up and the lower one down, the right one right and the left one left, from both sides of the card. The mean light cannot tell, for it stays the same when two rims change places.
    #[test]
    fn each_rim_of_a_twig_faces_its_own_way() {
        let t = bare(12., 3);
        for (level, which) in [(0, 0), (0, 5), (0, 11), (1, 0), (1, 7)] {
            let m = laid(&t, level, which);
            let reach = m.pos.iter().map(|p| p.x.abs().max(p.y.abs())).fold(0., f32::max) * 1.05;
            for (face, x) in [("front", Vec3::X), ("back", Vec3::NEG_X)] {
                const N: usize = 400;
                let d = far::look(&[(&m, t.leaves.as_ref().unwrap())], (x, Vec3::Y, x.cross(Vec3::Y)), Vec2::ZERO, Vec2::splat(reach), N);
                let on = |i: usize| d[i].0[3] > 0;
                // Up, down, right, left: how the normals there lean that way.
                let mut rim = [(0., 0); 4];
                for y in 1..N - 1 {
                    for x in 1..N - 1 {
                        let i = y * N + x;
                        if !on(i) { continue }
                        let lean = |c: usize| d[i].1[c] as f32 / 127.5 - 1.;
                        for (k, (out, back, v)) in [(i - N, i + N, lean(1)), (i + N, i - N, -lean(1)), (i + 1, i - 1, lean(0)), (i - 1, i + 1, -lean(0))].into_iter().enumerate() {
                            if !on(out) && on(back) { rim[k] = (rim[k].0 + v, rim[k].1 + 1) }
                        }
                    }
                }
                let rim = rim.map(|(v, n)| v / n.max(1) as f32);
                println!("level {level}, card {which}, {face}: the rims lean {rim:.2?} up, down, right and left");
                assert!(rim.iter().all(|v| *v > 0.15), "level {level}, card {which}, {face}: {rim:.2?}");
            }
        }
    }
    /// From 40 m a bare birch is the same tree as near by. The bar is the near tree itself: the far one must differ less from it than it differs from itself when one walks an eighth of the way round.
    #[test]
    fn a_bare_birch_is_the_same_tree_from_afar() {
        let trees: Vec<(f32, u32)> = [6., 12., 20.].into_iter().flat_map(|h| (1..=12).map(move |s| (h, s))).collect();
        let all: Vec<_> = trees.par_iter().map(|&(h, seed)| {
            let t = bare(h, seed);
            let turns: Vec<f32> = (0..8).map(|i| i as f32 * std::f32::consts::TAU / 8.).collect();
            // Level 2 takes over at four times the height.
            let away = [40., 40f32.max(h * 4.)];
            let near = away.map(|away| turns.iter().map(|&a| seen(&t, 0, away, a)).collect::<Vec<_>>());
            let own = [0, 1].map(|k| (0..8).map(|i| apart(&near[k][i], &near[k][(i + 1) % 8])).collect::<Vec<_>>());
            let far = [0, 1].map(|k| (0..8).map(|i| apart(&near[k][i], &seen(&t, k + 1, away[k], turns[i]))).collect::<Vec<_>>());
            (h, seed, own, far, [1, 2].map(|l| t.lods[l].wood.tris() + t.lods[l].leaves.tris()))
        }).collect();
        let mean = |v: &[(f32, f32)]| (v.iter().map(|x| x.0).sum::<f32>() / v.len() as f32, v.iter().map(|x| x.1).sum::<f32>() / v.len() as f32);
        let mut bad = vec![];
        for (h, seed, own, far, tris) in &all {
            // What main took for a bare birch of this height, plus a tenth.
            let most = if *h < 10. { [1408, 151] } else if *h < 15. { [1592, 178] } else { [1562, 231] };
            for k in 0..2 {
                let (own, far) = (mean(&own[k]), mean(&far[k]));
                println!("bare {h} m seed {seed} level {}: {:.2} from the near tree, which is {:.2} from itself; covers {:+.2}; {} triangles", k + 1, far.0, own.0, far.1, tris[k]);
                // Level 1 is what one sees from 1.6 to 4 heights away, and the turning picture is drawn from it. Level 2 has a tenth of the triangles.
                // It has to beat the birch before this one, which was 1.5 times as far off as it was from itself and lacked half of its wood.
                if k == 0 && far.0 >= own.0 || far.1.abs() > [0.2, 0.42][k] || tris[k] > most[k] {
                    bad.push(format!("{h} m seed {seed} level {}: {:.2} against {:.2}, covers {:+.2}, {} triangles", k + 1, far.0, own.0, far.1, tris[k]))
                }
            }
        }
        for h in [6., 12., 20.] {
            let of = |f: &dyn Fn(&(f32, u32, [Vec<(f32, f32)>; 2], [Vec<(f32, f32)>; 2], [usize; 2])) -> f32| all.iter().filter(|t| t.0 == h).map(f).sum::<f32>() / 12.;
            let (own, far) = (of(&|t| mean(&t.2[1]).0), of(&|t| mean(&t.3[1]).0));
            if far > own * 1.15 { bad.push(format!("{h} m level 2: {far:.2} against {own:.2} on average")) }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
    /// A bare birch carries a brown veil of twigs, near by and from afar. Once an old one had half as much as a young one: 2 percent of the picture at 20 m, against 4 at 6 m.
    #[test]
    fn a_bare_birch_has_its_veil_at_every_age() {
        for (h, least) in [(6., 4.), (10., 4.5), (20., 5.)] { for level in [0, 1] {
            let n: Vec<f32> = (1..=6).into_par_iter().map(|seed| {
                let t = bare(h, seed);
                let l = &t.lods[level];
                let d = far::look(&[(&l.wood, &t.bark.tex), (&l.leaves, t.leaves.as_ref().unwrap())], (Vec3::X, Vec3::Y, Vec3::Z), Vec2::new(0., h * 0.55), Vec2::splat(h * 0.5), 857);
                100. * d.iter().filter(|d| d.0[3] > 0 && d.0[0] < 125).count() as f32 / d.len() as f32
            }).collect();
            println!("veil {h} m level {level}: {n:.2?} percent");
            assert!(n.iter().all(|n| *n > least), "{h} m level {level}: {n:.2?}");
        } }
    }
    type Card = (usize, Vec<(Vec3, Vec3)>, Vec<Vec<(Vec3, f32)>>);
    thread_local! {
        /// For each far card: its level, the strokes one sees on it, and the wood drawn on that level. Only the test that needs them switches it on.
        pub(super) static CARDS: std::cell::RefCell<Option<Vec<Card>>> = const { std::cell::RefCell::new(None) };
    }
    /// On the finished far cards every twig has a way to drawn wood, whatever side one looks from and however small the picture is.
    /// It follows the strokes, not the painted pixels, and lets pass 3 cm between two strokes and 15 cm to the wood.
    #[test]
    fn every_far_twig_hangs_on_drawn_wood() {
        let near = |q: Vec3, a: Vec3, b: Vec3| { let d = b - a; q.distance(a + d * ((q - a).dot(d) / d.length_squared().max(1e-12)).clamp(0., 1.)) };
        let mut bad = vec![];
        for h in [12., 20.] {
            // One after another: a waiting thread would start the next tree and empty the list of this one.
            let trees: Vec<Vec<Card>> = (1..=12u32).map(|seed| { CARDS.set(Some(vec![])); bare(h, seed); CARDS.take().unwrap() }).collect();
            for level in [1, 2] { for share in [1f32, 0.5, 0.25, 0.1] {
                let all: Vec<(f32, f32)> = trees.par_iter().map(|cards| {
                    let (mut loose, mut sum) = (0., 0.);
                    for (_, twigs, wood) in cards.iter().filter(|c| c.0 == level) {
                        let twigs = &twigs[..((twigs.len() as f32 * share).ceil() as usize).max(3.min(twigs.len()))];
                        // Start with what touches the wood, then go on from twig to twig.
                        let mut held: Vec<bool> = twigs.iter().map(|t| wood.iter().any(|w| w.len() > 1 && seat(w, t.0).is_some_and(|s| s.0.distance(t.0) < s.1 + 0.15))).collect();
                        let mut todo: Vec<usize> = (0..twigs.len()).filter(|&i| held[i]).collect();
                        while let Some(i) = todo.pop() {
                            for j in 0..twigs.len() {
                                if !held[j] && near(twigs[j].0, twigs[i].0, twigs[i].1) < 0.03 { held[j] = true; todo.push(j) }
                            }
                        }
                        for (t, held) in twigs.iter().zip(held) { let l = t.0.distance(t.1); sum += l; if !held { loose += l } }
                    }
                    (loose, sum)
                }).collect();
                assert!(all.iter().all(|a| a.1 > 0.), "{h} m level {level}: a tree without twigs");
                let worst = all.iter().map(|(l, s)| l / s).fold(0., f32::max);
                println!("far twigs {h} m level {level}, {share} of the strokes, {} trees, {:.0} m: {:.3} of their length hangs on nothing, at worst {worst:.3}", all.len(), all.iter().map(|a| a.1).sum::<f32>(), all.iter().map(|a| a.0).sum::<f32>() / all.iter().map(|a| a.1).sum::<f32>());
                if worst > 0.02 { bad.push(format!("{h} m level {level}, {share}: {worst:.3}")) }
            } }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }
    thread_local! {
        /// For each card: its level, its limb on the stem, how many centimetres of twig its picture shows there, and how many the limb carries.
        pub(super) static SHOWN: std::cell::RefCell<Vec<(usize, usize, usize, usize)>> = const { std::cell::RefCell::new(vec![]) };
    }
    /// Every limb gets its share of the painted twigs. Once two limbs had them all.
    #[test]
    fn no_limb_of_a_bare_birch_has_twice_its_share_of_twigs() {
        let mut worst = (0f32, String::new());
        for h in [6., 12., 20.] { for seed in 1..=12 {
            SHOWN.take();
            bare(h, seed);
            let shown = SHOWN.take();
            for level in [1, 2] {
                let on = |v: &mut dyn Iterator<Item = &(usize, usize, usize, usize)>| v.fold((0, 0), |s, c| (s.0 + c.2, s.1 + c.3));
                let all = on(&mut shown.iter().filter(|c| c.0 == level));
                for arm in shown.iter().filter(|c| c.0 == level).map(|c| c.1).collect::<std::collections::BTreeSet<_>>() {
                    let one = on(&mut shown.iter().filter(|c| c.0 == level && c.1 == arm));
                    // A tiny shoot has too few twigs to count.
                    if one.1 * 50 < all.1 { continue }
                    let share = one.0 as f32 / all.0 as f32 / (one.1 as f32 / all.1 as f32);
                    if share > worst.0 { worst = (share, format!("{h} m seed {seed} level {level}")) }
                }
            }
        } }
        println!("share: at most {:.2} times what a limb should have, {}", worst.0, worst.1);
        assert!(worst.0 > 0. && worst.0 < 2., "{worst:?}");
    }
    /// The twigs on the cards of one near tree take the light like the same twigs made of round wood, wherever the sun stands.
    #[test]
    fn twigs_on_cards_are_as_bright_as_round_wood() {
        let t = bare(12., 1);
        let leaves = &t.lods[0].leaves;
        let mut round = MeshData::default();
        for c in leaves.pos.chunks_exact(4) {
            // Which of the four near pictures the card shows, and the way from its picture to the world.
            let i = leaves.pos.iter().position(|p| p == &c[0]).unwrap();
            let id = (leaves.uv[i].x * 4.) as usize;
            let on = |p: Vec2| (c[0] + c[1]) * 0.5 + (c[1] - c[0]) * ((p.x - 0.5) / 0.94) + (c[2] - c[0]) * ((0.985 - p.y) / 0.97);
            for ((a, b, r, _), _) in birch_sprig(t.params.seed, id, TWIG) {
                let r = (r * 256.).max(0.73) / 256. * c[0].distance(c[1]) / 0.94;
                tube(&mut round, &Tube { pts: &[(on(a), r), (on(b), r)], sides: 12, tile: Vec2::ONE, round: 1., swell: &|_, _| 1., give: &|_| 0., torn: None });
            }
        }
        let plain = |kind, v: [u8; 4]| Tex::new(4, 4, kind, v.repeat(16));
        let wood = PbrTextures { albedo: plain(TexKind::Color, [255; 4]), normal: plain(TexKind::Normal, [128, 128, 255, 255]), orm: plain(TexKind::Linear, [255, 200, 0, 0]) };
        let view = (Vec3::X, Vec3::Y, Vec3::Z);
        // How bright the twigs are on the whole, and how many of them get hardly any light.
        // A trace of light let through marks them as leaves, and then nothing turns to the eye.
        let mut plain_map = t.leaves.clone().unwrap();
        plain_map.orm.mips[0][3] = 1;
        let look = |m: &MeshData, tex: &PbrTextures, light: &dyn Fn(Vec3) -> f32| {
            let dots = far::look(&[(m, tex)], view, Vec2::new(0., 6.5), Vec2::splat(7.), 3000);
            let lit: Vec<f32> = dots.iter().filter(|d| d.0[3] > 0).map(|d| light((Vec3::new(d.1[0] as f32, d.1[1] as f32, d.1[2] as f32) / 127.5 - 1.).normalize())).collect();
            (lit.iter().sum::<f32>() / lit.len() as f32, lit.iter().filter(|l| **l < 0.05).count() as f32 / lit.len() as f32)
        };
        let sun = |x: f32, y: f32, z: f32| { let l = Vec3::new(x, y, z).normalize(); move |n: Vec3| n.dot(l).max(0.) };
        let lights: [(&str, Box<dyn Fn(Vec3) -> f32>); 4] = [("sun behind you", Box::new(sun(0.2, 0.6, 1.))), ("sun from the side", Box::new(sun(1., 0.6, 0.))), ("sun behind the tree", Box::new(sun(0.2, 0.6, -1.))), ("cloud", Box::new(|n: Vec3| 0.5 + 0.5 * n.y))];
        // Against the sun hardly any light is left, so a share of it says little. There the gap may be 3 percent of full light.
        let mut bad = vec![];
        for (name, light) in &lights {
            let real = look(&round, &wood, light);
            // Our shader turns each twig to the eye. An engine without it only has the normal map.
            for (how, tex, twigs) in [("our shader", t.leaves.as_ref().unwrap(), true), ("normal map only", &plain_map, false)] {
                let card = look(leaves, tex, light);
                println!("bare light, {name}, {how}: twigs on cards {:.3}, round wood {:.3}, {:+.0} percent; in the dark {:.2} against {:.2}", card.0, real.0, 100. * (card.0 / real.0 - 1.), card.1, real.1);
                if (card.0 - real.0).abs() > (0.15 * real.0).max(0.03) || twigs && (card.1 - real.1).abs() > 0.1 { bad.push((name, how)) }
            }
        }
        assert!(bad.is_empty(), "{bad:?}");
    }
}
