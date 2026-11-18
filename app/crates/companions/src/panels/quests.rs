//! Quests as Main keeps and shows them: the board and journal data, a quest in detail, editing one, and the reward that flies to the Hall.
use super::{button, js_len, name_or_id, primary_button, text_box};
use crate::ui::{hex, parse_hex};
use crate::{DIM, EDGE, Main, helpers};
use companion_hub::panels::{self as pure, Completion, QuestLite, completions, quest_state_label};
use companion_hub::world::Member;
use companion_state::observe::{ChildRow, ObservedQuest, WorkspaceRow};
use companion_state::types::Estimate;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, Hsla, SharedString, Window, div, img, px};
use gpui_component::input::TextareaState;
use gpui_component::select::Select;
use serde_json::Value;
use std::rc::Rc;

/// The estimate's level when the board recorded one; the 1..=5 rule is `companion_hub::panels::estimate`'s.
pub(crate) fn estimate_level(e: Option<&Estimate>) -> Option<u8> {
    match e {
        Some(Estimate::Level(n)) => pure::estimate(Some(*n)).map(|_| *n),
        _ => None,
    }
}

pub(super) fn lite(q: &ObservedQuest) -> QuestLite {
    QuestLite {
        state: q.state.clone(),
        project: q.project.clone(),
        attempt_character: q.attempt.as_ref().map(|a| a.character.clone()),
        effort: estimate_level(q.effort.as_ref()),
        impact: estimate_level(q.impact.as_ref()),
    }
}

impl Main {
    /// The quests as the Hub shows them, computed by `rebuild_quests` when their sources change.
    pub(crate) fn quests(&self) -> Rc<Vec<ObservedQuest>> {
        self.quest_watch.quests()
    }

    /// The observer's snapshot, else the board file with the last attempt folded in and the field's sessions.
    pub(crate) fn rebuild_quests(&mut self) {
        let quests = self.compute_quests();
        self.quest_watch.read(quests);
    }

    /// The coins and skulls of finished quests on their way to the leaderboard, over everything (they cross
    /// from the field to the bar), and the button's glow as they land. Drawn in the page's pixels, which
    /// are the Hub's: the Hub starts at the page's top left.
    pub(crate) fn reward_flight(&self, cx: &mut Context<Self>) -> AnyElement {
        let (frame, target) = {
            let hub = self.hub.read(cx);
            (hub.reward_frame(), hub.reward_target())
        };
        let mut layer = div().absolute().left(px(0.)).top(px(0.)).size_full();
        if frame.glow > 0.0
            && let Some(companion_hub::world::Pt { x, y }) = target
        {
            for (r, a) in [(34.0, 0.10), (26.0, 0.16), (19.0, 0.24)] {
                layer = layer.child(
                    div()
                        .absolute()
                        .left(px((x - r) as f32))
                        .top(px((y - r) as f32))
                        .size(px((2.0 * r) as f32))
                        .rounded_full()
                        .bg(Hsla { a: (a * frame.glow) as f32, ..parse_hex("#f0bc54").into() }),
                );
            }
        }
        for t in &frame.tokens {
            let (file, w, h) = match t.token {
                companion_hub::rewards::Token::Coin => ("coin.png", 30.0, 15.0),
                companion_hub::rewards::Token::Skull => ("skull.png", 25.0, 17.5),
            };
            layer = layer.child(
                img(self.repo.join("app/assets/rewards").join(file))
                    .absolute()
                    .left(px((t.x - w / 2.0) as f32))
                    .top(px((t.y - h / 2.0) as f32))
                    .w(px(w as f32))
                    .h(px(h as f32))
                    .opacity(t.opacity as f32),
            );
        }
        layer.into_any_element()
    }

    pub(super) fn compute_quests(&self) -> Vec<ObservedQuest> {
        if let Some(q) = self.snapshot.as_ref().and_then(|s| s.quests.as_ref()) {
            return q.quests.clone();
        }
        let members = &self.hub_members;
        self.board
            .as_ref()
            .map(|b| {
                b.quests
                    .iter()
                    .filter(|q| q.dismissed != Some(true))
                    .map(|q| {
                        let attempt = q.attempts.last().cloned();
                        let session = attempt
                            .as_ref()
                            .and_then(|a| a.terminal.as_ref().map(|t| (t, &a.spawn)))
                            .and_then(|(t, s)| members.iter().find(|m| &m.terminal == t && &m.spawn == s));
                        ObservedQuest {
                            id: q.id.clone(),
                            revision: q.revision,
                            title: q.title.clone(),
                            summary: q.summary.clone(),
                            details: q.details.clone(),
                            project: q.project.clone(),
                            agent: q.agent.clone(),
                            author: q.author.clone(),
                            state: q.state.clone(),
                            ts: q.ts,
                            updated: q.updated,
                            effort: Some(q.effort.clone()),
                            impact: Some(q.impact.clone()),
                            reason: q.reason.clone(),
                            attempt,
                            can_jump: session.is_some(),
                            needs_you: session.is_some_and(|m| m.state.as_deref() == Some("blocked")),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    pub(super) fn completions_groups(&self) -> Vec<Completion> {
        if let Some(c) = self.snapshot.as_ref().and_then(|s| s.quests.as_ref()).map(|q| &q.completed) {
            let groups: Vec<Completion> = c
                .iter()
                .map(|g| Completion {
                    character: g.character.clone(),
                    project: g.project.clone(),
                    count: g.count,
                    effort: g.effort,
                    impact: g.impact,
                })
                .collect();
            return groups;
        }
        let quests: Vec<QuestLite> = self.quests().iter().map(lite).collect();
        completions(&quests)
    }

    pub(crate) fn child_row(&self, m: &Member) -> Option<&ChildRow> {
        self.snapshot
            .as_ref()
            .and_then(|s| s.children.as_ref())
            .and_then(|rows| rows.iter().find(|r| r.terminal == m.terminal && r.spawn == m.spawn))
    }

    pub(super) fn workspace_row(&self, worktree: &str) -> Option<&WorkspaceRow> {
        self.snapshot.as_ref().and_then(|s| s.workspaces.as_ref()).and_then(|rows| rows.iter().find(|r| r.worktree == worktree))
    }

    /// The two estimate icons with their values.
    pub(super) fn estimates(&self, q: &ObservedQuest, detail: bool) -> Div {
        let one = |kind: &str, e: Option<&Estimate>| {
            let level = estimate_level(e);
            let label = if kind == "impact" { "Impact" } else { "Effort" };
            let value = level.map_or("unknown".to_string(), |n| n.to_string());
            let color = if level.is_none() {
                0x9999a8
            } else if kind == "impact" {
                0xf0bc54
            } else {
                0xf0dcd5
            };
            let (iw, ih, ts, vs) = if detail { (48., 60., 14., 16.) } else { (32., 40., 11., 12.) };
            div()
                .flex_none()
                .flex()
                .gap(px(crate::tokens::space::XS))
                .items_center()
                .child(img(self.repo.join(format!("app/assets/icons/quest-{kind}-{value}.png"))).w(px(iw)).h(px(ih)))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::XS))
                        .child(div().text_size(px(ts)).text_color(hex(0xc6c6da)).child(label))
                        .child(
                            div().text_size(px(vs)).text_color(hex(color)).child(level.map_or("Unknown".to_string(), |n| format!("{n}/5"))),
                        ),
                )
        };
        div()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap(px(if detail { crate::tokens::space::L } else { crate::tokens::space::S }))
            .child(one("impact", q.impact.as_ref()))
            .child(one("effort", q.effort.as_ref()))
    }

    // The Hall uses the same recorded completion groups as the original leaderboard.
    pub(super) fn leaderboard_panel(&mut self, width: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let data = crate::hall::HallData {
            groups: self.completions_groups(),
            quests: self.quests(),
            live: self.hub_members.clone(),
            ready: self.snapshot.as_ref().is_some_and(|s| s.quests.is_some()) || self.board.is_some() || !self.board_poll.running(),
            warnings: [self.board_error.clone(), self.observe_error.clone()].into_iter().flatten().collect(),
        };
        self.hall.update(cx, |v, cx| v.set_data(data, width as f32, window, cx));
        self.hall.clone().cached(gpui::StyleRefinement::default().size_full()).into_any_element()
    }

    pub(super) fn quests_panel(&mut self, list_w: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let quests = self.quests();
        let mut warnings: Vec<String> = [self.board_error.clone(), self.observe_error.clone()].into_iter().flatten().collect();
        if let Some(w) = self.snapshot.as_ref().and_then(|s| s.quests.as_ref()).and_then(|q| q.warning.clone()) {
            warnings.push(w);
        }
        let spent = self.machine.read(cx).quest_spends();
        self.journal.update(cx, |v, cx| {
            v.set_spent(spent, cx);
            v.set_data(quests, list_w as f32, warnings, window, cx);
        });
        self.journal.clone().cached(gpui::StyleRefinement::default().size_full()).into_any_element()
    }

    /// The quest in full. The details scroll; the actions stay in a footer
    /// that is always in view: Dismiss on the left, away from the rest; Assign to and the primary action
    /// (Accept or Restart) on the right; Go to companion beside it while the session is live.
    pub(crate) fn quest_detail(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.sync_fields(window, cx);
        let Some(q) = self.quests().iter().find(|q| q.id == id).cloned() else {
            let lost = self.quest_edit.remove(id).is_some_and(|e| self.edit_changed(&e, cx));
            return div()
                .p(px(12.))
                .child(if lost {
                    "This quest was deleted meanwhile: your edit was not saved."
                } else {
                    "This quest was dismissed or is no longer available."
                })
                .into_any_element();
        };
        let character = q.attempt.as_ref().map(|a| a.character.clone()).unwrap_or_else(|| q.author.clone());
        let (_, plate) = self.name_of(&character);
        let key = format!("quest:{}", q.id);
        let busy = self.is_busy(&key);
        let startable = q.state == "open" || q.state == "failed";
        if let Some(edit) = self.quest_edit.get(&q.id).cloned() {
            if startable {
                return self.quest_editor(&q, edit, busy, cx);
            }
            // Accepted meanwhile: its text is the attempt's brief now, so the edit cannot be kept. Said only
            // when the form held a change (an untouched form, or the user's own accept, needs no word).
            let changed = self.edit_changed(&edit, cx);
            self.quest_edit.remove(&q.id);
            if changed {
                self.notices.insert(key.clone(), "The quest was accepted meanwhile, so it keeps its text: your edit was not saved.".into());
            }
        }

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .flex()
            .gap(px(crate::tokens::space::S))
            .items_start()
            .child(div().flex_1().min_w_0().text_size(px(crate::tokens::text::PANEL)).child(q.title.clone()));
        if startable && !busy {
            let quest = q.clone();
            title_row = title_row.child(
                button(format!("quest-edit-{}", q.id), "✎".into())
                    .px(px(8.))
                    .py(px(2.))
                    .tooltip(|window, cx| gpui_component::tooltip::Tooltip::new("Edit title and description").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.start_quest_edit(&quest, window, cx))),
            );
        }
        let mut body = div()
            .id(SharedString::from(format!("quest-scroll-{}", q.id)))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::L))
            .p(px(8.))
            .child(title_row);
        let mut head = div().w_full().flex().gap(px(crate::tokens::space::M)).items_center();
        if self.roster.characters.contains_key(&character) {
            head = head.child(div().flex_none().size(px(64.)).child(crate::ui::portrait(
                &self.repo,
                &character,
                if q.state == "active" { "working" } else { "idle" },
                64.,
                true,
            )));
        }
        let mut who = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .child(div().text_size(px(crate::tokens::text::SECTION)).text_color(plate).child(quest_state_label(&q.state, q.needs_you)))
            .child(div().child(format!("Posted by {}", name_or_id(&self.roster, &q.author))));
        if let Some(a) = &q.attempt {
            who = who.child(div().child(format!("Assigned to {}", name_or_id(&self.roster, &a.character))));
        }
        body = body.child(head.child(who)).child(self.estimates(&q, true)).child(div().child(format!("Project: {}", q.project))).child(
            gpui_component::text::TextView::markdown(SharedString::from(format!("quest-summary-{}", q.id)), q.summary.clone())
                .selectable(true),
        );
        if !q.details.is_empty() {
            body = body.child(
                gpui_component::text::TextView::markdown(SharedString::from(format!("quest-details-{}", q.id)), q.details.clone())
                    .selectable(true),
            );
        }
        if let Some(reason) = &q.reason {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .text_color(hex(if q.state == "failed" { crate::tokens::ERROR } else { 0xade076 }))
                            .child(if q.state == "completed" { "Outcome" } else { "Status details" }),
                    )
                    .child(
                        gpui_component::text::TextView::markdown(SharedString::from(format!("quest-outcome-{}", q.id)), reason.clone())
                            .selectable(true),
                    ),
            );
        }
        if let Some(a) = &q.attempt {
            body =
                body.child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(format!("Worktree: {}", a.worktree)));
        }

        let mut footer = div()
            .flex_none()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .pt(px(10.))
            .border_t_1()
            .border_color(hex(EDGE));
        if let Some(e) = self.notices.get(&key) {
            footer = footer.child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(crate::tokens::ERROR)).child(e.clone()));
        }
        let mut row = div().w_full().min_w_0().flex().flex_wrap().items_center().gap(px(crate::tokens::space::S));
        if busy {
            row = row.child(div().text_color(hex(DIM)).child("Working…"));
        } else {
            let (qid, rev) = (q.id.clone(), q.revision);
            row = row.child(button(format!("quest-dismiss-{}", q.id), "Dismiss".into()).text_color(hex(crate::tokens::ERROR)).on_click(
                cx.listener(move |this, _, _, cx| {
                    let close = qid.clone();
                    this.run_action(
                        format!("quest:{qid}"),
                        "companion-quest",
                        vec!["dismiss".into(), qid.clone(), rev.to_string()],
                        true,
                        move |this, result, cx| {
                            if result.is_ok() {
                                this.close(&format!("quest-{close}"), cx);
                                cx.notify();
                            }
                        },
                        cx,
                    );
                }),
            ));
            row = row.child(div().flex_1());
            if q.can_jump
                && let Some(terminal) = q.attempt.as_ref().and_then(|a| a.terminal.clone())
            {
                row = row.child(button(format!("quest-jump-{}", q.id), "Locate waifu".into()).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if let Some(m) = this.hub.read(cx).member_by_terminal(&terminal).cloned() {
                            this.open_member(m, window, cx);
                        }
                    },
                )));
            }
            if startable && let Some(select) = self.quest_assignee.get(&q.id) {
                row = row.child(div().flex_none().text_color(hex(DIM)).child("Assign to")).child(
                    div().w(px(180.)).flex_none().child(Select::new(select).id(SharedString::from(format!("quest-assignee-{}", q.id)))),
                );
                let (qid, rev, failed) = (q.id.clone(), q.revision, q.state == "failed");
                row = row.child(
                    primary_button(format!("quest-accept-{}", q.id), if failed { "Restart quest".into() } else { "Accept quest".into() })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let who = this
                                .quest_assignee
                                .get(&qid)
                                .and_then(|s| s.read(cx).selected_value().cloned())
                                .unwrap_or_else(|| "random".to_string());
                            let close = qid.clone();
                            this.run_action(
                                format!("quest:{qid}"),
                                "companion-quest",
                                vec!["accept".into(), qid.clone(), rev.to_string(), who],
                                true,
                                move |this, result, cx| {
                                    if result.is_ok() {
                                        this.close(&format!("quest-{close}"), cx);
                                        cx.notify();
                                    }
                                },
                                cx,
                            );
                        })),
                );
            }
        }
        footer = footer.child(row);
        div()
            .id("quest-detail")
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .text_color(hex(0xe0e0ee))
            .text_size(px(crate::tokens::text::EMPHASIS))
            .child(body)
            .child(footer)
            .into_any_element()
    }

    /// ✎ on an open or failed quest: its title, summary and details become fields, prefilled.
    pub(crate) fn start_quest_edit(&mut self, q: &ObservedQuest, window: &mut Window, cx: &mut Context<Self>) {
        let title = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 3).placeholder("Short title").submit_on_enter(true));
        let summary = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6).placeholder("Actionable summary"));
        let details = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 18).placeholder("Details (optional)"));
        title.update(cx, |s, cx| s.set_value(q.title.clone(), window, cx));
        summary.update(cx, |s, cx| s.set_value(q.summary.clone(), window, cx));
        details.update(cx, |s, cx| s.set_value(q.details.clone(), window, cx));
        // Enter in the one-line title saves, as in the other single-line fields; the others take new lines.
        let id = q.id.clone();
        cx.subscribe(&title, move |this, _, ev: &gpui_component::input::InputEvent, cx| {
            if let gpui_component::input::InputEvent::PressEnter { shift: false, secondary: false } = ev {
                this.save_quest_edit(&id, cx);
            }
        })
        .detach();
        title.update(cx, |s, cx| s.focus(window, cx));
        self.notices.remove(&format!("quest:{}", q.id));
        self.quest_edit.insert(
            q.id.clone(),
            crate::QuestEdit {
                id: q.id.clone(),
                revision: q.revision,
                conflict: false,
                against: None,
                original: [q.title.clone(), q.summary.clone(), q.details.clone()],
                title,
                summary,
                details,
            },
        );
        cx.notify();
    }

    /// `waifu quest edit QUEST REVISION --title … --summary … --details …` through the installed helper.
    /// After a refusal (changed meanwhile) the form stays, and the next Save is against the current
    /// revision: the user has been told it replaces that version.
    pub(crate) fn save_quest_edit(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(edit) = self.quest_edit.get(id).cloned() else { return };
        let revision = match (edit.conflict, edit.against) {
            (false, _) => edit.revision,
            (true, Some(r)) => r, // the version the user was told about, and no newer one
            (true, None) => return self.check_quest_revision(id, cx), // "Retry": which version is there now
        };
        let value = |e: &gpui::Entity<TextareaState>, cx: &Context<Self>| e.read(cx).value().to_string();
        let args = vec![
            "edit".to_string(),
            edit.id.clone(),
            revision.to_string(),
            "--title".into(),
            value(&edit.title, cx),
            "--summary".into(),
            value(&edit.summary, cx),
            "--details".into(),
            value(&edit.details, cx),
        ];
        let id = id.to_string();
        let key = format!("quest:{id}");
        self.run_action(
            key.clone(),
            "companion-quest",
            args,
            true,
            move |this, result, cx| {
                match result {
                    Ok(saved) => {
                        this.quest_edit.remove(&id);
                        this.apply_saved_quest(&saved); // shown at once, not after the next observer pass
                    }
                    Err(e) if e.contains("Quest changed") => {
                        if let Some(edit) = this.quest_edit.get_mut(&id) {
                            edit.revision = edit.against.unwrap_or(edit.revision);
                            edit.conflict = true;
                            edit.against = None;
                        }
                        this.notices.insert(key, "It was changed elsewhere since you began. Save again to replace that version with yours, or Cancel to keep it.".into());
                        this.check_quest_revision(&id, cx); // read the board now, not whenever the observer comes by
                    }
                    Err(_) => {} // the notice is set by run_action; the form keeps the text
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Whether the user changed the form since it opened.
    pub(super) fn edit_changed(&self, e: &crate::QuestEdit, cx: &Context<Self>) -> bool {
        let typed = |s: &gpui::Entity<TextareaState>| s.read(cx).value().trim().to_string();
        [typed(&e.title), typed(&e.summary), typed(&e.details)]
            != [e.original[0].trim().to_string(), e.original[1].trim().to_string(), e.original[2].trim().to_string()]
    }

    /// After a refused save: the quest's revision as the board has it now (`companion-quest list`), so "Save anyway"
    /// replaces exactly the version that is there. A quest that is gone ends the edit.
    pub(super) fn check_quest_revision(&mut self, id: &str, cx: &mut Context<Self>) {
        let (app_home, id) = (self.app_home.clone(), id.to_string());
        let task = cx.background_executor().spawn(async move { helpers::run_helper(&app_home, "companion-quest", &["list".to_string()]) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                let key = format!("quest:{id}");
                match result {
                    Ok(board) => {
                        let rev = board
                            .get("quests")
                            .and_then(Value::as_array)
                            .and_then(|qs| qs.iter().find(|q| q.get("id").and_then(Value::as_str) == Some(id.as_str())))
                            .and_then(|q| q.get("revision"))
                            .and_then(Value::as_u64);
                        match rev {
                            Some(r) => {
                                if let Some(e) = m.quest_edit.get_mut(&id) {
                                    e.against = Some(r);
                                }
                            }
                            None => {
                                m.quest_edit.remove(&id);
                                m.notices.insert(key, "This quest was deleted meanwhile: your edit was not saved.".into());
                            }
                        }
                    }
                    Err(e) => {
                        m.notices.insert(key, format!("Could not read the board ({e}). Retry, or Cancel."));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saved quests over an observer answer older than the save; once the observer has caught up they are dropped.
    pub(crate) fn reapply_saved_quests(&mut self) {
        let saved: Vec<Value> = self.saved_quests.values().cloned().collect();
        for v in saved {
            let (Some(id), Some(rev)) = (v.get("id").and_then(Value::as_str), v.get("revision").and_then(Value::as_u64)) else { continue };
            let seen = self
                .snapshot
                .as_ref()
                .and_then(|s| s.quests.as_ref())
                .and_then(|b| b.quests.iter().find(|q| q.id == id))
                .map(|q| q.revision);
            match seen {
                Some(r) if r < rev => self.patch_quest(&v),
                _ => {
                    self.saved_quests.remove(id); // caught up, or gone
                }
            }
        }
    }

    /// The edited quest as the helper returned it, folded into what the windows show.
    pub(super) fn apply_saved_quest(&mut self, saved: &Value) {
        if let Some(id) = saved.get("id").and_then(Value::as_str) {
            self.saved_quests.insert(id.to_string(), saved.clone());
        }
        self.patch_quest(saved);
    }

    pub(super) fn patch_quest(&mut self, saved: &Value) {
        let Some(id) = saved.get("id").and_then(Value::as_str) else { return };
        let text = |k: &str| saved.get(k).and_then(Value::as_str).map(str::to_string);
        let revision = saved.get("revision").and_then(Value::as_u64);
        // The observer's quests and the board file's share these fields; one patch serves both.
        macro_rules! patch {
            ($q:expr) => {{
                if let Some(t) = text("title") {
                    $q.title = t;
                }
                if let Some(t) = text("summary") {
                    $q.summary = t;
                }
                if let Some(t) = text("details") {
                    $q.details = t;
                }
                if let Some(r) = revision {
                    $q.revision = r;
                }
            }};
        }
        if let Some(q) = self.snapshot.as_mut().and_then(|s| s.quests.as_mut()).and_then(|b| b.quests.iter_mut().find(|q| q.id == id)) {
            patch!(q);
        } else if let Some(q) = self.board.as_mut().and_then(|b| b.quests.iter_mut().find(|q| q.id == id)) {
            patch!(q);
        }
        self.rebuild_quests();
    }

    /// The quest window while its text is edited: three fields with their limits, Cancel and Save.
    pub(super) fn quest_editor(&mut self, q: &ObservedQuest, edit: crate::QuestEdit, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let key = format!("quest:{}", q.id);
        let field =
            |label: &'static str, state: &gpui::Entity<TextareaState>, max: usize, required: bool, one_line: bool, cx: &Context<Self>| {
                let n = js_len(&state.read(cx).value(), one_line);
                let bad = n > max || (required && n == 0);
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(label))
                            .child(
                                div()
                                    .text_size(px(crate::tokens::text::BODY))
                                    .text_color(hex(if bad { crate::tokens::ERROR } else { DIM }))
                                    .child(format!("{n}/{max}")),
                            ),
                    )
                    .child(text_box(state, bad).w_full())
            };
        let body = div()
            .id(SharedString::from(format!("quest-edit-scroll-{}", q.id)))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .p(px(8.))
            .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(format!(
                "Editing this {} quest. Once it runs, its text is the waifu's brief and stays as it is.",
                if q.state == "failed" { "failed" } else { "open" }
            )))
            .child(field("Title", &edit.title, 100, true, true, cx))
            .child(field("Summary", &edit.summary, 400, true, false, cx))
            .child(field("Details", &edit.details, 16000, false, false, cx));
        let mut footer = div()
            .flex_none()
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .pt(px(10.))
            .border_t_1()
            .border_color(hex(EDGE));
        if let Some(e) = self.notices.get(&key) {
            footer = footer.child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(crate::tokens::ERROR)).child(e.clone()));
        }
        let mut row = div().w_full().min_w_0().flex().items_center().gap(px(crate::tokens::space::S));
        if busy {
            row = row.child(div().text_color(hex(DIM)).child("Saving…"));
        } else {
            row = row
                .child(button(format!("quest-edit-cancel-{}", q.id), "Cancel".into()).on_click(cx.listener({
                    let (id, key) = (q.id.clone(), key.clone());
                    move |this, _, _, cx| {
                        this.quest_edit.remove(&id);
                        this.notices.remove(&key);
                        cx.notify();
                    }
                })))
                .child(div().flex_1())
                .child(
                    primary_button(
                        format!("quest-edit-save-{}", q.id),
                        match (edit.conflict, edit.against) {
                            (false, _) => "Save".into(),
                            (true, Some(_)) => "Save anyway".into(),
                            (true, None) => "Retry".into(),
                        },
                    )
                    .on_click(cx.listener({
                        let id = q.id.clone();
                        move |this, _, _, cx| this.save_quest_edit(&id, cx)
                    })),
                );
        }
        div()
            .id("quest-detail")
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .text_color(hex(0xe0e0ee))
            .text_size(px(crate::tokens::text::EMPHASIS))
            .child(body)
            .child(footer.child(row))
            .into_any_element()
    }
}
