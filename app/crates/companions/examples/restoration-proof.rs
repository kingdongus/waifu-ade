//! Controlled native ON/OFF receiver proof; coordinates refer to the 1180×860 logical viewport at 2×.
use image::{Rgba, RgbaImage};
use serde_json::json;
use std::{env, fs, path::PathBuf};
fn linear(v: u8) -> f64 {
    let v = v as f64 / 255.;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}
fn delta(a: &RgbaImage, b: &RgbaImage, r: [u32; 4]) -> (f64, f64) {
    let (mut lum, mut rgb, mut n) = (0., 0., 0.);
    for y in r[1]..r[3] {
        for x in r[0]..r[2] {
            let (a, b) = (a.get_pixel(x, y), b.get_pixel(x, y));
            for c in 0..3 {
                lum += [0.2126, 0.7152, 0.0722][c] * (linear(a[c]) - linear(b[c]));
                rgb += (a[c] as f64 - b[c] as f64) / 3.;
            }
            n += 1.;
        }
    }
    (lum / n, rgb / n)
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env::args().nth(1).expect("capture directory"));
    let mut results = vec![];
    for (id, receiver, control) in [
        ("beacon", [1120, 902, 1138, 912], [1030, 910, 1050, 920]),
        ("archive", [1604, 695, 1628, 703], [1540, 708, 1560, 718]),
        ("guide", [1692, 875, 1712, 883], [1740, 900, 1760, 910]),
        ("spire", [1165, 901, 1195, 909], [1050, 930, 1070, 940]),
    ] {
        let on = image::open(root.join(format!("restoration-{id}-on.png")))?.into_rgba8();
        let off = image::open(root.join(format!("restoration-{id}-off.png")))?.into_rgba8();
        assert_eq!(on.dimensions(), (2360, 1720), "fixed review viewport required");
        assert_eq!(on.dimensions(), off.dimensions());
        let camera = |state: &str| {
            let log = fs::read_to_string(root.join(format!("restoration-{id}-{state}.log"))).unwrap();
            log.split("camera=(").nth(1).unwrap().split(')').next().unwrap().to_owned()
        };
        assert_eq!(camera("on"), camera("off"), "camera changed between captures");
        for bounds in [control, [400, 300, 440, 340], [0, 1600, 2360, 1720]] {
            for y in bounds[1]..bounds[3] {
                for x in bounds[0]..bounds[2] {
                    assert_eq!(on.get_pixel(x, y), off.get_pixel(x, y), "{id}: control pixel changed at {x},{y}");
                }
            }
        }
        let mut detail = RgbaImage::new(720, 180);
        for (i, img) in [&off, &on].into_iter().enumerate() {
            let crop = image::imageops::crop_imm(img, receiver[0] - 100, receiver[1] - 110, 360, 180).to_image();
            image::imageops::replace(&mut detail, &crop, i as i64 * 360, 0);
        }
        detail.save(root.join(format!("restoration-{id}-detail-off-on.png")))?;
        let mut diff = RgbaImage::new(on.width(), on.height());
        for ((d, a), b) in diff.pixels_mut().zip(on.pixels()).zip(off.pixels()) {
            *d = Rgba([a[0].abs_diff(b[0]), a[1].abs_diff(b[1]), a[2].abs_diff(b[2]), 255]);
        }
        diff.save(root.join(format!("restoration-{id}-difference.png")))?;
        let r = delta(&on, &off, receiver);
        let c = delta(&on, &off, control);
        let void = delta(&on, &off, [400, 300, 440, 340]);
        let ui = delta(&on, &off, [0, 1600, 2360, 1720]);
        println!(
            "{id}: receiver linear luminance {:.6}, RGB lift {:.3}/255; control {:.6}, void {:.6}, UI {:.6}",
            r.0, r.1, c.0, void.0, ui.0
        );
        results.push(json!({"emitter":id,"receiver":receiver,"control":control,"linear_luminance_delta":r.0,"mean_rgb_lift":r.1,"control_delta":c.0,"void_delta":void.0,"ui_delta":ui.0}));
    }
    fs::write(root.join("receiver-metrics.json"), serde_json::to_string_pretty(&results)?)?;
    for r in &results {
        assert!(r["linear_luminance_delta"].as_f64().unwrap() > 0.0003, "receiver: {r}");
        assert!(r["mean_rgb_lift"].as_f64().unwrap() > 1., "imperceptible receiver: {r}");
        for key in ["control_delta", "void_delta", "ui_delta"] {
            assert!(r[key].as_f64().unwrap().abs() < 0.00001, "{key}: {r}");
        }
    }
    let biomes = [
        "poison_swamp",
        "ashen_cathedral",
        "dreamscape",
        "abyssal_seafloor",
        "clockwork_garden",
        "flesh_garden",
        "crypt",
        "volcano",
        "cyberpunk_city",
        "ancient_ruins",
        "desert",
        "crystal_cavern",
        "cave",
        "forest",
    ];
    if biomes.iter().all(|b| root.join(format!("restoration-{b}-night.png")).exists()) {
        let mut sheet = RgbaImage::new(2400, 2275);
        for (row, biome) in biomes.iter().enumerate() {
            for (time, preset) in ["day", "night"].iter().enumerate() {
                let image = image::open(root.join(format!("restoration-{biome}-{preset}.png")))?.into_rgba8();
                let crop = image::imageops::crop_imm(&image, 600, 650, 1200, 650).to_image();
                let crop = image::imageops::resize(&crop, 600, 325, image::imageops::FilterType::Nearest);
                let index = row * 2 + time;
                image::imageops::replace(&mut sheet, &crop, (index % 4 * 600) as i64, (index / 4 * 325) as i64);
            }
        }
        sheet.save(root.join("biomes-day-night.png"))?;
        fs::write(root.join("biomes-day-night-order.txt"), biomes.join("\n"))?;
    }
    Ok(())
}
