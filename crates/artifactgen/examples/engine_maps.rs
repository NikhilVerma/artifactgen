//! Bakes the pieces for `bevy_artifactgen --example engine` and writes them as raw meshes and maps, so two versions of this
//! crate can stand in the same scene: cargo run --release -p artifactgen --example engine_maps -- FOLDER
use artifactgen::{glam::*, rock::*, skin::*, *};
use std::io::Write;

fn save(dir: &str, name: &str, m: &MeshData, t: &PbrTextures) {
    let mut f = std::io::BufWriter::new(std::fs::File::create(format!("{dir}/{name}.bin")).unwrap());
    let mut words = |w: &[u32]| w.iter().for_each(|w| f.write_all(&w.to_le_bytes()).unwrap());
    words(&[m.pos.len() as u32, m.idx.len() as u32, t.albedo.size, t.albedo.height]);
    let mut floats = |v: Vec<f32>| words(&v.into_iter().map(f32::to_bits).collect::<Vec<_>>());
    floats(m.pos.iter().flat_map(|v| v.to_array()).collect());
    floats(m.nrm.iter().flat_map(|v| v.to_array()).collect());
    floats(m.uv.iter().flat_map(|v| v.to_array()).collect());
    floats(m.tan.iter().flat_map(|v| v.to_array()).collect());
    words(&m.idx);
    for t in [&t.albedo, &t.normal, &t.orm] {
        f.write_all(&t.mips[0]).unwrap();
    }
    println!("{name}: {} triangles, {} x {}", m.idx.len() / 3, t.albedo.size, t.albedo.height);
}
fn main() {
    let dir = std::env::args().nth(1).expect("a folder");
    std::fs::create_dir_all(&dir).unwrap();
    for (name, preset) in [("mossy", "Mossy quartzite"), ("plain", "Cracked granite")] {
        let p = presets().into_iter().find(|p| p.0 == preset).unwrap().1;
        let r = generate(&RockParams { lods: 1, texture_size: 2048, ..p }).unwrap();
        save(&dir, name, &r.lods[0].mesh, &r.lods[0].tex);
    }
    let w = generate_wall(&WallParams { size: Vec3::new(2.2, 1.5, 0.45), growth: Growth { moss: 0.35, ..Default::default() }, lods: 1, ..Default::default() });
    save(&dir, "wall", &w.lods[0].mesh, &w.lods[0].tex);
    let c = generate_sheet(&SheetParams { material: Material::Cliff(Cliff::of(RockKind::Limestone)), metres: Vec2::new(10.0, 5.0), texture_size: 4096, growth: Growth::NONE, ..Default::default() });
    save(&dir, "cliff", &c.relief(480, 240), &c.tex);
}
