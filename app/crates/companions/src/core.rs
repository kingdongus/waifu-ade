//! The connection to herdr-core as a GPUI model: a self-healing session whose
//! events keep a terminal table current. Views observe it.

use gpui::{Context, Task};
use hc_client::endpoint::{ProcessEnv, socket_path};
use hc_client::{Backoff, Change, Client, Session, SessionEvent, Terminal, TerminalTable};
use std::time::Duration;

pub struct Core {
    session: Session,
    pub client: Option<Client>,
    pub table: TerminalTable,
    /// Why we're not connected, while we aren't.
    pub down: Option<String>,
    _pump: Task<()>,
}

impl Core {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let session = Session::start(socket_path(&ProcessEnv), Backoff::default());
        let pump = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_millis(50)).await;
                let Ok(()) = this.update(cx, |core, cx| {
                    if core.drain() {
                        cx.notify();
                    }
                }) else {
                    break;
                };
            }
        });
        Core { session, client: None, table: TerminalTable::default(), down: Some("connecting…".into()), _pump: pump }
    }

    /// Applies everything the session delivered; true when anything changed.
    fn drain(&mut self) -> bool {
        let mut changed = false;
        while let Some(ev) = self.session.try_recv() {
            match ev {
                SessionEvent::Connected { client, seq, terminals } => {
                    self.client = Some(client);
                    self.table = TerminalTable::from_snapshot(seq, terminals);
                    self.down = None;
                    changed = true;
                }
                SessionEvent::Event(m) => changed |= self.table.apply(&m) != Change::None,
                SessionEvent::Disconnected(why) => {
                    self.client = None;
                    self.down = Some(why);
                    changed = true;
                }
            }
        }
        changed
    }

    pub fn terminal(&self, address: &str) -> Option<&Terminal> {
        self.table.get(address)
    }

    pub fn companions(&self) -> Vec<Terminal> {
        let mut v: Vec<Terminal> = self.table.companions().cloned().collect();
        v.sort_by_key(|t| t.created_ms);
        v
    }
}
