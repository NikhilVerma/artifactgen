//! How strongly each part of a leaf absorbs light, 400-700 nm.
//!
//! These are our own smooth curves. Each pigment is a few bell-shaped bands at the wavelengths where textbooks place its
//! absorption peaks inside a living leaf. They are made for colour, not for remote sensing: do not measure crops with them.

/// One bell-shaped band: height, middle in nm, width in nm.
fn bands(l: f32, b: &[(f32, f32, f32)]) -> f32 {
    b.iter().map(|(h, m, w)| h * (-0.5 * ((l - m) / w).powi(2)).exp()).sum()
}
/// Refractive index, then absorption of chlorophyll, carotenoid, anthocyanin (cm2/ug), brown pigment (any unit),
/// water (1/cm) and dry matter (cm2/g).
pub fn absorb(l: f32) -> [f32; 7] {
    let um = l / 1000.0;
    [
        // Cell wall and wax bend blue light a little more than red (Cauchy).
        1.42 + 0.0145 / (um * um),
        // Chlorophyll a and b: the blue Soret bands, the red bands near 650 and 677, and the weak ones between, which leave green.
        // Inside a leaf light bounces many times, so even the weak ones are wide and count.
        bands(l, &[(0.064, 436.0, 21.0), (0.030, 470.0, 16.0), (0.0105, 545.0, 42.0), (0.0065, 594.0, 24.0), (0.0125, 624.0, 17.0), (0.024, 652.0, 13.0), (0.058, 677.0, 10.0)]),
        // Carotenoids: three close blue bands and nothing past 530, hence yellow.
        bands(l, &[(0.13, 422.0, 20.0), (0.12, 450.0, 15.0), (0.10, 482.0, 15.0)]),
        // Anthocyanin: takes green, hence red.
        bands(l, &[(0.068, 545.0, 27.0), (0.035, 495.0, 28.0), (0.045, 405.0, 28.0)]),
        // Tannins and other browns: strong up to green, then fading towards red, like tea.
        0.50 / (1.0 + ((l - 600.0) / 62.0).exp()) + 0.04,
        // Water is all but clear in a leaf this thin.
        0.0058 * ((l - 700.0) / 60.0).exp(),
        // Cellulose and lignin: pale, with a rise towards violet.
        2.3 + 100.0 * (-(l - 400.0) / 18.0).exp(),
    ]
}
