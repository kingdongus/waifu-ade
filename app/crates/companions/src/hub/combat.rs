//! Asset-driven, inert combat art. Polls tiny episode snapshots once per second;
//! cached sheets share the world's nearest-neighbour renderer and eviction budget.
use crate::hub::{HubView, epoch_ms, pixels};
use companion_hub::combat::choreography::MotionSpace;
use companion_hub::combat::{self as model, Anchor as FxAnchor, Episode, Feed, Placement, State};
use companion_hub::world::{Member, Pt};
use companion_state::StateDir;
use gpui::{AnyElement, Window};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::SystemTime;

type Stamp = Option<(SystemTime, u64)>;
fn stamp(path: &Path) -> Stamp {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}
#[derive(Default)]
struct Read {
    stamp: Stamp,
    feed: Option<Feed>,
}
#[derive(Default)]
struct Prompt {
    stamp: Stamp,
    last: Option<(String, u64)>,
}
struct Slot {
    id: String,
    enemy_id: String,
    foot: Pt,
    arena: f64,
    placed: Option<Placement>,
    clock: model::choreography::Clock,
    travel: f64,
    checked: Option<MotionSpace>,
}
use companion_state::metaprogression::Defeat;

pub(super) struct Combat {
    defenses: HashMap<String, (String, u64)>,
    selected: HashMap<String, (String, String, u64)>,
    pending_kills: Vec<Defeat>,
    pub progress_error: Option<String>,
    pub model: model::Encounters,
    enemies: model::Enemies,
    vfx: model::Vfx,
    feeds: HashMap<String, Read>,
    prompts: HashMap<String, Prompt>,
    slots: HashMap<String, Slot>,
    pub drawn: usize,
    pub effects: usize,
    pub foes: usize,
    pub hit_draws: usize,
    pub rush_draws: usize,
    pub block_draws: usize,
    /// Encounters drawn without a foe because none fits clear of the sprites, labels and terrain.
    pub crowded: usize,
}
pub(super) struct Drawing {
    /// The foe and its shadow, behind the companion.
    pub below: Vec<pixels::Quad>,
    /// The effects, in front of everybody in the clearing.
    pub above: Vec<pixels::Quad>,
    pub offset: Pt,
    pub frame: u32,
    pub facing: Option<&'static str>,
}
impl Combat {
    #[allow(clippy::too_many_arguments)]
    pub fn signal(
        &self,
        root: &Path,
        images: &mut pixels::PixelImages,
        at: Pt,
        zoom: f64,
        origin: Pt,
        now: u64,
        reduced: bool,
        window: &Window,
    ) -> AnyElement {
        let e = &self.vfx.effects["agent_signal"];
        images.sheet(
            &root.join(&e.sheet),
            e.frame(now % 720, reduced),
            e.frame_count,
            false,
            Pt { x: (at.x - e.anchor[0] * 0.75) * zoom, y: (at.y - e.anchor[1] * 0.75) * zoom },
            e.frame_size[0] as f64 * 0.75 * zoom,
            origin,
            window,
        )
    }
    pub fn new() -> Self {
        Self {
            defenses: HashMap::new(),
            selected: HashMap::new(),
            pending_kills: Vec::new(),
            progress_error: None,
            model: model::Encounters::new(epoch_ms() as u64),
            enemies: serde_json::from_str(include_str!("../../../../assets/combat/enemies.json")).expect("bundled enemies"),
            vfx: serde_json::from_str(include_str!("../../../../assets/combat/manifest.json")).expect("bundled VFX"),
            feeds: HashMap::new(),
            prompts: HashMap::new(),
            slots: HashMap::new(),
            drawn: 0,
            effects: 0,
            foes: 0,
            hit_draws: 0,
            rush_draws: 0,
            block_draws: 0,
            crowded: 0,
        }
    }
    pub fn refresh(
        &mut self,
        state: &StateDir,
        members: &[Member],
        asking: impl Fn(&str) -> bool,
        context: &HashMap<String, (String, Option<u8>)>,
        now: u64,
    ) -> Vec<(String, String)> {
        let keys: HashSet<_> = members.iter().map(Member::key).collect();
        self.model.retain(&keys);
        self.slots.retain(|k, _| keys.contains(k));
        self.feeds.retain(|k, _| keys.contains(k));
        self.prompts.retain(|k, _| keys.contains(k));
        let mut completions = vec![];
        let mut retained = HashSet::new();
        for m in members {
            let key = m.key();
            let Some(path) = state.episodes_path(&m.terminal) else { continue };
            let read = self.feeds.entry(key.clone()).or_default();
            let current = stamp(&path);
            if current != read.stamp {
                read.feed = std::fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok());
                read.stamp = current;
            }
            let mut episode = read.feed.as_ref().filter(|f| f.spawn == m.spawn).and_then(|f| f.episodes.last()).cloned();
            // A turn can end and the next prompt begin between polls. Consume
            // the bounded final-event tail as well as the latest snapshot.
            if let Some(feed) = read.feed.as_ref().filter(|f| f.spawn == m.spawn) {
                for ep in &feed.episodes {
                    let receipt = format!("combat:{key}:{}", ep.id);
                    retained.insert(receipt.clone());
                    if let Some((biome, effort)) = context.get(&key)
                        && let Some(foe) = model::enemy(&self.enemies, biome, &format!("{key}:{}", ep.id), *effort)
                    {
                        let selected = self.selected.entry(receipt).or_insert_with(|| (biome.clone(), foe.id.clone(), ep.updated));
                        if selected.0 != *biome {
                            selected.0 = biome.clone();
                            selected.1 = foe.id.clone();
                        }
                        selected.2 = ep.updated;
                    }
                    if let Some(id) = self.model.completion(&key, ep, now) {
                        completions.push((key.clone(), id));
                    }
                }
            }
            if episode.is_none() && matches!(m.state.as_deref(), Some("working" | "blocked")) {
                // Existing live sessions predate episode hooks. Use their last
                // prompt as a stable identity, but never infer their outcome.
                let prompt = self.prompts.entry(key.clone()).or_default();
                if let Some(path) = state.messages_path(&m.terminal) {
                    let current = stamp(&path);
                    if prompt.stamp != current {
                        prompt.last = state
                            .read_items(&m.terminal)
                            .iter()
                            .rev()
                            .find(|i| i.spawn == m.spawn && i.kind == companion_state::ItemKind::You && i.queued != Some(true))
                            .map(|i| (i.id.clone(), i.ts));
                        prompt.stamp = current;
                    }
                }
                let (id, started) = prompt.last.clone().unwrap_or_else(|| (format!("legacy:{key}"), 0));
                episode = Some(Episode { id, started, updated: started, state: State::Working, cue: None });
            } else if episode.is_none() {
                // Let a legacy encounter dissolve instead of disappearing.
                episode = self.model.active.get(&key).map(|e| e.episode.clone());
            }
            if let Some(ep) = &episode {
                let receipt = format!("combat:{key}:{}", ep.id);
                retained.insert(receipt.clone());
                if let Some((biome, effort)) = context.get(&key)
                    && let Some(foe) = model::enemy(&self.enemies, biome, &format!("{key}:{}", ep.id), *effort)
                {
                    let selected = self.selected.entry(receipt).or_insert_with(|| (biome.clone(), foe.id.clone(), ep.updated));
                    if selected.0 != *biome {
                        selected.0 = biome.clone();
                        selected.1 = foe.id.clone();
                    }
                    selected.2 = ep.updated;
                }
            }
            if let Some(id) = self.model.sync(&key, episode, m.state.as_deref(), asking(&m.terminal), now) {
                completions.push((key, id));
            }
        }
        for (key, receipt) in &completions {
            if let Some((biome, enemy, at)) = self.selected.get(receipt) {
                let member = members.iter().find(|m| m.key() == *key);
                // A debug island's fights are for show: no defeat is recorded for them.
                if member.is_some_and(|m| super::debug_islands::is_debug(&m.project)) {
                    continue;
                }
                self.pending_kills.push(Defeat {
                    event: receipt.clone(),
                    instance: receipt.clone(),
                    biome: biome.clone(),
                    enemy: enemy.clone(),
                    occurred_at: *at,
                    actor: member.map(|m| m.character.clone()),
                    actor_label: member.map(|m| m.character.clone()),
                });
            }
        }
        self.selected.retain(|receipt, _| retained.contains(receipt));
        completions
    }
    /// Reserve shields before any ordinary effects (including mail) are drawn.
    pub fn budgets(&mut self, now: u64) -> HashMap<String, model::Budget> {
        self.defenses.retain(|key, (_, until)| *until > now && self.model.get(key, now).is_some_and(|e| e.state == State::Working));
        let mut counts: HashMap<String, u8> = HashMap::new();
        for (project, _) in self.defenses.values() {
            *counts.entry(project.clone()).or_default() += 1;
        }
        counts.into_iter().map(|(project, count)| (project, model::Budget::reserved(count))).collect()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        key: &str,
        project: &str,
        quest_effort: Option<u8>,
        has_badge: bool,
        biome: &str,
        foot: Pt,
        head: Pt,
        space: MotionSpace,
        budget: &mut model::Budget,
        root: &Path,
        images: &mut pixels::PixelImages,
        zoom: f64,
        origin: Pt,
        projection: companion_hub::satellite::Projection,
        now: u64,
        reduced: bool,
        window: &Window,
    ) -> Option<Drawing> {
        let encounter = self.model.get(key, now)?;
        let arena = space.arena;
        let id = format!("{}:{biome}", encounter.episode.id);
        // The foe is chosen once, when the encounter appears; after that it is only looked up.
        // Tier and creature selection stay out of the per-frame rendering path.
        let roster = self.enemies.get(biome);
        let known = |enemy_id: &str| roster.and_then(|list| list.iter().find(|e| e.id == enemy_id));
        let slot = self.slots.entry(key.to_string()).or_insert_with(|| Slot {
            id: String::new(),
            enemy_id: String::new(),
            foot,
            arena,
            placed: None,
            clock: model::choreography::Clock::default(),
            travel: 0.,
            checked: None,
        });
        if slot.id != id {
            slot.clock = model::choreography::Clock::default();
            let receipt = format!("combat:{key}:{}", encounter.episode.id);
            let selected = self
                .selected
                .get(&receipt)
                .and_then(|(_, id, _)| known(id))
                .or_else(|| model::enemy(&self.enemies, biome, &format!("{key}:{}", encounter.episode.id), quest_effort))?;
            if let Some(chosen) = self.selected.get_mut(&receipt) {
                chosen.0 = biome.into();
                chosen.1 = selected.id.clone();
            }
            slot.enemy_id = selected.id.clone();
            slot.placed = Some(model::place(selected, foot, arena));
        } else if slot.foot != foot || slot.arena != arena {
            slot.placed = known(&slot.enemy_id).map(|e| model::place(e, foot, arena));
        }
        if slot.id != id || slot.foot != foot || slot.arena != arena {
            slot.checked = None;
            slot.clock = model::choreography::Clock::default();
            slot.id = id;
            slot.foot = foot;
            slot.arena = arena;
        }
        let enemy = known(&slot.enemy_id)?;
        let placed = slot.placed;
        let facing = placed.map_or(1., |p| p.facing);
        // A change of foe or placement above also invalidates the facing.
        if slot.checked != Some(space) {
            let previous_travel = slot.travel;
            slot.travel = space.travel(facing);
            if slot.travel != previous_travel {
                slot.clock = model::choreography::Clock::default();
                self.defenses.remove(key);
            }
            slot.checked = Some(space);
        }
        let travel = if slot.travel >= 0.5 { slot.travel } else { 0. };
        if travel < 0.5 {
            slot.clock.counter = false;
            self.defenses.remove(key);
        }
        let error = encounter.episode.cue.as_ref().filter(|c| c.kind == "tool_error");
        let error_active = error.is_some_and(|c| now.saturating_sub(c.ts) < 1500);
        let running = encounter.state == State::Working && !reduced && zoom >= 0.45 && !error_active;
        let revision = encounter.changed.max(error.map_or(0, |c| c.ts));
        let (time, start_counter) = slot.clock.step(now, revision, running, encounter.seed());
        let profile = model::choreography::Profile::for_tier(enemy.tier);
        if start_counter && travel >= 0.5 {
            slot.clock.counter = if profile == model::choreography::Profile::Absorb {
                if budget.reserve_defense() {
                    self.defenses.insert(key.to_string(), (project.to_string(), now + 1700));
                    true
                } else {
                    false
                }
            } else {
                true
            };
        }
        if !running {
            self.defenses.remove(key);
        }
        let mut pose = model::pose(encounter, now, facing, reduced, zoom >= 0.45);
        if running && encounter.appeared.is_none_or(|at| now.saturating_sub(at) >= 800) {
            pose = model::choreography::exchange(profile, time, facing, travel, slot.clock.counter);
        }
        if running && slot.clock.counter && time != u64::MAX && (1750..3350).contains(&model::choreography::phrase(time).1) {
            if profile == model::choreography::Profile::Absorb {
                self.block_draws += 1;
            } else {
                self.rush_draws += 1;
            }
        }
        // Match ground-plane movement to the island projection.
        pose.actor.y *= projection.0;
        pose.enemy.y *= projection.0;
        let resting_foot = projection.project(foot, 0.);

        let placed = placed.map(|mut p| {
            let dy = p.foot.y * (projection.0 - 1.) + pose.enemy.y;
            let approach = if travel > 0. { (1. - travel) * 45. * facing } else { 0. };
            p.foot.x += pose.enemy.x - approach;
            p.rect.x += pose.enemy.x - approach;
            p.foot.y += dy;
            p.rect.y += dy;
            p
        });
        let head = Pt { x: head.x, y: head.y + foot.y * (projection.0 - 1.) };
        let foot = projection.project(foot, 0.);
        let facing = placed.map_or(1., |p| p.facing);

        // What is drawn behind the companion and in front of everybody in the clearing, as quads:
        // an encounter adds no elements of its own.
        let mut below: Vec<pixels::Quad> = vec![];
        let mut above: Vec<pixels::Quad> = vec![];
        self.drawn += 1;
        if placed.is_none() {
            self.crowded += 1;
        }
        if let Some(p) = placed
            && pose.opacity > 0.
        {
            self.foes += 1;
            self.hit_draws += usize::from(pose.hit);
            let (file, width, anchor) = enemy.sprite(pose.hit);
            if let Some(surface) = &enemy.immersion {
                let width = p.rect.w * 1.06;
                below.push(
                    images
                        .immersion_quad(
                            surface == "magma",
                            Pt { x: (p.rect.x - p.rect.w * 0.03) * zoom, y: (p.foot.y - pose.enemy.y - width * 0.105) * zoom },
                            width * zoom,
                            origin,
                            window,
                        )
                        .faded(pose.opacity),
                );
            } else {
                below.push(
                    images
                        .shadow_quad(
                            Pt { x: (p.foot.x - p.rect.w * 0.3) * zoom, y: (p.foot.y - pose.enemy.y - 2.) * zoom },
                            p.rect.w * 0.6 * zoom,
                            origin,
                            window,
                        )
                        .faded(pose.opacity),
                );
            }
            below.extend(
                images
                    .file_quad(
                        &root.join(file),
                        Pt { x: (p.foot.x - anchor[0] * p.scale) * zoom, y: (p.foot.y - anchor[1] * p.scale) * zoom },
                        width as f64 * p.scale * zoom,
                        origin,
                        window,
                    )
                    .map(|quad| quad.faded(pose.opacity)),
            );
        }
        for fx in &pose.effects {
            let Some(effect) = self.vfx.effects.get(fx.name) else { continue };
            let enemy_mid = placed.map(|p| Pt { x: p.foot.x, y: p.foot.y - p.rect.h * 0.55 });
            let actor_foot = Pt { x: foot.x + pose.actor.x, y: foot.y + pose.actor.y };
            let contact_y = ((foot.y - head.y) * 0.5).min(placed.map_or(16., |p| p.rect.h * 0.6));
            let contact =
                placed.map(|p| Pt { x: if facing > 0. { p.rect.x + 6. } else { p.rect.x + p.rect.w - 6. }, y: p.foot.y - contact_y });
            let at = match fx.at {
                FxAnchor::ActorFeet => actor_foot,
                FxAnchor::Rest => Pt { x: resting_foot.x, y: head.y + (foot.y - head.y) * 0.5 },
                FxAnchor::Guard => Pt { x: actor_foot.x + facing * 15. * travel, y: actor_foot.y - contact_y },
                FxAnchor::Contact => match contact {
                    Some(p) => p,
                    None => continue,
                },
                FxAnchor::Feet => foot,
                // The field already marks pending decisions. Keep other effects clear of its badges.
                FxAnchor::Head if has_badge && matches!(fx.name, "needs_user_input" | "blocked_lock") => continue,
                FxAnchor::Head => {
                    let clearance = if has_badge { 18_f64.max(12. / zoom) } else { 0. };
                    Pt { x: head.x, y: head.y - 5. - clearance }
                }
                FxAnchor::Enemy => match enemy_mid {
                    Some(p) => p,
                    None => continue,
                },
                FxAnchor::EnemyFeet => match placed {
                    Some(p) => p.foot,
                    None => continue,
                },
                FxAnchor::Between(t) => match contact {
                    Some(p) => Pt { x: foot.x + (p.x - foot.x) * t, y: head.y + 20. + (p.y - head.y - 20.) * t },
                    None => continue,
                },
            };
            if !(fx.name == "shield_block" && self.defenses.contains_key(key)) && !budget.take(fx.strong) {
                continue;
            }
            self.effects += 1;
            let scale = if matches!(fx.at, FxAnchor::Head) { 0.75 } else { 1. };
            let layer = if matches!(fx.at, FxAnchor::EnemyFeet | FxAnchor::Rest) { &mut below } else { &mut above };
            layer.extend(images.atlas_quad(
                &root.join(&effect.sheet),
                fx.duration.map_or_else(
                    || effect.frame(fx.elapsed, reduced),
                    |duration| ((fx.elapsed * effect.frame_count as u64 / duration.max(1)) as u32).min(effect.frame_count - 1),
                ),
                [effect.frame_count, 1],
                facing < 0. && fx.name == "arcane_bolt",
                Pt { x: (at.x - effect.anchor[0] * scale) * zoom, y: (at.y - effect.anchor[1] * scale) * zoom },
                effect.frame_size[0] as f64 * scale * zoom,
                origin,
                window,
            ));
        }
        Some(Drawing {
            below,
            above,
            offset: pose.actor,
            frame: pose.frame,
            facing: placed.map(|p| if p.facing > 0. { "right" } else { "left" }),
        })
    }
}

impl HubView {
    pub(crate) fn progress_error(&self) -> Option<String> {
        self.combat.progress_error.clone()
    }
    pub(super) fn refresh_combat(&mut self) {
        if !self.spires.connected {
            return;
        }
        let now = epoch_ms() as u64;
        let context = self
            .members
            .iter()
            .map(|m| (m.key(), (self.biome_of(&m.project).id.clone(), self.quest_efforts.get(&m.key()).copied())))
            .collect();
        let completions = self.combat.refresh(&self.state, &self.members, |terminal| self.reports.asking(terminal), &context, now);
        self.combat.progress_error = None;
        self.combat.pending_kills.retain(|kill| match companion_state::metaprogression::record_defeat(&self.app_home, kill) {
            Ok(_) => false,
            Err(error) => {
                self.combat.progress_error = Some(error);
                true
            }
        });
        self.spires.sync_activity(&self.members, &self.combat.model);
        for (key, id) in completions {
            if let Some(member) = self.members.iter().find(|m| m.key() == key) {
                self.spires.model.success(&member.project, &id, now);
            }
        }
    }
}
