//! A live view of the core's terminals: a subscription snapshot kept current
//! by its events, applied as herdr-core's schema/README.md "Events" table says.

use crate::client::EventMsg;
use crate::types::{Status, Terminal};
use serde_json::Value;
use std::collections::BTreeMap;

/// What an applied message changed, for consumers that redraw selectively.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    /// Nothing visible (heartbeat, stale or unknown event).
    None,
    Added(String),
    Updated(String),
    Removed(String),
    /// A whole new snapshot (`missed`): redraw everything.
    Reset,
    /// An API document changed (`doc` event): its name and version.
    Doc {
        name: String,
        version: u64,
    },
}

#[derive(Debug, Default, Clone)]
pub struct TerminalTable {
    seq: u64,
    terminals: BTreeMap<String, Terminal>,
}

impl TerminalTable {
    pub fn from_snapshot(seq: u64, terminals: Vec<Terminal>) -> Self {
        let mut t = TerminalTable::default();
        t.reset(seq, terminals);
        t
    }

    fn reset(&mut self, seq: u64, terminals: Vec<Terminal>) {
        self.seq = seq;
        self.terminals = terminals.into_iter().map(|t| (t.address.clone(), t)).collect();
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    pub fn get(&self, address: &str) -> Option<&Terminal> {
        self.terminals.get(address)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Terminal> {
        self.terminals.values()
    }

    /// Live terminals carrying companion labels.
    pub fn companions(&self) -> impl Iterator<Item = &Terminal> {
        self.iter().filter(|t| t.is_live() && t.companion().is_some())
    }

    pub fn apply(&mut self, msg: &EventMsg) -> Change {
        match msg {
            EventMsg::Missed { seq, terminals } => {
                self.reset(*seq, terminals.clone());
                Change::Reset
            }
            EventMsg::Heartbeat { .. } | EventMsg::Closed => Change::None,
            EventMsg::Event { seq, kind, terminal, data } => {
                if *seq <= self.seq {
                    return Change::None; // already in the snapshot
                }
                self.seq = *seq;
                self.apply_event(kind, terminal, data)
            }
        }
    }

    fn apply_event(&mut self, kind: &str, address: &str, data: &Value) -> Change {
        let record = |v: &Value| serde_json::from_value::<Terminal>(v.clone()).ok();
        match kind {
            "created" | "restarted" => match record(data) {
                Some(t) => {
                    let existed = self.terminals.insert(address.to_string(), t).is_some();
                    if existed { Change::Updated(address.into()) } else { Change::Added(address.into()) }
                }
                None => Change::None,
            },
            "removed" => match self.terminals.remove(address) {
                Some(_) => Change::Removed(address.into()),
                None => Change::None,
            },
            "doc" => Change::Doc { name: data["name"].as_str().unwrap_or("").into(), version: data["version"].as_u64().unwrap_or(0) },
            "labels" => {
                // A terminal newly matching a filter arrives with its whole record.
                if let Some(t) = data.get("record").and_then(record) {
                    let existed = self.terminals.insert(address.to_string(), t).is_some();
                    return if existed { Change::Updated(address.into()) } else { Change::Added(address.into()) };
                }
                self.update(address, |t| {
                    if let Ok(labels) = serde_json::from_value(data["labels"].clone()) {
                        t.labels = labels;
                    }
                })
            }
            "lost" => self.update(address, |t| {
                // Kept terminal stays live, waiting for a new shell.
                end_fields(t, data);
                t.extra.remove("pid");
                t.foreground = None;
            }),
            "finished" => self.update(address, |t| {
                t.state = "finished".into();
                end_fields(t, data);
                t.foreground = None;
            }),
            "keep" => self.update(address, |t| t.keep = data["keep"].as_bool().unwrap_or(t.keep)),
            "status" => self.update(address, |t| {
                t.status = serde_json::from_value::<Option<Status>>(data["status"].clone()).ok().flatten();
                t.records = serde_json::from_value(data["records"].clone()).unwrap_or_default();
                t.reported = data["reported"].as_bool().unwrap_or(t.reported);
            }),
            "turn" => self.update(address, |t| t.turn = data["turn"].as_u64().unwrap_or(t.turn)),
            "title" => self.update(address, |t| t.title = data["title"].as_str().unwrap_or("").into()),
            "size" => self.update(address, |t| {
                t.cols = data["cols"].as_u64().unwrap_or(t.cols as u64) as u16;
                t.rows = data["rows"].as_u64().unwrap_or(t.rows as u64) as u16;
            }),
            "foreground" => self.update(address, |t| t.foreground = (!data.is_null()).then(|| data.clone())),
            _ => Change::None, // the API only grows: unknown events are ignored
        }
    }

    fn update(&mut self, address: &str, f: impl FnOnce(&mut Terminal)) -> Change {
        match self.terminals.get_mut(address) {
            Some(t) => {
                f(t);
                Change::Updated(address.into())
            }
            None => Change::None,
        }
    }
}

fn end_fields(t: &mut Terminal, data: &Value) {
    t.reason = data["reason"].as_str().map(String::from);
    t.exit_code = data["exit_code"].as_i64().map(|c| c as i32);
    t.finished_ms = data["finished_ms"].as_u64();
    t.extra.insert("signal".into(), data["signal"].clone());
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn term(addr: &str, character: Option<&str>) -> Terminal {
        let mut labels = serde_json::Map::new();
        if let Some(c) = character {
            labels.insert("companion.character".into(), c.into());
        }
        serde_json::from_value(json!({"address":addr,"state":"live","labels":labels,"pid":42})).unwrap()
    }

    fn ev(seq: u64, kind: &str, terminal: &str, data: Value) -> EventMsg {
        EventMsg::Event { seq, kind: kind.into(), terminal: terminal.into(), data }
    }

    #[test]
    fn lifecycle() {
        let mut t = TerminalTable::from_snapshot(10, vec![term("t1", Some("miso"))]);
        assert_eq!(t.companions().count(), 1);

        // Stale events (at or below the snapshot) are dropped.
        assert_eq!(t.apply(&ev(10, "removed", "t1", json!({}))), Change::None);
        assert!(t.get("t1").is_some());

        assert_eq!(t.apply(&ev(11, "created", "t2", serde_json::to_value(term("t2", None)).unwrap())), Change::Added("t2".into()));
        assert_eq!(
            t.apply(&ev(
                12,
                "status",
                "t1",
                json!({"status":{"state":"working","app":"claude-code","msg":""},"records":{},"reported":true})
            )),
            Change::Updated("t1".into())
        );
        assert_eq!(t.get("t1").unwrap().status.as_ref().unwrap().state, "working");

        t.apply(&ev(13, "turn", "t1", json!({"turn":5,"state":"done"})));
        t.apply(&ev(14, "size", "t1", json!({"cols":120,"rows":40})));
        t.apply(&ev(15, "labels", "t2", json!({"labels":{"companion.character":"mina"}})));
        assert_eq!(t.companions().count(), 2);
        let t1 = t.get("t1").unwrap();
        assert_eq!((t1.turn, t1.cols, t1.rows), (5, 120, 40));

        t.apply(&ev(16, "lost", "t1", json!({"reason":"signaled","exit_code":null,"signal":9,"finished_ms":null})));
        let t1 = t.get("t1").unwrap();
        assert!(t1.is_live() && t1.reason.as_deref() == Some("signaled") && !t1.extra.contains_key("pid"));

        t.apply(&ev(17, "finished", "t1", json!({"reason":"exited","exit_code":0,"signal":null,"finished_ms":99})));
        assert!(!t.get("t1").unwrap().is_live());
        assert_eq!(t.companions().count(), 1);

        assert_eq!(t.apply(&ev(18, "removed", "t1", json!({}))), Change::Removed("t1".into()));
        assert_eq!(
            t.apply(&ev(19, "doc", "", json!({"name":"herdr-app","version":2}))),
            Change::Doc { name: "herdr-app".into(), version: 2 }
        );
        assert_eq!(t.apply(&ev(20, "some-future-event", "t2", json!({}))), Change::None);
        assert_eq!(t.seq(), 20);
    }

    #[test]
    fn missed_resets_and_filters_older_events() {
        let mut t = TerminalTable::from_snapshot(1, vec![term("t1", None)]);
        assert_eq!(t.apply(&EventMsg::Missed { seq: 50, terminals: vec![term("t9", Some("vera"))] }), Change::Reset);
        assert!(t.get("t1").is_none() && t.get("t9").is_some());
        assert_eq!(t.apply(&ev(49, "removed", "t9", json!({}))), Change::None);
        assert!(t.get("t9").is_some());
    }

    #[test]
    fn labels_event_with_record_adds_terminal() {
        let mut t = TerminalTable::from_snapshot(0, vec![]);
        let rec = serde_json::to_value(term("t5", Some("boggi"))).unwrap();
        assert_eq!(
            t.apply(&ev(1, "labels", "t5", json!({"labels":{"companion.character":"boggi"},"record":rec}))),
            Change::Added("t5".into())
        );
    }
}
