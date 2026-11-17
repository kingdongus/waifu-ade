//! Checks what this crate sends and reads against herdr-core's released API
//! schema (vendored from herdr-core `schema/released.openrpc.json` at 0.1.19).
//! When bumping the core: copy the new released schema next to it, point
//! `SCHEMA` at it, and run these tests.

use hc_client::{AttachParams, METHODS_USED};
use serde_json::Value;
use std::collections::BTreeSet;

const SCHEMA: &str = include_str!("../schema/hc-0.1.19.openrpc.json");

fn schema() -> Value {
    serde_json::from_str(SCHEMA).unwrap()
}

fn method<'a>(s: &'a Value, name: &str) -> &'a Value {
    s["methods"].as_array().unwrap().iter().find(|m| m["name"] == name).unwrap_or_else(|| panic!("schema has no method {name}"))
}

fn params(m: &Value) -> (BTreeSet<String>, BTreeSet<String>) {
    let mut all = BTreeSet::new();
    let mut required = BTreeSet::new();
    for p in m["params"].as_array().unwrap() {
        let n = p["name"].as_str().unwrap().to_string();
        if p["required"].as_bool().unwrap_or(false) {
            required.insert(n.clone());
        }
        all.insert(n);
    }
    (all, required)
}

#[test]
fn every_method_used_exists() {
    let s = schema();
    for m in METHODS_USED {
        if *m != "hello" {
            method(&s, m);
        }
    }
    assert!(s["info"]["description"].as_str().unwrap().contains("Protocol generation 1"));
}

#[test]
fn attach_params_match_schema() {
    let s = schema();
    let (all, required) = params(method(&s, "terminal.attach"));
    let sent: BTreeSet<String> = serde_json::to_value(AttachParams { caller: Some("t1".into()), ..Default::default() })
        .unwrap()
        .as_object()
        .unwrap()
        .keys()
        .cloned()
        .collect();
    assert!(sent.is_subset(&all), "unknown attach params: {:?}", sent.difference(&all).collect::<Vec<_>>());
    assert!(required.is_subset(&sent), "missing required attach params: {:?}", required.difference(&sent).collect::<Vec<_>>());
}

#[test]
fn terminal_record_fields_we_read_exist() {
    let s = schema();
    let props = s["components"]["schemas"]["Terminal"]["properties"].as_object().unwrap();
    for f in [
        "address",
        "labels",
        "argv",
        "cwd",
        "state",
        "created_ms",
        "cols",
        "rows",
        "name",
        "title",
        "status",
        "records",
        "reported",
        "turn",
        "parent",
        "reason",
        "exit_code",
        "finished_ms",
        "keep",
        "foreground",
    ] {
        assert!(props.contains_key(f), "Terminal.{f} not in schema");
    }
    let status = s["components"]["schemas"]["Status"]["properties"].as_object().unwrap();
    for f in ["state", "app", "kind", "msg", "progress"] {
        assert!(status.contains_key(f), "Status.{f} not in schema");
    }
}

#[test]
fn display_fields_exist() {
    let s = schema();
    let props = s["components"]["schemas"]["Display"]["properties"].as_object().unwrap();
    let ours: BTreeSet<&str> = ["fg", "bg", "cursor", "cell"].into();
    for f in ours {
        assert!(props.contains_key(f), "Display.{f} not in schema");
    }
}
