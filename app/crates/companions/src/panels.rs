//! The Hub's bottom-bar panels and the windows they open: what each shows and does. Pure
//! parts live in `companion_hub::panels`; this file draws them and wires the
//! actions, which run through the installed helpers (`helpers.rs`).

mod party;
mod projects;
mod quests;
mod worktree;
use crate::ui::{hex, parse_hex};
use crate::{Content, DIM, EDGE, GOLD, Main, TEXT, WorktreeMode, helpers};
use companion_chat::colors;
use companion_state::settings::write_settings;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, MouseButton, SharedString, Stateful, Window, div, px};
use gpui_component::input::{Textarea, TextareaState};
pub(crate) use party::BroadcastReport;
pub(crate) use quests::estimate_level;
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PanelKind {
    /// Inspect the Hearth's live activity; opened by the Beacon, not an extra toolbar menu.
    Beacon,
    KeyItems,
    Inn,
    Quests,
    QuestBoard,
    Library,
    Waifudex,
    Bestiary,
    Projects,
    Leaderboard,
    Party,
    Memories,
    Broadcast,
    NeedsYou,
    /// Where the processor, the memory and the tokens go.
    Machine,
    /// Messages the waifus are given on a schedule.
    Routines,
    Settings,
}

impl PanelKind {
    pub fn menu(self) -> Option<crate::menus::Page> {
        use crate::menus::Page;
        match self {
            Self::QuestBoard => Some(Page::Board),
            Self::NeedsYou => Some(Page::Dispatch),
            Self::Library => Some(Page::Library),
            Self::Settings => Some(Page::Workshop),
            Self::Routines => Some(Page::Routines),
            _ => None,
        }
    }

    pub const ALL: [PanelKind; 14] = [
        PanelKind::QuestBoard,
        PanelKind::Quests,
        PanelKind::Leaderboard,
        PanelKind::Party,
        PanelKind::Broadcast,
        PanelKind::NeedsYou,
        PanelKind::Routines,
        PanelKind::KeyItems,
        PanelKind::Memories,
        PanelKind::Machine,
        PanelKind::Waifudex,
        PanelKind::Bestiary,
        PanelKind::Library,
        PanelKind::Settings,
    ];

    /// May fill a tab of its own, beside being a floating window: the views one keeps open and watches.
    pub fn tabbable(self) -> bool {
        matches!(self, PanelKind::NeedsYou | PanelKind::Machine | PanelKind::QuestBoard)
    }

    pub fn id(self) -> &'static str {
        match self {
            PanelKind::Memories => "memories",
            PanelKind::Inn => "inn",
            PanelKind::KeyItems => "key-items",
            PanelKind::Beacon => "beacon",
            PanelKind::QuestBoard => "quest-board",
            PanelKind::Bestiary => "bestiary",
            PanelKind::Waifudex => "waifudex",
            PanelKind::Library => "library",
            PanelKind::Projects => "projects",
            PanelKind::Quests => "quests",
            PanelKind::Leaderboard => "leaderboard",
            PanelKind::Party => "party",
            PanelKind::Broadcast => "broadcast",
            PanelKind::NeedsYou => "needs-you",
            PanelKind::Machine => "machine",
            PanelKind::Routines => "routines",
            PanelKind::Settings => "settings",
        }
    }

    pub fn parse(s: &str) -> Option<PanelKind> {
        PanelKind::ALL.into_iter().chain([PanelKind::Beacon, PanelKind::Inn, PanelKind::Projects]).find(|k| k.id() == s)
    }

    pub fn title(self) -> &'static str {
        match self {
            PanelKind::Memories => "Memories",
            PanelKind::Inn => "Rest at the inn",
            PanelKind::KeyItems => "Key Items",
            PanelKind::Beacon => "The Beacon",
            PanelKind::QuestBoard => "The Quest Board",
            PanelKind::Bestiary => "Bestiary",
            PanelKind::Waifudex => "Waifudex",
            PanelKind::Library => "The Library",
            PanelKind::Projects => "Manage projects",
            PanelKind::Quests => "Quest journal",
            PanelKind::Leaderboard => "Hall of Legends",
            PanelKind::Party => "Party",
            PanelKind::Broadcast => "Broadcast",
            PanelKind::NeedsYou => "Dispatch Hall",
            PanelKind::Machine => "The Machine",
            PanelKind::Routines => "Routines",
            PanelKind::Settings => "The Workshop",
        }
    }

    /// The menu icon in app/assets/icons/menu.
    pub fn icon(self) -> &'static str {
        match self {
            PanelKind::Memories => "04_instruction_manual_32.png",
            PanelKind::Inn => "03_party_32.png",
            PanelKind::KeyItems => "key_items_32.png",
            PanelKind::Beacon => "01_quest_badge_16.png",
            PanelKind::QuestBoard => "01_quest_badge_16.png",
            PanelKind::Bestiary => "bestiary_skull_normal_32.png",
            PanelKind::Waifudex => "waifudex_medallion_normal_32.png",
            PanelKind::Library => "04_instruction_manual_32.png",
            PanelKind::Projects => "05_settings_32.png",
            PanelKind::Quests => "02_quest_journal_32.png",
            PanelKind::Leaderboard => "06_leaderboard_32.png",
            PanelKind::Party => "03_party_32.png",
            PanelKind::Broadcast => "07_broadcast_32.png",
            PanelKind::NeedsYou => "01_quest_badge_16.png",
            PanelKind::Machine => "08_machine_32.png",
            PanelKind::Routines => "09_routines_32.png",
            PanelKind::Settings => "05_settings_32.png",
        }
    }

    /// The window's first size.
    pub fn size(self) -> (f64, f64) {
        match self {
            PanelKind::QuestBoard | PanelKind::Library | PanelKind::Settings | PanelKind::NeedsYou | PanelKind::Routines => (1120.0, 740.0),
            PanelKind::Quests => (1160.0, 740.0),
            PanelKind::Leaderboard => (1320.0, 790.0),
            PanelKind::Party | PanelKind::Waifudex | PanelKind::Bestiary => (1120.0, 780.0),
            PanelKind::Memories => (1120.0, 780.0),
            PanelKind::Beacon => (740.0, 740.0),
            PanelKind::Broadcast => (460.0, 320.0),
            PanelKind::KeyItems => (1040.0, 720.0),
            PanelKind::Machine => (1180.0, 760.0),
            _ => (760.0, 560.0),
        }
    }

    /// Authoritative shared dispatch for world fixtures and the existing toolbar.
    /// The Archive opens its own tab; the waymarker uses the existing Home action.
    pub fn from_hearth(target: companion_hub::hearth::Target) -> Option<Self> {
        use companion_hub::hearth::Target;
        Some(match target {
            Target::Tavern => Self::Party,
            Target::QuestBoard => Self::QuestBoard,
            Target::Archive => return None,
            Target::Workshop => Self::Settings,
            Target::Beacon => Self::Beacon,
            Target::HallOfLegends => Self::Leaderboard,
            Target::Library => Self::Library,
            Target::DispatchHall => Self::NeedsYou,
            Target::Journal => Self::Quests,
            Target::SignalBell => Self::Broadcast,
            Target::Reliquary => Self::KeyItems,
            Target::GuidePlaque => Self::KeyItems,
            Target::Rootmind => Self::Memories,
            Target::Waymarker => return None,
        })
    }
}

pub(crate) fn button(id: String, label: String) -> Stateful<Div> {
    button_styled(id, label, false)
}

/// The window's primary action: gold, so it reads first.
pub(crate) fn primary_button(id: String, label: String) -> Stateful<Div> {
    button_styled(id, label, true)
}

fn button_styled(id: String, label: String, primary: bool) -> Stateful<Div> {
    let skin = crate::rpg::RpgUi::shared();
    let group = SharedString::from(id.clone());
    // A check clicks a button by its id, wherever the layout has put it.
    let mark = crate::probe::mark(&id);
    div()
        .id(SharedString::from(id))
        .group(group.clone())
        .relative()
        .children(mark)
        .role(gpui::Role::Button)
        .aria_label(label.clone())
        .flex_none()
        .min_h(px(crate::controls::DEFAULT))
        .px(px(crate::controls::PAD_X))
        .py(px(crate::controls::PAD_Y))
        .flex()
        .items_center()
        .justify_center()
        .text_color(crate::rpg::color(if primary { "gold" } else { "textPrimary" }))
        // Where the arrow keys reach it (`Main::reach`), the keyboard's place shows; a button nothing focuses
        // keeps its size.
        .focus_visible(|d| d.border_1().border_color(crate::rpg::color("goldHighlight")))
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(skin.control_background(crate::rpg::Skin::Button))
        .child(
            div()
                .absolute()
                .inset_0()
                .invisible()
                .group_hover(group.clone(), |d| d.visible())
                .child(skin.chrome(crate::rpg::Skin::HoverButton)),
        )
        .child(
            div()
                .id(SharedString::from(format!("{group}-pressed")))
                .absolute()
                .inset_0()
                .invisible()
                .group_active(group, |d| d.visible())
                .child(skin.chrome(crate::rpg::Skin::PressedButton)),
        )
        .child(div().relative().child(label))
}

/// A text field in a bordered dark box, as every form here draws them; `bad` marks it red.
pub(crate) fn text_box(state: &gpui::Entity<TextareaState>, bad: bool) -> Div {
    crate::rpg::RpgUi::shared()
        .panel()
        .min_w_0()
        .border_1()
        .border_color(hex(if bad { crate::tokens::ERROR } else { EDGE }))
        .px(px(8.))
        .py(px(6.))
        .text_color(hex(TEXT))
        .child(Textarea::new(state).appearance(false))
}

/// Characters as the server counts them (JavaScript's UTF-16 `length`, after trimming); a title's whitespace
/// runs count as one space, as the server stores them.
fn js_len(text: &str, one_line: bool) -> usize {
    if one_line { text.split_whitespace().collect::<Vec<_>>().join(" ").encode_utf16().count() } else { text.trim().encode_utf16().count() }
}

fn small(text: String, color: u32) -> Div {
    div().text_size(px(crate::tokens::text::BODY)).text_color(hex(color)).child(text)
}

fn name_or_id(roster: &companion_chat::extras::Roster, id: &str) -> String {
    roster.characters.get(id).map_or(id.to_string(), |c| c.name.clone())
}

impl Main {
    /// A panel's body, by kind.
    pub(crate) fn panel_body(&mut self, kind: PanelKind, list_w: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.sync_fields(window, cx);
        // A panel Main draws itself has its own arrow keys' map: its controls join it while it is drawn.
        let Some((nav, scroll)) = self.panel_scroll(kind) else { return self.panel_content(kind, list_w, window, cx) };
        // The Bestiary scrolls its creatures and their detail itself.
        let scrolls: Vec<gpui::ScrollHandle> = match kind {
            PanelKind::Bestiary => vec![self.bestiary.scroll.clone(), self.bestiary.detail_scroll.clone()],
            _ => vec![scroll],
        };
        let handles: Vec<&gpui::ScrollHandle> = scrolls.iter().collect();
        nav.reveal_pending(&handles);
        nav.begin(&[crate::keynav::FREE]);
        // Just opened: its first control takes the keyboard once there is one (what it shows may still be on its
        // way), unless the keyboard went elsewhere first.
        if self.panel_entering.get_mut(&kind).is_some_and(|e| e.wants(window, cx)) {
            nav.want(&[crate::keynav::FREE]);
        }
        self.building_nav = Some(nav.clone());
        let body = self.panel_content(kind, list_w, window, cx);
        self.building_nav = None;
        let ended = nav.end(window, cx);
        if ended.found {
            self.panel_entering.remove(&kind);
        }
        if ended.moved.is_some() {
            cx.notify();
        }
        div()
            .w_full()
            .min_w_0()
            // The Bestiary scrolls inside its own height: without one its lists grow past the window, which clips them.
            .when(kind == PanelKind::Bestiary, |d| d.flex_1().h_full().min_h_0())
            .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, window, cx| {
                let handles: Vec<&gpui::ScrollHandle> = scrolls.iter().collect();
                if ev.keystroke.modifiers.modified() {
                    return;
                }
                // An open creature's detail has the keyboard (as it opens): on to its first control.
                if kind == PanelKind::Bestiary
                    && crate::keynav::Dir::of(&ev.keystroke.key).is_some()
                    && this.bestiary.detail_focus.as_ref().is_some_and(|f| f.is_focused(window))
                {
                    if let Some(first) = this.bestiary.detail_entry.clone()
                        && nav.focus(&first, window, cx).is_some()
                    {
                        nav.reveal_in(&first, &handles);
                    }
                    cx.stop_propagation();
                    cx.notify();
                    return;
                }
                // From a field of the panel's own (a search), Down goes to its first control.
                let into = ev.keystroke.key == "down" && nav.focused(window).is_none();
                let moved = nav.arrow(&ev.keystroke.key, window, cx, &handles).or_else(|| {
                    let to = into.then(|| nav.go(crate::keynav::FREE, window, cx)).flatten()?;
                    nav.reveal_in(&to.1, &handles);
                    Some(to)
                });
                if moved.is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(body)
            .into_any_element()
    }

    /// The arrow keys' map of a panel Main draws itself, and what its window scrolls with; None for a panel that
    /// is a view of its own.
    pub(crate) fn panel_scroll(&mut self, kind: PanelKind) -> Option<(std::rc::Rc<crate::keynav::KeyNav>, gpui::ScrollHandle)> {
        matches!(
            kind,
            PanelKind::Party | PanelKind::Broadcast | PanelKind::Projects | PanelKind::Beacon | PanelKind::Waifudex | PanelKind::Bestiary
        )
        .then(|| self.panel_nav.entry(kind).or_insert_with(|| (Default::default(), gpui::ScrollHandle::new())).clone())
    }

    /// As `reach`, for a control that keeps the keyboard with a focus handle of its own.
    pub(crate) fn reach_with(&self, id: &str, handle: &gpui::FocusHandle, el: Stateful<Div>) -> Stateful<Div> {
        match &self.building_nav {
            Some(nav) => nav.adopt(crate::keynav::FREE, id, handle, el),
            None => el,
        }
    }

    /// Puts a control of the panel being drawn in its arrow keys' map, reached by where it is drawn.
    pub(crate) fn reach(&self, id: &str, el: Stateful<Div>, cx: &gpui::App) -> Stateful<Div> {
        match &self.building_nav {
            Some(nav) => nav.attach(crate::keynav::FREE, id, el.relative(), cx),
            None => el,
        }
    }

    fn panel_content(&mut self, kind: PanelKind, list_w: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match kind {
            PanelKind::Inn => {
                self.inn.clone().map(|v| v.into_any_element()).unwrap_or_else(|| div().child("Choose a waifu to rest.").into_any_element())
            }
            PanelKind::KeyItems => {
                self.inventory.update(cx, |v, _| v.width = list_w);
                self.inventory.clone().into_any_element()
            }
            PanelKind::Memories => {
                self.memories.update(cx, |v, _| v.width = list_w);
                self.memories.clone().into_any_element()
            }
            PanelKind::Machine => self.machine.clone().into_any_element(),
            PanelKind::Beacon => self.beacon_panel(cx),
            PanelKind::Quests => self.quests_panel(list_w, window, cx),
            PanelKind::Leaderboard => self.leaderboard_panel(list_w, window, cx),
            PanelKind::Party => self.party_panel(list_w, cx),
            PanelKind::Bestiary => self.bestiary_panel(list_w, window, cx),
            PanelKind::Waifudex => self.waifudex_panel(list_w, window, cx),
            PanelKind::Broadcast => self.broadcast_panel(cx),
            PanelKind::QuestBoard | PanelKind::Library | PanelKind::NeedsYou | PanelKind::Settings | PanelKind::Routines => {
                self.completion_panel(kind, list_w, cx)
            }
            PanelKind::Projects => self.projects_panel(cx),
        }
    }

    fn beacon_panel(&self, cx: &mut Context<Self>) -> AnyElement {
        use companion_hub::hearth::{Activity, BANDS, STAGES};
        let activity = Activity::from_members(&self.hub_members);
        let stage = activity.stage();
        let mut body = div()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .p(px(18.))
            .child(div().text_size(px(crate::tokens::text::DISPLAY)).text_color(hex(GOLD)).child(format!("{} working", activity.count())))
            .child(div().flex().items_center().text_color(hex(TEXT)).child(format!("{} · live activity", STAGES[stage])).child(
                crate::ui::info(
                    "beacon-about",
                    "Counts waifus that are currently working. Waiting, resting and finished waifus do not count, and there is no \
                     upper limit. This is a live indicator, not a score: the sparks of a completed quest are brief feedback and add \
                     nothing to it.",
                ),
            ));
        if let Some(why) = &self.core.read(cx).down {
            body = body.child(div().text_color(hex(crate::tokens::ERROR)).child(companion_hub::copy::reconnecting(why)));
        }
        let range = if stage + 1 < BANDS.len() {
            format!("Next appearance: {} at {} working waifus.", STAGES[stage + 1], BANDS[stage + 1])
        } else {
            "The Beacon has its fullest appearance.".into()
        };
        body = body.child(div().text_color(hex(DIM)).child(range));
        if activity.count() == 0 {
            body = body.child(div().text_color(hex(TEXT)).child("The Hearth is quiet. The Beacon lights up when a waifu starts working."));
        }
        let mut cards = div().w_full().min_w_0().flex().flex_wrap().items_start().gap(px(crate::tokens::space::L));
        for key in &activity.sessions {
            let Some(m) = self.hub_members.iter().find(|m| &m.key() == key) else {
                continue;
            };
            cards = cards.child(self.companion_card(m, crate::party_cards::width(264.), "beacon", false, cx));
        }
        body = body.child(cards);
        body.into_any_element()
    }

    /// Text fields are set here, where the window is at hand, from flags raised by loads, sends and edits.
    pub(crate) fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.clear_broadcast_text {
            self.clear_broadcast_text = false;
            self.broadcast_text.update(cx, |s, cx| s.set_value(String::new(), window, cx));
        }
        if let Some(text) = self.set_worktree_text.take() {
            let rename = self.worktree_edit.as_ref().is_some_and(|e| e.mode == WorktreeMode::Rename);
            self.worktree_text.update(cx, |s, cx| {
                s.set_value(text, window, cx);
                if rename {
                    s.focus(window, cx);
                    s.select_all(window, cx);
                }
            });
        }
        if let Some(text) = self.set_project_text.take() {
            self.project_text.update(cx, |s, cx| s.set_value(text, window, cx));
        }
    }

    pub(crate) fn name_of(&self, character: &str) -> (String, gpui::Rgba) {
        match self.roster.characters.get(character) {
            Some(ch) => (ch.name.clone(), parse_hex(&ch.plate)),
            None => (character.to_string(), hex(colors::LIGHT)),
        }
    }

    pub(crate) fn is_busy(&self, key: &str) -> bool {
        self.busy.contains(key)
    }

    // ---- Quest journal ----

    // ---- Party HUD ----

    // ---- Broadcast ----

    // ---- Settings: reduced motion, biomes per project ----

    /// Settings take effect in the Hub at once and are written to the app's settings file,
    /// unless that file could not be read: a broken file is never replaced by defaults.
    pub(crate) fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
        self.machine.update(cx, |m, cx| m.set_settings(&settings, cx));
        self.hub.update(cx, |h, _| h.set_settings(settings));
        if self.settings_error.is_none() {
            match write_settings(&self.app_home, &self.settings) {
                Ok(()) => {
                    self.notices.remove("settings-save");
                }
                Err(e) => {
                    self.notices.insert("settings-save".into(), format!("Could not save settings: {e}"));
                }
            }
        }
        cx.notify();
    }

    // ---- Worktree editor: rename, or review and delete ----

    // ---- Spawning and dismissing, through the helpers ----

    /// Runs a helper on a background task under a busy key, stores an error under that key, applies `done`,
    /// and re-observes when asked. A key already busy is left alone (no double launches).
    pub(crate) fn run_action(
        &mut self,
        key: String,
        helper: &'static str,
        args: Vec<String>,
        observe_after: bool,
        done: impl FnOnce(&mut Main, Result<Value, String>, &mut Context<Main>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.busy.contains(&key) {
            return;
        }
        self.busy.insert(key.clone());
        self.notices.remove(&key);
        cx.notify();
        let (repo, app_home) = (self.repo.clone(), self.app_home.clone());
        // The installed helper when there is one, else the checkout's CLI: an action added after the last
        // `waifu install` works without another.
        let action = helper.strip_prefix("companion-").unwrap_or(helper);
        let task = cx.background_executor().spawn(async move { helpers::run_cli(&repo, &app_home, action, &args) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                m.busy.remove(&key);
                if let Err(e) = &result {
                    m.notices.insert(key.clone(), e.clone());
                }
                done(m, result, cx);
                if observe_after {
                    m.refresh_observe(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// One line for the self-test.
    pub(crate) fn debug_state(&self) -> String {
        let kinds: Vec<String> = self
            .wins
            .iter()
            .map(|w| match &w.content {
                Content::Chat { member, .. } => format!("chat:{}", member.terminal),
                Content::Panel(k) => format!("panel:{}", k.id()),
                Content::Quest(id) => format!("quest:{id}"),
                Content::Worktree => "worktree".to_string(),
                Content::Cleanup => "cleanup".to_string(),
            })
            .collect();
        format!(
            "page={:?} questing={} windows={kinds:?} quests={} observed={} observe_error={:?} children={} workspaces={} broadcast_report={} busy={:?} menu={} worktree_popup={} repo={} edits={:?} quest_notices={:?} party_only=({},{})",
            self.page_box.get(),
            self.quest_watch.questing().len(),
            self.quests().len(),
            self.snapshot.is_some(),
            self.observe_error,
            self.snapshot.as_ref().and_then(|s| s.children.as_ref()).map_or(0, |c| c.len()),
            self.snapshot.as_ref().and_then(|s| s.workspaces.as_ref()).map_or(0, |c| c.len()),
            self.broadcast_report.as_ref().map_or(0, |r| r.results.len()),
            self.busy,
            self.menu.is_some(),
            self.worktree_menu.as_ref().map_or("none", |(path, _, _)| companion_hub::world::basename(path)),
            self.repo.display(),
            self.quest_edit.iter().map(|(k, e)| (k.chars().take(8).collect::<String>(), e.conflict)).collect::<Vec<_>>(),
            self.notices
                .iter()
                .filter(|(k, _)| k.starts_with("quest:"))
                .map(|(_, v)| v.chars().take(40).collect::<String>())
                .collect::<Vec<_>>(),
            self.party_locked,
            self.party_uber
        )
    }
}

#[cfg(test)]
mod hearth_navigation_tests {
    use super::PanelKind;
    use companion_hub::hearth::Target;

    #[test]
    fn toolbar_panels_have_expected_world_destinations() {
        for kind in PanelKind::ALL {
            assert_eq!(
                Target::ALL.iter().filter(|&&t| PanelKind::from_hearth(t) == Some(kind)).count(),
                if matches!(kind, PanelKind::Waifudex | PanelKind::Bestiary | PanelKind::Machine | PanelKind::Routines) {
                    0
                } else if kind == PanelKind::KeyItems {
                    2
                } else {
                    1
                },
                "{}",
                kind.id()
            );
        }
        assert_eq!(PanelKind::from_hearth(Target::Beacon), Some(PanelKind::Beacon));
        assert_eq!(PanelKind::from_hearth(Target::Archive), None);
        assert_eq!(PanelKind::from_hearth(Target::Waymarker), None);
    }
}
