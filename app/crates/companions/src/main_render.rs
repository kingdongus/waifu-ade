//! The window as drawn: the tab bar, the Hub or a tab, the floating windows, toasts and popups over them.
use super::{Content, Main, SELFTEST, panels, skip, tabs, ui};
use crate::chat::ChatPlacement;
use companion_hub::world::Member;
use gpui::prelude::*;
use gpui::{AnyElement, Bounds, Context, DispatchPhase, MouseMoveEvent, MouseUpEvent, Pixels, Window, div};
use gpui_component::WindowExt;
use gpui_component::notification::Notification;
use panels::PanelKind;
use std::collections::HashSet;
use tabs::{TAB_H, Tab};
use ui::hex;

/// What a non-chat window's body draws.
pub(crate) enum Body {
    Panel(PanelKind),
    Quest(String),
    Worktree,
    Cleanup,
}

impl Render for Main {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.rpg.begin();
        if let Some(page) = self.menu_restore_focus.take() {
            self.menus[&page].update(cx, |v, cx| v.restore_focus(window, cx));
        }
        if let Some(focus) = self.quest_restore_focus.take() {
            window.focus(&focus, cx);
        }
        if self.hall_restore_focus {
            self.hall_restore_focus = false;
            self.hall.update(cx, |v, cx| v.restore_focus(window, cx));
        }
        if self.journal_restore_focus {
            self.journal_restore_focus = false;
            self.journal.update(cx, |v, cx| v.restore_focus(window, cx));
        }
        for (title, message) in std::mem::take(&mut self.sticky_toasts) {
            self.record_notification(&title, &message, None, cx);
            window.push_notification(Notification::new().message(message).title(title).autohide(false), cx);
        }
        for (title, message) in std::mem::take(&mut self.hints) {
            window.push_notification(Notification::new().message(message).title(title), cx);
        }
        for (title, message) in std::mem::take(&mut self.toasts) {
            self.record_notification(&title, &message, None, cx);
            let note = Notification::new().message(message);
            window.push_notification(if title.is_empty() { note } else { note.title(title) }, cx);
        }
        // The page is what lies under the tab bar: windows, cascades and the menu are placed in it.
        // Its box was measured a frame ago; before the first frame the window less the bar stands in.
        let (_, _, pw, ph) = self.page_box.get();
        self.viewport = if pw > 0.0 && ph > 0.0 {
            (pw, ph)
        } else {
            let vs = window.viewport_size();
            (f64::from(vs.width), f64::from(vs.height) - f64::from(TAB_H))
        };
        let page_box = self.page_box.clone();
        let ruler = gpui::canvas(
            move |b: Bounds<Pixels>, _, _| {
                page_box.set((f64::from(b.origin.x), f64::from(b.origin.y), f64::from(b.size.width), f64::from(b.size.height)))
            },
            |_, _, _, _| (),
        )
        .absolute()
        .size_full();
        let members = self.hub.read(cx).members();
        if members != self.hub_members.as_slice() {
            self.hub_members = members.to_vec();
            // A queue whose waifu has left the field has nobody to go to. An empty field is a lost connection
            // to herdr-core, not every waifu gone: the queues are kept through it.
            let live = &self.hub_members;
            if !live.is_empty() {
                self.queued_chats.retain(|(t, _)| live.iter().any(|m| m.terminal == *t));
            }
            if !self.queues_restored && !self.hub_members.is_empty() {
                self.queues_restored = true;
                self.restore_queues(window, cx);
            }
            if self.snapshot.is_none() {
                self.rebuild_quests(); // the board fallback reads the field's sessions
            }
            // The Machine samples whether or not it is shown: it is told who is on the field.
            let members = self.hub_members.clone();
            self.machine.update(cx, |v, cx| v.set_members(&members, cx));
        }
        // And which quests they work on (the same list as before is only compared).
        let quests = self.quest_watch.quests();
        self.machine.update(cx, |v, _| v.set_quests(quests));
        let busy = self.busy.clone();
        self.hub.update(cx, |h, _| h.set_busy(&busy));
        let targets = companion_hub::hearth::Target::ALL;
        let active = targets.into_iter().filter(|&t| PanelKind::from_hearth(t).is_some_and(|k| self.panel_open(k))).collect();
        let hearth_inset = f64::from(self.menu_dock.visible_height() + 52.);
        self.hub.update(cx, |h, _| {
            h.set_hearth_navigation(active);
            h.set_hearth_inset(hearth_inset);
        });
        // Quests: who is on one (a badge over the head), and what was just completed (coins and skulls fly).
        let (questing, rewards) = (self.quest_watch.questing().clone(), self.quest_watch.take_rewards());
        let notified = self.inbox.unread_sessions();
        let uber = self.sync_uber(cx);
        let (mut held, mut failed) = (self.awake.held(), self.awake.error.is_some());
        if SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
            match std::env::var("WAIFU_UBER_POWER").as_deref() {
                Ok("pending") => {
                    held = false;
                    failed = false;
                }
                Ok("unavailable") => {
                    held = false;
                    failed = true;
                }
                _ => {}
            }
        }
        self.hub.update(cx, |h, _| {
            h.set_questing(questing, self.quest_watch.efforts().clone());
            h.set_notified(notified);
            h.set_uber(uber, held, failed);
            for (id, key, coins, skulls) in rewards {
                h.deliver(&id, &key, coins, skulls);
            }
        });
        // A waifu started from the Wayfinder: once she is on the field, the Hub follows her and her chat opens.
        if let Some((terminal, since)) = self.arriving.clone() {
            if let Some(member) = self.hub.read(cx).member_by_terminal(&terminal).cloned() {
                self.arriving = None;
                if self.active_tab == 0 {
                    self.hub.update(cx, |h, cx| {
                        h.focus_member(&terminal, cx);
                    });
                }
                self.open_member(member, window, cx);
            } else if since.elapsed() > std::time::Duration::from_secs(60) {
                self.arriving = None;
                self.toasts.push(("New waifu".into(), "The new waifu has not shown on the field after a minute: see the Party.".into()));
            }
        }
        self.refresh_board(false, cx);
        self.refresh_observe(false, cx);
        self.refresh_inbox(false, cx);
        self.push_notice_toasts(window, cx);
        // Chats in view mark their companions' finished turns as seen.
        // Keyed by the session the chat shows: the live spawn on that terminal, not the one the window opened with.
        crate::card_effects::configure(self.settings.reduced_motion);
        let active = window.is_window_active() || SELFTEST.load(std::sync::atomic::Ordering::Relaxed);
        let shown: HashSet<String> = if active {
            let hub = self.hub.read(cx);
            let hub_page = self.active_tab == 0;
            self.wins
                .iter()
                .filter(|w| hub_page && !w.folded)
                .filter_map(|w| match &w.content {
                    Content::Chat { member, .. } => hub.member_by_terminal(&member.terminal).map(Member::key),
                    _ => None,
                })
                .chain(self.tabs.get(self.active_tab).and_then(|t| match t {
                    Tab::Chat { member, .. } => hub.member_by_terminal(&member.terminal).map(Member::key),
                    Tab::Hub | Tab::Archive { .. } | Tab::Panel { .. } | Tab::Terminal { .. } => None,
                }))
                // The chat of a waifu she spawned, beside hers.
                .chain(self.shown_child_chat().and_then(|(_, m, _)| hub.member_by_terminal(&m.terminal).map(Member::key)))
                .collect()
        } else {
            Default::default()
        };
        // A chat in view shows what its companion wrote: its notices count as read (they stay listed).
        let seen: Vec<String> =
            self.inbox.notices.iter().filter(|n| n.unread() && shown.contains(&n.session())).map(|n| n.id.clone()).collect();
        for id in seen {
            self.mark_notices(companion_state::inbox::Which::Id(id), "read", cx);
        }
        let hub_visible = self.active_tab == 0;
        if !hub_visible || !self.wins.iter().any(|w| !w.folded && matches!(w.content, Content::Panel(PanelKind::NeedsYou))) {
            self.hub.update(cx, |h, cx| h.highlight_member(None, cx));
        }
        // The Hub animates in the background too, unless the setting pauses it; read marks still need the focus.
        let watched = active || !self.settings.pause_unfocused;
        #[cfg(feature = "selftest")]
        let watched = watched && !*crate::selftest::PAUSE_HUB;
        for w in &self.wins {
            if let Content::Chat { view, member } = &w.content {
                let live = self.hub.read(cx).member_by_terminal(&member.terminal).unwrap_or(member);
                let context = format!(
                    "{} · {}",
                    companion_hub::world::basename(&live.project),
                    if live.name.is_empty() { companion_hub::world::basename(&live.worktree) } else { &live.name }
                );
                let uber = self.settings.uber.contains(&live.key());
                view.update(cx, |v, cx| {
                    v.set_presentation(uber, self.settings.reduced_motion, ChatPlacement::Floating, context, cx);
                    // Every chat that can be seen moves, whichever window is in front: a waifu at work shows it.
                    v.set_watched(watched && hub_visible && !w.folded, cx);
                    v.set_minimized(w.folded, active && hub_visible, cx);
                });
            }
        }
        for (i, tab) in self.tabs.iter().enumerate() {
            if let Tab::Terminal { view, .. } = tab {
                let client = self.core.read(cx).client.clone();
                view.update(cx, |v, cx| v.set_client(client, cx));
            }
            if let Tab::Chat { view, terminal, member } = tab {
                let live = self.hub.read(cx).member_by_terminal(&member.terminal).unwrap_or(member);
                let context = format!(
                    "{} · {}",
                    companion_hub::world::basename(&live.project),
                    if live.name.is_empty() { companion_hub::world::basename(&live.worktree) } else { &live.name }
                );
                let uber = self.settings.uber.contains(&live.key());
                view.update(cx, |v, cx| {
                    v.set_presentation(uber, self.settings.reduced_motion, ChatPlacement::Tab, context, cx);
                    v.set_watched(watched && i == self.active_tab && !terminal, cx);
                    v.set_minimized(false, false, cx);
                });
            }
        }
        // The chat beside the Hall is in view while the Hall's tab is, whatever her window or tab is told above.
        if self.hall_tab_shown()
            && let Some((member, view)) = &self.hall_chat
        {
            let live = self.hub.read(cx).member_by_terminal(&member.terminal).unwrap_or(member);
            let context = format!(
                "{} · {}",
                companion_hub::world::basename(&live.project),
                if live.name.is_empty() { companion_hub::world::basename(&live.worktree) } else { &live.name }
            );
            let uber = self.settings.uber.contains(&live.key());
            view.update(cx, |v, cx| {
                v.set_presentation(uber, self.settings.reduced_motion, ChatPlacement::Tab, context, cx);
                v.set_watched(watched, cx);
                v.set_minimized(false, false, cx);
            });
        }
        // So is the chat of a waifu she spawned, beside hers in her tab.
        if let Some((_, member, view)) = self.shown_child_chat() {
            let live = self.hub.read(cx).member_by_terminal(&member.terminal).unwrap_or(member);
            let context = format!(
                "{} · {}",
                companion_hub::world::basename(&live.project),
                if live.name.is_empty() { companion_hub::world::basename(&live.worktree) } else { &live.name }
            );
            let uber = self.settings.uber.contains(&live.key());
            view.update(cx, |v, cx| {
                v.set_presentation(uber, self.settings.reduced_motion, ChatPlacement::SpawnedBesideParent, context, cx);
                v.set_watched(watched, cx);
                v.set_minimized(false, false, cx);
            });
        }
        self.hub.update(cx, |h, _| h.set_shown(shown, watched, hub_visible));
        let tab_bar = self.retained_tab_bar(cx);
        let palette = self.palette.clone();
        let root = || div().id("main").relative().size_full().flex().flex_col().bg(hex(0x0a0a16));
        // The notification inbox lies over the whole window, under its bell in the bar.
        let inbox = self.bell_open.then(|| self.notifications_layer(window, cx));
        if let Some(body) = self.tab_body(window, cx) {
            let page = div().id("page").relative().flex_1().min_h_0().min_w_0().child(ruler).child(body);
            let away = self.away_layer(cx);
            return root().child(tab_bar).child(page).children(inbox).children(away).children(palette);
        }
        let mut order: Vec<(u32, usize)> = self.wins.iter().enumerate().map(|(i, w)| (w.z, i)).collect();
        order.sort();
        let windows: Vec<AnyElement> = order.into_iter().map(|(_, i)| self.window(i, window, cx)).collect();
        // A window drag crosses the window being dragged, which occludes the root: window-level hooks
        // follow the pointer and end the drag on release wherever it lands.
        let hooks = self.drag.is_some().then(|| {
            let weak = cx.entity().downgrade();
            gpui::canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let (w1, w2) = (weak.clone(), weak);
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            let _ = w1.update(cx, |m, cx| m.drag_to(ev.position, cx));
                        }
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            let _ = w2.update(cx, |m, cx| {
                                if m.drag.take().is_some() {
                                    cx.notify();
                                }
                            });
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });
        let bar = self.bar(window, cx);
        let menu = self.menu.clone().map(|(m, x, y)| self.sprite_menu(m, x, y, cx));
        let worktree_popup = self.worktree_menu.clone().map(|(path, x, y)| self.worktree_popup(path, x, y, cx));
        // Only over the Hub, and only while its island is there.
        if self.active_tab != 0 {
            self.debug_menu = None;
        }
        let debug_popup = self.debug_menu.and_then(|(id, x, y)| self.debug_popup(id, x, y, cx));
        if debug_popup.is_none() {
            self.debug_menu = None;
        }
        let rename = self.rename_overlay(window, cx);
        let page = div()
            .id("page")
            .relative()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .flex()
            .flex_col()
            .child(ruler)
            .child(div().flex_1().min_h_0().relative().child(div().absolute().inset_0().children((!skip("hub")).then(|| self.hub.clone()))))
            .children(windows)
            .children(hooks)
            .children(menu)
            .children(worktree_popup)
            .children(debug_popup)
            .children(rename)
            .child(self.reward_flight(cx))
            .children((!skip("bar")).then_some(bar))
            .children(self.waifudex_preview.clone())
            .children(self.waifudex_dispatch.clone());
        let away = self.away_layer(cx);
        let bulk = self.bulk_bar(window, cx);
        let stranded = self.stranded_bar(cx);
        root()
            .children((!skip("tabbar")).then_some(tab_bar))
            .child(page)
            .children(bulk)
            .children(stranded)
            .children(inbox)
            .children(away)
            .children(palette)
    }
}
