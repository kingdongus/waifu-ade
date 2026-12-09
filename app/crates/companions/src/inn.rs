//! A deliberate restart, with the exact conversation or a handoff the user can inspect.
use crate::{
    Content, DIM, GOLD, Main, TEXT, helpers,
    panels::{PanelKind, button, primary_button, text_box},
    ui::hex,
};
use companion_hub::world::Member;
use gpui::{Context, Entity, Window, div, prelude::*, px};
use gpui_component::input::TextareaState;
use serde_json::Value;
use std::path::PathBuf;

pub struct Rested(pub Member, pub Value);
pub struct InnView {
    pub member: Member,
    repo: PathBuf,
    home: PathBuf,
    preview: Option<Value>,
    agent: String,
    resume: bool,
    busy: bool,
    loading: bool,
    error: Option<String>,
    brief: Entity<TextareaState>,
    set_brief: Option<String>,
    /// The arrow keys' map of the inn's buttons, by where they are drawn.
    nav: crate::keynav::KeyNav,
    /// Just opened: the keyboard goes to Rest once the preview is read and the button is there.
    entering: crate::keynav::Entering,
}
impl gpui::EventEmitter<Rested> for InnView {}

impl InnView {
    fn new(member: Member, repo: PathBuf, home: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut view = Self {
            agent: member.agent.clone(),
            member,
            repo,
            home,
            preview: None,
            resume: true,
            busy: false,
            loading: false,
            error: None,
            brief: cx.new(|cx| TextareaState::new(window, cx).auto_grow(6, 18).placeholder("What should the waifu continue with?")),
            set_brief: None,
            nav: Default::default(),
            entering: {
                let mut e = crate::keynav::Entering::default();
                e.start();
                e
            },
        };
        view.refresh(cx);
        view
    }
    fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        self.loading = true;
        self.error = None;
        let (repo, home, m) = (self.repo.clone(), self.home.clone(), self.member.clone());
        let task =
            cx.background_executor().spawn(async move { helpers::run_cli(&repo, &home, "rest", &["preview".into(), m.terminal, m.spawn]) });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                v.loading = false;
                match result {
                    Ok(p) => {
                        if v.preview.is_none() {
                            v.resume = p["session"].as_str().is_some();
                        }
                        v.set_brief = p["brief"].as_str().map(str::to_string);
                        v.preview = Some(p);
                    }
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }
    fn rest(&mut self, cx: &mut Context<Self>) {
        if self.busy || self.loading {
            return;
        }
        let Some(p) = &self.preview else { return };
        if p["ready"] != true {
            return;
        }
        self.busy = true;
        self.error = None;
        let (repo, home, m, agent, resume, token, brief) = (
            self.repo.clone(),
            self.home.clone(),
            self.member.clone(),
            self.agent.clone(),
            self.resume,
            p["token"].as_str().unwrap_or_default().to_string(),
            self.brief.read(cx).value().to_string(),
        );
        let task = cx.background_executor().spawn(async move {
            let path = home.join(format!("rest-brief-{}-{}.txt", m.spawn, std::process::id()));
            let mut args = vec![
                "apply".into(),
                m.terminal,
                m.spawn,
                "--agent".into(),
                agent,
                "--mode".into(),
                if resume { "resume".into() } else { "handoff".into() },
                "--token".into(),
                token,
            ];
            if !resume {
                use std::io::Write;
                let mut options = std::fs::OpenOptions::new();
                options.write(true).create(true).truncate(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.mode(0o600);
                }
                options.open(&path).and_then(|mut f| f.write_all(brief.as_bytes())).map_err(|e| e.to_string())?;
                args.extend(["--brief-file".into(), path.to_string_lossy().into_owned()]);
            }
            let result = helpers::run_cli(&repo, &home, "rest", &args);
            let _ = std::fs::remove_file(path);
            result
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                match result {
                    Ok(result) => cx.emit(Rested(v.member.clone(), result)),
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl InnView {
    /// A button of the inn, in the arrow keys' map.
    fn spot(&self, id: &str, el: gpui::Stateful<gpui::Div>, cx: &gpui::App) -> gpui::Stateful<gpui::Div> {
        self.nav.attach(crate::keynav::FREE, id, el, cx)
    }
}

impl Render for InnView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(s) = self.set_brief.take() {
            self.brief.update(cx, |v, cx| v.set_value(s, window, cx));
        }
        self.nav.begin(&[crate::keynav::FREE]);
        if self.entering.wants(window, cx) {
            self.nav.want(&["inn-rest"]);
        }
        let same = self.agent == self.member.agent;
        let can_resume = same && self.preview.as_ref().is_some_and(|p| p["session"].as_str().is_some());
        if !can_resume {
            self.resume = false;
        }
        let mut el = div()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .text_color(hex(TEXT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(crate::tokens::space::M))
                    .child(crate::ui::portrait(&self.repo, &self.member.character, "idle", 64., true))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(crate::tokens::space::S))
                            .child(div().text_size(px(crate::tokens::text::PANEL)).text_color(hex(GOLD)).child("☾ Rest at the inn"))
                            .child("Refresh the waifu. Keep this worktree."),
                    ),
            )
            .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(self.member.worktree.clone()));
        if self.loading {
            el = el.child("Loading the conversation…");
        }
        if self.busy {
            el = el.child("Resting… restoring the waifu's conversation and quest assignments.");
        }
        if let Some(p) = &self.preview {
            el = el.child("Harness").child(div().flex().flex_wrap().gap(px(crate::tokens::space::S)).children(
                [("claude", "Claude"), ("codex", "Codex"), ("opencode", "OpenCode")].into_iter().map(|(id, name)| {
                    self.spot(
                        &format!("inn-agent-{id}"),
                        button(format!("inn-agent-{id}"), format!("{} {name}", if self.agent == id { "●" } else { "○" })),
                        cx,
                    )
                    .on_click(cx.listener(move |v, _, _, cx| {
                        if !v.busy {
                            v.agent = id.into();
                            v.resume = v.agent == v.member.agent && v.preview.as_ref().is_some_and(|p| p["session"].is_string());
                            cx.notify();
                        }
                    }))
                }),
            ));
            if can_resume {
                el = el.child(div().flex().flex_wrap().gap(px(crate::tokens::space::S)).children(
                    [(true, "Resume conversation"), (false, "Fresh start with handoff")].into_iter().map(|(resume, label)| {
                        self.spot(
                            &format!("inn-mode-{resume}"),
                            button(format!("inn-mode-{resume}"), format!("{} {label}", if self.resume == resume { "●" } else { "○" })),
                            cx,
                        )
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if !v.busy {
                                v.resume = resume;
                                cx.notify();
                            }
                        }))
                    }),
                ));
            }
            if self.resume {
                el = el.child("Keeps the exact conversation and refreshes hooks, persona, and project Key Items.").child(
                    div()
                        .text_size(px(crate::tokens::text::BODY))
                        .text_color(hex(DIM))
                        .child(format!("Conversation: {}", p["session"].as_str().unwrap_or_default())),
                );
            } else {
                el = el.child(if same { "Fresh conversation · review the handoff below." } else { "Changing harness starts a fresh conversation. Review what it receives below." })
                    .child(text_box(&self.brief,false))
                    .child(div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child("Recent excerpts are a starting point. Add the plan, decisions, and next step. Original history remains in the chat and archive."));
            }
            if let Some(n) = p["quests"].as_u64().filter(|n| *n > 0) {
                el = el.child(format!("{n} active quest assignment{} this waifu.", if n == 1 { " follows" } else { "s follow" }));
            }
            let ready = p["ready"] == true && !self.busy && !self.loading;
            if p["ready"] != true {
                el = el.child(div().text_color(hex(GOLD)).child(p["reason"].as_str().unwrap_or_default().to_string()));
            }
            el = el.child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(crate::tokens::space::S))
                    .child(
                        self.spot(
                            "inn-rest",
                            primary_button(
                                "inn-rest".into(),
                                if self.busy {
                                    "Resting…".into()
                                } else if self.resume {
                                    "Rest & resume".into()
                                } else {
                                    "Rest & hand off".into()
                                },
                            ),
                            cx,
                        )
                        .opacity(if ready { 1. } else { 0.45 })
                        .on_click(cx.listener(move |v, _, _, cx| {
                            if ready {
                                v.rest(cx);
                            }
                        })),
                    )
                    .child(
                        self.spot("inn-refresh", button("inn-refresh".into(), "Rebuild handoff (replaces edits)".into()), cx)
                            .on_click(cx.listener(|v, _, _, cx| v.refresh(cx))),
                    ),
            );
        }
        if self.preview.is_none() && !self.loading {
            el = el.child(
                self.spot("inn-retry", button("inn-retry".into(), "Retry".into()), cx).on_click(cx.listener(|v, _, _, cx| v.refresh(cx))),
            );
        }
        let ended = self.nav.end(window, cx);
        if ended.found {
            self.entering.stop();
        }
        el.children(self.error.clone().map(|s| div().text_color(hex(crate::tokens::ERROR)).child(s))).on_key_down(cx.listener(
            |v, ev: &gpui::KeyDownEvent, window, cx| {
                if !ev.keystroke.modifiers.modified() && v.nav.arrow(&ev.keystroke.key, window, cx, &[]).is_some() {
                    cx.stop_propagation();
                    cx.notify();
                }
            },
        ))
    }
}

impl Main {
    /// A waifu rested (at the Inn, or picked on the Hub): its chats, tabs and Ubermode follow it to the new
    /// session. Returns it as it is now.
    pub(crate) fn rested(
        &mut self,
        old: &Member,
        result: &serde_json::Value,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Member> {
        let terminal = result["terminal"].as_str()?;
        let mut member = old.clone();
        member.terminal = terminal.into();
        member.spawn = result["spawn"].as_str().unwrap_or_default().into();
        member.agent = result["agent"].as_str().unwrap_or_default().into();
        member.state = Some("idle".into());
        if let Err(error) = companion_state::routines::update(&self.app_home, |routines| {
            for routine in
                routines.iter_mut().filter(|routine| !routine.spawn_new && routine.terminal == old.terminal && routine.spawn == old.spawn)
            {
                routine.terminal = member.terminal.clone();
                routine.spawn = member.spawn.clone();
            }
        }) {
            self.sticky_toasts.push(("Routine target could not follow Rest".into(), error));
        }
        if let Some(view) = self.chat(&old.terminal) {
            view.update(cx, |v, cx| v.rebind_terminal(terminal, cx));
        }
        for w in &mut self.wins {
            if let Content::Chat { member: m, .. } = &mut w.content
                && m.terminal == old.terminal
            {
                *m = member.clone();
                w.key = format!("chat-{}", m.key());
            }
        }
        for t in &mut self.tabs {
            if let crate::tabs::Tab::Chat { member: m, .. } = t
                && m.terminal == old.terminal
            {
                *m = member.clone();
            }
        }
        if self.settings.uber.remove(&old.key()) {
            self.settings.uber.insert(member.key());
            self.apply_settings(cx);
        }
        Some(member)
    }

    pub(crate) fn open_inn(&mut self, member: Member, window: &mut Window, cx: &mut Context<Self>) {
        if self.inn.as_ref().is_some_and(|v| v.read(cx).busy) {
            self.active_tab = 0;
            if !self.panel_open(PanelKind::Inn) {
                self.toggle_panel(PanelKind::Inn, cx);
            }
            self.raise("panel-inn");
            return;
        }
        let view = cx.new(|cx| InnView::new(member, self.repo.clone(), self.app_home.clone(), window, cx));
        cx.subscribe_in(&view, window, |this, _, Rested(old, result), window, cx| {
            let Some(member) = this.rested(old, result, window, cx) else { return };
            if this.panel_open(PanelKind::Inn) {
                this.toggle_panel(PanelKind::Inn, cx);
            }
            this.toasts.push(("Rested at the inn".into(), "Waifu restored in the same worktree.".into()));
            this.open_member(member, window, cx);
            this.refresh_observe(true, cx);
        })
        .detach();
        self.inn = Some(view);
        self.active_tab = 0;
        if !self.panel_open(PanelKind::Inn) {
            self.toggle_panel(PanelKind::Inn, cx);
        }
        self.raise("panel-inn");
        cx.notify();
    }
}
