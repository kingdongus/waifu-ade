//! Completion Pack V3: native, retained menus sharing the Journal's RPG renderer.
//! These are projections of existing state. No parallel task or approval store.
use crate::hub::debug_islands;
use crate::rpg::{RpgUi, Skin, Surface, Theme, color};
use companion_chat::extras::Roster;
use companion_hub::world::{Member, basename};
use companion_state::{
    inbox::Notice,
    observe::ObservedQuest,
    settings::{AppSettings, BASE_DEFAULT, BASE_HEAD, valid_base},
};
use gpui::Focusable;
use gpui::{AnyElement, Context, Div, Entity, FocusHandle, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px};
use gpui_component::{
    IndexPath,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement,
    select::{Select, SelectEvent, SelectItem, SelectState},
    slider::{Slider, SliderEvent, SliderState},
    switch::Switch,
    text::TextView,
};
use std::{collections::HashMap, rc::Rc, sync::Arc};

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum Page {
    Board,
    Dispatch,
    Library,
    Workshop,
}
impl Page {
    pub const ALL: [Self; 4] = [Self::Board, Self::Dispatch, Self::Library, Self::Workshop];
    pub fn theme(self) -> Theme {
        match self {
            Self::Board => Theme::Questboard,
            Self::Dispatch => Theme::Dispatch,
            Self::Library => Theme::Library,
            Self::Workshop => Theme::Workshop,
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
    Rest(Member),
    DismissMember(Member),
    Notice(Notice),
    Dismiss(String),
    /// The user's decision on what a notice submits for review: approve it, or reject it.
    Review(Notice, bool),
    Link(String),
    Locate(Member),
    Highlight(Option<Member>),
    Toggle(&'static str, bool),
    Density(u32),
    WeatherIntensity(u32),
    WeatherFrequency(u32),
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
    pub children: Vec<companion_state::observe::ChildRow>,
    pub busy: std::collections::HashSet<String>,
    pub requests: HashMap<String, companion_state::types::AskRecord>,
    pub biomes: Vec<(String, String)>,
    pub debug_islands: Vec<debug_islands::Island>,
    pub warnings: Vec<String>,
    pub ready: bool,
}
#[derive(Clone, PartialEq)]
struct Signal {
    id: String,
    title: String,
    body: String,
    kind: &'static str,
    member: Option<Member>,
    notice: Option<Notice>,
    project: String,
    character: String,
}
/// Live waits are authoritative. A notice is a message, never an inferred approval.
/// Session keys include spawn IDs so a reused terminal cannot inherit old actions.
fn signals(data: &Data) -> Vec<Signal> {
    let mut rows = Vec::new();
    for m in data.members.iter().filter(|m| matches!(m.state.as_deref(), Some("blocked" | "error"))) {
        let error = m.state.as_deref() == Some("error");
        rows.push(Signal {
            id: format!("live:{}", m.key()),
            title: if error { "Session needs checking" } else { "Waiting for your input" }.into(),
            body: if error {
                "Open the originating session to inspect its error and decide what to do next."
            } else {
                "This harness is waiting. Open its chat or terminal to inspect and answer the actual request."
            }
            .into(),
            kind: if error { "errors" } else { "attention" },
            member: Some(m.clone()),
            notice: None,
            project: m.project.clone(),
            character: m.character.clone(),
        });
    }
    for n in data.notices.iter().filter(|n| n.state != "dismissed") {
        if rows.iter().any(|r| r.id == format!("notice:{}", n.id)) {
            continue;
        }
        let live = data.members.iter().find(|m| m.terminal == n.terminal && m.spawn == n.spawn).cloned();
        rows.push(Signal {
            id: format!("notice:{}", n.id),
            title: n.title.clone(),
            body: n.body.clone(),
            kind: if n.needs_attention() { "attention" } else { "updates" },
            member: live,
            notice: Some(n.clone()),
            project: n.project.clone(),
            character: n.character.clone(),
        });
    }
    for row in &mut rows {
        if let Some(m) = &row.member
            && row.notice.is_none()
            && let Some(ask) = data.requests.get(&m.terminal).filter(|a| a.spawn == m.spawn)
        {
            row.id = format!("request:{}:{}", m.key(), ask.id);
            row.title =
                if ask.questions.is_some() { "Question from harness".into() } else { format!("Approval requested · {}", ask.tool) };
            row.body = format!("{}\n\n{}", ask.summary, ask.detail.as_deref().unwrap_or(""));
        }
    }
    rows
}
struct Chapter {
    title: &'static str,
    body: &'static str,
}
fn chapters() -> Vec<Chapter> {
    include_str!("../../../../docs/RUST-MANUAL.md")
        .split("\n## ")
        .skip(1)
        .filter_map(|s| {
            let (title, body) = s.split_once('\n')?;
            Some(Chapter { title, body: body.trim() })
        })
        .collect()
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
    selectors: HashMap<String, (String, Entity<SelectState<Vec<Choice>>>)>,
    sliders: HashMap<String, Entity<SliderState>>,
    harness_catalog: Vec<HarnessChoice>,
    custom_models: HashMap<String, Entity<InputState>>,
    /// The branch-name field of each project's worktree base, by project path.
    base_inputs: HashMap<String, Entity<InputState>>,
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
    focus: FocusHandle,
    launcher: Option<FocusHandle>,
    focus_on_open: bool,
    rail_open: bool,
    renders: usize,
}
impl gpui::EventEmitter<Action> for MenuView {}
impl MenuView {
    pub fn new(page: Page, skin: RpgUi, roster: Arc<Roster>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let placeholder = match page {
            Page::Board => "Available quests…",
            Page::Dispatch => "Waifus or signals…",
            Page::Library => "Field guide…",
            Page::Workshop => "Settings…",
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
                    cx.emit(Action::Highlight(s.member.clone()));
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
                Page::Dispatch => "attention",
                Page::Library => "0",
                Page::Workshop => "graphics",
            }
            .into(),
            project: String::new(),
            selected: None,
            signals: vec![],
            chapters: chapters(),
            width: 900.,
            scroll: ScrollHandle::new(),
            details_scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            launcher: None,
            focus_on_open: false,
            rail_open: false,
            renders: 0,
        }
    }
    pub fn debug(&self) -> String {
        format!(
            "menu: page={:?} section={} query={:?} selected={:?} signals={} quests={} width={} renders={} scroll={:?}",
            self.page,
            self.section,
            self.query,
            self.selected,
            self.signal_rows().len(),
            self.data.quests.iter().filter(|q| q.state == self.section).count(),
            self.width,
            self.renders,
            self.scroll.offset()
        )
    }
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.focus_on_open = true;
        self.reset_armed = false;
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
            self.data = data;
            self.width = width;
            if changed {
                self.signals = signals(&self.data);
                if self.selected.as_ref().is_some_and(|id| !self.signal_rows().iter().any(|s| &s.id == id)) {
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
    fn accessibility_card(&self, key: &str, settings: &AppSettings, system_reduced: bool) -> Div {
        let card = self.card();
        if accessibility_effect(key, settings, system_reduced).is_empty() { card } else { card.border_1().border_color(color("gold")) }
    }
    fn accessibility_notice(&self, key: &str, settings: &AppSettings, system_reduced: bool) -> Div {
        let notice = accessibility_effect(key, settings, system_reduced);
        if notice.is_empty() { div() } else { div().relative().text_size(px(12.)).text_color(color("gold")).child(format!("⚑ {notice}")) }
    }
    fn label(&self, text: impl Into<SharedString>) -> Div {
        div().text_size(px(13.)).text_color(color("textSecondary")).child(text.into())
    }
    fn button(&self, id: impl Into<SharedString>, title: impl Into<SharedString>, action: Action, cx: &Context<Self>) -> Stateful<Div> {
        let title = title.into();
        self.skin
            .control(
                id,
                title.clone(),
                Skin::Completion(self.page.theme(), Surface::Control),
                cx.listener(move |_, _, _, cx| cx.emit(action.clone())),
            )
            .px(px(12.))
            .py(px(10.))
            .flex()
            .items_center()
            .justify_center()
            .child(div().relative().text_color(color("gold")).child(title))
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
            Page::Dispatch => {
                [("attention", "Needs attention"), ("updates", "Updates"), ("errors", "Errors"), ("terminals", "All terminals")]
                    .map(|(key, label)| {
                        (
                            key.into(),
                            format!(
                                "{label} · {}",
                                if key == "terminals" {
                                    self.data.members.len()
                                } else {
                                    self.signals.iter().filter(|s| s.kind == key).count()
                                }
                            ),
                        )
                    })
                    .to_vec()
            }
            Page::Library => self.chapters.iter().enumerate().map(|(i, c)| (i.to_string(), c.title.to_string())).collect(),
            Page::Workshop => vec![
                ("companions".into(), "Waifus".into()),
                ("memories".into(), "Personal memories".into()),
                ("graphics".into(), "World rendering".into()),
                ("lighting".into(), "Light & atmosphere".into()),
                ("accessibility".into(), "Accessibility".into()),
                ("projects".into(), "Projects & biomes".into()),
                ("metaprogression".into(), "Metaprogression".into()),
                ("debug".into(), "Debug islands".into()),
            ],
        }
    }
    fn rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut content = div().relative().flex().flex_col().gap(px(8.)).child(div().text_color(color("gold")).child(match self.page {
            Page::Board => "Quests",
            Page::Dispatch => "Signal inbox",
            Page::Library => "Contents",
            Page::Workshop => "Configuration",
        }));
        for (key, title) in self.choices() {
            let selected = self.section == key;
            let mark = crate::probe::mark(&format!("menu-section-{key}"));
            content = content.child(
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
                    .child(div().relative().text_size(px(14.)).child(title))
                    .children(mark),
            );
        }
        if matches!(self.page, Page::Board | Page::Dispatch) {
            content = content.child(div().mt(px(16.)).text_color(color("gold")).child("Projects"));
            for project in std::iter::once(String::new()).chain(self.projects()) {
                let title = if project.is_empty() { "All projects".to_string() } else { basename(&project).to_string() };
                let selected = self.project == project;
                content = content.child(
                    self.skin
                        .control(
                            format!("menu-project-{project}"),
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
                );
            }
        }
        self.panel()
            .p(px(16.))
            .h_full()
            .child(div().id("menu-rail-scroll").relative().h_full().overflow_y_scrollbar().child(content))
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
                    .gap(px(12.))
                    .child(div().font_family("Georgia").text_size(px(24.)).text_color(color("gold")).child(title.to_string()))
                    .child(self.label(body.to_string())),
            )
            .into_any_element()
    }
    fn board(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut quests: Vec<_> = self
            .data
            .quests
            .iter()
            .filter(|q| {
                q.state == self.section
                    && (self.project.is_empty() || q.project == self.project)
                    && self.matches(&format!("{} {} {} {}", q.title, q.summary, q.project, self.name(&q.author)))
            })
            .collect();
        quests.sort_by(|a, b| a.project.cmp(&b.project).then_with(|| b.updated.cmp(&a.updated)).then_with(|| a.id.cmp(&b.id)));
        let mut root = div().flex().flex_col().gap(px(16.)).child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1().font_family("Georgia").text_size(px(22.)).text_color(color("gold")).child(format!(
                    "{} {}",
                    quests.len(),
                    match (self.section == "failed", quests.len() == 1) {
                        (true, true) => "quest to retry",
                        (true, false) => "quests to retry",
                        (false, true) => "available quest",
                        (false, false) => "available quests",
                    }
                )))
                .child(self.button("board-journal", "Full quest journal", Action::Journal, cx)),
        );
        if quests.is_empty() {
            return root
                .child(self.empty(
                    if !searching(&self.query) && self.project.is_empty() { "No available quests" } else { "No matching quests" },
                    "Ask a waifu to post a quest, or try another filter. Direct terminal work is always available.",
                ))
                .into_any_element();
        }
        let content_w = self.width - if self.width >= 900. { 240. } else { 0. };
        let columns = if content_w >= 660. { 2 } else { 1 };
        let w = (content_w - 24. - 16. * (columns - 1) as f32) / columns as f32;
        for chunk in quests.chunks(columns) {
            let mut row = div().flex().flex_none().gap(px(16.));
            for q in chunk {
                let action = q.id.clone();
                let card = self
                    .skin
                    .control(
                        format!("board-{}", q.id),
                        format!("Inspect quest: {}", q.title),
                        Skin::Completion(Theme::Questboard, Surface::Card),
                        cx.listener(move |_, _, _, cx| cx.emit(Action::Quest(action.clone()))),
                    )
                    .p(px(16.))
                    .w(px(w))
                    .h(px(254.))
                    .child(
                        div()
                            .relative()
                            .h_full()
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(
                                div().flex().gap(px(8.)).child(self.skin.art("completion/icons/quest_gold_16.png", 16.)).child(
                                    div()
                                        .min_w_0()
                                        .flex_1()
                                        .text_size(px(17.))
                                        .text_color(color("gold"))
                                        .line_clamp(2)
                                        .text_ellipsis()
                                        .child(q.title.clone()),
                                ),
                            )
                            .child(self.label(basename(&q.project).to_string()))
                            .child(div().text_size(px(14.)).line_clamp(3).text_ellipsis().child(q.summary.clone()))
                            .child(div().flex_1())
                            .child(self.estimates(q))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(8.))
                                    .child(crate::ui::portrait(&crate::ui::repo(), &q.author, "idle", 24., true))
                                    .child(self.label(format!("Posted by {}", self.name(&q.author)))),
                            ),
                    );
                row = row.child(card);
            }
            root = root.child(row);
        }
        root.child(self.label("Accept or assign from the quest details. Running and completed work stays in the full journal."))
            .into_any_element()
    }
    fn estimates(&self, q: &ObservedQuest) -> Div {
        let mut row = div().flex().flex_wrap().gap(px(12.));
        for (key, label, estimate) in [("impact", "Impact", q.impact.as_ref()), ("effort", "Effort", q.effort.as_ref())] {
            let level = companion_state::journal::estimate(estimate);
            let value = level.map_or("unknown".into(), |n| n.to_string());
            row = row.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(gpui::img(crate::ui::repo().join(format!("mod/companion/icons/quest-{key}-{value}.png"))).w(px(24.)).h(px(30.)))
                    .child(self.label(format!("{label} {}", level.map_or("?".into(), |n| format!("{n}/5"))))),
            );
        }
        row
    }
    fn signal_rows(&self) -> Vec<Signal> {
        let rows: Vec<Signal> = if self.section == "terminals" {
            self.data
                .members
                .iter()
                .map(|m| Signal {
                    id: format!("terminal:{}", m.key()),
                    title: companion_hub::world::state_label(m.state.as_deref(), m.news).0.to_string(),
                    body: "Open this live waifu's session, or locate it on its island.".into(),
                    kind: "terminals",
                    member: Some(m.clone()),
                    notice: None,
                    project: m.project.clone(),
                    character: m.character.clone(),
                })
                .collect()
        } else {
            self.signals.iter().filter(|s| s.kind == self.section).cloned().collect()
        };
        rows.into_iter()
            .filter(|s| {
                (self.project.is_empty() || s.project == self.project)
                    && self.matches(&format!("{} {} {} {}", s.title, s.body, s.project, self.name(&s.character)))
            })
            .collect()
    }
    fn dispatch(&self, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.signal_rows();
        let selected = self.selected.as_ref().and_then(|id| rows.iter().find(|s| &s.id == id));
        let mut root = div().flex().flex_col().gap(px(14.)).child(
            div().font_family("Georgia").text_size(px(22.)).text_color(color("gold")).child(format!("Incoming signals · {}", rows.len())),
        );
        if rows.is_empty() {
            return root
                .child(self.empty(
                    "All quiet here",
                    "No signals match this view. Select All terminals to find a live waifu, or Updates for their reports.",
                ))
                .into_any_element();
        }
        let narrow = self.width < 1000.;
        let mut list = div().min_w_0().flex_1().flex().flex_wrap().items_start().gap(px(16.));
        let card_width = crate::party_cards::width((self.width as f64 - if narrow { 80. } else { 560. }).max(180.));
        for s in &rows {
            let id = s.id.clone();
            let repo = crate::ui::repo();
            let mut body = if let Some(m) = &s.member {
                crate::party_cards::live_body(
                    &repo,
                    m,
                    self.data.children.iter().find(|r| r.terminal == m.terminal && r.spawn == m.spawn),
                    &format!("dispatch-{id}"),
                )
            } else {
                div().flex().flex_col().gap(px(12.))
            };
            body = body.child(div().text_size(px(14.)).child(s.title.clone())).child(self.label(basename(&s.project).to_string()));
            let mut footer = div().flex().gap(px(8.));
            if let Some(m) = &s.member
                && !m.terminal.contains('/')
            {
                let rest = m.clone();
                footer = footer.child(
                    self.skin
                        .party_button(
                            format!("dispatch-rest-{id}"),
                            "Rest",
                            cx.listener(move |_, _, _, cx| cx.emit(Action::Rest(rest.clone()))),
                        )
                        .flex_1()
                        .min_h(px(32.))
                        .py(px(4.))
                        .px(px(6.))
                        .text_size(px(14.)),
                );
                let dismiss = m.clone();
                let busy = self.data.busy.contains(&format!("dismiss:{}", m.key()));
                footer = footer.child(
                    self.skin
                        .control(
                            format!("dispatch-dismiss-{id}"),
                            format!("Dismiss {}", self.name(&m.character)),
                            if busy { Skin::PartyActionDisabled } else { Skin::PartyAction },
                            cx.listener(move |v, _, w, cx| {
                                v.focus.focus(w, cx);
                                cx.emit(Action::DismissMember(dismiss.clone()));
                            }),
                        )
                        .flex_1()
                        .min_h(px(32.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(px(14.))
                        .child(if busy { "…" } else { "Dismiss" }),
                );
            }
            let uber = s.member.as_ref().is_some_and(|m| self.data.settings.uber.contains(&m.key()));
            let face = s.member.as_ref().map_or("idle", |m| crate::party_cards::status(m).1);
            let tile = crate::party_cards::card(
                &self.skin,
                &repo,
                format!("signal-{id}"),
                card_width,
                self.name(&s.character),
                self.roster.characters.get(&s.character).map_or(color("gold"), |c| crate::ui::parse_hex(&c.plate)),
                &s.character,
                face,
                uber,
                s.member.as_ref().is_some_and(|m| m.news),
                body,
                footer,
                cx.listener(move |v, _, _, cx| {
                    v.selected = Some(id.clone());
                    v.details_scroll.set_offset(Default::default());
                    cx.emit(Action::Highlight(v.signal_rows().iter().find(|s| s.id == id).and_then(|s| s.member.clone())));
                    cx.notify();
                }),
                cx,
            );
            let hovered_member = s.member.clone();
            list = list.child(tile.on_hover(cx.listener(move |_, hovered, _, cx| {
                cx.emit(Action::Highlight(if *hovered { hovered_member.clone() } else { None }));
            })));
            if narrow && self.selected.as_ref() == Some(&s.id) {
                list = list.child(self.signal_detail(s, cx));
            }
        }
        let mut content = div().flex().gap(px(16.)).when(!narrow, |d| d.flex_1().min_h_0()).child(if narrow {
            list.into_any_element()
        } else {
            div()
                .id("dispatch-list-scroll")
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .vertical_scrollbar(&self.scroll)
                .child(list)
                .into_any_element()
        });
        if !narrow {
            content = content.child(
                div()
                    .id("dispatch-detail-scroll")
                    .w(px(300.))
                    .flex_none()
                    .min_h_0()
                    .h_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.details_scroll)
                    .vertical_scrollbar(&self.details_scroll)
                    .children(selected.map(|s| self.signal_detail(s, cx)))
                    .when(selected.is_none(), |d| {
                        d.child(self.empty("Signal details", "Select a signal to inspect its source and available actions."))
                    }),
            );
        }
        root = root.when(!narrow, |d| d.h_full().min_h_0()).child(content);
        root.into_any_element()
    }
    fn signal_detail(&self, s: &Signal, cx: &mut Context<Self>) -> AnyElement {
        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(div().font_family("Georgia").text_size(px(20.)).text_color(color("gold")).child(s.title.clone()))
            .child(self.label(format!("{} · {}", self.name(&s.character), basename(&s.project))));
        // A submission for review is shown from its own record: the notice's words are its sender's.
        let review = s.notice.as_ref().filter(|n| n.review().is_some()).map(|n| (n, self.data.reviews.get(&n.id)));
        body = match &review {
            Some((n, Some(Ok(what)))) => body
                .child(TextView::markdown(SharedString::from(format!("signal-review-{}", s.id)), what.clone()))
                .child(self.label("Approving applies exactly what is shown here. Nothing else decides it."))
                .child(
                    div()
                        .relative()
                        .flex()
                        .gap(px(12.))
                        .child(self.button("signal-approve", "Approve", Action::Review((*n).clone(), true), cx))
                        .child(self.button("signal-reject", "Reject", Action::Review((*n).clone(), false), cx)),
                ),
            // What cannot be shown cannot be approved; rejecting it removes it from what waits.
            Some((n, Some(Err(why)))) => {
                body.child(self.label(why.clone())).child(self.button("signal-reject", "Reject", Action::Review((*n).clone(), false), cx))
            }
            Some((_, None)) => body.child(self.label("Loading…")),
            None => body.child(TextView::markdown(SharedString::from(format!("signal-body-{}", s.id)), s.body.clone())),
        };
        if let Some(m) = &s.member {
            body = body
                .child(self.label(format!("{} · {}", if m.name.is_empty() { basename(&m.worktree) } else { &m.name }, m.terminal)))
                .children(crate::ui::harness_badge(&m.agent))
                .child(self.button("signal-terminal", "Open originating terminal", Action::Chat(m.clone(), true), cx))
                .child(self.button("signal-chat", "Open chat", Action::Chat(m.clone(), false), cx))
                .child(self.button("signal-locate", "Locate", Action::Locate(m.clone()), cx));
        } else if let Some(n) = &s.notice {
            body = body.child(self.label("This session has ended.")).child(self.button(
                "signal-archive",
                "Find saved conversation",
                Action::Notice(n.clone()),
                cx,
            ));
        }
        if let Some(n) = &s.notice {
            if !n.url.is_empty() {
                body = body.child(self.button("signal-link", "Open linked report", Action::Link(n.url.clone()), cx));
            }
            // A review is cleared by deciding it.
            if review.is_none() {
                body = body.child(self.button("signal-dismiss", "Clear signal", Action::Dismiss(n.id.clone()), cx));
            }
        }
        if s.kind == "attention" && review.is_none() {
            body = body.child(self.label("Answer at the source. Opening this view never grants approval."));
        }
        self.card().child(body).into_any_element()
    }
    fn library(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut root = div().flex().flex_col().gap(px(16.));
        let selected = self.section.parse::<usize>().unwrap_or(0);
        let found: Vec<_> = self
            .chapters
            .iter()
            .enumerate()
            .filter(|(i, c)| if !searching(&self.query) { *i == selected } else { self.matches(&format!("{} {}", c.title, c.body)) })
            .collect();
        if found.is_empty() {
            return self.empty("No matching chapters", "Try a harness name, a shortcut, or a feature such as quests or wildlife.");
        }
        for (i, c) in found {
            root = root.child(
                self.card().child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(16.))
                        .child(div().font_family("Georgia").text_size(px(24.)).text_color(color("gold")).child(c.title))
                        .child(TextView::markdown(SharedString::from(format!("manual-chapter-{i}")), c.body).text_size(px(15.))),
                ),
            );
        }
        if !searching(&self.query) {
            let mut nav = div().flex().flex_wrap().gap(px(10.));
            for (idx, label) in [
                (selected.checked_sub(1), "← Previous chapter"),
                ((selected + 1 < self.chapters.len()).then_some(selected + 1), "Next chapter →"),
            ] {
                if let Some(idx) = idx {
                    nav = nav.child(self.skin.button(
                        format!("chapter-{idx}"),
                        label,
                        cx.listener(move |v, _, _, cx| {
                            v.section = idx.to_string();
                            v.scroll.set_offset(Default::default());
                            cx.notify();
                        }),
                    ));
                }
            }
            root = root.child(nav);
        }
        root.child(self.label("Source: docs/RUST-MANUAL.md · Included with this version of the app.")).into_any_element()
    }
    fn selector(
        &mut self,
        key: String,
        items: Vec<(String, String)>,
        selected: String,
        action: impl Fn(String) -> Action + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let signature = format!("{items:?}:{selected}");
        if !self.selectors.get(&key).is_some_and(|(sig, _)| sig == &signature) {
            let index = items.iter().position(|(id, _)| id == &selected).map(IndexPath::new);
            let choices = items.into_iter().map(|(id, title)| Choice { id, title }).collect::<Vec<_>>();
            let state = cx.new(|cx| SelectState::new(choices, index, window, cx).searchable(true));
            cx.subscribe(&state, move |_, _, event: &SelectEvent<Vec<Choice>>, cx| {
                if let SelectEvent::Confirm(Some(value)) = event {
                    cx.emit(action(value.clone()));
                }
            })
            .detach();
            self.selectors.insert(key.clone(), (signature, state));
        }
        div()
            .relative()
            .w_full()
            .child(Select::new(&self.selectors[&key].1).accessibility_label(key).w_full())
            .child(div().absolute().right(px(10.)).top(px(5.)).text_color(color("gold")).child("▾"))
            .into_any_element()
    }
    fn slider(&mut self, key: &'static str, value: u32, min: f32, max: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let state = self.sliders.entry(key.into()).or_insert_with(|| {
            let state = cx.new(|_| SliderState::new().min(min).max(max).step(5.).default_value(value as f32));
            cx.subscribe(&state, move |_, _, event: &SliderEvent, cx| {
                if let SliderEvent::Change(value) = event {
                    cx.emit(if key == "Particle density" {
                        Action::Density(value.start().round() as u32)
                    } else if key == "Island growth" {
                        Action::IslandGrowth(value.start().round() as u32)
                    } else if key == "Weather cycle duration" {
                        Action::WeatherDuration(value.start().round() as u32)
                    } else if key == "Sky cycle duration" {
                        Action::SkyDuration(value.start().round() as u32)
                    } else if key == "Weather frequency" {
                        Action::WeatherFrequency(value.start().round() as u32)
                    } else if key == "Weather intensity" {
                        Action::WeatherIntensity(value.start().round() as u32)
                    } else {
                        Action::LightingValue("brightness", value.start().round() as u32)
                    });
                }
            })
            .detach();
            state
        });
        if state.read(cx).value().start() != value as f32 {
            state.update(cx, |s, cx| s.set_value(value as f32, window, cx));
        }
        div().w_full().py(px(8.)).child(Slider::new(state).accessibility_label(key)).into_any_element()
    }
    fn workshop(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let s = self.data.settings.clone();
        let mut body = div().flex().flex_col().gap(px(12.));
        // Keep each feature's switches and values together, rather than grouping by widget type.
        let groups: &[(&str, &str, &[&str])] = &[
            ("graphics", "Weather", &["weather", "weather intensity", "weather cycle duration", "weather frequency"]),
            ("graphics", "Clouds and shadows", &["sky-cycles", "sky cycle duration"]),
            ("graphics", "Island appearance", &["lifecycle-effects", "island growth", "particles", "particle density"]),
            ("graphics", "Distant scenery", &["background-depth", "atmospheric-veils", "background-motion"]),
            ("graphics", "Life and activity", &["ambient-life", "combat-visuals", "resonance-flow"]),
            ("lighting", "World lighting", &["lighting", "local-lights", "idle-illumination", "animated-lighting"]),
            ("memories", "Personal memories", &["auto-verify-memories"]),
            ("accessibility", "Motion and power", &["reduced-motion", "pause-unfocused"]),
        ];
        for &(section, title, keys) in groups {
            if !searching(&self.query) && self.section != section {
                continue;
            }
            if !searching(&self.query) {
                body = body.child(div().mt(px(12.)).text_size(px(18.)).text_color(color("gold")).child(title));
            }
            for key in keys {
                body = self.workshop_toggles(body, &s, key, cx);
                body = self.workshop_graphics(body, &s, key, window, cx);
            }
            if section == "lighting" {
                body = self.workshop_lighting(body, &s, window, cx);
            }
        }
        let body = self.workshop_projects(body, &s, window, cx);
        let body = self.workshop_harnesses(body, &s, window, cx);
        let body = self.workshop_roster(body, &s, window, cx);
        let body = self.workshop_debug(body, window, cx);
        let mut body = body;
        if self.shows("metaprogression", "Back to zero reset bestiary kills defeats metaprogression") {
            let mut card = self
                .card()
                .flex()
                .flex_col()
                .gap(px(12.))
                .child(div().text_color(color("gold")).child("Metaprogression"))
                .child(self.label("Back to zero clears all bestiary defeat counts. Waifus, quests, Key Items and settings are kept."));
            if self.reset_armed {
                card = card
                    .child(self.label("Reset all defeat counts? This cannot be undone."))
                    .child(self.button("progress-reset-confirm", "Reset counts to zero", Action::ResetProgress, cx).on_click(cx.listener(
                        |v, _, _, cx| {
                            v.reset_armed = false;
                            cx.notify();
                        },
                    )))
                    .child(crate::panels::button("progress-reset-cancel".into(), "Cancel".into()).on_click(cx.listener(|v, _, _, cx| {
                        v.reset_armed = false;
                        cx.notify();
                    })));
            } else {
                card = card.child(crate::panels::button("progress-reset".into(), "Back to zero".into()).on_click(cx.listener(
                    |v, _, _, cx| {
                        v.reset_armed = true;
                        cx.notify();
                    },
                )));
            }
            body = body.child(card);
        }
        body.child(self.label(if self.section == "debug" {
            "Debug islands are simulations: no sessions behind their waifus, nothing saved, gone when the app restarts."
        } else if self.section == "metaprogression" {
            "Defeat counts are saved across restarts."
        } else if self.section == "memories" {
            "New proposals use this setting immediately. Existing memories keep their verification state."
        } else if self.section == "companions" {
            "Launch preferences are saved across restarts and apply only to new sessions."
        } else {
            "Settings are saved across restarts. Launch preferences apply only to new sessions."
        }))
        .into_any_element()
    }

    /// Render a switch at its position within a feature group.
    fn workshop_toggles(&mut self, mut body: Div, s: &AppSettings, selected: &str, cx: &mut Context<Self>) -> Div {
        let settings = [
            (
                "graphics",
                "lifecycle-effects",
                "Island materialization",
                "Subtle edge traces while islands appear, grow or retire.",
                s.lifecycle_effects,
            ),
            (
                "graphics",
                "sky-cycles",
                "Sky cycles",
                "Cloud banks, distant discoveries, passing shadows and occasional exceptional skies.",
                s.sky_cycles,
            ),
            ("graphics", "weather", "Weather systems", "Island-local weather, independent of waifu activity.", s.weather),
            (
                "graphics",
                "resonance-flow",
                "Resonance flow",
                "Small contributions travel from working islands to the Beacon.",
                s.resonance_flow,
            ),
            (
                "graphics",
                "background-depth",
                "Distant scenery",
                "Ruins, floating fragments and rear mist. Off restores the original background.",
                s.background_depth,
            ),
            (
                "graphics",
                "atmospheric-veils",
                "Atmospheric veils",
                "Soft haze and crossing fog between the distant layers.",
                s.atmospheric_veils,
            ),
            (
                "lighting",
                "idle-illumination",
                "Idle illumination",
                "Additional steady glows on spires, windows and nearby ground.",
                s.idle_illumination,
            ),
            ("graphics", "background-motion", "Background motion", "Animate background drift and camera parallax.", !s.static_background),
            (
                "lighting",
                "lighting",
                "World lighting",
                "Local lights illuminate terrain, scenery and waifus. Turn off to compare the original art.",
                s.lighting.enabled,
            ),
            ("lighting", "local-lights", "Local lights", "Add local light sources to the selected atmosphere.", !s.lighting.ambient_only),
            (
                "lighting",
                "animated-lighting",
                "Animated lighting",
                "Add ambient flicker and smooth transitions between lighting presets.",
                !s.lighting.frozen,
            ),
            (
                "graphics",
                "ambient-life",
                "Ambient wildlife",
                "Decorative critters across all biomes. Waifu activity is unchanged.",
                s.ambient_life,
            ),
            (
                "graphics",
                "combat-visuals",
                "Combat visuals",
                "Illustrate harness activity with encounters. This never starts or stops real work.",
                s.combat_visuals,
            ),
            (
                "memories",
                "auto-verify-memories",
                "Auto-verify new memories",
                "Automatically approve new waifu proposals for future sessions. Existing unverified memories still need review. Waifus can read this setting.",
                s.auto_verify_memories,
            ),
            ("graphics", "particles", "Island particles", "Glowing motes falling from island edges.", s.particles),
            (
                "accessibility",
                "reduced-motion",
                "Reduced motion",
                "Keep scenery, wildlife and combat effects still; show letters at their endpoints.",
                s.reduced_motion,
            ),
            (
                "accessibility",
                "pause-unfocused",
                "Pause the Hub in the background",
                "Save power while another app is focused. Your waifus keep working.",
                s.pause_unfocused,
            ),
        ];
        for (section, key, title, help, on) in settings {
            if key != selected || !self.shows(section, &format!("{title} {help}")) {
                continue;
            }
            let toggle = Switch::new(SharedString::from(format!("setting-{key}")))
                .label(title)
                .checked(on)
                .on_click(cx.listener(move |_, on: &bool, _, cx| cx.emit(Action::Toggle(key, *on))));
            body = body.child(
                self.accessibility_card(key, s, cx.reduce_motion()).child(
                    div()
                        .id(SharedString::from(format!("setting-help-{key}")))
                        .relative()
                        .w_full()
                        .tooltip(move |window, cx| gpui_component::tooltip::Tooltip::new(help).build(window, cx))
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(div().flex_1().min_w_0().child(toggle))
                        .child(self.accessibility_notice(key, s, cx.reduce_motion())),
                ),
            );
        }
        body
    }

    /// The lighting presets and values.
    fn workshop_lighting(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.shows("lighting", "lighting atmosphere day night ambient brightness system clock local time sync") {
            let light = &s.lighting;
            let mut presets = div().flex().flex_wrap().gap(px(8.));
            for (id, title) in [("morning", "Morning"), ("day", "Day"), ("dusk", "Dusk"), ("night", "Night")] {
                presets = presets.child(self.button(
                    format!("lighting-{id}"),
                    format!("{}{}", if !light.system_clock && light.preset == id { "✓ " } else { "" }, title),
                    Action::LightingPreset(id.into()),
                    cx,
                ));
            }
            body = body.child(
                self.accessibility_card("time-of-day", s, cx.reduce_motion()).child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(12.))
                        .child(div().text_color(color("gold")).child("Time of day"))
                        .child(self.accessibility_notice("time-of-day", s, cx.reduce_motion()))
                        .child(
                            Switch::new("system-clock")
                                .label("Sync time to system clock")
                                .checked(light.system_clock)
                                .on_click(cx.listener(|_, on: &bool, _, cx| cx.emit(Action::Toggle("system-clock", *on)))),
                        )
                        .child(self.label(if light.system_clock {
                            "Following local time. Dawn and dusk blend smoothly; choosing a preset returns to manual time."
                        } else {
                            "Choose a preset, or follow your computer’s local time."
                        }))
                        .child(presets)
                        .child(self.label(format!("Ambient · {}%", light.brightness)))
                        .child(self.slider("Ambient brightness", light.brightness, 40., 160., window, cx)),
                ),
            );
            if crate::hub::lighting_lab() {
                let mut lab = div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(10.))
                    .child(div().text_color(color("gold")).child("Lighting lab · developer tools"));
                for (key, title, on) in
                    [("lighting-debug", "Show light bounds", light.debug), ("lighting-test", "Test light by the Tavern", light.test_light)]
                {
                    lab = lab.child(
                        Switch::new(key)
                            .label(title)
                            .checked(on)
                            .on_click(cx.listener(move |_, on: &bool, _, cx| cx.emit(Action::Toggle(key, *on)))),
                    );
                }
                for (key, title, value, step) in [
                    ("resolution", "Lightmap resolution %", light.resolution, 25),
                    ("max_lights", "Visible light budget", light.max_lights, 16),
                    ("test_intensity", "Test intensity %", light.test_intensity, 25),
                    ("test_radius", "Test radius", light.test_radius, 20),
                ] {
                    lab = lab.child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(8.))
                            .child(self.label(format!("{title} · {value}")))
                            .child(self.button(format!("{key}-less"), "−", Action::LightingValue(key, value.saturating_sub(step)), cx))
                            .child(self.button(format!("{key}-more"), "+", Action::LightingValue(key, value + step), cx)),
                    );
                }
                body = body.child(self.card().child(lab));
            }
        }
        body
    }

    /// Particle density, island growth and the weather sliders.
    fn workshop_graphics(&mut self, mut body: Div, s: &AppSettings, selected: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if selected == "particle density" && self.shows("graphics", "particle density") {
            body = body.child(
                self.accessibility_card("Particle density", s, cx.reduce_motion()).child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().text_color(color("gold")).child(format!("Particle density · {}%", s.particle_density)))
                        .child(self.accessibility_notice("Particle density", s, cx.reduce_motion()))
                        .child(self.slider("Particle density", s.particle_density, 10., 400., window, cx)),
                ),
            );
        }
        if selected == "island growth" && self.shows("graphics", "island growth") {
            body = body.child(
                self.accessibility_card("Island growth", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().text_color(color("gold")).child(format!("Island growth · {}%", s.island_growth.clamp(50, 300))))
                        .child(self.accessibility_notice("Island growth", s, cx.reduce_motion()))
                        .child(self.slider("Island growth", s.island_growth.clamp(50, 300), 50., 300., window, cx))
                        .child(
                            div()
                                .text_sm()
                                .text_color(color("muted"))
                                .child("Space for worktrees and waifus. Default: 150%. Existing islands adjust gradually."),
                        ),
                ),
            );
        }
        if selected == "weather intensity" && self.shows("graphics", "weather intensity") {
            body = body.child(
                self.accessibility_card("Weather intensity", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().text_color(color("gold")).child(format!("Weather intensity · {}%", s.weather_intensity.min(100))))
                        .child(self.accessibility_notice("Weather intensity", s, cx.reduce_motion()))
                        .child(self.slider("Weather intensity", s.weather_intensity.min(100), 0., 100., window, cx)),
                ),
            );
        }
        if selected == "sky cycle duration" && self.shows("graphics", "sky cycle duration") {
            body = body.child(
                self.accessibility_card("Sky cycle duration", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(
                            div()
                                .text_color(color("gold"))
                                .child(format!("Sky cycle duration · {} minutes", s.sky_cycle_minutes.clamp(3, 60))),
                        )
                        .child(self.slider("Sky cycle duration", s.sky_cycle_minutes.clamp(3, 60), 3., 60., window, cx))
                        .child(
                            div()
                                .text_sm()
                                .text_color(color("muted"))
                                .child("Clouds and light share this cycle. Local weather keeps its own schedule."),
                        ),
                ),
            );
        }
        if selected == "weather cycle duration" && self.shows("graphics", "weather cycle duration") {
            body =
                body.child(
                    self.accessibility_card("Weather cycle duration", s, cx.reduce_motion()).child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(10.))
                            .child(
                                div()
                                    .text_color(color("gold"))
                                    .child(format!("Weather cycle duration · {} minutes", s.weather_cycle_minutes.clamp(3, 60))),
                            )
                            .child(self.slider("Weather cycle duration", s.weather_cycle_minutes.clamp(3, 60), 3., 60., window, cx))
                            .child(div().text_sm().text_color(color("muted")).child(
                                "Time between weather selections. Each island keeps its own phase; particle speed stays unchanged.",
                            )),
                    ),
                );
        }
        if selected == "weather frequency" && self.shows("graphics", "weather frequency") {
            body = body.child(
                self.accessibility_card("Weather frequency", s, cx.reduce_motion()).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(10.))
                        .child(div().text_color(color("gold")).child(format!("Weather frequency · {}%", s.weather_frequency.min(100))))
                        .child(self.accessibility_notice("Weather frequency", s, cx.reduce_motion()))
                        .child(self.slider("Weather frequency", s.weather_frequency.min(100), 0., 100., window, cx))
                        .child(
                            div()
                                .text_sm()
                                .text_color(color("muted"))
                                .child("Chance of mist or a weather event each cycle. 0% stays calm; 100% always selects weather."),
                        ),
                ),
            );
        }
        body
    }

    /// The debug islands: islands that stand for no project, each with how many waifus it has,
    /// how many of them fight, the clearings they are spread over, its weather and its biome.
    /// Shown in its section only: no search finds it.
    fn workshop_debug(&mut self, mut body: Div, window: &mut Window, cx: &mut Context<Self>) -> Div {
        use debug_islands::{Change, Weather};
        if self.section != "debug" || searching(&self.query) {
            return body;
        }
        let islands = self.data.debug_islands.clone();
        let mut bar = div()
            .relative()
            .flex()
            .items_center()
            .gap(px(12.))
            .child(self.button("debug-island-add", "Add debug island", Action::Debug(DebugAction::Add), cx).flex_none());
        if !islands.is_empty() {
            bar = bar.child(self.button("debug-island-clear", "Remove all", Action::Debug(DebugAction::Clear), cx).flex_none());
        }
        body = body.child(self.label(
            "Islands that stand for no project, to see how the Hub looks and performs. Their waifus are not sessions: they cannot be opened, and nothing about them is saved.",
        ));
        body = body.child(bar);
        for island in islands {
            let id = island.id;
            let head = div()
                .relative()
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().flex_1().min_w_0().text_color(color("gold")).child(island.title()))
                .child(self.button(format!("debug-island-locate-{id}"), "Locate", Action::Debug(DebugAction::Locate(id)), cx).flex_none())
                .child(self.button(format!("debug-island-remove-{id}"), "Remove", Action::Debug(DebugAction::Remove(id)), cx).flex_none());
            let mut card = self.card().flex().flex_col().gap(px(12.)).child(head);
            for (key, title, value, min, max, change) in island.counts() {
                let step = |label: &'static str, to: u32, this: &Self, cx: &Context<Self>| {
                    this.button(format!("debug-island-{key}-{label}-{id}"), label, Action::Debug(DebugAction::Change(id, change(to))), cx)
                        .flex_none()
                        .w(px(44.))
                };
                let mut row = div().relative().flex().items_center().gap(px(8.)).child(div().flex_1().min_w_0().child(self.label(title)));
                if key == "waifus" {
                    row = row.child(step("−5", value.saturating_sub(5).max(min), self, cx));
                }
                row = row
                    .child(step("−", value.saturating_sub(1).max(min), self, cx))
                    .child(div().relative().w(px(36.)).flex_none().text_center().text_color(color("textPrimary")).child(value.to_string()))
                    .child(step("+", (value + 1).min(max), self, cx));
                if key == "waifus" {
                    row = row.child(step("+5", (value + 5).min(max), self, cx));
                }
                card = card.child(row);
            }
            let weather = self.selector(
                format!("Weather for debug island {id}"),
                Weather::ALL.iter().map(|w| (w.id().to_string(), w.title().to_string())).collect(),
                island.weather.id().to_string(),
                move |chosen| Action::Debug(DebugAction::Change(id, Change::Weather(Weather::from_id(&chosen)))),
                window,
                cx,
            );
            card = card.child(
                div()
                    .relative()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(div().w(px(112.)).flex_none().child(self.label("Weather")))
                    .child(div().flex_1().min_w_0().child(weather)),
            );
            let mut biomes = vec![(String::new(), "By its name".to_string())];
            biomes.extend(self.data.biomes.clone());
            if biomes.len() > 1 {
                let biome = self.selector(
                    format!("Biome for debug island {id}"),
                    biomes,
                    island.biome.clone().unwrap_or_default(),
                    move |chosen| Action::Debug(DebugAction::Change(id, Change::Biome(Some(chosen).filter(|b| !b.is_empty())))),
                    window,
                    cx,
                );
                card = card.child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .child(div().w(px(112.)).flex_none().child(self.label("Biome")))
                        .child(div().flex_1().min_w_0().child(biome)),
                );
            }
            body = body.child(card);
        }
        body
    }

    /// The projects, each with its biome and a re-seed button. Shown in its section only: no
    /// search finds it.
    fn workshop_projects(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.section == "projects" && !searching(&self.query) {
            body = body.child(self.button("workshop-projects", "Manage projects…", Action::Projects, cx));
            let general = self.selector(
                "New worktrees start from".into(),
                base_rules(),
                s.worktree_base.clone(),
                |base| Action::WorktreeBase(None, base),
                window,
                cx,
            );
            body = body.child(
                self.card()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(div().flex_1().min_w_0().child(self.label("New worktrees start from")))
                            .child(div().flex_1().min_w_0().child(general)),
                    )
                    .child(self.label(
                        "Remote default branch: fetched when the worktree is made; the local main where a project has no remote. \
                         Current checkout: the commit checked out in the project's folder. A project can choose its own below.",
                    )),
            );
            for project in self.projects() {
                let base = self.base_row(&project, s, window, cx);
                let mut row = div().relative().flex().items_center().w_full().gap(px(12.)).child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .text_color(color("gold"))
                        .child(basename(&project).to_string()),
                );
                let choices = self.data.biomes.clone();
                if !choices.is_empty() {
                    let fallback = choices[companion_hub::js::hash_seed(&project) as usize % choices.len()].0.clone();
                    let selected = s.biomes.get(&project).filter(|id| choices.iter().any(|(b, _)| b == *id)).cloned().unwrap_or(fallback);
                    let path = project.clone();
                    row = row.child(div().flex_1().min_w_0().child(self.selector(
                        format!("Biome for {project}"),
                        choices,
                        selected,
                        move |id| Action::Biome(path.clone(), id),
                        window,
                        cx,
                    )));
                }
                row =
                    row.child(self.button(format!("reseed-{project}"), "Re-seed island", Action::Reseed(project.clone()), cx).flex_none());
                body = body.child(self.card().flex().flex_col().gap(px(8.)).child(row).child(base));
            }
        }
        body
    }

    /// One project's worktree base: the general choice, one of the two rules, or a branch typed beside it.
    fn base_row(&mut self, project: &str, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let own = s.worktree_bases.get(project).cloned().unwrap_or_default();
        let general = base_rules().into_iter().find(|(id, _)| *id == s.worktree_base).map(|(_, title)| title).unwrap_or_default();
        let mut choices = vec![(String::new(), format!("General ({general})"))];
        choices.extend(base_rules());
        if !choices.iter().any(|(id, _)| *id == own) {
            choices.push((own.clone(), format!("Branch {own}")));
        }
        let path = project.to_string();
        let selector = self.selector(
            format!("New worktrees of {project} start from"),
            choices,
            own,
            move |base| Action::WorktreeBase(Some(path.clone()), base),
            window,
            cx,
        );
        let input = self
            .base_inputs
            .entry(project.to_string())
            .or_insert_with(|| {
                let input = cx.new(|cx| InputState::new(window, cx).placeholder("Branch name"));
                let path = project.to_string();
                cx.subscribe(&input, move |_, state, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        let value = state.read(cx).value().trim().to_string();
                        if !value.is_empty() {
                            cx.emit(Action::WorktreeBase(Some(path.clone()), value));
                        }
                    }
                })
                .detach();
                input
            })
            .clone();
        div()
            .relative()
            .flex()
            .items_center()
            .w_full()
            .gap(px(12.))
            .child(div().w(px(190.)).flex_none().child(self.label("New worktrees start from")))
            .child(div().flex_1().min_w_0().child(selector))
            .child(div().flex_1().min_w_0().child(
                div().id(SharedString::from(format!("worktree-base-{project}"))).child(Input::new(&input)).tooltip(|w, cx| {
                    gpui_component::tooltip::Tooltip::new("A branch such as release or origin/release · press Enter to set").build(w, cx)
                }),
            ))
    }

    /// Which harnesses, models and efforts new companions get.
    fn workshop_harnesses(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        if self.shows("companions", "harness model effort companions waifus") {
            body = body.child(self.label("Choose harnesses for random waifus. Model and effort choices apply to new sessions."));
            for (id, title) in [("claude", "Claude Code"), ("codex", "Codex"), ("opencode", "OpenCode")] {
                let pref = s.harnesses.get(id).cloned().unwrap_or_default();
                let info = self.harness_catalog.iter().find(|h| h.id == id).cloned();
                let mut models = vec![(String::new(), "Harness default".into())];
                if let Some(info) = &info {
                    models.extend(info.models.iter().map(|m| (m.id.clone(), m.id.clone())));
                }
                for model in pref.efforts.keys().chain(std::iter::once(&pref.model)).filter(|m| !m.is_empty()) {
                    if !models.iter().any(|(id, _)| id == model) {
                        models.push((model.clone(), model.clone()));
                    }
                }
                let model = self.selector(
                    format!("{title} model"),
                    models,
                    pref.model.clone(),
                    move |v| Action::Harness(id.into(), "model".into(), v),
                    window,
                    cx,
                );
                let mut efforts = vec![(String::new(), "Model default".into())];
                if let Some(m) = info.as_ref().and_then(|i| i.models.iter().find(|m| m.id == pref.model)) {
                    efforts.extend(m.efforts.iter().map(|e| (e.clone(), e.clone())));
                }
                let selected = pref.efforts.get(&pref.model).cloned().unwrap_or_default();
                if !selected.is_empty() && !efforts.iter().any(|(id, _)| id == &selected) {
                    efforts.push((selected.clone(), selected.clone()));
                }
                let model_id = pref.model.clone();
                let effort = self.selector(
                    format!("{title} effort"),
                    efforts,
                    selected,
                    move |v| Action::Harness(id.into(), format!("effort:{model_id}"), v),
                    window,
                    cx,
                );
                let custom = self
                    .custom_models
                    .entry(id.into())
                    .or_insert_with(|| {
                        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Custom model ID"));
                        cx.subscribe(&input, move |_, state, event: &InputEvent, cx| {
                            if matches!(event, InputEvent::PressEnter { .. }) {
                                let value = state.read(cx).value().trim().to_string();
                                if !value.is_empty() {
                                    cx.emit(Action::Harness(id.into(), "model".into(), value));
                                }
                            }
                        })
                        .detach();
                        input
                    })
                    .clone();
                let switch = Switch::new(SharedString::from(format!("harness-{id}"))).label(title).checked(pref.enabled).on_click(
                    cx.listener(move |_, on: &bool, _, cx| {
                        cx.emit(Action::Harness(id.into(), "enabled".into(), on.to_string()));
                    }),
                );
                let line =
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .w_full()
                        .child(div().w(px(150.)).flex_none().child(switch))
                        .child(div().flex_1().min_w_0().child(model))
                        .child(div().flex_1().min_w_0().child(
                            div().id(SharedString::from(format!("custom-model-{id}"))).child(Input::new(&custom)).tooltip(|w, cx| {
                                gpui_component::tooltip::Tooltip::new("Custom model ID · press Enter to add").build(w, cx)
                            }),
                        ))
                        .child(div().w(px(140.)).flex_none().child(effort));
                let mut row = div().flex().flex_col().gap(px(6.)).child(line);
                if info.as_ref().is_some_and(|i| !i.installed) {
                    row = row.child(self.label("Not installed"));
                }
                if let Some(error) = info.and_then(|i| i.error) {
                    row = row.child(self.label(error));
                }
                body = body.child(self.card().child(row));
            }
        }
        body
    }

    /// Which characters random companions are drawn from.
    fn workshop_roster(&mut self, mut body: Div, s: &AppSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        // A search finds the roster by its words, or one character by name.
        let searching = searching(&self.query);
        let heading = self.shows("companions", "roster characters random companions waifus customization");
        if heading || (searching && self.roster.characters.values().any(|c| self.matches(&c.name))) {
            body = body.child(self.label("Roster"));
            body = body.child(
                self.label("Choose who can spawn randomly, and optionally pin their launch settings. Only new sessions use these choices."),
            );
            let mut characters: Vec<_> = self.roster.characters.iter().map(|(id, c)| (id.clone(), c.name.clone())).collect();
            characters.sort_by_key(|(_, name)| name.to_lowercase());
            for (id, name) in characters {
                if searching && !heading && !self.matches(&name) {
                    continue;
                }
                let pref = s.character_harnesses.get(&id).cloned().unwrap_or_default();
                let toggle_id = id.clone();
                let toggle = Switch::new(SharedString::from(format!("roster-{id}")))
                    .label(name.clone())
                    .checked(!s.disabled_characters.contains(&id))
                    .on_click(cx.listener(move |_, on: &bool, _, cx| cx.emit(Action::RosterEnabled(toggle_id.clone(), *on))));
                let edit_id = id.clone();
                let harness = self.selector(
                    format!("{name} launch harness"),
                    vec![
                        (String::new(), "Random · global settings".into()),
                        ("claude".into(), "Claude Code".into()),
                        ("codex".into(), "Codex".into()),
                        ("opencode".into(), "OpenCode".into()),
                    ],
                    pref.harness.clone(),
                    move |value| Action::CharacterHarness(edit_id.clone(), "harness".into(), value),
                    window,
                    cx,
                );
                let mut row = div().flex().flex_col().gap(px(10.)).child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(12.))
                        .child(div().flex_1().min_w(px(180.)).child(toggle))
                        .child(div().flex_1().min_w(px(200.)).child(harness)),
                );
                if !pref.harness.is_empty() {
                    let info = self.harness_catalog.iter().find(|h| h.id == pref.harness).cloned();
                    if s.harnesses.get(&pref.harness).is_some_and(|h| !h.enabled) {
                        row = row.child(
                            div().text_color(color("gold")).child("⚠ Harness disabled · using normal selection until it is re-enabled."),
                        );
                    } else if info.as_ref().is_some_and(|h| !h.installed) {
                        row = row.child(
                            div()
                                .text_color(color("gold"))
                                .child("⚠ Harness not installed · using normal selection until it is available."),
                        );
                    }
                    let mut models = vec![(String::new(), "Harness default".into())];
                    if let Some(info) = &info {
                        models.extend(info.models.iter().map(|m| (m.id.clone(), m.id.clone())));
                    }
                    for model in pref.efforts.keys().chain(std::iter::once(&pref.model)).filter(|m| !m.is_empty()) {
                        if !models.iter().any(|(id, _)| id == model) {
                            models.push((model.clone(), model.clone()));
                        }
                    }
                    let edit_id = id.clone();
                    let model = self.selector(
                        format!("{name} model"),
                        models,
                        pref.model.clone(),
                        move |v| Action::CharacterHarness(edit_id.clone(), "model".into(), v),
                        window,
                        cx,
                    );
                    let mut efforts = vec![(String::new(), "Model default".into())];
                    if let Some(model) = info.as_ref().and_then(|h| h.models.iter().find(|m| m.id == pref.model)) {
                        efforts.extend(model.efforts.iter().map(|e| (e.clone(), e.clone())));
                    } else if !pref.model.is_empty() {
                        // Custom IDs may not be in a local catalog yet; retain the harness's supported vocabulary.
                        let mut known: Vec<_> =
                            info.as_ref().into_iter().flat_map(|h| h.models.iter()).flat_map(|m| m.efforts.clone()).collect();
                        known.sort();
                        known.dedup();
                        efforts.extend(known.into_iter().map(|e| (e.clone(), e)));
                    }
                    let selected = pref.efforts.get(&pref.model).cloned().unwrap_or_default();
                    if !selected.is_empty() && !efforts.iter().any(|(id, _)| id == &selected) {
                        efforts.push((selected.clone(), selected.clone()));
                    }
                    let edit_id = id.clone();
                    let model_id = pref.model.clone();
                    let effort = self.selector(
                        format!("{name} effort"),
                        efforts,
                        selected,
                        move |v| Action::CharacterHarness(edit_id.clone(), format!("effort:{model_id}"), v),
                        window,
                        cx,
                    );
                    let edit_id = id.clone();
                    let custom = self
                        .custom_models
                        .entry(format!("character:{id}:{}", pref.harness))
                        .or_insert_with(|| {
                            let input = cx.new(|cx| InputState::new(window, cx).placeholder("Custom model ID"));
                            cx.subscribe(&input, move |_, state, event: &InputEvent, cx| {
                                if matches!(event, InputEvent::PressEnter { .. }) {
                                    let value = state.read(cx).value().trim().to_string();
                                    if !value.is_empty() {
                                        cx.emit(Action::CharacterHarness(edit_id.clone(), "model".into(), value));
                                    }
                                }
                            })
                            .detach();
                            input
                        })
                        .clone();
                    row = row
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(10.))
                                .child(div().flex_1().min_w(px(180.)).child(model))
                                .child(div().w(px(150.)).child(effort)),
                        )
                        .child(
                            div().id(format!("character-custom-{id}")).child(Input::new(&custom)).tooltip(|w, cx| {
                                gpui_component::tooltip::Tooltip::new("Custom model ID · press Enter to add").build(w, cx)
                            }),
                        );
                }
                body = body.child(self.card().child(row));
            }
        }
        body
    }
}
/// Whether every word of the search is somewhere in `value`, whatever the case. No search finds
/// everything.
/// The two rules a worktree base can follow, as the selectors offer them.
fn base_rules() -> Vec<(String, String)> {
    vec![(BASE_DEFAULT.into(), "Remote default branch".into()), (BASE_HEAD.into(), "Current checkout".into())]
}

/// What a base choice does to the settings: `Err` names a branch git could misread.
fn set_worktree_base(settings: &mut AppSettings, project: Option<&str>, base: &str) -> Result<(), String> {
    match project {
        None => settings.worktree_base = if base == BASE_HEAD { BASE_HEAD } else { BASE_DEFAULT }.into(),
        Some(project) if base.is_empty() => {
            settings.worktree_bases.remove(project);
        }
        Some(project) if valid_base(base) => {
            settings.worktree_bases.insert(project.into(), base.into());
        }
        Some(_) => return Err(format!("\"{base}\" is not a branch name new worktrees can start from.")),
    }
    Ok(())
}

fn matches(query: &str, value: &str) -> bool {
    let value = value.to_lowercase();
    query.split_whitespace().all(|q| value.contains(&q.to_lowercase()))
}

/// Whether a block that belongs to `section` and answers to `words` is shown while `open` is the
/// open section: without a search, the open section's blocks; with one, the blocks it finds, in
/// whatever section.
// UI polarity changes only: preserve existing settings files and renderer semantics.
fn apply_additive_toggle(settings: &mut AppSettings, key: &str, on: bool) -> bool {
    match key {
        "background-motion" => settings.static_background = !on,
        "local-lights" => settings.lighting.ambient_only = !on,
        "animated-lighting" => settings.lighting.frozen = !on,
        "system-clock" => settings.lighting.system_clock = on,
        _ => return false,
    }
    true
}

fn accessibility_effect(key: &str, settings: &AppSettings, system_reduced: bool) -> String {
    let effect = match key {
        "particles" | "Particle density" | "resonance-flow" => "effect paused",
        "background-motion" | "background-depth" | "atmospheric-veils" => "background held still",
        "animated-lighting" | "lighting" | "local-lights" => "lights held steady",
        "time-of-day" => "instant transitions",
        "sky-cycles" | "Sky cycle duration" | "Weather cycle duration" | "weather" | "Weather intensity" | "Weather frequency" => {
            "static weather; cycle paused"
        }
        "ambient-life" => "wildlife held still",
        "combat-visuals" => "simplified combat motion",
        "lifecycle-effects" => "edge effects hidden",
        "Island growth" => "plant transitions simplified",
        _ => return String::new(),
    };
    // These renderer paths also honor the system Reduce Motion preference.
    let system_applies = system_reduced
        && matches!(
            key,
            "sky-cycles"
                | "Sky cycle duration"
                | "Weather cycle duration"
                | "weather"
                | "Weather intensity"
                | "Weather frequency"
                | "combat-visuals"
                | "lifecycle-effects"
        );
    let mut reasons = Vec::new();
    if settings.reduced_motion {
        reasons.push(format!("Reduced motion: {effect}"));
    } else if system_applies {
        reasons.push(format!("System reduced motion: {effect}"));
    }
    if settings.pause_unfocused && key != "time-of-day" {
        reasons.push("Pauses when app is unfocused".into());
    }
    reasons.join(" · ")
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
        if self.focus_on_open {
            self.focus_on_open = false;
            self.launcher = window.focused(cx);
            window.focus(&self.focus, cx);
            if self.page != Page::Workshop {
                self.input.update(cx, |s, cx| s.focus(window, cx));
            }
        }
        let wide = self.width >= 900.;
        let mut header = div().flex_none().flex().gap(px(10.)).items_center();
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
                            .prefix(div().text_color(color("textSecondary")).child("Search")),
                    ),
            ),
        );
        let mut right = div().flex_1().min_w_0().min_h_0().flex().flex_col().gap(px(12.)).child(header);
        for warning in &self.data.warnings {
            right = right.child(div().text_color(color("failed")).child(warning.clone()));
        }
        let content = match self.page {
            Page::Board => self.board(cx),
            Page::Dispatch => self.dispatch(cx),
            Page::Library => self.library(cx),
            Page::Workshop => self.workshop(window, cx),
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
                    d.child(self.label("Connecting… saved data will remain visible."))
                })
                .child(content)
                .into_any_element()
        });
        let mut body = div().flex_1().min_h_0().min_w_0().flex().gap(px(16.));
        if wide {
            body = body.child(div().w(px(224.)).h_full().flex_none().child(self.rail(cx)));
        }
        body = body.child(right);
        if self.rail_open && !wide {
            body = div()
                .flex_1()
                .min_h_0()
                .flex()
                .flex_col()
                .gap(px(10.))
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
        div()
            .id("completion-menu")
            .track_focus(&self.focus)
            .size_full()
            .min_h_0()
            .min_w_0()
            .flex()
            .flex_col()
            .text_color(color("textPrimary"))
            .text_size(px(14.))
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| {
                if ev.keystroke.key == "escape" {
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

impl crate::Main {
    pub(crate) fn completion_panel(&mut self, kind: crate::panels::PanelKind, width: f64, cx: &mut Context<Self>) -> AnyElement {
        let page = kind.menu().expect("completion route");
        let mut warnings = Vec::new();
        if let Some(why) = &self.core.read(cx).down {
            warnings.push(format!("Reconnecting. Saved information may be out of date. {why}"));
        }
        if page == Page::Dispatch {
            warnings
                .extend(self.inbox.error.as_ref().map(|e| format!("Could not refresh signals; showing the last available entries. {e}")));
        }
        if page == Page::Board {
            warnings.extend([self.board_error.clone(), self.observe_error.clone()].into_iter().flatten());
        }
        if page == Page::Workshop {
            warnings.extend(self.settings_error.as_ref().map(|e| format!("Settings could not be read; changes will not be saved: {e}")));
        }
        if page == Page::Workshop {
            warnings.extend(self.notices.get("settings-save").cloned());
            warnings.extend(self.notices.get("worktree-base").cloned());
        }
        let data = Data {
            quests: self.quests(),
            members: Rc::new(self.hub_members.clone()),
            notices: self.inbox.notices.clone(),
            reviews: self.inbox.reviews.clone(),
            settings: self.settings.clone(),
            children: self.snapshot.as_ref().and_then(|s| s.children.clone()).unwrap_or_default(),
            busy: self.busy.clone(),
            requests: self.hub.read(cx).pending_requests().clone(),
            biomes: self.hub.read(cx).catalogue().biomes.iter().map(|b| (b.id.clone(), b.name.clone())).collect(),
            debug_islands: if page == Page::Workshop { self.hub.read(cx).debug_islands().to_vec() } else { vec![] },
            warnings,
            ready: self.core.read(cx).down.is_none() && (page != Page::Board || self.board.is_some() || self.snapshot.is_some()),
        };
        let view = self.menus[&page].clone();
        view.update(cx, |v, cx| v.set_data(data, width as f32, cx));
        view.cached(gpui::StyleRefinement::default().size_full()).into_any_element()
    }
    pub(crate) fn menu_action(&mut self, page: Page, action: &Action, window: &mut Window, cx: &mut Context<Self>) {
        use crate::panels::PanelKind;
        let kind = match page {
            Page::Board => PanelKind::QuestBoard,
            Page::Dispatch => PanelKind::NeedsYou,
            Page::Library => PanelKind::Library,
            Page::Workshop => PanelKind::Settings,
        };
        let valid = |m: &Member, this: &Self, cx: &Context<Self>| {
            this.hub.read(cx).member_by_terminal(&m.terminal).is_some_and(|live| live.spawn == m.spawn)
        };
        match action {
            Action::Close => self.close(&format!("panel-{}", kind.id()), cx),
            Action::Quest(id) => self.open_quest(id, window, cx),
            Action::Journal | Action::Projects => {
                let target = if matches!(action, Action::Journal) { PanelKind::Quests } else { PanelKind::Projects };
                if self.panel_open(target) {
                    self.raise(&format!("panel-{}", target.id()));
                } else {
                    self.toggle_panel(target, cx);
                }
            }
            Action::Chat(member, terminal) => {
                if valid(member, self, cx) {
                    self.open_member(member.clone(), window, cx);
                    if *terminal && let Some(chat) = self.chat(&member.terminal) {
                        chat.update(cx, |v, cx| v.set_terminal(true, cx));
                    }
                } else {
                    self.toasts.push((
                        "Session ended".into(),
                        "This waifu is no longer running. Refresh the inbox to choose another session.".into(),
                    ));
                }
            }
            Action::Rest(member) => {
                if valid(member, self, cx) {
                    self.open_inn(member.clone(), window, cx);
                }
            }
            Action::DismissMember(member) => {
                if valid(member, self, cx) {
                    self.dismiss(member, cx);
                }
            }
            Action::Notice(n) => self.open_notice(n, window, cx),
            Action::Dismiss(id) => self.mark_notices(companion_state::inbox::Which::Id(id.clone()), "dismissed", cx),
            Action::Review(notice, approve) => {
                match companion_state::reviews::decide(&self.app_home, notice, *approve) {
                    Ok(done) => {
                        self.toasts.push((if *approve { "Approved" } else { "Rejected" }.into(), done));
                        // Decided: every notice about it goes, and the panels that show it read again.
                        self.mark_notices(companion_state::inbox::Which::Key(notice.key.clone()), "dismissed", cx);
                        self.memories.update(cx, |v, cx| v.reload(cx));
                    }
                    Err(why) => {
                        self.toasts.push(("Could not decide".into(), why));
                        self.refresh_inbox(true, cx);
                    }
                }
                cx.notify();
            }
            Action::Link(url) => crate::open_link(url, cx),
            Action::Locate(member) => {
                if valid(member, self, cx) {
                    self.close(&format!("panel-{}", kind.id()), cx);
                    self.jump_to_member(&member.terminal, window, cx);
                }
            }
            Action::Highlight(member) => {
                let key = member.as_ref().filter(|m| valid(m, self, cx)).map(Member::key);
                self.hub.update(cx, |h, cx| h.highlight_member(key, cx));
            }
            Action::Toggle(key, on) => {
                if apply_additive_toggle(&mut self.settings, key, *on) {
                    self.apply_settings(cx);
                    return;
                }
                match *key {
                    "lighting" => self.settings.lighting.enabled = *on,
                    "ambient-only" => self.settings.lighting.ambient_only = *on,
                    "lighting-frozen" => self.settings.lighting.frozen = *on,
                    "lighting-debug" => self.settings.lighting.debug = *on,
                    "lighting-test" => self.settings.lighting.test_light = *on,
                    "reduced-motion" => self.settings.reduced_motion = *on,
                    "particles" => self.settings.particles = *on,
                    "pause-unfocused" => self.settings.pause_unfocused = *on,
                    "ambient-life" => self.settings.ambient_life = *on,
                    "idle-illumination" => self.settings.idle_illumination = *on,
                    "resonance-flow" => self.settings.resonance_flow = *on,
                    "sky-cycles" => self.settings.sky_cycles = *on,
                    "weather" => self.settings.weather = *on,
                    "lifecycle-effects" => self.settings.lifecycle_effects = *on,
                    "background-depth" => self.settings.background_depth = *on,
                    "atmospheric-veils" => self.settings.atmospheric_veils = *on,
                    "static-background" => self.settings.static_background = *on,
                    "combat-visuals" => self.settings.combat_visuals = *on,
                    "auto-verify-memories" => self.settings.auto_verify_memories = *on,
                    _ => return,
                }
                self.apply_settings(cx);
            }
            Action::RosterEnabled(id, enabled) => {
                if !self.roster.characters.contains_key(id) {
                    return;
                }
                if *enabled {
                    self.settings.disabled_characters.remove(id);
                } else {
                    self.settings.disabled_characters.insert(id.clone());
                }
                self.apply_settings(cx);
            }
            Action::CharacterHarness(id, key, value) => {
                if !self.roster.characters.contains_key(id) {
                    return;
                }
                if key == "harness" {
                    if value.is_empty() {
                        self.settings.character_harnesses.remove(id);
                    } else if ["claude", "codex", "opencode"].contains(&value.as_str()) {
                        let pref = self.settings.character_harnesses.entry(id.clone()).or_default();
                        if pref.harness != *value {
                            pref.harness = value.clone();
                            pref.model.clear();
                            pref.efforts.clear();
                        }
                    } else {
                        return;
                    }
                } else if let Some(pref) = self.settings.character_harnesses.get_mut(id) {
                    if key == "model" {
                        pref.model = value.clone();
                        pref.efforts.entry(value.clone()).or_default();
                    } else if let Some(model) = key.strip_prefix("effort:") {
                        pref.efforts.insert(model.into(), value.clone());
                    }
                }
                self.apply_settings(cx);
            }
            Action::Harness(id, key, value) => {
                if !["claude", "codex", "opencode"].contains(&id.as_str()) {
                    return;
                }
                let pref = self.settings.harnesses.entry(id.clone()).or_default();
                if key == "enabled" {
                    pref.enabled = value == "true";
                } else if key == "model" {
                    pref.model = value.clone();
                    pref.efforts.entry(value.clone()).or_default();
                } else if let Some(model) = key.strip_prefix("effort:") {
                    pref.efforts.insert(model.into(), value.clone());
                }
                self.apply_settings(cx);
            }
            Action::IslandGrowth(value) => {
                self.settings.island_growth = (*value).clamp(50, 300);
                self.apply_settings(cx);
            }
            Action::WeatherDuration(value) => {
                self.settings.weather_cycle_minutes = (*value).clamp(3, 60);
                self.apply_settings(cx);
            }
            Action::SkyDuration(value) => {
                self.settings.sky_cycle_minutes = (*value).clamp(3, 60);
                self.apply_settings(cx);
            }
            Action::WeatherFrequency(value) => {
                self.settings.weather_frequency = (*value).min(100);
                self.apply_settings(cx);
            }
            Action::ResetProgress => {
                match companion_state::metaprogression::reset(&self.app_home, crate::chat::now_ms()) {
                    Ok(()) => self.toasts.push(("Back to zero".into(), "Bestiary defeat counts have been reset.".into())),
                    Err(e) => self.toasts.push(("Could not reset metaprogression".into(), e)),
                }
                cx.notify();
            }
            Action::Reseed(project) => {
                let result = self.hub.update(cx, |hub, cx| hub.reseed_island(project, cx));
                match result {
                    Ok(()) => self.toasts.push((
                        "Island re-seeded".into(),
                        format!("{} has a new landscape. Waifus and sessions are unchanged.", basename(project)),
                    )),
                    Err(e) => self.toasts.push(("Could not re-seed island".into(), e.to_string())),
                }
            }
            Action::WeatherIntensity(value) => {
                self.settings.weather_intensity = (*value).min(100);
                self.apply_settings(cx);
            }
            Action::Density(density) => {
                self.settings.particle_density = (*density).clamp(10, 400);
                self.apply_settings(cx);
            }
            Action::LightingPreset(preset) => {
                self.settings.lighting.preset = preset.clone();
                self.settings.lighting.system_clock = false;
                self.settings.lighting.normalize();
                self.apply_settings(cx);
            }
            Action::LightingValue(key, value) => {
                let light = &mut self.settings.lighting;
                match *key {
                    "brightness" => light.brightness = *value,
                    "resolution" => light.resolution = *value,
                    "max_lights" => light.max_lights = *value,
                    "test_intensity" => light.test_intensity = *value,
                    "test_radius" => light.test_radius = *value,
                    _ => {}
                }
                light.normalize();
                self.apply_settings(cx);
            }
            Action::Debug(action) => {
                let action = action.clone();
                self.hub.update(cx, |hub, cx| match action {
                    DebugAction::Add => {
                        hub.add_debug_island(cx);
                    }
                    DebugAction::Clear => hub.clear_debug_islands(cx),
                    DebugAction::Remove(id) => hub.remove_debug_island(id, cx),
                    DebugAction::Locate(id) => hub.locate_debug_island(id, cx),
                    DebugAction::Change(id, change) => hub.change_debug_island(id, change, cx),
                });
                cx.notify();
            }
            Action::WorktreeBase(project, base) => match set_worktree_base(&mut self.settings, project.as_deref(), base) {
                Ok(()) => {
                    self.notices.remove("worktree-base");
                    self.apply_settings(cx);
                }
                Err(e) => {
                    self.notices.insert("worktree-base".into(), e);
                }
            },
            Action::Biome(project, biome) => {
                if self.hub.read(cx).catalogue().biomes.iter().any(|b| &b.id == biome) {
                    self.settings.biomes.insert(project.clone(), biome.clone());
                    self.apply_settings(cx);
                }
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert_eq!(rows[0].kind, "attention");
        assert_eq!(rows[1].kind, "updates");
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
        assert_eq!(chapters.len(), 8);
        assert!(chapters.iter().any(|c| c.body.contains("OpenCode") && c.body.contains("Codex")));
        assert!(chapters.iter().any(|c| c.body.contains("Shift+Enter")));
    }
}
