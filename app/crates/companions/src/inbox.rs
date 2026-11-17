//! Notices companions send the user (`waifu notify`, src/inbox.ts): read every couple of seconds, each new
//! or updated one shown as a toast, all of them kept under "Needs you" until dismissed. "Locate" opens the
//! sender's chat (centring the Hub on it) and marks the notice read; a sender no longer running is opened
//! in the Archive instead.

use crate::ui::hex;
use crate::{GOLD, Main, PANEL, open_link};
use companion_state::inbox::{Notice, Which};
use gpui::prelude::*;
use gpui::{Context, SharedString, Window, div, px};
use gpui_component::WindowExt;
use gpui_component::notification::Notification;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// The inbox is re-read this often (a notice is a few seconds from the toast at most).
const POLL: Duration = Duration::from_secs(2);

/// Toasts of notices, one per notice id (an updated notice replaces its toast).
struct NoticeToast;

#[derive(Default)]
pub(crate) struct Inbox {
    /// Not dismissed, newest first.
    pub notices: Rc<Vec<Notice>>,
    /// For each notice that asks for a decision (by its id): what is to be decided, as markdown
    /// read from the submission itself, or why it cannot be shown.
    pub reviews: Rc<HashMap<String, Result<String, String>>>,
    at: Option<Instant>,
    loading: bool,
    pub error: Option<String>,
    /// Each notice's last toasted version (`updated`); seeded silently by the first read, so notices from
    /// before the app started are listed, not toasted.
    toasted: Option<HashMap<String, u64>>,
    /// New or updated notices to toast in the next frame.
    pending: Vec<Notice>,
    /// Notices gone from the list (dismissed here, from a shell, or answered in their chat): their toasts go too.
    gone: Vec<String>,
}

impl Inbox {
    pub fn unread(&self) -> usize {
        self.notices.iter().filter(|n| n.unread()).count()
    }
    /// Sessions with an unread notice: their sprites carry a letter.
    pub fn unread_sessions(&self) -> std::collections::HashSet<String> {
        self.notices.iter().filter(|n| n.unread()).map(Notice::session).collect()
    }
}

impl Main {
    /// Reads the inbox in the background (called while drawing; at most every `POLL` unless forced).
    pub(crate) fn refresh_inbox(&mut self, force: bool, cx: &mut Context<Self>) {
        if self.inbox.loading || (!force && self.inbox.at.is_some_and(|t| t.elapsed() < POLL)) {
            return;
        }
        self.inbox.at = Some(Instant::now());
        self.inbox.loading = true;
        let (state, home) = (self.state.clone(), self.app_home.clone());
        let task = cx.background_executor().spawn(async move {
            let mut notices = state.read_inbox()?;
            let (reviews, decided) = companion_state::reviews::describe_all(&home, &notices);
            // Decided elsewhere (the user's shell, the Memories panel): the request is over.
            for key in &decided {
                let _ = state.mark_notices(&Which::Key(key.clone()), "dismissed");
            }
            notices.retain(|n| !decided.contains(&n.key));
            Ok::<_, String>((notices, reviews))
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |m, cx| {
                m.inbox.loading = false;
                let notices = match result {
                    Ok((notices, reviews)) => {
                        if m.inbox.error.take().is_some() {
                            cx.notify();
                        }
                        if *m.inbox.reviews != reviews {
                            m.inbox.reviews = Rc::new(reviews);
                            cx.notify();
                        }
                        notices
                    }
                    Err(error) => {
                        if m.inbox.error.as_ref() != Some(&error) {
                            m.inbox.error = Some(error);
                            cx.notify();
                        }
                        return;
                    }
                };
                let first = m.inbox.toasted.is_none();
                let toasted = m.inbox.toasted.get_or_insert_with(HashMap::new);
                for n in &notices {
                    if toasted.get(&n.id) != Some(&n.updated) {
                        toasted.insert(n.id.clone(), n.updated);
                        if !first && n.unread() {
                            m.inbox.pending.push(n.clone());
                        }
                    }
                }
                let gone: Vec<String> =
                    m.inbox.notices.iter().filter(|old| !notices.iter().any(|n| n.id == old.id)).map(|n| n.id.clone()).collect();
                m.inbox.gone.extend(gone);
                if *m.inbox.notices != notices {
                    m.inbox.notices = Rc::new(notices);
                    cx.notify();
                } else if !m.inbox.pending.is_empty() || !m.inbox.gone.is_empty() {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Marks notices read or dismissed, then reads the inbox again.
    pub(crate) fn mark_notices(&mut self, which: Which, state: &'static str, cx: &mut Context<Self>) {
        // Shown at once; the file follows.
        if let Which::Id(id) = &which {
            let mut list = (*self.inbox.notices).clone();
            if state == "dismissed" && !list.iter().any(|n| &n.id == id && n.review().is_some()) {
                list.retain(|n| &n.id != id);
                self.inbox.gone.push(id.clone());
            } else if let Some(n) = list.iter_mut().find(|n| &n.id == id) {
                n.state = state.into();
            }
            self.inbox.notices = Rc::new(list);
        } else if let Which::Seen(seen) = &which {
            let cleared = |n: &Notice| n.review().is_none() && seen.iter().any(|(id, updated)| id == &n.id && n.updated <= *updated);
            let (gone, kept): (Vec<_>, Vec<_>) = self.inbox.notices.iter().cloned().partition(cleared);
            self.inbox.gone.extend(gone.into_iter().map(|n| n.id));
            self.inbox.notices = Rc::new(kept);
        } else if let Which::Key(key) = &which {
            let mut list = (*self.inbox.notices).clone();
            self.inbox.gone.extend(list.iter().filter(|n| &n.key == key).map(|n| n.id.clone()));
            list.retain(|n| &n.key != key);
            self.inbox.notices = Rc::new(list);
        } else if matches!(which, Which::All) && state == "dismissed" {
            // Reviews stay: they go when they are decided.
            let (kept, gone): (Vec<_>, Vec<_>) = self.inbox.notices.iter().cloned().partition(|n| n.review().is_some());
            self.inbox.gone.extend(gone.into_iter().map(|n| n.id));
            self.inbox.notices = Rc::new(kept);
        }
        cx.notify();
        let st = self.state.clone();
        let task = cx.background_executor().spawn(async move { st.mark_notices(&which, state) });
        cx.spawn(async move |this, cx| {
            if let Err(e) = task.await {
                let _ = this.update(cx, |m, _| m.toasts.push(("Notice".into(), e)));
            }
            let _ = this.update(cx, |m, cx| m.refresh_inbox(true, cx));
        })
        .detach();
    }

    /// "Locate" on a notice: the sender's chat, the Hub centred on it (the Archive for a sender gone).
    pub(crate) fn open_notice(&mut self, notice: &Notice, window: &mut Window, cx: &mut Context<Self>) {
        self.mark_notices(Which::Id(notice.id.clone()), "read", cx);
        let live = self.hub.read(cx).member_by_terminal(&notice.terminal).filter(|m| m.spawn == notice.spawn).cloned();
        match live {
            Some(member) => {
                if self.tab_of(&notice.terminal).is_none() {
                    self.jump_to_member(&notice.terminal, window, cx);
                }
                self.open_member(member, window, cx);
            }
            None => {
                self.open_archive(window, cx);
                let shown = self.archive_view().is_some_and(|v| v.update(cx, |v, cx| v.show_spawn(notice.spawn.clone(), cx)));
                if !shown {
                    self.toasts.push((
                        "Locate".into(),
                        format!("{} is no longer running, and the Archive has no log of it.", self.notice_sender(notice)),
                    ));
                }
            }
        }
        cx.notify();
    }

    fn notice_sender(&self, n: &Notice) -> String {
        self.roster.characters.get(&n.character).map_or(n.character.clone(), |c| c.name.clone())
    }

    /// Toasts for the notices that arrived since the last frame.
    pub(crate) fn push_notice_toasts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for id in std::mem::take(&mut self.inbox.gone) {
            window.remove_notification1::<NoticeToast>(SharedString::from(id), cx);
        }
        for n in std::mem::take(&mut self.inbox.pending) {
            let main = cx.entity().downgrade();
            let title = format!("{} · {}", self.notice_sender(&n), n.kind_label());
            let needs_you = n.needs_attention();
            let note = Notification::new()
                .id1::<NoticeToast>(SharedString::from(n.id.clone()))
                .title(title)
                .message(n.title.clone())
                // What needs the user stays until handled; the rest is in the list anyway.
                .autohide(!needs_you)
                .content(move |_, _, cx| {
                    let (open, dismiss, link) = (n.clone(), n.clone(), n.url.clone());
                    let (m1, m2) = (main.clone(), main.clone());
                    if n.review().is_some() {
                        // A review is decided in the Dispatch Hall; it cannot be cleared from here.
                        let read = n.id.clone();
                        return div()
                            .pt(px(8.))
                            .flex()
                            .gap(px(crate::tokens::space::S))
                            .child(toast_button("notice-toast-review", "Review", true).on_click(cx.listener(move |note, _, window, cx| {
                                note.dismiss(window, cx);
                                let _ = m1.update(cx, |m, cx| {
                                    m.mark_notices(Which::Id(read.clone()), "read", cx);
                                    if !m
                                        .wins
                                        .iter()
                                        .any(|w| matches!(&w.content, crate::Content::Panel(crate::panels::PanelKind::NeedsYou)))
                                    {
                                        m.toggle_panel(crate::panels::PanelKind::NeedsYou, cx);
                                    }
                                });
                            })))
                            .child(
                                toast_button("notice-toast-later", "Later", false)
                                    .on_click(cx.listener(|note, _, window, cx| note.dismiss(window, cx))),
                            )
                            .into_any_element();
                    }
                    let mut row = div().pt(px(8.)).flex().gap(px(crate::tokens::space::S)).child(
                        toast_button("notice-toast-jump", "Locate", true).on_click(cx.listener(move |note, _, window, cx| {
                            note.dismiss(window, cx);
                            let _ = m1.update(cx, |m, cx| m.open_notice(&open, window, cx));
                        })),
                    );
                    if !link.is_empty() {
                        row =
                            row.child(toast_button("notice-toast-link", "Open link", false).on_click(move |_, _, cx| open_link(&link, cx)));
                    }
                    row.child(toast_button("notice-toast-dismiss", "Clear", false).on_click(cx.listener(move |note, _, window, cx| {
                        note.dismiss(window, cx);
                        let _ = m2.update(cx, |m, cx| m.mark_notices(Which::Id(dismiss.id.clone()), "dismissed", cx));
                    })))
                    .into_any_element()
                });
            window.push_notification(note, cx);
        }
    }
}

fn toast_button(id: &'static str, label: &'static str, primary: bool) -> gpui::Stateful<gpui::Div> {
    div()
        .id(id)
        .px(px(10.))
        .py(px(4.))
        .text_size(px(crate::tokens::text::BODY))
        .border_1()
        .border_color(hex(if primary { GOLD } else { 0x63583d }))
        .bg(hex(if primary { GOLD } else { PANEL }))
        .text_color(hex(if primary { 0x171b1b } else { GOLD }))
        .cursor_pointer()
        .child(label)
}
