//! Cuts and breaks rocks to outlines, then checks each one: sealed, the right size, and how much of it lies in the outline.
use artifactgen::rock::*;
fn main() {
    let only = std::env::args().nth(1).unwrap_or_default();
    for (kind, name) in [(RockKind::Basalt, "Basalt, bubbly"), (RockKind::Limestone, "Limestone"), (RockKind::Slate, "Slate")] {
        let base = presets().into_iter().find(|p| p.0 == name).unwrap().1;
        for (what, outline) in Outline::READY {
            for how in [How::Cut, How::Broken] {
                let label = format!("{kind:?} {what} {how:?}");
                if !label.contains(&only) {
                    continue;
                }
                let p = RockParams { texture_size: 512, mesh_resolution: 100, lods: 5, ..base.clone() }.carved(Carve { outline: outline.clone(), how, ..Default::default() }, 1.0);
                let t = std::time::Instant::now();
                let r = generate(&p).unwrap();
                let (lo, hi) = r.lods[0].mesh.bounds();
                let holes: Vec<_> = r.lods.iter().map(|l| l.mesh.open_edges()).collect();
                let hit = p.strike((lo + hi) * 0.5 + glam::Vec3::new(0.2, 0.3, 0.3), glam::Vec3::NEG_Z, 0.25, 3).unwrap();
                println!("{label:28} {:4.1} s  size {:.3}  want {:.3}  open {holes:?}  tris {:?} blow {:?}", t.elapsed().as_secs_f32(), hi - lo, p.extent(), r.lods.iter().map(|l| l.mesh.tris()).collect::<Vec<_>>(), hit.pieces.iter().map(|p| (p.share * 1e4).round() / 1e2).collect::<Vec<_>>());
            }
        }
    }
}
use artifactgen::glam;
