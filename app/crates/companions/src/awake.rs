//! Ubermode's power assertion: while any companion in Ubermode is on the field, `caffeinate` keeps the
//! Mac from sleeping (`-i` idle sleep, `-s` system sleep on mains power; the display may still dim).
//! `-w` ties it to this app's process, so it ends with the app even after a crash.

use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// After caffeinate failed to start, the next try waits this long.
const RETRY: Duration = Duration::from_secs(30);

#[derive(Default)]
pub(crate) struct Awake {
    child: Option<Child>,
    /// Why holding last failed (no caffeinate), and when: toasted once, retried after `RETRY`.
    pub error: Option<String>,
    failed_at: Option<Instant>,
}

impl Awake {
    pub fn held(&self) -> bool {
        self.child.is_some()
    }
    /// The caffeinate process (self-test).
    pub fn pid(&self) -> Option<u32> {
        self.child.as_ref().map(Child::id)
    }

    /// Holds the assertion while `on`, releases it otherwise; cheap when nothing changes.
    pub fn hold(&mut self, on: bool) {
        // A caffeinate that died (killed from outside) is started again.
        if let Some(c) = &mut self.child
            && !matches!(c.try_wait(), Ok(None))
        {
            self.child = None;
        }
        match (on, self.child.is_some()) {
            (true, false) if self.failed_at.is_none_or(|t| t.elapsed() >= RETRY) => {
                let spawned = Command::new("/usr/bin/caffeinate")
                    .args(["-i", "-s", "-w", &std::process::id().to_string()])
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn();
                match spawned {
                    Ok(c) => {
                        self.child = Some(c);
                        self.error = None;
                        self.failed_at = None;
                    }
                    Err(e) => {
                        self.error = Some(format!("caffeinate: {e}"));
                        self.failed_at = Some(Instant::now());
                    }
                }
            }
            (false, true) => self.release(),
            _ => {}
        }
    }

    fn release(&mut self) {
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.release();
    }
}

impl crate::Main {
    /// The Ubermode sessions on the field now; holds or releases the Mac's sleep to match. A session is
    /// forgotten once its terminal runs another one (a companion missing for a moment keeps Ubermode).
    pub(crate) fn sync_uber(&mut self, cx: &mut gpui::Context<Self>) -> std::collections::HashSet<String> {
        let members = self.hub.read(cx).members();
        let keys: std::collections::HashSet<String> = members.iter().map(companion_hub::world::Member::key).collect();
        let replaced = |k: &String| {
            k.rsplit_once(':').is_some_and(|(terminal, spawn)| members.iter().any(|m| m.terminal == terminal && m.spawn != spawn))
        };
        if self.settings.uber.iter().any(replaced) {
            self.settings.uber.retain(|k| !replaced(k));
            self.apply_settings(cx);
        }
        let live: std::collections::HashSet<String> = self.settings.uber.iter().filter(|k| keys.contains(*k)).cloned().collect();
        let had_error = self.awake.error.is_some();
        self.awake.hold(!live.is_empty());
        if let (false, Some(e)) = (had_error, &self.awake.error) {
            self.toasts.push(("Ubermode".into(), format!("Could not keep the Mac awake: {e}")));
        }
        live
    }

    /// Ubermode on or off for the session `key` (`terminal:spawn`).
    pub(crate) fn toggle_uber(&mut self, key: &str, cx: &mut gpui::Context<Self>) {
        if !self.settings.uber.remove(key) {
            self.settings.uber.insert(key.to_owned());
        }
        self.apply_settings(cx);
    }
}
