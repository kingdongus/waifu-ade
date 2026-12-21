//! Herdr Companions as a standalone herdr-core client.
//!
//! Waifu ADE: the companions' Hub, their chats and terminals, as a standalone herdr-core client.
//!
//!   waifu-ade [--terminal T]                       the Hub; with T, one companion's chat open over it
//!   companions --terminal T --selftest [--type TEXT --send] [--answer allow|deny|...] [--mail-demo] [--panel KIND]
//!              [--shot PATH] [--exit-after SECS]   drive the UI and exit (needs feature `selftest` for --shot)
//!   --exit-when K=V,.. [--exit-when-after SECS]  exit once the Hub's debug line has these words and keeps
//!                 them, after lacking one, not before SECS; --exit-after is then the time allowed
//!   --zoom Z      zoom the Hub to Z at 1.5 s
//!   --established  islands do not materialise: they are there from the first frame
//!   --glide pan|zoom  from 2 s on, move the camera in every frame (to and fro, or in and out)
//!   --toast-demo  show a worktree-deleted toast at 1 s
//!   --click-link  a real click on the last chat link drawn, at 6 s (opening prints instead)
//!   --nuke-demo T ☢'s window for terminal T's worktree at 4 s (shown only)
//!   --select-demo a drag across the last two chat lines and ⌘C at 6 s (copying prints)
//!   --remove-demo the Remove project confirmation at 4 s (nothing is dismissed)
//!   --rename-demo the rename editor for the first local companion's worktree at 4 s
//!   --reward-demo the first companion delivers 3 coins and 2 skulls at 4 s and wears the quest badge
//!   --particles   show particles whatever the settings say (not saved)

mod archive;
mod awake;
mod away;
mod bestiary;
mod bulk;
mod card_effects;
mod chat;
mod chrome;
mod clearings;
mod controls;
mod core;
mod file_selection;
mod floating;
mod hall;
mod helpers;
mod hub;
mod inbox;
mod inn;
mod inventory;
mod journal;
mod keynav;
mod lineage_links;
mod machine;
mod main_render;
mod memories;
mod menu_dock;
mod menus;
mod notifications;
mod palette;
mod panels;
mod party_cards;
mod poll;
mod popups;
mod probe;
mod quest_watch;
mod routines;
mod rpg;
mod selftest;
mod startup;
mod stranded;
mod tab_lineage;
mod tabs;
mod telegram;
mod telegram_chat;
mod terminal;
mod text_select;
mod tokens;
mod toolbar;
mod ui;
mod view_session;
mod vitals;
mod waifudex;
mod windows;

use chat::ChatView;
use companion_chat::extras::Roster;
use companion_hub::world::{Member, WindowBox};
use companion_state::observe::ObserveSnapshot;
use companion_state::settings::{AppSettings, read_settings};
use companion_state::types::Board;
use companion_state::{StateDir, waifu_home};
use core::Core;
use gpui::prelude::*;
use gpui::{App, Bounds, Context, Entity, Pixels, SharedString, Window, WindowBounds, WindowOptions, px, size};
use gpui_component::IndexPath;
use gpui_component::input::TextareaState;
use gpui_component::select::{SelectItem, SelectState};
use hub::{HubEvent, HubView};
use main_render::Body;
use panels::{BroadcastReport, PanelKind};
use startup::{Args, args, load_fonts, theme};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tabs::{TAB_H, Tab};

// The chat's keys, bound on the text field's own "Input" context after the kit's bindings so they win;
// a handler with nothing to do propagates to the field's binding (see chat.rs).
gpui::actions!(
    companions,
    [
        Quit,
        ChatHistoryUp,
        ChatHistoryDown,
        ChatRecallUp,
        ChatRecallDown,
        ChatComplete,
        ChatStop,
        ChatPaste,
        HearthNext,
        HearthPrevious,
        TerminalTab,
        TerminalBackTab
    ]
);

/// Whether open chats tell the hooks they can take permission questions
/// (off for tests against someone's real companions).
pub static HEARTBEAT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Opt-in persistence against an isolated self-test home.
pub static RESTORE_VIEW_TEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The self-test counts as a watcher even when another app holds the focus.
pub static SELFTEST: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// The self-test's view of the chats' links: each one drawn, its centre in the window and its target.
pub static LINK_SPOTS: std::sync::Mutex<Vec<(f32, f32, String)>> = std::sync::Mutex::new(Vec::new());
/// The self-test's view of the chats' selectable lines: each one's box in the window (left, top, right, bottom).
pub static TEXT_SPOTS: std::sync::Mutex<Vec<(f32, f32, f32, f32)>> = std::sync::Mutex::new(Vec::new());

/// Opens a resolved link (`companion_chat::links::resolve`) with the system; the self-test prints it instead.
/// It is resolved again here: a file may have changed between the link being shown and the click.
pub fn open_link(url: &str, cx: &mut App) {
    let Some(url) = companion_chat::links::resolve(url) else { return };
    let url = url.as_str();
    if SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
        println!("open: {url}");
    } else {
        cx.open_url(url);
    }
}
/// `--particles`: the Hub shows particles whatever the settings say, reduced motion included (never saved).
pub static PARTICLES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Authoring guides are inert outside the isolated native selftest.
pub static HEARTH_GUIDES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub static SATELLITE_GUIDES: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Self-test (`--established`): islands are there from the start, as in an app that has shown them
/// before, where a new island takes eight seconds to materialise. For measuring the steady state.
pub static ESTABLISHED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Self-test: the Hub moves its camera in every frame, as a hand on the trackpad does
/// (0: not; 1: panning to and fro; 2: zooming in and out). For measuring how smooth movement is.
pub static GLIDE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// What a floating window shows: a companion's chat, one of the Hub's panels, a quest, or the worktree editor.
#[allow(clippy::large_enum_variant)] // a handful of windows; the member is read on every frame, so it stays inline
pub(crate) enum Content {
    Chat {
        member: Member,
        view: Entity<ChatView>,
    },
    Panel(PanelKind),
    Quest(String),
    Worktree,
    /// Reviewing a project's merged worktrees for removal.
    Cleanup,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WorktreeMode {
    Rename,
    Delete,
    /// ☢ on a main checkout: the project's companions are dismissed (nothing on disk is touched).
    RemoveProject,
    /// ☢ on a worktree whose folder is already gone (removed outside the app, often by its own
    /// companion): nothing to delete, its companions still running there are dismissed.
    Gone,
}

/// A rename, or a delete under review, for one worktree by one of its local companions.
#[derive(Clone)]
pub(crate) struct WorktreeEdit {
    pub member: Member,
    pub mode: WorktreeMode,
    pub busy: bool,
    pub error: Option<String>,
    pub notice: Option<String>,
    /// The inspect plan (token, phrase, branch, changes, terminals), once read.
    pub preview: Option<serde_json::Value>,
}

/// Whether a part of the window is left undrawn. Only in a profiling build (`--features
/// hub-profile`), and only for the parts named in `WAIFU_SKIP` (comma-separated): the difference
/// in draw time against a run that draws everything is what the part costs. The names are where
/// `skip` and `hub::part` are called.
#[cfg(feature = "hub-profile")]
pub(crate) fn skip(part: &str) -> bool {
    static SKIPPED: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    SKIPPED
        .get_or_init(|| std::env::var("WAIFU_SKIP").unwrap_or_default().split(',').map(str::to_owned).collect())
        .iter()
        .any(|p| p == part)
}

#[cfg(not(feature = "hub-profile"))]
#[inline(always)]
pub(crate) fn skip(_: &str) -> bool {
    false
}

/// A floating window over the Hub.
pub(crate) struct FloatingWin {
    pub key: String,
    pub content: Content,
    pub bx: WindowBox,
    pub folded: bool,
    pub z: u32,
}

enum WinDrag {
    Move { key: String, from: gpui::Point<Pixels>, start: WindowBox },
    Resize { key: String, from: gpui::Point<Pixels>, start: WindowBox },
}

/// A floating window's title bar; folded, the window is this and its border.
pub const TITLE_H: f32 = 42.0;
const TITLE_BG: u32 = 0x29283e;
const CHAT_BG: u32 = 0x101415;
pub(crate) const GOLD: u32 = 0xe3d7a3;
/// Ubermode's colour.
pub(crate) const UBER: u32 = 0xd84659;
pub(crate) const EDGE: u32 = 0x858099;
pub(crate) const PANEL: u32 = 0x1d1d2e;
pub(crate) const TEXT: u32 = 0xeee9dd;
pub(crate) const DIM: u32 = 0xc2bccf;

pub(crate) struct Main {
    telegram: telegram::Bridge,
    signal: telegram::Bridge,
    pub(crate) view_session: view_session::ViewSession,
    rpg: rpg::RpgUi,
    /// The bottom bar's own handle on the skin's images: its retained view replays them unpainted.
    bar_rpg: rpg::RpgUi,
    bar_hidden: bool,
    chrome: chrome::Chrome,
    journal: Entity<journal::JournalView>,
    menus: HashMap<menus::Page, Entity<menus::MenuView>>,
    menu_restore_focus: Option<menus::Page>,
    journal_restore_focus: bool,
    hall: Entity<hall::HallView>,
    hall_restore_focus: bool,
    quest_focus: HashMap<String, (gpui::FocusHandle, Option<gpui::FocusHandle>)>,
    quest_restore_focus: Option<gpui::FocusHandle>,
    pub palette: Option<Entity<palette::PaletteView>>,
    pub palette_focus: Option<gpui::FocusHandle>,
    /// Since when the window has been out of focus, and what each session had spent then: coming back after a
    /// long while shows what happened meanwhile (`away`).
    pub(crate) unfocused_since: Option<u64>,
    pub(crate) costs_when_left: HashMap<String, f64>,
    pub(crate) away: Option<crate::away::Away>,
    /// The card's keyboard focus, and where the keyboard was before it opened.
    pub(crate) away_focus: gpui::FocusHandle,
    pub(crate) away_return: Option<gpui::FocusHandle>,
    /// The waifu ⌘J went to last: pressing it again goes on to the next one waiting.
    pub jumped_to: Option<companion_hub::waiting::Waiting>,
    /// Chats with messages in their queue, by terminal: kept while closed, so that the messages are sent when
    /// the waifu is at rest. Opening the chat again takes up the same one.
    pub(crate) queued_chats: Vec<(String, Entity<ChatView>)>,
    /// The queues saved when the app last ran have been taken up again.
    pub(crate) queues_restored: bool,
    pub inn: Option<Entity<inn::InnView>>,
    /// The chat shown beside the Dispatch Hall while the Hall fills a tab: who, and her chat. It is the same
    /// chat as her window or tab has, when she has one: a terminal has one chat, wherever it is shown.
    pub(crate) hall_chat: Option<(Member, Entity<ChatView>)>,
    /// The quest shown beside the Quest Board while the Board fills a tab, by id.
    pub(crate) board_quest: Option<String>,
    /// The chat tab (by terminal) that shows a panel on its right side: her memories, or the Key Items.
    pub(crate) chat_beside: Option<(String, panels::PanelKind)>,
    /// The chat of a waifu she spawned, shown beside hers in her tab: her terminal, the spawned waifu, her chat.
    pub(crate) child_chat: Option<(String, Member, Entity<ChatView>)>,
    /// A waifu started from the Wayfinder, by terminal, and since when: her chat opens on the Hub when she arrives.
    pub(crate) arriving: Option<(String, std::time::Instant)>,
    /// The lines that join her chat to theirs in her tab.
    pub(crate) lineage_links: Entity<lineage_links::LineageLinks>,
    /// Where the rows of the waifus she spawned are scrolled to: the lines follow them.
    pub(crate) lineage_scroll: gpui::ScrollHandle,
    /// The arrow keys' map of each panel Main draws itself (the Party, Broadcast, Projects, the Beacon), and what
    /// its window scrolls with.
    pub(crate) panel_nav: std::collections::HashMap<PanelKind, (std::rc::Rc<crate::keynav::KeyNav>, gpui::ScrollHandle)>,
    /// Panels just opened whose first control is to take the keyboard once drawn.
    pub(crate) panel_entering: std::collections::HashMap<PanelKind, crate::keynav::Entering>,
    /// The map of the panel being drawn, which its controls join (`reach`).
    pub(crate) building_nav: Option<std::rc::Rc<crate::keynav::KeyNav>>,
    pub inventory: Entity<inventory::InventoryView>,
    pub machine: Entity<machine::MachineView>,
    pub memories: Entity<memories::MemoryView>,
    pub core: Entity<Core>,
    pub roster: Arc<Roster>,
    pub repo: PathBuf,
    pub state: StateDir,
    pub app_home: PathBuf,
    pub hub: Entity<HubView>,
    hearth_home_focus: gpui::FocusHandle,
    menu_dock: menu_dock::MenuDock,
    pub wins: Vec<FloatingWin>,
    drag: Option<WinDrag>,
    z: u32,
    pub viewport: (f64, f64),
    // Panel state.
    pub settings: AppSettings,
    pub board: Option<Board>,
    pub board_error: Option<String>,
    /// The pace of reading the board file. A forced read asked for during a read is not repeated.
    board_poll: poll::Poll,
    /// The pace of running the observer helper. A forced run asked for during a run follows it.
    observe_poll: poll::Poll,
    /// Notices companions sent the user (`waifu notify`).
    pub(crate) inbox: inbox::Inbox,
    /// Ubermode's hold on the Mac's sleep.
    awake: awake::Awake,
    /// The settings file could not be read: shown, and never overwritten.
    pub settings_error: Option<String>,
    pub quest_collapsed: HashSet<String>,
    pub broadcast_text: Entity<TextareaState>,
    pub broadcast_everyone: bool,
    pub broadcast_show: bool,
    pub broadcast_busy: bool,
    pub broadcast_report: Option<BroadcastReport>,
    pub clear_broadcast_text: bool,
    /// The bar for the waifus picked on the Hub: its message field, an action asking for a yes, a send or rest
    /// on its way, and the field to empty once a message went out.
    pub(crate) bulk_text: Entity<gpui_component::input::InputState>,
    pub(crate) bulk_confirm: Option<bulk::Confirm>,
    pub(crate) bulk_busy: bool,
    /// Waifus a restart stopped, offered for resuming (`stranded.rs`).
    pub(crate) stranded: Vec<Member>,
    /// The stopped terminals last looked at, so records are read only when they change.
    pub(crate) stranded_seen: Vec<String>,
    /// Sessions the user said "Not now" to, until the app quits.
    pub(crate) stranded_declined: HashSet<String>,
    /// The offer asks whether to dismiss them instead.
    pub(crate) stranded_dismissing: bool,
    /// Sessions a Rest found with no conversation to resume: the offer hands them off at the Inn instead.
    pub(crate) stranded_no_conversation: HashSet<String>,
    pub(crate) bulk_clear: bool,
    /// The field's members as of this frame (the Hub's), for the panels.
    pub hub_members: Vec<Member>,
    /// The observer helper's last answer: quests with attempts, workspaces, children and vitals.
    pub snapshot: Option<ObserveSnapshot>,
    pub observe_error: Option<String>,
    /// Helper actions under way, by key (`add:<worktree>`, `dismiss:<session>`, `quest:<id>`, …).
    pub busy: HashSet<String>,
    /// Their outcomes, by the same keys (and `dismiss` for the party's shared notice).
    pub notices: HashMap<String, String>,
    /// The local terminals whose waifu is locked (`companion.locked`): nothing here offers to dismiss them.
    pub locked: std::collections::BTreeSet<String>,
    pub party_collapsed: HashSet<String>,
    /// The project the Party shows, chosen in its rail; empty for all.
    pub(crate) party_project: String,
    /// The Party shows only locked waifus, only those in Ubermode, or (both on) only those that are both.
    pub(crate) party_locked: bool,
    pub(crate) party_uber: bool,
    pub bestiary: bestiary::BestiaryState,
    pub bestiary_progress: bestiary::ProgressCache,
    pub waifudex: waifudex::Collection,
    pub waifudex_dispatch: Option<Entity<waifudex::dispatch::DispatchPicker>>,
    pub waifudex_preview: Option<Entity<waifudex::CharacterPreview>>,
    /// Each quest window's "Assign to" choice (a character id; absent = random) and which picker is open.
    pub quest_assignee: HashMap<String, Entity<SelectState<Vec<CharacterChoice>>>>,
    /// Quests whose text is being edited, by id: each window keeps its own form.
    pub quest_edit: HashMap<String, QuestEdit>,
    /// Quests saved here, by id, as the helper returned them: kept over an older observer answer that was
    /// already on its way when the save landed.
    pub saved_quests: HashMap<String, serde_json::Value>,
    /// The quests as last read, who is on one, and the completions the Hub has yet to be handed.
    pub(crate) quest_watch: quest_watch::QuestWatch,
    pub worktree_edit: Option<WorktreeEdit>,
    /// Each project's clearings as last reviewed by the CLI (pull requests, CI, what may be cleaned up).
    pub(crate) clearings: std::rc::Rc<HashMap<String, companion_state::clearings::Report>>,
    /// The projects whose clearings are being read now.
    pub(crate) clearings_reading: std::collections::HashSet<String>,
    /// The self-test gave the clearings: nothing is read.
    pub(crate) clearings_fixed: bool,
    /// The cleanup window, while it is open.
    pub(crate) cleanup: Option<clearings::Cleanup>,
    /// Routine runs given while the app runs, by routine and local day: never twice, even if the record of one
    /// could not be written.
    pub(crate) routines_given: std::collections::HashSet<(String, i64)>,
    /// Where a rename's one-line editor stands (page pixels); the rename has no window.
    pub rename_at: Option<(f64, f64)>,
    /// Toasts (title, message; no title shows the message alone) for actions that finished in the
    /// background; posted at the next render, which has the window they need.
    pub toasts: Vec<(String, String)>,
    /// Toasts that answer what the user just did ("Nobody is waiting"): shown, not kept with the notifications.
    pub hints: Vec<(String, String)>,
    /// Every notification shown in the last eight hours, and whether its list is open.
    pub(crate) notifications: companion_state::notification_log::Log,
    pub(crate) bell_open: bool,
    /// Toasts that stay until they are closed: what went wrong while nobody was watching.
    pub sticky_toasts: Vec<(String, String)>,
    /// The worktrees being removed in the background, by folder, with the name each is told by.
    pub(crate) removing: HashMap<String, String>,
    /// Requests answered from the Dispatch Hall, by request id, and the answer given: shown until the hook takes it.
    pub(crate) dispatch_answers: HashMap<String, String>,
    pub worktree_text: Entity<TextareaState>,
    pub set_worktree_text: Option<String>,
    /// A sprite's context menu: the companion and where it opened (page coordinates).
    pub menu: Option<(Member, f64, f64)>,
    pub worktree_menu: Option<(String, f64, f64)>,
    /// The settings of a debug island (by id), opened from its name on the field, and where.
    pub debug_menu: Option<(u32, f64, f64)>,
    worktree_popup_focus: gpui::FocusHandle,
    /// The page under the tab bar, measured at prepaint: origin and size in window pixels.
    page_box: Rc<std::cell::Cell<(f64, f64, f64, f64)>>,
    /// Settings → Projects: the folder to start a companion in, the agent for it, and a pending removal.
    /// The tabs across the top: the Hub, then companions opened in their own tab.
    pub tabs: Vec<Tab>,
    /// How many tabs after the Hub are pinned. They stand first, are drawn small, and are not closed by accident.
    pub(crate) pinned_tabs: usize,
    pub terminal_launch_pending: bool,
    pub active_tab: usize,
    pub project_text: Entity<TextareaState>,
    pub project_agent: Entity<SelectState<Vec<AgentChoice>>>,
    /// Start the first companion on the main checkout rather than in a new worktree.
    pub project_main: bool,
    pub remove_project_confirm: Option<String>,
    pub set_project_text: Option<String>,
}

impl Main {
    /// Takes an event about a debug island's waifu or clearing, which has no session, terminal
    /// or folder behind it: nothing is opened, launched, renamed or deleted for it. Its ☢ removes
    /// the island. False for every other event.
    fn debug_event(&mut self, ev: &HubEvent, cx: &mut Context<Self>) -> bool {
        let path = match ev {
            HubEvent::Open(m) | HubEvent::Menu(m, _) | HubEvent::Nuke(m) | HubEvent::Rename(m) => &m.project,
            HubEvent::Worktree(path, _) => path,
            HubEvent::Add { worktree, .. } => worktree,
            HubEvent::ProjectAdd { project, .. } => project,
            _ => return false,
        };
        if !crate::hub::debug_islands::is_debug(path) {
            return false;
        }
        // An island removed a moment ago may still send an event: it is taken all the same.
        let id = self.hub.read(cx).debug_island_of(path);
        match (ev, id) {
            (HubEvent::Nuke(_), Some(id)) => {
                self.hub.update(cx, |hub, cx| hub.remove_debug_island(id, cx));
                self.toasts
                    .push(("Debug island removed".into(), format!("Debug island {id} is gone. Nothing was saved or deleted on disk.")));
            }
            (HubEvent::Open(_) | HubEvent::Menu(..), _) => {
                self.toasts.push(("Debug island".into(), "This waifu is a simulation: there is no session to open.".into()));
            }
            (HubEvent::Add { .. } | HubEvent::ProjectAdd { .. } | HubEvent::Rename(_), _) => {
                self.toasts.push(("Debug island".into(), "Nothing can be launched or renamed on a debug island.".into()));
            }
            _ => {}
        }
        cx.notify();
        true
    }
    fn new(core: Entity<Core>, roster: Arc<Roster>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let hub = cx.new(|cx| HubView::new(core.clone(), roster.clone(), cx));
        cx.observe(&core, |this, _, cx| {
            this.farewell_departed(cx);
            this.sync_locks(cx);
            this.find_stranded(cx);
        })
        .detach();
        // A hidden field still reads the files once a second; when its members change, the tab chips must
        // follow, and they are drawn by this view.
        cx.observe(&hub, |this, _, cx| {
            if this.active_tab != 0 || this.hub_members.as_slice() != this.hub.read(cx).members() {
                cx.notify();
            }
        })
        .detach();
        cx.subscribe_in(&hub, window, |this, _, ev: &HubEvent, window, cx| match ev {
            _ if this.debug_event(ev, cx) => {}
            HubEvent::Picked => {
                this.bulk_confirm = None;
                cx.notify();
            }
            HubEvent::DebugIsland(project, at) => {
                let (ox, oy, _, _) = this.page_box.get();
                this.menu = None;
                this.worktree_menu = None;
                this.debug_menu = this.hub.read(cx).debug_island_of(project).map(|id| (id, f64::from(at.x) - ox, f64::from(at.y) - oy));
                if this.debug_menu.is_some() {
                    window.focus(&this.worktree_popup_focus, cx);
                }
                cx.notify();
            }
            HubEvent::Hearth(companion_hub::hearth::Target::Waymarker) => this.return_to_hearth(cx),
            HubEvent::Hearth(target) => match PanelKind::from_hearth(*target) {
                Some(kind) => this.toggle_panel(kind, cx),
                None => this.open_archive(window, cx),
            },
            HubEvent::HearthToolbarFocus => {
                window.focus(if this.settings.menu_collapsed { &this.menu_dock.focus } else { &this.hearth_home_focus }, cx)
            }
            HubEvent::Open(m) => this.open_member(m.clone(), window, cx),
            HubEvent::Worktree(path, at) => {
                let (ox, oy, _, _) = this.page_box.get();
                this.menu = None;
                this.debug_menu = None;
                this.worktree_menu = Some((path.clone(), f64::from(at.x) - ox, f64::from(at.y) - oy));
                window.focus(&this.worktree_popup_focus, cx);
                cx.notify();
            }
            HubEvent::Menu(m, at) => {
                this.worktree_menu = None;
                this.debug_menu = None;
                let (ox, oy, _, _) = this.page_box.get();
                this.menu = Some((m.clone(), f64::from(at.x) - ox, f64::from(at.y) - oy));
                cx.notify();
            }
            HubEvent::Add { worktree, terminal } => this.add_companion(worktree, terminal, false, cx),
            HubEvent::ProjectAdd { project, terminal, spawn } => this.project_add(project, terminal, spawn, false, cx),
            // The main checkout cannot be deleted; its ☢ removes the project from the Hub instead.
            HubEvent::Nuke(m) => {
                this.edit_worktree(m, if m.worktree == m.project { WorktreeMode::RemoveProject } else { WorktreeMode::Delete }, cx)
            }
            HubEvent::HoverWorkspace { project, path, hovered } => {
                this.hub.update(cx, |hub, cx| {
                    let target = (project.clone(), path.clone());
                    if *hovered {
                        hub.hovered_workspace = Some(target);
                    } else if hub.hovered_workspace.as_ref() == Some(&target) {
                        hub.hovered_workspace = None;
                    }
                    cx.notify();
                });
            }
            HubEvent::CancelRename => this.close_worktree_editor(cx),
            HubEvent::Cleanup(project) => this.open_cleanup(project, cx),
            HubEvent::Rename(m) => {
                this.edit_worktree(m, WorktreeMode::Rename, cx);
                this.rename_at = None;
            }
        })
        .detach();
        let app_home = waifu_home();
        let (settings, settings_error) = match read_settings(&app_home) {
            Ok(s) => (s, None),
            Err(e) => (AppSettings::default(), Some(e)),
        };
        hub.update(cx, |h, _| h.set_settings(settings.clone()));
        // Field state is made here, never in render (the kit refuses).
        let bulk_text = Main::bulk_input(window, cx);
        let broadcast_text = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(3, 6)
                .placeholder("A message for every waifu · ⏎ sends, ⇧⏎ for a new line")
                .submit_on_enter(true)
        });
        cx.subscribe(&broadcast_text, |this, _, ev: &gpui_component::input::InputEvent, cx| {
            if let gpui_component::input::InputEvent::PressEnter { shift: false, secondary: false } = ev {
                this.send_broadcast(cx);
            }
        })
        .detach();
        let worktree_text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 1).placeholder("Display name").submit_on_enter(true));
        cx.subscribe(&worktree_text, |this, _, ev: &gpui_component::input::InputEvent, cx| {
            if let gpui_component::input::InputEvent::PressEnter { shift: false, secondary: false } = ev {
                this.save_worktree_name(cx);
            }
        })
        .detach();
        let project_text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 2).placeholder("/path/to/project"));
        let project_agent = cx.new(|cx| SelectState::new(AgentChoice::ALL.to_vec(), Some(IndexPath::new(0)), window, cx));
        let inventory = cx.new(|cx| inventory::InventoryView::new(app_home.clone(), window, cx));
        cx.subscribe(&inventory, |this, _, ev: &inventory::InventoryBroadcast, cx| this.broadcast_key_items(ev.0, cx)).detach();
        Self::keep_notifications_tidy(cx);
        let notifications = companion_state::notification_log::Log::read(
            &app_home,
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64),
        );
        let machine = cx.new(|cx| {
            machine::MachineView::new(crate::ui::repo(), app_home.clone(), roster.clone(), StateDir::discover(), core.clone(), cx)
        });
        machine.update(cx, |m, cx| m.set_settings(&settings, cx));
        // Away and back: what happened meanwhile.
        cx.observe_window_activation(
            window,
            |this: &mut Main, window, cx| {
                if window.is_window_active() { this.came_back(window, cx) } else { this.went_away(cx) }
            },
        )
        .detach();
        // Away with the app in front (from the desk, the Mac asleep or locked): no input for that long counts
        // too, from when the input stopped; the first input after it is coming back.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(std::time::Duration::from_secs(10)).await;
                let idle = crate::away::idle_seconds();
                let Ok(()) = this.update_in(cx, |m, window, cx| {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                    if idle * 1000. >= companion_hub::away::AWAY_MS as f64 {
                        m.went_away_at(now.saturating_sub((idle * 1000.) as u64), cx);
                    } else if idle < 15. && window.is_window_active() && m.unfocused_since.is_some() {
                        m.came_back(window, cx);
                    }
                }) else {
                    break;
                };
            }
        })
        .detach();
        // A quest's card shows what it spent: drawn again when that changed.
        cx.subscribe(&machine, |_, _, _: &machine::Recorded, cx| cx.notify()).detach();
        cx.subscribe_in(&machine, window, |this, _, ev: &machine::Open, w, cx| {
            if let Some(m) = this.hub_members.iter().find(|m| m.terminal == ev.0).cloned() {
                this.open_member(m, w, cx);
            }
        })
        .detach();
        let memories = cx.new(|cx| memories::MemoryView::new(app_home.clone(), crate::ui::repo(), roster.clone(), window, cx));
        cx.subscribe_in(&memories, window, |this, _, ev: &memories::Promote, w, cx| {
            this.active_tab = 0;
            if !this.panel_open(PanelKind::KeyItems) {
                this.toggle_panel(PanelKind::KeyItems, cx);
            }
            this.raise("panel-key-items");
            this.inventory.update(cx, |v, cx| v.memory_draft(&ev.0, w, cx));
        })
        .detach();
        cx.subscribe_in(&memories, window, |this, _, ev: &memories::OpenSource, w, cx| {
            if this.hub.read(cx).member_by_terminal(&ev.0.terminal).is_some_and(|m| m.spawn == ev.0.spawn) {
                this.open_terminal(&ev.0.terminal, w, cx);
            } else {
                this.open_archive(w, cx);
                let shown = this.archive_view().is_some_and(|view| view.update(cx, |v, cx| v.show_spawn(ev.0.spawn.clone(), cx)));
                if !shown {
                    this.toasts
                        .push(("Memory source".into(), "This session is no longer running and its transcript is unavailable.".into()));
                    cx.notify();
                }
            }
        })
        .detach();
        let skin = rpg::RpgUi::shared();
        let journal = cx.new(|cx| journal::JournalView::new(ui::repo(), roster.clone(), skin.for_view(), window, cx));
        cx.subscribe_in(&journal, window, |this, _, ev, window, cx| match ev {
            journal::JournalEvent::Open(id) => this.open_quest(id, window, cx),
            journal::JournalEvent::Close => this.close("panel-quests", cx),
        })
        .detach();
        let hall = cx.new(|cx| hall::HallView::new(ui::repo(), roster.clone(), skin.for_view(), window, cx));
        cx.subscribe_in(&hall, window, |this, _, ev, window, cx| match ev {
            hall::HallEvent::Close => this.close("panel-leaderboard", cx),
            hall::HallEvent::Quest(id) => this.open_quest(id, window, cx),
            hall::HallEvent::Chat(terminal) => this.open_terminal(terminal, window, cx),
            hall::HallEvent::Locate(terminal) => {
                this.close("panel-leaderboard", cx);
                this.jump_to_member(terminal, window, cx);
            }
        })
        .detach();
        // The permission hooks ask in the app while it runs, for every session: its heartbeat says so.
        if HEARTBEAT.load(std::sync::atomic::Ordering::Relaxed) {
            let (beat, background) = (StateDir::discover(), cx.background_executor().clone());
            background
                .clone()
                .spawn(async move {
                    loop {
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
                        let _ = beat.write_app_heartbeat(now);
                        background.timer(Duration::from_secs(2)).await;
                    }
                })
                .detach();
        }
        let mut menus = HashMap::new();
        for page in menus::Page::ALL {
            let view = cx.new(|cx| menus::MenuView::new(page, skin.for_view(), roster.clone(), window, cx));
            cx.subscribe_in(&view, window, move |this, _, action, window, cx| this.menu_action(page, action, window, cx)).detach();
            menus.insert(page, view);
        }
        let mut main = Main {
            telegram: telegram::Bridge::default(),
            signal: telegram::Bridge::default(),
            view_session: view_session::ViewSession::new(app_home.clone()),
            bar_rpg: skin.for_view(),
            bar_hidden: false,
            chrome: chrome::Chrome::new(cx),
            rpg: skin,
            menus,
            menu_restore_focus: None,
            journal,
            journal_restore_focus: false,
            hall,
            hall_restore_focus: false,
            quest_focus: HashMap::new(),
            quest_restore_focus: None,
            palette: None,
            palette_focus: None,
            jumped_to: None,
            unfocused_since: None,
            costs_when_left: HashMap::new(),
            away: None,
            away_focus: cx.focus_handle(),
            away_return: None,
            queued_chats: vec![],
            queues_restored: false,
            inn: None,
            hall_chat: None,
            board_quest: None,
            chat_beside: None,
            child_chat: None,
            arriving: None,
            lineage_links: cx.new(|_| lineage_links::LineageLinks::new()),
            lineage_scroll: gpui::ScrollHandle::new(),
            panel_nav: Default::default(),
            building_nav: None,
            panel_entering: Default::default(),
            inventory,
            machine,
            memories,
            core,
            roster,
            repo: ui::repo(),
            state: StateDir::discover(),
            app_home,
            hub,
            hearth_home_focus: cx.focus_handle(),
            menu_dock: menu_dock::MenuDock::new(settings.menu_collapsed, cx),
            wins: vec![],
            drag: None,
            z: 0,
            viewport: (1180.0, 860.0),
            settings,
            board: None,
            board_error: None,
            board_poll: poll::Poll::dropping(),
            observe_poll: poll::Poll::queueing(),
            inbox: inbox::Inbox::default(),
            awake: awake::Awake::default(),
            settings_error,
            quest_collapsed: HashSet::new(),
            broadcast_text,
            bulk_text,
            bulk_confirm: None,
            bulk_busy: false,
            stranded: vec![],
            stranded_seen: Default::default(),
            stranded_declined: HashSet::new(),
            stranded_dismissing: false,
            stranded_no_conversation: HashSet::new(),
            bulk_clear: false,
            broadcast_everyone: false,
            broadcast_show: false,
            broadcast_busy: false,
            broadcast_report: None,
            clear_broadcast_text: false,
            hub_members: vec![],
            snapshot: None,
            observe_error: None,
            busy: HashSet::new(),
            notices: HashMap::new(),
            locked: Default::default(),
            party_collapsed: HashSet::new(),
            party_project: String::new(),
            party_locked: false,
            party_uber: false,
            bestiary: Default::default(),
            bestiary_progress: Default::default(),
            waifudex: Default::default(),
            waifudex_dispatch: None,
            waifudex_preview: None,
            quest_assignee: HashMap::new(),
            quest_edit: HashMap::new(),
            saved_quests: HashMap::new(),
            quest_watch: Default::default(),
            worktree_edit: None,
            clearings: Default::default(),
            clearings_reading: Default::default(),
            clearings_fixed: false,
            cleanup: None,
            routines_given: Default::default(),
            rename_at: None,
            toasts: vec![],
            hints: vec![],
            notifications,
            bell_open: false,
            sticky_toasts: vec![],
            removing: HashMap::new(),
            dispatch_answers: HashMap::new(),
            worktree_text,
            set_worktree_text: None,
            menu: None,
            worktree_menu: None,
            debug_menu: None,
            worktree_popup_focus: cx.focus_handle(),
            page_box: Rc::new(std::cell::Cell::new((0.0, 0.0, 0.0, 0.0))),
            tabs: vec![Tab::Hub],
            pinned_tabs: 0,
            terminal_launch_pending: false,
            active_tab: 0,
            project_text,
            project_agent,
            project_main: false,
            remove_project_confirm: None,
            set_project_text: None,
        };
        main.init_toolbar_focus(window, cx);
        main.start_view_session(window, cx);
        main.refresh_board(true, cx);
        main.refresh_observe(true, cx);
        main.watch_clearings(cx);
        main.watch_routines(window, cx);
        main.watch_mobile(companion_state::telegram::Channel::Telegram, window, cx);
        main.watch_mobile(companion_state::telegram::Channel::Signal, window, cx);
        main
    }

    /// The quest board, re-read every few seconds on a background thread:
    /// the file may be locked by a helper for seconds, and the UI must not wait for it.
    /// The board's preferences seed the folded sections once.
    pub(crate) fn refresh_board(&mut self, force: bool, cx: &mut Context<Self>) {
        // The board is read at the brisk pace whatever happens. A forced read (at launch, or when
        // a panel opens) asked for during a read is served by the read under way.
        if !self.board_poll.start(Instant::now(), force, || true) {
            return;
        }
        let state = self.state.clone();
        let task = cx.background_executor().spawn(async move { state.read_board() });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                m.board_poll.finished();
                match result {
                    Ok(b) => {
                        if m.board.is_none() {
                            m.quest_collapsed = b.preferences.iter().filter(|(_, v)| **v).map(|(k, _)| k.clone()).collect();
                        }
                        m.board = Some(b);
                        m.board_error = None;
                        m.rebuild_quests();
                    }
                    Err(e) => m.board_error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The observer helper (`companion-observe`): every 5 s while anyone works, is blocked or a quest
    /// is starting or active, else every 20 s. Its answer carries what the board file alone cannot: each quest's attempt
    /// and whether its session is live, the workspaces' names and branches, the subagents and vitals.
    pub(crate) fn refresh_observe(&mut self, force: bool, cx: &mut Context<Self>) {
        let lively = || {
            self.hub_members.iter().any(|m| matches!(m.state.as_deref(), Some("working" | "blocked")))
                || self.quest_watch.quests().iter().any(|q| q.state == "starting" || q.state == "active")
        };
        // An action's re-observe must not be lost to a poll already running: it is queued.
        if !self.observe_poll.start(Instant::now(), force, lively) {
            return;
        }
        if self.wins.iter().any(|w| matches!(w.content, Content::Panel(PanelKind::KeyItems))) {
            let projects = self.hub_members.iter().map(|m| m.project.clone()).chain(self.settings.biomes.keys().cloned()).collect();
            self.inventory.update(cx, |v, cx| v.set_projects(projects, cx));
        }
        let app_home = self.app_home.clone();
        let task = cx.background_executor().spawn(async move { helpers::observe(&app_home) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                let again = m.observe_poll.finished();
                match result {
                    Ok(s) => {
                        if m.snapshot.is_none()
                            && m.board.is_none()
                            && let Some(q) = &s.quests
                        {
                            m.quest_collapsed = q.preferences.iter().filter(|(_, v)| **v).map(|(k, _)| k.clone()).collect();
                        }
                        m.snapshot = Some(s);
                        m.sync_chat_vitals(cx);
                        m.observe_error = None;
                        m.reapply_saved_quests();
                        m.rebuild_quests();
                    }
                    Err(e) => m.observe_error = Some(e),
                }
                if again {
                    m.refresh_observe(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The chat for a terminal, wherever it lives: a floating window or a tab.
    pub(crate) fn chat(&self, terminal: &str) -> Option<Entity<ChatView>> {
        self.wins
            .iter()
            .find_map(|w| match &w.content {
                Content::Chat { member, view } if member.terminal == terminal => Some(view.clone()),
                _ => None,
            })
            .or_else(|| {
                self.tabs.iter().find_map(|t| match t {
                    Tab::Chat { member, view, .. } if member.terminal == terminal => Some(view.clone()),
                    _ => None,
                })
            })
            .or_else(|| self.hall_chat.as_ref().filter(|(m, _)| m.terminal == terminal).map(|(_, view)| view.clone()))
            .or_else(|| self.child_chat.as_ref().filter(|(_, m, _)| m.terminal == terminal).map(|(_, _, view)| view.clone()))
    }

    /// Reuse the shared observer instead of spawning a quota poll for every chat.
    pub(crate) fn sync_chat_vitals(&self, cx: &mut Context<Self>) {
        let windows = self.wins.iter().filter_map(|w| match &w.content {
            Content::Chat { member, view } => Some((member, view)),
            _ => None,
        });
        let tabs = self.tabs.iter().filter_map(|t| match t {
            Tab::Chat { member, view, .. } => Some((member, view)),
            _ => None,
        });
        for (member, view) in windows.chain(tabs) {
            let spawn = self.hub.read(cx).member_by_terminal(&member.terminal).unwrap_or(member).spawn.clone();
            let row = self
                .snapshot
                .as_ref()
                .and_then(|s| s.children.as_ref())
                .and_then(|rows| rows.iter().find(|r| r.terminal == member.terminal && r.spawn == spawn));
            view.update(cx, |v, cx| v.set_vitals(&spawn, row.and_then(|r| r.vitals.as_ref()), cx));
        }
    }
}

impl Main {}

/// The agent for a project's first companion (Settings → Projects).
#[derive(Clone)]
pub(crate) struct AgentChoice {
    pub id: &'static str,
    pub title: &'static str,
}

impl AgentChoice {
    pub const ALL: [AgentChoice; 4] = [
        AgentChoice { id: "claude", title: "Claude" },
        AgentChoice { id: "codex", title: "Codex" },
        AgentChoice { id: "opencode", title: "OpenCode" },
        AgentChoice { id: "antigravity", title: "Antigravity" },
    ];
}

impl SelectItem for AgentChoice {
    type Value = &'static str;
    fn value(&self) -> &&'static str {
        &self.id
    }
    fn title(&self) -> SharedString {
        self.title.into()
    }
}

/// An open or failed quest's text being amended in its window (`waifu quest edit`).
#[derive(Clone)]
pub(crate) struct QuestEdit {
    pub id: String,
    /// The revision the edit is made against: a change in between is refused, not overwritten.
    pub revision: u64,
    /// A save was refused because the quest changed meanwhile; the next Save replaces that version, knowingly.
    pub conflict: bool,
    /// After a refusal: the revision now on the board, read from it directly. "Save anyway" replaces exactly
    /// that version; a newer one refuses again.
    pub against: Option<u64>,
    /// The text the form opened with: whether the user changed anything is judged against it.
    pub original: [String; 3],
    pub title: Entity<TextareaState>,
    pub summary: Entity<TextareaState>,
    pub details: Entity<TextareaState>,
}

/// A companion to assign a quest to (or "random").
#[derive(Clone)]
pub(crate) struct CharacterChoice {
    pub id: String,
    pub title: String,
}

impl SelectItem for CharacterChoice {
    type Value = String;
    fn value(&self) -> &String {
        &self.id
    }
    fn title(&self) -> SharedString {
        self.title.clone().into()
    }
}

/// Adds the waifus of the user's built packs (companion_state::packs) to `roster`, and tells the drawing
/// where their art is. A pack that cannot be read is left out; a waifu without walking frames too.
fn load_packs(roster: &mut Roster) {
    let mut assets = std::collections::HashMap::new();
    let mut bounds = companion_hub::scene::WalkBounds::new();
    for build in companion_state::packs::pack_builds(&companion_state::waifu_home()) {
        let Some(mut pack) = std::fs::read_to_string(build.join("roster.json")).ok().and_then(|j| Roster::parse(&j).ok()) else {
            continue;
        };
        let walks: companion_hub::scene::WalkBounds =
            std::fs::read_to_string(build.join("walk-bounds.json")).ok().and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default();
        pack.characters.retain(|id, _| companion_state::packs::valid_id(id) && walks.contains_key(id));
        for id in roster.absorb(pack) {
            bounds.insert(id.clone(), walks[&id].clone());
            assets.insert(id, build.clone());
        }
    }
    ui::register_pack_assets(assets);
    companion_hub::scene::register_pack_bounds(bounds);
}

fn main() {
    let args = args();
    let roster_json = std::fs::read_to_string(ui::repo().join("app/assets/roster.json")).expect("app/assets/roster.json");
    let mut roster = Roster::parse(&roster_json).expect("roster.json");
    load_packs(&mut roster);
    let roster = Arc::new(roster);
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        theme(cx);
        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.bind_keys([
            gpui::KeyBinding::new("cmd-q", Quit, None),
            gpui::KeyBinding::new("up", ChatHistoryUp, Some("Input")),
            gpui::KeyBinding::new("down", ChatHistoryDown, Some("Input")),
            gpui::KeyBinding::new("alt-up", ChatRecallUp, Some("Input")),
            gpui::KeyBinding::new("alt-down", ChatRecallDown, Some("Input")),
            gpui::KeyBinding::new("tab", ChatComplete, Some("Input")),
            gpui::KeyBinding::new("escape", ChatStop, Some("Input")),
            gpui::KeyBinding::new("cmd-v", ChatPaste, Some("Input")),
            gpui::KeyBinding::new("tab", HearthNext, Some("Hearth")),
            gpui::KeyBinding::new("shift-tab", HearthPrevious, Some("Hearth")),
            // A terminal keeps Tab for its program (completion), over the window's focus traversal.
            gpui::KeyBinding::new("tab", TerminalTab, Some("CompanionTerminal")),
            gpui::KeyBinding::new("shift-tab", TerminalBackTab, Some("CompanionTerminal")),
        ]);
        cx.set_menus([gpui::Menu::new("Waifu ADE").items([gpui::MenuItem::action("Quit Waifu ADE", Quit)])]);
        load_fonts(cx);
        let core = cx.new(Core::new);
        let (w, h) = if args.selftest {
            args.window_size.unwrap_or((1180.0, 860.0))
        } else {
            let native =
                companion_state::workspace_view::read(&waifu_home()).ok().flatten().map(|v| v.native_size).unwrap_or([1180., 860.]);
            let max = cx.primary_display().map(|d| d.visible_bounds().size);
            (
                native[0].min(max.map_or(16384., |s| f64::from(s.width))) as f32,
                native[1].min(max.map_or(16384., |s| f64::from(s.height))) as f32,
            )
        };
        let bounds = Bounds::centered(None, size(px(w), px(h)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(gpui::TitlebarOptions {
                        title: Some(if args.selftest { "Waifu ADE — isolated test preview" } else { "Waifu ADE" }.into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                |window, cx| {
                    let main = cx.new(|cx| Main::new(core, roster, window, cx));
                    cx.new(|cx| gpui_component::Root::new(gpui::AnyView::from(main), window, cx))
                },
            )
            .expect("open window");
        cx.activate(true);
        // ⌃⇥ / ⌃⇧⇥ and ⌘⇧[ / ⌘⇧] switch tabs, in every tab and field: neither pair means anything to a text
        // field or a shell. (⌥← / ⌥→ are left to them: they move by word.) A keystroke interceptor runs
        // before key bindings and element handlers; the key is consumed only when a switch happened.
        cx.intercept_keystrokes(move |ev, window, cx| {
            let (k, m) = (&ev.keystroke, &ev.keystroke.modifiers);
            if let Some(Some(root)) = window.root::<gpui_component::Root>()
                && let Ok(main) = root.read(cx).view().clone().downcast::<Main>()
            {
                let shortcut = k.key == "k" && !m.alt && !m.shift && (m.platform || (!cfg!(target_os = "macos") && m.control));
                let handled = main.update(cx, |main, cx| {
                    if m.platform && !m.alt && !m.control && !m.shift {
                        match k.key.as_str() {
                            "t" => {
                                main.launch_shell_tab(window, cx);
                                return true;
                            }
                            "w" => {
                                if main.active_tab != 0 {
                                    main.close_tab(main.active_tab, window, cx);
                                }
                                return true;
                            }
                            "j" => {
                                main.next_waiting(window, cx);
                                return true;
                            }
                            _ => {}
                        }
                    }
                    if shortcut {
                        main.toggle_palette(window, cx);
                        return true;
                    }
                    if !m.platform
                        && !m.control
                        && !m.alt
                        && let Some(p) = main.palette.clone()
                    {
                        return p.update(cx, |p, cx| p.key(&k.key, cx));
                    }
                    false
                });
                if handled {
                    cx.stop_propagation();
                    return;
                }
            }
            if k.key == "escape"
                && !m.platform
                && !m.control
                && !m.alt
                && let Some(Some(root)) = window.root::<gpui_component::Root>()
                && let Ok(main) = root.read(cx).view().clone().downcast::<Main>()
                && main.update(cx, |m, cx| {
                    // The "While you were away" card is over everything.
                    if m.away.is_some() {
                        m.close_away(window, cx);
                        return true;
                    }
                    // Waifus picked on the Hub: Escape lets them go (a question about them first), when no window over
                    // the field could want it (a chat stops its turn with Escape); Clear does it always.
                    if m.active_tab == 0 && m.wins.iter().all(|w| w.folded) && !m.hub.read(cx).picked_members().is_empty() {
                        if m.bulk_confirm.take().is_none() {
                            m.hub.update(cx, |h, cx| h.clear_picks(cx));
                        }
                        cx.notify();
                        return true;
                    }
                    // A debug island's settings are over everything on the Hub: Escape closes them first.
                    if m.debug_menu.take().is_some() {
                        cx.notify();
                        return true;
                    }
                    if m.active_tab == 0
                        && m.wins.iter().max_by_key(|w| w.z).is_some_and(|w| {
                            matches!(w.content, Content::Panel(PanelKind::KeyItems | PanelKind::Inn | PanelKind::Memories))
                        })
                    {
                        if m.wins.iter().max_by_key(|w| w.z).is_some_and(|w| matches!(w.content, Content::Panel(PanelKind::Memories))) {
                            if !m.memories.update(cx, |v, cx| v.escape(cx)) {
                                m.toggle_panel(PanelKind::Memories, cx);
                                window.focus(&m.hearth_home_focus, cx);
                            }
                            return true;
                        }
                        let kind = if m.wins.iter().max_by_key(|w| w.z).is_some_and(|w| matches!(w.content, Content::Panel(PanelKind::Inn)))
                        {
                            PanelKind::Inn
                        } else {
                            PanelKind::KeyItems
                        };
                        if kind == PanelKind::KeyItems && m.inventory.update(cx, |v, cx| v.escape(cx)) {
                            return true;
                        }
                        m.toggle_panel(kind, cx);
                        window.focus(&m.hearth_home_focus, cx);
                        true
                    } else {
                        false
                    }
                })
            {
                cx.stop_propagation();
                return;
            }
            let ctrl_tab = m.control && !m.platform && !m.alt;
            let cmd_brackets = m.platform && m.shift && !m.alt && !m.control;
            let delta = match k.key.as_str() {
                "tab" if ctrl_tab && m.shift => -1,
                "tab" if ctrl_tab => 1,
                "[" if cmd_brackets => -1,
                "]" if cmd_brackets => 1,
                _ => return,
            };
            if let Some(Some(root)) = window.root::<gpui_component::Root>()
                && let Ok(main) = root.read(cx).view().clone().downcast::<Main>()
                && main.update(cx, |m, cx| m.cycle_tab(delta, window, cx))
            {
                cx.stop_propagation();
            }
        })
        .detach();
        if let Some(t) = args.terminal.clone() {
            // The core's first snapshot may not be in yet: try until the companion is known (the self-test waits 2 s anyway).
            cx.spawn(async move |cx| {
                for _ in 0..50 {
                    cx.background_executor().timer(Duration::from_millis(100)).await;
                    let opened = window
                        .update(cx, |root, window, cx| {
                            let main = root.view().clone().downcast::<Main>().ok()?;
                            Some(main.update(cx, |m, cx| {
                                m.open_terminal(&t, window, cx);
                                m.chat(&t).is_some()
                            }))
                        })
                        .ok()
                        .flatten();
                    if opened.unwrap_or(true) {
                        break;
                    }
                }
            })
            .detach();
        }
        if args.selftest {
            selftest::run(window, args.clone(), cx);
        }
    });
}
