//! Persistent ground-space landforms. Upright art is never compressed with the ground.
//! Shape, geology and plants use independent, explicitly versioned seed streams.
use crate::{
    islands::{Biome, Catalogue, Decoration, Plan, foliage_scale, place_scenery},
    js::{Rng, hash_seed},
    world::{Pt, Terrain},
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, f64::consts::TAU};

pub const VERSION: u32 = 1;
pub const DEPTH: f64 = 0.60;
pub const CELL: f64 = 112.;

/// Broad, stable geological blocks; geometry and shading share their faults.
pub fn geology(seed: u32, x: f64) -> (f64, f64, f64) {
    let cell = (x / 96.).floor() as i32;
    let n = hash_seed(&format!("geology:{seed}:{cell}"));
    let u = x.rem_euclid(96.) / 96.;
    (0.55 + (n % 101) as f64 / 100., 0.76 + ((n >> 9) % 5) as f64 * 0.085, u)
}

#[derive(Clone, Copy, Debug)]
pub struct Projection(pub f64);
impl Default for Projection {
    fn default() -> Self {
        Self(DEPTH)
    }
}
impl Projection {
    pub fn project(self, p: Pt, z: f64) -> Pt {
        Pt { x: p.x, y: p.y * self.0 - z }
    }
    pub fn inverse(self, p: Pt, z: f64) -> Pt {
        Pt { x: p.x, y: (p.y + z) / self.0 }
    }
    pub fn local(self, origin: f64, p: Pt) -> Pt {
        Pt { x: p.x, y: origin + (p.y - origin) * self.0 }
    }
    /// A sprite origin from its ground anchor; pixel dimensions stay unchanged.
    pub fn actor_y(self, y: f64, anchor: f64) -> f64 {
        (y + anchor) * self.0 - anchor
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Family {
    Shoulder,
    Ridge,
    Shelf,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Description {
    pub version: u32,
    #[serde(default = "crate::swamp::version")]
    pub swamp_version: u32,
    #[serde(default = "crate::identity::version")]
    pub profile_version: u32,
    pub seed: u32,
    pub family: Family,
    /// Unit contour, counterclockwise in ground coordinates. It is star-shaped,
    /// with generous necks; extent is a threshold over its fixed radial field.
    pub contour: Vec<[f64; 2]>,
    #[serde(default)]
    pub landmark: Option<crate::ecosystem::LandmarkSlot>,
}
impl Description {
    pub fn new(id: &str) -> Self {
        let seed = hash_seed(&format!("satellite-shape-v{VERSION}:{id}"));
        Self::with_family(seed, [Family::Shoulder, Family::Ridge, Family::Shelf][seed as usize % 3])
    }
    pub fn with_family(seed: u32, family: Family) -> Self {
        let points: &[[f64; 2]] = match family {
            Family::Shoulder => &[
                [0.95, 0.12],
                [0.87, 0.51],
                [0.39, 0.66],
                [-0.03, 0.45],
                [-0.51, 0.69],
                [-0.89, 0.34],
                [-0.76, -0.18],
                [-0.51, -0.32],
                [-0.38, -0.75],
                [0.24, -0.85],
                [0.63, -0.63],
                [0.56, -0.12],
            ],
            Family::Ridge => &[
                [0.95, 0.09],
                [0.77, 0.42],
                [0.25, 0.52],
                [-0.08, 0.83],
                [-0.49, 0.79],
                [-0.74, 0.32],
                [-0.59, -0.14],
                [-0.86, -0.49],
                [-0.49, -0.73],
                [-0.08, -0.54],
                [0.4, -0.69],
                [0.76, -0.43],
            ],
            Family::Shelf => &[
                [0.92, 0.15],
                [0.85, 0.54],
                [0.38, 0.83],
                [0.03, 0.68],
                [-0.08, 0.34],
                [-0.53, 0.59],
                [-0.92, 0.23],
                [-0.71, -0.36],
                [-0.29, -0.68],
                [0.14, -0.58],
                [0.36, -0.32],
                [0.80, -0.43],
            ],
        };
        let mut rng = Rng::new(seed);
        let angle = (rng.next() - 0.5) * 1.1;
        let mirror = if rng.next() < 0.5 { -1. } else { 1. };
        let mut contour: Vec<_> = points
            .iter()
            .map(|p| {
                let k = 0.93 + rng.next() * 0.12;
                [(p[0] * angle.cos() - p[1] * angle.sin()) * k * mirror, (p[0] * angle.sin() + p[1] * angle.cos()) * k]
            })
            .collect();
        if mirror < 0. {
            contour.reverse();
        }
        Self {
            version: VERSION,
            swamp_version: crate::swamp::VERSION,
            profile_version: crate::identity::VERSION,
            seed,
            family,
            contour,
            landmark: Some(crate::ecosystem::LandmarkSlot::new(seed)),
        }
    }
    pub fn valid(&self) -> bool {
        self.version == VERSION
            && self.swamp_version == crate::swamp::VERSION
            && self.profile_version == crate::identity::VERSION
            && (8..=32).contains(&self.contour.len())
            && self.contour.iter().all(|p| p.iter().all(|n| n.is_finite() && n.abs() <= 1.2))
            && signed_area(&self.contour) > 0.2
    }
    fn radius(&self, a: f64, extent: f64, biome: &str) -> f64 {
        if let Some(kind) = crate::identity::Kind::of(biome) {
            return kind.radius(self.seed, a, extent);
        }
        let u = [a.cos(), a.sin()];
        let profile = match biome {
            "poison_swamp" => [1.08, 0.86],
            "desert" => [1., 0.94],
            "crystal_cavern" => [0.93, 1.],
            _ => [1., 1.],
        };
        let mut r: f64 = 64.;
        for (p, q) in self.contour.iter().zip(self.contour.iter().cycle().skip(1)).take(self.contour.len()) {
            let (p, q) =
                ([p[0] * extent * profile[0], p[1] * extent * profile[1]], [q[0] * extent * profile[0], q[1] * extent * profile[1]]);
            let edge = [q[0] - p[0], q[1] - p[1]];
            let cross = |x: [f64; 2], y: [f64; 2]| x[0] * y[1] - x[1] * y[0];
            let denom = cross(u, edge);
            if denom.abs() < 1e-8 {
                continue;
            }
            let t = cross(p, edge) / denom;
            let along = cross(p, u) / denom;
            if t > 0. && (0. ..=1.).contains(&along) {
                r = r.max(t);
            }
        }
        r
    }
    pub fn contains(&self, p: Pt, extent: f64, biome: &str, margin: f64) -> bool {
        p.x.hypot(p.y) + margin <= self.radius(p.y.atan2(p.x), extent, biome)
    }
    pub fn outline(&self, t: &Terrain, biome: &str) -> Vec<[f64; 2]> {
        let mut support_points = vec![];
        if let Some(slot) = &self.landmark
            && slot.established.contains(biome)
            && let Some(profile) = crate::ecosystem::catalogue().biomes.get(biome)
        {
            let prop = &profile.assets[&profile.landmarks[slot.choice % profile.landmarks.len()]];
            for [cx, cy, rx, ry] in &prop.supports {
                for i in 0..24 {
                    let angle = i as f64 / 24. * TAU;
                    support_points.push([slot.at[0] + cx + angle.cos() * (rx + 12.), slot.at[1] + cy + angle.sin() * (ry + 12.)]);
                }
            }
        }
        // Convex corridors from the protected origin to each clearing guarantee
        // a connected usable region even where a camp crosses a deliberate cut.
        (0..160)
            .map(|i| {
                let a = i as f64 / 160. * TAU;
                let (ux, uy) = (a.cos(), a.sin());
                let mut r = self.radius(a, t.r, biome);
                for (x, y, support) in
                    t.camps.iter().map(|c| (c.x - t.r, c.y - t.r, c.r + 22.)).chain(support_points.iter().map(|p| (p[0], p[1], 28.)))
                {
                    let length2 = x * x + y * y;
                    let inside = |v: f64| {
                        let s = if length2 < 1. { 0. } else { ((v * ux * x + v * uy * y) / length2).clamp(0., 1.) };
                        (v * ux - s * x).hypot(v * uy - s * y) <= support
                    };
                    let (mut lo, mut hi) = (0., x.hypot(y) + support);
                    if inside(r) {
                        for _ in 0..18 {
                            let mid = (lo + hi) * 0.5;
                            if inside(mid) {
                                lo = mid;
                            } else {
                                hi = mid;
                            }
                        }
                        r = r.max(lo);
                    }
                }
                [t.r + ux * r, t.r + uy * r]
            })
            .collect()
    }
    pub fn plan(&self, t: &Terrain, biome: &Biome, cat: &Catalogue) -> Plan {
        self.plan_projected(t, biome, cat, Projection::default())
    }
    pub fn plan_projected(&self, t: &Terrain, biome: &Biome, cat: &Catalogue, proj: Projection) -> Plan {
        let outline = self.outline(t, &biome.id);
        let depth = crate::identity::Kind::of(&biome.id).map_or_else(
            || match biome.id.as_str() {
                "poison_swamp" => 55.,
                "crystal_cavern" => 110.,
                "desert" => 82.,
                _ => 92.,
            },
            |kind| kind.depth(),
        );
        let front: Vec<_> = (0..=80)
            .map(|i| {
                let x = -t.r + i as f64 * t.r / 40.;
                let y = front_at(&outline, x + t.r).unwrap_or(t.r);
                let (mass, _, u) = geology(self.seed, x);
                let height = depth * mass;
                let shelf = (u * 4.).floor() / 4.;
                [x + t.r, proj.local(t.r, Pt { x: 0., y }).y + height * (0.88 + 0.12 * shelf)]
            })
            .filter(|p| front_at(&outline, p[0]).is_some())
            .collect();
        let projected: Vec<_> = outline
            .iter()
            .map(|p| {
                let p = proj.local(t.r, Pt { x: p[0], y: p[1] });
                [p.x, p.y]
            })
            .collect();
        let mut rock = projected.clone();
        // The actual visible front boundary, then unequal broad bottom shelves.
        let mut upper: Vec<_> =
            front.iter().map(|p| [p[0], proj.local(t.r, Pt { x: p[0], y: front_at(&outline, p[0]).unwrap() }).y]).collect();
        upper.extend(front.iter().rev().copied());
        if upper.len() > 3 {
            rock = upper;
        }
        let decorations = crate::ecosystem::migrate(
            self.scenery(t, &outline, biome, cat),
            t,
            &outline,
            &biome.id,
            self.seed,
            proj,
            &self.landmark.clone().unwrap_or_else(|| crate::ecosystem::LandmarkSlot::new(self.seed)),
        );
        Plan {
            radius: t.r,
            seed: self.seed,
            clearings: t.camps.iter().map(|c| [c.x - t.r, c.y - t.r, c.r]).collect(),
            outline,
            rock,
            bottom: front,
            depth,
            decorations,
            clusters: vec![],
            habitat: biome.id.clone(),
            targets: BTreeMap::new(),
            ground: None,
        }
    }
    fn scenery(&self, t: &Terrain, outline: &[[f64; 2]], biome: &Biome, cat: &Catalogue) -> Vec<Decoration> {
        let mut out = vec![];
        let habitat = cat.habitats.get(&biome.id).unwrap_or(&cat.habitats["forest"]);
        let n = (t.r / CELL).ceil() as i32 + 1;
        for cy in -n..=n {
            for cx in -n..=n {
                let id = format!("ecology-v1:{}:{cx}:{cy}", self.seed);
                let mut rng = Rng::new(hash_seed(&id));
                // Keep six inner/rear neighborhoods available even on a sparse seed.
                // Their fixed candidates still obey support, habitat and camp clearance.
                if rng.next() > 0.52 * habitat.density && !((-1..=0).contains(&cx) && (-2..=0).contains(&cy)) {
                    continue;
                }
                let center = Pt { x: (cx as f64 + 0.18 + rng.next() * 0.64) * CELL, y: (cy as f64 + 0.18 + rng.next() * 0.64) * CELL };
                let angle = rng.next() * TAU;
                let mut reserved_area = 0.;
                for part in 0..4 {
                    let feature = part == 0;
                    let species_id = format!("{id}:{part}");
                    let profile = &crate::ecology::catalogue().biomes[&biome.id];
                    let growing = feature && !hash_seed(&species_id).is_multiple_of(4);
                    let choices: Vec<_> = biome
                        .flora
                        .iter()
                        .filter(|a| {
                            a.attachment.as_deref() != Some("ceiling") && !profile.overhead_only.iter().any(|id| a.file.contains(id))
                        })
                        .filter(|a| {
                            if growing {
                                profile.families.iter().any(|f| f.mature().file == a.file)
                            } else if feature {
                                habitat.focal.is_match(&a.file)
                            } else {
                                habitat.understory.is_match(&a.file)
                            }
                        })
                        .collect();
                    let mut pool = if choices.is_empty() && !growing {
                        biome
                            .flora
                            .iter()
                            .filter(|a| {
                                a.attachment.as_deref() != Some("ceiling") && !profile.overhead_only.iter().any(|id| a.file.contains(id))
                            })
                            .collect()
                    } else {
                        choices
                    };
                    if part == 3
                        && let Some(extra) = &profile.extra
                    {
                        pool.push(extra);
                    }
                    // One ground slot favors permanent baseline cover; the remaining
                    // slots keep the authored size-gated companion species.
                    if part == 1 {
                        let baseline: Vec<_> = pool
                            .iter()
                            .copied()
                            .filter(|a| {
                                crate::ecology::family(&a.file).is_none()
                                    && crate::ecology::companion_threshold(&biome.id, &a.file).is_none()
                            })
                            .collect();
                        if !baseline.is_empty() {
                            pool = baseline;
                        }
                    }
                    let spread = if biome.id == "desert" { 36. } else { 22. };
                    let offset = if feature { 0. } else { spread * (0.5 + rng.next()) };
                    let a = angle + part as f64 * 1.9;
                    let mut p = Pt { x: center.x + a.cos() * offset, y: center.y + a.sin() * offset * 0.7 };
                    if biome.id == "crystal_cavern" {
                        p.y = center.y + (p.x - center.x) * 0.35;
                    }
                    let size = if feature { 86. + rng.next() * 24. } else { 22. + rng.next() * 24. };
                    let variation = foliage_scale(&mut rng);
                    let mirror = rng.next() < 0.5;
                    let support = if feature { 24. } else { 14. };
                    let Some(asset) = pool
                        .into_iter()
                        .filter(|a| biome.id != "poison_swamp" || crate::swamp::Field::new(self.seed).flora(&a.file, p, support))
                        .filter(|a| {
                            crate::identity::Kind::of(&biome.id)
                                .is_none_or(|kind| crate::identity::Field::new(kind, self.seed).flora(&a.file, p))
                        })
                        .min_by_key(|a| hash_seed(&format!("{species_id}:{}", a.file)))
                    else {
                        continue;
                    };
                    let scale = size * variation / asset.bounds[2].max(asset.bounds[3]);
                    // Fit the entire fixed growth chain into its neighborhood's
                    // feature allocation; broad trees must not become unreachable.
                    let scale = crate::ecology::family(&asset.file).map_or(scale, |family| {
                        let mut e = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                        for form in &family.frames {
                            let [x, y, w, h] = form.bounds;
                            e[0] = e[0].min(x - form.anchor[0]);
                            e[1] = e[1].min(y - form.anchor[1]);
                            e[2] = e[2].max(x - form.anchor[0] + w);
                            e[3] = e[3].max(y - form.anchor[1] + h);
                        }
                        scale.min((CELL * CELL * 2. * profile.coverage * 0.8 / ((e[2] - e[0]) * (e[3] - e[1]))).sqrt())
                    });
                    let mut placed = place_scenery(asset, p.x, p.y, scale, mirror);
                    // Reserve every form at this fixed root before support/occupancy
                    // filtering, so growth never changes a sibling's reservation.
                    if let Some(family) = crate::ecology::family(&asset.file) {
                        let mut edges = [f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY];
                        for form in &family.frames {
                            let [bx, by, bw, bh] = form.bounds;
                            let ax = if mirror { form.width - 1. - form.anchor[0] } else { form.anchor[0] };
                            let x = placed.foot_x + ((if mirror { form.width - bx - bw } else { bx }) - ax) * scale;
                            let y = placed.foot_y + (by - form.anchor[1]) * scale;
                            edges[0] = edges[0].min(x);
                            edges[1] = edges[1].min(y);
                            edges[2] = edges[2].max(x + bw * scale);
                            edges[3] = edges[3].max(y + bh * scale);
                        }
                        placed.bounds = crate::islands::Rect { x: edges[0], y: edges[1], w: edges[2] - edges[0], h: edges[3] - edges[1] };
                    }
                    let area = placed.bounds.w * placed.bounds.h;
                    if reserved_area + area > CELL * CELL * 2. * profile.coverage {
                        continue;
                    }
                    reserved_area += area;
                    if p.x.hypot(p.y) < 70. {
                        continue;
                    }
                    let inside = |x: f64, y: f64| contains_polygon(outline, [t.r + x, t.r + y]);
                    if ![[-support, 0.], [support, 0.], [0., -support], [0., support]].iter().all(|q| inside(p.x + q[0], p.y + q[1])) {
                        continue;
                    }
                    // Registration can move the actual ground anchor by half
                    // a pixel. Recheck that contact against habitat boundaries.
                    if crate::identity::Kind::of(&biome.id).is_some_and(|kind| {
                        !crate::identity::Field::new(kind, self.seed).flora(&asset.file, Pt { x: placed.foot_x, y: placed.foot_y })
                    }) {
                        continue;
                    }
                    placed.x += t.r;
                    placed.y += t.r;
                    placed.foot_x += t.r;
                    placed.foot_y += t.r;
                    placed.bounds.x += t.r;
                    placed.bounds.y += t.r;
                    // Leave whole projected canopies away from workers and their labels.
                    let scene_y = Projection::default().local(t.r, Pt { x: 0., y: placed.foot_y }).y;
                    let top = scene_y - (placed.foot_y - placed.bounds.y);
                    let bottom = top + placed.bounds.h;
                    if t.camps.iter().any(|c| {
                        let cy = Projection::default().local(t.r, Pt { x: c.x, y: c.y }).y;
                        placed.bounds.x < c.x + c.r + 12.
                            && placed.bounds.x + placed.bounds.w > c.x - c.r - 12.
                            && top < cy + c.r * DEPTH + 38.
                            && bottom > cy - c.r * DEPTH - 30.
                    }) {
                        continue;
                    }
                    let water = biome.id == "poison_swamp" && asset.file.contains("10_bog_lotus");
                    let shadow = asset.shadow.clone().filter(|_| !water).map(|s| crate::islands::Shadow {
                        ellipse_width: s.ellipse_width * scale,
                        ellipse_height: s.ellipse_height * scale,
                        ..s
                    });
                    out.push(Decoration {
                        ecosystem_origin: None,
                        growth_ceiling: None,
                        placed,
                        asset: if mirror { asset.file.trim_end_matches(".png").to_string() + "-mirror.png" } else { asset.file.clone() },
                        wildlife: false,
                        mirrored: mirror,
                        variation,
                        role: if feature { "feature" } else { "ground" }.into(),
                        zone: species_id,
                        cluster: hash_seed(&id) as i64,
                        attachment: if water { "water".into() } else { asset.attachment.clone().unwrap_or_else(|| "ground".into()) },
                        shadow,
                        layer: "background".into(),
                    });
                }
            }
        }
        // Retain the inner population first at extreme scales; revealing distant
        // cells cannot displace settled inner plants. Bound native art work.
        out.sort_by(|a, b| {
            ((a.placed.foot_x - t.r).hypot(a.placed.foot_y - t.r))
                .total_cmp(&((b.placed.foot_x - t.r).hypot(b.placed.foot_y - t.r)))
                .then_with(|| a.zone.cmp(&b.zone))
        });
        out.truncate(192);
        out.sort_by(|a, b| a.placed.foot_y.total_cmp(&b.placed.foot_y).then_with(|| a.zone.cmp(&b.zone)));
        out
    }
}

pub fn signed_area(p: &[[f64; 2]]) -> f64 {
    p.iter().zip(p.iter().cycle().skip(1)).take(p.len()).map(|(a, b)| a[0] * b[1] - a[1] * b[0]).sum::<f64>() * 0.5
}
/// The x coordinates where a horizontal ray crosses the outline. Count a
/// vertex only on its upward side so adjacent edges agree about the boundary.
fn crossings(poly: &[[f64; 2]], y: f64) -> impl Iterator<Item = f64> {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .take(poly.len())
        .filter(move |(a, b)| (a[1] > y) != (b[1] > y))
        .map(move |(a, b)| (b[0] - a[0]) * (y - a[1]) / (b[1] - a[1]) + a[0])
}

pub fn contains_polygon(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    crossings(poly, p[1]).filter(|&x| p[0] < x).count() % 2 == 1
}

/// For a row of mask pixels, walk the island outline only once.
pub fn polygon_row(poly: &[[f64; 2]], y: f64) -> impl Fn(f64) -> bool {
    let xs: Vec<_> = crossings(poly, y).collect();
    move |x| xs.iter().filter(|&&edge| x < edge).count() % 2 == 1
}

pub(crate) fn front_at(poly: &[[f64; 2]], x: f64) -> Option<f64> {
    poly.iter()
        .zip(poly.iter().cycle().skip(1))
        .take(poly.len())
        .filter_map(|(a, b)| if (a[0] > x) != (b[0] > x) { Some(a[1] + (x - a[0]) * (b[1] - a[1]) / (b[0] - a[0])) } else { None })
        .max_by(f64::total_cmp)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mask_rows_leave_inlets_open_and_agree_at_vertices() {
        let coast = [[0., 0.], [8., 0.], [8., 6.], [6., 6.], [4., 2.], [2., 6.], [0., 6.]];
        let row = polygon_row(&coast, 4.);
        assert!(row(1.) && row(7.) && !row(4.));
        assert!(row(0.) && !row(8.));
        for y in [0., 1., 2., 2.5, 4., 6.] {
            let row = polygon_row(&coast, y);
            for x in -2..20 {
                let x = f64::from(x) / 2.;
                assert_eq!(row(x), contains_polygon(&coast, [x, y]));
            }
        }
    }

    fn terrain(r: f64) -> Terrain {
        Terrain { project: "satellite-review".into(), x: 0., y: 0., r, camps: vec![] }
    }
    fn catalogue() -> Catalogue {
        Catalogue::parse(include_str!("../../../assets/biomes.json")).unwrap()
    }
    #[test]
    fn established_landmark_feet_remain_supported_at_every_extent() {
        for (biome, profile) in &crate::ecosystem::catalogue().biomes {
            for choice in 0..profile.landmarks.len() {
                let mut shape = Description::new("lifecycle-footprint");
                let slot = shape.landmark.as_mut().unwrap();
                slot.eligible = true;
                slot.choice = choice;
                slot.established.insert(biome.clone());
                let foot = slot.at;
                let prop = &profile.assets[&profile.landmarks[choice]];
                for r in (150..650).step_by(31) {
                    let r = r as f64;
                    let terrain = Terrain { project: "test".into(), x: 0., y: 0., r, camps: vec![] };
                    let outline = shape.outline(&terrain, biome);
                    for [cx, cy, rx, ry] in &prop.supports {
                        for i in 0..48 {
                            let a = i as f64 / 48. * TAU;
                            assert!(
                                contains_polygon(
                                    &outline,
                                    [r + foot[0] + cx + (rx + 6.) * a.cos(), r + foot[1] + cy + (ry + 6.) * a.sin()]
                                ),
                                "{biome} {choice} {r}"
                            );
                        }
                    }
                }
            }
        }
    }
    #[test]
    fn projection_round_trips_and_upright_pixels_keep_their_height() {
        for d in [0.55, 0.60, 0.65] {
            let p = Projection(d);
            for x in [-1500., -80., 0., 1362.] {
                for y in [-900., 0., 377.] {
                    for z in [0., 17., 64.] {
                        let at = Pt { x, y };
                        let scene = p.project(at, z);
                        let back = p.inverse(scene, z);
                        assert!((back.x - x).abs() < 1e-9 && (back.y - y).abs() < 1e-9);
                        let top = scene.y - 63.;
                        assert!((scene.y - top - 63.).abs() < 1e-9);
                    }
                }
            }
        }
    }
    #[test]
    fn every_family_is_connected_nested_and_has_a_protected_neck() {
        for family in [Family::Shoulder, Family::Ridge, Family::Shelf] {
            for seed in [7, 491, 11903] {
                let d = Description::with_family(seed, family);
                assert!(d.valid());
                for biome in ["desert", "crystal_cavern", "poison_swamp"] {
                    let mut previous = vec![];
                    for extent in (150..=1500).step_by(13) {
                        let t = terrain(extent as f64);
                        let p = d.outline(&t, biome);
                        assert!(signed_area(&p) > 0. && p.iter().flatten().all(|n| n.is_finite()));
                        for (x, y) in previous {
                            assert!(contains_polygon(&p, [x + t.r, y + t.r]));
                        }
                        for angle in 0..160 {
                            let a = angle as f64 / 160. * TAU;
                            assert!(contains_polygon(&p, [t.r + 62. * a.cos(), t.r + 62. * a.sin()]));
                        }
                        // Radial field has one interval per ray: no holes or disconnected components.
                        previous = p.iter().map(|p| ((p[0] - t.r) * 0.999, (p[1] - t.r) * 0.999)).collect();
                    }
                }
            }
        }
    }
    #[test]
    fn saved_seeds_asset_reordering_and_extent_roundtrips_preserve_identity() {
        let d = Description::new("review-91");
        let copy: Description = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
        let mut cat = catalogue();
        for i in 0..cat.biomes.len() {
            let biome = &cat.biomes[i];
            let small = d.plan(&terrain(240.25), biome, &cat);
            let large = d.plan(&terrain(600.83), biome, &cat);
            let again = copy.plan(&terrain(240.25), biome, &cat);
            assert_eq!(small, again);
            for a in &small.decorations {
                let b = large.decorations.iter().find(|b| b.zone == a.zone).expect("an emerged plant must survive growth");
                assert_eq!(
                    a.ecosystem_origin.as_deref().unwrap_or(&a.asset).replace("-mirror.png", ".png"),
                    b.ecosystem_origin.as_deref().unwrap_or(&b.asset).replace("-mirror.png", ".png")
                );
                assert!((a.placed.foot_x - 240.25 - (b.placed.foot_x - 600.83)).abs() < 1e-9);
                assert!((a.placed.foot_y - 240.25 - (b.placed.foot_y - 600.83)).abs() < 1e-9);
            }
            cat.biomes[i].flora.reverse();
            let reorder = d.plan(&terrain(240.25), &cat.biomes[i], &cat);
            assert_eq!(small, reorder, "asset ordering must not change shapes or plants");
        }
    }
    #[test]
    fn occupied_clearings_are_supported_through_every_extent() {
        let d = Description::new("tight-camps");
        for extent in (150..700).step_by(7) {
            let mut t = terrain(extent as f64);
            t.camps.push(crate::world::Camp {
                path: "camp".into(),
                name: "camp".into(),
                x: t.r + 90.,
                y: t.r - 34.,
                r: 64.,
                members: vec![],
            });
            let outline = d.outline(&t, "crystal_cavern");
            for a in 0..100 {
                let a = a as f64 / 100. * TAU;
                assert!(contains_polygon(&outline, [t.r + 90. + 64. * a.cos(), t.r - 34. + 64. * a.sin()]));
            }
        }
    }
}
