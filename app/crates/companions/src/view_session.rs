//! Restores presentation only. Agents continue in herdr-core; no launch, send,
//! approval, quest acceptance or deletion is replayed from this file.
use crate::{Content, FloatingWin, Main, Tab, panels::PanelKind};
use companion_hub::world::{Member, WindowBox, clamp_window};
use companion_state::workspace_view::{self as model, Rect, SavedContent, SavedSession, SavedTab, SavedWindow, WorkspaceView, Writer};
use gpui::{App, Context, Window};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::Duration,
};

pub struct ViewSession {
    pub(crate) restoring: bool,
    enabled: bool,
    pending: Option<WorkspaceView>,
    queued: Option<WorkspaceView>,
    revision: u64,
    writer: Arc<Mutex<Writer>>,
    error: Option<String>,
    native_size: [f64; 2],
}
struct Save {
    revision: u64,
    state: WorkspaceView,
    writer: Arc<Mutex<Writer>>,
}
impl Save {
    fn write(self) -> Result<(), String> {
        self.writer.lock().map_err(|e| e.to_string())?.save(self.revision, &self.state).map_err(|e| e.to_string())
    }
}
pub fn enabled() -> bool {
    !crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) || crate::RESTORE_VIEW_TEST.load(std::sync::atomic::Ordering::Relaxed)
}
impl ViewSession {
    pub fn new(home: PathBuf) -> Self {
        let enabled = enabled();
        let (pending, error) = if enabled {
            match model::read(&home) {
                Ok(v) => (v, None),
                Err(e) => (None, Some(e)),
            }
        } else {
            (None, None)
        };
        Self {
            restoring: false,
            enabled: enabled && error.is_none(),
            queued: pending.clone(),
            pending,
            revision: 0,
            writer: Arc::new(Mutex::new(Writer::new(home))),
            error,
            native_size: [1180., 860.],
        }
    }
}

impl Main {
    pub(crate) fn start_view_session(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(error) = &self.view_session.error {
            self.toasts.push(("Could not restore the view".into(), format!("{error}. The saved file was left intact.")));
        }
        if !self.view_session.enabled {
            return;
        }
        self.view_session.native_size = [f64::from(window.viewport_size().width), f64::from(window.viewport_size().height)];
        // Two checkpoints per second, off the animation path. Only changed
        // snapshots are written, serially and away from the UI thread.
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let Ok(job) = this.update_in(cx, |m, window, cx| {
                    m.restore_view(window, cx);
                    m.view_session.native_size = [f64::from(window.viewport_size().width), f64::from(window.viewport_size().height)];
                    m.queue_view_save(false, cx)
                }) else {
                    break;
                };
                if let Some(job) = job {
                    let result = cx.background_executor().spawn(async move { job.write() }).await;
                    let _ = this.update(cx, |m, cx| {
                        if let Err(error) = result {
                            m.view_session.queued = None;
                            if m.view_session.error.as_ref() != Some(&error) {
                                m.view_session.error = Some(error.clone());
                                m.toasts.push(("Could not save the view".into(), error));
                                cx.notify();
                            }
                        }
                    });
                }
            }
        })
        .detach();
        // A graceful quit saves the very last click/draft, even between ticks.
        // Revision ordering prevents an older background write winning a race.
        cx.on_app_quit(|m, cx| {
            let job = m.queue_view_save(true, cx);
            cx.background_executor().spawn(async move {
                if let Some(job) = job
                    && let Err(e) = job.write()
                {
                    eprintln!("view save: {e}");
                }
            })
        })
        .detach();
        cx.on_release(|m, cx| {
            if let Some(job) = m.queue_view_save(true, cx)
                && let Err(e) = job.write()
            {
                eprintln!("view save: {e}");
            }
        })
        .detach();
    }
    fn saved_chat(&self, member: &Member, view: &gpui::Entity<crate::chat::ChatView>, cx: &App) -> SavedSession {
        // Keep the identity that owns this draft, even if the terminal address
        // has since been reused by another session.
        view.read(cx).saved_session(&member.spawn, cx)
    }
    fn capture_view(&self, cx: &App) -> WorkspaceView {
        let mut active_tab = 0;
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .map(|(i, t)| {
                if i == self.active_tab {
                    active_tab = i;
                }
                match t {
                    Tab::Hub => SavedTab::Hub,
                    Tab::Terminal { address, created_ms, .. } => SavedTab::Terminal { address: address.clone(), created_ms: *created_ms },
                    Tab::Archive { .. } => SavedTab::Archive,
                    Tab::Panel { kind } => SavedTab::Panel { panel: kind.id().to_string() },
                    Tab::Chat { member, view, terminal } => {
                        SavedTab::Chat { session: self.saved_chat(member, view, cx), terminal: *terminal }
                    }
                }
            })
            .collect();
        let mut wins: Vec<_> = self.wins.iter().collect();
        wins.sort_by_key(|w| w.z);
        let windows = wins
            .into_iter()
            .filter_map(|w| {
                let content = match &w.content {
                    Content::Chat { member, view } => SavedContent::Chat { session: self.saved_chat(member, view, cx) },
                    Content::Panel(k) if *k != PanelKind::Inn => SavedContent::Panel { id: k.id().into() },
                    Content::Quest(id) => SavedContent::Quest { id: id.clone() },
                    // Confirmation dialogs and an in-progress handoff are actions,
                    // not durable navigation destinations.
                    _ => return None,
                };
                Some(SavedWindow { content, bounds: Rect { x: w.bx.x, y: w.bx.y, w: w.bx.w, h: w.bx.h }, folded: w.folded })
            })
            .collect();
        let mut party_collapsed: Vec<_> = self.party_collapsed.iter().cloned().collect();
        party_collapsed.sort();
        WorkspaceView {
            windows,
            tabs,
            active_tab,
            pinned_tabs: self.pinned_tabs,
            camera: self.hub.read(cx).saved_camera(),
            native_size: self.view_session.native_size,
            party_collapsed,
            ..WorkspaceView::default()
        }
    }
    fn queue_view_save(&mut self, force: bool, cx: &App) -> Option<Save> {
        if !self.view_session.enabled || self.view_session.pending.is_some() {
            return None;
        }
        let mut state = self.capture_view(cx);
        state.normalize().ok()?;
        if !force && self.view_session.queued.as_ref() == Some(&state) {
            return None;
        }
        self.view_session.revision += 1;
        self.view_session.queued = Some(state.clone());
        Some(Save { revision: self.view_session.revision, state, writer: self.view_session.writer.clone() })
    }
    fn restore_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.view_session.pending.is_none() || self.core.read(cx).down.is_some() {
            return;
        }
        // Connected means a complete core snapshot, not a partial list of
        // terminals arriving one by one. Refresh once before resolving IDs.
        self.hub.update(cx, |h, cx| h.refresh_members(cx));
        let members = self.hub.read(cx).members().to_vec();
        let saved = self.view_session.pending.take().expect("pending view");
        let untouched = self.tabs.len() == 1 && self.wins.is_empty() && self.palette.is_none();
        let original_active = self.active_tab;
        let original_focus = window.focused(cx);
        let mut original_windows: Vec<_> = self.wins.iter().map(|w| (w.z, w.key.clone())).collect();
        original_windows.sort();
        self.view_session.restoring = true;
        let active = saved.tabs.get(saved.active_tab).cloned().unwrap_or(SavedTab::Hub);
        let find = |s: &SavedSession| members.iter().find(|m| s.matches(&m.terminal, &m.spawn)).cloned();
        let mut missing = 0;
        for (at, tab) in saved.tabs.iter().enumerate() {
            let before = self.tabs.len();
            match tab {
                SavedTab::Chat { session, terminal } => {
                    let Some(member) = find(session) else {
                        missing += 1;
                        continue;
                    };
                    if self.chat(&member.terminal).is_some() {
                        continue;
                    }
                    let view = self.make_chat(&member, window, cx);
                    view.update(cx, |v, cx| v.restore_session(session, window, cx));
                    self.tabs.push(Tab::Chat { member, view, terminal: *terminal });
                }
                SavedTab::Terminal { address, created_ms } => {
                    let terminal = self.core.read(cx).table.get(address).filter(|t| t.created_ms == *created_ms).cloned();
                    if let Some(terminal) = terminal {
                        self.open_shell_tab(terminal, window, cx);
                    } else {
                        missing += 1;
                    }
                }
                SavedTab::Archive if !self.tabs.iter().any(|t| matches!(t, Tab::Archive { .. })) => self.open_archive(window, cx),
                SavedTab::Panel { panel } => {
                    // Put back as it was, and nothing more: no window the user has opened since is taken away,
                    // and the tab does not come to the front by itself.
                    if let Some(kind) = crate::PanelKind::parse(panel).filter(|k| k.tabbable() && !self.panel_open(*k)) {
                        self.tabs.push(Tab::Panel { kind });
                    }
                }
                _ => {}
            }
            // A tab that was pinned is pinned again, behind the pinned ones already back.
            if (1..=saved.pinned_tabs).contains(&at) && self.tabs.len() > before {
                self.pin_tab(self.tabs.len() - 1, cx);
            }
        }
        // Saved order is back-to-front. Applying sizes does not activate a
        // session or repeat an action that was in a dialog at shutdown.
        for win in &saved.windows {
            let key = match &win.content {
                SavedContent::Chat { session } => {
                    let Some(member) = find(session) else {
                        missing += 1;
                        continue;
                    };
                    if self.chat(&member.terminal).is_some() {
                        continue;
                    }
                    let view = self.make_chat(&member, window, cx);
                    view.update(cx, |v, cx| v.restore_session(session, window, cx));
                    self.z += 1;
                    let key = format!("chat-{}", member.key());
                    self.wins.push(FloatingWin {
                        key: key.clone(),
                        content: Content::Chat { member, view },
                        bx: WindowBox { x: 0., y: 0., w: 620., h: 520. },
                        folded: false,
                        z: self.z,
                    });
                    key
                }
                SavedContent::Panel { id } => {
                    let Some(kind) = PanelKind::parse(id).filter(|k| *k != PanelKind::Inn) else {
                        continue;
                    };
                    if self.panel_open(kind) {
                        continue;
                    }
                    self.toggle_panel(kind, cx);
                    format!("panel-{id}")
                }
                SavedContent::Quest { id } => {
                    if self.wins.iter().any(|w| w.key == format!("quest-{id}")) {
                        continue;
                    }
                    self.open_quest(id, window, cx);
                    format!("quest-{id}")
                }
                SavedContent::Unknown => continue,
            };
            if let Some(w) = self.wins.iter_mut().find(|w| w.key == key) {
                let b = win.bounds;
                // The box kept is the box the user gave the window, clamped to the page alone: the
                // dock comes and goes, and `Main::window` makes room for it when drawing.
                w.bx = clamp_window(
                    WindowBox { x: b.x, y: b.y, w: b.w, h: b.h },
                    self.viewport.0,
                    self.viewport.1,
                    win.folded.then_some(f64::from(crate::TITLE_H)),
                );
                w.folded = win.folded;
            }
        }
        self.party_collapsed.extend(saved.party_collapsed);
        self.view_session.restoring = false;
        if untouched {
            if let Some(camera) = saved.camera {
                self.hub.update(cx, |h, cx| h.restore_camera(camera, cx));
            }
            let active_tab = match active {
                SavedTab::Chat { session, .. } => self.tab_of(&session.terminal).unwrap_or(0),
                SavedTab::Terminal { address, .. } => {
                    self.tabs.iter().position(|t| matches!(t, Tab::Terminal { address: a, .. } if a == &address)).unwrap_or(0)
                }
                SavedTab::Archive => self.tabs.iter().position(|t| matches!(t, Tab::Archive { .. })).unwrap_or(0),
                SavedTab::Panel { panel } => crate::PanelKind::parse(&panel).and_then(|kind| self.panel_tab(kind)).unwrap_or(0),
                _ => 0,
            };
            self.activate_tab(active_tab, window, cx);
            // Only the frontmost visible surface receives keyboard focus.
            // Hidden restored panels must not steal typing from a chat tab.
            if active_tab == 0
                && let Some(w) = self.wins.iter().filter(|w| !w.folded).max_by_key(|w| w.z)
            {
                match &w.content {
                    Content::Chat { view, .. } => view.update(cx, |v, cx| v.focus_input(window, cx)),
                    Content::Panel(k) => {
                        if let Some(page) = k.menu() {
                            self.menus[&page].update(cx, |v, cx| v.open(cx));
                        } else if *k == PanelKind::Quests {
                            self.journal.update(cx, |v, cx| v.open(cx));
                        } else if *k == PanelKind::Leaderboard {
                            self.hall.update(cx, |v, cx| v.open(cx));
                        }
                    }
                    Content::Quest(id) => {
                        if let Some((focus, _)) = self.quest_focus.get(id) {
                            window.focus(focus, cx);
                        }
                    }
                    _ => {}
                }
            }
        } else {
            self.active_tab = original_active;
            // If the connection was slow and the user already opened a view,
            // restore the old windows behind it, in their saved order.
            for (_, key) in original_windows {
                self.raise(&key);
            }
            if let Some(focus) = original_focus {
                window.focus(&focus, cx);
            }
        }
        self.sync_chat_vitals(cx);
        if missing > 0 {
            self.toasts.push((
                "View restored".into(),
                format!(
                    "{missing} saved waifu session{} ended and {} left closed.",
                    if missing == 1 { " has" } else { "s have" },
                    if missing == 1 { "was" } else { "were" }
                ),
            ));
        }
        cx.notify();
    }
}
