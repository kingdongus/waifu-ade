//! Which companions have news for you (mod/companion/news.js). A companion's
//! turn ends when its status file says "done" at a time; it counts as seen once
//! a chat for it was visibly open at or after that time. The marks live in the
//! app home, shared with the mod: `<waifu home>/seen.json`,
//! `{ "<terminal>": { "spawn": "...", "ts": <ms> } }`.

use crate::types::{Face, StatusRecord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::{fs, io};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeenMark {
    pub spawn: String,
    pub ts: u64,
}

pub type Seen = BTreeMap<String, SeenMark>;

pub fn seen_path(app_home: &Path) -> PathBuf {
    app_home.join("seen.json")
}

/// The marks on disk; an unreadable file reads as none.
pub fn read_seen(app_home: &Path) -> Seen {
    fs::read_to_string(seen_path(app_home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// news.js `seenAt`: when a chat for this session was last visibly open, as its status time then (0: never).
pub fn seen_at(seen: &Seen, terminal: &str, spawn: &str) -> u64 {
    seen.get(terminal).filter(|m| m.spawn == spawn).map_or(0, |m| m.ts)
}

/// news.js `canHaveNews`: only a companion that is not working or waiting on you can have news.
pub fn can_have_news(state: Option<&str>) -> bool {
    !matches!(state, Some("working") | Some("blocked"))
}

/// news.js `hasNews`: the last turn ended (per the status record) after a chat for it was last visibly open.
pub fn has_news(status: Option<&StatusRecord>, terminal: &str, spawn: &str, seen: &Seen) -> bool {
    status.is_some_and(|s| s.status == Face::Done && (s.spawn.is_empty() || s.spawn == spawn) && s.ts > seen_at(seen, terminal, spawn))
}

/// news.js `markSeen`: a turn that ended at `ts` or earlier counts as seen. The mod writes this file
/// with an expected-text check and merges on conflict; this does the same: the file is replaced only
/// while it still reads as it did, else the newer marks are taken and the write retried.
/// Returns whether anything changed.
pub fn mark_seen(app_home: &Path, terminal: &str, spawn: &str, ts: u64) -> io::Result<bool> {
    if terminal.is_empty() || ts == 0 {
        return Ok(false);
    }
    let path = seen_path(app_home);
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    for _ in 0..3 {
        let before = fs::read_to_string(&path).ok();
        let mut seen: Seen = before.as_deref().and_then(|t| serde_json::from_str(t).ok()).unwrap_or_default();
        if seen_at(&seen, terminal, spawn) >= ts {
            return Ok(false);
        }
        seen.insert(terminal.to_string(), SeenMark { spawn: spawn.to_string(), ts });
        let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp, serde_json::to_string(&seen)?)?;
        if fs::read_to_string(&path).ok() != before {
            let _ = fs::remove_file(&tmp); // someone wrote meanwhile: take their marks and go again
            continue;
        }
        fs::rename(&tmp, &path)?;
        return Ok(true);
    }
    Err(io::Error::other("seen.json kept changing under us"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(face: Face, ts: u64, spawn: &str) -> StatusRecord {
        StatusRecord { status: face, ts, spawn: spawn.into() }
    }

    #[test]
    fn news_follows_the_mod() {
        let home = std::env::temp_dir().join(format!("seen-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert!(read_seen(&home).is_empty());
        let seen = read_seen(&home);
        assert!(has_news(Some(&status(Face::Done, 100, "s1")), "t1", "s1", &seen), "a finished turn nobody looked at");
        assert!(!has_news(Some(&status(Face::Working, 100, "s1")), "t1", "s1", &seen), "working is not news");
        assert!(!has_news(Some(&status(Face::Done, 100, "other")), "t1", "s1", &seen), "another spawn's record");
        assert!(has_news(Some(&status(Face::Done, 100, "")), "t1", "s1", &seen), "a record without a spawn counts");
        assert!(mark_seen(&home, "t1", "s1", 100).unwrap());
        assert!(!mark_seen(&home, "t1", "s1", 90).unwrap(), "an older mark changes nothing");
        let seen = read_seen(&home);
        assert_eq!(seen_at(&seen, "t1", "s1"), 100);
        assert!(!has_news(Some(&status(Face::Done, 100, "s1")), "t1", "s1", &seen), "seen at its time");
        assert!(has_news(Some(&status(Face::Done, 101, "s1")), "t1", "s1", &seen), "a later turn is news again");
        assert_eq!(seen_at(&seen, "t1", "s2"), 0, "a respawn starts unseen");
        assert!(can_have_news(Some("done")) && can_have_news(None) && !can_have_news(Some("blocked")));
        // the file is the mod's shape
        let text = fs::read_to_string(seen_path(&home)).unwrap();
        assert_eq!(text, r#"{"t1":{"spawn":"s1","ts":100}}"#);
        let _ = fs::remove_dir_all(&home);
    }
}
