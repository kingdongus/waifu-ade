//! The Quest Board page: quests by state and project.
use super::{Action, MenuView, searching};
use crate::rpg::{Skin, Surface, Theme, color};
use companion_hub::world::basename;
use companion_state::observe::ObservedQuest;
use gpui::{AnyElement, Context, Div, div, prelude::*, px};

impl MenuView {
    pub(super) fn board(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut quests: Vec<_> = self
            .data
            .quests
            .iter()
            .filter(|q| {
                q.state == self.section
                    && self.estimates.keeps(q)
                    && (self.project.is_empty() || q.project == self.project)
                    && self.matches(&format!("{} {} {} {}", q.title, q.summary, q.project, self.name(&q.author)))
            })
            .collect();
        quests.sort_by(|a, b| {
            self.estimates
                .order(a, b)
                .then_with(|| if self.estimates.by_payoff { std::cmp::Ordering::Equal } else { a.project.cmp(&b.project) })
                .then_with(|| b.updated.cmp(&a.updated))
                .then_with(|| a.id.cmp(&b.id))
        });
        let chosen = self.estimates;
        // Impact and effort are shown by their icons, as on the cards; the words are the tooltip.
        let icon = |key: &str, n: u8| {
            gpui::img(crate::ui::repo().join(format!("app/assets/icons/quest-{key}-{n}.png"))).w(px(18.)).h(px(22.)).into_any_element()
        };
        let word = |w: &str| div().child(w.to_string()).into_any_element();
        let (impact, impact_says) = match chosen.min_impact {
            0 => (vec![icon("impact", 5), word("any")], "Impact: any. Click for 5, then 4 or more, 3 or more, 2 or more".to_string()),
            5 => (vec![icon("impact", 5)], "Impact 5 only".to_string()),
            n => (vec![word("≥"), icon("impact", n)], format!("Impact {n} or more")),
        };
        let (effort, effort_says) = match chosen.max_effort {
            0 => (vec![icon("effort", 1), word("any")], "Effort: any. Click for 1, then 2 or less, 3 or less, 4 or less".to_string()),
            1 => (vec![icon("effort", 1)], "Effort 1 only".to_string()),
            n => (vec![word("≤"), icon("effort", n)], format!("Effort {n} or less")),
        };
        let (order, order_says) = if chosen.by_payoff {
            (vec![icon("impact", 5), word("−"), icon("effort", 1)], "Sorted by payoff: impact less effort, highest first")
        } else {
            (vec![word("Newest")], "Sorted by newest. Click to sort by payoff: impact less effort")
        };
        let mut root = div().flex().flex_col().gap(px(crate::tokens::space::L)).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(crate::tokens::space::M))
                .child(
                    div()
                        .flex_1()
                        .font_family(crate::tokens::HEADING_FONT)
                        .text_size(px(crate::tokens::text::PANEL))
                        .text_color(color("gold"))
                        .child(format!(
                            "{} {}",
                            quests.len(),
                            match (self.section == "failed", quests.len() == 1) {
                                (true, true) => "quest to retry",
                                (true, false) => "quests to retry",
                                (false, true) => "available quest",
                                (false, false) => "available quests",
                            }
                        )),
                )
                .child(self.choice("board-impact", impact_says, impact, chosen.min_impact != 0, cx, |e| {
                    e.min_impact = companion_state::journal::Estimates::next_impact(e.min_impact)
                }))
                .child(self.choice("board-effort", effort_says, effort, chosen.max_effort != 0, cx, |e| {
                    e.max_effort = companion_state::journal::Estimates::next_effort(e.max_effort)
                }))
                .child(self.choice("board-sort", order_says.to_string(), order, chosen.by_payoff, cx, |e| e.by_payoff = !e.by_payoff))
                .child(self.button("board-journal", "Full quest journal", Action::Journal, cx)),
        );
        if quests.is_empty() {
            return root
                .child(self.empty(
                    if !searching(&self.query)
                        && self.project.is_empty()
                        && self.estimates.min_impact == 0
                        && self.estimates.max_effort == 0
                    {
                        "No available quests"
                    } else {
                        "No matching quests"
                    },
                    "Ask a waifu to post a quest, or try another filter. Direct terminal work is always available.",
                ))
                .into_any_element();
        }
        let content_w = self.width - if self.width >= 900. { 240. } else { 0. };
        let columns = if content_w >= 660. { 2 } else { 1 };
        let w = (content_w - 24. - crate::tokens::space::L * (columns - 1) as f32) / columns as f32;
        for chunk in quests.chunks(columns) {
            let mut row = div().flex().flex_none().gap(px(crate::tokens::space::L));
            for q in chunk {
                let action = q.id.clone();
                let card = self
                    .skin
                    .control(
                        format!("board-{}", q.id),
                        format!("Inspect quest: {}", q.title),
                        Skin::Completion(Theme::Questboard, Surface::Card),
                        cx.listener(move |_, _, _, cx| cx.emit(Action::Quest(action.clone()))),
                    )
                    .p(px(16.))
                    .w(px(w))
                    .h(px(254.))
                    .child(
                        div()
                            .relative()
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(crate::tokens::space::S))
                                    .child(self.skin.art("completion/icons/quest_gold_16.png", 16.))
                                    .child(
                                        div()
                                            .min_w_0()
                                            .flex_1()
                                            .text_size(px(crate::tokens::text::SECTION))
                                            .text_color(color("gold"))
                                            .line_clamp(2)
                                            .text_ellipsis()
                                            .child(q.title.clone()),
                                    ),
                            )
                            .child(self.label(basename(&q.project).to_string()))
                            .child(
                                div().text_size(px(crate::tokens::text::EMPHASIS)).line_clamp(3).text_ellipsis().child(q.summary.clone()),
                            )
                            .child(div().flex_1())
                            .child(self.estimates(q))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(crate::tokens::space::S))
                                    .child(crate::ui::portrait(&crate::ui::repo(), &q.author, "idle", 24., true))
                                    .child(self.label(format!("Posted by {}", self.name(&q.author)))),
                            ),
                    );
                row = row.child(card);
            }
            root = root.child(row);
        }
        root.into_any_element()
    }

    /// A button that steps through a choice of the board's: gold-edged while it narrows or reorders the quests.
    fn choice(
        &self,
        id: &'static str,
        label: String,
        body: Vec<AnyElement>,
        on: bool,
        cx: &Context<Self>,
        step: impl Fn(&mut companion_state::journal::Estimates) + 'static,
    ) -> gpui::Stateful<Div> {
        self.skin
            .control(
                id,
                label.clone(),
                Skin::Completion(self.page.theme(), if on { Surface::Selected } else { Surface::Control }),
                cx.listener(move |v, _, _, cx| {
                    step(&mut v.estimates);
                    v.selected = None;
                    v.scroll.set_offset(Default::default());
                    cx.notify();
                }),
            )
            .min_h(px(crate::controls::DEFAULT))
            .px(px(crate::controls::PAD_X))
            // A chosen one carries the selection's bar on its left: the words keep clear of it.
            .when(on, |d| d.pl(px(crate::controls::PAD_X + 12.)))
            .py(px(crate::controls::PAD_Y))
            .flex()
            .items_center()
            .justify_center()
            .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx))
            .child(div().relative().flex().items_center().gap(px(crate::tokens::space::XS)).text_color(color("gold")).children(body))
    }

    pub(super) fn estimates(&self, q: &ObservedQuest) -> Div {
        let mut row = div().flex().flex_wrap().gap(px(crate::tokens::space::M));
        for (key, label, estimate) in [("impact", "Impact", q.impact.as_ref()), ("effort", "Effort", q.effort.as_ref())] {
            let level = companion_state::journal::estimate(estimate);
            let value = level.map_or("unknown".into(), |n| n.to_string());
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::XS))
                    .child(gpui::img(crate::ui::repo().join(format!("app/assets/icons/quest-{key}-{value}.png"))).w(px(24.)).h(px(30.)))
                    .child(self.label(format!("{label} {}", level.map_or("?".into(), |n| format!("{n}/5"))))),
            );
        }
        row
    }
}
