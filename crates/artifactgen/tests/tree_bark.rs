//! Regression checks for the live oak and pine material.
use artifactgen::{glam::Vec2, mesh::Tex, skin::TreeKind, tree::*};
fn params(kind: TreeKind, height: f32) -> TreeParams {
    TreeParams {
        texture_size: 128,
        leaves: 0.,
        ..TreeParams::fit(kind, height, 2)
    }
}

#[test]
fn thick_limb_sides_have_area() {
    let tree = generate_tree(&TreeParams {
        girth: 0.1,
        ..params(TreeKind::Oak, 25.)
    });
    let m = &tree.lods[0].wood;
    // Leader has extra rings at its UV joins. Limbs are appended afterwards.
    let mut end = 0;
    let mut seen = false;
    let mut sides = 0;
    let mut seams = 0;
    for (face, tri) in m.idx.chunks_exact(3).enumerate() {
        if !seen || tri.iter().any(|&i| i <= end) {
            end = end.max(*tri.iter().max().unwrap());
            seen |= tri.contains(&0);
            continue;
        }
        let [a, b, c] = [0, 1, 2].map(|k| m.uv[tri[k] as usize]);
        // Check the sides between successive rings. A strip now covers
        // only the limb's share of the girth. Find the column where the
        // ring closes by position, independently of the chosen window.
        if a.y == b.y && b.y != c.y && tri[1] == tri[0] + 1 {
            let first = tri[0] as usize;
            // Walk the actual quads. A nearby vertex can also be the
            // other V coordinate of a wrap, on a different atlas strip.
            let mut prev = first;
            for quad in m.idx[face * 3..].chunks_exact(6).take(32) {
                let start = quad[0] as usize;
                let last = quad[1] as usize;
                // The next ring begins with the next number. In the crease of a hard bend its corners can lie on those of this one.
                if quad[0] != quad[3] || quad[2] != quad[4] || (prev != first && start == prev + 1)
                    || m.pos[start].distance(m.pos[prev]) > 1e-5
                {
                    break;
                }
                if m.pos[first].distance(m.pos[last]) < 1e-5 {
                    assert!(a.distance(m.uv[last]) < 1e-6, "{first} and {last}: {a:?} {:?}", m.uv[last]);
                    let bark = &tree.bark.tex;
                    for t in [&bark.albedo, &bark.normal, &bark.orm] {
                        assert_eq!(sample(t, 0, a), sample(t, 0, m.uv[last]));
                    }
                    seams += 1;
                    break;
                }
                prev = last;
            }
            assert!((b - a).perp_dot(c - a).abs() > 0., "{a:?} {b:?} {c:?}");
            sides += 1;
        }
    }
    assert!(sides > 100 && seams > 10);
}
#[test]
fn buried_wood_reverses_the_frame_and_keeps_moving() {
    for kind in [TreeKind::Oak, TreeKind::Pine] {
        let t = generate_tree(&params(kind, 38.));
        for l in &t.lods {
            let m = &l.wood;
            let row = (1. / m.uv[1].x).round() as usize + 1;
            let ground = (0..m.pos.len())
                .step_by(row)
                .find(|&i| m.pos[i].y >= 0.)
                .unwrap();
            assert!(ground > 0);
            for a in (0..ground).step_by(row) {
                assert!(m.uv[a].y < m.uv[a + row].y);
            }
            for i in 0..m.pos.len() {
                if m.pos[i].y < 0. {
                    assert!(m.nrm[i].cross(m.tan[i].truncate()).y * m.tan[i].w > 0.);
                }
            }
        }
    }
}
fn sample(t: &Tex, level: usize, uv: Vec2) -> [f32; 4] {
    let w = (t.size >> level).max(1) as i32;
    let h = (t.height >> level).max(1) as i32;
    let q = uv * Vec2::new(w as f32, h as f32) - Vec2::splat(0.5);
    let p = q.floor().as_ivec2();
    let a = q - q.floor();
    std::array::from_fn(|c| {
        let read = |i: i32, j: i32| {
            t.mips[level]
                [4 * ((p.x + i).rem_euclid(w) + (p.y + j).clamp(0, h - 1) * w) as usize + c]
                as f32
        };
        (1. - a.y) * ((1. - a.x) * read(0, 0) + a.x * read(1, 0))
            + a.y * ((1. - a.x) * read(0, 1) + a.x * read(1, 1))
    })
}
#[test]
fn matching_edges_through_mips() {
    for k in [TreeKind::Oak, TreeKind::Pine] {
        let t = generate_tree(&TreeParams {
            bark_size: Some(512),
            ..params(k, 12.)
        });
        let b = &t.bark;
        // Column 0 is full width. A negative column runs along U on the pine.
        let groups: &[&[(i32, i32)]] = if k == TreeKind::Pine {
            &[
                &[(0, 125), (-1, 1), (-1, 67), (-1, 69)],
                &[(-1, 33), (-1, 35)],
                &[(-1, 189), (-1, 191), (-1, 255)],
                &[(-1, 221), (-1, 223)],
            ]
        } else {
            &[&[(0, 125), (1, 127), (2, 155)], &[(1, 155), (2, 127)]]
        };
        for map in [&b.tex.albedo, &b.tex.normal, &b.tex.orm, &b.mask] {
            // Down to 256 pixels every strip has a whole guard, and joins are exact.
            // Below that a join may differ as two neighbours on the bark do, for
            // then it does not stand out. Under 64 pixels a whole trunk is about
            // twenty pixels wide on the screen, and nobody sees a join.
            let last = (map.size / 256).ilog2() as usize;
            for level in last + 1..=last + 2 {
                let (w, h) = ((map.size >> level) as usize, (map.height >> level) as usize);
                let texel = |x: usize, y: usize, c: usize| map.mips[level][4 * (y * w + x % w) + c] as f32;
                for c in 0..4 {
                    let foot = h * 30 / 156 + 1..h;
                    let count = (foot.len() * w) as f32;
                    let beside = foot
                        .flat_map(|y| (0..w).map(move |x| (x, y)))
                        .map(|(x, y)| (texel(x, y, c) - texel(x + 1, y, c)).powi(2))
                        .sum::<f32>()
                        / count;
                    let (mut gap, mut n) = (0., 0.);
                    for group in groups {
                        for i in 0..=64 {
                            let u = i as f32 / 64.;
                            let ends: Vec<f32> = group
                                .iter()
                                .map(|&(col, y)| {
                                    let at = match col {
                                        ..0 => Vec2::new(y as f32 / 256., (1. + 28. * u) / 156.),
                                        0 => Vec2::new(u, 1. - y as f32 / 156.),
                                        _ => Vec2::new((1. + (col - 1) as f32 * 128. + 126. * u) / 256., 1. - y as f32 / 156.),
                                    };
                                    sample(map, level, at)[c]
                                })
                                .collect();
                            for v in &ends[1..] {
                                gap += (v - ends[0]).powi(2);
                                n += 1.;
                            }
                        }
                    }
                    let (gap, beside) = ((gap / n).sqrt(), beside.sqrt());
                    assert!(gap < beside.max(4.), "{k:?} level {level}: joins differ by {gap}, neighbours by {beside}");
                }
            }
            for level in 0..=last {
                for group in groups {
                    for i in 0..=64 {
                        let get = |(col, y): (i32, i32), i: i32| {
                            let u = i as f32 / 64.;
                            if col < 0 {
                                return sample(map, level, Vec2::new(y as f32 / 256., (1. + 28. * u) / 156.));
                            }
                            let x = if col == 0 {
                                u
                            } else {
                                (1. + (col - 1) as f32 * 128. + 126. * u) / 256.
                            };
                            sample(map, level, Vec2::new(x, 1. - y as f32 / 156.))
                        };
                        let first = get(group[0], i);
                        for &edge in *group {
                            let other = get(edge, i);
                            for c in 0..4 {
                                assert!(
                                    (first[c] - other[c]).abs() < 4.,
                                    "{k:?} level {level}, {edge:?} at {i}: {first:?} {other:?}"
                                );
                                if i == 0 {
                                    assert!((other[c] - get(edge, 64)[c]).abs() < 1.);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
/// Far away a stem once turned into one flat colour, and the birch lost its black foot.
#[test]
fn bark_keeps_its_pattern_from_afar() {
    for kind in TreeKind::ALL {
        for size in [512, 1024] {
            let t = generate_tree(&TreeParams { bark_size: Some(size), ..params(kind, 14.) });
            let map = &t.bark.tex.albedo;
            let last = (map.size / 256).ilog2() as usize;
            // How far light and dark lie apart on the foot of the stem.
            let spread = |level: usize| {
                let (w, h) = ((map.size >> level) as usize, (map.height >> level) as usize);
                let foot: Vec<f32> = map.mips[level][4 * w * (h * 31 / 156 + 1)..]
                    .chunks_exact(4)
                    .map(|p| p[1] as f32)
                    .collect();
                let mean = foot.iter().sum::<f32>() / foot.len() as f32;
                (foot.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / foot.len() as f32).sqrt()
            };
            let near = spread(last);
            for (step, share) in [(1, 0.6), (2, 0.35), (3, 0.2)] {
                let far = spread(last + step);
                assert!(far > share * near, "{kind:?} at {size}, step {step}: {far} of {near} is left");
            }
        }
    }
}
#[test]
fn minimum_leader_and_effective_width() {
    for k in [TreeKind::Pine, TreeKind::Oak] {
        let t = generate_tree(&TreeParams {
            bark_size: Some(64),
            ..params(k, 1.)
        });
        assert_eq!(t.bark.params.texture_size, 256);
        assert!(t.lods.iter().all(|l| l.wood.tris() > 0));
    }
}
#[test]
fn tree_dimensions_stop_before_live_pine_cards_overflow() {
    let mut pine = TreeParams::fit(TreeKind::Pine, 5e12, 1);
    assert!(pine.validate().unwrap_err().contains("height"));
    pine.height = 10_000.;
    pine.spread = 2.;
    pine.girth = 0.25;
    assert_eq!(pine.validate(), Ok(()));
    for (field, tree) in [
        ("height", TreeParams { height: pine.height.next_up(), ..pine.clone() }),
        ("spread", TreeParams { spread: pine.spread.next_up(), ..pine.clone() }),
        ("girth", TreeParams { girth: pine.girth.next_up(), ..pine }),
    ] {
        assert!(tree.validate().unwrap_err().contains(field));
    }
}

#[test]
fn invalid_dimensions_are_rejected_before_growth() {
    let p = params(TreeKind::Pine, 12.);
    for v in [0., -1., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        for t in [
            TreeParams {
                height: v,
                ..p.clone()
            },
            TreeParams {
                girth: v,
                ..p.clone()
            },
            TreeParams {
                spread: v,
                ..p.clone()
            },
        ] {
            assert!(t.validate().is_err());
        }
    }
    assert!(TreeParams {
        bark_size: Some(0),
        ..p.clone()
    }
    .validate()
    .is_err());
    assert!(TreeParams {
        texture_size: 0,
        ..p
    }
    .validate()
    .is_err());
}

fn compare_mesh(a: &artifactgen::MeshData, b: &artifactgen::MeshData) {
    assert!(
        a.pos == b.pos
            && a.nrm == b.nrm
            && a.uv == b.uv
            && a.aux == b.aux
            && a.tan == b.tan
            && a.idx == b.idx
    );
}
fn compare_tex(a: &artifactgen::mesh::PbrTextures, b: &artifactgen::mesh::PbrTextures) {
    for (x, y) in [
        (&a.albedo, &b.albedo),
        (&a.normal, &b.normal),
        (&a.orm, &b.orm),
    ] {
        assert_eq!(
            (x.size, x.height, x.format, x.srgb),
            (y.size, y.height, y.format, y.srgb)
        );
        assert!(x.mips == y.mips);
    }
}
#[test]
fn same_streams_in_different_worker_pools() {
    let pool = |n| {
        rayon::ThreadPoolBuilder::new()
            .num_threads(n)
            .build()
            .unwrap()
    };
    let (one, many) = (pool(1), pool(4));
    for kind in [TreeKind::Oak, TreeKind::Pine] {
        let p = TreeParams {
            leaves: 1.,
            bark_size: Some(300),
            ..params(kind, 9.)
        };
        let a = one.install(|| generate_tree(&p));
        let b = many.install(|| generate_tree(&p));
        assert_eq!(a.bark.params.texture_size, 512);
        assert_eq!(a.foot, b.foot);
        assert_eq!(a.trunk, b.trunk);
        compare_tex(&a.bark.tex, &b.bark.tex);
        assert!(a.bark.mask.mips == b.bark.mask.mips);
        let (x, y) = (&a.bark.height, &b.bark.height);
        assert_eq!(
            (x.low, x.high, x.width, x.height),
            (y.low, y.high, y.width, y.height)
        );
        assert!(x.data == y.data);
        compare_tex(a.leaves.as_ref().unwrap(), b.leaves.as_ref().unwrap());
        assert_eq!(a.lods.len(), b.lods.len());
        for (x, y) in a.lods.iter().zip(&b.lods) {
            assert_eq!(x.until, y.until);
            compare_mesh(&x.wood, &y.wood);
            compare_mesh(&x.leaves, &y.leaves);
        }
        compare_mesh(&a.far.mesh, &b.far.mesh);
        compare_mesh(&a.far.above, &b.far.above);
        compare_tex(&a.far.tex, &b.far.tex);
        compare_tex(&a.turning.tex, &b.turning.tex);
        let t = |t: &Turning| (t.centre, t.wide, t.tall, t.give, t.from);
        assert_eq!(t(&a.turning), t(&b.turning));
    }
}

#[test]
fn actual_export_and_block_sizes() {
    use artifactgen::export::{glb_bytes, GlbMaterial, GlbNode};
    let tree = generate_tree(&TreeParams {
        texture_size: 1024,
        ..params(TreeKind::Pine, 16.)
    });
    let mut tex = tree.bark.tex;
    let bytes = glb_bytes(
        &[GlbMaterial {
            name: "bark".into(),
            tex: &tex,
            double_sided: false,
        }],
        &[GlbNode {
            name: "pine".into(),
            mesh: &tree.lods[0].wood,
            material: 0,
            at: Default::default(),
        }],
    )
    .unwrap();
    assert_eq!(&bytes[..4], b"glTF");
    let sizes: Vec<_> = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, w)| *w == b"IHDR")
        .map(|(i, _)| &bytes[i + 4..i + 12])
        .collect();
    assert_eq!(sizes.len(), 3);
    assert!(sizes.iter().all(|s| **s == [0, 0, 8, 0, 0, 0, 4, 224]));
    tex.compress();
    let size = tex.albedo.bytes() + tex.normal.bytes() + tex.orm.bytes();
    assert_eq!(size, 10_224_816);
    println!(
        "{} BC bytes, {} ms bark, {} ms whole",
        size, tree.bark.ms, tree.ms
    );
}

#[test]
fn fine_detail_fades_before_the_first_bark_join() {
    for kind in [TreeKind::Oak, TreeKind::Pine] {
        let t = generate_tree(&TreeParams {
            bark_size: Some(2048),
            ..params(kind, 12.)
        });
        for map in [&t.bark.tex.normal, &t.bark.tex.albedo] {
            // Horizontal second differences measure fine grain without
            // counting a broad change of colour across a ridge. Skip the
            // two rows whose filtered midpoint is shared with the stem.
            let detail = |offset: usize| {
                let edge = 31 * 8;
                let stride = map.size as usize * 4;
                let rows = &map.mips[0][(edge + offset) * stride..(edge + offset + 14) * stride];
                let mut sum = 0u32;
                for row in rows.chunks_exact(stride) {
                    for p in row.windows(12).step_by(4) {
                        for i in 0..3 {
                            sum += (p[i] as i32 - 2 * p[i + 4] as i32 + p[i + 8] as i32)
                                .unsigned_abs();
                        }
                    }
                }
                sum as f32
            };
            // At 2048 this part of the foot has about 194 rows per metre.
            let (near, mid, full) = (detail(2), detail(43), detail(83));
            assert!(
                near > 0.1 * full && near < mid && mid < 0.9 * full,
                "{kind:?} grain at 5, 26 and 46 cm below join: {near}, {mid}, {full}"
            );
        }
    }
}

#[test]
fn surface_density_at_chest_height() {
    for (kind, h) in [(TreeKind::Pine, 4.), (TreeKind::Pine, 8.), (TreeKind::Pine, 12.), (TreeKind::Oak, 12.)] {
        let t = generate_tree(&TreeParams {
            bark_size: Some(2048),
            ..params(kind, h)
        });
        let m = &t.lods[0].wood;
        let width = t.bark.tex.normal.size as f32;
        let height = t.bark.tex.normal.height as f32;
        let row = (1. / m.uv[1].x).round() as usize + 1;
        let mut across = Vec::new();
        let mut along = Vec::new();
        for a in (0..m.pos.len() - 2 * row).step_by(row) {
            if m.pos[a].y > 1.55 {
                break;
            }
            if m.pos[a].y < 0.9 {
                continue;
            }
            for i in a..a + row - 1 {
                let mm = |j: usize| 1000. * m.pos[i].distance(m.pos[j]);
                across.push(mm(i + 1) / ((m.uv[i + 1].x - m.uv[i].x).abs() * width));
                along.push(mm(i + row) / ((m.uv[i + row].y - m.uv[i].y).abs() * height));
            }
        }
        // An old oak has a thicker stem than it once had, 1.12 m at 12 m. The same picture goes round more wood: 2.02 mm a pixel, one percent more than the others may have. Nobody sees that.
        let round = if kind == TreeKind::Oak { 2.1 } else { 2. };
        for (values, limit) in [(&mut across, round), (&mut along, 3.5)] {
            assert!(values.len() > 20);
            values.sort_by(f32::total_cmp);
            println!(
                "{kind:?} {h} m: mm per pixel median {:.3}, p95 {:.3}",
                values[values.len() / 2],
                values[values.len() * 95 / 100]
            );
            assert!(values[values.len() * 95 / 100] < limit);
        }
    }
}

#[test]
#[ignore = "Run separately to measure whole-tree time and maximum bark memory"]
fn tree_cost() {
    for (kind, h, seed, width) in [
        (TreeKind::Oak, 12., 1, None),
        (TreeKind::Pine, 16., 2, None),
        (TreeKind::Pine, 16., 2, Some(8192)),
    ] {
        let p = TreeParams {
            bark_size: width,
            ..TreeParams::fit(kind, h, seed)
        };
        let t = generate_tree(&p);
        let w = t.bark.params.texture_size;
        assert_eq!(w, if width.is_some() { 4096 } else { 2048 });
        let counts = t
            .lods
            .iter()
            .map(|l| (l.wood.tris(), l.wood.tris() + l.leaves.tris()))
            .collect::<Vec<_>>();
        println!(
            "{kind:?} {w} bark {} ms, whole {} ms, wood and total {counts:?}",
            t.bark.ms, t.ms
        );
    }
}

#[test]
fn crown_age_changes_pine_cracks_even_at_fixed_diameter() {
    // Hold diameter, seed and roots fixed. A different crown must not be
    // able to change the bark indirectly through the pull from a root.
    let at = |age| {
        let tree = generate_tree(&TreeParams {
            age: Some(age),
            roots: 0.,
            bark_size: Some(512),
            ..params(TreeKind::Pine, 10.)
        });
        let z = tree.bark.height;
        let mut floor = Vec::new();
        let mut splits = 0;
        for y in z.height - 180..z.height - 20 {
            let mut open = z.metres(z.width - 1, y) < -0.002;
            for x in 0..z.width {
                let h = z.metres(x, y);
                floor.push(h);
                if !open && h < -0.002 {
                    splits += 1;
                }
                open = h < -0.002;
            }
        }
        floor.sort_by(f32::total_cmp);
        (floor[floor.len() / 100], splits)
    };
    let young = at(0.);
    let old = at(1.);
    println!("1% depth and split crossings, young {young:?}, old {old:?}");
    assert!(young.0 > -0.002 && old.0 < -0.004);
    assert!(old.1 > young.1 * 3 + 160);
}

#[test]
fn damp_side_greens_in_patches_across_the_plates() {
    use artifactgen::util::{hash_u32, unit};
    for kind in [TreeKind::Pine, TreeKind::Oak] {
        let p = TreeParams {
            bark_size: Some(512),
            ..params(kind, 12.)
        };
        let angle = unit(hash_u32(p.seed ^ 0xd914)) * std::f32::consts::TAU;
        let make = |moss| generate_tree(&TreeParams { moss, ..p.clone() }).bark;
        let dry = make(0.);
        assert!(dry.mask.mips[0].chunks_exact(4).all(|q| q[3] == 0));
        let wet = make(1.);
        let film = make(p.moss);
        let w = film.mask.size as usize;
        let h = film.mask.height as usize;
        let mut halves = [0u64; 2];
        let (mut across, mut full) = (0, 0u64);
        let light = |c: &[u8]| 21 * c[0] as i32 + 72 * c[1] as i32 + 7 * c[2] as i32;
        for y in h - 79..h - 4 {
            for x in 0..w {
                let i = 4 * (y * w + x);
                let shade = (x as f32 / w as f32 * std::f32::consts::TAU - angle).cos() > 0.;
                let m = film.mask.mips[0][i + 3];
                let max = wet.mask.mips[0][i + 3];
                assert!(m <= max && m < 160);
                halves[shade as usize] += m as u64;
                full += max as u64;
                if film.mask.mips[0][i] < 10 && m > 40 {
                    across += 1;
                }
                for bark in [&film, &wet] {
                    // Allow one level for rounding at the sRGB conversion.
                    assert!(
                        light(&bark.tex.albedo.mips[0][i..])
                            <= light(&dry.tex.albedo.mips[0][i..]) + 100
                    );
                }
            }
        }
        println!(
            "{kind:?} default algae sums {halves:?}, maximum {full}, green ridge texels {across}"
        );
        assert!(halves[1] > 3 * halves[0] && across > 500);
        assert!(full > 2 * (halves[0] + halves[1]));
    }
}
