//! The notification inbox: every notification the app showed in the last eight hours, behind the bell in the
//! tab bar, for the ones that came and went while nobody looked.
use crate::{DIM, EDGE, GOLD, Main, PANEL, TEXT, ui::hex};
use companion_state::{
    inbox::Notice,
    notification_log::{Entry, KEEP_MS},
};
use gpui::{AnyElement, Context, MouseButton, SharedString, Window, div, prelude::*, px};
use std::time::Duration;

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl Main {
    /// Puts a notification on record as it is shown. `from`: the waifu's notice it is, if it is one.
    pub(crate) fn record_notification(&mut self, title: &str, message: &str, from: Option<&Notice>, cx: &mut Context<Self>) {
        let body = from.map(|n| n.body.trim()).filter(|b| !b.is_empty());
        let message = match body {
            // Her notice as she wrote it, not only its headline: it is read here later.
            Some(body) => format!("{message}\n{}", body.chars().take(1200).collect::<String>()),
            None => message.to_string(),
        };
        self.notifications.push(Entry {
            ts: now_ms(),
            title: title.to_string(),
            message,
            character: from.map(|n| n.character.clone()),
            terminal: from.map(|n| n.terminal.clone()),
            spawn: from.map(|n| n.spawn.clone()),
            url: from.map(|n| n.url.clone()).filter(|u| !u.is_empty()),
        });
        // An open inbox shows it at once, and it counts as seen.
        if self.bell_open {
            self.notifications.mark_seen(now_ms());
        }
        self.save_notifications(cx);
        cx.notify();
    }

    fn save_notifications(&self, cx: &mut Context<Self>) {
        let (log, home) = (self.notifications.clone(), self.app_home.clone());
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = log.write(&home) {
                    eprintln!("notifications: {e}");
                }
            })
            .detach();
    }

    /// Once an hour, what is older than eight hours goes.
    pub(crate) fn keep_notifications_tidy(cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(3600)).await;
                let alive = this.update(cx, |m, cx| {
                    if m.notifications.prune(now_ms()) {
                        m.save_notifications(cx);
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    pub(crate) fn toggle_notifications(&mut self, cx: &mut Context<Self>) {
        self.bell_open = !self.bell_open;
        if self.bell_open {
            self.notifications.prune(now_ms());
            if self.notifications.mark_seen(now_ms()) {
                self.save_notifications(cx);
            }
        }
        cx.notify();
        cx.notify();
    }

    /// The inbox, under the bell: newest first, each with its time; a waifu's opens her chat.
    pub(crate) fn notifications_layer(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let now = now_ms();
        let offset = companion_chat::time::local_utc_offset_min();
        let width = 440f32.min(f32::from(window.viewport_size().width) - 24.);
        let mut list =
            div().id("notifications-list").flex_1().min_h_0().overflow_y_scroll().flex().flex_col().gap(px(crate::tokens::space::S));
        let recent: Vec<&Entry> = self.notifications.entries.iter().rev().filter(|e| now.saturating_sub(e.ts) <= KEEP_MS).collect();
        if recent.is_empty() {
            list = list.child(div().p(px(crate::tokens::space::M)).text_color(hex(DIM)).child("No notifications in the last eight hours."));
        }
        for (i, e) in recent.into_iter().enumerate() {
            let face = e.character.as_deref().filter(|c| self.roster.characters.contains_key(*c));
            let live = e
                .terminal
                .as_deref()
                .zip(e.spawn.as_deref())
                .filter(|(t, s)| self.hub.read(cx).member_by_terminal(t).is_some_and(|m| m.spawn == *s))
                .map(|(t, _)| t.to_string());
            let mut row = div()
                .id(SharedString::from(format!("notification-{i}")))
                .flex()
                .gap(px(crate::tokens::space::S))
                .p(px(crate::tokens::space::S))
                .border_1()
                .border_color(hex(EDGE))
                .bg(hex(0x15131f))
                .children(face.map(|c| div().flex_none().child(crate::ui::portrait(&self.repo, c, "idle", 32., true))))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(crate::tokens::space::S))
                                .child(div().flex_1().min_w_0().truncate().text_color(hex(GOLD)).child(e.title.clone()))
                                .child(
                                    div()
                                        .flex_none()
                                        .text_size(px(crate::tokens::text::CAPTION))
                                        .text_color(hex(DIM))
                                        .child(companion_chat::time::turn_label(e.ts, now, offset)),
                                ),
                        )
                        .child(div().text_color(hex(TEXT)).child(e.message.clone())),
                );
            // Her chat is one click away while she is still there.
            if let Some(terminal) = live {
                row = row.cursor_pointer().hover(|d| d.border_color(hex(GOLD))).on_click(cx.listener(move |this, _, window, cx| {
                    this.bell_open = false;
                    this.open_terminal(&terminal, window, cx);
                }));
            }
            list = list.child(row);
        }
        let close = |this: &mut Self, _: &gpui::MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
            this.bell_open = false;
            cx.notify();
        };
        div()
            .id("notifications-layer")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(MouseButton::Left, cx.listener(close))
            .child(
                div()
                    .id("notifications")
                    .absolute()
                    .top(px(crate::tabs::TAB_H + 4.))
                    .right(px(12.))
                    .w(px(width))
                    .max_h(px((f32::from(window.viewport_size().height) * 0.7).max(200.)))
                    .p(px(crate::tokens::space::M))
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .bg(hex(PANEL))
                    .border_1()
                    .border_color(hex(EDGE))
                    .rounded(px(8.))
                    .font_family(crate::tokens::UI_FONT)
                    .text_size(px(crate::tokens::text::BODY))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                div()
                                    .flex_1()
                                    .text_size(px(crate::tokens::text::EMPHASIS))
                                    .text_color(hex(GOLD))
                                    .child("Notifications · last 8 hours"),
                            )
                            .child(crate::controls::flat("notifications-clear", "Clear").on_click(cx.listener(|this, _, _, cx| {
                                this.notifications.entries.clear();
                                this.save_notifications(cx);
                                cx.notify();
                            }))),
                    )
                    .child(list),
            )
            .into_any_element()
    }
}
