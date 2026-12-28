//! Walls, timber, snow, trees and climbers: sound meshes, the asked size, the asked cost, and the same bytes every time.
use artifactgen::MeshData;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
use artifactgen::thing::*;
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
/// One number for every byte of a wall: corners, triangles and textures of all levels.
fn print(w: &Piece) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    let mut eat = |b: &[u8]| for x in b { h = (h ^ *x as u64).wrapping_mul(0x100000001b3) };
    for l in &w.lods {
        for v in &l.mesh.pos { v.to_array().iter().for_each(|f| eat(&f.to_le_bytes())) }
        for i in &l.mesh.idx { eat(&i.to_le_bytes()) }
        for t in [&l.tex.albedo, &l.tex.normal, &l.tex.orm, &l.mask] { t.mips.iter().for_each(|m| eat(m)) }
    }
    h
}
/// The same for all but the colour: shape, normals, occlusion, roughness and mask of every level.
fn calm(w: &Piece) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    let mut eat = |b: &[u8]| for x in b { h = (h ^ *x as u64).wrapping_mul(0x100000001b3) };
    for l in &w.lods {
        for v in &l.mesh.pos { v.to_array().iter().for_each(|f| eat(&f.to_le_bytes())) }
        for i in &l.mesh.idx { eat(&i.to_le_bytes()) }
        for t in [&l.tex.normal, &l.tex.orm, &l.mask] { t.mips.iter().for_each(|m| eat(m)) }
    }
    h
}
/// The same, for every byte of every level. Only where the numbers were taken, since another machine rounds sines its own way.
/// First the shape of walls as they come. Then all of it, colours too, without moss and with stones as mixed as `vary: 1.0` has them.
/// Last all of it as walls come today, with their moss and calm stones.
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
#[test]
fn whole_walls_stay_byte_for_byte() {
    use rayon::prelude::*;
    // Plain, with battlements, with an arch, with both.
    let was: [(Style, [[u64; 3]; 4]); 5] = [
        (Style::Rubble, [[0x300ee254fbec0339, 0x109993be125885ee, 0x4999ab04b2d916df], [0x88d68d92911eb045, 0xa4f65b6c4a54fc60, 0x536e9efab86cc031], [0x297c2cb941e24dfe, 0x103622bb6d1acc6d, 0x2e2fd7a51fe03a9a], [0xe3a2c90fde59e5ad, 0x8d1e96cbdd207cb5, 0x9b2fc31d06ee6f88]]),
        (Style::Slates, [[0x7912d95c3cee2a93, 0xef82d968a9d2411b, 0xf8bb26ed855686ed], [0x7dca30ae0e6e1901, 0x37ab67508cea506c, 0xf8c7c57a9bf52d64], [0xab7976640948828f, 0x3cff28a40c778a9d, 0x8e0e1aa550868e41], [0xec3a1deffe592426, 0x6ff01261a5563edd, 0x603ea7e1e454a72e]]),
        (Style::Cut, [[0x4554cff3be458d12, 0xaa2722bf1b203ed0, 0xd8e5362982498ed4], [0xce8bf1a3bfba8553, 0x14d8606bd0cf5a7f, 0x843df58900166813], [0xe6e14176675a84a6, 0x83e4e1bd19bfcf16, 0xdb441b7a2e9e8b5e], [0x72832786691435c9, 0x175ccbcb53188c96, 0x02a88fdf2c5b8d9f]]),
        (Style::Ashlar, [[0xd2f3e56e1c9407f3, 0x029b892e5035e4a0, 0x17bbc2bc802aa68b], [0x98a5f61375298824, 0xc869df0bc217de2f, 0xc8ab4037e17e69af], [0x5724ed6c3f1033d1, 0x100d2c41aa806bf7, 0x1da20aaf742f7954], [0x64a1deca0ace8ee4, 0x7653d232dbe8f9ad, 0x6aaf8586f4abfa9c]]),
        (Style::Brick, [[0x9d06d13c4296969f, 0xd6d4a718d238273a, 0x476658910dcb2b35], [0xa14df33682e64e20, 0x887d6c3d61431ac0, 0xda29212ebdfb3004], [0x09510e505d6295aa, 0xa5ca9a5713e1f0f8, 0xf633035fc798b7a7], [0xadf9b1e8005b4171, 0xe010d364d0022688, 0x32b90ba5dd55eddf]]),
    ];
    // All but the colour of walls as they come today.
    let calms: [(Style, [u64; 4]); 5] = [
        (Style::Rubble, [0xcd49b8a619672f5a, 0x6f87ed739b139189, 0x74ed45820f6bd489, 0x79412c524f59728c]),
        (Style::Slates, [0xe9f79e4b89ebc74a, 0x1d072a325c79db80, 0xf54e71dacebb69db, 0xe6e42c3bbcfa0ec5]),
        (Style::Cut, [0xd74bb79c652b1029, 0x2783a12f83a10e46, 0x3dc2694ba6dd0e5d, 0x18b2234d3b3f90b0]),
        (Style::Ashlar, [0xeea31255cc2d1fe3, 0xe2b882a84dc1ead2, 0xd8ef7099871a3d05, 0x569f040fd499a48c]),
        (Style::Brick, [0xfb7b2defc4ea599d, 0x6ec51a6e79c01599, 0x991eefb30c2ff7ad, 0xe2d485bdf027cb92]),
    ];
    was.into_par_iter().for_each(|(style, was)| {
        for (k, was) in was.into_iter().enumerate() {
            let p = WallParams { size: Vec3::new(1.6, 1.4, 0.4), masonry: Masonry::of(style, RockKind::Limestone), battlements: k & 1 > 0, arch: (k & 2 > 0).then_some(Vec2::new(0.6, 0.8)), seed: 1 + k as u32, texture_size: 128, triangles: 8_000, ..Default::default() };
            let now = generate_wall(&p);
            let shape = now.lods.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, l| {
                let m = &l.mesh;
                let v = m.pos.iter().chain(&m.nrm).flat_map(|v| v.to_array()).chain(m.uv.iter().flat_map(|v| v.to_array())).map(f32::to_bits);
                v.chain(m.idx.iter().copied()).fold(h, |h, v| (h ^ v as u64).wrapping_mul(0x100_0000_01b3))
            });
            let old = generate_wall(&WallParams { masonry: Masonry { vary: 1.0, ..p.masonry.clone() }, growth: artifactgen::skin::Growth { moss: 0.0, ..p.growth.clone() }, ..p });
            // Asked first, so a change of colour alone can't hide a change of shape.
            assert_eq!(calm(&now), calms.iter().find(|c| c.0 == style).unwrap().1[k], "{style:?} {k}: more than the colour changed");
            assert_eq!([shape, print(&old), print(&now)], was, "{style:?} {k}");
        }
    });
}
/// How high someone gets who walks up the outline from the open end. A foot needs 20 cm that are about level, and the next step is at
/// most 45 cm up and 60 cm on. Only what lies in front of `from` counts.
fn climb(m: &MeshData, long: f32, from: f32) -> f32 {
    const C: f32 = 0.05;
    let n = (long / C) as usize;
    let mut top = vec![0f32; n];
    for t in m.idx.chunks(3) {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]);
        let k = ((b - a).length().max((c - a).length()).max((c - b).length()) / (C * 0.5)).ceil().max(1.0) as usize;
        for (i, j) in (0..=k).flat_map(|i| (0..=k - i).map(move |j| (i, j))) {
            let v = a + (b - a) * (i as f32 / k as f32) + (c - a) * (j as f32 / k as f32);
            let x = ((v.x / C).max(0.0) as usize).min(n - 1);
            if v.z >= from { top[x] = top[x].max(v.y) }
        }
    }
    let (mut y, mut foot) = (0f32, n);
    for x in (0..=n - 4).rev() {
        let (lo, hi) = top[x..x + 4].iter().fold((f32::MAX, 0f32), |a, v| (a.0.min(*v), a.1.max(*v)));
        if hi - lo < 0.12 && hi - y < 0.45 && foot - x <= 12 { (y, foot) = (y.max(hi), x) }
    }
    y
}
/// The line of the break is no staircase, neither of the whole wall nor of its front alone.
/// Someone who may also cross the core and the back can still scramble up some seeds, as on a real ruin.
#[test]
fn nobody_walks_up_the_outline() {
    use rayon::prelude::*;
    (1..=12).into_par_iter().for_each(|seed| {
        let p = WallParams { size: Vec3::new(4.0, 2.6, 0.6), broken: 0.6, seed, texture_size: 64, triangles: 20_000, lods: 1, ..Default::default() };
        let w = generate_wall(&p);
        let m = &w.lods[0].mesh;
        assert_eq!(m.open_edges(), 0);
        let (c, top) = (climb(m, 4.0, -9.0).max(climb(m, 4.0, 0.2)), m.bounds().1.y);
        assert!(c < 1.9 && top > 2.4, "seed {seed}: climbed to {c} of {top}");
        println!("seed {seed}: climbed to {c:.1}");
    });
}
/// When the crown of an arch falls, both piers stay, near and far.
#[test]
fn both_piers_of_a_fallen_arch_stand() {
    let p = WallParams { size: Vec3::new(3.2, 2.0, 0.4), arch: Some(Vec2::new(1.0, 1.4)), broken: 0.9, texture_size: 64, triangles: 8_000, ..Default::default() };
    let mut split = 0;
    for seed in 1..=6 {
        let w = generate_wall(&WallParams { seed, ..p.clone() });
        let gap = |m: &MeshData| !m.pos.iter().any(|v| v.x > 1.45 && v.x < 1.75);
        if !gap(&w.lods[0].mesh) { continue }
        split += 1;
        for l in &w.lods { assert!(l.mesh.pos.iter().any(|v| v.x > 2.15) && l.mesh.pos.iter().any(|v| v.x < 1.05), "seed {seed} lost a pier") }
    }
    assert!(split > 0, "no seed broke the arch, so this proves nothing");
}
#[test]
fn odd_sizes_do_not_crash() {
    for (size, broken) in [(Vec3::new(0.009, 0.009, 0.03), 1.0), (Vec3::new(0.007, 0.5, 0.2), 0.5), (Vec3::new(1.0, 0.7, 0.2), 0.0), (Vec3::new(30.0, 0.3, 0.2), 0.9)] {
        let mut b = Built { rubble: 2, wall: WallParams { size, broken, battlements: size.x == 1.0, arch: (size.x == 1.0).then_some(Vec2::new(0.6, 0.5)), texture_size: 64, triangles: 2_000, lods: 2, ..Default::default() }, ..Default::default() };
        Thing::Wall(b.clone()).bake();
        b.wall.masonry.block.y = 0.05;
        Thing::Wall(b).bake();
    }
}
#[test]
fn fallen_stones_lie_at_the_foot() {
    for (style, broken) in [(Style::Cut, 0.5), (Style::Brick, 0.5), (Style::Rubble, 0.3), (Style::Cut, 0.0)] {
        let p = wall(style, broken);
        let all = fallen(&p, 4);
        let names: Vec<_> = all.iter().map(|f| f.0).collect();
        assert_eq!(names, if broken > 0.0 { vec!["block", "block", "block", "block", "chips", "heap"] } else { vec!["block", "block", "block", "block", "chips"] }, "{style:?}");
        let heap: Vec<Vec3> = all.iter().filter(|f| f.0 == "heap").flat_map(|f| f.1.lods[0].mesh.pos.clone()).collect();
        for (name, b, at) in &all {
            for l in &b.lods { clean(&l.mesh, name); assert_eq!(l.mesh.open_edges(), 0, "{name}") }
            let (lo, hi) = b.lods[0].mesh.bounds();
            assert!(hi.y + at.y > 0.0 && hi.y + at.y < 0.9, "{style:?} {name}: {lo} {hi} at {at}");
            // Nothing hovers: it reaches down to the heap, or to the ground where there is none.
            let under = heap.iter().filter(|v| v.x - at.x < hi.x && v.x - at.x > lo.x && v.z - at.z < hi.z && v.z - at.z > lo.z).map(|v| v.y).fold(0.0, f32::max);
            assert!(name != &"block" || lo.y + at.y < under + 0.005, "{style:?} hovers {} over {under}", lo.y + at.y);
        }
        let again = fallen(&p, 4);
        assert!(all.len() == again.len() && all.iter().zip(&again).all(|(a, b)| a.2 == b.2 && a.1.lods[0].mesh.pos == b.1.lods[0].mesh.pos));
    }
    assert!(fallen(&wall(Style::Cut, 0.5), 0).is_empty());
}
/// No fallen block stands on its narrow side like a gravestone: the way it is thinnest points up, give or take the slope it lies on.
#[test]
fn fallen_blocks_lie_on_a_broad_face() {
    use rayon::prelude::*;
    let ways: Vec<Vec3> = (0..600).map(|i| { let (y, a) = ((i as f32 + 0.5) / 600.0, i as f32 * 2.399963); let r = (1.0 - y * y).sqrt(); Vec3::new(r * a.cos(), y, r * a.sin()) }).collect();
    let runs: Vec<(Style, u32)> = Style::ALL.into_iter().flat_map(|s| (1..=12).map(move |k| (s, k))).collect();
    let bad: Vec<String> = runs.into_par_iter().flat_map_iter(|(style, seed)| {
        let p = WallParams { size: Vec3::new(4.0, 2.6, 0.6), broken: 0.6, seed, texture_size: 64, triangles: 4_000, lods: 1, ..wall(style, 0.6) };
        let ways = &ways;
        fallen(&p, 8).into_iter().filter(|f| f.0 == "block").filter_map(move |(_, b, at)| {
            let m = &b.lods[0].mesh;
            let thick = |d: &Vec3| { let (lo, hi) = m.pos.iter().map(|v| v.dot(*d)).fold((f32::MAX, f32::MIN), |a, v| (a.0.min(v), a.1.max(v))); hi - lo };
            let least = ways.iter().map(thick).fold(f32::MAX, f32::min);
            let up = ways.iter().filter(|d| d.y > 0.80).map(thick).fold(f32::MAX, f32::min);
            (up > least * 1.25).then(|| format!("{style:?} {seed}: {up:.2} m high and only {least:.2} thick, at {at:.2}"))
        }).collect::<Vec<_>>()
    }).collect();
    assert!(bad.is_empty(), "{} of 480 stand upright:\n{}", bad.len(), bad.join("\n"));
}
/// Chips and the heap are gone where the farthest level of the wall begins.
#[test]
fn small_debris_ends_far_away() {
    let b = Thing::Wall(Built { rubble: 4, wall: wall(Style::Cut, 0.5), ..Default::default() }).bake();
    let end = |n: &str| b.parts.iter().find(|p| p.name == n).unwrap().levels.last().unwrap().until;
    let w = &b.parts[0].levels;
    assert_eq!([end("chips"), end("heap")], [w[w.len() - 2].until; 2]);
    assert!(end("wall") > 1e4 && end("block0") > 1e4);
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
fn tree_guard_pine_strips_close_without_sliding() {
    for height in [3., 9., 25.] {
        let tree = generate_tree(&TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Pine, height, 4) });
        for lod in &tree.lods {
            let m = &lod.wood;
            for tri in m.idx.chunks_exact(3) {
                let strip = |i: u32| [26., 42., 58.].partition_point(|&u| u <= m.uv[i as usize].x * 64.);
                assert!(tri.iter().all(|&i| strip(i) == strip(tri[0])), "triangle crosses bark strips at {height} m");
            }
        }
        // At either end of each wrap the two texels under a linear sampler
        // must be the same, including the gutter on the far side.
        for map in [&tree.bark.tex.albedo, &tree.bark.tex.normal, &tree.bark.tex.orm, &tree.bark.mask] {
            let n = map.size as usize;
            for row in map.mips[0].chunks_exact(n * 4) {
                for (strip, width) in [(1, 24), (27, 14), (43, 14), (59, 4)] {
                    let a = (strip * n / 64 - 1) * 4;
                    let b = a + width * n / 64 * 4;
                    assert_eq!(&row[a..a + 8], &row[b..b + 8], "open strip {strip} at {height} m");
                }
            }
        }
        for row in tree.bark.tex.normal.mips[0].chunks_exact(256 * 4) {
            assert!(row[416..672] == row[672..928], "stem relief changed at {height} m");
        }
    }
}

#[test]
fn tree_guard_pine_moss_stays_green() {
    for height in [3., 9., 25.] {
        let p = TreeParams { moss: 1., texture_size: 256, ..TreeParams::fit(TreeKind::Pine, height, 4) };
        let bark = generate_tree(&p).bark;
        let mut moss = 0;
        let mut green = 0;
        for (pixel, mask) in bark.tex.albedo.mips[0].chunks_exact(4).zip(bark.mask.mips[0].chunks_exact(4)) {
            if mask[3] > 190 {
                moss += 1;
                if pixel[1] > pixel[0] { green += 1 }
            }
        }
        assert!(moss > 100 && moss < 49152, "expected patches of moss at {height} m, got {moss} pixels");
        assert!(green * 2 > moss, "{green} of {moss} moss pixels green at {height} m");
    }
}

#[test]
fn tree_guard_triangle_limits() {
    // Wood and leaves together, seed 4. Each pair covers levels zero and one.
    for (kind, limits) in [
        (TreeKind::Pine, [[46000, 4600], [48000, 6300], [77000, 11500]]),
        (TreeKind::Oak, [[43000, 5600], [56000, 9500], [74000, 12700]]),
        (TreeKind::Beech, [[35000, 4800], [41000, 7000], [67000, 11700]]),
        (TreeKind::Birch, [[19500, 1850], [18500, 2800], [54000, 9200]]),
    ] {
        for (height, pair) in [3., 9., 25.].into_iter().zip(limits) {
            let t = generate_tree(&TreeParams { texture_size: 256, ..TreeParams::fit(kind, height, 4) });
            for (level, limit) in pair.into_iter().enumerate() {
                let lod = &t.lods[level];
                clean(&lod.wood, "wood");
                clean(&lod.leaves, "leaves");
                let count = lod.wood.tris() + lod.leaves.tris();
                assert!(count <= limit, "{kind:?} at {height} m level {level} has {count} triangles, limit {limit}");
            }
        }
    }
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
/// The shader finds a view by this grid, so the pictures must lie where the notes on `Turning` say, and none may touch its neighbour.
#[test]
fn a_turning_tree_fills_every_view() {
    let t = generate_tree(&TreeParams { texture_size: 512, ..TreeParams::fit(TreeKind::Oak, 9.0, 3) }).turning;
    let mb = [&t.tex.albedo, &t.tex.normal, &t.tex.orm].map(|t| t.bytes()).iter().sum::<usize>() as f32 / 1e6;
    assert!(mb < 3.3, "{mb} MB at a quarter of the usual pixels");
    let mut t = t;
    t.tex.albedo.unpack();
    let (n, cell) = (t.tex.albedo.size as usize, t.tex.albedo.size as usize / TURNS as usize);
    assert!(t.tex.normal.size == t.tex.albedo.size && t.tex.orm.size * 2 == t.tex.albedo.size);
    assert!((t.centre.y + t.tall) > 7.0 && t.wide > 2.0 && t.from > 20.0);
    let hit = |x: usize, y: usize| t.tex.albedo.mips[0][(y * n + x) * 4 + 3] > 127;
    for j in 0..TURNS as usize {
        for i in 0..TURNS as usize {
            let on = (0..cell * cell).filter(|k| hit(i * cell + k % cell, j * cell + k / cell)).count() as f32 / (cell * cell) as f32;
            assert!((0.15..0.9).contains(&on), "view {i} {j} is {on} full");
            assert!((0..cell).all(|k| !hit(i * cell + k, j * cell) && !hit(i * cell + k, j * cell + cell - 1) && !hit(i * cell, j * cell + k) && !hit(i * cell + cell - 1, j * cell + k)), "view {i} {j} touches its edge");
        }
    }
    // From the side, at the grid's corner, the trunk stands at the bottom in the middle and air is beside it.
    let foot = cell - cell / 12;
    assert!((cell / 3..cell * 2 / 3).any(|x| hit(x, foot)) && !(0..cell / 4).any(|x| hit(x, foot)));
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
/// Rows of thatch meet without pits: from one cell to the next the top never drops far below its surroundings.
#[test]
fn thatch_has_no_dents() {
    let m = &Roof::of(Cover::Thatch).eave(1.2, 1, 64, 30_000).lods[0].mesh;
    let top: Vec<Vec3> = m.pos.iter().zip(&m.nrm).filter(|(p, n)| n.y > 0.5 && p.x > 0.1 && p.x < 1.1 && p.z < -0.08 && p.z > -0.42).map(|(p, _)| *p).collect();
    // Only where the whole ring lies inside.
    let mut seen = 0;
    for p in top.iter().filter(|p| p.x > 0.16 && p.x < 1.04 && p.z < -0.14 && p.z > -0.36).step_by(5) {
        let ring: Vec<f32> = top.iter().filter(|q| { let d = (**q - *p).with_y(0.0).length(); d > 0.04 && d < 0.06 }).map(|q| q.y).collect();
        let mean = ring.iter().sum::<f32>() / ring.len() as f32;
        if ring.len() < 6 { continue }
        seen += 1;
        assert!(mean - p.y < 0.010, "a dent of {} mm at {p}", (mean - p.y) * 1e3);
    }
    assert!(seen > 200, "only {seen} places looked at");
}

#[test]
fn limb_length_includes_the_break() {
    for (w, l) in [(0.42, 0.75), (0.55, 0.60), (0.2, 0.8)] {
        for seed in 0..20 {
            let (mut m, wood) = broken_limb_parts(w, l, seed);
            clean(&m, "limb");
            let (lo, hi) = m.bounds();
            assert!(lo.z.abs() < 1e-6 && (hi.z - l).abs() < 1e-6);
            assert!(wood.start > 0 && wood.start % 3 == 0 && wood.end == m.idx.len());
            assert!(m.idx[wood].iter().any(|&i| (m.pos[i as usize].z - l).abs() < 1e-6));
            assert_eq!(m.face_normals(), 0, "seed {seed}");
        }
    }
}

// Open at both ends. A lean shifts the centre of each successive cut.
fn trunk(n: u32, lean: f32, oval: f32) -> MeshData {
    let mut m = MeshData::default();
    for y in [-1.0, 2.0] {
        for i in 0..n {
            let p = Vec2::from_angle(std::f32::consts::TAU * i as f32 / n as f32) * (2.5 - 0.4 * y);
            m.pos.push(Vec3::new(7.0 + p.x * oval + y * lean, y, p.y - 4.0));
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.idx.extend([i, i + n, j, j, i + n, j + n]);
    }
    m
}
/// An upright pole at the origin, smooth shaded, or several in one mesh.
fn pole(n: u32, x: f32, r: f32, lean: f32, span: [f32; 2], m: &mut MeshData) {
    let first = m.pos.len() as u32;
    for y in span {
        for i in 0..n {
            let d = Vec2::from_angle(std::f32::consts::TAU * i as f32 / n as f32);
            m.pos.push(Vec3::new(x + d.x * r + lean * y, y, d.y * r));
            m.nrm.push(Vec3::new(d.x, -lean * d.x, d.y).normalize());
        }
    }
    for i in 0..n {
        let j = (i + 1) % n;
        m.idx.extend([i, i + n, j, j, i + n, j + n].map(|k| k + first));
    }
}
fn upright(n: u32, r: f32, lean: f32, span: [f32; 2]) -> MeshData {
    let mut m = MeshData::default();
    pole(n, 0.0, r, lean, span, &mut m);
    m
}
fn roots(trunk: &MeshData, ground: impl Fn(f32, f32) -> f32, reach: f32, seed: u32) -> Option<Vec<MeshData>> {
    root_flare_on(trunk, ground, &RootParams { reach, seed, ..Default::default() })
}
/// Corners in one ring, with the texture seam twice. The first ring lies on one height of the bark.
fn ring(m: &MeshData) -> usize {
    m.uv.iter().take_while(|u| u.y == m.uv[0].y).count()
}
/// The skirt without its two caps.
fn side(m: &MeshData) -> usize {
    m.pos.len() - 2 * ring(m)
}
fn sound(levels: &[MeshData], center: Vec2, reach: f32, what: &str) {
    for m in levels {
        clean(m, what);
        assert_eq!(m.open_edges(), 0, "{what}");
        assert_eq!(m.clone().face_normals(), 0, "{what}");
        assert!(m.pos.iter().all(|p| Vec2::new(p.x, p.z).distance(center) <= reach * 1.0001), "{what}");
    }
}

#[test]
fn roots_fit_the_cut_and_stay_buried() {
    let slope = 20f32.to_radians().tan();
    for (n, lean, oval, grade) in [(48, 0.0, 1.0, 0.0), (8, 0.32, 1.0, 0.0), (32, 0.0, 1.15, slope), (6, 0.22, 1.0, slope)] {
        let pole = trunk(n, lean, oval);
        let ground = |x: f32, _| grade * (x - 7.0);
        for seed in 0..20 {
            let levels = roots(&pole, ground, 4.2, seed).unwrap();
            sound(&levels, Vec2::new(7.0, -4.0), 4.2, &format!("{n} sides seed {seed}"));
            for m in &levels {
                // Check the whole top and bottom rings, including the texture seam.
                for p in &m.pos[..ring(m)] {
                    let q = Vec2::new((p.x - 7.0 - lean * p.y) / oval, p.z + 4.0);
                    for k in 0..n {
                        let normal = Vec2::from_angle(std::f32::consts::TAU * (k as f32 + 0.5) / n as f32);
                        assert!(q.dot(normal) < (2.5 - 0.4 * p.y) * (std::f32::consts::PI / n as f32).cos());
                    }
                }
                assert!(m.pos[side(m) - ring(m)..side(m)].iter().all(|p| p.y < ground(p.x, p.z)));
                assert!(m.pos.iter().any(|p| (p.x - 7.0).hypot(p.z + 4.0) > 3.0));
            }
            sound(&[root_flare(0.8, 1.4, seed)], Vec2::ZERO, 1.4, "simple roots");
        }
    }
    assert!(roots(&MeshData::default(), |_, _| 0.0, 4.2, 1).is_none());
    assert!(roots(&trunk(4, 0.0, 1.0), |_, _| -5.0, 4.2, 1).is_none());
}

#[test]
fn roots_leave_bark_smoothly() {
    let pole = trunk(48, 0.0, 1.0);
    let mut worst = 0.0f32;
    for seed in 0..20 {
        let roots = roots(&pole, |_, _| 0.0, 4.2, seed).unwrap().remove(0);
        let ring = ring(&roots);
        for i in 0..ring {
            let out = roots.pos[i] - Vec3::new(7.0, 0.0, -4.0);
            let a = out.z.atan2(out.x).rem_euclid(std::f32::consts::TAU);
            let dir = Vec3::new(a.cos(), 0.0, a.sin());
            // Along this ray the flat panel lies slightly inside the circular cone.
            let half = std::f32::consts::PI / 48.0;
            let scale = half.cos() / ((a % (2.0 * half)) - half).cos();
            let bark = (dir * (0.4 * scale) - Vec3::Y).normalize();
            let outside = |p: Vec3| (p - Vec3::new(7.0, 0.0, -4.0)).dot(dir) > (2.5 - 0.4 * p.y) * scale;
            let (p, q) = (0..side(&roots) / ring - 1).map(|j| (roots.pos[j * ring + i], roots.pos[(j + 1) * ring + i])).find(|(_, q)| outside(*q)).unwrap();
            assert!(!outside(p));
            worst = worst.max((q - p).angle_between(bark).to_degrees());
        }
    }
    println!("largest angle at the join {worst} degrees");
    assert!(worst < 15.0);
}

#[test]
fn roots_bridge_a_missing_panel() {
    let mut pole = trunk(8, 0.0, 1.0);
    pole.idx.drain(..6);
    for seed in 0..20 { sound(&roots(&pole, |_, _| 0.0, 4.2, seed).unwrap(), Vec2::new(7.0, -4.0), 5.0, "missing panel") }
}

#[test]
fn roots_stand_odd_ground() {
    let t = upright(16, 0.5, 0.0, [-1.0, 4.0]);
    let hole = |x: f32, z: f32| if Vec2::new(x - 0.8, z).length() < 0.2 { f32::NAN } else { 0.0 };
    let step = |edge: f32, y: f32| move |x: f32, _: f32| if x > edge { y } else { 0.0 };
    let hill = |degrees: f32| move |x: f32, _: f32| x * degrees.to_radians().tan();
    let grounds: [(&str, Box<dyn Fn(f32, f32) -> f32>, f32); 10] = [
        ("hole", Box::new(hole), 0.1),
        ("nothing beside the trunk", Box::new(step(0.45, f32::NAN)), 0.1),
        ("ledge", Box::new(step(0.7, -2.0)), 0.1),
        ("low ledge", Box::new(step(0.7, -0.3)), 0.1),
        ("wall", Box::new(step(0.7, 2.0)), 0.1),
        ("ledge under the trunk", Box::new(step(0.2, -2.0)), 1.0),
        ("wall in the trunk", Box::new(step(0.2, 2.0)), 0.1),
        ("hill 30", Box::new(hill(30.0)), 0.7),
        ("hill 45", Box::new(hill(45.0)), 1.1),
        ("hill 55", Box::new(hill(55.0)), 1.5),
    ];
    for (what, ground, deep) in &grounds {
        for seed in 0..20 {
            let levels = roots(&t, ground, 1.0, seed).unwrap();
            sound(&levels, Vec2::ZERO, 1.0, what);
            // No curtain of bark hangs down a ledge, and none climbs a wall.
            let (lo, hi) = levels[0].bounds();
            assert!(lo.y > -deep && hi.y < 0.6, "{what}: {} to {}", lo.y, hi.y);
        }
    }
}

#[test]
fn roots_find_the_stem_of_odd_trunks() {
    let flat = |_: f32, _: f32| 0.0;
    let all = [-1.0, 4.0];
    let mut hollow = upright(16, 0.5, 0.0, all);
    pole(16, 0.0, 0.3, 0.0, all, &mut hollow);
    let mut beside = upright(16, 0.5, 0.0, all);
    pole(16, 0.9, 0.2, 0.0, all, &mut beside);
    let mut inside_out = upright(16, 0.5, 0.0, all);
    inside_out.idx.chunks_exact_mut(3).for_each(|t| t.swap(1, 2));
    for (what, trunk, r, lean) in [
        ("three sides", upright(3, 0.5, 0.0, all), 0.5, 0.0),
        ("very thin", upright(8, 0.004, 0.0, all), 0.004, 0.0),
        ("huge", upright(24, 40.0, 0.0, [-5.0, 300.0]), 40.0, 0.0),
        ("leans 45 degrees", upright(16, 0.5, 1.0, all), 0.5, 1.0),
        ("hollow", hollow, 0.5, 0.0),
        ("a small stem beside it", beside, 0.5, 0.0),
        ("inside out", inside_out, 0.5, 0.0),
        ("starts 5 cm up", upright(16, 0.5, 0.0, [0.05, 4.0]), 0.5, 0.0),
        ("cut off low", upright(16, 0.5, 0.0, [-1.0, 0.1]), 0.5, 0.0),
    ] {
        for seed in 0..20 {
            let levels = roots(&trunk, flat, 2.0 * r, seed).unwrap_or_else(|| panic!("{what}: none"));
            sound(&levels, Vec2::ZERO, 2.0 * r, what);
            // The top ring lies just inside the bark, all the way round.
            let inner = if what == "three sides" { 0.49 } else { 0.9 };
            for p in &levels[0].pos[..ring(&levels[0])] {
                let d = Vec2::new(p.x - lean * p.y, p.z).length() / r;
                assert!(d > inner && d < 1.0, "{what}: the top ring at {d}");
            }
            assert!(levels[0].bounds().0.y < 0.0, "{what}");
        }
    }
    let mut twins = upright(16, 0.5, 0.0, all);
    pole(16, 1.6, 0.5, 0.0, all, &mut twins);
    assert!(roots(&twins, flat, 3.0, 1).is_none(), "roots between two stems");
    assert!(roots(&upright(16, 0.5, 0.0, [1.0, 4.0]), flat, 1.0, 1).is_none(), "roots on a trunk in the air");
    assert!(roots(&upright(16, 0.5, 0.0, all), flat, 0.4, 1).is_none(), "roots inside the trunk");
}

#[test]
fn roots_take_the_light_of_the_bark() {
    // Eight flat sides, shaded round. The first ring must match, or the join shows as a line.
    let t = upright(8, 0.5, 0.0, [-1.0, 4.0]);
    let m = roots(&t, |_, _| 0.0, 1.0, 3).unwrap().remove(0);
    let worst = m.pos[..ring(&m)].iter().zip(&m.nrm).map(|(p, n)| n.angle_between(Vec3::new(p.x, 0.0, p.z)).to_degrees()).fold(0.0, f32::max);
    println!("bark light differs by {worst} degrees");
    assert!(worst < 5.0);
}

#[test]
fn bark_does_not_smear_over_roots() {
    let t = trunk(48, 0.0, 1.0);
    let (mut all, mut smeared) = (0.0, 0.0);
    for seed in 0..20 {
        let m = roots(&t, |_, _| 0.0, 4.2, seed).unwrap().remove(0);
        for t in m.idx.chunks_exact(3).filter(|t| t.iter().all(|i| (*i as usize) < side(&m))) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
            let (e, f) = (m.pos[b] - m.pos[a], m.pos[c] - m.pos[a]);
            let (u, v) = (m.uv[b] - m.uv[a], m.uv[c] - m.uv[a]);
            let det = u.perp_dot(v);
            // Metres of bark for one tile, along u and v, and the longest way between them.
            let (x, y) = ((e * v.y - f * u.y) / det, (f * u.x - e * v.x) / det);
            let (p, q, r) = (x.length_squared(), x.dot(y), y.length_squared());
            let long = (0.5 * (p + r + ((p - r).powi(2) + 4.0 * q * q).sqrt())).sqrt();
            let area = e.cross(f).length();
            all += area;
            if !(long < 2.5) { smeared += area }
        }
    }
    println!("{:.1} % of the bark is stretched more than 2.5 times", 100.0 * smeared / all);
    assert!(smeared < 0.01 * all);
}

#[test]
fn roots_keep_to_the_asked_triangles() {
    let t = trunk(48, 0.0, 1.0);
    let make = |triangles, lods| root_flare_on(&t, |_, _| 0.0, &RootParams { reach: 4.2, seed: 8, triangles, lods }).unwrap();
    for most in [500, 2000, 9000] {
        let tris: Vec<_> = make(most, 3).iter().map(|m| m.tris() as u32).collect();
        println!("{most}: {tris:?}");
        assert_eq!(tris.len(), 3);
        for (l, n) in tris.iter().enumerate() {
            let goal = (most >> (2 * l)).max(96);
            assert!(*n <= goal && *n * 10 >= goal * 9, "{n} for {goal}");
        }
    }
    assert!(make(0, 9).len() == 1);
}

#[test]
fn pine_levels_share_bark_height() {
    let tree = generate_tree(&TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Pine, 16., 2) });
    // Average a ring without its repeated seam vertex to recover its axis.
    // Sample V at chest height and find both sides of the colour change.
    let sample = |wood: &MeshData| {
        let sides = wood.uv.iter().position(|uv| uv.x == 25. / 64.).unwrap();
        let rings: Vec<_> = wood.uv.chunks_exact(sides + 1).enumerate()
            .take_while(|(_, row)| row[0].x < 58. / 64.)
            .map(|(i, row)| {
                let at = i * (sides + 1);
                let y = wood.pos[at..at + sides].iter().map(|p| p.y).sum::<f32>() / sides as f32;
                (y, row[0])
            }).collect();
        let pair = rings.windows(2).find(|p| p[0].0 <= 1.5 && p[1].0 > 1.5).unwrap();
        let [(a, u), (b, v)] = [pair[0], pair[1]];
        let boundary = |x| rings.iter().find(|r| r.1.x == x).unwrap().0;
        [u.y + (v.y - u.y) * (1.5 - a) / (b - a), boundary(27. / 64.), boundary(43. / 64.)]
    };
    let values: Vec<_> = tree.lods.iter().map(|l| sample(&l.wood)).collect();
    for v in &values[1..] {
        assert!((v[0] - values[0][0]).abs() < 0.0001, "bark V and join heights {values:?}");
        for i in 1..3 {
            assert!((v[i] - values[0][i]).abs() < 0.001, "join moved {values:?}");
        }
    }
}

#[test]
fn pine_levels_keep_lower_stubs_until_level_two() {
    let tree = generate_tree(&TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Pine, 16., 2) });
    // Only the stubs use branch bark on the clear stem below the live crown.
    let counts: Vec<_> = tree.lods.iter().map(|l| {
        l.wood.idx.chunks_exact(3).filter(|tri| tri.iter().all(|&i| {
            l.wood.uv[i as usize].x > 58. / 64. && l.wood.pos[i as usize].y < 4.2
        })).count()
    }).collect();
    assert!(counts[0] > 0 && (1..=200).contains(&counts[1]) && counts[2] == 0, "stub triangles {counts:?}");
}

#[test]
fn tree_mip_coverage_tracks_the_full_spray() {
    for p in [TreeParams::fit(TreeKind::Pine, 16., 2), TreeParams::fit(TreeKind::Oak, 12., 1)] {
        let t = generate_tree(&p).leaves.unwrap().albedo;
        let area = |pixels: &[u8]| pixels.chunks_exact(4).filter(|p| p[3] >= 128).count() as f64;
        let share = area(&t.mips[0]) / (t.size * t.height) as f64;
        for (i, pixels) in t.mips.iter().enumerate().skip(1) {
            let want = share * (pixels.len() / 4) as f64;
            // Below a few dozen texels the nearest whole pixel is the best possible match.
            assert!((area(pixels) - want).abs() <= (want * 0.03).max(0.5), "mip {i} covers {} pixels, expected {want}", area(pixels));
        }
    }
}

/// The light a surface gives back, 0 to 1, from the stored colour.
fn plain(v: u8) -> f64 {
    let v = v as f64 / 255.;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
/// Smaller copies are drawn anew. They must not get brighter or darker, and no picture may take green from another.
#[test]
fn smaller_leaf_pictures_keep_colour_and_share() {
    for size in [256, 1024] {
        for p in [TreeParams::fit(TreeKind::Pine, 16., 2), TreeParams::fit(TreeKind::Oak, 12., 1)] {
            let kind = p.kind;
            let t = generate_tree(&TreeParams { texture_size: size, ..p }).leaves.unwrap().albedo;
            // Mean colour of the lit pixels, and the lit share of each picture.
            let look = |m: &[u8], n: usize| {
                let (mut sum, mut count, mut share) = ([0f64; 3], 0f64, [0f64; 16]);
                let cell = n / 4;
                for (o, d) in m.chunks_exact(4).enumerate().filter(|(_, d)| d[3] >= 128) {
                    for k in 0..3 { sum[k] += plain(d[k]) }
                    count += 1.;
                    share[o / n / cell * 4 + o % n / cell] += 1. / (cell * cell) as f64;
                }
                (sum.map(|s| s / count), share)
            };
            let n = t.size as usize;
            let (full, area) = look(&t.mips[0], n);
            assert_eq!(n >> (t.mips.len() - 1), 32, "the maps end at 8 pixels a picture, before neighbours touch");
            for i in 1..t.mips.len() {
                let cell = (n >> i) / 4;
                let (mean, share) = look(&t.mips[i], n >> i);
                for k in 0..3 {
                    let off = mean[k] / full[k] - 1.;
                    assert!(off.abs() < 0.05, "{kind:?} at {size}, copy {i}: colour {k} is off by {off:.3}");
                }
                for (slot, (a, b)) in share.iter().zip(area).enumerate() {
                    assert!((a - b).abs() * (cell * cell) as f64 <= 1.01, "{kind:?} at {size}, copy {i}: picture {slot} covers {a:.3}, was {b:.3}");
                }
            }
        }
    }
}
/// The turning picture fades in over level 1. If the two show different tufts, the fade looks like a screen door.
#[test]
fn a_turning_pine_shows_the_level_it_replaces() {
    for leaves in [1.0, 0.25] {
        let p = TreeParams { texture_size: 512, leaves, ..TreeParams::fit(TreeKind::Pine, 16., 2) };
        let t = generate_tree(&p);
        assert!(t.turning.tex.albedo.mips == generate_tree(&p).turning.tex.albedo.mips, "not the same bytes twice");
        let l = &t.lods[1];
        let mut near = Turning::draw(&[(&l.wood, &t.bark.tex), (&l.leaves, t.leaves.as_ref().unwrap())], 1024, t.turning.give, t.turning.from).tex.albedo;
        let mut far = t.turning.tex.albedo.clone();
        near.unpack();
        far.unpack();
        let (mut both, mut any, mut off) = (0, 0, 0.);
        for (a, b) in near.mips[0].chunks_exact(4).zip(far.mips[0].chunks_exact(4)) {
            if a[3] > 127 && b[3] > 127 {
                both += 1;
                off += (0..3).map(|k| a[k].abs_diff(b[k]) as f64).sum::<f64>() / 3.;
            }
            any += (a[3] > 127 || b[3] > 127) as usize;
        }
        let (same, off) = (both as f64 / any as f64, off / both as f64);
        assert!(same > 0.95, "leaves {leaves}: only {same:.2} of the two crowns agree");
        assert!(off < 4., "leaves {leaves}: the colour is {off:.1} of 255 apart");
    }
}

/// Old pines have a flat, broad top on a long bare trunk, young ones a point. In between nothing jumps.
#[test]
fn pines_grow_old_step_by_step() {
    let grow = |height: f32, seed: u32, age: Option<f32>| { let p = TreeParams { texture_size: 256, ..TreeParams::fit(TreeKind::Pine, height, seed) }; generate_tree(&match age { Some(a) => p.aged(a), None => p }) };
    let mut top = vec![];
    for age in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let (mut wide, mut low) = (0.0, 0.0);
        for seed in 1..=6 {
            let t = grow(16., seed, Some(age));
            clean(&t.lods[0].wood, "wood");
            clean(&t.lods[0].leaves, "needles");
            let m = &t.lods[0].leaves;
            let high = m.bounds().1.y;
            assert!((14.5..18.5).contains(&high), "seed {seed} at age {age} is {high} m tall");
            let reach: Vec<f32> = m.pos.iter().filter(|p| p.y > high * 0.85).map(|p| p.x.hypot(p.z)).collect();
            wide += reach.iter().sum::<f32>() / reach.len() as f32 / 6.;
            low += m.bounds().0.y / 6.;
        }
        top.push((wide, low));
    }
    assert!(top[4].0 > top[0].0 * 1.6, "the top of an old pine is not broad: {top:?}");
    assert!(top[4].1 > top[0].1 + 0.5, "the trunk of an old pine is not bare: {top:?}");
    assert!(top.windows(2).all(|w| (w[1].0 - w[0].0).abs() < 1.2), "the crown jumps with age: {top:?}");
    // The height tells the age unless one asks for another.
    assert!(grow(7., 3, None).lods[0].wood.pos == grow(7., 3, Some(0.)).lods[0].wood.pos);
    assert!(grow(15., 3, None).lods[0].wood.pos == grow(15., 3, Some(1.)).lods[0].wood.pos);
}

/// A pine that is a little older is the same pine. Its limbs grow or shrink; they never move to other places.
#[test]
fn a_birthday_changes_little() {
    let small = |p: TreeParams| generate_tree(&TreeParams { texture_size: 64, ..p });
    // Where wood and needles are, in cubes of a thirtieth of the height.
    let cubes = |m: &MeshData, h: f32| m.pos.iter().map(|p| (*p / h * 30.0).floor().as_ivec3().to_array()).collect::<std::collections::HashSet<_>>();
    for seed in 1..=6 {
        let fit = |h: f32| TreeParams::fit(TreeKind::Pine, h, seed);
        let mut pairs = vec![("11 m".to_string(), fit(10.99), fit(11.01))];
        for age in [0.25, 0.4, 0.5, 0.75] { pairs.push((format!("age {age}"), fit(16.0).aged(age - 0.001), fit(16.0).aged(age + 0.001))) }
        for (what, a, b) in pairs {
            let (ha, hb) = (a.height, b.height);
            let (a, b) = (small(a), small(b));
            for (part, x, y) in [("wood", &a.lods[1].wood, &b.lods[1].wood), ("needles", &a.lods[1].leaves, &b.lods[1].leaves)] {
                let (x, y) = (cubes(x, ha), cubes(y, hb));
                let same = x.intersection(&y).count() as f32 / x.union(&y).count() as f32;
                assert!(same > 0.70, "seed {seed}, {what}: only {same:.2} of the {part} stay in place");
            }
        }
    }
}

/// Far away one card stands for two. It still sits on the twig that carries it.
#[test]
fn far_needles_sit_on_their_twig() {
    for (h, seed) in [(3.0, 2), (9.0, 4), (16.0, 2)] {
        let t = generate_tree(&TreeParams { texture_size: 64, ..TreeParams::fit(TreeKind::Pine, h, seed) });
        let wood = &t.lods[0].wood.pos;
        for level in [1, 2] {
            for c in t.lods[level].leaves.pos.chunks_exact(4) {
                let bud = ((c[0] + c[1]) * 0.5).lerp((c[2] + c[3]) * 0.5, 0.31);
                let off = wood.iter().map(|w| w.distance_squared(bud)).fold(f32::MAX, f32::min).sqrt();
                assert!(off < h * 0.02, "{h} m, level {level}: a spray floats {off:.3} m beside its twig");
            }
        }
    }
}

/// Dead pines and saved trees keep the size they had.
#[test]
fn old_settings_keep_their_meaning() {
    for h in [3.0, 9.0, 12.0, 25.0] {
        let p = TreeParams::fit(TreeKind::Pine, h, 6).dead();
        assert_eq!((p.spread, p.girth, p.age), (0.46, 0.030, None), "a dead pine of {h} m");
        assert_eq!(p.clone().aged(0.2), p, "a dead pine does not age");
    }
    let own = TreeParams { spread: 0.5, ..TreeParams::fit(TreeKind::Pine, 12.0, 6) };
    assert_eq!((own.clone().dead().spread, own.clone().dead().girth), (own.spread, own.girth), "numbers of your own stay");
    // Saved before pines had an age: all numbers stay, the age comes from the height.
    let mut old = serde_json::to_value(TreeParams { spread: 0.46, girth: 0.030, ..TreeParams::fit(TreeKind::Pine, 16.0, 2) }).unwrap();
    old.as_object_mut().unwrap().remove("age");
    let p: TreeParams = serde_json::from_value(old).unwrap();
    assert_eq!((p.spread, p.girth, p.age), (0.46, 0.030, None));
    // An age alone does not touch the other numbers. What is missing comes from the default tree, an oak.
    let p: TreeParams = serde_json::from_str(r#"{"kind":"Pine","age":0.5}"#).unwrap();
    let oak = TreeParams::default();
    assert_eq!((p.spread, p.girth, p.age), (oak.spread, oak.girth, Some(0.5)));
}

/// Strange sizes give a small or a big tree, not an endless wait.
#[test]
fn any_size_gives_a_tree() {
    for kind in TreeKind::ALL {
        for (height, spread) in [(1e-44, 0.5), (0.0, 0.5), (-3.0, 0.5), (0.5, 0.5), (1e14, 0.5), (f32::NAN, f32::NAN), (12.0, 1e9)] {
            let p = TreeParams { height, spread, texture_size: 64, leaves: 0.2, ..TreeParams::fit(kind, 12.0, 3) };
            let t = generate_tree(&p);
            for m in [&t.lods[0].wood, &t.lods[0].leaves] { clean(m, "a tree of a strange size") }
            assert!((0.3..=150.0).contains(&t.params.height));
        }
    }
    // The needles of a seedling are not larger than itself.
    let t = generate_tree(&TreeParams { texture_size: 64, ..TreeParams::fit(TreeKind::Pine, 0.5, 3) });
    assert!(t.lods[0].leaves.bounds().1.y < 0.8, "a seedling of half a metre is {} m tall", t.lods[0].leaves.bounds().1.y);
}

/// A crown that hangs over to one side fits on its crossed pictures from every side.
#[test]
fn crossed_pictures_hold_a_lopsided_crown() {
    let t = generate_tree(&TreeParams { texture_size: 128, ..TreeParams::fit(TreeKind::Pine, 9.0, 2) });
    let mut leaves = t.lods[0].leaves.clone();
    for p in &mut leaves.pos { *p += Vec3::new(3.0, 0.0, 3.0) * (p.y / 9.0) }
    let far = FarTree::draw(&[(&leaves, t.leaves.as_ref().unwrap())], 256, &|_| 0.0);
    for c in far.mesh.pos.chunks_exact(4) {
        let (side, half) = ((c[1] - c[0]).normalize(), c[1].distance(c[0]) * 0.5);
        let reach = leaves.pos.iter().map(|p| p.dot(side).abs()).fold(0.0, f32::max);
        assert!(reach <= half, "the crown reaches {reach:.2} m, its picture only {half:.2} m");
    }
}

/// A far card is large. A picture made for close by would show one tuft or leaf blown up on it.
#[test]
fn far_cards_show_whole_twigs() {
    for p in [TreeParams::fit(TreeKind::Pine, 16., 2), TreeParams::fit(TreeKind::Oak, 12., 1)] {
        let t = generate_tree(&TreeParams { texture_size: 512, ..p });
        let a = &t.leaves.as_ref().unwrap().albedo;
        let cell = a.size as usize / 4;
        let share: Vec<f32> = (0..16).map(|i| (0..cell * cell).filter(|o| a.mips[0][((i / 4 * cell + o / cell) * a.size as usize + i % 4 * cell + o % cell) * 4 + 3] >= 128).count() as f32 / (cell * cell) as f32).collect();
        let green: Vec<f32> = t.lods.iter().enumerate().map(|(level, l)| {
            let m = &l.leaves;
            m.idx.chunks_exact(3).map(|q| {
                let [a, b, c] = [0, 1, 2].map(|k| q[k] as usize);
                let uv = (m.uv[a] + m.uv[b] + m.uv[c]) / 3. * 4.;
                let slot = uv.y as usize * 4 + uv.x as usize;
                assert_eq!(slot >= 10, level > 0, "{:?} level {level} uses picture {slot}", t.params.kind);
                (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).length() * 0.5 * share[slot]
            }).sum()
        }).collect();
        assert!((0.7..1.15).contains(&(green[1] / green[0])), "{:?} has {green:?} square metres of green", t.params.kind);
    }
}

#[test]
fn pine_mip_needles_keep_open_edges() {
    let t = generate_tree(&TreeParams::fit(TreeKind::Pine, 16., 2)).leaves.unwrap().albedo;
    // At 30 m these two mips dominate. A solid tuft can have the right
    // area but loses much of the exposed perimeter between needles.
    for i in [3, 4] {
        let n = (t.size >> i) as usize;
        let hit = |x: usize, y: usize| t.mips[i][(y * n + x) * 4 + 3] >= 128;
        let (mut edge, mut area) = (0, 0);
        for y in 0..n {
            for x in 0..n {
                if hit(x, y) {
                    area += 1;
                    let cell = n / 4;
                    assert!((1..cell - 1).contains(&(x % cell)) && (1..cell - 1).contains(&(y % cell)), "mip {i} reaches the next spray");
                }
                if hit(x, y) != hit((x+1) % n, y) { edge += 1 }
                if hit(x, y) != hit(x, (y+1) % n) { edge += 1 }
            }
        }
        assert!(edge as f32 > 1.4 * area as f32, "mip {i} has {edge} exposed sides for {area} texels");
    }
}
