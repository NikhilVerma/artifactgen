use artifactgen::{export::*, rock::*};
fn main() {
    for (name, p) in presets() {
        let r = generate(&p).unwrap();
        let l: Vec<_> = r.lods.iter().map(|l| (l.mesh.tris(), (l.texel_mm * 10.0).round() / 10.0)).collect();
        println!("{name:22} cracks {:3} sim {:5.0} ms bake {:5.0} ms lods {l:?}", r.cracks, r.sim_ms, r.bake_ms);
        if std::env::args().nth(1).is_some_and(|a| name.contains(&a)) {
            std::fs::create_dir_all("out").unwrap();
            let l = &r.lods[0];
            std::fs::write("out/albedo.png", png(&l.tex.albedo)).unwrap();
            std::fs::write("out/normal.png", png(&l.tex.normal)).unwrap();
            write_glb("out/rock.glb".as_ref(), &[GlbPart { mesh: &l.mesh, tex: &l.tex, double_sided: false }]).unwrap();
        }
    }
}
