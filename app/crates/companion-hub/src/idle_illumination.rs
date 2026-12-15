//! Authored idle sources and owner-local linear radiance. No activity or placement mutation.
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};
#[derive(Clone, Deserialize)]
pub struct Profile {
    pub biome: String,
    pub source_budget: usize,
    pub sources: Vec<Source>,
}
#[derive(Clone, Deserialize)]
pub struct Source {
    pub id: String,
    pub bind_existing_asset: String,
    pub albedo: String,
    pub emission_mask: String,
    pub size: [u32; 2],
    pub anchor: [f64; 2],
    pub light_origin_px: [f64; 2],
    pub tint: String,
    pub emission_gain: f32,
    pub surface_gain: f32,
    pub radius_ground_units: f64,
}
pub fn catalogue() -> &'static BTreeMap<String, Profile> {
    static DATA: LazyLock<BTreeMap<String, Profile>> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/idle_illumination/catalogue.json")).unwrap());
    &DATA
}
/// Quantized texture-local field; cache identity is independent of camera and ambient.
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub struct Material {
    pub mask: Option<String>,
    pub emission: [u16; 3],
    pub pools: Vec<Pool>,
}
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct Pool {
    pub at: [i32; 2],
    pub radius: [i32; 2],
    pub energy: [u16; 3],
    pub front: bool,
}
pub fn energy(tint: &str, gain: f32) -> [u16; 3] {
    crate::lighting::light_tint(tint).map(|v| (v * gain * 4096.).round() as u16)
}
impl Pool {
    pub fn new(at: [f64; 2], radius: [f64; 2], tint: &str, gain: f32, front: bool) -> Self {
        Self {
            at: at.map(|x| (x * 256.).round() as i32),
            radius: radius.map(|x| (x.max(0.01) * 256.).round() as i32),
            energy: energy(tint, gain),
            front,
        }
    }
    pub fn shifted(&self, offset: [f64; 2], scale: f64) -> Self {
        let mut p = self.clone();
        for (i, offset) in offset.iter().enumerate() {
            p.at[i] = ((f64::from(p.at[i]) / 256. - offset) / scale * 256.).round() as i32;
            p.radius[i] = (f64::from(p.radius[i]) / scale).round() as i32;
        }
        p
    }
    fn sample(&self, x: f64, y: f64) -> [f32; 3] {
        let dx = (x * 256. - f64::from(self.at[0])) / f64::from(self.radius[0].max(1));
        let dy = (y * 256. - f64::from(self.at[1])) / f64::from(self.radius[1].max(1));
        let visibility = if self.front { ((dy + 0.35) / 0.5).clamp(0., 1.) } else { 1. };
        let a = (1. - dx * dx - dy * dy).max(0.).powi(2) * visibility;
        self.energy.map(|e| f32::from(e) / 4096. * a as f32)
    }
}
impl Material {
    pub fn source(biome: &str, s: &Source, spill: bool, emission: bool) -> Self {
        Self {
            mask: emission.then(|| format!("{biome}/{}", s.emission_mask)),
            emission: energy(&s.tint, s.emission_gain),
            pools: if spill {
                vec![Pool::new(s.light_origin_px, [s.radius_ground_units.min(12.); 2], &s.tint, s.surface_gain * 0.5, true)]
            } else {
                vec![]
            },
        }
    }
    pub fn empty(&self) -> bool {
        self.mask.is_none() && self.pools.is_empty()
    }
}
fn linear(v: u8) -> f32 {
    static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| {
        std::array::from_fn(|i| {
            let v = i as f32 / 255.;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        })
    });
    LINEAR[v as usize]
}
/// RGB is linear radiance / 2 (not sRGB). Alpha is deliberately not the R8 mask.
pub fn radiance(base: &image::RgbaImage, mask: Option<&image::RgbaImage>, material: &Material) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(base.width(), base.height());
    for (x, y, p) in base.enumerate_pixels() {
        if p[3] == 0 {
            continue;
        }
        let mut received = [0f32; 3];
        for pool in &material.pools {
            for (a, b) in received.iter_mut().zip(pool.sample(f64::from(x), f64::from(y))) {
                *a += b;
            }
        }
        let m = mask
            .filter(|m| m.dimensions() == base.dimensions())
            .map_or(0., |m| f32::from(m.get_pixel(x, y)[0]) / 255. * f32::from(m.get_pixel(x, y)[3]) / 255.);
        let mut q = [0, 0, 0, 255];
        for c in 0..3 {
            q[c] = ((linear(p[c]) * received[c].min(1.4) + m * f32::from(material.emission[c]) / 4096.) / 2. * 255.).round().clamp(0., 255.)
                as u8;
        }
        out.put_pixel(x, y, image::Rgba(q));
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_profiles_masks_are_registered_and_sparse() {
        assert_eq!(catalogue().len(), 14);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/idle_illumination");
        for (id, p) in catalogue() {
            assert_eq!(&p.biome, id);
            assert_eq!(p.sources.len(), 3);
            assert_eq!(p.source_budget, 3);
            for s in &p.sources {
                let base = image::open(root.join(id).join(&s.albedo)).unwrap().into_rgba8();
                let mask = image::open(root.join(id).join(&s.emission_mask)).unwrap().into_rgba8();
                assert_eq!(base.dimensions(), (s.size[0], s.size[1]));
                assert_eq!(base.dimensions(), mask.dimensions());
                let mut n = 0;
                for (b, m) in base.pixels().zip(mask.pixels()) {
                    assert_eq!(m[0], m[1]);
                    assert_eq!(m[1], m[2]);
                    if m[0] > 0 {
                        n += 1;
                        assert!(b[3] > 0);
                    }
                }
                assert!(n > 0 && n < (s.size[0] * s.size[1] / 3) as usize);
            }
        }
    }
    #[test]
    fn r8_black_is_off_and_transparency_never_emits() {
        let base = image::RgbaImage::from_pixel(2, 1, image::Rgba([100, 100, 100, 255]));
        let mut mask = image::RgbaImage::from_pixel(2, 1, image::Rgba([0, 0, 0, 255]));
        mask.put_pixel(1, 0, image::Rgba([255; 4]));
        let m = Material { emission: energy("#70B7AD", 0.3), ..Default::default() };
        let r = radiance(&base, Some(&mask), &m);
        assert_eq!(r.get_pixel(0, 0)[0], 0);
        assert!(r.get_pixel(1, 0)[1] > 0);
        let transparent = image::RgbaImage::new(2, 1);
        assert!(radiance(&transparent, Some(&mask), &m).pixels().all(|p| p.0[0..3] == [0; 3]));
    }
}
