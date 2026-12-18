//! How a prompt is shown: transport envelopes removed, pasted-content wrappers
//! unwrapped, attached images split off. The same rules as src/rich.ts `cleanUserText`,
//! `relayMessage`, `imagePrompt` and `splitImagePrompt`, which write what this reads.

use companion_state::{ImageAttachment, Item, ItemKind, Part, Sender};
use fancy_regex::{Captures, Regex};
use serde::Serialize;
use std::sync::LazyLock;

/// JavaScript's `\s`, which differs from `char::is_whitespace` (no U+0085, adds U+FEFF).
pub fn js_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0b}' | '\u{0c}' | '\r' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// The character class of JS `\s`, for building regexes.
const S: &str = r"[\t\n\x0B\x0C\r \xA0\x{1680}\x{2000}-\x{200A}\x{2028}\x{2029}\x{202F}\x{205F}\x{3000}\x{FEFF}]";

pub fn js_trim(s: &str) -> &str {
    s.trim_matches(js_space)
}

pub fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

static PASTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^[ \t]*<pasted_content id="([a-fA-F0-9]+)">[ \t]*\n([\s\S]*?)\n[ \t]*</pasted_content(?: id="\1")?>[ \t]*(?=\n|$)"#)
        .unwrap()
});

/// Removes Claude's matched, line-delimited paste envelopes, never arbitrary tags.
pub fn clean_user_text(text: &str) -> String {
    let normalized = normalize_newlines(text);
    let trimmed = js_trim(&normalized);
    let matches: Vec<Captures> = PASTED.captures_iter(trimmed).filter_map(Result::ok).collect();
    if matches.len() == 1 {
        let m = matches[0].get(0).unwrap();
        if m.start() == 0 && m.end() == trimmed.len() {
            return matches[0][2].to_string();
        }
    }
    PASTED.replace_all(&normalized, "$2").into_owned()
}

#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Relay {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(rename = "sourceName", skip_serializing_if = "Option::is_none")]
    pub source_name: Option<String>,
}

static HC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r#"^{S}*<hc from="((?:[A-Za-z0-9][A-Za-z0-9_.\-]*/)?t[0-9a-z]+)">([\s\S]*)</hc>{S}*$"#)).unwrap());
static CROSS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^{S}*<cross-session-message{S}+([^<>]+)>([\s\S]*)</cross-session-message>{S}*$")).unwrap());
static ATTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r#"([a-z][a-z-]*){S}*={S}*("([^"]*)"|'([^']*)')"#)).unwrap());

/// Whole-message transport envelopes only; ordinary inline markup stays literal.
pub fn relay_message(text: &str) -> Relay {
    if let Ok(Some(hc)) = HC.captures(text) {
        let from = &hc[1];
        if from.len() <= 64 && !from.contains("..") {
            let mut body = hc[2].to_string();
            // Collapse identical nesting an agent may have added itself.
            while let Ok(Some(inner)) = HC.captures(&body) {
                if &inner[1] != from {
                    break;
                }
                body = inner[2].to_string();
            }
            if !body.contains("</hc>") {
                return Relay { text: body, terminal: Some(from.to_string()), ..Default::default() };
            }
        }
    }
    let plain = || Relay { text: text.to_string(), ..Default::default() };
    let Ok(Some(cross)) = CROSS.captures(text) else { return plain() };
    if cross[2].contains("</cross-session-message>") {
        return plain();
    }
    let mut attrs: Vec<(String, String)> = vec![];
    let mut invalid = false;
    let rest = ATTR.replace_all(&cross[1], |c: &Captures| {
        let key = c[1].to_string();
        let value = c.get(3).or(c.get(4)).map_or("", |m| m.as_str()).to_string();
        if attrs.iter().any(|(k, _)| *k == key) {
            invalid = true;
            attrs.retain(|(k, _)| *k != key);
        }
        attrs.push((key, value));
        String::new()
    });
    let get = |k: &str| attrs.iter().find(|(key, _)| key == k).map(|(_, v)| v.clone());
    if invalid || !js_trim(&rest).is_empty() || get("from").is_none() {
        return plain();
    }
    let mut body = cross[2].to_string();
    if let Some(b) = body.strip_prefix("\r\n").or_else(|| body.strip_prefix('\n')) {
        body = b.to_string();
    }
    if let Some(b) = body.strip_suffix("\r\n").or_else(|| body.strip_suffix('\n')) {
        body = b.to_string();
    }
    Relay { text: body, source: get("from"), source_name: get("from-name"), terminal: None }
}

pub const IMAGE_NOTE: &str = "Attached images — open these files to inspect their visual contents:";

pub fn paste_as_file(text: &str) -> bool {
    text.chars().take(8001).count() > 8000 || text.lines().take(101).count() > 100
}

pub fn paste_reference(path: &str, text: &str) -> String {
    format!("Read pasted text ({} lines) from this file:\n{path}", text.lines().count())
}

/// How many images one message may carry. `src/rich.ts` reads sent messages back with the same number.
pub const MAX_IMAGES: usize = 12;
/// A sent message shows its images in rows of this many, each row `IMAGE_ROW_H` tall.
pub const IMAGES_PER_ROW: usize = 4;
pub const IMAGE_ROW_H: f64 = 104.;

/// The height the images of a sent message take in its bubble.
pub fn image_rows_height(images: usize) -> f64 {
    images.div_ceil(IMAGES_PER_ROW) as f64 * IMAGE_ROW_H
}

/// The prompt that carries attached images (plain markdown transport).
pub fn image_prompt(text: &str, images: &[ImageAttachment]) -> String {
    if images.is_empty() {
        return text.to_string();
    }
    let lead = if text.is_empty() { "What does this image show?" } else { text };
    let links: Vec<String> = images
        .iter()
        .map(|a| match a.number {
            Some(n) => format!("![Image #{n}](<{}>)", a.path),
            None => format!("![Attached image](<{}>)", a.path),
        })
        .collect();
    format!("{lead}\n\n{IMAGE_NOTE}\n{}", links.join("\n"))
}

static IMAGE_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^!\[(?:Attached image|Image #([1-9]\d{0,8}))\]\(<(/[^<>\r\n]*/attachments/companion/([a-f0-9-]{36}\.png))>\)$").unwrap()
});

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SplitPrompt {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub attachments: Option<Vec<ImageAttachment>>,
}

/// Only our UUID-named attachment files become image cards. Whitespace after the last one is allowed:
/// a harness can leave a line break there when it unwraps a paste.
pub fn split_image_prompt(raw: &str) -> SplitPrompt {
    let plain = || SplitPrompt { text: raw.to_string(), attachments: None };
    let marker = format!("\n\n{IMAGE_NOTE}\n");
    let Some(at) = raw.rfind(&marker) else { return plain() };
    let mut attachments = vec![];
    for line in raw[at + marker.len()..].trim_end().split('\n') {
        let Ok(Some(m)) = IMAGE_LINE.captures(line) else { return plain() };
        attachments.push(ImageAttachment {
            path: m[2].to_string(),
            preview: format!("attachments/companion/{}", &m[3]),
            width: None,
            height: None,
            number: m.get(1).and_then(|n| n.as_str().parse().ok()),
        });
    }
    if attachments.is_empty() || attachments.len() > MAX_IMAGES {
        return plain();
    }
    SplitPrompt { text: raw[..at].to_string(), attachments: Some(attachments) }
}

static QUESTION_REPLY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^{S}*<send_user_message_question_reply>([\s\S]*)</send_user_message_question_reply>{S}*$")).unwrap()
});

/// Codex records the user's answers to its questions as one message: an envelope around a list of
/// `{{question, answer}}`. The chat shows each question with its answer under it, as a person would write
/// them. Anything that is not wholly such an envelope is left as it is.
pub fn question_reply(text: &str) -> Option<String> {
    let found = QUESTION_REPLY.captures(text).ok()??;
    let replies: Vec<serde_json::Value> = serde_json::from_str(found[1].trim()).ok()?;
    let word =
        |r: &serde_json::Value, key: &str| r.get(key).and_then(|v| v.as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let shown: Vec<String> = replies
        .iter()
        .filter_map(|r| {
            let answer = word(r, "answer")?;
            Some(match word(r, "question") {
                Some(question) => format!("{question}\n→ {answer}"),
                None => format!("→ {answer}"),
            })
        })
        .collect();
    (!shown.is_empty() && shown.len() == replies.len()).then(|| shown.join("\n\n"))
}

/// A prompt as the chat shows it: the
/// envelope's sender attached, the visible text in `raw`/`text`/`parts`.
pub fn display_item(mut it: Item) -> Item {
    if it.kind != ItemKind::You {
        return it;
    }
    let original = it.raw.clone().unwrap_or_else(|| it.text.clone());
    let claude = it.agent == "claude";
    let relay = relay_message(&if claude { clean_user_text(&original) } else { normalize_newlines(&original) });
    let text = if claude { clean_user_text(&relay.text) } else { relay.text.clone() };
    let text = question_reply(&text).unwrap_or(text);
    if it.sender.is_none() {
        it.sender = if let Some(t) = relay.terminal.clone() {
            Some(Sender { terminal: t, character: None, spawn: None, source: None, name: None })
        } else {
            relay.source.clone().map(|s| Sender {
                terminal: s.clone(),
                source: Some(s),
                name: Some(relay.source_name.clone().unwrap_or_else(|| "Another session".into())),
                character: None,
                spawn: None,
            })
        };
    }
    let split = split_image_prompt(&text);
    it.raw = Some(text);
    if let Some(a) = split.attachments {
        it.attachments = Some(a);
    }
    it.parts = vec![Part::Say { s: split.text.clone() }];
    it.text = split.text;
    it
}

#[cfg(test)]
mod paste_tests {
    #[test]
    fn large_pastes_use_files_without_penalizing_multibyte_text() {
        assert!(!super::paste_as_file("Short message\nwith two lines."));
        assert!(!super::paste_as_file(&"🦍".repeat(8000)));
        assert!(super::paste_as_file(&"🦍".repeat(8001)));
        assert!(!super::paste_as_file(&"line\r\n".repeat(100)));
        assert!(super::paste_as_file(&"line\r\n".repeat(101)));
        let reference = super::paste_reference("/tmp/a folder/paste.txt", &"line\n".repeat(101));
        assert_eq!(reference, "Read pasted text (101 lines) from this file:\n/tmp/a folder/paste.txt");
    }
}

#[cfg(test)]
mod question_reply_tests {
    use super::*;

    #[test]
    fn an_answer_to_a_question_reads_as_the_question_and_its_answer() {
        let one = r#"<send_user_message_question_reply>
[{"answer":"Approve","question":"May I read the settings?","questionItemId":"[\"request_user_input_async\",\"call_1\",0]"}]
</send_user_message_question_reply>"#;
        assert_eq!(question_reply(one).as_deref(), Some("May I read the settings?\n→ Approve"));
        let two =
            r#"<send_user_message_question_reply>[{"answer":"Yes","question":"A?"},{"answer":"Later"}]</send_user_message_question_reply>"#;
        assert_eq!(question_reply(two).as_deref(), Some("A?\n→ Yes\n\n→ Later"));
        // Not wholly an envelope, not a list of answers, or an answer missing: shown as written.
        for plain in [
            "see <send_user_message_question_reply>[]</send_user_message_question_reply>",
            "<send_user_message_question_reply>not json</send_user_message_question_reply>",
            "<send_user_message_question_reply>[]</send_user_message_question_reply>",
            r#"<send_user_message_question_reply>[{"question":"A?"}]</send_user_message_question_reply>"#,
        ] {
            assert_eq!(question_reply(plain), None, "{plain}");
        }
    }

    #[test]
    fn up_to_twelve_images_read_back_as_cards() {
        let a = ImageAttachment {
            path: "/a/attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png".into(),
            preview: "attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png".into(),
            width: None,
            height: None,
            number: None,
        };
        let shown = |n: usize| split_image_prompt(&image_prompt("x", &vec![a.clone(); n])).attachments.map(|v| v.len());
        assert_eq!(shown(MAX_IMAGES), Some(12));
        // A numbered image goes as "Image #N", which the text can name, and reads back with its number.
        let numbered = ImageAttachment { number: Some(2), ..a.clone() };
        let sent = image_prompt("Compare [Image #2] with the first.", &[a.clone(), numbered.clone()]);
        assert!(sent.ends_with(&format!("![Attached image](<{}>)\n![Image #2](<{}>)", a.path, a.path)), "{sent}");
        assert_eq!(split_image_prompt(&sent).attachments, Some(vec![a.clone(), numbered]));
        assert_eq!(shown(MAX_IMAGES + 1), None);
        assert_eq!(image_rows_height(1), IMAGE_ROW_H);
        assert_eq!(image_rows_height(4), IMAGE_ROW_H);
        assert_eq!(image_rows_height(5), 2. * IMAGE_ROW_H);
        assert_eq!(image_rows_height(12), 3. * IMAGE_ROW_H);
        assert_eq!(image_rows_height(0), 0.);
    }
}
