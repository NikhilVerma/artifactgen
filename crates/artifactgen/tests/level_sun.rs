//! How much sun the leaves that one sees get, and how bright that makes them, when another level of detail casts the shadow. `cargo test --release --test level_sun -- --ignored --nocapture`
use artifactgen::{MeshData, Tex, glam::*, skin::TreeKind, thing::*, tree::*};

const N: usize = 900;
/// The first leaf along a direction for every 1.5 cm: how far along, where, the direction of its card, and its green.
fn first_leaves(m: &MeshData, cut: &Tex, to: Vec3) -> Vec<(f32, Vec3, Vec3, f32)> {
    let (x, y) = to.any_orthonormal_pair();
    let mut first = vec![(f32::MIN, Vec3::ZERO, Vec3::ZERO, 0.0); N * N];
    for t in m.idx.chunks_exact(3) {
        let v = [t[0], t[1], t[2]].map(|k| k as usize);
        let q = v.map(|k| flat(m.pos[k], x, y, to));
        let area = (q[1] - q[0]).truncate().perp_dot((q[2] - q[0]).truncate());
        if area.abs() < 1e-6 { continue }
        let (a, b) = (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]));
        for py in a.y.max(0.0) as usize..=(b.y.max(0.0) as usize).min(N - 1) { for px in a.x.max(0.0) as usize..=(b.x.max(0.0) as usize).min(N - 1) {
            let c = Vec2::new(px as f32 + 0.5, py as f32 + 0.5);
            let w = [(q[1].truncate() - c).perp_dot(q[2].truncate() - c) / area, (q[2].truncate() - c).perp_dot(q[0].truncate() - c) / area];
            let w = Vec3::new(w[0], w[1], 1.0 - w[0] - w[1]);
            let deep = q[0].z * w.x + q[1].z * w.y + q[2].z * w.z;
            if w.min_element() < 0.0 || deep <= first[py * N + px].0 { continue }
            let uv = m.uv[v[0]] * w.x + m.uv[v[1]] * w.y + m.uv[v[2]] * w.z;
            let (u, h) = (((uv.x * cut.size as f32) as usize).min(cut.size as usize - 1), ((uv.y * cut.height as f32) as usize).min(cut.height as usize - 1));
            let at = (h * cut.size as usize + u) * 4;
            if cut.mips[0][at + 3] >= 128 {
                let card = (m.pos[v[1]] - m.pos[v[0]]).cross(m.pos[v[2]] - m.pos[v[0]]).normalize_or_zero();
                first[py * N + px] = (deep, m.pos[v[0]] * w.x + m.pos[v[1]] * w.y + m.pos[v[2]] * w.z, card, (cut.mips[0][at + 1] as f32 / 255.0).powf(2.2));
            }
        } }
    }
    first
}
fn flat(p: Vec3, x: Vec3, y: Vec3, to: Vec3) -> Vec3 {
    let p = p - Vec3::Y * 6.0;
    Vec3::new(p.dot(x) / 0.015 + N as f32 / 2.0, p.dot(y) / 0.015 + N as f32 / 2.0, p.dot(to))
}
/// Every card grown around its own middle.
fn wider(m: &MeshData, by: f32) -> MeshData {
    let mut root: Vec<usize> = (0..m.pos.len()).collect();
    fn find(root: &mut [usize], mut i: usize) -> usize { while root[i] != i { root[i] = root[root[i]]; i = root[i] } i }
    for t in m.idx.chunks_exact(3) { for k in 1..3 { let (a, b) = (find(&mut root, t[0] as usize), find(&mut root, t[k] as usize)); root[a] = b } }
    let own: Vec<usize> = (0..root.len()).map(|i| find(&mut root, i)).collect();
    let mut mid = vec![Vec4::ZERO; root.len()];
    for (p, o) in m.pos.iter().zip(&own) { mid[*o] += p.extend(1.0) }
    MeshData { pos: m.pos.iter().zip(&own).map(|(p, o)| { let c = mid[*o].truncate() / mid[*o].w; c + (*p - c) * by }).collect(), ..m.clone() }
}
#[test]
#[ignore = "prints numbers, proves nothing"]
fn how_much_sun_each_level_lets_in() {
    for kind in [TreeKind::Oak, TreeKind::Pine] {
        let t = Thing::Tree(TreeParams { texture_size: 512, ..TreeParams::fit(kind, 11.0, 2) }).bake();
        let part = t.parts.iter().find(|p| p.leafy && p.name != "far").unwrap();
        let sun = |height: f32, turn: f32| { let (s, c) = height.to_radians().sin_cos(); Vec3::new(c * turn.cos(), s, c * turn.sin()) };
        for (i, l) in part.levels.iter().enumerate() {
            let area: f32 = l.mesh.idx.chunks_exact(3).map(|t| { let [a, b, c] = [t[0], t[1], t[2]].map(|k| l.mesh.pos[k as usize]); (b - a).cross(c - a).length() / 2.0 }).sum();
            println!("{kind:?}, level {i}: {} triangles, {area:.0} square metres of cards", l.mesh.idx.len() / 3);
        }
        for (height, turn) in [(58.0, 0.6), (58.0, 3.7), (14.0, 1.1)] {
            let sun = sun(height, turn);
            let (x, y) = sun.any_orthonormal_pair();
            for (shown, caster, by) in [(0, 0, 1.0), (1, 0, 1.0), (1, 1, 1.0), (1, 2, 1.0), (1, 2, 0.9), (0, 2, 1.0)] {
                if caster >= part.levels.len() { continue }
                let (a, b) = (&part.levels[shown], &part.levels[caster]);
                let map = first_leaves(&wider(&b.mesh, by), &t.tex[b.tex].albedo, sun);
                let closed = map.iter().filter(|f| f.0 > f32::MIN).count();
                // Seen from the side by four eyes at the height of a man, far off.
                let through = if kind == TreeKind::Oak { 0.65 } else { 0.1 };
                let (mut lit, mut all, mut square, mut green, mut bright) = (0usize, 0usize, 0.0f64, 0.0f64, 0.0f64);
                for k in 0..4 {
                    let eye = Vec3::new((k as f32 * 1.571).cos(), 0.0, (k as f32 * 1.571).sin());
                    for (_, p, card, g) in first_leaves(&a.mesh, &t.tex[a.tex].albedo, eye).iter().filter(|f| f.0 > f32::MIN) {
                        let q = flat(*p, x, y, sun);
                        if q.x < 0.0 || q.y < 0.0 || q.x >= N as f32 || q.y >= N as f32 { continue }
                        all += 1;
                        green += *g as f64;
                        if map[q.y as usize * N + q.x as usize].0 >= q.z + 0.04 { continue }
                        lit += 1;
                        // Its near side bounces the sun, its far side lets it through.
                        let side = if card.dot(sun) * card.dot(eye) > 0.0 { 1.0 - through } else { through };
                        square += card.dot(sun).abs() as f64;
                        bright += (card.dot(sun).abs() * side * g) as f64;
                    }
                }
                println!("{kind:?}, sun {height} degrees high from {turn}: level {shown} on screen, level {caster} casts, cards times {by}: {:.1} % of what one sees is lit, squareness {:.3}, green of all {:.4}, brightness {:.2}, the caster closes {closed} texels", 100.0 * lit as f32 / all.max(1) as f32, square / lit.max(1) as f64, green / all.max(1) as f64, 1000.0 * bright / all.max(1) as f64);
            }
        }
    }
}

/// A far picture is a smooth skin. Where it says "lit", only some of the leaves behind a texel are in the sun: they shade each other. This counts
/// how many, on the finest leaves, and how much sunlight they send to the eye against what the picture's soft directions would send.
#[test]
#[ignore = "prints numbers, proves nothing"]
fn how_much_of_a_lit_texel_is_lit() {
    let view = |i: u32, j: u32| {
        let [a, b] = [i, j].map(|v| v as f32 / (TURNS - 1) as f32 * 2.0 - 1.0);
        let (x, z) = ((a + b) * 0.5, (a - b) * 0.5);
        let eye = Vec3::new(x, 1.0 - x.abs() - z.abs(), z).normalize();
        let right = Vec3::new(eye.z, 0.0, -eye.x).normalize();
        (right, eye.cross(right), eye)
    };
    for (kind, seed) in [(TreeKind::Oak, 2), (TreeKind::Oak, 5), (TreeKind::Pine, 2), (TreeKind::Pine, 5), (TreeKind::Beech, 2), (TreeKind::Birch, 2)] {
        let t = Thing::Tree(TreeParams { texture_size: 1024, ..TreeParams::fit(kind, 11.0, seed) }).bake();
        let Some(mut far) = t.turning.clone() else { continue };
        for m in [&mut far.tex.albedo, &mut far.tex.normal, &mut far.tex.orm] { m.unpack() }
        let part = t.parts.iter().find(|p| p.leafy && p.name != "far").unwrap();
        let (mesh, cut) = (&part.levels[0].mesh, &t.tex[part.levels[0].tex].albedo);
        // Everything at the size of the packed map, which holds the depth.
        let n = far.tex.orm.size as usize;
        let cell = n / TURNS as usize;
        let (depth, bump, cover) = (&far.tex.orm.mips[0], &far.tex.normal.mips[1], &far.tex.albedo.mips[1]);
        let frame = |v: &(Vec3, Vec3, Vec3)| { let (sin, cos) = (v.2.y, (1.0 - v.2.y * v.2.y).max(0.0).sqrt()); (far.wide, far.tall * cos + far.wide * sin, far.wide * cos + far.tall * sin) };
        let room = cell as f32 * (1.0 - 2.0 * Turning::RIM);
        // Where a point of the tree lies in a view's cell, and the other way round.
        let into = |v: &(Vec3, Vec3, Vec3), p: Vec3| { let (w, h, _) = frame(v); let q = p - far.centre; Vec2::new((q.dot(v.0) / w * 0.5 + 0.5) * room, (0.5 - q.dot(v.1) / h * 0.5) * room) + Turning::RIM * cell as f32 };
        let texel = |(i, j): (u32, u32), x: usize, y: usize| ((j as usize * cell + y) * n + i as usize * cell + x) * 4;
        let eyes = [(0, 3), (7, 4), (3, 0), (4, 7)];
        let mut sums = [[0.0f64; 6]; 3];
        for (which, sun_at) in [(0usize, (2u32, 3u32)), (0, (5, 4)), (1, (1, 3)), (1, (6, 4)), (2, (0, 5)), (2, (7, 2))] {
            let sv = view(sun_at.0, sun_at.1);
            let sun = sv.2;
            let (x, y) = sun.any_orthonormal_pair();
            let map = first_leaves(mesh, cut, sun);
            for eye_at in eyes {
                let ev = view(eye_at.0, eye_at.1);
                // What the real leaves send, gathered for each texel: light, how many looks, how many of them lit.
                let mut real = vec![(0.0f32, 0u32, 0u32); cell * cell];
                for (_, p, card, g) in first_leaves(mesh, cut, ev.2).iter().filter(|f| f.0 > f32::MIN) {
                    let c = into(&ev, *p);
                    if c.min_element() < 0.0 || c.max_element() >= cell as f32 { continue }
                    let r = &mut real[c.y as usize * cell + c.x as usize];
                    r.1 += 1;
                    let q = flat(*p, x, y, sun);
                    if q.x < 0.0 || q.y < 0.0 || q.x >= N as f32 || q.y >= N as f32 || map[q.y as usize * N + q.x as usize].0 >= q.z + 0.04 { continue }
                    let through = if kind == TreeKind::Pine { 0.1 } else { 0.65 };
                    let side = if card.dot(sun) * card.dot(ev.2) > 0.0 { 1.0 - through } else { through };
                    r.0 += card.dot(sun).abs() * side * g;
                    r.2 += 1;
                }
                for cy in 0..cell { for cx in 0..cell {
                    let at = texel(eye_at, cx, cy);
                    let r = real[cy * cell + cx];
                    if cover[at + 3] < 128 || depth[at + 3] < 13 || r.1 == 0 { continue }
                    let (w, h, deep) = frame(&ev);
                    let edge = Turning::RIM * cell as f32;
                    let p = far.centre + ev.0 * (((cx as f32 + 0.5 - edge) / room * 2.0 - 1.0) * w) + ev.1 * ((1.0 - (cy as f32 + 0.5 - edge) / room * 2.0) * h) + ev.2 * ((depth[at + 2] as f32 / 255.0 * 2.0 - 1.0) * deep);
                    // Is the skin in the sun? Its own picture from the sun says so.
                    let c = into(&sv, p);
                    let s = texel(sun_at, (c.x.max(0.0) as usize).min(cell - 1), (c.y.max(0.0) as usize).min(cell - 1));
                    let before = (depth[s + 2] as f32 / 255.0 * 2.0 - 1.0) * frame(&sv).2;
                    let lit = cover[s + 3] < 128 || before < (p - far.centre).dot(sun) + 0.08;
                    let m = Vec3::from_array([0, 1, 2].map(|k| bump[at + k] as f32 / 255.0 * 2.0 - 1.0)).normalize_or(Vec3::Z);
                    let soft = (ev.0 * m.x + ev.1 * m.y + ev.2 * m.z).dot(sun);
                    let through = depth[at + 3] as f32 / 255.0;
                    let skin = if soft > 0.0 { soft * (1.0 - through) } else { -soft * through } * (cover[at + 1] as f32 / 255.0).powf(2.2);
                    let light = (r.0 / r.1 as f32) as f64;
                    let k = &mut sums[which];
                    if lit { k[0] += 1.0; k[1] += r.2 as f64 / r.1 as f64; k[2] += light; k[3] += skin as f64 } else { k[4] += 1.0; k[5] += light }
                } }
            }
        }
        for (k, name) in sums.iter().zip(["sun at 61 degrees", "sun at 29 degrees", "sun on the horizon"]) {
            println!("{kind:?}, seed {seed}, {name}: the picture casts {:.2} of its texels as lit; of the leaves there {:.2} are lit; they send {:.2} of the sun that the picture would; in its shade real leaves still send {:.2} of that; over all {:.2}",
                k[0] / (k[0] + k[4]), k[1] / k[0], k[2] / k[3], (k[5] / k[4].max(1.0)) / (k[3] / k[0]), (k[2] + k[5]) / k[3]);
        }
    }
}

/// What makes a leaf bright where nothing shades it: how squarely it meets the sun, on which side we see it, and its colour. The far picture
/// against the leaves it stands for, seen from the same four sides.
#[test]
#[ignore = "prints numbers, proves nothing"]
fn the_picture_against_its_leaves_without_shade() {
    let view = |i: u32, j: u32| {
        let [a, b] = [i, j].map(|v| v as f32 / (TURNS - 1) as f32 * 2.0 - 1.0);
        let (x, z) = ((a + b) * 0.5, (a - b) * 0.5);
        let eye = Vec3::new(x, 1.0 - x.abs() - z.abs(), z).normalize();
        let right = Vec3::new(eye.z, 0.0, -eye.x).normalize();
        (right, eye.cross(right), eye)
    };
    for kind in [TreeKind::Oak, TreeKind::Pine, TreeKind::Beech, TreeKind::Birch] {
        let t = Thing::Tree(TreeParams { texture_size: 1024, ..TreeParams::fit(kind, 11.0, 2) }).bake();
        let mut far = t.turning.clone().unwrap();
        for m in [&mut far.tex.albedo, &mut far.tex.normal, &mut far.tex.orm] { m.unpack() }
        let part = t.parts.iter().find(|p| p.leafy && p.name != "far").unwrap();
        let through = if kind == TreeKind::Pine { 0.1 } else { 0.65 };
        for height in [58.0f32, 14.0] {
            let suns: Vec<Vec3> = (0..8).map(|k| { let ((s, c), a) = (height.to_radians().sin_cos(), k as f32 * 0.785); Vec3::new(c * a.cos(), s, c * a.sin()) }).collect();
            // Number, cosine, share of its light that the seen side sends, green, and all of them together.
            let mut rows = [[0.0f64; 5]; 4];
            let mut add = |row: usize, n: Vec3, eye: Vec3, green: f32| for sun in &suns {
                let side = if n.dot(*sun) * n.dot(eye) > 0.0 { 1.0 - through } else { through };
                for (s, v) in rows[row].iter_mut().zip([1.0, n.dot(*sun).abs(), side, green, n.dot(*sun).abs() * side * green]) { *s += v as f64 }
            };
            for (i, j) in [(0u32, 3u32), (7, 4), (3, 0), (4, 7)] {
                let v = view(i, j);
                let n = far.tex.orm.size as usize;
                let cell = n / TURNS as usize;
                let (rest, bump, cover) = (&far.tex.orm.mips[0], &far.tex.normal.mips[1], &far.tex.albedo.mips[1]);
                for y in 0..cell { for x in 0..cell {
                    let at = ((j as usize * cell + y) * n + i as usize * cell + x) * 4;
                    if cover[at + 3] < 128 || rest[at + 3] < 13 { continue }
                    let m = Vec3::from_array([0, 1, 2].map(|k| bump[at + k] as f32 / 255.0 * 2.0 - 1.0)).normalize_or(Vec3::Z);
                    add(0, v.0 * m.x + v.1 * m.y + v.2 * m.z, v.2, (cover[at + 1] as f32 / 255.0).powf(2.2));
                } }
                for l in 0..3 { for (_, _, card, g) in first_leaves(&part.levels[l].mesh, &t.tex[part.levels[l].tex].albedo, v.2).iter().filter(|f| f.0 > f32::MIN) { add(l + 1, *card, v.2, *g) } }
            }
            for (r, what) in rows.iter().zip(["far picture", "level 0", "level 1", "level 2"]) {
                println!("{kind:?}, sun {height} degrees high, {what:11}: cosine {:.3}, side {:.3}, green {:.4}, together {:.2} thousandths", r[1] / r[0], r[2] / r[0], r[3] / r[0], 1000.0 * r[4] / r[0]);
            }
        }
    }
}
