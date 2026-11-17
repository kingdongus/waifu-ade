//! Persistent anchored biome pillars and the existing confirmed-work transport.
use crate::hub::{HubView, pixels};
use companion_hub::world::{Member, Pt};
use companion_hub::{
    pillars,
    resonance::{Activity, Catalogue, Resonance},
};
use gpui::prelude::*;
use gpui::{AnyElement, Window, div};
use std::{
    collections::{BTreeMap, HashMap},
    path::PathBuf,
    rc::Rc,
};

pub(super) struct Spires {
    pub art: Catalogue,
    pub model: Resonance,
    pub connected: bool,
    pub activity: HashMap<String, Activity>,
    pub work: HashMap<String, usize>,
    pub pillars: BTreeMap<String, pillars::State>,
    saved: BTreeMap<String, pillars::Settled>,
    pub budgets: BTreeMap<String, usize>,
    pub particles_drawn: usize,
    pub drawn: usize,
    pub flights: u64,
    last_step: Option<u64>,
    departures: HashMap<String, u64>,
    home: PathBuf,
    /// The opaque pixels of scenery that hid a particle, by the scenery's asset.
    masks: HashMap<String, Option<image::RgbaImage>>,
    /// Each biome's particle sprites as files, joined once: a pillar draws dozens in every frame.
    sprites: HashMap<String, Rc<Vec<PathBuf>>>,
}
/// Scenery in island-local coordinates, with an unprojected ground depth.
pub(super) struct Occluder<'a> {
    /// The scenery's image, under the mod's folder: read only if a particle is behind it.
    pub asset: &'a str,
    pub at: Pt,
    pub width: f64,
    pub height: f64,
    pub depth: f64,
    pub mirror: bool,
}
impl Spires {
    pub fn new(home: &std::path::Path) -> Self {
        let saved = std::fs::read(home.join("biome-pillars.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self {
            art: Catalogue::bundled(),
            model: Resonance::default(),
            connected: false,
            activity: HashMap::new(),
            work: HashMap::new(),
            pillars: BTreeMap::new(),
            saved,
            budgets: BTreeMap::new(),
            particles_drawn: 0,
            drawn: 0,
            flights: 0,
            last_step: None,
            departures: HashMap::new(),
            home: home.to_owned(),
            masks: HashMap::new(),
            sprites: HashMap::new(),
        }
    }
    fn save(&self) {
        let path = self.home.join("biome-pillars.json");
        let temp = self.home.join("biome-pillars.json.tmp");
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            // Debug islands are never written down.
            let kept: BTreeMap<_, _> = self.saved.iter().filter(|(project, _)| !super::debug_islands::is_debug(project)).collect();
            std::fs::write(&temp, serde_json::to_vec(&kept)?)?;
            std::fs::rename(temp, path)?;
            Ok(())
        })();
        if let Err(error) = result {
            eprintln!("Could not save biome pillar stages: {error}");
        }
    }
    pub fn core(&self, project: &str, biome: &str, anchor: Pt) -> Pt {
        if let Some(art) = pillars::catalogue().get(biome) {
            let fallback = pillars::State::default();
            let p = self.pillars.get(project).unwrap_or(&fallback).core(art);
            return Pt { x: anchor.x + p[0], y: anchor.y + p[1] };
        }
        self.art.get(biome).map_or(anchor, |a| a.emission(anchor))
    }
    pub fn sync_activity(&mut self, members: &[Member], encounters: &companion_hub::combat::Encounters) {
        use companion_hub::combat::State;
        self.activity.clear();
        self.work.clear();
        for m in members {
            let state = encounters.active.get(&m.key()).map(|e| e.state);
            let next =
                if matches!(state, Some(State::Waiting | State::NeedsInput | State::Blocked)) || m.state.as_deref() == Some("blocked") {
                    Activity::Waiting
                } else if m.state.as_deref() == Some("working") && !state.is_some_and(State::ended) {
                    Activity::Working
                } else {
                    Activity::Idle
                };
            if next == Activity::Working {
                *self.work.entry(m.project.clone()).or_default() += 1;
            }
            let entry = self.activity.entry(m.project.clone()).or_default();
            if next == Activity::Working || (*entry == Activity::Idle && next == Activity::Waiting) {
                *entry = next;
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        project: &str,
        biome: &str,
        root: &std::path::Path,
        images: &mut pixels::PixelImages,
        anchor: Pt,
        zoom: f64,
        origin: Pt,
        projection: f64,
        emission: bool,
        reduced: bool,
        blockers: &[Occluder],
        scenery: &std::path::Path,
        window: &Window,
    ) -> AnyElement {
        let Some(art) = pillars::catalogue().get(biome) else { return div().into_any_element() };
        self.drawn += 1;
        let fallback = pillars::State::default();
        let state = self.pillars.get(project).unwrap_or(&fallback);
        let root = root.join(biome);
        let point = |offset: [f64; 2]| Pt { x: (anchor.x - offset[0]) * zoom, y: (anchor.y - offset[1]) * zoom };
        let budget = self.budgets.get(project).copied().unwrap_or(0);
        let mut particles = pillars::particles(project, state, art, budget, projection, reduced);
        // Scenery can occlude an orbit's back half even though the elevated particle has a
        // smaller screen y. Use ground depth and the actual opaque pixels of the scenery.
        for b in blockers {
            if !particles.iter().any(|p| {
                p.depth < b.depth
                    && anchor.x + p.x >= b.at.x
                    && anchor.x + p.x < b.at.x + b.width
                    && anchor.y + p.y >= b.at.y
                    && anchor.y + p.y < b.at.y + b.height
            }) {
                continue;
            }
            // Read once, also when it cannot be read: a frame is no place to try a file again.
            if !self.masks.contains_key(b.asset) {
                self.masks.insert(b.asset.to_string(), image::open(scenery.join(b.asset)).ok().map(|image| image.into_rgba8()));
            }
            let Some(Some(mask)) = self.masks.get(b.asset) else { continue };
            let scale = b.width / mask.width() as f64;
            particles.retain(|p| {
                if p.depth >= b.depth {
                    return true;
                }
                let mut x = ((anchor.x + p.x - b.at.x) / scale).floor() as i32;
                let y = ((anchor.y + p.y - b.at.y) / scale).floor() as i32;
                if b.mirror {
                    x = mask.width() as i32 - 1 - x;
                }
                x < 0 || y < 0 || x >= mask.width() as i32 || y >= mask.height() as i32 || mask.get_pixel(x as u32, y as u32)[3] < 80
            });
        }
        self.particles_drawn += particles.len();
        if !self.sprites.contains_key(biome) {
            self.sprites.insert(biome.to_string(), Rc::new(art.particles.iter().map(|sprite| root.join(&sprite.path)).collect()));
        }
        let sprites = self.sprites[biome].clone();
        let mut quads = vec![];
        let draw_particles = |quads: &mut Vec<pixels::Quad>, images: &mut pixels::PixelImages, front: bool| {
            for p in particles.iter().filter(|p| (p.depth >= 0.) == front) {
                let sprite = &art.particles[p.art];
                quads.extend(
                    images
                        .file_quad(
                            &sprites[p.art],
                            point([sprite.pivot_px[0] - p.x, sprite.pivot_px[1] - p.y]),
                            sprite.size_px[0] as f64 * zoom,
                            origin,
                            window,
                        )
                        .map(|q| q.faded(p.alpha)),
                );
            }
        };
        draw_particles(&mut quads, images, false);
        let gain = if emission { state.core_gain(&art.profile) } else { 0. };
        // Quantize radiance to bound the image cache while density fades.
        let gain = (gain * 32.).round() / 32.;
        if !state.transitioning() {
            let stage = &art.stages[state.settled.stage];
            let material = companion_hub::idle_illumination::Material {
                mask: emission.then(|| root.join(&stage.emission_path).to_string_lossy().into_owned()),
                emission: companion_hub::idle_illumination::energy(&art.profile.lighting.tint, gain),
                ..Default::default()
            };
            quads.extend(images.idle_quad(
                &root.join(&stage.path),
                material,
                point(stage.anchor_px),
                stage.size_px[0] as f64 * zoom,
                origin,
                window,
            ));
        } else {
            // Bodies use their own anchor and dimensions; the occupied foundation is drawn once.
            for (index, weight) in state.weights(&art.profile) {
                if weight <= 0. {
                    continue;
                }
                let stage = &art.stages[index];
                let material = companion_hub::idle_illumination::Material {
                    mask: emission.then(|| root.join(&stage.emission_path).to_string_lossy().into_owned()),
                    emission: companion_hub::idle_illumination::energy(&art.profile.lighting.tint, gain),
                    ..Default::default()
                };
                let offset = std::array::from_fn(|i| (stage.anchor_px[i] - stage.body_anchor_px[i]) as i32);
                quads.extend(
                    images
                        .idle_body_quad(
                            &root.join(&stage.body_path),
                            &root.join(&stage.emission_path),
                            offset,
                            material,
                            point(stage.body_anchor_px),
                            stage.body_size_px[0] as f64 * zoom,
                            origin,
                            window,
                        )
                        .map(|q| q.faded(weight)),
                );
            }
            quads.extend(images.file_quad(
                &root.join(&art.foundation.path),
                point(art.foundation.anchor_px),
                art.foundation.size_px[0] as f64 * zoom,
                origin,
                window,
            ));
        }
        let out = div().absolute().size_0().child(pixels::batch_scaled(Rc::new(quads), 1.));
        let mut front = vec![];
        draw_particles(&mut front, images, true);
        // All actors, labels and combat feedback are painted after this island-local layer.
        out.child(pixels::batch_scaled(Rc::new(front), 1.)).into_any_element()
    }
}

impl HubView {
    pub(super) fn pillar_diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"drawn":self.spires.drawn,"particles":self.spires.particles_drawn,
            "budget":self.spires.budgets.values().sum::<usize>(),
            "islands":self.spires.pillars.iter().map(|(id, p)| {
                let biome = &self.biome_of(id).id;
                let art = &pillars::catalogue()[biome];
                serde_json::json!({"id":id,"biome":biome,"stage":p.settled.stage,"transition":p.transitioning(),
                    "weights":p.weights(&art.profile),"core":p.core(art),"structural":p.structural,"activity":p.activity,
                    "density":p.density,"requested_particles":p.count(&art.profile),"time":p.seconds})
            }).collect::<Vec<_>>()})
    }
    fn advance_pillars(&mut self, now: u64) {
        let dt = self.spires.last_step.replace(now).map_or(0., |last| now.saturating_sub(last) as f64 / 1000.);
        if !self.visible || !self.watched {
            return;
        }
        let Some(layout) = &self.layout else { return };
        let mut changed = false;
        let mut visible = vec![];
        for island in &layout.projects {
            let biome = self.biome_of(&island.project).id.clone();
            let Some(art) = pillars::catalogue().get(&biome) else { continue };
            let saved = self.spires.saved.get(&island.project).copied().unwrap_or_default();
            let state = self.spires.pillars.entry(island.project.clone()).or_insert_with(|| pillars::State::restore(saved));
            let present = self.lifecycle.present(&island.project);
            let input = if !present {
                Some(0.)
            } else if self.spires.connected {
                Some(companion_hub::resonance_flow::activity(*self.spires.work.get(&island.project).unwrap_or(&0)))
            } else {
                None
            };
            if state.step(input, dt, &art.profile) {
                self.spires.saved.insert(island.project.clone(), state.settled);
                changed = true;
            }
            if present && self.camera.island_visible(island, self.viewport) {
                let p = self.camera.world_point(Pt { x: island.x, y: island.y });
                let distance = (p.x - self.viewport.width / 2.).hypot(p.y - self.viewport.height / 2.);
                visible.push((island.project.clone(), state.count(&art.profile), distance));
            }
        }
        self.spires.pillars.retain(|id, _| layout.projects.iter().any(|t| &t.project == id));
        self.spires.departures.retain(|id, _| layout.projects.iter().any(|t| &t.project == id));
        visible.sort_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        self.spires.budgets = pillars::budgets(visible.iter().map(|(id, count, _)| (id.as_str(), *count)));
        if changed {
            self.spires.save();
        }
    }
    pub(super) fn advance_spires(&mut self, now: u64) {
        self.advance_pillars(now);
        for release in self.spires.model.advance(now) {
            if self.settings.reduced_motion || !self.visible || !self.spires.connected {
                continue;
            }
            let Some(t) = self.layout.as_ref().and_then(|l| l.projects.iter().find(|t| t.project == release.project)) else { continue };
            if self.spires.departures.get(&release.project).is_some_and(|last| release.at.saturating_sub(*last) < 3000) {
                continue;
            }
            let from = self.spires.core(&release.project, &self.biome_of(&t.project).id, Pt { x: t.x, y: t.y });
            if self.hearth.energy.send(&release.id, from, release.at) {
                // The beam flares when the wisp lands.
                self.hearth.beam.flare((release.at + companion_hub::hearth::Energy::FLIGHT_MS) as f64 / 1000.);
                self.spires.departures.insert(release.project.clone(), release.at);
                self.spires.flights += 1;
            }
        }
    }
}
