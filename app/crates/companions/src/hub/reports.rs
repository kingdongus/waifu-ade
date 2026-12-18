//! What the state directory says about the companions on the field, read once a second: who is
//! waiting on an approval, whose turn is done, and which finished turns the user has seen.
use companion_hub::world::Member;
use companion_state::StateDir;
use companion_state::seen::{self, Seen};
use companion_state::types::{AskRecord, Face, StatusRecord};
use std::collections::{HashMap, HashSet};
use std::path::Path;

#[derive(Default)]
pub(super) struct Reports {
    /// The approval requests open for the sessions on the field, by terminal.
    pending: HashMap<String, AskRecord>,
    /// Each terminal's status file.
    statuses: HashMap<String, StatusRecord>,
    /// The finished turns the user has seen.
    seen: Seen,
    /// The relay feed as last read: it is taken in again only when it differs.
    feed: Option<String>,
}

impl Reports {
    /// Whether the session on this terminal has an approval request open.
    pub fn asking(&self, terminal: &str) -> bool {
        self.pending.contains_key(terminal)
    }

    pub fn pending(&self) -> &HashMap<String, AskRecord> {
        &self.pending
    }

    /// The face the session `spawn` on `terminal` last reported.
    pub fn face(&self, terminal: &str, spawn: &str) -> Option<&Face> {
        self.statuses.get(terminal).filter(|s| s.spawn == spawn).map(|s| &s.status)
    }

    /// When the session `spawn` on `terminal` last reported its state, in ms.
    pub fn status_ts(&self, terminal: &str, spawn: &str) -> Option<u64> {
        self.statuses.get(terminal).filter(|s| s.spawn.is_empty() || s.spawn == spawn).map(|s| s.ts)
    }

    /// Whether that session finished a turn the user has not seen.
    pub fn has_news(&self, terminal: &str, spawn: &str) -> bool {
        seen::has_news(self.statuses.get(terminal), terminal, spawn, &self.seen)
    }

    /// Read the approval requests of the companions on the field. A request left by an earlier
    /// session on the same terminal is not this one's.
    pub fn read_asks(&mut self, state: &StateDir, members: &[Member]) {
        self.pending = members
            .iter()
            .filter_map(|m| state.read_ask(&m.terminal).filter(|a| a.spawn == m.spawn).map(|request| (m.terminal.clone(), request)))
            .collect();
    }

    /// Read the statuses and what was seen. A chat open on the shown field counts as looking: a
    /// turn finished in a session in `shown` (session keys) is marked seen at the turn's time.
    pub fn read_statuses(&mut self, state: &StateDir, app_home: &Path, members: &[Member], shown: &HashSet<String>) {
        self.statuses = members.iter().filter_map(|m| state.read_status(&m.terminal).map(|s| (m.terminal.clone(), s))).collect();
        self.seen = seen::read_seen(app_home);
        let mut marked = false;
        for (terminal, spawn, ts) in turns_to_mark(members, shown, &self.statuses, &self.seen) {
            marked |= seen::mark_seen(app_home, terminal, spawn, ts).unwrap_or(false);
        }
        if marked {
            self.seen = seen::read_seen(app_home);
        }
    }

    /// Whether the relay feed differs from what was last read; it is then what was last read.
    pub fn take_feed(&mut self, text: Option<String>) -> Option<&str> {
        if text == self.feed {
            return None;
        }
        self.feed = text;
        Some(self.feed.as_deref().unwrap_or(""))
    }
}

/// The finished turns to mark as seen now: (terminal, spawn, the turn's time) for each companion
/// whose chat is shown, whose status is "done" for this very session (or names none), and whose
/// turn is newer than what was seen of that session.
fn turns_to_mark<'a>(
    members: &'a [Member],
    shown: &HashSet<String>,
    statuses: &HashMap<String, StatusRecord>,
    seen: &Seen,
) -> Vec<(&'a str, &'a str, u64)> {
    members
        .iter()
        .filter(|m| shown.contains(&m.key())) // the chat shows this very session, not an older spawn's
        .filter_map(|m| {
            let s = statuses.get(&m.terminal)?;
            (s.status == Face::Done && (s.spawn.is_empty() || s.spawn == m.spawn) && seen::seen_at(seen, &m.terminal, &m.spawn) < s.ts)
                .then_some((m.terminal.as_str(), m.spawn.as_str(), s.ts))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_state::seen::SeenMark;

    fn member(terminal: &str, spawn: &str) -> Member {
        serde_json::from_value(serde_json::json!({
            "terminal": terminal, "spawn": spawn, "character": "mina", "project": "/p", "worktree": "/p"
        }))
        .unwrap()
    }

    fn status(face: Face, ts: u64, spawn: &str) -> StatusRecord {
        StatusRecord { status: face, ts, spawn: spawn.into(), failure: None }
    }

    fn shown(members: &[Member]) -> HashSet<String> {
        members.iter().map(Member::key).collect()
    }

    #[test]
    fn a_finished_turn_in_a_shown_chat_is_marked_once() {
        let members = [member("t1", "s1")];
        let statuses = HashMap::from([("t1".to_string(), status(Face::Done, 50, "s1"))]);
        let mut seen = Seen::new();
        assert_eq!(turns_to_mark(&members, &shown(&members), &statuses, &seen), [("t1", "s1", 50)]);
        seen.insert("t1".into(), SeenMark { spawn: "s1".into(), ts: 50 });
        assert!(turns_to_mark(&members, &shown(&members), &statuses, &seen).is_empty());
        // A newer turn of the same session is news again.
        let statuses = HashMap::from([("t1".to_string(), status(Face::Done, 60, "s1"))]);
        assert_eq!(turns_to_mark(&members, &shown(&members), &statuses, &seen), [("t1", "s1", 60)]);
    }

    #[test]
    fn nothing_is_marked_for_a_chat_that_is_not_shown_or_a_turn_that_is_not_done() {
        let members = [member("t1", "s1"), member("t2", "s2")];
        let statuses =
            HashMap::from([("t1".to_string(), status(Face::Done, 50, "s1")), ("t2".to_string(), status(Face::Working, 50, "s2"))]);
        assert!(turns_to_mark(&members, &HashSet::new(), &statuses, &Seen::new()).is_empty());
        assert_eq!(turns_to_mark(&members, &shown(&members), &statuses, &Seen::new()), [("t1", "s1", 50)]);
    }

    /// The terminal was reused: the status file still speaks of the session before.
    #[test]
    fn an_older_sessions_status_is_not_this_ones() {
        let members = [member("t1", "s2")];
        let old = HashMap::from([("t1".to_string(), status(Face::Done, 50, "s1"))]);
        assert!(turns_to_mark(&members, &shown(&members), &old, &Seen::new()).is_empty());
        // A status that names no session is taken as this one's.
        let unnamed = HashMap::from([("t1".to_string(), status(Face::Done, 50, ""))]);
        assert_eq!(turns_to_mark(&members, &shown(&members), &unnamed, &Seen::new()), [("t1", "s2", 50)]);
        // What was seen of the session before does not count for this one.
        let seen = Seen::from([("t1".to_string(), SeenMark { spawn: "s1".into(), ts: 99 })]);
        assert_eq!(turns_to_mark(&members, &shown(&members), &unnamed, &seen), [("t1", "s2", 50)]);
    }

    #[test]
    fn a_status_and_news_are_those_of_the_session_asked_about() {
        let mut n = Reports::default();
        n.statuses.insert("t1".into(), status(Face::Done, 50, "s1"));
        assert_eq!(n.face("t1", "s1"), Some(&Face::Done));
        assert_eq!(n.face("t1", "s2"), None);
        assert_eq!(n.face("t9", "s1"), None);
        assert!(n.has_news("t1", "s1"));
        assert!(!n.has_news("t1", "s2"));
        n.seen.insert("t1".into(), SeenMark { spawn: "s1".into(), ts: 50 });
        assert!(!n.has_news("t1", "s1"));
    }

    #[test]
    fn the_feed_is_taken_only_when_it_differs() {
        let mut n = Reports::default();
        assert_eq!(n.take_feed(None), None, "no feed yet, as before");
        assert_eq!(n.take_feed(Some("[1]".into())), Some("[1]"));
        assert_eq!(n.take_feed(Some("[1]".into())), None);
        assert_eq!(n.take_feed(Some("[1,2]".into())), Some("[1,2]"));
        // The file went away: that is a change, with nothing in it.
        assert_eq!(n.take_feed(None), Some(""));
        assert_eq!(n.take_feed(None), None);
    }
}
