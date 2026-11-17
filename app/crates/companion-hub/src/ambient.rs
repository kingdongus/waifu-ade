//! Cosmetic island inhabitants. No agent, quest, reward or harness state is stored here.
//! Local clocks pause offscreen; deterministic homes survive camera changes and renderer rebuilds.
use crate::{
    js::{Rng, hash_seed},
    world::Pt,
};
use serde::Deserialize;
use std::collections::BTreeMap;

mod habitat;
pub use habitat::{Habitat, Rect, Spot};
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Behaviour {
    Wanderer,
    Percher,
    Drifter,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Animation {
    pub row: u32,
    pub frame_count: u32,
    pub frame_duration_ms: u32,
    #[serde(rename = "loop")]
    pub looping: bool,
}
#[derive(Debug, Deserialize)]
pub struct Species {
    pub id: String,
    pub biome: String,
    pub size: u32,
    pub behaviour: Behaviour,
    pub anchor: [f64; 2],
    pub preferred: Vec<String>,
    pub max_instances: usize,
    pub sheet: String,
    pub animations: BTreeMap<String, Animation>,
}
impl Species {
    pub fn airborne(&self) -> bool {
        self.behaviour != Behaviour::Wanderer
    }
    pub fn visible(&self, zoom: f64) -> bool {
        zoom >= if self.airborne() { 0.55 } else { 0.3 }
    }
    pub fn frame(&self, state: State, elapsed: f64, still: bool) -> u32 {
        let a = &self.animations[if still { "idle" } else { state.name() }];
        let n = if still { 0 } else { (elapsed * 1000. / a.frame_duration_ms as f64) as u32 };
        a.row * 4 + if a.looping { n % a.frame_count } else { n.min(a.frame_count - 1) }
    }
    pub fn top_left(&self, at: Pt, left: bool) -> Pt {
        Pt { x: at.x - if left { self.size as f64 - self.anchor[0] } else { self.anchor[0] }, y: at.y - self.anchor[1] }
    }
}
#[derive(Debug, Deserialize)]
pub struct Catalogue {
    pub creatures: Vec<Species>,
}
impl Catalogue {
    pub fn bundled() -> Self {
        serde_json::from_str(include_str!("../../../assets/ambient/manifest.json")).expect("bundled ambient life")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Idle,
    Move,
    Signature,
}
impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Move => "move",
            Self::Signature => "signature",
        }
    }
}

#[derive(Clone)]
pub struct Critter {
    pub id: String,
    pub species: usize,
    pub at: Pt,
    pub home: Pt,
    pub state: State,
    pub elapsed: f64,
    pub left: bool,
    target: Pt,
    move_from: Pt,
    duration: f64,
    rng: Rng,
    speed: f64,
    phase: f64,
}
impl Critter {
    pub fn frame(&self, species: &Species, still: bool) -> u32 {
        species.frame(self.state, self.elapsed + if self.state == State::Signature { 0. } else { self.phase }, still)
    }
    fn rest(&mut self, species: &Species) {
        self.state = State::Idle;
        self.elapsed = 0.;
        self.duration = if species.behaviour == Behaviour::Percher { 8. + self.rng.next() * 16. } else { 3. + self.rng.next() * 5. };
    }
    fn destination(&mut self, species: &Species, habitat: &Habitat) -> Option<Pt> {
        if species.behaviour == Behaviour::Percher {
            let candidates: Vec<_> = habitat
                .spots
                .iter()
                .filter(|p| {
                    p.tags.iter().any(|s| s == "perch")
                        && distance(self.at, p.at) >= 8.
                        && distance(self.at, p.at) <= 36.
                        && distance(self.home, p.at) <= 36.
                        && habitat.route(self.at, p.at, species)
                })
                .collect();
            return (!candidates.is_empty()).then(|| candidates[(self.rng.next() * candidates.len() as f64) as usize].at);
        }
        for _ in 0..16 {
            let angle = self.rng.next() * std::f64::consts::TAU;
            let d = 8. + self.rng.next() * if species.behaviour == Behaviour::Drifter { 16. } else { 28. };
            let at = Pt { x: self.at.x + angle.cos() * d, y: self.at.y + angle.sin() * d * 0.65 };
            let radius = if species.behaviour == Behaviour::Drifter { 24. } else { 40. };
            if distance(self.home, at) <= radius && habitat.route(self.at, at, species) {
                return Some(at);
            }
        }
        None
    }
    fn step(&mut self, dt: f64, species: &Species, habitat: &Habitat, may_move: bool) {
        self.elapsed += dt;
        if self.state == State::Move {
            if species.behaviour == Behaviour::Drifter {
                // A gentle ease in/out around the hover home, distinct from ground walking.
                let duration = distance(self.move_from, self.target) / self.speed;
                let t = (self.elapsed / duration.max(0.1)).min(1.);
                let ease = t * t * (3. - 2. * t);
                let next = Pt {
                    x: self.move_from.x + (self.target.x - self.move_from.x) * ease,
                    y: self.move_from.y + (self.target.y - self.move_from.y) * ease,
                };
                if habitat.safe(next, species) {
                    self.left = self.target.x < self.move_from.x;
                    self.at = next;
                } else {
                    self.rest(species);
                }
                if t >= 1. {
                    self.rest(species);
                }
                return;
            }
            let d = distance(self.at, self.target);
            let step = (self.speed * dt).min(d);
            if d > 0.001 {
                let next =
                    Pt { x: self.at.x + (self.target.x - self.at.x) * step / d, y: self.at.y + (self.target.y - self.at.y) * step / d };
                if !habitat.safe(next, species) {
                    self.rest(species);
                    return;
                }
                self.left = self.target.x < self.at.x;
                self.at = next;
            }
            if step >= d {
                self.rest(species);
            }
        } else if self.elapsed >= self.duration {
            if self.state == State::Signature {
                if species.behaviour == Behaviour::Percher && may_move && distance(self.at, self.target) >= 8. {
                    self.state = State::Move;
                    self.elapsed = 0.;
                } else {
                    self.rest(species);
                }
            } else if self.rng.next() < 0.18 {
                self.target = self.at;
                self.state = State::Signature;
                self.elapsed = 0.;
                self.duration = species.animations["signature"].frame_duration_ms as f64 * 4. / 1000.;
            } else if may_move {
                if let Some(target) = self.destination(species, habitat) {
                    self.target = target;
                    self.move_from = self.at;
                    self.state = if species.behaviour == Behaviour::Percher { State::Signature } else { State::Move };
                    self.elapsed = 0.;
                    self.duration = species.animations["signature"].frame_duration_ms as f64 * 4. / 1000.;
                } else {
                    self.rest(species);
                }
            } else {
                self.rest(species);
            }
        }
    }
}

fn distance(a: Pt, b: Pt) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

pub struct Colony {
    pub habitat: Habitat,
    pub critters: Vec<Critter>,
    /// Diagnostics only, counts translated steps (not earned work).
    pub moves: u64,
}
impl Colony {
    pub fn new(id: &str, biome: &str, habitat: Habitat, catalogue: &Catalogue) -> Self {
        let mut critters: Vec<Critter> = Vec::new();
        let mut defs: Vec<_> = catalogue.creatures.iter().enumerate().filter(|(_, s)| s.biome == biome).collect();
        // Give each species one place before considering any second instance.
        let extras: Vec<_> = defs.iter().copied().filter(|(_, s)| s.max_instances > 1).collect();
        if habitat.area() > 0. {
            defs.extend(extras);
        }
        let budget = if habitat.area() > 300_000. { 4 } else { 3 };
        for (species, s) in defs.into_iter().take(budget) {
            let ordinal = critters.iter().filter(|c| c.species == species).count();
            let id = format!("ambient-v1:{id}:{}:{ordinal}", s.id);
            let mut rng = Rng::new(hash_seed(&id));
            let Some(at) = habitat.spawn(s, &mut rng, &critters.iter().map(|c| c.home).collect::<Vec<_>>()) else { continue };
            let mut critter = Critter {
                phase: Rng::new(hash_seed(&format!("{id}:phase"))).next() * 7.,
                id,
                species,
                at,
                home: at,
                state: State::Idle,
                elapsed: 0.,
                left: rng.next() < 0.5,
                target: at,
                move_from: at,
                duration: 0.,
                speed: if s.behaviour == Behaviour::Drifter { 4. } else { 5. + rng.next() * 9. },
                rng,
            };
            critter.rest(s);
            critters.push(critter);
        }
        Self { habitat, critters, moves: 0 }
    }
    /// Re-composition preserves existing locals wherever still safe. Activity and camera never reseed them.
    pub fn preserve(&mut self, old: &Self, catalogue: &Catalogue) {
        for c in &mut self.critters {
            let Some(previous) = old.critters.iter().find(|p| p.id == c.id && p.species == c.species) else { continue };
            if self.habitat.safe(previous.at, &catalogue.creatures[c.species])
                && self.habitat.safe(previous.home, &catalogue.creatures[c.species])
            {
                *c = previous.clone();
                let s = &catalogue.creatures[c.species];
                if c.state == State::Move && !self.habitat.route(c.at, c.target, s) {
                    c.rest(s);
                }
            }
        }
    }
    /// Threats are visual clearance rectangles supplied by the renderer, never operational events.
    /// Offscreen and reduced-motion clocks stop instead of catching up on return.
    pub fn step(&mut self, dt: f64, catalogue: &Catalogue, visible: bool, reduced: bool, zoom: f64, threats: &[Rect]) -> bool {
        if !visible || reduced || zoom < 0.3 {
            return false;
        }
        let dt = dt.clamp(0., 0.1);
        let mut moving = self.critters.iter().filter(|c| c.state == State::Move).count();
        let mut changed = false;
        for c in &mut self.critters {
            let s = &catalogue.creatures[c.species];
            if !s.visible(zoom) || threats.iter().any(|r| r.near(c.at, 48.)) {
                continue;
            }
            // Distant grounded animals stay static; flying ones disappear first.
            if zoom < 0.55 {
                continue;
            }
            let before = (c.at, c.frame(s, false), c.left);
            let was_moving = c.state == State::Move;
            c.step(dt, s, &self.habitat, moving < 2);
            if c.state == State::Move && !was_moving {
                moving += 1;
            }
            if c.state != State::Move && was_moving {
                moving = moving.saturating_sub(1);
            }
            if c.at != before.0 {
                self.moves += 1;
            }
            changed |= before != (c.at, c.frame(s, false), c.left);
        }
        changed
    }
}
