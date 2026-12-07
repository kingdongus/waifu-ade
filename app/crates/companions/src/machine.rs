//! The Machine: where the processor, the memory and the tokens go, by waifu and by project, as it happens.
//!
//! The view samples only while it is shown: the process table every two seconds on a background thread, and
//! with it what each session has spent. The arithmetic is `companion_state::machine`; this file gathers,
//! orders and draws.
use crate::{DIM, GOLD, TEXT, core::Core, ui::hex};
use companion_chat::extras::Roster;
use companion_hub::world::{Member, Status, basename};
use companion_state::{
    StateDir,
    machine::{self, Hog, Ledger, Load, Row, Sample, Seat, Series, Snapshot, Sort, Spend, Spending, Tokens, Told, Who, insights},
    observe::ObservedQuest,
};
use gpui::{AnyElement, Context, Entity, PathBuilder, ScrollHandle, SharedString, Window, canvas, div, point, prelude::*, px};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Between two samples while the view is open.
const EVERY: Duration = Duration::from_secs(2);
/// Between two samples while it is closed: enough for a history to be there when it opens, and for a
/// session's spending to be on record before it ends.
const IDLE_EVERY_MS: u64 = 10_000;
/// The loop turns every two seconds and a sample is stamped when it is done: a little under the interval
/// is what lets the turn at ten seconds through.
const IDLE_SLACK_MS: u64 = 1000;
/// Not drawn for this long, the view is closed.
const SHOWN: Duration = Duration::from_secs(5);
/// The ledger is saved at most this often.
const SAVE_EVERY: Duration = Duration::from_secs(30);
/// The spending rate is taken over this much of the recent past. A reply's tokens are written when it ends, and a
/// waifu waiting on a long command writes none: over one minute the rate fell to 0 between replies.
const RATE_WINDOW_MS: u64 = 5 * 60_000;
/// A record is the highest rate over one minute: records stay comparable with those already kept.
const RECORD_WINDOW_MS: u64 = 60_000;

const PROCESSOR: u32 = 0x8fc7e8;
const MEMORY: u32 = 0xc7a3e8;
const TOKENS: u32 = 0x8fe3b8;
const COST: u32 = 0xe3c78f;
const WELL: u32 = 0x15131f;
const EDGE: u32 = 0x3d374b;

/// A row asks for its waifu's chat.
pub struct Open(pub String);
impl gpui::EventEmitter<Open> for MachineView {}
/// What the quests have spent changed.
pub struct Recorded;
impl gpui::EventEmitter<Recorded> for MachineView {}

const SORTS: [(Sort, &str, &str); 4] = [
    (Sort::Processor, "processor", "Processor"),
    (Sort::Memory, "memory", "Memory"),
    (Sort::Rate, "rate", "Tokens / min"),
    (Sort::Tokens, "tokens", "Tokens"),
];

/// What the rows stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Group {
    Waifus,
    Projects,
    Quests,
}

const GROUPS: [(Group, &str, &str); 3] =
    [(Group::Waifus, "waifus", "Waifus"), (Group::Projects, "projects", "Projects"), (Group::Quests, "quests", "Quests")];

/// What one sample brought back from the background.
struct Sampled {
    roots: Vec<(String, u32)>,
    sample: Sample,
    snapshot: Snapshot,
    spends: HashMap<String, Spend>,
    ram_kb: Option<u64>,
    /// The memory allocation, measured as the CLI measures it; none without the footprint helper.
    usage: Option<companion_state::allocation::Usage>,
}

pub struct MachineView {
    repo: PathBuf,
    roster: Arc<Roster>,
    state: StateDir,
    core: Entity<Core>,
    members: Vec<Member>,
    /// When the view was last drawn.
    seen: Option<Instant>,
    busy: bool,
    before: Option<Sample>,
    snapshot: Option<Snapshot>,
    /// Two samples have been taken, so processor use is known.
    measured: bool,
    spends: HashMap<String, Spend>,
    /// Where each session was rooted at the last sample.
    roots: HashMap<String, u32>,
    series: HashMap<String, Series>,
    /// The waifus together. Its token count is what they spent while the app ran: a session that joins
    /// brings its past with it, which is not spending now.
    all: Series,
    spent_open: u64,
    /// What the waifus have cost while the app ran, in US dollars: the cost line's running total.
    cost_open: f64,
    app_home: PathBuf,
    quests: std::rc::Rc<Vec<ObservedQuest>>,
    /// What every session spent, kept across their ends and the app's restarts.
    ledger: Ledger,
    ledger_dirty: bool,
    ledger_saved: Instant,
    /// The ledger added up by quest, made again when it changes.
    quest_spends: std::rc::Rc<std::collections::BTreeMap<String, machine::QuestSpend>>,
    spending: Arc<Mutex<Spending>>,
    cores: usize,
    ram_kb: u64,
    /// The settings the allocation is read from.
    settings: companion_state::settings::AppSettings,
    usage: Option<companion_state::allocation::Usage>,
    error: Option<String>,
    sort: Sort,
    group: Group,
    selected: Option<String>,
    scroll: ScrollHandle,
    /// The arrow keys' map of the choices, the rows and their buttons, by where they are drawn.
    nav: crate::keynav::KeyNav,
    /// Just opened: the keyboard goes to the first row once there is one.
    entering: crate::keynav::Entering,
    /// A redraw is already on its way.
    waking: bool,
}

/// How long the process table and the footprint helper may take: a sample that hangs would stop all the
/// ones after it, since one runs at a time.
const SAMPLE_TIMEOUT: Duration = Duration::from_secs(5);

/// A command's output, read as it comes (a long table fills a pipe), or an error once `limit` has passed.
fn output_within(command: &mut std::process::Command, limit: Duration) -> std::io::Result<std::process::Output> {
    use std::io::Read;
    let mut child = command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn()?;
    let mut stdout = child.stdout.take().ok_or_else(|| std::io::Error::other("no output"))?;
    let reader = std::thread::spawn(move || {
        let mut out = Vec::new();
        let _ = stdout.read_to_end(&mut out);
        out
    });
    let began = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if began.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "it did not answer in time"));
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    Ok(std::process::Output { status, stdout: reader.join().unwrap_or_default(), stderr: Vec::new() })
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl MachineView {
    pub fn new(repo: PathBuf, app_home: PathBuf, roster: Arc<Roster>, state: StateDir, core: Entity<Core>, cx: &mut Context<Self>) -> Self {
        let ledger = Ledger::read(&app_home);
        // A quit between two saves still leaves the last spending on record.
        cx.on_app_quit(|v: &mut Self, cx| {
            let save = std::mem::take(&mut v.ledger_dirty).then(|| (v.ledger.clone(), v.app_home.clone()));
            cx.background_executor().spawn(async move {
                if let Some((ledger, home)) = save
                    && let Err(e) = ledger.write(&home)
                {
                    eprintln!("machine ledger: {e}");
                }
            })
        })
        .detach();
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(EVERY).await;
                if this.update(cx, |v, cx| v.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            repo,
            roster,
            state,
            core,
            members: vec![],
            seen: None,
            busy: false,
            before: None,
            snapshot: None,
            measured: false,
            spends: HashMap::new(),
            roots: HashMap::new(),
            spent_open: 0,
            cost_open: 0.0,
            quests: Default::default(),
            quest_spends: std::rc::Rc::new(ledger.quests()),
            ledger,
            ledger_dirty: false,
            ledger_saved: Instant::now(),
            app_home,
            series: HashMap::new(),
            all: Series::default(),
            spending: Arc::new(Mutex::new(Spending::default())),
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            ram_kb: 0,
            settings: companion_state::settings::AppSettings::default(),
            usage: None,
            error: None,
            sort: Sort::Processor,
            group: Group::Waifus,
            selected: None,
            scroll: ScrollHandle::new(),
            nav: Default::default(),
            entering: Default::default(),
            waking: false,
        }
    }

    /// The quests as last observed: which session works on which.
    pub fn set_quests(&mut self, quests: std::rc::Rc<Vec<ObservedQuest>>) {
        self.quests = quests;
    }

    /// What each quest has spent over all its sessions, by quest id, for the views that show quests.
    pub fn quest_spends(&self) -> std::rc::Rc<std::collections::BTreeMap<String, machine::QuestSpend>> {
        self.quest_spends.clone()
    }

    /// The quest a session works on, with its title.
    fn quest_of(&self, terminal: &str, spawn: &str) -> Option<&ObservedQuest> {
        self.quests.iter().find(|q| q.attempt.as_ref().is_some_and(|a| a.spawn == spawn && a.terminal.as_deref() == Some(terminal)))
    }

    /// Who is on the field now.
    pub fn set_members(&mut self, members: &[Member], cx: &mut Context<Self>) {
        if self.members != members {
            self.members = members.to_vec();
            cx.notify();
        }
    }

    /// One line for the self-test.
    /// The panel was opened: the keyboard goes in once its rows are drawn.
    pub(crate) fn open(&mut self, cx: &mut Context<Self>) {
        self.entering.start();
        cx.notify();
    }
    pub(crate) fn debug_state(&self) -> String {
        format!(
            "rows={} sampled={} measured={} sort={} group={} quests={} recorded={} selected={:?} error={:?}",
            self.members.len(),
            self.snapshot.is_some(),
            self.measured,
            SORTS.iter().find(|s| s.0 == self.sort).map_or("", |s| s.1),
            GROUPS.iter().find(|g| g.0 == self.group).map_or("", |g| g.1),
            self.quest_spends.len(),
            self.ledger.sessions.len(),
            self.selected,
            self.error
        )
    }

    fn shown(&self) -> bool {
        self.seen.is_some_and(|at| at.elapsed() < SHOWN)
    }

    /// What each session has spent so far by its own report, in US dollars, by session key.
    pub fn costs(&self) -> HashMap<String, f64> {
        self.spends.iter().filter_map(|(k, s)| s.cost.map(|c| (k.clone(), c))).collect()
    }

    /// The settings changed: the allocation shown follows at once.
    pub fn set_settings(&mut self, settings: &companion_state::settings::AppSettings, cx: &mut Context<Self>) {
        let rules = |s: &companion_state::settings::AppSettings| (s.memory_percent, s.memory_gb, s.cpu_percent, s.cpu_cores);
        if rules(settings) != rules(&self.settings) {
            self.settings = settings.clone();
            if let Some(u) = self.usage.as_mut() {
                u.follow(settings);
            }
            cx.notify();
        }
    }

    /// Takes a sample: every turn of the loop while the view is shown, and now and then while it is not.
    fn tick(&mut self, cx: &mut Context<Self>) {
        let since = self.before.as_ref().map(|b| now_ms().saturating_sub(b.at_ms));
        // Two samples too close together would turn one step of the process table's clock into a burst.
        if self.busy || since.is_some_and(|ms| ms < if self.shown() { 1000 } else { IDLE_EVERY_MS - IDLE_SLACK_MS }) {
            return;
        }
        // Closed and with nobody on the field, there is nothing to keep a past of.
        if !self.shown() && self.members.is_empty() {
            return;
        }
        self.busy = true;
        let table = &self.core.read(cx).table;
        // Each local session with the process in its terminal's foreground.
        let sessions: Vec<(Member, Seat)> = self
            .members
            .iter()
            .map(|m| {
                let pid = (!m.terminal.contains('/'))
                    .then(|| table.get(&m.terminal).and_then(|t| t.foreground.as_ref()).and_then(|f| f["pid"].as_u64()))
                    .flatten()
                    .and_then(|p| u32::try_from(p).ok());
                (m.clone(), Seat { key: m.key(), foreground: pid, root_before: self.roots.get(&m.key()).copied() })
            })
            .collect();
        let (state, spending, before, need_ram) = (self.state.clone(), self.spending.clone(), self.before.clone(), self.ram_kb == 0);
        let (helper, settings) = (crate::helpers::helper_path(&self.app_home, "companion-process-memory"), self.settings.clone());
        let task = cx.background_executor().spawn(async move {
            let out = output_within(std::process::Command::new("/bin/ps").args(machine::PS_ARGS), SAMPLE_TIMEOUT)
                .map_err(|e| format!("Could not read the process table: {e}"))?;
            let mut sample = Sample { at_ms: now_ms(), procs: machine::parse_ps(&String::from_utf8_lossy(&out.stdout)) };
            if sample.procs.is_empty() {
                return Err("The process table came back empty.".to_string());
            }
            // Footprints, as `top` and Activity Monitor show them: resident sizes leave out what macOS has
            // compressed, which under memory pressure is most of it. The same reading measures the allocation.
            let footprints = output_within(&mut std::process::Command::new(&helper), SAMPLE_TIMEOUT)
                .ok()
                .filter(|o| o.status.success())
                .map(|o| companion_state::allocation::parse_helper(&String::from_utf8_lossy(&o.stdout)))
                .filter(|procs| !procs.is_empty());
            // Each process's processor use since the sample before, for the processor allocation.
            let cpu = before.as_ref().map(|b| machine::cpu_by_pid(Some(b), &sample));
            let usage = footprints.as_ref().map(|procs| {
                let by_pid: HashMap<u32, u64> = procs.iter().map(|p| (p.pid, p.footprint)).collect();
                for p in &mut sample.procs {
                    // The helper says 0 where it could not read a process: its resident size stays.
                    if let Some(bytes) = by_pid.get(&p.pid).filter(|b| **b > 0) {
                        p.rss_kb = bytes / 1024;
                    }
                }
                let installed = companion_state::allocation::Installed {
                    bytes: companion_state::allocation::installed_bytes(),
                    cores: companion_state::allocation::installed_cores(),
                };
                companion_state::allocation::Usage::measure(&settings, installed, procs, cpu.as_ref(), state.path())
            });
            let seats: Vec<Seat> =
                sessions.iter().map(|(_, s)| Seat { key: s.key.clone(), foreground: s.foreground, root_before: s.root_before }).collect();
            let roots = machine::roots(&sample.procs, &seats);
            let snapshot = machine::snapshot(before.as_ref(), &sample, &roots, std::process::id());
            let codex = companion_state::transcripts::Roots::discover().codex;
            let mut spending = spending.lock().unwrap_or_else(|e| e.into_inner());
            let keys: Vec<String> = sessions.iter().map(|(m, _)| m.key()).collect();
            spending.keep(&keys);
            let spends = sessions.iter().map(|(m, _)| (m.key(), spending.read(&state, &codex, &m.terminal, &m.spawn, &m.agent))).collect();
            let ram_kb = need_ram
                .then(|| std::process::Command::new("/usr/sbin/sysctl").args(["-n", "hw.memsize"]).output().ok())
                .flatten()
                .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok())
                .map(|bytes| bytes / 1024);
            Ok(Sampled { roots, sample, snapshot, spends, ram_kb, usage })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                match result {
                    Ok(s) => {
                        v.record(&s.spends, cx);
                        v.take(s);
                    }
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Puts what the sessions spent on record, each with the quest it works on.
    fn record(&mut self, spends: &HashMap<String, Spend>, cx: &mut Context<Self>) {
        let now = now_ms();
        let mut changed = self.ledger.prune(now);
        for m in &self.members {
            let Some(spend) = spends.get(&m.key()) else { continue };
            let quest = self.quest_of(&m.terminal, &m.spawn).map(|q| (q.id.clone(), q.title.clone()));
            let told = Told {
                key: &m.key(),
                character: &m.character,
                project: &m.project,
                agent: &m.agent,
                quest: quest.as_ref().map(|(id, title)| (id.as_str(), title.as_str())),
            };
            changed |= self.ledger.record(&told, spend, now);
        }
        if changed {
            self.ledger_dirty = true;
            let spends = self.ledger.quests();
            if spends != *self.quest_spends {
                self.quest_spends = std::rc::Rc::new(spends);
                cx.emit(Recorded);
            }
        }
        // Written off the main thread, and not at every sample. A write that failed is tried again.
        if self.ledger_dirty && self.ledger_saved.elapsed() >= SAVE_EVERY {
            self.ledger_dirty = false;
            self.ledger_saved = Instant::now();
            let (ledger, home) = (self.ledger.clone(), self.app_home.clone());
            let write = cx.background_executor().spawn(async move { ledger.write(&home) });
            cx.spawn(async move |this, cx| {
                if let Err(e) = write.await {
                    eprintln!("machine ledger: {e}");
                    let _ = this.update(cx, |v, _| v.ledger_dirty = true);
                }
            })
            .detach();
        }
    }

    fn take(&mut self, s: Sampled) {
        self.error = None;
        self.measured = self.before.is_some();
        if let Some(ram) = s.ram_kb {
            self.ram_kb = ram;
        }
        self.usage = s.usage.clone();
        // A setting changed while the sample was taken: the allocations are the ones set now.
        if let Some(u) = self.usage.as_mut() {
            u.follow(&self.settings);
        }
        let at = s.sample.at_ms;
        self.series.retain(|key, _| s.snapshot.sessions.contains_key(key) || s.spends.contains_key(key));
        for (key, spend) in &s.spends {
            let load = s.snapshot.sessions.get(key).cloned().unwrap_or_default();
            self.series.entry(key.clone()).or_default().push(at, &load, spend.tokens.map(|t| t.total()));
        }
        // What each session spent since the sample before, for the sessions that were known then.
        for (key, spend) in &s.spends {
            let was = self.spends.get(key);
            if let (Some(now), Some(was)) = (spend.tokens, was.and_then(|x| x.tokens)) {
                self.spent_open += now.total().saturating_sub(was.total());
            }
            if let (Some(now), Some(was)) = (spend.cost, was.and_then(|x| x.cost)) {
                self.cost_open += (now - was).max(0.0);
            }
        }
        let (cpu, rss_kb) = s.snapshot.sessions_total();
        let reported = s.spends.values().any(|x| x.tokens.is_some());
        self.all.push(at, &Load { cpu, rss_kb, ..Default::default() }, reported.then_some(self.spent_open));
        if s.spends.values().any(|x| x.cost.is_some()) {
            self.all.push_cost(at, self.cost_open);
        }
        // The highest rates ever measured are kept with the ledger.
        if self.ledger.records.take(&self.all, at, RECORD_WINDOW_MS) {
            self.ledger_dirty = true;
        }
        self.roots = s.roots.into_iter().collect();
        self.before = Some(s.sample);
        self.snapshot = Some(s.snapshot);
        self.spends = s.spends;
    }

    fn who(&self) -> Vec<Who> {
        self.members
            .iter()
            .map(|m| Who {
                key: m.key(),
                name: self.roster.characters.get(&m.character).map_or_else(|| m.character.clone(), |c| c.name.clone()),
                project: m.project.clone(),
                worktree: if m.name.is_empty() { basename(&m.worktree).to_string() } else { m.name.clone() },
                idle: matches!(Status::of(m.state.as_deref(), m.news), Status::Resting | Status::Finished),
                remote: m.terminal.contains('/'),
            })
            .collect()
    }

    fn member(&self, key: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.key() == key)
    }
}

/// A line through `points` (when, and how much; oldest first) in a box, across the time they cover and
/// scaled so that `top` reaches its upper edge.
fn spark(points: Vec<(u64, f32)>, top: f32, rgb: u32, w: f32, h: f32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let (Some(first), Some(last)) = (points.first().map(|p| p.0), points.last().map(|p| p.0)) else { return };
            if last <= first || top <= 0. {
                return;
            }
            let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            let mut path = PathBuilder::stroke(px(1.5));
            for (i, (at, v)) in points.iter().enumerate() {
                let x = at.saturating_sub(first) as f32 / (last - first) as f32;
                let p = point(px(x0 + w * x), px(y0 + h - 1. - (v / top).clamp(0., 1.) * (h - 2.)));
                if i == 0 { path.move_to(p) } else { path.line_to(p) }
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, hex(rgb));
            }
        },
    )
    .w(px(w))
    .h(px(h))
    .flex_none()
    .into_any_element()
}

/// A bar filled to `part` of `whole`.
fn bar(part: f64, whole: f64, rgb: u32, w: f32) -> gpui::Div {
    let share = if whole > 0. { (part / whole).clamp(0., 1.) as f32 } else { 0. };
    div().w(px(w)).h(px(6.)).flex_none().bg(hex(WELL)).child(div().h_full().w(px(w * share)).bg(hex(rgb)))
}

fn dim(text: impl Into<SharedString>) -> gpui::Div {
    div().text_size(px(crate::tokens::text::BODY)).text_color(hex(DIM)).child(text.into())
}

fn cores(cpu: f64) -> String {
    if cpu >= 0.995 { format!("{cpu:.1} cores") } else { format!("{:.0}%", cpu * 100.0) }
}

fn dollars(cost: f64) -> String {
    if cost >= 100.0 { format!("${cost:.0}") } else { format!("${cost:.2}") }
}

/// A bar over the allocation.
const OVER: u32 = 0xe07a6a;

/// The widths of the table's columns after the first, which takes what is left.
const COLS: [(&str, f32); 6] =
    [("Processor", 150.), ("Memory", 140.), ("Tokens / min", 96.), ("Tokens", 84.), ("Cost", 70.), ("Heaviest", 170.)];

impl MachineView {
    fn tile(label: &str, value: String, note: String, line: Option<AnyElement>) -> gpui::Div {
        div()
            .flex_1()
            .min_w(px(180.))
            .p(px(crate::tokens::space::M))
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::XS))
            .bg(hex(WELL))
            .border_1()
            .border_color(hex(EDGE))
            .child(dim(label.to_string()))
            .child(
                div()
                    .flex()
                    .items_end()
                    .justify_between()
                    .gap(px(crate::tokens::space::S))
                    .child(div().text_size(px(crate::tokens::text::PANEL)).text_color(hex(TEXT)).whitespace_nowrap().child(value))
                    .children(line),
            )
            // A note may have several lines: one each.
            .children(note.split('\n').map(|line| dim(line.to_string())).collect::<Vec<_>>())
    }

    /// The heavy commands the gate runs, has paused, or holds back: whose, what it holds or needs.
    fn jobs(&self) -> Option<gpui::Div> {
        let u = self.usage.as_ref().filter(|u| !u.jobs.is_empty())?;
        let who = |terminal: &str| {
            self.members
                .iter()
                .find(|m| m.terminal == terminal)
                .and_then(|m| self.roster.characters.get(&m.character).map(|c| c.name.clone()))
                .unwrap_or_else(|| if terminal.is_empty() { "A shell".into() } else { terminal.to_string() })
        };
        let gb = |b: u64| machine::memory(b / 1024);
        // Jobs written before the gate kept cores say none.
        let expects = |c: f64| {
            let n = c.round().max(1.0);
            if c > 0.0 { format!(" and {n:.0} core{}", if n == 1.0 { "" } else { "s" }) } else { String::new() }
        };
        let busy = |c: f64| if u.cores_in_use.is_some() { format!(", {} busy", cores(c)) } else { String::new() };
        Some(div().flex().flex_col().gap(px(2.)).children(u.jobs.iter().map(|now| {
            let j = &now.job;
            let (mark, what) = match j.state.as_str() {
                "running" => {
                    ("▶", format!("holds {}{}, expects up to {}{}", gb(now.holds), busy(now.cores), gb(j.reserve), expects(j.cores)))
                }
                "paused" => ("⏸", format!("paused to make room, holds {}", gb(now.holds))),
                _ => ("…", format!("waits for room, needs about {}{}", gb(j.reserve), expects(j.cores))),
            };
            let command: String = j.command.chars().take(90).collect();
            div()
                .flex()
                .gap(px(crate::tokens::space::S))
                .text_size(px(crate::tokens::text::BODY))
                .child(div().w(px(14.)).flex_none().text_color(hex(MEMORY)).child(mark))
                .child(div().flex_none().text_color(hex(TEXT)).child(who(&j.terminal)))
                .child(div().flex_none().text_color(hex(DIM)).child(what))
                .child(div().min_w_0().overflow_hidden().whitespace_nowrap().text_color(hex(DIM)).child(command))
        })))
    }

    fn totals(&self, snapshot: &Snapshot) -> gpui::Div {
        let (cpu, rss) = snapshot.sessions_total();
        let (all_cpu, _) = snapshot.total();
        let tokens: Vec<Tokens> = self.spends.values().filter_map(|s| s.tokens).collect();
        let total: u64 = tokens.iter().map(Tokens::total).sum();
        let costs: Vec<f64> = self.spends.values().filter_map(|s| s.cost).collect();
        let rate = self.all.token_rate(now_ms(), RATE_WINDOW_MS);
        let burn = self.all.cost_rate(now_ms(), RATE_WINDOW_MS);
        let records = self.ledger.records;
        let offset = companion_chat::time::local_utc_offset_min();
        let record = |value: String, at: u64| format!("Record {value} · {}", companion_chat::time::turn_label(at, now_ms(), offset));
        let cpu_line = self.all.cpu_points();
        let top = cpu_line.iter().map(|p| p.1).fold(1.0, f32::max);
        let rates = self.all.token_rates();
        let rate_top = rates.iter().map(|p| p.1).fold(1.0, f32::max);
        div()
            .flex()
            .flex_wrap()
            .gap(px(crate::tokens::space::M))
            .child(Self::tile(
                "Processor · the waifus",
                if self.measured { cores(cpu) } else { "Measuring…".into() },
                if self.measured {
                    format!("of {} cores · the whole Mac uses {}", self.cores, cores(all_cpu))
                } else {
                    format!("of {} cores", self.cores)
                },
                Some(spark(cpu_line, top, PROCESSOR, 120., 30.)),
            ))
            .child(Self::tile(
                "Memory · the waifus",
                machine::memory(rss),
                match (self.ram_kb > 0, self.usage.is_some()) {
                    (true, true) => format!("of {} in this Mac", machine::memory(self.ram_kb)),
                    (true, false) => format!("of {} in this Mac · resident memory, which reads low", machine::memory(self.ram_kb)),
                    _ => "resident memory".into(),
                },
                Some(bar(rss as f64, self.ram_kb as f64, MEMORY, 80.).into_any_element()),
            ))
            .children(self.usage.as_ref().map(|u| {
                let over = u.in_use > u.allocation;
                let rule = if self.settings.memory_gb > 0 {
                    "a fixed size".to_string()
                } else {
                    format!("{}% of {}", self.settings.memory_percent, machine::memory(u.installed / 1024))
                };
                let running = u.jobs.iter().filter(|j| j.job.state == "running").count();
                let paused = u.jobs.iter().filter(|j| j.job.state == "paused").count();
                let counts = [(running, "running"), (paused, "paused"), (u.waiting(), "waiting")]
                    .iter()
                    .filter(|(n, _)| *n > 0)
                    .map(|(n, what)| format!("{n} {what}"))
                    .collect::<Vec<_>>();
                Self::tile(
                    "Memory allocation",
                    machine::memory(u.in_use / 1024),
                    format!(
                        "of {} · {rule}{}\n{}",
                        machine::memory(u.allocation / 1024),
                        if over { " · over it: new work waits" } else { "" },
                        if counts.is_empty() {
                            "No heavy command runs or waits".into()
                        } else {
                            format!("Heavy commands: {}", counts.join(", "))
                        }
                    ),
                    // Narrower than a sparkline: its value ("24.1 GB") is wider than a processor share.
                    Some(bar(u.in_use as f64, u.allocation as f64, if over { OVER } else { MEMORY }, 80.).into_any_element()),
                )
            }))
            .children(self.usage.as_ref().map(|u| {
                let allocation = f64::from(u.cores_allocation);
                let over = u.cores_in_use.is_some_and(|c| c > allocation);
                let rule = if self.settings.cpu_cores > 0 {
                    "a fixed number".to_string()
                } else {
                    format!("{}% of {}", self.settings.cpu_percent, u.cores_installed)
                };
                let running = u.jobs.iter().filter(|j| j.job.state == "running").count();
                Self::tile(
                    "Processor allocation",
                    u.cores_in_use.map_or_else(|| "Measuring…".into(), cores),
                    format!(
                        "of {} cores · {rule}{}\n{}",
                        u.cores_allocation,
                        if over { " · over it: new heavy commands queue behind the running ones" } else { "" },
                        if running == 0 {
                            "Heavy commands run at a lower priority".to_string()
                        } else {
                            format!("{running} heavy command{} at a lower priority", if running == 1 { "" } else { "s" })
                        }
                    ),
                    Some(bar(u.cores_in_use.unwrap_or(0.0), allocation, if over { OVER } else { PROCESSOR }, 80.).into_any_element()),
                )
            }))
            .child(Self::tile(
                "Tokens · last 5 minutes",
                rate.map_or("—".into(), |r| format!("{} / min", machine::count(r))),
                if tokens.is_empty() {
                    "No session reports its tokens".into()
                } else if records.tokens_at > 0 {
                    format!(
                        "{} since these sessions began\n{}",
                        machine::count(total as f64),
                        record(format!("{} / min", machine::count(records.tokens_per_min)), records.tokens_at)
                    )
                } else {
                    format!("{} since these sessions began", machine::count(total as f64))
                },
                Some(spark(rates, rate_top, TOKENS, 120., 30.)),
            ))
            .child(Self::tile(
                "Estimated cost · last 5 minutes",
                burn.map_or_else(|| "—".into(), |b| format!("{} / min", dollars(b))),
                {
                    let spent = if costs.is_empty() {
                        "No priced usage available".to_string()
                    } else {
                        format!("{} since these sessions began", dollars(costs.iter().sum()))
                    };
                    let best = (records.cost_at > 0).then(|| record(format!("{} / min", dollars(records.cost_per_min)), records.cost_at));
                    match best {
                        Some(best) => {
                            format!("{spent}\n{best}\nCodex uses standard short-context API rates. Unpriced usage is excluded.")
                        }
                        None => format!("{spent}\nCodex uses standard short-context API rates. Unpriced usage is excluded."),
                    }
                },
                Some(spark(self.all.cost_rates(), self.all.cost_rates().iter().map(|p| p.1).fold(0.01, f32::max), COST, 120., 30.)),
            ))
    }

    fn head(&self, cx: &mut Context<Self>) -> gpui::Div {
        use crate::controls::{Tone, flat_toned};
        let mut row = div().flex().flex_wrap().items_center().gap(px(crate::tokens::space::S));
        for (group, id, label) in GROUPS {
            let key = format!("machine-group-{id}");
            let button = flat_toned(key.clone(), label, if self.group == group { Tone::Chosen } else { Tone::Plain });
            row = row.child(
                self.nav
                    .attach(crate::keynav::FREE, &key, button.relative(), cx)
                    .tab_index(0)
                    .relative()
                    .children(crate::probe::mark(&format!("machine-group-{id}")))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.group = group;
                        v.selected = None;
                        cx.notify();
                    })),
            );
        }
        row = row.child(dim("Heaviest first by").ml(px(crate::tokens::space::L)));
        for (sort, id, label) in SORTS {
            let key = format!("machine-sort-{id}");
            let button = flat_toned(key.clone(), label, if self.sort == sort { Tone::Chosen } else { Tone::Plain });
            row = row.child(
                self.nav
                    .attach(crate::keynav::FREE, &key, button.relative(), cx)
                    .tab_index(0)
                    .relative()
                    .children(crate::probe::mark(&format!("machine-sort-{id}")))
                    .on_click(cx.listener(move |v, _, _, cx| {
                        v.sort = sort;
                        cx.notify();
                    })),
            );
        }
        row.child(crate::ui::info(
            "machine-info",
            "Sampled every two seconds while this view is open and every ten while it is closed; the lines reach back half an hour at most. A quest's tokens and cost are those of every session that worked on it while the app was running. Processor use is what a waifu's processes used between two samples; a process that starts and ends in between is not seen. Memory is resident memory, which counts shared pages for each process that holds them. Tokens are what each harness records for its own session.",
        ))
    }

    fn columns() -> gpui::Div {
        let mut row = div()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::M))
            .px(px(crate::tokens::space::M))
            .child(dim("Who").flex_1().min_w(px(200.)));
        for (label, w) in COLS {
            row = row.child(dim(label).w(px(w)).flex_none());
        }
        row
    }

    /// The cells every row has after its first.
    fn cells(&self, r: &Row, peak_cpu: f64, peak_rss: u64) -> Vec<AnyElement> {
        let cell = |i: usize| div().w(px(COLS[i].1)).flex_none().text_size(px(crate::tokens::text::EMPHASIS)).text_color(hex(TEXT));
        let none = || "—".to_string();
        vec![
            cell(0)
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .child(div().w(px(62.)).flex_none().child(if r.remote {
                    "remote".to_string()
                } else if self.measured {
                    cores(r.load.cpu)
                } else {
                    "…".to_string()
                }))
                .child(bar(r.load.cpu, peak_cpu.max(1.0), PROCESSOR, 72.))
                .into_any_element(),
            cell(1)
                .flex()
                .items_center()
                .gap(px(crate::tokens::space::S))
                .child(div().w(px(62.)).flex_none().child(if r.remote { none() } else { machine::memory(r.load.rss_kb) }))
                .child(bar(r.load.rss_kb as f64, peak_rss.max(1) as f64, MEMORY, 62.))
                .into_any_element(),
            cell(2).child(r.rate.map_or_else(none, machine::count)).into_any_element(),
            cell(3).child(r.tokens.map_or_else(none, |t| machine::count(t.total() as f64))).into_any_element(),
            cell(4).child(r.cost.map_or_else(none, dollars)).into_any_element(),
            cell(5)
                .text_size(px(crate::tokens::text::BODY))
                .text_color(hex(DIM))
                .truncate()
                .child(r.load.top.first().map_or_else(none, |h| {
                    if self.measured && h.cpu >= 0.05 {
                        format!("{} · {}", h.name, cores(h.cpu))
                    } else {
                        format!("{} · {}", h.name, machine::memory(h.rss_kb))
                    }
                }))
                .into_any_element(),
        ]
    }

    fn row(&self, r: &Row, peak_cpu: f64, peak_rss: u64, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.selected.as_deref() == Some(&r.key);
        let key = r.key.clone();
        let mut who = div().flex_1().min_w(px(200.)).flex().items_center().gap(px(crate::tokens::space::S));
        let member = self.member(&r.key);
        let status = member.map(|m| Status::of(m.state.as_deref(), m.news));
        if let Some(m) = member {
            who = who.child(crate::ui::portrait(&self.repo, &m.character, "idle", 28., true));
        }
        who = who.child(
            div()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(crate::tokens::space::S))
                        .child(div().text_size(px(crate::tokens::text::EMPHASIS)).text_color(hex(TEXT)).truncate().child(r.name.clone()))
                        .children(status.map(|s| {
                            div()
                                .text_size(px(crate::tokens::text::CAPTION))
                                .text_color(hex(s.color()))
                                .whitespace_nowrap()
                                .child(s.label())
                        })),
                )
                .child(dim(r.place.clone()).truncate()),
        );
        let said = format!("{}, {}", r.name, r.place);
        let row_id = format!("machine-row-{}", r.key);
        let line = self
            .nav
            .attach(crate::keynav::FREE, &row_id, div().id(SharedString::from(row_id.clone())).relative(), cx)
            .children(crate::probe::mark(&format!("machine-row-{}", r.name)))
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::M))
            .px(px(crate::tokens::space::M))
            .py(px(6.))
            .border_1()
            .border_color(hex(if chosen { GOLD } else { EDGE }))
            .bg(hex(if chosen { 0x2b2838 } else { 0x1d1b2a }))
            .hover(|s| s.bg(hex(0x2b2838)))
            .cursor_pointer()
            .tab_index(0)
            .role(gpui::Role::Button)
            .aria_label(said)
            .aria_expanded(chosen)
            .focus_visible(|s| s.border_color(hex(0xeee9dd)))
            .child(who)
            .children(self.cells(r, peak_cpu, peak_rss))
            .on_click(cx.listener(move |v, _, _, cx| {
                v.selected = if v.selected.as_deref() == Some(&key) { None } else { Some(key.clone()) };
                cx.notify();
            }));
        if !chosen {
            return line.into_any_element();
        }
        div().flex().flex_col().child(line).child(self.detail(r, cx)).into_any_element()
    }

    /// Under a chosen row: its recent past, the programs behind its load, and where its tokens went.
    fn detail(&self, r: &Row, cx: &mut Context<Self>) -> gpui::Div {
        let mut left = div().flex().flex_col().gap(px(crate::tokens::space::XS)).w(px(330.)).flex_none();
        if let Some(s) = self.series.get(&r.key) {
            let cpu = s.cpu_points();
            let peak = cpu.iter().map(|p| p.1).fold(0., f32::max);
            let top = peak.max(1.0);
            let rates = s.token_rates();
            let rate_peak = rates.iter().map(|p| p.1).fold(0., f32::max);
            let rate_top = rate_peak.max(1.0);
            left = left
                .child(dim(format!("Processor · last {} · peak {}", span(s.span_ms()), cores(f64::from(peak)))))
                .child(spark(cpu, top, PROCESSOR, 320., 44.))
                .child(dim(format!("Tokens a minute · peak {}", machine::count(f64::from(rate_peak)))).mt(px(6.)))
                .child(spark(rates, rate_top, TOKENS, 320., 44.));
        }
        let mut programs = div().flex().flex_col().gap(px(2.)).flex_1().min_w(px(220.)).child(dim(format!(
            "{} process{} · heaviest programs",
            r.load.procs,
            if r.load.procs == 1 { "" } else { "es" }
        )));
        for Hog { name, count, cpu, rss_kb } in &r.load.top {
            programs = programs.child(
                div()
                    .flex()
                    .gap(px(crate::tokens::space::S))
                    .text_size(px(crate::tokens::text::BODY))
                    .text_color(hex(TEXT))
                    .child(div().flex_1().min_w_0().truncate().child(if *count > 1 { format!("{name} ×{count}") } else { name.clone() }))
                    .child(div().w(px(70.)).flex_none().child(if self.measured { cores(*cpu) } else { "…".into() }))
                    .child(div().w(px(70.)).flex_none().child(machine::memory(*rss_kb))),
            );
        }
        if r.remote {
            programs = programs.child(dim("This waifu runs on another machine: its processes are not read here."));
        }
        let mut spent = div().flex().flex_col().gap(px(2.)).w(px(250.)).flex_none();
        match r.tokens {
            Some(t) => {
                spent = spent.child(dim(match &r.model {
                    Some(model) => format!("Tokens · {model}"),
                    None => "Tokens".to_string(),
                }));
                let whole = t.total() as f64;
                for (label, n, rgb) in [
                    ("Read from the cache", t.cached, 0x6fa98c),
                    ("Written to the cache", t.cache_write, 0xd9bd7a),
                    ("Sent fresh", t.input, 0x8fc7e8),
                    ("Output", t.output, 0xe8a3c0),
                ] {
                    spent = spent.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(crate::tokens::space::S))
                            .text_size(px(crate::tokens::text::BODY))
                            .text_color(hex(TEXT))
                            .child(div().w(px(130.)).flex_none().child(label))
                            .child(div().w(px(46.)).flex_none().child(machine::count(n as f64)))
                            .child(bar(n as f64, whole, rgb, 60.)),
                    );
                }
            }
            None => spent = spent.child(dim("This session reports no token counts.")),
        }
        let mut body = div()
            .flex()
            .flex_wrap()
            .gap(px(crate::tokens::space::L))
            .p(px(crate::tokens::space::M))
            .bg(hex(WELL))
            .border_1()
            .border_color(hex(EDGE))
            .child(left)
            .child(programs)
            .child(spent);
        if let Some(terminal) = self.member(&r.key).map(|m| m.terminal.clone()) {
            body = body.child(
                crate::ui::icon_only(
                    self.nav.attach(crate::keynav::FREE, "machine-open", crate::controls::flat("machine-open", "").relative(), cx),
                    crate::ui::ActionIcon::Chat,
                    format!("Open {}'s chat", r.name),
                )
                .tab_index(0)
                .relative()
                .children(crate::probe::mark("machine-open"))
                .on_click(cx.listener(move |_, _, _, cx| cx.emit(Open(terminal.clone())))),
            );
        }
        body
    }

    /// What is not a waifu's: the app, the terminals' host, and the rest of the machine.
    fn rest(&self, label: &str, note: &str, load: &Load, peak_cpu: f64, peak_rss: u64) -> AnyElement {
        let r = Row {
            key: String::new(),
            name: label.to_string(),
            place: note.to_string(),
            members: 0,
            idle: false,
            remote: false,
            load: load.clone(),
            tokens: None,
            cost: None,
            model: None,
            rate: None,
        };
        div()
            .flex()
            .items_center()
            .gap(px(crate::tokens::space::M))
            .px(px(crate::tokens::space::M))
            .py(px(4.))
            .opacity(0.8)
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .flex()
                    .flex_col()
                    .child(div().text_size(px(crate::tokens::text::EMPHASIS)).text_color(hex(DIM)).child(r.name.clone()))
                    .child(dim(r.place.clone())),
            )
            .children(self.cells(&r, peak_cpu, peak_rss))
            .into_any_element()
    }
}

/// A length of time in words.
fn span(ms: u64) -> String {
    let seconds = ms / 1000;
    if seconds >= 120 { format!("{} min", seconds / 60) } else { format!("{seconds} s") }
}

impl Render for MachineView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.nav.reveal_pending(&[&self.scroll]);
        self.nav.begin(&[crate::keynav::FREE]);
        if self.entering.wants(window, cx) {
            self.nav.want(&[crate::keynav::FREE]);
        }
        let body = self.draw(cx);
        let ended = self.nav.end(window, cx);
        if ended.found {
            self.entering.stop();
        }
        if ended.moved.is_some() {
            cx.notify();
        }
        body.on_key_down(cx.listener(|v, ev: &gpui::KeyDownEvent, window, cx| {
            if !ev.keystroke.modifiers.modified() && v.nav.arrow(&ev.keystroke.key, window, cx, &[&v.scroll]).is_some() {
                cx.stop_propagation();
                cx.notify();
            }
        }))
    }
}

impl MachineView {
    fn draw(&mut self, cx: &mut Context<Self>) -> gpui::Stateful<gpui::Div> {
        // Opened after a pause: sample now, not at the loop's next turn.
        let fresh = !self.shown();
        self.seen = Some(Instant::now());
        if fresh {
            self.tick(cx);
        }
        // Being drawn is what keeps the sampling going, so the view asks to be drawn again while it is open.
        if !self.waking {
            self.waking = true;
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(EVERY).await;
                let _ = this.update(cx, |v, cx| {
                    v.waking = false;
                    cx.notify();
                });
            })
            .detach();
        }
        let mut root = div()
            .id("machine")
            .size_full()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::M))
            .font_family(crate::tokens::UI_FONT)
            .text_color(hex(TEXT));
        if let Some(e) = &self.error {
            root = root.child(div().text_color(hex(crate::tokens::ERROR)).child(e.clone()));
        }
        if self.snapshot.is_none() {
            return root.child(dim(if self.error.is_some() { "" } else { "Reading the process table…" }));
        }
        // Taken out for the drawing and put back after it: the snapshot is not copied for every frame.
        let snapshot = self.snapshot.take().unwrap_or_default();
        let who = self.who();
        let waifus = machine::waifu_rows(&who, &snapshot, &self.spends, &self.series, now_ms(), RATE_WINDOW_MS);
        let notes = if self.measured { insights(&waifus) } else { vec![] };
        let mut rows = match self.group {
            Group::Waifus => waifus,
            Group::Projects => machine::project_rows(&waifus, &who),
            Group::Quests => {
                let live: HashMap<String, String> =
                    self.members.iter().filter_map(|m| self.quest_of(&m.terminal, &m.spawn).map(|q| (m.key(), q.id.clone()))).collect();
                let states = |id: &str| self.quests.iter().find(|q| q.id == id).map(|q| (q.title.clone(), q.state.clone()));
                machine::quest_rows(&waifus, &live, &self.ledger, &states)
            }
        };
        machine::sort_rows(&mut rows, self.sort);
        let peak_cpu = rows.iter().map(|r| r.load.cpu).fold(0.0, f64::max).max(snapshot.other.cpu);
        let peak_rss = rows.iter().map(|r| r.load.rss_kb).max().unwrap_or(0).max(snapshot.other.rss_kb);
        root = root.child(self.totals(&snapshot));
        if !notes.is_empty() {
            root = root.child(div().flex().flex_col().gap(px(2.)).children(
                notes.into_iter().map(|n| div().text_size(px(crate::tokens::text::EMPHASIS)).text_color(hex(GOLD)).child(format!("◆ {n}"))),
            ));
        }
        root = root.children(self.jobs());
        root = root.child(self.head(cx)).child(Self::columns());
        let mut list = div()
            .id("machine-rows")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(crate::tokens::space::XS));
        if rows.is_empty() {
            list = list.child(
                dim(if self.group == Group::Quests { "No quest has spent anything on record yet." } else { "No waifu is on the field." })
                    .p(px(crate::tokens::space::M)),
            );
        }
        // The keyboard comes into the Machine on its first row.
        if let Some(first) = rows.first() {
            self.nav.home(crate::keynav::FREE, &format!("machine-row-{}", first.key));
        }
        for r in &rows {
            list = list.child(self.row(r, peak_cpu, peak_rss, cx));
        }
        list = list
            .child(div().h(px(crate::tokens::space::S)).flex_none())
            .child(self.rest("Waifu ADE", "this app, and what it starts", &snapshot.app, peak_cpu, peak_rss))
            .child(self.rest("herdr-core", "the terminals the sessions run in", &snapshot.host, peak_cpu, peak_rss))
            .child(self.rest("Everything else", "the rest of this Mac", &snapshot.other, peak_cpu, peak_rss));
        self.snapshot = Some(snapshot);
        root.child(list)
    }
}
