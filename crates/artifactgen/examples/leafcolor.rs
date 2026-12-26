use artifactgen::{cover::optics::*, util::to_srgb8};
fn main() {
    println!("   n  chl  car brown   dry |  reflect sRGB   transmit sRGB  | R+T sRGB");
    for (n, chl, car, brown, dry) in [
        (1.45, 38., 8.5, 0., 0.0045), (1.65, 42., 9., 0., 0.0035), (1.65, 60., 12., 0., 0.0035), (1.4, 36., 9., 0., 0.009), (1.4, 60., 13., 0., 0.009), (1.4, 80., 16., 0.2, 0.012),
        (2.1, 1., 2., 0.3, 0.007), (2.1, 1., 2., 0.8, 0.007), (2.1, 1., 2., 1.6, 0.007), (2.1, 1., 2., 3., 0.01), (1.7, 1., 2., 5., 0.012), (2.0, 1., 3., 0.15, 0.006),
    ] {
        let o = leaf(&Chem { n, chl, car, ant: 0., brown, water: 0.008, dry });
        let s = |v: glam::Vec3| format!("{:3} {:3} {:3}", to_srgb8(v.x), to_srgb8(v.y), to_srgb8(v.z));
        println!("{n:4} {chl:4} {car:4} {brown:5} {dry:5} | {}   {} | {}", s(o.reflect), s(o.transmit), s(o.reflect + o.transmit));
    }
}
