//! Destination selection only; creation and retry reconciliation belong to the CLI ledger.
use super::{button, trap_tab};
use crate::{
    Main, PanelKind, helpers,
    rpg::{RpgUi, Skin},
    ui::hex,
};
use companion_hub::world::Member;
use gpui::{Context, FocusHandle, MouseButton, Window, div, prelude::*, px};
use gpui_component::checkbox::Checkbox;
use std::{
    collections::BTreeSet,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
#[derive(Clone, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Destination {
    project: String,
    project_name: String,
    workspace: String,
    branch: String,
}
pub(crate) enum DispatchEvent {
    Close,
    Created { terminal: String, project: String, branch: String },
    Jump(String),
    Projects,
}
impl gpui::EventEmitter<DispatchEvent> for DispatchPicker {}
pub(crate) struct DispatchPicker {
    repo: PathBuf,
    home: PathBuf,
    character: String,
    name: String,
    skin: RpgUi,
    focus: FocusHandle,
    destinations: Vec<Destination>,
    selected: Option<usize>,
    sessions: Vec<Member>,
    conflicts: Vec<String>,
    another: bool,
    pending: bool,
    loading: bool,
    error: Option<String>,
    request: Option<String>,
}
fn request_id() -> String {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    format!(
        "dex-{}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    )
}
impl DispatchPicker {
    pub(crate) fn debug_state(&self) -> String {
        format!(
            "character={} destinations={} selected={:?} pending={} error={:?}",
            self.character,
            self.destinations.len(),
            self.selected,
            self.pending,
            self.error
        )
    }

    fn new(repo: PathBuf, home: PathBuf, character: String, name: String, sessions: Vec<Member>, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            skin: RpgUi::new(&repo),
            repo,
            home,
            character,
            name,
            focus: cx.focus_handle(),
            destinations: vec![],
            selected: None,
            sessions,
            conflicts: vec![],
            another: false,
            pending: false,
            loading: false,
            error: None,
            request: None,
        };
        view.refresh(cx);
        view
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.pending || self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        let repo = self.repo.clone();
        let home = self.home.clone();
        let task =
            cx.background_executor().spawn(async move { helpers::run_cli(&repo, &home, "waifudex-dispatch", &["destinations".into()]) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                v.loading = false;
                let previous = v.selected.and_then(|i| v.destinations.get(i)).map(|d| (d.workspace.clone(), d.branch.clone()));
                match result.and_then(|r| serde_json::from_value::<Vec<Destination>>(r["destinations"].clone()).map_err(|e| e.to_string()))
                {
                    Ok(destinations) => {
                        v.selected = if let Some((path, branch)) = &previous {
                            destinations.iter().position(|d| &d.workspace == path && &d.branch == branch)
                        } else {
                            (!destinations.is_empty()).then_some(0)
                        };
                        v.destinations = destinations;
                        if v.selected.is_none() || v.request.is_none() {
                            v.another = false;
                            v.request = None;
                        }
                        v.conflicts.clear();
                    }
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn select(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.pending {
            return;
        }
        if self.selected != Some(index) {
            self.selected = Some(index);
            self.another = false;
            self.request = None;
            self.error = None;
            self.conflicts.clear();
            cx.notify();
        }
    }
    fn matches(&self) -> Vec<String> {
        let Some(d) = self.selected.and_then(|i| self.destinations.get(i)) else { return vec![] };
        let mut ids: BTreeSet<_> = self
            .sessions
            .iter()
            .filter(|m| m.character == self.character && m.project == d.project && m.worktree == d.workspace)
            .map(|m| m.terminal.clone())
            .collect();
        ids.extend(self.conflicts.iter().cloned());
        ids.into_iter().collect()
    }
    fn can_submit(&self) -> bool {
        !self.pending && !self.loading && self.selected.is_some() && (self.matches().is_empty() || self.another)
    }
    fn submit(&mut self, cx: &mut Context<Self>) {
        if !self.can_submit() {
            return;
        }
        let d = self.destinations[self.selected.unwrap()].clone();
        let id = self.request.get_or_insert_with(request_id).clone();
        let request = serde_json::json!({"request":id,"character":self.character,"project":d.project,"workspace":d.workspace,"branch":d.branch,"another":self.another});
        self.pending = true;
        self.error = None;
        cx.notify();
        let repo = self.repo.clone();
        let home = self.home.clone();
        let task = cx
            .background_executor()
            .spawn(async move { helpers::run_cli(&repo, &home, "waifudex-dispatch", &["create".into(), request.to_string()]) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                v.pending = false;
                match result {
                    Ok(r) if r["status"] == "created" => {
                        if let (Some(terminal), Some(project), Some(branch)) =
                            (r["terminal"].as_str(), r["project"].as_str(), r["branch"].as_str())
                        {
                            cx.emit(DispatchEvent::Created { terminal: terminal.into(), project: project.into(), branch: branch.into() });
                        } else {
                            v.error = Some("The launch response is incomplete. Retry reconciles this request.".into());
                        }
                    }
                    Ok(r) => {
                        v.error = Some(r["error"].as_str().unwrap_or("The session start was not confirmed.").into());
                        if r["status"] == "conflict" {
                            v.conflicts = r["sessions"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(|s| s["terminal"].as_str().map(str::to_owned))
                                .collect();
                            v.another = false;
                            v.request = None;
                        }
                        if r["status"] == "stale" {
                            v.request = None;
                            v.selected = None;
                        }
                    }
                    Err(e) => v.error = Some(format!("{e} Retry checks the same request.")),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
impl Main {
    pub(super) fn open_dex_dispatch(&mut self, id: &str, w: &mut Window, cx: &mut Context<Self>) {
        if self.waifudex_dispatch.is_some() {
            return;
        }
        let Some(character) = self.roster.characters.get(id) else {
            return;
        };
        if let Some(profile) = &self.waifudex_preview {
            profile.read(cx).stage.clone().update(cx, |s, cx| s.play(false, cx));
        }
        for mini in self.waifudex.mini.values() {
            mini.update(cx, |s, cx| s.play(false, cx));
        }
        let previous = w.focused(cx);
        let picker = cx.new(|cx| {
            DispatchPicker::new(self.repo.clone(), self.app_home.clone(), id.into(), character.name.clone(), self.hub_members.clone(), cx)
        });
        w.focus(&picker.read(cx).focus.clone(), cx);
        cx.subscribe_in(&picker, w, move |m, _, event: &DispatchEvent, w, cx| {
            match event {
                DispatchEvent::Close => {
                    m.waifudex_dispatch = None;
                    if let Some(f) = &previous {
                        w.focus(f, cx);
                    }
                }
                DispatchEvent::Created { terminal, project, branch } => {
                    m.waifudex_dispatch = None;
                    if let Some(f) = &previous {
                        w.focus(f, cx);
                    }
                    m.toasts.push(("Session started".into(), format!("Started {terminal} in {project} · {branch}")));
                    m.refresh_observe(true, cx);
                }
                DispatchEvent::Jump(terminal) => {
                    m.waifudex_dispatch = None;
                    m.waifudex_preview = None;
                    m.jump_to_member(terminal, w, cx);
                }
                DispatchEvent::Projects => {
                    m.waifudex_dispatch = None;
                    m.waifudex_preview = None;
                    if !m.panel_open(PanelKind::Projects) {
                        m.toggle_panel(PanelKind::Projects, cx);
                    }
                    m.raise("panel-projects");
                }
            }
            cx.notify();
        })
        .detach();
        self.waifudex_dispatch = Some(picker);
        cx.notify();
    }
}
impl Render for DispatchPicker {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.skin.begin();
        let width = (f32::from(w.viewport_size().width) - 32.).clamp(220., 560.);
        let selected = self.selected.and_then(|i| self.destinations.get(i));
        let project = selected.map(|d| d.project.clone());
        let mut choices = div().flex().flex_col().gap(px(crate::tokens::space::S));
        let mut seen = BTreeSet::new();
        for (i, d) in self.destinations.iter().enumerate() {
            if seen.insert(d.project.clone()) {
                choices = choices.child(
                    button(format!("dex-project-{i}"), d.project_name.clone())
                        .w_full()
                        .when(project.as_ref() == Some(&d.project), |d| d.bg(hex(0x565468)))
                        .when(self.pending, |d| d.opacity(0.5))
                        .on_click(cx.listener(move |v, _, _, cx| v.select(i, cx))),
                );
            }
        }
        let mut branches = div().flex().flex_col().gap(px(crate::tokens::space::S));
        for (i, d) in self.destinations.iter().enumerate().filter(|(_, d)| Some(&d.project) == project.as_ref()) {
            branches = branches.child(
                button(format!("dex-branch-{i}"), format!("{} · {}", d.branch, d.workspace))
                    .w_full()
                    .when(self.selected == Some(i), |d| d.bg(hex(0x565468)))
                    .when(self.pending, |d| d.opacity(0.5))
                    .on_click(cx.listener(move |v, _, _, cx| v.select(i, cx))),
            );
        }
        let matches = self.matches();
        let mut conflicts = div().flex().flex_col().gap(px(crate::tokens::space::S));
        for terminal in &matches {
            let id = terminal.clone();
            conflicts = conflicts.child(button(format!("dex-conflict-{terminal}"), format!("Locate {terminal}")).on_click(cx.listener(
                move |v, _, _, cx| {
                    if !v.pending {
                        cx.emit(DispatchEvent::Jump(id.clone()));
                    }
                },
            )));
        }
        let label = if self.pending {
            "Starting…".into()
        } else {
            selected.map_or("Choose a destination".into(), |d| {
                format!("{} in {}", if self.error.is_some() && self.request.is_some() { "Retry" } else { "Start session" }, d.project_name)
            })
        };
        let can = self.can_submit();
        div()
            .id("dex-dispatch-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .tab_group()
            .role(gpui::Role::Dialog)
            .aria_label(format!("Start a session for {}", self.name))
            .bg(gpui::rgba(0x000000aa))
            .flex()
            .items_center()
            .justify_center()
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|v, e: &gpui::KeyDownEvent, w, cx| {
                if e.keystroke.key == "tab" {
                    trap_tab(&v.focus, e, w, cx);
                    return;
                }
                if e.keystroke.key == "escape" && !v.pending {
                    cx.emit(DispatchEvent::Close);
                }
                cx.stop_propagation();
            }))
            .child(
                div()
                    .id("dex-dispatch-panel")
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
                    .child(div().relative().text_size(px(crate::tokens::text::PANEL)).child(format!("Start a session for {}", self.name)))
                    .child(
                        div()
                            .relative()
                            .text_size(px(crate::tokens::text::BODY))
                            .child("This starts a new session. It does not move or stop existing sessions."),
                    )
                    .when(self.loading, |d| d.child(div().relative().child("Loading projects and worktrees…")))
                    .when(!self.loading && self.destinations.is_empty(), |d| {
                        d.child(
                            div().relative().child("No available local worktrees.").child(
                                button("dex-manage-projects".into(), "Manage projects".into())
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(DispatchEvent::Projects))),
                            ),
                        )
                    })
                    .child(div().relative().child("Project").child(choices))
                    .child(div().relative().child("Worktree").child(branches))
                    .when(!matches.is_empty(), |d| {
                        d.child(div().relative().child("This waifu already has a session here.").child(conflicts).child(
                            Checkbox::new("dex-another").label("Start another session here").checked(self.another).on_click(cx.listener(
                                |v, on: &bool, _, cx| {
                                    if !v.pending {
                                        v.another = *on;
                                        v.request = None;
                                        cx.notify();
                                    }
                                },
                            )),
                        ))
                    })
                    .children(self.error.clone().map(|error| div().relative().text_color(hex(0xf4b9aa)).child(error)))
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_wrap()
                            .gap(px(crate::tokens::space::S))
                            .child(button("dex-dispatch-cancel".into(), "Cancel".into()).when(self.pending, |d| d.opacity(0.5)).on_click(
                                cx.listener(|v, _, _, cx| {
                                    if !v.pending {
                                        cx.emit(DispatchEvent::Close);
                                    }
                                }),
                            ))
                            .child(
                                button("dex-destinations-refresh".into(), "Refresh".into())
                                    .when(self.pending, |d| d.opacity(0.5))
                                    .on_click(cx.listener(|v, _, _, cx| v.refresh(cx))),
                            )
                            .child(
                                button("dex-dispatch-submit".into(), label)
                                    .min_h(px(44.))
                                    .when(!can, |d| d.opacity(0.5))
                                    .on_click(cx.listener(|v, _, _, cx| v.submit(cx))),
                            ),
                    ),
            )
    }
}
