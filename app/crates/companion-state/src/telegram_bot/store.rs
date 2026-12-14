//! What the bot remembers between runs: which sent message routes where, which signals were notified,
//! and which incoming messages were handled. Bounded, scoped to one bot and account, no message text.

use crate::telegram::Target;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};

/// Sent messages that stay replyable; older ones answer as unknown.
const SENT_CAP: usize = 2000;
/// Incoming message ids kept to ignore a redelivered update.
const HANDLED_CAP: usize = 256;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Sent {
    pub target: Target,
    #[serde(default)]
    pub signal: Option<(String, u64)>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub(super) struct Notice {
    pub project: String,
    pub revision: u64,
    /// 0: counted in a backlog summary, no message of its own.
    pub message: i64,
    pub label: String,
    /// Keep a resolved question readable without writing its contents to routing history.
    #[serde(skip)]
    pub question: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    sent: BTreeMap<i64, Sent>,
    notices: BTreeMap<String, Notice>,
    handled: VecDeque<i64>,
}

pub(super) struct Store {
    path: PathBuf,
    pub sent: BTreeMap<i64, Sent>,
    pub notices: BTreeMap<String, Notice>,
    handled: VecDeque<i64>,
}

pub(super) fn path(home: &Path, account: i64, bot_id: i64) -> PathBuf {
    home.join("telegram").join(format!("bot-{bot_id}-{account}.json"))
}

impl Store {
    pub fn open(home: &Path, account: i64, bot_id: i64) -> Result<Self, String> {
        Self::at(path(home, account, bot_id))
    }

    pub fn at(path: PathBuf) -> Result<Self, String> {
        let data: Data = match std::fs::read_to_string(&path) {
            Ok(t) => serde_json::from_str(&t).map_err(|_| "Cannot read message routing history. Disconnect and pair again.")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(e) => return Err(format!("message routing state: {e}")),
        };
        Ok(Store { path, sent: data.sent, notices: data.notices, handled: data.handled })
    }

    pub fn save(&self) -> Result<(), String> {
        let data = Data { sent: self.sent.clone(), notices: self.notices.clone(), handled: self.handled.clone() };
        let body = serde_json::to_vec(&data).map_err(|e| e.to_string())?;
        crate::replace_atomic(&self.path, &body).map_err(|e| format!("message routing state: {e}"))
    }

    pub fn remember(&mut self, message: i64, sent: Sent) {
        self.sent.insert(message, sent);
        while self.sent.len() > SENT_CAP {
            self.sent.pop_first();
        }
    }

    /// Records an incoming message; false if it was handled before.
    pub fn first_time(&mut self, message: i64) -> bool {
        if self.handled.contains(&message) {
            return false;
        }
        self.handled.push_back(message);
        while self.handled.len() > HANDLED_CAP {
            self.handled.pop_front();
        }
        true
    }
}
