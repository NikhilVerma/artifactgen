//! Cut the mesh into flat charts and pack them into one texture.
use crate::mesh::MeshData;
use glam::{Vec2, Vec3, Vec4};

const AX: [(Vec3, Vec3, Vec3); 6] = [
    (Vec3::X, Vec3::NEG_Z, Vec3::Y),
    (Vec3::NEG_X, Vec3::Z, Vec3::Y),
    (Vec3::Y, Vec3::X, Vec3::NEG_Z),
    (Vec3::NEG_Y, Vec3::X, Vec3::Z),
    (Vec3::Z, Vec3::X, Vec3::Y),
    (Vec3::NEG_Z, Vec3::NEG_X, Vec3::Y),
];

/// Writes UVs and tangents, splitting vertices along chart borders. Returns the share of the texture used.
pub fn unwrap(m: &mut MeshData, size: u32) -> f32 {
    unwrap_folding(m, size, 1.0)
}
/// `fold` scales what counts as a tiny chart. Many small solids in one mesh need a small one, or whole faces of theirs fold away.
pub fn unwrap_folding(m: &mut MeshData, size: u32, fold: f32) -> f32 {
    lay_out(m, size, fold, false)
}
/// For rocks: a steep patch that is large enough to notice gets a chart that faces it. Walls keep the layout they always had.
/// 0 if nothing fits, and then the mesh stays as it was.
pub fn unwrap_steep(m: &mut MeshData, size: u32) -> f32 {
    lay_out(m, size, 1.0, true)
}
/// A tiny texture may have no room for so many charts and the space between them. Then fewer charts, and then less space.
fn lay_out(m: &mut MeshData, size: u32, fold: f32, steep: bool) -> f32 {
    // Less than this is no texture to speak of.
    const ENOUGH: f32 = 0.05;
    let mut best: Option<(f32, MeshData)> = None;
    for (steep, room) in [(steep, 1.0), (false, 1.0), (false, 0.5), (false, 0.25), (false, 0.0)] {
        if let Some((used, out)) = try_out(m, size, fold, steep, room) && best.as_ref().is_none_or(|b| used > b.0) {
            best = Some((used, out));
        }
        if best.as_ref().is_some_and(|b| b.0 >= ENOUGH) {
            break;
        }
    }
    let Some((used, out)) = best else { return 0.0 };
    *m = out;
    used
}
/// `room` scales the space between charts.
fn try_out(m: &MeshData, size: u32, fold: f32, steep: bool, room: f32) -> Option<(f32, MeshData)> {
    let nt = m.idx.len() / 3;
    let tri = |t: usize| [m.idx[t * 3] as usize, m.idx[t * 3 + 1] as usize, m.idx[t * 3 + 2] as usize];
    let fnrm: Vec<Vec3> = (0..nt).map(|t| { let [a, b, c] = tri(t); (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).normalize_or(Vec3::Y) }).collect();
    // Neighbours through shared edges.
    let mut edges: Vec<(u64, u32)> = Vec::with_capacity(nt * 3);
    for t in 0..nt {
        let v = tri(t);
        for k in 0..3 {
            let (a, b) = (v[k].min(v[(k + 1) % 3]) as u64, v[k].max(v[(k + 1) % 3]) as u64);
            edges.push((a << 32 | b, t as u32));
        }
    }
    edges.sort_unstable();
    let mut adj = vec![[u32::MAX; 3]; nt];
    let mut link = |a: u32, b: u32| if let Some(s) = adj[a as usize].iter_mut().find(|s| **s == u32::MAX) { *s = b };
    for w in edges.windows(2) {
        if w[0].0 == w[1].0 {
            link(w[0].1, w[1].1);
            link(w[1].1, w[0].1);
        }
    }
    // Smooth the normals over the mesh, so fine bumps don't shatter the charts.
    let mut sm = fnrm.clone();
    // Only slightly smoothed: the slope a texture patch of a few texels really has.
    let mut near = fnrm.clone();
    let rounds = (nt / 700).clamp(1, 10) + nt / 20_000;
    for i in 0..rounds {
        if i == 4 {
            near = sm.clone();
        }
        sm = (0..nt).map(|t| adj[t].iter().filter(|a| **a != u32::MAX).fold(sm[t], |s, a| s + sm[*a as usize]).normalize_or(fnrm[t])).collect();
    }
    let best = |n: Vec3| (0..6).max_by(|a, b| n.dot(AX[*a].0).total_cmp(&n.dot(AX[*b].0))).unwrap() as u8;
    let mut side: Vec<u8> = sm.iter().map(|n| best(*n)).collect();
    // Majority vote melts ragged borders. A triangle that faces away from its chart must leave it.
    for _ in 0..6 {
        let s = side.clone();
        for t in 0..nt {
            for a in adj[t] {
                if a != u32::MAX && s[a as usize] != s[t] && fnrm[t].dot(AX[s[a as usize] as usize].0) > 0.45 {
                    let same = adj[t].iter().filter(|b| **b != u32::MAX && s[**b as usize] == s[a as usize]).count();
                    if same >= 2 {
                        side[t] = s[a as usize];
                    }
                }
            }
        }
    }
    for t in 0..nt {
        if near[t].dot(AX[side[t] as usize].0) < 0.42 {
            side[t] = best(near[t]);
        }
        if fnrm[t].dot(AX[side[t] as usize].0) < 0.12 {
            side[t] = best(fnrm[t]);
        }
    }
    let flood = |side: &[u8]| {
        let mut chart = vec![u32::MAX; nt];
        let mut n = 0;
        let mut counts = vec![];
        for s in 0..nt {
            if chart[s] != u32::MAX {
                continue;
            }
            let mut st = vec![s];
            chart[s] = n;
            let mut c = 0;
            while let Some(t) = st.pop() {
                c += 1;
                for a in adj[t] {
                    if a != u32::MAX && chart[a as usize] == u32::MAX && side[a as usize] == side[t] {
                        chart[a as usize] = n;
                        st.push(a as usize);
                    }
                }
            }
            counts.push(c);
            n += 1;
        }
        (chart, counts)
    };
    // Fold tiny charts into a neighbour. Late passes accept a poor angle: a few stretched texels deep in a
    // hole cost less than a thousand crumbs of texture.
    for pass in 0..8 {
        let (chart, counts) = flood(&side);
        // Which way each piece faces as a whole. One triangle must not decide for all.
        let mut faces = vec![Vec3::ZERO; counts.len()];
        for t in 0..nt {
            faces[chart[t] as usize] += near[t];
        }
        faces.iter_mut().for_each(|f| *f = f.normalize_or_zero());
        // A few hundred triangles are a crumb of a near mesh, but all of a far one.
        let small = ([48, 48, 48, 160, 160, 160, 320, 320][pass] as f32 * (nt as f32 / 20_000.0).clamp(0.02, 1.0) * fold).ceil() as i32;
        for t in 0..nt {
            if counts[chart[t] as usize] < small {
                let pick = adj[t]
                    .iter()
                    .filter(|a| **a != u32::MAX && side[**a as usize] != side[t] && counts[chart[**a as usize] as usize] > counts[chart[t] as usize])
                    .max_by_key(|a| counts[chart[**a as usize] as usize]);
                if let Some(a) = pick
                    && (counts[chart[t] as usize] < small / 8 || faces[chart[t] as usize].dot(AX[side[*a as usize] as usize].0) > if pass > 2 { 0.35 } else { 0.50 })
                {
                    // Move the whole crumb at once.
                    let (from, to) = (chart[t], side[*a as usize]);
                    let mut st = vec![t];
                    while let Some(q) = st.pop() {
                        if side[q] == to {
                            continue;
                        }
                        side[q] = to;
                        st.extend(adj[q].iter().filter(|b| **b != u32::MAX && chart[**b as usize] == from).map(|b| *b as usize));
                    }
                }
            }
        }
    }
    // Folding left some steep patches on a chart that sees them edge-on, and their texture smears into streaks. One that
    // is large enough to notice gets a chart that faces it.
    let area = |t: usize| { let [a, b, c] = tri(t); (m.pos[b] - m.pos[a]).cross(m.pos[c] - m.pos[a]).length() * 0.5 };
    // Some sixty texels, or padding would eat a small texture.
    let least = (0..nt).map(area).sum::<f32>() * (120.0 / (size as f32 * size as f32)).max(3e-5);
    for _ in 0..if steep { 3 } else { 0 } {
        let thin = |t: usize| fnrm[t].dot(AX[side[t] as usize].0) < 0.34;
        let mut seen = vec![false; nt];
        let mut moves = vec![];
        for s in 0..nt {
            if seen[s] || !thin(s) {
                continue;
            }
            seen[s] = true;
            let mut patch = vec![s];
            let mut i = 0;
            while i < patch.len() {
                for a in adj[patch[i]] {
                    if a != u32::MAX && !seen[a as usize] && side[a as usize] == side[s] && thin(a as usize) {
                        seen[a as usize] = true;
                        patch.push(a as usize);
                    }
                }
                i += 1;
            }
            if patch.iter().map(|t| area(*t)).sum::<f32>() > least {
                let to = best(patch.iter().map(|t| fnrm[*t] * area(*t)).sum::<Vec3>());
                moves.extend(patch.into_iter().filter(|t| fnrm[*t].dot(AX[to as usize].0) > 0.34).map(|t| (t, to)));
            }
        }
        if moves.is_empty() {
            break;
        }
        moves.into_iter().for_each(|(t, to)| side[t] = to);
    }
    let (mut chart, counts) = flood(&side);
    let mut nc = counts.len();
    // A chart can fold over itself in a hollow. Move the hidden layer to its own chart.
    let proj = |t: usize| { let a = AX[side[t] as usize]; tri(t).map(|v| Vec2::new(m.pos[v].dot(a.1), m.pos[v].dot(a.2))) };
    let (lo, hi) = m.bounds();
    let ext = (hi - lo).max_element();
    let gres = ((nt as f32 / 2.5).sqrt() as usize).clamp(64, 1024);
    let mut lists: Vec<Vec<u32>> = vec![vec![]; nc];
    for t in 0..nt {
        lists[chart[t] as usize].push(t as u32);
    }
    let mut own: Vec<u32> = vec![u32::MAX; gres * gres];
    let (lo2, inv) = (-ext, gres as f32 / (2.0 * ext));
    for c in 0..nc {
        let mut moved = vec![];
        let mut touched = vec![];
        let mut order = lists[c].clone();
        let a = AX[side[order[0] as usize] as usize].0;
        order.sort_by(|x, y| m.pos[tri(*y as usize)[0]].dot(a).total_cmp(&m.pos[tri(*x as usize)[0]].dot(a)));
        for &t in &order {
            let p = proj(t as usize);
            let g = ((p[0] + p[1] + p[2]) / 3.0 - Vec2::splat(lo2)) * inv;
            let k = (g.y as usize).min(gres - 1) * gres + (g.x as usize).min(gres - 1);
            let d = m.pos[tri(t as usize)[0]].dot(a);
            if own[k] == u32::MAX {
                own[k] = t;
                touched.push(k);
            } else if (m.pos[tri(own[k] as usize)[0]].dot(a) - d).abs() > ext * 0.03 {
                moved.push(t);
            }
        }
        for k in touched {
            own[k] = u32::MAX;
        }
        if moved.len() > 60 {
            for t in moved {
                chart[t as usize] = nc as u32;
            }
            nc += 1;
        }
    }
    // Measure, then pack rows of charts, tallest first, at the largest scale that fits.
    let mut bb = vec![(Vec2::MAX, Vec2::MIN); nc];
    for t in 0..nt {
        for p in proj(t) {
            let b = &mut bb[chart[t] as usize];
            b.0 = b.0.min(p);
            b.1 = b.1.max(p);
        }
    }
    // The underside lies on the ground. It gets less texture, so the sides you see get more.
    let mut under = vec![true; nc];
    for t in 0..nt {
        // Leaning faces and ledges can be seen. Only the part that rests on the ground cannot.
        let y = tri(t).iter().map(|v| m.pos[*v].y).fold(f32::MIN, f32::max);
        under[chart[t] as usize] &= side[t] == 3 && y < lo.y + 0.10 * (hi.y - lo.y);
    }
    let dense: Vec<f32> = under.iter().map(|u| if *u { 0.35 } else { 1.0 }).collect();
    let turn: Vec<bool> = bb.iter().map(|b| (b.1.x - b.0.x) < (b.1.y - b.0.y)).collect();
    let dim: Vec<Vec2> = bb.iter().zip(&turn).zip(&dense).map(|((b, t), k)| { let d = (b.1 - b.0) * *k; if *t { Vec2::new(d.y, d.x) } else { d } }).collect();
    let mut order: Vec<usize> = (0..nc).collect();
    order.sort_by(|a, b| dim[*b].y.total_cmp(&dim[*a].y));
    let sz = size as f32;
    let pad = (sz / 256.0 * (60.0 / nc as f32).sqrt()).clamp(2.0, 10.0) * room;
    let pack = |scale: f32| -> Option<Vec<Vec2>> {
        // Skyline packing: keep the height of each column.
        let cols = 256usize;
        let cw = sz / cols as f32;
        let mut sky = vec![0f32; cols];
        let mut out = vec![Vec2::ZERO; nc];
        for &c in &order {
            let d = dim[c] * scale + pad * 2.0;
            let w = (d.x / cw).ceil() as usize;
            if w > cols {
                return None;
            }
            let (mut by, mut bx) = (f32::MAX, 0);
            for x in 0..=cols - w {
                let y = sky[x..x + w].iter().fold(0f32, |a, b| a.max(*b));
                if y < by {
                    by = y;
                    bx = x;
                }
            }
            if by + d.y > sz {
                return None;
            }
            sky[bx..bx + w].iter_mut().for_each(|v| *v = by + d.y);
            out[c] = Vec2::new(bx as f32 * cw + pad, by + pad);
        }
        Some(out)
    };
    let (mut a, mut b) = (0.0, sz * 4.0 / ext);
    let mut place = vec![Vec2::ZERO; nc];
    for _ in 0..18 {
        let mid = (a + b) * 0.5;
        match pack(mid) {
            Some(p) => {
                place = p;
                a = mid;
            }
            None => b = mid,
        }
    }
    if a <= 0.0 {
        return None;
    }
    let scale = a;
    let mut map = std::collections::HashMap::with_capacity(m.pos.len() + m.pos.len() / 8);
    let mut out = MeshData::default();
    let mut used = 0.0;
    for t in 0..nt {
        let c = chart[t] as usize;
        let ax = AX[side[t] as usize];
        let mut uvs = [Vec2::ZERO; 3];
        for (k, v) in tri(t).into_iter().enumerate() {
            let q = Vec2::new(m.pos[v].dot(ax.1), m.pos[v].dot(ax.2)) - bb[c].0;
            let q = q * dense[c];
            // V runs down the image, so the bitangent flips.
            let q = if turn[c] { Vec2::new(q.y, q.x) } else { q };
            let uv = ((place[c] + q * scale) / sz).clamp(Vec2::ZERO, Vec2::ONE);
            uvs[k] = uv;
            let id = *map.entry((v as u32, c as u32)).or_insert_with(|| {
                let n = m.nrm[v];
                let (du, dv) = if turn[c] { (ax.2, ax.1) } else { (ax.1, ax.2) };
                let t = (du - n * du.dot(n)).normalize_or(crate::util::basis(n).0);
                let w = if n.cross(t).dot(dv) >= 0.0 { 1.0 } else { -1.0 };
                out.pos.push(m.pos[v]);
                out.nrm.push(n);
                out.uv.push(uv);
                out.tan.push(Vec4::new(t.x, t.y, t.z, w));
                out.pos.len() as u32 - 1
            });
            out.idx.push(id);
        }
        used += ((uvs[1] - uvs[0]).perp_dot(uvs[2] - uvs[0])).abs() * 0.5;
    }
    (used > 0.0).then_some((used, out))
}

/// Whatever the texture measures, a mesh gets UVs, inside the picture and with the area that was asked for.
#[test]
fn hundreds_of_charts_fit_a_tiny_texture() {
    // Loose cubes: six charts each, and no two of them can join.
    let mut m = MeshData::default();
    for i in 0..60 {
        let at = Vec3::new((i % 4) as f32, (i / 4 % 4) as f32, (i / 16) as f32) * 2.0;
        for (n, u, v) in AX {
            let k = m.pos.len() as u32;
            for (a, b) in [(-0.5, -0.5), (0.5, -0.5), (0.5, 0.5), (-0.5, 0.5)] {
                m.push(at + n * 0.5 + u * a + v * b, n, Vec2::ZERO, Vec4::ZERO, Vec2::ZERO);
            }
            m.idx.extend([k, k + 1, k + 2, k, k + 2, k + 3]);
        }
    }
    for steep in [false, true] {
        for size in [32, 64, 256] {
            let mut m = m.clone();
            let used = lay_out(&mut m, size, 1.0, steep);
            assert!(used > 0.05, "{size}, steep {steep}: {used} of the texture");
            assert!(m.uv.iter().all(|u| u.cmpge(Vec2::ZERO).all() && u.cmple(Vec2::ONE).all()));
        }
    }
}
