//! The memory and processor allocations, as the app reads them: the sizes the user set, what is in use
//! against them, and the heavy commands the CLI's gate runs, pauses or holds back. The rules are
//! `src/memory.ts`'s: the shares or sizes from the settings, footprints from the native helper, and what
//! counts as started through the app. Everything here reads; the CLI writes the job files.

use crate::settings::{AppSettings, CPU_PERCENT, MEMORY_PERCENT};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::Path;

pub const GB: u64 = 1024 * 1024 * 1024;

/// The allocation in bytes: an absolute size if one is set (at most the installed memory), else the share
/// (`allocationBytes` in `src/memory.ts`).
pub fn allocation_bytes(settings: &AppSettings, installed: u64) -> u64 {
    if settings.memory_gb > 0 {
        return (u64::from(settings.memory_gb) * GB).min(installed);
    }
    let percent = settings.memory_percent.clamp(*MEMORY_PERCENT.start(), *MEMORY_PERCENT.end());
    // As the CLI: the share of the installed memory, rounded down.
    (u128::from(installed) * u128::from(percent) / 100) as u64
}

/// The processor allocation in cores: a number of cores if one is set (at most the installed ones), else the
/// share, rounded, and at least one (`allocationCores` in `src/memory.ts`).
pub fn allocation_cores(settings: &AppSettings, installed: u32) -> u32 {
    if settings.cpu_cores > 0 {
        return settings.cpu_cores.min(installed.max(1));
    }
    let percent = settings.cpu_percent.clamp(*CPU_PERCENT.start(), *CPU_PERCENT.end());
    ((f64::from(installed) * f64::from(percent) / 100.0).round() as u32).max(1)
}

/// The cores this Mac has (`hw.ncpu`, as the CLI's `os.availableParallelism()`); at least one.
pub fn installed_cores() -> u32 {
    std::thread::available_parallelism().map_or(1, |n| n.get() as u32)
}

/// The memory this Mac has, in bytes (`hw.memsize`); 0 when it cannot be read. A good reading is kept, a
/// failed one is tried again the next time.
pub fn installed_bytes() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static INSTALLED: AtomicU64 = AtomicU64::new(0);
    let known = INSTALLED.load(Ordering::Relaxed);
    if known > 0 {
        return known;
    }
    let read = std::process::Command::new("/usr/sbin/sysctl")
        .args(["-n", "hw.memsize"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
        .unwrap_or(0);
    INSTALLED.store(read, Ordering::Relaxed);
    read
}

/// One process, as the helper (`native/process-memory.swift`) prints it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub pgid: u32,
    /// Bytes, compressed memory included: what `top` shows as MEM.
    pub footprint: u64,
    /// When it started, in seconds since 1970.
    pub start: u64,
    pub cwd: String,
    pub name: String,
}

/// The helper's lines: pid, ppid, pgid, footprint, start, cwd, name, tab-separated.
pub fn parse_helper(text: &str) -> Vec<Proc> {
    text.lines()
        .filter_map(|line| {
            let mut f = line.splitn(7, '\t');
            let mut num = || f.next()?.parse::<u64>().ok();
            let (pid, ppid, pgid, footprint, start) = (num()?, num()?, num()?, num()?, num()?);
            let (cwd, name) = (f.next()?.to_string(), f.next()?.to_string());
            Some(Proc { pid: pid as u32, ppid: ppid as u32, pgid: pgid as u32, footprint, start, cwd, name })
        })
        .collect()
}

/// A folder of companion worktrees (`.<project>-companions/`).
fn in_companions(cwd: &str) -> bool {
    cwd.split('/').any(|part| part.len() > ".-companions".len() && part.starts_with('.') && part.ends_with("-companions"))
}

/// What counts as started through Waifu ADE: herdr-core and everything under it, what runs in a companion
/// worktree, and the gated jobs' process groups, each with everything under it (`trackedPids`).
pub fn tracked(procs: &[Proc], job_groups: &[u32]) -> HashSet<u32> {
    let groups: HashSet<u32> = job_groups.iter().copied().filter(|g| *g > 1).collect();
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for p in procs {
        children.entry(p.ppid).or_default().push(p.pid);
    }
    let mut out = HashSet::new();
    let mut stack: Vec<u32> =
        procs.iter().filter(|p| groups.contains(&p.pgid) || p.name == "herdr-core" || in_companions(&p.cwd)).map(|p| p.pid).collect();
    while let Some(pid) = stack.pop() {
        if out.insert(pid) {
            stack.extend(children.get(&pid).into_iter().flatten());
        }
    }
    out
}

/// A job's processes: its process group, and any descendant that left it.
pub fn group_members(procs: &[Proc], pgid: u32) -> HashSet<u32> {
    let mut mine: HashSet<u32> = procs.iter().filter(|p| pgid > 1 && p.pgid == pgid).map(|p| p.pid).collect();
    loop {
        let more: Vec<u32> = procs.iter().filter(|p| !mine.contains(&p.pid) && mine.contains(&p.ppid)).map(|p| p.pid).collect();
        if more.is_empty() {
            break;
        }
        mine.extend(more);
    }
    mine
}

/// What a job's process group holds, and any descendant that left it (`jobFootprint`).
pub fn group_footprint(procs: &[Proc], pgid: u32) -> u64 {
    let mine = group_members(procs, pgid);
    procs.iter().filter(|p| mine.contains(&p.pid)).map(|p| p.footprint).sum()
}

/// A heavy command the gate runs, has paused, or holds back (a file in `<state>/memory/jobs/`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Job {
    pub pid: u32,
    #[serde(default)]
    pub pgid: u32,
    #[serde(default)]
    pub command: String,
    #[serde(default)]
    pub cwd: String,
    /// What it is expected to need at its peak.
    #[serde(default)]
    pub reserve: u64,
    #[serde(default)]
    pub peak: u64,
    /// The cores it is expected to keep busy.
    #[serde(default)]
    pub cores: f64,
    /// `waiting`, `running` or `paused`.
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub queued_at: u64,
    #[serde(default)]
    pub started_at: u64,
    /// The waifu's terminal, when a session ran it.
    #[serde(default)]
    pub terminal: String,
    #[serde(default)]
    pub pid_start: Option<u64>,
}

/// The jobs whose process is in `procs` (and started when the job says): a file left by a process that has
/// ended, or whose pid another process has since, is not shown. The CLI removes such files.
pub fn read_jobs(state: &Path, procs: &[Proc]) -> Vec<Job> {
    let by_pid: HashMap<u32, &Proc> = procs.iter().map(|p| (p.pid, p)).collect();
    let mut jobs: Vec<Job> = std::fs::read_dir(state.join("memory/jobs"))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_str::<Job>(&std::fs::read_to_string(e.path()).ok()?).ok())
        .filter(|j| by_pid.get(&j.pid).is_some_and(|p| j.pid_start.is_none_or(|s| p.start.abs_diff(s) <= 2)))
        .collect();
    jobs.sort_by_key(|j| (j.queued_at, j.pid));
    jobs
}

/// A job as measured: what it holds now and the cores it keeps busy.
#[derive(Debug, Clone, PartialEq)]
pub struct JobNow {
    pub job: Job,
    pub holds: u64,
    pub cores: f64,
}

/// The allocations at a moment.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Usage {
    pub allocation: u64,
    pub installed: u64,
    /// All tracked memory now.
    pub in_use: u64,
    /// The processor allocation and the Mac's cores.
    pub cores_allocation: u32,
    pub cores_installed: u32,
    /// The cores all tracked processes keep busy now; `None` until two samples of the process table say.
    pub cores_in_use: Option<f64>,
    /// Running and paused jobs, then the waiting ones.
    pub jobs: Vec<JobNow>,
}

/// The installed memory and cores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Installed {
    pub bytes: u64,
    pub cores: u32,
}

impl Usage {
    /// `cpu`: each process's processor use in cores, from two samples of the process table; `None` before
    /// there are two.
    pub fn measure(settings: &AppSettings, installed: Installed, procs: &[Proc], cpu: Option<&HashMap<u32, f64>>, state: &Path) -> Usage {
        let jobs = read_jobs(state, procs);
        let groups: Vec<u32> = jobs.iter().map(|j| j.pgid).collect();
        let ids = tracked(procs, &groups);
        let in_use = procs.iter().filter(|p| ids.contains(&p.pid)).map(|p| p.footprint).sum();
        let cores_of = |pids: &HashSet<u32>| cpu.map_or(0.0, |c| pids.iter().filter_map(|p| c.get(p)).sum());
        let mut jobs: Vec<JobNow> = jobs
            .into_iter()
            .map(|job| {
                if job.state == "waiting" {
                    return JobNow { job, holds: 0, cores: 0.0 };
                }
                let mine = group_members(procs, job.pgid);
                let holds = procs.iter().filter(|p| mine.contains(&p.pid)).map(|p| p.footprint).sum();
                JobNow { cores: cores_of(&mine), job, holds }
            })
            .collect();
        jobs.sort_by_key(|j| (j.job.state == "waiting", j.job.queued_at));
        Usage {
            allocation: allocation_bytes(settings, installed.bytes),
            installed: installed.bytes,
            in_use,
            cores_allocation: allocation_cores(settings, installed.cores),
            cores_installed: installed.cores,
            cores_in_use: cpu.map(|_| cores_of(&ids)),
            jobs,
        }
    }

    /// The settings changed: both allocations follow.
    pub fn follow(&mut self, settings: &AppSettings) {
        self.allocation = allocation_bytes(settings, self.installed);
        self.cores_allocation = allocation_cores(settings, self.cores_installed);
    }

    pub fn waiting(&self) -> usize {
        self.jobs.iter().filter(|j| j.job.state == "waiting").count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(pid: u32, ppid: u32, pgid: u32, cwd: &str, name: &str) -> Proc {
        Proc { pid, ppid, pgid, footprint: GB, start: 1000, cwd: cwd.into(), name: name.into() }
    }

    #[test]
    fn the_allocation_is_read_as_the_cli_reads_it() {
        let installed = 48 * GB;
        let s = |percent, gb| AppSettings { memory_percent: percent, memory_gb: gb, ..AppSettings::default() };
        assert_eq!(allocation_bytes(&AppSettings::default(), installed), installed * 60 / 100);
        assert_eq!(allocation_bytes(&s(50, 0), installed), 24 * GB);
        assert_eq!(allocation_bytes(&s(3, 0), installed), installed * 10 / 100, "at least 10%");
        assert_eq!(allocation_bytes(&s(60, 24), installed), 24 * GB, "a size wins over the share");
        assert_eq!(allocation_bytes(&s(60, 99), installed), installed, "never more than there is");
    }

    #[test]
    fn the_processor_allocation_is_read_as_the_cli_reads_it() {
        let s = |percent, cores| AppSettings { cpu_percent: percent, cpu_cores: cores, ..AppSettings::default() };
        assert_eq!(allocation_cores(&AppSettings::default(), 18), 11, "60% of 18, rounded");
        assert_eq!(allocation_cores(&s(50, 0), 18), 9);
        assert_eq!(allocation_cores(&s(3, 0), 4), 1, "at least 10%, and at least one core");
        assert_eq!(allocation_cores(&s(60, 6), 18), 6, "a number of cores wins over the share");
        assert_eq!(allocation_cores(&s(60, 40), 18), 18, "never more than there are");
    }

    #[test]
    fn the_helpers_lines_are_read() {
        let procs = parse_helper("10\t1\t10\t5368709120\t1700000000\t/Users/a/.P-companions/w\tnode\nbad\n");
        assert_eq!(
            procs,
            [Proc {
                pid: 10,
                ppid: 1,
                pgid: 10,
                footprint: 5 * GB,
                start: 1_700_000_000,
                cwd: "/Users/a/.P-companions/w".into(),
                name: "node".into()
            }]
        );
    }

    #[test]
    fn what_counts_is_what_the_cli_counts() {
        // The same processes as test/memory.test.ts.
        let procs = [
            p(100, 1, 100, "/", "herdr-core"),
            p(101, 100, 101, "/w", "claude"),
            p(102, 101, 102, "/w", "zsh"),
            p(103, 102, 102, "/w", "node"),
            p(200, 1, 200, "/Users/a/.Skalar-companions/test-sweep-b", "node"),
            p(300, 1, 300, "/Users/a/elsewhere", "Safari"),
            p(400, 1, 400, "/tmp", "sh"),
            p(401, 400, 400, "/tmp", "node"),
            p(402, 401, 402, "/tmp", "node"),
        ];
        let mut ids: Vec<u32> = tracked(&procs, &[400]).into_iter().collect();
        ids.sort();
        assert_eq!(ids, [100, 101, 102, 103, 200, 400, 401, 402]);
        assert_eq!(group_footprint(&procs, 400), 3 * GB);
        assert_eq!(group_footprint(&procs, 0), 0, "no group, nothing");
    }

    #[test]
    fn jobs_are_read_while_their_process_lives_and_is_the_same_one() {
        let dir = std::env::temp_dir().join(format!("allocation-jobs-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("memory/jobs")).unwrap();
        let job = |pid: u32, state: &str, at: u64, start: u64| {
            format!(
                r#"{{"pid":{pid},"pgid":{pid},"command":"pnpm run type-check","reserve":8000,"state":"{state}","queued_at":{at},"pid_start":{start}}}"#
            )
        };
        std::fs::write(dir.join("memory/jobs/10.json"), job(10, "running", 2, 1000)).unwrap();
        std::fs::write(dir.join("memory/jobs/11.json"), job(11, "waiting", 1, 1000)).unwrap();
        std::fs::write(dir.join("memory/jobs/12.json"), job(12, "waiting", 3, 1000)).unwrap(); // ended
        std::fs::write(dir.join("memory/jobs/13.json"), job(13, "waiting", 4, 500)).unwrap(); // pid used again
        let procs = [p(10, 1, 10, "/", "sh"), p(11, 1, 11, "/", "node"), p(13, 1, 13, "/", "node")];
        let jobs = read_jobs(&dir, &procs);
        assert_eq!(jobs.iter().map(|j| j.pid).collect::<Vec<_>>(), [11, 10], "in the order they came");
        let installed = Installed { bytes: 10 * GB, cores: 10 };
        let u = Usage::measure(&AppSettings::default(), installed, &procs, None, &dir);
        assert_eq!(u.jobs.iter().map(|j| j.job.pid).collect::<Vec<_>>(), [10, 11], "running first, then waiting");
        assert_eq!((u.jobs[0].holds, u.waiting()), (GB, 1));
        assert_eq!((u.allocation, u.cores_allocation, u.cores_in_use), (10 * GB * 60 / 100, 6, None));
        let cpu = HashMap::from([(10, 2.5), (11, 0.5), (999, 4.0)]);
        let u = Usage::measure(&AppSettings::default(), installed, &procs, Some(&cpu), &dir);
        assert_eq!(u.jobs[0].cores, 2.5, "the running job's group");
        assert_eq!(u.cores_in_use, Some(3.0), "what is tracked: the jobs' groups, not the rest of the Mac");
        let _ = std::fs::remove_dir_all(dir);
    }
}
