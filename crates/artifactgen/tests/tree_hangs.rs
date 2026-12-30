//! Every leaf card of a tree knows where it hangs, and stays still there while its leaves flutter. This needs no graphics card.
//! That the wind itself pulls nothing apart is in `nothing_comes_off_a_tree_in_the_wind`, which runs the shader.
use artifactgen::{skin::TreeKind, tree::{TreeParams, hang::{Hang, HangsOn, Spot, tree_and_hangs}}};
use rayon::prelude::*;

#[test]
fn leaves_stay_still_where_they_hang() {
    let kinds = [(TreeKind::Beech, 0.0), (TreeKind::Birch, 0.0), (TreeKind::Beech, 1.0), (TreeKind::Birch, 1.0), (TreeKind::Oak, 1.0), (TreeKind::Pine, 1.0)];
    let all: Vec<_> = kinds.into_iter().flat_map(|k| [(6.0f32, 41), (12.0, 57), (20.0, 73)].map(|t| (k, t))).collect();
    let bad: Vec<String> = all.chunks(2).flat_map(|two| two.par_iter().flat_map(|&((kind, leaves), (h, seed))| {
        let mut bad = vec![];
        let (t, record) = tree_and_hangs(&TreeParams { leaves, bark_size: Some(256), texture_size: 512, ..TreeParams::fit(kind, h, seed) });
        for (level, l) in t.lods.iter().enumerate() {
            let (m, name) = (&l.leaves, format!("{kind:?}{} {h} m, level {level}", if leaves > 0.0 { "" } else { " bare" }));
            let flutter = |s: &Spot| if m.flutter.is_empty() { 0.0 } else { (0..3).map(|k| m.flutter[s.corners[k] as usize] * s.shares[k]).sum::<f32>() };
            let sway = |s: &Spot| (0..3).map(|k| m.aux[s.corners[k] as usize].x * s.shares[k]).sum::<f32>();
            let (mut known, mut most, mut air, mut sprays, mut loose, mut apart) = (vec![false; m.idx.len()], 0f32, 0f32, 0, 0, 0f32);
            let hangs = &record[level];
            for g in hangs {
                known[g.faces.clone()].fill(true);
                most = most.max(flutter(&g.by));
                match g.on {
                    HangsOn::Spray(s) => { sprays += 1; apart = apart.max((sway(&s) - sway(&g.by)).abs()); most = most.max(flutter(&s)); air = air.max(s.at(&m.pos).distance(g.by.at(&m.pos))) }
                    HangsOn::Nothing => loose += 1,
                    HangsOn::Wood => {}
                }
            }
            let unknown = known.iter().filter(|k| !**k).count() / 3;
            let moving = m.idx.chunks_exact(3).filter(|f| !m.flutter.is_empty() && f.iter().any(|i| m.flutter[*i as usize] > 0.001)).count();
            println!("{name}: {} cards, {sprays} on a spray, {loose} on nothing, at most {:.1} mm from it, {:.3} mm of flutter where they hang, {moving} of {} triangles flutter, {unknown} unknown, sway {:.3} mm apart", hangs.len(), air * 1e3, most * 1e3, m.tris(), apart * 1e3);
            if apart > 1e-4 { bad.push(format!("{name}: a card sways {:.2} mm more or less than the one it hangs on", apart * 1e3)) }
            // A tenth of a millimetre: the shares of a corner next to nothing.
            if most > 1e-4 { bad.push(format!("{name}: {:.2} mm of flutter where a card hangs", most * 1e3)) }
            // How far the corner of each card sways that moves most, before and now.
            let tip = |g: &Hang| m.idx[g.faces.clone()].iter().map(|i| m.aux[*i as usize].x).fold(0.0, f32::max);
            // Follow each card down to the one it hangs on, until one hangs on wood.
            let mut card = vec![usize::MAX; m.pos.len()];
            for (k, g) in hangs.iter().enumerate() { m.idx[g.faces.clone()].iter().for_each(|i| card[*i as usize] = k) }
            let lost = (0..hangs.len()).filter(|&k| {
                let mut at = k;
                for _ in 0..hangs.len() {
                    match hangs[at].on { HangsOn::Spray(s) => at = card[s.corners[0] as usize], HangsOn::Wood => return false, HangsOn::Nothing => return true }
                }
                true
            }).count();
            let deep: Vec<usize> = (0..hangs.len()).map(|k| {
                let (mut at, mut n) = (k, 1);
                while let HangsOn::Spray(s) = hangs[at].on && n <= hangs.len() { (at, n) = (card[s.corners[0] as usize], n + 1) }
                n
            }).collect();
            let longest = deep.iter().copied().max().unwrap_or(0);
            let ends: Vec<&Hang> = hangs.iter().zip(&deep).filter(|d| *d.1 == longest).map(|d| d.0).collect();
            let mean = |of: &dyn Fn(&Hang) -> f32, v: &[&Hang]| v.iter().map(|g| of(g)).sum::<f32>() / v.len().max(1) as f32 * 1e3;
            let more = hangs.iter().map(|g| tip(g) - g.alone).fold(0.0, f32::max);
            println!("{name}: sway in full wind, mm. Longest strands, {} of {longest} sprays: tips before {:.1}, now {:.1}. Most of all cards: before {:.1}, now {:.1}. No tip gained more than {:.2}", ends.len(), mean(&|g| g.alone, &ends), mean(&|g| tip(g), &ends), hangs.iter().map(|g| g.alone).fold(0.0, f32::max) * 1e3, hangs.iter().map(tip).fold(0.0, f32::max) * 1e3, more * 1e3);
            // Trees stay calm: nothing sways further than before, but for what one can't see, half a pixel from one tree height away on 1080 lines.
            if more > h * 0.00038 { bad.push(format!("{name}: a tip sways {:.1} mm further than before", more * 1e3)) }
            if level < 2 && lost > 0 { bad.push(format!("{name}: {lost} cards lead to no wood")) }
            // Near by all wood is drawn, and wood holds a card from its middle line. So bark is never further away than the trunk is thick.
            if level == 0 {
                let far = hangs.iter().filter(|g| g.on == HangsOn::Wood).step_by(17).map(|g| { let q = g.by.at(&m.pos); Spot::nearest(&l.wood.pos, l.wood.idx.chunks_exact(3), q).unwrap().at(&l.wood.pos).distance(q) }).fold(0.0, f32::max);
                println!("{name}: a card on wood is at most {:.1} mm from bark, the trunk is {:.1} mm thick to its middle", far * 1e3, t.trunk * 1e3);
                if far > t.trunk { bad.push(format!("{name}: a card on wood is {:.1} mm from it", far * 1e3)) }
            }
            // Leafy beeches and birches grow in strands, so some of their cards hang on others.
            if level < 2 && leaves > 0.0 && matches!(kind, TreeKind::Beech | TreeKind::Birch) && sprays == 0 { bad.push(format!("{name}: no card hangs on another")) }
            // The last level has pictures of whole limbs, and may leave out what a spray hung on.
            if level < 2 && (unknown > 0 || loose > 0) { bad.push(format!("{name}: {unknown} triangles nobody wrote down, {loose} cards on nothing")) }
            if (leaves > 0.0) != (moving > 0) { bad.push(format!("{name}: {moving} triangles flutter")) }
            // A beech starts each spray on the bud before, and a birch near by on the knot before.
            if level == 0 && leaves > 0.0 && air > 0.002 { bad.push(format!("{name}: a spray starts {:.1} mm beside the one it hangs on", air * 1e3)) }
        }
        bad
    }).collect::<Vec<_>>()).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
