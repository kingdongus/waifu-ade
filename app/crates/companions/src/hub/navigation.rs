//! Terrain exclusions use the same immutable field used by the raster and habitats.
//! The camp boundary remains authoritative; unsafe recession holds its support.
use crate::hub::placement::INSET;
use companion_hub::obstacles::{Field, actor_clearance};
use companion_hub::scene::{WalkBounds, Walker};
use companion_hub::world::{Layout, Member, Pt};
use std::collections::{HashMap, HashSet};

pub(super) fn foot(w: &Walker, b: &WalkBounds) -> Pt {
    let [x, y, width, height] = w.bounds(b);
    Pt { x: INSET + x + width / 2., y: y + height }
}
fn local(p: Pt, o: Pt) -> Pt {
    Pt { x: p.x + o.x, y: p.y + o.y }
}
pub(super) fn waypoint(w: &Walker, b: &WalkBounds, arena: f64, field: Field, origin: Pt, goal: Pt) -> Option<Pt> {
    let offset = foot(w, b);
    let clearance = actor_clearance(&w.character, b);
    let start = local(Pt { x: w.x + offset.x, y: w.y + offset.y }, origin);
    let dest = local(Pt { x: goal.x + offset.x, y: goal.y + offset.y }, origin);
    let next = field.waypoint(start, dest, local(Pt { x: arena / 2., y: arena / 2. }, origin), arena / 2., clearance)?;
    let next = w.fit(b, arena, arena, next.x - origin.x - offset.x, next.y - origin.y - offset.y);
    field.route(start, local(Pt { x: next.x + offset.x, y: next.y + offset.y }, origin), clearance).then_some(next)
}
pub(super) fn safe(w: &Walker, b: &WalkBounds, field: Field, origin: Pt) -> bool {
    let offset = foot(w, b);
    field.clear(local(Pt { x: w.x + offset.x, y: w.y + offset.y }, origin), actor_clearance(&w.character, b))
}
pub(super) fn spawn(w: &mut Walker, b: &WalkBounds, arena: f64, field: Field, origin: Pt) {
    let old = Pt { x: w.x, y: w.y };
    let offset = foot(w, b);
    let clearance = actor_clearance(&w.character, b);
    // The exact centre is guaranteed by the terrain reservation. Include it
    // explicitly: an 8px scan can miss the only safe point for a large body.
    let centre = w.fit(b, arena, arena, arena / 2. - offset.x, arena / 2. - offset.y);
    let centre_foot = local(Pt { x: centre.x + offset.x, y: centre.y + offset.y }, origin);
    let mut best = (field.clear(centre_foot, clearance)
        && field.route(local(Pt { x: arena / 2., y: arena / 2. }, origin), centre_foot, clearance))
    .then_some(centre);
    let mut score = best.map_or(f64::INFINITY, |p| (p.x - old.x).hypot(p.y - old.y));
    for y in (0..arena.ceil() as usize).step_by(8) {
        for x in (0..arena.ceil() as usize).step_by(8) {
            let p = w.fit(b, arena, arena, x as f64 - offset.x, y as f64 - offset.y);
            let d = (p.x - old.x).hypot(p.y - old.y);
            if d >= score {
                continue;
            }
            if field.clear(local(Pt { x: p.x + offset.x, y: p.y + offset.y }, origin), clearance)
                && field.route(
                    local(Pt { x: arena / 2., y: arena / 2. }, origin),
                    local(Pt { x: p.x + offset.x, y: p.y + offset.y }, origin),
                    clearance,
                )
            {
                score = d;
                best = Some(p);
            }
        }
    }
    if let Some(p) = best {
        (w.x, w.y) = (p.x, p.y);
        w.target = None;
    }
}

/// Give every companion on the laid-out field a walker in its clearing. Walkers appear on first
/// sight, spread around their clearing, and leave with their session: `members` are the sessions
/// there are now, which the layout may be a step behind. `field_of` is the terrain
/// of a project's island, if its biome has any: a walker new to such terrain (or to terrain that
/// changed under it) is put on clear ground it can walk from.
pub(super) fn place(
    walkers: &mut HashMap<String, Walker>,
    arenas: &mut HashMap<String, f64>,
    spaces: &mut HashMap<String, (Field, Pt)>,
    members: &[Member],
    layout: &Layout,
    field_of: impl Fn(&str) -> Option<Field>,
    bounds: &WalkBounds,
) {
    let previous = std::mem::take(spaces);
    arenas.clear();
    let live: HashSet<String> = members.iter().map(Member::key).collect();
    walkers.retain(|k, _| live.contains(k));
    for t in &layout.projects {
        let field = field_of(&t.project);
        for c in &t.camps {
            for (i, m) in c.members.iter().enumerate() {
                let key = m.key();
                arenas.insert(key.clone(), c.r * 2.0);
                let wet = field.map(|f| (f, Pt { x: c.x - t.r - c.r, y: c.y - t.r - c.r }));
                let fresh = !walkers.contains_key(&key) || previous.get(&key).map(|(f, _)| *f) != wet.map(|(f, _)| f);
                let w = walkers.entry(key.clone()).or_insert_with(|| Walker::new(&key, &m.character, i, c.members.len(), c.r * 2.0));
                w.character = m.character.clone();
                if let Some((field, origin)) = wet {
                    if fresh && !safe(w, bounds, field, origin) {
                        spawn(w, bounds, c.r * 2., field, origin);
                    }
                    spaces.insert(key, (field, origin));
                }
            }
        }
    }
}

/// One step of every walker in its clearing. A walker stands still while it is `blocked` or
/// `held` (in an encounter, or under the pointer's button); a blocked one hops in place. Where a
/// clearing has terrain in it, a step that would cross it is not taken: the walker stays and
/// picks another way. A walker already standing on terrain cannot step off it by itself; `spawn`
/// puts it back on clear ground.
pub(super) fn walk(
    walkers: &mut HashMap<String, Walker>,
    arenas: &HashMap<String, f64>,
    spaces: &HashMap<String, (Field, Pt)>,
    bounds: &WalkBounds,
    dt: f64,
    blocked: impl Fn(&str) -> bool,
    held: impl Fn(&str) -> bool,
) {
    for (key, w) in walkers.iter_mut() {
        let is_blocked = blocked(key);
        if let Some(&arena) = arenas.get(key) {
            let before = spaces.get(key).map(|_| w.clone());
            w.step(bounds, arena, arena, dt, is_blocked || held(key));
            if let Some((field, origin)) = spaces.get(key)
                && let Some(before) = before
            {
                let a = foot(&before, bounds);
                let b = foot(w, bounds);
                if !field.route(
                    Pt { x: before.x + a.x + origin.x, y: before.y + a.y + origin.y },
                    Pt { x: w.x + b.x + origin.x, y: w.y + b.y + origin.y },
                    actor_clearance(&w.character, bounds),
                ) {
                    // Wandering can choose another destination; retreat
                    // uses the explicit route planner (`waypoint`). Keep the RNG
                    // advanced so an obstructed random target isn't retried
                    // forever, and never teleport across a narrow pool.
                    let seed = w.seed;
                    *w = before;
                    w.seed = seed;
                    w.target = None;
                }
            }
        }
        w.bounce = if is_blocked { (w.bounce + dt * 1000.0) % 900.0 } else { 0.0 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_hub::world::{Camp, Terrain};

    const ARENA: f64 = 240.;

    fn member(terminal: &str, character: &str) -> Member {
        serde_json::from_value(serde_json::json!({
            "terminal": terminal, "spawn": "s", "character": character, "project": "/p", "worktree": "/p"
        }))
        .unwrap()
    }

    /// One island with one clearing holding `members`.
    fn field_of_one(members: &[Member]) -> Layout {
        let camp = Camp { path: "/p".into(), name: String::new(), x: 300., y: 300., r: ARENA / 2., members: members.to_vec() };
        Layout { width: 600., height: 600., projects: vec![Terrain { project: "/p".into(), x: 300., y: 300., r: 300., camps: vec![camp] }] }
    }

    #[test]
    fn companions_get_walkers_on_first_sight_and_lose_them_with_their_session() {
        let (mut walkers, mut arenas, mut spaces) = (HashMap::new(), HashMap::new(), HashMap::new());
        let bounds = WalkBounds::new();
        let two = [member("t1", "mina"), member("t2", "boggi")];
        place(&mut walkers, &mut arenas, &mut spaces, &two, &field_of_one(&two), |_| None, &bounds);
        assert_eq!(walkers.len(), 2);
        assert_eq!(arenas[&two[0].key()], ARENA);
        assert!(spaces.is_empty(), "no terrain on this island");
        // Placed again, a walker stays where it walked to.
        walkers.get_mut(&two[0].key()).unwrap().x = 77.;
        place(&mut walkers, &mut arenas, &mut spaces, &two, &field_of_one(&two), |_| None, &bounds);
        assert_eq!(walkers[&two[0].key()].x, 77.);
        // One session ends; the other's terminal now runs another character.
        let one = [member("t2", "yuki")];
        place(&mut walkers, &mut arenas, &mut spaces, &one, &field_of_one(&one), |_| None, &bounds);
        assert_eq!(walkers.len(), 1);
        assert_eq!(walkers[&one[0].key()].character, "yuki");
        assert_eq!(arenas.len(), 1);
    }

    /// The layout can be a step behind the sessions: a companion still drawn there whose session
    /// is gone gets a new walker each time, as before.
    #[test]
    fn a_walker_whose_session_is_gone_is_not_kept() {
        let (mut walkers, mut arenas, mut spaces) = (HashMap::new(), HashMap::new(), HashMap::new());
        let bounds = WalkBounds::new();
        let ghost = [member("t1", "mina")];
        place(&mut walkers, &mut arenas, &mut spaces, &ghost, &field_of_one(&ghost), |_| None, &bounds);
        walkers.get_mut(&ghost[0].key()).unwrap().x = 77.;
        place(&mut walkers, &mut arenas, &mut spaces, &[], &field_of_one(&ghost), |_| None, &bounds);
        assert_ne!(walkers[&ghost[0].key()].x, 77.);
    }

    /// In a swamp, every companion starts on ground it can stand on, and one whose island turns
    /// into a swamp under it is moved to such ground.
    #[test]
    fn walkers_new_to_terrain_are_put_on_clear_ground() {
        let bounds = WalkBounds::new();
        let cast: Vec<Member> = (0..6).map(|i| member(&format!("t{i}"), "mina")).collect();
        let layout = field_of_one(&cast);
        for seed in 0..6 {
            let field = Field::of("poison_swamp", seed).unwrap();
            let (mut walkers, mut arenas, mut spaces) = (HashMap::new(), HashMap::new(), HashMap::new());
            // First on dry land, then the island becomes a swamp.
            place(&mut walkers, &mut arenas, &mut spaces, &cast, &layout, |_| None, &bounds);
            place(&mut walkers, &mut arenas, &mut spaces, &cast, &layout, |_| Some(field), &bounds);
            assert_eq!(spaces.len(), 6);
            for (key, w) in &walkers {
                let (field, origin) = spaces[key];
                assert!(safe(w, &bounds, field, origin), "seed {seed}: {key} stands in the swamp");
            }
            // Placed again in the same swamp, nobody is moved.
            let before = walkers.clone();
            place(&mut walkers, &mut arenas, &mut spaces, &cast, &layout, |_| Some(field), &bounds);
            for (key, w) in &walkers {
                assert_eq!((w.x, w.y), (before[key].x, before[key].y));
            }
        }
    }

    fn cast(keys: &[&str]) -> (HashMap<String, Walker>, HashMap<String, f64>) {
        let walkers = keys.iter().enumerate().map(|(i, k)| (k.to_string(), Walker::new(k, "mina", i, keys.len(), ARENA))).collect();
        let arenas = keys.iter().map(|k| (k.to_string(), ARENA)).collect();
        (walkers, arenas)
    }

    fn at(walkers: &HashMap<String, Walker>, key: &str) -> (f64, f64) {
        (walkers[key].x, walkers[key].y)
    }

    #[test]
    fn free_walkers_wander_and_paused_ones_stand_still() {
        let (mut walkers, arenas) = cast(&["free", "blocked", "held"]);
        let bounds = WalkBounds::new();
        let start: HashMap<_, _> = walkers.keys().map(|k| (k.clone(), at(&walkers, k))).collect();
        for _ in 0..600 {
            walk(&mut walkers, &arenas, &HashMap::new(), &bounds, 1. / 60., |k| k == "blocked", |k| k == "held");
        }
        assert_ne!(at(&walkers, "free"), start["free"], "ten seconds of wandering");
        assert_eq!(at(&walkers, "blocked"), start["blocked"]);
        assert_eq!(at(&walkers, "held"), start["held"]);
    }

    #[test]
    fn only_a_blocked_walker_hops_and_its_hop_wraps() {
        let (mut walkers, arenas) = cast(&["free", "blocked", "held"]);
        let bounds = WalkBounds::new();
        walk(&mut walkers, &arenas, &HashMap::new(), &bounds, 0.25, |k| k == "blocked", |k| k == "held");
        assert_eq!(walkers["blocked"].bounce, 250.);
        assert_eq!(walkers["free"].bounce, 0.);
        assert_eq!(walkers["held"].bounce, 0.);
        for _ in 0..3 {
            walk(&mut walkers, &arenas, &HashMap::new(), &bounds, 0.25, |k| k == "blocked", |_| false);
        }
        assert_eq!(walkers["blocked"].bounce, 100., "a second in: 1000 ms wrap at 900");
        // No longer blocked: the hop is over at once.
        walk(&mut walkers, &arenas, &HashMap::new(), &bounds, 0.25, |_| false, |_| false);
        assert_eq!(walkers["blocked"].bounce, 0.);
    }

    /// A companion whose clearing is not laid out yet has nowhere to walk.
    #[test]
    fn a_walker_without_a_clearing_does_not_move_but_still_hops() {
        let (mut walkers, _) = cast(&["lost"]);
        let start = at(&walkers, "lost");
        walk(&mut walkers, &HashMap::new(), &HashMap::new(), &WalkBounds::new(), 0.5, |_| true, |_| false);
        assert_eq!(at(&walkers, "lost"), start);
        assert_eq!(walkers["lost"].bounce, 500.);
    }

    /// In a swamp, walkers that start on clear ground stay on it, no step crosses terrain, and
    /// steps that would have are refused: the walker stays where it was.
    #[test]
    fn a_step_across_terrain_is_not_taken() {
        let bounds = WalkBounds::new();
        let clearance = actor_clearance("mina", &bounds);
        let members: Vec<Member> = (0..3).map(|i| member(&format!("t{i}"), "mina")).collect();
        let layout = field_of_one(&members);
        let mut refused = 0;
        for seed in 0..6 {
            let field = Field::of("poison_swamp", seed).unwrap();
            let (mut walkers, mut arenas, mut spaces) = (HashMap::new(), HashMap::new(), HashMap::new());
            place(&mut walkers, &mut arenas, &mut spaces, &members, &layout, |_| Some(field), &bounds);
            let start = walkers.clone();
            for _ in 0..900 {
                let before = walkers.clone();
                walk(&mut walkers, &arenas, &spaces, &bounds, 1. / 30., |_| false, |_| false);
                for (key, w) in &walkers {
                    let (old, origin) = (&before[key], spaces[key].1);
                    assert!(safe(w, &bounds, field, origin), "seed {seed}: {key} stands in the swamp");
                    // The same segment `walk` checks: each end with its own foot.
                    let (a, b) = (foot(old, &bounds), foot(w, &bounds));
                    let from = Pt { x: old.x + a.x + origin.x, y: old.y + a.y + origin.y };
                    let to = Pt { x: w.x + b.x + origin.x, y: w.y + b.y + origin.y };
                    assert!(field.route(from, to, clearance), "seed {seed}: {key} crossed terrain");
                    // What the walker would have done on open ground, from the same state.
                    let mut free = old.clone();
                    free.step(&bounds, ARENA, ARENA, 1. / 30., false);
                    if (free.x, free.y) != (old.x, old.y) && (w.x, w.y) == (old.x, old.y) {
                        refused += 1;
                    }
                }
            }
            assert!(walkers.iter().all(|(k, w)| (w.x, w.y) != (start[k].x, start[k].y)), "seed {seed}: everybody walked");
        }
        assert!(refused > 0, "half a minute in six swamps and no step was ever refused");
    }
}
