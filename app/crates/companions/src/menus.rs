//! Completion Pack V3: native, retained menus sharing the Journal's RPG renderer.
//! These are projections of existing state. No parallel task or approval store.
mod actions;
mod board;
mod dispatch;
mod library;
mod routines;
mod signal_setup;
mod telegram;
mod workshop;
use crate::hub::debug_islands;
use crate::rpg::{RpgUi, Skin, Surface, Theme, color};
use companion_chat::extras::Roster;
use companion_hub::world::{Member, basename};
use companion_state::{inbox::Notice, observe::ObservedQuest, settings::AppSettings};
use dispatch::{Signal, signals};
use gpui::Focusable;
use gpui::{AnyElement, Context, Div, Entity, FocusHandle, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px};
use gpui_component::{
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement,
    select::{SearchableVec, SelectItem, SelectState},
    slider::SliderState,
};
use library::{Chapter, chapters};
use std::{collections::HashMap, rc::Rc, sync::Arc};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Page {
    Board,
    Dispatch,
    Library,
    Workshop,
    /// Messages the waifus are given on a schedule.
    Routines,
}
impl Page {
    pub const ALL: [Self; 5] = [Self::Board, Self::Dispatch, Self::Library, Self::Workshop, Self::Routines];
    pub fn theme(self) -> Theme {
        match self {
            Self::Board => Theme::Questboard,
            Self::Dispatch => Theme::Dispatch,
            Self::Library => Theme::Library,
            Self::Workshop => Theme::Workshop,
            Self::Routines => Theme::Library,
        }
    }
}
#[derive(Clone)]
pub enum Action {
    Close,
    Quest(String),
    Journal,
    Projects,
    Chat(Member, bool),
    DismissMember(Member),
    Notice(Notice),
    Dismiss(String),
    /// The user's decision on what a notice submits for review: approve it, or reject it.
    Review(Notice, bool),
    /// Clears several reports at once, each as it was listed (its id and `updated`).
    DismissSeen(Vec<(String, u64)>),
    /// An answer to a session's permission request, given in the Dispatch Hall: the request's id and
    /// `allow`, `always`, `deny` or `terminal`.
    Answer(Member, String, &'static str),
    Link(String),
    Locate(Member),
    Highlight(Option<Member>),
    /// A signal's row was chosen: its waifu, if she is still there, and whether by a click (the keyboard then
    /// goes with it to what opens).
    Select(Option<Member>, bool),
    Toggle(&'static str, bool),
    Density(u32),
    /// The routines file was changed here: the app's clocks and chat lines follow.
    RoutinesChanged,
    /// The memory allocation as a share of the Mac's memory, in percent.
    MemoryPercent(u32),
    /// The memory allocation as a fixed size in GB; 0: the share.
    MemoryGb(u32),
    /// The processor allocation as a share of the Mac's cores, in percent.
    CpuPercent(u32),
    /// The processor allocation as a number of cores; 0: the share.
    CpuCores(u32),
    WeatherIntensity(u32),
    WeatherFrequency(u32),
    SkyVisits(u32),
    SkyDuration(u32),
    WeatherDuration(u32),
    IslandGrowth(u32),
    Reseed(String),
    ResetProgress,
    LightingPreset(String),
    LightingValue(&'static str, u32),
    Biome(String, String),
    /// What new worktrees start from: of one project (an empty base: the general choice again), or in general.
    WorktreeBase(Option<String>, String),
    Harness(String, String, String),
    CharacterHarness(String, String, String),
    RosterEnabled(String, bool),
    Debug(DebugAction),
    /// What the Workshop's Telegram section asks of the bridge.
    Telegram(companion_state::telegram::Action),
    Signal(companion_state::telegram::Action),
}
/// What the Workshop's debug islands section asks of the Hub.
#[derive(Clone)]
pub enum DebugAction {
    Add,
    Clear,
    Remove(u32),
    Locate(u32),
    Change(u32, debug_islands::Change),
}
#[derive(Clone, Default, PartialEq)]
pub struct Data {
    pub quests: Rc<Vec<ObservedQuest>>,
    pub members: Rc<Vec<Member>>,
    pub notices: Rc<Vec<Notice>>,
    /// What each review notice (by id) asks to be decided, read from the submission itself.
    pub reviews: Rc<HashMap<String, Result<String, String>>>,
    pub settings: AppSettings,
    pub busy: std::collections::HashSet<String>,
    /// The locked waifus, by terminal: they cannot be dismissed.
    pub locked: std::collections::HashSet<String>,
    pub requests: HashMap<String, companion_state::types::AskRecord>,
    /// Requests already answered here, by id, and the answer: they wait for the hook to take it.
    pub answered: HashMap<String, String>,
    pub biomes: Vec<(String, String)>,
    pub debug_islands: Vec<debug_islands::Island>,
    pub warnings: Vec<String>,
    pub ready: bool,
    /// The Telegram bridge as the Workshop shows it.
    pub telegram: companion_state::telegram::Status,
    pub signal: companion_state::telegram::Status,
}
#[derive(Clone)]
struct Choice {
    id: String,
    title: String,
}
impl SelectItem for Choice {
    type Value = String;
    fn title(&self) -> SharedString {
        self.title.clone().into()
    }
    fn value(&self) -> &String {
        &self.id
    }
}
#[derive(Clone, serde::Deserialize)]
struct ModelChoice {
    id: String,
    efforts: Vec<String>,
}
#[derive(Clone, serde::Deserialize)]
struct HarnessChoice {
    id: String,
    installed: bool,
    models: Vec<ModelChoice>,
    error: Option<String>,
}

pub struct MenuView {
    #[allow(clippy::type_complexity)]
    selectors: HashMap<String, (String, Entity<SelectState<SearchableVec<Choice>>>)>,
    sliders: HashMap<String, Entity<SliderState>>,
    harness_catalog: Vec<HarnessChoice>,
    custom_models: HashMap<String, Entity<InputState>>,
    /// The branch-name field of each project's worktree base, by project path.
    base_inputs: HashMap<String, Entity<InputState>>,
    /// The snippet form: name, description, text; the name of the snippet being edited; what went wrong.
    snippet_form: Option<(Entity<InputState>, Entity<InputState>, Entity<gpui_component::input::TextareaState>)>,
    snippet_was: Option<String>,
    snippet_error: Option<String>,
    /// A text to put in the snippet form when it is next drawn (Save as snippet in a chat).
    snippet_prefill: Option<String>,
    /// The routine form, made with the section.
    routine_form: Option<routines::Form>,
    /// The Telegram token field, masked; emptied as soon as its token is handed on.
    telegram_token: Option<Entity<InputState>>,
    /// Why the token given was not handed on.
    telegram_hint: Option<String>,
    telegram_forget_armed: bool,
    signal_forget_armed: bool,
    signal_qr: Option<Arc<gpui::RenderImage>>,
    page: Page,
    skin: RpgUi,
    roster: Arc<Roster>,
    data: Data,
    input: Entity<InputState>,
    query: String,
    section: String,
    reset_armed: bool,
    project: String,
    selected: Option<String>,
    signals: Vec<Signal>,
    chapters: Vec<Chapter>,
    width: f32,
    scroll: ScrollHandle,
    details_scroll: ScrollHandle,
    rail_scroll: ScrollHandle,
    /// The pending redraw that moves the signals' ages on.
    age_tick: Option<gpui::Task<()>>,
    focus: FocusHandle,
    launcher: Option<FocusHandle>,
    focus_on_open: bool,
    rail_open: bool,
    renders: usize,
    /// The Quest Board's choice of quests by impact and effort, and its order.
    estimates: companion_state::journal::Estimates,
    /// The arrow keys' map of the page: the Dispatch Hall's columns, or the other pages' controls by where they
    /// are drawn.
    nav: crate::keynav::KeyNav,
    /// When the keyboard last moved on to the next signal by itself: an Enter that follows at once was meant
    /// for the signal before, and is not taken.
    advanced_at: Option<std::time::Instant>,
    /// A control the keyboard was sent to while drawing, to be scrolled into view once it has been drawn.
    reveal_next: Option<crate::keynav::Place>,
    /// The signal the detail column's controls stood for when last drawn.
    nav_signal: Option<String>,
}
impl gpui::EventEmitter<Action> for MenuView {}
impl MenuView {
    pub fn new(page: Page, skin: RpgUi, roster: Arc<Roster>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = match page {
            Page::Board => "Available quests…",
            Page::Dispatch => "Signals, by waifu, project or topic…",
            Page::Library => "Field guide…",
            Page::Workshop => "Settings…",
            Page::Routines => "Routines, by name, waifu or message…",
        };
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        cx.subscribe(&input, |v, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                v.query = v.input.read(cx).value().to_string();
                v.scroll.set_offset(Default::default());
                cx.notify();
            }
            if matches!(ev, InputEvent::PressEnter { shift: false, secondary: false }) {
                if v.page == Page::Board {
                    let first = v
                        .data
                        .quests
                        .iter()
                        .filter(|q| {
                            q.state == v.section
                                && (v.project.is_empty() || q.project == v.project)
                                && v.matches(&format!("{} {} {} {}", q.title, q.summary, q.project, v.name(&q.author)))
                        })
                        .min_by(|a, b| a.project.cmp(&b.project).then_with(|| b.updated.cmp(&a.updated)).then_with(|| a.id.cmp(&b.id)));
                    if let Some(q) = first {
                        cx.emit(Action::Quest(q.id.clone()));
                    }
                } else if v.page == Page::Dispatch
                    && let Some(s) = v.signal_rows().first()
                {
                    v.selected = Some(s.id.clone());
                    v.nav.want(&["detail"]);
                    cx.emit(Action::Highlight(s.member.clone()));
                    cx.emit(Action::Select(s.member.clone(), false));
                    cx.notify();
                }
            }
        })
        .detach();
        if page == Page::Workshop {
            let task = cx
                .background_executor()
                .spawn(async { crate::helpers::run_cli(&crate::ui::repo(), &crate::waifu_home(), "harnesses", &[]) });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |v, cx| {
                    if let Ok(value) = result
                        && let Ok(catalog) = serde_json::from_value(value)
                    {
                        v.harness_catalog = catalog;
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        Self {
            selectors: HashMap::new(),
            sliders: HashMap::new(),
            custom_models: HashMap::new(),
            base_inputs: HashMap::new(),
            snippet_form: None,
            snippet_was: None,
            snippet_error: None,
            snippet_prefill: None,
            routine_form: None,
            telegram_token: None,
            telegram_hint: None,
            telegram_forget_armed: false,
            signal_forget_armed: false,
            signal_qr: None,
            harness_catalog: vec![],
            page,
            skin,
            roster,
            data: Data::default(),
            input,
            query: String::new(),
            reset_armed: false,
            section: match page {
                Page::Board => "open",
                Page::Dispatch => "queue",
                Page::Library => "0",
                Page::Workshop => "graphics",
                Page::Routines => "routines",
            }
            .into(),
            project: String::new(),
            selected: None,
            signals: vec![],
            chapters: chapters(),
            width: 900.,
            scroll: ScrollHandle::new(),
            details_scroll: ScrollHandle::new(),
            rail_scroll: ScrollHandle::new(),
            age_tick: None,
            focus: cx.focus_handle(),
            launcher: None,
            focus_on_open: false,
            rail_open: false,
            estimates: Default::default(),
            nav: Default::default(),
            advanced_at: None,
            reveal_next: None,
            nav_signal: None,
            renders: 0,
        }
    }
    pub fn debug(&self) -> String {
        format!(
            "menu: page={:?} section={} query={:?} selected={:?} signals={} quests={} width={} renders={} scroll={:?} answered={} allow_offered={} rows={} keyboard={:?} telegram=[{}]",
            self.page,
            self.section,
            self.query,
            self.selected,
            self.signal_rows().len(),
            self.data.quests.iter().filter(|q| q.state == self.section).count(),
            self.width,
            self.renders,
            self.scroll.offset(),
            self.data.answered.len(),
            self.selected
                .as_ref()
                .and_then(|id| self.signals.iter().find(|s| &s.id == id))
                .and_then(|s| self.request_of(s))
                .is_some_and(|ask| ask.offers().allow),
            if self.page == Page::Dispatch { self.signal_rows().len() } else { 0 },
            self.nav.held(),
            telegram::summary(&self.data.telegram)
        )
    }
    /// Opens the Snippets section with a new snippet's text filled in, for the user to name it.
    pub fn prefill_snippet(&mut self, text: String, cx: &mut Context<Self>) {
        self.section = "snippets".into();
        self.query.clear();
        self.snippet_was = None;
        self.snippet_error = None;
        self.snippet_prefill = Some(text);
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.focus_on_open = true;
        self.reset_armed = false;
        self.telegram_forget_armed = false;
        self.signal_forget_armed = false;
        // A page opens on its content, not on the rail a small window had swapped in.
        self.rail_open = false;
        cx.notify();
    }
    pub fn restore_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = &self.launcher {
            window.focus(focus, cx);
        }
    }
    pub fn set_data(&mut self, data: Data, width: f32, cx: &mut Context<Self>) {
        if self.data != data || (self.width - width).abs() > 0.5 {
            let changed = self.data.members != data.members || self.data.notices != data.notices || self.data.requests != data.requests;
            if self.data.signal.link_uri != data.signal.link_uri {
                self.signal_qr = signal_setup::qr(&data.signal.link_uri);
            }
            self.data = data;
            self.width = width;
            if changed {
                self.signals = signals(&self.data);
                if self.selected.as_ref().is_some_and(|id| !self.signal_rows().iter().any(|s| &s.id == id)) {
                    // Nothing takes a vanished request's place: an answer button must never end up under
                    // the pointer for a request that was not chosen and read.
                    self.selected = None;
                    cx.emit(Action::Highlight(None));
                }
            }
            if !self.project.is_empty() && !self.projects().contains(&self.project) {
                self.project.clear();
            }
            cx.notify();
        }
    }
    fn name(&self, id: &str) -> String {
        self.roster.characters.get(id).map_or_else(|| id.to_string(), |c| c.name.clone())
    }
    fn matches(&self, value: &str) -> bool {
        matches(&self.query, value)
    }
    /// Whether a block of the Workshop is shown: it belongs to the open section, or a search is on
    /// and finds one of its words.
    fn shows(&self, section: &str, words: &str) -> bool {
        shown(&self.section, &self.query, section, words)
    }
    fn panel(&self) -> Div {
        div().relative().min_w_0().child(self.skin.chrome(Skin::Panel))
    }
    fn card(&self) -> Div {
        div().relative().min_w_0().p(px(16.)).child(self.skin.chrome(Skin::Completion(self.page.theme(), Surface::Card)))
    }
    fn label(&self, text: impl Into<SharedString>) -> Div {
        div().text_size(px(crate::tokens::text::BODY)).text_color(color("textSecondary")).child(text.into())
    }
    fn button(&self, id: impl Into<SharedString>, title: impl Into<SharedString>, action: Action, cx: &Context<Self>) -> Stateful<Div> {
        let (id, title) = (id.into(), title.into());
        let control = self.skin.control(
            id.clone(),
            title.clone(),
            Skin::Completion(self.page.theme(), Surface::Control),
            cx.listener(move |v, _, w, cx| {
                cx.emit(action.clone());
                v.after_decision(&action, w, cx);
            }),
        );
        self.spot(&id, control, cx)
            .min_h(px(crate::controls::DEFAULT))
            .px(px(crate::controls::PAD_X))
            .py(px(crate::controls::PAD_Y))
            .flex()
            .items_center()
            .justify_center()
            .child(div().relative().text_color(color("gold")).child(title))
    }
    /// A square button that shows an icon in place of words; `label` is its tooltip and what a screen
    /// reader says. For the actions that repeat on every waifu, never for a decision (Allow, Approve).
    fn icon_button(
        &self,
        id: impl Into<SharedString>,
        icon: crate::ui::ActionIcon,
        label: impl Into<SharedString>,
        skin: Skin,
        action: Action,
        cx: &Context<Self>,
    ) -> Stateful<Div> {
        let id: SharedString = id.into();
        let control = crate::ui::icon_only(
            self.skin.control(
                id.clone(),
                "",
                skin,
                cx.listener(move |v, _, w, cx| {
                    // The page keeps the keyboard when the button's action takes the button away.
                    v.focus.focus(w, cx);
                    cx.emit(action.clone());
                    v.after_decision(&action, w, cx);
                }),
            ),
            icon,
            label,
        );
        self.spot(&id, control, cx).flex_none().size(px(crate::controls::DEFAULT + 8.))
    }
    /// Puts a control of a page other than the Dispatch Hall in the arrow keys' map, reached by where it is drawn.
    /// The Dispatch Hall places its own, in rows.
    fn spot(&self, id: &str, el: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        if self.page == Page::Dispatch {
            return el;
        }
        self.nav.attach(crate::keynav::FREE, id, el.relative(), cx)
    }
    /// Puts a control in a row of its own in a column of the arrow keys' map, on the page that has one.
    fn navigable(&self, tag: &'static str, id: &str, home: bool, el: Stateful<Div>, cx: &Context<Self>) -> Stateful<Div> {
        if self.page != Page::Dispatch {
            return self.spot(id, el, cx);
        }
        self.nav.row(tag);
        if home {
            self.nav.home(tag, id);
        }
        self.nav.attach(tag, id, el.relative(), cx)
    }
    /// Scrolls what holds the keyboard's control so that all of it shows, or as much of its top as fits.
    fn reveal(&self, (tag, id): &crate::keynav::Place) {
        if *tag == crate::keynav::FREE || *tag == "rail" {
            self.nav.reveal_in(id, &[&self.scroll, &self.rail_scroll]);
            return;
        }
        let handle = match (*tag, self.width >= 1000.) {
            ("list", true) => &self.scroll,
            ("detail", true) => &self.details_scroll,
            ("list" | "detail", false) => &self.scroll,
            _ => return,
        };
        self.nav.reveal(id, handle);
    }
    /// The arrow keys' columns: the Dispatch Hall's three, or one whose controls are reached by where they are.
    fn nav_columns(&self) -> &'static [&'static str] {
        if self.page == Page::Dispatch { &["rail", "list", "detail"] } else { &[crate::keynav::FREE] }
    }
    fn projects(&self) -> Vec<String> {
        let mut p: Vec<_> = match self.page {
            Page::Board => self.data.quests.iter().map(|q| q.project.clone()).collect(),
            Page::Workshop => self.data.members.iter().map(|m| m.project.clone()).collect(),
            _ => self.data.members.iter().map(|m| m.project.clone()).chain(self.data.notices.iter().map(|n| n.project.clone())).collect(),
        };
        p.retain(|p| !p.is_empty());
        p.sort();
        p.dedup();
        p
    }
    fn choices(&self) -> Vec<(String, String)> {
        match self.page {
            Page::Board => vec![
                ("open".into(), format!("Available · {}", self.data.quests.iter().filter(|q| q.state == "open").count())),
                ("failed".into(), format!("Retry · {}", self.data.quests.iter().filter(|q| q.state == "failed").count())),
            ],
            Page::Dispatch => [("queue", "Review queue"), ("log", "Log")]
                .map(|(key, label)| (key.into(), format!("{label} · {}", self.signals.iter().filter(|s| s.kind == key).count())))
                .to_vec(),
            Page::Library => self.chapters.iter().enumerate().map(|(i, c)| (i.to_string(), c.title.to_string())).collect(),
            Page::Workshop => vec![
                ("companions".into(), "Waifus".into()),
                ("memories".into(), "Personal memories".into()),
                ("graphics".into(), "World rendering".into()),
                ("lighting".into(), "Light & atmosphere".into()),
                ("accessibility".into(), "Accessibility".into()),
                ("allocation".into(), "Memory & processor".into()),
                ("snippets".into(), "Snippets".into()),
                ("projects".into(), "Projects & biomes".into()),
                ("telegram".into(), "Telegram".into()),
                ("signal".into(), "Signal".into()),
                ("metaprogression".into(), "Metaprogression".into()),
                ("debug".into(), "Debug islands".into()),
            ],
            Page::Routines => vec![(
                "routines".into(),
                format!("All routines · {}", companion_state::routines::read(&companion_state::waifu_home()).map_or(0, |r| r.len())),
            )],
        }
    }
    fn rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut content = div().relative().flex().flex_col().gap(px(crate::tokens::space::S)).child(div().text_color(color("gold")).child(
            match self.page {
                Page::Board => "Quests",
                Page::Dispatch => "Signals",
                Page::Library => "Contents",
                Page::Workshop => "Configuration",
                Page::Routines => "Routines",
            },
        ));
        for (key, title) in self.choices() {
            let selected = self.section == key;
            let mark = crate::probe::mark(&format!("menu-section-{key}"));
            let id = format!("menu-section-{key}");
            content = content.child(
                self.navigable(
                    "rail",
                    &id,
                    selected && self.project.is_empty(),
                    self.skin
                        .control(
                            format!("menu-section-{key}"),
                            title.clone(),
                            Skin::Completion(self.page.theme(), if selected { Surface::Selected } else { Surface::Card }),
                            cx.listener(move |v, _, window, cx| {
                                v.section = key.clone();
                                if v.page == Page::Library {
                                    v.query.clear();
                                    v.input.update(cx, |s, cx| s.set_value("", window, cx));
                                }
                                v.selected = None;
                                v.rail_open = false;
                                v.scroll.set_offset(Default::default());
                                cx.emit(Action::Highlight(None));
                                cx.notify();
                            }),
                        )
                        .p(px(12.))
                        .pl(px(28.))
                        .child(div().relative().text_size(px(crate::tokens::text::EMPHASIS)).child(title))
                        .children(mark),
                    cx,
                ),
            );
        }
        if matches!(self.page, Page::Board | Page::Dispatch) {
            content = content.child(div().mt(px(16.)).text_color(color("gold")).child("Projects"));
            for project in std::iter::once(String::new()).chain(self.projects()) {
                // A project says how many of the chosen section's rows are its own; none is said by nothing at all.
                let own = match self.page {
                    Page::Board => self.data.quests.iter().filter(|q| q.state == self.section && q.project == project).count(),
                    _ => self.signals.iter().filter(|s| s.kind == self.section && s.project == project).count(),
                };
                let title = if project.is_empty() {
                    "All projects".to_string()
                } else if own == 0 {
                    basename(&project).to_string()
                } else {
                    format!("{} · {own}", basename(&project))
                };
                let selected = self.project == project;
                let id = format!("menu-project-{project}");
                content = content.child(
                    self.navigable(
                        "rail",
                        &id,
                        selected && !project.is_empty(),
                        self.skin
                            .control(
                                id.clone(),
                                title.clone(),
                                Skin::Completion(self.page.theme(), if selected { Surface::Selected } else { Surface::Card }),
                                cx.listener(move |v, _, _, cx| {
                                    v.project = project.clone();
                                    v.rail_open = false;
                                    v.selected = None;
                                    v.scroll.set_offset(Default::default());
                                    cx.emit(Action::Highlight(None));
                                    cx.notify();
                                }),
                            )
                            .p(px(12.))
                            .pl(px(28.))
                            .child(div().relative().line_clamp(2).text_ellipsis().child(title)),
                        cx,
                    ),
                );
            }
        }
        self.panel()
            .p(px(16.))
            .h_full()
            .child(
                div()
                    .id("menu-rail-scroll")
                    .track_scroll(&self.rail_scroll)
                    .relative()
                    .h_full()
                    .overflow_y_scroll()
                    .vertical_scrollbar(&self.rail_scroll)
                    .child(content),
            )
            .into_any_element()
    }
    fn empty(&self, title: &str, body: &str) -> AnyElement {
        self.panel()
            .p(px(24.))
            .child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::M))
                    .child(
                        div()
                            .font_family(crate::tokens::HEADING_FONT)
                            .text_size(px(crate::tokens::text::PANEL))
                            .text_color(color("gold"))
                            .child(title.to_string()),
                    )
                    .child(self.label(body.to_string())),
            )
            .into_any_element()
    }
}
fn matches(query: &str, value: &str) -> bool {
    let value = value.to_lowercase();
    query.split_whitespace().all(|q| value.contains(&q.to_lowercase()))
}

fn shown(open: &str, query: &str, section: &str, words: &str) -> bool {
    if searching(query) { matches(query, words) } else { open == section }
}

/// Whether the search field holds a search: spaces alone are none.
fn searching(query: &str) -> bool {
    !query.trim().is_empty()
}

impl gpui::Render for MenuView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        self.skin.begin();
        self.nav.begin(self.nav_columns());
        // Drawn last time: now it can be scrolled to.
        if let Some(to) = self.reveal_next.take() {
            self.reveal(&to);
        }
        // The detail's buttons stand for another signal: where the keyboard was among them means nothing now.
        if self.nav_signal != self.selected {
            self.nav_signal = self.selected.clone();
            self.nav.forget("detail");
        }
        // The Dispatch Hall opens with the keyboard on its first signal (or the one chosen before); a page
        // without one, on its search.
        let mut opening = false;
        if self.focus_on_open {
            self.focus_on_open = false;
            self.launcher = window.focused(cx);
            window.focus(&self.focus, cx);
            if self.page == Page::Dispatch {
                self.nav.want(&["list"]);
                opening = true;
            } else if self.page != Page::Workshop {
                self.input.update(cx, |s, cx| s.focus(window, cx));
            }
        }
        let wide = self.width >= 900.;
        let mut header = div().flex_none().flex().gap(px(crate::tokens::space::S)).items_center();
        if !wide {
            header = header.child(self.skin.button(
                "menu-filters",
                if self.rail_open { "Back" } else { "Browse" },
                cx.listener(|v, _, _, cx| {
                    v.rail_open = !v.rail_open;
                    cx.notify();
                }),
            ));
        }
        let search_focused = self.input.read(cx).focus_handle(cx).is_focused(window);
        header = header.child(
            div().flex_1().min_w_0().child(
                self.skin
                    .panel()
                    .id("menu-search-frame")
                    .capture_any_mouse_down(cx.listener(|v, _, window, cx| {
                        v.input.update(cx, |input, cx| input.focus(window, cx));
                    }))
                    .border_1()
                    .border_color(if search_focused { color("goldHighlight") } else { gpui::transparent_black().into() })
                    .on_mouse_down(
                        gpui::MouseButton::Left,
                        cx.listener(|v, _, window, cx| {
                            v.input.update(cx, |input, cx| input.focus(window, cx));
                            cx.stop_propagation();
                        }),
                    )
                    .child(
                        Input::new(&self.input)
                            .appearance(false)
                            .bordered(false)
                            // The magnifier says what the field is for, as on the Quest Board; words here would
                            // read as part of the placeholder beside them.
                            .prefix(div().flex_none().pr(px(4.)).child(self.skin.icon("search_16.png"))),
                    ),
            ),
        );
        let mut right = div().flex_1().min_w_0().min_h_0().flex().flex_col().gap(px(crate::tokens::space::M)).child(header);
        for warning in &self.data.warnings {
            right = right.child(div().text_color(color("failed")).child(warning.clone()));
        }
        let content = match self.page {
            Page::Board => self.board(cx),
            Page::Dispatch => self.dispatch(cx),
            Page::Library => self.library(cx),
            Page::Workshop => self.workshop(window, cx),
            Page::Routines => self.workshop_routines(div().flex().flex_col(), window, cx).into_any_element(),
        };
        right = right.child(if self.page == Page::Dispatch && self.width >= 1000. {
            div().flex_1().min_h_0().min_w_0().child(content).into_any_element()
        } else {
            div()
                .id("menu-content-scroll")
                .track_scroll(&self.scroll)
                .flex_1()
                .min_h_0()
                .min_w_0()
                .overflow_y_scroll()
                .vertical_scrollbar(&self.scroll)
                .when(!self.data.ready && matches!(self.page, Page::Board | Page::Dispatch), |d| {
                    d.child(self.label(companion_hub::copy::CONNECTING))
                })
                .child(content)
                .into_any_element()
        });
        let mut body = div().flex_1().min_h_0().min_w_0().flex().gap(px(crate::tokens::space::L));
        if wide {
            body = body.child(div().w(px(224.)).h_full().flex_none().child(self.rail(cx)));
        }
        body = body.child(right);
        if self.rail_open && !wide {
            // Only the rail is drawn: only it takes the keyboard.
            self.nav.begin(self.nav_columns());
            body = div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::S))
                .child(self.skin.button(
                    "menu-browse-close",
                    "Back to content",
                    cx.listener(|v, _, _, cx| {
                        v.rail_open = false;
                        cx.notify();
                    }),
                ))
                .child(div().flex_1().min_h_0().child(self.rail(cx)));
        }
        let ended = self.nav.end(window, cx);
        if let Some(to) = ended.moved {
            self.reveal_next = Some(to);
            cx.notify();
        }
        if opening && !ended.found {
            self.input.update(cx, |s, cx| s.focus(window, cx));
        } else if ended.lost {
            // Nothing is left where the keyboard was: the page keeps it, so that Esc and the arrows still work.
            window.focus(&self.focus, cx);
        }
        div()
            .id("completion-menu")
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .text_color(color("textPrimary"))
            .text_size(px(crate::tokens::text::EMPHASIS))
            // Enter held down, or pressed again just as the next signal opened by itself, was meant for the one
            // before: it decides nothing here.
            .capture_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, _, cx| {
                let recent = v.advanced_at.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(400));
                if v.page == Page::Dispatch && matches!(ev.keystroke.key.as_str(), "enter" | "space") && (ev.is_held || recent) {
                    cx.stop_propagation();
                }
            }))
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| {
                let key = ev.keystroke.key.as_str();
                if !ev.keystroke.modifiers.modified() {
                    let in_search = v.input.read(cx).focus_handle(cx).is_focused(window);
                    let dispatch = v.page == Page::Dispatch;
                    if let Some(dir) = crate::keynav::Dir::of(key) {
                        let from = v.nav.focused(window);
                        let to = v.nav.key(dir, window, cx).or_else(|| match dir {
                            // From the search field, Down goes into the list (on another page, to its first
                            // control).
                            crate::keynav::Dir::Down if in_search => {
                                v.nav.go(if dispatch { "list" } else { crate::keynav::FREE }, window, cx)
                            }
                            // The page itself has the keyboard (a button it was on went): back to the open
                            // signal, or the list.
                            _ if from.is_none() && v.focus.is_focused(window) && dispatch => v
                                .nav
                                .go(if v.selected.is_some() { "detail" } else { "list" }, window, cx)
                                .or_else(|| v.nav.go("rail", window, cx)),
                            _ if from.is_none() && v.focus.is_focused(window) => v.nav.go(crate::keynav::FREE, window, cx),
                            _ => None,
                        });
                        if let Some(to) = to {
                            v.reveal(&to);
                            cx.notify();
                            cx.stop_propagation();
                            return;
                        }
                        // Up from the top of the list (of the page, elsewhere) goes to the search field.
                        if dir == crate::keynav::Dir::Up && from.is_some_and(|(tag, _)| tag == "list" || tag == crate::keynav::FREE) {
                            v.input.update(cx, |s, cx| s.focus(window, cx));
                            cx.stop_propagation();
                            return;
                        }
                    }
                    // "/" and the page keys belong to a text field that has the keyboard (a branch name, a model).
                    let on_page = v.focus.is_focused(window) || v.nav.focused(window).is_some();
                    if key == "/" && !in_search && on_page {
                        v.input.update(cx, |s, cx| s.focus(window, cx));
                        cx.stop_propagation();
                        return;
                    }
                    // Page Up and Page Down scroll the page's content (a chapter of the Library, the quests).
                    if matches!(key, "pageup" | "pagedown") && !dispatch && on_page {
                        crate::keynav::page(&v.scroll, key == "pagedown");
                        cx.notify();
                        cx.stop_propagation();
                        return;
                    }
                }
                if key == "escape" {
                    // An open signal closes first, and the keyboard goes back to its row.
                    if v.page == Page::Dispatch
                        && !v.rail_open
                        && let Some(id) = v.selected.clone().filter(|id| v.signal_rows().iter().any(|s| &s.id == id))
                    {
                        v.selected = None;
                        v.nav.want(&[format!("signal-{id}").as_str(), "list"]);
                        cx.emit(Action::Highlight(None));
                        cx.emit(Action::Select(None, false));
                        cx.notify();
                        cx.stop_propagation();
                        return;
                    }
                    if v.rail_open {
                        v.rail_open = false;
                        cx.notify();
                    } else {
                        if let Some(f) = &v.launcher {
                            window.focus(f, cx);
                        }
                        cx.emit(Action::Close);
                    }
                    cx.stop_propagation();
                }
            }))
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::workshop::{accessibility_effect, apply_additive_toggle, set_worktree_base};
    use super::*;
    use companion_state::settings::{BASE_DEFAULT, BASE_HEAD};

    #[test]
    fn a_worktree_base_is_general_or_a_projects_own_and_never_what_git_could_misread() {
        let mut s = AppSettings::default();
        set_worktree_base(&mut s, None, BASE_HEAD).unwrap();
        set_worktree_base(&mut s, Some("/p"), "origin/release").unwrap();
        assert_eq!((s.worktree_base_for("/p"), s.worktree_base_for("/q")), ("origin/release", BASE_HEAD));
        assert!(set_worktree_base(&mut s, Some("/p"), "--upload-pack=x").is_err());
        assert_eq!(s.worktree_base_for("/p"), "origin/release", "a refused name changes nothing");
        set_worktree_base(&mut s, Some("/p"), "").unwrap();
        assert_eq!(s.worktree_base_for("/p"), BASE_HEAD, "an empty choice follows the general one again");
        set_worktree_base(&mut s, None, "release").unwrap();
        assert_eq!(s.worktree_base, BASE_DEFAULT, "the general base is one of the two rules");
    }

    #[test]
    fn additive_visual_controls_preserve_legacy_storage() {
        let mut s = AppSettings::default();
        for on in [false, true] {
            for key in ["background-motion", "local-lights", "animated-lighting"] {
                assert!(apply_additive_toggle(&mut s, key, on));
            }
            assert_eq!(s.static_background, !on);
            assert_eq!(s.lighting.ambient_only, !on);
            assert_eq!(s.lighting.frozen, !on);
        }
        assert!(!apply_additive_toggle(&mut s, "weather", false));
    }
    #[test]
    fn accessibility_effects_explain_overrides_without_changing_preferences() {
        let mut s = AppSettings::default();
        assert!(accessibility_effect("particles", &s, false).is_empty());
        s.reduced_motion = true;
        assert!(accessibility_effect("Particle density", &s, false).contains("effect paused"));
        assert!(accessibility_effect("background-motion", &s, false).contains("held still"));
        assert!(accessibility_effect("Ambient brightness", &s, false).is_empty());
        assert!(accessibility_effect("reduced-motion", &s, false).is_empty());
        s.reduced_motion = false;
        assert!(accessibility_effect("weather", &s, true).contains("System reduced motion"));
        assert!(accessibility_effect("particles", &s, true).is_empty());
        s.pause_unfocused = true;
        assert!(accessibility_effect("ambient-life", &s, false).contains("unfocused"));
    }
    #[test]
    fn the_workshop_shows_the_open_section_or_what_a_search_finds() {
        // No search: the open section's blocks, whatever their words.
        assert!(shown("graphics", "", "graphics", "particle density"));
        assert!(!shown("graphics", "", "lighting", "lighting atmosphere day night"));
        // A search: what it finds, in whatever section; every word has to be there, in any case.
        assert!(shown("graphics", "night", "lighting", "lighting atmosphere day night"));
        assert!(shown("graphics", "NIGHT day", "lighting", "lighting atmosphere day night"));
        assert!(!shown("lighting", "night rain", "lighting", "lighting atmosphere day night"));
        assert!(!shown("graphics", "night", "graphics", "particle density"), "not found, though in the open section");
        // Spaces alone are no search: the open section is shown as without one.
        assert!(shown("graphics", "  ", "graphics", "particle density"));
        assert!(!shown("graphics", "  ", "lighting", "lighting atmosphere day night"));
        // For `matches` itself, no words to look for find everything.
        assert!(matches("", "anything"));
        assert!(matches("  ", "anything"));
    }
    fn member(spawn: &str, state: &str) -> Member {
        Member {
            terminal: "t1".into(),
            spawn: spawn.into(),
            character: "mina".into(),
            state: Some(state.into()),
            news: false,
            project: "/p".into(),
            worktree: "/p/w".into(),
            name: "work".into(),
            parent: String::new(),
            agent: "codex".into(),
        }
    }
    fn notice(spawn: &str) -> Notice {
        Notice {
            id: "notice-1".into(),
            ts: 1,
            updated: 1,
            terminal: "t1".into(),
            spawn: spawn.into(),
            character: "mina".into(),
            agent: "codex".into(),
            project: "/p".into(),
            worktree: "/p/w".into(),
            kind: "done".into(),
            title: "Report ready".into(),
            body: "All done".into(),
            url: String::new(),
            key: String::new(),
            state: "unread".into(),
        }
    }
    #[test]
    fn signals_keep_reports_separate_from_actual_waits_and_deduplicate_notices() {
        let n = notice("s1");
        let data = Data { members: Rc::new(vec![member("s1", "blocked")]), notices: Rc::new(vec![n.clone(), n]), ..Data::default() };
        let rows = signals(&data);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].kind, "queue");
        assert_eq!(rows[1].kind, "log", "a plain report is not something to act on");
        let mut pr = notice("s1");
        pr.kind = "pr".into();
        let mut quest = notice("s1");
        (quest.id, quest.key) = ("q".into(), "quest:1".into());
        let mut failed = member("s2", "error");
        failed.terminal = "t9".into();
        let acted_on = Data { members: Rc::new(vec![failed]), notices: Rc::new(vec![pr, quest]), ..Data::default() };
        assert!(signals(&acted_on).iter().all(|s| s.kind == "queue"), "an error, a pull request and a quest's result");
        assert!(rows.iter().all(|s| s.member.is_some()));
    }
    #[test]
    fn old_notices_cannot_address_respawned_terminals() {
        let data = Data { members: Rc::new(vec![member("new", "working")]), notices: Rc::new(vec![notice("old")]), ..Data::default() };
        let rows = signals(&data);
        assert_eq!(rows.len(), 1);
        assert!(rows[0].member.is_none());
        let cleared = Data { members: Rc::new(vec![member("new", "idle")]), ..Data::default() };
        assert!(signals(&cleared).is_empty());
    }
    #[test]
    fn pending_requests_use_actual_request_ids_and_ignore_stale_spawns() {
        let request = companion_state::types::AskRecord {
            id: "req-7".into(),
            ts: 7,
            spawn: "current".into(),
            tool: "Read".into(),
            summary: "Read README?".into(),
            detail: None,
            can_always: false,
            request: Some("File:\nREADME".into()),
            partial: false,
            rules: vec![],
            questions: None,
            codex: None,
        };
        let mut data = Data {
            members: Rc::new(vec![member("current", "blocked")]),
            requests: HashMap::from([("t1".into(), request)]),
            ..Data::default()
        };
        let rows = signals(&data);
        assert_eq!(rows[0].id, "request:t1:current:req-7");
        assert!(rows[0].body.contains("Read README?"));
        data.requests.get_mut("t1").unwrap().spawn = "old".into();
        let rows = signals(&data);
        assert_eq!(rows[0].id, "live:t1:current");
        assert!(!rows[0].body.contains("Read README?"));
    }
    #[test]
    fn manual_comes_from_versioned_chapters_with_shortcuts_and_all_harnesses() {
        let chapters = chapters();
        assert_eq!(chapters.len(), 10);
        assert!(chapters.iter().any(|c| c.body.contains("OpenCode") && c.body.contains("Codex")));
        assert!(chapters.iter().any(|c| c.body.contains("Shift+Enter")));
    }
}
