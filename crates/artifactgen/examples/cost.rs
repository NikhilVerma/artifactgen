//! What each asset costs: bake time, triangles per level of detail, texture memory.
use artifactgen::{PbrTextures, cover::*, rock::*};
fn mb(t: &PbrTextures) -> f32 {
    [&t.albedo, &t.normal, &t.orm].iter().flat_map(|t| &t.mips).map(|m| m.len()).sum::<usize>() as f32 / 1048576.0
}
fn main() {
    // `cost rocks`, `cost plants`, or `cost rocks pebble` for one row.
    let part = std::env::args().nth(1).unwrap_or_default();
    let only = std::env::args().nth(2).unwrap_or_default();
    if part != "plants" {
        println!("rock | box m | texture | seconds | triangles per LOD | MB plain | MB packed");
        let boxes = [("pebble", [0.05, 0.022, 0.035]), ("cobble", [0.18, 0.11, 0.14]), ("small boulder", [0.7, 0.5, 0.6]), ("boulder", [2.4, 1.5, 1.9]), ("outcrop", [7.0, 8.2, 6.7])];
        let sized = boxes.map(|(n, b)| (n, RockParams::fit(RockKind::Granite, b.into(), 7).unwrap()));
        let cliff = ("cliff", RockParams::cliff(RockKind::Limestone, [8.0, 5.0, 1.6].into(), 7).unwrap());
        for (name, p) in sized.into_iter().chain([cliff]).chain(presets()).filter(|p| p.0.contains(&only)) {
            let t = std::time::Instant::now();
            let mut r = generate(&p).unwrap();
            let s = t.elapsed().as_secs_f32();
            let plain = r.texture_bytes() as f32 / 1048576.0;
            r.compress();
            println!("{name} | {:.2?} | {} | {s:.1} | {:?} | {plain:.1} | {:.1}", p.extent().to_array(), p.texture_size, r.lods.iter().map(|l| l.mesh.tris()).collect::<Vec<_>>(), r.texture_bytes() as f32 / 1048576.0);
        }
        if only.is_empty() || "family of 10".contains(&only) {
            let t = std::time::Instant::now();
            let mut f = generate_family(&FamilyParams::new(RockKind::Granite, 1)).unwrap();
            f.compress();
            println!("family of 10 | 0.05 to 2 | 2048 | {:.1} | {:?} | | {:.1}", t.elapsed().as_secs_f32(), f.stones.iter().map(|s| s.lods[0].tris()).collect::<Vec<_>>(), (mb(&f.tex) + f.mask.bytes() as f32 / 1048576.0));
        }
    }
    if part == "rocks" {
        return;
    }
    println!("plant | radius m | seconds | triangles per LOD | MB");
    for species in Species::ALL {
        let c = generate_cover(&CoverParams { species, ..Default::default() });
        println!("{species:?} | {} | {:.1} | {:?} | {:.0}", species.radius(), c.ms / 1e3, c.variants[0].each_ref().map(|m| m.tris()), mb(&c.tex));
    }
    let g = generate_ground(&GroundParams::default());
    println!("ground | {} m tile | {:.1} | {:?} | {:.0}", g.params.size, g.ms / 1e3, [g.mesh.tris(), g.mesh_far.tris()], mb(&g.tex));
}
