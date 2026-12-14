//! Shared private messenger types and Telegram's local configuration.
use serde::{Deserialize, Serialize};

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filters {
    /// Absolute project roots and when each was shared, in Unix milliseconds. An empty list shares nothing.
    pub projects: std::collections::BTreeMap<String, u64>,
    pub prs: bool,
    pub done: bool,
    /// Send notice bodies as well as titles. Never includes permission details.
    pub details: bool,
    /// Share ordinary structured questions separately from notice previews.
    pub questions: bool,
}

#[derive(Clone, Default, PartialEq)]
pub struct Status {
    pub filters: Filters,
    pub bot: String,      // Telegram username or linked Signal ACI
    pub link_uri: String, // Signal provisioning QR, memory only
    pub code: String,     // short-lived pairing code, never the token
    pub account: Option<i64>,
    pub enabled: bool,
    pub busy: bool,
    pub error: String,
}

#[derive(Clone)]
pub enum Action {
    Link,            // Signal linked device
    Connect(String), // secret token from a masked input
    Pair,            // regenerate pairing code
    Enable(bool),
    Disconnect,
    Filter(Filters),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub terminal: String,
    pub spawn: String,
    pub project: String, // local path, never send this path
    pub label: String,   // name · project · clearing (display names)
    pub state: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Signal {
    pub id: String,
    pub revision: u64,
    pub target: Target,
    pub text: String,
    pub chat: bool, // can receive an ordinary chat message
}

#[derive(Clone, Default, PartialEq)]
pub struct Snapshot {
    pub questions: bool,
    pub targets: Vec<Target>,
    pub signals: Vec<Signal>,
}

/// Old saved queues came from Telegram. Even colliding message/account IDs
/// must never cross from one messenger to the other.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Channel {
    #[default]
    Telegram,
    Signal,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    #[serde(default)]
    pub channel: Channel,
    pub account: i64,
    pub message: i64, // incoming Telegram ID or Signal timestamp
    pub target: Target,
}

#[derive(Clone, Debug)]
pub struct Reply {
    pub route: Route,
    pub text: String,
    pub signal: Option<(String, u64)>, // id + revision if directly replying to a signal
}

#[derive(Clone, Debug)]
pub struct Response {
    pub route: Route,
    pub text: String,
}

/// Only the bot identity and preferences live here. The bot credential lives in the Keychain.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub id: i64,
    pub bot: String,
    pub account: Option<i64>,
    pub enabled: bool,
    pub filters: Filters,
    pub offset: i64,
    pub since: i64,
}

impl Config {
    pub fn load(home: &std::path::Path) -> Result<Self, String> {
        match std::fs::read(home.join("telegram.json")) {
            Ok(raw) => serde_json::from_slice(&raw).map_err(|_| "Cannot read Telegram settings.".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Cannot open Telegram settings. {e}")),
        }
    }

    pub fn save(&self, home: &std::path::Path) -> Result<(), String> {
        let bytes = serde_json::to_vec(self).map_err(|e| e.to_string())?;
        crate::replace_atomic(&home.join("telegram.json"), &bytes).map_err(|e| format!("Cannot save Telegram settings. {e}"))
    }
}
