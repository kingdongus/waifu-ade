//! Buttons. The app has two looks, each for a kind of place, and each look has one maker:
//!
//! - **Flat** (`flat`): a thin bordered box, for the places where the user reads and types (a chat,
//!   the tab bar, a floating window's title bar, a toast). It stays out of the way.
//! - **Panel**: the stone-framed button of the panels, menus and cards (`panels::button`,
//!   `RpgUi::button`, `MenuView::button`). Those share `PAD_X`, `PAD_Y` and `DEFAULT`.
//!
//! An icon stands in for a label through `ui::icon_only`, on a button of either look.

use crate::ui::hex;
use gpui::{Div, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful, StatefulInteractiveElement, Styled, div, px};

/// The height of a flat button, and of anything else that sits in a row with one.
pub const COMPACT: f32 = 28.;
/// The least height of a panel's button.
pub const DEFAULT: f32 = 36.;
/// A panel button's padding left and right, and above and below.
pub const PAD_X: f32 = crate::tokens::space::M;
pub const PAD_Y: f32 = crate::tokens::space::S;

/// What a flat button says about itself by its colours.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// The one of several that is on: a mode, a filter.
    Chosen,
    /// The answer the row leads with.
    Primary,
}

/// A flat button with words on it. For one that shows an icon, give it no words and pass it to
/// `ui::icon_only`.
pub fn flat(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    flat_toned(id, label, Tone::Plain)
}

pub fn flat_toned(id: impl Into<SharedString>, label: impl Into<SharedString>, tone: Tone) -> Stateful<Div> {
    let label = label.into();
    let (edge, fill, ink) = match tone {
        Tone::Plain => (0x6a607b, 0x262233, 0xe9e6f0),
        Tone::Chosen => (crate::GOLD, 0x4a4430, crate::GOLD),
        Tone::Primary => (crate::GOLD, crate::GOLD, 0x171b1b),
    };
    div()
        .id(id.into())
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .tab_index(0)
        .flex_none()
        .h(px(COMPACT))
        .px(px(crate::tokens::space::S))
        .flex()
        .items_center()
        .justify_center()
        .gap(px(crate::tokens::space::XS))
        .rounded(px(4.))
        .border_1()
        .border_color(hex(edge))
        .bg(hex(fill))
        .text_color(hex(ink))
        .text_size(px(crate::tokens::text::BODY))
        .font_family(crate::tokens::UI_FONT)
        .whitespace_nowrap()
        .cursor_pointer()
        .hover(move |d| if tone == Tone::Plain { d.border_color(hex(0xeee0ad)).bg(hex(0x322d3d)) } else { d.border_color(hex(0xf3e7ca)) })
        .focus(|d| d.border_color(hex(0xeee0ad)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(label)
}

/// What a button with a sign for a label (×, −, ⧉) does, for a pointer that rests on it.
pub fn hint(button: Stateful<Div>, says: &'static str) -> Stateful<Div> {
    button.tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(says).build(w, cx))
}
