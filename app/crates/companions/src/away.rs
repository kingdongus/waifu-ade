//! "While you were away": when the window comes back into focus after a long while, a card says what each
//! waifu did meanwhile (`companion_hub::away`); a line opens that waifu's chat.
use crate::Main;
use crate::rpg::color;
use companion_hub::away::{self, Line, Marker};
use gpui::{Context, InteractiveElement, IntoElement, ParentElement, SharedString, StatefulInteractiveElement, Styled, Window, div, px};
use std::collections::HashMap;

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// The card, while it is open: how long the user was away, and the lines.
pub(crate) struct Away {
    pub(crate) gone_ms: u64,
    pub(crate) lines: Vec<Line>,
}

impl Main {
    /// The window lost the focus: from now on the user is away. What each session has spent so far is kept,
    /// so that the card can say what it spent meanwhile.
    pub(crate) fn went_away(&mut self, cx: &mut Context<Self>) {
        self.went_away_at(now_ms(), cx);
    }

    /// The user is away since `at` (ms): the window lost the focus then, or nothing was typed or moved since.
    /// An earlier time already noted stands.
    pub(crate) fn went_away_at(&mut self, at: u64, cx: &mut Context<Self>) {
        if self.unfocused_since.is_none() {
            self.unfocused_since = Some(at);
            self.costs_when_left = self.machine.read(cx).costs();
        }
    }

    /// The user is back: after `away::AWAY_MS` or more, the card says what happened. What the app knows is
    /// read again first (the Hub may have paused while unwatched, the inbox is read while drawing), and the
    /// card is made a moment later, from that.
    pub(crate) fn came_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(since) = self.unfocused_since.take() else { return };
        let gone_ms = now_ms().saturating_sub(since);
        if !self.settings.away_digest || gone_ms < away::AWAY_MS {
            return;
        }
        self.refresh_inbox(true, cx);
        self.hub.update(cx, |h, cx| h.refresh_now(cx));
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(1500)).await;
            let _ = this.update_in(cx, |m, window, cx| m.show_away(since, gone_ms, window, cx));
        })
        .detach();
    }

    fn show_away(&mut self, since: u64, gone_ms: u64, window: &mut Window, cx: &mut Context<Self>) {
        let lines = self.away_lines(since, cx);
        if lines.is_empty() {
            return;
        }
        self.away = Some(Away { gone_ms, lines });
        // The card takes the keyboard: typing must not go to a chat under it.
        self.away_return = window.focused(cx);
        window.focus(&self.away_focus, cx);
        cx.notify();
    }

    /// Closes the card and gives the keyboard back where it was.
    pub(crate) fn close_away(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.away.take().is_some() {
            if let Some(f) = self.away_return.take() {
                window.focus(&f, cx);
            }
            cx.notify();
        }
    }

    fn away_lines(&self, since: u64, cx: &Context<Self>) -> Vec<Line> {
        let hub = self.hub.read(cx);
        let asks = hub.pending_requests();
        let costs = self.machine.read(cx).costs();
        let mut notices: HashMap<&str, Vec<(u64, String, String)>> = HashMap::new();
        for n in self.inbox.notices.iter() {
            notices.entry(n.terminal.as_str()).or_default().push((n.ts, n.kind.clone(), n.title.clone()));
        }
        let waifus: Vec<away::Waifu> = hub
            .members()
            .iter()
            .map(|m| {
                let key = m.key();
                // The start of the reply that is not read yet: the newest one in the chat's log.
                let unread = m
                    .news
                    .then(|| (hub.status_ts(&m.terminal, &m.spawn).unwrap_or(0), self.state.last_reply(&m.terminal).unwrap_or_default()));
                away::Waifu {
                    terminal: m.terminal.clone(),
                    name: self.roster.characters.get(&m.character).map_or_else(|| m.character.clone(), |c| c.name.clone()),
                    state: m.state.clone(),
                    ask: asks.get(&m.terminal).map(|a| (a.ts, a.summary.clone())),
                    question: asks.get(&m.terminal).is_some_and(|a| a.questions.is_some()),
                    unread,
                    notices: notices.get(m.terminal.as_str()).cloned().unwrap_or_default(),
                    // A total that went down began again (a new transcript): all of it is new.
                    spent: costs.get(&key).map(|now| {
                        let before = self.costs_when_left.get(&key).copied().unwrap_or(0.);
                        if *now >= before { now - before } else { *now }
                    }),
                }
            })
            .collect();
        away::digest(since, &waifus)
    }

    /// The card over the window, while it is open.
    pub(crate) fn away_layer(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let away = self.away.as_ref()?;
        let rows = away.lines.iter().enumerate().map(|(i, line)| {
            let terminal = line.terminal.clone();
            div()
                .id(SharedString::from(format!("away-line-{i}")))
                .children(crate::probe::mark(&format!("away-line-{i}")))
                .relative()
                .flex()
                .gap(px(crate::tokens::space::S))
                .px(px(crate::tokens::space::S))
                .py(px(6.))
                .rounded(px(4.))
                .cursor_pointer()
                .hover(|d| d.bg(color("panelRaised")))
                .child(self.rpg.icon(match line.marker {
                    Marker::Question => "quest-question.png",
                    Marker::Attention => "attention-marker.png",
                    Marker::Reply => "speech-bubble.png",
                    Marker::Spending => "money-bag.png",
                    Marker::Notice => "quest-scroll.png",
                }))
                .child(
                    div()
                        .flex_none()
                        .min_w(px(120.))
                        .text_color(color(if line.needs_you { "gold" } else { "text" }))
                        .child(line.name.clone()),
                )
                .child(div().min_w_0().text_color(color("textSecondary")).child(line.text.clone()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.close_away(window, cx);
                    this.open_terminal(&terminal, window, cx);
                }))
        });
        let card = div()
            .id("away-card")
            .track_focus(&self.away_focus)
            .w(px(640.))
            .max_h(px(520.))
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .p(px(crate::tokens::space::L))
            .bg(color("panel"))
            .border_1()
            .border_color(color("gold"))
            .rounded(px(6.))
            .child(
                div()
                    .text_size(px(crate::tokens::text::SECTION))
                    .text_color(color("gold"))
                    .child(format!("While you were away · {}", away::away_for(away.gone_ms))),
            )
            .child(div().id("away-lines").flex().flex_col().overflow_y_scroll().children(rows))
            .child(
                div().flex().justify_end().child(
                    crate::panels::button("away-close".into(), "Got it".into())
                        .children(crate::probe::mark("away-close"))
                        .on_click(cx.listener(|this, _, window, cx| this.close_away(window, cx))),
                ),
            );
        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_start()
                .justify_center()
                .pt(px(90.))
                .bg(gpui::hsla(0., 0., 0., 0.35))
                // Nothing under the card is clicked, scrolled or hovered while it is open.
                .occlude()
                .on_mouse_down(gpui::MouseButton::Left, cx.listener(|this, _, window, cx| this.close_away(window, cx)))
                .child(card.on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())),
        )
    }
}

/// How long since the last keyboard or mouse input to this Mac, in seconds: away from the desk, asleep or
/// locked, with the app in front all the while.
#[cfg(target_os = "macos")]
pub(crate) fn idle_seconds() -> f64 {
    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventSourceSecondsSinceLastEventType(source: i32, event_type: u32) -> f64;
    }
    // kCGEventSourceStateHIDSystemState, kCGAnyInputEventType
    unsafe { CGEventSourceSecondsSinceLastEventType(1, u32::MAX) }
}

#[cfg(not(target_os = "macos"))]
pub(crate) fn idle_seconds() -> f64 {
    0.
}
