//! Finished meshes and textures as .glb, the format every 3D tool reads.
use crate::mesh::{MeshData, PbrTextures, Tex, TexFormat};
use glam::Vec3;
use rayon::prelude::*;

fn crc(d: &[u8], mut c: u32) -> u32 {
    for b in d {
        c ^= *b as u32;
        for _ in 0..8 {
            c = if c & 1 != 0 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 };
        }
    }
    c
}
/// The largest level as PNG. Drops the alpha channel when nothing uses it.
pub fn png(t: &Tex) -> Vec<u8> {
    let (w, h) = (t.size as usize, t.height as usize);
    let n = if t.mips[0].chunks_exact(4).all(|p| p[3] == 255) { 3 } else { 4 };
    let mut raw = Vec::with_capacity(h * (w * n + 1));
    for y in 0..h {
        // Each byte as the step from the row above: smoother numbers pack better.
        raw.push(if y == 0 { 0 } else { 2 });
        for x in 0..w {
            for c in 0..n {
                let i = (y * w + x) * 4 + c;
                raw.push(t.mips[0][i].wrapping_sub(if y == 0 { 0 } else { t.mips[0][i - w * 4] }));
            }
        }
    }
    let z = miniz_oxide::deflate::compress_to_vec_zlib(&raw, 5);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |k: &[u8], d: &[u8]| {
        out.extend((d.len() as u32).to_be_bytes());
        out.extend_from_slice(k);
        out.extend_from_slice(d);
        out.extend((!crc(d, crc(k, !0))).to_be_bytes());
    };
    let mut head = vec![];
    head.extend((w as u32).to_be_bytes());
    head.extend((h as u32).to_be_bytes());
    head.extend([8, if n == 3 { 2 } else { 6 }, 0, 0, 0]);
    chunk(b"IHDR", &head);
    chunk(b"IDAT", &z);
    chunk(b"IEND", &[]);
    out
}

pub struct GlbPart<'a> {
    pub mesh: &'a MeshData,
    pub tex: &'a PbrTextures,
    pub double_sided: bool,
}
/// One object in a file. Objects that name the same material share its textures.
pub struct GlbNode<'a> {
    pub name: String,
    pub mesh: &'a MeshData,
    /// Which entry of the material list it wears.
    pub material: usize,
    pub at: Vec3,
}
pub struct GlbMaterial<'a> {
    pub name: String,
    pub tex: &'a PbrTextures,
    pub double_sided: bool,
}
/// Writes each part as its own object.
pub fn write_glb(path: &std::path::Path, parts: &[GlbPart]) -> std::io::Result<()> {
    let mats: Vec<_> = parts.iter().enumerate().map(|(i, p)| GlbMaterial { name: format!("material{i}"), tex: p.tex, double_sided: p.double_sided }).collect();
    let nodes: Vec<_> = parts.iter().enumerate().map(|(i, p)| GlbNode { name: format!("part{i}"), mesh: p.mesh, material: i, at: Vec3::ZERO }).collect();
    std::fs::write(path, glb_bytes(&mats, &nodes)?)
}
/// A whole .glb file in memory. Supply one normal, UV and tangent per position
/// and a complete RGBA8 base level for each map. Export before compression.
pub fn glb_bytes(materials: &[GlbMaterial], nodes: &[GlbNode]) -> std::io::Result<Vec<u8>> {
    use serde_json::{Value, json};
    use std::io::{Error, ErrorKind::InvalidInput};
    // All accessors use the position count. Keep the supplied frame, including
    // its handedness, even on surfaces whose tangents do not follow the UVs.
    for node in nodes {
        let m = node.mesh;
        let n = m.pos.len();
        if node.material >= materials.len() || m.idx.is_empty() || n == 0 {
            return Err(Error::new(InvalidInput, format!("GLB object {} needs vertices, triangles and a material", node.name)));
        }
        for (field, count) in [("NORMAL", m.nrm.len()), ("TEXCOORD_0", m.uv.len()), ("TANGENT", m.tan.len())] {
            if count != n {
                return Err(Error::new(InvalidInput, format!("GLB object {} {field} has {count} entries for {n} positions", node.name)));
            }
        }
    }
    // PNG reads the largest level of each map as four bytes per pixel.
    for mat in materials {
        for (name, t) in [("albedo", &mat.tex.albedo), ("normal", &mat.tex.normal), ("orm", &mat.tex.orm)] {
            if t.format != TexFormat::Rgba8 {
                return Err(Error::new(InvalidInput, format!("GLB material {} {name} is {:?}. Export RGBA8 before compress()", mat.name, t.format)));
            }
            let bytes = (t.size as usize).checked_mul(t.height as usize).and_then(|n| n.checked_mul(4));
            if !bytes.is_some_and(|n| n > 0 && t.mips.first().is_some_and(|m| m.len() == n)) {
                return Err(Error::new(InvalidInput, format!("GLB material {} {name} needs a complete {} by {} RGBA8 image", mat.name, t.size, t.height)));
            }
        }
    }
    let mut bin: Vec<u8> = vec![];
    let (mut views, mut acc, mut mats, mut imgs, mut texs) = (vec![], vec![], vec![], vec![], vec![]);
    fn view(bin: &mut Vec<u8>, views: &mut Vec<Value>, d: &[u8], target: Option<u32>) -> usize {
        while !bin.len().is_multiple_of(4) {
            bin.push(0);
        }
        let mut v = json!({"buffer":0,"byteOffset":bin.len(),"byteLength":d.len()});
        if let Some(t) = target {
            v["target"] = json!(t);
        }
        views.push(v);
        bin.extend_from_slice(d);
        views.len() - 1
    }
    let pngs: Vec<Vec<u8>> = materials.par_iter().flat_map(|m| [&m.tex.albedo, &m.tex.normal, &m.tex.orm].into_par_iter().map(png)).collect();
    for (k, m) in materials.iter().enumerate() {
        let id: Vec<usize> = (0..3)
            .map(|c| {
                let v = view(&mut bin, &mut views, &pngs[k * 3 + c], None);
                imgs.push(json!({"bufferView":v,"mimeType":"image/png","name":format!("{}_{}", m.name, ["color", "normal", "orm"][c])}));
                texs.push(json!({"source":imgs.len()-1,"sampler":0}));
                texs.len() - 1
            })
            .collect();
        // A colour with holes in it is a cut-out.
        let cut = m.tex.albedo.mips[0].iter().skip(3).step_by(4).any(|a| *a < 128);
        mats.push(json!({"name":m.name,"alphaMode":if cut { "MASK" } else { "OPAQUE" },"doubleSided":m.double_sided,"pbrMetallicRoughness":{"baseColorTexture":{"index":id[0]},"metallicFactor":0.0,"metallicRoughnessTexture":{"index":id[2]}},"normalTexture":{"index":id[1]},"occlusionTexture":{"index":id[2]}}));
    }
    let fl = |i: &mut dyn Iterator<Item = f32>| i.flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
    let (mut meshes, mut list) = (vec![], vec![]);
    for (k, o) in nodes.iter().enumerate() {
        let m = o.mesh;
        let n = m.pos.len();
        let (lo, hi) = m.bounds();
        let mut add = |d: Vec<u8>, ct: u32, count: usize, ty: &str| {
            let v = view(&mut bin, &mut views, &d, Some(if ct == 5125 { 34963 } else { 34962 }));
            acc.push(json!({"bufferView":v,"componentType":ct,"count":count,"type":ty}));
            acc.len() - 1
        };
        let a = add(fl(&mut m.pos.iter().flat_map(|v| v.to_array())), 5126, n, "VEC3");
        let b = add(fl(&mut m.nrm.iter().flat_map(|v| v.to_array())), 5126, n, "VEC3");
        let c = add(fl(&mut m.uv.iter().flat_map(|v| v.to_array())), 5126, n, "VEC2");
        let d = add(fl(&mut m.tan.iter().flat_map(|v| v.to_array())), 5126, n, "VEC4");
        let i = add(m.idx.iter().flat_map(|v| v.to_le_bytes()).collect(), 5125, m.idx.len(), "SCALAR");
        acc[a]["min"] = json!(lo.to_array());
        acc[a]["max"] = json!(hi.to_array());
        meshes.push(json!({"name":o.name,"primitives":[{"attributes":{"POSITION":a,"NORMAL":b,"TEXCOORD_0":c,"TANGENT":d},"indices":i,"material":o.material}]}));
        list.push(json!({"name":o.name,"mesh":k,"translation":o.at.to_array()}));
    }
    while !bin.len().is_multiple_of(4) {
        bin.push(0);
    }
    let doc = json!({"asset":{"version":"2.0","generator":"artifactgen"},"scene":0,"scenes":[{"nodes":(0..nodes.len()).collect::<Vec<_>>()}],"nodes":list,
        "meshes":meshes,"materials":mats,"textures":texs,"images":imgs,"samplers":[{"magFilter":9729,"minFilter":9987,"wrapS":10497,"wrapT":10497}],"accessors":acc,"bufferViews":views,"buffers":[{"byteLength":bin.len()}]});
    let mut js = serde_json::to_vec(&doc)?;
    while !js.len().is_multiple_of(4) {
        js.push(b' ');
    }
    let mut f = Vec::with_capacity(28 + js.len() + bin.len());
    f.extend_from_slice(b"glTF");
    f.extend(2u32.to_le_bytes());
    f.extend(((28 + js.len() + bin.len()) as u32).to_le_bytes());
    f.extend((js.len() as u32).to_le_bytes());
    f.extend_from_slice(b"JSON");
    f.extend(js);
    f.extend((bin.len() as u32).to_le_bytes());
    f.extend_from_slice(b"BIN\0");
    f.extend(bin);
    Ok(f)
}

/// Corners and triangles of an .obj file. Every other kind of line is skipped.
pub fn read_obj(t: &str) -> Result<(Vec<Vec3>, Vec<u32>), String> {
    let (mut pos, mut idx) = (vec![], vec![]);
    for l in t.lines() {
        let mut w = l.split_whitespace();
        match w.next() {
            Some("v") => {
                let v: Vec<f32> = w.take(3).filter_map(|x| x.parse().ok()).collect();
                pos.push(<[f32; 3]>::try_from(v).map(Vec3::from).map_err(|_| "a corner is not three numbers".to_string())?);
            }
            Some("f") => {
                let f: Vec<i64> = w.filter_map(|x| x.split('/').next()?.parse().ok()).collect();
                let at = |i: i64| if i < 0 { (pos.len() as i64 + i) as u32 } else { (i - 1) as u32 };
                for k in 2..f.len() {
                    idx.extend([at(f[0]), at(f[k - 1]), at(f[k])]);
                }
            }
            _ => {}
        }
    }
    if idx.is_empty() || idx.iter().any(|i| *i as usize >= pos.len()) { Err("the file has no usable triangles".into()) } else { Ok((pos, idx)) }
}
