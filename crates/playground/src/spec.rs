//! Everything the playground shows, as plain data. Saved shots are this struct in JSON.
use artifactgen::cover::GroundParams;
use artifactgen::cover::ecology::{Layer, Site};
use artifactgen::rock::RockParams;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Renderer {
    Raster,
    RayTraced,
    PathTraced,
}
/// How the camera turns light into a picture. It never touches the assets.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub enum Film {
    AgX,
    Aces,
    Neutral,
    Tony,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    pub sun_height: f32,
    pub sun_turn: f32,
    pub cloud: f32,
    pub haze: f32,
    pub horizon: f32,
    /// A real sky: the name of a file in `skies/`. Empty uses the made-up sky above.
    pub hdri: String,
    pub hdri_turn: f32,
    /// EV100. Sunny noon is near 15, an overcast day near 13.
    pub exposure: f32,
    pub renderer: Renderer,
    pub film: Film,
    pub contrast: f32,
    pub saturation: f32,
}
impl Default for Light {
    fn default() -> Self {
        Light { sun_height: 42.0, sun_turn: 50.0, cloud: 0.3, haze: 0.3, horizon: 0.6, hdri: String::new(), hdri_turn: 0.0, exposure: 13.7, renderer: Renderer::Raster, film: Film::Aces, contrast: 1.0, saturation: 1.0 }
    }
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Cam {
    pub yaw: f32,
    pub pitch: f32,
    /// Metres from the target.
    pub dist: f32,
    pub target: [f32; 3],
    /// Lens length on a full-frame camera, in millimetres.
    pub lens: f32,
    pub fstop: f32,
    /// Aim at the plant of this layer nearest the middle; `target` counts from its foot.
    pub on: Option<usize>,
}
impl Cam {
    pub fn towards(&self, to: &Cam, t: f32) -> Cam {
        let mix = |a: f32, b: f32| a + (b - a) * t;
        Cam { yaw: mix(self.yaw, to.yaw), pitch: mix(self.pitch, to.pitch), dist: mix(self.dist, to.dist), target: std::array::from_fn(|i| mix(self.target[i], to.target[i])), lens: mix(self.lens, to.lens), fstop: mix(self.fstop, to.fstop), on: self.on }
    }
}
impl Default for Cam {
    fn default() -> Self {
        Cam { yaw: 20.0, pitch: 14.0, dist: 3.6, target: [0.0, 0.35, 0.0], lens: 50.0, fstop: 8.0, on: None }
    }
}
/// A meadow to the horizon, grown from the scene's plants.
#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
pub enum Field {
    #[default]
    None,
    /// Soil shows on a path.
    Path,
    Full,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Spec {
    pub show_rock: bool,
    pub rock: RockParams,
    /// What hammer and saw did to it, in order.
    pub hits: Vec<crate::smash::Hit>,
    /// For still pictures: seconds after the last hit. Below 0 everything has come to rest.
    pub moment: f32,
    /// Plain grey stone, to judge the form alone.
    pub clay: bool,
    /// The ground cover grows over the rock instead of the ground.
    pub dress: bool,
    /// How deep the rock sits, as a share of its size.
    pub sink: f32,
    /// Broken pieces of the same rock lying around it.
    pub debris: u32,
    /// Stones of a whole family lying around it, from pebbles up to a third of its size.
    pub rubble: u32,
    /// Settle the rock into the ground: how high soil climbs its foot, how much lies on top, and fine grain up close.
    pub settle: bool,
    pub foot: f32,
    pub top: f32,
    pub grain: bool,
    /// Real moss plants on top of the rock's own moss.
    pub tufts: bool,
    /// Pack textures as a game would.
    pub packed: bool,
    /// Show only this level of detail. -1 switches by distance.
    pub lod: i32,
    pub ground: GroundParams,
    pub site: Site,
    pub cover: Vec<Layer>,
    pub field: Field,
    pub light: Light,
    pub cam: Cam,
    /// Something built or grown, in the middle of the scene.
    pub thing: Option<artifactgen::thing::Thing>,
    /// Other kinds that stand among the copies, turn about.
    pub among: Vec<artifactgen::thing::Thing>,
    /// How many copies stand in rows behind the first, to judge the cost.
    pub copies: u32,
    /// What to leave out, to see what it costs. `stage::without` lists the names.
    pub off: Vec<String>,
    /// For films: where the camera ends. It moves there evenly.
    pub to: Option<Cam>,
    /// Counts up with every scene that is opened. Two states with the same number differ only by sliders and hits.
    #[serde(skip)]
    pub load: u32,
}
impl Default for Spec {
    fn default() -> Self {
        Spec { show_rock: true, rock: RockParams::default(), hits: vec![], moment: -1.0, clay: false, dress: false, sink: 0.05, debris: 0, rubble: 0, settle: false, foot: 0.35, top: 0.15, grain: true, tufts: true, packed: false, lod: -1, ground: GroundParams::default(), site: Site::default(), cover: vec![], field: Field::None, light: Light::default(), cam: Cam::default(), thing: None, among: vec![], copies: 0, off: vec![], to: None, load: 0 }
    }
}
