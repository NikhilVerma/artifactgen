//! Where each leaf card of a tree hangs. The code that grows a card knows it and writes it down here, so nothing later has to guess.
//! A tree needs the record only until it is finished. `tree_and_hangs` hands it out, to check a tree.
use super::foliage::SIDE;
use super::{TreeAsset, TreeParams};
use crate::MeshData;
use glam::{Vec2, Vec3};
use std::ops::{Deref, DerefMut, Range};

/// A place on a triangle of the leaf mesh: its corners, and the share of each. A share is below 0 where the air round a twig was cut off, and the
/// place with it. It still moves with the card.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub corners: [u32; 3],
    pub shares: [f32; 3],
}
impl Spot {
    pub fn at(&self, pos: &[Vec3]) -> Vec3 { (0..3).map(|k| pos[self.corners[k] as usize] * self.shares[k]).sum() }
    /// The place nearest to `q` on some triangles of a mesh.
    pub fn nearest<'a>(pos: &[Vec3], faces: impl IntoIterator<Item = &'a [u32]>, q: Vec3) -> Option<Spot> {
        let mut best: Option<(f32, Spot)> = None;
        for f in faces {
            let corners = [f[0], f[1], f[2]];
            let s = Spot { corners, shares: shares(corners.map(|i| pos[i as usize]), q) };
            let d = s.at(pos).distance_squared(q);
            if best.is_none_or(|b| d < b.0) { best = Some((d, s)) }
        }
        best.map(|b| b.1)
    }
    /// The same place in the plane of a flat card, also beside it.
    fn over<'a>(pos: &[Vec3], faces: impl IntoIterator<Item = &'a [u32]>, q: Vec3) -> Option<Spot> {
        faces.into_iter().filter_map(|f| {
            let corners = [f[0], f[1], f[2]];
            let v = corners.map(|i| pos[i as usize]);
            let (e, f, d) = (v[1] - v[0], v[2] - v[0], q - v[0]);
            let n = e.cross(f);
            let (x, y) = (d.cross(f).dot(n) / n.length_squared(), e.cross(d).dot(n) / n.length_squared());
            (x + y).is_finite().then_some(Spot { corners, shares: [1.0 - x - y, x, y] })
        }).max_by(|a, b| { let least = |s: &Spot| s.shares.into_iter().fold(f32::MAX, f32::min); least(a).total_cmp(&least(b)) })
    }
}
/// Shares of the corners at the place of a triangle nearest to `q`.
fn shares(v: [Vec3; 3], q: Vec3) -> [f32; 3] {
    let (e, f, d) = (v[1] - v[0], v[2] - v[0], q - v[0]);
    let (ee, ef, ff, de, df) = (e.dot(e), e.dot(f), f.dot(f), d.dot(e), d.dot(f));
    let det = ee * ff - ef * ef;
    if det > 1e-14 {
        let (x, y) = ((ff * de - ef * df) / det, (ee * df - ef * de) / det);
        if x >= 0.0 && y >= 0.0 && x + y <= 1.0 { return [1.0 - x - y, x, y] }
    }
    let side = |i: usize| {
        let j = (i + 1) % 3;
        let l = v[j] - v[i];
        let t = ((q - v[i]).dot(l) / l.length_squared().max(1e-14)).clamp(0.0, 1.0);
        let mut s = [0.0; 3];
        (s[i], s[j]) = (1.0 - t, t);
        (s, (v[i] + l * t).distance_squared(q))
    };
    [side(0), side(1), side(2)].into_iter().min_by(|a, b| a.1.total_cmp(&b.1)).unwrap().0
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HangsOn {
    /// A branch. A far level may not draw it.
    Wood,
    /// This place on another card.
    Spray(Spot),
    /// A card that this level leaves out.
    Nothing,
}
/// How one card hangs on its tree.
#[derive(Clone, Debug)]
pub struct Hang {
    /// Its part of the mesh's `idx`.
    pub faces: Range<usize>,
    /// The place it hangs by. That is not always its foot: some cards of a far level start further back.
    pub by: Spot,
    pub on: HangsOn,
    /// How far the corner that moves most would sway if each card swayed for itself, in metres of full wind, before any cut.
    pub alone: f32,
}
/// A mesh of leaf cards that remembers how they hang.
#[derive(Clone, Default)]
pub(super) struct HungCards {
    pub mesh: MeshData,
    pub hangs: Vec<Hang>,
}
impl Deref for HungCards {
    type Target = MeshData;
    fn deref(&self) -> &MeshData { &self.mesh }
}
impl DerefMut for HungCards {
    fn deref_mut(&mut self) -> &mut MeshData { &mut self.mesh }
}
impl HungCards {
    /// The card in `faces` hangs by its place nearest to `q`, on wood or on the card in `on`.
    pub fn hang(&mut self, faces: Range<usize>, q: Vec3, on: Option<Range<usize>>) {
        let place = |f: Range<usize>| Spot::nearest(&self.mesh.pos, self.mesh.idx[f].chunks_exact(3), q);
        let Some(by) = place(faces.clone()) else { return };
        let on = on.map_or(HangsOn::Wood, |f| place(f).map_or(HangsOn::Nothing, HangsOn::Spray));
        self.hangs.push(Hang { faces, by, on, alone: 0.0 })
    }
    /// The same for a card whose support is not in this mesh.
    pub fn loose(&mut self, faces: Range<usize>, q: Vec3) {
        self.hang(faces, q, None);
        if let Some(h) = self.hangs.last_mut() { h.on = HangsOn::Nothing }
    }
}
/// Gives every card the sway of what it hangs on, at the very place where it hangs. Else it slips off in the wind.
/// Only the last spray of a strand sways further towards its tip than the tree does there. One that carries others sways as the tree, or that would add up
/// along the strand. `give` is the sway of the tree at a place.
pub(super) fn settle(m: &mut MeshData, hangs: &mut [Hang], give: &dyn Fn(Vec3) -> f32) {
    let mut card = vec![usize::MAX; m.pos.len()];
    for (k, h) in hangs.iter().enumerate() { for i in &m.idx[h.faces.clone()] { card[*i as usize] = k } }
    for h in hangs.iter_mut() { h.alone = m.idx[h.faces.clone()].iter().map(|i| m.aux[*i as usize].x).fold(0.0, f32::max) }
    for s in hangs.iter().filter_map(|h| if let HangsOn::Spray(s) = h.on { Some(s) } else { None }) {
        let k = card[s.corners[0] as usize];
        if k < hangs.len() { for i in &m.idx[hangs[k].faces.clone()] { m.aux[*i as usize].x = give(m.pos[*i as usize]).clamp(0.0, 0.99) } }
    }
    let sway = |m: &MeshData, s: &Spot| (0..3).map(|k| m.aux[s.corners[k] as usize].x * s.shares[k]).sum::<f32>();
    let mut done = vec![false; hangs.len()];
    for k in 0..hangs.len() {
        // What it hangs on comes first, down to the wood.
        let mut path = vec![k];
        while let Some(&at) = path.last() {
            let on = if let HangsOn::Spray(s) = hangs[at].on { Some(card[s.corners[0] as usize]) } else { None };
            match on { Some(j) if j < done.len() && !done[j] && !path.contains(&j) => path.push(j), _ => break }
        }
        while let Some(at) = path.pop() {
            if std::mem::replace(&mut done[at], true) { continue }
            let h = &hangs[at];
            let want = match h.on { HangsOn::Wood => give(h.by.at(&m.pos)), HangsOn::Spray(s) => sway(m, &s), HangsOn::Nothing => continue };
            let more = want - sway(m, &h.by);
            let mut corners: Vec<usize> = m.idx[h.faces.clone()].iter().map(|i| *i as usize).collect();
            corners.sort_unstable();
            corners.dedup();
            // Trees stay calm: no corner sways further than on its own, or than the place it hangs on if that is more. So the card bends less, round that place.
            let most = corners.iter().map(|i| m.aux[*i].x + more).fold(0.0, f32::max);
            let bend = if most > h.alone.max(want) { (h.alone.max(want) - want) / (most - want) } else { 1.0 };
            let new = |x: f32| want + (x + more - want) * bend;
            // Where that leaves the range of the number, the whole card sways as the place it hangs on.
            let fits = corners.iter().all(|i| (0.0..=0.99).contains(&new(m.aux[*i].x)));
            for i in corners { m.aux[i].x = if fits { new(m.aux[i].x) } else { want.clamp(0.0, 0.99) } }
        }
    }
}
/// Flat cards were cut in their planes, and `before` are the old places of their corners. Each card still hangs where it hung.
pub(super) fn follow(m: &MeshData, before: &[Vec3], hangs: &mut [Hang]) {
    let mut faces = vec![0..0; before.len()];
    for h in hangs.iter() { for i in &m.idx[h.faces.clone()] { faces[*i as usize] = h.faces.clone() } }
    for h in hangs {
        let now = |s: Spot| Spot::over(&m.pos, m.idx[faces[s.corners[0] as usize].clone()].chunks_exact(3), s.at(before)).unwrap_or(s);
        h.by = now(h.by);
        if let HangsOn::Spray(s) = h.on { h.on = HangsOn::Spray(now(s)) }
    }
}
/// The tree of `generate_tree`, and for each level how its leaf cards hang. This is for tests.
pub fn tree_and_hangs(p: &TreeParams) -> (TreeAsset, [Vec<Hang>; 3]) {
    let mut hangs = Default::default();
    (super::grow::grow_tree(p, true, Some(&mut hangs)), hangs)
}
/// How far up its picture a corner is, 0 at the foot and 1 at the top. The other way round than `foliage::slot`.
fn height(uv: Vec2) -> f32 { ((0.985 - (uv.y * SIDE as f32).fract()) / 0.97).clamp(0.0, 1.0) }
/// Fills `MeshData::flutter`: 0 at the foot of a spray and `much` metres at its top. Where a card hangs, and where another one hangs on it, all three
/// corners stay still, so the two places never part. A card that nobody wrote down stays still too.
pub(super) fn flutter(m: &mut MeshData, hangs: &[Hang], much: f32) {
    let mut out = vec![0.0; m.pos.len()];
    for i in hangs.iter().flat_map(|h| &m.idx[h.faces.clone()]) { out[*i as usize] = much * height(m.uv[*i as usize]) }
    for h in hangs {
        let on = if let HangsOn::Spray(s) = h.on { Some(s) } else { None };
        for s in [Some(h.by), on].into_iter().flatten() {
            for (i, share) in s.corners.into_iter().zip(s.shares) { if share > 1e-3 { out[i as usize] = 0.0 } }
        }
    }
    m.flutter = out;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tree::card;

    /// Three cards that hang on one another half way up, so only the last one bends more than the tree, written down in the wrong
    /// order and each with a sway that fits nothing. One near the soil that hangs by its middle, and one high up that starts further back than it hangs: its tip must not gain.
    #[test]
    fn a_card_sways_as_what_it_hangs_on() {
        let mut c = HungCards::default();
        let mut faces = vec![];
        for (y, x, sway) in [(1.0, 0.0, [0.05, 0.18]), (1.5, 0.0, [0.08, 0.33]), (2.0, 0.0, [0.12, 0.4]), (-0.4, 5.0, [0.1, 0.2]), (2.6, 9.0, [0.2, 0.35])] {
            let from = c.idx.len();
            card(&mut c, Vec3::new(x, y, 0.0), Vec3::Y, Vec3::Z, Vec2::new(0.6, 1.0), 5, 0.0, 1, Vec3::ZERO, sway, 0.8);
            faces.push(from..c.idx.len());
        }
        c.hang(faces[2].clone(), Vec3::Y * 2.0, Some(faces[1].clone()));
        c.hang(faces[1].clone(), Vec3::Y * 1.5, Some(faces[0].clone()));
        c.hang(faces[0].clone(), Vec3::Y, None);
        c.hang(faces[3].clone(), Vec3::X * 5.0, None);
        c.hang(faces[4].clone(), Vec3::new(9.0, 3.0, 0.0), None);
        let HungCards { mut mesh, mut hangs } = c;
        settle(&mut mesh, &mut hangs, &|q| q.y.max(0.0) * 0.1);
        // The first may not sway further than its old 0.18, the second bends as the tree and starts 0.01 lower with it, and the last keeps its old tip.
        for (k, (low, high)) in [(0.1, 0.18), (0.14, 0.24), (0.19, 0.4)].into_iter().enumerate() {
            let v = &mesh.aux[k * 4..k * 4 + 4];
            assert!([(0, low), (1, low), (2, high), (3, high)].iter().all(|(i, want)| (v[*i].x - want).abs() < 1e-5), "card {k}: {v:?}, not {low} and {high}");
        }
        assert!((hangs[0].alone - 0.4).abs() < 1e-5, "{}", hangs[0].alone);
        assert!(mesh.aux[12..16].iter().all(|a| a.x == 0.0), "no room below 0, so the whole card stands still: {:?}", &mesh.aux[12..16]);
        let (low, high) = (mesh.aux[16].x, mesh.aux[18].x);
        assert!((high - 0.35).abs() < 1e-5 && (low + (high - low) * 0.4 - 0.3).abs() < 1e-5, "{low} {high}");
    }
    /// Upright cards of 1 m: a free one, one that carries, the one on it, and one that hangs by a place 28 percent up.
    #[test]
    fn what_hangs_and_what_carries_stays_still() {
        let mut c = HungCards::default();
        let mut faces = vec![];
        for (foot, front) in [(Vec3::ZERO, Vec3::Z), (Vec3::X * 5.0, Vec3::Z), (Vec3::new(5.0, 0.75, 0.0), Vec3::X), (Vec3::X * 9.0, Vec3::Z)] {
            let from = c.idx.len();
            card(&mut c, foot, Vec3::Y, front, Vec2::new(0.6, 1.0), 5, 0.0, 1, Vec3::ZERO, [0.3, 0.3], 0.8);
            faces.push(from..c.idx.len());
        }
        c.hang(faces[0].clone(), Vec3::ZERO, None);
        c.hang(faces[1].clone(), Vec3::X * 5.0, None);
        c.hang(faces[2].clone(), Vec3::new(5.0, 0.75, 0.0), Some(faces[1].clone()));
        c.hang(faces[3].clone(), Vec3::new(9.0, 0.28, 0.0), None);
        let HungCards { mut mesh, hangs } = c;
        let aux = mesh.aux.clone();
        flutter(&mut mesh, &hangs, 0.03);
        let f = |k: usize| &mesh.flutter[k * 4..k * 4 + 4];
        assert!(f(0)[..2] == [0.0; 2] && f(0)[2..].iter().all(|v| (v - 0.03).abs() < 1e-4), "{:?}", f(0));
        assert_eq!(f(1), [0.0; 4]);
        assert!(f(2)[..2] == [0.0; 2] && f(2)[2] > 0.029 && f(2)[3] > 0.029);
        let at = |s: &Spot| (0..3).map(|k| mesh.flutter[s.corners[k] as usize] * s.shares[k]).sum::<f32>();
        for h in &hangs {
            assert!(at(&h.by) < 1e-6);
            if let HangsOn::Spray(s) = &h.on { assert!(at(s) < 1e-6 && s.at(&mesh.pos).distance(h.by.at(&mesh.pos)) < 1e-5) }
        }
        assert!((hangs[3].by.at(&mesh.pos).y - 0.28).abs() < 1e-5 && f(3).iter().any(|v| *v > 0.029), "{:?}", f(3));
        assert_eq!(mesh.aux, aux);
    }
}
