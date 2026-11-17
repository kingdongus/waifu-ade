//! Exact native capture checks, plus a day/night comparison contact sheet.
use image::{Rgba, RgbaImage, imageops};
use std::path::PathBuf;
fn main() {
    let root = PathBuf::from(std::env::args().nth(1).expect("capture directory"));
    let mut sheet = RgbaImage::new(1770, 860);
    let mut report = vec![];
    for (row, preset) in ["day", "night"].iter().enumerate() {
        let mut images = vec![];
        for (col, mode) in ["before", "depth", "combined"].iter().enumerate() {
            let img = image::open(root.join(format!("background-{preset}-{mode}.png"))).unwrap().into_rgba8();
            let thumb = imageops::resize(&img, 590, 430, imageops::FilterType::Triangle);
            imageops::overlay(&mut sheet, &thumb, col as i64 * 590, row as i64 * 430);
            images.push(img);
        }
        let mut changes = [0usize; 2];
        let mut foreground = 0usize;
        let mut diff = RgbaImage::new(images[0].width(), images[0].height());
        for (x, y, p) in images[0].enumerate_pixels() {
            // Fixed opaque ground, building, and menu/header interiors at the native 2× capture size.
            let protected = !(65..1584).contains(&y)
                || ((900..1350).contains(&x) && (720..880).contains(&y))
                || ((740..780).contains(&x) && (530..610).contains(&y))
                || ((1530..1630).contains(&x) && (540..600).contains(&y));
            for i in 1..3 {
                let different = *p != *images[i].get_pixel(x, y);
                changes[i - 1] += usize::from(different);
                assert!(!protected || !different, "{preset}: foreground changed at {x},{y} in pass {i}");
            }
            if protected {
                foreground += 1;
            }
            let q = images[2].get_pixel(x, y);
            diff.put_pixel(
                x,
                y,
                Rgba([
                    p[0].abs_diff(q[0]).saturating_mul(8),
                    p[1].abs_diff(q[1]).saturating_mul(8),
                    p[2].abs_diff(q[2]).saturating_mul(8),
                    255,
                ]),
            );
        }
        assert!(changes.iter().all(|n| *n > 0));
        assert_ne!(images[1], images[2], "veils must contribute");
        diff.save(root.join(format!("difference-{preset}-8x.png"))).unwrap();
        report.push(serde_json::json!({"preset":preset,"unchanged_protected_pixels":foreground,"changed_background_pixels":changes}));
    }
    sheet.save(root.join("comparison.png")).unwrap();
    std::fs::write(root.join("pixel-proof.json"), serde_json::to_string_pretty(&report).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}
