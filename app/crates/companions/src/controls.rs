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
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    Plain,
    /// The one of several that is on: a mode, a filter.
    Chosen,
    /// The answer the row leads with, in the app's gold.
    Primary,
    /// The answer the row leads with, in a colour of its own (a waifu's), under white words.
    Fill(gpui::Rgba),
}

/// A flat button with words on it, one line high. For one that shows an icon, give it no words and
/// pass it to `ui::icon_only`. It takes no keyboard focus by itself: where the keyboard reaches
/// buttons (a chat), the view gives it a tab stop.
pub fn flat(id: impl Into<SharedString>, label: impl Into<SharedString>) -> Stateful<Div> {
    flat_toned(id, label, Tone::Plain)
}

pub fn flat_toned(id: impl Into<SharedString>, label: impl Into<SharedString>, tone: Tone) -> Stateful<Div> {
    let label = label.into();
    let words = (!label.is_empty()).then(|| label.clone());
    base(id, label, tone).flex_none().h(px(COMPACT)).justify_center().whitespace_nowrap().children(words)
}

/// A flat button whose words may run long (an answer with its explanation, a message's first
/// lines): as wide as its place allows, and as high as its words need.
pub fn flat_block(id: impl Into<SharedString>, label: impl Into<SharedString>, tone: Tone) -> Stateful<Div> {
    let label = label.into();
    base(id, label.clone(), tone).min_w_0().min_h(px(COMPACT)).py(px(crate::tokens::space::XS)).child(div().min_w_0().child(label))
}

fn base(id: impl Into<SharedString>, label: SharedString, tone: Tone) -> Stateful<Div> {
    let (edge, fill, ink) = match tone {
        Tone::Plain => (hex(0x6a607b), hex(0x262233), hex(0xe9e6f0)),
        Tone::Chosen => (hex(crate::GOLD), hex(0x4a4430), hex(crate::GOLD)),
        Tone::Primary => (hex(crate::GOLD), hex(crate::GOLD), hex(0x171b1b)),
        Tone::Fill(colour) => (colour, colour, hex(0xffffff)),
    };
    div()
        .id(id.into())
        .role(gpui::Role::Button)
        .aria_label(label)
        .px(px(crate::tokens::space::S))
        .flex()
        .items_center()
        .gap(px(crate::tokens::space::XS))
        .rounded(px(4.))
        .border_1()
        .border_color(edge)
        .bg(fill)
        .text_color(ink)
        .text_size(px(crate::tokens::text::BODY))
        .font_family(crate::tokens::UI_FONT)
        .cursor_pointer()
        // A plain button lights up under the pointer; one that already says something by its fill keeps it.
        .hover(move |d| if tone == Tone::Plain { d.border_color(hex(0xeee0ad)).bg(hex(0x322d3d)) } else { d.border_color(hex(0xf3e7ca)) })
        .focus(|d| d.border_color(hex(0xeee0ad)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}

/// Marks a button as one that ends or removes something: its words in the error red. It also
/// stands apart from its neighbours, by `DANGER_GAP` before it or a rule above it.
pub fn danger(button: Stateful<Div>) -> Stateful<Div> {
    button.text_color(hex(crate::tokens::ERROR))
}
/// The space before a button that ends or removes something, in a row of buttons.
pub const DANGER_GAP: f32 = crate::tokens::space::L;

/// What a button with a sign for a label (×, −, ⧉) does: said to a pointer that rests on it, and to
/// a screen reader in place of the sign.
pub fn hint(button: Stateful<Div>, says: &'static str) -> Stateful<Div> {
    button.aria_label(says).tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(says).build(w, cx))
}
