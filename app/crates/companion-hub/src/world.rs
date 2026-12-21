//! Companions → projects and worktrees → a packed world of islands and camps.
//! Also the labels of worktrees and states, keeping a floating window in view, and the camera.

use crate::js::{cos, hypot, max_of, min_of, sin};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::sync::LazyLock;

/// A companion on the field.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub terminal: String,
    #[serde(default)]
    pub spawn: String,
    pub character: String,
    #[serde(default)]
    pub state: Option<String>,
    #[serde(default)]
    pub news: bool,
    pub project: String,
    pub worktree: String,
    /// The worktree's display name ("" = derived from the folder).
    #[serde(default)]
    pub name: String,
    /// `<terminal>:<spawn>` of the companion that spawned this one.
    #[serde(default)]
    pub parent: String,
    /// claude, codex, … (the `companion.agent` label); "" when unknown.
    #[serde(default)]
    pub agent: String,
}

impl Member {
    /// The session's key: its terminal and spawn.
    pub fn key(&self) -> String {
        format!("{}:{}", self.terminal, self.spawn)
    }

    /// A local companion on a supported harness can launch another here.
    pub fn can_launch(&self) -> bool {
        !self.terminal.contains('/') && matches!(self.agent.as_str(), "claude" | "codex" | "opencode" | "antigravity")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct CampGroup {
    pub path: String,
    pub name: String,
    pub members: Vec<Member>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub project: String,
    pub camps: Vec<CampGroup>,
}

pub fn basename(path: &str) -> &str {
    path.split('/').rfind(|s| !s.is_empty()).unwrap_or(path)
}

static QUEST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^quest-(.+?)(?:-[0-9a-f]{8})?$").unwrap());

/// A worktree's display name: a quest's folder `quest-<words>-<hash>` reads as its words.
pub fn worktree_label(name: &str) -> String {
    match QUEST.captures(name) {
        Some(c) => c[1].replace('-', " "),
        None => name.to_string(),
    }
}

/// An approximation of `String.prototype.localeCompare` (ICU root) for paths:
/// punctuation before digits before letters, letters case-insensitively, then
/// lowercase before uppercase.
pub fn locale_compare(a: &str, b: &str) -> Ordering {
    fn primary(c: char) -> (u8, u32) {
        if c.is_ascii_alphabetic() {
            (2, c.to_ascii_lowercase() as u32)
        } else if c.is_ascii_digit() {
            (1, c as u32)
        } else if c.is_ascii() {
            (0, c as u32)
        } else {
            (3, c.to_lowercase().next().unwrap_or(c) as u32)
        }
    }
    let p = a.chars().map(primary).cmp(b.chars().map(primary));
    p.then_with(|| {
        // Tertiary: lowercase first at the first case difference.
        for (x, y) in a.chars().zip(b.chars()) {
            if x != y {
                // false < true: the lowercase letter sorts first.
                return x.is_uppercase().cmp(&y.is_uppercase());
            }
        }
        a.len().cmp(&b.len())
    })
}

/// Members → projects → camps (worktrees), each sorted by path.
pub fn group(members: &[Member]) -> Vec<Group> {
    let mut sorted = members.to_vec();
    sorted.sort_by(|a, b| {
        locale_compare(&a.project, &b.project)
            .then_with(|| locale_compare(&a.worktree, &b.worktree))
            .then_with(|| locale_compare(&a.terminal, &b.terminal))
    });
    let mut groups: Vec<Group> = vec![];
    for m in sorted {
        let g = match groups.iter_mut().position(|g| g.project == m.project) {
            Some(i) => &mut groups[i],
            None => {
                groups.push(Group { project: m.project.clone(), camps: vec![] });
                groups.last_mut().unwrap()
            }
        };
        match g.camps.iter_mut().find(|c| c.path == m.worktree) {
            Some(c) => c.members.push(m),
            None => g.camps.push(CampGroup { path: m.worktree.clone(), name: String::new(), members: vec![m] }),
        }
    }
    for g in &mut groups {
        for c in &mut g.camps {
            c.name = if c.members[0].name.is_empty() { worktree_label(basename(&c.path)) } else { c.members[0].name.clone() };
        }
    }
    groups
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Circle {
    x: f64,
    y: f64,
    r: f64,
}

/// Deterministic circle packing: status updates and walking never move terrain.
/// A clearing's own size, gap to its neighbours and packing angle, from its path, so
/// the field looks grown rather than gridded and a worktree keeps its shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CampShape {
    pub r: f64,
    pub gap: f64,
    pub phase: f64,
    /// Seeds each spot's share of the packing score, up to `jitter`.
    pub seed: u32,
    pub jitter: f64,
}

/// A spot's seeded share of the packing score, 0–`jitter` px.
fn spot_noise(seed: u32, k: usize, jitter: f64) -> f64 {
    jitter * ((seed ^ k as u32).wrapping_mul(2654435761)) as f64 / 4294967296.0
}

pub fn camp_shape(path: &str, members: usize) -> CampShape {
    let seed = crate::js::hash_seed(path);
    let f = |k: u32| ((seed >> (k * 8)) & 255) as f64 / 255.0;
    CampShape {
        r: 0.85 * (90.0 * 90.0 + members as f64 * 70.0 * 70.0).sqrt() * (0.88 + 0.24 * f(0)),
        gap: 24.0 + 40.0 * f(1),
        phase: f(2) * std::f64::consts::PI * 2.0,
        seed,
        jitter: 80.0,
    }
}

/// An island's place in the archipelago, like a clearing's in its island:
/// its own gap (64–128), a turn of the directions tried, and a seeded bonus per spot of up to a third of
/// its footprint.
pub fn island_shape(project: &str, footprint: f64) -> CampShape {
    let seed = crate::js::hash_seed(&format!("island:{project}"));
    let f = |k: u32| ((seed >> (k * 8)) & 255) as f64 / 255.0;
    CampShape { r: footprint, gap: 64.0 + 64.0 * f(1), phase: f(2) * std::f64::consts::PI * 2.0, seed, jitter: footprint / 3.0 }
}

/// Islands grown as an archipelago, not packed in rows. Each takes the
/// free spot (touching one already placed, at its gap) nearest the middle of those placed, distances
/// across counting `1 / aspect` of distances down, so the cluster takes the view's proportions; plus its
/// seeded bonus. Centres are relative to the first island.
fn scatter_islands(shapes: &[CampShape], aspect: f64) -> Vec<Circle> {
    let mut placed: Vec<Circle> = vec![];
    for s in shapes {
        let r = s.r;
        if placed.is_empty() {
            placed.push(Circle { x: 0.0, y: 0.0, r });
            continue;
        }
        let mx = (min_of(placed.iter().map(|p| p.x - p.r)) + max_of(placed.iter().map(|p| p.x + p.r))) / 2.0;
        let my = (min_of(placed.iter().map(|p| p.y - p.r)) + max_of(placed.iter().map(|p| p.y + p.r))) / 2.0;
        let (mut best, mut score) = ((f64::NAN, f64::NAN), f64::INFINITY);
        let candidates = placed.iter().flat_map(|p| {
            (0..72).map(move |i| {
                let a = i as f64 * std::f64::consts::PI / 36.0 + s.phase;
                let d = p.r + r + s.gap;
                (p.x + cos(a) * d, p.y + sin(a) * d)
            })
        });
        for (k, (cx, cy)) in candidates.enumerate() {
            if placed.iter().any(|p| hypot(cx - p.x, cy - p.y) < r + p.r + s.gap - 0.01) {
                continue;
            }
            let value = hypot((cx - mx) / aspect, cy - my) + spot_noise(s.seed, k, s.jitter);
            if value < score {
                best = (cx, cy);
                score = value;
            }
        }
        placed.push(Circle { x: best.0, y: best.1, r });
    }
    placed
}

/// `shapes` (optional, per circle): its own gap to the others and a turn of the directions tried.
fn pack_circles(radii: &[f64], width: f64, gap: f64, shapes: Option<&[CampShape]>) -> Vec<Circle> {
    let mut placed: Vec<Circle> = vec![];
    for (n, &r) in radii.iter().enumerate() {
        let mut best: Option<(f64, f64)> = None;
        let mut score = f64::INFINITY;
        let shape = shapes.and_then(|s| s.get(n));
        let (g, phase) = shape.map_or((gap, 0.0), |s| (s.gap, s.phase));
        let mut candidates: Vec<(f64, f64)> = if placed.is_empty() {
            vec![(r, r)]
        } else {
            placed
                .iter()
                .flat_map(|p| {
                    (0..72).map(move |i| {
                        let a = i as f64 * std::f64::consts::PI / 36.0 + phase;
                        let d = p.r + r + g;
                        (p.x + cos(a) * d, p.y + sin(a) * d)
                    })
                })
                .collect()
        };
        candidates.push((r, f64::max(0.0, max_of(placed.iter().map(|p| p.y + p.r))) + g + r));
        for (k, (cx, cy)) in candidates.into_iter().enumerate() {
            if cx < r - 0.01
                || cy < r - 0.01
                || cx + r > width + 0.01
                || placed.iter().any(|p| hypot(cx - p.x, cy - p.y) < r + p.r + g - 0.01)
            {
                continue;
            }
            let value = if width.is_finite() {
                f64::max(cy + r, max_of(placed.iter().map(|p| p.y + p.r))) + 0.18 * (cx + r)
            } else {
                hypot(cx, cy) + r
            } + shape.map_or(0.0, |s| spot_noise(s.seed, k, s.jitter));
            if value < score {
                best = Some((cx, cy));
                score = value;
            }
        }
        let (x, y) = best.unwrap_or((f64::NAN, f64::NAN));
        placed.push(Circle { x, y, r });
    }
    placed
}

/// A camp (worktree clearing) placed on its island, in island coordinates.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Camp {
    pub path: String,
    #[serde(skip)]
    pub name: String,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    #[serde(skip)]
    pub members: Vec<Member>,
}

/// One project's island: its centre in the world, its radius, its camps.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Terrain {
    pub project: String,
    pub x: f64,
    pub y: f64,
    pub r: f64,
    pub camps: Vec<Camp>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Layout {
    pub width: f64,
    pub height: f64,
    pub projects: Vec<Terrain>,
}

/// How deep an island's rock reaches below its rim, by its radius.
pub fn island_depth(radius: f64) -> f64 {
    f64::min(115.0, 48.0 + radius * 0.15)
}

/// The whole world laid out: each project an island sized for its camps, the islands scattered as an archipelago.
pub fn layout(groups: &[Group], viewport_width: f64, viewport_height: f64) -> Layout {
    let projects: Vec<Terrain> = groups
        .iter()
        .map(|g| {
            let shapes: Vec<CampShape> = g.camps.iter().map(|c| camp_shape(&c.path, c.members.len())).collect();
            let radii: Vec<f64> = shapes.iter().map(|s| s.r).collect();
            let packed = pack_circles(&radii, f64::INFINITY, 24.0, Some(&shapes));
            let left = min_of(packed.iter().map(|c| c.x - c.r));
            let right = max_of(packed.iter().map(|c| c.x + c.r));
            let top = min_of(packed.iter().map(|c| c.y - c.r));
            let bottom = max_of(packed.iter().map(|c| c.y + c.r));
            let (cx, cy) = ((left + right) / 2.0, (top + bottom) / 2.0);
            let radius = max_of(packed.iter().map(|c| hypot(c.x - cx, c.y - cy) + c.r)) + 128.0;
            Terrain {
                project: g.project.clone(),
                x: 0.0,
                y: 0.0,
                r: radius,
                camps: g
                    .camps
                    .iter()
                    .zip(&packed)
                    .map(|(c, p)| Camp {
                        path: c.path.clone(),
                        name: c.name.clone(),
                        x: p.x - cx + radius,
                        y: p.y - cy + radius,
                        r: p.r,
                        members: c.members.clone(),
                    })
                    .collect(),
            }
        })
        .collect();
    let footprints: Vec<f64> = projects.iter().map(|p| p.r + island_depth(p.r) / 2.0 + 20.0).collect();
    let shapes: Vec<CampShape> = projects.iter().zip(&footprints).map(|(p, &r)| island_shape(&p.project, r)).collect();
    let aspect = f64::min(3.0, f64::max(0.5, viewport_width / f64::max(1.0, viewport_height)));
    let placed = scatter_islands(&shapes, aspect);
    let (left, top) = (min_of(placed.iter().map(|p| p.x - p.r)), min_of(placed.iter().map(|p| p.y - p.r)));
    let (right, bottom) = (max_of(placed.iter().map(|p| p.x + p.r)), max_of(placed.iter().map(|p| p.y + p.r)));
    let width = f64::max(320.0, right - left);
    let height = f64::max(240.0, bottom - top) + 24.0;
    let offset = (width - (right - left)) / 2.0 - left;
    let projects = projects
        .into_iter()
        .zip(&placed)
        .map(|(mut t, p)| {
            t.x = p.x + offset;
            t.y = p.y - top - island_depth(t.r) / 2.0;
            t
        })
        .collect();
    Layout { width, height, projects }
}

/// Rust satellite clearings surround a fixed logical origin. The central circle
/// only guides composition; it is not a walk/click collider. Do not recenter by
/// the new bounding box when worktrees grow: terrain grows around the origin.
/// A solo clearing starts at 128px across, and each extra companion earns more
/// floor area. Together with a compact rim, a solo island is about half as wide
/// as the Hearth. `layout` above keeps its own sizing.
pub fn reserve_origins(layout: Layout, sanctuary: f64) -> Layout {
    reserve_origins_with_bounds(layout, sanctuary, &crate::scene::WalkBounds::new())
}

/// Large creatures need floor space as well as a larger drawing canvas. Use
/// their largest pose, so walking and turning never resize a clearing.
pub fn reserve_origins_with_bounds(layout: Layout, sanctuary: f64, bounds: &crate::scene::WalkBounds) -> Layout {
    reserve_origins_with_growth(layout, sanctuary, bounds, 100)
}

pub fn reserve_origins_with_growth(mut layout: Layout, sanctuary: f64, bounds: &crate::scene::WalkBounds, percent: u32) -> Layout {
    let growth = f64::from(percent.clamp(50, 300)) / 100.;
    for t in &mut layout.projects {
        let mut shapes = vec![CampShape { r: sanctuary, gap: 24., phase: 0., seed: 0, jitter: 0. }];
        shapes.extend(t.camps.iter().map(|c| {
            let mut shape = camp_shape(&c.path, c.members.len());
            let variation = (shape.seed & 255) as f64 / 255.;
            let extra = c.members.len().saturating_sub(1) as f64;
            let large_area: f64 = c
                .members
                .iter()
                .map(|m| {
                    let radius = crate::scene::standing_radius(&m.character, bounds);
                    // Leave 24px for wandering around the largest pose. Ordinary
                    // 16/32/64px sprites still use the existing compact layout.
                    ((radius + 24.).powi(2) - 64. * 64.).max(0.)
                })
                .sum();
            shape.r = (((64. * 64. + extra * 55. * 55.) * growth).max(64. * 64.) + large_area).sqrt() * (0.98 + 0.04 * variation);
            shape.gap = 22. + 4. * ((shape.seed >> 8) & 255) as f64 / 255.;
            shape.jitter = 40.;
            shape
        }));
        let placed = scatter_islands(&shapes, 1.0);
        let extent = placed.iter().skip(1).map(|p| p.x.hypot(p.y) + p.r).fold(sanctuary, f64::max);
        // Keep the clearings within the irregular terrain edge as large parties
        // grow, without imposing the old 128px rim on an almost-empty island.
        t.r = extent + (extent * 0.09).max(24.);
        for (camp, p) in t.camps.iter_mut().zip(placed.iter().skip(1)) {
            camp.x = t.r + p.x;
            camp.y = t.r + p.y;
            camp.r = p.r;
        }
    }
    layout
}

/// The red of an error, for a status and for anything else that failed.
pub const ERROR_COLOR: u32 = 0xff8b83;

/// What a waifu is doing, in the one set of words, signs and colours every view uses for it: the
/// Hub's pills, the party cards, the chat's header and the counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// She waits for the user: a permission, an answer.
    NeedsYou,
    /// She said something that has not been read.
    NewReply,
    Working,
    /// She waits for something that is not the user (a tool, another session).
    Waiting,
    Finished,
    Resting,
    Error,
    Unknown,
}

impl Status {
    /// From a session's reported state (`working`, `blocked`, `done`, `idle`, `error`) and whether it
    /// has an unread reply. Waiting for the user comes before everything, an unread reply next.
    pub fn of(state: Option<&str>, news: bool) -> Self {
        match state {
            Some("blocked") => Self::NeedsYou,
            _ if news => Self::NewReply,
            // A session that is starting up is at work on that.
            Some("working" | "starting") => Self::Working,
            Some("done") => Self::Finished,
            Some("idle") => Self::Resting,
            Some("error") => Self::Error,
            _ => Self::Unknown,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "Needs you",
            Self::NewReply => "New reply",
            Self::Working => "Working",
            Self::Waiting => "Waiting",
            Self::Finished => "Finished",
            Self::Resting => "Resting",
            Self::Error => "Error",
            Self::Unknown => "Unknown",
        }
    }

    /// The one-character sign that stands for the state where there is no room for the word.
    pub fn glyph(self) -> &'static str {
        match self {
            Self::NeedsYou => "!",
            Self::NewReply => "✦",
            Self::Working => "⚒",
            Self::Waiting => "◷",
            Self::Finished => "✓",
            Self::Resting => "☾",
            Self::Error => "×",
            Self::Unknown => "?",
        }
    }

    pub fn color(self) -> u32 {
        match self {
            Self::NeedsYou => 0xd9bd7a,
            Self::NewReply => 0x8fe3b8,
            Self::Working => 0xeee5d3,
            Self::Error => ERROR_COLOR,
            Self::Waiting | Self::Finished | Self::Resting | Self::Unknown => 0xaaa999,
        }
    }

    /// How many of something are in this state, as a count reads: "3 working", "1 needs you".
    pub fn count(self, n: usize) -> String {
        match self {
            Self::NeedsYou => format!("{n} {}", if n == 1 { "needs you" } else { "need you" }),
            other => format!("{n} {}", other.label().to_lowercase()),
        }
    }

    /// The state as a pill says it: the sign before the word for the two states that call for the user.
    pub fn pill(self) -> String {
        match self {
            Self::NeedsYou | Self::NewReply => format!("{} {}", self.glyph(), self.label()),
            other => other.label().to_string(),
        }
    }
}

/// A floating window kept on screen (`clampWindow`); `shown_h`: its folded height.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowBox {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

pub fn clamp_window(w: WindowBox, width: f64, height: f64, shown_h: Option<f64>) -> WindowBox {
    let (max_w, max_h) = (f64::max(240.0, width - 12.0), f64::max(240.0, height - 68.0));
    let (sw, sh) = (f64::min(max_w, f64::max(360.0, w.w)), f64::min(max_h, f64::max(300.0, w.h)));
    WindowBox {
        w: sw,
        h: sh,
        x: f64::max(0.0, f64::min(w.x, width - sw)),
        y: f64::max(0.0, f64::min(w.y, height - 60.0 - shown_h.unwrap_or(sh))),
    }
}

// ---- camera: screen = world·zoom − offset ----

pub const MIN_ZOOM: f64 = 0.18;
pub const MAX_ZOOM: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub x: f64,
    pub y: f64,
    pub zoom: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

impl Camera {
    pub fn world_point(&self, p: Pt) -> Pt {
        Pt { x: p.x * self.zoom - self.x, y: p.y * self.zoom - self.y }
    }
    pub fn screen_point(&self, p: Pt) -> Pt {
        Pt { x: (p.x + self.x) / self.zoom, y: (p.y + self.y) / self.zoom }
    }
    pub fn zoomed(&self, zoom: f64, anchor: Pt) -> Camera {
        let next = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let world = self.screen_point(anchor);
        Camera { x: world.x * next - anchor.x, y: world.y * next - anchor.y, zoom: next }
    }
    pub fn fit(width: f64, height: f64, v: Viewport) -> Camera {
        let zoom = f64::max(MIN_ZOOM, min_of([1.0, (v.width - 72.0) / f64::max(1.0, width), (v.height - 72.0) / f64::max(1.0, height)]));
        Camera { zoom, x: (width * zoom - v.width) / 2.0, y: (height * zoom - v.height) / 2.0 }
    }
    pub fn constrained(&self, width: f64, height: f64, v: Viewport) -> Camera {
        let margin = f64::max(240.0, f64::min(v.width, v.height) * 0.65);
        let z = self.zoom;
        Camera {
            x: f64::max(-v.width - margin, f64::min(width * z + margin, self.x)),
            y: f64::max(-v.height - margin, f64::min(height * z + margin, self.y)),
            zoom: z,
        }
    }
    /// A parallax layer at `factor` of the camera's motion.
    pub fn depth(&self, factor: f64, reduced: bool) -> (f64, f64, f64) {
        let d = if reduced { 0.0 } else { factor };
        (if d != 0.0 { -self.x * d } else { 0.0 }, if d != 0.0 { -self.y * d } else { 0.0 }, 1.0 + (self.zoom - 1.0) * d)
    }
    pub fn island_visible(&self, t: &Terrain, v: Viewport) -> bool {
        let p = self.world_point(Pt { x: t.x, y: t.y });
        let r = (t.r + 140.0) * self.zoom;
        // A chain or waterfall can still be on screen after the ground has
        // scrolled off the top. Only extend the lower edge of the culling box.
        let below = (t.r + 320.) * self.zoom;
        p.x + r > 0.0 && p.y + below > 0.0 && p.x - r < v.width && p.y - r < v.height
    }
}

#[cfg(test)]
mod status_tests {
    use super::Status;

    #[test]
    fn one_state_reads_the_same_everywhere() {
        assert_eq!(Status::of(Some("blocked"), true), Status::NeedsYou, "waiting for the user comes first");
        assert_eq!(Status::of(Some("working"), true), Status::NewReply);
        assert_eq!(Status::of(Some("working"), false).label(), "Working");
        assert_eq!(Status::of(Some("done"), false).label(), "Finished");
        assert_eq!(Status::of(Some("idle"), false).label(), "Resting");
        assert_eq!(Status::of(None, false).label(), "Unknown");
        assert_eq!(Status::of(Some("starting"), false), Status::Working);
        assert_eq!(Status::NeedsYou.pill(), "! Needs you");
        assert_eq!(Status::Resting.pill(), "Resting");
        assert_eq!(Status::Working.count(3), "3 working");
        assert_eq!(Status::Finished.count(0), "0 finished");
        assert_eq!(Status::NeedsYou.count(1), "1 needs you");
        assert_eq!(Status::NeedsYou.count(2), "2 need you");
        let all = [
            Status::NeedsYou,
            Status::NewReply,
            Status::Working,
            Status::Waiting,
            Status::Finished,
            Status::Resting,
            Status::Error,
            Status::Unknown,
        ];
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert_ne!(a.label(), b.label());
                assert_ne!(a.glyph(), b.glyph());
            }
        }
    }
}
