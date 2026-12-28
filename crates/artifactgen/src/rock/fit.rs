//! Rocks for a box in real metres. The size also decides what the stone looks like: rivers roll pebbles smooth,
//! while a tall outcrop keeps its joints and stands in stacked blocks.
use super::{RockKind, RockParams, presets};
use crate::util::lerp;
use glam::Vec3;

#[derive(Clone, Debug, PartialEq)]
pub enum RockError {
    /// A side is zero, negative or not a number.
    BadBox(Vec3),
    /// The longest side must lie between 5 mm and 60 m.
    BadSize(f32),
    /// The thinnest side is less than a twelfth of the longest.
    TooThin(Vec3),
    /// The outline cannot be used, and why.
    BadOutline(&'static str),
    /// Weather and breaks left no rock. Lower `weathering`, `rounding`, `cavernous` or `breaks`.
    WornAway,
    /// A texture with this many pixels a side cannot hold the rock, or all the rocks that share it. Take a bigger one, or bake
    /// fewer rocks together.
    NoRoom(u32),
    /// `generate_unless` was told to stop.
    Stopped,
}
impl std::fmt::Display for RockError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::BadBox(b) => write!(f, "rock box {b:?} needs three positive sides"),
            Self::BadSize(s) => write!(f, "rock size {s} m is outside 0.005 to 60 m"),
            Self::TooThin(b) => write!(f, "rock box {b:?} is too thin: the shortest side must be at least 1/12 of the longest"),
            Self::BadOutline(why) => write!(f, "this outline does not work: {why}"),
            Self::NoRoom(s) => write!(f, "a texture of {s} pixels is too small for this: raise texture_size, or bake fewer rocks together"),
            Self::Stopped => write!(f, "stopped before it was done"),
            Self::WornAway => write!(f, "nothing is left of this rock: lower weathering, rounding, cavernous or breaks"),
        }
    }
}
impl std::error::Error for RockError {}

/// Reads a curve given at these sizes in metres: pebble, cobble, small boulder, boulder, outcrop.
fn by_size(size: f32, v: [f32; 5]) -> f32 {
    const AT: [f32; 5] = [0.04, 0.15, 0.6, 2.0, 7.0];
    let mut i = 0;
    while i < 3 && size > AT[i + 1] {
        i += 1;
    }
    lerp(v[i], v[i + 1], ((size / AT[i]).ln() / (AT[i + 1] / AT[i]).ln()).clamp(0.0, 1.0))
}

impl RockParams {
    /// A rock that fills a box of `size` metres (x, height, z) and looks right for that size.
    pub fn fit(kind: RockKind, size: Vec3, seed: u32) -> Result<RockParams, RockError> {
        let name = match kind {
            RockKind::Granite => "Granite tor",
            RockKind::Sandstone => "Desert sandstone",
            RockKind::Limestone => "Limestone",
            RockKind::Basalt => "Basalt, bubbly",
            RockKind::Slate => "Slate",
            RockKind::Quartzite => "Mossy quartzite",
        };
        let base = presets().into_iter().find(|p| p.0 == name).unwrap().1;
        // Moss is a choice of place, not of stone.
        Ok(RockParams { seed, moss: 0.0, ..base }.in_box(size)?.suit_size())
    }
    /// A rock of this kind, cut or broken to an outline, that has worn as a stone of its size does.
    /// `size` is the longest side in metres.
    pub fn fit_outline(kind: RockKind, carve: super::Carve, size: f32, seed: u32) -> Result<RockParams, RockError> {
        let p = Self::fit(kind, Vec3::splat(size), seed)?.carved(carve, size);
        p.check()?;
        Ok(RockParams { slant: 0.0, ..p })
    }
    /// Keeps every lever and makes the rock fill this box: x, height, z in metres.
    pub fn in_box(self, size: Vec3) -> Result<RockParams, RockError> {
        let p = RockParams { size: size.max_element(), shape: size / size.max_element(), upright: true, ..self };
        p.check()?;
        Ok(p)
    }
    /// A piece of rock wall to stand against a slope or a building. Its back, towards -z, is flat and hidden.
    pub fn cliff(kind: RockKind, size: Vec3, seed: u32) -> Result<RockParams, RockError> {
        let p = Self::fit(kind, size, seed)?;
        let spacing = (p.size * 0.28).clamp(0.3, 2.2);
        Ok(RockParams { flat_back: true, slant: 0.0, stacking: p.stacking.max(0.7), joint_spacing: spacing, breaks: 1.0, joint_cuts: 2, joint_order: 0.75, ..p })
    }
    /// Leaves out soil and dust, for games that lay their own ground over the rock with the mask texture.
    pub fn bare(self) -> RockParams {
        RockParams { soil: 0.0, dust: 0.0, ..self }
    }
    /// The box this rock fills, in metres.
    pub fn extent(&self) -> Vec3 {
        self.shape / self.shape.max_element() * self.size
    }
    /// A piece that came off, rather than the rock it left.
    pub fn loose(&self) -> bool {
        self.part > 0 || self.chops.iter().any(|c| c.keep)
    }
    pub fn check(&self) -> Result<(), RockError> {
        if !(self.shape.is_finite() && self.shape.min_element() > 0.0 && self.size.is_finite() && self.size > 0.0) {
            return Err(RockError::BadBox(self.shape * self.size));
        }
        if !(0.005..=60.0).contains(&self.size) {
            return Err(RockError::BadSize(self.size));
        }
        if self.shape.min_element() * 12.01 < self.shape.max_element() {
            return Err(RockError::TooThin(self.extent()));
        }
        if let Some(c) = &self.carve {
            c.outline.check().map_err(RockError::BadOutline)?;
        }
        Ok(())
    }
    /// Sets the levers to what a stone of this size went through. Kind, colour and seed stay.
    pub fn suit_size(self) -> RockParams {
        let s = self.size;
        let b = &self;
        // Slate and fresh rock stay sharper than rounded kinds, but water rounds every small stone.
        let c = |v: [f32; 3], own: f32, big: f32| by_size(s, [v[0], v[1], v[2], own, big]);
        let whole = s < 0.25;
        RockParams {
            breaks: if whole { 0.0 } else { c([0.15, 0.15, 0.32], b.breaks, 1.0) },
            weathering: c([1.0, 0.9, 0.5], b.weathering, b.weathering),
            rounding: c([1.0, 0.85, 0.5], b.rounding, b.rounding),
            polish: c([0.85, 0.55, 0.10], b.polish, b.polish),
            flaws: c([0.0, 2.0, 9.0], b.flaws as f32, b.flaws as f32 * 1.5) as u32,
            stress: c([0.2, 0.25, 0.4], b.stress, b.stress),
            chips: c([0.0, 2.5, 8.0], b.chips as f32, b.chips as f32 * 1.6) as u32,
            chip_size: c([0.2, 0.25, 0.3], b.chip_size, b.chip_size * 0.7),
            relief: c([0.05, 0.10, 0.25], b.relief, b.relief),
            blockiness: c([0.0, 0.05, 0.3], b.blockiness, b.blockiness),
            ledges: if whole { 0 } else { b.ledges },
            flat_breaks: if whole { (s > 0.06) as u32 * 2 } else { b.flat_breaks },
            face_roughness: c([0.10, 0.25, 0.5], b.face_roughness, b.face_roughness),
            pitting: c([0.10, 0.25, 0.4], b.pitting, b.pitting) * if b.kind == RockKind::Basalt { 1.4 } else { 1.0 },
            splits: c([0.0, 0.1, 0.5], b.splits, b.splits),
            cavernous: c([0.0, 0.0, 0.5], 1.0, 1.0) * b.cavernous,
            slant: if b.flat_back || b.carve.is_some() { 0.0 } else { c([0.7, 0.9, 1.0], 0.85, 0.5) * if b.kind == RockKind::Slate { 0.6 } else { 1.0 } },
            joint_cuts: c([5.0, 5.0, 5.0], b.joint_cuts as f32, 7.0) as u32,
            stacking: (s / 3.0).ln().clamp(0.0, 0.85) / 0.85,
            joint_spacing: (s * 0.27).clamp(0.6, 2.4),
            layer_contrast: c([0.08, 0.2, 0.75], 1.0, 1.0) * b.layer_contrast,
            bedding: c([2.5, 3.0, 5.0], b.bedding, b.bedding * 1.8),
            lichen: c([0.0, 0.1, 0.7], 1.0, 1.0) * b.lichen,
            moss: c([0.0, 0.4, 1.0], 1.0, 1.0) * b.moss,
            soil: c([0.1, 0.3, 0.8], 1.0, 1.0) * b.soil,
            runoff: c([0.0, 0.2, 0.7], 1.0, 1.0) * b.runoff,
            patches: c([0.1, 0.25, 0.7], 1.0, 1.1) * b.patches,
            sim_resolution: c([64.0, 80.0, 112.0], 112.0, 144.0) as u32,
            mesh_resolution: c([30.0, 64.0, 140.0], b.mesh_resolution as f32, b.mesh_resolution as f32 * 1.2) as u32,
            texture_size: match s { s if s < 0.07 => 256, s if s < 0.25 => 512, s if s < 1.0 => 1024, _ => 2048 },
            ..self
        }
    }
}
