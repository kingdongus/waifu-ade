//! Verify the assets the native renderer actually loads, including small and large cast members.
use companion_hub::scene::{WalkBounds, Walker, inside_arena};
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::PathBuf};

#[test]
fn every_roster_sprite_has_tight_bounds_and_fits_the_workspace() {
    let app = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let roster: Value = serde_json::from_str(&fs::read_to_string(app.join("assets/roster.json")).unwrap()).unwrap();
    let bounds: WalkBounds = serde_json::from_str(&fs::read_to_string(app.join("assets/walk-bounds.json")).unwrap()).unwrap();
    let characters = roster["characters"].as_object().unwrap();
    assert_eq!(characters.keys().collect::<BTreeSet<_>>(), bounds.keys().collect::<BTreeSet<_>>());
    for (id, frames) in &bounds {
        let size = characters[id]["walkSize"].as_f64().unwrap_or(72.);
        let pixels = (size * 2.) as u32;
        assert_eq!(frames.len(), 16, "{id}: four frames in each direction");
        for direction in ["down", "left", "right", "up"] {
            for frame in 0..4 {
                let name = format!("{direction}-{frame}");
                let image = image::open(app.join(format!("../mod/companion/walks/{id}/{name}.png"))).unwrap().into_rgba8();
                assert_eq!(image.dimensions(), (pixels, pixels), "{id}/{name}");
                let (mut left, mut top, mut right, mut bottom) = (pixels, pixels, 0, 0);
                for (x, y, pixel) in image.enumerate_pixels() {
                    if pixel[3] > 0 {
                        left = left.min(x);
                        top = top.min(y);
                        right = right.max(x + 1);
                        bottom = bottom.max(y + 1);
                    }
                }
                assert!(right > left && bottom > top, "{id}/{name}: empty sprite");
                let actual = [left as f64 / 2., top as f64 / 2., (right - left) as f64 / 2., (bottom - top) as f64 / 2.];
                assert_eq!(frames[&name], actual, "{id}/{name}: click bounds must exclude transparent padding");
                let mut walker = Walker::new("test", id, 0, 1, 180.);
                walker.direction = direction.into();
                walker.elapsed = frame as f64 * 155.;
                let [bx, by, bw, bh] = walker.bounds(&bounds);
                for (x, y) in [(-200., 0.), (400., 90.), (40., -100.), (50., 450.), (50., 50.)] {
                    let p = walker.fit(&bounds, 180., 180., x, y);
                    for dx in [0., bw] {
                        for dy in [0., bh] {
                            assert!(inside_arena(p.x + 20. + bx + dx, p.y + by + dy, 180., 180.), "{id}/{name}: escaped workspace");
                        }
                    }
                }
            }
        }
    }
}
