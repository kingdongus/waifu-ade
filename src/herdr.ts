// Thin wrappers over the two CLIs: `herdr-app` (the window) and `hc` (core).

import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { delimiter, join } from "node:path";
import { home } from "./paths.ts";

export interface RunResult {
  code: number;
  stdout: string;
  stderr: string;
}
export type Runner = (cmd: string, args: string[]) => RunResult;

export function findBin(name: string): string | null {
  const dirs = [
    ...(process.env.PATH ?? "").split(delimiter),
    join(home(), ".local/bin"),
    ...(name === "opencode" ? [join(home(), ".opencode/bin")] : []),
    "/opt/homebrew/bin",
    "/usr/local/bin",
  ];
  for (const d of dirs) {
    const p = join(d, name);
    if (d && existsSync(p)) return p;
  }
  return null;
}

/**
 * The first line of `hc events --json`: the snapshot it opens with. A FIFO
 * gives the subscription a pid to end once that line is in.
 */
const SNAPSHOT_SH = `f=$(mktemp -u "\${TMPDIR:-/tmp}/hc-snapshot.XXXXXX") && mkfifo "$f" || exit 1
pid=""
trap '[ -n "$pid" ] && kill "$pid" 2>/dev/null; rm -f "$f"' EXIT TERM INT
"$1" events --json > "$f" 2>/dev/null & pid=$!
IFS= read -r line < "$f"
printf '%s' "$line"`;

/**
 * The environment for a CLI call. `hc` may start the core, and the core hands its environment to every
 * terminal it starts: the standalone flag stays with the helpers and is never passed to it, so agents in
 * the Herdr app still reach their window.
 */
function envFor(cmd: string): NodeJS.ProcessEnv {
  if (cmd !== "hc" || !(STANDALONE_ENV in process.env)) return process.env;
  const env = { ...process.env };
  delete env[STANDALONE_ENV];
  return env;
}

export const defaultRunner: Runner = (cmd, args) => {
  const bin = findBin(cmd) ?? cmd;
  const env = envFor(cmd);
  if (cmd === "hc" && args[0] === "events") {
    const r = spawnSync("/bin/sh", ["-c", SNAPSHOT_SH, "sh", bin], { encoding: "utf8", timeout: 10_000, maxBuffer: 64 * 1024 * 1024, env });
    if (r.error) return { code: 127, stdout: "", stderr: String(r.error.message) };
    return { code: r.status ?? 1, stdout: r.stdout ?? "", stderr: r.stderr ?? "" };
  }
  const r = spawnSync(bin, args, { encoding: "utf8", timeout: 40_000, env });
  if (r.error) return { code: 127, stdout: "", stderr: String(r.error.message) };
  return { code: r.status ?? 1, stdout: r.stdout ?? "", stderr: r.stderr ?? "" };
};

export class HerdrError extends Error {}

/**
 * No Herdr window to talk to: `herdr-app` is not running, or not installed. Its tabs and panes are then
 * optional (the standalone client draws the companions itself); the work that `hc` does still happens.
 * Every other failure of the window stays an error.
 */
export function noWindow(e: unknown): boolean {
  // A window that is not running, the standalone client, or a herdr-app binary that is not installed
  // (the runner's spawn error): never an ENOENT the running app reports about something else.
  return e instanceof HerdrError && e.message.startsWith("herdr-app ") && /no Herdr window|spawnSync \S*herdr-app ENOENT/.test(e.message);
}

/**
 * Set by the standalone client for every helper it runs (and inherited by what they start, such as a
 * quest's launcher): the Herdr desktop app is never started or asked, whether or not a window is open.
 */
export const STANDALONE_ENV = "COMPANION_STANDALONE";
export const standalone = () => process.env[STANDALONE_ENV] === "1";

export interface HcTerminal {
  address: string;
  labels: Record<string, string>;
  state: string;
  cwd?: string;
  foreground?: { pid?: number };
  name?: string | null;
  status?: { state: string; app?: string } | null;
}

export interface WorldTerminal {
  terminal: string;
  pane: string;
  status?: string | null;
  app?: string | null;
}
export interface WorldTab {
  id: string;
  name: string;
  active: boolean;
  terminals: WorldTerminal[];
}
export interface WorldSpace {
  id: string;
  name: string;
  folder: string;
  machine: string | null;
  active: boolean;
  tabs: WorldTab[];
}

export class Herdr {
  private run: Runner;
  constructor(run: Runner = defaultRunner) {
    this.run = run;
  }

  private json(cmd: string, args: string[]): any {
    if (cmd === "herdr-app" && standalone())
      throw new HerdrError(`herdr-app ${args.slice(0, 2).join(" ")}: no Herdr window: the standalone client draws the companions`);
    const r = this.run(cmd, args);
    let out: any = null;
    try {
      out = JSON.parse(r.stdout);
    } catch {
      /* not JSON */
    }
    if (r.code !== 0 || out?.error) {
      const e = out?.error;
      const msg = typeof e === "string" ? e : (e?.message ?? (r.stderr.trim() || r.stdout.trim() || `exit ${r.code}`));
      throw new HerdrError(`${cmd} ${args.slice(0, 2).join(" ")}: ${msg}`);
    }
    return out;
  }

  /** `herdr-app do <command> '<json>'`. */
  do(command: string, args: Record<string, unknown> = {}): any {
    return this.json("herdr-app", ["do", command, JSON.stringify(args)]);
  }

  world(): { spaces: WorldSpace[] } {
    return this.json("herdr-app", ["ls"]);
  }

  /**
   * Live terminals with labels and status. `hc events --json` opens with a
   * full snapshot, read as one line: one process for the whole listing. Without
   * it, `hc ls --json` (0.1.18) prints a compact view without labels and with
   * status as a word, and `hc get` fills in each terminal, one process each.
   */
  terminals(): HcTerminal[] {
    let list: any[] | null = null;
    try {
      const snap = this.json("hc", ["events", "--json"]);
      if (Array.isArray(snap?.terminals)) list = snap.terminals.filter((t: any) => t?.state !== "finished");
    } catch {
      /* unavailable or older: the slow way */
    }
    const rows: any[] =
      list ??
      (() => {
        const out = this.json("hc", ["ls", "--json"]);
        return Array.isArray(out) ? out : (out?.terminals ?? []);
      })();
    return rows.map((t) => {
      let full = t;
      if (!("labels" in t)) {
        try {
          const g = this.json("hc", ["get", t.address, "--json"]);
          full = { ...t, ...(g?.terminal ?? g) };
        } catch {
          /* gone since ls: keep the compact record */
        }
      }
      const status = typeof full.status === "string" ? { state: full.status } : (full.status ?? null);
      return { ...full, status, labels: normalizeLabels(full.labels) };
    });
  }

  /** Fetch one session, including finished terminals omitted by hc ls. */
  terminal(address: string): HcTerminal {
    const out = this.json("hc", ["get", address, "--json"]);
    const t = out?.terminal ?? out;
    return { ...t, labels: normalizeLabels(t?.labels) };
  }

  /** `hc keys <t> <keys…>`: named keys (enter, esc, shift+left, 2, …). */
  keys(terminal: string, keys: string[]): void {
    this.json("hc", ["keys", "--json", terminal, ...keys]);
  }

  /** `hc send`: paste text and press Enter once the program is at its prompt; never into a dialog. */
  send(terminal: string, text: string): { started: boolean | null; status: string | null } {
    const r = this.json("hc", ["send", "--json", terminal, text]);
    return { started: r?.started ?? null, status: r?.status ?? null };
  }

  /** `hc send --force`: paste text and press Enter, even into a dialog or form. */
  type(terminal: string, text: string): void {
    this.json("hc", ["send", "--json", "--force", terminal, text]);
  }

  label(terminal: string, labels: Record<string, string>): void {
    const kv = Object.entries(labels).map(([k, v]) => `${k}=${v}`);
    this.json("hc", ["label", terminal, ...kv, "--json"]);
  }

  start(argv: string[], cwd: string): { terminal: string } {
    const result = this.json("hc", ["run", "--bg", "--no-parent", "--no-notify", "--cwd", cwd, "--json", "--", ...argv]);
    if (!result?.address) throw new HerdrError("Core did not return a terminal address.");
    return { terminal: result.address };
  }

  /** Disable shell recovery before ending the program. Verify before deleting files. */
  stop(terminal: string): void {
    this.json("hc", ["keep", terminal, "--off", "--json"]);
    this.json("hc", ["kill", terminal, "--json"]);
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline) {
      const result = this.json("hc", ["get", terminal, "--json"]);
      if ((result?.terminal ?? result)?.state === "finished") return;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 100);
    }
    throw new HerdrError(`Terminal ${terminal} has not stopped. Worktree files were kept.`);
  }

  /** The pane showing a terminal, from `herdr-app ls`. */
  paneOf(terminal: string): { space: WorldSpace; tab: WorldTab; pane: string } | null {
    for (const space of this.world().spaces ?? [])
      for (const tab of space.tabs ?? [])
        for (const t of tab.terminals ?? []) if (t.terminal === terminal) return { space, tab, pane: t.pane };
    return null;
  }
}

/** Pane cleanup is idempotent: Herdr may remove it on process exit first. */
export function closePane(h: Pick<Herdr, "do">, pane: string): void {
  try {
    h.do("pane.close", { pane });
  } catch (e) {
    // Match the verified host response exactly; never swallow transport errors.
    if (e instanceof HerdrError && e.message === `herdr-app do pane.close: no pane ${JSON.stringify(pane)}`) return;
    throw e;
  }
}

/** Labels arrive as {k: v}, or as ["k=v"] / [[k, v]] from older builds. */
export function normalizeLabels(raw: unknown): Record<string, string> {
  if (!raw) return {};
  if (Array.isArray(raw)) {
    const out: Record<string, string> = {};
    for (const l of raw) {
      if (typeof l === "string") {
        const i = l.indexOf("=");
        if (i > 0) out[l.slice(0, i)] = l.slice(i + 1);
      } else if (Array.isArray(l) && l.length === 2) out[String(l[0])] = String(l[1]);
    }
    return out;
  }
  if (typeof raw === "object") return Object.fromEntries(Object.entries(raw as object).map(([k, v]) => [k, String(v)]));
  return {};
}
