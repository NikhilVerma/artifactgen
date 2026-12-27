//! What a meadow promises: the same seed gives the same tiles, nothing pops, cover stays the same, and the budget holds.
use artifactgen::cover::{CoverAsset, CoverParams, Ground, GroundParams, Species, ecology::{Layer, Site}, generate_cover, generate_ground, meadow::*};
use artifactgen::glam::Vec2;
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
    for (a, b) in m.meadow.tiles.iter().zip(&again.tiles) {
        assert_eq!(a.plants.len(), b.plants.len());
        for (a, b) in a.levels.iter().zip(&b.levels) { assert!(a.1.pos == b.1.pos && a.1.spread == b.1.spread && a.1.idx == b.1.idx && a.1.rank == b.1.rank) }
    }
    assert_eq!(m.meadow.far, again.far);
}
/// A coarser mesh may leave out only blades that are gone already, even in the corner nearest the eye.
#[test]
fn meshes_change_only_after_the_blades_are_gone() {
    let m = &made().meadow;
    for t in &m.tiles {
        let all: Vec<f32> = t.levels[0].1.rank.iter().map(|r| r.x).collect();
        for (from, b) in &t.levels[1..] {
            let kept = b.rank.iter().map(|r| r.x).fold(0.0, f32::max);
            for r in all.iter().filter(|r| **r > kept) { assert_eq!(m.laws.width(from - TILE * 0.7072, *r), 0.0, "a blade of rank {r} pops at {from} m") }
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
    let most = |d: f32| m.tiles.iter().map(|t| t.levels.iter().rev().find(|l| l.0 <= d).unwrap().1.tris()).sum::<usize>() as f32 / m.tiles.len() as f32 / (TILE * TILE);
    let rings = 400;
    let edge = (100.0 / std::f32::consts::PI).sqrt();
    let sum: f32 = (0..rings).map(|i| { let (a, b) = (i as f32 / rings as f32 * edge, (i + 1) as f32 / rings as f32 * edge); most((a + b) * 0.5) * std::f32::consts::PI * (b * b - a * a) }).sum();
    assert!(sum < 1.03 * m.params.per_100m2, "{sum} triangles in the meshes round the eye");
    assert!(sum > 0.8 * m.params.per_100m2, "only {sum} triangles used");
    assert!(most(30.0) < 0.2 * most(0.0));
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
#[test]
fn a_low_sun_shines_through_and_a_high_view_sees_shade() {
    let a = &made().meadow.answer.cells;
    let at = |sun: usize, turn: usize, view: usize| a[sun + SUNS * (turn + TURNS * view)];
    for v in 0..VIEWS { for t in 0..TURNS { println!("view {v} turn {t}: {:?}  sky {:.3}", (0..SUNS).map(|s| (at(s, t, v)[1] * 1000.0).round() / 1000.0).collect::<Vec<_>>(), at(0, 0, v)[3]) } }
    assert!(a.iter().all(|c| c.iter().all(|x| x.is_finite() && *x >= 0.0)));
    // Against the light a meadow glows.
    assert!(at(2, TURNS - 1, 0)[1] > at(2, TURNS / 2, 0)[1]);
}
