//! Named-character memory browser; edits retain the existing reviewed persistence contract.
use crate::{DIM, TEXT, panels::text_box, ui::hex};
use companion_chat::extras::Roster;
use companion_state::memories::{self, Memory};
use gpui::{AnyElement, Context, Entity, FocusHandle, ScrollHandle, Window, div, prelude::*, px};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use std::{collections::HashMap, path::PathBuf, sync::Arc};
// Keep the shared stone treatment while making all browser actions keyboard accessible.
fn button(id: String, label: String) -> gpui::Stateful<gpui::Div> {
    crate::panels::button(id, label.clone())
        .focusable()
        .tab_index(0)
        .role(gpui::Role::Button)
        .aria_label(label)
        .border_2()
        .border_color(gpui::transparent_black())
        .focus_visible(|s| s.border_color(hex(0xe3d7a3)))
}
mod browser;
pub(crate) use browser::icon;
pub struct Promote(pub Memory);
pub struct OpenSource(pub companion_state::memories::Source);
impl gpui::EventEmitter<OpenSource> for MemoryView {}
impl gpui::EventEmitter<Promote> for MemoryView {}
pub struct MemoryView {
    home: PathBuf,
    repo: PathBuf,
    roster: Arc<Roster>,
    character: String,
    default_project: Option<String>,
    entries: HashMap<String, Vec<Memory>>,
    failures: HashMap<String, String>,
    loading: bool,
    generation: u64,
    pub(crate) width: f64,
    query: Entity<InputState>,
    actor_query: Entity<InputState>,
    selected: Option<(String, String)>,
    snapshot: Vec<String>,
    search_detail: bool,
    narrow_list: bool,
    narrow_roster: bool,
    oldest: bool,
    roster_scroll: ScrollHandle,
    /// The arrow keys' map of the waifus, memories and buttons, by where they are drawn.
    nav: crate::keynav::KeyNav,
    list_scroll: HashMap<String, ScrollHandle>,
    search_scroll: ScrollHandle,
    detail_scroll: ScrollHandle,
    return_focus: Option<FocusHandle>,
    restore_focus: Option<FocusHandle>,
    editing: Option<Memory>,
    title: Entity<TextareaState>,
    body: Entity<TextareaState>,
    project: Entity<TextareaState>,
    error: Option<String>,
}
impl MemoryView {
    #[cfg(feature = "selftest")]
    pub(crate) fn debug_state(&self, cx: &gpui::App) -> String {
        format!(
            "actor={} selected={:?} search={} roster_search={} loading={} entries={} snapshot={} global_detail={} keyboard={:?}",
            self.character,
            self.selected,
            self.query.read(cx).value(),
            self.actor_query.read(cx).value(),
            self.loading,
            self.entries.values().map(Vec::len).sum::<usize>(),
            self.snapshot.len(),
            self.search_detail,
            self.nav.held()
        )
    }

    pub fn new(home: PathBuf, repo: PathBuf, roster: Arc<Roster>, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| InputState::new(w, cx).placeholder("Search memories across all waifus…"));
        let actor_query = cx.new(|cx| InputState::new(w, cx).placeholder("Search waifus…"));
        cx.subscribe(&query, |v, _, e: &InputEvent, cx| {
            if matches!(e, InputEvent::Change) {
                v.selected = None;
                v.search_detail = false;
                v.narrow_roster = false;
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(&actor_query, |_, _, _: &InputEvent, cx| cx.notify()).detach();
        Self {
            home,
            repo,
            roster,
            character: String::new(),
            default_project: None,
            entries: HashMap::new(),
            failures: HashMap::new(),
            loading: false,
            generation: 0,
            width: 1000.,
            query,
            actor_query,
            selected: None,
            snapshot: vec![],
            search_detail: false,
            narrow_list: false,
            narrow_roster: false,
            oldest: false,
            roster_scroll: ScrollHandle::new(),
            nav: Default::default(),
            list_scroll: HashMap::new(),
            search_scroll: ScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            return_focus: None,
            restore_focus: None,
            editing: None,
            error: None,
            title: cx.new(|cx| TextareaState::new(w, cx).auto_grow(1, 2)),
            body: cx.new(|cx| TextareaState::new(w, cx).auto_grow(4, 12)),
            project: cx
                .new(|cx| TextareaState::new(w, cx).auto_grow(1, 2).placeholder("/absolute/project/path · blank for general memory")),
        }
    }
    pub fn open_character(&mut self, id: &str, project: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.error = Some("Save or cancel the open memory before switching waifus.".into());
            cx.notify();
            return;
        }
        self.character = id.into();
        self.default_project = (!project.is_empty()).then(|| project.into());
        self.query.update(cx, |s, cx| s.set_value("", w, cx));
        self.selected = None;
        self.search_detail = false;
        self.narrow_list = true;
        self.narrow_roster = false;
        self.reload(cx);
    }
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        self.loading = true;
        let home = self.home.clone();
        let ids: Vec<_> = self.roster.characters.keys().cloned().collect();
        let task = cx.background_executor().spawn(async move {
            ids.into_iter()
                .map(|id| {
                    let result = memories::read(&home, &id);
                    (id, result)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let results = task.await;
            let _ = this.update(cx, |v, cx| {
                if v.generation != generation {
                    return;
                }
                v.failures.clear();
                for (id, result) in results {
                    match result {
                        Ok(rows) => {
                            v.entries.insert(id, rows);
                        }
                        Err(e) => {
                            v.entries.remove(&id);
                            v.failures.insert(id, e);
                        }
                    }
                }
                v.loading = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
    pub(crate) fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.editing.take().is_some() {
            self.reload(cx);
            return true;
        }
        if self.selected.take().is_some() {
            self.restore_focus = self.return_focus.take();
            cx.notify();
            return true;
        }
        if self.width < 760. && !self.narrow_roster && (self.narrow_list || !self.query.read(cx).value().trim().is_empty()) {
            self.narrow_roster = true;
            cx.notify();
            return true;
        }
        false
    }
    fn edit(&mut self, m: Memory, w: &mut Window, cx: &mut Context<Self>) {
        self.title.update(cx, |s, cx| s.set_value(&m.title, w, cx));
        self.body.update(cx, |s, cx| s.set_value(&m.body, w, cx));
        self.project.update(cx, |s, cx| s.set_value(m.project.as_deref().unwrap_or(""), w, cx));
        self.editing = Some(m);
        self.error = None;
        cx.notify();
    }
    fn save(&mut self, m: Memory, cx: &mut Context<Self>) {
        match memories::save(&self.home, &m) {
            Ok(_) => {
                self.editing = None;
                self.error = None;
                self.reload(cx)
            }
            Err(e) => {
                self.error = Some(e);
                cx.notify();
            }
        }
    }
}

impl MemoryView {
    /// A button of the browser, in the arrow keys' map.
    fn button(&self, id: String, label: String, cx: &gpui::App) -> gpui::Stateful<gpui::Div> {
        self.nav.attach(crate::keynav::FREE, &id.clone(), button(id, label), cx)
    }
    /// Everything that scrolls here, for the arrow keys to bring a control into view.
    fn scrolls(&self) -> Vec<ScrollHandle> {
        [&self.roster_scroll, &self.search_scroll, &self.detail_scroll].into_iter().chain(self.list_scroll.values()).cloned().collect()
    }
}

impl Render for MemoryView {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scrolls = self.scrolls();
        self.nav.reveal_pending(&scrolls.iter().collect::<Vec<_>>());
        self.nav.begin(&[crate::keynav::FREE]);
        let body = self.draw(w, cx);
        if self.nav.end(w, cx).moved.is_some() {
            cx.notify();
        }
        div()
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            // From a search field, Down goes to the first waifu or memory (not from the fields of a memory being
            // edited, where Down is for the text).
            .capture_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                if ev.keystroke.key == "down"
                    && !ev.keystroke.modifiers.modified()
                    && v.editing.is_none()
                    && v.nav.focused(w).is_none()
                    && let Some((_, id)) = v.nav.go(crate::keynav::FREE, w, cx)
                {
                    v.nav.reveal_in(&id, &v.scrolls().iter().collect::<Vec<_>>());
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, w, cx| {
                if !ev.keystroke.modifiers.modified()
                    && v.nav.arrow(&ev.keystroke.key, w, cx, &v.scrolls().iter().collect::<Vec<_>>()).is_some()
                {
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .child(body)
    }
}

impl MemoryView {
    fn draw(&mut self, w: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if let Some(f) = self.restore_focus.take() {
            w.focus(&f, cx);
        }
        let mut root =
            div().id("character-memories").size_full().min_h_0().flex().flex_col().gap(px(crate::tokens::space::M)).text_color(hex(TEXT));
        if let Some(e) = &self.error {
            root = root.child(div().text_color(hex(crate::tokens::ERROR)).child(e.clone()));
        }
        if let Some(draft) = self.editing.clone() {
            return root
                .overflow_y_scroll()
                .child(format!("Memory for {}", draft.character))
                .child("Title")
                .child(text_box(&self.title, false))
                .child("Takeaway · evidence, useful context, and limitations")
                .child(text_box(&self.body, false))
                .child("Project scope · leave blank only for general, cross-project knowledge")
                .child(text_box(&self.project, false))
                .child(
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .child(self.button("memory-save".into(), "Save approved memory".into(), cx).on_click(cx.listener(|v, _, _, cx| {
                            let Some(mut m) = v.editing.clone() else { return };
                            m.title = v.title.read(cx).value().trim().into();
                            m.body = v.body.read(cx).value().trim().into();
                            let p = v.project.read(cx).value().trim().to_string();
                            m.project = if p.is_empty() { None } else { Some(p) };
                            m.status = "approved".into();
                            m.author = "user".into();
                            v.save(m, cx);
                        })))
                        .child(self.button("memory-cancel".into(), "Cancel".into(), cx).on_click(cx.listener(|v, _, _, cx| {
                            v.editing = None;
                            v.reload(cx);
                        }))),
                )
                .into_any_element();
        }
        self.browser(w, cx)
    }
}
