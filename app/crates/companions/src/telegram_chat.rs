//! Ordinary chat from Telegram: a plain-text reply joins its waifu's chat queue, for the exact session it
//! was written to, and is sent when the waifu is at rest, as a routine's message is. What goes back is the
//! final answer of the turn that message started, and only that (`chat::telegram`). Nothing here answers a
//! permission or a question, runs a command, or types into a terminal directly.
use crate::Main;
use companion_state::telegram::{Reply, Response};
use companion_state::workspace_view::TelegramPrompt;
use gpui::{Context, Window};

/// Telegram's own limit is 4096 characters; a prompt longer than this was not typed on a phone.
const MAX_CHARS: usize = 4000;

/// The text as it is sent, when it is an ordinary chat message: words, not a command or terminal keys.
fn plain(text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("An empty message is not sent.".into());
    }
    if text.chars().count() > MAX_CHARS {
        return Err(format!("Too long to send from Telegram: at most {MAX_CHARS} characters."));
    }
    if companion_chat::extras::local_command(text) {
        return Err("Commands are not sent from Telegram: only ordinary messages.".into());
    }
    // Escape, Ctrl keys, carriage returns and tabs would act on the terminal rather than be read.
    if text.chars().any(|c| c.is_control() && c != '\n') {
        return Err("The message has terminal control characters, which are not sent.".into());
    }
    Ok(text.to_string())
}

impl Main {
    /// Queues a plain-text reply from Telegram for the waifu it names, or says why not. The bridge has
    /// checked the signal and that the project is shared; this checks that the exact session is still on
    /// the field and can take an ordinary message.
    pub(crate) fn telegram_reply(&mut self, reply: Reply, window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let text = plain(&reply.text)?;
        let target = &reply.route.target;
        if self.core.read(cx).client.is_none() {
            return Err(companion_hub::copy::NOT_CONNECTED.into());
        }
        let member = self
            .hub_members
            .iter()
            .find(|m| !m.terminal.contains('/') && m.terminal == target.terminal && m.spawn == target.spawn && m.project == target.project)
            .cloned()
            .ok_or("That waifu's session is no longer on the field.")?;
        let open = self.chat(&member.terminal);
        let view = open.clone().unwrap_or_else(|| {
            let view = self.make_chat(&member, window, cx);
            view.update(cx, |v, cx| v.sync_local_draft(window, cx));
            view
        });
        let prompt = TelegramPrompt { route: reply.route.clone(), spawn: member.spawn.clone(), queued_ms: crate::chat::now_ms() };
        view.update(cx, |v, cx| v.queue_telegram(text, prompt, cx))?;
        // A chat out of view is kept while its queue waits, as for a routine's message.
        if open.is_none() && !self.queued_chats.iter().any(|(t, _)| *t == member.terminal) {
            self.queued_chats.push((member.terminal.clone(), view));
        }
        cx.notify();
        Ok(())
    }

    /// The answers and outcomes for Telegram prompts since the last call, each once.
    pub(crate) fn telegram_responses(&mut self, _cx: &mut Context<Self>) -> Vec<Response> {
        crate::chat::telegram::drain()
    }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn only_ordinary_text_is_sent() {
        assert_eq!(plain("  run the tests\nthen push  ").unwrap(), "run the tests\nthen push");
        for refused in ["", "   ", "/compact", " /model opus", "!rm -rf x", "go\u{1b}[A", "ye\rs", "a\tb"] {
            assert!(plain(refused).is_err(), "{refused:?}");
        }
        assert!(plain(&"x".repeat(4001)).is_err());
    }
}
