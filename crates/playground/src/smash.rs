//! Hammer and saw. Every hit is stored in the scene and replayed from the start, so a broken scene can be saved, undone
//! and made again anywhere, and always breaks the same way.
use artifactgen::cover::Ground;
use artifactgen::rock::{Fall, Piece, RockAsset, RockParams, Struck};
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
    pub seed: u32,
}
impl Default for Hit {
    fn default() -> Self {
        Hit { tool: Tool::Hammer, part: 0, at: Vec3::ZERO, dir: Vec3::NEG_Z, size: 0.25, count: 9, seed: 1 }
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
/// Goes on from an earlier state if it is a start of this one.
pub fn replay(rock: &RockParams, base: Vec3, hits: &[Hit], old: &[&Broken], ground: &Ground) -> Broken {
    let start = old.iter().filter(|b| plain(&b.rock) == plain(rock) && b.base == base && b.hits.len() <= hits.len() && b.hits[..] == hits[..b.hits.len()]).max_by_key(|b| b.hits.len());
    let mut b = start.map_or_else(|| Broken { rock: rock.clone(), base, hits: vec![], parts: vec![Part { shape: None, params: rock.clone(), at: Vec3::ZERO, pos: base, rot: Quat::IDENTITY, born: 0, fall: Arc::new(vec![]) }] }, |b| (*b).clone());
    for h in &hits[b.hits.len()..] {
        b.hits.push(h.clone());
        let n = b.hits.len();
        let Some(p) = b.parts.get(h.part).cloned() else { continue };
        // From the world into the frame of the whole rock.
        let shift = p.pos - p.rot * p.at;
        let (at, dir) = (p.rot.inverse() * (h.at - shift), p.rot.inverse() * h.dir);
        let made: Result<Struck, _> = match h.tool {
            Tool::Hammer => p.params.strike(at, dir, h.size, h.seed),
            Tool::Saw => p.params.halve(at, dir, false, h.seed),
            Tool::Shatter => p.params.shatter(h.count, h.seed),
        };
        let Ok(s) = made else { continue };
        let push = match h.tool {
            // Pieces spring back towards the hammer, away from the face.
            Tool::Hammer => (-h.dir * 0.8 + Vec3::Y * 0.5) * 1.3,
            _ => Vec3::ZERO,
        };
        let others: Vec<_> = b.parts.iter().enumerate().filter(|(i, _)| *i != h.part)
            .map(|(_, q)| (q.shape.as_deref().unwrap(), q.pos, q.rot)).collect();
        let (rest, falls, paths) = s.fall_with(push, p.rot, shift, |x, z| ground.height(x, z), h.seed, &others);
        for ((_, q), path) in b.parts.iter_mut().enumerate().filter(|(i, _)| *i != h.part).zip(paths) {
            if path.len() > 1 {
                (q.pos, q.rot) = *path.last().unwrap();
                q.born = n;
                q.fall = Arc::new(path);
            }
        }
        let part = |q: &Piece, f: Fall| { let (pos, rot) = *f.last().unwrap(); Part { shape: Some(Arc::new(q.clone())), params: q.params.clone(), at: q.at, pos, rot, born: n, fall: Arc::new(f) } };
        b.parts[h.part] = part(&s.rest, rest);
        b.parts.extend(s.pieces.iter().zip(falls).map(|(q, f)| part(q, f)));
    }
    b
}
/// The first part that a ray meets: which one, where, and the way its skin faces.
pub fn aim(ray: Ray3d, parts: &[(Transform, Arc<RockAsset>)]) -> Option<(usize, Vec3, Vec3)> {
    let mut best: Option<(f32, usize, Vec3)> = None;
    for (i, (t, a)) in parts.iter().enumerate() {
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
