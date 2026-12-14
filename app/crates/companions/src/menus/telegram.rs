//! The Workshop's Telegram section: a private bot of the user's own, paired with one account, sending the
//! signals of the projects chosen here. What it says about privacy is part of the consent, not decoration.
use super::{Action, MenuView, searching};
use crate::rpg::color;
use companion_hub::world::basename;
use companion_state::telegram::{Action as TelegramAction, Filters, Status};
use gpui::{Context, Div, SharedString, Window, div, prelude::*, px};
use gpui_component::{
    input::{Input, InputEvent, InputState},
    switch::Switch,
};

/// Words the page's search finds the section by.
const WORDS: &str = "telegram bot botfather token pair pairing phone mobile notifications privacy cloud signals projects questions choices";

/// Whether `text` has the shape of a bot token from @BotFather (`123456789:AA…`). It catches a wrong paste
/// here; the bridge alone knows whether Telegram takes it.
pub(super) fn token_shape(text: &str) -> bool {
    let Some((id, secret)) = text.split_once(':') else { return false };
    !id.is_empty()
        && id.bytes().all(|b| b.is_ascii_digit())
        && secret.len() >= 30
        && secret.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The projects the section offers: those with a waifu now, and those chosen before that have none now (so
/// that they can be taken off), each with whether it is open now. By full path, in order.
pub(super) fn offered(open: &[String], chosen: &[String]) -> Vec<(String, bool)> {
    let mut all: Vec<(String, bool)> = open.iter().map(|p| (p.clone(), true)).collect();
    all.extend(chosen.iter().filter(|p| !open.contains(p)).map(|p| (p.clone(), false)));
    all.sort();
    all.dedup_by(|a, b| a.0 == b.0);
    all
}

/// The filters with `project` shared or not.
pub(super) fn with_project(filters: &Filters, project: &str, on: bool) -> Filters {
    let mut next = filters.clone();
    if on {
        next.projects.entry(project.into()).or_insert_with(crate::chat::now_ms);
    } else {
        next.projects.remove(project);
    }
    next
}

/// One line for the self-test's report: what is set up, never the token or the code.
pub(super) fn summary(t: &Status) -> String {
    format!(
        "bot={} code={} paired={} enabled={} busy={} projects={} prs={} done={} details={} error={}",
        !t.bot.is_empty(),
        !t.code.is_empty(),
        t.account.is_some(),
        t.enabled,
        t.busy,
        t.filters.projects.len(),
        t.filters.prs,
        t.filters.done,
        t.filters.details,
        !t.error.is_empty()
    )
}

impl MenuView {
    /// The masked token field, made once; Enter connects as the button does.
    fn telegram_token(&mut self, window: &mut Window, cx: &mut Context<Self>) -> gpui::Entity<InputState> {
        if let Some(input) = &self.telegram_token {
            return input.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx).masked(true).placeholder("123456789:AA… from @BotFather"));
        cx.subscribe_in(&input, window, |v, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                v.telegram_connect(None, window, cx);
            }
        })
        .detach();
        self.telegram_token = Some(input.clone());
        input
    }

    /// Hands the token to the bridge: the one given (from the clipboard), or the field's. The field is emptied
    /// at once, so that the token is not kept in the page.
    fn telegram_connect(&mut self, given: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let token = match given {
            Some(token) => token,
            None => self.telegram_token.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default(),
        };
        let token = token.trim().to_string();
        if let Some(input) = &self.telegram_token {
            input.update(cx, |s, cx| s.set_value("", window, cx));
        }
        if token.is_empty() {
            self.telegram_hint = Some("Paste the token @BotFather gave you first.".into());
        } else if !token_shape(&token) {
            self.telegram_hint = Some("Paste the complete token from @BotFather.".into());
        } else {
            self.telegram_hint = None;
            cx.emit(Action::Telegram(TelegramAction::Connect(token)));
        }
        cx.notify();
    }

    pub(super) fn heading(&self, text: &'static str) -> Div {
        div().text_color(color("gold")).child(text)
    }

    pub(super) fn workshop_telegram(&mut self, mut body: Div, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if !self.shows("telegram", WORDS) {
            return body;
        }
        let t = self.data.telegram.clone();
        body = body.child(self.telegram_privacy());
        body = body.child(if t.bot.is_empty() { self.telegram_setup(&t, window, cx) } else { self.telegram_connection(&t, cx) });
        if t.account.is_some() { body.child(self.mobile_filters(&t, "telegram", Action::Telegram, cx)) } else { body }
    }

    /// What leaves the Mac, and what does not.
    fn telegram_privacy(&self) -> Div {
        self.card()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .child(self.heading("Dispatch Hall on Telegram"))
            .child(self.label("Get signals from selected projects. Reply to a notice or a /waifus card to message that session. Use /pending to see what needs you."))
            .child(self.label("Telegram stores names, notices, your messages and full answers in its cloud. Bot chats lack end-to-end encryption."))
            .child(self.label("A reply can start work. Answer questions and approve requests on your Mac. Choose projects to start sharing."))
    }

    /// No bot yet: how to make one, and where its token goes.
    fn telegram_setup(&mut self, t: &Status, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let input = self.telegram_token(window, cx);
        let busy = t.busy;
        let mut card = self
            .card()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .child(self.heading("Connect a bot"))
            .child(self.label("1. Send /newbot to @BotFather in Telegram. Create a bot just for Waifu ADE."))
            .child(self.label("2. Copy the token from @BotFather. Keep it private."))
            .child(self.label("3. Paste it here to save it in Keychain. Clear your clipboard afterwards."))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(div().flex_1().min_w(px(200.)).children(crate::probe::mark("telegram-token")).child(Input::new(&input)))
                    .child(
                        crate::panels::button("telegram-connect".into(), if busy { "Connecting…" } else { "Connect" }.into())
                            .flex_none()
                            .children(crate::probe::mark("telegram-connect"))
                            .on_click(cx.listener(move |v, _, window, cx| {
                                if !busy {
                                    v.telegram_connect(None, window, cx);
                                }
                            })),
                    )
                    .child(
                        crate::panels::button("telegram-paste".into(), "Paste token and connect".into())
                            .flex_none()
                            .children(crate::probe::mark("telegram-paste"))
                            .on_click(cx.listener(move |v, _, window, cx| {
                                if busy {
                                    return;
                                }
                                // Straight from the clipboard to the bridge: the token is never put on screen.
                                let text = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
                                v.telegram_connect(Some(text), window, cx);
                            })),
                    ),
            );
        for why in [self.telegram_hint.clone(), Some(t.error.clone()).filter(|e| !e.is_empty())].into_iter().flatten() {
            card = card.child(div().text_color(color("failed")).child(format!("⚑ {why}")));
        }
        card
    }

    /// A bot is set: its pairing, its switch, and forgetting it.
    fn telegram_connection(&mut self, t: &Status, cx: &mut Context<Self>) -> Div {
        let bot = format!("@{}", t.bot);
        let mut card = self.card().flex().flex_col().gap(px(crate::tokens::space::S)).child(self.heading("Connection"));
        match t.account {
            Some(account) => {
                card = card
                    .child(self.label(format!("{bot} is paired with Telegram account {account}. Only that account can use it.")))
                    .child(div().flex().child(div().relative().children(crate::probe::mark("telegram-enabled")).child(self.keyed_switch(
                        "telegram-enabled",
                        Switch::new("telegram-enabled").label("Enable Telegram").checked(t.enabled),
                        t.enabled,
                        |on| Action::Telegram(TelegramAction::Enable(on)),
                        cx,
                    ))))
                    .child(self.label(if t.enabled {
                        "Pausing cancels queued Telegram messages and stops forwarding answers."
                    } else {
                        "Paused. Messages sent while paused will be skipped when you resume."
                    }));
            }
            None if t.code.is_empty() => {
                card = card.child(self.label(format!("{bot} is connected, but not paired with your Telegram account yet."))).child(
                    self.button("telegram-pair", "Pair", Action::Telegram(TelegramAction::Pair), cx)
                        .children(crate::probe::mark("telegram-pair")),
                );
            }
            None => {
                let command = format!("/start {}", t.code);
                card = card
                    .child(self.label(format!("Send this command in a private chat with {bot} within 5 minutes.")))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(px(crate::tokens::space::M))
                            .child(
                                div()
                                    .font_family(crate::tokens::HEADING_FONT)
                                    .text_size(px(crate::tokens::text::PANEL))
                                    .text_color(color("goldHighlight"))
                                    .children(crate::probe::mark("telegram-code"))
                                    .child(format!("/start {}", t.code)),
                            )
                            .child(crate::panels::button("telegram-copy".into(), "Copy command".into()).on_click(
                                cx.listener(move |_, _, _, cx| cx.write_to_clipboard(gpui::ClipboardItem::new_string(command.clone()))),
                            ))
                            .child(
                                self.button("telegram-pair", "New code", Action::Telegram(TelegramAction::Pair), cx)
                                    .children(crate::probe::mark("telegram-pair")),
                            ),
                    )
                    .child(self.label("The first account to send it becomes the only one the bot listens to."));
            }
        }
        if t.busy {
            card = card.child(self.label("Working…"));
        }
        if !t.error.is_empty() {
            card = card.child(div().text_color(color("failed")).child(format!("⚑ {}", t.error)));
        }
        let forget = if self.telegram_forget_armed {
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .child(self.label(format!("Forget {bot}? Its token is removed from this Mac and the pairing ends.")))
                .child(
                    self.button("telegram-forget-confirm", "Forget bot", Action::Telegram(TelegramAction::Disconnect), cx)
                        .children(crate::probe::mark("telegram-forget-confirm"))
                        .on_click(cx.listener(|v, _, _, cx| {
                            v.telegram_forget_armed = false;
                            cx.notify();
                        })),
                )
                .child(crate::panels::button("telegram-forget-cancel".into(), "Cancel".into()).on_click(cx.listener(|v, _, _, cx| {
                    v.telegram_forget_armed = false;
                    cx.notify();
                })))
        } else {
            div().child(
                crate::panels::button("telegram-forget".into(), "Disconnect and forget…".into())
                    .children(crate::probe::mark("telegram-forget"))
                    .on_click(cx.listener(|v, _, _, cx| {
                        v.telegram_forget_armed = true;
                        cx.notify();
                    })),
            )
        };
        card.child(forget)
    }

    /// Which projects are shared, and which kinds of signal besides those that need the user.
    pub(super) fn mobile_filters(&mut self, t: &Status, prefix: &str, wrap: fn(TelegramAction) -> Action, cx: &mut Context<Self>) -> Div {
        let filters = t.filters.clone();
        let mut card = self.card().flex().flex_col().gap(px(crate::tokens::space::S)).child(self.heading("Shared projects")).child(
            self.label(format!(
                "{} · Get alerts for requests, blocked sessions and errors.",
                match filters.projects.len() {
                    0 => "No projects shared".to_string(),
                    1 => "1 project shared".to_string(),
                    n => format!("{n} projects shared"),
                }
            )),
        );
        let mut projects = offered(&self.projects(), &filters.projects.keys().cloned().collect::<Vec<_>>());
        // A search that names projects narrows the list to them.
        if searching(&self.query) && projects.iter().any(|(p, _)| self.matches(p)) {
            projects.retain(|(p, _)| self.matches(p));
        }
        if projects.is_empty() {
            card = card.child(self.label("No projects have a waifu right now. Projects appear here while one works in them."));
        }
        for (project, open) in projects {
            let on = filters.projects.contains_key(&project);
            let id = format!("{prefix}-project-{project}");
            let (f, path) = (filters.clone(), project.clone());
            card =
                card.child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(crate::tokens::space::M))
                        .child(div().relative().flex_none().children(crate::probe::mark(&id)).child(self.keyed_switch(
                            &id,
                            Switch::new(SharedString::from(id.clone())).checked(on),
                            on,
                            move |on| wrap(TelegramAction::Filter(with_project(&f, &path, on))),
                            cx,
                        )))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .child(div().overflow_hidden().text_ellipsis().whitespace_nowrap().text_color(color("gold")).child(
                                    if open { basename(&project).to_string() } else { format!("{} · not open now", basename(&project)) },
                                ))
                                .child(
                                    div()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .text_size(px(crate::tokens::text::BODY))
                                        .text_color(color("textSecondary"))
                                        .child(project.clone()),
                                ),
                        ),
                );
        }
        card = card.child(div().mt(px(crate::tokens::space::S)).child(self.heading("Also send")));
        type Toggle = (&'static str, &'static str, bool, fn(&mut Filters, bool));
        let kinds: [Toggle; 4] = [
            ("questions", "Question text and choices, which may contain private details", filters.questions, |f, on| f.questions = on),
            ("prs", "Pull requests opened or updated", filters.prs, |f, on| f.prs = on),
            ("done", "Finished work without a pull request", filters.done, |f, on| f.done = on),
            ("details", "Notice previews, which may contain private details", filters.details, |f, on| f.details = on),
        ];
        for (kind, title, on, set) in kinds {
            let id = format!("{prefix}-{kind}");
            let f = filters.clone();
            card = card.child(div().relative().children(crate::probe::mark(&id)).child(self.keyed_switch(
                &id,
                Switch::new(SharedString::from(id.clone())).label(title).checked(on),
                on,
                move |on| {
                    let mut next = f.clone();
                    set(&mut next, on);
                    wrap(TelegramAction::Filter(next))
                },
                cx,
            )));
        }
        card
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_is_a_number_a_colon_and_a_long_code() {
        assert!(token_shape("123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw-_"));
        assert!(!token_shape("AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw"));
        assert!(!token_shape("12ab:AAHdqTcvCH1vGWJxfSeofSAs0K5PALDsaw"));
        assert!(!token_shape("123456789:short"));
        assert!(!token_shape("123456789:AAHdqTcvCH1vGWJxfSeofSAs0K5PA LDsaw"));
    }

    #[test]
    fn chosen_projects_without_a_waifu_stay_offered_to_be_taken_off() {
        let open = vec!["/a/two".to_string(), "/a/one".to_string()];
        let chosen = vec!["/a/gone".to_string(), "/a/one".to_string()];
        assert_eq!(offered(&open, &chosen), vec![("/a/gone".into(), false), ("/a/one".into(), true), ("/a/two".into(), true)]);
    }

    #[test]
    fn sharing_a_project_touches_only_that_project() {
        let f = Filters { projects: [("/b".into(), 5)].into(), prs: true, ..Default::default() };
        let on = with_project(&f, "/a", true);
        assert!(on.projects.contains_key("/a") && on.projects["/b"] == 5);
        assert!(on.prs);
        assert_eq!(with_project(&on, "/a", true).projects, on.projects);
        assert_eq!(with_project(&on, "/b", false).projects, [("/a".into(), on.projects["/a"])].into());
    }
}
