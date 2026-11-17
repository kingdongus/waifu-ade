//! A finished quest's rewards flying to the leaderboard: one coin per level of payoff and one skull per
//! level of effort leave the companion who did it, one after another, and arc to the leaderboard's
//! button, where they glow on arrival. The same shape as mail.rs's letters (eased flight, an arc that
//! grows with the distance, glows at the end); reduced motion shows them only at the leaderboard.
//!
//! Times are milliseconds; positions are the Hub view's pixels, except the companion's place, which is
//! a world point turned into pixels each frame (the camera may move during a flight).

use crate::js::hash_seed;
use crate::world::Pt;
use std::collections::{HashSet, VecDeque};

/// Between two tokens of one delivery leaving.
pub const GAP: f64 = 110.0;
/// A token's flight, depending on the token.
pub const FLIGHT_MIN: f64 = 900.0;
pub const FLIGHT_MAX: f64 = 1300.0;
/// How long the leaderboard glows after a token lands.
pub const GLOW: f64 = 420.0;
/// Deliveries at most in the air or waiting (a burst of completions must not flood the view).
pub const LIMIT: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Coin,
    Skull,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Delivery {
    /// The companion's session key (`terminal:spawn`), to follow its sprite.
    pub key: String,
    /// Where it stood when the quest was done, for a companion gone from the field meanwhile.
    pub fallback: Pt,
    pub at: f64,
    pub tokens: Vec<Token>,
    seed: u32,
}

impl Delivery {
    fn flight(&self, i: usize) -> f64 {
        let h = (self.seed ^ (i as u32).wrapping_mul(0x9e37_79b9)).wrapping_mul(2654435761);
        FLIGHT_MIN + (FLIGHT_MAX - FLIGHT_MIN) * (h as f64 / 4294967296.0)
    }
    fn end(&self) -> f64 {
        self.at + GAP * self.tokens.len().saturating_sub(1) as f64 + FLIGHT_MAX + GLOW
    }
}

#[derive(Debug, Default)]
pub struct Rewards {
    pub deliveries: Vec<Delivery>,
    seen: HashSet<String>,
    receipts: VecDeque<String>,
}

/// One token in this frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Flying {
    pub token: Token,
    pub x: f64,
    pub y: f64,
    pub opacity: f64,
}

#[derive(Debug, Default, PartialEq)]
pub struct Frame {
    pub tokens: Vec<Flying>,
    /// 0–1: how brightly the leaderboard glows (the freshest landing).
    pub glow: f64,
}

impl Rewards {
    pub fn deliver_once(&mut self, id: &str, key: &str, from: Pt, coins: u8, skulls: u8, now: f64) {
        if !self.seen.insert(id.into()) {
            return;
        }
        self.receipts.push_back(id.into());
        while self.receipts.len() > 4096 {
            if let Some(old) = self.receipts.pop_front() {
                self.seen.remove(&old);
            }
        }
        self.deliver(key, from, coins, skulls, now);
    }
    /// A quest done by the session `key`, standing at `from` (world): `coins` and `skulls` tokens, mixed.
    /// A quest with neither sends nothing.
    pub fn deliver(&mut self, key: &str, from: Pt, coins: u8, skulls: u8, now: f64) {
        if coins == 0 && skulls == 0 {
            return;
        }
        let mut tokens = vec![];
        for i in 0..coins.max(skulls) {
            if i < coins {
                tokens.push(Token::Coin);
            }
            if i < skulls {
                tokens.push(Token::Skull);
            }
        }
        // A second quest by the same companion waits for the first to leave.
        let at = self.deliveries.iter().filter(|d| d.key == key).map(|d| d.at + GAP * d.tokens.len() as f64).fold(now, f64::max);
        if self.deliveries.len() >= LIMIT {
            self.deliveries.remove(0);
        }
        self.deliveries.push(Delivery { key: key.into(), fallback: from, at, tokens, seed: hash_seed(&format!("{key}:{at}")) });
    }

    pub fn is_live(&self, now: f64) -> bool {
        self.deliveries.iter().any(|d| now < d.end())
    }

    /// Drops what has landed and stopped glowing.
    pub fn advance(&mut self, now: f64) {
        self.deliveries.retain(|d| now < d.end());
    }

    /// Where the tokens are: `anchor` gives a session's world point if it is on the field, `to_view`
    /// turns world points into the view's pixels, `target` is the leaderboard button's centre.
    pub fn frame(&self, anchor: &dyn Fn(&str) -> Option<Pt>, to_view: &dyn Fn(Pt) -> Pt, target: Pt, now: f64, reduced: bool) -> Frame {
        let mut f = Frame::default();
        for d in &self.deliveries {
            let from = to_view(anchor(&d.key).unwrap_or(d.fallback));
            let (dx, dy) = (target.x - from.x, target.y - from.y);
            let arc = (dx.hypot(dy) * 0.35).clamp(60.0, 220.0);
            for (i, &token) in d.tokens.iter().enumerate() {
                let (age, flight) = (now - d.at - GAP * i as f64, d.flight(i));
                if age < 0.0 {
                    continue;
                }
                if age >= flight {
                    f.glow = f.glow.max((1.0 - (age - flight) / GLOW).clamp(0.0, 1.0));
                    continue;
                }
                let p = age / flight;
                if reduced {
                    f.tokens.push(Flying { token, x: target.x, y: target.y, opacity: 1.0 - p });
                    continue;
                }
                let t = p * p * (3.0 - 2.0 * p);
                // Tokens of one delivery fan out a little sideways, then meet at the button.
                let fan = (i as f64 % 3.0 - 1.0) * 14.0 * (std::f64::consts::PI * t).sin();
                f.tokens.push(Flying {
                    token,
                    x: from.x + dx * t + fan,
                    y: from.y + dy * t - 4.0 * arc * t * (1.0 - t),
                    opacity: (p / 0.08).min(1.0),
                });
            }
        }
        f
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOME: Pt = Pt { x: 0.0, y: 0.0 };
    const BOARD: Pt = Pt { x: 1000.0, y: 500.0 };

    fn same(p: Pt) -> Pt {
        p
    }

    #[test]
    fn counts_follow_the_quest_and_tokens_leave_in_turn() {
        let mut r = Rewards::default();
        r.deliver("t1:s1", HOME, 2, 3, 0.0);
        let d = &r.deliveries[0];
        assert_eq!(d.tokens.iter().filter(|t| **t == Token::Coin).count(), 2);
        assert_eq!(d.tokens.iter().filter(|t| **t == Token::Skull).count(), 3);
        let none = |_: &str| None;
        assert_eq!(r.frame(&none, &same, BOARD, 50.0, false).tokens.len(), 1, "one token in the air at first");
        assert_eq!(r.frame(&none, &same, BOARD, GAP * 4.0 + 50.0, false).tokens.len(), 5, "then all five");
        r.deliver("t2:s2", HOME, 0, 0, 0.0);
        assert_eq!(r.deliveries.len(), 1, "a quest without coins or skulls sends nothing");
    }

    #[test]
    fn tokens_start_at_the_companion_arc_up_and_land_on_the_button() {
        let mut r = Rewards::default();
        r.deliver("t1:s1", Pt { x: -5.0, y: -5.0 }, 1, 0, 0.0);
        let at = |k: &str| (k == "t1:s1").then_some(HOME);
        let first = r.frame(&at, &same, BOARD, 1.0, false).tokens[0];
        assert!(first.x.abs() < 1.0 && first.y.abs() < 1.0, "it follows the sprite, not the fallback: {first:?}");
        let flight = r.deliveries[0].flight(0);
        let mid = r.frame(&at, &same, BOARD, flight / 2.0, false).tokens[0];
        assert!(mid.y < 250.0, "half way it is above the straight line: {mid:?}");
        let landed = r.frame(&at, &same, BOARD, flight + 10.0, false);
        assert!(landed.tokens.is_empty() && landed.glow > 0.9, "landed: the button glows");
        assert!(r.is_live(flight + 10.0));
        r.advance(FLIGHT_MAX + GLOW + 1.0);
        assert!(r.deliveries.is_empty() && !r.is_live(FLIGHT_MAX + GLOW + 1.0));
    }

    #[test]
    fn a_companion_gone_from_the_field_still_delivers_and_reduced_motion_stays_put() {
        let mut r = Rewards::default();
        r.deliver("t9:s9", Pt { x: 300.0, y: 100.0 }, 1, 1, 0.0);
        let gone = |_: &str| None;
        assert_eq!(r.frame(&gone, &same, BOARD, 1.0, false).tokens[0].x.round(), 300.0);
        let calm = r.frame(&gone, &same, BOARD, 500.0, true);
        assert!(calm.tokens.iter().all(|t| t.x == BOARD.x && t.y == BOARD.y));
    }

    #[test]
    fn a_companions_second_quest_waits_and_bursts_are_capped() {
        let mut r = Rewards::default();
        r.deliver("t1:s1", HOME, 1, 1, 0.0);
        r.deliver("t1:s1", HOME, 1, 0, 0.0);
        assert_eq!(r.deliveries[1].at, 2.0 * GAP);
        for i in 0..20 {
            r.deliver(&format!("t{i}:s"), HOME, 1, 0, 0.0);
        }
        assert_eq!(r.deliveries.len(), LIMIT);
    }
}
