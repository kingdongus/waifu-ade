//! Hall of Legends: historical recognition, using the shared RPG chrome.
//! Cached independently of world animation; selection is always a character ID.
use crate::rpg::{RpgUi, Skin, color};
use companion_chat::extras::Roster;
use companion_hub::{
    hall as model,
    panels::{Completion, Row, fmt_metric},
    world::{Member, basename},
};
use companion_state::observe::ObservedQuest;
use gpui::{AnyElement, Context, Div, Entity, FocusHandle, Focusable, Role, ScrollHandle, SharedString, Window, div, prelude::*, px};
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
pub enum HallEvent {
    Close,
    Quest(String),
    Locate(String),
    Chat(String),
}
pub struct HallData {
    pub groups: Vec<Completion>,
    pub quests: Rc<Vec<ObservedQuest>>,
    pub live: Vec<Member>,
    pub ready: bool,
    pub warnings: Vec<String>,
}
pub struct HallView {
    skin: RpgUi,
    repo: PathBuf,
    roster: Arc<Roster>,
    data: HallData,
    rows: Vec<Row>,
    projects: Vec<String>,
    project: Option<String>,
    selected: Option<String>,
    query: String,
    input: Entity<InputState>,
    scope: Entity<SelectState<Vec<Choice>>>,
    width: f32,
    limit: usize,
    contribution_limit: usize,
    detail_open: bool,
    detail_focus: FocusHandle,
    focus_detail: bool,
    focus_on_open: bool,
    launcher: Option<FocusHandle>,
    rank_focus: Option<FocusHandle>,
    scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    renders: usize,
    /// The hall itself, which keeps the keyboard when none of its controls has it.
    focus: FocusHandle,
    /// The arrow keys' map: the waifus' cards and the detail's buttons, by where they are drawn.
    nav: crate::keynav::KeyNav,
    /// The first control of the detail as last drawn: where an arrow goes from the detail itself.
    detail_entry: std::cell::RefCell<Option<String>>,
}
impl gpui::EventEmitter<HallEvent> for HallView {}
impl HallView {
    pub fn new(repo: PathBuf, roster: Arc<Roster>, skin: RpgUi, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search waifus…"));
        let scope = cx
            .new(|cx| SelectState::new(vec![Choice { id: "0".into(), title: "All projects".into() }], Some(IndexPath::new(0)), window, cx));
        cx.subscribe_in(&input, window, |v, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::Change) {
                v.query = v.input.read(cx).value().to_string();
                v.limit = model::PAGE_SIZE;
                v.scroll.set_offset(Default::default());
                cx.notify();
            }
            if matches!(ev, InputEvent::PressEnter { shift: false, secondary: false })
                && let Some(i) = v.indices().first()
            {
                let id = v.rows[*i].character.clone();
                v.select(&id, window, cx);
            }
        })
        .detach();
        cx.subscribe(&scope, |v, _, ev: &SelectEvent<Vec<Choice>>, cx| {
            let SelectEvent::Confirm(Some(key)) = ev else { return };
            v.project = key.parse::<usize>().ok().and_then(|i| i.checked_sub(1)).and_then(|i| v.projects.get(i)).cloned();
            v.rebuild();
            v.limit = model::PAGE_SIZE;
            v.scroll.set_offset(Default::default());
            cx.notify();
        })
        .detach();
        Self {
            skin,
            repo,
            roster,
            data: HallData { groups: vec![], quests: Rc::new(vec![]), live: vec![], ready: false, warnings: vec![] },
            rows: vec![],
            projects: vec![],
            project: None,
            selected: None,
            query: String::new(),
            input,
            scope,
            width: 1100.,
            limit: model::PAGE_SIZE,
            contribution_limit: 12,
            detail_open: false,
            detail_focus: cx.focus_handle(),
            focus_detail: false,
            focus_on_open: false,
            launcher: None,
            rank_focus: None,
            scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            nav: Default::default(),
            detail_entry: Default::default(),
            renders: 0,
        }
    }
    pub fn open(&mut self, cx: &mut Context<Self>) {
        self.focus_on_open = true;
        cx.notify();
    }
    pub fn restore_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = &self.launcher {
            window.focus(f, cx)
        }
    }
    fn rebuild(&mut self) {
        self.rows = model::ranked(&self.data.groups, self.project.as_deref());
        self.selected = model::selection(&self.rows, self.selected.as_deref());
    }
    pub fn set_data(&mut self, data: HallData, width: f32, window: &mut Window, cx: &mut Context<Self>) {
        let changed = data.groups != self.data.groups;
        let notify = changed
            || data.quests != self.data.quests
            || data.live != self.data.live
            || data.ready != self.data.ready
            || data.warnings != self.data.warnings
            || (width - self.width).abs() > 0.5;
        self.data = data;
        self.width = width;
        if changed {
            let projects = model::projects(&self.data.groups);
            if projects != self.projects {
                self.projects = projects;
                if self.project.as_ref().is_some_and(|p| !self.projects.contains(p)) {
                    self.project = None;
                }
                let selected = self.project.as_ref().and_then(|p| self.projects.iter().position(|v| v == p)).map_or(0, |i| i + 1);
                let choices = std::iter::once(Choice { id: "0".into(), title: "All projects".into() })
                    .chain(self.projects.iter().enumerate().map(|(i, p)| Choice { id: (i + 1).to_string(), title: self.project_name(p) }))
                    .collect();
                self.scope.update(cx, |s, cx| {
                    s.set_items(choices, window, cx);
                    s.set_selected_index(Some(IndexPath::new(selected)), window, cx)
                });
            }
            self.rebuild();
        }
        if notify {
            cx.notify();
        }
    }
    fn project_name(&self, p: &str) -> String {
        if p.is_empty() {
            "Unspecified project".into()
        } else if self.projects.iter().filter(|v| basename(v) == basename(p)).count() > 1 {
            p.into()
        } else {
            basename(p).into()
        }
    }
    fn name(&self, id: &str) -> String {
        self.roster.characters.get(id).map_or_else(|| id.into(), |c| c.name.clone())
    }
    fn plate(&self, id: &str) -> gpui::Rgba {
        self.roster.characters.get(id).map_or(color("textPrimary"), |c| crate::ui::parse_hex(&c.plate))
    }
    fn portrait(&self, id: &str, side: f32) -> AnyElement {
        if self.roster.characters.contains_key(id) {
            crate::ui::portrait(&self.repo, id, "idle", side, false)
        } else {
            div()
                .size(px(side))
                .flex_none()
                .flex()
                .items_center()
                .justify_center()
                .text_size(px(side / 2.))
                .text_color(color("gold"))
                .child("?")
                .into_any_element()
        }
    }
    fn art(&self, file: &str, width: f32) -> AnyElement {
        self.skin.art(&format!("hall/{file}"), width)
    }
    fn indices(&self) -> Vec<usize> {
        let q = self.query.trim().to_lowercase();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| q.is_empty() || self.name(&r.character).to_lowercase().contains(&q) || r.character.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }
    fn select(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.as_deref() != Some(id) {
            self.detail_scroll.set_offset(Default::default());
            self.contribution_limit = 12;
        }
        self.selected = Some(id.into());
        self.detail_open = true;
        self.rank_focus = window.focused(cx);
        self.focus_detail = true;
        cx.notify();
    }
    fn back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.detail_open = false;
        if let Some(f) = &self.rank_focus {
            window.focus(f, cx)
        } else {
            window.focus(&self.input.read(cx).focus_handle(cx), cx)
        }
        cx.notify();
    }
    pub fn debug(&self) -> String {
        format!(
            "hall: rows={} results={} selected={:?} project={:?} detail={} podium={} sidebar={} shown={} scroll={:?} renders={} first={:?} selected_rank={:?} keyboard={:?}",
            self.rows.len(),
            self.indices().len(),
            self.selected,
            self.project,
            self.detail_open,
            model::layout(self.width).0,
            model::layout(self.width).1,
            self.indices().len().min(self.limit),
            self.scroll.offset(),
            self.renders,
            self.rows.first().map(|r| &r.character),
            self.rows.iter().position(|r| Some(&r.character) == self.selected.as_ref()).map(|i| i + 1),
            self.nav.held()
        )
    }
    /// Puts a control of the detail in the arrow keys' map, noting the first.
    fn at_detail(&self, id: &str, el: gpui::Stateful<Div>, cx: &gpui::App) -> gpui::Stateful<Div> {
        self.detail_entry.borrow_mut().get_or_insert_with(|| id.to_string());
        self.at(id, el, cx)
    }
    /// Puts a control in the arrow keys' map.
    fn at(&self, id: &str, el: gpui::Stateful<Div>, cx: &gpui::App) -> gpui::Stateful<Div> {
        self.nav.attach(crate::keynav::FREE, id, el.relative(), cx)
    }
    /// The arrow keys: through the cards and the detail by where they are drawn; Down from the search goes to
    /// the first card (or the chosen one), Up from the top back to the search.
    fn key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) {
        use crate::keynav::{Dir, FREE};
        let Some(dir) = Dir::of(key) else { return };
        let handles = [&self.scroll, &self.detail_scroll];
        let in_search = self.input.read(cx).focus_handle(cx).is_focused(window);
        let from = self.nav.focused(window);
        if in_search {
            if dir != Dir::Down {
                return;
            }
            if let Some((_, id)) = self.nav.go(FREE, window, cx) {
                self.nav.reveal_in(&id, &handles);
            }
        } else if self.detail_focus.is_focused(window) {
            // The detail itself has the keyboard (as it opens): on to its first control.
            let Some(first) = self.detail_entry.borrow().clone() else { return };
            if self.nav.focus(&first, window, cx).is_some() {
                self.nav.reveal_in(&first, &handles);
            }
        } else if self.nav.arrow(key, window, cx, &handles).is_none() {
            if from.is_none() && self.focus.is_focused(window) {
                self.nav.go(FREE, window, cx);
            } else if dir == Dir::Up && from.is_some() {
                window.focus(&self.input.read(cx).focus_handle(cx), cx);
            } else {
                return;
            }
        }
        cx.stop_propagation();
        cx.notify();
    }
    fn stat(&self, label: &str, value: String, icon: &str) -> Div {
        div().min_w_0().flex_1().flex().items_center().gap(px(crate::tokens::space::S)).child(self.art(icon, 24.)).child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(div().text_size(px(crate::tokens::text::PANEL)).text_color(color("gold")).child(value))
                .child(div().text_size(px(crate::tokens::text::CAPTION)).text_color(color("textSecondary")).child(label.to_string())),
        )
    }
    fn heading(&self, text: &str) -> Div {
        div()
            .flex_none()
            .font_family(crate::tokens::HEADING_FONT)
            .text_size(px(crate::tokens::text::PANEL))
            .text_color(color("gold"))
            .child(text.to_string())
    }
    fn rank_card(&self, i: usize, width: f32, cx: &mut Context<Self>) -> AnyElement {
        let row = &self.rows[i];
        let id = row.character.clone();
        let name = self.name(&id);
        let body = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .text_color(color("textPrimary"))
            .child(
                div().font_family(crate::tokens::HEADING_FONT).text_size(px(crate::tokens::text::SECTION)).child(format!("Rank {}", i + 1)),
            )
            .child(format!("{} completed quest{}", row.completed, if row.completed == 1 { "" } else { "s" }))
            .child(format!("{} average impact", fmt_metric(row.impact)))
            .children((self.selected.as_ref() == Some(&id)).then(|| div().text_color(color("gold")).child("Selected")));
        let selected_id = id.clone();
        let details = self.skin.party_button(
            format!("hall-details-{id}"),
            "View contributions",
            cx.listener(move |v, _, w, cx| v.select(&selected_id, w, cx)),
        );
        let footer = div().w_full().child(
            self.at(&format!("hall-details-{id}"), details, cx)
                .w_full()
                .min_h(px(32.))
                .py(px(4.))
                .px(px(6.))
                .text_size(px(crate::tokens::text::BODY)),
        );
        crate::party_cards::card(
            &self.skin,
            &self.repo,
            format!("hall-rank-{id}"),
            width as f64,
            name,
            self.plate(&id),
            &row.character,
            "idle",
            false,
            false,
            body,
            footer,
            cx.listener(move |v, _, w, cx| v.select(&id, w, cx)),
            Some(&self.nav),
            cx,
        )
        .into_any_element()
    }
    fn detail(&self, sidebar: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some((rank, row)) = self.selected.as_ref().and_then(|id| self.rows.iter().enumerate().find(|(_, r)| &r.character == id)) else {
            return div().into_any_element();
        };
        let mut body = div().relative().flex().flex_col().gap(px(crate::tokens::space::M));
        if !sidebar {
            let back = self.skin.button("hall-back", "← Back to honor roll", cx.listener(|v, _, w, cx| v.back(w, cx)));
            body = body.child(self.at_detail("hall-back", back, cx).w_full());
        }
        let side = 96.;
        body = body.child(self.heading("Waifu detail")).child(
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .child(self.portrait(&row.character, side))
                .child(
                    div()
                        .text_size(px(crate::tokens::text::PANEL))
                        .text_center()
                        .text_color(self.plate(&row.character))
                        .child(copyable("hall-detail-name", self.name(&row.character))),
                )
                .child(div().text_color(color("textSecondary")).child(format!("Rank {} · All time", rank + 1))),
        );
        for (label, value, icon) in [
            ("Completed quests", row.completed.to_string(), "quest_scroll"),
            ("Avg. impact / 5", fmt_metric(row.impact), "payoff_coin"),
            ("Avg. effort / 5", fmt_metric(row.effort), "effort_hourglass"),
            ("Projects", row.projects.len().to_string(), "renown_star"),
        ] {
            body = body.child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .items_center()
                    .pb(px(6.))
                    .border_b_1()
                    .border_color(crate::ui::hex(0x454050))
                    .child(self.art(&format!("icons/{icon}_16.png"), 16.))
                    .child(div().min_w_0().flex_1().text_color(color("textSecondary")).child(label))
                    .child(div().text_color(color("gold")).child(copyable(&format!("hall-value-{icon}"), value))),
            );
        }
        let mut live: Vec<_> = self
            .data
            .live
            .iter()
            .filter(|m| m.character == row.character && self.project.as_ref().is_none_or(|p| m.project == *p))
            .collect();
        live.sort_by_key(|m| (&m.project, &m.terminal));
        for m in live.iter().take(4) {
            let terminal = m.terminal.clone();
            let chat = terminal.clone();
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::XS))
                    .child(div().text_size(px(crate::tokens::text::BODY)).text_color(color("textSecondary")).child(format!(
                        "Live · {} · {}",
                        basename(&m.project),
                        m.terminal
                    )))
                    .child(
                        div()
                            .flex()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                crate::ui::icon_only(
                                    self.at_detail(
                                        &format!("hall-chat-{chat}"),
                                        self.skin.button(
                                            format!("hall-chat-{chat}"),
                                            "",
                                            cx.listener(move |_, _, _, cx| cx.emit(HallEvent::Chat(chat.clone()))),
                                        ),
                                        cx,
                                    ),
                                    crate::ui::ActionIcon::Chat,
                                    "Open chat",
                                )
                                .flex_1(),
                            )
                            .child(
                                crate::ui::icon_only(
                                    self.at_detail(
                                        &format!("hall-locate-{terminal}"),
                                        self.skin.button(
                                            format!("hall-locate-{terminal}"),
                                            "",
                                            cx.listener(move |_, _, _, cx| cx.emit(HallEvent::Locate(terminal.clone()))),
                                        ),
                                        cx,
                                    ),
                                    crate::ui::ActionIcon::Locate,
                                    "Locate on its island",
                                )
                                .flex_1(),
                            ),
                    ),
            );
        }
        body = body.child(div().pt(px(6.)).text_color(color("gold")).child("Contributions"));
        for p in &row.projects {
            body = body.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::XS))
                    .child(div().text_size(px(crate::tokens::text::EMPHASIS)).child(self.project_name(&p.project)))
                    .child(div().text_size(px(crate::tokens::text::BODY)).text_color(color("textSecondary")).child(format!(
                        "{} quest{} · {} impact · {} effort",
                        p.completed,
                        if p.completed == 1 { "" } else { "s" },
                        fmt_metric(p.impact),
                        fmt_metric(p.effort)
                    ))),
            );
        }
        let mut quests: Vec<_> = self
            .data
            .quests
            .iter()
            .filter(|q| {
                q.state == "completed"
                    && q.attempt.as_ref().is_some_and(|a| a.character == row.character)
                    && self.project.as_ref().is_none_or(|p| q.project == *p)
            })
            .collect();
        quests.sort_by_key(|q| std::cmp::Reverse(q.updated));
        let available = quests.len();
        for q in quests.into_iter().take(self.contribution_limit) {
            let id = q.id.clone();
            let quest = self.skin.control(
                format!("hall-quest-{id}"),
                format!("Open completed quest: {}", q.title),
                Skin::HallLeader,
                cx.listener(move |_, _, _, cx| cx.emit(HallEvent::Quest(id.clone()))),
            );
            body = body.child(
                self.at_detail(&format!("hall-quest-{}", q.id), quest, cx).w_full().p(px(12.)).child(
                    div()
                        .relative()
                        .flex()
                        .flex_col()
                        .gap(px(crate::tokens::space::XS))
                        .child(div().line_clamp(2).text_ellipsis().child(q.title.clone()))
                        .child(
                            div()
                                .text_color(color("textSecondary"))
                                .text_size(px(crate::tokens::text::CAPTION))
                                .child(format!("{} · Open quest ›", self.project_name(&q.project))),
                        ),
                ),
            );
        }
        if available > self.contribution_limit {
            let more = self.skin.button(
                "hall-more-quests",
                "More contributions",
                cx.listener(|v, _, _, cx| {
                    v.contribution_limit += 12;
                    cx.notify()
                }),
            );
            body = body.child(self.at_detail("hall-more-quests", more, cx));
        }
        let missing = row.completed.saturating_sub(available as u64);
        if missing > 0 {
            body = body.child(div().text_size(px(crate::tokens::text::BODY)).text_color(color("textSecondary")).child(format!(
                "{missing} other completed quest{} retained in these totals. Their cards are no longer available.",
                if missing == 1 { " is" } else { "s are" }
            )));
        }
        div()
            .id("hall-detail")
            .track_focus(&self.detail_focus)
            .tab_group()
            .role(Role::Region)
            .aria_label(format!("{} contributions", self.name(&row.character)))
            .relative()
            .min_w_0()
            .min_h_0()
            .h_full()
            .when(sidebar, |d| d.w(px(300.)).flex_none())
            .when(!sidebar, |d| d.flex_1())
            .child(self.skin.chrome(Skin::HallDetail))
            .p(px(16.))
            .child(
                div()
                    .id("hall-detail-scroll")
                    .relative()
                    .h_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.detail_scroll)
                    .vertical_scrollbar(&self.detail_scroll)
                    .child(body),
            )
            .into_any_element()
    }
}
impl gpui::Render for HallView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.renders += 1;
        self.skin.begin();
        self.nav.reveal_pending(&[&self.scroll, &self.detail_scroll]);
        self.nav.begin(&[crate::keynav::FREE]);
        self.detail_entry.borrow_mut().take();
        // The keyboard comes into the honor roll on the chosen waifu's card, or the first.
        if let Some(id) = self.selected.clone().or_else(|| self.indices().first().map(|i| self.rows[*i].character.clone())) {
            self.nav.home(crate::keynav::FREE, &format!("hall-rank-{id}-open"));
        }
        if self.focus_on_open {
            self.focus_on_open = false;
            self.launcher = window.focused(cx);
            window.focus(&self.input.read(cx).focus_handle(cx), cx);
        }
        if self.focus_detail {
            self.focus_detail = false;
            window.focus(&self.detail_focus, cx);
        }
        let (podium, sidebar) = model::layout(self.width);
        let indices = self.indices();
        let projects: std::collections::HashSet<_> = self.rows.iter().flat_map(|r| r.projects.iter().map(|p| &p.project)).collect();
        let count = self.rows.iter().map(|r| r.completed).sum::<u64>();
        let compact = self.width < 500.;
        let mut top = div().flex_none().flex().flex_col().gap(px(crate::tokens::space::S));
        top = top.child(
            div()
                .flex()
                .gap(px(crate::tokens::space::M))
                .items_center()
                .child(self.stat("Quests", count.to_string(), "icons/quest_scroll_16.png"))
                .child(self.stat("Waifus", self.rows.len().to_string(), "icons/medal_gold_32.png"))
                .when(!compact, |d| d.child(self.stat("Projects", projects.len().to_string(), "icons/renown_star_16.png")))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .text_color(color("textSecondary"))
                        .text_size(px(crate::tokens::text::BODY))
                        .child("All time")
                        .child(crate::ui::info(
                            "hall-metric-description",
                            format!("{} A dash stands for a value nobody gave.", model::METRICS),
                        )),
                ),
        );
        let search = div()
            .min_w_0()
            .flex_1()
            .min_h(px(32.))
            .py(px(4.))
            .px(px(6.))
            .text_size(px(crate::tokens::text::BODY))
            .child(Input::new(&self.input).cleanable(true).w_full().h(px(44.)));
        let filter = self
            .skin
            .panel()
            .min_w_0()
            .min_h(px(32.))
            .py(px(4.))
            .px(px(6.))
            .text_size(px(crate::tokens::text::BODY))
            .px(px(8.))
            .child(Select::new(&self.scope).appearance(false).w_full().h(px(44.)));
        top = top.child(
            div().flex().gap(px(crate::tokens::space::S)).child(search).child(filter.w(px(if compact { 140. } else { 230. })).flex_none()),
        );
        for warning in &self.data.warnings {
            top = top.child(
                div()
                    .text_color(color("starting"))
                    .text_size(px(crate::tokens::text::BODY))
                    .line_clamp(2)
                    .text_ellipsis()
                    .child(warning.clone()),
            );
        }
        let drawer = self.detail_open && !sidebar && self.selected.is_some();
        let content = if drawer {
            self.detail(false, cx)
        } else {
            let list_width = self.width - if sidebar { 316. } else { 0. };
            let mut list = div()
                .id("hall-honour-roll")
                .role(Role::List)
                .aria_label("Waifus in rank order")
                .flex_1()
                .min_w_0()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .vertical_scrollbar(&self.scroll)
                .flex()
                .flex_col()
                .gap(px(crate::tokens::space::S));
            if indices.is_empty() {
                let filtered = !self.query.trim().is_empty() || self.project.is_some();
                let (title, message) = if !self.data.ready {
                    ("Loading the Hall…", "Gathering recorded contributions.")
                } else if filtered {
                    ("No matching waifus", "Try another name or project.")
                } else {
                    ("Your legends begin here", "Complete a quest to honor the waifu who finished it.")
                };
                list = list.child(
                    div().relative().child(self.skin.chrome(Skin::Hall)).p(px(24.)).child(
                        div()
                            .relative()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap(px(crate::tokens::space::M))
                            .child(self.art("decor/hall_crest_96.png", 96.))
                            .child(self.heading(title))
                            .child(div().text_color(color("textSecondary")).text_center().child(message)),
                    ),
                );
            }
            let featured = podium && self.query.trim().is_empty() && !indices.is_empty();
            let mut skip = 0;
            if featured {
                skip = indices.len().min(3);
                let w = crate::party_cards::width(list_width as f64) as f32;
                let mut cards = div().flex().flex_wrap().items_start().gap(px(crate::tokens::space::L));
                for index in indices.iter().take(skip) {
                    cards = cards.child(self.rank_card(*index, w, cx));
                }
                list = list.child(self.heading("Legendary waifus")).child(cards);
            }
            if indices.len() > skip {
                list = list.child(self.heading("Honor roll"));
            }
            let mut cards = div().flex().flex_wrap().items_start().gap(px(crate::tokens::space::L));
            for i in indices.iter().skip(skip).take(self.limit.saturating_sub(skip)) {
                cards = cards.child(self.rank_card(*i, crate::party_cards::width(list_width as f64) as f32, cx));
            }
            list = list.child(cards);
            if indices.len() > self.limit {
                let more = self.skin.button(
                    "hall-more",
                    format!("Show more · {} of {}", self.limit, indices.len()),
                    cx.listener(|v, _, _, cx| {
                        v.limit += model::PAGE_SIZE;
                        cx.notify()
                    }),
                );
                list = list.child(self.at("hall-more", more, cx).w_full());
            }
            div()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .flex()
                .gap(px(crate::tokens::space::L))
                .child(list)
                .when(sidebar && self.selected.is_some(), |d| d.child(self.detail(true, cx)))
                .into_any_element()
        };
        let ended = self.nav.end(window, cx);
        if ended.moved.is_some() {
            cx.notify();
        }
        if ended.lost {
            window.focus(&self.focus, cx);
        }
        div()
            .id("hall-of-legends")
            .track_focus(&self.focus)
            .tab_group()
            // The search field keeps Down for itself otherwise: read first, it leaves the field.
            .capture_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                if ev.keystroke.key == "down" && !ev.keystroke.modifiers.modified() && v.input.read(cx).focus_handle(cx).is_focused(w) {
                    v.key("down", w, cx);
                }
            }))
            .role(Role::Region)
            .aria_label("Hall of Legends, all-time completed quest rankings")
            .size_full()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .font_family(crate::tokens::UI_FONT)
            .text_size(px(crate::tokens::text::BODY))
            .text_color(color("textPrimary"))
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                if ev.keystroke.key == "escape" {
                    if v.detail_open && !model::layout(v.width).1 {
                        v.back(w, cx)
                    } else {
                        cx.emit(HallEvent::Close)
                    }
                    cx.stop_propagation();
                } else if !ev.keystroke.modifiers.modified() {
                    v.key(ev.keystroke.key.as_str(), w, cx);
                }
            }))
            .child(top)
            .child(content)
    }
}

/// Detail values can be selected and copied. Treat names as plain text.
fn copyable(id: &str, text: String) -> AnyElement {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    gpui_component::text::TextView::markdown(SharedString::from(id.to_string()), escaped).selectable(true).into_any_element()
}
