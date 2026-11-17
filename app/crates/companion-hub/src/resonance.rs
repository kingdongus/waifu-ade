//! Satellite landmarks and best-effort completion ceremonies. No task mutation,
//! quest accounting or earned Beacon progress is controlled by this animation.
use crate::{islands::Rect, world::Pt};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet, VecDeque};

pub const SANCTUARY: f64 = 56.;
pub const CHARGE_MS: u64 = 280;
pub const RELEASE_MS: u64 = 180;
pub const COOLDOWN_MS: u64 = 500;
pub const LIFETIME_MS: u64 = CHARGE_MS + RELEASE_MS + COOLDOWN_MS;
pub const MAX_CEREMONIES: usize = 24;

#[derive(Debug, Clone, Deserialize)]
pub struct Spire {
    pub id: String,
    pub base: String,
    pub emission_mask: String,
    pub colour: String,
    pub size: [u32; 2],
    pub ground_anchor: [f64; 2],
    pub wisp_origin: [f64; 2],
    pub collision: bool,
    pub interactive: bool,
}
impl Spire {
    pub fn top_left(&self, origin: Pt) -> Pt {
        Pt { x: origin.x - self.ground_anchor[0], y: origin.y - self.ground_anchor[1] }
    }
    pub fn emission(&self, origin: Pt) -> Pt {
        let top = self.top_left(origin);
        Pt { x: top.x + self.wisp_origin[0], y: top.y + self.wisp_origin[1] }
    }
}
#[derive(Deserialize)]
pub struct Catalogue {
    pub biomes: Vec<Spire>,
}
impl Catalogue {
    pub fn bundled() -> Self {
        serde_json::from_str(include_str!("../../../assets/resonance/manifest.json")).expect("bundled resonance spires")
    }
    pub fn get(&self, biome: &str) -> Option<&Spire> {
        self.biomes.iter().find(|s| s.id == biome)
    }
}

/// Illustration and sanctuary exclusion in the terrain's top-left coordinates.
/// This is only for scenery composition; it never participates in hit testing.
pub fn clear_zone(radius: f64) -> Rect {
    Rect { x: radius - SANCTUARY, y: radius - 76., w: SANCTUARY * 2., h: 76. + SANCTUARY }
}
pub fn scenery_clear(bounds: Rect, radius: f64) -> bool {
    let zone = clear_zone(radius);
    !(bounds.x < zone.x + zone.w && bounds.x + bounds.w > zone.x && bounds.y < zone.y + zone.h && bounds.y + bounds.h > zone.y)
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Activity {
    #[default]
    Idle,
    Waiting,
    Working,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Active,
    Charge,
    Release,
    Cooldown,
}
pub struct Light {
    pub phase: Phase,
    pub emission: f32,
    pub halo: f32,
    pub ring: f32,
}
struct Ceremony {
    id: String,
    at: u64,
    released: bool,
    count: usize,
}
pub struct Release {
    pub project: String,
    pub id: String,
    pub at: u64,
}
#[derive(Default)]
pub struct Resonance {
    ceremonies: BTreeMap<String, Ceremony>,
    seen: HashSet<String>,
    receipts: VecDeque<String>,
    pub successes: u64,
    pub releases: u64,
}
impl Resonance {
    /// Only callers holding an authoritative, fresh success receipt may call
    /// this. Quest wrappers never enter this path. Receipts are bounded; the
    /// authoritative episode feed also deduplicates and rejects historical work.
    pub fn success(&mut self, project: &str, id: &str, now: u64) -> bool {
        if !self.seen.insert(id.into()) {
            return false;
        }
        self.receipts.push_back(id.into());
        while self.receipts.len() > 4096 {
            if let Some(old) = self.receipts.pop_front() {
                self.seen.remove(&old);
            }
        }
        self.successes += 1;
        self.prune(now);
        if let Some(c) = self.ceremonies.get_mut(project)
            && now.saturating_sub(c.at) < CHARGE_MS
        {
            c.count += 1;
        } else if self.ceremonies.contains_key(project) || self.ceremonies.len() < MAX_CEREMONIES {
            self.ceremonies.insert(project.into(), Ceremony { id: id.into(), at: now, released: false, count: 1 });
        }
        true
    }
    fn prune(&mut self, now: u64) {
        self.ceremonies.retain(|_, c| now.saturating_sub(c.at) < LIFETIME_MS);
    }
    pub fn advance(&mut self, now: u64) -> Vec<Release> {
        self.prune(now);
        let mut out = vec![];
        for (project, c) in &mut self.ceremonies {
            let age = now.saturating_sub(c.at);
            if !c.released && age >= CHARGE_MS {
                c.released = true;
                // A hidden/paused Hub never builds a backlog of late flights.
                if age < CHARGE_MS + RELEASE_MS {
                    self.releases += 1;
                    out.push(Release { project: project.clone(), id: c.id.clone(), at: c.at + CHARGE_MS });
                }
            }
        }
        out
    }
    pub fn reset_visuals(&mut self) {
        self.ceremonies.clear();
    }
    pub fn retain(&mut self, projects: &HashSet<String>) {
        self.ceremonies.retain(|p, _| projects.contains(p));
    }
    pub fn live(&self, now: u64) -> bool {
        self.ceremonies.values().any(|c| now.saturating_sub(c.at) < LIFETIME_MS)
    }
    pub fn light(&self, project: &str, activity: Activity, now: u64, reduced: bool, zoom: f64) -> Light {
        let wave = if reduced { 0.5 } else { ((now as f64 / 850.).sin() * 0.5 + 0.5) as f32 };
        let base = match activity {
            Activity::Idle => 0.25,
            Activity::Waiting => 0.30,
            Activity::Working => 0.35 + wave * 0.10,
        };
        let mut light =
            Light { phase: if activity == Activity::Idle { Phase::Idle } else { Phase::Active }, emission: base, halo: 0., ring: 0. };
        if let Some(c) = self.ceremonies.get(project) {
            let age = now.saturating_sub(c.at);
            if age < LIFETIME_MS {
                if reduced {
                    light.phase = Phase::Release;
                    light.emission = 0.72;
                    light.halo = 0.;
                } else {
                    let strength = (0.75 + c.count.min(4) as f32 * 0.05).min(0.95);
                    let (phase, fade) = if age < CHARGE_MS {
                        (Phase::Charge, age as f32 / CHARGE_MS as f32)
                    } else if age < CHARGE_MS + RELEASE_MS {
                        (Phase::Release, 1.)
                    } else {
                        (Phase::Cooldown, 1. - (age - CHARGE_MS - RELEASE_MS) as f32 / COOLDOWN_MS as f32)
                    };
                    light.phase = phase;
                    light.emission = base + (strength - base) * fade;
                    light.halo = fade * 0.12;
                    light.ring = fade * 0.25;
                }
            }
        }
        let distant = (zoom / 0.55).clamp(0.35, 1.) as f32;
        light.emission *= distant;
        light.halo *= distant;
        light.ring *= distant;
        light
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        hearth,
        world::{self, Member},
    };
    #[test]
    fn resting_core_is_steady_without_work_or_success() {
        let r = Resonance::default();
        for now in [0, 100, 900, 10000] {
            let light = r.light("idle", Activity::Idle, now, false, 1.);
            assert_eq!(light.emission, 0.25);
            assert_eq!(light.halo, 0.);
            assert_eq!(light.ring, 0.);
            assert_eq!(light.emission, r.light("idle", Activity::Idle, now, true, 1.).emission);
        }
        assert_eq!(r.successes, 0);
        assert_eq!(r.releases, 0);
    }
    #[test]
    fn authored_art_and_masks_are_aligned_for_all_biomes() {
        let cat = Catalogue::bundled();
        assert_eq!(cat.biomes.len(), 14);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/resonance");
        for s in &cat.biomes {
            assert_eq!(s.size, [48, 64]);
            assert_eq!(s.ground_anchor, [24., 63.]);
            assert!(!s.interactive && !s.collision);
            let base = image::open(root.join(&s.base)).unwrap().into_rgba8();
            let mask = image::open(root.join(&s.emission_mask)).unwrap().into_rgba8();
            assert_eq!(base.dimensions(), (48, 64));
            assert_eq!(base.dimensions(), mask.dimensions());
            assert!(mask.pixels().any(|p| p[3] > 0));
            for (b, m) in base.pixels().zip(mask.pixels()).filter(|(_, m)| m[3] > 0) {
                assert!(b[3] > 0, "{}: emission outside the sprite", s.id);
                assert_eq!(&m.0[..3], &[255, 255, 255]);
            }
            let at = Pt { x: 230., y: -140. };
            let top = s.top_left(at);
            assert_eq!(Pt { x: top.x + 24., y: top.y + 63. }, at);
            for zoom in [0.18, 0.6, 1., 2.] {
                let camera = world::Camera { x: 189., y: -43., zoom };
                let top = camera.world_point(top);
                let emit = camera.world_point(s.emission(at));
                assert!((top.x + s.wisp_origin[0] * zoom - emit.x).abs() < 1e-8);
                assert!((top.y + s.wisp_origin[1] * zoom - emit.y).abs() < 1e-8);
            }
        }
    }
    #[test]
    fn growth_keeps_the_origin_and_clearings_clear() {
        let cat = Catalogue::bundled();
        let sprite = cat.get("forest").unwrap();
        for count in [2, 10, 2] {
            let members: Vec<_> = (0..count)
                .map(|i| Member {
                    terminal: format!("t{i}"),
                    spawn: "s".into(),
                    character: "mina".into(),
                    state: Some("working".into()),
                    project: "/p".into(),
                    worktree: format!("/p/w{}", i % 3),
                    name: String::new(),
                    parent: String::new(),
                    agent: "codex".into(),
                    news: false,
                })
                .collect();
            let layout = world::reserve_origins(world::layout(&world::group(&members), 1000., 700.), SANCTUARY);
            let placed = hearth::arrange(layout, &mut Default::default());
            let island = &placed.projects[0];
            let origin = Pt { x: island.x, y: island.y };
            let top = sprite.top_left(origin);
            assert_eq!(Pt { x: top.x - origin.x, y: top.y - origin.y }, Pt { x: -24., y: -63. });
            for (i, c) in island.camps.iter().enumerate() {
                assert!((c.x - island.r).hypot(c.y - island.r) > c.r + SANCTUARY + 20.);
                for other in &island.camps[i + 1..] {
                    assert!((c.x - other.x).hypot(c.y - other.y) > c.r + other.r + 20.);
                }
            }
            assert!(!scenery_clear(Rect { x: island.r - 12., y: island.r - 50., w: 30., h: 50. }, island.r));
        }
    }
    #[test]
    fn successes_coalesce_without_duplicates_or_late_replays() {
        let mut r = Resonance::default();
        assert!(r.success("p", "episode-a", 1000));
        assert!(!r.success("p", "episode-a", 1000));
        assert!(r.success("p", "episode-b", 1000));
        assert_eq!(r.successes, 2);
        assert!(r.advance(1100).is_empty());
        assert_eq!(r.light("p", Activity::Working, 1100, false, 1.).phase, Phase::Charge);
        assert_eq!(r.advance(1280).len(), 1);
        assert!(r.advance(1290).is_empty());
        assert_eq!(r.light("p", Activity::Idle, 1290, false, 1.).phase, Phase::Release);
        assert_eq!(r.light("p", Activity::Idle, 1500, false, 1.).phase, Phase::Cooldown);
        assert_eq!(r.light("p", Activity::Idle, 2000, false, 1.).phase, Phase::Idle);
        assert_eq!(r.light("p", Activity::Working, 1100, true, 1.).ring, 0.);
        r.success("p", "episode-c", 2100);
        assert!(r.advance(5000).is_empty(), "no catch-up burst");
        for i in 0..1000 {
            r.success(&format!("p{i}"), &format!("e{i}"), 6000);
        }
        assert_eq!(r.ceremonies.len(), MAX_CEREMONIES);
        assert_eq!(r.advance(6280).len(), MAX_CEREMONIES);
        r.reset_visuals();
        assert!(!r.live(6280));
        assert!(!r.success("p", "episode-a", 6300));
    }

    #[test]
    fn reconnect_baselines_finals_and_quest_rewards_do_not_add_energy() {
        use crate::{
            combat::{Encounters, Episode, State},
            rewards::Rewards,
        };
        let mut feed = Encounters::new(100);
        let mut spires = Resonance::default();
        let ep = |id: &str, at, state| Episode { id: id.into(), started: 100, updated: at, state, cue: None };
        for state in [State::Failed, State::Cancelled, State::Unknown] {
            assert!(feed.completion("session", &ep(&format!("{state:?}"), 110, state), 120).is_none());
        }
        for i in 0..2 {
            let receipt = feed.completion("session", &ep(&format!("part-{i}"), 150, State::Succeeded), 160).unwrap();
            spires.success("project", &receipt, 160);
        }
        let mut rewards = Rewards::default();
        for _ in 0..2 {
            rewards.deliver_once("quest-wrapper", "session", Pt::default(), 3, 2, 200.);
        }
        assert_eq!(rewards.deliveries.len(), 1);
        assert_eq!(spires.successes, 2);
        assert_eq!(spires.advance(440).len(), 1);
        feed.baseline(500);
        assert!(feed.completion("session", &ep("completed-while-disconnected", 400, State::Succeeded), 510).is_none());
        assert!(feed.completion("session", &ep("new-after-reconnect", 520, State::Succeeded), 530).is_some());
    }
}
