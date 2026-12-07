//! A project's title and a worktree's pill on the field: a name until clicked, then the name and its buttons.
use super::{DIM, EDGE, GOLD, HubEvent, MAIN, MAIN_BG, MAIN_TEXT, TitleKey, debug_islands, retained};
use crate::ui::{hex, parse_hex};
use companion_hub::world::{Member, basename};
use gpui::prelude::*;
use gpui::{Div, Entity, MouseButton, MouseDownEvent, SharedString, Stateful, div, px};

/// The pill whose buttons show: a project's title, or a worktree's pill under its project (a
/// worktree can stand under two).
#[derive(Clone, PartialEq)]
pub(super) enum OpenPill {
    Title(String),
    Worktree { project: String, path: String },
}

impl OpenPill {
    pub(super) fn is_title(&self, of: &str) -> bool {
        matches!(self, OpenPill::Title(project) if project == of)
    }
    pub(super) fn is_worktree(&self, of: &str, at: &str) -> bool {
        matches!(self, OpenPill::Worktree { project, path } if project == of && path == at)
    }
}

pub(super) fn project_title(key: &TitleKey, wire: &retained::Wire) -> Div {
    let s = key.zoom;
    let u = |n: f64| px((n * s) as f32);
    // The name and its button, in the middle of the title's box. Only they take the pointer:
    // a click beside them is a click on the field, and folds the button away.
    let mut title = div().flex().min_w_0().items_center().gap(u(6.0)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    // Merged worktrees with nobody in them: a button to review them for cleanup, open or not.
    let cleanup = (key.cleanup > 0).then(|| {
        let project = key.project.clone();
        div()
            .id(SharedString::from(format!("battle-project-cleanup-{}", key.project)))
            .flex_none()
            .px(u(6.0))
            .rounded_full()
            .border(u(1.0))
            .border_color(hex(EDGE))
            .hover(|d| d.border_color(hex(GOLD)))
            .text_size(u(11.0))
            .text_color(hex(DIM))
            .whitespace_nowrap()
            .cursor_pointer()
            .relative()
            .children(crate::probe::mark(&format!("battle-project-cleanup-{}", key.project)))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::Cleanup(project.clone())))
            .child(format!("{} merged · clean up", key.cleanup))
    });
    let pill = OpenPill::Title(key.project.clone());
    let debug = debug_islands::is_debug(&key.project);
    // Closed, the name has the room the separator and the button take when open.
    let open = key.open && !debug;
    let name = div()
        .id(format!("battle-project-title-{}", key.project))
        .min_w_0()
        .max_w(u(f64::max(1.0, key.r - if open { 48.0 } else { 8.0 } - if key.cleanup > 0 { 120.0 } else { 0.0 })))
        .h(u(24.0))
        .text_size(u(18.0))
        .line_height(u(24.0))
        .text_color(hex(GOLD))
        .whitespace_nowrap()
        .overflow_hidden()
        .cursor_pointer()
        .relative()
        .children(crate::probe::mark(&format!("battle-project-title-{}", key.project)));
    // A debug island's name opens its settings; any other shows or hides its button.
    title = if debug {
        let project = key.project.clone();
        title.child(
            name.child(format!("{} ⚙", basename(&key.project)))
                .on_click(wire.emits(move |ev: &gpui::ClickEvent| HubEvent::DebugIsland(project.clone(), ev.position()))),
        )
    } else {
        title.child(name.child(basename(&key.project).to_string()).on_click(wire.toggles(pill.clone())))
    };
    title = title.children(cleanup);
    if !open {
        return div().flex().justify_center().child(title);
    }
    title = title.on_mouse_down_out(wire.closes(pill)).child(div().flex_none().w(u(1.0)).h(u(16.0)).bg(hex(EDGE)));
    if let Some(src) = &key.source {
        let (project, terminal, spawn) = (key.project.clone(), src.terminal.clone(), src.spawn.clone());
        title = title.child(
            hub_button(
                format!("battle-project-add-{}", key.project),
                if key.busy { "…" } else { "+" },
                hex(if key.busy { DIM } else { GOLD }),
                s,
            )
            .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::ProjectAdd {
                project: project.clone(),
                terminal: terminal.clone(),
                spawn: spawn.clone(),
            })),
        );
    } else {
        title = title.child(hub_button(format!("battle-project-add-{}", key.project), "+", hex(DIM), s));
    }
    div().flex().justify_center().child(title)
}

/// What a worktree's pill shows: its name and, once it is clicked, a button for its waifus'
/// portraits, and ✎, `+` and ☢ when a companion there can run them.
#[derive(Clone, PartialEq)]
pub(super) struct PillKey {
    pub(super) project: String,
    pub(super) editor: Option<(Entity<gpui_component::input::TextareaState>, Option<String>)>,
    pub(super) path: String,
    pub(super) name: String,
    pub(super) main: bool,
    pub(super) ground: String,
    pub(super) gone: bool,
    /// Its pull request: what the pill says of it and in which colour, and its page.
    pub(super) pr: Option<((String, u32), String)>,
    pub(super) source: Option<Member>,
    pub(super) add_busy: bool,
    /// Its buttons show: it was clicked, its name is being edited, or a button is busy.
    pub(super) open: bool,
    pub(super) width: f64,
    pub(super) zoom: f64,
}

pub(super) fn worktree_pill(key: &PillKey, wire: &retained::Wire) -> Div {
    let s = key.zoom;
    let u = |n: f64| px((n * s) as f32);
    let main = key.main;
    let path = key.path.clone();
    let hover_project = key.project.clone();
    let hover_path = key.path.clone();
    let open = key.open;
    let this = OpenPill::Worktree { project: key.project.clone(), path: key.path.clone() };
    // What the open pill's buttons, separator and gaps take of its width, and its pull request's number.
    let badge = key.pr.as_ref().map_or(0.0, |((label, _), _)| 6.0 + 6.5 * label.chars().count() as f64);
    let buttons = if key.source.is_some() { 161.0 } else { 93.0 } + badge;
    let mut pill = div()
        .id(SharedString::from(format!("worktree-pill-{}-{}", key.project, key.path)))
        .on_hover(wire.emits(move |hovered: &bool| HubEvent::HoverWorkspace {
            project: hover_project.clone(),
            path: hover_path.clone(),
            hovered: *hovered,
        }))
        .when(key.editor.is_some(), |pill| pill.on_mouse_down_out(wire.emits(|_: &MouseDownEvent| HubEvent::CancelRename)))
        .when(open, |pill| pill.on_mouse_down_out(wire.closes(this.clone())))
        // As tall closed as open, when its buttons give it its height.
        .min_h(u(26.0))
        .border(u(1.0))
        .border_color(gpui::transparent_black())
        .hover(|d| d.border_color(hex(GOLD)))
        .flex()
        .flex_none()
        .min_w_0()
        .max_w(u(key.width))
        .items_center()
        .gap(u(6.0))
        .px(u(8.0))
        .rounded_full()
        .bg(if main { hex(MAIN_BG) } else { parse_hex(&key.ground) })
        .when(main, |d| d.border(u(1.0)).border_color(hex(MAIN)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(if let Some((state, error)) = &key.editor {
            let cancel = wire.emits(|_: &gpui::KeyDownEvent| HubEvent::CancelRename);
            div()
                .id(SharedString::from(format!("worktree-name-editor-{}", key.path)))
                // The name being edited has the whole pill: its buttons wait until the edit is over.
                .w(u((key.width - 18.0).max(60.0)))
                .min_w_0()
                .text_size(u(12.0))
                .text_color(hex(GOLD))
                .capture_key_down(move |ev, window, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        cancel(ev, window, cx);
                    }
                })
                .child(gpui_component::input::Textarea::new(state).appearance(false))
                .when_some(error.clone(), |d, error| d.child(div().text_color(hex(0xff8b83)).child(error)))
        } else {
            div()
                .id(SharedString::from(format!("worktree-members-{}", key.path)))
                .cursor_pointer()
                .relative()
                .children(crate::probe::mark(&format!("worktree-members-{}", key.path)))
                .on_click(wire.toggles(this.clone()))
                .min_w_0()
                // Closed, the name has the room the buttons take when open.
                .max_w(u(key.width - if open { buttons } else { 18.0 + badge }))
                .text_size(u(12.0))
                .text_color(hex(if key.gone {
                    DIM
                } else if main {
                    MAIN_TEXT
                } else {
                    GOLD
                }))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(if key.gone { format!("⌂ gone · {}", key.name) } else { format!("⌂ {}", key.name) })
        })
        // Its pull request, opened in the browser on a click.
        .when_some(key.pr.clone().filter(|_| key.editor.is_none()), |pill, ((label, color), url)| {
            pill.child(
                div()
                    .id(SharedString::from(format!("worktree-pr-{}", key.path)))
                    .flex_none()
                    .text_size(u(11.0))
                    .text_color(hex(color))
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .hover(|d| d.underline())
                    .relative()
                    .children(crate::probe::mark(&format!("worktree-pr-{}", key.path)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, _, cx| {
                        if !url.is_empty() {
                            cx.open_url(&url);
                        }
                    })
                    .child(label),
            )
        });
    if !open || key.editor.is_some() {
        return div().flex().justify_center().child(pill);
    }
    // The waifus here, as portraits (what a click on the name opened before the buttons folded away).
    pill = pill.child(div().flex_none().w(u(1.0)).h(u(14.0)).bg(hex(EDGE))).child(
        hub_button(format!("battle-members-{}", key.path), "☺", hex(GOLD), s)
            .on_click(wire.emits(move |ev: &gpui::ClickEvent| HubEvent::Worktree(path.clone(), ev.position()))),
    );
    match &key.source {
        Some(src) => {
            // ✎ renames, then + and ☢, as in the Party HUD.
            let mut rename = src.clone();
            rename.name = key.name.clone();
            pill = pill.child(
                hub_button(format!("battle-rename-{}", key.path), "✎", hex(GOLD), s)
                    .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::Rename(rename.clone()))),
            );
            let (path, terminal) = (key.path.clone(), src.terminal.clone());
            pill = pill.child(
                hub_button(
                    format!("battle-add-{}", key.path),
                    if key.add_busy { "…" } else { "+" },
                    hex(if key.add_busy { DIM } else { GOLD }),
                    s,
                )
                .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::Add { worktree: path.clone(), terminal: terminal.clone() })),
            );
            let nuke = src.clone();
            pill = pill.child(
                // On the main checkout ☢ removes the project (its companions), not the folder.
                hub_button(format!("battle-nuke-{}", key.path), "☢", if main { hex(0xf0bc75) } else { parse_hex("#ff8b83") }, s)
                    .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::Nuke(nuke.clone()))),
            );
        }
        None => pill = pill.child(hub_button(format!("battle-add-{}", key.path), "+", hex(DIM), s)),
    }
    div().flex().justify_center().child(pill)
}

/// A small round-cornered button on the field, scaled with the camera.
pub(super) fn hub_button(id: String, label: &'static str, color: gpui::Rgba, s: f64) -> Stateful<Div> {
    div()
        .id(SharedString::from(id.clone()))
        .flex_none()
        .w(px((28.0 * s) as f32))
        .h(px((26.0 * s) as f32))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px((20.0 * s) as f32))
        .text_color(color)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .relative()
        .children(crate::probe::mark(&id))
        .child(label)
}
