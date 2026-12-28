//! What grows on a cliff has to be held, reached by water and free to hang. Zero has to change nothing.
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
use artifactgen::{MeshData, PbrTextures, Tex, TexKind};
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
        let grown = overgrow(Host { mesh: &mesh, tex: sheet.tex.clone(), mask: Some(&sheet.mask) }, &much(0.7));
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
fn of<'a>(g: &'a Grown, name: &str) -> Vec<&'a Stand> {
    let k = g.kinds.iter().position(|k| k.name == name).unwrap() as u32;
    g.stands.iter().filter(|s| s.kind == k).collect()
}

#[test]
fn zero_changes_nothing() {
    let c = cliff();
    for p in [Overgrown::default(), much(0.0), much(-1.0), much(f32::NAN)] {
        let g = overgrow(Host { mesh: &c.mesh, tex: c.sheet.tex.clone(), mask: Some(&c.sheet.mask) }, &p);
        assert!(same(&g.tex.albedo, &c.sheet.tex.albedo) && same(&g.tex.normal, &c.sheet.tex.normal) && same(&g.tex.orm, &c.sheet.tex.orm));
        assert!(g.stands.is_empty() && g.kinds.is_empty() && g.moss.is_none());
    }
}
#[test]
fn any_number_of_workers_gives_the_same() {
    let m = shelves();
    let run = |n| rayon::ThreadPoolBuilder::new().num_threads(n).build().unwrap().install(|| overgrow(Host { mesh: &m, tex: maps(256), mask: None }, &much(0.8)));
    let (a, b) = (run(1), run(5));
    assert!(!a.stands.is_empty());
    assert!(a.kinds.iter().flat_map(|k| k.variants.iter()).all(|v| v[0].tris() > 0), "a plant without a mesh");
    assert_eq!(a.stands, b.stands);
    assert!(same(&a.tex.albedo, &b.tex.albedo) && same(&a.tex.normal, &b.tex.normal) && same(&a.moss.unwrap(), &b.moss.unwrap()));
}
#[test]
fn every_stem_is_held() {
    for (g, m) in [(&cliff().grown, &cliff().mesh), (&overgrow(Host { mesh: &shelves(), tex: maps(256), mask: None }, &much(0.8)), &shelves())] {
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
    let all = [5, 6, 7, 8].map(|seed| overgrow(Host { mesh: &shelf, tex: maps(256), mask: None }, &Overgrown { seed, ..much(1.0) }));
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
    let g = overgrow(Host { mesh: &shelf, tex: maps(256), mask: None }, &much(1.0));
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
    let g = overgrow(Host { mesh: &slab, tex: maps(256), mask: None }, &much(0.6));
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
    let g = overgrow(Host { mesh: &m, tex: maps(256), mask: None }, &much(0.8));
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
    let all: usize = cliff().grown.kinds.iter().flat_map(|k| [Some(&k.tex), k.light.as_ref()]).flatten().map(|t| t.albedo.bytes() + t.normal.bytes() + t.orm.bytes()).sum();
    assert!(all < 60_000_000, "{} MB", all / 1_000_000);
}
/// A cliff carries thousands of tufts, so what one of them costs is part of the promise.
#[test]
fn tufts_stay_light() {
    for k in &cliff().grown.kinds {
        assert!(k.ends.windows(2).all(|e| e[0] < e[1]), "{}: a level ends before the one in front of it", k.name);
        assert!(k.variants.iter().all(|v| v.len() == k.ends.len()), "{}: every level needs its distance", k.name);
        assert!(k.shadows.is_empty() || k.shadows.len() == k.variants.len(), "{}: a shadow for each variant", k.name);
        let Some(maps) = &k.light else { continue };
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
