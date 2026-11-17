//! Terrain-owned exclusions. No damage or new gameplay state: this is the
//! shared support-disk and bounded route search for water and molten slots.
use crate::{identity, swamp, world::Pt};
pub use swamp::ACTOR_CLEARANCE;

/// Reserve the widest pose for the entire walk cycle, not only today's facing.
/// Keep the existing floor for ordinary cast members; large creatures require
/// their own support disk rather than widening every biome's paths globally.
pub fn actor_clearance(character: &str, bounds: &crate::scene::WalkBounds) -> f64 {
    bounds.get(character).into_iter().flat_map(|frames| frames.values()).map(|b| b[2] / 2. + 4.).fold(ACTOR_CLEARANCE, f64::max)
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Swamp(swamp::Field),
    Molten(identity::Field),
}
impl Field {
    pub fn of(biome: &str, seed: u32) -> Option<Self> {
        match biome {
            "poison_swamp" => Some(Self::Swamp(swamp::Field::new(seed))),
            "volcano" => Some(Self::Molten(identity::Field::new(identity::Kind::Volcano, seed))),
            _ => None,
        }
    }
    pub fn clear(self, p: Pt, radius: f64) -> bool {
        match self {
            Self::Swamp(f) => f.dry(p, radius),
            Self::Molten(f) => f.molten_distance(p) >= radius + 2.,
        }
    }
    pub fn route(self, a: Pt, b: Pt, radius: f64) -> bool {
        let steps = ((a.x - b.x).hypot(a.y - b.y) / 4.).ceil().max(1.) as usize;
        (0..=steps).all(|i| {
            self.clear(Pt { x: a.x + (b.x - a.x) * i as f64 / steps as f64, y: a.y + (b.y - a.y) * i as f64 / steps as f64 }, radius)
        })
    }
    pub fn waypoint(self, from: Pt, goal: Pt, center: Pt, radius: f64, clearance: f64) -> Option<Pt> {
        let safe = |p: Pt| (p.x - center.x).hypot(p.y - center.y) <= radius - clearance && self.clear(p, clearance);
        if safe(goal) && self.route(from, goal, clearance) {
            return Some(goal);
        }
        let step = (radius * 2. / 80.).max(12.);
        let n = (radius * 2. / step).ceil() as usize + 1;
        let at = |i: usize| Pt { x: center.x - radius + (i % n) as f64 * step, y: center.y - radius + (i / n) as f64 * step };
        let mut previous = vec![usize::MAX; n * n];
        let mut queue = std::collections::VecDeque::new();
        for (i, prev) in previous.iter_mut().enumerate() {
            let p = at(i);
            if (p.x - from.x).hypot(p.y - from.y) < step * 1.5 && safe(p) && self.route(from, p, clearance) {
                *prev = i;
                queue.push_back(i);
            }
        }
        let mut best = None;
        let mut score = f64::INFINITY;
        while let Some(i) = queue.pop_front() {
            let p = at(i);
            let d = (p.x - goal.x).hypot(p.y - goal.y);
            if d < score {
                score = d;
                best = Some(i);
            }
            if d < step && safe(goal) && self.route(p, goal, clearance) {
                best = Some(i);
                break;
            }
            for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (-1, 1), (1, -1), (1, 1)] {
                let (x, y) = (i as i32 % n as i32 + dx, i as i32 / n as i32 + dy);
                if x < 0 || y < 0 || x >= n as i32 || y >= n as i32 {
                    continue;
                }
                let j = y as usize * n + x as usize;
                if previous[j] != usize::MAX || !safe(at(j)) || !self.route(p, at(j), clearance) {
                    continue;
                }
                previous[j] = i;
                queue.push_back(j);
            }
        }
        let mut i = best?;
        while previous[i] != i {
            if self.route(from, at(i), clearance) {
                break;
            }
            i = previous[i];
        }
        ((at(i).x - from.x).hypot(at(i).y - from.y) > 1.).then(|| at(i))
    }
}
