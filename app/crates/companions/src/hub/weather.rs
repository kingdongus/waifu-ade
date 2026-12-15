//! Island-owned weather. Coverage masks are cached; only bounded particles move each frame.
use crate::hub::{HubView, size_px};
use companion_hub::world::Pt;
use companion_hub::{weather as model, world};
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Pixels, RenderImage, Window, canvas, div, point, px};
use image::{Frame, RgbaImage};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

/// A turn and half a turn as the particles' motion was written with them: rounded, so a cycle does
/// not quite close. The exact constants would move every particle a little; new code wants `TAU`.
#[allow(clippy::approx_constant)]
const ROUGH_TURN: f64 = 6.28;
#[allow(clippy::approx_constant)]
const ROUGH_HALF_TURN: f64 = 3.14;

pub(super) struct Weather {
    states: BTreeMap<String, model::State>,
    cache: HashMap<String, Surface>,
    assets: HashMap<String, Arc<RgbaImage>>,
    gpu: HashMap<String, Arc<RenderImage>>,
    pivots: HashMap<String, [f64; 2]>,
    /// The biomes whose manifest has been read for its pivots: once, whatever it held.
    manifests: std::collections::HashSet<String>,
    /// The islands' shares of the frame's budgets: worked out once a frame, not once an island.
    shares: Option<Shares>,
    last: Instant,
    saved: Instant,
    path: PathBuf,
    pub drawn: usize,
    pub impacts: usize,
    pub veils: usize,
    pub update_us: u64,
}
/// What each island in view has of the particle, veil and impact budgets, by project.
type Shares = HashMap<String, [usize; 3]>;
/// A particle's image ready to paint: the texture, its size, and the point in it that is placed.
type Sprite = (Arc<RenderImage>, u32, u32, [f64; 2]);
struct Surface {
    key: String,
    radius: f64,
    bytes: usize,
    mist: Arc<RenderImage>,
    banks: Vec<Arc<RenderImage>>,
    damp: Arc<RenderImage>,
    points: Arc<Vec<Receiver>>,
    masks: Arc<Vec<Mask>>,
    support: Arc<Vec<[f64; 2]>>,
    anchor: [f64; 2],
}
#[derive(Clone)]
struct Receiver {
    p: Pt,
    id: u64,
    material: u8,
}
struct Mask {
    image: Arc<RgbaImage>,
    x: f64,
    y: f64,
    scale: f64,
    mirror: bool,
}
impl Mask {
    fn covers(&self, p: Pt) -> bool {
        let mut x = ((p.x - self.x) / self.scale).floor() as i32;
        let y = ((p.y - self.y) / self.scale).floor() as i32;
        if self.mirror {
            x = self.image.width() as i32 - 1 - x;
        }
        x >= 0
            && y >= 0
            && x < self.image.width() as i32
            && y < self.image.height() as i32
            && self.image.get_pixel(x as u32, y as u32)[3] > 24
    }
}
impl Weather {
    pub fn new(home: &std::path::Path) -> Self {
        let path = home.join("weather-v1.json");
        let states = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self {
            states,
            cache: HashMap::new(),
            assets: HashMap::new(),
            gpu: HashMap::new(),
            pivots: HashMap::new(),
            manifests: Default::default(),
            shares: None,
            last: Instant::now(),
            saved: Instant::now(),
            path,
            drawn: 0,
            impacts: 0,
            veils: 0,
            update_us: 0,
        }
    }
    pub fn diagnostic(&self) -> serde_json::Value {
        serde_json::json!({"particles":self.drawn,"impacts":self.impacts,"veils":self.veils,"islands":self.states,"update_us":self.update_us,"mask_bytes":self.cache.values().map(|s|s.bytes).sum::<usize>()})
    }
    fn save(&self) {
        if let Ok(bytes) = serde_json::to_vec(&self.states) {
            let tmp = self.path.with_extension("json.tmp");
            if std::fs::write(&tmp, bytes).is_ok() {
                let _ = std::fs::rename(tmp, &self.path);
            }
        }
    }
    fn asset(&mut self, repo: &std::path::Path, biome: &str, file: &str) -> Option<Arc<RgbaImage>> {
        let key = format!("{biome}/{file}");
        // The manifest is read once: a file it does not list has no pivot, and that is not found
        // out again at every asking. One that could not be read (it is being written) is tried again.
        if !self.manifests.contains(biome) {
            match std::fs::read(repo.join("app/assets/weather").join(biome).join("asset_manifest.json")) {
                Ok(bytes) => {
                    if let Ok(manifest) = serde_json::from_slice::<serde_json::Value>(&bytes) {
                        for a in manifest["assets"].as_array().into_iter().flatten() {
                            if let (Some(path), Some(pivot)) = (a["path"].as_str(), a["pivot_px"].as_array()) {
                                let name = path.rsplit('/').next().unwrap_or(path);
                                self.pivots
                                    .insert(format!("{biome}/{name}"), [pivot[0].as_f64().unwrap_or(0.), pivot[1].as_f64().unwrap_or(0.)]);
                            }
                        }
                        self.manifests.insert(biome.to_string());
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    self.manifests.insert(biome.to_string());
                }
                Err(_) => {}
            }
        }
        if !self.assets.contains_key(&key)
            && model::profiles()[biome].motion == "rain"
            && matches!(file, "rain_short.png" | "weather_particle_00.png")
        {
            let stroke = &model::profiles()[biome].rain_stroke_art_px;
            let pad = stroke.width / 2. + 1.;
            let w = (stroke.dx.abs() + pad * 2.).ceil() as u32;
            let h = (stroke.dy.abs() + pad * 2.).ceil() as u32;
            let mut image = RgbaImage::new(w, h);
            let denom = stroke.dx * stroke.dx + stroke.dy * stroke.dy;
            for (x, y, p) in image.enumerate_pixels_mut() {
                let (x, y) = (x as f64 + 0.5 - pad, y as f64 + 0.5 - pad);
                let t = ((x * stroke.dx + y * stroke.dy) / denom).clamp(0., 1.);
                let d = (x - t * stroke.dx).hypot(y - t * stroke.dy);
                *p = image::Rgba([255, 255, 255, ((stroke.width / 2. + 0.5 - d).clamp(0., 1.) * 255.) as u8]);
            }
            self.pivots.insert(key.clone(), [pad + stroke.dx, pad + stroke.dy]);
            self.assets.insert(key.clone(), Arc::new(image));
        }
        if !self.assets.contains_key(&key) {
            let image = image::open(repo.join("app/assets/weather").join(&key)).ok()?.into_rgba8();
            self.assets.insert(key.clone(), Arc::new(image));
        }
        self.assets.get(&key).cloned()
    }
}
impl Drop for Weather {
    fn drop(&mut self) {
        self.save();
    }
}
fn gpu(mut image: RgbaImage) -> Arc<RenderImage> {
    for p in image.pixels_mut() {
        p.0.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![Frame::new(image)]))
}
impl HubView {
    pub(super) fn prepare_weather(&mut self, reduced: bool) {
        let elapsed = self.weather.last.elapsed().as_secs_f64();
        self.weather.last = Instant::now();
        let active = self.settings.weather && self.watched && self.visible;
        self.weather.drawn = 0;
        // The islands' shares of the budgets are worked out again in each frame, by the first layer drawn.
        self.weather.shares = None;
        self.weather.update_us = 0;
        self.weather.impacts = 0;
        self.weather.veils = 0;
        let Some(layout) = &self.layout else { return };
        self.weather.cache.retain(|id, _| layout.projects.iter().any(|t| &t.project == id));
        for t in &layout.projects {
            let biome = self.biome_of(&t.project).id.clone();
            let p = &model::profiles()[&biome];
            let state = self.weather.states.entry(t.project.clone()).or_insert_with(|| model::State::new(&t.project));
            state.advance_with_duration(
                if active && !reduced { elapsed } else { 0. },
                p,
                self.settings.weather_frequency,
                self.settings.weather_cycle_minutes,
            );
            if p.motion == "drip" {
                state.response = 0.;
            } // No condensation without an authored overhang socket.
        }
        if self.weather.saved.elapsed().as_secs() >= 10 {
            self.weather.save();
            self.weather.saved = Instant::now();
        }
    }
    pub(super) fn weather_layer(&mut self, t: &world::Terrain, reduced: bool, window: &Window) -> AnyElement {
        if !self.settings.weather || self.settings.weather_intensity == 0 {
            return div().into_any_element();
        }
        let started = Instant::now();
        let biome = self.biome_of(&t.project).id.clone();
        let profile = &model::profiles()[&biome];
        let state = *self.weather.states.entry(t.project.clone()).or_insert_with(|| model::State::new(&t.project));
        let Some(cached) = self.landscape.ready.get(&t.project) else {
            return div().into_any_element();
        };
        let Some((_, plan)) = self.plans.get(&t.project) else {
            return div().into_any_element();
        };
        let projection = self.satellites.projection.0;
        let r = plan.radius;
        let seed = plan.seed;
        let plants = self.satellites.plants(&t.project);
        let key = format!("{}:{biome}:{}", cached.generation, plants.iter().map(|(_, _, a)| (a * 8.) as u64).sum::<u64>());
        if self.weather.cache.get(&t.project).is_none_or(|c| c.key != key) {
            let mut masks = vec![];
            for (d, planted_r, _) in plants {
                let path = self.repo.join("app/assets").join(&d.asset);
                // Shared source cache, with the same anchors/mirroring as scenery.
                let k = path.to_string_lossy().to_string();
                if !self.weather.assets.contains_key(&k)
                    && let Ok(i) = image::open(&path)
                {
                    self.weather.assets.insert(k.clone(), Arc::new(i.into_rgba8()));
                }
                if let Some(i) = self.weather.assets.get(&k) {
                    masks.push(Mask {
                        image: i.clone(),
                        x: d.placed.x - planted_r,
                        y: (d.placed.foot_y - planted_r) * projection + d.placed.y - d.placed.foot_y,
                        scale: d.placed.w / i.width() as f64,
                        mirror: d.mirrored,
                    });
                }
            }
            let support = cached.support.clone();
            let anchor = cached.anchor;
            let inside = |p: Pt| companion_hub::satellite::contains_polygon(&support, [anchor[0] + p.x, anchor[1] + p.y]);
            let clear = |p: Pt| !(p.x.abs() < 55. && (-160. ..35.).contains(&p.y)) && !masks.iter().any(|m| m.covers(p));
            let mist_source = self.weather.asset(&self.repo, &biome, "local_mist_low.png");
            let width = (r * 2. / 4.).ceil().clamp(1., 256.) as u32;
            let height = (width as f64 * projection).ceil().max(1.) as u32;
            let mut mist = RgbaImage::new(width, height);
            let mut damp = mist.clone();
            // Cached phase masks translate the finite source inside fixed receiver coverage.
            // Cross-fading adjacent phases avoids moving terrain boundaries or per-frame uploads.
            let mut banks = vec![mist.clone(); 16];
            let shifts: [_; 16] = std::array::from_fn(|n| {
                let angle = n as f64 / 16. * std::f64::consts::TAU;
                (angle.sin() * profile.mist_main_amplitude_art_px, (angle + 0.8).sin() * 10.)
            });
            for y in 0..height {
                let py = ((y as f64 + 0.5) / height as f64 * r * 2. - r) * projection;
                // The centre and its four neighbours use just three scanlines.
                let [row, above, below] = [py, py - 10., py + 10.].map(|y| companion_hub::satellite::polygon_row(&support, anchor[1] + y));
                for x in 0..width {
                    let p = Pt { x: (x as f64 + 0.5) / width as f64 * r * 2. - r, y: py };
                    let ax = anchor[0] + p.x;
                    if !row(ax) || !clear(p) {
                        continue;
                    }
                    let edge = [row(anchor[0] + (p.x - 10.)), row(anchor[0] + (p.x + 10.)), above(ax), below(ax)]
                        .into_iter()
                        .filter(|&inside| inside)
                        .count() as f64
                        / 4.;
                    let coverage = mist_source.as_ref().map_or(0., |i| {
                        let sx = (x as f64 / width as f64 * i.width() as f64) as u32;
                        let sy = (y as f64 / height as f64 * i.height() as f64) as u32;
                        f64::from(i.get_pixel(sx.min(i.width() - 1), sy.min(i.height() - 1))[3]) / 255.
                    });
                    mist.put_pixel(x, y, image::Rgba([255, 255, 255, (coverage * edge * 255.) as u8]));
                    if let Some(i) = &mist_source {
                        for (bank, (dx, dy)) in banks.iter_mut().zip(shifts) {
                            let sx = (x as f64 / width as f64 * i.width() as f64 - dx).floor() as i32;
                            let sy = (y as f64 / height as f64 * i.height() as f64 - dy).floor() as i32;
                            let a = if sx >= 0 && sy >= 0 && sx < i.width() as i32 && sy < i.height() as i32 {
                                i.get_pixel(sx as u32, sy as u32)[3] as f64 * edge
                            } else {
                                0.
                            };
                            bank.put_pixel(x, y, image::Rgba([255, 255, 255, a as u8]));
                        }
                    }
                    if model::receiver(&biome, seed, Pt { x: p.x, y: p.y / projection }) > 0 {
                        damp.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
                    }
                }
            }
            let mut points = vec![];
            let extent = (r / 30.).ceil() as i32;
            for gy in -extent..=extent {
                for gx in -extent..=extent {
                    let id = model::hash(state.seed ^ (gx as u64).wrapping_mul(0x9e3779b9) ^ (gy as u64).wrapping_mul(0x85ebca6b));
                    let p =
                        Pt { x: gx as f64 * 30. + model::unit(id) * 22., y: (gy as f64 * 30. + model::unit(id ^ 23) * 22.) * projection };
                    if !inside(p) || !clear(p) {
                        continue;
                    }
                    // Only exposed receivers: suppress drops under opaque roofs/canopy,
                    // rather than creating a second ground impact below a canopy hit.
                    if (0..18).any(|i| !clear(Pt { x: p.x, y: p.y - i as f64 * 6. })) {
                        continue;
                    }
                    let material = model::receiver(&biome, seed, Pt { x: p.x, y: p.y / projection });
                    points.push(Receiver { p, id, material });
                }
            }
            points.sort_by_key(|p| p.id);
            self.weather.cache.insert(
                t.project.clone(),
                Surface {
                    key,
                    radius: r,
                    bytes: width as usize * height as usize * 4 * 18,
                    mist: gpu(mist),
                    banks: banks.into_iter().map(gpu).collect(),
                    damp: gpu(damp),
                    points: Arc::new(points),
                    masks: Arc::new(masks),
                    support: Arc::new(support),
                    anchor,
                },
            );
        }
        let s = self.camera.zoom;
        // Every island in view shares three budgets, the one nearest the camera's centre first.
        if self.weather.shares.is_none() {
            let mut visible: Vec<_> =
                self.layout.as_ref().unwrap().projects.iter().filter(|i| self.camera.island_visible(i, self.viewport)).collect();
            let center = self.camera.screen_point(Pt { x: self.viewport.width / 2., y: self.viewport.height / 2. });
            visible.sort_by(|a, b| (a.x - center.x).hypot(a.y - center.y).total_cmp(&(b.x - center.x).hypot(b.y - center.y)));
            let requested: Vec<_> = visible
                .iter()
                .map(|i| {
                    model::budget(
                        i.r * i.r * std::f64::consts::PI * projection * s * s,
                        i.r * 2. * s,
                        &model::profiles()[&self.biome_of(&i.project).id],
                        reduced,
                    )
                })
                .collect();
            let (slots, veils, impacts) = (
                model::budgets(&requested, 768),
                model::budgets(&vec![2; visible.len()], 16),
                model::budgets(&vec![24; visible.len()], 96),
            );
            self.weather.shares =
                Some(visible.iter().enumerate().map(|(n, i)| (i.project.clone(), [slots[n], veils[n], impacts[n]])).collect());
        }
        // Only islands in view are drawn (the Hub's field loop leaves the others out): each has a share.
        let [slots, veil_slots, impact_slots] =
            self.weather.shares.as_ref().and_then(|shares| shares.get(&t.project)).copied().unwrap_or([0, 0, 0]);
        let mut weights = model::sample_with_frequency(state.seed, state.schedule_time(), self.settings.weather_frequency);
        if cfg!(feature = "selftest")
            && let Ok(v) = std::env::var("WAIFU_TEST_WEATHER")
        {
            weights = match v.as_str() {
                "event" => [0., 0., 1.],
                "veil" => [0., 1., 0.],
                "calm" => [1., 0., 0.],
                _ => weights,
            };
        }
        if let Some(held) = self.debug.weather(&t.project) {
            weights = held;
        }
        // Local-source biomes require authored sockets. Never manufacture sky emitters.
        let socketless = matches!(profile.motion.as_str(), "drip" | "vent" | "spore");
        let time = if reduced { 0. } else { state.seconds };
        let daylight = self.lighting.daylight() as f64;
        let bold_color = companion_hub::js::parse_hex(&profile.tint);
        let calm_color = companion_hub::js::parse_hex(&profile.calm_tint);
        let color: [f64; 3] = std::array::from_fn(|i| calm_color[i] * weights[0] + bold_color[i] * (1. - weights[0]));
        let calm_tint = [
            (color[0] / 255. * (0.45 + 0.55 * daylight)) as f32,
            (color[1] / 255. * (0.45 + 0.55 * daylight)) as f32,
            (color[2] / 255. * (0.45 + 0.55 * daylight)) as f32,
        ];
        let tint = color.map(|c| (c / 255.) as f32);
        let surface = &self.weather.cache[&t.project];
        let mist = surface.mist.clone();
        let phase = (time / profile.mist_period_seconds).fract() * 16.;
        let banks = [surface.banks[phase.floor() as usize % 16].clone(), surface.banks[(phase.floor() as usize + 1) % 16].clone()];
        let bank_blend = phase.fract();
        let damp = surface.damp.clone();
        let radius = surface.radius;
        #[allow(clippy::type_complexity)]
        let mut draws: Vec<(Pt, Arc<RenderImage>, u32, u32, f64, [f64; 2], [f64; 2], bool)> = vec![];
        // The few images an island's particles are drawn with, each looked up once a frame: the
        // calm mote, the falling stroke, six splash frames and three particles.
        let mut sprites: [Option<Option<Sprite>>; 11] = Default::default();
        let points = surface.points.clone();
        let masks = surface.masks.clone();
        let support = surface.support.clone();
        let anchor = surface.anchor;
        let intensity = f64::from(self.settings.weather_intensity.min(100)) / 100.;
        let wet = state.response * intensity;
        let mut impacts = 0;
        let calm_slots = model::calm_slots(slots, weights);
        if slots > 0 {
            for (index, rec) in points.iter().take(slots).enumerate() {
                let calm = index < calm_slots;
                if socketless && !calm {
                    continue;
                }
                let rain = profile.motion == "rain" && !calm;
                let cycle = if calm { 8. } else { profile.event_cycle_seconds };
                let phase = (time / cycle + model::unit(rec.id ^ 77)).fract();
                let fall = 1. - profile.impact_seconds_preview / cycle;
                let near = model::unit(rec.id ^ 185) < profile.foreground_fraction;
                let mut p = rec.p;
                let mut alpha = weights[2] * if near { profile.event_opacity_near } else { profile.event_opacity_far };
                let sprite: usize;
                if calm {
                    p.y -= 16. + (phase * std::f64::consts::TAU).sin() * 5.;
                    alpha = weights[0] * 0.08;
                    sprite = 0;
                } else if rain {
                    if rec.material == 0 {
                        continue;
                    }
                    if phase < fall {
                        p.y -= 100. * (1. - phase / fall);
                        p.x -= 100. * profile.rain_stroke_art_px.dx / profile.rain_stroke_art_px.dy * (1. - phase / fall);
                        sprite = 1;
                    } else {
                        if impacts >= impact_slots {
                            continue;
                        }
                        sprite = 2 + (((phase - fall) / (1. - fall) * 6.) as usize).min(5);
                        alpha *= profile.splash_opacity;
                    }
                } else {
                    alpha *= (std::f64::consts::PI * phase).sin().powi(2);
                    match profile.motion.as_str() {
                        "sand" => {
                            p.x += (phase - 0.5) * 30.;
                            p.y -= 3.;
                        }
                        "current" => {
                            p.x += (phase - 0.5) * 40.;
                            p.y -= 18. + (phase * ROUGH_TURN).sin() * 5.;
                        }
                        "ash" => {
                            p.y -= 65. * (1. - phase);
                            p.x += (phase * ROUGH_TURN).sin() * 8.;
                        }
                        "shard" => {
                            p.x += (phase - 0.5) * 22.;
                            p.y -= 40. * (1. - phase);
                        }
                        "dream" => {
                            p.x += (phase * ROUGH_HALF_TURN).sin() * 12.;
                            p.y -= 15. + phase * 40.;
                        }
                        "ember" => {
                            let f = companion_hub::identity::Field::new(companion_hub::identity::Kind::Volcano, seed);
                            if f.molten_distance(Pt { x: rec.p.x, y: rec.p.y / projection }) > 5. {
                                continue;
                            }
                            p.y -= phase * 65.;
                            p.x += phase * 10.;
                        }
                        _ => {
                            p.y -= 15. + (phase * ROUGH_TURN).sin() * 8.;
                            p.x += (phase - 0.5) * 12.;
                        }
                    }
                    sprite = 8 + (rec.id % 3) as usize;
                }
                // A particle too faint to see (every event particle, in calm weather) is dropped
                // before it is tested against each plant's pixels and the island's outline.
                alpha *= intensity;
                if alpha < 0.001 {
                    continue;
                }
                if masks.iter().any(|m| m.covers(p)) || (p.x.abs() < 55. && (-160. ..35.).contains(&p.y)) {
                    continue;
                }
                if !companion_hub::satellite::contains_polygon(&support, [anchor[0] + p.x, anchor[1] + rec.p.y]) {
                    continue;
                }
                let splash = (2..8).contains(&sprite);
                if sprites[sprite].is_none() {
                    let file = match sprite {
                        0 => "air_mote.png".to_string(),
                        1 => if biome == "forest" { "rain_short.png" } else { "weather_particle_00.png" }.to_string(),
                        2..8 => format!("splash_{:02}.png", sprite - 2),
                        _ => format!("weather_particle_{:02}.png", sprite - 8),
                    };
                    sprites[sprite] = Some(self.weather.asset(&self.repo, &biome, &file).map(|image| {
                        let pivot = self
                            .weather
                            .pivots
                            .get(&format!("{biome}/{file}"))
                            .copied()
                            .unwrap_or([image.width() as f64 / 2., image.height() as f64 / 2.]);
                        let key = format!("gpu:{:p}", Arc::as_ptr(&image));
                        let gpu = self.weather.gpu.entry(key).or_insert_with(|| gpu((*image).clone())).clone();
                        (gpu, image.width(), image.height(), pivot)
                    }));
                }
                if let Some(Some((image, w, h, pivot))) = &sprites[sprite] {
                    if splash {
                        impacts += 1;
                    }
                    let scale = if calm {
                        0.85
                    } else if splash {
                        profile.splash_scale
                    } else {
                        profile.particle_mask_scale
                    };
                    let scale = if rain && !splash { [1., 1.] } else { [scale, scale] };
                    draws.push((p, image.clone(), *w, *h, alpha, scale, *pivot, calm));
                }
            }
        }
        self.weather.drawn += draws.len();
        self.weather.impacts += impacts;
        self.weather.veils += veil_slots;
        // Cloud banks are behind opaque terrain; local receiver mist is the only
        // extinction over the ground. Blend rather than stack calm and Bold allowances.
        let calm_alpha = profile.calm_mist_alpha * intensity * 0.08 * weights[0] * (0.92 + 0.08 * (time / 48. * ROUGH_TURN).sin());
        let bold_alpha = intensity
            * profile.mist_patch_opacity
            * (weights[1] * profile.mist_strength_by_state[1] + weights[2] * profile.mist_strength_by_state[2]);
        let offset = Pt { x: t.r, y: t.r };
        let scale_factor = f64::from(window.scale_factor());
        let darken = profile.surface_darken_response_factor;
        self.weather.update_us += started.elapsed().as_micros() as u64;
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                let bounds = Bounds::new(
                    point(
                        b.origin.x + px(((offset.x - radius) * s) as f32),
                        b.origin.y + px(((offset.y - radius * projection) * s) as f32),
                    ),
                    size_px(radius * 2. * s, radius * 2. * projection * s),
                );
                if wet > 0.0001 {
                    let _ = window.paint_background_image(bounds, damp.clone(), [0., 0., 0., (wet * darken) as f32], true);
                }
                if veil_slots > 0 {
                    if calm_alpha > 0. {
                        let _ = window.paint_background_image(
                            bounds,
                            mist.clone(),
                            [calm_tint[0], calm_tint[1], calm_tint[2], calm_alpha as f32],
                            false,
                        );
                    }
                    let blend = if veil_slots > 1 { bank_blend } else { 0. };
                    for (i, image) in banks.iter().enumerate().take(veil_slots) {
                        let a = bold_alpha * if i == 0 { 1. - blend } else { blend };
                        // In calm weather a bank has no strength: nothing is painted, and its
                        // texture is not sent to the GPU, for a layer nobody can see.
                        if a > 0.001 {
                            let _ = window.paint_weather_image(bounds, image.clone(), [tint[0], tint[1], tint[2], a as f32], false);
                        }
                    }
                }
                // Small masks retain their registration canvas. No independent frame crops.
                for (p, image, w, h, alpha, scale, pivot, calm) in &draws {
                    let xx = ((offset.x + p.x - pivot[0] * scale[0]) * s * scale_factor).round() / scale_factor;
                    let yy = ((offset.y + p.y - pivot[1] * scale[1]) * s * scale_factor).round() / scale_factor;
                    let bounds = Bounds::new(
                        point(b.origin.x + px(xx as f32), b.origin.y + px(yy as f32)),
                        size_px(f64::from(*w) * scale[0] * s, f64::from(*h) * scale[1] * s),
                    );
                    if *calm {
                        let _ = window.paint_background_image(
                            bounds,
                            image.clone(),
                            [calm_tint[0], calm_tint[1], calm_tint[2], *alpha as f32],
                            true,
                        );
                    } else {
                        let _ = window.paint_weather_image(bounds, image.clone(), [tint[0], tint[1], tint[2], *alpha as f32], true);
                    }
                }
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }
}
