//! The contract test: app/fixtures/state/ was written by the TS store
//! (scripts/build-state-fixtures.ts) and expected/ is what the TS readers
//! return for it. Reading state/ here must produce the same values. A field
//! the TS side added that these types don't know shows up as a missing key.

use companion_state::*;
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn state() -> StateDir {
    StateDir::new(fixtures().join("state"))
}

fn expected(name: &str) -> Value {
    let p = fixtures().join("expected").join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}

/// Drops nulls (TS omits what Rust writes as None) and compares numbers by value.
fn normalize(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(m.into_iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k, normalize(v))).collect()),
        Value::Array(a) => Value::Array(a.into_iter().map(normalize).collect()),
        Value::Number(n) => serde_json::Number::from_f64(n.as_f64().unwrap()).map(Value::Number).unwrap(),
        v => v,
    }
}

#[track_caller]
fn same(name: &str, ours: impl Serialize) {
    let ours = normalize(serde_json::to_value(ours).unwrap());
    let theirs = normalize(expected(name));
    if ours != theirs {
        panic!(
            "{name}: Rust read differs from TS.\n--- TS (expected)\n{}\n--- Rust\n{}",
            serde_json::to_string_pretty(&theirs).unwrap(),
            serde_json::to_string_pretty(&ours).unwrap()
        );
    }
}

#[test]
fn chat_logs() {
    let s = state();
    same("items-t1", s.read_items("t1"));
    same("items-t2", s.read_items("t2")); // v1 line upgraded, broken line skipped
    same("items-vps__t7", s.read_items("vps/t7")); // remote address → vps__t7.jsonl

    let items = s.read_items("t1");
    let m2 = items.iter().find(|i| i.id == "m2").unwrap();
    let kinds: Vec<&str> = m2
        .blocks
        .as_ref()
        .unwrap()
        .iter()
        .map(|b| match b {
            Block::P { .. } => "p",
            Block::H { .. } => "h",
            Block::Li { .. } => "li",
            Block::Table { .. } => "table",
            Block::Stage { .. } => "stage",
            Block::Code { .. } => "code",
        })
        .collect();
    assert_eq!(kinds, ["h", "p", "li", "li", "table", "code"]);
    assert_eq!(items[3].sender.as_ref().unwrap().character.as_deref(), Some("mina"));
}

#[test]
fn records() {
    let s = state();
    same("status-t1", s.read_status("t1").unwrap());
    assert_eq!(s.read_status("t1").unwrap().status, Face::Blocked);
    same("spawns", s.list_spawns());
    let mina = s.read_spawn("t2").unwrap();
    assert_eq!(mina.parent, Some(SessionRef { terminal: "t1".into(), spawn: "s-miso".into() }));
    same("ask-t1", s.read_ask("t1").unwrap());
    same("ask-t2", s.read_ask("t2").unwrap());
    same("subagents-t1", s.read_subagents("t1").unwrap());
    same("vitals-t1", s.read_vitals("t1").unwrap());
    same("vitals-t2", s.read_vitals("t2").unwrap());
    same("relay-events", s.read_relay_events());
    assert!(s.read_status("t404").is_none());
}

#[test]
fn quest_board() {
    let b = state().read_board().unwrap();
    same("board", &b);
    assert_eq!(b.quests[0].effort, Estimate::Level(2));
    assert_eq!(b.quests[0].impact, Estimate::Unknown("unknown".into()));
    assert_eq!(b.quests[0].attempts[0].gate_pid, Some(4242));
}

#[test]
fn legacy_quest_estimates_do_not_break_the_board() {
    let mut data = expected("board");
    let original = data["quests"][0].clone();
    let quests = data["quests"].as_array_mut().unwrap();
    for field in ["effort", "impact"] {
        let mut legacy = original.clone();
        legacy.as_object_mut().unwrap().remove(field);
        quests.push(legacy);
    }
    let mut legacy = original.clone();
    legacy.as_object_mut().unwrap().remove("effort");
    legacy.as_object_mut().unwrap().remove("impact");
    quests.push(legacy);
    let board: Board = serde_json::from_value(data).unwrap();
    let end = board.quests.len();
    assert_eq!(board.quests[0].effort, Estimate::Level(2));
    assert_eq!(board.quests[end - 3].effort, Estimate::default());
    assert_eq!(board.quests[end - 2].impact, Estimate::default());
    assert_eq!(board.quests[end - 1].effort, Estimate::default());
    assert_eq!(board.quests[end - 1].impact, Estimate::default());
    assert_eq!(board.quests[end - 1].title, board.quests[0].title);
    assert_eq!(board.quests[end - 1].attempts, board.quests[0].attempts);
}

#[test]
fn constants_and_written_formats() {
    let c = expected("constants");
    assert_eq!(c["ALIVE_MS"].as_u64(), Some(ALIVE_MS));
    assert_eq!(c["KEEP_ITEMS"].as_u64(), Some(KEEP_ITEMS as u64));
    let labels = c["LABEL"].as_object().unwrap();
    // hc-client's companion labels must be exactly the TS ones (see hc_client::types::label).
    let want = ["character", "spawn", "agent", "worktree", "project", "branch", "parent", "locked", "rested"];
    assert_eq!(labels.len(), want.len(), "TS added or removed a companion label: {labels:?}");
    for k in want {
        assert_eq!(labels[k], format!("companion.{k}"));
    }

    // An answer written here is byte-identical to the chat box's.
    let dir = StateDir::new(std::env::temp_dir().join(format!("cs-fixture-{}", std::process::id())));
    dir.write_answer("req-42", &Answer::allow()).unwrap();
    assert_eq!(std::fs::read_to_string(dir.answer_path("req-42")).unwrap(), expected("answer-allow").as_str().unwrap());
    let _ = std::fs::remove_dir_all(dir.path());

    // The heartbeat fixture is the box's format: a bare millisecond timestamp.
    let beat: u64 = std::fs::read_to_string(fixtures().join("state/alive/t1")).unwrap().parse().unwrap();
    assert!(state().box_is_open("t1", beat + 1));
}
