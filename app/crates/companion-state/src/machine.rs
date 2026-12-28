//! Where the machine's load goes: processor and memory by session, from the process table, and
//! tokens by session, from what each harness records about its own spending.
//!
//! Everything here reads. The process table comes in as the text of
//! `ps -axo pid=,ppid=,rss=,time=,comm=`; the token counts come from Claude Code's transcripts, Codex's
//! rollouts and, for OpenCode, the usage its plugin reports into the state directory.

use crate::StateDir;
use memchr::memmem;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

/// The columns [`parse_ps`] reads, as arguments to `ps`.
pub const PS_ARGS: [&str; 2] = ["-axo", "pid=,ppid=,rss=,time=,comm="];

/// One process, as the table shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    /// Resident memory, in kibibytes.
    pub rss_kb: u64,
    /// Processor time used since it started, in milliseconds.
    pub cpu_ms: u64,
    /// The program's name: the last part of its path.
    pub name: String,
}

/// `[[days-]hours:]minutes:seconds[.hundredths]`, as `ps` prints processor time.
fn cpu_time(text: &str) -> Option<u64> {
    let (days, rest) = match text.split_once('-') {
        Some((d, rest)) => (d.parse::<u64>().ok()?, rest),
        None => (0, text),
    };
    let mut seconds = 0.0;
    for part in rest.split(':') {
        seconds = seconds * 60.0 + part.parse::<f64>().ok()?;
    }
    Some(days * 86_400_000 + (seconds * 1000.0).round() as u64)
}

/// The process table. Lines that do not read as a process are left out.
pub fn parse_ps(text: &str) -> Vec<Proc> {
    text.lines()
        .filter_map(|line| {
            let mut rest = line.trim_start();
            let mut word = || {
                let end = rest.find(char::is_whitespace)?;
                let (head, tail) = rest.split_at(end);
                rest = tail.trim_start();
                Some(head)
            };
            let (pid, ppid, rss, time) = (word()?.parse().ok()?, word()?.parse().ok()?, word()?.parse().ok()?, cpu_time(word()?)?);
            let path = rest.trim_end();
            // A path is named by its last part (which may hold spaces); a process that gave itself a title
            // ("npm exec …") by the title's first word.
            let name = if path.starts_with('/') { path.rsplit('/').next().unwrap_or(path) } else { path.split(' ').next().unwrap_or("") }
                .to_string();
            Some(Proc { pid, ppid, rss_kb: rss, cpu_ms: time, name })
        })
        .collect()
}

/// The table at one moment.
#[derive(Debug, Clone, Default)]
pub struct Sample {
    pub at_ms: u64,
    pub procs: Vec<Proc>,
}

/// The programs that run the terminals: a session's processes are what hangs under one of their children.
const HOSTS: [&str; 2] = ["herdr-core", "hc"];

/// The process a session's whole tree hangs from: from the process in the terminal's foreground, up to the
/// one the terminal host started.
pub fn root_of(procs: &[Proc], foreground: u32) -> u32 {
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let mut at = foreground;
    for _ in 0..64 {
        let Some(parent) = by_pid.get(&at).and_then(|p| by_pid.get(&p.ppid)) else { break };
        if parent.pid <= 1 || HOSTS.contains(&parent.name.as_str()) {
            break;
        }
        at = parent.pid;
    }
    at
}

/// A session as the terminal host knows it: its key, the process in its terminal's foreground now, and the
/// root it was given at the last sample.
pub struct Seat {
    pub key: String,
    pub foreground: Option<u32>,
    pub root_before: Option<u32>,
}

/// Each session's root in this table. A foreground process that has already ended (a short command) leaves
/// the session at the root it had; sessions that would share one root, which no two terminals do, are each
/// rooted at their own foreground process, so that none takes another's load.
pub fn roots(procs: &[Proc], seats: &[Seat]) -> Vec<(String, u32)> {
    let alive = |pid: &u32| procs.iter().any(|p| p.pid == *pid);
    let mut out: Vec<(String, u32, Option<u32>)> = seats
        .iter()
        .filter_map(|s| {
            let foreground = s.foreground.filter(alive);
            let root = foreground.map(|pid| root_of(procs, pid)).or(s.root_before.filter(alive))?;
            Some((s.key.clone(), root, foreground))
        })
        .collect();
    let shared: Vec<u32> = out.iter().map(|o| o.1).filter(|root| out.iter().filter(|o| o.1 == *root).count() > 1).collect();
    for o in &mut out {
        if shared.contains(&o.1) {
            o.1 = o.2.unwrap_or(o.1);
        }
    }
    out.into_iter().map(|(key, root, _)| (key, root)).collect()
}

/// One program's share of a group's load: every process of that name together.
#[derive(Debug, Clone, PartialEq)]
pub struct Hog {
    pub name: String,
    pub count: usize,
    pub cpu: f64,
    pub rss_kb: u64,
}

/// What a group of processes takes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Load {
    /// Processor use, in cores: 1.0 is one core kept busy.
    pub cpu: f64,
    pub rss_kb: u64,
    pub procs: usize,
    /// The programs behind it, heaviest first (by processor, then by memory).
    pub top: Vec<Hog>,
}

impl Load {
    fn add(&mut self, p: &Proc, cpu: f64) {
        self.cpu += cpu;
        self.rss_kb += p.rss_kb;
        self.procs += 1;
        match self.top.iter_mut().find(|h| h.name == p.name) {
            Some(h) => {
                h.count += 1;
                h.cpu += cpu;
                h.rss_kb += p.rss_kb;
            }
            None => self.top.push(Hog { name: p.name.clone(), count: 1, cpu, rss_kb: p.rss_kb }),
        }
    }
    /// Adds another group's load to this one, program by program.
    pub fn merge(&mut self, other: &Load) {
        self.cpu += other.cpu;
        self.rss_kb += other.rss_kb;
        self.procs += other.procs;
        for h in &other.top {
            match self.top.iter_mut().find(|x| x.name == h.name) {
                Some(x) => {
                    x.count += h.count;
                    x.cpu += h.cpu;
                    x.rss_kb += h.rss_kb;
                }
                None => self.top.push(h.clone()),
            }
        }
        self.settle();
    }
    fn settle(&mut self) {
        self.top.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.rss_kb.cmp(&a.rss_kb)).then(a.name.cmp(&b.name)));
        self.top.truncate(6);
    }
}

/// The load at one moment, split by who causes it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// By the key each root was given.
    pub sessions: HashMap<String, Load>,
    /// This app.
    pub app: Load,
    /// The terminal host.
    pub host: Load,
    /// Everything else on the machine.
    pub other: Load,
}

impl Snapshot {
    /// Everything on the machine.
    pub fn total(&self) -> (f64, u64) {
        let all = self.sessions.values().chain([&self.app, &self.host, &self.other]);
        all.fold((0.0, 0), |(cpu, rss), l| (cpu + l.cpu, rss + l.rss_kb))
    }
    /// What the sessions take together.
    pub fn sessions_total(&self) -> (f64, u64) {
        self.sessions.values().fold((0.0, 0), |(cpu, rss), l| (cpu + l.cpu, rss + l.rss_kb))
    }
}

/// Each process's processor use in cores: what its time grew by since `before`, over the time between the two.
/// A process not in `before`, or with less time than it had there (its id used again), has none.
pub fn cpu_by_pid(before: Option<&Sample>, now: &Sample) -> HashMap<u32, f64> {
    let Some(before) = before else { return HashMap::new() };
    let span = now.at_ms.saturating_sub(before.at_ms);
    if span == 0 {
        return HashMap::new();
    }
    let earlier: HashMap<u32, u64> = before.procs.iter().map(|p| (p.pid, p.cpu_ms)).collect();
    now.procs
        .iter()
        .filter_map(|p| {
            let was = earlier.get(&p.pid)?;
            (p.cpu_ms >= *was).then(|| (p.pid, (p.cpu_ms - was) as f64 / span as f64))
        })
        .collect()
}

/// Splits `now` among the sessions (`roots`: key and root process), this app (`own`) and the rest. A
/// process's processor use is what its time grew by since `before`, so the first sample shows none, and one
/// that started and ended between two samples is not seen at all.
pub fn snapshot(before: Option<&Sample>, now: &Sample, roots: &[(String, u32)], own: u32) -> Snapshot {
    let by_pid: HashMap<u32, &Proc> = now.procs.iter().map(|p| (p.pid, p)).collect();
    let cpu_now = cpu_by_pid(before, now);
    let root_key: HashMap<u32, &str> = roots.iter().map(|(key, pid)| (*pid, key.as_str())).collect();
    let mut out = Snapshot::default();
    for p in &now.procs {
        let cpu = cpu_now.get(&p.pid).copied().unwrap_or(0.0);
        // The nearest ancestor that is a session's root, this app, or the host owns the process.
        let mut owner = None;
        let mut at = p;
        for _ in 0..64 {
            if let Some(key) = root_key.get(&at.pid) {
                owner = Some(Owner::Session(key));
                break;
            }
            if at.pid == own {
                owner = Some(Owner::App);
                break;
            }
            match by_pid.get(&at.ppid) {
                Some(parent) if parent.pid > 1 && parent.pid != at.pid => at = parent,
                _ => break,
            }
        }
        let load = match owner {
            Some(Owner::Session(key)) => out.sessions.entry(key.to_string()).or_default(),
            Some(Owner::App) => &mut out.app,
            None if HOSTS.contains(&p.name.as_str()) => &mut out.host,
            None => &mut out.other,
        };
        load.add(p, cpu);
    }
    for key in roots.iter().map(|r| &r.0) {
        out.sessions.entry(key.clone()).or_default();
    }
    out.sessions.values_mut().chain([&mut out.app, &mut out.host, &mut out.other]).for_each(Load::settle);
    out
}

enum Owner<'a> {
    Session(&'a str),
    App,
}

/// Tokens a session has spent since it began.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tokens {
    /// Sent fresh: input that was neither read from the cache nor written to it.
    pub input: u64,
    /// Input read from the cache.
    pub cached: u64,
    /// Input written to the cache.
    pub cache_write: u64,
    pub output: u64,
}

impl Tokens {
    pub fn total(&self) -> u64 {
        self.input + self.cached + self.cache_write + self.output
    }
    /// The share of the input that came from the cache, when there was any input.
    pub fn cache_share(&self) -> Option<f64> {
        let input = self.input + self.cached + self.cache_write;
        (input > 0).then_some(self.cached as f64 / input as f64)
    }
    /// What is left of this count after `o` is taken from it, never below nothing.
    pub fn minus(self, o: Tokens) -> Tokens {
        Tokens {
            input: self.input.saturating_sub(o.input),
            cached: self.cached.saturating_sub(o.cached),
            cache_write: self.cache_write.saturating_sub(o.cache_write),
            output: self.output.saturating_sub(o.output),
        }
    }
    pub fn plus(self, o: Tokens) -> Tokens {
        Tokens {
            input: self.input + o.input,
            cached: self.cached + o.cached,
            cache_write: self.cache_write + o.cache_write,
            output: self.output + o.output,
        }
    }
}

/// What is known of a session's spending. A harness that reports nothing leaves everything empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spend {
    pub tokens: Option<Tokens>,
    /// Reported US dollars, or a standard API token-price estimate for known Codex models.
    pub cost: Option<f64>,
    pub model: Option<String>,
    /// The record the counts come from (a transcript's path): when it changes, the counts began again.
    pub epoch: Option<String>,
}

/// The last running total in a Codex rollout's text (its tail is enough): Codex writes one after every reply.
pub fn codex_tokens(text: &str) -> Option<Tokens> {
    for line in text.lines().rev() {
        if !line.contains("\"token_count\"") {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if let Some(tokens) = codex_usage(&v["payload"]["info"]["total_token_usage"]) {
            return Some(tokens);
        }
    }
    None
}

fn codex_usage(total: &Value) -> Option<Tokens> {
    let input = total["input_tokens"].as_u64()?;
    let output = total["output_tokens"].as_u64()?;
    let cached = total["cached_input_tokens"].as_u64().unwrap_or(0).min(input);
    let write = total["cache_write_input_tokens"].as_u64().unwrap_or(0).min(input - cached);
    Some(Tokens { input: input - cached - write, cached, cache_write: write, output })
}

/// Standard USD per million tokens, with 30-minute cache writes. Rates in order:
/// fresh input, cache read, cache write, output. Where a cache class is unavailable
/// the ordinary input rate applies. https://developers.openai.com/api/docs/pricing (2026-12-27).
fn codex_cost(model: &str, tokens: Tokens, long: bool) -> Option<f64> {
    let (input, cached, write, output) = match model {
        "gpt-6.3-astra"
        | "gpt-6.2-astra"
        | "gpt-6.3-astra-law"
        | "gpt-6.2-astra-law"
        | "gpt-6.3-astra-healthcare"
        | "gpt-6.2-astra-healthcare" => (8., 0.40, 10., 40.),
        "gpt-6.2-sol" | "gpt-6.1-sol" | "gpt-6.2-sol-healthcare" => (2., 0.10, 2.50, 10.),
        "gpt-6.1-sol-healthcare" => (2., 0.10, 2., 10.),
        "gpt-6-sol" => (2., 0.20, 2.50, 10.),
        "gpt-6-astra" | "gpt-6-rosalind" => (10., 1., 12.50, 50.),
        "gpt-6-astra-healthcare" | "gpt-6-astra-law" => (10., 1., 10., 50.),
        "gpt-6.1-terra" | "gpt-6.1-terra-healthcare" => (1., 0.05, 1.25, 5.),
        "gpt-6-luna" | "gpt-6-luna-healthcare" => (0.10, 0.01, 0.125, 0.50),
        "gpt-6.2-cyber" => (40., 2., 50., 200.),
        "gpt-6-cyber" => (20., 2., 25., 100.),
        "gpt-5.6" | "gpt-5.6-sol" => (5., 0.50, 6.25, 30.),
        "gpt-5.6-terra" => (2., 0.20, 2.50, 12.),
        "gpt-5.6-luna" => (0.20, 0.02, 0.25, 1.20),
        "gpt-5.6-cyber" => (12.50, 1.25, 15.625, 75.),
        "gpt-5.5-cyber-preview" => (12.50, 1.25, 12.50, 75.),
        "gpt-5.5" => (5., 0.50, 5., 30.),
        "gpt-5.5-pro" | "gpt-5.4-pro" => (30., 30., 30., 180.),
        "gpt-5.4" => (2.50, 0.25, 2.50, 15.),
        "gpt-5.4-mini" => (0.75, 0.075, 0.75, 4.50),
        "gpt-5.4-nano" => (0.20, 0.02, 0.20, 1.25),
        "gpt-5.3-codex" | "gpt-5.2" => (1.75, 0.175, 1.75, 14.),
        "gpt-5.2-pro" => (21., 21., 21., 168.),
        "gpt-5.1" => (1.25, 0.125, 1.25, 10.),
        "gpt-rosalind-research" | "gpt-rosalind-discovery" => (5., 0.50, 5., 25.),
        _ => return None,
    };
    let tiered = model.starts_with("gpt-6")
        || matches!(
            model,
            "gpt-5.6" | "gpt-5.6-sol" | "gpt-5.6-terra" | "gpt-5.6-luna" | "gpt-5.5" | "gpt-5.5-pro" | "gpt-5.4" | "gpt-5.4-pro"
        );
    let prompt = tokens.input as f64 * input + tokens.cached as f64 * cached + tokens.cache_write as f64 * write;
    let reply = tokens.output as f64 * output;
    Some(if long && tiered { prompt * 2. + reply * 1.5 } else { prompt + reply } / 1e6)
}

#[derive(Default)]
struct CodexScan {
    offset: u64,
    model: Option<String>,
    tokens: Option<Tokens>,
    cost: Option<f64>,
}

impl CodexScan {
    fn read(&mut self, path: &Path) -> io::Result<()> {
        let mut file = fs::File::open(path)?;
        let len = file.metadata()?.len();
        if len < self.offset {
            *self = Self::default();
        }
        if len == self.offset {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            let n = reader.read_until(b'\n', &mut line)?;
            if n == 0 {
                break;
            }
            if memmem::find(&line, b"\"turn_context\"").is_some() || memmem::find(&line, b"\"token_count\"").is_some() {
                match serde_json::from_slice(&line) {
                    Ok(v) => self.record(&v),
                    Err(_) if !line.ends_with(b"\n") => break,
                    Err(_) => {}
                }
            } else if !line.ends_with(b"\n") {
                break;
            }
            self.offset += n as u64;
        }
        Ok(())
    }

    fn record(&mut self, v: &Value) {
        let p = &v["payload"];
        if v["type"] == "turn_context" {
            self.model = p["model"].as_str().map(str::to_owned);
        } else if v["type"] == "event_msg"
            && p["type"] == "token_count"
            && let Some(total) = codex_usage(&p["info"]["total_token_usage"])
        {
            let delta = total.minus(self.tokens.unwrap_or_default());
            self.tokens = Some(total);
            // The threshold is per request, including cache hits. A cumulative catch-up
            // after missed events can contain several short requests.
            let long = codex_usage(&p["info"]["last_token_usage"])
                .is_some_and(|last| last.input + last.cached + last.cache_write > 272_000 && last == delta);
            if delta.total() > 0
                && let Some(cost) = self.model.as_deref().and_then(|m| codex_cost(m, delta, long))
            {
                *self.cost.get_or_insert(0.) += cost;
            }
        }
    }
}

#[derive(Deserialize)]
struct ClaudeLine {
    #[serde(rename = "type")]
    kind: String,
    message: Option<ClaudeMessage>,
}
#[derive(Deserialize)]
struct ClaudeMessage {
    id: Option<String>,
    usage: Option<ClaudeUsage>,
}
#[derive(Deserialize)]
struct ClaudeUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
}

/// A running sum over a Claude Code transcript, fed as the file grows. A reply is written as several lines
/// with one message id, each carrying the reply's usage so far: the last of them counts.
#[derive(Debug, Default)]
pub struct ClaudeScan {
    offset: u64,
    /// The start of a line whose end has not been written yet.
    partial: Vec<u8>,
    /// Each reply's usage as last written, by message id: a reply's lines need not follow one another.
    replies: HashMap<String, Tokens>,
    sum: Tokens,
}

impl ClaudeScan {
    pub fn total(&self) -> Tokens {
        self.sum
    }

    /// Takes in more of the file's bytes.
    pub fn feed(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        while let Some(end) = memchr::memchr(b'\n', rest) {
            let (line, tail) = rest.split_at(end);
            rest = &tail[1..];
            if self.partial.is_empty() {
                self.line(line);
            } else {
                let mut whole = std::mem::take(&mut self.partial);
                whole.extend_from_slice(line);
                self.line(&whole);
            }
        }
        self.partial.extend_from_slice(rest);
    }

    fn line(&mut self, line: &[u8]) {
        // Most lines are prompts and tool results, some of them megabytes long: only a reply is parsed.
        if memmem::find(line, b"\"usage\"").is_none() || memmem::find(line, b"\"assistant\"").is_none() {
            return;
        }
        let Ok(ClaudeLine { kind, message: Some(ClaudeMessage { id: Some(id), usage: Some(u) }) }) = serde_json::from_slice(line) else {
            return;
        };
        if kind != "assistant" {
            return;
        }
        let tokens = Tokens {
            input: u.input_tokens,
            cached: u.cache_read_input_tokens,
            cache_write: u.cache_creation_input_tokens,
            output: u.output_tokens,
        };
        let was = self.replies.insert(id, tokens).unwrap_or_default();
        self.sum = Tokens {
            input: self.sum.input - was.input + tokens.input,
            cached: self.sum.cached - was.cached + tokens.cached,
            cache_write: self.sum.cache_write - was.cache_write + tokens.cache_write,
            output: self.sum.output - was.output + tokens.output,
        };
    }

    /// Reads what the file has gained since the last call. A file that became shorter is read again from its start.
    pub fn read(&mut self, path: &Path) -> io::Result<()> {
        let mut file = fs::File::open(path)?;
        let len = file.metadata()?.len();
        if len < self.offset {
            *self = ClaudeScan::default();
        }
        if len == self.offset {
            return Ok(());
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut buf = vec![0u8; 1 << 20];
        loop {
            let n = file.read(&mut buf)?;
            if n == 0 {
                break;
            }
            self.feed(&buf[..n]);
            self.offset += n as u64;
        }
        Ok(())
    }
}

/// A Codex session's rollout under Codex's folder: `sessions/YYYY/MM/DD/rollout-<time>-<session>.jsonl`.
pub fn codex_rollout(codex: &Path, session: &str) -> Option<PathBuf> {
    if session.is_empty() {
        return None;
    }
    let end = format!("-{session}.jsonl");
    let dirs = |p: &Path| {
        let mut all: Vec<PathBuf> = fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        // The newest day first: a live session's rollout is almost always there.
        all.sort_by(|a, b| b.cmp(a));
        all
    };
    for year in dirs(&codex.join("sessions")) {
        for month in dirs(&year) {
            for day in dirs(&month) {
                let found = fs::read_dir(&day)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path())
                    .find(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("rollout-") && n.ends_with(&end)));
                if found.is_some() {
                    return found;
                }
            }
        }
    }
    None
}

#[derive(Default)]
struct ClaudeSession {
    main: ClaudeScan,
    children: HashMap<PathBuf, ClaudeScan>,
}

impl ClaudeSession {
    fn read(&mut self, path: &Path) -> io::Result<Tokens> {
        self.main.read(path)?;
        // Child transcripts may repeat a parent's message or share a prefix.
        // Count each message id once, preferring the parent's own copy.
        let mut total = self.main.total();
        let mut seen = std::collections::HashSet::new();
        let folder = path.with_extension("").join("subagents");
        if let Ok(files) = fs::read_dir(folder) {
            for file in files.flatten() {
                let name = file.file_name();
                let Some(name) = name.to_str() else { continue };
                if name.starts_with("agent-") && name.ends_with(".jsonl") && file.file_type().is_ok_and(|t| t.is_file()) {
                    self.children.entry(file.path()).or_default();
                }
            }
        }
        for (file, scan) in &mut self.children {
            let _ = scan.read(file);
            for (id, tokens) in &scan.replies {
                if !self.main.replies.contains_key(id) && seen.insert(id) {
                    total = total.plus(*tokens);
                }
            }
        }
        Ok(total)
    }
}

/// Reads what the sessions have spent, keeping between calls what need not be read twice.
#[derive(Default)]
pub struct Spending {
    claude: HashMap<String, (PathBuf, ClaudeSession)>,
    codex: HashMap<String, Rollout>,
}

/// Where a Codex session's rollout was found, or when it was last looked for in vain.
struct Rollout {
    scan: CodexScan,
    children: HashMap<String, (PathBuf, CodexScan)>,
    session: String,
    path: Option<PathBuf>,
    looked: std::time::Instant,
}

/// A rollout that is not there yet is looked for again after this long, not at every sample.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(30);

impl Spending {
    /// What the session in `terminal` (started as `spawn`, on `agent`) has spent. `codex` is Codex's folder.
    pub fn read(&mut self, state: &StateDir, codex: &Path, terminal: &str, spawn: &str, agent: &str) -> Spend {
        let key = format!("{terminal}:{spawn}");
        let json = |dir: &str| -> Option<Value> {
            let v: Value = serde_json::from_str(&fs::read_to_string(state.keyed(dir, terminal, ".json")?).ok()?).ok()?;
            (v["spawn"].as_str() == Some(spawn)).then_some(v)
        };
        match agent {
            "claude" => {
                let raw = json("vitals-raw").unwrap_or_default();
                let report = &raw["report"];
                let mut spend = Spend {
                    // A first hook can identify the transcript before a status-line report arrives.
                    epoch: report["transcript_path"].as_str().map(str::to_string).or_else(|| {
                        let record = json("spawns")?;
                        let id = record["sessionId"].as_str()?;
                        let source = json("quests")?;
                        let file = source["file"].as_str()?;
                        (Path::new(file).file_name()?.to_str()? == format!("{id}.jsonl")).then(|| file.to_owned())
                    }),
                    tokens: None,
                    cost: report["cost"]["total_cost_usd"].as_f64().filter(|c| c.is_finite() && *c >= 0.0),
                    model: report["model"]["display_name"].as_str().map(str::to_string),
                };
                if let Some(path) = spend.epoch.as_deref().map(PathBuf::from) {
                    let entry = self.claude.entry(key).or_insert_with(|| (path.clone(), ClaudeSession::default()));
                    // A session that continues in a new transcript starts its sum again there.
                    if entry.0 != path {
                        *entry = (path.clone(), ClaudeSession::default());
                    }
                    if let Ok(total) = entry.1.read(&path) {
                        spend.tokens = Some(total);
                    }
                }
                spend
            }
            "codex" => {
                // Notify confirms the id only after the first turn. Until then the chat observer
                // can already identify a unique rollout with this companion's persona.
                let Some(record) = json("spawns") else { return Spend::default() };
                let observed = json("vitals-raw").unwrap_or_default();
                let Some(session) =
                    record["sessionId"].as_str().map(str::to_owned).or_else(|| observed["codexSessionId"].as_str().map(str::to_owned))
                else {
                    return Spend::default();
                };
                // Found once, a session's rollout stays where it is; a session that continues under a new id
                // has a new one.
                let rollout = self.codex.entry(key).or_insert_with(|| Rollout {
                    session: session.clone(),
                    path: codex_rollout(codex, &session),
                    looked: std::time::Instant::now(),
                    scan: CodexScan::default(),
                    children: HashMap::new(),
                });
                if rollout.session != session || (rollout.path.is_none() && rollout.looked.elapsed() >= LOOK_AGAIN) {
                    rollout.path = codex_rollout(codex, &session);
                    rollout.session = session;
                    rollout.looked = std::time::Instant::now();
                    rollout.scan = CodexScan::default();
                    rollout.children.clear();
                }
                let Some(path) = &rollout.path else { return Spend::default() };
                if rollout.scan.read(path).is_err() {
                    return Spend::default();
                }
                // Keep completed children even when they fall off the observer's next snapshot.
                if observed["codexSessionId"] == rollout.session {
                    for id in observed["children"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                        if id != rollout.session
                            && !rollout.children.contains_key(id)
                            && let Some(file) = codex_rollout(codex, id)
                        {
                            rollout.children.insert(id.to_owned(), (file, CodexScan::default()));
                        }
                    }
                }
                let mut tokens = rollout.scan.tokens;
                let mut cost = rollout.scan.cost;
                for (file, child) in rollout.children.values_mut() {
                    let _ = child.read(file);
                    if let Some(t) = child.tokens {
                        tokens = Some(tokens.unwrap_or_default().plus(t));
                    }
                    if let Some(c) = child.cost {
                        *cost.get_or_insert(0.) += c;
                    }
                }
                Spend { epoch: Some(path.to_string_lossy().into_owned()), tokens, cost, model: rollout.scan.model.clone() }
            }
            _ => {
                let Some(v) = json("vitals") else { return Spend::default() };
                let u = &v["usage"];
                let n = |k: &str| u[k].as_f64().filter(|x| x.is_finite() && *x >= 0.0).map(|x| x as u64);
                let tokens = match (n("input"), n("cached"), n("cacheWrite"), n("output")) {
                    (Some(input), Some(cached), Some(cache_write), Some(output)) => Some(Tokens { input, cached, cache_write, output }),
                    _ => None,
                };
                Spend { tokens, cost: u["cost"].as_f64().filter(|c| c.is_finite() && *c >= 0.0), model: None, epoch: None }
            }
        }
    }

    /// Forgets the sessions that are not among `keys` (`terminal:spawn`).
    pub fn keep(&mut self, keys: &[String]) {
        self.claude.retain(|k, _| keys.contains(k));
        self.codex.retain(|k, _| keys.contains(k));
    }
}

/// How many samples a [`Series`] keeps at most, and how far back: half an hour at one sample every ten
/// seconds, with room for the faster sampling of an open view.
pub const KEPT: usize = 900;
pub const HISTORY_MS: u64 = 30 * 60_000;

/// A session's recent past, one entry per sample, oldest first.
#[derive(Debug, Clone, Default)]
pub struct Series {
    /// When each sample was taken.
    pub at: VecDeque<u64>,
    pub cpu: VecDeque<f32>,
    pub rss_kb: VecDeque<u64>,
    /// When, and the running total then. A sample without a known total leaves no entry.
    pub tokens: VecDeque<(u64, u64)>,
    /// When, and the running cost then, in US dollars; as `tokens`.
    pub cost: VecDeque<(u64, f64)>,
}

impl Series {
    pub fn push(&mut self, at_ms: u64, load: &Load, tokens: Option<u64>) {
        // The clock was set back: the past no longer lines up with now, and starts again.
        if self.at.back().is_some_and(|last| at_ms < *last) {
            *self = Series::default();
        }
        self.at.push_back(at_ms);
        self.cpu.push_back(load.cpu as f32);
        self.rss_kb.push_back(load.rss_kb);
        if let Some(total) = tokens {
            self.tokens.push_back((at_ms, total));
        }
        let old = |at: u64| at_ms.saturating_sub(at) > HISTORY_MS;
        while self.at.len() > KEPT || self.at.front().is_some_and(|at| old(*at)) {
            self.at.pop_front();
            self.cpu.pop_front();
            self.rss_kb.pop_front();
        }
        while self.tokens.len() > KEPT || self.tokens.front().is_some_and(|(at, _)| old(*at)) {
            self.tokens.pop_front();
        }
    }

    /// Adds the running cost at a sample (pushed with `push`, after it).
    pub fn push_cost(&mut self, at_ms: u64, total: f64) {
        self.cost.push_back((at_ms, total));
        while self.cost.len() > KEPT || self.cost.front().is_some_and(|(at, _)| at_ms.saturating_sub(*at) > HISTORY_MS) {
            self.cost.pop_front();
        }
    }

    /// The cost between each two neighbouring entries, in dollars a minute, at the later one's time.
    pub fn cost_rates(&self) -> Vec<(u64, f32)> {
        self.cost
            .iter()
            .zip(self.cost.iter().skip(1))
            .map(|((a_at, a), (b_at, b))| {
                (*b_at, if b_at > a_at { ((b - a).max(0.0) * 60_000.0 / (b_at - a_at) as f64) as f32 } else { 0.0 })
            })
            .collect()
    }

    /// Dollars a minute over the last `window_ms`, as [`Series::token_rate`] counts tokens.
    pub fn cost_rate(&self, now_ms: u64, window_ms: u64) -> Option<f64> {
        rate(&self.cost, now_ms, window_ms, 1).map(|(r, _)| r)
    }

    /// Tokens a minute over the last `window_ms`, from the oldest entry inside it to the newest. A total that
    /// went down (a session that began again) counts as no spending.
    pub fn token_rate(&self, now_ms: u64, window_ms: u64) -> Option<f64> {
        let (last_at, last) = *self.tokens.back()?;
        let (first_at, first) = *self.tokens.iter().find(|(at, _)| now_ms.saturating_sub(*at) <= window_ms)?;
        let span = last_at.checked_sub(first_at).filter(|s| *s > 0)?;
        Some(last.saturating_sub(first) as f64 * 60_000.0 / span as f64)
    }

    /// Processor use at each sample, with its time.
    pub fn cpu_points(&self) -> Vec<(u64, f32)> {
        self.at.iter().copied().zip(self.cpu.iter().copied()).collect()
    }

    /// The token spending between each two neighbouring entries, in tokens a minute, at the later one's time.
    pub fn token_rates(&self) -> Vec<(u64, f32)> {
        self.tokens
            .iter()
            .zip(self.tokens.iter().skip(1))
            .map(|((a_at, a), (b_at, b))| {
                (*b_at, if b_at > a_at { (b.saturating_sub(*a) as f64 * 60_000.0 / (b_at - a_at) as f64) as f32 } else { 0.0 })
            })
            .collect()
    }

    /// How long the samples reach back from the newest, in milliseconds.
    pub fn span_ms(&self) -> u64 {
        match (self.at.front(), self.at.back()) {
            (Some(first), Some(last)) => last.saturating_sub(*first),
            _ => 0,
        }
    }
}

/// A rate over the entries of the last `window_ms` (from the oldest inside it to the newest), with the time it
/// covers; none when it covers less than `min_span_ms`. A total that fell counts as no spending.
fn rate(points: &VecDeque<(u64, f64)>, now_ms: u64, window_ms: u64, min_span_ms: u64) -> Option<(f64, u64)> {
    let (last_at, last) = *points.back()?;
    let (first_at, first) = *points.iter().find(|(at, _)| now_ms.saturating_sub(*at) <= window_ms)?;
    let span = last_at.checked_sub(first_at).filter(|s| *s > 0 && *s >= min_span_ms)?;
    Some(((last - first).max(0.0) * 60_000.0 / span as f64, span))
}

/// A rate is a record only over this much time at least: a reply's tokens arriving in one sample are not a minute's.
pub const MIN_RECORD_SPAN_MS: u64 = 30_000;

/// The highest rates ever measured, with when.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Records {
    pub tokens_per_min: f64,
    pub tokens_at: u64,
    pub cost_per_min: f64,
    pub cost_at: u64,
}

impl Records {
    /// Takes in the rates of the waifus together, over the last `window_ms`, from `all`. True when one was beaten.
    pub fn take(&mut self, all: &Series, now_ms: u64, window_ms: u64) -> bool {
        let tokens: VecDeque<(u64, f64)> = all.tokens.iter().map(|(at, n)| (*at, *n as f64)).collect();
        let mut beaten = false;
        if let Some((r, _)) = rate(&tokens, now_ms, window_ms, MIN_RECORD_SPAN_MS)
            && r > self.tokens_per_min
        {
            (self.tokens_per_min, self.tokens_at, beaten) = (r, now_ms, true);
        }
        if let Some((r, _)) = rate(&all.cost, now_ms, window_ms, MIN_RECORD_SPAN_MS)
            && r > self.cost_per_min
        {
            (self.cost_per_min, self.cost_at, beaten) = (r, now_ms, true);
        }
        beaten
    }
}

/// What each session has spent, kept by the app across sessions' ends and its own restarts, so that a
/// quest's spending can still be told when the waifu who did it is gone. The app's own record: it lives in
/// the app's folder, and nothing else reads it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    /// By `terminal:spawn`.
    pub sessions: BTreeMap<String, Entry>,
    /// The highest rates the waifus have spent at together.
    pub records: Records,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Entry {
    /// The quest the session worked on, if it was a quest's.
    pub quest: Option<String>,
    pub quest_title: Option<String>,
    pub character: String,
    pub project: String,
    pub agent: String,
    /// What the harness reports now.
    pub live: Option<Tokens>,
    pub live_cost: Option<f64>,
    /// The record those counts come from; another one means they began again.
    pub epoch: Option<String>,
    /// What it had reported before its count began again (a new transcript in the same session).
    pub banked: Tokens,
    pub banked_cost: f64,
    /// What it had already spent when it took up its quest: not the quest's spending.
    pub quest_base: Tokens,
    pub quest_base_cost: f64,
    pub first_ms: u64,
    pub last_ms: u64,
}

impl Entry {
    pub fn tokens(&self) -> Option<Tokens> {
        match self.live {
            Some(live) => Some(self.banked.plus(live)),
            None => (self.banked.total() > 0).then_some(self.banked),
        }
    }
    pub fn cost(&self) -> Option<f64> {
        match self.live_cost {
            Some(live) => Some(self.banked_cost + live),
            None => (self.banked_cost > 0.0).then_some(self.banked_cost),
        }
    }
    /// What it spent on its quest: everything since it took the quest up.
    pub fn quest_tokens(&self) -> Option<Tokens> {
        self.tokens().map(|t| t.minus(self.quest_base))
    }
    pub fn quest_cost(&self) -> Option<f64> {
        self.cost().map(|c| (c - self.quest_base_cost).max(0.0))
    }
}

/// What is told about a session when it is recorded.
pub struct Told<'a> {
    pub key: &'a str,
    pub character: &'a str,
    pub project: &'a str,
    pub agent: &'a str,
    /// The quest it works on, with its title.
    pub quest: Option<(&'a str, &'a str)>,
}

/// A quest's spending over every session that worked on it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct QuestSpend {
    pub title: String,
    pub sessions: usize,
    pub tokens: Option<Tokens>,
    pub cost: Option<f64>,
    pub last_ms: u64,
}

/// Entries not seen for this long are dropped.
pub const LEDGER_KEEPS_MS: u64 = 90 * 24 * 3_600_000;

impl Ledger {
    fn path(app_home: &Path) -> PathBuf {
        app_home.join("machine-ledger.json")
    }

    /// The saved ledger; a missing or unreadable file is an empty one.
    pub fn read(app_home: &Path) -> Ledger {
        fs::read_to_string(Self::path(app_home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    pub fn write(&self, app_home: &Path) -> io::Result<()> {
        fs::create_dir_all(app_home)?;
        crate::replace_atomic(&Self::path(app_home), serde_json::to_string(self).map_err(io::Error::other)?.as_bytes())
    }

    /// Takes in what a session reports now. A count lower than the last is a count that began again: what
    /// was reported before is kept and the new count added to it. True when the record changed.
    pub fn record(&mut self, told: &Told, spend: &Spend, now_ms: u64) -> bool {
        if spend.tokens.is_none() && spend.cost.is_none() && told.quest.is_none() && !self.sessions.contains_key(told.key) {
            return false;
        }
        let known = self.sessions.contains_key(told.key);
        let e = self.sessions.entry(told.key.to_string()).or_insert_with(|| Entry { first_ms: now_ms, ..Default::default() });
        let before = e.clone();
        (e.character, e.project, e.agent) = (told.character.to_string(), told.project.to_string(), told.agent.to_string());
        // A session takes up one quest and keeps it. One that was already on record before it did had spent
        // on other things: only what comes after is the quest's. (A session first seen with its quest is
        // the quest's from its start, as a quest's own waifu is.)
        if e.quest.is_none()
            && let Some((id, title)) = told.quest
        {
            e.quest = Some(id.to_string());
            e.quest_title = Some(title.to_string());
            if known {
                e.quest_base = e.tokens().unwrap_or_default();
                e.quest_base_cost = e.cost().unwrap_or(0.0);
            }
        }
        // The counts began again when they come from another record. Where the record is not known
        // (OpenCode), a count below the last one says the same.
        let again = match (&e.epoch, &spend.epoch) {
            (Some(was), Some(now)) => was != now,
            (None, None) => spend.tokens.zip(e.live).is_some_and(|(now, was)| now.total() < was.total()),
            _ => false,
        };
        if again {
            if let Some(was) = e.live.take() {
                e.banked = e.banked.plus(was);
            }
            // The price is banked only when it, too, began again: a harness may keep counting it through.
            if let Some(was) = e.live_cost.filter(|was| spend.cost.is_some_and(|now| now < *was)) {
                e.banked_cost += was;
            }
        }
        if spend.epoch.is_some() {
            e.epoch = spend.epoch.clone();
        }
        if let Some(now) = spend.tokens {
            e.live = Some(now);
        }
        if let Some(now) = spend.cost {
            e.live_cost = Some(now);
        }
        // A session still on the field stays on record though it spends nothing: its entry is touched once a day.
        let changed = *e != before || now_ms.saturating_sub(e.last_ms) > 24 * 3_600_000;
        if changed {
            e.last_ms = now_ms;
        }
        changed
    }

    /// Drops what has not changed for [`LEDGER_KEEPS_MS`]. True when something was dropped.
    pub fn prune(&mut self, now_ms: u64) -> bool {
        let before = self.sessions.len();
        self.sessions.retain(|_, e| now_ms.saturating_sub(e.last_ms) <= LEDGER_KEEPS_MS);
        self.sessions.len() != before
    }

    /// Every quest with a recorded session, by its id.
    pub fn quests(&self) -> BTreeMap<String, QuestSpend> {
        let mut out: BTreeMap<String, QuestSpend> = BTreeMap::new();
        for e in self.sessions.values() {
            let Some(id) = &e.quest else { continue };
            let q = out.entry(id.clone()).or_default();
            q.sessions += 1;
            if q.last_ms <= e.last_ms {
                q.last_ms = e.last_ms;
                q.title = e.quest_title.clone().unwrap_or_default();
            }
            if let Some(t) = e.quest_tokens() {
                q.tokens = Some(q.tokens.unwrap_or_default().plus(t));
            }
            if let Some(c) = e.quest_cost() {
                q.cost = Some(q.cost.unwrap_or(0.0) + c);
            }
        }
        out
    }
}

/// One row for each quest that has spent something or has a waifu at work: her load now, and the quest's
/// spending over all its sessions. `live` maps a waifu's key to her quest.
pub fn quest_rows(
    waifus: &[Row],
    live: &HashMap<String, String>,
    ledger: &Ledger,
    states: &dyn Fn(&str) -> Option<(String, String)>,
) -> Vec<Row> {
    let mut out: Vec<Row> = ledger
        .quests()
        .into_iter()
        .map(|(id, q)| {
            let (title, state) = states(&id).unwrap_or_else(|| (q.title.clone(), "not on the board".into()));
            Row {
                key: format!("quest:{id}"),
                name: if title.is_empty() { "Untitled quest".into() } else { title },
                place: format!("{state} · {} session{}", q.sessions, if q.sessions == 1 { "" } else { "s" }),
                members: 0,
                idle: false,
                remote: false,
                load: Load::default(),
                tokens: q.tokens,
                cost: q.cost,
                model: None,
                rate: None,
            }
        })
        .collect();
    for w in waifus {
        let Some(row) = live.get(&w.key).and_then(|id| out.iter_mut().find(|r| r.key == format!("quest:{id}"))) else { continue };
        row.members += 1;
        row.load.merge(&w.load);
        if let Some(rate) = w.rate {
            row.rate = Some(row.rate.unwrap_or(0.0) + rate);
        }
    }
    out
}

/// `1.2 GB`, `340 MB`: memory as a person reads it.
pub fn memory(kb: u64) -> String {
    let mb = kb as f64 / 1024.0;
    if mb >= 1000.0 { format!("{:.1} GB", mb / 1024.0) } else { format!("{mb:.0} MB") }
}

/// `1.2M`, `340k`, `87`: a count of tokens as a person reads it.
pub fn count(n: f64) -> String {
    if n >= 999_500.0 {
        format!("{:.1}M", n / 1_000_000.0)
    } else if n >= 1000.0 {
        format!("{:.0}k", n / 1000.0)
    } else {
        format!("{n:.0}")
    }
}

/// How the table is ordered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sort {
    Processor,
    Memory,
    Rate,
    Tokens,
}

/// A waifu as the table needs her.
#[derive(Debug, Clone, PartialEq)]
pub struct Who {
    /// `terminal:spawn`.
    pub key: String,
    pub name: String,
    pub project: String,
    /// Her worktree's name, or nothing when it is the project's own folder.
    pub worktree: String,
    /// She is not at work: resting, or finished.
    pub idle: bool,
    /// Her processes run on another machine, whose table is not read here.
    pub remote: bool,
}

/// One line of the table: a waifu, or a project's waifus together.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// A waifu's key, or a project's path.
    pub key: String,
    pub name: String,
    pub place: String,
    /// How many waifus the row stands for.
    pub members: usize,
    pub idle: bool,
    pub remote: bool,
    pub load: Load,
    pub tokens: Option<Tokens>,
    pub cost: Option<f64>,
    pub model: Option<String>,
    /// Tokens a minute, lately.
    pub rate: Option<f64>,
}

fn folder(path: &str) -> &str {
    path.split('/').rfind(|s| !s.is_empty()).unwrap_or(path)
}

/// One row for each waifu, from the last sample. The rate is taken over the last `window_ms`.
pub fn waifu_rows(
    who: &[Who],
    snapshot: &Snapshot,
    spends: &HashMap<String, Spend>,
    series: &HashMap<String, Series>,
    now_ms: u64,
    window_ms: u64,
) -> Vec<Row> {
    who.iter()
        .map(|w| {
            let spend = spends.get(&w.key).cloned().unwrap_or_default();
            let project = folder(&w.project);
            Row {
                key: w.key.clone(),
                name: w.name.clone(),
                place: if w.worktree.is_empty() || w.worktree == project {
                    project.to_string()
                } else {
                    format!("{project} / {}", w.worktree)
                },
                members: 1,
                idle: w.idle,
                remote: w.remote,
                load: snapshot.sessions.get(&w.key).cloned().unwrap_or_default(),
                tokens: spend.tokens,
                cost: spend.cost,
                model: spend.model,
                rate: series.get(&w.key).and_then(|s| s.token_rate(now_ms, window_ms)),
            }
        })
        .collect()
}

/// The waifus' rows added up by project.
pub fn project_rows(rows: &[Row], who: &[Who]) -> Vec<Row> {
    let mut out: Vec<Row> = vec![];
    for r in rows {
        let project = who.iter().find(|w| w.key == r.key).map(|w| w.project.clone()).unwrap_or_default();
        let at = out.iter().position(|o| o.key == project).unwrap_or_else(|| {
            out.push(Row {
                name: folder(&project).to_string(),
                key: project,
                place: String::new(),
                members: 0,
                idle: false,
                remote: false,
                load: Load::default(),
                tokens: None,
                cost: None,
                model: None,
                rate: None,
            });
            out.len() - 1
        });
        let o = &mut out[at];
        o.members += 1;
        o.load.merge(&r.load);
        o.tokens = match (o.tokens, r.tokens) {
            (sum, None) => sum,
            (sum, Some(t)) => Some(sum.unwrap_or_default().plus(t)),
        };
        o.cost = match (o.cost, r.cost) {
            (sum, None) => sum,
            (sum, Some(c)) => Some(sum.unwrap_or(0.0) + c),
        };
        o.rate = match (o.rate, r.rate) {
            (sum, None) => sum,
            (sum, Some(x)) => Some(sum.unwrap_or(0.0) + x),
        };
    }
    for o in &mut out {
        o.place = if o.members == 1 { "1 waifu".into() } else { format!("{} waifus", o.members) };
    }
    out
}

/// Heaviest first by the chosen measure; rows that are equal there keep to their names.
pub fn sort_rows(rows: &mut [Row], by: Sort) {
    let measure = |r: &Row| match by {
        Sort::Processor => r.load.cpu,
        Sort::Memory => r.load.rss_kb as f64,
        Sort::Rate => r.rate.unwrap_or(-1.0),
        Sort::Tokens => r.tokens.map_or(-1.0, |t| t.total() as f64),
    };
    rows.sort_by(|a, b| measure(b).total_cmp(&measure(a)).then(a.name.cmp(&b.name)).then(a.key.cmp(&b.key)));
}

/// What is worth a second look among the waifus' rows, most telling first: a few sentences at most.
pub fn insights(rows: &[Row]) -> Vec<String> {
    let mut out = vec![];
    // One program that keeps more than a core and a half busy.
    if let Some((r, h)) = rows
        .iter()
        .filter_map(|r| r.load.top.first().map(|h| (r, h)))
        .filter(|(_, h)| h.cpu >= 1.5)
        .max_by(|a, b| a.1.cpu.total_cmp(&b.1.cpu))
    {
        out.push(format!("{} under {} keeps {:.1} cores busy.", h.name, r.name, h.cpu));
    }
    // Memory held by a waifu who is not at work.
    let mut idle: Vec<&Row> = rows.iter().filter(|r| r.idle && r.load.rss_kb >= 1024 * 1024).collect();
    idle.sort_by_key(|r| std::cmp::Reverse(r.load.rss_kb));
    if let Some(r) = idle.first() {
        let more = if idle.len() > 1 { format!(" ({} more like that)", idle.len() - 1) } else { String::new() };
        out.push(format!("{} is not working and holds {}{more}.", r.name, memory(r.load.rss_kb)));
    }
    // A long session that reads little of its input from the cache pays for it again each turn.
    if let Some((r, share)) = rows
        .iter()
        .filter_map(|r| r.tokens.filter(|t| t.total() >= 2_000_000).and_then(|t| t.cache_share()).map(|s| (r, s)))
        .filter(|(_, s)| *s < 0.5)
        .min_by(|a, b| a.1.total_cmp(&b.1))
    {
        out.push(format!("{} reads only {:.0}% of the session's input from the cache.", r.name, share * 100.0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PS: &str = "\
    1     0  10000   9:00.00 /sbin/launchd
  100     1  16000  23:36.59 /Users/x/.local/bin/herdr-core
  101   100   9000  10:19.05 /Users/x/.local/bin/herdr-core
  200   101 250000  36:13.20 /Users/x/.local/bin/claude
  210   200   2000   0:00.41 npm exec mcp-remote https://example.test/mcp
  211   210 300000   1:00.00 node
  300   101 100000   0:10.00 /opt/homebrew/bin/codex
  310   300 900000   2:00.00 /Users/x/.cargo/bin/cargo
  311   310 400000 1-01:00:00.50 rustc
  400     1  80000   0:30.00 /Applications/Waifu.app/waifu-ade
  401   400   1000   0:00.10 /bin/ps
  500     1 500000   5:00.00 /Applications/Other.app/other
 not a line
";

    #[test]
    fn the_process_table_reads_with_its_times_and_names() {
        let procs = parse_ps(PS);
        assert_eq!(procs.len(), 12, "the line that is no process is left out");
        let p = |pid| procs.iter().find(|p| p.pid == pid).unwrap();
        assert_eq!((p(200).ppid, p(200).rss_kb, p(200).cpu_ms, p(200).name.as_str()), (101, 250000, 2_173_200, "claude"));
        assert_eq!(p(210).name, "npm", "a name with arguments is its first word");
        assert_eq!(p(311).cpu_ms, 86_400_000 + 3_600_000 + 500, "days and hours");
    }

    #[test]
    fn load_is_split_among_sessions_the_app_the_host_and_the_rest() {
        let before = Sample { at_ms: 0, procs: parse_ps(PS) };
        let mut later = before.procs.clone();
        for (pid, more) in [(200, 500), (211, 1500), (311, 4000), (400, 200), (500, 1000), (101, 100)] {
            later.iter_mut().find(|p| p.pid == pid).unwrap().cpu_ms += more;
        }
        let now = Sample { at_ms: 2000, procs: later };
        // A session is rooted where the host started it, wherever its foreground process is.
        assert_eq!((root_of(&now.procs, 211), root_of(&now.procs, 200), root_of(&now.procs, 311)), (200, 200, 300));
        // A foreground process that has ended leaves the session where it was rooted; with no root known, it has none.
        let seat = |key: &str, foreground, root_before| Seat { key: key.into(), foreground, root_before };
        assert_eq!(
            roots(
                &now.procs,
                &[seat("a", Some(211), None), seat("b", Some(999), Some(300)), seat("c", Some(999), None), seat("d", None, Some(998))]
            ),
            [("a".to_string(), 200), ("b".to_string(), 300)]
        );
        // Two sessions that climb to one process keep to their own foreground processes.
        let mut odd = now.procs.clone();
        odd.iter_mut().filter(|p| p.name == "herdr-core").for_each(|p| p.name = "renamed".into());
        assert_eq!(
            roots(&odd, &[seat("a", Some(211), None), seat("b", Some(311), None)]),
            [("a".to_string(), 211), ("b".to_string(), 311)]
        );
        let roots = [("a".to_string(), 200), ("b".to_string(), 300), ("gone".to_string(), 999)];
        let first = snapshot(None, &now, &roots, 400);
        assert_eq!(first.sessions["a"].cpu, 0.0, "one sample shows memory and no processor use");
        let s = snapshot(Some(&before), &now, &roots, 400);
        let a = &s.sessions["a"];
        assert_eq!((a.cpu, a.rss_kb, a.procs), (1.0, 552000, 3));
        assert_eq!(a.top.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["node", "claude", "npm"], "heaviest first");
        let b = &s.sessions["b"];
        assert_eq!((b.cpu, b.rss_kb, b.top[0].name.as_str()), (2.0, 1_400_000, "rustc"));
        assert_eq!(s.sessions["gone"], Load::default(), "a session without processes is still listed");
        assert_eq!((s.app.cpu, s.app.procs), (0.1, 2), "the app and what it started");
        assert_eq!((s.host.cpu, s.host.procs), (0.05, 2));
        assert_eq!((s.other.cpu, s.other.procs), (0.5, 2));
        let (cpu, rss) = s.total();
        assert!((cpu - 3.65).abs() < 1e-9 && rss == now.procs.iter().map(|p| p.rss_kb).sum::<u64>());
        assert_eq!(s.sessions_total(), (3.0, 1_952_000));
        // A process id that was given to a new process does not count the difference as use.
        let mut reused = now.clone();
        reused.at_ms = 4000;
        reused.procs.iter_mut().find(|p| p.pid == 311).unwrap().cpu_ms = 5;
        assert_eq!(snapshot(Some(&now), &reused, &roots, 400).sessions["b"].cpu, 0.0);
    }

    #[test]
    fn codex_prices_only_new_usage_at_the_model_used_for_that_turn() {
        let mut scan = CodexScan::default();
        let model = |name| serde_json::json!({"type":"turn_context","payload":{"model":name}});
        let usage = |n| {
            serde_json::json!({"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{
                "input_tokens":1000 * n,"cached_input_tokens":600 * n,"cache_write_input_tokens":100 * n,"output_tokens":100 * n,
                "reasoning_output_tokens":50 * n
            }}}})
        };
        scan.record(&model("unknown"));
        scan.record(&usage(1));
        assert_eq!(scan.cost, None);
        scan.record(&model("gpt-6.2-sol"));
        scan.record(&usage(2));
        scan.record(&usage(2));
        scan.record(&model("gpt-6.3-astra"));
        scan.record(&usage(3));
        let sol = 300. * 2. + 600. * 0.1 + 100. * 2.5 + 100. * 10.;
        let astra = 300. * 8. + 600. * 0.4 + 100. * 10. + 100. * 40.;
        assert!((scan.cost.unwrap() - (sol + astra) / 1e6).abs() < 1e-12);
        assert_eq!(scan.tokens.unwrap().total(), 3300);
    }

    #[test]
    fn codex_standard_prices_and_long_context_are_per_request() {
        let million = Tokens { input: 1_000_000, cached: 1_000_000, cache_write: 1_000_000, output: 1_000_000 };
        for (model, expected) in [
            ("gpt-5.6", 41.75),
            ("gpt-5.6-sol", 41.75),
            ("gpt-5.6-terra", 16.7),
            ("gpt-5.6-luna", 1.67),
            ("gpt-6-astra", 73.5),
            ("gpt-6-sol", 14.7),
            ("gpt-6-luna", 0.735),
            ("gpt-6.1-sol", 14.6),
            ("gpt-6.1-terra", 7.30),
            ("gpt-6.2-sol", 14.6),
            ("gpt-6.2-astra", 58.4),
            ("gpt-6.3-astra", 58.4),
            ("gpt-6.2-cyber", 292.),
        ] {
            assert!((codex_cost(model, million, false).unwrap() - expected).abs() < 1e-10, "{model}");
        }
        assert_eq!(codex_cost("gpt-6.3-astra-unknown", million, false), None);
        let mut scan = CodexScan { model: Some("gpt-6.3-astra".into()), ..Default::default() };
        let mut total = 0;
        for (n, input) in [272_000, 272_001, 12].into_iter().enumerate() {
            total += input;
            let event = serde_json::json!({"type":"event_msg","payload":{"type":"token_count","info":{
                "total_token_usage":{"input_tokens":total,"cached_input_tokens":10*(n+1),"output_tokens":n+1},
                "last_token_usage":{"input_tokens":input,"cached_input_tokens":10,"output_tokens":1}
            }}});
            scan.record(&event);
            scan.record(&event);
        }
        let expected = (271_990. * 8. + 4. + 40. + 271_991. * 16. + 8. + 60. + 2. * 8. + 4. + 40.) / 1e6;
        assert!((scan.cost.unwrap() - expected).abs() < 1e-10);
    }

    #[test]
    fn codex_reports_a_running_total_with_cached_input_inside_its_input() {
        let line = |input: u64, cached: u64, output: u64| {
            format!(
                r#"{{"type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":{input},"cached_input_tokens":{cached},"output_tokens":{output}}}}}}}}}"#
            )
        };
        let text = format!(
            "{}\n{}\n{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"token_count\",\"info\":null}}}}\ncut off",
            line(10, 5, 1),
            line(1000, 900, 50)
        );
        let t = codex_tokens(&text).unwrap();
        assert_eq!(t, Tokens { input: 100, cached: 900, cache_write: 0, output: 50 }, "the last total that carries numbers");
        assert_eq!(t.total(), 1050);
        assert_eq!(t.cache_share(), Some(0.9));
        assert_eq!(codex_tokens("nothing here"), None);
    }

    #[test]
    fn a_claude_transcript_sums_each_reply_once_however_it_arrives() {
        let reply = |id: &str, input: u64, read: u64, write: u64, output: u64| {
            format!(
                r#"{{"type":"assistant","message":{{"id":"{id}","content":[],"usage":{{"input_tokens":{input},"cache_read_input_tokens":{read},"cache_creation_input_tokens":{write},"output_tokens":{output}}}}}}}"#
            )
        };
        let text = [
            r#"{"type":"user","message":{"content":"\"type\":\"assistant\" in a prompt, with \"usage\""}}"#.to_string(),
            reply("m1", 2, 100, 50, 10),
            reply("m1", 2, 100, 50, 40),
            reply("m2", 3, 200, 0, 5),
            "not json \"type\":\"assistant\" \"usage\"".to_string(),
        ]
        .join("\n")
            + "\n";
        let mut whole = ClaudeScan::default();
        whole.feed(text.as_bytes());
        let expected = Tokens { input: 5, cached: 300, cache_write: 50, output: 45 };
        assert_eq!(whole.total(), expected, "a reply written twice counts as its last line");
        // A reply whose lines are parted by another's still counts once.
        let mut parted = ClaudeScan::default();
        parted
            .feed(format!("{}\n{}\n{}\n", reply("m1", 2, 100, 50, 10), reply("m2", 3, 200, 0, 5), reply("m1", 2, 100, 50, 40)).as_bytes());
        assert_eq!(parted.total(), expected);
        // The same bytes in pieces that cut lines anywhere give the same sum.
        let mut pieces = ClaudeScan::default();
        for chunk in text.as_bytes().chunks(7) {
            pieces.feed(chunk);
        }
        assert_eq!(pieces.total(), expected);
        // A line still being written is not counted until its end arrives.
        let mut growing = ClaudeScan::default();
        let last = reply("m3", 1, 0, 0, 9);
        growing.feed(&last.as_bytes()[..last.len() - 4]);
        assert_eq!(growing.total(), Tokens::default());
        growing.feed(&last.as_bytes()[last.len() - 4..]);
        growing.feed(b"\n");
        assert_eq!(growing.total().output, 9);
    }

    #[test]
    fn spending_is_read_from_each_harness_own_record() {
        let dir = std::env::temp_dir().join(format!("machine-{}-{}", std::process::id(), line!()));
        let _ = fs::remove_dir_all(&dir);
        let state = StateDir::new(dir.join("state"));
        for sub in ["vitals", "vitals-raw", "spawns"] {
            fs::create_dir_all(state.path().join(sub)).unwrap();
        }
        let codex = dir.join("codex");
        let day = codex.join("sessions/2026/11/18");
        fs::create_dir_all(&day).unwrap();
        fs::create_dir_all(codex.join("sessions/2026/11/17")).unwrap();
        fs::write(
            day.join("rollout-2026-11-18T10-00-00-abc.jsonl"),
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":50,"cached_input_tokens":40,"output_tokens":7}}}}"#,
        )
        .unwrap();
        fs::write(state.path().join("spawns/t1.json"), r#"{"spawn":"s1","sessionId":"abc"}"#).unwrap();
        let transcript = dir.join("claude.jsonl");
        fs::write(&transcript, "{\"type\":\"assistant\",\"message\":{\"id\":\"m\",\"usage\":{\"input_tokens\":1,\"output_tokens\":2}}}\n")
            .unwrap();
        fs::write(
            state.path().join("vitals-raw/t2.json"),
            serde_json::json!({"spawn":"s2","report":{"transcript_path":transcript,"cost":{"total_cost_usd":1.5},"model":{"display_name":"Opus"}}}).to_string(),
        )
        .unwrap();
        fs::write(
            state.path().join("vitals/t3.json"),
            r#"{"spawn":"s3","usage":{"input":4,"cached":3,"cacheWrite":2,"output":1,"cost":0.25}}"#,
        )
        .unwrap();

        let mut spending = Spending::default();
        fs::write(state.path().join("spawns/t5.json"), r#"{"spawn":"s5"}"#).unwrap();
        let source = state.path().join("vitals-raw/t5.json");
        fs::write(&source, r#"{"spawn":"old","codexSessionId":"abc"}"#).unwrap();
        assert_eq!(spending.read(&state, &codex, "t5", "s5", "codex"), Spend::default());
        fs::write(&source, r#"{"spawn":"s5","codexSessionId":"abc"}"#).unwrap();
        let first_turn = spending.read(&state, &codex, "t5", "s5", "codex");
        fs::write(state.path().join("vitals-raw/t1.json"), r#"{"spawn":"s1","codexSessionId":"wrong"}"#).unwrap();
        let codex_spend = spending.read(&state, &codex, "t1", "s1", "codex");
        assert_eq!(first_turn, codex_spend);
        assert_eq!(codex_spend.tokens, Some(Tokens { input: 10, cached: 40, cache_write: 0, output: 7 }));
        assert_eq!(spending.read(&state, &codex, "t1", "other", "codex"), Spend::default(), "another session's record is not this one's");
        let child = day.join("rollout-x-child.jsonl");
        fs::write(&child, concat!(
            r#"{"type":"turn_context","payload":{"model":"gpt-5.6-luna"}}"#, "\n",
            r#"{"type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":20,"output_tokens":5}}}}"#, "\n"
        )).unwrap();
        fs::write(&source, r#"{"spawn":"s5","codexSessionId":"abc","children":["child","child","abc"]}"#).unwrap();
        for _ in 0..2 {
            let family = spending.read(&state, &codex, "t5", "s5", "codex");
            assert_eq!(family.tokens.unwrap().total(), 82);
            assert_eq!(family.cost, Some(10. / 1e6));
        }
        let claude = spending.read(&state, &codex, "t2", "s2", "claude");
        assert_eq!((claude.tokens.map(|t| t.total()), claude.cost, claude.model.as_deref()), (Some(3), Some(1.5), Some("Opus")));
        // The transcript grew: only what is new is read, and the sum follows.
        let mut more = fs::OpenOptions::new().append(true).open(&transcript).unwrap();
        io::Write::write_all(&mut more, b"{\"type\":\"assistant\",\"message\":{\"id\":\"n\",\"usage\":{\"output_tokens\":10}}}\n").unwrap();
        assert_eq!(spending.read(&state, &codex, "t2", "s2", "claude").tokens.map(|t| t.total()), Some(13));
        let children = transcript.with_extension("").join("subagents");
        fs::create_dir_all(&children).unwrap();
        fs::write(
            children.join("agent-x.jsonl"),
            concat!(
                r#"{"type": "assistant","message":{"id":"m","usage":{"input_tokens":1}}}"#,
                "\n",
                r#"{"type": "assistant","message":{"id":"child","usage":{"output_tokens":42}}}"#,
                "\n"
            ),
        )
        .unwrap();
        let family = spending.read(&state, &codex, "t2", "s2", "claude");
        assert_eq!(family.tokens.unwrap().total(), 55);
        assert_eq!(family.cost, Some(1.5));
        fs::create_dir_all(state.path().join("quests")).unwrap();
        fs::write(state.path().join("spawns/t6.json"), r#"{"spawn":"s6","sessionId":"claude"}"#).unwrap();
        fs::write(state.path().join("quests/t6.json"), serde_json::json!({"spawn":"s6","file":transcript}).to_string()).unwrap();
        let early = spending.read(&state, &codex, "t6", "s6", "claude");
        assert_eq!(early.tokens, family.tokens);
        assert_eq!(early.cost, None);
        let open = spending.read(&state, &codex, "t3", "s3", "opencode");
        assert_eq!((open.tokens.map(|t| t.total()), open.cost), (Some(10), Some(0.25)));
        assert_eq!(spending.read(&state, &codex, "t9", "s9", "opencode"), Spend::default());
        // A rollout that is not there is not looked for at every sample; a session under a new id is.
        fs::write(state.path().join("spawns/t4.json"), r#"{"spawn":"s4","sessionId":"later"}"#).unwrap();
        assert_eq!(spending.read(&state, &codex, "t4", "s4", "codex"), Spend::default());
        fs::write(
            day.join("rollout-2026-11-18T11-00-00-later.jsonl"),
            fs::read(day.join("rollout-2026-11-18T10-00-00-abc.jsonl")).unwrap(),
        )
        .unwrap();
        assert_eq!(spending.read(&state, &codex, "t4", "s4", "codex"), Spend::default(), "not looked for again so soon");
        fs::write(state.path().join("spawns/t4.json"), r#"{"spawn":"s4","sessionId":"abc"}"#).unwrap();
        assert!(spending.read(&state, &codex, "t4", "s4", "codex").tokens.is_some(), "another session id is looked up at once");
        spending.keep(&["t2:s2".to_string()]);
        assert!(spending.codex.is_empty() && spending.claude.len() == 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_series_keeps_the_recent_past_and_gives_the_spending_rate() {
        let mut s = Series::default();
        let load = Load { cpu: 0.5, rss_kb: 10, ..Default::default() };
        s.push(0, &load, Some(1000));
        s.push(30_000, &load, None);
        s.push(60_000, &load, Some(4000));
        s.push(90_000, &load, Some(4000));
        assert_eq!(s.cpu.len(), 4);
        assert_eq!(s.token_rate(90_000, 120_000), Some(2000.0), "3000 tokens in a minute and a half");
        assert_eq!(s.token_rate(90_000, 30_000), Some(0.0), "nothing in the last half minute");
        assert_eq!(s.token_rates(), [(60_000, 3000.0), (90_000, 0.0)]);
        assert_eq!((s.cpu_points()[1], s.span_ms()), ((30_000, 0.5), 90_000));
        // A total that fell is a session that began again, not negative spending.
        s.push(120_000, &load, Some(10));
        assert_eq!(s.token_rate(120_000, 60_000), Some(0.0));
        for n in 0..(KEPT as u64 + 20) {
            s.push(200_000 + n, &load, Some(n));
        }
        assert_eq!((s.at.len(), s.cpu.len(), s.rss_kb.len(), s.tokens.len()), (KEPT, KEPT, KEPT, KEPT));
        // What is older than the history's length goes, however few samples there are.
        s.push(200_000 + HISTORY_MS + 5000, &load, Some(7));
        assert_eq!((s.at.len(), s.tokens.len(), s.span_ms()), (1, 1, 0));
        // A clock set back starts the past again.
        s.push(100, &load, Some(8));
        assert_eq!((s.at.len(), s.span_ms()), (1, 0));
        assert_eq!(Series::default().token_rate(0, 1000), None);
    }

    #[test]
    fn amounts_read_as_a_person_would_write_them() {
        assert_eq!((memory(512), memory(350 * 1024), memory(1536 * 1024)), ("0 MB".into(), "350 MB".into(), "1.5 GB".into()));
        assert_eq!(
            (count(87.0), count(340_400.0), count(1_250_000.0), count(999_900.0)),
            ("87".into(), "340k".into(), "1.2M".into(), "1.0M".into())
        );
    }

    fn who(key: &str, name: &str, project: &str, idle: bool) -> Who {
        Who { key: key.into(), name: name.into(), project: project.into(), worktree: name.to_lowercase(), idle, remote: key.contains('/') }
    }

    fn heavy(cpu: f64, rss_mb: u64, program: &str) -> Load {
        Load { cpu, rss_kb: rss_mb * 1024, procs: 2, top: vec![Hog { name: program.into(), count: 1, cpu, rss_kb: rss_mb * 1024 }] }
    }

    fn field() -> (Vec<Who>, Snapshot, HashMap<String, Spend>, HashMap<String, Series>) {
        let people =
            vec![who("t1:s", "Mina", "/p/alpha", false), who("t2:s", "Miso", "/p/alpha", true), who("m/t3:s", "Vera", "/p/beta", true)];
        let mut snapshot = Snapshot::default();
        snapshot.sessions.insert("t1:s".into(), heavy(2.5, 900, "rustc"));
        snapshot.sessions.insert("t2:s".into(), heavy(0.0, 2048, "claude"));
        let mut spends = HashMap::new();
        let spent = |input, cached, cost| Spend {
            tokens: Some(Tokens { input, cached, cache_write: 0, output: 1000 }),
            cost: Some(cost),
            model: None,
            epoch: None,
        };
        spends.insert("t1:s".into(), spent(1_500_000, 500_000, 2.0));
        spends.insert("t2:s".into(), spent(10, 90, 0.5));
        let mut series: HashMap<String, Series> = HashMap::new();
        let s = series.entry("t1:s".into()).or_default();
        s.push(0, &Load::default(), Some(1000));
        s.push(30_000, &Load::default(), Some(4000));
        (people, snapshot, spends, series)
    }

    #[test]
    fn rows_carry_each_waifus_load_and_spending_and_order_by_the_chosen_measure() {
        let (people, snapshot, spends, series) = field();
        let mut rows = waifu_rows(&people, &snapshot, &spends, &series, 30_000, 60_000);
        assert_eq!(rows.len(), 3);
        let mina = &rows[0];
        assert_eq!((mina.name.as_str(), mina.place.as_str(), mina.idle), ("Mina", "alpha / mina", false));
        assert_eq!((mina.rate, mina.cost), (Some(6000.0), Some(2.0)), "3000 tokens in half a minute");
        assert!(rows[2].remote && rows[2].load == Load::default() && rows[2].tokens.is_none(), "a waifu elsewhere, with nothing known");
        sort_rows(&mut rows, Sort::Memory);
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Miso", "Mina", "Vera"]);
        sort_rows(&mut rows, Sort::Tokens);
        assert_eq!(rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["Mina", "Miso", "Vera"], "unknown comes last");
        sort_rows(&mut rows, Sort::Rate);
        assert_eq!(rows[0].name, "Mina");
    }

    #[test]
    fn a_projects_row_is_its_waifus_together() {
        let (people, snapshot, spends, series) = field();
        let waifus = waifu_rows(&people, &snapshot, &spends, &series, 30_000, 60_000);
        let mut rows = project_rows(&waifus, &people);
        sort_rows(&mut rows, Sort::Processor);
        assert_eq!(
            rows.iter().map(|r| (r.name.as_str(), r.place.as_str())).collect::<Vec<_>>(),
            [("alpha", "2 waifus"), ("beta", "1 waifu")]
        );
        let alpha = &rows[0];
        assert_eq!((alpha.load.cpu, alpha.load.rss_kb, alpha.load.procs), (2.5, 2948 * 1024, 4));
        assert_eq!(alpha.load.top.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["rustc", "claude"]);
        assert_eq!((alpha.tokens.map(|t| t.total()), alpha.cost, alpha.rate), (Some(2_002_100), Some(2.5), Some(6000.0)));
        assert_eq!((rows[1].tokens, rows[1].cost), (None, None), "nothing known stays unknown");
    }

    #[test]
    fn what_stands_out_is_said_in_a_sentence() {
        let (people, snapshot, spends, series) = field();
        let rows = waifu_rows(&people, &snapshot, &spends, &series, 30_000, 60_000);
        assert_eq!(
            insights(&rows),
            [
                "rustc under Mina keeps 2.5 cores busy.",
                "Miso is not working and holds 2.0 GB.",
                "Mina reads only 25% of the session's input from the cache."
            ]
        );
        assert!(insights(&[]).is_empty());
        let calm: Vec<Row> = rows.into_iter().filter(|r| r.name == "Vera").collect();
        assert!(insights(&calm).is_empty(), "nothing is said when nothing stands out");
    }

    #[test]
    fn the_ledger_keeps_what_sessions_spent_and_adds_it_up_by_quest() {
        let dir = std::env::temp_dir().join(format!("ledger-{}-{}", std::process::id(), line!()));
        let _ = fs::remove_dir_all(&dir);
        let mut ledger = Ledger::read(&dir);
        assert_eq!(ledger, Ledger::default(), "no file is an empty ledger");
        let told = |key: &'static str, quest: Option<(&'static str, &'static str)>| Told {
            key,
            character: "mina",
            project: "/p/alpha",
            agent: "claude",
            quest,
        };
        let spend = |total: u64, cost: Option<f64>| Spend {
            tokens: Some(Tokens { output: total, ..Default::default() }),
            cost,
            model: None,
            epoch: None,
        };
        assert!(!ledger.record(&told("t0:s", None), &Spend::default(), 1), "a session with nothing to tell leaves no entry");
        assert!(ledger.record(&told("t1:s", Some(("q1", "Fix search"))), &spend(100, Some(1.0)), 10));
        assert!(!ledger.record(&told("t1:s", Some(("q1", "Fix search"))), &spend(100, Some(1.0)), 20), "nothing new");
        assert_eq!(ledger.sessions["t1:s"].last_ms, 10);
        // Her count began again (a new transcript): what she had spent stays and the new count is added.
        assert!(ledger.record(&told("t1:s", Some(("q2", "Another"))), &spend(30, Some(0.25)), 30));
        let e = &ledger.sessions["t1:s"];
        assert_eq!(
            (e.tokens().map(|t| t.total()), e.cost(), e.quest.as_deref()),
            (Some(130), Some(1.25), Some("q1")),
            "and her quest stays"
        );
        // Where the record is known, another record is what says so, whatever the counts are; a price that
        // went on counting is not added twice, and a lower count from the same record is only a correction.
        let from = |epoch: &str, total: u64, cost: f64| Spend { epoch: Some(epoch.into()), ..spend(total, Some(cost)) };
        ledger.record(&told("t5:s", None), &from("a.jsonl", 100, 1.0), 31);
        ledger.record(&told("t5:s", None), &from("a.jsonl", 90, 1.0), 32);
        assert_eq!(ledger.sessions["t5:s"].tokens().map(|t| t.total()), Some(90));
        ledger.record(&told("t5:s", None), &from("b.jsonl", 500, 1.5), 33);
        let e = &ledger.sessions["t5:s"];
        assert_eq!((e.tokens().map(|t| t.total()), e.cost()), (Some(590), Some(1.5)));
        ledger.record(&told("t5:s", None), &from("c.jsonl", 1, 0.5), 34);
        assert_eq!((ledger.sessions["t5:s"].tokens().map(|t| t.total()), ledger.sessions["t5:s"].cost()), (Some(591), Some(2.0)));
        // A session that had spent before it took up a quest gives the quest only what came after.
        ledger.record(&told("t5:s", Some(("q5", "Late quest"))), &from("c.jsonl", 11, 0.75), 35);
        let q5 = &ledger.quests()["q5"];
        assert_eq!((q5.tokens.map(|t| t.total()), q5.cost), (Some(10), Some(0.25)));
        ledger.sessions.remove("t5:s");
        // An entry that does not change is still touched once a day, so that a session on the field is kept.
        assert!(!ledger.record(&told("t1:s", None), &spend(30, Some(0.25)), 1000));
        assert!(ledger.record(&told("t1:s", None), &spend(30, Some(0.25)), 30 + 25 * 3_600_000));
        ledger.sessions.get_mut("t1:s").unwrap().last_ms = 30;
        // A second attempt at the quest, by another session; and a session that is no quest's.
        ledger.record(&told("t2:s", Some(("q1", "Fix search, again"))), &spend(1000, None), 40);
        ledger.record(&told("t3:s", None), &spend(5, None), 50);
        let quests = ledger.quests();
        assert_eq!(quests.len(), 1);
        let q = &quests["q1"];
        assert_eq!((q.title.as_str(), q.sessions, q.tokens.map(|t| t.total()), q.cost), ("Fix search, again", 2, Some(1130), Some(1.25)));
        // It is read back as written, and old entries go.
        ledger.write(&dir).unwrap();
        assert_eq!(Ledger::read(&dir), ledger);
        assert!(ledger.prune(45 + LEDGER_KEEPS_MS) && ledger.sessions.len() == 1 && ledger.sessions.contains_key("t3:s"));
        fs::write(dir.join("machine-ledger.json"), "not json").unwrap();
        assert_eq!(Ledger::read(&dir), Ledger::default(), "an unreadable file is an empty ledger");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_quests_row_is_its_spending_with_the_load_of_who_works_on_it_now() {
        let (people, snapshot, spends, series) = field();
        let waifus = waifu_rows(&people, &snapshot, &spends, &series, 30_000, 60_000);
        let mut ledger = Ledger::default();
        let told = |key: &'static str, quest| Told { key, character: "x", project: "/p/alpha", agent: "codex", quest };
        ledger.record(&told("t1:s", Some(("q1", "Fix search"))), &spends["t1:s"], 1);
        ledger.record(
            &told("old:s", Some(("q1", "Fix search"))),
            &Spend { tokens: Some(Tokens { output: 99, ..Default::default() }), cost: None, model: None, epoch: None },
            1,
        );
        ledger.record(&told("gone:s", Some(("q9", "Long gone"))), &Spend { tokens: None, cost: Some(3.0), model: None, epoch: None }, 1);
        let live: HashMap<String, String> = [("t1:s".to_string(), "q1".to_string())].into();
        let states = |id: &str| (id == "q1").then(|| ("Fix the search".to_string(), "active".to_string()));
        let mut rows = quest_rows(&waifus, &live, &ledger, &states);
        sort_rows(&mut rows, Sort::Tokens);
        assert_eq!(rows.len(), 2);
        let q1 = &rows[0];
        assert_eq!((q1.key.as_str(), q1.name.as_str(), q1.place.as_str()), ("quest:q1", "Fix the search", "active · 2 sessions"));
        assert_eq!(
            (q1.tokens.map(|t| t.total()), q1.cost, q1.load.cpu, q1.rate, q1.members),
            (Some(2_001_099), Some(2.0), 2.5, Some(6000.0), 1)
        );
        let q9 = &rows[1];
        assert_eq!(
            (q9.name.as_str(), q9.place.as_str(), q9.tokens, q9.cost, q9.members),
            ("Long gone", "not on the board · 1 session", None, Some(3.0), 0)
        );
    }

    #[test]
    fn records_are_the_highest_rates_over_half_a_minute_at_least() {
        let mut all = Series::default();
        let mut records = Records::default();
        let at = |s: &mut Series, ms: u64, tokens: u64, cost: f64| {
            s.push(ms, &Load::default(), Some(tokens));
            s.push_cost(ms, cost);
        };
        at(&mut all, 0, 0, 0.0);
        at(&mut all, 10_000, 50_000, 1.0);
        assert!(!records.take(&all, 10_000, 60_000), "ten seconds are not enough to call it a rate");
        at(&mut all, 30_000, 60_000, 1.5);
        assert!(records.take(&all, 30_000, 60_000));
        assert_eq!((records.tokens_per_min, records.cost_per_min, records.tokens_at), (120_000.0, 3.0, 30_000));
        assert_eq!(all.cost_rate(30_000, 60_000), Some(3.0));
        // Slower later: the records stand.
        at(&mut all, 90_000, 61_000, 1.6);
        assert!(!records.take(&all, 90_000, 60_000));
        assert_eq!(records.cost_per_min, 3.0);
        // The ledger keeps them.
        let ledger = Ledger { records, ..Default::default() };
        let back: Ledger = serde_json::from_str(&serde_json::to_string(&ledger).unwrap()).unwrap();
        assert_eq!(back.records, records);
        let old: Ledger = serde_json::from_str(r#"{"sessions":{}}"#).unwrap();
        assert_eq!(old.records, Records::default());
    }
}
