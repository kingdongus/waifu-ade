//! Bottom-menu motion, independent of the Hub's camera and world layout.
use gpui::{App, FocusHandle, Window};
use std::{cell::Cell, rc::Rc, time::Instant};

pub struct MenuDock {
    pub focus: FocusHandle,
    pub items: Vec<FocusHandle>,
    pub scroll: gpui::ScrollHandle,
    pub height: Rc<Cell<f32>>,
    pub toggle_at: Rc<Cell<Option<(f64, f64)>>>,
    settled: f32,
    slide: Option<(Instant, f32, f32)>,
}

impl MenuDock {
    pub fn new(collapsed: bool, cx: &App) -> Self {
        Self {
            focus: cx.focus_handle(),
            items: (0..crate::PanelKind::ALL.len()).map(|_| cx.focus_handle()).collect(),
            scroll: gpui::ScrollHandle::new(),
            height: Rc::new(Cell::new(64.)),
            toggle_at: Rc::new(Cell::new(None)),
            settled: if collapsed { 1. } else { 0. },
            slide: None,
        }
    }

    /// How much of the dock's height is on screen now.
    pub fn visible_height(&self) -> f32 {
        visible(self.height.get(), self.fraction())
    }

    pub fn fraction(&self) -> f32 {
        self.slide.map_or(self.settled, |(started, from, to)| {
            let t = (started.elapsed().as_secs_f32() / 0.22).min(1.);
            from + (to - from) * (1. - (1. - t).powi(3))
        })
    }

    pub fn toggle(&mut self, collapsed: bool, reduced: bool) {
        let from = self.fraction();
        self.settled = if collapsed { 1. } else { 0. };
        self.slide = (!reduced).then(|| (Instant::now(), from, self.settled));
    }

    pub fn advance(&mut self, window: &Window, reduced: bool) -> f32 {
        if reduced || self.slide.is_some_and(|(started, _, _)| started.elapsed().as_secs_f32() >= 0.22) {
            self.slide = None;
        }
        if self.slide.is_some() {
            window.request_animation_frame();
        }
        self.fraction()
    }
}

/// The part of a dock `height` tall that is on screen when it is slid `hidden` of the way out
/// (0: all of it shows; 1: none).
fn visible(height: f32, hidden: f32) -> f32 {
    height * (1. - hidden)
}

#[cfg(test)]
mod tests {
    use super::visible;

    #[test]
    fn a_dock_shows_what_is_not_slid_away() {
        assert_eq!(visible(128., 0.), 128.);
        assert_eq!(visible(128., 0.5), 64.);
        assert_eq!(visible(128., 1.), 0.);
    }
}
