use companion_hub::{
    identity::{ALL, Field, Kind},
    islands::Catalogue,
    satellite::{Description, Family, contains_polygon},
    world::{Pt, Terrain},
};

fn selected() -> Vec<Kind> {
    let kinds: Vec<_> = ALL.iter().copied().filter(|k| std::env::var("IDENTITY_REVIEW").map_or(true, |id| id == k.id())).collect();
    assert!(!kinds.is_empty(), "unknown IDENTITY_REVIEW biome");
    kinds
}

#[test]
fn identities_keep_connected_nested_support_and_fixed_materials() {
    for kind in selected() {
        for seed in 0..20 {
            let d = Description::with_family(seed, Family::Shelf);
            let saved: Description = serde_json::from_str(&serde_json::to_string(&d).unwrap()).unwrap();
            assert_eq!(saved.profile_version, 1);
            let f = Field::new(kind, seed);
            let mut previous: Vec<[f64; 2]> = vec![];
            for r in (150..=750).step_by(17) {
                let r = r as f64;
                let t = Terrain { project: "review".into(), x: 0., y: 0., r, camps: vec![] };
                let outline = d.outline(&t, kind.id());
                for p in &previous {
                    assert!(contains_polygon(&outline, [r + p[0], r + p[1]]), "{} seed {seed}: non-nested growth", kind.id());
                }
                previous = outline.iter().map(|p| [(p[0] - r) * 0.999, (p[1] - r) * 0.999]).collect();
                for i in 0..64 {
                    let a = i as f64 * std::f64::consts::TAU / 64.;
                    let p = Pt { x: a.cos() * 65., y: a.sin() * 65. };
                    assert!(contains_polygon(&outline, [r + p.x, r + p.y]));
                    assert!(f.material(p) < 4);
                    assert_eq!(f.material(p), Field::new(kind, saved.seed).material(p));
                }
            }
        }
    }
}

#[test]
fn stable_habitats_and_authored_anchors_survive_extent_changes() {
    let cat = Catalogue::parse(include_str!("../../../assets/biomes.json")).unwrap();
    for kind in selected() {
        let b = cat.biomes.iter().find(|b| b.id == kind.id()).unwrap();
        for seed in 0..20 {
            let d = Description::with_family(seed, Family::Shelf);
            let field = Field::new(kind, seed);
            let t = Terrain { project: "review".into(), x: 0., y: 0., r: 420., camps: vec![] };
            let p = d.plan(&t, b, &cat);
            let bigger = d.plan(&Terrain { r: 650., ..t.clone() }, b, &cat);
            for a in &p.decorations {
                let at = Pt { x: a.placed.foot_x - t.r, y: a.placed.foot_y - t.r };
                if a.role != "landmark" {
                    assert!(field.flora(a.ecosystem_origin.as_deref().unwrap_or(&a.asset), at));
                }
                let b = bigger.decorations.iter().find(|v| v.zone == a.zone).expect("persistent inner plant");
                assert_eq!(
                    a.ecosystem_origin.as_deref().unwrap_or(&a.asset).replace("-mirror.png", ".png"),
                    b.ecosystem_origin.as_deref().unwrap_or(&b.asset).replace("-mirror.png", ".png")
                );
                assert!((at.x - (b.placed.foot_x - 650.)).abs() < 0.001);
                assert!((at.y - (b.placed.foot_y - 650.)).abs() < 0.001);
            }
            for e in field.edges(&p.outline, t.r) {
                assert!(e.asset.anchor.iter().all(|v| (0. ..=128.).contains(v)));
            }
        }
    }
}

#[test]
fn widest_actor_keeps_a_supported_route_to_occupied_clearings() {
    use companion_hub::{obstacles::ACTOR_CLEARANCE, world::Camp};
    for kind in selected() {
        for seed in 0..20 {
            let d = Description::with_family(seed, Family::Shelf);
            let angle = seed as f64 * 2.399963;
            let offset = [angle.cos() * 260., angle.sin() * 260.];
            for extent in (150..=750).step_by(23) {
                let r = extent as f64;
                let t = Terrain {
                    project: "occupied".into(),
                    x: 0.,
                    y: 0.,
                    r,
                    camps: vec![Camp {
                        path: "camp".into(),
                        name: "camp".into(),
                        x: r + offset[0],
                        y: r + offset[1],
                        r: 64. + (seed % 3) as f64 * 24.,
                        members: vec![],
                    }],
                };
                let outline = d.outline(&t, kind.id());
                for step in 0..=12 {
                    let t = step as f64 / 12.;
                    for direction in 0..12 {
                        let a = direction as f64 * std::f64::consts::TAU / 12.;
                        let p = [r + offset[0] * t + a.cos() * ACTOR_CLEARANCE, r + offset[1] * t + a.sin() * ACTOR_CLEARANCE];
                        assert!(contains_polygon(&outline, p), "{} seed {seed}, extent {extent}: occupied route lost support", kind.id());
                    }
                }
            }
        }
    }
}
