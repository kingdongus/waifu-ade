//! Everything the bot says, as plain text.

use crate::telegram::{Signal, Target};

/// Telegram allows 4096 UTF-16 units per message; leave room.
const MESSAGE_UNITS: usize = 4000;
/// Parts of one answer; the rest is left to the app.
const MAX_PARTS: usize = 8;
const NOTICE_CHARS: usize = 600;
const LABEL_CHARS: usize = 120;

pub const HELP: &str = "Waifu ADE\n\nReply to a waifu's card or notice to send it a message. Only replies reach a waifu. \
Approvals and harness questions stay on your Mac.\n\n/waifus · shared sessions\n/pending · waiting signals\n/help · instructions";
pub const ONLY_TEXT: &str = "Only plain text messages can be passed on.";
pub const REPLY_HINT: &str = "Reply to a waifu's card or notice to write to it. /waifus lists them.";
pub const UNKNOWN_REPLY: &str = "That message is not one I can route. Reply to a card from /waifus or /pending.";
pub const GONE: &str = "That waifu is no longer there. /waifus shows who is.";
pub const NOT_PENDING: &str = "That is no longer waiting. /pending shows what is.";
pub const CHANGED: &str = "That has changed since. Reply to the newer notice, or see /pending.";
pub const LOCAL_ONLY: &str = "This waits for a decision on your Mac and cannot be answered from here.";
pub const NO_WAIFUS: &str = "No waifus are shared right now.";
pub const NOTHING_PENDING: &str = "Nothing is waiting for you.";

pub fn clip(s: &str, max: usize) -> String {
    let s = s.trim();
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", s[..i].trim_end()),
        None => s.to_string(),
    }
}

pub fn notice(s: &Signal) -> String {
    let how = if s.chat {
        "Reply here to message this waifu."
    } else if matches!(s.target.state.as_str(), "ended" | "error") {
        "Check the Dispatch Hall on your Mac."
    } else {
        "Answer on your Mac."
    };
    let body = s.question_text().map(str::to_owned).unwrap_or_else(|| clip(&s.text, NOTICE_CHARS));
    format!("{}\n{body}\n\n{how}", clip(&s.target.label, LABEL_CHARS))
}

pub fn card(t: &Target, waiting: usize, local: bool) -> String {
    let waiting = if waiting > 0 { format!(" · {waiting} waiting") } else { String::new() };
    let how = if local { "Check the Dispatch Hall on your Mac." } else { "Reply here to message this waifu." };
    format!("{}\n{}{waiting}\n\n{how}", clip(&t.label, LABEL_CHARS), clip(&t.state, 40))
}

pub fn resolved(label: &str, question: Option<&str>) -> String {
    let title = format!("{}\nNo longer waiting.", clip(label, LABEL_CHARS));
    match question {
        Some(text) => format!("{title}\n\n{text}"),
        None => title,
    }
}

pub fn backlog(n: usize) -> String {
    format!("{n} more waiting. /pending lists them.")
}

pub fn page_footer(page: usize, pages: usize, command: &str) -> String {
    let next = if page < pages { format!(" Next: {command} {}", page + 1) } else { format!(" First: {command} 1") };
    format!("Page {page} of {pages}.{next}")
}

fn units(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Splits at paragraph, line, sentence or word ends so each part fits one message.
pub fn split(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        if out.len() == MAX_PARTS - 1 && units(rest) > MESSAGE_UNITS {
            let tail = "\n\n… The rest is in the app.";
            let mut end = 0;
            let mut u = 0;
            for (i, c) in rest.char_indices() {
                if u + c.len_utf16() + units(tail) > MESSAGE_UNITS {
                    break;
                }
                u += c.len_utf16();
                end = i + c.len_utf8();
            }
            out.push(format!("{}{tail}", rest[..end].trim_end()));
            break;
        }
        if units(rest) <= MESSAGE_UNITS {
            out.push(rest.to_string());
            break;
        }
        let mut end = 0;
        let mut u = 0;
        for (i, c) in rest.char_indices() {
            if u + c.len_utf16() > MESSAGE_UNITS {
                break;
            }
            u += c.len_utf16();
            end = i + c.len_utf8();
        }
        let head = &rest[..end];
        let cut =
            ["\n\n", "\n", ". ", " "].iter().find_map(|sep| head.rfind(sep).filter(|&i| i > end / 2).map(|i| i + sep.len())).unwrap_or(end);
        out.push(rest[..cut].trim_end().to_string());
        rest = rest[cut..].trim_start();
    }
    out
}
