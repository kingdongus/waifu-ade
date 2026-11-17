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
                    && (self.project.is_empty() || q.project == self.project)
                    && self.matches(&format!("{} {} {} {}", q.title, q.summary, q.project, self.name(&q.author)))
            })
            .collect();
        quests.sort_by(|a, b| a.project.cmp(&b.project).then_with(|| b.updated.cmp(&a.updated)).then_with(|| a.id.cmp(&b.id)));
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
                .child(self.button("board-journal", "Full quest journal", Action::Journal, cx)),
        );
        if quests.is_empty() {
            return root
                .child(self.empty(
                    if !searching(&self.query) && self.project.is_empty() { "No available quests" } else { "No matching quests" },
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
        root.child(self.label("Accept or assign from the quest details. Running and completed work stays in the full journal."))
            .into_any_element()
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
