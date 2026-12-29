//! Does a crown give back more sunlight than it gets? Both faces of a leaf go by its own card. By the crown's soft direction it would.
use artifactgen::{glam::*, skin::TreeKind, thing::*, tree::*};

/// Bevy's dull surface (Burley): how strongly it sends light from `l` to `v`, without the colour and without 1 / pi.
fn burley(rough: f32, nv: f32, nl: f32, lh: f32) -> f32 {
    let f90 = 0.5 + 2.0 * rough * lh * lh;
    let s = |c: f32| 1.0 + (f90 - 1.0) * (1.0 - c).clamp(0.0, 1.0).powi(5);
    s(nl) * s(nv)
}
/// What a white leaf sends out for each unit of sunlight that its card catches. `card` and `soft` are unit directions.
/// `front` and `back` say which of the two each side goes by: true is the card.
fn sent(card: Vec3, soft: Vec3, sun: Vec3, (front, back): (bool, bool), through: f32, views: &[Vec3]) -> f32 {
    let got = card.dot(sun).abs();
    let (x, y) = card.any_orthonormal_pair();
    // Views are spread by how much of the card they see, so their plain mean is the light that leaves it.
    let out: f32 = [1.0, -1.0].iter().flat_map(|side| views.iter().map(move |v| (*side, *v))).map(|(side, v)| {
        let v = x * v.x + y * v.y + card * v.z * side;
        // Bevy turns the soft direction with the side that one sees.
        let (n, c) = (soft * side, card * side);
        let (front, c) = (if front { c } else { n }, if back { c } else { n });
        let h = (sun + v).normalize_or(front);
        let bounced = (1.0 - through) * front.dot(sun).max(0.0) * burley(0.36, front.dot(v).max(1e-4), front.dot(sun).max(0.0), sun.dot(h).max(0.0));
        let back = (sun - v).normalize_or(-c);
        bounced + through * (-c).dot(sun).max(0.0) * burley(1.0, 1.0, (-c).dot(sun).max(0.0), sun.dot(back).max(0.0))
    }).sum::<f32>() / views.len() as f32;
    out / got
}
#[test]
fn a_crown_gives_back_no_more_sun_than_it_gets() {
    let views: Vec<Vec3> = (0..48).map(|i| { let (u, a) = ((i as f32 + 0.5) / 48.0, i as f32 * 2.399_963); Vec3::new(a.cos() * u.sqrt(), a.sin() * u.sqrt(), (1.0 - u).sqrt()) }).collect();
    let suns = [(58.0, 0.6), (58.0, 3.7), (90.0, 0.0), (14.0, 1.1), (14.0, 4.2), (35.0, 2.4)];
    let mut worst = 0.0f32;
    for kind in [TreeKind::Oak, TreeKind::Pine] {
        let t = Thing::Tree(TreeParams { texture_size: 512, ..TreeParams::fit(kind, 11.0, 2) }).bake();
        let part = t.parts.iter().find(|p| p.leafy && p.name != "far").unwrap();
        for level in 0..2 {
            let l = &part.levels[level];
            let (m, cut) = (&l.mesh, &t.tex[l.tex].albedo);
            // What the leaves of this kind let through, from their own picture.
            let (n, all) = t.tex[l.tex].orm.mips[0].chunks_exact(4).filter(|t| t[3] > 0).fold((0u64, 0u64), |(n, a), t| (n + 1, a + t[3] as u64));
            let through = all as f32 / n.max(1) as f32 / 255.0;
            println!("{kind:?}, level {level}: {through:.2} of the light goes through");
            for (height, turn) in suns {
                let (s, c) = f32::to_radians(height).sin_cos();
                let sun = Vec3::new(c * f32::cos(turn), s, c * f32::sin(turn));
                // Every sunbeam meets one leaf first: a picture from the sun, 2 cm to a texel, with the leaves cut out.
                let (x, y) = sun.any_orthonormal_pair();
                const N: usize = 700;
                let mut first = vec![(f32::MIN, 0u32, Vec3::ZERO); N * N];
                let to = |p: Vec3| Vec3::new(p.dot(x) * 50.0 + N as f32 / 2.0, (p - Vec3::Y * 6.0).dot(y) * 50.0 + N as f32 / 2.0, p.dot(sun));
                for (i, t) in m.idx.chunks_exact(3).enumerate() {
                    let v = [t[0], t[1], t[2]].map(|k| k as usize);
                    let q = v.map(|k| to(m.pos[k]));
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
                        if cut.mips[0][(h * cut.size as usize + u) * 4 + 3] >= 128 { first[py * N + px] = (deep, i as u32, w) }
                    } }
                }
                // Each texel is one unit of light that comes in.
                let (mut sum, mut hit) = ([0.0f64; 3], 0);
                for (_, i, w) in first.iter().filter(|f| f.0 > f32::MIN) {
                    let v = [0, 1, 2].map(|k| m.idx[*i as usize * 3 + k] as usize);
                    let card = (m.pos[v[1]] - m.pos[v[0]]).cross(m.pos[v[2]] - m.pos[v[0]]).normalize();
                    let n = (m.nrm[v[0]] * w.x + m.nrm[v[1]] * w.y + m.nrm[v[2]] * w.z).normalize_or(card);
                    // The mesh's front is where its soft direction points.
                    let card = if card.dot(n) < 0.0 { -card } else { card };
                    if card.dot(sun).abs() < 1e-4 { continue }
                    for (s, sides) in sum.iter_mut().zip([(false, false), (false, true), (true, true)]) { *s += sent(card, n, sun, sides, through, &views) as f64 }
                    hit += 1;
                }
                let [both, soft, own] = sum.map(|s| s / hit as f64);
                println!("{kind:?}, level {level}, sun {height} degrees high, {hit} beams: out over in {both:.3} with both sides soft, {soft:.3} with a soft front, {own:.3} with the card's own");
                worst = worst.max(own as f32);
            }
        }
    }
    println!("at most {worst:.3}");
    // What is over 1 comes from Bevy's own formula for dull surfaces.
    assert!(worst > 0.9 && worst < 1.03, "a crown gives back {worst:.3} times the sun it gets");
}
