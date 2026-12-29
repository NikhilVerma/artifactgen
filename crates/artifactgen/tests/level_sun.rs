//! How much sun the leaves that one sees get, when another level of detail casts the shadow. `cargo test --release --test level_sun -- --ignored --nocapture`
use artifactgen::{MeshData, Tex, glam::*, skin::TreeKind, thing::*, tree::*};

const N: usize = 900;
/// The first leaf along a direction for every 1.5 cm: how far along, and where.
fn first_leaves(m: &MeshData, cut: &Tex, to: Vec3) -> Vec<(f32, Vec3)> {
    let (x, y) = to.any_orthonormal_pair();
    let mut first = vec![(f32::MIN, Vec3::ZERO); N * N];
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
            if cut.mips[0][(h * cut.size as usize + u) * 4 + 3] >= 128 { first[py * N + px] = (deep, m.pos[v[0]] * w.x + m.pos[v[1]] * w.y + m.pos[v[2]] * w.z) }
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
            for (shown, caster, by) in [(0, 0, 1.0), (1, 1, 1.0), (1, 2, 1.0), (1, 2, 1.1), (1, 2, 1.2), (1, 2, 1.3), (1, 2, 1.5)] {
                if caster >= part.levels.len() { continue }
                let (a, b) = (&part.levels[shown], &part.levels[caster]);
                let map = first_leaves(&wider(&b.mesh, by), &t.tex[b.tex].albedo, sun);
                let closed = map.iter().filter(|f| f.0 > f32::MIN).count();
                // Seen from the side by four eyes at the height of a man, far off.
                let (mut lit, mut all) = (0usize, 0usize);
                for k in 0..4 {
                    let eye = Vec3::new((k as f32 * 1.571).cos(), 0.0, (k as f32 * 1.571).sin());
                    for (_, p) in first_leaves(&a.mesh, &t.tex[a.tex].albedo, eye).iter().filter(|f| f.0 > f32::MIN) {
                        let q = flat(*p, x, y, sun);
                        if q.x < 0.0 || q.y < 0.0 || q.x >= N as f32 || q.y >= N as f32 { continue }
                        all += 1;
                        lit += (map[q.y as usize * N + q.x as usize].0 < q.z + 0.04) as usize;
                    }
                }
                println!("{kind:?}, sun {height} degrees high from {turn}: level {shown} on screen, level {caster} casts, cards times {by}: {:.1} % of what one sees is lit, the caster closes {closed} texels", 100.0 * lit as f32 / all.max(1) as f32);
            }
        }
    }
}
