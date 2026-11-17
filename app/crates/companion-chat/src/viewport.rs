//! Fixed-height row windowing; scroll geometry stays independent of rendered elements.
use std::ops::Range;

#[derive(Default)]
pub struct RowOffsets(Vec<f64>);

impl RowOffsets {
    pub fn new(heights: impl IntoIterator<Item = f64>) -> Self {
        let mut offsets = vec![0.0];
        for height in heights {
            offsets.push(offsets.last().unwrap() + height.max(0.0));
        }
        Self(offsets)
    }

    pub fn total(&self) -> f64 {
        self.0.last().copied().unwrap_or(0.0)
    }

    pub fn offset(&self, row: usize) -> f64 {
        self.0.get(row).copied().unwrap_or(self.total())
    }

    pub fn visible(&self, top: f64, height: f64, overscan: f64) -> Range<usize> {
        let count = self.0.len().saturating_sub(1);
        let start = self.0.partition_point(|&y| y <= (top - overscan).max(0.0)).saturating_sub(1).min(count);
        let end = self.0.partition_point(|&y| y < top + height + overscan).min(count);
        start..end.max(start)
    }
}

/// Bottom-anchor a reply portrait within both its message and the visible list.
/// Scrolling toward older text lifts it until it reaches the message's top.
pub fn portrait_top(message_height: f64, portrait_height: f64, viewport_bottom: f64) -> f64 {
    (viewport_bottom - portrait_height).clamp(0., (message_height - portrait_height).max(0.))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portrait_tracks_visible_bottom_without_leaving_its_reply() {
        assert_eq!(portrait_top(1000., 180., 1200.), 820.);
        assert_eq!(portrait_top(1000., 180., 600.), 420.);
        assert_eq!(portrait_top(1000., 180., 200.), 20.);
        assert_eq!(portrait_top(1000., 180., 100.), 0.);
        assert_eq!(portrait_top(1000., 180., -50.), 0.);
        assert_eq!(portrait_top(100., 180., 600.), 0.);
    }

    #[test]
    fn window_preserves_full_scroll_extent_and_includes_partial_rows() {
        let rows = RowOffsets::new([20., 1000., 30., 50.]);
        let visible = rows.visible(900., 140., 0.);
        assert_eq!(visible, 1..3);
        assert_eq!(rows.offset(visible.start), 20.);
        assert_eq!(rows.total() - rows.offset(visible.end), 50.);
        assert_eq!(rows.visible(1090., 100., 0.), 3..4);
        assert_eq!(RowOffsets::default().visible(0., 100., 100.), 0..0);
    }

    #[test]
    fn large_history_renders_a_bounded_window() {
        let rows = RowOffsets::new(std::iter::repeat_n(100., 10000));
        for top in [0., 10000., 999400.] {
            let visible = rows.visible(top, 600., 300.);
            assert!(visible.len() <= 12);
            assert!(rows.offset(visible.start) <= top);
            assert!(rows.offset(visible.end) >= top + 600.);
        }
    }
}
