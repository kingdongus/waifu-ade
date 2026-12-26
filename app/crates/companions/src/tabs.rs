//! Tabs across the top: the Hub first, then one per companion opened "in a tab". A chat tab shows
//! the companion's chat at full size, or the agent's own terminal session when something needs a
//! closer look.

use crate::archive::ArchiveView;
use crate::chat::ChatView;
use crate::chrome::{Chip, TabsKey, Wire};
use crate::ui::{hex, parse_hex};
use crate::{Content, DIM, EDGE, GOLD, Main, PANEL, TEXT, panels};
use companion_chat::colors;
use companion_hub::world::Member;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Entity, MouseButton, SharedString, Window, div, img, px};

/// The tab bar's height.
pub const TAB_H: f32 = 34.0;

#[allow(clippy::large_enum_variant)] // a handful of tabs; the member is read every frame for the chip
pub(crate) enum Tab {
    Hub,
    Terminal {
        address: String,
        created_ms: u64,
        cwd: String,
        view: Entity<crate::terminal::TerminalView>,
    },
    Chat {
        member: Member,
        view: Entity<ChatView>,
        /// The agent's terminal fills the tab instead of the chat.
        terminal: bool,
    },
    /// A panel that fills the page (see `PanelKind::tabbable`). Its view is the one the floating window shows,
    /// so a panel is in a tab or in a window, never both.
    Panel {
        kind: panels::PanelKind,
    },
    /// Every agent session's full log (the Hearth's Archive).
    Archive {
        view: Entity<ArchiveView>,
    },
}

impl Main {
    pub(crate) fn tab_of(&self, terminal: &str) -> Option<usize> {
        self.tabs.iter().position(|t| matches!(t, Tab::Chat { member, .. } if member.terminal == terminal))
    }

    pub(crate) fn open_shell_tab(&mut self, terminal: hc_client::Terminal, window: &mut Window, cx: &mut Context<Self>) {
        let client = self.core.read(cx).client.clone();
        let address = terminal.address.clone();
        let view = cx.new(|cx| crate::terminal::TerminalView::new_active(address, client, cx));
        self.tabs.push(Tab::Terminal { address: terminal.address, created_ms: terminal.created_ms, cwd: terminal.cwd, view });
        self.activate_tab(self.tabs.len() - 1, window, cx);
    }

    pub(crate) fn launch_shell_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.terminal_launch_pending {
            return;
        }
        let Some(client) = self.core.read(cx).client.clone() else {
            self.toasts.push(("Terminal".into(), format!("{} Try again once it is back.", companion_hub::copy::NOT_CONNECTED)));
            cx.notify();
            return;
        };
        let Some(home) = std::env::var_os("HOME").map(std::path::PathBuf::from).filter(|p| p.is_dir()) else {
            self.toasts.push(("Terminal".into(), "Could not find your home folder.".into()));
            cx.notify();
            return;
        };
        let cwd = shell_directory(&home);
        self.terminal_launch_pending = true;
        cx.notify();
        // No argv selects the user's configured shell in herdr-core. No agent,
        // parent session, prompt or companion labels are attached to this shell.
        let task = cx.background_executor().spawn(async move {
            client.call::<hc_client::Terminal>(
                "terminal.run",
                serde_json::json!({
                    "cwd": cwd, "no_parent": true, "no_notify": true, "wait": false
                }),
            )
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                this.terminal_launch_pending = false;
                match result {
                    Ok(terminal) => this.open_shell_tab(terminal, window, cx),
                    Err(error) => this.toasts.push(("Could not open terminal".into(), error.to_string())),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Opens the companion in its own tab (one per terminal) and shows it. A floating chat window for
    /// the same terminal moves in, keeping its history and draft.
    pub(crate) fn open_tab(&mut self, member: Member, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.tab_of(&member.terminal) {
            if let Tab::Chat { member: m, .. } = &mut self.tabs[i] {
                *m = member;
            }
            self.activate_tab(i, window, cx);
            return;
        }
        let floating =
            self.wins.iter().position(|w| matches!(&w.content, Content::Chat { member: m, .. } if m.terminal == member.terminal));
        let view = match floating {
            Some(i) => match self.wins.remove(i).content {
                Content::Chat { view, .. } => view,
                _ => unreachable!(),
            },
            // Her chat beside her parent's moves into the tab: she has one chat.
            None => match self.child_chat.take_if(|(_, m, _)| m.terminal == member.terminal) {
                Some((_, _, view)) => view,
                None => self.make_chat(&member, window, cx),
            },
        };
        self.tabs.push(Tab::Chat { member, view, terminal: false });
        self.sync_chat_vitals(cx);
        let i = self.tabs.len() - 1;
        self.activate_tab(i, window, cx);
    }

    pub(crate) fn activate_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        self.active_tab = i;
        self.menu = None;
        // A panel's tab takes the keyboard from whatever had it: a page focuses itself, and for the others the
        // focus is let go, so that keys do not reach a chat that is no longer shown.
        if let Tab::Panel { kind } = &self.tabs[i] {
            match kind.menu() {
                Some(page) => self.menus[&page].update(cx, |v, cx| v.open(cx)),
                None if *kind == crate::PanelKind::Machine => {
                    window.blur(cx);
                    self.machine.update(cx, |v, cx| v.open(cx));
                }
                None => window.blur(cx),
            }
        }
        if let Tab::Chat { view, terminal, .. } = &self.tabs[i] {
            let term = *terminal;
            view.update(cx, |v, cx| v.set_terminal(term, cx));
            if term {
                if let Some(f) = view.read(cx).terminal_view().map(|t| t.read(cx).focus.clone()) {
                    window.focus(&f, cx);
                }
            } else {
                view.update(cx, |v, cx| {
                    v.jump_to_bottom(cx); // a chat shown again starts at its newest lines
                    v.focus_input(window, cx) // typing goes straight into the message field
                });
            }
        }
        if let Tab::Archive { view } = &self.tabs[i] {
            view.update(cx, |v, cx| v.open(window, cx));
        }
        if let Tab::Terminal { view, .. } = &self.tabs[i] {
            let focus = view.read(cx).focus.clone();
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// A chat's "Locate": the Hub comes to the front, centred on the companion in `terminal`.
    pub(crate) fn jump_to_member(&mut self, terminal: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.active_tab != 0 {
            self.activate_tab(0, window, cx);
        }
        if !self.hub.update(cx, |h, cx| h.focus_member(terminal, cx)) {
            self.toasts.push(("Locate".into(), format!("{terminal} is not on the field right now.")));
        }
        cx.notify();
    }

    /// Takes a chat tab out of the bar (the Hub stays) and keeps the active index on a tab.
    pub(crate) fn remove_tab(&mut self, i: usize) -> Option<Tab> {
        if i == 0 || i >= self.tabs.len() {
            return None;
        }
        let tab = self.tabs.remove(i);
        if let Tab::Chat { member, .. } = &tab
            && self.chat_beside.as_ref().is_some_and(|(t, _)| *t == member.terminal)
        {
            self.chat_beside = None;
        }
        if let Tab::Chat { member, .. } = &tab
            && self.child_chat.as_ref().is_some_and(|(p, ..)| *p == member.terminal)
        {
            self.child_chat = None;
        }
        if i <= self.pinned_tabs {
            self.pinned_tabs -= 1;
        }
        if self.active_tab >= self.tabs.len() {
            self.active_tab = self.tabs.len() - 1;
        } else if self.active_tab > i {
            self.active_tab -= 1;
        }
        Some(tab)
    }

    /// ⌃⇥ / ⌃⇧⇥ (and ⌘⇧] / ⌘⇧[): the next or previous tab, around the ends. False with a single tab (the key stays free).
    pub(crate) fn cycle_tab(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let n = self.tabs.len() as isize;
        if n <= 1 {
            return false;
        }
        let i = (self.active_tab as isize + delta).rem_euclid(n) as usize;
        self.activate_tab(i, window, cx);
        true
    }

    pub(crate) fn close_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        // A pinned tab is not closed in passing (⌘W, a chat's own ×): it is unpinned first.
        if (1..=self.pinned_tabs).contains(&i) {
            self.toasts.push(("Pinned tab".into(), "This tab is pinned. Unpin it (the pin on the tab) to close it.".into()));
            cx.notify();
            return;
        }
        if let Some(Tab::Chat { view, .. }) = self.tabs.get(i)
            && !view.update(cx, |v, cx| v.flush_draft(cx))
        {
            return;
        }
        let was_active = i == self.active_tab;
        // What had the keyboard in a panel's tab is gone with it.
        if was_active && matches!(self.tabs.get(i), Some(Tab::Panel { .. })) {
            window.blur(cx);
        }
        // The chat beside the Hall goes with the Hall's tab.
        if matches!(self.tabs.get(i), Some(Tab::Panel { kind: panels::PanelKind::NeedsYou })) {
            self.hall_chat = None;
        }
        if matches!(self.tabs.get(i), Some(Tab::Panel { kind: panels::PanelKind::QuestBoard })) {
            self.board_quest = None;
        }
        if self.remove_tab(i).is_some() {
            if was_active {
                self.activate_tab(self.active_tab, window, cx);
            }
            cx.notify();
        }
    }

    /// The tab's chat goes back to a floating window over the Hub, which comes to the front.
    pub(crate) fn pop_out_tab(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Tab::Chat { member, view, .. }) = self.remove_tab(i) else { return };
        view.update(cx, |v, cx| v.set_terminal(false, cx));
        self.active_tab = 0;
        self.push_chat_window(member, view, window, cx);
    }

    /// The Archive's tab, opened once and brought to the front after that.
    pub(crate) fn open_archive(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.tabs.iter().position(|t| matches!(t, Tab::Archive { .. })) {
            self.activate_tab(i, window, cx);
            return;
        }
        let (state, roster, repo) = (self.state.clone(), self.roster.clone(), self.repo.clone());
        let view = cx.new(|cx| ArchiveView::new(state, roster, repo, window, cx));
        self.tabs.push(Tab::Archive { view });
        let i = self.tabs.len() - 1;
        self.activate_tab(i, window, cx);
    }

    /// The tab a panel fills, if it does.
    pub(crate) fn panel_tab(&self, kind: panels::PanelKind) -> Option<usize> {
        self.tabs.iter().position(|t| matches!(t, Tab::Panel { kind: k } if *k == kind))
    }

    /// A panel moves into a tab of its own (or its tab comes to the front): its floating window closes.
    pub(crate) fn panel_to_tab(&mut self, kind: panels::PanelKind, window: &mut Window, cx: &mut Context<Self>) {
        if !kind.tabbable() {
            return;
        }
        let had_window = self
            .wins
            .iter()
            .position(|w| matches!(&w.content, crate::Content::Panel(k) if *k == kind))
            .map(|i| self.wins.remove(i))
            .is_some();
        let i = match self.panel_tab(kind) {
            Some(i) => i,
            None => {
                // Opened here for the first time, a page starts as it does in its window.
                if !had_window && let Some(page) = kind.menu() {
                    self.menus[&page].update(cx, |v, cx| v.open(cx));
                }
                self.tabs.push(Tab::Panel { kind });
                self.tabs.len() - 1
            }
        };
        self.activate_tab(i, window, cx);
        cx.notify();
    }

    pub(crate) fn archive_view(&self) -> Option<Entity<ArchiveView>> {
        self.tabs.iter().find_map(|t| match t {
            Tab::Archive { view } => Some(view.clone()),
            _ => None,
        })
    }

    pub(crate) fn archive_open(&self) -> bool {
        matches!(self.tabs.get(self.active_tab), Some(Tab::Archive { .. }))
    }

    /// A floating chat window moves into a tab.
    pub(crate) fn window_to_tab(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(member) = self.wins.iter().find_map(|w| match &w.content {
            Content::Chat { member, .. } if w.key == key => Some(member.clone()),
            _ => None,
        }) else {
            return;
        };
        self.open_tab(member, window, cx);
    }

    fn set_tab_terminal(&mut self, i: usize, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Tab::Chat { terminal, .. }) = self.tabs.get_mut(i) {
            *terminal = on;
        }
        self.activate_tab(i, window, cx);
    }

    /// A dragged tab dropped on the tab at `to`: it takes that place (never the Hub's, which stays first),
    /// and the tab in front stays in front.
    pub(crate) fn move_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        // Pinned tabs keep to their end of the bar and the others to theirs.
        let to = within_group(self.tabs.len(), self.pinned_tabs, from, to);
        self.place_tab(from, to, cx);
    }

    fn place_tab(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some((to, active)) = reorder(self.tabs.len(), from, to, self.active_tab) else { return cx.notify() };
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active_tab = active;
        cx.notify();
    }

    /// Pins a tab: it joins the pinned ones, behind the last of them.
    pub(crate) fn pin_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        if i == 0 || i >= self.tabs.len() || i <= self.pinned_tabs {
            return;
        }
        self.pinned_tabs += 1;
        self.place_tab(i, self.pinned_tabs, cx);
    }

    /// Unpins a tab: it becomes the first of the others.
    pub(crate) fn unpin_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        if !(1..=self.pinned_tabs).contains(&i) {
            return;
        }
        let to = self.pinned_tabs;
        self.pinned_tabs -= 1;
        self.place_tab(i, to, cx);
    }

    /// The bar: the Hub, then the chat tabs; on the right, the active chat tab's controls. Drawn from
    /// its key alone (see `chrome.rs`): it cannot read the window's state, only attach listeners.
    pub(crate) fn tab_bar(key: &TabsKey, repo: &std::path::Path, wire: &Wire) -> AnyElement {
        let mut bar = div()
            .id("tabs")
            .flex_none()
            .h(px(TAB_H))
            .w_full()
            .min_w_0()
            .flex()
            .items_end()
            .gap(px(crate::tokens::space::XS))
            .px(px(8.))
            .bg(hex(0x101313))
            .border_b_1()
            .border_color(hex(EDGE))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let active = key.active;
        // Chips share the room left of the controls: many tabs shrink, the controls never leave the bar.
        let mut chips = div().flex_1().min_w_0().flex().items_end().gap(px(crate::tokens::space::XS));
        for (i, t) in key.chips.iter().enumerate() {
            let on = i == active;
            let pinned = (1..=key.pinned).contains(&i);
            // What the tab is called, for the ghost under the pointer while it is dragged and for a pinned
            // tab's tooltip, which is all of its name that shows.
            let title = match t {
                Chip::Hub => "Hub".to_string(),
                Chip::Archive => "The Archive".to_string(),
                Chip::Panel(kind) => kind.title().to_string(),
                Chip::Terminal { title, .. } => title.clone(),
                Chip::Chat { name, project, worktree, .. } => {
                    if worktree.is_empty() {
                        format!("{name} · {project}")
                    } else {
                        format!("{name} · {project} / {worktree}")
                    }
                }
            };
            let mut chip = div()
                .id(SharedString::from(format!("tab-{i}")))
                .relative()
                // A check clicks a tab by its place in the bar.
                .children(
                    crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed).then(|| crate::probe::mark(&format!("tab-{i}"))).flatten(),
                )
                .flex_shrink(1.0)
                .min_w(px(if i == 0 {
                    70.
                } else if pinned {
                    38.
                } else {
                    56.
                }))
                .h(px(TAB_H - 6.0))
                .max_w(px(380.))
                .px(px(10.))
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .text_size(px(crate::tokens::text::BODY))
                .rounded_t(px(6.))
                .border_1()
                .border_color(hex(if on { GOLD } else { EDGE }))
                .border_b_0()
                .bg(hex(if on { PANEL } else { 0x0d1010 }))
                .text_color(hex(if on { TEXT } else { DIM }))
                .cursor_pointer()
                .hover(|d| d.bg(hex(0x1e2322)))
                .on_click(wire.listener(move |this, _, window, cx| this.activate_tab(i, window, cx)))
                // Every tab but the Hub is dragged to a new place among its kind (pinned or not).
                .when(i > 0, |d| d.on_drag(TabDrag { from: i, label: title.clone() }, |d, _, _, cx| cx.new(|_| TabGhost(d.label.clone()))))
                // A pinned tab shows its sign and its pin, with a gold foot; its name is in its tooltip.
                .when(pinned, |d| {
                    let said = format!("{title} · pinned");
                    d.border_b_2()
                        .border_color(hex(GOLD))
                        .justify_center()
                        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(said.clone()).build(w, cx))
                })
                // Any tab takes a drop (on the Hub: first after it).
                .drag_over::<TabDrag>(|s, _, _, _| s.border_color(hex(GOLD)).bg(hex(0x2a2a22)))
                .on_drop(wire.listener(move |this, d: &TabDrag, _, cx| this.move_tab(d.from, i, cx)));
            if pinned {
                chip = match t {
                    Chip::Chat { character, status, waiting, .. } => chip.child(waiting_face(repo, character, *status, *waiting)),
                    Chip::Terminal { .. } => chip.child("›_"),
                    Chip::Panel(kind) => chip.child(img(repo.join("app/assets/icons/menu").join(kind.icon())).size(px(16.)).flex_none()),
                    _ => chip.child(img(repo.join("app/assets/ui/sprites/decor/archive_seal_32.png")).size(px(18.)).flex_none()),
                }
                .child(pin_button(i, true, repo, wire));
                chips = chips.child(chip);
                continue;
            }
            match t {
                Chip::Hub => {
                    chip = chip
                        .child(img(repo.join("app/assets/icons/menu").join(panels::PanelKind::Party.icon())).size(px(16.)).flex_none())
                        .child("Hub");
                }
                Chip::Terminal { address, title } => {
                    let title = title.clone();
                    chip = chip
                        .child("›_")
                        .child(div().min_w_0().overflow_hidden().whitespace_nowrap().child(title))
                        .tooltip({
                            let address = address.clone();
                            move |w, cx| gpui_component::tooltip::Tooltip::new(format!("Terminal {address}")).build(w, cx)
                        })
                        .child(pin_button(i, false, repo, wire))
                        .child(
                            div()
                                .id(SharedString::from(format!("tab-close-{i}")))
                                .flex_none()
                                .px(px(4.))
                                .child("×")
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(wire.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(i, window, cx);
                                })),
                        );
                }
                // A page of its own: a sign, a title and a way to close it.
                Chip::Panel(_) | Chip::Archive => {
                    let (icon, side, title) = match t {
                        Chip::Panel(kind) => (repo.join("app/assets/icons/menu").join(kind.icon()), 16., kind.title()),
                        _ => (repo.join("app/assets/ui/sprites/decor/archive_seal_32.png"), 18., "The Archive"),
                    };
                    chip = chip
                        .child(img(icon).size(px(side)).flex_none())
                        .child(div().min_w_0().whitespace_nowrap().overflow_hidden().child(title))
                        .child(pin_button(i, false, repo, wire))
                        .child(
                            div()
                                .id(SharedString::from(format!("tab-close-{i}")))
                                .flex_none()
                                .ml(px(2.))
                                .px(px(4.))
                                .text_color(hex(DIM))
                                .hover(|d| d.text_color(hex(TEXT)))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(wire.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(i, window, cx);
                                }))
                                .child("×"),
                        );
                }
                // Her face says who; the words say where: the project, then the worktree. Her name is in the tooltip.
                Chip::Chat { character, name: _, plate, status, waiting, project, worktree, agent: _, terminal } => {
                    let plate = plate.as_ref().map_or(hex(colors::LIGHT), |p| parse_hex(p));
                    let place = if worktree.is_empty() { project.clone() } else { format!("{project} · {worktree}") };
                    let said = title.clone();
                    chip = chip
                        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(said.clone()).build(w, cx))
                        .child(waiting_face(repo, character, *status, *waiting))
                        .child(
                            div()
                                .min_w_0()
                                .whitespace_nowrap()
                                .overflow_hidden()
                                .text_color(if on { plate } else { hex(DIM) })
                                .child(format!("{place}{}", if *terminal { " · terminal" } else { "" })),
                        )
                        .child(pin_button(i, false, repo, wire))
                        .child(
                            div()
                                .id(SharedString::from(format!("tab-close-{i}")))
                                .flex_none()
                                .ml(px(2.))
                                .px(px(4.))
                                .text_color(hex(DIM))
                                .hover(|d| d.text_color(hex(TEXT)))
                                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                                .on_click(wire.listener(move |this, _, window, cx| {
                                    cx.stop_propagation();
                                    this.close_tab(i, window, cx);
                                }))
                                .child("×"),
                        );
                }
            }
            chips = chips.child(chip);
        }
        chips = chips.child(
            div()
                .id("tab-new-terminal")
                .flex_none()
                .w(px(32.))
                .h(px(TAB_H - 6.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_t(px(6.))
                .border_1()
                .border_b_0()
                .border_color(hex(EDGE))
                .text_color(hex(GOLD))
                .cursor_pointer()
                .hover(|d| d.bg(hex(PANEL)))
                .aria_label("New terminal")
                .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("New terminal").build(w, cx))
                .on_click(wire.listener(|this, _, window, cx| this.launch_shell_tab(window, cx)))
                .child(if key.launching { "…" } else { "+" }),
        );
        bar = bar.child(chips).child(
            div()
                .id("wayfinder-button")
                .h(px(28.))
                .px(px(12.))
                .flex_none()
                .flex()
                .items_center()
                .border_1()
                .border_color(hex(EDGE))
                .text_color(hex(GOLD))
                .text_size(px(crate::tokens::text::BODY))
                .cursor_pointer()
                .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Wayfinder · command palette (⌘K)").build(w, cx))
                .on_click(wire.listener(|m, _, w, cx| m.toggle_palette(w, cx)))
                .child("✧ ⌘K"),
        );
        // The notification inbox: what came since it was last opened is counted on the bell.
        bar = bar.child(
            div()
                .id("notifications-bell")
                .relative()
                .children(
                    crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed).then(|| crate::probe::mark("notifications-bell")).flatten(),
                )
                .h(px(28.))
                .px(px(10.))
                .flex_none()
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::XS))
                .border_1()
                .border_color(hex(if key.bell_open || key.unseen > 0 { GOLD } else { EDGE }))
                .text_color(hex(if key.unseen > 0 { GOLD } else { DIM }))
                .text_size(px(crate::tokens::text::BODY))
                .cursor_pointer()
                .role(gpui::Role::Button)
                .aria_label(if key.unseen > 0 { format!("Notifications, {} new", key.unseen) } else { "Notifications".to_string() })
                .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Notifications of the last 8 hours").build(w, cx))
                .on_click(wire.listener(|m, _, _, cx| m.toggle_notifications(cx)))
                .child("✉")
                .children((key.unseen > 0).then(|| if key.unseen > 99 { "99+".to_string() } else { key.unseen.to_string() })),
        );
        // Before `waifu install` has put the helpers in Waifu's folder (and moved older files there), most
        // actions cannot run: say so where it is always in view.
        if !key.installed {
            bar = bar.child(
                div()
                    .flex_none()
                    .pb(px(6.))
                    .px(px(8.))
                    .text_size(px(crate::tokens::text::BODY))
                    .text_color(hex(0xf0bc75))
                    .child("Run `waifu install` once: it sets up ~/.config/waifu"),
            );
        }
        if let Some(version) = &key.old_core {
            // An older core stops saving terminals after one failed write; every change then fails.
            bar = bar.child(
                div().flex_none().pb(px(6.)).px(px(8.)).text_size(px(crate::tokens::text::BODY)).text_color(hex(0xf0bc75)).child(format!(
                    "herdr-core {version} is too old: run `hc update` (needs {}+; terminals keep running)",
                    crate::core::MIN_CORE_VERSION
                )),
            );
        }
        if let Some(Chip::Chat { terminal: terminal @ true, .. }) = key.chips.get(active) {
            let term = *terminal;
            let uber = key.uber.clone();
            // With an icon, `label` is its name (tooltip and screen reader): the three actions that every
            // waifu's controls share are icons, the tab's own keep their words.
            let seg = |id: &'static str, label: &'static str, on: bool, icon: Option<crate::ui::ActionIcon>| {
                use crate::controls::{Tone, flat_toned};
                let tone = if on { Tone::Chosen } else { Tone::Plain };
                match icon {
                    Some(icon) => crate::ui::icon_only(flat_toned(id, "", tone), icon, label),
                    None => flat_toned(id, label, tone),
                }
                .h(px(TAB_H - 10.0))
            };
            bar = bar.child(
                div()
                    .flex_none()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .pb(px(4.))
                    .child(
                        seg("tab-mode-chat", "Show the chat", !term, Some(crate::ui::ActionIcon::Chat))
                            .on_click(wire.listener(move |this, _, window, cx| this.set_tab_terminal(active, false, window, cx))),
                    )
                    .child(
                        seg("tab-mode-terminal", "Show the terminal", term, Some(crate::ui::ActionIcon::Terminal))
                            .on_click(wire.listener(move |this, _, window, cx| this.set_tab_terminal(active, true, window, cx))),
                    )
                    .child(div().w(px(8.)))
                    .child(seg("tab-jump-to", "Locate on its island", false, Some(crate::ui::ActionIcon::Locate)).on_click(wire.listener(
                        move |this, _, window, cx| {
                            if let Some(Tab::Chat { member, .. }) = this.tabs.get(active) {
                                let terminal = member.terminal.clone();
                                this.jump_to_member(&terminal, window, cx);
                            }
                        },
                    )))
                    .children(uber.map(|(session, on)| {
                        seg("tab-uber", if on { "Ubermode on" } else { "Ubermode off" }, on, None)
                            .gap(px(crate::tokens::space::XS))
                            .children(crate::ui::uber_rune(repo, 14., on))
                            .when(on, |d| d.border_color(hex(crate::UBER)).text_color(hex(crate::UBER)))
                            .on_click(wire.listener(move |this, _, _, cx| this.toggle_uber(&session, cx)))
                    }))
                    // The tab's own control comes after what is the waifu's.
                    .child(
                        seg("tab-pop-out", "Pop out", false, None)
                            .on_click(wire.listener(move |this, _, window, cx| this.pop_out_tab(active, window, cx))),
                    ),
            );
        }
        bar.into_any_element()
    }

    /// The terminal shown in the active tab, if it is in terminal mode.
    pub(crate) fn active_terminal_view(&self, cx: &gpui::App) -> Option<gpui::Entity<crate::terminal::TerminalView>> {
        match self.tabs.get(self.active_tab) {
            Some(Tab::Chat { view, terminal: true, .. }) => view.read(cx).terminal_view(),
            Some(Tab::Terminal { view, .. }) => Some(view.clone()),
            _ => None,
        }
    }

    /// The active chat tab's body: the chat at the page's size, or the agent's terminal.
    pub(crate) fn tab_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if let Some(Tab::Terminal { view, .. }) = self.tabs.get(self.active_tab) {
            return Some(div().size_full().min_w_0().min_h_0().child(view.clone()).into_any_element());
        }
        if let Some(Tab::Panel { kind }) = self.tabs.get(self.active_tab) {
            let kind = *kind;
            let pad = crate::tokens::space::L;
            // The page is as wide as the window; the body is given what the padding leaves, as in its own window.
            let page_w = f32::from(window.viewport_size().width);
            // The Hall's tab keeps the window's right side for a chat: empty until a row is chosen, so that the
            // Hall does not change its width when one opens.
            let hall = kind == panels::PanelKind::NeedsYou;
            // The Board's tab keeps it for the quest chosen on it, as a quest window would show it.
            let board = kind == panels::PanelKind::QuestBoard;
            let beside = self.hall_chat.as_ref().filter(|_| hall).map(|(_, view)| view.clone());
            let beside_w = if hall {
                (page_w * 0.47).max(440.).min(page_w * 0.6)
            } else if board {
                (page_w * 0.4).max(420.).min(page_w * 0.55)
            } else {
                0.
            };
            let quest = self.board_quest.clone().filter(|_| board).map(|id| {
                div()
                    .id(SharedString::from(format!("board-quest-{id}")))
                    .size_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(px(pad))
                    .font_family(crate::tokens::UI_FONT)
                    .text_size(px(crate::tokens::text::BODY))
                    .text_color(hex(TEXT))
                    .child(self.quest_detail(&id, window, cx))
            });
            let width = f64::from(page_w - beside_w - pad * 2.).max(0.);
            let scroll = self.panel_scroll(kind).map(|(_, s)| s);
            let body = self.panel_body(kind, width, window, cx);
            // A page lays out and scrolls its own parts; the others scroll as a whole.
            let own_scroll = kind.menu().is_some();
            let panel = div()
                .id(SharedString::from(format!("panel-tab-{}", kind.id())))
                .h_full()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .when(own_scroll, |d| d.overflow_hidden())
                .when(!own_scroll, |d| d.overflow_y_scroll())
                .when_some(scroll.filter(|_| !own_scroll), |d, s| d.track_scroll(&s))
                .p(px(pad))
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::M))
                .font_family(crate::tokens::UI_FONT)
                .text_size(px(crate::tokens::text::BODY))
                .text_color(hex(TEXT))
                .child(body);
            return Some(
                div()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .bg(hex(0x1b1929))
                    .child(panel)
                    .children(board.then(|| {
                        div()
                            .id("board-quest")
                            .flex_none()
                            .w(px(beside_w))
                            .h_full()
                            .min_h_0()
                            .border_l_1()
                            .border_color(hex(EDGE))
                            .bg(hex(0x15131f))
                            .children(quest)
                    }))
                    .children(hall.then(|| {
                        div()
                            .id("hall-chat")
                            .flex_none()
                            .w(px(beside_w))
                            .h_full()
                            .min_h_0()
                            .border_l_1()
                            .border_color(hex(EDGE))
                            .bg(hex(0x15131f))
                            .children(beside.map(|view| view.cached(gpui::StyleRefinement::default().size_full())))
                    }))
                    .into_any_element(),
            );
        }
        if let Some(Tab::Archive { view }) = self.tabs.get(self.active_tab) {
            return Some(
                div()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .child(view.clone().cached(gpui::StyleRefinement::default().size_full()))
                    .into_any_element(),
            );
        }
        let Some(Tab::Chat { view, terminal, member }) = self.tabs.get(self.active_tab) else { return None };
        let (view, member) = (view.clone(), member.clone());
        if *terminal {
            // Opened by activate_tab; a render only reads it (opening here would notify the chat every frame).
            let Some(term) = view.read(cx).terminal_view() else {
                return Some(div().p(px(12.)).text_color(hex(DIM)).child("No terminal for this waifu.").into_any_element());
            };
            let live = self.hub.read(cx).member_by_terminal(&member.terminal).cloned().unwrap_or(member);
            let name = self.roster.characters.get(&live.character).map_or(live.character.clone(), |c| c.name.clone());
            let title = term.read(cx).title.clone();
            let _ = window;
            return Some(
                div()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(hex(0x101415))
                    .child(
                        div()
                            .flex_none()
                            .h(px(26.))
                            .px(px(10.))
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::S))
                            .bg(hex(PANEL))
                            .border_b_1()
                            .border_color(hex(EDGE))
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(DIM))
                            .child(div().text_color(hex(TEXT)).child(format!("{name}'s terminal · {}", live.terminal)))
                            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().child(title)),
                    )
                    .child(div().flex_1().min_h_0().min_w_0().child(term))
                    .into_any_element(),
            );
        }
        let chat = div().h_full().flex_1().min_w_0().min_h_0().child(view.cached(gpui::StyleRefinement::default().size_full()));
        // Her memories or the Key Items beside her chat: chat left, the panel right, half each.
        if let Some(kind) = self.chat_beside.as_ref().filter(|(t, _)| *t == member.terminal).map(|(_, k)| *k) {
            let half = f64::from(window.viewport_size().width) / 2. - 32.;
            let name = self.roster.characters.get(&member.character).map_or(member.character.clone(), |c| c.name.clone());
            let (icon, title, panel) = if kind == panels::PanelKind::Memories {
                // Beside her chat it is about her: the view lays itself out as narrow (her memories, no roster
                // beside them; the roster is a step back, as in a narrow window).
                (crate::memories::icon(&self.repo, 24), format!("{name}'s memories"), self.panel_body(kind, half.min(700.), window, cx))
            } else {
                (
                    img(self.repo.join("app/assets/ui/key_items/assets/ui/key_items.png")).size(px(24.)).into_any_element(),
                    "Key Items".to_string(),
                    self.panel_body(kind, half, window, cx),
                )
            };
            return Some(
                div()
                    .size_full()
                    .min_w_0()
                    .min_h_0()
                    .flex()
                    .child(chat)
                    .child(
                        div()
                            .id("chat-beside")
                            .h_full()
                            .w(gpui::relative(0.5))
                            .flex_none()
                            .min_h_0()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::M))
                            .p(px(16.))
                            .border_l_1()
                            .border_color(hex(EDGE))
                            .bg(hex(0x15131f))
                            .font_family(crate::tokens::UI_FONT)
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(TEXT))
                            .child(
                                div()
                                    .flex_none()
                                    .flex()
                                    .items_center()
                                    .gap(px(crate::tokens::space::S))
                                    .child(icon)
                                    .child(div().flex_1().min_w_0().text_color(hex(GOLD)).child(title))
                                    .child(
                                        crate::panels::button("chat-beside-close".into(), "×".into())
                                            .tooltip(|window, cx| gpui_component::tooltip::Tooltip::new("Close").build(window, cx))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.chat_beside = None;
                                                cx.notify();
                                            })),
                                    ),
                            )
                            .child(div().flex_1().min_h_0().child(panel)),
                    )
                    .into_any_element(),
            );
        }
        // The waifus she spawned, beside her chat.
        let live = self.hub.read(cx).member_by_terminal(&member.terminal).cloned().unwrap_or(member);
        let children = self.spawned_by(&live, cx);
        if children.is_empty() && self.child_chat.as_ref().is_some_and(|(p, ..)| *p == live.terminal) {
            self.child_chat = None;
        }
        if !children.is_empty() {
            let links = self.lineage_links.clone();
            return Some(self.lineage_body(chat, &live, children, links, cx));
        }
        Some(div().size_full().min_w_0().min_h_0().child(chat).into_any_element())
    }

    pub(crate) fn tabs_debug(&self, cx: &gpui::App) -> String {
        let names: Vec<String> = self
            .tabs
            .iter()
            .map(|t| match t {
                Tab::Hub => "hub".into(),
                Tab::Terminal { address, .. } => format!("shell:{address}"),
                Tab::Archive { .. } => "archive".into(),
                Tab::Panel { kind } => format!("panel:{}", kind.id()),
                Tab::Chat { member, terminal, .. } => format!("{}{}", member.terminal, if *terminal { ":terminal" } else { "" }),
            })
            .collect();
        format!(
            "tabs={names:?} active={} pinned={} beside_hall={:?} beside_board={:?} beside_chat={:?} beside_child={:?} notifications={} unseen={} inbox_open={} panel_keyboard={:?} away={:?} picked={}",
            self.active_tab,
            self.pinned_tabs,
            self.hall_chat.as_ref().map(|(m, _)| m.terminal.as_str()),
            self.board_quest.as_deref(),
            self.chat_beside.as_ref().map(|(t, k)| format!("{t}:{}", k.id())),
            self.child_chat.as_ref().map(|(p, m, _)| format!("{p}>{}", m.terminal)),
            self.notifications.entries.len(),
            self.notifications.unseen(),
            self.bell_open,
            {
                // Where the keyboard is in each panel Main draws itself, by panel.
                let mut held: Vec<(&str, String)> = self.panel_nav.iter().filter_map(|(k, (nav, _))| Some((k.id(), nav.held()?))).collect();
                held.sort();
                held
            },
            self.away.as_ref().map(|a| a.lines.iter().map(|l| format!("{}: {}", l.name, l.text)).collect::<Vec<_>>()),
            self.hub.read(cx).picked_members().len(),
        )
    }
}

/// A chat tab on its way to a new place in the bar.
pub(crate) struct TabDrag {
    from: usize,
    label: String,
}

/// What follows the pointer while a tab is dragged.
struct TabGhost(String);

impl gpui::Render for TabGhost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui::IntoElement {
        div()
            .px(px(10.))
            .py(px(5.))
            .text_size(px(crate::tokens::text::BODY))
            .bg(hex(PANEL))
            .border_1()
            .border_color(hex(GOLD))
            .rounded_t(px(6.))
            .text_color(hex(TEXT))
            .child(self.0.clone())
    }
}

/// The pin on a tab: pins it, or on a pinned tab unpins it.
fn pin_button(i: usize, pinned: bool, repo: &std::path::Path, wire: &Wire) -> gpui::Stateful<gpui::Div> {
    let said = if pinned { "Unpin this tab" } else { "Pin this tab" };
    div()
        .id(SharedString::from(format!("tab-pin-{i}")))
        .relative()
        .children(crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed).then(|| crate::probe::mark(&format!("tab-pin-{i}"))).flatten())
        .flex_none()
        .px(px(2.))
        .opacity(if pinned { 1.0 } else { 0.4 })
        .hover(|d| d.opacity(1.0))
        .cursor_pointer()
        .role(gpui::Role::Button)
        .aria_label(said)
        .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(said).build(w, cx))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(wire.listener(move |this, _, _, cx| {
            cx.stop_propagation();
            if pinned { this.unpin_tab(i, cx) } else { this.pin_tab(i, cx) }
        }))
        .child(img(repo.join("app/assets/chat/assets/icons/pin_40.png")).size(px(12.)))
}

/// Where tab `from` may be put when `to` is asked for: pinned tabs (the first `pinned` after the Hub) stay
/// among themselves, and so do the others.
fn within_group(n: usize, pinned: usize, from: usize, to: usize) -> usize {
    if n < 2 || from == 0 || from >= n {
        return from;
    }
    if from <= pinned { to.clamp(1, pinned) } else { to.clamp(pinned + 1, n - 1) }
}

/// Moving tab `from` to `to` among `n` (the Hub, at 0, never moves and is never displaced): where it
/// lands and which index the tab in front then has. `None` when nothing moves.
fn reorder(n: usize, from: usize, to: usize, active: usize) -> Option<(usize, usize)> {
    if n < 2 {
        return None;
    }
    let to = to.clamp(1, n - 1);
    if from == 0 || from >= n || from == to {
        return None;
    }
    let active = match active {
        a if a == from => to,
        a if from < a && to >= a => a - 1,
        a if from > a && to <= a => a + 1,
        a => a,
    };
    Some((to, active))
}

fn shell_directory(home: &std::path::Path) -> std::path::PathBuf {
    let developer = home.join("Developer");
    if developer.is_dir() { developer } else { home.to_owned() }
}

/// A chat tab's face, with a dot in the state's colour on it while the waifu waits for you: it asks, or its
/// reply is unread.
fn waiting_face(repo: &std::path::Path, character: &str, status: u32, waiting: bool) -> gpui::Div {
    div().relative().flex_none().size(px(18.)).child(crate::ui::portrait(repo, character, "idle", 18., true)).children(waiting.then(|| {
        div().absolute().top(px(-3.)).right(px(-3.)).size(px(8.)).rounded_full().border_1().border_color(hex(0x1a1626)).bg(hex(status))
    }))
}

#[cfg(test)]
mod tests {
    use super::{reorder, within_group};

    #[test]
    fn shell_starts_in_developer_directory_or_home() {
        let home = std::env::temp_dir().join(format!("waifu-shell-cwd-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        assert_eq!(super::shell_directory(&home), home);
        let developer = home.join("Developer");
        std::fs::write(&developer, "not a folder").unwrap();
        assert_eq!(super::shell_directory(&home), home);
        std::fs::remove_file(&developer).unwrap();
        std::fs::create_dir(&developer).unwrap();
        assert_eq!(super::shell_directory(&home), developer);
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn tabs_move_around_the_pinned_hub_and_the_front_tab_follows() {
        // Hub, A, B, C with B in front: A dropped on C goes last; B is now at 1.
        assert_eq!(reorder(4, 1, 3, 2), Some((3, 1)));
        // C dropped on the Hub lands first after it; B moves right.
        assert_eq!(reorder(4, 3, 0, 2), Some((1, 3)));
        // The tab in front moves with itself.
        assert_eq!(reorder(4, 2, 1, 2), Some((1, 1)));
        // The Hub never moves, and a drop on itself changes nothing.
        assert_eq!(reorder(4, 0, 2, 0), None);
        assert_eq!(reorder(4, 2, 2, 0), None);
        assert_eq!(reorder(1, 1, 0, 0), None);
        // Hub, two pinned, two others: each kind keeps to its own stretch of the bar.
        assert_eq!((within_group(5, 2, 1, 4), within_group(5, 2, 2, 0), within_group(5, 2, 1, 2)), (2, 1, 2));
        assert_eq!((within_group(5, 2, 4, 1), within_group(5, 2, 3, 9), within_group(5, 2, 3, 4)), (3, 4, 4));
        assert_eq!((within_group(5, 2, 0, 3), within_group(5, 0, 2, 0), within_group(5, 4, 4, 1)), (0, 1, 1));
    }
}
