//! Waifus picked on the Hub (Shift+click, Shift+drag): a bar over the field to message, rest or dismiss
//! all of them at once. Dismissing and resting ask first; a locked waifu is not dismissed.
use crate::Main;
use crate::helpers;
use crate::rpg::color;
use companion_hub::world::Member;
use gpui::{
    AnyElement, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window,
    div, px,
};
use gpui_component::input::{Input, InputEvent, InputState};
use serde_json::{Value, json};

/// Why a Rest cannot resume: the waifu never started a conversation of her own.
pub(crate) const NO_CONVERSATION: &str = "no conversation to resume";

/// Why a Rest refuses: a live waifu already holds the conversation (src/rest.ts `restPreview`).
pub(crate) const HELD_ELSEWHERE: &str = "is already open in";

/// An action on the picked waifus waiting for the user's yes.
pub(crate) enum Confirm {
    Dismiss(Vec<Member>),
    Rest(Vec<Member>),
}

/// Sends `text` to each `(terminal, character)` in turn: what became of each send, as the Signal Bell reports
/// it (terminal, character, sent, a word on it).
pub(crate) fn send_each(client: &hc_client::Client, sends: Vec<(String, String)>, text: &str) -> Vec<(String, String, bool, String)> {
    sends
        .into_iter()
        .map(|(terminal, character)| match client.call::<Value>("terminal.send", json!({"terminal": terminal, "text": text})) {
            Ok(_) => (terminal, character, true, "sent".to_string()),
            Err(e) => {
                let why = if e.kind() == Some("blocked") { "waiting on you in their terminal".to_string() } else { e.to_string() };
                (terminal, character, false, why)
            }
        })
        .collect()
}

impl Main {
    /// The message field of the bar, made once with the window.
    pub(crate) fn bulk_input(window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Message to the picked waifus…"));
        cx.subscribe(&input, |this, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.bulk_send(cx);
            }
        })
        .detach();
        input
    }

    pub(crate) fn picked_name(&self, m: &Member) -> String {
        self.roster.characters.get(&m.character).map_or_else(|| m.character.clone(), |c| c.name.clone())
    }

    pub(crate) fn names(&self, members: &[Member]) -> String {
        let names: Vec<String> = members.iter().map(|m| self.picked_name(m)).collect();
        match names.len() {
            0 => String::new(),
            1..=5 => names.join(", "),
            n => format!("{}, and {} more", names[..4].join(", "), n - 4),
        }
    }

    /// A stopped session settled with the waifu holding its conversation (`rest settle`): that waifu's own chat
    /// is the one to use, so the stopped session's chats close, and its Ubermode goes to the holder.
    pub(crate) fn settled(&mut self, old: &Member, result: &Value, cx: &mut Context<Self>) {
        let warnings = helpers::warnings(result);
        if !warnings.is_empty() {
            self.sticky_toasts.push(("Settled, with a warning".into(), warnings));
        }
        self.close_chats_of(&old.terminal);
        if self.settings.uber.remove(&old.key()) {
            self.settings.uber.insert(format!(
                "{}:{}",
                result["terminal"].as_str().unwrap_or_default(),
                result["spawn"].as_str().unwrap_or_default()
            ));
            self.apply_settings(cx);
        }
        cx.notify();
    }

    /// The message in the bar's field, to every picked waifu.
    pub(crate) fn bulk_send(&mut self, cx: &mut Context<Self>) {
        let text = self.bulk_text.read(cx).value().trim().to_string();
        let members: Vec<Member> = self.hub.read(cx).picked_members().into_iter().filter(|m| !m.terminal.contains('/')).collect();
        if text.is_empty() || members.is_empty() || self.bulk_busy {
            return;
        }
        let Some(client) = self.core.read(cx).client.clone() else {
            self.toasts.push(("Not sent".into(), companion_hub::copy::NOT_CONNECTED.into()));
            return cx.notify();
        };
        self.bulk_busy = true;
        cx.notify();
        let sends: Vec<(String, String)> = members.iter().map(|m| (m.terminal.clone(), m.character.clone())).collect();
        let message = text.clone();
        let task = cx.background_executor().spawn(async move { send_each(&client, sends, &message) });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            let _ = this.update(cx, |m, cx| {
                m.bulk_busy = false;
                let reached: Vec<String> = results.iter().filter(|r| r.2).map(|r| r.0.clone()).collect();
                m.hub.update(cx, |h, cx| h.bell_mail(&reached, cx));
                let failed: Vec<String> = results
                    .iter()
                    .filter(|r| !r.2)
                    .map(|r| format!("{}: {}", m.roster.characters.get(&r.1).map_or(r.1.as_str(), |c| c.name.as_str()), r.3))
                    .collect();
                if failed.is_empty() {
                    m.toasts.push(("Sent".into(), format!("To {} waifu{}.", reached.len(), if reached.len() == 1 { "" } else { "s" })));
                    // The field clears only when it still holds the message that went out.
                    if m.bulk_text.read(cx).value().trim() == text {
                        m.bulk_clear = true;
                    }
                } else {
                    m.sticky_toasts.push(("Not every message went out".into(), failed.join("\n")));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Ends the picked waifus' sessions, after the user said yes; their worktrees stay. Locked ones are kept.
    fn bulk_dismiss(&mut self, members: Vec<Member>, cx: &mut Context<Self>) {
        let going: Vec<Member> = members.into_iter().filter(|m| !self.is_locked(m) && !m.terminal.contains('/')).collect();
        for m in &going {
            self.dismiss(m, cx);
        }
        self.hub.update(cx, |h, cx| h.clear_picks(cx));
    }

    /// Rests the picked waifus one after another, each where it is, its conversation resumed: what the Inn does
    /// with "Resume". A waifu with no conversation to resume (it needs a written handoff) is said, not rested. A
    /// stopped one whose conversation another waifu already holds is settled with that one (`rest settle`).
    pub(crate) fn bulk_rest(&mut self, members: Vec<Member>, window: &mut Window, cx: &mut Context<Self>) {
        let (repo, home) = (self.repo.clone(), self.app_home.clone());
        let members: Vec<Member> = members.into_iter().filter(|m| !m.terminal.contains('/')).collect();
        // The picked waifus go at once: nothing else is done to them while they rest, and what is picked
        // meanwhile is the user's next selection.
        self.hub.update(cx, |h, cx| h.clear_picks(cx));
        self.bulk_busy = true;
        cx.notify();
        let task = cx.background_executor().spawn(async move {
            members
                .into_iter()
                .map(|m| {
                    let preview = helpers::run_cli(&repo, &home, "rest", &["preview".into(), m.terminal.clone(), m.spawn.clone()]);
                    let result = preview.and_then(|p| {
                        if p["ready"] != true {
                            let reason = p["reason"].as_str().unwrap_or("not ready to rest").to_string();
                            // Taken over already (a live waifu holds the conversation): hand what names this
                            // session to that one, which is where she now is.
                            if reason.contains(HELD_ELSEWHERE) {
                                return helpers::run_cli(&repo, &home, "rest", &["settle".into(), m.terminal.clone(), m.spawn.clone()])
                                    .map_err(|e| format!("{reason} ({e})"));
                            }
                            return Err(reason);
                        }
                        if p["session"].as_str().is_none() {
                            return Err(format!("{NO_CONVERSATION}: rest it at the Inn with a handoff"));
                        }
                        let token = p["token"].as_str().unwrap_or_default().to_string();
                        let args = vec![
                            "apply".into(),
                            m.terminal.clone(),
                            m.spawn.clone(),
                            "--agent".into(),
                            m.agent.clone(),
                            "--mode".into(),
                            "resume".into(),
                            "--token".into(),
                            token,
                        ];
                        helpers::run_cli(&repo, &home, "rest", &args)
                    });
                    (m, result)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn_in(window, async move |this, cx| {
            let results = task.await;
            let _ = this.update_in(cx, |m, window, cx| {
                m.bulk_busy = false;
                let mut failed = vec![];
                let mut rested = 0;
                for (member, result) in results {
                    match result {
                        // Settled with the waifu already holding her conversation: that waifu's own chat is the
                        // one to use, so the stopped session's chats close.
                        Ok(r) if r["settled"] == true => {
                            m.settled(&member, &r, cx);
                            rested += 1;
                        }
                        Ok(r) => match m.rested(&member, &r, window, cx) {
                            Some(_) => rested += 1,
                            None => failed.push(format!("{}: the rest did not say where it went on", m.picked_name(&member))),
                        },
                        Err(e) => {
                            if e.starts_with(NO_CONVERSATION) {
                                m.stranded_no_conversation.insert(member.key());
                            }
                            failed.push(format!("{}: {e}", m.picked_name(&member)))
                        }
                    }
                }
                if rested > 0 {
                    m.toasts.push((
                        "Rested".into(),
                        format!("{rested} waifu{} restored in the same worktree.", if rested == 1 { "" } else { "s" }),
                    ));
                }
                if !failed.is_empty() {
                    m.sticky_toasts.push(("Not every waifu could rest".into(), failed.join("\n")));
                }
                m.refresh_observe(true, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The bar over the Hub while waifus are picked.
    pub(crate) fn bulk_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.active_tab != 0 {
            return None;
        }
        let picked = self.hub.read(cx).picked_members();
        if picked.is_empty() {
            self.bulk_confirm = None;
            return None;
        }
        if std::mem::take(&mut self.bulk_clear) {
            self.bulk_text.update(cx, |s, cx| s.set_value("", window, cx));
        }
        let button = |id: &str, label: String| crate::panels::button(id.to_string(), label).children(crate::probe::mark(id));
        let head = div()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::S))
            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().text_color(color("gold")).child(format!(
                "{} picked: {}",
                picked.len(),
                self.names(&picked)
            )))
            .child(button("bulk-clear", "Clear".into()).on_click(cx.listener(|this, _, _, cx| {
                this.bulk_confirm = None;
                this.hub.update(cx, |h, cx| h.clear_picks(cx));
            })));
        let row = match &self.bulk_confirm {
            Some(confirm) => {
                let (question, yes, dismiss) = match confirm {
                    Confirm::Dismiss(members) => {
                        let (locked, going): (Vec<Member>, Vec<Member>) = members.iter().cloned().partition(|m| self.is_locked(m));
                        let mut q = format!("End the sessions of {}? Their worktrees and chats are kept.", self.names(&going));
                        if !locked.is_empty() {
                            q.push_str(&format!(" Locked, so kept: {}.", self.names(&locked)));
                        }
                        (q, format!("Dismiss {}", going.len()), true)
                    }
                    Confirm::Rest(members) => (
                        format!("Rest {}? Each starts again in the same worktree and goes on with its conversation.", self.names(members)),
                        format!("Rest {}", members.len()),
                        false,
                    ),
                };
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(div().flex_1().min_w_0().text_color(color("text")).child(question))
                    .child(button("bulk-yes", yes).on_click(cx.listener(move |this, _, window, cx| {
                        if this.bulk_busy {
                            return;
                        }
                        match this.bulk_confirm.take() {
                            Some(Confirm::Dismiss(members)) if dismiss => this.bulk_dismiss(members, cx),
                            Some(Confirm::Rest(members)) => this.bulk_rest(members, window, cx),
                            _ => {}
                        }
                        cx.notify();
                    })))
                    .child(button("bulk-cancel", "Cancel".into()).on_click(cx.listener(|this, _, _, cx| {
                        this.bulk_confirm = None;
                        cx.notify();
                    })))
            }
            None => {
                let (rest_these, dismiss_these) = (picked.clone(), picked.clone());
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .id("bulk-message")
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .children(crate::probe::mark("bulk-message"))
                            .child(Input::new(&self.bulk_text)),
                    )
                    .child(
                        button("bulk-send", if self.bulk_busy { "Sending…".into() } else { "Send".into() })
                            .on_click(cx.listener(|this, _, _, cx| this.bulk_send(cx))),
                    )
                    .child(button("bulk-rest", "Rest…".into()).on_click(cx.listener(move |this, _, _, cx| {
                        if this.bulk_busy {
                            return;
                        }
                        this.bulk_confirm = Some(Confirm::Rest(rest_these.clone()));
                        cx.notify();
                    })))
                    .child(button("bulk-dismiss", "Dismiss…".into()).on_click(cx.listener(move |this, _, _, cx| {
                        if this.bulk_busy {
                            return;
                        }
                        this.bulk_confirm = Some(Confirm::Dismiss(dismiss_these.clone()));
                        cx.notify();
                    })))
            }
        };
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .bottom(px(110.))
                .flex()
                .justify_center()
                .child(
                    div()
                        .id("bulk-bar")
                        .occlude()
                        .w(px(760.))
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::S))
                        .p(px(crate::tokens::space::M))
                        .bg(color("panel"))
                        .border_1()
                        .border_color(color("gold"))
                        .rounded(px(6.))
                        .child(head)
                        .child(row),
                )
                .into_any_element(),
        )
    }
}
