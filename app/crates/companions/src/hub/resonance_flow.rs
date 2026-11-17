//! Bounded world-space flow renderer. All accounting stays in the existing work model.
use crate::hub::{HubView, epoch_ms, idle_illumination, size_px};
use companion_hub::world::Pt;
use companion_hub::{hearth, islands::Rect, resonance_flow as flow};
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, canvas, div, fill, px};
use image::RgbaImage;
use std::collections::HashMap;
use std::sync::Arc;
#[derive(Default)]
pub(super) struct Visuals {
    pub model: flow::Flow,
    images: HashMap<std::path::PathBuf, Arc<RgbaImage>>,
    pub target: Option<flow::Target>,
    pub drawn: usize,
    pub occluded: usize,
    pub quads: usize,
}
impl Visuals {
    fn image(&mut self, path: std::path::PathBuf) -> Option<Arc<RgbaImage>> {
        if !self.images.contains_key(&path) {
            self.images.insert(path.clone(), Arc::new(image::open(&path).ok()?.into_rgba8()));
        }
        self.images.get(&path).cloned()
    }
}
struct Mask {
    image: Arc<RgbaImage>,
    at: Pt,
    scale: f64,
    depth: f64,
    mirror: bool,
}
impl Mask {
    /// Whether the mask's box comes within `reach` of `p`.
    fn near(&self, p: Pt, reach: f64) -> bool {
        p.x + reach >= self.at.x
            && p.y + reach >= self.at.y
            && p.x - reach <= self.at.x + f64::from(self.image.width()) * self.scale
            && p.y - reach <= self.at.y + f64::from(self.image.height()) * self.scale
    }
    fn covers(&self, p: Pt) -> bool {
        let mut x = ((p.x - self.at.x) / self.scale).floor() as i32;
        let y = ((p.y - self.at.y) / self.scale).floor() as i32;
        if self.mirror {
            x = self.image.width() as i32 - 1 - x;
        }
        x >= 0
            && y >= 0
            && x < self.image.width() as i32
            && y < self.image.height() as i32
            && self.image.get_pixel(x as u32, y as u32)[3] > 80
    }
}
fn rect(bounds: [f64; 4]) -> Rect {
    Rect { x: bounds[0], y: bounds[1], w: bounds[2] - bounds[0], h: bounds[3] - bounds[1] }
}
fn display(linear: [f32; 3]) -> u32 {
    let c =
        linear.map(|x| ((if x <= 0.0031308 { x * 12.92 } else { 1.055 * x.powf(1. / 2.4) - 0.055 }) * 255.).round().clamp(0., 255.) as u32);
    (c[0] << 16) | (c[1] << 8) | c[2]
}
impl HubView {
    pub(super) fn flow_diagnostic(&self) -> serde_json::Value {
        let now = self.started.elapsed().as_secs_f64();
        serde_json::json!({"time":now,"births":self.flow.model.births,"receptions":self.flow.model.receptions,"peak":self.flow.model.peak,"pending":self.flow.model.pending(),"envelope":self.flow_envelope(),"drawn":self.flow.drawn,"occluded":self.flow.occluded,"quads":self.flow.quads,
            "target":self.flow.target.map(|t|[t.core.x,t.core.y,t.ground.x,t.ground.y]),
            "packets":self.flow.model.packets.iter().map(|p|serde_json::json!({"source":p.source,"biome":p.biome,"position":[p.position.x,p.position.y],"progress":p.progress,"born":p.born,"duration":p.duration,"traveling":p.traveling(now),"cancelled":p.cancelled,"alpha":p.alpha(now),"history":p.history.len()})).collect::<Vec<_>>()})
    }
    pub(super) fn flow_envelope(&self) -> f32 {
        if !self.settings.resonance_flow || self.settings.reduced_motion || !self.watched || !self.visible {
            return 0.;
        }
        // Sixteen cached material levels; never decode or rasterize full terrain each frame.
        (self.flow.model.envelope(self.started.elapsed().as_secs_f64()) * 16.).round() / 16.
    }
    pub(super) fn advance_flow(&mut self) {
        let now = self.started.elapsed().as_secs_f64();
        let enabled =
            self.settings.resonance_flow && !self.settings.reduced_motion && self.visible && self.watched && self.spires.connected;
        let b = self.hearth.composition.buildings.iter().find(|b| b.target == hearth::Target::Beacon);
        self.flow.target =
            b.map(|b| flow::Target { core: self.hearth.shaft(epoch_ms() as u64).foot, ground: Pt { x: b.at[0], y: b.at[1] } });
        let mut sources = vec![];
        let mut avoid = vec![];
        for b in &self.hearth.composition.buildings {
            if b.target == hearth::Target::Beacon {
                continue;
            }
            let (a, scale) = self.hearth.art.building(&self.hearth.composition, b, self.hearth.stage());
            avoid.push(rect(a.bounds_at(b.at, scale)));
        }
        if let Some(layout) = &self.layout {
            for island in &layout.projects {
                let biome = &self.biome_of(&island.project).id;
                let core = self.spires.core(&island.project, biome, Pt { x: island.x, y: island.y });
                let screen = self.camera.world_point(core);
                let working = self
                    .members
                    .iter()
                    .filter(|m| {
                        m.project == island.project
                            && m.state.as_deref() == Some("working")
                            && self.combat.model.active.get(&m.key()).is_none_or(|e| {
                                !matches!(
                                    e.state,
                                    companion_hub::combat::State::Waiting
                                        | companion_hub::combat::State::NeedsInput
                                        | companion_hub::combat::State::Blocked
                                )
                            })
                    })
                    .count();
                sources.push(flow::Source {
                    id: island.project.clone(),
                    biome: biome.clone(),
                    core,
                    depth: island.y,
                    activity: flow::load(working),
                    visible: screen.x >= 0. && screen.y >= 0. && screen.x <= self.viewport.width && screen.y <= self.viewport.height,
                    opacity: 1.,
                });
                // Label exclusion coordinates use the same layout as the field.
                if let Some((_, plan)) = self.plans.get(&island.project) {
                    let terrain_top =
                        plan.outline.iter().map(|p| p[1] - plan.radius).fold(0., f64::min) * self.satellites.projection.0 + island.r;
                    let title_top = island
                        .camps
                        .iter()
                        .map(|c| island.r + (c.y - island.r - c.r) * self.satellites.projection.0 - 96.)
                        .fold(terrain_top - 42., f64::min);
                    avoid.push(Rect { x: island.x - island.r * 0.5, y: island.y - island.r + title_top - 4., w: island.r, h: 32. });
                }
            }
        }
        self.flow.model.step(now, &sources, self.flow.target, &avoid, enabled);
        // What reached the Beacon runs up the beam over it.
        if self.flow.model.receptions != self.hearth.beam_receptions {
            self.hearth.beam_receptions = self.flow.model.receptions;
            self.hearth.beam.pulse(epoch_ms() / 1000.);
        }
    }
    pub(super) fn draw_flow(&mut self, window: &gpui::Window) -> AnyElement {
        self.flow.drawn = 0;
        self.flow.occluded = 0;
        self.flow.quads = 0;
        if !self.settings.resonance_flow
            || self.settings.reduced_motion
            || (self.flow.model.packets.is_empty() && self.flow.model.arrivals.is_empty())
        {
            return div().into_any_element();
        }
        let Some(target) = self.flow.target else { return div().into_any_element() };
        let now = self.started.elapsed().as_secs_f64();
        let root = self.repo.join("app/assets/resonance_flow");
        let mut masks = vec![];
        let add_mask = |visuals: &mut Visuals,
                        masks: &mut Vec<Mask>,
                        path: std::path::PathBuf,
                        at: [f64; 2],
                        anchor: [f64; 2],
                        scale: f64,
                        mirror: bool| {
            if let Some(image) = visuals.image(path) {
                masks.push(Mask {
                    at: Pt { x: at[0] - anchor[0] * scale, y: at[1] - anchor[1] * scale },
                    image,
                    scale,
                    depth: at[1],
                    mirror,
                });
            }
        };
        for b in &self.hearth.composition.buildings {
            let (sprite, scale) = self.hearth.art.building(&self.hearth.composition, b, self.hearth.stage());
            add_mask(&mut self.flow, &mut masks, self.repo.join("app/assets/hearth").join(&sprite.path), b.at, sprite.anchor, scale, false);
        }
        for d in &self.hearth.composition.decorations {
            if d.stage > self.hearth.stage() || d.layer < 0 || d.occlusion_mask {
                continue;
            }
            if let Some(sprite) = self.hearth.art.0.get(&d.asset) {
                if d.asset.contains("foundation") {
                    continue;
                }
                add_mask(
                    &mut self.flow,
                    &mut masks,
                    self.repo.join("app/assets/hearth").join(&sprite.path),
                    d.at,
                    sprite.anchor,
                    d.scale,
                    d.mirror_x,
                );
            }
        }
        for (id, at, _, _, _) in idle_illumination::DEVICES {
            let height = if id == "resonance_bowl" { 32. } else { 48. };
            add_mask(
                &mut self.flow,
                &mut masks,
                self.repo.join(format!("app/assets/idle_illumination/hearth/assets/{id}.png")),
                hearth::sanctuary::world(at),
                [24., height - 1.],
                hearth::sanctuary::SCALE,
                false,
            );
        }
        let mut terrain = vec![];
        let mut scenery = vec![];
        let mut exclusions = vec![];
        if let Some(layout) = &self.layout {
            for t in &layout.projects {
                if let Some(c) = self.landscape.ready.get(&t.project) {
                    terrain.push((
                        t.project.clone(),
                        t.y,
                        Pt { x: t.x - t.r + c.raster.origin[0], y: t.y - t.r + c.raster.origin[1] },
                        c.raster.clone(),
                    ));
                }
                for (d, r, alpha) in self.satellites.plants(&t.project) {
                    if alpha < 0.2 {
                        continue;
                    }
                    if let Some(image) = self.flow.image(self.repo.join("mod/companion").join(&d.asset)) {
                        let scale = d.placed.w / image.width() as f64;
                        scenery.push((
                            t.project.clone(),
                            Mask {
                                image,
                                at: Pt {
                                    x: t.x + d.placed.x - r,
                                    y: t.y + (d.placed.foot_y - r) * self.satellites.projection.0 + d.placed.y - d.placed.foot_y,
                                },
                                scale,
                                depth: t.y + (d.placed.foot_y - r) * self.satellites.projection.0,
                                mirror: d.mirrored,
                            },
                        ));
                    }
                }
                for c in &t.camps {
                    let pill_width = (c.r * 2.4).clamp(220., 320.);
                    let camp_y = t.r + (c.y - t.r - c.r) * self.satellites.projection.0;
                    let mut pill_x = c.x;
                    if camp_y - 62. < t.r + 8. && camp_y - 36. > t.r - 72. && (pill_x - t.r).abs() < pill_width / 2. + 36. {
                        pill_x = t.r + if c.x < t.r { -1. } else { 1. } * (pill_width / 2. + 44.);
                    }
                    exclusions.push(Rect {
                        x: t.x - t.r + pill_x - pill_width / 2.,
                        y: t.y + (c.y - t.r - c.r) * self.satellites.projection.0 - 64.,
                        w: pill_width,
                        h: 32.,
                    });
                }
                if let Some((_, plan)) = self.plans.get(&t.project) {
                    let terrain_top =
                        plan.outline.iter().map(|p| p[1] - plan.radius).fold(0., f64::min) * self.satellites.projection.0 + t.r;
                    let y = t
                        .camps
                        .iter()
                        .map(|c| t.r + (c.y - t.r - c.r) * self.satellites.projection.0 - 96.)
                        .fold(terrain_top - 42., f64::min);
                    exclusions.push(Rect { x: t.x - t.r * 0.5, y: t.y - t.r + y, w: t.r, h: 28. });
                }
            }
        }
        for (_, (_, a)) in self.mail_anchors().0 {
            exclusions.push(Rect { x: a.x - a.w / 2. - 5., y: a.y - a.h / 2. - 5., w: a.w + 10., h: a.h + 40. });
        }
        // What can hide anything within `reach` of a point: a stamp asks once, and then tests its
        // pixels against these few and not against every building and plant in the Hub.
        let around = |at: Pt, reach: f64, depth: f64, owner: &str| -> (Vec<&Mask>, Vec<&Mask>) {
            (
                masks.iter().filter(|m| m.depth >= depth - 3. && m.near(at, reach)).collect(),
                scenery.iter().filter(|(id, m)| id != owner && m.depth >= depth - 3. && m.near(at, reach)).map(|(_, m)| m).collect(),
            )
        };
        let blocked_by = |p: Pt, depth: f64, owner: &str, near: &(Vec<&Mask>, Vec<&Mask>)| {
            if exclusions.iter().any(|r| flow::contains(*r, p)) {
                return true;
            }
            if near.0.iter().any(|m| m.covers(p)) || near.1.iter().any(|m| m.covers(p)) {
                return true;
            }
            terrain.iter().any(|(id, z, at, r)| {
                if id == owner || *z < depth - 3. {
                    return false;
                }
                let x = ((p.x - at.x) / r.pixel_size).floor() as i32;
                let y = ((p.y - at.y) / r.pixel_size).floor() as i32;
                if x < 0 || y < 0 {
                    return false;
                }
                r.chunks.iter().any(|c| {
                    x >= c.at[0] as i32
                        && y >= c.at[1] as i32
                        && x < (c.at[0] + c.pixels.width()) as i32
                        && y < (c.at[1] + c.pixels.height()) as i32
                        && c.pixels.get_pixel(x as u32 - c.at[0], y as u32 - c.at[1])[3] > 80
                })
            })
        };
        let mut patches: Vec<(Pt, f64, u32, f32)> = vec![];
        let mut occluded = 0;
        // Sample once per physical pixel: zooming out must not pile several
        // translucent source pixels onto the same screen pixel.
        let pixel = 1. / (self.camera.zoom * f64::from(window.scale_factor()));
        let mut stamp = |image: &RgbaImage, at: Pt, scale: f64, tint: u32, alpha: f32, depth: f64, owner: &str| {
            let extent = image.width() as f64 * scale;
            let count = (extent / pixel).round().max(1.) as u32;
            // Its samples lie within half its extent of `at`, and a single one up to a pixel off.
            let near = around(at, extent / 2. + pixel, depth, owner);
            for y in 0..count {
                for x in 0..count {
                    let sx = (((x as f64 + 0.5) / count as f64) * image.width() as f64) as u32;
                    let sy = (((y as f64 + 0.5) / count as f64) * image.height() as f64) as u32;
                    let p = image.get_pixel(sx.min(image.width() - 1), sy.min(image.height() - 1));
                    if p[3] == 0 {
                        continue;
                    }
                    let point = Pt { x: at.x + (x as f64 - count as f64 / 2.) * pixel, y: at.y + (y as f64 - count as f64 / 2.) * pixel };
                    if blocked_by(point, depth, owner, &near) {
                        occluded += 1;
                        continue;
                    }
                    patches.push((point, pixel, tint, alpha * f32::from(p[3]) / 255.));
                }
            }
        };
        let packets = self.flow.model.packets.clone();
        let mote = self.flow.image(root.join("trail_mote.png"));
        for packet in &packets {
            let profile = &flow::catalogue()[&packet.biome];
            let alpha = packet.alpha(now);
            if alpha <= 0. {
                continue;
            }
            if !packet.traveling(now) {
                if let Some(mote) = &mote {
                    let u = ((now - packet.born) / flow::GATHER).clamp(0., 1.);
                    for i in 0..3 {
                        let angle = i as f64 * std::f64::consts::TAU / 3.;
                        let r = 10. * (1. - u);
                        stamp(
                            mote,
                            Pt { x: packet.route.points[0].x + angle.cos() * r, y: packet.route.points[0].y + angle.sin() * r * 0.7 },
                            0.3,
                            display(flow::packet_tint(profile, 0.)),
                            alpha * 0.3 * (std::f64::consts::PI * u).sin() as f32,
                            packet.depth,
                            &packet.source,
                        );
                    }
                }
                continue;
            }
            let depth = packet.depth + (target.ground.y - packet.depth) * packet.progress;
            let tint = display(flow::packet_tint(profile, packet.progress));
            let haze = if self.settings.atmospheric_veils { 1. - 0.15 * (std::f64::consts::PI * packet.progress).sin() as f32 } else { 1. };
            if let Some(image) = self.flow.image(root.join(&profile.packet)) {
                // A busier island's packets are larger and brighter.
                let strength = f64::from(packet.strength);
                stamp(
                    &image,
                    packet.position,
                    0.65 + 0.3 * strength,
                    tint,
                    alpha * (0.85 + 0.15 * packet.strength) * haze,
                    depth,
                    &packet.source,
                );
            }
            if let Some(mote) = &mote {
                for i in 1..=3 {
                    let at = now - i as f64 * (profile.trail_spacing * 3.2).clamp(0.025, 0.06);
                    if let Some((_, p)) = packet.history.iter().rev().find(|(t, _)| *t <= at) {
                        stamp(
                            mote,
                            *p,
                            0.25 + 0.1 * f64::from(packet.strength),
                            tint,
                            alpha * haze * (0.35 - i as f32 * 0.07),
                            depth,
                            &packet.source,
                        );
                    }
                }
            }
            self.flow.drawn += 1;
        }
        drop(stamp);
        // The ring is clipped to the actual supporting foundation and all foreground art.
        let foundation = self
            .hearth
            .composition
            .decorations
            .iter()
            .find(|d| d.asset.contains("foundation"))
            .and_then(|d| self.hearth.art.0.get(&d.asset).map(|a| (d, a)));
        if let (Some((d, a)), Some(ring)) = (foundation, self.flow.image(root.join("reception_broken_ring.png")))
            && let Some(base) = self.flow.image(self.repo.join("app/assets/hearth").join(&a.path))
        {
            let support = Mask {
                image: base,
                at: Pt { x: d.at[0] - a.anchor[0] * d.scale, y: d.at[1] - a.anchor[1] * d.scale },
                scale: d.scale,
                depth: d.at[1],
                mirror: false,
            };
            let ring_near = around(target.ground, 40., target.ground.y - 1000., "");
            for at in &self.flow.model.arrivals {
                let u = (now - at) / flow::RECEIVE;
                if !(0. ..1.).contains(&u) {
                    continue;
                }
                let radius = 5. + 15. * u;
                for (x, y, p) in ring.enumerate_pixels().filter(|(_, _, p)| p[3] > 0) {
                    let q = Pt { x: target.ground.x + (x as f64 - 8.) * radius / 6., y: target.ground.y + (y as f64 - 8.) * radius / 12. };
                    if support.covers(q) && !blocked_by(q, target.ground.y - 1000., "", &ring_near) {
                        patches.push((
                            q,
                            (radius / 7.).min(1.5),
                            0x70b7ad,
                            0.16 * (std::f64::consts::PI * u).sin() as f32 * f32::from(p[3]) / 255.,
                        ));
                    }
                }
            }
        }
        self.flow.occluded = occluded;
        self.flow.quads = patches.len();
        let cam = self.camera;
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                let ds = window.scale_factor() as f64;
                window.paint_layer(b, |window| {
                    for (p, width, tint, alpha) in &patches {
                        let point = cam.world_point(*p);
                        let x = (point.x * ds).round() / ds;
                        let y = (point.y * ds).round() / ds;
                        let side = (width * cam.zoom * ds).round().max(1.) / ds;
                        window.paint_quad(fill(
                            Bounds::new(point_px(b.origin, x, y), size_px(side, side)),
                            gpui::rgba((*tint << 8) | ((*alpha * 255.).clamp(0., 255.) as u32)),
                        ));
                    }
                });
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}
fn point_px(origin: gpui::Point<Pixels>, x: f64, y: f64) -> gpui::Point<Pixels> {
    gpui::point(origin.x + px(x as f32), origin.y + px(y as f32))
}
