//! Single plants as blades: the ranks keep the rule, every level is a cut of the finest, and any settings work.
use artifactgen::{cover::{CoverAsset, CoverParams, Species, generate_cover, single::*}, util::{hash3, unit}};
use std::sync::Arc;

fn plant(species: Species, seed: i32) -> CoverParams {
    CoverParams { species, seed: seed as _, texture_size: 256, variants: 2, ..Default::default() }
}
fn bake(p: &SingleParams, plants: &[CoverParams]) -> (Vec<Arc<CoverAsset>>, Singles) {
    let covers: Vec<_> = plants.iter().map(|p| Arc::new(generate_cover(p))).collect();
    let s = singles(p, &covers);
    (covers, s)
}
fn kinds() -> Vec<CoverParams> {
    vec![plant(Species::Meadow, 3), plant(Species::RoughGrass, 5), plant(Species::DryGrass, 6), plant(Species::Clover, 2), plant(Species::Plantain, 4), plant(Species::Dandelion, 7), plant(Species::Fern, 8), plant(Species::LeafLitter, 9)]
}
/// A thousand plants, each with its own u, together lose just as many pieces as the rule says, even if each has only one.
#[test]
fn a_thousand_plants_keep_the_rule() {
    let laws = bake(&SingleParams::default(), &[plant(Species::Meadow, 3)]).1.kinds[0][0].laws;
    for n in [1, 5, 50] { for d in [2.0f32, 3.5, 5.0, 8.0, 13.0, 21.0, 34.0, 55.0] {
        let standing: usize = (0..1000).map(|k| { let u = unit(hash3(k, n, 5, 9)); (0..n).filter(|i| (*i as f32 + u) / (n as f32) < laws.share(d)).count() }).sum();
        let share = standing as f32 / (1000 * n) as f32;
        assert!((share - laws.share(d)).abs() < 0.05, "n {n}, {d} m: {share} stand, the rule says {}", laws.share(d));
    } }
}
/// Whatever u a plant has, the mesh for its distance holds every piece that still stands there: just before each switch, at it, and
/// between.
#[test]
fn no_level_lacks_a_piece_that_stands() {
    let (_, s) = bake(&SingleParams::default(), &kinds());
    for v in s.kinds.iter().flatten() {
        let n = v.pieces as f32;
        for (i, (from, _)) in v.levels.iter().enumerate() {
            let to = v.levels.get(i + 1).map_or(s.params.fade.1, |l| l.0);
            for d in [*from, from + 1e-4, (from + to) * 0.5, to - 1e-4] {
                let mesh = &v.levels.iter().rev().find(|l| l.0 <= d).unwrap().1;
                let held: std::collections::BTreeSet<u32> = mesh.rank.iter().map(|r| (r.x * n).round() as u32).collect();
                // With u = 0 the most pieces stand.
                for k in (0..v.pieces).filter(|k| *k as f32 / n < v.laws.share(d)) { assert!(held.contains(&k), "at {d} m piece {k} of {n} stands, and the mesh lacks it") }
            }
        }
    }
}
#[test]
fn each_level_is_the_beginning_of_the_one_before() {
    let (_, s) = bake(&SingleParams::default(), &kinds());
    for (k, v) in s.kinds.iter().enumerate().flat_map(|(k, v)| v.iter().map(move |v| (k, v))) {
        assert!(v.pieces > 0, "kind {k} has no blades");
        assert!(v.levels[0].0 == 0.0 && v.levels.last().unwrap().1.tris() * 5 <= v.levels[0].1.tris().max(10), "kind {k} is not light far off");
        for w in v.levels.windows(2) {
            let (a, b) = (&w[0].1, &w[1].1);
            assert!(w[0].0 < w[1].0 && b.tris() < a.tris());
            // No piece ever changes its shape or its colour.
            assert!(a.pos.starts_with(&b.pos) && a.spread.starts_with(&b.spread) && a.rank.starts_with(&b.rank) && a.idx.starts_with(&b.idx), "kind {k}: other shapes from {} m on", w[1].0);
            assert!(a.nrm.starts_with(&b.nrm) && a.uv.starts_with(&b.uv) && a.aux.starts_with(&b.aux) && a.root.starts_with(&b.root), "kind {k}: another look from {} m on", w[1].0);
        }
    }
}
/// The plants of any game: any size of picture, any number of variants, few triangles or many, one plant or none.
#[test]
fn odd_settings_work() {
    let odd = [
        CoverParams { variants: 1, height: 3.0, density: 0.1, ..plant(Species::Meadow, 91) },
        CoverParams { variants: 5, texture_size: 128, width: 4.0, dryness: 1.0, ..plant(Species::Fern, 92) },
        CoverParams { density: 3.0, flowers: 1.0, damage: 1.0, ..plant(Species::Clover, 93) },
        plant(Species::StarMoss, 94), plant(Species::Heather, 97), plant(Species::Twigs, 95), plant(Species::Gravel, 96),
    ];
    for triangles in [1.0, 7.0, 300.0] {
        let p = SingleParams { triangles, texture_size: 100, ..Default::default() };
        let (covers, s) = bake(&p, &odd);
        assert_eq!(s.kinds.iter().map(|k| k.len()).collect::<Vec<_>>(), covers.iter().map(|c| c.variants.len()).collect::<Vec<_>>());
        for v in s.kinds.iter().flatten() {
            let b = &v.levels[0].1;
            assert!(b.tris() as f32 <= triangles * p.fronds);
            assert!(b.idx.iter().all(|i| (*i as usize) < b.pos.len()));
            assert!(b.pos.iter().chain(&b.spread).chain(&b.nrm).all(|p| p.is_finite()) && b.uv.iter().all(|u| u.is_finite()) && b.aux.iter().all(|a| a.is_finite() && a.y >= 0.0));
            assert!(v.tint.is_finite() && v.tint.min_element() > 0.0 && v.laws.lost.0.is_finite() && v.laws.lost.1.is_finite() && v.laws.near >= p.near);
        }
    }
    assert!(singles(&SingleParams::default(), &[]).kinds.is_empty());
}
#[test]
fn the_same_plants_give_the_same_blades() {
    let plants = [plant(Species::Meadow, 3), plant(Species::Fern, 8)];
    let (a, b) = (bake(&SingleParams::default(), &plants).1, bake(&SingleParams::default(), &plants).1);
    for (a, b) in a.kinds.iter().flatten().zip(b.kinds.iter().flatten()) {
        assert!(a.tint == b.tint && a.laws == b.laws && a.levels.len() == b.levels.len());
        for (x, y) in a.levels.iter().zip(&b.levels) { assert!(x.0 == y.0 && x.1.pos == y.1.pos && x.1.spread == y.1.spread && x.1.uv == y.1.uv && x.1.idx == y.1.idx) }
    }
}
/// At the seam nobody should see the change: about the same outline, and the same colour.
#[test]
fn blades_look_like_their_plant() {
    let (_, s) = bake(&SingleParams::default(), &kinds());
    for (k, v) in s.kinds.iter().enumerate().flat_map(|(k, v)| v.iter().map(move |v| (k, v))) {
        assert!(v.seam.area > 0.5 && v.seam.area < 1.35, "kind {k} covers {}", v.seam.area);
        let off = ((v.seam.blades * v.tint - v.seam.plant) / v.seam.plant).abs().max_element();
        assert!(off < 0.15, "kind {k}: colour off by {off}");
    }
}
/// A plantain has few leaves, and is done with them early. Its seed head must come all the same.
#[test]
fn stalks_come_even_where_leaves_are_few() {
    let (covers, s) = bake(&SingleParams::default(), &[CoverParams { variants: 6, ..plant(Species::Plantain, 4) }]);
    let mut seen = 0;
    for (i, v) in s.kinds[0].iter().enumerate() {
        let real = covers[0].variants[i][1].pos.iter().map(|p| p.y).fold(0.0, f32::max);
        // Some have leaves only.
        if real < 0.2 { continue }
        seen += 1;
        let b = &v.levels[0].1;
        // Not only the head in the air: one triangle reaches from the leaves up to it.
        let stem = b.idx.chunks_exact(3).any(|t| { let y = [0, 1, 2].map(|k| { let i = t[k] as usize; b.pos[i].y + b.spread[i].y }); y.iter().any(|y| *y < real * 0.45) && y.iter().any(|y| *y > real * 0.8) });
        assert!(stem, "variant {i} is {real} m high and has no stem");
    }
    assert!(seen > 0, "no variant has a stalk");
}

/// Whatever a tool or a player types in: it ends, soon, with numbers one can draw, or it says to keep the real plant.
#[test]
fn bad_settings_neither_hang_nor_break() {
    let d = SingleParams::default();
    let bad = [
        ("near and full below 0", SingleParams { near: -0.25, full: -0.25, ..d.clone() }),
        ("all 0", SingleParams { near: 0.0, full: 0.0, fade: (0.0, 0.0), texture_size: 0, ..d.clone() }),
        ("no number", SingleParams { near: f32::NAN, full: f32::NAN, fade: (f32::NAN, f32::NAN), triangles: f32::NAN, fronds: f32::NAN, ..d.clone() }),
        ("without end", SingleParams { near: f32::INFINITY, full: f32::INFINITY, fade: (0.0, f32::INFINITY), triangles: f32::INFINITY, fronds: f32::INFINITY, least: f32::INFINITY, texture_size: u32::MAX }),
        ("fade the wrong way round", SingleParams { fade: (80.0, 60.0), ..d.clone() }),
        ("no triangles", SingleParams { triangles: 0.0, ..d.clone() }),
        ("fewer than none", SingleParams { triangles: -5.0, ..d.clone() }),
    ];
    let cover = Arc::new(generate_cover(&CoverParams { variants: 0, ..plant(Species::Meadow, 3) }));
    let fern = Arc::new(generate_cover(&CoverParams { variants: 1, ..plant(Species::Fern, 8) }));
    let changed = |f: &dyn Fn(&mut artifactgen::MeshData)| { let mut c = generate_cover(&CoverParams { variants: 1, ..plant(Species::Meadow, 3) }); c.variants.iter_mut().flatten().for_each(f); Arc::new(c) };
    let scaled = |by: f32| changed(&|m| m.pos.iter_mut().for_each(|p| *p *= by));
    let nothing = changed(&|m| m.idx.clear());
    let broken = changed(&|m| m.pos[0].x = f32::NAN);
    let mut all: Vec<(&str, SingleParams, Vec<Arc<CoverAsset>>)> = bad.into_iter().map(|(w, p)| (w, p, vec![cover.clone(), fern.clone()])).collect();
    all.push(("a plant of 30 m", d.clone(), vec![scaled(100.0)]));
    all.push(("a plant of a millimetre", d.clone(), vec![scaled(0.003)]));
    all.push(("a plant of nothing", d.clone(), vec![nothing]));
    all.push(("a broken plant", d, vec![broken]));
    for (what, p, covers) in all {
        let (send, get) = std::sync::mpsc::channel();
        let given = covers.clone();
        std::thread::spawn(move || send.send(singles(&p, &given)));
        // Catches a run without end, not a slow computer: GitHub's Mac once needed more than 20 seconds.
        let s = get.recv_timeout(std::time::Duration::from_secs(180)).unwrap_or_else(|e| panic!("{what}: {e}"));
        assert!(s.tex.albedo.size <= 8192);
        for (c, k) in covers.iter().zip(&s.kinds) {
            assert_eq!(c.variants.len(), k.len(), "{what}");
            for v in k {
                let l = v.laws;
                assert!([l.near, l.crowd, l.fall, l.full, l.thin, l.fade.0, l.fade.1, l.lost.0, l.lost.1].iter().all(|x| x.is_finite() && *x >= 0.0) && l.near > 0.0 && l.full > 0.0 && l.fade.1 > l.fade.0, "{what}: {l:?}");
                assert!(v.tint.is_finite() && v.tint.min_element() > 0.0 && v.levels[0].0 == 0.0 && v.levels.len() < 200, "{what}");
                assert!(v.levels.iter().all(|l| l.1.pos.iter().chain(&l.1.spread).chain(&l.1.nrm).all(|p| p.is_finite()) && l.1.aux.iter().all(|a| a.is_finite())), "{what}");
                // Without blades the real plant stays.
                assert_eq!(v.pieces == 0, v.levels[0].1.idx.is_empty(), "{what}");
                assert!(v.pieces > 0 || v.seam(1.0).is_none(), "{what}");
                for scale in [0.0, -1.0, f32::NAN, f32::INFINITY] { assert!(v.seam(scale).is_none(), "{what}: a scale of {scale}") }
            }
        }
    }
}
/// Only ferns need room. A clover with a large flower head was once taken for one, and kept its real mesh to 11 m.
#[test]
fn only_ferns_begin_far_off() {
    let many = |species, seed| CoverParams { variants: 6, texture_size: 128, ..plant(species, seed) };
    let (_, s) = bake(&SingleParams::default(), &[many(Species::Clover, 0), CoverParams { seed: Default::default(), ..many(Species::Clover, 1) }, many(Species::Clover, 2), many(Species::Meadow, 3), many(Species::Dandelion, 7), many(Species::Daisy, 1), many(Species::Fern, 8), many(Species::Fern, 1)]);
    for (k, v) in s.kinds.iter().enumerate().flat_map(|(k, v)| v.iter().map(move |v| (k, v))) {
        assert_eq!(v.laws.near > 6.0, k >= 6, "kind {k} begins at {} m", v.laws.near);
    }
}
/// Few triangles cannot follow leaves that lie flat: from some sides they cover far too little. Such a kind keeps its real meshes, all
/// variants alike, unless the game wants the blades all the same.
#[test]
fn a_kind_whose_blades_cover_too_little_stays_real() {
    let plants: Vec<_> = kinds().into_iter().map(|p| CoverParams { variants: 6, ..p }).collect();
    let (_, s) = bake(&SingleParams::default(), &plants);
    for (k, kind) in s.kinds.iter().enumerate() { for v in kind { assert_eq!(v.seam(1.0).is_some(), plants[k].species != Species::LeafLitter, "kind {k} covers {}", v.seam.least_area) } }
    let (_, s) = bake(&SingleParams { least: 0.0, ..Default::default() }, &[plant(Species::LeafLitter, 9)]);
    assert!(s.kinds[0].iter().all(|v| v.seam(1.0).is_some()));
}
