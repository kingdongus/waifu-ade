//! Adapter from authored scenery/confirmed-work effects to GPUI's lightmap.
use crate::hub::{HubView, epoch_ms, rgba};
use companion_hub::hearth;
use companion_hub::lighting::{self as model, Ambient, Config, Source};
use companion_hub::world::Pt;
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, Window, canvas, div, fill, point, px, size};
use std::sync::Arc;
use std::sync::atomic::Ordering::Relaxed;
use std::time::Instant;

pub(super) struct Lighting {
    pub config: Config,
    ambient: Ambient,
    clock_target: Option<[f32; 3]>,
    pub stats: Arc<gpui::WorldLightingStats>,
    pub now: u64,
    count: usize,
    size: [u32; 2],
    build_us: u64,
    moving: bool,
}
impl Lighting {
    pub fn new() -> Self {
        let config = std::fs::read_to_string(crate::ui::repo().join("app/assets/lighting.json"))
            .ok()
            .and_then(|s| Config::parse(&s).ok())
            .unwrap_or_else(Config::bundled);
        Self {
            config,
            ambient: Ambient::default(),
            clock_target: None,
            stats: Arc::default(),
            now: 0,
            count: 0,
            size: [0; 2],
            build_us: 0,
            moving: false,
        }
    }
    pub fn daylight(&self) -> f32 {
        let a = self.ambient.sample(epoch_ms() as u64);
        ((a[0] + a[1] + a[2]) / 3. - 0.25).clamp(0., 0.75) / 0.75
    }
    pub fn animating(&self) -> bool {
        self.moving || self.ambient.transitioning(epoch_ms() as u64)
    }
    pub fn diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"ambient":self.ambient.sample(self.now),"clock_target":self.clock_target})
    }
    pub fn debug(&self) -> String {
        let s = &self.stats;
        let frames = s.frames.load(Relaxed);
        format!(
            "lights={} lightmap={}x{} light_build_us={} light_cpu_us={} light_gpu_us={} light_gpu_avg_us={} world_gpu_us={} light_allocs={} light_reused={}",
            self.count,
            self.size[0],
            self.size[1],
            self.build_us,
            s.cpu_us.load(Relaxed),
            s.gpu_us.load(Relaxed),
            s.gpu_total_us.load(Relaxed) / frames.max(1),
            s.frame_gpu_us.load(Relaxed),
            s.texture_allocations.load(Relaxed),
            s.reused_frames.load(Relaxed)
        )
    }
}

impl HubView {
    pub fn enable_lighting_scene(&mut self, cx: &mut Context<Self>) {
        if crate::SELFTEST.load(Relaxed) {
            self.lighting_scene = true;
            self.redraw(cx);
        }
    }
    /// The same finite Energy model as real confirmed completions; only exposed
    /// through the isolated selftest scene, with no accounting/session mutation.
    pub fn demo_lighting_wisp(&mut self) {
        if crate::SELFTEST.load(Relaxed) {
            self.hearth.energy.send("lighting-proof", Pt { x: -405., y: -145. }, epoch_ms() as u64);
        }
    }
    pub fn lighting_debug(&self) -> String {
        format!("{}{}", self.lighting.debug(), self.satellites.ecology_debug())
    }
    pub(super) fn world_lighting(&mut self, window: &Window) -> AnyElement {
        let started = Instant::now();
        let now = epoch_ms() as u64;
        let previous_now = self.lighting.now;
        self.lighting.now = now;
        let settings = &self.settings.lighting;
        if !settings.enabled {
            self.lighting.count = 0;
            self.lighting.size = [0; 2];
            self.lighting.moving = false;
            return div().into_any_element();
        }
        let still = self.settings.reduced_motion || settings.frozen;
        let config = &self.lighting.config;
        if settings.system_clock {
            if !still || self.lighting.clock_target.is_none() {
                self.lighting.clock_target = Some(config.clock_ambient(local_clock_hour()));
            }
            let target = self.lighting.clock_target.unwrap().map(|n| n * settings.brightness as f32 / 100.);
            if previous_now == 0 || still {
                self.lighting.ambient.set(target, now, 0);
            } else {
                self.lighting.ambient.follow(target, now, now.saturating_sub(previous_now) as f64 / 1000.);
            }
        } else {
            self.lighting.clock_target = None;
            let target = config.presets[&settings.preset].map(|n| n * settings.brightness as f32 / 100.);
            self.lighting.ambient.set(target, now, if still { 0 } else { config.transition_ms });
        }
        let mut ambient = self.lighting.ambient.sample(now);
        let pass = debug_pass();
        if pass == "spill" || pass == "emission" {
            ambient = [0.; 3];
        }
        if pass == "base" {
            ambient = [1.; 3];
        }
        // Idle illumination adds owner-local materials. It must never remove or
        // dim the existing Beacon, entrances, spires, or biome light sources.
        let mut sources: Vec<Source> = vec![];
        let composition = &self.hearth.composition;
        if !settings.ambient_only && !["ambient", "emission", "base"].contains(&pass.as_str()) {
            for b in &composition.buildings {
                if let Some((_, threshold)) = model::resting_entrance(&b.sprite) {
                    let sprite = &self.hearth.art.0[&b.sprite];
                    let at = sprite.point_at(b.at, b.scale, threshold);
                    let mut light = config.source("window", format!("sanctuary:{}", b.target.id()), at, now, true, 3);
                    light.radius *= b.scale;
                    light.depth_scale = 0.5;
                    sources.push(light);
                }
            }
            let shaft = self.hearth.shaft(now);
            let (_, pulse) = self.hearth.energy.frame(now, false);
            let base = composition.buildings.iter().find(|b| b.target == hearth::Target::Beacon).unwrap();
            let mut beacon = config.source("beacon", "beacon".into(), Pt { x: base.at[0], y: base.at[1] }, now, true, 3);
            let frame = self.hearth.growth_frame(now);
            // The beam over it lights the Hearth as far and as brightly as the party is busy, with no cap,
            // and more for the moment a turn of work ends well.
            let beam = self.hearth.beam.level();
            // In Ubermode the beam is red, and so is the light it casts; with no beam the Beacon's light stays its own.
            let uber = self.uber_gain() * (beam * 2.).min(1.);
            beacon.colour = if uber > 0. {
                model::light_tint(&format!("#{:06X}", hearth::skybeam::tint(uber).body))
            } else {
                model::light_tint("#70B7AD")
            };
            // No flare where there is none to see: under reduced motion, or with the beam gone.
            let flare =
                if self.settings.reduced_motion { 0. } else { f64::from(self.hearth.beam.flaring(now as f64 / 1000.)) * beam.min(1.) };
            beacon.radius *= 1. + 0.25 * frame.intensity + 0.18 * beam;
            beacon.depth_scale = 0.5;
            beacon.intensity *= (1. + 0.46 * frame.intensity + 0.22 * beam + pulse * 0.4 + flare * 0.5) as f32;
            sources.push(beacon);
            if !self.settings.reduced_motion {
                for (id, at, alpha) in self.hearth.energy.lights(shaft, now) {
                    let mut source = config.source("wisp", format!("wisp:{id}"), at, now, still, 5);
                    source.colour = model::light_tint("#70B7AD");
                    source.radius = 24.;
                    source.intensity *= alpha * 0.4;
                    sources.push(source);
                }
            }
            if let Some(layout) = &self.layout {
                for island in &layout.projects {
                    let biome = &self.biome_of(&island.project).id;
                    if let Some(spire) = self.spires.art.get(biome) {
                        let pillar = companion_hub::pillars::catalogue().get(biome);
                        let response = pillar.map_or(0.33, |a| {
                            self.spires.pillars.get(&island.project).map_or(a.profile.lighting.idle_core_gain, |p| p.core_gain(&a.profile))
                        });
                        let mut source = config.source(
                            "spire",
                            format!("spire:{}", island.project),
                            Pt { x: island.x, y: island.y },
                            now,
                            still,
                            if response > 0.4 { 4 } else { 2 },
                        );
                        source.colour = model::light_tint(
                            companion_hub::pillars::catalogue()
                                .get(biome)
                                .map_or(spire.colour.as_str(), |a| a.profile.lighting.tint.as_str()),
                        );
                        source.intensity *= (1. + (response - 0.33).max(0.) * 2.2) * self.lifecycle.props(&island.project);
                        source.radius = source.radius.min(island.r * 0.4);
                        source.depth_scale = self.satellites.projection.0 as f32;
                        sources.push(source);
                    }
                    if let (Some(rules), Some((_, plan))) = (config.biomes.get(biome), self.plans.get(&island.project)) {
                        for d in &plan.decorations {
                            for rule in rules {
                                if !d.asset.contains(&rule.contains) {
                                    continue;
                                }
                                let at = Pt {
                                    x: island.x - plan.radius + d.placed.x + d.placed.w * rule.anchor[0],
                                    y: island.y + (d.placed.foot_y - plan.radius) * self.satellites.projection.0 + d.placed.y
                                        - d.placed.foot_y
                                        + d.placed.h * rule.anchor[1],
                                };
                                let mut source = config.source(&rule.profile, format!("{}:{}", island.project, d.zone), at, now, still, 0);
                                source.intensity *= self.lifecycle.props(&island.project);
                                sources.push(source);
                            }
                        }
                    }
                }
            }
            if settings.test_light && lighting_lab() {
                let mut source = config.source("wisp", "lab".into(), Pt { x: -180., y: -115. }, now, true, 10);
                source.radius = settings.test_radius as f64;
                source.intensity = settings.test_intensity as f32 / 100.;
                sources.push(source);
            }
        }
        sources.retain(|s| s.intensity > 0.0001 && emitter_enabled(&s.id));
        let cam = self.camera;
        let view = self.viewport;
        model::select(&mut sources, cam, view, settings.max_lights as usize);
        self.lighting.count = sources.len();
        self.lighting.moving = !still && (!sources.is_empty() || settings.system_clock);
        let stats = self.lighting.stats.clone();
        let resolution = settings.resolution as f32 / 100.;
        let window_size = window.viewport_size();
        self.lighting.size = [
            (f32::from(window_size.width) * window.scale_factor() * resolution).ceil() as u32,
            (f32::from(window_size.height) * window.scale_factor() * resolution).ceil() as u32,
        ];
        let debug = settings.debug && lighting_lab();
        self.lighting.build_us = started.elapsed().as_micros() as u64;
        // Paint gets the actual Hub origin, including tab-bar/split offsets.
        // This metadata is replayed with retained GPUI paint operations.
        let sky = self.sky.sample;
        let sky_enabled = self.sky.enabled && !["emission", "spill", "base"].contains(&pass.as_str());
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, _| {
                let d = window.scale_factor();
                let lights = sources
                    .iter()
                    .map(|s| {
                        let p = cam.world_point(s.at);
                        gpui::WorldLight {
                            position: [(f64::from(bounds.origin.x) + p.x) as f32 * d, (f64::from(bounds.origin.y) + p.y) as f32 * d],
                            radius: (s.radius * cam.zoom) as f32 * d,
                            intensity: s.intensity,
                            color: [s.colour[0], s.colour[1], s.colour[2], s.depth_scale],
                        }
                    })
                    .collect();
                window.paint_world_lighting(gpui::WorldLighting {
                    sky_coordinates: [
                        (cam.x * 2. / cam.zoom + 960.) as f32 - f32::from(bounds.origin.x) * 2. / cam.zoom as f32,
                        (cam.y * 2. / cam.zoom + 540.) as f32 - f32::from(bounds.origin.y) * 2. / cam.zoom as f32,
                        2. / (cam.zoom as f32 * d),
                        0.,
                    ],
                    sky: [
                        (-700. + (sky.t - 19.) / 37. * 3300.) as f32,
                        sky.shadow as f32,
                        sky.clearing as f32,
                        if sky_enabled { 1. } else { 0. },
                    ],
                    ambient,
                    lights,
                    resolution,
                    stats: stats.clone(),
                });
                if debug {
                    for source in &sources {
                        let p = cam.world_point(source.at);
                        let r = source.radius * cam.zoom;
                        window.paint_quad(
                            fill(
                                Bounds::new(
                                    point(bounds.origin.x + px((p.x - r) as f32), bounds.origin.y + px((p.y - r) as f32)),
                                    size(px((2. * r) as f32), px((2. * r) as f32)),
                                ),
                                rgba(0xffffff, 0.015),
                            )
                            .corner_radii(px(r as f32))
                            .border_widths(px(1.))
                            .border_color(rgba(0xffdb76, 0.6)),
                        );
                    }
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}

pub(crate) fn lighting_lab() -> bool {
    crate::SELFTEST.load(Relaxed) || std::env::var_os("WAIFU_LIGHTING_DEBUG").is_some()
}

/// Isolated review switches, never persisted or used outside the lighting lab.
pub(super) fn debug_pass() -> String {
    if lighting_lab() { std::env::var("WAIFU_LIGHTING_PASS").unwrap_or_default() } else { String::new() }
}
pub(super) fn emitter_enabled(id: &str) -> bool {
    !lighting_lab() || std::env::var("WAIFU_LIGHTING_EMITTER").map_or(true, |selected| selected == id)
}
pub(super) fn emission_enabled(settings: &companion_state::settings::LightingSettings, id: &str) -> bool {
    settings.enabled && !settings.ambient_only && emitter_enabled(id) && !["ambient", "spill", "base"].contains(&debug_pass().as_str())
}

/// Read the OS timezone on every sample so DST and timezone changes are reflected.
pub(super) fn local_clock_hour() -> f64 {
    use chrono::Timelike;
    if cfg!(feature = "selftest")
        && let Ok(value) = std::env::var("WAIFU_TEST_CLOCK_HOUR")
        && let Ok(hour) = value.parse::<f64>()
    {
        return hour;
    }
    let now = chrono::Local::now();
    now.hour() as f64 + now.minute() as f64 / 60. + now.second() as f64 / 3600.
}
