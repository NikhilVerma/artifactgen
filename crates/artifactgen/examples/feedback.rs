//! Checks what a game asked for: rubble that is no heap of cubes, boulders that touch their box in points, and rocks that
//! stay near an outline. cargo run --release --example feedback -- FOLDER [boxes|rubble|within]
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::{MeshData, export::*, rock::*};
fn touching(m: &MeshData) -> f32 {
    let (lo, hi) = m.bounds();
    let (mut on, mut all) = (0.0, 0.0);
    for t in m.idx.chunks_exact(3) {
        let v = [t[0], t[1], t[2]].map(|i| m.pos[i as usize]);
        let a = (v[1] - v[0]).cross(v[2] - v[0]).length();
        let c = ((v[0] + v[1] + v[2]) / 3.0 - lo) / (hi - lo);
        // The foot stands on the ground, so it does not count.
        if c.y > 0.05 {
            all += a;
            if c.min_element() < 0.02 || c.max_element() > 0.98 { on += a }
        }
    }
    on / all
}
/// A ball of 80 triangles, squashed, as an old game would store a boulder.
fn old_ball(open: bool) -> Outline {
    let g = (1.0 + 5f32.sqrt()) / 2.0;
    let mut pos: Vec<Vec3> = [(-1.0, g, 0.0), (1.0, g, 0.0), (-1.0, -g, 0.0), (1.0, -g, 0.0), (0.0, -1.0, g), (0.0, 1.0, g), (0.0, -1.0, -g), (0.0, 1.0, -g), (g, 0.0, -1.0), (g, 0.0, 1.0), (-g, 0.0, -1.0), (-g, 0.0, 1.0)].map(|v| Vec3::from(v).normalize()).to_vec();
    let f = [0, 11, 5, 0, 5, 1, 0, 1, 7, 0, 7, 10, 0, 10, 11, 1, 5, 9, 5, 11, 4, 11, 10, 2, 10, 7, 6, 7, 1, 8, 3, 9, 4, 3, 4, 2, 3, 2, 6, 3, 6, 8, 3, 8, 9, 4, 9, 5, 2, 4, 11, 6, 2, 10, 8, 6, 7, 9, 8, 1];
    let mut idx = vec![];
    for t in f.chunks_exact(3) {
        let m: Vec<u32> = (0..3).map(|k| { pos.push((pos[t[k] as usize] + pos[t[(k + 1) % 3] as usize]).normalize()); pos.len() as u32 - 1 }).collect();
        idx.extend([t[0], m[0], m[2], t[1], m[1], m[0], t[2], m[2], m[1], m[0], m[1], m[2]].map(|i| i as u32));
    }
    pos.iter_mut().for_each(|p| *p *= Vec3::new(1.0, 0.72, 0.85));
    if open {
        // Old meshes leave the underside out.
        idx = idx.chunks_exact(3).filter(|t| t.iter().map(|i| pos[*i as usize].y).sum::<f32>() > -1.4).flatten().copied().collect();
    }
    Outline::Mesh { pos, idx }
}
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/feedback".into());
    let what = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let quick = |p: RockParams| RockParams { texture_size: 1024, lods: 2, ..p };
    let save = |n: &str, r: &[(MeshData, usize, Vec3)], tex: &[&artifactgen::PbrTextures]| {
        let mats: Vec<_> = tex.iter().map(|t| GlbMaterial { name: "rock".into(), tex: t, double_sided: false }).collect();
        let nodes: Vec<_> = r.iter().map(|r| GlbNode { name: "rock".into(), mesh: &r.0, material: r.1, at: r.2 }).collect();
        std::fs::write(format!("{dir}/{n}.glb"), glb_bytes(&mats, &nodes).unwrap()).unwrap();
    };
    if what.is_empty() || what == "boxes" {
        let (mut keep, mut x) = (vec![], 0.0);
        for kind in [RockKind::Limestone, RockKind::Granite, RockKind::Sandstone] {
            for size in [2.0, 0.5] {
                let b = Vec3::new(1.0, 0.7, 0.85) * size;
                let r = generate(&quick(RockParams::fit(kind, b, 8).unwrap())).unwrap();
                let before = generate(&RockParams { slant: 0.0, texture_size: 64, lods: 1, ..r.params.clone() }).unwrap();
                print!("slant 0: {:.1} %, now ", touching(&before.lods[0].mesh) * 100.0);
                println!("{kind:?} {size} m: {:.1} % of the surface touches the box, stretch {:.2}", touching(&r.lods[0].mesh) * 100.0, r.stretch);
                keep.push((r, x));
                x += size * 0.6 + 0.6;
            }
        }
        save("boxes", &keep.iter().enumerate().map(|(i, r)| (r.0.lods[0].mesh.clone(), i, Vec3::X * r.1)).collect::<Vec<_>>(), &keep.iter().map(|r| &r.0.lods[0].tex).collect::<Vec<_>>());
    }
    if what.is_empty() || what == "rubble" {
        let f = generate_family(&FamilyParams { sizes: (0.06, 0.6), count: 16, ..FamilyParams::new(RockKind::Limestone, 8) }).unwrap();
        let mut at = Vec2::ZERO;
        let s: Vec<_> = f.stones.iter().rev().enumerate().map(|(i, s)| { if i % 6 == 0 { at = Vec2::new(0.0, at.y + 0.6) } at.x += s.params.size * 1.15 + 0.05; (s.lods[0].clone(), 0, Vec3::new(at.x - s.params.size * 0.5, 0.0, at.y)) }).collect();
        println!("rubble: {:?} triangles", s.iter().map(|s| s.0.tris()).collect::<Vec<_>>());
        save("rubble", &s, &[&f.tex]);
    }
    if what.is_empty() || what == "within" {
        let mut keep = vec![];
        for (i, (how, within, soften, open)) in [(How::Broken, None, 0.0, false), (How::Broken, Some(0.15), 0.0, true), (How::Cut, Some(0.15), 0.35, false)].into_iter().enumerate() {
            let p = RockParams::fit_outline(RockKind::Granite, Carve { outline: old_ball(open), how, strict: 1.0, age: 1.0, marks: 0.0, within, soften, ..Default::default() }, 4.6, 3).unwrap();
            let r = generate(&RockParams { lods: 4, ..quick(p) }).unwrap();
            println!("{how:?} within {within:?} soften {soften}: strays (out, in) {:.3?} m, open edges {}, stands {:.2} m out of 1 collider and {:.2} m out of 6", r.stray(), r.lods[0].mesh.open_edges(), proud(&r.lods[0].mesh, &r.colliders(1, 64)), proud(&r.lods[0].mesh, &r.colliders(6, 64)));
            keep.push((r, i as f32 * 5.2));
        }
        std::fs::write(format!("{dir}/shade.png"), png(&ground_shade(&keep[0].0.lods[3].mesh, 256).tex)).unwrap();
        save("within", &keep.iter().enumerate().map(|(i, r)| (r.0.lods[0].mesh.clone(), i, Vec3::X * r.1)).collect::<Vec<_>>(), &keep.iter().map(|r| &r.0.lods[0].tex).collect::<Vec<_>>());
    }
}
