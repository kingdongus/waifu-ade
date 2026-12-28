// The memory and processor allocations: everything started through Waifu ADE (the sessions and what they
// run) is kept within a share of the Mac's memory and of its cores that the user sets in the Workshop.
// macOS has no limit for a tree of processes, so it is kept here, by measuring and by deciding what may
// start:
//
// - `waifu run -- <command>` runs a heavy command (a type-check, a test run, a build) once there is room
//   for what it is expected to need at its peak, in memory and in cores kept busy, and waits until then.
//   Session hooks route such commands through it. It runs at a lower priority (nice 10) than the user's
//   own apps.
// - While it runs, each such job watches the total. Over the memory allocation, or under memory pressure,
//   the newest job pauses (SIGSTOP on its process group, which keeps its memory but stops its growth) so
//   the older ones can finish; paused jobs go on, oldest first, when there is room again. Nothing is
//   killed, and nothing is paused for the processor: its lower priority already gives way.
//
// There is no daemon: every waiting and running job does its own part, and they agree through files in
// `<state>/memory/` (one per job, and a lock for the moment a job is let in). The app reads the same files.
import { spawn as spawnChild, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { availableParallelism, totalmem } from "node:os";
import { join, resolve } from "node:path";
import { REPO, stateDir, waifuHome } from "./paths.ts";

/** The checkout's own `waifu` launcher, as a session's shell names it for the gate. */
export const WAIFU_BIN = join(REPO, "bin", "waifu");

export const GB = 1024 ** 3;
export const MB = 1024 ** 2;
/** What a heavy command is expected to need when nothing better is known: no record, no heap cap. */
export const DEFAULT_RESERVE = 3 * GB;
/** The bounds of the share setting, as in the app (`MEMORY_PERCENT`). */
export const PERCENT_BOUNDS = [10, 95] as const;
export const DEFAULT_PERCENT = 60;
/** The bounds of the processor share, as in the app (`CPU_PERCENT`). */
export const CPU_PERCENT_BOUNDS = [10, 100] as const;
export const DEFAULT_CPU_PERCENT = 60;
/** The cores a heavy command is expected to keep busy when nothing better is known. */
export const DEFAULT_CORES = 4;
/** The scheduling priority heavy commands run at: below the user's own apps (0), above idle work (20). */
export const HEAVY_NICE = 10;

// ---------------------------------------------------------------------------------------------------
// The allocation

export type MemorySettings = { memory_percent?: unknown; memory_gb?: unknown; cpu_percent?: unknown; cpu_cores?: unknown };

/** The allocation in bytes: an absolute size if one is set (at most the installed memory), else the share. */
export function allocationBytes(settings: MemorySettings, installed = totalmem()): number {
  const gb = Number(settings.memory_gb);
  if (Number.isFinite(gb) && gb > 0) return Math.min(Math.round(gb) * GB, installed);
  const raw = Number(settings.memory_percent);
  const percent = Number.isFinite(raw) ? Math.min(PERCENT_BOUNDS[1], Math.max(PERCENT_BOUNDS[0], Math.round(raw))) : DEFAULT_PERCENT;
  return Math.floor((installed * percent) / 100);
}

/** The processor allocation in cores: a number of cores if one is set (at most the installed ones), else the share, rounded, and at least one. */
export function allocationCores(settings: MemorySettings, installed = availableParallelism()): number {
  const fixed = Number(settings.cpu_cores);
  if (Number.isFinite(fixed) && fixed > 0) return Math.min(Math.max(1, Math.round(fixed)), Math.max(1, installed));
  const raw = Number(settings.cpu_percent);
  const percent = Number.isFinite(raw)
    ? Math.min(CPU_PERCENT_BOUNDS[1], Math.max(CPU_PERCENT_BOUNDS[0], Math.round(raw)))
    : DEFAULT_CPU_PERCENT;
  return Math.max(1, Math.round((installed * percent) / 100));
}

/** The app's settings, which may change at any time; none when they cannot be read. */
function appSettings(): MemorySettings {
  try {
    return JSON.parse(readFileSync(join(waifuHome(), "app-settings.json"), "utf8"));
  } catch {
    return {};
  }
}

/** The allocation now: `WAIFU_MEMORY_BYTES` (for tests), else the app's settings. */
export function currentAllocation(): number {
  const forced = Number(process.env.WAIFU_MEMORY_BYTES);
  if (Number.isFinite(forced) && forced > 0) return forced;
  return allocationBytes(appSettings());
}

/** The processor allocation now: `WAIFU_CPU_CORES` (for tests), else the app's settings. */
export function currentCores(): number {
  const forced = Number(process.env.WAIFU_CPU_CORES);
  if (Number.isFinite(forced) && forced > 0) return forced;
  return allocationCores(appSettings());
}

// ---------------------------------------------------------------------------------------------------
// Processes

export type Proc = {
  pid: number;
  ppid: number;
  pgid: number;
  footprint: number;
  cwd: string;
  name: string;
  /** When it started, in seconds since 1970 (0: not known). */
  start?: number;
};

/** The native helper that reads every process's footprint, built from `native/process-memory.swift`. */
export function helperPath(): string {
  return process.env.WAIFU_PROCESS_MEMORY || join(waifuHome(), "helpers", "companion-process-memory");
}

/**
 * Builds the helper (`waifu install` does; `waifu run` on first use). False when it cannot be built; a failed
 * build is noted, so that every command after it does not try again (`waifu install` does, `force`).
 */
export function buildHelper(target = helperPath(), force = true): boolean {
  if (process.platform !== "darwin" || !existsSync("/usr/bin/swiftc")) return false;
  const failed = `${target}.failed`;
  if (!force && existsSync(failed)) return false;
  mkdirSync(join(target, ".."), { recursive: true });
  const tmp = `${target}.${process.pid}`;
  const r = spawnSync("/usr/bin/swiftc", ["-O", join(REPO, "native/process-memory.swift"), "-o", tmp], { encoding: "utf8" });
  if (r.status !== 0) {
    writeFileSync(failed, r.stderr || String(r.error ?? "swiftc failed"));
    rmSync(tmp, { force: true });
    return false;
  }
  rmSync(failed, { force: true });
  renameSync(tmp, target);
  return true;
}

/** Parses the helper's lines: pid, ppid, pgid, footprint, start, cwd, name (tab-separated). */
export function parseHelper(text: string): Proc[] {
  const out: Proc[] = [];
  for (const line of text.split("\n")) {
    const f = line.split("\t");
    if (f.length < 7) continue;
    const [pid, ppid, pgid, footprint, start] = f.slice(0, 5).map(Number);
    if (![pid, ppid, pgid, footprint].every(Number.isFinite)) continue;
    out.push({ pid, ppid, pgid, footprint, cwd: f[5], name: f.slice(6).join("\t"), start: Number.isFinite(start) ? start : 0 });
  }
  return out;
}

/** Parses `ps -axo pid=,ppid=,pgid=,rss=,comm=`: resident memory stands in for the footprint (it reads low). */
export function parsePs(text: string): Proc[] {
  const out: Proc[] = [];
  for (const line of text.split("\n")) {
    const m = line.trim().match(/^(\d+)\s+(\d+)\s+(\d+)\s+(\d+)\s+(.*)$/);
    if (m) out.push({ pid: +m[1], ppid: +m[2], pgid: +m[3], footprint: +m[4] * 1024, cwd: "", name: m[5].split("/").pop() ?? "" });
  }
  return out;
}

let helperTried = false;
/** Every process of this user with its footprint: the helper's figures, or `ps`'s resident sizes without it. */
export function readProcesses(): Proc[] {
  if (process.env.WAIFU_MEMORY_READER !== "ps") {
    const helper = helperPath();
    if (!existsSync(helper) && !helperTried) {
      helperTried = true;
      buildHelper(helper, false);
    }
    if (existsSync(helper)) {
      const r = spawnSync(helper, [], { encoding: "utf8", maxBuffer: 64 * MB });
      if (r.status === 0) return parseHelper(r.stdout);
    }
  }
  const r = spawnSync("ps", ["-axo", "pid=,ppid=,pgid=,rss=,comm="], { encoding: "utf8", maxBuffer: 64 * MB });
  return parsePs(r.stdout ?? "");
}

/** A folder of companion worktrees (`.<project>-companions/`): what runs there was started for a waifu. */
const COMPANIONS = /\/\.[^/]+-companions(\/|$)/;

/**
 * The processes started through Waifu ADE: herdr-core and everything under it (the sessions, the commands
 * they run), what runs in a companion worktree (a command whose parent has exited lives on there), and the
 * process groups of the jobs `waifu run` started. `scope: "jobs"` counts only those groups (for tests).
 */
export function trackedPids(procs: Proc[], jobGroups: number[], scope = process.env.WAIFU_MEMORY_SCOPE): Set<number> {
  const groups = new Set(jobGroups.filter((g) => g > 1));
  const root = (p: Proc) => groups.has(p.pgid) || (scope !== "jobs" && (p.name === "herdr-core" || COMPANIONS.test(p.cwd)));
  const children = new Map<number, number[]>();
  for (const p of procs) children.set(p.ppid, [...(children.get(p.ppid) ?? []), p.pid]);
  // Each root and everything under it.
  const tracked = new Set<number>();
  const stack = procs.filter(root).map((p) => p.pid);
  while (stack.length) {
    const pid = stack.pop()!;
    if (tracked.has(pid)) continue;
    tracked.add(pid);
    stack.push(...(children.get(pid) ?? []));
  }
  return tracked;
}

export function footprintOf(procs: Proc[], pids: Set<number>): number {
  let sum = 0;
  for (const p of procs) if (pids.has(p.pid)) sum += p.footprint;
  return sum;
}

/** What a job holds now: its process group, and any descendant that left it. */
export function jobFootprint(procs: Proc[], pgid: number): number {
  return footprintOf(procs, jobMembers(procs, pgid));
}

/** A job's processes: its process group, and any descendant that left it. */
export function jobMembers(procs: Proc[], pgid: number): Set<number> {
  const mine = new Set(procs.filter((p) => pgid > 1 && p.pgid === pgid).map((p) => p.pid));
  let grew = true;
  while (grew) {
    grew = false;
    for (const p of procs)
      if (!mine.has(p.pid) && mine.has(p.ppid)) {
        mine.add(p.pid);
        grew = true;
      }
  }
  return mine;
}

/** `[[days-]hours:]minutes:seconds[.hundredths]`, as `ps` prints processor time, in milliseconds. */
export function cpuTime(text: string): number | undefined {
  const m = text.match(/^(?:(\d+)-)?(?:(\d+):)?(\d+):(\d+(?:\.\d+)?)$/);
  if (!m) return undefined;
  const [days, hours, minutes, seconds] = [m[1], m[2], m[3], m[4]].map((x) => Number(x ?? 0));
  return Math.round((((days * 24 + hours) * 60 + minutes) * 60 + seconds) * 1000);
}

export type CpuLine = { time: number; percent: number };

/** Parses `ps -axo pid=,time=,%cpu=` (in the C locale): each process's processor time and `ps`'s own average. */
export function parseCpu(text: string): Map<number, CpuLine> {
  const out = new Map<number, CpuLine>();
  for (const line of text.split("\n")) {
    const m = line.trim().match(/^(\d+)\s+(\S+)\s+([\d.]+)$/);
    const time = m ? cpuTime(m[2]) : undefined;
    if (m && time !== undefined) out.set(+m[1], { time, percent: +m[3] });
  }
  return out;
}

/**
 * Each process's processor use in cores from two readings: what its processor time grew by since `before`,
 * over the time between them, as the app's Machine measures it. A process the earlier reading lacks (or
 * whose id another process has taken since) has `ps`'s own average instead, which lags behind a burst.
 */
export function cpuRates(
  before: { at: number; lines: Map<number, CpuLine> } | undefined,
  at: number,
  lines: Map<number, CpuLine>,
): Map<number, number> {
  const span = before ? at - before.at : 0;
  const out = new Map<number, number>();
  for (const [pid, now] of lines) {
    const was = before?.lines.get(pid);
    out.set(pid, span >= 500 && was && now.time >= was.time ? (now.time - was.time) / span : now.percent / 100);
  }
  return out;
}

let lastCpu: { at: number; lines: Map<number, CpuLine> } | undefined;

/**
 * Each process's processor use in cores, from this reading and this process's last one (a waiting or
 * watching job reads every poll). Empty when `ps` cannot run. The C locale keeps `ps`'s decimal point a
 * point: in German it is a comma.
 */
export function readCpu(): Map<number, number> {
  const r = spawnSync("ps", ["-axo", "pid=,time=,%cpu="], { encoding: "utf8", maxBuffer: 16 * MB, env: { ...process.env, LC_ALL: "C" } });
  const lines = parseCpu(r.stdout ?? "");
  if (lines.size === 0) return new Map();
  const at = Date.now();
  const rates = cpuRates(lastCpu, at, lines);
  lastCpu = { at, lines };
  return rates;
}

export function coresOf(cpu: Map<number, number>, pids: Set<number>): number {
  let sum = 0;
  for (const pid of pids) sum += cpu.get(pid) ?? 0;
  return sum;
}

/** The shells a session runs its commands in: a gate lowers the priority of their group, never an agent's. */
const SHELLS = new Set(["sh", "bash", "zsh", "dash", "fish"]);

/**
 * Gives a job's process group the heavy commands' priority (nice 10), when the group is led by a shell or
 * by the command `waifu run` started. A process can only be made nicer, never less nice, so this is not
 * undone; a group led by anything else (an agent itself) is left alone.
 */
export function lowerPriority(pgid: number, procs?: Proc[]): void {
  if (pgid <= 1 || process.env.WAIFU_CPU_NICE === "0") return;
  if (procs) {
    const leader = procs.find((p) => p.pid === pgid);
    if (!leader || !SHELLS.has(leader.name.replace(/^-/, ""))) return;
  }
  spawnSync("renice", [String(HEAVY_NICE), "-g", String(pgid)], { stdio: "ignore" });
}

/** macOS's memory pressure: 1 normal, 2 warning, 4 critical (`kern.memorystatus_vm_pressure_level`). */
export function pressureLevel(): number {
  const forced = Number(process.env.WAIFU_MEMORY_PRESSURE);
  if (Number.isFinite(forced) && forced > 0) return forced;
  if (process.platform !== "darwin") return 1;
  const r = spawnSync("sysctl", ["-n", "kern.memorystatus_vm_pressure_level"], { encoding: "utf8" });
  const level = Number((r.stdout ?? "").trim());
  return Number.isFinite(level) && level > 0 ? level : 1;
}

// ---------------------------------------------------------------------------------------------------
// Jobs

export type JobState = "waiting" | "running" | "paused";
export type Job = {
  /** The `waifu run` process. */
  pid: number;
  /** The command's process group (its pid), once it runs. */
  pgid: number;
  command: string;
  cwd: string;
  /** Which peak record it reads and writes: the repository (all its worktrees) and the command. */
  key: string;
  /** What it is expected to need at its peak. */
  reserve: number;
  /** The most it has held so far, and what it holds now. */
  peak: number;
  current: number;
  /** The cores it is expected to keep busy, the most it has kept busy so far, and now. */
  cores: number;
  cores_peak: number;
  cores_now: number;
  state: JobState;
  queued_at: number;
  started_at: number;
  /** The waifu's terminal, when a session ran it. */
  terminal: string;
  /** When the process behind `pid` started (seconds): a pid used again by another process is not this job. */
  pid_start?: number;
};

export const memoryDir = () => join(stateDir(), "memory");
const jobsDir = () => join(memoryDir(), "jobs");
const jobFile = (pid: number) => join(jobsDir(), `${pid}.json`);
const peaksFile = () => join(memoryDir(), "peaks.json");
const coresFile = () => join(memoryDir(), "cores.json");

function alive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch (e: any) {
    return e.code === "EPERM";
  }
}

/**
 * When this process started, in seconds, as the process table has it: the reuse check compares with that.
 * Not Node's uptime: a shell execs the last command of a chain (`zsh -c 'a && waifu run -- b'`) in its own
 * process, which keeps the shell's start, from before `a` ran. Node's uptime only stands in without a table.
 */
const ownStart = (procs = readProcesses()) =>
  procs.find((p) => p.pid === process.pid)?.start || Math.floor(Date.now() / 1000 - process.uptime());

/**
 * The jobs whose process still lives; the files of ended ones are removed, and a job that ended while it
 * was paused has its process group let go (otherwise nothing would ever continue it). With `procs`, a job
 * whose pid now belongs to a process that started later is ended too.
 */
export function readJobs(procs?: Proc[]): Job[] {
  let names: string[] = [];
  try {
    names = readdirSync(jobsDir());
  } catch {
    return [];
  }
  const jobs: Job[] = [];
  for (const name of names) {
    if (!name.endsWith(".json")) continue;
    const path = join(jobsDir(), name);
    try {
      const job = JSON.parse(readFileSync(path, "utf8")) as Job;
      const now = procs?.find((p) => p.pid === job.pid);
      const reused = Boolean(now?.start && job.pid_start && Math.abs(now.start - job.pid_start) > 2);
      if (alive(job.pid) && !reused) jobs.push(job);
      else {
        if (job.state === "paused") signalGroup(job, "SIGCONT");
        rmSync(path, { force: true });
      }
    } catch {
      /* written as we read: the next look has it */
    }
  }
  return jobs.sort((a, b) => a.queued_at - b.queued_at || a.pid - b.pid);
}

function writeJob(job: Job): void {
  mkdirSync(jobsDir(), { recursive: true });
  const tmp = `${jobFile(job.pid)}.tmp`;
  writeFileSync(tmp, JSON.stringify(job));
  renameSync(tmp, jobFile(job.pid));
}

/** Runs `f` while holding the lock under which jobs are let in, so two never take the same room. */
export function withLock<T>(f: () => T): T {
  const dir = join(memoryDir(), "admit.lock");
  mkdirSync(memoryDir(), { recursive: true });
  for (let tries = 0; ; tries++) {
    try {
      mkdirSync(dir);
      writeFileSync(join(dir, "pid"), String(process.pid));
      break;
    } catch (e: any) {
      if (e?.code !== "EEXIST") throw e; // a full or read-only disk is not a lock to wait for
      let stale = false;
      try {
        const holder = Number(readFileSync(join(dir, "pid"), "utf8"));
        stale = !alive(holder) || Date.now() - statSync(dir).mtimeMs > 30_000;
      } catch {
        stale = tries > 50; // a lock left without its pid file
      }
      if (stale) rmSync(dir, { recursive: true, force: true });
      else Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 20);
    }
  }
  try {
    return f();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

// ---------------------------------------------------------------------------------------------------
// Peaks: what a command needed, so that the next run of it reserves that much

/** The repository a folder belongs to, the same for all its worktrees; the folder itself outside git. */
export function repoKey(cwd: string): string {
  const r = spawnSync("git", ["-C", cwd, "rev-parse", "--path-format=absolute", "--git-common-dir"], { encoding: "utf8" });
  return r.status === 0 && r.stdout.trim() ? r.stdout.trim() : resolve(cwd);
}

export function commandKey(repo: string, command: string): string {
  return `${repo}\t${command.trim().replace(/\s+/g, " ")}`;
}

/** A Node heap cap in the command (`--max-old-space-size=8192`): it will grow to about that, and a little more. */
export function heapHint(command: string): number | undefined {
  const caps = [...command.matchAll(/max-old-space-size[= ](\d+)/g)].map((m) => Number(m[1]));
  return caps.length ? Math.max(...caps) * MB + 512 * MB : undefined;
}

/** What a command is expected to need: its record, else its heap cap, else the default. */
export function expectedPeak(peaks: Record<string, number>, key: string, command: string): number {
  const forced = Number(process.env.WAIFU_MEMORY_RESERVE);
  if (Number.isFinite(forced) && forced > 0) return forced;
  return peaks[key] ?? heapHint(command) ?? DEFAULT_RESERVE;
}

export function readPeaks(): Record<string, number> {
  try {
    return JSON.parse(readFileSync(peaksFile(), "utf8"));
  } catch {
    return {};
  }
}

/** Keeps a run's peak: the record moves to it, never below 90% of what it was (one light run is not the rule). */
export function recordPeak(key: string, peak: number): void {
  if (peak <= 0) return;
  withLock(() => {
    const peaks = readPeaks();
    peaks[key] = Math.max(peak, Math.round((peaks[key] ?? 0) * 0.9));
    mkdirSync(memoryDir(), { recursive: true });
    writeFileSync(peaksFile(), JSON.stringify(peaks, null, 1));
  });
}

export function readCoreRecords(): Record<string, number> {
  try {
    return JSON.parse(readFileSync(coresFile(), "utf8"));
  } catch {
    return {};
  }
}

/** The cores a command is expected to keep busy: its record, else the default. */
export function expectedCores(records: Record<string, number>, key: string): number {
  const forced = Number(process.env.WAIFU_CPU_RESERVE);
  if (Number.isFinite(forced) && forced > 0) return forced;
  return records[key] ?? DEFAULT_CORES;
}

/** Keeps the most cores a run kept busy, as a peak is kept; a run that kept none busy (it ended at once) says nothing. */
export function recordCores(key: string, cores: number): void {
  if (cores < 0.05) return;
  withLock(() => {
    const records = readCoreRecords();
    records[key] = Math.round(Math.max(cores, (records[key] ?? 0) * 0.9) * 10) / 10;
    mkdirSync(memoryDir(), { recursive: true });
    writeFileSync(coresFile(), JSON.stringify(records, null, 1));
  });
}

// ---------------------------------------------------------------------------------------------------
// Decisions (pure)

export type Budget = {
  allocation: number;
  /** All tracked memory now, the jobs' included. */
  usage: number;
  /** 1 normal, 2 warning, 4 critical. */
  pressure: number;
  /** The processor allocation, and the cores all tracked processes keep busy now (the jobs' included). */
  cores?: number;
  coresInUse?: number;
  jobs: (Pick<Job, "pid" | "state" | "reserve" | "current" | "queued_at" | "started_at"> & Partial<Pick<Job, "cores" | "cores_now">>)[];
};

/** What the running jobs may still grow by: each up to what it reserved. */
export function outstanding(b: Budget): number {
  return b.jobs.filter((j) => j.state !== "waiting").reduce((sum, j) => sum + Math.max(0, j.reserve - j.current), 0);
}

/**
 * Whether the cores `me` is expected to keep busy fit the processor allocation, next to what the running jobs
 * are expected to keep busy (or keep busy now, if more) and what the rest of the waifus' processes keep
 * busy. Paused jobs keep none busy. Without a processor allocation everything fits.
 */
export function coresFit(b: Budget, me: Pick<Job, "pid"> & Partial<Pick<Job, "cores">>): boolean {
  if (!b.cores) return true;
  const running = b.jobs.filter((j) => j.state === "running" && j.pid !== me.pid);
  const jobsNow = running.reduce((sum, j) => sum + (j.cores_now ?? 0), 0);
  const others = Math.max(0, (b.coresInUse ?? 0) - jobsNow);
  const committed = running.reduce((sum, j) => sum + Math.max(j.cores ?? 0, j.cores_now ?? 0), 0);
  return others + committed + (me.cores ?? 0) <= b.cores;
}

/**
 * Whether the waiting job `pid` may start now. Only the one waiting longest is considered, so the queue
 * keeps its order. It starts when what is in use, what the running jobs may still grow by and its own
 * expected peak fit the allocation, macOS reports no pressure, and its cores fit (`coresFit`). With no
 * other job running it starts
 * whatever it is expected to need: the queue would otherwise wait for ever on a command larger than the
 * allocation, or on sessions that alone fill it.
 */
export function mayStart(b: Budget, pid: number): boolean {
  const waiting = b.jobs.filter((j) => j.state === "waiting");
  if (waiting[0]?.pid !== pid) return false;
  const me = waiting[0];
  const running = b.jobs.filter((j) => j.state !== "waiting");
  if (running.length === 0) return true; // the queue never waits for ever, not even on the rest of the Mac
  if (b.pressure >= 2) return false;
  return b.usage + outstanding(b) + me.reserve <= b.allocation && coresFit(b, me);
}

/** The running job to pause now, if any: over the allocation or under pressure, the newest of two or more. */
export function toPause(b: Budget): number | undefined {
  const running = b.jobs.filter((j) => j.state === "running").sort((a, c) => a.started_at - c.started_at);
  if (running.length < 2) return undefined;
  if (b.usage <= b.allocation && b.pressure < 2) return undefined;
  return running[running.length - 1].pid;
}

/**
 * The paused job to go on now, if any: the oldest, once what it may still grow by fits, its cores fit and
 * macOS is calm, or at once when nothing else runs (it holds its memory paused anyway).
 */
export function toResume(b: Budget): number | undefined {
  const paused = b.jobs.filter((j) => j.state === "paused").sort((a, c) => a.started_at - c.started_at);
  const first = paused[0];
  if (!first) return undefined;
  if (!b.jobs.some((j) => j.state === "running")) return first.pid;
  if (b.pressure >= 2) return undefined;
  // What the running jobs and this one may still grow by; the others stay paused.
  const growth = b.jobs
    .filter((j) => j.state === "running" || j.pid === first.pid)
    .reduce((sum, j) => sum + Math.max(0, j.reserve - j.current), 0);
  return b.usage + growth <= b.allocation && coresFit(b, first) ? first.pid : undefined;
}

// ---------------------------------------------------------------------------------------------------
// What it looks like

export function gb(bytes: number): string {
  return `${(bytes / GB).toFixed(bytes >= 10 * GB ? 0 : 1)} GB`;
}

export type Snapshot = {
  allocation: number;
  usage: number;
  headroom: number;
  pressure: number;
  measured: "footprint" | "resident";
  /** The processor allocation, the cores the waifus' processes keep busy, and the Mac's cores. */
  cores: number;
  coresInUse: number;
  coresInstalled: number;
  jobs: Job[];
};

/** The allocation, what is in use, and every job: `waifu allocation`, and what the app shows. */
export function snapshot(): Snapshot {
  const procs = readProcesses();
  const cpu = readCpu();
  const jobs = readJobs().map((j) => (j.state === "waiting" ? j : { ...j, cores_now: coresOf(cpu, jobMembers(procs, j.pgid)) }));
  const tracked = trackedPids(
    procs,
    jobs.map((j) => j.pgid),
  );
  const usage = footprintOf(procs, tracked);
  const allocation = currentAllocation();
  return {
    allocation,
    usage,
    headroom: Math.max(0, allocation - usage),
    pressure: pressureLevel(),
    measured: process.env.WAIFU_MEMORY_READER === "ps" || !existsSync(helperPath()) ? "resident" : "footprint",
    cores: currentCores(),
    coresInUse: coresOf(cpu, tracked),
    coresInstalled: availableParallelism(),
    jobs,
  };
}

/** What a new session is expected to need: an agent CLI and its tools hold 0.3–1 GB. */
export const SESSION_RESERVE = GB;

/** Whether a new session fits now: what is in use, what running jobs may still grow by, and the session. */
export function sessionFits(b: Budget): boolean {
  return b.pressure < 4 && b.usage + outstanding(b) + SESSION_RESERVE <= b.allocation;
}

/**
 * Before a waifu is started: waits up to `WAIFU_SPAWN_WAIT_S` (60) seconds for room in the allocation,
 * then refuses with what is in use. `WAIFU_MEMORY_ADMIT=0` turns it off (the test suite does).
 */
export function admitSession(): void {
  if (process.env.WAIFU_MEMORY_ADMIT === "0") return;
  const waitS = Number(process.env.WAIFU_SPAWN_WAIT_S ?? 60);
  const deadline = Date.now() + (Number.isFinite(waitS) ? waitS : 60) * 1000;
  let told = false;
  for (;;) {
    const procs = readProcesses();
    const b = budget(procs, readJobs(procs));
    if (sessionFits(b)) return;
    if (Date.now() >= deadline)
      throw new Error(
        `The memory allocation is full: ${gb(b.usage)} of ${gb(b.allocation)} in use${b.pressure >= 4 ? " and macOS reports critical memory pressure" : ""}. Start this waifu when there is room; \`waifu allocation\` shows what runs.`,
      );
    if (!told) process.stderr.write("waifu: waiting for room in the memory allocation before starting a waifu…\n");
    told = true;
    Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, Math.min(2000, POLL_MS()));
  }
}

/** What a session is told when the gate was put in front of its command. */
export const GATE_NOTE =
  "`waifu gate` was put in front of this command: it waits until the memory and processor allocations have room for it, so the machine is not run out of memory or cores by many heavy commands at once, and runs it at a lower priority. Run heavy commands in the background, since the wait counts towards the tool's time limit; `waifu allocation` shows what is in use and what waits.";

/** Every session's instructions: the allocation, and the rule for heavy commands. */
export const MEMORY_INSTRUCTIONS = `\n\nMemory and processor allocation:\nEverything the waifus run shares one memory allocation and one processor allocation (a number of cores), which the user sets in Waifu ADE. A type-check, test run or build can need several GB and keep many cores busy at its peak, and many at once can make the Mac unusable. In Claude Code and OpenCode, \`waifu gate\` is put in front of such commands for you: it waits for room and runs them at a lower priority. Anywhere else, run them as \`waifu run -- <command>\`, which does the same. Run them in the background where you can, since waiting counts towards a tool's time limit. Before you start several waifus or parallel checks, run \`waifu allocation\` to see both allocations, what is in use and what waits, and size the work to fit: fewer test workers or build jobs than the allocation's cores. Do not work around the gate.`;

export const RULE =
  "Heavy commands (type-checks, test runs, builds) go through `waifu run -- <command>`: it waits until the memory and processor allocations have room for what the command needs at its peak, and runs it at a lower priority. Run them in the background where you can, since the wait counts towards a tool's time limit. `waifu allocation` shows the allocations, what is in use and what waits.";

export function describe(s: Snapshot): string {
  const lines = [
    `Memory allocation ${gb(s.allocation)}: ${gb(s.usage)} in use, ${gb(s.headroom)} free${s.pressure >= 2 ? `; macOS reports memory pressure (${s.pressure === 2 ? "warning" : "critical"})` : ""}.`,
  ];
  if (s.measured === "resident") lines.push("(Measured as resident memory: the footprint helper is missing. Run waifu install.)");
  lines.push(
    `Processor allocation ${s.cores} of ${s.coresInstalled} cores: ${s.coresInUse.toFixed(1)} busy${s.coresInUse > s.cores ? ", over it: new heavy commands queue behind the running ones" : ""}.`,
  );
  for (const j of s.jobs) {
    const cores = (n: number | undefined) => `${(n ?? 0).toFixed(1)} cores`;
    const what =
      j.state === "waiting"
        ? `waits, needs about ${gb(j.reserve)} and ${cores(j.cores)}`
        : `${j.state}, holds ${gb(j.current)} and keeps ${cores(j.cores_now)} busy (expected ${gb(j.reserve)}, ${cores(j.cores)})`;
    lines.push(`  ${j.terminal || "-"}  ${what}: ${j.command}`);
  }
  lines.push(RULE);
  return lines.join("\n");
}

// ---------------------------------------------------------------------------------------------------
// waifu run

const POLL_MS = () => Number(process.env.WAIFU_MEMORY_POLL_MS) || 2000;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const teller = (who: string) => (s: string) => process.stderr.write(`waifu ${who}: ${s}\n`);

function budget(procs: Proc[], jobs: Job[], cpu = readCpu()): Budget {
  const tracked = trackedPids(
    procs,
    jobs.map((j) => j.pgid),
  );
  return {
    allocation: currentAllocation(),
    usage: footprintOf(procs, tracked),
    pressure: pressureLevel(),
    cores: currentCores(),
    coresInUse: coresOf(cpu, tracked),
    jobs: jobs.map((j) => {
      if (j.state === "waiting") return j;
      const mine = jobMembers(procs, j.pgid);
      return { ...j, current: footprintOf(procs, mine), cores_now: coresOf(cpu, mine) };
    }),
  };
}

function newJob(command: string, cwd: string): Job {
  const key = commandKey(repoKey(cwd), command);
  const cores = expectedCores(readCoreRecords(), key);
  return {
    pid: process.pid,
    pgid: 0,
    command,
    cwd,
    key,
    reserve: expectedPeak(readPeaks(), key, command),
    peak: 0,
    current: 0,
    cores,
    cores_peak: 0,
    cores_now: 0,
    state: "waiting",
    queued_at: Date.now(),
    started_at: 0,
    terminal: process.env.HC_TERMINAL_ID ?? "",
    pid_start: ownStart(),
  };
}

/**
 * Waits until the job may start, saying every half minute why it waits; then it is running. A record that
 * went missing while it waits (removed by another look) is written again, or the job would wait for ever.
 */
async function waitForRoom(job: Job, say: (s: string) => void): Promise<void> {
  writeJob(job);
  let told = 0;
  for (;;) {
    const procs = readProcesses();
    const admitted = withLock(() => {
      let jobs = readJobs(procs);
      if (!jobs.some((j) => j.pid === job.pid)) {
        writeJob(job);
        jobs = readJobs(procs);
      }
      const b = budget(procs, jobs);
      if (!mayStart(b, job.pid)) return b;
      job.state = "running";
      job.started_at = Date.now();
      writeJob(job);
      return true;
    });
    if (admitted === true) break;
    if (Date.now() - told > 30_000) {
      told = Date.now();
      const ahead = admitted.jobs.filter((j) => j.state === "waiting" && j.queued_at < job.queued_at).length;
      const cores = admitted.cores
        ? `; ${(admitted.coresInUse ?? 0).toFixed(1)} of ${admitted.cores} cores busy, this keeps about ${job.cores} busy`
        : "";
      say(
        `waiting for room: ${gb(admitted.usage)} of ${gb(admitted.allocation)} in use, this needs about ${gb(job.reserve)}${cores}` +
          `${ahead ? `, ${ahead} waiting ahead` : ""}${admitted.pressure >= 2 ? ", macOS reports memory pressure" : ""}.`,
      );
    }
    await sleep(POLL_MS());
  }
  if (told) say(`starting after ${Math.round((Date.now() - job.queued_at) / 1000)} s.`);
}

/** Sends a signal to the job's process group. */
function signalGroup(job: Job, signal: NodeJS.Signals): void {
  try {
    if (job.pgid > 1) process.kill(-job.pgid, signal);
  } catch {
    /* gone already */
  }
}

/**
 * Watches a running job until `ended()`: keeps its footprint and peak, pauses it when it is the newest over
 * the allocation, lets it go on when there is room, and records its peak at the end.
 */
async function watchJob(job: Job, ended: (procs: Proc[]) => boolean, say: (s: string) => void, stop?: Promise<unknown>): Promise<void> {
  try {
    await watching(job, ended, say, stop);
  } finally {
    // However the watch ends, nothing stays paused behind it.
    if (job.state === "paused") signalGroup(job, "SIGCONT");
  }
  recordPeak(job.key, job.peak);
  recordCores(job.key, job.cores_peak);
}

async function watching(job: Job, ended: (procs: Proc[]) => boolean, say: (s: string) => void, stop?: Promise<unknown>): Promise<void> {
  for (;;) {
    await Promise.race([sleep(POLL_MS()), ...(stop ? [stop] : [])]);
    const procs = readProcesses();
    // No reading at all (the helper and ps could not start, as under memory pressure) says nothing.
    if (procs.length === 0) continue;
    if (ended(procs)) break;
    const cpu = readCpu();
    const mine = jobMembers(procs, job.pgid);
    job.current = footprintOf(procs, mine);
    job.peak = Math.max(job.peak, job.current);
    // A paused job keeps no core busy: its reading then says nothing about what it needs.
    job.cores_now = job.state === "running" ? coresOf(cpu, mine) : 0;
    job.cores_peak = Math.max(job.cores_peak, job.cores_now);
    withLock(() => {
      const b = budget(
        procs,
        readJobs(procs).map((j) => (j.pid === job.pid ? job : j)),
        cpu,
      );
      if (job.state === "running" && toPause(b) === job.pid) {
        signalGroup(job, "SIGSTOP");
        job.state = "paused";
        say(
          `paused: ${gb(b.usage)} of ${gb(b.allocation)} in use${b.pressure >= 2 ? " and macOS reports memory pressure" : ""}. It goes on when older jobs have made room.`,
        );
      } else if (job.state === "paused" && toResume(b) === job.pid) {
        signalGroup(job, "SIGCONT");
        job.state = "running";
        say("going on.");
      }
      writeJob(job);
    });
  }
}

/** `waifu run -- <command...>`: waits for room, runs it, keeps to the allocation while it runs. */
export async function runCommand(argv: string[]): Promise<number> {
  const args = argv[0] === "--" ? argv.slice(1) : argv;
  if (!args.length) {
    console.error("usage: waifu run -- <command> [args...]");
    return 2;
  }
  const say = teller("run");
  const job = newJob(args.join(" "), process.cwd());
  process.on("exit", () => rmSync(jobFile(process.pid), { force: true }));
  const leave = (s: NodeJS.Signals) => () => process.exit(s === "SIGINT" ? 130 : 143);
  const leaving = (["SIGINT", "SIGTERM", "SIGHUP"] as const).map((s) => [s, leave(s)] as const);
  for (const [s, f] of leaving) process.on(s, f);
  await waitForRoom(job, say);
  for (const [s, f] of leaving) process.off(s, f);

  // Run it in a process group of its own, so that it can be paused and stopped as a whole.
  const child = spawnChild(args[0], args.slice(1), { stdio: "inherit", detached: true });
  let code: number | undefined;
  const exited = new Promise<void>((done) => {
    child.on("error", (e) => {
      say(`could not start ${args[0]}: ${e.message}`);
      code = 127;
      done();
    });
    child.on("exit", (c, signal) => {
      code = c ?? (signal === "SIGINT" ? 130 : signal ? 143 : 1);
      done();
    });
  });
  job.pgid = child.pid ?? 0;
  lowerPriority(job.pgid);
  writeJob(job);
  for (const s of ["SIGINT", "SIGTERM", "SIGHUP"] as const)
    process.on(s, () => {
      if (job.state === "paused") signalGroup(job, "SIGCONT");
      signalGroup(job, s);
    });
  if (!job.pgid) return code ?? 127;
  await watchJob(job, () => code !== undefined, say, exited);
  return code ?? 1;
}

// ---------------------------------------------------------------------------------------------------
// waifu gate: the same, for the command a session's shell is about to run

export { isHeavy, gated } from "./heavy.ts";

const pendingFile = (id: string) => join(memoryDir(), "pending", `${id.replace(/[^A-Za-z0-9_-]/g, "_")}.json`);

/** Keeps the command a gate is about to wait for, under a short id the gate is given. */
export function rememberGated(command: string, cwd: string): string {
  const id = `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 6)}`;
  mkdirSync(join(memoryDir(), "pending"), { recursive: true });
  writeFileSync(pendingFile(id), JSON.stringify({ command, cwd }));
  return id;
}

/** The process group of the shell that runs this gate: the command after `&&` runs in it too. */
function ownGroup(): number {
  const r = spawnSync("ps", ["-o", "pgid=", "-p", String(process.pid)], { encoding: "utf8" });
  return Number((r.stdout ?? "").trim()) || 0;
}

/**
 * `waifu gate [id]`, run by a session's shell before a heavy command (`waifu gate; <command>`): waits for
 * room, then hands the job to a watcher of the shell's process group and lets the command go.
 */
export async function gateCommand(argv: string[]): Promise<number> {
  const say = teller("gate");
  let command = "(a command of an OpenCode session)";
  let cwd = process.cwd();
  if (argv[0]) {
    try {
      ({ command, cwd } = JSON.parse(readFileSync(pendingFile(argv[0]), "utf8")));
    } catch {
      /* not kept: a generic record */
    }
    rmSync(pendingFile(argv[0]), { force: true });
  }
  const job = newJob(command, cwd);
  job.pgid = ownGroup();
  process.on("exit", () => rmSync(jobFile(process.pid), { force: true }));
  // Stopped while it waits (the tool's time limit, Esc): it leaves, and its place in the queue with it.
  for (const s of ["SIGINT", "SIGTERM", "SIGHUP"] as const) process.on(s, () => process.exit(s === "SIGINT" ? 130 : 143));
  if (job.pgid <= 1) return 0; // nothing to watch: never stand in the way
  await waitForRoom(job, say);
  // The command after the gate runs in this shell's group, and inherits its priority.
  lowerPriority(job.pgid, readProcesses());
  // The watcher takes the job over in its own file; until then this one's counts.
  const watcher = spawnChild(process.execPath, [...process.execArgv, ...process.argv.slice(1, 2), "gate-watch", JSON.stringify(job)], {
    detached: true,
    stdio: "ignore",
  });
  watcher.unref();
  for (let i = 0; i < 100 && !existsSync(jobFile(watcher.pid ?? -1)); i++) await sleep(20);
  return 0;
}

/** The watcher behind a gate: the job of a shell's process group, until no process is left in it. */
export async function gateWatch(argv: string[]): Promise<number> {
  // A gate of an older checkout may hand a job without the processor's fields.
  const handed = { cores: DEFAULT_CORES, cores_peak: 0, cores_now: 0, ...JSON.parse(argv[0] ?? "{}") } as Job;
  // The watcher's own pid and start: the gate's start would make it look like a pid used again after a wait.
  const job: Job = { ...handed, pid: process.pid, pid_start: ownStart() };
  writeJob(job);
  rmSync(jobFile(handed.pid), { force: true });
  const say = () => {}; // the session sees its command's output, not the watcher's
  await watchJob(job, (procs) => !procs.some((p) => p.pgid === job.pgid && p.pid !== process.pid), say);
  rmSync(jobFile(process.pid), { force: true });
  return 0;
}
