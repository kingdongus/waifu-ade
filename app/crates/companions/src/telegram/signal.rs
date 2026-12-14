//! Signal uses its own linked device and an independent one-person allowlist.
//! No helper is launched until the user chooses Link or resumes a configured bridge.
mod binding;
mod rpc;
use super::{Epoch, Event, events};
use crate::chat::now_ms;
use companion_state::signal::{Device, Settings};
use companion_state::telegram::{Action, Channel, Response, Status};
use companion_state::telegram_bot::{Bot, Messenger};
use rpc::{Rpc, Transport};
use serde_json::json;
use std::collections::VecDeque;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;
use std::sync::{atomic::Ordering, mpsc};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, String>;
type Events = events::UnboundedSender<(u64, Event)>;

struct Session {
    rpc: Rpc,
    device: Device,
    owner: String,
    bot: Option<Bot>,
}

struct Worker {
    root: PathBuf,
    lock: Option<std::fs::File>,
    epoch: Epoch,
    events: Events,
    settings: Settings,
    session: Option<Session>,
    code: Option<(String, Instant)>,
    outbox: VecDeque<Response>,
    failures: u8,
}

pub(super) fn run(home: PathBuf, epoch: Epoch, commands: mpsc::Receiver<(u64, Action)>, events: Events) {
    if crate::SELFTEST.load(Ordering::Relaxed)
        && (!cfg!(feature = "selftest")
            || std::env::var_os("WAIFU_TEST_SIGNAL_CLI").is_none()
            || std::env::var_os("HC_SOCKET").is_none_or(|s| std::path::Path::new(&s).parent() != home.parent()))
    {
        return;
    }
    let root = home.join("signal");
    let (settings, error) = match Settings::load(&root) {
        Ok(s) => (s, String::new()),
        Err(e) => (Settings::default(), e),
    };
    let mut w = Worker { root, lock: None, epoch, events, settings, session: None, code: None, outbox: VecDeque::new(), failures: 0 };
    w.status(error, String::new());
    let mut delay = Duration::ZERO;
    loop {
        let active = w.code.is_some() || w.settings.enabled;
        let command = if active { commands.recv_timeout(delay) } else { commands.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected) };
        let result = match command {
            Ok((version, action)) => {
                w.epoch.version = version;
                if let Some(s) = w.session.as_mut() {
                    s.rpc.epoch.version = version;
                }
                w.change(action)
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => w.tick(),
        };
        delay = if result.is_err() {
            Duration::from_secs(8)
        } else if w.code.is_some() {
            Duration::from_millis(350)
        } else {
            Duration::from_secs(2)
        };
        if result.is_err() {
            w.session = None;
        }
        w.status(result.err().unwrap_or_default(), String::new());
    }
}

impl Worker {
    fn status(&self, error: String, link_uri: String) {
        let s = &self.settings;
        let ready = self.session.as_ref().is_some_and(|s| s.bot.is_some());
        let status = Status {
            bot: s.device.clone(),
            account: s.pairing,
            enabled: s.enabled,
            filters: s.filters.clone(),
            code: self.code.as_ref().map(|(code, _)| code.clone()).unwrap_or_default(),
            error,
            busy: !link_uri.is_empty(),
            link_uri,
        };
        let _ = self.events.unbounded_send((self.epoch.version, Event::Status(status, ready)));
    }

    fn claim(&mut self) -> Result<()> {
        if self.lock.is_some() {
            return Ok(());
        }
        std::fs::DirBuilder::new().recursive(true).mode(0o700).create(&self.root).map_err(|_| "Cannot create the Signal device folder.")?;
        let file = std::fs::File::create(self.root.join("bridge.lock")).map_err(|_| "Cannot open the Signal device folder.")?;
        file.try_lock().map_err(|_| "Signal is active in another Waifu ADE window.")?;
        self.settings = Settings::load(&self.root)?;
        self.lock = Some(file);
        Ok(())
    }

    fn connect(&mut self, link: bool) -> Result<()> {
        if self.session.is_some() {
            return Ok(());
        }
        let mut rpc = Rpc::spawn(&self.root, &self.epoch)?;
        let accounts = rpc.call("listAccounts", json!({}))?;
        let device = match accounts.as_array().map(Vec::as_slice) {
            Some([account]) => Device::parse(account)?,
            Some([]) if link => {
                let start = rpc.call("startLink", json!({}))?;
                let uri = start["deviceLinkUri"]
                    .as_str()
                    .filter(|s| s.starts_with("sgnl://linkdevice?"))
                    .ok_or("Signal did not provide a QR code.")?;
                self.status(String::new(), uri.into());
                let linked = rpc.call("finishLink", json!({"deviceLinkUri":uri,"deviceName":"Waifu ADE"}))?;
                Device::parse(&linked)?
            }
            _ => return Err("Expected one dedicated Signal account. Disconnect and link again.".into()),
        };
        if self.settings.device.is_empty() && link {
            self.settings.device = device.aci.clone();
            self.settings.save(&self.root)?;
        }
        if self.settings.device != device.aci {
            return Err("The linked Signal account changed. Disconnect and link again.".into());
        }
        let (owner, bot) = if let Some(id) = self.settings.pairing {
            let owner = binding::read(&self.root, &device.aci, id)?;
            (owner, Some(Bot::signal(&self.root, id)?))
        } else {
            (String::new(), None)
        };
        self.session = Some(Session { rpc, device, owner, bot });
        Ok(())
    }

    fn change(&mut self, action: Action) -> Result<()> {
        self.claim()?;
        let mut next = self.settings.clone();
        match action {
            Action::Link | Action::Pair if next.pairing.is_none() => {
                self.connect(matches!(action, Action::Link))?;
                let mut bytes = [0u8; 6];
                getrandom::fill(&mut bytes).map_err(|_| "Could not generate a pairing code.")?;
                let code = bytes.iter().map(|b| format!("{b:02X}")).collect();
                self.code = Some((code, Instant::now() + Duration::from_secs(300)));
                return Ok(());
            }
            Action::Filter(filters) if next.pairing.is_some() => {
                if let Some(id) = next.pairing
                    && next.filters.projects.keys().any(|k| !filters.projects.contains_key(k))
                {
                    if let Some(bot) = self.session.as_mut().and_then(|s| s.bot.as_mut()) {
                        bot.restrict(&filters)?;
                    } else {
                        Bot::signal(&self.root, id)?.restrict(&filters)?;
                    }
                }
                self.outbox.retain(|r| filters.projects.contains_key(&r.route.target.project));
                next.filters = filters;
            }
            Action::Enable(on) if next.pairing.is_some() => {
                next.enabled = on;
                next.since = now_ms();
                if on {
                    for since in next.filters.projects.values_mut() {
                        *since = next.since;
                    }
                }
                self.session = None;
                self.outbox.clear();
            }
            Action::Disconnect => {
                self.session = None;
                self.code = None;
                self.outbox.clear();
                self.settings.enabled = false;
                self.settings.save(&self.root)?;
                binding::forget(&self.root)?;
                // Only ADE's dedicated linked-device directory, after confirmation.
                let path = self.root.join("device");
                if path.exists() {
                    std::fs::remove_dir_all(path).map_err(|_| "Could not remove ADE's Signal device data.")?;
                }
                for file in ["routes.json", "test-owner"] {
                    let path = self.root.join(file);
                    if path.exists() {
                        std::fs::remove_file(path).map_err(|_| "Could not remove Signal routing data.")?;
                    }
                }
                next = Settings::default();
            }
            _ => return Err("Signal settings changed. Check the connection.".into()),
        }
        next.save(&self.root)?;
        self.settings = next;
        Ok(())
    }

    fn tick(&mut self) -> Result<()> {
        self.claim()?;
        if self.code.as_ref().is_some_and(|(_, until)| Instant::now() >= *until) {
            self.code = None;
            return Err("Pairing code expired. Request a new code.".into());
        }
        if !self.settings.enabled && self.code.is_none() {
            return Ok(());
        }
        if self.session.is_none() {
            self.connect(false)?;
            self.status(String::new(), String::new());
        }
        let session = self.session.as_mut().ok_or("Signal is offline.")?;
        session.rpc.poll()?;
        if let Some((code, _)) = &self.code {
            while let Some(u) = session.rpc.pending.pop_front() {
                let Some(m) = session.device.direct(&u, 0, now_ms()) else { continue };
                if !m.pairs(code) || self.epoch.cancelled() {
                    continue;
                }
                let mut next = self.settings.clone();
                let id = now_ms() as i64;
                next.pairing = Some(id);
                next.enabled = true;
                next.since = id as u64;
                binding::save(&self.root, &next.device, id, m.sender)?;
                next.save(&self.root)?;
                self.settings = next;
                self.code = None;
                session.owner = m.sender.into();
                session.bot = Some(Bot::signal(&self.root, id)?);
                let mut tx = Transport { rpc: &mut session.rpc, device: &session.device, owner: &session.owner, pairing: id };
                let confirmation = "Paired with Waifu ADE. Choose projects in Workshop → Signal. Send /waifus or /pending to get started.";
                tx.deliver(id, confirmation, None)?;
                break;
            }
            return Ok(());
        }
        let id = self.settings.pairing.ok_or("Pair Signal first.")?;
        let bot = session.bot.as_mut().ok_or("Signal is not paired.")?;
        let (tx, rx) = mpsc::sync_channel(1);
        let _ = self.events.unbounded_send((self.epoch.version, Event::Snapshot(tx)));
        let Ok((snapshot, responses)) = rx.recv() else { return Ok(()) };
        self.outbox.extend(responses);
        self.outbox.retain(|r| {
            r.route.channel == Channel::Signal
                && r.route.account == id
                && self.settings.filters.projects.contains_key(&r.route.target.project)
        });
        let mut transport = Transport { rpc: &mut session.rpc, device: &session.device, owner: &session.owner, pairing: id };
        for _ in 0..20 {
            if self.epoch.cancelled() {
                return Ok(());
            }
            let Some(u) = transport.rpc.pending.pop_front() else { break };
            let Some(m) = session.device.direct(&u, self.settings.since, now_ms()) else { continue };
            if m.sender != session.owner {
                continue;
            }
            if let Some(reply) = bot.incoming(&mut transport, &snapshot, m.timestamp, Some(m.text), m.quoted)? {
                let (tx, rx) = mpsc::sync_channel(1);
                let _ = self.events.unbounded_send((self.epoch.version, Event::Reply(reply, tx)));
                if let Ok(response) = rx.recv() {
                    self.outbox.push_back(response);
                }
            }
        }
        while let Some(response) = self.outbox.front() {
            if let Err(e) = bot.respond(&mut transport, &snapshot, response) {
                self.failures += 1;
                if self.failures >= 3 {
                    self.outbox.pop_front();
                    self.failures = 0;
                }
                return Err(e);
            }
            self.failures = 0;
            self.outbox.pop_front();
        }
        bot.sync(&mut transport, &snapshot)
    }
}
