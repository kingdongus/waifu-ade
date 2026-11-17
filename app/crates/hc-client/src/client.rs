//! One connection to the core: plain `hello` that switches to framed mode,
//! then JSON-RPC on channel 0 and streams on their own channels.
//!
//! Blocking std I/O with one reader thread per connection. Callers on a UI
//! thread use the `try_*`/`recv_timeout` methods and never block on I/O.

use crate::error::Error;
use crate::frame::{self, Kind};
use crate::types::{AttachParams, AttachResult, Display, HelloResult, SubscribeResult};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The protocol generation this client speaks.
pub const GENERATION: u32 = 1;
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(10);
/// What a stream starts with; the core stops sending until we credit.
pub const INITIAL_CREDIT: usize = 256 << 10;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamMsg {
    Data(Vec<u8>),
    /// Core → observer grid change (attach with `resize_notifications`).
    Resize {
        cols: u16,
        rows: u16,
    },
    /// The channel is over. From the core: its JSON reason (`{"reason":"exited",...}`);
    /// `None` when the connection itself went away.
    Closed(Option<Value>),
}

type Reply = Result<Value, Error>;

struct Inner {
    out: Mutex<UnixStream>,
    pending: Mutex<HashMap<u64, Sender<Reply>>>,
    streams: Mutex<HashMap<u32, Sender<StreamMsg>>>,
    /// Frames for channels whose opening reply hasn't been handed to the caller yet.
    orphans: Mutex<HashMap<u32, Vec<StreamMsg>>>,
    next_id: AtomicU64,
    closed: AtomicBool,
}

#[derive(Clone)]
pub struct Client {
    inner: Arc<Inner>,
    hello: Arc<HelloResult>,
}

impl Client {
    /// Connects to the core at `path` and switches to framed mode.
    pub fn connect(path: &Path) -> Result<Client, Error> {
        let sock = UnixStream::connect(path).map_err(|e| Error::Io(format!("connect {}: {e}", path.display())))?;
        Self::handshake(sock, DEFAULT_TIMEOUT)
    }

    pub fn handshake(sock: UnixStream, timeout: Duration) -> Result<Client, Error> {
        sock.set_read_timeout(Some(timeout))?;
        let mut w = sock.try_clone()?;
        let hello = json!({"jsonrpc":"2.0","id":0,"method":"hello","params":{"framed":true,"generation":GENERATION}});
        writeln!(w, "{hello}")?;
        let mut reader = BufReader::new(sock.try_clone()?);
        let mut line = String::new();
        if reader.read_line(&mut line).map_err(|e| Error::Io(format!("hello: {e}")))? == 0 {
            return Err(Error::Closed);
        }
        let reply: Value = serde_json::from_str(&line).map_err(|e| Error::Protocol(format!("hello reply: {e}")))?;
        if let Some(err) = reply.get("error") {
            return Err(Error::from_rpc(err));
        }
        let hello: HelloResult =
            serde_json::from_value(reply["result"].clone()).map_err(|e| Error::Protocol(format!("hello result: {e}")))?;
        if hello.generation != GENERATION {
            return Err(Error::Protocol(format!("core speaks generation {}, this client {GENERATION}", hello.generation)));
        }
        if !hello.framed {
            return Err(Error::Protocol("core refused framed mode".into()));
        }
        sock.set_read_timeout(None)?;
        let inner = Arc::new(Inner {
            out: Mutex::new(w),
            pending: Default::default(),
            streams: Default::default(),
            orphans: Default::default(),
            next_id: AtomicU64::new(1),
            closed: AtomicBool::new(false),
        });
        let reader_inner = inner.clone();
        std::thread::Builder::new()
            .name("hc-reader".into())
            .spawn(move || read_loop(&reader_inner, reader))
            .map_err(|e| Error::Io(e.to_string()))?;
        Ok(Client { inner, hello: Arc::new(hello) })
    }

    pub fn hello(&self) -> &HelloResult {
        &self.hello
    }

    pub fn is_closed(&self) -> bool {
        self.inner.closed.load(Ordering::Acquire)
    }

    /// A JSON-RPC call on channel 0.
    pub fn call<T: DeserializeOwned>(&self, method: &str, params: impl Serialize) -> Result<T, Error> {
        self.call_timeout(method, params, DEFAULT_TIMEOUT)
    }

    pub fn call_timeout<T: DeserializeOwned>(&self, method: &str, params: impl Serialize, timeout: Duration) -> Result<T, Error> {
        let value = self.call_value(method, serde_json::to_value(params).map_err(|e| Error::Protocol(e.to_string()))?, timeout)?;
        serde_json::from_value(value).map_err(|e| Error::Protocol(format!("{method} result: {e}")))
    }

    fn call_value(&self, method: &str, params: Value, timeout: Duration) -> Reply {
        if self.is_closed() {
            return Err(Error::Closed);
        }
        let id = self.inner.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        self.inner.pending.lock().unwrap().insert(id, tx);
        let msg = json!({"jsonrpc":"2.0","id":id,"method":method,"params":params});
        if let Err(e) = self.send(0, Kind::Data, msg.to_string().as_bytes()) {
            self.inner.pending.lock().unwrap().remove(&id);
            return Err(e);
        }
        match rx.recv_timeout(timeout) {
            Ok(reply) => reply,
            Err(RecvTimeoutError::Timeout) => {
                self.inner.pending.lock().unwrap().remove(&id);
                Err(Error::Timeout)
            }
            Err(RecvTimeoutError::Disconnected) => Err(Error::Closed),
        }
    }

    fn send(&self, channel: u32, kind: Kind, payload: &[u8]) -> Result<(), Error> {
        if self.is_closed() {
            return Err(Error::Closed);
        }
        frame::write(&mut *self.inner.out.lock().unwrap(), channel, kind, payload).map_err(Error::from)
    }

    /// Calls `method`, whose reply names a stream `channel`, and returns both.
    fn open_stream(&self, method: &str, params: Value) -> Result<(Value, Stream), Error> {
        let result = self.call_value(method, params, DEFAULT_TIMEOUT)?;
        let ch = result["channel"].as_u64().ok_or_else(|| Error::Protocol(format!("{method}: no channel in reply")))? as u32;
        let (tx, rx) = channel();
        {
            let mut streams = self.inner.streams.lock().unwrap();
            for m in self.inner.orphans.lock().unwrap().remove(&ch).unwrap_or_default() {
                let _ = tx.send(m);
            }
            streams.insert(ch, tx);
        }
        Ok((result, Stream { client: self.clone(), channel: ch, rx, done: false, parked: None }))
    }

    /// `events.subscribe`: a snapshot plus the stream its changes arrive on.
    pub fn subscribe(&self, filter: Value) -> Result<(SubscribeResult, EventStream), Error> {
        let (result, stream) = self.open_stream("events.subscribe", filter)?;
        let snap: SubscribeResult = serde_json::from_value(result).map_err(|e| Error::Protocol(format!("events.subscribe: {e}")))?;
        Ok((snap, EventStream { stream, buf: Vec::new() }))
    }

    /// `terminal.attach`: first paint, then live output; keys go back on the same channel.
    pub fn attach(&self, params: &AttachParams) -> Result<Attachment, Error> {
        let (result, stream) = self.open_stream("terminal.attach", serde_json::to_value(params).unwrap())?;
        let info: AttachResult = serde_json::from_value(result).map_err(|e| Error::Protocol(format!("terminal.attach: {e}")))?;
        // Kind 6 needs both the hello feature and the attach confirmation.
        let automatic_input = info.automatic_input && self.hello.has_feature("automatic_input");
        Ok(Attachment { stream, info, automatic_input })
    }
}

fn read_loop(inner: &Inner, mut r: BufReader<UnixStream>) {
    while let Ok(Some(f)) = frame::read(&mut r) {
        if f.channel == 0 {
            if f.kind != Kind::Data as u8 {
                continue;
            }
            let Ok(msg) = serde_json::from_slice::<Value>(&f.payload) else { continue };
            if let Some(id) = msg.get("id").and_then(Value::as_u64)
                && let Some(tx) = inner.pending.lock().unwrap().remove(&id)
            {
                let _ = tx.send(match msg.get("error") {
                    Some(e) => Err(Error::from_rpc(e)),
                    None => Ok(msg.get("result").cloned().unwrap_or(Value::Null)),
                });
            }
            continue;
        }
        let m = match Kind::from_u8(f.kind) {
            Some(Kind::Data) => StreamMsg::Data(f.payload),
            Some(Kind::Resize) if f.payload.len() >= 4 => StreamMsg::Resize {
                cols: u16::from_le_bytes([f.payload[0], f.payload[1]]),
                rows: u16::from_le_bytes([f.payload[2], f.payload[3]]),
            },
            Some(Kind::Close) => StreamMsg::Closed(serde_json::from_slice(&f.payload).ok()),
            _ => continue, // unknown kinds are skipped, never fatal
        };
        let closing = matches!(m, StreamMsg::Closed(_));
        let mut streams = inner.streams.lock().unwrap();
        match streams.get(&f.channel) {
            Some(tx) => {
                let _ = tx.send(m);
            }
            None => inner.orphans.lock().unwrap().entry(f.channel).or_default().push(m),
        }
        if closing {
            streams.remove(&f.channel);
        }
    }
    inner.closed.store(true, Ordering::Release);
    for (_, tx) in inner.pending.lock().unwrap().drain() {
        let _ = tx.send(Err(Error::Closed));
    }
    for (_, tx) in inner.streams.lock().unwrap().drain() {
        let _ = tx.send(StreamMsg::Closed(None));
    }
}

/// A stream channel. Dropping it detaches (sends CLOSE) unless the core closed it.
pub struct Stream {
    client: Client,
    channel: u32,
    rx: Receiver<StreamMsg>,
    done: bool,
    /// After `take_receiver`: keeps the placeholder channel open, so this
    /// stream doesn't read "disconnected" and skip its CLOSE on drop.
    parked: Option<Sender<StreamMsg>>,
}

impl Stream {
    pub fn channel(&self) -> u32 {
        self.channel
    }

    fn note(&mut self, m: &StreamMsg) {
        if matches!(m, StreamMsg::Closed(_)) {
            self.done = true;
        }
    }

    pub fn try_recv(&mut self) -> Option<StreamMsg> {
        match self.rx.try_recv() {
            Ok(m) => {
                self.note(&m);
                Some(m)
            }
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) if !self.done => {
                self.done = true;
                Some(StreamMsg::Closed(None))
            }
            Err(TryRecvError::Disconnected) => None,
        }
    }

    pub fn recv_timeout(&mut self, timeout: Duration) -> Option<StreamMsg> {
        match self.rx.recv_timeout(timeout) {
            Ok(m) => {
                self.note(&m);
                Some(m)
            }
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) if !self.done => {
                self.done = true;
                Some(StreamMsg::Closed(None))
            }
            Err(RecvTimeoutError::Disconnected) => None,
        }
    }

    pub fn is_closed(&self) -> bool {
        self.done
    }

    /// Hands the incoming side to someone else (e.g. a thread that blocks on it
    /// and wakes a UI). This `Stream` keeps the sending side: input, credit, and
    /// CLOSE when dropped. Afterwards its own `recv` methods return nothing.
    pub fn take_receiver(&mut self) -> Receiver<StreamMsg> {
        let (tx, placeholder) = channel();
        self.parked = Some(tx);
        std::mem::replace(&mut self.rx, placeholder)
    }

    /// Tells the core we consumed `bytes` of DATA, so it may send more.
    pub fn credit(&self, bytes: usize) -> Result<(), Error> {
        self.client.send(self.channel, Kind::Credit, &(bytes as u32).to_le_bytes())
    }

    fn send(&self, kind: Kind, payload: &[u8]) -> Result<(), Error> {
        self.client.send(self.channel, kind, payload)
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.send(Kind::Close, &[]);
        }
        self.client.inner.streams.lock().unwrap().remove(&self.channel);
    }
}

/// An attached terminal.
pub struct Attachment {
    pub stream: Stream,
    pub info: AttachResult,
    automatic_input: bool,
}

impl Attachment {
    /// Human input: keys, pastes. Only meaningful when not attached with `observe`.
    pub fn input(&self, bytes: &[u8]) -> Result<(), Error> {
        self.stream.send(Kind::Data, bytes)
    }

    /// Replies the emulator generates itself (query answers). Tagged so the
    /// core doesn't treat them as human activity; plain DATA when the path
    /// didn't negotiate kind 6 (sending kind 6 unnegotiated would lose input).
    pub fn automatic_input(&self, bytes: &[u8]) -> Result<(), Error> {
        let kind = if self.automatic_input { Kind::AutomaticInput } else { Kind::Data };
        self.stream.send(kind, bytes)
    }

    pub fn resize(&self, cols: u16, rows: u16) -> Result<(), Error> {
        let mut p = [0u8; 4];
        p[0..2].copy_from_slice(&cols.to_le_bytes());
        p[2..4].copy_from_slice(&rows.to_le_bytes());
        self.stream.send(Kind::Resize, &p)
    }

    pub fn focus(&self, focused: bool) -> Result<(), Error> {
        self.stream.send(Kind::Focus, &[focused as u8])
    }

    pub fn facts(&self, display: &Display) -> Result<(), Error> {
        self.stream.send(Kind::Facts, serde_json::to_string(display).unwrap().as_bytes())
    }
}

/// One message from an event subscription.
#[derive(Debug, Clone, PartialEq)]
pub enum EventMsg {
    Event {
        seq: u64,
        kind: String,
        terminal: String,
        data: Value,
    },
    Heartbeat {
        seq: u64,
    },
    /// The subscriber fell behind: a fresh snapshot; drop events at or below `seq`.
    Missed {
        seq: u64,
        terminals: Vec<crate::types::Terminal>,
    },
    /// The subscription ended (connection lost or closed by the core).
    Closed,
}

/// Event notifications arrive as JSON lines on the channel, split arbitrarily across frames.
pub struct EventStream {
    stream: Stream,
    buf: Vec<u8>,
}

impl EventStream {
    /// Next message, waiting up to `timeout`. Credits consumed bytes as it goes.
    pub fn recv_timeout(&mut self, timeout: Duration) -> Option<EventMsg> {
        loop {
            if let Some(m) = self.take_line() {
                return Some(m);
            }
            match self.stream.recv_timeout(timeout)? {
                StreamMsg::Data(d) => {
                    let _ = self.stream.credit(d.len());
                    self.buf.extend_from_slice(&d);
                }
                StreamMsg::Closed(_) => return Some(EventMsg::Closed),
                StreamMsg::Resize { .. } => {}
            }
        }
    }

    pub fn try_recv(&mut self) -> Option<EventMsg> {
        loop {
            if let Some(m) = self.take_line() {
                return Some(m);
            }
            match self.stream.try_recv()? {
                StreamMsg::Data(d) => {
                    let _ = self.stream.credit(d.len());
                    self.buf.extend_from_slice(&d);
                }
                StreamMsg::Closed(_) => return Some(EventMsg::Closed),
                StreamMsg::Resize { .. } => {}
            }
        }
    }

    fn take_line(&mut self) -> Option<EventMsg> {
        loop {
            let nl = self.buf.iter().position(|&b| b == b'\n')?;
            let line: Vec<u8> = self.buf.drain(..=nl).collect();
            if let Some(m) = parse_event_line(&line) {
                return Some(m);
            }
        }
    }
}

pub(crate) fn parse_event_line(line: &[u8]) -> Option<EventMsg> {
    let v: Value = serde_json::from_slice(line).ok()?;
    let p = &v["params"];
    let seq = p["seq"].as_u64()?;
    match v["method"].as_str()? {
        "event" => Some(EventMsg::Event {
            seq,
            kind: p["type"].as_str()?.to_string(),
            terminal: p["terminal"].as_str().unwrap_or("").to_string(),
            data: p["data"].clone(),
        }),
        "heartbeat" => Some(EventMsg::Heartbeat { seq }),
        "missed" => Some(EventMsg::Missed { seq, terminals: serde_json::from_value(p["terminals"].clone()).ok()? }),
        _ => None,
    }
}
