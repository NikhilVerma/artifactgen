//! Many stones of one kind, from pebble to boulder, in one shared texture. One boulder alone looks placed by hand.
use super::hull::Hull;
use super::{RockError, RockKind, RockParams, generate_small};
use crate::mesh::*;
use crate::util::*;
use glam::{Quat, Vec2, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct FamilyParams {
    pub seed: u32,
    /// Kind, colour and character that all stones share. Each stone's size then sets how worn and cracked it is.
    pub style: RockParams,
    pub count: u32,
    /// Longest side of the smallest and the largest stone, in metres.
    pub sizes: (f32, f32),
    /// Side of the shared texture.
    pub texture_size: u32,
    /// How many of the finest levels to leave out. 1 suits stones in a heap; 0 suits stones the player kneels beside.
    pub skip: u32,
    /// How lately the stones broke: 0 is a river bed, 1 is sharp scree below a cliff.
    pub fresh: f32,
}
impl FamilyParams {
    pub fn new(kind: RockKind, seed: u32) -> Self {
        FamilyParams { seed, style: RockParams::fit(kind, Vec3::ONE, seed).unwrap(), count: 10, sizes: (0.05, 2.0), texture_size: 2048, skip: 1, fresh: 0.6 }
    }
}
pub struct Stone {
    pub params: RockParams,
    /// Levels of detail, finest first. All use the shared texture.
    pub lods: Vec<MeshData>,
    /// Metres that the whole shared texture spans on each level.
    pub uv_metres: Vec<f32>,
    pub texel_mm: f32,
    pub colliders: Vec<Hull>,
}
pub struct RockFamily {
    pub tex: PbrTextures,
    /// Same channels as `BakedLod::mask`.
    pub mask: Tex,
    /// Smallest first.
    pub stones: Vec<Stone>,
}
/// Where one stone lies. Metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed {
    pub stone: usize,
    pub pos: Vec3,
    pub rot: Quat,
    pub scale: f32,
}

pub fn generate_family(f: &FamilyParams) -> Result<RockFamily, RockError> {
    let (small, big) = (f.sizes.0.min(f.sizes.1), f.sizes.0.max(f.sizes.1));
    let count = f.count.clamp(1, 64);
    let mut rng = Rng::new(f.seed as u64 ^ 0xfa31);
    let want: Vec<RockParams> = (0..count)
        .map(|i| {
            let t = if count == 1 { 1.0 } else { i as f32 / (count - 1) as f32 };
            let size = small * (big / small).powf(t);
            // Slabs, long splinters, wedges and chunks, in the order of a shuffled hand, so neighbours in size differ.
            let (y, z) = [((0.55, 0.85), (0.70, 0.95)), ((0.24, 0.40), (0.60, 0.95)), ((0.38, 0.60), (0.40, 0.60)), ((0.45, 0.70), (0.55, 0.80))][(i as usize * 3 + f.seed as usize) % 4];
            let shape = Vec3::new(1.0, rng.range(y.0, y.1), rng.range(z.0, z.1));
            RockParams { seed: rng.u32() >> 8, ..f.style.clone() }.in_box(shape * size).map(|p| p.suit_size()).map(|p| {
                let old = 1.0 - 0.85 * f.fresh.clamp(0.0, 1.0);
                RockParams { weathering: p.weathering * old, rounding: p.rounding * old, polish: p.polish * (1.0 - f.fresh.clamp(0.0, 1.0)), breaks: p.breaks.max(0.45 * f.fresh), face_roughness: p.face_roughness.max(0.6 * f.fresh), ..p }
            }).map(|p| RockParams { mesh_resolution: (p.mesh_resolution >> f.skip.min(3)).max(24), lods: p.lods.saturating_sub(f.skip).max(2), ..p })
        })
        .collect::<Result<_, _>>()?;
    generate_together(&want, f.texture_size)
}
/// Bakes any rocks into one shared texture: twenty boulders cut to the shapes of a level, for example. The stones come back
/// in the order given. Each keeps its own levers except `texture_size`. `RockError::NoRoom` if they do not all fit: take a bigger
/// texture, up to 8192, or split them into two calls.
pub fn generate_together(want: &[RockParams], texture_size: u32) -> Result<RockFamily, RockError> {
    let mut want = want.to_vec();
    let atlas = texture_size.next_power_of_two().clamp(512, 8192);
    // Every stone takes a tile of 32 pixels at the least. Say so before baking hundreds for nothing.
    seats(&vec![32; want.len()], atlas)?;
    let big = want.iter().map(|p| p.size).fold(1e-6, f32::max);
    // Bigger stones get more of the texture, but small ones get more than their share: the player also kneels.
    let mut side: Vec<u32> = want.iter().map(|p| ((atlas as f32 * 0.5 * (p.size / big).sqrt()) as u32 + 1).next_power_of_two() / 2).map(|s| s.clamp(128, atlas / 2)).collect();
    let area = |side: &[u32]| side.iter().map(|s| (0..6).map(|l| ((s >> l).max(32) as u64).pow(2)).sum::<u64>()).sum::<u64>();
    while area(&side) > (atlas as u64).pow(2) {
        let most = (0..side.len()).max_by_key(|i| (side[*i], usize::MAX - *i)).unwrap();
        if side[most] <= 32 {
            break;
        }
        side[most] /= 2;
    }
    for (p, s) in want.iter_mut().zip(&side) {
        p.texture_size = *s;
    }
    let made = want.iter().map(|p| generate_small(p, 32, &Default::default())).collect::<Result<Vec<_>, _>>()?;
    // Square tiles with power-of-two sides, largest first along a Z-curve: they never overlap, and smaller
    // copies of the texture never mix two tiles.
    let mut tiles: Vec<(u32, usize, usize)> = made.iter().enumerate().flat_map(|(i, r)| r.lods.iter().enumerate().map(move |(l, b)| (b.tex.albedo.size, i, l))).collect();
    tiles.sort_by_key(|t| (std::cmp::Reverse(t.0), t.1, t.2));
    let seats = seats(&tiles.iter().map(|t| t.0).collect::<Vec<_>>(), atlas)?;
    let n = atlas as usize;
    let mut maps: [Vec<u8>; 3] = std::array::from_fn(|k| if k == 1 { [128u8, 128, 255, 255].repeat(n * n) } else { vec![0u8; n * n * 4] });
    let mut mask = vec![0u8; n * n];
    let mut place = std::collections::HashMap::new();
    for ((s, i, l), (x, y)) in tiles.into_iter().zip(seats) {
        let lod = &made[i].lods[l];
        for (to, from) in maps.iter_mut().zip([&lod.tex.albedo, &lod.tex.normal, &lod.tex.orm]) {
            blit(to, n, &from.mips[0], s as usize, x as usize, y as usize);
        }
        blit(&mut mask, n / 2, &lod.mask.mips[0], s as usize / 2, x as usize / 2, y as usize / 2);
        place.insert((i, l), (Vec2::new(x as f32, y as f32) / n as f32, s as f32 / n as f32));
    }
    let stones = made
        .into_iter()
        .enumerate()
        .map(|(i, r)| {
            let colliders = r.colliders(3, 32);
            let mut uv_metres = vec![];
            let texel_mm = r.lods[0].texel_mm;
            let lods = r
                .lods
                .into_iter()
                .enumerate()
                .map(|(l, mut b)| {
                    let (o, k) = place[&(i, l)];
                    b.mesh.uv.iter_mut().for_each(|u| *u = o + *u * k);
                    uv_metres.push(b.uv_metres / k);
                    b.mesh
                })
                .collect();
            Stone { params: r.params, lods, uv_metres, texel_mm, colliders }
        })
        .collect();
    let [al, no, or] = maps;
    Ok(RockFamily {
        tex: PbrTextures { albedo: Tex::new(atlas, atlas, TexKind::Color, al), normal: Tex::new(atlas, atlas, TexKind::Normal, no), orm: Tex::new(atlas, atlas, TexKind::Linear, or) },
        mask: Tex::new(atlas / 2, atlas / 2, TexKind::Linear, mask),
        stones,
    })
}
/// The corner of every tile along a Z-curve. `sides` are powers of two, largest first, so no two tiles overlap.
fn seats(sides: &[u32], atlas: u32) -> Result<Vec<(u32, u32)>, RockError> {
    if sides.iter().map(|s| (*s as u64).pow(2)).sum::<u64>() > (atlas as u64).pow(2) {
        return Err(RockError::NoRoom(atlas));
    }
    let mut at = 0u64;
    Ok(sides.iter().map(|s| {
        let (mut x, mut y) = (0u32, 0u32);
        for b in 0..16 {
            x |= ((at >> (2 * b)) as u32 & 1) << b;
            y |= ((at >> (2 * b + 1)) as u32 & 1) << b;
        }
        at += (*s as u64).pow(2);
        (x, y)
    }).collect())
}
fn blit(to: &mut [u8], n: usize, from: &[u8], s: usize, x: usize, y: usize) {
    for j in 0..s {
        to[((y + j) * n + x) * 4..][..s * 4].copy_from_slice(&from[j * s * 4..][..s * 4]);
    }
}
impl RockFamily {
    /// See `RockAsset::pack_moss`.
    pub fn pack_moss(&mut self) {
        super::bake::moss_into(&mut self.tex.orm, &self.mask);
    }
    pub fn compress(&mut self) {
        self.tex.compress();
        self.mask.compress(TexFormat::Bc7);
    }
    /// Lays `count` stones on flat ground within `radius`. With `around`, they are the rubble at the foot of that rock:
    /// most lie close to it and none lies inside it. Small ones are far more common than big ones, as in real scree.
    /// Add your ground's height to `pos.y`.
    pub fn scatter(&self, around: Option<&MeshData>, radius: f32, count: u32, seed: u32) -> Vec<Placed> {
        let mut rng = Rng::new(seed as u64 ^ 0x5c1e);
        // How far the big rock's foot reaches in each direction.
        let mut foot = [0f32; 48];
        if let Some(m) = around {
            let top = m.bounds().1.y;
            for p in m.pos.iter().filter(|p| p.y < top * 0.35) {
                let a = (p.z.atan2(p.x) / std::f32::consts::TAU).rem_euclid(1.0) * 48.0;
                for o in 0..2 {
                    let f = &mut foot[(a as usize + o) % 48];
                    *f = f.max(p.x.hypot(p.z));
                }
            }
        }
        let mut out: Vec<Placed> = vec![];
        let mut lies: Vec<(Vec2, f32)> = vec![];
        let sizes: Vec<f32> = self.stones.iter().map(|s| s.params.size).collect();
        // Big stones find their place first; the rest fill in between.
        let mut pick: Vec<usize> = (0..count).map(|_| ((rng.f().powf(2.4) * sizes.len() as f32) as usize).min(sizes.len() - 1)).collect();
        pick.sort_by(|a, b| b.cmp(a));
        for stone in pick {
            let scale = rng.range(0.8, 1.2);
            let e = self.stones[stone].params.extent() * scale;
            let r = e.x.max(e.z) * 0.5;
            for _ in 0..24 {
                let a = rng.f();
                let near = if around.is_some() { foot[(a * 48.0) as usize % 48] + r * 0.8 } else { 0.0 };
                if near > radius {
                    continue;
                }
                let t = if around.is_some() { rng.f().powf(2.2) } else { rng.f().sqrt() };
                let q = Vec2::from_angle(a * std::f32::consts::TAU) * lerp(near, radius, t);
                if lies.iter().any(|(c, o)| c.distance(q) < (r + o) * 0.82) {
                    continue;
                }
                lies.push((q, r));
                // Weather has buried each a little, and none lies quite level.
                let tilt = Quat::from_axis_angle(Vec3::new(rng.normal(), 0.0, rng.normal()).normalize_or(Vec3::X), 0.12 * rng.normal().clamp(-2.0, 2.0));
                let rot = tilt * Quat::from_rotation_y(rng.f() * std::f32::consts::TAU);
                out.push(Placed { stone, pos: Vec3::new(q.x, -e.y * rng.range(0.12, 0.32), q.y), rot, scale });
                break;
            }
        }
        out
    }
}

/// Filled to the last pixel, no tile leaves the texture or covers another. One more is refused.
#[test]
fn a_full_texture_takes_no_more_tiles() {
    let mixed: Vec<u32> = [256, 256, 256].into_iter().chain([128; 3]).chain([64; 3]).chain([32; 4]).collect();
    for full in [vec![32; 256], vec![256; 4], mixed] {
        let mut taken = vec![false; 16 * 16];
        for (s, (x, y)) in full.iter().zip(seats(&full, 512).unwrap()) {
            assert!(x + s <= 512 && y + s <= 512, "a tile of {s} at {x}, {y}");
            for j in y / 32..(y + s) / 32 {
                for i in x / 32..(x + s) / 32 {
                    assert!(!std::mem::replace(&mut taken[(j * 16 + i) as usize], true), "two tiles at {x}, {y}");
                }
            }
        }
        assert!(taken.iter().all(|t| *t));
        let more: Vec<u32> = full.into_iter().chain([32]).collect();
        assert!(matches!(seats(&more, 512), Err(RockError::NoRoom(512))));
    }
}
#[test]
fn too_many_stones_say_so() {
    let p = RockParams { lods: 1, ..Default::default() };
    assert!(matches!(generate_together(&vec![p; 257], 512), Err(RockError::NoRoom(512))));
}
/// Few enough to start, but their far levels do not fit.
#[test]
fn too_many_levels_say_so() {
    let p = RockParams { lods: 2, sim_resolution: 24, mesh_resolution: 24, ..Default::default() };
    assert!(matches!(generate_together(&vec![p; 129], 512), Err(RockError::NoRoom(512))));
}
