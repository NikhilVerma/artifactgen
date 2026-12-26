//! Dresses plain test shapes and writes them as GLB: cargo run --release --example dress -- FOLDER [FILTER]
use artifactgen::glam::{Quat, Vec2, Vec3};
use artifactgen::export::*;
use artifactgen::skin::*;
use artifactgen::rock::RockKind;
use artifactgen::MeshData;
/// A box from its middle, size and turn, added to `m`.
fn block(m: &mut MeshData, c: Vec3, s: Vec3, q: Quat) {
    for ax in 0..3 {
        for sg in [-1.0f32, 1.0] {
            let n = Vec3::from_array(std::array::from_fn(|i| if i == ax { sg } else { 0.0 }));
            let u = Vec3::from_array(std::array::from_fn(|i| if i == (ax + 1) % 3 { 1.0 } else { 0.0 }));
            let v = n.cross(u);
            let b = m.pos.len() as u32;
            for (a, d) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                m.pos.push(c + q * ((n + u * a + v * d) * s * 0.5));
            }
            m.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
}
fn trunk() -> MeshData {
    // A bent trunk with one level limb, each a tube of its own.
    let mut m = MeshData::default();
    let mut tube = |path: &dyn Fn(f32) -> Vec3, r: &dyn Fn(f32) -> f32| {
        let (rows, sides) = (24u32, 16u32);
        let b = m.pos.len() as u32;
        for i in 0..=rows {
            let t = i as f32 / rows as f32;
            let d = (path(t + 0.01) - path(t - 0.01)).normalize();
            let x = d.cross(Vec3::Z).normalize_or(Vec3::X);
            let y = d.cross(x);
            for k in 0..sides {
                let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                m.pos.push(path(t) + (x * a.cos() + y * a.sin()) * r(t));
            }
        }
        for i in 0..rows {
            for k in 0..sides {
                let (a, c) = (b + i * sides + k, b + i * sides + (k + 1) % sides);
                m.idx.extend([a, a + sides, c, c, a + sides, c + sides]);
            }
        }
    };
    tube(&|t| Vec3::new(0.5 * (t * 2.2).sin(), t * 4.0, 0.0), &|t| 0.42 * (1.0 - 0.45 * t) + 0.5 * (-t * 14.0).exp());
    tube(&|t| Vec3::new(0.35 + t * 2.6, 2.2 + 0.7 * (t * 2.0).sin(), 0.0), &|t| 0.20 * (1.0 - 0.6 * t));
    m
}
fn main() {
    let dir = std::env::args().nth(1).unwrap_or("out/dress".into());
    let only = std::env::args().nth(2).unwrap_or_default();
    std::fs::create_dir_all(&dir).unwrap();
    let id = Quat::IDENTITY;
    let mut plain = MeshData::default();
    block(&mut plain, Vec3::Y, Vec3::new(2.4, 2.0, 1.4), id);
    // An L-shaped house corner with a window ledge and a cornice, in parts that cross each other.
    let mut house = MeshData::default();
    block(&mut house, Vec3::new(0.0, 1.5, 0.0), Vec3::new(4.0, 3.0, 0.5), id);
    block(&mut house, Vec3::new(1.75, 1.5, 1.4), Vec3::new(0.5, 3.0, 2.4), id);
    block(&mut house, Vec3::new(-0.6, 1.35, 0.30), Vec3::new(1.1, 0.12, 0.35), id);
    block(&mut house, Vec3::new(0.0, 3.06, 0.0), Vec3::new(4.2, 0.16, 0.74), id);
    let mut lean = MeshData::default();
    block(&mut lean, Vec3::new(0.0, 1.6, 0.0), Vec3::new(0.8, 3.4, 0.8), Quat::from_rotation_z(0.16) * Quat::from_rotation_y(0.5));
    let cut = |k| Material::Masonry(Masonry::of(Style::Cut, k));
    let shapes = [("box", &plain), ("house", &house), ("pillar", &lean)];
    let stuffs = [("cut", cut(RockKind::Sandstone)), ("rubble", Material::Masonry(Masonry::of(Style::Rubble, RockKind::Granite))), ("plaster", Material::Plaster(Plaster::default())), ("metal", Material::Metal(Metal::default())), ("cliff", Material::Cliff(Cliff { block: 0.9, relief: 0.4, ..Cliff::of(RockKind::Limestone) }))];
    let mut all: Vec<(String, MeshData, WeatherParams)> = vec![];
    for (a, m) in shapes {
        for (b, k) in &stuffs {
            all.push((format!("{a}_{b}"), m.clone(), WeatherParams { material: k.clone(), growth: Growth { moss: if *b == "cut" || *b == "rubble" { 0.45 } else { 0.0 }, ..Default::default() }, ..Default::default() }));
        }
    }
    for t in TreeKind::ALL {
        all.push((format!("trunk_{t:?}"), trunk(), WeatherParams { material: Material::Bark(Bark { tree: t, ..Default::default() }), growth: Growth { moss: if t == TreeKind::Oak { 0.5 } else { 0.0 }, soil: 0.0, wear: 0.0, ..Default::default() }, ..Default::default() }));
    }
    if "snow".contains(&only) || only.is_empty() {
        let w = weather(&house, &WeatherParams { material: cut(RockKind::Limestone), ..Default::default() }).unwrap();
        let (sn, ice) = (snow_sheet(1, 1024), ice_sheet(1, 512));
        let snow = Snow { depth: 0.16, wind: Vec2::new(0.3, -0.5), cell: 0.04, ..Default::default() };
        let t = std::time::Instant::now();
        let (cap, drift) = (snow.settle(&house), snow.drift(&house, 0.0, 1.1));
        let ic = icicles(&[Vec3::new(-2.1, 2.98, 0.36), Vec3::new(1.5, 2.98, 0.36)], 0.45, 0.8, 3);
        println!("snow: {:.2} s, caps {} drift {} icicles {} triangles", t.elapsed().as_secs_f32(), cap.tris(), drift.tris(), ic.tris());
        let mats = [("wall", &w.tex), ("snow", &sn.tex), ("ice", &ice.tex)].map(|(n, tex)| GlbMaterial { name: n.into(), tex, double_sided: false });
        let nodes = [(&w.mesh, 0), (&cap, 1), (&drift, 1), (&ic, 2)].map(|(mesh, material)| GlbNode { name: format!("snow{material}"), mesh, material, at: Vec3::ZERO });
        std::fs::write(format!("{dir}/snow.glb"), glb_bytes(&mats, &nodes).unwrap()).unwrap();
    }
    for (n, m, p) in all.iter().filter(|a| a.0.contains(&only)) {
        let w = weather(m, p).unwrap();
        println!("{n}: {:.1} s, {:.1} mm a texel", w.ms / 1e3, w.texel_mm);
        let mat = GlbMaterial { name: "skin".into(), tex: &w.tex, double_sided: false };
        let nodes = [GlbNode { name: n.clone(), mesh: &w.mesh, material: 0, at: Vec3::ZERO }];
        std::fs::write(format!("{dir}/{n}.glb"), glb_bytes(&[mat], &nodes).unwrap()).unwrap();
    }
}
