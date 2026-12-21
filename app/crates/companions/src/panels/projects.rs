//! The Projects panel: the projects on the field, starting the first waifu of a folder, and taking a project off the field.
use super::{button, small, text_box};
use crate::ui::hex;
use crate::{Content, DIM, GOLD, Main, WorktreeMode, helpers};
use companion_hub::world::Member;
use gpui::prelude::*;
use gpui::{AnyElement, Context, Div, PathPromptOptions, SharedString, Stateful, div, px};
use gpui_component::checkbox::Checkbox;
use gpui_component::select::Select;
use serde_json::Value;

impl Main {
    pub(super) fn projects_panel(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let members = self.hub_members.clone();
        let mut projects: Vec<String> = members.iter().map(|m| m.project.clone()).collect();
        projects.sort();
        projects.dedup();
        if self.remove_project_confirm.as_ref().is_some_and(|p| !projects.contains(p)) {
            self.remove_project_confirm = None;
        }
        self.projects_section(&projects, &members, cx).into_any_element()
    }

    /// Settings → Projects: an island lives as long as a companion runs in its folder, so "add" starts
    /// one there (`waifu spawn`) and "remove" dismisses every local companion of that project.
    pub(super) fn projects_section(&self, projects: &[String], members: &[Member], cx: &mut Context<Self>) -> Stateful<Div> {
        let spawning = self.is_busy("project-spawn");
        let weak = cx.entity().downgrade();
        let mut section = div()
            .id("projects")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .pt(px(8.))
            .child(div().text_size(px(crate::tokens::text::READING)).flex().items_center().gap(px(crate::tokens::space::S)).child(self.rpg.icon("treasure-chart.png")).text_color(hex(GOLD)).child("Projects"))
            .child(small("An island stands while a waifu runs in its folder. Add one by starting a waifu there; remove one by dismissing every waifu in it.".into(), DIM))
            .child(
                // Reading order: where, how, then the action; wrap on compact panels.
                div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .gap(px(crate::tokens::space::S))
                    .items_center()
                    .child(text_box(&self.project_text, false).flex_1().min_w(px(160.)).py(px(4.)))
                    .child(self.reach("project-browse", button("project-browse".into(), "Browse…".into()), cx).on_click(cx.listener(|this, _, _, cx| this.browse_project(cx))))
                    .child(div().w(px(134.)).flex_none().child(Select::new(&self.project_agent).id("project-agent").placeholder("Harness")))
                    .child(
                        div().flex_none().child(Checkbox::new("project-main").label("Main checkout").checked(self.project_main).on_click(move |checked, _, cx| {
                            let _ = weak.update(cx, |m, cx| {
                                m.project_main = *checked;
                                cx.notify();
                            });
                        })),
                    )
                    .child(
                        self.reach("project-add", button("project-add".into(), if spawning { "Starting…".into() } else { "Add project".into() }), cx)
                            .when(spawning, |d| d.text_color(hex(DIM)))
                            .on_click(cx.listener(|this, _, _, cx| this.add_project(cx))),
                    ),
            );
        if let Some(n) = self.notices.get("project-spawn") {
            section = section.child(small(n.clone(), 0xeee5d3));
        }
        for project in projects {
            let local: Vec<&Member> = members.iter().filter(|m| &m.project == project && !m.terminal.contains('/')).collect();
            let busy = local.iter().any(|m| self.is_busy(&format!("dismiss:{}", m.key())));
            let confirming = self.remove_project_confirm.as_deref() == Some(project.as_str());
            let mut row = div()
                .id(SharedString::from(format!("project-row-{project}")))
                .w_full()
                .min_w_0()
                .flex()
                .flex_wrap()
                .gap(px(crate::tokens::space::S))
                .items_center()
                .child(div().flex_1().min_w_0().whitespace_nowrap().overflow_hidden().child(project.clone()))
                .child(small(format!("{} local waifu{}", local.len(), if local.len() == 1 { "" } else { "s" }), DIM));
            if busy {
                row = row.child(small("Dismissing…".into(), DIM));
            } else if confirming {
                let (p1, n) = (project.clone(), local.len());
                row = row
                    .child(
                        self.reach(
                            &format!("project-remove-yes-{project}"),
                            button(format!("project-remove-yes-{project}"), format!("Dismiss {n} and remove")),
                            cx,
                        )
                        .text_color(hex(crate::tokens::ERROR))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_project_confirm = None;
                            this.remove_project(&p1, cx);
                        })),
                    )
                    .child(
                        self.reach(
                            &format!("project-remove-no-{project}"),
                            button(format!("project-remove-no-{project}"), "Keep".into()),
                            cx,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.remove_project_confirm = None;
                            cx.notify();
                        })),
                    );
            } else if local.is_empty() {
                row = row.child(small("Remote only".into(), DIM)); // nothing here can be dismissed from this machine
            } else {
                let p = project.clone();
                row = row.child(
                    self.reach(&format!("project-remove-{project}"), button(format!("project-remove-{project}"), "Remove".into()), cx)
                        .text_color(hex(crate::tokens::ERROR))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.remove_project_confirm = Some(p.clone());
                            // The keyboard waits on Keep, not on the button that dismisses the waifus.
                            if let Some((nav, _)) = this.panel_scroll(crate::PanelKind::Projects) {
                                nav.want(&[format!("project-remove-no-{p}")]);
                            }
                            cx.notify();
                        })),
                );
            }
            section = section.child(row);
        }
        section
    }

    /// The system's folder picker fills the project field.
    pub(crate) fn browse_project(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: Some("Choose".into()) });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.first()
            {
                let text = path.to_string_lossy().to_string();
                let _ = this.update(cx, |m, cx| {
                    m.set_project_text = Some(text);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Starts the first companion of a folder (`waifu spawn <agent> --cwd <dir>`); the island follows.
    pub(crate) fn add_project(&mut self, cx: &mut Context<Self>) {
        let typed = self.project_text.read(cx).value().trim().to_string();
        if typed.is_empty() || self.busy.contains("project-spawn") {
            return;
        }
        let home = std::env::var("HOME").unwrap_or_default();
        let expanded = match typed.strip_prefix("~/") {
            Some(rest) => format!("{home}/{rest}"),
            None if typed == "~" => home.clone(),
            None => typed.clone(),
        };
        let path = std::path::PathBuf::from(&expanded);
        if !path.is_absolute() {
            self.notices.insert("project-spawn".into(), format!("{typed}: use an absolute path (or ~/…)."));
            cx.notify();
            return;
        }
        // Whether it is a folder is checked on the background task: a slow or unmounted path must not hold the window.
        self.busy.insert("project-spawn".into());
        self.notices.remove("project-spawn");
        cx.notify();
        let agent = self.project_agent.read(cx).selected_value().copied().unwrap_or("claude").to_string();
        let (app_home, main) = (self.app_home.clone(), self.project_main);
        let task = cx.background_executor().spawn(async move { helpers::spawn_in(&app_home, &agent, &path, main) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                m.busy.remove("project-spawn");
                match result {
                    Ok(v) => {
                        let name = v.get("character").and_then(Value::as_str).map(|c| m.name_of(c).0).unwrap_or_default();
                        let terminal = v.get("terminal").and_then(Value::as_str).unwrap_or("");
                        let w = helpers::warnings(&v);
                        m.notices.insert("project-spawn".into(), format!("{name} is on {terminal}. {w}").trim().to_string());
                        m.set_project_text = Some(String::new());
                    }
                    Err(e) => {
                        m.notices.insert("project-spawn".into(), e);
                    }
                }
                m.refresh_observe(true, cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// Dismisses every local companion of a project, each through `dismiss` (so the cards show their own
    /// progress and the chat windows close as they go); the island goes with the last.
    /// A dismissal in `project` finished: a Remove project confirmation waiting on it closes once none
    /// is left running, or shows what failed.
    pub(super) fn project_dismissed(&mut self, gone: &Member, cx: &mut Context<Self>) {
        let Some(e) = &self.worktree_edit else { return };
        // What the window waits on: the project's companions (Remove project) or the folder's (gone).
        let (mode, project, worktree) = (e.mode, e.member.project.clone(), e.member.worktree.clone());
        let scope = |m: &Member| match mode {
            WorktreeMode::RemoveProject => m.project == project,
            WorktreeMode::Gone => m.worktree == worktree,
            _ => false,
        };
        if !e.busy || !scope(gone) {
            return;
        }
        let running = self.hub_members.iter().any(|m| scope(m) && self.busy.contains(&format!("dismiss:{}", m.key())));
        if running {
            return;
        }
        match self.notices.get("dismiss").cloned() {
            Some(err) => {
                if let Some(e) = &mut self.worktree_edit {
                    e.busy = false;
                    e.error = Some(err);
                }
            }
            None => {
                self.worktree_edit = None;
                self.wins.retain(|w| !matches!(w.content, Content::Worktree));
            }
        }
        cx.notify();
    }

    pub(crate) fn remove_project(&mut self, project: &str, cx: &mut Context<Self>) {
        let targets: Vec<Member> = self.hub_members.iter().filter(|m| m.project == project && !m.terminal.contains('/')).cloned().collect();
        for m in &targets {
            self.dismiss(m, cx);
        }
    }
}
