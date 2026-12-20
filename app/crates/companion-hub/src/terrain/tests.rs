use super::*;
use std::collections::HashSet;

fn fixtures() -> (Catalogue, Renderer) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let cat = Catalogue::parse(&std::fs::read_to_string(root.join("biomes.json")).unwrap()).unwrap();
    let renderer = Renderer::load(&root.join("terrain"), &cat).unwrap();
    (cat, renderer)
}

#[test]
fn authored_materials_and_fallbacks_load_on_the_same_grid() {
    let (cat, r) = fixtures();
    assert_eq!(r.pixel_size, 2.);
    for b in &cat.biomes {
        assert!(r.materials.contains_key(&b.id));
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/terrain");
    let config: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(root.join("materials.json")).unwrap()).unwrap();
    for key in std::iter::once("hearth").chain(cat.biomes.iter().filter(|b| b.id != "forest").map(|b| b.id.as_str())) {
        // A missing mapping must not silently substitute the tinted fallback.
        let folder = config["materials"][key].as_str().expect("authored biome mapping");
        let m = &r.materials[key];
        let original = image::open(root.join(folder).join("ground/ground_00.png")).unwrap().into_rgba8();
        assert_eq!(m.tile("ground/ground_00.png"), &original, "{key}: authored material");
        assert!(m.tile("ground/ground_00.png").pixels().all(|p| p[3] == 255));
        assert!(m.tile("island_outline/corners_00.png").pixels().all(|p| p[3] == 0));
    }
}

#[test]
fn raster_does_not_change_geometry_and_has_no_antialiased_silhouette() {
    let (_, r) = fixtures();
    let recipe = Recipe {
        seed: 42,
        anchor: [0., 0.],
        depth_scale: 1.,
        material: "desert".into(),
        outline: vec![[0., 0.], [64., 0.], [64., 64.], [0., 64.]],
        rock: vec![],
        cliff_depth: None,
        clearings: vec![],
        contacts: vec![],
    };
    let shape = recipe.outline.clone();
    let a = r.render(&recipe);
    assert_eq!(recipe.outline, shape);
    assert_eq!(a.origin, [0., 0.]);
    assert_eq!(a.size, [32, 32]);
    assert!(a.image().pixels().all(|p| p[3] == 255));
    assert_eq!(a.image(), r.render(&recipe).image());
}

#[test]
fn all_biomes_have_distinct_textured_cliffs_and_stable_results() {
    let (cat, r) = fixtures();
    let t = Terrain { project: "terrain-test".into(), x: 0., y: 0., r: 430., camps: vec![] };
    let base = crate::islands::island_base(&t);
    let mut outputs = vec![];
    for biome in &cat.biomes {
        let id = &biome.id;
        let recipe = Recipe::project(&t, &base, biome);
        let a = r.render(&recipe);
        let image = a.image();
        let cliff: HashSet<_> = image.enumerate_pixels().filter(|(_, y, p)| *y > 420 && p[3] > 0).map(|(_, _, p)| p.0).collect();
        assert!(cliff.len() > 24, "{id}: cliff must have geological detail");
        assert!(image.pixels().all(|p| p[3] == 0 || p[3] == 255));
        assert!(a.chunks.iter().all(|c| c.pixels.width() <= CHUNK && c.pixels.height() <= CHUNK));
        assert_eq!(image, r.render(&recipe).image());
        outputs.push(image);
    }
    for (i, output) in outputs.iter().enumerate() {
        assert!(outputs[..i].iter().all(|previous| previous != output), "{} must have a distinct material", cat.biomes[i].id);
    }
}

#[test]
fn undersides_extend_the_cliff_without_repainting_walkable_ground() {
    use crate::satellite::{Description, Family, Projection, contains_polygon};
    let (cat, mut renderer) = fixtures();
    let shape = Description::with_family(3918688606, Family::Ridge);
    for r in [200., 430., 700.] {
        let t = Terrain { project: "hanging".into(), x: 0., y: 0., r, camps: vec![] };
        for biome in &cat.biomes {
            let plan = shape.plan_projected(&t, biome, &cat, Projection::default());
            let recipe = Recipe::satellite(&t, &plan, biome, Projection::default());
            let with = renderer.render(&recipe);
            let art = renderer.undersides.remove(&biome.id).unwrap();
            let plain = renderer.render(&recipe).image();
            renderer.undersides.insert(biome.id.clone(), art);
            let mut hanging = false;
            for (x, y, p) in with.image().enumerate_pixels() {
                let old = plain.get_pixel_checked(x, y).copied().unwrap_or(Rgba([0; 4]));
                if *p == old {
                    continue;
                }
                let at = [with.origin[0] + (x as f64 + 0.5) * with.pixel_size, with.origin[1] + (y as f64 + 0.5) * with.pixel_size];
                assert!(!contains_polygon(&recipe.outline, at), "{} covered ground at {at:?}", biome.id);
                hanging |= old[3] == 0 && p[3] > 0;
            }
            assert!(hanging, "{} buried in the cliff at radius {r}", biome.id);
        }
    }
}

#[test]
fn wide_cliffs_carry_art_on_both_sides_and_streams_start_at_the_outlets() {
    let (cat, renderer) = fixtures();
    for biome in &cat.biomes {
        let recipe = Recipe {
            seed: 77,
            anchor: [1200., 0.],
            material: biome.id.clone(),
            depth_scale: 1.,
            cliff_depth: Some(64.),
            outline: vec![[0., 0.], [2400., 0.], [2400., 80.], [0., 80.]],
            rock: vec![],
            clearings: vec![],
            contacts: vec![],
        };
        let raster = renderer.render(&recipe);
        let image = raster.image();
        let mut outer = [false; 2];
        for (x, y, p) in image.enumerate_pixels() {
            let x = raster.origin[0] + x as f64 * raster.pixel_size;
            if p[3] > 0 && raster.origin[1] + y as f64 * raster.pixel_size > 80. + 64. * 1.55 {
                outer[0] |= x < 700.;
                outer[1] |= x > 1700.;
            }
        }
        assert!(outer[0] && outer[1], "{} leaves a bare wing", biome.id);
        let expected = match biome.id.as_str() {
            "forest" => Some(Liquid::Water),
            "cyberpunk_city" => Some(Liquid::Ooze),
            _ => None,
        };
        assert_eq!(raster.streams.first().map(|s| s.liquid), expected);
        for stream in raster.streams {
            let [x, y] = std::array::from_fn(|i| ((stream.at[i] + recipe.anchor[i] - raster.origin[i]) / raster.pixel_size).round() as u32);
            assert!(image[(x, y)][3] > 0, "detached {:?} at {x},{y}", stream.liquid);
            let frame = |ms, still| stream.liquid.texture(stream.frame(ms, still));
            assert_ne!(frame(0, false), frame(241, false));
            assert_eq!(frame(0, true), frame(241, true));
        }
    }
}

#[test]
fn recessed_ledges_have_cliffs_without_filling_the_entire_notch() {
    let (_, renderer) = fixtures();
    let recipe = Recipe {
        seed: 3918688606,
        anchor: [0., 0.],
        depth_scale: 1.,
        material: "poison_swamp".into(),
        outline: vec![[0., 0.], [120., 0.], [120., 20.], [40., 20.], [40., 80.], [120., 80.], [120., 100.], [0., 100.]],
        rock: vec![],
        cliff_depth: Some(12.),
        clearings: vec![],
        contacts: vec![],
    };
    let raster = renderer.render(&recipe);
    let image = raster.image();
    let alpha = |x: f64, y: f64| {
        image.get_pixel(((x - raster.origin[0]) / raster.pixel_size) as u32, ((y - raster.origin[1]) / raster.pixel_size) as u32)[3]
    };
    assert_eq!(alpha(90., 24.), 255, "rear ledge needs a cliff");
    assert_eq!(alpha(90., 104.), 255, "front ledge needs a cliff");
    assert_eq!(alpha(90., 60.), 0, "retain the real void beyond the rear cliff's depth");
    assert_eq!(alpha(122., 24.), 0, "never extend the island sideways");
}

#[test]
fn reported_swamp_shape_has_supported_edges_across_growth_and_biomes() {
    use crate::satellite::{Description, Family, Projection, contains_polygon};
    let (cat, renderer) = fixtures();
    let shape = Description::with_family(3918688606, Family::Ridge);
    for radius in [200., 350., 500., 700.] {
        let terrain = Terrain { project: "cliff-regression".into(), x: 0., y: 0., r: radius, camps: vec![] };
        for biome in &cat.biomes {
            let plan = shape.plan_projected(&terrain, biome, &cat, Projection::default());
            let outline = plan.outline.clone();
            let recipe = Recipe::satellite(&terrain, &plan, biome, Projection::default());
            let raster = renderer.render(&recipe);
            let image = raster.image();
            for x in 0..image.width() {
                for y in 0..image.height() - 3 {
                    let point = |yy: u32| {
                        [raster.origin[0] + (x as f64 + 0.5) * raster.pixel_size, raster.origin[1] + (yy as f64 + 0.5) * raster.pixel_size]
                    };
                    if contains_polygon(&recipe.outline, point(y)) && !contains_polygon(&recipe.outline, point(y + 1)) {
                        for dy in 1..=3 {
                            assert_eq!(image.get_pixel(x, y + dy)[3], 255, "{} radius={radius}, edge=({x},{y})", biome.id);
                        }
                    }
                }
            }
            assert_eq!(plan.outline, outline, "cliffs must not change top/navigation geometry");
        }
    }
}
