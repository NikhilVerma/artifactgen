//! Starting points taken from real places.
use super::{RockKind::*, RockParams};
use glam::Vec3;

pub fn presets() -> Vec<(&'static str, RockParams)> {
    let d = RockParams::default;
    vec![
        ("Granite tor", RockParams { seed: 7, ..d() }),
        ("Granite, fresh break", RockParams { seed: 12, weathering: 0.08, rounding: 0.1, ledges: 10, flat_breaks: 40, chips: 16, chip_freshness: 0.9, lichen: 0.0, runoff: 0.05, soil: 0.1, iron_stain: 0.15, mineral_contrast: 0.95, joint_order: 0.35, face_roughness: 0.9, ..d() }),
        ("River cobble", RockParams { seed: 3, size: 0.3, shape: Vec3::new(1.0, 0.55, 0.78), weathering: 1.0, rounding: 1.0, polish: 0.9, breaks: 0.0, ledges: 0, flat_breaks: 0, blockiness: 0.0, relief: 0.05, dissolve: 0.0, chips: 0, flaws: 3, crack_step: 0.0, crack_width: 0.6, lichen: 0.0, soil: 0.15, pitting: 0.15, face_roughness: 0.1, runoff: 0.0, grain: 2.0, ..d() }),
        ("Desert sandstone", RockParams { seed: 21, kind: Sandstone, size: 1.8, bedding: 9.0, bedding_visible: 0.7, layer_contrast: 0.75, weathering: 0.6, rounding: 0.35, lichen: 0.0, iron_stain: 0.55, dust: 0.5, runoff: 0.15, cavernous: 0.12, flat_breaks: 12, blockiness: 0.3, joint_order: 0.8, ..d() }),
        ("Limestone", RockParams { seed: 33, kind: Limestone, bedding: 4.0, layer_contrast: 0.35, pitting: 0.55, face_roughness: 0.9, dissolve: 0.0, relief: 0.15, blockiness: 0.8, weathering: 0.04, rounding: 0.05, ledges: 24, flat_breaks: 0, flaws: 30, stress: 0.65, crack_width: 6.0, crack_step: 0.0, veins: 0.3, lichen: 0.3, lichen_color: 0.25, iron_stain: 0.12, runoff: 0.5, ..d() }),
        ("Basalt, bubbly", RockParams { seed: 5, kind: Basalt, flat_breaks: 8, blockiness: 0.3, pitting: 0.75, weathering: 0.3, rounding: 0.3, lichen: 0.12, iron_stain: 0.3, joint_order: 0.45, runoff: 0.1, ..d() }),
        ("Slate", RockParams { seed: 9, kind: Slate, breaks: 1.0, blockiness: 0.6, ledges: 22, relief: 0.15, iron_stain: 0.5, shape: Vec3::new(1.0, 0.5, 0.75), bedding: 10.0, bedding_tilt: 0.4, layer_contrast: 0.6, stacking: 0.5, joint_spacing: 0.16, splits: 0.35, flat_breaks: 0, weathering: 0.05, rounding: 0.02, face_roughness: 0.35, chips: 30, chip_size: 0.25, mesh_resolution: 220, lichen: 0.14, joint_order: 0.75, pitting: 0.1, ..d() }),
        ("Mossy quartzite", RockParams { seed: 14, kind: Quartzite, moss: 0.62, moss_thickness: 0.6, lichen: 0.35, runoff: 0.6, soil: 0.5, weathering: 0.55, rounding: 0.55, ..d() }),
        ("Glacier scratched", RockParams { seed: 18, weathering: 0.7, rounding: 0.8, polish: 0.55, breaks: 0.15, scratches: 0.9, scratch_depth: 0.7, lichen: 0.1, ledges: 4, flat_breaks: 6, blockiness: 0.15, relief: 0.25, chips: 3, shape: Vec3::new(1.0, 0.5, 0.8), ..d() }),
        ("Lichen boulder", RockParams { seed: 26, lichen: 0.85, lichen_color: 0.55, lichen_scale: 0.6, weathering: 0.6, rounding: 0.6, runoff: 0.4, ..d() }),
        ("Cracked granite", RockParams { seed: 41, flaws: 26, stress: 0.8, crack_width: 11.0, crack_bend: 0.8, toughness_variation: 0.6, weathering: 0.5, rounding: 0.4, ..d() }),
    ]
}
