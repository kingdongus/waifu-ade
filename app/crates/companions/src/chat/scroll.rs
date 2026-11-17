//! Where the reader is in the list: following the newest message, or reading above it.
use super::ChatView;
use gpui::{Context, px};

/// Whether the reader has left the bottom of the list. Where the list is cannot say: it is near
/// the bottom both for a reader resting there and for one who has just begun to scroll up, and
/// following the bottom for the second undoes the scroll.
#[derive(Default)]
pub(super) struct Reader {
    /// Scrolled towards older lines and not come back since.
    pub(super) away: bool,
    /// Scrolled towards newer lines since the last draw: back, if that reached the bottom.
    pub(super) came_down: bool,
}

impl Reader {
    /// The wheel moved the list by `dy` pixels (positive towards older lines).
    pub(super) fn scrolled(&mut self, dy: f32) {
        if dy > 0. {
            *self = Reader { away: true, came_down: false };
        } else if dy < 0. {
            self.came_down = true;
        }
    }

    /// At a draw, with whether the list is near its last line: a reader who scrolled down to
    /// there is back.
    pub(super) fn settle(&mut self, near_end: bool) {
        if std::mem::take(&mut self.came_down) && near_end {
            self.away = false;
        }
    }
}

impl ChatView {
    /// Self-test: scrolls to the oldest lines, as a reader going back would.
    pub fn scroll_to_top(&mut self, cx: &mut Context<Self>) {
        self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        cx.notify();
    }

    /// Shows the newest lines (the chat was opened, or "Jump to bottom" was clicked).
    pub fn jump_to_bottom(&mut self, cx: &mut Context<Self>) {
        self.stick = true;
        self.unseen = 0;
        cx.notify();
    }

    /// The list is at or near its last line (as of the last layout; true while nothing scrolls).
    pub(super) fn at_bottom(&self) -> bool {
        let (offset, max) = (f32::from(self.scroll.offset().y), f32::from(self.scroll.max_offset().y));
        -offset >= max - 48.0
    }

    /// The reader is at the bottom and has not begun to leave it: new lines are followed and
    /// none count as unseen.
    pub(super) fn following(&self) -> bool {
        !self.reader.away && self.at_bottom()
    }
}
