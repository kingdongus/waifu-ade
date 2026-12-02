//! A worktree in a window of its own: renaming it, and reviewing and deleting it.
use super::{button, text_box};
use crate::ui::hex;
use crate::{Content, DIM, GOLD, Main, PANEL, WorktreeEdit, WorktreeMode, helpers};
use companion_chat::colors;
use companion_hub::world::{Member, basename, worktree_label};
use gpui::prelude::*;
use gpui::{AnyElement, Context, MouseButton, Window, div, px};
use serde_json::Value;
use std::time::Duration;

impl Main {
    /// Which of these waifus are locked, said as the reason nothing can be dismissed yet; None when none is.
    fn locked_names(&self, members: &[Member]) -> Option<String> {
        let names: Vec<String> = members.iter().filter(|m| self.is_locked(m)).map(|m| self.name_of(&m.character).0).collect();
        match names.len() {
            0 => None,
            1 => Some(format!("{0} is locked: unlock {0} first.", names[0])),
            _ => Some(format!("Locked: {}. Unlock them first.", names.join(", "))),
        }
    }

    pub(crate) fn worktree_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.sync_fields(window, cx);
        let Some(edit) = self.worktree_edit.clone() else {
            return div().p(px(8.)).child("Nothing to edit.").into_any_element();
        };
        let busy = edit.busy;
        let path = edit.member.worktree.clone();
        let name = if edit.member.name.is_empty() { worktree_label(basename(&path)) } else { edit.member.name.clone() };
        let mut root = div()
            .id("worktree-editor")
            .w_full()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::S))
            .p(px(8.))
            .text_size(px(crate::tokens::text::BODY))
            .text_color(hex(colors::LIGHT))
            .bg(hex(colors::FILL));
        if edit.mode == WorktreeMode::Gone {
            let local: Vec<Member> = self.hub_members.iter().filter(|m| m.worktree == path && !m.terminal.contains('/')).cloned().collect();
            let names: Vec<String> = local.iter().map(|m| self.name_of(&m.character).0).collect();
            let n = local.len();
            let busy = edit.busy || local.iter().any(|m| self.is_busy(&format!("dismiss:{}", m.key())));
            let locked = self.locked_names(&local);
            return root
                .child(div().text_size(px(crate::tokens::text::EMPHASIS)).text_color(hex(0xf0bc75)).child(format!("{name} is already gone")))
                .child(div().text_color(hex(DIM)).child(path.clone()))
                .child(div().child(
                    "Its folder was removed outside the app (often by its own waifu, cleaning up after a merge), so there is nothing left to delete.",
                ))
                .child(div().child(if n == 0 {
                    "No waifu runs there any more; the clearing goes once the field catches up.".to_string()
                } else {
                    format!("Still running in it: {}. Dismiss them to clear it from the Hub; their chats are archived.", names.join(", "))
                }))
                .children(locked.clone().map(|l| div().text_color(hex(crate::tokens::ERROR)).child(l)))
                .children(edit.error.clone().map(|e| div().text_color(hex(crate::tokens::ERROR)).child(e)))
                .child(
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .when(n > 0 && locked.is_none(), |d| {
                            d.child(
                                button("worktree-gone-dismiss".into(), if busy { "Dismissing…".into() } else { format!("Dismiss {n}") })
                                    .text_color(hex(crate::tokens::ERROR))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        // The window stays until every dismissal is done (`project_dismissed`).
                                        if busy {
                                            return;
                                        }
                                        if let Some(e) = &mut this.worktree_edit {
                                            e.busy = true;
                                            e.error = None;
                                        }
                                        this.notices.remove("dismiss");
                                        for m in &local {
                                            this.dismiss(m, cx);
                                        }
                                    })),
                            )
                        })
                        .child(
                            button("worktree-cancel".into(), "Cancel".into())
                                .on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
                        ),
                )
                .into_any_element();
        }
        if edit.mode == WorktreeMode::RemoveProject {
            let project = edit.member.project.clone();
            let local: Vec<Member> =
                self.hub_members.iter().filter(|m| m.project == project && !m.terminal.contains('/')).cloned().collect();
            let names: Vec<String> = local.iter().map(|m| self.name_of(&m.character).0).collect();
            let n = local.len();
            let busy = edit.busy || local.iter().any(|m| self.is_busy(&format!("dismiss:{}", m.key())));
            let locked = self.locked_names(&local);
            let p = project.clone();
            return root
                .child(div().text_size(px(crate::tokens::text::EMPHASIS)).text_color(hex(0xf0bc75)).child(format!("Remove {} from the Hub?", basename(&project))))
                .child(div().text_color(hex(DIM)).child(project.clone()))
                .child(div().child(if n == 0 {
                    "No waifu runs here on this Mac, so there is nothing to dismiss.".to_string()
                } else {
                    format!("Dismisses its {n} local waifu{}: {}. Their chats are archived.", if n == 1 { "" } else { "s" }, names.join(", "))
                }))
                .child(div().text_color(hex(DIM)).child("Nothing on disk changes: the checkout, its branches and its worktrees stay. Start a waifu there to bring the island back."))
                .children(locked.clone().map(|l| div().text_color(hex(crate::tokens::ERROR)).child(l)))
                .children(edit.error.clone().map(|e| div().text_color(hex(crate::tokens::ERROR)).child(e)))
                .child(
                    div()
                        .flex()
                        .gap(px(crate::tokens::space::S))
                        .when(n > 0 && locked.is_none(), |d| {
                            d.child(
                                button("project-remove-confirm".into(), if busy { "Dismissing…".into() } else { format!("Dismiss {n} and remove") })
                                    .text_color(hex(crate::tokens::ERROR))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        // The window stays until every dismissal is done (`project_dismissed`).
                                        if busy {
                                            return;
                                        }
                                        if let Some(e) = &mut this.worktree_edit {
                                            e.busy = true;
                                            e.error = None;
                                        }
                                        this.notices.remove("dismiss"); // an older failure is not this one
                                        this.remove_project(&p, cx);
                                    })),
                            )
                        })
                        .child(
                            button("worktree-cancel".into(), "Cancel".into())
                                .on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
                        ),
                )
                .into_any_element();
        }
        if edit.mode == WorktreeMode::Delete {
            let plan = edit.preview.clone();
            let ready = plan.is_some() && !busy;
            root = root
                .child(
                    div()
                        .text_size(px(crate::tokens::text::EMPHASIS))
                        .text_color(hex(crate::tokens::ERROR))
                        .child(format!("Delete {name}?")),
                )
                .child(div().text_color(hex(DIM)).child(path.clone()));
            if let Some(plan) = &plan {
                let branch = plan.get("branch").and_then(Value::as_str).unwrap_or("");
                let changes = plan.get("changes").and_then(Value::as_u64).unwrap_or(0);
                let terminals: Vec<String> = plan
                    .get("terminals")
                    .and_then(Value::as_array)
                    .map(|t| {
                        t.iter()
                            .map(|x| {
                                let who = x.get("character").or_else(|| x.get("name")).and_then(Value::as_str).unwrap_or("");
                                format!("{} ({})", self.name_of(who).0, x.get("terminal").and_then(Value::as_str).unwrap_or(""))
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                root = root
                    .child(div().child(format!(
                        "Permanently delete this folder, including untracked and ignored files, and {}.",
                        if branch.is_empty() {
                            "its detached checkout".to_string()
                        } else {
                            format!("branch {branch} (including unmerged commits)")
                        }
                    )))
                    .child(div().child(format!(
                        "{changes} changed/untracked entries. Stop {} terminal{}: {}. Their waifu chat history will be archived.",
                        terminals.len(),
                        if terminals.len() == 1 { "" } else { "s" },
                        terminals.join(", ")
                    )))
                    .child(div().child("Are you sure? This cannot be undone."));
            }
            let mut controls = div().flex().flex_wrap().gap(px(crate::tokens::space::S));
            if plan.is_some() {
                controls = controls.child(
                    button("worktree-delete-confirm".into(), if busy { "Removing…".into() } else { "Yes, delete".into() })
                        .text_color(hex(if ready { crate::tokens::ERROR } else { DIM }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if ready {
                                this.delete_worktree(cx);
                            }
                        })),
                );
            }
            if !busy {
                controls = controls.child(
                    button("worktree-review-refresh".into(), "Review again".into())
                        .on_click(cx.listener(|this, _, _, cx| this.inspect_worktree(cx))),
                );
            }
            controls = controls.child(
                button("worktree-cancel".into(), "Cancel".into()).on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
            );
            root = root.child(controls);
            if let Some(n) = &edit.notice {
                root = root.child(div().child(n.clone()));
            }
            if let Some(e) = &edit.error {
                root = root.child(div().text_color(hex(crate::tokens::ERROR)).child(e.clone()));
            }
            return root.into_any_element();
        }
        // A rename has no window: it is the one-line editor (`rename_overlay`).
        root.into_any_element()
    }

    /// Synchronize the Hub's inline rename, or show the fallback editor for other panels.
    /// Enter saves, Escape aborts; blank keeps the folder's name.
    pub(crate) fn rename_overlay(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.sync_fields(window, cx);
        let edit = self.worktree_edit.clone().filter(|e| e.mode == WorktreeMode::Rename);
        let inline = edit
            .as_ref()
            .filter(|_| self.rename_at.is_none())
            .map(|e| (e.member.worktree.clone(), self.worktree_text.clone(), e.error.clone()));
        self.hub.update(cx, |hub, cx| {
            if hub.inline_rename != inline {
                hub.inline_rename = inline;
                cx.notify();
            }
        });
        let edit = edit?;
        let (x, y) = self.rename_at?;
        let (vw, vh) = self.viewport;
        let w = 360.0;
        let (x, y) = ((x - 24.0).min(vw - w - 8.0).max(8.0), (y + 14.0).min(vh - 90.0).max(8.0));
        let mut line = div()
            .id("rename-overlay")
            .absolute()
            .left(px(x as f32))
            .top(px(y as f32))
            .w(px(w as f32))
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::XS))
            .p(px(6.))
            .bg(hex(PANEL))
            .border_1()
            .border_color(hex(GOLD))
            .text_size(px(crate::tokens::text::BODY))
            .text_color(hex(colors::LIGHT))
            // Clicks stay here (they would start a pan on the Hub), and Esc aborts before the field sees it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .capture_key_down(cx.listener(|this, ev: &gpui::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_worktree_editor(cx);
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::S))
                    .child(text_box(&self.worktree_text, false).flex_1().min_w_0())
                    .child(
                        button("rename-abort".into(), "✕".into()).on_click(cx.listener(|this, _, _, cx| this.close_worktree_editor(cx))),
                    ),
            );
        if edit.busy {
            line = line.child(div().text_color(hex(DIM)).child("Saving…"));
        } else if let Some(e) = &edit.error {
            line = line.child(div().text_color(hex(crate::tokens::ERROR)).child(e.clone()));
        }
        Some(line.into_any_element())
    }

    /// Opens the editor window for a worktree, by one of its local companions.
    pub(crate) fn edit_worktree(&mut self, member: &Member, mode: WorktreeMode, cx: &mut Context<Self>) {
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) || member.terminal.contains('/') {
            return;
        }
        // A worktree on its way out is not reviewed for deletion again.
        if matches!(mode, WorktreeMode::Delete | WorktreeMode::Gone) && self.removing.contains_key(&member.worktree) {
            self.toasts.push(("Deleting worktree".into(), "This worktree is already being removed.".into()));
            cx.notify();
            return;
        }
        self.worktree_edit = Some(WorktreeEdit { member: member.clone(), mode, busy: false, error: None, notice: None, preview: None });
        // Only a chosen name is pre-filled: an empty field keeps the folder name, as the editor says.
        // A worktree whose folder is already gone has nothing to delete (inspecting it fails): its companions
        // still running there are what is left.
        let mode = if mode == WorktreeMode::Delete && !std::path::Path::new(&member.worktree).exists() { WorktreeMode::Gone } else { mode };
        if let Some(e) = &mut self.worktree_edit {
            e.mode = mode;
        }
        self.set_worktree_text = Some(if mode == WorktreeMode::Delete { String::new() } else { member.name.clone() });
        match mode {
            WorktreeMode::Delete => {
                self.rename_at = None;
                self.open_worktree_window(cx);
                self.inspect_worktree(cx);
            }
            WorktreeMode::RemoveProject | WorktreeMode::Gone => {
                self.rename_at = None;
                self.open_worktree_window(cx);
            }
            // In place where ✎ was clicked; from anywhere else, near the top of the page.
            WorktreeMode::Rename => {
                if self.rename_at.is_none() {
                    self.rename_at = Some((self.viewport.0 / 2.0 - 180.0, 60.0));
                }
            }
        }
        cx.notify();
    }

    pub(crate) fn close_worktree_editor(&mut self, cx: &mut Context<Self>) {
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) {
            return;
        }
        self.worktree_edit = None;
        self.rename_at = None;
        self.wins.retain(|w| !matches!(w.content, Content::Worktree));
        cx.notify();
    }

    pub(super) fn worktree_args(&self, cmd: &str) -> Option<Vec<String>> {
        let e = self.worktree_edit.as_ref()?;
        Some(vec![cmd.to_string(), e.member.terminal.clone(), e.member.spawn.clone()])
    }

    /// The helper turns spaces into dashes and writes the name file.
    pub(crate) fn save_worktree_name(&mut self, cx: &mut Context<Self>) {
        let Some(mut args) = self.worktree_args("rename") else { return };
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) {
            return;
        }
        args.push(self.worktree_text.read(cx).value().trim().to_string()); // stray spaces around the name
        self.worktree_busy(true, None, cx);
        self.run_action(
            "worktree".into(),
            "companion-worktree-admin",
            args,
            true,
            |this, result, cx| match result {
                Ok(_) => {
                    this.worktree_edit = None;
                    this.rename_at = None;
                    this.wins.retain(|w| !matches!(w.content, Content::Worktree));
                    this.hub.update(cx, |h, _| h.forget_names());
                    cx.notify();
                }
                Err(e) => this.worktree_busy(false, Some(e), cx),
            },
            cx,
        );
    }

    pub(crate) fn inspect_worktree(&mut self, cx: &mut Context<Self>) {
        let Some(args) = self.worktree_args("inspect") else { return };
        if self.worktree_edit.as_ref().is_some_and(|e| e.busy) {
            return;
        }
        if let Some(e) = &mut self.worktree_edit {
            e.preview = None;
            e.notice = Some("Loading worktree…".into());
        }
        self.worktree_busy(true, None, cx);
        self.run_action(
            "worktree".into(),
            "companion-worktree-admin",
            args,
            false,
            |this, result, cx| {
                if let Some(e) = &mut this.worktree_edit {
                    match result {
                        Ok(v) => {
                            e.preview = Some(v);
                            e.notice = None;
                        }
                        Err(err) => {
                            e.error = Some(err);
                            e.notice = None;
                        }
                    }
                    e.busy = false;
                }
                cx.notify();
            },
            cx,
        );
    }

    /// Start the removal job, then follow its status until done or failed.
    /// Starts the removal the review window shows and closes that window at once: the removal runs in the
    /// background, several at a time if asked, and a toast says how each one ended. One that failed says so
    /// in a toast that stays until it is closed.
    pub(crate) fn delete_worktree(&mut self, cx: &mut Context<Self>) {
        let Some(edit) = self.worktree_edit.clone() else { return };
        let Some(plan) = edit.preview.clone() else { return };
        if edit.busy {
            return;
        }
        let field = |k: &str| plan.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let args = vec!["delete".to_string(), edit.member.terminal.clone(), edit.member.spawn.clone(), field("token"), field("phrase")];
        let name = if edit.member.name.is_empty() { worktree_label(basename(&edit.member.worktree)) } else { edit.member.name.clone() };
        let folder = edit.member.worktree.clone();
        if self.removing.contains_key(&folder) {
            return;
        }
        // The companions the plan removes with the worktree: they wave goodbye once it is done.
        let leaving: Vec<(String, String)> = plan
            .get("terminals")
            .and_then(Value::as_array)
            .map(|t| {
                t.iter()
                    .filter_map(|x| {
                        let terminal = x.get("terminal").and_then(Value::as_str)?.to_string();
                        let who = x.get("character").or_else(|| x.get("name")).and_then(Value::as_str).unwrap_or("");
                        Some((terminal, self.name_of(who).0))
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.removing.insert(folder.clone(), name.clone());
        self.worktree_edit = None;
        self.rename_at = None;
        self.wins.retain(|w| !matches!(w.content, Content::Worktree));
        self.toasts.push(("Deleting worktree".into(), format!("{name}: removal started. You will be told when it is done.")));
        cx.notify();
        let app_home = self.app_home.clone();
        let task = cx.background_executor().spawn(async move {
            let started = helpers::run_helper(&app_home, "companion-worktree-admin", &args)?;
            let id = started.get("id").and_then(Value::as_str).ok_or("The removal job returned no id.")?.to_string();
            Ok::<String, String>(id)
        });
        cx.spawn(async move |this, cx| {
            // How it ended: nothing more to say (`None`), or what went wrong.
            let finish = |m: &mut Main, failed: Option<String>, cx: &mut Context<Main>| {
                m.removing.remove(&folder);
                if let Some(why) = failed {
                    m.sticky_toasts.push(("Worktree not deleted".into(), format!("{name}: {why}")));
                }
                cx.notify();
            };
            let id = match task.await {
                Ok(id) => id,
                Err(e) => {
                    let _ = this.update(cx, |m, cx| finish(m, Some(e), cx));
                    return;
                }
            };
            let app_home = this.update(cx, |m, _| m.app_home.clone()).unwrap_or_default();
            for _ in 0..600 {
                let (home, id2) = (app_home.clone(), id.clone());
                let poll = cx
                    .background_executor()
                    .spawn(async move { helpers::run_helper(&home, "companion-worktree-admin", &["status".to_string(), id2]) })
                    .await;
                let ended = this.update(cx, |m, cx| {
                    let job = match poll {
                        Ok(j) => j,
                        Err(_) => {
                            finish(m, Some(format!("Could not read removal status. Job {id} continues independently.")), cx);
                            return true;
                        }
                    };
                    let message = job.get("message").and_then(Value::as_str).unwrap_or("").to_string();
                    match job.get("state").and_then(Value::as_str).unwrap_or("") {
                        "failed" => {
                            finish(m, Some(if message.is_empty() { "The removal failed.".into() } else { message }), cx);
                            true
                        }
                        "done" => {
                            let detail = if message.is_empty() { "Worktree, branch and waifus removed.".to_string() } else { message };
                            m.toasts.push(("Worktree deleted".into(), format!("{name}: {detail}")));
                            m.farewell(&leaving, cx);
                            m.hub.update(cx, |h, _| h.forget_names());
                            m.refresh_observe(true, cx);
                            finish(m, None, cx);
                            true
                        }
                        _ => false,
                    }
                });
                if ended.unwrap_or(true) {
                    return;
                }
                cx.background_executor().timer(Duration::from_secs(1)).await;
            }
            let _ =
                this.update(cx, |m, cx| finish(m, Some(format!("Removal is still running. Status is saved in worktree job {id}.")), cx));
        })
        .detach();
    }

    pub(super) fn worktree_busy(&mut self, busy: bool, error: Option<String>, cx: &mut Context<Self>) {
        if let Some(e) = &mut self.worktree_edit {
            e.busy = busy;
            if error.is_some() {
                e.error = error;
                e.notice = None;
            } else if busy {
                e.error = None;
            }
        }
        cx.notify();
    }
}
