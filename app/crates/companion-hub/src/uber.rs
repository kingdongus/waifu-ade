//! Visual envelopes only. Session ownership and power assertions remain with the app.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Default)]
struct Envelope {
    from: f64,
    target: f64,
    at: f64,
}
impl Envelope {
    fn value(self, t: f64, reduced: bool) -> f64 {
        if reduced {
            return self.target;
        }
        let u = ((t - self.at) / if self.target > 0. { 1.4 } else { 2. }).clamp(0., 1.);
        self.from + (self.target - self.from) * u * u * (3. - 2. * u)
    }
    fn retarget(&mut self, on: bool, t: f64, reduced: bool) {
        *self = Self { from: self.value(t, reduced), target: if on { 1. } else { 0. }, at: t };
    }
}
#[derive(Default)]
pub struct State {
    pub ids: BTreeSet<String>,
    global: Envelope,
    local: BTreeMap<String, Envelope>,
    pub seconds: f64,
    activated: f64,
}
impl State {
    pub fn set(&mut self, ids: BTreeSet<String>, reduced: bool) {
        if self.ids.is_empty() != ids.is_empty() {
            self.global.retarget(!ids.is_empty(), self.seconds, reduced);
            if !ids.is_empty() {
                self.activated = self.seconds;
            }
        }
        for id in self.ids.symmetric_difference(&ids) {
            self.local.entry(id.clone()).or_default().retarget(ids.contains(id), self.seconds, reduced);
        }
        self.ids = ids;
    }
    pub fn step(&mut self, dt: f64, reduced: bool) {
        // A hidden/resumed renderer never catches up missed lightning/particles.
        if dt < 0.25 {
            self.seconds += dt.max(0.);
        }
        self.local.retain(|_, e| e.target > 0. || e.value(self.seconds, reduced) > 0.);
    }
    pub fn gain(&self, reduced: bool) -> f64 {
        self.global.value(self.seconds, reduced)
    }
    pub fn local(&self, id: &str, reduced: bool) -> f64 {
        self.local.get(id).map_or(0., |e| e.value(self.seconds, reduced))
    }
    pub fn lightning(&self, reduced: bool) -> f64 {
        if reduced || self.ids.is_empty() || self.gain(false) < 0.95 {
            return 0.;
        }
        let age = (self.seconds - self.activated - 2.).rem_euclid(6.);
        if age < 1.2 { (std::f64::consts::PI * age / 1.2).sin().powi(2) * 0.82 } else { 0. }
    }
}
/// Coverage spans through a possibly concave receiving-ground polygon.
/// One polygon intersection per row, rather than per effect pixel.
pub fn ground_spans(poly: &[[i32; 2]], y: f64, xs: &mut Vec<f64>) {
    xs.clear();
    for (a, b) in poly.iter().zip(poly.iter().cycle().skip(1)).take(poly.len()) {
        if (a[1] as f64 > y) != (b[1] as f64 > y) {
            xs.push((b[0] - a[0]) as f64 * (y - a[1] as f64) / (b[1] - a[1]) as f64 + a[0] as f64);
        }
    }
    xs.sort_by(f64::total_cmp);
}
#[cfg(test)]
mod tests {
    use super::*;
    fn ids(v: &[&str]) -> BTreeSet<String> {
        v.iter().map(|s| s.to_string()).collect()
    }
    #[test]
    fn clipped_ground_handles_concave_edges_and_void() {
        let poly = [[0, 0], [10, 0], [10, 10], [7, 10], [7, 3], [3, 3], [3, 10], [0, 10]];
        let mut xs = vec![];
        ground_spans(&poly, 5., &mut xs);
        assert_eq!(xs, vec![0., 3., 7., 10.]);
        ground_spans(&poly, -1., &mut xs);
        assert!(xs.is_empty());
        ground_spans(&poly, 1., &mut xs);
        assert_eq!(xs, vec![0., 10.]);
    }
    #[test]
    fn ownership_and_interruption() {
        let mut s = State::default();
        s.set(ids(&["a"]), false);
        s.seconds = 0.7;
        assert!((s.gain(false) - 0.5).abs() < 1e-9);
        s.set(ids(&["a", "b"]), false);
        assert!((s.gain(false) - 0.5).abs() < 1e-9);
        s.seconds = 2.;
        assert_eq!(s.gain(false), 1.);
        s.set(ids(&["b"]), false);
        assert_eq!(s.gain(false), 1.);
        s.set(ids(&[]), false);
        s.seconds = 3.;
        let before = s.gain(false);
        assert_eq!(s.lightning(false), 0.);
        s.set(ids(&["a"]), false);
        assert_eq!(s.gain(false), before);
        assert!(s.local("b", false) > 0.);
        s.seconds = 5.;
        assert_eq!(s.gain(false), 1.);
    }
    #[test]
    fn reduced_and_resume() {
        let mut s = State::default();
        s.set(ids(&["a"]), true);
        assert_eq!(s.gain(true), 1.);
        assert_eq!(s.lightning(true), 0.);
        s.step(60., false);
        assert_eq!(s.seconds, 0.);
        s.set(ids(&[]), true);
        assert_eq!(s.gain(true), 0.);
    }
}
