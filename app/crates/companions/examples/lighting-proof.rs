//! Verify native GPU captures, then optionally encode the wisp recording.
//! cargo run --release -p companions --features selftest --example lighting-proof -- /tmp/lighting-shots
use image::{
    Delay, Frame, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
};
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = PathBuf::from(env::args().nth(1).ok_or("capture directory required")?);
    let full = image::open(root.join("lighting-dusk.png"))?.into_rgba8();
    let ambient = image::open(root.join("lighting-ambient.png"))?.into_rgba8();
    let off = image::open(root.join("lighting-off.png"))?.into_rgba8();
    assert_eq!(full.dimensions(), ambient.dimensions());
    assert_eq!(full.dimensions(), off.dimensions());
    let scale = full.width() as f64 / 1180.;
    let capture_camera = |name: &str| -> Vec<f64> {
        fs::read_to_string(root.join(format!("{name}.log")))
            .unwrap()
            .lines()
            .find_map(|line| line.strip_prefix("lighting-camera: "))
            .expect("native capture camera")
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect()
    };
    let camera = capture_camera("lighting-dusk");
    assert_eq!(camera.len(), 5);
    assert_eq!(camera, capture_camera("lighting-ambient"));
    assert_eq!(camera, capture_camera("lighting-off"));
    let screen = |x: f64, y: f64| (x * camera[2] - camera[0] + camera[3], y * camera[2] - camera[1] + camera[4]);
    let rect = |x0: f64, y0: f64, x1: f64, y1: f64| {
        [(x0 * scale).round() as u32, (y0 * scale).round() as u32, (x1 * scale).round() as u32, (y1 * scale).round() as u32]
    };
    let world = |r: [f64; 4]| {
        let (x0, y0) = screen(r[0], r[1]);
        let (x1, y1) = screen(r[2], r[3]);
        rect(x0, y0, x1, y1)
    };
    let delta = |a: &RgbaImage, b: &RgbaImage, r: [u32; 4]| {
        let (mut signed, mut absolute, mut count) = (0., 0., 0.);
        for y in r[1]..r[3] {
            for x in r[0]..r[2] {
                for channel in 0..3 {
                    let d = a.get_pixel(x, y)[channel] as f64 - b.get_pixel(x, y)[channel] as f64;
                    signed += d;
                    absolute += d.abs();
                    count += 1.;
                }
            }
        }
        (signed / count, absolute / count)
    };
    for (name, r) in
        [("tree", [-358., -130., -335., -85.]), ("ground", [-160., 110., -139., 128.]), ("companion", [-190., -109., -158., -55.])]
    {
        let (lift, change) = delta(&full, &ambient, world(r));
        println!("{name}: local-light brightness lift {lift:.2}/255, absolute change {change:.2}");
        assert!(lift > 0.5, "{name} receives no real world illumination");
    }
    let toolbar = rect(0., 800., 1180., 860.);
    assert_eq!(delta(&full, &ambient, toolbar).1, 0., "lighting altered toolbar pixels");
    let label = world([-277., -54., -229., -46.]);
    assert_eq!(delta(&full, &ambient, label).1, 0., "lighting altered the Tavern label");
    assert!(delta(&ambient, &off, world([250., 30., 280., 55.])).0 < -3., "ambient preset did not darken the world");
    println!("UI pixels unchanged; ambient affects the actual world.");
    assert_eq!(delta(&full, &ambient, world([-66., -279., -54., -259.])).1, 0., "portal interior was illuminated");
    // Check opaque character pixels as well as regions: brighter surrounding
    // grass cannot disguise an accidentally unlit actor sprite.
    let sprite = image::open(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../mod/companion/walks/mina/down-0.png"))?.into_rgba8();
    let character_delta = |a: &RgbaImage, b: &RgbaImage| {
        let (mut sum, mut count) = (0., 0.);
        for (x, y, p) in sprite.enumerate_pixels().filter(|(_, _, p)| p[3] > 240) {
            let _ = p;
            let wx = -205. + (x as f64 + 0.5) * 72. / sprite.width() as f64;
            let wy = -125. + (y as f64 + 0.5) * 72. / sprite.width() as f64;
            let (sx, sy) = screen(wx, wy);
            let (sx, sy) = ((sx * scale).floor() as u32, (sy * scale).floor() as u32);
            for c in 0..3 {
                sum += a.get_pixel(sx, sy)[c] as f64 - b.get_pixel(sx, sy)[c] as f64;
                count += 1.;
            }
        }
        sum / count
    };
    let lift = character_delta(&full, &ambient);
    println!("Opaque companion pixels: brightness lift {lift:.2}/255");
    assert!(lift > 1.);
    if let Some(before) = env::args().nth(2) {
        let before = image::open(PathBuf::from(before).join("lighting-dusk.png"))?.into_rgba8();
        assert_eq!(full.dimensions(), before.dimensions());
        for (name, r) in [
            ("tree", world([-358., -130., -335., -85.])),
            ("ground", world([-160., 110., -139., 128.])),
            ("companion", world([-190., -109., -158., -55.])),
            ("toolbar", toolbar),
        ] {
            let change = delta(&full, &before, r).1;
            println!("Before/after {name}: mean channel difference {change:.5}/255");
            assert!(change <= 0.01, "optimization changed {name} appearance");
        }
    }
    let frames_dir = root.join("wisp-frames");
    if frames_dir.exists() {
        let mut paths: Vec<_> = fs::read_dir(frames_dir)?
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|s| s == "png"))
            .collect();
        paths.sort();
        assert!(paths.len() >= 8, "recording too short");
        let frames: Vec<_> = paths.iter().map(|p| image::open(p).unwrap().into_rgba8()).collect();
        for (name, r) in
            [("tree", [-358., -130., -335., -85.]), ("ground", [-120., -95., -65., -60.]), ("companion", [-190., -85., -158., -55.])]
        {
            let variation = frames.iter().map(|f| delta(f, &frames[0], world(r)).0).fold(0., f64::max);
            println!("moving wisp · {name}: peak illumination change {variation:.2}/255");
            assert!(variation > 0.5, "moving wisp failed to illuminate {name}");
        }
        let lift = frames.iter().map(|f| character_delta(f, &frames[0])).fold(0., f64::max);
        println!("moving wisp · opaque companion pixels: peak brightness lift {lift:.2}/255");
        assert!(lift > 1.);
        let file = fs::File::create(root.join("lighting-wisp.gif"))?;
        let mut gif = GifEncoder::new_with_speed(file, 10);
        gif.set_repeat(Repeat::Infinite)?;
        for img in frames {
            let small = image::imageops::resize(&img, 1180, 860, image::imageops::FilterType::Nearest);
            gif.encode_frame(Frame::from_parts(small, 0, 0, Delay::from_numer_denom_ms(160, 1)))?;
        }
        println!("Saved {}", root.join("lighting-wisp.gif").display());
    }
    Ok(())
}
