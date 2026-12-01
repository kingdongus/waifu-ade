//! companion-hub against recorded results (app/fixtures/hub). They were recorded from the
//! JavaScript this crate was ported from; that code is gone, so they are regression fixtures.

use companion_hub::islands::{Catalogue, island_plan, scenery_contact};
use companion_hub::js::hash_seed;
use companion_hub::mail::{self, Anchor, MailState, Party};
use companion_hub::panels::{Completion, QuestLite, completions, leaderboard, quest_preview};
use companion_hub::scene::{WalkBounds, Walker, inside_arena, interstice_frame};
use companion_hub::world::{self, Camera, Member, Pt, Terrain, Viewport, WindowBox, clamp_window, worktree_label};
use serde::Serialize;
use serde_json::{Value, json};
use std::path::PathBuf;

fn app() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn golden(name: &str) -> Value {
    serde_json::from_str(&std::fs::read_to_string(app().join("fixtures/hub").join(format!("{name}.json"))).unwrap()).unwrap()
}

fn catalogue() -> Catalogue {
    Catalogue::parse(&std::fs::read_to_string(app().join("assets/biomes.json")).unwrap()).unwrap()
}

/// Nulls dropped; numbers compared to 1e-9 relative (JS and Rust run the same operations).
fn norm(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, norm(v))).collect()),
        Value::Array(a) => Value::Array(a.into_iter().map(norm).collect()),
        Value::Number(n) => {
            let f = n.as_f64().unwrap();
            let r = if f == 0.0 { 0.0 } else { (f * 1e9).round() / 1e9 };
            serde_json::Number::from_f64(r).map(Value::Number).unwrap()
        }
        v => v,
    }
}

/// The first place two values differ, for readable failures.
fn diff(a: &Value, b: &Value, path: &str) -> Option<String> {
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys()) {
                if let Some(d) = diff(x.get(k).unwrap_or(&Value::Null), y.get(k).unwrap_or(&Value::Null), &format!("{path}.{k}")) {
                    return Some(d);
                }
            }
            None
        }
        (Value::Array(x), Value::Array(y)) => {
            if x.len() != y.len() {
                return Some(format!("{path}: length JS {} vs Rust {}", x.len(), y.len()));
            }
            x.iter().zip(y).enumerate().find_map(|(i, (p, q))| diff(p, q, &format!("{path}[{i}]")))
        }
        // Numbers agree within 1e-9 (relative for large ones), as the TS check does: rounding both to nine
        // decimals alone splits values a hair apart that straddle a rounding step.
        (Value::Number(x), Value::Number(y)) => {
            let (x, y) = (x.as_f64().unwrap_or(f64::NAN), y.as_f64().unwrap_or(f64::NAN));
            ((x - y).abs() > 1e-9 * f64::max(1.0, f64::max(x.abs(), y.abs()))).then(|| format!("{path}: JS {x} vs Rust {y}"))
        }
        _ if a == b => None,
        _ => Some(format!("{path}: JS {a} vs Rust {b}")),
    }
}

#[track_caller]
fn same(what: &str, ours: impl Serialize, theirs: &Value) {
    let (a, b) = (norm(theirs.clone()), norm(serde_json::to_value(ours).unwrap()));
    if let Some(d) = diff(&a, &b, what) {
        panic!("{d}");
    }
}

fn demo(n: usize) -> Vec<Member> {
    let chars = ["soleil", "miso", "maurice", "mina", "vera", "boggi", "marina"];
    let states = ["working", "blocked", "idle"];
    (0..n)
        .map(|i| Member {
            character: chars[i % 7].into(),
            terminal: format!("t{}", i + 1),
            spawn: "demo".into(),
            project: if i < 3 { "/demo/Atlas" } else { "/demo/Garden" }.into(),
            worktree: if i < 3 { format!("/demo/Atlas/{}", if i == 2 { "docs" } else { "main" }) } else { "/demo/Garden/main".into() },
            name: if i == 2 { "Documentation".into() } else { String::new() },
            state: Some(states[i % 3].into()),
            news: false,
            parent: String::new(),
            agent: String::new(),
        })
        .collect()
}

fn member_sets() -> Vec<(&'static str, Vec<Member>)> {
    let mut big = demo(7);
    for i in 0..6 {
        big.push(Member {
            character: "miso".into(),
            terminal: format!("t9{i}"),
            spawn: "s".into(),
            project: format!("/w/p{}", i % 3),
            worktree: format!("/w/p{}/quest-fix-the-thing-{:08x}", i % 3, i * 7919),
            name: String::new(),
            state: Some("idle".into()),
            news: false,
            parent: String::new(),
            agent: String::new(),
        });
    }
    vec![("demo", demo(5)), ("big", big), ("single", demo(1))]
}

#[test]
fn camera() {
    let g = golden("camera");
    let cam = Camera { x: -16.0, y: -16.0, zoom: 1.0 };
    let v = Viewport { width: 1180.0, height: 760.0 };
    same("zoomIn", cam.zoomed(1.44, Pt { x: 300.0, y: 200.0 }), &g["zoomIn"]);
    same("zoomClamp", cam.zoomed(9.0, Pt { x: 0.0, y: 0.0 }), &g["zoomClamp"]);
    same("fit", Camera::fit(1500.0, 900.0, v), &g["fit"]);
    same("fitTiny", Camera::fit(9000.0, 9000.0, v), &g["fitTiny"]);
    same("constrain", Camera { x: 99999.0, y: -99999.0, zoom: 0.5 }.constrained(1500.0, 900.0, v), &g["constrain"]);
    let c = Camera { x: 120.0, y: -40.0, zoom: 1.3 };
    for (i, reduced) in [false, true].into_iter().enumerate() {
        let (x, y, scale) = c.depth(0.2, reduced);
        same("depth", json!({"x": x, "y": y, "scale": scale}), &g["depth"][i]);
    }
    let c2 = Camera { x: 5.0, y: 6.0, zoom: 2.0 };
    same("world", c2.world_point(Pt { x: 10.0, y: 20.0 }), &g["world"]);
    same("screen", c2.screen_point(Pt { x: 10.0, y: 20.0 }), &g["screen"]);
    let island = |x: f64| Terrain { project: String::new(), x, y: 100.0, r: 50.0, camps: vec![] };
    assert_eq!(json!([cam.island_visible(&island(100.0), v), cam.island_visible(&island(3000.0), v)]), g["visible"]);
}

#[test]
fn layouts() {
    let g = golden("layouts");
    for (name, members) in member_sets() {
        for w in [900.0, 1500.0] {
            let key = format!("{name}@{w}");
            let groups = world::group(&members);
            let gs: Vec<Value> = groups
                .iter()
                .map(|g| json!({"project": g.project, "camps": g.camps.iter().map(|c| json!({"path": c.path, "name": c.name, "members": c.members.iter().map(|m| m.terminal.clone()).collect::<Vec<_>>()})).collect::<Vec<_>>()}))
                .collect();
            same(&format!("{key}.groups"), gs, &g[&key]["groups"]);
            same(&format!("{key}.layout"), world::layout(&groups, w, 650.0), &g[&key]["layout"]);
        }
    }
}

#[test]
fn labels() {
    let g = golden("labels");
    for pair in g["worktree"].as_array().unwrap() {
        assert_eq!(worktree_label(pair[0].as_str().unwrap()), pair[1].as_str().unwrap());
    }
    for row in g["state"].as_array().unwrap() {
        let status = world::Status::of(row[0].as_str(), row[1].as_bool().unwrap());
        let (word, color) = (status.pill(), status.color());
        assert_eq!(word, row[2][0].as_str().unwrap(), "{row}");
        assert_eq!(format!("#{color:06x}"), row[2][1].as_str().unwrap(), "{row}");
    }
    same("clamp0", clamp_window(WindowBox { x: 5000.0, y: -10.0, w: 100.0, h: 9000.0 }, 1200.0, 800.0, None), &g["clamp"][0]);
    same("clamp1", clamp_window(WindowBox { x: 10.0, y: 790.0, w: 620.0, h: 520.0 }, 1200.0, 800.0, Some(46.0)), &g["clamp"][1]);
}

#[test]
fn biome_choice_and_hash() {
    let cat = catalogue();
    for row in golden("biomeFor").as_array().unwrap() {
        let p = row[0].as_str().unwrap();
        assert_eq!(cat.biome_for(p, None).id, row[1].as_str().unwrap(), "{p}");
        assert_eq!(hash_seed(p) as u64, row[2].as_u64().unwrap(), "{p}");
    }
}

fn terrain(v: &Value) -> Terrain {
    Terrain {
        project: v["project"].as_str().unwrap().into(),
        x: 0.0,
        y: 0.0,
        r: v["r"].as_f64().unwrap(),
        camps: v["camps"]
            .as_array()
            .unwrap()
            .iter()
            .map(|c| world::Camp {
                path: c["path"].as_str().unwrap().into(),
                name: String::new(),
                x: c["x"].as_f64().unwrap(),
                y: c["y"].as_f64().unwrap(),
                r: c["r"].as_f64().unwrap(),
                members: vec![],
            })
            .collect(),
    }
}

#[test]
fn islands_grow_the_same() {
    let cat = catalogue();
    for case in golden("islands").as_array().unwrap() {
        let t = terrain(&case["terrain"]);
        let biome = cat.biomes.iter().find(|b| b.id == case["biome"].as_str().unwrap()).unwrap();
        let plan = island_plan(&t, biome, &cat);
        let contacts: Vec<_> = plan.decorations.iter().map(scenery_contact).collect();
        let mut ours = serde_json::to_value(&plan).unwrap();
        ours["contacts"] = serde_json::to_value(contacts).unwrap();
        same(&format!("{}({})", biome.id, t.project), ours, &case["plan"]);
    }
}

#[test]
fn ground_alone() {
    let cat = catalogue();
    let t = terrain(&golden("islands")[0]["terrain"]);
    let volcano = cat.biomes.iter().find(|b| b.id == "volcano").unwrap();
    same("groundPlan(volcano)", companion_hub::islands::ground_plan(&t, volcano, &cat), &golden("groundAlone"));
}

#[test]
fn interstice() {
    for case in golden("interstice").as_array().unwrap() {
        let camera: Camera = serde_json::from_value(case["camera"].clone()).unwrap();
        let v: Viewport = serde_json::from_value(case["viewport"].clone()).unwrap();
        let frame = interstice_frame(&camera, v, case["seconds"].as_f64().unwrap(), case["reduced"].as_bool().unwrap());
        same("intersticeFrame", frame, &case["frame"]);
    }
}

#[test]
fn walking() {
    let bounds: WalkBounds = serde_json::from_str(&std::fs::read_to_string(app().join("assets/walk-bounds.json")).unwrap()).unwrap();
    let mut w = Walker {
        seed: 12345,
        x: 40.0,
        y: 50.0,
        direction: "down".into(),
        elapsed: 300.0,
        character: "miso".into(),
        target: None,
        bounce: 0.0,
    };
    let trail: Vec<Value> = (0..300)
        .map(|i| {
            w.step(&bounds, 260.0, 260.0, if i % 7 == 0 { 0.2 } else { 0.08 }, i >= 280);
            json!({"x": w.x, "y": w.y, "direction": w.direction, "elapsed": w.elapsed, "target": w.target})
        })
        .collect();
    same("walk", trail, &golden("walk"));
    for row in golden("arena").as_array().unwrap() {
        assert_eq!(inside_arena(row[0].as_f64().unwrap(), row[1].as_f64().unwrap(), 260.0, 260.0), row[2].as_bool().unwrap(), "{row}");
    }
}

#[test]
fn mail_flights() {
    let g = golden("mail");
    let c = &g["constants"];
    assert_eq!((c["fresh"].as_f64(), c["launch"].as_f64(), c["glow"].as_f64()), (Some(mail::FRESH), Some(mail::LAUNCH), Some(mail::GLOW)));
    assert_eq!(
        (c["minimum"].as_f64(), c["maximum"].as_f64(), c["active"].as_u64(), c["queued"].as_u64()),
        (Some(mail::MINIMUM), Some(mail::MAXIMUM), Some(mail::ACTIVE as u64), Some(mail::QUEUED as u64))
    );
    let member = |t: &str, s: &str, ch: &str| Member {
        terminal: t.into(),
        spawn: s.into(),
        character: ch.into(),
        state: None,
        news: false,
        project: "/p".into(),
        worktree: "/p/w".into(),
        name: String::new(),
        parent: String::new(),
        agent: String::new(),
    };
    let members = [member("t1", "sun", "soleil"), member("t2", "jade", "mina")];
    let from = json!({"terminal":"t1","spawn":"sun","character":"soleil"});
    let to = json!({"terminal":"t2","spawn":"jade","character":"mina"});
    let event = |id: &str, ts: f64, f: &Value, t: &Value| json!({"id": id, "ts": ts, "from": f, "to": t});
    let snap = |st: &MailState| json!({"since": st.since, "seen": st.seen, "pending": st.pending.iter().map(|e| e.id.clone()).collect::<Vec<_>>(), "active": st.active});
    let steps = g["steps"].as_array().unwrap();
    let mut i = 0;
    let mut next = |label: &str| {
        let s = &steps[i];
        assert_eq!(s[0].as_str(), Some(label), "golden step order");
        i += 1;
        s.clone()
    };
    let mut s1 = MailState::new(1000.0);
    let mut other_from = from.clone();
    other_from["spawn"] = json!("other");
    let mut wrong_to = to.clone();
    wrong_to["character"] = json!("miso");
    mail::receive(
        &mut s1,
        &[
            event("old", 999.0, &from, &to),
            json!({"id":"human","ts":1100,"from":null,"to":to}),
            event("self", 1100.0, &from, &from),
            event("reused", 1100.0, &other_from, &to),
            event("wrong-face", 1100.0, &from, &wrong_to),
            event("one", 1100.0, &from, &to),
            event("one", 1100.0, &from, &to),
        ],
        &members,
        1200.0,
    );
    same("receive filtered", snap(&s1), &next("filtered")[1]);
    mail::receive(&mut s1, &[event("one", 1100.0, &from, &to)], &members, 1200.0);
    same("receive duplicate", snap(&s1), &next("duplicate")[1]);
    let mut restarted = MailState::new(1201.0);
    mail::receive(&mut restarted, &[event("one", 1100.0, &from, &to)], &members, 1300.0);
    same("receive restarted", snap(&restarted), &next("restarted")[1]);
    let burst: Vec<Value> = (0..100).map(|k| event(&format!("burst-{k}"), 1100.0, &from, &to)).collect();
    mail::receive(&mut s1, &burst, &members, 1300.0);
    same("receive burst", snap(&s1), &next("burst")[1]);
    let anchor =
        |p: &Party| Some(Anchor { x: if p.terminal == "t1" { 10.0 } else { 300.0 }, y: 100.0, w: 32.0, h: 40.0, color: "#ffffff".into() });
    let step = next("advance");
    assert_eq!(mail::advance(&mut s1, &anchor, 1300.0), step[1].as_bool().unwrap());
    same("advance", snap(&s1), &step[2]);
    for t in [1300.0, 1500.0, 1900.0, 2600.0] {
        for reduced in [false, true] {
            let label = format!("frame@{t}{}", if reduced { "r" } else { "" });
            same(&label, mail::frame(&s1, &anchor, t, reduced), &next(&label)[1]);
        }
    }
    let step = next("expired");
    assert_eq!(mail::advance(&mut s1, &anchor, 20000.0), step[1].as_bool().unwrap());
    same("expired", snap(&s1), &step[2]);
    // a moving recipient
    let mut s2 = MailState::new(1000.0);
    let target = std::cell::Cell::new(400.0);
    let anchor2 = |p: &Party| {
        Some(Anchor { x: if p.terminal == "t1" { 0.0 } else { target.get() }, y: 100.0, w: 32.0, h: 40.0, color: "#abcdef".into() })
    };
    mail::receive(&mut s2, &[event("one", 1100.0, &from, &to)], &members, 1200.0);
    mail::advance(&mut s2, &anchor2, 1200.0);
    let f = s2.active[0].clone();
    let (arrival, mid) = (f.at + mail::LAUNCH + f.duration, f.at + mail::LAUNCH + f.duration / 2.0);
    same("moving:start", mail::frame(&s2, &anchor2, 1200.0, false), &next("moving:start")[1]);
    same("moving:mid", mail::frame(&s2, &anchor2, mid, false), &next("moving:mid")[1]);
    target.set(450.0);
    same("moving:mid-moved", mail::frame(&s2, &anchor2, mid, false), &next("moving:mid-moved")[1]);
    same("moving:arrival", mail::frame(&s2, &anchor2, arrival, false), &next("moving:arrival")[1]);
    same("moving:reduced", mail::frame(&s2, &anchor2, mid, true), &next("moving:reduced")[1]);
    let step = next("moving:gone");
    assert_eq!(mail::advance(&mut s2, &anchor2, arrival + mail::GLOW), step[1].as_bool().unwrap());
    same("moving:gone", mail::frame(&s2, &anchor2, arrival + mail::GLOW, false), &step[2]);
    // art geometry
    assert_eq!((mail::letter_size(0.29), mail::letter_size(1.0), mail::letter_size(2.0)), (16.0, 32.0, 48.0));
}

#[test]
fn leaderboard_and_previews() {
    let g = golden("leaderboard");
    let quests: Vec<QuestLite> = serde_json::from_value(g["quests"].clone()).unwrap();
    let groups = completions(&quests);
    same("completions", &groups, &g["completions"]);
    same("leaderboard", leaderboard(&groups), &g["rows"]);
    let summary: Vec<Completion> = serde_json::from_value(json!([{"character":"miso","project":"/a","count":3,"effort":[6,2],"impact":[0,0]},{"character":"mina","project":"/a","count":3,"effort":[3,1],"impact":[0,0]}])).unwrap();
    same("leaderboard from the helper's summary", leaderboard(&summary), &g["fromSummary"]);
    for case in golden("questPreview").as_array().unwrap() {
        let text = case[0].as_str().unwrap();
        let (columns, max_lines) = (case[1].as_u64().unwrap() as usize, case[2].as_u64().unwrap() as usize);
        same(&format!("questPreview({text:?}, {columns}, {max_lines})"), quest_preview(text, columns, max_lines), &case[3]);
    }
}
