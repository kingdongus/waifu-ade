//! The backdrop, walking (staying inside a clearing, fitting a walker to it, one step of a
//! walk) and lineage links.

use crate::js::{Rng, TAU, cos, hypot, round, sin};
use crate::world::{Camera, Pt, Terrain, Viewport};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

// ---- the Interstice ----

#[derive(Debug, Clone, Copy)]
pub struct Depth {
    pub id: &'static str,
    pub factor: f64,
    pub cell: f64,
}

pub const DEPTHS: [Depth; 2] = [Depth { id: "far", factor: 0.08, cell: 1800.0 }, Depth { id: "middle", factor: 0.20, cell: 820.0 }];

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Feature {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub kind: String,
    pub color: String,
    pub drift: bool,
    pub phase: f64,
}

pub fn interstice_cell(layer: &Depth, col: i64, row: i64) -> Vec<Feature> {
    let mut rng = Rng::from_text(&format!("interstice-v2:{}:{col}:{row}", layer.id));
    let mut out = vec![];
    let (ox, oy) = (col as f64 * layer.cell, row as f64 * layer.cell);
    let home = col == 0 && row == 0;
    if layer.id == "far" {
        if home || rng.next() < 0.46 {
            let x = ox + if home { 420.0 } else { rng.next() * 700.0 };
            let y = oy + if home { -100.0 } else { rng.next() * 650.0 };
            let w = if home { 1060.0 } else { 800.0 + rng.next() * 500.0 };
            let h = if home { 780.0 } else { 650.0 + rng.next() * 450.0 };
            let kind = if home || rng.next() < 0.65 { "arch" } else { "monument" };
            out.push(Feature {
                id: format!("far:{col}:{row}"),
                x,
                y,
                w,
                h,
                kind: kind.into(),
                color: "#182131".into(),
                drift: false,
                phase: 0.0,
            });
        }
    } else {
        if rng.next() < 0.72 {
            let w = 90.0 + rng.next() * 150.0;
            let x = ox + 80.0 + rng.next() * 440.0;
            let y = oy + 80.0 + rng.next() * 450.0;
            let kind = if rng.next() < 0.35 { "ruin" } else { "island" };
            let drift = rng.next() < 0.22;
            let phase = rng.next() * TAU;
            out.push(Feature {
                id: format!("middle:{col}:{row}"),
                x,
                y,
                w,
                h: w * 0.48,
                kind: kind.into(),
                color: "#213044".into(),
                drift,
                phase,
            });
        }
        if rng.next() < 0.3 || home {
            let x = ox + 120.0 + rng.next() * 580.0;
            let y = oy + 120.0 + rng.next() * 580.0;
            let phase = rng.next() * TAU;
            out.push(Feature {
                id: format!("dust:{col}:{row}"),
                x,
                y,
                w: 2.0,
                h: 2.0,
                kind: "dust".into(),
                color: "#70829a".into(),
                drift: true,
                phase,
            });
        }
    }
    out
}

pub fn ambient_offset(f: &Feature, seconds: f64, reduced: bool) -> (f64, f64) {
    if !f.drift || reduced {
        return (0.0, 0.0);
    }
    (round(sin(seconds / 43.0 + f.phase) * 9.0), round(cos(seconds / 57.0 + f.phase) * 5.0))
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FrameLayer {
    pub id: String,
    pub factor: f64,
    pub cell: f64,
    pub features: Vec<Feature>,
}

/// The visible silhouettes, in screen coordinates (`intersticeFrame`).
pub fn interstice_frame(camera: &Camera, v: Viewport, seconds: f64, reduced: bool) -> Vec<FrameLayer> {
    drifting_frame(camera, v, seconds, reduced, 0.0)
}

/// How fast each layer's silhouettes travel left to right, in its own units per second (the far one
/// slower, as distance would have it).
pub const DRIFT: [f64; 2] = [1.5, 4.0];

/// `interstice_frame`, the layers carried right by `travel` seconds of `DRIFT` (none while motion is
/// reduced). The cells are infinite and seeded, so what leaves on the right is replaced by new ones
/// coming in on the left.
pub fn drifting_frame(camera: &Camera, v: Viewport, seconds: f64, reduced: bool, travel: f64) -> Vec<FrameLayer> {
    DEPTHS
        .iter()
        .zip(DRIFT)
        .map(|(layer, speed)| {
            let (tx, ty, scale) = camera.depth(layer.factor, reduced);
            let tx = if reduced { tx } else { tx + travel * speed * scale };
            let left = (-tx / scale / layer.cell).floor() as i64 - 1;
            let right = ((v.width - tx) / scale / layer.cell).floor() as i64;
            let top = (-ty / scale / layer.cell).floor() as i64 - 1;
            let bottom = ((v.height - ty) / scale / layer.cell).floor() as i64 + 1;
            let mut features = vec![];
            for row in top..=bottom {
                for col in left..=right {
                    for f in interstice_cell(layer, col, row) {
                        let (dx, dy) = ambient_offset(&f, seconds, reduced);
                        let p = Feature { x: (f.x + dx) * scale + tx, y: (f.y + dy) * scale + ty, w: f.w * scale, h: f.h * scale, ..f };
                        if p.x + p.w >= 0.0 && p.y + p.h >= 0.0 && p.x <= v.width && p.y <= v.height {
                            features.push(p);
                        }
                    }
                }
            }
            FrameLayer { id: layer.id.into(), factor: layer.factor, cell: layer.cell, features }
        })
        .collect()
}

/// Silhouettes fade where an island sits in front of them (`quietOpacity`).
pub fn quiet_opacity(f: &Feature, projects: &[Terrain], camera: &Camera) -> f64 {
    let mut quiet: f64 = 1.0;
    for t in projects {
        let p = camera.world_point(Pt { x: t.x, y: t.y });
        let r = t.r * camera.zoom;
        let dx = p.x - f64::max(f.x, f64::min(p.x, f.x + f.w));
        let dy = p.y - f64::max(f.y, f64::min(p.y, f.y + f.h));
        quiet = quiet.min(0.35 + 0.65 * ((hypot(dx, dy) - r) / 100.0).clamp(0.0, 1.0));
    }
    quiet
}

/// Silhouette polygons in percent of the feature's box (`shapes`).
pub fn shapes(kind: &str) -> Vec<Vec<[f64; 2]>> {
    let rect = |x: f64, y: f64, w: f64, h: f64| vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
    match kind {
        "dust" => vec![rect(0.0, 0.0, 100.0, 100.0)],
        "arch" => vec![
            vec![[4., 100.], [6., 51.], [15., 27.], [32., 9.], [48., 2.], [51., 12.], [33., 20.], [23., 36.], [18., 58.], [18., 100.]],
            vec![[57., 3.], [73., 13.], [89., 32.], [96., 55.], [97., 100.], [84., 100.], [84., 60.], [76., 39.], [63., 23.], [58., 22.]],
            vec![[51., 5.], [56., 6.], [55., 14.], [52., 18.]],
            rect(1.0, 92.0, 21.0, 8.0),
            rect(81.0, 92.0, 19.0, 8.0),
        ],
        "monument" => vec![
            vec![[28., 100.], [31., 22.], [42., 7.], [45., 34.], [44., 100.]],
            vec![[50., 100.], [51., 0.], [62., 9.], [69., 100.]],
            vec![[12., 100.], [19., 66.], [77., 65.], [91., 100.]],
            vec![[30., 26.], [32., 16.], [65., 15.], [66., 25.]],
        ],
        _ => {
            let island = vec![
                [0., 24.],
                [10., 18.],
                [25., 20.],
                [41., 13.],
                [56., 18.],
                [72., 15.],
                [91., 21.],
                [100., 29.],
                [85., 52.],
                [69., 58.],
                [56., 93.],
                [42., 70.],
                [20., 57.],
            ];
            if kind == "ruin" {
                vec![island, rect(25.0, 0.0, 6.0, 22.0), rect(48.0, 3.0, 5.0, 17.0), rect(22.0, 0.0, 33.0, 4.0), rect(72.0, 7.0, 7.0, 14.0)]
            } else {
                vec![island]
            }
        }
    }
}

/// The fixed stars of the abyss: (x, y, w, colour, opacity) for a viewport (`abyss`).
pub fn abyss_stars(width: f64, height: f64) -> Vec<(f64, f64, f64, &'static str, f64)> {
    let mut rng = Rng::from_text("interstice-fixed-stars");
    (0..32)
        .map(|i| {
            let x = round(rng.next() * width);
            let y = round(rng.next() * height);
            let opacity = 0.12 + rng.next() * 0.2;
            (x, y, if i % 13 == 0 { 2.0 } else { 1.0 }, if i % 13 == 0 { "#9c8b73" } else { "#73829c" }, opacity)
        })
        .collect()
}

// ---- walking ----

/// Opaque sprite bounds per character and frame (`WALK_BOUNDS`): `[x, y, w, h]`.
pub type WalkBounds = BTreeMap<String, BTreeMap<String, [f64; 4]>>;

static PACK_BOUNDS: std::sync::OnceLock<WalkBounds> = std::sync::OnceLock::new();

/// The walking bounds of the waifus from the user's packs, set once at startup before anything walks.
pub fn register_pack_bounds(bounds: WalkBounds) {
    let _ = PACK_BOUNDS.set(bounds);
}

/// `base` (the shipped cast's bounds) with the packs' waifus added; a base waifu keeps her own.
pub fn with_pack_bounds(mut base: WalkBounds) -> WalkBounds {
    for (id, frames) in PACK_BOUNDS.get().into_iter().flatten() {
        base.entry(id.clone()).or_insert_with(|| frames.clone());
    }
    base
}

/// Circle radius needed by the largest pose. Oversized actors must also be
/// able to stand with their feet at the clearing's reserved dry centre, rather
/// than being forced toward a bank by the height of their own sprite.
pub fn standing_radius(character: &str, bounds: &WalkBounds) -> f64 {
    bounds
        .get(character)
        .into_iter()
        .flat_map(|frames| frames.values())
        .map(|b| if b[2].max(b[3]) > 64. { (b[2] / 2.).hypot(b[3]) } else { b[2].hypot(b[3]) / 2. })
        .fold(0., f64::max)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Walker {
    pub seed: u32,
    pub x: f64,
    pub y: f64,
    pub direction: String,
    pub elapsed: f64,
    pub character: String,
    pub target: Option<Pt>,
    /// Blocked: no wandering, a hop in place (ms into the hop).
    #[serde(default)]
    pub bounce: f64,
}

/// `rounded_full()` paints a capsule; this matches that outline.
pub fn inside_arena(x: f64, y: f64, width: f64, height: f64) -> bool {
    let radius = f64::min(width, height) / 2.0;
    let dx = f64::max(0.0, (x - width / 2.0).abs() - (width / 2.0 - radius));
    let dy = f64::max(0.0, (y - height / 2.0).abs() - (height / 2.0 - radius));
    dx * dx + dy * dy <= radius * radius + 1e-7
}

impl Walker {
    /// A new walker, spread around its camp.
    pub fn new(key: &str, character: &str, index: usize, count: usize, arena: f64) -> Walker {
        let mut seed: u32 = 1;
        for c in key.chars() {
            let mut buf = [0u16; 2];
            seed = seed.wrapping_mul(31).wrapping_add(c.encode_utf16(&mut buf)[0] as u32);
        }
        let angle = index as f64 / count as f64 * TAU;
        let radius = if count > 1 { 0.7 } else { 0.0 };
        Walker {
            seed,
            x: (arena - 112.0) / 2.0 * (1.0 + cos(angle) * radius),
            y: (arena - 112.0) / 2.0 * (1.0 + sin(angle) * radius),
            direction: "down".into(),
            elapsed: (seed % 620) as f64,
            character: character.into(),
            target: None,
            bounce: 0.0,
        }
    }

    pub fn frame(&self) -> u32 {
        (self.elapsed / 155.0).floor() as u32 % 4
    }

    pub fn bounds(&self, b: &WalkBounds) -> [f64; 4] {
        b.get(&self.character)
            .and_then(|c| c.get(&format!("{}-{}", self.direction, self.frame())))
            .copied()
            .unwrap_or([20.0, 20.0, 32.0, 32.0])
    }

    /// The nearest place towards the arena centre where the whole sprite stands inside it.
    pub fn fit(&self, b: &WalkBounds, width: f64, height: f64, x: f64, y: f64) -> Pt {
        Self::fit_bounds(self.bounds(b), width, height, x, y)
    }

    /// Fit a known pose, also used to check a whole movement against the same box.
    pub(crate) fn fit_bounds([bx, by, bw, bh]: [f64; 4], width: f64, height: f64, x: f64, y: f64) -> Pt {
        let (ox, oy) = (20.0 + bx + bw / 2.0, by + bh / 2.0);
        let (cx, cy) = (width / 2.0 - ox, height / 2.0 - oy);
        let fits = |px: f64, py: f64| {
            [-1.0, 1.0]
                .iter()
                .all(|sx| [-1.0, 1.0].iter().all(|sy| inside_arena(px + ox + sx * bw / 2.0, py + oy + sy * bh / 2.0, width, height)))
        };
        if fits(x, y) {
            return Pt { x, y };
        }
        let (mut lo, mut hi) = (0.0, 1.0);
        for _ in 0..24 {
            let t = (lo + hi) / 2.0;
            if fits(cx + (x - cx) * t, cy + (y - cy) * t) {
                lo = t;
            } else {
                hi = t;
            }
        }
        Pt { x: cx + (x - cx) * lo, y: cy + (y - cy) * lo }
    }

    fn next(&mut self) -> f64 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        self.seed as f64 / 4294967296.0
    }

    /// One tick of wandering (`walkStep`).
    pub fn step(&mut self, b: &WalkBounds, width: f64, height: f64, dt: f64, paused: bool) {
        let p = self.fit(b, width, height, self.x, self.y);
        (self.x, self.y) = (p.x, p.y);
        if paused {
            return;
        }
        if self.target.is_none_or(|t| hypot(t.x - self.x, t.y - self.y) < 2.0) {
            let x = self.next() * width - 56.0;
            let y = self.next() * height - 36.0;
            self.target = Some(self.fit(b, width, height, x, y));
        }
        let t = self.target.unwrap();
        let t = self.fit(b, width, height, t.x, t.y);
        self.target = Some(t);
        let (dx, dy) = (t.x - self.x, t.y - self.y);
        let distance = hypot(dx, dy);
        let step = f64::min(distance, 14.0 * f64::min(dt, 0.2));
        if distance > 0.0 {
            self.x += dx / distance * step;
            self.y += dy / distance * step;
            self.direction = if dx.abs() > dy.abs() {
                if dx > 0.0 { "right" } else { "left" }
            } else if dy > 0.0 {
                "down"
            } else {
                "up"
            }
            .into();
            self.elapsed += dt * 1000.0;
            let p = self.fit(b, width, height, self.x, self.y);
            (self.x, self.y) = (p.x, p.y);
        }
    }
}

// ---- lineage links ----

/// The dots of a parent → child link: (x, y, size, is the bead), in world units. A `bold` link (one
/// end selected) has bigger dots, as many.
pub fn lineage_dots(from: Pt, to: Pt, now_ms: f64, scale: f64, bold: bool) -> Vec<(f64, f64, f64, bool)> {
    let phase = (now_ms / 1400.0) % 1.0;
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let length = hypot(dx, dy);
    let steps = f64::min(160.0, f64::max(3.0, (length * scale / 12.0).floor())) as i64;
    let bead = i64::min(steps - 1, i64::max(1, round(phase * steps as f64) as i64));
    (1..steps)
        .map(|i| {
            let t = i as f64 / steps as f64;
            let size = match (i == bead, bold) {
                (true, false) => 6.0,
                (false, false) => 3.0,
                (true, true) => 10.0,
                (false, true) => 6.0,
            };
            (from.x + dx * t - size / 2.0, from.y + dy * t - size / 2.0, size, i == bead)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bold_lineage_links_have_bigger_dots_in_the_same_places() {
        let (from, to) = (Pt { x: 0.0, y: 0.0 }, Pt { x: 300.0, y: 0.0 });
        let thin = lineage_dots(from, to, 700.0, 1.0, false);
        let bold = lineage_dots(from, to, 700.0, 1.0, true);
        assert_eq!(thin.len(), bold.len());
        for (t, b) in thin.iter().zip(&bold) {
            assert_eq!(t.3, b.3, "the bead stays where it was");
            assert!(b.2 > t.2, "every dot is bigger");
            // Centred on the same point of the line.
            assert!((t.0 + t.2 / 2.0 - (b.0 + b.2 / 2.0)).abs() < 1e-9);
        }
    }
}
