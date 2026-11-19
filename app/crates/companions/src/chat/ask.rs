//! The panel for a question a waifu asks: its choices and the answer.
use super::{ChatView, Choice, Metrics, UI_FONT};
use crate::ui::{Frame, hex, parse_hex, pixel_frame, portrait};
use companion_chat::colors;
use companion_chat::extras::Character;
use companion_state::Answer;
use gpui::prelude::*;
use gpui::{AnyElement, Context, SharedString, div, px};

impl ChatView {
    pub(super) fn ask_panel(&self, cid: &str, ch: &Character, m: &Metrics, frame: Frame, cx: &mut Context<Self>) -> Option<AnyElement> {
        let ask = self.ask.as_ref().filter(|a| !self.answered.contains_key(&a.id))?.clone();
        let plate = parse_hex(&ch.plate);
        // The answer the row leads with wears her colour.
        let btn = |id: &str, label: &str, strong: bool| {
            use crate::controls::{Tone, flat_block};
            // An answer may come with its explanation: the words wrap.
            flat_block(SharedString::from(id.to_string()), label.to_string(), if strong { Tone::Fill(plate) } else { Tone::Plain })
                .tab_index(0)
        };
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .p(px(10.))
            .text_size(px(crate::tokens::text::READING))
            .line_height(px(24.));
        if let Some(questions) = ask.questions.clone().filter(|q| !q.is_empty()) {
            let page = if self.choice.id == ask.id { self.choice.page.min(questions.len() - 1) } else { 0 };
            let picked = if self.choice.id == ask.id { self.choice.picked.clone() } else { vec![] };
            let q = &questions[page];
            body = body
                .child(
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .items_center()
                        .child(div().px(px(8.)).py(px(1.)).bg(plate).text_color(hex(0xffffff)).child(ch.name.clone()))
                        .child(div().text_color(hex(colors::TEXT)).child(if questions.len() > 1 {
                            format!("asks ({}/{}):", page + 1, questions.len())
                        } else {
                            "asks:".into()
                        })),
                )
                .child(div().text_color(hex(colors::CODE)).child(q.question.clone()))
                // A question without choices is answered in words, and the message field is where words are written.
                .children(q.options.is_empty().then(|| {
                    div()
                        .text_size(px(crate::tokens::text::BODY))
                        .line_height(px(18.))
                        .text_color(hex(colors::DIM))
                        .child("Write your answer in the message field below, then press Answer.")
                }));
            for (i, o) in q.options.iter().enumerate() {
                let on = picked.contains(&i);
                let multi = q.multi_select == Some(true);
                let id = ask.id.clone();
                body = body.child(
                    btn(
                        &format!("opt-{i}"),
                        &format!(
                            "{} {}{}",
                            if on { "◆" } else { "◇" },
                            o.label,
                            o.description.as_ref().map(|d| format!(" — {d}")).unwrap_or_default()
                        ),
                        on,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if v.choice.id != id {
                            v.choice = Choice { id: id.clone(), ..Default::default() };
                        }
                        if multi {
                            if let Some(p) = v.choice.picked.iter().position(|x| *x == i) {
                                v.choice.picked.remove(p);
                            } else {
                                v.choice.picked.push(i);
                            }
                        } else {
                            v.choice.picked = vec![i];
                        }
                        cx.notify();
                    })),
                );
            }
            let id = ask.id.clone();
            let qs = questions.clone();
            body = body.child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .pt(px(4.))
                    .child(
                        btn("ask-confirm", if page + 1 == questions.len() { "Answer" } else { "Next" }, true)
                            .relative()
                            .children(crate::probe::mark("ask-confirm"))
                            .on_click(cx.listener(move |v, _, w, cx| {
                                // The first press may come before any choice: the answer then belongs to this question.
                                if v.choice.id != id {
                                    v.choice = Choice { id: id.clone(), ..Default::default() };
                                }
                                let q = &qs[v.choice.page.min(qs.len() - 1)];
                                let picked: Vec<_> =
                                    v.choice.picked.iter().filter_map(|&i| q.options.get(i)).map(|o| o.label.clone()).collect();
                                let Some((value, typed)) = answer_value(&picked, &v.draft(cx)) else {
                                    // Nothing chosen and nothing written: show where the answer goes.
                                    v.focus_input(w, cx);
                                    return;
                                };
                                if typed {
                                    v.set_draft("", w, cx);
                                }
                                v.choice.answers.insert(q.question.clone(), value);
                                if v.choice.page + 1 >= qs.len() {
                                    let answers = std::mem::take(&mut v.choice.answers);
                                    v.answer(Answer::Answers { answers }, cx);
                                } else {
                                    v.choice.page += 1;
                                    v.choice.picked.clear();
                                    cx.notify();
                                }
                            })),
                    )
                    .child(
                        btn("ask-terminal", "Answer in terminal", false)
                            .relative()
                            .children(crate::probe::mark("ask-terminal"))
                            .on_click(cx.listener(|v, _, _, cx| v.answer(Answer::terminal(), cx))),
                    ),
            );
        } else {
            let offers = ask.offers();
            let verb = match ask.tool.as_str() {
                "Bash" => "run".to_string(),
                "Edit" | "MultiEdit" => "edit".into(),
                "Write" => "write".into(),
                "Read" => "read".into(),
                "WebFetch" => "fetch".into(),
                "WebSearch" => "search for".into(),
                t => format!("use {t} on"),
            };
            body = body
                .child(
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .items_center()
                        .child(div().px(px(8.)).py(px(1.)).bg(plate).text_color(hex(0xffffff)).child(ch.name.clone()))
                        .child(div().text_color(hex(colors::TEXT)).child(format!("needs your OK to {verb}:"))),
                )
                .child(div().text_color(hex(colors::CODE)).child(if ask.summary.is_empty() {
                    ask.tool.clone()
                } else {
                    ask.summary.clone()
                }))
                .children(ask.detail.clone().map(|d| div().text_size(px(crate::tokens::text::BODY)).text_color(hex(colors::DIM)).child(d)))
                // The whole request, as the harness sent it: what Allow approves. All of it can be reached by scrolling.
                .children(ask.request.clone().map(|text| {
                    div()
                        .id("ask-request")
                        .max_h(px(24. * 5.))
                        .overflow_y_scroll()
                        .p(px(8.))
                        .bg(hex(0x15131f))
                        .font_family(crate::tokens::MONO)
                        .text_size(px(crate::tokens::text::BODY))
                        .line_height(px(17.))
                        .text_color(hex(colors::TEXT))
                        .child(text)
                }))
                .children((!offers.allow).then(|| {
                    div()
                        .text_size(px(crate::tokens::text::BODY))
                        .text_color(hex(colors::DIM))
                        .child("This request cannot be shown in full here, so it cannot be allowed here. Answer it in the terminal.")
                }))
                .children(offers.always.then(|| {
                    div()
                        .text_size(px(crate::tokens::text::BODY))
                        .line_height(px(18.))
                        .text_color(hex(colors::DIM))
                        .child(format!("Always allow would add: {}", ask.rules.join("; ")))
                }))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(crate::tokens::space::S))
                        .pt(px(4.))
                        .children(
                            offers.allow.then(|| {
                                btn("ask-allow", "Allow", true).on_click(cx.listener(|v, _, _, cx| v.answer(Answer::allow(), cx)))
                            }),
                        )
                        .children(offers.always.then(|| {
                            btn("ask-always", "Always allow", false).on_click(cx.listener(|v, _, _, cx| v.answer(Answer::always(), cx)))
                        }))
                        .child(btn("ask-deny", "Deny", false).on_click(cx.listener(|v, _, _, cx| v.answer(Answer::deny(), cx))))
                        .child(
                            btn("ask-terminal", "Answer in terminal", false)
                                .relative()
                                .children(crate::probe::mark("ask-terminal"))
                                .on_click(cx.listener(|v, _, _, cx| v.answer(Answer::terminal(), cx))),
                        ),
                );
        }
        // A long question wraps inside the column; without this its one line would widen the panel past the window.
        let body = body.min_w_0();
        let face = portrait(&self.repo, cid, "blocked", m.small_side as f32, true);
        Some(
            div()
                .id("ask")
                .flex_none()
                .w_full()
                .flex()
                .justify_center()
                .font_family(UI_FONT)
                .child(
                    div()
                        .w(px(m.column_w as f32))
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .items_start()
                        .child(div().flex_1().min_w_0().child(pixel_frame(body, Frame { light: plate, ..frame })))
                        .child(div().flex_none().w(px(m.small_box as f32)).h(px(m.small_box as f32)).child(pixel_frame(
                            div().flex().size_full().items_center().justify_center().bg(hex(colors::WELL)).child(face),
                            frame,
                        ))),
                )
                .into_any_element(),
        )
    }
}

/// What one question is answered with, and whether it was written and not chosen: the choices made, or else
/// the words in the message field (the harness takes those as "Other", or as the answer to a question without choices).
fn answer_value(picked: &[String], written: &str) -> Option<(String, bool)> {
    let written = written.trim();
    if !picked.is_empty() {
        Some((picked.join(", "), false))
    } else if !written.is_empty() {
        Some((written.to_string(), true))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::answer_value;

    #[test]
    fn a_question_is_answered_by_its_choices_or_else_by_what_was_written() {
        let picked = ["Yes".to_string(), "Later".to_string()];
        assert_eq!(answer_value(&picked, "a draft for later"), Some(("Yes, Later".into(), false)), "a choice leaves the draft alone");
        assert_eq!(answer_value(&[], "  I will ask Oda  "), Some(("I will ask Oda".into(), true)));
        assert_eq!(answer_value(&[], "  "), None, "nothing chosen and nothing written is no answer");
    }
}
