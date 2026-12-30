//! Decides what grows where. Species compete for each spot by water, light and footfall, and spread in clones.
use super::{CoverParams, Ground, Species};
use crate::rock::{Footprint, Outline};
use crate::util::*;
use glam::{Quat, Vec2, Vec3, Vec3Swizzles};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Layer {
    pub plant: CoverParams,
    /// 0 absent .. 1 covers everything it can.
    pub amount: f32,
}
impl Default for Layer {
    fn default() -> Self {
        Layer { plant: CoverParams::default(), amount: 0.5 }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Site {
    pub seed: u32,
    /// Radius to plant, in metres.
    pub radius: f32,
    /// Overall wetness and shade, 0..1.
    pub moisture: f32,
    pub shade: f32,
    /// Footfall wears the middle of paths bare.
    pub trample: f32,
    /// Bare share between plants.
    pub gaps: f32,
    /// Plant only inside this outline. Roots stay in; leaves at the rim lean out over the edge, where the light is.
    pub bed: Option<Bed>,
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bed {
    pub outline: Outline,
    /// Longest side in metres.
    pub size: f32,
}
impl Default for Site {
    fn default() -> Self {
        Site { seed: 1, radius: 3.0, moisture: 0.5, shade: 0.3, trample: 0.0, gaps: 0.15, bed: None }
    }
}
/// Solid things on the ground: position and reach by direction.
pub struct Obstacle {
    pub at: Vec2,
    reach: [f32; 64],
}
impl Obstacle {
    /// Traces where a mesh meets the ground.
    pub fn trace(at: Vec2, pts: impl Iterator<Item = Vec3>, below: f32) -> Obstacle {
        let mut reach = [0f32; 64];
        for p in pts.filter(|p| p.y < below) {
            let a = p.z.atan2(p.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 64.0;
            let r = &mut reach[a as usize % 64];
            *r = r.max(Vec2::new(p.x, p.z).length());
        }
        let copy = reach;
        for i in 0..64 {
            reach[i] = copy[i].max(copy[(i + 1) % 64].min(copy[(i + 63) % 64]));
        }
        Obstacle { at, reach }
    }
    /// Metres from the edge; negative inside.
    pub fn distance(&self, p: Vec2) -> f32 {
        let d = p - self.at;
        let a = d.y.atan2(d.x).rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU * 64.0;
        d.length() - self.reach[a as usize % 64]
    }
}
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Plant {
    pub layer: usize,
    pub variant: usize,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: f32,
}
/// Best moisture, best shade, tolerance of feet, clone size in metres, how many layers deep it packs.
fn habit(s: Species) -> (f32, f32, f32, f32, f32) {
    match s {
        Species::Lawn => (0.5, 0.2, 0.9, 1.2, 2.6),
        Species::Meadow => (0.5, 0.2, 0.4, 0.8, 2.0),
        Species::DryGrass => (0.25, 0.1, 0.4, 0.7, 1.5),
        Species::Fescue => (0.3, 0.2, 0.5, 0.5, 1.1),
        Species::Clover => (0.55, 0.2, 0.8, 0.45, 1.8),
        Species::Daisy => (0.5, 0.1, 0.9, 0.35, 0.5),
        Species::Dandelion => (0.5, 0.2, 0.6, 0.9, 0.25),
        Species::Plantain => (0.4, 0.2, 0.9, 0.6, 0.3),
        Species::StarMoss => (0.85, 0.7, 0.2, 0.30, 2.4),
        Species::FeatherMoss => (0.8, 0.7, 0.4, 0.45, 2.6),
        Species::Fern => (0.75, 0.9, 0.1, 0.9, 0.5),
        Species::Heather => (0.35, 0.1, 0.3, 0.6, 1.0),
        Species::LeafLitter => (0.5, 0.8, 1.0, 0.9, 2.4),
        Species::Twigs => (0.5, 0.8, 1.0, 0.9, 0.4),
        Species::Gravel => (0.5, 0.4, 1.0, 0.7, 2.5),
        Species::RoughGrass => (0.55, 0.3, 0.4, 0.7, 2.8),
        Species::Cranesbill => (0.5, 0.3, 0.7, 0.35, 1.3),
        Species::Oxtongue => (0.5, 0.2, 0.6, 0.8, 0.22),
        Species::Mushroom => (0.7, 0.8, 0.1, 0.5, 0.30),
        Species::Cones => (0.5, 0.8, 1.0, 0.8, 0.30),
        Species::Needles => (0.4, 0.8, 1.0, 0.9, 6.0),
    }
}
pub fn plant(site: &Site, layers: &[Layer], ground: &Ground, blocks: &[Obstacle]) -> Vec<Plant> {
    let mut rng = Rng::new(site.seed as u64 ^ 0xec0);
    let mut out = vec![];
    let bed = site.bed.as_ref().map(|b| Footprint::new(&b.outline, b.size));
    // A bed is planted as far as it reaches, whatever the radius says.
    let wide = site.bed.as_ref().map_or(site.radius, |b| b.size * 0.72);
    let fit = |l: usize, p: Vec2, h: f32| -> f32 {
        let s = layers[l].plant.species;
        let (wet, shade, feet, clone, _) = habit(s);
        // Water runs off stones and into dips, so soil beside a rock is wetter.
        let near = blocks.iter().map(|b| b.distance(p)).fold(9f32, f32::min);
        let m = site.moisture + 0.30 * (-near.max(0.0) * 7.0).exp() - h * 4.0;
        let path = site.trample * smoothstep(0.55, 0.0, (p.x * 0.4 + p.y + 0.5 * noise(Vec3::new(p.x, p.y, 0.0), site.seed)).abs());
        let patch = fbm(Vec3::new(p.x / clone, l as f32 * 9.7, p.y / clone), 3, 0.6, site.seed ^ (601 + l as u32));
        layers[l].amount * 1.6 - 0.9 * (m - wet).abs() - 0.6 * (site.shade - shade).abs() + 0.75 * patch - path * (1.4 - feet)
    };
    let turf = layers.iter().any(|l| l.amount > 0.3 && matches!(l.plant.species, Species::RoughGrass | Species::Lawn));
    for (l, lay) in layers.iter().enumerate() {
        let s = lay.plant.species;
        if lay.amount <= 0.0 {
            continue;
        }
        let loose = s.loose();
        let r = s.radius() * if loose { 1.0 } else { lay.plant.width.max(0.5).sqrt() };
        // Someone tends a bed: it is planted close, and gaps are filled.
        let count = (if bed.is_some() { 2.6 } else { 1.0 } * wide * wide / (r * r) * habit(s).4 * lay.amount.sqrt()) as usize;
        for _ in 0..count.min(60_000) {
            let p = rng.disc() * wide;
            let rim = bed.as_ref().map(|b| b.edge(p));
            if rim.is_some_and(|e| e.0 > -r * if loose { 0.3 } else { 0.15 }) {
                continue;
            }
            let h = ground.height(p.x, p.y);
            if blocks.iter().any(|b| b.distance(p) < if loose { 0.02 } else { -0.01 }) {
                continue;
            }
            // Solid things need room of their own.
            if matches!(s, Species::Mushroom | Species::Cones) && out.iter().any(|o: &Plant| matches!(layers[o.layer].plant.species, Species::Mushroom | Species::Cones) && o.pos.xz().distance(p) < 1.7 * r.max(layers[o.layer].plant.species.radius())) {
                continue;
            }
            let mine = fit(l, p, h);
            // The strongest neighbour takes most of the light. Mushrooms need none, and small weeds of turf live in between the grass.
            let rival = if loose || matches!(s, Species::Mushroom | Species::Cranesbill | Species::Oxtongue) { -9.0 } else { (0..layers.len()).filter(|k| *k != l && !layers[*k].plant.species.loose() && !matches!(layers[*k].plant.species, Species::Mushroom | Species::Cranesbill | Species::Oxtongue)).map(|k| fit(k, p, h)).fold(-9f32, f32::max) };
            let win = smoothstep(-0.35, 0.25, mine - rival) * smoothstep(site.gaps * 1.2 - 0.45, site.gaps * 1.2, mine);
            let win = if bed.is_some() { lerp(win, 1.0, 0.75 * lay.amount.min(1.0)) } else { win };
            if !rng.chance(win) {
                continue;
            }
            let n = ground.normal(p.x, p.y);
            let lean = if loose || matches!(s, Species::FeatherMoss | Species::StarMoss) { 1.0 } else { 0.35 };
            let mut up = Vec3::Y.lerp(n, lean).normalize();
            if let Some((d, out)) = rim
                && !loose
            {
                // Nothing shades the outside, so plants at the rim grow that way and spill over it.
                let out = Vec3::new(out.x, 0.0, out.y);
                up = (up + out * 0.75 * smoothstep(-2.2 * r, 0.0, d)).normalize();
            }
            let rot = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(rng.range(0.0, 6.283));
            // Cones came down last, so they lie on the litter. Leaves that fall on turf are held up by it.
            let h = if s == Species::Cones { h + 0.004 } else if s == Species::LeafLitter && turf { h + 0.026 } else { h };
            out.push(Plant { layer: l, variant: rng.int(lay.plant.variants.max(1) as usize), pos: Vec3::new(p.x, h, p.y), rot, scale: rng.log_normal(1.0, 0.13) * if bed.is_some() { 0.78 } else { 1.0 } * lerp(0.8, 1.05, win) * if loose { 1.0 } else { 1.0 + if s == Species::RoughGrass { 0.75 } else { 0.38 } * fbm(Vec3::new(p.x * 2.6, l as f32 * 3.3, p.y * 2.6), 3, 0.6, site.seed ^ 881) } });
        }
    }
    // Mushrooms push the litter aside as they come up, and cones roll it flat. Nothing pokes through them.
    let firm: Vec<Vec2> = out.iter().filter(|p| matches!(layers[p.layer].plant.species, Species::Mushroom | Species::Cones)).map(|p| p.pos.xz()).collect();
    for p in out.iter_mut().filter(|p| matches!(layers[p.layer].plant.species, Species::FeatherMoss | Species::StarMoss)) {
        // Moss stays low in the shade of a cap.
        if firm.iter().any(|q| q.distance(p.pos.xz()) < 0.095) {
            p.scale *= 0.5;
        }
    }
    // A flat rosette smothers what grows under it.
    let flat: Vec<Vec2> = out.iter().filter(|p| layers[p.layer].plant.species == Species::Oxtongue).map(|p| p.pos.xz()).collect();
    out.retain(|p| !matches!(layers[p.layer].plant.species, Species::RoughGrass | Species::Lawn | Species::Meadow) || flat.iter().all(|q| q.distance(p.pos.xz()) > 0.055 + 0.055 * unit(hash_u32(p.pos.x.to_bits()))));
    out.retain(|p| {
        let clear = match layers[p.layer].plant.species {
            Species::LeafLitter => 0.170,
            Species::Twigs => 0.135,
            Species::Needles => 0.062,
            Species::FeatherMoss | Species::StarMoss => 0.026,
            _ => return true,
        };
        let near = firm.iter().map(|q| q.distance(p.pos.xz())).fold(9f32, f32::min);
        near > clear * (0.85 + 0.3 * unit(hash_u32(p.pos.x.to_bits() ^ p.pos.z.to_bits())))
    });
    out
}

/// Plants that cling to a form, such as a rock. `spots` are places on its skin with their outward directions, from
/// `RockAsset::spots`; ask for about `spot_area` each. Shoots leave the skin at a right angle and then turn to the light.
pub fn dress(site: &Site, layers: &[Layer], spots: &[(Vec3, Vec3)]) -> Vec<Plant> {
    let mut rng = Rng::new(site.seed as u64 ^ 0xd4e55);
    let mut out = vec![];
    let all: f32 = layers.iter().map(|l| l.amount).sum::<f32>().max(1e-3);
    for (p, n) in spots {
        // Each kind holds its own patches.
        let best = (0..layers.len())
            .map(|l| (l, layers[l].amount / all + 0.55 * fbm(*p / habit(layers[l].plant.species).3 * 2.2 + Vec3::splat(l as f32 * 9.7), 3, 0.6, site.seed ^ (701 + l as u32))))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        let Some((l, _)) = best else { break };
        // Undersides stay dark and thin. Gaps open in patches, not evenly.
        let light = smoothstep(-0.95, 0.1, n.y);
        let bare = site.gaps + 0.5 * fbm(*p * 5.0, 3, 0.6, site.seed ^ 711);
        if layers[l].amount <= 0.0 || !rng.chance(light * (0.35 + 0.65 * layers[l].amount) * smoothstep(0.75, 0.15, bare)) {
            continue;
        }
        let s = layers[l].plant.species;
        let flat = matches!(s, Species::FeatherMoss | Species::StarMoss);
        let up = (*n + Vec3::Y * if flat { 0.1 } else { 0.55 }).normalize_or(*n);
        let rot = Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(rng.range(0.0, 6.283));
        out.push(Plant { layer: l, variant: rng.int(layers[l].plant.variants.max(1) as usize), pos: *p - *n * s.radius() * 0.06, rot, scale: rng.log_normal(if flat { 1.15 } else { 0.85 }, 0.16) });
    }
    out
}
/// Strews the single leaves or needles of a heap over `spots`, each flat on its own spot, until `most` triangles are spent.
/// All of it is one mesh for the cover's material. This makes a thin, even mat where whole heaps would lie as separate discs.
pub fn strew(cover: &super::CoverAsset, level: usize, spots: &[(Vec3, Vec3)], most: usize, seed: u32) -> crate::MeshData {
    let pieces: Vec<crate::MeshData> = cover.variants.iter().flat_map(|v| loose_pieces(&v[level.min(super::LEVELS - 1)])).collect();
    let mut out = crate::MeshData::default();
    let mut rng = Rng::new(seed as u64 ^ 0x57e3);
    if pieces.is_empty() { return out }
    for (p, n) in spots {
        let piece = &pieces[rng.int(pieces.len())];
        let rot = Quat::from_rotation_arc(Vec3::Y, *n) * Quat::from_rotation_y(rng.range(0.0, 6.283));
        // Some lie on others.
        let lift = rng.range(0.0005, 0.004);
        if out.tris() + piece.tris() > most { break }
        out.append(piece, |q| *p + rot * (q + Vec3::Y * lift), |d| rot * d);
    }
    out
}
/// Every piece that hangs together, moved to the middle and down to the ground.
fn loose_pieces(m: &crate::MeshData) -> Vec<crate::MeshData> {
    fn first(of: &mut [u32], mut i: u32) -> u32 {
        while of[i as usize] != i {
            of[i as usize] = of[of[i as usize] as usize];
            i = of[i as usize];
        }
        i
    }
    let mut of: Vec<u32> = (0..m.pos.len() as u32).collect();
    for t in m.idx.chunks_exact(3) {
        let a = first(&mut of, t[0]);
        for k in &t[1..] {
            let b = first(&mut of, *k);
            of[b as usize] = a;
        }
    }
    let mut out: Vec<crate::MeshData> = vec![];
    let mut piece = vec![u32::MAX; m.pos.len()];
    let mut new = vec![u32::MAX; m.pos.len()];
    for t in m.idx.chunks_exact(3) {
        let a = first(&mut of, t[0]) as usize;
        if piece[a] == u32::MAX {
            piece[a] = out.len() as u32;
            out.push(Default::default());
        }
        let o = &mut out[piece[a] as usize];
        for k in t.iter().map(|k| *k as usize) {
            if new[k] == u32::MAX { new[k] = o.push(m.pos[k], m.nrm[k], m.uv[k], m.tan[k], m.aux.get(k).copied().unwrap_or(Vec2::Y)) }
            o.idx.push(new[k]);
        }
    }
    for o in &mut out {
        let (low, high) = o.bounds();
        // A curled piece would stand on one corner and seem to float. So its lowest third goes down to the ground.
        let mut heights: Vec<f32> = o.pos.iter().map(|p| p.y).collect();
        heights.sort_unstable_by(f32::total_cmp);
        let middle = Vec3::new((low.x + high.x) * 0.5, heights[heights.len() / 3], (low.z + high.z) * 0.5);
        o.pos.iter_mut().for_each(|p| *p -= middle);
    }
    out
}
/// Square metres that one plant of this mix covers, for `RockAsset::spots`.
pub fn spot_area(layers: &[Layer]) -> f32 {
    let r = layers.iter().filter(|l| l.amount > 0.0).map(|l| l.plant.species.radius()).fold(f32::MAX, f32::min);
    if r == f32::MAX { 1.0 } else { (r * r * if layers.iter().all(|l| matches!(l.plant.species, Species::FeatherMoss | Species::StarMoss)) { 2.6 } else { 1.15 }).max(1.5e-4) }
}

/// Share of the plants a carpet tile keeps at each distance, and the metres where the next one takes over.
pub const CARPET_SHARE: [f32; 3] = [1.0, 0.24, 0.06];
pub const CARPET_METRES: [f32; 2] = [4.5, 11.0];

/// Triangles that one square metre of carpet may cost per kind. Moss would take millions.
const CARPET_BUDGET: f32 = 350_000.0;
/// One repeating tile of thin, light plants for the distance, in three thicknesses. `[layer][level]`
pub fn carpet(site: &Site, layers: &[Layer], covers: &[std::sync::Arc<super::CoverAsset>], ground: &Ground) -> Vec<[crate::MeshData; 3]> {
    carpet_within(site, layers, covers, ground, &[])
}
/// Mushrooms and cones have a shape that must not be stretched.
pub fn keeps_shape(s: Species) -> bool { matches!(s, Species::Mushroom | Species::Cones) }
/// The same with a hard limit, for renderers without levels of detail: at most this many triangles, `[layer][level]`. Whole plants go, and
/// those that stay spread out to cover for them, but for what `keeps_shape`. A layer without a limit keeps all.
pub fn carpet_within(site: &Site, layers: &[Layer], covers: &[std::sync::Arc<super::CoverAsset>], ground: &Ground, most: &[[usize; 3]]) -> Vec<[crate::MeshData; 3]> {
    if site.bed.is_some() {
        // A bed ends at its edge. Nothing of it grows in the distance.
        return vec![Default::default(); layers.len()];
    }
    let half = ground.params.size * 0.5;
    let wide = Site { radius: half * 1.42, seed: site.seed ^ 77, ..site.clone() };
    let mut out = vec![<[crate::MeshData; 3]>::default(); layers.len()];
    let plants: Vec<_> = plant(&wide, layers, ground, &[]).into_iter().enumerate().filter(|(_, p)| p.pos.x.abs() <= half && p.pos.z.abs() <= half).collect();
    let mut cost = vec![0f32; layers.len()];
    for (_, p) in &plants {
        let v = &covers[p.layer].variants;
        cost[p.layer] += v[p.variant % v.len()][super::LEVELS - 1].tris() as f32;
    }
    let keep: Vec<f32> = cost.iter().map(|c| (CARPET_BUDGET * 4.0 * half * half / c.max(1.0)).min(1.0)).collect();
    let chance = |i: usize| unit(hash_u32(i as u32 ^ 0xca4));
    let of = |p: &Plant| { let v = &covers[p.layer].variants; &v[p.variant % v.len()][super::LEVELS - 1] };
    // For each layer and level: the share that says how far plants spread, and what is left out for the limit.
    let mut plan: Vec<[(f32, Vec<bool>); 3]> = keep.iter().map(|k| CARPET_SHARE.map(|s| (s.min(*k), vec![]))).collect();
    for (k, most) in most.iter().enumerate().take(layers.len()) {
        for (level, most) in most.iter().enumerate() {
            let (share, gone) = &mut plan[k][level];
            let mut mine: Vec<_> = plants.iter().enumerate().filter(|(_, (i, p))| p.layer == k && chance(*i) < *share).map(|(at, (i, p))| (at, chance(*i), of(p).tris())).collect();
            let all: usize = mine.iter().map(|m| m.2).sum();
            if all <= *most { continue }
            mine.sort_by(|a, b| a.1.total_cmp(&b.1));
            let mut left = *most;
            *gone = vec![false; plants.len()];
            for (at, _, n) in mine { if n <= left { left -= n } else { gone[at] = true } }
            *share *= (*most - left) as f32 / all as f32;
        }
    }
    let shares = CARPET_SHARE.map(|s| keep.iter().map(|k| s.min(*k)).collect::<Vec<_>>());
    for (at, (i, p)) in plants.iter().enumerate() {
        let m = of(p);
        for (level, tile) in out[p.layer].iter_mut().enumerate() {
            let (share, gone) = &plan[p.layer][level];
            // The same plants stay at every level, and spread out to cover for the lost ones.
            if chance(*i) < shares[level][p.layer] && !gone.get(at).copied().unwrap_or(false) {
                // A mushroom stretched wide is a plate, so solid things only grow fewer.
                let w = if keeps_shape(layers[p.layer].plant.species) { 1.0 } else { share.powf(-0.42).min(3.6) };
                let s = Vec3::new(w, 1.0, w) * p.scale;
                tile.append(m, |v| p.rot * (v * s) + p.pos, |v| p.rot * v);
            }
        }
    }
    out
}
/// Fits a patch into a budget: at most this many triangles for each 100 square metres, on average. It takes one level of detail for
/// all plants, the finest that fits. If even the lightest is too dear, some plants go and the others grow to cover for them.
/// Returns the plants that stay and the level to draw them with.
pub fn afford(plants: Vec<Plant>, covers: &[std::sync::Arc<super::CoverAsset>], area: f32, per_100m2: f32) -> (Vec<Plant>, usize) {
    let most = per_100m2 * area / 100.0;
    let cost = |l: usize| plants.iter().map(|p| { let v = &covers[p.layer].variants; v[p.variant % v.len()][l].tris() as f32 }).sum::<f32>();
    if let Some(l) = (0..super::LEVELS).find(|l| cost(*l) <= most) {
        return (plants, l);
    }
    let last = super::LEVELS - 1;
    let share = most / cost(last).max(1.0);
    let grow = share.powf(-0.30).min(1.8);
    let kept = plants.into_iter().enumerate().filter(|(i, _)| unit(hash_u32(*i as u32 ^ 0xb0d6)) < share * 0.97).map(|(_, mut p)| { p.scale *= grow; p }).collect();
    (kept, last)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A lawn with mushrooms, for a renderer that needs a hard limit. Caps keep their stems: a plant stays whole or goes whole.
    #[test]
    fn a_carpet_within_a_limit_keeps_whole_plants() {
        let layers = [Species::Lawn, Species::Mushroom].map(|species| Layer { amount: 1.0, plant: CoverParams { species, variants: 1, texture_size: 64, ..Default::default() } });
        let covers: Vec<_> = layers.iter().map(|l| std::sync::Arc::new(super::super::generate_cover(&l.plant))).collect();
        let ground = super::super::generate_ground(&super::super::GroundParams { texture_size: 64, mesh_cells: 8, ..Default::default() });
        let site = Site { radius: 0.5, ..Default::default() };
        let full = carpet(&site, &layers, &covers, &ground);
        let one: Vec<usize> = covers.iter().map(|c| c.variants[0][super::super::LEVELS - 1].tris()).collect();
        let n: Vec<usize> = full.iter().zip(&one).map(|(f, one)| f[0].tris() / one).collect();
        assert!(n[0] > 20 && n[1] >= 3, "{n:?} plants say nothing");
        let same = |a: &crate::MeshData, b: &crate::MeshData| a.pos == b.pos && a.idx == b.idx && a.nrm == b.nrm && a.uv == b.uv;
        let loose = carpet_within(&site, &layers, &covers, &ground, &full.iter().map(|f| f.each_ref().map(|m| m.tris())).collect::<Vec<_>>());
        assert!(full.iter().flatten().zip(loose.iter().flatten()).all(|(a, b)| same(a, b)), "a limit that nothing meets changes nothing");
        let most = [[full[0][0].tris() / 4 + 1; 3], [one[1] * 2 + 1; 3]];
        let few = carpet_within(&site, &layers, &covers, &ground, &most);
        for k in 0..2 {
            for l in 0..3 { assert!(few[k][l].tris() <= most[k][l] && few[k][l].tris() % one[k] == 0, "layer {k}, level {l}: {} triangles", few[k][l].tris()) }
            assert!(few[k][0].tris() + one[k] > most[k][0], "layer {k} leaves room unused");
        }
        // Every mushroom that stays is one of the old ones, point for point. Grass stands where it stood, but wider.
        let plants = |m: &crate::MeshData, n: usize| m.pos.chunks_exact(m.pos.len() / (m.tris() / n)).map(<[Vec3]>::to_vec).collect::<Vec<_>>();
        let old = plants(&full[1][0], one[1]);
        assert!(plants(&few[1][0], one[1]).iter().all(|p| old.contains(p)), "a mushroom changed its shape");
        let wide = |p: &[Vec3]| { let (a, b) = p.iter().fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(a, b), v| (a.min(*v), b.max(*v))); (b - a).x.hypot((b - a).z) };
        let mean = |m: &crate::MeshData| { let p = plants(m, one[0]); p.iter().map(|p| wide(p)).sum::<f32>() / p.len() as f32 };
        assert!(mean(&few[0][0]) > mean(&full[0][0]) * 1.5, "grass does not cover for what is gone");
    }
    /// Single needles keep within the triangles they may cost, use them up, and stay near their spots.
    #[test]
    fn needles_strew_as_a_mat() {
        let cover = super::super::generate_cover(&CoverParams { species: Species::Needles, variants: 1, texture_size: 256, ..Default::default() });
        let spots: Vec<(Vec3, Vec3)> = (0..900).map(|i| (Vec3::new((i % 30) as f32, 0.0, (i / 30) as f32), Vec3::Y)).collect();
        let m = strew(&cover, 3, &spots, 2300, 1);
        assert!((2280..=2300).contains(&m.tris()), "{} triangles", m.tris());
        assert!(m.pos.iter().all(|p| (-0.01..0.03).contains(&p.y) && (p.x - p.x.round()).hypot(p.z - p.z.round()) < 0.08));
        assert_eq!(m.pos, strew(&cover, 3, &spots, 2300, 1).pos);
        assert_eq!(strew(&cover, 3, &[], 2300, 1).tris(), 0);
    }
    /// On a bank every piece lies flat on it.
    #[test]
    fn strewn_pieces_lie_flat() {
        let n = Vec3::new(0.5, 1.0, 0.0).normalize();
        let cover = super::super::generate_cover(&CoverParams { species: Species::Needles, variants: 1, texture_size: 256, ..Default::default() });
        let spots: Vec<(Vec3, Vec3)> = (0..50).map(|i| { let z = i as f32 * 0.1; (Vec3::new(0.0, 0.0, z), n) }).collect();
        let m = strew(&cover, 3, &spots, 2300, 1);
        assert!(m.tris() > 50 && m.pos.iter().all(|p| (-0.01..0.03).contains(&p.dot(n))));
    }
    /// A curled leaf rests on its lowest third, not on one corner, and does not vanish in the ground.
    #[test]
    fn loose_pieces_rest_on_the_ground() {
        for (species, tree, level) in [(Species::LeafLitter, Some(super::super::Tree::Oak), 2), (Species::LeafLitter, Some(super::super::Tree::Beech), 2), (Species::Needles, None, 3)] {
            let cover = super::super::generate_cover(&CoverParams { species, tree, variants: 2, texture_size: 256, ..Default::default() });
            let pieces: Vec<crate::MeshData> = cover.variants.iter().flat_map(|v| loose_pieces(&v[level])).collect();
            assert!(pieces.len() > 10);
            let (mut sunk, mut top) = (0.0f32, 0.0f32);
            for m in &pieces {
                let n = m.pos.iter().filter(|p| p.y <= 0.0).count() * 3;
                assert!(n >= m.pos.len() && m.pos.iter().any(|p| p.y >= 0.0), "{species:?}: {n} of {}", m.pos.len() * 3);
                sunk = sunk.min(m.bounds().0.y);
                top = top.max(m.bounds().1.y);
            }
            println!("{species:?} {tree:?}: {} pieces, deepest {:.1} mm, highest {:.1} mm", pieces.len(), sunk * 1e3, top * 1e3);
        }
    }
    /// Who dresses a rock with litter, moss and plants today finds each piece where it was before the earth came. The numbers are from main fdc8533.
    #[test]
    fn dressed_places_stay_as_they_were() {
        let layers = [Species::LeafLitter, Species::Fern, Species::FeatherMoss, Species::Needles, Species::Gravel].map(|species| Layer { plant: CoverParams { species, ..Default::default() }, amount: 0.6 });
        let spots: Vec<(Vec3, Vec3)> = (0..300).map(|i| { let a = i as f32 * 0.7; (Vec3::new(a.sin() * 2.0, (i % 7) as f32 * 0.1, a.cos() * 2.0), Vec3::new(a.sin(), 0.8, a.cos()).normalize()) }).collect();
        let plants = dress(&Site { seed: 5, gaps: 0.1, ..Default::default() }, &layers, &spots);
        let sum = |f: &dyn Fn(&Plant) -> f32| plants.iter().map(|p| f(p) as f64).sum::<f64>();
        let found = [plants.len() as f64, plants.iter().map(|p| p.layer * 10 + p.variant).sum::<usize>() as f64, sum(&|p| p.pos.dot(Vec3::new(1.0, 2.0, 3.0))), sum(&|p| (p.rot * Vec3::Y).dot(Vec3::new(3.0, 1.0, 2.0))), sum(&|p| (p.rot * Vec3::X).y), sum(&|p| p.scale)];
        let main = [209.0, 4940.0, 140.778010, 178.923162, 0.907685, 192.187104];
        assert!(found.iter().zip(main).all(|(a, b): (&f64, f64)| (a - b).abs() < 1e-3 * b.abs().max(1.0)), "{found:?}");
    }
}
