//! The sky beam: a column of light from the Beacon's core, as strong as the party is busy.
//! Nothing with nobody working, a thread for one or two, and wider, taller and brighter for
//! every waifu more, without a ceiling. What reaches the Beacon runs up it as a pulse.
use crate::world::{Camera, Pt, Viewport};

/// Pulses on their way up at once; a busier party's arrivals share them.
pub const MAX_PULSES: usize = 6;
/// How long a pulse takes from the core to the top.
pub const PULSE_SECONDS: f64 = 1.6;
/// How long the beam flares when a turn of work ends well, and how many flares it keeps.
pub const FLARE_SECONDS: f64 = 1.1;
pub const MAX_FLARES: usize = super::Energy::LIMIT;
/// The beam grows faster than it fades, as the Beacon does.
const RISE_SECONDS: f64 = 1.2;
const FALL_SECONDS: f64 = 2.2;

/// How much of a beam `count` working waifus make: nothing for none, more for each one more.
pub fn power(count: usize) -> f64 {
    (1.0 + count as f64).ln()
}

/// The beam at one moment, in view pixels. `foot_y` is the core, `top_y` where it has faded out.
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub x: f64,
    pub foot_y: f64,
    pub top_y: f64,
    /// Half the width of the body at the core; the halo is wider, the core thread narrower.
    pub half_width: f64,
    /// The body's opacity at the core.
    pub alpha: f32,
    /// Where each pulse is, from the core (0) to the top (1).
    pub pulses: Vec<f32>,
    /// A turn of work just ended well: 0 to 1 and back over `FLARE_SECONDS`.
    pub flare: f32,
}

#[derive(Debug, Default)]
pub struct SkyBeam {
    started: bool,
    power: f64,
    target: f64,
    last: f64,
    /// Time as the swirl counts it: faster the busier the party.
    swirl_phase: f64,
    pulses: Vec<f64>,
    /// When each flare starts; a success is announced while its wisp is still on its way.
    flares: Vec<f64>,
    /// Flares announced since the start (self-test).
    pub flared: u64,
}

impl SkyBeam {
    /// Take in how many are working at `now` (seconds). `None` while the count is unknown (the
    /// core is down): the beam holds. The first count is shown at once; later ones are eased to,
    /// or taken at once where motion is reduced.
    pub fn update(&mut self, count: Option<usize>, now: f64, reduced: bool) {
        if let Some(count) = count {
            self.target = power(count);
            if !self.started || reduced {
                self.power = self.target;
            }
            self.started = true;
        }
        // A long gap (the Hub was hidden) is not eased across: what is true now is shown.
        if now - self.last > GAP_SECONDS {
            self.power = self.target;
        }
        let dt = (now - self.last).clamp(0.0, 0.25);
        self.last = now;
        self.swirl_phase += dt * (1.0 + 0.12 * self.power);
        let tau = if self.target > self.power { RISE_SECONDS } else { FALL_SECONDS };
        self.power += (self.target - self.power) * (1.0 - (-dt / tau).exp());
        if (self.target - self.power).abs() < 0.001 {
            self.power = self.target;
        }
        // Also a pulse from the future, after the clock was set back.
        self.pulses.retain(|born| (0.0..PULSE_SECONDS).contains(&(now - born)));
        self.flares.retain(|start| (-FLARE_WAIT..FLARE_SECONDS).contains(&(now - start)));
    }

    /// A turn of work ended well, and its wisp reaches the Beacon at `at`: the beam flares then.
    pub fn flare(&mut self, at: f64) {
        if self.flares.len() == MAX_FLARES {
            self.flares.remove(0);
        }
        self.flares.push(at);
        self.flared += 1;
    }

    /// The wisps the flares wait for are gone (the core went down): so are the flares.
    pub fn clear_flares(&mut self) {
        self.flares.clear();
    }

    /// How strongly the beam flares at `now`, 0 to 1.
    pub fn flaring(&self, now: f64) -> f32 {
        self.flares
            .iter()
            .map(|start| (now - start) / FLARE_SECONDS)
            .filter(|t| (0.0..1.0).contains(t))
            .map(|t| (std::f64::consts::PI * t).sin() as f32)
            .fold(0.0, f32::max)
    }

    /// Something reached the Beacon at `now`: a pulse runs up the beam, if there is one.
    pub fn pulse(&mut self, now: f64) {
        if self.power <= 0.01 {
            return;
        }
        if self.pulses.len() == MAX_PULSES {
            self.pulses.remove(0);
        }
        self.pulses.push(now);
    }

    /// The motes around the Beacon now (see `swirl`).
    pub fn swirl(&self) -> Vec<Mote> {
        swirl(self.power, self.swirl_phase)
    }

    /// How strong the beam is now, as `power` counts it.
    pub fn level(&self) -> f64 {
        self.power
    }

    /// Whether the beam still changes by itself: easing to its strength, or a pulse on its way.
    pub fn moving(&self, now: f64) -> bool {
        self.power != self.target
            || self.pulses.iter().any(|born| (0.0..PULSE_SECONDS).contains(&(now - born)))
            || self.flares.iter().any(|start| (-FLARE_WAIT..FLARE_SECONDS).contains(&(now - start)))
    }

    /// The beam as the camera sees it, or nothing: nobody works, or it is out of view. It stands
    /// on the core however far the camera is zoomed out, and is drawn when only its upper part
    /// is in view. Reduced motion shows the column without pulses.
    pub fn shape(&self, core: Pt, now: f64, camera: Camera, view: Viewport, reduced: bool) -> Option<Shape> {
        let p = self.power;
        let alpha = 1.0 - (-p / 1.4).exp();
        if alpha < 0.02 {
            return None;
        }
        let foot = camera.world_point(core);
        let half_width = ((1.2 + 3.0 * p) * camera.zoom).max(1.0);
        let top_y = foot.y - (380.0 + 240.0 * p) * camera.zoom;
        // As far as anything of it reaches: the glint of a flare sideways, the aura below the core.
        let reach = half_width * GLINT;
        if foot.y + half_width * AURA * FLARE_SPREAD <= 0.0 || top_y >= view.height || foot.x + reach < 0.0 || foot.x - reach > view.width {
            return None;
        }
        let pulses = if reduced {
            vec![]
        } else {
            // Quick off the core, slowing as it thins out.
            self.pulses
                .iter()
                .map(|born| ((now - born) / PULSE_SECONDS).clamp(0.0, 1.0))
                .map(|t| (1.0 - (1.0 - t) * (1.0 - t)) as f32)
                .collect()
        };
        let flare = if reduced { 0.0 } else { self.flaring(now) };
        Some(Shape { x: foot.x, foot_y: foot.y, top_y, half_width, alpha: alpha as f32, pulses, flare })
    }
}

/// Motes swirling up around the Beacon at once, however busy the party.
pub const MAX_SWIRL: usize = 160;
/// Motes for each working waifu.
pub const SWIRL_PER_WAIFU: f64 = 4.0;

/// How far back a mote's trail reaches.
pub const TRAIL_SECONDS: f64 = 0.07;
/// How far below the core the swirl begins: about the Beacon's foot.
const SWIRL_BELOW: f64 = 130.0;

/// One mote of the swirl, relative to the Beacon's core in world units (y grows downward).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mote {
    pub dx: f64,
    pub dy: f64,
    /// Where it was `TRAIL_SECONDS` ago: a fainter mark there makes its path a streak.
    pub trail: [f64; 2],
    pub size: f64,
    pub alpha: f32,
    /// One in four is the colour of the beam's hot thread.
    pub hot: bool,
}

/// A value from 0 to 1 that is always the same for mote `i` and `salt`.
fn seed(i: usize, salt: u64) -> f64 {
    let mut x = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ salt.wrapping_mul(0xD1B5_4A32_D192_ED03);
    x ^= x >> 31;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 29;
    (x >> 11) as f64 / (1u64 << 53) as f64
}

/// The motes swirling up around the Beacon at `phase`, for a beam of strength `power` (see
/// `power`): four for each working waifu, as that count is eased, and at most `MAX_SWIRL`. Each
/// rises on its own turn of a spiral that tightens towards the top, fading in at the bottom and
/// out at the top, and fainter on the far side of the Beacon. Nothing is simulated or kept: a
/// mote's place follows from its number and the phase, which is time run at the swirl's pace
/// (`SkyBeam::swirl` keeps it, so that a change of pace never moves a mote).
pub fn swirl(power: f64, seconds: f64) -> Vec<Mote> {
    if !power.is_finite() || !seconds.is_finite() {
        return vec![];
    }
    // `power` is ln(1 + waifus), so this is the eased count again.
    let wanted = ((power.max(0.0).exp() - 1.0) * SWIRL_PER_WAIFU).min(MAX_SWIRL as f64);
    // Ten waifus are forty motes, not forty and the rounding of a logarithm.
    let wanted = (wanted * 1e6).round() / 1e6;
    let height = SWIRL_BELOW + 120.0 + 30.0 * power;
    (0..wanted.ceil() as usize)
        .map(|i| {
            let (a, b, c, d) = (seed(i, 1), seed(i, 2), seed(i, 3), seed(i, 4));
            // Where the mote is at `t`: six to eleven seconds from the bottom to the top.
            let at = |t: f64| {
                let life = (t / (6.0 + 5.0 * a) + b).rem_euclid(1.0);
                let angle = std::f64::consts::TAU * c + t * (0.9 + 1.3 * d);
                let radius = (26.0 + 50.0 * d) * (1.0 - 0.6 * life);
                // Seen from above at the Hub's slant; from the Beacon's foot to well above its core.
                // In front of the Beacon it is at its brightest, behind it at its faintest, and in between in between.
                (radius * angle.cos(), SWIRL_BELOW - height * life + radius * 0.45 * angle.sin(), life, 0.7 + 0.3 * angle.sin())
            };
            let (dx, dy, life, facing) = at(seconds);
            let (tx, ty, was, _) = at(seconds - TRAIL_SECONDS);
            // The newest mote comes in by degrees as the count rises.
            let arriving = (wanted - i as f64).clamp(0.0, 1.0);
            Mote {
                dx,
                dy,
                // Where it was a moment ago, unless that was its last time round.
                trail: if was <= life { [tx, ty] } else { [dx, dy] },
                size: 1.8 + 1.6 * a,
                alpha: ((std::f64::consts::PI * life).sin() * arriving * facing) as f32,
                hot: i % 4 == 0,
            }
        })
        .collect()
}

/// The beam's colours: its body, halo and aura, and the hot thread at its centre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tint {
    pub body: u32,
    pub core: u32,
}

/// The Beacon's teal with a warm white core; in Ubermode (`uber` from 0 to 1) it turns the red of
/// Ubermode's own effects, with a pale rose core.
pub fn tint(uber: f64) -> Tint {
    let mix = |from: u32, to: u32| {
        let t = if uber.is_finite() { uber.clamp(0.0, 1.0) } else { 0.0 };
        (0..3).fold(0, |colour, i| {
            let shift = 16 - 8 * i;
            let (a, b) = (f64::from((from >> shift) & 0xff), f64::from((to >> shift) & 0xff));
            colour | (((a + (b - a) * t).round() as u32) << shift)
        })
    };
    Tint { body: mix(0x70b7ad, 0xd84659), core: mix(0xe3d7a3, 0xffcfc8) }
}

/// How much wider than the body the halo around it is.
pub const HALO: f64 = 3.2;
/// How much wider the beam is at its top than at the core, and where a pulse passes.
pub const TOP_SPREAD: f64 = 1.6;
pub const PULSE_SPREAD: f64 = 1.5;
/// The radius of the bloom at the core, in body half-widths; of the aura around it, which a flare
/// widens by `FLARE_SPREAD`; and how far a flare's glint reaches to each side.
pub const BLOOM: f64 = 2.6;
pub const AURA: f64 = 14.0;
pub const FLARE_SPREAD: f64 = 1.25;
pub const GLINT: f64 = 22.0;
/// The longest a flare waits for its wisp; one announced for later than that is a clock set back.
const FLARE_WAIT: f64 = 5.0;
/// A pause in updates longer than this is a Hub that was not shown.
const GAP_SECONDS: f64 = 2.0;

#[cfg(test)]
mod tests {
    use super::*;
    const CAMERA: Camera = Camera { x: -500.0, y: -700.0, zoom: 1.0 };
    const VIEW: Viewport = Viewport { width: 1000.0, height: 800.0 };
    const CORE: Pt = Pt { x: 0.0, y: 0.0 };

    fn beam(count: usize) -> SkyBeam {
        let mut b = SkyBeam::default();
        b.update(Some(count), 0.0, false);
        b
    }

    #[test]
    fn nobody_working_is_no_beam_and_every_waifu_more_is_more_of_one() {
        assert_eq!(beam(0).shape(CORE, 0.0, CAMERA, VIEW, false), None);
        let shapes: Vec<Shape> = [1, 3, 10, 30, 100].iter().map(|n| beam(*n).shape(CORE, 0.0, CAMERA, VIEW, false).unwrap()).collect();
        for pair in shapes.windows(2) {
            assert!(pair[1].half_width > pair[0].half_width && pair[1].alpha > pair[0].alpha && pair[1].top_y < pair[0].top_y, "{pair:?}");
        }
        assert!(shapes[0].alpha < 0.45 && shapes[0].half_width < 4.0, "one waifu is a thread: {:?}", shapes[0]);
        assert!(shapes[4].alpha <= 1.0);
    }

    #[test]
    fn it_eases_to_a_new_count_holds_while_the_count_is_unknown_and_snaps_under_reduced_motion() {
        let mut b = beam(2);
        b.update(Some(12), 0.1, false);
        assert!(b.level() > power(2) && b.level() < power(12) && b.moving(0.1));
        b.update(None, 0.2, false);
        assert!(b.level() < power(12), "an unknown count is not a count of zero");
        for i in 0..400 {
            b.update(Some(12), 0.2 + f64::from(i) * 0.05, false);
        }
        assert_eq!(b.level(), power(12));
        assert!(!b.moving(30.0));
        b.update(Some(0), 30.0, true);
        assert_eq!(b.level(), 0.0, "reduced motion takes the new strength at once");
        let mut hidden = beam(12);
        hidden.update(Some(0), 3600.0, false);
        assert_eq!(hidden.level(), 0.0, "a Hub shown again after an hour does not replay the fade");
    }

    #[test]
    fn arrivals_run_up_as_pulses_which_are_few_and_gone_when_they_reach_the_top() {
        let mut b = beam(5);
        for i in 0..10 {
            b.pulse(f64::from(i) * 0.1);
        }
        let shape = b.shape(CORE, 1.0, CAMERA, VIEW, false).unwrap();
        assert_eq!(shape.pulses.len(), MAX_PULSES);
        assert!(shape.pulses.windows(2).all(|p| p[0] > p[1]), "older pulses are higher: {:?}", shape.pulses);
        assert!(b.shape(CORE, 1.0, CAMERA, VIEW, true).unwrap().pulses.is_empty(), "reduced motion: the column alone");
        b.update(Some(5), 0.9 + PULSE_SECONDS + 0.01, false);
        assert!(b.shape(CORE, 3.0, CAMERA, VIEW, false).unwrap().pulses.is_empty());
        let mut early = beam(5);
        early.pulse(100.0);
        assert!(!early.moving(40.0), "a pulse from after a clock set back does not keep the Hub drawing");
        let mut idle = beam(0);
        idle.pulse(0.0);
        assert!(!idle.moving(0.1), "no beam, no pulse");
    }

    #[test]
    fn a_success_flares_when_its_wisp_lands_and_no_longer() {
        let mut b = beam(3);
        b.flare(1.25);
        assert_eq!(b.flaring(1.0), 0.0, "not before the wisp is there");
        assert!(b.moving(1.0), "but the Hub keeps drawing until it is");
        assert!(b.flaring(1.25 + FLARE_SECONDS / 2.0) > 0.99);
        assert_eq!(b.shape(CORE, 1.25 + FLARE_SECONDS / 2.0, CAMERA, VIEW, false).unwrap().flare, b.flaring(1.25 + FLARE_SECONDS / 2.0));
        b.update(Some(3), 1.25 + FLARE_SECONDS + 0.01, false);
        assert!(!b.moving(3.0) && b.flaring(3.0) == 0.0);
        for i in 0..10 {
            b.flare(f64::from(i));
        }
        assert_eq!(b.flares.len(), MAX_FLARES);
        assert_eq!(b.shape(CORE, 9.5, CAMERA, VIEW, true).unwrap().flare, 0.0, "reduced motion has no flare");
        b.clear_flares();
        assert!(b.flaring(9.5) == 0.0 && !b.moving(9.5));
        let mut skewed = beam(3);
        skewed.flare(500.0);
        skewed.update(Some(3), 10.0, false);
        assert!(!skewed.moving(10.0), "a flare announced for minutes ahead is dropped");
    }

    #[test]
    fn the_swirl_has_four_motes_a_waifu_up_to_a_cap_and_none_when_nobody_works() {
        assert!(swirl(power(0), 3.0).is_empty());
        assert_eq!(swirl(power(1), 3.0).len(), 4);
        assert_eq!(swirl(power(10), 3.0).len(), 40);
        assert_eq!(swirl(power(500), 3.0).len(), MAX_SWIRL);
        assert!(swirl(f64::NAN, 3.0).is_empty() && swirl(f64::INFINITY, 3.0).is_empty() && swirl(2.0, f64::INFINITY).is_empty());
        // Between two counts the newest mote is on its way in: the same mote, fainter.
        let (between, there) = (swirl((1.0 + 1.6f64).ln(), 3.0), swirl((1.0 + 1.75f64).ln(), 3.0));
        assert_eq!((between.len(), there.len()), (7, 7));
        assert!(
            there[6].alpha > 0.0 && (between[6].alpha / there[6].alpha - 0.4).abs() < 1e-3,
            "{} of {}",
            between[6].alpha,
            there[6].alpha
        );
    }

    #[test]
    fn its_motes_stay_around_the_beacon_keep_moving_and_are_the_same_for_the_same_moment() {
        let p = power(12);
        assert_eq!(swirl(p, 41.5), swirl(p, 41.5));
        let (now, later) = (swirl(p, 41.5), swirl(p, 41.6));
        assert!(now.iter().zip(&later).all(|(a, b)| (a.dx, a.dy) != (b.dx, b.dy)));
        for t in 0..200 {
            for m in swirl(p, f64::from(t) * 0.37) {
                assert!(m.dx.abs() <= 76.0 && m.dy <= SWIRL_BELOW + 35.0 && m.dy >= -(120.0 + 30.0 * p) - 35.0, "{m:?}");
                assert!((0.0..=1.0).contains(&m.alpha) && m.size >= 1.8 && m.size <= 3.4);
            }
        }
        assert!(swirl(p, 7.0).iter().step_by(4).all(|m| m.hot) && !swirl(p, 7.0)[1].hot);
        // A trail is a short step back along the path, never a line across the whole swirl.
        for t in 0..400 {
            for m in swirl(p, f64::from(t) * 0.05) {
                assert!((m.trail[0] - m.dx).hypot(m.trail[1] - m.dy) < 18.0, "{m:?}");
            }
        }
    }

    #[test]
    fn a_busier_party_swirls_faster_without_any_mote_jumping() {
        let mut b = beam(1);
        // An hour in, a second waifu starts: every mote moves on from where it was.
        for i in 0..(3600 * 20) {
            b.update(Some(1), f64::from(i) * 0.05, false);
        }
        let mut last = b.swirl();
        let mut now = 3600.0;
        for _ in 0..200 {
            now += 1.0 / 60.0;
            b.update(Some(2), now, false);
            let next = b.swirl();
            for (a, c) in last.iter().zip(&next) {
                let step = (a.dx - c.dx).hypot(a.dy - c.dy);
                // But for the one in a few hundred frames that starts again at the foot.
                assert!(step < 6.0 || c.alpha < 0.05, "{a:?} -> {c:?}");
            }
            last = next;
        }
        let (slow, fast) = (beam(1), beam(40));
        let (mut slow, mut fast) = (slow, fast);
        slow.update(Some(1), 0.2, false);
        fast.update(Some(40), 0.2, false);
        assert!(fast.swirl_phase > slow.swirl_phase);
    }

    #[test]
    fn its_sides_do_not_flicker_as_motes_pass_behind_the_beacon() {
        let p = power(12);
        for t in 0..2000 {
            let (a, b) = (swirl(p, f64::from(t) * 0.016), swirl(p, f64::from(t + 1) * 0.016));
            for (m, n) in a.iter().zip(&b) {
                assert!((m.alpha - n.alpha).abs() < 0.08 || n.alpha < 0.05 || m.alpha < 0.05, "{m:?} -> {n:?}");
            }
        }
    }

    #[test]
    fn ubermode_turns_the_beam_red_by_degrees() {
        assert_eq!(tint(0.0), Tint { body: 0x70b7ad, core: 0xe3d7a3 });
        assert_eq!(tint(1.0), Tint { body: 0xd84659, core: 0xffcfc8 });
        assert_eq!(tint(7.0), tint(1.0));
        assert_eq!(tint(f64::NAN), tint(0.0), "no gain to go by is no Ubermode");
        let half = tint(0.5);
        assert!((half.body >> 16) > 0x70 && (half.body >> 16) < 0xd8, "{:06x}", half.body);
    }

    #[test]
    fn it_stands_on_the_core_at_any_zoom_and_shows_when_only_its_upper_part_is_in_view() {
        let near = beam(6).shape(CORE, 0.0, CAMERA, VIEW, false).unwrap();
        assert_eq!((near.x, near.foot_y), (500.0, 700.0));
        let far = beam(6).shape(CORE, 0.0, Camera { zoom: 0.2, ..CAMERA }, VIEW, false).unwrap();
        assert!(far.half_width >= 1.0 && far.foot_y - far.top_y > 100.0, "still a visible column zoomed out: {far:?}");
        // The Beacon below the view: the beam still crosses it.
        let below = Camera { x: -500.0, y: -1000.0, zoom: 1.0 };
        assert!(beam(6).shape(CORE, 0.0, below, VIEW, false).is_some());
        // Above it, or off to a side: nothing to draw.
        assert_eq!(beam(6).shape(CORE, 0.0, Camera { x: -500.0, y: 200.0, zoom: 1.0 }, VIEW, false), None);
        // Just past an edge, its bloom and its wider top are still in view.
        assert!(beam(6).shape(CORE, 0.0, Camera { x: -500.0, y: 5.0, zoom: 1.0 }, VIEW, false).is_some());
        assert!(beam(6).shape(CORE, 0.0, Camera { x: 100.0, y: -700.0, zoom: 1.0 }, VIEW, false).is_some());
        assert_eq!(beam(6).shape(CORE, 0.0, Camera { x: 500.0, y: -700.0, zoom: 1.0 }, VIEW, false), None);
    }
}
