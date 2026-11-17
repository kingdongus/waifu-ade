use companion_hub::{
    islands::Catalogue,
    satellite::{Description, Family, contains_polygon},
    swamp::{ACTOR_CLEARANCE, Field, Ground},
    world::Pt,
};

#[test]
fn profile_reload_and_extent_preserve_basins_and_materials() {
    for seed in 0..20 {
        let d = Description::with_family(seed, Family::Shelf);
        let saved = serde_json::to_string(&d).unwrap();
        let copy: Description = serde_json::from_str(&saved).unwrap();
        assert_eq!(copy.swamp_version, 1);
        let f = Field::new(d.seed);
        let again = Field::new(copy.seed);
        let mut previous: Vec<[f64; 2]> = vec![];
        for r in (150..=750).step_by(15) {
            let r = r as f64;
            let t = companion_hub::world::Terrain { project: "test".into(), x: 0., y: 0., r, camps: vec![] };
            let outline = d.outline(&t, "poison_swamp");
            for p in &previous {
                assert!(contains_polygon(&outline, [p[0] + r, p[1] + r]));
            }
            previous.clear();
            for y in (-700..=700).step_by(23) {
                for x in (-700..=700).step_by(23) {
                    let p = Pt { x: x as f64, y: y as f64 };
                    assert_eq!(f.material(p), again.material(p));
                    if contains_polygon(&outline, [p.x + r, p.y + r]) {
                        previous.push([p.x, p.y]);
                    }
                }
            }
        }
        assert!(f.dry(Pt::default(), ACTOR_CLEARANCE));
        assert!(f.route(Pt { x: -600., y: 0. }, Pt { x: 600., y: 0. }, ACTOR_CLEARANCE), "dry spine seed {seed}");
    }
}

#[test]
fn ordinary_workers_keep_their_routes_and_large_actors_get_sufficient_clearance() {
    let bounds: companion_hub::scene::WalkBounds = serde_json::from_str(include_str!("../../../assets/walk-bounds.json")).unwrap();
    for (id, frames) in &bounds {
        let clearance = companion_hub::obstacles::actor_clearance(id, &bounds);
        assert!(frames.values().all(|b| b[2] / 2. + 4. <= clearance));
    }
    assert!(companion_hub::obstacles::actor_clearance("azathoth", &bounds) > ACTOR_CLEARANCE);
    // Ordinary workers retain the original connected route network. Giant
    // clearings use their own larger support checks (native satellite tests).
    for seed in 0..20 {
        let f = Field::new(seed);
        let mut at = Pt::default();
        let goal = Pt { x: 384., y: 320. };
        assert!(f.dry(at, ACTOR_CLEARANCE) && f.dry(goal, ACTOR_CLEARANCE));
        for _ in 0..20 {
            if (at.x - goal.x).hypot(at.y - goal.y) < 1. {
                break;
            }
            let next = f
                .waypoint(at, goal, Pt { x: 192., y: 160. }, 340., ACTOR_CLEARANCE)
                .unwrap_or_else(|| panic!("no route seed {seed} at {at:?}"));
            assert!(f.route(at, next, ACTOR_CLEARANCE), "route crossed water for seed {seed}");
            at = next;
        }
        assert!((at.x - goal.x).hypot(at.y - goal.y) < 1., "route did not finish for seed {seed}");
    }
}

#[test]
fn habitats_follow_the_same_water_field_without_baked_pool_props() {
    let cat = Catalogue::parse(include_str!("../../../assets/biomes.json")).unwrap();
    let biome = cat.biomes.iter().find(|b| b.id == "poison_swamp").unwrap();
    for seed in 0..20 {
        let d = Description::with_family(seed, Family::Shelf);
        let f = Field::new(seed);
        let t = companion_hub::world::Terrain { project: "test".into(), x: 0., y: 0., r: 500., camps: vec![] };
        let plan = d.plan(&t, biome, &cat);
        for p in &plan.decorations {
            let at = Pt { x: p.placed.foot_x - t.r, y: p.placed.foot_y - t.r };
            assert!(!["14_bubbling", "18_smoky", "19_toxic_spring"].iter().any(|s| p.asset.contains(s)));
            if p.asset.contains("10_bog_lotus") {
                assert_eq!(f.material(at), Ground::Water);
                assert!(p.shadow.is_none());
            } else {
                assert!(f.dry(at, 10.), "{} is not on a bank", p.asset);
            }
        }
        let mut water = 0;
        let mut total = 0;
        for y in (-450..450).step_by(6) {
            for x in (-450..450).step_by(6) {
                if contains_polygon(&plan.outline, [x as f64 + t.r, y as f64 + t.r]) {
                    total += 1;
                    water += usize::from(f.material(Pt { x: x as f64, y: y as f64 }) == Ground::Water);
                }
            }
        }
        assert!((0.10..0.35).contains(&(water as f64 / total as f64)), "water share {water}/{total}");
    }
}
