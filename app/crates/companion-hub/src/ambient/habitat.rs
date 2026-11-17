//! Environmental tags and safe local space. These are not physics/click bodies.
use super::{Behaviour, Species, distance};
use crate::{
    hearth::{self, Composition, art},
    islands::Plan,
    js::Rng,
    world::{Pt, Terrain},
};
use serde::Deserialize;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Deserialize)]
struct Tags {
    match_any: Vec<String>,
    #[serde(default)]
    ground: Vec<String>,
    #[serde(default)]
    hover: Vec<String>,
    #[serde(default)]
    perch: Vec<String>,
}
static TAGS: LazyLock<BTreeMap<String, Vec<Tags>>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../../assets/ambient/habitats.json")).expect("bundled habitat tags"));

fn scenery_tags(biome: &str, name: &str) -> [Vec<&'static str>; 3] {
    let mut tags = [vec!["ground"], vec![], vec![]];
    for rule in TAGS.get("*").into_iter().flatten().chain(TAGS.get(biome).into_iter().flatten()) {
        if rule.match_any.iter().any(|p| name.contains(p)) {
            for (out, source) in tags.iter_mut().zip([&rule.ground, &rule.hover, &rule.perch]) {
                out.extend(source.iter().map(String::as_str));
            }
        }
    }
    tags
}

#[derive(Clone, Copy, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    fn bounds([l, t, r, b]: [f64; 4], padding: f64) -> Self {
        Self { x: l - padding, y: t - padding, w: r - l + padding * 2., h: b - t + padding * 2. }
    }
    pub fn near(&self, p: Pt, padding: f64) -> bool {
        p.x > self.x - padding && p.x < self.x + self.w + padding && p.y > self.y - padding && p.y < self.y + self.h + padding
    }
    pub fn overlaps(&self, other: Self) -> bool {
        self.x < other.x + other.w && self.x + self.w > other.x && self.y < other.y + other.h && self.y + self.h > other.y
    }
}
#[derive(Clone, Debug)]
pub struct Spot {
    pub at: Pt,
    pub tags: Vec<String>,
}
impl Spot {
    pub fn new(at: Pt, tags: &[&str]) -> Self {
        Self { at, tags: tags.iter().map(|s| s.to_string()).collect() }
    }
}
#[derive(Clone, Debug)]
pub struct Habitat {
    pub obstacles: Option<(crate::obstacles::Field, [f64; 2])>,
    pub outline: Vec<[f64; 2]>,
    pub cutouts: Vec<Vec<[f64; 2]>>,
    pub avoid: Vec<Rect>,
    pub clearings: Vec<[f64; 3]>,
    pub spots: Vec<Spot>,
}
impl Habitat {
    fn bounds(&self) -> [f64; 4] {
        self.outline.iter().fold([f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY], |b, p| {
            [b[0].min(p[0]), b[1].min(p[1]), b[2].max(p[0]), b[3].max(p[1])]
        })
    }
    pub fn area(&self) -> f64 {
        let [l, t, r, b] = self.bounds();
        (r - l) * (b - t) * 0.78
    }
    fn contains(&self, p: Pt) -> bool {
        let inside = |polygon: &[[f64; 2]]| {
            let mut found = false;
            for (a, b) in polygon.iter().zip(polygon.iter().cycle().skip(1)).take(polygon.len()) {
                if (a[1] > p.y) != (b[1] > p.y) && p.x < (b[0] - a[0]) * (p.y - a[1]) / (b[1] - a[1]) + a[0] {
                    found = !found;
                }
            }
            found
        };
        inside(&self.outline) && !self.cutouts.iter().any(|p| inside(p))
    }
    pub fn safe(&self, at: Pt, s: &Species) -> bool {
        if !s.airborne() && self.obstacles.is_some_and(|(f, o)| !f.clear(Pt { x: at.x - o[0], y: at.y - o[1] }, s.size as f64 * 0.4 + 4.)) {
            return false;
        }
        let top = s.top_left(at, false);
        // Keep the whole native frame (plus a little erosion margin) on terrain.
        let rect = Rect { x: top.x - 5., y: top.y - 5., w: s.size as f64 + 10., h: s.size as f64 + 10. };
        [
            Pt { x: rect.x, y: rect.y },
            Pt { x: rect.x + rect.w, y: rect.y },
            Pt { x: rect.x, y: rect.y + rect.h },
            Pt { x: rect.x + rect.w, y: rect.y + rect.h },
        ]
        .iter()
        .all(|&p| self.contains(p))
            && !self.avoid.iter().any(|r| {
                r.overlaps(if s.behaviour == Behaviour::Percher {
                    // A perch touches the feet, not the transparent pixels below them.
                    Rect { h: s.anchor[1] + 4., ..rect }
                } else {
                    rect
                })
            })
            && !self.clearings.iter().any(|&[x, y, r]| distance(at, Pt { x, y }) < r + s.size as f64 * 0.6)
    }
    pub fn route(&self, from: Pt, to: Pt, s: &Species) -> bool {
        // Check intermediate positions too: two safe endpoints can straddle a prop or concave shoreline.
        let steps = (distance(from, to) / 3.).ceil().max(1.) as usize;
        (1..=steps).all(|i| {
            self.safe(
                Pt { x: from.x + (to.x - from.x) * i as f64 / steps as f64, y: from.y + (to.y - from.y) * i as f64 / steps as f64 },
                s,
            )
        })
    }
    pub(super) fn spawn(&self, s: &Species, rng: &mut Rng, occupied: &[Pt]) -> Option<Pt> {
        let valid = |p| self.safe(p, s) && occupied.iter().all(|&at| distance(at, p) > 36.);
        for tag in &s.preferred {
            let choices: Vec<_> = self.spots.iter().filter(|p| p.tags.contains(tag) && valid(p.at)).collect();
            if !choices.is_empty() {
                return Some(choices[(rng.next() * choices.len() as f64) as usize].at);
            }
        }
        let [l, t, r, b] = self.bounds();
        for _ in 0..384 {
            let p = Pt { x: l + rng.next() * (r - l), y: t + rng.next() * (b - t) };
            if valid(p) {
                return Some(p);
            }
        }
        None // A crowded island is allowed to stay empty rather than cover an interaction.
    }
    pub fn project(t: &Terrain, plan: &Plan, biome: &str) -> Self {
        let mut h = Self {
            obstacles: crate::obstacles::Field::of(biome, plan.seed).map(|f| (f, [plan.radius, plan.radius])),
            outline: plan.outline.clone(),
            cutouts: vec![],
            avoid: vec![Rect { x: t.r * 0.5, y: 6., w: t.r, h: 55. }],
            clearings: t.camps.iter().map(|c| [c.x, c.y, c.r + 16.]).collect(),
            spots: vec![],
        };
        for c in &t.camps {
            h.avoid.push(Rect { x: c.x - c.r * 1.25, y: c.y - c.r - 28., w: c.r * 2.5, h: 44. });
        }
        for d in &plan.decorations {
            let b = d.placed.bounds;
            h.avoid.push(Rect { x: b.x - 3., y: b.y - 3., w: b.w + 6., h: b.h + 6. });
            if d.wildlife {
                continue;
            }
            let name = d.asset.rsplit('/').next().unwrap_or(&d.asset);
            let [ground, hover, perch] = scenery_tags(biome, name);
            for x in [b.x - 28., b.x + b.w + 28.] {
                h.spots.push(Spot::new(Pt { x, y: d.placed.foot_y }, &ground));
                if !hover.is_empty() {
                    h.spots.push(Spot::new(Pt { x, y: b.y + 12. }, &hover));
                }
            }
            if !perch.is_empty() && crate::ecology::family(&d.asset).is_none() {
                for x in [b.x + b.w * 0.3, b.x + b.w * 0.5, b.x + b.w * 0.7] {
                    h.spots.push(Spot::new(Pt { x, y: b.y - 2. }, &perch));
                }
            }
            h.spots.push(Spot::new(Pt { x: d.placed.foot_x, y: b.y + b.h + 25. }, &["sandy_path", "ground"]));
        }
        h
    }
    pub fn hearth(composition: &Composition, art: &art::Catalogue) -> Self {
        let mut h = Self {
            obstacles: None,
            outline: composition.outline.clone(),
            cutouts: composition.cutouts.clone(),
            avoid: vec![],
            clearings: vec![],
            spots: vec![],
        };
        for b in &composition.buildings {
            // Reserve every stage once; working companions must not move a critter's home.
            for stage in 0..composition.stages.len() {
                let (sprite, scale) = art.building(composition, b, stage);
                let mut bounds = sprite.bounds_at(b.at, scale);
                bounds[3] += 32.; // building name, badge and action text
                h.avoid.push(Rect::bounds(bounds, 10.));
            }
            h.spots.push(Spot::new(Pt { x: b.at[0] - 36., y: b.at[1] + 66. }, &["building_door", "warm_spot", "ground"]));
        }
        // The Beacon pillar, labels and base remain unobstructed.
        h.avoid.push(Rect { x: -65., y: -hearth::RADIUS, w: 130., h: hearth::RADIUS + 82. });
        for at in composition.spare_slots.values() {
            h.avoid.push(Rect { x: at[0] - 32., y: at[1] - 52., w: 64., h: 76. });
        }
        for d in composition.decorations.iter().filter(|d| d.habitat_clearance) {
            let Some(sprite) = art.0.get(&d.asset) else { continue };
            let bounds = sprite.bounds_at(d.at, d.scale);
            h.avoid.push(Rect::bounds(bounds, 2.));
            if d.stage == 0 && (d.asset.contains("bench") || d.asset.contains("crates")) {
                // Feet sit just above the backrest/box; the tiny hop stays over the same prop.
                for x in [bounds[0] + 12., bounds[0] + 30., bounds[2] - 12.] {
                    h.spots.push(Spot::new(Pt { x, y: bounds[1] - 1. }, &["perch"]));
                }
                h.spots.push(Spot::new(Pt { x: d.at[0], y: bounds[3] + 40. }, &["bench", "warm_spot", "ground"]));
            }
        }
        h
    }
}
