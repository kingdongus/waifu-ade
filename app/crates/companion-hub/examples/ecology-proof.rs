//! Offline alignment proof and contact sheets of real native smoke captures.
//! cargo run --manifest-path app/Cargo.toml -p companion-hub --example ecology-proof -- /tmp/ecology-final
use companion_hub::ecology::{catalogue, mix};
use image::{Rgba, RgbaImage, imageops};
use std::path::PathBuf;
fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "/tmp/ecology-final".into()));
    std::fs::create_dir_all(out.join("chains")).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../mod/companion");
    for (biome, profile) in &catalogue().biomes {
        for family in &profile.families {
            let frames: Vec<_> = family.frames.iter().map(|a| image::open(root.join(&a.file)).unwrap().into_rgba8()).collect();
            let refs: Vec<_> = frames.iter().collect();
            let columns = family.frames.len() * 2 - 1;
            let [w, h] = family.size;
            let mut sheet = RgbaImage::from_pixel((w + 16) * columns as u32, (h + 16) * 2, Rgba([25, 30, 36, 255]));
            for mirror in [false, true] {
                for column in 0..columns {
                    let mut weights = [0; 4];
                    weights[1 + column / 2] = if column % 2 == 0 { 32 } else { 16 };
                    if column % 2 != 0 {
                        weights[2 + column / 2] = 16;
                    }
                    let sprite = mix(family, &refs, weights, mirror);
                    let x = column as u32 * (w + 16) + 8;
                    let y = u32::from(mirror) * (h + 16) + 8;
                    imageops::overlay(&mut sheet, &sprite, x.into(), y.into());
                    let anchor = if mirror { w - 1 - family.anchor[0] as u32 } else { family.anchor[0] as u32 };
                    sheet.put_pixel(x + anchor, y + family.anchor[1] as u32, Rgba([80, 240, 240, 255]));
                }
            }
            sheet.save(out.join("chains").join(format!("{}.png", family.id.replace(':', "-")))).unwrap();
        }
        let mut sheet = RgbaImage::new(1440, 1050);
        let mut complete = true;
        for (row, seed) in ["birch", "fern", "moss"].iter().enumerate() {
            for (col, size) in ["small", "medium", "large"].iter().enumerate() {
                let path = out.join(seed).join(format!("ecology-{biome}-{size}.png"));
                if let Ok(img) = image::open(path) {
                    let img = img.resize_exact(480, 350, imageops::FilterType::Triangle).into_rgba8();
                    imageops::overlay(&mut sheet, &img, col as i64 * 480, row as i64 * 350);
                } else {
                    complete = false;
                }
            }
        }
        if complete {
            sheet.save(out.join(format!("review-{biome}.png"))).unwrap();
        }
    }
}
