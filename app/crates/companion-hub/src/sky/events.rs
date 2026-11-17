//! Persisted, exclusive exceptional skies. Time advances only with the shared world.
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Moon,
    Silver,
    Aurora,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Active {
    pub kind: Kind,
    pub elapsed: f64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Events {
    pub active: Option<Active>,
    pub world_seconds: f64,
    pub next_eligible: f64,
    pub ordinary_cycles: u32,
    pub rng: u64,
    pub last_event: Option<Kind>,
    pub attempted_cycle: bool,
    pub previous_phase: f64,
    pub attempts: u64,
}
impl Default for Events {
    fn default() -> Self {
        Self {
            active: None,
            world_seconds: 0.,
            next_eligible: 0.,
            ordinary_cycles: 2,
            rng: 0x8a72c903fd651be1,
            last_event: None,
            attempted_cycle: false,
            previous_phase: 0.,
            attempts: 0,
        }
    }
}
impl Events {
    pub fn advance(&mut self, dt: f64, phase: f64, minutes: u32, night: bool, running: bool) -> bool {
        if !running || !dt.is_finite() || !(0. ..0.25).contains(&dt) {
            return false;
        }
        self.world_seconds += dt;
        let mut changed = false;
        if phase < self.previous_phase {
            self.attempted_cycle = false;
            if self.active.is_none() {
                self.ordinary_cycles = self.ordinary_cycles.saturating_add(1);
            }
        }
        self.previous_phase = phase;
        if let Some(event) = &mut self.active {
            event.elapsed += dt;
            if event.elapsed >= 180. {
                self.active = None;
                self.ordinary_cycles = 0;
                self.next_eligible = self.world_seconds + minutes.clamp(3, 60) as f64 * 120.;
                changed = true;
            }
        }
        // One roll on entry to the clearing window; navigation and frame rate cannot reroll it.
        if (59. / 90. ..74. / 90.).contains(&phase) && !self.attempted_cycle {
            self.attempted_cycle = true;
            changed = true;
            if self.active.is_none() && self.ordinary_cycles >= 2 && self.world_seconds >= self.next_eligible {
                self.attempts += 1;
                let roll = self.random();
                if roll % 100 < 20 {
                    let choices: Vec<_> = [Kind::Moon, Kind::Silver, Kind::Aurora]
                        .into_iter()
                        .filter(|k| (night || *k == Kind::Silver) && Some(*k) != self.last_event)
                        .collect();
                    let kind = if choices.is_empty() { Kind::Silver } else { choices[self.random() as usize % choices.len()] };
                    self.active = Some(Active { kind, elapsed: 0. });
                    self.last_event = Some(kind);
                    self.ordinary_cycles = 0;
                }
            }
        }
        changed
    }
    fn random(&mut self) -> u64 {
        self.rng = self.rng.wrapping_add(0x9e3779b97f4a7c15);
        let mut z = self.rng;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
        z ^ (z >> 31)
    }
    pub fn sample(&self) -> Option<(Kind, f64, f64)> {
        self.active.map(|e| {
            let t = e.elapsed.clamp(0., 180.) / 2.;
            (e.kind, t, super::envelope(t, [12., 34., 64., 86.]))
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn persistence_single_attempt_and_pause() {
        let mut e = Events::default();
        for _ in 0..100 {
            e.advance(0.1, 0.7, 12, true, true);
        }
        assert_eq!(e.attempts, 1);
        let saved = serde_json::to_string(&e).unwrap();
        let mut restored: Events = serde_json::from_str(&saved).unwrap();
        restored.advance(0.1, 0.7, 12, true, false);
        restored.advance(5., 0.7, 12, true, true);
        assert_eq!(saved, serde_json::to_string(&restored).unwrap());
        restored.advance(0.1, 0.7, 12, true, true);
        assert_eq!(restored.attempts, 1);
    }
    #[test]
    fn event_finishes_without_backlog_and_requires_ordinary_cycles() {
        let mut e = Events { active: Some(Active { kind: Kind::Moon, elapsed: 179.95 }), ..Default::default() };
        e.advance(0.1, 0.5, 3, true, true);
        assert!(e.active.is_none());
        assert_eq!(e.ordinary_cycles, 0);
        assert!(e.next_eligible >= 360.);
        e.advance(0.1, 0.7, 3, true, true);
        assert_eq!(e.attempts, 0);
    }
    #[test]
    fn daylight_only_selects_silver_and_frame_rates_agree() {
        for seed in 0..100 {
            let mut e = Events { rng: seed, ..Default::default() };
            e.advance(0.1, 0.7, 3, false, true);
            assert!(e.active.is_none_or(|a| a.kind == Kind::Silver));
        }
        let mut outcomes = vec![];
        for fps in [30., 60., 144.] {
            let mut e = Events::default();
            for n in 0..(fps * 1800.) as usize {
                e.advance(1. / fps, (n as f64 / fps / 180.).fract(), 3, true, true);
            }
            outcomes.push((e.attempts, e.last_event, e.rng));
        }
        assert!(outcomes.iter().all(|x| *x == outcomes[0]));
    }
}
