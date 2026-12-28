//! Text in a chat as something to select, copy, follow as a link or examine.
use super::{ChatLink, ChatView, DrawnLine, Piece, Spot};
use gpui::prelude::*;
use gpui::{AnyElement, ClipboardItem, Context, Hsla, MouseButton, SharedString, div, px};
use serde_json::Value;
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;
use std::time::Instant;

impl ChatView {
    pub(super) fn follow_link(&mut self, link: &ChatLink, cx: &mut Context<Self>) {
        match link {
            ChatLink::Url(url) => crate::open_link(url, cx),
            ChatLink::SessionFile(label) => self.examine(label, "open", cx),
        }
    }

    /// A file reference clicked: `companion-examine` opens it as text, or
    /// reveals it in Finder, after checking it belongs to this session; its answer shows as a notice.
    pub(super) fn examine(&mut self, label: &str, mode: &str, cx: &mut Context<Self>) {
        let Some(spawn) = self.term_info(cx).1 else {
            self.notice = Some(("This waifu's session is gone.".into(), Instant::now()));
            cx.notify();
            return;
        };
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            println!("examine: {label} {mode}");
            return;
        }
        let args = vec![self.terminal.clone(), spawn, label.to_string(), mode.to_string()];
        let task = cx
            .background_executor()
            .spawn(async move { crate::helpers::run_helper(&companion_state::waifu_home(), "companion-examine", &args) });
        self.notice = Some(("Opening…".into(), Instant::now()));
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                let text = match result {
                    Ok(v) => v.get("notice").and_then(Value::as_str).unwrap_or("Opened").to_string(),
                    Err(e) => e,
                };
                v.notice = Some((text, Instant::now()));
                cx.notify();
            });
        })
        .detach();
    }

    /// A line of selectable text: one laid-out run of `pieces` in `family` (wrapping in its box), recorded
    /// for hit-testing, with the selection's part of it shaded.
    pub(super) fn text_line(&self, key: String, pieces: Vec<Piece>, family: &str, cx: &mut Context<Self>) -> AnyElement {
        let text: String = pieces.iter().map(|p| p.s.as_str()).collect();
        let sel = self.sel_range(&key, text.len());
        let f: gpui::Font = gpui::font(SharedString::from(family.to_string()));
        let shade: Hsla = gpui::rgba(0x7aa2f766).into();
        let mut runs: Vec<gpui::TextRun> = vec![];
        let mut links = vec![];
        let mut at = 0;
        for p in &pieces {
            let end = at + p.s.len();
            if let Some(url) = &p.link {
                links.push((at..end, url.clone()));
            }
            // Split the piece where the selection starts and ends inside it.
            let mut cuts = vec![at, end];
            if let Some(r) = &sel {
                cuts.extend([r.start, r.end].into_iter().filter(|c| *c > at && *c < end));
            }
            cuts.sort_unstable();
            cuts.dedup();
            for w in cuts.windows(2) {
                let selected = sel.as_ref().is_some_and(|r| w[0] >= r.start && w[1] <= r.end && r.start < r.end);
                runs.push(gpui::TextRun {
                    len: w[1] - w[0],
                    font: f.clone(),
                    color: p.color,
                    background_color: selected.then_some(shade),
                    underline: p.underline.then_some(gpui::UnderlineStyle { thickness: px(1.), color: Some(p.color), wavy: false }),
                    strikethrough: None,
                });
            }
            at = end;
        }
        let shown: SharedString = if text.is_empty() { " ".into() } else { text.clone().into() };
        let styled =
            if text.is_empty() { gpui::StyledText::new(shown.clone()) } else { gpui::StyledText::new(shown.clone()).with_runs(runs) };
        let bounds = Rc::new(Cell::new(None));
        let layout = styled.layout().clone();
        let link_starts: Vec<(usize, String)> = links.iter().map(|(r, url)| (r.start, url.destination().to_owned())).collect();
        self.drawn.borrow_mut().push(DrawnLine { key, text: text.into(), layout: layout.clone(), bounds: bounds.clone(), links });
        div()
            .relative()
            .min_w_0()
            // A press on a link opens it (and nothing else); elsewhere it starts a selection.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|v, ev: &gpui::MouseDownEvent, window, cx| {
                    let Some(at) = v.spot_at(ev.position, false) else { return };
                    // Keys then reach this chat (⌘C copies the selection; typing goes to the message field).
                    v.focus_input(window, cx);
                    if let Some(url) = v.link_at(&at) {
                        cx.stop_propagation();
                        v.follow_link(&url, cx);
                        return;
                    }
                    v.pressed_text = true;
                    v.sel = Some((at.clone(), at));
                    v.selecting = true;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|v, ev: &gpui::MouseDownEvent, _, cx| {
                    if let Some(url) = v.spot_at(ev.position, false).and_then(|at| v.link_at(&at)) {
                        cx.stop_propagation();
                        v.copy_link(url.destination().to_owned(), cx);
                    }
                }),
            )
            .when(pieces.iter().any(|p| p.link.is_some()), |d| d.cursor_pointer())
            .child(styled)
            .child(
                gpui::canvas(
                    |_, _, _| (),
                    // Measured while painting: only then do scrolling boxes clip (what is scrolled out of
                    // view, such as a code line out of its block, is not hit).
                    move |b: gpui::Bounds<gpui::Pixels>, _, window, _| {
                        let shown = b.intersect(&window.content_mask().bounds);
                        bounds.set((shown.size.width > px(0.) && shown.size.height > px(0.)).then_some(shown));
                        // The self-test clicks and drags here: where the lines and their links are.
                        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
                            if shown.contains(&b.center())
                                && let Ok(mut t) = crate::TEXT_SPOTS.lock()
                            {
                                t.push((f32::from(b.left()), f32::from(b.top()), f32::from(b.right()), f32::from(b.bottom())));
                            }
                            for (start, url) in &link_starts {
                                if let (Some(p), Ok(mut s)) = (layout.position_for_index(*start), crate::LINK_SPOTS.lock()) {
                                    let at = gpui::point(p.x + px(4.), p.y + layout.line_height() / 2.0);
                                    if shown.contains(&at) {
                                        s.push((f32::from(at.x), f32::from(at.y), url.clone()));
                                    }
                                }
                            }
                        }
                    },
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
            .into_any_element()
    }

    /// The selected bytes of the line `key` (`len` bytes long), if the selection reaches it.
    pub(super) fn sel_range(&self, key: &str, len: usize) -> Option<Range<usize>> {
        let ((ka, ia), (kb, ib)) = self.sel.as_ref()?;
        let order = |k: &str| self.sel_order.get(k).copied();
        let (oa, ob, here) = (order(ka)?, order(kb)?, order(key)?);
        let ((oa, ia), (ob, ib)) = if (oa, *ia) <= (ob, *ib) { ((oa, *ia), (ob, *ib)) } else { ((ob, *ib), (oa, *ia)) };
        if here < oa || here > ob {
            return None;
        }
        let start = if here == oa { ia.min(len) } else { 0 };
        let end = if here == ob { ib.min(len) } else { len };
        (start < end).then_some(start..end)
    }

    /// The place in the text under `p`: on a line, or (while dragging) the nearest line's start or end.
    pub(super) fn spot_at(&self, p: gpui::Point<gpui::Pixels>, nearest: bool) -> Option<Spot> {
        let lines = self.drawn.borrow();
        let mut best: Option<(f32, Spot)> = None;
        for l in lines.iter() {
            let Some(b) = l.bounds.get() else { continue };
            if b.contains(&p) {
                let i = l.layout.index_for_position(p).unwrap_or_else(|i| i).min(l.text.len());
                return Some((l.key.clone(), i));
            }
            if nearest {
                let (top, bottom) = (f32::from(b.top()), f32::from(b.bottom()));
                let y = f32::from(p.y);
                let (d, i) = if y < top {
                    (top - y, 0)
                } else if y > bottom {
                    (y - bottom, l.text.len())
                } else {
                    (0.0, l.layout.index_for_position(p).unwrap_or_else(|i| i).min(l.text.len()))
                };
                if best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, (l.key.clone(), i)));
                }
            }
        }
        best.map(|(_, s)| s)
    }

    /// Copies the chat's selected text, if any (the self-test prints it instead).
    /// A right-click on a link copies where it goes.
    pub(super) fn copy_link(&mut self, url: String, cx: &mut Context<Self>) {
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            println!("copied: {url:?}");
        } else {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(url));
        }
        self.notice = Some(("Link copied".into(), Instant::now()));
        cx.notify();
    }

    pub(super) fn copy_selection(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(text) = self.selected_text() else { return false };
        if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            println!("copied: {text:?}");
        } else {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
        }
        self.notice = Some(("Copied".into(), Instant::now()));
        cx.notify();
        true
    }

    pub(super) fn end_selecting(&mut self, cx: &mut Context<Self>) {
        if !self.selecting {
            return;
        }
        self.selecting = false;
        if self.sel.as_ref().is_some_and(|(a, b)| a == b) {
            self.sel = None; // a click, not a drag
        }
        // What was marked is copied at once, as a terminal does it: there is no second step to forget.
        if self.sel.is_some() {
            self.copy_selection(cx);
        }
        cx.notify();
    }

    /// The link at a place in the text, if any.
    pub(super) fn link_at(&self, at: &Spot) -> Option<ChatLink> {
        let lines = self.drawn.borrow();
        let line = lines.iter().find(|l| l.key == at.0)?;
        line.links.iter().find(|(r, _)| r.contains(&at.1)).map(|(_, url)| url.clone())
    }

    /// The selected text, lines joined by newlines.
    pub(super) fn selected_text(&self) -> Option<String> {
        let parts: Vec<String> = self
            .selection_lines
            .iter()
            .filter_map(|(key, text)| self.sel_range(key, text.len()).and_then(|r| text.get(r).map(str::to_string)))
            .collect();
        (!parts.is_empty()).then(|| parts.join("\n"))
    }

    pub(super) fn copy(&mut self, id: &str, cx: &mut Context<Self>) {
        if let Some(it) = self.items.iter().find(|i| i.id == id) {
            cx.write_to_clipboard(ClipboardItem::new_string(it.raw.clone().unwrap_or_else(|| it.text.clone())));
            self.notice = Some(("Copied".into(), Instant::now()));
            cx.notify();
        }
    }
}
