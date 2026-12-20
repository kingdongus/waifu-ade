//! Same native terrain recipe, fixed camera scale and UV origin for art review.
use companion_hub::{
    identity::{Field, Kind},
    islands::Catalogue,
    satellite::{Description, Family, Projection, contains_polygon},
    terrain::{Liquid, Recipe, Renderer},
    world::{Pt, Terrain},
};
use image::{
    Rgba, RgbaImage,
    imageops::{FilterType, overlay, resize},
};
use std::path::Path;

fn main() {
    let name = std::env::args().nth(1).expect("biome");
    let kind = Kind::of(&name).expect("implemented biome");
    let output = std::env::args().nth(2).expect("output directory");
    let output = Path::new(&output);
    std::fs::create_dir_all(output).unwrap();
    let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cat = Catalogue::parse(&std::fs::read_to_string(app.join("assets/biomes.json")).unwrap()).unwrap();
    let biome = cat.biomes.iter().find(|b| b.id == name).unwrap();
    let renderer = Renderer::load(&app.join("assets/terrain"), &cat).unwrap();
    // Leave room below the cliff for the full hanging silhouette.
    const HEIGHT: u32 = 540;
    let mut proof = RgbaImage::new(1800, 3 * HEIGHT);
    for (row, seeds, radii) in [(0, [491; 3], [180., 340., 500.]), (1, [7, 491, 11903], [340.; 3]), (2, [7, 491, 11903], [340.; 3])] {
        for col in 0..3 {
            let seed = seeds[col];
            let r = radii[col];
            let desc = Description::with_family(seed, Family::Shelf);
            let field = Field::new(kind, seed);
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
                        *c = [Rgba([121, 104, 77, 255]), Rgba([65, 112, 83, 255]), Rgba([177, 144, 87, 255]), Rgba([93, 96, 139, 255])]
                            [field.material(p)];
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
            for stream in &raster.streams {
                let s = stream.scale * scale;
                let w = (Liquid::WIDTH as f64 * s).round() as u32;
                let h = (Liquid::HEIGHT as f64 * s).round() as u32;
                let texture = stream.liquid.texture(stream.frame(0, true));
                overlay(
                    &mut scene,
                    &resize(&texture, w, h, FilterType::Nearest),
                    (300. + stream.at[0] * scale - w as f64 / 2.).round() as i64,
                    (180. + stream.at[1] * scale).round() as i64,
                );
            }
            if row < 2 {
                for bank in field.edges(&plan.outline, r) {
                    let art = image::open(app.join("assets/terrain/identities").join(kind.id()).join(&bank.asset.path)).unwrap();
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
    proof.save(output.join("terrain-and-features.png")).unwrap();
    image::imageops::grayscale(&proof).save(output.join("grayscale.png")).unwrap();
    let mut alpha = RgbaImage::new(512, 256);
    for (i, p) in alpha.pixels_mut().enumerate() {
        *p = if i / 512 < 128 { Rgba([232, 232, 224, 255]) } else { Rgba([12, 16, 24, 255]) };
    }
    let manifest: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(app.join("assets/terrain/identities").join(kind.id()).join("asset_manifest.json")).unwrap(),
    )
    .unwrap();
    for (i, a) in manifest["assets"].as_array().unwrap()[4..].iter().enumerate() {
        let img =
            image::open(app.join("assets/terrain/identities").join(kind.id()).join(a["path"].as_str().unwrap())).unwrap().into_rgba8();
        overlay(&mut alpha, &img, (i * 128) as i64, 0);
        overlay(&mut alpha, &img, (i * 128) as i64, 128);
    }
    alpha.save(output.join("edge-alpha.png")).unwrap();
}
