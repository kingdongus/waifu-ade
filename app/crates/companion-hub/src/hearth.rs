//! The Hearth's world model. No renderer, storage or application actions live here.
//!
//! V1 deliberately measures *live activity*: one per distinct working session,
//! uncapped. It is not a completion score and never claims that busy time is work
//! accomplished. Cosmetic bands can be replaced without changing that calculation.

use crate::world::{Camera, Layout, Member, Pt, Viewport, island_depth};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::f64::consts::TAU;

pub mod art;
pub mod effects;
pub mod growth;
pub mod rootmind;
pub mod sanctuary;
pub mod skybeam;

pub const RADIUS: f64 = 430.0;
pub const CENTRE: Pt = Pt { x: 0.0, y: 0.0 };
pub const BEACON: Pt = Pt { x: 0.0, y: 30.0 };

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Target {
    Tavern,
    QuestBoard,
    Archive,
    Workshop,
    Beacon,
    /// The leaderboard's building, where finished quests' coins and skulls land.
    HallOfLegends,
    Library,
    DispatchHall,
    Journal,
    SignalBell,
    Reliquary,
    GuidePlaque,
    Waymarker,
    Rootmind,
}

impl Target {
    pub const ALL: [Self; 14] = [
        Self::Tavern,
        Self::QuestBoard,
        Self::Archive,
        Self::Workshop,
        Self::Beacon,
        Self::HallOfLegends,
        Self::Library,
        Self::DispatchHall,
        Self::Journal,
        Self::SignalBell,
        Self::Reliquary,
        Self::GuidePlaque,
        Self::Waymarker,
        Self::Rootmind,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Tavern => "tavern",
            Self::QuestBoard => "quest-board",
            Self::Archive => "archive",
            Self::Workshop => "workshop",
            Self::Beacon => "beacon",
            Self::HallOfLegends => "hall-of-legends",
            Self::Library => "library",
            Self::DispatchHall => "dispatch-hall",
            Self::Journal => "journal",
            Self::SignalBell => "signal-bell",
            Self::Reliquary => "reliquary",
            Self::GuidePlaque => "guide-plaque",
            Self::Waymarker => "waymarker",
            Self::Rootmind => "rootmind",
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Tavern => "The Tavern",
            Self::QuestBoard => "The Quest Board",
            Self::Archive => "The Archive",
            Self::Workshop => "The Workshop",
            Self::Beacon => "The Beacon",
            Self::HallOfLegends => "The Hall of Legends",
            Self::Library => "The Library",
            Self::DispatchHall => "Dispatch Hall",
            Self::Journal => "Quest journal",
            Self::SignalBell => "Signal bell",
            Self::Reliquary => "Key Items",
            Self::GuidePlaque => "Key Items",
            Self::Waymarker => "Hearth waymarker",
            Self::Rootmind => "Memories",
        }
    }
    pub fn action(self) -> &'static str {
        match self {
            Self::Tavern => "Party management",
            Self::QuestBoard => "Available quests",
            Self::Archive => "Waifu logs",
            Self::Workshop => "Settings",
            Self::Beacon => "Inspect live activity",
            Self::HallOfLegends => "Leaderboard",
            Self::Library => "Instruction manual",
            Self::DispatchHall => "Waifus who need you",
            Self::Journal => "Quest journal",
            Self::SignalBell => "Broadcast to waifus",
            Self::Reliquary => "Key Items",
            Self::GuidePlaque => "Key Items",
            Self::Waymarker => "Return to The Hearth",
            Self::Rootmind => "Personal memories",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    pub sessions: Vec<String>,
    pub projects: BTreeMap<String, usize>,
}

impl Activity {
    pub fn from_members(members: &[Member]) -> Self {
        let mut live = BTreeMap::new();
        for m in members.iter().filter(|m| m.state.as_deref() == Some("working")) {
            live.entry(m.key()).or_insert(&m.project);
        }
        let mut projects = BTreeMap::new();
        for &project in live.values() {
            *projects.entry(project.clone()).or_default() += 1;
        }
        Self { sessions: live.into_keys().collect(), projects }
    }
    pub fn count(&self) -> usize {
        self.sessions.len()
    }
    pub fn stage(&self) -> usize {
        stage(self.count())
    }
}

pub const STAGES: [&str; 5] = ["Dormant", "Stirring", "Gathering", "Resonant", "Ascendant"];
pub const BANDS: [usize; 5] = [0, 1, 3, 6, 10];
pub fn stage(count: usize) -> usize {
    BANDS.iter().rposition(|&n| count >= n).unwrap_or(0)
}

/// Keep existing project centres whenever their new footprint still fits. The
/// Hearth never changes coordinates, including with no projects or after resize.
/// The old layout still owns camp geometry; only the project centres are moved.
pub fn arrange(mut layout: Layout, previous: &mut HashMap<String, Pt>) -> Layout {
    let mut occupied = vec![(CENTRE, RADIUS + 70.0)];
    let mut pending = vec![];
    let footprint = |r: f64| r + island_depth(r) + 32.0;
    let fits =
        |at: Pt, radius: f64, occupied: &[(Pt, f64)]| occupied.iter().all(|(p, r)| (p.x - at.x).hypot(p.y - at.y) >= r + radius + 64.0);
    // Retain existing islands before placing newcomers (regardless of sort order).
    for (i, t) in layout.projects.iter_mut().enumerate() {
        let r = footprint(t.r);
        if let Some(&at) = previous.get(&t.project).filter(|&&at| fits(at, r, &occupied)) {
            (t.x, t.y) = (at.x, at.y);
            occupied.push((at, r));
        } else {
            pending.push(i);
        }
    }
    for i in pending {
        let t = &mut layout.projects[i];
        let r = footprint(t.r);
        let mut best: Option<(f64, Pt)> = None;
        // Search around every placed island, selecting the closest available spot
        // to the Hearth. No bounded-ring capacity: arbitrarily many projects fit.
        for &(p, other) in &occupied {
            for n in 0..72 {
                let a = -TAU / 4.0 + n as f64 * TAU / 72.0;
                let d = other + r + 72.0;
                let at = Pt { x: p.x + a.cos() * d, y: p.y + a.sin() * d };
                if fits(at, r, &occupied) {
                    // A slight horizontal preference makes use of desktop width.
                    let score = at.x.powi(2) + (at.y * 1.18).powi(2);
                    if best.as_ref().is_none_or(|(s, _)| score < *s) {
                        best = Some((score, at));
                    }
                }
            }
        }
        // There is always an exposed edge; this also keeps malformed, huge layouts finite.
        let at = best.map(|(_, p)| p).unwrap_or(Pt { x: occupied.iter().map(|(p, r)| p.x + r).fold(0.0, f64::max) + r + 72.0, y: 0.0 });
        (t.x, t.y) = (at.x, at.y);
        occupied.push((at, r));
    }
    *previous = layout.projects.iter().map(|t| (t.project.clone(), Pt { x: t.x, y: t.y })).collect();
    let [left, top, right, bottom] = bounds(&layout);
    layout.width = right - left;
    layout.height = bottom - top;
    layout
}

pub fn bounds(layout: &Layout) -> [f64; 4] {
    let mut b = [-RADIUS - 60.0, -RADIUS - 60.0, RADIUS + 60.0, RADIUS + 140.0];
    for t in &layout.projects {
        b[0] = b[0].min(t.x - t.r - 40.0);
        b[1] = b[1].min(t.y - t.r - 100.0);
        b[2] = b[2].max(t.x + t.r + 40.0);
        b[3] = b[3].max(t.y + t.r + island_depth(t.r) + 40.0);
    }
    b
}

pub fn fit(layout: &Layout, viewport: Viewport) -> Camera {
    let [l, t, r, b] = bounds(layout);
    let c = Camera::fit(r - l, b - t, viewport);
    Camera { x: c.x + l * c.zoom, y: c.y + t * c.zoom, ..c }
}

pub fn focus(viewport: Viewport) -> Camera {
    let zoom = ((viewport.width - 48.0) / 920.0).min((viewport.height - 64.0) / 860.0).clamp(0.18, 1.0);
    Camera { zoom, x: -viewport.width / 2.0, y: 30.0 * zoom - viewport.height / 2.0 }
}

pub fn constrain(c: Camera, layout: &Layout, v: Viewport) -> Camera {
    let [l, t, r, b] = bounds(layout);
    let local = Camera { x: c.x - l * c.zoom, y: c.y - t * c.zoom, ..c }.constrained(r - l, b - t, v);
    Camera { x: local.x + l * c.zoom, y: local.y + t * c.zoom, ..local }
}

/// Authored layout, separate from activity/navigation and the PNG art catalogue.
#[derive(Clone, Debug, Deserialize)]
pub struct Composition {
    /// Surface-clipped overlays, baked into the terrain rather than drawn each frame.
    #[serde(default)]
    pub ground_decals: Vec<GroundDecal>,
    #[serde(default)]
    pub cutouts: Vec<Vec<[f64; 2]>>,
    pub buildings: Vec<Building>,
    pub decorations: Vec<Decoration>,
    pub stages: Vec<Appearance>,
    /// Authored ground footprint and worn approaches; logical workspace bounds stay unchanged.
    pub outline: Vec<[f64; 2]>,
    pub paths: Vec<Vec<[f64; 2]>>,
    pub spare_slots: BTreeMap<String, [f64; 2]>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Building {
    pub target: Target,
    pub at: [f64; 2],
    pub sprite: String,
    pub scale: f64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct GroundDecal {
    pub asset: String,
    /// Authored ground anchor, including top-left for the earlier paving pack.
    pub at: [f64; 2],
    #[serde(default = "decal_scale")]
    pub scale: f64,
    #[serde(default = "decal_opacity")]
    pub opacity: f64,
}
fn decal_scale() -> f64 {
    sanctuary::SCALE
}
fn decal_opacity() -> f64 {
    0.74
}
#[derive(Clone, Debug, Deserialize)]
pub struct Decoration {
    pub asset: String,
    pub at: [f64; 2],
    pub scale: f64,
    #[serde(default)]
    pub stage: usize,
    /// Rear architecture sorts before the ordinary ground-anchor depth order.
    #[serde(default)]
    pub layer: i8,
    #[serde(default)]
    pub unlit: bool,
    /// Grayscale coverage for a dark portal material, not drawable white art.
    #[serde(default)]
    pub occlusion_mask: bool,
    #[serde(default = "contact_default")]
    pub contact: bool,
    #[serde(default)]
    pub mirror_x: bool,
    /// Cosmetic overlay packs must not alter existing wildlife routes either.
    #[serde(default = "contact_default")]
    pub habitat_clearance: bool,
}
fn contact_default() -> bool {
    true
}
#[derive(Clone, Debug, Deserialize)]
pub struct Appearance {
    pub light: f64,
    pub beacon: String,
}
impl Composition {
    pub fn validate_art(&self, art: &art::Catalogue) -> Result<(), String> {
        let mut paths: Vec<String> =
            self.stages.iter().map(|s| s.beacon.clone()).chain(self.decorations.iter().map(|d| d.asset.clone())).collect();
        paths.extend(self.ground_decals.iter().map(|d| d.asset.clone()));
        paths.extend(self.buildings.iter().filter(|b| b.target != Target::Beacon).map(|b| b.sprite.clone()));
        if let Some(missing) = paths.iter().find(|p| !art.0.contains_key(*p)) {
            return Err(format!("Unknown Hearth sprite {missing}"));
        }
        Ok(())
    }
}

/// Short-lived, bounded completion feedback; never changes the activity count.
#[derive(Default)]
pub struct Energy {
    flights: Vec<(Pt, u64)>,
    seen: HashSet<String>,
    receipts: VecDeque<String>,
}
impl Energy {
    pub const LIMIT: usize = 6;
    pub const FLIGHT_MS: u64 = 1250;
    pub const PULSE_MS: u64 = 500;
    pub fn send(&mut self, id: &str, from: Pt, now: u64) -> bool {
        if !self.seen.insert(id.to_owned()) {
            return false;
        }
        self.receipts.push_back(id.into());
        while self.receipts.len() > 4096 {
            if let Some(old) = self.receipts.pop_front() {
                self.seen.remove(&old);
            }
        }
        self.prune(now);
        // Aggregate a burst from the same island; excess effects are intentionally dropped.
        if self.flights.len() < Self::LIMIT
            && !self.flights.iter().any(|(p, at)| now.saturating_sub(*at) < 180 && (p.x - from.x).hypot(p.y - from.y) < 100.0)
        {
            self.flights.push((from, now));
            return true;
        }
        false
    }
    pub fn reset_visuals(&mut self) {
        self.flights.clear();
    }
    pub fn wisps(&self, shaft: effects::Shaft, now: u64, camera: Camera, view: Viewport, reduced: bool) -> effects::Wisps {
        effects::completions(&self.flights, shaft, now, camera, view, reduced)
    }
    pub fn lights(&self, shaft: effects::Shaft, now: u64) -> Vec<(u64, Pt, f32)> {
        effects::completion_lights(&self.flights, shaft, now)
    }
    pub fn prune(&mut self, now: u64) {
        self.flights.retain(|(_, at)| now.saturating_sub(*at) < Self::FLIGHT_MS + Self::PULSE_MS);
    }
    pub fn live(&self, now: u64) -> bool {
        self.flights.iter().any(|(_, at)| now.saturating_sub(*at) < Self::FLIGHT_MS + Self::PULSE_MS)
    }
    pub fn frame(&self, now: u64, reduced: bool) -> (Vec<Pt>, f64) {
        if reduced {
            return (vec![], 0.0);
        }
        let mut dots = vec![];
        let mut pulse: f64 = 0.0;
        for (from, at) in &self.flights {
            let elapsed = now.saturating_sub(*at);
            if elapsed < Self::FLIGHT_MS {
                let t = elapsed as f64 / Self::FLIGHT_MS as f64;
                let ease = t * t * (3.0 - 2.0 * t);
                dots.push(Pt {
                    x: from.x + (BEACON.x - from.x) * ease,
                    y: from.y + (BEACON.y - 90.0 - from.y) * ease - (t * std::f64::consts::PI).sin() * 90.0,
                });
            } else {
                pulse = pulse.max(1.0 - ((elapsed - Self::FLIGHT_MS) as f64 / Self::PULSE_MS as f64).min(1.0));
            }
        }
        (dots, pulse)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::{group, layout};
    fn member(i: usize, state: &str) -> Member {
        Member {
            terminal: format!("t{i}"),
            spawn: "s".into(),
            character: "mina".into(),
            state: Some(state.into()),
            news: false,
            project: format!("/p{i}"),
            worktree: format!("/p{i}"),
            name: String::new(),
            parent: String::new(),
            agent: "codex".into(),
        }
    }
    #[test]
    fn activity_is_live_uncapped_and_deduplicated() {
        let mut m: Vec<_> = (0..1000).map(|i| member(i, "working")).collect();
        m.push(m[0].clone());
        m.push(member(1001, "blocked"));
        m.push(member(1002, "done"));
        assert_eq!(Activity::from_members(&m).count(), 1000);
        assert_eq!(stage(1000), 4);
        assert_eq!(stage(0), 0);
        for m in &mut m {
            m.state = Some("idle".into());
        }
        assert_eq!(Activity::from_members(&m).count(), 0);
    }
    #[test]
    fn only_working_projects_emit_and_sessions_are_counted_once() {
        let mut second = member(1, "working");
        second.project = "/p0".into();
        let mut members = vec![member(0, "working"), second, member(2, "idle")];
        members.push(members[0].clone());
        let world = arrange(layout(&group(&members), 1000.0, 700.0), &mut HashMap::new());
        let active = Activity::from_members(&members);
        assert_eq!(active.projects.get("/p0"), Some(&2));
        assert_eq!(effects::sources(&active, &world).len(), 1);
        for member in &mut members {
            member.state = Some("blocked".into());
        }
        assert!(effects::sources(&Activity::from_members(&members), &world).is_empty());
    }
    #[test]
    fn stable_central_island_and_nonoverlapping_satellites() {
        let mut anchors = HashMap::new();
        let ms: Vec<_> = (0..18).map(|i| member(i, "idle")).collect();
        let first = arrange(layout(&group(&ms[..3]), 1000.0, 700.0), &mut anchors);
        let saved = anchors.clone();
        let all = arrange(layout(&group(&ms), 500.0, 900.0), &mut anchors);
        for (key, at) in saved {
            assert_eq!(anchors[&key], at);
        }
        for (i, t) in all.projects.iter().enumerate() {
            assert!(t.x.hypot(t.y) > RADIUS + t.r + island_depth(t.r));
            for other in &all.projects[i + 1..] {
                assert!((t.x - other.x).hypot(t.y - other.y) > t.r + other.r + island_depth(t.r) + island_depth(other.r));
            }
        }
        let empty = arrange(layout(&[], 500.0, 900.0), &mut anchors);
        assert!(empty.width > RADIUS * 2.0);
        let cam = fit(&first, Viewport { width: 1000.0, height: 700.0 });
        let [l, t, r, b] = bounds(&first);
        assert!(cam.world_point(Pt { x: l, y: t }).x >= 0.0);
        assert!(cam.world_point(Pt { x: r, y: b }).y <= 700.0);
    }
    #[test]
    fn energy_is_bounded_and_motion_optional() {
        let mut e = Energy::default();
        for i in 0..1000 {
            e.send(&format!("quest-{i}"), Pt { x: i as f64 * 150.0, y: 0.0 }, 100);
        }
        assert_eq!(e.frame(200, false).0.len(), Energy::LIMIT);
        assert!(e.frame(100 + Energy::FLIGHT_MS, false).1 > 0.0);
        assert_eq!(e.frame(200, true), (vec![], 0.0));
        e.prune(3000);
        assert!(!e.live(3000));
        assert!(!e.send("quest-0", CENTRE, 4000), "rereading the same completion must not replay it");
        assert!(!e.live(4000));
    }
}
