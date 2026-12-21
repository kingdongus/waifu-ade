//! The Hub: every project an island, every worktree a clearing, every
//! companion walking in it. World logic is `companion_hub`; this file holds the
//! Hub's state and its tick, and `hub/` draws it and handles the mouse.

mod ambient;
mod atmosphere;
mod camera;
mod clock;
mod combat;
pub(crate) mod debug_islands;
mod diagnostics;
mod field;
mod following;
mod gestures;
mod idle_illumination;
mod landscape;
mod lifecycle;
mod lighting;
mod navigation;
mod pills;
mod pixels;
mod placement;
mod render;
mod reports;
mod resonance;
mod resonance_flow;
mod retained;
mod satellite;
mod scenery;
mod settlement;
mod shape;
mod sky;
mod sprites;
mod uber;
mod visitors;
mod weather;

pub(crate) use lighting::lighting_lab;

use crate::core::Core;
use crate::ui::{hex, parse_hex};
use companion_chat::extras::Roster;
use companion_hub::hearth;
use companion_hub::islands::{Catalogue, Plan, RIM_DROP};
use companion_hub::mail::{self, Anchor, MailState, Party};
use companion_hub::particles::{self, Rect as WorldRect, Sprite, System as Particles};
use companion_hub::rewards::{self, Rewards};
use companion_hub::scene::{WalkBounds, Walker};
use companion_hub::world::{self, Camera, Layout, Member, Pt, Viewport};
use companion_state::seen;
use companion_state::settings::AppSettings;
use companion_state::{StateDir, waifu_home, worktree_name};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Context, Entity, EventEmitter, Hsla, PathBuilder, Pixels, SharedString, Task, WeakEntity, Window, div, point, px, size,
};
use pills::{OpenPill, PillKey};
use render::glow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const GOLD: u32 = 0xd9bd7a;
/// How long after the last change of zoom the zoom counts as at rest.
const CAMERA_REST: Duration = Duration::from_millis(140);
/// "Jump to" zooms in at least this far, so the sprite is big enough to find.
const JUMP_ZOOM: f64 = 0.8;
const EDGE: u32 = 0x63583d;
const DIM: u32 = 0xaaa999;
const PANEL: u32 = 0x191f20;
const BG: u32 = 0x101415;
const MAIN: u32 = 0x5fcf85;
const MAIN_BG: u32 = 0x17352a;
const MAIN_TEXT: u32 = 0xa9f0c1;

pub enum HubEvent {
    /// The waifus picked on the field (Shift+click, Shift+drag) changed: the selection's bar follows.
    Picked,
    /// A Hearth building uses the same panel action as the bottom toolbar.
    Hearth(hearth::Target),
    /// Leave the cached world's keyboard navigation for the toolbar.
    HearthToolbarFocus,
    /// A sprite was clicked: open its chat.
    Open(Member),
    /// A sprite was right-clicked, at this window position: its menu (Open chat / Remove).
    Menu(Member, gpui::Point<Pixels>),
    Worktree(String, gpui::Point<Pixels>),
    /// `+` on a worktree's pill: a random companion there, launched from one of its local companions.
    Add {
        worktree: String,
        terminal: String,
    },
    /// `+` by a project's title: a new worktree off the main checkout, launched from a local companion.
    ProjectAdd {
        project: String,
        terminal: String,
        spawn: String,
    },
    /// ☢ on a worktree's pill: review and delete it, by one of its local companions (on the main
    /// checkout: remove the project, its companions dismissed).
    Nuke(Member),
    /// ✎ on a worktree's pill: edit its displayed name inline, by one of its local companions.
    Rename(Member),
    /// "Clean up" by a project's title: review its merged worktrees with nobody in them, for removal.
    Cleanup(String),
    CancelRename,
    HoverWorkspace {
        project: String,
        path: String,
        hovered: bool,
    },
    /// A debug island's name was clicked, at this window position: its settings.
    DebugIsland(String, gpui::Point<Pixels>),
}

/// Text for a label painted as one line: a line break in a name is a space there.
fn one_line(text: &str) -> SharedString {
    if text.contains('\n') { text.replace('\n', " ").into() } else { SharedString::from(text.to_owned()) }
}

/// A part of the Hub by name: left undrawn in a profiling build that is told to (`crate::skip`).
fn part(name: &str, element: impl IntoElement) -> AnyElement {
    if crate::skip(name) { div().into_any_element() } else { element.into_any_element() }
}

fn color(hex: &str, alpha: f32) -> Hsla {
    let mut c: Hsla = parse_hex(hex).into();
    c.a = alpha;
    c
}

fn rgba(rgb: u32, a: f32) -> Hsla {
    let mut c: Hsla = hex(rgb).into();
    c.a = a;
    c
}

/// Whether something about the Hub moves now.
type Moves = fn(&HubView) -> bool;

/// Everything that can keep the Hub drawing, by name, in the order it is asked: the first that
/// moves is enough for a frame. With the settings as shipped, weather and the drifting background
/// always do.
const MOTION: &[(&str, Moves)] = &[
    // A camera that has just stopped still owes the frame that draws everything exactly.
    ("camera", |h| h.camera_moved.is_some()),
    ("mail", |h| h.mail.is_live()),
    ("flow", |h| !h.flow.model.packets.is_empty() || !h.flow.model.arrivals.is_empty()),
    ("uber", |h| !h.settings.reduced_motion && h.uber_fx.state.gain(false) > 0.),
    ("satellites", |h| h.satellites.moving),
    ("lifecycle", |h| h.lifecycle.moving()),
    ("companions", |h| !h.settings.reduced_motion && !h.members.is_empty()),
    ("residents", |h| !h.settings.reduced_motion && h.settings.ambient_life && h.ambient.drawn > 0),
    ("particles", |h| h.particles_on() && h.particles.emitter_count() > 0),
    ("rewards", |h| h.rewards.is_live(epoch_ms())),
    ("hearth", |h| h.hearth_animating()),
    ("weather", |h| h.settings.weather && !h.settings.reduced_motion),
    ("sky", |h| {
        h.settings.sky_cycles
            && h.settings.weather
            && !h.settings.reduced_motion
            && !h.settings.static_background
            && !h.settings.lighting.frozen
    }),
    ("background", |h| h.settings.background_depth && !h.settings.reduced_motion && !h.settings.static_background),
    ("lighting", |h| h.settings.lighting.enabled && h.lighting.animating()),
];

pub struct HubView {
    core: gpui::Entity<Core>,
    state: StateDir,
    app_home: PathBuf,
    weather: weather::Weather,
    lifecycle: lifecycle::Lifecycle,
    atmosphere: atmosphere::Atmosphere,
    visitors: visitors::Visitors,
    sky: sky::Sky,
    idle_choices: RefCell<HashMap<(String, String), String>>,
    roster: Arc<Roster>,
    cat: Arc<Catalogue>,
    bounds: Arc<WalkBounds>,
    repo: PathBuf,
    pub camera: Camera,
    /// Whether the camera follows the window, and a saved camera waiting to be put back.
    following: following::Following,
    viewport: Viewport,
    menu_inset: f64,
    /// What of the prepared field is out of date, and the shape it was last packed in.
    stale: shape::Staleness,
    satellites: satellite::Satellites,
    /// Islands made in the Workshop that stand for no project, and how many of `members` are real
    /// (the debug islands' waifus come after them).
    debug: debug_islands::DebugIslands,
    real_members: usize,
    /// Where the pillars' art and the scenery's are, joined once.
    pillars_root: std::path::PathBuf,
    scenery_root: std::path::PathBuf,
    /// The pill whose buttons show (one at a time): a project's title or a worktree's pill.
    open_pill: Option<OpenPill>,
    /// A debug island the camera goes to as soon as it has a place on the field.
    debug_focus: Option<String>,
    world_preparations: u64,
    member_arenas: HashMap<String, f64>,
    obstacle_spaces: HashMap<String, (companion_hub::obstacles::Field, Pt)>,
    /// Shared by the field and the backdrop for the duration of a draw.
    layout: Option<Rc<Layout>>,
    /// Stable project centres around the fixed Hearth, unaffected by viewport resizing.
    island_centres: HashMap<String, Pt>,
    hearth: settlement::Hearth,
    landscape: landscape::Landscape,
    images: pixels::PixelImages,
    combat: combat::Combat,
    spires: resonance::Spires,
    lighting: lighting::Lighting,
    pub lighting_scene: bool,
    ambient: ambient::Life,
    /// Last painted hit-box centres for native pointer smoke checks.
    companion_targets: HashMap<String, Pt>,
    plans: HashMap<String, (String, Rc<Plan>)>,
    walkers: HashMap<String, Walker>,
    members: Vec<Member>,
    /// What the pointer is doing on the field, and which companion is singled out.
    gestures: gestures::Gestures,
    /// The camera as of the last drawing, and when it last changed if it has not come to rest.
    /// The camera as last drawn, and when it and its zoom last changed (until they rest).
    camera_seen: Camera,
    camera_moved: Option<Instant>,
    zoom_changed: Option<Instant>,
    started: Instant,
    last_step: Instant,
    /// Files are re-read about once a second, whatever the timer's rate.
    last_refresh: Instant,
    /// Whether anyone can see the field (the window is active): walking, letters and polls pause otherwise.
    watched: bool,
    /// The field is on screen (the Hub tab is in front); off, the files are still read once a second
    /// for the tab bar's states, but nothing walks and no frame is drawn.
    visible: bool,
    /// The core's "down" reason as of the last redraw (the banner).
    down_shown: Option<String>,
    names: HashMap<String, Option<String>>,
    /// What the state directory says of the companions: approvals asked for, finished turns, what was seen.
    reports: reports::Reports,
    tick_n: u64,
    flow: resonance_flow::Visuals,
    /// When the world steps, and whether a display callback is on its way.
    frames: clock::Frames,
    pub frame_times: Vec<Duration>,
    scenery: HashMap<String, scenery::Scenery>,
    scenery_renders: u64,
    /// Letter flights from the relay feed; the feed's last text, to notice changes.
    mail: MailState,
    /// Terminals whose chat is open and in view: their finished turns count as seen.
    shown: HashSet<String>, // session keys (terminal:spawn)
    /// Reduced motion and the biome chosen per project (the app's settings file).
    settings: AppSettings,
    /// The view's own box, measured at prepaint: the window holds a bar below the field.
    measured: Rc<std::cell::Cell<(f64, f64)>>,
    /// Where the field is in the window: pointer events come in window coordinates, the field's points are its own.
    origin: Rc<std::cell::Cell<(f64, f64)>>,
    /// The waifus picked for an action on all of them, by session key.
    picked: std::collections::BTreeSet<String>,
    /// Actions under way in the owner (`add:<worktree>`, `project-add:<project>`): their buttons show "…".
    pub busy: HashSet<String>,
    /// Particles (the setting): the simulation, the layout it last took the islands' emitters from, and
    /// the sprites in view, refilled each render and read by the paint closure without a copy.
    particles: Particles,
    /// The emitters match the islands as laid out; false after a new layout, plan or setting.
    motes_synced: bool,
    sprites: Rc<RefCell<Vec<Sprite>>>,
    /// Microseconds per particle step, smoothed (the self-test prints it).
    particle_us: f64,
    last_particle_step: Instant,
    /// Animated actors and labels, with independently retained island scenery.
    field: Entity<FieldView>,
    /// How often the field was actually drawn (the self-test prints it).
    field_renders: u64,
    /// Worktree pills and project titles: built when what they show changes, replayed otherwise.
    pills: retained::Parts<PillKey>,
    pub(crate) hovered_workspace: Option<(String, String)>,
    pub(crate) inline_rename: Option<(String, Entity<gpui_component::input::TextareaState>, Option<String>)>,
    titles: retained::Parts<TitleKey>,
    /// Worktree folders removed outside the app while companions still run in them (checked once a second).
    gone: HashSet<String>,
    /// Each project's clearings as last reviewed (pull requests, CI, what may be cleaned up), by project.
    clearings: std::rc::Rc<HashMap<String, companion_state::clearings::Report>>,
    /// The waifus with routines, by character and project: a clock by their names.
    routined: HashSet<(String, String)>,
    /// Sessions on a quest (Main tells from the board): the quest log's icon over their heads.
    questing: HashSet<String>,
    quest_efforts: HashMap<String, u8>,
    /// Sessions with an unread notice for the user: a letter over the head.
    notified: HashSet<String>,
    /// Sessions in Ubermode (keeping the Mac awake): an aura underfoot, and the Awake plaque.
    uber: HashSet<String>,
    uber_fx: uber::Effects,
    /// Finished quests' coins and skulls on their way to the Hall of Legends (Main draws the flight).
    rewards: Rewards,
    _timer: Task<()>,
}

/// The animated world container. Its static child layers are independently cached.
pub struct FieldView {
    hub: WeakEntity<HubView>,
}

impl Render for FieldView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let field = self.hub.update(cx, |h, cx| h.field(window, cx)).ok();
        div().absolute().size_full().children(field)
    }
}

impl EventEmitter<HubEvent> for HubView {}

/// What a project's title shows: its name, and once it is clicked `+` for a new worktree.
#[derive(Clone, PartialEq)]
struct TitleKey {
    project: String,
    r: f64,
    source: Option<Member>,
    busy: bool,
    /// Worktrees of the project that may be cleaned up: merged, nothing uncommitted, nobody in them.
    cleanup: usize,
    /// Its button shows: it was clicked, or the button is busy.
    open: bool,
    zoom: f64,
}

impl HubView {
    pub fn new(core: gpui::Entity<Core>, roster: Arc<Roster>, cx: &mut Context<Self>) -> Self {
        let debug = debug_islands::DebugIslands::new(roster.characters.keys().cloned().collect());
        let repo = crate::ui::repo();
        let cat = Arc::new(
            Catalogue::parse(&std::fs::read_to_string(repo.join("app/assets/biomes.json")).expect("biomes.json")).expect("biomes"),
        );
        let bounds: WalkBounds = companion_hub::scene::with_pack_bounds(
            serde_json::from_str(&std::fs::read_to_string(repo.join("app/assets/walk-bounds.json")).expect("walk-bounds.json"))
                .expect("walk bounds"),
        );
        // Housekeeping only. Visible animation uses the display's next-frame
        // callback, so a second timer cannot update/redraw between refreshes.
        let timer = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(80)).await;
                if this
                    .update(cx, |h, cx| {
                        // An occluded window can retain an undelivered frame
                        // callback. Keep housekeeping alive and recover motion
                        // without adding a second timer at display cadence.
                        if !h.frames.pending || !h.watched || !h.visible || h.last_step.elapsed() >= Duration::from_millis(240) {
                            h.tick(cx);
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let hub = cx.weak_entity();
        let field = cx.new(|_| FieldView { hub });
        cx.observe(&core, |h, _, cx| {
            let (before, was_down) = (h.members.clone(), h.down_shown.clone());
            h.refresh_members(cx);
            h.down_shown = h.core.read(cx).down.clone();
            if h.members != before || h.down_shown != was_down {
                h.redraw(cx); // the banner shows and goes with the line
            }
        })
        .detach();
        let landscape = landscape::Landscape::new(&repo, &cat);
        HubView {
            core,
            state: StateDir::discover(),
            app_home: waifu_home(),
            weather: weather::Weather::new(&waifu_home()),
            lifecycle: lifecycle::Lifecycle::new(&waifu_home()),
            atmosphere: atmosphere::Atmosphere::new(&waifu_home()),
            visitors: visitors::Visitors::new(),
            sky: sky::Sky::new(&waifu_home()),
            idle_choices: RefCell::new(HashMap::new()),
            roster,
            cat,
            bounds: Arc::new(bounds),
            repo: repo.clone(),
            camera: Camera { x: -16.0, y: -16.0, zoom: 1.0 },
            viewport: Viewport { width: 900.0, height: 570.0 },
            following: Default::default(),
            menu_inset: 0.,
            satellites: satellite::Satellites::load(&waifu_home()),
            debug,
            real_members: 0,
            pillars_root: repo.join("app/assets/pillars"),
            scenery_root: repo.join("app/assets"),
            open_pill: None,
            debug_focus: None,
            stale: Default::default(),
            world_preparations: 0,
            member_arenas: HashMap::new(),
            obstacle_spaces: HashMap::new(),
            layout: None,
            island_centres: HashMap::new(),
            hearth: settlement::Hearth::new(cx),
            landscape,
            images: pixels::PixelImages::default(),
            combat: combat::Combat::new(),
            spires: resonance::Spires::new(&waifu_home()),
            lighting: lighting::Lighting::new(),
            lighting_scene: false,
            ambient: ambient::Life::new(),
            companion_targets: HashMap::new(),
            plans: HashMap::new(),
            walkers: HashMap::new(),
            members: vec![],
            gestures: Default::default(),
            camera_seen: Camera { x: 0., y: 0., zoom: 0. },
            camera_moved: None,
            zoom_changed: None,
            started: Instant::now(),
            last_step: Instant::now(),
            last_refresh: Instant::now() - Duration::from_secs(2),
            watched: true,
            visible: true,
            down_shown: None,
            names: HashMap::new(),
            reports: Default::default(),
            tick_n: 0,
            flow: resonance_flow::Visuals::default(),
            frames: clock::Frames::new(Instant::now()),
            frame_times: vec![],
            scenery: HashMap::new(),
            scenery_renders: 0,
            mail: MailState::new(epoch_ms()),
            shown: HashSet::new(),
            settings: AppSettings::default(),
            measured: Rc::new(std::cell::Cell::new((0.0, 0.0))),
            origin: Rc::new(std::cell::Cell::new((0.0, 0.0))),
            picked: std::collections::BTreeSet::new(),
            busy: HashSet::new(),
            particles: Particles::new(1500),
            motes_synced: false,
            sprites: Rc::new(RefCell::new(Vec::with_capacity(1500))),
            particle_us: 0.0,
            last_particle_step: Instant::now(),
            field,
            field_renders: 0,
            pills: Default::default(),
            inline_rename: None,
            hovered_workspace: None,
            titles: Default::default(),
            questing: HashSet::new(),
            quest_efforts: HashMap::new(),
            notified: HashSet::new(),
            uber: HashSet::new(),
            uber_fx: uber::Effects::new(&repo, cx.focus_handle()),
            gone: HashSet::new(),
            clearings: Default::default(),
            routined: HashSet::new(),
            rewards: Rewards::default(),
            _timer: timer,
        }
    }

    /// Companions from the core's labels.
    pub(crate) fn refresh_members(&mut self, cx: &App) {
        let core = self.core.read(cx);
        let connected = core.down.is_none();
        if connected != self.spires.connected {
            self.spires.connected = connected;
            self.spires.model.reset_visuals();
            self.spires.activity.clear();
            self.combat.model.baseline(epoch_ms() as u64);
            self.hearth.energy.reset_visuals();
            self.hearth.beam.clear_flares();
        }
        // Without the core the real members stay as they were; the debug islands still follow
        // what the Workshop set.
        let mut members = if connected { vec![] } else { self.members[..self.real_members].to_vec() };
        for t in if connected { core.companions() } else { vec![] } {
            let Some(c) = t.companion() else { continue };
            if !self.roster.characters.contains_key(&c.character) {
                continue;
            }
            let remote = t.address.split_once('/').map(|(m, _)| format!("{m}:")).unwrap_or_default();
            let worktree = c.worktree.clone().unwrap_or_else(|| if t.cwd.is_empty() { t.address.clone() } else { t.cwd.clone() });
            let project = c.project.clone().unwrap_or_else(|| worktree.clone());
            let name =
                self.names.entry(worktree.clone()).or_insert_with(|| worktree_name(&self.app_home, &worktree)).clone().unwrap_or_default();
            let asking = self.reports.asking(&t.address);
            let spawn = c.spawn.clone().unwrap_or_default();
            let state = if asking {
                Some("blocked".to_string())
            } else if matches!(c.agent.as_deref(), Some("opencode" | "antigravity")) {
                self.reports.face(&t.address, &spawn).map(|face| face.as_str().to_owned())
            } else {
                t.status.as_ref().map(|s| s.state.clone())
            };
            let news = seen::can_have_news(state.as_deref()) && self.reports.has_news(&t.address, &spawn);
            let machine = t.address.split_once('/').map(|(m, _)| format!("{m}/")).unwrap_or_default();
            members.push(Member {
                terminal: t.address.clone(),
                spawn,
                character: c.character.clone(),
                state,
                news,
                project: remote.clone() + &project,
                worktree: remote + &worktree,
                name,
                parent: c.parent.as_ref().map(|p| format!("{machine}{}:{}", p.terminal, p.spawn)).unwrap_or_default(),
                agent: c.agent.clone().unwrap_or_default(),
            });
        }
        let real = members.len();
        members.extend_from_slice(self.debug.members());
        self.real_members = real;
        if self.members != members {
            self.members = members;
            self.stale.world_changed();
        }
    }

    /// The debug islands, as the Workshop lists them.
    pub fn debug_islands(&self) -> &[debug_islands::Island] {
        self.debug.islands()
    }

    /// The debug island a project or worktree path belongs to.
    pub fn debug_island_of(&self, path: &str) -> Option<u32> {
        self.debug.id_of(path)
    }

    /// A new debug island; the camera goes to it once it is on the field.
    pub fn add_debug_island(&mut self, cx: &mut Context<Self>) -> u32 {
        let id = self.debug.add();
        self.debug_focus = self.debug.islands().last().map(|i| i.project.clone());
        self.debug_changed(cx);
        id
    }

    pub fn change_debug_island(&mut self, id: u32, change: debug_islands::Change, cx: &mut Context<Self>) {
        let packing = matches!(change, debug_islands::Change::Biome(_));
        if self.debug.change(id, change) {
            if packing {
                self.stale.pack_again(); // the biome decides what its clearings are reserved around
            }
            self.debug_changed(cx);
        }
    }

    pub fn remove_debug_island(&mut self, id: u32, cx: &mut Context<Self>) {
        if self.debug.remove(id) {
            self.debug_changed(cx);
        }
    }

    pub fn clear_debug_islands(&mut self, cx: &mut Context<Self>) {
        if self.debug.clear() {
            self.debug_changed(cx);
        }
    }

    /// Centres the view on a debug island.
    pub fn locate_debug_island(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(project) = self.debug.islands().iter().find(|i| i.id == id).map(|i| i.project.clone()) else { return };
        if !self.focus_project(&project, cx) {
            self.debug_focus = Some(project);
        }
    }

    fn debug_changed(&mut self, cx: &mut Context<Self>) {
        self.refresh_members(cx);
        self.redraw(cx);
    }

    /// Reads the asks and the statuses now, also while the Hub is paused out of view: the user is back, and
    /// what is shown must say how things stand.
    pub fn refresh_now(&mut self, cx: &mut Context<Self>) {
        self.refresh_asks();
        self.reports.read_statuses(&self.state, &self.app_home, &self.members, &self.shown);
        cx.notify();
    }

    /// The Hub's own clock stops while the app is hidden. Refresh only what
    /// Telegram needs, without marking any finished turns as seen.
    pub(crate) fn refresh_for_telegram(&mut self, cx: &App) {
        if !self.watched {
            self.refresh_asks();
            self.reports.read_statuses(&self.state, &self.app_home, &self.members, &HashSet::new());
            self.refresh_members(cx);
        }
    }

    /// Re-reads permission asks (blocked companions) about once a second.
    fn refresh_asks(&mut self) {
        self.reports.read_asks(&self.state, &self.members);
    }

    /// When the session `spawn` on `terminal` last reported its state, in ms.
    pub fn status_ts(&self, terminal: &str, spawn: &str) -> Option<u64> {
        self.reports.status_ts(terminal, spawn)
    }

    pub fn pending_requests(&self) -> &HashMap<String, companion_state::types::AskRecord> {
        self.reports.pending()
    }

    /// The waifus waiting for the user, longest first: one that asks (a permission, a question) since it
    /// asked, one with a reply not yet read since its turn ended.
    pub fn waiting(&self) -> Vec<companion_hub::waiting::Waiting> {
        let waiting = self
            .members
            .iter()
            .filter_map(|m| {
                let status_ts = self.reports.status_ts(&m.terminal, &m.spawn);
                let since = if m.state.as_deref() == Some("blocked") {
                    self.reports.pending().get(&m.terminal).map(|a| a.ts).or(status_ts).unwrap_or(0)
                } else if m.news {
                    status_ts.unwrap_or(0)
                } else {
                    return None;
                };
                Some(companion_hub::waiting::Waiting { terminal: m.terminal.clone(), since })
            })
            .collect();
        companion_hub::waiting::order(waiting)
    }

    /// A broadcast reached these terminals: a letter flies from the Signal Bell to each waifu who stands on the field.
    pub fn bell_mail(&mut self, terminals: &[String], cx: &mut Context<Self>) {
        let to: Vec<Party> = self
            .members
            .iter()
            .filter(|m| terminals.contains(&m.terminal))
            .map(|m| Party { terminal: m.terminal.clone(), spawn: m.spawn.clone(), character: m.character.clone() })
            .collect();
        let now = epoch_ms();
        mail::broadcast(&mut self.mail, &format!("{now}"), to, now);
        cx.notify();
    }

    /// Self-test: a delivery between two companions on the field, as if the relay feed had one now.
    pub fn demo_mail(&mut self) -> bool {
        let pair = self
            .members
            .iter()
            .find_map(|a| self.members.iter().find(|b| b.key() != a.key() && b.project == a.project).map(|b| (a.clone(), b.clone())));
        let Some((a, b)) = pair else { return false };
        let party = |m: &Member| Party { terminal: m.terminal.clone(), spawn: m.spawn.clone(), character: m.character.clone() };
        self.mail.pending.push(mail::Event { id: format!("demo-{}", self.tick_n), ts: epoch_ms(), from: party(&a), to: party(&b) });
        true
    }

    /// Something the field shows changed: draw its actors again, retaining static child layers.
    fn redraw(&mut self, cx: &mut Context<Self>) {
        cx.notify();
    }

    /// Main's actions under way (their buttons show "…"); set while Main draws, so the field is drawn
    /// anew in the same frame.
    pub fn set_busy(&mut self, busy: &HashSet<String>) {
        if self.busy != *busy {
            self.busy = busy.clone();
        }
    }

    pub(crate) fn reseed_island(&mut self, project: &str, cx: &mut Context<Self>) -> std::io::Result<()> {
        self.satellites.reseed(project, &self.app_home)?;
        self.plans.remove(project);
        self.scenery.remove(project);
        self.landscape.ready.remove(project);
        self.landscape.pending.remove(project);
        self.stale.pack_again();
        self.motes_synced = false;
        self.redraw(cx);
        Ok(())
    }

    pub fn set_settings(&mut self, settings: AppSettings) {
        let was = self.particles_on();
        // Two settings the packing reads: how islands grow, and the biome of an island on the
        // field, which decides the obstacles its clearings are reserved around.
        let biome_changed = self.members.iter().any(|m| self.settings.biomes.get(&m.project) != settings.biomes.get(&m.project));
        if self.settings.island_growth != settings.island_growth || biome_changed {
            self.stale.pack_again();
        } else if self.settings.biomes != settings.biomes {
            self.stale.world_changed(); // a project that is not on the field: as before
        }
        self.particles.set_density(settings.particle_density as f32 / 100.0);
        self.settings = settings;
        if self.particles_on() != was {
            // Off drops everything; on starts from the islands' current shapes, prewarmed.
            self.particles.clear();
            self.motes_synced = false;
        }
    }

    /// Move camera controls above the visible menu without resizing the world.
    pub fn set_menu_inset(&mut self, height: f64) {
        self.menu_inset = height;
    }

    /// Sessions with an unread notice; set while Main draws, so the field is drawn anew in the same frame.
    pub fn set_notified(&mut self, keys: HashSet<String>) {
        if self.notified != keys {
            self.notified = keys;
        }
    }

    /// Sessions in Ubermode on the field; set while Main draws, so the field is drawn anew in the same frame.
    pub fn set_uber(&mut self, keys: HashSet<String>, held: bool, failed: bool) {
        self.uber_fx.held = held;
        self.uber_fx.failed = failed;
        self.uber_fx.set(keys.iter().cloned().collect(), self.settings.reduced_motion);
        if self.uber != keys {
            self.uber = keys;
        }
    }

    /// Sessions on a quest; set while Main draws, so the field is drawn anew in the same frame.
    pub fn set_questing(&mut self, keys: HashSet<String>, efforts: HashMap<String, u8>) {
        self.quest_efforts = efforts;
        if self.questing != keys {
            self.questing = keys;
        }
    }

    /// A quest done by session `key`: its coins and skulls fly from the sprite to the leaderboard.
    /// Nothing flies for a session not on the field (nowhere to start from).
    pub fn deliver(&mut self, id: &str, key: &str, coins: u8, skulls: u8) {
        let Some(from) = self.mail_anchors().0.get(key).map(|(_, a)| Pt { x: a.x, y: a.y }) else { return };
        // The episode already owns its Spire ceremony. Closing a quest only
        // delivers its distinct coin/skull rewards, never a second energy wisp.
        self.rewards.deliver_once(id, key, from, coins, skulls, epoch_ms());
    }

    /// Where finished quests' coins and skulls land: the Hall of Legends (the leaderboard's building) on
    /// the Hearth, the middle of its art as drawn now, in this view's pixels.
    pub fn reward_target(&self) -> Option<Pt> {
        self.hall_of_legends_point()
    }

    /// The flying coins and skulls in this view's pixels.
    pub fn reward_frame(&self) -> rewards::Frame {
        let now = epoch_ms();
        if !self.rewards.is_live(now) {
            return rewards::Frame::default();
        }
        let Some(target) = self.reward_target() else { return rewards::Frame::default() };
        let anchors = self.mail_anchors();
        let cam = self.camera;
        self.rewards.frame(
            &|key| anchors.0.get(key).map(|(_, a)| Pt { x: a.x, y: a.y }),
            &|p| Pt { x: p.x * cam.zoom - cam.x, y: p.y * cam.zoom - cam.y },
            target,
            now,
            self.settings.reduced_motion,
        )
    }

    /// The particles setting, unless motion is reduced; always with `--particles`.
    fn particles_on(&self) -> bool {
        (self.settings.particles && !self.settings.reduced_motion) || crate::PARTICLES.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// The part of the world the view shows, in world units.
    fn world_view(&self) -> WorldRect {
        let s = self.camera.zoom;
        WorldRect {
            x: (self.camera.x / s) as f32,
            y: (self.camera.y / s) as f32,
            w: (self.viewport.width / s) as f32,
            h: (self.viewport.height / s) as f32,
        }
    }

    /// The projects' clearings, as the CLI last reported them: the pills show their pull requests.
    pub fn set_clearings(&mut self, clearings: std::rc::Rc<HashMap<String, companion_state::clearings::Report>>, cx: &mut Context<Self>) {
        if self.clearings != clearings {
            self.clearings = clearings;
            cx.notify();
        }
    }

    pub fn set_routined(&mut self, routined: HashSet<(String, String)>, cx: &mut Context<Self>) {
        if self.routined != routined {
            self.routined = routined;
            cx.notify();
        }
    }

    /// Worktree display names are cached per path; after a rename or removal they are read again.
    pub fn forget_names(&mut self) {
        self.names.clear();
    }

    /// The real companions. A debug island's waifus are the Hub's alone: nothing outside it
    /// (party, palette, tabs, sessions) is to take them for sessions.
    pub fn members(&self) -> &[Member] {
        &self.members[..self.real_members]
    }

    pub fn catalogue(&self) -> Arc<Catalogue> {
        self.cat.clone()
    }

    /// The project's biome: the one chosen in Settings, else its hashed default.
    fn biome_of(&self, project: &str) -> &companion_hub::islands::Biome {
        self.cat.biome_for(project, self.debug.biome(project).or_else(|| self.settings.biomes.get(project).map(String::as_str)))
    }

    /// The chats in view right now (unfolded, in the active window), from Main.
    pub fn set_shown(&mut self, shown: HashSet<String>, watched: bool, visible: bool) {
        if self.visible && !visible {
            self.forget_hearth_hover();
        }
        self.shown = shown;
        self.watched = watched;
        self.visible = visible;
    }

    /// Status files, seen marks and the relay feed, about once a second.
    fn refresh_news_and_mail(&mut self) {
        self.reports.read_statuses(&self.state, &self.app_home, &self.members, &self.shown);
        // Before the core's first snapshot nobody is on the field: leave the feed unread so its fresh events are taken once they are.
        if self.real_members == 0 {
            return;
        }
        let text = std::fs::read_to_string(self.state.relay_events_path()).ok();
        if let Some(text) = self.reports.take_feed(text)
            && let Ok(events) = serde_json::from_str::<Vec<serde_json::Value>>(text)
        {
            mail::receive(&mut self.mail, &events, &self.members, epoch_ms());
            if std::env::var_os("COMPANION_MAIL_DEBUG").is_some() {
                eprintln!(
                    "mail: {} events, since={} now={} members={:?} pending={}",
                    events.len(),
                    self.mail.since,
                    epoch_ms(),
                    self.members.iter().map(|m| format!("{}/{}", m.key(), m.character)).collect::<Vec<_>>(),
                    self.mail.pending.len()
                );
            }
        }
    }

    /// Every sprite's stand for the letters, keyed by session: a sprite not yet placed stands at its camp's centre.
    fn mail_anchors(&self) -> MailAnchors {
        let mut out = MailAnchors::default();
        // Broadcasts leave from the Signal Bell.
        if let Some(Pt { x, y }) = self.hearth.bell() {
            let bell = mail::bell();
            out.0.insert(bell.key(), (bell.character, Anchor { x, y, w: 26.0, h: 26.0, color: "#e3d7a3".into() }));
        }
        let Some(layout) = &self.layout else { return out };
        for t in &layout.projects {
            for c in &t.camps {
                for m in &c.members {
                    let key = m.key();
                    let Some(ch) = self.roster.characters.get(&m.character) else { continue };
                    let default = Walker {
                        seed: 0,
                        x: c.r - 56.0,
                        y: c.r - 56.0,
                        direction: "down".into(),
                        elapsed: 0.0,
                        character: m.character.clone(),
                        target: None,
                        bounce: 0.0,
                    };
                    let w = self.walkers.get(&key).unwrap_or(&default);
                    // The box of a character without walk bounds.
                    let [bx, by, bw, bh] = self
                        .bounds
                        .get(&m.character)
                        .and_then(|f| f.get(&format!("{}-{}", w.direction, w.frame())))
                        .copied()
                        .unwrap_or([20.0, 20.0, 32.0, 40.0]);
                    let lift = if self.gestures.carrying(&key) { 8.0 } else { 0.0 };
                    let anchor = Anchor {
                        x: t.x - t.r + c.x - c.r + w.x + placement::INSET + bx + bw / 2.0,
                        y: t.y
                            + (c.y - t.r - c.r) * self.satellites.projection.0
                            + self.satellites.projection.actor_y(w.y, by + bh)
                            + by
                            + bh / 2.0
                            - lift,
                        w: bw,
                        h: bh,
                        color: ch.plate.clone(),
                    };
                    out.0.insert(key, (m.character.clone(), anchor));
                }
            }
        }
        out
    }

    /// Whether the Hub asks for frames: it is watched and shown, and something moves.
    fn animating(&self) -> bool {
        self.watched && self.visible && MOTION.iter().any(|(_, moves)| moves(self))
    }

    fn animate_next_frame(&mut self, window: &Window, cx: &Context<Self>) {
        if self.animating() && !self.frames.pending {
            self.frames.pending = true;
            let hub = cx.weak_entity();
            window.on_next_frame(move |window, cx| {
                let _ = hub.update(cx, |h, cx| {
                    // Too early for the world's next step: only ask for the next call.
                    if h.frames.called(Instant::now()) {
                        h.tick(cx);
                    } else {
                        h.animate_next_frame(window, cx);
                    }
                });
            });
        }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        self.tick_n += 1;
        self.step_rootmind(cx);
        if !self.watched {
            self.flow.model.clear();
            // Nobody watching (the app in the background): nothing walks, flies, polls or redraws.
            self.last_step = Instant::now();
            self.last_particle_step = self.last_step;
            return;
        }
        if self.last_refresh.elapsed() >= Duration::from_secs(1) {
            self.last_refresh = Instant::now();
            self.refresh_asks();
            self.refresh_news_and_mail();
            self.names.clear();
            let before = self.members.clone();
            self.refresh_members(cx);
            self.refresh_combat();
            if !self.visible && self.members != before {
                self.redraw(cx); // Main observes this and redraws the tab chips
            }
            // Worktrees whose folder was removed outside the app while companions still run in them.
            let gone: HashSet<String> = self
                .members
                .iter()
                .filter(|m| !debug_islands::is_debug(&m.worktree))
                .filter(|m| !m.terminal.contains('/') && !m.worktree.is_empty() && !std::path::Path::new(&m.worktree).exists())
                .map(|m| m.worktree.clone())
                .collect();
            if gone != self.gone {
                self.gone = gone;
                self.redraw(cx);
            }
        }
        self.advance_spires(epoch_ms() as u64);
        self.advance_flow();
        if !self.visible {
            self.flow.model.clear();
            self.last_step = Instant::now();
            self.last_particle_step = self.last_step;
            return;
        }
        if self.gestures.expire_spotlight(Instant::now()) {
            self.redraw(cx);
        }
        if std::mem::take(&mut self.frames.redraw_due) | self.sync_beacon(cx) {
            self.redraw(cx);
        }
        let now = Instant::now();
        if self.particles_on() {
            let dt = now.duration_since(self.last_particle_step).as_secs_f32();
            let started = Instant::now();
            self.particles.step(dt, self.world_view());
            self.particle_us = self.particle_us * 0.9 + started.elapsed().as_secs_f64() * 1e5;
        }
        self.last_particle_step = now;
        // Static scenery has its own retained layers; actors can now move at the display cadence.
        let walk = !self.settings.reduced_motion || self.mail.is_live() || now.duration_since(self.last_step) >= Duration::from_millis(80);
        let flying = !self.flow.model.packets.is_empty()
            || !self.flow.model.arrivals.is_empty()
            || self.rewards.is_live(epoch_ms())
            || self.hearth_animating()
            || self.spires.model.live(epoch_ms() as u64)
            || self.spires.pillars.values().any(|p| p.transitioning());
        self.rewards.advance(epoch_ms());
        self.hearth.energy.prune(epoch_ms() as u64);
        if !walk {
            if (!self.members.is_empty() && self.particles_on()) || flying {
                cx.notify();
            }
            return;
        }
        if self.mail.is_live() {
            let anchors = self.mail_anchors();
            mail::advance(&mut self.mail, &|p| anchors.lookup(p), epoch_ms());
        }
        let dt = f64::min(0.2, now.duration_since(self.last_step).as_secs_f64());
        self.last_step = now;
        if self.lifecycle.step(dt) {
            self.stale.pack_again();
        }
        let dragging = self.gestures.pressed().map(str::to_owned);
        let blocked_keys: HashSet<String> =
            self.members.iter().filter(|m| m.state.as_deref() == Some("blocked")).map(Member::key).collect();
        let combat_keys: HashSet<_> = self
            .combat
            .model
            .active
            .iter()
            .filter(|(_, e)| self.settings.combat_visuals && e.visible(epoch_ms() as u64))
            .map(|(k, _)| k.clone())
            .collect();
        navigation::walk(
            &mut self.walkers,
            &self.member_arenas,
            &self.obstacle_spaces,
            &self.bounds,
            dt,
            |key| blocked_keys.contains(key),
            |key| combat_keys.contains(key) || dragging.as_deref() == Some(key),
        );
        self.glide(dt);
        self.step_satellites(dt);
        let ecology_changed = self.satellites.step_ecology(self.settings.reduced_motion);
        let ambient_changed = self.settings.ambient_life && self.step_ambient(dt);
        if !self.members.is_empty() || ecology_changed || ambient_changed || flying || self.animating() {
            self.redraw(cx);
        }
    }

    fn arena_of(&self, key: &str) -> Option<f64> {
        self.member_arenas.get(key).copied()
    }

    /// Layout and island plans, recomputed only when the field's shape changes.
    fn prepare(&mut self) {
        if self.stale.due(self.viewport, self.particles_on() && !self.motes_synced) {
            self.world_preparations += 1;
            let groups = world::group(&self.members);
            if self.stale.packing_due(&groups, self.viewport) {
                let layout = world::reserve_origins_with_growth(
                    world::layout(&groups, self.viewport.width, self.viewport.height),
                    companion_hub::resonance::SANCTUARY,
                    &self.bounds,
                    self.settings.island_growth,
                );
                self.satellites.obstacles = layout
                    .projects
                    .iter()
                    .filter_map(|t| {
                        let biome = self.biome_of(&t.project).id.clone();
                        companion_hub::obstacles::Field::of(&biome, 0).map(|_| (t.project.clone(), biome))
                    })
                    .collect();
                let layout = self.satellites.reconcile(layout, self.layout.as_deref(), &self.app_home, &self.bounds);
                // A newly joined giant needs a minimum valid arena immediately.
                // Compensate local coordinates so existing walkers stay put.
                if let Some(old) = &self.layout {
                    for t in &layout.projects {
                        for c in &t.camps {
                            if let Some(before) = old.projects.iter().flat_map(|t| &t.camps).find(|before| before.path == c.path) {
                                let delta = c.r - before.r;
                                if delta != 0. {
                                    for m in &c.members {
                                        if let Some(w) = self.walkers.get_mut(&m.key()) {
                                            w.x += delta;
                                            w.y += delta;
                                            w.target = None;
                                        }
                                        self.gestures.clearing_moved(&m.key(), delta, delta);
                                    }
                                }
                            }
                        }
                    }
                }
                self.layout = Some(Rc::new(self.lifecycle.merge(self.satellites.arrange(layout, &mut self.island_centres))));
                self.stale.packed(shape::Shape::of(&groups));
                self.motes_synced = false;
                // A new shape (or a resized view) is shown whole, unless the user has taken the camera.
                self.following.shape_changed();
                // A debug island made just now has its place: go to it.
                if let Some(project) = self.debug_focus.take() {
                    self.centre_on_project(&project);
                }
            } else if let Some(l) = &mut self.layout {
                // Same shape: refresh the members' states and names in place, and the clearings' names (a
                // renamed worktree keeps its shape).
                for t in &mut Rc::make_mut(l).projects {
                    for c in &mut t.camps {
                        if let Some(group) =
                            groups.iter().filter(|g| g.project == t.project).flat_map(|g| &g.camps).find(|g| g.path == c.path)
                        {
                            c.name.clone_from(&group.name);
                            c.members.clone_from(&group.members);
                        }
                    }
                }
            }
            let layout = self.layout.as_ref().unwrap();
            self.satellites.retain_flora(&layout.projects.iter().map(|t| t.project.clone()).collect());
            self.spires.model.retain(&layout.projects.iter().map(|t| t.project.clone()).collect());
            self.plans.retain(|p, _| layout.projects.iter().any(|t| &t.project == p));
            let mut replanned = false;
            // Each island's terrain, by the biome and seed its plan is made with.
            let mut terrain: HashMap<&str, Option<companion_hub::obstacles::Field>> = HashMap::new();
            for t in &layout.projects {
                let biome = self.biome_of(&t.project);
                let seed = self.satellites.description(&t.project).seed;
                let pkey = placement::plan_signature(t, &biome.id, seed);
                terrain.insert(&t.project, companion_hub::obstacles::Field::of(&biome.id, seed));
                if self.plans.get(&t.project).is_none_or(|(_, p)| placement::plan_outdated(p, t, &biome.id, seed, self.satellites.moving)) {
                    replanned = true;
                    let mut plan = self.satellites.description(&t.project).plan_projected(t, biome, &self.cat, self.satellites.projection);
                    plan.decorations.retain(|d| companion_hub::resonance::scenery_clear(d.placed.bounds, t.r));
                    // Animated residents replace the old static wildlife, including their contact shadows.
                    if self.ambient.supports(&biome.id) {
                        plan.decorations.retain(|d| !d.wildlife);
                    }
                    for d in &mut plan.decorations {
                        if companion_hub::ecology::family(&d.asset).is_some()
                            || companion_hub::ecology::companion_threshold(&plan.habitat, &d.asset).is_some()
                        {
                            d.shadow = Some(companion_hub::islands::Shadow {
                                enabled: false,
                                x: 0.,
                                y: 0.,
                                ellipse_width: 0.,
                                ellipse_height: 0.,
                                opacity: 0.,
                                style: None,
                            });
                        }
                    }
                    if plan.decorations.iter().any(|d| d.role == "landmark") {
                        self.satellites.establish_landmark(&t.project, &plan.habitat, &self.app_home);
                    }
                    self.satellites.sync_flora(&t.project, &plan, self.settings.reduced_motion);
                    self.plans.insert(t.project.clone(), (pkey, Rc::new(plan)));
                }
            }
            navigation::place(
                &mut self.walkers,
                &mut self.member_arenas,
                &mut self.obstacle_spaces,
                &self.members,
                layout,
                |project| terrain.get(project).copied().flatten(),
                &self.bounds,
            );
            // Each island's motes, from the lower edge of its plateau's rim in its biome's accent; matched again
            // only when the islands are laid out or planned anew (a move, a new shape, another biome).
            if self.particles_on() && (!self.motes_synced || replanned) {
                let mut defs = vec![];
                for t in &layout.projects {
                    let Some((_, plan)) = self.plans.get(&t.project) else { continue };
                    let look = self.particles.look(particles::mote_look(particles::rgb(&self.biome_of(&t.project).accent)));
                    let outline: Vec<_> = plan
                        .outline
                        .iter()
                        .map(|p| {
                            let p = self.satellites.projection.local(plan.radius, Pt { x: p[0], y: p[1] });
                            [p.x, p.y]
                        })
                        .collect();
                    defs.push(particles::island_motes(&t.project, [t.x - plan.radius, t.y - plan.radius], &outline, RIM_DROP, t.r, look));
                }
                self.particles.sync_emitters(defs);
                self.motes_synced = true;
            }
            self.stale.prepared(self.viewport);
        }
        let layout = self.layout.as_ref().unwrap();
        self.camera = self.following.settle(self.camera, layout, self.viewport);
    }

    pub fn companion_target(&self, terminal: &str) -> Option<Pt> {
        self.companion_targets.get(terminal).copied()
    }

    /// Menu hover/selection is ephemeral and never changes the camera.
    pub fn highlight_member(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        let key = key.filter(|k| self.members.iter().any(|m| m.key() == *k));
        if self.gestures.set_menu_target(key) {
            cx.notify();
        }
    }

    /// Hovered, held, or just jumped to: outlined, and its lineage links drawn bold.
    fn selected(&self, key: &str) -> bool {
        self.gestures.selected(key, Instant::now)
            || self
                .hovered_workspace
                .as_ref()
                .is_some_and(|(project, path)| self.members.iter().any(|m| m.key() == key && &m.project == project && &m.worktree == path))
    }

    /// A pointer move while panning or carrying a sprite (from the hub's own hitbox or, over a floating window, the window hook).
    fn mouse_move(&mut self, pos: gpui::Point<Pixels>, cx: &mut Context<Self>) {
        let at = (f32::from(pos.x), f32::from(pos.y));
        match self.gestures.moved(at, self.camera.zoom, self.satellites.projection.0) {
            Some(gestures::Motion::Carry { key, to }) => {
                // The companion goes where it is carried, unless terrain is in the way.
                if let (Some(arena), Some(w)) = (self.arena_of(&key), self.walkers.get(&key).cloned()) {
                    let mut fitted = w.fit(&self.bounds, arena, arena, to.x, to.y);
                    if let Some((field, origin)) = self.obstacle_spaces.get(&key) {
                        let f = navigation::foot(&w, &self.bounds);
                        let from = Pt { x: w.x + origin.x + f.x, y: w.y + origin.y + f.y };
                        let to = Pt { x: fitted.x + origin.x + f.x, y: fitted.y + origin.y + f.y };
                        if !field.route(from, to, companion_hub::obstacles::actor_clearance(&w.character, &self.bounds)) {
                            fitted = Pt { x: w.x, y: w.y };
                        }
                    }
                    if let Some(w) = self.walkers.get_mut(&key) {
                        (w.x, w.y) = (fitted.x, fitted.y);
                        w.target = None;
                    }
                }
                self.redraw(cx);
            }
            Some(gestures::Motion::Pan(camera)) => {
                self.set_camera(camera);
                self.redraw(cx);
            }
            Some(gestures::Motion::Marquee) => cx.notify(),
            None => {}
        }
    }

    /// The button released anywhere: panning and sprite carries end, and a selection box picks the waifus in it.
    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        self.gestures.release();
        if let Some((a, b)) = self.gestures.take_marquee() {
            let ((ox, oy), (w, h)) = (self.origin.get(), self.measured.get());
            // Within the field as it is shown: a waifu drawn beyond its edge is not picked unseen.
            let (x0, x1) = ((f64::from(a.0.min(b.0)) - ox).max(0.), (f64::from(a.0.max(b.0)) - ox).min(w));
            let (y0, y1) = ((f64::from(a.1.min(b.1)) - oy).max(0.), (f64::from(a.1.max(b.1)) - oy).min(h));
            let inside: Vec<String> = self
                .members
                .iter()
                .filter(|m| !m.terminal.contains('/'))
                .filter(|m| self.companion_targets.get(&m.terminal).is_some_and(|p| p.x >= x0 && p.x <= x1 && p.y >= y0 && p.y <= y1))
                .map(Member::key)
                .collect();
            self.picked.extend(inside);
            cx.emit(HubEvent::Picked);
        }
        self.redraw(cx);
    }

    /// Shift+click on a waifu: in the selection, or out of it again.
    pub fn toggle_pick(&mut self, key: &str, cx: &mut Context<Self>) {
        // A waifu on another machine: none of the bar's actions reach it.
        if key.split_once(':').is_some_and(|(terminal, _)| terminal.contains('/')) {
            return;
        }
        if !self.picked.remove(key) {
            self.picked.insert(key.to_owned());
        }
        cx.emit(HubEvent::Picked);
        self.redraw(cx);
    }

    pub fn clear_picks(&mut self, cx: &mut Context<Self>) {
        if !self.picked.is_empty() {
            self.picked.clear();
            cx.emit(HubEvent::Picked);
            self.redraw(cx);
        }
    }

    pub fn is_picked(&self, key: &str) -> bool {
        self.picked.contains(key)
    }

    /// The picked waifus still on the field, in the field's order.
    pub fn picked_members(&self) -> Vec<Member> {
        self.members.iter().filter(|m| self.picked.contains(&m.key())).cloned().collect()
    }

    /// The member on this terminal, as the field knows it now.
    pub fn member_by_terminal(&self, terminal: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.terminal == terminal)
    }
}

/// A filled polygon in a box: `points` in source units, `scale` to pixels, at `origin`.
fn poly(points: &[[f64; 2]], origin: gpui::Point<Pixels>, scale: f64) -> Option<gpui::Path<Pixels>> {
    let mut b = PathBuilder::fill();
    let pts: Vec<gpui::Point<Pixels>> =
        points.iter().map(|[x, y]| point(origin.x + px((x * scale) as f32), origin.y + px((y * scale) as f32))).collect();
    b.add_polygon(&pts, true);
    b.build().ok()
}

/// Sprite stands by session key, with the character that stands there (a recycled key with another face is not a match).
#[derive(Default)]
struct MailAnchors(HashMap<String, (String, Anchor)>);

impl MailAnchors {
    fn lookup(&self, p: &Party) -> Option<Anchor> {
        self.0.get(&p.key()).filter(|(ch, _)| *ch == p.character).map(|(_, a)| a.clone())
    }
}

/// Milliseconds since the epoch, the clock the relay feed and status files use.
fn epoch_ms() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_millis() as f64)
}

fn size_px(w: f64, h: f64) -> gpui::Size<Pixels> {
    size(px(w as f32), px(h as f32))
}
