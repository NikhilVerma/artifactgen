//! What a meadow promises: the same seed gives the same tiles, nothing pops, cover stays the same, and the budget holds.
use artifactgen::cover::{CoverAsset, CoverParams, Ground, GroundParams, Species, ecology::{Layer, Site}, generate_cover, generate_ground, meadow::*};
use artifactgen::glam::{Vec2, Vec3};
use std::sync::{Arc, OnceLock};

struct Made { layers: Vec<Layer>, covers: Vec<Arc<CoverAsset>>, soil: Ground, meadow: Meadow }
fn made() -> &'static Made {
    static M: OnceLock<Made> = OnceLock::new();
    M.get_or_init(|| {
        let l = |species, amount| Layer { amount, plant: CoverParams { species, texture_size: 512, variants: 2, ..Default::default() } };
        let layers = vec![l(Species::Meadow, 0.9), l(Species::Clover, 0.5), l(Species::LeafLitter, 0.3)];
        let covers: Vec<_> = layers.iter().map(|l| Arc::new(generate_cover(&l.plant))).collect();
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 64, ..Default::default() });
        let meadow = meadow(&params(), &layers, &covers, &soil);
        Made { layers, covers, soil, meadow }
    })
}
fn params() -> MeadowParams {
    MeadowParams { variants: 3, site: Site { gaps: 0.0, ..Default::default() }, ..Default::default() }
}
#[test]
fn the_same_seed_gives_the_same_meadow() {
    let m = made();
    let again = meadow(&params(), &m.layers, &m.covers, &m.soil);
    same(&m.meadow, &again);
    let (m, _) = flowers();
    same(&m.meadow, &meadow(&params(), &m.layers, &m.covers, &m.soil));
}
/// All that two meadows draw, blades, flowers and ground.
fn same(a: &Meadow, b: &Meadow) {
    assert_eq!((a.tiles.len(), a.above.len(), a.far, a.ground, a.bloom), (b.tiles.len(), b.above.len(), b.far, b.ground, b.bloom));
    for (a, b) in a.tiles.iter().zip(&b.tiles) {
        assert_eq!(a.plants.len(), b.plants.len());
        for (a, b) in [(&a.levels, &b.levels), (&a.flowers, &b.flowers)] {
            assert_eq!(a.len(), b.len());
            for ((d, a), (e, b)) in a.iter().zip(b) {
                assert!(d == e && a.pos == b.pos && a.spread == b.spread && a.nrm == b.nrm && a.uv == b.uv && a.aux == b.aux && a.root == b.root && a.rank == b.rank && a.idx == b.idx && a.owner == b.owner);
            }
        }
    }
    for (a, b) in a.above.iter().zip(&b.above) { for (a, b) in [(&a.albedo, &b.albedo), (&a.normal, &b.normal), (&a.orm, &b.orm)] { assert!(a.mips == b.mips) } }
}
/// A coarser mesh may leave out only blades that are gone already, even in the corner nearest the eye.
#[test]
fn meshes_change_only_after_the_blades_are_gone() {
    let m = &made().meadow;
    for t in &m.tiles {
        let all: Vec<f32> = t.levels[0].1.rank.iter().map(|r| r.x).collect();
        for (from, b) in &t.levels[1..] {
            let kept = b.rank.iter().map(|r| r.x).fold(0.0, f32::max);
            for r in all.iter().filter(|r| **r > kept) { assert_eq!(m.laws.width(from - 0.25, *r), 0.0, "a blade of rank {r} pops at {from} m") }
        }
    }
}
/// A look from 1.5 m up crosses more meadow the further off it lands. It may meet fewer blades, since the ground
/// below carries their colour, but never so few that the meadow goes bald.
#[test]
fn a_look_meets_as_many_blades_far_off() {
    let m = &made().meadow;
    for t in &m.tiles {
        let b = &t.levels[0].1;
        let met = |d: f32| d * b.idx.chunks_exact(3).map(|t| {
            let [p, q, r] = [0, 1, 2].map(|k| { let i = t[k] as usize; b.pos[i] + b.spread[i] * m.laws.width(d, b.rank[i].x).powf(b.rank[i].w) });
            (q - p).cross(r - p).length() * 0.5
        }).sum::<f32>();
        let first = met(m.laws.near * 1.2);
        for d in [2.5, 4.0, 7.0, 12.0, 20.0, 40.0] { assert!(met(d) / first > 0.35, "a look meets {:.2} times as much at {d} m", met(d) / first) }
    }
}
#[test]
fn the_budget_holds() {
    let m = &made().meadow;
    let edge = (100.0 / std::f32::consts::PI).sqrt();
    let tris = |d: f32| m.tiles.iter().map(|t| t.levels.iter().rev().find(|l| l.0 <= d).unwrap().1.tris()).sum::<usize>() as f32 / m.tiles.len() as f32;
    // One who stands somewhere on a tile, and all tiles round them.
    let round = |eye: Vec2| -> f32 {
        (0..144).map(|c| {
            let mid = Vec2::new((c % 12) as f32 - 5.5, (c / 12) as f32 - 5.5) * TILE;
            let inside = (0..400).filter(|k| (mid + (Vec2::new((k % 20) as f32, (k / 20) as f32) / 20.0 - 0.475) * TILE - eye).length() < edge).count() as f32 / 400.0;
            inside * tris(apart(Vec3::new(eye.x, EYE, eye.y), Vec3::new(mid.x, 0.0, mid.y), 0.0))
        }).sum()
    };
    let sum = (0..25).map(|i| round(Vec2::new((i % 5) as f32, (i / 5) as f32) * 0.4 + 0.2)).sum::<f32>() / 25.0;
    assert!(sum < 1.03 * m.params.per_100m2, "{sum} triangles in the meshes round the eye");
    assert!(sum > 0.8 * m.params.per_100m2, "only {sum} triangles used");
    assert!(tris(30.0) < 0.2 * tris(0.0));
}
#[test]
fn blades_are_whole() {
    let m = &made().meadow;
    for (_, b) in m.tiles.iter().flat_map(|t| &t.levels) {
        assert!(b.tris() > 0);
        let n = b.pos.len();
        assert!([b.spread.len(), b.nrm.len(), b.uv.len(), b.aux.len(), b.rank.len()].iter().all(|l| *l == n));
        assert!(b.idx.iter().all(|i| (*i as usize) < n));
        assert!(b.pos.iter().chain(&b.spread).all(|p| p.is_finite() && p.length() < 2.5));
        assert!(b.nrm.iter().all(|p| (p.length() - 1.0).abs() < 1e-3));
        for t in b.idx.chunks_exact(3) {
            let [p, q, r] = [0, 1, 2].map(|k| b.pos[t[k] as usize] + b.spread[t[k] as usize]);
            assert!((q - p).cross(r - p).dot(b.nrm[t[0] as usize] + b.nrm[t[1] as usize] + b.nrm[t[2] as usize]) >= 0.0, "a face looks away from its normals");
        }
        assert!(b.uv.iter().all(|u| u.min_element() >= 0.0 && u.max_element() <= 1.0));
        assert!(b.rank.iter().all(|r| (0.0..1.0).contains(&r.x) && (0.0..1.0).contains(&r.y)));
    }
}
#[test]
fn density_thins_plants_and_reaches_the_ends() {
    let d = Density::new(Vec2::splat(-5.0), Vec2::splat(10.0), (64, 64), |p| (p.x / 10.0 + 0.5).clamp(0.0, 1.0));
    assert!(d.at(Vec2::new(-9.0, 0.0)) < 0.02 && d.at(Vec2::new(9.0, 0.0)) > 0.98);
    assert!((d.at(Vec2::new(0.0, 2.0)) - 0.5).abs() < 0.02);
    let l = made().meadow.laws;
    assert_eq!(l.grown(5.0, 0.0, 0.0), 0.0);
    assert_eq!(l.grown(5.0, 1.0, 0.999), 1.0);
    assert_eq!(l.grown(l.fade.1, 1.0, 0.0), 0.0);
}
#[test]
fn texture_size_is_a_setting_and_stays_2048_by_default() {
    assert_eq!(CoverParams::default().texture_size, 2048);
    assert_eq!(made().covers[0].tex.albedo.size, 512);
    let old: CoverParams = serde_json::from_str(r#"{"species":"Lawn"}"#).unwrap();
    assert_eq!(old.texture_size, 2048);
}
/// Nothing to plant, nothing planted, or next to nothing: bare soil, and every number stays a number.
#[test]
fn a_meadow_may_be_empty() {
    let m = made();
    let thin = |amount: f32| vec![Layer { amount, plant: m.layers[0].plant.clone() }];
    let cases: [(&str, Vec<Layer>, Vec<Arc<CoverAsset>>); 3] = [("no layers", vec![], vec![]), ("amount 0", thin(0.0), vec![m.covers[0].clone()]), ("hardly any", thin(0.002), vec![m.covers[0].clone()])];
    for (what, layers, covers) in cases {
        let e = meadow(&params(), &layers, &covers, &m.soil);
        println!("{what}: {:?} plants", e.tiles.iter().map(|t| t.plants.len()).collect::<Vec<_>>());
        assert_eq!(e.is_empty(), e.tiles.iter().all(|t| t.plants.is_empty()), "{what}");
        if what != "hardly any" { assert!(e.is_empty(), "{what}") }
        assert!(e.far.color.to_array().iter().all(|x| x.is_finite() && *x >= 0.0), "{what}");
        assert!(e.above.iter().all(|t| !t.albedo.mips.is_empty() && !t.normal.mips.is_empty() && !t.orm.mips.is_empty()) && e.above.len() == e.tiles.len() && !e.tex.albedo.mips.is_empty(), "{what}");
        if !e.is_empty() { assert!(e.ground.min_element() > 0.0, "{what}: the ground takes its colour from a bare tile") }
    }
}
/// The first way to call it, from before sheets had a size.
#[test]
fn leaves_paint_as_they_always_did() {
    use artifactgen::cover::{leaf::{Sheet, Tissue, paint}, optics::Palette};
    #[allow(clippy::type_complexity)]
    let _: fn(&Palette, usize, &(dyn Fn(usize) -> f32 + Sync), &(dyn Fn(usize, f32, f32) -> Tissue + Sync)) -> Sheet = paint;
}
#[test]
fn a_thin_strip_counts_as_grown() {
    let d = Density::new(Vec2::splat(-4.0), Vec2::splat(8.0), (80, 80), |p| if (0.3..0.7).contains(&p.x) { 0.8 } else { 0.0 });
    assert!((d.most(Vec2::ZERO, Vec2::splat(2.0)) - 0.8).abs() < 0.01);
    assert_eq!(d.most(Vec2::new(1.0, 0.0), Vec2::splat(2.0)), 0.0);
    // The rim goes on, as in `at`.
    let rim = Density::new(Vec2::ZERO, Vec2::splat(4.0), (4, 4), |p| if p.x > 3.0 { 1.0 } else { 0.0 });
    assert_eq!(rim.most(Vec2::splat(90.0), Vec2::splat(92.0)), 1.0);
}
/// A plant thins out as one: all its blades ask the density at its root.
#[test]
fn blades_know_the_root_of_their_plant() {
    for t in &made().meadow.tiles { for (_, b) in &t.levels {
        for (r, rank) in b.root.iter().zip(&b.rank) {
            assert!(t.plants.iter().enumerate().any(|(i, p)| t.rank(i) == rank.y && p.pos.x == r.x && p.pos.z == r.y));
        }
    } }
}
/// A blade that stays looks the same in every mesh, or has fewer corners there. Then it keeps its root, its ranks and its colour.
#[test]
fn blades_keep_their_shape_from_mesh_to_mesh() {
    // Corners of one blade lie together and share their ranks and root.
    let runs = |b: &Blades| {
        let mut all: Vec<std::ops::Range<usize>> = vec![];
        for i in 0..b.pos.len() {
            match all.last_mut() { Some(r) if b.rank[r.start] == b.rank[i] && b.root[r.start] == b.root[i] => r.end = i + 1, _ => all.push(i..i + 1) }
        }
        all
    };
    let (mut same, mut plainer) = (0, 0);
    for t in &made().meadow.tiles { for l in t.levels.windows(2) {
        let (fine, rough) = (&l[0].1, &l[1].1);
        let (a, b) = (runs(fine), runs(rough));
        // The area of each triangle, kept at its first corner.
        let areas = [fine, rough].map(|m| {
            let mut all = vec![0.0; m.pos.len()];
            for t in m.idx.chunks_exact(3) { let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize] + m.spread[t[k] as usize]); all[t[0] as usize] += (b - a).cross(c - a).length() * 0.5 }
            all
        });
        assert!(b.len() <= a.len());
        for (a, b) in a.into_iter().zip(b) {
            assert!(fine.rank[a.start] == rough.rank[b.start] && fine.root[a.start] == rough.root[b.start], "another blade at {} m", l[1].0);
            if a.len() == b.len() {
                assert!(rough.pos[b.clone()] == fine.pos[a.clone()] && rough.spread[b.clone()] == fine.spread[a.clone()] && rough.nrm[b.clone()] == fine.nrm[a.clone()] && rough.uv[b] == fine.uv[a], "a blade changes at {} m", l[1].0);
                same += 1;
            } else {
                assert!(b.len() < a.len(), "a blade gets corners at {} m", l[1].0);
                let corner = |m: &Blades, i: usize| (m.pos[i], m.spread[i]);
                let share = areas[1][b.clone()].iter().sum::<f32>() / areas[0][a.clone()].iter().sum::<f32>();
                if (rough.rank[b.start].w - 0.5).abs() < 0.01 {
                    // A broad leaf lists its two ends first. Its sides may be drawn plainer, but it covers as much.
                    assert!((0..2).all(|i| corner(fine, a.start + i) == corner(rough, b.start + i)), "an end of a leaf moves at {} m", l[1].0);
                    assert!((0.75..1.33).contains(&share), "a leaf covers {share} of what it did at {} m", l[1].0);
                } else {
                    // A blade keeps its foot, its tip and its width there, and every corner it still has was one before.
                    assert!(corner(fine, a.start) == corner(rough, b.start) && corner(fine, a.end - 1) == corner(rough, b.end - 1), "foot or tip moves at {} m", l[1].0);
                    for i in b { assert!(a.clone().any(|k| corner(fine, k) == corner(rough, i)), "a corner moves at {} m", l[1].0) }
                }
                plainer += 1;
            }
        }
    } }
    println!("{same} blades stay as they are, {plainer} get plainer");
    assert!(same > plainer * 4);
}
/// Where a meadow is thin, the few plants that stand are tufts and not single blades. The budget sets how far apart the first and the last
/// plants are: the more blades, the more the last ones get too (2.2 at 120,000, 1.95 at 200,000, 1.74 at 300,000). So the test names its own.
#[test]
fn plants_that_stand_in_a_thin_meadow_are_tufts() {
    let all = made();
    let m = meadow(&MeadowParams { per_100m2: 200_000.0, ..params() }, &all.layers, &all.covers, &all.soil);
    let (mut first, mut last) = ((0, 0), (0, 0));
    for t in &m.tiles {
        let b = &t.levels[0].1;
        let mut blades = std::collections::HashMap::<u32, std::collections::HashSet<u32>>::new();
        for r in &b.rank { blades.entry(r.y.to_bits()).or_default().insert(r.x.to_bits()); }
        for (i, p) in t.plants.iter().enumerate().filter(|p| p.1.layer == 0) {
            let n = blades.get(&t.rank(i).to_bits()).map_or(0, |b| b.len());
            assert!(p.scale > 0.0);
            let sum = if t.rank(i) < 0.2 { &mut first } else if t.rank(i) > 0.7 { &mut last } else { continue };
            *sum = (sum.0 + n, sum.1 + 1);
        }
    }
    let (first, last) = (first.0 as f32 / first.1 as f32, last.0 as f32 / last.1 as f32);
    println!("blades of a grass plant: {first:.1} where it is thin, {last:.1} among the last that join");
    assert!(first > 8.0 && first > last * 1.8);
}
/// Fallen leaves under tall grass are hidden, so they don't show as brown spots. Among few plants they stay.
#[test]
fn covered_leaves_do_not_show() {
    let m = made();
    let leaves = |layers: &[Layer], covers: &[Arc<CoverAsset>], of: usize| {
        let w = meadow(&MeadowParams { variants: 1, ..params() }, layers, covers, &m.soil);
        let t = &w.tiles[0];
        let leaf: std::collections::HashSet<u32> = t.plants.iter().enumerate().filter(|p| p.1.layer == of).map(|p| t.rank(p.0).to_bits()).collect();
        let large: std::collections::HashSet<u32> = t.levels[0].1.rank.iter().filter(|r| r.w == 0.2 && leaf.contains(&r.y.to_bits())).map(|r| r.x.to_bits()).collect();
        (large.len(), leaf.len())
    };
    let tall = leaves(&m.layers, &m.covers, 2);
    let alone = leaves(&m.layers[2..], &m.covers[2..], 0);
    println!("fallen leaves that show, and plants: {tall:?} under grass, {alone:?} alone");
    assert!(alone.0 as f32 / alone.1 as f32 > 4.0 * tall.0 as f32 / tall.1.max(1) as f32);
}
/// Blades as an ordinary mesh: open, as wide as the shader draws them, and with fewer triangles further off.
#[test]
fn opened_blades_are_an_ordinary_mesh() {
    let m = &made().meadow;
    let b = &m.tiles[0].levels[0].1;
    let area = |g: &artifactgen::MeshData| g.idx.chunks_exact(3).map(|t| { let [p, q, r] = [0, 1, 2].map(|k| g.pos[t[k] as usize]); (q - p).cross(r - p).length() * 0.5 }).sum::<f32>();
    // What a plain material would draw from the stored places alone.
    let closed = b.idx.chunks_exact(3).map(|t| { let [p, q, r] = [0, 1, 2].map(|k| b.pos[t[k] as usize]); (q - p).cross(r - p).length() * 0.5 }).sum::<f32>();
    let (near, far) = (b.open(&m.laws, 3.0, 1.0), b.open(&m.laws, 25.0, 1.0));
    println!("square metres: {closed:.3} closed, {:.3} open at 3 m with {} triangles, {:.3} at 25 m with {}", area(&near), near.tris(), area(&far), far.tris());
    assert!(area(&near) > 20.0 * closed.max(1e-3) && far.tris() * 3 < near.tris() && far.tris() > 0);
    assert!(b.open(&m.laws, 3.0, 0.0).tris() == 0 && b.open(&m.laws, m.laws.fade.1 + 1.0, 1.0).tris() == 0);
    assert!(near.pos.iter().all(|p| p.is_finite()) && near.idx.iter().all(|i| (*i as usize) < near.pos.len()));
}
/// A joined piece holds the blades of its tiles, each where the tile alone has it.
#[test]
fn a_piece_is_its_tiles() {
    let m = &made().meadow;
    let sum = |p: Vec3| [p.x, p.y, p.z].map(|v| (v * 500.0).round() as i32);
    let b = m.piece(4, 8, 4, 20.0);
    let have: std::collections::HashSet<_> = b.pos.iter().map(|p| sum(*p)).collect();
    let mut tris = 0;
    for x in 0..4 { for z in 0..4 {
        // Tiles repeat, so any field place with this remainder is the same.
        let (tile, turns) = m.at(4 + x - REPEAT, 8 + z + 3 * REPEAT);
        let l = &m.tiles[tile].levels.iter().rfind(|l| l.0 <= 20.0).unwrap().1;
        tris += l.tris();
        let mid = Vec3::new(x as f32 - 1.5, 0.0, z as f32 - 1.5) * TILE;
        for p in &l.pos { assert!(have.contains(&sum(artifactgen::glam::Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2) * *p + mid))) }
    } }
    assert!(tris > 0 && tris == b.tris() && b.idx.iter().all(|i| (*i as usize) < b.pos.len()) && b.root.iter().all(|r| r.abs().max_element() < 4.5));
}
/// From a hill or a tower one looks over many tiles at once. Were the few blades that stand far off the same in each tile, they would stand in
/// rows. How much denser than the mean they stand on lines that repeat with the tiles, or twice or three times on each, along and across.
#[test]
fn far_blades_do_not_stand_in_rows() {
    let m = &made().meadow;
    // Each blade that stands, with its width.
    let stand = |b: &Blades, mid: Vec3, d: f32| -> Vec<(Vec3, f64)> {
        b.idx.chunks_exact(3).map(|t| (t.iter().map(|i| b.pos[*i as usize]).sum::<Vec3>() / 3.0 + mid, m.laws.width(d, b.rank[t[0] as usize].x) as f64)).filter(|b| b.1 > 0.0).collect()
    };
    let rows = |all: &[(Vec3, f64)]| (0..6).map(|k| {
        let (mut x, mut y, mut sum) = (0.0, 0.0, 0.0);
        for (p, w) in all {
            let (sin, cos) = (std::f64::consts::TAU / TILE as f64 * (k / 2 + 1) as f64 * if k % 2 == 0 { p.x } else { p.z } as f64).sin_cos();
            (x, y, sum) = (x + w * cos, y + w * sin, sum + w);
        }
        2.0 * (x * x + y * y).sqrt() / sum
    }).fold(0.0, f64::max);
    for d in [60.0, 90.0, 120.0, 200.0, 300.0] {
        let new = stand(&m.piece(0, 0, REPEAT, d), Vec3::ZERO, d);
        // The same with the tiles as they are.
        let mut old = vec![];
        for x in 0..REPEAT { for z in 0..REPEAT {
            let (tile, turns) = m.at(x, z);
            let l = &m.tiles[tile].levels.iter().rfind(|l| l.0 <= d).unwrap().1;
            let mut b = Blades { rank: l.rank.clone(), idx: l.idx.clone(), ..Default::default() };
            b.pos = l.pos.iter().map(|p| artifactgen::glam::Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2) * *p).collect();
            old.extend(stand(&b, Vec3::new(x as f32 + 0.5, 0.0, z as f32 + 0.5) * TILE, d));
        } }
        println!("{d} m: {:.2} denser in rows, {:.2} with the same blades in each tile; {} and {} triangles", rows(&new), rows(&old), new.len(), old.len());
        // Blades, not triangles: a leaf has more of those than a blade of grass.
        let blades = |b: &Blades| b.rank.iter().map(|r| r.x).filter(|r| m.laws.width(d, *r) > 0.0).map(f32::to_bits).collect::<std::collections::HashSet<_>>().len();
        for (x, z) in [(0, 0), (5, 2), (-3, 11)] {
            let (tile, _) = m.at(x, z);
            assert_eq!(blades(&m.piece(x, z, 1, d)), blades(&m.tiles[tile].levels.iter().rfind(|l| l.0 <= d).unwrap().1), "another number of blades");
        }
        // At 60 m all tiles still show nearly all that they can choose from, and with 0.18 nobody sees rows there, from 8 or 15 m up. With 0.33
        // one does.
        assert!(rows(&new) < 0.22, "rows at {d} m");
        if d >= 90.0 { assert!(rows(&old) > 0.25, "this test does not see rows") }
    }
}
/// Pieces of all sizes hold the same blades with the same ranks at each place, on both sides of the origin, and as the card gets them: with
/// half numbers no two ranks of a tile become one.
#[test]
fn pieces_of_all_sizes_agree() {
    let m = &made().meadow;
    let half = |r: f32| if r <= 0.0 { 0.0 } else { let step = (r.log2().floor().max(-14.0) - 10.0).exp2(); (r / step).round() * step };
    for d in [20.0, 60.0, 150.0] { for (x, z, n) in [(-4, -4, 4), (-8, 0, 4), (-8, -8, 8), (0, -8, 8), (-16, -16, 16), (0, 0, 16)] {
        let all = m.piece(x, z, n, d);
        let middle = |x: i32, z: i32, n: i32| Vec3::new(x as f32 + n as f32 * 0.5, 0.0, z as f32 + n as f32 * 0.5) * TILE;
        let mut at = 0;
        for i in 0..n { for j in 0..n {
            let one = m.piece(x + i, z + j, 1, d);
            for k in 0..one.pos.len() {
                assert_eq!(half(all.rank[at + k].x), half(one.rank[k].x));
                assert!((all.pos[at + k] + middle(x, z, n)).distance(one.pos[k] + middle(x + i, z + j, 1)) < 1e-4);
            }
            at += one.pos.len();
            let count = |f: &dyn Fn(f32) -> f32| one.rank.iter().map(|r| f(r.x).to_bits()).collect::<std::collections::HashSet<_>>().len();
            assert_eq!(count(&|r| r), count(&half));
        } }
        assert!(at > 0 && at == all.pos.len());
    } }
}
/// Up to `OWN` metres a piece shows just what the tiles show, shadows too.
#[test]
fn nobody_sees_a_place_choose_its_own_blades() {
    let m = &made().meadow;
    let (tile, turns) = m.at(3, 5);
    let l = &m.tiles[tile].levels.iter().rfind(|l| l.0 <= 12.0).unwrap().1;
    let b = m.piece(3, 5, 1, 12.0);
    assert!(b.pos.len() == l.pos.len() && b.idx == l.idx);
    let spin = artifactgen::glam::Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
    let mut other = 0;
    for i in 0..b.pos.len() {
        assert!(b.pos[i].distance(spin * l.pos[i]) < 1e-5);
        for d in [12.0, 16.0, 20.0, OWN] {
            assert_eq!(m.laws.width(d, b.rank[i].x), m.laws.width(d, l.rank[i].x));
            let share = m.laws.share(d) * 0.4;
            let shade = |r: f32| ((share - r) / (0.2 * share)).clamp(0.0, 1.0);
            assert_eq!(shade(b.rank[i].x), shade(l.rank[i].x));
        }
        other += (b.rank[i].x != l.rank[i].x) as usize;
    }
    println!("{other} of {} corners have another rank", b.pos.len());
    assert!(other > 100);
}
fn flowers() -> &'static (Made, Meadow) {
    static M: OnceLock<(Made, Meadow)> = OnceLock::new();
    M.get_or_init(|| {
        let l = |species, amount, height, flowers| Layer { amount, plant: CoverParams { species, height, flowers, texture_size: 256, variants: 2, ..Default::default() } };
        let layers = vec![l(Species::Meadow, 0.9, 1.0, 0.5), l(Species::Daisy, 0.5, 2.4, 1.0), l(Species::Dandelion, 0.8, 2.0, 1.0)];
        let covers: Vec<_> = layers.iter().map(|l| Arc::new(generate_cover(&l.plant))).collect();
        let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 64, ..Default::default() });
        let grass = meadow(&params(), &layers[..1], &covers[..1], &soil);
        let meadow = meadow(&params(), &layers, &covers, &soil);
        (Made { layers, covers, soil, meadow }, grass)
    })
}
/// Flowers come on top. They push no grass aside, and the meshes of the grass stay as they are without them.
#[test]
fn flowers_leave_the_grass_alone() {
    let (m, grass) = flowers();
    for (a, b) in m.meadow.tiles.iter().zip(&grass.tiles) {
        let own: Vec<_> = a.plants.iter().filter(|p| p.layer == 0).map(|p| p.pos).collect();
        assert_eq!(own, b.plants.iter().map(|p| p.pos).collect::<Vec<_>>());
        assert!(a.plants.len() > own.len(), "no flowers");
        assert!(b.flowers.is_empty() && !a.flowers.is_empty());
        for ((_, a), (_, b)) in a.levels.iter().zip(&b.levels) {
            assert!(a.rank.iter().all(|r| r.w < 2.0), "a flower among the grass");
            assert!(a.tris() as f32 > 0.7 * b.tris() as f32, "{} triangles of grass instead of {}", a.tris(), b.tris());
        }
    }
}
/// They stand in drifts, each kind in its own, with nothing or single flowers between. Drifts do not come back with the tiles.
#[test]
fn flowers_stand_in_drifts() {
    let m = &flowers().0.meadow;
    let at = |i: usize| Vec2::new((i % 200) as f32 * 0.7 - 70.0, (i / 200) as f32 * 0.7 - 70.0);
    let all = |layer| -> Vec<f32> { (0..40_000).map(|i| m.drift(layer, at(i))).collect() };
    assert!(all(0).iter().all(|d| *d == 1.0), "grass grows everywhere");
    let (a, b) = (all(1), all(2));
    for d in [&a, &b] {
        let bare = d.iter().filter(|d| **d == 0.0).count() as f32 / d.len() as f32;
        let thin = d.iter().filter(|d| **d <= 0.25).count() as f32 / d.len() as f32;
        let full = d.iter().filter(|d| **d > 0.8).count() as f32 / d.len() as f32;
        println!("{bare} bare, {thin} bare or with single flowers, {full} full");
        // Between them stand single flowers, on much of the ground, and some of it has none.
        assert!(thin - bare > 0.3, "{} with single flowers", thin - bare);
        assert!(bare > 0.1 && (0.7..0.98).contains(&thin) && full > 0.01, "{bare} bare, {thin} thin, {full} full");
    }
    assert!(a.iter().zip(&b).any(|(a, b)| *a > 0.8 && *b == 0.0) && a.iter().zip(&b).any(|(a, b)| *b > 0.8 && *a == 0.0));
    let round = REPEAT as f32 * TILE;
    assert!((0..40_000).any(|i| (m.drift(1, at(i)) - m.drift(1, at(i) + round)).abs() > 0.8));
}
/// A piece of flowers holds each plant whose place is in its drift, and no other.
#[test]
fn a_piece_holds_the_flowers_that_stand_there() {
    let m = &flowers().0.meadow;
    let (mut stand, mut not, mut single) = (0, 0, 0);
    for x in -8..8 { for z in -8..8 {
        let (tile, turns) = m.at(x, z);
        let b = m.flowers(x, z, 1, 0.0, |_| 1.0);
        let spin = artifactgen::glam::Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
        let has: std::collections::HashSet<[i32; 2]> = b.root.iter().map(|r| (*r * 1000.0).round().as_ivec2().to_array()).collect();
        let drawn: std::collections::HashSet<u32> = m.tiles[tile].flowers[0].1.owner.iter().map(|o| o.0).collect();
        for (i, q) in m.tiles[tile].plants.iter().enumerate().filter(|q| q.1.layer > 0 && drawn.contains(&(q.0 as u32))) {
            let p = spin * q.pos;
            let world = Vec2::new(x as f32 + 0.5, z as f32 + 0.5) * TILE + Vec2::new(p.x, p.z);
            let up = m.laws.grown(0.0, m.drift(q.layer, world), m.tiles[tile].rank(i)) > 0.0;
            let here = has.contains(&(Vec2::new(p.x, p.z) * 1000.0).round().as_ivec2().to_array());
            assert_eq!(up, here, "plant {i} of tile {x}, {z}");
            if up { stand += 1 } else { not += 1 }
            if up && m.drift(q.layer, world) <= 0.25 { single += 1 }
        }
    } }
    println!("{stand} stand, {single} of them alone, {not} do not");
    assert!(stand > 100 && not > stand * 3 && single > 50, "{stand} stand, {single} of them alone, {not} do not");
    // Joined squares hold the same, and nothing where the meadow is bare.
    let four: usize = (0..4).flat_map(|i| (0..4).map(move |j| (i, j))).map(|(i, j)| m.flowers(4 + i, -8 + j, 1, 12.0, |_| 1.0).tris()).sum();
    assert_eq!(m.flowers(4, -8, 4, 12.0, |_| 1.0).tris(), four);
    assert_eq!(m.flowers(4, -8, 4, 12.0, |_| 0.0).tris(), 0);
}
/// Heads keep about their size. Where one would be smaller than a pixel it stays one, and none is left where the ground takes over.
#[test]
fn heads_do_not_grow_into_blobs() {
    let m = &flowers().0.meadow;
    for d in [5.0, 10.0, 20.0, 40.0, HEADS[1]] { assert!((0.9..1.25).contains(&m.laws.head(d, 0.0)), "{} times as wide at {d} m", m.laws.head(d, 0.0)) }
    assert!(m.laws.head(85.0, 0.0) < 2.5 && m.laws.head(HEADS[2] + 0.1, 0.0) == 0.0);
    // A lighter mesh lacks no head that shows.
    for t in &m.tiles { for (from, b) in &t.flowers[1..] {
        // Heads by plant and rank. The yellow middle of a daisy may go before its petals do, a whole flower may not.
        let heads = |b: &Blades| -> std::collections::HashMap<u32, f32> {
            let mut all = std::collections::HashMap::new();
            let mut from = 0;
            for (plant, to, _) in &b.owner {
                for r in b.rank[from..*to as usize].iter().filter(|r| (r.w % 2.0 - 0.4).abs() < 0.01) { let low = all.entry(*plant).or_insert(r.x); *low = r.x.min(*low) }
                from = *to as usize;
            }
            all
        };
        let kept = heads(b);
        for (plant, rank) in heads(&t.flowers[0].1) { if !kept.contains_key(&plant) { assert_eq!(m.laws.head(from - 0.25, rank), 0.0, "a flower of rank {rank} pops at {from} m") } }
    } }
}
/// From afar the ground has the colour of a deep layer of the leaves, and nothing else. Close by it has dead leaves too, and the way from one to
/// the other has no step. What leaves take from each other is part of that colour, so far off no occlusion comes on top.
#[test]
fn far_ground_is_a_deep_layer_of_the_leaves() {
    let lin = |x: u8| { let x = x as f32 / 255.0; if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) } };
    for m in [&made().meadow, &flowers().0.meadow] { for t in &m.above {
        let mean = |mip: &[u8], f: &dyn Fn(u8) -> f32| [0, 1, 2].map(|c| mip.chunks_exact(4).map(|p| f(p[c])).sum::<f32>() / (mip.len() / 4) as f32);
        let near = mean(&t.albedo.mips[0], &lin);
        let sky = mean(&t.orm.mips[0], &|x| x as f32 / 255.0)[0];
        assert!((0.3..0.95).contains(&sky), "{sky} of the sky reaches the ground");
        let field = deep_layer(m.far.color, m.far.through).to_array();
        assert!((m.ground - Vec3::from_array(field)).abs().max_element() < 1e-6);
        let mut before = near;
        for (k, mip) in t.albedo.mips.iter().enumerate() {
            let now = mean(mip, &lin);
            for c in 0..3 {
                assert!((now[c] - before[c]).abs() < 0.01, "a step at picture {k}: {before:?}, {now:?}");
                if k >= 5 { assert!((now[c] - field[c]).abs() < 0.003, "picture {k}: {now:?} and not {field:?}") }
            }
            before = now;
        }
        assert!((0..3).all(|c| near[c].max(field[c]) < m.far.color[c]), "{near:?} is more than the leaves leave over, {:?}", m.far.color);
        let mut last = sky - 0.01;
        for mip in &t.orm.mips { let now = mean(mip, &|x| x as f32 / 255.0)[0]; assert!(now >= last - 0.01); last = now }
        assert!(last > 0.99);
    } }
}
/// In a thin meadow, and at the edge of a drift, a flower in a piece grows just as the plant itself does close to the eye.
#[test]
fn flowers_of_a_piece_grow_as_the_plants_do() {
    let m = &flowers().0.meadow;
    let mut partly = 0;
    for density in [0.15, 0.4, 0.5, 0.75, 1.0] { for x in -6..6 { for z in -6..6 {
        let (tile, turns) = m.at(x, z);
        let b = m.flowers(x, z, 1, 0.0, |_| density);
        let spin = artifactgen::glam::Quat::from_rotation_y(turns as f32 * std::f32::consts::FRAC_PI_2);
        let mut there = std::collections::HashMap::new();
        for (r, k) in b.root.iter().zip(&b.rank) { there.insert((*r * 1000.0).round().as_ivec2().to_array(), k.y); }
        let drawn: std::collections::HashSet<u32> = m.tiles[tile].flowers[0].1.owner.iter().map(|o| o.0).collect();
        for (i, q) in m.tiles[tile].plants.iter().enumerate().filter(|q| drawn.contains(&(q.0 as u32))) {
            let p = spin * q.pos;
            let world = Vec2::new(x as f32 + 0.5, z as f32 + 0.5) * TILE + Vec2::new(p.x, p.z);
            let plant = m.laws.grown(0.0, density * m.drift(q.layer, world), m.tiles[tile].rank(i));
            let blade = there.get(&(Vec2::new(p.x, p.z) * 1000.0).round().as_ivec2().to_array()).map_or(0.0, |rank| m.laws.grown(0.0, density, *rank));
            assert!((plant - blade).abs() < 2e-3, "plant {plant}, its blades {blade}, density {density}");
            if plant > 0.01 && plant < 0.99 { partly += 1 }
        }
    } } }
    assert!(partly > 100, "only {partly} plants at an edge");
}
/// A meadow that ends after a few metres has the same flowers.
#[test]
fn a_short_meadow_has_flowers_too() {
    let layer = |species, height| Layer { amount: 1.0, plant: CoverParams { species, height, flowers: 1.0, texture_size: 256, variants: 2, ..Default::default() } };
    let layers = [layer(Species::Daisy, 2.4), layer(Species::Dandelion, 1.6)];
    let covers: Vec<_> = layers.iter().map(|l| Arc::new(generate_cover(&l.plant))).collect();
    let soil = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 32, ..Default::default() });
    let [short, long] = [(2.0, 4.0), (212.0, 400.0)].map(|fade| meadow(&MeadowParams { variants: 2, fade, ..Default::default() }, &layers, &covers, &soil));
    assert!(short.has_drifts() && long.has_drifts());
    for k in 0..2 { assert!(short.bloom[k] > 0.0 && (short.bloom[k] / long.bloom[k] - 1.0).abs() < 0.02, "{:?} and {:?}", short.bloom, long.bloom) }
}
/// The colour of a deep layer against leaves stacked in numbers: ten thousand thin layers, each with a leaf on one part in a hundred.
#[test]
fn a_deep_layer_is_many_leaves() {
    const PART: f32 = 0.01;
    for through in [0.0, 0.3, 0.5, 0.7] {
        let mut last = 0.0;
        for w in [0.0, 0.02, 0.1, 0.3, 0.6, 0.9, 0.99] {
            let (r, t) = ((w * (1.0 - through) * PART) as f64, (1.0 - PART + w * through * PART) as f64);
            let mut stack = 0f64;
            for _ in 0..10_000 { stack = r + t * t * stack / (1.0 - r * stack) }
            let deep = deep_layer(Vec3::splat(w), through).x;
            assert!((deep as f64 - stack).abs() < 0.004, "leaf {w}, {through} through: {deep} and not {stack}");
            // Light that a leaf lets through comes back in part from the leaves below. So the limit is all that a leaf does not swallow.
            assert!(deep <= w + 1e-6 && deep >= last, "more light than a leaf leaves over");
            last = deep;
        }
        assert_eq!(deep_layer(Vec3::ZERO, through), Vec3::ZERO);
        assert!((deep_layer(Vec3::ONE, through).x - 1.0).abs() < 1e-3, "nothing takes light from white leaves");
    }
    // Half and half is the known formula.
    let g = (1.0f32 - 0.2).sqrt();
    assert!((deep_layer(Vec3::splat(0.2), 0.5).x - (1.0 - g) / (1.0 + g)).abs() < 1e-5);
    // Green leaves make a purer green.
    let leaf = Vec3::new(0.10, 0.19, 0.04);
    let deep = deep_layer(leaf, 0.3);
    assert!(deep.y / deep.x > leaf.y / leaf.x && deep.y / deep.z > leaf.y / leaf.z);
}
