//! Text effects: per-letter colour and offset at time `t` ms since the effect
//! started (`None` = still). A port of box.js `fxLetter`.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Letter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    pub dx: f64,
    pub dy: f64,
}

/// JS `Math.round`: halves go up.
fn js_round(x: f64) -> f64 {
    (x + 0.5).floor()
}

fn hsl(h: f64, s: f64, l: f64) -> String {
    let k = |n: f64| (n + h / 30.0) % 12.0;
    let a = s * f64::min(l, 1.0 - l);
    let f = |n: f64| js_round(255.0 * (l - a * f64::min(k(n) - 3.0, 9.0 - k(n)).clamp(-1.0, 1.0))) as u8;
    format!("#{:02x}{:02x}{:02x}", f(0.0), f(8.0), f(4.0))
}

/// JS `ToInt32`.
fn to_i32(x: f64) -> i32 {
    (x as i64) as i32
}

/// Small stable noise in [-1, 1] (box.js `noise`).
pub fn noise(i: i64, j: i64) -> f64 {
    let mut h = to_i32((i * 374761393 + j * 668265263) as f64).wrapping_mul(1274126177);
    h = (h ^ ((h as u32 >> 13) as i32)).wrapping_mul(1103515245);
    let u = (h ^ ((h as u32 >> 16) as i32)) as u32;
    u as f64 / 4294967295.0 * 2.0 - 1.0
}

pub fn letter(fx: &str, i: usize, t: Option<f64>, size: f64) -> Letter {
    let still = t.is_none();
    let t = t.unwrap_or(0.0);
    let i_f = i as f64;
    match fx {
        "rainbow" => Letter { color: Some(hsl((i_f * 28.0 + if still { 0.0 } else { t * 0.3 }) % 360.0, 0.85, 0.7)), dx: 0.0, dy: 0.0 },
        "wave" => {
            let amp = size * 0.16;
            Letter { color: None, dx: 0.0, dy: -f64::sin(if still { 0.0 } else { t * 0.009 } + i_f * 0.55) * amp }
        }
        "shake" if !still => {
            let step = (t / 45.0).floor() as i64;
            let amp = f64::max(1.0, size * 0.07);
            Letter { color: None, dx: noise(i as i64, step) * amp, dy: noise(i as i64 + 97, step) * amp }
        }
        _ => Letter { color: None, dx: 0.0, dy: 0.0 },
    }
}

/// Opacity of a `pulse` effect at `t` ms (a 900 ms loop from 0.35 to 1).
pub fn pulse_opacity(t: Option<f64>) -> f64 {
    match t {
        None => 1.0,
        Some(t) => {
            let phase = (t % 900.0) / 900.0;
            let tri = if phase < 0.5 { phase * 2.0 } else { 2.0 - phase * 2.0 };
            0.35 + 0.65 * tri
        }
    }
}

/// Her plate colour mixed toward white, for bold and headings (main.js `lighten`).
pub fn lighten(hex: &str, amount: f64) -> String {
    let n = u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(0xffffff);
    let ch = |shift: u32| {
        let c = ((n >> shift) & 255) as f64;
        js_round(c + (255.0 - c) * amount) as u8
    };
    format!("#{:02x}{:02x}{:02x}", ch(16), ch(8), ch(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighten_matches_js() {
        // Values printed by main.js `lighten` itself.
        assert_eq!(lighten("#FFD06A", 0.45), "#ffe5ad");
        assert_eq!(lighten("#78C9B7", 0.45), "#b5e1d7");
        assert_eq!(lighten("#000000", 0.5), "#808080");
    }
}
