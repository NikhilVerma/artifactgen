//! Rocks as files: a bake cache, and a plain format for games with their own renderer.
//!
//! Layout, little endian: the 8 bytes `AGROCK1\0`, a u32 with the length of the list, the list (JSON), then the data.
//! For each level: colour, normal, occlusion+roughness and mask (every mip, largest first), then for each vertex twelve f32
//! (position, normal, uv, tangent), then u32 indices. The list gives every size and format.
use super::{BakedLod, RockAsset, RockError, RockParams, generate};
use crate::mesh::*;
use glam::{Vec2, Vec3, Vec4};
use serde_json::{Value, json};
use std::io::{Error, ErrorKind, Result};
use std::path::Path;

const MAGIC: &[u8; 8] = b"AGROCK1\0";
fn bad(s: &str) -> Error {
    Error::new(ErrorKind::InvalidData, format!("not a usable rock file: {s}"))
}
impl RockAsset {
    pub fn to_bytes(&self) -> Vec<u8> {
        let tex = |t: &Tex| json!({"width": t.size, "height": t.height, "srgb": t.srgb, "format": t.format, "mips": t.mips.iter().map(|m| m.len()).collect::<Vec<_>>()});
        let lods: Vec<Value> = self
            .lods
            .iter()
            .map(|l| json!({"vertices": l.mesh.pos.len(), "indices": l.mesh.idx.len(), "texel_mm": l.texel_mm, "uv_metres": l.uv_metres, "textures": [tex(&l.tex.albedo), tex(&l.tex.normal), tex(&l.tex.orm), tex(&l.mask)]}))
            .collect();
        let list = serde_json::to_vec(&json!({"params": self.params, "cracks": self.cracks, "at": self.at, "fresh": self.fresh, "stretch": self.stretch, "moss_spots": self.moss_spots, "lods": lods})).unwrap();
        let mut o = MAGIC.to_vec();
        o.extend((list.len() as u32).to_le_bytes());
        o.extend(list);
        for l in &self.lods {
            for t in [&l.tex.albedo, &l.tex.normal, &l.tex.orm, &l.mask] {
                t.mips.iter().for_each(|m| o.extend_from_slice(m));
            }
            let m = &l.mesh;
            for i in 0..m.pos.len() {
                for v in m.pos[i].to_array().into_iter().chain(m.nrm[i].to_array()).chain(m.uv[i].to_array()).chain(m.tan[i].to_array()) {
                    o.extend(v.to_le_bytes());
                }
            }
            m.idx.iter().for_each(|i| o.extend(i.to_le_bytes()));
        }
        o
    }
    pub fn from_bytes(b: &[u8]) -> Result<RockAsset> {
        if b.len() < 12 || &b[..8] != MAGIC {
            return Err(bad("wrong start"));
        }
        let mut rest = &b[12..];
        let mut take = |n: usize| -> Result<&[u8]> {
            let (a, z) = rest.split_at_checked(n).ok_or_else(|| bad("cut short"))?;
            rest = z;
            Ok(a)
        };
        let list: Value = serde_json::from_slice(take(u32::from_le_bytes(b[8..12].try_into().unwrap()) as usize)?)?;
        let num = |v: &Value| v.as_u64().filter(|n| *n < 1 << 31).map(|n| n as usize).ok_or_else(|| bad("number"));
        let get = |v: &Value| v.as_f64().map(|v| v as f32).ok_or_else(|| bad("number"));
        let mut lods = vec![];
        for l in list["lods"].as_array().ok_or_else(|| bad("no levels"))? {
            let mut t = vec![];
            for d in l["textures"].as_array().filter(|t| t.len() == 4).ok_or_else(|| bad("textures"))? {
                let format: TexFormat = serde_json::from_value(d["format"].clone())?;
                let (size, height) = (num(&d["width"])?, num(&d["height"])?);
                let (mut w, mut h, mut mips) = (size, height, vec![]);
                for m in d["mips"].as_array().ok_or_else(|| bad("mips"))? {
                    let need = if format == TexFormat::Rgba8 { w * h * 4 } else { w.div_ceil(4) * h.div_ceil(4) * 16 };
                    if num(m)? != need {
                        return Err(bad("mip size"));
                    }
                    mips.push(take(need)?.to_vec());
                    (w, h) = ((w / 2).max(1), (h / 2).max(1));
                }
                t.push(Tex { size: size as u32, height: height as u32, srgb: d["srgb"] == true, format, mips });
            }
            let [albedo, normal, orm, mask]: [Tex; 4] = t.try_into().map_err(|_| bad("textures"))?;
            let (n, k) = (num(&l["vertices"])?, num(&l["indices"])?);
            let mut mesh = MeshData::default();
            for v in take(n * 48)?.chunks_exact(48) {
                let f: [f32; 12] = std::array::from_fn(|i| f32::from_le_bytes(v[i * 4..][..4].try_into().unwrap()));
                mesh.pos.push(Vec3::new(f[0], f[1], f[2]));
                mesh.nrm.push(Vec3::new(f[3], f[4], f[5]));
                mesh.uv.push(Vec2::new(f[6], f[7]));
                mesh.tan.push(Vec4::new(f[8], f[9], f[10], f[11]));
            }
            mesh.idx = take(k * 4)?.chunks_exact(4).map(|v| u32::from_le_bytes(v.try_into().unwrap())).collect();
            if k % 3 != 0 || mesh.idx.iter().any(|i| *i as usize >= n) {
                return Err(bad("indices"));
            }
            lods.push(BakedLod { mesh, tex: PbrTextures { albedo, normal, orm }, mask, texel_mm: get(&l["texel_mm"])?, uv_metres: get(&l["uv_metres"])? });
        }
        if lods.is_empty() {
            return Err(bad("no levels"));
        }
        Ok(RockAsset { params: serde_json::from_value(list["params"].clone())?, lods, fresh: serde_json::from_value(list["fresh"].clone()).unwrap_or_default(), at: serde_json::from_value(list["at"].clone()).unwrap_or(Vec3::ZERO), moss_spots: serde_json::from_value(list["moss_spots"].clone())?, cracks: num(&list["cracks"])?, stretch: serde_json::from_value(list["stretch"].clone())?, sim_ms: 0.0, bake_ms: 0.0 })
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        // A crash or a second game must never leave half a file under the real name.
        static TURN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let part = path.with_extension(format!("{}-{}.part", std::process::id(), TURN.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
        std::fs::write(&part, self.to_bytes())?;
        std::fs::rename(&part, path).inspect_err(|_| drop(std::fs::remove_file(&part)))
    }
    pub fn load(path: &Path) -> Result<RockAsset> {
        Self::from_bytes(&std::fs::read(path)?)
    }
}
/// Loads the rock from `dir`, or bakes it, packs its textures for the GPU and keeps it there for the next start.
/// New settings or a new version of the generator bake again. Old files stay until you empty the folder.
pub fn generate_cached(p: &RockParams, dir: &Path) -> std::result::Result<RockAsset, RockError> {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in serde_json::to_vec(p).unwrap().iter().chain(env!("ARTIFACTGEN_SOURCE").as_bytes()) {
        h = (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3);
    }
    let f = dir.join(format!("{h:016x}.rock"));
    if let Ok(r) = RockAsset::load(&f)
        && r.params == *p
    {
        return Ok(r);
    }
    let mut r = generate(p)?;
    r.compress();
    // Without a cache the game still has its rock.
    if let Err(e) = std::fs::create_dir_all(dir).and_then(|_| r.save(&f)) {
        eprintln!("artifactgen: cannot keep {}: {e}", f.display());
    }
    Ok(r)
}
