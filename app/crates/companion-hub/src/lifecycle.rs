//! Engine-independent size controller. Presence is a separate explicit lifecycle signal.
//! Zero work means minimum supported footprint, never automatic disappearance.
#[derive(Clone, Debug)]
pub struct SizeController {
    pub size: f64,
    pub target: f64,
    filtered: f64,
    candidate: f64,
    dwell: f64,
    start: f64,
    elapsed: f64,
    duration: f64,
}
fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}
impl SizeController {
    pub fn new(size: f64) -> Self {
        let size = if size.is_finite() { size.clamp(0.0, 1.0) } else { 0.0 };
        Self { size, target: size, filtered: size, candidate: size, dwell: 0.0, start: size, elapsed: 0.0, duration: 8.0 }
    }
    pub fn active(&self, demand: f64) -> bool {
        (self.size - self.target).abs() > 0.00001 || ((demand * 10.).round() / 10. - self.target).abs() >= 0.06
    }
    /// demand is normalized shell extent, not absolute island radius.
    /// shrink_blocked protects occupied terrain during encounter/actor reservations.
    /// Call in bounded simulation substeps; do not replay a background wall-clock gap.
    pub fn update(&mut self, demand: f64, dt: f64, shrink_blocked: bool) -> f64 {
        if !dt.is_finite() || dt <= 0.0 || !demand.is_finite() {
            return self.size;
        }
        let dt = dt.min(0.25);
        self.filtered = demand.clamp(0.0, 1.0) + (self.filtered - demand.clamp(0.0, 1.0)) * (-dt / 8.0).exp();
        let next = (self.filtered * 10.0).round() / 10.0;
        if (next - self.target).abs() < 0.06 {
            self.dwell = 0.0;
            self.candidate = self.target;
        } else {
            if (next - self.candidate).abs() > 0.001 {
                self.candidate = next;
                self.dwell = 0.0;
            }
            self.dwell += dt;
            let shrinking = self.candidate < self.target;
            let required = if shrinking { 24.0 } else { 4.0 }; // 4s dwell + 20s shrink grace.
            if self.dwell >= required && !(shrinking && shrink_blocked) {
                self.start = self.size;
                self.target = self.candidate;
                self.elapsed = 0.0;
                self.duration = if self.target < self.start { 12.0 } else { 8.0 };
                self.dwell = 0.0;
            }
        }
        if !(shrink_blocked && self.target < self.size) {
            self.elapsed += dt;
            self.size = self.start + (self.target - self.start) * smooth(self.elapsed / self.duration);
        }
        self.size
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub x: f64,
    pub y: f64,
    pub native_scale: f64,
}
/// Terrain growth is intentionally absent from prop placement.
pub fn sprite_origin(anchor: Anchor, pivot: [f64; 2]) -> [f64; 2] {
    [anchor.x - pivot[0] * anchor.native_scale, anchor.y - pivot[1] * anchor.native_scale]
}
/// Existing landmarks must have required_growth=0 after protected-core construction.
/// Peripheral ecology is revealed after support exists and retires ahead of shrink.
pub fn prop_opacity(required_growth: f64, current: f64, lag_or_lookahead: f64) -> f64 {
    if required_growth <= 0.0 {
        return 1.0;
    }
    let hi = (required_growth + 0.10).min(1.0);
    if hi <= required_growth {
        return 0.0;
    } // require support margin, do not pop at full extent.
    smooth((current.min(lag_or_lookahead) - required_growth) / (hi - required_growth))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn low_amplitude_noise_does_not_retarget() {
        let mut c = SizeController::new(0.5);
        for i in 0..36000 {
            c.update(if i % 2 == 0 { 0.52 } else { 0.48 }, 1.0 / 60.0, false);
        }
        assert_eq!(c.target, 0.5);
        assert_eq!(c.size, 0.5);
    }
    #[test]
    fn zero_work_keeps_supported_core() {
        let mut c = SizeController::new(1.0);
        for _ in 0..24000 {
            c.update(0.0, 1.0 / 60.0, false);
        }
        assert_eq!(c.size, 0.0); /* zero shell extent is still a terrain core */
    }
    #[test]
    fn shrink_grace_prevents_short_dips() {
        let mut c = SizeController::new(1.0);
        for _ in 0..600 {
            c.update(0.0, 1.0 / 60.0, false);
        }
        assert_eq!(c.size, 1.0);
    }
    #[test]
    fn occupied_terrain_does_not_contract() {
        let mut c = SizeController::new(1.0);
        for _ in 0..30000 {
            c.update(0.0, 1.0 / 60.0, true);
        }
        assert_eq!(c.size, 1.0);
    }
    #[test]
    fn retargets_are_continuous_and_bounded() {
        let mut c = SizeController::new(0.5);
        let mut prev = c.size;
        for i in 0..30000 {
            let n = c.update(if (i / 3000) % 2 == 0 { 1.0 } else { 0.0 }, 1.0 / 60.0, false);
            assert!((0.0..=1.0).contains(&n));
            assert!((n - prev).abs() < 0.004);
            prev = n;
        }
    }
    #[test]
    fn invalid_inputs_do_not_mutate() {
        let mut c = SizeController::new(0.3);
        assert_eq!(c.update(f64::NAN, 1.0, false), 0.3);
        assert_eq!(c.update(0.0, -1.0, false), 0.3);
    }
    #[test]
    fn prop_positions_ignore_terrain_size() {
        let a = Anchor { x: 310.0, y: 475.0, native_scale: 1.0 };
        let p = sprite_origin(a, [199.0, 319.0]);
        assert_eq!(p, [111.0, 156.0]);
        for _size in 0..100 {
            assert_eq!(sprite_origin(a, [199.0, 319.0]), p);
        }
    }
    #[test]
    fn unsupported_props_are_hidden() {
        assert_eq!(prop_opacity(0.6, 0.5, 0.7), 0.0);
        assert_eq!(prop_opacity(0.6, 0.8, 0.5), 0.0);
        assert_eq!(prop_opacity(0.0, 0.0, 0.0), 1.0);
    }
}

/// Reversible presence; geometry is established before decorative props appear.
#[derive(Clone, Debug)]
pub struct Presence {
    pub coverage: f64,
    pub present: bool,
}
impl Presence {
    pub fn new(established: bool) -> Self {
        Self { coverage: if established { 1. } else { 0. }, present: true }
    }
    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0. || dt > 0.25 {
            return;
        }
        self.coverage = (self.coverage + if self.present { dt / 8. } else { -dt / 10. }).clamp(0., 1.);
    }
    pub fn ground(&self) -> f32 {
        smooth((self.coverage - 0.1) / 0.6) as f32
    }
    pub fn props(&self) -> f32 {
        smooth((self.coverage - 0.6) / 0.35) as f32
    }
    pub fn moving(&self) -> bool {
        if self.present { self.coverage < 1. } else { self.coverage > 0. }
    }
}
#[cfg(test)]
mod presence_tests {
    use super::*;
    #[test]
    fn reversible_ground_precedes_props() {
        let mut p = Presence::new(false);
        for _ in 0..300 {
            p.step(1. / 60.);
            assert!(p.props() <= p.ground());
        }
        let before = p.coverage;
        p.present = false;
        p.step(1. / 60.);
        assert!((p.coverage - before).abs() < 0.002);
        p.present = true;
        p.step(1. / 60.);
        assert!((p.coverage - before).abs() < 0.002);
        for _ in 0..600 {
            p.step(1. / 60.);
        }
        assert_eq!(p.ground(), 1.);
        p.present = false;
        for _ in 0..610 {
            p.step(1. / 60.);
            assert!(p.props() <= p.ground());
        }
        assert_eq!(p.coverage, 0.);
    }
}
