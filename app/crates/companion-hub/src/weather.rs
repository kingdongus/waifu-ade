//! Cosmetic island weather: independent deterministic scheduling, bounded clocks and budgets.
use serde::{Deserialize, Serialize};
#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub motion: String,
    pub rain_stroke_art_px: Stroke,
    pub tint: String,
    pub particle_count: usize,
    pub calm_mist_alpha: f64,
    pub calm_tint: String,
    pub mist_patch_opacity: f64,
    pub foreground_mist_patch_opacity: f64,
    pub mist_period_seconds: f64,
    pub mist_main_amplitude_art_px: f64,
    pub mist_strength_by_state: [f64; 3],
    pub event_cycle_seconds: f64,
    pub event_opacity_near: f64,
    pub event_opacity_far: f64,
    pub foreground_fraction: f64,
    pub particle_mask_scale: f64,
    pub splash_scale: f64,
    pub splash_opacity: f64,
    pub impact_seconds_preview: f64,
    pub surface_darken_response_factor: f64,
    #[serde(default)]
    pub mist_response_target: f64,
    pub response_max: f64,
    pub states: Vec<String>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Stroke {
    pub width: f64,
    pub dx: f64,
    pub dy: f64,
}
pub fn profiles() -> &'static std::collections::BTreeMap<String, Profile> {
    static DATA: std::sync::OnceLock<std::collections::BTreeMap<String, Profile>> = std::sync::OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(include_str!("../../../assets/weather/profiles.json")).expect("weather profiles"))
}
pub fn hash(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e3779b97f4a7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
    x ^ (x >> 31)
}
pub fn seed(id: &str) -> u64 {
    id.bytes().fold(0x7765617468657231, |h, b| hash(h ^ u64::from(b)))
}
pub fn unit(seed: u64) -> f64 {
    (hash(seed) >> 11) as f64 / ((1u64 << 53) as f64)
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct State {
    pub seed: u64,
    pub seconds: f64,
    pub response: f64,
    /// Authored 900-second schedule coordinates, separate from particle time.
    #[serde(default)]
    pub schedule_seconds: Option<f64>,
}
impl State {
    pub fn new(id: &str) -> Self {
        Self { seed: seed(id), seconds: unit(seed(id)) * 900., response: 0., schedule_seconds: None }
    }
    pub fn advance(&mut self, dt: f64, profile: &Profile) {
        self.advance_with_frequency(dt, profile, 40);
    }
    pub fn advance_with_frequency(&mut self, dt: f64, profile: &Profile, frequency: u32) {
        self.advance_with_duration(dt, profile, frequency, 15);
    }
    pub fn schedule_time(&self) -> f64 {
        self.schedule_seconds.filter(|t| t.is_finite() && *t >= 0.).unwrap_or(self.seconds)
    }
    pub fn advance_with_duration(&mut self, dt: f64, profile: &Profile, frequency: u32, minutes: u32) {
        // No suspended-time catch-up, even after a stalled frame or malformed save.
        if !self.seconds.is_finite() || self.seconds < 0. {
            self.seconds = 0.;
        }
        if !self.response.is_finite() {
            self.response = 0.;
        }
        let dt = if dt.is_finite() && (0. ..0.25).contains(&dt) { dt } else { 0. };
        self.schedule_seconds = Some(self.schedule_time() + dt * 15. / minutes.clamp(3, 60) as f64);
        self.seconds += dt;
        let w = sample_with_frequency(self.seed, self.schedule_time(), frequency);
        let target = w[2] * profile.response_max + w[1] * profile.mist_response_target;
        let tau = if target > self.response { 80. } else { 240. };
        self.response = (target + (self.response - target) * (-dt / tau).exp()).clamp(0., profile.response_max);
    }
}
fn selection(seed: u64, epoch: u64, frequency: u32) -> [f64; 3] {
    let frequency = frequency.min(100) as u64;
    let n = hash(seed ^ epoch.wrapping_mul(0x9e3779b97f4a7c15)) % 100;
    if n < 100 - frequency {
        [1., 0., 0.]
    } else if (n - (100 - frequency)) * 8 < frequency * 5 {
        [0., 1., 0.]
    } else {
        [0., 0., 1.]
    }
}
pub fn sample(seed: u64, seconds: f64) -> [f64; 3] {
    sample_with_frequency(seed, seconds, 40)
}
pub fn sample_with_frequency(seed: u64, seconds: f64, frequency: u32) -> [f64; 3] {
    let t = if seconds.is_finite() { seconds.max(0.) } else { 0. };
    let epoch = (t / 900.).floor() as u64;
    let a = selection(seed, epoch.saturating_sub(1), frequency);
    let b = selection(seed, epoch, frequency);
    let x = ((t % 900.) / 45.).clamp(0., 1.);
    let k = x * x * (3. - 2. * x);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}
/// Fair round-robin allocation; the focused island is ordered first by the adapter.
pub fn budgets(requested: &[usize], cap: usize) -> Vec<usize> {
    let mut out = vec![0; requested.len()];
    let mut left = cap;
    while left > 0 {
        let mut progress = false;
        for (n, want) in out.iter_mut().zip(requested) {
            if *n < *want && left > 0 {
                *n += 1;
                left -= 1;
                progress = true;
            }
        }
        if !progress {
            break;
        }
    }
    out
}
pub fn budget(area: f64, width: f64, profile: &Profile, reduced: bool) -> usize {
    if reduced || width < 100. || !area.is_finite() {
        return 0;
    }
    (profile.particle_count as f64 * (area / 220000.).clamp(0., 1.)).round() as usize
}
/// Calm motes must never consume the entire budget during a weather event.
pub fn calm_slots(slots: usize, weights: [f64; 3]) -> usize {
    let total = weights[0] + weights[2];
    if total <= 0. {
        return 0;
    }
    let reserved = usize::from(weights[2] > 0.);
    ((slots as f64 * weights[0] / total).round() as usize).min(6).min(slots.saturating_sub(reserved))
}

/// Terrain material eligibility comes from the same fields used to paint the island.
/// 0 = no response, 1 = matte solid, 2 = exposed stone/metal (small glints allowed).
pub fn receiver(biome: &str, seed: u32, p: crate::world::Pt) -> u8 {
    use crate::{
        identity::{Field, Kind},
        swamp::{self, Ground},
    };
    match biome {
        "forest" => 1,
        "poison_swamp" => match swamp::Field::new(seed).material(p) {
            Ground::Water | Ground::Moss => 0,
            Ground::Shale => 2,
            _ => 1,
        },
        "ancient_ruins" => {
            if Field::new(Kind::Ruins, seed).material(p) == 0 {
                2
            } else {
                0
            }
        }
        "cyberpunk_city" => {
            if Field::new(Kind::Cyberpunk, seed).material(p) <= 1 {
                2
            } else {
                0
            }
        }
        "cave" if Field::new(Kind::Cave, seed).material(p) <= 1 => 2,
        _ => 0,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duration_preserves_phase_particle_time_and_legacy_saves() {
        let profile = &profiles()["forest"];
        let mut old: State = serde_json::from_str(r#"{"seed":12,"seconds":912.0,"response":0.1}"#).unwrap();
        let weights = sample_with_frequency(old.seed, old.schedule_time(), 40);
        old.advance_with_duration(0., profile, 40, 3);
        assert_eq!(weights, sample_with_frequency(old.seed, old.schedule_time(), 40));
        for minutes in [0, 3, 15, 60, 100] {
            let mut s = old;
            s.advance_with_duration(0.1, profile, 40, minutes);
            assert!((s.seconds - 912.1).abs() < 1e-9);
            assert!((s.schedule_time() - 912. - 0.1 * 15. / minutes.clamp(3, 60) as f64).abs() < 1e-9);
            let phase = s.schedule_time();
            s.advance_with_duration(0., profile, 40, 60);
            s.advance_with_duration(600., profile, 40, 3);
            assert_eq!(phase, s.schedule_time());
            let restored: State = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
            assert_eq!(restored.schedule_time(), phase);
        }
    }
    #[test]
    fn events_get_slots_even_on_small_islands() {
        for slots in 1..=256 {
            assert_eq!(calm_slots(slots, [0., 0., 1.]), 0);
            assert!(calm_slots(slots, [0.9, 0., 0.1]) < slots);
            assert_eq!(calm_slots(slots, [1., 0., 0.]), slots.min(6));
        }
        assert_eq!(calm_slots(0, [0., 0., 1.]), 0);
        assert_eq!(calm_slots(6, [0., 1., 0.]), 0);
    }
    #[test]
    fn frequency_extremes_and_default() {
        for seed in 0..1000 {
            for time in [0., 900., 921., 2000.] {
                assert_eq!(sample_with_frequency(seed, time, 0), [1., 0., 0.]);
                assert_eq!(sample_with_frequency(seed, time, 100)[0], 0.);
                assert_eq!(sample(seed, time), sample_with_frequency(seed, time, 40));
            }
        }
        let counts: Vec<_> =
            [0, 20, 40, 80, 100].into_iter().map(|f| (0..10000).filter(|s| sample_with_frequency(*s, 100., f)[0] == 0.).count()).collect();
        assert!(counts.windows(2).all(|p| p[0] < p[1]));
    }
    #[test]
    fn continuous_independent_schedule() {
        for s in 0..100 {
            for t in [0., 899.99999, 900.00001, 945., 1800., 1e6] {
                let w = sample(s, t);
                assert!((w.iter().sum::<f64>() - 1.).abs() < 1e-10);
                assert!(w.iter().all(|x| (0. ..=1.).contains(x)));
            }
            let a = sample(s, 899.99999);
            let b = sample(s, 900.00001);
            assert!((a[2] - b[2]).abs() < 1e-8);
        }
        assert_ne!(seed("a"), seed("b"));
    }
    #[test]
    fn no_catchup_and_gradual_drying() {
        let p = &profiles()["forest"];
        let mut s = State::new("a");
        s.response = 0.35;
        let old = s.seconds;
        s.advance(600., p);
        assert_eq!(s.seconds, old);
        s.advance(1. / 60., p);
        assert!(s.response > 0.349);
        let dry = &profiles()["desert"];
        s.advance(0.01, dry);
        assert_eq!(s.response, 0.);
    }
    #[test]
    fn all_profiles_and_shared_caps() {
        assert_eq!(profiles().len(), 14);
        let b = budgets(&vec![192; 100], 768);
        assert_eq!(b.iter().sum::<usize>(), 768);
        assert!(b.iter().all(|n| *n >= 2));
        for p in profiles().values() {
            assert_eq!(budget(220000., 99., p, false), 0);
            assert_eq!(budget(220000., 800., p, true), 0);
            assert!(p.states.len() == 3);
            assert!(budget(220000., 800., p, false) > 64, "bold profiles must not inherit the old helper ceiling");
            assert!(p.event_opacity_near > p.event_opacity_far);
            assert_eq!(p.mist_period_seconds, 8.);
        }
    }
    #[test]
    fn serialize_restores_clock() {
        let s = State::new("project");
        let r: State = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(sample(s.seed, s.seconds), sample(r.seed, r.seconds));
    }
}
