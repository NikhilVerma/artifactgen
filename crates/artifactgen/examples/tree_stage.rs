use artifactgen::{
    export::png,
    glam::{Mat3, Vec2, Vec3},
    util::*,
    *,
};
struct View {
    rot: Mat3,
    origin: Vec2,
    size: usize,
    scale: f32,
}
struct Hit {
    z: f32,
    c: Vec3,
    n: Vec3,
}
impl View {
    fn fragments(
        m: &MeshData,
        pts: &[Vec3],
        w: usize,
        mut visit: impl FnMut([usize; 3], [f32; 3], f32, usize),
    ) {
        for tri in m.idx.chunks_exact(3) {
            let [i, j, k] = [0, 1, 2].map(|n| tri[n] as usize);
            let [a, b, c] = [i, j, k].map(|n| pts[n].truncate());
            let det = (b - a).perp_dot(c - a);
            if det.abs() < 1e-7 {
                continue;
            }
            let lo = a.min(b).min(c).as_uvec2();
            let hi = a.max(b).max(c).min(Vec2::splat((w - 1) as f32)).as_uvec2();
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let p = Vec2::new(x as f32, y as f32) + 0.5;
                    let u = (b - p).perp_dot(c - p) / det;
                    let v = (c - p).perp_dot(a - p) / det;
                    let q = 1. - u - v;
                    if u.min(v).min(q) < 0. {
                        continue;
                    }
                    let z = pts[i].z * u + pts[j].z * v + pts[k].z * q;
                    visit([i, j, k], [u, v, q], z, y as usize * w + x as usize);
                }
            }
        }
    }

    // Comparison stage only. Project onto soil, fading with clearance.
    fn contact(&self, m: &MeshData) -> Vec<f32> {
        let w = self.size;
        let pts: Vec<_> = m
            .pos
            .iter()
            .map(|p| {
                let v = self.rot * Vec3::new(p.x, 0., p.z);
                ((v.truncate() - self.origin) * Vec2::new(1., -1.) * self.scale + w as f32 * 0.5)
                    .extend(p.y)
            })
            .collect();
        let mut mask = vec![0f32; w * w];
        Self::fragments(m, &pts, w, |_, _, h, i| {
            if h >= 0. {
                mask[i] = mask[i].max((-h / 0.32).exp());
            }
        });
        let blur = |mut a: Vec<f32>, radius: f32| {
            let mut tmp = vec![0.; w * w];
            // Two separable box passes. Transpose on write.
            for scale in [1., 0.57, 1., 0.57] {
                let r = (radius * self.scale * scale).round().max(1.) as usize;
                for (y, row) in a.chunks_exact(w).enumerate() {
                    let mut sum = row[..r].iter().sum::<f32>();
                    for x in 0..w {
                        if x + r < w {
                            sum += row[x + r];
                        }
                        if x > r {
                            sum -= row[x - r - 1];
                        }
                        tmp[x * w + y] = sum / (2 * r + 1) as f32;
                    }
                }
                std::mem::swap(&mut a, &mut tmp);
            }
            a
        };
        blur(mask.clone(), 0.05)
            .into_iter()
            .zip(blur(mask, 0.18))
            .map(|(a, b)| 0.55 * a + 0.38 * b)
            .collect()
    }
    fn draw(&self, parts: &[(&MeshData, &PbrTextures)], path: &str) {
        let s = self.size;
        let ss = 3;
        let w = s * ss;
        let mut hit: Vec<_> = (0..w * w)
            .map(|_| Hit {
                z: f32::MIN,
                c: Vec3::ZERO,
                n: Vec3::ZERO,
            })
            .collect();
        for &(m, t) in parts {
            let pts: Vec<_> = m
                .pos
                .iter()
                .map(|p| {
                    let v = self.rot * *p;
                    ((v.truncate() - self.origin) * Vec2::new(1., -1.) * (self.scale * ss as f32)
                        + w as f32 * 0.5)
                        .extend(v.z)
                })
                .collect();
            Self::fragments(m, &pts, w, |[i, j, k], [u, v, q], z, index| {
                let h = &mut hit[index];
                if z <= h.z || m.pos[i].y * u + m.pos[j].y * v + m.pos[k].y * q < 0. {
                    return;
                }
                let uv = m.uv[i] * u + m.uv[j] * v + m.uv[k] * q;
                let at = (uv.rem_euclid(Vec2::ONE) * t.albedo.size as f32).as_uvec2();
                let o = 4 * (at.y * t.albedo.size + at.x) as usize;
                if t.albedo.mips[0][o + 3] < 128 {
                    return;
                }
                h.z = z;
                h.c = Vec3::from_array(
                    [0, 1, 2].map(|k| hex((t.albedo.mips[0][o + k] as u32) << 16).x),
                );
                let n = (m.nrm[i] * u + m.nrm[j] * v + m.nrm[k] * q).normalize_or(Vec3::Y);
                let a = m.tan[i] * u + m.tan[j] * v + m.tan[k] * q;
                let b = a.truncate().normalize_or(Vec3::X);
                let nt = Vec3::from_array(
                    [0, 1, 2].map(|k| t.normal.mips[0][o + k] as f32 / 127.5 - 1.),
                );
                h.n = (Mat3::from_cols(b, n.cross(b) * a.w, n) * nt).normalize_or(n);
            });
        }
        let shadow = self.contact(parts[0].0);
        let sun = Vec3::new(-1., 0.85, 0.46).normalize();
        for (k, light) in ["sun", "cloud"].iter().enumerate() {
            let mut bytes = Vec::new();
            for i in 0..s * s {
                let ground = if (i / s) as f32
                    > s as f32 * 0.5 + self.origin.y * self.scale - 0.04 * s as f32
                {
                    hex(0x776a51) * (1. - shadow[i])
                } else if k == 0 {
                    hex(0xaccbe0)
                } else {
                    hex(0xd4dade)
                };
                let mut c = Vec3::ZERO;
                for y in 0..ss {
                    let o = (i / s * ss + y) * w + i % s * ss;
                    for h in &hit[o..o + ss] {
                        c += if h.z == f32::MIN {
                            ground
                        } else if k == 0 {
                            h.c * (0.32 + 1.8 * sun.dot(h.n).max(0.))
                        } else {
                            h.c * (0.85 + 0.35 * h.n.y)
                        };
                    }
                }
                bytes.extend((c / (ss * ss) as f32).to_array().map(to_srgb8));
                bytes.push(255);
            }
            std::fs::write(
                path.replace("{}", light),
                png(&mesh::Tex::new(
                    s as u32,
                    s as u32,
                    mesh::TexKind::Color,
                    bytes,
                )),
            )
            .unwrap();
        }
    }
}
use artifactgen::{skin::TreeKind, tree::*};
fn main() {
    let dir = std::env::args().nth(1).unwrap();
    let all = [
        ("oak", TreeParams::fit(TreeKind::Oak, 12.0, 1)),
        ("oak2", TreeParams::fit(TreeKind::Oak, 12.0, 2)),
        ("oak3", TreeParams::fit(TreeKind::Oak, 12.0, 3)),
        ("pine1", TreeParams::fit(TreeKind::Pine, 16.0, 1)),
        ("pine3", TreeParams::fit(TreeKind::Pine, 16.0, 3)),
        ("pine", TreeParams::fit(TreeKind::Pine, 16.0, 2)),
        ("beech", TreeParams::fit(TreeKind::Beech, 14.0, 3)),
        ("birch", TreeParams::fit(TreeKind::Birch, 12.0, 4)),
        ("dead", TreeParams::fit(TreeKind::Oak, 9.0, 5).dead()),
        ("deadpine", TreeParams::fit(TreeKind::Pine, 12.0, 6).dead()),
    ];
    for (name, p) in all {
        if !std::env::args()
            .skip(2)
            .any(|a| a == name || (matches!(a.as_str(), "oak" | "pine") && name.starts_with(&a)))
        {
            continue;
        }
        let t = generate_tree(&p);
        println!(
            "{name} {:?} far {}",
            t.lods
                .iter()
                .map(|l| (l.wood.tris(), l.leaves.tris()))
                .collect::<Vec<_>>(),
            t.far.mesh.tris()
        );
        let h = p.height;
        let rot = Mat3::from_rotation_x(0.09) * Mat3::from_rotation_y(0.25);
        for (view, dist, origin, level) in [
            ("near", 12., Vec2::Y * h * 0.50, 0),
            ("edge", 3., Vec2::new(h * p.spread * 0.33, h * 0.62), 0),
            ("far", 60., Vec2::Y * h * 0.50, 2),
        ] {
            if matches!(name, "oak2" | "oak3" | "pine1" | "pine3") && view != "near" {
                continue;
            }
            let l = &t.lods[level];
            let stage = View {
                rot,
                origin,
                size: 900,
                scale: (779.4f32 / dist).min(if view == "near" { 755. / h } else { 500. }),
            };
            let path = if std::env::var_os("NEW").is_some() {
                let pass = if name.starts_with("oak") { "p4" } else { "p3" };
                format!("{dir}/{pass}_{name}_{view}_{{}}_new.png")
            } else {
                format!("{dir}/s1_{name}_{view}_{{}}.png")
            };
            stage.draw(
                &[
                    (&l.wood, &t.bark.tex),
                    (&l.leaves, t.leaves.as_ref().unwrap_or(&t.bark.tex)),
                ],
                &path,
            );
        }
    }
}
