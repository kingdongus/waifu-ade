//! Writing to a waifu: the input row, sending, answering, recalling earlier prompts, slash commands and pasted images.
use super::{ChatView, HistoryBrowse, INPUT_H, Pending, Queued, UI_FONT, now_ms, presentation, uuid_v4};
use crate::ui::{hex, parse_hex};
use companion_chat::extras::{Character, slash_matches};
use companion_chat::portrait::Waiting;
use companion_chat::{colors, text};
use companion_state::inbox::Which;
use companion_state::{Answer, ImageAttachment, ItemKind};
use gpui::prelude::*;
use gpui::{AnyElement, App, ClipboardEntry, Context, SharedString, Window, div, img, px};
use gpui_component::input::Textarea;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

fn background_work(terminal: &hc_client::Terminal) -> bool {
    let Some(status) = &terminal.status else { return false };
    status.state == "working"
        && !terminal.records.values().any(|r| r.state == "blocked")
        && (status.msg.contains("still running")
            || (status.app == "claude-code" && terminal.records.values().any(|r| r.app == "claude-code" && r.state == "working")))
}

impl ChatView {
    pub(super) fn draft(&self, cx: &App) -> String {
        self.input.read(cx).value().to_string()
    }

    pub(super) fn set_draft(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Whatever puts other words in the field ends a snippet's blanks (a snippet sets them again after).
        self.snippet_open = false;
        self.snippet_warned = false;
        self.input.update(cx, |s, cx| s.set_value(value.to_string(), window, cx));
    }

    /// Claude's terminal can keep reporting work after its foreground Stop hook fires.
    pub(super) fn rest_word(&self, cx: &App) -> Option<String> {
        if let Some(terminal) = self.core.read(cx).terminal(&self.terminal)
            && background_work(terminal)
            && let Some(face @ (companion_state::Face::Done | companion_state::Face::Idle)) = self.file_status
        {
            return Some(face.as_str().to_owned());
        }
        self.status_word(cx)
    }

    /// Whether a message can go to her now: her session is at rest and nothing of ours is under way
    /// (`portrait::queue_ready`, for a message sent by hand and for the queue alike).
    pub(super) fn at_rest(&self, cx: &App) -> bool {
        let now = now_ms();
        companion_chat::portrait::queue_ready(
            self.rest_word(cx).as_deref(),
            self.term_info(cx).3,
            self.asking(),
            self.sending || self.interrupting,
            self.last_sent.map(|(at, started)| (started, now.saturating_sub(at))),
        )
    }

    /// When the turn under way began, while there is one: at the newest prompt in the chat (the user's, a
    /// waifu's, a quest's), else at the last message sent from here.
    pub(super) fn turn_began(&self, cx: &App) -> Option<u64> {
        (self.rest_word(cx).as_deref() == Some("working")).then(|| self.turn_start())
    }

    /// When the turn under way began, for a waifu known to be working: the newest prompt, or now.
    pub(super) fn turn_start(&self) -> u64 {
        let prompt = self.items.iter().rev().find(|i| i.kind == ItemKind::You).map(|i| i.ts);
        prompt.max(self.last_sent.map(|(at, _)| at)).unwrap_or_else(now_ms)
    }

    /// Puts the draft in the queue: it is sent when she is at rest again, after what is queued before it.
    fn enqueue(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.queue.is_empty() {
            self.queue_spawn = self.term_info(cx).1;
        }
        let body = self.draft(cx).trim().to_string();
        if body.is_empty() && self.attachments.is_empty() {
            return;
        }
        if companion_chat::extras::local_command(&body) {
            // A command acts on the session as it is when it runs: it is given when she is at rest.
            self.error = Some("A command cannot wait in the queue. Send it when the waifu is at rest.".into());
            return cx.notify();
        }
        self.queue.push(Queued { text: body, attachments: std::mem::take(&mut self.attachments), routine_run: None, telegram: None });
        self.set_draft("", window, cx);
        self.flush_draft(cx);
        self.history = None;
        self.error = None;
        cx.notify();
    }

    /// A routine's message, put at the end of the queue: sent when the waifu is at rest, after what waits
    /// before it. False when the queue could not be saved (nothing is queued then).
    pub(crate) fn queue_routine(&mut self, text: String, run: String, cx: &mut Context<Self>) -> bool {
        if self.queue.is_empty() {
            self.queue_spawn = self.term_info(cx).1;
        }
        self.queue.push(Queued { text, attachments: vec![], routine_run: Some(run), telegram: None });
        if !self.save_queue(cx) {
            self.queue.pop();
            return false;
        }
        cx.notify();
        true
    }

    /// The queue waits for the user (a session changed, a send failed): nothing in it goes by itself.
    pub(crate) fn queue_is_paused(&self) -> bool {
        self.queue_paused
    }

    pub(crate) fn set_routine_line(&mut self, line: Option<super::RoutineLine>, cx: &mut Context<Self>) {
        if self.routine_line != line {
            self.routine_line = line;
            cx.notify();
        }
    }

    /// Saves the queue with the draft as soon as it changed, and tells the app whether messages wait. A
    /// message taken out to be sent is saved gone at once: an app quit then never sends it twice.
    pub(crate) fn has_queue(&self) -> bool {
        !self.queue.is_empty() || self.sending || self.watches_telegram()
    }

    /// Returns false when the save failed.
    pub(super) fn save_queue(&mut self, cx: &mut Context<Self>) -> bool {
        let now = (self.queue.len(), self.queue_paused);
        let saved = now == self.queue_saved || self.flush_draft(cx);
        if saved {
            self.queue_saved = now;
        }
        // Held while messages wait, while one is on its way (a send that fails puts it back), and while a
        // Telegram prompt's turn is followed, also with the chat closed.
        let hold = self.has_queue();
        if hold != self.queue_held {
            self.queue_held = hold;
            cx.emit(super::ChatEvent::Queue(hold));
        }
        saved
    }

    /// The queue is for the session it was written for. When another session takes the terminal (the waifu
    /// rested, or another was started there), what waits is not sent by itself: it is paused, and the user
    /// chooses to send it on or to remove it.
    pub(super) fn follow_queue_session(&mut self, cx: &mut Context<Self>) {
        let spawn = self.term_info(cx).1;
        if spawn.is_none() {
            return;
        }
        if self.queue.is_empty() || self.queue_spawn.is_none() {
            self.queue_spawn = spawn;
        } else if spawn != self.queue_spawn {
            self.queue_spawn = spawn;
            self.queue_paused = true;
            self.error = Some(
                "This waifu's session changed: the queue was written for the one before, so it waits. Send queued to send it to this one."
                    .into(),
            );
            cx.notify();
        }
    }

    /// Sends the first queued message once she is at rest. A failed send keeps the message, first in line.
    pub(super) fn advance_queue(&mut self, cx: &mut Context<Self>) {
        // Her turn for what was last sent has begun.
        if self.rest_word(cx).as_deref() == Some("working") {
            if let Some((_, started)) = self.last_sent.as_mut() {
                *started = true;
            }
            if let Some(w) = self.waiting.as_mut() {
                w.active = true;
            }
        }
        if self.queue.is_empty() || self.queue_paused || !self.at_rest(cx) {
            return;
        }
        self.send_queued(0, cx);
    }

    /// Sends a queued message now, whatever she is doing, when the user asks for that one: a turn that hangs
    /// (a lost connection) never comes to rest, and the harness takes a message during a turn itself. Not
    /// while she waits for an answer, where Enter would give one.
    fn send_queued_now(&mut self, i: usize, cx: &mut Context<Self>) {
        if self.sending || i >= self.queue.len() {
            return;
        }
        if !self.term_info(cx).3 {
            self.error = Some("This session has ended.".into());
        } else if self.asking() || self.status_word(cx).as_deref() == Some("blocked") {
            self.error = Some("There is a question waiting for your answer: answer it first, then send this.".into());
        } else if self.core.read(cx).client.is_none() {
            self.error = Some(companion_hub::copy::NOT_CONNECTED.into());
        } else {
            self.error = None;
            self.send_queued(i, cx);
        }
        cx.notify();
    }

    /// Takes the queue's message at `i` and sends it. A failed send puts it back where it was and pauses the queue.
    fn send_queued(&mut self, i: usize, cx: &mut Context<Self>) {
        let now = now_ms();
        let Some(client) = self.core.read(cx).client.clone() else { return };
        if i >= self.queue.len() {
            return;
        }
        // A Telegram prompt goes only to the exact session it was written for, and never while something
        // waits for an answer: dropped then, and its sender told.
        if self.queue[i].telegram.as_ref().is_some_and(|t| !self.mobile_mail.for_route(&t.route).ready()) {
            return;
        }
        if let Some(t) = &self.queue[i].telegram
            && let Some(why) = super::telegram::refusal(self, t, cx)
        {
            let route = t.route.clone();
            self.queue.remove(i);
            if self.save_queue(cx) {
                self.mobile_mail.post(route, why);
            } else {
                self.queue_paused = true;
                self.error = Some("A queued message was not sent: the queue could not be saved.".into());
            }
            return cx.notify();
        }
        let next = self.queue.remove(i);
        self.sending = true;
        // Saved gone before it is sent: a quit then never sends it twice. Not saved, not sent.
        if !self.save_queue(cx) {
            self.sending = false;
            self.queue.insert(i, next);
            self.queue_paused = true;
            self.error = Some("A queued message was not sent: the queue could not be saved.".into());
            return cx.notify();
        }
        if let Some(run) = &next.routine_run
            && let Err(error) = companion_state::routines::history::delivery(
                &companion_state::waifu_home(),
                run,
                "delivering",
                "Sending to the terminal; delivery may be uncertain if the app stops here.",
                now,
            )
        {
            self.sending = false;
            self.queue.insert(i, next);
            self.queue_paused = true;
            self.save_queue(cx);
            self.error = Some(error);
            return cx.notify();
        }
        let shown = if next.text.is_empty() { "What does this image show?".to_string() } else { next.text.clone() };
        let payload = text::image_prompt(&next.text, &next.attachments);
        let known: HashSet<String> = self.items.iter().map(|m| m.id.clone()).collect();
        self.last_sent = Some((now, false));
        self.waiting = Some(Waiting { sent_ms: now, known_ids: known.iter().cloned().collect(), active: false });
        let known_at_send = next.telegram.as_ref().map(|_| known.clone());
        self.pending.push(Pending { text: shown.clone(), attachments: next.attachments.clone(), ts: now, known });
        self.stick = true;
        self.rows = None;
        cx.notify();
        let terminal = self.terminal.clone();
        let spawn = self.term_info(cx).1;
        let sent_scope = (terminal.clone(), spawn.clone());
        let task = cx
            .background_executor()
            .spawn(async move { client.call::<Value>("terminal.send", json!({"terminal": terminal, "text": payload})) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                v.sending = false;
                if let Some(run) = &next.routine_run {
                    let (status, note) = if result.is_ok() {
                        ("delivered", "Sent to the terminal; awaiting an explicit run report.")
                    } else {
                        ("queued", "Send failed; queue paused for the user.")
                    };
                    if let Err(error) =
                        companion_state::routines::history::delivery(&companion_state::waifu_home(), run, status, note, now_ms())
                    {
                        v.error = Some(error);
                    }
                }
                if v.terminal != sent_scope.0 || v.term_info(cx).1 != sent_scope.1 {
                    // Another session sits in this chat now: the bubble was for the one before.
                    v.pending.retain(|p| p.ts != now);
                    if let Some(t) = &next.telegram {
                        v.mobile_mail.post(t.route.clone(), super::telegram::ENDED);
                    }
                } else {
                    match result {
                        Ok(_) => {
                            if let (Some(t), Some(known)) = (&next.telegram, known_at_send) {
                                v.watch_telegram(t, &next.text, now, known);
                            }
                            v.sent_history.push((shown, now));
                            // The user answered: what she said she needed from them is handled, as with a send by hand.
                            if let Some(spawn) = spawn.clone() {
                                let (state, terminal) = (v.state.clone(), v.terminal.clone());
                                let which = Which::Session { terminal, spawn, kind: "needs-you".into() };
                                cx.background_executor().spawn(async move { state.mark_notices(&which, "dismissed") }).detach();
                            }
                        }
                        Err(e) => {
                            v.pending.retain(|p| p.ts != now);
                            v.waiting = None;
                            v.last_sent = None;
                            let at = i.min(v.queue.len());
                            v.queue.insert(at, next);
                            // Not tried again by itself: the user sees why and resumes.
                            v.queue_paused = true;
                            v.save_queue(cx);
                            v.error = Some(format!("A queued message was not sent: {e}"));
                        }
                    }
                }
                v.rows = None;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn send(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A second Enter while the first is on its way sends nothing: its draft is still in the field.
        if self.sending {
            return;
        }
        // A snippet with a blank left: said once; Enter again sends it as it is.
        if self.snippet_open {
            let draft = self.draft(cx);
            if let Some((_, name)) = companion_chat::snippets::blanks(&draft).into_iter().next()
                && !self.snippet_warned
            {
                self.snippet_warned = true;
                self.error = Some(format!("Fill {{{name}}} first: Tab goes to the next blank. Enter again sends it as it is."));
                return cx.notify();
            }
            self.snippet_open = false;
            self.snippet_warned = false;
        }
        if !self.term_info(cx).3 {
            self.error = Some("This session has ended.".into());
            return cx.notify();
        }
        // After a turn that failed she is at rest, and the queue is held: a message sent now goes at once and
        // sets her going again, ahead of what waits (as after a stop).
        let failed = self.status_word(cx).as_deref() == Some("error");
        let now = now_ms();
        let ready = companion_chat::portrait::hand_ready(
            self.rest_word(cx).as_deref(),
            self.term_info(cx).3,
            self.asking(),
            self.sending || self.interrupting,
            self.last_sent.map(|(at, started)| (started, now.saturating_sub(at))),
        );
        if !ready || !self.queue.is_empty() && !self.queue_paused && !failed {
            // What is written while she works, or behind messages that already wait, waits its turn.
            return self.enqueue(window, cx);
        }
        let draft = self.draft(cx);
        let body = draft.trim().to_string();
        if self.sending || (body.is_empty() && self.attachments.is_empty()) {
            return;
        }
        let Some(client) = self.core.read(cx).client.clone() else {
            self.error = Some(companion_hub::copy::NOT_CONNECTED.into());
            return cx.notify();
        };
        if !self.term_info(cx).3 {
            self.error = Some("This session has ended.".into());
            return cx.notify();
        }
        if self.term_info(cx).2.as_deref() == Some("opencode") && (self.asking() || self.status_word(cx).as_deref() == Some("blocked")) {
            self.error = Some("Answer the pending OpenCode request before sending another message.".into());
            return cx.notify();
        }
        // A slash command or a shell command (`! ls`): the harness records no prompt for either, so neither is
        // shown as a message waiting for its reply.
        let slash = companion_chat::extras::local_command(&body);
        if slash && !self.attachments.is_empty() {
            self.error = Some("Send images with a message, or remove them before using a command.".into());
            return cx.notify();
        }
        if slash {
            // Local command output and menus show in the terminal.
            self.slash_command = body.split_whitespace().next().map(String::from);
            self.auto_opened = false;
            self.set_terminal(true, cx);
        }
        let attached = self.attachments.clone();
        let shown = if body.is_empty() { "What does this image show?".to_string() } else { body.clone() };
        let payload = text::image_prompt(&body, &attached);
        let sent_at = now_ms();
        let known: HashSet<String> = self.items.iter().map(|m| m.id.clone()).collect();
        self.sending = true;
        self.history = None;
        self.error = None;
        if !slash {
            // A message sent by hand takes up a queue that a stop had paused: this one first, the queue
            // after its turn. A command does not: it has no turn for the queue to wait for.
            self.queue_paused = false;
            self.last_sent = Some((sent_at, false));
            self.waiting = Some(Waiting { sent_ms: sent_at, known_ids: known.iter().cloned().collect(), active: false });
            self.pending.push(Pending { text: shown.clone(), attachments: attached.clone(), ts: sent_at, known });
        }
        self.stick = true;
        self.rows = None;
        cx.notify();
        let terminal = self.terminal.clone();
        let spawn = self.term_info(cx).1;
        let sent_scope = (terminal.clone(), spawn.clone());
        let task = cx
            .background_executor()
            .spawn(async move { client.call::<Value>("terminal.send", json!({"terminal": terminal, "text": payload})) });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |v, window, cx| {
                v.sending = false;
                if v.terminal != sent_scope.0 || v.term_info(cx).1 != sent_scope.1 {
                    cx.notify();
                    return;
                }
                match result {
                    Ok(_) => {
                        // Keep the draft until delivery succeeds; never clobber newer edits.
                        if v.draft(cx) == draft {
                            v.set_draft("", window, cx);
                        }
                        v.attachments.retain(|a| !attached.iter().any(|sent| sent.path == a.path));
                        v.flush_draft(cx);
                        v.focus_input(window, cx);
                        v.sent_history.push((shown, sent_at));
                        // The user answered: what this companion said it needed from them is handled.
                        if let (false, Some(spawn)) = (slash, spawn.clone()) {
                            let (state, terminal) = (v.state.clone(), v.terminal.clone());
                            let which = Which::Session { terminal, spawn, kind: "needs-you".into() };
                            cx.background_executor().spawn(async move { state.mark_notices(&which, "dismissed") }).detach();
                        }
                    }
                    Err(e) => {
                        if v.slash_command.is_some() {
                            v.slash_command = None;
                            v.set_terminal(false, cx);
                        }
                        v.pending.retain(|p| p.ts != sent_at);
                        v.waiting = None;
                        // Draft and attachments remain available for retry.
                        v.error = Some(match e.kind() {
                            Some("blocked") => "They're waiting on you in their terminal.".into(),
                            _ => e.to_string(),
                        });
                    }
                }
                v.rows = None;
                cx.notify();
            });
        })
        .detach();
    }

    /// Esc: dismiss the slash list, stop the typewriter, interrupt a working agent. False when there was
    /// nothing to do, so the field's own Escape (extra cursors, IME) can have the key.
    pub(super) fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.image_preview.take().is_some() {
            cx.notify();
            return true;
        }
        if !self.slash_options(cx).is_empty() {
            self.slash_dismissed = Some(self.draft(cx));
            cx.notify();
            return true;
        }
        let had_focus = self.typing_id.is_some() || self.focus_id.is_some();
        self.stop_typing();
        self.focus_id = None;
        cx.notify();
        let working = self.status_word(cx).as_deref() == Some("working");
        let nothing_to_stop = (!working && self.waiting.is_none()) || !self.term_info(cx).3;
        // A chat window with nothing in it to lose (no words, no images, nothing queued) and nothing to stop
        // closes, as a dialog would. A chat in a tab stays: ⌘W closes a tab.
        if nothing_to_stop
            && !had_focus
            && !self.interrupting
            && !self.sending
            && self.placement == super::ChatPlacement::Floating
            && self.queue.is_empty()
            && self.attachments.is_empty()
            && self.draft(cx).trim().is_empty()
        {
            cx.emit(super::ChatEvent::Close);
            return true;
        }
        if self.interrupting || nothing_to_stop {
            return had_focus;
        }
        let Some(client) = self.core.read(cx).client.clone() else { return had_focus };
        self.interrupting = true;
        // Stopping her is not a wish to send what waits: the queue holds until the user says so.
        self.queue_paused = !self.queue.is_empty();
        self.error = None;
        let terminal = self.terminal.clone();
        // Core does not yet recognize OpenCode's status protocol and would send
        // Ctrl-C, which can exit its TUI. OpenCode confirms interruption with
        // two Escapes; one press in our chat performs that sequence.
        let agent = self.term_info(cx).2;
        let task = cx.background_executor().spawn(async move {
            if agent.as_deref() == Some("antigravity") {
                client.call::<Value>("terminal.keys", json!({"terminal":terminal,"keys":["esc"]}))
            } else if agent.as_deref() == Some("opencode") {
                client.call::<Value>("terminal.keys", json!({"terminal": terminal, "keys": ["esc", "esc"]}))
            } else {
                client.call::<Value>("terminal.interrupt", json!({"terminal": terminal}))
            }
        });
        cx.spawn(async move |this, cx| {
            let r = task.await;
            let _ = this.update(cx, |v, cx| {
                v.interrupting = false;
                match r {
                    Ok(_) => v.waiting = None,
                    Err(e) => v.error = Some(format!("Could not interrupt: {e}")),
                }
                cx.notify();
            });
        })
        .detach();
        true
    }

    pub(super) fn answer(&mut self, kind: Answer, cx: &mut Context<Self>) {
        let Some(ask) = self.ask.clone() else { return };
        if self.answered.contains_key(&ask.id) {
            return;
        }
        let word = match &kind {
            Answer::Word(w) => w.clone(),
            Answer::Answers { .. } => "answers".into(),
        };
        // "Answer in terminal": her terminal opens with the keyboard in it, and folds again once she has her answer.
        if word == "terminal" {
            self.auto_opened = true;
            self.terminal_asked_ms = now_ms();
            self.show_terminal(cx);
        }
        self.answered.insert(ask.id.clone(), word);
        if let Err(e) = self.state.write_answer(&ask.id, &kind) {
            self.answered.remove(&ask.id);
            self.error = Some(format!("Could not answer here ({e}); answer in the terminal."));
        }
        cx.notify();
    }

    /// Your earlier prompts, oldest first, for ↑/↓ recall.
    pub(super) fn history_entries(&self) -> Vec<String> {
        let mut all: Vec<(String, u64)> = self
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::You && i.sender.is_none())
            .map(|i| {
                (
                    if i.attachments.as_ref().is_some_and(|a| !a.is_empty()) {
                        i.text.clone()
                    } else {
                        i.raw.clone().unwrap_or_else(|| i.text.clone())
                    },
                    i.ts,
                )
            })
            .collect();
        let logged = all.clone();
        all.extend(self.sent_history.iter().filter(|(t, ts)| !logged.iter().any(|(l, lts)| l == t && lts.abs_diff(*ts) < 5000)).cloned());
        all.sort_by_key(|(_, ts)| *ts);
        let mut out: Vec<String> = vec![];
        for (t, _) in all {
            if !t.is_empty() && out.last() != Some(&t) {
                out.push(t);
            }
        }
        out
    }

    pub(super) fn browse_history(&mut self, dir: i64, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.draft(cx);
        if self.history.is_none() {
            if dir > 0 {
                return;
            }
            let entries = self.history_entries();
            if entries.is_empty() {
                return;
            }
            let index = entries.len();
            self.history = Some(HistoryBrowse { entries, index, edits: HashMap::new(), shown: current.clone() });
        }
        let h = self.history.as_mut().unwrap();
        h.edits.insert(h.index, current);
        let index = (h.index as i64 + dir).clamp(0, h.entries.len() as i64) as usize;
        h.index = index;
        let value = h.edits.get(&index).cloned().or_else(|| h.entries.get(index).cloned()).unwrap_or_default();
        h.shown = value.clone();
        if index == h.entries.len() {
            self.history = None;
        }
        self.set_draft(&value, window, cx);
        cx.notify();
    }

    pub(super) fn can_recall(&self, cx: &App) -> bool {
        let d = self.draft(cx);
        d.is_empty() || self.history.as_ref().is_some_and(|h| h.shown == d)
    }

    pub(super) fn slash_options(&self, cx: &App) -> Vec<companion_chat::extras::SlashCommand> {
        let d = self.draft(cx);
        if self.slash_dismissed.as_deref() == Some(d.as_str()) {
            return vec![];
        }
        let agent = self.term_info(cx).2.unwrap_or_default();
        // The user's snippets first: they work in every harness, since the app writes them out itself.
        let typed = d.starts_with('/') && d[1..].chars().all(|c| c.is_ascii_alphabetic() || c == '-');
        let lower = d.to_lowercase();
        let mut options: Vec<companion_chat::extras::SlashCommand> = if typed {
            companion_state::snippets::cached(&companion_state::waifu_home())
                .into_iter()
                .filter(|s| format!("/{}", s.name).starts_with(&lower))
                .map(|s| companion_chat::extras::SlashCommand {
                    command: format!("/{}", s.name),
                    description: format!(
                        "Snippet · {}",
                        if s.description.trim().is_empty() { s.text.lines().next().unwrap_or("").to_string() } else { s.description }
                    ),
                    snippet: true,
                })
                .collect()
        } else {
            vec![]
        };
        options.extend(slash_matches(&agent, &d));
        options
    }

    /// Writes a snippet's text into the field, its first blank selected, or sends it at once when it has none
    /// and `send` asks for that.
    fn use_snippet(&mut self, name: &str, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = companion_state::snippets::cached(&companion_state::waifu_home()).into_iter().find(|s| s.name == name) else {
            return;
        };
        self.write_snippet(&s.text, send, window, cx);
    }

    fn write_snippet(&mut self, text: &str, send: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.set_draft(text, window, cx);
        self.slash_dismissed = Some(text.to_string());
        match companion_chat::snippets::next_blank(text, 0) {
            Some(blank) => {
                self.snippet_open = true;
                self.snippet_warned = false;
                self.input.update(cx, |s, cx| s.set_selected_range(blank, cx));
            }
            None if send => self.send(window, cx),
            None => {}
        }
        cx.notify();
    }

    /// `/name words…`: the named snippet with its blanks filled from the words. Sent when none is left.
    fn typed_snippet(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let draft = self.draft(cx);
        let snippets = companion_state::snippets::cached(&companion_state::waifu_home());
        let names: Vec<String> = snippets.iter().map(|s| s.name.clone()).collect();
        let Some((name, words)) = companion_chat::snippets::invocation(draft.trim(), &names) else { return false };
        // A harness's own command of that name is not taken over (a snippets file written by hand may have one).
        if companion_chat::extras::is_harness_command(&name) {
            return false;
        }
        let Some(s) = snippets.iter().find(|s| s.name == name) else { return false };
        let (text, _left) = companion_chat::snippets::fill(&s.text, words);
        self.write_snippet(&text, true, window, cx);
        true
    }

    /// Cmd+V with an image on the clipboard: save it as an attachment (replaces the Swift helper).
    pub(super) fn paste_image(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(item) = cx.read_from_clipboard() else { return false };
        let Some(image) = item.entries().iter().find_map(|e| if let ClipboardEntry::Image(i) = e { Some(i.clone()) } else { None }) else {
            return false;
        };
        if self.attachments.len() >= text::MAX_IMAGES {
            self.error = Some(format!("Up to {} images per message.", text::MAX_IMAGES));
            cx.notify();
            return true;
        }
        let png = match image::load_from_memory(&image.bytes) {
            Ok(decoded) => {
                let mut out = std::io::Cursor::new(Vec::new());
                if decoded.write_to(&mut out, image::ImageFormat::Png).is_err() {
                    return false;
                }
                out.into_inner()
            }
            Err(e) => {
                self.error = Some(format!("Could not read the pasted image: {e}"));
                cx.notify();
                return true;
            }
        };
        let dir = companion_state::waifu_home().join("attachments/companion");
        let name = format!("{}.png", uuid_v4());
        let path = dir.join(&name);
        if std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, &png)).is_err() {
            self.error = Some("Could not save the pasted image.".into());
        } else {
            let number = self.next_image_number();
            self.attachments.push(ImageAttachment {
                path: path.to_string_lossy().into(),
                preview: format!("attachments/companion/{name}"),
                width: None,
                height: None,
                number: Some(number),
            });
            self.insert_image_ref(number, window, cx);
        }
        cx.notify();
        true
    }

    /// What the next image of this draft is called: one past the highest still attached, so an image
    /// keeps its number when another is removed and the text that names it stays right.
    pub(super) fn next_image_number(&self) -> u32 {
        self.attachments.iter().filter_map(|a| a.number).max().unwrap_or(0) + 1
    }

    /// Types "[Image #N]" where the cursor is (over a selection, as a paste would), spaced from the words
    /// around it, so the message can say which image it means.
    pub(super) fn insert_image_ref(&mut self, number: u32, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |s, cx| {
            let value = s.value().to_string();
            let range = s.selected_range();
            let before = value.get(..range.start).and_then(|t| t.chars().last());
            let after = value.get(range.end..).and_then(|t| t.chars().next());
            let lead = if before.is_some_and(|c| !c.is_whitespace()) { " " } else { "" };
            let tail = if after.is_some_and(char::is_whitespace) { "" } else { " " };
            s.replace(format!("{lead}{}{tail}", image_ref(number)), window, cx);
        });
        self.flush_draft(cx);
    }

    pub(super) fn composing(&self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.input.update(cx, |input, cx| gpui::EntityInputHandler::marked_text_range(input, window, cx).is_some())
    }

    pub(super) fn on_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.composing(window, cx) {
            return;
        }
        let slash = self.slash_options(cx);
        // A name typed in full is what is meant, whichever entry the list has highlighted.
        let draft = self.draft(cx);
        let chosen = slash.iter().find(|c| c.command == draft.trim()).or(slash.get(self.slash_index.min(slash.len().saturating_sub(1))));
        if let Some(chosen) = chosen.filter(|c| c.snippet) {
            let name = chosen.command.trim_start_matches('/').to_string();
            return self.use_snippet(&name, true, window, cx);
        }
        if slash.iter().any(|c| c.command == draft.trim()) {
            return self.send(window, cx);
        }
        if slash.is_empty() && self.typed_snippet(window, cx) {
            return;
        }
        if !slash.is_empty() && self.draft(cx) != slash[self.slash_index.min(slash.len() - 1)].command {
            let cmd = slash[self.slash_index.min(slash.len() - 1)].command.clone();
            self.set_draft(&cmd, window, cx);
        }
        self.send(window, cx);
    }

    /// ↑/↓ (and ⌥↑/⌥↓): the slash list, else the message history when the draft allows it.
    pub(super) fn on_arrow(&mut self, dir: i64, alt: bool, window: &mut Window, cx: &mut Context<Self>) {
        let slash = self.slash_options(cx);
        if !slash.is_empty() {
            self.slash_index = if dir < 0 { self.slash_index.saturating_sub(1) } else { (self.slash_index + 1).min(slash.len() - 1) };
        } else if alt || self.can_recall(cx) {
            self.browse_history(dir, window, cx);
        } else {
            cx.propagate(); // the field moves its cursor
            return;
        }
        cx.notify();
    }

    pub(super) fn on_complete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let slash = self.slash_options(cx);
        if slash.is_empty() {
            // In a snippet just written out: to the next blank.
            let draft = self.draft(cx);
            if self.snippet_open
                && let Some(blank) = companion_chat::snippets::next_blank(&draft, self.input.read(cx).selected_range().end)
            {
                self.input.update(cx, |s, cx| s.set_selected_range(blank, cx));
                cx.notify();
                return;
            }
            cx.propagate();
            return;
        }
        if let Some(chosen) = slash.get(self.slash_index.min(slash.len() - 1)).filter(|c| c.snippet) {
            let name = chosen.command.trim_start_matches('/').to_string();
            return self.use_snippet(&name, false, window, cx);
        }
        let cmd = slash[self.slash_index.min(slash.len() - 1)].command.clone();
        self.set_draft(&cmd, window, cx);
        cx.notify();
    }

    pub(super) fn on_paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.paste_image(window, cx) {
            cx.notify();
        } else if !cx.read_from_clipboard().and_then(|item| item.text()).is_some_and(|text| self.paste_text(&text, window, cx)) {
            cx.propagate();
        }
    }

    pub(super) fn paste_text(&mut self, pasted: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !text::paste_as_file(pasted) || self.terminal.contains('/') {
            return false;
        }
        match companion_state::pasted_text::save(&companion_state::waifu_home(), &uuid_v4(), pasted) {
            Ok(path) => {
                let reference = text::paste_reference(&path.to_string_lossy(), pasted);
                self.input.update(cx, |input, cx| {
                    let value = input.value().to_string();
                    let range = input.selected_range();
                    let lead = if range.start > 0 && !value[..range.start].ends_with('\n') { "\n" } else { "" };
                    let tail = if value[range.end..].starts_with('\n') { "" } else { "\n" };
                    input.replace(format!("{lead}{reference}{tail}"), window, cx);
                });
                self.error = None;
                self.flush_draft(cx);
            }
            Err(error) => {
                self.error = Some(format!("Could not save pasted text: {error}. Your clipboard and draft are unchanged."));
            }
        }
        cx.notify();
        true
    }

    /// What waits to be sent, above the field: each message on a line with a way to take it back.
    fn queue_list(&self, ch: &Character, cx: &mut Context<Self>) -> AnyElement {
        let head = if self.queue_paused {
            format!("{} queued · paused", self.queue.len())
        } else if self.status_word(cx).as_deref() == Some("error") {
            format!("{} queued · held: the last turn failed. Send a message to go on.", self.queue.len())
        } else if let Some(since) = self.turn_began(cx) {
            // A long turn (watching CI, say) holds the queue as long as it lasts: the heading says why it waits.
            let span = companion_chat::time::span(now_ms().saturating_sub(since));
            format!("{} queued · {} has been working for {span} · sent when the turn ends", self.queue.len(), ch.name)
        } else {
            format!("{} queued · sent when {} is at rest", self.queue.len(), ch.name)
        };
        let mut list = div().w_full().min_w_0().flex().flex_col().gap(px(crate::tokens::space::XS)).child(
            div()
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(colors::DIM)).child(head))
                .children(self.queue_paused.then(|| {
                    presentation::control("queue-resume", "Send queued").on_click(cx.listener(|v, _, _, cx| {
                        v.queue_paused = false;
                        v.error = None;
                        cx.notify();
                    }))
                })),
        );
        for (i, q) in self.queue.iter().enumerate() {
            let words = if q.text.is_empty() { format!("{} image(s)", q.attachments.len()) } else { q.text.replace('\n', " ") };
            list = list.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .px(px(crate::tokens::space::S))
                    .py(px(crate::tokens::space::XS))
                    .rounded(px(4.))
                    .bg(hex(0x1c1a2b))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(colors::TEXT))
                            .child(words),
                    )
                    // Sent at once, for a turn that will not end by itself; back into the field to change it, which
                    // needs the field free; or out of the queue for good.
                    .child(
                        crate::controls::hint(
                            presentation::control(format!("queue-send-{i}"), "Send now"),
                            "Send it without waiting for the turn to end",
                        )
                        .relative()
                        .children(crate::probe::mark(&format!("queue-send-{i}")))
                        .on_click(cx.listener(move |v, _, _, cx| v.send_queued_now(i, cx))),
                    )
                    .child(presentation::control(format!("queue-edit-{i}"), "Edit").on_click(cx.listener(move |v, _, window, cx| {
                        if i < v.queue.len() {
                            if v.draft(cx).trim().is_empty() && v.attachments.is_empty() {
                                let taken = v.queue.remove(i);
                                v.telegram_taken(&taken);
                                if let Some(run) = &taken.routine_run {
                                    let _ = companion_state::routines::history::delivery(
                                        &companion_state::waifu_home(),
                                        run,
                                        "queued",
                                        "Moved to the user's draft for editing; not yet sent.",
                                        now_ms(),
                                    );
                                }
                                v.set_draft(&taken.text, window, cx);
                                v.attachments = taken.attachments;
                                v.queue_paused &= !v.queue.is_empty();
                                v.error = None;
                            } else {
                                v.error = Some("Send or clear what is in the field first: a queued message is edited there.".into());
                            }
                        }
                        cx.notify();
                    })))
                    .child(
                        crate::controls::hint(presentation::control(format!("queue-remove-{i}"), "×"), "Remove from the queue").on_click(
                            cx.listener(move |v, _, _, cx| {
                                if i < v.queue.len() {
                                    let removed = v.queue.remove(i);
                                    if !v.save_queue(cx) {
                                        v.queue.insert(i, removed);
                                        v.error = Some("The message was not removed: the queue could not be saved.".into());
                                        return cx.notify();
                                    }
                                    v.telegram_taken(&removed);
                                    if let Some(run) = &removed.routine_run
                                        && let Err(error) = companion_state::routines::history::delivery(
                                            &companion_state::waifu_home(),
                                            run,
                                            "cancelled",
                                            "Removed from the chat queue by the user.",
                                            now_ms(),
                                        )
                                    {
                                        v.error = Some(error);
                                        return cx.notify();
                                    }
                                    v.queue_paused &= !v.queue.is_empty();
                                }
                                cx.notify();
                            }),
                        ),
                    ),
            );
        }
        list.into_any_element()
    }

    pub(super) fn input_row(&self, ch: &Character, alive: bool, cx: &mut Context<Self>) -> AnyElement {
        let blocked = alive && self.status_word(cx).as_deref() == Some("blocked") && !self.asking();
        let note = if !alive {
            Some("The session has ended.".to_string())
        } else if blocked {
            Some(format!("{} needs you in their terminal.", ch.name))
        } else {
            self.error.clone()
        };
        let slash = self.slash_options(cx);
        let small = |t: String| div().text_size(px(crate::tokens::text::BODY)).text_color(hex(colors::DIM)).child(t);
        let mut col = div().w_full().min_w_0().flex_none().flex().flex_col().gap(px(crate::tokens::space::XS)).font_family(UI_FONT);
        if !self.queue.is_empty() {
            col = col.child(self.queue_list(ch, cx));
        }
        if !self.attachments.is_empty() {
            col = col.child(div().flex().flex_wrap().gap(px(crate::tokens::space::S)).children(self.attachments.iter().enumerate().map(
                |(i, a)| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::XS))
                        .child(img(PathBuf::from(&a.path)).size(px(96.)).aspect_square().object_fit(gpui::ObjectFit::Contain))
                        .child(
                            div()
                                .id(SharedString::from(format!("rm-img-{i}")))
                                .text_size(px(crate::tokens::text::BODY))
                                .text_color(hex(colors::LIGHT))
                                .cursor_pointer()
                                .child(format!(
                                    "{} · Remove",
                                    a.number.map_or_else(|| format!("Image {}", i + 1), |n| format!("Image #{n}"))
                                ))
                                .on_click(cx.listener(move |v, _, window, cx| {
                                    if !v.sending && i < v.attachments.len() {
                                        let removed = v.attachments.remove(i);
                                        // The words that named it go with it.
                                        if let Some(n) = removed.number {
                                            let draft = v.draft(cx);
                                            let without = without_image_ref(&draft, n);
                                            if without != draft {
                                                v.set_draft(&without, window, cx);
                                                v.flush_draft(cx);
                                            }
                                        }
                                        let path = PathBuf::from(removed.path);
                                        let cache = companion_state::waifu_home().join("attachments/companion");
                                        if path.parent() == Some(cache.as_path()) {
                                            let _ = std::fs::remove_file(path);
                                        }
                                    }
                                    cx.notify();
                                })),
                        )
                },
            )));
        }
        if !slash.is_empty() {
            let sel = self.slash_index.min(slash.len() - 1);
            col = col.child(div().flex().flex_col().border_1().border_color(parse_hex(&ch.plate)).bg(hex(colors::FILL)).children(
                slash.iter().take(8).enumerate().map(|(i, s)| {
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .px(px(8.))
                        .py(px(2.))
                        .text_size(px(crate::tokens::text::BODY))
                        .when(i == sel, |d| d.bg(hex(colors::DARK)))
                        .child(div().text_color(hex(colors::TEXT)).child(s.command.clone()))
                        .child(div().text_color(hex(colors::DIM)).child(s.description.clone()))
                }),
            ));
        }
        if let Some(cmd) = self.slash_command.clone().filter(|_| alive) {
            col = col.child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .items_center()
                    .child(small(format!("{cmd} sent to the waifu's terminal above.")))
                    .child(
                        div()
                            .id("back-to-chat")
                            .px(px(8.))
                            .py(px(3.))
                            .border_1()
                            .border_color(parse_hex(&ch.plate))
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(colors::LIGHT))
                            .cursor_pointer()
                            .child("Back to chat")
                            .on_click(cx.listener(|v, _, window, cx| v.back_to_chat(window, cx))),
                    ),
            );
        }
        if self.interrupting {
            col = col.child(small("Interrupting…".into()));
        }
        // A passing word (Copied, Link copied) sits over the bottom of the chat, without taking a line: the
        // chat above does not move for it.
        if let Some((n, _)) = &self.notice {
            col = col.child(div().relative().h(px(0.)).child(
                small(n.clone()).absolute().bottom(px(2.)).left_0().px(px(6.)).py(px(1.)).bg(hex(colors::FILL)).whitespace_nowrap(),
            ));
        }
        if let Some(n) = note {
            col = col.child(small(n));
        }
        col.child(
            div()
                .w_full()
                .min_w_0()
                .min_h(px(INPUT_H))
                .max_h(px(180.))
                .border_2()
                .border_color(if blocked { parse_hex(&ch.plate) } else { hex(colors::DARK) })
                .bg(hex(colors::FILL))
                .text_color(hex(colors::TEXT))
                .text_size(px(crate::tokens::text::READING))
                // The field emits PressEnter and propagates Enter. Consume the submit keystroke
                // here so text input cannot insert a newline before the subscriber reads the draft.
                .on_action(|_: &gpui_component::input::Enter, _, cx| cx.stop_propagation())
                .on_action(cx.listener(|v, _: &crate::ChatHistoryUp, window, cx| v.on_arrow(-1, false, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatHistoryDown, window, cx| v.on_arrow(1, false, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatRecallUp, window, cx| v.on_arrow(-1, true, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatRecallDown, window, cx| v.on_arrow(1, true, window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatComplete, window, cx| v.on_complete(window, cx)))
                .on_action(cx.listener(|v, _: &crate::ChatStop, window, cx| {
                    if v.composing(window, cx) || !v.escape(cx) {
                        cx.propagate();
                    }
                }))
                .on_action(cx.listener(|v, _: &crate::ChatPaste, window, cx| v.on_paste(window, cx)))
                .child(Textarea::new(&self.input).appearance(false)),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(crate::tokens::space::S))
                .items_center()
                .child(
                    crate::ui::icon_only(presentation::control("chat-attach", ""), crate::ui::ActionIcon::Attach, "Attach files")
                        .on_click(cx.listener(|v, _, w, cx| v.pick_files(w, cx))),
                )
                .child(
                    crate::ui::icon_only(
                        presentation::control("term-toggle", ""),
                        crate::ui::ActionIcon::Terminal,
                        "Show or hide the terminal",
                    )
                    // Opened to type in: the keyboard goes to the terminal, and back to the message field when it folds.
                    .on_click(cx.listener(|v, _, window, cx| {
                        if v.persistent.changing {
                            return;
                        }
                        if v.term_open {
                            v.back_to_chat(window, cx);
                        } else {
                            v.auto_opened = false;
                            v.show_terminal(cx);
                        }
                    })),
                )
                .when(self.term_info(cx).2.as_deref() == Some("codex"), |row| row.child(self.persistent_button(cx)))
                .child(div().flex_1())
                .child(
                    if self.status_word(cx).as_deref() == Some("working") || (self.waiting.is_some() && !self.sending) || self.interrupting
                    {
                        presentation::control("chat-stop", if self.interrupting { "Stopping…" } else { "Stop" })
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.escape(cx);
                            }))
                            .into_any_element()
                    } else {
                        // Enter sends: there is no button for it. While a message is on its way, that is said here.
                        div()
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(colors::DIM))
                            .children(self.sending.then_some(if self.persistent.changing { "Switching…" } else { "Sending…" }))
                            .into_any_element()
                    },
                ),
        )
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_can_report_work_for_a_background_agent_after_the_main_turn_ends() {
        let mut terminal: hc_client::Terminal = serde_json::from_value(json!({
            "address": "t1", "state": "live", "status": {"app": "claude-code", "state": "working"},
            "records": {"child": {"app": "claude-code", "state": "working"}}
        }))
        .unwrap();
        assert!(background_work(&terminal));
        terminal.status.as_mut().unwrap().state = "blocked".into();
        assert!(!background_work(&terminal));
        terminal.status.as_mut().unwrap().state = "working".into();
        terminal.records.get_mut("child").unwrap().state = "blocked".into();
        assert!(!background_work(&terminal));
        terminal.records.clear();
        assert!(!background_work(&terminal));
    }
}

/// How a message names its image number `n`.
pub(super) fn image_ref(n: u32) -> String {
    format!("[Image #{n}]")
}

/// The draft without the words that name image `n` (and the space typed after them).
fn without_image_ref(draft: &str, n: u32) -> String {
    let token = image_ref(n);
    let with_space = format!("{token} ");
    if draft.contains(&with_space) { draft.replacen(&with_space, "", 1) } else { draft.replacen(&token, "", 1) }
}

#[cfg(test)]
mod image_ref_tests {
    use super::*;

    #[test]
    fn removing_an_image_takes_its_name_out_of_the_draft() {
        assert_eq!(without_image_ref("Compare [Image #1] with [Image #2] please", 1), "Compare with [Image #2] please");
        assert_eq!(without_image_ref("See [Image #12]", 12), "See ");
        assert_eq!(without_image_ref("See [Image #1]", 2), "See [Image #1]", "another image's name stays");
    }
}
