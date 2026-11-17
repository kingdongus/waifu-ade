//! Native idle-light comparisons. Usage: idle-proof /tmp/idle-review
use image::{Rgba, RgbaImage, imageops};
use std::path::PathBuf;
fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("captures directory"));
    let mut owners = vec!["hearth".to_owned()];
    owners.extend(companion_hub::idle_illumination::catalogue().keys().cloned());
    let mut report = vec![];
    let mut gallery = RgbaImage::new(1770, 2150);
    for preset in ["day", "dusk", "night"] {
        let mut sheet = RgbaImage::new(1180, 430 * owners.len() as u32);
        for (row, owner) in owners.iter().enumerate() {
            let mut images = vec![];
            for (column, mode) in ["off", "on"].iter().enumerate() {
                let path = root.join(format!("idle-{owner}-{preset}-{mode}.png"));
                if !path.exists() {
                    continue;
                }
                let img = image::open(path).unwrap().into_rgba8();
                imageops::overlay(
                    &mut sheet,
                    &imageops::resize(&img, 590, 430, imageops::FilterType::Triangle),
                    column as i64 * 590,
                    row as i64 * 430,
                );
                if preset == "night" && mode == &"on" {
                    imageops::overlay(
                        &mut gallery,
                        &imageops::resize(&img, 590, 430, imageops::FilterType::Triangle),
                        (row % 3) as i64 * 590,
                        (row / 3) as i64 * 430,
                    );
                }
                images.push(img);
            }
            if images.len() != 2 {
                continue;
            }
            let mut changed = 0;
            let mut max_delta = 0;
            let mut diff = RgbaImage::new(images[0].width(), images[0].height());
            for (x, y, p) in images[0].enumerate_pixels() {
                let q = images[1].get_pixel(x, y);
                let delta = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap();
                changed += usize::from(delta > 0);
                max_delta = max_delta.max(delta);
                assert!(!(y < 65 || (y >= 1584 && x > 1650)) || p == q, "UI changed {owner} {preset} {x},{y}");
                diff.put_pixel(x, y, Rgba([delta.saturating_mul(4), delta.saturating_mul(4), delta.saturating_mul(4), 255]));
            }
            assert!(changed > 0, "idle light had no effect: {owner} {preset}");
            assert!(changed < images[0].width() as usize * images[0].height() as usize / 4, "nonlocal change: {owner} {preset}");
            diff.save(root.join(format!("idle-{owner}-{preset}-difference.png"))).unwrap();
            report.push(serde_json::json!({"owner":owner,"preset":preset,"changed_pixels":changed,"max_delta":max_delta}));
        }
        sheet.save(root.join(format!("comparison-{preset}.png"))).unwrap();
        if preset == "night" {
            imageops::crop_imm(&sheet, 0, 0, 1180, 430).to_image().save(root.join("hearth-comparison.png")).unwrap();
        }
    }
    gallery.save(root.join("night-gallery.png")).unwrap();
    std::fs::write(root.join("pixel-proof.json"), serde_json::to_string_pretty(&report).unwrap()).unwrap();
    println!("{} fixed-camera pairs verified", report.len());
}
