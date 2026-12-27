//! Writes trees, ivy, hedges and reeds as GLB: cargo run --release --example trees -- FOLDER [FILTER]
use artifactgen::export::*;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::skin::TreeKind;
use artifactgen::tree::*;
use artifactgen::{MeshData, PbrTextures};
fn save(path: String, parts: &[(&MeshData, &PbrTextures, Vec3)]) {
    let parts: Vec<_> = parts.iter().filter(|p| !p.0.idx.is_empty()).collect();
    let mats: Vec<_> = parts.iter().map(|p| GlbMaterial { name: "m".into(), tex: p.1, double_sided: true }).collect();
    let nodes: Vec<_> = parts.iter().enumerate().map(|(i, p)| GlbNode { name: format!("part{i}"), mesh: p.0, material: i, at: p.2 }).collect();
    std::fs::write(path, glb_bytes(&mats, &nodes).unwrap()).unwrap();
}
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/trees".into());
    let only = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let all = [("oak", TreeParams::fit(TreeKind::Oak, 12.0, 1)), ("pine", TreeParams::fit(TreeKind::Pine, 16.0, 2)), ("beech", TreeParams::fit(TreeKind::Beech, 14.0, 3)), ("birch", TreeParams::fit(TreeKind::Birch, 12.0, 4)), ("dead", TreeParams::fit(TreeKind::Oak, 9.0, 5).dead()), ("deadpine", TreeParams::fit(TreeKind::Pine, 12.0, 6).dead())];
    for (n, p) in all.iter().filter(|t| t.0.contains(&only)) {
        let t = generate_tree(p);
        println!("{n}: {:.1} s, wood {:?} leaves {:?} triangles, far {}", t.ms / 1e3, t.lods.iter().map(|l| l.wood.tris()).collect::<Vec<_>>(), t.lods.iter().map(|l| l.leaves.tris()).collect::<Vec<_>>(), t.far.mesh.tris());
        let leaf = t.leaves.as_ref().unwrap_or(&t.bark.tex);
        let gap = Vec3::X * p.height * 1.05;
        save(format!("{dir}/{n}.glb"), &[(&t.lods[0].wood, &t.bark.tex, Vec3::ZERO), (&t.lods[0].leaves, leaf, Vec3::ZERO), (&t.lods[2].wood, &t.bark.tex, gap), (&t.lods[2].leaves, leaf, gap), (&t.far.mesh, &t.far.tex, gap * 2.0)]);
        if let Some(l) = &t.leaves { std::fs::write(format!("{dir}/{n}_leaves.png"), png(&l.albedo)).unwrap() }
    }
    if "low".contains(&only) {
        let (h, w, r) = (Hedge::fit(Vec3::new(2.0, 1.2, 0.7), 1).grow(), Hedge { clipped: 0.0, size: Vec3::new(1.4, 1.1, 1.3), seed: 2, ..Default::default() }.grow(), Reeds::default().grow());
        let limb: Vec<Vec3> = (0..=20).map(|i| Vec3::new(i as f32 * 0.08, 1.7 + 0.2 * (i as f32 * 0.2).sin(), 0.0)).collect();
        let b = hanging_moss(&limb, 0.7, 0.8, 1, 512);
        println!("hedge {} shrub {} reeds {} beard {} triangles", h.mesh.tris(), w.mesh.tris(), r.mesh.tris(), b.mesh.tris());
        save(format!("{dir}/low.glb"), &[(&h.mesh, &h.tex, Vec3::ZERO), (&w.mesh, &w.tex, Vec3::X * 2.2), (&r.mesh, &r.tex, Vec3::X * 4.2), (&b.mesh, &b.tex, Vec3::X * 5.4)]);
    }
    if "roots".contains(&only) { roots(&dir) }
    if "limbs".contains(&only) {
        use artifactgen::skin::*;
        // A plain pole from a game, with roots and a stump added, all in one bark.
        let bark = generate_sheet(&SheetParams { material: Material::Bark(Bark { tree: TreeKind::Oak, ..Default::default() }), metres: artifactgen::glam::Vec2::ONE, texture_size: 1024, ..Default::default() });
        let pole = generate_timber(&Timber::fit(Cut::Round, Vec3::new(0.6, 3.0, 0.6), 1));
        let mut limb = broken_limb(0.2, 0.8, 2);
        let q = artifactgen::glam::Quat::from_rotation_y(0.9) * artifactgen::glam::Quat::from_rotation_x(-0.5);
        limb.pos.iter_mut().for_each(|p| *p = q * (*p + Vec3::Z * 0.22) + Vec3::Y * 1.7);
        limb.nrm.iter_mut().for_each(|n| *n = q * *n);
        limb.tan.iter_mut().for_each(|t| *t = (q * t.truncate()).extend(t.w));
        save(format!("{dir}/limbs.glb"), &[(&pole.lods[0].mesh, &pole.lods[0].tex, Vec3::ZERO), (&root_flare(0.6, 1.1, 3), &bark.tex, Vec3::ZERO), (&limb, &bark.tex, Vec3::ZERO)]);
    }
    if "ivy".contains(&only) {
        use artifactgen::skin::*;
        let p = WallParams { size: Vec3::new(4.0, 3.0, 0.6), arch: Some(artifactgen::glam::Vec2::new(1.1, 1.8)), lods: 3, texture_size: 1024, ..Default::default() };
        let w = generate_wall(&p);
        for l in &w.lods {
            let m = &l.mesh;
            let bad = m.idx.chunks_exact(3).filter(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize); (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).normalize_or_zero().dot((m.nrm[a] + m.nrm[b] + m.nrm[c]).normalize_or_zero()) < 0.1 }).count();
            println!("wall: {} triangles, {bad} turned away from their normals", m.tris());
        }
        let t = std::time::Instant::now();
        let i = Ivy { metres: 130.0, triangles: 40_000, ..Default::default() }.climb(&w.lods[2].mesh, Vec3::new(3.6, 0.05, 0.4), 1024);
        println!("ivy: {:.2} s, stems {} leaves {} triangles", t.elapsed().as_secs_f32(), i.stems.tris(), i.leaves.mesh.tris());
        let bark = generate_sheet(&SheetParams { material: Material::Bark(Bark::default()), metres: artifactgen::glam::Vec2::ONE, texture_size: 512, ..Default::default() });
        save(format!("{dir}/ivy.glb"), &[(&w.lods[0].mesh, &w.lods[0].tex, Vec3::ZERO), (&i.stems, &bark.tex, Vec3::ZERO), (&i.leaves.mesh, &i.leaves.tex, Vec3::ZERO)]);
    }
}

// The same tapered trunk on level ground and on a hillside. Draw with the tree atlas renderer.
fn roots(dir: &str) {
    use artifactgen::skin::*;
    let bark = generate_sheet(&SheetParams { material: Material::Bark(Bark::default()), metres: Vec2::ONE, texture_size: 512, ..Default::default() });
    let earth = generate_sheet(&SheetParams {
        material: Material::Road(Road { ruts: 0.0, hooves: 0.0, ..Default::default() }),
        metres: Vec2::splat(3.0), texture_size: 512, ..Default::default()
    });
    let mut pale = bark.tex.clone();
    for level in &mut pale.albedo.mips {
        for pixel in level.chunks_exact_mut(4) {
            for (v, extra) in pixel.iter_mut().zip([94, 73, 44]) {
                *v = v.saturating_add(extra)
            }
        }
    }
    for (name, grade) in [("cone", 0.0), ("slope", 20f32.to_radians().tan())] {
        let mut trunk = MeshData::default();
        for y in [-1.1, 4.0] {
            for i in 0..=64 {
                let u = i as f32 / 64.0;
                let (s, c) = (u * std::f32::consts::TAU).sin_cos();
                let p = Vec3::new(c, 0.0, s) * (2.5 - 0.4 * y) + Vec3::Y * y;
                trunk.push(p, Vec3::new(c, 0.4, s).normalize(), Vec2::new(14.0 * u, -y), Vec3::new(-s, 0.0, c).extend(1.0), Vec2::Y);
            }
        }
        for i in 0..64 {
            trunk.idx.extend([i, i + 65, i + 1, i + 1, i + 65, i + 66])
        }
        let mut flare = root_flare_on(&trunk, |x, _| x * grade, 4.2, 3).unwrap();
        let (mut limb, wood) = broken_limb_parts(0.42, 0.75, 2);
        let q = artifactgen::glam::Quat::from_rotation_x(-0.45);
        limb.pos.iter_mut().for_each(|p| *p = q * *p + Vec3::new(0.6, 2.3, 1.24));
        limb.nrm.iter_mut().for_each(|n| *n = q * *n);
        limb.tan.iter_mut().for_each(|t| *t = (q * t.truncate()).extend(t.w));
        let mut split = limb.clone();
        split.idx = limb.idx.split_off(wood.start);
        let mut floor = MeshData::default();
        for (x, z) in [(-4.5, -4.5), (-4.5, 4.5), (4.5, 4.5), (4.5, -4.5)] {
            floor.push(Vec3::new(x, x * grade, z), Vec3::new(-grade, 1.0, 0.0).normalize(), Vec2::new(z, x) / 3.0, Vec3::Z.extend(1.0), Vec2::Y);
        }
        floor.idx.extend([0, 1, 2, 0, 2, 3]);
        // Show the soil below the front edge so the buried trunk stays hidden.
        for x in [-4.5, 4.5] {
            for y in [x * grade, -4.0] {
                floor.push(Vec3::new(x, y, 4.5), Vec3::Z, Vec2::new(x, -y) / 3.0, Vec3::X.extend(-1.0), Vec2::Y);
            }
        }
        floor.idx.extend([4, 5, 7, 4, 7, 6]);
        for mesh in [&mut trunk, &mut flare, &mut limb, &mut split, &mut floor] {
            let view = artifactgen::glam::Quat::from_rotation_x(0.43);
            mesh.pos.iter_mut().for_each(|p| *p = view * *p + Vec3::Y * (1.9 + grade * 4.5));
            mesh.nrm.iter_mut().for_each(|n| *n = view * *n);
            mesh.tan.iter_mut().for_each(|t| *t = (view * t.truncate()).extend(t.w));
        }
        let parts = [(&trunk, &bark.tex), (&flare, &bark.tex), (&limb, &bark.tex), (&split, &pale), (&floor, &earth.tex)];
        let mut atlas = FarTree::draw(&parts, 1024, &|_| 0.0).tex;
        let sun = Vec3::new(-0.6, 0.7, 0.4).normalize();
        for (pixel, n) in atlas.albedo.mips[0].chunks_exact_mut(4).zip(atlas.normal.mips[0].chunks_exact(4)) {
            let normal = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32) / 127.5 - Vec3::ONE;
            let light = (0.3 + 1.5 * normal.dot(sun).max(0.0)).sqrt();
            for v in &mut pixel[..3] {
                *v = (*v as f32 * light) as u8
            }
        }
        // The first quarter looks along the ground. The other views rotate the ground plane too.
        let pixels = atlas.albedo.mips[0].chunks_exact(1024 * 4).take(512)
            .flat_map(|row| row[..512 * 4].chunks_exact(4))
            .flat_map(|p| if p[3] == 0 { [202, 215, 222, 255] } else { [p[0], p[1], p[2], 255] })
            .collect();
        let picture = artifactgen::mesh::Tex::new(512, 512, artifactgen::mesh::TexKind::Color, pixels);
        std::fs::write(format!("{dir}/{name}.png"), png(&picture)).unwrap();
    }
}
