//! Fixed-size exterior droplet pool. Random values are sampled at birth, not per frame.
use gpui::{AnyElement, div, img, prelude::*, px};
use std::{path::Path, time::Instant};
#[derive(Clone, Copy, Default)]
struct Drop {
    width: f32,
    aspect: f32,
    life: f32,
    rest: f32,
    speed: f32,
    peak: f32,
    age: f32,
}
pub(super) struct Drips {
    drops: [Drop; 64],
    seed: u64,
    last: Option<Instant>,
}
impl Drips {
    pub fn new(seed: u64) -> Self {
        let mut s = Self { drops: [Drop::default(); 64], seed: seed.max(1), last: None };
        for i in 0..64 {
            s.spawn(i);
            let age = s.random(0., s.drops[i].life + s.drops[i].rest);
            s.drops[i].age = age;
        }
        s
    }
    fn random(&mut self, lo: f32, hi: f32) -> f32 {
        self.seed = (1664525u64.wrapping_mul(self.seed).wrapping_add(1013904223)) & 0xffff_ffff;
        lo + (hi - lo) * (self.seed as f64 / 4294967296.) as f32
    }
    fn spawn(&mut self, i: usize) {
        self.drops[i] = Drop {
            width: self.random(2.5, 6.5),
            aspect: self.random(2.4, 2.9),
            life: self.random(1.6, 4.4),
            rest: self.random(0.15, 0.8),
            speed: if i < 48 { self.random(8., 28.) } else { self.random(2., 6.) },
            peak: self.random(0.5, 0.9),
            age: 0.,
        };
    }
    pub fn step(&mut self, active: bool) {
        if !active {
            self.last = None;
            return;
        }
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(0., |t| now.duration_since(t).as_secs_f32().min(0.05));
        for i in 0..64 {
            self.drops[i].age += dt;
            if self.drops[i].age >= self.drops[i].life + self.drops[i].rest {
                self.spawn(i);
            }
        }
    }
    /// The droplets under the bottom edge alone, for a box `w` wide and no taller than they fall.
    pub fn fringe(&self, repo: &Path, w: f32) -> AnyElement {
        self.drops(repo, w, 22., 48)
    }
    pub fn layer(&self, repo: &Path, w: f32, h: f32) -> AnyElement {
        self.drops(repo, w, h, 0)
    }
    /// The droplets from the `from`th on: the first 48 run down the sides, the rest hang under the bottom.
    fn drops(&self, repo: &Path, w: f32, h: f32, from: usize) -> AnyElement {
        let content_w = (w - 32.).max(0.);
        let content_h = (h - 22.).max(0.);
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .children(self.drops.iter().enumerate().skip(from).filter_map(|(i, d)| {
                let height = d.width * d.aspect;
                let (x, y, max_travel) = if i < 48 {
                    let fraction = if i < 24 { 0.03 + i as f32 * 0.038 } else { 0.044 + (i - 24) as f32 * 0.038 };
                    (
                        if i < 24 { 5. } else { 16. + content_w + 5. },
                        2. + content_h * fraction,
                        (content_h * (1. - fraction) + 12. - height).max(0.),
                    )
                } else {
                    (16. + content_w * (0.04 + (i - 48) as f32 * 0.061), 2. + content_h + 4., (20. - height).max(0.))
                };
                let u = d.age / d.life;
                let travel = d.speed * d.age;
                let alpha = if !(0.0..1.0).contains(&u) {
                    0.
                } else {
                    d.peak * (u / 0.12).min(1.) * ((1. - u) / 0.35).min(1.) * ((max_travel - travel) / 6.).clamp(0., 1.)
                };
                (alpha > 0.).then(|| {
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y + travel))
                        .w(px(d.width))
                        .h(px(height))
                        .opacity(alpha)
                        .child(img(repo.join("app/assets/chat/assets/effects/wine_drop.png")).w_full().h_full())
                })
            }))
            .into_any_element()
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn pool_is_bounded_and_independently_sampled() {
        let s = super::Drips::new(42);
        assert_eq!(s.drops.len(), 64);
        for (i, d) in s.drops.iter().enumerate() {
            assert!((2.5..=6.5).contains(&d.width));
            assert!((1.6..=4.4).contains(&d.life));
            assert!(d.age <= d.life + d.rest);
            assert!(if i < 48 { (8.0..=28.0).contains(&d.speed) } else { (2.0..=6.0).contains(&d.speed) });
        }
        assert_ne!(s.drops[0].width, s.drops[1].width);
    }
}
