use artifactgen::MeshData;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;

fn all() -> Vec<Material> {
    let mut m: Vec<Material> = Style::ALL.iter().map(|s| Material::Masonry(Masonry::of(*s, RockKind::Granite))).collect();
    m.extend(RockKind::ALL.iter().map(|k| Material::Cliff(Cliff::of(*k))));
    m.extend(TreeKind::ALL.iter().map(|t| Material::Bark(Bark { tree: *t, ..Default::default() })));
    m.extend(Cover::ALL.iter().map(|c| Material::Roof(Roof::of(*c))));
    m.extend([Material::Road(Road::default()), Material::Ice(Ice::default())]);
    m.extend([Material::Plaster(Plaster::default()), Material::Metal(Metal::default())]);
    m
}
fn small(material: Material, variant: u32) -> Sheet {
    generate_sheet(&SheetParams { material, metres: Vec2::splat(4.0), texture_size: 256, variant, ..Default::default() })
}
/// The step from the last pixel back to the first is like any other step.
#[test]
fn sheets_repeat_without_a_seam() {
    for m in all() {
        let s = small(m.clone(), 0).height;
        let n = s.width;
        let step = |a: u32| (0..n).map(|y| (s.metres(a, y) - s.metres((a + 1) % n, y)).abs()).sum::<f32>() / n as f32;
        let rise = |a: u32| (0..n).map(|x| (s.metres(x, a) - s.metres(x, (a + 1) % n)).abs()).sum::<f32>() / n as f32;
        for f in [&step as &dyn Fn(u32) -> f32, &rise] {
            let most = (0..n - 1).map(f).fold(0.0, f32::max);
            assert!(f(n - 1) <= most * 1.25, "{m:?}: {} at the border, {most} inside", f(n - 1));
        }
    }
}
/// Any variant fits beside any other: their border pixels agree, and their middles do not.
#[test]
fn variants_share_their_edges() {
    for m in all() {
        let (a, b) = (small(m.clone(), 0).height, small(m.clone(), 7).height);
        let n = a.width;
        let deep = a.high - a.low;
        let off = |x: u32, y: u32| (a.metres(x, y) - b.metres(x, y)).abs() / deep;
        let edge = (0..n).flat_map(|i| [off(0, i), off(n - 1, i), off(i, 0), off(i, n - 1)]).sum::<f32>() / (4 * n) as f32;
        let middle = (0..n).map(|i| off(i, n / 2) + off(n / 2, i)).sum::<f32>() / (2 * n) as f32;
        assert!(edge < 0.012, "{m:?}: borders differ by {edge}");
        assert!(middle > edge * 3.0 && middle > 0.01, "{m:?}: middles differ by {middle}");
    }
}
fn cube(size: Vec3) -> MeshData {
    let mut m = MeshData::default();
    for ax in 0..3 {
        for sg in [-1.0f32, 1.0] {
            let e = |k: usize, v: f32| Vec3::from_array(std::array::from_fn(|i| if i == k { v } else { 0.0 }));
            let (n, u) = (e(ax, sg), e((ax + 1) % 3, 1.0));
            let v = n.cross(u);
            let b = m.pos.len() as u32;
            m.pos.extend([(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, d)| (n + u * a + v * d) * size * 0.5));
            m.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
    m
}
#[test]
fn a_given_mesh_keeps_its_shape() {
    let m = cube(Vec3::new(2.0, 1.5, 1.0));
    for material in all() {
        let w = weather(&m, &WeatherParams { material: material.clone(), texture_size: 256, growth: Growth { moss: 0.5, ..Default::default() }, ..Default::default() }).unwrap();
        assert_eq!(w.mesh.tris(), 12);
        for (a, b) in m.idx.iter().zip(&w.mesh.idx) {
            assert!(m.pos[*a as usize].distance(w.mesh.pos[*b as usize]) < 1e-5);
        }
        assert!(w.mesh.uv.iter().all(|u| u.min_element() >= 0.0 && u.max_element() <= 1.0));
        assert!(w.height.high - w.height.low < 2.0, "{material:?}");
    }
    assert!(weather(&MeshData::default(), &WeatherParams::default()).is_err());
}
/// The foot, the ledge and the corners all leave their mark.
#[test]
fn growth_knows_the_shape() {
    let w = weather(&cube(Vec3::new(2.0, 2.0, 2.0)), &WeatherParams { texture_size: 512, ..Default::default() }).unwrap();
    let mask = &w.mask.mips[0];
    let (mut low, mut high) = ((0f32, 0f32), (0f32, 0f32));
    // Read the dirt and the runs at places on the walls, through the mesh's own UVs.
    for t in w.mesh.idx.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| t[k] as usize);
        if w.mesh.nrm[v[0]].y.abs() > 0.5 { continue }
        for i in 0..400 {
            let (a, b) = ((i % 20) as f32 / 20.0, (i / 20) as f32 / 20.0);
            let c = if a + b > 1.0 { [1.0 - a, 1.0 - b, a + b - 1.0] } else { [a, b, 1.0 - a - b] };
            let y = (0..3).map(|k| w.mesh.pos[v[k]].y * c[k]).sum::<f32>() + 1.0;
            let uv = (0..3).map(|k| w.mesh.uv[v[k]] * c[k]).sum::<Vec2>() * 511.0;
            let o = (uv.y as usize * 512 + uv.x as usize) * 4;
            let s = if y < 0.15 { &mut low } else if y > 1.4 { &mut high } else { continue };
            *s = (s.0 + mask[o + 1] as f32 - mask[o + 2] as f32, s.1 + 1.0);
        }
    }
    assert!(low.0 / low.1 > high.0 / high.1 + 20.0, "soil gathers at the foot and water at the top: {low:?} {high:?}");
}

#[test]
fn a_big_surface_fits_the_card() {
    // Measured small and scaled up: every map grows by the same factor.
    let mut s = generate_sheet(&SheetParams { texture_size: 256, ..Default::default() });
    s.tex.compress_small();
    let mut h = s.height.tex();
    h.halve();
    h.compress(artifactgen::TexFormat::Bc4);
    let mb = [&s.tex.albedo, &s.tex.normal, &s.tex.orm, &h].iter().map(|t| t.bytes()).sum::<usize>() as f32 * 256.0 / 1e6;
    assert!(mb < 45.0, "{mb} MB at 4096");
}

/// Every place on a laid surface is covered once, and bands of stones only move by whole bands and end at joints.
#[test]
fn a_laid_surface_has_no_grid_and_cuts_no_stone() {
    let cliff = SheetParams { material: Material::Cliff(Cliff::default()), metres: Vec2::splat(32.0), ..Default::default() }.laying().unwrap();
    let mut shifts = std::collections::BTreeSet::new();
    for i in 0..20_000 {
        let at = Vec2::new((i % 200) as f32 * 1.03, (i / 200) as f32 * 0.61) - 40.0;
        let taps = cliff.taps(at);
        let w = taps.map(|t| t.weight);
        assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-4 && w.iter().all(|w| *w >= 0.0));
        assert!((meet(w, [0.2, 0.9, 0.5, 1.0]).iter().sum::<f32>() - 1.0).abs() < 1e-4);
        if w[0] == 1.0 { let s = ((taps[0].uv - at / 32.0).x * 50.0).round() as i32; shifts.insert(s); }
    }
    assert!(shifts.len() > 30, "{}", shifts.len());
    assert!(SheetParams { material: Material::Road(Road::default()), ..Default::default() }.laying().is_none());
    for style in Style::ALL {
        let p = SheetParams { material: Material::Masonry(Masonry::of(style, RockKind::Granite)), metres: Vec2::new(8.0, 4.0), texture_size: 1024, ..Default::default() };
        let lay = p.laying().unwrap();
        for i in 0..500 {
            let at = Vec2::new(i as f32 * 0.37, i as f32 * 0.113);
            let t = lay.taps(at)[0];
            assert_eq!(t.weight, 1.0);
            let k = (t.uv.y * 4.0 - at.y) / lay.band;
            assert!((k - k.round()).abs() < 0.01, "{style:?}: {k}");
        }
        // Red of the mask is the joint. Rubble has crooked ones, which the picture shows and this does not follow.
        if style == Style::Rubble { continue }
        let s = generate_sheet(&p);
        let (w, h) = (s.mask.size as usize, s.mask.height as usize);
        let red = |x: usize, y: usize| s.mask.mips[0][(y % h * w + x % w) * 4] as f32 / 255.0;
        let all = (0..w * h).map(|o| red(o % w, o / w)).sum::<f32>() / (w * h) as f32;
        let bands = (4.0 / lay.band).round() as usize;
        let level = (0..bands).flat_map(|b| (0..w).map(move |x| (x, b * h / bands))).map(|(x, y)| red(x, y).max(red(x, y + h - 1))).sum::<f32>() / (w * bands) as f32;
        let end = (0..h).map(|y| red(0, y).max(red(w - 1, y))).sum::<f32>() / h as f32;
        assert!(level > all + 0.3 && end > all + 0.3, "{style:?}: joints {level} between bands, {end} at the ends, {all} everywhere");
    }
}
