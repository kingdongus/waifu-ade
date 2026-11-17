//! A self-healing connection: connects, subscribes, forwards events, and on
//! loss reconnects with backoff and takes a fresh snapshot (`seq` restarts with
//! each core process). Attach streams don't survive a reconnect: holders of an
//! `Attachment` see `Closed(None)` and attach again with `resumed: true`.

use crate::client::{Client, EventMsg};
use crate::types::Terminal;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

#[derive(Debug)]
pub enum SessionEvent {
    /// Connected (or reconnected): a client for calls and attaches, and a fresh snapshot.
    Connected { client: Client, seq: u64, terminals: Vec<Terminal> },
    /// One subscription message, to apply to a `TerminalTable`.
    Event(EventMsg),
    /// The connection is gone; a reconnect is under way.
    Disconnected(String),
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Client").field("version", &self.hello().version).field("closed", &self.is_closed()).finish()
    }
}

#[derive(Debug, Clone)]
pub struct Backoff {
    pub first: Duration,
    pub max: Duration,
    /// Three missed heartbeats (core sends one every 15 s) mean the line is dead.
    pub silence: Duration,
}

impl Default for Backoff {
    fn default() -> Self {
        Backoff { first: Duration::from_millis(250), max: Duration::from_secs(5), silence: Duration::from_secs(45) }
    }
}

pub struct Session {
    rx: Receiver<SessionEvent>,
    stop: Arc<AtomicBool>,
}

impl Session {
    pub fn start(socket: PathBuf, backoff: Backoff) -> Session {
        let (tx, rx) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        std::thread::Builder::new().name("hc-session".into()).spawn(move || run(socket, backoff, tx, s)).expect("spawn hc-session");
        Session { rx, stop }
    }

    pub fn try_recv(&self) -> Option<SessionEvent> {
        self.rx.try_recv().ok()
    }

    pub fn recv_timeout(&self, t: Duration) -> Option<SessionEvent> {
        self.rx.recv_timeout(t).ok()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
    }
}

fn run(socket: PathBuf, b: Backoff, tx: Sender<SessionEvent>, stop: Arc<AtomicBool>) {
    let mut delay = b.first;
    let mut announced_down = false;
    while !stop.load(Ordering::Acquire) {
        let attempt = Client::connect(&socket).and_then(|c| c.subscribe(json!({})).map(|(snap, events)| (c, snap, events)));
        let (client, snap, mut events) = match attempt {
            Ok(x) => x,
            Err(e) => {
                if !announced_down {
                    announced_down = true;
                    if tx.send(SessionEvent::Disconnected(e.to_string())).is_err() {
                        return;
                    }
                }
                sleep_unless_stopped(delay, &stop);
                delay = (delay * 2).min(b.max);
                continue;
            }
        };
        delay = b.first;
        if tx.send(SessionEvent::Connected { client: client.clone(), seq: snap.seq, terminals: snap.terminals }).is_err() {
            return;
        }
        let mut last_heard = Instant::now();
        let reason = loop {
            if stop.load(Ordering::Acquire) {
                return;
            }
            match events.recv_timeout(Duration::from_millis(500)) {
                Some(EventMsg::Closed) => break "subscription closed".to_string(),
                Some(m) => {
                    last_heard = Instant::now();
                    if tx.send(SessionEvent::Event(m)).is_err() {
                        return;
                    }
                }
                None if last_heard.elapsed() > b.silence => break format!("no heartbeat for {:?}", b.silence),
                None => {}
            }
        };
        drop(events);
        drop(client);
        announced_down = true;
        if tx.send(SessionEvent::Disconnected(reason)).is_err() {
            return;
        }
        sleep_unless_stopped(b.first, &stop);
    }
}

fn sleep_unless_stopped(d: Duration, stop: &AtomicBool) {
    let until = Instant::now() + d;
    while Instant::now() < until && !stop.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(25).min(until.saturating_duration_since(Instant::now())));
    }
}
