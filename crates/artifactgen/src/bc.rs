//! Block compression: a quarter of the memory. BC7 for colour and masks, BC5 for normals (the game rebuilds z).
//! `compress_small` goes further: BC1 for colour and half the pixels for the surface map.
//! Every desktop GPU of the last ten years reads both, Apple silicon included.
use crate::mesh::{PbrTextures, Tex, TexFormat};
use rayon::prelude::*;

const W: [i32; 16] = [0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64];

/// BC7 mode 6: one line through colour space with 16 steps.
fn bc7(px: &[[u8; 4]; 16]) -> [u8; 16] {
    let f = px.map(|p| p.map(|v| v as f32));
    let mean: [f32; 4] = std::array::from_fn(|c| f.iter().map(|p| p[c]).sum::<f32>() / 16.0);
    let mut cov = [[0f32; 4]; 4];
    for p in &f {
        for a in 0..4 {
            for b in 0..4 {
                cov[a][b] += (p[a] - mean[a]) * (p[b] - mean[b]);
            }
        }
    }
    let mut axis = [1f32; 4];
    for _ in 0..8 {
        let v: [f32; 4] = std::array::from_fn(|a| (0..4).map(|b| cov[a][b] * axis[b]).sum());
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if l < 1e-6 {
            break;
        }
        axis = v.map(|x| x / l);
    }
    let t = f.map(|p| (0..4).map(|c| (p[c] - mean[c]) * axis[c]).sum::<f32>());
    let (lo, hi) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let mut ends: [[f32; 4]; 2] = [lo, hi].map(|t| std::array::from_fn(|c| mean[c] + axis[c] * t));
    let mut best = (i64::MAX, [[0i32; 4]; 2], [0i32; 2], [0usize; 16]);
    for _ in 0..3 {
        // Seven bits a channel, plus one low bit that the whole end shares.
        let mut q = [[0i32; 4]; 2];
        let mut low = [0i32; 2];
        for e in 0..2 {
            let pick = [0, 1].map(|p| {
                let v = ends[e].map(|x| (((x - p as f32) / 2.0).round() as i32).clamp(0, 127));
                ((0..4).map(|c| ((v[c] * 2 + p) as f32 - ends[e][c]).powi(2)).sum::<f32>(), v, p)
            });
            let p = if pick[0].0 <= pick[1].0 { pick[0] } else { pick[1] };
            (q[e], low[e]) = (p.1, p.2);
        }
        let full: [[i32; 4]; 2] = std::array::from_fn(|e| q[e].map(|v| v * 2 + low[e]));
        let table: [[i32; 4]; 16] = std::array::from_fn(|i| std::array::from_fn(|c| ((64 - W[i]) * full[0][c] + W[i] * full[1][c] + 32) >> 6));
        let mut idx = [0usize; 16];
        let mut err = 0i64;
        for (k, p) in px.iter().enumerate() {
            let (e, i) = (0..16).map(|i| ((0..4).map(|c| (table[i][c] - p[c] as i32).pow(2) as i64).sum::<i64>(), i)).min().unwrap();
            err += e;
            idx[k] = i;
        }
        if err < best.0 {
            best = (err, q, low, idx);
        }
        // Best ends for these steps, by least squares.
        let (mut aa, mut ab, mut bb) = (0f32, 0f32, 0f32);
        let (mut x, mut y) = ([0f32; 4], [0f32; 4]);
        for (k, p) in f.iter().enumerate() {
            let b = W[idx[k]] as f32 / 64.0;
            let a = 1.0 - b;
            aa += a * a;
            ab += a * b;
            bb += b * b;
            for c in 0..4 {
                x[c] += a * p[c];
                y[c] += b * p[c];
            }
        }
        let det = aa * bb - ab * ab;
        if det.abs() < 1e-4 {
            break;
        }
        ends = [std::array::from_fn(|c| ((bb * x[c] - ab * y[c]) / det).clamp(0.0, 255.0)), std::array::from_fn(|c| ((aa * y[c] - ab * x[c]) / det).clamp(0.0, 255.0))];
    }
    let (_, mut q, mut low, mut idx) = best;
    // The first step is stored with one bit less, so it must be below 8.
    if idx[0] >= 8 {
        q.swap(0, 1);
        low.swap(0, 1);
        idx.iter_mut().for_each(|i| *i = 15 - *i);
    }
    let (mut bits, mut at) = (0u128, 0);
    let mut put = |v: u128, n: u32| {
        bits |= v << at;
        at += n;
    };
    put(1 << 6, 7);
    for c in 0..4 {
        put(q[0][c] as u128, 7);
        put(q[1][c] as u128, 7);
    }
    put(low[0] as u128, 1);
    put(low[1] as u128, 1);
    for (k, i) in idx.iter().enumerate() {
        put(*i as u128, if k == 0 { 3 } else { 4 });
    }
    bits.to_le_bytes()
}
/// One channel: two ends and six steps between them.
fn bc4(v: [u8; 16]) -> [u8; 8] {
    let (hi, lo) = (*v.iter().max().unwrap(), *v.iter().min().unwrap());
    let mut bits = hi as u64 | (lo as u64) << 8;
    if hi > lo {
        let t: [i32; 8] = std::array::from_fn(|i| match i { 0 => hi as i32, 1 => lo as i32, i => ((8 - i as i32) * hi as i32 + (i as i32 - 1) * lo as i32 + 3) / 7 });
        for (k, p) in v.iter().enumerate() {
            let i = (0..8).min_by_key(|i| (t[*i] - *p as i32).abs()).unwrap();
            bits |= (i as u64) << (16 + 3 * k);
        }
    }
    bits.to_le_bytes()
}
/// Colour only: a line between two ends of 5, 6 and 5 bits, with two steps between them.
fn bc1(px: &[[u8; 4]; 16]) -> [u8; 8] {
    let f = px.map(|p| [0, 1, 2].map(|c| p[c] as f32));
    let mean: [f32; 3] = std::array::from_fn(|c| f.iter().map(|p| p[c]).sum::<f32>() / 16.0);
    let mut axis = [1f32; 3];
    for _ in 0..6 {
        let mut v = [0f32; 3];
        for p in &f {
            let d = (0..3).map(|c| (p[c] - mean[c]) * axis[c]).sum::<f32>();
            (0..3).for_each(|c| v[c] += (p[c] - mean[c]) * d);
        }
        let l = v.iter().map(|x| x * x).sum::<f32>().sqrt();
        if l < 1e-6 { break }
        axis = v.map(|x| x / l);
    }
    let t = f.map(|p| (0..3).map(|c| (p[c] - mean[c]) * axis[c]).sum::<f32>());
    let (lo, hi) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    let mut ends: [[f32; 3]; 2] = [hi, lo].map(|t| std::array::from_fn(|c| mean[c] + axis[c] * t));
    const MOST: [f32; 3] = [31.0, 63.0, 31.0];
    const PART: [f32; 4] = [0.0, 1.0, 1.0 / 3.0, 2.0 / 3.0];
    let mut best = (f32::MAX, [0u16; 2], [0usize; 16]);
    for _ in 0..3 {
        let q = ends.map(|e| { let v: [u16; 3] = std::array::from_fn(|c| (e[c] / 255.0 * MOST[c]).round().clamp(0.0, MOST[c]) as u16); v[0] << 11 | v[1] << 5 | v[2] });
        let full = q.map(|v| [(v >> 11) as f32 / 31.0 * 255.0, (v >> 5 & 63) as f32 / 63.0 * 255.0, (v & 31) as f32 / 31.0 * 255.0]);
        let table: [[f32; 3]; 4] = PART.map(|w| std::array::from_fn(|c| full[0][c] * (1.0 - w) + full[1][c] * w));
        let mut err = 0.0;
        let idx = f.map(|p| {
            let (e, i) = (0..4).map(|i| ((0..3).map(|c| (table[i][c] - p[c]).powi(2)).sum::<f32>(), i)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
            err += e;
            i
        });
        if err < best.0 { best = (err, q, idx) }
        let (mut aa, mut ab, mut bb, mut x, mut y) = (0f32, 0f32, 0f32, [0f32; 3], [0f32; 3]);
        for (k, p) in f.iter().enumerate() {
            let b = PART[idx[k]];
            let a = 1.0 - b;
            (aa, ab, bb) = (aa + a * a, ab + a * b, bb + b * b);
            (0..3).for_each(|c| { x[c] += a * p[c]; y[c] += b * p[c] });
        }
        let det = aa * bb - ab * ab;
        if det.abs() < 1e-4 { break }
        ends = [std::array::from_fn(|c| ((bb * x[c] - ab * y[c]) / det).clamp(0.0, 255.0)), std::array::from_fn(|c| ((aa * y[c] - ab * x[c]) / det).clamp(0.0, 255.0))];
    }
    let (_, mut q, mut idx) = best;
    // The order of the ends tells the GPU that there are four colours and no alpha.
    if q[0] < q[1] {
        q.swap(0, 1);
        idx.iter_mut().for_each(|i| *i ^= 1);
    }
    if q[0] == q[1] { idx = [0; 16] }
    let bits = idx.iter().enumerate().fold(q[0] as u64 | (q[1] as u64) << 16, |b, (k, i)| b | (*i as u64) << (32 + 2 * k));
    bits.to_le_bytes()
}
/// Reads back what `bc7` wrote. It knows only the one mode used here.
fn un7(b: &[u8]) -> [[u8; 4]; 16] {
    let v = u128::from_le_bytes(b.try_into().unwrap());
    let mut at = 7;
    let mut get = |n: u32| { let r = (v >> at) & ((1 << n) - 1); at += n; r as i32 };
    let mut e = [[0i32; 4]; 2];
    for c in 0..4 { for s in 0..2 { e[s][c] = get(7); } }
    for s in 0..2 { let p = get(1); e[s].iter_mut().for_each(|v| *v = *v * 2 + p); }
    std::array::from_fn(|k| { let w = W[get(if k == 0 { 3 } else { 4 }) as usize]; std::array::from_fn(|c| (((64 - w) * e[0][c] + w * e[1][c] + 32) >> 6) as u8) })
}
impl Tex {
    /// Turns BC7 back into plain colours, for devices that cannot read it. Only for textures packed here.
    pub fn unpack(&mut self) {
        if self.format != TexFormat::Bc7 { return }
        let (mut w, mut h) = (self.size as usize, self.height as usize);
        for m in &mut self.mips {
            let bw = w.div_ceil(4);
            let mut out = vec![0u8; w * h * 4];
            for (i, b) in m.chunks_exact(16).enumerate() {
                for (k, p) in un7(b).iter().enumerate() {
                    let (x, y) = (i % bw * 4 + k % 4, i / bw * 4 + k / 4);
                    if x < w && y < h { out[(y * w + x) * 4..][..4].copy_from_slice(p) }
                }
            }
            *m = out;
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        self.format = TexFormat::Rgba8;
    }
    /// Leaves out the finest level: a quarter of the memory. It does nothing to a texture with one level.
    pub fn halve(&mut self) {
        if self.mips.len() > 1 {
            self.mips.remove(0);
            (self.size, self.height) = ((self.size / 2).max(1), (self.height / 2).max(1));
        }
    }
    /// Packs the texture for the GPU. It cannot be edited or exported to GLB afterwards.
    pub fn compress(&mut self, format: TexFormat) {
        if self.format != TexFormat::Rgba8 || format == TexFormat::Rgba8 {
            return;
        }
        let (mut w, mut h) = (self.size as usize, self.height as usize);
        for m in &mut self.mips {
            let bw = w.div_ceil(4);
            let mut out = vec![0u8; format.bytes(w, h)];
            out.par_chunks_mut(format.bytes(4, 4)).enumerate().for_each(|(i, o)| {
                let (bx, by) = (i % bw * 4, i / bw * 4);
                let px: [[u8; 4]; 16] = std::array::from_fn(|k| {
                    let a = ((by + k / 4).min(h - 1) * w + (bx + k % 4).min(w - 1)) * 4;
                    [m[a], m[a + 1], m[a + 2], m[a + 3]]
                });
                match format {
                    TexFormat::Rgba8 => unreachable!(),
                    TexFormat::Bc7 => o.copy_from_slice(&bc7(&px)),
                    TexFormat::Bc1 => o.copy_from_slice(&bc1(&px)),
                    TexFormat::Bc4 => o.copy_from_slice(&bc4(px.map(|p| p[0]))),
                    TexFormat::Bc5 => {
                        o[..8].copy_from_slice(&bc4(px.map(|p| p[0])));
                        o[8..].copy_from_slice(&bc4(px.map(|p| p[1])));
                    }
                }
            });
            *m = out;
            (w, h) = ((w / 2).max(1), (h / 2).max(1));
        }
        self.format = format;
    }
}
impl PbrTextures {
    pub fn compress(&mut self) {
        self.albedo.compress(TexFormat::Bc7);
        self.normal.compress(TexFormat::Bc5);
        self.orm.compress(TexFormat::Bc7);
    }
    /// For big surfaces: 39 MB instead of 67 at 4096. Colour loses a little depth, and occlusion, roughness and metal half
    /// their pixels. Cut-out leaves keep the better colour format, because this one has no alpha.
    pub fn compress_small(&mut self) {
        let cut = self.albedo.format == TexFormat::Rgba8 && self.albedo.mips[0].par_chunks(4).any(|p| p[3] < 255);
        self.albedo.compress(if cut { TexFormat::Bc7 } else { TexFormat::Bc1 });
        self.normal.compress(TexFormat::Bc5);
        if self.orm.format == TexFormat::Rgba8 { self.orm.halve() }
        self.orm.compress(TexFormat::Bc7);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blocks_keep_the_picture() {
        let mut r = crate::util::Rng::new(4);
        let (mut e7, mut e4, mut e1, n) = (0f64, 0f64, 0f64, 2000);
        for _ in 0..n {
            let (base, tone) = (r.range(40.0, 200.0), r.range(0.0, 30.0));
            let px: [[u8; 4]; 16] = std::array::from_fn(|_| { let v = base + tone * r.normal(); [v, v * 0.9 + 2.0 * r.normal(), v * 0.8, 255.0].map(|v| v.clamp(0.0, 255.0) as u8) });
            for (a, b) in un7(&bc7(&px)).iter().zip(&px) { for c in 0..3 { e7 += (a[c] as f64 - b[c] as f64).powi(2); } }
            let b = u64::from_le_bytes(bc1(&px));
            let q = [b as u16, (b >> 16) as u16];
            assert!(q[0] > q[1] || b >> 32 == 0, "the order of the ends must say: no alpha");
            let e = q.map(|v| [(v >> 11) as f64 / 31.0 * 255.0, (v >> 5 & 63) as f64 / 63.0 * 255.0, (v & 31) as f64 / 31.0 * 255.0]);
            for (k, p) in px.iter().enumerate() {
                let w = [0.0, 1.0, 1.0 / 3.0, 2.0 / 3.0][(b >> (32 + 2 * k) & 3) as usize];
                for c in 0..3 { e1 += (e[0][c] * (1.0 - w) + e[1][c] * w - p[c] as f64).powi(2); }
            }
            let one = px.map(|p| p[0]);
            let b = u64::from_le_bytes(bc4(one));
            let (hi, lo) = ((b & 255) as i32, (b >> 8 & 255) as i32);
            for (k, p) in one.iter().enumerate() {
                let v = match (b >> (16 + 3 * k) & 7) as i32 { 0 => hi, 1 => lo, i => ((8 - i) * hi + (i - 1) * lo) / 7 };
                e4 += (v as f64 - *p as f64).powi(2);
            }
        }
        let db = |e: f64, c: f64| 10.0 * (255.0f64.powi(2) / (e / (n as f64 * 16.0 * c))).log10();
        assert!(db(e1, 3.0) > 30.0, "BC1 {:.1} dB", db(e1, 3.0));
        assert!(db(e7, 3.0) > 38.0 && db(e4, 1.0) > 38.0, "BC7 {:.1} dB, BC4 {:.1} dB", db(e7, 3.0), db(e4, 1.0));
    }
}
