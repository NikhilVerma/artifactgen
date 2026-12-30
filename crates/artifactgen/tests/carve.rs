//! Shapes on purpose, and what happens when they break.
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::*;

fn small(name: &str, o: Outline, how: How) -> RockParams {
    let base = presets().into_iter().find(|p| p.0 == name).unwrap().1;
    RockParams { texture_size: 256, mesh_resolution: 90, sim_resolution: 80, lods: 3, ..base }.carved(Carve { outline: o, how, ..Default::default() }, 1.0)
}
fn volume(r: &RockAsset) -> f32 {
    let m = &r.lods[0].mesh;
    m.idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]); a.dot(b.cross(c)) / 6.0 }).sum()
}
fn sealed(r: &RockAsset) {
    for l in &r.lods {
        assert_eq!(l.mesh.open_edges(), 0);
        assert!(l.mesh.tris() > 0);
    }
}
#[test]
fn every_outline_is_sealed_and_fills_its_box() {
    for (name, o) in Outline::READY {
        for how in [How::Cut, How::Broken] {
            let p = small("Limestone", o.clone(), how);
            let r = generate(&p).unwrap();
            sealed(&r);
            let (lo, hi) = r.lods[0].mesh.bounds();
            assert!((hi - lo - p.extent()).abs().max_element() < 1e-3, "{name} {how:?}");
        }
    }
}
/// A cut rock must follow the outline to about a millimetre or two; its holes and chips only go inwards.
#[test]
fn a_ball_is_round() {
    let r = generate(&small("Granite tor", Outline::Ball, How::Cut)).unwrap();
    let far: Vec<f32> = r.lods[0].mesh.pos.iter().map(|p| p.distance(Vec3::Y * 0.5)).collect();
    assert!(far.iter().all(|d| *d < 0.504));
    assert!(far.iter().filter(|d| **d > 0.493).count() * 10 > far.len() * 9);
}
/// Halves and shards fill exactly the space of the whole.
#[test]
fn pieces_add_up_to_the_whole() {
    let p = small("Limestone", Outline::Heart, How::Cut);
    let whole = volume(&generate(&p).unwrap());
    for s in [p.halve(Vec3::new(0.05, 0.4, 0.0), Vec3::new(1.0, 0.2, 0.0), true, 3).unwrap(), p.shatter(6, 2).unwrap(), p.strike(Vec3::new(0.2, 0.6, 0.2), Vec3::NEG_Z, 0.35, 4).unwrap()] {
        let all: Vec<RockAsset> = std::iter::once(&s.rest).chain(&s.pieces).map(|q| q.generate().unwrap()).collect();
        all.iter().for_each(sealed);
        let sum: f32 = all.iter().map(volume).sum();
        assert!(all.len() > 1);
        assert!((sum / whole - 1.0).abs() < 0.015, "{} pieces hold {:.4} of the whole", all.len(), sum / whole);
    }
}
/// Hit the same rock again and again, and one of the pieces too. Nothing may show up twice.
#[test]
fn nothing_comes_back() {
    let mut p = small("Slate", Outline::Rabbit, How::Cut);
    let whole = volume(&generate(&p).unwrap());
    let mut sum = 0.0;
    for i in 0..4 {
        let s = p.strike(Vec3::new(-0.3 + i as f32 * 0.15, 0.8 - i as f32 * 0.1, 0.1), Vec3::NEG_Z, 0.4, i).unwrap();
        for q in &s.pieces {
            if q.share > 0.02 {
                let again = q.params.halve(q.at + Vec3::Y * 0.05, Vec3::X, false, 9).unwrap();
                sum += std::iter::once(&again.rest).chain(&again.pieces).map(|q| volume(&q.generate().unwrap())).sum::<f32>();
            } else {
                sum += volume(&q.generate().unwrap());
            }
        }
        p = s.rock;
    }
    sum += volume(&generate(&p).unwrap());
    assert!((sum / whole - 1.0).abs() < 0.02, "{:.4} of the rock is left", sum / whole);
}
/// Pieces come to rest on the ground, and the same blow always ends the same way.
#[test]
fn pieces_land() {
    let p = small("Limestone", Outline::Arch, How::Cut);
    // Take the foot of one leg: the rest can no longer stand on it.
    let go = || { let s = p.strike(Vec3::new(0.4, 0.1, 0.15), Vec3::NEG_Z, 0.6, 2).unwrap(); let f = s.fall(Vec3::Z, Default::default(), Vec3::ZERO, |_, _| 0.0, 1); (s, f) };
    let (s, (rest, falls)) = go();
    assert!(!s.pieces.is_empty());
    for (q, f) in std::iter::once((&s.rest, &rest)).chain(s.pieces.iter().zip(&falls)) {
        let (at, turn) = *f.last().unwrap();
        let low = q.generate().unwrap().lods[0].mesh.pos.iter().map(|v| (turn * *v + at).y).fold(f32::MAX, f32::min);
        assert!(low.abs() < 0.03, "a piece rests {low} m from the ground");
    }
    assert_eq!(go().1.1, falls);
}
/// How far apart two solids are, from the corners of one to the faces of the other.
fn apart(a: &[Vec3], b: &[Vec3], idx: &[u32]) -> f32 {
    use rayon::prelude::*;
    a.par_iter().map(|p| idx.chunks_exact(3).map(|t| {
        let v = [t[0], t[1], t[2]].map(|i| b[i as usize]);
        let n = (v[1] - v[0]).cross(v[2] - v[0]);
        if n != Vec3::ZERO && (0..3).all(|k| (v[(k + 1) % 3] - v[k]).cross(*p - v[k]).dot(n) >= 0.0) { return (*p - v[0]).dot(n).abs() / n.length() }
        (0..3).map(|k| { let (a, b) = (v[k], v[(k + 1) % 3]); p.distance(a.lerp(b, ((*p - a).dot(b - a) / (b - a).length_squared().max(1e-20)).clamp(0.0, 1.0))) }).fold(f32::MAX, f32::min)
    }).fold(f32::MAX, f32::min)).reduce(|| f32::MAX, f32::min)
}
/// In a heap the pieces used to creep until the fall was cut off. Now they slow down and lie still, and nothing stops in the air: not on a slope, and not after a long drop.
#[test]
fn a_heap_comes_to_rest() {
    let p = RockParams { mesh_resolution: 50, lods: 1, ..small("Limestone", Outline::Block, How::Cut) };
    let (heap, blow) = (p.shatter(5, 1).unwrap(), p.strike(Vec3::new(0.2, 0.5, 0.3), Vec3::NEG_Z, 0.35, 4).unwrap());
    for (s, what, slope, high) in [(&heap, "heap", 0.0, 0.0), (&heap, "heap on a slope", 0.25, 0.0), (&heap, "heap from 40 m", 0.0, 40.0), (&blow, "one blow", 0.0, 0.0)] {
        let all: Vec<&Piece> = std::iter::once(&s.rest).chain(&s.pieces).collect();
        let shares: f32 = all.iter().map(|q| q.share).sum();
        assert!((shares - 1.0).abs() < 0.015, "{what}: the shares add up to {shares}");
        let ground = |x: f32, _: f32| slope * x;
        for seed in 1..=3 {
            let (rest, falls) = s.fall(Vec3::Z, Default::default(), Vec3::Y * high, ground, seed);
            let paths: Vec<_> = std::iter::once(&rest).chain(&falls).collect();
            let long = paths.iter().map(|f| f.len()).max().unwrap();
            let put: Vec<(Vec<Vec3>, Vec<u32>)> = all.iter().zip(&paths).map(|(q, f)| { let m = q.generate().unwrap().lods.remove(0).mesh; let (at, turn) = *f.last().unwrap(); (m.pos.iter().map(|v| turn * *v + at).collect(), m.idx) }).collect();
            let middle = |i: usize| put[i].0.iter().map(|v| v.y).sum::<f32>() / put[i].0.len() as f32;
            for (i, f) in paths.iter().enumerate() {
                // Any corner, so a turn counts as well.
                let (a, b) = (f[f.len() - 1], f[f.len().saturating_sub(13)]);
                let moved = put[i].0.iter().map(|v| (b.1 * (a.1.inverse() * (*v - a.0)) + b.0).distance(*v)).fold(0.0, f32::max);
                let gap = put[i].0.iter().map(|v| (v.y - ground(v.x, v.z)).max(0.0)).fold(f32::MAX, f32::min);
                let gap = if gap < 0.02 { gap } else { (0..put.len()).filter(|j| *j != i && middle(*j) < middle(i)).map(|j| apart(&put[i].0, &put[j].0, &put[j].1).min(apart(&put[j].0, &put[i].0, &put[i].1))).fold(gap, f32::min) };
                println!("{what}, seed {seed}, piece {i}: moves {:.2} mm at the end, {:.1} mm to what bears it, {:.1} s", moved * 1000.0, gap * 1000.0, long as f32 / 60.0);
                assert!(moved < 1e-3, "{what}, seed {seed}: piece {i} still moves {moved} m in the last 0.2 s");
                assert!(gap < 0.02, "{what}, seed {seed}: piece {i} floats {gap} m above what bears it");
            }
        }
    }
}
#[test]
fn bad_outlines_say_why() {
    let flat = Outline::Mesh { pos: vec![Vec3::ZERO, Vec3::X, Vec3::Y, Vec3::new(1.0, 1.0, 0.0)], idx: vec![0, 1, 2, 1, 3, 2, 0, 2, 1, 1, 2, 3] };
    assert!(matches!(generate(&small("Slate", flat, How::Cut)), Err(RockError::BadOutline(_))));
    assert!(matches!(generate(&small("Slate", Outline::Lines(vec![vec![Vec2::ZERO, Vec2::X]]), How::Cut)), Err(RockError::BadOutline(_))));
}
fn crate_box(at: Vec3, size: Vec3, sides: usize) -> (Vec<Vec3>, Vec<u32>) {
    let q = [[0, 2, 3, 1], [4, 5, 7, 6], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5], [0, 1, 5, 4]];
    ((0..8).map(|i: u32| at + size * Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32)).collect(), q[..sides].iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect())
}
/// Old game meshes have no underside, and their parts run through each other.
#[test]
fn unsealed_meshes_work_too() {
    let (pos, idx) = crate_box(Vec3::ZERO, Vec3::new(1.0, 0.6, 0.7), 5);
    let open = generate(&small("Limestone", Outline::Mesh { pos, idx }, How::Cut)).unwrap();
    sealed(&open);
    assert!((volume(&open) / 0.42 - 1.0).abs() < 0.05, "{}", volume(&open));
    let (mut pos, mut idx) = crate_box(Vec3::ZERO, Vec3::new(1.0, 0.3, 0.7), 5);
    let (p, i) = crate_box(Vec3::new(0.3, 0.1, 0.1), Vec3::new(0.4, 0.5, 0.5), 5);
    idx.extend(i.iter().map(|i| i + 8));
    pos.extend(p);
    let both = generate(&small("Limestone", Outline::Mesh { pos, idx }, How::Cut)).unwrap();
    sealed(&both);
    // 0.21 below and 0.4 x 0.3 x 0.5 on top. What both share counts once.
    assert!((volume(&both) / 0.27 - 1.0).abs() < 0.05, "{}", volume(&both));
}
/// `within` is a promise in metres, on every level of detail.
#[test]
fn rocks_stay_near_their_outline() {
    for (o, how) in [(Outline::Ball, How::Broken), (Outline::Arch, How::Broken), (Outline::Block, How::Cut)] {
        let p = RockParams::fit_outline(RockKind::Granite, Carve { outline: o, how, age: 1.0, within: Some(0.2), ..Default::default() }, 6.0, 5).unwrap();
        let r = generate(&RockParams { texture_size: 128, lods: 3, ..p }).unwrap();
        sealed(&r);
        for (out, deep) in r.stray() {
            assert!(out < 0.2 && deep < 0.2, "{how:?} strays {out} m out and {deep} m in");
        }
    }
}
/// A mesh outline must act like the same shape built in.
#[test]
fn a_mesh_works_as_an_outline() {
    let v = |i: u32| Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32 * 0.6, (i >> 2) as f32 * 0.7);
    let q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let o = Outline::Mesh { pos: (0..8).map(v).collect(), idx: q.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).collect() };
    let (a, b) = (generate(&small("Limestone", o, How::Cut)).unwrap(), generate(&small("Limestone", Outline::Block, How::Cut)).unwrap());
    sealed(&a);
    assert!((volume(&a) / volume(&b) - 1.0).abs() < 0.01);
}
/// Two parts can hang together by a neck thinner than one grid cell. Each bake must still show its own part, at any
/// resolution, and not the whole rock.
#[test]
fn a_piece_is_never_the_whole_rock() {
    // The blows at 0.808 to 0.820 once turned a chip of the ear into a second rabbit.
    for (res, seed, y) in [(200, 3, 0.808), (200, 3, 0.814), (200, 3, 0.820), (150, 3, 0.8), (200, 8, 0.8)] {
        let p = RockParams { mesh_resolution: res, sim_resolution: 112, lods: 1, ..small("Limestone", Outline::Rabbit, How::Cut) };
        let s = p.strike(Vec3::new(0.2, y, 0.15), Vec3::new(0.0, -0.1, -1.0), 0.4, seed).unwrap();
        let of = |q: &Piece| volume(&q.generate().unwrap());
        let rest = of(&s.rest);
        for q in &s.pieces {
            let (want, got) = (q.share / s.rest.share, of(q) / rest);
            assert!((got - want).abs() < 0.12 * want + 0.0006, "at {res}, seed {seed}: a piece holds {got:.4} of the rest and should hold {want:.4}");
        }
    }
}
