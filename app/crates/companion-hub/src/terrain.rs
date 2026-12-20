//! Cached, camera-independent pixel terrain. Recipes reuse the world's geometry;
//! only the drawing is rasterized. UI, collision and movement never use this grid.
use crate::islands::{Biome, Catalogue, Plan, scenery_contact};
use crate::js::hash_seed;
use crate::world::Terrain;
use image::{Rgba, RgbaImage};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

mod flow;
pub(crate) mod raster;
mod underside;
pub use flow::{Liquid, Stream};
pub use raster::{Raster, render};

pub const TILE: u32 = 16;
pub const CHUNK: u32 = 128;

#[derive(Clone, Debug)]
pub struct Contact {
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub opacity: f64,
    pub patch: bool,
}

#[derive(Clone, Debug)]
pub struct Recipe {
    pub seed: u32,
    pub anchor: [f64; 2],
    pub depth_scale: f64,
    pub material: String,
    pub outline: Vec<[f64; 2]>,
    pub rock: Vec<[f64; 2]>,
    /// Satellite cliffs extrude every exposed top interval, including recessed ledges.
    pub cliff_depth: Option<f64>,
    /// Clearings keep their exact logical centres/radii. Ground detail is quieter here.
    pub clearings: Vec<[f64; 3]>,
    pub contacts: Vec<Contact>,
}

impl Recipe {
    pub fn satellite(t: &Terrain, plan: &Plan, biome: &Biome, projection: crate::satellite::Projection) -> Self {
        let mut recipe = Self::project(t, plan, biome);
        recipe.seed = plan.seed;
        recipe.cliff_depth = Some(plan.depth);
        let r = plan.radius;
        recipe.anchor = [r, r];
        recipe.depth_scale = projection.0;
        for p in &mut recipe.outline {
            p[1] = r + (p[1] - r) * projection.0;
        }
        recipe.clearings = t.camps.iter().map(|c| [c.x - t.r + r, r + (c.y - t.r) * projection.0, c.r]).collect();
        for c in &mut recipe.contacts {
            c.at[1] = r + (c.at[1] - r) * projection.0;
            c.size[1] *= projection.0;
        }
        recipe
    }

    pub fn project(t: &Terrain, plan: &Plan, biome: &Biome) -> Self {
        Self {
            seed: hash_seed(&t.project),
            anchor: [0., 0.],
            depth_scale: 1.,
            material: biome.id.clone(),
            outline: plan.outline.clone(),
            rock: plan.rock.clone(),
            cliff_depth: None,
            clearings: t.camps.iter().map(|c| [c.x, c.y, c.r]).collect(),
            contacts: plan
                .decorations
                .iter()
                .filter(|d| d.attachment != "water")
                .filter_map(|d| {
                    scenery_contact(d).map(|c| Contact {
                        at: [c.x + c.w / 2., c.y + c.h / 2.],
                        size: [c.w, c.h],
                        opacity: d.shadow.as_ref().map_or(0.44, |s| s.opacity),
                        patch: c.patch.is_some(),
                    })
                })
                .collect(),
        }
    }
}

pub struct Material {
    tiles: HashMap<String, RgbaImage>,
    pub base: Rgba<u8>,
    pub edge: Rgba<u8>,
    pub rim: Rgba<u8>,
}

impl Material {
    fn load(root: &Path) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Manifest {
            #[serde(rename = "tileSize")]
            tile_size: u32,
            tiles: BTreeMap<String, serde_json::Value>,
        }
        let m: Manifest = serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        if m.tile_size != TILE {
            return Err("Terrain tiles must be 16 × 16".into());
        }
        let mut tiles = HashMap::new();
        for name in m.tiles.keys() {
            if name.contains("..") || Path::new(name).is_absolute() {
                return Err("Invalid terrain tile path".into());
            }
            let img = image::open(root.join(name)).map_err(|e| format!("{name}: {e}"))?.into_rgba8();
            if img.dimensions() != (TILE, TILE) {
                return Err(format!("{name}: not a 16 × 16 tile"));
            }
            tiles.insert(name.clone(), img);
        }
        let base = tiles["ground/ground_00.png"][(0, 0)];
        let edge = tiles["cliff/lip.png"][(0, 3)];
        let rim = tiles["cliff/lip.png"][(0, 0)];
        Ok(Self { tiles, base, edge, rim })
    }
    fn tinted(&self, biome: &Biome) -> Self {
        let ground = rgb(&biome.ground);
        let cliff = rgb(&biome.rock);
        let mut tiles = HashMap::new();
        for (key, image) in &self.tiles {
            let reference = if key.starts_with("cliff/") { self.tiles["cliff/face_00.png"][(0, 0)] } else { self.base };
            let target = if key.starts_with("cliff/") { cliff } else { ground };
            let mut image = image.clone();
            for pixel in image.pixels_mut() {
                let delta = (luma(*pixel) - luma(reference)) * 0.65;
                for i in 0..3 {
                    pixel[i] = (target[i] as f64 + delta).clamp(0., 255.) as u8;
                }
            }
            tiles.insert(key.clone(), image);
        }
        Self { tiles, base: ground, edge: rgb(&biome.deep), rim: rgb(&biome.rim) }
    }
    fn tile(&self, name: &str) -> &RgbaImage {
        &self.tiles[name]
    }
}

pub struct Renderer {
    pub pixel_size: f64,
    materials: HashMap<String, Material>,
    undersides: HashMap<String, RgbaImage>,
    swamp: crate::swamp::Art,
    identities: BTreeMap<crate::identity::Kind, crate::identity::Art>,
}

impl Renderer {
    pub fn load(root: &Path, catalogue: &Catalogue) -> Result<Self, String> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Config {
            pixel_world_size: f64,
            materials: BTreeMap<String, String>,
        }
        let config: Config = serde_json::from_str(&std::fs::read_to_string(root.join("materials.json")).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        if !config.pixel_world_size.is_finite() || !(1. ..=4.).contains(&config.pixel_world_size) {
            return Err("Invalid terrain pixel size".into());
        }
        let mut materials = HashMap::new();
        for (key, folder) in config.materials {
            if folder.contains("..") || Path::new(&folder).is_absolute() {
                return Err("Invalid terrain material path".into());
            }
            materials.insert(key, Material::load(&root.join(folder))?);
        }
        if !materials.contains_key("hearth") {
            return Err("Missing Hearth material".into());
        }
        for biome in &catalogue.biomes {
            if !materials.contains_key(&biome.id) {
                materials.insert(biome.id.clone(), materials["hearth"].tinted(biome));
            }
        }
        let mut undersides = HashMap::new();
        for b in &catalogue.biomes {
            let path = root.join("undersides").join(format!("{}.png", b.id));
            let art = image::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if (art.width(), art.height()) != underside::SIZE {
                return Err(format!("{}: expected three stacked underside sprites", path.display()));
            }
            undersides.insert(b.id.clone(), art.into_rgba8());
        }
        let identities = crate::identity::ALL
            .iter()
            .map(|&kind| Ok((kind, crate::identity::Art::load(&root.join("identities").join(kind.id()), kind)?)))
            .collect::<Result<_, String>>()?;
        Ok(Self {
            pixel_size: config.pixel_world_size,
            materials,
            undersides,
            swamp: crate::swamp::Art::load(&root.join("swamp_identity"))?,
            identities,
        })
    }
    pub fn render(&self, recipe: &Recipe) -> Raster {
        render(self, recipe)
    }
}

fn rgb(s: &str) -> Rgba<u8> {
    let [r, g, b] = crate::js::parse_hex(s);
    Rgba([r as u8, g as u8, b as u8, 255])
}
fn luma(c: Rgba<u8>) -> f64 {
    c[0] as f64 * 0.21 + c[1] as f64 * 0.72 + c[2] as f64 * 0.07
}

pub(crate) fn hash(seed: u32, x: i32, y: i32) -> u32 {
    let mut n = seed ^ (x as u32).wrapping_mul(0x9e3779b9) ^ (y as u32).wrapping_mul(0x85ebca6b);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}

#[cfg(test)]
mod tests;
