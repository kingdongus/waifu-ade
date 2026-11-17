//! Shared drawing helpers: colours, the pixel-art window frame, portraits.

use gpui::{AnyElement, Div, Hsla, IntoElement, ParentElement, Rgba, Styled, div, img, px};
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
            .font_family("Helvetica Neue")
            .text_size(px(10.))
            .text_color(hex(crate::DIM))
            .whitespace_nowrap()
            .child(label.to_string()),
    )
}

/// The frame's colours (box.js `pixelFrame`).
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

/// Where the mod's assets live (portraits, walks, icons, fonts, `app/assets`): `COMPANION_REPO`,
/// else the app bundle's `Contents/Resources` (scripts/bundle-app.sh lays the checkout's asset
/// folders out there), else the checkout this binary was built from.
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

pub fn portrait_path(repo: &Path, character: &str, state: &str, small: bool) -> PathBuf {
    let file = if small { format!("{state}.sm.png") } else { format!("{state}.png") };
    repo.join("mod/companion/portraits").join(character).join(file)
}

/// One portrait image filling a square of `side` px.
pub fn portrait(repo: &Path, character: &str, state: &str, side: f32, small: bool) -> AnyElement {
    img(portrait_path(repo, character, state, small)).size(px(side)).into_any_element()
}
