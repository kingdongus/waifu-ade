//! Compact Hearth toolbar: full-size targets, a single stone lip, and retained artwork.
use crate::{GOLD, Main, PanelKind, ui::hex};
use gpui::{AnyElement, Bounds, Context, Pixels, SharedString, Window, div, prelude::*, px};

const ICONS: [&str; 15] = [
    "hearth",
    "quest_board",
    "quest_journal",
    "hall_of_legends",
    "party",
    "broadcast",
    "dispatch_hall",
    "routines",
    "key_items",
    "memories",
    "machine",
    "waifudex",        // The single-character portrait medallion.
    "hall_of_legends", // Bestiary.
    "library",
    "settings",
];

impl Main {
    pub(crate) fn init_toolbar_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        for (index, focus) in std::iter::once(&self.hearth_home_focus).chain(self.menu_dock.items.iter()).enumerate() {
            cx.on_focus(focus, window, move |this, window, cx| {
                if f32::from(window.viewport_size().width) <= 960. {
                    let available = f32::from(window.viewport_size().width) - 32.;
                    let left = index as f32 * 56.;
                    let right = left + 48.;
                    let current = f32::from(this.menu_dock.scroll.offset().x);
                    let offset = if left + current < 0. {
                        -left
                    } else if right + current > available {
                        available - right
                    } else {
                        current
                    };
                    this.menu_dock.scroll.set_offset(gpui::point(px(offset), px(0.)));
                }
                this.chrome.invalidate_bar(cx);
                cx.notify();
            })
            .detach();
            cx.on_blur(focus, window, |this, _, cx| {
                this.chrome.invalidate_bar(cx);
                cx.notify();
            })
            .detach();
        }
    }

    fn toolbar_step(&mut self, index: usize, previous: bool, window: &mut Window, cx: &mut Context<Self>) {
        if previous && index == 0 {
            window.focus_prev(cx);
            cx.stop_propagation();
            return;
        }
        let next = if previous { index.checked_sub(1) } else { (index + 1 < ICONS.len()).then_some(index + 1) };
        window.focus(
            match next {
                Some(0) => &self.hearth_home_focus,
                Some(i) => &self.menu_dock.items[i - 1],
                None => &self.menu_dock.focus,
            },
            cx,
        );
        cx.stop_propagation();
    }

    fn toolbar_activate(&mut self, index: usize, cx: &mut Context<Self>) {
        if index == 0 {
            self.return_to_hearth(cx);
        } else {
            self.toggle_panel(PanelKind::ALL[index - 1], cx);
        }
    }

    fn toolbar_item(&self, index: usize, compact: bool, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let kind = index.checked_sub(1).map(|i| PanelKind::ALL[i]);
        let count = kind.filter(|k| *k != PanelKind::Broadcast).and_then(|k| self.panel_count(k, cx)).filter(|n| *n > 0);
        let active = kind.is_some_and(|k| self.panel_open(k));
        let label = kind.map_or("Return to The Hearth", |k| k.title());
        let name: SharedString = count.map_or(label.to_string(), |n| format!("{label} · {n}")).into();
        let focus = if index == 0 { &self.hearth_home_focus } else { &self.menu_dock.items[index - 1] };
        let group: SharedString = format!("toolbar-{index}").into();
        let size = if compact { 28. } else { 32. };
        div()
            .id(group.clone())
            .group(group.clone())
            .relative()
            .size(px(48.))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .track_focus(focus)
            .key_context("Hearth")
            .on_action(cx.listener(move |this, _: &crate::HearthNext, window, cx| this.toolbar_step(index, false, window, cx)))
            .on_action(cx.listener(move |this, _: &crate::HearthPrevious, window, cx| this.toolbar_step(index, true, window, cx)))
            .tab_index(0)
            .role(gpui::Role::Button)
            .aria_label(name.clone())
            .aria_expanded(active)
            .border_2()
            .border_color(gpui::transparent_black())
            .focus_visible(|d| d.border_color(hex(0xe3d7a3)))
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(name.clone()).build(w, cx))
            .on_click(cx.listener(move |this, ev: &gpui::ClickEvent, w, cx| {
                if ev.is_keyboard() {
                    return; // Enter and Space act as they go down: not again as they come up.
                }
                w.focus(if index == 0 { &this.hearth_home_focus } else { &this.menu_dock.items[index - 1] }, cx);
                this.toolbar_activate(index, cx);
            }))
            .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, window, cx| match ev.keystroke.key.as_str() {
                "enter" | "space" if !ev.is_held => {
                    this.toolbar_activate(index, cx);
                    cx.stop_propagation();
                }
                "escape" => {
                    if !this.settings.menu_collapsed {
                        this.toggle_menu(cx);
                    }
                    window.focus(&this.menu_dock.focus, cx);
                    cx.stop_propagation();
                }
                "tab" => {
                    let next =
                        if ev.keystroke.modifiers.shift { index.checked_sub(1) } else { (index + 1 < ICONS.len()).then_some(index + 1) };
                    let focus = match next {
                        Some(0) => &this.hearth_home_focus,
                        Some(i) => &this.menu_dock.items[i - 1],
                        None => &this.menu_dock.focus,
                    };
                    window.focus(focus, cx);
                    cx.stop_propagation();
                }
                "right" | "left" => {
                    let next =
                        if ev.keystroke.key == "right" { (index + 1) % ICONS.len() } else { (index + ICONS.len() - 1) % ICONS.len() };
                    window.focus(if next == 0 { &this.hearth_home_focus } else { &this.menu_dock.items[next - 1] }, cx);
                    cx.stop_propagation();
                }
                _ => {}
            }))
            .child(
                div()
                    .id(format!("toolbar-glyph-{index}"))
                    .relative()
                    // A check clicks an item by its place in the bar's order.
                    .children(
                        crate::SELFTEST
                            .load(std::sync::atomic::Ordering::Relaxed)
                            .then(|| crate::probe::mark(&format!("toolbar-{index}")))
                            .flatten(),
                    )
                    .group_active(group.clone(), |d| d.opacity(0.9))
                    .child(if kind == Some(PanelKind::Memories) {
                        crate::memories::icon(&self.repo, size as u32)
                    } else if kind == Some(PanelKind::Waifudex) {
                        crate::waifudex::menu_icon(&self.repo, size as u32, focus.is_focused(window), window)
                    } else if kind == Some(PanelKind::Bestiary) {
                        crate::bestiary::menu_icon(&self.repo, size as u32, focus.is_focused(window), window)
                    } else {
                        self.bar_rpg.art(&format!("toolbar/icons/{}_{size:.0}.png", ICONS[index]), size)
                    })
                    .child(div().absolute().inset_0().invisible().group_hover(group.clone(), |d| d.visible()).child(
                        if kind == Some(PanelKind::Waifudex) {
                            crate::waifudex::menu_icon(&self.repo, size as u32, true, window)
                        } else if kind == Some(PanelKind::Bestiary) {
                            crate::bestiary::menu_icon(&self.repo, size as u32, true, window)
                        } else {
                            self.bar_rpg.art(&format!("toolbar/icons/{}_{size:.0}.png#hover", ICONS[index]), size)
                        },
                    )),
            )
            .child(
                div()
                    .absolute()
                    .top(px(-10.))
                    .left(px(8.))
                    .when(!active, |d| d.invisible())
                    .group_hover(group.clone(), |d| d.visible())
                    .child(self.bar_rpg.art("toolbar/chrome/hover_accent.png", 28.)),
            )
            .children(count.map(|n| {
                div()
                    .absolute()
                    .top(px(0.))
                    .right(px(-1.))
                    .min_w(px(16.))
                    .h(px(16.))
                    .px(px(3.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(hex(GOLD))
                    .text_color(hex(0x11121f))
                    .text_size(px(crate::tokens::text::CAPTION))
                    .child(if n > 99 { "99+".to_string() } else { n.to_string() })
            }))
            .into_any_element()
    }

    pub(crate) fn bar_buttons(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.bar_rpg.begin();
        let compact = f32::from(window.viewport_size().width) <= 960.;
        let base = div().id("bar").relative().w_full().h(px(64.)).pt(px(10.)).pb(px(6.)).px(px(16.)).occlude();
        if compact {
            base.pt(px(0.))
                .pb(px(0.))
                .child(
                    div()
                        .id("toolbar-scroll")
                        .w_full()
                        .h(px(64.))
                        .pt(px(10.))
                        .pb(px(6.))
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .overflow_x_scroll()
                        .track_scroll(&self.menu_dock.scroll)
                        .children((0..ICONS.len()).map(|i| self.toolbar_item(i, true, window, cx))),
                )
                .into_any_element()
        } else {
            base.flex()
                .justify_between()
                .child(div().w(px(224.)).flex_none().child(self.toolbar_item(0, false, window, cx)))
                .child(
                    div()
                        .w(px(440.))
                        .flex_none()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .children((1..10).map(|i| self.toolbar_item(i, false, window, cx))),
                )
                .child(
                    div()
                        .w(px(224.))
                        .flex_none()
                        .flex()
                        .justify_end()
                        .gap(px(crate::tokens::space::S))
                        .children((10..ICONS.len()).map(|i| self.toolbar_item(i, false, window, cx))),
                )
                .into_any_element()
        }
    }

    pub(crate) fn bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let collapsed = self.settings.menu_collapsed;
        // Geometry changes immediately: hidden controls never retain input/focus targets.
        self.menu_dock.advance(window, true);
        self.menu_dock.height.set(64.);
        let height = if collapsed { 6. } else { 64. };
        self.hub.update(cx, |h, _| h.set_menu_inset(height));
        let focused_row = self.hearth_home_focus.is_focused(window) || self.menu_dock.items.iter().any(|f| f.is_focused(window));
        if collapsed && focused_row {
            window.focus(&self.menu_dock.focus, cx);
        }
        let row = (!collapsed).then(|| self.retained_bar_buttons(false, window, cx));
        let toggle_at = self.menu_dock.toggle_at.clone();
        let label = if collapsed { "Expand menu" } else { "Collapse menu" };
        div()
            .id("menu-dock")
            .absolute()
            .left_0()
            .bottom_0()
            .w_full()
            .h(px(height as f32))
            .when(!collapsed, |d| d.child(div().absolute().top(px(6.)).bottom_0().w_full().bg(gpui::rgba(0x11121ff5))))
            .child(div().absolute().top_0().w_full().child(self.rpg.toolbar_lip()))
            .children(row)
            .child(
                div()
                    .id("menu-toggle")
                    .group("menu-toggle")
                    .absolute()
                    .left(gpui::relative(0.5))
                    .ml(px(-28.))
                    .top(px(-40.))
                    .w(px(56.))
                    .h(px(44.))
                    .cursor_pointer()
                    .occlude()
                    .track_focus(&self.menu_dock.focus)
                    .key_context("Hearth")
                    .on_action(cx.listener(|_, _: &crate::HearthNext, window, cx| {
                        window.focus_next(cx);
                        cx.stop_propagation();
                    }))
                    .on_action(cx.listener(|this, _: &crate::HearthPrevious, window, cx| {
                        if !this.settings.menu_collapsed {
                            window.focus(&this.menu_dock.items[8], cx);
                        } else {
                            window.focus_prev(cx);
                        }
                        cx.stop_propagation();
                    }))
                    .tab_index(0)
                    .role(gpui::Role::Button)
                    .aria_label(label)
                    .aria_expanded(!collapsed)
                    .border_2()
                    .border_color(gpui::transparent_black())
                    .focus_visible(|d| d.border_color(hex(0xe3d7a3)))
                    .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(label).build(w, cx))
                    .on_click(cx.listener(|this, _, w, cx| {
                        w.focus(&this.menu_dock.focus, cx);
                        this.toggle_menu(cx);
                    }))
                    .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, w, cx| {
                        if matches!(ev.keystroke.key.as_str(), "enter" | "space") && !ev.is_held {
                            this.toggle_menu(cx);
                            w.focus(&this.menu_dock.focus, cx);
                            cx.stop_propagation();
                        } else if ev.keystroke.key == "tab" && !this.settings.menu_collapsed {
                            w.focus(if ev.keystroke.modifiers.shift { &this.menu_dock.items[8] } else { &this.hearth_home_focus }, cx);
                            cx.stop_propagation();
                        } else if ev.keystroke.key == "escape" && !this.settings.menu_collapsed {
                            this.toggle_menu(cx);
                            cx.stop_propagation();
                        }
                    }))
                    .child(
                        div()
                            .id("toolbar-tab-art")
                            .absolute()
                            .left(px(-2.))
                            .bottom(px(-2.))
                            .w(px(56.))
                            .h(px(22.))
                            .group_active("menu-toggle", |d| d.opacity(0.86))
                            .child(self.rpg.art("toolbar/chrome/tab_base.png", 56.))
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .invisible()
                                    .group_hover("menu-toggle", |d| d.visible())
                                    .child(self.rpg.art("toolbar/chrome/tab_hover.png", 56.)),
                            )
                            .child(
                                div().absolute().left(px(21.)).top(px(6.)).child(
                                    self.rpg.art(
                                        if collapsed { "toolbar/chrome/chevron_up.png" } else { "toolbar/chrome/chevron_down.png" },
                                        14.,
                                    ),
                                ),
                            ),
                    )
                    .child(
                        gpui::canvas(
                            move |b: Bounds<Pixels>, _, _| {
                                toggle_at.set(Some((f64::from(b.center().x), f64::from(b.center().y))));
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .size_full(),
                    ),
            )
            .into_any_element()
    }
}
