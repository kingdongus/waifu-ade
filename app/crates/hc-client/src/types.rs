//! Records from herdr-core's API (schema: `schema/hc-0.1.19.openrpc.json`).
//! Unknown fields are kept in `extra`: the API only grows, so newer cores
//! never break these types.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// One OSC 7501 record. Words are the program's own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    /// idle, working, done, blocked or error.
    pub state: String,
    #[serde(default)]
    pub app: String,
    /// permission, question or auth (blocked only, when the program said).
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub msg: String,
    #[serde(default)]
    pub progress: Option<u8>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Terminal {
    /// `t7` here, `machine/t7` on a connected machine.
    pub address: String,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    #[serde(default)]
    pub argv: Vec<String>,
    #[serde(default)]
    pub cwd: String,
    /// "live" or "finished".
    pub state: String,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub cols: u16,
    #[serde(default)]
    pub rows: u16,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub title: String,
    /// The program's root status (OSC 7501), null when it reports none.
    #[serde(default)]
    pub status: Option<Status>,
    #[serde(default)]
    pub records: BTreeMap<String, Status>,
    #[serde(default)]
    pub reported: bool,
    /// Goes up each time the status leaves `working`.
    #[serde(default)]
    pub turn: u64,
    #[serde(default)]
    pub parent: Option<String>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub finished_ms: Option<u64>,
    #[serde(default)]
    pub keep: bool,
    /// What runs in it now (`{pid, name, argv, cwd}`), null once finished.
    #[serde(default)]
    pub foreground: Option<Value>,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Terminal {
    pub fn is_live(&self) -> bool {
        self.state == "live"
    }

    /// The companion this terminal runs, from its `companion.*` labels.
    pub fn companion(&self) -> Option<CompanionLabels> {
        CompanionLabels::from_labels(&self.labels)
    }
}

/// The labels `waifu spawn` puts on a companion terminal (src/paths.ts `LABEL`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompanionLabels {
    pub character: String,
    pub spawn: Option<String>,
    pub agent: Option<String>,
    pub worktree: Option<String>,
    pub project: Option<String>,
    pub branch: Option<String>,
    /// The companion session that spawned this one (or posted its quest).
    pub parent: Option<ParentRef>,
    /// Locked: nothing dismisses it until it is unlocked (`waifu lock`, src/lock.ts).
    pub locked: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParentRef {
    pub terminal: String,
    pub spawn: String,
}

pub mod label {
    pub const CHARACTER: &str = "companion.character";
    pub const SPAWN: &str = "companion.spawn";
    pub const AGENT: &str = "companion.agent";
    pub const WORKTREE: &str = "companion.worktree";
    pub const PROJECT: &str = "companion.project";
    pub const BRANCH: &str = "companion.branch";
    /// `<terminal>:<spawn>`.
    pub const PARENT: &str = "companion.parent";
    /// Non-empty while the companion is locked.
    pub const LOCKED: &str = "companion.locked";
    /// On a terminal a Rest replaced: `<terminal>:<spawn>` of the session that took over.
    pub const RESTED: &str = "companion.rested";
}

impl CompanionLabels {
    pub fn from_labels(labels: &BTreeMap<String, String>) -> Option<Self> {
        let get = |k: &str| labels.get(k).filter(|v| !v.is_empty()).cloned();
        Some(CompanionLabels {
            character: get(label::CHARACTER)?,
            spawn: get(label::SPAWN),
            agent: get(label::AGENT),
            worktree: get(label::WORKTREE),
            project: get(label::PROJECT),
            branch: get(label::BRANCH),
            // The spawn id never contains ':'; a terminal address may (it doesn't today), so split from the right.
            parent: get(label::PARENT).and_then(|v| {
                let (terminal, spawn) = v.rsplit_once(':')?;
                (!terminal.is_empty() && !spawn.is_empty()).then(|| ParentRef { terminal: terminal.into(), spawn: spawn.into() })
            }),
            locked: get(label::LOCKED).is_some(),
        })
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct HelloResult {
    pub generation: u32,
    pub version: String,
    pub framed: bool,
    #[serde(default)]
    pub methods: Vec<String>,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub core: Value,
}

impl HelloResult {
    pub fn has_feature(&self, f: &str) -> bool {
        self.features.iter().any(|x| x == f)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SubscribeResult {
    pub seq: u64,
    pub terminals: Vec<Terminal>,
    #[serde(default)]
    pub channel: Option<u32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AttachResult {
    pub channel: u32,
    pub terminal: Terminal,
    #[serde(default)]
    pub resize_notifications: bool,
    #[serde(default)]
    pub automatic_input: bool,
}

/// What a viewer's own terminal looks like, used by the core to answer display queries.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Display {
    /// `#rrggbb`.
    pub fg: Option<String>,
    pub bg: Option<String>,
    pub cursor: Option<String>,
    /// Cell size in pixels: `[width, height]`.
    pub cell: Option<[u32; 2]>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct AttachParams {
    pub terminal: String,
    pub cols: u16,
    pub rows: u16,
    /// Watch only: never type or resize.
    pub observe: bool,
    /// Scrollback lines to show first (main screen only).
    pub history: usize,
    /// Back after a dropped line: sets the size only once active again.
    pub resumed: bool,
    pub resize_notifications: bool,
    pub display: Display,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caller: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn terminal_from_core_record() {
        // Shape from a live 0.1.19 core (`hc get`), plus a status object and companion labels.
        let t: Terminal = serde_json::from_value(json!({
            "address":"t1j","argv":["claude"],"cols":200,"rows":120,"created_ms":1,"cwd":"/w","state":"live",
            "screen":"exact","identity":"ghostty 1.3.1","labels":{
                "companion.character":"miso","companion.spawn":"d6c8799e","companion.agent":"claude",
                "companion.parent":"t1b:ab12cd34"},
            "status":{"state":"blocked","app":"claude-code","kind":"permission","msg":"","progress":null},
            "turn":4,"reported":true,"keep":false,"name":null,"title":"x","parent":null,"foreground":null
        }))
        .unwrap();
        assert!(t.is_live());
        assert_eq!(t.status.as_ref().unwrap().state, "blocked");
        assert_eq!(t.status.as_ref().unwrap().kind.as_deref(), Some("permission"));
        assert_eq!(t.extra["identity"], "ghostty 1.3.1");
        let c = t.companion().unwrap();
        assert_eq!(c.character, "miso");
        assert_eq!(c.parent, Some(ParentRef { terminal: "t1b".into(), spawn: "ab12cd34".into() }));
    }

    #[test]
    fn plain_terminal_is_not_a_companion() {
        let t: Terminal = serde_json::from_value(json!({"address":"t2","state":"live","labels":{}})).unwrap();
        assert!(t.companion().is_none());
        assert!(t.status.is_none());
    }

    #[test]
    fn malformed_parent_label_is_ignored() {
        let labels = BTreeMap::from([(label::CHARACTER.into(), "mina".into()), (label::PARENT.into(), "t1b".into())]);
        assert_eq!(CompanionLabels::from_labels(&labels).unwrap().parent, None);
        assert!(!CompanionLabels::from_labels(&labels).unwrap().locked);
        let locked = BTreeMap::from([(label::CHARACTER.into(), "mina".into()), (label::LOCKED.into(), "1".into())]);
        assert!(CompanionLabels::from_labels(&locked).unwrap().locked);
    }
}
