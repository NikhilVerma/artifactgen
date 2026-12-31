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
/// A sheet gets higher to the right and down. Read a real diagonal slope
/// from its height field and check both components of the packed normal.
fn sheet_ramp(mesh: &MeshData, indices: &[u32], sheet: &Sheet) {
    let h = &sheet.height;
    let mut bump = None;
    'rows: for y in 1..h.height - 1 {
        for x in 1..h.width - 1 {
            let dx = h.metres(x + 1, y) - h.metres(x - 1, y);
            let dy = h.metres(x, y + 1) - h.metres(x, y - 1);
            if dx * h.width as f32 > 0.02 * sheet.params.metres.x && dy * h.height as f32 > 0.02 * sheet.params.metres.y {
                let at = ((y * h.width + x) * 4) as usize;
                let p = &sheet.tex.normal.mips[0][at..];
                bump = Some(Vec3::from([0, 1, 2].map(|i| p[i] as f32 / 127.5 - 1.)));
                break 'rows;
            }
        }
    }
    let bump = bump.expect("no diagonal slope");
    assert!(bump.x < 0. && bump.y > 0.);
    let mut checked = 0;
    for tri in indices.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| tri[k] as usize);
        let (u, v) = (mesh.uv[b] - mesh.uv[a], mesh.uv[c] - mesh.uv[a]);
        let (p, q) = (mesh.pos[b] - mesh.pos[a], mesh.pos[c] - mesh.pos[a]);
        let det = u.perp_dot(v);
        if det.abs() < 1e-10 { continue }
        let along = ((p * v.y - q * u.y) * det.signum()).normalize_or_zero();
        let down = ((q * u.x - p * v.x) * det.signum()).normalize_or_zero();
        // Interpolate at the centre, as on a thin five-sided ivy stem.
        let n = (mesh.nrm[a] + mesh.nrm[b] + mesh.nrm[c]).normalize_or_zero();
        let t = mesh.tan[a] + mesh.tan[b] + mesh.tan[c];
        let tangent = t.truncate().normalize_or_zero();
        let green = n.cross(tangent) * t.w.signum();
        // Avoid caps, folded UVs and grazing triangles. Select by alignment
        // alone, independent of which way green points.
        if along.dot(tangent) < 0.9 || down.dot(green).abs() < 0.9 { continue }
        let light = tangent * bump.x + green * bump.y + n * bump.z;
        assert!(light.dot(tangent) < 0.);
        let up = -green * down.dot(green).signum();
        let red = (n + up).normalize();
        let blue = (n - up).normalize();
        assert!(light.dot(red) > light.dot(blue), "triangle {tri:?}, green along V {}", green.dot(down));
        checked += 1;
    }
    assert!(checked >= 8, "only {checked} sides");
}

fn bark_ramp() -> Sheet {
    generate_sheet(&SheetParams { material: Material::Bark(Bark::default()), metres: Vec2::ONE, texture_size: 256, ..Default::default() })
}

#[test]
fn sheet_ramp_on_snow() {
    let s = Snow::default();
    let sheet = snow_sheet(1, 256);
    for m in [s.settle(&table()), s.drift(&table(), 0., 0.8)] {
        sheet_ramp(&m, &m.idx, &sheet);
    }
}

#[test]
fn sheet_ramp_on_icicles() {
    let m = icicles(&[Vec3::Y, Vec3::new(1., 1.1, 0.2)], 0.3, 0.8, 1);
    sheet_ramp(&m, &m.idx, &ice_sheet(1, 256));
}

#[test]
fn sheet_ramp_on_ivy() {
    let m = Ivy { metres: 12., triangles: 5000, ..Default::default() }.climb(&table(), Vec3::new(0.4, 0.1, 0.), 256).stems;
    // The centre of a bud has its own frame.
    let mut sides = vec![];
    for tri in m.idx.chunks_exact(3) {
        if tri.iter().all(|&i| m.aux[i as usize].y == 1.) { sides.extend_from_slice(tri) }
    }
    sheet_ramp(&m, &sides, &bark_ramp());
}

#[test]
fn sheet_ramp_on_root_flare() {
    let m = root_flare(0.8, 1.4, 3);
    let end = m.idx.iter().position(|&i| i as usize >= side(&m)).unwrap();
    assert!(m.tan[side(&m)..].iter().all(|t| t.w == 1.));
    sheet_ramp(&m, &m.idx[..end], &bark_ramp());
}

#[test]
fn sheet_ramp_on_snapped_limb() {
    let (m, wood) = broken_limb_parts(0.2, 0.9, 3);
    sheet_ramp(&m, &m.idx[..wood.start], &bark_ramp());
}

#[test]
fn sheet_ramp_on_outer_splinters() {
    for seed in 0..64 {
        let (m, wood) = broken_limb_parts(0.2, 0.9, seed);
        // Two outer triangles and one inward triangle per splinter.
        let outer = &m.idx[wood.start..wood.start + wood.len() * 2 / 3];
        assert!(!outer.is_empty());
        for tri in outer.chunks_exact(3) {
            // The equal-U edge runs from the last bark ring to the break.
            let [a, b, c] = [0, 1, 2].map(|i| tri[i] as usize);
            let base = if m.uv[a].x == m.uv[c].x { a } else { b };
            assert_eq!(m.uv[base].x, m.uv[c].x);
            assert!(m.uv[base].y > m.uv[c].y);
            let up = m.pos[c] - m.pos[base];
            for i in [a, b, c] {
                let t = m.tan[i];
                let green = m.nrm[i].cross(t.truncate()) * t.w;
                assert!(green.dot(up) > 0., "seed {seed}, corner {i}");
            }
        }
    }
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
/// Slabs that touch only at their corners, so four sides of the rim meet in one place. Each map gets its own hash seed, so every run walks its map in another order.
#[test]
fn snow_is_the_same_every_time() {
    let mut m = MeshData::default();
    for k in (0..64).filter(|k| (k / 8 + k) % 2 == 0) {
        let at = |x: i32, z: i32| { let (x, z) = (x as f32 * 0.37, z as f32 * 0.41); Vec3::new(x + 0.07 * (z * 3.1).sin(), 0.3 * x + 0.11 * z * z / 3.0, z + 0.05 * (x * 2.3).cos()) };
        let (x, z, b) = (k % 8, k / 8, m.pos.len() as u32);
        m.pos.extend([at(x, z), at(x, z + 1), at(x + 1, z + 1), at(x + 1, z)]);
        m.idx.extend([0, 1, 2, 0, 2, 3].map(|i| i + b));
    }
    let s = Snow { depth: 0.1, ..Default::default() };
    let first = s.settle(&m);
    clean(&first, "cap");
    for run in 1..8 {
        let next = s.settle(&m);
        assert!(first.idx == next.idx && first.uv == next.uv && first.nrm == next.nrm, "run {run} differs");
        assert_eq!(first.pos.iter().zip(&next.pos).filter(|(a, b)| a != b).count(), 0, "corners that differ in run {run}, of {}", first.pos.len());
    }
}
#[test]
fn tree_guard_pine_bands_wrap_independently() {
    // Horizontal and vertical bounds in units of 1/256 of the width.
    let bands = [(0., 256., 1., 125.), (1., 33., 127., 155.), (35., 67., 127., 155.),
                 (69., 189., 127., 155.), (191., 221., 127., 155.), (223., 255., 127., 155.)];
    for height in [3., 9., 25.] {
        let tree = generate_tree(&TreeParams {
            texture_size: 256,
            ..TreeParams::fit(TreeKind::Pine, height, 4)
        });
        for lod in &tree.lods {
            let m = &lod.wood;
            let mut used = [false; 6];
            for tri in m.idx.chunks_exact(3) {
                let band = |i: u32| {
                    let u = m.uv[i as usize].x * 256.;
                    let v = (1. - m.uv[i as usize].y) * 156.;
                    bands
                        .iter()
                        .position(|&(l, r, a, b)| u >= l - 1e-4 && u <= r + 1e-4 && v >= a - 1e-4 && v <= b + 1e-4)
                        .unwrap_or_else(|| panic!("UV {u}, {v} in gutter"))
                };
                let k = band(tri[0]);
                used[k] = true;
                assert!(tri.iter().all(|&i| band(i) == k), "triangle crosses bark bands at {height} m");
            }
            if height == 25. {
                assert!(used.into_iter().all(|u| u));
            }
        }
        // Each band has its own grown continuation in the filtering margin.
        for map in [&tree.bark.tex.albedo, &tree.bark.tex.normal, &tree.bark.tex.orm] {
            let n = map.size as usize;
            let g = n / 256;
            assert_eq!(map.height as usize, 156 * g);
            for (l, r, a, b) in bands {
                let (left, right) = (l as usize * g, r as usize * g);
                if left > 0 {
                    // Pine's upper rings run vertically in the map.
                    for col in [left - 1, right] {
                        let column = (g..29 * g).map(|y| &map.mips[0][4 * (y*n + col)..][..4]);
                        let first = column.clone().next().unwrap();
                        assert!(column.clone().all(|p| p[3] == 255));
                        assert!(column.clone().any(|p| p[..3] != first[..3]));
                    }
                }
                for line in [(156 - a as usize) * g, (156 - b as usize) * g - 1] {
                    let row = &map.mips[0][(line * n + left) * 4..(line * n + right) * 4];
                    assert!(row.chunks_exact(4).all(|p| p[3] == 255));
                    assert!(row.chunks_exact(4).any(|p| p[..3] != row[..3]));
                }
            }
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

/// Tall birches have the most corners to round, and between 9 and 25 m nothing else watches them. Near by, in leaf and bare.
#[test]
fn tall_birches_stay_under_the_limit() {
    for height in [12., 16., 20., 25.] {
        for leaves in [1., 0.] {
            // The last four are heavy ones: 167 bare at 12 and 16 m, the others in leaf.
            for seed in [1, 4, 9, 111, 143, 167, 308] {
                let t = generate_tree(&TreeParams { texture_size: 256, bark_size: Some(256), leaves, ..TreeParams::fit(TreeKind::Birch, height, seed) });
                let count = t.lods[0].wood.tris() + t.lods[0].leaves.tris();
                assert!(count <= 54000, "Birch {seed} at {height} m, leaves {leaves}, has {count} triangles near by, over the tested budget");
            }
        }
    }
}

/// How much sky the leaves cover, seen from four sides. Gaps under 20 cm are closed.
fn leaf_outline(m: &MeshData, tex: &artifactgen::PbrTextures, h: f32) -> f32 {
    const W: usize = 420;
    let (n, px) = (tex.albedo.size as usize, W as f32 / (h * 1.9));
    let g = (0.10 * px).round().max(1.0) as i32;
    let grow = |on: &[bool], want: bool| -> Vec<bool> {
        (0..W * W).map(|o| {
            let (x, y) = ((o % W) as i32, (o / W) as i32);
            let near = [(0, 0), (g, 0), (-g, 0), (0, g), (0, -g)].iter().any(|(a, b)| {
                let (x, y) = (x + a, y + b);
                (0..W as i32).contains(&x) && (0..W as i32).contains(&y) && on[y as usize * W + x as usize] == want
            });
            near == want
        }).collect()
    };
    (0..4).map(|k| {
        let side = Vec3::new((k as f32 * 0.785).cos(), 0.0, (k as f32 * 0.785).sin());
        let mut on = vec![false; W * W];
        for q in m.idx.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| q[k] as usize);
            let e = (m.pos[b].distance(m.pos[a]).max(m.pos[c].distance(m.pos[a])) * px * 1.3).ceil().max(1.0) as usize;
            for i in 0..=e { for j in 0..=e - i {
                let (u, v) = (i as f32 / e as f32, j as f32 / e as f32);
                let uv = m.uv[a] * (1.0 - u - v) + m.uv[b] * u + m.uv[c] * v;
                let at = |x: f32| ((x.rem_euclid(1.0) * n as f32) as usize).min(n - 1);
                if tex.albedo.mips[0][(at(uv.y) * n + at(uv.x)) * 4 + 3] < 128 { continue }
                let p = m.pos[a] * (1.0 - u - v) + m.pos[b] * u + m.pos[c] * v;
                let (x, y) = (W as f32 * 0.5 + p.dot(side) * px, W as f32 * 0.95 - p.y * px);
                if x >= 0.0 && y >= 0.0 && (x as usize) < W && (y as usize) < W { on[y as usize * W + x as usize] = true }
            } }
        }
        grow(&grow(&on, true), false).iter().filter(|b| **b).count() as f32
    }).sum()
}
/// One can walk up to four in five old oaks: no leaf hangs lower than 1.8 m within 1.5 m of the middle of the stem.
#[test]
fn old_oaks_have_a_clear_stem() {
    let mut low = vec![];
    for seed in 1..=20 {
        let t = generate_tree(&TreeParams { texture_size: 64, bark_size: Some(256), ..TreeParams::fit(TreeKind::Oak, 13.5, seed) });
        let m = &t.lods[0].leaves;
        // Every corner of a leaf counts, not just its middle.
        let there: Vec<Vec3> = m.idx.iter().map(|i| m.pos[*i as usize]).filter(|c| c.y < 1.8 && c.x.hypot(c.z) < 1.5).collect();
        if !there.is_empty() { low.push(format!("seed {seed}: {} leaf corners at the stem, down to {:.2} m", there.len(), there.iter().map(|c| c.y).fold(9.0, f32::min))) }
    }
    println!("clear stem: {} of 20 old oaks have low leaves {low:#?}", low.len());
    assert!(low.len() <= 4, "{low:#?}");
}
/// Old records leave fields out. The numbers they get must never change, whatever tree it is.
#[test]
fn a_record_without_width_and_stem_keeps_the_old_numbers() {
    for kind in ["Pine", "Oak", "Beech", "Birch"] { for dead in [false, true] {
        let p: TreeParams = serde_json::from_str(&format!(r#"{{"kind":"{kind}","dead":{dead}}}"#)).unwrap();
        assert_eq!((p.height, p.spread, p.girth, p.gnarl, p.roots, p.age), (12.0, 1.17, 0.088, 0.8, 0.6, None), "{kind}, dead: {dead}");
    } }
    // An oak saved before oaks had an age dies as it did then.
    let was = TreeParams { spread: 1.17, girth: 0.088, ..TreeParams::fit(TreeKind::Oak, 12.0, 3) }.dead();
    assert_eq!((was.spread, was.girth), (0.95, 0.055));
    // No number for an age is no age.
    assert_eq!(TreeParams::fit(TreeKind::Oak, 9.0, 3).aged(f32::NAN), TreeParams::fit(TreeKind::Oak, 9.0, 3));
    // No number for the height either: it once called itself for ever. Now `validate` refuses it.
    for kind in TreeKind::ALL { for height in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0, -3.0] { for age in [f32::NAN, f32::INFINITY, 0.5] {
        let p = TreeParams::fit(kind, height, 1);
        assert!(p.validate().is_err() && p.clone().aged(age).validate().is_err() && p.dead().aged(age).validate().is_err(), "{kind:?}, {height} m, age {age}");
    } } }
}
/// An oak that swells or thins where a level changes catches the eye as one walks past.
#[test]
fn an_oak_keeps_its_outline_from_level_to_level() {
    let mut bad = vec![];
    for (h, age) in [(5.0, 0.2), (9.5, 0.5), (11.0, 0.8), (13.5, 1.0)] {
        let mut all = [vec![], vec![]];
        for seed in 1..=6 {
            let t = generate_tree(&TreeParams { texture_size: 256, bark_size: Some(256), ..TreeParams::fit(TreeKind::Oak, h, seed).aged(age) });
            let tex = t.leaves.as_ref().unwrap();
            let near = leaf_outline(&t.lods[0].leaves, tex, h);
            for level in [1, 2] { all[level - 1].push(leaf_outline(&t.lods[level].leaves, tex, h) / near) }
        }
        for (level, v) in all.iter().enumerate() {
            let mean = v.iter().sum::<f32>() / v.len() as f32;
            println!("{h} m, level {}: {mean:.3} of the near outline, single oaks {v:.3?}", level + 1);
            if (mean - 1.0).abs() > 0.03 { bad.push(format!("{h} m, level {}: {mean:.3} of the near outline", level + 1)) }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
#[test]
fn sheet_ramp_on_dead_wood() {
    for kind in [TreeKind::Oak, TreeKind::Pine, TreeKind::Birch, TreeKind::Beech] {
        let p = TreeParams { texture_size: 256, ..TreeParams::fit(kind, 8., 1).dead() };
        let tree = generate_tree(&p);
        for (level, lod) in tree.lods.iter().enumerate() {
            let m = &lod.wood;
            let mut seen = [0; 2];
            for tri in m.idx.chunks_exact(3) {
                let [a, b, c] = [0, 1, 2].map(|i| tri[i] as usize);
                let (u, v) = (m.uv[b] - m.uv[a], m.uv[c] - m.uv[a]);
                let (p, q) = (m.pos[b] - m.pos[a], m.pos[c] - m.pos[a]);
                let det = u.perp_dot(v);
                if det.abs() < 1e-10 { continue }
                let down = ((q * u.x - p * v.x) * det.signum()).normalize_or_zero();
                let t = m.tan[a];
                let green = m.nrm[a].cross(t.truncate()) * t.w;
                // Read a height ramp rising along V on the upright leader
                // and on its refined roots, away from torn ends and caps.
                let y = m.pos[a].y;
                if !(0.01..1.8).contains(&y) || down.y > -0.5 || green.dot(down).abs() < 0.9 { continue }
                let bump = (m.nrm[a] + green * 0.4).normalize();
                assert!(bump.dot(green) * green.dot(down) < 0., "{kind:?} level {level}, corner {a}, y {y}");
                seen[(y > 0.55) as usize] += 1;
            }
            assert!(seen.iter().all(|&n| n > 0), "{kind:?} level {level}, counts {seen:?}");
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

// The first tube now has split UVs and refined triangles at the foot.
// Once its first vertex has been seen, a fresh range starts a limb.
fn leader_end(m: &MeshData) -> usize {
    let (mut high, mut seen) = (0, false);
    for (i, tri) in m.idx.chunks_exact(3).enumerate() {
        if seen && tri.iter().all(|v| *v > high) {
            return 3 * i;
        }
        high = high.max(*tri.iter().max().unwrap());
        seen |= tri.contains(&0);
    }
    // At level two the leader can be the only remaining wood.
    assert!(seen);
    m.idx.len()
}

#[test]
fn pine_levels_share_bark_height() {
    let tree = generate_tree(&TreeParams {
        texture_size: 256,
        ..TreeParams::fit(TreeKind::Pine, 16., 2)
    });
    let sample = |m: &MeshData| {
        let sides = (1. / m.uv[1].x).round() as usize;
        let mut joins = vec![];
        let mut chest = None;
        let mut prev = (0., 0.);
        for a in (0..m.pos.len() - sides).step_by(sides + 1) {
            let y = m.pos[a..a + sides].iter().map(|p| p.y).sum::<f32>() / sides as f32;
            let v = m.uv[a].y;
            if y > 1.5 && prev.0 <= 1.5 {
                chest = Some(prev.1 + (v - prev.1) * (1.5 - prev.0) / (y - prev.0));
            }
            let span = if y > 2.45 { Vec2::new(0., 28. / 156.) } else { Vec2::X };
            if y > 2.45 && [1., 35., 69., 191., 223.].iter().any(|r| (m.uv[a].x * 256. - r).abs() < 1e-4) {
                joins.push((y, m.uv[a]));
            }
            if (m.uv[a + sides] - m.uv[a] - span).length() > 1e-5 {
                break;
            }
            prev = (y, v);
        }
        (chest.unwrap(), joins, prev.0)
    };
    let (chest, reference, top) = sample(&tree.lods[0].wood);
    assert!((chest - (1. - (1. + 107. * 1.5 / 1.8) / 156.)).abs() < 1e-4);
    assert!(reference.len() >= 5 && reference.iter().any(|j| j.1.x == 69. / 256. && (j.1.y * 156. - 1.).abs() < 1e-4));
    for l in &tree.lods[1..] {
        let (v, joins, end) = sample(&l.wood);
        assert!((v - chest).abs() < 1e-4);
        let shared = top.min(end) - 0.001;
        let below = |j: &&(f32, Vec2)| j.0 < shared;
        assert_eq!(reference.iter().filter(below).count(), joins.iter().filter(below).count());
        for (a, b) in reference.iter().filter(below).zip(joins.iter().filter(below)) {
            assert!((a.0 - b.0).abs() < 0.001 && a.1 == b.1, "wrap moved {a:?} vs {b:?}");
        }
        assert!(joins.iter().any(|j| j.1.x == 69. / 256. && (j.1.y * 156. - 1.).abs() < 1e-4));
    }
}

#[test]
fn pine_levels_keep_lower_stubs_until_level_two() {
    let tree = generate_tree(&TreeParams {
        texture_size: 256,
        ..TreeParams::fit(TreeKind::Pine, 16., 2)
    });
    let counts: Vec<_> = tree
        .lods
        .iter()
        .map(|l| {
            let end = leader_end(&l.wood);
            l.wood.idx[end..]
                .chunks_exact(3)
                .filter(|tri| {
                    tri.iter()
                        .all(|&i| (tree.foot.top * tree.trunk..4.2).contains(&l.wood.pos[i as usize].y))
                })
                .count()
        })
        .collect();
    assert!(
        counts[0] > 0 && (1..=200).contains(&counts[1]) && counts[2] == 0,
        "stub triangles {counts:?}"
    );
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
        // The far pictures end at the soil, so the reference does too.
        let mut wood = l.wood.clone();
        wood.pos.iter_mut().for_each(|p| p.y = p.y.max(-0.04 - 0.38 * p.x.hypot(p.z)));
        let mut near = Turning::draw(&[(&wood, &t.bark.tex), (&l.leaves, t.leaves.as_ref().unwrap())], 1024, t.turning.give, t.turning.from).tex.albedo;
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

/// Every size that `validate` allows grows into a tree, without an endless wait. All others are refused.
#[test]
fn any_size_gives_a_tree() {
    for kind in TreeKind::ALL {
        for (height, spread) in [(0.01, 0.5), (0.5, 0.5), (150.0, 0.5), (10_000.0, 2.0), (12.0, 2.0)] {
            let p = TreeParams { height, spread, texture_size: 64, leaves: 0.2, ..TreeParams::fit(kind, 12.0, 3) };
            assert_eq!(p.validate(), Ok(()));
            let t = generate_tree(&p);
            for m in [&t.lods[0].wood, &t.lods[0].leaves] { clean(m, "a tree of a strange size") }
        }
    }
    for kind in TreeKind::ALL {
        for (height, spread) in [(1e-44, 0.5), (0.0, 0.5), (-3.0, 0.5), (1e14, 0.5), (f32::NAN, f32::NAN), (12.0, 1e9)] {
            assert!(TreeParams { height, spread, ..TreeParams::fit(kind, 12.0, 3) }.validate().is_err(), "{height} m high and {spread} wide");
        }
    }
    // Odd but allowed: a stem as thick as can be, an age that does not fit the height, a crown far too narrow.
    for (height, girth, age, spread) in [(1.0, 0.25, 1.0, 2.0), (40.0, 0.004, 0.0, 0.05), (3.0, 0.03, 1.0, 0.6), (16.0, 0.25, 0.5, 0.02)] {
        let t = generate_tree(&TreeParams { height, girth, spread, age: Some(age), texture_size: 64, ..TreeParams::fit(TreeKind::Pine, 12.0, 3) });
        for l in &t.lods[..2] { for m in [&l.wood, &l.leaves] { clean(m, "a pine of odd shape") } }
    }
    // An age that is no number counts as none.
    let p = TreeParams { texture_size: 64, ..TreeParams::fit(TreeKind::Pine, 12.0, 3) };
    let [odd, none] = [Some(f32::NAN), None].map(|age| generate_tree(&TreeParams { age, ..p.clone() }));
    assert!(odd.lods[0].wood.pos == none.lods[0].wood.pos);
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

/// A far card is large. A picture made for close by would show one tuft or leaf blown up on it. And a crown must not get much greener or thinner where the level changes.
/// Dice choose the sprays that stay, so the mean of twelve trees counts, and no single one may be far off.
/// This adds up every card, also where cards hide each other. For a beech that says too much, so `a_birch_in_leaf_keeps_its_green` checks beeches by what one sees.
#[test]
fn far_cards_show_whole_twigs() {
    use rayon::prelude::*;
    for (kind, h) in [(TreeKind::Pine, 16.), (TreeKind::Oak, 9.5), (TreeKind::Oak, 12.), (TreeKind::Oak, 16.), (TreeKind::Birch, 6.), (TreeKind::Birch, 12.), (TreeKind::Birch, 20.)] {
        let steps: Vec<[f32; 2]> = (1..=12u32).into_par_iter().map(|seed| {
            let t = generate_tree(&TreeParams { texture_size: 512, bark_size: Some(256), ..TreeParams::fit(kind, h, seed) });
            let a = &t.leaves.as_ref().unwrap().albedo;
            let cell = a.size as usize / 4;
            let share: Vec<f32> = (0..16).map(|i| (0..cell * cell).filter(|o| a.mips[0][((i / 4 * cell + o / cell) * a.size as usize + i % 4 * cell + o % cell) * 4 + 3] >= 128).count() as f32 / (cell * cell) as f32).collect();
            let green: Vec<f32> = t.lods.iter().enumerate().map(|(level, l)| {
                let m = &l.leaves;
                m.idx.chunks_exact(3).map(|q| {
                    let [a, b, c] = [0, 1, 2].map(|k| q[k] as usize);
                    let uv = (m.uv[a] + m.uv[b] + m.uv[c]) / 3. * 4.;
                    let slot = uv.y as usize * 4 + uv.x as usize;
                    // Only pines and oaks have pictures of their own for far away.
                    if matches!(kind, TreeKind::Pine | TreeKind::Oak) { assert_eq!(slot >= 10, level > 0, "{kind:?} level {level} uses picture {slot}") }
                    (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).length() * 0.5 * share[slot]
                }).sum()
            }).collect();
            [green[1] / green[0], green[2] / green[1]]
        }).collect();
        for level in [0, 1] {
            let (mean, most) = (steps.iter().map(|s| s[level]).sum::<f32>() / 12., steps.iter().map(|s| s[level]).fold(0., f32::max));
            println!("{kind:?} {h} m, level {level} to {}: {mean:.3} times the green, at most {most:.3}", level + 1);
            assert!((0.7..1.15).contains(&mean) && most < 1.25, "{kind:?} {h} m has {mean:.3} times the green from level {level} to {}, at most {most:.3}: too great a step", level + 1);
        }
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
#[test]
fn bark_size_is_independent_and_repeatable() {
    for kind in [TreeKind::Pine, TreeKind::Oak] {
        let p = TreeParams {
            texture_size: 256,
            ..TreeParams::fit(kind, 12., 3)
        };
        let a = generate_tree(&p);
        let q = TreeParams { bark_size: Some(256), ..p };
        let b = generate_tree(&q);
        let c = generate_tree(&q);
        assert_eq!((a.bark.tex.albedo.size, b.bark.tex.albedo.size), (512, 256));
        assert_eq!(a.leaves.unwrap().albedo.mips, b.leaves.unwrap().albedo.mips);
        assert_eq!(b.bark.tex.albedo.mips, c.bark.tex.albedo.mips);
        assert_eq!(b.bark.tex.normal.mips, c.bark.tex.normal.mips);
        assert_eq!(b.bark.tex.orm.mips, c.bark.tex.orm.mips);
        assert_eq!(b.lods[0].wood.pos, c.lods[0].wood.pos);
        for level in 1..=2 {
            assert_eq!(a.lods[level].wood.pos, b.lods[level].wood.pos)
        }
    }
}

#[test]
fn grown_foot_mesh_tracks_the_bark() {
    for p in [TreeParams::fit(TreeKind::Oak, 12., 1), TreeParams::fit(TreeKind::Pine, 16., 2)] {
        let t = generate_tree(&p);
        let m = &t.lods[0].wood;
        let mut faces = 0;
        for tri in m.idx[..leader_end(m)].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|i| tri[i] as usize);
            let n = (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]);
            assert!(n.dot(m.nrm[a] + m.nrm[b] + m.nrm[c]) > 0., "fold at {:?}", m.pos[a]);
            faces += 1;
        }
        // Both of these leaders have 4648 faces after root refinement,
        // before carving. The library test measures the extra faces directly.
        let base = 4648;
        assert!((base + 1..=base + 2000).contains(&faces), "{faces} leader faces");
        let n = t.bark.tex.albedo.size;
        assert_eq!((n, t.bark.tex.albedo.height), (2048, 1248));
        let bytes: usize = (0..t.bark.tex.albedo.mips.len()).map(|level| {
            3 * artifactgen::mesh::TexFormat::Bc7.bytes((2048 >> level).max(1), (1248 >> level).max(1))
        }).sum();
        assert!(bytes < 10 * 1024 * 1024);
        // Matching the average on both sides must not smooth the entire
        // face of the last row into a horizontal line at the join.
        let variation = |row: usize| {
            let w = n as usize;
            let pixels = &t.bark.tex.normal.mips[0][row * 4 * w..(row + 1) * 4 * w];
            pixels.windows(5).step_by(4).map(|p| p[0].abs_diff(p[4]) as f32).sum::<f32>() / (w - 1) as f32
        };
        let edge = 31 * n as usize / 256;
        let (at, below) = (variation(edge), variation(edge + 1));
        println!("{:?} normal variation at join {at:.1}, below {below:.1}", p.kind);
        assert!(at > below * 0.4, "smooth belt at the foot join");
        // The foot runs once around the stem. Every row has a fixed
        // height above ground even when the upper bands change.
        let sides = (1. / m.uv[1].x).round() as usize;
        let rows = 124. * 8.;
        for a in (3..18).map(|i| i * (sides + 1)) {
            let y = m.pos[a..a + sides].iter().map(|p| p.y).sum::<f32>() / sides as f32;
            let v = (1. - m.uv[a].y) * t.bark.tex.albedo.height as f32;
            assert!((m.uv[a + sides].x - m.uv[a].x - 1.).abs() < 1e-5);
            assert!(v >= 8. - 0.01 && v <= 8. + rows);
            let target = 8. + 856. * y.min(1.8) / 1.8 + 136. * (y - 1.8).max(0.) / 0.7;
            if p.kind == TreeKind::Pine {
                assert!((v - target).abs() < 0.01);
            } else {
                // The flared oak spends extra rows over its steep roots.
                assert!(v >= 8. + rows * y / (t.foot.top * t.trunk) - 0.01);
            }
        }
    }
}

/// Corners at one place become one, so open edges are real holes. Returns places and triangles.
fn welded(m: &MeshData) -> (Vec<Vec3>, Vec<[usize; 3]>) {
    let mut seen = std::collections::BTreeMap::new();
    let mut pos = vec![];
    let ids: Vec<usize> = m.pos.iter().map(|p| *seen.entry(p.to_array().map(|x| (x * 1e5).round() as i64)).or_insert_with(|| { pos.push(*p); pos.len() - 1 })).collect();
    (pos, m.idx.chunks_exact(3).map(|t| [0, 1, 2].map(|k| ids[t[k] as usize])).collect())
}
fn feet() -> impl Iterator<Item = (TreeKind, TreeAsset)> {
    TreeKind::ALL.into_iter().flat_map(|kind| (1..4).map(move |seed| {
        (kind, generate_tree(&TreeParams { texture_size: 64, leaves: 0., ..TreeParams::fit(kind, 9., seed) }))
    }))
}
#[test]
fn tree_feet_end_deep_and_stay_whole() {
    for (kind, t) in feet() {
        for (level, l) in t.lods.iter().enumerate() {
            // The stem with its roots. A limb starts open inside the stem, and low limbs of an oak do so beside the foot.
            let end = leader_end(&l.wood);
            let (pos, tris) = welded(&MeshData { idx: l.wood.idx[..end].to_vec(), ..l.wood.clone() });
            let mut edges = std::collections::BTreeMap::new();
            for t in &tris {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    if a != b { *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1 }
                }
            }
            let near = |p: Vec3| p.x.hypot(p.z) < t.trunk * 9. && p.y < t.trunk * 6.;
            let deep = l.wood.bounds().0.y;
            for ((a, b), n) in edges {
                if n != 1 || !near(pos[a]) || !near(pos[b]) { continue }
                for p in [pos[a], pos[b]] {
                    assert!(p.y < deep + 0.001, "{kind:?} level {level}: a hole at {p:?}");
                    // The worst slope of 20 degrees falls straight towards this end.
                    assert!(p.y < -0.364 * p.x.hypot(p.z), "{kind:?} level {level}: a root ends in the air at {p:?}");
                }
            }
        }
    }
}
/// The open start of a limb must hide inside the wood it grows from. Seen from inside closed wood, its faces fill the whole sphere.
#[test]
fn oak_limbs_start_inside_other_wood() {
    let mut bad = vec![];
    // The default oaks, and one that is wider and thicker.
    let fit = |seed| TreeParams { texture_size: 64, leaves: 0., ..TreeParams::fit(TreeKind::Oak, 12., seed) };
    for (seed, p) in (1..5).map(|s| (s, fit(s))).chain([(1, TreeParams { spread: 1.17, girth: 0.088, ..fit(1) })]) {
        let t = generate_tree(&p);
        for (level, l) in t.lods.iter().enumerate().take(2) {
            let (pos, mut tris) = welded(&l.wood);
            // Two corners at one place can round to two numbers. Join them, or a closed skin seems to have a slit.
            let mut order: Vec<usize> = (0..pos.len()).collect();
            order.sort_by(|a, b| pos[*a].x.total_cmp(&pos[*b].x));
            let mut same: Vec<usize> = (0..pos.len()).collect();
            for (n, &a) in order.iter().enumerate() {
                for &b in order[n + 1..].iter().take_while(|b| pos[**b].x - pos[a].x < 2e-5) { if pos[a].distance(pos[b]) < 2e-5 { same[b] = same[a] } }
            }
            for t in &mut tris { *t = t.map(|i| same[i]) }
            let mut part: Vec<usize> = (0..pos.len()).collect();
            fn top(part: &mut [usize], mut i: usize) -> usize { while part[i] != i { part[i] = part[part[i]]; i = part[i] } i }
            for t in &tris { for k in 1..3 { let (a, b) = (top(&mut part, t[0]), top(&mut part, t[k])); part[a] = b } }
            let part: Vec<usize> = (0..pos.len()).map(|i| top(&mut part, i)).collect();
            let mut edges = std::collections::BTreeMap::new();
            for t in &tris { for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] { if a != b { *edges.entry((a.min(b), a.max(b))).or_insert(0) += 1 } } }
            // The open rings. Edges that touch belong to one ring.
            let open: Vec<(usize, usize)> = edges.into_iter().filter(|((a, _), n)| *n == 1 && pos[*a].y > 0.5).map(|(e, _)| e).collect();
            let mut link: Vec<usize> = (0..pos.len()).collect();
            for (a, b) in &open { let (a, b) = (top(&mut link, *a), top(&mut link, *b)); link[a] = b }
            let mut rings = std::collections::BTreeMap::<usize, std::collections::BTreeSet<usize>>::new();
            for (a, b) in &open { rings.entry(top(&mut link, *a)).or_default().extend([*a, *b]) }
            for ring in rings.into_values() {
                let own = part[*ring.first().unwrap()];
                let mid = ring.iter().map(|i| pos[*i]).sum::<Vec3>() / ring.len() as f32;
                let wide = ring.iter().map(|i| pos[*i].distance(mid)).fold(0., f32::max);
                // Thin twigs may start at the skin. Nobody sees that.
                if wide < 0.03 { continue }
                let out = ring.iter().filter(|i| {
                    let p = pos[**i].lerp(mid, 0.04);
                    let full: f32 = tris.iter().filter(|t| part[t[0]] != own).map(|t| {
                        let [a, b, c] = t.map(|k| pos[k] - p);
                        let (x, y, z) = (a.length(), b.length(), c.length());
                        2. * a.dot(b.cross(c)).atan2(x * y * z + a.dot(b) * z + b.dot(c) * x + c.dot(a) * y)
                    }).sum();
                    full.abs() < 2. * std::f32::consts::PI
                }).count();
                if out > 0 { bad.push(format!("seed {seed}, level {level}: {out} of {} corners of a limb {:.0} cm thick stick out at {mid:.2}", ring.len(), wide * 200.)) }
            }
        }
    }
    assert!(bad.is_empty(), "{} open ends: {bad:#?}", bad.len());
}
#[test]
fn tree_feet_are_uneven_and_alike_on_all_levels() {
    for (kind, t) in feet() {
        let foot = &t.foot;
        let (lo, hi) = foot.roots.iter().fold((f32::MAX, 0f32), |(a, b), r| (a.min(r.reach - 1.), b.max(r.reach - 1.)));
        assert!(foot.roots.len() >= 2 && hi > 1.25 * lo, "{kind:?}: even roots {:?}", foot.roots);
        for (level, l) in t.lods.iter().enumerate() {
            for p in l.wood.pos.iter().filter(|p| p.y < 0.01 * t.trunk) {
                // Every corner lies on the one surface, whatever the level.
                let a = p.x.atan2(p.z);
                let (r, want) = (p.x.hypot(p.z) / foot.base, foot.outline(a, p.y / foot.base));
                assert!((r - want).abs() < 0.03, "{kind:?} level {level}: {r} for {want}");
            }
        }
    }
    let bare = generate_tree(&TreeParams { roots: 0., texture_size: 64, leaves: 0., ..TreeParams::fit(TreeKind::Oak, 9., 1) });
    assert!(bare.foot.roots.is_empty());
    let wide = bare.lods[0].wood.pos.iter().filter(|p| p.y < 0.01).map(|p| p.x.hypot(p.z)).fold(0., f32::max);
    assert!(wide < bare.trunk * 1.02, "a foot without roots is {wide} m wide");
}
#[test]
fn tree_feet_keep_their_bark_even() {
    // A beech is the hardest: its roots lie flat at the soil. So it stands here with more seeds, and young too.
    let beeches = [6., 9., 14., 20.].into_iter().flat_map(|h| (1..=12).map(move |seed| (h, seed))).map(|(h, seed)| (TreeKind::Beech, generate_tree(&TreeParams { texture_size: 64, leaves: 0., ..TreeParams::fit(TreeKind::Beech, h, seed) })));
    for (kind, t) in feet().chain(beeches) {
        if kind == TreeKind::Pine { continue } // its rows are fixed tiles
        let m = &t.lods[0].wood;
        // Metres of wood for one repeat of bark, round the stem and along it, on everything above the soil.
        let (mut round, mut along) = (vec![], vec![]);
        // Low limbs on an old oak can emerge below the top of the
        // flare. Only the leader carries the root surface and its UVs.
        for tri in m.idx[..leader_end(m)].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| tri[k] as usize);
            let (p, q, r) = (m.pos[a], m.pos[b], m.pos[c]);
            let y = (p.y + q.y + r.y) / 3.;
            if y < 0. || y > t.foot.top * t.trunk || p.x.hypot(p.z) > 4. * t.trunk { continue }
            let (e, f, g, h) = (q - p, r - p, m.uv[b] - m.uv[a], m.uv[c] - m.uv[a]);
            let det = g.x * h.y - h.x * g.y;
            if det.abs() < 1e-9 { continue }
            round.push(((e * h.y - f * g.y) / det).length());
            along.push(((f * g.x - e * h.x) / det).length());
        }
        let spread = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); [v[v.len() / 50], v[v.len() / 2], v[v.len() * 49 / 50]] };
        let (round, along) = (spread(&mut round), spread(&mut along));
        // A foot is longer round than its stem, so its bark must be wider. But no spot may be much wider than the rest of its ring.
        let spots: Vec<Vec2> = (0..=720).map(|i| { let a = i as f32 / 720. * std::f32::consts::TAU; Vec2::from_angle(a) * t.foot.outline(a, 0.) }).collect();
        let wider = spots.windows(2).map(|p| p[0].distance(p[1])).sum::<f32>() / std::f32::consts::TAU;
        println!("{kind:?} foot {wider:.2} times round the stem; metres a repeat: round {round:.2?}, along {along:.2?}");
        // The bark map gives the lowest 1.8 m of a trunk more pixels than the wood above. On a trunk this thick the part we look at here
        // reaches past that seam, so the bark above it measures wider on purpose. The worst of the twelve beeches of 20 m had 1.321 when this was written.
        let limit = if kind == TreeKind::Beech && t.foot.top * t.trunk > 1.8 { 1.33 } else { 1.2 };
        assert!(along[2] < limit * along[1] && round[2] < 1.2 * wider * round[0], "{kind:?}, trunk {:.2}: stretched bark, round {round:?}, along {along:?}", t.trunk);
    }
}

#[test]
fn tree_feet_have_no_waist() {
    for (kind, t) in feet() {
        // From every side: the stem never gets narrower on the way down.
        for i in 0..18 {
            let v = i as f32 / 18. * std::f32::consts::PI;
            let mut last = 2.;
            for j in 0..=60 {
                let y = t.foot.top * (1. - j as f32 / 60.);
                let (l, r) = (0..240).map(|k| { let a = k as f32 / 240. * std::f32::consts::TAU; t.foot.outline(a, y) * (a - v).cos() }).fold((0f32, 0f32), |(l, r), x| (l.min(x), r.max(x)));
                assert!(r - l > last - 0.01, "{kind:?}: a waist, {last} to {} at height {y}", r - l);
                last = r - l;
            }
        }
        // Oak and pine hold that for every single line down the bark. Beech roots may waver aside.
        for i in 0..if matches!(kind, TreeKind::Oak | TreeKind::Pine) { 360 } else { 0 } {
            let a = i as f32 / 360. * std::f32::consts::TAU;
            let mut last = 1.;
            for j in 0..=200 {
                let y = t.foot.top - (t.foot.top + t.foot.depth) * j as f32 / 200.;
                let r = t.foot.outline(a, y);
                assert!(r > last - 0.0005, "{kind:?}: narrower going down, {last} to {r} at height {y}");
                last = r;
            }
        }
    }
    // Tiny and huge settings end, and stay close to a plain stem or stay finite.
    // The strong settings try 60 trees: a few seeds run out much further than the first.
    let cases = [0., 1e-20, 1e-6, 0.01, 1.5, 50.].into_iter().flat_map(|r| (1..=if r > 1. { 60 } else { 1 }).map(move |seed| (r, seed)));
    for (kind, (roots, seed)) in TreeKind::ALL.into_iter().flat_map(|k| cases.clone().map(move |c| (k, c))) {
        let foot = generate_tree(&TreeParams { roots, texture_size: 64, leaves: 0., ..TreeParams::fit(kind, 3., seed) }).foot;
        let wide = (0..360).map(|i| foot.outline(i as f32 / 57.3, 0.)).fold(0., f32::max);
        // Under the soil too, a tiny setting is as good as none.
        let under = (0..360).map(|i| foot.outline(i as f32 / 57.3, -foot.depth)).fold(0., f32::max);
        assert!(roots > 1e-6 || under < 1.02, "{kind:?} {seed}, roots {roots}: {under} wide under the soil");
        assert!(foot.depth >= 0.364 * under, "{kind:?} {seed}, roots {roots}: {under} wide at only {} deep", foot.depth);
        assert!(foot.depth.is_finite() && wide < 1.05 + 5. * roots.min(3.) / 0.6, "{kind:?} {seed}, roots {roots}: {wide} wide, {} deep", foot.depth);
    }
}
/// The roots of a beech run into the stem at a sharp angle. There a few small faces look away from the light of their corners, nearly all of them
/// under the soil. This is a known weakness, and this test keeps it from growing. None would be better.
#[test]
fn a_beech_foot_turns_no_more_faces_than_it_did() {
    let (mut above, mut below, mut seen) = (0, 0, 0);
    for seed in 1..=12 {
        let t = generate_tree(&TreeParams { texture_size: 64, leaves: 0., ..TreeParams::fit(TreeKind::Beech, 9., seed) });
        let m = &t.lods[0].wood;
        for tri in m.idx[..leader_end(m)].chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| tri[k] as usize);
            let y = (m.pos[a].y + m.pos[b].y + m.pos[c].y) / 3.;
            if y > 0.9 { continue }
            seen += 1;
            if (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).dot(m.nrm[a] + m.nrm[b] + m.nrm[c]) <= 0. { if y > 0. { above += 1 } else { below += 1 } }
        }
    }
    println!("twelve beech feet, {seen} faces: {above} turned above the soil, {below} under it");
    assert!(seen > 20000 && above <= 2 && below <= 9, "{above} faces turned above the soil and {below} under it, 2 and 9 allowed");
}
#[test]
fn tree_feet_have_no_folds_and_keep_their_roots() {
    for (kind, t) in feet() {
        let mut soil = vec![];
        for (level, l) in t.lods.iter().enumerate() {
            let m = &l.wood;
            let (pos, tris) = welded(m);
            let near = |t: &[usize; 3]| t.iter().all(|&i| pos[i].y < 0.9);
            let mut ways = std::collections::BTreeMap::new();
            let (mut seen, mut turned) = (0, 0);
            for (k, tri) in tris.iter().enumerate().filter(|t| near(t.1)) {
                let [a, b, c] = tri.map(|i| pos[i]);
                let face = (b - a).cross(c - a);
                let out: Vec3 = m.idx[k * 3..k * 3 + 3].iter().map(|&i| m.nrm[i as usize]).sum();
                // Unrolled round the stem, every triangle must keep its way round: that is what no fold means.
                let turn = |p: Vec3| { let d = Vec2::new(p.z, p.x).angle_to(Vec2::new(a.z, a.x)); Vec2::new(-d, p.y - a.y) };
                let flat = turn(b).perp_dot(turn(c));
                for (a, b) in [(tri[0], tri[1]), (tri[1], tri[2]), (tri[2], tri[0])] { *ways.entry((a, b)).or_insert(0) += 1 }
                assert!(face.length() > 1e-8 && flat > 0., "{kind:?} level {level}: a folded or empty triangle, {a:?} {b:?} {c:?}, unrolled {flat}");
                // Level 0 follows the light everywhere, level 1 above the soil. With six columns one side spans a whole flank.
                if level == 2 || level == 1 && a.y + b.y + c.y < 0. { continue }
                seen += 1;
                turned += (face.dot(out) <= 0.) as usize;
                if face.dot(out) <= 0. { println!("{kind:?} level {level}: turned by {:.0} degrees, {:.1} square cm, at {:.3?}", face.angle_between(out).to_degrees(), face.length() * 5000., (a + b + c) / 3.) }
            }
            // Level 1 may cut across the bottom of a narrow valley here and there.
            if turned > 0 { println!("{kind:?} level {level}: {turned} of {seen} foot triangles turned from their light") }
            // `a_beech_foot_turns_no_more_faces_than_it_did` counts those of a beech.
            assert!(level == 2 || kind == TreeKind::Beech && level == 0 || turned * 100 <= seen * [0, 2][level.min(1)], "{kind:?} level {level}: {turned} of {seen} turned from their light");
            // Each edge is used once in each direction, so no face is doubled or turned round.
            assert!(ways.values().all(|n| *n == 1), "{kind:?} level {level}: a doubled face");
            // The ring at the soil, corner by corner: does it still reach out along every root?
            let mut ring: Vec<Vec2> = pos.iter().filter(|p| p.y.abs() < 1e-4 && p.x.hypot(p.z) < t.trunk * 9.).map(|p| Vec2::new(p.z, p.x) / t.foot.base).collect();
            ring.sort_by(|a, b| a.to_angle().total_cmp(&b.to_angle()));
            let reach = |a: f32| {
                let d = Vec2::from_angle(a);
                (0..ring.len()).filter_map(|i| {
                    let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
                    let (s, u) = (d.perp_dot(p), d.perp_dot(q));
                    (s <= 0. && u > 0.).then(|| d.dot(p.lerp(q, s / (s - u)))).filter(|r| *r > 0.)
                }).fold(0., f32::max)
            };
            for r in t.foot.roots.iter().filter(|_| level < 2) {
                let tip = |f: &dyn Fn(f32) -> f32| (-30..=30).map(|i| f(r.angle + i as f32 * 0.015)).fold(0., f32::max);
                let (got, want) = (tip(&reach), tip(&|a| t.foot.outline(a, 0.)));
                // A birch has 14 columns at level 1 and none to spare, so a tip can fall between two of them.
                assert!(got > 1. + [0.85, 0.5][level] * (want - 1.), "{kind:?} level {level}: a root reaches {got}, not {want}");
            }
            if kind != TreeKind::Pine {
                // Bark height at the soil for each place round the stem, on roots, flanks and in valleys.
                soil.push(m.pos.iter().zip(&m.uv).filter(|(p, _)| p.y.abs() < 1e-4 && p.x.hypot(p.z) < t.trunk * 9.).map(|(_, uv)| *uv).collect::<Vec<Vec2>>());
            }
        }
        for (level, uvs) in soil.iter().enumerate().skip(1) {
            let mut same = 0;
            for uv in uvs {
                for first in soil[0].iter().filter(|f| (f.x - uv.x).abs() < 1e-4) {
                    same += 1;
                    assert!((first.y - uv.y).abs() < 0.01, "{kind:?} level {level}: the bark slides, {first} against {uv}");
                }
            }
            assert!(same >= 2, "{kind:?} level {level}: only {same} places compared");
        }
    }
}
#[test]
fn far_trees_touch_the_ground_downhill() {
    let slope = 20f32.to_radians().tan();
    // Stout trees and large pictures: on a slim one the whole foot is two texels wide. The last ones have the longest roots of the playground.
    for (kind, seed, girth, roots) in [(TreeKind::Oak, 1, 0., 0.6), (TreeKind::Pine, 2, 0., 0.6), (TreeKind::Beech, 1, 0., 0.6), (TreeKind::Birch, 1, 0., 0.6), (TreeKind::Oak, 1, 0.12, 1.5), (TreeKind::Oak, 2, 0.12, 1.5), (TreeKind::Pine, 2, 0.12, 1.5)] {
        let slim = TreeParams::fit(kind, 12., seed);
        let t = generate_tree(&TreeParams { texture_size: 1024, leaves: 0., roots, girth: if girth > 0. { girth } else { slim.girth * 1.6 }, ..slim });
        // Whatever side is downhill: both frames go down to where a slope meets the longest root.
        let reach = (0..720).map(|i| t.foot.outline(i as f32 / 720. * std::f32::consts::TAU, 0.)).fold(0., f32::max) * t.trunk;
        let (card, turning) = (t.far.mesh.pos[0].y, t.turning.centre.y - t.turning.tall);
        assert!(card.max(turning) < -slope * reach, "{kind:?}: roots go {reach} m out, but the far pictures end at {card} and {turning}");
        // `lit(x, y)` in metres on a side view of `wide` to each side, from `y0` to `y1`. Downhill is to the right, then to the left.
        let check = |what: &str, wide: f32, texel: f32, lit: &dyn Fn(f32, f32) -> bool| {
            let mut far = [0f32; 2];
            for (k, side) in [1f32, -1.].into_iter().enumerate() {
                let mut x = 0.;
                while x < wide {
                    // Wherever wood stands at the soil line, it must go on down to the slope.
                    if lit(side * x, texel) {
                        far[k] = x;
                        let mut y = 0.;
                        while y > texel - slope * x {
                            assert!(lit(side * x, y), "{kind:?}, {what}: air under the foot {x} m out, {} m above the slope", y + slope * x);
                            y -= texel * 0.5;
                        }
                    }
                    x += texel;
                }
            }
            // The true foot, one texel above the soil and seen from its slimmest side, must be there to within a texel or two.
            let width = |v: f32| (0..180).map(|k| { let a = k as f32 / 180. * std::f32::consts::TAU; t.foot.outline(a, texel / t.trunk) * (a - v).cos() }).fold(0., f32::max) * t.trunk;
            let want = (0..36).map(|i| { let v = i as f32 / 36. * std::f32::consts::PI; width(v).max(width(v + std::f32::consts::PI)) }).fold(f32::MAX, f32::min);
            println!("{kind:?}, {what}: a texel is {texel:.3} m, the foot goes {far:.2?} m out, at least {want:.2} expected");
            assert!(want > t.trunk * 1.05 && far[0].max(far[1]) > want - 1.5 * texel, "{kind:?}, {what}: no foot seen, {far:?} m");
        };
        let (m, tex) = (&t.far.mesh, &t.far.tex.albedo);
        let (lo, hi) = (m.pos[0], m.pos[2]);
        let (a, b) = (m.uv[0], m.uv[2]);
        let n = tex.size as f32;
        check("crossed cards", hi.x, 2. * (hi.y - lo.y).max(hi.x - lo.x) / (n * 0.5), &|x, y| {
            let uv = Vec2::new(a.x + (b.x - a.x) * (x - lo.x) / (hi.x - lo.x), a.y + (b.y - a.y) * (y - lo.y) / (hi.y - lo.y));
            let (px, py) = ((uv.x * n) as usize, (uv.y * n) as usize);
            // Outside the card there is only air.
            x.abs() <= hi.x && y >= lo.y && tex.mips[0][(py.min(n as usize - 1) * n as usize + px.min(n as usize - 1)) * 4 + 3] > 127
        });
        let mut turning = t.turning.clone();
        turning.tex.albedo.unpack();
        let (tex, n) = (&turning.tex.albedo, turning.tex.albedo.size as usize);
        let cell = (n / TURNS as usize) as f32;
        let half = cell * (0.5 - Turning::RIM);
        // The last view of the grid looks level, along x.
        check("turning card", turning.wide, 2. * turning.tall.max(turning.wide) / half, &|x, y| {
            let px = n as f32 - cell * 0.5 + x / turning.wide * half;
            let py = n as f32 - cell * 0.5 - (y - turning.centre.y) / turning.tall * half;
            x.abs() <= turning.wide && py < n as f32 - cell * Turning::RIM && tex.mips[0][(py as usize * n + px as usize) * 4 + 3] > 127
        });
    }
}
#[test]
fn tree_feet_end_under_a_slope_in_every_case() {
    let slope = 20f32.to_radians().tan();
    for (kind, dead, roots) in TreeKind::ALL.into_iter().flat_map(|k| [(k, false, 1.5), (k, true, 0.6), (k, true, 1.5)]) {
        let t = generate_tree(&TreeParams { texture_size: 64, leaves: 0., dead, roots, ..TreeParams::fit(kind, 9., 2) });
        for (level, l) in t.lods.iter().enumerate() {
            let low = l.wood.pos.iter().map(|p| p.y).fold(0., f32::min);
            let rim: Vec<&Vec3> = l.wood.pos.iter().filter(|p| p.y < low + 1e-4).collect();
            assert!(rim.len() >= 4 && rim.iter().all(|p| -p.y >= slope * p.x.hypot(p.z)), "{kind:?}, dead {dead}, roots {roots}, level {level}: an end in the air");
        }
    }
}
#[test]
fn a_tiny_tree_keeps_its_leader() {
    for kind in TreeKind::ALL {
        let t = generate_tree(&TreeParams { texture_size: 64, ..TreeParams::fit(kind, 1., 1) });
        for (level, l) in t.lods.iter().enumerate() {
            let top = l.wood.pos.iter().map(|p| p.y).fold(0., f32::max);
            assert!(top > 0.3, "{kind:?} level {level}: the wood ends at {top} m");
        }
    }
}
#[test]
fn trees_are_the_same_on_any_number_of_threads() {
    let make = |threads| rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap().install(|| generate_tree(&TreeParams { texture_size: 128, ..TreeParams::fit(TreeKind::Oak, 6., 3) }));
    let (a, b) = (make(1), make(4));
    assert!(a.foot == b.foot);
    let meshes = |t: &TreeAsset| t.lods.iter().flat_map(|l| [l.wood.clone(), l.leaves.clone()]).chain([t.far.mesh.clone()]).collect::<Vec<_>>();
    for (a, b) in meshes(&a).iter().zip(&meshes(&b)) {
        assert!(a.pos == b.pos && a.nrm == b.nrm && a.uv == b.uv && a.tan == b.tan && a.aux == b.aux && a.idx == b.idx);
    }
    for (a, b) in [(&a.bark.tex, &b.bark.tex), (&a.far.tex, &b.far.tex), (&a.turning.tex, &b.turning.tex)] {
        assert!(a.albedo.mips == b.albedo.mips && a.normal.mips == b.normal.mips && a.orm.mips == b.orm.mips);
    }
}

/// Prints what one can compare between two kinds of computer, to see whether they make the same assets: six oaks, a pine, a birch, a beech, a broken wall with its fallen stones, and where the pieces of a broken rock lie after their fall. Run it with `--nocapture`.
/// The long number changes with the last digit of any corner. `cm` does so only when a corner crosses from one centimetre to the next, which a few in a big tree always do.
/// The counts say whether it is the same asset. `sum` says how far apart two assets with the same number of corners are, and nothing if that number differs: each corner counts with a sign of its own, always the same one, so the sums differ by about as many millimetres as the corners do on the whole.
#[test]
fn assets_have_a_print() {
    fn hash(v: impl Iterator<Item = u32>) -> u64 { v.fold(0xcbf2_9ce4_8422_2325, |h, v| (h ^ v as u64).wrapping_mul(0x100_0000_01b3)) }
    let print = |m: &[&MeshData]| hash(m.iter().flat_map(|m| m.pos.iter().flat_map(|v| v.to_array()).chain(m.uv.iter().flat_map(|v| v.to_array())).map(f32::to_bits).chain(m.idx.iter().copied())));
    let cm = |m: &[&MeshData]| hash(m.iter().flat_map(|m| &m.pos).flat_map(|p| p.to_array()).map(|v| (v * 100.0).round() as i32 as u32));
    let sum = |m: &[&MeshData]| {
        let (mut s, mut n) = ([0f64; 3], 0u32);
        for p in m.iter().flat_map(|m| &m.pos) {
            let sign = if n.wrapping_mul(0x9e37_79b9) >> 31 == 0 { 1.0 } else { -1.0 };
            for (s, v) in s.iter_mut().zip(p.to_array()) { *s += v as f64 * sign }
            n += 1;
        }
        let [x, y, z] = s.map(|v| v * 1000.0 / (n.max(1) as f64).sqrt());
        format!("{n} corners, sum {x:.3} {y:.3} {z:.3} mm")
    };
    let size = |m: &MeshData| { let (lo, hi) = m.bounds(); let d = hi - lo; format!("{:.2} m high, {:.2} by {:.2} m wide", d.y, d.x, d.z) };

    let oaks = [(5.0, 1), (5.0, 9), (9.5, 5), (9.5, 11), (13.5, 1), (13.5, 9)].map(|(h, s)| (TreeKind::Oak, h, s));
    for (kind, h, seed) in oaks.into_iter().chain([(TreeKind::Pine, 16.0, 1), (TreeKind::Birch, 12.0, 1), (TreeKind::Beech, 12.0, 1)]) {
        let make = || generate_tree(&TreeParams { texture_size: 64, ..TreeParams::fit(kind, h, seed) });
        fn all(t: &TreeAsset) -> Vec<&MeshData> { t.lods.iter().flat_map(|l| [&l.wood, &l.leaves]).collect() }
        let t = make();
        let (one, name) = (print(&all(&t)), format!("{kind:?}").to_lowercase());
        println!("{name} print: {h} m, seed {seed}: {one:016x}");
        println!("  wood {}, cm {:016x}", size(&t.lods[0].wood), cm(&all(&t)));
        for (level, l) in t.lods.iter().enumerate() { println!("  level {level}: triangles {} of wood, {} of leaves, {}", l.wood.tris(), l.leaves.tris(), sum(&[&l.wood, &l.leaves])) }
        assert_eq!(one, print(&all(&make())), "{name}, {h} m, seed {seed}");
    }

    let ruin = || { let p = wall(Style::Cut, 0.5); let w = generate_wall(&p); let f = fallen(&p, 4); (w, f) };
    let look = |(w, f): &(Piece, Vec<(&str, Piece, Vec3)>)| print(&w.lods.iter().chain(f.iter().flat_map(|f| &f.1.lods)).map(|l| &l.mesh).collect::<Vec<_>>());
    let r = ruin();
    let one = look(&r);
    println!("wall print: {one:016x}");
    println!("  {}, cm {:016x}", size(&r.0.lods[0].mesh), cm(&r.0.lods.iter().map(|l| &l.mesh).collect::<Vec<_>>()));
    for (level, l) in r.0.lods.iter().enumerate() { println!("  level {level}: triangles {}, {}", l.mesh.tris(), sum(&[&l.mesh])) }
    for (name, b, at) in &r.1 { let m = &b.lods[0].mesh; println!("  {name}: triangles {}, {}, lies at {:.1} mm", m.tris(), sum(&[m]), *at * 1000.0) }
    assert_eq!(one, look(&ruin()), "wall");

    use artifactgen::rock::{RockParams, generate, presets};
    let p = RockParams { texture_size: 64, mesh_resolution: 90, sim_resolution: 80, lods: 3, ..presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1 };
    let whole = generate(&p).unwrap();
    println!("rock print: {:016x}", print(&whole.lods.iter().map(|l| &l.mesh).collect::<Vec<_>>()));
    println!("  {}", size(&whole.lods[0].mesh));
    for (level, l) in whole.lods.iter().enumerate() { println!("  level {level}: triangles {}, {}", l.mesh.tris(), sum(&[&l.mesh])) }
    // The pieces tumble for up to six seconds, so a small difference has time to grow.
    // `pieces_land` in carve.rs asks for the same fall twice.
    let s = p.shatter(5, 1).unwrap();
    let (rest, falls) = s.fall(Vec3::Z, Default::default(), Vec3::ZERO, |_, _| 0.0, 1);
    for (i, (q, f)) in std::iter::once((&s.rest, &rest)).chain(s.pieces.iter().zip(&falls)).enumerate() {
        let (at, turn) = *f.last().unwrap();
        println!("  piece {i}: {:.3} percent of the rock, lies after {} pictures at {:.1} mm, its foot points to {:.3}", q.share * 100.0, f.len(), at * 1000.0, turn * Vec3::NEG_Y);
    }
    assert!(s.pieces.len() > 2, "{} pieces are no pile", s.pieces.len());
}

#[test]
fn pine_foot_has_texels_on_both_axes() {
    let t = generate_tree(&TreeParams::fit(TreeKind::Pine, 16., 2));
    let m = &t.lods[0].wood;
    let n = t.bark.tex.albedo.size as f32;
    let height = t.bark.tex.albedo.height as f32;
    // Every triangle of the stem and its foot, from the soil to chest height. No branch starts that low.
    let (mut around, mut along) = (vec![], vec![]);
    for tri in m.idx[..leader_end(m)].chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| tri[k] as usize);
        let y = (m.pos[a].y + m.pos[b].y + m.pos[c].y) / 3.;
        if !(0. ..1.55).contains(&y) { continue }
        let (e, f, g, h) = (m.pos[b] - m.pos[a], m.pos[c] - m.pos[a], m.uv[b] - m.uv[a], m.uv[c] - m.uv[a]);
        let det = g.x * h.y - h.x * g.y;
        assert!(det.abs() > 1e-12, "a triangle without bark at height {y}");
        around.push(n / ((e * h.y - f * g.y) / det).length());
        along.push(height / ((f * g.x - e * h.x) / det).length());
    }
    assert!(around.len() > 1000, "only {} triangles measured", around.len());
    let least = |v: &mut Vec<f32>| { v.sort_by(f32::total_cmp); (v[0], v[v.len() / 50], v[v.len() / 2]) };
    let (all_round, all_along) = (least(&mut around), least(&mut along));
    println!("texels per metre, least, 2 percent and middle: round {all_round:.0?}, up {all_along:.0?}");
    let (around, along) = (all_round.1, all_along.1);
    // The atlas spends 856 rows on 1.8 m. Check the steep flanks too.
    // At least 98% of the triangles must keep 2 mm per texel around
    // the flare and about 4.2 mm up it. Check chest height separately.
    assert!(around >= 500. && along >= 240., "texels per metre around {around}, up {along}");
}

/// The roots of an oak keep their places and only grow. They once followed the strongest limb of the day, and all swapped places when two limbs swapped ranks.
#[test]
fn the_foot_of_an_oak_never_hops() {
    use rayon::prelude::*;
    (1..=12u32).into_par_iter().for_each(|seed| {
        let mut was: Option<Vec<f32>> = None;
        let mut roots = None;
        // At 0.326 and at 0.352 seed 5 once had a hop.
        for age in [0.0, 0.1, 0.2, 0.3, 0.326, 0.347, 0.352, 0.357, 0.45, 0.6, 0.75, 0.9, 1.0] {
            let p = TreeParams { texture_size: 64, leaves: 0.0, ..TreeParams::fit(TreeKind::Oak, 12.0, seed).aged(age) };
            let t = generate_tree(&p);
            let now: Vec<f32> = (0..96).map(|i| t.foot.outline(i as f32 / 96.0 * std::f32::consts::TAU, 0.0) * t.foot.base / p.height).collect();
            if let Some(was) = &was { for (a, b) in was.iter().zip(&now) { assert!(b >= &(a - 1e-4), "seed {seed}: the foot gets smaller at age {age}, from {a:.4} to {b:.4} of the height") } }
            // In stem radii they are the same at every age, so between two close ages nothing can hop.
            let all = t.foot.roots.clone();
            if let Some(first) = &roots { assert_eq!(first, &all, "seed {seed}: other roots at age {age}") }
            roots.get_or_insert(all);
            was = Some(now);
        }
    });
}
/// The limbs of its old age decide where the roots of a pine go. They once followed the strongest limb of the day: at some height between 8 and 14 m all roots of every seed turned at once, by up to 2.9 percent of the height.
#[test]
fn the_foot_of_a_pine_never_hops() {
    use rayon::prelude::*;
    let worst = (1..=12u32).into_par_iter().map(|seed| {
        let mut was: Option<Vec<f32>> = None;
        (0..=68).map(|i| 3.0 + i as f32 * 0.25).fold((0f32, seed, 0f32), |worst, height| {
            let t = generate_tree(&TreeParams { texture_size: 64, bark_size: Some(256), leaves: 0.0, ..TreeParams::fit(TreeKind::Pine, height, seed) });
            let now: Vec<f32> = (0..96).map(|i| t.foot.outline(i as f32 / 96.0 * std::f32::consts::TAU, 0.0) * t.foot.base / height).collect();
            let hop = was.iter().flat_map(|w| w.iter().zip(&now)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            was = Some(now);
            if hop > worst.0 { (hop, seed, height) } else { worst }
        })
    }).max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    println!("farthest step of a pine's foot: {:.4} of the height, seed {} at {} m", worst.0, worst.1, worst.2);
    assert!(worst.0 < 0.01, "the foot of seed {} hops by {:.4} of the height at {} m", worst.1, worst.0, worst.2);
}
/// No step turns a root: not the first one, when a game takes a fitted pine and sets only its age, and not the last one to old age. Whoever chose the width and the stem.
#[test]
fn the_roots_of_a_pine_stay_on_the_first_and_the_last_step() {
    use rayon::prelude::*;
    let trees: Vec<(u32, f32, usize)> = (1..=12).flat_map(|s| [8.0, 11.0, 26.0].into_iter().flat_map(move |h| (0..5).map(move |k| (s, h, k)))).collect();
    let most = trees.into_par_iter().map(|(seed, h, k)| {
        let fit = TreeParams::fit(TreeKind::Pine, h, seed);
        let foot = |age: Option<f32>| {
            let p = match k {
                // Only the age set by hand, on the figure of the fitted tree.
                0 => TreeParams { age, ..fit.clone() },
                1 => age.map_or(fit.clone(), |a| fit.clone().aged(a)),
                2 => TreeParams { age, spread: 0.25, girth: 0.05, ..fit.clone() },
                3 => TreeParams { age, spread: 0.9, girth: 0.015, ..fit.clone() },
                // By chance the figure of a tree of age 0.5.
                _ => TreeParams { age, spread: 0.51, girth: 0.0255, ..fit.clone() },
            };
            let t = generate_tree(&TreeParams { texture_size: 64, bark_size: Some(256), leaves: 0.0, ..p });
            (0..96).map(|i| t.foot.outline(i as f32 / 96.0 * std::f32::consts::TAU, 0.0)).collect::<Vec<f32>>()
        };
        // The age it has by itself, and one step beside it.
        let next = if h == 8.0 { 0.001 } else if h == 11.0 { 0.501 } else { 0.999 };
        let feet = [None, Some(next), Some(0.499), Some(0.5), Some(0.501), Some(0.999), Some(1.0)].map(foot);
        assert!(feet[6].iter().any(|r| *r > 1.3), "seed {seed}, {h} m, case {k}: no roots");
        [(0, 1), (2, 3), (3, 4), (5, 6)].map(|(a, b)| {
            let hop = feet[a].iter().zip(&feet[b]).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max);
            assert!(hop < 0.05, "seed {seed}, {h} m, case {k}, step {a} to {b}: the foot hops by {hop:.3} of its radius");
            hop
        }).into_iter().fold(0.0, f32::max)
    }).reduce(|| 0.0, f32::max);
    println!("farthest step of a pine's foot, whatever is set by hand: {most:.4} of its radius");
}
