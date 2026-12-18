//! Which face a companion shows, and the row under the chat while a reply is due.

use std::borrow::Cow;

use companion_state::{Face, Failure};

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
    ready(status, alive, asking, busy, waiting, false)
}

/// Whether a message the user sends now goes to her at once. As [`queue_ready`], and also after a turn that
/// failed (the provider could not be reached, say): her session is at rest then, and a message is what sets
/// it going again. The queue does not do that by itself, or an outage would use up every queued message.
pub fn hand_ready(status: Option<&str>, alive: bool, asking: bool, busy: bool, waiting: Option<(bool, u64)>) -> bool {
    ready(status, alive, asking, busy, waiting, true)
}

fn ready(status: Option<&str>, alive: bool, asking: bool, busy: bool, waiting: Option<(bool, u64)>, after_failure: bool) -> bool {
    let at_rest = matches!(status, Some("idle" | "done")) || (after_failure && status == Some("error"));
    if !alive || asking || busy || !at_rest {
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
    pub text: Cow<'static, str>,
    /// For a row that only says the waifu is busy: how far it has escalated ([`crate::busy::step`]).
    pub step: Option<usize>,
}

impl Indicator {
    fn plain(state: Face, text: &'static str) -> Self {
        Indicator { state, text: text.into(), step: None }
    }

    fn busy(turn_ms: u64) -> Self {
        let step = crate::busy::step(turn_ms);
        Indicator { state: Face::Working, text: crate::busy::text(step).into(), step: Some(step) }
    }
}

#[derive(Clone, Copy)]
pub struct ReplyInputs<'a> {
    /// Live status word (core status, else the status file's).
    pub status: Option<&'a str>,
    /// The terminal still exists.
    pub alive: bool,
    pub asking: bool,
    /// The newest item is a prompt.
    pub last_is_prompt: bool,
    /// The time now, on the clock `Waiting::sent_ms` is on.
    pub now_ms: u64,
    /// When the newest item was written, on the same clock.
    pub last_ms: Option<u64>,
    /// How long the session's turn has run (0 while it has not started): the busy row escalates with it.
    pub turn_ms: u64,
    /// With status `error`: what the harness said went wrong, when it said.
    pub failure: Option<&'a Failure>,
}

/// How long a session must keep working after its last message before the chat says it is still at it:
/// long enough that the end of an ordinary turn, which reports rest a moment after its reply, shows no row.
pub const STILL_WORKING_MS: u64 = 5_000;

/// How long a session may stay at rest after a prompt was sent before the chat says that the prompt does
/// not seem to have arrived (a dialog in the terminal can take the keys meant for the prompt).
pub const UNSEEN_MS: u64 = 30_000;

/// The temporary row under your prompt while a reply is due; `None` when none is.
/// Updates `waiting`: cleared by a new reply, marked active.
/// The row a failed turn leaves: what kind of failure it was, then the harness's own words for it
/// ("Usage limit reached: You've hit your … limit · resets 4am").
pub fn failure_text(failure: Option<&Failure>) -> Cow<'static, str> {
    const GENERIC: &str = "Something went wrong. Check the terminal.";
    let Some(f) = failure else { return GENERIC.into() };
    // Claude Code's StopFailure kinds.
    let kind = match f.kind.as_str() {
        "rate_limit" => "Usage limit reached",
        "authentication_failed" => "Not signed in",
        "oauth_org_not_allowed" => "This organization may not use it",
        "account_on_hold" => "Account on hold",
        "billing_error" => "Billing problem",
        "invalid_request" => "The request was refused",
        "model_not_found" => "Model not found",
        "server_error" => "The API failed or is overloaded",
        "max_output_tokens" => "The reply ran out of room",
        "cloud_credential_error" => "Cloud credentials did not load",
        _ => "Something went wrong",
    };
    let said: String = f.text.split_whitespace().collect::<Vec<_>>().join(" ");
    if said.is_empty() || said.eq_ignore_ascii_case(kind) {
        return format!("{kind}. Check the terminal.").into();
    }
    format!("{kind}: {}", said.chars().take(400).collect::<String>()).into()
}

pub fn reply_indicator(waiting: &mut Option<Waiting>, i: ReplyInputs, new_reply_since: impl Fn(&Waiting) -> bool) -> Option<Indicator> {
    if waiting.as_ref().is_some_and(&new_reply_since) {
        *waiting = None;
    }
    if waiting.is_none() && !i.last_is_prompt {
        // A message in the middle of a turn ("I'll keep watching CI") reads like its end: while the session
        // works on after it, the row says so.
        let quiet = i.last_ms.is_some_and(|t| i.now_ms.saturating_sub(t) >= STILL_WORKING_MS);
        return (i.alive && i.status == Some("working") && quiet).then(|| Indicator::busy(i.turn_ms));
    }
    // A failed turn the harness explained left the newest prompt unanswered: why stays said, also in a chat
    // opened after it. A bare error word, without the harness's report, says nothing about this prompt.
    let unanswered_failure = i.status == Some("error") && i.alive && i.failure.is_some();
    if waiting.is_none() && !matches!(i.status, Some("working" | "blocked")) && !unanswered_failure {
        return None;
    }
    if !i.alive {
        return Some(Indicator::plain(Face::Error, "Session ended before a reply arrived."));
    }
    if i.asking || i.status == Some("blocked") {
        if let Some(w) = waiting.as_mut() {
            w.active = true;
        }
        return Some(Indicator::plain(Face::Blocked, "Waiting for your input…"));
    }
    if i.status == Some("error") {
        return Some(Indicator { state: Face::Error, text: failure_text(i.failure), step: None });
    }
    if i.status == Some("working")
        && let Some(w) = waiting.as_mut()
    {
        w.active = true;
    }
    if waiting.as_ref().is_some_and(|w| w.active) && matches!(i.status, Some("idle" | "done")) {
        return Some(Indicator::plain(Face::Idle, "Finished without a reply. Check the terminal."));
    }
    // Sent a while ago, and she has been at rest ever since: nothing says the prompt reached her.
    if waiting.as_ref().is_some_and(|w| !w.active && i.now_ms.saturating_sub(w.sent_ms) >= UNSEEN_MS)
        && matches!(i.status, Some("idle" | "done"))
    {
        return Some(Indicator::plain(
            Face::Idle,
            "No sign that your message arrived. Check the terminal, and send it again if it is not there.",
        ));
    }
    Some(Indicator::busy(i.turn_ms))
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
        // After a failed turn a message sent by hand goes at once; the queue does not start again by itself.
        assert!(hand_ready(Some("error"), true, false, false, None) && !queue_ready(Some("error"), true, false, false, None));
        assert!(hand_ready(Some("idle"), true, false, false, None) && !hand_ready(Some("working"), true, false, false, None));
        assert!(!hand_ready(Some("error"), true, true, false, None) && !hand_ready(Some("error"), false, false, false, None));
        // A prompt was just sent and its turn has not been seen to start: the rest it reports is from before.
        assert!(!queue_ready(Some("idle"), true, false, false, Some((false, 1_000))));
        // Its turn started and is over.
        assert!(queue_ready(Some("done"), true, false, false, Some((true, 1_000))));
        // A turn too short to be seen: free again after the grace.
        assert!(queue_ready(Some("idle"), true, false, false, Some((false, QUEUE_GRACE_MS))));
    }

    fn ri(waiting: &mut Option<Waiting>, status: Option<&str>, alive: bool, last_is_prompt: bool, new_reply: bool) -> Option<&'static str> {
        ri_at(waiting, status, alive, last_is_prompt, new_reply, 1000)
    }

    fn ri_at(
        waiting: &mut Option<Waiting>,
        status: Option<&str>,
        alive: bool,
        last_is_prompt: bool,
        new_reply: bool,
        now_ms: u64,
    ) -> Option<&'static str> {
        reply_indicator(
            waiting,
            ReplyInputs { status, alive, asking: false, last_is_prompt, now_ms, last_ms: Some(0), turn_ms: 0, failure: None },
            |_| new_reply,
        )
        .map(|i| match i.text {
            Cow::Borrowed(text) => text,
            Cow::Owned(text) => panic!("a fixed text was expected, not {text}"),
        })
    }

    #[test]
    fn a_prompt_that_shows_no_sign_of_arriving_is_said_to() {
        let unseen = "No sign that your message arrived. Check the terminal, and send it again if it is not there.";
        let mut w = Some(Waiting { sent_ms: 0, known_ids: vec![], active: false });
        assert_eq!(ri_at(&mut w, Some("idle"), true, true, false, UNSEEN_MS - 1), Some("Thinking…"), "not yet");
        assert_eq!(ri_at(&mut w, Some("idle"), true, true, false, UNSEEN_MS), Some(unseen));
        // She started on it after all: it arrived, however late.
        assert_eq!(ri_at(&mut w, Some("working"), true, true, false, UNSEEN_MS * 2), Some("Thinking…"));
        assert_eq!(ri_at(&mut w, Some("done"), true, true, false, UNSEEN_MS * 3), Some("Finished without a reply. Check the terminal."));
        // A session whose state is not known is not said to have missed it.
        let mut w = Some(Waiting { sent_ms: 0, known_ids: vec![], active: false });
        assert_eq!(ri_at(&mut w, None, true, true, false, UNSEEN_MS * 2), Some("Thinking…"));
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

    #[test]
    fn a_turn_that_goes_on_after_a_message_says_so() {
        let still = Some("Thinking…");
        // Right after the message the turn may be about to end: no row yet.
        assert_eq!(ri_at(&mut None, Some("working"), true, false, false, STILL_WORKING_MS - 1), None);
        assert_eq!(ri_at(&mut None, Some("working"), true, false, false, STILL_WORKING_MS), still);
        // At rest, waiting for the user, or gone: nothing to say here.
        assert_eq!(ri_at(&mut None, Some("done"), true, false, false, STILL_WORKING_MS), None);
        assert_eq!(ri_at(&mut None, Some("blocked"), true, false, false, STILL_WORKING_MS), None);
        assert_eq!(ri_at(&mut None, Some("working"), false, false, false, STILL_WORKING_MS), None);
        // An empty chat has no message to go on after.
        let empty = ReplyInputs {
            status: Some("working"),
            alive: true,
            asking: false,
            last_is_prompt: false,
            now_ms: 9_000,
            last_ms: None,
            turn_ms: 9_000,
            failure: None,
        };
        assert_eq!(reply_indicator(&mut None, empty, |_| false), None);
    }

    #[test]
    fn the_busy_row_escalates_with_the_turn_and_the_others_do_not() {
        let at = |status, last_is_prompt, waiting: &mut Option<Waiting>, turn_ms| {
            let i = ReplyInputs {
                status,
                alive: true,
                asking: false,
                last_is_prompt,
                now_ms: 3_600_000,
                last_ms: Some(0),
                turn_ms,
                failure: None,
            };
            reply_indicator(waiting, i, |_| false)
        };
        // A reply due, and a turn that goes on after a message: both say how long it has been going.
        let due = at(Some("working"), true, &mut None, 600_000).unwrap();
        assert_eq!((&*due.text, due.step), ("Summoning extra brain cells…", Some(12)));
        let on = at(Some("working"), false, &mut None, 3_600_000).unwrap();
        assert_eq!((&*on.text, on.step), ("BEYOND WORK. BEYOND TIME. BEYOND…", Some(19)));
        // A row that needs the user stays plain, however long the turn.
        let asked = at(Some("blocked"), true, &mut None, 3_600_000).unwrap();
        assert_eq!((&*asked.text, asked.step), ("Waiting for your input…", None));
    }

    #[test]
    fn a_failed_turn_says_what_the_harness_said() {
        let limit = Failure { kind: "rate_limit".into(), text: "You've hit your Fable limit · resets 4am (Europe/Berlin)".into() };
        let mut w = Some(Waiting { sent_ms: 0, known_ids: vec![], active: true });
        let i = ReplyInputs {
            status: Some("error"),
            alive: true,
            asking: false,
            last_is_prompt: true,
            now_ms: 1000,
            last_ms: Some(0),
            turn_ms: 0,
            failure: Some(&limit),
        };
        let row = reply_indicator(&mut w, i, |_| false).unwrap();
        // Also in a chat opened after the failure, with nothing sent from it.
        let reopened = reply_indicator(&mut None, ReplyInputs { failure: Some(&limit), ..i }, |_| false).unwrap();
        assert_eq!(reopened.text, row.text);
        // A bare error word, with no report from the harness, says nothing about an older prompt.
        assert_eq!(reply_indicator(&mut None, ReplyInputs { failure: None, ..i }, |_| false), None);
        assert_eq!((row.state, &*row.text), (Face::Error, "Usage limit reached: You've hit your Fable limit · resets 4am (Europe/Berlin)"));
        // Without words, the kind alone; without a report, the old line; an unknown kind keeps its words.
        let bare = Failure { kind: "server_error".into(), text: " \n ".into() };
        assert_eq!(failure_text(Some(&bare)), "The API failed or is overloaded. Check the terminal.");
        assert_eq!(failure_text(None), "Something went wrong. Check the terminal.");
        let odd = Failure { kind: "new_kind".into(), text: "API Error: teapot\n  short".into() };
        assert_eq!(failure_text(Some(&odd)), "Something went wrong: API Error: teapot short");
    }
}
