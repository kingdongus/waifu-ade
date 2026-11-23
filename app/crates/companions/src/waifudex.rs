//! Character definitions, recorded history and explicit new-session dispatch.
use crate::{
    DIM, Main, PanelKind,
    rpg::{RpgUi, Skin},
    ui::{hex, parse_hex},
};
use companion_chat::extras::Roster;
use companion_hub::world::Member;
use gpui::{AnyElement, Context, Entity, FocusHandle, MouseButton, SharedString, Window, div, img, prelude::*, px};
use gpui_component::{
    checkbox::Checkbox,
    input::{Input, InputEvent, InputState},
    switch::Switch,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};
pub(crate) mod dispatch;
mod stage;
use stage::StageView;

fn button(id: String, label: String) -> gpui::Stateful<gpui::Div> {
    crate::panels::button(id, label.clone())
        .focusable()
        .tab_index(0)
        .role(gpui::Role::Button)
        .aria_label(label)
        .focus_visible(|d| d.border_2().border_color(hex(0xe3d7a3)))
}
fn fitted_name_size(window: &Window, name: &str, width: f32, maximum: f32) -> f32 {
    let run = gpui::TextRun {
        len: name.len(),
        font: gpui::font(crate::tokens::UI_FONT),
        color: hex(0xffffff).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window.text_system().shape_line(name.to_string().into(), px(maximum), &[run], None);
    maximum * (width.max(1.) / f32::from(line.width).max(1.)).min(1.)
}
fn trap_tab(focus: &FocusHandle, e: &gpui::KeyDownEvent, w: &mut Window, cx: &mut gpui::App) {
    for _ in 0..1024 {
        if e.keystroke.modifiers.shift {
            w.focus_prev(cx);
        } else {
            w.focus_next(cx);
        }
        if focus.contains_focused(w, cx) {
            break;
        }
    }
    w.prevent_default();
    cx.stop_propagation();
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Favorites,
    Deployed,
}
#[derive(Default)]
pub(crate) struct Collection {
    query: Option<Entity<InputState>>,
    filter: Filter,
    mini: BTreeMap<String, Entity<StageView>>,
    focuses: BTreeMap<String, FocusHandle>,
    memory: Option<BTreeMap<String, String>>,
    memory_loading: bool,
}
fn ordered_ids(roster: &Roster) -> Vec<String> {
    let mut ids: Vec<_> = roster.characters.keys().cloned().collect();
    ids.sort_by(|a, b| roster.characters[a].name.to_lowercase().cmp(&roster.characters[b].name.to_lowercase()).then(a.cmp(b)));
    ids
}
fn includes(name: &str, id: &str, query: &str, filter: Filter, favorites: &BTreeSet<String>, deployed: bool) -> bool {
    name.to_lowercase().contains(&query.to_lowercase())
        && match filter {
            Filter::All => true,
            Filter::Favorites => favorites.contains(id),
            Filter::Deployed => deployed,
        }
}
#[derive(Clone, Default)]
struct Record {
    defeated: String,
    quests: String,
    projects: String,
    memories: String,
}
fn record(label: &str, value: &str) -> gpui::Div {
    div()
        .flex_1()
        .min_w(px(90.))
        .flex()
        .flex_col()
        .gap(px(crate::tokens::space::XS))
        .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(label.to_owned()))
        .child(div().text_size(px(crate::tokens::text::EMPHASIS)).child(value.to_owned()))
}
impl Main {
    fn dex_record(&self, id: &str) -> Record {
        let tracked = self.snapshot.as_ref().and_then(|s| s.quests.as_ref());
        let unavailable = if self.observe_error.is_some() { "Unavailable" } else { "Loading…" };
        let quests = tracked.map_or_else(
            || unavailable.into(),
            |q| q.completed.iter().filter(|c| c.character == id).map(|c| c.count).sum::<u64>().to_string(),
        );
        let projects = tracked.map_or_else(
            || unavailable.into(),
            |q| {
                q.completed
                    .iter()
                    .filter(|c| c.character == id && c.count > 0)
                    .map(|c| &c.project)
                    .collect::<BTreeSet<_>>()
                    .len()
                    .to_string()
            },
        );
        Record {
            defeated: self.bestiary_progress.actor_defeats(id),
            quests,
            projects,
            memories: self.waifudex.memory.as_ref().and_then(|m| m.get(id)).cloned().unwrap_or("Loading…".into()),
        }
    }
    fn dex_memories(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        // The current personal-memory policy explicitly maps a character definition ID to
        // its persistent owner. Never substitute a session terminal or display name here.
        self.waifudex_preview = None;
        if !self.panel_open(PanelKind::Memories) {
            self.toggle_panel(PanelKind::Memories, cx);
        }
        self.raise("panel-memories");
        self.memories.update(cx, |m, cx| m.open_character(id, "", w, cx));
    }
    fn open_waifudex_preview(&mut self, id: &str, ids: Vec<String>, w: &mut Window, cx: &mut Context<Self>) {
        let previous = w.focused(cx);
        for stage in self.waifudex.mini.values() {
            stage.update(cx, |s, cx| s.play(false, cx));
        }
        let records = ids.iter().map(|id| (id.clone(), self.dex_record(id))).collect();
        let preview = cx.new(|cx| {
            CharacterPreview::new(
                self.repo.clone(),
                self.roster.clone(),
                id,
                ids,
                records,
                self.hub_members.clone(),
                self.settings.reduced_motion,
                cx,
            )
        });
        let focus = preview.read(cx).focus.clone();
        w.focus(&focus, cx);
        cx.subscribe_in(&preview, w, move |m, _, event: &PreviewEvent, w, cx| {
            match event {
                PreviewEvent::Close => {
                    m.waifudex_preview = None;
                    if let Some(f) = &previous {
                        w.focus(f, cx);
                    }
                }
                PreviewEvent::Memories(id) => m.dex_memories(id, w, cx),
                PreviewEvent::Dispatch(id) => m.open_dex_dispatch(id, w, cx),
                PreviewEvent::Jump(terminal) => {
                    m.waifudex_preview = None;
                    m.jump_to_member(terminal, w, cx);
                }
            }
            cx.notify();
        })
        .detach();
        self.waifudex_preview = Some(preview);
        cx.notify();
    }
    pub(crate) fn waifudex_panel(&mut self, list_w: f64, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.refresh_bestiary(false, cx);
        if self.waifudex.query.is_none() {
            let query = cx.new(|cx| InputState::new(w, cx).placeholder("Search waifus…"));
            cx.subscribe(&query, |_, _, _: &InputEvent, cx| cx.notify()).detach();
            self.waifudex.query = Some(query);
        }
        if self.waifudex.memory.is_none() && !self.waifudex.memory_loading {
            self.waifudex.memory_loading = true;
            let home = self.app_home.clone();
            let ids = ordered_ids(&self.roster);
            let task = cx.background_executor().spawn(async move {
                ids.into_iter()
                    .map(|id| {
                        let count =
                            companion_state::memories::read(&home, &id).map(|m| m.len().to_string()).unwrap_or("Unavailable".into());
                        (id, count)
                    })
                    .collect()
            });
            cx.spawn(async move |this, cx| {
                let result = task.await;
                let _ = this.update(cx, |m, cx| {
                    m.waifudex.memory = Some(result);
                    m.waifudex.memory_loading = false;
                    cx.notify();
                });
            })
            .detach();
        }
        let query = self.waifudex.query.as_ref().unwrap().clone();
        let search = query.read(cx).value().to_string();
        let ids: Vec<_> = ordered_ids(&self.roster)
            .into_iter()
            .filter(|id| {
                includes(
                    &self.roster.characters[id].name,
                    id,
                    &search,
                    self.waifudex.filter,
                    &self.settings.favorite_characters,
                    self.hub_members.iter().any(|m| &m.character == id),
                )
            })
            .collect();
        if let Some(preview) = &self.waifudex_preview {
            let records = preview.read(cx).ids.iter().map(|id| (id.clone(), self.dex_record(id))).collect();
            preview.update(cx, |p, _| {
                p.records = records;
                p.sessions = self.hub_members.clone();
                p.reduced = self.settings.reduced_motion;
            });
        }
        let mut toolbar = div()
            .w_full()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(crate::tokens::space::S))
            .child(div().flex_1().min_w(px(160.)).child(Input::new(&query).cleanable(true).aria_label("Search the Waifudex")));
        for (filter, label) in [(Filter::All, "All"), (Filter::Favorites, "Favorites"), (Filter::Deployed, "Deployed")] {
            let filter_id = format!("dex-filter-{label}");
            toolbar = toolbar.child(
                self.reach(&filter_id, button(filter_id.clone(), label.into()), cx)
                    .when(self.waifudex.filter == filter, |d| d.bg(hex(0x565468)))
                    .on_click(cx.listener(move |m, _, _, cx| {
                        m.waifudex.filter = filter;
                        cx.notify();
                    })),
            );
        }
        let gap = crate::tokens::space::L as f64;
        let available = (list_w - 16.).max(180.);
        let columns = ((available + gap) / 276.).floor().max(1.);
        let width = ((available - (columns - 1.) * gap) / columns).min(340.) as f32;
        let mut grid = div().w_full().flex().flex_wrap().items_start().gap(px(crate::tokens::space::L));
        // The keyboard comes into the Waifudex on its first card.
        if let (Some(nav), Some(first)) = (&self.building_nav, ids.first()) {
            nav.home(crate::keynav::FREE, &format!("waifudex-{first}-open"));
        }
        for id in &ids {
            let c = self.roster.characters[id].clone();
            let rec = self.dex_record(id);
            let sessions = self.hub_members.iter().filter(|m| &m.character == id).count();
            let enabled = !self.settings.disabled_characters.contains(id);
            let favorite = self.settings.favorite_characters.contains(id);
            let mini = self
                .waifudex
                .mini
                .entry(id.clone())
                .or_insert_with(|| {
                    cx.new(|_| StageView::new(self.repo.clone(), id.clone(), c.plate.clone(), true, self.settings.reduced_motion))
                })
                .clone();
            if mini.read(cx).reduced != self.settings.reduced_motion {
                mini.update(cx, |s, cx| {
                    s.reduced = self.settings.reduced_motion;
                    s.play(s.walking, cx);
                });
            }
            let open_id = id.clone();
            let snapshot = ids.clone();
            let memory_id = id.clone();
            let dispatch_id = id.clone();
            let fav_id = id.clone();
            let random_id = id.clone();
            let focus = if let Some(f) = self.waifudex.focuses.get(id) {
                f.clone()
            } else {
                let focus = cx.focus_handle().tab_index(0).tab_stop(true);
                let focus_mini = mini.clone();
                cx.on_focus(&focus, w, move |_, _, cx| {
                    focus_mini.update(cx, |s, cx| s.play(true, cx));
                })
                .detach();
                let blur_mini = mini.clone();
                cx.on_blur(&focus, w, move |_, _, cx| blur_mini.update(cx, |s, cx| s.play(false, cx))).detach();
                self.waifudex.focuses.insert(id.clone(), focus.clone());
                focus
            };
            let hover_mini = mini.clone();
            let key_id = open_id.clone();
            let key_snapshot = snapshot.clone();
            let name_size = fitted_name_size(w, &c.name, width - 28., 17.);
            let name = c.name.clone();
            let fallback = name.clone();
            let portrait = div()
                .relative()
                .w_full()
                .h(px(width))
                .p(px(10.))
                .bg(hex(0x13131e))
                .child(
                    img(crate::ui::portrait_path(&self.repo, id, "idle", false))
                        .size(px(width - 20.))
                        .object_fit(gpui::ObjectFit::Contain)
                        .with_fallback(move || {
                            div()
                                .size_full()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(format!("{fallback} · portrait unavailable"))
                                .into_any_element()
                        }),
                )
                .child(self.rpg.chrome(Skin::PartyPortrait))
                .child(div().absolute().bottom(px(4.)).right(px(4.)).size(px(96.)).child(mini));
            grid = grid.child(
                div()
                    .id(SharedString::from(format!("waifudex-{id}")))
                    .relative()
                    .w(px(width))
                    .flex_none()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(self.rpg.chrome(Skin::PartyCard))
                    .child(
                        self.reach_with(
                            &format!("waifudex-{id}-open"),
                            &focus,
                            div().id(SharedString::from(format!("waifudex-{id}-open"))).relative(),
                        )
                        .track_focus(&focus)
                        .tab_index(0)
                        .role(gpui::Role::Button)
                        .aria_label(format!("Open {name} profile"))
                        .cursor_pointer()
                        .focus_visible(|s| s.bg(hex(0xe3d7a3)))
                        .hover(|s| s.bg(gpui::rgba(0xe3d7a318)))
                        .on_hover(move |over, _, cx| hover_mini.update(cx, |s, cx| s.play(*over, cx)))
                        .on_click(cx.listener(move |m, ev: &gpui::ClickEvent, w, cx| {
                            if !ev.is_keyboard() {
                                m.open_waifudex_preview(&open_id, snapshot.clone(), w, cx)
                            }
                        }))
                        .on_key_down(cx.listener(move |m, e: &gpui::KeyDownEvent, w, cx| {
                            if matches!(e.keystroke.key.as_str(), "enter" | "space") {
                                m.open_waifudex_preview(&key_id, key_snapshot.clone(), w, cx);
                                cx.stop_propagation();
                            }
                        }))
                        .child(
                            div()
                                .relative()
                                .h(px(52.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .px(px(12.))
                                .py(px(10.))
                                .text_center()
                                .text_size(px(name_size))
                                .whitespace_nowrap()
                                .text_color(parse_hex(&c.plate))
                                .child(self.rpg.chrome(Skin::PartyName))
                                .child(div().relative().child(c.name.clone())),
                        )
                        .child(portrait),
                    )
                    .child(
                        div()
                            .relative()
                            .p(px(14.))
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                div()
                                    .flex()
                                    .gap(px(crate::tokens::space::M))
                                    .child(record("Recorded defeats", &rec.defeated))
                                    .child(record("Quests", &rec.quests)),
                            )
                            .child(
                                div()
                                    .text_size(px(crate::tokens::text::BODY))
                                    .text_color(hex(DIM))
                                    .child(format!("{sessions} current session{}", if sessions == 1 { "" } else { "s" })),
                            )
                            .child(
                                Checkbox::new(SharedString::from(format!("dex-favorite-{id}")))
                                    .label("Favorite")
                                    .checked(favorite)
                                    .aria_label(format!("Favorite {}", c.name))
                                    .on_click(cx.listener(move |m, on: &bool, _, cx| {
                                        if *on {
                                            m.settings.favorite_characters.insert(fav_id.clone());
                                        } else {
                                            m.settings.favorite_characters.remove(&fav_id);
                                        }
                                        m.apply_settings(cx);
                                    })),
                            )
                            .child(
                                Switch::new(SharedString::from(format!("dex-random-{id}")))
                                    .label("Random spawn")
                                    .checked(enabled)
                                    .on_click(cx.listener(move |m, on: &bool, _, cx| {
                                        if *on {
                                            m.settings.disabled_characters.remove(&random_id);
                                        } else {
                                            m.settings.disabled_characters.insert(random_id.clone());
                                        }
                                        m.apply_settings(cx);
                                    })),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(crate::tokens::space::S))
                                    .child(
                                        self.reach(
                                            &format!("dex-dispatch-{id}"),
                                            button(format!("dex-dispatch-{id}"), "Start session…".into()),
                                            cx,
                                        )
                                        .min_h(px(44.))
                                        .flex_1()
                                        .on_click(cx.listener(move |m, _, w, cx| m.open_dex_dispatch(&dispatch_id, w, cx))),
                                    )
                                    .child(
                                        self.reach(
                                            &format!("waifudex-{id}-memories"),
                                            button(format!("waifudex-{id}-memories"), "".into()),
                                            cx,
                                        )
                                        .aria_label("Memories")
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .size(px(44.))
                                        .flex_none()
                                        .child(crate::memories::icon(&self.repo, 20))
                                        .on_click(cx.listener(move |m, _, w, cx| m.dex_memories(&memory_id, w, cx))),
                                    ),
                            ),
                    ),
            );
        }
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::L))
            .child(toolbar)
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(crate::tokens::space::M))
                    .items_center()
                    .child(div().text_color(hex(DIM)).child(format!("{} / {} waifus", ids.len(), self.roster.characters.len())))
                    .child(self.reach("dex-refresh", button("dex-refresh".into(), "Refresh".into()), cx).on_click(cx.listener(
                        |m, _, _, cx| {
                            m.waifudex.memory = None;
                            m.refresh_observe(true, cx);
                            cx.notify();
                        },
                    ))),
            )
            .when(ids.is_empty(), |d| d.child(companion_hub::copy::no_match("waifus", "search or filter")))
            .children(self.notices.get("settings-save").cloned().map(|s| div().child(s)))
            .child(grid)
            .into_any_element()
    }
}

pub enum PreviewEvent {
    Close,
    Memories(String),
    Dispatch(String),
    Jump(String),
}
impl gpui::EventEmitter<PreviewEvent> for CharacterPreview {}
pub struct CharacterPreview {
    repo: PathBuf,
    roster: Arc<Roster>,
    ids: Vec<String>,
    selected: usize,
    records: BTreeMap<String, Record>,
    sessions: Vec<Member>,
    focus: FocusHandle,
    skin: RpgUi,
    stage: Entity<StageView>,
    reduced: bool,
}
impl CharacterPreview {
    #[allow(clippy::too_many_arguments)]
    fn new(
        repo: PathBuf,
        roster: Arc<Roster>,
        id: &str,
        ids: Vec<String>,
        records: BTreeMap<String, Record>,
        sessions: Vec<Member>,
        reduced: bool,
        cx: &mut Context<Self>,
    ) -> Self {
        let selected = ids.iter().position(|c| c == id).unwrap_or(0);
        let stage = cx.new(|_| StageView::new(repo.clone(), id.into(), roster.characters[id].plate.clone(), false, reduced));
        Self { skin: RpgUi::new(&repo), repo, roster, ids, selected, records, sessions, focus: cx.focus_handle(), stage, reduced }
    }
    pub(crate) fn debug_state(&self) -> String {
        format!("character={} selected={} snapshot={}", self.ids[self.selected], self.selected, self.ids.len())
    }
    fn cycle(&mut self, previous: bool, cx: &mut Context<Self>) {
        let next = if previous { self.selected.checked_sub(1) } else { (self.selected + 1 < self.ids.len()).then_some(self.selected + 1) };
        if let Some(next) = next {
            self.selected = next;
            let id = self.ids[next].clone();
            self.stage =
                cx.new(|_| StageView::new(self.repo.clone(), id.clone(), self.roster.characters[&id].plate.clone(), false, self.reduced));
            cx.notify();
        }
    }
}
impl Render for CharacterPreview {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.skin.begin();
        let id = self.ids[self.selected].clone();
        let c = self.roster.characters[&id].clone();
        let width = (f32::from(w.viewport_size().width) - 32.).clamp(240., 940.);
        let name_size = fitted_name_size(w, &c.name, width - 140., 24.);
        let narrow = width < 660.;
        let side = if narrow { (width - 48.).min(260.) } else { 260. };
        let stage_w = if narrow { (width - 48.).min(360.) } else { (width - side - 64.).min(480.) };
        self.stage.update(cx, |s, cx| {
            s.width = stage_w;
            if s.reduced != self.reduced {
                s.reduced = self.reduced;
                s.play(s.walking, cx);
            }
        });
        let playing = self.stage.read(cx).walking;
        let rec = self.records.get(&id).cloned().unwrap_or_default();
        let mid = id.clone();
        let did = id.clone();
        let fallback = c.name.clone();
        let mut sessions = div().flex().flex_col().gap(px(crate::tokens::space::S));
        for session in self.sessions.iter().filter(|s| s.character == id) {
            let terminal = session.terminal.clone();
            sessions = sessions.child(
                div()
                    .flex()
                    .flex_wrap()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(div().flex_1().min_w(px(140.)).child(format!("{} · {}", session.project, session.worktree)))
                    .child(
                        crate::ui::icon_only(
                            button(format!("dex-jump-{}", session.key()), String::new()),
                            crate::ui::ActionIcon::Locate,
                            "Locate on its island",
                        )
                        .on_click(cx.listener(move |_, _, _, cx| cx.emit(PreviewEvent::Jump(terminal.clone())))),
                    ),
            );
        }
        if !self.sessions.iter().any(|s| s.character == id) {
            sessions = sessions.child("No current sessions.");
        }
        div()
            .id("waifudex-preview-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .tab_group()
            .role(gpui::Role::Dialog)
            .aria_label(format!("{} profile", c.name))
            .bg(gpui::rgba(0x000000aa))
            .flex()
            .items_center()
            .justify_center()
            .on_mouse_down(MouseButton::Left, cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Close)))
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, w, cx| {
                if e.keystroke.key == "tab" {
                    trap_tab(&v.focus, e, w, cx);
                    return;
                }
                match e.keystroke.key.as_str() {
                    "escape" => cx.emit(PreviewEvent::Close),
                    "left" => v.cycle(true, cx),
                    "right" => v.cycle(false, cx),
                    _ => {}
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .id("waifudex-profile-panel")
                    .relative()
                    .w(px(width))
                    .max_h(px((f32::from(w.viewport_size().height) - 32.).max(180.)))
                    .overflow_y_scroll()
                    .p(px(20.))
                    .flex()
                    .flex_col()
                    .gap(px(crate::tokens::space::M))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(self.skin.chrome(Skin::Window))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .justify_between()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .whitespace_nowrap()
                                    .text_size(px(name_size))
                                    .text_color(parse_hex(&c.plate))
                                    .child(c.name.clone()),
                            )
                            .child(
                                button("waifudex-preview-close".into(), "Close".into())
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(PreviewEvent::Close))),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .when(narrow, |d| d.flex_col())
                            .items_center()
                            .justify_center()
                            .gap(px(crate::tokens::space::L))
                            .child(
                                img(crate::ui::portrait_path(&self.repo, &id, "idle", false))
                                    .size(px(side))
                                    .object_fit(gpui::ObjectFit::Contain)
                                    .with_fallback(move || {
                                        div()
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(format!("{fallback} · portrait unavailable"))
                                            .into_any_element()
                                    }),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .items_center()
                                    .gap(px(crate::tokens::space::S))
                                    .child(self.stage.clone())
                                    .child(
                                        div()
                                            .flex()
                                            .flex_wrap()
                                            .gap(px(crate::tokens::space::S))
                                            .child(button("dex-facing-prev".into(), "←".into()).aria_label("Rotate left").on_click(cx.listener(
                                                |v, _, _, cx| {
                                                    v.stage.update(cx, |s, cx| {
                                                        s.direction =
                                                            (s.direction + s.meta.direction_order.len() - 1) % s.meta.direction_order.len();
                                                        cx.notify();
                                                    });
                                                    cx.notify();
                                                },
                                            )))
                                            .child(button("dex-facing-next".into(), "→".into()).aria_label("Rotate right").on_click(cx.listener(
                                                |v, _, _, cx| {
                                                    v.stage.update(cx, |s, cx| {
                                                        s.direction = (s.direction + 1) % s.meta.direction_order.len();
                                                        cx.notify();
                                                    });
                                                    cx.notify();
                                                },
                                            )))
                                            .child(
                                                button("dex-idle".into(), "Idle".into()).when(!playing, |d| d.bg(hex(0x565468))).on_click(
                                                    cx.listener(|v, _, _, cx| {
                                                        v.stage.update(cx, |s, cx| s.play(false, cx));
                                                        cx.notify();
                                                    }),
                                                ),
                                            )
                                            .child(
                                                button("dex-walk".into(), "Walk".into()).when(playing, |d| d.bg(hex(0x565468))).on_click(
                                                    cx.listener(|v, _, _, cx| {
                                                        v.stage.update(cx, |s, cx| s.play(true, cx));
                                                        cx.notify();
                                                    }),
                                                ),
                                            ),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_wrap()
                            .gap(px(crate::tokens::space::L))
                            .child(record("Recorded defeats", &rec.defeated))
                            .child(record("Quests", &rec.quests))
                            .child(record("Recorded quest projects", &rec.projects))
                            .child(record("Memories", &rec.memories)),
                    )
                    .child(
                        div()
                            .relative()
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(DIM))
                            .child("Recorded defeats exclude older unattributed defeats. Quest history and personal memories can be refreshed in the collection."),
                    )
                    .child(div().relative().child("Current sessions").child(sessions))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .items_center()
                            .justify_between()
                            .gap(px(crate::tokens::space::S))
                            .child(
                                button("waifudex-preview-previous".into(), if narrow { "←" } else { "← Previous" }.into())
                                    .aria_label("Previous waifu")
                                    .when(self.selected == 0, |d| d.opacity(0.4))
                                    .on_click(cx.listener(|v, _, _, cx| v.cycle(true, cx))),
                            )
                            .child(
                                div().flex().flex_wrap().items_center().justify_center().gap(px(crate::tokens::space::S))
                                    .child(
                                        button("dex-profile-memories".into(), "".into())
                                            .aria_label("Memories")
                                            .flex().items_center().justify_center().min_h(px(44.))
                                            .child(crate::memories::icon(&self.repo, 20))
                                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(PreviewEvent::Memories(mid.clone())))),
                                    )
                                    .child(
                                        button("dex-profile-dispatch".into(), "Start session…".into())
                                            .min_h(px(44.))
                                            .on_click(cx.listener(move |_, _, _, cx| cx.emit(PreviewEvent::Dispatch(did.clone())))),
                                    )
                                    .child(div().child(format!("{} / {}", self.selected + 1, self.ids.len()))),
                            )
                            .child(
                                button("waifudex-preview-next".into(), if narrow { "→" } else { "Next →" }.into())
                                    .aria_label("Next waifu")
                                    .when(self.selected + 1 == self.ids.len(), |d| d.opacity(0.4))
                                    .on_click(cx.listener(|v, _, _, cx| v.cycle(false, cx))),
                            ),
                    ),
            )
    }
}

/// The authored icon states retain the same logical bounds at either display density.
pub(crate) fn menu_icon(repo: &std::path::Path, size: u32, hover: bool, window: &Window) -> AnyElement {
    let state = if hover { "hover" } else { "normal" };
    let density = if window.scale_factor() > 1. { "@2x" } else { "" };
    img(repo.join(format!("app/assets/ui/waifudex/icons/waifudex_medallion_{state}_{size}{density}.png")))
        .size(px(size as f32))
        .into_any_element()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn search_and_filters_combine_without_changing_identity() {
        let favorites = BTreeSet::from(["bee-pepe".into()]);
        assert!(includes("Bee Pepe", "bee-pepe", "PEP", Filter::Favorites, &favorites, false));
        assert!(!includes("Bee Pepe", "bee-pepe", "ocean", Filter::Favorites, &favorites, true));
        assert!(!includes("Bee Pepe", "bee-pepe", "", Filter::Deployed, &favorites, false));
        assert!(includes("Bee Pepe", "bee-pepe", "", Filter::Deployed, &favorites, true));
    }
}
