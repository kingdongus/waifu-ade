//! The chat as drawn: header, the list of rows, what is asked, and the input.
use super::{ChatEvent, ChatView, Reader, UI_FONT, now_ms, presentation};
use crate::rpg::{RpgUi, Skin};
use crate::ui::{Frame, hex, parse_hex};
use companion_chat::colors;
use companion_chat::portrait::{FaceInputs, ReplyInputs, Waiting, face_word, portrait_state, reply_indicator};
use companion_state::ItemKind;
use gpui::prelude::*;
use gpui::{Context, MouseButton, SharedString, Window, div, img, px};
use std::path::PathBuf;

impl ChatView {
    /// The room left and right of the chat's panel. In a window there is none: the panel is as wide as the
    /// window, and so as wide as its bar when it is folded. In a tab it stands a little in from the page.
    fn side(&self) -> f32 {
        if self.placement != super::ChatPlacement::Floating { 16. } else { 0. }
    }
}

impl Render for ChatView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.minimized {
            // Minimized, the window is its bar, which is Main's. What is left of the chat is the
            // droplets of Ubermode, falling under it.
            let dripping = self.uber && self.dripping_minimized && !self.reduced_motion && !cx.reduce_motion();
            return div()
                .size_full()
                .relative()
                .children(dripping.then(|| self.drips.fringe(&self.repo, self.size.0 + self.side() * 2.)))
                .into_any_element();
        }
        let started = std::time::Instant::now();
        self.settle_focus(window, cx);
        let el = self.render_inner(window, cx).into_any_element();
        let el = div()
            .on_drop(cx.listener(|v, paths: &gpui::ExternalPaths, w, cx| v.attach_files(paths.paths(), w, cx)))
            .size_full()
            .relative()
            .overflow_hidden()
            .px(px(self.side()))
            .pt(px(2.))
            .pb(px(20.))
            .child(el)
            .children(
                (self.uber && !self.reduced_motion && !cx.reduce_motion())
                    .then(|| self.drips.layer(&self.repo, self.size.0 + self.side() * 2., self.size.1 + 22.)),
            )
            .into_any_element();
        if self.render_times.len() >= 256 {
            self.render_times.remove(0);
        }
        self.render_times.push(started.elapsed());
        el
    }
}

impl ChatView {
    pub(super) fn render_inner(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_local_draft(window, cx);
        let (character, spawn, agent, alive) = self.term_info(cx);
        let outside = hex(0x11111f); // a shade under the box fill
        // Hit testing only needs visible text. Selection order comes from the complete cached layout.
        self.drawn.borrow_mut().clear();
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            // The self-test's spots are this render's (a scroll since leaves older ones wrong).
            crate::LINK_SPOTS.lock().map(|mut s| s.clear()).ok();
            crate::TEXT_SPOTS.lock().map(|mut s| s.clear()).ok();
        }
        let owner = cx.weak_entity();
        let measure = gpui::canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let _ = owner.update(cx, |view, cx| {
                    if (view.size.0 - size.0).abs() > 0.5 || (view.size.1 - size.1).abs() > 0.5 {
                        view.size = size;
                        cx.notify();
                    }
                });
            },
            |_, _, _, _| (),
        )
        .absolute()
        .inset_0();
        // GPUI can replay this chat while Main repaints another window. Keep the frame's atlas
        // tile until this chat repaints or leaves the scene, even if its tab stays open.
        let skin = window.use_state(cx, |_, cx| {
            cx.on_release(|skin: &mut RpgUi, _| skin.begin()).detach();
            RpgUi::shared().for_view()
        });
        let skin = skin.read(cx);
        skin.begin();
        let root = div()
            .id("chat-root")
            .relative()
            .child(measure)
            // Selecting text: a press on a line starts it (`text_line`), a press anywhere else clears it,
            // a drag extends it to the nearest line, a click without a drag leaves nothing selected,
            // and ⌘C copies it (before the message field takes the key).
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, _: &gpui::MouseDownEvent, _, cx| {
                    if !std::mem::take(&mut v.pressed_text) && v.sel.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .on_mouse_move(cx.listener(|v, ev: &gpui::MouseMoveEvent, _, cx| {
                if v.selecting
                    && let Some(to) = v.spot_at(ev.position, true)
                    && let Some((from, _)) = v.sel.clone()
                {
                    v.sel = Some((from, to));
                    cx.notify();
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|v, _: &gpui::MouseUpEvent, _, cx| v.end_selecting(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|v, _: &gpui::MouseUpEvent, _, cx| v.end_selecting(cx)))
            // ⌘C is the message field's Copy action while it has the focus: a chat selection takes it first.
            .capture_action(cx.listener(|v, _: &gpui_component::input::Copy, _, cx| {
                if v.copy_selection(cx) {
                    cx.stop_propagation();
                }
            }))
            .size_full()
            .flex()
            .flex_col()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(outside)
            .p(px(14.))
            // In a window the content begins where the folded bar's buttons do (the bar centres 28-pixel buttons
            // in its 46 pixels, top at 9; with the 2 above the panel, 7 here), so that the header's buttons,
            // at its top right, are where the bar has them.
            .when(self.placement == super::ChatPlacement::Floating, |d| d.pt(px(7.)))
            .gap(px(crate::tokens::space::S))
            .child(skin.chrome(if self.uber { Skin::ChatUberFrame } else { Skin::ChatFrame }))
            .font_family(UI_FONT);
        let Some(cid) = character else {
            return root
                .child(div().size_full().flex().items_center().justify_center().text_color(hex(colors::DIM)).child("No waifu here."));
        };
        let Some(ch) = self.character(&cid).cloned() else {
            return root.child(div().text_color(hex(colors::DIM)).child(format!("Unknown waifu {cid}.")));
        };
        // The queue's own word for the waifu's state: work that only goes on in the background is rest here too.
        let status = self.rest_word(cx).or_else(|| self.file_status.map(|f| face_word(f).to_string()));
        let last_is_prompt = self.items.last().is_some_and(|i| i.kind == ItemKind::You) || !self.pending.is_empty();
        let new_reply = {
            let items = &self.items;
            move |w: &Waiting| items.iter().any(|m| m.kind == ItemKind::Say && !w.known_ids.contains(&m.id) && m.ts + 2000 >= w.sent_ms)
        };
        let mut waiting = self.waiting.take();
        let indicator = reply_indicator(
            &mut waiting,
            ReplyInputs {
                status: status.as_deref(),
                alive,
                asking: self.asking(),
                last_is_prompt,
                now_ms: now_ms(),
                last_ms: self.items.last().map(|i| i.ts),
                // From the same status as the row itself, which falls back to the state file's.
                turn_ms: if status.as_deref() == Some("working") { now_ms().saturating_sub(self.turn_start()) } else { 0 },
                // The reason belongs to the status file's own error, not to an error word from elsewhere.
                failure: self.file_failure.as_ref().filter(|_| self.file_status == Some(companion_state::Face::Error)),
            },
            new_reply,
        );
        self.waiting = waiting;

        let list_w = f64::from(self.size.0) - 44.0; // reserve a 40 px gutter for Pin; never cover message text
        self.reader.settle(self.at_bottom());
        let anchor = if self.size != self.seen_size && !self.following() {
            self.rows.as_ref().and_then(|(_, rows, _)| {
                let top = -f64::from(self.scroll.offset().y);
                let index = self.row_offsets.visible(top, 1., 0.).start;
                rows.get(index).map(|r| (r.item.clone(), top - self.row_offsets.offset(index)))
            })
        } else {
            None
        };
        self.moving.set(false);
        self.indicator_shown = indicator.is_some();
        self.indicator_step = indicator.as_ref().and_then(|i| i.step);
        let (rows, m) = self.layout(cx, list_w.max(120.0), indicator.as_ref());
        if let Some((id, offset)) = anchor
            && let Some(index) = rows.iter().position(|r| r.item == id)
        {
            self.scroll.set_offset(gpui::point(px(0.), px(-(self.row_offsets.offset(index) + offset) as f32)));
        }
        if let Some(id) = self.jump_message.take()
            && let Some(index) = rows.iter().position(|r| r.item == id)
        {
            self.scroll.set_offset(gpui::point(px(0.), px(-self.row_offsets.offset(index) as f32)));
            self.stick = false;
            self.reader.away = true;
        }
        // A resize reflows the lines; a chat at the bottom stays at the bottom.
        let at_end = self.following();
        if self.size != self.seen_size {
            self.seen_size = self.size;
            if at_end && self.sel.is_none() {
                self.stick = true;
            }
        }
        // At the bottom, the list follows what grows there (a reply typing itself out). Not for
        // a reader who has begun to scroll up, however little: putting the list back would
        // swallow the start of the scroll.
        let follow = self.stick || (at_end && self.sel.is_none());
        if follow {
            self.scroll.scroll_to_bottom();
            self.reader = Reader::default();
            self.unseen = 0;
            self.stick = self.stick && rows.is_empty();
        }
        let jump = (!rows.is_empty() && !follow).then(|| {
            div()
                .id("chat-jump-bottom")
                .absolute()
                .bottom(px(10.))
                .right(px(16.))
                .px(px(10.))
                .py(px(4.))
                .rounded(px(12.))
                .bg(hex(colors::FILL))
                .border_1()
                .border_color(hex(colors::LIGHT))
                .text_size(px(crate::tokens::text::BODY))
                .text_color(hex(colors::LIGHT))
                .cursor_pointer()
                .hover(|d| d.bg(hex(colors::DARK)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|v, _, _, cx| v.jump_to_bottom(cx)))
                .child(if self.unseen > 0 {
                    format!("↓ {} new message{}", self.unseen, if self.unseen == 1 { "" } else { "s" })
                } else {
                    "↓ Jump to latest".into()
                })
        });

        let frame = Frame { fill: hex(colors::FILL), light: hex(colors::LIGHT), dark: hex(colors::DARK), outside };
        let face = portrait_state(FaceInputs {
            word: self.status_word(cx).as_deref(),
            report: None,
            agent: None,
            file_status: self.file_status,
            typing: self.typing_id.is_some(),
            linger: self.done_until > now_ms(),
            asking: self.asking(),
        });
        let face = indicator.as_ref().map(|i| i.state).filter(|_| self.typing_id.is_none()).unwrap_or(face);

        let mut list = div()
            .id("chat-list")
            .relative()
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            // Scrolling decides whether the list follows and "Jump to bottom" shows: draw again.
            .on_scroll(cx.listener(|v, ev: &gpui::ScrollEvent, _, cx| {
                if v.scroll.max_offset().y > px(0.) {
                    v.reader.scrolled(f32::from(ev.delta.pixel_delta(px(1.)).y));
                }
                cx.notify();
            }))
            .flex()
            .flex_col()
            .font_family(SharedString::from(m.family.clone()));
        if rows.is_empty() {
            list = list.justify_end().child(div().text_color(hex(colors::DIM)).child(if alive {
                format!("{} is ready.", ch.name)
            } else {
                format!("{} waves goodbye. The session has ended.", ch.name)
            }));
        } else {
            list = list.child(div().flex_1()); // bottom-anchored like a chat
            let height = self.list_height.get().max(1.0);
            let total = self.row_offsets.total();
            let top = if follow { (total - height).max(0.0) } else { -f64::from(self.scroll.offset().y) };
            let visible = self.row_offsets.visible(top, height, 400.0);
            self.visible_rows = visible.len();
            let spacer = |h: f64| div().flex_none().h(px(h as f32));
            list = list.child(spacer(self.row_offsets.offset(visible.start)));
            for index in visible.clone() {
                let bottom = top + height - (height - total).max(0.) - self.row_offsets.offset(index);
                list = list.child(self.row(&rows[index], &cid, &ch, &m, frame, face, bottom, cx));
            }
            list = list.child(spacer(total - self.row_offsets.offset(visible.end)));
        }
        let list_height = self.list_height.clone();
        let owner = cx.weak_entity();
        list = list.child(
            gpui::canvas(
                move |bounds, _, cx| {
                    let height = f64::from(bounds.size.height);
                    if (list_height.replace(height) - height).abs() > 0.5 {
                        let _ = owner.update(cx, |_, cx| cx.notify());
                    }
                },
                |_, _, _, _| (),
            )
            .absolute()
            .inset_0(),
        );

        if let Some(id) = self.focus_message.take() {
            if let Some(handle) = self.action_focus.borrow().get(&id) {
                window.focus(handle, cx);
            } else {
                self.focus_message = Some(id);
            }
        }
        let ask = self.ask_panel(&cid, &ch, &m, frame, cx);
        let pane = self.term.clone().filter(|_| self.term_open).map(|t| {
            let title = t.read(cx).title.clone();
            let h = self.size.1 * 0.45;
            div()
                .flex_none()
                .h(px(h))
                .flex()
                .flex_col()
                // Shift+Escape folds the terminal and gives the keyboard back to the message field. It is taken
                // before the terminal sees it; a plain Escape goes to the session, which uses it to go back,
                // dismiss and interrupt.
                .capture_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| {
                    let m = ev.keystroke.modifiers;
                    if ev.keystroke.key == "escape" && m.shift && !m.control && !m.alt && !m.platform {
                        cx.stop_propagation();
                        v.back_to_chat(window, cx);
                    }
                }))
                .border_2()
                .border_color(if self.status_word(cx).as_deref() == Some("blocked") { parse_hex(&ch.plate) } else { hex(colors::DARK) })
                .child(
                    div()
                        .flex_none()
                        .h(px(26.))
                        .px(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(crate::tokens::space::S))
                        .bg(hex(colors::FILL))
                        .text_size(px(crate::tokens::text::BODY))
                        .text_color(hex(colors::DIM))
                        .child(div().text_color(hex(colors::LIGHT)).child(format!("{}'s terminal", ch.name)))
                        .child(div().flex_1().overflow_hidden().whitespace_nowrap().child(title))
                        .child(
                            div()
                                .id("term-fold")
                                .cursor_pointer()
                                .hover(|d| d.text_color(hex(colors::LIGHT)))
                                .child("Fold ▾ ⇧esc")
                                .on_click(cx.listener(|v, _, window, cx| v.back_to_chat(window, cx))),
                        ),
                )
                .child(div().flex_1().min_h_0().child(t))
        });
        let vitals = self.vitals.as_ref().filter(|v| Some(&v.spawn) == spawn.as_ref());
        let header = div()
            .id("chat-header-scroll")
            .flex_none()
            .max_h(px((self.size.1 * 0.4).max(100.)))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .child(self.header(&cid, &ch, alive, cx))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(crate::tokens::space::XS))
                    .min_w_0()
                    .flex_none()
                    .child(
                        presentation::control("chat-key-items", self.key_titles.len().to_string())
                            .role(gpui::Role::Button)
                            .aria_label(format!("{} Key Items", self.key_titles.len()))
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::S))
                            .flex_none()
                            .text_size(px(crate::tokens::text::BODY))
                            .font_family(UI_FONT)
                            .child(img(self.repo.join("app/assets/ui/key_items/assets/ui/key_items.png")).size(px(20.)))
                            .relative()
                            .children(crate::probe::mark("chat-key-items"))
                            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Key Items").build(w, cx))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::KeyItems(None)))),
                    )
                    .child(
                        presentation::control("chat-memories", "")
                            .role(gpui::Role::Button)
                            .aria_label("Memories")
                            .flex()
                            .items_center()
                            .justify_center()
                            .flex_none()
                            .relative()
                            .child(crate::memories::icon(&self.repo, 24))
                            .children(crate::probe::mark("chat-memories"))
                            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Memories").build(w, cx))
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Memories))),
                    )
                    .child(
                        crate::ui::icon_only(presentation::control("chat-rest", ""), crate::ui::ActionIcon::Rest, "Rest at the inn")
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(ChatEvent::Rest))),
                    )
                    .child(div().flex_1())
                    .children(agent.as_deref().and_then(crate::ui::harness_badge)),
            )
            .child(
                crate::vitals::meters(&self.repo, vitals, self.size.0 <= 720., "chat-vitals")
                    .flex_row()
                    .flex_wrap()
                    .gap(px(crate::tokens::space::M)),
            );
        root.child(header)
            .children(pane)
            .child(div().relative().flex_1().min_h_0().flex().flex_col().child(list).children(jump))
            .children(ask)
            .child(div().h(px(25.)).flex_none().text_size(px(crate::tokens::text::BODY)).text_color(hex(0xb4acc2)).child(
                // That she works is said by her header and her newest row; only a stop of ours is said here.
                if self.interrupting { "Stopping…" } else { "" },
            ))
            .child(self.input_row(&ch, alive, cx))
            .children(self.image_preview.clone().map(|path| {
                div()
                    .absolute()
                    .inset_0()
                    .p(px(16.))
                    .bg(hex(0x11111f))
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(presentation::control("chat-image-close", "Close image").on_click(cx.listener(|v, _, w, cx| {
                        v.image_preview = None;
                        v.focus_input(w, cx);
                        cx.notify();
                    })))
                    .child(div().flex_1().min_h_0().child(img(PathBuf::from(path)).size_full().object_fit(gpui::ObjectFit::Contain)))
            }))
    }
}
