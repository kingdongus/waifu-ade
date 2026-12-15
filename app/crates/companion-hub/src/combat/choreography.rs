//! Ambient exchanges: no damage, progress, or tool-throughput inputs.
use super::{Anchor, Fx, Pose};
use crate::world::Pt;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Recoil,
    Absorb,
}
impl Profile {
    pub fn for_tier(tier: u8) -> Self {
        if tier >= 4 { Self::Absorb } else { Self::Recoil }
    }
}

/// The inputs to a fighter's movement check. A stationary fighter can reuse it
/// until the pose, clearing or terrain underfoot changes.
#[derive(Clone, Copy, PartialEq)]
pub struct MotionSpace {
    pub position: Pt,
    pub bounds: [f64; 4],
    pub arena: f64,
    /// The obstacle field, feet in its coordinates and the actor's support radius.
    pub terrain: Option<(crate::obstacles::Field, Pt, f64)>,
}

impl MotionSpace {
    fn fits(&self, offset: Pt) -> bool {
        let x = self.position.x + offset.x;
        let y = self.position.y + offset.y;
        let fitted = crate::scene::Walker::fit_bounds(self.bounds, self.arena, self.arena, x, y);
        if (fitted.x - x).abs() > 0.1 || (fitted.y - y).abs() > 0.1 {
            return false;
        }
        self.terrain
            .is_none_or(|(field, start, clearance)| field.route(start, Pt { x: start.x + offset.x, y: start.y + offset.y }, clearance))
    }

    /// Admit the entire swept rectangle, including diagonal dodge and recoil.
    pub fn travel(&self, facing: f64) -> f64 {
        [1., 0.75, 0.5, 0.25]
            .into_iter()
            .find(|&scale| {
                (0..=14).all(|x| {
                    (0..=4).all(|y| self.fits(Pt { x: (-25. + x as f64 * 5.) * facing * scale, y: (-7. + y as f64 * 4.) * scale }))
                })
            })
            .unwrap_or(0.)
    }
}

/// A visible-time clock. Returning from hiding or interruption starts at rest,
/// rather than landing halfway through a strike or replaying missed effects.
#[derive(Default)]
pub struct Clock {
    last: Option<u64>,
    revision: u64,
    elapsed: u64,
    running: bool,
    pub counter: bool,
}
impl Clock {
    pub fn step(&mut self, now: u64, revision: u64, running: bool, seed: u32) -> (u64, bool) {
        let dt = self.last.map_or(0, |last| now.saturating_sub(last));
        let reset = self.last.is_none() || dt > 250 || revision != self.revision || running != self.running;
        let before = phrase(self.elapsed.saturating_sub(800 + seed as u64 % 900));
        if reset || !running {
            self.elapsed = 0;
            self.counter = false;
        } else {
            self.elapsed += dt;
        }
        self.last = Some(now);
        self.revision = revision;
        self.running = running;
        let delay = 800 + seed as u64 % 900;
        let time = self.elapsed.saturating_sub(delay);
        let (index, at) = phrase(time);
        let starts = running && !reset && self.elapsed >= delay && index != 1 && at >= 1750 && before.1 < 1750;
        if !(1750..3350).contains(&at) || index == 1 {
            self.counter = false;
        }
        (if self.elapsed < delay { u64::MAX } else { time }, starts)
    }
}
pub fn phrase(time: u64) -> (u8, u64) {
    let t = time % 12000;
    if t < 3400 {
        (0, t)
    } else if t < 7400 {
        (1, t - 3400)
    } else {
        (2, t - 7400)
    }
}
fn track(t: u64, points: &[(u64, f64)]) -> f64 {
    for pair in points.windows(2) {
        if t <= pair[1].0 {
            let u = (t.saturating_sub(pair[0].0) as f64 / (pair[1].0 - pair[0].0) as f64).clamp(0., 1.);
            return pair[0].1 + (pair[1].1 - pair[0].1) * u * u * (3. - 2. * u);
        }
    }
    points.last().map_or(0., |p| p.1)
}
fn cue(p: &mut Pose, t: u64, start: u64, duration: u64, name: &'static str, at: Anchor) {
    if (start..start + duration).contains(&t) {
        // Normalize the existing eight-frame sheet to the authored cue duration.
        p.effects.push(Fx { name, at, elapsed: t - start, strong: false, duration: Some(duration) });
    }
}
/// `travel` is an admitted movement scale; zero keeps a stationary ranged cue.
/// Contact points and movement share the same scale in the renderer.
pub fn exchange(profile: Profile, time: u64, facing: f64, travel: f64, counter: bool) -> Pose {
    let mut p = Pose { opacity: 1., ..Pose::default() };
    if time == u64::MAX {
        return p;
    }
    let (index, t) = phrase(time);
    let giant = profile == Profile::Absorb;
    p.actor.x = track(t, &[(0, 0.), (280, -7.), (430, -7.), (570, 45.), (660, 45.), (900, if giant { -9. } else { 5. }), (1480, 0.)]);
    p.actor.y = track(t, &[(0, 0.), (430, 0.), (570, -2.), (660, -2.), (900, 0.)]);
    p.frame = if t < 1480 { ((t / 130) % 4) as u32 } else { 0 };
    p.hit = (590..750).contains(&t);
    p.enemy.x = if giant {
        track(t, &[(0, 0.), (590, 0.), (680, 1.), (1080, 0.)])
    } else {
        track(t, &[(0, 0.), (590, 0.), (780, 15.), (1080, 15.), (1580, 0.)])
    };
    if !giant {
        p.enemy.y = track(t, &[(0, 0.), (590, 0.), (750, -7.), (1050, 0.)]);
    }
    if travel == 0. {
        cue(&mut p, t, 0, 430, "charge_glyph", Anchor::Feet);
        cue(&mut p, t, 430, 160, "arcane_bolt", Anchor::Between(t.saturating_sub(430) as f64 / 160.));
    } else {
        cue(&mut p, t, 480, 250, "melee_slash", Anchor::Contact);
    }
    cue(&mut p, t, 590, 250, "impact_spark", Anchor::Contact);
    cue(&mut p, t, if giant { 820 } else { 1150 }, 400, "dust_step", if giant { Anchor::ActorFeet } else { Anchor::EnemyFeet });
    if counter && index != 1 && (1750..3350).contains(&t) {
        let c = t - 1750;
        if giant {
            p.enemy.x = track(c, &[(0, 0.), (360, 5.), (480, 5.), (690, -38.), (790, -38.), (1070, -29.), (1600, 0.)]);
            p.actor.x = track(c, &[(0, 0.), (690, 0.), (790, -7.), (1050, -7.), (1600, 0.)]);
            p.frame = if (790..1600).contains(&c) { ((c / 160) % 4) as u32 } else { 1 };
            cue(&mut p, c, 440, 620, "shield_block", Anchor::Guard);
            cue(&mut p, c, 690, 220, "impact_spark", Anchor::Guard);
            cue(&mut p, c, 780, 340, "dust_step", Anchor::ActorFeet);
        } else {
            p.enemy.x = track(c, &[(0, 0.), (300, 7.), (380, 7.), (570, -59.), (760, -59.), (1400, 0.)]);
            p.enemy.y = track(c, &[(0, 0.), (380, 0.), (490, -5.), (660, 0.)]);
            p.actor.x = track(c, &[(0, 0.), (340, 0.), (510, -25.), (850, -25.), (1400, 0.)]);
            p.actor.y = track(c, &[(0, 0.), (340, 0.), (440, -5.), (590, 8.), (850, 8.), (1400, 0.)]);
            p.frame = if (340..1400).contains(&c) { ((c / 100) % 4) as u32 } else { 0 };
            cue(&mut p, c, 350, 360, "dodge_afterimage", Anchor::Rest);
            cue(&mut p, c, 580, 320, "dust_step", Anchor::ActorFeet);
        }
    }
    p.actor = Pt { x: p.actor.x * facing * travel, y: p.actor.y * travel };
    p.enemy = Pt { x: p.enemy.x * facing * travel, y: p.enemy.y * travel };
    p
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn movement_fits_the_whole_pose_in_the_direction_of_the_exchange() {
        let mut space = MotionSpace { position: Pt { x: 90., y: 90. }, bounds: [0., 0., 20., 20.], arena: 200., terrain: None };
        assert_eq!(space.travel(1.), 1.);
        space.position.x += 40.;
        assert!(space.travel(1.) < space.travel(-1.));
        let small = space.travel(1.);
        space.bounds[2] += 15.;
        assert!(space.travel(1.) < small);
    }

    #[test]
    fn every_roster_entry_uses_its_tier_profile() {
        let roster: crate::combat::Enemies = serde_json::from_str(include_str!("../../../../assets/combat/enemies.json")).unwrap();
        let mut counts = [0, 0];
        for enemy in roster.values().flatten() {
            let profile = Profile::for_tier(enemy.tier);
            assert_eq!(profile == Profile::Recoil, enemy.tier <= 3);
            counts[usize::from(profile == Profile::Absorb)] += 1;
        }
        assert_eq!(counts, [252, 168]);
    }
    #[test]
    fn weight_contact_defense_and_quiet_phrase() {
        let recoil = exchange(Profile::Recoil, 780, 1., 1., true);
        let absorb = exchange(Profile::Absorb, 780, 1., 1., true);
        assert_eq!(recoil.enemy.x, 15.);
        assert!(recoil.enemy.y < 0.);
        assert!(absorb.enemy.x <= 1.);
        let rush = exchange(Profile::Recoil, 1750 + 590, 1., 1., true);
        assert_eq!(rush.actor.x, -25.);
        assert_eq!(rush.actor.y, 8.);
        assert_eq!(rush.enemy.x, -59.);
        assert!(!rush.effects.iter().any(|fx| fx.name == "impact_spark"));
        let block = exchange(Profile::Absorb, 1750 + 700, 1., 1., true);
        assert!(block.effects.iter().any(|fx| fx.name == "shield_block"));
        assert!(block.effects.iter().any(|fx| fx.name == "impact_spark"));
        for t in 1750..3350 {
            let denied = exchange(Profile::Absorb, t, 1., 1., false);
            assert_eq!(denied.actor, Pt::default());
            assert_eq!(denied.enemy, Pt::default());
            let quiet = exchange(Profile::Absorb, 3400 + t, 1., 1., true);
            assert_eq!(quiet.actor, Pt::default());
            assert_eq!(quiet.enemy, Pt::default());
            assert!(quiet.effects.is_empty());
        }
    }
    #[test]
    fn mirrored_bounded_motion_and_no_drift_over_long_episodes() {
        for profile in [Profile::Recoil, Profile::Absorb] {
            for t in (0..12000).step_by(10) {
                let p = exchange(profile, t, 1., 1., true);
                let mirror = exchange(profile, t, -1., 1., true);
                assert_eq!(p.actor.x, -mirror.actor.x);
                assert_eq!(p.enemy.x, -mirror.enemy.x);
                assert!((-25. ..=45.).contains(&p.actor.x));
                assert!((-7. ..=8.).contains(&p.actor.y));
                assert!(p.effects.len() <= 3);
                let later = exchange(profile, t + 12000 * 10000, 1., 1., true);
                assert_eq!(p.actor, later.actor);
                assert_eq!(p.enemy, later.enemy);
            }
            for t in [3350, 7399, 11999] {
                let p = exchange(profile, t, 1., 1., true);
                assert_eq!(p.actor, Pt::default());
                assert_eq!(p.enemy, Pt::default());
            }
        }
    }
    #[test]
    fn interruption_visibility_and_reduced_motion_restart_neutrally() {
        let mut clock = Clock::default();
        let mut starts = 0;
        for now in (0..14000).step_by(10) {
            let (_, start) = clock.step(now, 0, true, 0);
            starts += usize::from(start);
        }
        assert_eq!(starts, 2);
        clock.counter = true;
        assert_eq!(clock.step(14000, 1, false, 0), (u64::MAX, false));
        assert!(!clock.counter);
        assert_eq!(clock.step(14010, 2, true, 0), (u64::MAX, false));
        assert_eq!(clock.step(20000, 2, true, 0), (u64::MAX, false));
        // Tool-error revision changes also cancel even without a state change.
        assert_eq!(clock.step(20010, 3, true, 0), (u64::MAX, false));
    }
    #[test]
    fn reserved_defense_cannot_be_spent_by_optional_effects() {
        let mut b = crate::combat::Budget::reserved(2);
        assert!(b.take(false));
        assert!(!b.reserve_defense());
        assert!(!b.take(false));
        assert!(b.take(true));
        assert!(!b.take(true));
    }
}
