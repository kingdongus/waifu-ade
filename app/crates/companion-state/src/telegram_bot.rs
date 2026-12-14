//! A paired Telegram or Signal conversation: notices for signals, waifu cards, and routing the user's replies.
//!
//! The caller owns the network, pairing and update offsets. It calls `sync` every few seconds with a snapshot
//! already filtered to what the user shares, `update` for each raw Telegram update, and `respond` for answers
//! and queue/error notes. Only explicit replies to messages this bot sent reach a waifu; commands never do.
//! Outgoing text is plain (no parse mode) and holds only the snapshot's labels, states and texts, plus answers which can include sensitive content.
//!
//! Routes live in `telegram/bot-<bot>-<account>.json` or `signal/routes.json` (routing data only, no message
//! text), so a restart neither resends old notices nor loses which message belongs to which waifu.

mod questions;
mod store;
#[cfg(test)]
mod tests;
mod text;

use crate::telegram::{Channel, Reply, Response, Route, Signal, Snapshot, Target};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::Path;
use store::{Notice, Sent, Store};

/// A Telegram Bot API call. Returns the `result` of a successful call, not the envelope.
pub trait Api {
    /// A transport interruption or server throttle can be retried on the next poll.
    fn retryable(&self) -> bool {
        false
    }
    fn call(&mut self, method: &str, body: Value) -> Result<Value, String>;
}

/// Native message IDs scope replies. A transport owns its delivery and edit semantics.
pub trait Messenger {
    fn deliver(&mut self, account: i64, body: &str, reply_to: Option<i64>) -> Result<i64, String>;
    fn resolve(&mut self, account: i64, message: i64, text: &str) -> Result<(), String>;
}

impl<A: Api> Messenger for A {
    fn resolve(&mut self, account: i64, message: i64, text: &str) -> Result<(), String> {
        if let Err(e) = self.call("editMessageText", json!({"chat_id": account, "message_id": message, "text": text}))
            && self.retryable()
        {
            return Err(e);
        }
        Ok(())
    }
    fn deliver(&mut self, account: i64, body: &str, reply_to: Option<i64>) -> Result<i64, String> {
        let mut call = json!({"chat_id": account, "text": body, "link_preview_options": {"is_disabled": true}});
        if let Some(m) = reply_to {
            call["reply_parameters"] = json!({"message_id": m, "allow_sending_without_reply": true});
        }
        let result = self.call("sendMessage", call)?;
        result.get("message_id").and_then(Value::as_i64).ok_or_else(|| "sendMessage returned no message id".to_string())
    }
}

/// New notices (including a backlog summary) per `sync`; the rest wait for the next one.
const SEND_BURST: usize = 3;
/// Resolved notices edited per `sync`.
const EDIT_BURST: usize = 5;
/// Cards per `/waifus` or `/pending` page.
const PAGE: usize = 5;

/// Only direct private messages sent by a human account can pair or issue instructions.
pub fn private_sender(update: &Value) -> Option<i64> {
    let m = &update["message"];
    let id = m["from"]["id"].as_i64()?;
    (id > 0
        && m["chat"]["type"] == "private"
        && m["chat"]["id"] == id
        && m["from"]["is_bot"] == false
        && ["forward_origin", "forward_date", "forward_from", "forward_from_chat", "via_bot", "is_automatic_forward"]
            .iter()
            .all(|k| m.get(*k).is_none()))
    .then_some(id)
}

pub struct Bot {
    channel: Channel,
    account: i64,
    bot_id: i64,
    store: Store,
    absent: HashSet<String>,
    progress: Option<(i64, usize)>,
}

impl Bot {
    pub fn forget(home: &Path, account: i64, bot_id: i64) -> Result<(), String> {
        match std::fs::remove_file(store::path(home, account, bot_id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(format!("Cannot delete Telegram routing data. {e}")),
        }
    }

    pub fn open(home: &Path, account: i64, bot_id: i64) -> Result<Self, String> {
        let store = Store::open(home, account, bot_id)?;
        Ok(Bot { channel: Channel::Telegram, account, bot_id, store, absent: HashSet::new(), progress: None })
    }

    pub fn signal(home: &Path, pairing: i64) -> Result<Self, String> {
        Ok(Self {
            channel: Channel::Signal,
            account: pairing,
            bot_id: 0,
            store: Store::at(home.join("routes.json"))?,
            absent: HashSet::new(),
            progress: None,
        })
    }

    /// Drop revoked routes without sending even a resolution edit.
    pub fn restrict(&mut self, filters: &crate::telegram::Filters) -> Result<(), String> {
        self.store.sent.retain(|_, s| filters.projects.contains_key(&s.target.project));
        self.store.notices.retain(|_, n| filters.projects.contains_key(&n.project));
        self.store.save()
    }

    /// Notify new or changed signals and mark notices whose signal is gone as resolved.
    pub fn sync(&mut self, api: &mut dyn Messenger, snapshot: &Snapshot) -> Result<(), String> {
        let fresh: Vec<&Signal> =
            snapshot.signals.iter().filter(|s| self.store.notices.get(&s.id).is_none_or(|n| n.revision < s.revision)).collect();
        let (one_by_one, summarised) = if fresh.len() > SEND_BURST { fresh.split_at(SEND_BURST - 1) } else { (&fresh[..], &[][..]) };
        for s in one_by_one {
            let message = self.send(api, &text::notice(s), None)?;
            self.store.remember(message, Sent { target: s.target.clone(), signal: Some((s.id.clone(), s.revision)) });
            self.store.notices.insert(
                s.id.clone(),
                Notice {
                    project: s.target.project.clone(),
                    revision: s.revision,
                    message,
                    label: s.target.label.clone(),
                    question: s.question_text().map(str::to_owned),
                },
            );
            self.store.save()?;
        }
        if !summarised.is_empty() {
            self.send(api, &text::backlog(summarised.len()), None)?;
            for s in summarised {
                self.store.notices.insert(
                    s.id.clone(),
                    Notice {
                        project: s.target.project.clone(),
                        revision: s.revision,
                        message: 0,
                        label: s.target.label.clone(),
                        question: None,
                    },
                );
            }
            self.store.save()?;
        }
        let gone: Vec<String> = self.store.notices.keys().filter(|id| !snapshot.signals.iter().any(|s| &s.id == *id)).cloned().collect();
        // One incomplete snapshot while the core reconnects must not resolve and
        // then re-announce the entire queue.
        let previous = std::mem::replace(&mut self.absent, gone.iter().cloned().collect());
        let mut edits = 0;
        for id in gone {
            if !previous.contains(&id) {
                continue;
            }
            let Some(n) = self.store.notices.get(&id) else { continue };
            if n.message != 0 {
                if edits == EDIT_BURST {
                    continue;
                }
                edits += 1;
                // A notice deleted on the phone or too old to edit fails here; it is resolved either way.
                let question = n.question.as_deref().filter(|_| snapshot.questions);
                api.resolve(self.account, n.message, &text::resolved(&n.label, question))?;
            }
            self.store.notices.remove(&id);
            self.store.save()?;
        }
        Ok(())
    }

    /// Handle one raw update. Returns a reply to deliver when the user answered one of this bot's messages.
    pub fn update(&mut self, api: &mut dyn Messenger, snapshot: &Snapshot, update: &Value) -> Result<Option<Reply>, String> {
        // Edits, channel posts, callbacks and the rest carry no `message`.
        let Some(m) = update.get("message") else { return Ok(None) };
        let id = |v: Option<&Value>| v.and_then(Value::as_i64);
        let Some(message) = id(m.get("message_id")) else { return Ok(None) };
        if self.channel != Channel::Telegram || private_sender(update) != Some(self.account) {
            return Ok(None);
        }
        let to = m.get("reply_to_message");
        let quoted = to.and_then(|to| {
            id(to.get("message_id")).filter(|_| id(to.get("from").and_then(|f| f.get("id"))).is_none_or(|b| b == self.bot_id))
        });
        self.incoming(api, snapshot, message, m.get("text").and_then(Value::as_str), quoted)
    }

    /// The transport has already verified the sender and rejected groups and edits.
    pub fn incoming(
        &mut self,
        api: &mut dyn Messenger,
        snapshot: &Snapshot,
        message: i64,
        body: Option<&str>,
        quoted: Option<i64>,
    ) -> Result<Option<Reply>, String> {
        if !self.store.first_time(message) {
            return Ok(None);
        }
        self.store.save()?;
        let Some(body) = body.map(str::trim) else {
            self.send(api, text::ONLY_TEXT, Some(message))?;
            return Ok(None);
        };
        if body.starts_with('/') {
            self.command(api, snapshot, body, message)?;
            return Ok(None);
        }
        let Some(to) = quoted else {
            self.send(api, text::REPLY_HINT, Some(message))?;
            return Ok(None);
        };
        let sent = self.store.sent.get(&to).cloned();
        let routed = match sent {
            None => Err(text::UNKNOWN_REPLY),
            Some(sent) => route(snapshot, &sent),
        };
        match routed {
            Err(why) => {
                self.send(api, why, Some(message))?;
                Ok(None)
            }
            Ok((target, signal)) if !body.is_empty() => Ok(Some(Reply {
                route: Route { channel: self.channel, account: self.account, message, target },
                text: body.to_string(),
                signal,
            })),
            Ok(_) => Ok(None),
        }
    }

    /// Send an answer or a queue/error note as a reply to the user's message. Each part can be replied to.
    pub fn respond(&mut self, api: &mut dyn Messenger, snapshot: &Snapshot, response: &Response) -> Result<(), String> {
        if response.route.channel != self.channel || response.route.account != self.account {
            return Err("response for another account".into());
        }
        let target = live(snapshot, &response.route.target).unwrap_or(&response.route.target);
        let done = self.progress.filter(|(id, _)| *id == response.route.message).map_or(0, |(_, n)| n);
        for (i, part) in
            text::split(&format!("{}\n\n{}", text::clip(&target.label, 120), response.text.trim())).into_iter().enumerate().skip(done)
        {
            let message = self.send(api, &part, Some(response.route.message))?;
            self.progress = Some((response.route.message, i + 1));
            self.store.remember(message, Sent { target: response.route.target.clone(), signal: None });
            self.store.save()?;
        }
        self.progress = None;
        Ok(())
    }

    fn command(&mut self, api: &mut dyn Messenger, snapshot: &Snapshot, body: &str, message: i64) -> Result<(), String> {
        let mut words = body.split_whitespace();
        let name = words.next().unwrap_or("").split('@').next().unwrap_or("");
        let page = words.next().and_then(|p| p.parse::<usize>().ok()).unwrap_or(1).max(1);
        match name {
            "/waifus" => {
                let cards: Vec<(String, Sent)> = snapshot
                    .targets
                    .iter()
                    .map(|t| {
                        let waiting = snapshot.signals.iter().filter(|s| same(&s.target, t)).count();
                        (text::card(t, waiting, local_only(snapshot, t)), Sent { target: t.clone(), signal: None })
                    })
                    .collect();
                self.pages(api, cards, page, "/waifus", text::NO_WAIFUS, message)
            }
            "/pending" => {
                let cards = snapshot
                    .signals
                    .iter()
                    .map(|s| (text::notice(s), Sent { target: s.target.clone(), signal: Some((s.id.clone(), s.revision)) }))
                    .collect();
                self.pages(api, cards, page, "/pending", text::NOTHING_PENDING, message)
            }
            _ => self.send(api, text::HELP, Some(message)).map(drop),
        }
    }

    fn pages(
        &mut self,
        api: &mut dyn Messenger,
        cards: Vec<(String, Sent)>,
        page: usize,
        command: &str,
        empty: &str,
        message: i64,
    ) -> Result<(), String> {
        if cards.is_empty() {
            return self.send(api, empty, Some(message)).map(drop);
        }
        let pages = cards.len().div_ceil(PAGE);
        let page = page.min(pages);
        for (body, sent) in cards.into_iter().skip((page - 1) * PAGE).take(PAGE) {
            let id = self.send(api, &body, None)?;
            self.store.remember(id, sent);
            self.store.save()?;
        }
        if pages > 1 {
            self.send(api, &text::page_footer(page, pages, command), None)?;
        }
        Ok(())
    }

    fn send(&self, api: &mut dyn Messenger, body: &str, reply_to: Option<i64>) -> Result<i64, String> {
        api.deliver(self.account, body, reply_to)
    }
}

/// The same session: terminal, spawn and project. Labels and states change while it lives.
fn same(a: &Target, b: &Target) -> bool {
    a.terminal == b.terminal && a.spawn == b.spawn && a.project == b.project
}

fn live<'a>(snapshot: &'a Snapshot, target: &Target) -> Option<&'a Target> {
    snapshot.targets.iter().find(|t| same(t, target))
}

/// Where a reply to a sent message may go now, or why it may not.
/// A signal id and revision, as `Reply::signal` carries it.
type SignalRef = (String, u64);

fn local_only(snapshot: &Snapshot, target: &Target) -> bool {
    matches!(target.state.as_str(), "blocked" | "error") || snapshot.signals.iter().any(|s| same(&s.target, target) && !s.chat)
}

fn route(snapshot: &Snapshot, sent: &Sent) -> Result<(Target, Option<SignalRef>), &'static str> {
    let target = live(snapshot, &sent.target).ok_or(text::GONE)?;
    if let Some((id, revision)) = &sent.signal {
        let signal = snapshot.signals.iter().find(|s| &s.id == id && same(&s.target, target)).ok_or(text::NOT_PENDING)?;
        if signal.revision != *revision {
            return Err(text::CHANGED);
        }
        if !signal.chat {
            return Err(text::LOCAL_ONLY);
        }
        return Ok((target.clone(), Some((id.clone(), *revision))));
    }
    if local_only(snapshot, target) {
        return Err(text::LOCAL_ONLY);
    }
    Ok((target.clone(), None))
}
