//! Every kind of ground cover. Sizes and habits follow field guides; colours follow leaf chemistry.
use super::cone::{self, Cone};
use super::fungus::{self, Cap, Fungus};
use super::leaf::*;
use super::optics::{Chem, Palette};
use super::parts::*;
use crate::mesh::*;
use crate::util::*;
use glam::{Quat, Vec2, Vec3};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::f32::consts::{PI, TAU};

/// The angle between one leaf and the next in most rosettes.
const GOLDEN: f32 = 2.399_963;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Species {
    /// Mown perennial ryegrass.
    Lawn,
    /// Uncut ryegrass with seed spikes.
    Meadow,
    /// Last year's grass, bleached by the sun.
    DryGrass,
    /// Fine-leaved fescue tuft.
    Fescue,
    /// White clover.
    Clover,
    Daisy,
    Dandelion,
    /// Ribwort plantain.
    Plantain,
    /// Upright star moss (Polytrichum).
    StarMoss,
    /// Flat feathery moss (Hypnum).
    FeatherMoss,
    /// Young male fern.
    Fern,
    /// Low heather.
    Heather,
    /// Fallen leaves.
    LeafLitter,
    Twigs,
    /// Loose stones.
    Gravel,
    /// Clumps of mushrooms; `fungus` picks the kind.
    Mushroom,
    /// Fallen cones; `cone` picks the tree.
    Cones,
    /// Fallen pine needles.
    Needles,
    /// Coarse pasture grass in winter: long wide blades, flopped over each other.
    RoughGrass,
    /// Cut-leaved cranesbill, a small weed of old turf.
    Cranesbill,
    /// Bristly oxtongue: a flat rosette with a pale rib and blistered leaves.
    Oxtongue,
}
impl Species {
    pub const ALL: [Species; 21] = [
        Self::Lawn, Self::Meadow, Self::DryGrass, Self::Fescue, Self::Clover, Self::Daisy, Self::Dandelion, Self::Plantain, Self::StarMoss, Self::FeatherMoss, Self::Fern, Self::Heather, Self::LeafLitter, Self::Twigs, Self::Gravel, Self::Mushroom, Self::Cones, Self::Needles, Self::RoughGrass, Self::Cranesbill, Self::Oxtongue,
    ];
    /// Radius one tuft covers, in metres.
    pub fn radius(self) -> f32 {
        match self {
            Self::Lawn => 0.055,
            Self::Meadow => 0.07,
            Self::DryGrass => 0.08,
            Self::Fescue => 0.06,
            Self::Clover => 0.09,
            Self::Daisy => 0.045,
            Self::Dandelion => 0.11,
            Self::Plantain => 0.10,
            Self::StarMoss => 0.035,
            Self::FeatherMoss => 0.05,
            Self::Fern => 0.22,
            Self::Heather => 0.12,
            Self::LeafLitter => 0.075,
            Self::Twigs => 0.16,
            // Small patches follow bumpy ground, so no stone ends up buried under it.
            Self::Gravel => 0.045,
            Self::Mushroom => 0.08,
            Self::Cones => 0.05,
            Self::Needles => 0.06,
            Self::RoughGrass => 0.075,
            Self::Cranesbill => 0.055,
            Self::Oxtongue => 0.10,
        }
    }
    /// How far a tip moves in full wind, as a share of the stem's length, and how many times a second the plant swings by itself.
    /// Long grass gives most. Moss sits in still air close to the ground, and is stiff for its size. Loose things stay put.
    pub fn give(self) -> (f32, f32) {
        match self {
            Self::Meadow => (0.32, 1.5),
            Self::DryGrass => (0.28, 1.9),
            Self::Fescue => (0.26, 2.3),
            Self::RoughGrass => (0.24, 1.8),
            Self::Lawn => (0.10, 4.0),
            Self::Fern => (0.13, 1.2),
            Self::Daisy | Self::Dandelion | Self::Plantain => (0.10, 2.2),
            Self::Clover | Self::Cranesbill => (0.10, 2.6),
            Self::Heather => (0.05, 2.8),
            Self::Oxtongue => (0.03, 2.6),
            Self::StarMoss => (0.006, 5.0),
            Self::FeatherMoss | Self::LeafLitter | Self::Twigs | Self::Gravel | Self::Mushroom | Self::Cones | Self::Needles => (0.0, 1.0),
        }
    }
    fn chem(self) -> Chem {
        let c = |n, chl, car, water, dry| Chem { n, chl, car, ant: 0.0, brown: 0.0, water, dry };
        match self {
            Self::Lawn => c(1.45, 42.0, 9.5, 0.012, 0.0045),
            Self::Meadow => c(1.5, 36.0, 9.0, 0.012, 0.005),
            Self::DryGrass => c(2.0, 14.0, 6.0, 0.004, 0.006),
            Self::Fescue => c(1.9, 30.0, 7.5, 0.014, 0.008),
            Self::Clover => c(1.65, 54.0, 11.0, 0.014, 0.0035),
            Self::Daisy => c(1.8, 36.0, 8.5, 0.02, 0.0045),
            Self::Dandelion => c(1.6, 36.0, 9.0, 0.018, 0.004),
            Self::Plantain => c(1.75, 40.0, 9.0, 0.02, 0.006),
            Self::StarMoss => c(1.35, 48.0, 11.0, 0.006, 0.007),
            Self::FeatherMoss => c(1.4, 50.0, 12.0, 0.005, 0.010),
            Self::Fern => c(1.4, 42.0, 9.5, 0.01, 0.004),
            Self::RoughGrass => c(1.7, 66.0, 10.0, 0.013, 0.006),
            Self::Cranesbill => c(1.7, 66.0, 9.0, 0.014, 0.004),
            Self::Oxtongue => c(1.75, 64.0, 9.5, 0.02, 0.005),
            Self::Heather => c(2.0, 30.0, 9.0, 0.012, 0.012),
            Self::LeafLitter | Self::Twigs | Self::Gravel | Self::Mushroom | Self::Cones | Self::Needles => c(1.5, 6.0, 2.2, 0.002, 0.011),
        }
    }
    /// Things that lie on the ground instead of growing from it.
    pub fn loose(self) -> bool {
        matches!(self, Self::LeafLitter | Self::Twigs | Self::Gravel | Self::Cones | Self::Needles)
    }
    /// Slots per row on the texture sheet.
    fn cols(self) -> usize {
        if self.grass() { BLADE_COLS } else if self == Self::Mushroom { fungus::COLS } else { LEAF_COLS }
    }
    fn grass(self) -> bool {
        matches!(self, Self::Lawn | Self::Meadow | Self::DryGrass | Self::Fescue | Self::RoughGrass)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CoverParams {
    pub species: Species,
    pub seed: u32,
    /// Multipliers on the natural size.
    pub height: f32,
    pub width: f32,
    pub density: f32,
    /// Chlorophyll against a healthy plant.
    pub vigor: f32,
    /// Share of dead and drying leaves.
    pub dryness: f32,
    /// Bites, spots and creases.
    pub damage: f32,
    /// How far leaves hang.
    pub droop: f32,
    pub flowers: f32,
    /// Leaf wax: more is shinier.
    pub wax: f32,
    /// Red pigment from cold or stress, 0..1.
    pub redness: f32,
    pub variants: u32,
    /// Four times as many different leaves. Costs four times the texture memory.
    pub varied: bool,
    /// Rock the gravel comes from.
    pub stone: crate::rock::RockKind,
    pub fungus: Fungus,
    /// Gives a mushroom another cap outline than its own.
    pub cap: Option<Cap>,
    pub cone: Cone,
    /// How far cone scales stand open: 0 wet and shut, 1 bone dry.
    pub open: f32,
    /// Dead grass turns pink-tan in cool wet weather (1) or straw yellow in dry heat (0).
    pub rust: f32,
    /// Blue-grey wax on grass blades, 0..1.
    pub bloom: f32,
    /// Beads of water on grass blades, 0..1. Costs triangles close up.
    pub dew: f32,
    /// Gives leaf litter from one tree only.
    pub tree: Option<Tree>,
    /// Width of the plant's textures. 2048 takes 64 MB, 1024 takes 16, and `varied` takes four times that.
    pub texture_size: u32,
}
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Tree {
    Oak,
    Birch,
    /// Plain oval leaves, as beech, elm and cherry have.
    Beech,
}
impl Tree {
    pub const ALL: [Tree; 3] = [Self::Oak, Self::Birch, Self::Beech];
}
impl Default for CoverParams {
    fn default() -> Self {
        CoverParams { species: Species::Meadow, seed: 1, height: 1.0, width: 1.0, density: 1.0, vigor: 1.0, dryness: 0.25, damage: 0.3, droop: 1.0, flowers: 0.5, wax: 0.5, redness: 0.0, variants: 6, varied: false, stone: crate::rock::RockKind::Granite, fungus: Fungus::PennyBun, cap: None, cone: Cone::Pine, open: 0.75, rust: 0.0, bloom: 0.0, dew: 0.0, tree: None, texture_size: SHEET as u32 }
    }
}

#[cfg_attr(feature = "job", derive(serde::Serialize, serde::Deserialize))]
pub struct CoverAsset {
    pub params: CoverParams,
    /// `variants[i][lod]`
    pub variants: Vec<[MeshData; LEVELS]>,
    /// One light mesh per variant that stands in for the near levels when shadows are drawn.
    pub shadows: Vec<MeshData>,
    /// The same for level 2, in a few dozen triangles. At level 3 the plant then needs no shadow. Only feather moss has these. For all
    /// other plants this is empty, and levels 2 and 3 cast their own shadow.
    pub far_shadows: Vec<MeshData>,
    pub tex: PbrTextures,
    pub transmission: f32,
    pub ms: f32,
}
/// Levels of detail per plant: for a face in the leaves, for standing over them, for across the garden, for the distance.
pub const LEVELS: usize = 4;
pub const LOD_DETAIL: [f32; LEVELS] = [1.0, 0.60, 0.36, 0.10];
/// Metres at which each level hands over to the next, for a plant of normal size.
pub const LOD_METRES: [f32; LEVELS - 1] = [0.9, 2.4, 6.0];

/// Below every level: what a plant far off needs to cast a shadow.
const FAR_SHADOW: f32 = 0.05;

pub fn generate_cover(p: &CoverParams) -> CoverAsset {
    let t = Clock::start();
    let chem = p.species.chem();
    let pal = Palette::new(Chem { chl: chem.chl * p.vigor, ant: p.redness * 9.0, ..chem });
    let mut rng = Rng::new(p.seed as u64 ^ 0x1eaf);
    let look = Look::new(p, &mut rng);
    let cols = p.species.cols();
    let size = p.texture_size.next_power_of_two().clamp(256, 4096) as usize;
    let sheet = join((0..if p.varied { 4 } else { 1 }).map(|k| paint_sized(&pal, size, cols, &|s| look.aspect(s), &|s, u, v| look.tissue(s + k * cols * ROWS, u, v))).collect());
    let variants = (0..p.variants.max(1))
        .into_par_iter()
        .map(|i| {
            LOD_DETAIL.map(|d| {
                let mut r = Rng::new((p.seed as u64) << 8 | i as u64);
                let mut m = build(p, &mut r, d, false);
                m.face_normals();
                m
            })
        })
        .collect();
    // Moss and scrub are made of tiny scales. Their shadow does not need every one.
    let full = !matches!(p.species, Species::StarMoss | Species::FeatherMoss | Species::Heather | Species::Fern);
    let shadows = (0..p.variants.max(1))
        .into_par_iter()
        .map(|i| {
            let mut m = build(p, &mut Rng::new((p.seed as u64) << 8 | i as u64), 0.4, full);
            m.face_normals();
            m
        })
        .collect();
    let far_shadows = if p.species == Species::FeatherMoss {
        (0..p.variants.max(1)).map(|i| {
            let mut m = build(p, &mut Rng::new((p.seed as u64) << 8 | i as u64), FAR_SHADOW, true);
            m.face_normals();
            m
        }).collect()
    } else { vec![] };
    CoverAsset { params: p.clone(), variants, shadows, far_shadows, tex: sheet.tex, transmission: sheet.transmission, ms: t.ms() }
}

// Slot plan. Grasses: 0-31 green blades, 32-39 drying, 40-47 dead, 48-51 stems, 52-59 seed scales.
// Others: 0-11 leaves, 12-15 old leaves, 16-17 stems, 18-23 petals, 24-27 flower middle, 28-31 buds or seeds.
const G_DRY: usize = 32;
const G_DEAD: usize = 40;
const G_STEM: usize = 48;
const G_SEED: usize = 52;
const G_DEW: usize = 60;
const OLD: usize = 12;
const STEM: usize = 16;
const PETAL: usize = 18;
const MID: usize = 24;
const BUD: usize = 28;

/// A wedge that opens into a round, blunt end.
pub fn clover_outline(v: f32) -> f32 {
    let round = (1.0 - ((v - 0.58) / 0.42).max(0.0).powi(2)).max(0.0).sqrt();
    let wedge = (v / 0.58).clamp(0.0, 1.0);
    ((wedge * (2.0 - wedge)).powf(0.85) * round).max(0.03)
}
/// Half width of each leaf shape, widest point 1.
pub fn outline(s: Species, v: f32, seed: u32) -> f32 {
    let bell = |peak: f32, a: f32| {
        // Rises to 1 at `peak`, falls to 0 at the tip.
        let x = if v < peak { v / peak } else { (1.0 - v) / (1.0 - peak) };
        (x.clamp(0.0, 1.0) * PI * 0.5).sin().powf(a)
    };
    match s {
        Species::Clover => clover_outline(v),
        Species::Daisy => (0.19 + 0.81 * smoothstep(0.20, 0.70, v)) * bell(0.70, 0.52).max(0.11 * smoothstep(0.0, 0.05, v)),
        Species::Dandelion => {
            // Backward-pointing teeth, larger towards the tip.
            let f = v * 5.4 + 0.45 * noise(Vec3::new(v * 4.0, seed as f32, 0.0), 411);
            let t = f - f.floor();
            let tooth = smoothstep(0.0, 0.18, t) * smoothstep(0.96, 0.15, t);
            let body = 0.20 + 0.80 * smoothstep(0.05, 0.78, v);
            let cut = lerp(0.77, 0.66, smoothstep(0.35, 0.9, v));
            // Round shoulders narrow to a point with finite slope.
            let head = smoothstep(0.71, 0.83, v);
            let t = ((1.0 - v) / 0.17).clamp(0.018, 1.0);
            (body * (1.0 - cut * (1.0 - tooth))).max(0.13).max(head * 0.95) * t * (1.78 - 0.78 * t)
        }
        Species::Oxtongue => {
            // Shallow uneven lobes, each ending in a bristle.
            let f = v * 8.5 + 0.8 * noise(Vec3::new(v * 5.0, seed as f32, 0.0), 451);
            let t = f - f.floor();
            let tooth = smoothstep(0.0, 0.22, t) * (1.0 - t).powf(0.5);
            (0.26 + 0.74 * smoothstep(0.10, 0.62, v)) * (1.0 - ((v - 0.66).max(0.0) / 0.345).powf(2.2)).max(0.0).sqrt() * (0.86 + 0.16 * tooth)
        }
        Species::Plantain => bell(0.5, 1.1).max(0.13 * smoothstep(1.0, 0.9, v)),
        Species::LeafLitter => {
            // Three common shapes: oak, birch and beech.
            match seed % 3 {
                0 => {
                    let w = (v * TAU * 3.7 - 0.8 + 0.5 * noise(Vec3::new(v * 5.0, seed as f32, 2.0), 412)).sin();
                    bell(0.62, 0.62) * (0.70 + 0.30 * (w * 1.6).clamp(-1.0, 1.0))
                }
                1 => bell(0.30, 0.8) * (0.95 + 0.05 * (v * 62.0).sin()),
                _ => bell(0.46, 0.75),
            }
        }
        _ => bell(0.4, 0.8),
    }
}

struct Look {
    p: CoverParams,
    veins: Vec<Veins>,
    chl: f32,
}
impl Look {
    fn new(p: &CoverParams, rng: &mut Rng) -> Look {
        let chl = p.species.chem().chl * p.vigor;
        let n = match p.species {
            Species::Clover | Species::Daisy | Species::Dandelion | Species::LeafLitter | Species::Oxtongue => 6,
            _ => 0,
        };
        let s = p.species;
        let veins = (0..n)
            .map(|i| {
                let mut r = rng.fork();
                (i, r.u32())
            })
            .collect::<Vec<_>>()
            .into_par_iter()
            .map(|(i, seed)| {
                let mut r = Rng::new(seed as u64);
                let (asp, src) = match s {
                    Species::Clover => (1.2, 420),
                    Species::LeafLitter => (1.7, 520),
                    Species::Dandelion => (3.0, 420),
                    _ => (2.2, 260),
                };
                Veins::grow(&mut r, asp, src, &|v| outline(s, v, i as u32))
            })
            .collect();
        Look { p: p.clone(), veins, chl }
    }
    fn aspect(&self, slot: usize) -> f32 {
        let s = self.p.species;
        if s.grass() {
            return if slot >= G_SEED { 4.0 } else { 40.0 };
        }
        match s {
            Species::Mushroom => return fungus::aspect(&self.p, slot),
            Species::Cones => return cone::aspect(&self.p, slot),
            _ => {}
        }
        match (s, slot) {
            (_, STEM..PETAL) => 25.0,
            (_, PETAL..MID) => 4.0,
            (_, MID..) => 2.0,
            (Species::Clover, _) => 1.2,
            (Species::LeafLitter, _) => 1.7,
            (Species::Dandelion, _) => 5.0,
            (Species::Plantain, _) => 8.0,
            (Species::Oxtongue, _) => 3.6,
            (Species::Cranesbill, _) => 1.0,
            (Species::StarMoss, _) => 7.0,
            _ => 2.5,
        }
    }
    fn tissue(&self, full: usize, u: f32, v: f32) -> Tissue {
        let p = &self.p;
        match p.species {
            Species::Mushroom => return fungus::tissue(p, full, u, v),
            Species::Cones => return cone::tissue(p, full, u, v),
            Species::Needles => return cone::needle_tissue(p, full, u, v),
            _ => {}
        }
        // The same slot on another sheet is another leaf of the same kind.
        let slot = full % (ROWS * p.species.cols());
        let id = hash3(full as i32, p.seed as i32, 7, 420);
        let (r0, r1, r2) = (unit(id), unit(hash_u32(id ^ 1)), unit(hash_u32(id ^ 2)));
        // Broad leaves: the same scale both ways, or every spot turns into a stripe.
        let broad = slot < STEM && matches!(p.species, Species::Clover | Species::Daisy | Species::Dandelion | Species::LeafLitter | Species::Oxtongue | Species::Cranesbill);
        let q = Vec3::new(u * 1.3, v * self.aspect(slot) * if broad { 2.6 } else { 0.6 }, full as f32 * 7.3);
        let blot = fbm(q * 1.1, 4, 0.6, 421);
        let fine = noise(q * 9.0, 422);
        let shine = lerp(0.62, 0.26, p.wax);
        if p.species.grass() {
            if slot >= G_DEW {
                // Water: clear, smooth, and bright where it gathers the sky.
                let mut t = Tissue::paint(Vec3::new(0.62, 0.66, 0.68), 0.06);
                t.pass = 0.55;
                return t;
            }
            if slot >= G_SEED {
                let ribs = (u * 11.0).cos();
                let straw = hex(0xb8a578).lerp(hex(0x8f9a5a), if p.species == Species::DryGrass { 0.0 } else { 0.95 * (1.0 - r0 * 0.5) });
                let mut t = Tissue::paint(straw * (0.85 + 0.1 * ribs + 0.12 * fine) * lerp(0.75, 1.1, v), 0.6);
                t.height = 0.05 * ribs;
                // The husks of fescue are thin, and glow a little against the sun.
                t.pass = if p.species == Species::Fescue { 0.36 } else { 0.25 };
                return t;
            }
            // Parallel ribs over the vascular bundles, one strong midrib below.
            // Bundles are unevenly spaced and fade in and out along the blade.
            let ribs = (u * PI * (7.0 + 4.0 * r2) + 1.3 * noise(Vec3::new(u * 3.0, v * 1.5, full as f32), 435)).cos() * (0.55 + 0.45 * noise(Vec3::new(u * 4.0, v * 5.0, full as f32 + 9.0), 436));
            let mid = (-(u / 0.09).powi(2)).exp();
            let mut t = Tissue::green(self.chl * (0.55 + 0.8 * r0) * (0.62 + 0.38 * smoothstep(0.0, 0.35, v)) * (1.0 + 0.13 * blot));
            t.chl *= 1.0 - 0.20 * smoothstep(0.35, 1.0, ribs) * (0.5 + r1) - 0.30 * mid;
            t.chl *= 1.0 + 0.06 * noise(Vec3::new(u * 14.0, v * 6.0, full as f32), 423);
            t.height = 0.010 * ribs - 0.06 * mid + 0.004 * fine;
            // Seen from far, a thin blade shows many facets at once, so its glint spreads out.
            t.rough = shine.max(if p.species == Species::Lawn { 0.42 } else { 0.58 }) + 0.08 * fine;
            if (G_STEM..G_SEED).contains(&slot) {
                t.chl *= if p.species == Species::Lawn { 0.85 } else { 0.55 };
                if p.species == Species::DryGrass || unit(hash_u32(id ^ 5)) < p.dryness * 0.8 {
                    t.chl = 1.0;
                    t.brown = 0.22;
                }
                return t;
            }
            // Leaves die from the tip down, along the ribs.
            let die = if slot >= G_DEAD { 1.0 } else if slot >= G_DRY { 0.35 + 0.45 * r1 } else { 0.03 + 0.55 * p.dryness * r1 * r1 };
            let front = 1.0 - die * 1.25 + 0.05 * noise(Vec3::new(u * 7.0, full as f32, 1.0), 424) + 0.03 * blot;
            // In the wet it creeps down rib by rib, and along the edges first.
            let front = front - p.rust * (0.16 * noise(Vec3::new(u * 5.0, v * 2.0, full as f32 + 4.0), 452) + 0.22 * u.abs().powi(3) * die.min(0.5) * 2.0);
            let dead = if slot >= G_DEAD { 1.0 } else { smoothstep(front - 0.02, front + 0.05, v) };
            // A mower tears more than it cuts: the wound dries back a few millimetres, unevenly.
            let torn = if p.species == Species::Lawn && (20..G_DRY).contains(&slot) { smoothstep(0.35, 0.5, r2) * smoothstep(0.0, 0.025, v - 0.788 + 0.045 * r1.powi(4) + 0.035 * noise(Vec3::new(u * 6.0, full as f32, 3.0), 432)) } else { 0.0 };
            let dead = dead.max(torn);
            let turn = smoothstep(front - lerp(0.30, 0.13, p.rust), front, v).max(torn);
            t.chl *= 1.0 - 0.55 * turn;
            t.chl = lerp(t.chl, 0.8, dead);
            t.brown = dead * (0.10 + 1.00 * r2 * r2 + 0.25 * blot.max(0.0) + 0.5 * smoothstep(0.3, 0.7, noise(q * 2.3, 438))) * lerp(0.7, 1.3, v) + 0.45 * torn * r0;
            // A wet blade shines, a dead one hardly.
            t.rough = lerp(lerp(t.rough, 0.36 + 0.06 * fine, p.dew), lerp(0.78, 0.60, p.dew), dead);
            // Wax scatters blue-grey light back from living skin only.
            let wax = p.bloom * (1.0 - dead) * (0.55 + 0.45 * r1);
            if p.rust > 0.0 {
                // Chlorophyll goes first and leaves yellow; then the cell walls dry pink-tan, darker where fungi settle and grey when old.
                let streak = noise(Vec3::new(u * 9.0, v * 5.0, full as f32), 453);
                let mut c = hex(0xc4a698).lerp(hex(0x9c6a52), smoothstep(0.1, 0.9, r2 + 0.5 * streak + 0.3 * blot)).lerp(hex(0x9b8f80), smoothstep(0.55, 1.0, r0 + 0.3 * blot) * 0.8);
                c = c.lerp(hex(0x5b3a28), 0.75 * smoothstep(0.35, 0.75, noise(Vec3::new(u * 1.2, v * 3.4, full as f32 * 7.3), 454) + 0.45 * streak + 0.25 * p.damage));
                c *= 1.0 + 0.22 * streak + 0.10 * ribs;
                let band = turn * (1.0 - dead) * (0.15 + 0.85 * r1 * r1);
                let c = hex(0xa79a3c).lerp(c, dead);
                t.paint = c;
                t.paint_w = p.rust * dead.max(0.8 * band);
                t.pass = 0.28;
            }
            if p.species == Species::DryGrass && slot < G_DRY {
                t.chl *= 2.2;
                t.brown += 0.12 * (1.0 - dead);
            }
            // The sheath at the foot never saw the sun.
            let foot = smoothstep(0.16, 0.0, v);
            t.chl *= 1.0 - 0.8 * foot;
            t.pale = 0.5 * foot * (1.0 - dead) + 0.35 * wax;
            if wax > 0.0 {
                // The wax itself is a cool grey-green, laid over whatever the blade already is.
                let (a, w) = (t.paint_w, 0.48 * wax * (1.0 - foot));
                t.paint = (t.paint * a + hex(0x6d8a78) * w) / (a + w).max(1e-4);
                t.paint_w = a + w - a * w;
            }
            let spot = smoothstep(0.62, 0.75, noise(q * 3.3, 425) + 0.50 * p.damage) * p.damage;
            t.brown += spot * 0.5;
            t.chl *= 1.0 - 0.8 * spot;
            return t;
        }
        let stem = |c: f32| {
            let mut t = Tissue::green(c);
            t.height = 0.004 * (u * 20.0 + 2.0 * noise(Vec3::new(u * 2.0, v * 3.0, full as f32), 439)).cos();
            t.chl *= 1.0 + 0.18 * blot;
            t.rough = 0.6;
            t
        };
        if p.species == Species::Gravel {
            let [a, b, c, d] = super::ground::stone_colors(p.stone);
            let base = hex([a, b, c, d][slot % 4]) * (0.70 + 0.5 * r0);
            let q = Vec3::new(u * 2.2, v * 4.4, full as f32 * 3.1);
            let spot = worley(q * 5.0, 451);
            let mut t = Tissue::paint(base * (1.0 + 0.22 * blot + 0.10 * fine) * lerp(0.72, 1.22, unit(spot.id)), 0.80);
            // Dust and soil cling to one side.
            t.paint = t.paint.lerp(hex(0x6b5a42), smoothstep(0.1, 0.9, fbm(q * 0.8, 3, 0.6, 452) + 0.35) * 0.45);
            t.height = 0.018 * fbm(q * 3.0, 4, 0.6, 453);
            return t;
        }
        match p.species {
            Species::Cranesbill if slot == BUD => Tissue::paint(hex(0x624632), 0.8),
            Species::Cranesbill if slot < STEM => {
                let d = Vec2::new(u, v * 2.0 - 1.0);
                let (r, a) = (d.length(), d.x.atan2(d.y));
                // One vein to each lobe, forking near its end.
                let lobe = a / LOBE;
                let off = (lobe - lobe.round()) * LOBE * r;
                let fork = (off.abs() - 0.32 * (r - 0.42).max(0.0)).abs();
                let line = (-(off / 0.016).powi(2)).exp() * smoothstep(0.75, 0.5, r) + (-(fork / 0.013).powi(2)).exp() * smoothstep(0.40, 0.52, r);
                let mut t = Tissue::green(self.chl * (0.65 + 0.6 * r0) * (1.0 + 0.15 * blot) * (1.0 - 0.35 * line.min(1.0)));
                t.height = -0.010 * line.min(1.0) + 0.006 * blot + 0.002 * fine;
                t.rough = 0.62;
                t.pale = 0.45 + 0.20 * noise(q * 5.0, 455).max(0.0);
                if slot >= OLD {
                    // Some turn clear yellow, others red-brown.
                    let c = if r1 < 0.65 { hex(0xb5a548).lerp(hex(0x9a7c3c), smoothstep(0.2, 0.9, r + 0.5 * blot)) } else { hex(0xa0603a).lerp(hex(0x7a4128), 0.5 + blot) };
                    t.paint = c * (1.0 - 0.18 * line.min(1.0)) * (1.0 + 0.1 * fine);
                    t.paint_w = 1.0;
                    t.pass = 0.35;
                }
                t
            }
            Species::Clover | Species::Daisy | Species::Dandelion | Species::LeafLitter | Species::Oxtongue if slot < STEM => {
                let k = slot % self.veins.len();
                let vein = if p.species == Species::Clover {
                    // Straight side veins that fork near the edge, spaced unevenly.
                    let x = v * (17.0 + 4.0 * r1) - u.abs().powf(1.25) * (6.0 + 1.5 * r0) + 0.5 * noise(Vec3::new(u * 2.5, v * 5.0, full as f32), 431);
                    let line = (-(((x - x.floor()) - 0.5) / 0.085).powi(2)).exp() * (0.35 + 0.65 * noise(q * 2.0, 440).abs()) * smoothstep(1.0, 0.6, u.abs());
                    (0.75 * line).max(0.40 * self.veins[k].at(u, v)).max((-(u / 0.026).powi(2)).exp() * lerp(1.0, 0.45, v))
                } else if p.species == Species::LeafLitter {
                    // Oak, birch and beech: straight side veins at about 45 degrees, with a fine grown net between them.
                    let x = v * (6.0 + 3.0 * r1) - u.abs().powf(1.15) * (2.6 + 0.8 * r0) + 0.45 * noise(Vec3::new(u * 1.5, v * 3.0, full as f32), 437);
                    let line = (-(((x - x.floor()) - 0.5) / lerp(0.060, 0.026, u.abs())).powi(2)).exp() * smoothstep(1.0, 0.7, u.abs());
                    (0.80 * line).max((-(u / lerp(0.036, 0.014, v)).powi(2)).exp()).max(0.50 * self.veins[k].at(u, v))
                } else {
                    self.veins[k].at(u, v)
                };
                let mut t = Tissue::green(self.chl * (0.72 + 0.5 * r0) * (1.0 + 0.16 * blot + 0.05 * fine));
                let contrast = match p.species { Species::Clover => 0.42, Species::Dandelion => 0.14, _ => 0.30 };
                t.chl *= 1.0 - contrast * vein;
                // The blade puffs up between veins.
                t.height = 0.013 * (1.0 - vein) + 0.010 * blot + 0.003 * fine;
                t.rough = shine + 0.10 * fine.abs();
                if p.species == Species::Clover {
                    // The pale chevron.
                    let line = v - 0.50 + 0.42 * u.abs().powf(1.5);
                    let broken = 0.97 + 0.45 * noise(q * 6.0, 441);
                    t.pale = (-((line + 0.025 * blot) / 0.083).powi(2)).exp() * (0.62 + 0.38 * r2) * smoothstep(1.0, 0.65, u.abs()) * broken.clamp(0.0, 1.0);
                    // Skin cells scatter the glint: clover is matte, with small broken lights.
                    let cells = noise(q * 26.0, 442);
                    let ripple = noise(q * 8.0, 443);
                    t.rough = 0.60 + 0.10 * ripple;
                    t.chl *= 1.0 + 0.10 * ripple + 0.05 * cells;
                    t.height = -0.0060 * vein + 0.0030 * ripple + 0.0009 * cells + 0.006 * blot;
                }
                if p.species == Species::Dandelion {
                    let rib = (-(u / 0.055).powi(2)).exp();
                    t.chl *= 1.0 - 0.40 * rib;
                    t.pale = 0.15 * rib;
                    t.height += 0.03 * rib;
                }
                if p.species == Species::Oxtongue {
                    let rib = (-(u / 0.075).powi(2)).exp();
                    // Every bristle stands on a pale blister.
                    let w = worley(q * 5.5, 456);
                    let blister = smoothstep(0.30, 0.12, w.f1) * smoothstep(0.35, 0.6, unit(w.id));
                    t.chl *= 1.0 - 0.60 * rib - 0.45 * blister;
                    t.pale = 0.30 + 0.35 * rib + 0.35 * blister;
                    t.rough = 0.62;
                    t.height += 0.02 * rib + 0.012 * blister;
                    if slot >= OLD {
                        // Winter rot: yellow first, then black and wet.
                        let rot = 0.8 * v + 0.9 * fbm(q * 0.9, 3, 0.6, 457) + 0.35 * r1;
                        t.paint = hex(0xa8984a).lerp(hex(0x8d6a4a), 0.5 + fine).lerp(hex(0x241a18), smoothstep(0.45, 0.62, rot));
                        t.paint_w = smoothstep(0.05, 0.35, rot);
                        t.pass = 0.1;
                    }
                    return t;
                }
                if p.species == Species::LeafLitter {
                    // Tannin browns a leaf within weeks. Then fungi eat the brown and leave it grey, patch by patch.
                    let edge = (u.abs() / outline(p.species, v, k as u32).max(0.05)).min(1.2);
                    let years = r0;
                    let patch = fbm(q * 1.5, 4, 0.62, 444);
                    let mottle = fbm(q * 6.0, 3, 0.65, 445);
                    let tan = hex(0x9c7f58).lerp(hex(0x8a5f3c), r1);
                    let brown = hex(0x5f4634).lerp(hex(0x6d5a48), r2);
                    let grey = hex(0x7d746b).lerp(hex(0x5b524b), r1);
                    let mut c = tan.lerp(brown, smoothstep(0.0, 0.55, years + 0.45 * patch));
                    c = c.lerp(grey, smoothstep(0.35, 0.95, years + 0.6 * mottle + 0.35 * patch) * 0.85);
                    c = c.lerp(hex(0x2e2620), smoothstep(0.45, 0.95, 0.75 * noise(q * 3.1, 446) + 0.5 * mottle + 0.35 * years) * 0.75);
                    c = c.lerp(hex(0x46362a), 0.45 * smoothstep(0.75, 1.05, edge + 0.2 * mottle));
                    // Specks of mould and frass.
                    c *= 1.0 - 0.55 * smoothstep(0.62, 0.74, noise(q * 13.0, 434));
                    c *= 1.0 + 0.16 * fine + 0.10 * noise(q * 30.0, 447);
                    // A leaf that fell this month is still red-brown.
                    c = c.lerp(hex(0x744a36).lerp(hex(0x4c2c22), smoothstep(-0.3, 0.6, patch + 0.6 * (r1 - 0.5))) * (1.0 + 0.2 * mottle), p.redness);
                    // Veins stay a little darker and sink in as the leaf dries.
                    c *= 1.0 - 0.42 * vein;
                    t.paint = c * 0.92;
                    t.paint_w = 1.0;
                    t.pass = 0.16;
                    t.rough = 0.78 + 0.08 * mottle;
                    let cells = worley(q * 9.0, 433);
                    t.height = -0.0085 * vein + 0.0018 * smoothstep(0.0, 0.25, cells.f2 - cells.f1) + 0.007 * blot + 0.0025 * mottle;
                    return t;
                }
                if matches!(p.species, Species::Daisy | Species::Dandelion) {
                    t.chl *= 0.94 + 1.10 * r1;
                }
                let old = slot >= OLD;
                let edge = (u.abs() / outline(p.species, v, k as u32).max(0.05)).min(1.2);
                let die = if old { 0.55 } else { p.dryness * (0.08 + 0.50 * r2.powi(4)) };
                let brown = smoothstep(1.0 - die, 1.15 - die * 0.6, 0.6 * edge + 0.45 * v + 0.35 * blot);
                t.chl *= 1.0 - if old { 0.75 } else { 0.0 } - 0.2 * brown;
                t.brown = brown * 0.55;
                let spot = smoothstep(0.60, 0.72, noise(q * 5.0, 427) + 0.55 * p.damage * r1) * p.damage;
                t.brown += 0.9 * spot;
                t.chl *= 1.0 - 0.8 * spot;
                t
            }
            Species::Plantain if slot < STEM => {
                // Five strong veins run base to tip.
                let w = outline(p.species, v, 0).max(0.1);
                let x = u / w;
                let rib = (0..5).map(|i| (-((x - (i as f32 - 2.0) * 0.37) / 0.045).powi(2)).exp()).fold(0f32, f32::max);
                let net = noise(Vec3::new(x * 9.0, v * 34.0, full as f32), 428);
                let mut t = Tissue::green(self.chl * (1.02 + 0.55 * r0) * (1.0 + 0.15 * blot) * (1.0 - 0.26 * rib));
                t.height = -0.09 * rib + 0.012 * net;
                t.rough = shine + 0.1;
                let old = slot >= OLD;
                let tip = smoothstep(if old { 0.35 } else { 0.97 }, if old { 0.75 } else { 1.05 }, v + 0.12 * blot);
                t.brown = 0.55 * tip;
                t.chl *= 1.0 - 0.9 * tip;
                t
            }
            Species::StarMoss | Species::FeatherMoss if slot < STEM => {
                let old = slot >= OLD;
                let mid = (-(u / 0.22).powi(2)).exp();
                let mut t = Tissue::green(self.chl * (0.55 + 0.9 * r0) * (1.0 - 0.35 * v));
                t.chl *= 1.0 - 0.2 * mid;
                t.height = -0.1 * mid;
                t.rough = if p.species == Species::StarMoss { 0.5 } else { 0.62 };
                t.brown = if old { 0.35 + 0.5 * r1 } else { 0.05 + 0.14 * r1 * r1 };
                if p.species == Species::FeatherMoss && !old {
                    // Mature shoots retain chlorophyll. The youngest tips are yellow-green.
                    let (chlorophyll, brown) = [(1.75, 0.32), (1.35, 0.15), (0.88, 0.055)][slot / 4];
                    t.chl = lerp(t.chl, self.chl * chlorophyll * (0.90 + 0.2 * r0) * (1.0 - 0.18 * v), 0.5);
                    t.brown = lerp(t.brown, brown * (0.7 + 0.6 * r1), 0.5);
                }
                if old {
                    t.chl *= 0.3;
                }
                t
            }
            Species::Fern if slot < STEM => {
                let mid = (-(u / 0.10).powi(2)).exp();
                let side = ((v * 14.0 - u.abs() * 1.1) * TAU).cos();
                let mut t = Tissue::green(self.chl * (0.75 + 0.45 * r0) * (1.0 - 0.3 * mid) * (1.0 - 0.10 * smoothstep(0.6, 1.0, side)));
                t.height = -0.06 * mid - 0.02 * smoothstep(0.6, 1.0, side);
                t.rough = shine + 0.15;
                if slot >= OLD {
                    // Chlorophyll retreats from the leaflet tips first. Slots
                    // farther up a spent frond represent later stages of decay.
                    let age = (slot - OLD) as f32 / 3.0;
                    let dry = smoothstep(0.18, 0.96, v + age * 0.65 + 0.17 * blot);
                    t.chl *= 1.0 - 0.91 * dry;
                    t.brown = (0.9 + age + 0.35 * blot) * dry;
                    t.paint = hex(0x75412a).lerp(hex(0xb68546), r0);
                    t.paint_w = dry * (0.45 + 0.46 * age);
                }
                t
            }
            Species::Fern if slot < PETAL => {
                let mut t = stem(self.chl * (0.82 + 0.25 * r0));
                t.brown = 0.6 * smoothstep(0.22, 0.0, v);
                t
            }
            Species::Fern if slot < BUD => {
                let mut t = stem(self.chl);
                t.paint = hex(0x865431);
                t.paint_w = smoothstep(0.08, 0.78, v);
                t
            }
            Species::Fern => Tissue::paint(hex(0x392519).lerp(hex(0x79502f), 0.55 * v + 0.35 * r0), 0.84),
            Species::Heather if slot < STEM => {
                let mut t = Tissue::green(self.chl * (1.65 + 0.85 * r0));
                t.brown = if slot >= OLD { 0.6 } else { 0.08 * r1 };
                t.paint = hex(0x71816a);
                t.paint_w = if slot >= OLD { 0.0 } else { 0.26 + 0.13 * r1 };
                t.rough = 0.5;
                t
            }
            Species::Heather | Species::Twigs | Species::LeafLitter if slot < PETAL => {
                // Bark: ridged and lenticelled.
                let ridge = fbm(Vec3::new(u * 7.0, v * 22.0, full as f32), 3, 0.5, 429);
                let mut t = Tissue::paint(hex(0x5d4c3c).lerp(hex(0x8b7f70), r0 * 0.7 + 0.25 * ridge) * (1.0 + 0.35 * ridge), 0.88);
                t.height = 0.10 * ridge;
                t
            }
            Species::Plantain if slot < PETAL => stem(self.chl * (0.82 + 0.13 * r1)),
            Species::Cranesbill if slot < PETAL => {
                let mut t = stem(self.chl * (0.41 + 0.19 * r0));
                t.paint = hex(0x995939);
                t.paint_w = (0.26 + 0.42 * r1) * smoothstep(0.64, 0.0, v);
                t
            }
            Species::Clover if slot < PETAL => {
                // Anthocyanin is strongest in the creeping stem and at the
                // base of each petiole, fading towards the leaf.
                let mut t = stem(self.chl * (0.61 + 0.18 * r1));
                let red = if slot == STEM + 1 { 0.78 } else { 0.32 * smoothstep(0.46, 0.0, v) };
                t.paint = hex(0x793d35).lerp(hex(0xa6654e), r0);
                t.paint_w = (red + 0.12 * blot).clamp(0.0, 1.0);
                t
            }
            _ if slot < PETAL => stem(if p.species == Species::Dandelion { 9.0 } else if p.species == Species::StarMoss { 6.0 } else { 14.0 }),
            _ if slot < MID => {
                let ridge = (u * 9.0).cos();
                let (c, rough) = match p.species {
                    Species::Daisy => (hex(0xeeece6).lerp(hex(0xd9a3b4), smoothstep(0.8, 1.0, v) * r1 * 0.6), 0.6),
                    Species::Dandelion => (hex(0xe9b50c).lerp(hex(0xf2cf2e), v), 0.55),
                    Species::Clover if slot >= PETAL + 4 => (hex(0x8d5f45).lerp(hex(0xc99a80), v) * (0.8 + 0.4 * r0), 0.8),
                    Species::Clover => (hex(0xd9ae8e).lerp(hex(0xfffaee), smoothstep(0.0, 0.42, v)).lerp(hex(0xf3cabb), 0.5 * r1 * r1).lerp(hex(0xb48a66), smoothstep(1.0 - 0.6 * r2 * r2, 1.05, v) * r2), 0.55),
                    Species::Heather => (hex(0xa86a98).lerp(hex(0xc796b8), v), 0.6),
                    _ => (hex(0xcfc7a5), 0.6),
                };
                let mut t = Tissue::paint(c * (0.92 + 0.08 * ridge), rough);
                // Light bounces between crowded petals and comes back out, so a flower head reflects more than one petal does.
                t.pass = if p.species == Species::Clover { 0.30 } else { 0.12 };
                t.height = if p.species == Species::Clover { 0.006 } else { 0.05 } * ridge;
                t
            }
            _ if slot < BUD => {
                let c = match p.species {
                    Species::Daisy => hex(0xe3980b).lerp(hex(0xffda30), 0.38 * r0 + 0.62 * v),
                    Species::Plantain => hex(0x4a3a24).lerp(hex(0x6b5a35), v),
                    _ => hex(0xd19a12).lerp(hex(0xe6bd2a), v),
                };
                Tissue::paint(c * (0.9 + 0.15 * fine), 0.7)
            }
            _ => {
                let c = match p.species {
                    Species::StarMoss => hex(0x8a5a2c),
                    // The calyx is pale green with a red flush at the teeth.
                    Species::Clover => hex(0x9fae6c).lerp(hex(0xb98a78), smoothstep(0.45, 1.0, v) * (0.3 + 0.6 * r1)),
                    _ => hex(0x6f7a3c),
                };
                Tissue::paint(c * (0.9 + 0.2 * fine), 0.65)
            }
        }
    }
}

/// `full` keeps every part even at low detail, so the plant still fills the same outline.
fn build(p: &CoverParams, rng: &mut Rng, detail: f32, full: bool) -> MeshData {
    let s = p.species;
    let dens = p.density;
    let n = |base: f32| (base * dens).round().max(1.0) as usize;
    match s {
        Species::Lawn | Species::Meadow | Species::DryGrass | Species::Fescue | Species::RoughGrass => grass(p, rng, detail, full),
        Species::Clover => {
            let mut b = maker(p, detail, full, 0.09 * p.height, 1.6);
            let far = detail <= LOD_DETAIL[2];
            let distant = detail == LOD_DETAIL[3];
            if detail > 0.5 || far {
                b.share = 1.0;
            }
            // Smooth the centreline before sampling it at any level. The
            // nodes and their leaves then stay in place as the mesh changes.
            let smooth = |points: &[Vec3]| {
                let mut curve = points.to_vec();
                for i in 1..points.len() - 1 {
                    curve[i] = points[i] * 0.5 + (points[i - 1] + points[i + 1]) * 0.25;
                }
                curve
            };
            let close = detail == LOD_DETAIL[0];
            let sample = |path: &[Vec3], stride: usize| {
                if !close { return path.iter().step_by(stride).copied().collect::<Vec<_>>(); }
                let mut curve = vec![path[0]];
                for j in 0..path.len() - 1 {
                    // Halfway along a cubic with shared tangents at each node.
                    let a = path[j.saturating_sub(1)];
                    let b = path[j];
                    let c = path[j + 1];
                    let d = path[(j + 2).min(path.len() - 1)];
                    curve.extend([(b + c) * 0.5 + (c - a - d + b) / 16.0, c]);
                }
                curve
            };
            // Three runners from one root, then branches from their middle
            // nodes. Even the coarsest curve passes through every fork.
            let mut nodes: Vec<Vec3> = vec![];
            let mut heading = Vec::new();
            let mut root_angle = 0.0;
            for i in 0..7 {
                let mut r = rng.fork();
                let parent = (i as usize).saturating_sub(3) % 3;
                let start = if i < 3 { Vec3::ZERO } else { nodes[parent * 9 + 4] };
                let mut turn = match i {
                    0 => r.range(0.0, TAU),
                    1 | 2 => root_angle + i as f32 * TAU / 3.0 + r.range(-0.35, 0.35),
                    _ => heading[parent] + if i == 6 { -1.12 } else { 1.12 },
                };
                if i == 0 { root_angle = turn; }
                let mut points = vec![start];
                for j in 1..=8 {
                    let step = r.range(0.010, 0.018) * if i < 3 { 0.83 } else { 0.68 };
                    let q = points[j - 1] + Vec3::new(turn.cos(), 0.0, turn.sin()) * step;
                    if j == 4 { heading.push(turn); }
                    turn += r.normal() * 0.24;
                    let rise = if j == 8 { -0.00045 } else if j % 2 == 0 { 0.0 } else { r.range(0.0003, 0.0016) };
                    points.push(Vec3::new(q.x, rise, q.z));
                }
                let path = smooth(&points);
                nodes.extend(&path);
                if far || b.keep(i) {
                    let runner = sample(&path, if distant { 4 } else if far { 2 } else { 1 });
                    let radius = if distant { 0.00106 } else if far { 0.0012 } else { 0.0010 };
                    b.tube(&runner, radius, radius * 0.78, STEM + 1, 4);
                }
            }
            let rooted = |path: Vec<Vec3>| {
                let mut curve = smooth(&path);
                curve.insert(0, path[0] - Vec3::Y * 0.005);
                curve
            };
            for i in 0..n(30.0) {
                let mut r = rng.fork();
                // End a runner at a rooted leaf rather than leaving a bare stub.
                let node = if i < 28 {
                    let j = [8, 3, 6, 1][i / 7];
                    nodes[9 * (i % 7) + j]
                } else { nodes[r.int(nodes.len())] };
                let h = r.log_normal(0.052, 0.38) * p.height;
                let (turn, lean, bend) = (r.range(0.0, TAU), r.range(0.35, 1.25), r.range(-1.7, -0.2));
                let path = rooted(b.stem_path(node, turn, lean, h, bend, 7, &mut r));
                if !b.keep(i as u32) {
                    continue;
                }
                b.flip(i as u32);
                b.stand(i as u32);
                let radius = r.range(0.00069, 0.00083);
                let stalk = sample(&path, if distant { 8 } else if far { 2 } else { 1 });
                let radius = if distant { radius * 1.12 } else if far { radius * 1.20 } else { radius };
                b.tube(&stalk, radius, radius * 0.68, STEM, 4);
                let top = *path.last().unwrap();
                let size = r.log_normal(0.0160, 0.19) * p.width * b.fat();
                let breadth = if distant { 1.23 } else if far { 1.03 } else { 1.0 };
                b.bites = p.damage * 0.75;
                // Three leaflets on one point, held out to the light. In strong sun they fold up along the midrib.
                let face = (Vec3::Y + r.dir() * 0.42).normalize();
                let (fx, fz) = basis(face);
                let spin = r.range(0.0, TAU);
                let slot = if r.chance(p.dryness * 0.16) { OLD + r.int(4) } else { r.int(12) };
                let shut = if r.chance(0.22) { r.range(0.5, 1.1) } else { r.range(0.04, 0.34) };
                let lift = r.range(-0.12, 0.10) + 0.5 * shut;
                for k in 0..3 {
                    let a = spin + k as f32 * TAU / 3.0 + r.normal() * 0.09;
                    let d = (fx * a.cos() + fz * a.sin() + face * (lift + r.normal() * 0.10)).normalize();
                    let up = (face - d * face.dot(d) + r.dir() * 0.12).normalize();
                    let shape = Leaflet { fold: shut * r.range(0.75, 1.25), cup: r.range(-0.22, 0.20), wave: r.range(0.10, 0.45), droop: r.range(-0.12, 0.42) * p.droop, teeth: r.range(0.030, 0.055), notch: r.range(0.0, 0.07), crumple: 1.0, lobed: false, torn: 0.0 };
                    b.leaflet(top + d * 0.0008, d, up, size * r.range(0.93, 1.05), size * r.range(0.86, 0.98) * breadth, &shape, slot, r.u32(), &clover_outline);
                }
            }
            for f in 0..(p.flowers * 2.6 * rng.f()) as usize {
                let mut r = rng.fork();
                let node = nodes[r.int(nodes.len())];
                let (t, h) = (r.range(0.0, TAU), r.range(0.07, 0.11) * p.height);
                let path = rooted(b.stem_path(node, t, r.range(0.05, 0.3), h, r.range(-0.2, 0.25), 7, &mut r));
                b.flip(f as u32 ^ 0x77);
                b.stand(f as u32 ^ 0x77);
                b.tube(&sample(&path, 1), 0.00094, 0.00072, STEM, 5);
                let top = *path.last().unwrap();
                let axis = (top - path[path.len() - 2]).normalize_or(Vec3::Y);
                let (ax, az) = basis(axis);
                // A head is a crowd of small pea flowers on a short axis. They open from below, and the spent ones fold down.
                let m = (r.range(52.0, 70.0) * b.share) as usize;
                let age = r.f().powf(1.4);
                b.bites = 0.0;
                for i in 0..m {
                    // 0 at the top of the head, 1 at its foot.
                    let q = (i as f32 + 0.5) / m as f32;
                    let spent = smoothstep(1.02 - age * 0.60, 1.10 - age * 0.45, q + 0.05 * r.normal());
                    let a = i as f32 * GOLDEN + r.normal() * 0.12;
                    // Young flowers stand up, open ones spread, spent ones hang along the stem.
                    let tilt = lerp(0.10 + 1.55 * q.powf(0.70), 2.5, spent) + r.normal() * 0.13;
                    let ring = ax * a.cos() + az * a.sin();
                    let dir = (axis * tilt.cos() + ring * tilt.sin()).normalize();
                    let up = (axis * tilt.sin() - ring * tilt.cos()).normalize();
                    let root = top + axis * (0.0045 * (1.0 - q)) + ring * 0.0007;
                    let len = 0.0108 * r.range(0.86, 1.10) * lerp(0.80, 1.0, smoothstep(0.0, 0.3, q)) * lerp(1.0, 0.9, spent);
                    let fat = b.fat() * r.range(0.9, 1.12);
                    let slot = if spent > 0.5 { PETAL + 4 + r.int(2) } else { PETAL + r.int(4) };
                    b.flip(r.u32());
                    if far {
                        // One folded petal stands in for the calyx, keel and banner.
                        let bud = BUD + r.int(2);
                        let open = lerp(r.range(-0.55, 0.05), 0.25, spent);
                        let seed = r.u32();
                        b.scale(root, dir, up, len * 0.39, 0.0016 * fat, bud, 0.0);
                        b.leaf(root + dir * (len * 0.30), dir, up, len * 0.76, 0.0031 * fat, open, -0.5, 0.08, slot, if distant { 2 } else { 4 }, 0, &|v| (0.5 + v).min(1.0), seed);
                        continue;
                    }
                    // Stalk and calyx: a thin green cup.
                    b.pod(root, dir, up, len * 0.46, Vec2::splat(0.00075 * fat), 0.0, BUD + r.int(2), &|v| lerp(0.35, 1.0, smoothstep(0.25, 0.9, v)));
                    // Keel and wings, closed around each other.
                    let slim = lerp(1.0, 0.72, spent);
                    b.pod(root + dir * (len * 0.30), dir, up, len * 0.62, Vec2::new(0.00074, 0.00100) * fat * slim, 0.05, slot, &|v| lerp(0.55, 1.0, smoothstep(0.0, 0.55, v)) * (1.0 - v.powi(5)).max(0.0).sqrt());
                    // The banner folds over them like a roof and lifts at its rounded end.
                    let (v0, i0) = (b.m.pos.len(), b.m.idx.len());
                    let open = lerp(r.range(-0.55, 0.05), 0.25, spent);
                    b.leaf(root + dir * (len * 0.32) + up * (0.0007 * fat), dir, up, len * 0.76, 0.0024 * fat * slim, open, -0.85, 0.08, slot, 8, 2, &|v| lerp(0.45, 1.0, smoothstep(0.05, 0.62, v)) * (1.0 - ((v - 0.62) / 0.38).max(0.0).powi(2)).max(0.0).sqrt(), r.u32());
                    b.plump(v0, i0, dir, 0.12);
                }
            }
            b.m
        }
        Species::Cranesbill => cranesbill(p, rng, detail, full),
        Species::Daisy | Species::Dandelion | Species::Plantain | Species::Oxtongue => rosette(p, rng, detail, full),
        Species::StarMoss => {
            let mut b = maker(p, detail, full, 0.035 * p.height, 3.2);
            let far = detail <= LOD_DETAIL[2];
            // Keep the same shoots and their seed capsules. Thin the spiral on each
            // shoot, still drawing all random numbers so the next part stays put.
            if far { b.share = 1.0; }
            for i in 0..n(150.0) {
                let mut r = rng.fork();
                let at = r.disc() * s.radius() * 1.12;
                let edge = at.length() / s.radius();
                let h = r.log_normal(0.027, 0.18) * p.height * (1.0 - 0.35 * edge * edge);
                let (turn, lean) = (at.y.atan2(at.x), 0.35 * edge + r.f() * 0.2);
                let path = b.stem_path(Vec3::new(at.x, -0.004, at.y), turn, lean, h, 0.0, 3, &mut r);
                if !b.keep(i as u32) {
                    continue;
                }
                let k = b.fat();
                let leaves = (26.0 * b.share) as usize;
                for l in 0..leaves {
                    let v = (l as f32 + 0.5) / leaves as f32;
                    let x = 0.35 + 0.65 * v;
                    let f = x * 3.0;
                    let j = (f as usize).min(2);
                    let c = path[j].lerp(path[j + 1], f - j as f32);
                    let axis = (path[j + 1] - path[j]).normalize_or(Vec3::Y);
                    let (fx, fz) = basis(axis);
                    let a = l as f32 * GOLDEN + r.normal() * 0.1;
                    // Lower leaves spread flat; the crown stays closed.
                    let open = lerp(1.45, 0.45, v.powf(1.8)) * lerp(1.0, 0.55, p.dryness);
                    let d = ((fx * a.cos() + fz * a.sin()) * open.sin() + axis * open.cos()).normalize();
                    let slot = if v < 0.25 { OLD + r.int(4) } else { r.int(12) };
                    let length = 0.0072 * r.range(0.8, 1.15) * p.width;
                    if far {
                        let count = if detail == LOD_DETAIL[2] { 15 } else { 7 };
                        let phase = hash_u32(i as u32) as usize % leaves;
                        let rank = |j| (j * count + phase) / leaves;
                        if rank(l) != rank(l + 1) {
                            b.pointed(c, d, axis, length, 0.00121 * leaves as f32 / count as f32, slot, -0.10);
                        }
                    } else {
                        b.scale(c, d, axis, length, 0.0011 * k, slot, -0.10);
                    }
                }
                if r.chance(p.flowers * 0.07) {
                    let top = path[3];
                    let q = b.stem_path(top, turn, 0.15, 0.03 * p.height, 0.4, 4, &mut r);
                    if far {
                        b.tube(&[q[0], q[4]], 0.00025, 0.0002, BUD, 3);
                    } else {
                        b.tube(&q, 0.00025, 0.0002, BUD, 3);
                    }
                    let e = q[4];
                    b.tube(&[e, e + Vec3::Y * 0.0018, e + Vec3::Y * 0.0036], 0.0009, 0.0006, BUD + 1, 5);
                }
            }
            b.m
        }
        Species::FeatherMoss => {
            let mut b = maker(p, detail, full, 0.016 * p.height, 3.4);
            let compressed = LOD_DETAIL[1..].contains(&detail);
            if compressed { b.share = 1.0; }
            // From across the garden a whole spray is a few pixels wide: one tapered triangle.
            let sprays = compressed && detail <= LOD_DETAIL[2];
            let last = detail == LOD_DETAIL[3];
            for i in 0..n(95.0) {
                let mut r = rng.fork();
                let at = r.disc() * s.radius();
                let turn = r.range(0.0, TAU);
                let len = r.log_normal(0.030, 0.25) * p.width;
                let y = r.range(0.0002, 0.0025) * p.height;
                let lean = r.range(1.03, 1.38);
                let path = b.stem_path(Vec3::new(at.x, y, at.y), turn, lean, len, r.range(-0.2, 0.7), 6, &mut r);
                if !b.keep(i as u32) {
                    continue;
                }
                let up = Vec3::Y;
                if detail == FAR_SHADOW {
                    // Every second shoot, wide enough for its neighbour and all their sprays.
                    if i % 2 == 0 {
                        let to = path[6] - path[0];
                        b.pointed(path[0], to.normalize_or(Vec3::X), up, to.length() + 0.004, 0.013, 0, 0.0);
                    }
                    continue;
                }
                // Keep pigment coherent along a shoot, with fresh growth at its end.
                let growth = 0.36 * at.length() / s.radius() + 0.36 * unit(hash_u32(at.x.to_bits() ^ at.y.to_bits()));
                let twig = |b: &mut Builder, a: Vec3, d: Vec3, len: f32, r: &mut Rng, scale: f32, progress: f32| {
                    // Leaves overlap like roof tiles and hook downwards.
                    let m = ((len / 0.0011) * b.share).max(3.0) as usize;
                    let side = d.cross(up).normalize_or(Vec3::X);
                    let mut pick = 0;
                    for l in 0..m {
                        let v = l as f32 / m as f32;
                        let c = a + d * (len * v) - Vec3::Y * (v * v * len * 0.25);
                        let sgn = [1.0, -1.0, 0.0][l % 3];
                        // The overlapping leaves sweep to one side and turn down at the tip.
                        let q = (d + side * (sgn * 0.54 + 0.18 * v) + up * if sgn == 0.0 { 0.27 } else { 0.10 }).normalize();
                        let fresh = growth + 0.32 * progress;
                        let band = if fresh < 0.44 { 0 } else if fresh < 0.67 { 4 } else { 8 };
                        let sl = if r.chance(0.12 + 0.3 * p.dryness) { OLD + r.int(4) } else { band + r.int(12) % 4 };
                        if sprays {
                            // Draw for every leaf, so the next spray stays put. One of them gives the spray its colour.
                            if l == m / 2 { pick = sl; }
                            continue;
                        }
                        let length = 0.0035 * scale * (1.0 - 0.28 * v);
                        // Preserve the full close-up spray. Bias the sparse leaves
                        // toward the base so tips stay distinct in a group.
                        let taper = if compressed { 1.10 - 0.37 * progress * progress - 0.065 * v } else { 1.0 };
                        if !compressed || (detail == LOD_DETAIL[1] && l % 4 == 0) {
                            b.scale(c, q, up, length, 0.00105 * scale * b.fat() * taper, sl, -0.34);
                        } else {
                            b.pointed(c, q, up, length, 0.00105 * scale * taper, sl, -0.34);
                        }
                    }
                    pick
                };
                for k in 0..6 {
                    let (a, c) = (path[k], path[k + 1]);
                    let d = (c - a).normalize_or(Vec3::X);
                    let v = k as f32 / 6.0;
                    let taper = 1.10 - 0.37 * v * v;
                    let slot = twig(&mut b, a, d, (c - a).length(), &mut r, 1.0, v);
                    if sprays && (!last || k % 3 == 0) {
                        let to = path[if last { k + 3 } else { k + 1 }] - a;
                        b.pointed(a, to.normalize_or(d), up, to.length() + 0.0026, if last { 0.0027 } else { 0.0022 } * taper, slot, -0.06);
                    }
                    let side = d.cross(up).normalize_or(Vec3::X);
                    for sg in [-1.0, 1.0] {
                        for h in 0..2 {
                            let o = a.lerp(c, h as f32 * 0.5);
                            let l = 0.0085 * (1.0 - 0.75 * v) * r.range(0.7, 1.2);
                            let out = (d * 0.55 + side * sg + up * r.range(-0.1, 0.25)).normalize();
                            let slot = twig(&mut b, o, out, l, &mut r, 0.8, v);
                            if sprays && (!last || h == 0) {
                                // Leaves turn every way. Rolling the sprays keeps the mat as lively in low sun.
                                let roll = Quat::from_axis_angle(out, 0.7 * (unit(hash_u32(o.x.to_bits() ^ l.to_bits())) - 0.5));
                                let (from, width) = if last { (a.lerp(c, 0.25), 0.0026) } else { (o, 0.0013) };
                                b.pointed(from, out, roll * up, l + 0.0022, width * taper, slot, -0.22);
                            }
                        }
                    }
                }
            }
            b.m
        }
        Species::Fern => {
            let mut b = maker(p, detail, full, 0.30 * p.height, 1.1);
            let mature = n(8.0);
            let fronds = mature + n(2.0);
            let turn0 = rng.range(0.0, TAU);
            // A mound of old leaf bases under the emerging stipes.
            let (cols, rings, scales) = if detail > 0.9 { (14, 4, 48) }
                else if detail > 0.5 { (10, 3, 24) }
                else if detail > 0.2 { (8, 2, 12) } else { (6, 2, 0) };
            b.surface_grid(cols, rings, BUD, Vec3::Y, true, &|u, v| {
                let a = TAU * u;
                let radius = 0.009 * (v * PI * 0.5).sin();
                let y = 0.011 * (v * PI * 0.5).cos() - 0.0055;
                (Vec3::new(radius * a.cos(), y, radius * a.sin()), Vec2::new(u * 2.0 - 1.0, 1.0 - v), 1.0)
            });
            for k in 0..scales {
                let a = turn0 + k as f32 * GOLDEN;
                let ray = Vec3::new(a.cos(), 0.0, a.sin());
                let q = (k as f32 + 0.5) / scales as f32;
                let base = ray * (0.008 * (1.0 - q * q).sqrt()) + Vec3::Y * (0.010 * q - 0.0055);
                b.scale(base, (Vec3::Y + ray * (1.1 - q)).normalize(), ray, 0.007 + 0.002 * a.sin(), 0.0035, BUD + k % 4, 0.1);
            }
            let paths: Vec<_> = (0..fronds).map(|i| {
                let mut r = rng.fork();
                let turn = turn0 + i as f32 * GOLDEN;
                // Younger fronds rise through the mature canopy at different heights.
                let young = i >= mature;
                let length = if !young { 0.33 } else if i == mature { 0.21 } else { 0.145 };
                let len = r.log_normal(length, 0.18) * p.height;
                let old = !young && r.chance(p.dryness * 0.35);
                let mut path = b.stem_path(Vec3::new(turn.cos(), 0.0, turn.sin()) * 0.0015, turn, if young { r.range(0.18, 0.40) } else { r.range(0.25, 0.65) + if old { 0.7 } else { 0.0 } }, len, r.range(0.4, 1.6) * p.droop, 22, &mut r);
                if old {
                    // A dry tip rolls back up from the litter.
                    for (j, point) in path.iter_mut().enumerate() {
                        let q = j as f32 / 22.0;
                        point.y += len * (0.015 * q + 0.080 * q.powi(3));
                    }
                }
                let peak = path.iter().map(|p| p.y).fold(0.0, f32::max);
                (path, peak, len, old, r)
            }).collect();
            let mut heights: Vec<_> = paths.iter().map(|p| p.1).collect();
            heights.sort_by(|a, b| b.total_cmp(a));
            for (i, (path, peak, len, old, mut r)) in paths.into_iter().enumerate() {
                b.bites = p.damage * 0.6;
                b.stand(i as u32);
                // Keep every attachment at the same place. Save triangles across each
                // leaflet and along the stalk instead of opening holes through the frond.
                let ribbon = LOD_DETAIL[1..].contains(&detail);
                let stem = if old { MID } else { STEM } + r.int(2);
                let upright = peak >= heights[2.min(fronds - 1)];
                let young = i >= mature;
                if detail == LOD_DETAIL[3] {
                    let coarse = [0, 4, 8, 12, 16, 19, 22].map(|j| path[j]);
                    b.tube(&coarse, 0.0016, 0.0004, stem, 3);
                } else if young && detail == LOD_DETAIL[2] {
                    let coarse = [0, 3, 6, 9, 12, 14, 16, 18, 20, 22].map(|j| path[j]);
                    b.tube(&coarse, 0.0016, 0.0004, stem, 3);
                } else if ribbon {
                    let coarse: Vec<_> = path.iter().step_by(2).copied().collect();
                    b.tube(&coarse, 0.0016, 0.0004, stem, 3);
                } else {
                    b.tube(&path, 0.0016, 0.0004, stem, 5);
                }
                let pairs = if young { 11 } else { 30 };
                let pinnae = if ribbon { pairs } else { (pairs as f32 * b.share.powf(0.6)) as usize };
                for k in 0..pinnae {
                    let offset = unit(hash3(i as i32, k as i32, 0, p.seed as u32));
                    let v = 0.20 + 0.79 * (k as f32 + 0.18 + 0.64 * offset) / pinnae as f32;
                    let f = v * 22.0;
                    let j = (f as usize).min(21);
                    let c = path[j].lerp(path[j + 1], f - j as f32);
                    let d = (path[j + 1] - path[j]).normalize();
                    let side = d.cross(Vec3::Y).normalize_or(Vec3::X);
                    let up = side.cross(d).normalize();
                    let x = (v - 0.20) / 0.80;
                    let plen = len * 0.26 * ((x * 1.05 + 0.22).min(1.0) * PI * 0.5).sin() * (1.0 - x).powf(0.72) * r.range(0.73, 1.18) + 0.002;
                    for sg in [-1.0f32, 1.0] {
                        if r.chance(0.03 * p.damage) {
                            continue;
                        }
                        let pd = (side * sg + d * r.range(0.16, 0.44) - Vec3::Y * r.range(-0.08, 0.26) * p.droop + r.dir() * 0.09).normalize();
                        // Leaflets sit slightly apart on the two sides.
                        let c = c + d * (sg * 0.0022);
                        let slot = if old { OLD + (x * 3.5 + r.f() - 0.4).clamp(0.0, 3.0) as usize } else { r.int(12) };
                        let vary = |salt| unit(hash3(i as i32, k as i32, salt, slot as u32)) - 0.5;
                        let plen = plen * (1.0 + 0.26 * vary(0));
                        let teeth = (plen / 0.0047).clamp(4.0, 17.0).round();
                        let w = (0.0175 * (plen / 0.08).clamp(0.30, 1.05) * r.range(0.92, 1.08)) * p.width * if ribbon { 1.0 } else { b.fat().min(1.3) };
                        // Three spans inscribe less of the curved outline than five.
                        let (steps, breadth) = if !ribbon || detail == LOD_DETAIL[1] {
                            // The shadow mesh takes fewer, as every broad leaf does.
                            let steps = teeth * 2.0 * if ribbon { 1.0 } else { detail.sqrt() };
                            ((steps.round() as usize).max(3), 0.85)
                        } else if detail == LOD_DETAIL[2] {
                            if young { (4, 0.85) } else { (5, 0.82) }
                        } else {
                            if young { (2, 1.02) } else { (3, 0.88) }
                        };
                        let bend = 0.40 * p.droop + r.normal() * 0.19 - if old { 0.55 + x * 0.18 } else { 0.0 };
                        let up = Quat::from_axis_angle(pd, 0.85 * vary(1)) * up;
                        let taper = 0.80 + 0.58 * vary(2);
                        let fold = r.range(-0.12, 0.05);
                        let outline = |q: f32| {
                            // Lobes cut most of the way to the midrib and lean towards the tip.
                            let t = q * teeth;
                            let l = (t - t.floor() - 0.42).abs() * 2.0;
                            let lobe = if detail > 0.5 { 1.0 - 0.62 * smoothstep(0.45, 1.05, l) } else { breadth };
                            lobe * (1.0 - q.powf(1.9)).max(0.0).powf(taper) * smoothstep(-0.10, 0.06, q)
                        };
                        let seed = r.u32();
                        let mut st = b.leaf_stations(c, pd, up, plen, w, bend, fold, 0.10, steps, &outline, seed);
                        // Sweep each leaflet independently towards the tip.
                        for (j, pt) in st.iter_mut().enumerate() {
                            let q = j as f32 / steps as f32;
                            let sweep = 0.12 + 0.34 * vary(3);
                            pt.p += d * (plen * sweep * q * q);
                            pt.along = (pt.along + d * (2.0 * sweep * q)).normalize_or(pd);
                            pt.side = (pt.side - pt.along * pt.side.dot(pt.along)).normalize_or(side);
                        }
                        if detail > 0.5 {
                            // Move shoulders and notches together along the blade,
                            // keeping both endpoints and the original tooth count.
                            for (j, pt) in st.iter_mut().enumerate().take(steps).skip(1) {
                                let jitter = |salt| unit(hash3(seed as i32, j as i32, salt, 312)) - 0.5;
                                pt.p += pt.along * (0.68 * jitter(0) * plen / steps as f32);
                                pt.edge.0 *= 1.0 + 0.32 * jitter(1);
                                pt.edge.1 *= 1.0 + 0.32 * jitter(2);
                            }
                        }
                        if detail == LOD_DETAIL[1] {
                            b.fern_leaflet(st, slot, upright);
                        } else {
                            b.strip(&st, slot, usize::from(!ribbon), ribbon);
                        }
                    }
                }
            }
            b.m
        }
        Species::Heather => heather(p, rng, detail, n(21.0)),
        Species::LeafLitter => {
            let mut b = maker(p, detail, full, 0.03, 0.6);
            b.sway = 0.0;
            if LOD_DETAIL[1..].contains(&detail) { b.share = 1.0; }
            for i in 0..n(6.0) {
                let mut r = rng.fork();
                let at = r.disc() * s.radius();
                let slot = r.int(16);
                let slot = p.tree.map_or(slot, |t| slot % 12 / 3 * 3 + t as usize);
                let kind = (slot % 6) as u32;
                let len = [0.105, 0.052, 0.070][(kind % 3) as usize] * r.log_normal(0.95, 0.30) * p.width;
                // Rot and feet break leaves up. Few in an old bed are whole.
                let state = r.f() / (0.25 + 1.5 * p.damage);
                let (from, to) = if state > 0.95 { (0.0, 1.0) } else if state > 0.45 { (0.0, r.range(0.45, 0.95)) } else { let a = r.range(0.05, 0.6); (a, a + r.range(0.16, 0.42)) };
                let torn = if r.chance(0.30 + 0.5 * p.damage) { r.range(0.25, 0.95) * if r.chance(0.5) { 1.0 } else { -1.0 } } else { 0.0 };
                b.bites = p.damage * r.range(0.5, 1.7);
                let turn = r.range(0.0, TAU);
                let d = Vec3::new(turn.cos(), r.normal() * 0.09, turn.sin()).normalize();
                let up = (Vec3::Y * if r.chance(0.5) { 1.0 } else { -1.0 } + r.dir() * 0.16).normalize();
                if !b.keep(i as u32) {
                    continue;
                }
                b.flip(i as u32);
                // Rain presses old leaves flat. The latest ones on top still curl.
                let fresh = r.chance(0.14);
                let bend = if fresh { 1.0 } else { 0.32 };
                let shape = Leaflet { fold: (r.normal() * 0.38 + 0.08) * bend, cup: r.normal() * 0.42 * bend, wave: r.range(0.6, 1.5) * lerp(0.6, 1.0, bend), droop: r.normal() * 0.75 * bend * p.droop, teeth: 0.0, notch: 0.0, crumple: r.range(1.0, 2.2), lobed: true, torn };
                let (first, first_tri) = (b.m.pos.len(), b.m.idx.len());
                let seed = r.u32();
                let base = Vec3::new(at.x, 0.004, at.y) - d * len * 0.5;
                b.leaflet(base, d, up, len, len * [0.66, 0.74, 0.62][(kind % 3) as usize] * r.range(0.85, 1.12), &shape, slot, seed, &|v| {
                    let rag = 0.05 * noise(Vec3::new(v * 13.0, seed as f32 % 71.0, 1.0), 414);
                    outline(s, v, kind) * smoothstep(from - 0.02, from + 0.03, v + rag + if from == 0.0 { 1.0 } else { 0.0 }) * smoothstep(to + 0.02, to - 0.03, v + rag - if to == 1.0 { 1.0 } else { 0.0 })
                });
                if from == 0.0 {
                    let foot = base - d * len * 0.20 + Vec3::Y * 0.001;
                    if detail <= LOD_DETAIL[2] {
                        b.leaf(foot, d, up, len * 0.2, 0.0015, 0.0, 0.0, 0.0, STEM, 1, 0, &|_| 1.0, seed);
                    } else {
                        b.tube(&[foot, base - d * len * 0.1 + r.dir() * 0.002, base], 0.0006, 0.0008, STEM, 4);
                    }
                }
                // Each leaf comes to rest on what is below it.
                let low = b.m.idx[first_tri..].iter().fold(f32::MAX, |a, q| a.min(b.m.pos[*q as usize].y));
                let rest = 0.0008 + if fresh { 0.007 } else { 0.004 } * unit(hash_u32(i as u32));
                for q in &mut b.m.pos[first..] {
                    q.y += rest - low;
                }
            }
            b.m
        }
        Species::Mushroom => {
            let mut b = maker(p, detail, full, 0.1, 0.5);
            fungus::build(p, rng, &mut b);
            b.m
        }
        Species::Cones => {
            let mut b = maker(p, detail, full, 0.05, 0.5);
            cone::build(p, rng, &mut b, s.radius());
            b.m
        }
        Species::Needles => {
            let mut b = maker(p, detail, full, 0.012, 1.5);
            cone::needles(p, rng, &mut b, s.radius());
            b.m
        }
        Species::Gravel => {
            let mut b = maker(p, detail, full, 0.03, 0.3);
            b.sway = 0.0;
            // A few stones of very different sizes. Dropping even one can remove
            // most of the patch. Simplify each stone instead.
            if detail <= LOD_DETAIL[2] { b.share = 1.0; }
            for i in 0..n(5.0) {
                let mut r = rng.fork();
                let at = r.disc() * s.radius();
                // Sizes follow a power law, as crushed rock does.
                let rad = (0.0022 * r.f().max(0.004).powf(-0.48)).min(0.022) * p.width;
                if !b.keep(i as u32) {
                    continue;
                }
                b.stone(Vec3::new(at.x, rad * r.range(0.05, 0.42), at.y), rad * b.fat().min(1.4), r.int(32), &mut r);
            }
            b.m
        }
        Species::Twigs => {
            let mut b = maker(p, detail, full, 0.03, 0.5);
            b.sway = 0.0;
            let middle = detail == LOD_DETAIL[1];
            let far = detail == LOD_DETAIL[2];
            let last = detail == LOD_DETAIL[3];
            if middle || far || last { b.share = 1.0; }
            for i in 0..n(4.0) {
                let mut r = rng.fork();
                let at = r.disc() * s.radius();
                let len = r.log_normal(0.10, 0.5) * p.height;
                let rad = r.log_normal(0.0019, 0.35) * p.width;
                let turn = r.range(0.0, TAU);
                let mut path = b.stem_path(Vec3::new(at.x, rad, at.y), turn, PI * 0.5, len, 0.0, 9, &mut r);
                for q in &mut path {
                    q.y = q.y.max(rad * 0.7);
                }
                if !b.keep(i as u32) {
                    continue;
                }
                // Sample the parent first so side twigs start on the retained
                // segments even where a bend has been removed.
                let (main, branch, width) = if middle {
                    (6, 3, 1.15)
                } else if far {
                    (4, 2, 1.21)
                } else if last {
                    (if len < 0.09 { 1 } else { 2 }, 1, 1.21)
                } else {
                    (9, 5, 1.0)
                };
                let indices: Vec<_> = (0..=main).map(|j| j * 9 / main).collect();
                let points: Vec<_> = indices.iter().map(|&j| path[j]).collect();
                b.tube(&points, rad * width, rad * 0.55 * width, STEM + r.int(2), 7);
                for _ in 0..r.int(3) {
                    let k = 2 + r.int(6);
                    let t = turn + if r.chance(0.5) { 0.8 } else { -0.8 };
                    let l = len * r.range(0.15, 0.4);
                    let j = indices.partition_point(|&index| index < k);
                    let (a, b0) = (indices[j - 1], indices[j]);
                    let base = if k == b0 { path[k] } else { path[a].lerp(path[b0], (k - a) as f32 / (b0 - a) as f32) };
                    let q = b.stem_path(base, t, PI * 0.5 - r.range(0.0, 0.4), l, 0.1, 5, &mut r);
                    let points: Vec<_> = (0..=branch).map(|j| q[j * 5 / branch]).collect();
                    b.tube(&points, rad * 0.55 * width, rad * 0.25 * width, STEM + r.int(2), 5);
                }
            }
            b.m
        }
    }
}

fn maker(p: &CoverParams, detail: f32, full: bool, canopy: f32, shade: f32) -> Builder {
    let b = Builder::new(detail, canopy, shade);
    Builder { sway: p.species.give().0, pages: if p.varied { 4 } else { 1 }, share: if full { 1.0 } else { b.share }, ..b }
}
/// Creeping wood under the cushion carries upright sprays, including at its ends.
fn heather(p: &CoverParams, rng: &mut Rng, detail: f32, limbs: usize) -> MeshData {
    let mut b = maker(p, detail, false, 0.10 * p.height, 1.3);
    // Use the middle distance mesh for the shadow pass as well.
    let level = LOD_DETAIL.iter().position(|&v| v == detail).unwrap_or(2);
    let segments = [6, 3, 2, 1][level];
    // Scales and bells keep their distance along a shoot of any height. A very short one
    // stays leafy, and a very tall one gets longer scales instead of ever more of them.
    let share = p.height.clamp(0.35, 1.4);
    let grow = (p.height / share).max(1.0).sqrt();
    let scales = ([72.0, 72.0, 32.0, 15.0][level] * share).round() as usize;
    let bells = (10.0 * share).round() as usize;
    let lobes = [4, 4, 2, 1][level];
    let radial = |a: f32| Vec3::new(a.cos(), 0.0, a.sin());
    let phase = rng.range(0.0, TAU);
    // Exposed plants spread low, open ones carry more uneven sprays.
    let flat = smoothstep(0.50, 1.0, -phase.cos());
    let open = phase.cos().max(0.0);
    for i in 0..limbs {
        b.stand(i as u32);
        let mut r = rng.fork();
        let sector = TAU / limbs as f32;
        let turn = phase + (i as f32 + r.range(-0.15, 0.15)) * sector;
        let reach = r.range(0.050, 0.071) * (1.0 + 0.22 * flat + 0.12 * open);
        let twist = r.range(-0.28, 0.28) * sector;
        let wood: Vec<_> = (0..=7).map(|j| {
            let t = j as f32 / 7.0;
            radial(turn + twist * t) * reach * t + Vec3::Y * (0.013 * t * (2.6 - 2.2 * t) * p.height - 0.003)
        }).collect();
        b.tube(&wood, 0.0026, 0.0007, STEM + r.int(2), 4);
        let offset = r.int(7);
        for (j, &foot) in wood.iter().enumerate().skip(1) {
            let mut shoot = r.fork();
            let edge = j as f32 / 7.0;
            let bloom = ((3 * j + offset) % 7) as f32 + shoot.range(0.0, 1.0) < 7.0 * p.flowers;
            let height = (0.063 - 0.042 * edge * edge) * shoot.range(0.76 - 0.23 * open, 1.21 + 0.21 * open) * p.height * (1.0 - 0.28 * flat);
            let rise = height + if bloom { shoot.range(0.017, 0.029) * p.height } else { 0.0 };
            // Alternate sprays either side of the limb so the lower foliage overlaps.
            let side = if j % 2 == 0 { -1.0 } else { 1.0 };
            let spread = radial(turn + side * shoot.range(0.22, 1.22)) * shoot.range(0.013, 0.037 + 0.018 * open);
            let path: Vec<_> = (0..=segments).map(|k| {
                let t = k as f32 / segments as f32;
                foot + Vec3::Y * (t * rise) + spread * t * (1.50 - 0.50 * t)
            }).collect();
            b.tube(&path, 0.00078, 0.00029, shoot.int(12), 3);
            let at = |t: f32, angle: f32| {
                let u = t * segments as f32;
                let k = (u as usize).min(segments - 1);
                let c = path[k].lerp(path[k+1], u - k as f32);
                let axis = (path[k+1] - path[k]).normalize_or(Vec3::Y);
                let out = axis.cross(radial(angle)).normalize_or(Vec3::X);
                (c, axis, out)
            };
            // Opposite pairs, each pair a quarter turn on. Merge increasingly
            // many scales into one wider blade while retaining every shoot.
            let start = shoot.range(0.0, TAU);
            for k in 0..scales {
                let t = (k as f32 + 0.5) / scales as f32 * height / rise;
                let angle = start + PI * ((k % 2) as f32 + 0.5 * (k / 2) as f32) + shoot.normal() * 0.19;
                let (c, axis, out) = at(t, angle);
                let dir = (axis + out * shoot.range(0.48, 1.02)).normalize();
                let slot = if shoot.chance(p.dryness * 0.38) { OLD + shoot.int(4) } else { shoot.int(12) };
                let len = shoot.range(0.0045, 0.0064) * grow;
                let width = 0.00195 * [1.0, 1.14, 2.33, 4.58][level] * grow;
                if level == 0 || (level == 1 && k % 8 == 0) {
                    b.scale(c, dir, axis, len, width, slot, -0.1);
                } else {
                    b.pointed(c, dir, axis, len, width, slot, -0.1);
                }
            }
            if bloom {
                for k in 1..=bells {
                    // How far up the spike, 0..10.
                    let up = k as f32 * (10.0 / bells as f32);
                    let t = lerp(height / rise, 1.0, up * 0.1);
                    let (c, axis, out) = at(t, start + 2.4 * k as f32);
                    let d = (out + axis * (0.09 * up - 0.53)).normalize();
                    for l in 0..lobes {
                        let side = Quat::from_axis_angle(d, TAU * l as f32 / lobes as f32) * basis(d).0;
                        let dir = (d + side * 0.33).normalize();
                        b.scale(c, dir, side, 0.0053 * grow, [0.0034, 0.0034, 0.0047, 0.0073][level] * grow, PETAL + shoot.int(6), 0.08);
                    }
                }
            }
        }
    }
    b.m
}

fn grass(p: &CoverParams, rng: &mut Rng, detail: f32, full: bool) -> MeshData {
    let s = p.species;
    // tillers, leaves each, blade length m, spread, width m, lean, flop, fold
    let (tillers, leaves, len, wid, lean, flop, fold, canopy): (f32, i32, f32, f32, f32, f32, f32, f32) = match s {
        Species::Lawn => (30.0, 3, 0.056, 0.0030, 0.72, 1.1, 0.45, 0.05),
        Species::Meadow => (22.0, 4, 0.19, 0.0042, 0.30, 1.5, 0.40, 0.20),
        Species::RoughGrass => (27.0, 4, 0.150, 0.0042, 0.80, 3.4, 0.30, 0.07),
        Species::DryGrass => (26.0, 3, 0.20, 0.0028, 0.55, 2.4, 0.55, 0.15),
        _ => (60.0, 3, 0.15, 0.0009, 0.42, 0.9, 0.9, 0.13),
    };
    let mut b = maker(p, detail, full, canopy * p.height, if s == Species::RoughGrass { 4.2 } else if s == Species::Lawn { 1.5 } else { 1.8 });
    b.cols = BLADE_COLS;
    let simplify = LOD_DETAIL[1..].contains(&detail);
    if simplify { b.share = 1.0; }
    let count = (tillers * p.density).round().max(1.0) as usize;
    let mut id = 0u32;
    // Thatch: dead blades and stalks matted on the soil.
    let thatch = (count as f32 * (0.35 + 0.9 * p.dryness) * if s == Species::RoughGrass { 2.0 } else { 1.0 }) as usize;
    for i in 0..thatch {
        let mut r = rng.fork();
        let at = r.disc() * if s == Species::DryGrass { 0.019 } else { s.radius() * 1.15 };
        let l = len.min(0.09) * r.log_normal(1.0, 0.45);
        let mut blade = Blade { base: Vec3::new(at.x, 0.001 + 0.007 * r.f(), at.y), turn: r.range(0.0, TAU), lean: r.range(1.25, 1.62), len: l, width: wid * p.width * r.range(0.35, 0.95), flop: 0.4, curl: r.normal() * 0.5, twist: r.normal() * 3.0, veer: if s == Species::RoughGrass { r.normal() * 1.2 } else { 0.0 }, fold: 0.7, kink: r.chance(0.3).then_some(0.5), slot: G_DEAD + r.int(8), stations: 6, cut: false };
        if matches!(s, Species::Lawn | Species::Fescue) {
            // Short dead fragments nestle among the sheaths.
            blade.base *= Vec3::new(0.6, 0.0, 0.6);
            blade.len *= 0.55;
            blade.lean = 1.45;
            blade.veer = blade.twist * 0.25;
            blade.curl = 0.38 + 0.25 * blade.curl;
        }
        b.flip(0x7000 + i as u32);
        if b.keep(0x7000 + i as u32) {
            b.blade(&blade, simplify && !(s == Species::Lawn && detail == LOD_DETAIL[1]));
        }
    }
    // Grass spreads by side shoots, so it stands in tufts with gaps between, and a tuft shares its luck.
    let (per, wide) = match s {
        Species::Lawn => (6, 0.007),
        // Tall grass holds itself up in a closed stand. Tufts make it sprawl.
        Species::Meadow => (1, 0.0),
        Species::RoughGrass => (5, 0.012),
        Species::DryGrass => (1, 0.0),
        _ => (count.max(1), 0.0),
    };
    let tufts: Vec<(glam::Vec2, f32)> = (0..count.div_ceil(per)).map(|_| (rng.disc() * s.radius() * 1.05, rng.log_normal(1.0, 0.26))).collect();
    for i in 0..count {
        let mut r = rng.fork();
        let (mid, luck) = tufts[i / per];
        let off = if s == Species::Fescue { r.disc() * 0.009 } else { r.disc() * wide };
        // The bleached tuft fans out from one tight crown.
        let at = match s { Species::Fescue => off, Species::DryGrass => mid * 0.115, _ => mid + off };
        let base = Vec3::new(at.x, -0.003, at.y);
        // Leaves of one shoot sit in two opposite rows.
        let plane = if s == Species::Fescue { at.y.atan2(at.x) + r.normal() * 0.5 } else if wide > 0.0 { off.y.atan2(off.x) + r.normal() * 0.8 } else { r.range(0.0, TAU) };
        let blade_plane = if s == Species::DryGrass { at.y.atan2(at.x) + (plane - PI) * 0.23 } else { plane };
        let vigor = r.log_normal(1.0, 0.18) * if s == Species::Fescue { 1.0 } else { luck };
        // Outer shoots lean away from the crowd.
        let tilt = lean * if wide > 0.0 { 0.25 * r.f() + 0.55 * off.length() / wide } else { 0.6 * r.f() };
        // The rolled sheaths of one shoot make a short pale stem, and its leaves part from that.
        let foot = if s == Species::Lawn { len * vigor * p.height * r.range(0.10, 0.22) } else { 0.0 };
        let sheath = Vec3::new(off.x * 0.3, foot * 1.4, off.y * 0.3);
        if foot > 0.0 && (simplify || detail > 0.2) && b.keep(i as u32 ^ 0x3300) {
            let up = base + sheath;
            // The distant sheath is one triangle in the plane of the shoot.
            let slot = G_STEM + r.int(4);
            if !simplify {
                b.tube(&[base, base.lerp(up, 0.5), up], 0.0011 * p.width.sqrt(), 0.0008 * p.width.sqrt(), slot, 5);
            } else if detail == LOD_DETAIL[1] {
                // It is straight, so its two ends are enough.
                b.tube(&[base, up], 0.0011 * p.width.sqrt(), 0.0008 * p.width.sqrt(), slot, 5);
            } else if detail == LOD_DETAIL[3] {
                let axis = up - base;
                let face = Vec3::new(plane.cos(), 0.0, plane.sin());
                b.leaf(base, axis, face, axis.length(), 0.003 * p.width.sqrt(), 0.0, 0.0, 0.0, slot, 1, 0, &|v| 1.0 - v, i as u32);
            } else {
                b.tube(&[base, up], 0.00125 * p.width.sqrt(), 0.0009 * p.width.sqrt(), slot, 3);
            }
        }
        let flower = !matches!(s, Species::Lawn | Species::RoughGrass) && r.chance(p.flowers * if s == Species::Fescue { 0.05 } else { 0.13 });
        for l in 0..leaves {
            id += 1;
            let young = l as f32 / leaves as f32;
            let turn = blade_plane + if l % 2 == 0 { 0.0 } else { PI } + r.normal() * 0.35;
            let length = len * vigor * p.height * r.log_normal(1.0, 0.22) * (1.0 - 0.22 * young);
            let dead = r.f();
            let old = p.dryness * (1.25 - young);
            let dry_kind = s == Species::DryGrass;
            let slot = if dead < old * 0.30 || (dry_kind && dead < 0.80) { G_DEAD + r.int(8) } else if dead < old * 0.62 { G_DRY + r.int(8) } else { r.int(32) };
            let mown = s == Species::Lawn && r.chance(0.72);
            let limp = if slot >= G_DEAD { 2.2 } else { 1.0 };
            let mut blade = Blade {
                base: base + Vec3::Y * (length * 0.10 * young + foot * (0.35 + 0.65 * young)),
                turn,
                lean: (tilt + lean * (1.1 - young) * r.range(0.25, 1.0)) * if slot >= G_DEAD { 1.5 } else { 1.0 },
                len: length,
                // A dead blade loses its water and shrivels.
                width: wid * p.width * r.log_normal(1.0, if s == Species::RoughGrass { 0.36 } else { 0.18 }) * b.fat() * if s == Species::RoughGrass { if slot >= G_DEAD { r.range(0.5, 0.95) } else { 1.0 } } else if slot >= G_DEAD && !dry_kind { r.range(0.35, 0.75) } else if slot >= G_DRY && !dry_kind { r.range(0.55, 0.9) } else { 1.0 },
                flop: flop * p.droop * limp * r.log_normal(1.0, 0.35) * vigor.powi(3) * p.height.powi(2).min(3.0),
                curl: r.normal() * if s == Species::RoughGrass { if slot >= G_DEAD { 3.0 } else { 0.8 } } else { 0.18 } + 0.12,
                twist: r.normal() * if slot >= G_DEAD { 2.4 } else if s == Species::RoughGrass { 1.5 } else { 0.9 },
                veer: if s == Species::RoughGrass { r.normal() * if slot >= G_DEAD { 1.7 } else { 0.8 } } else { 0.0 },
                fold: fold * r.range(0.6, 1.2) * if slot >= G_DEAD { 1.6 } else { 1.0 },
                kink: r.chance(p.damage * 0.22).then(|| r.range(0.3, 0.75)),
                slot: if s == Species::Lawn && slot < G_DRY { if mown { 20 + slot % 12 } else { slot % 20 } } else { slot },
                stations: if s == Species::Lawn { 10 } else { 12 },
                cut: mown,
            };
            if s == Species::Lawn {
                // The youngest blade opens at the lip of the rolled sheath.
                blade.base = base + sheath * (0.46 + 0.81 * young);
                blade.len = length.min(len * p.height * if mown { 0.83 } else { 1.18 });
                blade.veer = blade.twist * 0.35;
                blade.curl += 0.38 * (1.0 - young);
                blade.fold *= 1.3;
            }
            if s == Species::Fescue {
                // The inner needles stand up. Older leaves bow away from the tuft.
                blade.base = base;
                let outer = (at.length() / 0.009) * (1.0 - young);
                blade.lean *= 0.55 + outer * 0.72;
                blade.curl += outer * 1.25;
                blade.veer = blade.twist * 0.29;
                blade.len *= 1.0 - 0.18 * outer;
            }
            if dry_kind {
                // Old outer leaves arch out, young blades stand up through the straw.
                blade.base = base;
                blade.len = length.min(len * p.height * (1.22 - 0.24 * young));
                blade.lean *= 0.62;
                blade.flop = (blade.flop * 0.32).min(3.2);
                blade.curl = blade.curl * 1.55 + 0.58 * (1.0 - young);
                blade.veer = blade.twist * 0.16;
                blade.twist *= 0.69;
                blade.kink = None;
                // A few young blades survive among the dry outer sheaths.
                if l == leaves - 1 && i % 10 == 3 && p.dryness < 1.0 {
                    blade.slot = i % G_DRY;
                } else if slot < G_DRY {
                    blade.slot = G_DRY + slot % 8;
                }
            }
            b.flip(id);
            if b.keep(id) {
                let from = b.m.pos.len();
                b.blade(&blade, simplify);
                // Beads as big as a pinhead. Further off they are too small to see.
                if p.dew > 0.0 && detail <= 0.5 && simplify && slot < G_DEAD {
                    // Keep the next blade on the same random draw even without beads.
                    r.int(4);
                }
                if p.dew > 0.0 && detail > 0.5 && slot < G_DEAD {
                    // Every blade stays now. Fewer drops on each keep their number, and their cost, as it was.
                    b.beads(from, p.dew * if detail > 0.9 { 1.0 } else { 0.31 }, if detail > 0.9 { 1.0 } else { 1.35 }, G_DEW + r.int(4), id);
                }
            }
        }
        if flower && b.keep(id ^ 0x5151) {
            let h = canopy * p.height * r.range(1.5, 2.4);
            let turn = r.range(0.0, TAU);
            let path = b.stem_path(base, turn, r.range(0.02, 0.28), h, r.range(0.0, 0.45) * p.droop, 12, &mut r);
            b.stand(id ^ 0x5151);
            let stem = G_STEM + r.int(4);
            if simplify {
                let stride = if detail < 0.2 { 6 } else { 3 };
                let stalk: Vec<_> = path.iter().step_by(stride).copied().collect();
                b.tube(&stalk, 0.00092, 0.00046, stem, 3);
            } else {
                b.tube(&path, 0.0008, 0.0004, stem, 4);
            }
            // Ryegrass spike: flat spikelets, left then right, each a stack of scales.
            let first = 7;
            for k in 0..18 {
                let f = first as f32 + (12 - first) as f32 * k as f32 / 18.0;
                let j = (f as usize).min(11);
                let c = path[j].lerp(path[j + 1], f - j as f32);
                let ax = (path[j + 1] - path[j]).normalize();
                // The spikelets of fescue stand all round its stem. In one plane they would all turn dark at once with the sun behind them.
                let plane = if s == Species::Fescue { plane + (k / 2) as f32 * GOLDEN } else { plane };
                let side = Quat::from_axis_angle(ax, plane) * basis(ax).0 * if k % 2 == 0 { 1.0 } else { -1.0 };
                let face = side.cross(ax);
                let l = 0.0135 * (1.0 - 0.35 * k as f32 / 18.0) * r.range(0.75, 1.15);
                let open = r.range(0.25, 0.62);
                if simplify && detail < 0.5 {
                    // At a distance the stack reads as a single pointed spikelet.
                    let d = (ax + side * open).normalize();
                    b.pointed(c, d, face, l * 1.23, 0.0041, G_SEED + r.int(8), 0.08);
                    continue;
                }
                for e in 0..if detail > 0.5 { 7 } else { 2 } {
                    let v = e as f32 / 7.0;
                    let flip = if e % 2 == 0 { 0.22 } else { -0.22 };
                    let d = (ax + side * (open * 0.7 + flip * 0.6) + r.dir() * 0.08).normalize();
                    b.scale(c + (ax + side * open).normalize() * l * v * 0.8, d, face * if e % 2 == 0 { 1.0 } else { -1.0 }, l * 0.55, 0.0016 * b.fat(), G_SEED + r.int(8), 0.08);
                }
            }
        }
    }
    if s == Species::DryGrass { crown(&mut b, G_DEAD); }
    b.m
}

// Last year's short, torn sheaths among the new shoots.
fn crown(b: &mut Builder, slot: usize) {
    for i in 0..4 {
        let a = GOLDEN * i as f32;
        let out = Vec3::new(a.cos(), 0.0, a.sin());
        let base = out * 0.0007 - Vec3::Y * 0.00015;
        let dir = (out + Vec3::Y * (0.45 + 0.25 * i as f32)).normalize();
        b.stand(i);
        b.pointed(base, dir, Vec3::Y, 0.009 - i as f32 * 0.00065, 0.0048, slot + i as usize, -0.18);
    }
}

/// The angle between two lobes of a cranesbill leaf.
const LOBE: f32 = 0.82;
fn cranesbill(p: &CoverParams, rng: &mut Rng, detail: f32, full: bool) -> MeshData {
    let mut b = maker(p, detail, full, 0.05 * p.height, 1.6);
    let simple = LOD_DETAIL[1..].contains(&detail);
    if simple { b.share = 1.0; }
    for i in 0..(17.0 * p.density).round().max(1.0) as usize {
        let mut r = rng.fork();
        let (turn, far) = (i as f32 * GOLDEN + r.normal() * 0.3, r.f().sqrt());
        // Every first ring sits inside the six-millimetre woody crown.
        let foot = (Vec3::new(turn.cos(), 0.0, turn.sin()) * (0.0016 * far)
            + Vec3::new(r.normal(), 0.0, r.normal()) * 0.00045).clamp_length_max(0.0018);
        let len = r.log_normal(0.046, 0.25) * lerp(0.7, 1.2, far) * p.height;
        let path = b.stem_path(foot, turn, r.range(0.35, 1.15) * lerp(0.6, 1.1, far), len, r.range(-0.6, 0.2), 6, &mut r);
        let size = r.log_normal(0.0092, 0.28) * p.width;
        let slot = if r.chance(p.dryness * 0.35) { OLD + r.int(4) } else { r.int(12) };
        let face = (Vec3::Y + r.dir() * 0.45).normalize();
        let (deep, cup, sd) = (r.range(0.30, 0.50), r.range(-0.25, 0.30), r.range(0.0, 90.0));
        let spin = turn + r.normal() * 0.4;
        if !b.keep(i as u32) {
            continue;
        }
        b.flip(i as u32);
        b.stand(i as u32);
        let stem = STEM + r.int(2);
        if simple {
            let stride = if detail > 0.5 { 2 } else if detail > 0.2 { 3 } else { 6 };
            let stalk: Vec<_> = path.iter().step_by(stride).copied().collect();
            b.tube(&stalk, 0.00063, 0.00050, stem, 3);
        } else {
            b.tube(&path, 0.00056, 0.00042, stem, 4);
        }
        let top = path[path.len() - 1];
        // The leaf looks outwards, with its gap towards the stalk.
        let out = Vec3::new(spin.cos(), 0.0, spin.sin());
        let out = (out - face * out.dot(face)).normalize_or(basis(face).0);
        let side = face.cross(out);
        let size = size * b.fat().min(1.5);
        // Keep enough margin samples to resolve each lobe before switching
        // to a single fan for leaves a few pixels across.
        let (cols, rows) = if !simple { if detail > 0.9 { (56, 4) } else { (14, 2) } }
            else if detail > 0.5 { (42, 3) } else if detail > 0.2 { (14, 2) } else { (10, 1) };
        let from = b.m.pos.len();
        b.surface_grid(cols, rows, slot, face, true, &|x, y| {
            let a = (x * 2.0 - 1.0) * LOBE * 3.45;
            let l = a / LOBE;
            let k = (l - l.round()).abs() * 2.0;
            // Seven lobes cut deep, and each lobe cut again into three.
            let cut = if simple && rows == 1 { 0.035 + 0.20 * deep }
                else if simple && rows == 2 { (0.10 + 0.36 * k) * deep }
                else { (smoothstep(0.66, 1.0, k) + 0.10 * k * k) * deep };
            let third = if detail > 0.5 { 0.17 * (1.0 - (l * PI * 3.0).cos()) * 0.5 * smoothstep(0.75, 0.55, k) } else { 0.0 };
            let edge = (1.0 - cut - third) * (1.0 - 0.10 * (a / 2.8).powi(2)) * (1.0 + 0.10 * noise(Vec3::new(a * 1.3, sd, 0.0), 458));
            let q = y * edge;
            let d = out * a.cos() + side * a.sin();
            // Each lobe folds along its vein.
            let z = cup * q * q + 0.10 * k * q + 0.10 * q * noise(Vec3::new(a.cos() * q * 1.6, a.sin() * q * 1.6, sd), 459);
            let pos = top + (d * q + face * z) * size;
            let sky = lerp(0.25, 1.0, smoothstep(0.0, 0.04 * p.height, pos.y));
            (pos, Vec2::new(a.sin() * q * 0.95, 0.5 + 0.475 * a.cos() * q), sky)
        });
        b.attach_surface(from);
    }
    b.surface_grid(8, 1, BUD, Vec3::Y, true, &|u, v| {
        let a = TAU * u;
        let rim = Vec3::new(a.cos(), 0.0, a.sin()) * 0.003;
        (rim * v + Vec3::Y * (0.0025 - 0.0026 * v), Vec2::new(u * 2.0 - 1.0, v), 1.0)
    });
    b.m
}
fn rosette(p: &CoverParams, rng: &mut Rng, detail: f32, full: bool) -> MeshData {
    let s = p.species;
    // leaves, length, width, first lean, droop, stations, half
    let (count, len, wid, lean, droop, st, half, canopy) = match s {
        Species::Daisy => (13.0, 0.036, 0.0125, 1.10, 0.45, 10, 2, 0.03),
        Species::Oxtongue => (17.0, 0.098, 0.028, 0.98, 0.55, 34, 2, 0.05),
        Species::Dandelion => (15.0, 0.135, 0.036, 0.98, 0.75, 44, 1, 0.09),
        _ => (12.0, 0.145, 0.019, 0.55, 0.65, 13, 2, 0.12),
    };
    let mut b = maker(p, detail, full, canopy * p.height, 1.1);
    b.bites = p.damage * 0.7;
    let small = matches!(s, Species::Daisy | Species::Plantain) && detail <= LOD_DETAIL[2];
    let last = small && detail == LOD_DETAIL[3];
    let reduce = s == Species::Dandelion && detail <= LOD_DETAIL[2];
    let distant = reduce && detail == LOD_DETAIL[3];
    let (st, half) = if distant { (9, 0) } else if reduce { (36, 1) } else { (st, half) };
    let ox = s == Species::Oxtongue && LOD_DETAIL[1..].contains(&detail);
    let (st, half) = if !ox { (st, half) } else if detail > 0.5 { (27, 1) } else if detail > 0.2 { (18, 1) } else { (7, 0) };
    let n = (count * p.density).round().max(2.0) as usize;
    let turn0 = rng.range(0.0, TAU);
    for i in 0..n {
        let mut r = rng.fork();
        let young = i as f32 / n as f32;
        let turn = turn0 + i as f32 * GOLDEN + r.normal() * 0.12;
        let l = len * p.height * r.log_normal(1.0, 0.16) * lerp(1.05, 0.55, young * young);
        // Old leaves lie flat; new ones stand in the middle.
        let a = (lean * lerp(1.30, 0.35, young) + r.normal() * 0.10).min(1.5);
        let out = Vec3::new(turn.cos(), 0.0, turn.sin());
        let d = out * a.sin() + Vec3::Y * a.cos();
        let up = (Vec3::Y * a.sin() - out * a.cos() + r.dir() * 0.16).normalize();
        let old = young < 0.3 && r.chance(p.dryness * 0.9);
        let slot = if old { OLD + r.int(4) } else { r.int(12) };
        if !ox && !last && !reduce && !b.keep(i as u32 * 7 + 1) && detail < 0.2 {
            continue;
        }
        let k = (slot % 6) as u32;
        b.stand(i as u32);
        let from = b.m.pos.len();
        let width = wid * p.width * p.height * r.log_normal(1.0, 0.13) * if ox && detail < 0.2 { 1.10 } else { 1.0 };
        let bend = droop * p.droop * r.range(0.6, 1.3) * if old { 1.5 } else { 1.0 };
        let fold = r.range(0.12, 0.36);
        let seed = r.u32();
        let margin = |v: f32| {
            if !distant && !(ox && detail < 0.5) { return outline(s, v, k); }
            if ox && v == 1.0 { return 0.0; }
            // Average over a segment so a sparse grid cannot miss whole teeth.
            let span = if distant { 1.0 / 9.0 } else if detail < 0.2 { 1.0 / 7.0 } else { 1.0 / 11.0 };
            (-2..=2).map(|i| outline(s, (v + span * i as f32 / 5.0).clamp(0.0, 1.0), k)).sum::<f32>() * 0.2
        };
        let bristly = s == Species::Oxtongue;
        let foot = out * match s {
            Species::Plantain => 0.007 - 0.004 * young,
            Species::Oxtongue => 0.006 - 0.004 * young,
            _ => 0.003,
        };
        if s == Species::Dandelion || bristly {
            let spans = if distant || half == 0 { st } else { (st as f32 * detail.sqrt()).round() as usize };
            let breadth = if distant { 1.06 * width } else { width };
            let mut blade = b.leaf_stations(foot, d, up, l, breadth, bend, fold, 0.22, spans, &margin, seed);
            // The vein bows sideways and the two edges roll around it.
            let phase = TAU * unit(seed);
            for (j, pt) in blade.iter_mut().enumerate() {
                let q = j as f32 / spans as f32;
                let wave = (phase + 7.0 * q).sin();
                pt.p += pt.side * (l * 0.05 * q * wave);
                pt.side = Quat::from_axis_angle(pt.along, 0.33 * wave) * pt.side;
                pt.fold += 0.16 + 0.21 * (phase + 15.0 * q).sin();
                if bristly {
                    // Roll the broad outer edges independently along the leaf.
                    pt.side = Quat::from_axis_angle(pt.along, 0.24 * (phase + 13.0 * q).sin()) * pt.side;
                    pt.fold += 0.13 * (phase + 24.0 * q).cos();
                    pt.p += Vec3::Y * (l * 0.036 * q * wave);
                }
                pt.edge.0 *= 1.0 + 0.11 * wave;
                pt.edge.1 *= 1.0 - 0.11 * wave;
            }
            if !bristly && detail == LOD_DETAIL[0] {
                // Sample the outline on both sides of the terminal lobe's
                // shoulder without adding rows to the entire blade.
                for j in [spans - 4, spans - 8] {
                    let (a, b) = (blade[j], blade[j + 1]);
                    let mut mid = a;
                    mid.v = (a.v + b.v) * 0.5;
                    mid.u = margin(mid.v);
                    mid.w = breadth * 0.5 * mid.u;
                    mid.p = a.p.lerp(b.p, 0.5);
                    mid.along = (a.along + b.along).normalize();
                    mid.side = (a.side + b.side).normalize();
                    mid.edge = ((a.edge.0 + b.edge.0) * 0.5, (a.edge.1 + b.edge.1) * 0.5);
                    mid.fold = (a.fold + b.fold) * 0.5;
                    blade.insert(j + 1, mid);
                }
            }
            // The shadow mesh takes one rib across, as every broad leaf does.
            let half = if detail < 0.5 { half.min(1) } else { half };
            b.strip(&blade, slot, half, bristly && half == 0);
            if detail > 0.5 {
                let spans = blade.len() - 1;
                // A raised, tapering rib runs out just short of the tip.
                let sections = if detail > 0.9 { 8 } else { 6 };
                let vein: Vec<_> = (0..=sections).map(|j| blade[j * (spans - 2) / sections].p).collect();
                // Wrap the central band of this very leaf around the rib.
                let start = b.m.uv.len();
                b.tube(&vein, width * 0.034, width * 0.006, slot, 3);
                for (i, uv) in b.m.uv[start..].iter_mut().enumerate() {
                    let u = (i % 4) as f32 / 1.5 - 1.0;
                    let j = (i / 4) * (spans - 2) / sections;
                    *uv = slot_uv(b.cols, (b.page, b.pages), slot, u * 0.052, blade[j].v);
                }
            }
        } else if last {
            let curve = b.leaf_stations(foot, d, up, l, width, bend, fold, 0.22, st, &margin, seed);
            b.short_rosette(&curve, slot, 7, s == Species::Daisy);
        } else {
            b.leaf(foot, d, up, l, width, bend, fold, 0.22, slot, st, half, &margin, seed);
        }
        for q in &mut b.m.pos[from..] {
            // Soft contact with the soil.
            q.y = if q.y < 0.004 { 0.004 * ((q.y - 0.004) * 60.0).exp() + 0.001 } else { q.y };
        }
    }
    if s == Species::Oxtongue {
        b.stand(0);
        b.surface_grid(10, if detail > 0.5 { 2 } else { 1 }, OLD, Vec3::Y, true, &|u, v| {
            let a = TAU * u;
            let rim = Vec3::new(a.cos(), 0.0, a.sin()) * 0.009;
            (rim * v + Vec3::Y * (0.008 - 0.0082 * v * v), Vec2::new(2.0 * u - 1.0, v), 1.0)
        });
    }
    // Oxtongue flowers in summer on tall stalks. Here it is the winter rosette.
    let heads = if s == Species::Oxtongue { 0 } else { (p.flowers * rng.range(0.0, 3.4)) as usize };
    for h in 0..heads {
        let mut r = rng.fork();
        let turn = turn0 + h as f32 * GOLDEN + 0.5;
        let tall = match s { Species::Daisy => 0.075, Species::Dandelion => 0.15, _ => 0.27 } * p.height * r.log_normal(1.0, 0.2);
        let mut path = b.stem_path(Vec3::ZERO, turn, r.range(0.05, 0.35), tall, r.range(-0.15, 0.2), 9, &mut r);
        // A ribwort scape bends as one piece from rosette to spike.
        if s == Species::Plantain {
            let end = path[9];
            let arc = turn + 0.88;
            let bow = Vec3::new(arc.cos(), 0.0, arc.sin()) * tall * 0.15;
            for (i, pt) in path.iter_mut().enumerate() {
                let t = i as f32 / 9.0;
                *pt = end * t + bow * (t * (1.0 - t));
            }
        }
        let rad = match s { Species::Dandelion => 0.0019, Species::Plantain => 0.00112, _ => 0.0008 };
        b.stand(h as u32 ^ 0xf10);
        let stem = STEM + r.int(2);
        let stalk = b.m.pos.len();
        if small {
            b.tube(&[path[0], path[3], path[6], path[9]], rad * 1.14, rad * 0.97, stem, 3);
        } else {
            b.tube(&path, rad, rad * 0.85, stem, 6);
        }
        let top = path[9];
        let ax = ((path[9] - path[8]).normalize() + r.dir() * 0.15 + Vec3::Y * 0.3).normalize();
        let ax = if s == Species::Plantain { (top - path[8]).normalize() } else { ax };
        let (fx, fz) = basis(ax);
        match s {
            Species::Daisy => {
                let petals = 42;
                for i in 0..petals {
                    let a = i as f32 / petals as f32 * TAU + r.normal() * 0.04;
                    let d = fx * a.cos() + fz * a.sin();
                    let tilt = (i % 2) as f32 * 0.14 + r.range(0.0, 0.16);
                    let (steps, ribs) = if small { (3, 0) } else { (4, 1) };
                    b.leaf(top + d * 0.0028, (d + ax * tilt).normalize(), ax, (if last { 0.0084 } else { 0.0082 }) * r.range(0.88, 1.08), if last { 0.0022 } else { 0.0021 }, 0.25, 0.1, 0.1, PETAL + r.int(6), steps, ribs, &|v| (0.55 + 0.6 * v).min(1.0) * (1.0 - v.powi(6)).max(0.05), r.u32());
                }
                // A continuous receptacle under the disc florets keeps the
                // middle closed even where the scales turn edge-on.
                let (cols, rings, florets) = if last { (8, 2, 20) }
                    else if small { (10, 2, 50) } else { (14, 3, 106) };
                let from = b.m.pos.len();
                b.surface_grid(cols, rings, MID, ax, true, &|u, v| {
                    let d = fx * (TAU * u).cos() + fz * (TAU * u).sin();
                    let at = top + d * (0.0039 * v) + ax * (0.0033 - 0.0032 * v * v);
                    (at, Vec2::new(u * 2.0 - 1.0, 0.96 - 0.47 * v), 1.0)
                });
                b.attach_surface(from);
                for i in 0..florets {
                    let q = ((i as f32 + 0.5) / florets as f32).sqrt();
                    let a = i as f32 * GOLDEN;
                    let d = fx * a.cos() + fz * a.sin();
                    let at = top + d * q * 0.00365 + ax * (0.0031 - 0.00285 * q * q);
                    let dir = (ax + d * q * 0.92).normalize();
                    b.scale(at, dir, d, 0.00075 + 0.00013 * a.cos(), 0.00084, MID + i % 4, 0.0);
                }
            }
            Species::Dandelion => {
                // The stalk ends inside the head. All florets start above its top.
                let ring = (b.m.pos.len() - stalk) / path.len();
                for q in b.m.pos.iter_mut().rev().take(ring) { *q += ax * 0.0055; }
                b.attach_surface(stalk);
                // A convex bed of unopened florets fills the gaps between
                // rings, including the pole where the tongues stand upright.
                let (cols, rings) = if distant { (8, 2) } else if reduce { (10, 2) } else { (14, 3) };
                let from = b.m.pos.len();
                b.surface_grid(cols, rings, PETAL, ax, true, &|u, v| {
                    let a = u * TAU;
                    let radial = fx * a.cos() + fz * a.sin();
                    let at = top + radial * (0.010 * v) + ax * (0.0105 - 0.006 * v * v);
                    (at, Vec2::new(2.0 * u - 1.0, 1.0 - v), 1.0)
                });
                b.attach_surface(from);
                let counts = if distant { [5, 8, 11, 14, 18, 22, 26] }
                    else if reduce { [8, 13, 19, 25, 30, 36, 44] }
                    else { [16, 26, 36, 46, 56, 68, 82] };
                for (row, count) in counts.into_iter().enumerate() {
                    let q = row as f32 / 6.0;
                    let phase = r.range(0.0, TAU);
                    for i in 0..count {
                        let jitter = |salt| unit(hash3(i, row as i32, salt, 471 + h as u32)) - 0.5;
                        let a = (i as f32 + 0.48 * jitter(0)) * TAU / count as f32 + phase;
                        let d = fx * a.cos() + fz * a.sin();
                        let open = 0.09 + 1.24 * q + 0.22 * jitter(1);
                        let dir = d * open.sin() + ax * open.cos();
                        let up = Quat::from_axis_angle(dir, (2.4 - q) * jitter(2)) * (ax * open.sin() - d * open.cos());
                        let base = top + d * (0.0008 + 0.004 * q) + ax * (0.006 - 0.005 * q);
                        let len = lerp(0.007, 0.0145, q) * (1.0 + 0.14 * jitter(4));
                        let width = (0.0010 + 0.00066 * q) * if distant { 1.93 } else if reduce { 1.50 } else { 1.0 };
                        let slot = PETAL + i as usize % 6;
                        let steps = if detail > 0.9 { 3 } else if distant { 1 } else { 2 };
                        let bend = 0.24 + 0.40 * jitter(3);
                        let st = b.leaf_stations(base, dir, up, len, width, bend, 0.21, 0.16, steps, &|v| (0.38 + v).min(1.0), hash3(i, row as i32, 0, 673));
                        b.strip(&st, slot, 0, false);
                        if detail > 0.9 {
                            let end = st[steps];
                            // The last two strip vertices define the real
                            // edge after wear, twist and folding.
                            let count = b.m.pos.len();
                            let left = b.m.pos[count - 2];
                            let right = b.m.pos[count - 1];
                            let face = (right - left).cross(end.along).normalize_or(up);
                            for j in 0..3 {
                                let at = left.lerp(right, (j as f32 + 0.5) / 3.0);
                                b.pointed(at, end.along, face, width * (0.24 + 0.15 * jitter(8 + j)), left.distance(right) / 3.0, slot, 0.0);
                            }
                        }
                    }
                }
                for i in 0..13 {
                    let a = i as f32 / 13.0 * TAU;
                    let d = fx * a.cos() + fz * a.sin();
                    b.scale(top + d * 0.002 - ax * 0.002, (d * 0.6 - ax * 0.6).normalize(), d, 0.011, 0.003, BUD + r.int(4), 0.2);
                }
            }
            _ => {
                // Brown cone with a ring of pale stamens climbing it.
                let hl = 0.021 * p.height * r.range(0.8, 1.2);
                let m = (150.0 * b.share) as usize;
                let ring = r.range(0.1, 0.7);
                for i in 0..m {
                    let v = i as f32 / m as f32;
                    let a = i as f32 * GOLDEN;
                    let d = fx * a.cos() + fz * a.sin();
                    let rr = 0.0034 * ((v * 0.96 + 0.04) * PI).sin().powf(0.45);
                    let c = top + ax * hl * v + d * rr * 0.55;
                    b.scale(c, (d + ax * 0.9).normalize(), d, 0.0036, 0.0025 * b.fat(), MID + r.int(4), 0.1);
                    if (v - ring).abs() < 0.13 && i % 2 == 0 {
                        let e = c + (d + r.dir() * 0.25).normalize() * 0.0062;
                        b.tube(&[c, e], 0.00013, 0.0001, PETAL, 3);
                        b.scale(e, r.dir(), d, 0.0019, 0.0011, PETAL + 1, 0.0);
                    }
                }
            }
        }
    }
    if s == Species::Plantain { crown(&mut b, OLD); }
    b.m
}
