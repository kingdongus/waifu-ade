//! Terrain and foliage retain their GPUI drawing while actors animate above/between them.
use crate::hub::{HubView, glow, idle_illumination, pixels};
use companion_hub::world::Pt;
use gpui::prelude::*;
use gpui::{Bounds, Entity, Pixels, WeakEntity, Window, canvas, div};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(PartialEq)]
struct Key {
    view: [f64; 9],
    signature: String,
    generation: u64,
    idle: bool,
    fade_key: u64,
    pillar_light: u8,
    /// Drawn while the camera moved, from what was kept: drawn again when it rests.
    moving: bool,
}

pub(super) struct Scenery {
    key: Key,
    pub ground: Entity<Layer>,
    pub background: Entity<Layer>,
    pub foreground: Entity<Layer>,
}

pub(super) struct Layer {
    hub: WeakEntity<HubView>,
    project: String,
    foreground: bool,
    ground: bool,
    images: Rc<RefCell<pixels::PixelImages>>,
    /// What the layer last painted, and the camera it was worked out for.
    kept: Option<Kept>,
}

struct Kept {
    quads: Rc<Vec<pixels::Quad>>,
    camera: companion_hub::world::Camera,
    /// A zoom may borrow a softer raster. Replace it when the camera rests.
    zooming: bool,
    /// What the art itself was made from: only the camera may differ for it to be reused.
    art: Art,
}

/// Everything but the camera that a layer's drawing depends on.
#[derive(Clone, PartialEq)]
struct Art {
    signature: String,
    generation: u64,
    idle: bool,
    fade_key: u64,
    pillar_light: u8,
    /// The viewport, the island's place and radius, the display's scale.
    placed: [f64; 6],
}

impl Key {
    fn art(&self) -> Art {
        let v = self.view;
        Art {
            signature: self.signature.clone(),
            generation: self.generation,
            idle: self.idle,
            fade_key: self.fade_key,
            pillar_light: self.pillar_light,
            placed: [v[3], v[4], v[5], v[6], v[7], v[8]],
        }
    }
}

impl Render for Layer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = self
            .hub
            .update(cx, |hub, _| {
                let Some(t) = hub.layout.as_ref().and_then(|l| l.projects.iter().find(|t| t.project == self.project)) else {
                    return div().into_any_element();
                };
                let Some((_, plan)) = hub.plans.get(&self.project) else { return div().into_any_element() };
                // While the camera moves, what was worked out for it a moment ago is moved and
                // scaled with it: the layer's box goes where the island goes, and its rasters
                // keep their places in it. It is worked out exactly again when the camera rests,
                // or sooner if it has gone beyond what was prepared (half a screen, a doubling).
                let Some(art) = hub.scenery.get(&self.project).map(|scenery| scenery.key.art()) else {
                    return div().into_any_element();
                };
                // Opacity changes invalidate GPUI's replay during island fades. The same
                // rasters still apply at the same camera, painted with the new opacity.
                if let Some(kept) = self.kept.as_ref().filter(|kept| kept.art == art)
                    && (pixels::camera_moving() || (!kept.zooming && kept.camera == hub.camera))
                {
                    let scale = hub.camera.zoom / kept.camera.zoom;
                    // The window as the kept drawing saw it, in its own screen coordinates: all
                    // of it has to be within what was prepared.
                    let (w, h) = (hub.viewport.width, hub.viewport.height);
                    let (left, top) = (hub.camera.x / scale - kept.camera.x, hub.camera.y / scale - kept.camera.y);
                    let (right, bottom) = (left + w / scale, top + h / scale);
                    let m = pixels::KEPT_MARGIN;
                    if (0.5..=2.).contains(&scale) && left >= -w * m && top >= -h * m && right <= w * (1. + m) && bottom <= h * (1. + m) {
                        let mut layer = div().absolute().size_full();
                        if self.ground {
                            layer = layer.child(glow_layer(hub.biome_of(&self.project).clone(), plan.radius, hub.camera.zoom));
                        }
                        return layer.child(pixels::batch_scaled(kept.quads.clone(), scale)).into_any_element();
                    }
                }
                // The rasters' cache ages by exact drawings only: what a kept list paints stays.
                self.images.borrow_mut().begin(window);
                hub.scenery_renders += 1;
                let accents = hub.idle_accents(&self.project);
                let pools = hub.idle_ground_pools(&self.project, &accents);
                let r = plan.radius;
                let cam = hub.camera;
                let s = cam.zoom;
                let origin = Pt { x: (t.x - r) * s - cam.x, y: (t.y - r) * s - cam.y };
                let mut layer = div().absolute().size_full();
                // Everything the layer shows is a raster at a place in its box.
                let mut quads: Vec<pixels::Quad> = vec![];
                let mut images = self.images.borrow_mut();
                if self.ground {
                    layer = layer.child(glow_layer(hub.biome_of(&self.project).clone(), r, s));
                    if let Some(cached) = hub.landscape.ready.get(&self.project) {
                        quads.extend(images.terrain_idle_quads(
                            &cached.raster,
                            cached.generation,
                            pixels::Placement {
                                offset: Pt { x: r - cached.anchor[0], y: r - cached.anchor[1] },
                                zoom: s,
                                origin,
                                view: hub.viewport,
                            },
                            &pools,
                            window,
                        ));
                    }
                    if plan.habitat == "poison_swamp" {
                        for bank in companion_hub::swamp::Field::new(plan.seed).banks(&plan.outline, r) {
                            quads.extend(images.file_quad(
                                &hub.repo.join("app/assets/terrain/swamp_identity").join(&bank.asset.path),
                                Pt {
                                    x: (r + bank.at.x - bank.asset.anchor[0] * bank.scale) * s,
                                    y: (r + bank.at.y * hub.satellites.projection.0 - bank.asset.anchor[1] * bank.scale) * s,
                                },
                                128. * bank.scale * s,
                                origin,
                                window,
                            ));
                        }
                    }
                    if let Some(kind) = companion_hub::identity::Kind::of(&plan.habitat) {
                        for edge in companion_hub::identity::Field::new(kind, plan.seed).edges(&plan.outline, r) {
                            quads.extend(images.file_quad(
                                &hub.repo.join("app/assets/terrain/identities").join(kind.id()).join(&edge.asset.path),
                                Pt {
                                    x: (r + edge.at.x - edge.asset.anchor[0] * edge.scale) * s,
                                    y: (r + edge.at.y * hub.satellites.projection.0 - edge.asset.anchor[1] * edge.scale) * s,
                                },
                                128. * edge.scale * s,
                                origin,
                                window,
                            ));
                        }
                    }
                }
                if self.ground {
                    return keep(&mut self.kept, layer, quads, hub.camera, art);
                }
                let name = if self.foreground { "foreground" } else { "background" };
                for (d, planted_r, alpha) in hub.satellites.plants(&self.project).into_iter().filter(|(d, _, _)| d.layer == name) {
                    let foot = Pt { x: d.placed.foot_x - planted_r, y: d.placed.foot_y - planted_r };
                    let Some(terrain) = hub.landscape.ready.get(&self.project) else {
                        continue;
                    };
                    if ![[-14., 0.], [14., 0.], [0., -14.], [0., 14.]].iter().all(|q| {
                        companion_hub::satellite::contains_polygon(
                            &terrain.support,
                            [terrain.anchor[0] + foot.x + q[0], terrain.anchor[1] + (foot.y + q[1]) * hub.satellites.projection.0],
                        )
                    }) {
                        continue;
                    }
                    if let Some((family, weights)) = hub.satellites.mixture(&self.project, &d.zone) {
                        if weights[0] == 32 {
                            continue;
                        }
                        let scale = d.placed.w / family.mature().width;
                        let anchor_x = if d.mirrored { family.size[0] as f64 - 1. - family.anchor[0] } else { family.anchor[0] };
                        let ground = Pt { x: (r + foot.x) * s, y: (r + foot.y * hub.satellites.projection.0) * s };
                        let width =
                            family.frames.iter().enumerate().map(|(i, f)| f.bounds[2] * f64::from(weights[i + 1]) / 32.).sum::<f64>()
                                * scale
                                * s
                                * 0.35;
                        quads.push(
                            images
                                .shadow_quad(Pt { x: ground.x - width / 2., y: ground.y - 2. * s }, width.max(s), origin, window)
                                .faded(alpha * 0.6),
                        );
                        quads.extend(
                            images
                                .ecology_quad(
                                    &hub.repo.join("app/assets"),
                                    family,
                                    accents.iter().find(|a| a.zone == d.zone).map(|a| a.material.clone()).unwrap_or_default(),
                                    weights,
                                    d.mirrored,
                                    Pt { x: ground.x - anchor_x * scale * s, y: ground.y - family.anchor[1] * scale * s },
                                    scale * s,
                                    origin,
                                    window,
                                )
                                .map(|quad| quad.faded(alpha)),
                        );
                        continue;
                    }
                    if let Some(prop) = companion_hub::ecosystem::prop(&d.asset) {
                        for [cx, cy, rx, _] in &prop.supports {
                            let width = rx * 2. * s;
                            quads.push(
                                images
                                    .shadow_quad(
                                        Pt {
                                            x: (r + foot.x + cx) * s - width / 2.,
                                            y: (r + (foot.y + cy) * hub.satellites.projection.0) * s - width / 8.,
                                        },
                                        width.max(s),
                                        origin,
                                        window,
                                    )
                                    .faded(alpha * 0.35),
                            );
                        }
                    } else if companion_hub::ecology::companion_threshold(&plan.habitat, &d.asset).is_some()
                        && !d.asset.contains("root_moss")
                    {
                        let width = d.placed.bounds.w * s * 0.35;
                        quads.push(
                            images
                                .shadow_quad(
                                    Pt { x: (r + foot.x) * s - width / 2., y: (r + foot.y * hub.satellites.projection.0) * s - 2. * s },
                                    width.max(s),
                                    origin,
                                    window,
                                )
                                .faded(alpha * 0.45),
                        );
                    }
                    quads.extend(
                        images
                            .idle_quad(
                                &hub.repo.join("app/assets").join(&d.asset),
                                accents.iter().find(|a| a.zone == d.zone).map(|a| a.material.clone()).unwrap_or_default(),
                                Pt {
                                    x: (d.placed.x + r - planted_r) * s,
                                    y: (r + (d.placed.foot_y - planted_r) * hub.satellites.projection.0 - (d.placed.foot_y - d.placed.y))
                                        * s,
                                },
                                d.placed.w * s,
                                origin,
                                window,
                            )
                            .map(|quad| quad.faded(alpha)),
                    );
                }
                keep(&mut self.kept, layer, quads, hub.camera, art)
            })
            .ok();
        div().absolute().size_full().children(field)
    }
}

/// The layer as an element, and what it paints kept for while the camera moves.
fn keep(
    kept: &mut Option<Kept>,
    layer: gpui::Div,
    quads: Vec<pixels::Quad>,
    camera: companion_hub::world::Camera,
    art: Art,
) -> gpui::AnyElement {
    let quads = Rc::new(quads);
    *kept = Some(Kept { quads: quads.clone(), camera, zooming: pixels::zooming(), art });
    layer.child(pixels::batch_scaled(quads, 1.)).into_any_element()
}

/// The soft light under an island, for an island of radius `r` at this zoom.
fn glow_layer(biome: companion_hub::islands::Biome, r: f64, zoom: f64) -> impl IntoElement {
    canvas(|_, _, _| (), move |b: Bounds<Pixels>, _, window, _| glow(window, b.origin, r * 2., &biome, zoom)).absolute().size_full()
}

impl HubView {
    pub(super) fn prepare_scenery(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(layout) = &self.layout else { return };
        self.idle_choices.borrow_mut().retain(|(project, _), _| layout.projects.iter().any(|t| &t.project == project));
        self.scenery.retain(|project, _| layout.projects.iter().any(|t| &t.project == project));
        for t in &layout.projects {
            if !self.camera.island_visible(t, self.viewport) {
                continue;
            }
            let Some((signature, plan)) = self.plans.get(&t.project) else { continue };
            let cam = self.camera;
            let key = Key {
                view: [
                    cam.x,
                    cam.y,
                    cam.zoom,
                    self.viewport.width,
                    self.viewport.height,
                    t.x,
                    t.y,
                    plan.radius,
                    f64::from(window.scale_factor()),
                ],
                signature: signature.clone(),
                idle: idle_illumination::enabled(&self.settings),
                fade_key: self.satellites.fade_key(&t.project),
                pillar_light: self
                    .spires
                    .pillars
                    .get(&t.project)
                    .and_then(|p| {
                        companion_hub::pillars::catalogue().get(&plan.habitat).map(|a| (p.ground_gain(&a.profile) * 64.).round() as u8)
                    })
                    .unwrap_or(0),
                moving: pixels::camera_moving(),
                generation: self.landscape.ready.get(&t.project).map_or(0, |r| r.generation),
            };
            if let Some(scenery) = self.scenery.get_mut(&t.project) {
                if scenery.key != key {
                    scenery.key = key;
                    scenery.ground.update(cx, |_, cx| cx.notify());
                    scenery.background.update(cx, |_, cx| cx.notify());
                    scenery.foreground.update(cx, |_, cx| cx.notify());
                }
            } else {
                let images = Rc::new(RefCell::new(pixels::PixelImages::default()));
                let hub = cx.weak_entity();
                let mut layer = |foreground, ground| {
                    cx.new(|_| Layer {
                        hub: hub.clone(),
                        project: t.project.clone(),
                        foreground,
                        ground,
                        images: images.clone(),
                        kept: None,
                    })
                };
                self.scenery.insert(
                    t.project.clone(),
                    Scenery { key, ground: layer(false, true), background: layer(false, false), foreground: layer(true, false) },
                );
            }
        }
    }
}
