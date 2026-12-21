//! Shared drawing helpers: colours, the pixel-art window frame, portraits.

use gpui::{
    AnyElement, Div, Hsla, InteractiveElement, IntoElement, ParentElement, Rgba, SharedString, Stateful, StatefulInteractiveElement,
    Styled, div, img, px,
};
use std::path::{Path, PathBuf};

pub fn hex(rgb: u32) -> Rgba {
    gpui::rgb(rgb)
}

/// `#RRGGBB` → colour (white when unreadable).
pub fn parse_hex(s: &str) -> Rgba {
    gpui::rgb(u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0xffffff))
}

pub fn hsla(s: &str) -> Hsla {
    parse_hex(s).into()
}

/// A quiet, legible label for the harness actually bound to a companion session.
pub fn harness_badge(agent: &str) -> Option<Div> {
    let label = match agent {
        "" => return None,
        "claude" => "Claude",
        "codex" => "Codex",
        "opencode" => "OpenCode",
        "antigravity" => "Antigravity",
        other => other,
    };
    Some(
        div()
            .flex_none()
            .px(px(6.))
            .py(px(1.))
            .rounded(px(3.))
            .border_1()
            .border_color(hex(crate::EDGE))
            .bg(hex(crate::PANEL))
            .font_family(crate::tokens::UI_FONT)
            .text_size(px(crate::tokens::text::CAPTION))
            .text_color(hex(crate::DIM))
            .whitespace_nowrap()
            .child(label.to_string()),
    )
}

/// The actions a waifu's controls offer everywhere, each with one icon (`scripts/build-action-icons.ts`).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ActionIcon {
    Terminal,
    Chat,
    Locate,
    Rest,
    Dismiss,
    /// Open what a signal links to.
    Link,
    /// Clear a signal, close a thing.
    Clear,
    /// Look something up.
    Search,
    /// Attach files.
    Attach,
    /// Locked: nothing dismisses this waifu.
    Lock,
    /// Not locked.
    Unlock,
    /// A folded group (a chevron to the right) and an open one (pointing down).
    Folded,
    Unfolded,
}

/// An action's icon at its drawn size, 16 px. The files' paths are made once.
pub fn action_icon(icon: ActionIcon) -> AnyElement {
    use ActionIcon::*;
    const ALL: [ActionIcon; 13] = [Terminal, Chat, Locate, Rest, Dismiss, Link, Clear, Search, Attach, Lock, Unlock, Folded, Unfolded];
    let file = |icon| match icon {
        Terminal => "action_terminal",
        Chat => "action_chat",
        Locate => "action_locate",
        Rest => "action_rest",
        Dismiss => "action_dismiss",
        Link => "action_link",
        Clear => "close",
        Search => "search",
        Attach => "action_attach",
        Lock => "action_lock",
        Unlock => "action_unlock",
        Folded => "action_folded",
        Unfolded => "action_unfolded",
    };
    static PATHS: std::sync::OnceLock<Vec<(ActionIcon, std::sync::Arc<Path>)>> = std::sync::OnceLock::new();
    let paths = PATHS.get_or_init(|| {
        ALL.iter()
            .map(|icon| (*icon, std::sync::Arc::from(repo().join(format!("app/assets/ui/sprites/icons/{}_16.png", file(*icon))))))
            .collect()
    });
    match paths.iter().find(|(known, _)| *known == icon) {
        Some((_, path)) => img(path.clone()).size(px(16.)).flex_none().into_any_element(),
        None => div().size(px(16.)).flex_none().into_any_element(),
    }
}

/// Turns a button made with an empty label into an icon button: `name` is what a screen reader says
/// and what shows when the pointer rests on it. For the actions that repeat on every waifu; a
/// decision, and anything that ends a session, keeps its words.
pub fn icon_only(button: Stateful<Div>, icon: ActionIcon, name: impl Into<SharedString>) -> Stateful<Div> {
    let name = name.into();
    let tip = name.clone();
    // The empty label and the icon share one centred line, whatever the button's own layout is.
    button
        .flex()
        .items_center()
        .justify_center()
        .role(gpui::Role::Button)
        .aria_label(name)
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tip.clone()).build(w, cx))
        .child(div().relative().flex().items_center().justify_center().child(action_icon(icon)))
}

/// What is always true about a view (how a figure is counted, what a list leaves out) is said when
/// asked for, not on every visit: a small sign that shows the words to a pointer and reads them to a
/// screen reader.
pub fn info(id: impl Into<SharedString>, words: impl Into<SharedString>) -> Stateful<Div> {
    let words = words.into();
    let said = words.clone();
    div()
        .id(id.into())
        // A note with its words for a screen reader, and a stop for the keyboard, which reads it there.
        .role(gpui::Role::Note)
        .tab_index(0)
        .flex_none()
        .px(px(4.))
        .text_size(px(crate::tokens::text::BODY))
        .text_color(hex(crate::DIM))
        .aria_label(words)
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(said.clone()).build(w, cx))
        .child("ⓘ")
}

/// The frame's colours.
#[derive(Clone, Copy)]
pub struct Frame {
    pub fill: Rgba,
    pub light: Rgba,
    pub dark: Rgba,
    pub outside: Rgba,
}

/// An RPG window: dark outer rule, light inner rule, fill, and cut corners. `u` is one frame pixel.
pub fn pixel_frame(inner: impl IntoElement, f: Frame) -> Div {
    let u = px(2.);
    let notch = || div().absolute().w(u).h(u).bg(f.outside);
    div()
        .relative()
        .flex()
        .size_full()
        .min_w_0()
        .bg(f.dark)
        .p(u)
        .child(div().flex().size_full().min_w_0().bg(f.light).p(u).child(div().flex().size_full().min_w_0().bg(f.fill).child(inner)))
        .child(notch().top_0().left_0())
        .child(notch().top_0().right_0())
        .child(notch().bottom_0().left_0())
        .child(notch().bottom_0().right_0())
}

/// The folder that holds `app/assets`: `COMPANION_REPO`, else the app bundle's
/// `Contents/Resources` (scripts/bundle-app.sh copies the assets there), else the checkout this
/// binary was built from.
pub fn repo() -> PathBuf {
    if let Ok(p) = std::env::var("COMPANION_REPO") {
        return PathBuf::from(p);
    }
    if let Some(resources) =
        std::env::current_exe().ok().and_then(|exe| exe.parent().and_then(Path::parent).map(|contents| contents.join("Resources")))
        && resources.join("app/assets/roster.json").is_file()
    {
        return resources;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

static PACK_ASSETS: std::sync::OnceLock<std::collections::HashMap<String, PathBuf>> = std::sync::OnceLock::new();

/// Which waifus come from a pack, and that pack's `build/` folder (companion_state::packs). Set once at startup.
pub fn register_pack_assets(assets: std::collections::HashMap<String, PathBuf>) {
    let _ = PACK_ASSETS.set(assets);
}

/// The folder laid out like `app/assets` that holds a waifu's portraits and walking frames.
fn assets_of(repo: &Path, character: &str) -> PathBuf {
    PACK_ASSETS.get().and_then(|m| m.get(character)).cloned().unwrap_or_else(|| repo.join("app/assets"))
}

pub fn portrait_path(repo: &Path, character: &str, state: &str, small: bool) -> PathBuf {
    let file = if small { format!("{state}.sm.png") } else { format!("{state}.png") };
    assets_of(repo, character).join("portraits").join(character).join(file)
}

/// One walking frame: `frame` is `<direction>-<n>`, with `-hover` for the outlined one.
pub fn walk_path(repo: &Path, character: &str, frame: &str) -> PathBuf {
    assets_of(repo, character).join("walks").join(character).join(format!("{frame}.png"))
}

/// One portrait image filling a square of `side` px.
pub fn portrait(repo: &Path, character: &str, state: &str, side: f32, small: bool) -> AnyElement {
    img(portrait_path(repo, character, state, small)).size(px(side)).into_any_element()
}

/// The Ubermode rune, in the plaque's tint and glow, prepared once.
fn uber_rune_image(repo: &Path) -> Option<std::sync::Arc<gpui::RenderImage>> {
    static ICON: std::sync::OnceLock<Option<std::sync::Arc<gpui::RenderImage>>> = std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        let mut source = image::open(repo.join("app/assets/uber/ui/awake_sigil.png")).ok()?.into_rgba8();
        for p in source.pixels_mut() {
            p[0] = 0xf0;
            p[1] = 0xdf;
            p[2] = 0xc2;
        }
        let mut glow = image::imageops::blur(&source, 2.);
        image::imageops::overlay(&mut glow, &source, 0, 0);
        for p in glow.pixels_mut() {
            p.0.swap(0, 2);
        }
        Some(std::sync::Arc::new(gpui::RenderImage::new(vec![image::Frame::new(glow)])))
    })
    .clone()
}

/// The Ubermode rune as a sign of `side` pixels: bright when Ubermode is on, faint when it is off.
pub fn uber_rune(repo: &Path, side: f32, on: bool) -> Option<gpui::Div> {
    uber_rune_image(repo).map(|icon| div().flex_none().opacity(if on { 1. } else { 0.4 }).child(img(icon).size(px(side))))
}

/// The Ubermode button every waifu's controls have: the rune in a button of the common size, lit while it is on.
pub fn uber_button(id: impl Into<SharedString>, repo: &Path, on: bool) -> Stateful<Div> {
    let said = if on { "Ubermode on · click to turn off" } else { "Ubermode off · click to turn on" };
    use gpui::prelude::FluentBuilder;
    crate::controls::flat(id, "")
        .aria_label(said)
        .when(on, |d| d.bg(hex(0x542b3b)).border_color(hex(crate::chat::UBER_EDGE)))
        .children(uber_rune(repo, 16., on))
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(said).build(w, cx))
}

/// A waifu's lock toggle on a flat button (a chat's bar, open or folded): the closed padlock, lit, while
/// nothing may dismiss her.
pub fn lock_button(button: Stateful<Div>, locked: bool) -> Stateful<Div> {
    use gpui::prelude::FluentBuilder;
    let (icon, said) = if locked { (ActionIcon::Lock, "Locked - cannot be dismissed") } else { (ActionIcon::Unlock, "Not locked") };
    icon_only(button, icon, said).when(locked, |d| d.bg(hex(0x4a4430)).border_color(hex(crate::GOLD)))
}

/// Dismiss on a flat button (a chat's bar, open or folded): it ends the session, so it keeps its word, in
/// red, and stands apart from its neighbours. Locked, it is greyed and says why; the caller then gives it
/// no click.
pub fn dismiss_button(button: Stateful<Div>, locked: bool) -> Stateful<Div> {
    use gpui::prelude::FluentBuilder;
    let said = if locked { "Locked: unlock to dismiss" } else { "Dismiss: end the session, keep the worktree" };
    let gap = crate::controls::DANGER_GAP - crate::tokens::space::S;
    let button = button
        .ml(px(gap))
        .mr(px(gap))
        .aria_label(said)
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(said).build(w, cx))
        .child(div().when(locked, |d| d.opacity(0.4)).child(action_icon(ActionIcon::Dismiss)))
        .child("Dismiss");
    if locked { button.text_color(hex(crate::DIM)).cursor_default() } else { crate::controls::danger(button) }
}
