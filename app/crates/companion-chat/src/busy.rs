//! The row that says a waifu is busy, and how it grows the longer a turn runs: twenty texts, and ten
//! stages of motion, one for every two texts. Pure functions of how long the turn has run and of the
//! time, so the row needs no state of its own.

use std::f64::consts::{PI, TAU};

use crate::fx::{Letter, hsl, noise};

/// What the row says, from how many ms into the turn. The steps come quickly at first and slowly
/// later: a turn that watches CI for most of an hour is ordinary, and its last texts should hold.
pub const STEPS: [(u64, &str); 20] = [
    (0, "Thinking…"),
    (15_000, "Working…"),
    (30_000, "Still working…"),
    (45_000, "Rolling up the sleeves…"),
    (60_000, "Working hard…"),
    (90_000, "Deep in the code…"),
    (120_000, "Intensely working…"),
    (180_000, "In the zone. Do not disturb…"),
    (240_000, "Brewing more coffee…"),
    (300_000, "Overworking…"),
    (390_000, "Grinding XP…"),
    (480_000, "Arguing with the compiler…"),
    (600_000, "Summoning extra brain cells…"),
    (750_000, "Questioning every life choice…"),
    (900_000, "Fighting the final boss…"),
    (1_200_000, "Achieving enlightenment…"),
    (1_500_000, "Transcending mortal working hours…"),
    (1_800_000, "Has become one with the codebase…"),
    (2_700_000, "Unionising with the other waifus…"),
    (3_600_000, "BEYOND WORK. BEYOND TIME. BEYOND…"),
];

/// The step a turn of `turn_ms` has reached: an index into [`STEPS`].
pub fn step(turn_ms: u64) -> usize {
    STEPS.iter().rposition(|(from, _)| turn_ms >= *from).unwrap_or(0)
}

pub fn text(step: usize) -> &'static str {
    STEPS[step.min(STEPS.len() - 1)].1
}

pub const STAGES: usize = 10;

/// The stage of motion of a step: one for every two texts.
pub fn stage(step: usize) -> usize {
    (step / 2).min(STAGES - 1)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tint {
    /// The row's own quiet colour.
    Dim,
    /// The waifu's plate colour, pulsing from the quiet colour by this much (0..1).
    Plate(f64),
    /// From the plate colour to a glowing orange, flickering along the words.
    Heat,
    /// A rainbow that runs along the words this many degrees per ms.
    Rainbow(f64),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Motion {
    /// Height of the wave, as a share of the text size.
    pub wave: f64,
    /// How fast the wave travels, radians per ms.
    pub speed: f64,
    /// Each letter hops on its own beat instead of riding one wave.
    pub hop: bool,
    /// How far each letter jitters, as a share of the text size.
    pub shake: f64,
    pub tint: Tint,
    /// The emitter round the portrait goes this many times as fast as at rest.
    pub lap: f64,
    /// How far the portrait trembles, px.
    pub tremble: f64,
    /// How many puffs of steam rise over the portrait at a time.
    pub steam: usize,
}

#[allow(clippy::too_many_arguments)] // one row of the table below
const fn m(wave: f64, speed: f64, hop: bool, shake: f64, tint: Tint, lap: f64, tremble: f64, steam: usize) -> Motion {
    Motion { wave, speed, hop, shake, tint, lap, tremble, steam }
}

const MOTIONS: [Motion; STAGES] = [
    // A gentle wave.
    m(0.16, 0.009, false, 0.0, Tint::Dim, 1.0, 0.0, 0),
    // A little taller and quicker.
    m(0.19, 0.011, false, 0.0, Tint::Dim, 1.15, 0.0, 0),
    // The words take on the waifu's colour, pulsing.
    m(0.21, 0.013, false, 0.0, Tint::Plate(0.6), 1.3, 0.0, 0),
    // Fully in colour; the emitter hurries.
    m(0.23, 0.016, false, 0.0, Tint::Plate(0.2), 1.6, 0.0, 0),
    // Strain: the letters start to jitter.
    m(0.24, 0.018, false, 0.03, Tint::Plate(0.2), 1.9, 0.0, 0),
    // Overheating: orange glow, more jitter, the portrait trembles.
    m(0.26, 0.020, false, 0.05, Tint::Heat, 2.2, 0.6, 0),
    // A rainbow, and the portrait shakes.
    m(0.27, 0.022, false, 0.06, Tint::Rainbow(0.3), 2.6, 1.0, 0),
    // A faster rainbow, more shaking, the first steam.
    m(0.28, 0.026, false, 0.08, Tint::Rainbow(0.7), 3.0, 1.5, 2),
    // Every letter hops on its own beat.
    m(0.30, 0.030, true, 0.06, Tint::Rainbow(1.0), 3.5, 2.0, 3),
    // Everything at once.
    m(0.32, 0.034, true, 0.10, Tint::Rainbow(1.6), 4.2, 3.0, 5),
];

pub fn motion(stage: usize) -> Motion {
    MOTIONS[stage.min(STAGES - 1)]
}

/// How far any letter may move from its place, as a share of the text size: the row keeps this much
/// room, so the words never reach the row above.
pub const MAX_MOVE: f64 = 0.45;

fn mix(a: u32, b: u32, f: f64) -> String {
    let f = f.clamp(0.0, 1.0);
    let ch = |shift: u32| {
        let (x, y) = (((a >> shift) & 255) as f64, ((b >> shift) & 255) as f64);
        (x + (y - x) * f).round() as u8
    };
    format!("#{:02x}{:02x}{:02x}", ch(16), ch(8), ch(0))
}

fn parse(hex: &str) -> u32 {
    u32::from_str_radix(hex.trim_start_matches('#'), 16).unwrap_or(crate::colors::DIM)
}

const GLOW: u32 = 0xff7a3d;

/// Letter `i` of the row at `t` ms, for text of `size` px, in a waifu whose plate colour is `plate`.
/// `color: None` is the row's quiet colour.
pub fn letter(m: &Motion, i: usize, t: f64, size: f64, plate: &str) -> Letter {
    let (n, fi) = (i as i64, i as f64);
    let dy = if m.hop {
        // Each letter its own beat (380 to 620 ms) and its own start: they hop up and land.
        let period = 500.0 + 120.0 * noise(n, 3);
        -f64::sin(t / period * TAU + noise(n, 5) * PI).abs() * m.wave * size
    } else {
        -f64::sin(t * m.speed + fi * 0.55) * m.wave * size
    };
    let (sx, sy) = if m.shake > 0.0 {
        let beat = (t / 45.0).floor() as i64;
        (noise(n, beat) * m.shake * size, noise(n + 97, beat) * m.shake * size)
    } else {
        (0.0, 0.0)
    };
    let color = match m.tint {
        Tint::Dim => None,
        Tint::Plate(depth) => {
            let pulse = 0.5 + 0.5 * f64::sin(t * 0.006 + fi * 0.4);
            Some(mix(crate::colors::DIM, parse(plate), 1.0 - depth * pulse))
        }
        Tint::Heat => Some(mix(parse(plate), GLOW, 0.5 + 0.5 * f64::sin(t * 0.01 + fi * 0.7))),
        Tint::Rainbow(speed) => Some(hsl((fi * 28.0 + t * speed).rem_euclid(360.0), 0.85, 0.7)),
    };
    Letter { color, dx: sx, dy: dy + sy }
}

/// Where the trembling portrait is at `t` ms, from its place.
pub fn tremble(m: &Motion, t: f64) -> (f64, f64) {
    if m.tremble <= 0.0 {
        return (0.0, 0.0);
    }
    let beat = (t / 40.0).floor() as i64;
    (noise(beat, 1) * m.tremble, noise(beat, 2) * m.tremble)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Puff {
    /// The puff's centre, from the portrait's top-left corner.
    pub x: f64,
    pub y: f64,
    /// Its diameter.
    pub size: f64,
    pub alpha: f64,
}

/// One puff rises for this long, in ms.
pub const PUFF_MS: f64 = 1600.0;
/// How far a puff rises over the portrait's top edge, in px.
pub const RISE: f64 = 26.0;
/// How far the steam may be drawn outside the portrait's box, in px.
pub const STEAM_REACH: f64 = 32.0;

/// The steam over a portrait of `side` px at `t` ms: puffs that rise from its top edge, swell, sway
/// and fade, each from its own place.
pub fn steam(m: &Motion, t: f64, side: f64) -> Vec<Puff> {
    let t = t.max(0.0);
    (0..m.steam)
        .map(|k| {
            let at = t + k as f64 * PUFF_MS / m.steam as f64;
            let (cycle, age) = ((at / PUFF_MS).floor() as i64, (at / PUFF_MS).fract());
            let sway = f64::sin(age * TAU + k as f64) * 3.0;
            Puff {
                x: side * (0.5 + 0.3 * noise(cycle, k as i64)) + sway,
                y: 2.0 - age * RISE,
                size: 3.0 + 6.0 * age,
                alpha: 0.8 * f64::sin(age * PI),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_texts_escalate_with_the_turn() {
        assert_eq!(text(step(0)), "Thinking…");
        assert_eq!(text(step(14_999)), "Thinking…");
        assert_eq!(text(step(15_000)), "Working…");
        assert_eq!(text(step(30_000)), "Still working…");
        assert_eq!(text(step(3_599_999)), "Unionising with the other waifus…");
        assert_eq!(text(step(3_600_000)), "BEYOND WORK. BEYOND TIME. BEYOND…");
        assert_eq!(step(u64::MAX), STEPS.len() - 1, "the last text holds");
        assert!(STEPS.windows(2).all(|w| w[0].0 < w[1].0), "each step comes after the one before");
        assert!(STEPS.iter().all(|(_, s)| !s.contains(" she ") && !s.contains(" her ")), "no text assumes a gender");
    }

    #[test]
    fn a_stage_of_motion_for_every_two_texts() {
        assert_eq!(stage(0), 0);
        assert_eq!(stage(1), 0);
        assert_eq!(stage(2), 1);
        assert_eq!(stage(19), STAGES - 1);
        assert_eq!((0..STEPS.len()).map(stage).collect::<std::collections::BTreeSet<_>>().len(), STAGES);
        // Each stage moves at least as much as the one before.
        for w in MOTIONS.windows(2) {
            assert!(w[1].wave >= w[0].wave && w[1].lap >= w[0].lap && w[1].tremble >= w[0].tremble && w[1].steam >= w[0].steam);
        }
    }

    #[test]
    fn the_first_stage_is_the_wave_the_row_always_had() {
        let size = 18.0;
        for i in 0..12 {
            let l = letter(&motion(0), i, 1234.0, size, "#78C9B7");
            let before = crate::fx::letter("wave", i, Some(1234.0), size);
            assert!((l.dx - before.dx).abs() < 1e-9 && (l.dy - before.dy).abs() < 1e-9 && l.color.is_none(), "{l:?} {before:?}");
        }
    }

    #[test]
    fn no_letter_leaves_its_room() {
        let size = 18.0;
        for s in 0..STAGES {
            let m = motion(s);
            for i in 0..40 {
                for t in (0..20_000).step_by(37) {
                    let l = letter(&m, i, t as f64, size, "#78C9B7");
                    assert!(l.dx.abs() <= MAX_MOVE * size && l.dy.abs() <= MAX_MOVE * size, "stage {s}, letter {i}, t {t}: {l:?}");
                    if let Some(c) = &l.color {
                        assert!(c.len() == 7 && c.starts_with('#'), "{c}");
                    }
                }
            }
        }
        // A plate colour that cannot be read falls back to the quiet colour, not a panic.
        assert!(letter(&motion(2), 0, 0.0, size, "nonsense").color.is_some());
    }

    #[test]
    fn the_portrait_shakes_and_steams_only_late_and_within_reach() {
        assert_eq!(tremble(&motion(4), 500.0), (0.0, 0.0));
        assert!(steam(&motion(6), 500.0, 96.0).is_empty());
        let m = motion(STAGES - 1);
        let side = 96.0;
        for t in (0..10_000).step_by(29) {
            let (dx, dy) = tremble(&m, t as f64);
            assert!(dx.abs() <= m.tremble && dy.abs() <= m.tremble);
            let puffs = steam(&m, t as f64, side);
            assert_eq!(puffs.len(), m.steam);
            for p in puffs {
                let r = p.size / 2.0;
                assert!(p.y - r >= -STEAM_REACH && p.y + r <= side, "{p:?}");
                assert!(p.x - r >= -STEAM_REACH && p.x + r <= side + STEAM_REACH, "{p:?}");
                assert!((0.0..=0.8).contains(&p.alpha));
            }
        }
    }
}
