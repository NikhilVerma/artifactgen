//! Ray tracing, where the platform has it. Browsers do not, so there these are empty stand-ins that nothing reads.
#[cfg(not(target_arch = "wasm32"))]
pub use bevy::solari::{pathtracer::{Pathtracer, PathtracingPlugin}, prelude::*};
#[cfg(target_arch = "wasm32")]
mod none {
    use bevy::prelude::*;
    #[derive(Component)]
    pub struct RaytracingMesh3d(#[allow(dead_code)] pub Handle<Mesh>);
    #[derive(Component, Default)]
    pub struct SolariLighting;
    #[derive(Component, Default)]
    pub struct Pathtracer;
}
#[cfg(target_arch = "wasm32")]
pub use none::*;
