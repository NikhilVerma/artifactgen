//! Writes walls and timber as GLB: cargo run --release --example built -- FOLDER [FILTER]
use artifactgen::export::*;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/built".into());
    let only = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let save = |n: &str, ps: &[(Piece, Vec3)]| {
        for (l, name) in [(0, n.to_string()), (2, format!("{n}_far"))] {
            let ps: Vec<_> = ps.iter().map(|p| (&p.0.lods[l.min(p.0.lods.len() - 1)], p.1)).collect();
            let mats: Vec<_> = ps.iter().map(|p| GlbMaterial { name: "m".into(), tex: &p.0.tex, double_sided: false }).collect();
            let nodes: Vec<_> = ps.iter().enumerate().map(|(i, p)| GlbNode { name: format!("{name}{i}"), mesh: &p.0.mesh, material: i, at: p.1 }).collect();
            std::fs::write(format!("{dir}/{name}.glb"), glb_bytes(&mats, &nodes).unwrap()).unwrap();
        }
        println!("{n}: {:.1} s, {:?}, {:.1} mm a texel, open edges {}", ps.iter().map(|p| p.0.ms).sum::<f32>() / 1e3, ps[0].0.lods.iter().map(|l| l.mesh.tris()).collect::<Vec<_>>(), ps[0].0.lods[0].texel_mm, ps.iter().flat_map(|p| &p.0.lods).map(|l| l.mesh.open_edges()).sum::<usize>());
    };
    let walls = [
        ("wall_castle", WallParams { size: Vec3::new(4.0, 3.2, 0.6), battlements: true, arch: Some(Vec2::new(1.1, 1.8)), masonry: Masonry { block: Vec2::new(0.55, 0.17), ..Masonry::of(Style::Cut, RockKind::Limestone) }, ..Default::default() }),
        ("wall_broken", WallParams { size: Vec3::new(4.0, 2.6, 0.6), broken: 0.6, masonry: Masonry::of(Style::Cut, RockKind::Sandstone), ..Default::default() }),
        ("wall_slates", WallParams { size: Vec3::new(3.0, 1.4, 0.5), broken: 0.4, masonry: Masonry::of(Style::Slates, RockKind::Slate), ..Default::default() }),
        ("wall_brick", WallParams { size: Vec3::new(3.0, 2.4, 0.34), broken: 0.5, arch: None, masonry: Masonry::of(Style::Brick, RockKind::Slate), ..Default::default() }),
    ];
    for (n, p) in walls.iter().filter(|w| w.0.contains(&only)) {
        let mut all = vec![(generate_wall(p), Vec3::ZERO)];
        if p.broken > 0.0 {
            all.extend(fallen_blocks(p, 6).into_iter().enumerate().map(|(i, b)| (b, Vec3::new(p.size.x - 0.9 + i as f32 * 0.33, 0.0, 0.75 + 0.35 * (i % 3) as f32 - 0.6 * (i % 2) as f32))));
        }
        save(n, &all);
    }
    for c in Cover::ALL {
        let n = format!("eave_{c:?}");
        if n.contains(&only) { save(&n, &[(Roof::of(c).eave(2.0, 1, 1024, 30_000), Vec3::ZERO)]) }
    }
    let t = |cut, x, y, z, seed| Timber::fit(cut, Vec3::new(x, y, z), seed);
    let wood = [
        ("wood_beams", (0..5).map(|i| Timber { broken: [0.0, 1.0 + 0.25 * i as f32], oak: i % 2 == 0, age: 0.3 + 0.14 * i as f32, ..t(Cut::Sawn, 1.6, 0.17, 0.15, 10 + i) }).collect::<Vec<_>>()),
        ("wood_planks", (0..6).map(|i| Timber { broken: [0.0, if i % 3 == 1 { 2.5 } else { 0.0 }], oak: i % 2 == 0, age: 0.15 + 0.15 * i as f32, ..t(Cut::Sawn, 1.6, 0.03, 0.20, 30 + i) }).collect()),
        ("wood_posts", (0..5).map(|i| t(if i < 3 { Cut::Pointed } else { Cut::Round }, 0.19, 2.0, 0.19, 50 + i)).collect()),
    ];
    for (n, ps) in wood.iter().filter(|w| w.0.contains(&only)) {
        let up = ps[0].size.y > 1.0;
        let all: Vec<_> = ps.iter().enumerate().map(|(i, p)| (generate_timber(p), if up { Vec3::X * i as f32 * 0.23 } else { Vec3::Z * i as f32 * 0.3 })).collect();
        save(n, &all);
    }
}
