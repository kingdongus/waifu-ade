//! The Dispatch Hall page: the signals that need the user, by kind and project, and one signal in detail.
use super::{Action, Data, MenuView};
use crate::rpg::{Skin, Surface, color};
use companion_hub::world::{Member, basename};
use companion_state::inbox::{Notice, age};
use companion_state::types::AskRecord;
use gpui::{AnyElement, Context, SharedString, Stateful, Window, div, prelude::*, px};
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
    /// When it was sent or last changed (ms since 1970), where that is known: a notice, a request.
    pub(super) at: Option<u64>,
}

/// The side of a signal row's portrait.
const ROW_FACE: f32 = 48.;
/// The width of the detail beside the list.
const DETAIL_W: f32 = 340.;

/// Where a signal comes from, as one line: the project, and its clearing when that is not the
/// project's own folder. `name` is the clearing's display name ("" = its folder's).
pub(super) fn place(project: &str, worktree: &str, name: &str) -> String {
    let project_name = basename(project);
    if project_name.is_empty() {
        return if !name.is_empty() { name.to_string() } else { basename(worktree).to_string() };
    }
    if worktree.is_empty() || worktree.trim_end_matches('/') == project.trim_end_matches('/') {
        return project_name.to_string();
    }
    format!("{project_name} / {}", if name.is_empty() { basename(worktree) } else { name })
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
            kind: "queue",
            member: Some(m.clone()),
            notice: None,
            project: m.project.clone(),
            character: m.character.clone(),
            at: None,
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
            kind: if n.queued() { "queue" } else { "log" },
            member: live,
            notice: Some(n.clone()),
            project: n.project.clone(),
            character: n.character.clone(),
            at: Some(n.updated),
        });
    }
    for row in &mut rows {
        if let Some(m) = &row.member
            && row.notice.is_none()
            && let Some(ask) = data.requests.get(&m.terminal).filter(|a| a.spawn == m.spawn)
        {
            row.id = format!("request:{}:{}", m.key(), ask.id);
            row.at = Some(ask.ts);
            row.title =
                if ask.questions.is_some() { "Question from harness".into() } else { format!("Approval requested · {}", ask.tool) };
            row.body = format!("{}\n\n{}", ask.summary, ask.detail.as_deref().unwrap_or(""));
        }
    }
    rows
}

impl MenuView {
    pub(super) fn signal_rows(&self) -> Vec<Signal> {
        let rows: Vec<Signal> = self.signals.iter().filter(|s| s.kind == self.section).cloned().collect();
        rows.into_iter()
            .filter(|s| {
                (self.project.is_empty() || s.project == self.project)
                    && self.matches(&format!("{} {} {} {}", s.title, s.body, s.project, self.name(&s.character)))
            })
            .collect()
    }

    pub(super) fn dispatch(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.signal_rows();
        let selected = self.selected.as_ref().and_then(|id| rows.iter().find(|s| &s.id == id));
        // Reports are cleared together: every one the Log lists, as it lists them. One that hides
        // behind a filter, or changes after this, stays.
        let clearable: Vec<(String, u64)> = if self.section == "log" {
            rows.iter().filter_map(|s| s.notice.as_ref()).map(|n| (n.id.clone(), n.updated)).collect()
        } else {
            vec![]
        };
        let mut root = div().flex().flex_col().gap(px(crate::tokens::space::M)).child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(crate::tokens::space::M))
                .child(
                    div()
                        .font_family(crate::tokens::HEADING_FONT)
                        .text_size(px(crate::tokens::text::PANEL))
                        .text_color(color("gold"))
                        .child(format!("{} · {}", if self.section == "log" { "Log" } else { "Review queue" }, rows.len())),
                )
                .children((!clearable.is_empty()).then(|| {
                    let mark = crate::probe::mark("signals-clear-all");
                    self.skin
                        .control(
                            "signals-clear-all",
                            format!("Clear all {} reports", clearable.len()),
                            Skin::Completion(self.page.theme(), Surface::Control),
                            cx.listener(move |v, _, _, cx| {
                                cx.emit(Action::DismissSeen(clearable.clone()));
                                v.selected = None;
                                cx.emit(Action::Highlight(None));
                            }),
                        )
                        .flex_none()
                        .px(px(12.))
                        .py(px(6.))
                        .child(div().relative().text_color(color("gold")).child("Clear all"))
                        .children(mark)
                })),
        );
        if rows.is_empty() {
            return root
                .child(self.empty(
                    "All quiet here",
                    // A list that a project or a search empties is not an empty list.
                    if self.signals.iter().any(|s| s.kind == self.section) {
                        "Nothing here matches the chosen project and search. Choose All projects or clear the search to see the rest."
                    } else if self.section == "log" {
                        "No reports to read. What needs a decision or an answer is in the Review queue."
                    } else {
                        "Nothing waits for you. Reports that need no action are in the Log."
                    },
                ))
                .into_any_element();
        }
        let narrow = self.width < 1000.;
        // One line for each signal: who, where, and what it is about. What to do with it is in the detail.
        // In the wide layout the list scrolls itself, with one child per signal, so that the keyboard's row can
        // be scrolled to.
        let mut list = div()
            .id("dispatch-list-scroll")
            .min_w_0()
            .flex_1()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .when(!narrow, |d| d.min_h_0().overflow_y_scroll().track_scroll(&self.scroll));
        let repo = crate::ui::repo();
        let now = crate::chat::now_ms();
        // An age moves on with nothing else changing: the list is drawn again twice a minute while it shows one.
        if self.age_tick.is_none() && rows.iter().any(|s| s.at.is_some()) {
            self.age_tick = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(std::time::Duration::from_secs(30)).await;
                let _ = this.update(cx, |v, cx| {
                    v.age_tick = None;
                    cx.notify();
                });
            }));
        }
        for s in &rows {
            let id = s.id.clone();
            let chosen = self.selected.as_ref() == Some(&s.id);
            let face = s.member.as_ref().map_or("idle", |m| crate::party_cards::status(m).1);
            let plate = self.roster.characters.get(&s.character).map_or(color("gold"), |c| crate::ui::parse_hex(&c.plate));
            let (worktree, name) = match (&s.member, &s.notice) {
                (Some(m), _) => (m.worktree.as_str(), m.name.as_str()),
                (None, Some(n)) => (n.worktree.as_str(), ""),
                (None, None) => ("", ""),
            };
            let uber = s.member.as_ref().is_some_and(|m| self.data.settings.uber.contains(&m.key()));
            let (row_name, clicked) = (self.name(&s.character), s.member.clone());
            let fallback = row_name.clone();
            let mark = crate::probe::mark(&format!("signal-{}", s.character));
            let row_id = format!("signal-{id}");
            self.nav.row("list");
            if chosen {
                self.nav.home("list", &row_id);
            }
            let control = self.skin.control(
                row_id.clone(),
                format!("{row_name}: {}{}", s.title, if uber { ". Ubermode on" } else { "" }),
                Skin::Completion(self.page.theme(), if chosen { Surface::Selected } else { Surface::Card }),
                cx.listener(move |v, _, w, cx| {
                    // From the keyboard, the keyboard goes on to the signal's confirming button; from a
                    // click, to what opens beside the Hall.
                    let keyboard = w.last_input_was_keyboard();
                    v.selected = Some(id.clone());
                    v.details_scroll.set_offset(Default::default());
                    if keyboard {
                        v.nav.want(&["detail"]);
                    }
                    cx.emit(Action::Highlight(clicked.clone()));
                    cx.emit(Action::Select(clicked.clone(), !keyboard));
                    cx.notify();
                }),
            );
            let row = self
                .nav
                .attach("list", &row_id, control, cx)
                .children(mark)
                .w_full()
                .min_w_0()
                .px(px(10.))
                .py(px(6.))
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::M))
                .child(
                    div().relative().flex_none().size(px(ROW_FACE)).overflow_hidden().child(
                        gpui::img(crate::ui::portrait_path(&repo, &s.character, face, true))
                            .size(px(ROW_FACE))
                            // A character without this portrait still has a name.
                            .with_fallback(move || {
                                div()
                                    .size_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_size(px(crate::tokens::text::CAPTION))
                                    .child(fallback.clone())
                                    .into_any_element()
                            }),
                    ),
                )
                .child(
                    div()
                        .relative()
                        .flex_none()
                        // A third of the row, so that the topic keeps the larger part in a small window.
                        .w(gpui::relative(0.34))
                        .max_w(px(220.))
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::XS))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(crate::tokens::space::S))
                                .child(div().min_w_0().truncate().text_color(plate).child(row_name))
                                // Something this waifu said has not been read yet.
                                .children(s.member.as_ref().is_some_and(|m| m.news).then(|| {
                                    div()
                                        .id(SharedString::from(format!("signal-unread-{}", s.id)))
                                        .flex_none()
                                        .text_color(crate::ui::hex(0x69cf9a))
                                        .text_size(px(crate::tokens::text::BODY))
                                        .aria_label("New reply")
                                        .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("New reply").build(w, cx))
                                        .child("●")
                                }))
                                .children(uber.then(|| {
                                    div()
                                        .flex_none()
                                        .px(px(5.))
                                        .bg(crate::ui::hex(0x3f1d2d))
                                        .border_1()
                                        .border_color(crate::ui::hex(0xe8767d))
                                        .text_color(crate::ui::hex(0xf0dfc2))
                                        .text_size(px(crate::tokens::text::CAPTION))
                                        .line_height(px(13.))
                                        .child("UBER")
                                })),
                        )
                        .child(self.label(place(&s.project, worktree, name)).truncate()),
                )
                .child(div().relative().flex_1().min_w_0().truncate().text_size(px(crate::tokens::text::EMPHASIS)).child(s.title.clone()))
                // Every row keeps the column, so that topics end at one edge; a live session has no age to show.
                .child(
                    self.label(s.at.filter(|at| *at > 0).map_or_else(String::new, |at| age(now, at)))
                        .relative()
                        .flex_none()
                        .min_w(px(34.))
                        .whitespace_nowrap()
                        .text_right(),
                );
            // A report, a pull request or a quest's result is cleared from its row. A blocker or a question is
            // cleared in its detail, where it can be read first; a request goes when it is answered and a
            // review when it is decided. Every row keeps the slot, so that ages and topics end at one edge.
            let clear = s.notice.as_ref().filter(|n| n.kind != "needs-you").map(|n| {
                let (id, updated) = (n.id.clone(), n.updated);
                let act = std::rc::Rc::new(cx.listener(move |v: &mut Self, _: &(), _, cx| {
                    if v.selected.as_deref() == Some(&format!("notice:{id}")) {
                        v.selected = None;
                    }
                    // The row goes from under the pointer, so nothing else would end its highlight.
                    cx.emit(Action::Highlight(None));
                    cx.emit(Action::DismissSeen(vec![(id.clone(), updated)]));
                }));
                let (click, key, a11y) = (act.clone(), act.clone(), act);
                let clear_id = format!("signal-clear-{}", n.id);
                let el = div()
                    .id(SharedString::from(clear_id.clone()))
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(color("textSecondary"))
                    .cursor_pointer()
                    .role(gpui::Role::Button)
                    .aria_label(format!("Clear this notice: {}", n.title))
                    .focus_visible(|d| d.text_color(color("gold")).bg(gpui::rgba(0xf0dfc226)))
                    .hover(|d| d.text_color(color("gold")).bg(gpui::rgba(0xf0dfc214)))
                    .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Clear").build(w, cx))
                    .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |ev, w, cx| {
                        cx.stop_propagation();
                        if !ev.is_keyboard() {
                            click(&(), w, cx);
                        }
                    })
                    .on_key_down(move |e, w, cx| {
                        if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                            cx.stop_propagation();
                            key(&(), w, cx);
                        }
                    })
                    .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| a11y(&(), w, cx))
                    .child("✕")
                    .children(crate::probe::mark(&clear_id));
                self.nav.attach("list", &clear_id, el, cx)
            });
            let row = row.child(div().relative().flex_none().size(px(26.)).children(clear));
            // The frame and embers a waifu in Ubermode has on its party card, around its row.
            let effect_id = format!("signal-row-{}", s.id);
            let motion = crate::card_effects::state(&effect_id, cx);
            let row = row.child(crate::card_effects::row_layer(effect_id, motion, uber));
            let hovered_member = s.member.clone();
            list = list.child(row.on_hover(cx.listener(move |_, hovered, _, cx| {
                cx.emit(Action::Highlight(if *hovered { hovered_member.clone() } else { None }));
                // The row's own edge follows the pointer.
                cx.notify();
            })));
            if narrow && chosen {
                list = list.child(self.signal_detail(s, cx));
            }
        }
        // The scrollbar comes after the rows, so that the n-th child is the n-th signal.
        let list = if narrow { list } else { list.vertical_scrollbar(&self.scroll) };
        let mut content = div().flex().gap(px(crate::tokens::space::L)).when(!narrow, |d| d.flex_1().min_h_0()).child(list);
        if !narrow {
            content = content.child(
                div()
                    .id("dispatch-detail-scroll")
                    .w(px(DETAIL_W))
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

    /// A control of the open signal, in the current row of the arrow keys' detail column.
    fn in_detail(&self, id: &str, el: Stateful<gpui::Div>, cx: &Context<Self>) -> Stateful<gpui::Div> {
        self.nav.attach("detail", id, el, cx)
    }

    /// A decision made from the keyboard (an answer, an approval, a cleared report) opens the next signal,
    /// with the keyboard on its confirming button. A click leaves the list as it is.
    pub(super) fn after_decision(&mut self, action: &Action, w: &Window, cx: &mut Context<Self>) {
        let decides = matches!(action, Action::Answer(_, _, word) if *word != "terminal")
            || matches!(action, Action::Review(..) | Action::Dismiss(_));
        if self.page != super::Page::Dispatch || !decides || !w.last_input_was_keyboard() {
            return;
        }
        let rows = self.signal_rows();
        let Some(at) = self.selected.as_ref().and_then(|id| rows.iter().position(|s| &s.id == id)) else { return };
        // The one after it, else the one before: never one already answered and waiting to go.
        let open = |s: &&Signal| !self.request_of(s).is_some_and(|a| self.data.answered.contains_key(&a.id));
        let next = rows[at + 1..].iter().find(open).or_else(|| rows[..at].iter().rev().find(open)).cloned();
        self.advanced_at = Some(std::time::Instant::now());
        self.details_scroll.set_offset(Default::default());
        let member = next.as_ref().and_then(|s| s.member.clone());
        match &next {
            Some(s) => {
                self.selected = Some(s.id.clone());
                self.nav.want(&["detail"]);
            }
            None => {
                self.selected = None;
                self.nav.want(&["list", "rail"]);
            }
        }
        cx.emit(Action::Highlight(member.clone()));
        cx.emit(Action::Select(member, false));
        cx.notify();
    }

    /// The permission request a signal stands for, when it is one that can be answered here.
    pub(super) fn request_of(&self, s: &Signal) -> Option<&AskRecord> {
        let m = s.member.as_ref().filter(|_| s.notice.is_none())?;
        self.data.requests.get(&m.terminal).filter(|a| a.spawn == m.spawn && s.id.ends_with(&a.id) && a.is_permission())
    }

    /// A permission request in full, as its harness sent it, and the answers that may be given
    /// to it here. The text is shown as it is, never as markup: its author is the agent.
    fn request_detail(&self, mut body: gpui::Div, s: &Signal, ask: &AskRecord, cx: &mut Context<Self>) -> gpui::Div {
        let Some(member) = s.member.clone() else { return body };
        let offers = ask.offers();
        let text = ask.request.clone().unwrap_or_else(|| format!("{}\n\n{}", ask.summary, ask.detail.as_deref().unwrap_or("")));
        body = body.child(
            div()
                .id(SharedString::from(format!("signal-request-{}", ask.id)))
                .relative()
                .max_h(px(320.))
                .overflow_y_scroll()
                .p(px(10.))
                .bg(crate::ui::hex(0x15131f))
                .font_family(crate::tokens::MONO)
                .text_size(px(crate::tokens::text::BODY))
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
        let mut row = div().relative().flex().flex_wrap().gap(px(crate::tokens::space::M));
        // Allow is what Enter confirms; without it, answering in the terminal, never Deny.
        self.nav.row("detail");
        self.nav.home("detail", if offers.allow { "signal-allow" } else { "signal-answer-terminal" });
        if offers.allow {
            row = row.child(self.in_detail("signal-allow", self.button("signal-allow", "Allow", answer("allow"), cx), cx));
        }
        if offers.always {
            row = row.child(self.in_detail("signal-always", self.button("signal-always", "Always allow", answer("always"), cx), cx));
        }
        if offers.deny {
            row = row.child(self.in_detail("signal-deny", self.button("signal-deny", "Deny", answer("deny"), cx), cx));
        }
        let terminal = self.button("signal-answer-terminal", "Answer in terminal", answer("terminal"), cx);
        body.child(row.child(self.in_detail("signal-answer-terminal", terminal, cx)))
            .child(self.label("Allowing approves exactly what is shown above."))
    }

    pub(super) fn signal_detail(&self, s: &Signal, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .child(
                div()
                    .font_family(crate::tokens::HEADING_FONT)
                    .text_size(px(crate::tokens::text::PANEL))
                    .text_color(color("gold"))
                    .child(s.title.clone()),
            )
            .child(self.label(format!("{} · {}", self.name(&s.character), {
                let (worktree, name) = match (&s.member, &s.notice) {
                    (Some(m), _) => (m.worktree.as_str(), m.name.as_str()),
                    (None, Some(n)) => (n.worktree.as_str(), ""),
                    (None, None) => ("", ""),
                };
                place(&s.project, worktree, name)
            })));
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
                        .gap(px(crate::tokens::space::M))
                        .child({
                            self.nav.row("detail");
                            self.nav.home("detail", "signal-approve");
                            self.in_detail(
                                "signal-approve",
                                self.button("signal-approve", "Approve", Action::Review((*n).clone(), true), cx),
                                cx,
                            )
                        })
                        .child(self.in_detail(
                            "signal-reject",
                            self.button("signal-reject", "Reject", Action::Review((*n).clone(), false), cx),
                            cx,
                        )),
                ),
            // What cannot be shown cannot be approved; rejecting it removes it from what waits.
            Some((n, Some(Err(why)))) => {
                // Nothing is shown to decide on, so the keyboard waits on something harmless, never on Reject.
                self.nav.home("detail", if s.member.is_some() { "signal-chat" } else { "signal-archive" });
                self.nav.row("detail");
                let reject = self.button("signal-reject", "Reject", Action::Review((*n).clone(), false), cx);
                body.child(self.label(why.clone())).child(self.in_detail("signal-reject", reject, cx))
            }
            Some((_, None)) => body.child(self.label("Loading…")),
            None => match self.request_of(s) {
                Some(ask) => self.request_detail(body, s, ask, cx),
                None => body.child(TextView::markdown(SharedString::from(format!("signal-body-{}", s.id)), s.body.clone())),
            },
        };
        // What can be done about a signal's source, as one row of icons: each says what it is when pointed
        // at. The request or report above keeps the room that a column of labelled buttons took.
        let mut actions = div().relative().flex().flex_wrap().items_center().gap(px(crate::tokens::space::S));
        self.nav.row("detail");
        let nav = |id: &str, b: Stateful<gpui::Div>| self.in_detail(id, b, cx);
        if let Some(m) = &s.member {
            body = body.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(self.label(format!("Terminal {}", m.terminal)))
                    .children(crate::ui::harness_badge(&m.agent)),
            );
            let go = Skin::Completion(self.page.theme(), Surface::Control);
            actions = actions
                .child(nav(
                    "signal-chat",
                    self.icon_button("signal-chat", crate::ui::ActionIcon::Chat, "Open chat", go, Action::Chat(m.clone(), false), cx),
                ))
                .child(nav(
                    "signal-terminal",
                    self.icon_button(
                        "signal-terminal",
                        crate::ui::ActionIcon::Terminal,
                        "Open terminal",
                        go,
                        Action::Chat(m.clone(), true),
                        cx,
                    ),
                ))
                .child(nav(
                    "signal-locate",
                    self.icon_button(
                        "signal-locate",
                        crate::ui::ActionIcon::Locate,
                        "Locate on its island",
                        go,
                        Action::Locate(m.clone()),
                        cx,
                    ),
                ));
        } else if let Some(n) = &s.notice {
            body = body.child(self.label("This session has ended."));
            actions = actions.child(nav(
                "signal-archive",
                self.icon_button(
                    "signal-archive",
                    crate::ui::ActionIcon::Search,
                    "Find saved conversation",
                    Skin::Completion(self.page.theme(), Surface::Control),
                    Action::Notice(n.clone()),
                    cx,
                ),
            ));
        }
        if let Some(n) = &s.notice {
            let go = Skin::Completion(self.page.theme(), Surface::Control);
            if !n.url.is_empty() {
                actions = actions.child(nav(
                    "signal-link",
                    self.icon_button("signal-link", crate::ui::ActionIcon::Link, "Open linked report", go, Action::Link(n.url.clone()), cx),
                ));
            }
            // A review is cleared by deciding it.
            // A report has nothing to decide: clearing it is what Enter confirms.
            if review.is_none() {
                if self.request_of(s).is_none() {
                    self.nav.home("detail", "signal-dismiss");
                }
                actions = actions.child(nav(
                    "signal-dismiss",
                    self.icon_button("signal-dismiss", crate::ui::ActionIcon::Clear, "Clear signal", go, Action::Dismiss(n.id.clone()), cx),
                ));
            }
        }
        body = body.child(actions);
        // Dismissing ends the session: it keeps its words and a place of its own, away from the ✕ that only
        // clears a signal. While it runs the button stays, in the same place and size, and does nothing.
        if let Some(m) = s.member.as_ref().filter(|m| !m.terminal.contains('/')) {
            let busy = self.data.busy.contains(&format!("dismiss:{}", m.key()));
            // A locked waifu cannot be dismissed: the button stays, greyed, and says so.
            let locked = self.data.locked.contains(&m.terminal);
            let (dismiss, name) = (m.clone(), self.name(&m.character));
            let mark = crate::probe::mark("signal-dismiss-waifu");
            self.nav.row("detail");
            let control = self.skin.control(
                "signal-dismiss-waifu",
                format!("Dismiss {name}"),
                if busy || locked { Skin::DisabledButton } else { Skin::Completion(self.page.theme(), Surface::Control) },
                cx.listener(move |v, _, w, cx| {
                    if locked {
                        return;
                    }
                    v.focus.focus(w, cx);
                    cx.emit(Action::DismissMember(dismiss.clone()));
                }),
            );
            body = body.child(
                self.nav
                    .attach("detail", "signal-dismiss-waifu", control, cx)
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .relative()
                            .when(busy || locked, |d| d.opacity(0.5))
                            .child(crate::ui::action_icon(crate::ui::ActionIcon::Dismiss)),
                    )
                    .child(div().relative().text_color(color("textSecondary")).when(locked, |d| d.opacity(0.5)).child(if busy {
                        format!("Dismissing {name}…")
                    } else if locked {
                        format!("{name} is locked")
                    } else {
                        format!("Dismiss {name}")
                    }))
                    .children(mark),
            );
        }
        if self.request_of(s).is_some() {
            body = body.child(self.label("Opening this view approves nothing: only Allow does."));
        }
        self.card().child(body).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::place;

    #[test]
    fn a_signal_names_its_project_and_its_clearing() {
        assert_eq!(place("/code/shop", "/code/shop", ""), "shop");
        assert_eq!(place("/code/shop", "/code/shop/", "main"), "shop", "the project's own folder needs no second name");
        assert_eq!(place("/code/shop", "", ""), "shop");
        assert_eq!(place("", "/trees/shop/quest-fix-1a2b", ""), "quest-fix-1a2b", "no project known: no empty name before a separator");
        assert_eq!(place("", "", ""), "");
        assert_eq!(place("/code/shop", "/trees/shop/quest-fix-1a2b", ""), "shop / quest-fix-1a2b");
        assert_eq!(place("/code/shop", "/trees/shop/quest-fix-1a2b", "Fix search"), "shop / Fix search");
    }
}
