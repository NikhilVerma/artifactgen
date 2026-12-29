// The distances between which a level shows. Bevy keeps those of all levels in one table. On WebGL2 the table holds 64 and Bevy leaves out
// the rest, so a level past its end has no distances here. Bevy's own function would take most of them for gone, and trees would vanish.
@if(VISIBILITY_RANGE_DITHER)
import bevy_pbr::render::{mesh_bindings::mesh, mesh_functions::get_visibility_range_dither_level, mesh_view_bindings::visibility_ranges};

@if(VISIBILITY_RANGE_DITHER)
// Is it in the table? A mesh without distances carries 0xffff.
fn has_range(instance_index: u32) -> bool {
    let i = mesh[instance_index].flags & 0xffffu;
@if(AVAILABLE_STORAGE_BUFFER_BINDINGS__GE_6)
    let many = arrayLength(&visibility_ranges);
@else
    let many = 64u;
    return i < many && i != 0xffffu;
}
@if(VISIBILITY_RANGE_DITHER)
// How far this level fades, from -16 to 16. Without distances it shows in full, and only the processor turns it on and off.
fn fading(instance_index: u32, at: vec4<f32>) -> i32 {
    if !has_range(instance_index) { return 0; }
    return get_visibility_range_dither_level(instance_index, at);
}
@if(VISIBILITY_RANGE_DITHER)
// The two ends of the far fade.
fn far_end(instance_index: u32) -> vec2<f32> {
    return visibility_ranges[mesh[instance_index].flags & 0xffffu].zw;
}
