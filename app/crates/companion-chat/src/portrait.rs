//! Which face a companion shows, and the "Thinking…" row while a reply is due.

use companion_state::Face;

/// Inputs to the face.
#[derive(Debug, Clone, Copy, Default)]
pub struct FaceInputs<'a> {
    /// The terminal's status word from the core (OSC 7501), if it reports one.
    pub word: Option<&'a str>,
    /// A separate error report (`term.report.state`).
    pub report: Option<&'a str>,
    /// A host-level agent status, when there is one; herdr-core's word for the terminal stands in otherwise.
    pub agent: Option<&'a str>,
    /// The hook-written status file, for agents that don't report.
    pub file_status: Option<Face>,
    /// A reply is being typed out.
    pub typing: bool,
    /// "done" lingers a few seconds after a line.
    pub linger: bool,
    /// A permission question is waiting in the chat.
    pub asking: bool,
}

/// An error report first, then a question; while a line is typed the turn is
/// over, so "done" beats a stale "working"; then live status; then the status file.
pub fn portrait_state(i: FaceInputs) -> Face {
    if i.report == Some("error") || i.word == Some("error") {
        return Face::Error;
    }
    if i.asking {
        return Face::Blocked;
    }
    let live = i.agent.or(i.word.filter(|w| !w.is_empty() && *w != "unknown"));
    if live == Some("blocked") {
        return Face::Blocked;
    }
    if i.typing {
        return Face::Done;
    }
    if live == Some("working") {
        return Face::Working;
    }
    if i.linger || live == Some("done") {
        return Face::Done;
    }
    if live.is_none() && i.file_status == Some(Face::Working) {
        return Face::Working;
    }
    if live.is_none() && i.file_status == Some(Face::Error) {
        return Face::Error;
    }
    Face::Idle
}

pub fn face_word(f: Face) -> &'static str {
    match f {
        Face::Idle | Face::Other => "idle",
        Face::Working => "working",
        Face::Blocked => "blocked",
        Face::Done => "done",
        Face::Error => "error",
    }
}

/// A prompt the chat sent and is waiting on.
#[derive(Debug, Clone)]
pub struct Waiting {
    pub sent_ms: u64,
    /// Item ids already in the log when it was sent.
    pub known_ids: Vec<String>,
    /// The agent has started on it (so a later idle means it finished without a reply).
    pub active: bool,
}

/// How long after a prompt was sent a session that still reports no work counts as free again: a
/// turn can be over before its start was ever seen.
pub const QUEUE_GRACE_MS: u64 = 20_000;

/// Whether the next message the user queued may be sent now: the session is there, at rest, and
/// nothing of ours is on its way. `waiting`: the prompt the chat last sent, as whether its turn was
/// seen to start and how long ago it was sent. A session that waits for the user (a permission, a
/// question) is not at rest: Enter there would answer its prompt.
pub fn queue_ready(status: Option<&str>, alive: bool, asking: bool, busy: bool, waiting: Option<(bool, u64)>) -> bool {
    if !alive || asking || busy || !matches!(status, Some("idle" | "done")) {
        return false;
    }
    match waiting {
        None => true,
        Some((started, age_ms)) => started || age_ms >= QUEUE_GRACE_MS,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Indicator {
    pub state: Face,
    pub text: &'static str,
}

pub struct ReplyInputs<'a> {
    /// Live status word (core status, else the status file's).
    pub status: Option<&'a str>,
    /// The terminal still exists.
    pub alive: bool,
    pub asking: bool,
    /// The newest item is a prompt.
    pub last_is_prompt: bool,
}

/// The temporary row under your prompt while a reply is due; `None` when none is.
/// Updates `waiting`: cleared by a new reply, marked active.
pub fn reply_indicator(waiting: &mut Option<Waiting>, i: ReplyInputs, new_reply_since: impl Fn(&Waiting) -> bool) -> Option<Indicator> {
    if waiting.as_ref().is_some_and(&new_reply_since) {
        *waiting = None;
    }
    if waiting.is_none() && (!i.last_is_prompt || !matches!(i.status, Some("working" | "blocked"))) {
        return None;
    }
    if !i.alive {
        return Some(Indicator { state: Face::Error, text: "Session ended before a reply arrived." });
    }
    if i.asking || i.status == Some("blocked") {
        if let Some(w) = waiting.as_mut() {
            w.active = true;
        }
        return Some(Indicator { state: Face::Blocked, text: "Waiting for your input…" });
    }
    if i.status == Some("error") {
        return Some(Indicator { state: Face::Error, text: "Something went wrong. Check the terminal." });
    }
    if i.status == Some("working")
        && let Some(w) = waiting.as_mut()
    {
        w.active = true;
    }
    if waiting.as_ref().is_some_and(|w| w.active) && matches!(i.status, Some("idle" | "done")) {
        return Some(Indicator { state: Face::Idle, text: "Finished without a reply. Check the terminal." });
    }
    Some(Indicator { state: Face::Working, text: "Thinking…" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_queued_message_goes_when_the_session_is_at_rest() {
        // At rest, nothing of ours under way.
        assert!(queue_ready(Some("idle"), true, false, false, None));
        assert!(queue_ready(Some("done"), true, false, false, None));
        // Working, waiting for the user, gone, or a send or a stop of ours in flight: not now.
        assert!(!queue_ready(Some("working"), true, false, false, None));
        assert!(!queue_ready(Some("blocked"), true, false, false, None));
        assert!(!queue_ready(Some("error"), true, false, false, None));
        assert!(!queue_ready(None, true, false, false, None));
        assert!(!queue_ready(Some("idle"), false, false, false, None));
        assert!(!queue_ready(Some("idle"), true, true, false, None));
        assert!(!queue_ready(Some("idle"), true, false, true, None));
        // A prompt was just sent and its turn has not been seen to start: the rest it reports is from before.
        assert!(!queue_ready(Some("idle"), true, false, false, Some((false, 1_000))));
        // Its turn started and is over.
        assert!(queue_ready(Some("done"), true, false, false, Some((true, 1_000))));
        // A turn too short to be seen: free again after the grace.
        assert!(queue_ready(Some("idle"), true, false, false, Some((false, QUEUE_GRACE_MS))));
    }

    fn ri(waiting: &mut Option<Waiting>, status: Option<&str>, alive: bool, last_is_prompt: bool, new_reply: bool) -> Option<&'static str> {
        reply_indicator(waiting, ReplyInputs { status, alive, asking: false, last_is_prompt }, |_| new_reply).map(|i| i.text)
    }

    #[test]
    fn indicator_follows_a_turn() {
        let mut w = Some(Waiting { sent_ms: 0, known_ids: vec![], active: false });
        assert_eq!(ri(&mut w, Some("idle"), true, true, false), Some("Thinking…")); // sent, not yet picked up
        assert_eq!(ri(&mut w, Some("working"), true, true, false), Some("Thinking…"));
        assert!(w.as_ref().unwrap().active);
        assert_eq!(ri(&mut w, Some("blocked"), true, true, false), Some("Waiting for your input…"));
        assert_eq!(ri(&mut w, Some("done"), true, true, false), Some("Finished without a reply. Check the terminal."));
        assert_eq!(ri(&mut w, Some("done"), true, false, true), None); // a reply arrived
        assert!(w.is_none());
        // Not waiting: only a prompt left while the agent works shows the row.
        assert_eq!(ri(&mut None, Some("working"), true, true, false), Some("Thinking…"));
        assert_eq!(ri(&mut None, Some("working"), true, false, false), None);
        assert_eq!(ri(&mut None, Some("working"), false, true, false), Some("Session ended before a reply arrived."));
        assert_eq!(ri(&mut None, Some("idle"), true, true, false), None);
    }
}
