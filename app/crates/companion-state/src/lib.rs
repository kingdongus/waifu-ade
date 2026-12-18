//! Typed access to the state directory, the contract between the
//! TypeScript CLI/hooks (writers) and any client (readers).
//!
//! The formats are owned by `src/store.ts`, `src/ask.ts`, `src/quest-board.ts`
//! and friends. `app/fixtures/state/` is generated from those modules by
//! `scripts/build-state-fixtures.ts`; `tests/fixtures.rs` reads it, so a format
//! change on the TS side fails the Rust tests.

pub mod allocation;
pub mod chat_drafts;
pub mod clearings;
pub mod inbox;
pub mod journal;
pub mod key_items;
pub mod machine;
pub mod memories;
pub mod metaprogression;
pub mod notification_log;
pub mod observe;
pub mod packs;
pub mod pasted_text;
pub mod reviews;
pub mod routines;
pub mod seen;
pub mod settings;
pub mod signal;
pub mod snippets;
pub mod telegram;
pub mod telegram_bot;
pub mod transcripts;
pub mod types;
pub mod vitals;
pub mod workspace_view;

pub use types::*;

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

/// Where companion state lives (src/paths.ts `stateDir`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateDir(PathBuf);

/// A heartbeat newer than this means a chat box is open (src/ask.ts `ALIVE_MS`).
/// Checked against the TS value by `tests/fixtures.rs` (fixtures/state/constants.json).
pub const ALIVE_MS: u64 = 6_000;
/// How many items a chat log keeps (src/store.ts `KEEP_ITEMS`).
pub const KEEP_ITEMS: usize = 80;

impl StateDir {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        StateDir(path.into())
    }

    /// `COMPANION_STATE_DIR`, else `${XDG_STATE_HOME:-$HOME/.local/state}/waifu` (src/paths.ts `stateDir`;
    /// the CLI moves an older folder there on its first call).
    pub fn discover() -> Self {
        let env = |k: &str| std::env::var(k).ok().filter(|v| !v.is_empty());
        if let Some(d) = env("COMPANION_STATE_DIR") {
            return StateDir(d.into());
        }
        let base =
            env("XDG_STATE_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(env("HOME").unwrap_or_default()).join(".local/state"));
        StateDir(base.join("waifu"))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    fn keyed(&self, dir: &str, terminal: &str, ext: &str) -> Option<PathBuf> {
        Some(self.0.join(dir).join(format!("{}{ext}", file_key(terminal)?)))
    }

    pub fn messages_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("messages", terminal, ".jsonl")
    }
    pub fn status_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("status", terminal, ".json")
    }
    /// Explicit harness episodes for the Rust world's cosmetic encounters.
    pub fn episodes_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("episodes", terminal, ".json")
    }
    pub fn spawn_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("spawns", terminal, ".json")
    }
    pub fn ask_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("asks", terminal, ".json")
    }
    pub fn alive_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("alive", terminal, "")
    }
    pub fn subagents_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("subagents", terminal, ".json")
    }
    pub fn vitals_path(&self, terminal: &str) -> Option<PathBuf> {
        self.keyed("vitals", terminal, ".json")
    }
    pub fn relay_events_path(&self) -> PathBuf {
        self.0.join("relays").join("events.json")
    }
    pub fn board_path(&self) -> PathBuf {
        self.0.join("quest-board").join("board.sqlite")
    }
    /// The chat's answer to an ask, by request id (src/paths.ts `answer`).
    pub fn answer_path(&self, id: &str) -> PathBuf {
        let safe: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
        self.0.join("answers").join(format!("{safe}.json"))
    }

    // ---- readers: missing or broken files read as "nothing", like the TS side ----

    /// The chat log, oldest first.
    pub fn read_items(&self, terminal: &str) -> Vec<Item> {
        self.messages_path(terminal).and_then(|p| fs::read_to_string(p).ok()).map(|t| parse_items(&t)).unwrap_or_default()
    }

    /// The text of the newest reply in the chat log, read from its end only: a log can be hundreds of KB.
    pub fn last_reply(&self, terminal: &str) -> Option<String> {
        use std::io::{Read, Seek, SeekFrom};
        const TAIL: u64 = 256 * 1024;
        let mut file = fs::File::open(self.messages_path(terminal)?).ok()?;
        let len = file.metadata().ok()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        let text = String::from_utf8_lossy(&bytes);
        // Started in the middle of a line: that line is not whole.
        let text = if len > TAIL { text.split_once('\n').map_or("", |(_, rest)| rest) } else { &text };
        parse_items(text).into_iter().rev().find(|i| i.kind == ItemKind::Say).map(|i| i.text)
    }

    pub fn read_status(&self, terminal: &str) -> Option<StatusRecord> {
        read_json(&self.status_path(terminal)?)
    }

    pub fn read_spawn(&self, terminal: &str) -> Option<SpawnRecord> {
        read_json(&self.spawn_path(terminal)?)
    }

    /// Every spawn record (one per companion terminal that has one).
    pub fn list_spawns(&self) -> Vec<SpawnRecord> {
        let Ok(dir) = fs::read_dir(self.0.join("spawns")) else { return vec![] };
        let mut out: Vec<SpawnRecord> = dir
            .filter_map(|e| e.ok())
            .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
            .filter_map(|e| read_json(&e.path()))
            .collect();
        out.sort_by(|a, b| a.terminal.cmp(&b.terminal));
        out
    }

    pub fn read_ask(&self, terminal: &str) -> Option<AskRecord> {
        read_json(&self.ask_path(terminal)?)
    }

    pub fn read_relay_events(&self) -> Vec<RelayEvent> {
        read_json(&self.relay_events_path()).unwrap_or_default()
    }

    pub fn read_subagents(&self, terminal: &str) -> Option<Subagents> {
        read_json(&self.subagents_path(terminal)?)
    }

    pub fn read_vitals(&self, terminal: &str) -> Option<Vitals> {
        read_json(&self.vitals_path(terminal)?)
    }

    /// The quest board (src/quest-board.ts `readBoard`): empty when there is none yet.
    pub fn read_board(&self) -> Result<Board, String> {
        let path = self.board_path();
        if !path.exists() {
            return Ok(Board::default());
        }
        let db = rusqlite::Connection::open_with_flags(&path, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        db.busy_timeout(std::time::Duration::from_secs(5)).map_err(|e| e.to_string())?;
        let row = db.query_row("SELECT data FROM board WHERE id=1", [], |r| r.get::<_, String>(0));
        match row {
            Ok(data) => serde_json::from_str(&data).map_err(|e| format!("board: {e}")),
            Err(rusqlite::Error::QueryReturnedNoRows) => Ok(Board::default()),
            // Another process may have created the file but not the table yet.
            Err(e) if e.to_string().contains("no such table: board") => Ok(Board::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Whether a chat box for `terminal` is open (heartbeat younger than `ALIVE_MS`).
    pub fn box_is_open(&self, terminal: &str, now_ms: u64) -> bool {
        self.alive_path(terminal)
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| t.trim().parse::<u64>().ok())
            .is_some_and(|beat| now_ms.saturating_sub(beat) < ALIVE_MS)
    }

    // ---- writers: only the files a chat client owns ----

    /// Answers a permission request. Create-only, like the box's
    /// `writeTextFile(path, text, null)`: an existing answer is never replaced.
    pub fn write_answer(&self, id: &str, answer: &Answer) -> io::Result<bool> {
        let body = serde_json::to_string(&serde_json::json!({ "answer": answer })).unwrap();
        create_new_atomic(&self.answer_path(id), body.as_bytes())
    }

    /// Tells the hooks the app is running (write every ~2 s): any session's request can then be
    /// answered in it, whether or not that session's chat is open (src/ask.ts `APP_BEAT`).
    pub fn write_app_heartbeat(&self, now_ms: u64) -> io::Result<()> {
        self.write_heartbeat("app", now_ms)
    }

    /// Tells the hooks a chat box is open for `terminal` (write every ~2 s).
    pub fn write_heartbeat(&self, terminal: &str, now_ms: u64) -> io::Result<()> {
        let path = self.alive_path(terminal).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "bad terminal address"))?;
        replace_atomic(&path, now_ms.to_string().as_bytes())
    }
}

/// Waifu's folder (src/paths.ts `waifuHome`): `WAIFU_HOME`, else `~/.config/waifu`. The helpers `waifu install`
/// builds, the shared instructions, seen marks, settings, worktree names and pasted images live there.
pub fn waifu_home() -> PathBuf {
    std::env::var("WAIFU_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(".config/waifu"))
}

/// A worktree's display name, if it was renamed (src/workspace-admin.ts):
/// `<waifu home>/worktree-names/<sha256(path)>.json` = `{path, name}`.
pub fn worktree_name(app_home: &Path, path: &str) -> Option<String> {
    use sha2::{Digest, Sha256};
    let hash: String = Sha256::digest(path.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
    let v: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(app_home.join("worktree-names").join(format!("{hash}.json"))).ok()?).ok()?;
    (v["path"] == path).then(|| v["name"].as_str().map(String::from)).flatten().filter(|n| !n.is_empty())
}

/// A terminal address as a file name (src/paths.ts `fileKey`): `vps/t7` → `vps__t7`.
/// `None` for an address the TS side would refuse.
pub fn file_key(terminal: &str) -> Option<String> {
    let ok = (1..=64).contains(&terminal.len())
        && terminal.bytes().all(|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
        && !terminal.contains("..");
    ok.then(|| terminal.replace('/', "__"))
}

/// Parses a chat log (src/store.ts `parseItems`): blank or broken lines are
/// skipped; v1 lines become `say` items with the `done` face.
pub fn parse_items(text: &str) -> Vec<Item> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let Ok(mut v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if !v["text"].is_string() {
            continue;
        }
        match v["v"].as_u64() {
            Some(2) => {}
            Some(1) => {
                let ts = v["ts"].clone();
                let obj = v.as_object_mut().unwrap();
                obj.insert("v".into(), 2.into());
                obj.insert("kind".into(), "say".into());
                obj.insert("id".into(), format!("v1-{}", ts).into());
                obj.insert("face".into(), "done".into());
            }
            _ => continue,
        }
        if let Ok(item) = serde_json::from_value::<Item>(v) {
            out.push(item);
        }
    }
    out
}

fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

fn tmp_beside(path: &Path) -> PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    path.with_extension(format!("{}.{n}.tmp", std::process::id()))
}

fn write_tmp(path: &Path, body: &[u8]) -> io::Result<PathBuf> {
    use std::os::unix::fs::OpenOptionsExt;
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = tmp_beside(path);
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(body)?;
    f.sync_all()?;
    Ok(tmp)
}

/// Whole-file replace (temp + rename), so readers never see half a file.
fn replace_atomic(path: &Path, body: &[u8]) -> io::Result<()> {
    let tmp = write_tmp(path, body)?;
    fs::rename(&tmp, path).inspect_err(|_| {
        let _ = fs::remove_file(&tmp);
    })
}

/// Atomic create-only: `Ok(false)` if the file already exists.
fn create_new_atomic(path: &Path, body: &[u8]) -> io::Result<bool> {
    let tmp = write_tmp(path, body)?;
    let r = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match r {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_keys_match_ts() {
        assert_eq!(file_key("t7").as_deref(), Some("t7"));
        assert_eq!(file_key("vps/t7").as_deref(), Some("vps__t7"));
        assert_eq!(file_key("a/../b"), None);
        assert_eq!(file_key(""), None);
        assert_eq!(file_key("t 7"), None);
        assert_eq!(file_key(&"x".repeat(65)), None);
    }

    #[test]
    fn the_last_reply_is_read_from_the_end_of_a_long_log() {
        let dir = std::env::temp_dir().join(format!("last-reply-{}", std::process::id()));
        let state = StateDir::new(&dir);
        let path = state.messages_path("t1").unwrap();
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let line = |id: usize, kind: &str, text: &str| {
            format!("{{\"v\":2,\"id\":\"m{id}\",\"kind\":\"{kind}\",\"ts\":{id},\"text\":\"{text}\"}}\n")
        };
        let mut log = String::new();
        for i in 0..4000 {
            log.push_str(&line(i, "say", &format!("Reply {i} with some padding to make the log long enough")));
        }
        log.push_str(&line(4000, "say", "The newest reply."));
        log.push_str(&line(4001, "you", "Thanks"));
        fs::write(&path, &log).unwrap();
        assert!(log.len() > 256 * 1024);
        assert_eq!(state.last_reply("t1").as_deref(), Some("The newest reply."));
        assert_eq!(state.last_reply("t2"), None);
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn parse_items_tolerates_and_upgrades() {
        let log = concat!(
            "{\"v\":2,\"kind\":\"you\",\"id\":\"p1\",\"ts\":1,\"terminal\":\"t1\",\"character\":\"miso\",\"agent\":\"claude\",\"spawn\":\"s\",\"parts\":[{\"t\":\"say\",\"s\":\"hi\"}],\"text\":\"hi\"}\n",
            "not json\n",
            "\n",
            "{\"v\":1,\"ts\":5,\"terminal\":\"t1\",\"character\":\"miso\",\"agent\":\"claude\",\"spawn\":\"s\",\"parts\":[],\"text\":\"old\"}\n",
            "{\"v\":3,\"text\":\"future\"}\n",
            "{\"v\":2,\"kind\":\"say\",\"id\":\"x\"}\n",
        );
        let items = parse_items(log);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, ItemKind::You);
        assert_eq!((items[1].kind, items[1].id.as_str(), items[1].face), (ItemKind::Say, "v1-5", Some(Face::Done)));
    }

    #[test]
    fn answers_are_create_only_and_heartbeat_replaces() {
        let dir = StateDir::new(std::env::temp_dir().join(format!("cs-test-{}", std::process::id())));
        assert!(dir.write_answer("req-1", &Answer::allow()).unwrap());
        assert!(!dir.write_answer("req-1", &Answer::deny()).unwrap());
        assert_eq!(fs::read_to_string(dir.answer_path("req-1")).unwrap(), "{\"answer\":\"allow\"}");
        assert_eq!(dir.answer_path("a/b c").file_name().unwrap(), "a_b_c.json");

        dir.write_heartbeat("vps/t7", 1_000).unwrap();
        dir.write_heartbeat("vps/t7", 9_000).unwrap();
        assert!(dir.box_is_open("vps/t7", 9_000 + ALIVE_MS - 1));
        assert!(!dir.box_is_open("vps/t7", 9_000 + ALIVE_MS));
        assert!(!dir.box_is_open("t9", 10_000));
        let _ = fs::remove_dir_all(dir.path());
    }
}
