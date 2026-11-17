//! What the observer helper prints (`companion-observe`, src/observe.ts): the quest
//! board with each quest's current attempt and session facts, the workspace rows,
//! and per companion its subagents, vitals and quest log. Tolerant: unknown fields
//! are ignored and missing ones default, so a newer helper still parses.

use crate::types::{Attempt, Estimate, Subagent, Vitals};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ObserveSnapshot {
    pub quests: Option<QuestsSnapshot>,
    pub workspaces: Option<Vec<WorkspaceRow>>,
    pub children: Option<Vec<ChildRow>>,
    pub errors: BTreeMap<String, String>,
    /// Codex questions synced per terminal (asked, waiting, answered, …).
    pub questions: Option<BTreeMap<String, String>>,
}

/// quest-runner.ts `boardSnapshot`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct QuestsSnapshot {
    pub preferences: BTreeMap<String, bool>,
    pub warning: Option<String>,
    /// Every completion, dismissed cards included, summed per finisher and project.
    pub completed: Vec<CompletionSummary>,
    pub quests: Vec<ObservedQuest>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CompletionSummary {
    pub character: String,
    pub project: String,
    pub count: u64,
    pub effort: [f64; 2],
    pub impact: [f64; 2],
}

/// A board quest as the helper shows it: the attempts folded into the current one, plus session facts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ObservedQuest {
    pub id: String,
    pub revision: u64,
    pub title: String,
    pub summary: String,
    pub details: String,
    pub project: String,
    pub agent: String,
    pub author: String,
    pub state: String,
    pub ts: u64,
    pub updated: u64,
    pub effort: Option<Estimate>,
    pub impact: Option<Estimate>,
    pub reason: Option<String>,
    pub attempt: Option<Attempt>,
    /// The assigned companion's session is live: its chat can be opened.
    pub can_jump: bool,
    /// That session is waiting on the user.
    pub needs_you: bool,
}

/// src/commands.ts `workspaceRows`: a companion's project, worktree, branch and display name.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WorkspaceRow {
    pub terminal: String,
    pub spawn: String,
    pub project: String,
    pub worktree: String,
    pub branch: String,
    pub name: String,
}

/// src/subagents.ts `subagentSnapshot`: one companion's children, vitals and quest log.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChildRow {
    pub terminal: String,
    pub spawn: String,
    pub agent: String,
    pub available: bool,
    pub children: Vec<Subagent>,
    pub vitals: Option<Vitals>,
    /// The companion's own quest log (src/quests.ts), kept as JSON until a view needs it.
    pub quests: Option<Vec<serde_json::Value>>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_the_helper_output_and_tolerates_more() {
        let text = r#"{"quests":{"preferences":{"state-open":true},"warning":null,"completed":[{"character":"monke","project":"/p","count":1,"effort":[2,1],"impact":[3,1]}],
            "quests":[{"id":"q1","revision":3,"title":"T","summary":"S","details":"","project":"/p","agent":"claude","author":"soleil","state":"active","ts":1,"updated":2,
              "effort":2,"impact":"unknown","attempt":{"id":"a1","spawn":"s1","character":"mina","worktree":"/p/w","name":"quest-t-abcdef12","ts":1,"terminal":"t1","gatePid":5,"ready":true,"claimed":true,"pid":7},
              "canJump":true,"needsYou":false,"extra":1}]},
          "workspaces":[{"terminal":"t1","spawn":"s1","project":"/p","worktree":"/p/w","branch":"companion/x","name":"main"}],
          "children":[{"terminal":"t1","spawn":"s1","agent":"claude","available":true,"children":[{"id":"c","name":"Explore","state":"done"}],
             "vitals":{"spawn":"s1","ts":5,"health":{"remaining":53,"windowMinutes":10080,"resetsAt":9},"mana":{"remaining":64,"capacity":1000000}},"quests":[]}],
          "errors":{},"questions":{"t23":"none"},"future":true}"#;
        let s: ObserveSnapshot = serde_json::from_str(text).unwrap();
        let q = &s.quests.as_ref().unwrap().quests[0];
        assert_eq!(q.attempt.as_ref().unwrap().terminal.as_deref(), Some("t1"));
        assert!(q.can_jump && !q.needs_you);
        assert_eq!(q.impact, Some(Estimate::Unknown("unknown".into())));
        assert_eq!(s.workspaces.unwrap()[0].name, "main");
        let c = &s.children.unwrap()[0];
        assert_eq!(c.vitals.as_ref().unwrap().health.as_ref().unwrap().remaining, 53.0);
        assert_eq!(s.questions.unwrap()["t23"], "none");
        let empty: ObserveSnapshot = serde_json::from_str("{}").unwrap();
        assert!(empty.quests.is_none() && empty.errors.is_empty());
    }
}
