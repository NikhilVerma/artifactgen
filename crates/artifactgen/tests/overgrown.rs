//! What grows on a cliff has to be held, reached by water and free to hang. Zero has to change nothing.
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
use rayon::prelude::*;
use artifactgen::{MeshData, PbrTextures, Tex, TexFormat, TexKind};
use std::sync::OnceLock;

/// A wall `wide` metres along x with this outline from the foot up: (out, high). Its picture is laid along the outline.
fn wall(line: &[(f32, f32)], wide: f32, split: bool) -> MeshData {
    let mut m = MeshData::default();
    let p: Vec<Vec3> = line.iter().map(|(z, y)| Vec3::new(0.0, *y, *z)).collect();
    let all: f32 = p.windows(2).map(|w| w[0].distance(w[1])).sum();
    let mut run = 0.0;
    let across = (wide / 0.25) as u32;
    for w in p.windows(2) {
        let d = (w[1] - w[0]).normalize();
        let n = Vec3::X.cross(d);
        let next = run + w[0].distance(w[1]);
        let add = |m: &mut MeshData, i: u32| {
            let x = i as f32 / across as f32;
            for (q, v) in [(w[0], run), (w[1], next)] { m.push(q + Vec3::X * (x - 0.5) * wide, n, Vec2::new(x, 1.0 - v / all), Vec3::X.extend(1.0), Vec2::ONE); }
            m.pos.len() as u32 - 2
        };
        // Cut apart, every square owns its corners, as at the seams of an atlas.
        let mut last = add(&mut m, 0);
        for i in 1..=across {
            let a = last;
            let b = add(&mut m, i);
            last = if split { add(&mut m, i) } else { b };
            m.idx.extend([a, b, a + 1, b, b + 1, a + 1]);
        }
        run = next;
    }
    m
}
fn maps(px: u32) -> PbrTextures {
    let t = |kind, c: [u8; 4]| Tex::new(px, px, kind, c.repeat((px * px) as usize));
    PbrTextures { albedo: t(TexKind::Color, [128, 126, 120, 255]), normal: t(TexKind::Normal, [128, 128, 255, 255]), orm: t(TexKind::Linear, [255, 220, 0, 255]) }
}
fn much(amount: f32) -> Overgrown {
    Overgrown { amount, seed: 5, most: 3000 }
}
/// Shelves under an overhang, the lower one 0.3 m below a lip.
fn shelves() -> MeshData {
    wall(&[(0.9, 0.0), (0.9, 1.2), (0.45, 1.25), (0.40, 1.9), (0.95, 2.2), (0.95, 2.5), (0.5, 2.55), (0.45, 4.0)], 5.0, false)
}
struct Cliff1 { mesh: MeshData, sheet: Sheet, grown: Grown }
fn cliff() -> &'static Cliff1 {
    static ONE: OnceLock<Cliff1> = OnceLock::new();
    ONE.get_or_init(|| {
        let sheet = generate_sheet(&SheetParams { material: Material::Cliff(Cliff::of(RockKind::Limestone)), metres: Vec2::new(8.0, 6.0), texture_size: 512, seed: 7, growth: Growth::NONE, ..Default::default() });
        let mesh = sheet.relief(120, 90);
        let grown = grow(Host { mesh: &mesh, tex: sheet.tex.clone(), mask: Some(&sheet.mask) }, &much(0.7));
        Cliff1 { mesh, sheet, grown }
    })
}
fn corners(m: &MeshData, t: u32) -> [Vec3; 3] {
    [0, 1, 2].map(|k| m.pos[m.idx[t as usize * 3 + k] as usize])
}
/// Where a line from `a` to `b` meets the mesh, by trying every triangle.
fn meets(m: &MeshData, a: Vec3, b: Vec3) -> bool {
    let d = b - a;
    m.idx.chunks_exact(3).any(|t| {
        let [p, q, r] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
        let (e, f) = (q - p, r - p);
        let h = d.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-12 { return false }
        let s = (a - p) / det;
        let (u, g) = (s.dot(h), s.cross(e));
        let (v, t) = (d.dot(g), f.dot(g));
        u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0 && t < 1.0
    })
}
fn same(a: &Tex, b: &Tex) -> bool {
    a.mips == b.mips && a.size == b.size && a.format == b.format && a.srgb == b.srgb
}
fn grow(host: Host, p: &Overgrown) -> Grown {
    overgrow(host, p).unwrap()
}
fn of<'a>(g: &'a Grown, name: &str) -> Vec<&'a Stand> {
    let Some(k) = g.kinds.iter().position(|k| k.name == name) else { return vec![] };
    let k = k as u32;
    g.stands.iter().filter(|s| s.kind == k).collect()
}

/// How far along the way from `a` to `b` the mesh is first met, in metres.
fn first(m: &MeshData, a: Vec3, b: Vec3) -> Option<f32> {
    let d = b - a;
    m.idx.chunks_exact(3).filter_map(|t| {
        let [p, q, r] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
        let (e, f) = (q - p, r - p);
        let h = d.cross(f);
        let det = e.dot(h);
        if det.abs() < 1e-14 { return None }
        let s = (a - p) / det;
        let (u, g) = (s.dot(h), s.cross(e));
        let (v, t) = (d.dot(g), f.dot(g));
        (u >= 0.0 && v >= 0.0 && u + v <= 1.0 && t > 0.0 && t < 1.0).then_some(t * d.length())
    }).min_by(f32::total_cmp)
}
/// Real corners of the finest mesh of a plant, where they stand on the cliff, about `n` of those that `pick` takes.
fn standing(g: &Grown, s: &Stand, n: usize, pick: impl Fn(Vec3) -> bool) -> Vec<Vec3> {
    let all: Vec<Vec3> = g.kinds[s.kind as usize].variants[s.variant as usize][0].pos.iter().copied().filter(|p| pick(*p)).collect();
    // Nothing to look at is not the same as nothing wrong.
    assert!(!all.is_empty(), "{} variant {}: no points to check", g.kinds[s.kind as usize].name, s.variant);
    all.iter().step_by((all.len() / n).max(1)).map(|p| s.pos + s.rot * (*p * s.scale)).collect()
}
/// The cliff, and a small wall with shelves for each of four seeds.
fn places() -> &'static Vec<(MeshData, Grown)> {
    static ALL: OnceLock<Vec<(MeshData, Grown)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let c = cliff();
        let sheet = grow(Host { mesh: &c.mesh, tex: c.sheet.tex.clone(), mask: Some(&c.sheet.mask) }, &much(1.0));
        let mut all = vec![(c.mesh.clone(), sheet)];
        for seed in 5..9 { all.push((shelves(), grow(Host { mesh: &shelves(), tex: maps(256), mask: None }, &Overgrown { seed, ..much(1.0) }))) }
        all
    })
}
/// Share of the plants of one kind for which `bad` is above `most`, and a line that says how they spread.
fn spread(name: &str, most: f32, bad: impl Fn(&MeshData, &Grown, &Stand) -> f32 + Sync) -> f32 {
    let mut all: Vec<f32> = places().iter().flat_map(|(m, g)| of(g, name).into_par_iter().map(|s| bad(m, g, s)).collect::<Vec<_>>()).collect();
    assert!(all.len() > 5, "only {} {name}", all.len());
    all.sort_by(f32::total_cmp);
    let at = |p: f32| all[((all.len() - 1) as f32 * p) as usize];
    let over = all.iter().filter(|v| **v > most).count() as f32 / all.len() as f32;
    println!("{name}: {} plants, middle {:.3}, 90 % {:.3}, 99 % {:.3}, worst {:.3}, {:.1} % over {most}", all.len(), at(0.5), at(0.9), at(0.99), at(1.0), over * 100.0);
    over
}
/// Share of these points with more than `gap` metres of air below them.
fn in_air(m: &MeshData, up: Vec3, feet: &[Vec3], gap: f32) -> f32 {
    feet.iter().filter(|p| first(m, **p + up * 0.03, **p - up * gap).is_none()).count() as f32 / feet.len().max(1) as f32
}
#[test]
fn stems_of_moss_reach_the_rock() {
    for name in ["star moss", "feather moss"] {
        let over = spread(name, 0.34, |m, g, s| in_air(m, s.rot * Vec3::Y, &standing(g, s, 9, |p| p.y < 0.001), 0.012));
        assert!(over < 0.005, "{name}: {:.1} % stand with a third of their stems in the air", over * 100.0);
    }
}
#[test]
fn moss_does_not_grow_through_rock() {
    for name in ["star moss", "feather moss"] {
        let over = spread(name, 0.34, |m, g, s| {
            let from = s.pos + s.rot * Vec3::Y * 0.012;
            let tips = standing(g, s, 9, |p| p.y > 0.008);
            tips.iter().filter(|p| first(m, from, **p).is_some()).count() as f32 / tips.len() as f32
        });
        assert!(over < 0.005, "{name}: {:.1} % have a third of their tips behind rock", over * 100.0);
    }
}
#[test]
fn ferns_stand_on_rock_and_not_in_it() {
    let over = spread("fern", 0.34, |m, g, s| in_air(m, s.rot * Vec3::Y, &standing(g, s, 12, |p| p.y.abs() < 0.004 && p.length() < 0.012), 0.012));
    assert!(over == 0.0, "{:.1} % of the ferns stand with a third of their foot in the air", over * 100.0);
    let over = spread("fern", 0.15, |m, g, s| {
        let from = s.pos + s.rot * Vec3::Y * 0.03;
        let leaves = standing(g, s, 60, |p| p.y > 0.04);
        leaves.iter().filter(|p| first(m, from, **p).is_some()).count() as f32 / leaves.len() as f32
    });
    assert!(over == 0.0, "{:.1} % of the ferns have more than 15 % of their leaves behind rock", over * 100.0);
}
#[test]
fn threads_hang_in_the_open() {
    let hangs = |g: &Grown, s: &Stand| g.kinds[s.kind as usize].variants[s.variant as usize][0].bounds().0.y < -0.05;
    // The first 5 cm grow out of the rock. Below that each thread has air in front, and nothing between it and its root.
    let over = spread("beard moss", 0.05, |m, g, s| {
        let out = s.rot * Vec3::NEG_Z;
        if !hangs(g, s) { return 0.0 }
        let low = standing(g, s, 60, |p| p.y < -0.05);
        low.iter().filter(|p| {
            let top = Vec3::new(p.x, s.pos.y - 0.05, p.z);
            first(m, **p + out * 0.12, **p).is_some() || first(m, top, **p).is_some()
        }).count() as f32 / low.len() as f32
    });
    assert!(over == 0.0, "{:.1} % of the bunches run through rock", over * 100.0);
    // Bunches that end within those 5 cm are not checked. Say how many, and make sure that they are not all.
    let long: Vec<bool> = places().iter().flat_map(|(_, g)| of(g, "beard moss").into_iter().map(|s| hangs(g, s))).collect();
    let checked = long.iter().filter(|l| **l).count();
    println!("{checked} of {} bunches checked, the others are shorter than 5 cm", long.len());
    assert!(checked > 20, "only {checked} bunches checked");
}
/// A plant is culled by its box, so all it ever draws has to be inside.
#[test]
fn boxes_hold_every_level() {
    let (_, g) = &places()[0];
    let mut worst = 0f32;
    for s in &g.stands {
        let k = &g.kinds[s.kind as usize];
        let v = s.variant as usize;
        for m in k.variants[v].iter().chain(k.shadows.get(v)) {
            for p in &m.pos {
                let p = s.pos + s.rot * (*p * s.scale);
                worst = worst.max((s.low - p).max_element()).max((p - s.high).max_element());
            }
        }
    }
    assert!(worst < 1e-4, "a plant reaches {worst} m out of its box");
}
/// Two triangles that share a side, and only one of them has a longer one. Both have to cut the shared side in the same point, or
/// water stops there.
#[test]
fn unequal_neighbours_share_their_points() {
    let mut m = MeshData::default();
    for (x, y) in [(0.0, 0.0), (0.12, 0.0), (0.06, 0.05), (0.06, -0.9)] { m.push(Vec3::new(x, y, 0.0), Vec3::Z, Vec2::new(x, 0.5 - 0.5 * y), Vec3::X.extend(1.0), Vec2::ONE) ; }
    m.idx.extend([0, 1, 2, 1, 0, 3]);
    let f = GrowthField::new(&m, None, 5);
    for (i, p) in f.points.iter().enumerate() {
        for q in &f.points[..i] { assert!(p.distance(*q) > 1e-5, "two points at {p}") }
    }
}
#[test]
fn hosts_that_cannot_work_are_refused() {
    let good = wall(&[(0.5, 0.0), (0.5, 1.0), (0.0, 1.05), (0.0, 2.0)], 2.0, false);
    let grow = |m: &MeshData, t: PbrTextures, k: Option<&Tex>| overgrow(Host { mesh: m, tex: t, mask: k }, &much(0.8)).map(|_| ());
    assert_eq!(grow(&good, maps(128), None), Ok(()));
    let mut wide = good.clone();
    wide.uv.iter_mut().for_each(|u| u.x *= 2.0);
    assert_eq!(grow(&wide, maps(128), None), Err(GrowError::Repeats));
    let mut twice = good.clone();
    twice.append(&good, |p| p + Vec3::X * 3.0, |n| n);
    assert!(matches!(grow(&twice, maps(128), None), Err(GrowError::Overlaps(s)) if s > 0.9));
    let mut torn = good.clone();
    torn.uv.pop();
    assert_eq!(grow(&torn, maps(128), None), Err(GrowError::Mesh));
    let mut lost = good.clone();
    lost.pos[3].y = f32::NAN;
    assert_eq!(grow(&lost, maps(128), None), Err(GrowError::Mesh));
    let mut packed = maps(128);
    packed.normal.compress(TexFormat::Bc5);
    assert_eq!(grow(&good, packed, None), Err(GrowError::Maps));
    let mut mask = maps(128).orm;
    mask.compress(TexFormat::Bc7);
    assert_eq!(grow(&good, maps(128), Some(&mask)), Err(GrowError::Maps));
    let odd = PbrTextures { orm: maps(64).orm, ..maps(128) };
    assert_eq!(grow(&good, odd, None), Err(GrowError::Maps));
    // Nothing asked, nothing checked.
    assert!(overgrow(Host { mesh: &wide, tex: maps(16), mask: None }, &much(0.0)).is_ok());
}
/// Every face on one spot or one line of the picture: plants would stand, but the moss has nowhere to go.
#[test]
fn a_collapsed_picture_is_refused() {
    for (what, flat) in [("a point", Vec2::ZERO), ("a line", Vec2::X), ("a slanting line", Vec2::new(0.6, 0.4))] {
        let mut m = shelves();
        m.uv.iter_mut().for_each(|u| *u = Vec2::splat(0.3) + flat * u.x * 0.4);
        assert!(matches!(overgrow(Host { mesh: &m, tex: maps(256), mask: None }, &much(1.0)), Err(GrowError::Collapsed)), "{what}");
    }
}

#[test]
fn one_collapsed_face_gets_no_plants_and_leaves_the_rest_to_grow() {
    let mut m = shelves();
    let a = m.pos.len() as u32;
    for p in [Vec3::ZERO, Vec3::Z, Vec3::X] {
        m.push(p + Vec3::X * 50.0, Vec3::Y, Vec2::splat(0.5), Vec3::X.extend(1.0), Vec2::ONE);
    }
    m.idx.splice(..0, [a, a + 1, a + 2]);
    let g = overgrow(Host { mesh: &m, tex: maps(256), mask: None }, &much(1.0)).unwrap();
    let f = g.field.unwrap();
    assert!(!f.points.is_empty() && f.points.iter().all(|p| p.x < 50.0));
}

#[test]
fn limestone_with_a_thread_face_grows_moss() {
    use artifactgen::rock::{RockParams, generate, presets};
    let p = RockParams { size: 1.2, texture_size: 2048, lods: 1, moss: 0.0, lichen: 0.0,
        ..presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1 };
    let rock = generate(&p).unwrap().lods.remove(0);
    let g = overgrow(Host { mesh: &rock.mesh, tex: rock.tex, mask: None },
        &Overgrown { amount: 0.9, seed: 3, ..Default::default() }).unwrap();
    assert!(g.moss.unwrap().mips[0].chunks_exact(4).any(|p| p[0] > 0));
}

#[test]
fn moss_skips_only_the_shared_strip_on_both_surfaces() {
    let mut m = shelves();
    let first = m.tris();
    let area = m.idx.chunks_exact(3).map(|t| {
        let [a, b, c] = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
        (b - a).cross(c - a).length() * 0.5
    }).sum::<f32>();
    let mut strip = wall(&[(0., 0.), (0., 1.)], 0.5, false);
    for uv in &mut strip.uv { uv.x = 0.4375 + uv.x * 0.125 }
    m.append(&strip, |p| p + Vec3::X * 8., |n| n);
    let clean = maps(256);
    let g = overgrow(Host { mesh: &m, tex: clean.clone(), mask: None }, &much(1.)).unwrap();
    // The entire small panel and an eighth of the large one lose their place.
    assert!((g.skipped_area - (0.5 + area / 8.)).abs() < 0.02, "{}", g.skipped_area);
    assert!((g.skipped_share - g.skipped_area / (area + 0.5)).abs() < 1e-5);
    assert!(!g.stands.is_empty());
    for s in &g.stands {
        assert!((s.on as usize) < first && s.pos.x.abs() >= 0.3125 - 0.009);
    }
    let mut outside = 0;
    for (i, rgba) in g.moss.unwrap().mips[0].chunks_exact(4).enumerate() {
        if (112..144).contains(&(i % 256)) {
            assert_eq!(&rgba[..2], &[0, 0]);
            for (a, b) in [(&clean.albedo, &g.tex.albedo), (&clean.normal, &g.tex.normal), (&clean.orm, &g.tex.orm)] {
                assert_eq!(a.mips[0][4*i..4*i+4], b.mips[0][4*i..4*i+4]);
            }
        } else if rgba[0] > 0 { outside += 1 }
    }
    assert!(outside > 100);
}

fn grow_overlapping_rock(name: &str, seed: u32, size: f32) {
    use artifactgen::rock::{RockParams, generate, presets};
    let p = RockParams { seed, size, texture_size: 2048, lods: 1, moss: 0., lichen: 0.,
        ..presets().into_iter().find(|p| p.0 == name).unwrap().1 };
    let rock = generate(&p).unwrap().lods.remove(0);
    let g = overgrow(Host { mesh: &rock.mesh, tex: rock.tex, mask: None },
        &Overgrown { amount: 0.9, seed: 3, ..Default::default() }).unwrap();
    assert!(g.skipped_area > 0. && g.skipped_share > 0. && g.skipped_share <= 0.20);
    eprintln!("{name}: {} m² skipped, {}%", g.skipped_area, g.skipped_share * 100.);
    assert!(g.moss.unwrap().mips[0].chunks_exact(4).any(|p| p[0] > 0), "{name}");
}

#[test]
fn overlapping_slate_still_grows_moss() {
    grow_overlapping_rock("Slate", 1, 4.8);
}

#[test]
fn overlapping_granite_still_grows_moss() {
    grow_overlapping_rock("Granite tor", 7, 0.4);
}

#[test]
fn a_small_fold_can_share_moss_only_with_its_neighbour() {
    // Positive back turns the lip under the panel. Negative folds only the UVs.
    let lip = |back: f32, depth: f32, scale: f32| {
        let mut m = MeshData::default();
        for (x, z) in [(0., 0.), (0.9, 0.), (1., 0.), (1. - back, depth)] {
            for y in [0., 1.] {
                m.push(Vec3::new(x, y, z) * scale, Vec3::Z, Vec2::new(1. - (1. - x).abs(), y), Vec3::X.extend(1.), Vec2::ONE);
            }
        }
        m.idx.extend([0, 2, 1, 1, 2, 3, 2, 4, 3, 3, 4, 5, 4, 6, 5, 5, 6, 7]);
        overgrow(Host { mesh: &m, tex: maps(128), mask: None }, &much(0.1))
    };
    assert_eq!(lip(-0.02, 0.02, 1.).unwrap().skipped_share, 0.);
    assert!(lip(0.02, 0.02, 1.).unwrap().skipped_share > 0.);
    assert!(matches!(lip(-0.02, 0.5, 1.), Err(GrowError::Overlaps(_))));
    // A 10 cm host cannot treat every fold within 9 cm as a neighbour.
    let small = lip(-0.08, 0.08, 0.1).unwrap();
    assert!(small.skipped_share > 0.04 && small.skipped_share < 0.20);
}

#[test]
fn collapsed_area_counts_in_metres_instead_of_faces() {
    // Both panels have two triangles. The second panel has no room in the map.
    let panels = |width: f32| {
        let mut m = MeshData::default();
        for (x, u) in [(0., 0.), (1., 1.), (1. + width, 1.)] {
            for y in [0., 1.] {
                m.push(Vec3::new(x, y, 0.), Vec3::Z, Vec2::new(u, y), Vec3::X.extend(1.), Vec2::ONE);
            }
        }
        m.idx.extend([0, 2, 1, 1, 2, 3, 2, 4, 3, 3, 4, 5]);
        overgrow(Host { mesh: &m, tex: maps(128), mask: None }, &much(0.1))
    };
    let fifth = panels(0.25).unwrap();
    assert_eq!((fifth.skipped_area, fifth.skipped_share), (0.25, 0.2));
    assert!(matches!(panels(0.26), Err(GrowError::Collapsed)));
    assert!(matches!(panels(4.), Err(GrowError::Collapsed)));
}

#[test]
fn overlaps_and_collapsed_faces_share_one_limit() {
    // 1 square metre, plus 0.125 collapsed. An extra panel shares
    // 1/16 of the picture, so either loss alone is within the budget.
    let mut m = wall(&[(0., 0.), (0., 1.)], 1., false);
    let mut flat = wall(&[(0., 0.), (0., 0.5)], 0.25, false);
    flat.uv.fill(Vec2::ZERO);
    m.append(&flat, |p| p + Vec3::X * 3., |n| n);
    let mut shared = wall(&[(0., 0.), (0., 0.25)], 0.25, false);
    for uv in &mut shared.uv { uv.x *= 0.0625 }
    m.append(&shared, |p| p + Vec3::X * 6., |n| n);
    let result = overgrow(Host { mesh: &m, tex: maps(256), mask: None }, &much(1.));
    assert!(matches!(result, Err(GrowError::Overlaps(s)) if (0.20..0.22).contains(&s)));
}

/// A panel of strips 0.08 mm high, all on one spot of the picture. Thin faces carry plants like any others.
#[test]
fn thin_faces_need_a_place_too() {
    let mut m = MeshData::default();
    let rows = 12_500u32;
    for i in 0..=rows { for x in [0.0, 1.0] { m.push(Vec3::new(x, 1.0, i as f32 / rows as f32), Vec3::Y, Vec2::splat(0.5), Vec3::X.extend(1.0), Vec2::ONE); } }
    for a in (0..rows).map(|i| i * 2) { m.idx.extend([a, a + 2, a + 1, a + 1, a + 2, a + 3]) }
    match overgrow(Host { mesh: &m, tex: maps(256), mask: None }, &much(1.0)) {
        Err(e) => assert!(matches!(e, GrowError::Collapsed), "{e}"),
        Ok(g) => panic!("went through, with {} plants", g.stands.len()),
    }
}
/// Bunches hang from pads. A bunch that finds no place among the others must not leave its pad behind: nobody paints moss there.
#[test]
fn every_pad_has_its_bunch() {
    // Two lips, 25 cm apart.
    let lips = wall(&[(0.9, 0.0), (0.9, 1.2), (0.45, 1.25), (0.40, 1.9), (0.95, 2.2), (0.95, 2.4), (0.55, 2.42), (0.55, 2.45), (0.95, 2.65), (0.95, 2.9), (0.5, 2.95), (0.45, 4.0)], 5.0, false);
    // Pads come first, so with 14 plants allowed every feather moss is part of one. With 100, pads of bunches that lost would show.
    for most in [14, 100] {
        let (mut bunches, mut tufts, mut lost, mut bare) = (0, 0, 0, 0);
        for seed in 5..11 {
            let g = grow(Host { mesh: &lips, tex: maps(1024), mask: None }, &Overgrown { seed, most, ..much(1.0) });
            let hung = of(&g, "beard moss");
            if hung.is_empty() { continue }
            bunches += hung.len();
            let moss = g.moss.as_ref().unwrap();
            for s in of(&g, "feather moss") {
                tufts += 1;
                lost += !hung.iter().any(|h| h.pos.distance(s.pos) < 0.13) as usize;
                let [p, q, r] = corners(&lips, s.on);
                let n = (q - p).cross(r - p);
                let w = |a: Vec3, b: Vec3| (b - a).cross(s.pos - a).dot(n) / n.length_squared();
                let uv = [0, 1, 2].map(|k| lips.uv[lips.idx[s.on as usize * 3 + k] as usize]);
                let at = (uv[0] * w(q, r) + uv[1] * w(r, p) + uv[2] * w(p, q)).clamp(Vec2::ZERO, Vec2::splat(0.9999)) * moss.size as f32;
                bare += (moss.mips[0][(at.y as usize * moss.size as usize + at.x as usize) * 4] < 128) as usize;
            }
        }
        println!("{most} allowed: {bunches} bunches, {tufts} tufts, {lost} far from a bunch, {bare} on bare stone");
        assert!(bunches > 50 && tufts > 50);
        assert!(bare == 0, "{bare} tufts on bare stone");
        assert!(most > 14 || lost == 0, "{lost} pads without a bunch");
    }
}
/// The same wall in one piece, and cut in two that lie apart in the picture. Moss has to meet at the cut, in small copies as well.
#[test]
fn a_split_picture_shows_no_seam() {
    let mut m = shelves();
    // The lower half of the picture goes to the left, the upper half to the right, with a gap of 1/16 between.
    let (mut a, mut b) = (MeshData::default(), MeshData::default());
    for t in m.idx.chunks_exact(3) {
        let low = t.iter().map(|i| m.uv[*i as usize].x).sum::<f32>() / 3.0 < 0.5;
        let part = if low { &mut a } else { &mut b };
        for i in t { let i = *i as usize; let n = part.push(m.pos[i], m.nrm[i], m.uv[i], m.tan[i], Vec2::ONE); part.idx.push(n) }
    }
    let gap = 1.0 / 32.0;
    a.uv.iter_mut().for_each(|u| *u = Vec2::new(gap + u.x * (1.0 - 4.0 * gap), u.y));
    b.uv.iter_mut().for_each(|u| *u = Vec2::new(3.0 * gap + u.x * (1.0 - 4.0 * gap), u.y));
    let edge = (gap + 0.5 * (1.0 - 4.0 * gap), 3.0 * gap + 0.5 * (1.0 - 4.0 * gap));
    m = a;
    m.append(&b, |p| p, |n| n);
    let px = 1024u32;
    let g = overgrow(Host { mesh: &m, tex: maps(px), mask: None }, &much(1.0)).unwrap();
    for (what, t, most) in [("moss", g.moss.as_ref().unwrap(), 0.03), ("colour", &g.tex.albedo, 0.03), ("bumps", &g.tex.normal, 0.05)] {
        for l in 0..4usize {
            let n = (px >> l) as usize;
            // The mean of the two pixels round the line, as a graphics card reads it.
            let read = |u: f32, y: usize| { let x = u * n as f32 - 0.5; let (i, f) = (x.floor() as usize, x.fract()); let at = |i: usize| Vec3::from([0, 1, 2].map(|k| t.mips[l][(y * n + i) * 4 + k] as f32 / 255.0)); at(i).lerp(at(i + 1), f) };
            let off = (0..n).map(|y| (read(edge.0, y) - read(edge.1, y)).abs().max_element()).sum::<f32>() / n as f32;
            println!("{what}, copy {l}: {off:.4} apart");
            assert!(off < most, "{what}, copy {l}: the two sides of a cut are {off} apart");
        }
    }
}
/// A square kilometre takes no more places than a big cliff, and an app that rounds sizes keeps a short table of distances.
#[test]
fn a_huge_cliff_stays_in_its_budget() {
    let m = wall(&[(400.0, 0.0), (0.0, 900.0)], 1000.0, false);
    let g = grow(Host { mesh: &m, tex: maps(256), mask: None }, &Overgrown { most: 500, ..much(1.0) });
    assert!(g.kinds.iter().enumerate().all(|(i, _)| (1..=500).contains(&g.stands.iter().filter(|s| s.kind == i as u32).count())), "a kind that stands nowhere");
    let mut ends: Vec<u32> = places().iter().flat_map(|(_, g)| g.stands.iter().flat_map(|s| { let k = &g.kinds[s.kind as usize]; (0..k.ends.len()).map(|l| k.end(l, s.scale).to_bits()).collect::<Vec<_>>() })).collect();
    let all = ends.len();
    ends.sort_unstable();
    ends.dedup();
    assert!(ends.len() < 100, "{} distances for {all} plants", ends.len());
}
#[test]
fn zero_changes_nothing() {
    let c = cliff();
    for p in [Overgrown::default(), much(0.0), much(-1.0), much(f32::NAN)] {
        let g = grow(Host { mesh: &c.mesh, tex: c.sheet.tex.clone(), mask: Some(&c.sheet.mask) }, &p);
        assert!(same(&g.tex.albedo, &c.sheet.tex.albedo) && same(&g.tex.normal, &c.sheet.tex.normal) && same(&g.tex.orm, &c.sheet.tex.orm));
        assert!(g.stands.is_empty() && g.kinds.is_empty() && g.moss.is_none());
    }
}
#[test]
fn any_number_of_workers_gives_the_same() {
    let m = shelves();
    let run = |n| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| grow(Host { mesh: &m, tex: maps(256), mask: None }, &much(0.8)));
    let (a, b) = (run(1), run(5));
    assert!(!a.stands.is_empty());
    assert!(a.kinds.iter().flat_map(|k| k.variants.iter()).all(|v| v[0].tris() > 0), "a plant without a mesh");
    assert_eq!(a.stands, b.stands);
    assert!(same(&a.tex.albedo, &b.tex.albedo) && same(&a.tex.normal, &b.tex.normal) && same(&a.moss.unwrap(), &b.moss.unwrap()));
}
#[test]
fn every_stem_is_held() {
    for (g, m) in [(&cliff().grown, &cliff().mesh), (&grow(Host { mesh: &shelves(), tex: maps(256), mask: None }, &much(0.8)), &shelves())] {
        assert!(g.stands.len() > 100, "only {}", g.stands.len());
        for s in &g.stands {
            assert!(s.pos.is_finite() && s.scale > 0.0 && (s.rot.length() - 1.0).abs() < 1e-3);
            let [p, q, r] = corners(m, s.on);
            let n = (q - p).cross(r - p);
            let off = (s.pos - p).dot(n.normalize());
            assert!((-0.012..=0.0005).contains(&off), "a stem stands {off} m off the rock");
            // Its foot lies over that very triangle.
            let foot = s.pos - n.normalize() * off;
            let part = |a: Vec3, b: Vec3| (b - a).cross(foot - a).dot(n) / n.length_squared();
            assert!([part(p, q), part(q, r), part(r, p)].iter().all(|w| *w > -0.15), "a stem lies beside its triangle");
        }
    }
}
#[test]
fn hanging_moss_clears_what_is_below() {
    let shelf = shelves();
    // It hangs only where a pad of moss holds it, so one shelf has few.
    let all = [5, 6, 7, 8].map(|seed| grow(Host { mesh: &shelf, tex: maps(256), mask: None }, &Overgrown { seed, ..much(1.0) }));
    let mut seen = 0;
    for (g, m) in all.iter().map(|g| (g, &shelf)).chain([(&cliff().grown, &cliff().mesh)]) {
        let k = g.kinds.iter().find(|k| k.name == "beard moss").unwrap();
        for s in of(g, "beard moss") {
            seen += 1;
            assert!(((s.rot * Vec3::Y) - Vec3::Y).length() < 1e-3, "it hangs askew");
            let low = k.variants[s.variant as usize][0].bounds().0.y;
            assert!(s.pos.y + low > 0.0, "it hangs below the foot of the cliff");
            for x in [-0.07, 0.0, 0.07] {
                let a = s.pos + s.rot * Vec3::new(x, 0.0, 0.0);
                // A step in front of the rock it hangs from: tufts turn their back, +Z, to it.
                let out = s.rot * Vec3::NEG_Z;
                assert!(x != 0.0 || meets(m, a + out * 0.05 + Vec3::Y * 0.02, a - out * 0.15 + Vec3::Y * 0.02), "no rock behind it");
                let from = a + out * 0.03 - Vec3::Y * 0.03;
                assert!(!meets(m, from, from + Vec3::Y * (low + 0.03)), "it hangs into a shelf at {from}, {low} m long");
            }
        }
    }
    assert!(seen > 5, "only {seen} tufts to look at");
}
#[test]
fn ferns_have_room_over_them() {
    let shelf = shelves();
    let g = grow(Host { mesh: &shelf, tex: maps(256), mask: None }, &much(1.0));
    let mut seen = 0;
    for (g, m) in [(&g, &shelf), (&cliff().grown, &cliff().mesh)] {
        for s in of(g, "fern") {
            seen += 1;
            let foot = s.pos + s.rot * Vec3::Y * 0.04;
            assert!(!meets(m, foot, foot + Vec3::Y * 0.25 * s.scale), "a fern grows into the rock above");
        }
    }
    assert!(seen > 3, "only {seen} ferns to look at");
}
#[test]
fn shoots_stand_in_the_moss_of_the_map() {
    let c = cliff();
    let moss = c.grown.moss.as_ref().unwrap();
    let (mut bad, mut all) = (0, 0);
    for s in of(&c.grown, "star moss").into_iter().chain(of(&c.grown, "feather moss")) {
        // The relief lies flat in its picture, so the place gives the pixel.
        let uv = Vec2::new(s.pos.x / 8.0 + 0.5, 1.0 - s.pos.y / 6.0);
        let (x, y) = ((uv.x * moss.size as f32) as usize, (uv.y * moss.height as f32) as usize);
        let o = (y.min(moss.height as usize - 1) * moss.size as usize + x.min(moss.size as usize - 1)) * 4;
        all += 1;
        bad += (moss.mips[0][o] < 90) as u32;
    }
    assert!(all > 200, "only {all} shoots");
    // One pixel is 16 mm here, so a few stand just past a rim.
    assert!(bad * 50 < all, "{bad} of {all} shoots stand on bare rock");
}
#[test]
fn bare_rock_stays_between() {
    let c = cliff();
    let px = &c.grown.moss.as_ref().unwrap().mips[0];
    let share = px.chunks_exact(4).filter(|p| p[0] > 128).count() as f32 / (px.len() / 4) as f32;
    assert!((0.03..0.6).contains(&share), "moss covers {share}");
    // A smooth dry upright face offers nothing.
    let slab = wall(&[(0.0, 0.0), (0.02, 6.0)], 4.0, false);
    let g = grow(Host { mesh: &slab, tex: maps(256), mask: None }, &much(0.6));
    assert!(of(&g, "fern").is_empty() && of(&g, "beard moss").is_empty(), "{} ferns and {} tufts on a bare slab", of(&g, "fern").len(), of(&g, "beard moss").len());
}
#[test]
fn seams_and_turns_change_nothing() {
    let line = [(0.9, 0.0), (0.9, 1.2), (0.45, 1.25), (0.40, 1.9), (0.95, 2.2), (0.95, 2.5), (0.5, 2.55), (0.45, 4.0)];
    let places = |m: &MeshData| GrowthField::new(m, None, 5);
    let (a, b) = (places(&wall(&line, 5.0, false)), places(&wall(&line, 5.0, true)));
    assert_eq!(a.points.len(), b.points.len());
    for (p, q) in a.places.iter().zip(&b.places) { assert!((p.fit() - q.fit()).abs() < 1e-3) }
    // Looked at from another side of the world it holds as well.
    let mut m = wall(&line, 5.0, false);
    m.pos.iter_mut().chain(&mut m.nrm).for_each(|p| *p = Vec3::new(p.z, p.y, -p.x));
    let g = grow(Host { mesh: &m, tex: maps(256), mask: None }, &much(0.8));
    assert!(!of(&g, "fern").is_empty() && !of(&g, "beard moss").is_empty());
}
/// Green and old ferns share one sheet on a cliff. That holds only while dryness picks leaves and does not paint them.
#[test]
fn dryness_does_not_paint_a_fern() {
    use artifactgen::cover::{CoverParams, Species, generate_cover};
    let sheet = |dryness| generate_cover(&CoverParams { species: Species::Fern, seed: 5, variants: 1, dryness, ..Default::default() }).tex;
    let (a, b) = (sheet(0.10), sheet(0.65));
    assert!(same(&a.albedo, &b.albedo) && same(&a.normal, &b.normal) && same(&a.orm, &b.orm));
}
/// What all the plants of a cliff take on the graphics card, unpacked.
#[test]
fn maps_stay_small() {
    let all: usize = cliff().grown.kinds.iter().flat_map(|k| [Some(&k.tex), k.light.as_ref().map(|l| &l.tex)]).flatten().map(|t| t.albedo.bytes() + t.normal.bytes() + t.orm.bytes()).sum();
    assert!(all < 60_000_000, "{} MB", all / 1_000_000);
}
/// A cliff carries thousands of tufts, so what one of them costs is part of the promise.
#[test]
fn tufts_stay_light() {
    for k in &cliff().grown.kinds {
        assert!(k.ends.windows(2).all(|e| e[0] < e[1]), "{}: a level ends before the one in front of it", k.name);
        assert!(k.variants.iter().all(|v| v.len() == k.ends.len()), "{}: every level needs its distance", k.name);
        assert!(k.shadows.is_empty() || k.shadows.len() == k.variants.len(), "{}: a shadow for each variant", k.name);
        let Some(light) = &k.light else { continue };
        // A plain material gets all the sky shade in the picture, and nothing else changes.
        let (maps, plain) = (&light.tex, light.plain());
        assert!(light.transmission > 0.02 && light.transmission < 0.5 * k.transmission, "{}: {} against {}", k.name, light.transmission, k.transmission);
        let sky = |m: &PbrTextures| m.orm.mips[0].chunks(4).map(|p| p[0] as f64).sum::<f64>();
        assert!((0.3..0.95).contains(&(sky(&plain) / sky(maps))), "{}: {}", k.name, sky(&plain) / sky(maps));
        assert!(same(&plain.albedo, &maps.albedo) && plain.orm.mips[0].chunks(4).zip(maps.orm.mips[0].chunks(4)).all(|(a, b)| a[1..] == b[1..] && a[0] <= b[0]));
        for v in &k.variants {
            let (full, light) = (&v[0], v.last().unwrap());
            assert!(full.tris() <= 5000, "{}: {} triangles close by", k.name, full.tris());
            assert!((60..=150).contains(&light.tris()), "{}: {} triangles further off", k.name, light.tris());
            // The light one fills the same room, or it would jump where they swap.
            let ((a, b), (c, d)) = (full.bounds(), light.bounds());
            assert!(((b - a) - (d - c)).abs().max_element() < 0.3 * (b - a).max_element(), "{}: {} against {}", k.name, b - a, d - c);
        }
        let share = |i: usize| maps.albedo.mips[i].chunks(4).filter(|p| p[3] >= 128).count() as f32 / (maps.albedo.mips[i].len() / 4) as f32;
        assert!(share(0) > 0.05 && (share(2) / share(0) - 1.0).abs() < 0.25, "{}: thins out in small copies, {} to {}", k.name, share(0), share(2));
    }
    assert_eq!(cliff().grown.kinds.iter().filter(|k| k.light.is_some()).count(), 2);
}
#[test]
fn a_thin_wall_keeps_its_sides_apart() {
    // A plate 4 cm thick: a wet shelf in front, a dry face behind.
    let mut m = wall(&[(0.6, 0.8), (0.0, 0.85), (0.0, 3.0)], 3.0, false);
    let back = wall(&[(0.0, 0.8), (0.0, 3.0)], 3.0, false);
    m.append(&back, |p| Vec3::new(-p.x, p.y, -0.04 - p.z), |n| Vec3::new(-n.x, n.y, -n.z));
    let f = GrowthField::new(&m, None, 5);
    let ledge = |back: bool| f.points.iter().zip(&f.places).filter(|(p, _)| (p.z < -0.02) == back).map(|(_, l)| l.ledge).fold(0f32, f32::max);
    assert!(ledge(false) > 0.2 && ledge(true) == 0.0);
}

#[test]
fn a_single_texel_conflict_has_a_soft_moss_edge_in_metres() {
    let mut m = wall(&[(0.9, 0.), (0.9, 1.2), (0.45, 1.25), (0.40, 1.9), (0.95, 2.2)], 1., false);
    // One column in 256, about 4 mm on the host. Sample all the way down the shelf.
    let mut strip = wall(&[(0., 0.), (0., 0.25)], 0.25, false);
    for uv in &mut strip.uv { uv.x = (128. + uv.x) / 256. }
    m.append(&strip, |p| p + Vec3::X * 8., |n| n);
    let bake = |m: &MeshData| grow(Host { mesh: m, tex: maps(256), mask: None }, &much(1.)).moss.unwrap();
    let faded = bake(&m);
    // Move just the conflict to the far left. Keep geometry and water identical.
    let begin = m.uv.len() - strip.uv.len();
    for uv in &mut m.uv[begin..] { uv.x -= 0.5 }
    let control = bake(&m);
    for channel in [0, 1] {
        let total = |mask: &Tex, x: usize| mask.mips[0].chunks_exact(256 * 4).map(|row| row[4*x + channel] as f32).sum::<f32>();
        assert_eq!(total(&faded, 128), 0.);
        for step in [-1isize, 1] {
            let [first, middle, full] = [1, 2, 6].map(|i| {
                let x = (128 + i * step) as usize;
                let before = total(&control, x);
                assert!(before > 100., "need moss and moisture in the control");
                total(&faded, x) / before
            });
            assert!(first < 0.12 && middle > first && middle < 0.65 && full > 0.95,
                "channel {channel}, side {step}: {first}, {middle}, {full}");
        }
    }
}

// A panel starts at column 16. A second one takes column 17, leaving
// exactly one texel from which the twelve columns of padding must grow.
fn panel_conflict(height: f32, rows: usize) -> Grown {
    let mut m = wall(&[(0., 0.), (0., height)], 0.4, false);
    for uv in &mut m.uv { uv.x = (16. + 240. * uv.x) / 256. }
    let mut strip = wall(&[(0., 0.), (0., 0.02)], 0.25, false);
    for uv in &mut strip.uv {
        uv.x = (17. + uv.x) / 256.;
        uv.y = 1. - uv.y * rows as f32 / 256.;
    }
    m.append(&strip, |p| p - Vec3::Z * 0.1, |n| n);
    grow(Host { mesh: &m, tex: maps(256), mask: None }, &much(1.))
}

#[test]
fn seam_padding_carries_the_fade_all_twelve_pixels() {
    let g = panel_conflict(4., 256);
    let mask = &g.moss.as_ref().unwrap().mips[0];
    let wet = |x: usize| mask.chunks_exact(256 * 4).map(|row| row[4*x + 1]).max().unwrap();
    assert!(wet(32) > 100);
    assert_eq!(wet(17), 0);
    for x in 4..=16 { assert!(wet(x) < 8, "column {x} has moisture {}", wet(x)) }
}

#[test]
fn a_small_stone_recovers_within_half_a_percent_of_its_size() {
    let g = panel_conflict(0.4, 256);
    let mask = &g.moss.as_ref().unwrap().mips[0];
    let wet = |x: usize| mask.chunks_exact(256 * 4).map(|row| row[4*x + 1]).max().unwrap();
    assert_eq!(wet(17), 0);
    assert!(wet(19) > 100, "still dry 2.5 mm from the conflict");
}

#[test]
fn tiny_specks_keep_the_first_surface_without_a_fringe() {
    let g = panel_conflict(4., 4);
    assert_eq!(g.skipped_area, 0.);
    let control = panel_conflict(4., 1);
    assert_eq!(control.skipped_area, 0.);
    let original = control.moss.unwrap();
    let mask = g.moss.unwrap();
    assert!(mask.mips[0][4 * (255 * 256 + 17) + 1] > 100);
    assert_eq!(mask.mips[0], original.mips[0]);
    assert!(panel_conflict(4., 5).skipped_area > 0.);
}

#[test]
fn a_fading_cushion_never_steepens_the_flat_stone() {
    // Keep the same shelf, seed and water. Move a narrow UV conflict from
    // the middle to the far left to see the same cushion without its fade.
    let mut m = wall(&[(0.9, 0.), (0.9, 1.2), (0.45, 1.25), (0.40, 1.9), (0.95, 2.2)], 1., false);
    let mut strip = wall(&[(0., 0.), (0., 0.25)], 0.25, false);
    for uv in &mut strip.uv { uv.x = (128. + uv.x) / 256. }
    let begin = m.uv.len();
    m.append(&strip, |p| p + Vec3::X * 8., |n| n);
    let bake = |m: &MeshData| grow(Host { mesh: m, tex: maps(256), mask: None }, &much(1.));
    let faded = bake(&m);
    for uv in &mut m.uv[begin..] { uv.x -= 0.5 }
    let full = bake(&m);
    let mut checked = 0;
    for y in 0..256 {
        for x in 123..=133 {
            if x == 128 { continue }
            let i = (y * 256 + x) * 4;
            let tilt = |g: &Grown| {
                let p = &g.tex.normal.mips[0][i..];
                let v = Vec2::new(p[0] as f32, p[1] as f32) - Vec2::splat(127.5);
                v.length().atan2(p[2] as f32 - 127.5).to_degrees()
            };
            if faded.moss.as_ref().unwrap().mips[0][i] < full.moss.as_ref().unwrap().mips[0][i] { checked += 1 }
            // Allow for rounding both normals to 8 bits.
            assert!(tilt(&faded) <= tilt(&full) + 1., "({x},{y}) {} vs {} degrees", tilt(&faded), tilt(&full));
        }
    }
    assert!(checked > 20, "only {checked} samples actually faded");
}
