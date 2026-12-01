//! Notices companions send the user (`src/inbox.ts` owns the table and writes new ones): the app reads
//! those not dismissed and marks them read (their chat was opened) or dismissed, in place.

use crate::StateDir;
use rusqlite::{Connection, OpenFlags, params};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notice {
    pub id: String,
    pub ts: u64,
    pub updated: u64,
    pub terminal: String,
    pub spawn: String,
    pub character: String,
    pub agent: String,
    pub project: String,
    pub worktree: String,
    /// `pr`, `needs-you`, `done`, `subtasks` or `info`.
    pub kind: String,
    pub title: String,
    pub body: String,
    pub url: String,
    pub key: String,
    /// `unread`, `read` or `dismissed`.
    pub state: String,
}

impl Notice {
    /// The sender's session key, as the Hub's members have it.
    pub fn session(&self) -> String {
        format!("{}:{}", self.terminal, self.spawn)
    }
    pub fn unread(&self) -> bool {
        self.state == "unread"
    }
    /// What the kind says, for a label.
    /// The submission this notice asks the user to decide on. The key says which; what it holds
    /// is read from the submission itself, never from the notice, which its sender wrote.
    pub fn review(&self) -> Option<Review> {
        if self.kind != "needs-you" {
            return None;
        }
        let rest = self.key.strip_prefix("review:")?;
        if let Some(id) = rest.strip_prefix("key-item:") {
            return Some(Review::KeyItem(id.to_string()));
        }
        rest.strip_prefix("memory:").map(|id| Review::Memory(id.to_string()))
    }
    /// Whether this belongs in the review queue: something the user acts on. A blocker or a
    /// question, a submission to decide, a pull request to review, a quest's result (a completed
    /// quest is `done`, or `pr` from before when it carried a URL). A plain report (`info`,
    /// `subtasks`, a `done` that is no quest's) is for the log.
    pub fn queued(&self) -> bool {
        matches!(self.kind.as_str(), "needs-you" | "pr") || (self.kind == "done" && self.key.starts_with("quest:"))
    }
    /// Whether the queue holds this and the user has not seen it yet (a review counts until it is
    /// decided): what the toolbar counts, so that the count falls when a notice is read.
    pub fn waiting(&self) -> bool {
        self.queued() && (self.unread() || self.review().is_some())
    }
    /// Whether this still needs the user: an unread request, or a review until it is decided.
    pub fn needs_attention(&self) -> bool {
        self.kind == "needs-you" && (self.unread() || self.review().is_some())
    }
    pub fn kind_label(&self) -> &'static str {
        match self.kind.as_str() {
            "pr" => "Pull request",
            "needs-you" => "Needs you",
            "done" => "Done",
            "subtasks" => "Waifus done",
            _ => "Notice",
        }
    }
}

/// What a notice asks the user to review, by the id of the thing itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Review {
    /// A companion's change to the Key Items library (`key_items::Submission`).
    KeyItem(String),
    /// A companion's unverified memory.
    Memory(String),
}

impl StateDir {
    pub fn inbox_path(&self) -> PathBuf {
        self.path().join("inbox").join("inbox.sqlite")
    }

    /// Notices not dismissed, newest first (src/inbox.ts `listNotices`): none when there is no inbox yet.
    pub fn read_inbox(&self) -> Result<Vec<Notice>, String> {
        let path = self.inbox_path();
        if !path.exists() {
            return Ok(vec![]);
        }
        let db = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        db.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
        let mut stmt = match db.prepare(
            "SELECT id, ts, updated, terminal, spawn, character, agent, project, worktree, kind, title, body, url, key, state
             FROM notices WHERE state!='dismissed' ORDER BY updated DESC",
        ) {
            Ok(s) => s,
            // Another process may have created the file but not the table yet.
            Err(e) if e.to_string().contains("no such table") => return Ok(vec![]),
            Err(e) => return Err(e.to_string()),
        };
        let rows = stmt
            .query_map([], |r| {
                Ok(Notice {
                    id: r.get(0)?,
                    ts: r.get::<_, i64>(1)?.max(0) as u64,
                    updated: r.get::<_, i64>(2)?.max(0) as u64,
                    terminal: r.get(3)?,
                    spawn: r.get(4)?,
                    character: r.get(5)?,
                    agent: r.get(6)?,
                    project: r.get(7)?,
                    worktree: r.get(8)?,
                    kind: r.get(9)?,
                    title: r.get(10)?,
                    body: r.get(11)?,
                    url: r.get(12)?,
                    key: r.get(13)?,
                    state: r.get(14)?,
                })
            })
            .map_err(|e| e.to_string())?;
        rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
    }

    /// Marks notices `read` or `dismissed` (a dismissed one stays dismissed): `which` picks them by id, by
    /// sender session and kind, or all. Returns how many changed.
    pub fn mark_notices(&self, which: &Which, state: &str) -> Result<usize, String> {
        let path = self.inbox_path();
        if !path.exists() || !matches!(state, "read" | "dismissed") {
            return Ok(0);
        }
        let db = Connection::open(&path).map_err(|e| e.to_string())?;
        db.busy_timeout(Duration::from_secs(5)).map_err(|e| e.to_string())?;
        // A review is dismissed by its decision (`Which::Key`) alone: cleared any other way, its
        // submission would wait where the user no longer sees it.
        let reviews = if state == "dismissed" && !matches!(which, Which::Key(_)) { " AND key NOT LIKE 'review:%'" } else { "" };
        let keep = format!("state!='dismissed' AND state!=?1{reviews}");
        let changed = match which {
            Which::Id(id) => db.execute(&format!("UPDATE notices SET state=?1 WHERE id=?2 AND {keep}"), params![state, id]),
            Which::Session { terminal, spawn, kind } => db.execute(
                &format!(
                    "UPDATE notices SET state=?1 WHERE terminal=?2 AND spawn=?3 AND (?4='' OR kind=?4) AND key NOT LIKE 'review:%' AND {keep}"
                ),
                params![state, terminal, spawn, kind],
            ),
            Which::Seen(seen) => (|| {
                let tx = db.unchecked_transaction()?;
                let mut changed = 0;
                for (id, updated) in seen {
                    changed += tx
                        .execute(&format!("UPDATE notices SET state=?1 WHERE id=?2 AND updated<=?3 AND {keep}"), params![state, id, *updated as i64])?;
                }
                tx.commit()?;
                Ok(changed)
            })(),
            Which::Key(key) => db.execute(&format!("UPDATE notices SET state=?1 WHERE key=?2 AND {keep}"), params![state, key]),
            Which::All => db.execute(&format!("UPDATE notices SET state=?1 WHERE {keep}"), params![state]),
        };
        match changed {
            Ok(n) => Ok(n),
            Err(e) if e.to_string().contains("no such table") => Ok(0),
            Err(e) => Err(e.to_string()),
        }
    }
}

/// How long ago, in the shortest form that still tells signals apart: "now", "5m", "3h", "2d".
pub fn age(now_ms: u64, at_ms: u64) -> String {
    let minutes = now_ms.saturating_sub(at_ms) / 60_000;
    match minutes {
        0 => "now".into(),
        1..=59 => format!("{minutes}m"),
        60..=1439 => format!("{}h", minutes / 60),
        _ => format!("{}d", minutes / 1440),
    }
}

/// Which notices `mark_notices` changes.
#[derive(Debug, Clone)]
pub enum Which {
    Id(String),
    /// Several notices as they were seen: each id with its `updated` then. One that changed since is left alone.
    Seen(Vec<(String, u64)>),
    /// A sender's notices; of one kind, or every kind when `kind` is empty.
    Session {
        terminal: String,
        spawn: String,
        kind: String,
    },
    /// Every notice with this key, whoever sent it: a review that was decided.
    Key(String),
    All,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inbox(dir: &std::path::Path) -> StateDir {
        let state = StateDir::new(dir);
        std::fs::create_dir_all(dir.join("inbox")).unwrap();
        let db = Connection::open(state.inbox_path()).unwrap();
        // The table as src/inbox.ts creates it.
        db.execute_batch(
            "CREATE TABLE notices (id TEXT PRIMARY KEY, ts INTEGER NOT NULL, updated INTEGER NOT NULL, terminal TEXT NOT NULL,
             spawn TEXT NOT NULL, character TEXT NOT NULL, agent TEXT NOT NULL, project TEXT NOT NULL, worktree TEXT NOT NULL,
             kind TEXT NOT NULL, title TEXT NOT NULL, body TEXT NOT NULL, url TEXT NOT NULL, key TEXT NOT NULL, state TEXT NOT NULL);
             INSERT INTO notices VALUES ('a', 1, 1, 't1', 's1', 'mina', 'claude', '/r', '/w', 'needs-you', 'Which?', '', '', '', 'unread');
             INSERT INTO notices VALUES ('b', 2, 3, 't1', 's1', 'mina', 'claude', '/r', '/w', 'pr', 'PR #1', '', 'https://x/1', 'pr-1', 'unread');
             INSERT INTO notices VALUES ('c', 2, 2, 't2', 's2', 'phrongo', 'codex', '/r', '/w', 'done', 'Done', '', '', '', 'dismissed');",
        )
        .unwrap();
        state
    }

    #[test]
    fn the_queue_holds_what_the_user_acts_on() {
        let notice = |kind: &str, key: &str| Notice {
            id: "n".into(),
            ts: 1,
            updated: 1,
            terminal: "t".into(),
            spawn: "s".into(),
            character: "mina".into(),
            agent: "claude".into(),
            project: "/p".into(),
            worktree: "/p".into(),
            kind: kind.into(),
            title: "T".into(),
            body: String::new(),
            url: String::new(),
            key: key.into(),
            state: "read".into(),
        };
        for (kind, key, queued) in [
            ("needs-you", "", true),
            ("needs-you", "review:key-item:1", true),
            ("needs-you", "quest:1", true),
            ("pr", "", true),
            ("pr", "quest:1", true),
            ("done", "quest:1", true),
            ("done", "", false),
            ("done", "build", false),
            ("subtasks", "", false),
            ("info", "", false),
        ] {
            assert_eq!(notice(kind, key).queued(), queued, "{kind} {key}");
        }
        // Read notices stay in the queue until cleared, and no longer count as waiting; a review does until decided.
        assert!(!notice("pr", "").waiting() && notice("needs-you", "review:key-item:1").waiting());
        let mut unread = notice("pr", "");
        unread.state = "unread".into();
        assert!(unread.waiting());
        unread.kind = "info".into();
        assert!(!unread.waiting(), "what is not in the queue never waits");
    }

    #[test]
    fn an_age_is_short_and_never_negative() {
        let now = 10 * 86_400_000;
        assert_eq!(age(now, now + 5_000), "now", "a clock that runs ahead");
        assert_eq!(age(now, now - 59_000), "now");
        assert_eq!(age(now, now - 5 * 60_000), "5m");
        assert_eq!(age(now, now - 59 * 60_000 - 59_000), "59m");
        assert_eq!(age(now, now - 3 * 3_600_000), "3h");
        assert_eq!(age(now, now - 49 * 3_600_000), "2d");
    }

    #[test]
    fn several_notices_are_cleared_as_they_were_seen() {
        let dir = std::env::temp_dir().join(format!("inbox-seen-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = inbox(&dir);
        // "b" was listed when its `updated` was 2, and has changed since (3): it stays.
        let seen = Which::Seen(vec![("a".into(), 1), ("b".into(), 2), ("gone".into(), 9)]);
        assert_eq!(state.mark_notices(&seen, "dismissed").unwrap(), 1);
        assert_eq!(state.read_inbox().unwrap().iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["b"]);
        assert_eq!(state.mark_notices(&Which::Seen(vec![("b".into(), 3)]), "dismissed").unwrap(), 1);
        assert!(state.read_inbox().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_undismissed_newest_first_and_marks_in_place() {
        let dir = std::env::temp_dir().join(format!("inbox-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let state = inbox(&dir);
        let ids = |s: &StateDir| s.read_inbox().unwrap().iter().map(|n| (n.id.clone(), n.state.clone())).collect::<Vec<_>>();
        assert_eq!(ids(&state), [("b".into(), "unread".into()), ("a".into(), "unread".into())]);
        assert_eq!(state.mark_notices(&Which::Id("b".into()), "read").unwrap(), 1);
        assert_eq!(state.mark_notices(&Which::Id("b".into()), "read").unwrap(), 0);
        let needs = Which::Session { terminal: "t1".into(), spawn: "s1".into(), kind: "needs-you".into() };
        assert_eq!(state.mark_notices(&needs, "dismissed").unwrap(), 1, "answering the sender clears what it asked");
        assert_eq!(state.mark_notices(&Which::Id("a".into()), "read").unwrap(), 0, "a dismissed notice stays dismissed");
        assert_eq!(ids(&state), [("b".into(), "read".into())]);
        assert_eq!(state.mark_notices(&Which::All, "dismissed").unwrap(), 1);
        assert!(state.read_inbox().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(StateDir::new(&dir).read_inbox().unwrap().is_empty(), "no inbox yet");
    }
}
