//! Runs one bake in a browser worker. The page sends a job as JSON and gets bytes back.
#![cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn bake(job: &str) -> Result<Vec<u8>, String> {
    let j: artifactgen::job::Job = serde_json::from_str(job).map_err(|e| e.to_string())?;
    Ok(j.run())
}
