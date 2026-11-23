//! The Library page: the manual, by chapter.
use super::{MenuView, searching};
use crate::rpg::color;
use gpui::{AnyElement, Context, SharedString, div, prelude::*, px};
use gpui_component::text::TextView;

pub(super) struct Chapter {
    pub(super) title: &'static str,
    pub(super) body: &'static str,
}

pub(super) fn chapters() -> Vec<Chapter> {
    include_str!("../../../../../docs/RUST-MANUAL.md")
        .split("\n## ")
        .skip(1)
        .filter_map(|s| {
            let (title, body) = s.split_once('\n')?;
            Some(Chapter { title, body: body.trim() })
        })
        .collect()
}

impl MenuView {
    pub(super) fn library(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut root = div().flex().flex_col().gap(px(crate::tokens::space::L));
        let selected = self.section.parse::<usize>().unwrap_or(0);
        let found: Vec<_> = self
            .chapters
            .iter()
            .enumerate()
            .filter(|(i, c)| if !searching(&self.query) { *i == selected } else { self.matches(&format!("{} {}", c.title, c.body)) })
            .collect();
        if found.is_empty() {
            return self.empty("No matching chapters", "Try a harness name, a shortcut, or a feature such as quests or wildlife.");
        }
        for (i, c) in found {
            root = root.child(
                self.card().child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::L))
                        .child(
                            div()
                                .font_family(crate::tokens::HEADING_FONT)
                                .text_size(px(crate::tokens::text::PANEL))
                                .text_color(color("gold"))
                                .child(c.title),
                        )
                        .child(
                            TextView::markdown(SharedString::from(format!("manual-chapter-{i}")), c.body)
                                .text_size(px(crate::tokens::text::EMPHASIS)),
                        ),
                ),
            );
        }
        if !searching(&self.query) {
            let mut nav = div().flex().flex_wrap().gap(px(crate::tokens::space::S));
            for (idx, label) in [
                (selected.checked_sub(1), "← Previous chapter"),
                ((selected + 1 < self.chapters.len()).then_some(selected + 1), "Next chapter →"),
            ] {
                if let Some(idx) = idx {
                    let id = format!("chapter-{idx}");
                    let button = self.skin.button(
                        id.clone(),
                        label,
                        cx.listener(move |v, _, _, cx| {
                            v.section = idx.to_string();
                            v.scroll.set_offset(Default::default());
                            cx.notify();
                        }),
                    );
                    nav = nav.child(self.spot(&id, button, cx));
                }
            }
            root = root.child(nav);
        }
        root.into_any_element()
    }
}
