//! The Dispatch Hall page: the signals that need the user, by kind and project, and one signal in detail.
use super::{Action, Data, MenuView};
use crate::rpg::{Skin, color};
use companion_hub::world::{Member, basename};
use companion_state::inbox::Notice;
use companion_state::types::AskRecord;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use gpui_component::{scroll::ScrollableElement, text::TextView};

#[derive(Clone, PartialEq)]
pub(super) struct Signal {
    pub(super) id: String,
    pub(super) title: String,
    pub(super) body: String,
    pub(super) kind: &'static str,
    pub(super) member: Option<Member>,
    pub(super) notice: Option<Notice>,
    pub(super) project: String,
    pub(super) character: String,
}

/// Live waits are authoritative. A notice is a message, never an inferred approval.
/// Session keys include spawn IDs so a reused terminal cannot inherit old actions.
pub(super) fn signals(data: &Data) -> Vec<Signal> {
    let mut rows = Vec::new();
    for m in data.members.iter().filter(|m| matches!(m.state.as_deref(), Some("blocked" | "error"))) {
        let error = m.state.as_deref() == Some("error");
        rows.push(Signal {
            id: format!("live:{}", m.key()),
            title: if error { "Session needs checking" } else { "Waiting for your input" }.into(),
            body: if error {
                "Open the originating session to inspect its error and decide what to do next."
            } else {
                "This harness is waiting. Open its chat or terminal to inspect and answer the actual request."
            }
            .into(),
            kind: if error { "errors" } else { "attention" },
            member: Some(m.clone()),
            notice: None,
            project: m.project.clone(),
            character: m.character.clone(),
        });
    }
    for n in data.notices.iter().filter(|n| n.state != "dismissed") {
        if rows.iter().any(|r| r.id == format!("notice:{}", n.id)) {
            continue;
        }
        let live = data.members.iter().find(|m| m.terminal == n.terminal && m.spawn == n.spawn).cloned();
        rows.push(Signal {
            id: format!("notice:{}", n.id),
            title: n.title.clone(),
            body: n.body.clone(),
            kind: if n.needs_attention() { "attention" } else { "updates" },
            member: live,
            notice: Some(n.clone()),
            project: n.project.clone(),
            character: n.character.clone(),
        });
    }
    for row in &mut rows {
        if let Some(m) = &row.member
            && row.notice.is_none()
            && let Some(ask) = data.requests.get(&m.terminal).filter(|a| a.spawn == m.spawn)
        {
            row.id = format!("request:{}:{}", m.key(), ask.id);
            row.title =
                if ask.questions.is_some() { "Question from harness".into() } else { format!("Approval requested · {}", ask.tool) };
            row.body = format!("{}\n\n{}", ask.summary, ask.detail.as_deref().unwrap_or(""));
        }
    }
    rows
}

impl MenuView {
    pub(super) fn signal_rows(&self) -> Vec<Signal> {
        let rows: Vec<Signal> = if self.section == "terminals" {
            self.data
                .members
                .iter()
                .map(|m| Signal {
                    id: format!("terminal:{}", m.key()),
                    title: companion_hub::world::state_label(m.state.as_deref(), m.news).0.to_string(),
                    body: "Open this live waifu's session, or locate it on its island.".into(),
                    kind: "terminals",
                    member: Some(m.clone()),
                    notice: None,
                    project: m.project.clone(),
                    character: m.character.clone(),
                })
                .collect()
        } else {
            self.signals.iter().filter(|s| s.kind == self.section).cloned().collect()
        };
        rows.into_iter()
            .filter(|s| {
                (self.project.is_empty() || s.project == self.project)
                    && self.matches(&format!("{} {} {} {}", s.title, s.body, s.project, self.name(&s.character)))
            })
            .collect()
    }

    pub(super) fn dispatch(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.signal_rows();
        let selected = self.selected.as_ref().and_then(|id| rows.iter().find(|s| &s.id == id));
        let mut root = div().flex().flex_col().gap(px(14.)).child(
            div().font_family("Georgia").text_size(px(22.)).text_color(color("gold")).child(format!("Incoming signals · {}", rows.len())),
        );
        if rows.is_empty() {
            return root
                .child(self.empty(
                    "All quiet here",
                    "No signals match this view. Select All terminals to find a live waifu, or Updates for their reports.",
                ))
                .into_any_element();
        }
        let narrow = self.width < 1000.;
        let mut list = div().min_w_0().flex_1().flex().flex_wrap().items_start().gap(px(16.));
        let card_width = crate::party_cards::width((self.width as f64 - if narrow { 80. } else { 560. }).max(180.));
        for s in &rows {
            let id = s.id.clone();
            let repo = crate::ui::repo();
            let mut body = if let Some(m) = &s.member {
                crate::party_cards::live_body(
                    &repo,
                    m,
                    self.data.children.iter().find(|r| r.terminal == m.terminal && r.spawn == m.spawn),
                    &format!("dispatch-{id}"),
                )
            } else {
                div().flex().flex_col().gap(px(12.))
            };
            body = body.child(div().text_size(px(14.)).child(s.title.clone())).child(self.label(basename(&s.project).to_string()));
            let mut footer = div().flex().gap(px(8.));
            if let Some(m) = &s.member
                && !m.terminal.contains('/')
            {
                let rest = m.clone();
                footer = footer.child(
                    self.skin
                        .party_button(
                            format!("dispatch-rest-{id}"),
                            "Rest",
                            cx.listener(move |_, _, _, cx| cx.emit(Action::Rest(rest.clone()))),
                        )
                        .flex_1()
                        .min_h(px(32.))
                        .py(px(4.))
                        .px(px(6.))
                        .text_size(px(14.)),
                );
                let dismiss = m.clone();
                let busy = self.data.busy.contains(&format!("dismiss:{}", m.key()));
                footer = footer.child(
                    self.skin
                        .control(
                            format!("dispatch-dismiss-{id}"),
                            format!("Dismiss {}", self.name(&m.character)),
                            if busy { Skin::PartyActionDisabled } else { Skin::PartyAction },
                            cx.listener(move |v, _, w, cx| {
                                v.focus.focus(w, cx);
                                cx.emit(Action::DismissMember(dismiss.clone()));
                            }),
                        )
                        .flex_1()
                        .min_h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(14.))
                        .child(if busy { "…" } else { "Dismiss" }),
                );
            }
            let uber = s.member.as_ref().is_some_and(|m| self.data.settings.uber.contains(&m.key()));
            let face = s.member.as_ref().map_or("idle", |m| crate::party_cards::status(m).1);
            let tile = crate::party_cards::card(
                &self.skin,
                &repo,
                format!("signal-{id}"),
                card_width,
                self.name(&s.character),
                self.roster.characters.get(&s.character).map_or(color("gold"), |c| crate::ui::parse_hex(&c.plate)),
                &s.character,
                face,
                uber,
                s.member.as_ref().is_some_and(|m| m.news),
                body,
                footer,
                cx.listener(move |v, _, _, cx| {
                    v.selected = Some(id.clone());
                    v.details_scroll.set_offset(Default::default());
                    cx.emit(Action::Highlight(v.signal_rows().iter().find(|s| s.id == id).and_then(|s| s.member.clone())));
                    cx.notify();
                }),
                cx,
            );
            let hovered_member = s.member.clone();
            list = list.child(tile.on_hover(cx.listener(move |_, hovered, _, cx| {
                cx.emit(Action::Highlight(if *hovered { hovered_member.clone() } else { None }));
            })));
            if narrow && self.selected.as_ref() == Some(&s.id) {
                list = list.child(self.signal_detail(s, cx));
            }
        }
        let mut content = div().flex().gap(px(16.)).when(!narrow, |d| d.flex_1().min_h_0()).child(if narrow {
            list.into_any_element()
        } else {
            div()
                .id("dispatch-list-scroll")
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .vertical_scrollbar(&self.scroll)
                .child(list)
                .into_any_element()
        });
        if !narrow {
            content = content.child(
                div()
                    .id("dispatch-detail-scroll")
                    .w(px(300.))
                    .flex_none()
                    .min_h_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.details_scroll)
                    .vertical_scrollbar(&self.details_scroll)
                    .children(selected.map(|s| self.signal_detail(s, cx)))
                    .when(selected.is_none(), |d| {
                        d.child(self.empty("Signal details", "Select a signal to inspect its source and available actions."))
                    }),
            );
        }
        root = root.when(!narrow, |d| d.h_full().min_h_0()).child(content);
        root.into_any_element()
    }

    /// The permission request a signal stands for, when it is one that can be answered here.
    pub(super) fn request_of(&self, s: &Signal) -> Option<AskRecord> {
        let m = s.member.as_ref().filter(|_| s.notice.is_none())?;
        self.data.requests.get(&m.terminal).filter(|a| a.spawn == m.spawn && s.id.ends_with(&a.id) && a.is_permission()).cloned()
    }

    /// A permission request in full, as its harness sent it, and the answers that may be given
    /// to it here. The text is shown as it is, never as markup: its author is the agent.
    fn request_detail(&self, mut body: gpui::Div, s: &Signal, ask: &AskRecord, cx: &mut Context<Self>) -> gpui::Div {
        let Some(member) = s.member.clone() else { return body };
        let offers = ask.offers(true);
        let text = ask.request.clone().unwrap_or_else(|| format!("{}\n\n{}", ask.summary, ask.detail.as_deref().unwrap_or("")));
        body = body.child(
            div()
                .id(SharedString::from(format!("signal-request-{}", ask.id)))
                .relative()
                .max_h(px(320.))
                .overflow_y_scroll()
                .p(px(10.))
                .bg(crate::ui::hex(0x15131f))
                .font_family("Menlo")
                .text_size(px(12.))
                .line_height(px(17.))
                .child(text),
        );
        if let Some(answer) = self.data.answered.get(&ask.id) {
            return body.child(self.label(format!("Answered: {answer}. Waiting for the session to take it.")));
        }
        if !offers.allow {
            body = body.child(self.label(if ask.partial {
                "This request is longer than can be shown here, so it cannot be allowed here. Answer it in the terminal, where all of it shows."
            } else {
                "This session's request came without its full text, so it cannot be allowed here. Answer it in the terminal."
            }));
        }
        if offers.always {
            body = body.child(self.label(format!("Always allow would add: {}", ask.rules.join("; "))));
        }
        let answer = |word: &'static str| Action::Answer(member.clone(), ask.id.clone(), word);
        let mut row = div().relative().flex().flex_wrap().gap(px(12.));
        if offers.allow {
            row = row.child(self.button("signal-allow", "Allow", answer("allow"), cx));
        }
        if offers.always {
            row = row.child(self.button("signal-always", "Always allow", answer("always"), cx));
        }
        if offers.deny {
            row = row.child(self.button("signal-deny", "Deny", answer("deny"), cx));
        }
        body.child(row.child(self.button("signal-answer-terminal", "Answer in terminal", answer("terminal"), cx)))
            .child(self.label("Allowing approves exactly what is shown above."))
    }

    pub(super) fn signal_detail(&self, s: &Signal, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().font_family("Georgia").text_size(px(20.)).text_color(color("gold")).child(s.title.clone()))
            .child(self.label(format!("{} · {}", self.name(&s.character), basename(&s.project))));
        // A submission for review is shown from its own record: the notice's words are its sender's.
        let review = s.notice.as_ref().filter(|n| n.review().is_some()).map(|n| (n, self.data.reviews.get(&n.id)));
        body = match &review {
            Some((n, Some(Ok(what)))) => body
                .child(TextView::markdown(SharedString::from(format!("signal-review-{}", s.id)), what.clone()))
                .child(self.label("Approving applies exactly what is shown here. Nothing else decides it."))
                .child(
                    div()
                        .relative()
                        .flex()
                        .gap(px(12.))
                        .child(self.button("signal-approve", "Approve", Action::Review((*n).clone(), true), cx))
                        .child(self.button("signal-reject", "Reject", Action::Review((*n).clone(), false), cx)),
                ),
            // What cannot be shown cannot be approved; rejecting it removes it from what waits.
            Some((n, Some(Err(why)))) => {
                body.child(self.label(why.clone())).child(self.button("signal-reject", "Reject", Action::Review((*n).clone(), false), cx))
            }
            Some((_, None)) => body.child(self.label("Loading…")),
            None => match self.request_of(s) {
                Some(ask) => self.request_detail(body, s, &ask, cx),
                None => body.child(TextView::markdown(SharedString::from(format!("signal-body-{}", s.id)), s.body.clone())),
            },
        };
        if let Some(m) = &s.member {
            body = body
                .child(self.label(format!("{} · {}", if m.name.is_empty() { basename(&m.worktree) } else { &m.name }, m.terminal)))
                .children(crate::ui::harness_badge(&m.agent))
                .child(self.button("signal-terminal", "Open originating terminal", Action::Chat(m.clone(), true), cx))
                .child(self.button("signal-chat", "Open chat", Action::Chat(m.clone(), false), cx))
                .child(self.button("signal-locate", "Locate", Action::Locate(m.clone()), cx));
        } else if let Some(n) = &s.notice {
            body = body.child(self.label("This session has ended.")).child(self.button(
                "signal-archive",
                "Find saved conversation",
                Action::Notice(n.clone()),
                cx,
            ));
        }
        if let Some(n) = &s.notice {
            if !n.url.is_empty() {
                body = body.child(self.button("signal-link", "Open linked report", Action::Link(n.url.clone()), cx));
            }
            // A review is cleared by deciding it.
            if review.is_none() {
                body = body.child(self.button("signal-dismiss", "Clear signal", Action::Dismiss(n.id.clone()), cx));
            }
        }
        if s.kind == "attention" && review.is_none() {
            body = body.child(self.label("Opening this view approves nothing: only Allow does."));
        }
        self.card().child(body).into_any_element()
    }
}
