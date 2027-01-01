// Both sides of a fracture can support weight in several places. Keep those
// places together through each solve, including contacts with the ground.
use super::{Body, Fall, Quat, Struck, Vec3, WAYS, way};

pub(super) const DT: f32 = 1.0 / 240.0;
// Start solving half a millimetre early. A positive gap still permits closing.
pub(super) const SKIN: f32 = 0.0005;

impl Body {
    pub(super) fn near(&self, other: &Body) -> bool {
        self.x.distance(other.x) <= self.reach + other.reach + SKIN
    }
    /// All of the other one lies clear outside one face of this one's wrap, or beyond it as seen from middle to middle.
    fn clear_of(&self, other: &Body, dirs: &[Vec3; WAYS]) -> bool {
        let line = (other.x - self.x).normalize_or_zero();
        let end = |b: &Body, d: Vec3| b.corners.iter().map(|c| d.dot(b.x + b.q * *c)).fold(f32::MIN, f32::max);
        if end(self, line) + 4. * SKIN < -end(other, -line) {
            return true;
        }
        (0..WAYS).any(|k| {
            let d = self.q * dirs[k];
            let face = d.dot(self.x) + self.wrap[k] + 4. * SKIN;
            other.corners.iter().all(|c| d.dot(other.x + other.q * *c) > face)
        })
    }
    /// Its thinnest side.
    fn thin(&self, dirs: &[Vec3; WAYS]) -> f32 {
        dirs.iter()
            .map(|d| {
                let (lo, hi) = self.corners.iter().map(|c| c.dot(*d)).fold((f32::MAX, f32::MIN), |(a, b), x| (a.min(x), b.max(x)));
                hi - lo
            })
            .fold(f32::MAX, f32::min)
    }
}

// Steps in a 60th of a second. Four do for a fall. A chip of a hard blow
// could pass a thin slab between two of them, so it gets as many as keep
// the way of a step to about a quarter of the thinnest stone. No promise:
// thickness is measured in 42 directions only, and 32 steps are the most.
fn steps(b: &[Body], thinnest: f32) -> usize {
    let mut fast = [0f32; 2];
    for body in b.iter().filter(|b| !b.sleeping) {
        let v = body.v.length() + body.w.length() * body.reach;
        if v > fast[0] {
            fast = [v, fast[0]];
        } else {
            fast[1] = fast[1].max(v);
        }
    }
    let need = (fast[0] + fast[1]) / 60. / (0.25 * thinnest).max(1e-4);
    if need <= 4. { 4 } else if need <= 8. { 8 } else if need <= 16. { 16 } else { 32 }
}

// What is left of an old fit when two pieces now overlap by `deep`. It never
// grows again.
fn tighter(room: f32, deep: f32) -> f32 {
    room.min(deep + 0.001)
}

// Two pieces of a rock overlap by as much as their wraps bridge. That ends
// for good once a gap shows between them: then they meet as strangers. Not
// feeling each other is no proof, a resting pair can lose touch for a step.
fn part_ways(b: &[Body], i: usize, j: usize, dirs: &[Vec3; WAYS], slack: &mut [Vec<(usize, f32)>], previous: &mut Vec<Point>) {
    let fits = slack[i].iter().any(|t| t.0 == j) || slack[j].iter().any(|t| t.0 == i);
    if fits && (!b[i].near(&b[j]) || b[i].clear_of(&b[j], dirs) || b[j].clear_of(&b[i], dirs)) {
        slack[i].retain(|t| t.0 != j);
        slack[j].retain(|t| t.0 != i);
        previous.retain(|p| p.i != i || p.j != Some(j));
    }
}

// A blow can reach a second pile later in the fall. Flood through
// overlapping bounds before applying gravity, even up a stack whose
// pieces arrived in reverse order. Keep indices stable for warm starts.
fn wake(b: &mut [Body], frame: usize) {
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
                    b[j].path.resize(frame, pose);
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
pub(super) struct Hit {
    pub key: usize,
    pub at: Vec3,
    pub normal: Vec3,
    pub depth: f32,
}

// n points towards i. None for j means fixed ground or the unbroken stone.
// a and b are lever arms to the same world point, so each pair conserves momentum.
pub(super) struct Point {
    pub hit: Hit,
    pub i: usize,
    pub j: Option<usize>,
    a: Vec3,
    b: Vec3,
    target: f32,
    normal_mass: f32,
    tangent_mass: f32,
    pub impulse: Vec3,
}

impl Point {
    fn speed(&self, bodies: &[Body]) -> Vec3 {
        let mut v = bodies[self.i].speed(self.a);
        if let Some(j) = self.j {
            v -= bodies[j].speed(self.b);
        }
        v
    }
    pub(super) fn push(&self, bodies: &mut [Body], p: Vec3) {
        bodies[self.i].knock(self.a, p);
        if let Some(j) = self.j {
            bodies[j].knock(self.b, -p);
        }
    }
    pub(super) fn solve(&mut self, bodies: &mut [Body]) {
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
pub(super) struct Solver {
    // The pieces were driven apart by a burst.
    pub hard: bool,
    pub hits: Vec<Hit>,
    pub points: Vec<Point>,
    pub previous: Vec<Point>,
}

impl Solver {
    // Begin with the deepest corner, then cover the footprint as widely as possible.
    pub(super) fn patch(&mut self, bodies: &[Body], i: usize, j: Option<usize>) {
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
            // This speed stays with the bodies, so freeing an overlap can add a
            // little energy. After a burst many blocks overlap at once, so there
            // it goes slower. A test bounds the sum over whole heaps.
            p.target = ((hit.depth - GIVE) * (0.18 / DT)).clamp(-0.15, if self.hard { 0.15 } else { 0.35 });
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

pub(super) struct Surface<'a> {
    rot: Quat,
    shift: Vec3,
    cuts: &'a [super::Cell],
}

impl Surface<'_> {
    pub(super) fn depth(&self, rock: &Struck, at: Vec3) -> Option<(Vec3, f32)> {
        let l = (self.rot.inverse() * (at - self.shift)) / rock.k + rock.foot;
        (l.abs().max_element() < 1.2).then(|| (l, -rock.field.coarse_with(l, self.cuts) * rock.k.min_element()))
    }
}

/// Every contact may be this deep, in metres. A resting one is.
const GIVE: f32 = 0.0002;

// Resting stones already have a fit to the ground and to each cut
// surface. Keep that fit instead of opening the crack a second time.
#[derive(Default)]
pub(super) struct Fit {
    pub(super) soil: f32,
    stone: Vec<f32>,
}

pub(super) fn initial_fit(body: &Body, ground: &impl Fn(f32, f32) -> f32, rock: &Struck, faces: &[Surface], give: f32) -> Fit {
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
    fit.soil = (fit.soil - give).max(0.);
    fit.stone.iter_mut().for_each(|room| *room = (*room - give).max(0.));
    fit
}

pub(super) fn fixed_contacts(
    body: &Body,
    ground: &impl Fn(f32, f32) -> f32,
    rock: &Struck,
    faces: &[Surface],
    fit: &Fit,
    // In 240ths of a second.
    time: f32,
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
                if i == 0 { 0.012 * rock.rock.size * (1.0 - time / 120.0).max(0.0) } else { 0. }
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
pub(super) fn spread_support(points: &[Point], supported: &mut [bool]) {
    // Rebuild the support graph from this step's upward loads. A contact
    // that has opened, or a neighbour falling with us, cannot carry us.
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

// A heap that is woken carried its load before. Without it, it would sag in
// the first steps and could topple. Find those loads again from the pose:
// hold the resting ones where they are until their contacts bear them.
fn carry(b: &mut [Body], points: &mut [Point], still: &[bool], passes: usize, dt: f32) {
    let kept: Vec<(Vec3, Vec3)> = b.iter().map(|b| (b.v, b.w)).collect();
    let among = |p: &Point| still[p.i] && p.j.is_none_or(|j| still[j]);
    for _ in 0..100 {
        for (body, _) in b.iter_mut().zip(still).filter(|(_, s)| **s) {
            (body.v, body.w) = (Vec3::NEG_Y * 9.81 * dt, Vec3::ZERO);
        }
        let was: Vec<Vec3> = points.iter().map(|p| p.impulse).collect();
        for p in points.iter().filter(|p| among(p)) {
            p.push(b, p.impulse);
        }
        for _ in 0..passes {
            for p in points.iter_mut().filter(|p| among(p)) {
                p.solve(b);
            }
        }
        let (mut new, mut all) = (0., 0.);
        for (p, was) in points.iter().zip(&was) {
            new += p.impulse.distance(*was);
            all += p.impulse.length();
        }
        if new <= 1e-3 * all {
            break;
        }
    }
    for (body, (v, w)) in b.iter_mut().zip(kept) {
        (body.v, body.w) = (v, w);
    }
}

fn advance(b: &mut [Body], points: &[Point], supported: &mut [bool], dt: f32, shown: bool) {
    supported.fill(false);
    spread_support(points, supported);
    for (i, body) in b.iter_mut().enumerate() {
        if body.sleeping {
            continue;
        }
        body.w = body.w.clamp_length_max(25.);
        body.x += body.v * dt;
        body.q = (Quat::from_scaled_axis(body.w * dt) * body.q).normalize();
        // A supported stone can rock back and forth by a fraction of a
        // millimetre. Reject blows here and check actual travel below.
        let speed = body.v.length().max(body.w.length() * body.reach);
        body.calm = if supported[i] && speed < 0.07 { body.calm + dt / DT } else { 0. };
        if shown {
            body.path.push((body.x - body.q * body.middle, body.q));
        }
    }
}

pub(super) fn asleep(body: &Body) -> bool {
    if body.calm <= 50. {
        return false;
    }
    // Check every displayed pose over 0.2 s, including rotation. A swing
    // that returns to its starting point must still fit inside 0.9 mm.
    body.path.iter().rev().skip(1).take(12).all(|&(x, q)| {
        body.corners.iter().all(|v| (body.x + body.q * *v).distance_squared(x + q * (*v + body.middle)) < 0.0009f32.powi(2))
    })
}

#[cfg(test)]
thread_local! {
    /// All the energy that contacts added since a test set this to zero, step by
    /// step, in joules for each kilo of the heap. What they took is not in it.
    pub(super) static GAINED: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
    /// Lets a quiet heap run on, all nine seconds.
    pub(super) static AWAKE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How much the bodies of the last fall moved when it began.
    pub(super) static BEGAN: std::cell::Cell<f32> = const { std::cell::Cell::new(0.) };
}
/// How much the whole heap moves and turns, in joules for each kilo.
#[cfg(test)]
pub(super) fn motion(b: &[Body]) -> f32 {
    let one = |b: &Body| {
        let w = b.q.inverse() * b.w;
        b.mass * 0.5 * (b.v.length_squared() + (w * w / b.inv).element_sum())
    };
    b.iter().map(one).sum::<f32>() / b.iter().map(|b| b.mass).sum::<f32>().max(1e-9)
}

pub(super) fn tumble(
    b: Vec<Body>,
    rot0: Quat,
    shift: Vec3,
    ground: &(impl Fn(f32, f32) -> f32 + Sync),
    rock: &Struck,
    fresh: usize,
    anchors: &[Anchor],
    hard: bool,
) -> Vec<Fall> {
    // Slot zero is the current fracture. Only its own fresh chips may
    // use temporary clearance there. Later slots are standing neighbours.
    let mut faces = vec![Surface { rot: rot0, shift, cuts: &rock.field.chops }];
    faces.extend(anchors.iter().map(|a| Surface { rot: a.rot, shift: a.shift, cuts: &a.cuts }));
    // Those of an earlier blow go apart from the blocks after any tool, or a
    // hammer would leave them in the soil when it takes the block off them.
    if !b[if hard { 0 } else { fresh }..].iter().any(|b| b.splinter) {
        return roll(b, ground, rock, fresh, &faces, hard);
    }
    let small: Vec<bool> = b.iter().map(|b| b.splinter).collect();
    let young = |of: bool| small[..fresh].iter().filter(|s| **s == of).count();
    let (crumbs, blocks): (Vec<Body>, Vec<Body>) = b.into_iter().partition(|b| b.splinter);
    let mut paths = roll(blocks.clone(), ground, rock, young(false), &faces, hard);
    let own = super::crumbs::follow(blocks, &mut paths, crumbs, ground, rock, young(true), &faces);
    let (mut own, mut paths) = (own.into_iter(), paths.into_iter());
    small.iter().filter_map(|s| if *s { own.next() } else { paths.next() }).collect()
}

fn roll(
    mut b: Vec<Body>,
    ground: &(impl Fn(f32, f32) -> f32 + Sync),
    rock: &Struck,
    fresh: usize,
    faces: &[Surface],
    hard: bool,
) -> Vec<Fall> {
    // A heap that is hit again rests on its contacts, each as deep as it may be.
    // With that depth forgiven on top, every stone would sink once more at every
    // hit, and one that is only just held would go over.
    let give = if hard { GIVE } else { 0. };
    let fits: Vec<_> = b.iter().enumerate().map(|(i, body)| {
        if i < fresh { Fit::default() } else { initial_fit(body, ground, rock, faces, give) }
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
                // Two of one cut still fit into each other as they did in the rock.
                let depth = if i < fresh && j < fresh { depth } else { depth - give };
                if depth > 0. {
                    slack[i].push((j, depth));
                }
            }
        }
    }
    #[cfg(test)]
    BEGAN.with(|g| g.set(motion(&b)));
    let mut solver = Solver { hard, ..Default::default() };
    let mut supported = vec![false; n];
    // Splinters may be thinner. Nobody sees one pass another.
    let thinnest = if hard { b.iter().filter(|b| !b.splinter).map(|b| b.thin(&dirs)).fold(f32::MAX, f32::min) } else { 0. };
    // Twice as many after a burst, where a whole rock lands at once.
    let passes = if hard { 16 } else { 8 };
    let mut before = DT;
    'fall: for frame in 1..=60 * 9 {
        let parts = if hard { steps(&b, thinnest) } else { 4 };
        let dt = 1. / (60 * parts) as f32;
        // A shorter step carries less of the load.
        if dt != before {
            for p in &mut solver.previous {
                p.impulse *= dt / before;
            }
            before = dt;
        }
        for part in 1..=parts {
            let time = ((frame - 1) * 4) as f32 + (part * 4) as f32 / parts as f32;
            wake(&mut b, frame);
            // Only one that lay still has no speed at all.
            let still: Vec<bool> = b.iter().map(|b| hard && !b.sleeping && b.v == Vec3::ZERO && b.w == Vec3::ZERO).collect();
            for i in 0..n {
                let body = &mut b[i];
                if body.sleeping {
                    continue;
                }
                body.v.y -= 9.81 * dt;
                fixed_contacts(body, ground, rock, faces, &fits[i], time, &mut solver.hits);
                if !solver.hits.is_empty() {
                    body.w *= 1.0 - 2.5 * dt;
                    body.v *= 1.0 - 0.6 * dt;
                }
                solver.patch(&b, i, None);
            }
            for i in 0..n {
                if b[i].sleeping {
                    continue;
                }
                for j in i + 1..n {
                    if b[j].sleeping {
                        continue;
                    }
                    if hard {
                        part_ways(&b, i, j, &dirs, &mut slack, &mut solver.previous);
                    }
                    if !b[i].near(&b[j]) {
                        continue;
                    }
                    // Collect the overlap from both sets of extreme corners.
                    // The low bit of the key names the side of the fracture.
                    for (a, c, sign) in [(i, j, 1.), (j, i, -1.)] {
                        let fit = slack[a].iter().position(|t| t.0 == c);
                        let room = fit.map_or(0., |k| slack[a][k].1);
                        let mut deep = 0f32;
                        for (key, v) in b[a].corners.iter().enumerate() {
                            let at = b[a].x + b[a].q * *v;
                            if let Some((d, normal)) = b[c].inside(at, SKIN, &dirs) {
                                deep = deep.max(d);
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
                        // A thrown pair that slides out of its old fit may not go
                        // back in. A millimetre of play keeps a resting one quiet.
                        if let Some(k) = fit
                            && hard
                        {
                            slack[a][k].1 = tighter(room, deep);
                        }
                    }
                    solver.patch(&b, i, Some(j));
                }
            }
            if still.contains(&true) {
                carry(&mut b, &mut solver.points, &still, passes, dt);
            }
            // Apply last step's loads once. Each pass sees the latest
            // velocities from every other point, including neighbouring pairs.
            #[cfg(test)]
            let moved = motion(&b);
            for p in &solver.points {
                p.push(&mut b, p.impulse);
            }
            for _ in 0..passes {
                for p in &mut solver.points {
                    p.solve(&mut b);
                }
            }
            #[cfg(test)]
            GAINED.with(|g| g.set(g.get() + (motion(&b) - moved).max(0.)));
            advance(&mut b, &solver.points, &mut supported, dt, part == parts);
            // Sleep the whole pile together. A later impact can still disturb
            // any individual piece until every one has support and is quiet.
            let quiet = part == parts && b.iter().all(|body| body.sleeping || asleep(body));
            #[cfg(test)]
            let quiet = quiet && !AWAKE.with(|a| a.get());
            if quiet {
                break 'fall;
            }
            std::mem::swap(&mut solver.points, &mut solver.previous);
            solver.points.clear();
        }
    }
    b.into_iter().map(|b| b.path).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rock::{RockParams, presets};

    /// Two pieces that fitted 20 mm into each other slide apart to 3 mm and back to 10: now they push, by 6 mm.
    #[test]
    fn an_old_fit_shrinks_and_does_not_come_back() {
        let room = [0.003, 0.010].into_iter().fold(0.020, tighter);
        assert!((room - 0.004).abs() < 1e-6 && (0.010 - room - 0.006).abs() < 1e-6, "{room} m of room");
        assert_eq!(tighter(0.020, 0.020), 0.020);
    }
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
            smashed: false,
            splinter: false,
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
    fn an_old_fit_ends_only_when_two_pieces_part() {
        let dirs: [Vec3; WAYS] = std::array::from_fn(way);
        // 2 cm deep in each other, as over a hollow.
        let mut pair = vec![block(0.1, 0.1, Vec3::ZERO), block(0.1, 0.28, Vec3::ZERO)];
        let mut solver = Solver::default();
        solver.hits.push(Hit { key: 0, at: Vec3::Y * 0.19, normal: Vec3::NEG_Y, depth: 0. });
        solver.patch(&pair, 0, Some(1));
        let mut slack = vec![vec![(1, 0.02)], vec![(0, 0.02)]];
        for (up, stays) in [(0.28, true), (0.299, true), (0.36, false), (0.28, false)] {
            pair[1].x.y = up;
            part_ways(&pair, 0, 1, &dirs, &mut slack, &mut solver.points);
            assert_eq!(slack.iter().all(|s| s.len() == 1), stays, "{up} m");
            assert_eq!(slack.iter().all(Vec::is_empty), !stays, "{up} m");
            assert_eq!(solver.points.len(), usize::from(stays), "{up} m");
        }
    }

    #[test]
    fn a_fast_chip_does_not_pass_a_thin_slab() {
        let rock = limestone().shatter(3, 1).unwrap();
        let tilt = Quat::from_rotation_z(0.5);
        for speed in [3., 8.] { for part in 0..6 {
            // 30 x 30 cm and 2 cm thick, in free fall like the chip.
            let mut plate = cube(0.15, 0.);
            for v in &mut plate.corners {
                v.y = v.y.signum() * 0.01;
            }
            plate.heft = 0.15 * 0.15 * 0.01;
            let slab = Body::new(&plate, Vec3::ZERO, Vec3::ZERO, tilt, Vec3::Y * 9., false);
            let mut chip = Body::new(&cube(0.01, 0.), tilt * Vec3::NEG_Y * speed, Vec3::ZERO, Quat::from_rotation_x(0.7), Vec3::ZERO, false);
            // Anywhere within a step.
            chip.x = slab.x + tilt * Vec3::Y * (0.08 + speed / 240. * part as f32 / 6.);
            chip.path[0].0 = chip.x;
            let paths = tumble(vec![slab, chip], Quat::IDENTITY, Vec3::ZERO, &|_, _| 0., &rock, 2, &[], true);
            // The first quarter of a second, long before the ground.
            let over: Vec<Vec3> = paths[0].iter().zip(&paths[1]).take(16).map(|(s, c)| s.1.inverse() * (c.0 - s.0)).collect();
            assert!(over.iter().all(|c| c.x.abs().max(c.z.abs()) > 0.15 || c.y > 0.), "{speed} m/s, {part}: {over:?}");
        } }
    }

    #[test]
    fn a_block_that_was_thrown_is_no_longer_planted() {
        let mut rock = limestone().shatter(3, 1).unwrap();
        rock.rest = cube(0.05, 0.05);
        rock.rest.at.x = -2.;
        let mut thrown = cube(0.1, 0.1);
        thrown.out = true;
        rock.pieces = vec![thrown];
        // What was left of the rock, flat on the soil, right in the way.
        let mut left = cube(0.1, 0.);
        left.remnant = true;
        for (piece, moves) in [(left.clone(), false), (left.loose(), true)] {
            let old = [(&piece, Vec3::new(0.25, 0.1, 0.), Quat::IDENTITY)];
            let (_, _, paths) = rock.fall_with(Vec3::X * 8., Quat::IDENTITY, Vec3::ZERO, |_, _| 0., 1, &old);
            let far = paths[0].last().unwrap().0.distance(old[0].1);
            assert_eq!(far > 0.01, moves, "moved {far} m");
        }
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
        wake(&mut pile, 4);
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
            advance(&mut stack, &solver.points, &mut supported, DT, step % 4 == 0);
        }
        assert!(stack.iter().all(asleep));
        solver.points.pop();
        advance(&mut stack, &solver.points, &mut supported, DT, false);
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
        let paths = tumble(vec![slab, chip, hammer], Quat::IDENTITY, Vec3::ZERO, &ground, &rock, 3, &[], false);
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
