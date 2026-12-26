//! Nothing in a ruin hangs in the air. This measures the stones that are left in its own way, and shares no rule with the collapse.
use super::*;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};

struct Seen {
    core: bool,
    cells: usize,
    lo: Vec3,
    hi: Vec3,
    /// Every place where its underside looks down, and the stone that lies there.
    bed: Vec<(Vec3, Option<u32>)>,
    sides: usize,
    near: HashMap<u32, usize>,
}
struct Sat {
    /// Share of the underside that lies on something, and the share of its length and depth that reaches out past that.
    seat: f32,
    reach: f32,
    /// The same in metres.
    far: f32,
    deep: f32,
    /// Share of its sides that touch a stone with a seat.
    held: f32,
}
/// The name of the ground. It always carries.
const GROUND: u32 = u32::MAX;
/// Every stone still standing, measured. Stones without a seat carry nothing.
fn measure(p: &WallParams) -> (Vec<(Vec3, bool, Sat)>, usize) {
    let (w, s) = (Wall::new(p), Space::solid(p.seed, grain(p) * 2.0));
    let face = |s: &Space, v: Vec3| w.face(s, v);
    let ruin = Ruin::fall(&w.laid(&face), &s, p.broken, p.seed);
    let (c, n) = (ruin.cell, ruin.n.map(|n| n as i32));
    let name = |x: i32, y: i32, z: i32| if x < 0 || y < 0 || z < 0 || x >= n[0] || y >= n[1] || z >= n[2] { None } else { ruin.parts[((z * n[1] + y) * n[0] + x) as usize] };
    let mut stones: HashMap<u32, Seen> = HashMap::new();
    for (x, y, z) in (0..n[2]).flat_map(|z| (0..n[1]).flat_map(move |y| (0..n[0]).map(move |x| (x, y, z)))) {
        let Some((a, core)) = name(x, y, z) else { continue };
        let v = Vec3::new(x as f32 + 0.5, y as f32 + 0.5, (z as f32 + 0.5) - n[2] as f32 * 0.5) * c;
        let t = stones.entry(a).or_insert(Seen { core, cells: 0, lo: Vec3::MAX, hi: Vec3::MIN, bed: vec![], sides: 0, near: HashMap::new() });
        (t.cells, t.lo, t.hi) = (t.cells + 1, t.lo.min(v), t.hi.max(v));
        for (i, d) in [(0, -1, 0), (0, 1, 0), (-1, 0, 0), (1, 0, 0), (0, 0, -1), (0, 0, 1)].into_iter().enumerate() {
            let b = name(x + d.0, y + d.1, z + d.2).map(|b| b.0);
            if b == Some(a) { continue }
            t.sides += 1;
            if let Some(b) = b { *t.near.entry(b).or_default() += 1 }
            if i == 0 { t.bed.push((v, if y == 0 { Some(GROUND) } else { b })) }
        }
    }
    let sat = |t: &Seen, firm: &HashSet<u32>| {
        let bed: Vec<Vec3> = t.bed.iter().map(|b| b.0).collect();
        let on: Vec<Vec3> = t.bed.iter().filter(|b| b.1.is_some_and(|b| b == GROUND || firm.contains(&b))).map(|b| b.0).collect();
        // Where the underside and the seat end, but for the last 3% on each side: a sliver at a joint is no seat.
        let end = |v: &[Vec3], ax: usize, share: f32| { let mut v: Vec<f32> = v.iter().map(|v| v[ax]).collect(); v.sort_by(f32::total_cmp); v[((v.len() - 1) as f32 * share).round() as usize] };
        let ends = |v: &[Vec3], share: f32| Vec3::new(end(v, 0, share), 0.0, end(v, 2, share));
        // Closer than a cell the grid can't tell.
        let out = if on.is_empty() { Vec3::ONE } else { ((ends(&on, 0.03) - ends(&bed, 0.03)).max(ends(&bed, 0.97) - ends(&on, 0.97)) - c).max(Vec3::ZERO) / (t.hi - t.lo + c) };
        Sat { seat: on.len() as f32 / t.bed.len().max(1) as f32, reach: out.x, far: out.x * (t.hi.x - t.lo.x + c), deep: out.z, held: t.near.iter().filter(|q| firm.contains(q.0)).map(|q| *q.1).sum::<usize>() as f32 / t.sides as f32 }
    };
    // Slivers of a few cells can't be measured.
    let whole = |t: &Seen| t.cells >= 40;
    let mut firm: HashSet<u32> = stones.keys().copied().collect();
    loop {
        let bad: Vec<u32> = firm.iter().filter(|i| { let t = &stones[*i]; whole(t) && !seated(&sat(t, &firm), t.core) }).copied().collect();
        if bad.is_empty() { break }
        bad.iter().for_each(|b| { firm.remove(b); });
    }
    let list = stones.values().filter(|t| whole(t)).map(|t| ((t.lo + t.hi) * 0.5, t.core, sat(t, &firm))).collect();
    (list, ruin.loose.len())
}
/// Half a brick may stand out like a tooth, a big block only by a third. Packed rubble has no flat bed, so a stone of the core gets a little more room.
fn seated(s: &Sat, core: bool) -> bool {
    s.seat > 0.42 && if core { s.reach < 0.5 && s.deep < 0.52 } else { (s.reach < 0.34 || s.reach < 0.55 && s.far < 0.13) && s.deep < 0.45 }
}
/// Every stone of the faces lies on enough and reaches out only a little. One in the core may also stick in the mortar, if most of it is
/// held by stones that lie well. Then it carries nothing.
#[test]
fn no_stone_hangs() {
    let runs: Vec<(Style, u32)> = Style::ALL.into_iter().flat_map(|s| (1..=12).map(move |k| (s, k))).collect();
    let bad: Vec<String> = runs.into_par_iter().filter_map(|(style, seed)| {
        let p = WallParams { size: Vec3::new(4.0, 2.6, 0.6), masonry: Masonry::of(style, crate::rock::RockKind::Sandstone), broken: 0.6, seed, ..Default::default() };
        let (all, fell) = measure(&p);
        assert!(all.len() > 60 && fell > 40, "{style:?} {seed}: {} stand and {fell} fell, so this proves nothing", all.len());
        let hang: Vec<_> = all.iter().filter(|(_, core, s)| !seated(s, *core) && !(*core && s.held > 0.42)).collect();
        let faces = hang.iter().filter(|h| !h.1).count();
        let worst = all.iter().filter(|h| !h.1).map(|h| h.2.reach).fold(0.0, f32::max);
        println!("{style:?} {seed}: {} stand, {fell} fell, {faces} of the faces hang and {} of the core, farthest reach {:.0}%", all.len(), hang.len() - faces, worst * 100.0);
        hang.first().map(|h| format!("{style:?} {seed}: {} hang, one at {:.2} with seat {:.2}, reach {:.2} and {:.2}, held {:.2}", hang.len(), h.0, h.2.seat, h.2.reach, h.2.deep, h.2.held))
    }).collect();
    assert!(bad.is_empty(), "{} of 60 walls:\n{}", bad.len(), bad.join("\n"));
}

/// Metres along the wall from the break at a third of its height to the break near its top. In the middle of the front.
fn slope(p: &WallParams, z: f32) -> f32 {
    let (w, s) = (Wall::new(p), Space::solid(p.seed, grain(p) * 2.0));
    let face = |s: &Space, v: Vec3| w.face(s, v);
    let r = Ruin::fall(&w.laid(&face), &s, p.broken, p.seed);
    let end = |y: f32| (0..(p.size.x * 50.0) as usize).rev().map(|x| x as f32 * 0.02 + 0.01).find(|x| r.stands(Vec3::new(*x, y * p.size.y, z))).unwrap_or(0.0);
    end(0.35) - end(0.85)
}
/// The break stays steep, whatever the wall is made of.
#[test]
fn breaks_are_steep() {
    for style in Style::ALL {
        let runs: Vec<f32> = (1..=12u32).into_par_iter().map(|seed| slope(&WallParams { size: Vec3::new(4.0, 2.6, 0.6), masonry: Masonry::of(style, crate::rock::RockKind::Sandstone), broken: 0.6, seed, ..Default::default() }, 0.27)).collect();
        let mean = runs.iter().sum::<f32>() / 12.0;
        println!("{style:?}: {mean:.2} m along for 1.3 m up {runs:.1?}");
        assert!(mean < 0.8, "{style:?} slopes: {mean:.2} m along for 1.3 m up");
    }
}
/// The near end goes on into the next wall, so its faces stay from the ground nearly to the top.
#[test]
fn the_near_end_stays() {
    (1..=12u32).into_par_iter().for_each(|seed| {
        let m = Masonry { block: Vec2::new(0.55, 0.17), ..Masonry::default() };
        let p = WallParams { size: Vec3::new(5.0, 3.4, 0.6), masonry: m, arch: Some(Vec2::new(1.2, 1.8)), battlements: true, broken: 0.35, seed, ..Default::default() };
        let (w, s) = (Wall::new(&p), Space::solid(p.seed, grain(&p) * 2.0));
        let face = |s: &Space, v: Vec3| w.face(s, v);
        let r = Ruin::fall(&w.laid(&face), &s, p.broken, p.seed);
        let gone = (0..600).map(|i| Vec3::new((i % 10) as f32 * 0.06 + 0.03, (i / 20) as f32 * 0.075 + 0.03, if i / 10 % 2 == 0 { 0.27 } else { -0.27 })).filter(|v| !r.stands(*v)).count();
        assert!(gone < 12, "seed {seed}: {gone} of 600 places at the near end are bare");
    });
}
