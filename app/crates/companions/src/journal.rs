//! Quest Journal V2. A cached native view, independent of the world's frame rate.
use crate::rpg::{RpgUi, Skin, color};
use companion_chat::extras::Roster;
use companion_hub::{
    panels::{QUEST_STATES, quest_state_label},
    world::basename,
};
use companion_state::{
    journal::{Filter, Scope, Sort, Tab, estimate},
    observe::ObservedQuest,
};
use gpui::{AnyElement, Context, Div, Entity, FocusHandle, Role, ScrollHandle, SharedString, Stateful, Window, div, prelude::*, px};
use gpui_component::{
    IndexPath,
    input::{Input, InputEvent, InputState},
    scroll::ScrollableElement,
    select::{Select, SelectEvent, SelectItem, SelectState},
};
use std::{path::PathBuf, rc::Rc, sync::Arc};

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
pub enum JournalEvent {
    Close,
    Open(String),
}
pub struct JournalView {
    pub skin: RpgUi,
    repo: PathBuf,
    roster: Arc<Roster>,
    quests: Rc<Vec<ObservedQuest>>,
    /// What each quest has spent, as the Machine has it on record.
    spent: Rc<std::collections::BTreeMap<String, companion_state::machine::QuestSpend>>,
    filter: Filter,
    indices: Vec<usize>,
    selected: Option<String>,
    input: Entity<InputState>,
    scope_input: Entity<SelectState<Vec<Choice>>>,
    sort_input: Entity<SelectState<Vec<Choice>>>,
    scopes: Vec<(Scope, String)>,
    tabs: [FocusHandle; 4],
    scroll: ScrollHandle,
    width: f32,
    filters_open: bool,
    initialized: bool,
    focus_on_open: bool,
    launcher: Option<FocusHandle>,
    warnings: Vec<String>,
    /// The journal itself, which keeps the keyboard when none of its controls has it.
    focus: FocusHandle,
    /// The arrow keys' map: the quests and the project choices, by where they are drawn.
    nav: crate::keynav::KeyNav,
    projects_scroll: ScrollHandle,
}
impl gpui::EventEmitter<JournalEvent> for JournalView {}

fn status_icon(key: &str) -> &'static str {
    match key {
        "open" => "quest-scroll.png",
        "completed" => "xp-star.png",
        "starting" => "status_starting_16.png",
        "working" => "status_working_16.png",
        _ => "status_failed_16.png",
    }
}

impl JournalView {
    pub fn new(repo: PathBuf, roster: Arc<Roster>, skin: RpgUi, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search quests…"));
        let scope_input = cx.new(|cx| {
            SelectState::new(vec![Choice { id: "0".into(), title: "All projects & worktrees".into() }], Some(IndexPath::new(0)), window, cx)
        });
        let sort_input = cx.new(|cx| {
            SelectState::new(
                Sort::ALL.iter().enumerate().map(|(i, s)| Choice { id: i.to_string(), title: s.label().into() }).collect::<Vec<_>>(),
                Some(IndexPath::new(0)),
                window,
                cx,
            )
        });
        cx.subscribe(&input, |v, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                v.filter.query = v.input.read(cx).value().to_string();
                v.refresh(true, cx);
            }
            if matches!(ev, InputEvent::PressEnter { shift: false, secondary: false }) {
                v.filter.query = v.input.read(cx).value().to_string();
                v.refresh(false, cx);
                if let Some(i) = v.indices.first() {
                    cx.emit(JournalEvent::Open(v.quests[*i].id.clone()));
                }
            }
        })
        .detach();
        cx.subscribe(&scope_input, |v, _, ev: &SelectEvent<Vec<Choice>>, cx| {
            let SelectEvent::Confirm(Some(key)) = ev else { return };
            if let Some((scope, _)) = key.parse::<usize>().ok().and_then(|i| v.scopes.get(i)) {
                v.filter.scope = scope.clone();
                v.refresh(true, cx);
            }
        })
        .detach();
        cx.subscribe(&sort_input, |v, _, ev: &SelectEvent<Vec<Choice>>, cx| {
            let SelectEvent::Confirm(Some(key)) = ev else { return };
            if let Some(sort) = key.parse::<usize>().ok().and_then(|i| Sort::ALL.get(i)) {
                v.filter.sort = *sort;
                v.refresh(true, cx);
            }
        })
        .detach();
        Self {
            skin,
            repo,
            roster,
            quests: Rc::new(vec![]),
            spent: Default::default(),
            filter: Filter::default(),
            indices: vec![],
            selected: None,
            input,
            scope_input,
            sort_input,
            scopes: vec![],
            tabs: std::array::from_fn(|_| cx.focus_handle()),
            scroll: ScrollHandle::new(),
            width: 1000.,
            filters_open: false,
            initialized: false,
            focus_on_open: false,
            launcher: None,
            warnings: vec![],
            focus: cx.focus_handle(),
            nav: Default::default(),
            projects_scroll: ScrollHandle::new(),
        }
    }
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.focus_on_open = true;
        cx.notify();
    }
    pub fn restore_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(focus) = &self.launcher {
            window.focus(focus, cx);
        }
    }
    pub fn debug(&self) -> String {
        format!(
            "journal: tab={} query={:?} scope={:?} sort={:?} results={} first={:?} scroll={:?} columns={} keyboard={:?}",
            self.filter.tab.label(),
            self.filter.query,
            self.filter.scope,
            self.filter.sort,
            self.indices.len(),
            self.indices.first().map(|i| &self.quests[*i].id),
            self.scroll.offset(),
            companion_hub::rpg_ui::layout(self.width).1,
            self.nav.held()
        )
    }
    /// What the quests have spent; the cards are drawn again when it changed.
    pub fn set_spent(
        &mut self,
        spent: Rc<std::collections::BTreeMap<String, companion_state::machine::QuestSpend>>,
        cx: &mut Context<Self>,
    ) {
        if !Rc::ptr_eq(&self.spent, &spent) {
            self.spent = spent;
            cx.notify();
        }
    }
    pub fn set_data(
        &mut self,
        quests: Rc<Vec<ObservedQuest>>,
        width: f32,
        warnings: Vec<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = !Rc::ptr_eq(&quests, &self.quests) && quests != self.quests;
        self.quests = quests;
        let resized = (width - self.width).abs() > 0.5;
        let notices = warnings != self.warnings;
        self.width = width;
        self.warnings = warnings;
        if changed {
            if !self.initialized && !self.quests.is_empty() {
                self.filter.tab = Tab::initial(&self.quests);
                self.initialized = true;
            }
            let mut scopes = vec![(Scope::All, "All projects & worktrees".to_string())];
            let mut projects: Vec<_> = self.quests.iter().map(|q| q.project.clone()).collect();
            projects.sort();
            projects.dedup();
            for project in &projects {
                let name = if project.is_empty() {
                    "Unspecified project".to_string()
                } else if projects.iter().filter(|p| basename(p) == basename(project)).count() > 1 {
                    project.clone()
                } else {
                    basename(project).to_string()
                };
                scopes.push((Scope::Project(project.clone()), name.clone()));
                let mut workspaces: Vec<_> = self
                    .quests
                    .iter()
                    .filter(|q| q.project == *project)
                    .filter_map(|q| q.attempt.as_ref())
                    .filter(|a| !a.worktree.is_empty())
                    .map(|a| (a.worktree.clone(), if a.name.is_empty() { basename(&a.worktree).to_string() } else { a.name.clone() }))
                    .collect();
                workspaces.sort();
                workspaces.dedup_by(|a, b| a.0 == b.0);
                for (path, label) in workspaces {
                    scopes.push((Scope::Workspace { project: project.clone(), path }, format!("{name} · {label}")));
                }
            }
            if scopes != self.scopes {
                self.scopes = scopes;
                let selected = self.scopes.iter().position(|(s, _)| *s == self.filter.scope).unwrap_or(0);
                self.filter.scope = self.scopes[selected].0.clone();
                let choices =
                    self.scopes.iter().enumerate().map(|(i, (_, title))| Choice { id: i.to_string(), title: title.clone() }).collect();
                self.scope_input.update(cx, |s, cx| {
                    s.set_items(choices, window, cx);
                    s.set_selected_index(Some(IndexPath::new(selected)), window, cx);
                });
            }
            self.refresh(false, cx);
        }
        if resized || notices {
            cx.notify();
        }
    }
    fn refresh(&mut self, reset_scroll: bool, cx: &mut Context<Self>) {
        self.indices = self.filter.indices(&self.quests);
        if reset_scroll {
            self.scroll.set_offset(gpui::point(px(0.), px(0.)));
        }
        cx.notify();
    }
    fn choose_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.initialized = true;
        self.filter.tab = tab;
        self.refresh(true, cx);
    }
    /// The arrow keys: through the quests and the project choices by where they are drawn, and from the top of
    /// those up to the search field and the tabs (whose Left and Right choose a tab), and back down.
    fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        use crate::keynav::{Dir, FREE};
        let Some(dir) = Dir::of(key) else { return };
        let tab = Tab::ALL.iter().position(|t| *t == self.filter.tab).unwrap_or(0);
        let on_tab = self.tabs.iter().any(|t| t.is_focused(window));
        let in_search = gpui::Focusable::focus_handle(self.input.read(cx), cx).is_focused(window);
        let search = |v: &mut Self, window: &mut Window, cx: &mut Context<Self>| v.input.update(cx, |s, cx| s.focus(window, cx));
        match dir {
            Dir::Down if on_tab => search(self, window, cx),
            Dir::Up if in_search => window.focus(&self.tabs[tab], cx),
            Dir::Down if in_search => {
                if let Some((_, id)) = self.nav.go(FREE, window, cx) {
                    self.nav.reveal_in(&id, &[&self.scroll, &self.projects_scroll]);
                }
            }
            _ if on_tab || in_search => return,
            _ => {
                let from = self.nav.focused(window);
                if self.nav.arrow(key, window, cx, &[&self.scroll, &self.projects_scroll]).is_none() {
                    if from.is_none() && self.focus.is_focused(window) {
                        self.nav.go(FREE, window, cx);
                    } else if dir == Dir::Up && from.is_some() {
                        search(self, window, cx);
                    } else {
                        return;
                    }
                }
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
    fn name(&self, id: &str) -> String {
        self.roster.characters.get(id).map(|c| c.name.clone()).unwrap_or_else(|| id.to_string())
    }
    fn status(&self, state: &str, needs_you: bool) -> AnyElement {
        let key = if state == "active" { "working" } else { state };
        let known = matches!(key, "open" | "starting" | "working" | "completed" | "failed");
        div()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::S))
            .text_size(px(crate::tokens::text::BODY))
            .text_color(color(if known { key } else { "textSecondary" }))
            .when(known, |d| d.child(self.skin.icon(if needs_you { "attention-marker.png" } else { status_icon(key) })))
            .child(quest_state_label(state, needs_you))
            .into_any_element()
    }
    fn card(&self, q: &ObservedQuest, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let compact = self.width < 420.;
        let id = q.id.clone();
        let selected = self.selected.as_deref() == Some(&q.id);
        let workspace = q
            .attempt
            .as_ref()
            .map(|a| if a.name.is_empty() { basename(&a.worktree).to_string() } else { a.name.clone() })
            .filter(|s| !s.is_empty());
        let mut estimates = div().flex().flex_wrap().items_center().gap(px(crate::tokens::space::M));
        for (kind, label, value) in [("impact", "Impact", estimate(q.impact.as_ref())), ("effort", "Effort", estimate(q.effort.as_ref()))] {
            let level = value.map_or("unknown".into(), |n| n.to_string());
            estimates = estimates.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::XS))
                    .child(gpui::img(self.repo.join(format!("app/assets/icons/quest-{kind}-{level}.png"))).w(px(24.)).h(px(30.)))
                    .child(
                        div()
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(color("textSecondary"))
                            .child(format!("{label} {}", value.map_or("Unknown".into(), |n| format!("{n}/5")))),
                    ),
            );
        }
        // What the quest has cost so far, where a session of it has been on record.
        if let Some(s) = self.spent.get(&q.id).filter(|s| s.tokens.is_some() || s.cost.is_some()) {
            let parts: Vec<String> = [
                s.tokens.map(|t| format!("{} tokens", companion_state::machine::count(t.total() as f64))),
                s.cost.map(|c| if c >= 100.0 { format!("${c:.0}") } else { format!("${c:.2}") }),
            ]
            .into_iter()
            .flatten()
            .collect();
            estimates = estimates.child(
                div()
                    .text_size(px(crate::tokens::text::BODY))
                    .text_color(color("textSecondary"))
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::XS))
                    .child(self.skin.icon("coin-stack.png"))
                    .child(format!("Spent {}", parts.join(" · "))),
            );
        }
        let who = |character: &str, label: String| {
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .when(self.roster.characters.contains_key(character), |d| {
                    d.child(crate::ui::portrait(&self.repo, character, "idle", 24., true))
                })
                .child(div().min_w_0().text_size(px(crate::tokens::text::BODY)).text_color(color("textSecondary")).truncate().child(label))
        };
        let key = format!("quest-item-{}", q.id);
        if selected {
            self.nav.home(crate::keynav::FREE, &key);
        }
        let control = self.skin.control(
            key.clone(),
            format!("Open quest: {}", q.title),
            if selected { Skin::SelectedCard } else { Skin::Card },
            cx.listener(move |v, _, _, cx| {
                v.selected = Some(id.clone());
                cx.emit(JournalEvent::Open(id.clone()));
                cx.notify();
            }),
        );
        self.nav
            .attach(crate::keynav::FREE, &key, control, cx)
            .w(px(width))
            .h(px(if compact { 232. } else { 264. }))
            .p(px(16.))
            .overflow_hidden()
            .child(
                div()
                    .relative()
                    .size_full()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(crate::tokens::space::S))
                            .child(self.status(&q.state, q.needs_you))
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(px(crate::tokens::text::BODY))
                                    .text_color(color("textSecondary"))
                                    .truncate()
                                    .child(workspace.unwrap_or_else(|| "Unassigned".into())),
                            ),
                    )
                    .child(
                        div()
                            .h(px(if compact { 42. } else { 46. }))
                            .flex_none()
                            .text_size(px(if compact { 16. } else { 18. }))
                            .line_height(px(if compact { 21. } else { 23. }))
                            .line_clamp(2)
                            .text_ellipsis()
                            .child(if q.title.is_empty() { "Untitled quest".into() } else { q.title.clone() }),
                    )
                    .child(
                        div()
                            .h(px(if compact { 42. } else { 63. }))
                            .flex_none()
                            .text_size(px(crate::tokens::text::EMPHASIS))
                            .line_height(px(21.))
                            .text_color(color("textSecondary"))
                            .line_clamp(if compact { 2 } else { 3 })
                            .text_ellipsis()
                            .child(if q.summary.trim().is_empty() { q.details.clone() } else { q.summary.clone() }),
                    )
                    .child(div().h(px(1.)).flex_none().bg(color("goldShadow")))
                    .child(estimates)
                    .child(
                        div()
                            .flex()
                            .gap(px(crate::tokens::space::S))
                            .min_w_0()
                            .when(!q.author.is_empty(), |d| d.child(who(&q.author, format!("By {}", self.name(&q.author)))))
                            .when_some(q.attempt.as_ref().filter(|a| !a.character.is_empty()), |d, a| {
                                d.child(who(&a.character, format!("To {}", self.name(&a.character))))
                            }),
                    ),
            )
    }
}

impl Render for JournalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.skin.begin();
        self.nav.reveal_pending(&[&self.scroll, &self.projects_scroll]);
        self.nav.begin(&[crate::keynav::FREE]);
        if self.focus_on_open {
            self.focus_on_open = false;
            self.launcher = window.focused(cx);
            self.input.update(cx, |s, cx| s.focus(window, cx));
        }
        let (rail, columns) = companion_hub::rpg_ui::layout(self.width);
        let compact = self.width < 420.;
        let mut summary = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .gap_x(px(crate::tokens::space::L))
            .gap_y(px(crate::tokens::space::S))
            .pb(px(10.))
            .border_b_1()
            .border_color(color("goldShadow"));
        for (state, label) in QUEST_STATES {
            let count = self.quests.iter().filter(|q| q.state == state).count();
            let key = if state == "active" { "working" } else { state };
            summary = summary.child(
                div()
                    .id(SharedString::from(format!("journal-count-{state}")))
                    .role(Role::Group)
                    .aria_label(format!("{label}: {count}"))
                    .when(compact, |d| d.flex_1())
                    .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(format!("{label}: {count}")).build(w, cx))
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .text_size(px(crate::tokens::text::BODY))
                    .text_color(color("textSecondary"))
                    .child(self.skin.icon(status_icon(key)))
                    .child(div().text_color(color(key)).child(count.to_string()))
                    .when(!compact, |d| d.child(label)),
            );
        }
        let mut tabs = div()
            .id("journal-tabs")
            .role(Role::TabList)
            .aria_label("Quest states")
            .flex()
            .gap(px(crate::tokens::space::XS))
            .w_full()
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                let at = Tab::ALL.iter().position(|t| *t == v.filter.tab).unwrap_or(0);
                let next = match ev.keystroke.key.as_str() {
                    "left" => (at + 2) % 3,
                    "right" => (at + 1) % 3,
                    "home" => 0,
                    "end" => 2,
                    _ => return,
                };
                v.choose_tab(Tab::ALL[next], cx);
                w.focus(&v.tabs[next], cx);
                cx.stop_propagation();
            }));
        for (i, tab) in Tab::ALL.into_iter().enumerate() {
            let selected = tab == self.filter.tab;
            let count = self.quests.iter().filter(|q| tab.contains(&q.state) && self.filter.scope.contains(q)).count();
            tabs = tabs.child(
                self.skin
                    .control(
                        format!("journal-tab-{i}"),
                        tab.label(),
                        if selected { Skin::ActiveTab } else { Skin::Tab },
                        cx.listener(move |v, _, _, cx| v.choose_tab(tab, cx)),
                    )
                    .role(Role::Tab)
                    .aria_selected(selected)
                    .track_focus(&self.tabs[i].clone().tab_stop(selected))
                    .tab_index(0)
                    .tab_stop(selected)
                    .flex_1()
                    .h(px(44.))
                    .px(px(6.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .relative()
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(color(if selected { "goldHighlight" } else { "textSecondary" }))
                            .child(format!("{} · {count}", tab.label())),
                    ),
            );
        }
        let search = self
            .skin
            .panel()
            .flex_1()
            .h(px(46.))
            .px(px(12.))
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::S))
            .child(self.skin.icon("search_16.png"))
            .child(
                div()
                    .id("journal-search")
                    .role(Role::Search)
                    .aria_label("Search quest titles and descriptions")
                    .relative()
                    .min_w_0()
                    .flex_1()
                    .child(Input::new(&self.input).appearance(false).cleanable(true).h(px(44.))),
            );
        let sort = self
            .skin
            .panel()
            .w(px(if self.width < 420. { 140. } else { 176. }))
            .h(px(46.))
            .px(px(8.))
            .flex()
            .items_center()
            .child(Select::new(&self.sort_input).appearance(false).title_prefix("Sort: ").w_full().h(px(44.)));
        let mut controls = div().flex_none().flex().flex_col().gap(px(crate::tokens::space::S)).child(summary).child(tabs);
        if compact {
            controls = controls.child(
                div().flex().gap(px(crate::tokens::space::S)).child(search).child(
                    self.skin
                        .control(
                            "journal-filters",
                            "Project filters and sorting",
                            if self.filters_open { Skin::SelectedCard } else { Skin::Button },
                            cx.listener(|v, _, _, cx| {
                                v.filters_open = !v.filters_open;
                                cx.notify();
                            }),
                        )
                        .w(px(46.))
                        .h(px(46.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .aria_expanded(self.filters_open)
                        .tooltip(|w, cx| gpui_component::tooltip::Tooltip::new("Project filters and sorting").build(w, cx))
                        .child(div().relative().child(self.skin.icon("filter_16.png"))),
                ),
            );
            if self.filters_open {
                controls = controls.child(sort.w_full());
            }
        } else {
            controls = controls.child(div().flex().items_center().gap(px(crate::tokens::space::S)).child(search).child(sort));
        }
        if !rail && (!compact || self.filters_open) {
            controls = controls.child(
                self.skin
                    .panel()
                    .h(px(46.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .child(Select::new(&self.scope_input).appearance(false).title_prefix("In: ").w_full().h(px(44.))),
            );
        }
        for warning in &self.warnings {
            controls = controls.child(
                div()
                    .text_color(color("starting"))
                    .text_size(px(crate::tokens::text::BODY))
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(warning.clone()),
            );
        }
        let list_width = self.width - if rail { 236. } else { 0. };
        let card_width = ((list_width - (columns - 1) as f32 * crate::tokens::space::M) / columns as f32).floor();
        let mut list = div()
            .id("journal-quest-list")
            .role(Role::List)
            .aria_label(format!("{} quests", self.filter.tab.label()))
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .vertical_scrollbar(&self.scroll)
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, _, cx| {
                let mut at = v.scroll.offset();
                match ev.keystroke.key.as_str() {
                    "pagedown" => at.y -= px(240.),
                    "pageup" => at.y += px(240.),
                    "home" => at.y = px(0.),
                    "end" => at.y = px(-100000.),
                    _ => return,
                }
                v.scroll.set_offset(at);
                cx.stop_propagation();
                cx.notify();
            }))
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M));
        if self.indices.is_empty() {
            let filtered = !self.filter.query.trim().is_empty() || self.filter.scope != Scope::All;
            let (title, message) = if filtered {
                ("No matching quests".to_string(), "Try another search or worktree.")
            } else {
                match self.filter.tab {
                    Tab::Active => ("No open quests".into(), "Ask a waifu to post a quest when they discover something worth working on."),
                    Tab::InProgress => {
                        ("No quests in progress".into(), "A quest shows here from when a waifu starts on it until it is reported.")
                    }
                    Tab::Completed => ("No completed quests yet".into(), "Completed work will be recorded here."),
                    Tab::Failed => ("No failed quests".into(), "Quests that need another attempt will appear here."),
                }
            };
            let mut empty = self.skin.panel().p(px(24.)).child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::S))
                    .child(div().text_size(px(crate::tokens::text::PANEL)).text_color(color("gold")).child(title))
                    .child(div().text_color(color("textSecondary")).child(message)),
            );
            if filtered {
                let clear = self.skin.button(
                    "journal-clear",
                    "Clear filters",
                    cx.listener(|v, _, window, cx| {
                        v.filter.scope = Scope::All;
                        v.filter.query.clear();
                        v.input.update(cx, |s, cx| s.set_value("", window, cx));
                        v.scope_input.update(cx, |s, cx| s.set_selected_index(Some(IndexPath::new(0)), window, cx));
                        v.refresh(true, cx);
                    }),
                );
                empty = empty.child(self.nav.attach(crate::keynav::FREE, "journal-clear", clear.relative(), cx).mt(px(12.)));
            }
            list = list.child(empty);
        }
        // Group projects explicitly; apply the chosen ordering within each project.
        let mut projects: Vec<&str> = self.indices.iter().map(|i| self.quests[*i].project.as_str()).collect();
        projects.sort();
        projects.dedup();
        for project in projects {
            let indices: Vec<usize> = self.indices.iter().copied().filter(|i| self.quests[*i].project == project).collect();
            list = list.child(
                div().flex_none().pt(px(4.)).text_size(px(crate::tokens::text::EMPHASIS)).text_color(color("gold")).child(format!(
                    "{} · {}",
                    if project.is_empty() { "Unspecified project" } else { basename(project) },
                    indices.len()
                )),
            );
            for row in indices.chunks(columns) {
                let mut cards = div().flex_none().flex().gap(px(crate::tokens::space::M));
                for i in row {
                    cards = cards.child(self.card(&self.quests[*i], card_width, cx));
                }
                list = list.child(cards);
            }
        }
        let mut content = div().flex_1().min_h_0().min_w_0().flex().gap(px(crate::tokens::space::L));
        if rail {
            let mut sidebar = self.skin.panel().w(px(220.)).h_full().p(px(16.)).flex_none().child(
                div()
                    .relative()
                    .flex()
                    .flex_col()
                    .h_full()
                    .min_h_0()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        div()
                            .flex()
                            .gap(px(6.))
                            .items_center()
                            .text_color(color("gold"))
                            .child(self.skin.icon("treasure-chart.png"))
                            .child("Projects & worktrees"),
                    )
                    .child({
                        let mut choices = div()
                            .id("journal-projects")
                            .track_scroll(&self.projects_scroll)
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::XS));
                        for (i, (scope, label)) in self.scopes.iter().enumerate() {
                            let count = self.quests.iter().filter(|q| self.filter.tab.contains(&q.state) && scope.contains(q)).count();
                            let is_on = self.filter.scope == *scope;
                            let title = if i == 0 { "All projects & worktrees".to_string() } else { label.clone() };
                            let tooltip = match scope {
                                Scope::Project(p) => p.clone(),
                                Scope::Workspace { path, .. } => path.clone(),
                                _ => "Across all projects".into(),
                            };
                            let choice = self.skin.control(
                                format!("journal-scope-{i}"),
                                title.clone(),
                                if is_on { Skin::SelectedCard } else { Skin::Card },
                                cx.listener(move |v, _, window, cx| {
                                    v.filter.scope = v.scopes[i].0.clone();
                                    v.scope_input.update(cx, |s, cx| s.set_selected_index(Some(IndexPath::new(i)), window, cx));
                                    v.refresh(true, cx);
                                }),
                            );
                            choices = choices.child(
                                self.nav
                                    .attach(crate::keynav::FREE, &format!("journal-scope-{i}"), choice, cx)
                                    .p(px(12.))
                                    .w_full()
                                    .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(tooltip.clone()).build(w, cx))
                                    .child(
                                        div()
                                            .relative()
                                            .flex()
                                            .items_center()
                                            .gap(px(crate::tokens::space::S))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .flex_1()
                                                    .text_size(px(crate::tokens::text::BODY))
                                                    .line_clamp(2)
                                                    .text_ellipsis()
                                                    .child(title),
                                            )
                                            .child(div().text_color(color("gold")).child(count.to_string())),
                                    ),
                            );
                        }
                        choices
                    }),
            );
            sidebar = sidebar.min_h_0();
            content = content.child(sidebar);
        }
        content = content.child(list);
        let ended = self.nav.end(window, cx);
        if ended.moved.is_some() {
            cx.notify();
        }
        if ended.lost {
            window.focus(&self.focus, cx);
        }
        div()
            .id("quest-board")
            .track_focus(&self.focus)
            .tab_group()
            // The search field keeps Up and Down for itself otherwise: read first, they leave it.
            .capture_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                let key = ev.keystroke.key.as_str();
                if matches!(key, "up" | "down")
                    && !ev.keystroke.modifiers.modified()
                    && gpui::Focusable::focus_handle(v.input.read(cx), cx).is_focused(w)
                {
                    v.key(key, w, cx);
                }
            }))
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                if ev.keystroke.key == "escape" {
                    cx.emit(JournalEvent::Close);
                    cx.stop_propagation();
                    return;
                }
                if ev.keystroke.modifiers.modified() {
                    return;
                }
                v.key(ev.keystroke.key.as_str(), w, cx);
            }))
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .font_family(crate::tokens::UI_FONT)
            .text_size(px(crate::tokens::text::EMPHASIS))
            .text_color(color("textPrimary"))
            .child(controls)
            .child(content)
            .child(div().flex_none().text_size(px(crate::tokens::text::BODY)).text_color(color("textSecondary")).child(format!(
                "{} shown · {} quests in the journal",
                self.indices.len(),
                self.quests.len()
            )))
    }
}
