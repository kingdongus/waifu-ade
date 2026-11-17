//! Inert, bounded ambient art. No mouse handlers, polling, task hooks or particle emitters.
use crate::hub::{HubView, pixels};
use companion_hub::ambient::{Catalogue, Colony, Habitat, Rect};
use companion_hub::world::{Pt, Viewport};
use gpui::prelude::*;
use gpui::{AnyElement, Window, div};
use std::collections::HashMap;

pub(super) struct Life {
    catalogue: Catalogue,
    colonies: HashMap<String, (String, Colony)>,
    pub drawn: usize,
}
impl Life {
    pub fn supports(&self, biome: &str) -> bool {
        self.catalogue.creatures.iter().any(|s| s.biome == biome)
    }
    pub fn new() -> Self {
        Self { catalogue: Catalogue::bundled(), colonies: HashMap::new(), drawn: 0 }
    }
    fn sync(&mut self, id: &str, biome: &str, signature: String, habitat: impl FnOnce() -> Habitat) {
        if self.colonies.get(id).is_some_and(|(key, _)| *key == signature) {
            return;
        }
        let mut colony = Colony::new(id, biome, habitat(), &self.catalogue);
        if let Some((_, old)) = self.colonies.get(id) {
            colony.preserve(old, &self.catalogue);
        }
        self.colonies.insert(id.into(), (signature, colony));
    }
    pub fn debug(&self) -> String {
        format!(
            " ambient_population={} ambient_drawn={} ambient_moves={}",
            self.colonies.values().map(|(_, c)| c.critters.len()).sum::<usize>(),
            self.drawn,
            self.colonies.values().map(|(_, c)| c.moves).sum::<u64>()
        )
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        id: &str,
        root: &std::path::Path,
        images: &mut pixels::PixelImages,
        zoom: f64,
        origin: Pt,
        viewport: Viewport,
        reduced: bool,
        ground: Option<(f64, companion_hub::satellite::Projection)>,
        window: &Window,
    ) -> AnyElement {
        let mut layer = div().absolute().size_0();
        let Some((_, colony)) = self.colonies.get(id) else { return layer.into_any_element() };
        for c in &colony.critters {
            let s = &self.catalogue.creatures[c.species];
            if !s.visible(zoom) {
                continue;
            }
            let foot = ground.map_or(c.at, |(r, p)| {
                let at = p.project(c.at, 0.);
                Pt { x: r + at.x, y: r + at.y }
            });
            let at = s.top_left(foot, c.left);
            let side = s.size as f64 * zoom;
            let screen = Pt { x: origin.x + at.x * zoom, y: origin.y + at.y * zoom };
            if screen.x + side < 0. || screen.y + side < 0. || screen.x > viewport.width || screen.y > viewport.height {
                continue;
            }
            self.drawn += 1;
            if !s.airborne() {
                layer = layer.child(images.shadow(
                    Pt { x: (foot.x - s.size as f64 * 0.3) * zoom, y: (foot.y - 1.) * zoom },
                    s.size as f64 * 0.6 * zoom,
                    origin,
                    window,
                ));
            }
            layer = layer.child(images.atlas(
                &root.join(&s.sheet),
                c.frame(s, reduced || zoom < 0.55),
                [4, 3],
                c.left,
                Pt { x: at.x * zoom, y: at.y * zoom },
                side,
                origin,
                window,
            ));
        }
        layer.into_any_element()
    }
}

impl HubView {
    pub(super) fn prepare_ambient(&mut self) {
        self.ambient.sync("@hearth", "hearth", "sanctuary_v2".into(), || self.hearth.ambient_habitat());
        let Some(layout) = &self.layout else { return };
        self.ambient.colonies.retain(|k, _| k == "@hearth" || layout.projects.iter().any(|t| t.project == *k));
        for t in &layout.projects {
            let biome = self.biome_of(&t.project).id.clone();
            let Some((signature, plan)) = self.plans.get(&t.project) else { continue };
            self.ambient.sync(&t.project, &biome, signature.clone(), || {
                let mut terrain = t.clone();
                for c in &mut terrain.camps {
                    c.x += plan.radius - t.r;
                    c.y += plan.radius - t.r;
                }
                terrain.r = plan.radius;
                // Encode upright canopy heights in ground coordinates for the
                // habitat planner, so projecting a perch doesn't squash it into
                // the tree. The actual art and its root anchor stay untouched.
                let mut perched = (**plan).clone();
                for d in &mut perched.decorations {
                    d.placed.bounds.y = d.placed.foot_y + (d.placed.bounds.y - d.placed.foot_y) / self.satellites.projection.0;
                    d.placed.bounds.h /= self.satellites.projection.0;
                }
                let mut habitat = Habitat::project(&terrain, &perched, &biome);
                let r = plan.radius;
                if let Some((_, origin)) = &mut habitat.obstacles {
                    *origin = [0., 0.];
                }
                for p in &mut habitat.outline {
                    p[0] -= r;
                    p[1] -= r;
                }
                for b in &mut habitat.avoid {
                    b.x -= r;
                    b.y -= r;
                }
                for c in &mut habitat.clearings {
                    c[0] -= r;
                    c[1] -= r;
                }
                for s in &mut habitat.spots {
                    s.at.x -= r;
                    s.at.y -= r;
                }
                let r = companion_hub::resonance::clear_zone(0.);
                habitat.avoid.push(Rect { x: r.x, y: r.y, w: r.w, h: r.h });
                habitat
            });
        }
    }
    pub(super) fn step_ambient(&mut self, dt: f64) -> bool {
        let camera = self.camera;
        let viewport = self.viewport;
        let reduced = self.settings.reduced_motion;
        let hearth_on = self.hearth_visible();
        let mut changed = false;
        let Some(layout) = &self.layout else { return false };
        for (id, (_, colony)) in &mut self.ambient.colonies {
            let t = layout.projects.iter().find(|t| t.project == *id);
            let visible = if id == "@hearth" { hearth_on } else { t.is_some_and(|t| camera.island_visible(t, viewport)) };
            let mut threats = vec![];
            if let Some(t) = t.filter(|_| visible) {
                for camp in &t.camps {
                    for m in &camp.members {
                        if let Some(w) = self.walkers.get(&m.key()) {
                            threats.push(Rect {
                                x: camp.x - t.r - camp.r + w.x - 30.,
                                y: camp.y - t.r - camp.r + w.y - 35.,
                                w: 170.,
                                h: 165.,
                            });
                        }
                    }
                }
            }
            changed |= colony.step(dt, &self.ambient.catalogue, visible, reduced, camera.zoom, &threats);
        }
        changed
    }
}
