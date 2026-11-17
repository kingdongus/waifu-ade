//! Reversible Beacon presentation. Counts and completion accounting stay in
//! Activity/Energy; this controller never creates work or awards progress.
use super::{BANDS, stage};
use crate::world::Pt;
use serde::Deserialize;

pub const MIX_STEPS: u8 = 16;
pub fn path(p: &str) -> String {
    format!("sanctuary_v2/beacon_growth/{p}")
}

#[derive(Clone, Debug, Deserialize)]
pub struct Layer {
    pub path: String,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Stage {
    pub name: String,
    pub path: String,
    pub body: Layer,
    pub body_emission_mask: String,
    pub core_px: [f64; 2],
    pub fragments: Vec<Fragment>,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Fragment {
    pub asset_id: String,
    pub center_px: [f64; 2],
    pub scale: f64,
    pub bob_amplitude_px: f64,
    pub bob_period_s: f64,
    pub phase_rad: f64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Shard {
    pub id: String,
    pub path: String,
    pub emission_mask: String,
    pub anchor_px: [f64; 2],
    pub size_px: [u32; 2],
}
#[derive(Clone, Debug, Deserialize)]
pub struct Tuning {
    pub thresholds: [f64; 4],
    pub hysteresis: f64,
    pub rise_time_constant_s: f64,
    pub fall_time_constant_s: f64,
    pub transition_s: f64,
}
#[derive(Clone, Debug, Deserialize)]
pub struct Art {
    pub ground_anchor_px: [f64; 2],
    pub shared_foundation: Layer,
    pub stages: Vec<Stage>,
    pub fragments: Vec<Shard>,
    pub growth: Tuning,
}
impl Art {
    pub fn bundled() -> Self {
        let art: Self = serde_json::from_str(include_str!("../../../../assets/hearth/sanctuary_v2/beacon_growth/manifest.json")).unwrap();
        assert_eq!(art.stages.len(), 5);
        art
    }
    pub fn core(&self, frame: Frame, at: [f64; 2], scale: f64) -> Pt {
        let a = self.stages[frame.from].core_px;
        let b = self.stages[frame.to].core_px;
        Pt {
            x: at[0] + (lerp(a[0], b[0], frame.mix()) - self.ground_anchor_px[0]) * scale,
            y: at[1] + (lerp(a[1], b[1], frame.mix()) - self.ground_anchor_px[1]) * scale,
        }
    }
    pub fn pieces(&self, frame: Frame, seconds: f64, reduced: bool) -> Vec<Piece<'_>> {
        let (a, b) = (&self.stages[frame.from].fragments, &self.stages[frame.to].fragments);
        (0..a.len().max(b.len()))
            .map(|i| {
                // Missing pieces enter/leave at their own crown vicinity, never at (0,0).
                let left = a.get(i).or_else(|| b.get(i)).unwrap();
                let right = b.get(i).unwrap_or(left);
                let t = frame.mix();
                let alpha = lerp(if i < a.len() { 1. } else { 0. }, if i < b.len() { 1. } else { 0. }, t) as f32;
                let bob = if reduced {
                    0.
                } else {
                    (seconds / right.bob_period_s * std::f64::consts::TAU + right.phase_rad).sin()
                        * lerp(left.bob_amplitude_px, right.bob_amplitude_px, t)
                };
                Piece {
                    art: self.fragments.iter().find(|s| s.id == right.asset_id).unwrap(),
                    center: [lerp(left.center_px[0], right.center_px[0], t), lerp(left.center_px[1], right.center_px[1], t) + bob],
                    scale: lerp(left.scale, right.scale, t),
                    alpha,
                }
            })
            .collect()
    }
}
pub struct Piece<'a> {
    pub art: &'a Shard,
    pub center: [f64; 2],
    pub scale: f64,
    pub alpha: f32,
}
fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Preserve the established 0/1/3/6/10 busy-session bands. The normalized
/// midpoints sit safely inside the supplied hysteresis boundaries; variation
/// within each band is cosmetic. The raw count remains uncapped everywhere.
pub fn normalized(count: usize) -> f64 {
    let band = stage(count);
    let centres = [0., 0.25, 0.475, 0.71, 0.91];
    if band == 0 {
        return 0.;
    }
    let fraction = if band < 4 {
        (count - BANDS[band]) as f64 / (BANDS[band + 1] - BANDS[band]) as f64
    } else {
        (count - BANDS[4]) as f64 / (count as f64 + 10.)
    };
    centres[band] + fraction * 0.07
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub from: usize,
    pub to: usize,
    pub step: u8,
    pub intensity: f64,
}
impl Frame {
    pub fn mix(self) -> f64 {
        self.step as f64 / MIX_STEPS as f64
    }
}

#[derive(Default)]
pub struct Controller {
    initialized: bool,
    value: f64,
    target: f64,
    requested: usize,
    from: usize,
    to: usize,
    started: u64,
    last: u64,
}
impl Controller {
    pub fn update(&mut self, count: Option<usize>, now: u64, reduced: bool, tuning: &Tuning) {
        if !self.initialized {
            if let Some(count) = count {
                self.value = normalized(count);
                self.target = self.value;
                self.requested = stage(count);
                self.from = self.requested;
                self.to = self.requested;
                self.initialized = true;
                self.started = now;
            }
            self.last = now;
            return;
        }
        if let Some(count) = count {
            self.target = normalized(count);
        }
        let dt = (now.saturating_sub(self.last) as f64 / 1000.).min(0.25);
        self.last = now;
        let tau = if self.target > self.value { tuning.rise_time_constant_s } else { tuning.fall_time_constant_s };
        self.value += (self.target - self.value) * (1. - (-dt / tau).exp());
        if (self.target - self.value).abs() < 0.0001 {
            self.value = self.target;
        }
        while self.requested < 4 && self.value > tuning.thresholds[self.requested] + tuning.hysteresis {
            self.requested += 1;
        }
        while self.requested > 0 && self.value < tuning.thresholds[self.requested - 1] - tuning.hysteresis {
            self.requested -= 1;
        }
        if reduced || now.saturating_sub(self.started) as f64 >= tuning.transition_s * 1000. {
            self.from = self.to;
        }
        if self.from == self.to && self.to != self.requested {
            self.from = self.to;
            self.to = self.requested;
            self.started = now;
        }
        if reduced {
            self.from = self.to;
        }
    }
    pub fn frame(&self, now: u64, tuning: &Tuning) -> Frame {
        let t =
            if self.from == self.to { 1. } else { (now.saturating_sub(self.started) as f64 / (tuning.transition_s * 1000.)).clamp(0., 1.) };
        Frame { from: self.from, to: self.to, step: (t * MIX_STEPS as f64).round() as u8, intensity: self.value }
    }
    pub fn settling(&self, now: u64, tuning: &Tuning) -> bool {
        (self.target - self.value).abs() > 0.0001 || self.from != self.to && self.frame(now, tuning).step < MIX_STEPS
    }
}

/// Mix premultiplied coverage, then return straight RGBA for normal upload.
/// Ordinary over-blending two fading bodies would darken shared opaque pixels.
pub fn mix_pixels(a: &image::RgbaImage, b: &image::RgbaImage, step: u8) -> image::RgbaImage {
    assert_eq!(a.dimensions(), b.dimensions());
    let t = f64::from(step.min(MIX_STEPS)) / f64::from(MIX_STEPS);
    image::RgbaImage::from_fn(a.width(), a.height(), |x, y| {
        let (a, b) = (a.get_pixel(x, y), b.get_pixel(x, y));
        let alpha = lerp(a[3] as f64, b[3] as f64, t);
        if alpha == 0. {
            return image::Rgba([0; 4]);
        }
        image::Rgba([0, 1, 2, 3].map(|i| {
            if i == 3 { alpha.round() as u8 } else { (lerp(a[i] as f64 * a[3] as f64, b[i] as f64 * b[3] as f64, t) / alpha).round() as u8 }
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::super::BEACON;
    use super::*;
    fn advance(c: &mut Controller, count: Option<usize>, start: u64, seconds: u64, reduced: bool) {
        let art = Art::bundled();
        for now in (start..=start + seconds * 1000).step_by(16) {
            c.update(count, now, reduced, &art.growth);
        }
    }
    #[test]
    fn existing_count_bands_survive_normalization_and_startup() {
        let art = Art::bundled();
        for count in 0..1000 {
            let mut c = Controller::default();
            c.update(Some(count), 100, false, &art.growth);
            let f = c.frame(100, &art.growth);
            assert_eq!(f.from, stage(count));
            assert_eq!(f.to, stage(count));
            assert_eq!(art.growth.thresholds.iter().filter(|&&v| normalized(count) > v).count(), stage(count));
        }
    }
    #[test]
    fn missing_telemetry_holds_but_valid_zero_recedes_and_reduced_motion_preserves_data() {
        let art = Art::bundled();
        let mut c = Controller::default();
        c.update(Some(15), 0, false, &art.growth);
        advance(&mut c, None, 16, 20, false);
        assert_eq!(c.frame(20016, &art.growth).to, 4);
        advance(&mut c, Some(0), 20032, 25, false);
        assert_eq!(c.frame(45032, &art.growth).to, 0);
        assert!(!c.settling(45032, &art.growth));
        advance(&mut c, Some(6), 45048, 20, true);
        let f = c.frame(65048, &art.growth);
        assert_eq!(f.from, 3);
        assert_eq!(f.to, 3);
        let still = art.pieces(f, 0., true);
        let later = art.pieces(f, 37., true);
        assert_eq!(still.iter().map(|p| p.center).collect::<Vec<_>>(), later.iter().map(|p| p.center).collect::<Vec<_>>());
    }
    #[test]
    fn fragments_and_core_follow_the_same_transition_without_moving_the_foundation() {
        let art = Art::bundled();
        let frame = Frame { from: 2, to: 4, step: 8, intensity: 0.7 };
        let core = art.core(frame, [BEACON.x, BEACON.y], 1.);
        assert_eq!(core.y, BEACON.y + (148. + 72.) / 2. - 244.);
        let pieces = art.pieces(frame, 0., true);
        assert_eq!(pieces.len(), 3);
        assert_eq!(pieces[2].alpha, 0.5);
        assert_eq!(pieces[2].center, [64., 22.]);
    }
    #[test]
    fn opacity_mixing_keeps_shared_stone_solid_and_fading_edges_unpolluted() {
        let a = image::RgbaImage::from_pixel(1, 1, image::Rgba([50, 80, 100, 255]));
        let b = image::RgbaImage::from_pixel(1, 1, image::Rgba([250, 0, 0, 0]));
        assert_eq!(mix_pixels(&a, &a, 8).get_pixel(0, 0).0, [50, 80, 100, 255]);
        assert_eq!(mix_pixels(&a, &b, 8).get_pixel(0, 0).0, [50, 80, 100, 128]);
    }
    #[test]
    fn delivered_layers_preserve_foundation_and_emission_coverage() {
        let art = Art::bundled();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/hearth");
        let load = |p: &str| image::open(root.join(path(p))).unwrap().into_rgba8();
        let foundation = load(&art.shared_foundation.path);
        let mut last_top = 256;
        for stage in &art.stages {
            let body = load(&stage.body.path);
            let emission = load(&stage.body_emission_mask);
            let assembled = load(&stage.path);
            assert_eq!(body.dimensions(), (128, 256));
            assert_eq!(emission.dimensions(), body.dimensions());
            let top = assembled.enumerate_pixels().filter(|(_, _, p)| p[3] > 0).map(|(_, y, _)| y).min().unwrap();
            assert!(top < last_top, "{} must grow upward", stage.name);
            last_top = top;
            for ((x, y, p), mask) in body.enumerate_pixels().zip(emission.pixels()) {
                assert!(mask[3] <= p[3], "emission outside {} body", stage.name);
                // The authored body mount covers six pixels of the top plinth.
                // The actual foundation below mount_bottom_y=218 is invariant.
                if y >= 218 && foundation.get_pixel(x, y)[3] > 0 {
                    assert_eq!(assembled.get_pixel(x, y), foundation.get_pixel(x, y), "foundation changes in {}", stage.name);
                    assert_eq!(p[3], 0, "foundation drawn twice in {}", stage.name);
                }
            }
        }
    }
}
