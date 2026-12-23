//! Change the running Codex session through its /model picker. Keep terminal I/O
//! off the UI thread and share the composer's send lock with the message queue.
use super::*;
use crate::controls::{self, Tone};
use companion_chat::persistent::Selection;
use hc_client::Client;
use serde_json::Value;

#[derive(Default)]
pub(super) struct Persistent {
    pub(super) changing: bool,
    checked: bool,
    spawn: Option<String>,
    active: bool,
    previous: Option<Selection>,
}

struct Codex {
    client: Client,
    terminal: String,
    spawn: String,
}

type Result<T> = std::result::Result<T, &'static str>;
const CHECK: &str = "Couldn’t confirm the Codex selection. Check /model in the terminal.";
const IDLE: &str = "Wait for Codex to finish and clear any draft in its terminal.";

impl Codex {
    fn screen(&self) -> Result<String> {
        let reply = self.client.call::<Value>("terminal.read", json!({"terminal":self.terminal,"lines":0})).map_err(|_| CHECK)?;
        reply["text"].as_str().map(String::from).ok_or(CHECK)
    }

    fn check_idle(&self) -> Result<()> {
        let t = self.client.call::<hc_client::Terminal>("terminal.get", json!({"terminal":self.terminal})).map_err(|_| CHECK)?;
        if t.is_live()
            && t.companion().is_some_and(|c| c.agent.as_deref() == Some("codex") && c.spawn.as_ref() == Some(&self.spawn))
            && t.status.is_some_and(|s| s.app == "codex" && matches!(s.state.as_str(), "idle" | "done"))
            && !t.records.values().any(|s| s.state == "blocked")
        {
            Ok(())
        } else {
            Err(IDLE)
        }
    }

    fn wait_for<T>(&self, parse: impl Fn(&str) -> Option<T>) -> Result<T> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(2) {
            if let Some(value) = parse(&self.screen()?) {
                return Ok(value);
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        Err(CHECK)
    }

    fn keys(&self, keys: &[&str]) -> Result<()> {
        self.check_idle()?;
        self.client.call::<Value>("terminal.keys", json!({"terminal":self.terminal,"keys":keys})).map_err(|_| CHECK)?;
        Ok(())
    }

    fn switch(&self, active: bool, previous: Option<Selection>) -> Result<Option<Selection>> {
        let current = Selection::idle(&self.screen()?).ok_or(IDLE)?;
        if current.active() != active {
            return Err("Codex changed in the terminal. Check the updated ∞ button and try again.");
        }
        let target = current.target(previous.as_ref());
        // Core's "if: idle" rejects Codex's resting state after a turn ("done").
        // As with a message, use an ordinary send so core still refuses a blocked terminal.
        self.check_idle()?;
        self.client.call::<Value>("terminal.send", json!({"terminal":self.terminal,"text":"/model"})).map_err(|_| IDLE)?;
        for menu in target.menus() {
            let delta = self.wait_for(|s| menu.distance(s))?;
            if delta != 0 {
                self.keys(&vec![if delta < 0 { "up" } else { "down" }; delta.unsigned_abs() as usize])?;
                self.wait_for(|s| menu.distance(s).filter(|n| *n == 0))?;
            }
            self.keys(&[menu.confirm()])?;
        }
        self.wait_for(|s| Selection::idle(s).filter(|choice| *choice == target))?;
        Ok((!active).then_some(current))
    }
}

impl ChatView {
    fn codex(&self, cx: &App) -> Option<Codex> {
        let (_, spawn, agent, live) = self.term_info(cx);
        if !live || agent.as_deref() != Some("codex") {
            return None;
        }
        Some(Codex { client: self.core.read(cx).client.clone()?, terminal: self.terminal.clone(), spawn: spawn? })
    }

    // One read on opening a chat or returning from the terminal or a turn.
    pub(super) fn refresh_persistent(&mut self, cx: &mut Context<Self>) {
        if !self.watched || self.term_open {
            self.persistent.checked = false;
            return;
        }
        let Some(codex) = self.codex(cx) else { return };
        if !self.at_rest(cx) {
            self.persistent.checked = false;
            return;
        }
        if self.persistent.spawn.as_ref() != Some(&codex.spawn) {
            self.persistent = Persistent { spawn: Some(codex.spawn.clone()), ..Default::default() };
        }
        if self.persistent.checked {
            return;
        }
        self.persistent.checked = true;
        let task = cx.background_executor().spawn(async move {
            let choice = codex.screen().ok().and_then(|s| Selection::idle(&s));
            (codex.spawn, choice)
        });
        cx.spawn(async move |this, cx| {
            let (spawn, choice) = task.await;
            let _ = this.update(cx, |v, cx| {
                if v.persistent.checked
                    && v.persistent.spawn.as_ref() == Some(&spawn)
                    && let Some(choice) = choice
                {
                    v.persistent.active = choice.active();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn can_switch(&self, cx: &App) -> bool {
        !self.term_open && self.waiting.is_none() && self.queue.is_empty() && self.at_rest(cx)
    }

    pub(super) fn persistent_button(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let active = self.persistent.active;
        let ready = self.can_switch(cx);
        let hint = if self.persistent.changing {
            "Switching reasoning level…".into()
        } else if !ready {
            "Persistent mode is available when Codex is idle and the terminal is closed.".into()
        } else if active {
            let off = self.persistent.previous.as_ref().map_or_else(|| "Medium".into(), |p| format!("{} {}", p.model, p.effort));
            format!("Turn off Persistent · Return to {off}")
        } else {
            "Use GPT-6.3 Astra Persistent for this session · May use more tokens".into()
        };
        let id = if active { "chat-persistent-on" } else { "chat-persistent-off" };
        controls::flat_toned(id, "∞", if active { Tone::Chosen } else { Tone::Plain })
            .tab_index(0)
            .relative()
            .text_size(px(22.))
            .aria_label(hint.clone())
            .tooltip(move |w, cx| gpui_component::tooltip::Tooltip::new(hint.clone()).build(w, cx))
            .when(!ready, |b| b.opacity(0.55).cursor_default())
            .when(ready, |b| b.on_click(cx.listener(|v, _, window, cx| v.toggle_persistent(window, cx))))
            .children(crate::probe::mark("chat-persistent"))
    }

    fn toggle_persistent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(codex) = self.codex(cx) else { return };
        if !self.can_switch(cx) {
            return;
        }
        self.error = None;
        self.sending = true;
        self.persistent.changing = true;
        self.persistent.checked = false;
        let active = self.persistent.active;
        let previous = self.persistent.previous.clone();
        let task = cx.background_executor().spawn(async move {
            let result = codex.switch(active, previous);
            (codex.terminal, codex.spawn, result)
        });
        cx.spawn_in(window, async move |this, cx| {
            let (terminal, spawn, result) = task.await;
            let _ = this.update_in(cx, |v, window, cx| {
                v.sending = false;
                v.persistent.changing = false;
                cx.notify();
                if v.terminal != terminal || v.term_info(cx).1 != Some(spawn.clone()) {
                    return;
                }
                match result {
                    Ok(previous) => {
                        v.persistent = Persistent { spawn: Some(spawn), active: !active, previous, checked: true, changing: false };
                        v.focus_input(window, cx);
                    }
                    Err(message) => {
                        v.error = Some(message.into());
                        if message == CHECK {
                            v.show_terminal(cx);
                        }
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }
}
