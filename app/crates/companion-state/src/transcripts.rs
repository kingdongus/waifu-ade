//! The agents' own session files on this machine, for the Archive: Claude Code's transcripts
//! (`~/.claude/projects/<folder>/<session>.jsonl`) and Codex's rollouts
//! (`~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`). Which sessions there are, which companion
//! each one belonged to, a session read for display, and a search through them all.
//!
//! Nothing here writes to those files. Listing reads only each file's head and tail; telling
//! which companion a session was reads whole files once and keeps the answer in a cache.

use crate::StateDir;
use memchr::memmem;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Claude,
    Codex,
    OpenCode,
    Antigravity,
}

impl Agent {
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Codex => "Codex",
            Agent::OpenCode => "OpenCode",
            Agent::Antigravity => "Antigravity",
        }
    }
}

/// The companion a session belonged to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Companion {
    pub character: String,
    pub spawn: String,
    /// Empty when only the worktree's name told us.
    pub terminal: String,
}

/// One session file, as listed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub agent: Agent,
    pub path: PathBuf,
    pub id: String,
    pub cwd: String,
    pub title: String,
    /// First entry's time, ms since the epoch (0: unknown).
    pub started: u64,
    /// The file's last change, ms since the epoch.
    pub updated: u64,
    pub bytes: u64,
    pub companion: Option<Companion>,
}

/// Where the agents keep their sessions.
#[derive(Debug, Clone)]
pub struct Roots {
    pub claude: PathBuf,
    pub codex: PathBuf,
    /// Public companion events, retained independently of chat truncation/GC.
    pub transcripts: PathBuf,
}

impl Roots {
    pub fn discover() -> Roots {
        let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
        let claude = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| home.join(".claude"));
        let codex = std::env::var_os("CODEX_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".codex"));
        Roots { claude: claude.join("projects"), codex, transcripts: StateDir::discover().path().join("transcripts") }
    }
}

struct File {
    agent: Agent,
    path: PathBuf,
    bytes: u64,
    updated: u64,
}

/// Native Claude and Codex files plus public transcripts from companion plugins.
fn session_files(roots: &Roots) -> Vec<File> {
    let mut out = Vec::new();
    let stat = |p: &Path| {
        fs::metadata(p)
            .ok()
            .map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64)))
    };
    for dir in fs::read_dir(&roots.claude).into_iter().flatten().flatten() {
        for f in fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            let path = f.path();
            if path.extension().is_some_and(|e| e == "jsonl")
                && let Some((bytes, updated)) = stat(&path)
            {
                out.push(File { agent: Agent::Claude, path, bytes, updated });
            }
        }
    }
    let mut stack = vec![roots.codex.join("sessions")];
    while let Some(dir) = stack.pop() {
        for f in fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = f.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rollout-") && n.ends_with(".jsonl"))
                && let Some((bytes, updated)) = stat(&path)
            {
                out.push(File { agent: Agent::Codex, path, bytes, updated });
            }
        }
    }
    for (dir, agent) in [("opencode", Agent::OpenCode), ("antigravity", Agent::Antigravity)] {
        for f in fs::read_dir(roots.transcripts.join(dir)).into_iter().flatten().flatten() {
            let path = f.path();
            if path.extension().is_some_and(|e| e == "jsonl")
                && let Some((bytes, updated)) = stat(&path)
            {
                out.push(File { agent, path, bytes, updated });
            }
        }
    }
    out
}

/// Codex's thread names (`session_index.jsonl`: the latest line for a thread wins).
fn codex_titles(roots: &Roots) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in fs::read_to_string(roots.codex.join("session_index.jsonl")).unwrap_or_default().lines() {
        if let Ok(v) = serde_json::from_str::<Value>(line)
            && let (Some(id), Some(name)) = (v["id"].as_str(), v["thread_name"].as_str())
        {
            out.insert(id.to_owned(), name.to_owned());
        }
    }
    out
}

const HEAD: u64 = 512 * 1024;
const TAIL: u64 = 256 * 1024;

/// Whole lines from the file's start and end (a line cut by the window is dropped).
fn head_and_tail(path: &Path, bytes: u64) -> io::Result<(String, String)> {
    let mut f = fs::File::open(path)?;
    let mut head = vec![0; bytes.min(HEAD) as usize];
    f.read_exact(&mut head)?;
    let head = String::from_utf8_lossy(&head);
    let head = if bytes > HEAD { head.rsplit_once('\n').map_or("", |(h, _)| h).to_owned() } else { head.into_owned() };
    if bytes <= HEAD {
        return Ok((head, String::new()));
    }
    let start = bytes.saturating_sub(TAIL).max(HEAD);
    f.seek(SeekFrom::Start(start))?;
    let mut tail = Vec::new();
    f.read_to_end(&mut tail)?;
    let tail = String::from_utf8_lossy(&tail);
    let tail = tail.split_once('\n').map_or("", |(_, t)| t).to_owned();
    Ok((head, tail))
}

/// What the list shows, from the file's head and tail. `None` for a session nobody spoke in.
fn describe(file: &File, titles: &HashMap<String, String>) -> Option<Session> {
    let (head, tail) = head_and_tail(&file.path, file.bytes).ok()?;
    let (mut id, mut cwd, mut started, mut title, mut first_prompt) = (String::new(), String::new(), 0u64, None::<String>, None::<String>);
    let mut companion = None;
    for line in head.lines() {
        let Ok(e) = serde_json::from_str::<Value>(line) else { continue };
        if started == 0
            && let Some(ts) = e["timestamp"].as_str().and_then(parse_time)
        {
            started = ts;
        }
        match file.agent {
            Agent::Claude => {
                if id.is_empty()
                    && let Some(s) = e["sessionId"].as_str()
                {
                    id = s.to_owned();
                }
                if cwd.is_empty()
                    && let Some(s) = e["cwd"].as_str()
                {
                    cwd = s.to_owned();
                }
                if let Some(t) = e["aiTitle"].as_str() {
                    title = Some(t.to_owned());
                }
                if first_prompt.is_none() && e["type"] == "user" && !e["isSidechain"].as_bool().unwrap_or(false) {
                    first_prompt = claude_prompt_text(&e).filter(|t| !is_context(t));
                }
            }
            Agent::Codex => {
                let p = &e["payload"];
                if e["type"] == "session_meta" {
                    id = p["id"].as_str().unwrap_or_default().to_owned();
                    cwd = p["cwd"].as_str().unwrap_or_default().to_owned();
                }
                if first_prompt.is_none() && e["type"] == "response_item" && p["type"] == "message" && p["role"] == "user" {
                    first_prompt = Some(codex_text(p)).filter(|t| !t.trim().is_empty() && !is_context(t));
                }
            }
            Agent::OpenCode | Agent::Antigravity => {
                if e["type"] == "session" && id.is_empty() {
                    id = e["id"].as_str().unwrap_or_default().to_owned();
                    cwd = e["cwd"].as_str().unwrap_or_default().to_owned();
                    started = e["ts"].as_u64().unwrap_or(0);
                    companion = serde_json::from_value(e["companion"].clone()).ok();
                }
                if first_prompt.is_none() && e["type"] == "prompt" {
                    first_prompt = e["text"].as_str().filter(|t| !t.trim().is_empty()).map(str::to_owned);
                }
            }
        }
    }
    if file.agent == Agent::Claude {
        for line in tail.lines().filter(|l| l.contains("\"ai-title\"")) {
            if let Some(t) = serde_json::from_str::<Value>(line).ok().and_then(|e| e["aiTitle"].as_str().map(str::to_owned)) {
                title = Some(t);
            }
        }
    } else if let Some(t) = titles.get(&id) {
        title = Some(t.clone());
    }
    let title = title.or(first_prompt)?;
    if id.is_empty() {
        id = file.path.file_stem()?.to_string_lossy().into_owned();
    }
    Some(Session {
        agent: file.agent,
        path: file.path.clone(),
        id,
        cwd,
        title: one_line(&title, 120),
        started,
        updated: file.updated,
        bytes: file.bytes,
        companion,
    })
}

fn one_line(s: &str, max: usize) -> String {
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() <= max { s } else { s.chars().take(max - 1).collect::<String>() + "…" }
}

/// Text the harness put in the conversation rather than a person: command echoes, reminders, caveats,
/// Codex's environment and instruction blocks.
fn is_context(text: &str) -> bool {
    let t = text.trim_start();
    t.starts_with("<command-")
        || t.starts_with("<local-command")
        || t.starts_with("<system-reminder>")
        || t.starts_with("Caveat:")
        || t.starts_with("<environment_context")
        || t.starts_with("<user_instructions")
        || t.starts_with("<permissions")
        || t.starts_with("<turn_aborted")
        || t.starts_with("# AGENTS.md")
        || t.starts_with("[Request interrupted")
}

/// A Claude user entry's own words (a string, or its text blocks), if it has any.
fn claude_prompt_text(e: &Value) -> Option<String> {
    if e.get("toolUseResult").is_some() {
        return None;
    }
    match &e["message"]["content"] {
        Value::String(s) => Some(s.clone()),
        Value::Array(blocks) => {
            let text: Vec<&str> = blocks.iter().filter(|b| b["type"] == "text").filter_map(|b| b["text"].as_str()).collect();
            (!text.is_empty()).then(|| text.join("\n"))
        }
        _ => None,
    }
    .filter(|t| !t.trim().is_empty())
}

fn codex_text(p: &Value) -> String {
    p["content"].as_array().map_or(String::new(), |c| c.iter().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"))
}

/// `2026-11-11T09:19:49.123Z` (or with an offset) as ms since the epoch.
pub fn parse_time(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[10] != b'T' {
        return None;
    }
    let n = |r: std::ops::Range<usize>| s.get(r)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (n(0..4)?, n(5..7)?, n(8..10)?, n(11..13)?, n(14..16)?, n(17..19)?);
    let mut i = 19;
    let mut ms = 0i64;
    if b.get(i) == Some(&b'.') {
        let digits: String = s[i + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
        i += 1 + digits.len();
        ms = format!("{:0<3}", &digits[..digits.len().min(3)]).parse().ok()?;
    }
    let offset = match b.get(i) {
        Some(b'+') | Some(b'-') => {
            let sign = if b[i] == b'+' { 1 } else { -1 };
            sign * (n(i + 1..i + 3)? * 60 + n(i + 4..i + 6)?)
        }
        _ => 0,
    };
    // Days from civil (Howard Hinnant).
    let (y2, m2) = if mo <= 2 { (y - 1, mo + 9) } else { (y, mo - 3) };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * m2 + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    let t = ((days * 24 + h) * 60 + mi - offset) * 60 + se;
    u64::try_from(t * 1000 + ms).ok()
}

// ---------------------------------------------------------------------------------------------
// Which companion a session was.

/// One companion's chat log (live, or archived when it was dismissed).
#[derive(Debug, Clone)]
pub struct ChatLog {
    pub key: String,
    pub companion: Companion,
    pub agent: Agent,
    pub first: u64,
    pub last: u64,
    /// Snippets of what the companion said, as they appear JSON-escaped in its session file.
    pub needles: Vec<Vec<u8>>,
    /// An archive no longer changes: a session it did not match never will.
    pub archived: bool,
}

/// Every chat log in the state folder.
pub fn chat_logs(state: &StateDir) -> Vec<ChatLog> {
    let mut out = Vec::new();
    for (sub, archived) in [("messages", false), ("archives", true)] {
        for f in fs::read_dir(state.path().join(sub)).into_iter().flatten().flatten() {
            let path = f.path();
            if path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            if let Some(log) = chat_log(&fs::read_to_string(&path).unwrap_or_default(), archived) {
                out.push(log);
            }
        }
    }
    out
}

fn chat_log(text: &str, archived: bool) -> Option<ChatLog> {
    let items: Vec<Value> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let first = items.iter().find(|i| i["character"].is_string() && i["spawn"].is_string())?;
    let agent = match first["agent"].as_str()? {
        "claude" => Agent::Claude,
        "codex" => Agent::Codex,
        "opencode" => Agent::OpenCode,
        "antigravity" => Agent::Antigravity,
        _ => return None,
    };
    let companion = Companion {
        character: first["character"].as_str()?.to_owned(),
        spawn: first["spawn"].as_str()?.to_owned(),
        terminal: first["terminal"].as_str().unwrap_or_default().to_owned(),
    };
    let times: Vec<u64> = items.iter().filter_map(|i| i["ts"].as_u64()).collect();
    let says: Vec<&str> = items.iter().filter(|i| i["kind"] == "say").filter_map(|i| i["raw"].as_str()).collect();
    let mut needles = Vec::new();
    // A few distinctive first lines, spread over the log.
    let picks = [0, says.len() / 2, says.len().saturating_sub(1)];
    for &i in picks.iter().collect::<std::collections::BTreeSet<_>>() {
        let Some(line) = says.get(i).and_then(|s| s.lines().map(str::trim).find(|l| l.chars().count() >= 24)) else { continue };
        let snippet: String = line.chars().take(60).collect();
        let json = serde_json::to_string(&snippet).ok()?;
        needles.push(json.as_bytes()[1..json.len() - 1].to_vec());
    }
    if agent == Agent::Codex {
        let turns: std::collections::BTreeSet<&str> = items.iter().filter_map(|i| i["turn"].as_str()).filter(|t| t.len() >= 24).collect();
        needles.extend(turns.into_iter().take(3).map(|t| t.as_bytes().to_vec()));
    }
    if needles.is_empty() {
        return None;
    }
    Some(ChatLog {
        key: format!("{}-{}", companion.terminal, companion.spawn),
        companion,
        agent,
        first: times.iter().copied().min().unwrap_or(0),
        last: times.iter().copied().max().unwrap_or(0),
        needles,
        archived,
    })
}

/// A companion's worktree is named `<character>-<spawn>` when it was not given a name.
fn from_worktree(cwd: &str, characters: &HashSet<String>) -> Option<Companion> {
    let name = Path::new(cwd).file_name()?.to_str()?;
    let (character, spawn) = name.rsplit_once('-')?;
    (spawn.len() == 8 && spawn.bytes().all(|b| b.is_ascii_hexdigit()) && characters.contains(character)).then(|| Companion {
        character: character.to_owned(),
        spawn: spawn.to_owned(),
        terminal: String::new(),
    })
}

/// A session matches the log whose snippets it holds most of; it must overlap the log in time. One
/// snippet is not enough when there are more: a session that only quotes a companion (reading its
/// log, relaying a message) holds a line or so, the companion's own holds them all.
fn best_log<'a>(bytes: &[u8], logs: &[&'a ChatLog]) -> Option<&'a ChatLog> {
    logs.iter()
        .map(|log| (log, log.needles.iter().filter(|n| memmem::find(bytes, n).is_some()).count()))
        .filter(|(log, hits)| *hits >= log.needles.len().min(2))
        .filter(|(_, hits)| *hits > 0)
        .max_by_key(|(_, hits)| *hits)
        .map(|(log, _)| *log)
}

const SLACK_MS: u64 = 30 * 60_000;

fn overlaps(session: &Session, log: &ChatLog) -> bool {
    log.agent == session.agent
        && log.first <= session.updated.saturating_add(SLACK_MS)
        && (session.started == 0 || log.last.saturating_add(SLACK_MS) >= session.started)
}

#[derive(Default, Serialize, Deserialize)]
struct Cache {
    version: u32,
    entries: BTreeMap<String, CacheEntry>,
}

#[derive(Clone, Serialize, Deserialize)]
struct CacheEntry {
    bytes: u64,
    updated: u64,
    /// `None`: the file has no conversation to list.
    session: Option<Session>,
    /// Archived logs already compared with this file without a match.
    checked: Vec<String>,
}

const CACHE_VERSION: u32 = 1;

/// Every session there is, newest first, each with its companion when we can tell.
/// `cache` keeps what was learned about unchanged files between calls.
pub fn index(roots: &Roots, state: &StateDir, characters: &HashSet<String>, cache: &Path) -> Vec<Session> {
    let mut store: Cache = fs::read_to_string(cache).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if store.version != CACHE_VERSION {
        store = Cache { version: CACHE_VERSION, entries: BTreeMap::new() };
    }
    let titles = codex_titles(roots);
    let logs = chat_logs(state);
    let mut entries = BTreeMap::new();
    for file in session_files(roots) {
        let key = file.path.to_string_lossy().into_owned();
        let mut entry = match store.entries.remove(&key) {
            Some(e) if e.bytes == file.bytes && e.updated == file.updated => e,
            // A grown file keeps its companion; only its description is read again.
            old => {
                let mut session = describe(&file, &titles);
                if let (Some(s), Some(o)) = (session.as_mut(), old.as_ref().and_then(|o| o.session.as_ref())) {
                    s.companion = o.companion.clone();
                }
                CacheEntry { bytes: file.bytes, updated: file.updated, session, checked: old.map(|o| o.checked).unwrap_or_default() }
            }
        };
        if let Some(session) = entry.session.as_mut()
            && session.companion.is_none()
        {
            let candidates: Vec<&ChatLog> = logs.iter().filter(|l| overlaps(session, l) && !entry.checked.contains(&l.key)).collect();
            if !candidates.is_empty()
                && let Ok(bytes) = fs::read(&file.path)
            {
                match best_log(&bytes, &candidates) {
                    Some(log) => session.companion = Some(log.companion.clone()),
                    None => entry.checked.extend(candidates.iter().filter(|l| l.archived).map(|l| l.key.clone())),
                }
            }
            if session.companion.is_none() {
                session.companion = from_worktree(&session.cwd, characters);
            }
        }
        entries.insert(key, entry);
    }
    store.entries = entries;
    if let Ok(text) = serde_json::to_string(&store) {
        let tmp = cache.with_extension(format!("json.{}.tmp", std::process::id()));
        // The index names the user's sessions and folders: their account's alone.
        let written = std::os::unix::fs::OpenOptionsExt::mode(fs::OpenOptions::new().write(true).create(true).truncate(true), 0o600)
            .open(&tmp)
            .and_then(|mut f| io::Write::write_all(&mut f, text.as_bytes()));
        if written.is_ok() {
            let _ = fs::rename(&tmp, cache);
        }
    }
    let mut out: Vec<Session> = store.entries.into_values().filter_map(|e| e.session).collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.updated));
    out
}

// ---------------------------------------------------------------------------------------------
// One session, read for display.

#[derive(Debug, Clone, PartialEq)]
pub struct ToolCall {
    pub id: String,
    pub name: String,
    /// The gist of the call: a command, a file, a pattern.
    pub detail: String,
    pub output: String,
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Entry {
    /// Someone's prompt; `context` when the harness put it there (shown dimmed).
    Prompt {
        text: String,
        ts: Option<u64>,
        context: bool,
    },
    Reply {
        text: String,
        ts: Option<u64>,
    },
    /// Tool calls in a row, between the words around them.
    Tools(Vec<ToolCall>),
}

impl Entry {
    /// Everything a search may find in the entry.
    pub fn haystack(&self) -> String {
        match self {
            Entry::Prompt { text, .. } | Entry::Reply { text, .. } => text.clone(),
            Entry::Tools(calls) => calls.iter().map(|c| format!("{} {}\n{}", c.name, c.detail, c.output)).collect::<Vec<_>>().join("\n"),
        }
    }
}

const OUTPUT_MAX: usize = 4000;

fn clip(s: &str, max: usize) -> String {
    if s.len() <= max {
        return s.to_owned();
    }
    let mut end = max;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n… ({} more characters)", &s[..end], s.len() - end)
}

/// The session as prompts, replies and runs of tool calls.
pub fn read_session(path: &Path, agent: Agent) -> io::Result<Vec<Entry>> {
    let text = String::from_utf8_lossy(&fs::read(path)?).into_owned();
    Ok(match agent {
        Agent::Claude => claude_entries(&text),
        Agent::Codex => codex_entries(&text),
        Agent::OpenCode | Agent::Antigravity => plugin_entries(&text),
    })
}

fn plugin_entries(text: &str) -> Vec<Entry> {
    let mut out = Builder::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let Ok(e) = serde_json::from_str::<Value>(line) else { continue };
        let id = e["id"].as_str().unwrap_or_default();
        if id.is_empty() || !seen.insert((e["type"].as_str().unwrap_or_default().to_owned(), id.to_owned())) {
            continue;
        }
        let ts = e["ts"].as_u64();
        let text = e["text"].as_str().unwrap_or_default().to_owned();
        match e["type"].as_str() {
            Some("prompt") => out.prompt(text, ts),
            Some("reply") => out.reply(text, ts, false),
            Some("tool") => out.call(ToolCall {
                id: id.to_owned(),
                name: e["tool"].as_str().unwrap_or_default().to_owned(),
                detail: e["summary"].as_str().unwrap_or_default().to_owned(),
                output: e["result"].as_str().unwrap_or_default().to_owned(),
                failed: e["outcome"] == "failed",
            }),
            _ => {}
        }
    }
    out.out
}

struct Builder {
    out: Vec<Entry>,
    calls: HashMap<String, (usize, usize)>,
}

impl Builder {
    fn new() -> Builder {
        Builder { out: Vec::new(), calls: HashMap::new() }
    }
    fn prompt(&mut self, text: String, ts: Option<u64>) {
        let context = is_context(&text);
        self.out.push(Entry::Prompt { text, ts, context });
    }
    /// Text from the same message continues the reply before it.
    fn reply(&mut self, text: String, ts: Option<u64>, joins: bool) {
        if joins && let Some(Entry::Reply { text: prev, .. }) = self.out.last_mut() {
            prev.push_str("\n\n");
            prev.push_str(&text);
            return;
        }
        self.out.push(Entry::Reply { text, ts });
    }
    fn call(&mut self, call: ToolCall) {
        if !matches!(self.out.last(), Some(Entry::Tools(_))) {
            self.out.push(Entry::Tools(Vec::new()));
        }
        let at = self.out.len() - 1;
        if let Some(Entry::Tools(calls)) = self.out.last_mut() {
            self.calls.insert(call.id.clone(), (at, calls.len()));
            calls.push(call);
        }
    }
    fn output(&mut self, id: &str, output: String, failed: bool) {
        if let Some(&(i, j)) = self.calls.get(id)
            && let Some(Entry::Tools(calls)) = self.out.get_mut(i)
        {
            calls[j].output = clip(&output, OUTPUT_MAX);
            calls[j].failed = failed;
        }
    }
}

fn str_field<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| v[*k].as_str()).filter(|s| !s.is_empty())
}

/// The gist of a Claude tool call's input.
fn claude_detail(name: &str, input: &Value) -> String {
    let gist = match name {
        "Bash" => str_field(input, &["command"]),
        "Read" | "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => str_field(input, &["file_path", "notebook_path"]),
        "Grep" | "Glob" => str_field(input, &["pattern"]),
        "WebFetch" => str_field(input, &["url"]),
        "WebSearch" => str_field(input, &["query"]),
        "Agent" | "Task" => str_field(input, &["description", "prompt"]),
        "Skill" => str_field(input, &["skill"]),
        _ => str_field(input, &["command", "file_path", "path", "pattern", "query", "url", "description"]),
    };
    one_line(&gist.map_or_else(|| input.to_string(), str::to_owned), 300)
}

fn result_text(content: &Value) -> String {
    match content {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .map(|p| match p["type"].as_str() {
                Some("text") | Some("input_text") | Some("output_text") => p["text"].as_str().unwrap_or_default().to_owned(),
                Some("image") | Some("input_image") => "[image]".to_owned(),
                _ => String::new(),
            })
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn claude_entries(text: &str) -> Vec<Entry> {
    let mut b = Builder::new();
    let mut last_message = String::new();
    for line in text.lines() {
        // Request blobs and file snapshots hold no conversation and can be megabytes.
        if line.starts_with("{\"type\":\"api-request") || line.starts_with("{\"type\":\"file-history") {
            continue;
        }
        let Ok(e) = serde_json::from_str::<Value>(line) else { continue };
        if e["isSidechain"].as_bool() == Some(true) {
            continue;
        }
        let ts = e["timestamp"].as_str().and_then(parse_time);
        match e["type"].as_str() {
            Some("user") => {
                if let Some(blocks) = e["message"]["content"].as_array() {
                    for r in blocks.iter().filter(|r| r["type"] == "tool_result") {
                        b.output(
                            r["tool_use_id"].as_str().unwrap_or_default(),
                            result_text(&r["content"]),
                            r["is_error"].as_bool() == Some(true),
                        );
                    }
                }
                if let Some(t) = claude_prompt_text(&e) {
                    b.prompt(t, ts);
                }
                last_message.clear();
            }
            Some("assistant") => {
                let id = e["message"]["id"].as_str().unwrap_or_default().to_owned();
                for block in e["message"]["content"].as_array().into_iter().flatten() {
                    match block["type"].as_str() {
                        Some("text") => {
                            let t = block["text"].as_str().unwrap_or_default().trim().to_owned();
                            if !t.is_empty() {
                                b.reply(t, ts, !id.is_empty() && id == last_message);
                            }
                        }
                        Some("tool_use") => {
                            let name = block["name"].as_str().unwrap_or("tool").to_owned();
                            let detail = claude_detail(&name, &block["input"]);
                            b.call(ToolCall {
                                id: block["id"].as_str().unwrap_or_default().to_owned(),
                                name,
                                detail,
                                output: String::new(),
                                failed: false,
                            });
                        }
                        _ => {}
                    }
                }
                last_message = id;
            }
            Some("attachment") => {
                let a = &e["attachment"];
                if a["type"] == "queued_command"
                    && a["origin"]["kind"].as_str().is_none_or(|k| k == "human")
                    && let Some(p) = a["prompt"].as_str()
                {
                    b.prompt(p.to_owned(), ts);
                    last_message.clear();
                }
            }
            _ => {}
        }
    }
    b.out
}

/// The command inside a Codex `exec` call's script (`tools.exec_command({cmd:"…"})`), or its first line.
fn codex_script_gist(input: &str) -> String {
    for key in ["cmd:\"", "\"cmd\":\""] {
        if let Some(at) = input.find(key) {
            let rest = &input[at + key.len() - 1..];
            if let Some(Ok(Value::String(cmd))) = serde_json::Deserializer::from_str(rest).into_iter::<Value>().next() {
                return one_line(&cmd, 300);
            }
        }
    }
    one_line(input.lines().find(|l| !l.trim().is_empty()).unwrap_or_default(), 300)
}

fn codex_entries(text: &str) -> Vec<Entry> {
    let mut b = Builder::new();
    for line in text.lines() {
        let Ok(e) = serde_json::from_str::<Value>(line) else { continue };
        if e["type"] != "response_item" {
            continue;
        }
        let p = &e["payload"];
        let ts = e["timestamp"].as_str().and_then(parse_time);
        match p["type"].as_str() {
            Some("message") => {
                let t = codex_text(p).trim().to_owned();
                if t.is_empty() {
                    continue;
                }
                match p["role"].as_str() {
                    Some("user") => b.prompt(t, ts),
                    Some("assistant") => b.reply(t, ts, false),
                    _ => {}
                }
            }
            Some("function_call") => {
                let args: Value = p["arguments"].as_str().and_then(|a| serde_json::from_str(a).ok()).unwrap_or_default();
                let detail = match &args["cmd"] {
                    Value::String(s) => one_line(s, 300),
                    Value::Array(parts) => one_line(&parts.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" "), 300),
                    _ => one_line(&args.to_string(), 300),
                };
                b.call(ToolCall {
                    id: p["call_id"].as_str().unwrap_or_default().to_owned(),
                    name: p["name"].as_str().unwrap_or("tool").to_owned(),
                    detail,
                    output: String::new(),
                    failed: false,
                });
            }
            Some("custom_tool_call") => b.call(ToolCall {
                id: p["call_id"].as_str().unwrap_or_default().to_owned(),
                name: p["name"].as_str().unwrap_or("tool").to_owned(),
                detail: codex_script_gist(p["input"].as_str().unwrap_or_default()),
                output: String::new(),
                failed: false,
            }),
            Some("function_call_output") | Some("custom_tool_call_output") => {
                let out = match &p["output"] {
                    Value::String(s) => s.clone(),
                    other => result_text(other),
                };
                b.output(p["call_id"].as_str().unwrap_or_default(), out, false);
            }
            _ => {}
        }
    }
    b.out
}

/// "Ran 3 shell commands, read 2 files": what a run of tool calls did, by kind.
pub fn tools_summary(calls: &[ToolCall]) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for c in calls {
        let kind = match c.name.as_str() {
            "Bash" | "bash" | "exec_command" | "shell" | "exec" | "local_shell" => "shell",
            "Read" | "read" => "read",
            "Edit" | "Write" | "edit" | "write" | "MultiEdit" | "NotebookEdit" | "apply_patch" => "edit",
            "Grep" | "Glob" | "WebSearch" | "grep" | "glob" | "websearch" => "search",
            "WebFetch" | "webfetch" => "fetch",
            "Agent" | "Task" | "task" => "agent",
            _ => "tool",
        };
        match counts.iter_mut().find(|(k, _)| *k == kind) {
            Some((_, n)) => *n += 1,
            None => counts.push((kind, 1)),
        }
    }
    let plural = |n: usize, one: &str, many: &str| if n == 1 { format!("1 {one}") } else { format!("{n} {many}") };
    let parts: Vec<String> = counts
        .into_iter()
        .map(|(k, n)| match k {
            "shell" => format!("ran {}", plural(n, "shell command", "shell commands")),
            "read" => format!("read {}", plural(n, "file", "files")),
            "edit" => format!("edited {}", plural(n, "file", "files")),
            "search" => format!("searched {}", if n == 1 { "once".to_owned() } else { format!("{n} times") }),
            "fetch" => format!("fetched {}", plural(n, "page", "pages")),
            "agent" => format!("ran {}", plural(n, "agent", "agents")),
            _ => format!("used {}", plural(n, "tool", "tools")),
        })
        .collect();
    let mut s = parts.join(", ");
    if let Some(first) = s.get(..1) {
        s = first.to_uppercase() + &s[1..];
    }
    s
}

// ---------------------------------------------------------------------------------------------
// Search.

/// The sessions whose files contain `query` (ASCII case folded), as written in the file.
pub fn files_containing(paths: &[PathBuf], query: &str) -> HashSet<PathBuf> {
    let Ok(json) = serde_json::to_string(query.trim()) else { return HashSet::new() };
    let needle = json[1..json.len() - 1].to_ascii_lowercase();
    if needle.is_empty() {
        return HashSet::new();
    }
    let finder = memmem::Finder::new(needle.as_bytes());
    paths
        .iter()
        .filter(|p| {
            fs::read(p).is_ok_and(|mut bytes| {
                bytes.make_ascii_lowercase();
                finder.find(&bytes).is_some()
            })
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn antigravity_archive_finds_the_companion_and_its_replies() {
        let root = std::env::temp_dir().join(format!("antigravity-archive-{}", std::process::id()));
        let roots = Roots { claude: root.join("claude"), codex: root.join("codex"), transcripts: root.join("transcripts") };
        let dir = roots.transcripts.join("antigravity");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("conversation.jsonl"), concat!(
            r#"{"type":"session","id":"conversation","cwd":"/project","ts":100,"companion":{"character":"mina","spawn":"sp1","terminal":"t1"}}"#, "\n",
            r#"{"type":"prompt","id":"u","text":"Which folder?"}"#, "\n",
            r#"{"type":"reply","id":"a","text":"The project root."}"#, "\n",
        )).unwrap();
        let files = session_files(&roots);
        let session = describe(&files[0], &Default::default()).unwrap();
        assert_eq!(session.agent, Agent::Antigravity);
        assert_eq!(session.companion.unwrap().terminal, "t1");
        assert!(matches!(read_session(&session.path,session.agent).unwrap().as_slice(),
            [Entry::Prompt{context:false,..},Entry::Reply{text,..}] if text=="The project root."));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn opencode_archive_keeps_identity_and_public_conversation() {
        let root = std::env::temp_dir().join(format!("opencode-archive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let path = root.join("session.jsonl");
        let text = concat!(
            "{\"type\":\"session\",\"id\":\"s1\",\"cwd\":\"/project\",\"ts\":100,\"companion\":{\"character\":\"mina\",\"spawn\":\"sp1\",\"terminal\":\"t1\"}}\n",
            "{\"type\":\"prompt\",\"id\":\"u1\",\"text\":\"Check the folder\",\"ts\":100}\n",
            "{\"type\":\"tool\",\"id\":\"call1\",\"tool\":\"bash\",\"summary\":\"pwd\",\"outcome\":\"returned\",\"result\":\"/project\"}\n",
            "{\"type\":\"reply\",\"id\":\"r1\",\"text\":\"All done.\",\"ts\":200}\n",
            "{\"type\":\"reply\",\"id\":\"r1\",\"text\":\"All done.\",\"ts\":200}\n",
        );
        std::fs::write(&path, text).unwrap();
        let session = super::describe(
            &super::File { agent: super::Agent::OpenCode, path: path.clone(), bytes: text.len() as u64, updated: 200 },
            &Default::default(),
        )
        .unwrap();
        assert_eq!(session.title, "Check the folder");
        assert_eq!(session.companion.unwrap().character, "mina");
        let entries = super::read_session(&path, super::Agent::OpenCode).unwrap();
        assert_eq!(entries.len(), 3);
        let super::Entry::Tools(calls) = &entries[1] else { panic!("missing tool") };
        assert_eq!(super::tools_summary(calls), "Ran 1 shell command");
        std::fs::remove_dir_all(root).unwrap();
    }
    use super::*;

    fn line(v: Value) -> String {
        v.to_string()
    }

    #[test]
    fn times_parse_with_fractions_and_offsets() {
        assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_time("2026-11-11T09:19:49.307Z"), Some(1_794_388_789_307));
        assert_eq!(parse_time("2026-11-11T10:19:49.307+01:00"), Some(1_794_388_789_307));
        assert_eq!(parse_time("2026-11-11T09:19:49.3Z"), Some(1_794_388_789_300));
        assert_eq!(parse_time("not a time"), None);
    }

    #[test]
    fn claude_sessions_read_as_prompts_replies_and_tool_runs() {
        let text = [
            line(serde_json::json!({"type":"user","timestamp":"2026-11-11T09:00:00Z","message":{"role":"user","content":"fix the build"}})),
            line(serde_json::json!({"type":"user","timestamp":"2026-11-11T09:00:00Z","isMeta":true,"message":{"role":"user","content":"<command-name>/clear</command-name>"}})),
            line(serde_json::json!({"type":"assistant","timestamp":"2026-11-11T09:00:01Z","message":{"id":"m1","content":[{"type":"text","text":"Looking."}]}})),
            line(serde_json::json!({"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"u1","name":"Bash","input":{"command":"cargo build"}}]}})),
            line(serde_json::json!({"type":"assistant","message":{"id":"m1","content":[{"type":"tool_use","id":"u2","name":"Read","input":{"file_path":"/a/b.rs"}}]}})),
            line(serde_json::json!({"type":"user","toolUseResult":{},"message":{"content":[{"type":"tool_result","tool_use_id":"u1","content":"error[E0425]","is_error":true}]}})),
            line(serde_json::json!({"type":"user","toolUseResult":{},"message":{"content":[{"type":"tool_result","tool_use_id":"u2","content":[{"type":"text","text":"fn main() {}"}]}]}})),
            line(serde_json::json!({"type":"assistant","message":{"id":"m2","content":[{"type":"text","text":"Fixed."}]}})),
            line(serde_json::json!({"type":"assistant","message":{"id":"m2","content":[{"type":"text","text":"Tests pass."}]}})),
            line(serde_json::json!({"type":"attachment","timestamp":"2026-11-11T09:01:00Z","attachment":{"type":"queued_command","prompt":"also bump the version","origin":{"kind":"human"}}})),
            line(serde_json::json!({"type":"assistant","isSidechain":true,"message":{"id":"m3","content":[{"type":"text","text":"subagent noise"}]}})),
            "{\"type\":\"api-request-blob\",\"blob\":\"…\"}".to_owned(),
        ]
        .join("\n");
        let entries = claude_entries(&text);
        assert_eq!(entries.len(), 6, "{entries:#?}");
        assert_eq!(entries[0], Entry::Prompt { text: "fix the build".into(), ts: Some(1_794_387_600_000), context: false });
        assert!(matches!(&entries[1], Entry::Prompt { context: true, .. }), "a command echo is context");
        assert!(matches!(&entries[2], Entry::Reply { text, .. } if text == "Looking."));
        let Entry::Tools(calls) = &entries[3] else { panic!("{:?}", entries[3]) };
        assert_eq!((calls[0].detail.as_str(), calls[0].output.as_str(), calls[0].failed), ("cargo build", "error[E0425]", true));
        assert_eq!((calls[1].detail.as_str(), calls[1].output.as_str()), ("/a/b.rs", "fn main() {}"));
        assert_eq!(tools_summary(calls), "Ran 1 shell command, read 1 file");
        assert!(matches!(&entries[4], Entry::Reply { text, .. } if text == "Fixed.\n\nTests pass."), "one message's texts join");
        assert!(matches!(&entries[5], Entry::Prompt { text, .. } if text == "also bump the version"), "a prompt sent mid-turn");
    }

    #[test]
    fn codex_sessions_read_their_scripts_and_skip_injected_context() {
        let item = |payload: Value| line(serde_json::json!({"timestamp":"2026-11-11T09:00:00Z","type":"response_item","payload":payload}));
        let text = [
            line(serde_json::json!({"type":"session_meta","payload":{"id":"abc","cwd":"/p"}})),
            item(serde_json::json!({"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>cwd</environment_context>"}]})),
            item(serde_json::json!({"type":"message","role":"user","content":[{"type":"input_text","text":"check the logs"}]})),
            item(serde_json::json!({"type":"custom_tool_call","call_id":"c1","name":"exec","input":"text(await tools.exec_command({cmd:\"git status --short\",yield_time_ms:1}))"})),
            item(serde_json::json!({"type":"custom_tool_call_output","call_id":"c1","output":[{"type":"input_text","text":"M a.rs"}]})),
            item(serde_json::json!({"type":"function_call","call_id":"c2","name":"exec_command","arguments":"{\"cmd\":\"ls\"}"})),
            item(serde_json::json!({"type":"function_call_output","call_id":"c2","output":"a.rs"})),
            item(serde_json::json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":"One file changed."}]})),
        ]
        .join("\n");
        let entries = codex_entries(&text);
        assert!(matches!(&entries[0], Entry::Prompt { context: true, .. }));
        assert!(matches!(&entries[1], Entry::Prompt { text, context: false, .. } if text == "check the logs"));
        let Entry::Tools(calls) = &entries[2] else { panic!() };
        assert_eq!((calls[0].detail.as_str(), calls[0].output.as_str()), ("git status --short", "M a.rs"));
        assert_eq!((calls[1].detail.as_str(), calls[1].output.as_str()), ("ls", "a.rs"));
        assert_eq!(tools_summary(calls), "Ran 2 shell commands");
        assert!(matches!(&entries[3], Entry::Reply { text, .. } if text == "One file changed."));
    }

    #[test]
    fn sessions_are_listed_titled_and_matched_to_their_companions() {
        let root = std::env::temp_dir().join(format!("transcripts-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let roots = Roots { claude: root.join("claude/projects"), codex: root.join("codex"), transcripts: root.join("transcripts") };
        let state = StateDir::new(root.join("state"));
        // A companion in the main checkout: only its chat log can tell.
        let said = "Round 2 on Vera's \"#32\" is done, with verdict SHIP-WITH-FIXES and two nits.";
        let p = roots.claude.join("-p");
        fs::create_dir_all(&p).unwrap();
        fs::write(
            p.join("s1.jsonl"),
            [
                line(serde_json::json!({"type":"user","sessionId":"s1","cwd":"/p","timestamp":"2026-11-11T09:00:00Z","message":{"content":"review #32"}})),
                line(serde_json::json!({"type":"assistant","message":{"id":"m","content":[{"type":"text","text":said}]}})),
                line(serde_json::json!({"type":"ai-title","aiTitle":"Review Vera's PR"})),
            ]
            .join("\n"),
        )
        .unwrap();
        // Someone else's session, at the same time, quoting one of the companion's lines.
        fs::write(
            p.join("s2.jsonl"),
            [
                line(serde_json::json!({"type":"user","sessionId":"s2","cwd":"/p","timestamp":"2026-11-11T09:00:00Z","message":{"content":"hello"}})),
                line(serde_json::json!({"type":"user","toolUseResult":{},"message":{"content":[{"type":"tool_result","tool_use_id":"x","content":said}]}})),
            ]
            .join("\n"),
        )
        .unwrap();
        // A companion's own worktree.
        let w = roots.claude.join("-wt");
        fs::create_dir_all(&w).unwrap();
        fs::write(w.join("s3.jsonl"), line(serde_json::json!({"type":"user","sessionId":"s3","cwd":"/x/.p-companions/boggi-9620bc40","timestamp":"2026-11-11T09:00:00Z","message":{"content":"hi"}})))
            .unwrap();
        // A Codex thread with a name.
        let day = roots.codex.join("sessions/2026/11/11");
        fs::create_dir_all(&day).unwrap();
        fs::write(day.join("rollout-x.jsonl"), [line(serde_json::json!({"timestamp":"2026-11-11T09:00:00Z","type":"session_meta","payload":{"id":"t1","cwd":"/q"}})), line(serde_json::json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"go"}]}}))].join("\n")).unwrap();
        fs::write(
            roots.codex.join("session_index.jsonl"),
            "{\"id\":\"t1\",\"thread_name\":\"go\"}\n{\"id\":\"t1\",\"thread_name\":\"Check the deploy\"}\n",
        )
        .unwrap();
        fs::create_dir_all(state.path().join("archives")).unwrap();
        let ts = parse_time("2026-11-11T09:05:00Z").unwrap();
        let later = "Both nits are fixed and the branch is pushed for another look.";
        let say = |raw: &str| {
            line(
                serde_json::json!({"v":2,"ts":ts,"terminal":"t2n","character":"miso","agent":"claude","spawn":"abcd1234","kind":"say","raw":raw}),
            )
        };
        fs::write(state.path().join("archives/t2n-abcd1234.jsonl"), [say(said), say(later)].join("\n")).unwrap();
        let s1 = p.join("s1.jsonl");
        let mut text = fs::read_to_string(&s1).unwrap();
        text.push('\n');
        text.push_str(&line(serde_json::json!({"type":"assistant","message":{"id":"m2","content":[{"type":"text","text":later}]}})));
        fs::write(&s1, text).unwrap();
        let characters: HashSet<String> = ["miso", "boggi"].map(String::from).into();
        let cache = root.join("index.json");
        let sessions = index(&roots, &state, &characters, &cache);
        let by_id = |id: &str| sessions.iter().find(|s| s.id == id).unwrap();
        assert_eq!(sessions.len(), 4);
        assert_eq!(by_id("s1").title, "Review Vera's PR");
        assert_eq!(by_id("s1").companion.as_ref().map(|c| (c.character.as_str(), c.terminal.as_str())), Some(("miso", "t2n")));
        assert_eq!(by_id("s2").companion, None, "the same time and a quoted line are not enough");
        assert_eq!(by_id("s2").title, "hello", "untitled: its first prompt");
        assert_eq!(by_id("s3").companion.as_ref().map(|c| c.character.as_str()), Some("boggi"));
        assert_eq!((by_id("t1").agent, by_id("t1").title.as_str()), (Agent::Codex, "Check the deploy"));
        // The cache answers again without the logs (and remembers what did not match).
        fs::remove_dir_all(state.path().join("archives")).unwrap();
        assert_eq!(index(&roots, &state, &characters, &cache), sessions);
        let found = files_containing(&sessions.iter().map(|s| s.path.clone()).collect::<Vec<_>>(), "ship-with-FIXES");
        assert_eq!(found, HashSet::from([by_id("s1").path.clone(), by_id("s2").path.clone()]), "case folded, wherever it was written");
        assert!(files_containing(&[by_id("s3").path.clone()], "ship-with").is_empty());
        assert_eq!(
            files_containing(&[by_id("s1").path.clone()], "Vera's \"#32\""),
            HashSet::from([by_id("s1").path.clone()]),
            "quotes as written"
        );
        let _ = fs::remove_dir_all(&root);
    }
}
