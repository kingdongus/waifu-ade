//! Display only provider-reported remaining resources; never guess a refill.
use crate::Vitals;

#[derive(Debug, PartialEq)]
pub struct Resources {
    pub health: Option<f64>,
    pub mana: Option<f64>,
    pub stale: bool,
}

impl Resources {
    pub fn read(record: Option<&Vitals>, now: u64) -> Self {
        let Some(v) = record else { return Self { health: None, mana: None, stale: true } };
        let valid = |n: f64| n.is_finite() && (0.0..=100.0).contains(&n);
        Self {
            health: v.health.as_ref().filter(|h| valid(h.remaining) && h.resets_at.is_none_or(|r| r > now)).map(|h| h.remaining),
            mana: v.mana.as_ref().filter(|m| valid(m.remaining)).map(|m| m.remaining),
            stale: now.saturating_sub(v.ts) > 30 * 60 * 1000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Health, Mana};

    #[test]
    fn exhausted_resources_are_zero_and_expired_allowance_is_unknown() {
        let v = Vitals {
            spawn: "s1".into(),
            ts: 1000,
            health: Some(Health { remaining: 0., window_minutes: 300., resets_at: Some(2000) }),
            mana: Some(Mana { remaining: 0., capacity: Some(100_000.), used: Some(100_000.) }),
        };
        assert_eq!(Resources::read(Some(&v), 1500), Resources { health: Some(0.), mana: Some(0.), stale: false });
        assert_eq!(Resources::read(Some(&v), 2000).health, None);
        assert!(Resources::read(Some(&v), 2_000_000).stale);
        assert_eq!(Resources::read(None, 1500), Resources { health: None, mana: None, stale: true });
    }

    #[test]
    fn invalid_values_are_not_drawn_as_negative_or_overflowing_bars() {
        for n in [-1., 101., f64::NAN, f64::INFINITY] {
            let v = Vitals {
                spawn: "s1".into(),
                ts: 1000,
                health: Some(Health { remaining: n, window_minutes: 300., resets_at: None }),
                mana: Some(Mana { remaining: n, capacity: None, used: None }),
            };
            assert_eq!(Resources::read(Some(&v), 1500), Resources { health: None, mana: None, stale: false });
        }
    }
}
