//! Hammer and saw. Every hit is stored in the scene and replayed from the start, so a broken scene can be saved, undone
//! and made again. In the same build and environment it breaks the same way.
use artifactgen::cover::Ground;
use artifactgen::rock::{Blow, Fall, Piece, RockAsset, RockParams, Struck};
use bevy::prelude::*;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Tool {
    Hammer,
    Saw,
    Shatter,
}
/// One hit, in world metres.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Hit {
    pub tool: Tool,
    /// Which part it lands on. 0 is the rock itself.
    pub part: usize,
    pub at: Vec3,
    /// The way the hammer moves, or the way the saw cut faces.
    pub dir: Vec3,
    /// How wide a piece the hammer takes, in metres.
    pub size: f32,
    /// For `Shatter`.
    pub count: usize,
    /// For `Shatter`: how hard the blow throws the pieces apart, in metres a second. 0 only cracks the rock, as in scenes saved before.
    pub speed: f32,
    pub seed: u32,
}
impl Default for Hit {
    fn default() -> Self {
        Hit { tool: Tool::Hammer, part: 0, at: Vec3::ZERO, dir: Vec3::NEG_Z, size: 0.25, count: 9, speed: 0.0, seed: 1 }
    }
}
/// A part of the broken rock, where it came to rest.
#[derive(Clone)]
pub struct Part {
    // Display quality may change between hits. Keep the original collision
    // shape independently. Only the unbroken starting rock has none.
    shape: Option<Arc<Piece>>,
    pub params: RockParams,
    /// Where its foot was on the whole rock.
    pub at: Vec3,
    pub pos: Vec3,
    pub rot: Quat,
    /// The hit that set it moving, and how it fell.
    pub born: usize,
    pub fall: Arc<Fall>,
}
impl Part {
    pub fn is_splinter(&self) -> bool {
        self.shape.as_ref().is_some_and(|s| s.is_splinter())
    }
    pub fn pose(&self, seconds: f32) -> Transform {
        let i = seconds * 60.0;
        let (a, b) = (i as usize, i as usize + 1);
        if b >= self.fall.len() {
            return Transform::from_translation(self.pos).with_rotation(self.rot);
        }
        let (a, b) = (self.fall[a], self.fall[b]);
        Transform::from_translation(a.0.lerp(b.0, i.fract())).with_rotation(a.1.slerp(b.1, i.fract()))
    }
}
/// The rock and hits these parts came from.
#[derive(Clone)]
pub struct Broken {
    pub rock: RockParams,
    pub base: Vec3,
    pub hits: Vec<Hit>,
    pub parts: Vec<Part>,
}
pub fn plain(p: &RockParams) -> RockParams {
    RockParams { mesh_resolution: 0, texture_size: 0, lods: 0, ..p.clone() }
}
/// A harder blow makes more of them.
fn splinters(speed: f32) -> usize {
    24 + (speed.clamp(0.0, 8.0) * 2.0) as usize
}
/// Goes on from an earlier state if it is a start of this one.
pub fn replay(rock: &RockParams, base: Vec3, hits: &[Hit], old: &[&Broken], ground: &Ground) -> Broken {
    let start = old.iter().filter(|b| plain(&b.rock) == plain(rock) && b.base == base && b.hits.len() <= hits.len() && b.hits[..] == hits[..b.hits.len()]).max_by_key(|b| b.hits.len());
    let mut b = start.map_or_else(|| Broken { rock: rock.clone(), base, hits: vec![], parts: vec![Part { shape: None, params: rock.clone(), at: Vec3::ZERO, pos: base, rot: Quat::IDENTITY, born: 0, fall: Arc::new(vec![]) }] }, |b| (*b).clone());
    for h in &hits[b.hits.len()..] {
        b.hits.push(h.clone());
        let n = b.hits.len();
        let Some(p) = b.parts.get(h.part).cloned().filter(|p| !p.is_splinter()) else { continue };
        // From the world into the frame of the whole rock.
        let shift = p.pos - p.rot * p.at;
        let (at, dir) = (p.rot.inverse() * (h.at - shift), p.rot.inverse() * h.dir);
        let made: Result<Struck, _> = match h.tool {
            Tool::Hammer => p.params.strike(at, dir, h.size, h.seed),
            Tool::Saw => p.params.halve(at, dir, false, h.seed),
            Tool::Shatter => p.params.shatter(h.count, h.seed),
        };
        let Ok(s) = made else { continue };
        // A rock that is only cracked, as in scenes saved before, has none.
        let s = if h.tool == Tool::Shatter && h.speed > 0.0 { s.splinter(splinters(h.speed), h.seed) } else { s };
        let blow = match h.tool {
            // Pieces spring back towards the hammer, away from the face.
            Tool::Hammer => Blow::Along((-h.dir * 0.8 + Vec3::Y * 0.5) * 1.3),
            Tool::Shatter => Blow::From { at: h.at, speed: h.speed },
            Tool::Saw => Blow::Along(Vec3::ZERO),
        };
        // Once blown apart, a heap stays one, whatever hits it next. A rock beside it that never moved still stands in the ground.
        let near = b.parts.iter().any(|q| q.shape.as_ref().is_some_and(|s| s.is_smashed()));
        let moved = p.rot != Quat::IDENTITY || shift.distance(base) > 1e-4;
        let s = if matches!(blow, Blow::From { speed, .. } if speed > 0.0) || near && moved { s.smashed() } else { s };
        let heap = near || s.rest.is_smashed();
        let others: Vec<_> = b.parts.iter().enumerate().filter(|(i, _)| *i != h.part)
            .map(|(_, q)| (q.shape.as_deref().unwrap(), q.pos, q.rot)).collect();
        let (rest, falls, paths) = s.fall_with(blow, p.rot, shift, |x, z| ground.height(x, z), h.seed, &others);
        for ((_, q), path) in b.parts.iter_mut().enumerate().filter(|(i, _)| *i != h.part).zip(paths) {
            if path.len() > 1 {
                (q.pos, q.rot) = *path.last().unwrap();
                q.born = n;
                q.fall = Arc::new(path);
                if heap { q.shape = q.shape.take().map(|s| Arc::new(s.as_ref().clone().smashed())) }
            }
        }
        let part = |q: &Piece, f: Fall| { let (pos, rot) = *f.last().unwrap(); Part { shape: Some(Arc::new(q.clone())), params: q.params.clone(), at: q.at, pos, rot, born: n, fall: Arc::new(f) } };
        let mark = |q: Piece| if heap { q.smashed() } else { q };
        let left = if rest.len() > 1 { mark(s.rest.clone().loose()) } else { s.rest.clone() };
        b.parts[h.part] = part(&left, rest);
        b.parts.extend(s.pieces.iter().zip(falls).map(|(q, f)| part(&mark(q.clone()), f)));
    }
    b
}
/// The first part that a ray meets: which one, where, and the way its skin faces. It passes parts without a shape.
pub fn aim(ray: Ray3d, parts: &[(Transform, Option<Arc<RockAsset>>)]) -> Option<(usize, Vec3, Vec3)> {
    let mut best: Option<(f32, usize, Vec3)> = None;
    for (i, (t, a)) in parts.iter().enumerate() {
        let Some(a) = a else { continue };
        // A middle level is close enough to aim with, and quick.
        let m = &a.lods[a.lods.len().min(2) - 1].mesh;
        let (o, d) = (t.rotation.inverse() * (ray.origin - t.translation), t.rotation.inverse() * *ray.direction);
        let (lo, hi) = m.bounds();
        let (x, y) = ((lo - o) / d, (hi - o) / d);
        if x.min(y).max_element() > x.max(y).min_element() {
            continue;
        }
        for v in m.idx.chunks_exact(3) {
            let [a, b, c] = [v[0], v[1], v[2]].map(|i| m.pos[i as usize]);
            let (e1, e2) = (b - a, c - a);
            let h = d.cross(e2);
            let det = e1.dot(h);
            if det < 1e-12 {
                continue;
            }
            let s = o - a;
            let u = s.dot(h);
            let q = s.cross(e1);
            let w = d.dot(q);
            if u < 0.0 || w < 0.0 || u + w > det {
                continue;
            }
            let far = e2.dot(q) / det;
            if far > 0.0 && best.is_none_or(|b| far < b.0) {
                best = Some((far, i, t.rotation * e1.cross(e2).normalize_or(Vec3::Y)));
            }
        }
    }
    best.map(|(far, i, n)| (i, ray.origin + *ray.direction * far, n))
}

#[test]
fn no_speed_makes_too_many_splinters() {
    assert_eq!([0.0, 3.0, 8.0, 30.0, 1e30, f32::INFINITY].map(splinters), [24, 30, 40, 40, 40, 40]);
}
#[test]
fn a_second_blow_wakes_the_stone_on_top() {
    use artifactgen::cover::{GroundParams, generate_ground};
    use artifactgen::rock::{Carve, How, Outline, presets};
    let rock = RockParams {
        texture_size: 256, mesh_resolution: 50, sim_resolution: 80, lods: 1,
        ..presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1
    }.carved(Carve { outline: Outline::Block, how: How::Cut, ..default() }, 1.);
    let ground = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 8, bumps: 0., ..default() });
    let hits = [
        Hit { tool: Tool::Saw, at: Vec3::Y * rock.extent().y * 0.55, dir: Vec3::Y, ..default() },
        Hit { tool: Tool::Shatter, part: 0, count: 9, ..default() },
    ];
    let first = replay(&rock, Vec3::ZERO, &hits[..1], &[], &ground);
    assert_eq!(first.parts.len(), 2);
    let top = &first.parts[1];
    let second = replay(&rock, Vec3::ZERO, &hits, &[&first], &ground);
    assert!(second.parts.len() > 2);
    let moved = &second.parts[1];
    assert_eq!(moved.born, 2);
    assert_eq!(moved.fall[0], (top.pos, top.rot));
    assert!(moved.fall.len() > 1);
}

/// The rock sits 5 cm in the soil. Its top is sawn off and blown apart, and then the rock below is hit, twice. It never moved, so it stays.
/// A block of the heap is no longer planted: a hit on it moves it.
#[test]
fn only_what_moved_loses_its_hold() {
    use artifactgen::cover::{GroundParams, generate_ground};
    use artifactgen::rock::{Carve, How, Outline, presets};
    let rock = RockParams {
        texture_size: 256, mesh_resolution: 50, sim_resolution: 80, lods: 1,
        ..presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1
    }.carved(Carve { outline: Outline::Block, how: How::Cut, ..default() }, 1.);
    let ground = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 8, bumps: 0., ..default() });
    let (e, base) = (rock.extent(), Vec3::new(0.3, ground.height(0.3, 0.2) - 0.05, 0.2));
    let hammer = |part, at, seed| Hit { tool: Tool::Hammer, part, at, dir: Vec3::NEG_Z, size: 0.2, seed, ..default() };
    let mut hits = vec![
        Hit { tool: Tool::Saw, at: base + Vec3::Y * e.y * 0.55, dir: Vec3::Y, ..default() },
        Hit { tool: Tool::Shatter, part: 1, at: base + Vec3::new(0., e.y * 0.8, e.z * 0.5), count: 7, speed: 3., ..default() },
        hammer(0, base + Vec3::new(0., e.y * 0.3, e.z * 0.5), 4),
        hammer(0, base + Vec3::new(0.1, e.y * 0.2, e.z * 0.5), 5),
    ];
    let mut b = replay(&rock, base, &hits[..2], &[], &ground);
    for n in 3..=4 {
        let next = replay(&rock, base, &hits[..n], &[&b], &ground);
        assert!(next.parts.len() > b.parts.len(), "hit {n} took nothing off");
        assert!(next.parts[0].born == n && next.parts[0].fall.len() == 1, "hit {n}: the rock in the soil moves in {} frames", next.parts[0].fall.len());
        b = next;
    }
    assert!(!b.parts[0].shape.as_ref().unwrap().is_smashed());
    assert!(b.parts[1..].iter().all(|p| p.shape.as_ref().unwrap().is_smashed()), "a stone of the heap is not marked");
    let p = &b.parts[1];
    hits.push(Hit { tool: Tool::Saw, part: 1, at: p.pos + Vec3::Y * 0.05, dir: Vec3::X, ..default() });
    let after = replay(&rock, base, &hits, &[&b], &ground);
    assert!(after.parts[1].fall.len() > 1, "a block of the heap counts as planted");
}

#[test]
fn a_rock_blown_apart_can_be_undone_and_played_again() {
    use artifactgen::cover::{GroundParams, generate_ground};
    use artifactgen::rock::{Carve, How, Outline, presets};
    let rock = RockParams {
        texture_size: 256, mesh_resolution: 50, sim_resolution: 80, lods: 1,
        ..presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1
    }.carved(Carve { outline: Outline::Block, how: How::Cut, ..default() }, 1.);
    let ground = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 8, bumps: 0., ..default() });
    let ends = |b: &Broken| b.parts.iter().map(|p| (p.pos, p.rot, p.born, p.fall.clone())).collect::<Vec<_>>();
    let e = rock.extent();
    // First a block off the top. It leans on the rock or lies beside it.
    let saw = Hit { tool: Tool::Saw, at: Vec3::Y * e.y * 0.7, dir: Vec3::Y, ..default() };
    let blow = Hit { tool: Tool::Shatter, part: 0, at: Vec3::new(0., e.y * 0.6, e.z * 0.5), count: 7, speed: 3., ..default() };
    let hits = [saw, blow.clone()];
    let first = replay(&rock, Vec3::ZERO, &hits[..1], &[], &ground);
    let second = replay(&rock, Vec3::ZERO, &hits, &[&first], &ground);
    assert_eq!(ends(&second), ends(&replay(&rock, Vec3::ZERO, &hits, &[], &ground)), "from the start it falls another way");
    assert_eq!(ends(&first), ends(&replay(&rock, Vec3::ZERO, &hits[..1], &[&second], &ground)), "undo gives another state");
    assert!(second.parts[1].pos.distance(first.parts[1].pos) > 0.05, "the block on the rock did not feel the blow");
    // A scene saved before there was a speed only cracks.
    let old: Hit = serde_json::from_str(r#"{"tool": "Shatter", "part": 0, "at": [0.0, 0.4, 0.3], "count": 7}"#).unwrap();
    assert_eq!(old.speed, 0.);
    let wide = |b: &Broken| b.parts.iter().map(|p| p.pos.xz().length()).sum::<f32>() / b.parts.len() as f32;
    let cracked = replay(&rock, Vec3::ZERO, &[old], &[], &ground);
    let blown = replay(&rock, Vec3::ZERO, &[blow], &[], &ground);
    assert!(wide(&blown) > 1.5 * wide(&cracked), "pieces lie {} m out, only cracked {}", wide(&blown), wide(&cracked));
}
