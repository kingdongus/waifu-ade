//! Versioned wetland fields in fixed island-local ground coordinates. Extent
//! only reveals these fields; worker counts, cameras and animation never enter
//! the basin/material calculation. Spatial cells allow unbounded growth.
use crate::{
    terrain::{
        hash,
        raster::{mix, noise},
    },
    world::Pt,
};
use image::{Rgba, RgbaImage};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const VERSION: u32 = 1;
pub const CORE: f64 = 72.;
pub const ACTOR_CLEARANCE: f64 = 33.; // baseline for ordinary cast; larger actors derive clearance from their art
pub const CELL: [f64; 2] = [384., 320.];
pub fn version() -> u32 {
    VERSION
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub seed: u32,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    Water,
    Silt,
    Peat,
    Moss,
    Shale,
}

impl Field {
    pub fn new(seed: u32) -> Self {
        Self { seed: seed ^ 0x5a91_7c03 }
    }
    /// Signed bank field from persistent irregular, lobed basins.
    /// A generous dry boundary between cells and a bent central spine remain
    /// connected; basins never grow across those protected routes.
    pub fn bank_distance(self, p: Pt) -> f64 {
        let phase = (self.seed % 67) as f64 / 13.;
        let warped = Pt { x: p.x + 12. * (p.y / 110. + phase).sin(), y: p.y + 12. * (p.x / 145. - phase).sin() };
        let (cx, cy) = ((warped.x / CELL[0]).floor() as i32, (warped.y / CELL[1]).floor() as i32);
        let seed = hash(self.seed, cx, cy);
        if seed.is_multiple_of(11) {
            return 180.;
        }
        let x = warped.x - (cx as f64 + 0.5) * CELL[0] - ((seed % 27) as f64 - 13.);
        let y = warped.y - (cy as f64 + 0.5) * CELL[1] - (((seed >> 5) % 27) as f64 - 13.);
        let rx = 100. + ((seed >> 10) % 25) as f64;
        let ry = 65. + ((seed >> 15) % 20) as f64;
        let skew = ((seed >> 20) % 7) as f64 * 0.07 - 0.21;
        let ellipse = |x: f64, y: f64, rx: f64, ry: f64| (((x + y * skew) / rx).hypot(y / ry) - 1.) * ry;
        let side = if seed & 1 == 0 { 1. } else { -1. };
        let basin = ellipse(x, y, rx, ry)
            .min(ellipse(x - 48. * side, y + 18., rx * 0.67, ry * 0.72))
            .max(38. - (x + 15. * side).hypot((y + ry) * 1.1));
        // Broad irregular banks, not a high-frequency noisy shoreline. Basins
        // stay inside their cells, leaving a connected route network between
        // them; only their interiors are perturbed.
        let basin = basin + 5. * (x / 23. + phase).sin() * (y / 31. - phase).sin();
        let spine = p.y - (p.x / 175.).sin() * 24.;
        basin.max(CORE - p.x.hypot(p.y)).max(44. - spine.abs())
    }
    pub fn dry(self, p: Pt, radius: f64) -> bool {
        let d = self.bank_distance(p);
        if d < 0. {
            return false;
        }
        // Empty cells still border occupied neighbors: don't skip the support
        // samples near their edges (especially for the encounter reservation).
        let edge = [p.x.rem_euclid(CELL[0]), p.y.rem_euclid(CELL[1])];
        let interior = edge[0].min(CELL[0] - edge[0]).min(edge[1].min(CELL[1] - edge[1]));
        if d > radius * 1.7 + 5. && interior > radius + 16. {
            return true;
        }
        // Test the physical support disk, not the ellipse's conservative
        // distance estimate (which over-erodes long sides of narrow pools).
        (0..16).all(|i| {
            let a = i as f64 * std::f64::consts::TAU / 16.;
            self.bank_distance(Pt { x: p.x + a.cos() * (radius + 2.), y: p.y + a.sin() * (radius + 2.) }) >= 0.
        })
    }
    pub fn route(self, a: Pt, b: Pt, radius: f64) -> bool {
        let steps = ((a.x - b.x).hypot(a.y - b.y) / 4.).ceil().max(1.) as usize;
        (0..=steps).all(|i| {
            self.dry(Pt { x: a.x + (b.x - a.x) * i as f64 / steps as f64, y: a.y + (b.y - a.y) * i as f64 / steps as f64 }, radius)
        })
    }
    pub fn material(self, p: Pt) -> Ground {
        let d = self.bank_distance(p);
        if d < 0. {
            Ground::Water
        } else if d < 8. {
            Ground::Silt
        } else if noise(self.seed ^ 0x1208, p.x / 110., p.y / 100.) > 0.72 {
            Ground::Shale
        } else if d < 55. && noise(self.seed ^ 0x2789, p.x / 75., p.y / 90.) > 0.51 {
            Ground::Moss
        } else {
            Ground::Peat
        }
    }
    pub fn flora(self, file: &str, p: Pt, radius: f64) -> bool {
        let d = self.bank_distance(p);
        if ["14_bubbling", "18_smoky", "19_toxic_spring"].iter().any(|s| file.contains(s)) {
            return false;
        }
        if file.contains("10_bog_lotus") {
            return d < -radius;
        }
        if !self.dry(p, radius) {
            return false;
        }
        if file.contains("cattails") || file.contains("reeds") {
            return d < radius + 20.;
        }
        if file.contains("mushroom") || file.contains("fungi") || file.contains("toastool") {
            return d < 70.;
        }
        if file.contains("rocks") {
            return self.material(p) == Ground::Shale || (40. ..70.).contains(&d);
        }
        if file.contains("slime_spire") {
            return p.x.hypot(p.y) > 220. && noise(self.seed, p.x / 80., p.y / 80.) > 0.7;
        }
        true
    }

    /// Reachable first waypoint toward a destination, inside the current camp.
    /// Used only for a new route/obstruction or retreat, never to move an actor
    /// instantaneously. Failure leaves the current occupied terrain supported.
    pub fn waypoint(self, from: Pt, goal: Pt, center: Pt, radius: f64, clearance: f64) -> Option<Pt> {
        crate::obstacles::Field::Swamp(self).waypoint(from, goal, center, radius, clearance)
    }

    pub fn banks(self, outline: &[[f64; 2]], radius: f64) -> Vec<Bank> {
        let mut out = vec![];
        let n = (radius / 112.).ceil() as i32;
        for cell in -n..=n {
            let seed = hash(self.seed ^ 0x21ff, cell, 0);
            if !seed.is_multiple_of(3) {
                continue;
            }
            let x = cell as f64 * 112. + (seed % 17) as f64 - 8.;
            let Some(y) = crate::satellite::front_at(outline, x + radius) else {
                continue;
            };
            let y = y - radius;
            if ![-26., 26.]
                .iter()
                .all(|dx| crate::satellite::front_at(outline, x + radius + dx).is_some_and(|v| (v - radius - y).abs() < 18.))
            {
                continue;
            }
            let d = self.bank_distance(Pt { x, y: y - 8. });
            if d < 0. {
                continue;
            }
            let index = if d < 16. { 3 } else { (seed >> 12) as usize % 3 };
            out.push(Bank { at: Pt { x, y }, scale: 0.53, asset: &BANKS[index] });
        }
        out
    }
}

#[derive(Deserialize)]
pub struct BankArt {
    pub path: String,
    pub anchor: [f64; 2],
    pub kind: String,
}
static BANKS: std::sync::LazyLock<Vec<BankArt>> = std::sync::LazyLock::new(|| {
    #[derive(Deserialize)]
    struct Manifest {
        assets: Vec<BankArt>,
    }
    serde_json::from_str::<Manifest>(include_str!("../../../assets/terrain/swamp_identity/asset_manifest.json"))
        .unwrap()
        .assets
        .into_iter()
        .filter(|a| a.kind == "bank_detail_sprite")
        .collect()
});
pub struct Bank {
    pub at: Pt,
    pub scale: f64,
    pub asset: &'static BankArt,
}

/// Imported finite patches are sampled in overlapping world-anchored windows.
/// Every edge fades to the same material colour, so neither wrapping seams nor
/// workload-scaled grain are possible. No arbitrary rotations of water ripples.
pub struct Art {
    patches: Vec<RgbaImage>,
}
impl Art {
    pub fn load(root: &Path) -> Result<Self, String> {
        let patches = ["dry_fibrous_peat", "wet_olive_silt", "still_dark_water", "fractured_violet_shale"]
            .iter()
            .map(|id| {
                let p = image::open(root.join(format!("assets/{id}_128.png"))).map_err(|e| e.to_string())?.into_rgba8();
                if p.dimensions() != (128, 128) || p.pixels().any(|p| p[3] != 255) {
                    return Err(format!("Invalid swamp patch {id}"));
                }
                Ok(p)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { patches })
    }
    pub fn sample(&self, field: Field, at: Pt, ground: Ground) -> Rgba<u8> {
        let (index, base) = match ground {
            Ground::Peat => (0, [54, 62, 43, 255]),
            Ground::Moss => (0, [75, 88, 49, 255]),
            Ground::Silt => (1, [65, 67, 47, 255]),
            Ground::Water => (2, [23, 43, 43, 255]),
            Ground::Shale => (3, [62, 60, 74, 255]),
        };
        let (cx, cy) = ((at.x / 96.).floor() as i32, (at.y / 96.).floor() as i32);
        let mut rgb = [0.; 3];
        let mut total = 0.;
        for y in cy - 1..=cy {
            for x in cx - 1..=cx {
                let (u, v) = ((at.x - x as f64 * 96.) / 192., (at.y - y as f64 * 96.) / 192.);
                let weight = (1. - (u * 2. - 1.).abs()).max(0.) * (1. - (v * 2. - 1.).abs()).max(0.);
                if weight == 0. {
                    continue;
                }
                let seed = hash(field.seed ^ 0x6a99, x, y);
                let (px, py) = ((u * 127.) as u32, (v * 127.) as u32);
                let c = self.patches[index][(if seed & 1 == 0 { px } else { 127 - px }, py)];
                for k in 0..3 {
                    rgb[k] += c[k] as f64 * weight;
                }
                total += weight;
            }
        }
        let sample = Rgba([(rgb[0] / total.max(0.001)) as u8, (rgb[1] / total.max(0.001)) as u8, (rgb[2] / total.max(0.001)) as u8, 255]);
        mix(Rgba(base), sample, if ground == Ground::Water { 0.52 } else { 0.78 })
    }
}
