//! Lichen. Each colony starts at one spore, spreads over the skin at a steady rate and stops where it meets another.
//! Three ways of growing: pale crusts that lie flat like a coin, black specks, and leafy rosettes whose lobes overlap like
//! roof tiles. Leafy ones grow over the others. All lengths in here are millimetres.
use super::field::RockField;
use crate::util::*;
use glam::{IVec3, Vec3};
use rayon::prelude::*;

#[derive(Clone, Copy)]
pub struct Lichen {
    /// Share of this spot it hides.
    pub cover: f32,
    pub color: Vec3,
    /// Height above the bare rock.
    pub tall: f32,
    /// How deep this spot sits between lobes, where little light arrives.
    pub shut: f32,
}
const NONE: Lichen = Lichen { cover: 0.0, color: Vec3::ZERO, tall: 0.0, shut: 0.0 };

/// A colony after its spore dropped onto the skin.
#[derive(Clone, Copy)]
struct Spore {
    at: Vec3,
    /// Radius on the skin, and how far the spore sits from it.
    r: f32,
    id: u32,
}
struct Colony {
    /// Radius on the skin, and how far this spot is from the middle.
    r: f32,
    dist: f32,
    dir: Vec3,
    id: u32,
}

/// All colonies of one size and kind, sorted into cells by where they can reach.
struct Bed {
    gap: f32,
    lo: IVec3,
    n: IVec3,
    start: Vec<u32>,
    list: Vec<Spore>,
}
impl Bed {
    /// Spores sit in a loose 3D lattice. Each one near the skin is dropped onto it, so a colony is a true disc there and
    /// its rim keeps one width.
    fn new(f: &RockField, gap: f32, want: f32, share: f32, sun: f32, seed: u32, texel: f32) -> Bed {
        let mm = 0.001 / f.scale;
        let half = (super::field::EXT / mm / gap).ceil() as i32;
        let mut bed = Bed { gap, lo: IVec3::splat(-half), n: IVec3::splat(2 * half), start: vec![], list: vec![] };
        // Colonies smaller than a few texels would only be noise.
        if want * share <= 0.0 || gap < texel * 4.0 {
            bed.n = IVec3::ZERO;
            return bed;
        }
        const S: i32 = 6;
        let blocks = (2 * half + S - 1) / S;
        let spores: Vec<Spore> = (0..blocks.pow(3))
            .into_par_iter()
            .flat_map_iter(|b| {
                let o = bed.lo + IVec3::new(b % blocks, b / blocks % blocks, b / (blocks * blocks)) * S;
                let mut out = vec![];
                // Most blocks of the lattice are nowhere near the skin.
                let mid = (o.as_vec3() + S as f32 * 0.5) * gap;
                if f.coarse(mid * mm).abs() / mm > S as f32 * gap * 1.3 {
                    return out.into_iter();
                }
                for c in 0..S.pow(3) {
                    let c = o + IVec3::new(c % S, c / S % S, c / (S * S));
                    let h = hash3(c.x, c.y, c.z, f.p.seed ^ seed);
                    let (h1, h2, h3, h4) = (hash_u32(h ^ 1), hash_u32(h ^ 2), hash_u32(h ^ 3), hash_u32(h ^ 4));
                    let s = (c.as_vec3() + Vec3::new(unit(h1), unit(h2), unit(h3))) * gap;
                    // Many small, few large.
                    let r = gap * (0.14 + 0.66 * unit(h4).powf(1.9));
                    let deep = f.coarse(s * mm) / mm;
                    if deep.abs() < r * 0.93 && unit(h) < share * home(f, s, want, sun, seed) {
                        out.push(Spore { at: s, r: (r * r - deep * deep).sqrt(), id: h });
                    }
                }
                out.into_iter()
            })
            .collect();
        let cells = |s: &Spore| {
            let (a, b) = (((s.at - s.r * 1.5) / gap).floor().as_ivec3() - bed.lo, ((s.at + s.r * 1.5) / gap).floor().as_ivec3() - bed.lo);
            let (a, b, n) = (a.max(IVec3::ZERO), b.min(bed.n - 1), bed.n);
            (a.z..=b.z).flat_map(move |z| (a.y..=b.y).flat_map(move |y| (a.x..=b.x).map(move |x| ((z * n.y + y) * n.x + x) as usize)))
        };
        let mut start = vec![0u32; (bed.n.x * bed.n.y * bed.n.z) as usize + 1];
        for s in &spores {
            cells(s).for_each(|c| start[c + 1] += 1);
        }
        for i in 1..start.len() {
            start[i] += start[i - 1];
        }
        let mut at = start.clone();
        let mut list = vec![Spore { at: Vec3::ZERO, r: 0.0, id: 0 }; *start.last().unwrap() as usize];
        for s in &spores {
            cells(s).for_each(|c| {
                list[at[c] as usize] = *s;
                at[c] += 1;
            });
        }
        (bed.start, bed.list) = (start, list);
        bed
    }
    fn near(&self, q: Vec3) -> &[Spore] {
        let c = (q / self.gap).floor().as_ivec3() - self.lo;
        if c.cmplt(IVec3::ZERO).any() || c.cmpge(self.n).any() {
            return &[];
        }
        let i = ((c.z * self.n.y + c.y) * self.n.x + c.x) as usize;
        &self.list[self.start[i] as usize..self.start[i + 1] as usize]
    }
}
/// Chance that a spore took hold at `s`: patchy over the rock, none on fresh breaks. `sun` adds more on top.
fn home(f: &RockField, s: Vec3, want: f32, sun: f32, seed: u32) -> f32 {
    let k = &f.p;
    let p = s * (0.001 / f.scale);
    // Most spores fall beside their parent, so colonies crowd in some places and miss others.
    let clump = noise(s / 170.0, k.seed ^ seed ^ 5) + 0.7 * noise(s / 62.0, k.seed ^ seed ^ 6);
    let zone = 0.5 + 0.8 * fbm(p * 1.7, 2, 0.8, k.seed ^ seed) + 1.3 * clump;
    let up = if sun > 0.0 { f.coarse_normal(p).y } else { 0.0 };
    // Edges and ledges catch bird droppings and dew, and water runs there after rain. Undercut spots stay dry and dark.
    let perch = 0.55 * smoothstep(0.50, 0.62, f.air(p)) - 0.35 * smoothstep(0.46, 0.36, f.air(p)) + 0.35 * f.flow(p);
    ((want * 1.7 + zone + sun * up + perch - 1.15) * 1.3).clamp(0.0, 1.0) * smoothstep(0.35, 0.95, f.age(p))
}

/// Everything that settled on one rock.
pub struct Growth {
    crusts: Vec<Bed>,
    leaves: Vec<Bed>,
}
impl Growth {
    /// `texel` is the texel size in field units.
    pub fn new(f: &RockField, texel: f32) -> Growth {
        let k = &f.p;
        let (texel, scale) = (texel * f.scale * 1000.0, lerp(0.6, 1.7, k.lichen_scale));
        let beds = |gaps: [f32; 3], want: f32, share: f32, sun: f32, seed: u32| (0..3u32).map(|i| Bed::new(f, gaps[i as usize] * scale, want, share, sun, seed + i, texel)).collect();
        Growth {
            crusts: beds([64.0, 26.0, 11.0], k.lichen, lerp(1.0, 0.5, k.lichen_color), 0.0, 301),
            leaves: beds([78.0, 36.0, 15.0], k.lichen, k.lichen_color.powf(0.7), 0.22, 321),
        }
    }
}

struct Site<'a> {
    f: &'a RockField,
    /// This spot, the smooth normal here, and the size of a texel.
    q: Vec3,
    n: Vec3,
    texel: f32,
}
impl Site<'_> {
    fn colonies<'a>(&'a self, beds: &'a [Bed]) -> impl Iterator<Item = Colony> + 'a {
        beds.iter().flat_map(|b| b.near(self.q)).filter_map(|s| {
            let v = self.q - s.at;
            if v.length_squared() > (s.r * 1.5).powi(2) * 2.0 {
                return None;
            }
            let flat = v - self.n * v.dot(self.n);
            let dist = flat.length();
            (dist < s.r * 1.5).then(|| Colony { r: s.r, dist, dir: flat / dist.max(1e-3), id: s.id })
        })
    }

    /// Thin discs: white rim where it grows, small black cups in the middle, and plates that crack as they dry.
    fn crust(&self, beds: &[Bed], out: &mut Lichen) {
        let seed = self.f.p.seed;
        let mut best: Option<(f32, Colony, f32)> = None;
        for c in self.colonies(beds) {
            {
                // Some stay neat discs. Others ran ahead where the stone suited them.
                let wild = unit(hash_u32(c.id ^ 13)).powf(0.7);
                let edge = c.r * (1.0 + 0.62 * wild * noise(c.dir * 1.5, c.id) + 0.30 * wild * noise(c.dir * 3.7, c.id ^ 2) + 0.07 * noise(c.dir * (c.r / 4.0).clamp(2.0, 12.0), c.id ^ 1));
                let gone = c.dist - edge;
                if gone < self.texel * 0.5 && best.as_ref().is_none_or(|b| gone < b.0) {
                    best = Some((gone, c, edge));
                }
            }
        }
        let Some((gone, c, edge)) = best else { return };
        let (kind, tone) = (unit(hash_u32(c.id ^ 11)), unit(hash_u32(c.id ^ 12)));
        let inside = -gone;
        let crumbly = unit(hash_u32(c.id ^ 14)) > 0.45;
        let plate = worley(self.q / (1.7f32).max(self.texel * 1.8), seed ^ 87);
        let seam = smoothstep(0.03, 0.22, plate.f2 - plate.f1);
        let rim = (1.0 - smoothstep(0.5, 1.6 + 0.10 * edge, inside.max(self.texel * 0.3))) * (0.75 + 0.5 * noise(self.q / 3.0, c.id));
        let cup = worley(self.q / (2.3f32).max(self.texel * 2.0), seed ^ 88);
        let cups = smoothstep(0.34, 0.24, cup.f1) * (unit(cup.id) < 0.55) as u32 as f32 * (1.0 - rim) * smoothstep(3.0, 7.0, edge);
        let (mut col, mut cover);
        if kind < 0.16 {
            // Mostly a ring: the thin middle lets the rock through.
            col = hex(0xa9aca4).lerp(hex(0x8d9189), tone).lerp(hex(0xc6c8bf), rim);
            cover = lerp(0.40 + 0.35 * tone, 0.85, rim);
        } else if kind < 0.72 {
            col = hex(0x9fa298).lerp(hex(0xc4c5b9), tone * tone) * lerp(0.86, 1.06, rim);
            cover = 0.95;
        } else if kind < 0.90 {
            col = hex(0x8b957a).lerp(hex(0xa3a98c), tone) * lerp(0.92, 1.12, rim);
            cover = 0.92;
        } else {
            // Map lichen: yellow-green plates on a black mat, with a black border against its neighbours.
            col = hex(0x26261f).lerp(hex(0x9ba048), seam * (1.0 - rim));
            cover = 0.96;
        }
        col *= lerp(0.72, 1.0, seam) * lerp(0.93, 1.07, unit(plate.id));
        col = col.lerp(hex(0x2b2925), cups * 0.85);
        // Old hearts flake off and new growth starts again from the rim.
        let old = smoothstep(9.0, 26.0, inside) * smoothstep(-0.05, 0.25, noise(self.q / 7.0, seed ^ 95) + 0.5 * noise(self.q / 2.6, seed ^ 96));
        cover *= smoothstep(-0.5, 0.5, inside / self.texel.max(0.25)) * (1.0 - old);
        if crumbly {
            // The margin thins out into loose plates with stone between them.
            let band = (0.22 * edge).clamp(2.0, 11.0);
            let thin = 1.0 - (inside / band).min(1.0);
            cover *= smoothstep(-0.12, 0.12, unit(hash_u32(plate.id ^ 7)) - 1.05 * thin) * lerp(1.0, seam, 0.8 * thin);
        }
        *out = Lichen { cover, color: col, tall: 0.18 + 0.30 * seam + 0.25 * rim + 0.35 * cups, shut: 0.0 };
    }

    /// Black specks a few millimetres wide, crowded in some places and rare in others.
    fn specks(&self, want: f32, out: &mut Lichen) {
        let seed = self.f.p.seed;
        let crowd = 0.45 * noise(self.q / 190.0, seed ^ 311) + 0.40 * noise(self.q / 46.0, seed ^ 312) + 0.25 * noise(self.q / 15.0, seed ^ 313) + want * 0.75 - 0.34;
        if crowd <= 0.0 {
            return;
        }
        let gap = (5.2f32).max(self.texel * 3.0);
        let w = worley(self.q / gap + 0.35 * noise(self.q / 4.0, seed ^ 316), seed ^ 314);
        let r = (0.12 + 0.62 * unit(hash_u32(w.id ^ 1)).powf(1.6)) * smoothstep(0.0, 0.55, crowd) + 0.30 * noise(self.q / 1.8, seed ^ 315);
        let c = smoothstep(0.0, 0.16, r - w.f1) * (unit(w.id) < 0.25 + 1.2 * crowd) as u32 as f32;
        if c > 0.0 {
            let col = hex(0x2b2a27).lerp(hex(0x4c4a44), unit(hash_u32(w.id ^ 2)).powi(2));
            *out = over(*out, Lichen { cover: c * 0.88, color: col, tall: 0.35, shut: 0.0 });
        }
    }

    /// Leafy rosettes. Lobes fan out from the middle and overlap in rows; crowded orange cups fill the old heart.
    fn leafy(&self, beds: &[Bed], out: &mut Lichen) {
        let seed = self.f.p.seed;
        let lobe = (3.4f32).max(self.texel * 3.2);
        let row = lobe * 1.5;
        // Lobes around the rim of a colony, for the row that starts `i` rows in.
        let fan = |c: &Colony, i: f32| worley(c.dir * ((c.r - i * row).max(lobe) / lobe).min(24.0) + Vec3::new(i * 5.3, 0.0, i * 2.9), c.id);
        let mut best: Option<(f32, Colony, f32)> = None;
        for c in self.colonies(beds) {
            {
                let wild = unit(hash_u32(c.id ^ 13));
                let edge = c.r * (1.0 + (0.22 + 0.50 * wild) * noise(c.dir * 1.5, c.id) + (0.12 + 0.25 * wild) * noise(c.dir * 3.8, c.id ^ 1));
                if c.dist < edge + self.texel && best.as_ref().is_none_or(|b| c.dist - edge < b.0) {
                    best = Some((c.dist - edge, c, edge));
                }
            }
        }
        let Some((gone, c, edge)) = best else { return };
        let mut t = -gone / row;
        let mut i = t.floor().max(0.0);
        let mut w = fan(&c, i);
        // The tip of a lobe is round, so between two lobes the row below shows, or bare rock at the rim.
        let tip = |f1: f32| 0.85 * (f1 * f1).min(1.0);
        t -= i + tip(w.f1);
        if t < 0.0 {
            if i == 0.0 {
                return;
            }
            i -= 1.0;
            w = fan(&c, i);
            t = (t + 1.0 + tip(w.f1) * 0.3).clamp(0.0, 1.0);
        }
        let heart = smoothstep(0.62, 0.25, c.dist / edge + 0.30 * noise(self.q / 9.0, seed ^ 331)) * smoothstep(7.0, 16.0, edge);
        let groove = 1.0 - smoothstep(0.0, 0.30, w.f2 - w.f1);
        // A lobe rises to a curled lip at its tip and dips under the next row at its root.
        let lip = smoothstep(0.55, 0.0, t);
        let tone = unit(hash_u32(c.id ^ 21));
        let sunny = 0.5 + 0.5 * self.n.y + 0.5 * noise(self.q / 90.0, seed ^ 332);
        // Shade makes it green-grey, sun makes it yellow, age makes it orange.
        let young = hex(0x8f9450).lerp(hex(0xb7a54a), smoothstep(0.15, 0.95, sunny + 0.8 * (tone - 0.5))).lerp(hex(0xa88640), 0.55 * smoothstep(0.6, 1.0, unit(hash_u32(c.id ^ 22))));
        let deep = hex(0x80602f).lerp(hex(0xa98c45), tone);
        // Some are another kind: grey-green and leafy. Young ones have not made their yellow yet.
        let grey = (unit(hash_u32(c.id ^ 24)) < lerp(0.75, 0.25, smoothstep(8.0, 30.0, edge))) as u32 as f32;
        let mut col = deep.lerp(young, 0.25 + 0.75 * lip) * lerp(0.90, 1.10, unit(w.id));
        col *= 1.0 - 0.38 * groove;
        let mut tall = 0.45 + 0.75 * lip * (1.0 - 0.7 * groove) + 0.22 * i.min(3.0);
        let mut shut = groove.max(smoothstep(0.7, 1.0, t)) * 0.7;
        if heart > 0.0 {
            // Cups crowd each other: a raised pale lip round a deep orange disc.
            let cup = worley(self.q / (2.5f32).max(self.texel * 2.4), seed ^ 333);
            let (disc, ring) = (smoothstep(0.42, 0.30, cup.f1), smoothstep(0.62, 0.50, cup.f1));
            let cc = deep.lerp(young, 0.45).lerp(hex(0xa8702c), disc * 0.85) * lerp(0.50, 1.0, ring) * lerp(0.82, 1.14, unit(cup.id));
            col = col.lerp(cc, heart);
            tall = lerp(tall, 0.7 + 1.5 * ring * (0.6 + 0.4 * unit(hash_u32(cup.id ^ 1))) - 0.45 * disc, heart);
            shut = lerp(shut, (1.0 - ring) * 0.8, heart);
        }
        // Dust and algae dull some patches.
        let dull = 0.55 * smoothstep(-0.1, 0.6, noise(self.q / 38.0, seed ^ 336) + 0.4 * noise(self.q / 9.0, seed ^ 337));
        col = col.lerp(col * Vec3::new(0.62, 0.66, 0.80), dull);
        let light = col.dot(Vec3::new(0.35, 0.60, 0.05));
        col = col.lerp(Vec3::new(0.80, 0.88, 0.66) * light * 1.05, grey);
        // The oldest hearts die and fall out in crumbs.
        let years = unit(hash_u32(c.id ^ 23));
        let old = smoothstep(lerp(30.0, 7.0, years), lerp(48.0, 15.0, years), -gone) * smoothstep(0.0, 0.20, noise(self.q / 13.0, seed ^ 334) + 0.6 * noise(self.q / 3.4, seed ^ 335) - 0.20 + 0.45 * years * years);
        let cover = smoothstep(0.0, 0.5, t * row / self.texel.max(0.25) + i) * (1.0 - old) * smoothstep(-0.55, -0.15, noise(self.q / 5.0, seed ^ 338) + 0.5 * noise(self.q / 1.9, seed ^ 339));
        *out = over(*out, Lichen { cover, color: col, tall, shut });
    }
}

fn over(a: Lichen, b: Lichen) -> Lichen {
    let cover = a.cover + b.cover - a.cover * b.cover;
    if cover <= 0.0 {
        return a;
    }
    let t = b.cover / cover;
    Lichen { cover, color: a.color.lerp(b.color, t), tall: lerp(a.tall, b.tall, t), shut: lerp(a.shut, b.shut, t) }
}

/// What grows at `p`. `big` is the smooth normal there, `texel` the size of a texel in field units.
pub fn lichen(f: &RockField, grown: &Growth, p: Vec3, big: Vec3, texel: f32, age: f32) -> Lichen {
    let k = &f.p;
    if k.lichen <= 0.0 || age < 0.3 {
        return NONE;
    }
    let mm = 0.001 / f.scale;
    // Ground that is never quite even lets one side of a colony run ahead.
    let q = p / mm;
    let q = q + Vec3::new(noise(q / 21.0, 1), noise(q / 21.0, 2), noise(q / 21.0, 3)) * 3.0;
    let s = Site { f, q, n: big, texel: texel / mm };
    let mut out = NONE;
    s.crust(&grown.crusts, &mut out);
    s.specks(k.lichen, &mut out);
    s.leafy(&grown.leaves, &mut out);
    out
}
