//! Analytic activity effects: no particle simulation, queues or catch-up bursts.
//! Sources change with the world; frames depend only on time and the camera.
use super::art::Sprite;
use super::{Activity, BEACON};
use crate::js::hash_seed;
use crate::world::{Camera, Layout, Pt, Viewport};
use std::f64::consts::{PI, TAU};

pub const MAX_BEAMS: usize = 24;
pub const MAX_MOTES: usize = 96;
const BURST_PERIOD: f64 = 2.8;

#[derive(Clone, Debug)]
pub struct Source {
    pub from: Pt,
    busy: usize,
    phase: f64,
    seed: u32,
}

pub fn sources(activity: &Activity, layout: &Layout) -> Vec<Source> {
    layout
        .projects
        .iter()
        .filter_map(|island| {
            let &busy = activity.projects.get(&island.project)?;
            let (dx, dy) = (BEACON.x - island.x, BEACON.y - island.y);
            let distance = dx.hypot(dy).max(1.0);
            let seed = hash_seed(&island.project);
            Some(Source {
                // Start near the inward shore, away from companion labels and controls.
                from: Pt { x: island.x + dx / distance * island.r * 0.72, y: island.y + dy / distance * island.r * 0.6 },
                busy,
                phase: seed as f64 / u32::MAX as f64 * BURST_PERIOD,
                seed,
            })
        })
        .collect()
}

#[derive(Debug, PartialEq)]
pub struct Beam {
    pub tail: Pt,
    pub head: Pt,
    pub alpha: f32,
}

/// A glint shed by a wisp: `hot` ones belong to the burst where it strikes the Beacon.
#[derive(Debug, PartialEq)]
pub struct Spark {
    pub at: Pt,
    pub alpha: f32,
    pub size: f64,
    pub hot: bool,
}

#[derive(Debug, Default, PartialEq)]
pub struct Wisps {
    pub beams: Vec<Beam>,
    pub sparks: Vec<Spark>,
}

/// Where wisps strike: the Beacon's shaft, from the plinth (`foot`) up to its `tip`,
/// `half_width` wide at the foot and narrowing towards the tip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaft {
    pub foot: Pt,
    pub tip: Pt,
    pub half_width: f64,
}

impl Shaft {
    /// The shaft of a Beacon sprite placed at `at`: the obelisk fills the upper half of the
    /// sprite's opaque height (the plinth widens below it) and is about 26 sprite pixels wide.
    pub fn of(sprite: &Sprite, at: [f64; 2], scale: f64) -> Shaft {
        let top = sprite.opaque_bounds[1] as f64 + 6.0; // below the point, on solid stone
        let foot = top + (sprite.anchor[1] - top) * 0.5;
        let world = |y: f64| Pt { x: at[0], y: at[1] + (y - sprite.anchor[1]) * scale };
        Shaft { foot: world(foot), tip: world(top), half_width: 11.0 * scale }
    }

    /// A strike point for one wisp: anywhere up the shaft, across its width there.
    fn target(&self, seed: u32) -> Pt {
        let up = sample(seed ^ 0x2c1b_3c6d);
        let across = (sample(seed ^ 0x297a_2d39) - 0.5) * 2.0 * self.half_width * (1.0 - up * 0.65);
        Pt { x: self.foot.x + (self.tip.x - self.foot.x) * up + across, y: self.foot.y + (self.tip.y - self.foot.y) * up }
    }
}

/// Of each burst period, the part a wisp spends in flight; the rest leaves room for its strike.
const FLIGHT: f64 = 0.88;
pub const MAX_SPARKS: usize = 400;
/// Trail glints: one every `TRAIL_STEP` seconds of flight, each fading over `TRAIL_LIFE`.
const TRAIL_STEP: f64 = 0.03;
const TRAIL_LIFE: f64 = 0.42;
const BURST_LIFE: f64 = 0.55;
const BURST_SPARKS: usize = 9;

/// One wisp per busy worker in each island's burst, within a shared visual budget,
/// each trailing glints and bursting where it strikes the Beacon's shaft.
/// Sample one from each island before adding more, so a large team cannot crowd
/// out its neighbours. Very large worlds rotate sources, with no effect backlog.
pub fn wisps(sources: &[Source], shaft: Shaft, seconds: f64, camera: Camera, view: Viewport, reduced: bool) -> Wisps {
    let mut out = Wisps::default();
    if reduced || sources.is_empty() {
        return out;
    }
    let flight = BURST_PERIOD * FLIGHT;
    let start = if sources.len() > MAX_BEAMS { (seconds / 3.0) as usize % sources.len() } else { 0 };
    let on_screen = |p: Pt, margin: f64| p.x >= -margin && p.x <= view.width + margin && p.y >= -margin && p.y <= view.height + margin;
    for lane in 0..MAX_BEAMS {
        for i in 0..sources.len().min(MAX_BEAMS) {
            let source = &sources[(start + i) % sources.len()];
            if lane >= source.busy {
                continue;
            }
            if out.beams.len() == MAX_BEAMS && out.sparks.len() >= MAX_SPARKS {
                return out;
            }
            let lane_seed = source.seed.wrapping_add((lane as u32).wrapping_mul(0x9e37_79b9));
            let delay = if lane == 0 { 0.0 } else { 0.025 + sample(lane_seed) * 0.16 };
            // A fixed cadence keeps in-flight wisps steady when workers join or leave.
            let elapsed = seconds + source.phase - delay;
            let cycle = (elapsed / BURST_PERIOD).floor();
            let into = elapsed - cycle * BURST_PERIOD;
            let seed_of = |cycle: f64| lane_seed.wrapping_add((cycle as i64 as u32).wrapping_mul(0x85eb_ca6b));
            // The previous wisp's strike can still be scattering as this one sets off,
            // if that wisp flew at all: none did before the Hub opened.
            let late = into + BURST_PERIOD - flight;
            if late < BURST_LIFE && seconds - into - BURST_PERIOD >= 0.0 {
                let seed = seed_of(cycle - 1.0);
                burst(&mut out.sparks, shaft.target(seed), seed, late, camera, &on_screen);
            }
            let seed = seed_of(cycle);
            let to = shaft.target(seed);
            if into <= flight + TRAIL_LIFE {
                trail(&mut out.sparks, source.from, to, seed, into, flight, camera, &on_screen);
            }
            if into > flight {
                burst(&mut out.sparks, to, seed, into - flight, camera, &on_screen);
                continue;
            }
            if out.beams.len() == MAX_BEAMS {
                continue;
            }
            let t = into / flight;
            let distance = (source.from.x - to.x).hypot(source.from.y - to.y);
            let tail = (t - (60.0 / distance.max(1.0)).min(0.14)).max(0.0);
            let head = camera.world_point(beam_point(source.from, to, t, seed));
            let tail = camera.world_point(beam_point(source.from, to, tail, seed));
            if head.x.max(tail.x) < -12.0
                || head.x.min(tail.x) > view.width + 12.0
                || head.y.max(tail.y) < -12.0
                || head.y.min(tail.y) > view.height + 12.0
            {
                continue;
            }
            out.beams.push(Beam { tail, head, alpha: ((t / 0.07).min(1.0) * ((1.0 - t) / 0.05).min(1.0)) as f32 });
        }
    }
    out
}

/// The same wiggling trails and Beacon impact as the activity renderer, now
/// driven by finite successful-work flights. There is no periodic idle/busy
/// emission and no particle backlog. The source is the authored Spire core.
pub fn completions(flights: &[(Pt, u64)], shaft: Shaft, now: u64, camera: Camera, view: Viewport, reduced: bool) -> Wisps {
    let mut out = Wisps::default();
    if reduced {
        return out;
    }
    let flight = super::Energy::FLIGHT_MS as f64 / 1000.;
    let on_screen = |p: Pt, margin: f64| p.x >= -margin && p.x <= view.width + margin && p.y >= -margin && p.y <= view.height + margin;
    for &(from, at) in flights.iter().take(super::Energy::LIMIT) {
        if now < at {
            continue;
        }
        let into = (now - at) as f64 / 1000.;
        let seed = hash_seed(&format!("{from:?}:{at}"));
        let to = shaft.target(seed);
        if into <= flight + TRAIL_LIFE {
            trail(&mut out.sparks, from, to, seed, into, flight, camera, &on_screen);
        }
        if into > flight {
            burst(&mut out.sparks, to, seed, into - flight, camera, &on_screen);
            continue;
        }
        let t = into / flight;
        let distance = (from.x - to.x).hypot(from.y - to.y);
        let tail_t = (t - (60. / distance.max(1.)).min(0.14)).max(0.);
        let head = camera.world_point(beam_point(from, to, t, seed));
        let tail = camera.world_point(beam_point(from, to, tail_t, seed));
        if head.x.max(tail.x) < -12.
            || head.x.min(tail.x) > view.width + 12.
            || head.y.max(tail.y) < -12.
            || head.y.min(tail.y) > view.height + 12.
        {
            continue;
        }
        out.beams.push(Beam { tail, head, alpha: ((t / 0.07).min(1.) * ((1. - t) / 0.05).min(1.)) as f32 });
    }
    out
}

/// The exact visible-wisp trajectory, before camera/culling. Lighting uses its
/// radius to cull, so a head just outside the view can still illuminate its edge.
pub fn completion_lights(flights: &[(Pt, u64)], shaft: Shaft, now: u64) -> Vec<(u64, Pt, f32)> {
    flights
        .iter()
        .take(super::Energy::LIMIT)
        .filter_map(|&(from, at)| {
            if now < at || now - at >= super::Energy::FLIGHT_MS {
                return None;
            }
            let seed = hash_seed(&format!("{from:?}:{at}"));
            let t = (now - at) as f64 / super::Energy::FLIGHT_MS as f64;
            Some((
                at ^ u64::from(seed),
                beam_point(from, shaft.target(seed), t, seed),
                ((t / 0.07).min(1.) * ((1. - t) / 0.05).min(1.)) as f32,
            ))
        })
        .collect()
}

/// Glints dropped on a fixed beat along the path, so each stays where it was shed while it
/// sinks, drifts and fades: a short wake behind the head that never slides with it.
#[allow(clippy::too_many_arguments)]
fn trail(out: &mut Vec<Spark>, from: Pt, to: Pt, seed: u32, into: f64, flight: f64, camera: Camera, on_screen: &dyn Fn(Pt, f64) -> bool) {
    let newest = (into.min(flight) / TRAIL_STEP).floor() as i64;
    for k in 0..=(TRAIL_LIFE / TRAIL_STEP).ceil() as i64 {
        let n = newest - k;
        if n < 1 || out.len() >= MAX_SPARKS {
            continue;
        }
        let born = n as f64 * TRAIL_STEP;
        let age = (into - born) / TRAIL_LIFE;
        if !(0.0..1.0).contains(&age) {
            continue;
        }
        let s = seed ^ (n as u32).wrapping_mul(0x27d4_eb2d);
        let at = beam_point(from, to, born / flight, seed);
        let at =
            camera.world_point(Pt { x: at.x + (sample(s) - 0.5) * 16.0 * age, y: at.y + (4.0 + sample(s ^ 0x5bd1_e995) * 10.0) * age });
        if on_screen(at, 6.0) {
            out.push(Spark { at, alpha: ((1.0 - age).powf(1.2) * 0.95) as f32, size: 1.8 + sample(s ^ 0x1b87_3593) * 1.4, hot: false });
        }
    }
}

/// Where a wisp strikes: a flash and a ring of glints thrown out from the shaft, slowing as they fall.
fn burst(out: &mut Vec<Spark>, at: Pt, seed: u32, since: f64, camera: Camera, on_screen: &dyn Fn(Pt, f64) -> bool) {
    let age = since / BURST_LIFE;
    if !(0.0..1.0).contains(&age) {
        return;
    }
    let centre = camera.world_point(at);
    if age < 0.3 && on_screen(centre, 12.0) && out.len() < MAX_SPARKS {
        out.push(Spark { at: centre, alpha: (1.0 - age / 0.3) as f32 * 0.8, size: 14.0, hot: true });
    }
    let thrown = 1.0 - (1.0 - age) * (1.0 - age);
    for k in 0..BURST_SPARKS {
        if out.len() >= MAX_SPARKS {
            return;
        }
        let s = seed ^ (k as u32 + 1).wrapping_mul(0x632b_e5ab);
        let angle = (k as f64 + sample(s) * 0.8) / BURST_SPARKS as f64 * TAU;
        let reach = 24.0 + sample(s ^ 0x7f4a_7c15) * 34.0;
        let p = camera
            .world_point(Pt { x: at.x + angle.cos() * reach * thrown, y: at.y + angle.sin() * reach * 0.7 * thrown + 14.0 * age * age });
        if on_screen(p, 6.0) {
            out.push(Spark { at: p, alpha: (1.0 - age * age) as f32, size: 3.0 + sample(s ^ 0x3c6e_f372) * 2.0, hot: true });
        }
    }
}

fn sample(mut seed: u32) -> f64 {
    seed = (seed ^ (seed >> 16)).wrapping_mul(0x7feb_352d);
    seed = (seed ^ (seed >> 15)).wrapping_mul(0x846c_a68b);
    (seed ^ (seed >> 16)) as f64 / u32::MAX as f64
}

fn beam_point(from: Pt, to: Pt, t: f64, seed: u32) -> Pt {
    if t <= 0.0 {
        return from;
    }
    if t >= 1.0 {
        return to;
    }
    let (dx, dy) = (to.x - from.x, to.y - from.y);
    let distance = dx.hypot(dy).max(1.0);
    let envelope = (t * PI).sin();
    let bend = (sample(seed) - 0.5) * 40.0;
    let phase = sample(seed ^ 0xa511_e9b3) * TAU;
    let wiggle = (t * TAU * (1.5 + sample(seed ^ 0x63d8_3595)) + phase).sin() * 9.0;
    let offset = envelope * (bend + wiggle);
    Pt { x: from.x + dx * t - dy / distance * offset, y: from.y + dy * t - envelope * 45.0 + dx / distance * offset }
}

pub fn mote_count(busy: usize) -> usize {
    busy.saturating_mul(5).min(MAX_MOTES)
}

#[derive(Debug)]
pub struct Mote {
    pub at: Pt,
    pub alpha: f32,
    pub size: f64,
}

/// Five motes per busy companion, capped only in the renderer's visual budget.
/// Each rises outward from the Beacon's base with a deterministic staggered life.
pub fn motes(busy: usize, seconds: f64, camera: Camera, view: Viewport, reduced: bool) -> Vec<Mote> {
    if reduced {
        return vec![];
    }
    let mut out = Vec::with_capacity(mote_count(busy));
    for i in 0..mote_count(busy) {
        let seed = (i as f64 * 0.618_033_988_75).fract();
        let age = (seconds / (3.2 + seed * 1.8) + seed).fract();
        let angle = seed * TAU;
        let spread = 30.0 + age * (70.0 + seed * 130.0);
        let at = camera.world_point(Pt {
            x: BEACON.x + angle.cos() * spread + (age * TAU + angle).sin() * 9.0,
            y: BEACON.y + angle.sin() * 16.0 - age * (100.0 + seed * 180.0),
        });
        if at.x < -8.0 || at.x > view.width + 8.0 || at.y < -8.0 || at.y > view.height + 8.0 {
            continue;
        }
        out.push(Mote { at, alpha: (age * PI).sin() as f32 * 0.7, size: 1.4 + seed * 1.5 });
    }
    out
}

/// A viewport-spanning column, still anchored to the monument under pan/zoom.
/// It remains visible when the monument is below the viewport, never grows downward.
pub fn pillar(tip: Pt, camera: Camera, view: Viewport, width: f64) -> Option<[f64; 4]> {
    let tip = camera.world_point(tip);
    let width = (width * camera.zoom).max(1.0);
    if tip.y <= 0.0 || tip.x + width / 2.0 < 0.0 || tip.x - width / 2.0 > view.width {
        return None;
    }
    Some([tip.x - width / 2.0, 0.0, width, tip.y.min(view.height)])
}

#[cfg(test)]
mod tests {
    use super::*;
    const CAMERA: Camera = Camera { x: -500.0, y: -400.0, zoom: 1.0 };
    const VIEW: Viewport = Viewport { width: 1000.0, height: 800.0 };
    const SHAFT: Shaft = Shaft { foot: Pt { x: 0.0, y: -40.0 }, tip: Pt { x: 0.0, y: -160.0 }, half_width: 16.0 };

    #[test]
    fn finite_completion_wisps_start_at_the_spire_and_never_loop() {
        let from = Pt { x: 400., y: 200. };
        let flights = [(from, 1000)];
        let start = completions(&flights, SHAFT, 1000, CAMERA, VIEW, false);
        assert_eq!(start.beams[0].head, CAMERA.world_point(from));
        let mid = completions(&flights, SHAFT, 1600, CAMERA, VIEW, false);
        assert_eq!(mid.beams.len(), 1);
        assert!(mid.sparks.len() > 4);
        assert_eq!(mid, completions(&flights, SHAFT, 1600, CAMERA, VIEW, false));
        let light = completion_lights(&flights, SHAFT, 1600);
        assert_eq!(light.len(), 1);
        assert_eq!(CAMERA.world_point(light[0].1), mid.beams[0].head);
        assert_eq!(light[0].2, mid.beams[0].alpha);
        for zoom in [0.25, 0.8, 1.5, 2.] {
            let camera = Camera { x: -50., y: -200., zoom };
            let visible = completions(&flights, SHAFT, 1600, camera, VIEW, false);
            assert_eq!(camera.world_point(light[0].1), visible.beams[0].head);
        }
        assert!(completion_lights(&flights, SHAFT, 999).is_empty());
        assert!(completion_lights(&flights, SHAFT, 2250).is_empty());
        let landing = completions(&flights, SHAFT, 2350, CAMERA, VIEW, false);
        assert!(landing.beams.is_empty());
        assert!(landing.sparks.iter().any(|s| s.hot));
        for at in [0, 999, 3000, 10000] {
            assert_eq!(completions(&flights, SHAFT, at, CAMERA, VIEW, false), Wisps::default());
        }
        assert_eq!(completions(&flights, SHAFT, 1600, CAMERA, VIEW, true), Wisps::default());
        assert_eq!(completions(&flights, SHAFT, 1600, Camera { x: 1e6, ..CAMERA }, VIEW, false), Wisps::default());
        let crowd = vec![(from, 1000); 1000];
        let bounded = completions(&crowd, SHAFT, 1600, CAMERA, VIEW, false);
        assert_eq!(bounded.beams.len(), super::super::Energy::LIMIT);
        assert!(bounded.sparks.len() <= MAX_SPARKS);
    }

    fn beams(sources: &[Source], seconds: f64, camera: Camera, view: Viewport, reduced: bool) -> Vec<Beam> {
        wisps(sources, SHAFT, seconds, camera, view, reduced).beams
    }

    #[test]
    fn streams_land_on_the_shaft_and_stop_without_work() {
        let from = Pt { x: 700.0, y: 200.0 };
        for seed in [0, 1, 7919, u32::MAX] {
            let to = SHAFT.target(seed);
            assert_eq!(beam_point(from, to, 0.0, seed), from);
            assert_eq!(beam_point(from, to, 1.0, seed), to);
        }
        let sources = vec![Source { from, busy: 2, phase: 0.0, seed: 123 }; 1000];
        assert!(!beams(&sources, 1.0, CAMERA, VIEW, false).is_empty());
        assert!(beams(&sources, 1.0, CAMERA, VIEW, false).len() <= MAX_BEAMS);
        assert!(beams(&sources, 1.0, CAMERA, VIEW, true).is_empty());
        assert!(beams(&sources, 1.0, Camera { x: 1e6, ..CAMERA }, VIEW, false).is_empty());
        assert!(beams(&[], 1.0, CAMERA, VIEW, false).is_empty());
    }

    #[test]
    fn bursts_scale_with_workers_without_moving_existing_wisps() {
        let mut source = Source { from: Pt { x: 400.0, y: 200.0 }, busy: 1, phase: 0.0, seed: 123 };
        let one = beams(std::slice::from_ref(&source), 1.0, CAMERA, VIEW, false);
        assert_eq!(one.len(), 1);
        source.busy = 4;
        let four = beams(std::slice::from_ref(&source), 1.0, CAMERA, VIEW, false);
        assert_eq!(four.len(), 4);
        assert_eq!(four[0], one[0]);
        assert_eq!(four, beams(std::slice::from_ref(&source), 1.0, CAMERA, VIEW, false), "no per-frame randomness");
        assert!(four.windows(2).all(|w| w[0].head != w[1].head));
        source.busy = usize::MAX;
        assert_eq!(beams(std::slice::from_ref(&source), 1.0, CAMERA, VIEW, false).len(), MAX_BEAMS);
        let neighbour = Source { from: Pt { x: -400.0, y: 100.0 }, busy: 1, seed: 987, ..source.clone() };
        let own = beams(std::slice::from_ref(&neighbour), 1.0, CAMERA, VIEW, false);
        let shared = beams(&[source.clone(), neighbour], 1.0, CAMERA, VIEW, false);
        assert_eq!(shared.len(), MAX_BEAMS);
        assert_eq!(shared[1], own[0], "a busy island leaves room for its neighbour");
        source.busy = 0;
        assert!(beams(&[source], 1.0, CAMERA, VIEW, false).is_empty());
    }

    #[test]
    fn paths_vary_smoothly_between_wisps_and_bursts() {
        let from = Pt { x: 400.0, y: 200.0 };
        assert_ne!(beam_point(from, BEACON, 0.5, 123), beam_point(from, BEACON, 0.5, 456));
        for seed in [123, 456] {
            for step in 0..100 {
                let a = beam_point(from, BEACON, step as f64 / 100.0, seed);
                let b = beam_point(from, BEACON, (step + 1) as f64 / 100.0, seed);
                assert!((a.x - b.x).hypot(a.y - b.y) < 8.0, "smooth at {step}");
            }
        }
        let source = Source { from, busy: 1, phase: 0.0, seed: 123 };
        assert_ne!(
            beams(std::slice::from_ref(&source), 1.0, CAMERA, VIEW, false)[0].head,
            beams(&[source], 1.0 + BURST_PERIOD, CAMERA, VIEW, false)[0].head
        );
    }

    #[test]
    fn strikes_spread_up_the_whole_shaft_and_across_it() {
        let targets: Vec<Pt> = (0..400u32).map(|seed| SHAFT.target(seed.wrapping_mul(0x9e37_79b9))).collect();
        for p in &targets {
            assert!(p.y <= SHAFT.foot.y && p.y >= SHAFT.tip.y, "on the shaft: {p:?}");
            let up = (SHAFT.foot.y - p.y) / (SHAFT.foot.y - SHAFT.tip.y);
            assert!(p.x.abs() <= SHAFT.half_width * (1.0 - up * 0.65) + 1e-9, "within its width there: {p:?}");
        }
        let (low, high) = targets.iter().fold((f64::MAX, f64::MIN), |(lo, hi), p| (lo.min(p.y), hi.max(p.y)));
        assert!(high - low > 0.9 * (SHAFT.foot.y - SHAFT.tip.y), "from the plinth to the tip");
        assert!(targets.iter().any(|p| p.x < -8.0) && targets.iter().any(|p| p.x > 8.0), "and on both sides");
        let sprite = Sprite { path: String::new(), size: [160, 192], anchor: [80.0, 191.0], opaque_bounds: [19, 57, 141, 192] };
        let shaft = Shaft::of(&sprite, [0.0, 30.0], 1.55);
        assert_eq!(shaft.tip, Pt { x: 0.0, y: 30.0 + (63.0 - 191.0) * 1.55 });
        assert_eq!(shaft.foot, Pt { x: 0.0, y: 30.0 + (127.0 - 191.0) * 1.55 }, "the obelisk ends where the plinth widens (row ~135)");
    }

    #[test]
    fn wisps_trail_glints_and_burst_where_they_strike() {
        let source = Source { from: Pt { x: 400.0, y: 200.0 }, busy: 1, phase: 0.0, seed: 123 };
        let flight = BURST_PERIOD * FLIGHT;
        let mid = wisps(std::slice::from_ref(&source), SHAFT, flight * 0.5, CAMERA, VIEW, false);
        assert_eq!(mid.beams.len(), 1);
        assert!(mid.sparks.len() >= 4 && mid.sparks.iter().all(|s| !s.hot), "a wake of trail glints: {}", mid.sparks.len());
        let head = mid.beams[0].head;
        assert!(mid.sparks.iter().all(|s| (s.at.x - head.x).hypot(s.at.y - head.y) < 130.0), "close behind the head");
        assert_eq!(mid, wisps(std::slice::from_ref(&source), SHAFT, flight * 0.5, CAMERA, VIEW, false), "no per-frame randomness");
        let struck = wisps(std::slice::from_ref(&source), SHAFT, flight + 0.1, CAMERA, VIEW, false);
        assert!(struck.beams.is_empty());
        let hot: Vec<&Spark> = struck.sparks.iter().filter(|s| s.hot).collect();
        assert_eq!(hot.len(), BURST_SPARKS + 1, "a flash and its glints");
        let at = CAMERA.world_point(SHAFT.target(123));
        assert!(hot.iter().all(|s| (s.at.x - at.x).hypot(s.at.y - at.y) < 65.0), "around the strike");
        // The strike outlives its period: it still scatters while the next wisp sets off.
        let next = wisps(std::slice::from_ref(&source), SHAFT, BURST_PERIOD + 0.05, CAMERA, VIEW, false);
        assert_eq!(next.beams.len(), 1);
        assert!(next.sparks.iter().any(|s| s.hot));
        assert!(
            wisps(std::slice::from_ref(&source), SHAFT, flight + BURST_LIFE + 0.01, CAMERA, VIEW, false).sparks.iter().all(|s| !s.hot),
            "and then it is gone"
        );
        assert!(
            wisps(std::slice::from_ref(&source), SHAFT, 0.1, CAMERA, VIEW, false).sparks.iter().all(|s| !s.hot),
            "no strike before a wisp flew"
        );
        assert_eq!(wisps(std::slice::from_ref(&source), SHAFT, 1.0, CAMERA, VIEW, true), Wisps::default());
        let crowd = vec![Source { busy: usize::MAX, ..source }; 50];
        assert!(wisps(&crowd, SHAFT, 1.3, CAMERA, VIEW, false).sparks.len() <= MAX_SPARKS);
    }

    #[test]
    fn particles_scale_with_work_but_not_elapsed_time() {
        assert_eq!(mote_count(0), 0);
        assert_eq!(mote_count(1), 5);
        assert_eq!(mote_count(6), 30);
        assert_eq!(mote_count(usize::MAX), MAX_MOTES);
        assert_eq!(motes(6, 100000.0, CAMERA, VIEW, false).len(), 30);
        assert!(motes(6, 1.0, CAMERA, VIEW, true).is_empty());
        assert!(motes(6, 1.0, Camera { x: 1e6, ..CAMERA }, VIEW, false).is_empty());
    }

    #[test]
    fn pillar_reaches_viewport_top_through_pan_and_zoom() {
        let tip = Pt { x: 0.0, y: -155.0 };
        for zoom in [0.18, 0.6, 1.0, 2.0] {
            let camera = Camera { zoom, ..CAMERA };
            let rect = pillar(tip, camera, VIEW, 26.0).unwrap();
            assert_eq!(rect[1], 0.0);
            assert_eq!(rect[3], camera.world_point(tip).y);
        }
        assert_eq!(pillar(tip, Camera { y: -2000.0, ..CAMERA }, VIEW, 26.0).unwrap()[3], VIEW.height);
        assert!(pillar(tip, Camera { y: 0.0, ..CAMERA }, VIEW, 26.0).is_none());
        assert!(pillar(tip, Camera { x: 2000.0, ..CAMERA }, VIEW, 26.0).is_none());
    }
}
