//! Shared, workload-independent sky phase and world-space light field.
use crate::{
    atmosphere::{Instance, project},
    world::{Camera, Viewport},
};
use serde::{Deserialize, Serialize};
pub mod events;
pub mod textures;
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Clock {
    pub phase: f64,
}
impl Default for Clock {
    fn default() -> Self {
        Self { phase: 0. }
    }
}
impl Clock {
    pub fn advance(&mut self, dt: f64, minutes: u32, active: bool) {
        if !self.phase.is_finite() {
            self.phase = 0.;
        }
        self.phase = self.phase.rem_euclid(1.);
        if active && dt.is_finite() && (0. ..0.25).contains(&dt) {
            self.phase = (self.phase + dt / (minutes.clamp(3, 60) as f64 * 60.)).fract();
        }
    }
    pub fn sample(self) -> Sample {
        let t = self.phase.rem_euclid(1.) * 90.;
        let p = profile();
        Sample {
            t,
            gathering: envelope(t, p.envelopes.gathering),
            shadow: envelope(t, p.envelopes.shadow),
            clearing: envelope(t, p.envelopes.clearing),
        }
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub t: f64,
    pub gathering: f64,
    pub shadow: f64,
    pub clearing: f64,
}
fn smooth(a: f64, b: f64, t: f64) -> f64 {
    let x = ((t - a) / (b - a)).clamp(0., 1.);
    x * x * (3. - 2. * x)
}
fn envelope(t: f64, e: [f64; 4]) -> f64 {
    smooth(e[0], e[1], t) * (1. - smooth(e[2], e[3], t))
}
#[derive(Deserialize)]
struct Envelopes {
    gathering: [f64; 4],
    shadow: [f64; 4],
    clearing: [f64; 4],
}
#[derive(Deserialize)]
struct Field {
    asset: String,
    rect: [f64; 4],
    x_drift_amplitude: f64,
    phase: f64,
    tint: String,
}
#[derive(Deserialize)]
struct Sea {
    instances: Vec<[f64; 6]>,
    base_tint: String,
    crest_tint: String,
}
#[derive(Deserialize)]
struct Profile {
    envelopes: Envelopes,
    background_fields: Vec<Field>,
    cloud_sea: Sea,
}
fn profile() -> &'static Profile {
    static P: std::sync::OnceLock<Profile> = std::sync::OnceLock::new();
    P.get_or_init(|| serde_json::from_str(include_str!("../../../assets/sky/profile.json")).expect("sky profile"))
}
fn texture(id: &str) -> &'static str {
    match id {
        "nebula_hollow" => "veils/nebula_hollow_coverage.png",
        "mineral_sweep" => "veils/mineral_sweep_coverage.png",
        "crossing_fog" => "veils/crossing_fog_coverage.png",
        "underside_wisp" => "veils/underside_wisp_coverage.png",
        _ => "depth/mist_low_bank.png",
    }
}
fn tint(s: &str) -> [f32; 3] {
    crate::js::parse_hex(s).map(|c| (c / 255.) as f32)
}
/// Art maps to half-size world units around the Hearth, then through the same
/// depth projection as existing landmarks. Clouds remain behind all playable geometry.
pub fn instances(sample: Sample, camera: Camera, view: Viewport, daylight: f32) -> Vec<Instance> {
    extended_instances(sample, None, camera, view, daylight)
}
pub fn extended_instances(
    sample: Sample,
    event: Option<(events::Kind, f64, f64)>,
    camera: Camera,
    view: Viewport,
    daylight: f32,
) -> Vec<Instance> {
    let p = profile();
    let reveal = envelope(sample.t, [24., 42., 61., 80.]);
    let glimpse = envelope(sample.t, [2., 12., 20., 33.]);
    let theta = sample.t / 90. * std::f64::consts::TAU;
    let mut out = vec![];
    let mut add = |id: String, file: &'static str, r: [f64; 4], color: [f32; 3], alpha: f64, layer: u8| {
        let parallax = if layer <= 2 {
            0.08
        } else if layer == 7 {
            0.32
        } else {
            0.22
        };
        let zoom = camera.zoom.powf(if layer <= 2 {
            0.15
        } else if layer == 7 {
            0.45
        } else {
            0.35
        });
        let center = camera.screen_point(crate::world::Pt { x: view.width / 2., y: view.height / 2. });
        let cell = [(center.x * parallax / 1500.).round() as i64, (center.y * parallax / 1000.).round() as i64];
        for cy in cell[1] - 1..=cell[1] + 1 {
            for cx in cell[0] - 1..=cell[0] + 1 {
                // One moon, one light: these are not repeated across the sky like clouds.
                if matches!(file, "sky/moon" | "sky/white" | "sky/clearing") && (cx != 0 || cy != 0) {
                    continue;
                }
                let c = project(
                    [(r[0] + r[2] / 2. - 960.) * 0.5 + cx as f64 * 1500., (r[1] + r[3] / 2. - 540.) * 0.5 + cy as f64 * 1000.],
                    [0., 0.],
                    camera,
                    view,
                    parallax,
                    if layer <= 2 {
                        0.15
                    } else if layer == 7 {
                        0.45
                    } else {
                        0.35
                    },
                );
                let bounds = [c[0] - r[2] * 0.25 * zoom, c[1] - r[3] * 0.25 * zoom, r[2] * 0.5 * zoom, r[3] * 0.5 * zoom];
                if bounds[0] + bounds[2] < -60.
                    || bounds[1] + bounds[3] < -60.
                    || bounds[0] > view.width + 60.
                    || bounds[1] > view.height + 60.
                {
                    continue;
                }
                out.push(Instance {
                    id: format!("{id}:{cx}:{cy}"),
                    file,
                    layer,
                    bounds,
                    tint: color.map(|v| v * (0.5 + 0.5 * daylight)),
                    opacity: alpha as f32,
                    nearest: file.starts_with("depth/far_"),
                    sky: [[0.; 4]; 2],
                });
            }
        }
    };
    for (i, f) in p.background_fields.iter().take(2).enumerate() {
        let mut r = f.rect;
        r[0] += f.x_drift_amplitude * (theta + f.phase).sin();
        add(
            format!("sky-field-{i}"),
            texture(&f.asset),
            r,
            tint(&f.tint),
            match i {
                0 => 0.16 + 0.12 * sample.gathering,
                1 => 0.15,
                _ => 0.12 + 0.27 * sample.gathering,
            },
            if i == 2 { 2 } else { 0 },
        );
    }
    add(
        "sky-aqueduct".into(),
        "depth/far_broken_aqueduct.png",
        [1110., 150., 650., 281.8359375],
        tint("#8194a5"),
        0.46 * (0.32 + 0.68 * reveal),
        1,
    );
    add(
        "sky-escarpment".into(),
        "depth/far_hanging_escarpment.png",
        [-65., 105., 570., 266.07421875],
        tint("#667b8d"),
        0.12 + 0.18 * glimpse,
        1,
    );
    add(
        "sky-reveal-haze".into(),
        texture("nebula_hollow"),
        [920. + 25. * theta.sin() - 240. * reveal, 80., 1000., 570.],
        tint("#70869b"),
        0.26 * (1. - 0.65 * reveal),
        2,
    );
    add("sky-depth-bridge".into(), texture("underside_wisp"), [-120. + 26. * theta.sin(), 410., 2200., 520.], tint("#42586c"), 0.22, 2);
    add(
        "sky-opening-left".into(),
        texture("crossing_fog"),
        [990. + 60. * (theta + 0.4).sin() - 310. * reveal, 240., 800., 400.],
        tint("#91a6b7"),
        (0.24 + 0.18 * sample.gathering) * (1. - 0.7 * reveal),
        2,
    );
    add(
        "sky-opening-right".into(),
        texture("mineral_sweep"),
        [1420. + 240. * reveal + 45. * theta.sin(), 120., 780., 460.],
        tint("#8196aa"),
        0.28 * (1. - 0.6 * reveal),
        2,
    );
    for (i, v) in [[-480., 880., 1600., 240., 0.], [650., 960., 1600., 220., 1.7]].iter().enumerate() {
        add(
            format!("sky-near-{i}"),
            "depth/mist_broken_ribbon.png",
            [v[0] + 235. * (theta + v[4]).sin(), v[1] + 24. * (theta + v[4] + 0.8).sin(), v[2], v[3]],
            tint("#a8c0cc"),
            0.5 * (1. - 0.25 * sample.clearing),
            7,
        );
    }
    if let Some((kind, t, strength)) = event.filter(|e| e.2 > 0.) {
        let phase = t / 90. * std::f64::consts::TAU;
        match kind {
            events::Kind::Moon => {
                add("sky-moon".into(), "sky/moon", [1153.25, -109.75, 633.5, 633.5], [1.; 3], strength, 0);
            }
            events::Kind::Aurora => add("sky-aurora".into(), "sky/white", [0., 0., 1920., 1080.], [1.; 3], strength, 0),
            events::Kind::Silver => {
                for (i, v) in
                    [[-230., 710., 1480., 255., 0.], [940., 470., 1170., 270., 1.7], [470., 895., 1480., 180., 3.]].iter().enumerate()
                {
                    let r = [v[0] + 95. * (phase + v[4]).sin(), v[1], v[2], v[3]];
                    add(format!("sky-silver-bank-{i}"), "depth/mist_low_bank.png", r, tint("#718695"), 0.23 * strength, 4);
                    add(format!("sky-silver-edge-{i}"), "sky/silver", r, tint("#d9d8b9"), 0.95 * strength, 4);
                }
            }
        }
    }
    for (i, v) in p.cloud_sea.instances.iter().enumerate() {
        let r = [v[0] + 110. * (theta + v[5]).sin(), v[1] + 20. * (theta + v[5] + 0.8).sin(), v[2], v[3]];
        let thin = 1. - 0.48 * sample.clearing;
        add(
            format!("sky-sea-{i}"),
            texture(if i % 2 == 0 { "mineral_sweep" } else { "underside_wisp" }),
            r,
            tint(&p.cloud_sea.base_tint),
            v[4] * (0.65 + 0.35 * sample.gathering) * thin,
            5,
        );
        add(
            format!("sky-crest-{i}"),
            texture("mist_low_bank"),
            [r[0] + 20., r[1] + 30., r[2], r[3] * 0.6],
            tint(&p.cloud_sea.crest_tint),
            v[4] * 0.55 * thin,
            5,
        );
    }
    if sample.clearing > 0. {
        add("sky-clearing".into(), "sky/clearing", [0., 0., 1920., 1080.], [0.82, 0.86, 0.74], sample.clearing, 6);
    }
    for i in &mut out {
        if i.id.starts_with("sky-aqueduct:") {
            let center = 1180. + 480. * smooth(24., 65., sample.t);
            i.sky = [[1., 0., ((center - 1110.) / 650.) as f32, (430. / 650.) as f32], [0.32, 0.28, 0., 0.]];
        }
        if i.id.starts_with("sky-near-") {
            let second = i.id.starts_with("sky-near-1:");
            let (y, h, offset) = if second { (960., 220., 1.7) } else { (880., 240., 0.) };
            let y = y + 24. * (theta + offset + 0.8).sin();
            i.sky[1] = [0., 0., ((810. - y) / h) as f32, ((1080. - y) / h) as f32];
        }
        if let Some((kind, t, strength)) = event {
            if i.id.starts_with("sky-moon:") {
                i.sky = [
                    [3., 0., ((1470. - 85. + 85. * strength - 1153.25) / 633.5) as f32, ((30. + 240. * strength) / 633.5) as f32],
                    [0., 0.25, 0., 0.],
                ];
            }
            if i.id.starts_with("sky-aurora:") {
                i.sky[0] = [2., (t / 90. * std::f64::consts::TAU) as f32, 0., 0.];
            }
            if kind == events::Kind::Silver && i.id.starts_with("sky-silver-edge-") {
                let n = i.id.trim_start_matches("sky-silver-edge-").split(':').next().unwrap().parse::<usize>().unwrap();
                let (x, w, offset) = [(-230., 1480., 0.), (940., 1170., 1.7), (470., 1480., 3.)][n];
                let left = x + 95. * (t / 90. * std::f64::consts::TAU + offset).sin();
                i.sky = [[1., 0., ((-600. + t / 90. * 3400. - left) / w) as f32, (650. / w) as f32], [0., 0.35, 0., 0.]];
            }
        }
    }
    // Keep the nearest patches under a fixed fill-rate budget on huge viewports.
    out.sort_by(|a, b| {
        let distance =
            |i: &Instance| (i.bounds[0] + i.bounds[2] / 2. - view.width / 2.).hypot(i.bounds[1] + i.bounds[3] / 2. - view.height / 2.);
        distance(a).total_cmp(&distance(b)).then_with(|| a.id.cmp(&b.id))
    });
    out.truncate(48);
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn discovery_geometry_stays_anchored_while_transmission_changes() {
        let v = Viewport { width: 1600., height: 1000. };
        let c = Camera { x: -800., y: -500., zoom: 1. };
        let a = extended_instances(Clock { phase: 12. / 90. }.sample(), None, c, v, 1.);
        let b = extended_instances(Clock { phase: 48. / 90. }.sample(), None, c, v, 1.);
        let landmarks: Vec<_> = a.iter().filter(|i| i.layer == 1).collect();
        assert!(!landmarks.is_empty());
        for i in landmarks {
            let j = b.iter().find(|j| j.id == i.id).unwrap();
            assert_eq!(i.bounds, j.bounds);
        }
        let left = a.iter().find(|i| i.id.starts_with("sky-opening-left:")).unwrap();
        let opened = b.iter().find(|i| i.id == left.id).unwrap();
        assert!(opened.bounds[0] < left.bounds[0]);
        assert!(opened.opacity < left.opacity);
        assert!(b.iter().any(|i| i.layer == 7));
    }
    #[test]
    fn exceptional_layers_are_exclusive_bounded_and_do_not_reset_base_sky() {
        let v = Viewport { width: 1600., height: 1000. };
        let c = Camera { x: -800., y: -500., zoom: 1. };
        let sample = Clock { phase: 0.55 }.sample();
        for kind in [events::Kind::Moon, events::Kind::Silver, events::Kind::Aurora] {
            let a = extended_instances(sample, Some((kind, 52., 1.)), c, v, 0.);
            assert!(a.len() <= 48);
            assert!(a.iter().any(|i| matches!(i.file, "sky/moon" | "sky/silver" | "sky/white")));
            let off = extended_instances(sample, Some((kind, 0., 0.)), c, v, 0.);
            assert!(!off.iter().any(|i| matches!(i.file, "sky/moon" | "sky/silver" | "sky/white")));
            for i in off {
                if let Some(j) = a.iter().find(|j| j.id == i.id) {
                    assert_eq!(i.bounds, j.bounds);
                }
            }
        }
    }
    #[test]
    fn bounded_clouds_follow_world_camera_and_keep_identity() {
        let view = Viewport { width: 1600., height: 1000. };
        let camera = Camera { x: -800., y: -500., zoom: 1. };
        let sample = Clock { phase: 0.3 }.sample();
        let a = instances(sample, camera, view, 1.);
        let b = instances(sample, Camera { x: camera.x + 10., ..camera }, view, 1.);
        assert!(!a.is_empty() && a.len() <= 48 && b.len() <= 48);
        for i in &a {
            if let Some(j) = b.iter().find(|j| j.id == i.id) {
                assert!((j.bounds[0] - i.bounds[0]).abs() > 0.);
                assert_eq!(i.opacity, j.opacity);
            }
        }
        assert!(!instances(sample, Camera { x: 100000., y: 100000., zoom: 0.4 }, view, 1.).is_empty());
    }
    #[test]
    fn continuous_wrap_and_envelopes() {
        for fps in [30., 60., 144.] {
            let mut c = Clock::default();
            for _ in 0..(fps * 720.) as usize {
                c.advance(1. / fps, 12, true);
            }
            assert!(c.phase.min(1. - c.phase) < 1e-9);
        }
        for t in [0., 7., 19., 25., 27., 45., 46., 48., 56., 59., 70., 74., 86., 90.] {
            let a = Clock { phase: (t + 1e-5) / 90. }.sample();
            let b = Clock { phase: (t - 1e-5) / 90. }.sample();
            assert!(
                (a.gathering - b.gathering).abs() < 1e-5 && (a.shadow - b.shadow).abs() < 1e-5 && (a.clearing - b.clearing).abs() < 1e-5
            );
        }
    }
    #[test]
    fn pause_persist_and_cadence_changes_preserve_phase() {
        let mut c = Clock { phase: 0.4 };
        for dt in [5., f64::NAN, -1., 0.25] {
            c.advance(dt, 12, true);
        }
        assert_eq!(c.phase, 0.4);
        c.advance(0.1, 3, false);
        assert_eq!(c.phase, 0.4);
        let saved = serde_json::to_string(&c).unwrap();
        let mut restored: Clock = serde_json::from_str(&saved).unwrap();
        restored.advance(0., 60, true);
        assert_eq!(restored.phase, c.phase);
    }
}
