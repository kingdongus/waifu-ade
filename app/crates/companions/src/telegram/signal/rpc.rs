//! One isolated signal-cli process. No network listener, no shared Signal Desktop
//! data and no phone numbers, link URIs or message contents on the command line.
use super::{Epoch, Result};
use companion_state::signal::Device;
use companion_state::telegram_bot::Messenger;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const STOPPED: &str = "The Signal helper stopped. Check signal-cli and the linked device.";
const INSTALL: &str = "Install signal-cli with Homebrew, then try linking again.";

fn executable(root: &Path) -> Result<PathBuf> {
    if crate::SELFTEST.load(std::sync::atomic::Ordering::Relaxed) {
        #[cfg(feature = "selftest")]
        if let (Some(socket), Some(binary)) = (std::env::var_os("HC_SOCKET"), std::env::var_os("WAIFU_TEST_SIGNAL_CLI"))
            && Path::new(&socket).parent() == root.parent().and_then(Path::parent)
        {
            return Ok(binary.into());
        }
        let _ = root;
        return Err("Signal is disabled in this test.".into());
    }
    ["/opt/homebrew/bin/signal-cli", "/usr/local/bin/signal-cli"]
        .into_iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
        .ok_or_else(|| INSTALL.into())
}

pub(super) struct Rpc {
    child: Child,
    rx: mpsc::Receiver<Value>,
    pub pending: VecDeque<Value>,
    next: u64,
    pub epoch: Epoch,
}

impl Drop for Rpc {
    fn drop(&mut self) {
        drop(self.child.stdin.take());
        for _ in 0..10 {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Rpc {
    pub fn spawn(root: &Path, epoch: &Epoch) -> Result<Self> {
        let mut child = Command::new(executable(root)?)
            .arg("--data-dir")
            .arg(root.join("device"))
            .args(["jsonRpc", "--ignore-attachments", "--ignore-stories", "--ignore-avatars", "--ignore-stickers"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| INSTALL)?;
        let stdout = child.stdout.take().ok_or(STOPPED)?;
        let (tx, rx) = mpsc::sync_channel(128);
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(std::result::Result::ok) {
                if let Ok(packet) = serde_json::from_str::<Value>(&line)
                    && tx.send(packet).is_err()
                {
                    break;
                }
            }
        });
        Ok(Self { child, rx, pending: VecDeque::new(), epoch: epoch.clone(), next: 0 })
    }

    fn receive(&mut self, timeout: Duration) -> Result<Option<Value>> {
        match self.rx.recv_timeout(timeout) {
            Ok(msg) => Ok(Some(msg)),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(STOPPED.into()),
            Err(mpsc::RecvTimeoutError::Timeout) => Ok(None),
        }
    }

    fn enqueue(&mut self, msg: Value) {
        if self.pending.len() < 128 && msg["method"] == "receive" && msg["params"]["envelope"]["dataMessage"].is_object() {
            self.pending.push_back(msg);
        }
    }

    pub fn poll(&mut self) -> Result<()> {
        for _ in 0..64 {
            if self.pending.len() >= 128 {
                break;
            }
            let Some(msg) = self.receive(Duration::ZERO)? else { break };
            self.enqueue(msg);
        }
        Ok(())
    }

    pub fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        if self.epoch.cancelled() {
            return Err("Signal settings changed.".into());
        }
        self.next += 1;
        let req = json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params});
        let input = self.child.stdin.as_mut().ok_or(STOPPED)?;
        writeln!(input, "{req}").and_then(|_| input.flush()).map_err(|_| STOPPED)?;
        let end = Instant::now() + Duration::from_secs(if method == "finishLink" { 120 } else { 30 });
        while Instant::now() < end && !self.epoch.cancelled() {
            let Some(mut msg) = self.receive(Duration::from_millis(100))? else { continue };
            if msg["id"] != self.next {
                self.enqueue(msg);
                continue;
            }
            if !msg["error"].is_null() || msg["result"].is_null() {
                return Err(match method {
                    "finishLink" | "startLink" => "Could not link the device. Request a new QR code and scan it on the dedicated phone.",
                    "send" => "Signal could not deliver a message. Check the account, connection and safety number.",
                    _ => STOPPED,
                }
                .into());
            }
            return Ok(msg["result"].take());
        }
        Err("Signal request timed out or was cancelled.".into())
    }
}

pub(super) struct Transport<'a> {
    pub rpc: &'a mut Rpc,
    pub device: &'a Device,
    pub owner: &'a str,
    pub pairing: i64,
}

impl Transport<'_> {
    fn send(&mut self, account: i64, text: &str, reply: Option<i64>, edit: Option<i64>) -> Result<i64> {
        if account != self.pairing || self.owner.is_empty() || self.owner == self.device.aci {
            return Err("Signal pairing changed.".into());
        }
        let mut params = json!({"account":self.device.account,"recipient":[self.owner],"message":text});
        if let Some(id) = reply {
            params["quoteTimestamp"] = json!(id);
            params["quoteAuthor"] = json!(self.owner);
        }
        if let Some(id) = edit {
            params["editTimestamp"] = json!(id);
        }
        let result = self.rpc.call("send", params)?;
        if !result["results"].as_array().is_some_and(|results| results.iter().any(|r| r["type"] == "SUCCESS")) {
            return Err("Signal delivery failed.".into());
        }
        result["timestamp"].as_i64().filter(|v| *v > 0).ok_or_else(|| "Signal did not confirm delivery.".into())
    }
}

impl Messenger for Transport<'_> {
    fn deliver(&mut self, account: i64, body: &str, reply_to: Option<i64>) -> Result<i64> {
        self.send(account, body, reply_to, None)
    }

    fn resolve(&mut self, account: i64, message: i64, text: &str) -> Result<()> {
        // Old messages may be outside Signal's edit window. Live routing always
        // checks the current snapshot even if a phone still shows the old card.
        let _ = self.send(account, text, None, Some(message));
        Ok(())
    }
}
