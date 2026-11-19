//! The notifications the app has shown, kept for a while so that one that came and went can still be read:
//! a waifu's notice, a worktree that was deleted, a message that could not be sent. The app's own record,
//! in its folder; nothing else reads it.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// How long a notification is kept.
pub const KEEP_MS: u64 = 8 * 3_600_000;
/// More than this many are not kept, however recent: the oldest go first.
pub const KEEP_MOST: usize = 400;

/// One notification, as it was shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub ts: u64,
    pub title: String,
    pub message: String,
    /// The waifu it came from, and her session, when it was a waifu's notice.
    pub character: Option<String>,
    pub terminal: Option<String>,
    pub spawn: Option<String>,
    /// A link it carried.
    pub url: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Log {
    /// Oldest first.
    pub entries: Vec<Entry>,
    /// Everything up to this time has been looked at.
    pub seen_ts: u64,
}

impl Log {
    fn path(app_home: &Path) -> PathBuf {
        app_home.join("notifications.json")
    }

    /// The saved log without what is too old; a missing or unreadable file is an empty one.
    pub fn read(app_home: &Path, now_ms: u64) -> Log {
        let mut log: Log = fs::read_to_string(Self::path(app_home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        log.prune(now_ms);
        log
    }

    pub fn write(&self, app_home: &Path) -> io::Result<()> {
        fs::create_dir_all(app_home)?;
        crate::replace_atomic(&Self::path(app_home), serde_json::to_string(self).map_err(io::Error::other)?.as_bytes())
    }

    /// Adds a notification. The same one again within a few seconds (a toast shown twice) is not added twice.
    pub fn push(&mut self, entry: Entry) {
        let again = self
            .entries
            .iter()
            .rev()
            .take(8)
            .any(|e| e.title == entry.title && e.message == entry.message && entry.ts.saturating_sub(e.ts) < 5_000);
        if again {
            return;
        }
        let now = entry.ts;
        self.entries.push(entry);
        self.prune(now);
    }

    /// Drops what is older than [`KEEP_MS`] and what is beyond [`KEEP_MOST`]. True when something went.
    pub fn prune(&mut self, now_ms: u64) -> bool {
        let before = self.entries.len();
        self.entries.retain(|e| now_ms.saturating_sub(e.ts) <= KEEP_MS);
        if self.entries.len() > KEEP_MOST {
            let extra = self.entries.len() - KEEP_MOST;
            self.entries.drain(..extra);
        }
        self.entries.len() != before
    }

    /// How many have come since the log was last looked at.
    pub fn unseen(&self) -> usize {
        self.entries.iter().filter(|e| e.ts > self.seen_ts).count()
    }

    /// The log has been looked at now.
    pub fn mark_seen(&mut self, now_ms: u64) -> bool {
        let had = self.unseen() > 0;
        self.seen_ts = now_ms;
        had
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(ts: u64, title: &str) -> Entry {
        Entry { ts, title: title.into(), message: "m".into(), ..Default::default() }
    }

    #[test]
    fn notifications_are_kept_for_eight_hours_and_counted_until_looked_at() {
        let mut log = Log::default();
        log.push(entry(1_000, "a"));
        log.push(entry(2_000, "a"));
        assert_eq!(log.entries.len(), 1, "the same toast again a moment later is one notification");
        log.push(entry(10_000, "a"));
        log.push(entry(20_000, "b"));
        assert_eq!((log.entries.len(), log.unseen()), (3, 3));
        assert!(log.mark_seen(15_000) && log.unseen() == 1);
        assert!(log.mark_seen(30_000) && log.unseen() == 0 && !log.mark_seen(31_000));
        // Eight hours on, the first two are gone; a new one prunes as it comes.
        assert!(log.prune(10_500 + KEEP_MS));
        assert_eq!(log.entries.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["b"]);
        log.push(entry(20_001 + KEEP_MS, "c"));
        assert_eq!(log.entries.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["c"]);
        for n in 0..(KEEP_MOST as u64 + 5) {
            log.push(entry(20_002 + KEEP_MS + n * 6_000, "burst"));
        }
        assert_eq!(log.entries.len(), KEEP_MOST);
    }

    #[test]
    fn the_log_is_read_back_without_what_has_grown_old() {
        let dir = std::env::temp_dir().join(format!("notifications-{}-{}", std::process::id(), line!()));
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(Log::read(&dir, 0), Log::default());
        let mut log = Log::default();
        log.push(entry(1_000, "old"));
        log.push(entry(KEEP_MS, "new"));
        log.seen_ts = 5;
        log.write(&dir).unwrap();
        assert_eq!(Log::read(&dir, KEEP_MS + 500), log);
        assert_eq!(Log::read(&dir, KEEP_MS + 2_000).entries.len(), 1);
        fs::write(dir.join("notifications.json"), "{").unwrap();
        assert_eq!(Log::read(&dir, 0), Log::default());
        let _ = fs::remove_dir_all(&dir);
    }
}
