//! The Hub: every project an island, every worktree a clearing, every
//! companion walking in it. World logic is `companion_hub` (checked against
//! the mod); this file draws it with GPUI and handles the mouse.

mod ambient;
mod atmosphere;
mod clock;
mod combat;
pub(crate) mod debug_islands;
mod following;
mod gestures;
mod idle_illumination;
mod landscape;
mod lifecycle;
mod lighting;
mod navigation;
mod pixels;
mod placement;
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
mod weather;

pub(crate) use lighting::lighting_lab;

use crate::core::Core;
use crate::ui::{hex, parse_hex};
use companion_chat::extras::Roster;
use companion_hub::hearth;
use companion_hub::islands::{Catalogue, Plan, RIM_DROP, blend};
use companion_hub::mail::{self, Anchor, MailState, Party};
use companion_hub::particles::{self, Rect as WorldRect, Sprite, System as Particles};
use companion_hub::rewards::{self, Rewards};
use companion_hub::scene::{WalkBounds, Walker, abyss_stars, drifting_frame, lineage_dots, quiet_opacity, shapes};
use companion_hub::world::{self, Camera, Layout, Member, Pt, Viewport, basename, island_depth, state_label};
use companion_state::seen;
use companion_state::settings::AppSettings;
use companion_state::{StateDir, waifu_home, worktree_name};
use gpui::prelude::*;
use gpui::{
    AnyElement, App, Bounds, BoxShadow, Context, Corners, DispatchPhase, Div, Entity, EventEmitter, Hsla, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, PathBuilder, PinchEvent, Pixels, ScrollEvent, SharedString, Stateful, StyleRefinement, Task, WeakEntity,
    Window, canvas, div, fill, img, point, px, size,
};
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

/// The clearing a companion is drawn in, and what its drawing shares with the rest of the field.
#[derive(Clone, Copy)]
struct Clearing<'a> {
    /// The island and the clearing on it.
    t: &'a world::Terrain,
    c: &'a world::Camp,
    /// How far down the island's box the clearing's box starts.
    camp_y: f64,
    /// The clearing's width.
    arena: f64,
    /// The island's box in the window.
    origin: Pt,
    biome: &'a str,
    projection: companion_hub::satellite::Projection,
    reduced: bool,
    combat_now: u64,
    /// The companion under the pointer's button.
    dragging: Option<&'a str>,
}

/// One companion as drawn: what goes into its clearing, and what is painted above every island.
struct Actor {
    /// What it adds to its clearing, in drawing order: a foe behind it, its outline, shadow,
    /// sprite and badges, with Ubermode's aura and sparks as elements among them.
    items: Vec<sprites::Item>,
    /// Where it answers the pointer.
    hit: Option<sprites::Hit>,
    /// An encounter's effects, in front of everybody in the clearing.
    above: Vec<pixels::Quad>,
    key: String,
    /// Where lineage links attach, and the plate colour.
    anchor: (Pt, String),
    label: sprites::Label,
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
    layout: Option<Layout>,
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
    /// Letter flights from the relay feed (mail.js); the feed's last text, to notice changes.
    mail: MailState,
    /// Terminals whose chat is open and in view: their finished turns count as seen (news.js).
    shown: HashSet<String>, // session keys (terminal:spawn)
    /// Reduced motion and the biome chosen per project (the app's settings file).
    settings: AppSettings,
    /// The view's own box, measured at prepaint: the window holds a bar below the field.
    measured: Rc<std::cell::Cell<(f64, f64)>>,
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
    /// Sessions on a quest (Main tells from the board): the quest log's icon over their heads.
    questing: HashSet<String>,
    quest_efforts: HashMap<String, u8>,
    /// Sessions with an unread notice for the user: a letter over the head.
    notified: HashSet<String>,
    /// Sessions in Ubermode (keeping the Mac awake): an aura underfoot, and the "⚡ Awake" chip.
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
    /// Its button shows: it was clicked, or the button is busy.
    open: bool,
    zoom: f64,
}

/// The pill whose buttons show: a project's title, or a worktree's pill under its project (a
/// worktree can stand under two).
#[derive(Clone, PartialEq)]
enum OpenPill {
    Title(String),
    Worktree { project: String, path: String },
}

impl OpenPill {
    fn is_title(&self, of: &str) -> bool {
        matches!(self, OpenPill::Title(project) if project == of)
    }
    fn is_worktree(&self, of: &str, at: &str) -> bool {
        matches!(self, OpenPill::Worktree { project, path } if project == of && path == at)
    }
}

fn project_title(key: &TitleKey, wire: &retained::Wire) -> Div {
    let s = key.zoom;
    let u = |n: f64| px((n * s) as f32);
    // The name and its button, in the middle of the title's box. Only they take the pointer:
    // a click beside them is a click on the field, and folds the button away.
    let mut title = div().flex().min_w_0().items_center().gap(u(6.0)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    let pill = OpenPill::Title(key.project.clone());
    let debug = debug_islands::is_debug(&key.project);
    // Closed, the name has the room the separator and the button take when open.
    let open = key.open && !debug;
    let name = div()
        .id(format!("battle-project-title-{}", key.project))
        .min_w_0()
        .max_w(u(f64::max(1.0, key.r - if open { 48.0 } else { 8.0 })))
        .h(u(24.0))
        .text_size(u(18.0))
        .line_height(u(24.0))
        .text_color(hex(GOLD))
        .whitespace_nowrap()
        .overflow_hidden()
        .cursor_pointer()
        .relative()
        .children(crate::probe::mark(&format!("battle-project-title-{}", key.project)));
    // A debug island's name opens its settings; any other shows or hides its button.
    title = if debug {
        let project = key.project.clone();
        title.child(
            name.child(format!("{} ⚙", basename(&key.project)))
                .on_click(wire.emits(move |ev: &gpui::ClickEvent| HubEvent::DebugIsland(project.clone(), ev.position()))),
        )
    } else {
        title.child(name.child(basename(&key.project).to_string()).on_click(wire.toggles(pill.clone())))
    };
    if !open {
        return div().flex().justify_center().child(title);
    }
    title = title.on_mouse_down_out(wire.closes(pill)).child(div().flex_none().w(u(1.0)).h(u(16.0)).bg(hex(EDGE)));
    if let Some(src) = &key.source {
        let (project, terminal, spawn) = (key.project.clone(), src.terminal.clone(), src.spawn.clone());
        title = title.child(
            hub_button(
                format!("battle-project-add-{}", key.project),
                if key.busy { "…" } else { "+" },
                hex(if key.busy { DIM } else { GOLD }),
                s,
            )
            .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::ProjectAdd {
                project: project.clone(),
                terminal: terminal.clone(),
                spawn: spawn.clone(),
            })),
        );
    } else {
        title = title.child(hub_button(format!("battle-project-add-{}", key.project), "+", hex(DIM), s));
    }
    div().flex().justify_center().child(title)
}

/// What a worktree's pill shows: its name and, once it is clicked, a button for its waifus'
/// portraits, and ✎, `+` and ☢ when a companion there can run them.
#[derive(Clone, PartialEq)]
struct PillKey {
    project: String,
    editor: Option<(Entity<gpui_component::input::TextareaState>, Option<String>)>,
    path: String,
    name: String,
    main: bool,
    ground: String,
    gone: bool,
    source: Option<Member>,
    add_busy: bool,
    /// Its buttons show: it was clicked, its name is being edited, or a button is busy.
    open: bool,
    width: f64,
    zoom: f64,
}

fn worktree_pill(key: &PillKey, wire: &retained::Wire) -> Div {
    let s = key.zoom;
    let u = |n: f64| px((n * s) as f32);
    let main = key.main;
    let path = key.path.clone();
    let hover_project = key.project.clone();
    let hover_path = key.path.clone();
    let open = key.open;
    let this = OpenPill::Worktree { project: key.project.clone(), path: key.path.clone() };
    // What the open pill's buttons, separator and gaps take of its width.
    let buttons = if key.source.is_some() { 161.0 } else { 93.0 };
    let mut pill = div()
        .id(SharedString::from(format!("worktree-pill-{}-{}", key.project, key.path)))
        .on_hover(wire.emits(move |hovered: &bool| HubEvent::HoverWorkspace {
            project: hover_project.clone(),
            path: hover_path.clone(),
            hovered: *hovered,
        }))
        .when(key.editor.is_some(), |pill| pill.on_mouse_down_out(wire.emits(|_: &MouseDownEvent| HubEvent::CancelRename)))
        .when(open, |pill| pill.on_mouse_down_out(wire.closes(this.clone())))
        // As tall closed as open, when its buttons give it its height.
        .min_h(u(26.0))
        .border(u(1.0))
        .border_color(gpui::transparent_black())
        .hover(|d| d.border_color(hex(GOLD)))
        .flex()
        .flex_none()
        .min_w_0()
        .max_w(u(key.width))
        .items_center()
        .gap(u(6.0))
        .px(u(8.0))
        .rounded_full()
        .bg(if main { hex(MAIN_BG) } else { parse_hex(&key.ground) })
        .when(main, |d| d.border(u(1.0)).border_color(hex(MAIN)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(if let Some((state, error)) = &key.editor {
            let cancel = wire.emits(|_: &gpui::KeyDownEvent| HubEvent::CancelRename);
            div()
                .id(SharedString::from(format!("worktree-name-editor-{}", key.path)))
                // The name being edited has the whole pill: its buttons wait until the edit is over.
                .w(u((key.width - 18.0).max(60.0)))
                .min_w_0()
                .text_size(u(12.0))
                .text_color(hex(GOLD))
                .capture_key_down(move |ev, window, cx| {
                    if ev.keystroke.key == "escape" {
                        cx.stop_propagation();
                        cancel(ev, window, cx);
                    }
                })
                .child(gpui_component::input::Textarea::new(state).appearance(false))
                .when_some(error.clone(), |d, error| d.child(div().text_color(hex(0xff8b83)).child(error)))
        } else {
            div()
                .id(SharedString::from(format!("worktree-members-{}", key.path)))
                .cursor_pointer()
                .relative()
                .children(crate::probe::mark(&format!("worktree-members-{}", key.path)))
                .on_click(wire.toggles(this.clone()))
                .min_w_0()
                // Closed, the name has the room the buttons take when open.
                .max_w(u(key.width - if open { buttons } else { 18.0 }))
                .text_size(u(12.0))
                .text_color(hex(if key.gone {
                    DIM
                } else if main {
                    MAIN_TEXT
                } else {
                    GOLD
                }))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(if key.gone { format!("⌂ gone · {}", key.name) } else { format!("⌂ {}", key.name) })
        });
    if !open || key.editor.is_some() {
        return div().flex().justify_center().child(pill);
    }
    // The waifus here, as portraits (what a click on the name opened before the buttons folded away).
    pill = pill.child(div().flex_none().w(u(1.0)).h(u(14.0)).bg(hex(EDGE))).child(
        hub_button(format!("battle-members-{}", key.path), "☺", hex(GOLD), s)
            .on_click(wire.emits(move |ev: &gpui::ClickEvent| HubEvent::Worktree(path.clone(), ev.position()))),
    );
    match &key.source {
        Some(src) => {
            // ✎ renames (the mod's double-click on the name), then + and ☢, as in the Party HUD.
            let mut rename = src.clone();
            rename.name = key.name.clone();
            pill = pill.child(
                hub_button(format!("battle-rename-{}", key.path), "✎", hex(GOLD), s)
                    .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::Rename(rename.clone()))),
            );
            let (path, terminal) = (key.path.clone(), src.terminal.clone());
            pill = pill.child(
                hub_button(
                    format!("battle-add-{}", key.path),
                    if key.add_busy { "…" } else { "+" },
                    hex(if key.add_busy { DIM } else { GOLD }),
                    s,
                )
                .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::Add { worktree: path.clone(), terminal: terminal.clone() })),
            );
            let nuke = src.clone();
            pill = pill.child(
                // On the main checkout ☢ removes the project (its companions), not the folder.
                hub_button(format!("battle-nuke-{}", key.path), "☢", if main { hex(0xf0bc75) } else { parse_hex("#ff8b83") }, s)
                    .on_click(wire.emits(move |_: &gpui::ClickEvent| HubEvent::Nuke(nuke.clone()))),
            );
        }
        None => pill = pill.child(hub_button(format!("battle-add-{}", key.path), "+", hex(DIM), s)),
    }
    div().flex().justify_center().child(pill)
}

/// A small round-cornered button on the field, scaled with the camera.
fn hub_button(id: String, label: &'static str, color: gpui::Rgba, s: f64) -> Stateful<Div> {
    div()
        .id(SharedString::from(id.clone()))
        .flex_none()
        .w(px((28.0 * s) as f32))
        .h(px((26.0 * s) as f32))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px((20.0 * s) as f32))
        .text_color(color)
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .relative()
        .children(crate::probe::mark(&id))
        .child(label)
}

impl HubView {
    pub fn new(core: gpui::Entity<Core>, roster: Arc<Roster>, cx: &mut Context<Self>) -> Self {
        let debug = debug_islands::DebugIslands::new(roster.characters.keys().cloned().collect());
        let repo = crate::ui::repo();
        let cat = Arc::new(
            Catalogue::parse(&std::fs::read_to_string(repo.join("app/assets/biomes.json")).expect("biomes.json")).expect("biomes"),
        );
        let bounds: WalkBounds =
            serde_json::from_str(&std::fs::read_to_string(repo.join("app/assets/walk-bounds.json")).expect("walk-bounds.json"))
                .expect("walk bounds");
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
            scenery_root: repo.join("mod/companion"),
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
            rewards: Rewards::default(),
            _timer: timer,
        }
    }

    /// Companions from the core's labels (party.js `partyMembers`).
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
            } else if c.agent.as_deref() == Some("opencode") {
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

    /// Centres the view on a project's island. False when it is not on the field (yet).
    fn focus_project(&mut self, project: &str, cx: &mut Context<Self>) -> bool {
        let placed = self.centre_on_project(project);
        if placed {
            self.redraw(cx);
        }
        placed
    }

    /// Puts the island of `project` in the middle of the view, at the art's own size, and keeps
    /// the camera there (the field is not fitted again). False when it is not on the field.
    fn centre_on_project(&mut self, project: &str) -> bool {
        let Some(at) = self.layout.as_ref().and_then(|l| l.projects.iter().find(|t| t.project == project)).map(|t| (t.x, t.y)) else {
            return false;
        };
        self.set_camera(Camera { x: at.0 - self.viewport.width / 2., y: at.1 - self.viewport.height / 2., zoom: 1. });
        self.following.placed();
        true
    }

    /// Re-reads permission asks (blocked companions) about once a second.
    fn refresh_asks(&mut self) {
        self.reports.read_asks(&self.state, &self.members);
    }

    pub fn pending_requests(&self) -> &HashMap<String, companion_state::types::AskRecord> {
        self.reports.pending()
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
        let Some(target) = self.reward_target() else { return rewards::Frame::default() };
        let anchors = self.mail_anchors();
        let cam = self.camera;
        self.rewards.frame(
            &|key| anchors.0.get(key).map(|(_, a)| Pt { x: a.x, y: a.y }),
            &|p| Pt { x: p.x * cam.zoom - cam.x, y: p.y * cam.zoom - cam.y },
            target,
            epoch_ms(),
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

    /// Status files, seen marks and the relay feed, about once a second (news.js, mail.js).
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

    /// Every sprite's stand for the letters, keyed by session (mail.js `mailAnchor`): a sprite not yet placed stands at its camp's centre.
    fn mail_anchors(&self) -> MailAnchors {
        let mut out = MailAnchors::default();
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
                    // The mod's fallback box for a character without walk bounds.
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

    /// What keeps the Hub drawing now, by name, for the self-test and for finding out why an idle
    /// Hub uses the processor: `none`, or for example `companions,weather,background`. While the
    /// Hub is not watched or not shown it draws nothing whatever moves: `paused:` comes first.
    pub fn motion_debug(&self) -> String {
        let names: Vec<&str> = MOTION.iter().filter(|(_, moves)| moves(self)).map(|(name, _)| *name).collect();
        let names = if names.is_empty() { "none".into() } else { names.join(",") };
        if self.watched && self.visible { names } else { format!("paused:{names}") }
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
            // Nobody watching (Herdr in the background): nothing walks, flies, polls or redraws, like the mod's viewWatched.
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

    /// Keep track of whether the camera is in motion, and whether its zoom is, for the scenery
    /// and the rasters (`pixels::set_camera_motion`): from a change until `CAMERA_REST` has
    /// passed without another. The frame it comes to rest in draws everything exactly again.
    fn note_camera(&mut self, now: Instant) {
        let rested = |at: Option<Instant>| at.filter(|at| now.duration_since(*at) < CAMERA_REST);
        (self.camera_moved, self.zoom_changed) = (rested(self.camera_moved), rested(self.zoom_changed));
        if self.camera != self.camera_seen {
            // The first drawing is not a move: there is nothing kept or coarser to show yet.
            if self.field_renders > 0 {
                self.camera_moved = Some(now);
                if self.camera.zoom != self.camera_seen.zoom {
                    self.zoom_changed = Some(now);
                }
            }
            self.camera_seen = self.camera;
        }
        pixels::set_camera_motion(self.camera_moved.is_some(), self.zoom_changed.is_some());
    }

    /// Self-test (`--glide`): the camera moves in every frame for ten seconds, there and back twice.
    fn glide(&mut self, dt: f64) {
        let mode = crate::GLIDE.load(std::sync::atomic::Ordering::Relaxed);
        let t = self.started.elapsed().as_secs_f64();
        // Ten seconds of it: a frame that takes longer than the display's interval leaves the main
        // thread no time for anything else, the self-test's own clock included.
        if mode == 0 || !(2. ..12.).contains(&t) {
            return;
        }
        // Four legs of two and a half seconds, there and back twice: it ends where it began.
        let forward = (((t - 2.) / 2.5) as u64).is_multiple_of(2);
        let sign = if forward { 1. } else { -1. };
        let camera = if mode == 1 {
            Camera { x: self.camera.x + sign * 360. * dt, y: self.camera.y + sign * 120. * dt, ..self.camera }
        } else {
            let centre = Pt { x: self.viewport.width / 2., y: self.viewport.height / 2. };
            self.camera.zoomed(self.camera.zoom * (sign * 0.35 * dt).exp(), centre)
        };
        self.set_camera(camera);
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
                let layout = self.satellites.reconcile(layout, self.layout.as_ref(), &self.app_home, &self.bounds);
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
                self.layout = Some(self.lifecycle.merge(self.satellites.arrange(layout, &mut self.island_centres)));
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
                for t in &mut l.projects {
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

    pub(crate) fn saved_camera(&self) -> Option<companion_state::workspace_view::SavedCamera> {
        self.following.saved(self.camera, self.viewport)
    }
    pub(crate) fn restore_camera(&mut self, saved: companion_state::workspace_view::SavedCamera, cx: &mut Context<Self>) {
        self.following.restore(saved);
        cx.notify();
    }

    fn set_camera(&mut self, c: Camera) {
        let next = self.layout.as_ref().map_or(c, |l| hearth::constrain(c, l, self.viewport));
        self.following.moved(self.camera, next);
        self.camera = next;
    }

    pub fn fit(&mut self, cx: &mut Context<Self>) {
        if let Some(l) = &self.layout {
            self.camera = hearth::fit(l, self.viewport);
            self.following.fit();
            self.redraw(cx);
        }
    }

    pub fn zoom_at_centre(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let c = self.camera.zoomed(zoom, Pt { x: self.viewport.width / 2.0, y: self.viewport.height / 2.0 });
        self.set_camera(c);
        self.redraw(cx);
    }

    pub fn demo_focus_project(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(t) = self.layout.as_ref().and_then(|l| l.projects.iter().find(|t| basename(&t.project) == name)) {
            self.set_camera(Camera { x: t.x - self.viewport.width / 2., y: t.y - self.viewport.height / 2., zoom: 1. });
            self.redraw(cx);
        }
    }

    /// A chat's "Jump to": the view centres on the companion in `terminal` (zoomed in enough to see it),
    /// which stays selected for a moment. False when it is not on the field.
    pub fn focus_member(&mut self, terminal: &str, cx: &mut Context<Self>) -> bool {
        let Some(key) = self.member_by_terminal(terminal).map(Member::key) else { return false };
        let Some(at) = self.mail_anchors().0.get(&key).map(|(_, a)| Pt { x: a.x, y: a.y }) else { return false };
        let zoom = self.camera.zoom.max(JUMP_ZOOM);
        self.set_camera(Camera { x: at.x * zoom - self.viewport.width / 2.0, y: at.y * zoom - self.viewport.height / 2.0, zoom });
        self.following.placed();
        self.gestures.spotlight(key, Instant::now());
        self.redraw(cx);
        true
    }

    /// Self-test: where the companion in `terminal` stands on screen, against the view's centre.
    pub fn jump_debug(&self, terminal: &str) -> String {
        let Some(key) = self.member_by_terminal(terminal).map(Member::key) else { return "not on the field".into() };
        let Some(at) = self.mail_anchors().0.get(&key).map(|(_, a)| Pt { x: a.x, y: a.y }) else { return "no anchor".into() };
        let p = self.camera.world_point(at);
        format!(
            "sprite_on_screen=({:.0},{:.0}) view_centre=({:.0},{:.0}) zoom={:.2} selected={} links={}",
            p.x,
            p.y,
            self.viewport.width / 2.0,
            self.viewport.height / 2.0,
            self.camera.zoom,
            self.selected(&key),
            self.members.iter().filter(|m| !m.parent.is_empty() && (m.parent == key || m.key() == key)).count()
        )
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
            None => {}
        }
    }

    /// The button released anywhere: panning and sprite carries end.
    fn mouse_up(&mut self, cx: &mut Context<Self>) {
        self.gestures.release();
        self.redraw(cx);
    }

    /// The field (`FieldView` draws it): islands and their scenery, titles and pills, sprites, lineage
    /// links, letters and labels, all in the camera's frame. `prepare` ran in this frame's render.
    fn field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.field_renders += 1;
        self.images.begin(window);
        self.combat.drawn = 0;
        self.combat.effects = 0;
        self.combat.foes = 0;
        self.combat.crowded = 0;
        self.ambient.drawn = 0;
        self.spires.drawn = 0;
        self.spires.particles_drawn = 0;
        let mut eligible: Vec<_> = self
            .members
            .iter()
            .filter(|m| self.uber_fx.state.local(&m.key(), self.settings.reduced_motion) > 0.)
            .filter(|m| {
                self.companion_targets
                    .get(&m.terminal)
                    .is_none_or(|p| placement::near_view(*p, (self.viewport.width, self.viewport.height), [100., 200., 100., 200.]))
            })
            .map(|m| m.key())
            .collect();
        eligible.sort_by_key(|id| (self.uber_fx.target.as_ref() != Some(id), id.clone()));
        self.uber_fx.eligible = eligible.into_iter().take(8).collect();
        self.uber_fx.retain_visible(window);
        self.lifecycle.fragments = 0;
        self.companion_targets.clear();
        self.pills.begin();
        self.titles.begin();
        let combat_now = epoch_ms() as u64;
        let cam = self.camera;
        let s = cam.zoom;
        let u = |n: f64| px((n * s) as f32);
        let layout = self.layout.clone().unwrap_or(Layout { width: 0.0, height: 0.0, projects: vec![] });
        let viewport = self.viewport;
        let reduced = self.settings.reduced_motion || cx.reduce_motion();
        let projection = self.satellites.projection;
        let mut map = div().absolute().left(px(-cam.x as f32)).top(px(-cam.y as f32)).w(u(layout.width)).h(u(layout.height));
        if !crate::skip("hearth") {
            map = map.child(
                self.hearth.ground_view.clone().cached(
                    StyleRefinement::default()
                        .absolute()
                        .left(u(-hearth::RADIUS))
                        .top(u(-hearth::RADIUS))
                        .w(u(hearth::RADIUS * 2.))
                        .h(u(hearth::RADIUS * 2. + 150.)),
                ),
            );
            let [rx, ry] = hearth::rootmind::top();
            map = map.child(
                self.hearth.rootmind_view.clone().cached(
                    StyleRefinement::default()
                        .absolute()
                        .left(u(rx))
                        .top(u(ry))
                        .w(u(768. * hearth::rootmind::SCALE))
                        .h(u(700. * hearth::rootmind::SCALE)),
                ),
            );
            map = map.child(
                self.hearth.view.clone().cached(
                    StyleRefinement::default()
                        .absolute()
                        .left(u(-hearth::RADIUS))
                        .top(u(-hearth::RADIUS))
                        .w(u(hearth::RADIUS * 2.0))
                        .h(u(hearth::RADIUS * 2.0 + 150.0)),
                ),
            );
            // An animated child invalidates its retained parent in GPUI. The V2
            // Beacon has its own sibling; foreground buildings do not overlap its
            // clearing (validated by the authored scene tests).
            {
                map = map.child(
                    self.hearth.beacon_view.clone().cached(
                        StyleRefinement::default()
                            .absolute()
                            .left(u(-hearth::RADIUS))
                            .top(u(-hearth::RADIUS))
                            .w(u(hearth::RADIUS * 2.))
                            .h(u(hearth::RADIUS * 2. + 150.)),
                    ),
                );
            }
        }
        if self.settings.ambient_life {
            map = map.child(self.ambient.draw(
                "@hearth",
                &self.repo.join("app/assets/ambient"),
                &mut self.images,
                s,
                Pt { x: -cam.x, y: -cam.y },
                viewport,
                reduced,
                None,
                window,
            ));
        }
        let mut labels: Vec<sprites::Label> = vec![];
        // Clearings in the order they are drawn: a later one is on top where two overlap.
        let mut clearings_drawn = 0;
        let mut hover_drawn = false;
        let mut anchors: HashMap<String, (Pt, String)> = HashMap::new();
        let mut combat_budgets = self.combat.budgets(combat_now);
        for t in &layout.projects {
            let plate_of = |m: &Member| self.roster.characters.get(&m.character).map(|c| c.plate.clone()).unwrap_or("#d9bd7a".into());
            if !cam.island_visible(t, viewport) {
                // Off screen: no island, but a link to a companion here still runs off the view's edge.
                for c in &t.camps {
                    for m in &c.members {
                        let w = self.walkers.get(&m.key());
                        let [bx, by, bw, bh] = w.map_or([20., 20., 32., 40.], |w| w.bounds(&self.bounds));
                        let at = Pt {
                            x: t.x - t.r + c.x - c.r + w.map_or(c.r, |w| w.x + placement::INSET + bx + bw / 2.),
                            y: t.y
                                + (c.y - t.r - c.r) * projection.0
                                + w.map_or(c.r * projection.0, |w| projection.actor_y(w.y, by + bh) + by + bh * 0.6),
                        };
                        anchors.insert(m.key(), (at, plate_of(m)));
                    }
                }
                continue;
            }
            if !self.plans.contains_key(&t.project) {
                continue;
            }
            let biome = self.biome_of(&t.project).clone();
            let combat_budget = combat_budgets.entry(t.project.clone()).or_default();
            let depth = island_depth(t.r);
            let mut field = div().absolute().left(u(t.x - t.r)).top(u(t.y - t.r)).w(u(t.r * 2.0)).h(u(t.r * 2.0 + depth));
            let origin = Pt { x: (t.x - t.r) * s - cam.x, y: (t.y - t.r) * s - cam.y };
            let scene_r = self.plans[&t.project].1.radius;
            // Keep retained scenery at a stable screen origin between geometry
            // samples, even while the logical terrain box eases every frame.
            let layer_style = || {
                StyleRefinement::default()
                    .absolute()
                    .left(u(t.r - scene_r))
                    .top(u(t.r - scene_r))
                    .w(u(scene_r * 2.))
                    .h(u(scene_r * 2. + island_depth(scene_r)))
            };
            if let Some(scenery) = self.scenery.get(&t.project).filter(|_| !crate::skip("scenery")) {
                field = field.child(
                    div()
                        .absolute()
                        .size_full()
                        .opacity(self.lifecycle.ground(&t.project))
                        .child(scenery.ground.clone().cached(layer_style())),
                );
                field = field.child(
                    div()
                        .absolute()
                        .size_full()
                        .opacity(self.lifecycle.props(&t.project))
                        .child(scenery.background.clone().cached(layer_style())),
                );
            }
            if !crate::skip("weather") {
                field = field.child(
                    div().absolute().size_full().opacity(self.lifecycle.ground(&t.project)).child(self.weather_layer(t, reduced, window)),
                );
            }
            if !crate::skip("spires") {
                let blockers: Vec<_> = self
                    .satellites
                    .plants(&t.project)
                    .into_iter()
                    .filter(|(_, _, alpha)| *alpha > 0.2)
                    .map(|(d, r, _)| resonance::Occluder {
                        asset: &d.asset,
                        at: Pt { x: t.r + d.placed.x - r, y: t.r + (d.placed.foot_y - r) * projection.0 + d.placed.y - d.placed.foot_y },
                        width: d.placed.w,
                        height: d.placed.h,
                        depth: d.placed.foot_y - r,
                        mirror: d.mirrored,
                    })
                    .collect();
                let emission = lighting::emission_enabled(&self.settings.lighting, &format!("spire:{}", t.project));
                field = field.child(div().absolute().size_full().opacity(self.lifecycle.props(&t.project)).child(self.spires.draw(
                    &t.project,
                    &biome.id,
                    &self.pillars_root,
                    &mut self.images,
                    Pt { x: t.r, y: t.r },
                    s,
                    origin,
                    projection.0,
                    emission,
                    reduced,
                    &blockers,
                    &self.scenery_root,
                    window,
                )));
            }
            if self.settings.ambient_life && !crate::skip("ambient") {
                field = field.child(div().absolute().size_full().opacity(self.lifecycle.props(&t.project)).child(self.ambient.draw(
                    &t.project,
                    &self.repo.join("app/assets/ambient"),
                    &mut self.images,
                    s,
                    origin,
                    viewport,
                    reduced,
                    Some((t.r, projection)),
                    window,
                )));
            }
            if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed)
                && crate::SATELLITE_GUIDES.load(std::sync::atomic::Ordering::Relaxed)
            {
                field = field
                    .child(div().absolute().left(u(t.r - 7.)).top(u(t.r)).w(u(14.)).h(u(1.)).bg(hex(0x63d8c9)))
                    .child(div().absolute().left(u(t.r)).top(u(t.r - 7.)).w(u(1.)).h(u(14.)).bg(hex(0x63d8c9)));
                for (d, r, _) in self.satellites.plants(&t.project).into_iter().take(5) {
                    let p = projection.local(t.r, Pt { x: t.r + d.placed.foot_x - r, y: t.r + d.placed.foot_y - r });
                    let label = d.zone.split(':').skip(2).collect::<Vec<_>>().join(":");
                    field =
                        field.child(div().absolute().left(u(p.x)).top(u(p.y + 3.)).text_size(u(8.)).text_color(hex(0x63d8c9)).child(label));
                }
            }
            // The project's title over the island, with `+` for a new worktree (battlefield.js `battle-project-add`).
            let plan = &self.plans[&t.project].1;
            let terrain_top = plan.outline.iter().map(|p| p[1] - plan.radius).fold(0., f64::min) * projection.0 + t.r;
            let title_top = placement::title_top(terrain_top, t.camps.iter().map(|c| t.r + (c.y - t.r - c.r) * projection.0));
            let title_busy = self.busy.contains(&format!("project-add:{}", t.project));
            let title = TitleKey {
                project: t.project.clone(),
                r: t.r,
                source: t.camps.iter().flat_map(|c| c.members.iter()).find(|m| m.can_launch()).cloned(),
                busy: title_busy,
                open: title_busy || self.open_pill.as_ref().is_some_and(|open| open.is_title(&t.project)),
                zoom: s,
            };
            if !self.lifecycle.present(&t.project) {
                if let Some(scenery) = self.scenery.get(&t.project).filter(|_| !crate::skip("scenery")) {
                    field = field.child(
                        div()
                            .absolute()
                            .size_full()
                            .opacity(self.lifecycle.props(&t.project))
                            .child(scenery.foreground.clone().cached(layer_style())),
                    );
                }
                field = field.child(self.lifecycle_effects(t, reduced));
                map = map.child(field);
                continue;
            }
            field = field.child(self.titles.element(
                &t.project,
                title,
                project_title,
                (u(t.r * 0.5), u(title_top)),
                (u(t.r), Some(u(24.0))),
                cx,
            ));
            let mut camps: Vec<_> = t.camps.iter().collect();
            camps.sort_by(|a, b| a.y.total_cmp(&b.y));
            for c in camps {
                let main = c.path == t.project;
                let arena = c.r * 2.0;
                let camp_y = t.r + (c.y - t.r - c.r) * projection.0;
                let mut camp = div().absolute().left(u(c.x - c.r)).top(u(camp_y)).w(u(arena)).h(u(arena * projection.0));
                let members = c.members.clone();
                let mut combat_fx: Vec<pixels::Quad> = vec![];
                let mut items: Vec<sprites::Item> = vec![];
                let mut hits: Vec<sprites::Hit> = vec![];
                let dragging = self.gestures.pressed().map(str::to_owned);
                // Back to front by the feet, the dragged one last. The order is worked out once per
                // member, not in every comparison.
                let mut depth: Vec<(bool, f64, Member)> = members
                    .into_iter()
                    .map(|m| {
                        let key = m.key();
                        let feet = self.walkers.get(&key).map_or(0., |w| {
                            let [_, y, _, h] = w.bounds(&self.bounds);
                            w.y + y + h
                        });
                        (Some(key) == dragging, feet, m)
                    })
                    .collect();
                depth.sort_by(|a, b| placement::back_to_front((a.0, a.1), (b.0, b.1)));
                let members: Vec<Member> = depth.into_iter().map(|(_, _, m)| m).collect();
                let clearing = Clearing {
                    t,
                    c,
                    camp_y,
                    arena,
                    origin,
                    biome: &biome.id,
                    projection,
                    reduced,
                    combat_now,
                    dragging: dragging.as_deref(),
                };
                for m in &members {
                    if crate::skip("actors") {
                        break;
                    }
                    let Some(drawn) = self.actor(m, &clearing, combat_budget, window) else { continue };
                    items.extend(drawn.items);
                    hits.extend(drawn.hit);
                    combat_fx.extend(drawn.above);
                    anchors.insert(drawn.key, drawn.anchor);
                    labels.push(drawn.label);
                }
                // The companion of this clearing the pointer is believed to be over.
                let hovered = self.gestures.hovered().filter(|key| hits.iter().any(|hit| hit.key == *key)).map(str::to_owned);
                hover_drawn |= hovered.is_some();
                clearings_drawn += 1;
                camp = camp.children(sprites::layers(items)).child(sprites::hit_layer(hits, hovered, clearings_drawn, cx.weak_entity()));
                // The worktree's pill over its clearing, with `+` (a companion) and ☢ (delete; the main checkout is protected).
                camp = camp.child(pixels::batch(combat_fx));
                // Controls are scene UI: keep them above upright heads and out
                // of the fixed spire's silhouette, independently of the arena.
                let placement::Pill { width: pill_width, x: pill_x } = placement::pill(c.x, camp_y, arena, t.r);
                let add_busy = self.busy.contains(&format!("add:{}", c.path));
                let pill = PillKey {
                    project: t.project.clone(),
                    editor: self
                        .inline_rename
                        .as_ref()
                        .filter(|(path, _, _)| path == &c.path)
                        .map(|(_, state, error)| (state.clone(), error.clone())),
                    path: c.path.clone(),
                    name: c.name.clone(),
                    main,
                    ground: biome.ground.clone(),
                    gone: self.gone.contains(&c.path),
                    source: c.members.iter().find(|m| m.can_launch()).cloned(),
                    add_busy,
                    open: add_busy
                        || self.open_pill.as_ref().is_some_and(|open| open.is_worktree(&t.project, &c.path))
                        || self.inline_rename.as_ref().is_some_and(|(path, _, _)| path == &c.path),
                    width: pill_width,
                    zoom: s,
                };
                // A camp is one worktree of one project: the same path can stand under two projects.
                if !crate::skip("pills") {
                    camp = camp.child(self.pills.element(
                        &format!("{}\n{}", t.project, c.path),
                        pill,
                        worktree_pill,
                        (u(pill_x - (c.x - c.r) - pill_width / 2.), u(-62.)),
                        (u(pill_width), None),
                        cx,
                    ));
                }
                field = field.child(camp);
            }
            if let Some(scenery) = self.scenery.get(&t.project).filter(|_| !crate::skip("scenery")) {
                field = field.child(
                    div()
                        .absolute()
                        .size_full()
                        .opacity(self.lifecycle.props(&t.project))
                        .child(scenery.foreground.clone().cached(layer_style())),
                );
            }
            field = field.child(self.lifecycle_effects(t, reduced));
            map = map.child(field);
        }
        // A hovered companion that was not drawn is hovered no longer; nothing shows it, so
        // nothing has to be drawn again for it.
        self.gestures.drawn(clearings_drawn, hover_drawn);
        let links = self.lineage_links(&anchors);
        let mail_layer = self.mail_layer(&mut combat_budgets, combat_now, reduced, window);
        map = map.child(part("links", links)).child(part("mail", mail_layer));
        if !crate::skip("labels") {
            map = map.child(sprites::label_layer(labels, s));
        }
        map.into_any_element()
    }

    /// One companion in its clearing: the sprite with its outline, shadow, badges and hit box, an
    /// encounter around it, and the label and link anchor that are painted above every island.
    /// Nothing for a companion that has no walker yet or whose character is unknown.
    ///
    /// Drawing has effects beyond what is returned: it records where the companion is on screen
    /// (`companion_targets`, which a jump and the rewards aim at) and draws on the island's combat
    /// budget and the Ubermode effects' slots, so the order of calls matters.
    fn actor(
        &mut self,
        m: &Member,
        at: &Clearing,
        combat_budget: &mut companion_hub::combat::Budget,
        window: &mut Window,
    ) -> Option<Actor> {
        let Clearing { t, c, camp_y, arena, origin, biome, projection, reduced, combat_now, dragging } = *at;
        let (cam, viewport, s) = (self.camera, self.viewport, self.camera.zoom);
        let u = |n: f64| px((n * s) as f32);
        let key = m.key();
        let w = self.walkers.get(&key)?;
        let ch = self.roster.characters.get(&m.character)?;
        let own = w.bounds(&self.bounds);
        let [bx, by, bw, bh] = own;
        let blocked = m.state.as_deref() == Some("blocked");
        let encounter = if !self.settings.combat_visuals || dragging == Some(key.as_str()) || crate::skip("encounters") {
            None
        } else {
            self.combat.draw(
                &key,
                &m.project,
                self.quest_efforts.get(&key).copied(),
                biome,
                Pt { x: w.x + placement::INSET + bx + bw / 2., y: w.y + by + bh },
                Pt { x: w.x + placement::INSET + bx + bw / 2., y: w.y + by },
                arena,
                |offset| {
                    let x = w.x + offset.x;
                    let y = w.y + offset.y;
                    let fitted = w.fit(&self.bounds, arena, arena, x, y);
                    if (fitted.x - x).abs() > 0.1 || (fitted.y - y).abs() > 0.1 {
                        return false;
                    }
                    self.obstacle_spaces.get(&key).is_none_or(|(field, origin)| {
                        let start = Pt { x: origin.x + w.x + placement::INSET + bx + bw / 2., y: origin.y + w.y + by + bh };
                        field.route(
                            start,
                            Pt { x: start.x + offset.x, y: start.y + offset.y },
                            companion_hub::obstacles::actor_clearance(&w.character, &self.bounds),
                        )
                    })
                },
                combat_budget,
                &self.repo.join("app/assets/combat"),
                &mut self.images,
                s,
                Pt { x: origin.x + (c.x - c.r) * s, y: origin.y + camp_y * s },
                projection,
                combat_now,
                reduced,
                window,
            )
        };
        let frame = encounter.as_ref().map_or_else(|| if blocked { 0 } else { w.frame() }, |d| d.frame);
        let direction = encounter.as_ref().and_then(|d| d.facing).unwrap_or(&w.direction);
        let pose = encounter.as_ref().map_or(Pt::default(), |d| d.offset);
        // Hit the currently drawn frame, including its tiny lunge;
        // snapping to physical pixels never changes logical bounds.
        let drawn = self.bounds.get(&m.character).and_then(|b| b.get(&format!("{direction}-{frame}"))).copied();
        let hopping = (blocked && encounter.is_none() && !reduced).then_some(w.bounce);
        let stance = placement::stance(own, drawn, pose, hopping, self.gestures.carrying(&key), w.y, projection);
        let [bx, by, bw, bh] = stance.body;
        let (hop, held, lift, actor_y) = (stance.hop, stance.held, stance.lift(), stance.actor_y);
        // The actor, across the world and at the top of its clearing.
        let place = Pt { x: t.x - t.r + c.x - c.r + w.x, y: t.y - t.r + camp_y };
        self.companion_targets.insert(m.terminal.clone(), cam.world_point(stance.target(place)));
        let outline = if blocked {
            Some(parse_hex("#ff5c5c"))
        } else if self.selected(&key) {
            Some(parse_hex(&ch.plate))
        } else {
            None
        };
        let actor_width = ch.walk_size + 40.;
        // Everything below is placed in the clearing's box; the actor's own box starts here in it.
        let corner = Pt { x: w.x * s, y: actor_y * s };
        let in_camp = |x: f64, y: f64| Pt { x: corner.x + x * s, y: corner.y + y * s };
        let mut items: Vec<sprites::Item> = vec![];
        let (below, above) = encounter.map(|d| (d.below, d.above)).unwrap_or_default();
        items.extend(below.into_iter().map(|quad| sprites::Item::Paint(sprites::Paint::Quad(quad))));
        // An element of the actor's own (Ubermode only), in the box the actor had as an element.
        let own_element = |element: AnyElement| {
            sprites::Item::Element(
                div().absolute().left(u(w.x)).top(u(actor_y)).w(u(actor_width)).h(u(actor_width)).child(element).into_any_element(),
            )
        };
        if let Some(o) = outline {
            let oa: Hsla = o.into();
            let ring = |inset: f64, radius: f64, width: f64, alpha: f32| {
                let at = in_camp(placement::INSET + bx - inset, by - lift - inset);
                sprites::Item::Paint(sprites::Paint::Ring {
                    rect: [at.x, at.y, (bw + 2. * inset) * s, (bh + 2. * inset) * s],
                    radius: radius * s,
                    width: width * s,
                    color: Hsla { a: alpha, ..oa },
                })
            };
            items.push(ring(5., 8., 3., 0.35));
            items.push(ring(2., 5., 2., if blocked { (0.6 + 0.4 * (hop / 10.0)) as f32 } else { 0.9 }));
        }
        let uber_gain = self.uber_fx.state.local(&key, reduced);
        let foot = stance.foot();
        let aura_scale = (ch.walk_size / 128.).clamp(0.45, 1.5);
        let visible_uber = self.uber_fx.eligible.contains(&key)
            && uber_gain > 0.
            && self.uber_fx.visible < 8
            && placement::near_view(
                Pt { x: origin.x + (c.x - c.r + w.x + foot.x) * s, y: origin.y + (camp_y + actor_y + foot.y) * s },
                (viewport.width, viewport.height),
                [100. * s, 20. * s, 100. * s, 200. * s],
            );
        if visible_uber {
            let fx = c.x - c.r + w.x + foot.x;
            let fy = camp_y + actor_y + foot.y;
            let polygon = self
                .landscape
                .ready
                .get(&t.project)
                .map(|terrain| {
                    terrain
                        .support
                        .iter()
                        .map(|p| {
                            [
                                ((p[0] + t.r - terrain.anchor[0] - fx) / aura_scale + 90.).round() as i32,
                                (((p[1] + t.r - terrain.anchor[1] - fy) / (projection.0 * aura_scale) + 90.) / 2.).round() as i32,
                            ]
                        })
                        .collect()
                })
                .unwrap_or_default();
            items.push(own_element(self.uber_fx.local(&key, foot, polygon, s, projection.0, aura_scale, reduced, window)));
        }
        // Rasters are snapped to device pixels from the actor's box in the window, then placed in the clearing.
        let actor_origin = Pt { x: origin.x + (c.x - c.r + w.x) * s, y: origin.y + (camp_y + actor_y) * s };
        let mut raster =
            |quad: Option<pixels::Quad>| items.extend(quad.map(|q| sprites::Item::Paint(sprites::Paint::Quad(q.shifted(corner)))));
        if self.gestures.menu_target() == Some(key.as_str()) {
            let ring = (bw + 18.).max(48.);
            raster(self.images.file_quad(
                &self.repo.join("app/assets/ui/sprites/completion/world/world_target_ring_48.png"),
                Pt { x: (placement::INSET + bx + bw / 2. - ring / 2.) * s, y: (by + bh - ring / 2.) * s },
                ring * s,
                actor_origin,
                window,
            ));
        }
        // The shadow texture is 24×6. Center it on the feet at every
        // sprite size; a fixed 3px inset leaves large actors floating.
        if !crate::skip("shadows") {
            let shadow_half_height = bw * 0.7 / 8.;
            raster(Some(self.images.shadow_quad(
                Pt { x: (placement::INSET + bx + bw * 0.15) * s, y: (by + bh - shadow_half_height) * s },
                bw * 0.7 * s,
                actor_origin,
                window,
            )));
        }
        let sprite = self.repo.join(format!("mod/companion/walks/{}/{}-{}.png", m.character, direction, frame));
        let sprite_at = Pt { x: (placement::INSET + pose.x) * s, y: (-hop - held + pose.y) * s };
        if visible_uber {
            raster(
                self.images
                    .uber_rim_quad(&sprite, sprite_at, ch.walk_size * s, actor_origin, window)
                    .map(|quad| quad.faded((uber_gain * 0.7) as f32)),
            );
        }
        if !crate::skip("sprites") {
            raster(self.images.file_quad(&sprite, sprite_at, ch.walk_size * s, actor_origin, window));
        }
        if visible_uber {
            items.push(own_element(self.uber_fx.sparks(&key, foot, s, aura_scale, reduced)));
        }
        // On a quest: the quest log's icon, small, over the head (never under 7 px on screen).
        let mut icon = |path: &str, x: f64, y: f64, side: f64, images: &mut pixels::PixelImages| {
            let at = in_camp(x, y);
            items.extend(
                images.native_quad(&self.repo.join(path), at, [side * s, side * s]).map(|q| sprites::Item::Paint(sprites::Paint::Quad(q))),
            );
        };
        if self.questing.contains(&key) {
            let side = f64::max(12.0, 7.0 / s);
            icon(
                "mod/companion/icons/menu/02_quest_journal_32.png",
                placement::INSET + bx + bw / 2.0 - side / 2.0,
                by - lift - 3.0 - side,
                side,
                &mut self.images,
            );
        }
        // A notice for the user, unread: a letter over the head (beside the quest icon when both).
        if self.notified.contains(&key) {
            let side = f64::max(14.0, 8.0 / s);
            let shift = if self.questing.contains(&key) { side * 0.75 } else { 0.0 };
            icon(
                "mod/companion/icons/mail.png",
                placement::INSET + bx + bw / 2.0 - side / 2.0 + shift,
                by - lift - 3.0 - side - if shift > 0.0 { side * 0.35 } else { 0.0 },
                side,
                &mut self.images,
            );
        }
        let hit = (!crate::skip("hitboxes")).then(|| {
            let at = in_camp(placement::INSET + bx, by - held);
            sprites::Hit { rect: [at.x, at.y, bw * s, bh * s], key: key.clone(), member: m.clone() }
        });
        // World anchors and labels, painted above every island.
        let Pt { x: wx, y: wy } = stance.corner(place);
        let anchor = (stance.anchor(place), ch.plate.clone());
        let (status, scolor) = match self.combat.model.get(&key, combat_now).map(|e| e.state) {
            Some(companion_hub::combat::State::NeedsInput) => ("! Needs you", GOLD),
            Some(companion_hub::combat::State::Waiting) => ("Waiting", DIM),
            Some(companion_hub::combat::State::Blocked) => ("Blocked", GOLD),
            _ => state_label(m.state.as_deref(), m.news),
        };
        let label = sprites::Label {
            left: wx * s,
            top: (wy + ch.walk_size + 2.) * s,
            width: actor_width * s,
            name: one_line(&ch.name),
            name_color: parse_hex(&ch.plate).into(),
            status: match status {
                "! Needs you" | "Blocked" => "!",
                "✦ New reply" => "✦",
                "Working" => "⚒",
                "Finished" => "✓",
                "Resting" => "☾",
                "Waiting" => "◷",
                "Error" => "×",
                _ => "?",
            }
            .into(),
            status_color: hex(scolor).into(),
        };
        Some(Actor { items, hit, above, key, anchor, label })
    }

    /// The button went down on a companion: it can be carried from where it stands, and a
    /// release on it is a click.
    fn press_companion(&mut self, key: &str, at: gestures::At) {
        match self.walkers.get(key) {
            Some(w) => self.gestures.press_companion(key, at, Pt { x: w.x, y: w.y }),
            None => self.gestures.press_nothing(key),
        }
    }

    /// Lineage links between the companions standing at `anchors` (a point and the plate colour, by
    /// session): dotted, in the parent's colour, a bead running parent → child.
    fn lineage_links(&self, anchors: &HashMap<String, (Pt, String)>) -> AnyElement {
        let s = self.camera.zoom;
        let now_ms = self.started.elapsed().as_millis() as f64;
        // A link to or from the selected companion is chunkier and opaque.
        let mut dots: Vec<(f64, f64, f64, f32, String)> = vec![];
        for m in &self.members {
            if m.parent.is_empty() || m.parent == m.key() {
                continue;
            }
            if let (Some((from, plate)), Some((to, _))) = (anchors.get(&m.parent), anchors.get(&m.key())) {
                let bold = self.selected(&m.parent) || self.selected(&m.key());
                for (x, y, sz, bead) in lineage_dots(*from, *to, now_ms, s, bold) {
                    dots.push((x, y, sz, if bead || bold { 1.0 } else { 0.4 }, plate.clone()));
                }
            }
        }
        canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                window.paint_layer(b, |window| {
                    for (x, y, sz, alpha, plate) in &dots {
                        let r =
                            Bounds::new(point(b.origin.x + px((x * s) as f32), b.origin.y + px((y * s) as f32)), size_px(sz * s, sz * s));
                        window.paint_quad(fill(r, color(plate, *alpha)).corner_radii(px((sz * s / 2.0) as f32)));
                    }
                })
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    /// Letters in flight and the glow around who they are for (mail.js `mailArt`): above the field,
    /// below the labels, no hit handlers.
    fn mail_layer(
        &mut self,
        combat_budgets: &mut HashMap<String, companion_hub::combat::Budget>,
        combat_now: u64,
        reduced: bool,
        window: &mut Window,
    ) -> Div {
        let (cam, viewport, s) = (self.camera, self.viewport, self.camera.zoom);
        let anchors = self.mail_anchors();
        let mail_frame = mail::frame(&self.mail, &|p| anchors.lookup(p), epoch_ms(), reduced);
        let mut mail_layer = div().absolute().left(px(0.)).top(px(0.)).size_full();
        for g in &mail_frame.glows {
            if let Some(member) = self.members.iter().find(|m| m.key() == g.key) {
                let p = cam.world_point(Pt { x: g.x, y: g.y });
                if p.x >= 0.
                    && p.y >= 0.
                    && p.x <= viewport.width
                    && p.y <= viewport.height
                    && combat_budgets.entry(member.project.clone()).or_default().take(false)
                {
                    mail_layer = mail_layer.child(self.combat.signal(
                        &self.repo.join("app/assets/combat"),
                        &mut self.images,
                        Pt { x: g.x, y: g.y - g.h / 2. - 10. },
                        s,
                        Pt { x: -cam.x, y: -cam.y },
                        combat_now,
                        reduced,
                        window,
                    ));
                }
            }
            let mut art = div().absolute().left(px(0.)).top(px(0.));
            for (l, t, w, h, alpha) in mail::glow_rings(g, s) {
                art = art.child(
                    div()
                        .absolute()
                        .left(px(l as f32))
                        .top(px(t as f32))
                        .w(px(w as f32))
                        .h(px(h as f32))
                        .rounded_full()
                        .bg(color(&g.color, f32::from(alpha) / 255.0)),
                );
            }
            mail_layer = mail_layer.child(art);
        }
        let letter_px = mail::letter_size(s);
        for l in &mail_frame.letters {
            mail_layer = mail_layer.child(
                img(self.repo.join("mod/companion/icons/mail.png"))
                    .absolute()
                    .left(px(companion_hub::js::round(l.x * s - letter_px / 2.0) as f32))
                    .top(px(companion_hub::js::round(l.y * s - letter_px / 2.0) as f32))
                    .w(px(letter_px as f32))
                    .h(px(letter_px as f32))
                    .opacity(l.opacity as f32),
            );
        }
        mail_layer
    }

    /// The member on this terminal, as the field knows it now.
    pub fn member_by_terminal(&self, terminal: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.terminal == terminal)
    }

    /// One line for the self-test: members, islands, walkers, frame time.
    pub fn debug_state(&self) -> String {
        let avg = if self.frame_times.is_empty() {
            0.0
        } else {
            self.frame_times.iter().map(|d| d.as_secs_f64()).sum::<f64>() / self.frame_times.len() as f64 * 1000.0
        };
        format!(
            "members={} islands={} walkers={} frames={} avg_frame_ms={avg:.2} zoom={:.2} mail_active={} mail_pending={} news={} world_preparations={}",
            self.members.len(),
            self.layout.as_ref().map_or(0, |l| l.projects.len()),
            self.walkers.len(),
            self.frame_times.len(),
            self.camera.zoom,
            self.mail.active.len(),
            self.mail.pending.len(),
            self.members.iter().filter(|m| m.news).count(),
            self.world_preparations,
        ) + " "
            + &format!(
                " weather_particles={} weather_impacts={} weather_veils={}",
                self.weather.drawn, self.weather.impacts, self.weather.veils
            )
            + &self.lighting.debug()
            + &self.satellites.ecology_debug()
            + &format!(
                " flow_births={} flow_live={} flow_peak={} flow_pending={} flow_arrivals={} flow_drawn={} flow_occluded={} flow_quads={} idle_illumination={} background_draws={} background_kib={} background_us={}",
                self.flow.model.births,
                self.flow.model.packets.len(),
                self.flow.model.peak,
                self.flow.model.pending(),
                self.flow.model.receptions,
                self.flow.drawn,
                self.flow.occluded,
                self.flow.quads,
                idle_illumination::enabled(&self.settings),
                self.atmosphere.count,
                self.atmosphere.bytes / 1024,
                self.atmosphere.update_us
            )
            + &self.ambient.debug()
            + &format!(
                " spires_drawn={} spire_successes={} spire_releases={} spire_flights={}",
                self.spires.drawn, self.spires.model.successes, self.spires.model.releases, self.spires.flights
            )
            + &format!(
                " scenery_renders={} hearth_renders={} combat_drawn={} combat_fx={} combat_victories={} combat_foes={} combat_hit_draws={} combat_rush_draws={} combat_block_draws={} combat_crowded={} hub_dragging={}",
                self.scenery_renders,
                self.hearth.renders,
                self.combat.drawn,
                self.combat.effects,
                self.combat.model.victories,
                self.combat.foes,
                self.combat.hit_draws,
                self.combat.rush_draws,
                self.combat.block_draws,
                self.combat.crowded,
                self.gestures.pressed().is_some()
            )
            + &format!(
                " hearth_layout={} reward_target={:?} hearth_busy={} hearth_stage={} hearth_redraws={} field_renders={} particles={} emitters={} sprites={} particle_us={:.0}",
                "sanctuary_v2",
                self.reward_target().map(|p| (p.x.round(), p.y.round())),
                self.hearth.activity_count(),
                hearth::stage(self.hearth.activity_count()),
                self.hearth.redraws,
                self.field_renders,
                self.particles.len(),
                self.particles.emitter_count(),
                self.sprites.borrow().len(),
                self.particle_us
            )
            + &format!(
                " hearth_ground_renders={} beacon_visual_stage={} sky_beam={:.2} sky_flares={} sky_swirl={}",
                self.hearth.ground_renders,
                self.hearth.stage(),
                self.hearth.beam.level(),
                self.hearth.beam.flared,
                if self.settings.reduced_motion { 0 } else { companion_hub::hearth::skybeam::swirl(self.hearth.beam.level(), 0.).len() }
            )
            + &format!(
                " terrain_generated={} terrain_cached={} terrain_kib={} pixel_cache_kib={} pixel_resamples={}",
                self.landscape.generated,
                self.landscape.ready.len(),
                self.landscape.ready.values().map(|c| c.raster.bytes()).sum::<usize>() / 1024,
                (self.images.bytes() + self.hearth.pixel_cache_bytes()) / 1024,
                self.images.resamples + self.hearth.pixel_resamples()
            )
            + &{
                let anchors = self.mail_anchors();
                let f = mail::frame(&self.mail, &|p| anchors.lookup(p), epoch_ms(), false);
                let mut sprites: Vec<(String, f64, f64)> = vec![];
                if let Some(l) = &self.layout {
                    for t in &l.projects {
                        for c in &t.camps {
                            for m in &c.members {
                                if let Some(w) = self.walkers.get(&m.key()) {
                                    let [_, by, _, bh] = w.bounds(&self.bounds);
                                    sprites.push((
                                        m.character.clone(),
                                        (t.x - t.r + c.x - c.r + w.x).round(),
                                        (t.y + (c.y - t.r - c.r) * self.satellites.projection.0
                                            + self.satellites.projection.actor_y(w.y, by + bh))
                                        .round(),
                                    ));
                                }
                            }
                        }
                    }
                }
                format!(
                    " letters={:?} glows={:?} anchors={:?} sprites={:?} camera=({:.0},{:.0}) moving={}",
                    f.letters.iter().map(|l| (l.id.clone(), l.x.round(), l.y.round(), l.p)).collect::<Vec<_>>(),
                    f.glows.iter().map(|g| (g.key.clone(), g.x.round(), g.y.round(), g.strength)).collect::<Vec<_>>(),
                    anchors.0.iter().map(|(k, (_, a))| (k.clone(), a.x.round(), a.y.round())).collect::<Vec<_>>(),
                    sprites,
                    self.camera.x,
                    self.camera.y,
                    self.motion_debug()
                )
            }
    }
}

/// The abyss's sixteen bands: the same colours every frame.
fn abyss_bands() -> &'static [Hsla; 16] {
    static BANDS: std::sync::OnceLock<[Hsla; 16]> = std::sync::OnceLock::new();
    BANDS.get_or_init(|| std::array::from_fn(|i| color(&blend("#080e19", "#171525", i as f64 / 15.0), 1.0)))
}

type Stars = Rc<Vec<(f64, f64, f64, &'static str, f64)>>;

/// The fixed stars for a view of this size: seeded, so recomputed only when the view is resized.
fn fixed_stars(w: f64, h: f64) -> Stars {
    thread_local! {
        static STARS: RefCell<Option<((u64, u64), Stars)>> = const { RefCell::new(None) };
    }
    STARS.with_borrow_mut(|cached| {
        let key = (w.to_bits(), h.to_bits());
        match cached {
            Some((k, stars)) if *k == key => stars.clone(),
            _ => {
                let stars = Rc::new(abyss_stars(w, h));
                *cached = Some((key, stars.clone()));
                stars
            }
        }
    })
}

/// A backdrop silhouette's polygons, tessellated once at the origin for its size. The Interstice only
/// translates its features (travel, bobbing, the camera), so each frame moves the vertices; a zoom
/// changes the size and tessellates anew.
fn silhouette(f: &companion_hub::scene::Feature) -> Rc<Vec<gpui::Path<Pixels>>> {
    type Sizes = HashMap<(u64, u64), Rc<Vec<gpui::Path<Pixels>>>>;
    thread_local! {
        static PATHS: RefCell<HashMap<String, Sizes>> = RefCell::new(HashMap::new());
    }
    PATHS.with_borrow_mut(|paths| {
        let size = (f.w.to_bits(), f.h.to_bits());
        if let Some(found) = paths.get(f.kind.as_str()).and_then(|sizes| sizes.get(&size)) {
            return found.clone();
        }
        // Sizes are few at a steady zoom; a pinch passes through many.
        if paths.values().map(HashMap::len).sum::<usize>() >= 1024 {
            paths.clear();
        }
        let built: Vec<_> = shapes(&f.kind)
            .iter()
            .filter_map(|shape| {
                let pts: Vec<[f64; 2]> = shape.iter().map(|[x, y]| [x / 100.0 * f.w, y / 100.0 * f.h]).collect();
                poly(&pts, point(px(0.), px(0.)), 1.0)
            })
            .collect();
        let built = Rc::new(built);
        paths.entry(f.kind.clone()).or_default().insert(size, built.clone());
        built
    })
}

/// A filled polygon in a box: `points` in source units, `scale` to pixels, at `origin`.
fn poly(points: &[[f64; 2]], origin: gpui::Point<Pixels>, scale: f64) -> Option<gpui::Path<Pixels>> {
    let mut b = PathBuilder::fill();
    let pts: Vec<gpui::Point<Pixels>> =
        points.iter().map(|[x, y]| point(origin.x + px((x * scale) as f32), origin.y + px((y * scale) as f32))).collect();
    b.add_polygon(&pts, true);
    b.build().ok()
}

fn glow(window: &mut Window, origin: gpui::Point<Pixels>, size: f64, biome: &companion_hub::islands::Biome, s: f64) {
    for i in (1..=3).rev() {
        let i = i as f64;
        let b = Bounds::new(
            point(origin.x - px((i * 12.0 * s) as f32), origin.y - px((i * 8.0 * s) as f32)),
            gpui::size(px(((size + i * 24.0) * s) as f32), px(((size + i * 16.0) * s) as f32)),
        );
        window.paint_quad(fill(b, color(&biome.accent, 0.012)).corner_radii(px(((size + i * 16.0) * s / 2.0) as f32)));
    }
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

impl Render for HubView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let started = Instant::now();
        self.note_camera(started);
        // The field is laid out for its own box (measured a frame ago), not the whole window.
        let (mw, mh) = self.measured.get();
        self.viewport = if mw > 0.0 && mh > 0.0 {
            Viewport { width: mw, height: mh }
        } else {
            let vs = window.viewport_size();
            Viewport { width: f64::from(vs.width), height: f64::from(vs.height) }
        };
        let measured = self.measured.clone();
        let ruler =
            canvas(move |b: Bounds<Pixels>, _, _| measured.set((f64::from(b.size.width), f64::from(b.size.height))), |_, _, _, _| ())
                .absolute()
                .size_full();
        if self.members.is_empty() && self.last_refresh.elapsed() >= Duration::from_secs(1) {
            self.last_refresh = Instant::now();
            self.refresh_members(cx);
            self.refresh_asks();
            self.refresh_news_and_mail();
            self.refresh_members(cx);
            self.refresh_combat();
        }
        self.uber_fx.step(self.watched && self.visible, self.settings.reduced_motion || cx.reduce_motion(), window);
        self.prepare();
        self.prepare_ambient();
        self.sync_hearth_activity(cx);
        self.prepare_terrain(cx);
        self.prepare_scenery(window, cx);
        self.prepare_sky(self.settings.reduced_motion || cx.reduce_motion());
        self.prepare_weather(self.settings.reduced_motion || cx.reduce_motion());
        self.prepare_hearth(window, cx);
        let lighting = self.world_lighting(window);
        let atmosphere = self.atmosphere(window);
        self.animate_next_frame(window, cx);
        let cam = self.camera;
        let s = cam.zoom;
        let layout = self.layout.clone().unwrap_or(Layout { width: 0.0, height: 0.0, projects: vec![] });
        let viewport = self.viewport;
        let seconds = self.started.elapsed().as_secs_f64().floor();
        // The backdrop's slow travel: continuous, not by the second like its bobbing.
        let travel = self.started.elapsed().as_secs_f64();
        let reduced = self.settings.reduced_motion || cx.reduce_motion();

        // The abyss and the Interstice: one canvas, behind everything.
        let projects = layout.projects.clone();
        let depth = self.settings.background_depth;
        let backdrop = canvas(
            |_, _, _| (),
            // One paint layer: within it GPUI draws the quads (bands, stars) before the paths (the Interstice).
            move |b: Bounds<Pixels>, _, window, _| {
                window.paint_layer(b, |window| {
                    let (w, h) = (f64::from(b.size.width), f64::from(b.size.height));
                    for (i, c) in abyss_bands().iter().enumerate() {
                        let band = Bounds::new(
                            point(b.origin.x, b.origin.y + px((h * i as f64 / 16.0) as f32)),
                            size_px(w, (h / 16.0).ceil() + 1.0),
                        );
                        window.paint_quad(fill(band, *c));
                    }
                    for (x, y, sw, c, o) in fixed_stars(w, h).iter() {
                        window.paint_quad(fill(
                            Bounds::new(point(b.origin.x + px(*x as f32), b.origin.y + px(*y as f32)), size_px(*sw, 1.0)),
                            color(c, *o as f32),
                        ));
                    }
                    for layer in drifting_frame(&cam, viewport, seconds, reduced, travel).into_iter().filter(|_| !depth) {
                        for f in &layer.features {
                            let alpha = (if layer.id == "far" { 0.55 } else { 0.65 }) * quiet_opacity(f, &projects, &cam);
                            let (dx, dy) = (b.origin.x + px(f.x as f32), b.origin.y + px(f.y as f32));
                            for outline in silhouette(f).iter() {
                                let mut p = outline.clone();
                                p.bounds.origin.x += dx;
                                p.bounds.origin.y += dy;
                                for v in &mut p.vertices {
                                    v.xy_position.x += dx;
                                    v.xy_position.y += dy;
                                }
                                window.paint_path(p, color(&f.color, alpha as f32));
                            }
                        }
                    }
                })
            },
        )
        .absolute()
        .size_full();

        // Particles: over the field (motes leave the plateau's rim and fall down its rock face), outside the
        // field's drawing. Glows first, then cores, so each kind draws as one batch.
        {
            let mut buf = self.sprites.borrow_mut();
            if self.particles_on() {
                // Drawn sizes do not follow the zoom all the way down (see the canvas), so a mote's halo can
                // reach further than its world size says: the view gets a margin of 48 px either side.
                let (mut view, m) = (self.world_view(), (48.0 / self.camera.zoom) as f32);
                (view.x, view.y, view.w, view.h) = (view.x - m, view.y - m, view.w + 2.0 * m, view.h + 2.0 * m);
                self.particles.sprites(view, &mut buf);
            } else {
                buf.clear();
            }
        }
        let sprites = self.sprites.clone();
        let motes = canvas(
            |_, _, _| (),
            move |b: Bounds<Pixels>, _, window, _| {
                let buf = sprites.borrow();
                if buf.is_empty() {
                    return;
                }
                let (s, cx0, cy0) = (s as f32, cam.x as f32, cam.y as f32);
                let at = |p: &Sprite, d: f32| {
                    Bounds::new(
                        point(b.origin.x + px(p.x * s - cx0 - d / 2.0), b.origin.y + px(p.y * s - cy0 - d / 2.0)),
                        size(px(d), px(d)),
                    )
                };
                // Sizes follow the zoom more slowly below 100 %, so a zoomed-out field still shows its motes.
                let k = if s < 1.0 { s.sqrt() } else { s };
                let diameter = |p: &Sprite| (p.size * k).max(1.2);
                // One paint layer: GPUI orders it once, not per mote, and inside it draws every glow (shadows)
                // before every core (quads). Particle count costs a push per primitive, nothing more.
                window.paint_layer(b, |window| {
                    for p in buf.iter().filter(|p| p.glow > 0.0) {
                        let d = diameter(p);
                        window.paint_drop_shadows(
                            at(p, d),
                            Corners::all(px(d / 2.0)),
                            &[BoxShadow {
                                color: rgba(p.glow_color, p.alpha * p.glow_alpha),
                                offset: point(px(0.), px(0.)),
                                // A blurred dot this small would vanish: the halo starts at twice the core's size.
                                blur_radius: px((p.glow * k).max(2.0)),
                                spread_radius: px(d / 2.0),
                                inset: false,
                            }],
                        );
                    }
                    for p in buf.iter() {
                        let d = diameter(p);
                        window.paint_quad(fill(at(p, d), rgba(p.color, p.alpha)).corner_radii(px(d / 2.0)));
                    }
                });
            },
        )
        .absolute()
        .size_full();

        // Keep the animated parent uncached. GPUI refreshes every descendant when a cached parent
        // is invalidated, which would defeat the independently retained scenery and Hearth layers.
        let field = self.field.clone();

        let control = |id: &'static str, label: String| {
            div()
                .id(id)
                .px(px(9.))
                .py(px(5.))
                .text_size(px(12.))
                .border_1()
                .border_color(hex(EDGE))
                .bg(hex(PANEL))
                .text_color(hex(GOLD))
                .cursor_pointer()
                .hover(|d| d.bg(hex(0x303029)))
                .child(label)
        };
        let awake_plaque = self.awake_plaque(window, cx);
        let controls = div()
            .absolute()
            .right(px(12.))
            .bottom(px((self.menu_inset + if self.viewport.width < 600. { 36. } else { 12. }) as f32))
            .flex()
            .gap(px(4.))
            .child(control("cam-hearth", "⌂ Hearth".into()).on_click(cx.listener(|h, _, _, cx| h.focus_hearth(cx))))
            .child(control("cam-out", "−".into()).on_click(cx.listener(|h, _, _, cx| h.zoom_at_centre(h.camera.zoom / 1.2, cx))))
            .child(control("cam-reset", format!("{}%", (s * 100.0).round())).on_click(cx.listener(|h, _, _, cx| h.zoom_at_centre(1.0, cx))))
            .child(control("cam-in", "+".into()).on_click(cx.listener(|h, _, _, cx| h.zoom_at_centre(h.camera.zoom * 1.2, cx))))
            .child(control("cam-fit", "Fit".into()).on_click(cx.listener(|h, _, _, cx| h.fit(cx))));

        let down = self.core.read(cx).down.clone();
        // The core's state shows whatever is on the field: a dead line must not look like a quiet camp.
        let banner = down
            .as_ref()
            .map(|why| div().absolute().left(px(20.)).top(px(20.)).text_color(hex(0xaaa999)).child(format!("The core: {why}")));
        let quiet = (self.members.is_empty() && down.is_none()).then(|| {
            div().absolute().left(px(20.)).top(px(20.)).text_color(hex(0xaaa999)).child("The camp is quiet. Launch a waifu to begin.")
        });
        // While a pan or a sprite drag is under way the pointer may cross a floating chat, which occludes
        // this view: window-level hooks keep the motion going and end it on release wherever that lands.
        let hooks = self.gestures.active().then(|| {
            let weak = cx.entity().downgrade();
            canvas(
                |_, _, _| (),
                move |_, _, window, _| {
                    let (w1, w2) = (weak.clone(), weak);
                    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            let _ = w1.update(cx, |h, cx| h.mouse_move(ev.position, cx));
                        }
                    });
                    window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                        if phase == DispatchPhase::Bubble {
                            let _ = w2.update(cx, |h, cx| h.mouse_up(cx));
                        }
                    });
                },
            )
            .absolute()
            .size_0()
        });

        let el = div()
            .id("hub")
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(hex(0x090f19))
            .font_family("Helvetica Neue")
            .text_color(hex(0xeee5d3))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|h, ev: &MouseDownEvent, _, _| {
                    h.gestures.press_ground((f32::from(ev.position.x), f32::from(ev.position.y)), h.camera);
                }),
            )
            .on_mouse_move(cx.listener(|h, ev: &MouseMoveEvent, _, cx| h.mouse_move(ev.position, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|h, _: &MouseUpEvent, _, cx| h.mouse_up(cx)))
            // Trackpad pinch: the magnification is a fraction per event (0.1 = 10 % in), around the fingers.
            .on_pinch(cx.listener(|h, ev: &PinchEvent, _, cx| {
                let anchor = Pt { x: f64::from(ev.position.x), y: f64::from(ev.position.y) };
                let factor = (1.0 + f64::from(ev.delta)).clamp(0.5, 2.0);
                let c = h.camera.zoomed(h.camera.zoom * factor, anchor);
                h.set_camera(c);
                h.redraw(cx);
            }))
            .on_scroll(cx.listener(|h, ev: &ScrollEvent, _, cx| {
                let d = ev.delta.pixel_delta(px(20.));
                let (dx, dy) = (f64::from(d.x), f64::from(d.y));
                if ev.modifiers.control {
                    let anchor = Pt { x: f64::from(ev.position.x), y: f64::from(ev.position.y) };
                    let c = h.camera.zoomed(h.camera.zoom * (-dy * 0.004).exp(), anchor);
                    h.set_camera(c);
                } else if ev.modifiers.shift && dx == 0.0 {
                    let c = Camera { x: h.camera.x - dy, ..h.camera };
                    h.set_camera(c);
                } else {
                    let c = Camera { x: h.camera.x - dx, y: h.camera.y - dy, zoom: h.camera.zoom };
                    h.set_camera(c);
                }
                h.redraw(cx);
            }))
            .child(ruler)
            .child(part("backdrop", backdrop))
            .child(part("atmosphere", atmosphere))
            .child(part("uber", self.uber_fx.distant(viewport, reduced)))
            .child(part("field", field))
            .child(part("effects", self.sanctuary_effects()))
            .child(part("flow", self.draw_flow(window)))
            .child(self.hearth_guides())
            .child(part("lighting", lighting))
            .child(part("motes", motes))
            .child(part("uber", self.uber_fx.edge(viewport, self.menu_inset, reduced)))
            .children(banner)
            .children(quiet)
            .children(hooks)
            .children((self.settings.lighting.debug && lighting_lab()).then(|| {
                div()
                    .absolute()
                    .left(px(12.))
                    .top(px(10.))
                    .max_w(px(760.))
                    .px(px(10.))
                    .py(px(6.))
                    .bg(hex(0x101415))
                    .text_color(hex(GOLD))
                    .text_size(px(12.))
                    .child(self.lighting_debug())
            }))
            .child(part("controls", controls))
            .child(awake_plaque);
        if self.frame_times.len() >= 256 {
            self.frame_times.remove(0);
        }
        self.frame_times.push(started.elapsed());
        el
    }
}
