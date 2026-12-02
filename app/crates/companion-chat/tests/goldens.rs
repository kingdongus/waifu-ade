//! companion-chat against recorded results (app/fixtures/chat). They were recorded from the
//! JavaScript this crate was ported from; that code is gone, so they are regression fixtures.

use companion_chat::extras::{Roster, file_references, slash_matches};
use companion_chat::fx;
use companion_chat::layout::{self, ChatItem, Grid};
use companion_chat::portrait::{FaceInputs, face_word, portrait_state};
use companion_chat::text;
use companion_chat::time::turn_label;
use companion_state::{Face, Item, Part};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn golden(name: &str) -> Value {
    let p = dir().join("chat").join(format!("{name}.json"));
    serde_json::from_str(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display()))).unwrap()
}

/// Drops nulls and empty `segs` (JS writes `segs: []` on lines that have none), numbers by value.
fn norm(v: Value) -> Value {
    match v {
        Value::Object(m) => Value::Object(
            m.into_iter()
                .filter(|(k, v)| !v.is_null() && !(k == "segs" && v.as_array().is_some_and(|a| a.is_empty())))
                .map(|(k, v)| (k, norm(v)))
                .collect(),
        ),
        Value::Array(a) => Value::Array(a.into_iter().map(norm).collect()),
        Value::Number(n) => {
            // Round away float noise (JS and Rust do the same operations, but compare by value).
            let f = (n.as_f64().unwrap() * 1e9).round() / 1e9;
            serde_json::Number::from_f64(if f == 0.0 { 0.0 } else { f }).map(Value::Number).unwrap()
        }
        v => v,
    }
}

#[track_caller]
fn same(what: &str, ours: impl Serialize, theirs: &Value) {
    let (a, b) = (norm(serde_json::to_value(ours).unwrap()), norm(theirs.clone()));
    if a != b {
        panic!(
            "{what}: differs from the recorded result.\n--- recorded\n{}\n--- now\n{}",
            serde_json::to_string_pretty(&b).unwrap(),
            serde_json::to_string_pretty(&a).unwrap()
        );
    }
}

#[test]
fn prompt_transforms() {
    for case in golden("transforms").as_array().unwrap() {
        let input = case["input"].as_str().unwrap();
        same(&format!("cleanUserText({input:?})"), text::clean_user_text(input), &case["cleanUserText"]);
        same(&format!("relayMessage({input:?})"), text::relay_message(input), &case["relayMessage"]);
        same(&format!("splitImagePrompt({input:?})"), text::split_image_prompt(input), &case["splitImagePrompt"]);
    }
    let img = companion_state::ImageAttachment {
        path: "/a/attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png".into(),
        preview: "x".into(),
        width: None,
        height: None,
        number: None,
    };
    same("imagePrompt", text::image_prompt("hi", &[img]), &golden("imagePrompt"));
}

#[test]
fn prompts_as_the_chat_shows_them() {
    let expected = golden("parsedPrompts");
    let base = serde_json::json!({"v":2,"ts":1,"terminal":"t1","character":"miso","spawn":"s","parts":[]});
    for want in expected.as_array().unwrap() {
        // Rebuild the raw log line the generator fed in, then run our pipeline.
        let mut raw = base.clone();
        for k in ["kind", "id", "agent"] {
            raw[k] = want[k].clone();
        }
        let id = want["id"].as_str().unwrap();
        let input: Item = if id == "say" {
            serde_json::from_value(want.clone()).unwrap()
        } else {
            let envelope = golden("transforms")[id[1..].split('-').next().unwrap().parse::<usize>().unwrap_or(0)]["input"].clone();
            let text = if id == "with-sender" { Value::from("x") } else { envelope };
            raw["raw"] = text.clone();
            raw["text"] = text;
            if id == "with-sender" {
                raw["sender"] = serde_json::json!({"terminal":"t2","character":"mina"});
            }
            serde_json::from_value(raw).unwrap()
        };
        same(&format!("parseItems → {id}"), text::display_item(input), want);
    }
}

#[test]
fn faces() {
    let face = |s: Option<&str>| match s {
        Some("working") => Some(Face::Working),
        Some("error") => Some(Face::Error),
        _ => None,
    };
    let cases = golden("portrait");
    for c in cases.as_array().unwrap() {
        let got = portrait_state(FaceInputs {
            word: c["word"].as_str(),
            report: c.get("report").and_then(Value::as_str),
            agent: c["agent"].as_str(),
            file_status: face(c["fileStatus"].as_str()),
            typing: c["typing"].as_bool().unwrap(),
            linger: c["linger"].as_bool().unwrap(),
            asking: c["asking"].as_bool().unwrap(),
        });
        assert_eq!(face_word(got), c["out"].as_str().unwrap(), "{c}");
    }
    assert_eq!(cases.as_array().unwrap().len(), 7 * 4 * 3 * 2 * 2 * 2 + 1);
}

#[test]
fn effects() {
    for c in golden("fx").as_array().unwrap() {
        let got = fx::letter(c["fx"].as_str().unwrap(), c["i"].as_u64().unwrap() as usize, c["t"].as_f64(), c["size"].as_f64().unwrap());
        same(&format!("fxLetter {c}"), got, &c["out"]);
    }
}

#[test]
fn turn_labels() {
    for c in golden("turnLabels").as_array().unwrap() {
        assert_eq!(turn_label(c["ts"].as_u64().unwrap(), c["now"].as_u64().unwrap(), 0), c["out"].as_str().unwrap());
    }
}

/// The generator's deterministic proportional measure.
fn width(c: char) -> f64 {
    let cp = c as u32;
    if cp == 0x200c {
        0.0
    } else if cp == 32 {
        4.0
    } else {
        (5 + cp % 4 + if cp > 0x2e80 { 6 } else { 0 }) as f64
    }
}

fn measure(s: &str) -> f64 {
    s.chars().map(width).sum()
}

fn measure_small(s: &str) -> f64 {
    measure(s) * 13.0 / 16.0
}

fn grid(stage: bool, shape: Option<fn(&str) -> String>) -> Grid<'static> {
    Grid {
        size: 16.0,
        small: 13.0,
        line_h: 23.0,
        small_line_h: 18.0,
        portrait_box: 204.0,
        small_box: 108.0,
        small_side: 96.0,
        text_width: 260.0,
        you_width: 200.0,
        measure: &measure,
        measure_small: &measure_small,
        text_pad: 24.0,
        plate_h: 29.0,
        block_gap: 12.0,
        head_gap: 21.0,
        indent_step: measure("    "),
        cell_pad: 8.0,
        you_pad: 12.0,
        sep_h: 29.0,
        gap: 8.0,
        stage,
        shape,
        newest_id: "m2".into(),
        now_ms: 1_794_249_000_000,
        utc_offset_min: 0,
    }
}

/// The generator's inputs: fixture items plus extras (JS objects without v/text).
fn layout_items() -> Vec<ChatItem> {
    let fixture: Vec<Item> = serde_json::from_str(&std::fs::read_to_string(dir().join("expected/items-t1.json")).unwrap()).unwrap();
    let now = 1_794_249_000_000u64;
    let say = |id: &str, blocks: Value| {
        let mut v = serde_json::json!({"v":2,"kind":"say","id":id,"ts":now,"text":"","parts":[{"t":"say","s":"x"}]});
        if !blocks.is_null() {
            v["blocks"] = blocks;
        }
        v
    };
    let mut extra: Vec<Value> = vec![
        say("long", serde_json::json!([{"t":"p","spans":[{"s": format!("{} tail", "a".repeat(140))}]}])),
        say("cjk", serde_json::json!([{"t":"p","spans":[{"s":"漢字かな交じり文 with fifty-five office affairs"}]}])),
        say(
            "wide-table",
            serde_json::json!([{"t":"table","header":true,"rows":[[[{"s":"a very long header cell"}],[{"s":"another long header cell"}],[{"s":"third"}]],[[{"s":"1"}],[{"s":"2"}],[{"s":"3"}]]]}]),
        ),
        say(
            "fx-wrap",
            serde_json::json!([{"t":"p","spans":[{"s":"so "},{"s":"very very happy to help you today","k":"fx","fx":"wave"},{"s":" ok"}]}]),
        ),
        serde_json::json!({"v":2,"kind":"say","id":"parts-only","ts":now,"face":"idle","text":"","parts":[{"t":"say","s":"first line\n\nsecond line"},{"t":"stage","s":"nods"}]}),
        serde_json::json!({"v":2,"kind":"you","id":"multi","ts":now,"text":"","parts":[{"t":"say","s":"line one\n    indented line that goes on and on past the edge\n\tand a tab"}]}),
        serde_json::json!({"v":2,"kind":"you","id":"pending","text":"","parts":[{"t":"say","s":"on its way"}],"attachments":[{"path":"/x.png","preview":"x.png"}]}),
        say("with-activity", Value::Null),
    ];
    extra[7]["activity"] = serde_json::json!([{"id":"a","tool":"Bash","summary":"ls","outcome":"returned"}]);
    let mut items: Vec<ChatItem> = fixture.into_iter().map(ChatItem::new).collect();
    for v in extra {
        let pending = v["id"] == "pending";
        let mut ci = ChatItem::new(serde_json::from_value(v).unwrap());
        ci.pending = pending;
        items.push(ci);
    }
    items
}

#[test]
fn layout_matches_the_mod() {
    let g = golden("layout");
    let items = layout_items();
    same("layoutRows", layout::layout_rows(&items, &grid(true, None)), &g["rows"]);
    same(
        "layoutRows (no stage directions)",
        layout::layout_rows(&items[items.len() - 4..items.len() - 3], &grid(false, None)),
        &g["noStage"],
    );
    let cjk = items.iter().position(|i| i.item.id == "cjk").unwrap();
    same(
        "layoutRows (ligatures broken)",
        layout::layout_rows(&items[cjk..cjk + 1], &grid(true, Some(layout::break_ligatures))),
        &g["ligatures"],
    );
}

#[test]
fn typewriter_matches_the_mod() {
    let t = golden("typewriter");
    let items = layout_items();
    let lines = layout::layout_rows(&items[2..3], &grid(true, None)).remove(0).lines;
    assert_eq!(layout::lines_length(&lines), t["length"].as_u64().unwrap() as usize);
    for v in t["visible"].as_array().unwrap() {
        let n = v["n"].as_u64().unwrap() as usize;
        same(&format!("visibleRich({n})"), layout::visible_rich(&lines, n), &v["lines"]);
    }
    let parts = vec![Part::Say { s: "first line\n\nsecond line".into() }, Part::Stage { s: "nods".into() }];
    same("partsToBlocks", layout::parts_to_blocks(&parts), &golden("partsToBlocks"));
    assert_eq!(layout::typewriter_step(1000, 45.0, 40.0, 4000.0), 10);
    assert_eq!(layout::typewriter_step(10, 45.0, 40.0, 4000.0), 2);
}

#[test]
fn slash_commands_and_file_refs() {
    let s = golden("slash");
    same("slash claude", slash_matches("claude", "/"), &s["claude"]);
    same("slash codex", slash_matches("codex", "/"), &s["codex"]);
    same("slash /co", slash_matches("claude", "/co"), &s["filtered"]);
    same("slash with space", slash_matches("claude", "/co x"), &s["none"]);
    for c in golden("fileRefs").as_array().unwrap() {
        let text = c["text"].as_str().unwrap();
        same(&format!("fileReferences({text:?})"), file_references(text), &c["refs"]);
    }
}

#[test]
fn roster_parses() {
    let r = Roster::parse(&std::fs::read_to_string(dir().join("../assets/roster.json")).unwrap()).unwrap();
    assert!(r.characters.len() >= 20);
    let miso = &r.characters["miso"];
    assert_eq!(miso.walk_size, 72., "existing roster entries default to the original canvas");
    for id in ["nyalathotep", "shub-niggurath", "azathoth", "yog-sothoth", "cthuga", "gathanothoa"] {
        assert_eq!(r.characters[id].walk_size, 136., "128px source art plus padding at full scale");
    }
    assert!(miso.plate.starts_with('#') && miso.has_frame("idle"));
    let (family, size, _) = companion_chat::extras::box_font(Some(miso), 1.0);
    assert!(!family.is_empty() && size > 0.0);
}
