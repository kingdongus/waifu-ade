//! A single crossing in the whole sky, unrelated to the number or activity of projects.
use crate::{
    js::Rng,
    world::{Camera, Pt, Viewport},
};

pub const KINDS: [&str; 5] = ["cathedral_whale", "ruins_whale", "cloud_dragon", "freighter", "shoal"];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flight {
    pub kind: usize,
    pub depth: usize,
    pub elapsed: f64,
    height: f64,
    origin: Pt,
}

impl Flight {
    pub fn new(kind: usize, depth: usize, height: f64, camera: Camera, view: Viewport) -> Self {
        Self { kind, depth, height, elapsed: 0., origin: center(camera, view) }
    }
    pub fn duration(&self) -> f64 {
        let seconds = [82., 65., 50.][self.depth];
        if self.kind == 4 { seconds * 0.68 } else { seconds }
    }
    pub fn frame(&self) -> usize {
        let period = [5.8, 5.8, 4.25, 3.2, 2.4][self.kind];
        ((self.elapsed / period).fract() * 24.) as usize
    }
    pub fn color(&self, rgb: [u8; 3]) -> [u8; 3] {
        let luma = rgb[0] as f32 * 0.28 + rgb[1] as f32 * 0.56 + rgb[2] as f32 * 0.16;
        let (saturation, contrast) = [(0.13, 0.55), (0.38, 0.67), (0.65, 0.72)][self.depth];
        std::array::from_fn(|i| ([19., 26., 46.][i] + contrast * (luma + saturation * (rgb[i] as f32 - luma))) as u8)
    }
    pub fn placement(&self, camera: Camera, view: Viewport) -> ([f64; 4], f32) {
        let (parallax, size, opacity) = [(0.18, 0.79, 0.49), (0.41, 0.96, 0.63), (0.69, 1.08, 0.70)][self.depth];
        let now = center(camera, view);
        let z = camera.zoom.powf(parallax * 0.45);
        let w = view.width.min(1500.) * 0.24 * size * z * if self.kind == 4 { 0.64 } else { 1. };
        let h = w * 0.5625;
        let progress = self.elapsed / self.duration();
        let x = view.width - progress * (view.width + w) + (self.origin.x - now.x) * parallax * camera.zoom;
        let y = view.height * self.height - h * 0.5 + (self.origin.y - now.y) * parallax * camera.zoom + 5. * (self.elapsed * 0.72).sin();
        let fade = (self.elapsed.min(self.duration() - self.elapsed) / 2.).clamp(0., 1.);
        ([x, y, w, h], opacity * fade as f32)
    }
}

fn center(camera: Camera, view: Viewport) -> Pt {
    camera.screen_point(Pt { x: view.width / 2., y: view.height / 2. })
}

pub struct Schedule {
    rng: Rng,
    // Fraction of a nominal interval left. Changing frequency preserves progress.
    remaining: f64,
    pub flight: Option<Flight>,
}

impl Schedule {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        Self { remaining: 0.65 + 0.7 * rng.next(), rng, flight: None }
    }

    pub fn advance(&mut self, dt: f64, per_hour: u32, camera: Camera, view: Viewport) {
        if per_hour == 0 {
            self.flight = None;
            return;
        }
        self.remaining -= dt * per_hour as f64 / 3600.;
        if let Some(f) = &mut self.flight {
            f.elapsed += dt;
            if f.elapsed >= f.duration() {
                self.flight = None
            }
        }
        if self.remaining <= 0. {
            self.remaining = 0.65 + 0.7 * self.rng.next();
            let kind = self.rng.next_u32() as usize % KINDS.len();
            let depth = self.rng.next_u32() as usize % 3;
            let height = if self.rng.next() < 0.65 { 0.16 } else { 0.70 } + 0.13 * self.rng.next();
            self.flight = Some(Flight::new(kind, depth, height, camera, view));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const VIEW: Viewport = Viewport { width: 1280., height: 800. };
    const CAM: Camera = Camera { x: 0., y: 0., zoom: 1. };

    #[test]
    fn intervals_follow_active_time_and_rate_without_catch_up() {
        let mut rare = Schedule::new(72);
        let mut busy = Schedule::new(72);
        for _ in 0..900 {
            rare.advance(0., 2, CAM, VIEW);
            busy.advance(0., 4, CAM, VIEW);
        }
        let wait = rare.remaining * 3600. / 4.;
        busy.advance(wait + 1., 4, CAM, VIEW);
        rare.advance(wait + 1., 2, CAM, VIEW);
        assert!(rare.flight.is_none() && busy.flight.is_some());
        rare.advance(wait, 2, CAM, VIEW);
        assert_eq!(rare.flight, busy.flight);
        busy.advance(10000., 0, CAM, VIEW);
        assert!(busy.flight.is_none());
        busy.advance(1., 4, CAM, VIEW);
        assert!(busy.flight.is_none());
        rare.advance(100., 2, CAM, VIEW);
        assert!(rare.flight.is_none());
    }

    #[test]
    fn closer_planes_move_more_and_keep_more_colour() {
        let mut prev = (0., 0);
        for depth in 0..3 {
            let mut f = Flight::new(0, depth, 0.2, CAM, VIEW);
            let start = f.placement(CAM, VIEW).0;
            f.elapsed = f.duration() / 2.;
            let mid = f.placement(CAM, VIEW).0;
            let shifted = f.placement(Camera { x: 100., ..CAM }, VIEW).0;
            let pan = mid[0] - shifted[0];
            // Compare equal-luma swatches to cancel the blue haze on the far plane.
            let colour = f.color([210, 20, 20])[0] - f.color([20, 115, 20])[0];
            assert!(pan > prev.0 && pan < 100.);
            assert!(colour > prev.1);
            prev = (pan, colour);
            f.elapsed = f.duration();
            let end = f.placement(CAM, VIEW).0;
            assert!(start[0] >= VIEW.width && mid[0] > 0. && mid[0] < VIEW.width && end[0] + end[2] < 0.001);
        }
    }
}
