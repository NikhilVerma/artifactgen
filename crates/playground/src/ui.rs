//! The panel, the mouse, and the files.
use crate::smash::{Hit, Tool, aim};
use crate::spec::*;
use crate::stage::{Current, Forge, Info, Shots, read_shot};
use artifactgen::cover::ecology::Layer;
use artifactgen::cover::{Cap, Cone, CoverParams, Fungus, Species, Tree};
#[cfg(not(target_arch = "wasm32"))]
use artifactgen::export::{GlbPart, write_glb};
use artifactgen::cover::ecology::Bed;
use artifactgen::rock::{Carve, How, Outline, RockKind, RockParams, presets};
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy_artifactgen::Wind;
use bevy_egui::{EguiContexts, EguiPlugin, EguiPrimaryContextPass, egui};
use std::path::PathBuf;

#[derive(Resource)]
pub struct Panel {
    open: bool,
    name: String,
    note: String,
    scenes: Vec<(String, Spec)>,
    saved: Vec<PathBuf>,
    /// The panel or a slider is using the mouse.
    mouse: bool,
    keys: bool,
    /// What a click does to the rock. None only moves the camera.
    tool: Option<Tool>,
    /// Width of a hammer piece, as a share of the rock.
    blow: f32,
    count: usize,
    /// How hard a blow throws the pieces apart. 1 makes a heap of a rock of any size, 0 only cracks it.
    force: f32,
    /// How far the mouse went since the button went down. A click hardly moves.
    moved: f32,
}
pub struct UiPlugin;
impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        let v: Vec<serde_json::Value> = serde_json::from_str(include_str!("../scenes.json")).expect("built-in scenes");
        app.add_plugins(EguiPlugin::default())
            .insert_resource(Panel { open: true, name: "my scene".into(), note: String::new(), scenes: v.into_iter().map(read_shot).collect(), saved: saved(), mouse: false, keys: false, tool: None, blow: 0.25, count: 9, force: 1.0, moved: 0.0 })
            .add_systems(EguiPrimaryContextPass, panel)
            .add_systems(Update, (drop_file, hammer).run_if(not(resource_exists::<Shots>)))
            .add_systems(Update, orbit.run_if(not(resource_exists::<Shots>)));
    }
}
fn saved() -> Vec<PathBuf> {
    let mut v: Vec<_> = std::fs::read_dir("scenes").into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect();
    v.sort();
    v
}
/// Keeps a typed name safe as a file name on every system.
fn clean(s: &str) -> String {
    let t: String = s.trim().chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' || c == ' ' { c } else { '_' }).collect();
    // Windows keeps some names for devices.
    let up = t.to_uppercase();
    let device = ["CON", "PRN", "AUX", "NUL"].contains(&up.as_str()) || (up.len() == 4 && (up.starts_with("COM") || up.starts_with("LPT")) && up.ends_with(|c: char| c.is_ascii_digit()));
    if t.is_empty() { "scene".into() } else if device { format!("{t}_") } else { t }
}

macro_rules! knob {
    ($ui:expr, $v:expr, $name:literal, $range:expr, $hint:literal) => {
        $ui.add(egui::Slider::new(&mut $v, $range).text($name)).on_hover_text($hint)
    };
}
fn pick<T: PartialEq + Copy + std::fmt::Debug>(ui: &mut egui::Ui, id: impl std::hash::Hash + std::fmt::Debug, v: &mut T, all: &[T]) {
    egui::ComboBox::from_id_salt(id).selected_text(format!("{v:?}")).show_ui(ui, |ui| {
        for k in all {
            ui.selectable_value(v, *k, format!("{k:?}"));
        }
    });
}
fn seed(ui: &mut egui::Ui, s: &mut u32) {
    ui.horizontal(|ui| {
        ui.add(egui::DragValue::new(s).prefix("seed "));
        if ui.button("Next one").on_hover_text("Same recipe, different individual").clicked() {
            *s = s.wrapping_add(1);
        }
    });
}

fn panel(mut ctx: EguiContexts, mut p: ResMut<Panel>, cur: Option<ResMut<Current>>, forge: Res<Forge>, info: Res<Info>, mut wind: ResMut<Wind>, time: Res<Time<Real>>, #[cfg(not(target_arch = "wasm32"))] rays: Res<crate::stage::HasRays>) -> Result {
    let Some(mut cur) = cur else { return Ok(()) };
    let ctx = ctx.ctx_mut()?;
    p.mouse = ctx.egui_wants_pointer_input() || ctx.is_pointer_over_egui();
    p.keys = ctx.egui_wants_keyboard_input();
    if !p.open {
        return Ok(());
    }
    let mut s = cur.0.clone();
    let p = &mut *p;
    egui::Window::new("artifactgen").default_pos([12.0, 12.0]).default_width(340.0).vscroll(true).show(ctx, |ui| {
        ui.label(format!("{:.0} fps   {}", 1.0 / time.delta_secs().max(1e-4), forge.state()));
        ui.small(&info.0);
        ui.small("Drag to orbit, right-drag to move, scroll to zoom, H hides this panel.");
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label("Scenes");
            for (n, v) in &p.scenes {
                if ui.button(n).clicked() {
                    s = Spec { load: s.load + 1, ..v.clone() };
                }
            }
        });
        egui::CollapsingHeader::new("Shape").default_open(true).show(ui, |ui| shape(ui, &mut s));
        egui::CollapsingHeader::new("Break it").default_open(true).show(ui, |ui| smash(ui, p, &mut s));
        egui::CollapsingHeader::new("Built and grown").default_open(s.thing.is_some()).show(ui, |ui| thing(ui, &mut s));
        ui.collapsing("Rock", |ui| rock(ui, &mut s));
        ui.collapsing("Ground cover", |ui| cover(ui, &mut s));
        ui.collapsing("Ground", |ui| {
            let g = &mut s.ground;
            seed(ui, &mut g.seed);
            knob!(ui, g.organic, "organic", 0.0..=1.0, "Black leaf mould at 1, pale mineral soil at 0");
            knob!(ui, g.ash, "ash", 0.0..=1.0, "Grey volcanic grit instead of soil");
            knob!(ui, g.sand, "sand", 0.0..=1.0, "Sand against soil");
            knob!(ui, g.crumbs, "crumbs", 0.0..=2.0, "Small soil crumbs");
            knob!(ui, g.clods, "clods", 0.0..=2.0, "Big soil lumps");
            knob!(ui, g.stones, "stones", 0.0..=5.0, "Stones pressed into the soil");
            pick(ui, "stone", &mut g.stone_kind, &RockKind::ALL);
            knob!(ui, g.fibres, "fibres", 0.0..=4.0, "Dead stalks and root threads");
            knob!(ui, g.bumps, "bumps", 0.0..=2.0, "Uneven ground");
            knob!(ui, g.wet, "wet", 0.0..=1.0, "Water in the soil");
            size(ui, "ground texture", &mut g.texture_size);
        });
        ui.collapsing("Light", |ui| {
            let l = &mut s.light;
            #[cfg(not(target_arch = "wasm32"))]
            if rays.0 {
                pick(ui, "renderer", &mut l.renderer, &[Renderer::Raster, Renderer::RayTraced, Renderer::PathTraced]);
                if !info.1.is_empty() { ui.small(&info.1); }
            } else {
                ui.small("This graphics card has no ray tracing that the playground can use.");
            }
            ui.label("Sky");
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(l.hdri.is_empty(), "made up").clicked() {
                    l.hdri.clear();
                }
                for s in crate::stage::skies() {
                    if ui.selectable_label(l.hdri == s, s.replace('_', " ")).on_hover_text("A real sky. Add your own .hdr files to the skies folder").clicked() {
                        l.hdri = s;
                    }
                }
            });
            if l.hdri.is_empty() {
            knob!(ui, l.sun_height, "sun height", 1.0..=90.0, "Degrees above the horizon");
            knob!(ui, l.sun_turn, "sun turn", -180.0..=180.0, "Compass direction");
            knob!(ui, l.cloud, "cloud", 0.0..=1.0, "1 is overcast");
            knob!(ui, l.haze, "haze", 0.0..=1.0, "Dust and water in the air");
            knob!(ui, l.horizon, "horizon", 0.0..=2.0, "Height of the distant hills");
            } else {
                knob!(ui, l.hdri_turn, "turn sky", -180.0..=180.0, "Spins the sky and its sun around the scene");
            }
            ui.separator();
            ui.label("Camera film");
            knob!(ui, l.exposure, "exposure", 6.0..=17.0, "EV100: lower is brighter");
            pick(ui, "film", &mut l.film, &[Film::Aces, Film::AgX, Film::Neutral, Film::Tony]);
            knob!(ui, l.contrast, "contrast", 0.7..=1.4, "Film contrast");
            knob!(ui, l.saturation, "saturation", 0.0..=1.6, "Film colour");
        });
        ui.collapsing("Camera", |ui| {
            let far = if s.thing.is_some() { 120.0 } else { 30.0 };
            let c = &mut s.cam;
            knob!(ui, c.lens, "lens mm", 18.0..=135.0, "Full-frame lens length");
            knob!(ui, c.fstop, "f-stop", 1.4..=22.0, "Lower blurs more");
            knob!(ui, c.dist, "distance", 0.08..=far, "Metres from the target");
        });
        ui.collapsing("Wind", |ui| {
            knob!(ui, wind.strength, "strength", 0.0..=2.0, "0 is still. The ray tracers show plants at rest");
            let mut a = wind.direction.to_angle().to_degrees();
            if ui.add(egui::Slider::new(&mut a, -180.0..=180.0).text("direction")).changed() {
                wind.direction = Vec2::from_angle(a.to_radians());
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut p.name);
            if ui.button("Save").clicked() {
                let f = PathBuf::from("scenes").join(clean(&p.name) + ".json");
                #[cfg(target_arch = "wasm32")]
                let r = { crate::web::save(&f.file_name().unwrap().to_string_lossy(), serde_json::to_string_pretty(&s).unwrap().as_bytes()); std::io::Result::Ok(()) };
                #[cfg(not(target_arch = "wasm32"))]
                let r = std::fs::create_dir_all("scenes").and_then(|_| std::fs::write(&f, serde_json::to_string_pretty(&s).unwrap()));
                p.note = r.map_or_else(|e| e.to_string(), |_| format!("Saved {}", f.display()));
                p.saved = saved();
            }
        });
        ui.horizontal_wrapped(|ui| {
            for f in &p.saved {
                let n = f.file_stem().unwrap_or_default().to_string_lossy().to_string();
                if ui.button(&n).clicked() {
                    match std::fs::read_to_string(f).map_err(|e| e.to_string()).and_then(|t| serde_json::from_str(&t).map_err(|e| e.to_string())) {
                        Ok(v) => (s, p.name) = (Spec { load: s.load + 1, ..v }, n),
                        Err(e) => p.note = format!("{n}: {e}"),
                    }
                }
            }
        });
        if ui.add_enabled(forge.ready(&s), egui::Button::new("Export GLB")).on_hover_text(if cfg!(target_arch = "wasm32") { "Downloads the rock, plants and ground as one file for Blender or a game engine" } else { "Writes the rock, plants and ground to exports/. Waits for the full bake" }).clicked() {
            p.note = export(&forge, &clean(&p.name)).unwrap_or_else(|e| e.to_string());
        }
        ui.small(&p.note);
    });
    if s != cur.0 {
        cur.0 = s;
    }
    Ok(())
}
fn size(ui: &mut egui::Ui, name: &str, v: &mut u32) {
    ui.horizontal(|ui| {
        for n in [1024, 2048, 4096] {
            ui.selectable_value(v, n, n.to_string());
        }
        ui.label(name);
    });
}

fn thing(ui: &mut egui::Ui, s: &mut Spec) {
    use artifactgen::skin::*;
    use artifactgen::thing::Thing;
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(s.thing.is_none(), "None").clicked() {
            (s.thing, s.show_rock) = (None, true);
        }
        for (n, t) in Thing::ready() {
            if ui.button(n).clicked() {
                // Stand back far enough to see all of it.
                let (h, w) = match &t { Thing::Wall(b) => (b.wall.size.y, b.wall.size.x), Thing::Tree(t) => (t.height, t.height), Thing::Surface(p) => (p.metres.y, p.metres.x), Thing::Hedge(h) => (h.size.y, h.size.x), Thing::Reeds(r) => (r.size.y, r.size.x), Thing::Timber(t) => (t.size.y, t.size.max_element()), Thing::Eave { length, .. } => (0.6, *length) };
                let flat = matches!(&t, Thing::Surface(p) if matches!(p.material, Material::Road(_)));
                (s.cam.dist, s.cam.target, s.cam.on) = (h.max(w * 0.75) * 1.9 + 0.6, [0.0, if flat { 0.0 } else { h * 0.48 }, 0.0], None);
                if flat { s.cam.pitch = 35.0 }
                (s.cam.lens, s.cam.fstop) = (40.0, 16.0);
                (s.thing, s.show_rock) = (Some(t), false);
                s.cover.clear();
            }
        }
    });
    let Some(t) = &mut s.thing else { return };
    seed(ui, t.seed());
    fn grown(ui: &mut egui::Ui, g: &mut Growth) {
        knob!(ui, g.wear, "wear", 0.0..=1.0, "Pale, rubbed edges");
        knob!(ui, g.dirt, "dirt", 0.0..=1.0, "In corners and joints");
        knob!(ui, g.drips, "drips", 0.0..=1.0, "Water stains below ledges");
        knob!(ui, g.moss, "moss", 0.0..=1.0, "Where it stays damp");
        knob!(ui, g.soil, "soil", 0.0..=1.0, "Splashed at the foot");
    }
    fn stones(ui: &mut egui::Ui, m: &mut Masonry) {
        ui.horizontal(|ui| {
            pick(ui, "laid", &mut m.style, &[Style::Rubble, Style::Slates, Style::Cut, Style::Ashlar, Style::Brick]);
            pick(ui, "stone of the wall", &mut m.kind, &RockKind::ALL);
        });
        knob!(ui, m.block.x, "block length", 0.08..=1.5, "Metres");
        knob!(ui, m.block.y, "block height", 0.03..=0.6, "Metres");
        knob!(ui, m.age, "age", 0.0..=1.0, "Rounder, more broken stones");
        knob!(ui, m.vary, "colour spread", 0.0..=1.0, "How much the colour differs from stone to stone");
        knob!(ui, m.mortar, "mortar", 0.0..=1.0, "0 is a dry wall");
    }
    match t {
        Thing::Wall(b) => {
            let w = &mut b.wall;
            knob!(ui, w.size.x, "length", 0.5..=8.0, "Metres");
            knob!(ui, w.size.y, "height", 0.4..=5.0, "Metres");
            knob!(ui, w.size.z, "thickness", 0.2..=1.5, "Metres");
            stones(ui, &mut w.masonry);
            knob!(ui, w.broken, "broken", 0.0..=0.9, "How much of one end has fallen");
            knob!(ui, b.rubble, "fallen blocks", 0..=20, "Of the same stone");
            ui.horizontal(|ui| {
                ui.checkbox(&mut w.battlements, "battlements");
                let mut on = w.arch.is_some();
                if ui.checkbox(&mut on, "arch").changed() { w.arch = on.then_some(Vec2::new(1.1, 1.7).min(w.size.truncate() * 0.6)) }
                let mut on = b.ivy.is_some();
                if ui.checkbox(&mut on, "ivy").changed() { b.ivy = on.then(artifactgen::tree::Ivy::default) }
                let mut on = b.snow.is_some();
                if ui.checkbox(&mut on, "snow").changed() { b.snow = on.then(Snow::default); b.icicles = if on { 0.3 } else { 0.0 } }
            });
            if let Some(i) = &mut b.ivy {
                knob!(ui, i.metres, "ivy stems", 5.0..=250.0, "Metres of stem");
                knob!(ui, i.climb, "ivy climbs", 0.0..=1.0, "Up, or sideways");
            }
            if let Some(n) = &mut b.snow {
                knob!(ui, n.depth, "snow depth", 0.02..=0.5, "Metres on level ground");
                knob!(ui, n.wind.x, "wind along the wall", -1.0..=1.0, "Drifts gather in the lee");
                knob!(ui, n.wind.y, "wind against the wall", -1.0..=1.0, "Drifts gather in the lee");
                knob!(ui, b.icicles, "icicles", 0.0..=0.8, "Longest, in metres");
            }
            grown(ui, &mut w.growth);
        }
        Thing::Timber(t) => {
            pick(ui, "cut", &mut t.cut, &[Cut::Sawn, Cut::Round, Cut::Pointed]);
            ui.checkbox(&mut t.oak, "oak").on_hover_text("Off is pine");
            knob!(ui, t.size.x, "wide", 0.02..=4.0, "Metres");
            knob!(ui, t.size.y, "high", 0.02..=4.0, "Metres");
            knob!(ui, t.size.z, "deep", 0.02..=4.0, "Metres");
            knob!(ui, t.broken[0], "one end broken", 0.0..=3.0, "0 is sawn off");
            knob!(ui, t.broken[1], "other end broken", 0.0..=3.0, "0 is sawn off");
            knob!(ui, t.age, "age", 0.0..=1.0, "Grey and cracked");
            knob!(ui, t.fresh, "fresh break", 0.0..=1.0, "Bright wood inside");
            knob!(ui, t.nails, "nails", 0.0..=1.0, "Near the ends");
        }
        Thing::Eave { roof, length, .. } => {
            pick(ui, "roof", &mut roof.cover, &Cover::ALL);
            knob!(ui, *length, "length", 0.5..=5.0, "Metres");
            knob!(ui, roof.age, "age", 0.0..=1.0, "Slipped and missing tiles");
        }
        Thing::Tree(t) => {
            pick(ui, "tree", &mut t.kind, &TreeKind::ALL);
            let mut dead = t.dead;
            if ui.checkbox(&mut dead, "dead").changed() {
                let live = artifactgen::tree::TreeParams::fit(t.kind, t.height, t.seed);
                *t = if dead { t.clone().dead() } else {
                    // Back to life with leaves. A width and a stem you chose yourself stay.
                    let fallen = live.clone().dead();
                    let (spread, girth) = if (t.spread, t.girth) == (fallen.spread, fallen.girth) { (live.spread, live.girth) } else { (t.spread, t.girth) };
                    artifactgen::tree::TreeParams { dead: false, leaves: live.leaves, gnarl: live.gnarl, spread, girth, ..t.clone() }
                };
            }
            knob!(ui, t.height, "height", 2.0..=28.0, "Metres");
            knob!(ui, t.spread, "spread", 0.15..=1.4, "Crown width as a share of the height");
            knob!(ui, t.girth, "girth", 0.01..=0.12, "Trunk width as a share of the height");
            knob!(ui, t.leaves, "leaves", 0.0..=1.0, "0 is winter");
            knob!(ui, t.gnarl, "gnarl", 0.0..=1.0, "Crooked limbs");
            knob!(ui, t.roots, "root flare", 0.0..=1.5, "How the trunk spreads at the ground");
            knob!(ui, t.moss, "moss", 0.0..=1.0, "On the bark");
        }
        Thing::Hedge(h) => {
            knob!(ui, h.size.x, "wide", 0.3..=6.0, "Metres");
            knob!(ui, h.size.y, "high", 0.3..=3.0, "Metres");
            knob!(ui, h.size.z, "deep", 0.3..=3.0, "Metres");
            knob!(ui, h.clipped, "clipped", 0.0..=1.0, "0 is a wild shrub");
            knob!(ui, h.triangles, "triangles", 500..=60_000, "Fewer leaves grow larger");
        }
        Thing::Reeds(r) => {
            knob!(ui, r.size.x, "wide", 0.3..=6.0, "Metres");
            knob!(ui, r.size.y, "high", 0.5..=3.5, "Metres");
            knob!(ui, r.size.z, "deep", 0.3..=6.0, "Metres");
            knob!(ui, r.density, "stems a square metre", 5.0..=150.0, "");
            knob!(ui, r.heads, "seed heads", 0.0..=1.0, "Share of the stems");
            knob!(ui, r.triangles, "triangles", 500..=60_000, "Fewer stems grow wider");
        }
        Thing::Surface(p) => {
            egui::ComboBox::from_id_salt("surface").selected_text("Change material").show_ui(ui, |ui| {
                for (n, m) in artifactgen::thing::materials() {
                    if ui.selectable_label(p.material == m, n).clicked() { p.material = m }
                }
            });
            knob!(ui, p.metres.x, "tile width", 0.5..=20.0, "Metres");
            knob!(ui, p.metres.y, "tile height", 0.5..=20.0, "Metres");
            knob!(ui, p.variant, "variant", 0..=7, "Variants fit each other on every side");
            knob!(ui, p.relief, "relief", 0.0..=2.0, "How strong the bumps are. 1 is natural");
            ui.checkbox(&mut p.far, "far version").on_hover_text("Only broad shapes, for beyond a hundred metres");
            match &mut p.material {
                Material::Masonry(m) => stones(ui, m),
                Material::Plaster(m) => { knob!(ui, m.left, "plaster left", 0.0..=1.0, "How much still holds"); }
                Material::Metal(m) => { knob!(ui, m.rust, "rust", 0.0..=1.0, "A flat stain, not craters"); knob!(ui, m.dents, "dents", 0.0..=1.0, ""); }
                Material::Road(m) => { knob!(ui, m.ruts, "ruts", 0.0..=1.0, "From wheels"); knob!(ui, m.hooves, "hoof prints", 0.0..=1.0, ""); knob!(ui, m.puddles, "puddles", 0.0..=1.0, "In the low places"); knob!(ui, m.stones, "stones", 0.0..=1.0, "Trodden in"); }
                Material::Roof(m) => { knob!(ui, m.age, "age", 0.0..=1.0, "Slipped and missing tiles"); }
                Material::Ice(m) => { knob!(ui, m.clear, "clear", 0.0..=1.0, "Blue, or milky"); knob!(ui, m.snow, "snow", 0.0..=1.0, ""); }
                Material::Bark(m) => { knob!(ui, m.age, "age", 0.0..=1.0, "Deeper furrows"); knob!(ui, m.dead, "dead", 0.0..=1.0, "Grey"); }
                _ => {}
            }
            grown(ui, &mut p.growth);
        }
    }
    size(ui, "texture", s.thing.as_mut().unwrap().texture_size());
    #[cfg(not(target_arch = "wasm32"))]
    knob!(ui, s.copies, "copies", 0..=400, "More of the same behind it, to see what it costs");
}
const OUTLINES: [(&str, Outline); 8] = Outline::READY;
fn shape(ui: &mut egui::Ui, s: &mut Spec) {
    ui.horizontal_wrapped(|ui| {
        if ui.selectable_label(s.rock.carve.is_none(), "Natural").on_hover_text("The rock takes a shape of its own").clicked() {
            s.rock.carve = None;
        }
        for (n, o) in OUTLINES {
            let on = s.rock.carve.as_ref().is_some_and(|c| c.outline == o);
            if ui.selectable_label(on, n).clicked() {
                let c = Carve { outline: o, ..s.rock.carve.clone().unwrap_or_default() };
                s.rock = s.rock.clone().carved(c, s.rock.size);
                s.show_rock = true;
            }
        }
    });
    #[cfg(not(target_arch = "wasm32"))]
    ui.small("Drop a sealed .obj file on the window to use your own shape.");
    let Some(c) = &mut s.rock.carve else { return };
    ui.horizontal(|ui| {
        ui.selectable_value(&mut c.how, How::Cut, "Sawn").on_hover_text("Cut out of a solid block: an exact outline that shows the inside of the stone");
        ui.selectable_value(&mut c.how, How::Broken, "Broken").on_hover_text("The rock lost blocks along its own joints until it came near the outline");
    });
    if c.how == How::Broken {
        knob!(ui, c.strict, "keeps to the shape", 0.0..=1.0, "0 only hints at it");
    } else {
        knob!(ui, c.age, "time since the cut", 0.0..=1.0, "0 today, 1 as old as the rock. Weather, stains and lichen come with age");
        knob!(ui, c.marks, "saw marks", 0.0..=2.0, "Grooves from the blade");
    }
    if matches!(c.outline, Outline::Heart | Outline::Arch | Outline::Star | Outline::Ring | Outline::Lines(_)) {
        knob!(ui, c.puff, "swell", 0.0..=1.0, "0 is a flat slab, 1 a cushion");
    }
}
fn smash(ui: &mut egui::Ui, p: &mut Panel, s: &mut Spec) {
    if cfg!(target_arch = "wasm32") {
        ui.label("Hammer, saw and shatter need the desktop version.");
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for (t, n, h) in [(None, "Look", "Clicks do nothing"), (Some(Tool::Hammer), "Hammer", "Click the rock to knock a piece off. Click pieces to break them again"), (Some(Tool::Saw), "Saw", "Click the rock to saw it in two at that spot, straight away from you"), (Some(Tool::Shatter), "Shatter", "Click a part to break it all up")] {
            ui.selectable_value(&mut p.tool, t, n).on_hover_text(h);
        }
    });
    if p.tool == Some(Tool::Hammer) {
        knob!(ui, p.blow, "size of the blow", 0.05..=0.8, "Width of the piece, as a share of the rock");
    }
    if p.tool == Some(Tool::Shatter) {
        knob!(ui, p.count, "pieces", 2..=30, "About how many");
        knob!(ui, p.force, "force", 0.0..=2.5, "How hard the blow throws them apart. 0 only cracks the rock");
    }
    ui.horizontal(|ui| {
        if ui.add_enabled(!s.hits.is_empty(), egui::Button::new("Undo")).clicked() {
            s.hits.pop();
        }
        if ui.add_enabled(!s.hits.is_empty(), egui::Button::new("Whole again")).clicked() {
            s.hits.clear();
        }
        ui.label(format!("{} hits", s.hits.len()));
    });
    ui.checkbox(&mut s.clay, "plain grey").on_hover_text("Shows the form alone, without the colour of the stone");
}
fn rock(ui: &mut egui::Ui, s: &mut Spec) {
    ui.checkbox(&mut s.show_rock, "show");
    ui.horizontal_wrapped(|ui| {
        for (n, r) in presets() {
            if ui.button(n).clicked() {
                // Another stone keeps the shape you chose.
                let (c, size) = (s.rock.carve.clone(), s.rock.size);
                s.rock = if let Some(c) = c { RockParams { shape: s.rock.shape, ..r.carved(c, size) } } else { r };
                s.show_rock = true;
            }
        }
    });
    knob!(ui, s.sink, "sunk in ground", 0.0..=0.5, "Share of its size below ground");
    knob!(ui, s.debris, "broken pieces", 0..=120, "Pieces of the same rock around it");
    knob!(ui, s.rubble, "rubble", 0..=150, "A family of stones, pebbles to boulders, around its foot");
    ui.checkbox(&mut s.settle, "settle into the ground").on_hover_text("Uses the mask texture to lay this scene's soil on the rock. Raster only");
    if s.settle {
        knob!(ui, s.foot, "soil at the foot", 0.0..=1.0, "How high it climbs");
        knob!(ui, s.top, "soil on top", 0.0..=1.0, "How much lies on flat tops");
        ui.checkbox(&mut s.grain, "fine grain up close").on_hover_text("A small repeating texture for big rocks");
    }
    ui.checkbox(&mut s.packed, "packed textures").on_hover_text("BC7 and BC5, as in a game: a quarter of the memory. Raster only");
    knob!(ui, s.lod, "show level", -1..=5, "Look at one level of detail. -1 switches by distance");
    let r = &mut s.rock;
    seed(ui, &mut r.seed);
    pick(ui, "kind", &mut r.kind, &RockKind::ALL);
    let mut b = r.extent();
    let mut moved = false;
    ui.horizontal(|ui| {
        for (v, n) in [(&mut b.x, "wide "), (&mut b.y, "high "), (&mut b.z, "deep ")] {
            let step = (*v * 0.01).max(0.0005) as f64;
            moved |= ui.add(egui::DragValue::new(v).range(0.005..=30.0).speed(step).max_decimals(3).prefix(n).suffix(" m")).changed();
        }
    });
    if moved && b.min_element() > 0.0 {
        (r.size, r.shape) = (b.max_element(), b / b.max_element());
    }
    ui.horizontal(|ui| {
        if ui.button("Suit this size").on_hover_text("Sets the levers to what a stone of this size went through: pebbles are smooth, outcrops stand in blocks").clicked() {
            *r = r.clone().suit_size();
        }
        if ui.button("Cliff").on_hover_text("A piece of rock wall with a flat back").clicked()
            && let Ok(c) = artifactgen::rock::RockParams::cliff(r.kind, r.extent(), r.seed)
        {
            *r = c;
        }
        ui.checkbox(&mut r.upright, "upright").on_hover_text("Off lets the rock roll until it rests");
    });
    ui.collapsing("Joints and cracks", |ui| {
        knob!(ui, r.stacking, "open joints", 0.0..=1.0, "The rock stands in stacked blocks");
        knob!(ui, r.joint_spacing, "joint spacing", 0.1..=5.0, "Metres between open joints");
        knob!(ui, r.joint_cuts, "joint cuts", 0..=16, "Joints that cut corners off the block");
        knob!(ui, r.joint_order, "joint order", 0.0..=1.0, "High is blocky, low is irregular");
        knob!(ui, r.flaws, "flaws", 0..=60, "Tiny flaws that try to grow into cracks");
        knob!(ui, r.stress, "stress", 0.0..=1.0, "More pull grows longer cracks");
        knob!(ui, r.toughness_variation, "uneven toughness", 0.0..=1.0, "Makes cracks wander");
        knob!(ui, r.crack_bend, "crack bend", 0.0..=1.0, "How hard cracks bend near other cracks");
        knob!(ui, r.crack_width, "crack width", 0.1..=30.0, "Opening in millimetres");
        knob!(ui, r.crack_step, "crack step", 0.0..=1.0, "One side of a crack stands lower than the other");
        knob!(ui, r.veins, "veins", 0.0..=1.0, "Old cracks sealed by minerals");
        knob!(ui, r.face_roughness, "broken-face roughness", 0.0..=1.0, "Roughness of the break itself");
    });
    ui.collapsing("Damage", |ui| {
        knob!(ui, r.ledges, "ledges", 0..=50, "Blocks that fell out and left steps");
        knob!(ui, r.ledge_size, "ledge size", 0.05..=1.0, "Size of those blocks");
        knob!(ui, r.breaks, "broken blocks", 0.0..=1.5, "Blocks of every size that came off along the joints");
        knob!(ui, r.blockiness, "blockiness", 0.0..=1.0, "Smaller blocks lost along the same joints");
        knob!(ui, r.flat_breaks, "flat breaks", 0..=80, "Corners snapped off along clean planes");
        knob!(ui, r.chips, "chips", 0..=60, "Impact scars along edges");
        knob!(ui, r.chip_size, "chip size", 0.05..=1.0, "Size of the scars");
        knob!(ui, r.chip_freshness, "chip freshness", 0.0..=1.0, "1 shows clean rock");
    });
    ui.collapsing("Weather", |ui| {
        knob!(ui, r.weathering, "weathering", 0.0..=1.0, "Time in the weather");
        knob!(ui, r.rounding, "rounding", 0.0..=1.0, "Small softens edges, large makes boulders");
        knob!(ui, r.relief, "relief", 0.0..=1.0, "Lumps between hand size and block size");
        knob!(ui, r.dissolve, "dissolve", 0.0..=1.0, "Rain channels");
        knob!(ui, r.cavernous, "caverns", 0.0..=1.0, "Hollows that eat inwards");
        knob!(ui, r.pitting, "pitting", 0.0..=1.0, "Pits, or bubbles in basalt");
        knob!(ui, r.polish, "polish", 0.0..=1.0, "Water smoothing");
        knob!(ui, r.scratches, "scratches", 0.0..=1.0, "Glacier scratches");
        knob!(ui, r.scratch_depth, "scratch depth", 0.0..=1.0, "How deep they cut");
        knob!(ui, r.scratch_angle, "scratch angle", -1.6..=1.6, "Direction in radians");
    });
    ui.collapsing("Layers and colour", |ui| {
        knob!(ui, r.splits, "open splits", 0.0..=1.0, "Slate sheets parted by frost");
        knob!(ui, r.bedding, "layers", 1.0..=30.0, "Layers per rock height");
        knob!(ui, r.bedding_tilt, "layer tilt", 0.0..=1.6, "Tilt of the layers");
        knob!(ui, r.bedding_visible, "layer colour", 0.0..=1.0, "How much layers differ in colour");
        knob!(ui, r.layer_contrast, "layer hardness", 0.0..=1.0, "Hard layers stand out, soft ones wear back");
        knob!(ui, r.grain, "grain mm", 0.3..=20.0, "Crystal size");
        knob!(ui, r.mineral_contrast, "mineral contrast", 0.0..=1.0, "Colour difference between crystals");
        knob!(ui, r.patches, "broad patches", 0.0..=1.0, "Bleached tops, damp foot, rust in shelter");
        knob!(ui, r.iron_stain, "iron stain", 0.0..=1.0, "Rust");
        knob!(ui, r.brightness, "brightness", 0.4..=1.6, "Reflectance of the rock");
        let mut t = r.tint.to_array();
        ui.horizontal(|ui| {
            ui.color_edit_button_rgb(&mut t);
            ui.label("tint");
        });
        r.tint = Vec3::from(t);
    });
    ui.collapsing("Living things and dirt", |ui| {
        knob!(ui, r.lichen, "lichen", 0.0..=1.0, "Colonies grow from spores");
        knob!(ui, r.lichen_color, "lichen colour", 0.0..=1.0, "0 grey, 1 yellow and orange");
        knob!(ui, r.lichen_scale, "lichen size", 0.0..=1.0, "Size of colonies");
        knob!(ui, r.moss, "moss", 0.0..=1.0, "Grows where water stays");
        ui.checkbox(&mut s.tufts, "moss plants").on_hover_text("Real plants on top of the moss that belongs to the rock");
        knob!(ui, r.moss_thickness, "moss thickness", 0.0..=1.0, "Cushion depth");
        knob!(ui, r.runoff, "rain streaks", 0.0..=1.0, "Dark stains down the rain paths");
        knob!(ui, r.soil, "soil", 0.0..=1.0, "Earth in cracks and splashed at the foot");
        knob!(ui, r.dust, "dust", 0.0..=1.0, "On upward faces");
        knob!(ui, r.wet, "wet", 0.0..=1.0, "Water film");
    });
    ui.collapsing("Quality", |ui| {
        size(ui, "texture", &mut r.texture_size);
        knob!(ui, r.mesh_resolution, "mesh", 60..=320, "Cells along the longest side");
        knob!(ui, r.sim_resolution, "simulation", 48..=224, "Weathering cells per side");
        knob!(ui, r.lods, "LODs", 1..=6, "Levels of detail");
    });
}

fn cover(ui: &mut egui::Ui, s: &mut Spec) {
    ui.checkbox(&mut s.dress, "grows over the rock").on_hover_text("Pick a shape for the rock and it becomes a bush of that shape. Break it to see bare stone");
    ui.horizontal(|ui| {
        ui.label("To the horizon");
        pick(ui, "field", &mut s.field, &[Field::None, Field::Path, Field::Full]);
    });
    ui.horizontal_wrapped(|ui| {
        ui.label("Bed");
        if ui.selectable_label(s.site.bed.is_none(), "everywhere").clicked() {
            s.site.bed = None;
        }
        for (n, o) in OUTLINES.into_iter().take(4) {
            if ui.selectable_label(s.site.bed.as_ref().is_some_and(|b| b.outline == o), n).on_hover_text("Plants root inside this shape and spill over its edge").clicked() {
                s.site.bed = Some(Bed { outline: o, size: s.site.bed.as_ref().map_or(1.2, |b| b.size) });
            }
        }
    });
    if let Some(b) = &mut s.site.bed {
        knob!(ui, b.size, "bed size", 0.2..=5.0, "Longest side in metres");
    }
    let t = &mut s.site;
    seed(ui, &mut t.seed);
    knob!(ui, t.radius, "radius", 0.0..=6.0, "Metres planted in full detail. 0 leaves only the lawn tiles");
    knob!(ui, t.moisture, "moisture", 0.0..=1.0, "Plants compete by what they like");
    knob!(ui, t.shade, "shade", 0.0..=1.0, "Plants compete by what they like");
    knob!(ui, t.trample, "footfall", 0.0..=1.0, "Wears a path bare");
    knob!(ui, t.gaps, "gaps", -1.0..=1.0, "Bare share between plants");
    ui.horizontal_wrapped(|ui| {
        ui.label("Add");
        for k in Species::ALL {
            if ui.small_button(format!("{k:?}")).clicked() {
                let plant = CoverParams { species: k, ..default() };
                s.cover.push(Layer { plant, amount: 0.6 });
            }
        }
    });
    let mut gone = None;
    for (i, l) in s.cover.iter_mut().enumerate() {
        egui::CollapsingHeader::new(format!("{}. {:?}", i + 1, l.plant.species)).id_salt(("layer", i)).show(ui, |ui| {
            knob!(ui, l.amount, "amount", 0.0..=1.0, "Share of the ground it tries to take");
            let c = &mut l.plant;
            seed(ui, &mut c.seed);
            knob!(ui, c.density, "density", 0.1..=4.0, "Shoots per plant");
            knob!(ui, c.height, "height", 0.3..=3.0, "Against natural height");
            knob!(ui, c.width, "leaf size", 0.3..=2.5, "Against natural size");
            knob!(ui, c.vigor, "vigor", 0.2..=2.0, "Chlorophyll: deeper green");
            knob!(ui, c.dryness, "dryness", 0.0..=1.0, "Dead and drying leaves");
            knob!(ui, c.damage, "damage", 0.0..=1.0, "Bites, spots, creases");
            knob!(ui, c.droop, "droop", 0.0..=2.5, "How far leaves hang");
            knob!(ui, c.flowers, "flowers", 0.0..=3.0, "Flower heads");
            knob!(ui, c.wax, "wax", 0.0..=1.0, "Shinier leaves");
            knob!(ui, c.redness, "red pigment", 0.0..=1.0, "Cold or stress");
            knob!(ui, c.variants, "variants", 1..=12, "Different individuals");
            ui.checkbox(&mut c.varied, "every leaf different").on_hover_text("Four times the leaves, four times the texture memory");
            if matches!(c.species, Species::Lawn | Species::Meadow | Species::DryGrass | Species::Fescue | Species::RoughGrass) {
                knob!(ui, c.rust, "rust", 0.0..=1.0, "Dead blades go pink-tan, as in a wet winter");
                knob!(ui, c.bloom, "bloom", 0.0..=1.0, "Blue-grey wax on living blades");
                knob!(ui, c.dew, "dew", 0.0..=1.0, "Beads of water");
            }
            if c.species == Species::LeafLitter {
                let trees: Vec<Option<Tree>> = std::iter::once(None).chain(Tree::ALL.map(Some)).collect();
                pick(ui, ("tree", i), &mut c.tree, &trees);
            }
            if c.species == Species::Gravel {
                pick(ui, ("gravel", i), &mut c.stone, &RockKind::ALL);
            }
            if c.species == Species::Mushroom {
                pick(ui, ("fungus", i), &mut c.fungus, &Fungus::ALL);
                let caps: Vec<Option<Cap>> = std::iter::once(None).chain(Cap::ALL.map(Some)).collect();
                pick(ui, ("cap", i), &mut c.cap, &caps);
            }
            if c.species == Species::Cones {
                pick(ui, ("cone", i), &mut c.cone, &Cone::ALL);
                knob!(ui, c.open, "open", 0.0..=1.0, "Cones shut in the wet and open as they dry");
            }
            if ui.button("Remove").clicked() {
                gone = Some(i);
            }
        });
    }
    if let Some(i) = gone {
        s.cover.remove(i);
    }
}

/// One download with everything in it.
#[cfg(target_arch = "wasm32")]
fn export(f: &Forge, name: &str) -> std::io::Result<String> {
    use artifactgen::export::{GlbMaterial, GlbNode, glb_bytes};
    let m = f.made();
    let (mut mats, mut nodes) = (vec![], vec![]);
    if let Some((_, r)) = &m.rock {
        nodes.push(GlbNode { name: "rock".into(), mesh: &r.lods[0].mesh, material: mats.len(), at: Vec3::ZERO });
        mats.push(GlbMaterial { name: "rock".into(), tex: &r.lods[0].tex, double_sided: false });
    }
    for (i, (p, c)) in m.cover.iter().enumerate() {
        let n = format!("{:?}", p.species).to_lowercase();
        for (k, v) in c.variants.iter().enumerate() {
            nodes.push(GlbNode { name: format!("{n}_{k}"), mesh: &v[0], material: mats.len(), at: Vec3::new(1.0 + k as f32 * 0.4, 0.0, i as f32 * 0.5) });
        }
        mats.push(GlbMaterial { name: n, tex: &c.tex, double_sided: true });
    }
    if let Some((_, b)) = &m.thing {
        for p in &b.parts {
            let Some(l) = p.levels.iter().find(|l| !l.mesh.idx.is_empty()).filter(|_| p.name != "far") else { continue };
            nodes.push(GlbNode { name: p.name.clone(), mesh: &l.mesh, material: mats.len(), at: p.at });
            mats.push(GlbMaterial { name: p.name.clone(), tex: &b.tex[l.tex], double_sided: p.leafy });
        }
    }
    if let Some((_, g)) = &m.ground {
        nodes.push(GlbNode { name: "ground".into(), mesh: &g.mesh, material: mats.len(), at: Vec3::ZERO });
        mats.push(GlbMaterial { name: "ground".into(), tex: &g.tex, double_sided: false });
    }
    crate::web::save(&format!("{name}.glb"), &glb_bytes(&mats, &nodes)?);
    Ok("Your browser has the file".into())
}
#[cfg(not(target_arch = "wasm32"))]
fn export(f: &Forge, name: &str) -> std::io::Result<String> {
    let dir = PathBuf::from("exports").join(name);
    std::fs::create_dir_all(&dir)?;
    let m = f.made();
    if let Some((_, r)) = &m.rock {
        for (i, l) in r.lods.iter().enumerate() {
            write_glb(&dir.join(format!("rock_lod{i}.glb")), &[GlbPart { mesh: &l.mesh, tex: &l.tex, double_sided: false }])?;
        }
    }
    for (i, (p, c)) in m.cover.iter().enumerate() {
        for (k, v) in c.variants.iter().enumerate() {
            write_glb(&dir.join(format!("{}_{:?}_{k}.glb", i + 1, p.species).to_lowercase()), &[GlbPart { mesh: &v[0], tex: &c.tex, double_sided: true }])?;
        }
    }
    if let Some((_, b)) = &m.thing {
        std::fs::write(dir.join("thing.glb"), artifactgen::thing::to_glb(b, false)?)?;
    }
    if let Some((_, g)) = &m.ground {
        write_glb(&dir.join("ground.glb"), &[GlbPart { mesh: &g.mesh, tex: &g.tex, double_sided: false }])?;
    }
    Ok(format!("Exported to {}", dir.display()))
}

fn orbit(mut p: ResMut<Panel>, cur: Option<ResMut<Current>>, keys: Res<ButtonInput<KeyCode>>, mouse: Res<ButtonInput<MouseButton>>, drag: Res<AccumulatedMouseMotion>, wheel: Res<AccumulatedMouseScroll>) {
    if keys.just_pressed(KeyCode::KeyH) && !p.keys {
        p.open = !p.open;
        p.mouse = false;
    }
    let Some(mut cur) = cur else { return };
    if p.mouse {
        return;
    }
    let mut c = cur.0.cam.clone();
    // Trees and walls need more room than a rock.
    let (far, high) = if cur.0.thing.is_some() { (120.0, 12.0) } else { (30.0, 4.0) };
    let d = drag.delta;
    if mouse.pressed(MouseButton::Left) {
        c.yaw = (c.yaw - d.x * 0.25).rem_euclid(360.0);
        c.pitch = (c.pitch + d.y * 0.25).clamp(-5.0, 88.0);
    }
    if mouse.pressed(MouseButton::Right) {
        let y = c.yaw.to_radians();
        let k = c.dist * 0.0012;
        c.target[0] -= y.cos() * d.x * k;
        c.target[2] += y.sin() * d.x * k;
        c.target[1] = (c.target[1] + d.y * k).clamp(0.0, high);
    }
    let step = wheel.delta.y * match wheel.unit { bevy::input::mouse::MouseScrollUnit::Line => 0.1, bevy::input::mouse::MouseScrollUnit::Pixel => 0.004 };
    c.dist = (c.dist * (-step).exp()).clamp(0.08, far);
    if c != cur.0.cam {
        cur.0.cam = c;
    }
}

/// A click with a tool in hand. Dragging still turns the camera.
#[allow(clippy::too_many_arguments)]
fn hammer(mut p: ResMut<Panel>, cur: Option<ResMut<Current>>, forge: Res<Forge>, mouse: Res<ButtonInput<MouseButton>>, drag: Res<AccumulatedMouseMotion>, win: Query<&Window>, cam: Single<(&Camera, &GlobalTransform), With<crate::stage::MainCam>>, mut draw: Gizmos, (mut robot, time): (Option<ResMut<Robot>>, Res<Time>)) {
    if robot.is_some() {
        (p.tool, p.moved, p.mouse) = (Some(Tool::Hammer), 0.0, false);
    }
    let (Some(mut cur), Some(tool)) = (cur, p.tool) else { return };
    if mouse.just_pressed(MouseButton::Left) {
        p.moved = if p.mouse { 1e3 } else { 0.0 };
    }
    p.moved += drag.delta.length();
    if p.mouse || mouse.pressed(MouseButton::Right) {
        return;
    }
    let fake = robot.as_mut().and_then(|r| r.next(time.delta_secs(), forge.shown(&cur.0)));
    let Some(at) = fake.or_else(|| win.iter().next().and_then(|w| w.cursor_position())) else { return };
    let Ok(ray) = cam.0.viewport_to_world(cam.1, at) else { return };
    // Wait for the last hit to show, or this one would land on parts nobody has seen.
    let shown = forge.shown(&cur.0);
    let Some((part, at, n)) = aim(ray, &forge.targets()) else { return };
    let size = p.blow * cur.0.rock.size;
    let color = if shown { Color::srgb(1.0, 0.55, 0.1) } else { Color::srgb(0.5, 0.5, 0.5) };
    let flat = Quat::from_rotation_arc(Vec3::Z, n);
    let side = cam.1.right().as_vec3();
    match tool {
        Tool::Hammer => { draw.circle(Isometry3d::new(at + n * 0.004, flat), size * 0.5, color); }
        Tool::Saw => { let up = cam.1.up().as_vec3() * cur.0.rock.size; draw.line(at + up, at - up, color); }
        Tool::Shatter => { draw.circle(Isometry3d::new(at + n * 0.004, flat), 0.03 * cur.0.rock.size, color); }
    }
    if (mouse.just_released(MouseButton::Left) || fake.is_some()) && p.moved < 6.0 && shown {
        let seed = cur.0.hits.len() as u32 * 31 + 7;
        let dir = if tool == Tool::Saw { side } else { *ray.direction };
        // A rock four times the size needs twice the speed to fall as wide.
        let speed = 3.0 * p.force * cur.0.rock.size.sqrt();
        cur.0.hits.push(Hit { tool, part, at, dir, size, count: p.count, speed, seed });
        if let Some(r) = &mut robot {
            r.asked = Some(bevy::platform::time::Instant::now());
        }
    }
}
/// A sealed .obj file becomes the outline.
fn drop_file(mut files: MessageReader<bevy::window::FileDragAndDrop>, cur: Option<ResMut<Current>>, mut p: ResMut<Panel>) {
    let Some(mut cur) = cur else { return };
    for f in files.read() {
        let bevy::window::FileDragAndDrop::DroppedFile { path_buf, .. } = f else { continue };
        match std::fs::read_to_string(path_buf).map_err(|e| e.to_string()).and_then(|t| read_obj(&t)).and_then(|o| o.check().map(|_| o).map_err(str::to_string)) {
            Ok(o) => {
                let c = Carve { outline: o, ..cur.0.rock.carve.clone().unwrap_or_default() };
                cur.0.rock = cur.0.rock.clone().carved(c, cur.0.rock.size);
                cur.0.hits.clear();
                p.note = format!("Shape from {}", path_buf.display());
            }
            Err(e) => p.note = format!("{}: {e}", path_buf.display()),
        }
    }
}
fn read_obj(t: &str) -> Result<Outline, String> {
    artifactgen::export::read_obj(t).map(|(pos, idx)| Outline::Mesh { pos, idx })
}

/// Clicks by itself, for `--clicks`: same path as a hand, without touching the real mouse.
#[derive(Resource)]
pub struct Robot {
    pub at: Vec<Vec2>,
    pub wait: f32,
    pub asked: Option<bevy::platform::time::Instant>,
}
impl Robot {
    fn next(&mut self, dt: f32, shown: bool) -> Option<Vec2> {
        if !shown {
            return None;
        }
        if let Some(t) = self.asked.take() {
            println!("click to picture: {:.1} s", t.elapsed().as_secs_f32());
        }
        self.wait -= dt;
        if self.wait > 0.0 || self.at.is_empty() {
            return None;
        }
        self.wait = 1.5;
        Some(self.at.remove(0))
    }
}
