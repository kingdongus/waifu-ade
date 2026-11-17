//! Authored PNG metadata, shared by the compositor and asset validation.
use super::{Building, Composition, Target};
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Sprite {
    pub path: String,
    pub size: [u32; 2],
    pub anchor: [f64; 2],
    pub opaque_bounds: [u32; 4],
}

impl Sprite {
    /// Source pixels and ground anchors use the exact same uniform transform.
    pub fn point_at(&self, at: [f64; 2], scale: f64, local: [f64; 2]) -> crate::world::Pt {
        crate::world::Pt { x: at[0] + (local[0] - self.anchor[0]) * scale, y: at[1] + (local[1] - self.anchor[1]) * scale }
    }
    /// Visible bounds in world coordinates. Transparent canvas padding and
    /// labels are deliberately outside the interactive target.
    pub fn bounds_at(&self, at: [f64; 2], scale: f64) -> [f64; 4] {
        let [l, t, r, b] = self.opaque_bounds.map(f64::from);
        [
            at[0] + (l - self.anchor[0]) * scale,
            at[1] + (t - self.anchor[1]) * scale,
            at[0] + (r - self.anchor[0]) * scale,
            at[1] + (b - self.anchor[1]) * scale,
        ]
    }
}

/// Cover solid sprite pixels with non-overlapping rectangles. Matching runs on
/// adjacent rows share a rectangle; transparent gaps remain pass-through space.
pub fn opaque_regions(pixels: &image::RgbaImage) -> Vec<[u32; 4]> {
    let mut regions: Vec<[u32; 4]> = Vec::new();
    let mut previous: HashMap<(u32, u32), usize> = HashMap::new();
    for y in 0..pixels.height() {
        let mut next = HashMap::new();
        let mut x = 0;
        while x < pixels.width() {
            if pixels.get_pixel(x, y)[3] < 128 {
                x += 1;
                continue;
            }
            let left = x;
            while x < pixels.width() && pixels.get_pixel(x, y)[3] >= 128 {
                x += 1;
            }
            let i = if let Some(&i) = previous.get(&(left, x)) {
                regions[i][3] = y + 1;
                i
            } else {
                regions.push([left, y, x, y + 1]);
                regions.len() - 1
            };
            next.insert((left, x), i);
        }
        previous = next;
    }
    regions
}

#[derive(Clone, Debug)]
pub struct Catalogue(pub HashMap<String, Sprite>);

impl Catalogue {
    pub fn bundled() -> Self {
        {
            let mut art = Self::parse(include_str!("../../../../assets/hearth/sanctuary_v2/sprites.json")).expect("bundled Hearth art");
            art.0.insert(
                "rootmind/rootmind_768.png".into(),
                Sprite {
                    path: "rootmind/rootmind_768.png".into(),
                    size: [768, 512],
                    anchor: super::rootmind::ATTACHMENT,
                    opaque_bounds: [194, 84, 562, 440],
                },
            );
            art
        }
    }

    /// One aspect-preserving placement for both drawing and hit testing.
    pub fn building(&self, composition: &Composition, b: &Building, stage: usize) -> (&Sprite, f64) {
        let path = if b.target == Target::Beacon { &composition.stages[stage].beacon } else { &b.sprite };
        (&self.0[path], b.scale)
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Manifest {
            assets: Vec<Sprite>,
        }
        let manifest: Manifest = serde_json::from_str(text).map_err(|e| e.to_string())?;
        let mut sprites = HashMap::new();
        for sprite in manifest.assets {
            let [left, top, right, bottom] = sprite.opaque_bounds;
            if sprite.path.starts_with('/')
                || sprite.path.contains("..")
                || !sprite.path.ends_with(".png")
                || sprite.size.iter().any(|&n| n == 0 || n % 16 != 0)
                || sprite.anchor.iter().enumerate().any(|(i, &a)| !a.is_finite() || a < 0.0 || a > sprite.size[i] as f64)
                || left >= right
                || top >= bottom
                || right > sprite.size[0]
                || bottom > sprite.size[1]
                || sprites.contains_key(&sprite.path)
            {
                return Err(format!("Invalid Hearth sprite {}", sprite.path));
            }
            sprites.insert(sprite.path.clone(), sprite);
        }
        Ok(Self(sprites))
    }
}

/// A grayscale field is coverage, never emissive RGB. Black outside the field
/// must become transparent, or the source's rectangular canvas would be visible.
pub fn darkness_material(mask: &image::RgbaImage) -> image::RgbaImage {
    image::RgbaImage::from_fn(mask.width(), mask.height(), |x, y| {
        let p = mask[(x, y)];
        image::Rgba([12, 13, 22, ((p[0] as u16 * p[3] as u16) / 255) as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_bounds_follow_opaque_art_and_ground_anchor() {
        let s = Sprite { path: "test.png".into(), size: [160, 192], anchor: [80., 191.], opaque_bounds: [35, 76, 124, 192] };
        assert_eq!(s.bounds_at([10., 20.], 2.), [-80., -210., 98., 22.]);
        assert_eq!(s.bounds_at([10., 20.], 0.25), [-1.25, -8.75, 21., 20.25]);
    }
    #[test]
    fn beacon_hit_shapes_match_each_stage_and_leave_transparent_space_clear() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/hearth");
        let composition = crate::hearth::sanctuary::bundled();
        let art = Catalogue::bundled();
        for (stage, appearance) in composition.stages.iter().enumerate() {
            let pixels = image::open(root.join(&appearance.beacon)).unwrap().into_rgba8();
            let mut bounds = [pixels.width(), pixels.height(), 0, 0];
            for (x, y, _) in pixels.enumerate_pixels().filter(|(_, _, p)| p[3] > 0) {
                bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x + 1), bounds[3].max(y + 1)];
            }
            assert_eq!(art.0[&appearance.beacon].opaque_bounds, bounds, "stage {stage} metadata must match its current art");
            let regions = opaque_regions(&pixels);
            let mut covered = vec![false; (pixels.width() * pixels.height()) as usize];
            for &[left, top, right, bottom] in &regions {
                for y in top..bottom {
                    for x in left..right {
                        let i = (y * pixels.width() + x) as usize;
                        assert!(!covered[i], "overlapping hit regions would duplicate interactions");
                        covered[i] = true;
                    }
                }
            }
            for (x, y, pixel) in pixels.enumerate_pixels() {
                assert_eq!(covered[(y * pixels.width() + x) as usize], pixel[3] >= 128, "stage {stage}, pixel {x},{y}");
            }
        }
    }
}
