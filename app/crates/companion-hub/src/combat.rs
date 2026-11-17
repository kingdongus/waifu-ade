//! Cosmetic encounters, driven by explicit harness episodes. No HP, damage,
//! timers-to-victory, quest mutation or earned Beacon progress lives here.
pub mod choreography;
use crate::{js::hash_seed, scene::inside_arena, world::Pt};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet, VecDeque};
use std::sync::LazyLock;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Working,
    Waiting,
    NeedsInput,
    Blocked,
    Succeeded,
    Failed,
    Cancelled,
    #[serde(other)]
    Unknown,
}
impl State {
    pub fn ended(self) -> bool {
        matches!(self, Self::Succeeded | Self::Failed | Self::Cancelled | Self::Unknown)
    }
    pub fn marker(self) -> &'static str {
        match self {
            Self::NeedsInput => "needs_user_input",
            Self::Blocked => "blocked_lock",
            Self::Waiting => "waiting_hourglass",
            Self::Failed => "tool_error",
            _ => "charge_glyph",
        }
    }
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Episode {
    pub id: String,
    pub started: u64,
    pub updated: u64,
    pub state: State,
    #[serde(default)]
    pub cue: Option<Cue>,
}
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Cue {
    pub id: String,
    pub kind: String,
    pub ts: u64,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Feed {
    pub spawn: String,
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Clone)]
pub struct Encounter {
    pub episode: Episode,
    pub state: State,
    pub changed: u64,
    pub appeared: Option<u64>,
}
impl Encounter {
    pub fn visible(&self, now: u64) -> bool {
        // Unknown/idle draws no encounter; an invisible fade must not hold
        // walkers or the retreat of their supported ground.
        self.state != State::Unknown && (!self.state.ended() || now.saturating_sub(self.changed) < 1100)
    }
    pub fn seed(&self) -> u32 {
        hash_seed(&self.episode.id)
    }
}

/// Active snapshots survive a GUI restart with the same enemy. Historical
/// finals are baseline, never replays. Source IDs are durable in the feed;
/// the bounded receipt set also prevents duplicate effects during reconnects.
pub struct Encounters {
    since: u64,
    pub active: BTreeMap<String, Encounter>,
    receipts: HashSet<String>,
    order: VecDeque<String>,
    pub victories: u64,
}
impl Encounters {
    pub fn new(now: u64) -> Self {
        Self { since: now, active: BTreeMap::new(), receipts: HashSet::new(), order: VecDeque::new(), victories: 0 }
    }
    /// Reconnection is a new snapshot baseline, never a backlog of victories.
    pub fn baseline(&mut self, now: u64) {
        self.since = now;
        self.active.clear();
    }
    pub fn completion(&mut self, key: &str, episode: &Episode, now: u64) -> Option<String> {
        if !episode.state.ended() {
            return None;
        }
        let receipt = format!("combat:{key}:{}", episode.id);
        if !self.receipts.insert(receipt.clone()) {
            return None;
        }
        self.order.push_back(receipt.clone());
        while self.order.len() > 4096 {
            if let Some(old) = self.order.pop_front() {
                self.receipts.remove(&old);
            }
        }
        if episode.state == State::Succeeded && episode.updated >= self.since && now.saturating_sub(episode.updated) < 8000 {
            self.victories += 1;
            Some(receipt)
        } else {
            None
        }
    }
    /// `status` may pause/end a visual, but can never award a victory. `episode`
    /// comes from a harness record, or an explicitly marked legacy fallback.
    pub fn sync(&mut self, key: &str, episode: Option<Episode>, status: Option<&str>, ask: bool, now: u64) -> Option<String> {
        let Some(episode) = episode else {
            self.active.remove(key);
            return None;
        };
        let state = if episode.state.ended() {
            episode.state
        } else if ask {
            State::NeedsInput
        } else {
            match status {
                Some("blocked") => State::Blocked,
                Some("working" | "starting") => episode.state,
                _ => State::Unknown,
            }
        };
        let fresh_final = episode.state.ended() && episode.updated >= self.since && now.saturating_sub(episode.updated) < 8000;
        let completed = self.completion(key, &episode, now);
        match self.active.get_mut(key) {
            Some(e) if e.episode.id == episode.id => {
                if e.state != state {
                    e.changed = now;
                }
                e.state = state;
                e.episode = episode;
            }
            _ => {
                // Don't resurrect old completed encounters at startup.
                if state.ended() && !fresh_final {
                    return completed;
                }
                let appeared = (!state.ended() && episode.started >= self.since).then_some(now);
                self.active.insert(key.to_owned(), Encounter { episode, state, changed: now, appeared });
            }
        }
        completed
    }
    pub fn retain(&mut self, keys: &HashSet<String>) {
        self.active.retain(|k, _| keys.contains(k));
    }
    pub fn get(&self, key: &str, now: u64) -> Option<&Encounter> {
        self.active.get(key).filter(|e| e.visible(now))
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Enemy {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub tier: u8,
    #[serde(default)]
    pub hit: Option<EnemyFrame>,
    #[serde(default)]
    pub bounds: Option<[f64; 4]>,
    pub name: String,
    pub file: String,
    pub danger: String,
    /// Engine-owned contact surface for intentionally submerged anatomy.
    #[serde(default)]
    pub immersion: Option<String>,
    pub width: u32,
    pub height: u32,
    pub anchor: [f64; 2],
}
pub type Enemies = BTreeMap<String, Vec<Enemy>>;
#[derive(Debug, Clone, Deserialize)]
pub struct EnemyFrame {
    pub file: String,
    pub width: u32,
    pub height: u32,
    pub anchor: [f64; 2],
}
impl Enemy {
    pub fn visual_bounds(&self) -> [f64; 4] {
        self.bounds.unwrap_or([-self.anchor[0], -self.anchor[1], self.width as f64 - self.anchor[0], self.height as f64 - self.anchor[1]])
    }
    pub fn sprite(&self, hit: bool) -> (&str, u32, [f64; 2]) {
        if hit && let Some(frame) = &self.hit {
            return (&frame.file, frame.width, frame.anchor);
        }
        (&self.file, self.width, self.anchor)
    }
}
/// Stable ordering across the complete art roster for previews and layout checks.
pub fn candidates<'a>(catalogue: &'a Enemies, biome: &str, key: &str) -> Vec<&'a Enemy> {
    let Some(list) = catalogue.get(biome) else { return Vec::new() };
    let mut candidates: Vec<_> = list.iter().collect();
    candidates.sort_by_key(|e| hash_seed(&format!("{biome}:{key}:{}", e.id)));
    candidates
}
// Avalanche the seeded hash so tier and creature draws do not share low-bit patterns.
fn encounter_roll(key: &str) -> u32 {
    let mut n = hash_seed(key);
    n ^= n >> 16;
    n = n.wrapping_mul(0x7feb352d);
    n ^= n >> 15;
    n = n.wrapping_mul(0x846ca68b);
    n ^ (n >> 16)
}

/// Non-quest encounters: tiers 1–5 have weights 25/45/25/4/1 percent.
/// Separate tier and creature draws keep every creature in the chosen tier eligible.
pub fn encounter_tier(key: &str, quest_effort: Option<u8>) -> u8 {
    if let Some(tier @ 1..=5) = quest_effort {
        return tier;
    }
    match encounter_roll(&format!("tier:{key}")) % 100 {
        0..=24 => 1,
        25..=69 => 2,
        70..=94 => 3,
        95..=98 => 4,
        _ => 5,
    }
}

/// Choose once per encounter, restricted to quest effort or the weighted ambient tier.
/// Unknown quest effort uses the same distribution as ordinary work.
pub fn enemy<'a>(catalogue: &'a Enemies, biome: &str, key: &str, quest_effort: Option<u8>) -> Option<&'a Enemy> {
    let tier = encounter_tier(key, quest_effort);
    let eligible: Vec<_> = catalogue.get(biome)?.iter().filter(|e| e.tier == tier).collect();
    if eligible.is_empty() {
        return None;
    }
    eligible.get(encounter_roll(&format!("creature:{biome}:{key}")) as usize % eligible.len()).copied()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}
impl Rect {
    pub fn overlaps(self, b: Self) -> bool {
        self.x < b.x + b.w && self.x + self.w > b.x && self.y < b.y + b.h && self.y + self.h > b.y
    }
    pub fn inside(self, arena: f64) -> bool {
        self.y >= 8.
            && [self.x, self.x + self.w].iter().all(|&x| [self.y, self.y + self.h].iter().all(|&y| inside_arena(x, y, arena, arena)))
    }
}
#[derive(Debug, Clone, Copy)]
pub struct Placement {
    pub foot: Pt,
    pub rect: Rect,
    pub scale: f64,
    pub facing: f64,
}
/// Cosmetic enemies always appear beside their companion. Terrain, labels,
/// other actors and clearing boundaries do not gate combat visibility.
pub fn place(enemy: &Enemy, foot: Pt, arena: f64) -> Placement {
    let facing = if foot.x > arena / 2. { -1. } else { 1. };
    let scale = 0.5;
    let bounds = enemy.visual_bounds();
    let width = (bounds[2] - bounds[0]) * scale;
    let at = Pt { x: foot.x + facing * (50. + width / 2.), y: foot.y };
    Placement {
        foot: at,
        rect: Rect { x: at.x + bounds[0] * scale, y: at.y + bounds[1] * scale, w: width, h: (bounds[3] - bounds[1]) * scale },
        scale,
        facing,
    }
}

#[derive(Clone, Deserialize)]
pub struct Effect {
    pub frame_size: [u32; 2],
    pub frame_count: u32,
    pub sheet: String,
    pub frame_ms: u64,
    pub anchor: [f64; 2],
    #[serde(rename = "loop")]
    pub looping: bool,
}
impl Effect {
    pub fn frame(&self, elapsed: u64, reduced: bool) -> u32 {
        if reduced {
            return 3.min(self.frame_count.saturating_sub(1));
        }
        let frame = elapsed / self.frame_ms.max(1);
        if self.looping {
            (frame % self.frame_count.max(1) as u64) as u32
        } else {
            frame.min(self.frame_count.saturating_sub(1) as u64) as u32
        }
    }
}
#[derive(Deserialize)]
pub struct Vfx {
    pub effects: BTreeMap<String, Effect>,
}

#[derive(Debug, Clone, Copy)]
pub enum Anchor {
    Feet,
    Head,
    Enemy,
    EnemyFeet,
    Between(f64),
    Contact,
    Guard,
    ActorFeet,
    Rest,
}
#[derive(Debug, Clone)]
pub struct Fx {
    pub name: &'static str,
    pub at: Anchor,
    pub elapsed: u64,
    pub strong: bool,
    pub duration: Option<u64>,
}
#[derive(Default)]
pub struct Pose {
    pub actor: Pt,
    pub enemy: Pt,
    pub frame: u32,
    pub opacity: f32,
    pub hit: bool,
    pub effects: Vec<Fx>,
}
#[derive(Deserialize)]
struct Keyframe {
    t: f64,
    dx: f64,
    dy: f64,
}
#[derive(Deserialize)]
struct Recipe {
    duration_ms: u64,
    keyframes: Vec<Keyframe>,
}
static RECIPES: LazyLock<BTreeMap<String, Recipe>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../assets/combat/recipes.json")).expect("bundled choreography"));
fn motion(name: &str, elapsed: u64, facing: f64) -> Pt {
    let Some(recipe) = RECIPES.get(name) else { return Pt::default() };
    let t = (elapsed as f64 / recipe.duration_ms.max(1) as f64).clamp(0., 1.);
    for pair in recipe.keyframes.windows(2) {
        if t >= pair[0].t && t <= pair[1].t {
            let f = (t - pair[0].t) / (pair[1].t - pair[0].t).max(0.0001);
            return Pt { x: (pair[0].dx + (pair[1].dx - pair[0].dx) * f) * facing, y: pair[0].dy + (pair[1].dy - pair[0].dy) * f };
        }
    }
    Pt::default()
}
/// Slow readable choreography. Phase derives from the episode, never from tool
/// throughput. The action can repeat indefinitely without damaging an enemy.
pub fn pose(e: &Encounter, now: u64, facing: f64, reduced: bool, detailed: bool) -> Pose {
    let mut p = Pose { opacity: 1., ..Pose::default() };
    let age = now.saturating_sub(e.changed);
    let mut add = |name, at, elapsed, strong| p.effects.push(Fx { name, at, elapsed, strong, duration: None });
    if e.state.ended() {
        if reduced {
            p.opacity = 0.;
            return p;
        }
        p.opacity = (1. - age as f32 / 650.).clamp(0., 1.);
        let name = if e.state == State::Succeeded { "enemy_defeat" } else { "neutral_dissolve" };
        add(name, Anchor::Enemy, age, true);
        if e.state == State::Succeeded && age > 300 {
            add("victory_sparkle", Anchor::Head, age - 300, false);
        } else if e.state == State::Failed {
            add("tool_error", Anchor::Head, age, false);
        }
        return p;
    }
    if let Some(cue) = &e.episode.cue
        && e.state == State::Working
        && cue.kind == "tool_error"
        && now.saturating_sub(cue.ts) < 1500
    {
        let elapsed = now.saturating_sub(cue.ts);
        add("tool_error", Anchor::Head, elapsed.min(600), false);
        if !reduced {
            p.actor = motion("take_hit", elapsed, facing);
        }
        return p; // a local stagger, never an episode loss
    }
    if e.state != State::Working || reduced || !detailed {
        add(e.state.marker(), if e.state == State::Working { Anchor::Feet } else { Anchor::Head }, age, false);
        return p;
    }
    if let Some(at) = e.appeared
        && now.saturating_sub(at) < 800
    {
        add("spawn_rift", Anchor::EnemyFeet, now - at, true);
        return p;
    }
    choreography::exchange(choreography::Profile::Recoil, age, facing, 1., true)
}
/// Per-island effect budget, separate from the number of encounters. Status
/// markers use this budget too; existing text status remains visible always.
#[derive(Default)]
pub struct Budget {
    normal: u8,
    strong: u8,
}
impl Budget {
    pub fn reserved(count: u8) -> Self {
        Self { normal: count.min(3), strong: 0 }
    }
    pub fn reserve_defense(&mut self) -> bool {
        self.take(false)
    }
    pub fn take(&mut self, strong: bool) -> bool {
        let (count, limit) = if strong { (&mut self.strong, 1) } else { (&mut self.normal, 3) };
        if *count >= limit {
            return false;
        }
        *count += 1;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn idle_status_releases_invisible_encounters_without_awarding_work() {
        let mut model = Encounters::new(1000);
        model.sync("worker", Some(ep(State::Working, 1001)), Some("working"), false, 1001);
        assert!(model.get("worker", 1001).is_some());
        model.sync("worker", Some(ep(State::Working, 1001)), Some("idle"), false, 1100);
        assert!(model.get("worker", 1100).is_none());
        assert_eq!(model.victories, 0);
        model.sync("worker", Some(ep(State::Waiting, 1001)), Some("working"), false, 1200);
        assert!(model.get("worker", 1200).is_some());
    }
    fn ep(state: State, updated: u64) -> Episode {
        Episode { id: "turn-a".into(), started: 1000, updated, state, cue: None }
    }
    #[test]
    fn activity_never_turns_into_success_and_reconnect_never_replays_it() {
        let mut c = Encounters::new(900);
        c.sync("t:s", Some(ep(State::Working, 1000)), Some("working"), false, 1000);
        let seed = c.get("t:s", 1000).unwrap().seed();
        c.sync("t:s", Some(ep(State::Working, 1000)), Some("blocked"), true, 2000);
        assert_eq!(c.get("t:s", 2000).unwrap().state, State::NeedsInput);
        c.sync("t:s", Some(ep(State::Working, 1000)), Some("working"), false, 3000);
        assert_eq!(c.get("t:s", 3000).unwrap().seed(), seed);
        assert!(c.sync("t:s", Some(ep(State::Working, 1000)), Some("done"), false, 4000).is_none());
        assert_eq!(c.victories, 0);
        assert!(c.sync("t:s", Some(ep(State::Succeeded, 4500)), Some("done"), false, 4500).is_some());
        assert!(c.sync("t:s", Some(ep(State::Succeeded, 4500)), Some("done"), false, 5000).is_none());
        let mut restarted = Encounters::new(6000);
        assert!(restarted.sync("t:s", Some(ep(State::Succeeded, 4500)), Some("done"), false, 6100).is_none());
        assert!(restarted.get("t:s", 6100).is_none());
    }
    #[test]
    fn failures_cancellations_and_unknowns_never_emit_completion() {
        for s in [State::Failed, State::Cancelled, State::Unknown] {
            let mut c = Encounters::new(0);
            assert!(c.sync("t:s", Some(ep(s, 1000)), Some("done"), false, 1100).is_none());
            if s == State::Unknown {
                assert!(c.get("t:s", 1100).is_none());
            } else {
                assert!(!pose(c.get("t:s", 1100).unwrap(), 1200, 1., false, true).effects.iter().any(|f| f.name == "enemy_defeat"));
            }
            assert!(c.get("t:s", 2300).is_none());
        }
    }
    #[test]
    fn long_running_and_reduced_motion_have_no_progress_or_movement() {
        let e = Encounter { episode: ep(State::Working, 1000), state: State::Working, changed: 1000, appeared: None };
        for now in [1100, 30_000, 1_200_000, 86_400_000] {
            let p = pose(&e, now, 1., true, true);
            assert_eq!(p.actor, Pt::default());
            assert_eq!(p.enemy, Pt::default());
            assert_eq!(p.opacity, 1.);
            assert_eq!(p.effects[0].name, "charge_glyph");
        }
    }
    #[test]
    fn tool_failure_is_a_brief_cue_and_a_busy_small_clearing_fits_an_enemy() {
        let mut episode = ep(State::Working, 1000);
        episode.cue = Some(Cue { id: "tool-a".into(), kind: "tool_error".into(), ts: 2000 });
        let e = Encounter { episode, state: State::Working, changed: 1000, appeared: None };
        assert_eq!(pose(&e, 2200, 1., false, true).effects[0].name, "tool_error");
        assert_eq!(pose(&e, 60_000, 1., false, true).opacity, 1.);
        let enemy = Enemy {
            name: "Small foe".into(),
            file: "".into(),
            danger: "minor".into(),
            width: 64,
            height: 64,
            anchor: [32., 63.],
            ..Enemy::default()
        };
        let p = place(&enemy, Pt { x: 86., y: 80. }, 170.);
        assert_eq!(p.foot.y, 80.);
    }
    #[test]
    fn enemies_spawn_nearby_even_outside_tiny_clearings() {
        let e = Enemy { width: 512, height: 512, anchor: [256., 511.], ..Enemy::default() };
        for foot in [Pt { x: 0., y: 0. }, Pt { x: 35., y: 100. }, Pt { x: 175., y: 140. }] {
            let p = place(&e, foot, 20.);
            assert!(!p.rect.inside(20.));
            assert_eq!(p.foot.y, foot.y);
            assert_eq!((p.foot.x - foot.x).abs(), 178.);
            assert!((p.rect.y + 511. * p.scale - p.foot.y).abs() < 0.0001);
        }
    }
    #[test]
    fn impact_pose_is_brief_and_never_used_for_waiting_errors_or_defeat() {
        let mut e = Encounter { episode: ep(State::Working, 1000), state: State::Working, changed: 1000, appeared: None };
        let start = 13_000;
        let hit_times: Vec<_> = (start..start + 12000).filter(|&now| pose(&e, now, 1., false, true).hit).collect();
        assert_eq!(hit_times.len(), 480);
        for now in hit_times {
            assert!(!pose(&e, now, 1., true, true).hit);
            assert!(!pose(&e, now, 1., false, false).hit);
        }
        for state in [State::Waiting, State::Succeeded, State::Failed, State::Cancelled] {
            e.state = state;
            assert!((start..start + 12000).all(|now| !pose(&e, now, 1., false, true).hit));
        }
        e.state = State::Working;
        e.episode.cue = Some(Cue { id: "error".into(), kind: "tool_error".into(), ts: start });
        assert!((start..start + 1500).all(|now| !pose(&e, now, 1., false, true).hit));
    }

    #[test]
    fn quest_effort_selects_only_its_tier_in_every_biome() {
        let c: Enemies = serde_json::from_str(include_str!("../../../assets/combat/enemies.json")).unwrap();
        for biome in c.keys() {
            for tier in 1..=5 {
                let mut seen = HashSet::new();
                for n in 0..600 {
                    let key = format!("session:episode-{n}");
                    let foe = enemy(&c, biome, &key, Some(tier)).unwrap();
                    assert_eq!(foe.tier, tier);
                    seen.insert(&foe.id);
                    assert_eq!(enemy(&c, biome, &key, Some(tier)).unwrap().id, foe.id);
                }
                assert_eq!(seen.len(), 6, "every creature must be reachable");
            }
        }
    }

    #[test]
    fn ordinary_work_has_a_tier_two_peak_and_rare_high_tiers() {
        let mut counts = [0usize; 5];
        for n in 0..100_000 {
            let key = format!("session:episode-{n}");
            let tier = encounter_tier(&key, None);
            counts[tier as usize - 1] += 1;
            assert_eq!(encounter_tier(&key, Some(0)), tier);
            assert_eq!(encounter_tier(&key, Some(6)), tier);
        }
        for (count, expected) in counts.into_iter().zip([25_000, 45_000, 25_000, 4_000, 1_000]) {
            assert!(count.abs_diff(expected) < 1000, "unexpected distribution: {counts:?}");
        }
    }

    #[test]
    fn budget_and_asset_contract() {
        let mut budget = Budget::default();
        assert_eq!((0..100).filter(|_| budget.take(false)).count(), 3);
        assert_eq!((0..100).filter(|_| budget.take(true)).count(), 1);
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/combat");
        let c: Enemies = serde_json::from_str(&std::fs::read_to_string(root.join("enemies.json")).unwrap()).unwrap();
        assert_eq!(c.values().map(Vec::len).sum::<usize>(), 420);
        assert_eq!(c.len(), 14);
        for list in c.values() {
            assert_eq!(list.len(), 30);
            for tier in 1..=5 {
                assert_eq!(list.iter().filter(|e| e.tier == tier).count(), 6);
            }
            for e in list {
                assert_eq!(image::image_dimensions(root.join(&e.file)).unwrap(), (e.width, e.height));
                // Even landmark tiers remain placeable at the shared scale when
                // terrain provides enough room; they are not silently excluded.
                assert_eq!(place(e, Pt { x: 500., y: 500. }, 1000.).scale, 0.5);
                let hit = e.hit.as_ref().expect("every enemy has a hit pose");
                assert_eq!(image::image_dimensions(root.join(&hit.file)).unwrap(), (hit.width, hit.height));
                for file in [&e.file, &hit.file] {
                    let sprite = image::open(root.join(file)).unwrap().to_rgba8();
                    let (w, h) = sprite.dimensions();
                    assert!(sprite.pixels().any(|p| p[3] == 0), "{file} must retain transparency");
                    assert!(sprite.pixels().all(|p| p[3] == 255 || p.0 == [0, 0, 0, 0]), "{file}: binary alpha without hidden RGB");
                    assert!((0..w).any(|x| sprite.get_pixel(x, 0)[3] > 0));
                    assert!((0..w).any(|x| sprite.get_pixel(x, h - 1)[3] > 0));
                    assert!((0..h).any(|y| sprite.get_pixel(0, y)[3] > 0));
                    assert!((0..h).any(|y| sprite.get_pixel(w - 1, y)[3] > 0));
                }
                for (width, height, anchor) in [(e.width, e.height, e.anchor), (hit.width, hit.height, hit.anchor)] {
                    let bounds = e.visual_bounds();
                    assert!(bounds[0] <= -anchor[0] && bounds[1] <= -anchor[1]);
                    assert!(bounds[2] >= width as f64 - anchor[0] && bounds[3] >= height as f64 - anchor[1]);
                }
            }
        }
        assert_eq!(enemy(&c, "forest", "a", None).unwrap().file, enemy(&c, "forest", "a", None).unwrap().file);
        let v: Vfx = serde_json::from_str(&std::fs::read_to_string(root.join("manifest.json")).unwrap()).unwrap();
        for e in v.effects.values() {
            assert_eq!(image::image_dimensions(root.join(&e.sheet)).unwrap(), (e.frame_size[0] * e.frame_count, e.frame_size[1]));
            assert!(e.frame(10_000, false) < 8);
            assert_eq!(e.frame(1, true), e.frame(5000, true));
        }
    }
}
