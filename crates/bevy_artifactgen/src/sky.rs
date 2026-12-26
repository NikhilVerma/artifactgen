//! A sky from a few numbers: sun height, cloud and haze. It lights the scene and fills the background.
use artifactgen::util::*;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::render_resource::*;
use half::f16;
use rayon::prelude::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Sky {
    /// Degrees over the horizon.
    pub sun_height: f32,
    pub sun_turn: f32,
    /// 0 clear, 1 fully overcast.
    pub cloud: f32,
    pub haze: f32,
    /// Trees and hills around the scene, 0..1.
    pub horizon: f32,
    pub seed: u32,
}
impl Default for Sky {
    fn default() -> Self {
        Sky { sun_height: 42.0, sun_turn: 50.0, cloud: 0.25, haze: 0.3, horizon: 0.6, seed: 1 }
    }
}
impl Sky {
    /// Points towards the sun.
    pub fn sun_dir(&self) -> Vec3 {
        let (e, a) = (self.sun_height.to_radians(), self.sun_turn.to_radians());
        Vec3::new(e.cos() * a.sin(), e.sin(), e.cos() * a.cos())
    }
    /// Sun colour and strength in lux after the air has filtered it.
    pub fn sun(&self) -> (Color, f32) {
        let s = self.sun_height.max(0.5).to_radians().sin();
        let mass = 1.0 / (s + 0.15 * (self.sun_height.max(0.5) + 3.885).powf(-1.253));
        let h = 0.4 + self.haze;
        let t = Vec3::new((-0.055 * h * mass).exp(), (-0.11 * h * mass).exp(), (-0.235 * h * mass).exp());
        let k = smoothstep(1.0, 0.45, self.cloud);
        let l = t.max_element();
        (Color::linear_rgb(t.x / l, t.y / l, t.z / l), 118_000.0 * l * k)
    }
    /// Luminance in thousands of cd/m2.
    pub fn radiance(&self, d: Vec3) -> Vec3 {
        let sun = self.sun_dir();
        let up = d.y;
        let cg = d.dot(sun).clamp(-1.0, 1.0);
        let day = smoothstep(-2.0, 25.0, self.sun_height) * 0.85 + 0.15;
        let low = smoothstep(28.0, 3.0, self.sun_height);
        let y = up.max(0.012);
        // Blue air overhead, pale and warm near the ground, bright around the sun.
        let mass = 1.0 / (y + 0.09);
        let ray = Vec3::new(0.60, 1.30, 2.9) * (0.75 + 0.35 * cg * cg) * (1.0 - (-0.35 * mass).exp()) * 3.9;
        let mut c = ray + Vec3::new(1.5, 1.45, 1.35) * (1.0 - (-0.13 * mass * (0.3 + self.haze)).exp()) * 4.6;
        c = c.lerp(c * Vec3::new(1.35, 0.92, 0.60), low * smoothstep(0.5, 0.0, up) * (0.45 + 0.55 * cg.max(0.0)));
        let g = 0.76f32;
        let mie = (1.0 - g * g) / (1.0 + g * g - 2.0 * g * cg).powf(1.5);
        c += Vec3::new(1.0, lerp(0.93, 0.72, low), lerp(0.82, 0.42, low)) * mie * 0.34 * (0.3 + self.haze);
        c *= day;
        // Clouds on a flat layer.
        if up > 0.0 && self.cloud > 0.0 {
            let q = Vec3::new(d.x, 0.0, d.z) / (up + 0.12) * 0.9;
            let f = fbm(q + Vec3::Y * 3.0, 6, 0.75, self.seed ^ 201) + 0.12;
            let cover = lerp(0.85, -0.9, self.cloud);
            let a = smoothstep(cover, cover + 0.55, f) * smoothstep(0.0, 0.10, up);
            let thick = smoothstep(cover, cover + 1.3, f);
            let lit = lerp(7.5, 3.0, thick) + 9.0 * (cg.max(0.0)).powi(8) * (1.0 - thick);
            // Full cloud follows the CIE overcast sky: three times brighter overhead than at the horizon.
            let grey = 4.6 * (1.0 + 2.0 * up) / 3.0 * (0.85 + 0.3 * f);
            let tone = Vec3::new(1.0, lerp(0.99, 0.80, low), lerp(1.0, 0.62, low));
            let cl = Vec3::splat(lerp(lit, grey, smoothstep(0.6, 1.0, self.cloud))) * tone * day;
            c = c.lerp(cl, a);
        }
        // Ground and a soft treeline.
        let az = d.z.atan2(d.x);
        let ring = Vec3::new(az.cos(), 0.0, az.sin());
        let hill = 0.02 + self.horizon * (0.035 + 0.05 * fbm(ring * 3.0, 3, 0.8, self.seed ^ 202)).max(0.0);
        // Rounded crowns of many sizes, overlapping, with gaps of open field between woods.
        let wood = smoothstep(-0.25, 0.35, fbm(ring * 2.1, 2, 0.6, self.seed ^ 207));
        let mut crown = 0f32;
        for (n, tall) in [(46.0f32, 0.060f32), (83.0, 0.046), (150.0, 0.030)] {
            let x = (az / std::f32::consts::TAU + 0.5) * n;
            for o in -1..=1 {
                let i = x.floor() + o as f32;
                let h = hash3(i.rem_euclid(n) as i32, n as i32, 0, self.seed ^ 208);
                let c = i + unit(h);
                let r = 0.5 + 0.55 * unit(hash_u32(h ^ 1));
                let u = (x - c) / r;
                if u.abs() < 1.0 {
                    crown = crown.max(tall * (0.5 + 0.7 * unit(hash_u32(h ^ 2))) * (1.0 - u * u).powf(0.42));
                }
            }
        }
        let tree = hill + self.horizon * wood * (crown + 0.006 * fbm(ring * 60.0, 3, 0.4, self.seed ^ 209));
        let light = (self.sun().1 / 118_000.0 * sun.y.max(0.05) * 30.0 + 4.5 * day) / std::f32::consts::PI;
        if up < tree {
            let leaf = 0.55 + 0.6 * fbm(d * 38.0, 4, 0.5, self.seed ^ 204);
            let t = Vec3::new(0.060, 0.078, 0.032) * light * leaf.max(0.25) * 1.6 + c * 0.05 * (0.3 + self.haze);
            c = c.lerp(t, smoothstep(tree, tree - 0.012, up));
        }
        if up < hill * 0.5 {
            let grass = Vec3::new(0.105, 0.115, 0.045) * light * (1.0 + 0.35 * fbm(d / (up.abs() + 0.03) * 1.5, 3, 0.6, self.seed ^ 205));
            c = c.lerp(grass, smoothstep(hill * 0.5, hill * 0.5 - 0.02, up));
        }
        c.max(Vec3::ZERO)
    }
    pub fn cubemap(&self, size: u32) -> Image {
        cubemap(size, |d| self.radiance(d))
    }
}
/// Paints a cubemap from light by direction, in thousands of cd/m2.
pub fn cubemap(size: u32, light: impl Fn(Vec3) -> Vec3 + Sync) -> Image {
    let s = size as usize;
    let mut data = vec![0u8; s * s * 6 * 8];
    data.par_chunks_mut(s * 8).enumerate().for_each(|(row, out)| {
        let (face, y) = (row / s, row % s);
        for x in 0..s {
            let (u, v) = ((x as f32 + 0.5) / size as f32 * 2.0 - 1.0, (y as f32 + 0.5) / size as f32 * 2.0 - 1.0);
            let d = match face {
                0 => Vec3::new(1.0, -v, -u),
                1 => Vec3::new(-1.0, -v, u),
                2 => Vec3::new(u, 1.0, v),
                3 => Vec3::new(u, -1.0, -v),
                4 => Vec3::new(u, -v, 1.0),
                _ => Vec3::new(-u, -v, -1.0),
            };
            // Bevy flips Z when it samples cubemaps.
            let d = (d * Vec3::new(1.0, 1.0, -1.0)).normalize();
            let c = light(d);
            for (k, v) in [c.x, c.y, c.z, 1.0].into_iter().enumerate() {
                out[x * 8 + k * 2..][..2].copy_from_slice(&f16::from_f32(v).to_le_bytes());
            }
        }
    });
    let mut img = Image::new(
        Extent3d { width: size, height: size, depth_or_array_layers: 6 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba16Float,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img.texture_descriptor.usage |= TextureUsages::COPY_SRC;
    img
}
