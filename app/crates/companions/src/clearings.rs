//! Cleaning up a project's worktrees from the app: the CLI's review of each project's clearings, read now and
//! then (`waifu clearings <project> --json`), shows each one's pull request on its pill; "Clean up" by a
//! project's title opens a window that lists the merged worktrees nobody works in, and removes the chosen
//! ones one by one, each checked again by the CLI just before it goes.
use crate::panels::button;
use crate::ui::hex;
use crate::{Content, DIM, GOLD, Main, helpers};
use companion_hub::world::basename;
use companion_state::clearings::Report;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Window, div, px};
use gpui_component::checkbox::Checkbox;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::time::Duration;

/// How often each project's clearings are reviewed again. The CLI asks GitHub at most every two minutes.
const EVERY: Duration = Duration::from_secs(120);

/// The cleanup window: which project, which of its worktrees are left out, and how the removal goes.
#[derive(Clone, Default)]
pub(crate) struct Cleanup {
    pub project: String,
    /// The worktrees the user unticked.
    pub keep: BTreeSet<String>,
    /// Removing: what is being done now.
    pub progress: Option<String>,
    /// Reading the project's clearings again.
    pub reading: bool,
}

impl Main {
    /// Reviews the projects on the field now and every two minutes after, one after another, off the main thread.
    pub(crate) fn watch_clearings(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(8)).await;
            loop {
                let Ok(projects) = this.update(cx, |m, _| m.clearing_projects()) else { break };
                for project in projects {
                    if this.update(cx, |m, cx| m.read_clearings(&project, cx)).is_err() {
                        return;
                    }
                }
                cx.background_executor().timer(EVERY).await;
            }
        })
        .detach();
    }

    /// The projects worth reviewing: local, real ones with a waifu on the field. None while a fixture stands in.
    fn clearing_projects(&self) -> Vec<String> {
        if self.clearings_fixed {
            return vec![];
        }
        let mut projects: Vec<String> = self
            .hub_members
            .iter()
            .filter(|m| !m.terminal.contains('/') && !crate::hub::debug_islands::is_debug(&m.project))
            .map(|m| m.project.clone())
            .collect();
        projects.sort();
        projects.dedup();
        projects
    }

    /// Reads one project's clearings again, in the background; the pills and an open window follow.
    pub(crate) fn read_clearings(&mut self, project: &str, cx: &mut Context<Self>) {
        if self.clearings_fixed || !self.clearings_reading.insert(project.to_string()) {
            return;
        }
        let (repo, home, project) = (self.repo.clone(), self.app_home.clone(), project.to_string());
        let args = vec![project.clone(), "--json".to_string()];
        let task = cx.background_executor().spawn(async move { helpers::run_cli(&repo, &home, "clearings", &args) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                m.clearings_reading.remove(&project);
                if let Some(c) = m.cleanup.as_mut().filter(|c| c.project == project) {
                    c.reading = false;
                }
                match result.and_then(|v| serde_json::from_value::<Report>(v).map_err(|e| e.to_string())) {
                    Ok(report) => {
                        let mut all = (*m.clearings).clone();
                        all.insert(project.clone(), report);
                        m.set_clearings(Rc::new(all), cx);
                    }
                    // A project that cannot be reviewed (not a Git checkout, the CLI not set up) shows nothing.
                    Err(e) => {
                        if m.cleanup.as_ref().is_some_and(|c| c.project == project) {
                            m.notices.insert("cleanup".into(), e);
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(crate) fn set_clearings(&mut self, clearings: Rc<HashMap<String, Report>>, cx: &mut Context<Self>) {
        self.clearings = clearings.clone();
        self.hub.update(cx, |h, cx| h.set_clearings(clearings, cx));
    }

    /// The worktrees of `project` that may go, as the window offers them: never one a waifu on the field stands in.
    fn removable<'a>(&self, report: &'a Report) -> Vec<&'a companion_state::clearings::Clearing> {
        report.clearings.iter().filter(|c| c.candidate && !self.hub_members.iter().any(|m| m.worktree == c.path)).collect()
    }

    pub(crate) fn open_cleanup(&mut self, project: &str, cx: &mut Context<Self>) {
        if self.cleanup.as_ref().is_some_and(|c| c.progress.is_some()) {
            self.raise("cleanup");
            return cx.notify();
        }
        self.notices.remove("cleanup");
        self.cleanup = Some(Cleanup { project: project.to_string(), reading: !self.clearings_fixed, ..Cleanup::default() });
        if !self.wins.iter().any(|w| matches!(w.content, Content::Cleanup)) {
            let (vw, vh) = self.viewport;
            let bx = companion_hub::world::clamp_window(
                companion_hub::world::WindowBox { x: vw / 2.0 - 300.0, y: vh / 2.0 - 260.0, w: 600.0, h: 520.0 },
                vw,
                vh,
                None,
            );
            self.z += 1;
            self.wins.push(crate::FloatingWin { key: "cleanup".into(), content: Content::Cleanup, bx, folded: false, z: self.z });
        } else {
            self.raise("cleanup");
        }
        // What is shown is read again: a worktree may have changed since the last review.
        self.read_clearings(project, cx);
        cx.notify();
    }

    pub(crate) fn close_cleanup(&mut self, cx: &mut Context<Self>) {
        if self.cleanup.as_ref().is_some_and(|c| c.progress.is_some()) {
            return;
        }
        self.cleanup = None;
        self.wins.retain(|w| !matches!(w.content, Content::Cleanup));
        cx.notify();
    }

    pub(crate) fn cleanup_title(&self) -> String {
        self.cleanup.as_ref().map_or("Clean up".into(), |c| format!("Clean up · {}", basename(&c.project)))
    }

    pub(crate) fn cleanup_window(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(cleanup) = self.cleanup.clone() else {
            return div().p(px(8.)).child("Nothing to clean up.").into_any_element();
        };
        let text = |s: String, color: u32| div().text_size(px(crate::tokens::text::BODY)).text_color(hex(color)).child(s);
        let mut body = div().flex().flex_col().gap(px(crate::tokens::space::S)).p(px(crate::tokens::space::M)).child(text(
            "These worktrees are merged and nobody works in them. Removing one deletes its folder, with the files Git \
             ignores there (dependencies, build output, local settings such as .env), and its local branch; the branch \
             on GitHub and its pull request stay. Each is checked again just before it goes: one that has changed since \
             is kept."
                .into(),
            DIM,
        ));
        let report = self.clearings.get(&cleanup.project).cloned();
        let Some(report) = report else {
            let waiting =
                if cleanup.reading { "Reading the worktrees…".to_string() } else { "No review of this project yet.".to_string() };
            return body.child(text(self.notices.get("cleanup").cloned().unwrap_or(waiting), DIM)).into_any_element();
        };
        if let Some(note) = &report.note {
            body = body.child(text(
                format!("No pull requests: {note} Merged into {} still counts.", report.base.as_deref().unwrap_or("the default branch")),
                DIM,
            ));
        }
        let removable = self.removable(&report);
        let chosen: Vec<(String, String, String)> = removable
            .iter()
            .filter(|c| !cleanup.keep.contains(&c.path))
            .map(|c| (c.path.clone(), c.head.clone(), c.name.clone()))
            .collect();
        if removable.is_empty() {
            body = body.child(text("Nothing to clean up: no merged worktree is free.".into(), GOLD));
        }
        let busy = cleanup.progress.is_some();
        let mut list = div().id("cleanup-list").flex().flex_col().gap(px(crate::tokens::space::S)).overflow_y_scroll().max_h(px(300.));
        for c in &removable {
            let path = c.path.clone();
            let weak = cx.entity().downgrade();
            let ticked = !cleanup.keep.contains(&c.path);
            let why = match (&c.pr, c.subject.is_empty()) {
                (_, false) => format!("{} · {}", c.why, c.subject),
                _ => c.why.clone(),
            };
            list = list.child(
                div()
                    .flex()
                    .items_start()
                    .gap(px(crate::tokens::space::S))
                    .child(div().flex_none().child(Checkbox::new(format!("cleanup-{}", c.path)).checked(ticked).on_click(
                        move |on, _, cx| {
                            let _ = weak.update(cx, |m, cx| {
                                // While it removes, what was chosen stays as it was.
                                if let Some(cl) = m.cleanup.as_mut().filter(|c| c.progress.is_none()) {
                                    if *on {
                                        cl.keep.remove(&path);
                                    } else {
                                        cl.keep.insert(path.clone());
                                    }
                                }
                                cx.notify();
                            });
                        },
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .gap(px(crate::tokens::space::S))
                                    .child(div().text_color(hex(GOLD)).child(c.name.clone()))
                                    .child(text(if c.branch.is_empty() { "detached".into() } else { c.branch.clone() }, DIM)),
                            )
                            .child(text(why, DIM)),
                    ),
            );
        }
        body = body.child(list);
        if let Some(kept) = report.kept() {
            body = body.child(text(kept, DIM));
        }
        if let Some(e) = self.notices.get("cleanup") {
            body = body.child(text(e.clone(), 0xff8b83));
        }
        let n = chosen.len();
        let label = match &cleanup.progress {
            Some(p) => p.clone(),
            None if n == 0 => "Nothing chosen".into(),
            None => format!("Remove {n} worktree{}", if n == 1 { "" } else { "s" }),
        };
        let project = cleanup.project.clone();
        body.child(
            div()
                .flex()
                .gap(px(crate::tokens::space::S))
                .child(
                    button("cleanup-remove".into(), label)
                        .children(crate::probe::mark("cleanup-remove"))
                        .when(busy || n == 0, |b| b.opacity(0.5))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if n > 0 {
                                this.run_cleanup(&project, chosen.clone(), cx);
                            }
                        })),
                )
                .child(
                    button("cleanup-cancel".into(), "Close".into())
                        .children(crate::probe::mark("cleanup-cancel"))
                        .when(busy, |b| b.opacity(0.5))
                        .on_click(cx.listener(|this, _, _, cx| this.close_cleanup(cx))),
                ),
        )
        .into_any_element()
    }

    /// Removes the chosen worktrees one after another, each through the CLI, which refuses one that is no longer
    /// what was reviewed or no longer safe to lose. A toast says how it went; one that stayed, and why, stays on.
    fn run_cleanup(&mut self, project: &str, chosen: Vec<(String, String, String)>, cx: &mut Context<Self>) {
        let Some(c) = self.cleanup.as_mut().filter(|c| c.progress.is_none()) else { return };
        c.progress = Some("Removing…".into());
        self.notices.remove("cleanup");
        cx.notify();
        let (repo, home, project) = (self.repo.clone(), self.app_home.clone(), project.to_string());
        cx.spawn(async move |this, cx| {
            let total = chosen.len();
            let (mut removed, mut kept) = (0, Vec::new());
            for (i, (path, head, name)) in chosen.into_iter().enumerate() {
                let _ = this.update(cx, |m, cx| {
                    if let Some(c) = m.cleanup.as_mut() {
                        c.progress = Some(format!("Removing {} of {total}: {name}…", i + 1));
                    }
                    cx.notify();
                });
                let (repo, home) = (repo.clone(), home.clone());
                let args = vec!["remove".to_string(), project.clone(), path, head];
                match cx.background_executor().spawn(async move { helpers::run_cli(&repo, &home, "clearings", &args) }).await {
                    Ok(_) => removed += 1,
                    Err(e) => kept.push(format!("{name}: {e}")),
                }
            }
            let _ = this.update(cx, |m, cx| {
                if removed > 0 {
                    m.toasts.push(("Cleaned up".into(), format!("{removed} worktree{} removed.", if removed == 1 { "" } else { "s" })));
                }
                if !kept.is_empty() {
                    m.sticky_toasts.push(("Not every worktree was removed".into(), kept.join("\n")));
                }
                if let Some(c) = m.cleanup.as_mut() {
                    c.progress = None;
                    c.keep.clear();
                }
                m.close_cleanup(cx);
                m.read_clearings(&project, cx);
            });
        })
        .detach();
    }
}
