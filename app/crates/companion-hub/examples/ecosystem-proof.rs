//! Offline alignment proof and contact sheets of real native smoke captures.
//! cargo run --manifest-path app/Cargo.toml -p companion-hub --example ecosystem-proof -- /tmp/ecosystem-final
use companion_hub::{ecology::mix, ecosystem::catalogue};
use image::{Rgba, RgbaImage, imageops};
use std::path::PathBuf;
fn main() {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "/tmp/ecosystem-final".into()));
    std::fs::create_dir_all(out.join("chains")).unwrap();
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../mod/companion");
    let captures = std::env::args().nth(2).map(PathBuf::from);
    if let Some(captures) = captures {
        for size in ["small", "medium", "large"] {
            let mut sheet = RgbaImage::from_pixel(1920, 1400, Rgba([12, 14, 24, 255]));
            for (i, biome) in catalogue().biomes.keys().enumerate() {
                if let Ok(img) = image::open(captures.join(format!("ecology-{biome}-{size}.png"))) {
                    let thumb = img.resize_exact(480, 350, imageops::FilterType::Triangle).into_rgba8();
                    imageops::overlay(&mut sheet, &thumb, (i % 4) as i64 * 480, (i / 4) as i64 * 350);
                }
            }
            sheet.save(out.join(format!("review-{size}.png"))).unwrap();
        }
    }
    let cat = companion_hub::islands::Catalogue::parse(include_str!("../../../assets/biomes.json")).unwrap();
    let mut report = vec![];
    for biome in &cat.biomes {
        let mut migrated = 0;
        let mut landmarks = 0;
        let mut seed_example = None;
        let start = std::time::Instant::now();
        for seed in 0..40 {
            let label = format!("probe-{seed}");
            let shape = companion_hub::satellite::Description::new(&format!("ecology-review:{label}:/hearth-smoke/project-0"));
            let plan =
                shape.plan(&companion_hub::world::Terrain { project: "proof".into(), x: 0., y: 0., r: 700., camps: vec![] }, biome, &cat);
            migrated += plan.decorations.iter().filter(|d| d.ecosystem_origin.is_some()).count();
            let n = plan.decorations.iter().filter(|d| d.role == "landmark").count();
            landmarks += n;
            if n > 0 && seed_example.is_none() {
                seed_example = Some(label);
            }
        }
        assert!(landmarks > 0, "no reachable landmarks for {}", biome.id);
        report.push(serde_json::json!({"biome":biome.id,"sampled_seeds":40,"migrated":migrated,"landmarks":landmarks,"landmark_seed":seed_example,"mean_plan_us":start.elapsed().as_micros()/40}));
    }
    std::fs::write(out.join("placement-proof.json"), serde_json::to_string_pretty(&report).unwrap()).unwrap();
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
