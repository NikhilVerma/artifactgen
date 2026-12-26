//! artifactgen: rocks, soil, plants, walls, timber and trees as GLB files.
use artifactgen::cover::*;
use artifactgen::export::*;
use artifactgen::glam::Vec3;
use artifactgen::MeshData;
use artifactgen::rock::*;
use artifactgen::skin::{SheetParams, WeatherParams, weather};
use artifactgen::thing::{Thing, materials, to_glb};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use std::path::PathBuf;

const HELP: &str = "artifactgen: rocks, soil, plants, walls, timber and trees from code, as GLB files

  artifactgen rock [KIND] [--size X,Y,Z] [--preset NAME]
  artifactgen plant SPECIES [--variants N]
  artifactgen ground
  artifactgen build NAME        a wall, beam, roof edge, tree, hedge, reeds, cliff, road...
  artifactgen dress FILE.obj --material NAME
                                puts stone, bark, plaster... on a mesh of yours. Its shape stays as it is
  artifactgen list              every name you can use (--json for tools)
  artifactgen knobs WHAT        every setting of rock, plant, ground or a NAME, with its default

Options:
  --seed N        another seed is another individual (default 1)
  --out FILE      where to write (default: named after what it is)
  --texture N     texture side in pixels, for everything but plants
  --lods          also write the lighter levels, named _LOD0, _LOD1 and so on
  --set KEY=VAL   change any setting; repeat it for more. Dots go deeper: wall.broken=0.4
  --spread        put plant variants side by side instead of on one spot

Sizes are metres: width, height, depth. Y is up, as GLB asks.

  artifactgen rock granite --size 1.2,0.8,1 --seed 7 --set moss=0.6 --out boulder.glb
  artifactgen rock --preset \"River cobble\"
  artifactgen plant clover --variants 4 --set flowers=1
  artifactgen build \"Ruined wall\" --size 4,2.5,0.6 --set wall.growth.moss=0.8 --lods
  artifactgen build oak --size 9,12,9 --seed 4
  artifactgen dress tower.obj --material \"Limestone blocks\" --set growth.moss=0.7
";

type Res<T> = Result<T, String>;
struct Args {
    words: Vec<String>,
    flags: Vec<(String, String)>,
}
impl Args {
    fn read(all: impl Iterator<Item = String>) -> Res<Args> {
        let (mut words, mut flags) = (vec![], vec![]);
        let mut all = all.peekable();
        while let Some(a) = all.next() {
            let Some(f) = a.strip_prefix("--") else {
                words.push(a);
                continue;
            };
            match f {
                "lods" | "spread" | "json" | "help" => flags.push((f.into(), String::new())),
                "size" | "preset" | "variants" | "seed" | "out" | "texture" | "set" | "material" => flags.push((f.into(), all.next().ok_or(format!("--{f} needs a value"))?)),
                _ => return Err(format!("unknown option --{f}. Try: artifactgen --help")),
            }
        }
        Ok(Args { words, flags })
    }
    fn get(&self, k: &str) -> Option<&str> {
        self.flags.iter().rev().find(|f| f.0 == k).map(|f| f.1.as_str())
    }
    fn has(&self, k: &str) -> bool {
        self.get(k).is_some()
    }
    fn num<T: std::str::FromStr>(&self, k: &str) -> Res<Option<T>> {
        self.get(k).map(|v| v.parse().map_err(|_| format!("--{k}: '{v}' is not a number that fits"))).transpose()
    }
}
fn flat(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase()
}
/// Finds a name whatever its case and spaces.
fn find<T: Clone>(what: &str, name: &str, all: &[(String, T)]) -> Res<T> {
    all.iter().find(|a| flat(&a.0) == flat(name)).map(|a| a.1.clone()).ok_or_else(|| format!("no {what} called '{name}'. There are: {}", all.iter().map(|a| a.0.as_str()).collect::<Vec<_>>().join(", ")))
}
fn kinds() -> Vec<(String, RockKind)> {
    RockKind::ALL.iter().map(|k| (format!("{k:?}"), *k)).collect()
}
fn species() -> Vec<(String, Species)> {
    Species::ALL.iter().map(|k| (format!("{k:?}"), *k)).collect()
}
/// Applies every --set through JSON, so new settings work here without new code.
fn tune<T: Serialize + DeserializeOwned>(p: T, a: &Args) -> Res<T> {
    let mut v = serde_json::to_value(&p).map_err(|e| e.to_string())?;
    for (_, s) in a.flags.iter().filter(|f| f.0 == "set") {
        let (k, x) = s.split_once('=').ok_or(format!("--set {s}: write it as key=value"))?;
        let mut at = &mut v;
        for step in k.split('.') {
            // A list, such as a size, counts from 0.
            if let Some(i) = step.parse::<usize>().ok().filter(|_| at.is_array()) {
                at = at.get_mut(i).ok_or(format!("--set {s}: the list is shorter than that"))?;
                continue;
            }
            let Some(o) = at.as_object_mut() else { return Err(format!("--set {s}: there is nothing below that setting")) };
            if !o.contains_key(step) {
                return Err(format!("no setting called '{step}'. There are: {}", o.keys().cloned().collect::<Vec<_>>().join(", ")));
            }
            at = o.get_mut(step).unwrap();
        }
        *at = serde_json::from_str(x).unwrap_or_else(|_| json!(x));
    }
    serde_json::from_value(v).map_err(|e| format!("a setting does not fit: {e}"))
}
fn texture(a: &Args, max: u32) -> Res<Option<u32>> {
    let t = a.num::<u32>("texture")?;
    match t {
        Some(n) if !n.is_power_of_two() || !(128..=max).contains(&n) => Err(format!("--texture {n}: use a power of two from 128 to {max}")),
        t => Ok(t),
    }
}
fn write(a: &Args, name: &str, m: &GlbMaterial, nodes: &[GlbNode]) -> Res<()> {
    let out = PathBuf::from(a.get("out").map_or(format!("{name}.glb"), |s| s.to_string()));
    let b = glb_bytes(std::slice::from_ref(m), nodes).map_err(|e| e.to_string())?;
    if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(&out, &b).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{}: {} objects, {} triangles in the first, {:.1} MB", out.display(), nodes.len(), nodes[0].mesh.tris(), b.len() as f32 / 1e6);
    Ok(())
}
fn rock(a: &Args) -> Res<()> {
    let seed = a.num("seed")?;
    let mut p = if let Some(n) = a.get("preset") {
        let mut p = find("preset", n, &presets().into_iter().map(|(n, p)| (n.to_string(), p)).collect::<Vec<_>>())?;
        p.seed = seed.unwrap_or(p.seed);
        if a.has("size") { p.in_box(size(a)?).map_err(|e| e.to_string())? } else { p }
    } else {
        let kind = find("rock", a.words.get(1).map_or("granite", |s| s), &kinds())?;
        RockParams::fit(kind, if a.has("size") { size(a)? } else { Vec3::new(1.2, 0.8, 1.0) }, seed.unwrap_or(1)).map_err(|e| e.to_string())?
    };
    p.texture_size = texture(a, 8192)?.unwrap_or(p.texture_size);
    let p = tune(p, a)?;
    p.check().map_err(|e| e.to_string())?;
    let r = generate(&p).map_err(|e| e.to_string())?;
    let name = format!("{:?}_{}", p.kind, p.seed).to_lowercase();
    if a.has("lods") {
        // Each level of a rock has its own texture.
        let mats: Vec<_> = r.lods.iter().enumerate().map(|(i, l)| GlbMaterial { name: format!("{name}_LOD{i}"), tex: &l.tex, double_sided: false }).collect();
        let nodes: Vec<_> = r.lods.iter().enumerate().map(|(i, l)| GlbNode { name: format!("{name}_LOD{i}"), mesh: &l.mesh, material: i, at: Vec3::ZERO }).collect();
        let b = glb_bytes(&mats, &nodes).map_err(|e| e.to_string())?;
        let out = PathBuf::from(a.get("out").map_or(format!("{name}.glb"), |s| s.to_string()));
        std::fs::write(&out, &b).map_err(|e| format!("{}: {e}", out.display()))?;
        println!("{}: {} levels, {:.1} MB", out.display(), nodes.len(), b.len() as f32 / 1e6);
        return Ok(());
    }
    let l = &r.lods[0];
    write(a, &name, &GlbMaterial { name: name.clone(), tex: &l.tex, double_sided: false }, &[GlbNode { name: name.clone(), mesh: &l.mesh, material: 0, at: Vec3::ZERO }])
}
fn size(a: &Args) -> Res<Vec3> {
    let s = a.get("size").unwrap();
    let v: Vec<f32> = s.split([',', 'x']).filter_map(|v| v.trim().parse().ok()).collect();
    match v[..] {
        [x, y, z] => Ok(Vec3::new(x, y, z)),
        _ => Err(format!("--size {s}: give width,height,depth in metres, like 1.2,0.8,1")),
    }
}
fn plant(a: &Args) -> Res<()> {
    let s = find("plant", a.words.get(1).ok_or("which plant? Try: artifactgen list")?, &species())?;
    if a.has("texture") {
        return Err("plants have a fixed texture size of 2048. Use --set varied=true for four times as much".into());
    }
    let variants = a.num("variants")?.unwrap_or(1u32);
    if !(1..=64).contains(&variants) {
        return Err("--variants: from 1 to 64".into());
    }
    let p = tune(CoverParams { species: s, seed: a.num("seed")?.unwrap_or(1), variants, ..Default::default() }, a)?;
    let c = generate_cover(&p);
    let name = format!("{s:?}_{}", p.seed).to_lowercase();
    // Plants stand side by side on request, or all on one spot, as game engines like it.
    let step = if a.has("spread") { c.variants.iter().map(|v| { let (l, h) = v[0].bounds(); (h.x - l.x).max(h.z - l.z) }).fold(0.0, f32::max) * 1.1 } else { 0.0 };
    let mut nodes = vec![];
    for (i, v) in c.variants.iter().enumerate() {
        for (k, m) in v.iter().enumerate().take(if a.has("lods") { LEVELS } else { 1 }).filter(|m| !m.1.idx.is_empty()) {
            let tail = if a.has("lods") { format!("_LOD{k}") } else { String::new() };
            nodes.push(GlbNode { name: format!("{name}_{i}{tail}"), mesh: m, material: 0, at: Vec3::X * step * i as f32 });
        }
    }
    write(a, &name, &GlbMaterial { name: name.clone(), tex: &c.tex, double_sided: true }, &nodes)
}
fn soil(a: &Args) -> Res<()> {
    let d = GroundParams { texture_size: 2048, ..Default::default() };
    let p = tune(GroundParams { seed: a.num("seed")?.unwrap_or(1), texture_size: texture(a, 8192)?.unwrap_or(d.texture_size), ..d }, a)?;
    let g = generate_ground(&p);
    let name = format!("ground_{}", p.seed);
    let mut nodes = vec![GlbNode { name: name.clone(), mesh: &g.mesh, material: 0, at: Vec3::ZERO }];
    if a.has("lods") {
        nodes[0].name += "_LOD0";
        nodes.push(GlbNode { name: format!("{name}_LOD1"), mesh: &g.mesh_far, material: 0, at: Vec3::ZERO });
    }
    write(a, &name, &GlbMaterial { name: name.clone(), tex: &g.tex, double_sided: false }, &nodes)
}
fn save(a: &Args, name: &str, b: &[u8], note: &str) -> Res<()> {
    let out = PathBuf::from(a.get("out").map_or(format!("{name}.glb"), |s| s.to_string()));
    if let Some(d) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    std::fs::write(&out, b).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("{}: {note}, {:.1} MB", out.display(), b.len() as f32 / 1e6);
    Ok(())
}
fn things() -> Vec<(String, Thing)> {
    let mut v: Vec<(String, Thing)> = Thing::ready().into_iter().map(|(n, t)| (n.into(), t)).collect();
    // Every material is also there as a flat tile.
    for (n, m) in materials() {
        if !v.iter().any(|t| flat(&t.0) == flat(n)) {
            v.push((n.into(), Thing::Surface(SheetParams { material: m, ..Default::default() })));
        }
    }
    v
}
/// The settings of a thing without the word that says what it is, so --set needs no extra step.
fn tune_thing(t: Thing, a: &Args) -> Res<Thing> {
    let v = serde_json::to_value(&t).map_err(|e| e.to_string())?;
    let (k, inner) = v.as_object().unwrap().iter().next().unwrap();
    let inner: Value = tune(inner.clone(), a)?;
    serde_json::from_value(json!({ k.as_str(): inner })).map_err(|e| format!("a setting does not fit: {e}"))
}
fn build(a: &Args) -> Res<()> {
    let name = a.words[1..].join(" ");
    if name.is_empty() {
        return Err("build what? Try: artifactgen list".into());
    }
    let mut t = find("thing", &name, &things())?;
    if let Some(s) = a.num("seed")? { *t.seed() = s }
    if let Some(n) = texture(a, 4096)? { *t.texture_size() = n }
    if a.has("size") {
        let s = size(a)?;
        if !(s.min_element() >= 0.01 && s.max_element() <= 100.0) {
            return Err("--size: every side must be from 0.01 to 100 metres".into());
        }
        t.resize(s);
    }
    let mut t = tune_thing(t, a)?;
    let b = t.bake();
    if b.parts.is_empty() {
        return Err("nothing was left to write with these settings".into());
    }
    let tris: usize = b.parts.iter().filter_map(|p| p.levels.iter().find(|l| !l.mesh.idx.is_empty())).map(|l| l.mesh.tris()).sum();
    let g = to_glb(&b, a.has("lods")).map_err(|e| e.to_string())?;
    save(a, &format!("{}_{}", name.to_lowercase().replace(' ', "_"), t.seed()), &g, &format!("{} parts, {tris} triangles in the finest level", b.parts.len()))
}
fn dress(a: &Args) -> Res<()> {
    let file = a.words.get(1).ok_or("dress what? Give it an .obj file")?;
    let text = std::fs::read_to_string(file).map_err(|e| format!("{file}: {e}"))?;
    let (pos, idx) = read_obj(&text).map_err(|e| format!("{file}: {e}"))?;
    let all: Vec<_> = materials().into_iter().map(|(n, m)| (n.to_string(), m)).collect();
    let d = WeatherParams::default();
    let p = tune(WeatherParams { material: find("material", a.get("material").ok_or("say which: --material NAME. Try: artifactgen list")?, &all)?, seed: a.num("seed")?.unwrap_or(1), texture_size: texture(a, 8192)?.unwrap_or(d.texture_size), ..d }, a)?;
    let w = weather(&MeshData { pos, idx, ..Default::default() }, &p).map_err(|e| e.to_string())?;
    let name = PathBuf::from(file).file_stem().map_or("dressed".into(), |s| s.to_string_lossy().to_string());
    let g = glb_bytes(&[GlbMaterial { name: name.clone(), tex: &w.tex, double_sided: false }], &[GlbNode { name: name.clone(), mesh: &w.mesh, material: 0, at: Vec3::ZERO }]).map_err(|e| e.to_string())?;
    save(a, &format!("{name}_dressed"), &g, &format!("{} triangles, {:.1} mm a texel", w.mesh.tris(), w.texel_mm))
}
fn list(a: &Args) {
    let names = |v: Vec<String>| v;
    let (k, s, p) = (names(kinds().into_iter().map(|k| k.0).collect()), names(species().into_iter().map(|k| k.0).collect()), names(presets().iter().map(|p| p.0.to_string()).collect()));
    let t: Vec<String> = things().into_iter().map(|t| t.0).collect();
    let m: Vec<&str> = materials().iter().map(|m| m.0).collect();
    if a.has("json") {
        println!("{}", json!({"rocks": k, "plants": s, "presets": p, "things": t, "materials": m}));
    } else {
        println!("Rocks:     {}\nPlants:    {}\nPresets:   {}\nBuild:     {}\nMaterials: {}", k.join(", "), s.join(", "), p.join(" | "), t.join(", "), m.join(", "));
    }
}
fn knobs(a: &Args) -> Res<()> {
    let v: Value = match a.words.get(1).map(|s| s.as_str()) {
        Some("rock") => json!(RockParams::default()),
        Some("plant") => json!(CoverParams::default()),
        Some("ground") => json!(GroundParams::default()),
        Some("dress") => json!(WeatherParams::default()),
        Some(_) => json!(find("thing", &a.words[1..].join(" "), &things())?).as_object().unwrap().values().next().unwrap().clone(),
        None => return Err("say which: artifactgen knobs rock, plant, ground, dress or a name from the list".into()),
    };
    println!("{}", serde_json::to_string_pretty(&v).unwrap());
    Ok(())
}
fn main() {
    let r = Args::read(std::env::args().skip(1)).and_then(|a| {
        if a.has("help") {
            print!("{HELP}");
            return Ok(());
        }
        match a.words.first().map(|s| s.as_str()) {
            Some("rock") => rock(&a),
            Some("plant") => plant(&a),
            Some("ground") => soil(&a),
            Some("build") => build(&a),
            Some("dress") => dress(&a),
            Some("list") => { list(&a); Ok(()) }
            Some("knobs") => knobs(&a),
            None | Some("help") => { print!("{HELP}"); Ok(()) }
            Some(x) => Err(format!("do not know '{x}'. Try: artifactgen --help")),
        }
    });
    if let Err(e) = r {
        eprintln!("artifactgen: {e}");
        std::process::exit(1);
    }
}
