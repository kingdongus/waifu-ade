//! JavaScript number semantics the generators depend on. A different last bit
//! in a random draw or a comparison would grow a different island, so these
//! follow V8 exactly where it matters.

use std::f64::consts::PI;

pub const TAU: f64 = PI * 2.0;

pub fn sin(x: f64) -> f64 {
    libm::sin(x)
}
pub fn cos(x: f64) -> f64 {
    libm::cos(x)
}
pub fn log(x: f64) -> f64 {
    libm::log(x)
}

/// V8's `Math.hypot`: normalized to the largest argument, Kahan-summed.
pub fn hypot(a: f64, b: f64) -> f64 {
    let (x, y) = (a.abs(), b.abs());
    if x.is_infinite() || y.is_infinite() {
        return f64::INFINITY;
    }
    if x.is_nan() || y.is_nan() {
        return f64::NAN;
    }
    let max = x.max(y);
    if max == 0.0 {
        return 0.0;
    }
    let (mut sum, mut compensation) = (0.0f64, 0.0f64);
    for v in [x, y] {
        let n = v / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

/// `Math.round`: halves go up, also for negatives (`Math.round(-2.5) == -2`).
pub fn round(x: f64) -> f64 {
    let f = x.floor();
    if x - f >= 0.5 { f + 1.0 } else { f }
}

/// `Math.max`/`Math.min` over a list (−∞/+∞ when empty, like JS).
pub fn max_of(it: impl IntoIterator<Item = f64>) -> f64 {
    it.into_iter().fold(f64::NEG_INFINITY, f64::max)
}
pub fn min_of(it: impl IntoIterator<Item = f64>) -> f64 {
    it.into_iter().fold(f64::INFINITY, f64::min)
}

/// FNV-1a over each code point's first UTF-16 unit (`for (const c of text) c.charCodeAt(0)`).
pub fn hash_seed(text: &str) -> u32 {
    let mut seed: u32 = 2166136261;
    for c in text.chars() {
        let mut buf = [0u16; 2];
        let unit = c.encode_utf16(&mut buf)[0];
        seed = (seed ^ unit as u32).wrapping_mul(16777619);
    }
    seed
}

/// A linear congruential generator in 32-bit arithmetic: `seed = seed·1664525 + 1013904223`. The islands'
/// recorded shapes depend on its exact sequence.
#[derive(Debug, Clone)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Rng {
        Rng(seed)
    }
    /// A generator seeded by a text, such as a project's path.
    pub fn from_text(text: &str) -> Rng {
        Rng(hash_seed(text))
    }
    pub fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        self.0
    }
    pub fn next(&mut self) -> f64 {
        self.next_u32() as f64 / 4294967296.0
    }
}

/// `n.toString(16).padStart(2,'0')` for a byte.
pub fn hex2(n: f64) -> String {
    format!("{:02x}", n as u32)
}

pub fn parse_hex(c: &str) -> [f64; 3] {
    let c = c.trim_start_matches('#');
    [0, 2, 4].map(|i| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_and_hypot_follow_js() {
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(0.49999999999999994), 0.0);
        assert_eq!(hypot(3.0, 4.0), 5.0);
        assert_eq!(hypot(0.0, 0.0), 0.0);
    }

    #[test]
    fn lcg_matches_js() {
        // seed=1: (1664525+1013904223)>>>0 = 1015568748
        let mut r = Rng::new(1);
        assert_eq!(r.next_u32(), 1015568748);
    }
}
