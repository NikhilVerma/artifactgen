//! One bake as a message: plain bytes in, plain bytes out. For workers that share no memory, such as those in a browser.
use crate::cover::*;
use crate::mesh::*;
use crate::rock::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum Job {
    Rock(RockParams),
    Ground(GroundParams),
    Cover(CoverParams),
    Grain(RockKind),
    Thing(crate::thing::Thing),
    /// A meadow, from the settings that bake its plants and its soil.
    Meadow(meadow::MeadowParams, Vec<ecology::Layer>, GroundParams),
}
pub enum Done {
    Rock(Result<RockAsset, String>),
    Ground(Ground),
    Cover(CoverAsset),
    Grain(Detail),
    Thing(crate::thing::Baked),
    /// With its plants, in the order of the layers.
    Meadow(meadow::Meadow, Vec<std::sync::Arc<CoverAsset>>),
}
type Grain = (PbrTextures, f32);
fn pack<T: Serialize>(kind: u8, v: &T) -> Vec<u8> {
    postcard::to_extend(v, vec![kind]).expect("plain data always packs")
}
impl Job {
    /// Bakes and packs the result.
    pub fn run(&self) -> Vec<u8> {
        match self {
            Job::Rock(p) => match generate(p) {
                Ok(r) => { let mut b = vec![0]; b.extend(r.to_bytes()); b }
                Err(e) => { let mut b = vec![1]; b.extend(e.to_string().into_bytes()); b }
            },
            Job::Ground(p) => pack(2, &generate_ground(p)),
            Job::Cover(p) => pack(3, &generate_cover(p)),
            Job::Grain(k) => { let d = generate_detail(*k, 1, 1024); pack(4, &(d.tex, d.metres)) }
            Job::Thing(t) => pack(5, &t.bake()),
            Job::Meadow(p, layers, soil) => {
                let covers: Vec<_> = layers.iter().map(|l| std::sync::Arc::new(generate_cover(&l.plant))).collect();
                let m = meadow::meadow(p, layers, &covers, &generate_ground(soil));
                pack(6, &(m, covers.iter().map(|c| &**c).collect::<Vec<_>>()))
            }
        }
    }
}
impl Done {
    pub fn read(b: &[u8]) -> Result<Done, String> {
        let (kind, b) = b.split_first().ok_or("nothing came back")?;
        fn get<'a, T: Deserialize<'a>>(b: &'a [u8]) -> Result<T, String> {
            postcard::from_bytes(b).map_err(|e| e.to_string())
        }
        Ok(match kind {
            0 => Done::Rock(Ok(RockAsset::from_bytes(b).map_err(|e| e.to_string())?)),
            1 => Done::Rock(Err(String::from_utf8_lossy(b).into())),
            2 => Done::Ground(get(b)?),
            3 => Done::Cover(get(b)?),
            4 => { let (tex, metres): Grain = get(b)?; Done::Grain(Detail { tex, metres }) }
            5 => Done::Thing(get(b)?),
            6 => { let (m, covers): (_, Vec<CoverAsset>) = get(b)?; Done::Meadow(m, covers.into_iter().map(std::sync::Arc::new).collect()) }
            _ => return Err("unknown kind of bake".into()),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    /// `cargo test -p artifactgen --features job job::`
    #[test]
    fn a_meadow_comes_back_whole() {
        let l = |species, amount| ecology::Layer { amount, plant: CoverParams { species, texture_size: 64, variants: 2, flowers: 1.0, ..Default::default() } };
        let (layers, soil) = (vec![l(Species::Meadow, 0.9), l(Species::Daisy, 1.0)], GroundParams { texture_size: 128, mesh_cells: 32, ..Default::default() });
        let p = meadow::MeadowParams { variants: 1, per_100m2: 40_000.0, ..Default::default() };
        let asked = serde_json::to_string(&Job::Meadow(p.clone(), layers.clone(), soil.clone())).unwrap();
        let Done::Meadow(got, covers) = Done::read(&serde_json::from_str::<Job>(&asked).unwrap().run()).unwrap() else { panic!("not a meadow") };
        let own: Vec<_> = layers.iter().map(|l| std::sync::Arc::new(generate_cover(&l.plant))).collect();
        let m = meadow::meadow(&p, &layers, &own, &generate_ground(&soil));
        assert_eq!(covers.len(), 2);
        for (a, b) in covers.iter().zip(&own) { assert_eq!(a.tex.albedo.mips, b.tex.albedo.mips) }
        assert!(!got.is_empty() && got.has_drifts());
        assert_eq!((got.params, got.species, got.ground, got.bloom), (m.params, m.species, m.ground, m.bloom));
        assert_eq!(got.above[0].orm.mips, m.above[0].orm.mips);
        assert_eq!((got.tiles.len(), got.above.len()), (m.tiles.len(), m.above.len()));
        let sizes = |t: &meadow::Tile| t.levels.iter().chain(&t.flowers).map(|l| (l.0, l.1.pos.len(), l.1.idx.len())).collect::<Vec<_>>();
        assert!(sizes(&m.tiles[0]).len() > 2);
        assert_eq!(sizes(&got.tiles[0]), sizes(&m.tiles[0]));
        assert_eq!(got.tiles[0].plants.len(), m.tiles[0].plants.len());
        for (a, b) in got.tiles[0].levels.iter().zip(&m.tiles[0].levels) { assert_eq!((a.0, &a.1.pos, &a.1.idx), (b.0, &b.1.pos, &b.1.idx)) }
    }
}
