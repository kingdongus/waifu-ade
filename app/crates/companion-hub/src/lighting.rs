//! Cosmetic light state and culling. No terminal, quest, or outcome mutations.
use crate::{
    js::hash_seed,
    world::{Camera, Pt, Viewport},
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    #[serde(default = "enabled")]
    pub enabled: bool,
    pub colour: String,
    pub radius: f64,
    pub intensity: f32,
    pub motion: String,
}
fn enabled() -> bool {
    true
}
#[derive(Clone, Debug, Deserialize)]
pub struct Rule {
    pub contains: String,
    pub profile: String,
    pub anchor: [f64; 2],
}
#[derive(Clone, Debug, Deserialize)]
pub struct Config {
    pub presets: BTreeMap<String, [f32; 3]>,
    pub transition_ms: u64,
    pub profiles: BTreeMap<String, Profile>,
    pub biomes: BTreeMap<String, Vec<Rule>>,
}
impl Config {
    pub fn bundled() -> Self {
        Self::parse(include_str!("../../../assets/lighting.json")).expect("bundled lighting")
    }
    pub fn parse(s: &str) -> Result<Self, String> {
        let c: Self = serde_json::from_str(s).map_err(|e| e.to_string())?;
        for key in ["morning", "day", "dusk", "night"] {
            if !c.presets.get(key).is_some_and(|rgb| rgb.iter().all(|n| n.is_finite() && (0.05..=2.).contains(n))) {
                return Err("invalid ambient preset".into());
            }
        }
        for key in ["window", "lantern", "beacon", "spire", "wisp", "crystal"] {
            if !c.profiles.contains_key(key) {
                return Err(format!("missing light profile {key}"));
            }
        }
        for p in c.profiles.values() {
            if !p.radius.is_finite()
                || !(1. ..=1000.).contains(&p.radius)
                || !p.intensity.is_finite()
                || !(0. ..=4.).contains(&p.intensity)
                || p.colour.len() != 7
                || !p.colour.starts_with('#')
                || !p.colour.as_bytes()[1..].iter().all(u8::is_ascii_hexdigit)
                || !["constant", "flicker", "pulse", "slow-fire", "forge"].contains(&p.motion.as_str())
            {
                return Err("invalid light profile".into());
            }
        }
        if c.transition_ms > 10_000 {
            return Err("ambient transition exceeds ten seconds".into());
        }
        for r in c.biomes.values().flatten() {
            if !c.profiles.contains_key(&r.profile)
                || r.contains.is_empty()
                || !r.anchor.iter().all(|n| n.is_finite() && (0. ..=1.).contains(n))
            {
                return Err("invalid prop light".into());
            }
        }
        Ok(c)
    }
    /// Local civil time, smoothly interpolated between authored day/night colours.
    pub fn clock_ambient(&self, hour: f64) -> [f32; 3] {
        let hour = if hour.is_finite() { hour.rem_euclid(24.) } else { 12. };
        let stops =
            [(0., "night"), (5., "night"), (7., "morning"), (10., "day"), (16., "day"), (19., "dusk"), (22., "night"), (24., "night")];
        let pair = stops.windows(2).find(|p| hour >= p[0].0 && hour <= p[1].0).unwrap();
        let t = ((hour - pair[0].0) / (pair[1].0 - pair[0].0)) as f32;
        let t = t * t * (3. - 2. * t);
        let a = self.presets[pair[0].1];
        let b = self.presets[pair[1].1];
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    }
    pub fn source(&self, profile: &str, id: String, at: Pt, now: u64, still: bool, priority: u8) -> Source {
        let p = &self.profiles[profile];
        let phase = hash_seed(&id) as f64 / u32::MAX as f64 * std::f64::consts::TAU;
        let t = now as f64 / 1000.;
        let wave = if still {
            1.
        } else {
            match p.motion.as_str() {
                "flicker" => 1. + 0.035 * (t * 3.1 + phase).sin() + 0.025 * (t * 5.3 + phase).sin(),
                "pulse" => 1. + 0.08 * (t * 0.9 + phase).sin(),
                "slow-fire" => 1. + 0.05 * (t * 1.7 + phase).sin() + 0.025 * (t * 2.9 + phase).sin(),
                "forge" => 1. + 0.06 * (t * 1.2 + phase).sin(),
                _ => 1.,
            }
        };
        Source {
            id,
            at,
            colour: light_tint(&p.colour),
            radius: p.radius,
            intensity: if p.enabled { p.intensity * wave as f32 } else { 0. },
            priority,
            depth_scale: 1.,
        }
    }
}
#[derive(Clone, Debug)]
pub struct Source {
    pub id: String,
    pub at: Pt,
    pub colour: [f32; 3],
    pub radius: f64,
    pub intensity: f32,
    pub priority: u8,
    /// Ground projection; upright source masks do not use this factor.
    pub depth_scale: f32,
}
impl Source {
    pub fn visible(&self, camera: Camera, view: Viewport) -> bool {
        let p = camera.world_point(self.at);
        let r = self.radius * camera.zoom;
        self.intensity > 0. && p.x + r >= 0. && p.y + r >= 0. && p.x - r <= view.width && p.y - r <= view.height
    }
}
pub fn select(sources: &mut Vec<Source>, camera: Camera, view: Viewport, cap: usize) {
    sources.retain(|s| s.visible(camera, view));
    let center = Pt { x: (camera.x + view.width / 2.) / camera.zoom, y: (camera.y + view.height / 2.) / camera.zoom };
    sources.sort_by(|a, b| {
        b.priority
            .cmp(&a.priority)
            .then_with(|| {
                let score = |s: &Source| (s.at.x - center.x).hypot(s.at.y - center.y) / s.radius.max(1.);
                score(a).total_cmp(&score(b))
            })
            .then_with(|| a.id.cmp(&b.id))
    });
    sources.truncate(cap.clamp(1, 128));
}
pub fn linear_colour(hex: &str) -> [f32; 3] {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    [16, 8, 0].map(|shift| {
        let v = ((n >> shift) & 255) as f32 / 255.;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    })
}
/// Use swatches as chromaticity, with the gain controlling energy once.
pub fn light_tint(hex: &str) -> [f32; 3] {
    let rgb = linear_colour(hex);
    let peak = rgb.into_iter().fold(0., f32::max).max(0.0001);
    rgb.map(|c| c / peak)
}
/// Emission coverage is separate from colour and never creates geometry outside
/// the base sprite. Authored masks stay unchanged on disk (some include optional shards).
pub fn emission_mask(base: &image::RgbaImage, mask: &image::RgbaImage) -> image::RgbaImage {
    assert_eq!(base.dimensions(), mask.dimensions());
    emission_mask_at(base, mask, [0, 0])
}
pub fn emission_mask_at(base: &image::RgbaImage, mask: &image::RgbaImage, offset: [i32; 2]) -> image::RgbaImage {
    let mut out = image::RgbaImage::new(base.width(), base.height());
    image::imageops::replace(&mut out, mask, offset[0] as i64, offset[1] as i64);
    for (p, b) in out.pixels_mut().zip(base.pixels()) {
        p[3] = ((p[3] as u16 * b[3] as u16 + 127) / 255) as u8;
    }
    out
}
/// Retarget from the current interpolated value, so rapid preset changes cannot jump.
pub struct Ambient {
    from: [f32; 3],
    to: [f32; 3],
    at: u64,
    duration: u64,
}
impl Default for Ambient {
    fn default() -> Self {
        Self { from: [0.92, 0.95, 1.], to: [0.92, 0.95, 1.], at: 0, duration: 0 }
    }
}
impl Ambient {
    pub fn transitioning(&self, now: u64) -> bool {
        now.saturating_sub(self.at) < self.duration
    }
    pub fn sample(&self, now: u64) -> [f32; 3] {
        if !self.transitioning(now) {
            return self.to;
        }
        let t = now.saturating_sub(self.at) as f32 / self.duration as f32;
        let t = t * t * (3. - 2. * t);
        std::array::from_fn(|i| self.from[i] + (self.to[i] - self.from[i]) * t)
    }
    /// Track a continuously changing clock target without restarting an eased tween each frame.
    pub fn follow(&mut self, target: [f32; 3], now: u64, dt: f64) {
        let current = self.sample(now);
        let alpha = (1. - (-dt.clamp(0., 0.25) / 2.).exp()) as f32;
        let value = std::array::from_fn(|i| current[i] + (target[i] - current[i]) * alpha);
        self.from = value;
        self.to = value;
        self.at = now;
        self.duration = 0;
    }
    pub fn set(&mut self, to: [f32; 3], now: u64, duration: u64) {
        if self.to != to || (duration == 0 && self.sample(now) != to) {
            self.from = self.sample(now);
            self.to = to;
            self.at = now;
            self.duration = duration;
        }
    }
}

/// Authored tiny entrance inlays and threshold centres in runtime sprite pixels.
/// Stable asset identity, never occupancy or building iteration order.
pub fn resting_entrance(path: &str) -> Option<([u32; 4], [f64; 2])> {
    match path {
        "sanctuary_v2/runtime/buildings/archive_of_echoes.png" => Some(([94, 123, 98, 126], [96., 161.])),
        "sanctuary_v2/runtime/buildings/cloister_library.png" => Some(([110, 76, 114, 79], [112., 100.])),
        _ => None,
    }
}

pub fn entrance_mask(base: &image::RgbaImage, rect: [u32; 4]) -> image::RgbaImage {
    let mut mask = image::RgbaImage::new(base.width(), base.height());
    for y in rect[1]..rect[3].min(base.height()) {
        for x in rect[0]..rect[2].min(base.width()) {
            mask.put_pixel(x, y, image::Rgba([227, 215, 163, base.get_pixel(x, y)[3]]));
        }
    }
    mask
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn civil_time_is_continuous_at_midnight_and_all_stops() {
        let c = Config::bundled();
        assert_eq!(c.clock_ambient(0.), c.presets["night"]);
        assert_eq!(c.clock_ambient(12.), c.presets["day"]);
        assert_eq!(c.clock_ambient(24.), c.clock_ambient(0.));
        for hour in [0., 5., 7., 10., 16., 19., 22., 24.] {
            let a = c.clock_ambient(hour - 0.00001);
            let b = c.clock_ambient(hour + 0.00001);
            assert!(a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.00001));
        }
    }
    #[test]
    fn clock_tracking_smooths_jumps_without_frame_rate_dependence() {
        let mut values = vec![];
        for fps in [30., 60., 144.] {
            let mut a = Ambient::default();
            a.set([1.; 3], 0, 0);
            a.follow([0.2; 3], 1, 1. / fps);
            assert!(a.sample(1)[0] > 0.98);
            for n in 1..=(fps * 10.) as u64 {
                a.follow([0.2; 3], n, 1. / fps);
            }
            values.push(a.sample(10000)[0]);
        }
        assert!(values.iter().all(|v| (*v - 0.2).abs() < 0.006));
        assert!(values.iter().all(|v| (*v - values[0]).abs() < 0.001));
    }
    #[test]
    fn resting_entrances_bind_only_authored_assets_and_opaque_pixels() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/hearth");
        let composition = crate::hearth::sanctuary::bundled();
        let art = crate::hearth::art::Catalogue::bundled();
        let mut count = 0;
        for b in &composition.buildings {
            if let Some((rect, threshold)) = resting_entrance(&b.sprite) {
                count += 1;
                let base = image::open(root.join(&b.sprite)).unwrap().into_rgba8();
                let mask = entrance_mask(&base, rect);
                assert_eq!(mask.pixels().filter(|p| p[3] > 0).count(), 12);
                let p = art.0[&b.sprite].point_at(b.at, b.scale, threshold);
                assert!((p.x - b.at[0]).abs() < 100. && (p.y - b.at[1]).abs() < 20.);
            }
        }
        assert_eq!(count, 2);
        assert!(resting_entrance("unrelated/archive_of_echoes.png").is_none());
    }
    #[test]
    fn moving_lights_affect_surfaces_and_are_culled_by_radius() {
        let c = Config::bundled();
        let mut light = c.source("wisp", "w".into(), Pt { x: -10., y: 30. }, 0, false, 5);
        let camera = Camera { x: 0., y: 0., zoom: 1. };
        let view = Viewport { width: 100., height: 100. };
        assert!(light.visible(camera, view), "offscreen head still illuminates visible surfaces");
        let sample = |l: &Source, p: Pt| {
            let d = ((l.at.x - p.x).powi(2) + (l.at.y - p.y).powi(2)) / l.radius.powi(2);
            (1. - d).max(0.).powi(2) * l.intensity as f64
        };
        let tree = Pt { x: 10., y: 20. };
        assert!(sample(&light, tree) > 1.);
        light.at.x = -1000.;
        assert_eq!(sample(&light, tree), 0.);
        assert!(!light.visible(camera, view));
    }
    #[test]
    fn cap_prioritizes_completions_and_presets_retarget_smoothly() {
        let c = Config::bundled();
        let mut lights: Vec<_> = (0..100).map(|i| c.source("lantern", i.to_string(), Pt { x: 0., y: 0. }, 1, false, 0)).collect();
        lights.push(c.source("wisp", "success".into(), Pt { x: 80., y: 0. }, 1, false, 5));
        select(&mut lights, Camera { x: 0., y: 0., zoom: 1. }, Viewport { width: 100., height: 100. }, 32);
        assert_eq!(lights.len(), 32);
        assert_eq!(lights[0].id, "success");
        let mut a = Ambient::default();
        a.set(c.presets["night"], 0, 1000);
        let midway = a.sample(500);
        a.set(c.presets["morning"], 500, 1000);
        assert_eq!(midway, a.sample(500));
        assert_eq!(a.sample(1500), c.presets["morning"]);
        a.set(c.presets["day"], 1500, 0);
        assert_eq!(a.sample(1500), c.presets["day"]);
        assert_eq!(linear_colour("#FFFFFF"), [1.; 3]);
    }
    #[test]
    fn invalid_profiles_are_rejected_and_still_sources_stop_flickering() {
        let raw = include_str!("../../../assets/lighting.json");
        let c = Config::bundled();
        let source = |c: &Config, now, still| c.source("lantern", "lamp-a".into(), Pt::default(), now, still, 1);
        assert_ne!(source(&c, 100, false).intensity, source(&c, 900, false).intensity);
        assert_eq!(source(&c, 100, true).intensity, source(&c, 900, true).intensity);
        let mut custom: serde_json::Value = serde_json::from_str(raw).unwrap();
        custom["profiles"]["lantern"]["enabled"] = false.into();
        let disabled = Config::parse(&custom.to_string()).unwrap();
        assert_eq!(source(&disabled, 100, false).intensity, 0.);
        custom["profiles"]["lantern"]["colour"] = "#notRGB".into();
        assert!(Config::parse(&custom.to_string()).is_err());
        custom["profiles"]["lantern"]["colour"] = "#ffffff".into();
        custom["profiles"]["lantern"]["radius"] = (-20).into();
        assert!(Config::parse(&custom.to_string()).is_err());
        let mut a = Ambient::default();
        a.set(c.presets["night"], 0, 1000);
        a.set(c.presets["night"], 300, 0);
        assert_eq!(a.sample(300), c.presets["night"], "enabling steady mode settles an existing transition");
    }
}
