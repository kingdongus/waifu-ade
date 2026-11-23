//! Marking text with the mouse across a view's lines, as in a terminal: what is marked is copied when the
//! button comes up. A view lists its lines in reading order (`set_lines`), draws each through `record`
//! so that it can be hit, and passes its pointer's presses, moves and releases on.
use gpui::{Bounds, Pixels, Point, StyledText, TextLayout, div, prelude::*, px};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

/// A place in the text: a line's key and a byte in it.
pub type Spot = (String, usize);

/// Where a line shows, clipped, and where its text starts: set while painting.
type Shown = Rc<Cell<Option<(Bounds<Pixels>, Point<Pixels>)>>>;

struct Drawn {
    key: String,
    len: usize,
    layout: TextLayout,
    /// Where the line shows (clipped by scrolling boxes), and where its text starts.
    bounds: Shown,
}

/// The shading of marked text.
pub fn shade() -> gpui::Hsla {
    gpui::rgba(0x7aa2f766).into()
}

#[derive(Default)]
pub struct TextSelect {
    drawn: Rc<RefCell<Vec<Drawn>>>,
    order: Rc<HashMap<String, usize>>,
    lines: Vec<(String, String)>,
    sel: Option<(Spot, Spot)>,
    selecting: bool,
}

/// What the drawing of one frame needs from the selection, to be moved into a list's item closure.
#[derive(Clone)]
pub struct Frame {
    drawn: Rc<RefCell<Vec<Drawn>>>,
    order: Rc<HashMap<String, usize>>,
    sel: Option<(Spot, Spot)>,
}

fn range(order: &HashMap<String, usize>, sel: &Option<(Spot, Spot)>, key: &str, len: usize) -> Option<Range<usize>> {
    let ((ka, ia), (kb, ib)) = sel.as_ref()?;
    let (oa, ob, here) = (*order.get(ka)?, *order.get(kb)?, *order.get(key)?);
    let ((oa, ia), (ob, ib)) = if (oa, *ia) <= (ob, *ib) { ((oa, *ia), (ob, *ib)) } else { ((ob, *ib), (oa, *ia)) };
    if here < oa || here > ob {
        return None;
    }
    let start = if here == oa { ia.min(len) } else { 0 };
    let end = if here == ob { ib.min(len) } else { len };
    (start < end).then_some(start..end)
}

impl TextSelect {
    /// The view's selectable lines in reading order, each a key and its text as drawn. A selection whose ends
    /// are gone is dropped.
    pub fn set_lines(&mut self, lines: Vec<(String, String)>) {
        self.order = Rc::new(lines.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect());
        self.lines = lines;
        if self.sel.as_ref().is_some_and(|((a, _), (b, _))| !self.order.contains_key(a) || !self.order.contains_key(b)) {
            self.sel = None;
            self.selecting = false;
        }
    }
    /// Starts a frame: the lines it draws are recorded again.
    pub fn frame(&self) -> Frame {
        self.drawn.borrow_mut().clear();
        Frame { drawn: self.drawn.clone(), order: self.order.clone(), sel: self.sel.clone() }
    }
    fn spot_at(&self, p: Point<Pixels>, nearest: bool) -> Option<Spot> {
        let lines = self.drawn.borrow();
        let mut best: Option<(f32, Spot)> = None;
        for l in lines.iter() {
            let Some((b, origin)) = l.bounds.get() else { continue };
            // The layout keeps the place it was measured at, which in a list is not always where it shows:
            // the pointer is taken relative to where the line was painted.
            let at = |p: Point<Pixels>| {
                // The layout keeps the place it was measured at: the pointer is taken relative to where the
                // line was painted, and to the middle of the row it is on, since a point on the edge between
                // two rows finds neither.
                let (lb, lh) = (l.layout.bounds(), l.layout.line_height());
                let rows = (lb.size.height / lh).round().max(1.);
                let row = ((p.y - origin.y) / lh).floor().clamp(0., rows - 1.);
                let local = gpui::point(p.x - origin.x + lb.origin.x, lb.origin.y + lh * (row + 0.5));
                let i = l.layout.index_for_position(local).unwrap_or_else(|i| i).min(l.len);
                // Past the middle of the character under the pointer: the place after it.
                let text = l.layout.text();
                let next = text.get(i..).and_then(|t| t.chars().next()).map(|c| i + c.len_utf8());
                match (next, l.layout.position_for_index(i)) {
                    (Some(n), Some(a)) => match l.layout.position_for_index(n) {
                        Some(b) if b.y == a.y && local.x > (a.x + b.x) / 2. => n.min(l.len),
                        _ => i,
                    },
                    _ => i,
                }
            };
            if b.contains(&p) {
                return Some((l.key.clone(), at(p)));
            }
            if nearest {
                let (top, bottom, y) = (f32::from(b.top()), f32::from(b.bottom()), f32::from(p.y));
                let (d, i) = if y < top {
                    (top - y, 0)
                } else if y > bottom {
                    (y - bottom, l.len)
                } else {
                    (0.0, at(p))
                };
                if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, (l.key.clone(), i)));
                }
            }
        }
        best.map(|(_, s)| s)
    }
    /// A press: on text, it starts marking from there (true); elsewhere it lets go of what was marked.
    pub fn press(&mut self, p: Point<Pixels>) -> bool {
        match self.spot_at(p, false) {
            Some(at) => {
                self.sel = Some((at.clone(), at));
                self.selecting = true;
                true
            }
            None => {
                self.selecting = false;
                self.sel.take().is_some()
            }
        }
    }
    /// The pointer moved with the button down: the marking follows it. True when it changed.
    pub fn drag(&mut self, p: Point<Pixels>) -> bool {
        if !self.selecting {
            return false;
        }
        let (Some((from, to)), Some(now)) = (self.sel.clone(), self.spot_at(p, true)) else { return false };
        if to == now {
            return false;
        }
        self.sel = Some((from, now));
        true
    }
    /// The button came up: what was marked, to be copied. A click marks nothing.
    pub fn release(&mut self) -> Option<String> {
        if !std::mem::take(&mut self.selecting) {
            return None;
        }
        if self.sel.as_ref().is_some_and(|(a, b)| a == b) {
            self.sel = None;
            return None;
        }
        self.text()
    }
    /// The marked text, lines joined by newlines.
    pub fn text(&self) -> Option<String> {
        let parts: Vec<&str> =
            self.lines.iter().filter_map(|(key, text)| range(&self.order, &self.sel, key, text.len()).and_then(|r| text.get(r))).collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }
    pub fn active(&self) -> bool {
        self.sel.is_some()
    }
    /// Text is being marked: the button is down.
    pub fn selecting(&self) -> bool {
        self.selecting
    }
}

impl Frame {
    /// The marked bytes of the line `key`, `len` bytes long.
    pub fn range(&self, key: &str, len: usize) -> Option<Range<usize>> {
        range(&self.order, &self.sel, key, len)
    }
    /// Draws a line's laid-out text and records where it is, so that a press or a drag can find it. The text
    /// must be the line's text as given to `set_lines`.
    pub fn record(&self, key: String, text: StyledText, len: usize) -> gpui::Div {
        let bounds = Rc::new(Cell::new(None));
        self.drawn.borrow_mut().push(Drawn { key, len, layout: text.layout().clone(), bounds: bounds.clone() });
        div().relative().min_w_0().child(text).child(
            gpui::canvas(
                |_, _, _| (),
                // Measured while painting, where scrolling boxes clip: what is out of view is not hit.
                move |b: Bounds<Pixels>, _, window, _| {
                    let shown = b.intersect(&window.content_mask().bounds);
                    bounds.set((shown.size.width > px(0.) && shown.size.height > px(0.)).then_some((shown, b.origin)));
                    if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed)
                        && shown.contains(&b.center())
                        && let Ok(mut t) = crate::TEXT_SPOTS.lock()
                    {
                        t.push((f32::from(b.left()), f32::from(b.top()), f32::from(b.right()), f32::from(b.bottom())));
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .size_full(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_selection_runs_from_its_first_spot_to_its_last_in_reading_order() {
        let mut t = TextSelect::default();
        t.set_lines(vec![("a".into(), "hello".into()), ("b".into(), "big".into()), ("c".into(), "world".into())]);
        t.sel = Some((("c".into(), 3), ("a".into(), 2)));
        assert_eq!(t.text().as_deref(), Some("llo\nbig\nwor"), "dragged upwards: the same text");
        let f = t.frame();
        assert_eq!(f.range("b", 3), Some(0..3));
        assert_eq!(f.range("a", 5), Some(2..5));
        t.set_lines(vec![("a".into(), "hello".into())]);
        assert!(!t.active(), "an end that went takes the selection with it");
    }
}
