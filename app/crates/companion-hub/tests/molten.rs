use companion_hub::{
    identity::{Field, Kind},
    obstacles,
    world::Pt,
};
#[test]
fn molten_pixels_and_support_share_fixed_exclusions() {
    for seed in 0..20 {
        let f = Field::new(Kind::Volcano, seed);
        let nav = obstacles::Field::of("volcano", seed).unwrap();
        let mut molten = 0;
        let mut total = 0;
        for y in (-450..450).step_by(8) {
            for x in (-450..450).step_by(8) {
                let p = Pt { x: x as f64, y: y as f64 };
                total += 1;
                if f.material(p) == 3 {
                    molten += 1;
                    assert!(!nav.clear(p, 0.));
                }
                if nav.clear(p, 33.) {
                    for i in 0..32 {
                        let a = i as f64 * std::f64::consts::TAU / 32.;
                        assert_ne!(f.material(Pt { x: p.x + a.cos() * 33., y: p.y + a.sin() * 33. }), 3);
                    }
                }
            }
        }
        assert!(molten > 100 && (molten as f64 / total as f64) < 0.12);
        assert!(nav.clear(Pt::default(), 64.));
    }
}
#[test]
fn widest_actor_routes_around_molten_slots() {
    for seed in 0..20 {
        let f = obstacles::Field::of("volcano", seed).unwrap();
        let mut at = Pt { x: -430., y: 230. };
        let goal = Pt { x: 430., y: 230. };
        assert!(f.clear(at, 33.) && f.clear(goal, 33.));
        for _ in 0..30 {
            if (at.x - goal.x).hypot(at.y - goal.y) < 4. {
                break;
            }
            let next = f.waypoint(at, goal, Pt { x: 0., y: 200. }, 550., 33.).expect("route around contained slot");
            assert!(f.route(at, next, 33.));
            at = next;
        }
        assert!((at.x - goal.x).hypot(at.y - goal.y) < 4., "seed {seed}: route must reach its goal");
    }
}
