//! Item-first Key Items library and scope editor.
use crate::{
    DIM, GOLD, Main, TEXT,
    chat::{ChatEvent, ChatView},
    panels::{PanelKind, button, primary_button, text_box},
    ui::hex,
};
use companion_hub::world::Member;
use companion_state::{
    Item,
    key_items::{self, Inventory, KeyItem},
};
use gpui::{AnyElement, Context, Entity, Window, div, prelude::*, px};
#[path = "inventory_ui.rs"]
mod ui;
use gpui_component::{input::TextareaState, switch::Switch};
use std::{collections::HashSet, path::PathBuf};

pub struct InventoryChanged(pub Inventory);
pub struct InventoryBroadcast(pub u64);
impl gpui::EventEmitter<InventoryBroadcast> for InventoryView {}
impl gpui::EventEmitter<InventoryChanged> for InventoryView {}

pub struct InventoryView {
    pub(crate) home: PathBuf,
    pub(crate) broadcasting: bool,
    pub(crate) width: f64,
    list_scroll: gpui::ScrollHandle,
    detail_scroll: gpui::ScrollHandle,
    /// The arrow keys' map of the items and their buttons, by where they are drawn.
    pub(super) nav: crate::keynav::KeyNav,
    query: Entity<gpui_component::input::InputState>,
    picker_query: Entity<gpui_component::input::InputState>,
    selected: Option<String>,
    editor_launcher: Option<gpui::FocusHandle>,
    picker_launcher: Option<gpui::FocusHandle>,
    restore_focus: Option<gpui::FocusHandle>,
    global_only: bool,
    dormant_only: bool,
    narrow_detail: bool,
    picking: bool,
    filter: Option<(String, Entity<gpui_component::select::SelectState<gpui_component::select::SearchableVec<ui::ScopeChoice>>>)>,
    projects: Vec<String>,
    scope: Option<String>,
    data: Inventory,
    error: Option<String>,
    notice: Option<String>,
    editing: Option<KeyItem>,
    title: Entity<TextareaState>,
    body: Entity<TextareaState>,
    undo: Option<Inventory>,
    edited: HashSet<String>,
    /// The library was read at least once, so a later revision is a change and not the first reading.
    loaded: bool,
    /// The library changed while the app ran and waifus have not been told: the offer to broadcast.
    unsent: bool,
}

impl InventoryView {
    fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing.as_ref().map(|draft| draft.id.clone()) else { return };
        let rx = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some("Add files".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await {
                let _ = this.update_in(cx, |v, window, cx| {
                    if !v.editing.as_ref().is_some_and(|draft| draft.id == id && draft.kind == "file") {
                        return;
                    }
                    let mut body = v.body.read(cx).value().to_string();
                    for path in paths {
                        crate::file_selection::append_reference(&mut body, &path);
                    }
                    v.body.update(cx, |s, cx| s.set_value(body, window, cx));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn new(home: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let query = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder("Search Key Items…"));
        let picker_query = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder("Search artwork…"));
        for input in [&query, &picker_query] {
            cx.subscribe(input, |_, _, _: &gpui_component::input::InputEvent, cx| cx.notify()).detach();
        }
        Self {
            width: 900.,
            list_scroll: gpui::ScrollHandle::new(),
            detail_scroll: gpui::ScrollHandle::new(),
            nav: Default::default(),
            query,
            picker_query,
            selected: None,
            editor_launcher: None,
            picker_launcher: None,
            restore_focus: None,
            global_only: false,
            dormant_only: false,
            narrow_detail: false,
            picking: false,
            filter: None,
            projects: key_items::projects(&home),
            scope: None,
            home,
            broadcasting: false,
            data: Inventory::default(),
            error: None,
            notice: None,
            editing: None,
            undo: None,
            edited: HashSet::new(),
            loaded: false,
            unsent: false,
            title: cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, 2).placeholder("A short, recognizable title")),
            body: cx.new(|cx| TextareaState::new(window, cx).auto_grow(5, 14).placeholder("A decision, plan, reference, or file path…")),
        }
    }
    #[cfg(feature = "selftest")]
    pub fn scope_debug(&self, cx: &gpui::App) -> String {
        format!(
            "key-items-scope: {:?} titles={:?} visible={} picker={} editing={} selected={:?} keyboard={:?}",
            self.scope,
            self.data.items.iter().filter(|i| self.scope.as_ref().is_none_or(|p| i.applies_to(p))).map(|i| &i.title).collect::<Vec<_>>(),
            self.filtered(cx).len(),
            self.picking,
            self.editing.is_some(),
            self.selected,
            self.nav.held()
        )
    }
    pub(crate) fn closed(&mut self, cx: &mut Context<Self>) {
        self.edited.clear();
        self.scope = None;
        self.global_only = false;
        self.dormant_only = false;
        self.picking = false;
        cx.notify();
    }
    pub fn set_projects(&mut self, mut projects: Vec<String>, cx: &mut Context<Self>) {
        projects.extend(key_items::projects(&self.home));
        projects.retain(|p| !p.is_empty());
        projects = projects.into_iter().map(|p| key_items::canonical_project(&p)).collect();
        projects.sort();
        projects.dedup();
        self.projects = projects;
        if self.editing.is_none() {
            match key_items::read(&self.home, "") {
                Ok(data) => {
                    if data != self.data {
                        self.adopt(data);
                        self.undo = None;
                        cx.emit(InventoryChanged(self.data.clone()));
                    }
                }
                Err(error) => self.error = Some(error),
            }
        }
        cx.notify();
    }
    pub fn open(&mut self, project: &str, pin: Option<Item>, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.notice = Some("Save or cancel your current draft first.".into());
            cx.notify();
            return;
        }
        self.load(project, cx);
        if self.error.is_some() {
            return;
        }
        if let Some(item) = pin {
            let source = format!("{}:{}:{}", item.terminal, item.spawn, item.id);
            if let Some(saved) = self.data.items.iter().find(|i| i.source.as_deref() == Some(&source)).cloned() {
                self.edit(saved, window, cx);
            } else {
                let body = item.raw.unwrap_or(item.text);
                let title: String = body.lines().find(|l| !l.trim().is_empty()).unwrap_or("Chat message").chars().take(100).collect();
                self.edit(
                    KeyItem {
                        id: format!("pin-{}", crate::chat::now_ms()),
                        title,
                        body,
                        kind: "message".into(),
                        global: false,
                        projects: vec![],
                        source: Some(source),
                        artwork: Default::default(),
                    },
                    window,
                    cx,
                );
            }
        }
    }
    pub fn memory_draft(&mut self, m: &companion_state::memories::Memory, w: &mut Window, cx: &mut Context<Self>) {
        if self.editing.is_some() {
            self.notice = Some("Save or cancel your current draft first, then retry promotion.".into());
            cx.notify();
            return;
        }
        self.load("", cx);
        if self.error.is_some() {
            return;
        }
        let source = format!("memory:{}:{}", m.character, m.id);
        let item = self.data.items.iter().find(|i| i.source.as_deref() == Some(&source)).cloned().unwrap_or_else(|| KeyItem {
            id: format!("memory-{}-{}", m.character, m.id),
            title: m.title.clone(),
            body: m.body.clone(),
            kind: "note".into(),
            global: false,
            projects: m.project.iter().cloned().collect(),
            source: Some(source),
            artwork: Default::default(),
        });
        self.edit(item, w, cx);
    }
    /// Takes the library as read from disk. A revision later than the one held was made elsewhere
    /// (an approved submission, the command line) and is as unsent as a change made here.
    fn adopt(&mut self, data: Inventory) {
        self.unsent |= self.loaded && data.revision > self.data.revision;
        self.loaded = true;
        self.data = data;
    }
    fn load(&mut self, project: &str, cx: &mut Context<Self>) {
        self.global_only = false;
        self.dormant_only = false;
        self.scope = if project.is_empty() { None } else { Some(key_items::canonical_project(project)) };
        match key_items::read(&self.home, project) {
            Ok(v) => {
                self.adopt(v);
                self.error = None;
                self.notice = None;
                self.undo = None;
            }
            Err(e) => self.error = Some(e),
        }
        cx.notify();
    }
    pub(crate) fn escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.picking {
            self.finish_picker();
        } else if self.editing.is_some() {
            self.editing = None;
            self.restore_focus = self.editor_launcher.take();
        } else if self.narrow_detail && self.width <= 600. {
            self.narrow_detail = false;
        } else {
            return false;
        }
        cx.notify();
        true
    }
    fn start_picker(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.picker_launcher = w.focused(cx);
        self.picking = true;
        self.picker_query.update(cx, |s, cx| s.focus(w, cx));
        cx.notify();
    }
    fn finish_picker(&mut self) {
        self.picking = false;
        self.restore_focus = self.picker_launcher.take();
    }
    fn edit(&mut self, mut item: KeyItem, window: &mut Window, cx: &mut Context<Self>) {
        if item.artwork.id.is_none() {
            item.artwork = self.fresh_artwork(&item.id);
        }
        self.editor_launcher = window.focused(cx);
        self.title.update(cx, |s, cx| {
            s.set_value(&item.title, window, cx);
            s.focus(window, cx);
        });
        self.body.update(cx, |s, cx| s.set_value(&item.body, window, cx));
        self.selected = Some(item.id.clone());
        self.editing = Some(item);
        self.notice = None;
        self.error = None;
        cx.notify();
    }
    fn persist(&mut self, next: Inventory, cx: &mut Context<Self>) -> bool {
        match key_items::save(&self.home, &next) {
            Ok(v) => {
                self.undo = None;
                self.data = v;
                self.loaded = true;
                self.unsent = true;
                cx.emit(InventoryChanged(self.data.clone()));
                self.error = None;
                self.notice = Some("Saved to the Key Items library.".into());
                cx.notify();
                true
            }
            Err(e) => {
                self.error = Some(e);
                cx.notify();
                false
            }
        }
    }
}

impl InventoryView {
    pub(crate) fn broadcast_finished(&mut self, result: Result<(Inventory, String), String>, cx: &mut Context<Self>) {
        self.broadcasting = false;
        match result {
            Ok((data, notice)) => {
                // What changed during the delivery is still to be sent.
                self.unsent = data.revision > data.broadcast_revision;
                if self.editing.is_none() {
                    self.data = data;
                }
                self.notice = Some(notice);
            }
            Err(error) => self.error = Some(error),
        }
        cx.notify();
    }
}
impl Render for InventoryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(focus) = self.restore_focus.take() {
            window.focus(&focus, cx);
        }
        self.nav.reveal_pending(&[&self.list_scroll, &self.detail_scroll]);
        self.nav.begin(&[crate::keynav::FREE]);
        if self.picking {
            let picker = self.picker_view(window, cx);
            self.nav.end(window, cx);
            return picker;
        }
        let mut el = div().id("inventory").size_full().min_h_0().flex().flex_col().gap(px(crate::tokens::space::M)).text_color(hex(TEXT));
        if self.editing.is_some() {
            el = el.overflow_y_scroll();
        }
        if let Some(draft) = self.editing.clone() {
            el = el
                .child("Title")
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(crate::tokens::space::M))
                        .child(self.artifact(&draft, 48., window))
                        .child(div().flex_1().min_w_0().child(text_box(&self.title, false)))
                        .child(
                            button("draft-art".into(), "Change artifact".into())
                                .flex_none()
                                .on_click(cx.listener(|v, _, w, cx| v.start_picker(w, cx))),
                        ),
                )
                .child(if draft.kind == "file" {
                    div().flex().items_center().justify_between().child("File references · paths and notes").child(
                        button("key-choose-files".into(), "Add files…".into()).on_click(cx.listener(|v, _, w, cx| v.choose_files(w, cx))),
                    )
                } else {
                    div().child("Content")
                })
                .child(text_box(&self.body, false))
                .child(div().text_color(hex(GOLD)).child("Applies to"))
                .child(
                    div()
                        .text_size(px(crate::tokens::text::BODY))
                        .text_color(hex(DIM))
                        .child("Choose global or any projects. No selection keeps this item dormant and available on demand."),
                )
                .child(Switch::new("key-global").label("Global · all current and future projects").checked(draft.global).on_click(
                    cx.listener(|v, b, _, cx| {
                        if let Some(d) = &mut v.editing {
                            d.global = *b;
                            if *b {
                                d.projects.clear();
                            }
                        }
                        cx.notify();
                    }),
                ));
            let mut projects = self.projects.clone();
            projects.extend(draft.projects.clone());
            projects.sort();
            projects.dedup();
            for project in projects {
                let selected = draft.projects.contains(&project);
                el = el.child(Switch::new(format!("key-scope-{project}")).label(project.clone()).checked(selected).on_click(cx.listener(
                    move |v, b, _, cx| {
                        if let Some(d) = &mut v.editing {
                            if *b {
                                d.global = false;
                                if !d.projects.contains(&project) {
                                    d.projects.push(project.clone());
                                }
                            } else {
                                d.projects.retain(|p| p != &project);
                            }
                        }
                        cx.notify();
                    },
                )));
            }
            el = el.child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .child(primary_button("key-save".into(), "Save item".into()).on_click(cx.listener(|v, _, window, cx| {
                        let Some(mut item) = v.editing.clone() else { return };
                        item.title = v.title.read(cx).value().trim().to_string();
                        item.body = v.body.read(cx).value().trim().to_string();
                        let changed_id = v.data.items.iter().find(|old| old.id == item.id && **old != item).map(|_| item.id.clone());
                        let mut next = v.data.clone();
                        if let Some(old) = next.items.iter_mut().find(|i| i.id == item.id) {
                            *old = item;
                        } else {
                            next.items.push(item);
                        }
                        if v.persist(next, cx) {
                            if let Some(id) = changed_id {
                                v.edited.insert(id);
                            }
                            v.editing = None;
                            v.restore_focus = v.editor_launcher.take();
                            v.scope = None;
                            v.global_only = false;
                            v.dormant_only = false;
                            v.query.update(cx, |s, cx| s.set_value("", window, cx));
                        }
                    })))
                    .child(button("key-cancel".into(), "Cancel".into()).on_click(cx.listener(|v, _, _, cx| {
                        v.editing = None;
                        v.restore_focus = v.editor_launcher.take();
                        cx.notify();
                    }))),
            );
        } else {
            el = el.child(self.browser(window, cx));
        }
        // The offer to tell the waifus stands beside the line that says what was saved.
        let offer = self.editing.is_none() && self.unsent && self.data.revision > self.data.broadcast_revision;
        if self.notice.is_some() || offer {
            let line = self.notice.clone().unwrap_or_else(|| "Key Items changed.".into());
            let mut row =
                div().flex().flex_wrap().items_center().gap(px(crate::tokens::space::M)).child(div().text_color(hex(GOLD)).child(line));
            if offer {
                row = row
                    .child(
                        button("key-broadcast".into(), if self.broadcasting { "Broadcasting…" } else { "Broadcast update" }.into())
                            .flex_none()
                            .min_h(px(32.))
                            .py(px(2.))
                            .on_click(cx.listener(|v, _, _, cx| {
                                if !v.broadcasting {
                                    v.broadcasting = true;
                                    v.error = None;
                                    cx.emit(InventoryBroadcast(v.data.revision));
                                    cx.notify();
                                }
                            })),
                    )
                    .child(crate::ui::info(
                        "key-broadcast-info",
                        "Notifies waifus in affected projects. Global changes notify everyone. Saving alone does not interrupt them.",
                    ));
            }
            el = el.child(row);
        }
        el = el.children(self.error.clone().map(|s| div().text_color(hex(crate::tokens::ERROR)).child(s))).children(
            self.error.is_some().then(|| {
                button("key-reload".into(), "Refresh (keeps your draft)".into()).on_click(cx.listener(|v, _, _, cx| v.load("", cx)))
            }),
        );
        if self.nav.end(window, cx).moved.is_some() {
            cx.notify();
        }
        el
            // The search keeps Up and Down for itself otherwise: read first, Down leaves it for the items.
            .capture_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| {
                if ev.keystroke.key == "down"
                    && !ev.keystroke.modifiers.modified()
                    && gpui::Focusable::focus_handle(v.query.read(cx), cx).is_focused(window)
                    && let Some((_, id)) = v.nav.go(crate::keynav::FREE, window, cx)
                {
                    v.nav.reveal_in(&id, &[&v.list_scroll, &v.detail_scroll]);
                    cx.stop_propagation();
                    cx.notify();
                }
            }))
            .on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| {
                if ev.keystroke.modifiers.modified() {
                    return;
                }
                let from = v.nav.focused(window);
                if v.nav.arrow(&ev.keystroke.key, window, cx, &[&v.list_scroll, &v.detail_scroll]).is_some() {
                    cx.stop_propagation();
                    cx.notify();
                } else if ev.keystroke.key == "up" && from.is_some() {
                    // Up from the top: the search.
                    v.query.update(cx, |s, cx| s.focus(window, cx));
                    cx.stop_propagation();
                }
            }))
            .into_any_element()
    }
}

impl Main {
    pub(crate) fn broadcast_key_items(&mut self, revision: u64, cx: &mut Context<Self>) {
        // Resolve scope history from disk, not the panel's possibly stale copy.
        // Refuse a stale revision rather than acknowledging changes we did not send.
        let snapshot = key_items::read(&self.app_home, "").and_then(|data| {
            if data.revision != revision { Err("Key Items changed elsewhere. Refresh before broadcasting.".into()) } else { Ok(data) }
        });
        let snapshot = match snapshot {
            Ok(data) => data,
            Err(e) => {
                self.inventory.update(cx, |v, cx| v.broadcast_finished(Err(e), cx));
                return;
            }
        };
        let pending = snapshot.pending();
        let receivers: Vec<_> =
            self.hub_members.iter().filter(|m| pending.applies_to(&m.project, snapshot.broadcast_revision)).cloned().collect();
        let client = self.core.read(cx).client.clone();
        if client.is_none() && !pending.is_empty_since(snapshot.broadcast_revision) {
            self.inventory.update(cx, |v, cx| {
                v.broadcast_finished(Err(format!("{} The update is still pending.", companion_hub::copy::NOT_CONNECTED)), cx)
            });
            return;
        }
        let home = self.app_home.clone();
        let task=cx.background_executor().spawn(async move {
            let message=format!("Key Items library updated (revision {revision}). Items applying to your project, or previously applying to it, changed. Run `waifu inventory list`, inspect scopes and relevant items with `waifu inventory get ID`, and update your working context. Check whether previously used items were removed or no longer apply. Global changes apply to every project. This notification does not make unrelated or dormant items applicable or override higher-priority instructions.");
            let mut failed=vec![];let mut sent=0;
            for member in receivers {
                match client.as_ref().unwrap().call::<serde_json::Value>("terminal.send",serde_json::json!({"terminal":member.terminal,"text":message})) {
                    Ok(_)=>sent+=1,
                    Err(e)=>failed.push(format!("{}: {e}",member.character)),
                }
            }
            if failed.is_empty() {
                key_items::mark_broadcast(&home,revision).map(|data|(data,if sent==0 {
                    "No current waifus need this update. New sessions receive applicable items automatically.".into()
                } else {format!("Notified {sent} waifu{} in affected scopes.",if sent==1 {""} else {"s"})}))
            } else {Err(format!("Notified {sent}. Could not notify {}. Update remains pending; retry will notify affected waifus again. {}",failed.len(),failed.join("; ")))}
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |this, cx| this.inventory.update(cx, |v, cx| v.broadcast_finished(result, cx)));
        })
        .detach();
    }
    pub(crate) fn make_chat(&mut self, m: &Member, window: &mut Window, cx: &mut Context<Self>) -> Entity<ChatView> {
        // A chat closed with messages still queued lives on: it is opened again as it is.
        if let Some((_, view)) = self.queued_chats.iter().find(|(t, _)| *t == m.terminal) {
            return view.clone();
        }
        let view = cx.new(|cx| ChatView::new(m.terminal.clone(), self.core.clone(), self.roster.clone(), window, cx));
        let line = self.routine_line_for(m);
        view.update(cx, |v, cx| {
            v.mobile_mail =
                crate::chat::telegram::Mailboxes { telegram: self.telegram.mailbox.clone(), signal: self.signal.mailbox.clone() };
            v.set_routine_line(line, cx);
        });
        let original = m.clone();
        let project = m.project.clone();
        if let Ok(data) = key_items::read(&self.app_home, &project) {
            view.update(cx, |v, cx| {
                v.key_titles = data.applicable_titles(&project);
                cx.notify();
            });
        }
        let weak = view.downgrade();
        let preview_project = project.clone();
        cx.subscribe(&self.inventory, move |_, _, ev: &InventoryChanged, cx| {
            let _ = weak.update(cx, |v, cx| {
                v.key_titles = ev.0.applicable_titles(&preview_project);
                cx.notify();
            });
        })
        .detach();
        cx.subscribe_in(&view, window, move |this, chat, ev: &ChatEvent, w, cx| match ev {
            ChatEvent::Uber => {
                if let Some(session) = this.hub.read(cx).member_by_terminal(&chat.read(cx).terminal).map(Member::key) {
                    this.toggle_uber(&session, cx);
                }
            }
            ChatEvent::Jump => {
                let terminal = chat.read(cx).terminal.clone();
                this.jump_to_member(&terminal, w, cx);
            }
            // Beside her parent's chat, closing or minimizing her chat takes her back to the rows; "open in a tab"
            // gives her a tab of her own (or shows the one she has).
            ChatEvent::Close | ChatEvent::Minimize
                if this.shown_child_chat().is_some_and(|(_, m, _)| m.terminal == chat.read(cx).terminal) =>
            {
                this.child_chat = None;
                cx.notify();
            }
            ChatEvent::Detach if this.shown_child_chat().is_some_and(|(_, m, _)| m.terminal == chat.read(cx).terminal) => {
                let Some((_, member, view)) = this.child_chat.take() else { return };
                let elsewhere = this.tab_of(&member.terminal).is_some()
                    || this
                        .wins
                        .iter()
                        .any(|win| matches!(&win.content, crate::Content::Chat { member: m, .. } if m.terminal == member.terminal));
                if elsewhere {
                    this.open_member(member, w, cx);
                } else {
                    this.tabs.push(crate::tabs::Tab::Chat { member, view, terminal: false });
                    this.sync_chat_vitals(cx);
                    let i = this.tabs.len() - 1;
                    this.activate_tab(i, w, cx);
                }
            }
            // Beside the Hall, her chat has no tab or window of its own to act on: closing or minimizing it takes
            // it from the Hall's side, and "open in a tab" gives it its own tab (or shows the one it has).
            ChatEvent::Close | ChatEvent::Minimize
                if this.hall_tab_shown() && this.hall_chat.as_ref().is_some_and(|(m, _)| m.terminal == chat.read(cx).terminal) =>
            {
                this.hall_chat = None;
                cx.notify();
            }
            ChatEvent::Detach
                if this.hall_tab_shown() && this.hall_chat.as_ref().is_some_and(|(m, _)| m.terminal == chat.read(cx).terminal) =>
            {
                let Some((member, view)) = this.hall_chat.take() else { return };
                let elsewhere = this.tab_of(&member.terminal).is_some()
                    || this
                        .wins
                        .iter()
                        .any(|win| matches!(&win.content, crate::Content::Chat { member: m, .. } if m.terminal == member.terminal));
                if elsewhere {
                    this.open_member(member, w, cx);
                } else {
                    this.tabs.push(crate::tabs::Tab::Chat { member, view, terminal: false });
                    let i = this.tabs.len() - 1;
                    this.activate_tab(i, w, cx);
                }
                cx.notify();
            }
            ChatEvent::Detach => {
                let terminal = chat.read(cx).terminal.clone();
                if let Some(index) = this.tab_of(&terminal) {
                    this.pop_out_tab(index, w, cx);
                } else if let Some(key) = this
                    .wins
                    .iter()
                    .find(|win| matches!(&win.content, crate::Content::Chat {member,..} if member.terminal==terminal))
                    .map(|win| win.key.clone())
                {
                    this.window_to_tab(&key, w, cx);
                }
            }
            ChatEvent::Minimize => {
                let terminal = chat.read(cx).terminal.clone();
                if this.tab_of(&terminal).is_some() {
                    this.activate_tab(0, w, cx);
                } else if let Some(win) =
                    this.wins.iter_mut().find(|win| matches!(&win.content, crate::Content::Chat{member,..} if member.terminal==terminal))
                {
                    win.folded = true;
                    cx.notify();
                }
            }
            ChatEvent::Close => {
                let terminal = chat.read(cx).terminal.clone();
                if let Some(index) = this.tab_of(&terminal) {
                    this.close_tab(index, w, cx);
                } else if let Some(key) = this
                    .wins
                    .iter()
                    .find(|win| matches!(&win.content, crate::Content::Chat{member,..} if member.terminal==terminal))
                    .map(|win| win.key.clone())
                {
                    this.close(&key, cx);
                }
            }
            ChatEvent::Drag(at) => {
                let terminal = chat.read(cx).terminal.clone();
                if let Some(win) =
                    this.wins.iter().find(|win| matches!(&win.content, crate::Content::Chat{member,..} if member.terminal==terminal))
                {
                    let key = win.key.clone();
                    let start = win.bx;
                    this.raise(&key);
                    this.drag = Some(crate::WinDrag::Move { key, from: *at, start });
                    cx.notify();
                }
            }
            ChatEvent::Memories => {
                // In her own tab, her memories open beside her chat (and close again from the same button).
                let terminal = chat.read(cx).terminal.clone();
                if this.toggles_beside(&terminal, PanelKind::Memories) {
                    if this.chat_beside.is_some() {
                        this.memories.update(cx, |v, cx| v.open_character(&original.character, &project, w, cx));
                    }
                    cx.notify();
                    return;
                }
                this.active_tab = 0;
                if !this.panel_open(PanelKind::Memories) {
                    this.toggle_panel(PanelKind::Memories, cx);
                }
                this.raise("panel-memories");
                this.memories.update(cx, |v, cx| v.open_character(&original.character, &project, w, cx));
            }
            ChatEvent::Lock(on) => {
                let m = this.hub.read(cx).member_by_terminal(&chat.read(cx).terminal).cloned().unwrap_or_else(|| original.clone());
                this.set_locked(&m, *on, cx);
            }
            ChatEvent::SaveSnippet(text) => {
                // The Workshop where it is: in a tab of its own, else on the Hub, in front and unfolded.
                if this.panel_tab(PanelKind::Settings).is_some() {
                    this.panel_to_tab(PanelKind::Settings, w, cx);
                } else {
                    this.active_tab = 0;
                    if !this.panel_open(PanelKind::Settings) {
                        this.toggle_panel(PanelKind::Settings, cx);
                    }
                    this.raise("panel-settings");
                    if let Some(win) = this.wins.iter_mut().find(|win| matches!(win.content, crate::Content::Panel(PanelKind::Settings))) {
                        win.folded = false;
                    }
                }
                if let Some(menu) = this.menus.get(&crate::menus::Page::Workshop).cloned() {
                    menu.update(cx, |m, cx| m.prefill_snippet(text.clone(), cx));
                }
                cx.notify();
            }
            ChatEvent::Queue(waiting) => {
                this.queued_chats.retain(|(_, v)| v != chat);
                if *waiting {
                    this.queued_chats.push((chat.read(cx).terminal.clone(), chat.clone()));
                }
            }
            ChatEvent::PauseRoutines(pause) => {
                if let Some(m) = this.hub.read(cx).member_by_terminal(&chat.read(cx).terminal).cloned() {
                    this.pause_routines(&m, *pause, cx);
                }
            }
            ChatEvent::Dismiss => {
                // The live session, not the one the chat opened on: a rest gives her a new spawn.
                if let Some(m) = this.hub.read(cx).member_by_terminal(&chat.read(cx).terminal).cloned() {
                    this.dismiss(&m, cx);
                }
            }
            ChatEvent::Rest => {
                let m = this.hub.read(cx).member_by_terminal(&chat.read(cx).terminal).cloned().unwrap_or_else(|| original.clone());
                this.open_inn(m, w, cx);
            }
            ChatEvent::KeyItems(item) => {
                // In her own tab, as her memories: beside her chat, in their place if they are open.
                let terminal = chat.read(cx).terminal.clone();
                // A chosen item always shows; the button alone toggles.
                if item.is_some() && this.chat_beside.as_ref().is_some_and(|(t, k)| *t == terminal && *k == PanelKind::KeyItems) {
                    this.inventory.update(cx, |v, cx| v.open(&project, item.as_deref().cloned(), w, cx));
                    cx.notify();
                    return;
                }
                if this.toggles_beside(&terminal, PanelKind::KeyItems) {
                    if this.chat_beside.is_some() {
                        this.inventory.update(cx, |v, cx| v.open(&project, item.as_deref().cloned(), w, cx));
                    }
                    cx.notify();
                    return;
                }
                this.active_tab = 0;
                if !this.panel_open(PanelKind::KeyItems) {
                    this.toggle_panel(PanelKind::KeyItems, cx);
                }
                this.raise("panel-key-items");
                this.inventory.update(cx, |v, cx| v.open(&project, item.as_deref().cloned(), w, cx));
            }
        })
        .detach();
        view
    }
}

impl crate::Main {
    /// In her own chat tab, a panel opened from her chat is shown beside it: the same panel again closes it,
    /// another takes its place. False outside her tab, where the panel opens as a window over the Hub.
    pub(crate) fn toggles_beside(&mut self, terminal: &str, kind: PanelKind) -> bool {
        let own_tab = matches!(self.tabs.get(self.active_tab), Some(crate::tabs::Tab::Chat { member, terminal: false, .. }) if member.terminal == terminal);
        if !own_tab {
            return false;
        }
        let shown = self.chat_beside.as_ref().is_some_and(|(t, k)| t == terminal && *k == kind);
        self.chat_beside = if shown { None } else { Some((terminal.to_string(), kind)) };
        true
    }
}
