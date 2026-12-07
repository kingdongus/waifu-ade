//! The floating windows over the Hub: opening a chat, a panel, a quest or a worktree in one, raising, dragging and closing them, and drawing one.
use super::{
    Body, CHAT_BG, CharacterChoice, Content, FloatingWin, GOLD, Main, TEXT, TITLE_BG, TITLE_H, WinDrag, chat, floating, panels, rpg, tabs,
    ui,
};
use chat::ChatView;
use companion_chat::colors;
use companion_hub::world::{Member, WindowBox, clamp_window};
use gpui::prelude::*;
use gpui::{AnyElement, App, Context, Entity, MouseButton, MouseDownEvent, Pixels, SharedString, StyleRefinement, Window, div, img, px};
use gpui_component::IndexPath;
use gpui_component::select::SelectState;
use panels::PanelKind;
use tabs::Tab;
use ui::{hex, parse_hex};

impl Main {
    pub(crate) fn raise(&mut self, key: &str) {
        self.z += 1;
        if let Some(w) = self.wins.iter_mut().find(|w| w.key == key) {
            w.z = self.z;
        }
    }

    /// Opens or raises the member's chat.
    pub(crate) fn open_member(&mut self, member: Member, window: &mut Window, cx: &mut Context<Self>) {
        // A chat already in a tab is shown there: one chat per terminal, wherever it lives.
        if let Some(i) = self.tab_of(&member.terminal) {
            if let Some(Tab::Chat { member: m, .. }) = self.tabs.get_mut(i) {
                *m = member;
            }
            self.activate_tab(i, window, cx);
            return;
        }
        // Her chat is, or is about to be, a window on the Hub's page: asked for from a panel's tab, the Hub
        // comes to the front with it.
        self.leave_panel_tab();
        // One window per terminal: a companion respawned in the same terminal takes over its window.
        if let Some(w) =
            self.wins.iter_mut().find(|w| matches!(&w.content, Content::Chat { member: m, .. } if m.terminal == member.terminal))
        {
            w.folded = false;
            if let Content::Chat { member: m, view } = &mut w.content {
                *m = member;
                view.update(cx, |v, cx| {
                    v.jump_to_bottom(cx);
                    v.focus_input(window, cx)
                });
            }
            let key = w.key.clone();
            self.raise(&key);
            cx.notify();
            return;
        }
        // The chat beside the Hall, if it is hers, moves into the window: she has one chat.
        // So does her chat beside her parent's.
        let beside = self
            .hall_chat
            .take_if(|(m, _)| m.terminal == member.terminal)
            .map(|(_, view)| view)
            .or_else(|| self.child_chat.take_if(|(_, m, _)| m.terminal == member.terminal).map(|(_, _, view)| view));
        let view = beside.unwrap_or_else(|| self.make_chat(&member, window, cx));
        self.push_chat_window(member, view, window, cx);
    }

    /// A chat as a new floating window at the next cascade step, focused.
    pub(crate) fn push_chat_window(&mut self, member: Member, view: Entity<ChatView>, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_panel_tab();
        let n = (self.wins.iter().filter(|w| matches!(w.content, Content::Chat { .. })).count() % 5) as f64;
        let (vw, vh) = self.viewport;
        // 40 % of the page's width and 70 % of its height, never smaller than 620 × 520 (clamped to the page).
        let (w, h) = (f64::max(620.0, vw * 0.4), f64::max(520.0, vh * 0.7));
        let bx = clamp_window(WindowBox { x: 24.0 + n * 32.0, y: 24.0 + n * 24.0, w, h }, vw, vh, None);
        view.update(cx, |v, cx| {
            v.jump_to_bottom(cx);
            v.focus_input(window, cx)
        });
        self.z += 1;
        self.wins.push(FloatingWin {
            key: format!("chat-{}", member.key()),
            content: Content::Chat { member, view },
            bx,
            folded: false,
            z: self.z,
        });
        self.sync_chat_vitals(cx);
        cx.notify();
    }

    /// Takes up the queues saved when the app last ran, for the sessions still on the field: each one's chat
    /// is made, out of view, and sends them as a chat left open would.
    pub(crate) fn restore_queues(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = match companion_state::chat_drafts::all(&companion_state::waifu_home()) {
            Ok(saved) => saved,
            Err(e) => {
                self.toasts.push(("Queued messages".into(), format!("Could not read the saved queues: {e}")));
                return;
            }
        };
        for (_, _, payload) in saved {
            let Ok(session) = serde_json::from_str::<companion_state::workspace_view::SavedSession>(&payload) else { continue };
            if session.queue.is_empty() || self.chat(&session.terminal).is_some() {
                continue;
            }
            let Some(member) = self.hub_members.iter().find(|m| session.matches(&m.terminal, &m.spawn)).cloned() else { continue };
            let view = self.make_chat(&member, window, cx);
            view.update(cx, |v, cx| v.sync_local_draft(window, cx));
            self.queued_chats.retain(|(t, _)| *t != member.terminal);
            if view.read(cx).has_queue() {
                self.queued_chats.push((member.terminal.clone(), view));
            }
        }
    }

    /// ⌘J: the chat of the waifu who has waited longest for the user; again, the next one.
    pub(crate) fn next_waiting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let waiting = self.hub.read(cx).waiting();
        match companion_hub::waiting::next(&waiting, self.jumped_to.as_ref()).cloned() {
            Some(to) => {
                let terminal = to.terminal.clone();
                self.jumped_to = Some(to);
                self.open_terminal(&terminal, window, cx);
            }
            None => {
                self.jumped_to = None;
                self.hints.push(("Nobody is waiting".into(), "No waifu needs you, and every reply has been read.".into()));
                cx.notify();
            }
        }
    }

    /// `--terminal T`: one chat for a companion named on the command line, as the Hub knows it.
    pub(crate) fn open_terminal(&mut self, terminal: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(member) = self.hub.read(cx).member_by_terminal(terminal).cloned() else { return };
        self.open_member(member, window, cx);
    }

    /// The bottom bar's buttons open and close the panels.
    pub(crate) fn toggle_panel(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        // A panel that fills a tab is shown there: asking for it brings its tab to the front.
        if let Some(i) = self.panel_tab(kind) {
            self.active_tab = i;
            self.menu = None;
            if let Some(page) = kind.menu() {
                self.menus[&page].update(cx, |v, cx| v.open(cx));
            }
            cx.notify();
            return;
        }
        if let Some(i) = self.wins.iter().position(|w| matches!(&w.content, Content::Panel(k) if *k == kind)) {
            self.wins.remove(i);
            self.panel_entering.remove(&kind);
            if kind == PanelKind::KeyItems {
                self.inventory.update(cx, |v, cx| v.closed(cx));
            }
            if let Some(page) = kind.menu() {
                self.menu_restore_focus = Some(page);
                self.hub.update(cx, |h, cx| h.highlight_member(None, cx));
            }
            if kind == PanelKind::Leaderboard {
                self.hall_restore_focus = true;
            }
            if kind == PanelKind::Quests {
                self.journal_restore_focus = true;
            }
            cx.notify();
            return;
        }
        self.leave_panel_tab();
        if !self.view_session.restoring {
            if let Some(page) = kind.menu() {
                self.menus[&page].update(cx, |v, cx| v.open(cx));
            }
            if kind == PanelKind::Quests {
                self.journal.update(cx, |v, cx| v.open(cx));
            }
            if kind == PanelKind::Leaderboard {
                self.hall.update(cx, |v, cx| v.open(cx));
            }
        }
        if kind == PanelKind::Memories {
            self.memories.update(cx, |v, cx| v.reload(cx));
        }
        if kind == PanelKind::Machine && !self.view_session.restoring {
            self.machine.update(cx, |v, cx| v.open(cx));
        }
        let n = self.wins.iter().filter(|w| matches!(w.content, Content::Panel(_))).count() as f64;
        let (w, h) = kind.size();
        let (vw, vh) = self.viewport;
        let bx = clamp_window(WindowBox { x: 36.0 + n * 28.0, y: 36.0 + n * 24.0, w, h }, vw, vh, None);
        if kind == PanelKind::KeyItems {
            let projects = self.hub_members.iter().map(|m| m.project.clone()).chain(self.settings.biomes.keys().cloned()).collect();
            self.inventory.update(cx, |v, cx| v.set_projects(projects, cx));
        }
        if matches!(kind, PanelKind::QuestBoard | PanelKind::Quests | PanelKind::Leaderboard | PanelKind::Party) {
            self.refresh_board(true, cx);
            self.refresh_observe(true, cx);
        }
        // The Party, the Beacon, the Waifudex and the Bestiary open with the keyboard on their first card
        // (Broadcast and Projects leave it for their text fields).
        if !self.view_session.restoring && matches!(kind, PanelKind::Party | PanelKind::Beacon | PanelKind::Waifudex | PanelKind::Bestiary)
        {
            self.panel_entering.entry(kind).or_default().start();
        }
        self.z += 1;
        self.wins.push(FloatingWin { key: format!("panel-{}", kind.id()), content: Content::Panel(kind), bx, folded: false, z: self.z });
        cx.notify();
    }

    /// The quest in its own window, one per quest.
    pub(crate) fn open_quest(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        // The Board in a tab shows the quest beside it.
        if self.board_tab_shown() {
            self.quest_choice(id, window, cx);
            self.board_quest = Some(id.to_string());
            cx.notify();
            return;
        }
        self.leave_panel_tab();
        let key = format!("quest-{id}");
        if self.wins.iter().any(|w| w.key == key) {
            self.raise(&key);
            if let Some(w) = self.wins.iter_mut().find(|w| w.key == key) {
                w.folded = false;
            }
            if let Some((focus, _)) = self.quest_focus.get(id) {
                window.focus(focus, cx);
            }
            cx.notify();
            return;
        }
        self.quest_choice(id, window, cx);
        let launcher = window.focused(cx);
        let focus = cx.focus_handle();
        if !self.view_session.restoring {
            window.focus(&focus, cx);
        }
        self.quest_focus.insert(id.to_string(), (focus, launcher));
        let n = self.wins.iter().filter(|w| matches!(w.content, Content::Quest(_))).count() as f64;
        let (vw, vh) = self.viewport;
        let bx = clamp_window(WindowBox { x: 120.0 + n * 28.0, y: 60.0 + n * 24.0, w: 620.0, h: 640.0 }, vw, vh, None);
        self.z += 1;
        self.wins.push(FloatingWin { key, content: Content::Quest(id.to_string()), bx, folded: false, z: self.z });
        cx.notify();
    }

    /// The quest's "Assign to" choice: Random first, then the roster by name. One per quest, made once.
    fn quest_choice(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.quest_assignee.contains_key(id) {
            return;
        }
        let mut people: Vec<CharacterChoice> =
            self.roster.characters.iter().map(|(id, c)| CharacterChoice { id: id.clone(), title: c.name.clone() }).collect();
        people.sort_by(|a, b| a.title.cmp(&b.title));
        let mut choices = vec![CharacterChoice { id: "random".into(), title: "Random".into() }];
        choices.extend(people);
        let select = cx.new(|cx| SelectState::new(choices, Some(IndexPath::new(0)), window, cx));
        self.quest_assignee.insert(id.to_string(), select);
    }

    /// The worktree editor's window.
    pub(crate) fn open_worktree_window(&mut self, cx: &mut Context<Self>) {
        if self.wins.iter().any(|w| matches!(w.content, Content::Worktree)) {
            self.raise("worktree");
            cx.notify();
            return;
        }
        let (vw, vh) = self.viewport;
        let bx = clamp_window(WindowBox { x: vw / 2.0 - 240.0, y: vh / 2.0 - 200.0, w: 480.0, h: 400.0 }, vw, vh, None);
        self.z += 1;
        self.wins.push(FloatingWin { key: "worktree".into(), content: Content::Worktree, bx, folded: false, z: self.z });
        cx.notify();
    }

    /// The panel is open, as a floating window or in a tab of its own.
    pub(crate) fn panel_open(&self, kind: PanelKind) -> bool {
        self.wins.iter().any(|w| matches!(&w.content, Content::Panel(k) if *k == kind)) || self.panel_tab(kind).is_some()
    }

    /// A floating window is about to open, and those live on the Hub's page: from a panel's tab, the Hub
    /// comes to the front, or the window would open where it cannot be seen.
    /// The Dispatch Hall's tab is in front: what it opens is shown beside it.
    pub(crate) fn board_tab_shown(&self) -> bool {
        matches!(self.tabs.get(self.active_tab), Some(crate::tabs::Tab::Panel { kind: PanelKind::QuestBoard }))
    }

    pub(crate) fn hall_tab_shown(&self) -> bool {
        matches!(self.tabs.get(self.active_tab), Some(crate::tabs::Tab::Panel { kind: PanelKind::NeedsYou }))
    }

    /// Her chat (or her terminal) beside the Hall, in the Hall's tab.
    /// `focus`: the message field takes the keyboard (asked for by name, not shown along with a chosen row).
    pub(crate) fn open_beside_hall(&mut self, member: Member, terminal: bool, focus: bool, window: &mut Window, cx: &mut Context<Self>) {
        let view = self.chat(&member.terminal).unwrap_or_else(|| self.make_chat(&member, window, cx));
        view.update(cx, |v, cx| {
            if terminal {
                v.show_terminal(cx);
            } else {
                v.set_terminal(false, cx);
                v.jump_to_bottom(cx);
                if focus {
                    v.focus_input(window, cx);
                }
            }
        });
        self.hall_chat = Some((member, view));
        cx.notify();
    }

    pub(crate) fn leave_panel_tab(&mut self) {
        if matches!(self.tabs.get(self.active_tab), Some(crate::tabs::Tab::Panel { .. })) {
            self.active_tab = 0;
        }
    }

    /// Where a window whose kept box is `wanted` is drawn on the page now. `rpg`: not a chat.
    pub(crate) fn frame_of(&self, rpg: bool, wanted: WindowBox, folded: bool) -> floating::Frame {
        floating::frame(rpg, wanted, self.viewport, folded, floating::dock_clearance(self.menu_dock.visible_height()))
    }

    /// The pointer moved during a window move or resize.
    pub(crate) fn drag_to(&mut self, pos: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let Some(d) = &self.drag else { return };
        let (vw, vh) = self.viewport;
        let (key, from, start, resize) = match d {
            WinDrag::Move { key, from, start } => (key.clone(), *from, *start, false),
            WinDrag::Resize { key, from, start } => (key.clone(), *from, *start, true),
        };
        let (dx, dy) = (f64::from(pos.x - from.x), f64::from(pos.y - from.y));
        if let Some(w) = self.wins.iter_mut().find(|w| w.key == key) {
            let want = if resize {
                WindowBox { w: start.w + dx, h: start.h + dy, ..start }
            } else {
                WindowBox { x: start.x + dx, y: start.y + dy, ..start }
            };
            // Kept clamped to the page alone, not to the dock (see `frame_of`), so an untouched
            // window keeps its size when the dock that made it shorter on screen slides away.
            // A drag starts from the box as drawn, though: moved over a tall dock, it keeps
            // the shorter size.
            w.bx = clamp_window(want, vw, vh, w.folded.then_some(TITLE_H as f64 + 4.0));
            cx.notify();
        }
    }

    pub(crate) fn close(&mut self, key: &str, cx: &mut Context<Self>) {
        if let Some(view) = self.wins.iter().find_map(|w| match &w.content {
            Content::Chat { view, .. } if w.key == key => Some(view.clone()),
            _ => None,
        }) && !view.update(cx, |v, cx| v.flush_draft(cx))
        {
            return;
        }
        if key == "panel-leaderboard" {
            self.hall_restore_focus = true;
        }
        if key == "panel-quests" {
            self.journal_restore_focus = true;
        }
        if key == "worktree" && self.worktree_edit.as_ref().is_some_and(|e| e.busy) {
            return; // a removal under way keeps its window until it is done or failed
        }
        if key == "worktree" {
            self.worktree_edit = None;
        }
        if key == "cleanup" {
            if self.cleanup.as_ref().is_some_and(|c| c.progress.is_some()) {
                return; // a cleanup under way keeps its window until it is done
            }
            self.cleanup = None;
        }
        if let Some(id) = key.strip_prefix("quest-") {
            if let Some((_, launcher)) = self.quest_focus.remove(id) {
                self.quest_restore_focus = launcher;
            }
            self.quest_assignee.remove(id);
            self.quest_edit.remove(id);
            self.notices.remove(&format!("quest:{id}")); // a notice about a form that is gone would mislead later
        }
        if let Some(page) = key.strip_prefix("panel-").and_then(PanelKind::parse).and_then(PanelKind::menu) {
            self.menu_restore_focus = Some(page);
        }
        if key.starts_with("panel-") {
            self.hub.update(cx, |h, cx| h.highlight_member(None, cx));
        }
        if key == "panel-key-items" {
            self.inventory.update(cx, |v, cx| v.closed(cx));
        }
        if key == "panel-bestiary" {
            self.bestiary.stop_preview();
        }
        self.wins.retain(|w| w.key != key);
        cx.notify();
    }

    /// One floating window: title bar (portrait or icon, title, state chip, fold, close), its content, a resize grip.
    pub(crate) fn window(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let journal_window = matches!(self.wins[i].content, Content::Panel(PanelKind::Quests));
        let hall_window = matches!(self.wins[i].content, Content::Panel(PanelKind::Leaderboard));
        let menu_window = matches!(self.wins[i].content, Content::Panel(k) if k.menu().is_some());
        let retained_panel = journal_window
            || hall_window
            || menu_window
            || matches!(self.wins[i].content, Content::Panel(PanelKind::KeyItems | PanelKind::Memories | PanelKind::Bestiary));
        let rpg_window = !matches!(self.wins[i].content, Content::Chat { .. });
        let quest_focus =
            if let Content::Quest(id) = &self.wins[i].content { self.quest_focus.get(id).map(|(f, _)| f.clone()) } else { None };
        let journal_skin = self.rpg.clone();
        let key = self.wins[i].key.clone();
        let folded = self.wins[i].folded;
        let floating::Frame { title_h, folded_h, bx } = self.frame_of(rpg_window, self.wins[i].bx, folded);
        // What the title bar shows: the live member for a chat, the panel's name otherwise.
        let (plate, title, face, _live_state, body_kind, chat_view) = match &self.wins[i].content {
            Content::Chat { member, view } => {
                let live = self.hub.read(cx).member_by_terminal(&member.terminal).cloned();
                let m = live.clone().unwrap_or_else(|| member.clone()); // the title follows the field: renamed worktrees, a respawn
                let ch = self.roster.characters.get(&m.character);
                let plate = ch.map_or(hex(colors::LIGHT), |ch| parse_hex(&ch.plate));
                let name = ch.map_or(m.character.as_str(), |ch| ch.name.as_str());
                let title = floating::chat_title(name, &m);
                let face = Some(ui::portrait(&self.repo, &m.character, "idle", 32., true));
                (plate, title, face, live.map(|m| (m.state, m.news)), None, Some(view.clone()))
            }
            Content::Panel(kind) => (
                hex(GOLD),
                kind.title().to_string(),
                Some(if let Some(page) = kind.menu() {
                    self.rpg.art(&format!("completion/decor/{}_crest_96x64.png", page.theme().name()), 48.)
                } else if *kind == PanelKind::Leaderboard {
                    self.rpg.art("hall/icons/trophy_gold_32.png", 32.)
                } else {
                    if *kind == PanelKind::Memories {
                        crate::memories::icon(&self.repo, 32)
                    } else if *kind == PanelKind::Waifudex {
                        crate::waifudex::menu_icon(&self.repo, 32, false, window)
                    } else if *kind == PanelKind::Bestiary {
                        crate::bestiary::menu_icon(&self.repo, 32, false, window)
                    } else if *kind == PanelKind::KeyItems {
                        img(self.repo.join("app/assets/ui/key_items/assets/ui/key_items.png")).size(px(32.)).into_any_element()
                    } else {
                        img(self.repo.join("app/assets/icons/menu").join(kind.icon())).size(px(28.)).into_any_element()
                    }
                }),
                None,
                Some(Body::Panel(*kind)),
                None,
            ),
            Content::Quest(id) => {
                let title = self.quests().iter().find(|q| q.id == *id).map_or("Quest".to_string(), |q| format!("Quest · {}", q.title));
                (
                    hex(GOLD),
                    title,
                    Some(img(self.repo.join("app/assets/icons/menu").join(PanelKind::Quests.icon())).size(px(28.)).into_any_element()),
                    None,
                    Some(Body::Quest(id.clone())),
                    None,
                )
            }
            Content::Worktree => {
                let title = floating::worktree_title(self.worktree_edit.as_ref().map(|e| e.mode)).to_string();
                (
                    hex(GOLD),
                    title,
                    Some(img(self.repo.join("app/assets/icons/menu").join(PanelKind::Party.icon())).size(px(28.)).into_any_element()),
                    None,
                    Some(Body::Worktree),
                    None,
                )
            }
            Content::Cleanup => (
                hex(GOLD),
                self.cleanup_title(),
                Some(img(self.repo.join("app/assets/icons/menu").join(PanelKind::Party.icon())).size(px(28.)).into_any_element()),
                None,
                Some(Body::Cleanup),
                None,
            ),
        };
        let window_label = title.clone();
        let (k_down, k_move, k_fold, k_close, k_resize) = (key.clone(), key.clone(), key.clone(), key.clone(), key.clone());
        let (start_move, start_resize) = (bx, bx);
        let button = |id: String, label: &'static str| crate::controls::flat(id, label);
        let mut title_bar = div()
            .id(SharedString::from(format!("title-{key}")))
            .h(px(title_h))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(crate::tokens::space::S))
            // A chat's bar ends where its open panel's content does, so that the buttons of both stand in one place.
            .px(px(if rpg_window { 10. } else { 12. }))
            .bg(hex(TITLE_BG))
            .when(rpg_window, |d| d.relative().bg(rpg::color("panel")).child(journal_skin.chrome(rpg::Skin::Header)))
            .cursor_grab()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    cx.stop_propagation();
                    this.raise(&k_move);
                    this.drag = Some(WinDrag::Move { key: k_move.clone(), from: ev.position, start: start_move });
                    cx.notify();
                }),
            )
            .children(face.map(|f| div().relative().flex_none().size(px(32.)).flex().items_center().justify_center().child(f)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .text_size(px(if rpg_window { crate::tokens::text::PANEL } else { crate::tokens::text::EMPHASIS }))
                    .when(rpg_window, |d| d.font_family(crate::tokens::HEADING_FONT))
                    .text_color(plate)
                    .child(title),
            );
        if let Content::Chat { member, .. } = &self.wins[i].content {
            let (k_tab, terminal) = (key.clone(), member.terminal.clone());
            let live = self.hub.read(cx).member_by_terminal(&member.terminal).map(Member::key);
            title_bar = title_bar.child(
                crate::ui::icon_only(button(format!("jump-{key}"), ""), crate::ui::ActionIcon::Locate, "Center the Hub on this waifu")
                    .on_click(cx.listener(move |this, _, window, cx| this.jump_to_member(&terminal, window, cx))),
            );
            if let Some(session) = live {
                let on = self.settings.uber.contains(&session);
                title_bar = title_bar.child(
                    crate::ui::uber_button(format!("uber-{key}"), &self.repo, on)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_uber(&session, cx))),
                );
            }
            // Lock and Dismiss, as the open chat has them: folding the window keeps its actions.
            if let Some(m) = self.hub.read(cx).member_by_terminal(&member.terminal).filter(|m| !m.terminal.contains('/')).cloned() {
                let locked = self.is_locked(&m);
                let (lock, dismiss) = (m.clone(), m);
                title_bar = title_bar
                    .child(
                        crate::ui::lock_button(button(format!("lock-{key}"), ""), locked)
                            .relative()
                            .children(crate::probe::mark(&format!("lock-{key}")))
                            .on_click(cx.listener(move |this, _, _, cx| this.set_locked(&lock, !locked, cx))),
                    )
                    .child({
                        let b = crate::ui::dismiss_button(button(format!("dismiss-{key}"), ""), locked);
                        if locked { b } else { b.on_click(cx.listener(move |this, _, _, cx| this.dismiss(&dismiss, cx))) }
                    });
            }
            title_bar = title_bar.child(
                button(format!("tab-{key}"), "⧉")
                    .tooltip(|window, cx| gpui_component::tooltip::Tooltip::new("Open in a tab").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.window_to_tab(&k_tab, window, cx))),
            );
        }
        if let Content::Panel(kind) = &self.wins[i].content
            && kind.tabbable()
        {
            let kind = *kind;
            let said = format!("Open {window_label} in a tab");
            title_bar = title_bar.child(if rpg_window {
                journal_skin
                    .button(format!("tab-{key}"), "⧉", cx.listener(move |this, _: &(), window, cx| this.panel_to_tab(kind, window, cx)))
                    .w(px(44.))
                    .h(px(44.))
                    .p_0()
                    .aria_label(said.clone())
                    .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(said.clone()).build(window, cx))
                    .into_any_element()
            } else {
                crate::controls::hint(button(format!("tab-{key}"), "⧉"), "Open in a tab")
                    .on_click(cx.listener(move |this, _, window, cx| this.panel_to_tab(kind, window, cx)))
                    .into_any_element()
            });
        }
        if rpg_window {
            title_bar = title_bar
                .child(
                    journal_skin
                        .button(
                            format!("fold-{key}"),
                            if folded { "+" } else { "−" },
                            cx.listener(move |this, _, _, cx| {
                                if let Some(w) = this.wins.iter_mut().find(|w| w.key == k_fold) {
                                    w.folded = !w.folded;
                                }
                                cx.notify();
                            }),
                        )
                        .w(px(44.))
                        .h(px(44.))
                        .p_0()
                        .aria_label(format!("{} {window_label}", if folded { "Expand" } else { "Minimize" })),
                )
                .child(
                    journal_skin
                        .button(format!("close-{key}"), "×", cx.listener(move |this, _, _, cx| this.close(&k_close, cx)))
                        .w(px(44.))
                        .h(px(44.))
                        .p_0()
                        .aria_label(format!("Close {window_label}")),
                );
        } else {
            title_bar = title_bar
                .child(
                    crate::controls::hint(
                        button(format!("fold-{key}"), if folded { "+" } else { "−" }),
                        if folded { "Unfold" } else { "Fold" },
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Some(w) = this.wins.iter_mut().find(|w| w.key == k_fold) {
                            w.folded = !w.folded;
                        }
                        cx.notify();
                    })),
                )
                .child(
                    crate::controls::hint(button(format!("close-{key}"), "×"), "Close")
                        .on_click(cx.listener(move |this, _, _, cx| this.close(&k_close, cx))),
                );
        }
        let (w, h) = (bx.w as f32, if folded { folded_h as f32 } else { bx.h as f32 });
        // A minimized chat in Ubermode keeps what marks it open: the red border, and the droplets,
        // which fall under its bar. The chat draws them itself, in a strip hung below the bar: it
        // is outside the window's box, so it takes no click and the window is no taller for it.
        let uber_bar = folded && chat_view.as_ref().is_some_and(|view| view.read(cx).uber);
        let drips = uber_bar.then(|| chat_view.clone()).flatten().map(|view| {
            div()
                .absolute()
                .left(px(-2.))
                .top(px(h - 2.))
                .w(px(w))
                .h(px(crate::chat::MINIMIZED_DRIPS))
                .child(view.cached(StyleRefinement::default().size_full()))
        });
        let plate = if uber_bar { hex(crate::chat::UBER_EDGE) } else { plate };
        let key_escape = key.clone();
        let key_raise = key.clone();
        let mut win = div()
            .id(SharedString::from(format!("win-{key}")))
            .absolute()
            .left(px(bx.x as f32))
            .top(px(bx.y as f32))
            .w(px(w))
            .h(px(h))
            .flex()
            .flex_col()
            .min_w_0()
            // The droplets hang below the bar: there the bar's own contents are clipped instead.
            .when(!uber_bar, |d| d.overflow_hidden())
            .bg(hex(CHAT_BG))
            .border_2()
            .border_color(plate)
            .when(!rpg_window && !folded, |d| d.border_0().bg(gpui::transparent_black()))
            .when(rpg_window, |d| {
                d.border_0().p(px(12.)).bg(rpg::color("ink")).child(journal_skin.window(self.wins.iter().all(|w| w.z <= self.wins[i].z)))
            })
            .when(rpg_window, |d| {
                d.capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                    this.raise(&key_raise);
                    cx.notify();
                }))
            })
            .when_some(quest_focus, |d, f| d.track_focus(&f).tab_group().role(gpui::Role::Dialog).aria_label("Quest details"))
            .when(rpg_window, |d| {
                d.on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        this.close(&key_escape, cx);
                        cx.stop_propagation();
                    }
                }))
            })
            .occlude()
            // Wheel events scroll the window's own content, never the field beneath.
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    cx.stop_propagation();
                    this.raise(&k_down);
                    cx.notify();
                }),
            )
            .children((rpg_window || folded).then(|| {
                if uber_bar {
                    div().size_full().min_w_0().overflow_hidden().child(title_bar).into_any_element()
                } else {
                    title_bar.into_any_element()
                }
            }))
            .children(drips);
        if !folded {
            let body: AnyElement = match (chat_view, body_kind) {
                (Some(view), _) => {
                    // The chat lays itself out for this box, not the window. Cached: Main draws every frame the
                    // Hub's particles move, and the chat is drawn anew only when it notifies (its own ticker,
                    // its input) or its box changes size.
                    view.cached(StyleRefinement::default().size_full()).into_any_element()
                }
                (None, Some(kind)) => {
                    let list_w = f64::from(w) - if rpg_window { 48.0 } else { 32.0 };
                    // What a panel Main draws itself scrolls with, so that its arrow keys can scroll it.
                    let scroll = if let Body::Panel(k) = &kind { self.panel_scroll(*k).map(|(_, s)| s) } else { None };
                    let (id, inner) = match kind {
                        Body::Panel(kind) => (format!("panel-body-{}", kind.id()), self.panel_body(kind, list_w, window, cx)),
                        Body::Quest(id) => (format!("quest-body-{id}"), self.quest_detail(&id, window, cx)),
                        Body::Worktree => ("worktree-body".to_string(), self.worktree_editor(window, cx)),
                        Body::Cleanup => ("cleanup-body".to_string(), self.cleanup_window(window, cx)),
                    };
                    div()
                        .id(SharedString::from(id))
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .when(!retained_panel, |d| d.overflow_y_scroll())
                        .when_some(scroll.filter(|_| !retained_panel), |d, s| d.track_scroll(&s))
                        .when(retained_panel, |d| d.overflow_hidden())
                        .p(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::M))
                        .font_family(crate::tokens::UI_FONT)
                        .text_size(px(crate::tokens::text::BODY))
                        .text_color(hex(TEXT))
                        .child(inner)
                        .into_any_element()
                }
                _ => div().into_any_element(),
            };
            win = win.child(div().flex_1().min_h_0().min_w_0().overflow_hidden().child(body)).child(
                div()
                    .h(px(16.))
                    .flex_none()
                    .flex()
                    .justify_end()
                    .px(px(2.))
                    // A chat's panel reaches the window's sides and ends 20 above its bottom: the handle sits in the
                    // panel's own corner, in the padding beyond the Send button.
                    .when(!rpg_window, |d| d.absolute().right(px(0.)).bottom(px(20.)).w(px(20.)))
                    .cursor_nwse_resize()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.raise(&k_resize);
                            this.drag = Some(WinDrag::Resize { key: k_resize.clone(), from: ev.position, start: start_resize });
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .w(px(16.))
                            .h(px(16.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(GOLD))
                            .child("◢"),
                    ),
            );
        }
        win.into_any_element()
    }

    pub(crate) fn toggle_menu(&mut self, cx: &mut Context<Self>) {
        self.settings.menu_collapsed = !self.settings.menu_collapsed;
        self.menu_dock.toggle(self.settings.menu_collapsed, true);
        self.apply_settings(cx);
    }

    pub(crate) fn return_to_hearth(&mut self, cx: &mut Context<Self>) {
        self.active_tab = 0;
        self.hub.update(cx, |h, cx| h.focus_hearth(cx));
        cx.notify();
    }

    /// The count a panel's toolbar item carries.
    pub(crate) fn panel_count(&self, kind: PanelKind, cx: &App) -> Option<usize> {
        let members = self.hub.read(cx).members();
        match kind {
            PanelKind::QuestBoard => Some(self.quests().iter().filter(|q| q.state == "open").count()),
            PanelKind::Quests => None,
            PanelKind::Party | PanelKind::Broadcast => Some(members.len()),
            PanelKind::NeedsYou => Some(
                // What in the Dispatch Hall's review queue has not been seen to: sessions that wait or failed,
                // and its notices until they are read (`Notice::waiting`).
                members.iter().filter(|m| matches!(m.state.as_deref(), Some("blocked" | "error"))).count()
                    + self.inbox.notices.iter().filter(|n| n.waiting()).count(),
            ),
            _ => None,
        }
    }
}
