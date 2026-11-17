//! app/assets/biomes.json is edited by hand and names images by path and size: every one of
//! them must be there, as large as the catalogue says, with its anchor and bounds inside it.

use companion_hub::islands::Catalogue;
use std::path::Path;

#[test]
fn every_image_the_biome_catalogue_names_exists_at_the_size_it_says() {
    let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets");
    let catalogue = Catalogue::parse(&std::fs::read_to_string(assets.join("biomes.json")).unwrap()).unwrap();
    assert_eq!(catalogue.biomes.len(), 14);
    let mut checked = 0;
    for biome in &catalogue.biomes {
        assert!(!biome.flora.is_empty(), "{} has no flora", biome.id);
        for asset in biome.flora.iter().chain(&biome.fauna) {
            let path = assets.join(&asset.file);
            let (width, height) = image::image_dimensions(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            assert_eq!((f64::from(width), f64::from(height)), (asset.width, asset.height), "{}", asset.file);
            let [x, y, w, h] = asset.bounds;
            assert!(x >= 0. && y >= 0. && x + w <= asset.width && y + h <= asset.height, "{}: bounds outside the image", asset.file);
            let [ax, ay] = asset.anchor;
            assert!((0. ..=asset.width).contains(&ax) && (0. ..=asset.height).contains(&ay), "{}: anchor outside the image", asset.file);
            checked += 1;
        }
    }
    assert!(checked > 300, "only {checked} images checked");
}
