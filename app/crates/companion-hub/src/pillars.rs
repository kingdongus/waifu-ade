//! Anchored biome relics. Visual growth never changes terrain or work accounting.
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Debug, Deserialize)]
pub struct Stage {
    pub path: String,
    pub size_px: [u32; 2],
    pub anchor_px: [f64; 2],
    pub body_path: String,
    pub body_size_px: [u32; 2],
    pub body_anchor_px: [f64; 2],
    pub emission_path: String,
    pub core_px: [f64; 2],
}
#[derive(Debug, Deserialize)]
pub struct Foundation {
    pub path: String,
    pub size_px: [u32; 2],
    pub anchor_px: [f64; 2],
}
#[derive(Debug, Deserialize)]
pub struct ParticleArt {
    pub path: String,
    pub size_px: [u32; 2],
    pub pivot_px: [f64; 2],
}
#[derive(Debug, Deserialize)]
pub struct Growth {
    pub ema_seconds: f64,
    pub promote: [f64; 2],
    pub demote: [f64; 2],
    pub minimum_dwell_seconds: f64,
    pub transition_seconds: f64,
}
#[derive(Debug, Deserialize)]
pub struct Whirlwind {
    pub ema_seconds: f64,
    pub enter: f64,
    pub exit: f64,
    pub fade_seconds: f64,
    pub particles_low: usize,
    pub particles_high: usize,
    pub maximum_per_island: usize,
    pub maximum_visible_global: usize,
    pub lifetime_seconds: f64,
    pub radius_px: [f64; 2],
    pub height_px: f64,
    pub turns: f64,
    pub peak_opacity: f64,
    pub front_opacity_cap: f64,
}
#[derive(Debug, Deserialize)]
pub struct Lighting {
    pub tint: String,
    pub idle_core_gain: f32,
    pub high_core_gain: f32,
    pub idle_ground_gain: f32,
    pub high_ground_gain: f32,
    pub ground_radii_px: [f64; 2],
}
#[derive(Debug, Deserialize)]
pub struct Profile {
    pub growth: Growth,
    pub whirlwind: Whirlwind,
    pub lighting: Lighting,
}
#[derive(Debug, Deserialize)]
pub struct Art {
    pub stages: [Stage; 3],
    pub foundation: Foundation,
    pub particles: Vec<ParticleArt>,
    pub profile: Profile,
}
pub fn catalogue() -> &'static BTreeMap<String, Art> {
    static DATA: LazyLock<BTreeMap<String, Art>> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/pillars/catalogue.json")).expect("bundled pillar rework"));
    &DATA
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct Settled {
    pub stage: usize,
}
#[derive(Debug, Clone)]
pub struct State {
    pub settled: Settled,
    pub structural: f64,
    pub activity: f64,
    pub density: f64,
    pub seconds: f64,
    high: bool,
    last_input: f64,
    missing: f64,
    dwell: Option<(usize, f64)>,
    transition: Option<(usize, f64)>,
}
impl Default for State {
    fn default() -> Self {
        Self::restore(Settled::default())
    }
}
impl State {
    pub fn restore(mut settled: Settled) -> Self {
        settled.stage = settled.stage.min(2);
        // Resume at the settled band's centre rather than immediately contracting on reload.
        let structural = [0., 0.5, 0.8][settled.stage];
        Self {
            settled,
            structural,
            activity: 0.,
            density: 0.,
            seconds: 0.,
            high: false,
            last_input: structural,
            missing: 0.,
            dwell: None,
            transition: None,
        }
    }
    /// Missing telemetry holds for five seconds, then eases toward idle. Hidden time never
    /// advances a dissolve or creates a burst of particles on return.
    pub fn step(&mut self, input: Option<f64>, dt: f64, profile: &Profile) -> bool {
        let dt = if dt.is_finite() { dt.clamp(0., 0.25) } else { 0. };
        self.seconds += dt;
        if let Some(value) = input.filter(|v| v.is_finite()) {
            self.last_input = value.clamp(0., 1.);
            self.missing = 0.;
        } else {
            self.missing += dt;
        }
        let input = if self.missing > 5. { 0. } else { self.last_input };
        self.structural += (input - self.structural) * (1. - (-dt / profile.growth.ema_seconds).exp());
        self.activity += (input - self.activity) * (1. - (-dt / profile.whirlwind.ema_seconds).exp());
        if self.activity > profile.whirlwind.enter {
            self.high = true;
        }
        if self.activity < profile.whirlwind.exit {
            self.high = false;
        }
        let target = if self.high { 1. } else { 0. };
        self.density += (target - self.density).clamp(-dt / profile.whirlwind.fade_seconds, dt / profile.whirlwind.fade_seconds);
        if let Some((target, elapsed)) = &mut self.transition {
            *elapsed += dt;
            if *elapsed >= profile.growth.transition_seconds {
                self.settled.stage = *target;
                self.transition = None;
                self.dwell = None;
                return true;
            }
            return false;
        }
        let stage = self.settled.stage;
        let next = if stage < 2 && self.structural > profile.growth.promote[stage] {
            Some(stage + 1)
        } else if stage > 0 && self.structural < profile.growth.demote[stage - 1] {
            Some(stage - 1)
        } else {
            None
        };
        match (next, &mut self.dwell) {
            (Some(next), Some((target, elapsed))) if next == *target => {
                *elapsed += dt;
                if *elapsed >= profile.growth.minimum_dwell_seconds {
                    self.transition = Some((next, 0.));
                    self.dwell = None;
                }
            }
            (Some(next), _) => self.dwell = Some((next, dt)),
            (None, _) => self.dwell = None,
        }
        false
    }
    pub fn weights(&self, profile: &Profile) -> [(usize, f32); 2] {
        let (target, t) = self.transition.unwrap_or((self.settled.stage, 0.));
        let u = (t / profile.growth.transition_seconds).clamp(0., 1.);
        let blend = (u * u * (3. - 2. * u)) as f32;
        [(self.settled.stage, 1. - blend), (target, blend)]
    }
    pub fn transitioning(&self) -> bool {
        self.transition.is_some()
    }
    pub fn core(&self, art: &Art) -> [f64; 2] {
        let mut point = [0.; 2];
        for (stage, weight) in self.weights(&art.profile) {
            let s = &art.stages[stage];
            for (i, p) in point.iter_mut().enumerate() {
                *p += (s.core_px[i] - s.anchor_px[i]) * f64::from(weight);
            }
        }
        point
    }
    pub fn count(&self, profile: &Profile) -> usize {
        if self.activity < 0.015 {
            return 0;
        }
        let w = &profile.whirlwind;
        ((w.particles_low as f64 + (w.particles_high - w.particles_low) as f64 * self.density).round() as usize)
            .min(w.maximum_per_island)
            .min(20)
    }
    pub fn core_gain(&self, profile: &Profile) -> f32 {
        profile.lighting.idle_core_gain + (profile.lighting.high_core_gain - profile.lighting.idle_core_gain) * self.density as f32
    }
    pub fn ground_gain(&self, profile: &Profile) -> f32 {
        profile.lighting.idle_ground_gain + (profile.lighting.high_ground_gain - profile.lighting.idle_ground_gain) * self.density as f32
    }
}
#[derive(Debug, Clone)]
pub struct Particle {
    pub x: f64,
    pub y: f64,
    pub depth: f64,
    pub alpha: f32,
    pub art: usize,
}
fn seed(id: &str) -> f64 {
    let hash = id.bytes().fold(2166136261u32, |h, b| (h ^ b as u32).wrapping_mul(16777619));
    f64::from(hash) / f64::from(u32::MAX)
}
/// Bounded analytical slots: no catch-up allocation, deterministic phase per persistent island.
pub fn particles(id: &str, state: &State, art: &Art, budget: usize, projection: f64, reduced: bool) -> Vec<Particle> {
    if reduced {
        return vec![];
    }
    let w = &art.profile.whirlwind;
    let count = state.count(&art.profile).min(budget);
    let phase = seed(id);
    let height = state.weights(&art.profile).iter().map(|(s, w)| [0.5, 0.75, 1.][*s] * f64::from(*w)).sum::<f64>();
    (0..count)
        .map(|i| {
            let offset = (phase + i as f64 * 0.61803398875).fract();
            let u = (state.seconds / w.lifetime_seconds + offset).fract();
            let theta = std::f64::consts::TAU * (phase + i as f64 * 0.37 + w.turns * u);
            let radius = w.radius_px[0] + (w.radius_px[1] - w.radius_px[0]) * (std::f64::consts::PI * u).sin();
            let depth = radius * theta.sin();
            let alpha = w.peak_opacity
                * (std::f64::consts::PI * u).sin().powf(0.7)
                * (0.35 + 0.65 * state.density)
                * (state.activity / 0.08).clamp(0., 1.);
            Particle {
                x: radius * theta.cos(),
                y: -(12. + w.height_px * u) * height + depth * projection,
                depth,
                alpha: alpha.min(if depth > 0. { w.front_opacity_cap } else { 1. }) as f32,
                art: i % art.particles.len(),
            }
        })
        .collect()
}
/// The caller supplies visible islands nearest first. One budget across every biome.
pub fn budgets<'a>(islands: impl IntoIterator<Item = (&'a str, usize)>) -> BTreeMap<String, usize> {
    let mut left = 120;
    islands
        .into_iter()
        .map(|(id, count)| {
            let n = count.min(20).min(left);
            left -= n;
            (id.to_owned(), n)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(s: &mut State, input: Option<f64>, seconds: f64) {
        for _ in 0..(seconds * 20.) as usize {
            s.step(input, 0.05, &catalogue()["forest"].profile);
        }
    }
    #[test]
    fn sustained_work_grows_adjacent_stages_and_idle_contracts() {
        let mut s = State::default();
        run(&mut s, Some(1.), 6.);
        assert_eq!(s.settled.stage, 0);
        assert!(s.density > 0.9, "high activity does not require structural growth");
        run(&mut s, Some(1.), 5.);
        assert_eq!(s.settled.stage, 1);
        run(&mut s, Some(1.), 10.);
        assert_eq!(s.settled.stage, 2);
        run(&mut s, Some(0.), 30.);
        assert_eq!(s.settled.stage, 0);
        assert_eq!(s.count(&catalogue()["forest"].profile), 0);
        assert_eq!(s.core_gain(&catalogue()["forest"].profile), 0.33);
    }
    #[test]
    fn moderate_work_grows_without_whirlwind_and_chatter_resets_dwell() {
        let mut s = State::default();
        run(&mut s, Some(0.5), 25.);
        assert_eq!(s.settled.stage, 1);
        assert_eq!(s.density, 0.);
        let p = &catalogue()["forest"].profile;
        s.structural = 0.73;
        s.step(Some(0.73), 0.25, p);
        assert!(s.dwell.is_some());
        s.structural = 0.71;
        s.step(Some(0.71), 0.25, p);
        assert!(s.dwell.is_none());
    }
    #[test]
    fn missing_telemetry_grace_persistence_and_frozen_transition_target() {
        let mut s = State::restore(Settled { stage: 2 });
        run(&mut s, None, 4.);
        assert_eq!(s.settled.stage, 2);
        run(&mut s, None, 35.);
        assert_eq!(s.settled.stage, 0);
        s.transition = Some((1, 0.));
        run(&mut s, Some(0.), 1.3);
        assert_eq!(s.settled.stage, 1);
        let saved = serde_json::to_string(&s.settled).unwrap();
        assert_eq!(State::restore(serde_json::from_str(&saved).unwrap()).settled.stage, 1);
    }
    #[test]
    fn particles_are_seeded_bounded_and_reduced_motion_is_still() {
        let art = &catalogue()["forest"];
        let mut s = State::default();
        run(&mut s, Some(1.), 30.);
        let a = particles("a", &s, art, 20, 0.32, false);
        let b = particles("b", &s, art, 20, 0.32, false);
        assert_eq!(a.len(), 18);
        assert_ne!(a[0].x, b[0].x);
        assert!(a.iter().all(|p| p.x.abs() <= 31. && (0. ..=0.48).contains(&p.alpha)));
        assert!(particles("a", &s, art, 20, 0.32, true).is_empty());
        let ids: Vec<_> = (0..100).map(|i| i.to_string()).collect();
        let allocations = budgets(ids.iter().map(|id| (id.as_str(), 18)));
        assert_eq!(allocations.values().sum::<usize>(), 120);
        assert_eq!(allocations["0"], 18);
        assert_eq!(allocations["99"], 0);
    }
    #[test]
    fn invalid_signals_and_pause_cannot_skip_growth_or_create_catchup() {
        let art = &catalogue()["forest"];
        let mut s = State::default();
        s.step(Some(f64::NAN), f64::NAN, &art.profile);
        assert_eq!(s.seconds, 0.);
        s.step(Some(f64::INFINITY), 10000., &art.profile);
        assert_eq!(s.seconds, 0.25);
        assert_eq!(s.structural, 0.);
        s.step(Some(100.), 0.25, &art.profile);
        assert!(s.structural > 0. && s.structural < 1.);
        assert_eq!(s.settled.stage, 0);
    }

    #[test]
    fn all_biomes_fit_the_existing_reserved_footprint_and_keep_mask_alignment() {
        assert_eq!(catalogue().len(), 14);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/pillars");
        for (biome, art) in catalogue() {
            assert_eq!(art.profile.whirlwind.maximum_visible_global, 120);
            assert!(art.foundation.size_px[0] as f64 <= crate::resonance::SANCTUARY * 2.);
            for stage in &art.stages {
                let base = image::open(root.join(biome).join(&stage.path)).unwrap().into_rgba8();
                let mask = image::open(root.join(biome).join(&stage.emission_path)).unwrap();
                assert_eq!([base.width(), base.height()], stage.size_px);
                assert_eq!((base.width(), base.height()), (mask.width(), mask.height()));
                assert!(base.get_pixel(stage.anchor_px[0] as u32, stage.anchor_px[1] as u32)[3] > 0);
                let body = image::open(root.join(biome).join(&stage.body_path)).unwrap().into_rgba8();
                assert_eq!([body.width(), body.height()], stage.body_size_px);
                let foundation = image::open(root.join(biome).join(&art.foundation.path)).unwrap().into_rgba8();
                let mut assembled = image::RgbaImage::new(base.width(), base.height());
                image::imageops::overlay(
                    &mut assembled,
                    &body,
                    (stage.anchor_px[0] - stage.body_anchor_px[0]) as i64,
                    (stage.anchor_px[1] - stage.body_anchor_px[1]) as i64,
                );
                image::imageops::overlay(
                    &mut assembled,
                    &foundation,
                    (stage.anchor_px[0] - art.foundation.anchor_px[0]) as i64,
                    (stage.anchor_px[1] - art.foundation.anchor_px[1]) as i64,
                );
                assert_eq!(assembled, base, "{biome}: anchored bodies must reconstruct the full stage exactly");
            }
        }
    }
}
