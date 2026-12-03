//! The rows of a chat: a message of yours or of another waifu, a reply with its portrait, and the lines of text in them.
use super::{ChatView, Metrics, Piece, UI_FONT, item_stub, now_ms};
use crate::ui::{Frame, hex, hsla, parse_hex, portrait};
use companion_chat::extras::Character;
use companion_chat::layout::{self, Line, Row, Seg};
use companion_chat::portrait::{FaceInputs, face_word, portrait_state};
use companion_chat::{colors, defaults, fx, text};
use companion_state::{Face, Item, ItemKind};
use gpui::prelude::*;
use gpui::{AnyElement, App, ClipboardItem, Context, Hsla, MouseButton, SharedString, div, img, px};
use std::path::PathBuf;
use std::time::Instant;

/// The id of a message of yours that is still on its way: this and its place in the queue.
pub(super) const PENDING: &str = "pending-";

/// Whether the row is a message of yours that is still on its way.
pub(super) fn is_pending(r: &Row) -> bool {
    r.item.starts_with(PENDING)
}

/// Such a row's place in the queue of unsent messages, if its id says one.
pub(super) fn pending_index(r: &Row) -> Option<usize> {
    r.item.strip_prefix(PENDING)?.parse().ok()
}

/// A row's box: as wide as the chat, as tall as the row was laid out.
pub(super) fn column(r: &Row, inner: gpui::Div) -> gpui::Div {
    div().w_full().flex_none().flex().justify_start().h(px(r.height as f32)).child(inner)
}

/// How large the sender's face beside a relayed message is: the bubble may be as wide as `you_width`
/// allows (plus its padding), and the face goes beside it only where the column has room for both.
pub(super) fn sender_face(side: f64, column_w: f64, you_width: f64) -> Option<f64> {
    let face = if side > 100. { 96. } else { 36. };
    (column_w >= you_width + 28. + 8. + face).then_some(face)
}

/// A separator between days: its label between two rules.
pub(super) fn row_separator(r: &Row, m: &Metrics) -> AnyElement {
    column(
        r,
        div()
            .w(px(m.column_w as f32))
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::S))
            .justify_center()
            .text_size(px(crate::tokens::text::BODY))
            .text_color(hex(colors::OFF))
            .font_family(UI_FONT)
            .child(r.label.clone().unwrap_or_default()),
    )
    .into_any_element()
}

impl ChatView {
    /// One row of the chat: a day's separator, a message of yours, or a reply.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn row(
        &self,
        r: &Row,
        cid: &str,
        ch: &Character,
        m: &Metrics,
        frame: Frame,
        face: Face,
        viewport_bottom: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if r.sep {
            return row_separator(r, m);
        }
        let item = self.items.iter().find(|i| i.id == r.item);
        if item.is_some_and(|i| i.kind == ItemKind::You) || is_pending(r) {
            return self.row_yours(r, item, ch, m, frame, cx);
        }
        self.row_reply(r, item, cid, ch, m, frame, face, viewport_bottom, cx)
    }

    /// A message of yours (or one still on its way, `pending`): a bubble on the right, with the
    /// sender's face when a companion sent it for you.
    pub(super) fn row_yours(
        &self,
        r: &Row,
        item: Option<&Item>,
        _ch: &Character,
        m: &Metrics,
        _frame: Frame,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let pending = is_pending(r);
        let it = item.cloned().unwrap_or_else(|| item_stub(ItemKind::You, &r.item, ""));
        let attachments = if pending {
            pending_index(r).and_then(|i| self.pending.get(i)).map(|p| p.attachments.clone()).unwrap_or_default()
        } else {
            it.attachments.clone().unwrap_or_default()
        };
        let measured = r
            .lines
            .iter()
            .map(|l| {
                l.segs
                    .iter()
                    .map(|s| {
                        s.s.chars()
                            .map(|c| self.glyphs.get(&(UI_FONT.into(), (m.small * 100.) as u32, c)).copied().unwrap_or(9.))
                            .sum::<f64>()
                    })
                    .sum::<f64>()
                    + l.indent
            })
            .fold(0., f64::max);
        let bubble_width = (measured + 28.).max(if attachments.is_empty() { 100. } else { 180. }).min(m.you_width + 28.);
        let mut bubble = div()
            .w(px(bubble_width as f32))
            .flex_none()
            .flex()
            .flex_col()
            .px(px(14.))
            .py(px(10.))
            .rounded(px(5.))
            .bg(hex(0x30283f))
            .text_size(px(crate::tokens::text::READING))
            .line_height(px(24.))
            .font_family(UI_FONT)
            .text_color(hex(0xe9e6f0));
        if !attachments.is_empty() {
            let per_row = attachments.len().min(text::IMAGES_PER_ROW);
            let side = (bubble_width as f32 / per_row as f32 - 8.).min(96.);
            for chunk in attachments.chunks(text::IMAGES_PER_ROW) {
                bubble = bubble.child(div().h(px(text::IMAGE_ROW_H as f32)).flex().gap(px(crate::tokens::space::XS)).children(
                    chunk.iter().map(|a| {
                        div()
                            .id(SharedString::from(format!("image-{}-{}", r.item, a.path)))
                            .tab_index(0)
                            .role(gpui::Role::Button)
                            .aria_label("Open attached image")
                            .cursor_pointer()
                            // A square cell the whole image fits inside. Without a square aspect of its own,
                            // `img` takes the picture's aspect and a tall one grows over the text below.
                            .size(px(side))
                            .flex_none()
                            .overflow_hidden()
                            .child(img(PathBuf::from(&a.path)).size(px(side)).aspect_square().object_fit(gpui::ObjectFit::Contain))
                            .on_click(cx.listener({
                                let path = a.path.clone();
                                move |v, _, _, cx| {
                                    v.image_preview = Some(path.clone());
                                    cx.notify();
                                }
                            }))
                    }),
                ));
            }
        }
        for (n, l) in r.lines.iter().enumerate() {
            bubble = bubble.child(div().h(px(l.h as f32)).pl(px(l.indent as f32)).whitespace_nowrap().child(self.text_line(
                format!("{}#{n}", r.item),
                vec![Piece { s: l.segs.iter().map(|g| g.s.as_str()).collect(), color: hex(0xe9e6f0).into(), underline: false, link: None }],
                UI_FONT,
                cx,
            )));
        }
        // Who it is from: the waifu who sent it, in her colour and with her face beside the bubble; another
        // session by its name or terminal; otherwise you.
        let sender = self.sender_character(&it);
        let label = match (&it.sender, sender) {
            (_, Some(ch)) => ch.name.clone(),
            (Some(s), None) => s.name.clone().unwrap_or_else(|| format!("From {}", s.terminal)),
            (None, None) => "You".into(),
        };
        let label_color = sender.map_or(hex(0xb4acc2), |ch| parse_hex(&ch.plate));
        let sender_id = it.sender.as_ref().and_then(|s| s.character.as_deref()).unwrap_or_default();
        let face = sender.zip(sender_face(m.side, m.column_w, m.you_width)).map(|(ch, side)| {
            div()
                .id(SharedString::from(format!("sender-face-{}", r.item)))
                .flex_none()
                .size(px(side as f32))
                .border_1()
                .border_color(parse_hex(&ch.plate))
                .bg(hex(colors::WELL))
                .overflow_hidden()
                .child(portrait(&self.repo, sender_id, "idle", side as f32 - 2., true))
        });
        // Who, and when: the time it was sent (with its day when that is not today).
        let label = div()
            .h(px(26.))
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::S))
            .text_size(px(crate::tokens::text::BODY))
            .child(div().text_color(label_color).child(label))
            .children(self.sent_at(&it, pending));
        let actions = (!pending).then(|| self.message_actions(&it, cx));
        // A message with its sender's face: the face stands at one place for every such message, at the left of
        // the room the widest bubble takes, and the bubble begins beside it, so that faces line up down the chat
        // whatever each message's length. A message of your own stays at the right edge.
        let inner = match (face, sender_face(m.side, m.column_w, m.you_width)) {
            (Some(face), Some(side)) => div()
                .w(px((side + 8. + m.you_width + 28.) as f32))
                .flex()
                .flex_col()
                .items_start()
                .child(label.pl(px(side as f32 + 8.)))
                // The buttons stay under the bubble they belong to, however tall the face beside it.
                .child(
                    div()
                        .flex()
                        .flex_none()
                        .items_start()
                        .gap(px(crate::tokens::space::S))
                        .child(face)
                        .child(div().flex().flex_col().items_start().child(bubble).children(actions)),
                ),
            (face, _) => div().flex().flex_col().items_end().child(label).child(
                div()
                    .flex()
                    .flex_none()
                    .items_start()
                    .gap(px(crate::tokens::space::S))
                    .children(face)
                    .child(div().flex().flex_col().items_end().child(bubble).children(actions)),
            ),
        };
        div()
            .id(SharedString::from(format!("row-{}", r.item)))
            .h(px(r.height as f32))
            .flex_none()
            .w_full()
            .flex()
            .justify_center()
            .child(div().w(px(m.column_w as f32)).flex().flex_col().items_end().gap(px(0.)).child(inner))
            .into_any_element()
    }

    /// When a message was sent, for the line that names its sender: "14:03", or "Nov 6, 14:03" on another
    /// day. Nothing for a row that is not a message yet (one on its way, the row that says a reply is due).
    fn sent_at(&self, it: &Item, not_yet: bool) -> Option<gpui::Div> {
        (!not_yet && it.ts > 0).then(|| {
            div()
                .text_size(px(crate::tokens::text::CAPTION))
                .text_color(hex(colors::OFF))
                .whitespace_nowrap()
                .child(companion_chat::time::turn_label(it.ts, now_ms(), self.utc_offset))
        })
    }

    /// A reply: her portrait, the text box with its effects and links, and what she is doing.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn row_reply(
        &self,
        r: &Row,
        item: Option<&Item>,
        cid: &str,
        ch: &Character,
        m: &Metrics,
        _frame: Frame,
        face: Face,
        _viewport_bottom: f64,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // Her reply.
        let temporary = r.item == "reply-indicator";
        let it = item.cloned().unwrap_or_else(|| item_stub(ItemKind::Say, &r.item, ""));
        let typing = self.typing_id.as_deref() == Some(&r.item);
        let lines = if typing { layout::visible_rich(&r.lines, self.revealed) } else { r.lines.clone() };
        let plate_light = fx::lighten(&ch.plate, 0.45);
        // Words with an effect (a wave, a shake, a rainbow, a pulse) move while the chat may move, and only a row
        // that has some asks for the frames: a chat of plain text is drawn once.
        let has_fx = lines.iter().any(|l| l.segs.iter().any(|sg| sg.k.as_deref() == Some("fx")));
        let fx_t = (has_fx && !temporary && self.animates(cx)).then_some(self.tick_n as f64 * defaults::TICK_MS);
        if fx_t.is_some() {
            self.moving.set(true);
        }
        let mut letter = 0usize;
        let size = m.size;
        // Links open in the browser: their targets are found again in the message as written.
        let raw = it.raw.clone().unwrap_or_else(|| it.text.clone());
        let color_of = |sg: &Seg| -> Hsla {
            match sg.k.as_deref() {
                Some("code") => hex(colors::CODE).into(),
                Some("link") => hex(colors::LINK).into(),
                Some("bold" | "head") => hsla(&plate_light),
                Some("stage") => hex(colors::DIM).into(),
                Some("marker") => hsla(&ch.plate),
                _ => hex(colors::TEXT).into(),
            }
        };
        let this = cx.entity().downgrade();
        let seg = |sg: &Seg, letter: &mut usize| -> AnyElement {
            let color = color_of(sg);
            if sg.k.as_deref() == Some("fx") {
                let name = sg.fx.as_deref().unwrap_or("");
                if name == "pulse" {
                    return div()
                        .flex_none()
                        .whitespace_nowrap()
                        .text_color(hsla(&plate_light))
                        .opacity(fx::pulse_opacity(fx_t) as f32)
                        .child(sg.s.clone())
                        .into_any_element();
                }
                return div()
                    .flex()
                    .flex_none()
                    .children(sg.s.chars().map(|c| {
                        let l = fx::letter(name, *letter, fx_t, size);
                        *letter += 1;
                        let col = l.color.as_deref().map(hsla).unwrap_or(hsla(&plate_light));
                        div()
                            .flex_none()
                            .relative()
                            .top(px(l.dy as f32))
                            .left(px(l.dx as f32))
                            .text_color(col)
                            .whitespace_nowrap()
                            .child(c.to_string())
                    }))
                    .into_any_element();
            }
            let el = div().flex_none().whitespace_nowrap().text_color(color).child(sg.s.clone());
            if sg.k.as_deref() != Some("link") {
                return el.into_any_element();
            }
            let el = el.underline();
            match companion_chat::links::link_target(&sg.s, &raw).and_then(|t| companion_chat::links::resolve(&t)) {
                Some(url) => {
                    let spot = crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed).then(|| {
                        let url = url.clone();
                        gpui::canvas(
                            |_, _, _| (),
                            // While painting, when scrolling boxes clip: only a link in view is recorded.
                            move |b: gpui::Bounds<gpui::Pixels>, _, window, _| {
                                if window.content_mask().bounds.contains(&b.center())
                                    && let Ok(mut s) = crate::LINK_SPOTS.lock()
                                {
                                    s.push((f32::from(b.center().x), f32::from(b.center().y), url.clone()));
                                }
                            },
                        )
                        .absolute()
                        .top_0()
                        .left_0()
                        .size_full()
                    });
                    let (this, copied) = (this.clone(), url.clone());
                    el.relative()
                        .cursor_pointer()
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.stop_propagation();
                            crate::open_link(&url, cx);
                        })
                        // A right-click copies where it goes.
                        .on_mouse_down(MouseButton::Right, move |_, _, cx| {
                            cx.stop_propagation();
                            let _ = this.update(cx, |v, cx| v.copy_link(copied.clone(), cx));
                        })
                        .children(spot)
                        .into_any_element()
                }
                None => el.into_any_element(),
            }
        };
        let live = temporary || self.latest_id.as_deref() == Some(&r.item);
        // While she works, her newest row moves, and only that one: an emitter goes round its portrait, and
        // where the row only says that a reply is due, its words rise and fall in a wave. With that row
        // shown, her last reply above it is an older row.
        let newest = if self.indicator_shown { temporary } else { live };
        let working = (newest && face == Face::Working && self.animates(cx)).then_some(self.tick_n as f64 * defaults::TICK_MS);
        if working.is_some() {
            self.moving.set(true);
        }
        // The busy row moves more the longer the turn runs (`busy`): the words, the emitter, the portrait.
        let motion = companion_chat::busy::motion(companion_chat::busy::stage(self.indicator_step.filter(|_| temporary).unwrap_or(0)));
        let mut body = div().flex().flex_col().w_full();
        // One line of words can move; a wrapped one stays as it is laid out.
        match (working.filter(|_| temporary), lines.as_slice()) {
            (Some(t), [only]) => {
                let words: String = only.segs.iter().map(|sg| sg.s.as_str()).collect::<String>().replace('*', "");
                body = body.child(
                    div()
                        .h(px(only.h as f32))
                        .pl(px(only.indent as f32))
                        .flex()
                        .items_center()
                        .font_family(m.family.clone())
                        .text_size(px(m.size as f32))
                        .text_color(hex(colors::DIM))
                        .children(words.chars().enumerate().map(|(i, c)| {
                            let l = companion_chat::busy::letter(&motion, i, t, size, &ch.plate);
                            let letter = div()
                                .flex_none()
                                .relative()
                                .left(px(l.dx as f32))
                                .top(px(l.dy as f32))
                                .whitespace_nowrap()
                                .child(c.to_string());
                            match l.color {
                                Some(color) => letter.text_color(parse_hex(&color)),
                                None => letter,
                            }
                        })),
                );
            }
            _ => {
                for (n, l) in lines.iter().enumerate() {
                    body = body.child(self.line(l, n, &it, m, &seg, &color_of, &mut letter, cx));
                }
            }
        }
        // Her mouth moves beside the reply she is giving, which is her last reply also while the row that says
        // more is due stands under it; that row's portrait works, and does not talk.
        let talks = live && !temporary && self.talking_until > now_ms();
        let portrait = self.bordered_portrait(
            if it.character.is_empty() { cid } else { &it.character },
            ch,
            if newest { face } else { Face::Idle },
            m.side as f32,
            (newest || talks) && !cx.reduce_motion(),
            talks,
        );
        let text = div()
            .flex_none()
            .w(px(m.box_w as f32))
            .min_w_0()
            .flex()
            .flex_col()
            .text_size(px(crate::tokens::text::READING))
            .line_height(px(24.))
            .font_family(UI_FONT)
            .child(
                div()
                    .h(px(26.))
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .text_size(px(crate::tokens::text::BODY))
                    .child(div().text_color(parse_hex(&ch.plate)).child(ch.name.clone()))
                    .children(self.sent_at(&it, temporary)),
            )
            .child(body)
            .children((!temporary).then(|| self.message_actions(&it, cx)));
        div()
            .id(SharedString::from(format!("row-{}", r.item)))
            .flex_none()
            .w_full()
            .h(px(r.height as f32))
            .flex()
            .justify_center()
            .child(
                div()
                    .w(px(m.column_w as f32))
                    .flex()
                    .items_start()
                    .gap(px(if self.size.0 > 720. { 18. } else { 12. }))
                    .child(
                        div()
                            .relative()
                            .flex_none()
                            .size(px(m.side as f32))
                            .child({
                                let (dx, dy) = working.map_or((0., 0.), |t| companion_chat::busy::tremble(&motion, t));
                                div().relative().left(px(dx as f32)).top(px(dy as f32)).child(portrait)
                            })
                            .children(working.map(|t| {
                                let (plate, light) = (parse_hex(&ch.plate), parse_hex(&plate_light));
                                // Where the motes and the steam are is decided here; the canvas only paints them. It
                                // reaches a little past the portrait, where they drift, and well above it with steam.
                                let puffs = companion_chat::busy::steam(&motion, t, m.side);
                                let reach =
                                    if puffs.is_empty() { companion_chat::thinking::REACH } else { companion_chat::busy::STEAM_REACH }
                                        as f32;
                                let (last, at) = self.emitter.get();
                                // A step back or a long pause (the chat out of view) starts from here, without a leap.
                                let since = if t >= last && t - last <= 500. { t - last } else { 0. };
                                let at = at + since * motion.lap;
                                self.emitter.set((t, at));
                                let motes = companion_chat::thinking::motes(at, m.side);
                                gpui::canvas(
                                    |_, _, _| (),
                                    move |b: gpui::Bounds<gpui::Pixels>, _, window, _| {
                                        for p in &puffs {
                                            let r = (p.size / 2.) as f32;
                                            let at = gpui::point(
                                                b.origin.x + px(reach + p.x as f32 - r),
                                                b.origin.y + px(reach + p.y as f32 - r),
                                            );
                                            let color = gpui::hsla(0.72, 0.15, 0.95, p.alpha as f32);
                                            window.paint_quad(
                                                gpui::fill(gpui::Bounds::new(at, gpui::size(px(r * 2.), px(r * 2.))), color)
                                                    .corner_radii(px(r)),
                                            );
                                        }
                                        for mote in &motes {
                                            let mut color = if mote.head { light } else { plate };
                                            color.a = mote.alpha as f32;
                                            let half = (mote.size / 2.) as f32;
                                            let at = gpui::point(
                                                b.origin.x + px(reach + mote.x as f32 - half),
                                                b.origin.y + px(reach + mote.y as f32 - half),
                                            );
                                            window.paint_quad(gpui::fill(
                                                gpui::Bounds::new(at, gpui::size(px(half * 2.), px(half * 2.))),
                                                color,
                                            ));
                                        }
                                    },
                                )
                                .absolute()
                                .top(px(-reach))
                                .left(px(-reach))
                                .size(px(m.side as f32 + 2. * reach))
                            })),
                    )
                    .child(text),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn line(
        &self,
        l: &Line,
        n: usize,
        it: &Item,
        m: &Metrics,
        seg: &dyn Fn(&Seg, &mut usize) -> AnyElement,
        color_of: &dyn Fn(&Seg) -> Hsla,
        letter: &mut usize,
        _cx: &mut Context<Self>,
    ) -> AnyElement {
        if let Some(companion_state::Block::Code { language, text }) = &l.code {
            // Lines wrap (and the block scrolls when they need more room than it has); each is selectable,
            // and Copy takes the whole block.
            let copy_text = text.clone();
            let key = format!("{}#{n}", it.id);
            // Copied says so on the button itself, so that nothing else in the chat moves.
            let copied = self.copied_code.as_ref().is_some_and(|(k, _)| k == &key);
            let copied_key = key.clone();
            return div()
                .h(px(l.h as f32))
                .w_full()
                .py(px(4.))
                .child(
                    div()
                        .size_full()
                        .flex()
                        .flex_col()
                        .bg(hex(colors::WELL))
                        .border_1()
                        .border_color(hex(colors::DARK))
                        .p(px(8.))
                        .overflow_hidden()
                        .font_family(crate::tokens::MONO)
                        .text_size(px(crate::tokens::text::EMPHASIS))
                        .line_height(px(22.))
                        .text_color(hex(colors::CODE))
                        .child(
                            div()
                                .flex_none()
                                .flex()
                                .justify_between()
                                .text_color(hex(colors::DIM))
                                .child(if language.is_empty() { "code".to_string() } else { language.clone() })
                                .child(
                                    div()
                                        .id(SharedString::from(format!("code-copy-{key}")))
                                        .relative()
                                        .tab_index(0)
                                        .role(gpui::Role::Button)
                                        .aria_label("Copy code")
                                        .px(px(6.))
                                        .cursor_pointer()
                                        .hover(|d| d.text_color(hex(colors::LIGHT)))
                                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                        .on_click(_cx.listener(move |v, _, _, cx| {
                                            if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
                                                println!("copied: {:?}", copy_text);
                                            } else {
                                                cx.write_to_clipboard(ClipboardItem::new_string(copy_text.clone()));
                                            }
                                            v.copied_code = Some((copied_key.clone(), Instant::now()));
                                            cx.notify();
                                        }))
                                        .children(crate::probe::mark("code-copy"))
                                        .when(copied, |d| d.text_color(hex(colors::LIGHT)))
                                        .child(if copied { "Copied" } else { "Copy" }),
                                ),
                        )
                        .child(
                            div()
                                .id(SharedString::from(format!("code-body-{key}")))
                                .tab_index(0)
                                .overflow_x_scroll()
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                // A trackpad swipe moves along one axis: a sideways one drifting a little up or down
                                // scrolls the block sideways only, and does not reach the chat behind it.
                                .restrict_scroll_to_axis()
                                .on_scroll({
                                    let gesture = self.code_gesture.clone();
                                    move |ev: &gpui::ScrollEvent, _, cx| {
                                        let mut delta = ev.delta.pixel_delta(px(1.));
                                        gesture.borrow_mut().filter(&mut delta, ev.touch_phase);
                                        if delta.y == px(0.) && delta.x != px(0.) {
                                            cx.stop_propagation();
                                        }
                                    }
                                })
                                .flex()
                                .flex_col()
                                // Each line as wide as its text, not the block's width: a longer one makes the block
                                // scroll sideways instead of being cut.
                                .items_start()
                                .children(text.lines().enumerate().map(|(k, t)| {
                                    let piece = Piece { s: t.to_string(), color: hex(colors::CODE).into(), underline: false, link: None };
                                    div().flex_none().whitespace_nowrap().child(self.text_line(
                                        format!("{key}#code{k}"),
                                        vec![piece],
                                        "Menlo",
                                        _cx,
                                    ))
                                })),
                        ),
                )
                .into_any_element();
        }
        if l.files.is_some() {
            let refs = self.refs.get(&it.id).cloned().unwrap_or_default();
            let cwd = self.core.read(_cx).terminal(&self.terminal).map(|t| t.cwd.clone()).unwrap_or_default();
            let more = refs.len().saturating_sub(3);
            return div()
                .h(px(l.h as f32))
                .flex()
                .flex_col()
                .font_family(UI_FONT)
                .text_size(px(crate::tokens::text::BODY))
                // The layout gives the list 24 px a line, the heading included (not the reply's line height).
                .line_height(px(24.))
                .text_color(hex(colors::LINK))
                .child(div().h(px(24.)).text_color(hex(colors::DIM)).child("Files"))
                .children(refs.iter().take(3).enumerate().map(|(i, r)| {
                    let (open, reveal) = (r.label.clone(), r.label.clone());
                    // Resolved as `companion-examine` does: `~/`, absolute, or against the session's folder.
                    let path = if let Some(rest) = r.path.strip_prefix("~/") {
                        std::path::PathBuf::from(std::env::var("HOME").unwrap_or_default()).join(rest)
                    } else {
                        std::path::Path::new(&cwd).join(&r.path)
                    };
                    let row = div().h(px(24.)).flex().items_center().gap(px(crate::tokens::space::S));
                    // Only a path known in full is checked here; otherwise the helper, which knows the
                    // session's folder, decides when it is clicked.
                    if path.is_absolute() && !path.exists() {
                        // Not written yet (an agent often names a file it is waiting for): no opening, but its
                        // folder, or the nearest one there is, opens in Finder.
                        let folder = path.ancestors().skip(1).find(|d| d.is_dir()).map(|d| d.to_string_lossy().to_string());
                        return row
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(hex(colors::DIM))
                                    // A bare name is only looked for in the session's folder: it may well be elsewhere.
                                    .child(format!(
                                        "↗ {} · {}",
                                        r.label,
                                        if r.path.contains('/') { "not there yet" } else { "not found here" }
                                    )),
                            )
                            .children(folder.map(|f| {
                                div()
                                    .id(SharedString::from(format!("file-folder-{}-{i}", it.id)))
                                    .flex_none()
                                    .text_color(hex(colors::DIM))
                                    .cursor_pointer()
                                    .hover(|d| d.text_color(hex(colors::LINK)))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                    .on_click(move |_, _, cx| {
                                        if let Some(url) = companion_chat::links::resolve(&f) {
                                            crate::open_link(&url, cx);
                                        }
                                    })
                                    .child("Open folder")
                            }));
                    }
                    row.child(
                        div()
                            .id(SharedString::from(format!("file-open-{}-{i}", it.id)))
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .cursor_pointer()
                            .hover(|d| d.underline())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(_cx.listener(move |v, _, _, cx| v.examine(&open, "open", cx)))
                            .child(format!("↗ {}", r.label)),
                    )
                    .child(
                        div()
                            .id(SharedString::from(format!("file-reveal-{}-{i}", it.id)))
                            .flex_none()
                            .text_color(hex(colors::DIM))
                            .cursor_pointer()
                            .hover(|d| d.text_color(hex(colors::LINK)))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(_cx.listener(move |v, _, _, cx| v.examine(&reveal, "reveal", cx)))
                            .child("Finder"),
                    )
                }))
                .children((more > 0).then(|| div().text_color(hex(colors::DIM)).child(format!("+{more} more"))))
                .into_any_element();
        }
        if let Some(cells) = &l.cells {
            let mut row = div().h(px(l.h as f32)).flex().items_center();
            if l.header == Some(true) {
                row = row.border_b_1().border_color(hex(colors::DARK));
            }
            for c in cells {
                row = row.child(
                    div().flex().flex_none().w(px(c.w as f32)).px(px(m.cell_pad as f32)).children(c.segs.iter().map(|g| seg(g, letter))),
                );
            }
            return row.into_any_element();
        }
        // Lines with effects keep their letters apart (they move); every other line is one run of text,
        // selectable, its links found again in the message as written.
        if l.segs.iter().any(|g| g.k.as_deref() == Some("fx")) {
            return div()
                .h(px(l.h as f32))
                .pl(px(l.indent as f32))
                .flex()
                .children(l.segs.iter().map(|g| seg(g, letter)).collect::<Vec<_>>())
                .into_any_element();
        }
        let raw = it.raw.clone().unwrap_or_else(|| it.text.clone());
        let pieces = l
            .segs
            .iter()
            .map(|g| {
                let link = (g.k.as_deref() == Some("link"))
                    .then(|| companion_chat::links::link_target(&g.s, &raw).and_then(|t| companion_chat::links::resolve(&t)))
                    .flatten();
                Piece { s: g.s.clone(), color: color_of(g), underline: g.k.as_deref() == Some("link"), link }
            })
            .collect();
        let family = m.family.clone();
        div()
            .h(px(l.h as f32))
            .pl(px(l.indent as f32))
            .flex()
            .whitespace_nowrap() // already wrapped by the layout
            .child(self.text_line(format!("{}#{n}", it.id), pieces, &family, _cx))
            .into_any_element()
    }

    /// A portrait that may move: `talks` lets her mouth go while she speaks, and at rest she blinks.
    pub(super) fn live_portrait(&self, cid: &str, ch: &Character, face: Face, side: f32, animate: bool, talks: bool) -> AnyElement {
        let state = face_word(face);
        let overlay = if animate && talks && self.talking_until > now_ms() && ch.has_frame("talk") {
            Some(if self.mouth_open { "talk" } else { "idle" })
        } else if animate && face == Face::Idle && self.blink_until.is_some() && ch.has_frame("blink") {
            Some("blink")
        } else {
            None
        };
        let mut el = div().relative().w(px(side)).h(px(side)).child(portrait(&self.repo, cid, state, side, false));
        if let Some(o) = overlay {
            el = el.child(div().absolute().top_0().left_0().child(portrait(&self.repo, cid, o, side, false)));
        }
        el.into_any_element()
    }

    pub(super) fn current_face(&self, cx: &App) -> Face {
        portrait_state(FaceInputs {
            word: self.status_word(cx).as_deref(),
            report: None,
            agent: None,
            file_status: self.file_status,
            typing: false,
            linger: self.done_until > now_ms(),
            asking: self.asking(),
        })
    }

    /// Whether this chat may move: it is in view, and motion is not reduced here or in the system.
    pub(super) fn animates(&self, cx: &App) -> bool {
        self.watched && !self.reduced_motion && !cx.reduce_motion()
    }

    pub(super) fn bordered_portrait(&self, cid: &str, ch: &Character, face: Face, side: f32, live: bool, talks: bool) -> AnyElement {
        div()
            .flex_none()
            .size(px(side))
            .border_1()
            .border_color(hex(0x675e75))
            .overflow_hidden()
            .child(self.live_portrait(cid, ch, face, side - 2., live && self.watched && !self.reduced_motion, talks))
            .into_any_element()
    }
}

#[cfg(test)]
mod sender_face_tests {
    use super::sender_face;

    #[test]
    fn a_senders_face_goes_beside_the_bubble_only_where_both_fit() {
        // A wide chat: the column is 880 at most and the bubble 82 % of it.
        assert_eq!(sender_face(132., 880., 880. * 0.82 - 28.), Some(96.));
        assert_eq!(sender_face(132., 700., 700. * 0.82 - 28.), Some(96.));
        // A narrow one has a small face, and none once the bubble takes the column.
        assert_eq!(sender_face(36., 560., 560. * 0.90 - 28.), Some(36.));
        assert_eq!(sender_face(36., 300., 300. * 0.90 - 28.), None);
    }
}
