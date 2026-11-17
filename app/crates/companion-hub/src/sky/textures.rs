//! Static exceptional-sky coverage, generated once and shared by all instances.
use image::{Rgba, RgbaImage};
use std::path::Path;
pub fn build(id: &str, root: &Path) -> Option<RgbaImage> {
    match id {
        "sky/white-open" => Some(RgbaImage::from_pixel(2, 2, Rgba([255; 4]))),
        "sky/white" => {
            let mut out = RgbaImage::from_pixel(640, 360, Rgba([255; 4]));
            for (file, r) in [
                ("depth/far_broken_aqueduct.png", [1110., 150., 650., 281.8359375]),
                ("depth/far_hanging_escarpment.png", [-65., 105., 570., 266.07421875]),
            ] {
                let source = image::open(root.join(file)).ok()?.into_rgba8();
                for (x, y, p) in out.enumerate_pixels_mut() {
                    let u = ((x as f64 + 0.5) * 3. - r[0]) / r[2];
                    let v = ((y as f64 + 0.5) * 3. - r[1]) / r[3];
                    if (0. ..1.).contains(&u) && (0. ..1.).contains(&v) {
                        let a = source.get_pixel((u * source.width() as f64) as u32, (v * source.height() as f64) as u32)[3];
                        p[3] = ((p[3] as u16 * (255 - a as u16)) / 255) as u8;
                    }
                }
            }
            Some(out)
        }
        "sky/silver" => {
            let source = image::open(root.join("depth/mist_low_bank.png")).ok()?.into_rgba8();
            let mut rim = RgbaImage::new(source.width(), source.height());
            for (x, y, p) in rim.enumerate_pixels_mut() {
                let a = source.get_pixel(x, y)[3] as f32 / 255.;
                let behind = if y >= 5 { source.get_pixel(x, y - 5)[3] as f32 / 255. } else { 0. };
                *p = Rgba([255, 255, 255, (a * (1. - behind) * 255.) as u8]);
            }
            let blur = image::imageops::blur(&rim, 2.);
            for (p, b) in rim.pixels_mut().zip(blur.pixels()) {
                p[3] = (p[3] as f32 * 0.8 + b[3] as f32 * 0.35).min(255.) as u8;
            }
            Some(rim)
        }
        "sky/moon" | "sky/moon-open" => {
            let haze = image::open(root.join("veils/nebula_hollow_coverage.png")).ok()?.into_rgba8();
            let aqueduct = image::open(root.join("depth/far_broken_aqueduct.png")).ok()?.into_rgba8();
            let mut out = RgbaImage::new(512, 512);
            for (x, y, pixel) in out.enumerate_pixels_mut() {
                let ax = 1153.25 + (x as f64 + 0.5) * 633.5 / 512.;
                let ay = -109.75 + (y as f64 + 0.5) * 633.5 / 512.;
                let dx = ax - 1470.;
                let dy = ay - 207.;
                let r = dx.hypot(dy);
                let halo = 0.11 * (1. - ((r - 90.5) / 226.25).clamp(0., 1.)).powi(2);
                let (mut rgb, mut alpha) = ([182., 195., 184.], halo);
                if r <= 181. {
                    let f = (((dx + 70.).hypot(dy + 80.) - 20.) / (181. * 1.2 - 20.)).clamp(0., 1.);
                    let (a, b, u) = if f < 0.65 {
                        ([197., 196., 173.], [137., 143., 145.], f / 0.65)
                    } else {
                        ([137., 143., 145.], [80., 94., 113.], (f - 0.65) / 0.35)
                    };
                    rgb = std::array::from_fn(|i| a[i] + (b[i] - a[i]) * u);
                    let tx = (((dx + 181.) / 362.) * (haze.width() - 1) as f64).clamp(0., (haze.width() - 1) as f64) as u32;
                    let ty = (((dy + 181.) / 362.) * (haze.height() - 1) as f64).clamp(0., (haze.height() - 1) as f64) as u32;
                    let texture = haze.get_pixel(tx, ty)[3] as f64 / 255. * 0.22;
                    for i in 0..3 {
                        rgb[i] = rgb[i] * (1. - texture) + [83., 100., 121.][i] * texture;
                    }
                    for i in 0..15 {
                        let angle = i as f64 * 2.399;
                        let offset = (35 + (i * 31) % 120) as f64;
                        let radius = (8 + (i * 7) % 23) as f64;
                        let d = (dx - angle.cos() * offset).hypot(dy - angle.sin() * offset * 0.8) / radius;
                        let a = 0.16 * (1. - d).clamp(0., 1.);
                        for k in 0..3 {
                            rgb[k] = rgb[k] * (1. - a) + [62., 74., 88.][k] * a;
                        }
                    }
                    alpha = super::smooth(181., 179., r);
                }
                // Use the same authoritative landmark coverage and fixed art transform.
                // The entire event, including scattering, remains behind its opaque pixels.
                let u = (ax - 1110.) / 650.;
                let v = (ay - 150.) / 281.8359375;
                if id == "sky/moon" && (0. ..1.).contains(&u) && (0. ..1.).contains(&v) {
                    alpha *= 1.
                        - aqueduct.get_pixel((u * aqueduct.width() as f64) as u32, (v * aqueduct.height() as f64) as u32)[3] as f64 / 255.;
                }
                *pixel = Rgba([rgb[0] as u8, rgb[1] as u8, rgb[2] as u8, (alpha * 255.) as u8]);
            }
            Some(out)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn generated_coverage_is_finite_and_landmarks_occlude_events() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/atmosphere");
        let masked = build("sky/moon", &root).unwrap();
        let open = build("sky/moon-open", &root).unwrap();
        assert!(masked.pixels().zip(open.pixels()).any(|(a, b)| a[3] < b[3]));
        for id in ["sky/moon", "sky/silver", "sky/white"] {
            let a = build(id, &root).unwrap();
            let b = build(id, &root).unwrap();
            assert_eq!(a, b);
            assert!(a.pixels().any(|p| p[3] > 0));
            assert!(a.pixels().any(|p| p[3] == 0));
            assert!(a.as_raw().len() <= 1024 * 1024);
        }
    }
}
