//! Compare the rock's moss with the actual LOD0 cover, without a lighting model.
use super::*;
use crate::cover::{CoverParams, Species, generate_cover};
use crate::skin::Bvh;

const PIXEL: f32 = 0.0015389078;
const N: usize = 24;
const SUB: usize = 4;
const RAYS: usize = 64;
fn y(rgb: Vec3) -> f32 {
    rgb.dot(Vec3::new(0.2126, 0.7152, 0.0722))
}
fn color(t: &Tex, uv: Vec2) -> Vec3 {
    let ij = (uv * t.size as f32).as_uvec2();
    let i = ((ij.y * t.size + ij.x) * 4) as usize;
    Vec3::from_array([0, 1, 2].map(|k| hex((t.mips[0][i + k] as u32) << 16).x))
}
fn stats(x: &[f32]) -> (f32, f32) {
    let m = x.iter().sum::<f32>() / x.len() as f32;
    let sd = (x.iter().map(|v| (v - m).powi(2)).sum::<f32>() / x.len() as f32).sqrt();
    (m, sd)
}

#[derive(Default, Clone, Copy)]
struct Sample {
    sky: f32,
    c: Vec3,
    n: Vec3,
    h: f32,
    count: usize,
}
fn report(name: &str, patches: &[Vec<Sample>]) {
    let mut summary = Vec::new();
    for patch in patches {
        let ok: Vec<_> = patch.iter().filter(|v| v.count > 0).collect();
        let (sky, sd) = stats(&ok.iter().map(|v| v.sky).collect::<Vec<_>>());
        let low = ok.iter().filter(|v| v.sky < 0.5).count() as f32 / ok.len() as f32;
        let (mean, s) = stats(&ok.iter().map(|v| y(v.c)).collect::<Vec<_>>());
        let h = stats(&ok.iter().map(|v| v.h * 1000.).collect::<Vec<_>>()).1;
        summary.push([sky, sd, low, mean, s / mean, h, ok.len() as f32]);
    }
    let result: [f32; 7] =
        std::array::from_fn(|k| summary.iter().map(|s| s[k]).sum::<f32>() / summary.len() as f32);
    println!(
        "{name} mean sky, sky SD, below half, mean Y, CV Y, height SD mm, valid texels: {result:?}"
    );
}

// An upward cosine hemisphere about the patch, matching the horizon integral in the bake.
// Each ray starts just off the hit along the outgoing direction to skip the source triangle.
fn mesh_patch(m: &MeshData, t: &Tex) -> Vec<Sample> {
    let bvh = Bvh::new(&m.pos, &m.idx);
    (0..N * N)
        .into_par_iter()
        .map(|i| {
            let mut out = Sample::default();
            for j in 0..SUB * SUB {
                let xy = Vec2::new((i % N) as f32, (i / N) as f32)
                    + (Vec2::new((j % SUB) as f32, (j / SUB) as f32) + 0.5) / SUB as f32;
                let a = (xy - N as f32 * 0.5) * PIXEL;
                let origin = Vec3::new(a.x, 0.1, a.y);
                let Some((d, tri)) = bvh.hit(origin, Vec3::NEG_Y, 0.1) else {
                    continue;
                };
                let p = origin - Vec3::Y * d;
                let ids = [0, 1, 2].map(|k| m.idx[tri as usize * 3 + k] as usize);
                let [a, b, c] = ids.map(|k| m.pos[k]);
                let xz = |q: Vec3| Vec2::new(q.x, q.z);
                let area = xz(b - a).perp_dot(xz(c - a));
                let u = xz(b - p).perp_dot(xz(c - p)) / area;
                let v = xz(c - p).perp_dot(xz(a - p)) / area;
                let [a, b, c] = ids;
                out.c += color(t, m.uv[a] * u + m.uv[b] * v + m.uv[c] * (1. - u - v));
                let n = m.nrm[a] * u + m.nrm[b] * v + m.nrm[c] * (1. - u - v);
                out.n += n.normalize_or(Vec3::Y) * n.y.signum();
                out.h += p.y;
                let offset = unit(hash_u32((i * SUB * SUB + j) as u32)) * std::f32::consts::TAU;
                for k in 0..RAYS {
                    let r2 = (k as f32 + 0.5) / RAYS as f32;
                    let dir = Vec2::from_angle(offset + k as f32 * 2.3999631) * r2.sqrt();
                    let ray = Vec3::new(dir.x, (1. - r2).sqrt(), dir.y);
                    if bvh.hit(p + ray * 0.000002, ray, 0.15).is_none() {
                        out.sky += 1.
                    }
                }
                out.count += 1;
            }
            if out.count > 0 {
                let w = 1. / out.count as f32;
                out.sky *= w / RAYS as f32;
                out.c *= w;
                out.n *= w;
                out.h *= w;
            }
            out
        })
        .collect()
}

// With flowers off both species use four-vertex scales. One stem per variant
// keeps the true shoot grouping even for feather moss's variable branch count.
fn shoots(species: Species) {
    let a = generate_cover(&CoverParams {
        species,
        seed: 14,
        flowers: 0.,
        density: 0.,
        variants: 64,
        ..Default::default()
    });
    let mut means = vec![];
    let mut bases = vec![];
    let mut tips = vec![];
    let mut bottom = vec![];
    let mut crown = vec![];
    for levels in &a.variants {
        let m = &levels[0];
        assert_eq!(m.pos.len() % 4, 0);
        let mut leaves = vec![];
        for q in m.uv.chunks_exact(4) {
            let sample = |v| y(color(&a.tex.albedo, q[0].lerp(q[3], v)));
            bases.push(sample(0.2));
            tips.push(sample(0.8));
            leaves.push((sample(0.2) + sample(0.8)) * 0.5);
        }
        let n = leaves.len() / 4;
        bottom.push(stats(&leaves[..n]).0);
        crown.push(stats(&leaves[leaves.len() - n..]).0);
        means.push(stats(&leaves).0);
    }
    println!(
        "{species:?} leaf base/tip {:?} {:?}, shoot lower/upper {:?} {:?}, shoot mean/sd {:?}",
        stats(&bases),
        stats(&tips),
        stats(&bottom),
        stats(&crown),
        stats(&means)
    );
}

#[test]
#[ignore = "CPU reference, run explicitly with --ignored --nocapture"]
fn moss_reference() {
    for species in [Species::StarMoss, Species::FeatherMoss] {
        shoots(species);
        let a = generate_cover(&CoverParams {
            species,
            seed: 14,
            flowers: 0.,
            ..Default::default()
        });
        let patches: Vec<_> = a
            .variants
            .iter()
            .map(|m| mesh_patch(&m[0], &a.tex.albedo))
            .collect();
        strip(&format!("{species:?}"), &patches);
        report(&format!("{species:?}"), &patches);
    }
}

#[test]
#[ignore = "calibration of the bare moss layer"]
fn rock_reference() {
    let f = RockField::build(&RockParams {
        sim_resolution: 64,
        ..crate::rock::presets()
            .into_iter()
            .find(|p| p.0 == "Mossy quartzite")
            .unwrap()
            .1
    });
    let bed = crate::skin::Space::solid(f.p.seed, PIXEL);
    let step = PIXEL / f.scale;
    let patches: Vec<_> = (0..64)
        .into_par_iter()
        .map(|k| {
            let origin = Vec3::new((k % 8) as f32 * 0.19, 0.0, (k / 8) as f32 * 0.19);
            (0..N * N)
                .map(|i| {
                    let p = origin + Vec3::new((i % N) as f32, 0., (i / N) as f32) * step;
                    let m = Patch::new(&bed, p * f.scale, Vec3::Y, 1., 0., PIXEL, REACH);
                    let top = m.top(Vec2::ZERO);
                    let (sky, c) = (m.sky(&bed, &top, PIXEL), m.pigment(&bed, &top, PIXEL));
                    let h = top.height + m.shoots(&bed, Vec2::ZERO, PIXEL) + dome(&bed, p * f.scale);
                    Sample {
                        sky,
                        c,
                        h,
                        count: 1,
                        ..Default::default()
                    }
                })
                .collect()
        })
        .collect();
    report("rock", &patches);
}
// Optional CPU comparison strip. Keep the measured colour unscaled and the
// patch normal facing the camera. Blank pixels have no visible moss.
fn strip(name: &str, patches: &[Vec<Sample>]) {
    let Some(dir) = std::env::var_os("MOSS_REFERENCE_DIR") else {
        return;
    };
    let w = 3 * N;
    let mut b = format!("P6 {w} {} 255\n", 10 * N).into_bytes();
    for row in 0..5 {
        for j in 0..2 * N {
            for i in 0..w {
                let s = patches[j / N * 3 + i / N][j % N * N + i % N];
                let n = Vec3::new(s.n.x, -s.n.z, s.n.y);
                let sky = 0.85 + 0.35 * n.y;
                let sun = |x| 0.25 + 2.1 * n.dot(Vec3::new(x, 0.18, 0.32).normalize()).max(0.);
                let gain = [1., sun(-1.), sun(1.), sky, sky * s.sky][row];
                b.extend(if s.count == 0 {
                    [60; 3]
                } else {
                    (s.c * gain).to_array().map(to_srgb8)
                });
            }
        }
    }
    std::fs::write(std::path::PathBuf::from(dir).join(format!("{name}.ppm")), b).unwrap();
}
