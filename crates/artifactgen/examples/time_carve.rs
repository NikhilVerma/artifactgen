//! How long it takes to carve a rock, and to answer a hammer blow.
use artifactgen::{glam::Vec3, rock::*};
use std::time::Instant;
fn main() {
    for name in ["Limestone", "Basalt, bubbly", "Slate"] {
        let base = presets().into_iter().find(|p| p.0 == name).unwrap().1;
        let p = RockParams { texture_size: 2048, ..base }.carved(Carve { outline: Outline::Rabbit, ..Default::default() }, 1.0);
        let t = Instant::now();
        let r = generate(&p).unwrap();
        println!("{name}: carve {:.1} s, {} tris", t.elapsed().as_secs_f32(), r.lods[0].mesh.tris());
        let mut p = p;
        for i in 0..2 {
            let t = Instant::now();
            let s = p.strike(Vec3::new(-0.2 + 0.3 * i as f32, 0.6, 0.2), Vec3::NEG_Z, 0.25, i).unwrap();
            let a = t.elapsed().as_secs_f32();
            let t = Instant::now();
            s.fall(Vec3::Z, Default::default(), Vec3::ZERO, |_, _| 0.0, 1);
            let b = t.elapsed().as_secs_f32();
            let t = Instant::now();
            let quick = |p: &RockParams| generate(&RockParams { texture_size: 1024, mesh_resolution: 130, lods: 1, ..p.clone() }).unwrap();
            quick(&s.rock);
            let c = t.elapsed().as_secs_f32();
            let t = Instant::now();
            s.pieces.iter().for_each(|q| drop(quick(&q.params)));
            println!("  blow {a:.2} s, fall {b:.2} s, rough rock {c:.2} s, {} rough pieces {:.2} s", s.pieces.len(), t.elapsed().as_secs_f32());
            p = s.rock;
        }
    }
}
