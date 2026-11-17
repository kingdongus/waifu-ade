//! Deterministic render proof using the exact application terrain recipes and art.
use companion_hub::{
    islands::Catalogue,
    satellite::{Description, Family, Projection, contains_polygon},
    terrain::{Recipe, Renderer},
    world::Terrain,
};
use image::{
    Rgba, RgbaImage,
    imageops::{FilterType, overlay, resize},
};
use std::path::Path;
#[allow(clippy::too_many_arguments)]
fn tile(
    root: &Path,
    cat: &Catalogue,
    renderer: &Renderer,
    biome: &str,
    shape: &Description,
    r: f64,
    d: f64,
    art: bool,
    neutral: bool,
) -> RgbaImage {
    let b = cat.biomes.iter().find(|b| b.id == biome).unwrap();
    let t = Terrain { project: "review".into(), x: 0., y: 0., r, camps: vec![] };
    let plan = shape.plan_projected(&t, b, cat, Projection(d));
    let recipe = Recipe::satellite(&t, &plan, b, Projection(d));
    let raster = renderer.render(&recipe);
    let mut ground = raster.image();
    if neutral {
        for (x, y, p) in ground.enumerate_pixels_mut() {
            if p[3] > 0 {
                let top = contains_polygon(
                    &recipe.outline,
                    [raster.origin[0] + (x as f64 + 0.5) * raster.pixel_size, raster.origin[1] + (y as f64 + 0.5) * raster.pixel_size],
                );
                *p = if top {
                    Rgba([134, 142, 150, 255])
                } else {
                    let n = (p[0] as f64 * 0.15) as u8;
                    Rgba([52 + n, 59 + n, 68 + n, 255])
                };
            }
        }
    }
    let scale = 0.68;
    let mut out = RgbaImage::from_pixel(620, 430, Rgba([14, 18, 27, 255]));
    let origin = [310. - r * scale, 170. - r * scale];
    let ground = resize(
        &ground,
        (ground.width() as f64 * raster.pixel_size * scale).round() as u32,
        (ground.height() as f64 * raster.pixel_size * scale).round() as u32,
        FilterType::Nearest,
    );
    overlay(
        &mut out,
        &ground,
        (origin[0] + raster.origin[0] * scale).round() as i64,
        (origin[1] + raster.origin[1] * scale).round() as i64,
    );
    if art {
        for dec in &plan.decorations {
            let path = root.join("../mod/companion").join(&dec.asset);
            let image = image::open(&path).unwrap().into_rgba8();
            let sprite = resize(
                &image,
                (dec.placed.w * scale).round().max(1.) as u32,
                (dec.placed.h * scale).round().max(1.) as u32,
                FilterType::Nearest,
            );
            let y = r + (dec.placed.foot_y - r) * d - (dec.placed.foot_y - dec.placed.y);
            overlay(&mut out, &sprite, (origin[0] + dec.placed.x * scale).round() as i64, (origin[1] + y * scale).round() as i64);
        }
    }
    // Fixed local origin is visible in every extent/projection capture.
    for i in -5..=5 {
        out.put_pixel((310 + i) as u32, 170, Rgba([99, 216, 201, 255]));
        out.put_pixel(310, (170 + i) as u32, Rgba([99, 216, 201, 255]));
    }
    out
}
fn main() {
    let output = std::env::args().nth(1).expect("output directory");
    let output = Path::new(&output);
    std::fs::create_dir_all(output).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cat = Catalogue::parse(&std::fs::read_to_string(app.join("assets/biomes.json")).unwrap()).unwrap();
    let renderer = Renderer::load(&app.join("assets/terrain"), &cat).unwrap();
    let mut neutral = RgbaImage::new(620 * 3, 430 * 3);
    for (row, family) in [Family::Shoulder, Family::Ridge, Family::Shelf].iter().enumerate() {
        for (col, seed) in [7, 491, 11903].iter().enumerate() {
            let image = tile(&app, &cat, &renderer, "desert", &Description::with_family(*seed, *family), 260., 0.6, false, true);
            overlay(&mut neutral, &image, (col * 620) as i64, (row * 430) as i64);
        }
    }
    neutral.save(output.join("neutral-families.png")).unwrap();
    let shape = Description::with_family(491, Family::Shelf);
    let mut extents = RgbaImage::new(620 * 3, 430);
    for (i, r) in [150., 260., 400.].iter().enumerate() {
        overlay(&mut extents, &tile(&app, &cat, &renderer, "crystal_cavern", &shape, *r, 0.6, true, false), (i * 620) as i64, 0);
    }
    extents.save(output.join("extents.png")).unwrap();
    let mut all = RgbaImage::new(620 * 4, 430 * 4);
    for (i, b) in cat.biomes.iter().enumerate() {
        let image = tile(&app, &cat, &renderer, &b.id, &Description::new(&b.id), 260., 0.6, true, false);
        image.save(output.join(format!("{}.png", b.id))).unwrap();
        overlay(&mut all, &image, ((i % 4) * 620) as i64, ((i / 4) * 430) as i64);
    }
    all.save(output.join("all-biomes.png")).unwrap();
    let foundation =
        image::open(app.join("assets/hearth/sanctuary_v2/runtime/terrain/sanctuary_island_foundation.png")).unwrap().into_rgba8();
    let foundation = resize(
        &foundation,
        (foundation.width() as f64 * 0.84 * 0.68) as u32,
        (foundation.height() as f64 * 0.84 * 0.68) as u32,
        FilterType::Nearest,
    );
    let mut probes = RgbaImage::from_pixel(1400, 430 * 3, Rgba([14, 18, 27, 255]));
    for (i, d) in [0.55, 0.60, 0.65].iter().enumerate() {
        overlay(&mut probes, &foundation, 0, (i * 430) as i64);
        let mut image = tile(&app, &cat, &renderer, "desert", &shape, 260., *d, true, false);
        for (x, y, p) in image.enumerate_pixels_mut() {
            let (gx, gy) = ((x as f64 - 310.) / 0.68, (y as f64 - 170.) / 0.68 / d);
            if shape.contains(companion_hub::world::Pt { x: gx, y: gy }, 260., "desert", 4.)
                && (gx.rem_euclid(48.) < 1.5 || gy.rem_euclid(48.) < 1.5 || (gx.hypot(gy) - 64.).abs() < 1.5)
            {
                for c in 0..3 {
                    p[c] = (p[c] as f32 * 0.65 + [80., 220., 200.][c] * 0.35) as u8;
                }
            }
        }
        overlay(&mut probes, &image, 760, (i * 430) as i64);
    }
    probes.save(output.join("projection-probes.png")).unwrap();
}
