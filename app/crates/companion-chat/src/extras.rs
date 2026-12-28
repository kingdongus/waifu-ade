//! Slash-command completion, file references
//! (src/file-refs.ts), the activity line, and the character roster.

use fancy_regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::LazyLock;

// ---- slash commands ----

const COMMON: &[(&str, &str)] = &[
    ("compact", "Summarize context"),
    ("model", "Choose a model"),
    ("status", "Session information"),
    ("mcp", "MCP connections"),
    ("permissions", "Permission settings"),
    ("plan", "Plan mode"),
    ("resume", "Resume a session"),
    ("rename", "Rename this session"),
    ("diff", "Review changes"),
];
const CLAUDE: &[(&str, &str)] = &[
    ("help", "Available commands"),
    ("usage", "Usage limits"),
    ("cost", "Token costs"),
    ("context", "Context usage"),
    ("clear", "Clear this conversation"),
    ("config", "Settings"),
    ("memory", "Edit memory"),
    ("agents", "Manage agents"),
    ("skills", "Available skills"),
    ("hooks", "Manage hooks"),
    ("doctor", "Check installation"),
    ("export", "Export conversation"),
    ("rewind", "Rewind conversation"),
    ("fast", "Fast mode"),
    ("vim", "Vim input mode"),
];
const CODEX: &[(&str, &str)] = &[
    ("new", "New conversation"),
    ("review", "Review code"),
    ("init", "Create AGENTS.md"),
    ("fork", "Fork this conversation"),
    ("mention", "Attach a file"),
    ("feedback", "Send feedback"),
    ("experimental", "Experimental features"),
    ("statusline", "Configure status line"),
    ("theme", "Choose a theme"),
    ("goal", "Manage a task goal"),
    ("fast", "Fast mode"),
];
const ANTIGRAVITY: &[(&str, &str)] = &[
    ("compact", "Summarize context"),
    ("config", "Settings"),
    ("credits", "Remaining AI credits"),
    ("diff", "Review changes"),
    ("effort", "Choose reasoning effort"),
    ("exit", "Exit Antigravity"),
    ("help", "Available commands"),
    ("hooks", "Inspect active hooks"),
    ("mcp", "MCP connections"),
    ("model", "Choose a model"),
    ("permissions", "Permission settings"),
    ("plan", "Plan mode"),
    ("plugin", "Manage plugins"),
    ("rename", "Rename this session"),
    ("resume", "Resume a conversation"),
];
const OPENCODE: &[(&str, &str)] = &[
    ("connect", "Connect a provider"),
    ("compact", "Summarize context"),
    ("editor", "Open external editor"),
    ("exit", "Exit OpenCode"),
    ("export", "Export conversation"),
    ("help", "Available commands"),
    ("init", "Create AGENTS.md"),
    ("models", "Choose a model"),
    ("new", "New conversation"),
    ("redo", "Redo undone changes"),
    ("sessions", "Resume a session"),
    ("themes", "Choose a theme"),
    ("thinking", "Toggle reasoning display"),
    ("undo", "Undo the last turn"),
    ("update", "Check for updates"),
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SlashCommand {
    pub command: String,
    pub description: String,
    /// One of the user's snippets: chosen, its text is written into the message (`snippets`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub snippet: bool,
}

/// Whether `/name` is a built-in command of any harness: a snippet may not take such a name.
pub fn is_harness_command(name: &str) -> bool {
    [COMMON, CLAUDE, CODEX, OPENCODE, ANTIGRAVITY].iter().any(|list| list.iter().any(|(n, _)| *n == name))
}

/// Commands matching a draft like `/co` (nothing once the draft has a space).
pub fn slash_matches(agent: &str, draft: &str) -> Vec<SlashCommand> {
    let valid = draft.starts_with('/') && draft[1..].chars().all(|c| c.is_ascii_alphabetic() || c == '-');
    let extra = match agent {
        "claude" => CLAUDE,
        "codex" => CODEX,
        "opencode" => OPENCODE,
        "antigravity" => ANTIGRAVITY,
        _ => return vec![],
    };
    if !valid {
        return vec![];
    }
    let mut all: BTreeMap<&str, &str> =
        if matches!(agent, "opencode" | "antigravity") { BTreeMap::new() } else { COMMON.iter().copied().collect() };
    all.extend(extra.iter().copied());
    let lower = draft.to_lowercase();
    // JS sorts with localeCompare; for these lowercase ASCII names that is byte order.
    all.into_iter()
        .map(|(name, d)| SlashCommand { command: format!("/{name}"), description: d.into(), snippet: false })
        .filter(|c| c.command.starts_with(&lower))
        .collect()
}

// ---- file references ----

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRef {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub column: Option<u64>,
    pub label: String,
}

const W: &str = "A-Za-z0-9_"; // JS \w is ASCII

static LOCATION: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?::(\d+)(?::(\d+))?|#L(\d+)(?:C(\d+))?)(?:-L?\d+)?$").unwrap());
static BARE_NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(&format!(r"^(?:[{W} .\-]+\.[a-zA-Z0-9]{{1,15}}|Dockerfile|Makefile|\.[{W}.\-]+|AGENTS\.md)$")).unwrap());
static SCHEME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[a-zA-Z][a-zA-Z0-9+.\-]*:").unwrap());
static EXTENSIONS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\.(?:[cm]?[jt]sx?|json|ya?ml|toml|md|markdown|txt|py|rs|go|css|scss|html?|xml|c|cc|cpp|h|hpp|java|kt|swift|sh|bash|zsh|sql|vue|svelte|lock|png|jpe?g|gif|svg|webp|pdf|csv|log|ipynb|rb|exs?|php|r|cs|fs|clj|dart|proto|ini|cfg|conf)$").unwrap()
});
static DOTFILE_OR_BUILD: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"^(?:Dockerfile|Makefile|\.[{W}.\-]+)$")).unwrap());
static FENCED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\s*(`{3,}|~{3,})[^\n]*\n[\s\S]*?^\s*\1[^\n]*$").unwrap());
static MD_LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?<!!)\[[^\]]+\]\((<[^>]+>|[^\s)]+)(?:\s+"[^"]*")?\)"#).unwrap());
static INLINE_CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`\n]+)`").unwrap());
static URL: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?:https?://|[{W}]+://)[^\s]+")).unwrap());
static BARE_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"(?:^|[\s(])((?:~/|/|\.\.?/)?[{W}.@\-]+(?:/[{W}.@\-]+)*(?::\d+(?::\d+)?|#L\d+(?:C\d+)?)?)(?=$|[\s).,;!?])"))
        .unwrap()
});

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = s.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// 2^53 − 1: JS `Number.isSafeInteger`.
const SAFE: u64 = 9_007_199_254_740_991;

pub fn file_ref(value: &str) -> Option<FileRef> {
    let mut path = value.trim();
    path = path.strip_prefix('<').unwrap_or(path);
    path = path.strip_suffix('>').unwrap_or(path);
    let mut path = path.to_string();
    if path.is_empty() || path.encode_utf16().count() > 4096 || path.chars().any(|c| (c as u32) < 0x20) {
        return None;
    }
    // `get`, not indexing: a path such as `abcdef…` has no character boundary at byte 7.
    if path.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("file://")) {
        let rest = &path[7..];
        let rest = match (rest.get(..9), rest.get(9..)) {
            (Some(host), Some(tail)) if host.eq_ignore_ascii_case("localhost") && tail.starts_with('/') => tail,
            _ => rest,
        };
        if !rest.starts_with('/') {
            return None; // a remote host
        }
        path = percent_decode(rest)?;
    }
    let mut line = None;
    let mut column = None;
    if let Ok(Some(loc)) = LOCATION.captures(&path) {
        let num = |m: Option<fancy_regex::Match>| m.map(|m| m.as_str().parse::<u64>().unwrap_or(u64::MAX));
        line = num(loc.get(1).or(loc.get(3)));
        column = num(loc.get(2).or(loc.get(4)));
        let at = loc.get(0).unwrap().start();
        path.truncate(at);
    }
    if SCHEME.is_match(&path).unwrap_or(false) || path.contains("://") {
        return None;
    }
    if path.is_empty() || path.contains(['?', '#']) || line == Some(0) || line.is_some_and(|l| l > SAFE) || column.is_some_and(|c| c > SAFE)
    {
        return None;
    }
    if !path.contains('/') && !BARE_NAME.is_match(&path).unwrap_or(false) {
        return None;
    }
    let column = column.filter(|&c| c != 0);
    let label = match (line, column) {
        (Some(l), Some(c)) => format!("{path}:{l}:{c}"),
        (Some(l), None) => format!("{path}:{l}"),
        _ => path.clone(),
    };
    Some(FileRef { path, line, column, label })
}

/// Decode Markdown destinations once. Literal paths in code and prose keep their percent signs.
pub fn markdown_file(value: &str) -> Option<FileRef> {
    let value = value.trim().trim_start_matches('<').trim_end_matches('>');
    if value.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("file://")) {
        return file_ref(value);
    }
    if value.starts_with("//") || value.contains("://") {
        return None;
    }
    let decoded = percent_decode(value)?;
    if decoded.starts_with("//") || decoded.contains("://") || decoded.chars().any(char::is_control) {
        return None;
    }
    file_ref(&decoded)
}

/// File paths a reply mentions, in order, at most 30.
pub fn file_references(raw: &str) -> Vec<FileRef> {
    let mut refs: Vec<FileRef> = vec![];
    let mut add = |reference: Option<FileRef>, explicit: bool| {
        let Some(r) = reference else { return };
        let base = r.path.rsplit('/').next().unwrap_or("");
        let plausible = explicit
            || EXTENSIONS.is_match(base).unwrap_or(false)
            || DOTFILE_OR_BUILD.is_match(base).unwrap_or(false)
            || r.path.starts_with('/')
            || r.path.starts_with("~/")
            || r.path.starts_with("./")
            || r.path.starts_with("../")
            || r.path.ends_with('/');
        if plausible && !refs.iter().any(|x| x.label == r.label) && refs.len() < 30 {
            refs.push(r);
        }
    };
    let head: String = raw.chars().take(200_000).collect();
    let text = FENCED.replace_all(&head, "").into_owned();
    let text = MD_LINK
        .replace_all(&text, |c: &fancy_regex::Captures| {
            add(markdown_file(&c[1]), true);
            " ".to_string()
        })
        .into_owned();
    let text = INLINE_CODE
        .replace_all(&text, |c: &fancy_regex::Captures| {
            add(file_ref(&c[1]), false);
            " ".to_string()
        })
        .into_owned();
    let text = URL.replace_all(&text, " ").into_owned();
    for c in BARE_PATH.captures_iter(&text).filter_map(Result::ok) {
        let v = &c[1];
        add(file_ref(v.strip_suffix('.').unwrap_or(v)), false);
    }
    refs
}

// ---- activity line ----

pub fn activity_summary(activity: &[companion_state::ToolActivity]) -> String {
    let mut counts: Vec<(&str, usize)> = vec![];
    for a in activity {
        match counts.iter_mut().find(|(t, _)| *t == a.tool) {
            Some((_, n)) => *n += 1,
            None => counts.push((&a.tool, 1)),
        }
    }
    let failed = activity.iter().filter(|a| a.outcome == "failed").count();
    let tools: Vec<String> = counts.iter().map(|(t, n)| format!("{t} ×{n}")).collect();
    let failed = if failed > 0 { format!(" · {failed} failed") } else { String::new() };
    format!("{}{failed} · double-click reply for tools ▸", tools.join(" · "))
}

// ---- roster (app/assets/roster.json, written by `npm run sprites`) ----

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Character {
    pub name: String,
    /// Nameplate colour, `#RRGGBB`.
    pub plate: String,
    #[serde(default)]
    pub stage: Vec<String>,
    /// Portrait frames this character has (idle, working, ..., talk, blink).
    #[serde(default)]
    pub frames: Vec<String>,
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub font_size: Option<f64>,
    /// Pixel fonts: sizes snap to whole steps so strokes stay even.
    #[serde(default)]
    pub font_step: Option<f64>,
    #[serde(default)]
    pub ligatures: Option<bool>,
    /// Logical walking canvas; large creatures retain their authored scale.
    #[serde(default = "default_walk_size")]
    pub walk_size: f64,
}

fn default_walk_size() -> f64 {
    72.
}

impl Character {
    pub fn has_frame(&self, f: &str) -> bool {
        self.frames.iter().any(|x| x == f)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Roster {
    pub portrait_px: f64,
    pub small_px: f64,
    pub characters: BTreeMap<String, Character>,
}

impl Roster {
    pub fn parse(json: &str) -> Result<Roster, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Adds a pack's characters (companion_state::packs) whose ids are free and returns their ids. A
    /// waifu already here keeps her entry: sessions are keyed by these ids.
    pub fn absorb(&mut self, pack: Roster) -> Vec<String> {
        let mut added = vec![];
        for (id, c) in pack.characters {
            if let std::collections::btree_map::Entry::Vacant(slot) = self.characters.entry(id.clone()) {
                slot.insert(c);
                added.push(id);
            }
        }
        added
    }
}

#[cfg(test)]
mod roster_tests {
    use super::*;

    #[test]
    fn a_pack_adds_waifus_but_never_replaces_one() {
        let roster = |names: &[(&str, &str)]| {
            let characters: serde_json::Map<String, serde_json::Value> =
                names.iter().map(|(id, name)| (id.to_string(), serde_json::json!({ "name": name, "plate": "#ffffff" }))).collect();
            Roster::parse(&serde_json::json!({ "portraitPx": 384, "smallPx": 192, "characters": characters }).to_string()).unwrap()
        };
        let mut base = roster(&[("mina", "Mina")]);
        let added = base.absorb(roster(&[("mina", "Not Mina"), ("astrid", "Astrid")]));
        assert_eq!(added, vec!["astrid".to_string()]);
        assert_eq!(base.characters["mina"].name, "Mina");
        assert_eq!(base.characters["astrid"].name, "Astrid");
    }
}

/// A character's box font and size.
pub fn box_font(ch: Option<&Character>, text_scale: f64) -> (String, f64, bool) {
    let family = ch.and_then(|c| c.font.clone()).unwrap_or_else(|| "PxPlus IBM VGA 8x16".into());
    let mut size = ch.and_then(|c| c.font_size).unwrap_or(16.0) * text_scale;
    if let Some(step) = ch.and_then(|c| c.font_step).filter(|s| *s > 0.0) {
        size = f64::max(step, (size / step).round() * step);
    }
    (family, size, ch.and_then(|c| c.ligatures) != Some(false))
}

/// What is written is a command to the harness itself and not a message to the waifu: a slash command, or a
/// shell command (`! ls`). The harness runs it at once and records no prompt for it, so no reply follows and
/// what it prints shows in the terminal only.
pub fn local_command(draft: &str) -> bool {
    draft.starts_with('/') || draft.starts_with('!')
}

#[cfg(test)]
mod tests {
    #[test]
    fn opencode_commands_use_its_own_names() {
        let commands = super::slash_matches("opencode", "/");
        assert!(commands.iter().any(|c| c.command == "/models"));
        assert!(commands.iter().any(|c| c.command == "/connect"));
        assert!(!commands.iter().any(|c| c.command == "/model" || c.command == "/usage"));
        assert_eq!(super::slash_matches("opencode", "/sess")[0].command, "/sessions");
    }
    use super::file_ref;

    #[test]
    fn multibyte_text_near_the_scheme_is_not_cut_mid_character() {
        // Byte 7 falls inside '…' here, and byte 9 of the rest inside 'é': both once panicked.
        let _ = file_ref("abcdef… more");
        let _ = file_ref("file://localhosé/x");
        let r = file_ref("file://localhost/tmp/a.rs:3").expect("a local file URL");
        assert_eq!(r.line, Some(3));
    }

    #[test]
    fn a_slash_or_a_bang_at_the_start_is_a_command_to_the_harness() {
        assert!(super::local_command("/compact") && super::local_command("! railway ssh") && super::local_command("!ls"));
        assert!(!super::local_command("see /tmp/x") && !super::local_command("wow! nice") && !super::local_command(""));
    }
}
