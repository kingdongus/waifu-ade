//! Companions painted straight into the frame. An element costs GPUI style, layout and hit-test
//! bookkeeping (about 6 µs each); a companion was some fifteen of them, a hundred companions most
//! of a frame. Here a clearing's companions are a list of things to paint (rasters, outline
//! rings), one list of hit areas and, for the whole field, one list of labels: a handful of
//! elements however many companions there are.
use crate::hub::{BG, HubEvent, HubView, pixels};
use crate::ui::hex;
use companion_hub::world::Member;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, BorderStyle, Bounds, ContentMask, CursorStyle, DispatchPhase, Hitbox, HitboxBehavior, Hsla, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, SharedString, TextAlign, TextRun, WeakEntity, Window, canvas, div, fill, point,
    px, quad, size,
};
use std::rc::Rc;

/// One thing to paint, placed in its clearing's box (logical pixels).
pub(super) enum Paint {
    Quad(pixels::Quad),
    /// A rounded outline: `[left, top, width, height]`.
    Ring {
        rect: [f64; 4],
        radius: f64,
        width: f64,
        color: Hsla,
    },
}

/// What a companion adds to its clearing, in drawing order. Most of it is painted; the few
/// things that are elements of their own (Ubermode's aura and sparks) keep their place between.
pub(super) enum Item {
    Paint(Paint),
    Element(AnyElement),
}

/// Where a companion answers the pointer.
pub(super) struct Hit {
    /// `[left, top, width, height]` in the clearing's box.
    pub rect: [f64; 4],
    pub key: String,
    pub member: Member,
}

/// A companion's name and adjacent status indicator, in the field's coordinates (already scaled).
pub(super) struct Label {
    /// The left edge and width of the column the label is centred in, and its top.
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub name: SharedString,
    pub name_color: Hsla,
    pub status: SharedString,
    pub status_color: Hsla,
}

fn rect(origin: gpui::Point<Pixels>, r: [f64; 4]) -> Bounds<Pixels> {
    Bounds::new(point(origin.x + px(r[0] as f32), origin.y + px(r[1] as f32)), size(px(r[2] as f32), px(r[3] as f32)))
}

fn paint_all(paints: &[Paint], origin: gpui::Point<Pixels>, window: &mut Window) {
    for paint in paints {
        match paint {
            Paint::Quad(quad) => quad.paint(origin, window),
            Paint::Ring { rect: r, radius, width, color } => {
                window.paint_quad(quad(
                    rect(origin, *r),
                    px(*radius as f32),
                    gpui::transparent_black(),
                    px(*width as f32),
                    *color,
                    BorderStyle::default(),
                ));
            }
        }
    }
}

/// A clearing's items as elements filling it: each run of paints is one canvas, and the elements
/// among them stay where they are in the order.
pub(super) fn layers(items: Vec<Item>) -> Vec<AnyElement> {
    let mut out = vec![];
    let mut run: Vec<Paint> = vec![];
    let flush = |run: &mut Vec<Paint>, out: &mut Vec<AnyElement>| {
        if run.is_empty() {
            return;
        }
        let paints = std::mem::take(run);
        out.push(
            canvas(|_, _, _| (), move |bounds, _, window, _| paint_all(&paints, bounds.origin, window))
                .absolute()
                .size_full()
                .into_any_element(),
        );
    };
    for item in items {
        match item {
            Item::Paint(paint) => run.push(paint),
            Item::Element(element) => {
                flush(&mut run, &mut out);
                out.push(element);
            }
        }
    }
    flush(&mut run, &mut out);
    out
}

/// The topmost of the hit areas under the pointer: the companion drawn last.
fn over(hits: &[(Hitbox, String, Member)], window: &Window) -> Option<usize> {
    hits.iter().rposition(|(hitbox, _, _)| hitbox.is_hovered(window))
}

/// A clearing's hit areas: hover, a press that starts a carry, a click that opens the chat, the
/// other button for the menu. `hovered` is the companion of this clearing the Hub believed
/// hovered when the frame was built; if the drawing finds otherwise (a companion walked out from
/// under a still pointer), the Hub is told.
pub(super) fn hit_layer(hits: Vec<Hit>, hovered: Option<String>, rank: usize, hub: WeakEntity<HubView>) -> AnyElement {
    if hits.is_empty() {
        return div().into_any_element();
    }
    canvas(
        move |bounds, window, _| {
            hits.into_iter()
                .map(|hit| (window.insert_hitbox(rect(bounds.origin, hit.rect), HitboxBehavior::Normal), hit.key, hit.member))
                .collect::<Vec<_>>()
        },
        move |_, hits, window, cx| {
            for (hitbox, _, _) in &hits {
                window.set_cursor_style(CursorStyle::PointingHand, hitbox);
            }
            let hits = Rc::new(hits);
            let hover = {
                let (hits, hub) = (hits.clone(), hub.clone());
                move |window: &Window, cx: &mut App| {
                    let now = over(&hits, window).map(|i| hits[i].1.as_str());
                    let at = window.mouse_position();
                    let at = (f32::from(at.x), f32::from(at.y));
                    let _ = hub.update(cx, |h, cx| {
                        if h.gestures.hover_among(hits.iter().map(|(_, key, _)| key.as_str()), now, at, rank) {
                            h.redraw(cx);
                        }
                    });
                }
            };
            if over(&hits, window).map(|i| hits[i].1.as_str()) != hovered.as_deref() {
                let hover = hover.clone();
                window.defer(cx, move |window, cx| hover(window, cx));
            }
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    hover(window, cx);
                }
            });
            let (down_hits, down_hub) = (hits.clone(), hub.clone());
            window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble {
                    return;
                }
                let Some(i) = over(&down_hits, window) else { return };
                let (_, key, member) = &down_hits[i];
                match ev.button {
                    // Shift+click picks the waifu for an action on several (or puts it back): no chat, no carry.
                    MouseButton::Left if ev.modifiers.shift => {
                        cx.stop_propagation();
                        let _ = down_hub.update(cx, |h, cx| h.toggle_pick(key, cx));
                    }
                    MouseButton::Left => {
                        cx.stop_propagation();
                        let at = (f32::from(ev.position.x), f32::from(ev.position.y));
                        let _ = down_hub.update(cx, |h, _| h.press_companion(key, at));
                    }
                    MouseButton::Right => {
                        cx.stop_propagation();
                        let _ = down_hub.update(cx, |h, cx| {
                            h.gestures.drop_carry();
                            cx.emit(HubEvent::Menu(member.clone(), ev.position));
                        });
                    }
                    _ => {}
                }
            });
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left {
                    return;
                }
                let released_on = over(&hits, window).map(|i| hits[i].1.as_str());
                let _ = hub.update(cx, |h, cx| {
                    // A click is a press and a release on the same companion. The press may have
                    // been on a companion of another clearing: that clearing's layer answers.
                    // A companion that was carried is being set down, not clicked (whether or not
                    // the release has been taken in yet).
                    let carried = hits.iter().any(|(_, key, _)| h.gestures.carrying(key));
                    let Some(pressed) = h.gestures.pressed_for_click(hits.iter().map(|(_, key, _)| key.as_str())) else { return };
                    if released_on == Some(pressed.as_str())
                        && !carried
                        && h.gestures.click_opens(&pressed)
                        && let Some((_, _, member)) = hits.iter().find(|(_, key, _)| *key == pressed)
                    {
                        cx.emit(HubEvent::Open(member.clone()));
                    }
                });
            });
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}

/// Every companion's label in one element over the field: the name in its plate colour and the
/// status icon beside it on one dark ground, centred under the sprite.
pub(super) fn label_layer(labels: Vec<Label>, zoom: f64) -> AnyElement {
    if labels.is_empty() {
        return div().into_any_element();
    }
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let style = window.text_style();
            let font = style.font();
            let ground: Hsla = hex(BG).into();
            let gap = px((2. * zoom) as f32);
            let seen = window.content_mask().bounds;
            for label in &labels {
                // A label outside the window is not shaped, let alone painted.
                let half = (label.width * 1.5).max(label.status.len() as f64 * 10. * zoom / 2.);
                let reach = Bounds::new(
                    point(bounds.origin.x + px((label.left + label.width / 2. - half) as f32), bounds.origin.y + px(label.top as f32)),
                    size(px((half * 2.) as f32), px((40. * zoom.max(1.)) as f32)),
                );
                if !reach.intersects(&seen) {
                    continue;
                }
                // Boxes sit on whole device pixels, as laid-out boxes do.
                let d = window.scale_factor();
                let snap = |v: Pixels| px((f32::from(v) * d).round() / d);
                let left = bounds.origin.x + px(label.left as f32);
                let width = px(label.width as f32);
                let top = snap(bounds.origin.y + px(label.top as f32));
                let font_size = px((11. * zoom) as f32);
                let mut line_style = style.clone();
                line_style.font_size = font_size.into();
                let line_height = line_style.line_height_in_pixels(window.rem_size());
                let shape = |text: &SharedString, color| {
                    window.text_system().shape_line(
                        text.clone(),
                        font_size,
                        &[TextRun {
                            len: text.len(),
                            font: font.clone(),
                            color,
                            background_color: None,
                            underline: None,
                            strikethrough: None,
                        }],
                        None,
                    )
                };
                let name = shape(&label.name, label.name_color);
                let indicator = shape(&label.status, label.status_color);
                let icon_width = indicator.width.ceil();
                let name_width = name.width.ceil().min((width - icon_width - gap).max(px(0.)));
                let shown = name_width + gap + icon_width;
                let box_ = Bounds::new(point(snap(left + (width - shown) / 2.), top), size(shown, snap(line_height)));
                window.paint_quad(fill(box_, ground));
                let name_box = Bounds::new(box_.origin, size(name_width, box_.size.height));
                window.with_content_mask(Some(ContentMask { bounds: name_box }), |window| {
                    let _ = name.paint(name_box.origin, line_height, TextAlign::Left, None, window, cx);
                });
                let icon_origin = point(box_.origin.x + name_width + gap, top);
                let _ = indicator.paint(icon_origin, line_height, TextAlign::Left, None, window, cx);
            }
        },
    )
    .absolute()
    .size_full()
    .into_any_element()
}
