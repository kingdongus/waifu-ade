//! Generated islands: outline, rock underside, scenery and ground texture,
//! grown from a seed per project.

use crate::js::{Rng, TAU, cos, hash_seed, hex2, hypot, log, max_of, min_of, parse_hex, round, sin};
use crate::world::{Camp, Terrain, island_depth};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::f64::consts::PI;

// ---- the catalogue (app/assets/biomes.json, edited by hand) ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Shadow {
    #[serde(default = "yes")]
    pub enabled: bool,
    pub x: f64,
    pub y: f64,
    pub ellipse_width: f64,
    pub ellipse_height: f64,
    pub opacity: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct Asset {
    pub file: String,
    pub width: f64,
    pub height: f64,
    pub anchor: [f64; 2],
    pub bounds: [f64; 4],
    #[serde(default)]
    pub attachment: Option<String>,
    #[serde(default)]
    pub shadow: Option<Shadow>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Biome {
    pub id: String,
    pub name: String,
    pub ground: String,
    pub rim: String,
    pub rock: String,
    pub deep: String,
    pub clearing: String,
    pub accent: String,
    pub flora: Vec<Asset>,
    #[serde(default)]
    pub fauna: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct HabitatJson {
    pattern: String,
    focal: String,
    understory: String,
    density: f64,
}

#[derive(Debug, Clone)]
pub struct Habitat {
    pub pattern: String,
    pub focal: Regex,
    pub understory: Regex,
    pub density: f64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct GroundProfile {
    pub pattern: String,
    pub marks: String,
    pub earth: String,
    pub mineral: String,
}

#[derive(Debug, Clone)]
pub struct Catalogue {
    pub biomes: Vec<Biome>,
    pub habitats: BTreeMap<String, Habitat>,
    pub ground: BTreeMap<String, GroundProfile>,
}

impl Catalogue {
    pub fn parse(json: &str) -> Result<Catalogue, String> {
        #[derive(Deserialize)]
        struct Raw {
            biomes: Vec<Biome>,
            habitats: BTreeMap<String, HabitatJson>,
            ground: BTreeMap<String, GroundProfile>,
        }
        let raw: Raw = serde_json::from_str(json).map_err(|e| e.to_string())?;
        let habitats = raw
            .habitats
            .into_iter()
            .map(|(k, h)| {
                let re = |s: &str| Regex::new(s).map_err(|e| e.to_string());
                Ok((k, Habitat { pattern: h.pattern, focal: re(&h.focal)?, understory: re(&h.understory)?, density: h.density }))
            })
            .collect::<Result<_, String>>()?;
        Ok(Catalogue { biomes: raw.biomes, habitats, ground: raw.ground })
    }

    /// The chosen biome, else one picked by the project's hash.
    pub fn biome_for(&self, project: &str, selected: Option<&str>) -> &Biome {
        selected
            .and_then(|s| self.biomes.iter().find(|b| b.id == s))
            .unwrap_or(&self.biomes[hash_seed(project) as usize % self.biomes.len()])
    }

    fn habitat(&self, id: &str) -> &Habitat {
        self.habitats.get(id).unwrap_or(&self.habitats["forest"])
    }
}

/// Truncated normal: mean 1, sigma .1, within ±2 sigma.
pub fn foliage_scale(rng: &mut Rng) -> f64 {
    for _ in 0..8 {
        let a = rng.next();
        let b = rng.next();
        let scale = 1.0 + 0.1 * (-2.0 * log(f64::max(1e-12, a))).sqrt() * cos(2.0 * PI * b);
        if (0.8..=1.2).contains(&scale) {
            return scale;
        }
    }
    1.0
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

fn overlaps(a: Rect, b: Rect, padding: f64) -> bool {
    a.x < b.x + b.w + padding && a.x + a.w + padding > b.x && a.y < b.y + b.h + padding && a.y + a.h + padding > b.y
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Placed {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    #[serde(rename = "footX")]
    pub foot_x: f64,
    #[serde(rename = "footY")]
    pub foot_y: f64,
    pub bounds: Rect,
}

/// Ground anchors are authored in source pixels; reflect anchors and bounds when mirrored.
pub fn place_scenery(a: &Asset, foot_x: f64, foot_y: f64, scale: f64, mirrored: bool) -> Placed {
    let [bx, by, bw, bh] = a.bounds;
    let ax = if mirrored { a.width - 1.0 - a.anchor[0] } else { a.anchor[0] };
    let x = round(foot_x - ax * scale);
    let y = round(foot_y - a.anchor[1] * scale);
    Placed {
        x,
        y,
        w: a.width * scale,
        h: a.height * scale,
        foot_x: x + ax * scale,
        foot_y: y + a.anchor[1] * scale,
        bounds: Rect { x: x + (if mirrored { a.width - bx - bw } else { bx }) * scale, y: y + by * scale, w: bw * scale, h: bh * scale },
    }
}

pub fn scenery_fits_terrain(p: &Placed, t: &Terrain) -> bool {
    let r = t.r;
    let Rect { x, y, w, h } = p.bounds;
    if hypot(p.foot_x - r, p.foot_y - r) > r * 0.92 {
        return false;
    }
    if overlaps(p.bounds, Rect { x: r * 0.5, y: 20.0, w: r, h: 24.0 }, 10.0) {
        return false;
    }
    !t.camps.iter().any(|c| {
        hypot(f64::max(x, f64::min(c.x, x + w)) - c.x, f64::max(y, f64::min(c.y, y + h)) - c.y) < c.r + 12.0
            || overlaps(p.bounds, Rect { x: c.x - c.r * 0.825, y: c.y - c.r - 20.0, w: c.r * 1.65, h: 38.0 }, 6.0)
    })
}

pub fn habitat_offset(pattern: &str, rng: &mut Rng, angle: f64) -> (f64, f64) {
    let a = rng.next() * TAU;
    let n = rng.next() + rng.next() + rng.next() - 1.5;
    match pattern {
        "vein" => {
            let along = (rng.next() - 0.5) * 150.0;
            let cross = n * 16.0;
            (cos(angle) * along - sin(angle) * cross, sin(angle) * along + cos(angle) * cross)
        }
        "sparse" => {
            let d = 38.0 + rng.next().sqrt() * 50.0;
            (cos(a) * d, sin(a) * d * 0.65)
        }
        "shade" => (n * 46.0, 12.0 + (rng.next() + rng.next() - 1.0) * 26.0),
        "ruin" => {
            let x = round(n * 3.0) * 20.0 + (rng.next() - 0.5) * 8.0;
            let y = 18.0 + (rng.next() - 0.5) * 38.0;
            (x, y)
        }
        _ => {
            let d = rng.next().sqrt() * if pattern == "thicket" { 44.0 } else { 65.0 };
            (cos(a) * d, sin(a) * d * if pattern == "reef" { 0.45 } else { 0.65 } + 12.0)
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Decoration {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ecosystem_origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub growth_ceiling: Option<usize>,
    #[serde(flatten)]
    pub placed: Placed,
    pub asset: String,
    pub wildlife: bool,
    pub mirrored: bool,
    pub variation: f64,
    pub role: String,
    pub zone: String,
    pub cluster: i64,
    pub attachment: String,
    pub shadow: Option<Shadow>,
    pub layer: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cluster {
    pub x: f64,
    pub y: f64,
    pub angle: f64,
    pub asset: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroundLayer {
    pub kind: String,
    pub color: String,
    pub polygons: Vec<Vec<[f64; 2]>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GroundFeature {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub angle: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Ground {
    pub size: f64,
    pub pattern: String,
    pub marks: String,
    pub layers: Vec<GroundLayer>,
    pub features: Vec<GroundFeature>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Plan {
    #[serde(skip_serializing)]
    pub radius: f64,
    #[serde(skip_serializing)]
    pub seed: u32,
    #[serde(skip_serializing)]
    pub clearings: Vec<[f64; 3]>,
    pub outline: Vec<[f64; 2]>,
    pub rock: Vec<[f64; 2]>,
    pub bottom: Vec<[f64; 2]>,
    pub depth: f64,
    pub decorations: Vec<Decoration>,
    pub clusters: Vec<Cluster>,
    pub habitat: String,
    pub targets: BTreeMap<String, i64>,
    pub ground: Option<Ground>,
}

/// How far the plateau's rim (the bright band under its edge) hangs below the outline, in island units.
pub const RIM_DROP: f64 = 9.0;

/// The island's shape, before scenery.
pub fn island_base(t: &Terrain) -> Plan {
    let r = t.r;
    let mut rng = Rng::new(hash_seed(&t.project));
    let depth = island_depth(r);
    let phase = rng.next() * TAU;
    let outline: Vec<[f64; 2]> = (0..64)
        .map(|i| {
            let a = i as f64 / 64.0 * TAU;
            let edge = r * (0.955 + 0.018 * sin(a * 5.0 + phase) + 0.014 * sin(a * 9.0 - phase));
            [r + cos(a) * edge, r + sin(a) * edge]
        })
        .collect();
    let bottom = vec![
        [r * 0.2, r * 1.19 + depth * 0.25],
        [r * 0.48, r * 1.71 + depth * 0.6],
        [r * 0.72, r * 1.92 + depth],
        [r * 0.98, r * 1.88 + depth * 0.84],
        [r * 1.18, r * 1.96 + depth],
        [r * 1.53, r * 1.62 + depth * 0.7],
        [r * 1.82, r * 1.2 + depth * 0.3],
    ];
    let rock = outline[..33].iter().copied().chain(bottom.iter().copied()).collect();
    Plan {
        radius: r,
        seed: hash_seed(&t.project),
        clearings: vec![],
        outline,
        rock,
        bottom,
        depth,
        decorations: vec![],
        clusters: vec![],
        habitat: String::new(),
        targets: BTreeMap::new(),
        ground: None,
    }
}

/// The whole island.
pub fn island_plan(t: &Terrain, biome: &Biome, cat: &Catalogue) -> Plan {
    let mut base = island_base(t);
    let r = t.r;
    let mut rng = Rng::new(hash_seed(&t.project));
    rng.next();
    let habitat = cat.habitat(&biome.id);
    let usable = PI * (r * r - t.camps.iter().map(|c| c.r * c.r).sum::<f64>());
    let cluster_goal = f64::min(6.0, 2.0 + (usable / 220000.0).floor()) as usize;
    let count = round(f64::min(48.0, f64::max(24.0, usable / 10000.0)) * habitat.density * 1.15);
    let t_cluster = round(count * 0.65);
    let t_edge = round(count * 0.2);
    let t_isolated = count - t_cluster - t_edge;
    let (mut n_cluster, mut n_edge, mut n_isolated) = (0.0, 0.0, 0.0);
    let flora: Vec<&Asset> = biome.flora.iter().filter(|a| a.attachment.as_deref() != Some("ceiling")).collect();
    let focal: Vec<&Asset> = flora.iter().copied().filter(|a| habitat.focal.is_match(&a.file)).collect();
    let small: Vec<&Asset> = flora.iter().copied().filter(|a| habitat.understory.is_match(&a.file)).collect();
    let fauna: Vec<&Asset> = biome.fauna.iter().collect();
    fn pick<'a>(pool: &[&'a Asset], rng: &mut Rng) -> Option<&'a Asset> {
        pool.get((rng.next() * pool.len() as f64).floor() as usize).copied()
    }
    let position = |rng: &mut Rng| {
        let a = rng.next() * TAU;
        let d = rng.next().sqrt() * r * 0.88;
        (r + cos(a) * d, r + sin(a) * d)
    };
    let mut decorations: Vec<Decoration> = vec![];
    let mut clusters: Vec<Cluster> = vec![];

    #[allow(clippy::too_many_arguments)]
    fn place(
        rng: &mut Rng,
        t: &Terrain,
        decorations: &mut Vec<Decoration>,
        asset: &Asset,
        point: (f64, f64),
        size: f64,
        role: &str,
        zone: &str,
        cluster: i64,
    ) -> Option<Decoration> {
        let r = t.r;
        let wildlife = role == "wildlife";
        let variation = if wildlife { 1.0 } else { foliage_scale(rng) };
        let mirrored = !wildlife && rng.next() < 0.5;
        let placed = place_scenery(asset, point.0, point.1, size * variation / f64::max(asset.bounds[2], asset.bounds[3]), mirrored);
        if !scenery_fits_terrain(&placed, t) {
            return None;
        }
        let b = placed.bounds;
        if decorations.iter().any(|d| {
            let related = cluster >= 0 && cluster == d.cluster && !wildlife && !d.wildlife;
            if related && role == "ground" && d.role == "feature" {
                return false;
            }
            let inset = if related { f64::min(b.w, b.h) * 0.3 } else { 2.0 };
            overlaps(Rect { x: b.x + inset, y: b.y + inset, w: b.w - inset * 2.0, h: b.h - inset * 2.0 }, d.placed.bounds, 0.0)
        }) {
            return None;
        }
        let shadow = asset.shadow.clone().map(|s| Shadow {
            ellipse_width: s.ellipse_width * placed.w / asset.width,
            ellipse_height: s.ellipse_height * placed.h / asset.height,
            ..s
        });
        let layer = if role == "ground" && placed.foot_y > r * 1.3 { "foreground" } else { "background" };
        let d = Decoration {
            ecosystem_origin: None,
            growth_ceiling: None,
            asset: if mirrored { asset.file.trim_end_matches(".png").to_string() + "-mirror.png" } else { asset.file.clone() },
            placed,
            wildlife,
            mirrored,
            variation,
            role: role.into(),
            zone: zone.into(),
            cluster,
            attachment: asset.attachment.clone().unwrap_or_else(|| "ground".into()),
            shadow,
            layer: layer.into(),
        };
        decorations.push(d.clone());
        Some(d)
    }

    // Stage one: a few landmarks across usable terrain.
    for _attempt in 0..100 {
        if clusters.len() >= cluster_goal {
            break;
        }
        let point = position(&mut rng);
        let Some(asset) = pick(if focal.is_empty() { &flora } else { &focal }, &mut rng) else { break };
        if clusters.iter().any(|c| hypot(point.0 - c.x, point.1 - c.y) < f64::min(160.0, r * 0.48)) {
            continue;
        }
        let size = f64::min(126.0, f64::max(86.0, r * 0.28));
        if let Some(landmark) = place(&mut rng, t, &mut decorations, asset, point, size, "feature", "cluster", clusters.len() as i64) {
            n_cluster += 1.0;
            clusters.push(Cluster {
                x: landmark.placed.foot_x,
                y: landmark.placed.foot_y,
                angle: rng.next() * PI,
                asset: asset.file.clone(),
            });
        }
    }
    // Some wildlife space before the understory.
    for _attempt in 0..80 {
        if decorations.iter().filter(|d| d.wildlife).count() >= 2 {
            break;
        }
        let asset = pick(&fauna, &mut rng); // argument order: the asset first, then the position
        let point = position(&mut rng);
        if let Some(asset) = asset {
            place(&mut rng, t, &mut decorations, asset, point, 36.0, "wildlife", "isolated", -1);
        }
    }
    // Stage two: habitats first; edge and isolated pieces stay a minority.
    for attempt in 0..240 {
        let bucket = attempt % 20;
        let zone = if bucket < 13 {
            "cluster"
        } else if bucket < 17 {
            "edge"
        } else {
            "isolated"
        };
        let (total, target) = match zone {
            "cluster" => (n_cluster, t_cluster),
            "edge" => (n_edge, t_edge),
            _ => (n_isolated, t_isolated),
        };
        if total >= target || (zone == "cluster" && clusters.is_empty()) {
            continue;
        }
        let cluster: i64 = if zone == "cluster" { (rng.next() * clusters.len() as f64).floor() as i64 } else { -1 };
        let c = if cluster >= 0 { clusters.get(cluster as usize).cloned() } else { None };
        let point = if let Some(c) = &c {
            let o = habitat_offset(&habitat.pattern, &mut rng, c.angle);
            (c.x + o.0, c.y + o.1)
        } else if zone == "edge" {
            let a = rng.next() * TAU;
            let d = r * (0.81 + rng.next() * 0.07);
            (r + cos(a) * d, r + sin(a) * d)
        } else {
            position(&mut rng)
        };
        let mut pool: Vec<&Asset> = if small.is_empty() { flora.clone() } else { small.clone() };
        if let Some(c) = &c
            && ["stump", "log", "boulder"].iter().any(|w| c.asset.contains(w))
            && (habitat.pattern == "shade" || habitat.pattern == "thicket")
        {
            let fungi: Vec<&Asset> = pool
                .iter()
                .copied()
                .filter(|a| ["fungi", "mushroom", "toadstool", "moss", "fern"].iter().any(|w| a.file.contains(w)))
                .collect();
            if !fungi.is_empty() {
                pool = fungi;
            }
        }
        let role = if zone == "isolated" && n_isolated == 0.0 {
            "feature"
        } else if rng.next() < 0.35 {
            "accent"
        } else {
            "ground"
        };
        let source = if role == "feature" && !focal.is_empty() { &focal } else { &pool };
        let Some(asset) = pick(source, &mut rng) else { continue };
        let size = match role {
            "feature" => 82.0,
            "accent" => 48.0,
            _ => 28.0,
        };
        if place(&mut rng, t, &mut decorations, asset, point, size, role, zone, cluster).is_some() {
            match zone {
                "cluster" => n_cluster += 1.0,
                "edge" => n_edge += 1.0,
                _ => n_isolated += 1.0,
            }
        }
    }
    decorations.sort_by(|a, b| a.placed.foot_y.partial_cmp(&b.placed.foot_y).unwrap_or(std::cmp::Ordering::Equal));
    base.decorations = decorations;
    base.clusters = clusters;
    base.habitat = habitat.pattern.clone();
    base.targets =
        BTreeMap::from([("cluster".into(), t_cluster as i64), ("edge".into(), t_edge as i64), ("isolated".into(), t_isolated as i64)]);
    base.ground = Some(ground_plan(t, biome, cat));
    base
}

/// A shadow and, under landmarks, a patch of ground at a decoration's foot (`sceneryContact`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Contact {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub patch: Option<Rect>,
}

pub fn scenery_contact(d: &Decoration) -> Option<Contact> {
    if d.attachment == "ceiling" || d.shadow.as_ref().is_some_and(|s| !s.enabled) {
        return None;
    }
    let feature = d.role == "feature";
    let tree = ["tree", "willow", "palm", "mangrove"].iter().any(|w| d.asset.contains(w));
    let w = round(match &d.shadow {
        Some(s) => f64::max(5.0, f64::min(if feature { 48.0 } else { 28.0 }, s.ellipse_width)),
        None => f64::max(5.0, f64::min(if feature { 32.0 } else { 20.0 }, d.placed.bounds.w * if tree { 0.3 } else { 0.6 })),
    });
    let h = match &d.shadow {
        Some(s) => f64::max(2.0, f64::min(8.0, round(s.ellipse_height))),
        None if feature => 4.0,
        None if d.role == "ground" => 2.0,
        None => 3.0,
    };
    let (x, y) = (d.placed.foot_x, d.placed.foot_y);
    let patch_w = round(f64::min(64.0, w * 1.7));
    Some(Contact {
        x: round(x - w / 2.0),
        y: round(y - h / 2.0),
        w,
        h,
        patch: feature.then(|| Rect { x: round(x - patch_w / 2.0), y: round(y - 4.0), w: patch_w, h: 8.0 }),
    })
}

/// Two colours mixed, as `a + (b − a)·t` for each channel. The islands' colours are recorded with this
/// form; `blend_ground` is the same mix written the other way, and rounds differently in the last bit.
pub fn blend(a: &str, b: &str, t: f64) -> String {
    let (aa, bb) = (parse_hex(a), parse_hex(b));
    format!("#{}", (0..3).map(|i| hex2(round(aa[i] + (bb[i] - aa[i]) * t))).collect::<String>())
}

/// Two colours mixed, as `a·(1−t) + b·t` for each channel: the form the ground's colours are recorded with.
pub fn blend_ground(a: &str, b: &str, t: f64) -> String {
    let (aa, bb) = (parse_hex(a), parse_hex(b));
    format!("#{}", (0..3).map(|i| hex2(round(aa[i] * (1.0 - t) + bb[i] * t))).collect::<String>())
}

// ---- ground texture ----

fn snap(n: f64) -> f64 {
    round(n / 2.0) * 2.0
}

fn bounds_of(points: &[[f64; 2]]) -> Rect {
    let xs = points.iter().map(|p| p[0]);
    let ys = points.iter().map(|p| p[1]);
    let (x0, x1, y0, y1) = (min_of(xs.clone()), max_of(xs), min_of(ys.clone()), max_of(ys));
    Rect { x: x0, y: y0, w: x1 - x0, h: y1 - y0 }
}

fn intersects(a: Rect, b: Rect) -> bool {
    a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y
}

pub fn ground_detail_allowed(points: &[[f64; 2]], t: &Terrain) -> bool {
    let r = t.r;
    let b = bounds_of(points);
    if points.iter().any(|[x, y]| hypot(x - r, y - r) > r * 0.915) {
        return false;
    }
    if intersects(b, Rect { x: r * 0.5 - 12.0, y: 8.0, w: r + 24.0, h: 48.0 }) {
        return false;
    }
    !t.camps.iter().any(|c: &Camp| {
        let x = f64::max(b.x - 56.0, f64::min(c.x, b.x + b.w + 56.0));
        let y = f64::max(b.y - 84.0, f64::min(c.y, b.y + b.h));
        hypot(x - c.x, y - c.y) < c.r + 8.0
            || intersects(b, Rect { x: c.x - c.r * 0.825 - 8.0, y: c.y - c.r - 28.0, w: c.r * 1.65 + 16.0, h: 54.0 })
    })
}

fn rect_poly(x: f64, y: f64, w: f64, h: f64) -> Vec<[f64; 2]> {
    vec![[snap(x), snap(y)], [snap(x + w), snap(y)], [snap(x + w), snap(y + h)], [snap(x), snap(y + h)]]
}

fn stroke(points: &[[f64; 2]], width: f64) -> Vec<Vec<[f64; 2]>> {
    let n = points.len();
    let edges: Vec<[[f64; 2]; 2]> = (0..n)
        .map(|i| {
            let (a, b) = (points[i.saturating_sub(1)], points[usize::min(n - 1, i + 1)]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let d = {
                let h = hypot(dx, dy);
                if h == 0.0 { 1.0 } else { h }
            };
            let p = points[i];
            [-1.0, 1.0].map(|side: f64| [round(p[0] - dy / d * width / 2.0 * side), round(p[1] + dx / d * width / 2.0 * side)])
        })
        .collect();
    let mut poly: Vec<[f64; 2]> = edges.iter().map(|e| e[0]).collect();
    poly.extend(edges.iter().rev().map(|e| e[1]));
    vec![poly]
}

#[allow(clippy::too_many_arguments)]
fn patch(cx: f64, cy: f64, w: f64, h: f64, angle: f64, rng: &mut Rng, angular: bool) -> Vec<[f64; 2]> {
    let mut points: Vec<[f64; 2]> = vec![];
    for i in 0..12 {
        let a = i as f64 / 12.0 * TAU;
        let k = 0.76 + rng.next() * 0.24;
        let (x, y) = (cos(a) * w * k, sin(a) * h * k);
        let p = [snap(cx + cos(angle) * x - sin(angle) * y), snap(cy + sin(angle) * x + cos(angle) * y)];
        if !angular && let Some(last) = points.last().copied() {
            points.push([p[0], last[1]]);
        }
        points.push(p);
    }
    points
}

/// The ground's texture for one island: its patches and marks, by the biome's profile.
pub fn ground_plan(t: &Terrain, biome: &Biome, cat: &Catalogue) -> Ground {
    let profile = cat.ground.get(&biome.id).unwrap_or(&cat.ground["forest"]);
    let mut rng = Rng::from_text(&format!("{}:ground:{}", t.project, biome.id));
    let r = t.r;
    let mut layers = vec![
        GroundLayer { kind: "soil".into(), color: blend_ground(&biome.ground, &profile.earth, 0.34), polygons: vec![] },
        GroundLayer { kind: "material".into(), color: blend_ground(&biome.ground, &profile.mineral, 0.15), polygons: vec![] },
        GroundLayer { kind: "shadow".into(), color: blend_ground(&biome.ground, "#10151a", 0.22), polygons: vec![] },
        GroundLayer {
            kind: "grain".into(),
            color: blend_ground(&biome.ground, &profile.mineral, if biome.id == "crystal_cavern" { 0.18 } else { 0.24 }),
            polygons: vec![],
        },
    ];
    let mut features: Vec<GroundFeature> = vec![];
    let target = f64::min(20.0, f64::max(10.0, round(r / 24.0))) as usize;
    let put = |layers: &mut Vec<GroundLayer>, layer: usize, points: Vec<[f64; 2]>| -> bool {
        if ground_detail_allowed(&points, t) {
            layers[layer].polygons.push(points);
            true
        } else {
            false
        }
    };
    let (pattern, marks) = (profile.pattern.as_str(), profile.marks.as_str());
    for _attempt in 0..240 {
        if features.len() >= target {
            break;
        }
        let a = rng.next() * TAU;
        let d = rng.next().sqrt() * r * 0.87;
        let (cx, cy) = (snap(r + cos(a) * d), snap(r + sin(a) * d));
        if !ground_detail_allowed(&[[cx, cy]], t) {
            continue;
        }
        let mut w = 26.0 + rng.next() * 55.0;
        let mut h = if pattern == "sand" { 8.0 + rng.next() * 14.0 } else { 16.0 + rng.next() * 26.0 };
        let angle = match pattern {
            "sand" => 0.12,
            "paving" => 0.0,
            _ => (rng.next() - 0.5) * 1.1,
        };
        if features.iter().any(|f| hypot(cx - f.x, cy - f.y) < 34.0) {
            continue;
        }
        for _fit in 0..4 {
            let points = if pattern == "paving" {
                rect_poly(cx - w * 0.65, cy - h, w * 1.3, h * 2.0)
            } else {
                patch(cx, cy, w, h, angle, &mut rng, pattern == "facets" || pattern == "fracture")
            };
            if put(&mut layers, features.len() % 2, points) {
                features.push(GroundFeature { x: cx, y: cy, w, h, angle });
                break;
            }
            w *= 0.7;
            h *= 0.7;
        }
    }
    let details = f64::min(120.0, round(r / 2.0)) as usize;
    for i in 0..details {
        let f = if features.is_empty() { None } else { Some(&features[(rng.next() * features.len() as f64).floor() as usize]) };
        let a = rng.next() * TAU;
        let d = rng.next().sqrt() * r * 0.87;
        let clustered = f.is_some() && i % 5 < 3;
        let x = snap(match (clustered, f) {
            (true, Some(f)) => f.x + (rng.next() - 0.5) * f.w * 2.4,
            _ => r + cos(a) * d,
        });
        let y = snap(match (clustered, f) {
            (true, Some(f)) => f.y + (rng.next() - 0.5) * f.h * 2.8,
            _ => r + sin(a) * d,
        });
        match marks {
            "grass" => {
                put(
                    &mut layers,
                    3,
                    vec![
                        [x - 3.0, y + 2.0],
                        [x - 4.0, y - 4.0],
                        [x - 1.0, y - 1.0],
                        [x, y - 6.0],
                        [x + 2.0, y],
                        [x + 4.0, y - 3.0],
                        [x + 3.0, y + 2.0],
                    ],
                );
            }
            "ripples" => {
                let w = 7.0 + rng.next() * 14.0;
                for poly in stroke(&[[x - w, y + 2.0], [x - w * 0.3, y], [x + w * 0.35, y], [x + w, y - 2.0]], 2.0) {
                    put(&mut layers, if i % 3 != 0 { 3 } else { 2 }, poly);
                }
            }
            "veins" | "cracks" | "circuit" => {
                if i % 4 == 0 {
                    let dx = 14.0 + rng.next() * 24.0;
                    let dy = (rng.next() - 0.5) * 30.0;
                    let elbow = marks == "circuit";
                    let pts = [
                        [x, y],
                        [x + dx * 0.5, y + if elbow { 0.0 } else { dy * 0.3 }],
                        [x + dx * 0.5 + 3.0, y + dy],
                        [x + dx, y + dy + 4.0],
                    ];
                    for poly in stroke(&pts, 2.0) {
                        put(&mut layers, if marks == "cracks" { 2 } else { 3 }, poly);
                    }
                } else if marks == "veins" {
                    put(&mut layers, 3, vec![[x, y - 3.0], [x + 4.0, y], [x, y + 3.0], [x - 2.0, y]]);
                } else {
                    let w = 2.0 + rng.next() * 4.0;
                    put(&mut layers, 3, rect_poly(x, y, w, 2.0));
                }
            }
            "petals" => {
                put(&mut layers, 3, vec![[x, y - 3.0], [x + 3.0, y], [x, y + 2.0], [x - 4.0, y]]);
            }
            _ => {
                let w = 3.0 + rng.next() * 5.0;
                let h = 2.0 + rng.next() * 2.0;
                put(&mut layers, if i % 3 != 0 { 3 } else { 2 }, rect_poly(x, y, w, h));
            }
        }
    }
    Ground { size: r * 2.0, pattern: pattern.into(), marks: marks.into(), layers, features }
}
