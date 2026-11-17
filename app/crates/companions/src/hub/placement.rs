//! Where things on an island go and in which order they are drawn: decisions the field's drawing
//! makes from plain numbers, kept apart from the elements built from them.
use companion_hub::islands::Plan;
use companion_hub::satellite::Projection;
use companion_hub::world::{Pt, Terrain};

/// The order two companions in a clearing are drawn in: back to front by the feet, the dragged
/// one last. Each is (whether it is being dragged, how far down its feet are). With a stable sort,
/// companions level with each other keep the order they came in.
pub(super) fn back_to_front(a: (bool, f64), b: (bool, f64)) -> std::cmp::Ordering {
    a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1))
}

/// A worktree's pill over its clearing.
#[derive(Debug, PartialEq)]
pub(super) struct Pill {
    pub width: f64,
    /// The pill's middle, across the island's box.
    pub x: f64,
}

/// The pill of the clearing at `camp_x` (its middle, across the island's box) whose box starts
/// `camp_y` down the island's, on an island of radius `r`. Pills are scene controls: they stay
/// above upright heads, and one that would sit on the spire in the island's middle is moved beside
/// it, to the side its clearing is on. An additional outward offset keeps the control off the residents.
pub(super) fn pill(camp_x: f64, camp_y: f64, arena: f64, r: f64) -> Pill {
    let width = (arena * 1.2).clamp(220., 320.);
    let over_spire = camp_y - 62. < r + 8. && camp_y - 36. > r - 72. && (camp_x - r).abs() < width / 2. + 36.;
    let x = if over_spire { r + if camp_x < r { -1. } else { 1. } * (width / 2. + 44.) } else { camp_x };
    let x = x + if x < r { -72. } else { 72. };
    Pill { width, x }
}

/// How far down the island's box its title starts: above the terrain's highest point and above
/// every clearing's pill. `terrain_top` is that point in the island's box; `camps` are the tops of
/// the clearings' boxes.
pub(super) fn title_top(terrain_top: f64, camps: impl Iterator<Item = f64>) -> f64 {
    camps.map(|camp_y| camp_y - 96.).fold(terrain_top - 42., f64::min)
}

/// How far a companion's sprite is raised: held by the pointer, or hopping because it is blocked.
pub(super) fn lift(held: bool, hop: f64) -> f64 {
    (if held { 8. } else { 0. }) + hop
}

/// The hop of a blocked companion, from its bounce clock in milliseconds.
pub(super) fn hop(bounce_ms: f64) -> f64 {
    (bounce_ms * std::f64::consts::PI / 900.0).sin().abs() * 10.0
}

/// Whether a point in the window, with some room around it, is worth drawing an effect at.
pub(super) fn near_view(p: Pt, viewport: (f64, f64), room: [f64; 4]) -> bool {
    let [left, top, right, bottom] = room;
    p.x > -left && p.x < viewport.0 + right && p.y > -top && p.y < viewport.1 + bottom
}

/// What an island's plan is made for: its size and its clearings in steps of two, its biome and
/// its seed. Scenery, terrain and residents made from a plan are kept while this stays the same.
pub(super) fn plan_signature(t: &Terrain, biome: &str, seed: u32) -> String {
    format!(
        "{}|{:?}|{}|{}",
        (t.r / 2.).ceil(),
        t.camps
            .iter()
            .map(|c| (&c.path, ((c.x - t.r) / 2.).round() as i64, ((c.y - t.r) / 2.).round() as i64, (c.r / 2.).ceil() as i64))
            .collect::<Vec<_>>(),
        biome,
        seed
    )
}

/// Whether an island needs a new plan: another biome or seed, another number of clearings, or
/// the island or a clearing two or more away from where the plan has it. While the islands are
/// `moving` (easing to a new size), less than that is let pass, so the scenery is not made anew
/// at every step; once they rest, the plan has to fit exactly.
pub(super) fn plan_outdated(plan: &Plan, t: &Terrain, biome: &str, seed: u32, moving: bool) -> bool {
    // Whether the island's radius or a clearing's place or size differs by what `far` calls far.
    let off = |far: fn(f64) -> bool| {
        far((plan.radius - t.r).abs())
            || plan
                .clearings
                .iter()
                .zip(&t.camps)
                .any(|(old, c)| far((old[0] - (c.x - t.r)).abs()) || far((old[1] - (c.y - t.r)).abs()) || far((old[2] - c.r).abs()))
    };
    plan.habitat != biome
        || plan.seed != seed
        || plan.clearings.len() != t.camps.len()
        || off(|d| d >= 2.)
        || (!moving && off(|d| d > 0.001))
}

/// A sprite's art starts this far into its actor's box, across and down.
pub(super) const INSET: f64 = 20.;

/// How one companion stands in its clearing this frame: the numbers its drawing is made from.
#[derive(Debug, PartialEq)]
pub(super) struct Stance {
    /// The body of the frame that is drawn, in the sprite's art: `[x, y, width, height]`, moved by
    /// an encounter's lunge.
    pub body: [f64; 4],
    /// How far the sprite is raised by a blocked companion's hop.
    pub hop: f64,
    /// How far it is raised by the pointer carrying it.
    pub held: f64,
    /// How far down its clearing's box the actor's box starts, on the flattened island.
    pub actor_y: f64,
}

/// `own` is the body of the walker's own frame (its feet decide how far down the island it
/// stands), `drawn` that of the frame drawn if another is (an encounter's), `lunge` an encounter's
/// offset, `hopping` a blocked companion's bounce clock while it hops, `walker_y` the walker's
/// place down its clearing and `flatten` the island's projection.
pub(super) fn stance(
    own: [f64; 4],
    drawn: Option<[f64; 4]>,
    lunge: Pt,
    hopping: Option<f64>,
    carried: bool,
    walker_y: f64,
    flatten: Projection,
) -> Stance {
    let [x, y, w, h] = drawn.unwrap_or(own);
    let floor = own[1] + own[3];
    Stance {
        body: [x + lunge.x, y + lunge.y, w, h],
        hop: hopping.map_or(0., hop),
        held: lift(carried, 0.),
        actor_y: flatten.actor_y(walker_y, floor),
    }
}

impl Stance {
    /// How far the sprite is raised in all.
    pub fn lift(&self) -> f64 {
        self.held + self.hop
    }

    /// The feet, in the actor's box.
    pub fn foot(&self) -> Pt {
        let [x, y, w, h] = self.body;
        Pt { x: INSET + x + w / 2., y: y + h }
    }

    /// The actor's box in the world, for an actor at `at` across the world and at the top of its
    /// clearing: labels hang from it.
    pub fn corner(&self, at: Pt) -> Pt {
        Pt { x: at.x, y: at.y + self.actor_y }
    }

    /// The middle of the body, for such an actor: where a jump to the companion and its rewards
    /// aim. Carried, it is higher.
    pub fn target(&self, at: Pt) -> Pt {
        let [x, y, w, h] = self.body;
        Pt { x: at.x + INSET + x + w / 2., y: at.y + self.actor_y + y - self.held + h / 2. }
    }

    /// Where lineage links and letters attach: a little below the middle of the body.
    pub fn anchor(&self, at: Pt) -> Pt {
        let [x, y, w, h] = self.body;
        Pt { x: at.x + INSET + x + w / 2., y: at.y + self.actor_y + y + h * 0.6 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_hub::world::Camp;

    /// An island of radius `r` with clearings at (x, y, radius), and the plan made for it.
    fn island(r: f64, camps: &[[f64; 3]]) -> (Terrain, Plan) {
        let t = Terrain {
            project: "/p".into(),
            x: 0.,
            y: 0.,
            r,
            camps: camps
                .iter()
                .enumerate()
                .map(|(i, c)| Camp { path: format!("/p/{i}"), name: String::new(), x: c[0], y: c[1], r: c[2], members: vec![] })
                .collect(),
        };
        let plan = Plan {
            radius: r,
            seed: 7,
            clearings: camps.iter().map(|c| [c[0] - r, c[1] - r, c[2]]).collect(),
            outline: vec![],
            rock: vec![],
            bottom: vec![],
            depth: 0.,
            decorations: vec![],
            clusters: vec![],
            habitat: "forest".into(),
            targets: Default::default(),
            ground: None,
        };
        (t, plan)
    }

    const BODY: [f64; 4] = [10., 12., 32., 40.];

    #[test]
    fn a_companion_stands_by_its_own_feet_and_is_drawn_by_the_frame_shown() {
        let plain = stance(BODY, None, Pt::default(), None, false, 100., Projection(1.));
        assert_eq!(plain.body, BODY);
        assert_eq!((plain.hop, plain.held, plain.lift(), plain.actor_y), (0., 0., 0., 100.));
        assert_eq!(plain.foot(), Pt { x: 20. + 10. + 16., y: 52. });
        // An encounter draws another frame, lunging: the body follows, the standing height does not.
        let lunging = stance(BODY, Some([8., 14., 36., 38.]), Pt { x: 3., y: -1. }, None, false, 100., Projection(1.));
        assert_eq!(lunging.body, [11., 13., 36., 38.]);
        assert_eq!(lunging.actor_y, plain.actor_y);
    }

    /// On a flattened island a companion's feet, not its box, are what moves up the screen.
    #[test]
    fn a_flattened_island_scales_the_way_to_the_feet() {
        let s = stance(BODY, None, Pt::default(), None, false, 100., Projection(0.5));
        // Feet at 100 + 52 down the clearing are drawn at 76; the box starts 52 above them.
        assert_eq!(s.actor_y, 24.);
        assert_eq!(s.actor_y + s.foot().y, (100. + 52.) * 0.5);
    }

    #[test]
    fn a_carried_companion_is_raised_and_a_blocked_one_hops() {
        let carried = stance(BODY, None, Pt::default(), None, true, 0., Projection(1.));
        assert_eq!((carried.held, carried.hop, carried.lift()), (8., 0., 8.));
        let hopping = stance(BODY, None, Pt::default(), Some(450.), false, 0., Projection(1.));
        assert!((hopping.hop - 10.).abs() < 1e-9 && hopping.held == 0.);
        let both = stance(BODY, None, Pt::default(), Some(450.), true, 0., Projection(1.));
        assert!((both.lift() - 18.).abs() < 1e-9);
    }

    #[test]
    fn the_target_is_the_bodys_middle_and_the_anchor_a_little_below() {
        let at = Pt { x: 1000., y: 500. };
        let s = stance(BODY, None, Pt::default(), None, false, 100., Projection(1.));
        assert_eq!(s.target(at), Pt { x: 1000. + 20. + 10. + 16., y: 500. + 100. + 12. + 20. });
        assert_eq!(s.anchor(at), Pt { x: 1046., y: 500. + 100. + 12. + 24. });
        // Carried, the target rises with the sprite; a hop does not move it, nor the anchor.
        let carried = stance(BODY, None, Pt::default(), Some(450.), true, 100., Projection(1.));
        assert_eq!(carried.target(at).y, s.target(at).y - 8.);
        assert_eq!(carried.anchor(at), s.anchor(at));
    }

    #[test]
    fn a_plan_made_for_the_island_fits_it() {
        let (t, plan) = island(300., &[[200., 250., 90.], [400., 320., 110.]]);
        assert!(!plan_outdated(&plan, &t, "forest", 7, false));
        assert!(!plan_outdated(&plan, &t, "forest", 7, true));
    }

    #[test]
    fn another_biome_seed_or_number_of_clearings_needs_a_new_plan() {
        let (t, plan) = island(300., &[[200., 250., 90.]]);
        assert!(plan_outdated(&plan, &t, "cave", 7, true));
        assert!(plan_outdated(&plan, &t, "forest", 8, true));
        let (more, _) = island(300., &[[200., 250., 90.], [400., 320., 110.]]);
        assert!(plan_outdated(&plan, &more, "forest", 7, true));
        let (none, _) = island(300., &[]);
        assert!(plan_outdated(&plan, &none, "forest", 7, true));
    }

    /// Islands easing to a new size: a plan up to two away is kept until they rest.
    #[test]
    fn a_moving_island_keeps_its_plan_until_it_is_two_away() {
        let (_, plan) = island(300., &[[200., 250., 90.]]);
        let (grown, _) = island(301.5, &[[201.5, 251.5, 90.]]);
        assert!(!plan_outdated(&plan, &grown, "forest", 7, true), "1.5 larger, still easing");
        assert!(plan_outdated(&plan, &grown, "forest", 7, false), "at rest it has to fit");
        let (far, _) = island(302., &[[202., 252., 90.]]);
        assert!(plan_outdated(&plan, &far, "forest", 7, true));
        // A clearing alone can be what moved or grew.
        let (shifted, _) = island(300., &[[202., 250., 90.]]);
        assert!(plan_outdated(&plan, &shifted, "forest", 7, true));
        let (wider, _) = island(300., &[[200., 250., 91.]]);
        assert!(!plan_outdated(&plan, &wider, "forest", 7, true));
        assert!(plan_outdated(&plan, &wider, "forest", 7, false));
    }

    #[test]
    fn a_resting_island_tolerates_only_rounding() {
        let (_, plan) = island(300., &[[200., 250., 90.]]);
        let (close, _) = island(300.0005, &[[200.0005, 250.0005, 90.]]);
        assert!(!plan_outdated(&plan, &close, "forest", 7, false));
        let (off, _) = island(300.002, &[[200.002, 250.002, 90.]]);
        assert!(plan_outdated(&plan, &off, "forest", 7, false));
    }

    #[test]
    fn the_signature_follows_size_and_clearings_in_steps_of_two() {
        let (t, _) = island(300., &[[200., 250., 90.]]);
        let sig = plan_signature(&t, "forest", 7);
        let (near, _) = island(299.5, &[[199.9, 249.9, 89.5]]);
        assert_eq!(plan_signature(&near, "forest", 7), sig, "within a step");
        let (grown, _) = island(302., &[[202., 252., 90.]]);
        assert_ne!(plan_signature(&grown, "forest", 7), sig);
        let (wider, _) = island(300., &[[200., 250., 94.]]);
        assert_ne!(plan_signature(&wider, "forest", 7), sig);
        assert_ne!(plan_signature(&t, "cave", 7), sig);
        assert_ne!(plan_signature(&t, "forest", 8), sig);
    }

    /// Indices into `feet` (a companion's key and its feet) in drawing order.
    fn draw_order(feet: &[(&str, f64)], dragging: Option<&str>) -> Vec<usize> {
        let mut order: Vec<usize> = (0..feet.len()).collect();
        order.sort_by(|&a, &b| back_to_front((Some(feet[a].0) == dragging, feet[a].1), (Some(feet[b].0) == dragging, feet[b].1)));
        order
    }

    #[test]
    fn companions_are_drawn_back_to_front() {
        let feet = [("a", 80.), ("b", 20.), ("c", 50.)];
        assert_eq!(draw_order(&feet, None), [1, 2, 0]);
    }

    #[test]
    fn the_dragged_companion_is_drawn_last_wherever_it_stands() {
        let feet = [("a", 80.), ("b", 20.), ("c", 50.)];
        assert_eq!(draw_order(&feet, Some("b")), [2, 0, 1]);
        assert_eq!(draw_order(&feet, Some("nobody")), [1, 2, 0]);
    }

    #[test]
    fn companions_level_with_each_other_keep_their_order() {
        let feet = [("a", 40.), ("b", 40.), ("c", 40.)];
        assert_eq!(draw_order(&feet, None), [0, 1, 2]);
        assert_eq!(draw_order(&[], None), Vec::<usize>::new());
    }

    #[test]
    fn a_pill_is_as_wide_as_its_clearing_within_limits() {
        assert_eq!(pill(100., 400., 100., 300.).width, 220.);
        assert_eq!(pill(100., 400., 250., 300.).width, 300.);
        assert_eq!(pill(100., 400., 400., 300.).width, 320.);
    }

    #[test]
    fn a_pill_moves_outward_and_clears_the_spire() {
        // A clearing well below the island's middle: the pill moves toward the right edge.
        assert_eq!(pill(300., 500., 200., 300.), Pill { width: 240., x: 372. });
        // A clearing whose pill would cross the spire: moved beside it, on the clearing's side.
        assert_eq!(pill(280., 300., 200., 300.), Pill { width: 240., x: 300. - 164. - 72. });
        assert_eq!(pill(320., 300., 200., 300.), Pill { width: 240., x: 300. + 164. + 72. });
        // Level with the spire but far enough to the side: only the outward offset.
        assert_eq!(pill(100., 300., 200., 300.).x, 28.);
        // Above or below the spire's band: only the outward offset.
        assert_eq!(pill(300., 300. - 72. + 36., 200., 300.).x, 372.);
        assert_eq!(pill(300., 300. + 8. + 62., 200., 300.).x, 372.);
    }

    #[test]
    fn a_title_clears_the_terrain_and_the_highest_pill() {
        assert_eq!(title_top(50., [200., 300.].into_iter()), 8.);
        assert_eq!(title_top(50., [80., 300.].into_iter()), -16.);
        assert_eq!(title_top(50., std::iter::empty()), 8.);
    }

    #[test]
    fn a_blocked_companion_hops_up_to_ten_pixels() {
        assert_eq!(hop(0.), 0.);
        assert!((hop(450.) - 10.).abs() < 1e-9);
        assert!(hop(900.).abs() < 1e-9);
        assert!((0..2000).all(|ms| (0. ..=10.).contains(&hop(ms as f64))));
        assert_eq!(lift(true, 0.), 8.);
        assert_eq!(lift(false, 4.), 4.);
        assert_eq!(lift(true, 4.), 12.);
    }

    #[test]
    fn effects_are_drawn_a_little_beyond_the_view() {
        let view = (1000., 800.);
        let room = [100., 200., 100., 200.];
        assert!(near_view(Pt { x: -99., y: -199. }, view, room));
        assert!(!near_view(Pt { x: -100., y: 0. }, view, room));
        assert!(near_view(Pt { x: 1099., y: 999. }, view, room));
        assert!(!near_view(Pt { x: 500., y: 1000. }, view, room));
    }
}
