// Splinters weigh a thousandth of a block. In one solver with the blocks, a
// jammed one held them up, gave them energy and kept a heap from its rest. So the
// blocks fall first, as if there were none, and the splinters fall around them.
use super::contacts::{DT, Fit, SKIN, Solver, Surface, asleep, fixed_contacts, initial_fit, spread_support, Hit};
use super::{Body, Fall, Quat, Struck, Vec3, WAYS, way};

/// How fast one that is pinched slips out, in metres a second.
const SLIP: f32 = 1.0;
/// Deeper than this in a block, the soil or another splinter for a twentieth of a second is pinched.
const PINCHED: f32 = 0.004;

/// With 2 mm of air at most.
fn touch(a: &Body, b: &Body, dirs: &[Vec3; WAYS]) -> bool {
    let into = |a: &Body, b: &Body| a.corners.iter().any(|c| b.inside(a.x + a.q * *c, 0.002, dirs).is_some());
    into(a, b) || into(b, a)
}

/// How deep two wraps sit in each other, by their corners.
fn overlap(a: &Body, b: &Body, dirs: &[Vec3; WAYS]) -> f32 {
    if !a.near(b) {
        return 0.;
    }
    let into = |a: &Body, b: &Body| a.corners.iter().filter_map(|c| b.inside(a.x + a.q * *c, 0., dirs)).map(|h| h.0).fold(0., f32::max);
    into(a, b).max(into(b, a))
}

/// How deep a corner sits in stone that stands like the ground. Below zero it is outside.
fn in_standing(body: &Body, rock: &Struck, faces: &[Surface]) -> f32 {
    // The first is the rock that was hit. Only after some blows it stands.
    let stand = faces.iter().skip(!body.off_rock as usize);
    stand.flat_map(|f| body.corners.iter().filter_map(|c| f.depth(rock, body.x + body.q * *c))).map(|d| d.1).fold(f32::MIN, f32::max)
}

/// The nearest place, here or beside it, where it touches nothing solid, over the ground.
fn way_out(body: &mut Body, solid: &[&Body], ground: &impl Fn(f32, f32) -> f32, dirs: &[Vec3; WAYS], rock: &Struck, faces: &[Surface]) -> Vec3 {
    let from = body.x;
    let mut found = from;
    'far: for ring in 0..=60 {
        for k in 0..16 {
            let a = k as f32 * std::f32::consts::TAU / 16.;
            let mut to = from + Vec3::new(a.cos(), 0., a.sin()) * ring as f32 * 0.4 * body.reach;
            let sunk = body.corners.iter().map(|c| to + body.q * *c).map(|c| ground(c.x, c.z) - c.y).fold(0., f32::max);
            to.y += sunk;
            body.x = to;
            if solid.iter().all(|s| overlap(body, s, dirs) == 0.) && in_standing(body, rock, faces) < 0.001 {
                found = to;
                break 'far;
            }
        }
    }
    body.x = from;
    found
}

/// The paths of the splinters. `blocks` stand where they began, `paths` is how they fell.
pub(super) fn follow(
    blocks: Vec<Body>,
    paths: &mut [Fall],
    crumbs: Vec<Body>,
    ground: &impl Fn(f32, f32) -> f32,
    rock: &Struck,
    fresh: usize,
    faces: &[Surface],
) -> Vec<Fall> {
    let dirs: [Vec3; WAYS] = std::array::from_fn(way);
    let (n, count) = (blocks.len(), crumbs.len());
    let mut fits: Vec<Fit> = crumbs.iter().enumerate().map(|(i, c)| if i < fresh { Fit::default() } else { initial_fit(c, ground, rock, faces, 0.) }).collect();
    let mut b = blocks;
    b.extend(crumbs);
    // Nothing moves a block off its path.
    for block in &mut b[..n] {
        block.mass = f32::INFINITY;
        block.sleeping = false;
    }
    // They begin in the cracks. That overlap is forgiven, less and less for half a second.
    let mut room = Vec::new();
    for i in n..n + count {
        for j in 0..i {
            let deep = overlap(&b[i], &b[j], &dirs);
            if deep > 0. {
                room.push((i, j, deep));
            }
        }
    }
    let mut solver = Solver { hard: true, ..Default::default() };
    let mut supported = vec![false; n + count];
    let mut pinched = vec![0u32; n + count];
    let mut tight = pinched.clone();
    let heavy: Vec<f32> = b.iter().map(|b| b.mass).collect();
    let mut goal: Vec<Option<Vec3>> = vec![None; n + count];
    let mut done = vec![false; n + count];
    // Its way out has yet to be found. That happens once a frame.
    let mut asks = done.clone();
    // Pressed into the soil by a block. It stays there while one lies on it.
    let mut stuck = vec![false; n + count];
    // An earlier blow may have left some there. In the open none may stay in
    // the soil, so only its allowance for standing neighbours counts.
    for i in n + fresh..n + count {
        let deep = std::mem::take(&mut fits[i - n].soil);
        if deep <= 0.001 {
            continue;
        }
        if (0..n).any(|j| touch(&b[i], &b[j], &dirs)) || in_standing(&b[i], rock, faces) > -0.002 {
            stuck[i] = true;
            b[i].mass = f32::INFINITY;
        } else {
            // Its block is gone already, so it comes up now.
            b[i].sleeping = false;
        }
    }
    let long = paths.iter().map(Vec::len).max().unwrap_or(1);
    for frame in 1..=60 * 9 {
        // Where the blocks are at both ends of this frame.
        let still = frame >= long;
        let poses: Vec<[(Vec3, Quat); 2]> = (0..n)
            .map(|k| [frame - 1, frame].map(|f| {
                let (at, q) = paths[k][f.min(paths[k].len() - 1)];
                (at + q * b[k].middle, q)
            }))
            .collect();
        for (block, [(x, q), (to, turned)]) in b[..n].iter_mut().zip(&poses) {
            block.v = (*to - *x) * 60.;
            let turn = *turned * q.inverse();
            block.w = if turn.w < 0. { -turn } else { turn }.to_scaled_axis() * 60.;
        }
        // An old one lies still until something comes near.
        for i in n..n + count {
            // Whatever comes by within this frame, also between its two ends.
            let comes = |j: usize| {
                let (from, to) = if j < n {
                    if b[j].v == Vec3::ZERO && b[j].w == Vec3::ZERO {
                        return false;
                    }
                    (poses[j][0].0, poses[j][1].0)
                } else if b[j].sleeping {
                    return false;
                } else {
                    (b[j].x, b[j].x + b[j].v / 60.)
                };
                let way = to - from;
                let t = ((b[i].x - from).dot(way) / way.length_squared().max(1e-12)).clamp(0., 1.);
                (from + way * t).distance(b[i].x) <= b[j].reach + b[i].reach + SKIN
            };
            if b[i].sleeping && !done[i] && (0..n + count).any(|j| j != i && comes(j)) {
                b[i].sleeping = false;
                let pose = b[i].path[0];
                b[i].path.resize(frame, pose);
            }
        }
        for i in n..n + count {
            if goal[i].is_some() {
                // Of two that are stuck in each other the later one goes.
                let (before, rest) = b.split_at_mut(i);
                let (body, after) = rest.split_first_mut().unwrap();
                let after = after.iter().filter(|b| b.sleeping);
                let solid: Vec<&Body> = before.iter().enumerate().filter(|(k, _)| goal[*k].is_none()).map(|(_, b)| b).chain(after).collect();
                goal[i] = Some(way_out(body, &solid, ground, &dirs, rock, faces));
                asks[i] = false;
            }
        }
        for part in 0..4 {
            let share = (part + 1) as f32 / 4.;
            for (block, [(x, q), (to, turned)]) in b[..n].iter_mut().zip(&poses) {
                block.x = x.lerp(*to, share);
                block.q = q.slerp(*turned, share);
            }
            let time = ((frame - 1) * 4 + part + 1) as f32;
            let mut deepest = vec![0f32; n + count];
            let mut sunk = deepest.clone();
            let mut pressed = vec![false; n + count];
            for i in n..n + count {
                if b[i].sleeping || stuck[i] || goal[i].is_some() {
                    continue;
                }
                b[i].v.y -= 9.81 * DT;
                fixed_contacts(&b[i], ground, rock, faces, &fits[i - n], time, &mut solver.hits);
                // One that began low in the rock first gets half a second to come up.
                if time > 120. {
                    sunk[i] = solver.hits.iter().map(|h| h.depth).fold(0., f32::max);
                    deepest[i] = sunk[i];
                }
                if !solver.hits.is_empty() {
                    b[i].w *= 1. - 2.5 * DT;
                    b[i].v *= 1. - 0.6 * DT;
                }
                solver.patch(&b, i, None);
            }
            // What each could have by itself or from what it touches. More would come out of nothing.
            let mut most: Vec<f32> = b.iter().map(|b| b.v.length().max(b.w.length() * b.reach)).collect();
            let own = most.clone();
            for i in n..n + count {
                for j in 0..i {
                    // One of the two has to be a loose splinter, and none that slips out.
                    let loose = |k: usize| k >= n && !b[k].sleeping && !stuck[k];
                    if !(loose(i) || loose(j)) || goal[i].is_some() || goal[j].is_some() || !b[i].near(&b[j]) {
                        continue;
                    }
                    let first = room.iter().find(|r| r.0 == i && r.1 == j).map_or(0., |r| r.2);
                    let room = first * (1. - time / 120.).max(0.);
                    for (a, c, sign) in [(i, j, 1.), (j, i, -1.)] {
                        for (key, v) in b[a].corners.iter().enumerate() {
                            let at = b[a].x + b[a].q * *v;
                            if let Some((d, normal)) = b[c].inside(at, SKIN, &dirs)
                                && d - room >= -SKIN
                            {
                                solver.hits.push(Hit { key: 2 * key + usize::from(a == j), at, normal: normal * sign, depth: d - room });
                            }
                        }
                    }
                    if solver.hits.is_empty() {
                        continue;
                    }
                    let deep = solver.hits.iter().map(|h| h.depth).fold(0., f32::max);
                    let late = if b[i].sleeping || stuck[i] { j } else { i };
                    pressed[i] |= j < n && solver.hits.iter().any(|h| h.normal.y < -0.3);
                    deepest[late] = deepest[late].max(deep);
                    most[i] = most[i].max(own[j]);
                    most[j] = most[j].max(own[i]);
                    solver.patch(&b, i, Some(j));
                }
            }
            for p in &solver.points {
                p.push(&mut b, p.impulse);
            }
            for _ in 0..8 {
                for p in &mut solver.points {
                    p.solve(&mut b);
                }
            }
            supported.fill(false);
            supported[..n].fill(true);
            (n..n + count).filter(|i| done[*i] || stuck[*i]).for_each(|i| supported[i] = true);
            spread_support(&solver.points, &mut supported);
            for i in n..n + count {
                if b[i].sleeping {
                    continue;
                }
                if stuck[i] {
                    // Once the block has gone it lies in the open, and has to come to rest by itself.
                    if !(0..n).any(|j| touch(&b[i], &b[j], &dirs)) && in_standing(&b[i], rock, faces) <= -0.002 {
                        (stuck[i], pinched[i], tight[i], b[i].mass) = (false, 0, 0, heavy[i]);
                        continue;
                    }
                    // A block that comes further down only presses it deeper.
                    let deep = (0..n).map(|j| overlap(&b[i], &b[j], &dirs)).fold(0., f32::max);
                    if deep > 0.001 {
                        b[i].x.y -= deep.min(SLIP * DT);
                    }
                    continue;
                }
                if let Some(to) = goal[i] {
                    let left = to - b[i].x;
                    b[i].x += left.clamp_length_max(SLIP * DT);
                    if !asks[i] && left.length() <= SLIP * DT {
                        goal[i] = None;
                        pinched[i] = 0;
                    }
                    (b[i].v, b[i].w, b[i].calm) = (Vec3::ZERO, Vec3::ZERO, 0.);
                    continue;
                }
                let body = &mut b[i];
                // A bounce gives back a fifth, and an overlap is freed slowly.
                let top = own[i].max(1.22 * most[i] + 0.15);
                body.v = body.v.clamp_length_max(top);
                body.w = body.w.clamp_length_max((top / body.reach).min(25.));
                body.x += body.v * DT;
                body.q = (Quat::from_scaled_axis(body.w * DT) * body.q).normalize();
                let speed = body.v.length().max(body.w.length() * body.reach);
                body.calm = if still && supported[i] && speed < 0.07 { body.calm + 1. } else { 0. };
                pinched[i] = if deepest[i] > PINCHED { pinched[i] + 1 } else { 0 };
                // Or half a second in something by more than a resting one ever is.
                tight[i] = if deepest[i] > 0.001 { tight[i] + 1 } else { 0 };
                if pinched[i] >= 12 || tight[i] >= 120 {
                    tight[i] = 0;
                    #[cfg(test)]
                    PHASES.with_borrow_mut(|p| p[part] += 1);
                    if pressed[i] && sunk[i] > PINCHED {
                        stuck[i] = true;
                        b[i].mass = f32::INFINITY;
                        (b[i].v, b[i].w) = (Vec3::ZERO, Vec3::ZERO);
                    } else {
                        goal[i] = Some(b[i].x);
                        asks[i] = true;
                    }
                }
            }
            std::mem::swap(&mut solver.points, &mut solver.previous);
            solver.points.clear();
        }
        for i in n..n + count {
            if !b[i].sleeping {
                let body = &mut b[i];
                body.path.push((body.x - body.q * body.middle, body.q));
                // The blocks are done, so nothing will move it again but another splinter. Those take it for solid.
                if still && (stuck[i] || asleep(body)) {
                    (body.sleeping, body.mass) = (true, f32::INFINITY);
                    (body.v, body.w) = (Vec3::ZERO, Vec3::ZERO);
                    done[i] = true;
                }
            }
        }
        if still && b[n..].iter().all(|b| b.sleeping) {
            break;
        }
    }
    // All that moved end together. One pose alone means that it slept through the blow.
    let mut own: Vec<Fall> = b.into_iter().skip(n).map(|b| b.path).collect();
    let long = own.iter().map(Vec::len).max().unwrap_or(1).max(long);
    for path in own.iter_mut().chain(paths.iter_mut()).filter(|p| p.len() > 1) {
        let last = *path.last().unwrap();
        path.resize(long, last);
    }
    own
}

#[cfg(test)]
thread_local! {
    /// In which quarter of a frame splinters were found to be pinched.
    static PHASES: std::cell::RefCell<[u32; 4]> = const { std::cell::RefCell::new([0; 4]) };
}
#[cfg(test)]
mod tests {
    use super::super::Piece;
    use super::*;
    use crate::rock::RockParams;

    fn cube(half: f32, at: Vec3, splinter: bool) -> Body {
        let corners = (0..8).map(|i| { let s = |bit: i32| if i & bit == 0 { -half } else { half }; Vec3::new(s(1), s(2), s(4)) }).collect();
        let piece = Piece { params: RockParams::default(), at, middle: Vec3::ZERO, share: 1., heft: half.powi(3), out: false, remnant: false, splinter, smashed: false, corners };
        Body::new(&piece, Vec3::ZERO, Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO, false)
    }
    /// Only its cut surfaces would matter here, and there are none.
    fn rock() -> Struck {
        RockParams { texture_size: 64, mesh_resolution: 40, sim_resolution: 64, lods: 1, ..Default::default() }.shatter(3, 1).unwrap()
    }
    /// Between two blocks that stand too close, whenever in a frame it is found to be pinched.
    #[test]
    fn a_pinched_splinter_gets_out_in_every_quarter_of_a_frame() {
        let (rock, dirs): (_, [Vec3; WAYS]) = (rock(), std::array::from_fn(way));
        let mut seen = [0; 4];
        for step in 0..32 {
            PHASES.set([0; 4]);
            let apart = 0.15 + step as f32 * 0.00025;
            let blocks = vec![cube(0.15, Vec3::new(-apart, 0.15, 0.), false), cube(0.15, Vec3::new(apart, 0.15, 0.), false)];
            let mut paths: Vec<Fall> = blocks.iter().map(|b| vec![(b.x, b.q); 2]).collect();
            let own = follow(blocks.clone(), &mut paths, vec![cube(0.01, Vec3::Y * 0.01, true)], &|_, _| 0., &rock, 1, &[]);
            assert!(own[0].iter().all(|(x, q)| x.is_finite() && q.is_finite()));
            let mut end = cube(0.01, Vec3::ZERO, true);
            (end.x, end.q) = *own[0].last().unwrap();
            let deep = blocks.iter().map(|b| overlap(&end, b, &dirs)).fold(0., f32::max);
            let tries = PHASES.take();
            assert!(deep < 0.002, "gap {step}: still {deep} m in a block after {} frames, pinched {tries:?}", own[0].len());
            // Found once, it goes. It does not wait to be found again.
            assert!(tries.iter().sum::<u32>() <= 1, "gap {step}: found pinched more than once {tries:?}");
            (0..4).for_each(|k| seen[k] += tries[k]);
        }
        assert!(seen.iter().all(|n| *n > 0), "not every quarter was tried: {seen:?}");
    }
    /// Nothing comes near this one, and nothing lies on it.
    #[test]
    fn an_old_splinter_in_the_open_comes_up_by_itself() {
        let mut old = cube(0.01, Vec3::Y * -0.002, true);
        old.sleeping = true;
        let far = cube(0.1, Vec3::new(5., 0.1, 0.), false);
        let own = follow(vec![far.clone()], &mut [vec![(far.x, far.q); 2]], vec![old], &|_, _| 0., &rock(), 0, &[]);
        let low = own[0].last().unwrap().0.y - 0.01;
        assert!((-0.001..0.002).contains(&low), "its lower side is at {low} m after {} frames", own[0].len());
    }
    /// A block of 2 cm goes 10 cm in one frame, over a stone of 5 mm in the middle of its way.
    #[test]
    fn a_fast_block_wakes_an_old_splinter_it_passes_over() {
        let mut old = cube(0.003, Vec3::Y * 0.003, true);
        old.sleeping = true;
        for (from, to) in [(-0.05, 0.05), (-0.03, 0.07)] {
            let block = cube(0.012, Vec3::new(from, 0.012, 0.), false);
            let mut paths = vec![vec![(block.x, block.q), (block.x.with_x(to), block.q)]];
            let own = follow(vec![block], &mut paths, vec![old.clone()], &|_, _| 0., &rock(), 0, &[]);
            assert!(own[0].len() > 1, "it slept while a block went through it from {from} to {to}");
            assert!(own[0].iter().all(|(x, q)| x.is_finite() && q.is_finite()));
        }
    }
}
