//! Plain mesh and texture containers. Nothing here knows about Bevy.
use glam::{Vec2, Vec3, Vec4};

#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
#[derive(Default, Clone)]
pub struct MeshData {
    pub pos: Vec<Vec3>,
    pub nrm: Vec<Vec3>,
    pub uv: Vec<Vec2>,
    /// xyz tangent, w handedness.
    pub tan: Vec<Vec4>,
    /// x: the fraction is how far the vertex moves in full wind, in metres. The whole part names the stem or blade it belongs to
    /// (0..64), so that all of it moves as one. y: sky visibility 0..1. Empty for rocks.
    pub aux: Vec<Vec2>,
    /// How much of the ground's light reaches each vertex, 0..1: past the plant's own leaves, from ground that the plant itself keeps darker. Only trees have it. `aux.y` is then the upper half.
    pub below: Vec<f32>,
    /// How far each vertex flutters in full wind on top of `aux.x`, in metres. Only the leaves of trees have it. It is 0 where a spray hangs and
    /// where another one hangs on it, see `tree::hang`. Leave it out and the leaves only sway.
    pub flutter: Vec<f32>,
    pub idx: Vec<u32>,
}
impl MeshData {
    /// Turns every triangle to face the way its normals point, and says how many were wrong.
    /// Renderers light a triangle seen from behind with its normal reversed, so a wrong one is lit from the wrong side.
    pub fn face_normals(&mut self) -> usize {
        let mut wrong = 0;
        for t in self.idx.chunks_exact_mut(3) {
            let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
            if (self.pos[b] - self.pos[a]).cross(self.pos[c] - self.pos[a]).dot(self.nrm[a] + self.nrm[b] + self.nrm[c]) < 0.0 {
                t.swap(1, 2);
                wrong += 1;
            }
        }
        wrong
    }
    /// Edges that only one triangle uses. A sealed mesh has none. Corners split for the texture count as one.
    pub fn open_edges(&self) -> usize {
        let mut ids = std::collections::HashMap::new();
        let id: Vec<u32> = self.pos.iter().map(|p| { let n = ids.len() as u32; *ids.entry(p.to_array().map(f32::to_bits)).or_insert(n) }).collect();
        let mut e: Vec<(u32, u32)> = self.idx.chunks_exact(3).flat_map(|t| [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])]).map(|(a, b)| (id[a as usize], id[b as usize])).map(|(a, b)| (a.min(b), a.max(b))).collect();
        e.sort_unstable();
        e.chunk_by(|a, b| a == b).filter(|g| g.len() == 1).count()
    }
    pub fn tris(&self) -> usize {
        self.idx.len() / 3
    }
    pub fn push(&mut self, p: Vec3, n: Vec3, uv: Vec2, t: Vec4, aux: Vec2) -> u32 {
        self.pos.push(p);
        self.nrm.push(n);
        self.uv.push(uv);
        self.tan.push(t);
        self.aux.push(aux);
        self.pos.len() as u32 - 1
    }
    pub fn bounds(&self) -> (Vec3, Vec3) {
        self.pos.iter().fold((Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)), |(a, b), p| (a.min(*p), b.max(*p)))
    }
    pub fn append(&mut self, o: &MeshData, f: impl Fn(Vec3) -> Vec3, d: impl Fn(Vec3) -> Vec3) {
        let base = self.pos.len() as u32;
        let (have, more) = (self.pos.len(), o.pos.len());
        self.pos.extend(o.pos.iter().map(|p| f(*p)));
        self.nrm.extend(o.nrm.iter().map(|p| d(*p).normalize_or(Vec3::Y)));
        self.tan.extend(o.tan.iter().map(|t| d(t.truncate()).normalize_or(Vec3::X).extend(t.w)));
        self.uv.extend_from_slice(&o.uv);
        // A part without a share for the ground gets the one for the sky, and one without any stands still in the open.
        let below = !(self.below.is_empty() && o.below.is_empty());
        if below || !(self.aux.is_empty() && o.aux.is_empty()) {
            self.aux.resize(have, Vec2::Y);
            self.aux.extend(o.aux.iter().copied().chain(std::iter::repeat(Vec2::Y)).take(more));
        }
        if below {
            self.below.truncate(have);
            for (from, part, n) in [(0, None, have), (have, Some(&o.below), more)] {
                if let Some(p) = part { self.below.extend(p.iter().take(n)) }
                self.below.extend(self.aux[self.below.len().max(from)..from + n].iter().map(|a| a.y));
            }
        }
        if !(self.flutter.is_empty() && o.flutter.is_empty()) {
            self.flutter.resize(have, 0.0);
            self.flutter.extend(o.flutter.iter().copied().chain(std::iter::repeat(0.0)).take(more));
        }
        self.idx.extend(o.idx.iter().map(|i| i + base));
    }
}

/// How the bytes of a texture are laid out.
#[derive(Clone, Copy, PartialEq, Debug, serde::Serialize, serde::Deserialize)]
pub enum TexFormat {
    Rgba8,
    Bc7,
    /// Red and green only.
    Bc5,
    /// Colour without alpha, at half the size of `Bc7`.
    Bc1,
    /// Red only, at half the size of `Bc5`.
    Bc4,
}
impl TexFormat {
    /// Bytes that a picture of this many pixels takes.
    pub fn bytes(self, w: usize, h: usize) -> usize {
        let blocks = w.div_ceil(4) * h.div_ceil(4);
        match self {
            TexFormat::Rgba8 => w * h * 4,
            TexFormat::Bc7 | TexFormat::Bc5 => blocks * 16,
            TexFormat::Bc1 | TexFormat::Bc4 => blocks * 8,
        }
    }
}
/// A texture with a full mip chain, largest first.
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct Tex {
    pub size: u32,
    pub height: u32,
    pub srgb: bool,
    pub format: TexFormat,
    pub mips: Vec<Vec<u8>>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum TexKind {
    Color,
    Normal,
    Linear,
}
impl Tex {
    pub fn new(w: u32, h: u32, kind: TexKind, base: Vec<u8>) -> Tex {
        use rayon::prelude::*;
        let lut: Vec<f32> = (0..256).map(|i| if kind == TexKind::Color { crate::util::hex(i as u32).z } else { i as f32 / 255.0 }).collect();
        let mut mips = vec![base];
        let (mut mw, mut mh) = (w, h);
        while mw > 1 || mh > 1 {
            let (nw, nh) = ((mw / 2).max(1), (mh / 2).max(1));
            let src = mips.last().unwrap();
            let mut dst = vec![0u8; (nw * nh * 4) as usize];
            dst.par_chunks_mut((nw * 4) as usize).enumerate().for_each(|(y, row)| {
                for x in 0..nw as usize {
                    let mut c = [0f32; 4];
                    for (i, j) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let sx = (x * 2 + i).min(mw as usize - 1);
                        let sy = (y * 2 + j).min(mh as usize - 1);
                        let o = (sy * mw as usize + sx) * 4;
                        for k in 0..3 {
                            c[k] += lut[src[o + k] as usize] * 0.25;
                        }
                        c[3] += src[o + 3] as f32 / 1020.0;
                    }
                    if kind == TexKind::Normal {
                        let n = (Vec3::new(c[0], c[1], c[2]) * 2.0 - 1.0).normalize_or(Vec3::Z) * 0.5 + 0.5;
                        c = [n.x, n.y, n.z, c[3]];
                    }
                    for k in 0..4 {
                        row[x * 4 + k] = if kind == TexKind::Color && k < 3 { crate::util::to_srgb8(c[k]) } else { crate::util::to_u8(c[k]) };
                    }
                }
            });
            mips.push(dst);
            (mw, mh) = (nw, nh);
        }
        Tex { size: w, height: h, srgb: kind == TexKind::Color, format: TexFormat::Rgba8, mips }
    }
    pub fn bytes(&self) -> usize {
        self.mips.iter().map(|m| m.len()).sum()
    }
}

/// One PBR texture set. `orm` packs occlusion, roughness, metallic, as glTF does.
#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone)]
pub struct PbrTextures {
    pub albedo: Tex,
    pub normal: Tex,
    pub orm: Tex,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joined_meshes_flutter_where_they_did() {
        let three = |n: usize| MeshData { pos: vec![Vec3::ZERO; 3], flutter: vec![0.03; n], ..Default::default() };
        for (a, b, want) in [(0, 0, vec![]), (3, 0, vec![0.03, 0.03, 0.03, 0.0, 0.0, 0.0]), (0, 3, vec![0.0, 0.0, 0.0, 0.03, 0.03, 0.03]), (3, 3, vec![0.03; 6])] {
            let mut m = three(a);
            m.append(&three(b), |p| p, |d| d);
            assert_eq!(m.flutter, want, "{a} and {b}");
        }
    }
    #[test]
    fn joined_meshes_have_shares_for_every_place() {
        let three = |aux: usize, below: usize| MeshData { pos: vec![Vec3::ZERO; 3], nrm: vec![Vec3::Y; 3], aux: vec![Vec2::new(0.1, 0.2); aux], below: vec![0.6; below], idx: vec![0, 1, 2], ..Default::default() };
        for a in [(0, 0), (3, 0), (3, 3), (0, 3), (1, 2)] {
            for b in [(0, 0), (3, 0), (3, 3), (0, 3), (2, 1), (5, 7)] {
                let mut m = three(a.0, a.1);
                m.append(&three(b.0, b.1), |p| p, |d| d);
                let (aux, below) = (a.0 + a.1 + b.0 + b.1 > 0, a.1 + b.1 > 0);
                assert_eq!((m.pos.len(), m.aux.len(), m.below.len()), (6, if aux { 6 } else { 0 }, if below { 6 } else { 0 }), "{a:?} and {b:?}");
                if b.1 == 3 { assert_eq!(m.below[3..], [0.6; 3]) }
                if b == (3, 0) && below { assert_eq!(m.below[3..], [0.2; 3]) }
            }
        }
    }
}
