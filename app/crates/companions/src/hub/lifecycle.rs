//! Presence owns only visual lifetime; the core remains authoritative about membership.
use crate::hub::{HubView, epoch_ms, size_px};
use companion_hub::lifecycle::Presence;
use companion_hub::world;
use companion_hub::world::{Layout, Pt};
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, canvas, div, point, px};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
pub(super) struct Lifecycle {
    pub states: HashMap<String, Presence>,
    ghosts: HashMap<String, world::Terrain>,
    established: HashSet<String>,
    images: HashMap<String, Arc<gpui::RenderImage>>,
    pub seconds: f64,
    pub fragments: usize,
    #[allow(clippy::type_complexity)]
    edges: HashMap<String, (Vec<[f64; 2]>, Vec<(usize, f64)>, f64)>,
}
impl Lifecycle {
    pub fn new(home: &std::path::Path) -> Self {
        let saved: serde_json::Value =
            std::fs::read(home.join("satellite-terrain.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let established = saved.get("islands").and_then(|v| v.as_object()).map(|v| v.keys().cloned().collect()).unwrap_or_default();
        Self {
            states: HashMap::new(),
            ghosts: HashMap::new(),
            established,
            images: HashMap::new(),
            seconds: 0.,
            fragments: 0,
            edges: HashMap::new(),
        }
    }
    pub fn moving(&self) -> bool {
        self.states.values().any(Presence::moving)
    }
    pub fn present(&self, id: &str) -> bool {
        self.states.get(id).is_none_or(|p| p.present)
    }
    pub fn ground(&self, id: &str) -> f32 {
        self.states.get(id).map_or(1., Presence::ground)
    }
    pub fn props(&self, id: &str) -> f32 {
        self.states.get(id).map_or(1., Presence::props)
    }
    pub fn merge(&mut self, mut layout: Layout) -> Layout {
        let live: HashSet<_> = layout.projects.iter().map(|t| t.project.clone()).collect();
        for t in &layout.projects {
            self.states
                .entry(t.project.clone())
                .or_insert_with(|| {
                    Presence::new(self.established.contains(&t.project) || crate::ESTABLISHED.load(std::sync::atomic::Ordering::Relaxed))
                })
                .present = true;
            self.ghosts.insert(t.project.clone(), t.clone());
        }
        for (id, p) in &mut self.states {
            if live.contains(id) {
                continue;
            }
            p.present = false;
            if p.coverage > 0. {
                if let Some(t) = self.ghosts.get(id) {
                    let mut t = t.clone();
                    for c in &mut t.camps {
                        c.members.clear();
                    }
                    layout.projects.push(t);
                }
            } else {
                self.ghosts.remove(id);
                self.edges.remove(id);
            }
        }
        layout
    }
    pub fn step(&mut self, dt: f64) -> bool {
        if dt > 0.25 {
            return false;
        }
        self.seconds += dt;
        let mut finished = false;
        for p in self.states.values_mut() {
            let was = p.moving();
            p.step(dt);
            finished |= was && !p.moving();
        }
        finished
    }
}
impl HubView {
    pub(super) fn lifecycle_effects(&mut self, t: &world::Terrain, reduced: bool) -> AnyElement {
        let Some((_, plan)) = self.plans.get(&t.project) else { return div().into_any_element() };
        if self
            .members
            .iter()
            .any(|m| m.project == t.project && self.combat.model.active.get(&m.key()).is_some_and(|e| e.visible(epoch_ms() as u64)))
        {
            return div().into_any_element(); // Landmark-sized combat art takes priority over edge decoration.
        }
        let outline: Vec<_> = plan.outline.iter().map(|p| [p[0] - plan.radius, p[1] - plan.radius]).collect();
        let biome = self.biome_of(&t.project).id.clone();
        let clock = self.lifecycle.seconds;
        let entry = self.lifecycle.edges.entry(t.project.clone()).or_insert_with(|| (outline.clone(), vec![], clock));
        if entry.0 != outline {
            entry.1 = outline
                .iter()
                .enumerate()
                .filter_map(|(i, p)| {
                    entry.0.get(i).and_then(|q| {
                        let d = p[0].hypot(p[1]) - q[0].hypot(q[1]);
                        (d.abs() > 0.1).then_some((i, d.signum()))
                    })
                })
                .collect();
            entry.0 = outline.clone();
            entry.2 = clock;
        }
        if !self.settings.lifecycle_effects || reduced || t.r * 2. * self.camera.zoom < 100. {
            return div().into_any_element();
        };
        let (folder, mut tint) = match biome.as_str() {
            "forest" => ("forest", [0.439, 0.624, 0.580]),
            "crystal_cavern" => ("crystal", [0.588, 0.494, 0.710]),
            _ => return div().into_any_element(),
        };
        let daylight = 0.45 + 0.55 * self.lighting.daylight();
        for c in &mut tint {
            *c *= daylight;
        }
        let presence = self.lifecycle.states.get(&t.project).unwrap();
        let transitioning = presence.moving();
        let gain =
            if transitioning { (std::f64::consts::PI * presence.coverage).sin() } else { (1. - (clock - entry.2) / 0.8).clamp(0., 1.) };
        if gain < 0.001 {
            return div().into_any_element();
        };
        let points: Vec<_> = if transitioning {
            (0..outline.len()).step_by(16).map(|i| (i, if presence.present { 1. } else { -1. })).collect()
        } else {
            entry.1.iter().copied().step_by(16).collect()
        };
        let visible = self
            .layout
            .as_ref()
            .unwrap()
            .projects
            .iter()
            .filter(|i| {
                self.camera.island_visible(i, self.viewport) && matches!(self.biome_of(&i.project).id.as_str(), "forest" | "crystal_cavern")
            })
            .count()
            .max(1);
        let budget = (48 / visible).min(12).min(48usize.saturating_sub(self.lifecycle.fragments));
        let avoid: Vec<_> = self.mail_anchors().0.into_values().map(|(_, a)| a).collect();
        let mut draws = vec![];
        for (n, (i, direction)) in points.into_iter().take(budget).enumerate() {
            let p = outline[i];
            let world = Pt { x: t.x + p[0], y: t.y + p[1] * self.satellites.projection.0 };
            if p[0].hypot(p[1]) < 100.
                || avoid.iter().any(|a| (world.x - a.x).abs() < a.w / 2. + 28. && (world.y - a.y).abs() < a.h / 2. + 40.)
                || self.flow.model.packets.iter().any(|p| (p.position.x - world.x).hypot(p.position.y - world.y) < 48.)
            {
                continue;
            }

            let phase = (clock / 3. + n as f64 * 0.618).fract();
            let radial = p[0].hypot(p[1]).max(1.);
            let drift = (phase - 0.5) * 10. * -direction;
            for (file, w, h, alpha, x, y) in [
                (format!("edge_bind_{:02}.png", (clock as usize) % 3), 49., 17., 0.16, p[0], p[1]),
                (
                    format!("fragment_{:02}.png", n % 3),
                    7. + (n % 3) as f64 * 2.,
                    7. + (n % 3) as f64 * 2.,
                    0.2 * (std::f64::consts::PI * phase).sin(),
                    p[0] + p[0] / radial * drift,
                    p[1] + p[1] / radial * drift,
                ),
            ] {
                let path = format!("{folder}/{file}");
                if !self.lifecycle.images.contains_key(&path)
                    && let Ok(img) = image::open(self.repo.join("app/assets/lifecycle").join(&path))
                {
                    let mut img = img.into_rgba8();
                    for p in img.pixels_mut() {
                        p.0.swap(0, 2);
                    }
                    self.lifecycle.images.insert(path.clone(), Arc::new(gpui::RenderImage::new(vec![image::Frame::new(img)])));
                }
                if let Some(img) = self.lifecycle.images.get(&path) {
                    draws.push((img.clone(), x, y, w, h, (gain * alpha) as f32));
                }
            }
            self.lifecycle.fragments += 1;
        }
        let s = self.camera.zoom;
        let projection = self.satellites.projection.0;
        let r = t.r;
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                for (img, x, y, w, h, a) in &draws {
                    let bounds = Bounds::new(
                        point(b.origin.x + px(((r + x - w / 2.) * s) as f32), b.origin.y + px(((r + y * projection - h / 2.) * s) as f32)),
                        size_px(w * s, h * s),
                    );
                    let _ = window.paint_background_image(bounds, img.clone(), [tint[0], tint[1], tint[2], *a], true);
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}
