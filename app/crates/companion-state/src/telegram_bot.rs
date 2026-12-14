//! The paired Telegram conversation: notices for signals, waifu cards, and routing the user's replies.
//!
//! The caller owns the network, pairing and update offsets. It calls `sync` every few seconds with a snapshot
//! already filtered to what the user shares, `update` for each raw Telegram update, and `respond` for answers
//! and queue/error notes. Only explicit replies to messages this bot sent reach a waifu; commands never do.
//! Outgoing text is plain (no parse mode) and holds only the snapshot's labels, states and texts, never paths.
//!
//! What was sent is remembered in `<home>/telegram/bot-<bot>-<account>.json` (routing data only, no message
//! text), so a restart neither resends old notices nor loses which message belongs to which waifu.

mod store;
#[cfg(test)]
mod tests;
mod text;

use crate::telegram::{Reply, Response, Route, Signal, Snapshot, Target};
use serde_json::{Value, json};
use std::path::Path;
use store::{Notice, Sent, Store};

/// A Telegram Bot API call. Returns the `result` of a successful call, not the envelope.
pub trait Api {
    fn call(&mut self, method: &str, body: Value) -> Result<Value, String>;
}

/// New notices (including a backlog summary) per `sync`; the rest wait for the next one.
const SEND_BURST: usize = 3;
/// Resolved notices edited per `sync`.
const EDIT_BURST: usize = 5;
/// Cards per `/waifus` or `/pending` page.
const PAGE: usize = 5;

pub struct Bot {
    account: i64,
    bot_id: i64,
    store: Store,
}

impl Bot {
    pub fn open(home: &Path, account: i64, bot_id: i64) -> Result<Self, String> {
        let store = Store::open(home, account, bot_id)?;
        Ok(Bot { account, bot_id, store })
    }

    /// Notify new or changed signals and mark notices whose signal is gone as resolved.
    pub fn sync(&mut self, api: &mut dyn Api, snapshot: &Snapshot) -> Result<(), String> {
        let fresh: Vec<&Signal> =
            snapshot.signals.iter().filter(|s| self.store.notices.get(&s.id).is_none_or(|n| n.revision < s.revision)).collect();
        let (one_by_one, summarised) = if fresh.len() > SEND_BURST { fresh.split_at(SEND_BURST - 1) } else { (&fresh[..], &[][..]) };
        for s in one_by_one {
            let message = self.send(api, &text::notice(s), None)?;
            self.store.remember(message, Sent { target: s.target.clone(), signal: Some((s.id.clone(), s.revision)) });
            self.store.notices.insert(s.id.clone(), Notice { revision: s.revision, message, label: s.target.label.clone() });
            self.store.save()?;
        }
        if !summarised.is_empty() {
            self.send(api, &text::backlog(summarised.len()), None)?;
            for s in summarised {
                self.store.notices.insert(s.id.clone(), Notice { revision: s.revision, message: 0, label: s.target.label.clone() });
            }
            self.store.save()?;
        }
        let gone: Vec<String> = self.store.notices.keys().filter(|id| !snapshot.signals.iter().any(|s| &s.id == *id)).cloned().collect();
        let mut edits = 0;
        for id in gone {
            let Some(n) = self.store.notices.get(&id) else { continue };
            if n.message != 0 {
                if edits == EDIT_BURST {
                    continue;
                }
                edits += 1;
                // A notice deleted on the phone or too old to edit fails here; it is resolved either way.
                let _ = api
                    .call("editMessageText", json!({"chat_id": self.account, "message_id": n.message, "text": text::resolved(&n.label)}));
            }
            self.store.notices.remove(&id);
            self.store.save()?;
        }
        Ok(())
    }

    /// Handle one raw update. Returns a reply to deliver when the user answered one of this bot's messages.
    pub fn update(&mut self, api: &mut dyn Api, snapshot: &Snapshot, update: &Value) -> Result<Option<Reply>, String> {
        // Edits, channel posts, callbacks and the rest carry no `message`.
        let Some(m) = update.get("message") else { return Ok(None) };
        let id = |v: Option<&Value>| v.and_then(Value::as_i64);
        let chat = m.get("chat");
        let from = m.get("from");
        let mine = chat.and_then(|c| c.get("type")).and_then(Value::as_str) == Some("private")
            && id(chat.and_then(|c| c.get("id"))) == Some(self.account)
            && id(from.and_then(|f| f.get("id"))) == Some(self.account)
            && from.and_then(|f| f.get("is_bot")).and_then(Value::as_bool) != Some(true);
        let forwarded = ["forward_origin", "forward_from", "forward_from_chat", "forward_date", "is_automatic_forward", "via_bot"]
            .iter()
            .any(|k| m.get(*k).is_some());
        let Some(message) = id(m.get("message_id")) else { return Ok(None) };
        if !mine || forwarded || !self.store.first_time(message) {
            return Ok(None);
        }
        self.store.save()?;
        let Some(body) = m.get("text").and_then(Value::as_str).map(str::trim) else {
            self.send(api, text::ONLY_TEXT, Some(message))?;
            return Ok(None);
        };
        if body.starts_with('/') {
            self.command(api, snapshot, body, message)?;
            return Ok(None);
        }
        let Some(to) = m.get("reply_to_message") else {
            self.send(api, text::REPLY_HINT, Some(message))?;
            return Ok(None);
        };
        let sent = id(to.get("message_id"))
            .filter(|_| id(to.get("from").and_then(|f| f.get("id"))).is_none_or(|b| b == self.bot_id))
            .and_then(|t| self.store.sent.get(&t).cloned());
        let routed = match sent {
            None => Err(text::UNKNOWN_REPLY),
            Some(sent) => route(snapshot, &sent),
        };
        match routed {
            Err(why) => {
                self.send(api, why, Some(message))?;
                Ok(None)
            }
            Ok((target, signal)) if !body.is_empty() => {
                Ok(Some(Reply { route: Route { account: self.account, message, target }, text: body.to_string(), signal }))
            }
            Ok(_) => Ok(None),
        }
    }

    /// Send an answer or a queue/error note as a reply to the user's message. Each part can be replied to.
    pub fn respond(&mut self, api: &mut dyn Api, snapshot: &Snapshot, response: &Response) -> Result<(), String> {
        if response.route.account != self.account {
            return Err("response for another Telegram account".into());
        }
        let target = live(snapshot, &response.route.target).unwrap_or(&response.route.target);
        for part in text::split(&format!("{}\n\n{}", text::clip(&target.label, 120), response.text.trim())) {
            let message = self.send(api, &part, Some(response.route.message))?;
            self.store.remember(message, Sent { target: response.route.target.clone(), signal: None });
            self.store.save()?;
        }
        Ok(())
    }

    fn command(&mut self, api: &mut dyn Api, snapshot: &Snapshot, body: &str, message: i64) -> Result<(), String> {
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
                        (text::card(t, waiting), Sent { target: t.clone(), signal: None })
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
        api: &mut dyn Api,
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

    fn send(&mut self, api: &mut dyn Api, body: &str, reply_to: Option<i64>) -> Result<i64, String> {
        let mut call = json!({"chat_id": self.account, "text": body, "link_preview_options": {"is_disabled": true}});
        if let Some(m) = reply_to {
            call["reply_parameters"] = json!({"message_id": m, "allow_sending_without_reply": true});
        }
        let result = api.call("sendMessage", call)?;
        result.get("message_id").and_then(Value::as_i64).ok_or_else(|| "sendMessage returned no message id".to_string())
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
    if target.state == "blocked" || snapshot.signals.iter().any(|s| same(&s.target, target) && !s.chat) {
        return Err(text::LOCAL_ONLY);
    }
    Ok((target.clone(), None))
}
