//! Prompts from Telegram in a chat: they wait in the chat's queue like any message, and once one is sent
//! the chat watches for the end of the turn it starts and keeps that turn's final answer for the bridge.
//! Only an answer that is plainly to that prompt goes back: anything ambiguous says to look in the app.
use super::{ChatView, Queued, now_ms};
use companion_state::telegram::{Response, Route};
use companion_state::workspace_view::TelegramPrompt;
use companion_state::{Item, ItemKind};
use gpui::{App, Context};
use std::collections::HashSet;
use std::sync::Mutex;

/// A Telegram prompt not sent within this long is dropped: the moment it was written for has passed.
pub(crate) const QUEUED_FOR_MS: u64 = 30 * 60_000;
/// A turn that has not ended this long after its prompt was sent is no longer watched.
pub(crate) const ANSWER_WITHIN_MS: u64 = 6 * 3_600_000;
/// The transcript dates a prompt by the hook's clock, which can be a moment before the send returns.
const SENT_SLACK_MS: u64 = 2_000;

pub(crate) const REPLACED: &str = "Not sent: that waifu's session was replaced before your message's turn came.";
pub(crate) const STALE: &str = "Not sent: your message waited in the queue too long. Send it again if it still applies.";
pub(crate) const TAKEN: &str = "Your message was taken out of the queue in the app.";
pub(crate) const UNSAFE: &str = "Not sent: the waifu is waiting for an answer in the app, which plain text never gives.";
pub(crate) const NO_ANSWER: &str = "The turn ended without a written answer.";
pub(crate) const AMBIGUOUS: &str = "Another message joined that turn, so its answer is not only to yours: read it in the app.";
pub(crate) const UNMATCHED: &str = "Another message reached that waifu first, so the answer may not be to yours: read it in the app.";
pub(crate) const ENDED: &str = "The session ended before it answered.";
pub(crate) const TIMED_OUT: &str = "No answer yet after six hours: read the chat in the app.";

/// A Telegram prompt sent to the terminal, until the turn it started ends.
pub(crate) struct Watch {
    pub route: companion_state::telegram::Route,
    pub spawn: String,
    pub text: String,
    pub sent_ms: u64,
    /// Ids in the chat when it was sent: none of them is its prompt.
    pub known: HashSet<String>,
    /// The transcript's id of its prompt, once found.
    pub prompt: Option<String>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Outcome {
    Wait,
    /// What goes back: the answer, or why there is none.
    Done(String),
}

fn starts_turn(i: &Item) -> bool {
    i.kind == ItemKind::You && i.queued != Some(true)
}

/// Follows a sent prompt through the chat's items (in time order, the current session's only).
pub(crate) fn follow(w: &mut Watch, items: &[Item], now: u64) -> Outcome {
    let found = match &w.prompt {
        Some(id) => items.iter().position(|i| &i.id == id),
        // The first prompt new since the send must be this one, word for word and in its session: one joined
        // with other text, or another prompt first, makes whatever follows unsafe to send back.
        None => match items
            .iter()
            .position(|i| i.kind == ItemKind::You && !w.known.contains(&i.id) && i.ts.saturating_add(SENT_SLACK_MS) >= w.sent_ms)
        {
            Some(at) if items[at].sender.is_some() || items[at].spawn != w.spawn || items[at].text.trim() != w.text.trim() => {
                return Outcome::Done(UNMATCHED.into());
            }
            found => found,
        },
    };
    let Some(at) = found else {
        return if w.prompt.is_some() {
            Outcome::Done(ENDED.into())
        } else if now.saturating_sub(w.sent_ms) > ANSWER_WITHIN_MS {
            Outcome::Done(TIMED_OUT.into())
        } else {
            Outcome::Wait
        };
    };
    w.prompt = Some(items[at].id.clone());
    // Taken up inside a turn already under way: that turn's answer is to something else as well.
    if items[at].queued == Some(true) {
        return Outcome::Done(AMBIGUOUS.into());
    }
    let after = &items[at + 1..];
    let end = after.iter().position(starts_turn).unwrap_or(after.len());
    let turn = &after[..end];
    let over = items[at].ended == Some(true) || end < after.len();
    if !over {
        return if now.saturating_sub(w.sent_ms) > ANSWER_WITHIN_MS { Outcome::Done(TIMED_OUT.into()) } else { Outcome::Wait };
    }
    // Another prompt steered into this turn (one typed on the Mac meanwhile): its answer is not only to ours.
    if turn.iter().any(|i| i.kind == ItemKind::You) {
        return Outcome::Done(AMBIGUOUS.into());
    }
    let says: Vec<&Item> = turn.iter().filter(|i| i.kind == ItemKind::Say).collect();
    // The harness names the turn of each message: all of them must be one turn.
    let turns: HashSet<&str> = says.iter().filter_map(|i| i.turn.as_deref()).collect();
    if turns.len() > 1 {
        return Outcome::Done(AMBIGUOUS.into());
    }
    match says.last() {
        Some(last) => Outcome::Done(last.raw.clone().filter(|r| !r.trim().is_empty()).unwrap_or_else(|| last.text.clone())),
        None => Outcome::Done(NO_ANSWER.into()),
    }
}

/// What goes back to Telegram, until the bridge takes it. Outside any chat, so that an answer outlives a
/// chat that is closed or dropped before the bridge's next poll.
static OUTBOX: Mutex<Vec<Response>> = Mutex::new(vec![]);

pub(crate) fn post(route: Route, text: impl Into<String>) {
    if let Ok(mut out) = OUTBOX.lock() {
        out.push(Response { route, text: text.into() });
    }
}

pub(crate) fn drain() -> Vec<Response> {
    OUTBOX.lock().map(|mut out| std::mem::take(&mut *out)).unwrap_or_default()
}

/// Why a Telegram prompt may not go to this chat's terminal now, if it may not: the exact session it was
/// written for, live, at rest in the sense that nothing waits for an answer (plain text must never answer
/// a permission or a question).
pub(super) fn refusal(v: &ChatView, spawn: &str, cx: &App) -> Option<&'static str> {
    let (_, current, _, live) = v.term_info(cx);
    if !live || current.as_deref() != Some(spawn) {
        return Some(REPLACED);
    }
    if v.asking() || matches!(v.status_word(cx).as_deref(), Some("blocked" | "error")) {
        return Some(UNSAFE);
    }
    None
}

impl ChatView {
    /// Puts a Telegram prompt at the end of the queue, for the session it names: sent when the waifu is at
    /// rest, after what waits before it, as a routine's message is.
    pub(crate) fn queue_telegram(&mut self, text: String, prompt: TelegramPrompt, cx: &mut Context<Self>) -> Result<(), String> {
        if let Some(why) = refusal(self, &prompt.spawn, cx) {
            return Err(why.into());
        }
        if self.queue_paused {
            return Err("That waifu's queue is paused in the app: nothing is sent until it is resumed there.".into());
        }
        if self.queue.is_empty() {
            self.queue_spawn = Some(prompt.spawn.clone());
        }
        self.queue.push(Queued { text, attachments: vec![], routine_run: None, telegram: Some(prompt) });
        if !self.save_queue(cx) {
            self.queue.pop();
            return Err("The message could not be queued: the chat's queue could not be saved.".into());
        }
        cx.notify();
        Ok(())
    }

    /// A queued message leaves the queue other than by being sent: its sender hears so.
    pub(super) fn telegram_taken(q: &Queued) {
        if let Some(t) = &q.telegram {
            post(t.route.clone(), TAKEN);
        }
    }

    /// Starts watching for the answer to a Telegram prompt just sent.
    pub(super) fn watch_telegram(&mut self, prompt: &TelegramPrompt, text: &str, sent_ms: u64, known: HashSet<String>) {
        self.telegram_watches.push(Watch {
            route: prompt.route.clone(),
            spawn: prompt.spawn.clone(),
            text: text.into(),
            sent_ms,
            known,
            prompt: None,
        });
    }

    /// About once a second: Telegram prompts that can no longer be sent leave the queue, and the turns of
    /// those sent are followed to their end. Looks only at the items the chat has loaded already.
    pub(super) fn follow_telegram(&mut self, cx: &mut Context<Self>) {
        if !self.tick_n.is_multiple_of(25) || (self.telegram_watches.is_empty() && !self.queue.iter().any(|q| q.telegram.is_some())) {
            return;
        }
        let now = now_ms();
        let spawn = self.term_info(cx).1;
        let before = self.queue.len();
        self.queue.retain(|q| {
            let Some(t) = &q.telegram else { return true };
            let why = if now.saturating_sub(t.queued_ms) > QUEUED_FOR_MS {
                STALE
            } else if spawn.as_ref().is_some_and(|s| *s != t.spawn) {
                REPLACED
            } else {
                return true;
            };
            post(t.route.clone(), why);
            false
        });
        if self.queue.len() != before {
            self.queue_paused &= !self.queue.is_empty();
            self.save_queue(cx);
            cx.notify();
        }
        let items = &self.items;
        self.telegram_watches.retain_mut(|w| {
            // A session that took the terminal since is not the one asked: its items are not this turn's.
            let outcome = if spawn.as_ref().is_some_and(|s| *s != w.spawn) { Outcome::Done(ENDED.into()) } else { follow(w, items, now) };
            match outcome {
                Outcome::Wait => true,
                Outcome::Done(text) => {
                    post(w.route.clone(), text);
                    false
                }
            }
        });
    }

    pub(crate) fn watches_telegram(&self) -> bool {
        !self.telegram_watches.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_state::telegram::{Route, Target};

    fn item(kind: ItemKind, id: &str, ts: u64, text: &str) -> Item {
        serde_json::from_value(serde_json::json!({
            "v": 2, "kind": if kind == ItemKind::You { "you" } else { "say" }, "id": id, "ts": ts,
            "terminal": "t1", "character": "paul", "agent": "claude", "spawn": "s1", "parts": [], "text": text,
        }))
        .unwrap()
    }
    fn you(id: &str, ts: u64, text: &str) -> Item {
        item(ItemKind::You, id, ts, text)
    }
    fn say(id: &str, ts: u64, text: &str) -> Item {
        item(ItemKind::Say, id, ts, text)
    }
    fn ended(mut i: Item) -> Item {
        i.ended = Some(true);
        i
    }
    fn steered(mut i: Item) -> Item {
        i.queued = Some(true);
        i
    }
    fn watch(text: &str, sent_ms: u64, known: &[&str]) -> Watch {
        let target = Target { terminal: "t1".into(), spawn: "s1".into(), project: "/p".into(), label: "Paul".into(), state: "idle".into() };
        Watch {
            route: Route { account: 1, message: 2, target },
            spawn: "s1".into(),
            text: text.into(),
            sent_ms,
            known: known.iter().map(|s| s.to_string()).collect(),
            prompt: None,
        }
    }

    #[test]
    fn the_final_answer_of_its_own_turn_goes_back_once_the_turn_ends() {
        let mut w = watch("run the tests", 1000, &["old"]);
        let mut items = vec![you("old", 10, "run the tests"), say("a0", 20, "earlier answer"), you("p", 1100, "run the tests")];
        assert_eq!(follow(&mut w, &items, 1200), Outcome::Wait);
        items.push(say("a1", 1300, "Running them."));
        items.push(say("a2", 1400, "All 12 pass."));
        assert_eq!(follow(&mut w, &items, 1500), Outcome::Wait, "not before the turn ends");
        items[2] = ended(items[2].clone());
        assert_eq!(follow(&mut w, &items, 1600), Outcome::Done("All 12 pass.".into()));
    }

    #[test]
    fn an_earlier_prompt_with_the_same_words_is_not_taken_for_it() {
        let mut w = watch("status?", 5000, &[]);
        let items = vec![ended(you("old", 100, "status?")), say("a", 200, "old answer")];
        assert_eq!(follow(&mut w, &items, 6000), Outcome::Wait);
        assert_eq!(w.prompt, None);
    }

    #[test]
    fn a_mac_message_steered_into_the_same_turn_makes_it_ambiguous() {
        let mut w = watch("deploy", 1000, &[]);
        let items = vec![
            ended(you("p", 1000, "deploy")),
            say("a1", 1100, "Deploying"),
            steered(you("m", 1150, "also tag it")),
            say("a2", 1200, "Done"),
        ];
        assert_eq!(follow(&mut w, &items, 1300), Outcome::Done(AMBIGUOUS.into()));
    }

    #[test]
    fn a_prompt_taken_up_inside_another_turn_is_ambiguous() {
        let mut w = watch("deploy", 1000, &["mac"]);
        let items = vec![you("mac", 900, "work"), steered(you("p", 1000, "deploy")), say("a", 1100, "x")];
        assert_eq!(follow(&mut w, &items, 1200), Outcome::Done(AMBIGUOUS.into()));
    }

    #[test]
    fn answers_from_two_harness_turns_are_ambiguous() {
        let mut w = watch("go", 1000, &[]);
        let mut a = say("a", 1100, "one");
        a.turn = Some("t-1".into());
        let mut b = say("b", 1200, "two");
        b.turn = Some("t-2".into());
        let items = vec![ended(you("p", 1000, "go")), a, b];
        assert_eq!(follow(&mut w, &items, 1300), Outcome::Done(AMBIGUOUS.into()));
    }

    #[test]
    fn the_next_turn_closes_this_one_without_leaking_its_answer() {
        let mut w = watch("go", 1000, &[]);
        let items = vec![you("p", 1000, "go"), say("a", 1100, "mine"), you("q", 1200, "next"), say("b", 1300, "not mine")];
        assert_eq!(follow(&mut w, &items, 1400), Outcome::Done("mine".into()));
    }

    #[test]
    fn a_prompt_that_vanishes_with_its_session_ends_the_watch() {
        let mut w = watch("go", 1000, &[]);
        assert_eq!(follow(&mut w, &[you("p", 1000, "go")], 1100), Outcome::Wait);
        assert_eq!(follow(&mut w, &[], 1200), Outcome::Done(ENDED.into()));
    }

    #[test]
    fn a_turn_that_never_ends_times_out() {
        let mut w = watch("go", 1000, &[]);
        let items = vec![you("p", 1000, "go")];
        assert_eq!(follow(&mut w, &items, 1000 + ANSWER_WITHIN_MS + 1), Outcome::Done(TIMED_OUT.into()));
    }

    #[test]
    fn a_prompt_joined_with_other_text_or_preceded_by_another_fails_closed() {
        let mut joined = watch("run it", 1000, &[]);
        let items = vec![ended(you("p", 1000, "leftover\nrun it")), say("a", 1100, "answer to both")];
        assert_eq!(follow(&mut joined, &items, 1200), Outcome::Done(UNMATCHED.into()));
        let mut second = watch("run it", 1000, &[]);
        let items = vec![you("mac", 1000, "something else"), you("p", 1050, "run it"), say("a", 1100, "x")];
        assert_eq!(follow(&mut second, &items, 1200), Outcome::Done(UNMATCHED.into()));
        let mut other_session = watch("run it", 1000, &[]);
        let mut p = ended(you("p", 1000, "run it"));
        p.spawn = "s2".into();
        assert_eq!(follow(&mut other_session, &[p], 1200), Outcome::Done(UNMATCHED.into()));
    }
}
