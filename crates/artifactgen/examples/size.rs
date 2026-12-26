//! Asks for rocks of many sizes and shapes, then reports what came out: sides, holes and triangles.
//! `size` checks all at half detail; `size fit` only the ones whose name holds "fit". FULL=1 uses full detail, about 3 minutes.
use artifactgen::{glam::Vec3, rock::*};
use rayon::prelude::*;
fn main() {
    let full = std::env::var("FULL").is_ok();
    let only = std::env::args().nth(1).unwrap_or_default();
    let mut ask: Vec<(String, Result<RockParams, RockError>)> = presets().into_iter().map(|(n, p)| (n.into(), Ok(p))).collect();
    let tor = presets()[0].1.clone();
    for s in [0.05, 0.4, 2.0, 8.0] { ask.push((format!("tor {s} m"), Ok(RockParams { size: s, ..tor.clone() }))); }
    ask.push(("tor rolled".into(), Ok(RockParams { upright: false, ..tor.clone() })));
    for k in RockKind::ALL {
        for (n, b) in [("pebble", [0.05, 0.022, 0.035]), ("cobble", [0.18, 0.11, 0.14]), ("small", [0.7, 0.5, 0.6]), ("boulder", [2.4, 1.5, 1.9]), ("outcrop", [7.0, 8.2, 6.7]), ("pillar", [0.8, 3.0, 0.7]), ("slab", [2.4, 0.25, 1.6])] {
            ask.push((format!("fit {k:?} {n}"), RockParams::fit(k, Vec3::from_array(b), 7)));
        }
        ask.push((format!("cliff {k:?}"), RockParams::cliff(k, Vec3::new(8.0, 5.0, 1.6), 7)));
    }
    ask.push(("bad thin".into(), RockParams::fit(RockKind::Granite, Vec3::new(1.0, 0.02, 1.0), 1)));
    ask.push(("bad zero".into(), RockParams::fit(RockKind::Granite, Vec3::new(1.0, 0.0, 1.0), 1)));
    ask.push(("bad huge".into(), RockParams::fit(RockKind::Granite, Vec3::splat(500.0), 1)));
    ask.retain(|a| a.0.contains(&only));
    let mut lines: Vec<(usize, String)> = ask.par_iter().enumerate().map(|(i, (name, p))| {
        let t = std::time::Instant::now();
        let r = p.clone().and_then(|p| generate(&RockParams { texture_size: 128, mesh_resolution: if full { p.mesh_resolution } else { p.mesh_resolution / 2 }, ..p }));
        (i, match r {
            Err(e) => format!("{name:26} refused: {e}"),
            Ok(r) => {
                let want = r.params.extent();
                let off = r.lods.iter().map(|l| { let (a, b) = l.mesh.bounds(); (((b - a) / want) - 1.0).abs().max_element() }).fold(0.0, f32::max);
                format!("{name:26} {:.3?} worst side off {:.2}% holes {:?} tris {:?} pull {:.2?} {:.1}s", want.to_array(), off * 100.0, r.lods.iter().map(|l| l.mesh.open_edges()).collect::<Vec<_>>(), r.lods.iter().map(|l| l.mesh.tris()).collect::<Vec<_>>(), r.stretch.to_array(), t.elapsed().as_secs_f32())
            }
        })
    }).collect();
    lines.sort();
    lines.iter().for_each(|l| println!("{}", l.1));
}
