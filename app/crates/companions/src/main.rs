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
mod bestiary;
mod card_effects;
mod chat;
mod chrome;
mod core;
mod floating;
mod hall;
mod helpers;
mod hub;
mod inbox;
mod inn;
mod inventory;
mod journal;
mod memories;
mod menu_dock;
mod menus;
mod palette;
mod panels;
mod party_cards;
mod poll;
mod probe;
mod quest_watch;
mod rpg;
mod selftest;
mod tabs;
mod terminal;
mod toolbar;
mod ui;
mod view_session;
mod vitals;
mod waifudex;

use chat::ChatView;
use companion_chat::colors;
use companion_chat::extras::Roster;
use companion_hub::world::{Member, WindowBox, basename, clamp_window};
use companion_state::observe::ObserveSnapshot;
use companion_state::settings::{AppSettings, read_settings};
use companion_state::types::Board;
use companion_state::{StateDir, waifu_home};
use core::Core;
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, Context, DispatchPhase, Entity, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    SharedString, StyleRefinement, Window, WindowBounds, WindowOptions, div, img, px, size,
};
use gpui_component::IndexPath;
use gpui_component::WindowExt;
use gpui_component::input::TextareaState;
use gpui_component::notification::Notification;
use gpui_component::select::{SelectItem, SelectState};
use hub::{HubEvent, HubView};
use panels::{BroadcastReport, PanelKind};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tabs::{TAB_H, Tab};
use ui::{hex, parse_hex};

// The chat's keys, bound on the text field's own "Input" context after the kit's bindings so they win;
// a handler with nothing to do propagates to the field's binding (see chat.rs).
gpui::actions!(
    companions,
    [ChatHistoryUp, ChatHistoryDown, ChatRecallUp, ChatRecallDown, ChatComplete, ChatStop, ChatPaste, HearthNext, HearthPrevious]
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
pub fn open_link(url: &str, cx: &mut App) {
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

#[derive(Default, Clone)]
struct Args {
    terminal: Option<String>,
    selftest: bool,
    type_text: Option<String>,
    send: bool,
    answer: Option<String>,
    shot: Option<String>,
    /// Native rendering proof frames (selftest only): PNGs at 10 Hz, 3–6 seconds.
    record_lighting: Option<String>,
    record_world: Option<String>,
    lighting_scene: bool,
    exit_after: Option<f32>,
    /// End the self-test once the Hub's debug line has all of these `key=value` words and keeps
    /// them, having lacked one before, and `exit_when_after` seconds have passed; `exit_after` is
    /// then the time allowed for that.
    exit_when: Vec<String>,
    exit_when_after: f32,
    open_terminal: bool,
    term_type: Option<String>,
    /// `--chat-scroll-top`: at 5 s the chat scrolls to its oldest lines ("Jump to bottom" shows).
    chat_scroll_top: bool,
    /// `--jump-to`: at 6 s the `--terminal` chat's "Locate" centres the Hub on its companion.
    jump_to: bool,
    /// `--uber-demo`: Ubermode on for the `--terminal` companion at 4 s, off again at 8 s.
    uber_demo: bool,
    uber_toggle_at: Vec<f32>,
    /// `--notice-jump S`: at S seconds "Locate" on the newest notice.
    notice_jump: Option<f32>,
    mail_demo: bool,
    panel: Option<String>,
    /// A quest id, or `first`: its window opens once quests are known.
    quest: Option<String>,
    menu_demo: bool,
    /// The panel opened by `--panel` takes the whole view (to see its lower parts in a screenshot).
    panel_tall: bool,
    /// `--tab chat|terminal`: the `--terminal` companion opens in a tab, in that mode.
    tab: Option<String>,
    /// With `--quest`: its window opens in edit mode.
    edit_quest: bool,
    /// With `--edit-quest`: Save at 4 s, and once more at 7 s if that one was refused (changed meanwhile).
    save_quest: bool,
    /// `--press KEYS`: keystrokes (gpui syntax, space-separated) dispatched at 2.5 s, after `--type`.
    press: Option<String>,
    /// A second input batch after async UI events have settled.
    press_later: Option<String>,
    click_at: Option<(f32, f32)>,
    click_later: Option<(f32, f32)>,
    click_final: Option<(f32, f32)>,
    click_tail: Option<(f32, f32)>,
    /// `--steps "3.1 click NAME; 3.9 press escape"`: clicks on marked elements (or `x,y`) and key
    /// presses, each at its own time. For what a check does to a named thing, where a pixel
    /// position would break with the next layout change.
    steps: Vec<(f32, probe::Step)>,
    /// Native pointer gesture for isolated UI smoke checks.
    drag_at: Option<[f32; 4]>,
    /// Aim pointer smoke gestures at the currently painted companion, not a stale coordinate.
    pointer_companion: Option<String>,
    scroll_at: Option<(f32, f32, f32)>,
    /// `--toast-demo`: the toast a finished worktree deletion shows, at 1 s.
    toast_demo: bool,
    /// `--reward-demo`: the first companion on the field delivers 3 coins and 2 skulls at 4 s, and wears
    /// the quest badge.
    reward_demo: bool,
    /// `--rename-demo`: the rename editor opens for the first local companion's worktree at 4 s.
    rename_demo: bool,
    /// `--nuke-demo T`: ☢'s window for terminal T's worktree at 4 s (only shown: nothing is deleted or dismissed).
    nuke_demo: Option<String>,
    /// `--select-demo`: at 6 s, a drag across the last two chat lines drawn, then ⌘C (copying prints).
    select_demo: bool,
    /// `--remove-demo`: the Remove project confirmation for the first local companion's project at 4 s
    /// (only shown; nothing is dismissed).
    remove_demo: bool,
    /// `--click-link`: at 6 s, a real mouse click (move, down, up) on the last chat link drawn.
    click_link: bool,
    /// `--zoom Z`: the Hub's camera zooms to Z around the view's centre at 1.5 s.
    zoom: Option<f64>,
    /// Self-test: focus the Hearth, optionally click a building through real input dispatch.
    hearth: bool,
    hearth_click: Option<String>,
    /// Self-test: left (default), right, control-left or control-right mouse input.
    hearth_button: Option<String>,
    /// Self-test: comma-separated target@spot pointer moves, without clicks.
    hearth_hover: Option<String>,
    /// Self-test: click the menu's moving arrow at these elapsed seconds.
    menu_toggle_at: Vec<f32>,
    /// Native render tests: centre a project, or exercise both camera pan axes/zoom.
    focus_project: Option<String>,
    pan_demo: Option<String>,
    window_size: Option<(f32, f32)>,
    /// `--archive-pick N`, `--archive-find TEXT`, `--archive-search TEXT`: in an Archive tab opened at
    /// 2 s, the N-th session listed (after the search inside the logs), with the text found in it.
    archive_pick: Option<usize>,
    archive_find: Option<String>,
    archive_search: Option<String>,
}

fn args() -> Args {
    let mut a = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(x) = it.next() {
        match x.as_str() {
            "--pointer-companion" => a.pointer_companion = it.next(),
            "--drag-at" => {
                if let Some(s) = it.next() {
                    let coords: Option<Vec<f32>> = s.split(',').map(|v| v.parse().ok()).collect();
                    a.drag_at = coords.and_then(|v| v.try_into().ok());
                }
            }
            "--steps" => match probe::parse_steps(&it.next().unwrap_or_default()) {
                Ok(steps) => a.steps = steps,
                Err(why) => {
                    eprintln!("--steps: {why}");
                    std::process::exit(2);
                }
            },
            "--click-later" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_later = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--click-tail" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_tail = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--click-final" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_final = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--click-at" => {
                if let Some(s) = it.next()
                    && let Some((x, y)) = s.split_once(',')
                {
                    a.click_at = x.parse().ok().zip(y.parse().ok());
                }
            }
            "--terminal" => a.terminal = it.next(),
            "--selftest" => {
                a.selftest = true;
                SELFTEST.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            "--restore-view" => {
                RESTORE_VIEW_TEST.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            "--hub" => {} // the Hub is always on screen; kept for the scenario scripts
            "--mail-demo" => a.mail_demo = true,
            "--panel" => a.panel = it.next(),
            "--quest" => a.quest = it.next(),
            "--menu-demo" => a.menu_demo = true,
            "--panel-tall" => a.panel_tall = true,
            "--tab" => a.tab = it.next(),
            "--edit-quest" => a.edit_quest = true,
            "--save-quest" => a.save_quest = true,
            "--scroll-at" => {
                a.scroll_at = it.next().and_then(|s| {
                    let v: Vec<f32> = s.split(',').filter_map(|s| s.parse().ok()).collect();
                    (v.len() == 3).then(|| (v[0], v[1], v[2]))
                })
            }
            "--press" => a.press = it.next(),
            "--press-later" => a.press_later = it.next(),
            "--toast-demo" => a.toast_demo = true,
            "--reward-demo" => a.reward_demo = true,
            "--rename-demo" => a.rename_demo = true,
            "--click-link" => a.click_link = true,
            "--remove-demo" => a.remove_demo = true,
            "--select-demo" => a.select_demo = true,
            "--nuke-demo" => a.nuke_demo = it.next(),
            "--zoom" => a.zoom = it.next().and_then(|s| s.parse().ok()),
            "--hearth" => a.hearth = true,
            "--archive-pick" => a.archive_pick = it.next().and_then(|s| s.parse().ok()),
            "--archive-find" => a.archive_find = it.next(),
            "--archive-search" => a.archive_search = it.next(),
            "--focus-project" => a.focus_project = it.next(),
            "--pan-demo" => a.pan_demo = it.next(),
            "--established" => ESTABLISHED.store(true, std::sync::atomic::Ordering::Relaxed),
            "--glide" => GLIDE.store(
                match it.next().as_deref() {
                    Some("pan") => 1,
                    Some("zoom") => 2,
                    _ => 0,
                },
                std::sync::atomic::Ordering::Relaxed,
            ),
            "--hearth-click" => {
                a.hearth = true;
                a.hearth_click = it.next();
            }
            "--hearth-button" => a.hearth_button = it.next(),
            "--hearth-hover" => {
                a.hearth = true;
                a.hearth_hover = it.next();
            }
            "--menu-toggle-at" => {
                a.menu_toggle_at = it.next().unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect();
            }
            "--window" => {
                a.window_size = it.next().and_then(|s| {
                    let (w, h) = s.split_once('x')?;
                    Some((w.parse::<f32>().ok()?.clamp(360.0, 4000.0), h.parse::<f32>().ok()?.clamp(360.0, 3000.0)))
                })
            }
            "--type" => a.type_text = it.next(),
            "--send" => a.send = true,
            "--answer" => a.answer = it.next(),
            "--open-terminal" => a.open_terminal = true,
            "--term-type" => a.term_type = it.next(),
            "--chat-scroll-top" => a.chat_scroll_top = true,
            "--jump-to" => a.jump_to = true,
            "--uber-demo" => a.uber_demo = true,
            "--uber-toggle-at" => a.uber_toggle_at = it.next().unwrap_or_default().split(',').filter_map(|s| s.parse().ok()).collect(),
            "--notice-jump" => a.notice_jump = it.next().and_then(|s| s.parse().ok()),
            "--shot" => a.shot = it.next(),
            "--record-lighting" => a.record_lighting = it.next(),
            "--record-world" => {
                a.record_world = it.next();
                SATELLITE_GUIDES.store(true, std::sync::atomic::Ordering::Relaxed);
            }
            "--lighting-scene" => a.lighting_scene = true,
            "--hearth-guides" => HEARTH_GUIDES.store(true, std::sync::atomic::Ordering::Relaxed),
            "--exit-after" => a.exit_after = it.next().and_then(|s| s.parse().ok()),
            "--exit-when" => {
                a.exit_when =
                    it.next().unwrap_or_default().split(',').map(str::trim).filter(|w| !w.is_empty()).map(str::to_owned).collect();
                if a.exit_when.is_empty() {
                    eprintln!("--exit-when needs words to wait for, as K=V,K=V");
                    std::process::exit(2);
                }
            }
            "--exit-when-after" => a.exit_when_after = it.next().and_then(|s| s.parse().ok()).unwrap_or(0.),
            "--particles" => PARTICLES.store(true, std::sync::atomic::Ordering::Relaxed),
            "--no-heartbeat" => HEARTBEAT.store(false, std::sync::atomic::Ordering::Relaxed),
            "-h" | "--help" => {
                println!("waifu-ade [--terminal T] [--selftest ...]");
                std::process::exit(0);
            }
            other => eprintln!("ignoring unknown argument {other}"),
        }
    }
    a
}

/// The kit's widgets (dropdowns, checkboxes) in the Hub's own palette: dark panels, gold accents.
fn theme(cx: &mut App) {
    use gpui_component::{Theme, ThemeMode};
    Theme::change(ThemeMode::Dark, None, cx);
    let c = |rgb: u32| -> gpui::Hsla { hex(rgb).into() };
    // A second update after the mode switch (which loads its own colours), through `update` so the
    // tokens and the base layer (scrollbars, resize handles) follow.
    Theme::update(cx, |t| {
        t.colors.background = c(PANEL);
        t.colors.foreground = c(TEXT);
        t.colors.border = c(EDGE);
        t.colors.input = c(EDGE);
        t.colors.ring = c(GOLD);
        t.colors.popover = c(PANEL);
        t.colors.popover_foreground = c(TEXT);
        t.colors.list = c(PANEL);
        t.colors.list_hover = c(0x353449);
        t.colors.list_active = c(0x353e48);
        t.colors.list_active_border = c(GOLD);
        t.colors.accent = c(0x353449);
        t.colors.accent_foreground = c(TEXT);
        t.colors.muted = c(0x29283e);
        t.colors.muted_foreground = c(DIM);
        t.colors.primary = c(GOLD);
        t.colors.primary_hover = c(0xe6cc8a);
        t.colors.primary_active = c(0xc9ac68);
        t.colors.primary_foreground = c(0x171b1b);
        t.colors.secondary = c(0x353449);
        t.colors.secondary_foreground = c(TEXT);
        t.colors.selection = c(0x354e50);
        t.colors.caret = c(TEXT);
        t.colors.scrollbar = c(PANEL);
        t.colors.scrollbar_thumb = c(EDGE);
        t.colors.scrollbar_thumb_hover = c(GOLD);
    });
}

/// The characters' box fonts (mod/companion/fonts), so the boxes look like the mod's.
fn load_fonts(cx: &mut App) {
    let dir = ui::repo().join("mod/companion/fonts");
    let fonts: Vec<Cow<'static, [u8]>> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "ttf" || x == "otf"))
        .filter_map(|e| std::fs::read(e.path()).ok())
        .map(Cow::Owned)
        .collect();
    if let Err(e) = cx.text_system().add_fonts(fonts) {
        eprintln!("fonts: {e}");
    }
}

/// What a floating window shows: a companion's chat, one of the Hub's panels, a quest, or the worktree editor.
#[allow(clippy::large_enum_variant)] // a handful of windows; the member is read on every frame, so it stays inline
pub(crate) enum Content {
    Chat { member: Member, view: Entity<ChatView> },
    Panel(PanelKind),
    Quest(String),
    Worktree,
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

/// party.js `worktreeEditor`: a rename, or a delete under review, for one worktree by one of its local companions.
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

/// A floating window over the Hub (the mod's `battleChats` and `battlePanels`).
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
    pub inn: Option<Entity<inn::InnView>>,
    pub inventory: Entity<inventory::InventoryView>,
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
    // Panel state (the mod keeps these on the owner view).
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
    /// The field's members as of this frame (the Hub's), for the panels.
    pub hub_members: Vec<Member>,
    /// The observer helper's last answer: quests with attempts, workspaces, children and vitals.
    pub snapshot: Option<ObserveSnapshot>,
    pub observe_error: Option<String>,
    /// Helper actions under way, by key (`add:<worktree>`, `dismiss:<session>`, `quest:<id>`, …).
    pub busy: HashSet<String>,
    /// Their outcomes, by the same keys (and `dismiss` for the party's shared notice).
    pub notices: HashMap<String, String>,
    pub party_collapsed: HashSet<String>,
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
    /// Where a rename's one-line editor stands (page pixels); the rename has no window.
    pub rename_at: Option<(f64, f64)>,
    /// Toasts (title, message; no title shows the message alone) for actions that finished in the
    /// background; posted at the next render, which has the window they need.
    pub toasts: Vec<(String, String)>,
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
            HubEvent::Add { worktree, terminal } => this.add_companion(worktree, terminal, cx),
            HubEvent::ProjectAdd { project, terminal, spawn } => this.project_add(project, terminal, spawn, cx),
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
        let mut menus = HashMap::new();
        for page in menus::Page::ALL {
            let view = cx.new(|cx| menus::MenuView::new(page, skin.for_view(), roster.clone(), window, cx));
            cx.subscribe_in(&view, window, move |this, _, action, window, cx| this.menu_action(page, action, window, cx)).detach();
            menus.insert(page, view);
        }
        let mut main = Main {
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
            inn: None,
            inventory,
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
            party_collapsed: HashSet::new(),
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
            rename_at: None,
            toasts: vec![],
            worktree_text,
            set_worktree_text: None,
            menu: None,
            worktree_menu: None,
            debug_menu: None,
            worktree_popup_focus: cx.focus_handle(),
            page_box: Rc::new(std::cell::Cell::new((0.0, 0.0, 0.0, 0.0))),
            tabs: vec![Tab::Hub],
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
        main
    }

    /// The quest board, re-read every few seconds (the observer's pace in the mod) on a background thread:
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

    /// The observer helper (`companion-observe`), at the mod's pace: every 5 s while anyone works, is blocked or a quest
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

    fn raise(&mut self, key: &str) {
        self.z += 1;
        if let Some(w) = self.wins.iter_mut().find(|w| w.key == key) {
            w.z = self.z;
        }
    }

    /// Opens or raises the member's chat (battlefield.js `openBattleChat`).
    pub(crate) fn open_member(&mut self, member: Member, window: &mut Window, cx: &mut Context<Self>) {
        // A chat already in a tab is shown there: one chat per terminal, wherever it lives.
        if let Some(i) = self.tab_of(&member.terminal) {
            if let Some(Tab::Chat { member: m, .. }) = self.tabs.get_mut(i) {
                *m = member;
            }
            self.activate_tab(i, window, cx);
            return;
        }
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
        let view = self.make_chat(&member, window, cx);
        self.push_chat_window(member, view, window, cx);
    }

    /// A chat as a new floating window at the next cascade step (the mod's five steps, then from the top again), focused.
    pub(crate) fn push_chat_window(&mut self, member: Member, view: Entity<ChatView>, window: &mut Window, cx: &mut Context<Self>) {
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

    /// `--terminal T`: one chat for a companion named on the command line, as the Hub knows it.
    fn open_terminal(&mut self, terminal: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(member) = self.hub.read(cx).member_by_terminal(terminal).cloned() else { return };
        self.open_member(member, window, cx);
    }

    /// The bottom bar's buttons open and close the panels (battlefield.js `togglePanel`).
    pub(crate) fn toggle_panel(&mut self, kind: PanelKind, cx: &mut Context<Self>) {
        if let Some(i) = self.wins.iter().position(|w| matches!(&w.content, Content::Panel(k) if *k == kind)) {
            self.wins.remove(i);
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
        self.z += 1;
        self.wins.push(FloatingWin { key: format!("panel-{}", kind.id()), content: Content::Panel(kind), bx, folded: false, z: self.z });
        cx.notify();
    }

    /// quest-board.js `openQuest`: the quest in its own window, one per quest.
    pub(crate) fn open_quest(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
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
        // Assign to: Random first, then the roster by name. One dropdown per quest window.
        let mut people: Vec<CharacterChoice> =
            self.roster.characters.iter().map(|(id, c)| CharacterChoice { id: id.clone(), title: c.name.clone() }).collect();
        people.sort_by(|a, b| a.title.cmp(&b.title));
        let mut choices = vec![CharacterChoice { id: "random".into(), title: "Random".into() }];
        choices.extend(people);
        let select = cx.new(|cx| SelectState::new(choices, Some(IndexPath::new(0)), window, cx));
        self.quest_assignee.insert(id.to_string(), select);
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

    /// The worktree editor's window (party.js draws it inside the Party HUD; here it floats like the rest).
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

    fn panel_open(&self, kind: PanelKind) -> bool {
        self.wins.iter().any(|w| matches!(&w.content, Content::Panel(k) if *k == kind))
    }

    /// Where a window whose kept box is `wanted` is drawn on the page now. `rpg`: not a chat.
    fn frame_of(&self, rpg: bool, wanted: WindowBox, folded: bool) -> floating::Frame {
        floating::frame(rpg, wanted, self.viewport, folded, floating::dock_clearance(self.menu_dock.visible_height()))
    }

    /// The pointer moved during a window move or resize.
    fn drag_to(&mut self, pos: gpui::Point<Pixels>, cx: &mut Context<Self>) {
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

    fn close(&mut self, key: &str, cx: &mut Context<Self>) {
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
    fn window(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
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
                        img(self.repo.join("mod/companion/icons/menu").join(kind.icon())).size(px(28.)).into_any_element()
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
                    Some(img(self.repo.join("mod/companion/icons/menu").join(PanelKind::Quests.icon())).size(px(28.)).into_any_element()),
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
                    Some(img(self.repo.join("mod/companion/icons/menu").join(PanelKind::Party.icon())).size(px(28.)).into_any_element()),
                    None,
                    Some(Body::Worktree),
                    None,
                )
            }
        };
        let window_label = title.clone();
        let (k_down, k_move, k_fold, k_close, k_resize) = (key.clone(), key.clone(), key.clone(), key.clone(), key.clone());
        let (start_move, start_resize) = (bx, bx);
        let button = |id: String, label: &'static str| {
            div()
                .id(SharedString::from(id))
                .px(px(9.))
                .py(px(4.))
                .text_size(px(13.))
                .border_1()
                .border_color(hex(EDGE))
                .bg(hex(PANEL))
                .text_color(hex(GOLD))
                .cursor_pointer()
                .hover(|d| d.bg(hex(0x303029)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(label)
        };
        let mut title_bar = div()
            .id(SharedString::from(format!("title-{key}")))
            .h(px(title_h))
            .flex_none()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(6.))
            .px(px(10.))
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
                    .text_size(px(if rpg_window { if bx.w < 500. { 20. } else { 26. } } else { 13. }))
                    .when(rpg_window, |d| d.font_family("Georgia"))
                    .text_color(plate)
                    .child(title),
            );
        if let Content::Chat { member, .. } = &self.wins[i].content {
            let (k_tab, terminal) = (key.clone(), member.terminal.clone());
            let live = self.hub.read(cx).member_by_terminal(&member.terminal).map(Member::key);
            if let Some(session) = live {
                let on = self.settings.uber.contains(&session);
                title_bar = title_bar.child(
                    button(format!("uber-{key}"), "⚡")
                        .text_color(hex(if on { UBER } else { DIM }))
                        .when(on, |d| d.border_color(hex(UBER)))
                        .tooltip(move |window, cx| {
                            gpui_component::tooltip::Tooltip::new(if on {
                                "Ubermode is on: this Mac stays awake"
                            } else {
                                "Ubermode: keep this Mac awake while this waifu is here"
                            })
                            .build(window, cx)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_uber(&session, cx))),
                );
            }
            title_bar = title_bar.child(
                button(format!("jump-{key}"), "Locate")
                    .tooltip(|window, cx| gpui_component::tooltip::Tooltip::new("Center the Hub on this waifu").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.jump_to_member(&terminal, window, cx))),
            );
            title_bar = title_bar.child(
                button(format!("tab-{key}"), "⧉")
                    .tooltip(|window, cx| gpui_component::tooltip::Tooltip::new("Open in a tab").build(window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| this.window_to_tab(&k_tab, window, cx))),
            );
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
                .child(button(format!("fold-{key}"), if folded { "+" } else { "−" }).on_click(cx.listener(move |this, _, _, cx| {
                    if let Some(w) = this.wins.iter_mut().find(|w| w.key == k_fold) {
                        w.folded = !w.folded;
                    }
                    cx.notify();
                })))
                .child(button(format!("close-{key}"), "×").on_click(cx.listener(move |this, _, _, cx| this.close(&k_close, cx))));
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
                    let (id, inner) = match kind {
                        Body::Panel(kind) => (format!("panel-body-{}", kind.id()), self.panel_body(kind, list_w, window, cx)),
                        Body::Quest(id) => (format!("quest-body-{id}"), self.quest_detail(&id, window, cx)),
                        Body::Worktree => ("worktree-body".to_string(), self.worktree_editor(window, cx)),
                    };
                    div()
                        .id(SharedString::from(id))
                        .size_full()
                        .min_w_0()
                        .min_h_0()
                        .when(!retained_panel, |d| d.overflow_y_scroll())
                        .when(retained_panel, |d| d.overflow_hidden())
                        .p(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .font_family("Helvetica Neue")
                        .text_size(px(13.))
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
                    .when(!rpg_window, |d| d.absolute().right(px(22.)).bottom(px(24.)).w(px(20.)))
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
                            .text_size(px(12.))
                            .text_color(hex(GOLD))
                            .child("◢"),
                    ),
            );
        }
        win.into_any_element()
    }

    fn toggle_menu(&mut self, cx: &mut Context<Self>) {
        self.settings.menu_collapsed = !self.settings.menu_collapsed;
        self.menu_dock.toggle(self.settings.menu_collapsed, true);
        self.apply_settings(cx);
    }

    fn return_to_hearth(&mut self, cx: &mut Context<Self>) {
        self.active_tab = 0;
        self.hub.update(cx, |h, cx| h.focus_hearth(cx));
        cx.notify();
    }

    /// One source for toolbar bubbles and building notifications.
    fn panel_count(&self, kind: PanelKind, cx: &App) -> Option<usize> {
        let members = self.hub.read(cx).members();
        match kind {
            PanelKind::QuestBoard => Some(self.quests().iter().filter(|q| q.state == "open").count()),
            PanelKind::Quests => None,
            PanelKind::Party | PanelKind::Broadcast => Some(members.len()),
            PanelKind::NeedsYou => Some(
                members.iter().filter(|m| m.state.as_deref() == Some("blocked")).count()
                    + self.inbox.notices.iter().filter(|n| n.needs_attention()).count(),
            ),
            _ => None,
        }
    }
}

impl Main {
    fn worktree_popup(&self, path: String, x: f64, y: f64, cx: &mut Context<Self>) -> AnyElement {
        let members: Vec<_> = self.hub.read(cx).members().iter().filter(|m| m.worktree == path).cloned().collect();
        let (vw, vh) = self.viewport;
        let width = (if members.len() > 1 { 506f64 } else { 258f64 }).min((vw - 16.).max(100.));
        let height = (vh - 32.).clamp(100., 800.);
        let card_w = crate::party_cards::width(width - 26.);
        let mut portraits =
            div().id("worktree-portraits").w_full().min_h_0().flex_1().flex().flex_wrap().items_start().gap(px(16.)).overflow_y_scroll();
        if members.is_empty() {
            portraits = portraits.child("No waifus in this worktree.");
        }
        for member in members {
            portraits = portraits.child(self.companion_card(&member, card_w, "worktree", true, cx));
        }
        div()
            .id("worktree-popup-layer")
            .track_focus(&self.worktree_popup_focus)
            .role(gpui::Role::Dialog)
            .aria_label("Worktree waifus")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.worktree_menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.worktree_menu = None;
                    cx.notify();
                }),
            )
            .on_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    this.worktree_menu = None;
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(
                div()
                    .id("worktree-popup")
                    .absolute()
                    .left(px(x.min(vw - width - 8.).max(8.) as f32))
                    .top(px(y.min(vh - height - 8.).max(8.) as f32))
                    .w(px(width as f32))
                    .h(px(height as f32))
                    .min_h_0()
                    .p(px(12.))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .bg(hex(PANEL))
                    .border_1()
                    .border_color(hex(EDGE))
                    .rounded(px(8.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(div().flex().justify_between().child(basename(&path).to_string()).child(
                        panels::button("worktree-popup-close".into(), "×".into()).on_click(cx.listener(|this, _, _, cx| {
                            this.worktree_menu = None;
                            cx.notify();
                        })),
                    ))
                    .child(portraits),
            )
            .into_any_element()
    }

    /// A debug island's settings, opened from its name on the field: how many waifus it has, how
    /// many of them work, the worktrees they are spread over, its weather and biome, and its
    /// removal. Clicking elsewhere or Escape closes it. None when the island is gone.
    fn debug_popup(&self, id: u32, x: f64, y: f64, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::hub::debug_islands::{Change, Weather};
        let island = self.hub.read(cx).debug_islands().iter().find(|i| i.id == id).cloned()?;
        let biomes: Vec<(String, String)> = std::iter::once((String::new(), "By its name".to_string()))
            .chain(self.hub.read(cx).catalogue().biomes.iter().map(|b| (b.id.clone(), b.name.clone())))
            .collect();
        let (vw, vh) = self.viewport;
        let (width, height) = (320f64.min((vw - 16.).max(100.)), 400f64.min((vh - 16.).max(100.)));
        let set = |id_: String, title: &str, change: Change, on: bool, cx: &mut Context<Self>| {
            // The chosen one of a set is marked in its label: the skin draws the button's face.
            panels::button(id_, if on { format!("● {title}") } else { title.to_string() }).flex_none().on_click(cx.listener(
                move |this, _, _, cx| {
                    this.hub.update(cx, |hub, cx| hub.change_debug_island(id, change.clone(), cx));
                    cx.notify();
                },
            ))
        };
        let row = |title: &str| {
            div().flex().items_center().gap(px(6.)).child(div().flex_1().min_w_0().text_color(hex(DIM)).child(title.to_string()))
        };
        let mut body = div().id("debug-popup-body").min_h_0().flex_1().overflow_y_scroll().flex().flex_col().gap(px(10.));
        for (key, title, value, min, max, change) in island.counts() {
            let mut line = row(title);
            if key == "waifus" {
                line = line.child(set(format!("debug-popup-{key}-less5"), "−5", change(value.saturating_sub(5).max(min)), false, cx));
            }
            line = line
                .child(set(format!("debug-popup-{key}-less"), "−", change(value.saturating_sub(1).max(min)), false, cx))
                .child(div().w(px(30.)).flex_none().text_center().child(value.to_string()))
                .child(set(format!("debug-popup-{key}-more"), "+", change((value + 1).min(max)), false, cx));
            if key == "waifus" {
                line = line.child(set(format!("debug-popup-{key}-more5"), "+5", change((value + 5).min(max)), false, cx));
            }
            body = body.child(line);
        }
        let mut weather = div().flex().flex_wrap().gap(px(6.));
        for kind in Weather::ALL {
            weather = weather.child(set(
                format!("debug-popup-weather-{}", kind.id()),
                kind.short(),
                Change::Weather(kind),
                island.weather == kind,
                cx,
            ));
        }
        body = body.child(div().flex().flex_col().gap(px(4.)).child(div().text_color(hex(DIM)).child("Weather")).child(weather));
        // The biomes are many: step through them.
        let at = biomes.iter().position(|(biome, _)| *biome == island.biome.clone().unwrap_or_default()).unwrap_or(0);
        let step = |to: usize| Change::Biome(Some(biomes[to % biomes.len()].0.clone()).filter(|b| !b.is_empty()));
        body = body.child(
            row("Biome")
                .child(set("debug-popup-biome-back".into(), "‹", step(at + biomes.len() - 1), false, cx))
                .child(div().w(px(120.)).flex_none().text_center().overflow_hidden().whitespace_nowrap().child(biomes[at].1.clone()))
                .child(set("debug-popup-biome-next".into(), "›", step(at + 1), false, cx)),
        );
        let close = |this: &mut Self, cx: &mut Context<Self>| {
            this.debug_menu = None;
            cx.notify();
        };
        Some(
            div()
                .id("debug-popup-layer")
                .track_focus(&self.worktree_popup_focus)
                .role(gpui::Role::Dialog)
                .aria_label("Debug island settings")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, cx.listener(move |this, _, _, cx| close(this, cx)))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, _, _, cx| close(this, cx)))
                .on_key_down(cx.listener(move |this, ev: &gpui::KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        close(this, cx);
                    }
                }))
                .child(
                    div()
                        .id("debug-popup")
                        .absolute()
                        .left(px(x.min(vw - width - 8.).max(8.) as f32))
                        .top(px(y.min(vh - height - 8.).max(8.) as f32))
                        .w(px(width as f32))
                        .max_h(px(height as f32))
                        .p(px(12.))
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .bg(hex(PANEL))
                        .border_1()
                        .border_color(hex(EDGE))
                        .rounded(px(8.))
                        .text_size(px(13.))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            div().flex().items_center().justify_between().child(div().text_color(hex(GOLD)).child(island.title())).child(
                                panels::button("debug-popup-close".into(), "×".into())
                                    .on_click(cx.listener(move |this, _, _, cx| close(this, cx))),
                            ),
                        )
                        .child(body)
                        .child(div().flex().justify_end().child(
                            panels::button("debug-popup-remove".into(), "Remove island".into()).on_click(cx.listener(
                                move |this, _, _, cx| {
                                    this.hub.update(cx, |hub, cx| hub.remove_debug_island(id, cx));
                                    close(this, cx);
                                },
                            )),
                        )),
                )
                .into_any_element(),
        )
    }

    /// battlefield.js `actor-menu`: Open chat, and ☢ to remove this companion (its worktree stays). Clicking elsewhere closes it.
    fn sprite_menu(&self, m: Member, x: f64, y: f64, cx: &mut Context<Self>) -> AnyElement {
        let (vw, vh) = self.viewport;
        let (w, h) = (200.0, 6.0 * 2.0 + 4.0 * 38.0 + 3.0 * 4.0); // padding, four buttons, three gaps
        let (uber_key, uber_on) = (m.key(), self.settings.uber.contains(&m.key()));
        let (x, y) = (x.min(vw - w - 8.0).max(0.0), y.min(vh - h - 8.0).max(0.0));
        let remote = m.terminal.contains('/');
        let busy = self.busy.contains(&format!("dismiss:{}", m.key()));
        let name = self.roster.characters.get(&m.character).map_or(m.character.clone(), |c| c.name.clone());
        let (open, open_tab, remove) = (m.clone(), m.clone(), m);
        div()
            .id("sprite-menu-layer")
            .absolute()
            .inset_0()
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.menu = None;
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| {
                    this.menu = None;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .id("sprite-menu")
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .w(px(w as f32))
                    .p(px(6.))
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .bg(hex(PANEL))
                    .border_1()
                    .border_color(hex(EDGE))
                    .rounded(px(8.))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(panels::button("sprite-menu-chat".into(), "Open chat".into()).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.menu = None;
                            this.open_member(open.clone(), window, cx);
                        },
                    )))
                    .child(panels::button("sprite-menu-tab".into(), "Open in a tab".into()).on_click(cx.listener(
                        move |this, _, window, cx| {
                            this.menu = None;
                            this.open_tab(open_tab.clone(), window, cx);
                        },
                    )))
                    .child(
                        panels::button("sprite-menu-uber".into(), if uber_on { "⚡ Ubermode on".into() } else { "⚡ Ubermode off".into() })
                            .text_color(hex(if uber_on { UBER } else { GOLD }))
                            .tooltip(|window, cx| {
                                gpui_component::tooltip::Tooltip::new("While on, this Mac does not go to sleep").build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = None;
                                this.toggle_uber(&uber_key, cx);
                            })),
                    )
                    .child(
                        panels::button("sprite-menu-remove".into(), if busy { "Dismissing…".into() } else { format!("☢ Dismiss {name}") })
                            .text_color(hex(if remote || busy { DIM } else { 0xff8b83 }))
                            .tooltip(move |window, cx| {
                                gpui_component::tooltip::Tooltip::new(if remote {
                                    "Remote waifus cannot be dismissed here"
                                } else {
                                    "Dismiss only this waifu; keep the worktree"
                                })
                                .build(window, cx)
                            })
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.menu = None;
                                if !remote {
                                    this.dismiss(&remove, cx);
                                }
                                cx.notify();
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// The agent for a project's first companion (Settings → Projects).
#[derive(Clone)]
pub(crate) struct AgentChoice {
    pub id: &'static str,
    pub title: &'static str,
}

impl AgentChoice {
    pub const ALL: [AgentChoice; 3] = [
        AgentChoice { id: "claude", title: "Claude" },
        AgentChoice { id: "codex", title: "Codex" },
        AgentChoice { id: "opencode", title: "OpenCode" },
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

/// What a non-chat window's body draws.
enum Body {
    Panel(PanelKind),
    Quest(String),
    Worktree,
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
        for (title, message) in std::mem::take(&mut self.toasts) {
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
            if self.snapshot.is_none() {
                self.rebuild_quests(); // the board fallback reads the field's sessions
            }
        }
        let busy = self.busy.clone();
        self.hub.update(cx, |h, _| h.set_busy(&busy));
        let targets = companion_hub::hearth::Target::ALL;
        let badges =
            targets.into_iter().filter_map(|t| PanelKind::from_hearth(t).and_then(|k| self.panel_count(k, cx)).map(|n| (t, n))).collect();
        let active = targets.into_iter().filter(|&t| PanelKind::from_hearth(t).is_some_and(|k| self.panel_open(k))).collect();
        let hearth_inset = f64::from(self.menu_dock.visible_height() + 52.);
        self.hub.update(cx, |h, _| {
            h.set_hearth_navigation(badges, active);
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
        self.refresh_board(false, cx);
        self.refresh_observe(false, cx);
        self.refresh_inbox(false, cx);
        self.push_notice_toasts(window, cx);
        // Chats in view mark their companions' finished turns as seen (news.js `chatShown`/`viewWatched`).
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
                    Tab::Hub | Tab::Archive { .. } | Tab::Terminal { .. } => None,
                }))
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
        let top_window = self.wins.iter().map(|w| w.z).max();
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
                    v.set_presentation(uber, self.settings.reduced_motion, false, context, cx);
                    v.set_watched(active && hub_visible && !w.folded && Some(w.z) == top_window, cx);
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
                    v.set_presentation(uber, self.settings.reduced_motion, true, context, cx);
                    v.set_watched(active && i == self.active_tab && !terminal, cx);
                    v.set_minimized(false, false, cx);
                });
            }
        }
        self.hub.update(cx, |h, _| h.set_shown(shown, watched, hub_visible));
        let tab_bar = self.retained_tab_bar(cx);
        let palette = self.palette.clone();
        let root = || div().id("main").relative().size_full().flex().flex_col().bg(hex(0x0a0a16));
        if let Some(body) = self.tab_body(window, cx) {
            let page = div().id("page").relative().flex_1().min_h_0().min_w_0().child(ruler).child(body);
            return root().child(tab_bar).child(page).children(palette);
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
        root().children((!skip("tabbar")).then_some(tab_bar)).child(page).children(palette)
    }
}

fn main() {
    let args = args();
    let roster_json = std::fs::read_to_string(ui::repo().join("app/assets/roster.json")).expect("app/assets/roster.json");
    let roster = Arc::new(Roster::parse(&roster_json).expect("roster.json"));
    gpui_platform::application().run(move |cx: &mut App| {
        gpui_component::init(cx);
        theme(cx);
        cx.bind_keys([
            gpui::KeyBinding::new("up", ChatHistoryUp, Some("Input")),
            gpui::KeyBinding::new("down", ChatHistoryDown, Some("Input")),
            gpui::KeyBinding::new("alt-up", ChatRecallUp, Some("Input")),
            gpui::KeyBinding::new("alt-down", ChatRecallDown, Some("Input")),
            gpui::KeyBinding::new("tab", ChatComplete, Some("Input")),
            gpui::KeyBinding::new("escape", ChatStop, Some("Input")),
            gpui::KeyBinding::new("cmd-v", ChatPaste, Some("Input")),
            gpui::KeyBinding::new("tab", HearthNext, Some("Hearth")),
            gpui::KeyBinding::new("shift-tab", HearthPrevious, Some("Hearth")),
        ]);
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
        // ⌥← / ⌥→ and ⌘⇧[ / ⌘⇧] switch tabs. A keystroke interceptor runs before key bindings and element
        // handlers. The key is consumed only when a switch happened, and ⌥←/⌥→ pass through in a terminal
        // tab (the shell's word jumps); ⌘⇧[ / ⌘⇧] work there and everywhere else. In a chat field, ⌥←/⌥→
        // switch tabs rather than move by word: the owner's choice.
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
            let alt_arrows = m.alt && !m.platform && !m.control && !m.shift;
            let cmd_brackets = m.platform && m.shift && !m.alt && !m.control;
            let delta = match k.key.as_str() {
                "left" if alt_arrows => -1,
                "right" if alt_arrows => 1,
                "[" if cmd_brackets => -1,
                "]" if cmd_brackets => 1,
                _ => return,
            };
            if let Some(Some(root)) = window.root::<gpui_component::Root>()
                && let Ok(main) = root.read(cx).view().clone().downcast::<Main>()
                && !(alt_arrows && main.read(cx).in_terminal_tab())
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
