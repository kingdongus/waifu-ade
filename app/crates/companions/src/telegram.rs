//! Independent, opt-in bridges for Telegram and Signal. Only the UI thread touches sessions. The
//! worker owns the bot, cursor and Keychain and asks for a fresh view before each delivery.
mod api;
#[cfg(feature = "selftest")]
mod fixture;
mod signal;
mod worker;

use crate::Main;
use companion_hub::world::{Member, basename};
use companion_state::telegram::{Action, Channel, Filters, Reply, Response, Signal, Snapshot, Status, Target};
use futures::{StreamExt, channel::mpsc as events};
use gpui::{Context, Window};
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
    mpsc,
};

/// An edit in Workshop invalidates outstanding work, including a long poll already in progress.
#[derive(Clone, Default)]
struct Epoch {
    current: Arc<AtomicU64>,
    version: u64,
}

impl Epoch {
    fn cancelled(&self) -> bool {
        self.current.load(Ordering::Acquire) != self.version
    }
}

#[derive(Default)]
pub(crate) struct Bridge {
    pub(crate) status: Status,
    pub(crate) mailbox: crate::chat::telegram::Mailbox,
    epoch: Epoch,
    commands: Option<mpsc::Sender<(u64, Action)>>,
}

enum Event {
    Status(Status, bool),
    Snapshot(mpsc::SyncSender<(Snapshot, Vec<Response>)>),
    Reply(Reply, mpsc::SyncSender<Response>),
}

impl Main {
    fn bridge(&self, channel: Channel) -> &Bridge {
        match channel {
            Channel::Telegram => &self.telegram,
            Channel::Signal => &self.signal,
        }
    }

    fn bridge_mut(&mut self, channel: Channel) -> &mut Bridge {
        match channel {
            Channel::Telegram => &mut self.telegram,
            Channel::Signal => &mut self.signal,
        }
    }

    pub(crate) fn mobile_action(&mut self, channel: Channel, action: Action, cx: &mut Context<Self>) {
        let bridge = self.bridge_mut(channel);
        if bridge.status.busy && !matches!(action, Action::Filter(_) | Action::Enable(_) | Action::Disconnect) {
            return;
        }
        // Revoke immediately, even while the worker is finishing a request.
        let mut interim = bridge.status.clone();
        match &action {
            Action::Enable(false) | Action::Disconnect => interim.enabled = false,
            Action::Filter(f) => interim.filters.projects.retain(|p, _| f.projects.contains_key(p)),
            _ => {}
        }
        if bridge.mailbox.ready() || !interim.enabled {
            bridge.mailbox.apply(&interim);
        }
        // Keep successive toggles cumulative while a poll finishes. The worker's
        // status reconciles these controls with the persisted settings.
        match &action {
            Action::Filter(f) => bridge.status.filters = f.clone(),
            Action::Enable(enabled) => bridge.status.enabled = *enabled,
            _ => {}
        }
        bridge.epoch.version = bridge.epoch.current.fetch_add(1, Ordering::AcqRel) + 1;
        bridge.status.busy = bridge.commands.as_ref().is_some_and(|tx| tx.send((bridge.epoch.version, action)).is_ok());
        if !bridge.status.busy {
            bridge.status.error = "The bridge stopped. Restart Waifu ADE to reconnect.".into();
        }
        cx.notify();
    }

    pub(super) fn watch_mobile(&mut self, channel: Channel, window: &mut Window, cx: &mut Context<Self>) {
        let (tx, rx) = mpsc::channel();
        self.bridge_mut(channel).commands = Some(tx);
        let epoch = self.bridge(channel).epoch.clone();
        let home = self.app_home.clone();
        let (events, mut incoming) = events::unbounded();
        std::thread::spawn(move || match channel {
            Channel::Telegram => worker::run(home, epoch, rx, events),
            Channel::Signal => signal::run(home, epoch, rx, events),
        });
        cx.spawn_in(window, async move |this, cx| {
            while let Some((version, event)) = incoming.next().await {
                if this
                    .update_in(cx, |main, window, cx| {
                        if version != main.bridge(channel).epoch.version {
                            return;
                        }
                        match event {
                            Event::Status(status, verified) => {
                                // Restored prompts wait for the worker to own the lock and
                                // check the account against Keychain.
                                if !status.enabled || verified {
                                    main.bridge(channel).mailbox.apply(&status);
                                }
                                if main.bridge(channel).status != status {
                                    main.bridge_mut(channel).status = status;
                                    cx.notify();
                                }
                            }
                            Event::Snapshot(tx) => {
                                main.refresh_inbox(false, cx);
                                main.hub.update(cx, |hub, cx| hub.refresh_for_telegram(cx));
                                if let Some(snapshot) = main.mobile_snapshot(channel, cx) {
                                    let _ = tx.send((snapshot, main.bridge(channel).mailbox.drain()));
                                }
                            }
                            Event::Reply(reply, tx) => {
                                let route = reply.route.clone();
                                let result = if route.channel == channel
                                    && Some(route.account) == main.bridge(channel).status.account
                                    && main.mobile_snapshot(channel, cx).is_some_and(|s| accepts(&s, &reply))
                                {
                                    main.telegram_reply(reply, window, cx)
                                } else {
                                    Err("That request or session has changed. Check /pending or /waifus.".into())
                                };
                                let text = result.map(|_| "Queued in Waifu ADE.".to_string()).unwrap_or_else(|e| e);
                                let _ = tx.send(Response { route, text });
                            }
                        }
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
    }

    fn mobile_snapshot(&self, channel: Channel, cx: &gpui::App) -> Option<Snapshot> {
        let status = &self.bridge(channel).status;
        let core = self.core.read(cx);
        if !status.enabled || status.account.is_none() || core.client.is_none() || !self.inbox.ready() {
            return None;
        }
        let asks = self.hub.read(cx).pending_requests();
        let mut snapshot = Snapshot::default();
        for m in self.hub.read(cx).members() {
            if !shared(&status.filters, m)
                || !core.table.get(&m.terminal).is_some_and(|t| t.state == "live" && t.labels.get("companion.spawn") == Some(&m.spawn))
            {
                continue;
            }
            let mut label = format!("{} · {}", self.name_of(&m.character).0, basename(&m.project));
            if m.project != m.worktree && !m.worktree.is_empty() {
                let name = if m.name.is_empty() { basename(&m.worktree) } else { &m.name };
                label.push_str(&format!(" · {name}"));
            }
            let ask = asks.get(&m.terminal).filter(|a| a.spawn == m.spawn);
            let state = if ask.is_some() { "blocked" } else { m.state.as_deref().unwrap_or("idle") };
            let target =
                Target { terminal: m.terminal.clone(), spawn: m.spawn.clone(), project: m.project.clone(), label, state: state.into() };
            if matches!(state, "blocked" | "error") && !ask.is_some_and(|a| self.dispatch_answers.contains_key(&a.id)) {
                let (id, revision, text) = match ask {
                    Some(a) => (
                        format!("request:{}:{}", m.key(), a.id),
                        a.ts,
                        if a.is_permission() { "Permission requested." } else { "Question waiting." },
                    ),
                    None => {
                        (format!("live:{}:{state}", m.key()), 0, if state == "error" { "Session error." } else { "Waiting for input." })
                    }
                };
                snapshot.signals.push(Signal { id, revision, target: target.clone(), text: text.into(), chat: false });
            }
            snapshot.targets.push(target);
        }
        for n in self.inbox.notices.iter() {
            if !include_notice(&status.filters, n)
                || !status.filters.projects.contains_key(&n.project)
                || n.terminal.contains('/')
                || crate::hub::debug_islands::is_debug(&n.project)
            {
                continue;
            }
            // A quest's result can outlive its session. It still belongs in /pending,
            // but must never become a card for the terminal's new occupant.
            let target = snapshot
                .targets
                .iter()
                .find(|t| t.terminal == n.terminal && t.spawn == n.spawn && t.project == n.project)
                .cloned()
                .unwrap_or_else(|| Target {
                    terminal: n.terminal.clone(),
                    spawn: n.spawn.clone(),
                    project: n.project.clone(),
                    label: format!("{} · {} · ended", self.name_of(&n.character).0, basename(&n.project)),
                    state: "ended".into(),
                });
            let mut text = n.title.clone();
            let review = n.review().is_some();
            if !review && status.filters.details && !n.body.is_empty() {
                text.push('\n');
                text.extend(n.body.chars().take(1200));
            }
            snapshot.signals.push(Signal {
                id: format!("notice:{}", n.id),
                revision: n.updated,
                chat: !review && !matches!(target.state.as_str(), "blocked" | "error" | "ended"),
                target,
                text,
            });
        }
        Some(snapshot)
    }
}

fn shared(filters: &Filters, m: &Member) -> bool {
    !m.spawn.is_empty()
        && !m.terminal.contains('/')
        && !crate::hub::debug_islands::is_debug(&m.project)
        && filters.projects.contains_key(&m.project)
}

fn include_notice(filters: &Filters, n: &companion_state::inbox::Notice) -> bool {
    n.needs_attention()
        || (n.unread()
            && match n.kind.as_str() {
                "pr" => filters.prs,
                "done" | "subtasks" => filters.done,
                _ => false,
            })
}

fn accepts(snapshot: &Snapshot, reply: &Reply) -> bool {
    let dst = &reply.route.target;
    let same = |t: &Target| {
        t.terminal == dst.terminal && t.spawn == dst.spawn && t.project == dst.project && !matches!(t.state.as_str(), "blocked" | "error")
    };
    snapshot.targets.iter().any(same)
        && reply
            .signal
            .as_ref()
            .is_none_or(|(id, rev)| snapshot.signals.iter().any(|s| s.chat && s.id == *id && s.revision == *rev && same(&s.target)))
}
