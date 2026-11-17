//! The V2 art team's fixed composition. The complete foundation owns the ground
//! and cliffs; the hand-authored top polygon owns navigation, never PNG alpha.
use super::{Appearance, BEACON, Building, Composition, Decoration, GroundDecal, Target, art, growth};
use serde::Deserialize;
use std::collections::BTreeMap;

pub const MENU: [(&str, Target); 11] = [
    ("home", Target::Waymarker),
    ("quests", Target::QuestBoard),
    ("codex", Target::Journal),
    ("progress", Target::HallOfLegends),
    ("agents", Target::Tavern),
    ("dispatch", Target::DispatchHall),
    ("work", Target::SignalBell),
    ("unlocks", Target::Reliquary),
    ("archive", Target::Archive),
    ("guide", Target::GuidePlaque),
    ("settings", Target::Workshop),
];

pub const ROOT: &str = "sanctuary_v2/";
pub const SCALE: f64 = 0.84;
pub const FOUNDATION: &str = "sanctuary_v2/runtime/terrain/sanctuary_island_foundation.png";
pub fn world([x, y]: [f64; 2]) -> [f64; 2] {
    [(x - 650.) * SCALE + BEACON.x, (y - 565.) * SCALE + BEACON.y]
}
pub fn path(p: &str) -> String {
    format!("{ROOT}{p}")
}

#[derive(Deserialize)]
struct Layout {
    canvas_size_px: [u32; 2],
    placements: Vec<Placement>,
}
#[derive(Deserialize)]
struct Placement {
    asset_id: String,
    ground_anchor_px: [f64; 2],
    layer: i32,
    scale: f64,
    action_key: Option<String>,
}
#[derive(Deserialize)]
struct Manifest {
    assets: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    id: String,
    path: String,
}

pub fn bundled() -> Composition {
    compile(include_str!("../../../../assets/hearth/sanctuary_v2/layout.json")).expect("bundled sanctuary layout")
}
pub fn compile(json: &str) -> Result<Composition, String> {
    let layout: Layout = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let manifest: Manifest = serde_json::from_str(include_str!("../../../../assets/hearth/sanctuary_v2/runtime_manifest.json")).unwrap();
    if layout.canvas_size_px != [1280, 900] || layout.placements.len() > 40 {
        return Err("Invalid sanctuary layout".into());
    }
    let mut buildings = vec![];
    let mut decorations = vec![];
    let mut ground_decals = vec![];
    for p in layout.placements {
        if p.ground_anchor_px.iter().zip(layout.canvas_size_px).any(|(v, n)| !v.is_finite() || *v < 0. || *v > n as f64)
            || !(0.1..=2.).contains(&p.scale)
        {
            return Err("Invalid sanctuary anchor or scale".into());
        }
        let entry = manifest.assets.iter().find(|a| a.id == p.asset_id).ok_or("Unknown sanctuary asset")?;
        let sprite = path(&entry.path);
        let at = world(p.ground_anchor_px);
        let scale = p.scale * SCALE;
        if p.asset_id == "fractured_resonance_beacon" {
            buildings.push(Building { target: Target::Beacon, at, sprite: "beacon".into(), scale: scale * 1.3 });
        } else if let Some(key) = p.action_key {
            let target = MENU.iter().find(|(k, _)| *k == key).ok_or("Unknown sanctuary action")?.1;
            buildings.push(Building { target, at, sprite, scale });
        } else if p.layer <= 10 {
            ground_decals.push(GroundDecal { asset: sprite, at, scale, opacity: 1. });
        } else {
            decorations.push(Decoration {
                asset: sprite,
                at,
                scale,
                stage: 0,
                layer: if p.layer == 20 { -1 } else { 0 },
                unlit: false,
                occlusion_mask: false,
                contact: p.layer != 20,
                mirror_x: false,
                habitat_clearance: true,
            });
        }
    }
    // The 11 delivered actions include shared instructions ("guide"). Retain
    // the app's additional manual action as a small reading slate by the cloister.
    buildings.push(Building {
        target: Target::Library,
        at: world([1080., 560.]),
        sprite: path("runtime/navigation/inscribed_slate_codex.png"),
        scale: SCALE * 0.7,
    });
    buildings.push(Building {
        target: Target::Rootmind,
        at: super::rootmind::anchor(),
        sprite: "rootmind/rootmind_768.png".into(),
        scale: super::rootmind::SCALE,
    });
    let growth = growth::Art::bundled();
    let composition = Composition {
        buildings,
        decorations,
        ground_decals,
        stages: growth
            .stages
            .iter()
            .enumerate()
            .map(|(i, s)| Appearance { light: 0.12 + i as f64 * 0.03, beacon: growth::path(&s.path) })
            .collect(),
        // The underside and rear aperture are not walkable. These points follow
        // the visible top, with clearance from the decorative shelf risers.
        outline: [
            [640., 355.],
            [820., 369.],
            [1000., 430.],
            [1110., 480.],
            [1140., 525.],
            [1060., 574.],
            [875., 625.],
            [650., 663.],
            [450., 640.],
            [280., 582.],
            [156., 530.],
            [144., 485.],
            [230., 440.],
            [390., 385.],
        ]
        .into_iter()
        .map(world)
        .collect(),
        cutouts: vec![vec![world([380., 405.]), world([920., 405.]), world([920., 472.]), world([380., 472.])]],
        paths: vec![],
        spare_slots: BTreeMap::from([
            ("west-court".into(), world([490., 515.])),
            ("east-court".into(), world([735., 525.])),
            ("west-approach".into(), world([445., 550.])),
            ("front-court".into(), world([700., 610.])),
        ]),
    };
    composition.validate_art(&art::Catalogue::bundled())?;
    if Target::ALL.iter().any(|t| composition.buildings.iter().filter(|b| b.target == *t).count() != 1) {
        return Err("Every sanctuary action must have exactly one target".into());
    }
    Ok(composition)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authored_layout_keeps_all_actions_and_one_ground_surface() {
        let c = bundled();
        assert_eq!(c.buildings.len(), Target::ALL.len());
        assert_eq!(c.ground_decals.iter().filter(|d| d.asset == FOUNDATION).count(), 1);
        assert_eq!(c.buildings.iter().find(|b| b.target == Target::Beacon).unwrap().at, [BEACON.x, BEACON.y]);
        assert!(c.decorations.iter().all(|d| !d.asset.contains("cliff") && !d.asset.contains("stair")));
        let art = art::Catalogue::bundled();
        let beacon = c.buildings.iter().find(|b| b.target == Target::Beacon).unwrap();
        for stage in 0..5 {
            let (s, scale) = art.building(&c, beacon, stage);
            let a = s.bounds_at(beacon.at, scale);
            for b in c.buildings.iter().filter(|b| b.at[1] > beacon.at[1]) {
                let (s, scale) = art.building(&c, b, stage);
                let b = s.bounds_at(b.at, scale);
                assert!(a[2] <= b[0] || b[2] <= a[0] || a[3] <= b[1] || b[3] <= a[1], "foreground blocks the Beacon");
            }
        }
    }
    #[test]
    fn runtime_art_uses_declared_anchors_and_tight_bounds() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/hearth");
        for s in art::Catalogue::bundled().0.values().filter(|s| s.path.starts_with(ROOT)) {
            let image = image::open(root.join(&s.path)).unwrap().into_rgba8();
            assert_eq!([image.width(), image.height()], s.size);
            let mut bounds = [image.width(), image.height(), 0, 0];
            for (x, y, p) in image.enumerate_pixels().filter(|(_, _, p)| p[3] > 0) {
                assert_eq!(p[3], 255);
                bounds[0] = bounds[0].min(x);
                bounds[1] = bounds[1].min(y);
                bounds[2] = bounds[2].max(x + 1);
                bounds[3] = bounds[3].max(y + 1);
            }
            assert_eq!(bounds, s.opaque_bounds, "{}", s.path);
            assert_eq!(s.point_at([17., -30.], SCALE, s.anchor), crate::world::Pt { x: 17., y: -30. });
        }
    }
}
