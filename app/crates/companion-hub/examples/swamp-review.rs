//! Same native terrain recipe, fixed camera scale and UV origin for art review.
use companion_hub::{
    islands::Catalogue,
    satellite::{Description, Family, Projection, contains_polygon},
    swamp::{ACTOR_CLEARANCE, Field, Ground},
    terrain::{Recipe, Renderer},
    world::{Pt, Terrain},
};
use image::{
    Rgba, RgbaImage,
    imageops::{FilterType, overlay, resize},
};
use std::path::Path;

fn main() {
    let output = std::env::args().nth(1).expect("output directory");
    let output = Path::new(&output);
    std::fs::create_dir_all(output).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cat = Catalogue::parse(&std::fs::read_to_string(app.join("assets/biomes.json")).unwrap()).unwrap();
    let biome = cat.biomes.iter().find(|b| b.id == "poison_swamp").unwrap();
    let renderer = Renderer::load(&app.join("assets/terrain"), &cat).unwrap();
    // Leave room below the cliff for the full hanging silhouette.
    const HEIGHT: u32 = 540;
    let mut proof = RgbaImage::new(1800, 3 * HEIGHT);
    for (row, seeds, radii) in [(0, [491; 3], [180., 340., 500.]), (1, [7, 491, 11903], [340.; 3]), (2, [7, 491, 11903], [340.; 3])] {
        for col in 0..3 {
            let seed = seeds[col];
            let r = radii[col];
            let desc = Description::with_family(seed, Family::Shelf);
            let field = Field::new(seed);
            let t = Terrain { project: "review".into(), x: 0., y: 0., r, camps: vec![] };
            let plan = desc.plan_projected(&t, biome, &cat, Projection::default());
            let recipe = Recipe::satellite(&t, &plan, biome, Projection::default());
            let raster = renderer.render(&recipe);
            let mut pixels = raster.image();
            if row == 2 {
                for (x, y, c) in pixels.enumerate_pixels_mut() {
                    let at =
                        [raster.origin[0] + (x as f64 + 0.5) * raster.pixel_size, raster.origin[1] + (y as f64 + 0.5) * raster.pixel_size];
                    if contains_polygon(&recipe.outline, at) {
                        let p = Pt { x: at[0] - r, y: (at[1] - r) / 0.6 };
                        *c = match field.material(p) {
                            Ground::Water => Rgba([24, 67, 83, 255]),
                            Ground::Silt => Rgba([153, 124, 71, 255]),
                            _ if p.x.hypot(p.y) < 72. => Rgba([165, 202, 152, 255]),
                            _ if field.dry(p, ACTOR_CLEARANCE) => Rgba([88, 123, 77, 255]),
                            _ => Rgba([89, 73, 79, 255]),
                        };
                    }
                }
            }
            let scale = 0.55;
            let origin = [300. - r * scale, 180. - r * scale];
            let mut scene = RgbaImage::from_pixel(600, HEIGHT, Rgba([15, 19, 29, 255]));
            let ground = resize(
                &pixels,
                (pixels.width() as f64 * raster.pixel_size * scale).round() as u32,
                (pixels.height() as f64 * raster.pixel_size * scale).round() as u32,
                FilterType::Nearest,
            );
            overlay(
                &mut scene,
                &ground,
                (origin[0] + raster.origin[0] * scale).round() as i64,
                (origin[1] + raster.origin[1] * scale).round() as i64,
            );
            if row < 2 {
                for bank in field.banks(&plan.outline, r) {
                    let art = image::open(app.join("assets/terrain/swamp_identity").join(&bank.asset.path)).unwrap();
                    let size = (128. * bank.scale * scale).round() as u32;
                    let art = resize(&art.to_rgba8(), size, size, FilterType::Nearest);
                    overlay(
                        &mut scene,
                        &art,
                        (300. + bank.at.x * scale - bank.asset.anchor[0] * bank.scale * scale).round() as i64,
                        (180. + bank.at.y * 0.6 * scale - bank.asset.anchor[1] * bank.scale * scale).round() as i64,
                    );
                }
            }
            scene.save(output.join(format!("{row}-{col}.png"))).unwrap();
            overlay(&mut proof, &scene, (col * 600) as i64, row as i64 * i64::from(HEIGHT));
        }
    }
    proof.save(output.join("swamp-terrain-and-navigation.png")).unwrap();
    image::imageops::grayscale(&proof).save(output.join("swamp-grayscale.png")).unwrap();
    let mut measurements = vec![];
    for seed in 0..20 {
        let desc = Description::with_family(seed, Family::Shelf);
        let field = Field::new(seed);
        for r in [180., 340., 500.] {
            let t = Terrain { project: "review".into(), x: 0., y: 0., r, camps: vec![] };
            let outline = desc.outline(&t, "poison_swamp");
            let (mut total, mut wet) = (0, 0);
            for y in (-550..550).step_by(4) {
                for x in (-550..550).step_by(4) {
                    let p = Pt { x: x as f64, y: y as f64 };
                    if contains_polygon(&outline, [p.x + r, p.y + r]) {
                        total += 1;
                        wet += usize::from(field.material(p) == Ground::Water);
                    }
                }
            }
            measurements.push(serde_json::json!({"seed":seed,"radius":r,"water_fraction":wet as f64 / total as f64}));
        }
    }
    std::fs::write(output.join("materials.json"), serde_json::to_vec_pretty(&measurements).unwrap()).unwrap();
}
