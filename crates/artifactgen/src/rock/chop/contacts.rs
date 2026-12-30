// Both sides of a fracture can support weight in several places. Keep those
// places together through each solve, including contacts with the ground.
use super::{Body, Fall, Quat, Struck, Vec3, WAYS, way};

const DT: f32 = 1.0 / 240.0;
// Start solving half a millimetre early. A positive gap still permits closing.
pub(super) const SKIN: f32 = 0.0005;

impl Body {
    pub(super) fn near(&self, other: &Body) -> bool {
        self.x.distance(other.x) <= self.reach + other.reach + SKIN
    }
}

// A blow can reach a second pile later in the fall. Flood through
// overlapping bounds before applying gravity, even up a stack whose
// pieces arrived in reverse order. Keep indices stable for warm starts.
fn wake(b: &mut [Body], step: usize) {
    while b.iter().any(|body| body.sleeping) {
        let mut changed = false;
        for i in 0..b.len() {
            if b[i].sleeping {
                continue;
            }
            for j in 0..b.len() {
                if b[j].sleeping && b[i].near(&b[j]) {
                    b[j].sleeping = false;
                    let pose = b[j].path[0];
                    b[j].path.resize(1 + (step - 1) / 4, pose);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }
}

#[derive(Clone, Copy)]
struct Hit {
    key: usize,
    at: Vec3,
    normal: Vec3,
    depth: f32,
}

// n points towards i. None for j means fixed ground or the unbroken stone.
// a and b are lever arms to the same world point, so each pair conserves momentum.
struct Point {
    hit: Hit,
    i: usize,
    j: Option<usize>,
    a: Vec3,
    b: Vec3,
    target: f32,
    normal_mass: f32,
    tangent_mass: f32,
    impulse: Vec3,
}

impl Point {
    fn speed(&self, bodies: &[Body]) -> Vec3 {
        let mut v = bodies[self.i].speed(self.a);
        if let Some(j) = self.j {
            v -= bodies[j].speed(self.b);
        }
        v
    }
    fn push(&self, bodies: &mut [Body], p: Vec3) {
        bodies[self.i].knock(self.a, p);
        if let Some(j) = self.j {
            bodies[j].knock(self.b, -p);
        }
    }
    fn solve(&mut self, bodies: &mut [Body]) {
        let v = self.speed(bodies);
        let n = self.hit.normal;
        let vn = v.dot(n);
        let before = self.impulse;
        // Clamp the total impulse. A later pass must be able to undo an
        // earlier one as load shifts between the corners of a patch.
        let load = before.dot(n);
        let pressure = (load + (self.target - vn) * self.normal_mass).max(0.0);
        let slip = before - n * load - (v - n * vn) * self.tangent_mass;
        self.impulse = n * pressure + slip.clamp_length_max(0.65 * pressure);
        self.push(bodies, self.impulse - before);
    }
}

#[derive(Default)]
struct Solver {
    hits: Vec<Hit>,
    points: Vec<Point>,
    previous: Vec<Point>,
}

impl Solver {
    // Begin with the deepest corner, then cover the footprint as widely as possible.
    fn patch(&mut self, bodies: &[Body], i: usize, j: Option<usize>) {
        let start = self.points.len();
        for _ in 0..4 {
            let mut best = None;
            let mut score = f32::MIN;
            for (k, h) in self.hits.iter().enumerate() {
                let d = if start == self.points.len() {
                    h.depth
                } else {
                    self.points[start..].iter().map(|p| p.hit.at.distance_squared(h.at)).fold(f32::MAX, f32::min)
                };
                if d > score {
                    best = Some(k);
                    score = d;
                }
            }
            let Some(k) = best else { break };
            if start < self.points.len() && score < 1e-8 {
                break;
            }
            let hit = self.hits.swap_remove(k);
            let a = hit.at - bodies[i].x;
            let b = j.map_or(Vec3::ZERO, |j| hit.at - bodies[j].x);
            let give = |n| bodies[i].give(a, n) + j.map_or(0., |j| bodies[j].give(b, n));
            let n = hit.normal;
            let t = n.any_orthonormal_vector();
            // The sum of the two tangential responses bounds the response in
            // any sliding direction. Take a conservative step inside the friction cone.
            let mut p = Point {
                hit,
                i,
                j,
                a,
                b,
                target: 0.,
                normal_mass: give(n).recip(),
                tangent_mass: 1.0 / (give(t) + give(n.cross(t))),
                impulse: Vec3::ZERO,
            };
            // Set restitution once, before warm starting. Correct depth through
            // velocity so friction sees the correction too. Allow 0.2 mm of give.
            let approach = -p.speed(bodies).dot(n);
            p.target = ((hit.depth - 0.0002) * (0.18 / DT)).clamp(-0.15, 0.35);
            if approach > 0.4 {
                p.target = p.target.max(approach * 0.22);
            }
            // Match a corner on the same side, and drop the old impulse when
            // it has moved around a sharp edge onto another face.
            if let Some(old) =
                self.previous.iter().find(|q| q.i == i && q.j == j && q.hit.key == hit.key && q.hit.normal.dot(n) > 0.98)
            {
                p.impulse = old.impulse;
            }
            self.points.push(p);
        }
        self.hits.clear();
    }
}

pub(super) struct Anchor {
    pub slot: usize,
    pub pos: Vec3,
    pub rot: Quat,
    pub shift: Vec3,
    pub cuts: Vec<super::Cell>,
}

struct Surface<'a> {
    rot: Quat,
    shift: Vec3,
    cuts: &'a [super::Cell],
}

impl Surface<'_> {
    fn depth(&self, rock: &Struck, at: Vec3) -> Option<(Vec3, f32)> {
        let l = (self.rot.inverse() * (at - self.shift)) / rock.k + rock.foot;
        (l.abs().max_element() < 1.2).then(|| (l, -rock.field.coarse_with(l, self.cuts) * rock.k.min_element()))
    }
}

// Resting stones already have a fit to the ground and to each cut
// surface. Keep that fit instead of opening the crack a second time.
#[derive(Default)]
struct Fit {
    soil: f32,
    stone: Vec<f32>,
}

fn initial_fit(body: &Body, ground: &impl Fn(f32, f32) -> f32, rock: &Struck, faces: &[Surface]) -> Fit {
    let mut fit = Fit { soil: 0., stone: vec![0.; faces.len()] };
    for c in &body.corners {
        let at = body.x + body.q * *c;
        fit.soil = fit.soil.max(ground(at.x, at.z) - at.y);
        for (face, room) in faces.iter().zip(&mut fit.stone) {
            if let Some((_, d)) = face.depth(rock, at) {
                *room = room.max(d);
            }
        }
    }
    fit
}

fn fixed_contacts(
    body: &Body,
    ground: &impl Fn(f32, f32) -> f32,
    rock: &Struck,
    faces: &[Surface],
    fit: &Fit,
    step: usize,
    hits: &mut Vec<Hit>,
) {
    for (key, c) in body.corners.iter().enumerate() {
        let at = body.x + body.q * *c;
        let depth = ground(at.x, at.z) - at.y - fit.soil;
        if depth >= -SKIN {
            let e = 0.001;
            let normal = Vec3::new(
                ground(at.x - e, at.z) - ground(at.x + e, at.z),
                2. * e,
                ground(at.x, at.z - e) - ground(at.x, at.z + e),
            )
            .normalize_or(Vec3::Y);
            hits.push(Hit { key, at, normal, depth: depth * normal.y });
        }
        for (i, face) in faces.iter().enumerate() {
            if i == 0 && !body.off_rock {
                continue;
            }
            let Some((l, d)) = face.depth(rock, at) else { continue };
            let room = fit.stone.get(i).copied().unwrap_or_else(|| {
                if i == 0 { 0.012 * rock.rock.size * (1.0 - step as f32 / 120.0).max(0.0) } else { 0. }
            });
            let depth = d - room;
            if depth >= -SKIN {
                let normal = face.rot * (rock.field.normal_with(l, face.cuts) / rock.k).normalize_or(Vec3::Y);
                hits.push(Hit { key: key + (i + 1) * body.corners.len(), at, normal, depth });
            }
        }
    }
}
// A wedged chip can be below the centres of both its neighbours.
// Only components connected to fixed stone or soil can go to sleep.
fn spread_support(points: &[Point], supported: &mut [bool]) {
    // Rebuild the support graph from this step's upward loads. A contact
    // that has opened, or a neighbour falling with us, cannot carry us.
    supported.fill(false);
    for _ in 0..supported.len() {
        let mut change = false;
        for p in points {
            if p.impulse.y > 0.0 && !supported[p.i] && p.j.is_none_or(|j| supported[j]) {
                supported[p.i] = true;
                change = true;
            }
            if let Some(j) = p.j
                && p.impulse.y < 0.0
                && supported[p.i]
                && !supported[j]
            {
                supported[j] = true;
                change = true;
            }
        }
        if !change {
            break;
        }
    }
}

fn advance(b: &mut [Body], points: &[Point], supported: &mut [bool], step: usize) {
    spread_support(points, supported);
    for (i, body) in b.iter_mut().enumerate() {
        if body.sleeping {
            continue;
        }
        body.w = body.w.clamp_length_max(25.);
        body.x += body.v * DT;
        body.q = (Quat::from_scaled_axis(body.w * DT) * body.q).normalize();
        // A supported stone can rock back and forth by a fraction of a
        // millimetre. Reject blows here and check actual travel below.
        let speed = body.v.length().max(body.w.length() * body.reach);
        body.calm = if supported[i] && speed < 0.07 { body.calm + 1 } else { 0 };
        if step % 4 == 0 {
            body.path.push((body.x - body.q * body.middle, body.q));
        }
    }
}

fn asleep(body: &Body) -> bool {
    if body.calm <= 50 {
        return false;
    }
    // Check every displayed pose over 0.2 s, including rotation. A swing
    // that returns to its starting point must still fit inside 0.9 mm.
    body.path.iter().rev().skip(1).take(12).all(|&(x, q)| {
        body.corners.iter().all(|v| (body.x + body.q * *v).distance_squared(x + q * (*v + body.middle)) < 0.0009f32.powi(2))
    })
}

pub(super) fn tumble(
    mut b: Vec<Body>,
    rot0: Quat,
    shift: Vec3,
    ground: &(impl Fn(f32, f32) -> f32 + Sync),
    rock: &Struck,
    fresh: usize,
    anchors: &[Anchor],
) -> Vec<Fall> {
    // Slot zero is the current fracture. Only its own fresh chips may
    // use temporary clearance there. Later slots are standing neighbours.
    let mut faces = vec![Surface { rot: rot0, shift, cuts: &rock.field.chops }];
    faces.extend(anchors.iter().map(|a| Surface { rot: a.rot, shift: a.shift, cuts: &a.cuts }));
    let fits: Vec<_> = b.iter().enumerate().map(|(i, body)| {
        if i < fresh { Fit::default() } else { initial_fit(body, ground, rock, &faces) }
    }).collect();
    let dirs: [Vec3; WAYS] = std::array::from_fn(way);
    let n = b.len();
    // A convex wrap can bridge a hollow. Subtract only the interlock
    // present in the intact rock, separately for each direction.
    // Keep only actual overlaps. A long replay can leave many isolated stones.
    let mut slack = vec![Vec::new(); n];
    for i in 0..n {
        for j in 0..n {
            if i != j && b[i].near(&b[j]) {
                let depth = b[i]
                    .corners
                    .iter()
                    .filter_map(|c| b[j].inside(b[i].x + b[i].q * *c, 0., &dirs))
                    .map(|h| h.0)
                    .fold(0.0, f32::max);
                if depth > 0. {
                    slack[i].push((j, depth));
                }
            }
        }
    }
    let mut solver = Solver::default();
    let mut supported = vec![false; n];
    for step in 1..=240 * 9 {
        wake(&mut b, step);
        for i in 0..n {
            let body = &mut b[i];
            if body.sleeping {
                continue;
            }
            body.v.y -= 9.81 * DT;
            fixed_contacts(body, ground, rock, &faces, &fits[i], step, &mut solver.hits);
            if !solver.hits.is_empty() {
                body.w *= 1.0 - 2.5 * DT;
                body.v *= 1.0 - 0.6 * DT;
            }
            solver.patch(&b, i, None);
        }
        for i in 0..n {
            if b[i].sleeping {
                continue;
            }
            for j in i + 1..n {
                if b[j].sleeping || !b[i].near(&b[j]) {
                    continue;
                }
                // Collect the overlap from both sets of extreme corners.
                // The low bit of the key names the side of the fracture.
                for (a, c, sign) in [(i, j, 1.), (j, i, -1.)] {
                    let room = slack[a].iter().find(|t| t.0 == c).map_or(0., |t| t.1);
                    for (key, v) in b[a].corners.iter().enumerate() {
                        let at = b[a].x + b[a].q * *v;
                        if let Some((d, normal)) = b[c].inside(at, SKIN, &dirs) {
                            if d - room >= -SKIN {
                                solver.hits.push(Hit {
                                    key: 2 * key + usize::from(a == j),
                                    at,
                                    normal: normal * sign,
                                    depth: d - room,
                                });
                            }
                        }
                    }
                }
                solver.patch(&b, i, Some(j));
            }
        }
        // Apply last step's loads once. Each pass sees the latest
        // velocities from every other point, including neighbouring pairs.
        for p in &solver.points {
            p.push(&mut b, p.impulse);
        }
        for _ in 0..8 {
            for p in &mut solver.points {
                p.solve(&mut b);
            }
        }
        advance(&mut b, &solver.points, &mut supported, step);
        // Sleep the whole pile together. A later impact can still disturb
        // any individual piece until every one has support and is quiet.
        if step % 4 == 0 && b.iter().all(|body| body.sleeping || asleep(body)) {
            break;
        }
        std::mem::swap(&mut solver.points, &mut solver.previous);
        solver.points.clear();
    }
    b.into_iter().map(|b| b.path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rock::{RockParams, presets};

    #[test]
    fn supported_granite_stops_rocking() {
        let rock = RockParams {
            texture_size: 64,
            mesh_resolution: 40,
            sim_resolution: 80,
            lods: 1,
            ..presets().into_iter().find(|p| p.0.contains("Granite")).unwrap().1
        }
        .shatter(5, 1)
        .unwrap();
        let (rest, falls) = rock.fall(Vec3::Z, Quat::IDENTITY, Vec3::ZERO, |_, _| 0., 2);
        let frames = falls.iter().chain(std::iter::once(&rest)).map(Vec::len).max().unwrap();
        assert!(frames < 541, "granite took {frames} frames");
    }

    fn limestone_block() -> RockParams {
        use crate::rock::{Carve, How, Outline};
        limestone().carved(Carve { outline: Outline::Block, how: How::Cut, ..Default::default() }, 1.)
    }

    #[test]
    fn hitting_a_chip_leaves_the_rock_in_the_ground() {
        let first = limestone_block().strike(Vec3::new(0.2, 0.5, 0.3), Vec3::NEG_Z, 0.35, 4).unwrap();
        let base = -0.05 * Vec3::Y;
        let (rest, _) = first.fall(Vec3::ZERO, Quat::IDENTITY, base, |_, _| 0., 4);
        assert_eq!(rest.len(), 1);
        let (pos, q) = rest[0];
        let chip = &first.pieces[0];
        // Set the chip beside the foot on level soil. The two bounding
        // spheres overlap, independent of the chip's flight on this CPU.
        let (on, rot) = (Vec3::Z * 0.53, Quat::IDENTITY);
        let second = chip.params.strike(chip.at + chip.middle, Vec3::NEG_Z, 0.08, 2).unwrap();
        let (_, _, paths) = second.fall_with(Vec3::Z, rot, on - rot * chip.at, |_, _| 0., 2, &[(&first.rest, pos, q)]);
        let rise = paths[0].iter().map(|(p, _)| p.distance(pos)).fold(0., f32::max);
        eprintln!("anchored rock moved {rise} m");
        assert!(rise < 0.001, "anchored rock moved {rise} m");
    }

    #[test]
    fn an_old_stone_does_not_dip_into_a_fixed_face() {
        // A horizontal saw cut gives a known flat shelf. Remove the offcut.
        let p = limestone_block();
        let shelf = Vec3::Y * p.extent().y * 0.55;
        let mut cut = p.halve(shelf, Vec3::Y, false, 1).unwrap();
        cut.pieces.clear();
        let passenger = cube(0.03, 0.);
        for sunk in [0., 0.004] {
            let pos = shelf + Vec3::Y * (0.03 - sunk);
            let (base, _, paths) = cut.fall_with(Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO, |_, _| 0., 1, &[(&passenger, pos, Quat::IDENTITY)]);
            assert_eq!(base.len(), 1);
            assert!(paths[0].len() > 1);
            let drift = paths[0].iter().map(|(p, _)| p.distance(pos)).fold(0., f32::max);
            eprintln!("stone set {sunk} m into shelf moved {drift} m");
            assert!(drift < 0.002, "stone on shelf moved {drift} m");
        }
    }

    #[test]
    fn a_fresh_piece_lands_on_the_old_base() {
        let p = limestone_block();
        let shelf = Vec3::Y * p.extent().y * 0.55;
        let mut cut = p.halve(shelf, Vec3::Y, false, 1).unwrap();
        let anchor = cut.rest.clone();
        let at = anchor.at - 0.05 * Vec3::Y;
        // Drop a known cube onto the sawn face of the previous remnant.
        // Merely leaving the base out of the heap lets it fall through.
        cut.rest = cube(0.03, 0.50);
        cut.pieces.clear();
        let (fall, _, old) = cut.fall_with(Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO, |_, _| 0., 1, &[(&anchor, at, Quat::IDENTITY)]);
        assert_eq!(old[0].len(), 1);
        assert_eq!(old[0][0], (at, Quat::IDENTITY));
        let (end, q) = *fall.last().unwrap();
        let low = cut.rest.corners.iter().map(|v| (end + q * *v).y).fold(f32::MAX, f32::min);
        assert!((low - (shelf.y - 0.05)).abs() < 0.002, "cube bottom at {low} m");
    }

    fn limestone() -> RockParams {
        RockParams {
            texture_size: 64,
            mesh_resolution: 40,
            sim_resolution: 80,
            lods: 1,
            ..presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1
        }
    }
    #[test]
    fn limestone_heaps_settle() {
        let p = limestone();
        let dirs = std::array::from_fn(way);
        // Measure additional overlap of the same wraps as in the intact rock.
        let depth = |a: &Body, b: &Body| {
            a.corners.iter().filter_map(|v| b.inside(a.x + a.q * *v, 0.001, &dirs)).map(|(d, _)| d).fold(f32::MIN, f32::max)
        };
        let mut times = Vec::new();
        for count in [3, 5] {
            let s = p.shatter(count, 1).unwrap();
            let make = || {
                std::iter::once(&s.rest)
                    .chain(&s.pieces)
                    .map(|p| Body::new(p, Vec3::ZERO, Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO, false))
                    .collect::<Vec<_>>()
            };
            let initial = make();
            for slope in [false, true] {
                let ground = |x: f32, z: f32| if slope { 0.25 * x + 0.05 * (3. * z).sin() } else { 0. };
                for seed in 0..12 {
                    let (rest, falls) = s.fall(Vec3::Z, Quat::IDENTITY, Vec3::ZERO, ground, seed);
                    let case = format!("count {count}, slope {slope}, seed {seed}");
                    let frames = falls.iter().chain(std::iter::once(&rest)).map(Vec::len).max().unwrap();
                    times.push(frames - 1);
                    assert!(frames < 541, "{case} took {frames} frames");
                    let mut end = make();
                    for (b, f) in end.iter_mut().zip(std::iter::once(&rest).chain(&falls)) {
                        let (at, q) = *f.last().unwrap();
                        b.x = at + q * b.middle;
                        b.q = q;
                        let (was, r) = f[f.len().saturating_sub(13)];
                        for v in &b.corners {
                            assert!((b.x + q * *v).distance(was + r * (*v + b.middle)) < 0.001, "{case} still moving");
                        }
                    }
                    let mut supported = vec![false; end.len()];
                    let mut links = vec![];
                    for (i, a) in end.iter().enumerate() {
                        let height = a
                            .corners
                            .iter()
                            .map(|c| {
                                let v = a.x + a.q * *c;
                                v.y - ground(v.x, v.z)
                            })
                            .fold(f32::MAX, f32::min);
                        supported[i] = height <= 0.001;
                        assert!(height >= -0.005, "{case} piece {i} below ground by {} m", -height);
                        for (j, b) in end.iter().enumerate() {
                            if i == j {
                                continue;
                            }
                            let sink = depth(a, b) - depth(&initial[i], &initial[j]).max(0.);
                            assert!(sink <= 0.005, "{case} pieces {i} and {j} overlap by {sink} m");
                            if sink >= -0.001 {
                                links.push((i, j));
                            }
                        }
                    }
                    // Trace a continuous chain of gaps under one millimetre to soil.
                    for _ in &end {
                        for &(i, j) in &links {
                            if supported[i] || supported[j] {
                                supported[i] = true;
                                supported[j] = true;
                            }
                        }
                    }
                    assert!(supported.iter().all(|s| *s), "{case} missing support {supported:?}");
                }
            }
        }
        // Paths contain the initial pose, then 60 samples per second.
        times.sort_unstable();
        let mid = times.len() / 2;
        let median = (times[mid - 1] + times[mid]) as f32 / 120.;
        assert!(median < 2., "median fall took {median} s");
    }

    fn cube(half: f32, y: f32) -> super::super::Piece {
        let mut piece = super::super::Piece {
            params: limestone(),
            at: Vec3::Y * y,
            middle: Vec3::ZERO,
            share: 1.,
            heft: half.powi(3),
            out: false,
            remnant: false,
            corners: vec![],
        };
        piece.corners = (0..8)
            .map(|i| {
                let sign = |bit: i32| if i & bit == 0 { -half } else { half };
                Vec3::new(sign(1), sign(2), sign(4))
            })
            .collect();
        piece
    }

    fn block(half: f32, y: f32, v: Vec3) -> Body {
        Body::new(&cube(half, y), v, Vec3::ZERO, Quat::IDENTITY, Vec3::ZERO, false)
    }

    #[test]
    fn a_chip_on_a_flake_comes_down_when_the_flake_is_hit_away() {
        let mut rock = limestone().shatter(3, 1).unwrap();
        rock.rest = cube(0.05, 0.15);
        rock.rest.at.x = -2.;
        let mut flake = cube(0.07, 0.01);
        for v in &mut flake.corners {
            v.y = v.y.signum() * 0.01;
        }
        flake.out = true;
        rock.pieces = vec![flake];
        // A previous cut left 5 cm of a metre-wide rock on the 2 cm flake.
        let mut chip = cube(0.025, 0.);
        chip.params.size = 1.;
        chip.remnant = true;
        let old = [(&chip, Vec3::Y * 0.045, Quat::IDENTITY)];
        let (_, loose, paths) = rock.fall_with(Vec3::X * 4., Quat::IDENTITY, Vec3::ZERO, |_, _| 0., 1, &old);
        assert!(loose[0].last().unwrap().0.x > 0.15);
        let (end, turn) = *paths[0].last().unwrap();
        let low = chip.corners.iter().map(|v| (end + turn * *v).y).fold(f32::MAX, f32::min);
        assert!(low.abs() < 0.001, "chip bottom at {low} m");
    }

    #[test]
    fn an_old_chip_follows_the_remnant_down() {
        // Knock away 25 cm under a slab. Its passenger must drop with it
        // and hit it, even if it subsequently rolls off the edge.
        let mut rock = limestone().shatter(3, 1).unwrap();
        rock.rest = cube(0.25, 0.50);
        rock.pieces.clear();
        let chip = cube(0.06, 5.);
        let pos = Vec3::Y * 0.81;
        let q = Quat::from_rotation_y(0.5);
        let far = Vec3::new(10., 0.06, 0.);
        let old = [(&chip, far, q), (&chip, pos, q)];
        let (base, _, paths) = rock.fall_with(Vec3::X, Quat::IDENTITY, Vec3::ZERO, |_, _| 0., 1, &old);
        assert_eq!(paths[0], [(far, q)]);
        assert_eq!(paths[1][0], (pos, q));
        assert_eq!(paths[1].len(), base.len());
        // After a third of a second a chip in free fall would be at 26 cm.
        // A sleeping one would still be at 81 cm. The slab catches it.
        let y = paths[1][20].0.y;
        assert!((0.45..0.75).contains(&y), "chip at {y} m");
        let (end, turn) = *paths[1].last().unwrap();
        let low = chip.corners.iter().map(|v| (end + turn * *v).y).fold(f32::MAX, f32::min);
        assert!(low.abs() < 0.005 || (low - 0.50).abs() < 0.005, "chip bottom at {low}, centre {end}");
    }

    #[test]
    fn a_late_impact_wakes_the_whole_stack() {
        // The hammer reaches the base just after the third displayed frame.
        // The top precedes its support in the list. A distant piece stays put.
        let mut pile = [
            block(0.10, 0.60, Vec3::ZERO),
            block(0.25, 0.25, Vec3::ZERO),
            block(0.10, 0.25, Vec3::ZERO),
            block(0.10, 0.25, Vec3::ZERO),
        ];
        pile[2].x.x = 10.;
        pile[3].x.x = -2.;
        for body in &mut pile[..3] {
            body.sleeping = true;
        }
        wake(&mut pile, 1);
        assert!(pile[..3].iter().all(|b| b.sleeping));
        pile[3].x.x = -0.50;
        wake(&mut pile, 14);
        for b in &pile[..2] {
            assert!(!b.sleeping);
            assert_eq!(b.path, vec![b.path[0]; 4]);
        }
        assert!(pile[2].sleeping);
        assert_eq!(pile[2].path.len(), 1);
    }

    #[test]
    fn still_is_not_supported() {
        // The last contact with the floor disappeared this step. Even at
        // zero relative speed the two stones alone cannot support each other.
        let mut stack = [block(0.25, 0.25, Vec3::ZERO), block(0.25, 0.75, Vec3::ZERO)];
        let mut solver = Solver::default();
        for (i, j, y) in [(1, Some(0), 0.5), (0, None, 0.)] {
            solver.hits.push(Hit { key: 0, at: Vec3::Y * y, normal: Vec3::Y, depth: 0. });
            solver.patch(&stack, i, j);
            solver.points.last_mut().unwrap().impulse = Vec3::Y;
        }
        let mut supported = [false; 2];
        for step in 1..=52 {
            advance(&mut stack, &solver.points, &mut supported, step);
        }
        assert!(stack.iter().all(asleep));
        solver.points.pop();
        advance(&mut stack, &solver.points, &mut supported, 53);
        assert!(stack.iter().all(|b| !asleep(b)));
    }

    #[test]
    fn a_chip_falls_when_its_base_slides_out() {
        let p = limestone();
        let rock = p.shatter(3, 1).unwrap();
        let slab = block(0.25, 0.25, Vec3::ZERO);
        let chip = block(0.06, 0.56, Vec3::ZERO);
        let corners = chip.corners.clone();
        // The pile has been quiet for several seconds when the third block
        // strikes the slab at t = 5 s, inside the old fade interval.
        let mut hammer = block(0.2, 0.25, Vec3::new(20., 24.545, 0.));
        hammer.x.x = -100.4;
        hammer.path[0].0 = hammer.x;
        let base = slab.corners.clone();
        let ground = |x: f32, _: f32| if x < 0.35 { 0. } else { -0.5 };
        let paths = tumble(vec![slab, chip, hammer], Quat::IDENTITY, Vec3::ZERO, &ground, &rock, 3, &[]);
        assert!(paths[0].len() > 300 && paths[0].len() < 541);
        for (f, vertices) in paths.iter().zip([base, corners]) {
            let (x, q) = *f.last().unwrap();
            let low = vertices.iter().map(|v| (x + q * *v).y).fold(f32::MAX, f32::min);
            assert!(x.x > 0.35 && (low + 0.5).abs() < 0.001, "block at {x} ends with its bottom at {low} m");
        }
        // The chip was still on its base before impact.
        assert!(paths[0][270].0.x.abs() < 0.01 && paths[1][270].0.y > 0.5);
    }
}
