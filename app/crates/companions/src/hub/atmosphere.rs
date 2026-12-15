//! One bounded, unlit background pass; original density textures stay on the GPU.
use crate::hub::{HubView, size_px};
use companion_hub::atmosphere::{self as model, Identity};
use companion_hub::world::{Camera, Pt};
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, Window, canvas, div, point, px};
use image::Frame;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Instant;

pub(super) struct Atmosphere {
    identity: Identity,
    images: HashMap<String, Arc<gpui::RenderImage>>,
    last: Instant,
    seconds: f64,
    static_center: Option<(Pt, f64)>,
    visible: HashMap<String, f32>,
    samples: Vec<model::Instance>,
    pub count: usize,
    pub bytes: usize,
    pub update_us: u64,
}
impl Atmosphere {
    pub fn diagnostic(&self) -> serde_json::Value {
        let instances: Vec<_> = self
            .samples
            .iter()
            .map(|i| serde_json::json!({"id":i.id,"file":i.file,"bounds":i.bounds,"layer":i.layer,"opacity":i.opacity,"sky":i.sky}))
            .collect();
        serde_json::json!({"seed":self.identity.seed,"seconds":self.seconds,"instances":instances,"masks":[],"bytes":self.bytes,"update_us":self.update_us})
    }
    pub fn new(home: &std::path::Path) -> Self {
        let path = home.join("background-depth-v1.json");
        let identity = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Identity>(&b).ok())
            .filter(|i| i.version == 1 && i.reference.iter().all(|v| v.is_finite()))
            .unwrap_or_default();
        if !path.exists() {
            let _ = std::fs::create_dir_all(home);
            if let Ok(data) = serde_json::to_vec(&identity) {
                let _ = std::fs::write(path, data);
            }
        }
        Self {
            identity,
            images: HashMap::new(),
            last: Instant::now(),
            seconds: 0.,
            static_center: None,
            visible: HashMap::new(),
            samples: vec![],
            count: 0,
            bytes: 0,
            update_us: 0,
        }
    }
}
impl HubView {
    pub(super) fn atmosphere(&mut self, _window: &Window) -> AnyElement {
        let started = Instant::now();
        let enabled = self.settings.background_depth || self.sky.enabled;
        let state = &mut self.atmosphere;
        let elapsed = state.last.elapsed().as_secs_f64();
        state.last = Instant::now();
        if !enabled {
            state.count = 0;
            state.samples.clear();
            state.update_us = 0;
            return div().into_any_element();
        }
        let still = self.settings.reduced_motion || self.settings.static_background;
        let dt = if elapsed < 0.25 { elapsed } else { 0. };
        if !still && self.watched && self.visible {
            state.seconds += dt;
        }
        let view = self.viewport;
        let camera = if still {
            let (center, z) = *state
                .static_center
                .get_or_insert_with(|| (self.camera.screen_point(Pt { x: view.width / 2., y: view.height / 2. }), self.camera.zoom));
            Camera { x: center.x * z - view.width / 2., y: center.y * z - view.height / 2., zoom: z }
        } else {
            state.static_center = None;
            self.camera
        };
        // Background art is already behind terrain, scenery, and actors in the scene.
        // Do not erase it using their bounding boxes: transparent padding, gaps in
        // arches, and the space above an island must reveal continuous background.
        let mut undersides = vec![];
        let cam = self.camera;
        for d in self.hearth.composition.decorations.iter().filter(|d| d.stage <= self.hearth.stage() && d.asset.contains("foundation")) {
            if let Some(a) = self.hearth.art.0.get(&d.asset) {
                let r = a.bounds_at(d.at, d.scale);
                let p = cam.world_point(Pt { x: r[0], y: r[3] });
                let q = cam.world_point(Pt { x: r[2], y: r[3] });
                undersides.push([p.x, p.y - 45., q.x, q.y + 100.]);
            }
        }
        for t in self.layout.iter().flat_map(|l| &l.projects) {
            if let Some(terrain) = self.landscape.ready.get(&t.project) {
                let r = &terrain.raster;
                let x = t.x - t.r + r.origin[0];
                let bottom = t.y - t.r + r.origin[1] + r.size[1] as f64 * r.pixel_size;
                let p = cam.world_point(Pt { x, y: bottom });
                let q = cam.world_point(Pt { x: x + r.size[0] as f64 * r.pixel_size, y: bottom });
                undersides.push([p.x, p.y - 40., q.x, q.y + 100.]);
            }
        }
        let daylight = self.lighting.daylight();
        let preferred = state.visible.keys().cloned().collect();
        let mut instances =
            model::instances_preferring(state.identity, camera, view, state.seconds, daylight, self.settings.atmospheric_veils, &preferred);
        instances.retain(|i| {
            i.layer != 5
                || (self.layout.as_ref().is_none_or(|l| l.projects.len() <= 3)
                    && undersides.iter().any(|r| {
                        let x = i.bounds[0] + i.bounds[2] / 2.;
                        let y = i.bounds[1] + i.bounds[3] / 2.;
                        x >= r[0] && x <= r[2] && y >= r[1] && y <= r[3]
                    }))
        });
        if !self.settings.background_depth {
            instances.clear();
        }
        if self.sky.enabled {
            // Replace legacy veils, retaining landmarks and the original rear mist once.
            instances.retain(|i| !matches!(i.layer, 0 | 1 | 2 | 5));
            instances.extend(companion_hub::sky::extended_instances(self.sky.sample, self.sky.event, camera, view, daylight));
            if !self.settings.background_depth {
                instances.retain(|i| i.layer != 1);
            }
            instances.sort_by_key(|i| i.layer);
        }
        let live: HashSet<_> = instances.iter().map(|i| i.id.clone()).collect();
        state.visible.retain(|id, _| live.contains(id));
        let mut draws = vec![];
        state.samples.clear();
        for mut i in instances {
            if !self.settings.background_depth {
                i.file = match i.file {
                    "sky/moon" => "sky/moon-open",
                    "sky/white" => "sky/white-open",
                    other => other,
                };
            }
            let opacity = state.visible.entry(i.id.clone()).or_insert(if still { 1. } else { 0. });
            *opacity = (*opacity + dt as f32 / 0.45).min(1.);
            if i.file == "sky/clearing" && !state.images.contains_key(i.file) {
                // A finite soft light mask, built once; no dynamic blur or frame readback.
                let mut image = image::RgbaImage::new(384, 216);
                for (x, y, pixel) in image.enumerate_pixels_mut() {
                    let (x, y) = (x as f64 * 5., y as f64 * 5.);
                    let r = ((x - 1110.).powi(2) + (y - 310.).powi(2)).sqrt();
                    let mut alpha = 0.16 * (1. - ((r - 30.) / 890.).clamp(0., 1.)).powi(2);
                    for n in 0..3 {
                        let f = ((y - 40.) / 1040.).clamp(0., 1.);
                        let left = 1300. + 115. * n as f64 + (350. + 280. * n as f64 - 1300. - 115. * n as f64) * f;
                        let right = 1340. + 115. * n as f64 + (620. + 280. * n as f64 - 1340. - 115. * n as f64) * f;
                        let edge = ((x - left).min(right - x) / 18.).clamp(0., 1.);
                        alpha += (0.035 - 0.006 * n as f64) * edge * edge * (3. - 2. * edge);
                    }
                    // To nothing at every border: an edge left at even a few percent shows as a straight line
                    // across the sky, a box that comes and goes with the clearing.
                    let border = (x.min(1915. - x).min(y).min(1075. - y) / 120.).clamp(0., 1.);
                    alpha *= border * border * (3. - 2. * border);
                    *pixel = image::Rgba([255, 255, 255, (alpha.min(1.) * 255.) as u8]);
                }
                state.bytes += image.as_raw().len();
                state.images.insert(i.file.into(), Arc::new(gpui::RenderImage::new(vec![Frame::new(image)])));
            }
            if !state.images.contains_key(i.file)
                && let Some(mut rgba) = companion_hub::sky::textures::build(i.file, &self.repo.join("app/assets/atmosphere"))
            {
                state.bytes += rgba.as_raw().len();
                for p in rgba.pixels_mut() {
                    p.0.swap(0, 2);
                }
                state.images.insert(i.file.into(), Arc::new(gpui::RenderImage::new(vec![Frame::new(rgba)])));
            }
            if !state.images.contains_key(i.file)
                && let Ok(image) = image::open(self.repo.join("app/assets/atmosphere").join(i.file))
            {
                let mut rgba = image.into_rgba8();
                state.bytes += rgba.as_raw().len();
                for p in rgba.pixels_mut() {
                    p.0.swap(0, 2);
                }
                state.images.insert(i.file.into(), Arc::new(gpui::RenderImage::new(vec![Frame::new(rgba)])));
            }
            if let Some(image) = state.images.get(i.file) {
                i.opacity *= *opacity;
                let tint = if i.layer == 2 && !i.id.starts_with("sky-") {
                    // Match the existing void gradient at the fog's center.
                    let t = ((i.bounds[1] + i.bounds[3] / 2.) / view.height).clamp(0., 1.) as f32;
                    [(8. + 15. * t) / 255., (14. + 7. * t) / 255., (25. + 12. * t) / 255.]
                } else {
                    i.tint
                };
                draws.push((i.bounds, image.clone(), [tint[0], tint[1], tint[2], i.opacity], i.nearest, i.sky));
                state.samples.push(i);
            }
        }
        state.count = draws.len();
        state.update_us = started.elapsed().as_micros() as u64;
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                // Explicitly clear legacy protection, including any retained scene state.
                window.paint_world_background(gpui::WorldBackground::default());
                for (r, image, tint, nearest, effect) in &draws {
                    let bounds = Bounds::new(point(b.origin.x + px(r[0] as f32), b.origin.y + px(r[1] as f32)), size_px(r[2], r[3]));
                    window.paint_layer(bounds, |window| {
                        let _ = window.paint_sky_image(bounds, image.clone(), *tint, *nearest, *effect);
                    });
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}
