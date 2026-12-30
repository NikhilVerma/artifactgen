//! The browser side. Bakes run in workers that the page owns; here we only ask, and collect what comes back.
use crate::spec::Spec;
use crate::stage::Made;
use artifactgen::job::{Done, Job};
use std::sync::Mutex;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
unsafe extern "C" {
    #[wasm_bindgen(js_namespace = ["window", "page"], js_name = bake)]
    fn ask_bake(id: u32, job: &str, name: &str);
    #[wasm_bindgen(js_namespace = ["window", "page"], js_name = cancel)]
    fn cancel(id: u32);
    #[wasm_bindgen(js_namespace = ["window", "page"], js_name = sky)]
    fn ask_sky(name: &str);
    /// Offers a file as a download.
    #[wasm_bindgen(js_namespace = ["window", "page"], js_name = save)]
    pub fn save(name: &str, bytes: &[u8]);
    /// The scene named in the address, after the #.
    #[wasm_bindgen(js_namespace = ["window", "page"], js_name = scene)]
    pub fn scene() -> String;
    /// Tells the page what is on screen: "draft" or "full".
    #[wasm_bindgen(js_namespace = ["window", "page"], js_name = shown)]
    pub fn shown(what: &str);
    /// Tells the page that a scene did not work, why, and whether only a rough preview is on screen. It offers to load itself again.
    #[wasm_bindgen(js_namespace = ["window", "page"], js_name = lost)]
    pub fn lost(why: &str, rough: bool);
}
static BAKED: Mutex<Vec<(u32, Result<Vec<u8>, String>)>> = Mutex::new(vec![]);
static SKIES: Mutex<Vec<(String, Vec<u8>)>> = Mutex::new(vec![]);
#[wasm_bindgen]
pub fn baked(id: u32, bytes: Vec<u8>) {
    BAKED.lock().unwrap().push((id, Ok(bytes)));
}
#[wasm_bindgen]
pub fn bake_failed(id: u32, why: String) {
    BAKED.lock().unwrap().push((id, Err(why)));
}
#[wasm_bindgen]
pub fn sky_ready(name: String, bytes: Vec<u8>) {
    SKIES.lock().unwrap().push((name, bytes));
}
/// The file of a sky, once the page has fetched it. Asks for it the first time.
pub fn sky(name: &str, asked: &mut Option<String>) -> Option<Vec<u8>> {
    let mut s = SKIES.lock().unwrap();
    if let Some(i) = s.iter().position(|x| x.0 == name) {
        return Some(s.swap_remove(i).1);
    }
    if asked.as_deref() != Some(name) {
        *asked = Some(name.into());
        ask_sky(name);
    }
    None
}
/// A scene a browser can carry: one thread per bake, and a few hundred megabytes in all.
pub fn lighten(s: &Spec) -> Spec {
    let mut s = s.clone();
    let r = &mut s.rock;
    (r.mesh_resolution, r.sim_resolution, r.texture_size, r.lods) = (r.mesh_resolution.min(130), r.sim_resolution.min(96), r.texture_size.min(1024), r.lods.min(3));
    (s.debris, s.rubble) = (0, 0);
    s.hits.clear();
    (s.ground.texture_size, s.ground.mesh_cells) = (s.ground.texture_size.min(1024), s.ground.mesh_cells.min(160));
    s.site.radius = s.site.radius.min(1.6);
    for c in &mut s.cover {
        (c.plant.varied, c.plant.variants) = (false, c.plant.variants.min(4));
        // In a wide meadow only the plants at one's feet use them.
        if s.field != crate::spec::Field::None { c.plant.texture_size = c.plant.texture_size.min(512) }
    }
    for t in s.thing.iter_mut().chain(&mut s.among) {
        *t.texture_size() = (*t.texture_size()).min(1024);
    }
    s.light.renderer = crate::spec::Renderer::Raster;
    s
}
/// A build that waits for its workers.
pub struct Waiting {
    pub make_this: Spec,
    pub wanted: Spec,
    pub draft: bool,
    jobs: Vec<(u32, Job)>,
    pub got: Made,
    /// Why a worker failed.
    pub lost: Option<String>,
}
impl Waiting {
    pub fn new(make_this: Spec, wanted: Spec, draft: bool, jobs: Vec<Job>) -> Waiting {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
        let jobs: Vec<_> = jobs.into_iter().map(|j| (NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed), j)).collect();
        for (id, j) in &jobs {
            let name = match j {
                Job::Rock(p) => format!("{} {:?}", if draft { "rough" } else { "full" }, p.kind).to_lowercase(),
                Job::Ground(_) => "soil".into(),
                Job::Meadow(..) => "a meadow, which takes about 20 s".into(),
                Job::Cover(p) => format!("{:?}", p.species),
                Job::Grain(_) => "grain".into(),
                Job::Thing(t) => format!("{t:?}").split(|c: char| !c.is_alphanumeric()).next().unwrap_or("thing").to_lowercase(),
            };
            ask_bake(*id, &serde_json::to_string(j).unwrap(), &name);
        }
        Waiting { make_this, wanted, draft, jobs, got: Made::default(), lost: None }
    }
    pub fn stop(&self) {
        self.jobs.iter().for_each(|j| cancel(j.0));
    }
    /// Takes in what came back. True when nothing is missing any more, or when a worker failed: then `lost` says why.
    pub fn collect(&mut self) -> bool {
        let mut b = BAKED.lock().unwrap();
        self.jobs.retain(|(id, job)| {
            let Some(i) = b.iter().position(|x| x.0 == *id) else { return true };
            let (_, r) = b.swap_remove(i);
            match r.and_then(|b| Done::read(&b)) {
                Ok(d) => if !self.got.keep(job, d) { self.lost = Some("a worker sent the wrong thing back".into()) },
                Err(e) => self.lost = Some(e),
            }
            false
        });
        if let Some(why) = &self.lost {
            bevy::log::error!("a bake failed: {why}");
            self.stop();
            return true;
        }
        self.jobs.is_empty()
    }
}
