//! The on-disk records, mirroring the TypeScript types they come from.
//! Every optional field defaults, unknown fields are ignored and unknown enum
//! words map to `Other`: the TS side may add to these at any time.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A face (portrait expression) and an agent status share one vocabulary. (src/store.ts `Face`, `AgentStatus`)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Face {
    #[default]
    Idle,
    Working,
    Blocked,
    Done,
    Error,
    #[serde(other)]
    Other,
}

impl Face {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Working => "working",
            Self::Blocked => "blocked",
            Self::Done => "done",
            Self::Error => "error",
            Self::Other => "unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ItemKind {
    /// A prompt the user (or another companion) sent.
    You,
    /// One message the agent wrote.
    Say,
}

/// One chat log entry (src/store.ts `Item`, v2).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub v: u8,
    pub kind: ItemKind,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sender: Option<Sender>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<ImageAttachment>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<Vec<ToolActivity>>,
    #[serde(default)]
    pub ts: u64,
    #[serde(default)]
    pub terminal: String,
    #[serde(default)]
    pub character: String,
    #[serde(default)]
    pub agent: String,
    #[serde(default)]
    pub spawn: String,
    #[serde(default)]
    pub parts: Vec<Part>,
    /// Plain text, stage directions in *asterisks*.
    pub text: String,
    /// The message as the agent wrote it (markdown).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<String>,
    /// Rich text for the box.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<Vec<Block>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<Face>,
    /// On a `you` item: the turn it starts has ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<bool>,
    /// On a `you` item: sent while a turn ran and taken up inside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub queued: Option<bool>,
}

/// A companion that sent a prompt through `hc send`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sender {
    pub terminal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub character: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spawn: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageAttachment {
    pub path: String,
    pub preview: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    /// "Image #N" in its message: the text can name it ("[Image #2]"), and its link carries the same words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u32>,
}

/// (src/activity.ts `ToolActivity`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ToolActivity {
    pub id: String,
    pub tool: String,
    pub summary: String,
    /// returned, failed or unconfirmed.
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
}

/// (src/normalize.ts `Part`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Part {
    Say { s: String },
    Stage { s: String },
}

/// Inline style (src/rich.ts `Span`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub s: String,
    /// code, bold, link or fx; absent for plain text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k: Option<String>,
    /// The effect name when `k` is fx (rainbow, wave, shake, pulse, ...).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fx: Option<String>,
}

/// (src/rich.ts `Block`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Block {
    P { spans: Vec<Span> },
    H { spans: Vec<Span> },
    Li { marker: String, depth: u32, spans: Vec<Span> },
    Table { rows: Vec<Vec<Vec<Span>>>, header: bool },
    Stage { s: String },
    Code { language: String, text: String },
}

/// (src/store.ts `StatusRecord`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StatusRecord {
    pub status: Face,
    pub ts: u64,
    pub spawn: String,
    /// With status `error`: what the harness said went wrong.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
}

/// A turn's failure as the harness reported it (src/adapters/types.ts `Failure`): its kind (`rate_limit`,
/// `server_error`…) and the text it showed in its terminal.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Failure {
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionRef {
    pub terminal: String,
    pub spawn: String,
}

/// (src/store.ts `SpawnRecord`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpawnRecord {
    pub terminal: String,
    pub character: String,
    pub agent: String,
    pub spawn: String,
    #[serde(default)]
    pub cwd: String,
    #[serde(default)]
    pub worktree: Option<String>,
    #[serde(default)]
    pub branch: Option<String>,
    pub ts: u64,
    #[serde(default)]
    pub settings_file: Option<String>,
    /// The companion session that spawned this one, or posted the quest it performs.
    #[serde(default)]
    pub parent: Option<SessionRef>,
}

fn is_false(flag: &bool) -> bool {
    !*flag
}

/// Which answers the app may give to a request, by where it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Offers {
    pub allow: bool,
    pub always: bool,
    pub deny: bool,
    pub terminal: bool,
}

impl AskRecord {
    /// A plain permission request: not a question to answer in words, and not Codex's form.
    pub fn is_permission(&self) -> bool {
        self.questions.is_none() && self.codex.is_none()
    }

    /// The answers a view that shows `request` may offer. Nothing is approved that is not shown
    /// in full: a request without its text, or one cut at the limit, cannot be allowed in the
    /// app. "Always allow" needs its rules to show as well. Denying and handing the request back
    /// to the terminal are always possible.
    pub fn offers(&self) -> Offers {
        let allow = self.is_permission() && self.request.is_some() && !self.partial;
        Offers { allow, always: allow && self.can_always && !self.rules.is_empty(), deny: self.is_permission(), terminal: true }
    }
}

/// A permission request waiting in the chat (src/ask.ts `AskRecord`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AskRecord {
    pub id: String,
    pub ts: u64,
    pub spawn: String,
    pub tool: String,
    pub summary: String,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub can_always: bool,
    /// The whole request as text. Approving approves this, so nothing is approved that it does not show.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// `request` itself was cut: only the terminal shows all of it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub partial: bool,
    /// What "Always allow" would make permanent, one line for each rule.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<String>,
    #[serde(default)]
    pub questions: Option<Vec<Question>>,
    #[serde(default)]
    pub codex: Option<CodexAsk>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CodexAsk {
    pub call_id: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Question {
    pub question: String,
    #[serde(default)]
    pub header: Option<String>,
    pub options: Vec<QuestionOption>,
    #[serde(default)]
    pub multi_select: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionOption {
    pub label: String,
    #[serde(default)]
    pub description: Option<String>,
}

/// The chat's answer to an ask (src/ask.ts `Answer`), written as `{"answer": ...}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Answer {
    /// allow, always, deny or terminal.
    Word(String),
    /// Answers to an AskUserQuestion: question → chosen label(s).
    Answers { answers: BTreeMap<String, String> },
}

impl Answer {
    pub fn allow() -> Self {
        Answer::Word("allow".into())
    }
    pub fn always() -> Self {
        Answer::Word("always".into())
    }
    pub fn deny() -> Self {
        Answer::Word("deny".into())
    }
    pub fn terminal() -> Self {
        Answer::Word("terminal".into())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelayParty {
    pub terminal: String,
    pub spawn: String,
    pub character: String,
}

/// A delivered companion-to-companion message, content-free (src/store.ts `RelayEvent`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RelayEvent {
    pub id: String,
    pub ts: u64,
    pub from: RelayParty,
    pub to: RelayParty,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subagent {
    pub id: String,
    /// When a running subagent started (ms), so an interruption older than its start is not taken for it.
    #[serde(default, rename = "startedAt", skip_serializing_if = "Option::is_none")]
    pub started_at: Option<f64>,
    pub name: String,
    /// running or done.
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Subagents {
    pub spawn: String,
    pub children: Vec<Subagent>,
}

/// (src/vitals.ts `Vitals`, stored with the spawn)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vitals {
    /// Absent in the observer's rows (the spawn is on the row).
    #[serde(default)]
    pub spawn: String,
    pub ts: u64,
    #[serde(default)]
    pub health: Option<Health>,
    #[serde(default)]
    pub mana: Option<Mana>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub remaining: f64,
    pub window_minutes: f64,
    #[serde(default)]
    pub resets_at: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mana {
    pub remaining: f64,
    #[serde(default)]
    pub capacity: Option<f64>,
    #[serde(default)]
    pub used: Option<f64>,
}

/// 1–5 or "unknown" (src/quest-board.ts `QuestEstimate`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Estimate {
    Level(u8),
    Unknown(String),
}

impl Default for Estimate {
    fn default() -> Self {
        Self::Unknown("unknown".into())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Attempt {
    pub id: String,
    pub spawn: String,
    pub character: String,
    pub worktree: String,
    pub name: String,
    pub ts: u64,
    #[serde(default)]
    pub terminal: Option<String>,
    #[serde(default)]
    pub gate_pid: Option<u32>,
    #[serde(default)]
    pub ready: Option<bool>,
    #[serde(default)]
    pub claimed: Option<bool>,
    #[serde(default)]
    pub pid: Option<u32>,
}

/// (src/quest-board.ts `Quest`)
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Quest {
    pub id: String,
    pub revision: u64,
    pub title: String,
    pub summary: String,
    #[serde(default)]
    pub details: String,
    pub project: String,
    pub agent: String,
    pub author: String,
    /// open, starting, active, completed or failed.
    pub state: String,
    pub ts: u64,
    #[serde(default)]
    pub effort: Estimate,
    #[serde(default)]
    pub impact: Estimate,
    pub updated: u64,
    #[serde(default)]
    pub attempts: Vec<Attempt>,
    #[serde(default)]
    pub reason: Option<String>,
    #[serde(default)]
    pub dismissed: Option<bool>,
    #[serde(default)]
    pub parent: Option<SessionRef>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Board {
    #[serde(default)]
    pub quests: Vec<Quest>,
    #[serde(default)]
    pub preferences: BTreeMap<String, bool>,
}

#[cfg(test)]
mod offers_tests {
    use super::*;

    fn ask(json: &str) -> AskRecord {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn nothing_is_approved_that_is_not_shown_in_full() {
        let base = r#"{"id":"a","ts":1,"spawn":"s","tool":"Bash","summary":"npm test","canAlways":true,"#;
        let whole = ask(&format!(r#"{base}"request":"Command:\n    npm test","rules":["allow: Bash(npm test:*)"]}}"#));
        assert_eq!(whole.offers(), Offers { allow: true, always: true, deny: true, terminal: true });
        let no_rules = ask(&format!(r#"{base}"request":"Command:\n    npm test"}}"#));
        assert!(no_rules.offers().allow && !no_rules.offers().always, "no rules to show: no Always");
        // Cut at the limit: only the terminal shows it.
        let partial = ask(&format!(r#"{base}"request":"Command:\n…","partial":true,"rules":["x"]}}"#));
        assert_eq!(partial.offers(), Offers { allow: false, always: false, deny: true, terminal: true });
        // A record without the request's text cannot be approved.
        assert!(!ask(&format!(r#"{base}"x":0}}"#)).offers().allow);
        // A question and Codex's form are answered in their own ways.
        let question = ask(
            r#"{"id":"q","ts":1,"spawn":"s","tool":"AskUserQuestion","summary":"","canAlways":false,"request":"x","questions":[{"question":"Which?","options":[{"label":"A"}]}]}"#,
        );
        assert_eq!(question.offers(), Offers { allow: false, always: false, deny: false, terminal: true });
    }
}
