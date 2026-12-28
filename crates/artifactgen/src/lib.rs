//! Rocks and ground cover from code. No scans, no source images.
//!
//! Everything comes out as meshes with plain PBR textures, so it survives any lighting: raster, ray traced or path traced.
//! No light or shadow is ever painted into the colour.
pub mod bc;
pub mod export;
#[cfg(feature = "job")]
pub mod job;
pub mod mesh;
mod moss;
pub mod cover;
pub mod rock;
pub mod skin;
pub mod thing;
pub mod tree;
pub mod util;
pub use glam;
pub use mesh::*;
