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
    let bark = generate_sheet(&SheetParams {
        material: Material::Bark(Bark { age: 0.18, ..Default::default() }),
        metres: Vec2::ONE,
        texture_size: 512,
        ..Default::default()
    });
    let earth = generate_sheet(&SheetParams {
        material: Material::Road(Road { ruts: 0.0, hooves: 0.0, ..Default::default() }),
        metres: Vec2::splat(3.0),
        texture_size: 512,
        ..Default::default()
    });
    let triangles = std::env::var("ROOTS").map_or(2000, |v| v.parse().unwrap());
    let scene = |name: &str, grade: f32, lean: f32| {
        let mut trunk = MeshData::default();
        for j in 0..=32 {
            let y = -1.5 + j as f32 * 0.2;
            for i in 0..=144 {
                let u = i as f32 / 144.0;
                let (s, c) = (u * std::f32::consts::TAU).sin_cos();
                let p = Vec3::new(c, 0.0, s) * (2.5 - 0.4 * y) + Vec3::new(lean * y, y, 0.0);
                trunk.push(p, Vec3::new(c, 0.4 - lean * c, s).normalize(), Vec2::new(16.0 * u, -y), Vec3::new(-s, 0.0, c).extend(1.0), Vec2::Y);
                if j < 32 && i < 144 {
                    let a = j * 145 + i;
                    trunk.idx.extend([a, a + 145, a + 1, a + 1, a + 145, a + 146])
                }
            }
        }
        let mut floor = MeshData::default();
        for j in 0..=48 {
            for i in 0..=48 {
                let (x, z) = (i as f32 * 0.6 - 14.4, j as f32 * 0.22 - 4.8);
                floor.push(Vec3::new(x, x * grade, z), Vec3::new(-grade, 1.0, 0.0).normalize(), Vec2::new(z, x) / 3.0, Vec3::Z.extend(1.0), Vec2::Y);
                if i < 48 && j < 48 {
                    let a = j * 49 + i;
                    floor.idx.extend([a, a + 49, a + 1, a + 1, a + 49, a + 50]);
                }
            }
        }
        for seed in [3, 8, 17] {
            let mut flare = root_flare_on(&trunk, |x, _| x * grade, &RootParams { reach: 4.2, seed, triangles, lods: 1 }).unwrap().remove(0);
            let (mut stem, mut soil) = (trunk.clone(), floor.clone());
            // Project from eye height before drawing the front tile. Reciprocal depth
            // keeps the nearest face in front. Crop the padded border after drawing.
            let view = artifactgen::glam::Quat::from_rotation_x(0.29);
            for mesh in [&mut stem, &mut flare, &mut soil] {
                for p in &mut mesh.pos {
                    let q = view * (*p - Vec3::new(0.0, 1.7, 6.0));
                    let z = 1.0 / (-q.z).max(0.5);
                    *p = Vec3::new((q.x * z).clamp(-1.2, 1.2), 1.2 + (q.y * z).clamp(-1.2, 1.2), z.min(1.15));
                }
                mesh.nrm.iter_mut().for_each(|n| *n = view * *n);
                mesh.tan.iter_mut().for_each(|t| *t = (view * t.truncate()).extend(t.w));
            }
            let parts = [(&stem, &bark.tex), (&flare, &bark.tex), (&soil, &earth.tex)];
            let atlas = FarTree::draw(&parts, 1024, &|_| 0.0).tex;
            let sun = Vec3::new(-0.92, 0.35, 0.18).normalize();
            let mut pixels = Vec::new();
            for y in 92..392 {
                for x in 16..496 {
                    let i = (y * 1024 + x) * 4;
                    let n = &atlas.normal.mips[0][i..i + 3];
                    let normal = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32) / 127.5 - Vec3::ONE;
                    let light = (0.19 + 1.95 * normal.dot(sun).max(0.0)).sqrt();
                    let rgba = &atlas.albedo.mips[0][i..i + 4];
                    if rgba[3] == 0 {
                        pixels.extend([202, 215, 222, 255]);
                    } else {
                        pixels.extend(rgba[..3].iter().map(|v| (*v as f32 * light) as u8));
                        pixels.push(255);
                    }
                }
            }
            let picture = artifactgen::mesh::Tex::new(480, 300, artifactgen::mesh::TexKind::Color, pixels);
            std::fs::write(format!("{dir}/{name}-{seed}.png"), png(&picture)).unwrap();
        }
    };
    std::thread::scope(|s| {
        for (name, grade, lean) in [("cone", 0.0, 0.0), ("lean", 0.0, 0.32), ("slope", 20f32.to_radians().tan(), 0.0)] {
            let scene = &scene;
            s.spawn(move || scene(name, grade, lean));
        }
    });
}
