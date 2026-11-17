//! Bounded, cosmetic work flow. No receipts, rewards, growth, or task mutation.
use crate::{islands::Rect, js::hash_seed, world::Pt};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, VecDeque},
    sync::LazyLock,
};

/// Packets in flight at once, over all islands: a quiet party never comes near it.
pub const MAX_PACKETS: usize = 18;
/// How many working waifus on one island make its stream as dense as it gets.
pub const FULL_STREAM: usize = 32;
pub const MAX_ROUTES: usize = 64;
pub const GATHER: f64 = 0.55;
pub const RECEIVE: f64 = 0.8;
#[derive(Clone, Debug, Deserialize)]
pub struct Profile {
    pub biome: String,
    pub tint: String,
    pub packet: String,
    pub drift: f64,
    pub cycles: f64,
    pub trail_spacing: f64,
}
pub fn catalogue() -> &'static BTreeMap<String, Profile> {
    static DATA: LazyLock<BTreeMap<String, Profile>> =
        LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/resonance_flow/catalogue.json")).unwrap());
    &DATA
}
#[derive(Clone, Debug)]
pub struct Source {
    pub id: String,
    pub biome: String,
    pub core: Pt,
    pub depth: f64,
    pub activity: f64,
    pub visible: bool,
    pub opacity: f32,
}
#[derive(Clone, Copy, Debug)]
pub struct Target {
    pub core: Pt,
    pub ground: Pt,
}
fn lerp(a: Pt, b: Pt, t: f64) -> Pt {
    Pt { x: a.x + (b.x - a.x) * t, y: a.y + (b.y - a.y) * t }
}
fn distance(a: Pt, b: Pt) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}
pub fn contains(r: Rect, p: Pt) -> bool {
    p.x >= r.x && p.x <= r.x + r.w && p.y >= r.y && p.y <= r.y + r.h
}
#[derive(Clone, Debug)]
pub struct Route {
    pub points: [Pt; 4],
    lengths: [f64; 65],
    pub length: f64,
}
impl Route {
    pub fn new(id: &str, from: Pt, to: Pt, avoid: &[Rect]) -> Self {
        let d = distance(from, to).max(1.);
        let normal = Pt { x: -(to.y - from.y) / d, y: (to.x - from.x) / d };
        let sign = if hash_seed(id).is_multiple_of(2) { 1. } else { -1. };
        let mut best = None;
        for bend in [0.16 * sign, -0.16 * sign, 0.32 * sign, -0.32 * sign, 0.] {
            let mut points = [from, lerp(from, to, 0.32), lerp(from, to, 0.72), to];
            for p in &mut points[1..3] {
                p.x += normal.x * d * bend;
                p.y += normal.y * d * bend;
            }
            let route = Self::from_points(points);
            let collisions = (2..63).filter(|i| avoid.iter().any(|r| contains(*r, route.bezier(*i as f64 / 64.)))).count();
            let score = collisions as f64 * 10000. + route.length;
            if best.as_ref().is_none_or(|(old, _)| score < *old) {
                best = Some((score, route));
            }
        }
        best.unwrap().1
    }
    fn from_points(points: [Pt; 4]) -> Self {
        let mut route = Self { points, lengths: [0.; 65], length: 0. };
        let mut last = points[0];
        for i in 1..=64 {
            let p = route.bezier(i as f64 / 64.);
            route.lengths[i] = route.lengths[i - 1] + distance(last, p);
            last = p;
        }
        route.length = route.lengths[64];
        route
    }
    fn bezier(&self, t: f64) -> Pt {
        let a = lerp(self.points[0], self.points[1], t);
        let b = lerp(self.points[1], self.points[2], t);
        let c = lerp(self.points[2], self.points[3], t);
        lerp(lerp(a, b, t), lerp(b, c, t), t)
    }
    pub fn sample(&self, u: f64) -> Pt {
        let d = u.clamp(0., 1.) * self.length;
        let i = self.lengths.partition_point(|x| *x < d).clamp(1, 64);
        let mix = (d - self.lengths[i - 1]) / (self.lengths[i] - self.lengths[i - 1]).max(0.000001);
        self.bezier(((i - 1) as f64 + mix) / 64.)
    }
    fn retarget(&mut self, from: Pt, to: Pt, dt: f64) {
        if distance(self.points[0], from) < 0.01 && distance(self.points[3], to) < 0.01 {
            return;
        }
        let old = self.points;
        let t = (dt / 0.3).clamp(0., 1.);
        let a = lerp(old[0], from, t);
        let b = lerp(old[3], to, t);
        *self = Self::from_points([
            a,
            Pt { x: old[1].x + a.x - old[0].x, y: old[1].y + a.y - old[0].y },
            Pt { x: old[2].x + b.x - old[3].x, y: old[2].y + b.y - old[3].y },
            b,
        ]);
    }
}
#[derive(Clone, Debug)]
pub struct Packet {
    pub source: String,
    pub biome: String,
    pub route: Route,
    pub born: f64,
    pub duration: f64,
    pub opacity: f32,
    pub depth: f64,
    pub cancelled: Option<f64>,
    /// How busy its island was when it left, 0 to 1: a busier island's packets are larger and brighter.
    pub strength: f32,
    pub history: VecDeque<(f64, Pt)>,
    pub position: Pt,
    pub progress: f64,
}
impl Packet {
    pub fn traveling(&self, now: f64) -> bool {
        now - self.born >= GATHER
    }
    pub fn alpha(&self, now: f64) -> f32 {
        self.opacity * self.cancelled.map_or(1., |at| (1. - (now - at) / 0.2).clamp(0., 1.) as f32)
    }
}
#[derive(Default)]
struct Clock {
    debt: f64,
    smooth: f64,
    pending: Option<f64>,
    last_release: f64,
}
#[derive(Default)]
pub struct Flow {
    clocks: BTreeMap<String, Clock>,
    pub packets: Vec<Packet>,
    pub arrivals: Vec<f64>,
    last: Option<f64>,
    cursor: String,
    pub births: u64,
    pub receptions: u64,
    pub peak: usize,
    pub dropped: u64,
}
impl Flow {
    pub fn clear(&mut self) {
        self.clocks.clear();
        self.packets.clear();
        self.arrivals.clear();
        self.last = None;
    }
    pub fn pending(&self) -> usize {
        self.clocks.values().filter(|c| c.pending.is_some()).count()
    }
    pub fn envelope(&self, now: f64) -> f32 {
        self.arrivals
            .iter()
            .map(|at| {
                let age = (now - at) / RECEIVE;
                if (0. ..1.).contains(&age) { (std::f64::consts::PI * age).sin() as f32 } else { 0. }
            })
            .fold(0., f32::max)
    }
    pub fn step(&mut self, now: f64, sources: &[Source], target: Option<Target>, avoid: &[Rect], enabled: bool) {
        if !enabled || !now.is_finite() || target.is_none() {
            self.clear();
            return;
        }
        let target = target.unwrap();
        let elapsed = self.last.map_or(0., |last| now - last);
        if !(0. ..=0.5).contains(&elapsed) {
            self.clear();
            self.last = Some(now);
            return;
        }
        self.last = Some(now);
        let dt = elapsed.min(0.1);
        self.arrivals.retain(|at| now - at < RECEIVE);
        for packet in &mut self.packets {
            let source = sources.iter().find(|s| s.id == packet.source);
            if let Some(source) = source {
                packet.opacity = source.opacity;
                packet.route.retarget(source.core, target.core, dt);
                if source.activity <= 0. && !packet.traveling(now) {
                    packet.cancelled.get_or_insert(now);
                }
            } else {
                packet.cancelled.get_or_insert(now);
            }
            if packet.cancelled.is_some() {
                continue;
            }
            let u = ((now - packet.born - GATHER) / packet.duration).clamp(0., 1.);
            let eased = if u > 0.9 {
                let v = (u - 0.9) / 0.1;
                0.9 + 0.1 * (v + v * v - v * v * v)
            } else {
                u
            };
            let profile = &catalogue()[&packet.biome];
            let mut at = packet.route.sample(eased);
            let ahead = packet.route.sample((eased + 0.005).min(1.));
            let behind = packet.route.sample((eased - 0.005).max(0.));
            let d = distance(ahead, behind).max(0.001);
            let drift = profile.drift * (std::f64::consts::PI * u).sin() * (std::f64::consts::TAU * profile.cycles * u).sin();
            at.x -= (ahead.y - behind.y) / d * drift;
            at.y += (ahead.x - behind.x) / d * drift;
            packet.position = at;
            packet.progress = u;
            packet.history.push_back((now, at));
            while packet.history.len() > 24 || packet.history.front().is_some_and(|(t, _)| now - t > 0.22) {
                packet.history.pop_front();
            }
            if now - packet.born >= GATHER + packet.duration {
                // One envelope per arrival cluster; never sum brightness or credit work.
                if self.arrivals.last().is_none_or(|at| now - at >= 0.45) {
                    if self.arrivals.len() == 2 {
                        self.arrivals.remove(0);
                    }
                    self.arrivals.push(now);
                    self.receptions += 1;
                }
            }
        }
        self.packets.retain(|p| p.cancelled.map_or(now - p.born < GATHER + p.duration, |at| now - at < 0.2));
        self.clocks.retain(|id, _| sources.iter().any(|s| s.id == *id && s.visible && s.activity > 0.));
        let mut eligible: Vec<_> =
            sources.iter().filter(|s| s.visible && s.activity > 0. && s.opacity > 0.01 && catalogue().contains_key(&s.biome)).collect();
        eligible.sort_by(|a, b| a.id.cmp(&b.id));
        // Rotate admission as well as release, so >64 visible sources cannot starve forever.
        let split = eligible.partition_point(|s| s.id <= self.cursor);
        eligible.rotate_left(split);
        eligible.truncate(MAX_ROUTES);
        self.clocks.retain(|id, _| eligible.iter().any(|s| s.id == *id));
        for source in &eligible {
            if !self.clocks.contains_key(&source.id) && self.clocks.len() >= MAX_ROUTES {
                continue;
            }
            let clock = self.clocks.entry(source.id.clone()).or_default();
            clock.smooth += (source.activity.clamp(0., 1.) - clock.smooth) * (1. - (-dt / 2.).exp());
            if clock.pending.is_some_and(|at| now - at > 2.) {
                clock.pending = None;
                clock.debt = 0.;
                self.dropped += 1;
            }
            let rate = release_rate(clock.smooth);
            clock.debt = (clock.debt + dt * rate).min(1.);
            if clock.debt >= 1. && clock.pending.is_none() {
                clock.pending = Some(now);
            }
        }
        for source in eligible {
            if self.packets.len() >= MAX_PACKETS {
                break;
            }
            let Some(clock) = self.clocks.get_mut(&source.id) else { continue };
            if clock.pending.is_none()
                || now - clock.last_release < 0.6 - 0.3 * clock.smooth
                || self.packets.iter().filter(|p| p.source == source.id).count() >= stream(clock.smooth)
            {
                continue;
            }
            let route = Route::new(&source.id, source.core, target.core, avoid);
            self.packets.push(Packet {
                source: source.id.clone(),
                biome: source.biome.clone(),
                duration: (route.length / 120.).clamp(2., 5.),
                route,
                born: now,
                opacity: source.opacity,
                depth: source.depth,
                cancelled: None,
                strength: clock.smooth as f32,
                history: VecDeque::with_capacity(24),
                position: source.core,
                progress: 0.,
            });
            clock.debt = 0.;
            clock.pending = None;
            clock.last_release = now;
            self.cursor = source.id.clone();
            self.births += 1;
        }
        self.peak = self.peak.max(self.packets.len());
        // Free serviced entries when a world exceeds the pending-source budget.
        if sources.len() > MAX_ROUTES {
            self.clocks.retain(|_, c| c.debt > 0. || c.pending.is_some());
        }
    }
}
/// The work adapter consumes live harness state, never island size or decorative actors. Four
/// workers saturate it: the pillars' stages are tuned to this.
pub fn activity(working: usize) -> f64 {
    (working as f64 / 4.).clamp(0., 1.)
}
/// How dense an island's stream to the Beacon is, 0 to 1: every waifu more counts, by less each
/// time, up to `FULL_STREAM` of them.
pub fn load(working: usize) -> f64 {
    ((1. + working as f64).ln() / (1. + FULL_STREAM as f64).ln()).clamp(0., 1.)
}
/// Packets a second from an island under that load: one waifu sends one about every six seconds,
/// four one every two and a half, the busiest island about one a second.
pub fn release_rate(activity: f64) -> f64 {
    1. / 12. + (1.1 - 1. / 12.) * activity.clamp(0., 1.).powf(1.5)
}
/// How many of one island's packets fly at once: two for a quiet one, five for the busiest.
pub fn stream(activity: f64) -> usize {
    2 + (activity.clamp(0., 1.) * 3.) as usize
}
pub fn packet_tint(profile: &Profile, progress: f64) -> [f32; 3] {
    let source = crate::lighting::light_tint(&profile.tint);
    let target = crate::lighting::light_tint("#70B7AD");
    let t = ((progress - 0.72) / 0.28).clamp(0., 1.) as f32;
    std::array::from_fn(|i| source[i] + (target[i] - source[i]) * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn source(id: usize, working: usize) -> Source {
        Source {
            id: format!("project-{id:03}"),
            biome: catalogue().keys().nth(id % 14).unwrap().clone(),
            core: Pt { x: 200. + id as f64 * 8., y: -150. },
            depth: -100.,
            activity: load(working),
            visible: true,
            opacity: 1.,
        }
    }
    fn target() -> Option<Target> {
        Some(Target { core: Pt { x: 0., y: -20. }, ground: Pt { x: 0., y: 0. } })
    }
    fn advance(flow: &mut Flow, sources: &[Source], start: f64, seconds: f64) {
        for n in 0..(seconds * 60.) as usize {
            flow.step(start + n as f64 / 60., sources, target(), &[], true);
        }
    }
    #[test]
    fn zero_work_reduced_motion_and_reconnect_never_create_births() {
        let mut flow = Flow::default();
        advance(&mut flow, &[source(0, 0)], 0., 30.);
        assert_eq!(flow.births, 0);
        advance(&mut flow, &[source(0, 4)], 30., 5.);
        assert!(flow.births > 0);
        let births = flow.births;
        flow.step(1000., &[source(0, 4)], target(), &[], true);
        assert_eq!(flow.births, births);
        assert!(flow.packets.is_empty());
        assert!(flow.arrivals.is_empty());
        flow.step(1000.01, &[source(0, 4)], target(), &[], false);
        assert!(flow.packets.is_empty());
        assert_eq!(flow.pending(), 0);
        advance(&mut flow, &[source(0, 0)], 1001., 10.);
        assert_eq!(flow.births, births);
    }
    #[test]
    fn global_budgets_fairness_and_pending_are_bounded() {
        for count in [1, 3, 20, 80] {
            let sources: Vec<_> = (0..count).map(|i| source(i, 4)).collect();
            let mut flow = Flow::default();
            let mut served = std::collections::HashSet::new();
            for n in 0..18000 {
                flow.step(n as f64 / 60., &sources, target(), &[], true);
                assert!(flow.packets.len() <= MAX_PACKETS);
                assert!(flow.pending() <= 64);
                assert!(flow.clocks.len() <= 64);
                assert!(flow.arrivals.len() <= 2);
                assert!(flow.envelope(n as f64 / 60.) <= 1.);
                for packet in &flow.packets {
                    assert!(flow.packets.iter().filter(|p| p.source == packet.source).count() <= stream(load(4)));
                    assert!(packet.history.len() <= 24);
                    assert!(packet.position.x.is_finite() && packet.position.y.is_finite());
                    served.insert(packet.source.clone());
                }
            }
            assert_eq!(served.len(), count, "all visible sources eventually served");
        }
    }
    #[test]
    fn stopped_work_finishes_flights_without_new_births_and_missing_sources_do_not_receive() {
        /// Work until the first packet is on its way; when that is.
        fn until_traveling(flow: &mut Flow) -> f64 {
            for n in 0..(30 * 60) {
                let now = f64::from(n) / 60.;
                flow.step(now, &[source(0, 4)], target(), &[], true);
                if flow.packets.iter().any(|p| p.traveling(now)) {
                    return now + 1. / 60.;
                }
            }
            panic!("four workers sent nothing in thirty seconds");
        }
        let mut flow = Flow::default();
        let at = until_traveling(&mut flow);
        let births = flow.births;
        advance(&mut flow, &[source(0, 0)], at, 8.);
        assert_eq!(flow.births, births);
        assert!(flow.packets.is_empty());
        assert!(flow.receptions > 0);
        let mut missing = Flow::default();
        let at = until_traveling(&mut missing);
        advance(&mut missing, &[], at, 3.);
        assert!(missing.packets.is_empty());
        assert_eq!(missing.receptions, 0);
        let mut target_gone = Flow::default();
        let at = until_traveling(&mut target_gone);
        target_gone.step(at, &[source(0, 4)], None, &[], true);
        assert!(target_gone.packets.is_empty());
        assert_eq!(target_gone.receptions, 0);
    }
    #[test]
    fn rate_responds_to_work_not_frame_rate_and_offscreen_has_no_debt() {
        let mut low = Flow::default();
        let mut high = Flow::default();
        advance(&mut low, &[source(0, 1)], 0., 120.);
        advance(&mut high, &[source(0, 4)], 0., 120.);
        assert!(high.births > low.births);
        let mut hidden = source(0, 4);
        hidden.visible = false;
        let mut flow = Flow::default();
        advance(&mut flow, &[hidden], 0., 120.);
        assert_eq!(flow.births, 0);
        assert_eq!(flow.pending(), 0);
        advance(&mut flow, &[source(0, 4)], 120., 1.);
        assert_eq!(flow.births, 0);
    }
    #[test]
    fn a_busier_island_sends_a_denser_stream_of_stronger_packets_without_a_step_at_four_workers() {
        let births = |working: usize| {
            let mut flow = Flow::default();
            let mut strongest = 0f32;
            let mut most = 0;
            for n in 0..(120 * 60) {
                flow.step(f64::from(n) / 60., &[source(0, working)], target(), &[], true);
                most = most.max(flow.packets.len());
                strongest = flow.packets.iter().map(|p| p.strength).fold(strongest, f32::max);
            }
            (flow.births, most, strongest)
        };
        let runs: Vec<_> = [1, 4, 10, 20, 40].map(births).into_iter().collect();
        for pair in runs.windows(2) {
            assert!(pair[1].0 >= pair[0].0 && pair[1].2 >= pair[0].2, "{runs:?}");
        }
        assert!(runs[3].0 > runs[1].0 * 2, "twenty waifus are not four: {runs:?}");
        assert!(runs[0].1 <= 2 && runs[4].1 <= 5 && runs[4].1 > runs[0].1, "{runs:?}");
        assert!(runs[0].0 >= 10, "one waifu still sends a packet every six seconds or so: {runs:?}");
        assert_eq!((stream(load(1)), stream(load(4)), stream(load(40))), (2, 3, 5));
        assert_eq!(load(0), 0.);
        assert_eq!((activity(2), activity(4), activity(40)), (0.5, 1., 1.), "the pillars keep their own measure");
    }
    #[test]
    fn arc_length_routes_hit_anchors_and_retarget_without_restarting() {
        let from = Pt { x: 300., y: -100. };
        let to = Pt { x: 0., y: 0. };
        let mut route = Route::new("stable", from, to, &[Rect { x: 120., y: -70., w: 30., h: 30. }]);
        assert!(distance(route.sample(0.), from) < 1e-8);
        assert!(distance(route.sample(1.), to) < 1e-8);
        let steps: Vec<_> = (1..64).map(|n| distance(route.sample((n - 1) as f64 / 64.), route.sample(n as f64 / 64.))).collect();
        assert!(steps.iter().copied().fold(0., f64::max) / steps.iter().copied().fold(f64::INFINITY, f64::min) < 1.1);
        let before = route.sample(0.5);
        route.retarget(Pt { x: 330., y: -100. }, Pt { x: 0., y: -25. }, 1. / 60.);
        assert!(distance(before, route.sample(0.5)) < 5.);
        assert_eq!(Route::new("stable", from, to, &[]).points, Route::new("stable", from, to, &[]).points);
    }
    #[test]
    fn all_handoffs_and_growth_masks_are_present_and_aligned() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/resonance_flow");
        assert_eq!(catalogue().len(), 14);
        for p in catalogue().values() {
            let image = image::open(root.join(&p.packet)).unwrap().into_rgba8();
            assert_eq!(image.dimensions(), (16, 16));
            assert!(image.pixels().any(|p| p[3] > 0));
            assert!(image.pixels().filter(|p| p[3] > 0).all(|p| p[0] == 255 && p[1] == 255 && p[2] == 255));
            assert!(p.drift <= 3.);
            assert!(p.trail_spacing > 0.);
        }
        let art = crate::hearth::growth::Art::bundled();
        for (i, s) in art.stages.iter().enumerate() {
            let mask = image::open(root.join(format!("hearth_{i:02}_{}_emission.png", s.name))).unwrap().into_rgba8();
            assert_eq!(mask.dimensions(), (128, 256));
            assert!(mask.pixels().any(|p| p[3] > 0));
            assert!(mask.pixels().filter(|p| p[3] > 0).all(|p| p[0] == p[1] && p[1] == p[2]));
        }
    }
}
