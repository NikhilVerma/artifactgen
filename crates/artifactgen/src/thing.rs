//! Everything that is built or grown, asked for in one way: plain settings in, meshes and textures out.
//! The playground, the command line and the Blender add-on all use this.
use crate::mesh::*;
use crate::rock::RockKind;
use crate::skin::*;
use crate::tree::*;
use crate::util::*;
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

/// A wall and what became of it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Built {
    pub wall: WallParams,
    /// Stones of its face that lie at the foot of the break, with chips and a heap of crumbs in step with them.
    pub rubble: u32,
    pub ivy: Option<Ivy>,
    pub snow: Option<Snow>,
    /// Longest icicle under the top edge, in metres.
    pub icicles: f32,
}
impl Default for Built {
    fn default() -> Self {
        Built { wall: WallParams::default(), rubble: 0, ivy: None, snow: None, icicles: 0.0 }
    }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[allow(clippy::large_enum_variant)]
pub enum Thing {
    Wall(Built),
    Timber(Timber),
    /// The lower edge of a roof, this many metres long.
    Eave { roof: Roof, length: f32, seed: u32, texture_size: u32 },
    /// One tile of a surface, standing upright, or lying flat for roads and snow.
    Surface(SheetParams),
    Tree(TreeParams),
    Hedge(Hedge),
    Reeds(Reeds),
}
#[cfg_attr(feature = "job", derive(Serialize, Deserialize))]
#[derive(Clone)]
pub struct Level {
    pub mesh: MeshData,
    /// Index into `Baked::tex`.
    pub tex: usize,
    /// Draw it up to this many metres away.
    pub until: f32,
}
#[cfg_attr(feature = "job", derive(Serialize, Deserialize))]
#[derive(Clone)]
pub struct Part {
    pub name: String,
    pub at: Vec3,
    /// Finest first.
    pub levels: Vec<Level>,
    /// Cut-out leaves: draw them double sided.
    pub leafy: bool,
    /// How often it swings by itself in the wind, per second. 0 stands still.
    pub swings: f32,
}
#[cfg_attr(feature = "job", derive(Serialize, Deserialize))]
#[derive(Clone)]
pub struct Baked {
    pub parts: Vec<Part>,
    pub tex: Vec<PbrTextures>,
    /// A tree's far shape for engines that can turn a card in the shader. It then replaces the part named "far".
    pub turning: Option<Turning>,
    pub ms: f32,
}
const EVER: f32 = 1e5;
impl Baked {
    fn new() -> Baked {
        Baked { parts: vec![], tex: vec![], turning: None, ms: 0.0 }
    }
    fn tex(&mut self, t: PbrTextures) -> usize {
        self.tex.push(t);
        self.tex.len() - 1
    }
    fn part(&mut self, name: &str, at: Vec3, levels: Vec<Level>, leafy: bool, swings: f32) {
        // An empty level means: show nothing up to there.
        if levels.iter().any(|l| !l.mesh.idx.is_empty()) { self.parts.push(Part { name: name.into(), at, levels, leafy, swings }) }
    }
    fn solid(&mut self, name: &str, at: Vec3, p: crate::skin::Piece) {
        self.solid_until(name, at, p, EVER);
    }
    /// The same, but nothing of it is drawn beyond `end` metres.
    fn solid_until(&mut self, name: &str, at: Vec3, p: crate::skin::Piece, end: f32) {
        let n = p.lods.len();
        let size = p.lods.first().map_or(1.0, |l| { let (a, b) = l.mesh.bounds(); (b - a).max_element() });
        let levels = p.lods.into_iter().enumerate().map(|(i, l)| Level { mesh: l.mesh, tex: self.tex(l.tex), until: if i + 1 == n { end } else { ((size * 3.0).max(1.5) * 2.4f32.powi(i as i32)).min(end) } }).collect();
        self.part(name, at, levels, false, 0.0);
    }
}
impl Thing {
    /// One of each, to start from.
    pub fn ready() -> Vec<(&'static str, Thing)> {
        let wall = |size: [f32; 3], m: Masonry| WallParams { size: Vec3::from(size), masonry: m, ..Default::default() };
        let cut = |k| Masonry::of(Style::Cut, k);
        let sheet = |m: Material, metres: [f32; 2], growth: Growth| Thing::Surface(SheetParams { material: m, metres: Vec2::from(metres), growth, ..Default::default() });
        let beam = |cut, size: [f32; 3], broken: [f32; 2]| Thing::Timber(Timber { broken, ..Timber::fit(cut, Vec3::from(size), 3) });
        vec![
            ("Castle gate", Thing::Wall(Built { wall: WallParams { battlements: true, arch: Some(Vec2::new(1.1, 1.8)), masonry: Masonry { block: Vec2::new(0.55, 0.17), ..cut(RockKind::Limestone) }, ..wall([4.0, 3.2, 0.6], cut(RockKind::Limestone)) }, ivy: Some(Ivy { metres: 90.0, triangles: 30_000, ..Default::default() }), ..Default::default() })),
            ("Ruined wall", Thing::Wall(Built { wall: WallParams { broken: 0.6, ..wall([4.0, 2.6, 0.6], cut(RockKind::Sandstone)) }, rubble: 8, ..Default::default() })),
            ("Brick ruin", Thing::Wall(Built { wall: WallParams { broken: 0.5, ..wall([3.0, 2.4, 0.34], Masonry::of(Style::Brick, RockKind::Slate)) }, rubble: 10, ..Default::default() })),
            ("Slate wall", Thing::Wall(Built { wall: WallParams { broken: 0.25, ..wall([3.0, 1.3, 0.5], Masonry::of(Style::Slates, RockKind::Slate)) }, rubble: 5, ..Default::default() })),
            ("Snowed in", Thing::Wall(Built { wall: WallParams { arch: Some(Vec2::new(1.0, 1.6)), ..wall([3.6, 2.4, 0.5], cut(RockKind::Granite)) }, snow: Some(Snow { depth: 0.16, wind: Vec2::new(0.2, -0.5), ..Default::default() }), icicles: 0.35, ..Default::default() })),
            ("Broken beam", beam(Cut::Sawn, [2.0, 0.18, 0.16], [0.0, 1.3])),
            ("Plank", beam(Cut::Sawn, [1.8, 0.03, 0.2], [0.0, 2.0])),
            ("Palisade post", beam(Cut::Pointed, [0.2, 2.2, 0.2], [0.0, 0.0])),
            ("Slate eave", Thing::Eave { roof: Roof::of(Cover::Slate), length: 2.0, seed: 1, texture_size: 2048 }),
            ("Shingle eave", Thing::Eave { roof: Roof::of(Cover::Shingle), length: 2.0, seed: 1, texture_size: 2048 }),
            ("Thatch eave", Thing::Eave { roof: Roof::of(Cover::Thatch), length: 2.0, seed: 1, texture_size: 2048 }),
            ("Oak", Thing::Tree(TreeParams::fit(TreeKind::Oak, 11.0, 1))),
            ("Pine", Thing::Tree(TreeParams::fit(TreeKind::Pine, 15.0, 2))),
            ("Beech", Thing::Tree(TreeParams::fit(TreeKind::Beech, 13.0, 3))),
            ("Birch", Thing::Tree(TreeParams::fit(TreeKind::Birch, 11.0, 4))),
            ("Dead oak", Thing::Tree(TreeParams::fit(TreeKind::Oak, 9.0, 5).dead())),
            ("Hedge", Thing::Hedge(Hedge::default())),
            ("Shrub", Thing::Hedge(Hedge { clipped: 0.0, size: Vec3::new(1.4, 1.1, 1.3), seed: 2, ..Default::default() })),
            ("Reeds", Thing::Reeds(Reeds::default())),
            ("Limestone cliff", sheet(Material::Cliff(Cliff { kind: RockKind::Limestone, ..Default::default() }), [8.0, 8.0], Growth::default())),
            ("Sandstone cliff", sheet(Material::Cliff(Cliff { kind: RockKind::Sandstone, ..Default::default() }), [8.0, 8.0], Growth::default())),
            ("Plaster over brick", sheet(Material::Plaster(Plaster::default()), [3.0, 3.0], Growth::default())),
            ("Rusted metal", sheet(Material::Metal(Metal::default()), [3.0, 3.0], Growth::NONE)),
            ("Cart road", sheet(Material::Road(Road::default()), [4.0, 4.0], Growth::NONE)),
            ("Thatch", sheet(Material::Roof(Roof::of(Cover::Thatch)), [2.4, 2.4], Growth::default())),
            ("Blue ice", sheet(Material::Ice(Ice::default()), [6.0, 6.0], Growth::NONE)),
        ]
    }
    /// Another individual of the same kind.
    pub fn seed(&mut self) -> &mut u32 {
        match self {
            Thing::Wall(b) => &mut b.wall.seed,
            Thing::Timber(t) => &mut t.seed,
            Thing::Eave { seed, .. } => seed,
            Thing::Surface(s) => &mut s.seed,
            Thing::Tree(t) => &mut t.seed,
            Thing::Hedge(h) => &mut h.seed,
            Thing::Reeds(r) => &mut r.seed,
        }
    }
    pub fn texture_size(&mut self) -> &mut u32 {
        match self {
            Thing::Wall(b) => &mut b.wall.texture_size,
            Thing::Timber(t) => &mut t.texture_size,
            Thing::Eave { texture_size, .. } => texture_size,
            Thing::Surface(s) => &mut s.texture_size,
            Thing::Tree(t) => &mut t.texture_size,
            Thing::Hedge(h) => &mut h.texture_size,
            Thing::Reeds(r) => &mut r.texture_size,
        }
    }
    /// Width, height and depth in metres. A surface takes the first two, a tree its height and the wider side, a roof edge its length.
    pub fn resize(&mut self, s: Vec3) {
        match self {
            Thing::Wall(b) => b.wall.size = s,
            Thing::Timber(t) => t.size = s,
            Thing::Eave { length, .. } => *length = s.x,
            Thing::Surface(p) => p.metres = s.truncate(),
            Thing::Tree(t) => (t.height, t.spread) = (s.y, s.x.max(s.z) / s.y),
            Thing::Hedge(h) => h.size = s,
            Thing::Reeds(r) => r.size = s,
        }
    }
    pub fn bake(&self) -> Baked {
        let clock = Clock::start();
        let mut out = Baked::new();
        let one = |mesh: MeshData, tex: usize| vec![Level { mesh, tex, until: EVER }];
        match self {
            Thing::Wall(b) => {
                let p = &b.wall;
                let mid = Vec3::X * p.size.x * -0.5;
                let (w, loose) = come_down(p);
                // Nothing may be left of a tiny one.
                if w.lods.is_empty() { return out }
                // A light level is close enough for things to grow on and to catch snow.
                let shape = w.lods[w.lods.len().min(3) - 1].mesh.clone();
                out.solid("wall", mid, w);
                // Chips and heap end where the farthest level of the wall begins.
                let far = out.parts.last().map_or(EVER, |p| if p.levels.len() > 1 { p.levels[p.levels.len() - 2].until } else { EVER });
                for (i, (name, f, at)) in laid_out(p, loose, b.rubble).into_iter().enumerate() {
                    if name == "block" { out.solid(&format!("block{i}"), mid + at, f) } else { out.solid_until(name, mid + at, f, far) }
                }
                if let Some(ivy) = &b.ivy {
                    let c = ivy.climb(&shape, Vec3::new(p.size.x * 0.86, 0.05, p.size.z * 0.5 + 0.1), 1024);
                    let bark = generate_sheet(&SheetParams { material: Material::Bark(Bark::default()), metres: Vec2::ONE, texture_size: 512, ..Default::default() });
                    let t = out.tex(bark.tex);
                    out.part("ivy_stems", mid, one(c.stems, t), false, 0.0);
                    let t = out.tex(c.leaves.tex);
                    out.part("ivy_leaves", mid, one(c.leaves.mesh, t), true, 1.6);
                }
                if let Some(s) = &b.snow {
                    let t = out.tex(snow_sheet(p.seed, 1024).tex);
                    out.part("snow", mid, one(s.settle(&shape), t), false, 0.0);
                    out.part("drift", mid, one(s.drift(&shape, 0.0, s.depth * 7.0), t), false, 0.0);
                }
                if b.icicles > 0.0 {
                    let t = out.tex(ice_sheet(p.seed, 512).tex);
                    let (y, z) = (p.size.y - 0.03, p.size.z * 0.5 + 0.02);
                    out.part("icicles", mid, one(icicles(&[Vec3::new(0.05, y, z), Vec3::new(p.size.x - 0.05, y, z)], b.icicles, 0.8, p.seed), t), false, 0.0);
                }
            }
            Thing::Timber(t) => out.solid("timber", Vec3::ZERO, generate_timber(t)),
            Thing::Eave { roof, length, seed, texture_size } => {
                let p = roof.eave(*length, *seed, *texture_size, 30_000);
                out.solid("eave", Vec3::new(-length * 0.5, 0.3, 0.0), p);
            }
            Thing::Surface(p) => {
                let s = generate_sheet(p);
                let flat = matches!(p.material, Material::Road(_) | Material::Powder(_));
                let mesh = panel(&s, flat);
                // A road stands clear of the ground it is laid on.
                let up = if flat { Vec3::Y * (0.01 - s.height.low) } else { Vec3::ZERO };
                let t = out.tex(s.tex);
                out.part("surface", up, one(mesh, t), false, 0.0);
            }
            Thing::Tree(p) => {
                let t = generate_tree(p);
                out.turning = Some(t.turning);
                let bark = out.tex(t.bark.tex);
                let leaf = t.leaves.map(|l| out.tex(l));
                let far = out.tex(t.far.tex);
                let (mut wood, mut leaves) = (vec![], vec![]);
                for l in t.lods {
                    wood.push(Level { mesh: l.wood, tex: bark, until: l.until });
                    if let Some(tex) = leaf { leaves.push(Level { mesh: l.leaves, tex, until: l.until }) }
                }
                let near = wood.last().map_or(0.0, |l| l.until);
                out.part("wood", Vec3::ZERO, wood, false, TreeAsset::SWINGS);
                // The cards of a bare birch, beech or oak show round twigs. A renderer can light them as such, so they have a name of their own.
                let twigs = matches!(p.kind, TreeKind::Birch | TreeKind::Beech | TreeKind::Oak) && !p.dead && p.leaves <= 0.0;
                out.part(if twigs { "twigs" } else { "leaves" }, Vec3::ZERO, leaves, true, TreeAsset::SWINGS);
                // It starts where the last real level stops.
                out.part("far", Vec3::ZERO, vec![Level { mesh: MeshData::default(), tex: far, until: near }, Level { mesh: t.far.mesh, tex: far, until: EVER }], true, TreeAsset::SWINGS);
            }
            Thing::Hedge(h) => {
                let l = h.grow();
                let t = out.tex(l.tex);
                out.part("hedge", Vec3::ZERO, one(l.mesh, t), true, 1.8);
            }
            Thing::Reeds(r) => {
                let l = r.grow();
                let t = out.tex(l.tex);
                out.part("reeds", Vec3::ZERO, one(l.mesh, t), true, 1.1);
            }
        }
        out.ms = clock.ms();
        out
    }
}
/// A tile with its real relief.
fn panel(s: &Sheet, flat: bool) -> MeshData {
    let m = s.params.metres;
    let n = 256usize;
    let mut out = MeshData::default();
    for j in 0..=n {
        for i in 0..=n {
            let (u, v) = (i as f32 / n as f32, j as f32 / n as f32);
            let h = s.height.metres((u * s.height.width as f32) as u32, (v * s.height.height as f32) as u32);
            let (x, y) = ((u - 0.5) * m.x, (1.0 - v) * m.y);
            let (p, nn) = if flat { (Vec3::new(x, h, m.y * 0.5 - y), Vec3::Y) } else { (Vec3::new(x, y, h), Vec3::Z) };
            // The normal map already holds the relief, so the mesh keeps the plain direction.
            out.push(p, nn, Vec2::new(u, v), Vec3::X.extend(1.0), Vec2::new(0.0, 1.0));
        }
    }
    let row = n as u32 + 1;
    for j in 0..n as u32 {
        for i in 0..n as u32 {
            let a = j * row + i;
            out.idx.extend([a, a + row, a + 1, a + 1, a + row, a + row + 1]);
        }
    }
    out
}
/// Surfaces by name, for dressing a mesh.
pub fn materials() -> Vec<(&'static str, Material)> {
    let mut v: Vec<(&'static str, Material)> = vec![
        ("Limestone blocks", Material::Masonry(Masonry::of(Style::Cut, RockKind::Limestone))),
        ("Sandstone blocks", Material::Masonry(Masonry::of(Style::Cut, RockKind::Sandstone))),
        ("Granite blocks", Material::Masonry(Masonry::of(Style::Cut, RockKind::Granite))),
        ("Ashlar", Material::Masonry(Masonry::of(Style::Ashlar, RockKind::Limestone))),
        ("Rubble wall", Material::Masonry(Masonry::of(Style::Rubble, RockKind::Limestone))),
        ("Laid slates", Material::Masonry(Masonry::of(Style::Slates, RockKind::Slate))),
        ("Brick", Material::Masonry(Masonry::of(Style::Brick, RockKind::Slate))),
        ("Plaster", Material::Plaster(Plaster::default())),
        ("Rusted metal", Material::Metal(Metal::default())),
        ("Slate roof", Material::Roof(Roof::of(Cover::Slate))),
        ("Shingle roof", Material::Roof(Roof::of(Cover::Shingle))),
        ("Thatch", Material::Roof(Roof::of(Cover::Thatch))),
        ("Ice", Material::Ice(Ice::default())),
    ];
    for (n, k) in [("Granite cliff", RockKind::Granite), ("Sandstone cliff", RockKind::Sandstone), ("Limestone cliff", RockKind::Limestone), ("Basalt cliff", RockKind::Basalt), ("Slate cliff", RockKind::Slate), ("Quartzite cliff", RockKind::Quartzite)] {
        v.push((n, Material::Cliff(Cliff { kind: k, ..Default::default() })));
    }
    for (n, t) in [("Pine bark", TreeKind::Pine), ("Oak bark", TreeKind::Oak), ("Beech bark", TreeKind::Beech), ("Birch bark", TreeKind::Birch)] {
        v.push((n, Material::Bark(Bark { tree: t, ..Default::default() })));
    }
    v
}
/// One file with everything in it. `lods` adds the lighter levels, named _LOD0, _LOD1 and so on; without it only the finest goes in.
pub fn to_glb(b: &Baked, lods: bool) -> std::io::Result<Vec<u8>> {
    use crate::export::*;
    // A texture that leaves use is double sided.
    let used = |t: usize| b.parts.iter().any(|p| p.leafy && p.levels.iter().any(|l| l.tex == t));
    let (mut mats, mut nodes, mut at) = (vec![], vec![], vec![None; b.tex.len()]);
    for p in b.parts.iter().filter(|p| lods || p.name != "far") {
        for (i, l) in p.levels.iter().enumerate().filter(|l| !l.1.mesh.idx.is_empty()).take(if lods { 9 } else { 1 }) {
            let m = *at[l.tex].get_or_insert_with(|| { mats.push(GlbMaterial { name: format!("{}{}", p.name, l.tex), tex: &b.tex[l.tex], double_sided: used(l.tex) }); mats.len() - 1 });
            nodes.push(GlbNode { name: if lods { format!("{}_LOD{i}", p.name) } else { p.name.clone() }, mesh: &l.mesh, material: m, at: p.at });
        }
    }
    glb_bytes(&mats, &nodes)
}
