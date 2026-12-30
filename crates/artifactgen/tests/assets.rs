//! Every generator must give clean, repeatable meshes, and the GLB files must be well formed.
use artifactgen::MeshData;
use artifactgen::cover::{Cap, Cone, CoverParams, Fungus, GroundParams, Species, generate_cover, generate_ground};
use artifactgen::export::{GlbPart, write_glb};
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::{FamilyParams, RockAsset, RockError, RockKind, RockParams, generate, generate_cached, generate_detail, generate_family, presets};

fn clean(m: &MeshData, what: &str) {
    assert!(m.tris() > 0, "{what}: empty");
    let n = m.pos.len();
    assert!(m.nrm.len() == n && m.uv.len() == n && m.tan.len() == n, "{what}: uneven attributes");
    assert!(m.idx.iter().all(|i| (*i as usize) < n), "{what}: index out of range");
    for i in 0..n {
        assert!(m.pos[i].is_finite() && m.uv[i].is_finite() && m.tan[i].is_finite(), "{what}: not finite at {i}");
        assert!((m.nrm[i].length() - 1.0).abs() < 0.02, "{what}: normal {:?}", m.nrm[i]);
        assert!((m.tan[i].truncate().length() - 1.0).abs() < 0.02, "{what}: tangent {:?}", m.tan[i]);
    }
}
fn small(r: RockParams) -> RockParams {
    RockParams { sim_resolution: 56, mesh_resolution: 72, texture_size: 256, ..r }
}
#[test]
fn every_rock_preset_is_clean() {
    for (name, p) in presets() {
        let r = generate(&small(p)).unwrap();
        for l in &r.lods {
            clean(&l.mesh, name);
            assert_eq!(l.mesh.open_edges(), 0, "{name} has holes");
        }
        let last = r.lods.last().unwrap().mesh.tris();
        assert!((100..=400).contains(&last), "{name}: {last} triangles far away");
    }
}
#[test]
fn every_species_is_clean() {
    for s in Species::ALL {
        for v in &generate_cover(&CoverParams { species: s, variants: 2, ..Default::default() }).variants {
            v.iter().for_each(|m| clean(m, &format!("{s:?}")));
        }
    }
}
#[test]
fn every_mushroom_and_cone_is_clean() {
    let mut all: Vec<CoverParams> = Fungus::ALL.map(|fungus| CoverParams { species: Species::Mushroom, fungus, ..Default::default() }).into();
    all.extend(Cap::ALL.map(|c| CoverParams { species: Species::Mushroom, cap: Some(c), damage: 1.0, dryness: 1.0, ..Default::default() }));
    all.extend(Cone::ALL.into_iter().flat_map(|cone| [0.0, 1.0].map(|open| CoverParams { species: Species::Cones, cone, open, damage: 1.0, ..Default::default() })));
    for p in all {
        let mut c = generate_cover(&CoverParams { variants: 3, ..p });
        for m in c.variants.iter_mut().flatten() {
            clean(m, &format!("{:?} {:?} {:?}", c.params.fungus, c.params.cap, c.params.cone));
            assert_eq!(m.face_normals(), 0);
            let (lo, hi) = m.bounds();
            assert!(lo.y > -0.03 && hi.y < 0.45 && hi.x - lo.x < 0.5, "{:?}: {lo} {hi}", c.params);
        }
    }
}
#[test]
fn every_winter_turf_plant_is_clean() {
    let mut all: Vec<CoverParams> = [Species::RoughGrass, Species::Cranesbill, Species::Oxtongue].into_iter().flat_map(|species| [0.0, 1.0].map(|x| CoverParams { species, dryness: x, damage: x, rust: x, bloom: x, dew: x, ..Default::default() })).collect();
    all.extend(artifactgen::cover::Tree::ALL.map(|t| CoverParams { species: Species::LeafLitter, tree: Some(t), ..Default::default() }));
    for p in all {
        let mut c = generate_cover(&CoverParams { variants: 3, ..p });
        for m in c.variants.iter_mut().flatten() {
            clean(m, &format!("{:?} {:?}", c.params.species, c.params.tree));
            assert_eq!(m.face_normals(), 0);
            let (lo, hi) = m.bounds();
            assert!(lo.y > -0.03 && hi.y < 0.45 && hi.x - lo.x < 0.8, "{:?}: {lo} {hi}", c.params);
        }
    }
}
#[test]
fn same_seed_same_rock() {
    let p = small(presets()[0].1.clone());
    let (a, b, c) = (generate(&p).unwrap(), generate(&p).unwrap(), generate(&RockParams { seed: p.seed + 1, ..p.clone() }).unwrap());
    assert!(a.lods[0].mesh.pos == b.lods[0].mesh.pos && a.lods[0].tex.albedo.mips == b.lods[0].tex.albedo.mips);
    assert!(a.lods[0].mesh.pos != c.lods[0].mesh.pos);
}
fn check_glb(change: impl FnOnce(&mut MeshData, &mut artifactgen::PbrTextures), field: &str) {
    use artifactgen::export::{GlbMaterial, GlbNode, glb_bytes};
    let mut g = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 8, ..Default::default() });
    change(&mut g.mesh, &mut g.tex);
    let mat = GlbMaterial { name: "soil".into(), tex: &g.tex, double_sided: false };
    let node = GlbNode { name: "hill".into(), mesh: &g.mesh, material: 0, at: Vec3::ZERO };
    let err = glb_bytes(&[mat], &[node]).err().expect("invalid GLB input accepted");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
    assert!(err.to_string().contains(field), "{err}");
}

#[test]
fn glb_checks_vertex_streams_against_positions() {
    check_glb(|m, _| m.tan.clear(), "hill TANGENT");
    check_glb(|m, _| { m.tan.pop(); }, "hill TANGENT");
    check_glb(|m, _| { m.nrm.pop(); }, "hill NORMAL");
    check_glb(|m, _| m.uv.push(Vec2::ZERO), "hill TEXCOORD_0");
}

#[test]
fn glb_checks_each_texture_before_png() {
    use artifactgen::TexFormat::{Bc5, Bc7};
    check_glb(|_, t| t.normal.compress(Bc5), "soil normal");
    check_glb(|_, t| t.orm.compress(Bc7), "soil orm");
    check_glb(|_, t| t.albedo.compress(Bc7), "soil albedo");
    check_glb(|_, t| t.normal.mips.clear(), "soil normal");
    check_glb(|_, t| { t.orm.mips[0].pop(); }, "soil orm");
}

#[test]
fn glb_is_well_formed() {
    let g = generate_ground(&GroundParams { texture_size: 256, mesh_cells: 20, ..Default::default() });
    clean(&g.mesh, "ground");
    let f = std::env::temp_dir().join(format!("artifactgen_{}.glb", std::process::id()));
    write_glb(&f, &[GlbPart { mesh: &g.mesh, tex: &g.tex, double_sided: false }]).unwrap();
    let b = std::fs::read(&f).unwrap();
    std::fs::remove_file(&f).unwrap();
    let u = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize;
    assert_eq!(&b[..4], b"glTF");
    assert_eq!(u(8), b.len());
    let js: serde_json::Value = serde_json::from_slice(&b[20..20 + u(12)]).unwrap();
    let bin = u(20 + u(12));
    for v in js["bufferViews"].as_array().unwrap() {
        assert!(v["byteOffset"].as_u64().unwrap() + v["byteLength"].as_u64().unwrap() <= bin as u64);
    }
    assert_eq!(js["accessors"][0]["count"].as_u64().unwrap() as usize, g.mesh.pos.len());
}

/// A triangle that faces away from its own normals is lit from the wrong side.
#[test]
fn plants_face_their_normals() {
    for species in Species::ALL {
        let mut c = generate_cover(&CoverParams { species, variants: 2, ..Default::default() });
        for m in c.variants.iter_mut().flatten() {
            assert_eq!(m.face_normals(), 0, "{species:?}");
        }
    }
}

/// A game asks for metres and must get them, sealed, at every level.
#[test]
fn rocks_fill_their_box() {
    for (i, kind) in RockKind::ALL.into_iter().enumerate() {
        for b in [[0.04, 0.02, 0.03], [0.2, 0.12, 0.15], [2.4, 1.5, 1.9], [7.0, 8.2, 6.7], [0.8, 3.0, 0.7], [2.4, 0.25, 1.6]] {
            let want = Vec3::from_array(b);
            let r = generate(&small(RockParams::fit(kind, want, 40 + i as u32).unwrap())).unwrap();
            for l in &r.lods {
                let (lo, hi) = l.mesh.bounds();
                assert!(((hi - lo) / want - 1.0).abs().max_element() < 0.02, "{kind:?} {want}: got {}", hi - lo);
                assert!(lo.y.abs() < 1e-3 * want.y && l.mesh.open_edges() == 0, "{kind:?} {want}");
            }
        }
    }
}
/// A real boulder touches its box in a few points. Flat sides against the box make it look like a sugar cube.
#[test]
fn boulders_are_no_boxes() {
    for kind in [RockKind::Limestone, RockKind::Granite, RockKind::Sandstone] {
        for seed in [3, 8] {
            let r = generate(&RockParams { texture_size: 64, lods: 1, mesh_resolution: 100, ..RockParams::fit(kind, Vec3::new(2.0, 1.4, 1.7), seed).unwrap() }).unwrap();
            let m = &r.lods[0].mesh;
            let (lo, hi) = m.bounds();
            let (mut on, mut all) = (0.0, 0.0);
            for t in m.idx.chunks_exact(3) {
                let v = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]);
                let c = ((v[0] + v[1] + v[2]) / 3.0 - lo) / (hi - lo);
                let a = (v[1] - v[0]).cross(v[2] - v[0]).length();
                if c.y > 0.05 {
                    all += a;
                    on += if c.min_element() < 0.02 || c.max_element() > 0.98 { a } else { 0.0 };
                }
            }
            assert!(on / all < 0.07, "{kind:?} {seed}: {:.1} % lies on the box", on / all * 100.0);
        }
    }
}
#[test]
fn ground_shade_is_dark_at_the_foot_and_clear_at_the_rim() {
    let r = generate(&small(RockParams::fit(RockKind::Granite, Vec3::new(2.0, 1.4, 1.7), 3).unwrap())).unwrap();
    let s = artifactgen::rock::ground_shade(&r.lods.last().unwrap().mesh, 64);
    let at = |x: usize, y: usize| s.tex.mips[0][(y * 64 + x) * 4];
    assert!(at(32, 32) < 60 && (0..64).all(|i| at(i, 0) > 250 && at(0, i) > 250));
    assert!(s.metres.x > 2.5);
}
#[test]
fn impossible_rocks_say_why() {
    let ask = |v: [f32; 3]| RockParams::fit(RockKind::Granite, Vec3::from_array(v), 1).err();
    assert!(matches!(ask([1.0, 0.0, 1.0]), Some(RockError::BadBox(_))));
    assert!(matches!(ask([1.0, f32::NAN, 1.0]), Some(RockError::BadBox(_))));
    assert!(matches!(ask([1.0, 0.02, 1.0]), Some(RockError::TooThin(_))));
    assert!(matches!(ask([900.0; 3]), Some(RockError::BadSize(_))));
    assert!(generate(&RockParams { size: -1.0, ..Default::default() }).is_err());
}
#[test]
fn colliders_hold_the_rock() {
    let r = generate(&small(RockParams::fit(RockKind::Limestone, Vec3::new(2.4, 1.5, 1.9), 3).unwrap())).unwrap();
    let one = r.colliders(1, 64);
    let few = r.colliders(4, 64);
    assert!(one.len() == 1 && (1..=4).contains(&few.len()));
    assert!(few.iter().map(|h| h.volume()).sum::<f32>() <= one[0].volume() * 1.001);
    for h in one.iter().chain(&few) {
        let n = h.points.len() as i32;
        // Closed and convex: corners, edges and faces add up, and no corner lies outside any face.
        assert!(n >= 4 && n <= 64 && h.idx.len() as i32 / 3 == 2 * n - 4);
        for t in h.idx.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| h.points[i as usize]);
            let up = (b - a).cross(c - a).normalize();
            assert!(h.points.iter().all(|p| (*p - a).dot(up) < 2e-3), "not convex");
        }
    }
    let far = |v: Vec3| v.length();
    let m = &r.lods[0].mesh;
    let out = m.pos.iter().map(|p| one[0].idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| one[0].points[i as usize]); (*p - a).dot((b - a).cross(c - a).normalize()) }).fold(f32::MIN, f32::max)).fold(0.0, f32::max);
    assert!(out < 0.05 * far(Vec3::new(2.4, 1.5, 1.9)), "rock sticks out of its hull by {out} m");
}
#[test]
fn rocks_survive_the_disk() {
    let dir = std::env::temp_dir().join(format!("artifactgen_rocks_{}", std::process::id()));
    let p = small(RockParams { moss: 0.5, ..presets()[0].1.clone() });
    let same = |a: &RockAsset, b: &RockAsset| {
        assert!(a.params == b.params && a.moss_spots == b.moss_spots && a.lods.len() == b.lods.len());
        for (x, y) in a.lods.iter().zip(&b.lods) {
            assert!(x.mesh.pos == y.mesh.pos && x.mesh.tan == y.mesh.tan && x.mesh.idx == y.mesh.idx && x.tex.normal.mips == y.tex.normal.mips && x.mask.mips == y.mask.mips && x.uv_metres == y.uv_metres);
        }
    };
    let made = generate_cached(&p, &dir).unwrap();
    let kept: Vec<_> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).collect();
    assert_eq!(kept.len(), 1);
    same(&made, &RockAsset::load(&kept[0]).unwrap());
    same(&made, &generate_cached(&p, &dir).unwrap());
    // Packed textures take a quarter.
    assert!(made.texture_bytes() * 39 < generate(&p).unwrap().texture_bytes() * 10);
    // A damaged file is refused, then made again.
    let b = std::fs::read(&kept[0]).unwrap();
    for cut in [0, 5, 20, b.len() / 2, b.len() - 1] {
        assert!(RockAsset::from_bytes(&b[..cut]).is_err());
    }
    std::fs::write(&kept[0], &b[..b.len() / 2]).unwrap();
    same(&made, &generate_cached(&p, &dir).unwrap());
    std::fs::remove_dir_all(&dir).unwrap();
}
#[test]
fn families_share_one_texture() {
    let mut p = FamilyParams { count: 6, texture_size: 512, ..FamilyParams::new(RockKind::Granite, 8) };
    p.sizes = (0.05, 1.5);
    let f = generate_family(&p).unwrap();
    assert_eq!(f.stones.len(), 6);
    let mut boxes: Vec<(Vec2, Vec2)> = vec![];
    for s in &f.stones {
        assert_eq!(s.lods.len(), s.uv_metres.len());
        for m in &s.lods {
            clean(m, "family");
            assert_eq!(m.open_edges(), 0);
            let b = m.uv.iter().fold((Vec2::MAX, Vec2::MIN), |(a, b), u| (a.min(*u), b.max(*u)));
            assert!(b.0.min_element() >= 0.0 && b.1.max_element() <= 1.0);
            assert!(boxes.iter().all(|o| b.0.cmpge(o.1).any() || o.0.cmpge(b.1).any()), "two stones share texels");
            boxes.push(b);
        }
    }
    let sizes: Vec<f32> = f.stones.iter().map(|s| s.params.size).collect();
    assert!(sizes.is_sorted() && (sizes[0] - 0.05).abs() < 1e-3 && (sizes[5] - 1.5).abs() < 1e-2);
    let big = &f.stones[5].lods[0];
    let around = f.scatter(Some(big), 4.0, 60, 1);
    assert!(around.len() > 40 && around == f.scatter(Some(big), 4.0, 60, 1));
}
#[test]
fn detail_repeats_and_stays_neutral() {
    for kind in RockKind::ALL {
        let d = generate_detail(kind, 1, 256);
        let t = &d.tex.albedo.mips[0];
        let at = |x: usize, y: usize| t[(y * 256 + x) * 4] as f32;
        let step = |a: usize, b: usize| (0..256).map(|i| (at(a, i) - at(b, i)).abs() + (at(i, a) - at(i, b)).abs()).sum::<f32>();
        assert!(step(255, 0) < 1.6 * step(100, 101) + 200.0, "{kind:?} shows a seam");
        let mean = d.tex.albedo.mips.last().unwrap()[0] as i32;
        assert!((mean - 188).abs() < 8, "{kind:?} changes brightness: {mean}");
    }
}
/// Triangles seen edge-on in the texture show as streaks.
#[test]
fn textures_do_not_streak() {
    for (name, p) in presets() {
        for (i, l) in generate(&small(p)).unwrap().lods.iter().enumerate() {
            let m = &l.mesh;
            let (mut bad, mut all) = (0.0, 0.0);
            for t in m.idx.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
                let real = (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).length();
                let flat = (m.uv[b] - m.uv[a]).perp_dot(m.uv[c] - m.uv[a]).abs() * l.uv_metres * l.uv_metres;
                all += real;
                // The hidden underside gets an eighth on purpose.
                if flat < real * 0.10 && m.nrm[a].y > -0.6 { bad += real; }
            }
            assert!(bad / all < if i == 0 { 0.02 } else { 0.03 }, "{name} level {i}: {:.1}% of the surface is stretched", 100.0 * bad / all);
        }
    }
}

/// A plant that changes its level must not change how far it leans.
#[test]
fn every_level_sways_alike() {
    let sway = |m: &MeshData| m.aux.iter().fold([0f32; 64], |mut o, a| { let s = &mut o[a.x as usize % 64]; *s = s.max(a.x.fract()); o });
    for species in Species::ALL.into_iter().filter(|s| s.give().0 > 0.0) {
        // Blades keep their tips. Broad leaves and moss may lose a little with their finest corners.
        let grass = matches!(species, Species::Lawn | Species::Meadow | Species::DryGrass | Species::Fescue | Species::RoughGrass);
        let slack = if grass { 0.03 } else { 0.25 };
        for v in generate_cover(&CoverParams { species, variants: 2, ..Default::default() }).variants {
            let near = sway(&v[0]);
            let most = near.iter().copied().fold(0.0, f32::max);
            for (l, m) in v.iter().enumerate().skip(1) {
                for (stem, (a, b)) in near.iter().zip(sway(m)).enumerate().filter(|s| *s.1.0 > most * 0.3) {
                    assert!((b / a - 1.0).abs() <= slack, "{species:?} level {l}, stem {stem}: {b} against {a}");
                }
            }
        }
    }
}

/// Wind moves a stem as one: its root stays, moss and loose things hardly move, and no part outruns its own length.
#[test]
fn wind_respects_the_plant() {
    let most = |species| {
        let c = generate_cover(&CoverParams { species, variants: 1, flowers: 1.0, ..Default::default() });
        let m = &c.variants[0][0];
        for (p, a) in m.pos.iter().zip(&m.aux) {
            assert!(a.x >= 0.0 && a.x < 64.0, "{species:?}");
            assert!(a.x.fract() <= p.y.max(0.0) * 1.5 * species.give().0 + 0.25 * species.give().0 + 1e-5, "{species:?}: {} at {p}", a.x.fract());
        }
        m.aux.iter().map(|a| a.x.fract()).fold(0.0, f32::max)
    };
    let all: Vec<_> = Species::ALL.into_iter().map(|s| (s, most(s))).collect();
    println!("{all:?}");
    let of = |s| all.iter().find(|a| a.0 == s).unwrap().1;
    for s in [Species::FeatherMoss, Species::LeafLitter, Species::Gravel, Species::Mushroom, Species::Cones] {
        assert_eq!(of(s), 0.0, "{s:?}");
    }
    assert!(of(Species::StarMoss) < 0.0005 && of(Species::Lawn) < 0.012 && of(Species::Meadow) > 0.04);
}

#[test]
fn close_plants_keep_their_budget_and_stems_share_a_crown() {
    // Default variants at level zero in 7f78459.
    for (species, counts) in [
        (Species::Fern, [36248, 29648, 31848]),
        (Species::Dandelion, [3240, 5174, 5174]),
        (Species::Clover, [40160, 57768, 40160]),
        // Without the 952 triangles that had no area.
        (Species::Cranesbill, [7480; 3]),
        (Species::Daisy, [2040, 1040, 2040]),
        (Species::Heather, [34256, 35682, 35272]),
        (Species::Plantain, [1808, 1248, 1816]),
        (Species::DryGrass, [4176, 4524, 4176]),
    ] {
        let asset = generate_cover(&CoverParams { species, variants: 3, ..Default::default() });
        for (levels, before) in asset.variants.iter().zip(counts) {
            let tris = levels[0].tris();
            if species == Species::Cranesbill {
                let empty = |m: &MeshData| m.idx.chunks_exact(3).filter(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]); (b - a).cross(c - a).length() < 2e-12 }).count();
                assert!(levels.iter().all(|m| empty(m) == 0), "triangles without area");
            }
            // The flowering variants have a separate allowance for the toothed florets.
            let limit = if species == Species::Dandelion && before == 5174 { 1500 } else { before / 10 };
            assert!(tris.abs_diff(before) <= limit, "{species:?} {before} to {tris}");
            if matches!(species, Species::Fern | Species::Heather | Species::Cranesbill) {
                for m in levels {
                    // Each moving stem must reach the crown at soil level.
                    let radius = if species == Species::Cranesbill { 0.003 } else { 0.004 };
                    let mut rooted = [false; 64];
                    for (p, a) in m.pos.iter().zip(&m.aux) {
                        if p.length() < radius {
                            rooted[a.x as usize] = true;
                        }
                    }
                    assert!(m.aux.iter().all(|a| a.x < 1.0 || rooted[a.x as usize]));
                }
            }
        }
    }
}

/// The head of a dandelion sits on its stalk at every level, and in the mesh that casts the shadow.
#[test]
fn dandelion_heads_sit_on_their_stalks() {
    let c = generate_cover(&CoverParams { species: Species::Dandelion, flowers: 1.0, variants: 3, ..Default::default() });
    // Rows 2 and 3 of the sheet hold stalks (slots 16, 17) and florets (18 to 23).
    let slot = |uv: Vec2| (uv.y * 4.0) as usize * 8 + (uv.x * 8.0) as usize;
    for m in c.variants.iter().flatten().chain(&c.shadows) {
        let part = |r: std::ops::Range<usize>| (0..m.pos.len()).filter(|i| r.contains(&slot(m.uv[*i]))).map(|i| (m.pos[i], m.aux[i].x.floor())).collect::<Vec<_>>();
        let (stalks, florets) = (part(16..18), part(18..24));
        assert!(!stalks.is_empty() && !florets.is_empty());
        let mut heads: Vec<f32> = stalks.iter().map(|s| s.1).collect();
        heads.sort_by(f32::total_cmp);
        heads.dedup();
        for head in heads {
            let gap = stalks.iter().filter(|s| s.1 == head).flat_map(|s| florets.iter().filter(|f| f.1 == head).map(|f| f.0.distance(s.0))).fold(f32::MAX, f32::min);
            assert!(gap < 0.003, "head {head} hangs {} mm off its stalk", gap * 1e3);
        }
    }
}
/// Every triangle takes its colour from one slot. Past the edge lies another leaf.
#[test]
fn plants_stay_in_their_slot() {
    for species in [Species::Fern, Species::Dandelion, Species::Clover, Species::Cranesbill, Species::Daisy, Species::Heather, Species::Plantain, Species::DryGrass, Species::Lawn, Species::Fescue, Species::Oxtongue, Species::FeatherMoss] {
        let cols = if matches!(species, Species::DryGrass | Species::Lawn | Species::Fescue) { 16.0 } else { 8.0 };
        for m in generate_cover(&CoverParams { species, damage: 1.0, variants: 3, ..Default::default() }).variants.iter().flatten() {
            assert!(m.uv.iter().all(|u| u.cmpge(Vec2::ZERO).all() && u.cmple(Vec2::ONE).all()), "{species:?} leaves the sheet");
            for t in m.idx.chunks_exact(3) {
                let [a, b, c] = [t[0], t[1], t[2]].map(|i| (m.uv[i as usize] * Vec2::new(cols, 4.0)).floor());
                assert!(a == b && b == c, "{species:?}: {a} {b} {c}");
            }
        }
    }
}
/// The shadow mesh keeps fewer stations on each leaf. Counts before the plants got their crowns, plus a fifth.
#[test]
fn shadows_stay_light() {
    for (species, counts) in [(Species::Fern, [17020, 14012, 14952]), (Species::Oxtongue, [1496; 3])] {
        let c = generate_cover(&CoverParams { species, variants: 3, ..Default::default() });
        for (m, before) in c.shadows.iter().zip(counts) {
            assert!(m.tris() * 10 <= before * 12, "{species:?}: {before} to {}", m.tris());
        }
    }
}
/// Feather moss covers whole floors, so what it costs from across the garden counts. Its far shadow needs a few dozen triangles.
#[test]
fn far_feather_moss_is_cheap() {
    let c = generate_cover(&CoverParams { species: Species::FeatherMoss, variants: 3, ..Default::default() });
    assert_eq!(c.far_shadows.len(), 3);
    for (v, s) in c.variants.iter().zip(&c.far_shadows) {
        assert!(v[2].tris() <= 2900 && v[3].tris() <= 1400, "{} and {}", v[2].tris(), v[3].tris());
        clean(s, "far shadow");
        assert!(s.tris() <= 60);
        // The shadow keeps the size of the plant.
        let ((a, b), (p, q)) = (v[2].bounds(), s.bounds());
        assert!(((q - p) / (b - a)).x > 0.8 && ((q - p) / (b - a)).z > 0.8 && q.x < b.x + 0.01 && q.z < b.z + 0.01);
    }
    assert!(generate_cover(&CoverParams { species: Species::StarMoss, variants: 1, ..Default::default() }).far_shadows.is_empty());
}
