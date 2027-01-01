//! Builds the scene for a spec: asset, sky, camera, renderer.
use crate::smash::*;
use crate::spec::*;
use artifactgen::cover::ecology::{Layer, Obstacle, Plant, Site, carpet, carpet_within, dress, keeps_shape, plant, spot_area};
use artifactgen::cover::{CoverAsset, CoverParams, Ground, GroundParams, Species, generate_cover, generate_ground};
use artifactgen::cover::meadow::{Density, Meadow, MeadowParams, meadow};
use artifactgen::thing::{Baked, Thing};
use artifactgen::rock::{Detail, FamilyParams, RockAsset, RockError, RockFamily, RockKind, RockParams, generate, generate_detail, generate_unless, generate_family, presets};
use bevy::anti_alias::taa::TemporalAntiAliasing;
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::camera::{CameraMainTextureUsages, Exposure, Hdr, RenderTarget};
use bevy::core_pipeline::prepass::{DepthPrepass, MotionVectorPrepass, NormalPrepass};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::light::{CascadeShadowConfig, CascadeShadowConfigBuilder, DirectionalLightShadowMap, EnvironmentMapLight, GeneratedEnvironmentMapLight, ShadowFilteringMethod, Skybox};
use bevy::pbr::{DefaultOpaqueRendererMethod, ContactShadows, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::post_process::bloom::Bloom;
use bevy::post_process::dof::{DepthOfField, DepthOfFieldMode};
use bevy::material::OpaqueRendererMethod;
use bevy::prelude::*;
use bevy::render::render_resource::{TextureFormat, TextureUsages};
use bevy::render::view::screenshot::{Screenshot, save_to_disk};
use crate::rt::*;
use bevy_artifactgen::hdri::Hdri;
use bevy_artifactgen::sky::Sky;
use bevy_artifactgen::*;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};

/// What a meadow grows from.
type Sown = (MeadowParams, Vec<Layer>, GroundParams);
fn sown(s: &Spec) -> Option<Sown> {
    // One thread bakes it in a browser, so there it has half the tiles.
    let variants = if cfg!(target_arch = "wasm32") { 2 } else { 4 };
    (s.field != Field::None).then(|| (MeadowParams { site: Site { gaps: 0.0, ..s.site.clone() }, variants, ..default() }, s.cover.clone(), s.ground.clone()))
}
#[derive(Resource)]
pub struct Current(pub Spec);

#[derive(Resource)]
pub struct Shots {
    list: Vec<(String, Spec)>,
    out: String,
    at: usize,
    frame: u32,
    size: UVec2,
    target: Handle<Image>,
    /// Half size and a short settle, for looking while working.
    quick: bool,
    /// Print how long frames take instead of saving pictures.
    time: bool,
    from: bevy::platform::time::Instant,
    /// Milliseconds of each frame, and how long the processor stood waiting for the graphics card at its end. That is not the card's own time.
    took: Vec<(f32, f32)>,
    /// Save this many frames of every scene, a thirtieth of a second apart, with the wind blowing.
    pub film: u32,
    /// Since when this scene stands there and waits for the path tracer.
    held: Option<bevy::platform::time::Instant>,
}
impl Shots {
    pub fn new(list: Vec<(String, Spec)>, out: String, quick: bool, time: bool) -> Self {
        Shots { list, out, at: 0, frame: 0, size: UVec2::ZERO, target: Handle::default(), quick, time, from: bevy::platform::time::Instant::now(), took: vec![], film: 0, held: None }
    }
}
/// A shot is a spec plus optional "name", "preset", and "fit": {"kind", "box", "seed", "cliff"} for a rock that suits its size.
/// Values under "rock" go on top.
pub fn read_shot(v: serde_json::Value) -> (String, Spec) {
    let name = v["name"].as_str().unwrap_or("shot").to_string();
    let mut base = serde_json::to_value(Spec::default()).unwrap();
    if let Some(p) = v["preset"].as_str()
        && let Some((_, r)) = presets().into_iter().find(|x| x.0 == p)
    {
        base["rock"] = serde_json::to_value(r).unwrap();
    }
    let f = &v["fit"];
    if let Ok(size) = serde_json::from_value::<Vec3>(f["box"].clone()) {
        let kind = serde_json::from_value(f["kind"].clone()).unwrap_or(RockKind::Granite);
        let make = if f["cliff"] == true { RockParams::cliff } else { RockParams::fit };
        base["rock"] = serde_json::to_value(make(kind, size, f["seed"].as_u64().unwrap_or(7) as u32).expect("fit")).unwrap();
    }
    merge(&mut base, &v);
    (name, serde_json::from_value(base).expect("spec"))
}
fn merge(a: &mut serde_json::Value, b: &serde_json::Value) {
    if let (Some(x), Some(y)) = (a.as_object_mut(), b.as_object()) {
        for (k, v) in y {
            merge(x.entry(k.clone()).or_insert(serde_json::Value::Null), v);
        }
    } else {
        *a = b.clone();
    }
}

/// Everything the scene needs, built off the main thread. Parts that did not change are kept.
#[derive(Default, Clone)]
pub struct Made {
    spec: Spec,
    draft: bool,
    /// The settings moved on before this was done.
    stopped: bool,
    /// A worker failed, and why. The scene before this one stays.
    lost: Option<String>,
    pub rock: Option<(RockParams, Arc<RockAsset>)>,
    debris: Option<(RockParams, Vec<Arc<RockAsset>>)>,
    /// The rock after hammer and saw, and a bake of every part. A part that could not be baked keeps its place without one: hits name
    /// parts by their number.
    broken: Option<Broken>,
    pub bits: Vec<(RockParams, Option<Arc<RockAsset>>)>,
    pub base: Vec3,
    /// What grows on each part of the rock.
    coat: Vec<Vec<Plant>>,
    family: Option<(FamilyParams, Arc<RockFamily>)>,
    grain: Option<(RockKind, Arc<Detail>)>,
    /// Why the rock could not be made.
    fault: Option<RockError>,
    pub ground: Option<(GroundParams, Arc<Ground>)>,
    pub cover: Vec<(CoverParams, Arc<CoverAsset>)>,
    field: Option<(Sown, Arc<Meadow>)>,
    moss: Option<(CoverParams, Arc<CoverAsset>)>,
    plants: Arc<Vec<Plant>>,
    carpet: Arc<Vec<[artifactgen::MeshData; 3]>>,
    /// Which of them rays get in each ring, see `ray_lawn`. Empty without rays.
    rings: Vec<[Option<usize>; 3]>,
    pub thing: Option<(Thing, Arc<Baked>)>,
    among: Vec<(Thing, Arc<Baked>)>,
}
#[derive(Resource)]
pub struct Forge {
    tx: mpsc::Sender<Made>,
    rx: Mutex<mpsc::Receiver<Made>>,
    busy: bool,
    /// What is on screen is a draft.
    rough: bool,
    drafting: bool,
    /// Key of the last full build that was shown, and of the last draft.
    built: Option<String>,
    drafted: Option<String>,
    /// Key of settings that no worker could bake. Other settings are a new try.
    lost: Option<String>,
    seen: String,
    since: bevy::platform::time::Instant,
    last: Made,
    last_draft: Made,
    /// A full build that came too late to be shown. Its parts can still be used.
    spare: Made,
    /// Tells the running full bake that nobody waits for it any more.
    stop: Arc<AtomicBool>,
}
impl Forge {
    fn new() -> Forge {
        let (tx, rx) = mpsc::channel();
        Forge { tx, rx: Mutex::new(rx), busy: false, rough: false, drafting: false, built: None, drafted: None, lost: None, seen: String::new(), since: bevy::platform::time::Instant::now(), last: Made::default(), last_draft: Made::default(), spare: Made::default(), stop: Arc::default() }
    }
    /// Takes in the settings of now. False if they did not work and nothing has changed since.
    fn tries(&mut self, k: &str) -> bool {
        if self.seen != k {
            // Only one bake at a time keeps the computer quick.
            self.stop.store(true, Ordering::Relaxed);
            self.stop = Arc::default();
            self.seen = k.into();
            self.since = bevy::platform::time::Instant::now();
            // Whoever comes back to settings that did not work gets a new try.
            self.lost = None;
        }
        self.lost.as_deref() != Some(k)
    }
    /// Takes in a finished build. True if it belongs on screen now; only then does it count as built.
    fn takes(&mut self, made: &Made, now: &Spec) -> bool {
        let k = key(&made.spec);
        if made.draft {
            self.drafting = false;
            // The camera changes with the renderer at once, and the meshes of the one before don't suit it.
            if made.spec.light.renderer != now.light.renderer { return false }
            // While a slider moves, a draft of a moment ago is a good look. After a hit, an undo or a new scene it shows the wrong thing.
            if self.built.as_deref() == Some(&key(now)) || !same_scene(&made.spec, now) {
                // The last draft may still be on screen, and the mouse aims at it.
                if !self.rough { self.last_draft = made.clone() }
                self.drafted = None;
                return false;
            }
            self.last_draft = made.clone();
        } else {
            self.busy = false;
            // The sliders moved on while this baked.
            if k != key(now) {
                self.spare = made.clone();
                return false;
            }
            self.last = made.clone();
            self.spare = Made::default();
            self.built = Some(k);
        }
        self.rough = made.draft;
        true
    }
    pub fn made(&self) -> &Made {
        &self.last
    }
    /// Every part of the rock, where it rests. One that can't be hit has no shape: a splinter, or a part that is not on screen.
    pub fn targets(&self) -> Vec<(Transform, Option<Arc<RockAsset>>)> {
        let m = if self.rough { &self.last_draft } else { &self.last };
        match (&m.broken, &m.rock) {
            (Some(b), _) => b.parts.iter().zip(&m.bits).map(|(p, a)| (Transform::from_translation(p.pos).with_rotation(p.rot), a.1.clone().filter(|_| !p.is_splinter()))).collect(),
            (None, Some((_, r))) => vec![(Transform::from_translation(m.base), Some(r.clone()))],
            _ => vec![],
        }
    }
    pub fn ready(&self, s: &Spec) -> bool {
        self.built.as_deref() == Some(&key(s))
    }
    /// What this spec asks for is on screen, as a draft or in full.
    pub fn shown(&self, s: &Spec) -> bool {
        let k = key(s);
        self.ready(s) || (self.rough && key(&self.last_draft.spec) == k)
    }
    pub fn state(&self) -> &'static str {
        if self.busy { "baking full quality..." } else if self.drafting { "drafting..." } else if self.built.as_deref() != Some(&self.seen) { "draft" } else { "full quality" }
    }
}
/// Opens the real window, waits for the full bake, times frames and saves what is on screen.
#[derive(Resource)]
pub struct Smoke {
    out: String,
    frames: u32,
    from: bevy::platform::time::Instant,
}
impl Smoke {
    pub fn new(out: String) -> Self {
        Smoke { out, frames: 0, from: bevy::platform::time::Instant::now() }
    }
}
pub fn smoke(mut s: ResMut<Smoke>, forge: Res<Forge>, cur: Res<Current>, info: Res<Info>, mut cmd: Commands, mut exit: MessageWriter<AppExit>, robot: Option<Res<crate::ui::Robot>>) {
    if !forge.ready(&cur.0) || robot.is_some_and(|r| !r.at.is_empty()) {
        return;
    }
    if let Some(e) = &forge.last.fault {
        error!("{}: NO ROCK: {e}", s.out);
        exit.write(AppExit::error());
        return;
    }
    s.frames += 1;
    if s.frames == 60 {
        s.from = bevy::platform::time::Instant::now();
    }
    if s.frames == 360 {
        println!("window: {:.1} ms a frame; {}", s.from.elapsed().as_secs_f32() * 1000.0 / 300.0, info.0);
        cmd.spawn(Screenshot::primary_window()).observe(save_to_disk(s.out.clone()));
    }
    if s.frames == 400 {
        exit.write(AppExit::Success);
    }
}
/// What was built, and what the ray tracers leave out of it.
#[derive(Resource, Default)]
pub struct Info(pub String, pub String);
/// Does this graphics card trace rays at all?
#[derive(Resource, Default)]
pub struct HasRays(pub bool);
#[cfg(not(target_arch = "wasm32"))]
fn look_for_rays(card: Option<Res<bevy::render::renderer::RenderDevice>>, mut has: ResMut<HasRays>) { has.0 = card.is_some_and(|c| c.features().contains(SolariPlugins::required_wgpu_features())) }
/// Without rays a scene that asks for them is drawn the usual way. A picture for a file would pass for something else, so there it is an error.
fn only_with_rays(has: Res<HasRays>, shots: Option<Res<Shots>>, cur: Option<ResMut<Current>>, mut exit: MessageWriter<AppExit>) {
    let Some(mut cur) = cur else { return };
    if has.0 || cur.0.light.renderer == Renderer::Raster { return }
    if shots.is_some() {
        error!("this graphics card has no ray tracing that the playground can use, and a scene asks for {:?}", cur.0.light.renderer);
        exit.write(AppExit::error());
    }
    cur.0.light.renderer = Renderer::Raster;
}
/// The path tracer is still being asked to forget, so its picture does not grow yet. A picture for a file waits until that is over.
#[derive(Resource, Default)]
struct Renewing(bool);
/// In how many ready frames the path tracer is asked to forget its samples after a change. A new shape reaches the rays a frame or two after it stands in the scene.
#[cfg(not(target_arch = "wasm32"))]
const ANEW: u32 = 8;
/// Frames in which it was asked to, with its shader and the scene ready. Bevy does not report the clearing itself, so this is no proof of it.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource, Clone, Default)]
struct Forgot(Arc<std::sync::atomic::AtomicU32>);
/// Runs after each frame on the drawing side. Bevy's path tracer passes over a frame, and its reset with it, while its shader or the scene is not ready.
#[cfg(not(target_arch = "wasm32"))]
fn count_forgotten(cam: Query<&Pathtracer>, scene: Option<Res<bevy::solari::scene::RaytracingSceneBindings>>, shaders: Res<bevy::render::render_resource::PipelineCache>, forgot: Res<Forgot>) {
    use bevy::render::render_resource::{CachedPipelineState, PipelineDescriptor};
    let ready = || shaders.pipelines().any(|p| matches!(&p.descriptor, PipelineDescriptor::ComputePipelineDescriptor(d) if d.label.as_deref() == Some("pathtracer_pipeline")) && matches!(p.state, CachedPipelineState::Ok(_)));
    if cam.iter().any(|p| p.reset) && scene.is_some_and(|s| s.bind_group.is_some()) && ready() { forgot.0.fetch_add(1, Ordering::Relaxed); }
}
/// Bevy's smoothing keeps up to 98.5 % of the picture before, so a crown carried the brightness of the last scene for some hundred frames. New things on
/// screen start with a clean slate, for a few frames, as they do not all appear in the first. So does every picture for a file, also if only its light is
/// another one. Whoever drags the sun by hand keeps the smoothing.
const CLEAN: u32 = 4;
fn forget_last_scene(mut cam: Query<&mut TemporalAntiAliasing, With<MainCam>>, new: Query<(), Added<Content>>, shots: Option<Res<Shots>>, mut left: Local<u32>) {
    if !new.is_empty() || shots.is_some_and(|s| s.frame == 1) { *left = CLEAN }
    if *left == 0 { return }
    *left -= 1;
    for mut t in &mut cam { t.reset = true }
}
/// Bevy's path tracer averages all its samples, and forgets them only when the camera moves. So a new scene showed the old one for hundreds of frames.
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::type_complexity)]
fn start_anew(mut cam: Query<&mut Pathtracer, With<MainCam>>, moved: Query<(), (With<Content>, Or<(Added<Content>, Changed<GlobalTransform>)>)>, mut gone: RemovedComponents<Content>, cur: Option<Res<Current>>, rays: Query<(), With<RaytracingMesh3d>>, (forgot, mut renewing): (Res<Forgot>, ResMut<Renewing>), mut last: Local<Option<Light>>, mut since: Local<Option<u32>>) {
    let light = cur.map(|c| c.0.light.clone());
    let now = forgot.0.load(Ordering::Relaxed);
    if gone.read().count() > 0 || !moved.is_empty() || *last != light {
        *since = Some(now);
        *last = light;
    }
    // Without any shape for rays Bevy leaves the usual picture alone, so there is nothing to wait for.
    if rays.is_empty() || since.is_some_and(|s| now.wrapping_sub(s) >= ANEW) { *since = None }
    renewing.0 = since.is_some() && !cam.is_empty();
    for mut p in &mut cam { if p.reset != since.is_some() { p.reset = since.is_some() } }
}
/// What the panel says about rays in this scene. `leafy`: something here has leaves or twigs on cards. `some`: something here has a shape for
/// rays. Bevy's path tracer draws over the usual picture only then.
fn rays_lack(r: Renderer, field: Field, leafy: bool, some: bool) -> String {
    let r = if some || r == Renderer::Raster { r } else { Renderer::RayTraced };
    let mut out = vec![];
    if r != Renderer::Raster && field != Field::None { out.push(if r == Renderer::RayTraced { "The wide meadow is drawn the usual way here, without shadows." } else { "The wide meadow is not shown here: its grass exists only in the usual way of drawing." }) }
    if r != Renderer::Raster && leafy { out.push(if r == Renderer::RayTraced { "Leaves and fine twigs of trees, hedges, reeds and ivy are drawn the usual way here. They cast no shadow yet." } else { "Leaves and fine twigs of trees, hedges, reeds and ivy are not shown here yet." }) }
    out.join(" ")
}
/// Is there something on cards that rays leave out? A stand-in for the distance does not count: near by nothing of it shows.
fn on_cards(b: &Baked) -> bool { b.parts.iter().any(|p| p.leafy && p.levels.first().is_some_and(|l| !l.mesh.idx.is_empty())) }
/// Rays meet both sides of every blade at every distance. The most triangles in one lawn tile, both sides counted, and in all tiles together.
const RAY_TILE: usize = 600_000;
const RAY_LAWN: usize = 60_000_000;
/// Does a lawn tile lie here at all? The smallest circle means: tiles alone, for wide views.
fn tile_at(s: &Spec, c: Vec2) -> bool { !(s.site.radius > 0.5 && c.length() < s.site.radius + s.ground.size * 0.2) && c.length() <= 36.0 }
/// Near the middle of the scene, further out, or far away.
fn ring(c: Vec2) -> usize { artifactgen::cover::ecology::CARPET_METRES.iter().filter(|d| c.length() > **d).count() }
/// Rays have no levels of detail, so each place keeps one thickness of its lawn tile, by its ring: that is the first list. The second: how many
/// triangles each thickness may have at most. `tris`: what they have, one side. `solid`: this kind `keeps_shape`. `places`: tiles in each ring.
/// Grass gives way first. Solid things grow fewer only where they alone take more than half of everything.
fn ray_lawn(tris: &[[usize; 3]], solid: &[bool], places: [usize; 3]) -> Vec<([Option<usize>; 3], [usize; 3])> {
    let tile = (RAY_TILE / 2) as f64;
    let rings: Vec<[Option<usize>; 3]> = tris.iter().map(|t| std::array::from_fn(|ring| {
        let some = || (ring..3).filter(|l| t[*l] > 0);
        some().find(|l| t[*l] as f64 <= tile).or(some().last())
    })).collect();
    let cost = |k: usize| rings[k].iter().zip(places).map(|(l, n)| l.map_or(0.0, |l| (tris[k][l] as f64).min(tile) * 2.0 * n as f64)).sum::<f64>();
    let of = |s: bool| (0..tris.len()).filter(|k| solid[*k] == s).map(cost).sum::<f64>();
    let (firm, grass, all) = (of(true), of(false), RAY_LAWN as f64);
    let firm_share = ((all - grass).max(all * 0.5) / firm.max(1.0)).min(1.0);
    let grass_share = ((all - firm * firm_share) / grass.max(1.0)).min(1.0);
    rings.into_iter().zip(tris).zip(solid).map(|((r, t), s)| (r, t.map(|n| ((n as f64).min(tile) * if *s { firm_share } else { grass_share }) as usize))).collect()
}
/// What the rays' own shapes add up to: shapes, triangles, bytes of mesh, and how often they stand in the scene, with the triangles of all places.
#[derive(Default)]
struct RayCost { shapes: usize, tris: usize, bytes: usize, copies: usize, placed: usize }
impl RayCost {
    fn shape(&mut self, m: &artifactgen::MeshData) { self.shapes += 1; self.tris += m.tris(); self.bytes += m.pos.len() * 48 + m.idx.len() * 4 }
}
#[derive(Component)]
struct Content;
/// A part of the rock that may still be falling.
#[derive(Component)]
struct Loose(Part);
/// The last hit that was shown, and when its pieces began to fall.
#[derive(Resource, Default)]
struct Falling {
    load: u32,
    hits: Vec<Hit>,
    since: f32,
}
impl Falling {
    /// A scene was opened whose bake is already there. Its pieces lie at rest, and the next hit makes them fall.
    fn open(&mut self, s: &Spec) {
        if self.load != s.load {
            *self = Falling { load: s.load, hits: if s.show_rock { s.hits.clone() } else { vec![] }, since: -100.0 };
        }
    }
    /// These hits are on screen now. Only a new one on top of the last ones sets pieces falling. After an undo, or in another scene, they
    /// lie at rest.
    fn now(&mut self, load: u32, hits: &[Hit], time: f32) {
        if self.load != load || self.hits != hits {
            let new = self.load == load && hits.len() > self.hits.len() && hits.starts_with(&self.hits);
            *self = Falling { load, hits: hits.to_vec(), since: if new { time } else { -100.0 } };
        }
    }
}
#[derive(Component)]
pub struct MainCam;
#[derive(Component)]
struct Sun;

pub struct StagePlugin;
/// How long the processor waited for the graphics card after the last frame, in microseconds. Work the card did earlier is not in it.
static GPU: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// Waits until the GPU is done with each frame, so times are true.
fn finish_frame(dev: Res<bevy::render::renderer::RenderDevice>) {
    let t = bevy::platform::time::Instant::now();
    let _ = dev.poll(bevy::render::render_resource::PollType::wait_indefinitely());
    GPU.store(t.elapsed().as_micros() as u32, Ordering::Relaxed);
}
fn median(v: &mut [f32]) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}
/// Leaves out what `Spec::off` names: ssao, contact, soft (sun shadows), dof, taa, bloom, sky_once (filters the sky's light every frame, as Bevy does), sun_shadow, prepass (needs ssao, contact, taa and dof off too).
/// `receive` handles the parts of a thing: its part names, a name with a level such as leaves:2, turning (the old far tree), tree_shadow, through (light through leaves), cut (holes in leaves), cut_twice (see `ThingHandles::cut_once`).
/// Is this a device that gives a shader no more than 16 textures? Browsers promise no more.
#[derive(Resource)]
struct Few(bool);
#[allow(clippy::type_complexity)]
fn without(mut cmd: Commands, few: Res<Few>, turf: Query<(), With<MeshMaterial3d<TurfMaterial>>>, cur: Option<Res<Current>>, cam: Single<Entity, With<MainCam>>, sun: Single<(Entity, &mut DirectionalLight), With<Sun>>, mut last: Local<Vec<String>>) {
    let Some(cur) = cur else { return };
    let mut off = cur.0.off.clone();
    // The mixed ground with sky and SSAO takes 17 textures. What counts is the ground on screen: while the next scene bakes, the old one stays.
    if few.0 && !turf.is_empty() { off.push("ssao".into()) }
    let has = |n: &str| off.iter().any(|o| o == n);
    let e = *cam;
    let (_, mut d) = sun.into_inner();
    // `light` turns the shadows on again whenever the light changes.
    if has("sun_shadow") && d.shadow_maps_enabled { d.shadow_maps_enabled = false }
    if off == *last { return }
    if !has("sun_shadow") { d.shadow_maps_enabled = cur.0.light.renderer == Renderer::Raster }
    d.contact_shadows_enabled = !has("contact");
    #[cfg(not(target_arch = "wasm32"))]
    { d.soft_shadow_size = (!has("soft")).then_some(0.6); }
    let mut c = cmd.entity(e);
    if has("ssao") { c.remove::<ScreenSpaceAmbientOcclusion>(); } else { c.insert(ssao()); }
    if has("contact") { c.remove::<ContactShadows>(); } else { c.insert(contact()); }
    if has("taa") { c.remove::<TemporalAntiAliasing>(); } else { c.insert(TemporalAntiAliasing::default()); }
    if has("bloom") { c.remove::<Bloom>(); } else { c.insert(Bloom { intensity: 0.04, ..Bloom::NATURAL }); }
    if has("dof") { c.remove::<DepthOfField>(); }
    if has("prepass") { c.remove::<(DepthPrepass, NormalPrepass, MotionVectorPrepass)>(); } else { c.insert((DepthPrepass, NormalPrepass, MotionVectorPrepass)); }
    *last = off;
}
/// High takes 18 samples a pixel, Ultra 54. In 20 blind votes on five close views 19 saw no difference.
fn ssao() -> ScreenSpaceAmbientOcclusion {
    ScreenSpaceAmbientOcclusion { quality_level: ScreenSpaceAmbientOcclusionQualityLevel::High, radius: 0.22, constant_object_thickness: 0.03 }
}
fn contact() -> ContactShadows {
    ContactShadows { linear_steps: 24, thickness: 0.004, length: 0.03 }
}
impl Plugin for StagePlugin {
    fn build(&self, app: &mut App) {
        let calm = app.world().contains_resource::<Shots>();
        let film = app.world().get_resource::<Shots>().is_some_and(|s| s.film > 0);
        if film {
            app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::from_secs_f64(1.0 / 30.0)));
        }
        if app.world().get_resource::<Shots>().is_some_and(|s| s.time)
            && let Some(r) = app.get_sub_app_mut(bevy::render::RenderApp)
        {
            r.add_systems(bevy::render::Render, finish_frame.in_set(bevy::render::RenderSystems::Cleanup));
        }
        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins((SolariPlugins, PathtracingPlugin));
        #[cfg(target_arch = "wasm32")]
        app.init_non_send::<Orders>().add_systems(Update, gather.after(build).before(receive));
        app.add_plugins((CoverPlugin, MeadowPlugin, StonePlugin, crate::sky_once::SkyOncePlugin))
            .insert_resource(Wind { strength: std::env::var("WIND").ok().and_then(|w| w.parse().ok()).unwrap_or(if calm && !film { 0.0 } else { 0.35 }), ..default() })
            .insert_resource(DefaultOpaqueRendererMethod::forward())
            .insert_resource(Few(cfg!(target_arch = "wasm32")))
            .insert_resource(Forge::new())
            .insert_resource(DirectionalLightShadowMap { size: 4096 })
            .insert_resource(GlobalAmbientLight::NONE)
            .init_resource::<Info>()
            .init_resource::<Falling>()
            .add_systems(Startup, setup)
            .init_resource::<HasRays>()
            .init_resource::<Renewing>()
            .add_systems(Update, (drive_shots, only_with_rays, build, light, receive, drop_pieces, camera, without, reach, forget_last_scene).chain());
        #[cfg(not(target_arch = "wasm32"))]
        {
            let forgot = Forgot::default();
            app.insert_resource(forgot.clone()).add_systems(PreStartup, look_for_rays).add_systems(Update, start_anew.after(reach));
            if let Some(r) = app.get_sub_app_mut(bevy::render::RenderApp) { r.insert_resource(forgot).add_systems(bevy::render::Render, count_forgotten.in_set(bevy::render::RenderSystems::Cleanup)); }
        }
    }
}

fn section(contrast: f32) -> ColorGradingSection {
    ColorGradingSection { contrast, ..default() }
}
fn setup(mut cmd: Commands, shots: Option<ResMut<Shots>>, mut images: ResMut<Assets<Image>>) {
    let mut cam = cmd.spawn((
        MainCam,
        Walker,
        Camera3d::default(),
        Hdr,
        Msaa::Off,
        CameraMainTextureUsages::default().with(TextureUsages::STORAGE_BINDING),
        Bloom { intensity: 0.04, ..Bloom::NATURAL },
        TemporalAntiAliasing::default(),
        ShadowFilteringMethod::Temporal,
        contact(),
        ssao(),
    ));
    if let Some(mut s) = shots {
        let half = std::env::var_os("HALF").is_some();
        s.size = if s.time && half { UVec2::new(960, 540) } else if s.time { UVec2::new(1920, 1080) } else if s.quick { UVec2::new(1500, 1000) } else if half { UVec2::new(1500, 1000) } else { UVec2::new(3000, 2000) };
        let mut img = Image::new_target_texture(s.size.x, s.size.y, TextureFormat::Rgba8UnormSrgb, None);
        img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
        s.target = images.add(img);
        cam.insert(RenderTarget::Image(s.target.clone().into()));
    }
    cmd.spawn((
        Sun,
        DirectionalLight { shadow_maps_enabled: true, contact_shadows_enabled: true, #[cfg(not(target_arch = "wasm32"))] soft_shadow_size: Some(0.6), shadow_depth_bias: 0.01, shadow_normal_bias: 0.6, ..default() },
        shadows_to(REACH),
        Transform::default(),
    ));
}

/// A level sheet for soil. Its normal map has green towards increasing V, against Bevy's own tangents, or its bumps are lit from the wrong side.
fn soil_sheet(size: f32) -> Mesh {
    let mut m = Plane3d::default().mesh().size(size, size).build();
    m.insert_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1.0, 0.0, 0.0, -1.0]; m.count_vertices()]);
    m
}
/// How far the sun's shadow maps reach, in metres. Bevy ends them without a fade. Over a wide meadow one sees that line from a hill, so there
/// they reach further. They get coarser by that from 2.5 m on, and there are no more than four of them, so rocks and trees keep the sharp ones.
/// In our wide meadow 120 m cost 1.0 ms a frame more than 40 for an eye in the grass, and 0.8 from 15 m up (M3 Pro, 1920 x 1080).
const REACH: f32 = 40.0;
const WIDE_REACH: f32 = 120.0;
fn shadows_to(metres: f32) -> CascadeShadowConfig {
    let metres = std::env::var("SHADOWS").ok().and_then(|m| m.parse().ok()).unwrap_or(metres);
    CascadeShadowConfigBuilder { num_cascades: 4, minimum_distance: 0.05, maximum_distance: metres, first_cascade_far_bound: 2.5, overlap_proportion: 0.2 }.build()
}
/// Goes by the ground on screen, as `without` does.
fn reach(turf: Query<(), With<MeshMaterial3d<TurfMaterial>>>, mut sun: Single<&mut CascadeShadowConfig, With<Sun>>, mut last: Local<bool>) {
    let wide = !turf.is_empty();
    if wide == *last { return }
    *last = wide;
    **sun = shadows_to(if wide { WIDE_REACH } else { REACH });
}

/// So long may the path tracer take to get ready for a picture. Then the run ends with an error. In our runs a scene was ready within seconds.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(60);
fn drive_shots(mut cmd: Commands, shots: Option<ResMut<Shots>>, forge: Res<Forge>, mut cur: Option<ResMut<Current>>, mut exit: MessageWriter<AppExit>, info: Res<Info>, busy: Query<(), With<bevy::render::view::screenshot::Capturing>>, renewing: Res<Renewing>) {
    let Some(mut s) = shots else { return };
    if s.at >= s.list.len() {
        if busy.is_empty() {
            s.frame += 1;
            if s.frame > 30 {
                exit.write(AppExit::Success);
            }
        }
        return;
    }
    let mut spec = s.list[s.at].1.clone();
    if s.quick {
        spec.rock.texture_size = spec.rock.texture_size.min(if spec.rock.texture_size > 2048 { 4096 } else { 1024 });
        spec.rock.lods = 1;
        spec.ground.texture_size = spec.ground.texture_size.min(2048);
    }
    if s.frame == 0 {
        match &mut cur {
            Some(c) => c.0 = spec.clone(),
            None => cmd.insert_resource(Current(spec.clone())),
        }
        s.frame = 1;
        s.held = None;
        return;
    }
    if forge.busy || forge.built.as_deref() != Some(&key(&spec)) {
        return;
    }
    if let Some(e) = &forge.last.fault {
        error!("{}: NO ROCK: {e}", s.list[s.at].0);
        exit.write(AppExit::error());
        return;
    }
    // Samples count from here on.
    if renewing.0 {
        if s.held.get_or_insert_with(bevy::platform::time::Instant::now).elapsed() > PATIENCE {
            error!("{}: the path tracer did not get ready in {} s, so there is no picture", s.list[s.at].0, PATIENCE.as_secs());
            exit.write(AppExit::error());
        }
        return;
    }
    s.frame += 1;
    if s.time {
        // A covered window is not drawn at all, which makes its times worthless. So this runs without one.
        let now = bevy::platform::time::Instant::now();
        let ms = (now - s.from).as_secs_f32() * 1e3;
        s.from = now;
        if s.frame > 30 { s.took.push((ms, GPU.load(Ordering::Relaxed) as f32 / 1e3)) }
        if s.frame == 90 {
            let (mut a, mut b): (Vec<f32>, Vec<f32>) = s.took.drain(..).unzip();
            println!("{}: {:.1} ms a frame, the processor waited {:.1} of it for the graphics card; {}", s.list[s.at].0, median(&mut a), median(&mut b), info.0);
            s.at += 1;
            s.frame = 0;
        }
        return;
    }
    // Temporal filters need time to settle. The path tracer needs samples.
    let wait = match spec.light.renderer { Renderer::Raster => 90, Renderer::RayTraced => 200, Renderer::PathTraced => 500 };
    let wait = if s.quick { wait / 3 } else { wait };
    if s.film > 0 {
        if s.frame >= wait && s.frame < wait + s.film {
            let path = format!("{}/{}_{:04}.png", s.out, s.list[s.at].0, s.frame - wait);
            cmd.spawn(Screenshot::image(s.target.clone())).observe(save_to_disk(path));
            if let (Some(to), Some(c)) = (&spec.to, &mut cur) { c.0.cam = spec.cam.towards(to, (s.frame - wait + 1) as f32 / (s.film - 1) as f32) }
        } else if s.frame >= wait + s.film + 4 {
            s.at += 1;
            s.frame = 0;
        }
        return;
    }
    if s.frame == wait {
        let path = if s.list.len() == 1 { s.out.clone() } else { format!("{}/{}.png", s.out, s.list[s.at].0) };
        println!("{path}: {} {}", info.0, info.1);
        cmd.spawn(Screenshot::image(s.target.clone())).observe(save_to_disk(path));
    }
    if s.frame == wait + 4 {
        s.at += 1;
        s.frame = 0;
    }
}

fn key(s: &Spec) -> String {
    let mut s = s.clone();
    s.light = Light { renderer: s.light.renderer, ..Light::default() };
    s.cam = Cam::default();
    // Opening the same scene again bakes nothing new.
    s.load = 0;
    format!("{s:?}")
}
fn build(cur: Option<Res<Current>>, mut forge: ResMut<Forge>, mut falling: ResMut<Falling>, shots: Option<Res<Shots>>) {
    let Some(cur) = cur else { return };
    let k = key(&cur.0);
    if forge.built.as_ref() == Some(&k) {
        falling.open(&cur.0);
        forge.seen = k;
        if (forge.rough || forge.lost.is_some()) && !forge.busy {
            // Back to settings that are already baked, while a draft of others is on screen, or word of others that did not work.
            forge.lost = None;
            forge.busy = true;
            let _ = forge.tx.send(forge.last.clone());
        }
        return;
    }
    if !forge.tries(&k) { return }
    let s = &wanted(&cur.0);
    let has = |a: &Made| !s.show_rock || if s.hits.is_empty() { a.rock.as_ref().is_some_and(|r| r.0 == s.rock) } else { a.broken.as_ref().is_some_and(|b| b.hits == s.hits && b.rock == s.rock) };
    let (rock, ground) = (has(&forge.last), forge.last.ground.as_ref().is_some_and(|g| g.0 == s.ground));
    if shots.is_none() && !(rock && ground) {
        // Rock and soil take seconds. Show a rough one now, and the real one when the sliders rest.
        if forge.drafted.as_ref() != Some(&k) && !forge.drafting {
            let mut d = s.clone();
            if !rock {
                d.rock = RockParams { mesh_resolution: s.rock.mesh_resolution.min(if s.hits.is_empty() { 110 } else { 130 }), texture_size: 1024, lods: 1, ..d.rock };
                d.debris = 0;
                // One thread bakes the whole rock there, so the first look is rougher.
                #[cfg(target_arch = "wasm32")]
                { (d.rock.sim_resolution, d.rock.mesh_resolution, d.rock.texture_size) = (d.rock.sim_resolution.min(64), 64, 512); }
            }
            if !ground {
                d.ground.texture_size = 1024;
            }
            forge.drafting = true;
            forge.drafted = Some(k);
            start(&forge, d, cur.0.clone(), true);
            return;
        }
        if forge.drafting || forge.since.elapsed().as_secs_f32() < if s.hits.is_empty() { 0.9 } else { 4.0 } {
            return;
        }
    }
    if !forge.busy {
        forge.busy = true;
        start(&forge, s.clone(), cur.0.clone(), false);
    }
}
/// What this machine can carry of a scene.
fn wanted(s: &Spec) -> Spec {
    #[cfg(target_arch = "wasm32")]
    return crate::web::lighten(s);
    #[cfg(not(target_arch = "wasm32"))]
    s.clone()
}
fn moss_tufts() -> CoverParams {
    CoverParams { species: Species::FeatherMoss, seed: 5, variants: 4, density: 0.8, ..default() }
}
#[cfg(target_arch = "wasm32")]
#[derive(Default)]
struct Orders(Vec<(crate::web::Waiting, Arc<AtomicBool>)>);
#[cfg(target_arch = "wasm32")]
static NEW: Mutex<Vec<(crate::web::Waiting, Arc<AtomicBool>)>> = Mutex::new(vec![]);
/// Hands every part that is not baked yet to a worker.
#[cfg(target_arch = "wasm32")]
fn start(f: &Forge, make_this: Spec, wanted: Spec, draft: bool) {
    use artifactgen::job::Job;
    let old = [&f.last, &f.last_draft, &f.spare];
    let s = &make_this;
    let mut jobs = vec![Job::Ground(s.ground.clone())];
    if s.show_rock {
        jobs.push(Job::Rock(s.rock.clone()));
        if s.settle && s.grain { jobs.push(Job::Grain(s.rock.kind)); }
        if s.rock.moss > 0.0 && s.tufts { jobs.push(Job::Cover(moss_tufts())); }
    }
    // Its plants come with it.
    if let Some((p, layers, soil)) = sown(s).filter(|_| !draft) { jobs.push(Job::Meadow(p, layers, soil)); }
    for l in s.cover.iter().filter(|_| s.field == Field::None) {
        let j = Job::Cover(l.plant.clone());
        if !jobs.contains(&j) { jobs.push(j); }
    }
    for t in s.thing.iter().chain(&s.among) { jobs.push(Job::Thing(t.clone())); }
    jobs.retain(|j| !old.iter().any(|m| m.has(j)));
    let stop = if draft { Arc::default() } else { f.stop.clone() };
    NEW.lock().unwrap().push((crate::web::Waiting::new(make_this, wanted, draft, jobs), stop));
}
#[cfg(target_arch = "wasm32")]
fn gather(mut o: NonSendMut<Orders>, f: Res<Forge>) {
    o.0.append(&mut NEW.lock().unwrap());
    o.0.retain_mut(|(w, stop)| {
        if stop.load(Ordering::Relaxed) {
            w.stop();
            let _ = f.tx.send(Made { spec: w.wanted.clone(), stopped: true, ..default() });
            return false;
        }
        if !w.collect() {
            return true;
        }
        if let Some(why) = w.lost.take() {
            // Not baked here instead: that would freeze the page.
            let _ = f.tx.send(Made { spec: w.wanted.clone(), draft: w.draft, lost: Some(why), ..default() });
            return false;
        }
        // Everything heavy is here now, so the rest takes a moment.
        let made = make(&w.make_this, &[std::mem::take(&mut w.got), f.last.clone(), f.last_draft.clone(), f.spare.clone()], w.draft, stop);
        let _ = f.tx.send(Made { spec: w.wanted.clone(), draft: w.draft, ..made });
        false
    });
}
#[cfg(target_arch = "wasm32")]
impl Made {
    fn has(&self, j: &artifactgen::job::Job) -> bool {
        use artifactgen::job::Job;
        match j {
            Job::Rock(p) => self.rock.as_ref().is_some_and(|r| r.0 == *p),
            Job::Ground(p) => self.ground.as_ref().is_some_and(|r| r.0 == *p),
            Job::Grain(k) => self.grain.as_ref().is_some_and(|r| r.0 == *k),
            Job::Cover(p) => self.cover.iter().chain(&self.moss).any(|c| c.0 == *p),
            Job::Thing(t) => self.thing.iter().chain(&self.among).any(|x| x.0 == *t),
            Job::Meadow(p, l, g) => self.field.as_ref().is_some_and(|f| f.0 == (p.clone(), l.clone(), g.clone())),
        }
    }
    /// False if this is not what the job asked for.
    pub fn keep(&mut self, j: &artifactgen::job::Job, d: artifactgen::job::Done) -> bool {
        use artifactgen::job::{Done, Job};
        match (j, d) {
            (Job::Rock(p), Done::Rock(Ok(r))) => self.rock = Some((p.clone(), Arc::new(r))),
            (Job::Ground(p), Done::Ground(g)) => self.ground = Some((p.clone(), Arc::new(g))),
            (Job::Grain(k), Done::Grain(g)) => self.grain = Some((*k, Arc::new(g))),
            (Job::Cover(p), Done::Cover(c)) => {
                let c = Arc::new(c);
                self.moss = Some((p.clone(), c.clone()));
                self.cover.push((p.clone(), c));
            }
            (Job::Thing(t), Done::Thing(b)) => self.among.push((t.clone(), Arc::new(b))),
            (Job::Meadow(p, l, g), Done::Meadow(m, covers)) => {
                self.cover.extend(l.iter().map(|l| l.plant.clone()).zip(covers));
                self.field = Some(((p.clone(), l.clone(), g.clone()), Arc::new(m)));
            }
            (_, Done::Rock(Err(e))) => error!("{e}"),
            _ => return false,
        }
        true
    }
}
/// The same scene, or it with a slider somewhere else.
fn same_scene(a: &Spec, b: &Spec) -> bool {
    a.load == b.load && a.hits == b.hits || key(a) == key(b)
}
#[cfg(not(target_arch = "wasm32"))]
fn start(f: &Forge, make_this: Spec, wanted: Spec, draft: bool) {
    let (tx, old) = (f.tx.clone(), [f.last.clone(), f.last_draft.clone(), f.spare.clone()]);
    let stop = if draft { Arc::default() } else { f.stop.clone() };
    std::thread::spawn(move || {
        // A failed bake must still answer, or the window waits for ever.
        let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| make(&make_this, &old, draft, &stop))).unwrap_or_else(|_| {
            error!("this bake failed; change a setting to try again");
            Made::default()
        });
        let _ = tx.send(Made { spec: wanted, draft, stopped: stop.load(Ordering::Relaxed), ..made });
    });
}
fn debris_of(r: &RockParams) -> RockParams {
    RockParams { upright: false, flat_back: false, stacking: 0.0, size: (r.size * 0.12).clamp(0.04, 0.25), sim_resolution: 64, mesh_resolution: 72, texture_size: 512, lods: 1, flaws: 0, chips: 5, lichen: r.lichen * 0.3, moss: 0.0, joint_cuts: 5, runoff: 0.0, rounding: r.rounding * 0.7, shape: Vec3::new(1.0, 0.6, 0.8), ..r.clone() }
}
fn make(s: &Spec, old: &[Made], draft: bool, stop: &AtomicBool) -> Made {
    let mut m = Made::default();
    let g = old.iter().filter_map(|o| o.ground.clone()).find(|g| g.0 == s.ground).unwrap_or_else(|| (s.ground.clone(), Arc::new(generate_ground(&s.ground))));
    let low = (0..16).map(|i| { let a = i as f32 * 0.3927; g.1.height(a.cos() * s.rock.size * 0.35, a.sin() * s.rock.size * 0.35) }).sum::<f32>() / 16.0;
    m.base = Vec3::new(0.0, low - s.sink * s.rock.size, 0.0);
    if s.show_rock && !s.hits.is_empty() {
        let before: Vec<&Broken> = old.iter().filter_map(|o| o.broken.as_ref()).collect();
        let mut b = replay(&s.rock, m.base, &s.hits, &before, &g.1);
        // A draft and the real thing break alike; only the sharpness differs.
        b.rock = s.rock.clone();
        for p in &mut b.parts {
            // Splinters bring their own small sizes, and many share one bake.
            if !p.is_splinter() {
                p.params = RockParams { mesh_resolution: s.rock.mesh_resolution, texture_size: s.rock.texture_size, lods: s.rock.lods, ..p.params.clone() };
            }
            let kept = old.iter().flat_map(|o| &o.bits).chain(&m.bits).filter_map(|r| Some((&r.0, r.1.as_ref()?))).find(|r| *r.0 == p.params || draft && plain(r.0) == plain(&p.params) && r.0.mesh_resolution >= p.params.mesh_resolution).map(|r| (r.0.clone(), r.1.clone()));
            if let Some(k) = &kept {
                p.params = k.0.clone();
            }
            // Small pieces need no far levels.
            match kept.map(Ok).unwrap_or_else(|| generate_unless(&p.params, stop).map(|r| (p.params.clone(), Arc::new(r)))) {
                Ok((p, r)) => m.bits.push((p, Some(r))),
                Err(e) => {
                    m.fault = Some(e);
                    m.bits.push((p.params.clone(), None));
                }
            }
        }
        m.broken = Some(b);
    }
    if s.show_rock {
        m.rock = old.iter().filter_map(|o| o.rock.clone()).find(|r| r.0 == s.rock);
        if m.rock.is_none() {
            // Behind its broken parts the whole rock only tells the plants where not to grow.
            let p = if s.hits.is_empty() { s.rock.clone() } else { RockParams { mesh_resolution: 60, texture_size: 256, lods: 2, ..s.rock.clone() } };
            m.rock = old.iter().filter_map(|o| o.rock.clone()).find(|r| plain(&r.0) == plain(&p) && !s.hits.is_empty());
            if m.rock.is_none() { match generate_unless(&p, stop) {
                Ok(r) => m.rock = Some((p, Arc::new(r))),
                Err(e) => m.fault = Some(e),
            } }
        }
        if s.rubble > 0 && m.fault.is_none() {
            let f = FamilyParams { seed: s.rock.seed, style: RockParams { stacking: 0.0, flat_back: false, ..s.rock.clone() }, count: 10, sizes: ((s.rock.size * 0.02).max(0.03), s.rock.size * 0.30), ..FamilyParams::new(s.rock.kind, s.rock.seed) };
            m.family = old.iter().filter_map(|o| o.family.clone()).find(|r| r.0 == f).or_else(|| generate_family(&f).ok().map(|r| (f, Arc::new(r))));
        }
        if s.settle && s.grain {
            m.grain = old.iter().filter_map(|o| o.grain.clone()).find(|g| g.0 == s.rock.kind).or_else(|| Some((s.rock.kind, Arc::new(generate_detail(s.rock.kind, 1, 1024)))));
        }
        if s.debris > 0 {
            let d = debris_of(&s.rock);
            m.debris = old.iter().filter_map(|o| o.debris.clone()).find(|r| r.0 == d).or_else(|| Some((d.clone(), (0..5).filter_map(|i| generate(&RockParams { seed: d.seed.wrapping_mul(31).wrapping_add(i), ..d.clone() }).ok().map(Arc::new)).collect())));
        }
        if s.rock.moss > 0.0 && s.tufts {
            let p = moss_tufts();
            m.moss = old.iter().flat_map(|o| o.moss.iter().chain(&o.cover)).find(|r| r.0 == p).cloned().or_else(|| Some((p.clone(), Arc::new(generate_cover(&p)))));
        }
    }
    let bake = |t: &Thing| old.iter().flat_map(|o| o.thing.iter().chain(&o.among)).find(|x| x.0 == *t).cloned().unwrap_or_else(|| (t.clone(), Arc::new(t.bake())));
    m.thing = s.thing.as_ref().map(bake);
    m.among = s.among.iter().map(bake).collect();
    // A meadow takes its time. The first look is bare soil.
    let bare = draft && s.field != Field::None;
    for l in s.cover.iter().filter(|_| !bare) {
        let kept = old.iter().flat_map(|o| &o.cover).find(|c| c.0 == l.plant).cloned();
        m.cover.push(kept.unwrap_or_else(|| (l.plant.clone(), Arc::new(generate_cover(&l.plant)))));
    }
    let blocks: Vec<Obstacle> = m
        .rock
        .iter()
        .map(|r| {
            let lift = s.sink * s.rock.size;
            Obstacle::trace(Vec2::ZERO, r.1.lods[r.1.lods.len().min(2) - 1].mesh.pos.iter().copied(), lift + 0.05)
        })
        .collect();
    if s.dress && s.show_rock && !bare {
        let grow = |r: &RockAsset| dress(&s.site, &s.cover, &r.spots(spot_area(&s.cover), s.site.seed));
        m.coat = if m.bits.is_empty() { m.rock.iter().map(|r| grow(&r.1)).collect() } else { m.bits.iter().filter_map(|r| r.1.as_ref()).map(|r| grow(r)).collect() };
    }
    let covers: Vec<_> = m.cover.iter().map(|c| c.1.clone()).collect();
    m.field = sown(s).filter(|_| !draft).map(|w| old.iter().filter_map(|o| o.field.clone()).find(|f| f.0 == w).unwrap_or_else(|| { let f = meadow(&w.0, &w.1, &covers, &g.1); (w, Arc::new(f)) }));
    // The meadow brings its own plants.
    let alone = s.dress || s.field != Field::None;
    m.plants = Arc::new(if alone { vec![] } else { plant(&s.site, &s.cover, &g.1, &blocks) });
    m.carpet = Arc::new(if alone { vec![Default::default(); s.cover.len()] } else { carpet(&s.site, &s.cover, &covers, &g.1) });
    m.rings = vec![];
    if s.light.renderer != Renderer::Raster {
        let mut places = [0; 3];
        for c in (-20i32..=20).flat_map(|i| (-20i32..=20).map(move |j| Vec2::new(i as f32, j as f32) * s.ground.size)).filter(|c| tile_at(s, *c)) { places[ring(c)] += 1 }
        let tris: Vec<_> = m.carpet.iter().map(|c| c.each_ref().map(|m| m.tris())).collect();
        let solid: Vec<_> = s.cover.iter().map(|l| keeps_shape(l.plant.species)).collect();
        let (rings, most): (Vec<_>, Vec<_>) = ray_lawn(&tris, &solid, places).into_iter().unzip();
        if most != tris { m.carpet = Arc::new(carpet_within(&s.site, &s.cover, &covers, &g.1, &most)); }
        m.rings = rings;
    }
    m.ground = Some(g);
    m
}

#[allow(clippy::too_many_arguments)]
fn receive(mut cmd: Commands, mut forge: ResMut<Forge>, old: Query<Entity, With<Content>>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut stones: ResMut<Assets<StoneMaterial>>, mut images: ResMut<Assets<Image>>, mut info: ResMut<Info>, cur: Option<Res<Current>>, (mut falling, time, mut far, mut blades, mut turfs): (ResMut<Falling>, Res<Time>, ResMut<Assets<FarMaterial>>, ResMut<Assets<BladeMaterial>>, ResMut<Assets<TurfMaterial>>)) {
    let got = forge.rx.lock().unwrap().try_recv();
    let (Ok(made), Some(cur)) = (got, cur) else { return };
    let k = key(&made.spec);
    if made.stopped {
        forge.busy = false;
        return;
    }
    if let Some(why) = &made.lost {
        if made.draft { forge.drafting = false } else { forge.busy = false }
        // A draft that fails is no loss yet: the real one comes next.
        if made.draft { return }
        if k == key(&cur.0) {
            forge.lost = Some(k);
            info.0 = format!("This scene did not work: {why}. {}", if forge.rough { "You see a rough preview" } else { "The one before it stays" });
            #[cfg(target_arch = "wasm32")]
            crate::web::lost(why, forge.rough);
        }
        return;
    }
    if !forge.takes(&made, &cur.0) { return }
    #[cfg(target_arch = "wasm32")]
    crate::web::shown(if made.draft { "draft" } else { "full" });
    for e in &old {
        cmd.entity(e).despawn();
    }
    let s = &wanted(&made.spec);
    let rt = s.light.renderer != Renderer::Raster;
    let mut text = String::new();
    let mut tris = 0usize;
    let mut cost = RayCost::default();
    let Some((_, ground)) = &made.ground else { return };
    if let Some(e) = &made.fault {
        text += &format!("NO ROCK: {e}. ");
    }
    let soil = images.add(to_image(&ground.tex.albedo, true));
    let place = if s.settle { Place { ground: Color::WHITE, texture: Some((soil, s.ground.size)), foot: s.foot, top: s.top, ..default() } } else { Place { foot: 0.0, top: 0.0, ..default() } };
    let grain = made.grain.as_ref().map(|g| upload_detail(&g.1, &mut images));
    let mut hosts: Vec<(Entity, Transform)> = vec![];
    if let Some(b) = &made.broken {
        let mut bake_ms = 0.0;
        let n = b.hits.len();
        // A bake of before may serve a scene that was opened again, so its own number may be an old one.
        falling.now(cur.0.load, &b.hits, time.elapsed_secs());
        // Many splinters share one bake, so they share its meshes and pictures too.
        let mut sent: std::collections::HashMap<*const RockAsset, RockHandles> = Default::default();
        for (p, (_, r)) in b.parts.iter().zip(&made.bits) {
            let Some(r) = r else { continue };
            let h = sent.entry(Arc::as_ptr(r)).or_insert_with(|| {
                bake_ms += r.bake_ms;
                let h = upload_rock(r, &mut meshes, &mut mats, &mut images);
                clay(s, &h, &mut mats);
                h
            });
            let t = p.pose(if s.moment >= 0.0 && p.born == n { s.moment } else { 1e3 });
            tris += r.lods[0].mesh.tris();
            let e = if rt { cmd.spawn((Mesh3d(h.lods[0].0.clone()), MeshMaterial3d(h.lods[0].1.clone()), t, RaytracingMesh3d(h.lods[0].0.clone()))).id() } else { spawn_rock(&mut cmd, h, t, 1.0) };
            cmd.entity(e).insert(Content);
            if s.moment < 0.0 && p.born == n {
                cmd.entity(e).insert(Loose(p.clone()));
            }
            hosts.push((e, t));
        }
        text += &format!("{} parts, {:.0} ms to bake; ", b.parts.len(), bake_ms);
    } else {
        *falling = Falling { load: cur.0.load, ..default() };
    }
    let shown = made.rock.as_ref().filter(|_| made.broken.is_none()).map(|(p, r)| {
        if !s.packed && s.lod < 0 {
            return (p.clone(), r.clone());
        }
        let mut r = RockAsset::clone(r);
        if s.packed && !rt {
            r.compress();
        }
        if s.lod >= 0 {
            r.lods = vec![r.lods.swap_remove((s.lod as usize).min(r.lods.len() - 1))];
        }
        (p.clone(), Arc::new(r))
    });
    if let Some((_, r)) = &shown {
        text += &format!("rock {} tris, {} cracks, {:.1} mm/texel, sim {:.0} ms, bake {:.0} ms; ", r.lods[0].mesh.tris(), r.cracks, r.lods[0].texel_mm, r.sim_ms, r.bake_ms);
        let h = upload_rock(r, &mut meshes, &mut mats, &mut images);
        clay(s, &h, &mut mats);
        let at = made.base + r.at;
        if rt {
            let e = cmd.spawn((Content, Mesh3d(h.lods[0].0.clone()), MeshMaterial3d(h.lods[0].1.clone()), Transform::from_translation(at), RaytracingMesh3d(h.lods[0].0.clone()))).id();
            hosts.push((e, Transform::from_translation(at)));
        } else {
            let e = if s.settle && !s.clay {
                let h = upload_stone(r, &place, grain.as_ref(), &mut meshes, &mut stones, &mut images);
                spawn_rock(&mut cmd, &h, Transform::from_translation(at), 1.0)
            } else {
                spawn_rock(&mut cmd, &h, Transform::from_translation(at), 1.0)
            };
            cmd.entity(e).insert(Content);
            hosts.push((e, Transform::from_translation(at)));
        }
        tris += r.lods[0].mesh.tris();
        if let Some((_, moss)) = &made.moss {
            let mh = upload_cover(moss, &mut meshes, &mut leaf, &mut images);
            let mr = rt.then(|| {
                let m = upload_cover_rt(moss, &mut meshes, &mut mats, &mut images);
                let both = seen_from_both(mats.get(&m.material).unwrap());
                (moss.variants.iter().map(|v| meshes.add(to_drawn_mesh(&v[1]))).collect::<Vec<_>>(), mats.add(both), m)
            });
            let mut rng = artifactgen::util::Rng::new(77);
            let want = (r.moss_spots.len()).min(4000);
            for _ in 0..want {
                let (p, n, t) = r.moss_spots[rng.int(r.moss_spots.len())];
                let v = rng.int(mh.variants.len());
                let rot = Quat::from_rotation_arc(Vec3::Y, n) * Quat::from_rotation_y(rng.range(0.0, 6.28));
                let tf = Transform { translation: p + at - n * 0.004, rotation: rot, scale: Vec3::new(1.0, 0.7 + 1.6 * artifactgen::util::noise(p * 13.0, 9).max(-0.3), 1.0) * (0.45 + t * 25.0).min(0.95) * rng.range(0.7, 1.15) };
                if let Some((eye, both, m)) = &mr {
                    cmd.spawn((Content, Mesh3d(eye[v].clone()), MeshMaterial3d(both.clone()), tf, RaytracingMesh3d(m.variants[v][1].clone())));
                } else {
                    cover_parts(&mh, v, 1.0, |part, casts| {
                        let mut e = cmd.spawn((Content, part, tf));
                        if !casts {
                            e.insert(bevy::light::NotShadowCaster);
                        }
                    });
                }
            }
        }
    }
    if let (Some((_, f)), Some((_, r))) = (&made.family, &made.rock) {
        let hs = if rt { vec![] } else { upload_family(f, &place, grain.as_ref(), &mut meshes, &mut stones, &mut images) };
        let hr = if rt { upload_family_rt(f, &mut meshes, &mut mats, &mut images) } else { vec![] };
        if rt { f.stones.iter().for_each(|s| cost.shape(&s.lods[0])) }
        for p in f.scatter(Some(&r.lods[r.lods.len() - 1].mesh), s.rock.size * 1.1 + 0.3, s.rubble, s.rock.seed) {
            let at = p.pos + Vec3::Y * ground.height(p.pos.x, p.pos.z);
            let t = Transform { translation: at, rotation: p.rot, scale: Vec3::splat(p.scale) };
            if rt {
                let (m, mat) = hr[p.stone].lods[0].clone();
                cmd.spawn((Content, Mesh3d(m.clone()), MeshMaterial3d(mat), t, RaytracingMesh3d(m)));
                cost.copies += 1;
                cost.placed += f.stones[p.stone].lods[0].tris();
                continue;
            }
            let e = spawn_rock(&mut cmd, &hs[p.stone], t, 1.0);
            cmd.entity(e).insert(Content);
        }
    }
    if let Some((_, ds)) = &made.debris {
        let hs: Vec<_> = ds.iter().map(|d| upload_rock(d, &mut meshes, &mut mats, &mut images)).collect();
        let mut rng = artifactgen::util::Rng::new(s.rock.seed as u64 + 5);
        for _ in 0..s.debris {
            let a = rng.range(0.0, 6.283);
            let d = s.rock.size * (0.42 + 0.35 * rng.f().powf(0.5) + 0.9 * rng.f().powi(4));
            let (x, z) = (a.cos() * d, a.sin() * d);
            let k = rng.int(hs.len());
            let sc = 0.25 + 0.9 * rng.f().powi(3);
            let t = Transform { translation: Vec3::new(x, ground.height(x, z) - 0.25 * sc * hs[k].size, z), rotation: Quat::from_rotation_y(rng.range(0.0, 6.28)) * Quat::from_rotation_x(rng.normal() * 0.35), scale: Vec3::splat(sc) };
            let mut e = cmd.spawn((Content, Mesh3d(hs[k].lods[0].0.clone()), MeshMaterial3d(hs[k].lods[0].1.clone()), t));
            if rt {
                e.insert(RaytracingMesh3d(hs[k].lods[0].0.clone()));
            }
        }
    }
    if let Some((_, b)) = &made.thing {
        let has = |n: &str| s.off.iter().any(|o| o == n);
        let mut b = std::borrow::Cow::Borrowed(&**b);
        if !s.off.is_empty() {
            for p in &mut b.to_mut().parts {
                for (_, l) in p.levels.iter_mut().enumerate().filter(|(i, _)| has(&p.name) || has(&format!("{}:{i}", p.name))) { l.mesh = Default::default() }
            }
        }
        if has("far") || has("turning") { b.to_mut().turning = None }
        let b = &*b;
        let all: Vec<&Baked> = std::iter::once(b).chain(made.among.iter().map(|m| &*m.1)).collect();
        // Rays get what is solid. Leaves stay with the usual way of drawing.
        let solid: Vec<_> = all.iter().filter(|_| rt).map(|b| {
            b.parts.iter().filter(|p| !p.leafy).filter_map(|p| p.levels.first()).filter(|l| !l.mesh.idx.is_empty()).for_each(|l| cost.shape(&l.mesh));
            upload_solids_rt(b, &mut meshes, &mut mats, &mut images)
        }).collect();
        // The path tracer draws over everything that is not a ray's, so leaves would only cost time there and blur what stands behind them.
        let hs: Vec<_> = all.iter().filter(|_| s.light.renderer != Renderer::PathTraced).map(|b| {
            if !rt { return upload_thing(b, &mut meshes, &mut leaf, &mut far, &mut images) }
            upload_leaves(b, &mut meshes, &mut leaf, &mut far, &mut images)
        }).collect();
        if has("cut_twice") { hs.iter().for_each(|h| h.cut_once(&mut leaf, &mut far)) }
        for (_, m) in leaf.iter_mut().filter(|_| has("through") || has("cut")) {
            if has("through") { m.base.diffuse_transmission = 0.0 }
            if has("cut") { m.base.alpha_mode = AlphaMode::Opaque }
        }
        // The rows keep their places whatever is left out.
        let wide = made.thing.iter().flat_map(|t| t.1.parts.iter()).filter_map(|p| p.levels.iter().find(|l| !l.mesh.idx.is_empty())).map(|l| { let (a, b) = l.mesh.bounds(); (b - a).xz().max_element() }).fold(0.3, f32::max) * 1.15;
        let row = (s.copies as f32 + 1.0).sqrt().ceil() as u32;
        for i in 0..=s.copies {
            // Rows go away from the camera's first place, middle first.
            let (x, z) = if i == 0 { (0.0, 0.0) } else { let c = (i % row) as f32; ((if i % 2 == 0 { c } else { -c }) * 0.5 * wide, -((i / row) as f32 + 0.5) * wide) };
            let r = |k: u32| artifactgen::util::unit(artifactgen::util::hash3(i as i32, k as i32, 0, 7));
            let t = if i == 0 { Transform::default() } else { Transform::from_xyz(x + (r(1) - 0.5) * wide * 0.5, 0.0, z + (r(2) - 0.5) * wide * 0.5).with_rotation(Quat::from_rotation_y(r(3) * 6.28)).with_scale(Vec3::splat(0.8 + 0.4 * r(4))) };
            let which = if i == 0 { 0 } else { (r(5) * all.len() as f32) as usize };
            let e = match hs.get(which) { Some(h) => spawn_thing(&mut cmd, h, t, 1.0), None => cmd.spawn((t, Visibility::default())).id() };
            cmd.entity(e).insert(Content);
            for p in solid.get(which).into_iter().flatten() {
                let mut q = cmd.spawn((ChildOf(e), Mesh3d(p.mesh.clone()), MeshMaterial3d(p.material.clone()), Transform::from_translation(p.at), RaytracingMesh3d(p.mesh.clone())));
                let end = p.until * t.scale.max_element();
                // The far card shows the wood too.
                if end.is_finite() { q.insert(bevy::camera::visibility::VisibilityRange { start_margin: 0.0..0.0, end_margin: end * 0.93..end, use_aabb: false }); }
                cost.copies += 1;
                cost.placed += p.triangles;
            }
            if has("tree_shadow") { cmd.entity(e).insert_recursive::<Children>(bevy::light::NotShadowCaster); }
        }
        tris += b.parts.iter().map(|p| p.levels[0].mesh.tris()).sum::<usize>();
        text += &format!("{} parts in {:.1} s; ", b.parts.len(), b.ms / 1e3);
    }
    let gm = meshes.add(to_mesh(&ground.mesh, false));
    let mat = to_material(&ground.tex, &mut images, true);
    let bare = mat.clone();
    let mat = mats.add(mat);
    let far = meshes.add(to_mesh(&ground.mesh_far, false));
    for i in (-16i32..=16).filter(|_| made.field.is_none()) {
        for j in -16i32..=16 {
            let gm = if i.abs().max(j.abs()) <= 2 { &gm } else { &far };
            let mut e = cmd.spawn((Content, Mesh3d(gm.clone()), MeshMaterial3d(mat.clone()), Transform::from_xyz(i as f32 * s.ground.size, 0.0, j as f32 * s.ground.size)));
            if rt {
                e.insert(RaytracingMesh3d(gm.clone()));
            }
        }
    }
    let hs: Vec<_> = if rt { vec![] } else { made.cover.iter().map(|c| upload_cover(&c.1, &mut meshes, &mut leaf, &mut images)).collect() };
    if let Some((_, m)) = &made.field {
        // The path winds a little. Nothing grows inside the rock.
        let (path, rock) = (s.field == Field::Path, if s.show_rock { s.rock.size * 0.4 } else { 0.0 });
        let density = Density::new(Vec2::splat(-128.0), Vec2::splat(256.0), (512, 512), |p| if p.length() < rock || path && (p.x - 1.6 * (p.y * 0.13).sin()).abs() < 0.8 { 0.0 } else { 1.0 });
        let h = upload_meadow(m, &density, &mut meshes, &mut blades, &mut images);
        const WIDE: f32 = 900.0;
        let soil = StandardMaterial { uv_transform: bevy::math::Affine2::from_scale(Vec2::splat(WIDE / s.ground.size)), ..bare };
        cmd.spawn((Content, Mesh3d(meshes.add(soil_sheet(WIDE))), MeshMaterial3d(turfs.add(h.turf(soil))), bevy::light::TransmittedShadowReceiver));
        cmd.insert_resource(MeadowField { meadow: m.clone(), handles: h, covers: hs.clone(), density, ground: Box::new(|_| 0.0) });
    } else {
        cmd.remove_resource::<MeadowField>();
    }
    let hr: Vec<_> = if rt { made.cover.iter().map(|c| upload_cover_rt(&c.1, &mut meshes, &mut mats, &mut images)).collect() } else { vec![] };
    // What the eye sees of them has one side, and a material that shows it from both.
    let thin: Vec<_> = made.cover.iter().zip(&hr).map(|(c, h)| {
        let both = seen_from_both(mats.get(&h.material).unwrap());
        (c.1.variants.iter().map(|v| meshes.add(to_drawn_mesh(&v[0]))).collect::<Vec<_>>(), mats.add(both))
    }).collect();
    {
        // Beyond the planted circle, light tiles carry the cover to the horizon. Corners inside the circle are skipped.
        let tiles: Vec<_> = made.carpet.iter().filter(|_| !rt).map(|c| c.each_ref().map(|m| meshes.add(to_mesh(m, true)))).collect();
        let ranges = carpet_ranges();
        let sz = s.ground.size;
        // For each kind the thicknesses that some ring uses: one mesh for the eye, and one with both sides for the rays.
        let flat: Vec<[Option<(Handle<Mesh>, Handle<Mesh>, usize)>; 3]> = made.carpet.iter().zip(&made.rings).map(|(own, rings)| std::array::from_fn(|l| {
            if own[l].idx.is_empty() || !rings.contains(&Some(l)) { return None }
            let own = &own[l];
            let m = two_sided(own);
            cost.shape(&m);
            Some((meshes.add(to_drawn_mesh(own)), meshes.add(to_mesh(&m, false)), m.tris()))
        })).collect();
        for i in -20i32..=20 {
            for j in -20i32..=20 {
                let c = Vec2::new(i as f32, j as f32) * sz;
                if !tile_at(s, c) { continue }
                for (k, own) in made.carpet.iter().enumerate().filter(|(_, c)| rt || c[0].tris() > 0) {
                    // Shifted at random and slightly overlapping, so no rows show.
                    let off = |a: u32| (artifactgen::util::unit(artifactgen::util::hash3(i, j, k as i32, a)) - 0.5) * sz * 0.5;
                    let at = Transform::from_xyz(c.x + off(1), 0.0, c.y + off(2)).with_scale(Vec3::new(1.12, 1.0, 1.12)).with_rotation(Quat::from_rotation_y(off(3) * 9.0));
                    if rt {
                        let Some((eye, m, n)) = made.rings[k][ring(c)].and_then(|l| flat[k][l].clone()) else { continue };
                        cost.placed += n;
                        cmd.spawn((Content, Mesh3d(eye), MeshMaterial3d(thin[k].1.clone()), at, RaytracingMesh3d(m)));
                        cost.copies += 1;
                        continue;
                    }
                    for (l, r) in ranges.iter().enumerate().filter(|(l, _)| own[*l].tris() > 0) {
                        cmd.spawn((Content, Mesh3d(tiles[k][l].clone()), MeshMaterial3d(hs[k].material.clone()), at, bevy::light::NotShadowCaster, r.clone()));
                    }
                }
            }
        }
    }
    // What grows on the rock moves with its part.
    for ((e, _), coat) in hosts.iter().zip(&made.coat) {
        for p in coat {
            let v = p.variant % made.cover[p.layer].1.variants.len();
            let t = Transform { translation: p.pos, rotation: p.rot, scale: Vec3::splat(p.scale) };
            tris += made.cover[p.layer].1.variants[v][0].tris();
            if rt {
                let m = hr[p.layer].variants[v][0].clone();
                cmd.spawn((ChildOf(*e), Mesh3d(thin[p.layer].0[v].clone()), MeshMaterial3d(thin[p.layer].1.clone()), t, RaytracingMesh3d(m)));
                continue;
            }
            cover_parts(&hs[p.layer], v, 1.0, |part, casts| {
                let mut q = cmd.spawn((ChildOf(*e), part, t));
                if !casts {
                    q.insert(bevy::light::NotShadowCaster);
                }
            });
        }
    }
    for p in made.plants.iter() {
        let v = p.variant % made.cover[p.layer].1.variants.len();
        let t = Transform { translation: p.pos, rotation: p.rot, scale: Vec3::splat(p.scale) };
        tris += made.cover[p.layer].1.variants[v][0].tris();
        if rt {
            let h = &hr[p.layer];
            let m = h.variants[v][0].clone();
            cmd.spawn((Content, Mesh3d(thin[p.layer].0[v].clone()), MeshMaterial3d(thin[p.layer].1.clone()), t, RaytracingMesh3d(m)));
            continue;
        }
        let h = &hs[p.layer];
        cover_parts(h, v, 1.0, |part, casts| {
            let mut e = cmd.spawn((Content, part, t));
            if !casts {
                e.insert(bevy::light::NotShadowCaster);
            }
        });
    }
    if let Some((_, m)) = &made.field { text += &format!("a meadow to the horizon in {:.1} s; ", m.ms / 1e3); }
    text += &format!("ground {:.0} ms; {} single plants of {} kinds in {:.0} ms; {:.1} M tris before LOD", ground.ms, made.plants.len(), made.cover.len(), made.cover.iter().map(|c| c.1.ms).sum::<f32>(), tris as f32 / 1e6);
    if rt { text += &format!("; lawn, loose stones, walls and wood for rays: {} shapes, {:.2} M tris, {:.0} MB of mesh, {} places with {:.1} M tris", cost.shapes, cost.tris as f32 / 1e6, cost.bytes as f32 / 1e6, cost.copies, cost.placed as f32 / 1e6); }
    info.0 = text;
    let leafy = made.thing.iter().map(|t| &t.1).chain(made.among.iter().map(|t| &t.1)).any(|b| on_cards(b));
    // Outside a wide meadow the ground itself is there for rays.
    let some = s.field == Field::None || !hosts.is_empty() || cost.copies > 0;
    info.1 = rays_lack(s.light.renderer, s.field, leafy, some);
    // The ray tracers read the G-buffer; plain raster shades forward.
    let how = if s.light.renderer == Renderer::RayTraced { OpaqueRendererMethod::Deferred } else { OpaqueRendererMethod::Forward };
    for (_, m) in mats.iter_mut() {
        m.opaque_render_method = how;
    }
}

fn clay(s: &Spec, h: &RockHandles, mats: &mut Assets<StandardMaterial>) {
    if s.clay {
        for (_, m) in &h.lods {
            if let Some(mut m) = mats.get_mut(m) {
                (m.base_color_texture, m.metallic_roughness_texture, m.occlusion_texture) = (None, None, None);
                (m.base_color, m.perceptual_roughness) = (Color::linear_rgb(0.22, 0.22, 0.22), 0.9);
            }
        }
    }
}
fn drop_pieces(mut q: Query<(&Loose, &mut Transform)>, f: Res<Falling>, time: Res<Time>) {
    for (p, mut t) in &mut q {
        let new = p.0.pose(time.elapsed_secs() - f.since);
        if *t != new {
            *t = new;
        }
    }
}

/// Real skies live next to the project. Any .hdr panorama dropped in there shows up in the panel.
#[cfg(not(target_arch = "wasm32"))]
pub fn skies_dir() -> std::path::PathBuf {
    let here = std::path::PathBuf::from("skies");
    // A double click starts the program in the home folder, so look beside the program too.
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("skies"))).filter(|p| p.is_dir());
    if here.is_dir() { here } else if let Some(b) = beside { b } else { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../skies") }
}
pub fn skies() -> Vec<String> {
    #[cfg(target_arch = "wasm32")]
    return ["meadow_2", "alps_field", "autumn_park", "rainforest_trail"].map(String::from).to_vec();
    #[cfg(not(target_arch = "wasm32"))]
    {
    let mut v: Vec<String> = std::fs::read_dir(skies_dir()).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.extension().is_some_and(|e| e == "hdr")).filter_map(|p| Some(p.file_stem()?.to_str()?.to_string())).collect();
    v.sort();
    v
    }
}
fn light(mut cmd: Commands, #[cfg(target_arch = "wasm32")] mut asked: Local<Option<String>>, cur: Option<Res<Current>>, mut last: Local<Option<Light>>, cam: Single<Entity, With<MainCam>>, sun: Single<(&mut DirectionalLight, &mut Transform), With<Sun>>, mut images: ResMut<Assets<Image>>, mut real: Local<Option<(String, Hdri)>>) {
    let Some(cur) = cur else { return };
    let l = &cur.0.light;
    if last.as_ref() == Some(l) {
        return;
    }
    let sky = Sky { sun_height: l.sun_height, sun_turn: l.sun_turn, cloud: l.cloud, haze: l.haze, horizon: l.horizon, seed: 1 };
    let (mut d, mut t) = sun.into_inner();
    if !l.hdri.is_empty() && real.as_ref().is_none_or(|r| r.0 != l.hdri) {
        // The film knobs move often; the picture is read only when it changes.
        #[cfg(target_arch = "wasm32")]
        {
            let Some(b) = crate::web::sky(&l.hdri, &mut asked) else { return };
            *real = Hdri::from_bytes(&b).map_err(|e| error!("{e}")).ok().map(|h| (l.hdri.clone(), h));
        }
        #[cfg(not(target_arch = "wasm32"))]
        { *real = Hdri::load(&skies_dir().join(format!("{}.hdr", l.hdri))).map_err(|e| error!("{e}")).ok().map(|h| (l.hdri.clone(), h)); }
    }
    let photo = real.as_ref().filter(|r| r.0 == l.hdri).map(|r| &r.1);
    let same = last.as_ref().is_some_and(|o| Light { exposure: l.exposure, film: l.film, contrast: l.contrast, saturation: l.saturation, renderer: l.renderer, ..o.clone() } == *l);
    let (mut c, mut lux) = sky.sun();
    let mut to_sun = sky.sun_dir();
    if let Some(h) = photo {
        (c, lux) = h.sun.map_or((Color::WHITE, 0.0), |s| (s.1, s.2));
        to_sun = h.sun_dir(l.hdri_turn).unwrap_or(Vec3::Y);
    }
    d.color = c;
    d.illuminance = lux;
    d.shadow_maps_enabled = l.renderer == Renderer::Raster;
    *t = Transform::default().looking_to(-to_sun, if to_sun.y > 0.99 { Vec3::X } else { Vec3::Y });
    let rim = photo.map_or_else(|| sky.radiance(Vec3::new(0.7, 0.10, 0.7).normalize()), |h| h.rim);
    let mut e = cmd.entity(*cam);
    if !same {
        let map = images.add(photo.map_or_else(|| sky.cubemap(512), |h| h.cubemap(1024, l.hdri_turn)));
        e.remove::<EnvironmentMapLight>().insert((Skybox { image: Some(map.clone()), brightness: 1000.0, ..default() }, GeneratedEnvironmentMapLight { environment_map: map, intensity: 1000.0, ..default() }));
    }
    e.insert((
        Exposure { ev100: l.exposure },
        // Air between the lens and the distance.
        DistanceFog { color: { let c = rim * 1000.0 / (1.2 * 2f32.powf(l.exposure)); Color::linear_rgb(c.x, c.y, c.z) }, falloff: FogFalloff::Exponential { density: if photo.is_some() { 0.0004 } else { 0.0003 + 0.004 * l.haze * l.haze } }, ..default() },
        match l.film { Film::AgX => Tonemapping::AgX, Film::Aces => Tonemapping::AcesFitted, Film::Neutral => Tonemapping::KhronosPbrNeutral, Film::Tony => Tonemapping::TonyMcMapface },
        ColorGrading { global: ColorGradingGlobal { post_saturation: l.saturation, ..default() }, shadows: section(l.contrast), midtones: section(l.contrast), highlights: section(l.contrast) },
    ));
    match l.renderer {
        Renderer::Raster => { e.remove::<(SolariLighting, Pathtracer)>(); }
        Renderer::RayTraced => { e.remove::<Pathtracer>().insert(SolariLighting::default()); }
        Renderer::PathTraced => { e.remove::<SolariLighting>().insert(Pathtracer::default()); }
    }
    *last = Some(l.clone());
}

fn camera(cur: Option<Res<Current>>, cam: Single<(Entity, &mut Transform, &mut Projection), With<MainCam>>, mut cmd: Commands, forge: Res<Forge>, mut last: Local<Option<(Cam, Vec3)>>) {
    let Some(cur) = cur else { return };
    let c = &cur.0.cam;
    let from = c.on.and_then(|l| forge.last.plants.iter().filter(|p| p.layer == l).map(|p| p.pos).min_by(|a, b| a.xz().length().total_cmp(&b.xz().length()))).unwrap_or_default();
    if last.as_ref().is_some_and(|l| l.0 == *c && l.1 == from) {
        return;
    }
    let (e, mut t, mut p) = cam.into_inner();
    let target = from + Vec3::from(c.target);
    let (y, q) = (c.yaw.to_radians(), c.pitch.to_radians());
    let dir = Vec3::new(q.cos() * y.sin(), q.sin(), q.cos() * y.cos());
    let mut pos = target + dir * c.dist;
    pos.y = pos.y.max(0.02);
    *t = Transform::from_translation(pos).looking_at(target, Vec3::Y);
    let fov = 2.0 * (12.0 / c.lens).atan();
    *p = Projection::Perspective(PerspectiveProjection { fov, near: 0.01, ..default() });
    cmd.entity(e).insert(DepthOfField { mode: DepthOfFieldMode::Bokeh, focal_distance: c.dist, sensor_height: 0.024, aperture_f_stops: c.fstop, max_circle_of_confusion_diameter: 48.0, max_depth: 60.0 });
    *last = Some((c.clone(), from));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_wide_meadow_has_far_shadows() {
        let mut app = App::new();
        app.add_systems(Update, reach);
        let sun = app.world_mut().spawn((Sun, shadows_to(REACH))).id();
        let far = |app: &mut App| { app.update(); *app.world().get::<CascadeShadowConfig>(sun).unwrap().bounds.last().unwrap() };
        assert_eq!(far(&mut app).round(), REACH);
        let ground = app.world_mut().spawn(MeshMaterial3d::<TurfMaterial>(Handle::default())).id();
        assert_eq!(far(&mut app).round(), WIDE_REACH);
        app.world_mut().despawn(ground);
        assert_eq!(far(&mut app).round(), REACH);
    }
    #[test]
    fn the_panel_says_what_rays_leave_out() {
        use Renderer::*;
        for (leafy, field) in [(false, Field::None), (true, Field::None), (false, Field::Path), (true, Field::Path)] { for some in [false, true] {
            assert_eq!(rays_lack(Raster, field, leafy, some), "");
            for r in [RayTraced, PathTraced] {
                let says = rays_lack(r, field, leafy, some);
                assert_eq!((says.contains("Leaves"), says.contains("wide meadow")), (leafy, field != Field::None), "{r:?}: {says}");
                // Alone in the scene the meadow is drawn the usual way, whatever one asks for.
                assert_eq!(says.contains("not shown"), r == PathTraced && some && !says.is_empty(), "{r:?}, rays {some}: {says}");
            }
        } }
    }
    #[test]
    fn a_lawn_for_rays_stays_within_its_budget() {
        let one = |t, places| ray_lawn(&[t], &[false], places).remove(0);
        assert_eq!(one([100_000, 24_000, 6_000], [9, 40, 900]), ([Some(0), Some(1), Some(2)], [100_000, 24_000, 6_000]));
        assert_eq!(one([1_400_000, 290_000, 80_000], [9, 0, 0]).0[0], Some(1), "the thick one is too large");
        assert_eq!(one([50, 9, 0], [1, 1, 1]).0, [Some(0), Some(1), None], "nothing grows there without rays either");
        assert_eq!(one([0; 3], [1, 1, 1]).0, [None; 3]);
        assert!(ray_lawn(&[], &[], [1, 1, 1]).is_empty());
        // 1,009 tiles of 2 m lie within 36 m.
        let places = [21, 74, 914];
        let worst = [1_400_000, 336_000, 84_000];
        for (tris, solid) in [(vec![worst; 3], vec![false; 3]), (vec![[9_000_000, 2_000_000, 400_000]], vec![false]), (vec![worst; 4], vec![true; 4]), (vec![worst, worst, [9_000, 2_000, 500]], vec![false, true, true])] {
            let plan = ray_lawn(&tris, &solid, places);
            let mut all = 0;
            for (rings, most) in &plan { for (l, n) in rings.iter().zip(places) { let l = l.unwrap(); assert!(most[l] > 0 && most[l] * 2 <= RAY_TILE); all += most[l] * 2 * n } }
            assert!(all <= RAY_LAWN && all > RAY_LAWN * 9 / 10, "{all} triangles in all places");
        }
        let mixed = ray_lawn(&[worst, [9_000, 2_000, 500]], &[false, true], places);
        assert_eq!(mixed[1].1, [9_000, 2_000, 500], "grass gives way, mushrooms stay");
        assert!(mixed[0].1[2] < 84_000);
    }
    #[test]
    fn a_stand_in_for_the_distance_is_not_missing_near_by() {
        use artifactgen::thing::{Level, Part};
        let one = artifactgen::MeshData { idx: vec![0, 1, 2], ..Default::default() };
        let part = |leafy, first: &artifactgen::MeshData| Part { name: "p".into(), at: default(), levels: vec![Level { mesh: first.clone(), tex: 0, until: 9.0 }, Level { mesh: one.clone(), tex: 0, until: 99.0 }], leafy, swings: 0.0 };
        let has = |parts| on_cards(&Baked { parts, tex: vec![], turning: None, ms: 0.0 });
        assert!(!has(vec![part(false, &one), part(true, &default())]), "a dead tree's far card");
        assert!(has(vec![part(false, &one), part(true, &one)]));
    }
    #[test]
    fn a_new_scene_forgets_the_picture_of_the_last_one() {
        let mut app = App::new();
        app.add_systems(Update, forget_last_scene);
        let cam = app.world_mut().spawn((MainCam, TemporalAntiAliasing { reset: false })).id();
        // Bevy takes the wish back once it has drawn a frame.
        let next = |app: &mut App| { app.update(); std::mem::replace(&mut app.world_mut().get_mut::<TemporalAntiAliasing>(cam).unwrap().reset, false) };
        assert!(!next(&mut app), "nothing is new");
        for _ in 0..2 {
            app.world_mut().spawn(Content);
            for i in 0..4 { assert!(next(&mut app), "frame {i} still shows the last scene") }
            for _ in 0..5 { assert!(!next(&mut app), "the smoothing never starts") }
        }
        // A picture with the same things in another light.
        let mut shots = Shots::new(vec![], String::new(), false, false);
        shots.frame = 1;
        app.insert_resource(shots);
        // Frame 1 stays while a scene bakes or the path tracer gets ready. The slate stays clean all that time, and for three more.
        for _ in 0..20 { assert!(next(&mut app), "it began while the picture still waited") }
        for f in 2..5 {
            app.world_mut().resource_mut::<Shots>().frame = f;
            assert!(next(&mut app), "frame {f}");
        }
        app.world_mut().resource_mut::<Shots>().frame = 5;
        assert!(!next(&mut app), "a picture needs the smoothing in the end");
    }
    #[test]
    fn a_late_draft_of_another_renderer_is_not_shown() {
        let of = |renderer, sun_height| Spec { light: Light { renderer, sun_height, ..default() }, ..default() };
        let draft = |spec| Made { spec, draft: true, ..default() };
        assert!(Forge::new().takes(&draft(of(Renderer::RayTraced, 40.0)), &of(Renderer::RayTraced, 10.0)), "the sun needs no new meshes");
        assert!(!Forge::new().takes(&draft(of(Renderer::Raster, 40.0)), &of(Renderer::RayTraced, 40.0)));
        assert!(!Forge::new().takes(&draft(of(Renderer::PathTraced, 40.0)), &of(Renderer::Raster, 40.0)));
    }
    /// From the usual renderer to rays, back while they bake, and to rays again. Before, the rays counted as ready while the old meshes stood there.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_build_that_came_too_late_does_not_count_as_shown() {
        let of = |renderer| Spec { show_rock: false, cover: vec![], ground: GroundParams { texture_size: 64, mesh_cells: 8, ..default() }, light: Light { renderer, ..default() }, ..default() };
        let (a, b) = (of(Renderer::Raster), of(Renderer::RayTraced));
        let mut app = App::new();
        app.insert_resource(Forge::new()).init_resource::<Falling>().insert_resource(Current(a.clone())).add_systems(Update, build);
        // Lets it bake until a full build comes back, and says whether it goes on screen while `now` is chosen.
        let next = |app: &mut App, ask: &Spec, now: &Spec| {
            app.world_mut().resource_mut::<Current>().0 = ask.clone();
            // By the clock, for other tests may take all the cores of a small machine.
            let start = std::time::Instant::now();
            while start.elapsed().as_secs() < 600 {
                app.update();
                let got = app.world().resource::<Forge>().rx.lock().unwrap().try_recv();
                if let Ok(made) = got {
                    let shown = app.world_mut().resource_mut::<Forge>().takes(&made, now);
                    if !made.draft { return Some((shown, made.spec.light.renderer)) }
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            None
        };
        assert!(next(&mut app, &a, &a) == Some((true, Renderer::Raster)));
        assert!(next(&mut app, &b, &a) == Some((false, Renderer::RayTraced)), "back to the usual renderer while the rays bake");
        assert!(app.world().resource::<Forge>().ready(&a) && !app.world().resource::<Forge>().ready(&b));
        assert!(next(&mut app, &b, &b) == Some((true, Renderer::RayTraced)), "chosen again, the rays never came");
        assert!(app.world().resource::<Forge>().ready(&b));
    }
    #[test]
    fn a_card_without_rays_draws_the_usual_way() {
        let mut app = App::new();
        app.add_message::<AppExit>().init_resource::<HasRays>().add_systems(Update, only_with_rays);
        let ask = |app: &mut App| {
            app.insert_resource(Current(Spec { light: Light { renderer: Renderer::PathTraced, ..default() }, ..default() }));
            app.update();
            app.world().resource::<Current>().0.light.renderer
        };
        assert!(ask(&mut app) == Renderer::Raster);
        app.world_mut().resource_mut::<HasRays>().0 = true;
        assert!(ask(&mut app) == Renderer::PathTraced);
        assert!(app.should_exit().is_none(), "only pictures for a file end in an error");
        app.world_mut().resource_mut::<HasRays>().0 = false;
        app.insert_resource(Shots::new(vec![], String::new(), false, false));
        ask(&mut app);
        assert!(app.should_exit().is_some_and(|e| e.is_error()));
    }
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn no_rock_fails_the_picture_before_capture() {
        for window in [false, true] {
            let mut app = App::new();
            let spec = Spec::default();
            let mut forge = Forge::new();
            forge.built = Some(key(&spec));
            forge.last.fault = Some(RockError::WornAway);
            app.add_message::<AppExit>().insert_resource(forge).init_resource::<Info>();
            if window {
                app.insert_resource(Current(spec)).insert_resource(Smoke::new("window.png".into())).add_systems(Update, smoke);
            } else {
                app.insert_resource(Renewing(true)).insert_resource(Shots::new(vec![("one".into(), spec)], String::new(), false, false)).add_systems(Update, drive_shots);
                app.update(); // choose the scene
            }
            app.update();
            assert!(app.should_exit().is_some_and(|e| e.is_error()));
            assert_eq!(app.world_mut().query::<&Screenshot>().iter(app.world()).count(), 0);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_picture_waits_for_the_path_tracer_but_not_for_ever() {
        let spec = Spec::default();
        let mut app = App::new();
        let mut forge = Forge::new();
        forge.built = Some(key(&spec));
        app.add_message::<AppExit>().insert_resource(forge).init_resource::<Info>().insert_resource(Renewing(true));
        app.insert_resource(Shots::new(vec![("one".into(), spec)], String::new(), false, false)).add_systems(Update, drive_shots);
        for _ in 0..6000 { app.update(); }
        assert_eq!(app.world().resource::<Shots>().frame, 1, "no frame counts before the path tracer is ready");
        assert!(app.should_exit().is_none(), "many quick frames are not a long time");
        app.world_mut().resource_mut::<Shots>().held = bevy::platform::time::Instant::now().checked_sub(PATIENCE * 2);
        app.update();
        assert!(app.should_exit().is_some_and(|e| e.is_error()));
        let asked = |app: &mut App| app.world_mut().query::<&Screenshot>().iter(app.world()).count();
        assert_eq!((app.world().resource::<Shots>().at, asked(&mut app)), (0, 0), "no picture was asked for");
        // With a path tracer that is ready the same run does ask for one.
        app.insert_resource(Renewing(false));
        for _ in 0..600 { app.update(); }
        assert_eq!(asked(&mut app), 1);
    }
    /// The camera stands still. Before, only its moves made the path tracer forget the scene before.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn a_new_scene_starts_the_path_tracer_anew() {
        let mut app = App::new();
        app.insert_resource(Current(Spec::default())).init_resource::<Forgot>().init_resource::<Renewing>().add_systems(Update, start_anew);
        let cam = app.world_mut().spawn((MainCam, Pathtracer::default())).id();
        // For how many frames does it start anew, and is it over then?
        // `idle`: for so many frames the graphics card is not ready and passes over them.
        let wait = |app: &mut App, idle: u32| (0..90).filter(|i| {
            app.update();
            let reset = app.world().get::<Pathtracer>(cam).unwrap().reset;
            assert_eq!(app.world().resource::<Renewing>().0, reset, "pictures for a file must wait just as long");
            if reset && *i >= idle { app.world().resource::<Forgot>().0.fetch_add(1, Ordering::Relaxed); }
            reset
        }).count();
        let anew = |app: &mut App| wait(app, 0);
        let shape = || (Content, GlobalTransform::default(), RaytracingMesh3d(Handle::default()));
        let one = app.world_mut().spawn(shape()).id();
        assert_eq!(anew(&mut app), ANEW as usize);
        assert_eq!(anew(&mut app), 0, "samples must add up while nothing changes");
        app.world_mut().despawn(one);
        let two = app.world_mut().spawn(shape()).id();
        app.world_mut().spawn(shape());
        assert_eq!(anew(&mut app), ANEW as usize, "a new scene");
        app.world_mut().despawn(two);
        assert_eq!(anew(&mut app), ANEW as usize, "something gone");
        app.world_mut().resource_mut::<Current>().0.light.exposure += 1.0;
        assert_eq!(anew(&mut app), ANEW as usize, "another light");
        app.world_mut().resource_mut::<Current>().0.light.exposure += 1.0;
        assert_eq!(wait(&mut app, 50), 50 + ANEW as usize, "nothing is forgotten before the graphics card is ready");
        let all: Vec<_> = app.world_mut().query_filtered::<Entity, With<Content>>().iter(app.world()).collect();
        all.into_iter().for_each(|e| { app.world_mut().despawn(e); });
        assert_eq!(wait(&mut app, 1000), 0, "nothing for rays: Bevy leaves the usual picture alone, so nobody waits");
    }
    /// The path in the wide meadow is lit like the same soil elsewhere.
    #[test]
    fn soil_under_a_wide_meadow_is_lit_like_soil() {
        use bevy::mesh::VertexAttributeValues::{Float32x2, Float32x3, Float32x4};
        // Does green point where V grows?
        let green = |m: &Mesh| -> f32 {
            let (Some(Float32x3(p)), Some(Float32x3(n)), Some(Float32x4(t)), Some(Float32x2(uv))) = (m.attribute(Mesh::ATTRIBUTE_POSITION), m.attribute(Mesh::ATTRIBUTE_NORMAL), m.attribute(Mesh::ATTRIBUTE_TANGENT), m.attribute(Mesh::ATTRIBUTE_UV_0)) else { panic!("something is missing") };
            let (a, b) = (0, (1..uv.len()).find(|i| (uv[*i][0] - uv[0][0]).abs() < 1e-4 && (uv[*i][1] - uv[0][1]).abs() > 1e-3).unwrap());
            let along = (Vec3::from(p[b]) - Vec3::from(p[a])) * (uv[b][1] - uv[a][1]).signum();
            let t = Vec4::from(t[a]);
            (Vec3::from(n[a]).cross(t.truncate()) * t.w).dot(along.normalize())
        };
        let soil = generate_ground(&GroundParams { texture_size: 128, mesh_cells: 8, ..default() });
        let (want, got) = (green(&to_mesh(&soil.mesh, false)), green(&soil_sheet(900.0)));
        assert!(want > 0.8 && got > 0.8, "soil {want}, sheet {got}");
    }
    /// A meadow's first draft has no plants yet, so none may grow on the rock either.
    #[test]
    fn a_dressed_rock_in_a_meadow_waits_for_its_plants() {
        let rock = RockParams { texture_size: 256, mesh_resolution: 40, sim_resolution: 64, lods: 2, ..default() };
        let layer = Layer { amount: 1.0, plant: CoverParams { species: Species::StarMoss, texture_size: 64, variants: 2, density: 2.0, ..default() } };
        let s = Spec { rock, dress: true, field: Field::Path, cover: vec![layer], ground: GroundParams { texture_size: 128, mesh_cells: 32, ..default() }, ..default() };
        let stands = |m: &Made| m.coat.iter().flatten().chain(m.plants.iter()).all(|p| p.layer < m.cover.len());
        let draft = make(&s, &[], true, &AtomicBool::default());
        assert!(draft.field.is_none() && draft.cover.is_empty() && draft.rock.is_some());
        assert!(stands(&draft), "a plant without its mesh");
        let full = make(&s, &[draft], false, &AtomicBool::default());
        assert!(full.field.is_some() && full.coat.iter().any(|c| !c.is_empty()), "nothing grows on the rock");
        assert!(stands(&full));
    }
    /// Hits name parts by their number. A part without a bake must keep its place, or the next hit strikes another one than after loading.
    #[test]
    fn a_part_that_fails_to_bake_keeps_its_number() {
        let rock = RockParams { texture_size: 256, mesh_resolution: 40, sim_resolution: 64, lods: 1, ..presets().into_iter().find(|p| p.0 == "Limestone").unwrap().1 };
        let mut s = Spec { rock, ground: GroundParams { texture_size: 128, mesh_cells: 32, ..default() }, ..default() };
        // Stopped from the start, so no part gets a bake.
        let bake = |s: &Spec, old: &[Made]| make(s, old, false, &AtomicBool::new(true));
        let poses = |m: &Made| m.broken.as_ref().unwrap().parts.iter().map(|p| (p.pos, p.rot, p.born)).collect::<Vec<_>>();
        let hit = |m: Option<&Made>, part: usize, seed| Hit { tool: Tool::Shatter, part, at: m.map_or(Vec3::new(0.0, 0.3, 0.3), |m| poses(m)[part].0), count: 4, speed: 3.0, seed, ..default() };
        s.hits = vec![hit(None, 0, 1)];
        let one = bake(&s, &[]);
        assert!(one.bits.len() == poses(&one).len() && one.bits.iter().all(|b| b.1.is_none()));
        s.hits.push(hit(Some(&one), 1, 2));
        let two = bake(&s, &[one.clone()]);
        // A block that only the second hit made.
        let parts = &two.broken.as_ref().unwrap().parts;
        let fresh = (poses(&one).len()..parts.len()).find(|i| !parts[*i].is_splinter()).unwrap();
        s.hits.push(hit(Some(&two), fresh, 3));
        let three = bake(&s, &[two.clone()]);
        assert!(poses(&three).len() > poses(&two).len(), "the third hit broke nothing");
        assert_eq!(poses(&three), poses(&bake(&s, &[])), "after loading the scene lies another way");
        s.hits.pop();
        assert_eq!(poses(&two), poses(&bake(&s, &[three])), "undo gives another state");
        // Nothing to aim at where nothing shows.
        let f = Forge { last: two, ..Forge::new() };
        assert!(!f.targets().is_empty() && f.targets().iter().all(|t| t.1.is_none()));
        // The mouse goes past the hole and names the part behind it by its own number.
        let small = Arc::new(generate(&RockParams { texture_size: 64, ..s.rock.clone() }).unwrap());
        let mid = Vec3::Y * s.rock.extent().y * 0.5;
        let ray = Ray3d::new(mid + Vec3::Z * 5.0, Dir3::NEG_Z);
        assert_eq!(aim(ray, &[(Transform::IDENTITY, None), (Transform::IDENTITY, Some(small))]).map(|a| a.0), Some(1));
    }
    #[test]
    fn a_late_draft_shows_only_the_same_scene() {
        let hit = |seed| Hit { seed, ..default() };
        let a = Spec { hits: vec![hit(1), hit(2)], ..default() };
        let slid = Spec { sink: a.sink + 0.1, ..a.clone() };
        let undone = Spec { hits: vec![hit(1)], ..a.clone() };
        // Another scene with the same rock and hits, only on other ground.
        let other = Spec { load: a.load + 1, ground: GroundParams { seed: a.ground.seed + 1, ..a.ground.clone() }, ..a.clone() };
        let again = Spec { load: a.load + 1, ..a.clone() };
        assert!(same_scene(&a, &slid) && !same_scene(&a, &undone) && !same_scene(&a, &other) && same_scene(&a, &again));

        let mut f = Falling::default();
        f.now(0, &a.hits[..1], 5.0);
        assert_eq!(f.since, 5.0);
        f.now(0, &a.hits, 9.0);
        f.now(0, &a.hits, 11.0);
        assert_eq!(f.since, 9.0, "the full bake starts the fall again");
        f.now(1, &a.hits, 12.0);
        assert!(f.since < 0.0, "another scene falls on the clock of this one");
        f.now(1, &a.hits[..1], 13.0);
        assert!(f.since < 0.0, "an undo sets pieces falling");
        f.now(1, &a.hits, 14.0);
        assert_eq!(f.since, 14.0);
    }
    /// The bake is there already, so nothing new arrives to tell the clock.
    #[test]
    fn a_hit_in_a_scene_opened_again_falls() {
        let hit = |seed| Hit { seed, ..default() };
        for old in [vec![], vec![hit(1)]] {
            let first = Spec { hits: old.clone(), ..default() };
            let again = Spec { load: first.load + 1, ..first.clone() };
            let mut app = App::new();
            app.insert_resource(Forge { built: Some(key(&first)), seen: key(&first), ..Forge::new() })
                .insert_resource(Falling { load: first.load, hits: old.clone(), since: 3.0 })
                .insert_resource(Current(first))
                .add_systems(Update, build);
            app.update();
            assert_eq!(app.world().resource::<Falling>().since, 3.0, "nothing happened, and yet the fall stops");
            app.insert_resource(Current(again.clone()));
            app.update();
            let mut f = app.world_mut().resource_mut::<Falling>();
            assert!(f.load == again.load && f.hits == old && f.since < 0.0);
            let hits: Vec<Hit> = old.into_iter().chain([hit(2)]).collect();
            f.now(again.load, &hits, 7.0);
            assert_eq!(f.since, 7.0, "the blocks appear settled");
        }
    }
    #[test]
    fn a_scene_that_failed_gets_a_new_try_when_one_comes_back_to_it() {
        let mut f = Forge::new();
        assert!(f.tries("oak"));
        f.lost = Some("oak".into());
        assert!(!f.tries("oak") && !f.tries("oak"), "it must not bake again and again");
        assert!(f.tries("lawn"));
        assert!(f.tries("oak"), "it hangs");
    }
    /// The settings change at once, the picture only when the next scene is baked. SSAO must follow the picture.
    #[test]
    fn ssao_waits_until_the_mixed_ground_is_gone() {
        for few in [true, false] {
            let mut app = App::new();
            app.insert_resource(Few(few)).insert_resource(Current(Spec::default())).add_systems(Update, without);
            app.world_mut().spawn((Sun, DirectionalLight::default()));
            let cam = app.world_mut().spawn(MainCam).id();
            let has = |app: &mut App| { app.update(); app.world().get::<ScreenSpaceAmbientOcclusion>(cam).is_some() };
            // The first run only notes that nothing is left out.
            app.world_mut().entity_mut(cam).insert(ssao());
            assert!(has(&mut app));
            app.world_mut().resource_mut::<Current>().0.field = Field::Path;
            assert!(has(&mut app), "the meadow still bakes");
            let ground = app.world_mut().spawn(MeshMaterial3d::<TurfMaterial>(Handle::default())).id();
            assert_eq!(has(&mut app), !few, "17 textures");
            app.world_mut().resource_mut::<Current>().0.field = Field::None;
            assert_eq!(has(&mut app), !few, "the old ground is still on screen");
            app.world_mut().despawn(ground);
            assert!(has(&mut app), "SSAO does not come back");
        }
    }
}
