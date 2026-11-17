//! The Hub's bottom-bar panels and the windows they open (battlefield.js,
//! quest-board.js, leaderboard.js, party.js): what each shows and does. Pure
//! parts live in `companion_hub::panels`; this file draws them and wires the
//! actions, which run through the installed helpers (`helpers.rs`).

use crate::ui::{hex, parse_hex};
use crate::{Content, DIM, EDGE, GOLD, Main, PANEL, TEXT, WorktreeEdit, WorktreeMode, helpers};
use companion_chat::colors;
use companion_hub::panels::{self as pure, Completion, QuestLite, completions, quest_state_label};
use companion_hub::world::{Member, basename, worktree_label};
use companion_state::observe::{ChildRow, ObservedQuest, WorkspaceRow};
use companion_state::settings::write_settings;
use companion_state::types::Estimate;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, Hsla, MouseButton, PathPromptOptions, SharedString, Stateful, Window, div, img, px};
use gpui_component::checkbox::Checkbox;
use gpui_component::input::{Textarea, TextareaState};
use gpui_component::select::Select;
use serde_json::{Value, json};
use std::rc::Rc;
use std::time::Duration;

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
            _ => None,
        }
    }

    pub const ALL: [PanelKind; 12] = [
        PanelKind::QuestBoard,
        PanelKind::Quests,
        PanelKind::Leaderboard,
        PanelKind::Party,
        PanelKind::Broadcast,
        PanelKind::NeedsYou,
        PanelKind::KeyItems,
        PanelKind::Memories,
        PanelKind::Waifudex,
        PanelKind::Bestiary,
        PanelKind::Library,
        PanelKind::Settings,
    ];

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
            PanelKind::Settings => "The Workshop",
        }
    }

    /// The menu icon in mod/companion/icons/menu.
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
            PanelKind::Settings => "05_settings_32.png",
        }
    }

    /// The window's first size (the mod's panels; Broadcast is a small pop-up).
    pub fn size(self) -> (f64, f64) {
        match self {
            PanelKind::QuestBoard | PanelKind::Library | PanelKind::Settings | PanelKind::NeedsYou => (1120.0, 740.0),
            PanelKind::Quests => (1160.0, 740.0),
            PanelKind::Leaderboard => (1320.0, 790.0),
            PanelKind::Party | PanelKind::Waifudex | PanelKind::Bestiary => (1120.0, 780.0),
            PanelKind::Memories => (1120.0, 780.0),
            PanelKind::Beacon => (740.0, 740.0),
            PanelKind::Broadcast => (460.0, 320.0),
            PanelKind::KeyItems => (1040.0, 720.0),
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

/// What the last broadcast did, per recipient.
pub struct BroadcastReport {
    pub text: String,
    pub results: Vec<(String, String, bool, String)>, // terminal, character, ok, note
}

/// battlefield.js `broadcastReceivers`: top-level companions, those nobody on the field spawned, unless `everyone`.
pub fn broadcast_receivers(members: &[Member], everyone: bool) -> Vec<Member> {
    if everyone {
        return members.to_vec();
    }
    let on_field: std::collections::HashSet<String> = members.iter().map(Member::key).collect();
    members.iter().filter(|m| m.parent.is_empty() || m.parent == m.key() || !on_field.contains(&m.parent)).cloned().collect()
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
    div()
        .id(SharedString::from(id))
        .group(group.clone())
        .relative()
        .flex_none()
        .px(px(12.))
        .py(px(9.))
        .text_color(crate::rpg::color(if primary { "gold" } else { "textPrimary" }))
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
        .border_color(hex(if bad { 0xff8b83 } else { EDGE }))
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
    div().text_size(px(12.)).text_color(hex(color)).child(text)
}

/// The estimate's level when the board recorded one; the 1..=5 rule is `companion_hub::panels::estimate`'s.
pub(crate) fn estimate_level(e: Option<&Estimate>) -> Option<u8> {
    match e {
        Some(Estimate::Level(n)) => pure::estimate(Some(*n)).map(|_| *n),
        _ => None,
    }
}

fn lite(q: &ObservedQuest) -> QuestLite {
    QuestLite {
        state: q.state.clone(),
        project: q.project.clone(),
        attempt_character: q.attempt.as_ref().map(|a| a.character.clone()),
        effort: estimate_level(q.effort.as_ref()),
        impact: estimate_level(q.impact.as_ref()),
    }
}

fn name_or_id(roster: &companion_chat::extras::Roster, id: &str) -> String {
    roster.characters.get(id).map_or(id.to_string(), |c| c.name.clone())
}

impl Main {
    /// The quests as the Hub shows them, computed by `rebuild_quests` when their sources change.
    pub(crate) fn quests(&self) -> Rc<Vec<ObservedQuest>> {
        self.quest_watch.quests()
    }

    /// The observer's snapshot, else the board file with the last attempt folded in and the field's sessions.
    pub(crate) fn rebuild_quests(&mut self) {
        let quests = self.compute_quests();
        self.quest_watch.read(quests);
    }

    /// The coins and skulls of finished quests on their way to the leaderboard, over everything (they cross
    /// from the field to the bar), and the button's glow as they land. Drawn in the page's pixels, which
    /// are the Hub's: the Hub starts at the page's top left.
    pub(crate) fn reward_flight(&self, cx: &mut Context<Self>) -> AnyElement {
        let (frame, target) = {
            let hub = self.hub.read(cx);
            (hub.reward_frame(), hub.reward_target())
        };
        let mut layer = div().absolute().left(px(0.)).top(px(0.)).size_full();
        if frame.glow > 0.0
            && let Some(companion_hub::world::Pt { x, y }) = target
        {
            for (r, a) in [(34.0, 0.10), (26.0, 0.16), (19.0, 0.24)] {
                layer = layer.child(
                    div()
                        .absolute()
                        .left(px((x - r) as f32))
                        .top(px((y - r) as f32))
                        .size(px((2.0 * r) as f32))
                        .rounded_full()
                        .bg(Hsla { a: (a * frame.glow) as f32, ..parse_hex("#f0bc54").into() }),
                );
            }
        }
        for t in &frame.tokens {
            let (file, w, h) = match t.token {
                companion_hub::rewards::Token::Coin => ("coin.png", 30.0, 15.0),
                companion_hub::rewards::Token::Skull => ("skull.png", 25.0, 17.5),
            };
            layer = layer.child(
                img(self.repo.join("app/assets/rewards").join(file))
                    .absolute()
                    .left(px((t.x - w / 2.0) as f32))
                    .top(px((t.y - h / 2.0) as f32))
                    .w(px(w as f32))
                    .h(px(h as f32))
                    .opacity(t.opacity as f32),
            );
        }
        layer.into_any_element()
    }

    fn compute_quests(&self) -> Vec<ObservedQuest> {
        if let Some(q) = self.snapshot.as_ref().and_then(|s| s.quests.as_ref()) {
            return q.quests.clone();
        }
        let members = &self.hub_members;
        self.board
            .as_ref()
            .map(|b| {
                b.quests
                    .iter()
                    .filter(|q| q.dismissed != Some(true))
                    .map(|q| {
                        let attempt = q.attempts.last().cloned();
                        let session = attempt
                            .as_ref()
                            .and_then(|a| a.terminal.as_ref().map(|t| (t, &a.spawn)))
                            .and_then(|(t, s)| members.iter().find(|m| &m.terminal == t && &m.spawn == s));
                        ObservedQuest {
                            id: q.id.clone(),
                            revision: q.revision,
                            title: q.title.clone(),
                            summary: q.summary.clone(),
                            details: q.details.clone(),
                            project: q.project.clone(),
                            agent: q.agent.clone(),
                            author: q.author.clone(),
                            state: q.state.clone(),
                            ts: q.ts,
                            updated: q.updated,
                            effort: Some(q.effort.clone()),
                            impact: Some(q.impact.clone()),
                            reason: q.reason.clone(),
                            attempt,
                            can_jump: session.is_some(),
                            needs_you: session.is_some_and(|m| m.state.as_deref() == Some("blocked")),
                        }
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn completions_groups(&self) -> Vec<Completion> {
        if let Some(c) = self.snapshot.as_ref().and_then(|s| s.quests.as_ref()).map(|q| &q.completed) {
            let groups: Vec<Completion> = c
                .iter()
                .map(|g| Completion {
                    character: g.character.clone(),
                    project: g.project.clone(),
                    count: g.count,
                    effort: g.effort,
                    impact: g.impact,
                })
                .collect();
            return groups;
        }
        let quests: Vec<QuestLite> = self.quests().iter().map(lite).collect();
        completions(&quests)
    }

    pub(crate) fn child_row(&self, m: &Member) -> Option<&ChildRow> {
        self.snapshot
            .as_ref()
            .and_then(|s| s.children.as_ref())
            .and_then(|rows| rows.iter().find(|r| r.terminal == m.terminal && r.spawn == m.spawn))
    }

    fn workspace_row(&self, worktree: &str) -> Option<&WorkspaceRow> {
        self.snapshot.as_ref().and_then(|s| s.workspaces.as_ref()).and_then(|rows| rows.iter().find(|r| r.worktree == worktree))
    }

    /// A panel's body, by kind.
    pub(crate) fn panel_body(&mut self, kind: PanelKind, list_w: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.sync_fields(window, cx);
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
            PanelKind::Beacon => self.beacon_panel(cx),
            PanelKind::Quests => self.quests_panel(list_w, window, cx),
            PanelKind::Leaderboard => self.leaderboard_panel(list_w, window, cx),
            PanelKind::Party => self.party_panel(list_w, cx),
            PanelKind::Bestiary => self.bestiary_panel(list_w, window, cx),
            PanelKind::Waifudex => self.waifudex_panel(list_w, window, cx),
            PanelKind::Broadcast => self.broadcast_panel(cx),
            PanelKind::QuestBoard | PanelKind::Library | PanelKind::NeedsYou | PanelKind::Settings => {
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
            .gap(px(14.))
            .p(px(18.))
            .child(div().text_size(px(30.)).text_color(hex(GOLD)).child(format!("{} working", activity.count())))
            .child(div().text_color(hex(TEXT)).child(format!("{} · live activity", STAGES[stage])))
            .child(div().text_color(hex(DIM)).child(
                "Counts waifus that are currently working. Waiting, resting and finished waifus do not count. There is no upper limit.",
            ));
        if let Some(why) = &self.core.read(cx).down {
            body = body.child(div().text_color(hex(0xff8b83)).child(format!("Reconnecting. Activity may be stale. {why}")));
        }
        let range = if stage + 1 < BANDS.len() {
            format!("Next appearance: {} at {} working waifus.", STAGES[stage + 1], BANDS[stage + 1])
        } else {
            "The Beacon has its fullest appearance. The count keeps growing without a cap.".into()
        };
        body = body.child(div().text_color(hex(DIM)).child(range));
        if activity.count() == 0 {
            body = body.child(div().text_color(hex(TEXT)).child("The Hearth is quiet. The Beacon lights up when a waifu starts working."));
        }
        let mut cards = div().w_full().min_w_0().flex().flex_wrap().items_start().gap(px(16.));
        for key in &activity.sessions {
            let Some(m) = self.hub_members.iter().find(|m| &m.key() == key) else {
                continue;
            };
            cards = cards.child(self.companion_card(m, crate::party_cards::width(264.), "beacon", false, cx));
        }
        body = body.child(cards);
        body.child(div().text_size(px(12.)).text_color(hex(DIM)).child("This is a live activity indicator, not an achievement score. Quest completion sparks are brief feedback; they do not add to this count.")).into_any_element()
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

    fn name_of(&self, character: &str) -> (String, gpui::Rgba) {
        match self.roster.characters.get(character) {
            Some(ch) => (ch.name.clone(), parse_hex(&ch.plate)),
            None => (character.to_string(), hex(colors::LIGHT)),
        }
    }

    pub(crate) fn is_busy(&self, key: &str) -> bool {
        self.busy.contains(key)
    }

    /// quest-board.js `questEstimates`: the two estimate icons with their values.
    fn estimates(&self, q: &ObservedQuest, detail: bool) -> Div {
        let one =
            |kind: &str, e: Option<&Estimate>| {
                let level = estimate_level(e);
                let label = if kind == "impact" { "Impact" } else { "Effort" };
                let value = level.map_or("unknown".to_string(), |n| n.to_string());
                let color = if level.is_none() {
                    0x9999a8
                } else if kind == "impact" {
                    0xf0bc54
                } else {
                    0xf0dcd5
                };
                let (iw, ih, ts, vs) = if detail { (48., 60., 14., 16.) } else { (32., 40., 11., 12.) };
                div()
                    .flex_none()
                    .flex()
                    .gap(px(5.))
                    .items_center()
                    .child(img(self.repo.join(format!("mod/companion/icons/quest-{kind}-{value}.png"))).w(px(iw)).h(px(ih)))
                    .child(div().flex().flex_col().gap(px(2.)).child(div().text_size(px(ts)).text_color(hex(0xc6c6da)).child(label)).child(
                        div().text_size(px(vs)).text_color(hex(color)).child(level.map_or("Unknown".to_string(), |n| format!("{n}/5"))),
                    ))
            };
        div()
            .w_full()
            .min_w_0()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap(px(if detail { 24. } else { 10. }))
            .child(one("impact", q.impact.as_ref()))
            .child(one("effort", q.effort.as_ref()))
    }

    // The Hall uses the same recorded completion groups as the original leaderboard.
    fn leaderboard_panel(&mut self, width: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let data = crate::hall::HallData {
            groups: self.completions_groups(),
            quests: self.quests(),
            live: self.hub_members.clone(),
            ready: self.snapshot.as_ref().is_some_and(|s| s.quests.is_some()) || self.board.is_some() || !self.board_poll.running(),
            warnings: [self.board_error.clone(), self.observe_error.clone()].into_iter().flatten().collect(),
        };
        self.hall.update(cx, |v, cx| v.set_data(data, width as f32, window, cx));
        self.hall.clone().cached(gpui::StyleRefinement::default().size_full()).into_any_element()
    }

    // ---- Quest journal (quest-board.js `boardView`) ----

    fn quests_panel(&mut self, list_w: f64, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let quests = self.quests();
        let mut warnings: Vec<String> = [self.board_error.clone(), self.observe_error.clone()].into_iter().flatten().collect();
        if let Some(w) = self.snapshot.as_ref().and_then(|s| s.quests.as_ref()).and_then(|q| q.warning.clone()) {
            warnings.push(w);
        }
        self.journal.update(cx, |v, cx| v.set_data(quests, list_w as f32, warnings, window, cx));
        self.journal.clone().cached(gpui::StyleRefinement::default().size_full()).into_any_element()
    }

    /// quest-board.js `questDetail`: the quest in full. The details scroll; the actions stay in a footer
    /// that is always in view: Dismiss on the left, away from the rest; Assign to and the primary action
    /// (Accept or Restart) on the right; Go to companion beside it while the session is live.
    pub(crate) fn quest_detail(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.sync_fields(window, cx);
        let Some(q) = self.quests().iter().find(|q| q.id == id).cloned() else {
            let lost = self.quest_edit.remove(id).is_some_and(|e| self.edit_changed(&e, cx));
            return div()
                .p(px(12.))
                .child(if lost {
                    "This quest was deleted meanwhile: your edit was not saved."
                } else {
                    "This quest was dismissed or is no longer available."
                })
                .into_any_element();
        };
        let character = q.attempt.as_ref().map(|a| a.character.clone()).unwrap_or_else(|| q.author.clone());
        let (_, plate) = self.name_of(&character);
        let key = format!("quest:{}", q.id);
        let busy = self.is_busy(&key);
        let startable = q.state == "open" || q.state == "failed";
        if let Some(edit) = self.quest_edit.get(&q.id).cloned() {
            if startable {
                return self.quest_editor(&q, edit, busy, cx);
            }
            // Accepted meanwhile: its text is the attempt's brief now, so the edit cannot be kept. Said only
            // when the form held a change (an untouched form, or the user's own accept, needs no word).
            let changed = self.edit_changed(&edit, cx);
            self.quest_edit.remove(&q.id);
            if changed {
                self.notices.insert(key.clone(), "The quest was accepted meanwhile, so it keeps its text: your edit was not saved.".into());
            }
        }

        let mut title_row = div()
            .w_full()
            .min_w_0()
            .flex()
            .gap(px(10.))
            .items_start()
            .child(div().flex_1().min_w_0().text_size(px(22.)).child(q.title.clone()));
        if startable && !busy {
            let quest = q.clone();
            title_row = title_row.child(
                button(format!("quest-edit-{}", q.id), "✎".into())
                    .px(px(8.))
                    .py(px(2.))
                    .tooltip(|window, cx| gpui_component::tooltip::Tooltip::new("Edit title and description").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.start_quest_edit(&quest, window, cx))),
            );
        }
        let mut body = div()
            .id(SharedString::from(format!("quest-scroll-{}", q.id)))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(16.))
            .p(px(8.))
            .child(title_row);
        let mut head = div().w_full().flex().gap(px(12.)).items_center();
        if self.roster.characters.contains_key(&character) {
            head = head.child(div().flex_none().size(px(64.)).child(crate::ui::portrait(
                &self.repo,
                &character,
                if q.state == "active" { "working" } else { "idle" },
                64.,
                true,
            )));
        }
        let mut who = div()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(div().text_size(px(18.)).text_color(plate).child(quest_state_label(&q.state, q.needs_you)))
            .child(div().child(format!("Posted by {}", name_or_id(&self.roster, &q.author))));
        if let Some(a) = &q.attempt {
            who = who.child(div().child(format!("Assigned to {}", name_or_id(&self.roster, &a.character))));
        }
        body = body.child(head.child(who)).child(self.estimates(&q, true)).child(div().child(format!("Project: {}", q.project))).child(
            gpui_component::text::TextView::markdown(SharedString::from(format!("quest-summary-{}", q.id)), q.summary.clone())
                .selectable(true),
        );
        if !q.details.is_empty() {
            body = body.child(
                gpui_component::text::TextView::markdown(SharedString::from(format!("quest-details-{}", q.id)), q.details.clone())
                    .selectable(true),
            );
        }
        if let Some(reason) = &q.reason {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(div().text_color(hex(if q.state == "failed" { 0xff8b83 } else { 0xade076 })).child(if q.state == "completed" {
                        "Outcome"
                    } else {
                        "Status details"
                    }))
                    .child(
                        gpui_component::text::TextView::markdown(SharedString::from(format!("quest-outcome-{}", q.id)), reason.clone())
                            .selectable(true),
                    ),
            );
        }
        if let Some(a) = &q.attempt {
            body = body.child(div().text_size(px(13.)).text_color(hex(DIM)).child(format!("Worktree: {}", a.worktree)));
        }

        let mut footer =
            div().flex_none().w_full().min_w_0().flex().flex_col().gap(px(8.)).pt(px(10.)).border_t_1().border_color(hex(EDGE));
        if let Some(e) = self.notices.get(&key) {
            footer = footer.child(div().text_size(px(13.)).text_color(hex(0xff8b83)).child(e.clone()));
        }
        let mut row = div().w_full().min_w_0().flex().flex_wrap().items_center().gap(px(10.));
        if busy {
            row = row.child(div().text_color(hex(DIM)).child("Working…"));
        } else {
            let (qid, rev) = (q.id.clone(), q.revision);
            row = row.child(button(format!("quest-dismiss-{}", q.id), "Dismiss".into()).text_color(hex(0xff8b83)).on_click(cx.listener(
                move |this, _, _, cx| {
                    let close = qid.clone();
                    this.run_action(
                        format!("quest:{qid}"),
                        "companion-quest",
                        vec!["dismiss".into(), qid.clone(), rev.to_string()],
                        true,
                        move |this, result, cx| {
                            if result.is_ok() {
                                this.close(&format!("quest-{close}"), cx);
                                cx.notify();
                            }
                        },
                        cx,
                    );
                },
            )));
            row = row.child(div().flex_1());
            if q.can_jump
                && let Some(terminal) = q.attempt.as_ref().and_then(|a| a.terminal.clone())
            {
                row = row.child(button(format!("quest-jump-{}", q.id), "Locate waifu".into()).on_click(cx.listener(
                    move |this, _, window, cx| {
                        if let Some(m) = this.hub.read(cx).member_by_terminal(&terminal).cloned() {
                            this.open_member(m, window, cx);
                        }
                    },
                )));
            }
            if startable && let Some(select) = self.quest_assignee.get(&q.id) {
                row = row.child(div().flex_none().text_color(hex(DIM)).child("Assign to")).child(
                    div().w(px(180.)).flex_none().child(Select::new(select).id(SharedString::from(format!("quest-assignee-{}", q.id)))),
                );
                let (qid, rev, failed) = (q.id.clone(), q.revision, q.state == "failed");
                row = row.child(
                    primary_button(format!("quest-accept-{}", q.id), if failed { "Restart quest".into() } else { "Accept quest".into() })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let who = this
                                .quest_assignee
                                .get(&qid)
                                .and_then(|s| s.read(cx).selected_value().cloned())
                                .unwrap_or_else(|| "random".to_string());
                            let close = qid.clone();
                            this.run_action(
                                format!("quest:{qid}"),
                                "companion-quest",
                                vec!["accept".into(), qid.clone(), rev.to_string(), who],
                                true,
                                move |this, result, cx| {
                                    if result.is_ok() {
                                        this.close(&format!("quest-{close}"), cx);
                                        cx.notify();
                                    }
                                },
                                cx,
                            );
                        })),
                );
            }
        }
        footer = footer.child(row);
        div()
            .id("quest-detail")
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .text_color(hex(0xe0e0ee))
            .text_size(px(15.))
            .child(body)
            .child(footer)
            .into_any_element()
    }

    /// ✎ on an open or failed quest: its title, summary and details become fields, prefilled.
    pub(crate) fn start_quest_edit(&mut self, q: &ObservedQuest, window: &mut Window, cx: &mut Context<Self>) {
        let title = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 3).placeholder("Short title").submit_on_enter(true));
        let summary = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6).placeholder("Actionable summary"));
        let details = cx.new(|cx| TextareaState::new(window, cx).auto_grow(4, 18).placeholder("Details (optional)"));
        title.update(cx, |s, cx| s.set_value(q.title.clone(), window, cx));
        summary.update(cx, |s, cx| s.set_value(q.summary.clone(), window, cx));
        details.update(cx, |s, cx| s.set_value(q.details.clone(), window, cx));
        // Enter in the one-line title saves, as in the other single-line fields; the others take new lines.
        let id = q.id.clone();
        cx.subscribe(&title, move |this, _, ev: &gpui_component::input::InputEvent, cx| {
            if let gpui_component::input::InputEvent::PressEnter { shift: false, secondary: false } = ev {
                this.save_quest_edit(&id, cx);
            }
        })
        .detach();
        title.update(cx, |s, cx| s.focus(window, cx));
        self.notices.remove(&format!("quest:{}", q.id));
        self.quest_edit.insert(
            q.id.clone(),
            crate::QuestEdit {
                id: q.id.clone(),
                revision: q.revision,
                conflict: false,
                against: None,
                original: [q.title.clone(), q.summary.clone(), q.details.clone()],
                title,
                summary,
                details,
            },
        );
        cx.notify();
    }

    /// `waifu quest edit QUEST REVISION --title … --summary … --details …` through the installed helper.
    /// After a refusal (changed meanwhile) the form stays, and the next Save is against the current
    /// revision: the user has been told it replaces that version.
    pub(crate) fn save_quest_edit(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(edit) = self.quest_edit.get(id).cloned() else { return };
        let revision = match (edit.conflict, edit.against) {
            (false, _) => edit.revision,
            (true, Some(r)) => r, // the version the user was told about, and no newer one
            (true, None) => return self.check_quest_revision(id, cx), // "Retry": which version is there now
        };
        let value = |e: &gpui::Entity<TextareaState>, cx: &Context<Self>| e.read(cx).value().to_string();
        let args = vec![
            "edit".to_string(),
            edit.id.clone(),
            revision.to_string(),
            "--title".into(),
            value(&edit.title, cx),
            "--summary".into(),
            value(&edit.summary, cx),
            "--details".into(),
            value(&edit.details, cx),
        ];
        let id = id.to_string();
        let key = format!("quest:{id}");
        self.run_action(
            key.clone(),
            "companion-quest",
            args,
            true,
            move |this, result, cx| {
                match result {
                    Ok(saved) => {
                        this.quest_edit.remove(&id);
                        this.apply_saved_quest(&saved); // shown at once, not after the next observer pass
                    }
                    Err(e) if e.contains("Quest changed") => {
                        if let Some(edit) = this.quest_edit.get_mut(&id) {
                            edit.revision = edit.against.unwrap_or(edit.revision);
                            edit.conflict = true;
                            edit.against = None;
                        }
                        this.notices.insert(key, "It was changed elsewhere since you began. Save again to replace that version with yours, or Cancel to keep it.".into());
                        this.check_quest_revision(&id, cx); // read the board now, not whenever the observer comes by
                    }
                    Err(_) => {} // the notice is set by run_action; the form keeps the text
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Whether the user changed the form since it opened.
    fn edit_changed(&self, e: &crate::QuestEdit, cx: &Context<Self>) -> bool {
        let typed = |s: &gpui::Entity<TextareaState>| s.read(cx).value().trim().to_string();
        [typed(&e.title), typed(&e.summary), typed(&e.details)]
            != [e.original[0].trim().to_string(), e.original[1].trim().to_string(), e.original[2].trim().to_string()]
    }

    /// After a refused save: the quest's revision as the board has it now (`companion-quest list`), so "Save anyway"
    /// replaces exactly the version that is there. A quest that is gone ends the edit.
    fn check_quest_revision(&mut self, id: &str, cx: &mut Context<Self>) {
        let (app_home, id) = (self.app_home.clone(), id.to_string());
        let task = cx.background_executor().spawn(async move { helpers::run_helper(&app_home, "companion-quest", &["list".to_string()]) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                let key = format!("quest:{id}");
                match result {
                    Ok(board) => {
                        let rev = board
                            .get("quests")
                            .and_then(Value::as_array)
                            .and_then(|qs| qs.iter().find(|q| q.get("id").and_then(Value::as_str) == Some(id.as_str())))
                            .and_then(|q| q.get("revision"))
                            .and_then(Value::as_u64);
                        match rev {
                            Some(r) => {
                                if let Some(e) = m.quest_edit.get_mut(&id) {
                                    e.against = Some(r);
                                }
                            }
                            None => {
                                m.quest_edit.remove(&id);
                                m.notices.insert(key, "This quest was deleted meanwhile: your edit was not saved.".into());
                            }
                        }
                    }
                    Err(e) => {
                        m.notices.insert(key, format!("Could not read the board ({e}). Retry, or Cancel."));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Saved quests over an observer answer older than the save; once the observer has caught up they are dropped.
    pub(crate) fn reapply_saved_quests(&mut self) {
        let saved: Vec<Value> = self.saved_quests.values().cloned().collect();
        for v in saved {
            let (Some(id), Some(rev)) = (v.get("id").and_then(Value::as_str), v.get("revision").and_then(Value::as_u64)) else { continue };
            let seen = self
                .snapshot
                .as_ref()
                .and_then(|s| s.quests.as_ref())
                .and_then(|b| b.quests.iter().find(|q| q.id == id))
                .map(|q| q.revision);
            match seen {
                Some(r) if r < rev => self.patch_quest(&v),
                _ => {
                    self.saved_quests.remove(id); // caught up, or gone
                }
            }
        }
    }

    /// The edited quest as the helper returned it, folded into what the windows show.
    fn apply_saved_quest(&mut self, saved: &Value) {
        if let Some(id) = saved.get("id").and_then(Value::as_str) {
            self.saved_quests.insert(id.to_string(), saved.clone());
        }
        self.patch_quest(saved);
    }

    fn patch_quest(&mut self, saved: &Value) {
        let Some(id) = saved.get("id").and_then(Value::as_str) else { return };
        let text = |k: &str| saved.get(k).and_then(Value::as_str).map(str::to_string);
        let revision = saved.get("revision").and_then(Value::as_u64);
        // The observer's quests and the board file's share these fields; one patch serves both.
        macro_rules! patch {
            ($q:expr) => {{
                if let Some(t) = text("title") {
                    $q.title = t;
                }
                if let Some(t) = text("summary") {
                    $q.summary = t;
                }
                if let Some(t) = text("details") {
                    $q.details = t;
                }
                if let Some(r) = revision {
                    $q.revision = r;
                }
            }};
        }
        if let Some(q) = self.snapshot.as_mut().and_then(|s| s.quests.as_mut()).and_then(|b| b.quests.iter_mut().find(|q| q.id == id)) {
            patch!(q);
        } else if let Some(q) = self.board.as_mut().and_then(|b| b.quests.iter_mut().find(|q| q.id == id)) {
            patch!(q);
        }
        self.rebuild_quests();
    }

    /// The quest window while its text is edited: three fields with their limits, Cancel and Save.
    fn quest_editor(&mut self, q: &ObservedQuest, edit: crate::QuestEdit, busy: bool, cx: &mut Context<Self>) -> AnyElement {
        let key = format!("quest:{}", q.id);
        let field =
            |label: &'static str, state: &gpui::Entity<TextareaState>, max: usize, required: bool, one_line: bool, cx: &Context<Self>| {
                let n = js_len(&state.read(cx).value(), one_line);
                let bad = n > max || (required && n == 0);
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .flex()
                            .justify_between()
                            .child(div().text_size(px(13.)).text_color(hex(DIM)).child(label))
                            .child(div().text_size(px(12.)).text_color(hex(if bad { 0xff8b83 } else { DIM })).child(format!("{n}/{max}"))),
                    )
                    .child(text_box(state, bad).w_full())
            };
        let body = div()
            .id(SharedString::from(format!("quest-edit-scroll-{}", q.id)))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(14.))
            .p(px(8.))
            .child(div().text_size(px(13.)).text_color(hex(DIM)).child(format!(
                "Editing this {} quest. Once it runs, its text is the waifu's brief and stays as it is.",
                if q.state == "failed" { "failed" } else { "open" }
            )))
            .child(field("Title", &edit.title, 100, true, true, cx))
            .child(field("Summary", &edit.summary, 400, true, false, cx))
            .child(field("Details", &edit.details, 16000, false, false, cx));
        let mut footer =
            div().flex_none().w_full().min_w_0().flex().flex_col().gap(px(8.)).pt(px(10.)).border_t_1().border_color(hex(EDGE));
        if let Some(e) = self.notices.get(&key) {
            footer = footer.child(div().text_size(px(13.)).text_color(hex(0xff8b83)).child(e.clone()));
        }
        let mut row = div().w_full().min_w_0().flex().items_center().gap(px(10.));
        if busy {
            row = row.child(div().text_color(hex(DIM)).child("Saving…"));
        } else {
            row = row
                .child(button(format!("quest-edit-cancel-{}", q.id), "Cancel".into()).on_click(cx.listener({
                    let (id, key) = (q.id.clone(), key.clone());
                    move |this, _, _, cx| {
                        this.quest_edit.remove(&id);
                        this.notices.remove(&key);
                        cx.notify();
                    }
                })))
                .child(div().flex_1())
                .child(
                    primary_button(
                        format!("quest-edit-save-{}", q.id),
                        match (edit.conflict, edit.against) {
                            (false, _) => "Save".into(),
                            (true, Some(_)) => "Save anyway".into(),
                            (true, None) => "Retry".into(),
                        },
                    )
                    .on_click(cx.listener({
                        let id = q.id.clone();
                        move |this, _, _, cx| this.save_quest_edit(&id, cx)
                    })),
                );
        }
        div()
            .id("quest-detail")
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .text_color(hex(0xe0e0ee))
            .text_size(px(15.))
            .child(body)
            .child(footer.child(row))
            .into_any_element()
    }

    // ---- Party HUD (party.js `partyHud`) ----

    fn party_panel(&mut self, list_w: f64, cx: &mut Context<Self>) -> AnyElement {
        let members = self.hub_members.clone();
        let mut root = div().id("party-hud").w_full().min_w_0().flex().flex_col().gap(px(10.)).child(
            button("party-memories".into(), "Memories".into())
                .flex()
                .gap(px(8.))
                .child(crate::memories::icon(&self.repo, 20))
                .on_click(cx.listener(|v, _, _, cx| v.toggle_panel(PanelKind::Memories, cx))),
        );
        if members.is_empty() {
            return root.child(small("No waifus".into(), DIM)).into_any_element();
        }
        if let Some(n) = self.notices.get("dismiss") {
            root = root.child(small(n.clone(), 0xeee5d3));
        }
        let summary = |group: &[Member]| {
            let working = group.iter().filter(|m| m.state.as_deref() == Some("working")).count();
            let blocked = group.iter().filter(|m| m.state.as_deref() == Some("blocked")).count();
            if blocked > 0 { format!("{working} working · {blocked} need you") } else { format!("{working} working") }
        };
        let group_width = f64::max(1.0, list_w - 12.0);
        let card_w = crate::party_cards::width(group_width - 10.);
        let show_children = members.iter().any(|m| self.child_row(m).is_some_and(|r| !r.children.is_empty()));
        let card_h = if show_children { 176.0 } else { 156.0 };
        let mut by_project: Vec<(String, Vec<Member>)> = vec![];
        for m in &members {
            match by_project.iter_mut().find(|(p, _)| *p == m.project) {
                Some((_, l)) => l.push(m.clone()),
                None => by_project.push((m.project.clone(), vec![m.clone()])),
            }
        }
        for (project, group) in by_project {
            let pkey = format!("project:{project}");
            let shut = self.party_collapsed.contains(&pkey);
            let eligible = group.iter().find(|m| m.can_launch()).cloned();
            let mut header = div().w_full().min_w_0().h(px(26.)).flex().gap(px(12.)).items_center().child(self.group_toggle(
                &pkey,
                basename(&project).to_string(),
                &summary(&group),
                shut,
                cx,
            ));
            if let Some(source) = eligible {
                let busy = self.is_busy(&format!("project-add:{project}"));
                let (p, t, s) = (project.clone(), source.terminal.clone(), source.spawn.clone());
                header = header.child(
                    button(format!("party-project-add-{project}"), if busy { "…".into() } else { "+".into() })
                        .px(px(8.))
                        .py(px(2.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.project_add(&p, &t, &s, cx);
                        })),
                );
            }
            if let Some(n) = self.notices.get(&format!("project-add:{project}")) {
                header = header.child(small(n.clone(), 0xeee5d3));
            }
            let mut block = div()
                .id(SharedString::from(format!("party-project-{project}")))
                .w_full()
                .min_w_0()
                .flex_none()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(header);
            if !shut {
                let mut worktrees: Vec<String> = vec![];
                for m in &group {
                    if !worktrees.contains(&m.worktree) {
                        worktrees.push(m.worktree.clone());
                    }
                }
                for path in worktrees {
                    let wt: Vec<Member> = group.iter().filter(|m| m.worktree == path).cloned().collect();
                    block =
                        block.child(self.worktree_group(&path, &wt, &project, (group_width, card_w, card_h), show_children, &summary, cx));
                }
            }
            root = root.child(block);
        }
        root.into_any_element()
    }

    fn group_toggle(&self, key: &str, name: String, summary: &str, shut: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let k = key.to_string();
        div()
            .id(SharedString::from(format!("party-toggle-{key}")))
            .flex_1()
            .min_w_0()
            .overflow_hidden()
            .h(px(22.))
            .flex()
            .gap(px(6.))
            .items_center()
            .text_size(px(11.))
            .text_color(hex(colors::LIGHT))
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this.party_collapsed.remove(&k) {
                    this.party_collapsed.insert(k.clone());
                }
                cx.notify();
            }))
            .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(format!("{} {name}", if shut { "▸" } else { "▾" })))
            .child(div().flex_none().whitespace_nowrap().text_size(px(10.)).text_color(hex(DIM)).child(summary.to_string()))
    }

    /// One worktree's block in the Party HUD: `name · branch`, `+`, rename, ☢, and its companions' cards.
    #[allow(clippy::too_many_arguments)]
    fn worktree_group(
        &self,
        path: &str,
        group: &[Member],
        project: &str,
        (group_width, card_w, card_h): (f64, f64, f64),
        show_children: bool,
        summary: &dyn Fn(&[Member]) -> String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let row = self.workspace_row(path);
        let name = Some(group[0].name.clone())
            .filter(|n| !n.is_empty())
            .or_else(|| row.map(|r| r.name.clone()).filter(|n| !n.is_empty()))
            .unwrap_or_else(|| worktree_label(basename(path)));
        let branch = row.map(|r| r.branch.clone()).unwrap_or_default();
        let heading = if branch.is_empty() { name.clone() } else { format!("{name} · {branch}") };
        let source = group.iter().find(|m| m.can_launch()).cloned();
        let wkey = format!("worktree:{path}");
        let shut = self.party_collapsed.contains(&wkey);
        let mut controls = div().flex_none().h(px(22.)).flex().gap(px(8.)).items_center();
        if let Some(src) = &source {
            let add_key = format!("add:{path}");
            let busy = self.is_busy(&add_key);
            let (p, t) = (path.to_string(), src.terminal.clone());
            controls = controls.child(
                button(format!("party-add-{path}"), if busy { "…".into() } else { "+".into() })
                    .px(px(8.))
                    .py(px(2.))
                    .on_click(cx.listener(move |this, _, _, cx| this.add_companion(&p, &t, cx))),
            );
            let (m1, m2) = (src.clone(), src.clone());
            controls = controls.child(button(format!("party-rename-{path}"), "✎".into()).px(px(8.)).py(px(2.)).on_click(cx.listener(
                move |this, ev: &gpui::ClickEvent, _, cx| {
                    let (ox, oy, _, _) = this.page_box.get();
                    this.rename_at = Some((f64::from(ev.position().x) - ox, f64::from(ev.position().y) - oy));
                    this.edit_worktree(&m1, WorktreeMode::Rename, cx);
                },
            )));
            let main = path == project;
            controls = controls.child(
                button(format!("party-nuke-{path}"), "☢".into())
                    .px(px(8.))
                    .py(px(2.))
                    .text_color(hex(if main { 0xf0bc75 } else { 0xff8b83 }))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_worktree(&m2, if main { WorktreeMode::RemoveProject } else { WorktreeMode::Delete }, cx);
                    })),
            );
        }
        let mut block = div()
            .id(SharedString::from(format!("party-worktree-{path}")))
            .flex_none()
            .w(px(group_width as f32))
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(3.))
            .px(px(4.))
            .border_1()
            .border_color(hex(colors::DARK))
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .h(px(26.))
                    .flex()
                    .gap(px(12.))
                    .items_center()
                    .child(self.group_toggle(&wkey, heading, &summary(group), shut, cx))
                    .child(controls),
            );
        if let Some(n) = self.notices.get(&format!("add:{path}")) {
            block = block.child(div().w_full().text_size(px(10.)).text_color(hex(colors::LIGHT)).child(n.clone()));
        }
        if !shut {
            let mut cards = div().w_full().min_w_0().flex().flex_wrap().items_start().gap(px(16.));
            for m in group {
                cards = cards.child(self.party_card(m, card_w, card_h, show_children, cx));
            }
            block = block.child(cards);
        }
        block
    }

    // ---- Broadcast (battlefield.js `broadcastPanel`) ----

    fn broadcast_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let members = self.hub_members.clone();
        let everyone = self.broadcast_everyone;
        let top = broadcast_receivers(&members, false);
        let receivers = if everyone { members.clone() } else { top.clone() };
        let (n, children) = (receivers.len(), members.len() - top.len());
        let busy = self.broadcast_busy;
        let mut panel = div()
            .id("broadcast-panel")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .child(text_box(&self.broadcast_text, false).w_full())
            .child(
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .gap(px(10.))
                    .items_center()
                    .child(div().id("broadcast-count").text_size(px(12.)).text_color(hex(DIM)).child(if n > 0 {
                        format!("Reaches {n} waifu{}", if n == 1 { "" } else { "s" })
                    } else {
                        "No waifus to reach".to_string()
                    }))
                    .children((n > 0).then(|| {
                        div()
                            .id("broadcast-show")
                            .text_size(px(12.))
                            .text_color(hex(GOLD))
                            .cursor_pointer()
                            .child(if self.broadcast_show { "▾ Hide recipients" } else { "▸ Show recipients" })
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.broadcast_show = !this.broadcast_show;
                                cx.notify();
                            }))
                    }))
                    .child(div().flex_1())
                    .child(
                        button("broadcast-send".into(), if busy { "Sending…".into() } else { "Send".into() })
                            .when(n == 0 || busy, |d| d.text_color(hex(DIM)))
                            .on_click(cx.listener(|this, _, _, cx| this.send_broadcast(cx))),
                    ),
            );
        if self.broadcast_show {
            let mut list = div().id("broadcast-receivers").w_full().min_w_0().flex().flex_col().gap(px(3.)).pl(px(4.));
            for m in &receivers {
                let (name, plate) = self.name_of(&m.character);
                let worktree = if m.name.is_empty() { worktree_label(basename(&m.worktree)) } else { m.name.clone() };
                list = list.child(
                    div().flex().gap(px(8.)).items_center().text_size(px(12.)).child(div().text_color(plate).child(name)).child(
                        div().text_color(hex(DIM)).whitespace_nowrap().overflow_hidden().child(format!(
                            "{} · {worktree} · {}",
                            basename(&m.project),
                            m.terminal
                        )),
                    ),
                );
            }
            panel = panel.child(list);
        }
        panel = panel.child(
            div()
                .id("broadcast-everyone")
                .flex()
                .gap(px(8.))
                .items_center()
                .cursor_pointer()
                .on_click(cx.listener(|this, _, _, cx| {
                    this.broadcast_everyone = !this.broadcast_everyone;
                    cx.notify();
                }))
                .child(div().text_size(px(14.)).text_color(hex(if everyone { GOLD } else { DIM })).child(if everyone {
                    "☑"
                } else {
                    "☐"
                }))
                .child(div().text_size(px(12.)).child(format!("Everyone, including the {children} spawned by other waifus"))),
        );
        if let Some(report) = &self.broadcast_report {
            let shown = if report.text.chars().count() > 60 {
                format!("{}…", report.text.chars().take(59).collect::<String>())
            } else {
                report.text.clone()
            };
            let mut list = div()
                .id("broadcast-results")
                .w_full()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.))
                .pt(px(4.))
                .child(small(format!("Last broadcast · “{shown}”"), DIM));
            for (terminal, character, ok, note) in &report.results {
                let (name, plate) = self.name_of(character);
                list = list.child(
                    div()
                        .id(SharedString::from(format!("broadcast-result-{terminal}")))
                        .flex()
                        .gap(px(8.))
                        .items_center()
                        .text_size(px(12.))
                        .child(div().text_color(hex(if *ok { 0x5fcf85 } else { 0xff8b83 })).child(if *ok { "✓" } else { "✗" }))
                        .child(div().text_color(plate).child(name))
                        .child(div().text_color(hex(DIM)).child(format!("{terminal} · {note}"))),
                );
            }
            panel = panel.child(list);
        }
        panel.into_any_element()
    }

    /// One `terminal.send` per receiver, all at once; the field as it is now decides who.
    pub(crate) fn send_broadcast(&mut self, cx: &mut Context<Self>) {
        let text = self.broadcast_text.read(cx).value().trim().to_string();
        let receivers = broadcast_receivers(&self.hub_members, self.broadcast_everyone);
        if text.is_empty() || self.broadcast_busy || receivers.is_empty() {
            return;
        }
        let Some(client) = self.core.read(cx).client.clone() else {
            self.broadcast_report =
                Some(BroadcastReport { text, results: vec![("—".into(), String::new(), false, "The core is not connected".into())] });
            cx.notify();
            return;
        };
        self.broadcast_busy = true;
        self.broadcast_report = None;
        self.broadcast_show = false; // the outcome list takes the room
        cx.notify();
        let sends: Vec<(String, String)> = receivers.iter().map(|m| (m.terminal.clone(), m.character.clone())).collect();
        let message = text.clone();
        let task = cx.background_executor().spawn(async move {
            sends
                .into_iter()
                .map(|(terminal, character)| {
                    let r = client.call::<Value>("terminal.send", json!({"terminal": terminal, "text": message}));
                    match r {
                        Ok(_) => (terminal, character, true, "sent".to_string()),
                        Err(e) => (
                            terminal,
                            character,
                            false,
                            if e.kind() == Some("blocked") { "waiting on you in their terminal".to_string() } else { e.to_string() },
                        ),
                    }
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            let _ = this.update(cx, |m, cx| {
                m.broadcast_busy = false;
                let all_ok = results.iter().all(|r| r.2);
                m.broadcast_report = Some(BroadcastReport { text: text.clone(), results });
                // The field clears only when it still holds the message that went out, never a newer draft.
                if all_ok && m.broadcast_text.read(cx).value().trim() == text {
                    m.clear_broadcast_text = true;
                }
                cx.notify();
            });
        })
        .detach();
    }

    // ---- Settings (battlefield.js settings panel): reduced motion, biomes per project ----

    fn projects_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let members = self.hub_members.clone();
        let mut projects: Vec<String> = members.iter().map(|m| m.project.clone()).collect();
        projects.sort();
        projects.dedup();
        if self.remove_project_confirm.as_ref().is_some_and(|p| !projects.contains(p)) {
            self.remove_project_confirm = None;
        }
        self.projects_section(&projects, &members, cx).into_any_element()
    }

    /// Settings → Projects: an island lives as long as a companion runs in its folder, so "add" starts
    /// one there (`waifu spawn`) and "remove" dismisses every local companion of that project.
    fn projects_section(&self, projects: &[String], members: &[Member], cx: &mut Context<Self>) -> Stateful<Div> {
        let spawning = self.is_busy("project-spawn");
        let weak = cx.entity().downgrade();
        let mut section = div()
            .id("projects")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .pt(px(8.))
            .child(div().text_size(px(16.)).text_color(hex(GOLD)).child("Projects"))
            .child(small("An island stands while a waifu runs in its folder. Add one by starting a waifu there; remove one by dismissing every waifu in it.".into(), DIM))
            .child(
                // Reading order: where, how, then the action; wrap on compact panels.
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.))
                    .items_center()
                    .child(text_box(&self.project_text, false).flex_1().min_w(px(160.)).py(px(4.)))
                    .child(button("project-browse".into(), "Browse…".into()).on_click(cx.listener(|this, _, _, cx| this.browse_project(cx))))
                    .child(div().w(px(112.)).flex_none().child(Select::new(&self.project_agent).id("project-agent").placeholder("Harness")))
                    .child(
                        div().flex_none().child(Checkbox::new("project-main").label("Main checkout").checked(self.project_main).on_click(move |checked, _, cx| {
                            let _ = weak.update(cx, |m, cx| {
                                m.project_main = *checked;
                                cx.notify();
                            });
                        })),
                    )
                    .child(
                        button("project-add".into(), if spawning { "Starting…".into() } else { "Add project".into() })
                            .when(spawning, |d| d.text_color(hex(DIM)))
                            .on_click(cx.listener(|this, _, _, cx| this.add_project(cx))),
                    ),
            );
        if let Some(n) = self.notices.get("project-spawn") {
            section = section.child(small(n.clone(), 0xeee5d3));
        }
        for project in projects {
            let local: Vec<&Member> = members.iter().filter(|m| &m.project == project && !m.terminal.contains('/')).collect();
            let busy = local.iter().any(|m| self.is_busy(&format!("dismiss:{}", m.key())));
            let confirming = self.remove_project_confirm.as_deref() == Some(project.as_str());
            let mut row = div()
                .id(SharedString::from(format!("project-row-{project}")))
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .gap(px(8.))
                .items_center()
                .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(project.clone()))
                .child(small(format!("{} local waifu{}", local.len(), if local.len() == 1 { "" } else { "s" }), DIM));
            if busy {
                row = row.child(small("Dismissing…".into(), DIM));
            } else if confirming {
                let (p1, n) = (project.clone(), local.len());
                row = row
                    .child(
                        button(format!("project-remove-yes-{project}"), format!("Dismiss {n} and remove"))
                            .text_color(hex(0xff8b83))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.remove_project_confirm = None;
                                this.remove_project(&p1, cx);
                            })),
                    )
                    .child(button(format!("project-remove-no-{project}"), "Keep".into()).on_click(cx.listener(|this, _, _, cx| {
                        this.remove_project_confirm = None;
                        cx.notify();
                    })));
            } else if local.is_empty() {
                row = row.child(small("Remote only".into(), DIM)); // nothing here can be dismissed from this machine
            } else {
                let p = project.clone();
                row = row.child(button(format!("project-remove-{project}"), "Remove".into()).text_color(hex(0xff8b83)).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.remove_project_confirm = Some(p.clone());
                        cx.notify();
                    }),
                ));
            }
            section = section.child(row);
        }
        section
    }

    /// The system's folder picker fills the project field.
    pub(crate) fn browse_project(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Choose".into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.first()
            {
                let text = path.to_string_lossy().to_string();
                let _ = this.update(cx, |m, cx| {
                    m.set_project_text = Some(text);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Starts the first companion of a folder (`waifu spawn <agent> --cwd <dir>`); the island follows.
    pub(crate) fn add_project(&mut self, cx: &mut Context<Self>) {
        let typed = self.project_text.read(cx).value().trim().to_string();
        if typed.is_empty() || self.busy.contains("project-spawn") {
            return;
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let expanded = match typed.strip_prefix("~/") {
            Some(rest) => format!("{home}/{rest}"),
            None if typed == "~" => home.clone(),
            None => typed.clone(),
        };
        let path = std::path::PathBuf::from(&expanded);
        if !path.is_absolute() {
            self.notices.insert("project-spawn".into(), format!("{typed}: use an absolute path (or ~/…)."));
            cx.notify();
            return;
        }
        // Whether it is a folder is checked on the background task: a slow or unmounted path must not hold the window.
        self.busy.insert("project-spawn".into());
        self.notices.remove("project-spawn");
        cx.notify();
        let agent = self.project_agent.read(cx).selected_value().copied().unwrap_or("claude").to_string();
        let (app_home, main) = (self.app_home.clone(), self.project_main);
        let task = cx.background_executor().spawn(async move { helpers::spawn_in(&app_home, &agent, &path, main) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                m.busy.remove("project-spawn");
                match result {
                    Ok(v) => {
                        let name = v.get("character").and_then(Value::as_str).map(|c| m.name_of(c).0).unwrap_or_default();
                        let terminal = v.get("terminal").and_then(Value::as_str).unwrap_or("");
                        let w = helpers::warnings(&v);
                        m.notices.insert("project-spawn".into(), format!("{name} is on {terminal}. {w}").trim().to_string());
                        m.set_project_text = Some(String::new());
                    }
                    Err(e) => {
                        m.notices.insert("project-spawn".into(), e);
                    }
                }
                m.refresh_observe(true, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Dismisses every local companion of a project, each through `dismiss` (so the cards show their own
    /// progress and the chat windows close as they go); the island goes with the last.
    /// A dismissal in `project` finished: a Remove project confirmation waiting on it closes once none
    /// is left running, or shows what failed.
    fn project_dismissed(&mut self, gone: &Member, cx: &mut Context<Self>) {
        let Some(e) = &self.worktree_edit else { return };
        // What the window waits on: the project's companions (Remove project) or the folder's (gone).
        let (mode, project, worktree) = (e.mode, e.member.project.clone(), e.member.worktree.clone());
        let scope = |m: &Member| match mode {
            WorktreeMode::RemoveProject => m.project == project,
            WorktreeMode::Gone => m.worktree == worktree,
            _ => false,
        };
        if !e.busy || !scope(gone) {
            return;
        }
        let running = self.hub_members.iter().any(|m| scope(m) && self.busy.contains(&format!("dismiss:{}", m.key())));
        if running {
            return;
        }
        match self.notices.get("dismiss").cloned() {
            Some(err) => {
                if let Some(e) = &mut self.worktree_edit {
                    e.busy = false;
                    e.error = Some(err);
                }
            }
            None => {
                self.worktree_edit = None;
                self.wins.retain(|w| !matches!(w.content, Content::Worktree));
            }
        }
        cx.notify();
    }

    pub(crate) fn remove_project(&mut self, project: &str, cx: &mut Context<Self>) {
        let targets: Vec<Member> = self.hub_members.iter().filter(|m| m.project == project && !m.terminal.contains('/')).cloned().collect();
        for m in &targets {
            self.dismiss(m, cx);
        }
    }

    /// Settings take effect in the Hub at once and are written to the app's settings file,
    /// unless that file could not be read: a broken file is never replaced by defaults.
    pub(crate) fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.clone();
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

    // ---- Worktree editor (party.js `worktreePanel`): rename, or review and delete ----

    pub(crate) fn worktree_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.sync_fields(window, cx);
        let Some(edit) = self.worktree_edit.clone() else {
            return div().p(px(8.)).child("Nothing to edit.").into_any_element();
        };
        let busy = edit.busy;
        let path = edit.member.worktree.clone();
        let name = if edit.member.name.is_empty() { worktree_label(basename(&path)) } else { edit.member.name.clone() };
        let mut root = div()
            .id("worktree-editor")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(8.))
            .p(px(8.))
            .text_size(px(13.))
            .text_color(hex(colors::LIGHT))
            .bg(hex(colors::FILL));
        if edit.mode == WorktreeMode::Gone {
            let local: Vec<Member> = self.hub_members.iter().filter(|m| m.worktree == path && !m.terminal.contains('/')).cloned().collect();
            let names: Vec<String> = local.iter().map(|m| self.name_of(&m.character).0).collect();
            let n = local.len();
            let busy = edit.busy || local.iter().any(|m| self.is_busy(&format!("dismiss:{}", m.key())));
            return root
                .child(div().text_size(px(15.)).text_color(hex(0xf0bc75)).child(format!("{name} is already gone")))
                .child(div().text_color(hex(DIM)).child(path.clone()))
                .child(div().child(
                    "Its folder was removed outside the app (often by its own waifu, cleaning up after a merge), so there is nothing left to delete.",
                ))
                .child(div().child(if n == 0 {
                    "No waifu runs there any more; the clearing goes once the field catches up.".to_string()
                } else {
                    format!("Still running in it: {}. Dismiss them to clear it from the Hub; their chats are archived.", names.join(", "))
                }))
                .children(edit.error.clone().map(|e| div().text_color(hex(0xff8b83)).child(e)))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .when(n > 0, |d| {
                            d.child(
                                button("worktree-gone-dismiss".into(), if busy { "Dismissing…".into() } else { format!("Dismiss {n}") })
                                    .text_color(hex(0xff8b83))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        // The window stays until every dismissal is done (`project_dismissed`).
                                        if busy {
                                            return;
                                        }
                                        if let Some(e) = &mut this.worktree_edit {
                                            e.busy = true;
                                            e.error = None;
                                        }
                                        this.notices.remove("dismiss");
                                        for m in &local {
                                            this.dismiss(m, cx);
                                        }
                                    })),
                            )
                        })
                        .child(
                            button("worktree-cancel".into(), "Cancel".into())
                                .on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
                        ),
                )
                .into_any_element();
        }
        if edit.mode == WorktreeMode::RemoveProject {
            let project = edit.member.project.clone();
            let local: Vec<Member> =
                self.hub_members.iter().filter(|m| m.project == project && !m.terminal.contains('/')).cloned().collect();
            let names: Vec<String> = local.iter().map(|m| self.name_of(&m.character).0).collect();
            let n = local.len();
            let busy = edit.busy || local.iter().any(|m| self.is_busy(&format!("dismiss:{}", m.key())));
            let p = project.clone();
            return root
                .child(div().text_size(px(15.)).text_color(hex(0xf0bc75)).child(format!("Remove {} from the Hub?", basename(&project))))
                .child(div().text_color(hex(DIM)).child(project.clone()))
                .child(div().child(if n == 0 {
                    "No waifu runs here on this Mac, so there is nothing to dismiss.".to_string()
                } else {
                    format!("Dismisses its {n} local waifu{}: {}. Their chats are archived.", if n == 1 { "" } else { "s" }, names.join(", "))
                }))
                .child(div().text_color(hex(DIM)).child("Nothing on disk changes: the checkout, its branches and its worktrees stay. Start a waifu there to bring the island back."))
                .children(edit.error.clone().map(|e| div().text_color(hex(0xff8b83)).child(e)))
                .child(
                    div()
                        .flex()
                        .gap(px(8.))
                        .when(n > 0, |d| {
                            d.child(
                                button("project-remove-confirm".into(), if busy { "Dismissing…".into() } else { format!("Dismiss {n} and remove") })
                                    .text_color(hex(0xff8b83))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        // The window stays until every dismissal is done (`project_dismissed`).
                                        if busy {
                                            return;
                                        }
                                        if let Some(e) = &mut this.worktree_edit {
                                            e.busy = true;
                                            e.error = None;
                                        }
                                        this.notices.remove("dismiss"); // an older failure is not this one
                                        this.remove_project(&p, cx);
                                    })),
                            )
                        })
                        .child(
                            button("worktree-cancel".into(), "Cancel".into())
                                .on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
                        ),
                )
                .into_any_element();
        }
        if edit.mode == WorktreeMode::Delete {
            let plan = edit.preview.clone();
            let ready = plan.is_some() && !busy;
            root = root
                .child(div().text_size(px(15.)).text_color(hex(0xff8b83)).child(format!("Delete {name}?")))
                .child(div().text_color(hex(DIM)).child(path.clone()));
            if let Some(plan) = &plan {
                let branch = plan.get("branch").and_then(Value::as_str).unwrap_or("");
                let changes = plan.get("changes").and_then(Value::as_u64).unwrap_or(0);
                let terminals: Vec<String> = plan
                    .get("terminals")
                    .and_then(Value::as_array)
                    .map(|t| {
                        t.iter()
                            .map(|x| {
                                let who = x.get("character").or_else(|| x.get("name")).and_then(Value::as_str).unwrap_or("");
                                format!("{} ({})", self.name_of(who).0, x.get("terminal").and_then(Value::as_str).unwrap_or(""))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                root = root
                    .child(div().child(format!(
                        "Permanently delete this folder, including untracked and ignored files, and {}.",
                        if branch.is_empty() {
                            "its detached checkout".to_string()
                        } else {
                            format!("branch {branch} (including unmerged commits)")
                        }
                    )))
                    .child(div().child(format!(
                        "{changes} changed/untracked entries. Stop {} terminal{}: {}. Their waifu chat history will be archived.",
                        terminals.len(),
                        if terminals.len() == 1 { "" } else { "s" },
                        terminals.join(", ")
                    )))
                    .child(div().child("Are you sure? This cannot be undone."));
            }
            let mut controls = div().flex().flex_wrap().gap(px(8.));
            if plan.is_some() {
                controls = controls.child(
                    button("worktree-delete-confirm".into(), if busy { "Removing…".into() } else { "Yes, delete".into() })
                        .text_color(hex(if ready { 0xff8b83 } else { DIM }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if ready {
                                this.delete_worktree(cx);
                            }
                        })),
                );
            }
            if !busy {
                controls = controls.child(
                    button("worktree-review-refresh".into(), "Review again".into())
                        .on_click(cx.listener(|this, _, _, cx| this.inspect_worktree(cx))),
                );
            }
            controls = controls.child(
                button("worktree-cancel".into(), "Cancel".into()).on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
            );
            root = root.child(controls);
            if let Some(n) = &edit.notice {
                root = root.child(div().child(n.clone()));
            }
            if let Some(e) = &edit.error {
                root = root.child(div().text_color(hex(0xff8b83)).child(e.clone()));
            }
            return root.into_any_element();
        }
        // A rename has no window: it is the one-line editor (`rename_overlay`).
        root.into_any_element()
    }

    /// Synchronize the Hub's inline rename, or show the fallback editor for other panels.
    /// Enter saves, Escape aborts; blank keeps the folder's name.
    pub(crate) fn rename_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.sync_fields(window, cx);
        let edit = self.worktree_edit.clone().filter(|e| e.mode == WorktreeMode::Rename);
        let inline = edit
            .as_ref()
            .filter(|_| self.rename_at.is_none())
            .map(|e| (e.member.worktree.clone(), self.worktree_text.clone(), e.error.clone()));
        self.hub.update(cx, |hub, cx| {
            if hub.inline_rename != inline {
                hub.inline_rename = inline;
                cx.notify();
            }
        });
        let edit = edit?;
        let (x, y) = self.rename_at?;
        let (vw, vh) = self.viewport;
        let w = 360.0;
        let (x, y) = ((x - 24.0).min(vw - w - 8.0).max(8.0), (y + 14.0).min(vh - 90.0).max(8.0));
        let mut line =
            div()
                .id("rename-overlay")
                .absolute()
                .left(px(x as f32))
                .top(px(y as f32))
                .w(px(w as f32))
                .flex()
                .flex_col()
                .gap(px(4.))
                .p(px(6.))
                .bg(hex(PANEL))
                .border_1()
                .border_color(hex(GOLD))
                .text_size(px(12.))
                .text_color(hex(colors::LIGHT))
                // Clicks stay here (they would start a pan on the Hub), and Esc aborts before the field sees it.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .capture_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.close_worktree_editor(cx);
                    }
                }))
                .child(div().flex().items_center().gap(px(6.)).child(text_box(&self.worktree_text, false).flex_1().min_w_0()).child(
                    button("rename-abort".into(), "✕".into()).on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
                ));
        if edit.busy {
            line = line.child(div().text_color(hex(DIM)).child("Saving…"));
        } else if let Some(e) = &edit.error {
            line = line.child(div().text_color(hex(0xff8b83)).child(e.clone()));
        }
        Some(line.into_any_element())
    }

    /// party.js `editWorktree`: opens the editor window for a worktree, by one of its local companions.
    pub(crate) fn edit_worktree(&mut self, member: &Member, mode: WorktreeMode, cx: &mut Context<Self>) {
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) || member.terminal.contains('/') {
            return;
        }
        self.worktree_edit = Some(WorktreeEdit { member: member.clone(), mode, busy: false, error: None, notice: None, preview: None });
        // Only a chosen name is pre-filled: an empty field keeps the folder name, as the editor says.
        // A worktree whose folder is already gone has nothing to delete (inspecting it fails): its companions
        // still running there are what is left.
        let mode = if mode == WorktreeMode::Delete && !std::path::Path::new(&member.worktree).exists() { WorktreeMode::Gone } else { mode };
        if let Some(e) = &mut self.worktree_edit {
            e.mode = mode;
        }
        self.set_worktree_text = Some(if mode == WorktreeMode::Delete { String::new() } else { member.name.clone() });
        match mode {
            WorktreeMode::Delete => {
                self.rename_at = None;
                self.open_worktree_window(cx);
                self.inspect_worktree(cx);
            }
            WorktreeMode::RemoveProject | WorktreeMode::Gone => {
                self.rename_at = None;
                self.open_worktree_window(cx);
            }
            // In place where ✎ was clicked; from anywhere else, near the top of the page.
            WorktreeMode::Rename => {
                if self.rename_at.is_none() {
                    self.rename_at = Some((self.viewport.0 / 2.0 - 180.0, 60.0));
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn close_worktree_editor(&mut self, cx: &mut Context<Self>) {
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) {
            return;
        }
        self.worktree_edit = None;
        self.rename_at = None;
        self.wins.retain(|w| !matches!(w.content, Content::Worktree));
        cx.notify();
    }

    fn worktree_args(&self, cmd: &str) -> Option<Vec<String>> {
        let e = self.worktree_edit.as_ref()?;
        Some(vec![cmd.to_string(), e.member.terminal.clone(), e.member.spawn.clone()])
    }

    /// party.js `saveWorktreeName`: the helper turns spaces into dashes and writes the name file.
    pub(crate) fn save_worktree_name(&mut self, cx: &mut Context<Self>) {
        let Some(mut args) = self.worktree_args("rename") else { return };
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) {
            return;
        }
        args.push(self.worktree_text.read(cx).value().trim().to_string()); // stray spaces around the name
        self.worktree_busy(true, None, cx);
        self.run_action(
            "worktree".into(),
            "companion-worktree-admin",
            args,
            true,
            |this, result, cx| match result {
                Ok(_) => {
                    this.worktree_edit = None;
                    this.rename_at = None;
                    this.wins.retain(|w| !matches!(w.content, Content::Worktree));
                    this.hub.update(cx, |h, _| h.forget_names());
                    cx.notify();
                }
                Err(e) => this.worktree_busy(false, Some(e), cx),
            },
            cx,
        );
    }

    pub(crate) fn inspect_worktree(&mut self, cx: &mut Context<Self>) {
        let Some(args) = self.worktree_args("inspect") else { return };
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) {
            return;
        }
        if let Some(e) = &mut self.worktree_edit {
            e.preview = None;
            e.notice = Some("Loading worktree…".into());
        }
        self.worktree_busy(true, None, cx);
        self.run_action(
            "worktree".into(),
            "companion-worktree-admin",
            args,
            false,
            |this, result, cx| {
                if let Some(e) = &mut this.worktree_edit {
                    match result {
                        Ok(v) => {
                            e.preview = Some(v);
                            e.notice = None;
                        }
                        Err(err) => {
                            e.error = Some(err);
                            e.notice = None;
                        }
                    }
                    e.busy = false;
                }
                cx.notify();
            },
            cx,
        );
    }

    /// party.js `deleteWorktree`: start the removal job, then follow its status until done or failed.
    pub(crate) fn delete_worktree(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.worktree_edit.clone() else { return };
        let Some(plan) = edit.preview.clone() else { return };
        if edit.busy {
            return;
        }
        let field = |k: &str| plan.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let args = vec!["delete".to_string(), edit.member.terminal.clone(), edit.member.spawn.clone(), field("token"), field("phrase")];
        let name = if edit.member.name.is_empty() { worktree_label(basename(&edit.member.worktree)) } else { edit.member.name.clone() };
        // The companions the plan removes with the worktree: they wave goodbye once it is done.
        let leaving: Vec<(String, String)> = plan
            .get("terminals")
            .and_then(Value::as_array)
            .map(|t| {
                t.iter()
                    .filter_map(|x| {
                        let terminal = x.get("terminal").and_then(Value::as_str)?.to_string();
                        let who = x.get("character").or_else(|| x.get("name")).and_then(Value::as_str).unwrap_or("");
                        Some((terminal, self.name_of(who).0))
                    })
                    .collect()
            })
            .unwrap_or_default();
        if let Some(e) = &mut self.worktree_edit {
            e.notice = Some("Starting removal…".into());
        }
        self.worktree_busy(true, None, cx);
        let app_home = self.app_home.clone();
        let task = cx.background_executor().spawn(async move {
            let started = helpers::run_helper(&app_home, "companion-worktree-admin", &args)?;
            let id = started.get("id").and_then(Value::as_str).ok_or("The removal job returned no id.")?.to_string();
            Ok::<String, String>(id)
        });
        cx.spawn(async move |this, cx| {
            let id = match task.await {
                Ok(id) => id,
                Err(e) => {
                    let _ = this.update(cx, |m, cx| {
                        if let Some(e) = &mut m.worktree_edit {
                            e.preview = None;
                        }
                        m.worktree_busy(false, Some(e), cx);
                    });
                    return;
                }
            };
            let app_home = this.update(cx, |m, _| m.app_home.clone()).unwrap_or_default();
            for _ in 0..600 {
                let (home, id2) = (app_home.clone(), id.clone());
                let poll = cx
                    .background_executor()
                    .spawn(async move { helpers::run_helper(&home, "companion-worktree-admin", &["status".to_string(), id2]) })
                    .await;
                let outcome = this.update(cx, |m, cx| {
                    let job = match poll {
                        Ok(j) => j,
                        Err(_) => {
                            m.worktree_busy(false, Some(format!("Could not read removal status. Job {id} continues independently.")), cx);
                            return true;
                        }
                    };
                    let state = job.get("state").and_then(Value::as_str).unwrap_or("").to_string();
                    let message = job.get("message").and_then(Value::as_str).unwrap_or("").to_string();
                    if let Some(e) = &mut m.worktree_edit {
                        e.notice = Some(message.clone());
                    }
                    cx.notify();
                    match state.as_str() {
                        "failed" => {
                            if let Some(e) = &mut m.worktree_edit {
                                e.preview = None;
                            }
                            m.worktree_busy(false, Some(message), cx);
                            true
                        }
                        "done" => {
                            // Done: the window goes and a toast says so (a failure keeps the window, with its error).
                            m.worktree_edit = None;
                            m.wins.retain(|w| w.key != "worktree");
                            let detail =
                                if message.is_empty() { "Worktree, branch and waifus removed.".to_string() } else { message.clone() };
                            m.toasts.push(("Worktree deleted".into(), format!("{name}: {detail}")));
                            m.farewell(&leaving, cx);
                            m.hub.update(cx, |h, _| h.forget_names());
                            m.refresh_observe(true, cx);
                            true
                        }
                        _ => false,
                    }
                });
                if outcome.unwrap_or(true) {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
            let _ = this.update(cx, |m, cx| {
                m.worktree_busy(false, Some(format!("Removal is still running. Status is saved in worktree job {id}.")), cx)
            });
        })
        .detach();
    }

    fn worktree_busy(&mut self, busy: bool, error: Option<String>, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.worktree_edit {
            e.busy = busy;
            if error.is_some() {
                e.error = error;
                e.notice = None;
            } else if busy {
                e.error = None;
            }
        }
        cx.notify();
    }

    // ---- Spawning and dismissing, through the helpers ----

    /// party.js `addCompanion`: a random companion in the worktree of this companion.
    pub(crate) fn add_companion(&mut self, worktree: &str, terminal: &str, cx: &mut Context<Self>) {
        let key = format!("add:{worktree}");
        let k = key.clone();
        self.run_action(
            key,
            "companion-add",
            vec![terminal.to_string()],
            true,
            move |this, result, cx| {
                if let Ok(v) = result {
                    let w = helpers::warnings(&v);
                    if !w.is_empty() {
                        this.notices.insert(k, w);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    /// party.js `addProjectWorktree`: a new worktree off the main checkout with a random companion.
    pub(crate) fn project_add(&mut self, project: &str, terminal: &str, spawn: &str, cx: &mut Context<Self>) {
        let key = format!("project-add:{project}");
        let (k, pkey) = (key.clone(), format!("project:{project}"));
        self.run_action(
            key,
            "companion-project-add",
            vec![terminal.to_string(), spawn.to_string()],
            true,
            move |this, result, cx| {
                if let Ok(v) = result {
                    this.party_collapsed.remove(&pkey);
                    let w = helpers::warnings(&v);
                    if !w.is_empty() {
                        this.notices.insert(k, w);
                    }
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Companions gone (dismissed, or removed with their worktree): each waves goodbye in a toast, and its
    /// chats close, floating or in a tab.
    pub(crate) fn farewell(&mut self, leaving: &[(String, String)], cx: &mut Context<Self>) {
        for (terminal, name) in leaving {
            self.toasts.push((String::new(), format!("{name} waves goodbye…")));
            self.wins.retain(|w| !matches!(&w.content, Content::Chat { member, .. } if &member.terminal == terminal));
            while let Some(i) = self.tab_of(terminal) {
                if self.remove_tab(i).is_none() {
                    break;
                }
            }
        }
        cx.notify();
    }

    /// party.js `dismissCompanion`: stop one companion, keep its worktree, archive its chat.
    pub(crate) fn dismiss(&mut self, member: &Member, cx: &mut Context<Self>) {
        if member.terminal.contains('/') {
            return;
        }
        let key = format!("dismiss:{}", member.key());
        let (name, _) = self.name_of(&member.character);
        let terminal = member.terminal.clone();
        let gone = member.clone();
        self.run_action(
            key,
            "companion-dismiss",
            vec![member.terminal.clone(), member.spawn.clone()],
            true,
            move |this, result, cx| {
                match result {
                    Ok(v) => {
                        let w = helpers::warnings(&v);
                        if w.is_empty() {
                            this.notices.remove("dismiss");
                        } else {
                            this.notices.insert("dismiss".into(), w);
                        }
                        this.farewell(&[(terminal.clone(), name.clone())], cx);
                    }
                    Err(e) => {
                        this.notices.insert("dismiss".into(), format!("Dismiss {name}: {e}"));
                    }
                }
                this.project_dismissed(&gone, cx);
                cx.notify();
            },
            cx,
        );
    }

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
        let app_home = self.app_home.clone();
        let task = cx.background_executor().spawn(async move { helpers::run_helper(&app_home, helper, &args) });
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
            })
            .collect();
        format!(
            "page={:?} questing={} windows={kinds:?} quests={} observed={} observe_error={:?} children={} workspaces={} broadcast_report={} busy={:?} menu={} worktree_popup={} repo={} edits={:?} quest_notices={:?}",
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
                .collect::<Vec<_>>()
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
                if matches!(kind, PanelKind::Waifudex | PanelKind::Bestiary) {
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
