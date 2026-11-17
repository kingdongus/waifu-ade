use companion_hub::{
    combat, hearth,
    resonance::SANCTUARY,
    scene::{WalkBounds, Walker},
    world::{self, Member, Pt, Terrain},
};

fn island(project: &str, worktrees: usize, per_worktree: usize) -> Terrain {
    let members: Vec<_> = (0..worktrees * per_worktree)
        .map(|i| Member {
            terminal: format!("t{i}"),
            spawn: "s".into(),
            character: "mina".into(),
            state: Some("working".into()),
            news: false,
            project: project.into(),
            worktree: format!("{project}/w{}", i / per_worktree),
            name: String::new(),
            parent: String::new(),
            agent: "codex".into(),
        })
        .collect();
    world::reserve_origins(world::layout(&world::group(&members), 1180., 760.), SANCTUARY).projects.remove(0)
}

#[test]
fn solo_islands_start_at_about_half_the_hearth_width() {
    for i in 0..64 {
        let t = island(&format!("/projects/project-{i}"), 1, 1);
        assert!((0.50..=0.56).contains(&(t.r / hearth::RADIUS)), "{}: radius {}", t.project, t.r);
        assert!((125. ..=131.).contains(&(t.camps[0].r * 2.)), "compact walking circle");
    }
}

#[test]
fn growth_leaves_room_for_companions_spires_and_irregular_shores() {
    for worktrees in [1, 2, 6] {
        let mut previous = 0.;
        for companions in [1, 2, 8, 24] {
            let t = island("/projects/growing-party", worktrees, companions);
            assert!(t.r > previous, "more companions should get more room");
            previous = t.r;
            assert_eq!(t.camps.iter().map(|c| c.members.len()).sum::<usize>(), worktrees * companions);
            for (i, c) in t.camps.iter().enumerate() {
                let from_origin = (c.x - t.r).hypot(c.y - t.r);
                assert!(from_origin > SANCTUARY + c.r + 20., "spire clearance");
                assert!(from_origin + c.r <= t.r * 0.92, "clearing stays inside the eroded shore");
                for other in &t.camps[i + 1..] {
                    assert!((c.x - other.x).hypot(c.y - other.y) > c.r + other.r + 20., "worktrees stay separate");
                }
            }
        }
    }
}

#[test]
fn cosmic_clearings_preserve_full_size_and_room_to_walk_without_growing_small_cast() {
    let bounds: WalkBounds = serde_json::from_str(include_str!("../../../assets/walk-bounds.json")).unwrap();
    let template = island("/projects/large-cast", 1, 1);
    for (character, frames) in &bounds {
        let mut original = world::Layout { width: 1180., height: 760., projects: vec![template.clone()] };
        original.projects[0].camps[0].members[0].character.clone_from(character);
        let t = world::reserve_origins_with_bounds(original, SANCTUARY, &bounds).projects.remove(0);
        let c = &t.camps[0];
        let diagonal = frames.values().map(|b| b[2].hypot(b[3])).fold(0., f64::max);
        assert!(c.r * 2. > diagonal + 38., "{character}: needs room around its largest frame");
        if diagonal <= 80. {
            assert_eq!(c.r, template.camps[0].r, "{character}: preserve the compact layout");
        } else {
            assert!(c.r > template.camps[0].r, "{character}: enlarge the clearing, never shrink the sprite");
        }
        let mut w = Walker::new("t0:s", character, 0, 1, c.r * 2.);
        for _ in 0..500 {
            w.step(&bounds, c.r * 2., c.r * 2., 0.05, false);
            let [x, y, width, height] = w.bounds(&bounds);
            for dx in [0., width] {
                for dy in [0., height] {
                    assert!(
                        companion_hub::scene::inside_arena(w.x + 20. + x + dx, w.y + y + dy, c.r * 2., c.r * 2.),
                        "{character}: walking pose escaped clearing"
                    );
                }
            }
        }
    }
}

#[test]
fn compact_clearings_keep_every_enemy_tier_visible() {
    let bounds: WalkBounds = serde_json::from_str(include_str!("../../../assets/walk-bounds.json")).unwrap();
    let foes: combat::Enemies = serde_json::from_str(include_str!("../../../assets/combat/enemies.json")).unwrap();
    let arena = 128. * 0.98; // Smallest seeded starting clearing.
    for character in ["mina", "miso"] {
        let w = Walker::new("t0:s", character, 0, 1, arena);
        let [bx, by, bw, bh] = w.bounds(&bounds);
        let foot = Pt { x: w.x + 20. + bx + bw / 2., y: w.y + by + bh };
        for enemy in foes.values().flatten() {
            let p = combat::place(enemy, foot, arena);
            assert_eq!(p.foot.y, foot.y);
            assert_eq!(p.scale, 0.5);
        }
    }
}

#[test]
fn growth_preference_scales_workspace_and_companion_space_without_losing_members() {
    let bounds: WalkBounds = serde_json::from_str(include_str!("../../../assets/walk-bounds.json")).unwrap();
    for worktrees in [1, 3] {
        for members in [1, 6] {
            let original = world::Layout { width: 1180., height: 760., projects: vec![island("/growth", worktrees, members)] };
            let scaled = |percent| world::reserve_origins_with_growth(original.clone(), SANCTUARY, &bounds, percent).projects.remove(0);
            let old = scaled(100);
            let default = scaled(150);
            assert!(default.r > old.r);
            for (a, b) in old.camps.iter().zip(&default.camps) {
                assert!(b.r > a.r);
                assert_eq!(a.members, b.members);
            }
            assert_eq!(scaled(0), scaled(50));
            assert_eq!(scaled(u32::MAX), scaled(300));
            assert!(scaled(50).camps.iter().all(|c| c.r >= 62.));
        }
    }
}
