// Thin wrappers over the two CLIs: `herdr-app` (the window) and `hc` (core).

import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { delimiter, join } from "node:path";
import { home } from "./paths.ts";

export interface RunResult { code: number; stdout: string; stderr: string }
export type Runner = (cmd: string, args: string[]) => RunResult;

export function findBin(name: string): string | null {
  const dirs = [...(process.env.PATH ?? "").split(delimiter), join(home(), ".local/bin"), "/opt/homebrew/bin", "/usr/local/bin"];
  for (const d of dirs) {
    const p = join(d, name);
    if (d && existsSync(p)) return p;
  }
  return null;
}

export const defaultRunner: Runner = (cmd, args) => {
  const bin = findBin(cmd) ?? cmd;
  const r = spawnSync(bin, args, { encoding: "utf8", timeout: 40_000 });
  if (r.error) return { code: 127, stdout: "", stderr: String(r.error.message) };
  return { code: r.status ?? 1, stdout: r.stdout ?? "", stderr: r.stderr ?? "" };
};

export class HerdrError extends Error {}

export interface HcTerminal {
  address: string;
  labels: Record<string, string>;
  state: string;
  cwd?: string;
  foreground?: { pid?: number };
  name?: string | null;
  status?: { state: string; app?: string } | null;
}

export interface WorldTerminal { terminal: string; pane: string; status?: string | null; app?: string | null }
export interface WorldTab { id: string; name: string; active: boolean; terminals: WorldTerminal[] }
export interface WorldSpace { id: string; name: string; folder: string; machine: string | null; active: boolean; tabs: WorldTab[] }

export class Herdr {
  private run: Runner;
  constructor(run: Runner = defaultRunner) { this.run = run; }

  private json(cmd: string, args: string[]): any {
    const r = this.run(cmd, args);
    let out: any = null;
    try { out = JSON.parse(r.stdout); } catch { /* not JSON */ }
    if (r.code !== 0 || out?.error) {
      const e = out?.error;
      const msg = typeof e === "string" ? e : e?.message ?? (r.stderr.trim() || r.stdout.trim() || `exit ${r.code}`);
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
   * Live terminals with labels and status. `hc ls --json` (0.1.18) prints a
   * compact view without labels and with status as a word; `hc get` has the
   * full record, so terminals missing labels are looked up one by one.
   */
  terminals(): HcTerminal[] {
    const out = this.json("hc", ["ls", "--json"]);
    const list: any[] = Array.isArray(out) ? out : out?.terminals ?? [];
    return list.map((t) => {
      let full = t;
      if (!("labels" in t)) {
        try {
          const g = this.json("hc", ["get", t.address, "--json"]);
          full = { ...t, ...(g?.terminal ?? g) };
        } catch { /* gone since ls: keep the compact record */ }
      }
      const status = typeof full.status === "string" ? { state: full.status } : full.status ?? null;
      return { ...full, status, labels: normalizeLabels(full.labels) };
    });
  }

  /** Fetch one session, including finished terminals omitted by hc ls. */
  terminal(address: string): HcTerminal {
    const out = this.json("hc",["get",address,"--json"]);
    const t = out?.terminal ?? out;
    return {...t,labels:normalizeLabels(t?.labels)};
  }

  label(terminal: string, labels: Record<string, string>): void {
    const kv = Object.entries(labels).map(([k, v]) => `${k}=${v}`);
    this.json("hc", ["label", terminal, ...kv, "--json"]);
  }

  start(argv:string[],cwd:string): {terminal:string} {
    const result=this.json("hc",["run","--bg","--no-parent","--no-notify","--cwd",cwd,"--json","--",...argv]);
    if(!result?.address)throw new HerdrError("Core did not return a terminal address.");
    return {terminal:result.address};
  }

  /** Disable shell recovery before ending the program. Verify before deleting files. */
  stop(terminal: string): void {
    this.json("hc",["keep",terminal,"--off","--json"]);
    this.json("hc",["kill",terminal,"--json"]);
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline) {
      const result = this.json("hc",["get",terminal,"--json"]);
      if ((result?.terminal ?? result)?.state === "finished") return;
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)),0,0,100);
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
export function closePane(h: Pick<Herdr,"do">, pane: string): void {
  try { h.do("pane.close",{pane}); }
  catch (e) {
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
      if (typeof l === "string") { const i = l.indexOf("="); if (i > 0) out[l.slice(0, i)] = l.slice(i + 1); }
      else if (Array.isArray(l) && l.length === 2) out[String(l[0])] = String(l[1]);
    }
    return out;
  }
  if (typeof raw === "object") return Object.fromEntries(Object.entries(raw as object).map(([k, v]) => [k, String(v)]));
  return {};
}
