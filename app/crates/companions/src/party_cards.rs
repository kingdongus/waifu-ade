//! Shared companion cards: the same art and model adapter in every live roster.
use crate::{
    Main,
    rpg::{RpgUi, Skin},
    ui::hex,
};
use companion_hub::world::Member;
use companion_state::observe::ChildRow;
use gpui::{App, Context, Div, SharedString, Stateful, Window, div, img, prelude::*, px};
use std::{path::Path, rc::Rc};

pub fn width(available: f64) -> f64 {
    available.clamp(1., 232.)
}
/// A member's state in words, and the portrait that shows it. An unread reply has its own mark on
/// the card, so the words say what she is doing.
pub fn status(m: &Member) -> (&'static str, &'static str) {
    let face = match m.state.as_deref() {
        Some("working") => "working",
        Some("blocked") => "blocked",
        Some("done") => "done",
        Some("error") => "error",
        _ => "idle",
    };
    (companion_hub::world::Status::of(m.state.as_deref(), false).label(), face)
}
pub fn counts(row: Option<&ChildRow>) -> String {
    match row {
        Some(r) if r.available || !r.children.is_empty() => {
            let running = r.children.iter().filter(|c| c.state == "running").count();
            let done = r.children.iter().filter(|c| c.state == "done").count();
            let other = r.children.len() - running - done;
            use companion_hub::world::Status;
            // Named, and counted with the states' signs: the line is as wide as the card.
            format!(
                "Sub-agents: {running} {} · {done} {}{}",
                Status::Working.glyph(),
                Status::Finished.glyph(),
                if other > 0 { format!(" · {other} other") } else { String::new() }
            )
        }
        _ => "Sub-agents: —".into(),
    }
}
/// The same in words, for a pointer that rests on the line and for a screen reader.
pub fn counts_spoken(row: Option<&ChildRow>) -> String {
    use companion_hub::world::Status;
    match row {
        Some(r) if r.available || !r.children.is_empty() => {
            let running = r.children.iter().filter(|c| c.state == "running").count();
            let done = r.children.iter().filter(|c| c.state == "done").count();
            let other = r.children.len() - running - done;
            format!(
                "Sub-agents: {}, {}{}",
                Status::Working.count(running),
                Status::Finished.count(done),
                if other > 0 { format!(", {other} other") } else { String::new() }
            )
        }
        _ => "Sub-agents: not reported".into(),
    }
}
/// The shell is shared with historical character galleries; callers supply their
/// actual stats/actions, never invented session state for a historical character.
#[allow(clippy::too_many_arguments)]
pub fn card(
    skin: &RpgUi,
    repo: &Path,
    id: String,
    width: f64,
    name: String,
    plate: gpui::Rgba,
    character: &str,
    face: &str,
    uber: bool,
    unread: bool,
    body: Div,
    footer: Div,
    open: impl Fn(&(), &mut Window, &mut App) + 'static,
    nav: Option<&crate::keynav::KeyNav>,
    cx: &mut App,
) -> Stateful<Div> {
    let motion = crate::card_effects::state(&id, cx);
    let focus = motion.borrow().focus.clone();
    let hover = motion.clone();
    let side = (width - 20.).max(1.) as f32;
    let fallback_name = name.clone();
    let image = img(crate::ui::portrait_path(repo, character, face, false))
        .size(px(side))
        .object_fit(gpui::ObjectFit::Contain)
        .with_fallback(move || {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .p(px(16.))
                .text_center()
                .child(fallback_name.clone())
                .into_any_element()
        });
    let open = Rc::new(open);
    let click = open.clone();
    let key = open.clone();
    let mut portrait = div()
        .relative()
        .flex_none()
        .mt(px(-4.))
        .size(px(width as f32))
        .p(px(10.))
        .bg(hex(0x13131e))
        .child(image)
        .child(skin.chrome(Skin::PartyPortrait));
    if uber {
        portrait = portrait.child(
            div()
                .absolute()
                .right(px(16.))
                .top(px(16.))
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::XS))
                .px(px(8.))
                .py(px(4.))
                .bg(hex(0x3f1d2d))
                .border_1()
                .border_color(hex(0xe8767d))
                .text_color(hex(0xf0dfc2))
                .text_size(px(crate::tokens::text::CAPTION))
                .line_height(px(14.))
                .child(skin.art("party-cards/uber_sigil.png", 12.))
                .child("UBER"),
        );
    }
    let content = div()
        .id(SharedString::from(format!("{id}-surface")))
        .track_focus(&focus)
        .tab_index(0)
        .tab_stop(false)
        .on_hover(move |over, window, _| {
            hover.borrow_mut().pointer = *over;
            window.refresh();
        })
        .relative()
        .flex_none()
        .w(px(width as f32))
        .h(px(448.))
        .min_w_0()
        .flex()
        .flex_col()
        .child(skin.chrome(Skin::PartyCard))
        .child({
            // The arrow keys reach the card by its name and portrait, where there is a map for them.
            let open_id = format!("{id}-open");
            let opener = div().id(SharedString::from(open_id.clone())).relative();
            match nav {
                Some(nav) => nav.attach(crate::keynav::FREE, &open_id, opener, cx),
                None => opener,
            }
            .children(crate::probe::mark(&format!("{id}-open")))
            .w_full()
            .flex_none()
            .min_w_0()
            .flex()
            .flex_col()
            .items_center()
            .focusable()
            .tab_index(0)
            .role(gpui::Role::Button)
            .aria_label(format!("Open {name}{}", if uber { ". Ubermode on" } else { "" }))
            .focus_visible(|d| d.bg(hex(0xf0dfc2)))
            .cursor_pointer()
            .hover(|d| d.bg(gpui::rgba(0xf0dfc20a)))
            .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // Enter and Space act as they go down (below), not again as they come up.
            .on_click(move |ev, w, cx| {
                cx.stop_propagation();
                if !ev.is_keyboard() {
                    click(&(), w, cx);
                }
            })
            .on_key_down(move |e, w, cx| {
                if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    key(&(), w, cx);
                }
            })
            .on_a11y_action(gpui::AccessibleAction::Click, move |_, w, cx| open(&(), w, cx))
            .child(
                div()
                    .relative()
                    .w_full()
                    .min_w_0()
                    .h(px(54.))
                    .flex_none()
                    .px(px(12.))
                    .py(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(crate::tokens::HEADING_FONT)
                    .text_size(px(crate::tokens::text::READING))
                    .line_height(px(19.))
                    .text_color(plate)
                    .text_center()
                    .gap(px(crate::tokens::space::XS))
                    .child(skin.chrome(Skin::PartyName))
                    .child(div().relative().min_w_0().child(name))
                    .children(unread.then(|| {
                        div()
                            .id(SharedString::from(format!("{id}-unread")))
                            .relative()
                            .flex_none()
                            .text_color(hex(0x69cf9a))
                            .text_size(px(crate::tokens::text::BODY))
                            .aria_label("New reply")
                            .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("New reply").build(w, cx))
                            .child("●")
                    })),
            )
            .child(portrait)
        })
        .child(
            div()
                .relative()
                .w_full()
                .flex_1()
                .min_h_0()
                .min_w_0()
                .px(px(16.))
                .pb(px(16.))
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::S))
                .child(div().id(SharedString::from(format!("{id}-details"))).flex_1().min_h_0().overflow_y_scroll().child(body))
                .child(footer.flex_none().h(px(32.))),
        )
        .child(crate::card_effects::layer(id.clone(), motion, uber));
    div().id(SharedString::from(id)).relative().flex_none().w(px(width as f32)).h(px(448.)).child(content)
}

/// `place`: where she works, shown in place of her sub-agents' counts (the card has room for one line).
pub fn live_body(repo: &Path, m: &Member, row: Option<&ChildRow>, id: &str, place: Option<String>) -> Div {
    let (label, _) = status(m);
    div()
        .w_full()
        .min_w_0()
        .flex()
        .flex_col()
        .gap(px(crate::tokens::space::XS))
        .text_color(hex(0xeee9dd))
        .child(
            div()
                .mt(px(3.))
                .font_family(crate::tokens::HEADING_FONT)
                .text_size(px(crate::tokens::text::SECTION))
                .line_height(px(22.))
                .text_center()
                .child(label),
        )
        .child(crate::vitals::party_meters(repo, row.and_then(|r| r.vitals.as_ref()), id))
        .child(
            div()
                .font_family(crate::tokens::HEADING_FONT)
                .text_size(px(crate::tokens::text::EMPHASIS))
                .line_height(px(18.))
                .text_center()
                .child({
                    // The Beacon's card shows where she works, and still says her sub-agents' counts when asked.
                    let said = match &place {
                        Some(place) => format!("{place}. {}", counts_spoken(row)),
                        None => counts_spoken(row),
                    };
                    let line = div()
                        .id(SharedString::from(format!("{id}-{}", if place.is_some() { "place" } else { "sub-agents" })))
                        .aria_label(said.clone())
                        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(said.clone()).build(w, cx));
                    match place {
                        Some(place) => line.truncate().child(place),
                        None => line.child(counts(row)),
                    }
                }),
        )
}
impl Main {
    pub(crate) fn party_card(&self, m: &Member, card_w: f64, _card_h: f64, _show_children: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        self.companion_card(m, card_w, "party", false, cx)
    }
    pub(crate) fn companion_card(&self, m: &Member, card_w: f64, scope: &str, close_popup: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let name = self.roster.characters.get(&m.character).map_or(m.character.clone(), |c| c.name.clone());
        let plate = self.roster.characters.get(&m.character).map_or(hex(0xe3d7a3), |c| crate::ui::parse_hex(&c.plate));
        let id = format!("{scope}-{}", m.key());
        let row = self.child_row(m);
        let place = (scope == "beacon").then(|| {
            format!(
                "{} · {}",
                companion_hub::world::basename(&m.project),
                companion_hub::world::worktree_label(companion_hub::world::basename(&m.worktree))
            )
        });
        let mut body = live_body(&self.repo, m, row, &id, place);
        let memory_member = m.clone();
        let memories_id = format!("{id}-memories");
        body = body.child(
            self.reach(&memories_id, crate::panels::button(memories_id.clone(), "Memories".into()), cx)
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::XS))
                .child(crate::memories::icon(&self.repo, 20))
                .on_click(cx.listener(move |v, _, w, cx| {
                    if !v.panel_open(crate::PanelKind::Memories) {
                        v.toggle_panel(crate::PanelKind::Memories, cx);
                    }
                    v.raise("panel-memories");
                    v.memories.update(cx, |m, cx| m.open_character(&memory_member.character, &memory_member.project, w, cx));
                })),
        );
        let mut foot = div().w_full().min_w_0().flex().gap(px(crate::tokens::space::S));
        if !m.terminal.contains('/') {
            let rest = m.clone();
            let dismiss = m.clone();
            let key = m.key();
            // Resting is an icon, which leaves the row to Dismiss: that ends the session and keeps its word.
            let rest_id = format!("{id}-rest");
            foot = foot.child(
                crate::ui::icon_only(
                    self.reach(
                        &rest_id,
                        self.rpg.control(
                            rest_id.clone(),
                            "",
                            Skin::PartyAction,
                            cx.listener(move |this, _, window, cx| {
                                this.worktree_menu = None;
                                this.open_inn(rest.clone(), window, cx);
                            }),
                        ),
                        cx,
                    ),
                    crate::ui::ActionIcon::Rest,
                    format!("Rest {name} at the inn"),
                )
                .flex_none()
                .w(px(44.))
                .min_h(px(32.)),
            );
            let locked = self.is_locked(m);
            let (lock_member, lock_id) = (m.clone(), format!("{id}-lock"));
            foot = foot.child(
                crate::ui::icon_only(
                    self.reach(
                        &lock_id,
                        self.rpg.control(
                            lock_id.clone(),
                            "",
                            Skin::PartyAction,
                            cx.listener(move |this, _, _, cx| this.set_locked(&lock_member, !locked, cx)),
                        ),
                        cx,
                    ),
                    if locked { crate::ui::ActionIcon::Lock } else { crate::ui::ActionIcon::Unlock },
                    if locked {
                        format!("{name} is locked: nothing dismisses her · unlock")
                    } else {
                        format!("Lock {name} against dismissal")
                    },
                )
                .flex_none()
                .w(px(44.))
                .min_h(px(32.)),
            );
            let busy = self.is_busy(&format!("dismiss:{key}"));
            let dismiss_id = format!("{id}-dismiss");
            let dismiss_button = self.rpg.control(
                dismiss_id.clone(),
                format!("Dismiss {name}"),
                if busy || locked { Skin::PartyActionDisabled } else { Skin::PartyAction },
                cx.listener(move |this, _, window, cx| {
                    if locked {
                        return;
                    }
                    // Move to a stable surviving control before the asynchronous removal.
                    if close_popup {
                        this.worktree_popup_focus.focus(window, cx);
                    } else {
                        this.hearth_home_focus.focus(window, cx);
                    }
                    this.dismiss(&dismiss, cx);
                }),
            );
            foot = foot.child(
                self.reach(&dismiss_id, dismiss_button, cx)
                    .flex_1()
                    .min_h(px(32.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .font_family(crate::tokens::HEADING_FONT)
                    .text_size(px(crate::tokens::text::EMPHASIS))
                    .text_color(hex(0xc2bccf))
                    .gap(px(crate::tokens::space::XS))
                    .child(
                        div()
                            .relative()
                            .when(busy || locked, |d| d.opacity(0.5))
                            .child(crate::ui::action_icon(crate::ui::ActionIcon::Dismiss)),
                    )
                    .child(div().relative().when(locked, |d| d.opacity(0.5)).child(if busy { "Dismissing…" } else { "Dismiss" })),
            );
        }
        let mut body = body;
        if let Some(error) = self.notices.get(&format!("dismiss:{}", m.key())).or_else(|| self.notices.get("dismiss")) {
            body = body.child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(crate::tokens::ERROR)).child(error.clone()));
        }
        let key = m.key();
        card(
            &self.rpg,
            &self.repo,
            id,
            card_w,
            name,
            plate,
            &m.character,
            status(m).1,
            self.settings.uber.contains(&key),
            m.news,
            body,
            foot,
            cx.listener(move |this, _, window, cx| {
                if close_popup {
                    this.worktree_menu = None;
                }
                if let Some(live) = this.hub.read(cx).members().iter().find(|m| m.key() == key).cloned() {
                    this.open_member(live, window, cx);
                }
                cx.notify();
            }),
            self.building_nav.as_deref(),
            cx,
        )
    }
}
