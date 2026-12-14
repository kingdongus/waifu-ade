use super::api::{Client, Connection};
use super::{Epoch, Event, events};
use companion_state::telegram::{Action, Channel, Config, Response, Status};
use companion_state::telegram_bot::{Bot, private_sender};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{atomic::Ordering, mpsc};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, String>;
type Events = events::UnboundedSender<(u64, Event)>;
type Commands = mpsc::Receiver<(u64, Action)>;

pub(super) fn run(home: PathBuf, epoch: Epoch, commands: Commands, events: Events) {
    if crate::SELFTEST.load(Ordering::Relaxed) {
        #[cfg(feature = "selftest")]
        if let Some(api) = super::fixture::Fixture::open(&home) {
            serve(home, epoch, commands, events, api);
        }
        return;
    }
    let client = Client::new(&home, epoch.clone());
    serve(home, epoch, commands, events, client);
}

fn serve(home: PathBuf, epoch: Epoch, commands: Commands, events: Events, api: impl Connection) {
    let (config, error) = match Config::load(&home) {
        Ok(config) => (config, String::new()),
        Err(error) => (Config::default(), error),
    };
    let mut w = Worker { home, epoch, events, config, api, bot: None, pairing: None, outbox: VecDeque::new(), lock: None };
    w.status(error);
    let mut delay = Duration::ZERO;
    loop {
        let active = w.config.enabled || w.pairing.is_some();
        let command = if active { commands.recv_timeout(delay) } else { commands.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
        let res = match command {
            Ok((version, action)) => {
                w.epoch.version = version;
                w.api.version(version);
                w.change(action)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                if w.epoch.cancelled() {
                    continue;
                }
                w.tick()
            }
        };
        let wait = w.api.retry_after();
        delay = if res.is_err() { Duration::from_secs(wait.max(5)) } else { Duration::from_millis(250) };
        w.status(res.err().unwrap_or_default());
    }
}

struct Worker<A> {
    home: PathBuf,
    epoch: Epoch,
    events: Events,
    config: Config,
    api: A,
    bot: Option<Bot>,
    pairing: Option<(String, Instant)>,
    outbox: VecDeque<Response>,
    lock: Option<std::fs::File>,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn owner(update: &Value, code: &str) -> Option<i64> {
    let sender = private_sender(update)?;
    (update["message"]["text"].as_str()?.trim() == format!("/start {code}")).then_some(sender)
}

impl<A: Connection> Worker<A> {
    fn status(&self, error: String) {
        let c = &self.config;
        let s = Status {
            enabled: c.enabled,
            account: c.account,
            filters: c.filters.clone(),
            bot: c.bot.clone(),
            error,
            busy: false,
            link_uri: String::new(),
            code: self.pairing.as_ref().map(|p| p.0.clone()).unwrap_or_default(),
        };
        let _ = self.events.unbounded_send((self.epoch.version, Event::Status(s, self.bot.is_some())));
    }

    fn claim(&mut self) -> Result<()> {
        if self.lock.is_none() {
            std::fs::create_dir_all(&self.home).map_err(|e| e.to_string())?;
            let file = std::fs::File::create(self.home.join("telegram.lock")).map_err(|e| e.to_string())?;
            file.try_lock().map_err(|_| "Another Waifu ADE window is using Telegram.")?;
            self.config = Config::load(&self.home)?;
            self.lock = Some(file);
        }
        Ok(())
    }

    fn change(&mut self, action: Action) -> Result<()> {
        self.claim()?;
        let mut next = self.config.clone();
        match action {
            Action::Connect(token) if next.bot.is_empty() => {
                let token = token.trim();
                let Some((id, secret)) = token.split_once(':') else { return Err("Check the bot token.".into()) };
                if id.parse::<u64>().is_err()
                    || secret.len() < 30
                    || !secret.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
                {
                    return Err("Check the bot token.".into());
                }
                self.api.token(token.into());
                let me = self.api.call("getMe", json!({}))?;
                next.id = me["id"].as_i64().ok_or("Bot ID unavailable.")?;
                next.bot = me["username"].as_str().ok_or("Bot username unavailable.")?.into();
                let webhook = self.api.call("getWebhookInfo", json!({}))?;
                if webhook["url"] != "" {
                    return Err("This bot already has a webhook. Create a dedicated bot with @BotFather.".into());
                }
                self.api.remember(None)?;
                if let Err(e) = next.save(&self.home) {
                    let _ = self.api.forget();
                    return Err(e);
                }
                self.config = next;
                return self.pair();
            }
            Action::Pair if next.account.is_none() && next.id > 0 => {
                self.api.restore(None)?;
                return self.pair();
            }
            Action::Filter(filters) if next.account.is_some() => {
                if next.filters.projects.keys().any(|p| !filters.projects.contains_key(p)) {
                    if let Some(bot) = &mut self.bot {
                        bot.restrict(&filters)?;
                    } else if let Some(account) = next.account {
                        Bot::open(&self.home, account, next.id)?.restrict(&filters)?;
                    }
                }
                self.outbox.retain(|r| filters.projects.contains_key(&r.route.target.project));
                next.filters = filters;
            }
            Action::Enable(on) if next.account.is_some() => {
                next.enabled = on;
                next.since = now() + 1;
                if on {
                    for since in next.filters.projects.values_mut() {
                        *since = crate::chat::now_ms();
                    }
                }
                self.bot = None;
                self.outbox.clear();
            }
            Action::Disconnect => {
                self.pairing = None;
                self.bot = None;
                self.outbox.clear();
                self.config.enabled = false;
                self.config.save(&self.home)?;
                if let Some(account) = next.account {
                    Bot::forget(&self.home, account, next.id)?;
                }
                self.api.forget()?;
                next = Config::default();
            }
            _ => return Err("Connection changed. Check Telegram settings.".into()),
        }
        next.save(&self.home)?;
        self.config = next;
        Ok(())
    }

    fn pair(&mut self) -> Result<()> {
        let mut bytes = [0u8; 6];
        getrandom::fill(&mut bytes).map_err(|_| "Could not generate a pairing code.")?;
        let code = bytes.iter().map(|v| format!("{v:02X}")).collect::<String>();
        self.pairing = Some((code, Instant::now() + Duration::from_secs(300)));
        Ok(())
    }

    fn tick(&mut self) -> Result<()> {
        self.claim()?;
        if !self.config.enabled && self.pairing.is_none() {
            return Ok(());
        }
        if self.config.enabled && self.bot.is_none() {
            let account = self.config.account.ok_or("Pair this bot first.")?;
            self.api.restore(Some(account))?;
            self.bot = Some(Bot::open(&self.home, account, self.config.id)?);
            self.status(String::new());
        }
        let updates =
            self.api.call("getUpdates", json!({"offset": self.config.offset, "timeout": 2, "limit": 20, "allowed_updates":["message"]}))?;
        let updates = updates.as_array().ok_or("Unexpected Telegram update.")?;
        if self.epoch.cancelled() {
            return Ok(());
        }
        if let Some((code, expires)) = self.pairing.clone() {
            if Instant::now() >= expires {
                self.pairing = None;
                return Err("Code expired. Choose Pair to request a new one.".into());
            }
            for u in updates {
                self.advance(u)?;
                if let Some(account) = owner(u, &code) {
                    let mut next = self.config.clone();
                    next.account = Some(account);
                    next.enabled = true;
                    next.since = now();
                    self.api.remember(Some(account))?;
                    if let Err(error) = next.save(&self.home) {
                        let _ = self.api.remember(None);
                        return Err(error);
                    }
                    self.pairing = None;
                    self.config = next;
                    self.api.call("sendMessage", json!({"chat_id":account,"text":"Paired with Waifu ADE. Choose projects in Workshop → Telegram, then use /pending or /waifus. Reply to a card to send a message. Approvals stay on your Mac."}))?;
                    break;
                }
            }
            return Ok(());
        }
        let (tx, rx) = mpsc::sync_channel(1);
        let _ = self.events.unbounded_send((self.epoch.version, Event::Snapshot(tx)));
        let Ok((snapshot, responses)) = rx.recv() else { return Ok(()) };
        self.outbox.extend(responses);
        self.outbox.retain(|r| {
            r.route.channel == Channel::Telegram
                && Some(r.route.account) == self.config.account
                && self.config.filters.projects.contains_key(&r.route.target.project)
        });
        let mut warned = false;
        for u in updates {
            if self.epoch.cancelled() {
                return Ok(());
            }
            // Claim before enqueueing. A crash can lose a reply, but cannot run the same instruction twice.
            self.advance(u)?;
            if u["message"]["date"].as_i64().unwrap_or_default() < self.config.since.max(now() - 1800) {
                if !warned && let Some(account) = private_sender(u).filter(|id| Some(*id) == self.config.account) {
                    self.api.call("sendMessage",json!({"chat_id": account, "text": "I skipped messages from before the bridge resumed or over 30 minutes old. Reply again if you still need something."}))?;
                    warned = true;
                }
                continue;
            }
            let Some(bot) = &mut self.bot else { break };
            if let Some(reply) = bot.update(&mut self.api, &snapshot, u)? {
                let (tx, rx) = mpsc::sync_channel(1);
                let route = reply.route.clone();
                let _ = self.events.unbounded_send((self.epoch.version, Event::Reply(reply, tx)));
                self.outbox.push_back(rx.recv().unwrap_or_else(|_| Response {
                    route,
                    text: "Sharing settings changed before I could queue that message. Please try again.".into(),
                }));
            }
        }
        if let Some(bot) = &mut self.bot {
            while let Some(response) = self.outbox.front() {
                if let Err(error) = bot.respond(&mut self.api, &snapshot, response) {
                    if !self.api.retryable() {
                        self.outbox.pop_front();
                    }
                    return Err(error);
                }
                self.outbox.pop_front();
            }
            bot.sync(&mut self.api, &snapshot)?;
        }
        Ok(())
    }

    fn advance(&mut self, update: &Value) -> Result<()> {
        let id = update["update_id"].as_i64().ok_or("Missing Telegram update ID.")?;
        let mut next = self.config.clone();
        next.offset = id + 1;
        next.save(&self.home)?;
        self.config = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use companion_state::telegram::Filters;
    use companion_state::telegram_bot::Api;

    #[derive(Default)]
    struct Fake {
        updates: Vec<Value>,
        owner: Option<i64>,
        token: String,
    }

    impl Connection for Fake {
        fn token(&mut self, value: String) {
            self.token = value;
        }
        fn remember(&mut self, account: Option<i64>) -> Result<()> {
            self.owner = account;
            Ok(())
        }
        fn restore(&mut self, account: Option<i64>) -> Result<()> {
            assert_eq!(self.owner, account);
            Ok(())
        }
        fn forget(&mut self) -> Result<()> {
            self.owner = None;
            self.token.clear();
            Ok(())
        }
    }
    impl Api for Fake {
        fn call(&mut self, method: &str, body: Value) -> Result<Value> {
            Ok(match method {
                "getMe" => json!({"username":"fakebot", "id":10}),
                "getWebhookInfo" => json!({"url":""}),
                "getUpdates" => Value::Array(std::mem::take(&mut self.updates)),
                "sendMessage" => {
                    assert_eq!(body["chat_id"], 42);
                    json!({"message_id":1})
                }
                _ => panic!("unexpected method {method}"),
            })
        }
    }

    fn request(code: &str) -> Value {
        json!({"update_id":123,"message":{"chat":{"type":"private","id":42},"from":{"id":42,"is_bot":false},"text":format!("/start {code}")}})
    }

    #[test]
    fn only_a_direct_message_from_the_private_chat_owner_can_pair() {
        let start = request("valid");
        assert_eq!(owner(&start, "valid"), Some(42));
        assert_eq!(owner(&start, "old"), None);
        for (path, value) in
            [("/message/chat/type", json!("group")), ("/message/chat/id", json!(83)), ("/message/from/is_bot", json!(true))]
        {
            let mut u = start.clone();
            *u.pointer_mut(path).unwrap() = value;
            assert_eq!(owner(&u, "valid"), None);
        }
        let mut u = start;
        u["message"]["forward_origin"] = json!({"type":"user"});
        assert_eq!(owner(&u, "valid"), None);
    }

    #[test]
    fn pairing_is_single_use_expires_and_keeps_secrets_out_of_preferences() {
        let home = std::env::temp_dir().join(format!("telegram-pair-{}-{}", std::process::id(), now()));
        let mut w = Worker {
            home: home.clone(),
            epoch: Epoch::default(),
            events: events::unbounded().0,
            config: Config::default(),
            api: Fake::default(),
            bot: None,
            pairing: None,
            outbox: VecDeque::new(),
            lock: None,
        };
        let token = format!("10:{}", "test".repeat(10));
        w.change(Action::Connect(token.clone())).unwrap();
        let pairing = w.pairing.as_mut().unwrap();
        let old = pairing.0.clone();
        pairing.1 = Instant::now();
        w.api.updates.push(request(&old));
        assert!(w.tick().is_err());
        assert_eq!(w.api.owner, None);
        w.change(Action::Pair).unwrap();
        let code = w.pairing.as_ref().unwrap().0.clone();
        w.api.updates.push(request(&code));
        w.tick().unwrap();
        assert_eq!(w.api.owner, Some(42));
        assert!(w.change(Action::Pair).is_err());
        let saved = std::fs::read_to_string(home.join("telegram.json")).unwrap();
        assert!(!saved.contains(&token) && !saved.contains(&code));
        w.change(Action::Filter(Filters { projects: [("/one".into(), 5)].into(), ..Default::default() })).unwrap();
        w.change(Action::Enable(false)).unwrap();
        let paused = Config::load(&home).unwrap();
        assert!(!paused.enabled && paused.account == Some(42));
        w.change(Action::Disconnect).unwrap();
        let forgotten = Config::load(&home).unwrap();
        assert!(forgotten.account.is_none() && forgotten.filters.projects.is_empty() && w.api.token.is_empty());
        std::fs::remove_dir_all(home).unwrap();
    }
}
