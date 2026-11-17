//! What a waifu's portrait shows while a reply is due: an emitter that travels round the portrait's
//! edge and leaves a trail of motes. A pure function of time, so it needs no state and no clock.

use crate::fx::noise;

/// One lap of the emitter round the portrait, in ms.
pub const LAP_MS: f64 = 2600.0;
/// A mote lives this long, in ms.
pub const LIFE_MS: f64 = 950.0;
/// One mote is emitted every so many ms.
pub const EVERY_MS: f64 = 50.0;
/// How far a mote may be drawn outside the portrait's box, in px: its drift and its own size.
pub const REACH: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mote {
    /// The mote's centre, from the portrait's top-left corner.
    pub x: f64,
    pub y: f64,
    /// The side of its square.
    pub size: f64,
    pub alpha: f64,
    /// The emitter itself, drawn brightest.
    pub head: bool,
}

/// The point `u` (0..1, clockwise from the top-left corner) of the way round a square of `side`, and
/// the direction that points out of the square there.
fn edge(u: f64, side: f64) -> ((f64, f64), (f64, f64)) {
    let d = u.rem_euclid(1.0) * 4.0;
    let along = d.fract() * side;
    match d as usize {
        0 => ((along, 0.0), (0.0, -1.0)),
        1 => ((side, along), (1.0, 0.0)),
        2 => ((side - along, side), (0.0, 1.0)),
        _ => ((0.0, side - along), (-1.0, 0.0)),
    }
}

/// The emitter and its trail at `t` ms, for a portrait of `side` px. The newest mote comes first.
/// Each mote keeps the place it was emitted at, drifts a little outwards and to the side, shrinks
/// and fades; none leaves the box widened by `REACH`.
pub fn motes(t: f64, side: f64) -> Vec<Mote> {
    let t = t.max(0.0);
    let ((hx, hy), _) = edge(t / LAP_MS, side);
    let mut out = vec![Mote { x: hx, y: hy, size: 4.0, alpha: 1.0, head: true }];
    let newest = (t / EVERY_MS).floor() as i64;
    for k in 0..(LIFE_MS / EVERY_MS) as i64 {
        let n = newest - k;
        if n < 0 {
            break;
        }
        let born = n as f64 * EVERY_MS;
        let age = ((t - born) / LIFE_MS).clamp(0.0, 1.0);
        let ((x, y), (ox, oy)) = edge(born / LAP_MS, side);
        // Outwards by up to 6 px, and up to 2.5 px along the edge either way: each mote its own.
        let out_by = age * (2.0 + 4.0 * (noise(n, 7) * 0.5 + 0.5));
        let aside = age * 2.5 * noise(n, 13);
        out.push(Mote {
            x: x + ox * out_by - oy * aside,
            y: y + oy * out_by + ox * aside,
            size: 1.0 + 2.0 * (1.0 - age),
            alpha: (1.0 - age).powf(1.5) * 0.9,
            head: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_emitter_goes_round_the_edge_once_a_lap() {
        let side = 96.0;
        let at = |t: f64| {
            let m = motes(t, side)[0];
            assert!(m.head);
            (m.x.round(), m.y.round())
        };
        assert_eq!(at(0.0), (0.0, 0.0));
        assert_eq!(at(LAP_MS * 0.25), (side, 0.0));
        assert_eq!(at(LAP_MS * 0.5), (side, side));
        assert_eq!(at(LAP_MS * 0.75), (0.0, side));
        assert_eq!(at(LAP_MS * 3.0), (0.0, 0.0));
        assert_eq!(at(LAP_MS * 0.125), (side / 2.0, 0.0), "at an even pace");
    }

    #[test]
    fn the_trail_fades_behind_it_and_stays_near_the_portrait() {
        let side = 96.0;
        for step in 0..600 {
            let t = step as f64 * 37.0;
            let all = motes(t, side);
            assert!(all.len() <= 1 + (LIFE_MS / EVERY_MS) as usize);
            for pair in all[1..].windows(2) {
                assert!(pair[0].alpha >= pair[1].alpha, "older is fainter at {t}");
            }
            for m in &all {
                assert!((0.0..=1.0).contains(&m.alpha));
                let half = m.size / 2.0;
                assert!(m.x - half >= -REACH && m.x + half <= side + REACH, "x {} at {t}", m.x);
                assert!(m.y - half >= -REACH && m.y + half <= side + REACH, "y {} at {t}", m.y);
            }
        }
        // A mote stays where it was emitted, give or take its drift: the trail does not slide with the emitter.
        let (a, b) = (motes(1000.0, side), motes(1000.0 + EVERY_MS, side));
        assert!((a[1].x - b[2].x).abs() < 1.0 && (a[1].y - b[2].y).abs() < 1.0);
        assert!(motes(0.0, side).len() == 2, "at the start there is the emitter and its first mote");
    }
}
