//! A client for herdr-core (`hc`), the terminal runtime Herdr Companions runs on.
//!
//! - [`endpoint::socket_path`]: where the core listens.
//! - [`Client`]: one framed connection; calls, `events.subscribe`, `terminal.attach`.
//! - [`TerminalTable`]: a snapshot kept current by subscription events.
//! - [`Session`]: a connection that reconnects and resubscribes by itself.
//!
//! Written against protocol generation 1, herdr-core 0.1.23
//! (`schema/hc-0.1.23.openrpc.json`, checked by `tests/schema.rs`).

pub mod client;
pub mod endpoint;
pub mod error;
pub mod events;
pub mod frame;
pub mod session;
pub mod types;

pub use client::{Attachment, Client, EventMsg, EventStream, Stream, StreamMsg};
pub use error::Error;
pub use events::{Change, TerminalTable};
pub use session::{Backoff, Session, SessionEvent};
pub use types::{AttachParams, CompanionLabels, Display, ParentRef, Status, Terminal};

/// Every core method this crate calls, checked against the pinned schema.
pub const METHODS_USED: &[&str] = &[
    "hello",
    "events.subscribe",
    "terminal.attach",
    "terminal.list",
    "terminal.get",
    "terminal.send",
    "terminal.run",
    "terminal.kill",
    "terminal.rm",
    "doc.get",
    "doc.set",
];
