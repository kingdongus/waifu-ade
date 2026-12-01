//! Prepared ecosystem art applied after legacy candidate selection. Seeds and ground contacts survive art changes.
use crate::{
    ecology,
    islands::{Asset, Decoration, Placed, Rect, Shadow},
    js::hash_seed,
    satellite::{Projection, contains_polygon},
    world::{Pt, Terrain},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};
#[derive(Debug, Deserialize)]
pub struct Prop {
    pub asset: Asset,
    pub supports: Vec<[f64; 4]>,
    pub role: String,
}
#[derive(Deserialize)]
pub struct Profile {
    pub assets: BTreeMap<String, Prop>,
    pub families: Vec<ecology::Family>,
    pub migration: BTreeMap<String, Option<String>>,
    pub landmarks: Vec<String>,
    pub sources: Vec<crate::idle_illumination::Source>,
}
#[derive(Deserialize)]
pub struct Catalogue {
    pub version: u32,
    pub biomes: BTreeMap<String, Profile>,
}
pub fn catalogue() -> &'static Catalogue {
    static DATA: LazyLock<Catalogue> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/ecosystem/catalogue.json")).expect("ecosystem catalogue"));
    &DATA
}
/// Readability art is an optional appearance layer. The prior catalogue remains
/// available when wider new roots or crowns cannot fit an established contact.
#[derive(Deserialize)]
pub struct ReadabilityProfile {
    pub assets: BTreeMap<String, Prop>,
    pub families: Vec<ecology::Family>,
    pub replacements: BTreeMap<String, Vec<String>>,
    pub sources: Vec<crate::idle_illumination::Source>,
}
#[derive(Deserialize)]
pub struct ReadabilityCatalogue {
    pub biomes: BTreeMap<String, ReadabilityProfile>,
}
pub fn readability() -> &'static ReadabilityCatalogue {
    static DATA: LazyLock<ReadabilityCatalogue> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../../../assets/flora_readability/catalogue.json")).expect("flora readability catalogue")
    });
    &DATA
}
pub fn family(file: &str) -> Option<&'static ecology::Family> {
    readability()
        .biomes
        .values()
        .flat_map(|p| &p.families)
        .chain(catalogue().biomes.values().flat_map(|p| &p.families))
        .find(|f| f.mature().file == file)
}
pub fn family_id(id: &str) -> Option<&'static ecology::Family> {
    readability()
        .biomes
        .values()
        .flat_map(|p| &p.families)
        .chain(catalogue().biomes.values().flat_map(|p| &p.families))
        .find(|f| f.id == id)
}
pub fn prop(file: &str) -> Option<&'static Prop> {
    readability()
        .biomes
        .values()
        .flat_map(|p| p.assets.values())
        .chain(catalogue().biomes.values().flat_map(|p| p.assets.values()))
        .find(|p| p.asset.file == file)
}
/// Separate versioned slot. Its identity and anchor never depend on extent or vegetation population.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct LandmarkSlot {
    pub version: u32,
    pub eligible: bool,
    #[serde(default)]
    pub established: std::collections::BTreeSet<String>,
    pub choice: usize,
    pub at: [f64; 2],
}
impl LandmarkSlot {
    pub fn new(seed: u32) -> Self {
        let rank = hash_seed(&format!("ecosystem-landmark-v1:{seed}"));
        Self {
            version: 1,
            eligible: rank % 100 < 35,
            established: Default::default(),
            choice: ((rank >> 8) % 3) as usize,
            at: [if rank & 1 == 0 { -190. } else { 190. }, -240. - ((rank >> 16) % 41) as f64],
        }
    }
}
fn placed(asset: &Asset, foot: [f64; 2]) -> Placed {
    // No rounding here: the legacy world contact is authoritative, including its subpixel registration.
    let x = foot[0] - asset.anchor[0];
    let y = foot[1] - asset.anchor[1];
    Placed {
        x,
        y,
        w: asset.width,
        h: asset.height,
        foot_x: foot[0],
        foot_y: foot[1],
        bounds: Rect { x, y, w: asset.width, h: asset.height },
    }
}
fn screen(asset: &Asset, foot: [f64; 2], r: f64, proj: Projection) -> Rect {
    Rect { x: foot[0] - asset.anchor[0], y: r + (foot[1] - r) * proj.0 - asset.anchor[1], w: asset.width, h: asset.height }
}
fn overlaps(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}
/// All authored support ellipses, including both arch feet, must remain on dry supported land.
pub fn supported(prop: &Prop, foot: [f64; 2], r: f64, outline: &[[f64; 2]], biome: &str, seed: u32) -> bool {
    let obstacles = crate::obstacles::Field::of(biome, seed);
    prop.supports.iter().all(|[cx, cy, rx, ry]| {
        (0..=24).all(|i| {
            let angle = i as f64 * std::f64::consts::TAU / 24.;
            let x = foot[0] + cx + if i == 24 { 0. } else { angle.cos() * (rx + 6.) };
            let y = foot[1] + cy + if i == 24 { 0. } else { angle.sin() * (ry + 6.) };
            contains_polygon(outline, [x, y]) && obstacles.is_none_or(|f| f.clear(Pt { x: x - r, y: y - r }, 3.))
        })
    })
}
#[allow(clippy::too_many_arguments)]
fn clear(
    prop: &Prop,
    foot: [f64; 2],
    t: &Terrain,
    outline: &[[f64; 2]],
    biome: &str,
    seed: u32,
    proj: Projection,
    reservations: &[Rect],
) -> bool {
    if !supported(prop, foot, t.r, outline, biome, seed) {
        return false;
    }
    let rect = screen(&prop.asset, foot, t.r, proj);
    // Sprite height is readability space, not a navigation collider. Preserve the core and every encounter.
    static BOUNDS: LazyLock<crate::scene::WalkBounds> = LazyLock::new(|| {
        crate::scene::with_pack_bounds(serde_json::from_str(include_str!("../../../assets/walk-bounds.json")).expect("actor bounds"))
    });
    let protected = std::iter::once((t.r, t.r, 64., 96., 48.)).chain(t.camps.iter().map(|c| {
        let height =
            c.members.iter().flat_map(|m| BOUNDS.get(&m.character)).flat_map(|frames| frames.values()).map(|b| b[3]).fold(30., f64::max);
        let route_radius = c
            .members
            .iter()
            .map(|m| crate::obstacles::actor_clearance(&m.character, &BOUNDS))
            .fold(crate::obstacles::ACTOR_CLEARANCE, f64::max)
            + 4.;
        (c.x, c.y, c.r + 16., height + 24., route_radius)
    }));
    for (x, y, radius, headroom, route_radius) in protected {
        let at_y = t.r + (y - t.r) * proj.0;
        if overlaps(&rect, &Rect { x: x - radius, y: at_y - headroom, w: radius * 2., h: headroom + radius * proj.0 + 24. }) {
            return false;
        }
        // Keep the entire root-to-camp escape spine open. Decorative supports never become colliders.
        for [cx, cy, rx, ry] in &prop.supports {
            let dx = x - t.r;
            let dy = y - t.r;
            let u = if dx * dx + dy * dy < 1. {
                0.
            } else {
                (((foot[0] + cx - t.r) * dx + (foot[1] + cy - t.r) * dy) / (dx * dx + dy * dy)).clamp(0., 1.)
            };
            if ((foot[0] + cx - t.r - u * dx) / (rx + route_radius + 4.)).powi(2)
                + ((foot[1] + cy - t.r - u * dy) / (ry + route_radius + 4.)).powi(2)
                < 1.
            {
                return false;
            }
        }
    }
    // Leave gaps between large silhouettes; low ground accents can cluster beneath their principal form.
    prop.asset.height < 65. || reservations.iter().all(|r| !overlaps(&rect, r))
}
/// Transform selected appearances in place. Failed replacements retain the old visual; null entries retire only that visual.
pub fn migrate(
    mut old: Vec<Decoration>,
    t: &Terrain,
    outline: &[[f64; 2]],
    biome: &str,
    seed: u32,
    proj: Projection,
    slot: &LandmarkSlot,
) -> Vec<Decoration> {
    let Some(profile) = catalogue().biomes.get(biome) else { return old };
    let mut out = vec![];
    let mut reservations = vec![];
    // Stable candidate IDs, never support-filtered array positions, determine migration order.
    old.sort_by(|a, b| a.zone.cmp(&b.zone));
    for mut d in old {
        let legacy = d.asset.replace("-mirror.png", ".png");
        let name = legacy.rsplit('/').next().unwrap();
        let Some(target) = profile.migration.get(name) else {
            out.push(d);
            continue;
        };
        let Some(target) = target else { continue };
        let target = &profile.assets[target];
        let foot = [d.placed.foot_x, d.placed.foot_y];
        let revised = readability().biomes.get(biome).and_then(|p| {
            let choices = p.replacements.get(&target.asset.file)?;
            let index = hash_seed(&format!("flora-readability:{}", d.zone)) as usize % choices.len();
            p.assets.get(&choices[index])
        });
        // Keep both identity and position. A failed new silhouette uses the
        // previous art at the same contact, never a random replacement position.
        let mut accepted = None;
        for candidate in revised.into_iter().chain(std::iter::once(target)) {
            let growth = family(&candidate.asset.file);
            let result = if let Some(f) = growth {
                let n = f
                    .frames
                    .iter()
                    .take_while(|a| clear(prop(&a.file).unwrap(), foot, t, outline, biome, seed, proj, &reservations))
                    .count();
                (n > 0).then(|| (&f.frames[n - 1], Some(n)))
            } else if clear(candidate, foot, t, outline, biome, seed, proj, &reservations) {
                Some((&candidate.asset, None))
            } else {
                None
            };
            if let Some((selected, ceiling)) = result {
                accepted = Some((candidate, selected, ceiling));
                break;
            }
        }
        if let Some((target, selected, ceiling)) = accepted {
            if selected.height >= 65. {
                reservations.push(screen(selected, foot, t.r, proj));
            }
            d.ecosystem_origin = Some(legacy);
            d.growth_ceiling = ceiling;
            d.asset = target.asset.file.clone();
            d.placed = placed(&target.asset, foot);
            d.placed.bounds = placed(selected, foot).bounds;
            d.mirrored = false;
            d.variation = 1.;
            d.shadow = Some(Shadow {
                enabled: true,
                x: target.asset.anchor[0],
                y: target.asset.anchor[1],
                ellipse_width: target.supports.iter().map(|s| s[2] * 2.).fold(0., f64::max),
                ellipse_height: 7.,
                opacity: 0.24,
                style: None,
            });
        }
        out.push(d);
    }
    if slot.eligible {
        let target = &profile.assets[&profile.landmarks[slot.choice % profile.landmarks.len()]];
        let foot = [t.r + slot.at[0], t.r + slot.at[1]];
        if (slot.established.contains(biome) && supported(target, foot, t.r, outline, biome, seed))
            || clear(target, foot, t, outline, biome, seed, proj, &[])
        {
            // Rear landmarks may overlap decorative crowns; their ground contacts still depth-sort.
            // Worker read-space, every foot, and escape corridors remain hard exclusions.
            out.push(Decoration {
                placed: placed(&target.asset, foot),
                asset: target.asset.file.clone(),
                wildlife: false,
                mirrored: false,
                variation: 1.,
                role: "landmark".into(),
                zone: format!("ecosystem-landmark-v1:{seed}"),
                cluster: -1,
                attachment: "ground".into(),
                shadow: None,
                layer: "background".into(),
                ecosystem_origin: None,
                growth_ceiling: None,
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn delivered_assets_chains_and_masks_are_registered() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        assert_eq!(catalogue().version, 1);
        assert_eq!(catalogue().biomes.len(), 14);
        let mut count = 0;
        for (id, p) in &catalogue().biomes {
            assert_eq!(p.migration.len(), 20);
            assert_eq!(p.landmarks.len(), 3);
            assert_eq!(p.sources.len(), 2);
            for prop in p.assets.values() {
                count += 1;
                let img = image::open(root.join("app/assets").join(&prop.asset.file)).unwrap().into_rgba8();
                assert_eq!(img.dimensions(), (prop.asset.width as u32, prop.asset.height as u32));
                assert!(img.rows().next_back().unwrap().any(|p| p[3] > 0));
                assert!(img.pixels().all(|p| p[3] == 0 || p[3] == 255));
                assert!(!prop.supports.is_empty());
            }
            for family in &p.families {
                let frames: Vec<_> =
                    family.frames.iter().map(|a| image::open(root.join("app/assets").join(&a.file)).unwrap().into_rgba8()).collect();
                let refs: Vec<_> = frames.iter().collect();
                for (i, frame) in frames.iter().enumerate() {
                    let mut w = [0; 4];
                    w[i + 1] = 32;
                    let mixed = ecology::mix(family, &refs, w, false);
                    assert_eq!(
                        mixed.pixels().map(|p| p[3] as u64).sum::<u64>(),
                        frame.pixels().map(|p| p[3] as u64).sum::<u64>(),
                        "clipped {id} growth stage"
                    );
                }
            }
            for source in &p.sources {
                let base = image::open(root.join("app/assets").join(&source.albedo)).unwrap().into_rgba8();
                let mask = image::open(root.join("app/assets/ecosystem").join(id).join(&source.emission_mask)).unwrap().into_rgba8();
                assert_eq!(base.dimensions(), mask.dimensions());
                assert!(base.pixels().zip(mask.pixels()).all(|(b, m)| m[0] == 0 || b[3] > 0));
                assert!(
                    p.migration.iter().any(|(old, new)| source.bind_existing_asset.ends_with(old)
                        && new.as_ref().is_some_and(|id| p.assets[id].asset.file == source.albedo)),
                    "{id} idle source migration mismatch"
                );
            }
        }
        assert_eq!(count, 230);
    }
    #[test]
    fn readability_keeps_landmarks_and_light_identity_and_registers_every_growth_frame() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
        let mut count = 0;
        let mut masks = 0;
        for (biome, revised) in &readability().biomes {
            let prior = &catalogue().biomes[biome];
            for landmark in &prior.landmarks {
                assert!(!revised.replacements.contains_key(&prior.assets[landmark].asset.file));
            }
            for p in revised.assets.values() {
                count += 1;
                let image = image::open(root.join("app/assets").join(&p.asset.file)).unwrap().into_rgba8();
                assert_eq!(image.dimensions(), (p.asset.width as u32, p.asset.height as u32));
                assert_eq!(p.asset.anchor[1], p.asset.height - 1.);
                assert!(image.pixels().all(|p| p[3] == 0 || p[3] == 255));
                for (x, _) in image.rows().next_back().unwrap().enumerate().filter(|(_, p)| p[3] > 0) {
                    assert!((x as f64 - p.asset.anchor[0]).abs() <= p.supports[0][2]);
                }
            }
            for family in &revised.families {
                let frames: Vec<_> =
                    family.frames.iter().map(|a| image::open(root.join("app/assets").join(&a.file)).unwrap().into_rgba8()).collect();
                let refs: Vec<_> = frames.iter().collect();
                for (i, frame) in frames.iter().enumerate() {
                    let mut weights = [0; 4];
                    weights[i + 1] = 32;
                    let mixed = ecology::mix(family, &refs, weights, false);
                    assert_eq!(mixed.pixels().map(|p| p[3] as u64).sum::<u64>(), frame.pixels().map(|p| p[3] as u64).sum::<u64>());
                }
            }
            for source in &revised.sources {
                masks += 1;
                let old = prior.sources.iter().find(|s| s.id == source.id).unwrap();
                assert_eq!(old.tint, source.tint);
                assert_eq!(old.emission_gain, source.emission_gain);
                assert_eq!(old.surface_gain, source.surface_gain);
                assert_eq!(old.radius_ground_units, source.radius_ground_units);
                for i in 0..2 {
                    assert_eq!(source.light_origin_px[i] - source.anchor[i], old.light_origin_px[i] - old.anchor[i]);
                }
                let base = image::open(root.join("app/assets").join(&source.albedo)).unwrap().into_rgba8();
                let mask = image::open(root.join("app/assets/ecosystem").join(biome).join(&source.emission_mask)).unwrap().into_rgba8();
                assert_eq!(base.dimensions(), mask.dimensions());
                let lit = mask.pixels().filter(|p| p[0] > 0).count();
                assert!(lit > 0 && lit < base.pixels().filter(|p| p[3] > 0).count() / 4);
                assert!(base.pixels().zip(mask.pixels()).all(|(b, m)| m[0] == 0 || b[3] > 0));
            }
        }
        assert_eq!(count, 158);
        assert_eq!(masks, 19);
    }
    #[test]
    fn migration_preserves_world_contacts_and_safe_ceiling() {
        let cat = crate::islands::Catalogue::parse(include_str!("../../../assets/biomes.json")).unwrap();
        for biome in &cat.biomes {
            let mut migrated = 0;
            let mut readable = 0;
            for seed in 0..12 {
                let shape = crate::satellite::Description::with_family(seed, crate::satellite::Family::Shelf);
                let t = Terrain { project: "proof".into(), x: 0., y: 0., r: 700., camps: vec![] };
                let plan = shape.plan(&t, biome, &cat);
                let mut again = shape.plan(&t, biome, &cat);
                assert_eq!(plan.decorations, again.decorations);
                assert!(plan.decorations.iter().filter(|d| d.role == "landmark").count() <= 1);
                for d in plan.decorations.iter().filter(|d| d.ecosystem_origin.is_some()) {
                    migrated += 1;
                    readable += usize::from(d.asset.starts_with("flora_readability/"));
                    assert!(!d.mirrored);
                    assert_eq!(d.variation, 1.);
                    let a = family(&d.asset)
                        .map_or_else(|| prop(&d.asset).unwrap(), |f| prop(&f.frames[d.growth_ceiling.unwrap() - 1].file).unwrap());
                    assert!(supported(a, [d.placed.foot_x, d.placed.foot_y], t.r, &plan.outline, &biome.id, seed));
                    let p = placed(&a.asset, [d.placed.foot_x, d.placed.foot_y]);
                    assert_eq!(p.foot_x, d.placed.foot_x);
                    assert_eq!(p.foot_y, d.placed.foot_y);
                }
                again.decorations.clear(); // no terrain/support changes caused by decoration removal
                assert_eq!(plan.outline, again.outline);
            }
            assert!(migrated > 0, "no migrated art for {}", biome.id);
            assert!(readable > 0, "no readable art for {}", biome.id);
        }
    }
    #[test]
    fn landmark_slot_is_persistent_and_growth_is_not_age() {
        let slot = LandmarkSlot::new(42);
        assert_eq!(slot, serde_json::from_str::<LandmarkSlot>(&serde_json::to_string(&slot).unwrap()).unwrap());
        let mut growth = ecology::Growth::landmark("landmark", 0.5, true, 0);
        for time in (0..20000).step_by(100) {
            growth.update(0.5, time, true, false, true);
        }
        assert_eq!(growth.stage, 0);
        growth.update(0.9, 20000, true, false, true);
        growth.update(0.9, 24999, true, false, true);
        assert_eq!(growth.stage, 0);
        growth.update(0.9, 25000, true, false, true);
        assert_eq!(growth.stage, 1);
        growth.update(0.9, 26000, false, false, true);
        assert_eq!(growth.key(26000), [32, 0, 0, 0]);
    }
}
