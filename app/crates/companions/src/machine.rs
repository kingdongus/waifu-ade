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
    machine::{self, Hog, Load, Row, Sample, Seat, Series, Snapshot, Sort, Spend, Spending, Tokens, Who, insights},
};
use gpui::{AnyElement, Context, Entity, PathBuilder, ScrollHandle, SharedString, Window, canvas, div, point, prelude::*, px};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

/// Between two samples.
const EVERY: Duration = Duration::from_secs(2);
/// Not drawn for this long, the view is closed: sampling stops.
const SHOWN: Duration = Duration::from_secs(5);
/// The spending rate is taken over this much of the recent past.
const RATE_WINDOW_MS: u64 = 60_000;

const PROCESSOR: u32 = 0x8fc7e8;
const MEMORY: u32 = 0xc7a3e8;
const TOKENS: u32 = 0x8fe3b8;
const WELL: u32 = 0x15131f;
const EDGE: u32 = 0x3d374b;

/// A row asks for its waifu's chat.
pub struct Open(pub String);
impl gpui::EventEmitter<Open> for MachineView {}

const SORTS: [(Sort, &str, &str); 4] = [
    (Sort::Processor, "processor", "Processor"),
    (Sort::Memory, "memory", "Memory"),
    (Sort::Rate, "rate", "Tokens / min"),
    (Sort::Tokens, "tokens", "Tokens"),
];

/// What one sample brought back from the background.
struct Sampled {
    roots: Vec<(String, u32)>,
    sample: Sample,
    snapshot: Snapshot,
    spends: HashMap<String, Spend>,
    ram_kb: Option<u64>,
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
    /// The waifus together. Its token count is what they spent while the view was open: a session that
    /// joins brings its past with it, which is not spending now.
    all: Series,
    spent_open: u64,
    spending: Arc<Mutex<Spending>>,
    cores: usize,
    ram_kb: u64,
    error: Option<String>,
    sort: Sort,
    by_project: bool,
    selected: Option<String>,
    scroll: ScrollHandle,
    /// A redraw is already on its way.
    waking: bool,
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

impl MachineView {
    pub fn new(repo: PathBuf, roster: Arc<Roster>, state: StateDir, core: Entity<Core>, cx: &mut Context<Self>) -> Self {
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
            series: HashMap::new(),
            all: Series::default(),
            spending: Arc::new(Mutex::new(Spending::default())),
            cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
            ram_kb: 0,
            error: None,
            sort: Sort::Processor,
            by_project: false,
            selected: None,
            scroll: ScrollHandle::new(),
            waking: false,
        }
    }

    /// Who is on the field now.
    pub fn set_members(&mut self, members: &[Member], cx: &mut Context<Self>) {
        if self.members != members {
            self.members = members.to_vec();
            cx.notify();
        }
    }

    /// One line for the self-test.
    pub(crate) fn debug_state(&self) -> String {
        format!(
            "rows={} sampled={} measured={} sort={} by_project={} selected={:?} error={:?}",
            self.members.len(),
            self.snapshot.is_some(),
            self.measured,
            SORTS.iter().find(|s| s.0 == self.sort).map_or("", |s| s.1),
            self.by_project,
            self.selected,
            self.error
        )
    }

    fn shown(&self) -> bool {
        self.seen.is_some_and(|at| at.elapsed() < SHOWN)
    }

    /// Takes a sample while the view is shown. Closed, it forgets the last one: the next opening starts afresh,
    /// since processor use is the difference between two samples close together.
    fn tick(&mut self, cx: &mut Context<Self>) {
        if !self.shown() {
            self.before = None;
            self.measured = false;
            return;
        }
        // Two samples too close together would turn one step of the process table's clock into a burst.
        if self.busy || self.before.as_ref().is_some_and(|b| now_ms().saturating_sub(b.at_ms) < 1000) {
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
        let task = cx.background_executor().spawn(async move {
            let out = std::process::Command::new("/bin/ps")
                .args(machine::PS_ARGS)
                .output()
                .map_err(|e| format!("Could not read the process table: {e}"))?;
            let sample = Sample { at_ms: now_ms(), procs: machine::parse_ps(&String::from_utf8_lossy(&out.stdout)) };
            if sample.procs.is_empty() {
                return Err("The process table came back empty.".to_string());
            }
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
            Ok(Sampled { roots, sample, snapshot, spends, ram_kb })
        });
        cx.spawn(async move |this, cx| {
            let result = task.await;
            let _ = this.update(cx, |v, cx| {
                v.busy = false;
                match result {
                    Ok(s) => v.take(s),
                    Err(e) => v.error = Some(e),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn take(&mut self, s: Sampled) {
        self.error = None;
        self.measured = self.before.is_some();
        if let Some(ram) = s.ram_kb {
            self.ram_kb = ram;
        }
        let at = s.sample.at_ms;
        self.series.retain(|key, _| s.snapshot.sessions.contains_key(key) || s.spends.contains_key(key));
        for (key, spend) in &s.spends {
            let load = s.snapshot.sessions.get(key).cloned().unwrap_or_default();
            self.series.entry(key.clone()).or_default().push(at, &load, spend.tokens.map(|t| t.total()));
        }
        // What each session spent since the sample before, for the sessions that were known then.
        for (key, spend) in &s.spends {
            if let (Some(now), Some(was)) = (spend.tokens, self.spends.get(key).and_then(|x| x.tokens)) {
                self.spent_open += now.total().saturating_sub(was.total());
            }
        }
        let (cpu, rss_kb) = s.snapshot.sessions_total();
        let reported = s.spends.values().any(|x| x.tokens.is_some());
        self.all.push(at, &Load { cpu, rss_kb, ..Default::default() }, reported.then_some(self.spent_open));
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

/// A line through `values` (oldest first) in a box, scaled so that `top` reaches its upper edge.
fn spark(values: Vec<f32>, top: f32, rgb: u32, w: f32, h: f32) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            if values.len() < 2 || top <= 0. {
                return;
            }
            let (x0, y0, w, h) = (f32::from(b.origin.x), f32::from(b.origin.y), f32::from(b.size.width), f32::from(b.size.height));
            let step = w / (values.len() - 1) as f32;
            let mut path = PathBuilder::stroke(px(1.5));
            for (i, v) in values.iter().enumerate() {
                let p = point(px(x0 + step * i as f32), px(y0 + h - 1. - (v / top).clamp(0., 1.) * (h - 2.)));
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
            .child(dim(note))
    }

    fn totals(&self, snapshot: &Snapshot) -> gpui::Div {
        let (cpu, rss) = snapshot.sessions_total();
        let (all_cpu, _) = snapshot.total();
        let tokens: Vec<Tokens> = self.spends.values().filter_map(|s| s.tokens).collect();
        let total: u64 = tokens.iter().map(Tokens::total).sum();
        let costs: Vec<f64> = self.spends.values().filter_map(|s| s.cost).collect();
        let rate = self.all.token_rate(now_ms(), RATE_WINDOW_MS);
        let cpu_line: Vec<f32> = self.all.cpu.iter().copied().collect();
        let top = cpu_line.iter().copied().fold(1.0, f32::max);
        let rates = self.all.token_rates();
        let rate_top = rates.iter().copied().fold(1.0, f32::max);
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
                if self.ram_kb > 0 { format!("of {} in this Mac", machine::memory(self.ram_kb)) } else { "resident memory".into() },
                Some(bar(rss as f64, self.ram_kb as f64, MEMORY, 120.).into_any_element()),
            ))
            .child(Self::tile(
                "Tokens · now",
                rate.map_or("—".into(), |r| format!("{} / min", machine::count(r))),
                if tokens.is_empty() {
                    "No session reports its tokens".into()
                } else {
                    format!("{} since these sessions began", machine::count(total as f64))
                },
                Some(spark(rates, rate_top, TOKENS, 120., 30.)),
            ))
            .child(Self::tile(
                "Cost · these sessions",
                if costs.is_empty() { "—".into() } else { dollars(costs.iter().sum()) },
                "As Claude Code and OpenCode price it. Codex gives no price.".into(),
                None,
            ))
    }

    fn head(&self, cx: &mut Context<Self>) -> gpui::Div {
        use crate::controls::{Tone, flat_toned};
        let mut row = div().flex().flex_wrap().items_center().gap(px(crate::tokens::space::S));
        for (project, label) in [(false, "Waifus"), (true, "Projects")] {
            row = row.child(
                flat_toned(
                    format!("machine-group-{}", label.to_lowercase()),
                    label,
                    if self.by_project == project { Tone::Chosen } else { Tone::Plain },
                )
                .tab_index(0)
                .relative()
                .children(crate::probe::mark(&format!("machine-group-{}", label.to_lowercase())))
                .on_click(cx.listener(move |v, _, _, cx| {
                    v.by_project = project;
                    v.selected = None;
                    cx.notify();
                })),
            );
        }
        row = row.child(dim("Heaviest first by").ml(px(crate::tokens::space::L)));
        for (sort, id, label) in SORTS {
            row = row.child(
                flat_toned(format!("machine-sort-{id}"), label, if self.sort == sort { Tone::Chosen } else { Tone::Plain })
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
            "Sampled every two seconds while this view is open. Processor use is what a waifu's processes used between two samples; a process that starts and ends in between is not seen. Memory is resident memory, which counts shared pages for each process that holds them. Tokens are what each harness records for its own session.",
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
        let line = div()
            .id(SharedString::from(format!("machine-row-{}", r.key)))
            .relative()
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
            .focusable()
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
            let cpu: Vec<f32> = s.cpu.iter().copied().collect();
            let top = cpu.iter().copied().fold(1.0, f32::max);
            let rates = s.token_rates();
            let rate_top = rates.iter().copied().fold(1.0, f32::max);
            left = left
                .child(dim(format!(
                    "Processor · last {} · peak {}",
                    span(cpu.len()),
                    cores(f64::from(cpu.iter().copied().fold(0., f32::max)))
                )))
                .child(spark(cpu, top, PROCESSOR, 320., 44.))
                .child(
                    dim(format!("Tokens a minute · peak {}", machine::count(f64::from(rates.iter().copied().fold(0., f32::max)))))
                        .mt(px(6.)),
                )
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
            programs = programs.child(dim("She runs on another machine: its processes are not read here."));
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
                    crate::controls::flat("machine-open", ""),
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

/// How long `samples` samples cover, in words.
fn span(samples: usize) -> String {
    let seconds = samples as u64 * EVERY.as_secs();
    if seconds >= 120 { format!("{} min", seconds / 60) } else { format!("{seconds} s") }
}

impl Render for MachineView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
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
        let mut rows = if self.by_project { machine::project_rows(&waifus, &who) } else { waifus };
        machine::sort_rows(&mut rows, self.sort);
        let peak_cpu = rows.iter().map(|r| r.load.cpu).fold(0.0, f64::max).max(snapshot.other.cpu);
        let peak_rss = rows.iter().map(|r| r.load.rss_kb).max().unwrap_or(0).max(snapshot.other.rss_kb);
        root = root.child(self.totals(&snapshot));
        if !notes.is_empty() {
            root = root.child(div().flex().flex_col().gap(px(2.)).children(
                notes.into_iter().map(|n| div().text_size(px(crate::tokens::text::EMPHASIS)).text_color(hex(GOLD)).child(format!("◆ {n}"))),
            ));
        }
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
            list = list.child(dim("No waifu is on the field.").p(px(crate::tokens::space::M)));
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
