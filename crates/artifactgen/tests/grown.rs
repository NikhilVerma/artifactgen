//! Walls, timber, snow, trees and climbers: sound meshes, the asked size, the asked cost, and the same bytes every time.
use artifactgen::MeshData;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
use artifactgen::tree::*;

fn clean(m: &MeshData, what: &str) {
    let n = m.pos.len();
    assert!(m.tris() > 0 && m.nrm.len() == n && m.uv.len() == n && m.tan.len() == n, "{what}: uneven");
    assert!(m.idx.iter().all(|i| (*i as usize) < n), "{what}: index out of range");
    for i in 0..n {
        assert!(m.pos[i].is_finite() && m.uv[i].is_finite() && (m.nrm[i].length() - 1.0).abs() < 0.02 && (m.tan[i].truncate().length() - 1.0).abs() < 0.02, "{what}: bad corner {i}: {} {} {}", m.pos[i], m.nrm[i], m.tan[i]);
    }
}
fn wall(style: Style, broken: f32) -> WallParams {
    WallParams { size: Vec3::new(2.0, 1.6, 0.4), masonry: Masonry::of(style, RockKind::Limestone), broken, texture_size: 256, triangles: 12_000, lods: 4, ..Default::default() }
}
#[test]
fn walls_are_sealed_and_get_lighter() {
    for (style, broken) in [(Style::Cut, 0.0), (Style::Brick, 0.5), (Style::Slates, 0.4)] {
        let p = WallParams { battlements: broken == 0.0, arch: (broken == 0.0).then_some(Vec2::new(0.7, 1.0)), ..wall(style, broken) };
        let w = generate_wall(&p);
        assert_eq!(w.lods.len(), 4);
        for l in &w.lods {
            clean(&l.mesh, "wall");
            assert_eq!(l.mesh.open_edges(), 0, "{style:?}");
        }
        assert!(w.lods.windows(2).all(|l| l[1].mesh.tris() * 2 < l[0].mesh.tris()), "{style:?}: {:?}", w.lods.iter().map(|l| l.mesh.tris()).collect::<Vec<_>>());
        let (lo, hi) = w.lods[0].mesh.bounds();
        assert!((hi.y - 1.6).abs() < 0.12 && lo.y.abs() < 0.02 && (hi.x - lo.x - 2.0).abs() < 0.3, "{lo} {hi}");
    }
    let b = fallen_blocks(&wall(Style::Cut, 0.5), 3);
    assert!(b.iter().all(|b| b.lods[0].mesh.open_edges() == 0 && b.lods[0].mesh.bounds().0.y.abs() < 0.02));
}
/// A whole wall never changes for its seed: these numbers come from before walls learned to come down stone by stone.
#[test]
fn whole_walls_stay_as_they_were() {
    for (style, seed, tris, mean) in [
        (Style::Rubble, 1, 12000, Vec3::new(1.0286698, 0.86088276, -0.0008116723)),
        (Style::Rubble, 2, 12000, Vec3::new(0.9928517, 0.8959175, 0.00013761043)),
        (Style::Cut, 1, 12000, Vec3::new(1.0133544, 0.850612, -0.00036831739)),
        (Style::Cut, 2, 12000, Vec3::new(0.9884877, 0.83711284, -0.000059477054)),
        (Style::Brick, 1, 12000, Vec3::new(1.0080668, 0.8080673, 0.003269519)),
        (Style::Brick, 2, 12000, Vec3::new(1.0128579, 0.82875276, 0.0025585906)),
    ] {
        let fancy = seed == 2;
        let w = generate_wall(&WallParams { battlements: fancy, arch: fancy.then_some(Vec2::new(0.7, 1.0)), seed, ..wall(style, 0.0) });
        let m = &w.lods[0].mesh;
        let now = m.pos.iter().sum::<Vec3>() / m.pos.len() as f32;
        // Room for the last digit of another machine's sine, and no more.
        assert!(m.tris().abs_diff(tris) < 20 && now.distance(mean) < 1e-3, "{style:?} {seed}: {} {now}", m.tris());
    }
}
/// The break is no staircase: coming from the open end in steps of 45 cm, nobody gets to the top.
#[test]
fn nobody_walks_up_a_ruin() {
    for seed in 1..=4 {
        let p = WallParams { size: Vec3::new(4.0, 2.6, 0.6), broken: 0.6, seed, texture_size: 64, triangles: 20_000, lods: 1, ..Default::default() };
        let w = generate_wall(&p);
        let m = &w.lods[0].mesh;
        assert_eq!(m.open_edges(), 0);
        let mut line = [0f32; 80];
        for v in &m.pos { let k = ((v.x / 0.05) as usize).min(79); line[k] = line[k].max(v.y) }
        let climb = line.iter().rev().fold((0f32, true), |(y, on), t| if on && *t - y <= 0.45 { (y.max(*t), true) } else { (y, false) }).0;
        assert!(climb < 1.6 && line[0] > 2.4, "seed {seed}: climbed to {climb} of {}", line[0]);
    }
}
#[test]
fn fallen_stones_lie_at_the_foot() {
    for (style, broken) in [(Style::Cut, 0.5), (Style::Brick, 0.5), (Style::Rubble, 0.3), (Style::Cut, 0.0)] {
        let p = wall(style, broken);
        let all = fallen(&p, 4);
        assert_eq!(all.iter().filter(|f| f.0 == "block").count(), 4);
        for (name, b, at) in &all {
            for l in &b.lods { clean(&l.mesh, name); assert_eq!(l.mesh.open_edges(), 0, "{name}") }
            let (lo, hi) = b.lods[0].mesh.bounds();
            assert!(lo.y + at.y < 0.35 && hi.y + at.y > 0.0 && hi.y + at.y < 0.9, "{style:?} {name}: {lo} {hi} at {at}");
        }
        let again = fallen(&p, 4);
        assert!(all.iter().zip(&again).all(|(a, b)| a.2 == b.2 && a.1.lods[0].mesh.pos == b.1.lods[0].mesh.pos));
    }
    assert!(fallen(&wall(Style::Cut, 0.5), 0).is_empty());
}
#[test]
fn timber_fills_its_box() {
    for (cut, size) in [(Cut::Sawn, Vec3::new(1.5, 0.16, 0.14)), (Cut::Sawn, Vec3::new(0.2, 0.03, 1.2)), (Cut::Round, Vec3::new(0.2, 2.0, 0.2)), (Cut::Pointed, Vec3::new(0.2, 2.0, 0.2))] {
        let whole = generate_timber(&Timber { texture_size: 256, ..Timber::fit(cut, size, 3) });
        let (lo, hi) = whole.lods[0].mesh.bounds();
        assert!(((hi - lo) - size).abs().max_element() < 0.12 * size.min_element() + 0.012, "{cut:?}: {} for {size}", hi - lo);
        let snapped = generate_timber(&Timber { texture_size: 256, broken: [0.0, 1.5], ..Timber::fit(cut, size, 3) });
        for l in whole.lods.iter().chain(&snapped.lods) { clean(&l.mesh, "timber") }
    }
}
fn table() -> MeshData {
    let mut m = MeshData::default();
    for (c, s) in [(Vec3::new(0.0, 1.0, 0.0), Vec3::new(1.4, 0.1, 1.0)), (Vec3::new(0.0, 0.5, 0.0), Vec3::new(0.3, 1.0, 0.3))] {
        let q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
        let b = m.pos.len() as u32;
        m.pos.extend((0..8).map(|i: u32| c + s * (Vec3::new((i & 1) as f32, (i >> 1 & 1) as f32, (i >> 2) as f32) - 0.5)));
        m.idx.extend(q.iter().flat_map(|q| [q[0], q[1], q[2], q[0], q[2], q[3]]).map(|i| i + b));
    }
    m
}
#[test]
fn snow_lies_on_top_only() {
    let s = Snow { depth: 0.1, ..Default::default() };
    let cap = s.settle(&table());
    clean(&cap, "cap");
    // Nothing under the table, and no thicker than asked, give or take its lumps.
    assert!(cap.pos.iter().all(|p| p.y > 1.03 && p.y < 1.25), "{:?}", cap.bounds());
    let d = s.drift(&table(), 0.0, 0.8);
    clean(&d, "drift");
    let rim = d.pos.iter().filter(|p| p.x.hypot(p.z) > 1.1).map(|p| p.y).fold(0.0, f32::max);
    assert!(rim < 0.03, "the drift ends {rim} m high");
    clean(&icicles(&[Vec3::Y, Vec3::new(1.0, 1.0, 0.0)], 0.3, 0.5, 1), "icicles");
}
#[test]
fn trees_get_light_enough_for_the_distance() {
    for kind in TreeKind::ALL {
        for dead in [false, true] {
            let p = TreeParams { texture_size: 256, ..TreeParams::fit(kind, 9.0, 4) };
            let p = if dead { p.dead() } else { p };
            let t = generate_tree(&p);
            for l in &t.lods {
                clean(&l.wood, "wood");
                if !dead { clean(&l.leaves, "leaves") }
                let top = l.wood.bounds().1.y;
                assert!(top > 5.0 && top < 11.0, "{kind:?} is {top} m tall");
            }
            clean(&t.far.mesh, "far");
            assert!(t.far.mesh.tris() < 200 && t.lods[2].wood.tris() + t.lods[2].leaves.tris() < 4000);
            assert!(t.leaves.is_some() != dead);
            let again = generate_tree(&p);
            assert!(again.lods[0].wood.pos == t.lods[0].wood.pos && again.far.tex.albedo.mips == t.far.tex.albedo.mips);
        }
    }
}
#[test]
fn ivy_stays_on_its_wall_and_in_its_budget() {
    let wall = table();
    let i = Ivy { metres: 12.0, triangles: 5000, ..Default::default() }.climb(&wall, Vec3::new(0.4, 0.1, 0.0), 256);
    clean(&i.stems, "stems");
    clean(&i.leaves.mesh, "ivy");
    assert!(i.stems.tris() + i.leaves.mesh.tris() < 5600);
    let (lo, hi) = i.leaves.mesh.bounds();
    assert!(lo.cmpgt(Vec3::new(-0.95, -0.2, -0.75)).all() && hi.cmplt(Vec3::new(0.95, 1.3, 0.75)).all(), "{lo} {hi}");
}
#[test]
fn hedges_and_reeds_keep_to_their_box() {
    let h = Hedge { triangles: 6000, texture_size: 256, ..Hedge::fit(Vec3::new(1.5, 1.0, 0.6), 2) }.grow();
    clean(&h.mesh, "hedge");
    let (lo, hi) = h.mesh.bounds();
    assert!(h.mesh.tris() <= 6000 && (hi - lo - Vec3::new(1.5, 1.0, 0.6)).abs().max_element() < 1e-3, "{}", hi - lo);
    let r = Reeds { triangles: 4000, texture_size: 256, ..Default::default() }.grow();
    clean(&r.mesh, "reeds");
    assert!(r.mesh.tris() < 5000);
    clean(&hanging_moss(&[Vec3::Y * 2.0, Vec3::new(1.0, 2.0, 0.0)], 0.4, 1.0, 1, 256).mesh, "beard");
}
/// Share of the area that looks away from the direction its own corners shade with. It would show as black specks.
fn folded(m: &MeshData) -> f32 {
    let (mut bad, mut all) = (0.0, 0.0);
    for t in m.idx.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]);
        let n = (b - a).cross(c - a);
        all += n.length();
        if n.normalize_or_zero().dot(m.nrm[t[0] as usize] + m.nrm[t[1] as usize] + m.nrm[t[2] as usize]) < -0.1 { bad += n.length() }
    }
    bad / all
}
#[test]
fn roof_edges_have_no_holes() {
    for cover in Cover::ALL {
        for (i, l) in Roof::of(cover).eave(1.2, 1, 256, 20_000).lods.iter().enumerate() {
            clean(&l.mesh, "eave");
            assert_eq!(l.mesh.open_edges(), 0, "{cover:?}");
            assert!(folded(&l.mesh) < [0.0005, 0.002, 0.01][i], "{cover:?} level {i}: {}", folded(&l.mesh));
        }
    }
}
#[test]
fn loose_limbs_fit_the_trunk() {
    let f = root_flare(0.8, 1.4, 3);
    clean(&f, "roots");
    let (lo, hi) = f.bounds();
    let far = f.pos.iter().map(|p| p.x.hypot(p.z)).fold(0.0, f32::max);
    assert!(lo.y < 0.0 && hi.y > 0.4 && hi.y < 1.4 && far > 0.9 && far < 1.5, "{lo} {hi} {far}");
    let b = broken_limb(0.2, 0.9, 3);
    clean(&b, "limb");
    let (lo, hi) = b.bounds();
    assert!(lo.z.abs() < 0.08 && hi.z > 0.7 && hi.z < 1.4 && (hi.x - lo.x) < 0.7, "{lo} {hi}");
    assert!(folded(&f) < 0.02 && folded(&b) < 0.02, "{} {}", folded(&f), folded(&b));
}
