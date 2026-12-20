use super::*;
use crate::{hearth, islands, world};

fn open_habitat() -> Habitat {
    Habitat {
        obstacles: None,
        cutouts: vec![],
        outline: vec![[-200., -200.], [200., -200.], [200., 200.], [-200., 200.]],
        avoid: vec![],
        clearings: vec![],
        spots: vec![
            Spot::new(Pt { x: -70., y: 40. }, &["perch"]),
            Spot::new(Pt { x: -45., y: 40. }, &["perch"]),
            Spot::new(Pt { x: 70., y: 40. }, &["perch"]),
            Spot::new(Pt { x: 45., y: 40. }, &["perch"]),
        ],
    }
}
fn art() -> (hearth::Composition, hearth::art::Catalogue) {
    (hearth::sanctuary::bundled(), hearth::art::Catalogue::bundled())
}
fn snapshot(c: &Colony) -> Vec<(usize, Pt, State, u64, bool)> {
    c.critters.iter().map(|c| (c.species, c.at, c.state, c.elapsed.to_bits(), c.left)).collect()
}

#[test]
fn all_native_atlases_strips_frames_match_manifest_and_transparency() {
    let cat = Catalogue::bundled();
    assert_eq!(cat.creatures.len(), 37);
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/ambient");
    for s in &cat.creatures {
        assert!(s.size == 16 || s.size == 32);
        assert!(s.anchor.iter().all(|&a| a >= 0. && a <= s.size as f64));
        let sheet = image::open(root.join(&s.sheet)).unwrap().into_rgba8();
        assert_eq!(sheet.dimensions(), (s.size * 4, s.size * 3));
        assert!(sheet.pixels().any(|p| p[3] == 0));
        assert!(sheet.pixels().any(|p| p[3] == 255));
        let parent = root.join(&s.sheet).parent().unwrap().to_owned();
        for (row, name) in ["idle", "move", "signature"].iter().enumerate() {
            let a = &s.animations[*name];
            assert_eq!(a.row, row as u32);
            assert_eq!(a.frame_count, 4);
            assert!(a.frame_duration_ms >= 100);
            let strip = image::open(parent.join(format!("{name}_strip.png"))).unwrap().into_rgba8();
            assert_eq!(strip, image::imageops::crop_imm(&sheet, 0, row as u32 * s.size, s.size * 4, s.size).to_image());
            for frame in 0..4 {
                let source = image::open(parent.join(format!("frames/{name}/{frame:02}.png"))).unwrap().into_rgba8();
                assert_eq!(source, image::imageops::crop_imm(&sheet, frame * s.size, row as u32 * s.size, s.size, s.size).to_image());
            }
        }
        assert_eq!(s.frame(State::Signature, 100., false), 11, "one-shot must hold its last frame");
        assert_eq!(s.frame(State::Move, 100., true), 0, "reduced motion uses static idle");
        assert_eq!(s.top_left(Pt { x: 10., y: 20. }, true).x, 10. - (s.size as f64 - s.anchor[0]));
    }
}

#[test]
fn stable_seeded_homes_and_bounded_movement_for_all_behaviours() {
    let cat = Catalogue::bundled();
    let biomes: std::collections::BTreeSet<_> = cat.creatures.iter().map(|s| s.biome.as_str()).collect();
    assert_eq!(biomes.len(), 15);
    for biome in biomes {
        let mut a = Colony::new("island-a", biome, open_habitat(), &cat);
        let mut b = Colony::new("island-a", biome, open_habitat(), &cat);
        assert_eq!(snapshot(&a), snapshot(&b));
        assert_eq!(a.critters.len(), 3);
        let mut signatures = 0;
        for _ in 0..6000 {
            a.step(0.08, &cat, true, false, 1., &[]);
            b.step(0.08, &cat, true, false, 1., &[]);
            assert_eq!(snapshot(&a), snapshot(&b));
            assert!(a.critters.iter().filter(|c| c.state == State::Move).count() <= 2);
            for c in &a.critters {
                let s = &cat.creatures[c.species];
                assert!(a.habitat.safe(c.at, s));
                assert!(distance(c.at, c.home) <= 40.01);
                if c.state == State::Signature {
                    signatures += 1;
                }
            }
        }
        assert!(a.moves > 0);
        assert!(signatures > 0);
    }
}

#[test]
fn clocks_pause_for_offscreen_reduced_motion_overview_and_attention() {
    let cat = Catalogue::bundled();
    let mut c = Colony::new("island", "crystal_cavern", open_habitat(), &cat);
    let initial = snapshot(&c);
    for (visible, reduced, zoom) in [(false, false, 1.), (true, true, 1.), (true, false, 0.4)] {
        assert!(!c.step(600., &cat, visible, reduced, zoom, &[]));
        assert_eq!(snapshot(&c), initial);
    }
    assert!(!c.step(0.1, &cat, true, false, 1., &[Rect { x: -1000., y: -1000., w: 2000., h: 2000. }]));
    assert_eq!(snapshot(&c), initial);
    c.step(3600., &cat, true, false, 1., &[]);
    assert!(c.critters.iter().all(|c| c.elapsed <= 0.1), "no catch-up after app suspension");
    assert!(!cat.creatures.iter().find(|s| s.id == "crystal_moth").unwrap().visible(0.4));
    assert!(!cat.creatures[0].visible(0.25));
}

#[test]
fn safe_routes_do_not_cut_across_props_and_missing_perches_stay_put() {
    let cat = Catalogue::bundled();
    let mut habitat = open_habitat();
    habitat.avoid.push(Rect { x: -4., y: -100., w: 8., h: 200. });
    let s = &cat.creatures[4];
    assert!(!habitat.route(Pt { x: -35., y: 0. }, Pt { x: 35., y: 0. }, s));
    habitat.spots.clear();
    let mut c = Colony::new("isolated", "hearth", habitat, &cat);
    let original: Vec<_> = c.critters.iter().map(|c| c.at).collect();
    for _ in 0..3000 {
        c.step(0.1, &cat, true, false, 1., &[]);
    }
    for (i, c) in c.critters.iter().enumerate().filter(|(_, c)| cat.creatures[c.species].behaviour == Behaviour::Percher) {
        assert_eq!(c.at, original[i]);
    }
}

#[test]
fn real_scenery_provides_homes_without_covering_targets() {
    let cat = Catalogue::bundled();
    let (composition, art) = art();
    let habitat = Habitat::hearth(&composition, &art);
    let mut colony = Colony::new("@hearth", "hearth", habitat, &cat);
    assert!(!colony.critters.is_empty(), "the sanctuary provides safe wildlife habitat");
    for _ in 0..1200 {
        colony.step(0.1, &cat, true, false, 1., &[]);
    }
    for c in &colony.critters {
        assert!(colony.habitat.safe(c.at, &cat.creatures[c.species]));
    }
    let biomes = islands::Catalogue::parse(include_str!("../../../../assets/biomes.json")).unwrap();
    assert_eq!(biomes.biomes.len(), 14);
    for b in &biomes.biomes {
        let biome = b.id.as_str();
        let species = cat.creatures.iter().filter(|s| s.biome == biome).count();
        assert!((2..=3).contains(&species), "{biome} has {species} species");
        for count in [1, 6, 18] {
            let members: Vec<world::Member> = (0..count)
                .map(|i| {
                    serde_json::from_value(serde_json::json!({
                        "terminal":format!("t{i}"),"character":"mina","project":"ambient-test","worktree":format!("camp-{}",i/3)
                    }))
                    .unwrap()
                })
                .collect();
            let l = world::layout(&world::group(&members), 1200., 800.);
            let t = &l.projects[0];
            let plan = islands::island_plan(t, b, &biomes);
            let c = Colony::new(&t.project, biome, Habitat::project(t, &plan, biome), &cat);
            assert!((1..=4).contains(&c.critters.len()), "{biome} count {count}");
            assert!(c.critters.iter().all(|c| c.at.x.is_finite()));
        }
    }
}

#[test]
fn rebuilds_preserve_identity_clocks_and_seeded_phase() {
    let cat = Catalogue::bundled();
    let mut c = Colony::new("@hearth", "hearth", open_habitat(), &cat);
    for _ in 0..100 {
        c.step(0.08, &cat, true, false, 1., &[]);
    }
    let mut rebuilt = Colony::new("@hearth", "hearth", open_habitat(), &cat);
    rebuilt.preserve(&c, &cat);
    assert_eq!(snapshot(&c), snapshot(&rebuilt));
    for _ in 0..300 {
        c.step(0.08, &cat, true, false, 1., &[]);
        rebuilt.step(0.08, &cat, true, false, 1., &[]);
        assert_eq!(snapshot(&c), snapshot(&rebuilt));
    }
    let birds: Vec<_> = c.critters.iter().filter(|c| cat.creatures[c.species].behaviour == Behaviour::Percher).collect();
    assert_ne!(birds[0].phase, birds[1].phase);
    assert_ne!(birds[0].id, birds[1].id);
    let mut blocked = open_habitat();
    blocked.avoid.push(Rect { x: -200., y: -200., w: 400., h: 400. });
    let mut rehomed = Colony::new("@hearth", "hearth", blocked, &cat);
    rehomed.preserve(&c, &cat);
    assert!(rehomed.critters.is_empty(), "removed habitats release their residents");
}
