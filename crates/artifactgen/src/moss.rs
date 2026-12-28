//! Moss. On rocks: tufts of half a centimetre to three on cushions of ten, where height, normals, sky and pigment all come from
//! one shape. Walls and sheets have a relief of their own and share the `pigment`. Everything here is in metres.
use crate::skin::Space;
use crate::util::*;
use glam::{Vec2, Vec3};

/// The width of a cushion. A rock's mesh swells with the same cushions.
pub(crate) const CUSHION: f32 = 0.105;
pub(crate) const CUSHION_SALT: u32 = 142;
/// How far from its middle a `Patch` still knows every tuft.
pub(crate) const REACH: f32 = 0.0085;

struct Tuft {
    at: Vec2,
    size: f32,
    /// Which way it leans, and how much.
    lean: Vec2,
    leaves: f32,
    turn: f32,
    /// How far the gaps between the leaves cut in, 1 for not at all.
    cut: f32,
    lift: f32,
    fresh: f32,
    id: u32,
}
/// The tufts round one spot. Gathered once, then asked many times.
pub(crate) struct Patch {
    tufts: Vec<Tuft>,
    p: Vec3,
    u: Vec3,
    v: Vec3,
    /// 1 where the moss is velvet: single shoots, no tufts to see.
    velvet: f32,
    seen: f32,
    much: f32,
}
/// The top of the moss beside the middle of a patch.
pub(crate) struct Top {
    pub height: f32,
    /// 0 is an old leaf low on the stem, 1 the young growth at the heart of a tuft.
    young: f32,
    /// How much of the spot a leaf covers, 0 between the tufts.
    leaf: f32,
    at: Vec2,
    id: u32,
}

/// Below two samples per feature, fade it instead of blowing it up to fit the grid.
fn resolved(width: f32, texel: f32) -> f32 {
    smoothstep(1.0, 2.0, width / texel)
}
/// The nearest cushion: how far its crown is, 0..1, and its name.
fn cushion(s: &Space, p: Vec3) -> (f32, u32) {
    if s.wrap.is_none() {
        let c = worley(p / CUSHION, s.seed ^ CUSHION_SALT);
        (c.f1, c.id)
    } else {
        let (_, id, off) = s.cells(p, Vec3::splat(CUSHION), CUSHION_SALT);
        (off.length(), id)
    }
}
pub(crate) fn dome(s: &Space, p: Vec3) -> f32 {
    let r = cushion(s, p).0;
    (0.9 - r * r) * 0.022
}

impl Patch {
    /// `much`: how thick the moss is, 1 for a centimetre. `reach`: how far from `p` it will be asked.
    pub fn new(s: &Space, p: Vec3, n: Vec3, much: f32, texel: f32, reach: f32) -> Patch {
        let (u, v) = basis(n);
        let velvet_at = |q: Vec3| smoothstep(0.08, 0.30, s.noise(q, 0.21, 150));
        let mut out = Patch { tufts: Vec::new(), p, u, v, velvet: velvet_at(p), seen: resolved(0.008, texel), much };
        if out.seen == 0.0 {
            return out;
        }
        // Tall tufts, and a crowd of small ones that fills the room between them.
        for (cell, low, salt) in [(0.0140, 0.0, 138), (0.0095, 0.0012, 144)] {
            s.near(p, cell, 1.15 * cell + reach, n, salt, |h, to| {
                let one = |salt: u32| unit(hash_u32(h ^ salt));
                // Only seeds near the surface grow a tuft. The rest shrink to nothing.
                let off = to.dot(n);
                let fit = 1.0 - smoothstep(0.30, 0.62, off.abs() / cell);
                // Thin moss is a loose fringe of single tufts.
                let own = 0.10 + 0.16 * one(10);
                let fit = fit * smoothstep(own, own + 0.12, much);
                let at = Vec2::new(to.dot(u), to.dot(v));
                let size = cell * lerp(0.48, 1.15, one(1) * one(1)) * fit;
                if size < 0.0008 || at.length_squared() > (size + reach) * (size + reach) {
                    return;
                }
                let seat = p + to;
                let velvet = velvet_at(seat);
                let sharp = smoothstep(-0.25, 0.20, s.noise(seat, 0.13, 151) + 0.3 * (one(5) - 0.5)) * (1.0 - velvet);
                // Its own direction in the surface. It turns slowly with the shape, so a tuft never tears.
                let own = Vec3::new(one(2) - 0.5, one(3) - 0.5, one(4) - 0.5);
                let own = Vec2::new(own.dot(u), own.dot(v)).normalize_or(Vec2::X);
                let lift = 0.42 * one(8);
                out.tufts.push(Tuft {
                    at,
                    size: size * lerp(1.0, 0.55, velvet),
                    lean: own * (0.60 * one(7)),
                    leaves: 6.0 + (one(6) * 5.0).floor(),
                    turn: own.y.atan2(own.x),
                    cut: lerp(0.78, 0.44, sharp),
                    lift: lift - low / cell,
                    // Not every tuft made new growth this year, and the low ones least.
                    fresh: lerp(0.45, 0.80, one(9)) + 0.45 * lift,
                    id: h,
                });
            });
        }
        out
    }
    /// The highest leaf at `q` metres from the middle.
    pub fn top(&self, q: Vec2) -> Top {
        let mut top = Top { height: 0.0, young: 0.30, leaf: 0.0, at: q, id: 0 };
        for t in &self.tufts {
            let d = q - t.at;
            let r = d.length();
            if r >= t.size || (0.40 + t.lift) * t.size * 1.25 <= top.height {
                continue;
            }
            // Seen from above, a leaning tuft is long on one side and short on the other.
            let along = d.dot(t.lean) / r.max(1e-6);
            let ray = 0.5 + 0.5 * ((d.y.atan2(d.x) - t.turn) * t.leaves).cos();
            let x = r / (t.size * (1.0 + along) / (1.0 + t.lean.length()) * lerp(t.cut, 1.0, ray));
            if x >= 1.0 {
                continue;
            }
            let height = (0.40 * (1.0 - x * x.sqrt()) + t.lift) * t.size + 0.40 * along * r;
            if height > top.height {
                top = Top { height, young: ((1.0 - x) * t.fresh).min(1.0), leaf: smoothstep(1.0, 0.80, x), at: t.at, id: t.id };
            }
        }
        // Too coarse for tufts: their average.
        top.height = lerp(0.0032, top.height, self.seen);
        top.young = lerp(0.32, top.young, self.seen);
        top
    }
    /// Share of the spot that moss hides. Its rim is a fringe of tufts, not a line.
    pub fn cover(&self, s: &Space, t: &Top, texel: f32) -> f32 {
        let ragged = self.much + 0.12 * s.noise(self.p, 0.028, 149);
        // The bed between the tufts ends shoot by shoot: each one is there or not. Only a coarse map has to blend.
        let fine = resolved(0.0032, texel);
        let own = if fine > 0.0 && ragged < 0.6 { 0.22 * (0.5 - self.shoot(s, Vec2::ZERO).0) * fine } else { 0.0 };
        let soft = lerp(0.095, 0.025, fine);
        smoothstep(0.265 - soft, 0.265 + soft, ragged + own).max(lerp(smoothstep(0.08, 0.32, ragged), t.leaf, self.seen))
    }
    /// The finest layer: single shoots, longest in velvet.
    pub fn shoots(&self, s: &Space, q: Vec2, texel: f32) -> f32 {
        let fine = resolved(0.0032, texel);
        if fine == 0.0 { 0.0 } else { fine * lerp(0.0014, 0.0024, self.velvet) * (0.9 - self.shoot(s, q).0) }
    }
    fn shoot(&self, s: &Space, q: Vec2) -> (f32, u32) {
        let p = self.p + self.u * q.x + self.v * q.y;
        let c = worley(p / 0.0032, s.seed ^ 136);
        (c.f1, c.id)
    }
    /// How much sky the middle sees past its neighbours: the horizon in eight directions, at the size of a leaf, a tuft and a
    /// cushion. A slope s leaves 1/(1+s²) of the cosine-weighted sky. `here`: the top at the middle.
    pub fn sky(&self, s: &Space, here: &Top, texel: f32) -> f32 {
        let here_dome = dome(s, self.p);
        let mut sky = 0.0;
        for k in 0..8 {
            let (y, x) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            let dir = Vec2::new(x, y);
            let mut up = 0f32;
            if self.seen > 0.0 {
                for r in [1.3, 3.0, 5.5].map(|r| r * texel).into_iter().filter(|r| *r <= REACH) {
                    up = up.max((self.top(dir * r).height - here.height) / r);
                }
            }
            let far = 0.030f32.max(texel);
            up = up.max((dome(s, self.p + (self.u * x + self.v * y) * far) - here_dome) / far);
            sky += 1.0 / (1.0 + up * up);
        }
        sky / 8.0
    }
    /// The colour of the moss at `t`, chosen at the seat of its tuft, so patches end between tufts. Where tufts grow too small to
    /// see, it goes over into the colour of the spot itself.
    pub fn pigment(&self, s: &Space, t: &Top, texel: f32) -> Vec3 {
        let far = || pigment(s, self.p, 0.5, 0.32 + 0.10 * self.velvet, self.much, 0.0);
        if self.seen == 0.0 {
            return far();
        }
        let near = self.tufted(s, t, texel);
        if self.seen < 1.0 { far().lerp(near, self.seen) } else { near }
    }
    fn tufted(&self, s: &Space, t: &Top, texel: f32) -> Vec3 {
        let seat = self.p + self.u * t.at.x + self.v * t.at.y;
        // Between the tufts stand single shoots, some of them young.
        let fine = resolved(0.0032, texel);
        let (tuft, bed) = if t.id != 0 { (unit(hash_u32(t.id ^ 143)), 0.0) } else if fine > 0.0 {
            (0.5, (unit(self.shoot(s, t.at).1) - 0.5) * fine)
        } else { (0.5, 0.0) };
        pigment(s, seat, tuft, t.young + lerp(0.4, 0.6, self.velvet) * bed + 0.10 * self.velvet, self.much, 0.0)
    }
}

/// The colour of moss at a place. `tuft`: what is its own in the green of this tuft, 0..1. `much`: thin moss dries out.
/// `damp`: 1 where it never dries, as in a joint, and only the deep green moss lives.
pub(crate) fn pigment(s: &Space, seat: Vec3, tuft: f32, young: f32, much: f32, damp: f32) -> Vec3 {
    let (r, id) = cushion(s, seat);
    let own = unit(hash_u32(id ^ 3));
    // Two mosses share a place in broad patches, and each cushion and each tuft has its own green.
    // They meet as a mix of tufts, not at a line.
    let kind = smoothstep(-0.14, 0.18, 0.9 * s.noise(seat, 0.42, 147) + 0.30 * s.noise(seat, 0.09, 153) + 0.12 * (own - 0.5) + 0.26 * (tuft - 0.5) + 0.03);
    let dry = smoothstep(0.30, 0.75, s.noise(seat, 0.16, 148) + 0.3 * s.noise(seat, 0.05, 152)) + 0.4 * (1.0 - smoothstep(0.1, 0.6, much));
    // A cushion grows at its crown. Its hem keeps the old leaves.
    let young = young + 0.30 * smoothstep(0.80, 0.20, r) - 0.15;
    color(kind * (1.0 - 0.7 * damp), own, tuft, dry.min(1.0) * (1.0 - 0.6 * damp), young.clamp(0.0, 1.0))
}

/// Real pigment only: young growth is pale and yellow, old leaves are brown-green. Nothing here knows about depth or light.
fn color(kind: f32, cushion: f32, tuft: f32, dry: f32, young: f32) -> Vec3 {
    let old = hex(0x363f1e).lerp(hex(0x4d4b25), kind);
    let leaf = hex(0x394e1f).lerp(hex(0x576224), kind);
    let tip = hex(0x57702e).lerp(hex(0x7d863a), kind);
    let straw = hex(0x635029).lerp(hex(0x8c743c), young);
    let c = if young < 0.5 { old.lerp(leaf, smoothstep(0.0, 0.5, young)) } else { leaf.lerp(tip, smoothstep(0.5, 1.0, young)) };
    c.lerp(straw, dry * 0.65) * lerp(0.78, 1.22, 0.45 * cushion + 0.55 * tuft)
}

#[test]
fn moss_without_relief_shows_no_dark_gaps() {
    let y = |c: Vec3| c.dot(Vec3::new(0.2126, 0.7152, 0.0722));
    for kind in [0.0, 0.5, 1.0] {
        for dry in [0.0, 1.0] {
            let at = |young| color(kind, 0.5, 0.5, dry, young);
            let middle = (0..=20).map(|i| y(at(i as f32 / 20.0))).sum::<f32>() / 21.0;
            // The oldest leaf is browner than the young one, and not much darker than the average.
            assert!(y(at(0.0)) > 0.5 * middle, "{kind} {dry}: {} of {middle}", y(at(0.0)));
            assert!(at(0.0).x / at(0.0).y > at(1.0).x / at(1.0).y);
        }
    }
}
#[test]
fn moss_keeps_its_colour_far_away() {
    let s = Space::solid(7, 0.001);
    let mean = |texel: f32| {
        let at = |i: usize| Vec3::new((i % 80) as f32, 0.0, (i / 80) as f32) * 0.012;
        (0..6400).map(|i| { let m = Patch::new(&s, at(i), Vec3::Y, 1.0, texel, 0.0); m.pigment(&s, &m.top(Vec2::ZERO), texel) }).sum::<Vec3>() / 6400.0
    };
    let near = mean(0.001);
    for texel in [0.006, 0.012, 0.024] {
        let far = mean(texel);
        assert!(((far - near) / near).abs().max_element() < 0.08, "{texel} m: {far} from {near}");
    }
}
/// The same spots a hair to either side of the size where tufts end. The mean would hide a spot that jumps.
#[test]
fn moss_colour_does_not_jump_where_tufts_end() {
    let s = Space::solid(7, 0.001);
    for i in 0..4000 {
        let p = Vec3::new((i % 80) as f32, 0.0, (i / 80) as f32) * 0.0071;
        let at = |texel: f32| { let m = Patch::new(&s, p, Vec3::Y, 1.0, texel, 0.0); m.pigment(&s, &m.top(Vec2::ZERO), texel) };
        let (a, b) = (at(0.00799), at(0.00801));
        assert!((a - b).abs().max_element() < 0.001, "{p}: {a} and {b}");
    }
}
/// How high a tuft stands is relief. Its colour may not follow.
#[test]
fn moss_colour_knows_no_height() {
    let s = Space::solid(7, 0.001);
    for i in 0..500 {
        let m = Patch::new(&s, Vec3::new((i % 25) as f32, 0.0, (i / 25) as f32) * 0.0037, Vec3::Y, 1.0, 0.001, REACH);
        let t = m.top(Vec2::ZERO);
        let c = m.pigment(&s, &t, 0.001);
        assert_eq!(c, m.pigment(&s, &Top { height: t.height * 3.0 + 0.01, ..t }, 0.001));
    }
}
#[test]
fn moss_gaps_see_less_sky_than_crowns() {
    let s = Space::solid(7, 0.001);
    let (mut low, mut high) = (vec![], vec![]);
    for i in 0..2000 {
        let p = Vec3::new((i % 50) as f32, 0.0, (i / 50) as f32) * 0.0037;
        let m = Patch::new(&s, p, Vec3::Y, 1.0, 0.0015, REACH);
        let t = m.top(Vec2::ZERO);
        if t.leaf == 0.0 { low.push(m.sky(&s, &t, 0.0015)) } else if t.young > 0.55 { high.push(m.sky(&s, &t, 0.0015)) }
    }
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    assert!(low.len() > 50 && high.len() > 20, "{} {}", low.len(), high.len());
    assert!(mean(&low) < mean(&high) - 0.1, "{} {}", mean(&low), mean(&high));
    assert!(mean(&low) > 0.4, "too muddy: {}", mean(&low));
}
