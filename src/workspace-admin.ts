import { failSessionQuests, failWorktreeQuests } from "./quest-board.ts";
import { createHash, randomBytes } from "node:crypto";
import { mkdirSync, readFileSync, renameSync, writeFileSync, realpathSync, rmSync } from "node:fs";
import { spawn as spawnProcess, spawnSync } from "node:child_process";
import { basename, join, relative, isAbsolute } from "node:path";
import { waifuHome, CLI_ENTRY, LABEL } from "./paths.ts";
import { forgetTerminal, readSpawn } from "./store.ts";
import { Herdr, closePane, noWindow, standalone } from "./herdr.ts";
import { prepareWorkspace } from "./worktrees.ts";
const nameFile = (path: string) => join(waifuHome(), "worktree-names", createHash("sha256").update(path).digest("hex") + ".json");
export function worktreeName(path: string): string {
  try {
    const data = JSON.parse(readFileSync(nameFile(path), "utf8"));
    return data.path === path && typeof data.name === "string" ? data.name : "";
  } catch {
    return "";
  }
}
export function workspaceFor(terminal: string, spawn: string, h = new Herdr(), allowFinished = false) {
  if (terminal.includes("/")) throw new Error("Worktree management requires a local companion.");
  const t = h.terminals().find((t) => t.address === terminal);
  const stored = readSpawn(terminal);
  const valid = t && t.labels[LABEL.spawn] === spawn && t.labels[LABEL.character];
  if ((!valid || t.state !== "live") && !(allowFinished && (!t || t.state === "finished") && stored?.spawn === spawn))
    throw new Error("This companion session has changed. Reopen worktree settings.");
  const cwd = valid ? t.labels[LABEL.worktree] || t.cwd : stored?.worktree || stored?.cwd;
  if (!cwd) throw new Error("This companion has no workspace folder.");
  const w = prepareWorkspace(cwd, "", "", false);
  return { ...w, path: w.worktree ?? w.cwd };
}
export function renameWorktree(terminal: string, spawn: string, name: string, h = new Herdr()) {
  name = name.trim();
  if (name.length > 80 || /[\x00-\x1f\x7f]/.test(name))
    throw new Error("Use a display name of at most 80 characters, without line breaks.");
  const { path } = workspaceFor(terminal, spawn, h);
  const file = nameFile(path);
  mkdirSync(join(waifuHome(), "worktree-names"), { recursive: true, mode: 0o700 });
  const tmp = `${file}.${process.pid}.tmp`;
  writeFileSync(tmp, JSON.stringify({ path, name }), { mode: 0o600 });
  renameSync(tmp, file);
  return { path, name };
}

function gitAt(path: string, args: string[]) {
  const r = spawnSync("git", ["-C", path, ...args], {
    encoding: "utf8",
    timeout: args[0] === "worktree" && args[1] === "remove" ? 600000 : 20000,
    maxBuffer: 8 * 1024 * 1024,
  });
  if (r.error || r.status !== 0) throw new Error(r.error?.message || r.stderr.trim() || "Git operation failed");
  return r.stdout.trim();
}
const inside = (path: string, root: string) => {
  try {
    const rel = relative(root, realpathSync(path));
    return rel === "" || (!rel.startsWith(".." + "/") && rel !== ".." && !isAbsolute(rel));
  } catch {
    return false;
  }
};
function affectedTerminals(path: string, h: Herdr) {
  return h
    .terminals()
    .filter(
      (t) =>
        t.state === "live" &&
        !t.address.includes("/") &&
        ((t.cwd && inside(t.cwd, path)) || (t.labels[LABEL.worktree] && inside(t.labels[LABEL.worktree], path))),
    );
}
function removalInfo(path: string) {
  path = realpathSync(path);
  const root = realpathSync(gitAt(path, ["rev-parse", "--show-toplevel"]));
  if (path !== root) throw new Error("Removal requires a worktree root.");
  const common = realpathSync(gitAt(path, ["rev-parse", "--path-format=absolute", "--git-common-dir"]));
  const gitDir = realpathSync(gitAt(path, ["rev-parse", "--absolute-git-dir"]));
  if (common === gitDir) throw new Error("The main checkout is protected. Only linked Git worktrees can be nuked.");
  const records = gitAt(path, ["worktree", "list", "--porcelain", "-z"])
    .split("\0\0")
    .map((block) => block.split("\0"));
  const entry = records.find((fields) => fields.includes(`worktree ${path}`));
  if (!entry) throw new Error("This folder is not a registered Git worktree.");
  if (entry.some((f) => f === "locked" || f.startsWith("locked ")))
    throw new Error("This worktree is locked. Unlock it explicitly in Git before removing it.");
  const branch = entry.find((f) => f.startsWith("branch refs/heads/"))?.slice("branch refs/heads/".length) || "";
  if (branch && records.some((fields) => fields !== entry && fields.includes(`branch refs/heads/${branch}`)))
    throw new Error("This branch is also checked out elsewhere; removal is blocked.");
  const project = records[0].find((f) => f.startsWith("worktree "))?.slice(9);
  if (!project || project === path) throw new Error("Cannot establish a separate main checkout.");
  const status = gitAt(path, ["status", "--porcelain=v1", "--untracked-files=all"]);
  return {
    path,
    project,
    gitDir,
    branch,
    head: gitAt(path, ["rev-parse", "HEAD"]),
    changes: status ? status.split("\n").length : 0,
    status,
  };
}
export function nukePreview(terminal: string, spawn: string, h = new Herdr()) {
  const w = workspaceFor(terminal, spawn, h, true),
    info = removalInfo(w.path);
  const terminals = affectedTerminals(info.path, h)
    .map((t) => ({ terminal: t.address, spawn: t.labels[LABEL.spawn] || "", name: t.labels[LABEL.character] || t.name || "Terminal" }))
    .sort((a, b) => a.terminal.localeCompare(b.terminal));
  const token = createHash("sha256")
    .update(JSON.stringify({ ...info, terminals }))
    .digest("hex");
  return { ...info, terminals, token, phrase: `DELETE ${basename(info.path)}`, name: worktreeName(info.path) || basename(info.path) };
}
/** Tests use disposable repositories and a fake Herdr; no shell interpolation. */
export function nukeWorktree(
  terminal: string,
  spawn: string,
  token: string,
  phrase: string,
  h = new Herdr(),
  progress = (_message: string) => {},
) {
  const plan = nukePreview(terminal, spawn, h);
  if (token !== plan.token || phrase !== plan.phrase)
    throw new Error("The worktree or its terminals changed, or the confirmation does not match. Review it again.");
  const dir = join(waifuHome(), "worktree-jobs");
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  const lock = join(dir, createHash("sha256").update(plan.path).digest("hex") + ".lock");
  try {
    writeFileSync(lock, JSON.stringify({ pid: process.pid, path: plan.path }), { flag: "wx", mode: 0o600 });
  } catch {
    throw new Error("Another removal is already running for this worktree.");
  }
  try {
    // The panes showing these terminals, to close at the end; without a Herdr window there are none.
    let panes: string[] = [],
      windowOpen = true;
    try {
      panes = h
        .world()
        .spaces.flatMap((s) => s.tabs.flatMap((t) => t.terminals))
        .filter((t) => plan.terminals.some((p) => p.terminal === t.terminal))
        .map((t) => t.pane);
    } catch (e) {
      if (!noWindow(e)) throw e;
      windowOpen = false;
    }
    const records = plan.terminals.map((t) => ({ terminal: t.terminal, spawn: t.spawn, record: readSpawn(t.terminal) }));
    for (const member of plan.terminals) {
      progress(`Stopping ${member.name} (${member.terminal})…`);
      const current = h.terminals().find((t) => t.address === member.terminal && t.state === "live");
      if (current && (current.labels[LABEL.spawn] || "") !== member.spawn)
        throw new Error("A terminal was replaced during removal. Files were kept.");
      if (current) h.stop(member.terminal);
      failSessionQuests(member.terminal, member.spawn, "Companion stopped for worktree removal before completion.");
    }
    // A new terminal must never be silently killed/deleted after the review.
    if (affectedTerminals(plan.path, h).length)
      throw new Error("A terminal is still running in this worktree. Files were kept; stop it and review again.");
    const latest = removalInfo(plan.path);
    if (latest.gitDir !== plan.gitDir || latest.branch !== plan.branch || latest.head !== plan.head)
      throw new Error("Git identity changed while stopping terminals. Files were kept; review again.");
    progress("Removing worktree and its files…");
    gitAt(plan.project, ["worktree", "remove", "--force", plan.path]);
    failWorktreeQuests(plan.path);
    const warnings: string[] = [];
    if (plan.branch) {
      try {
        gitAt(plan.project, ["branch", "-D", "--", plan.branch]);
      } catch (e) {
        warnings.push(`Worktree removed, but branch ${plan.branch} remains: ${(e as Error).message}`);
      }
    }
    try {
      rmSync(nameFile(plan.path), { force: true });
    } catch (e) {
      warnings.push(`Display-name cleanup failed: ${(e as Error).message}`);
    }
    for (const { terminal, spawn, record } of records) {
      if (readSpawn(terminal)?.spawn !== spawn) continue;
      try {
        forgetTerminal(terminal);
      } catch (e) {
        warnings.push(`Companion cleanup failed for ${terminal}: ${(e as Error).message}`);
      }
      if (record?.modPane) panes.push(record.modPane);
    }
    if (!windowOpen && standalone() && records.some((r) => r.record?.modPane))
      warnings.push("If the Herdr app is open, its boxes for these companions stay until you close them.");
    if (windowOpen)
      for (const pane of new Set(panes)) {
        try {
          closePane(h, pane);
        } catch (e) {
          if (!noWindow(e)) warnings.push(`Pane ${pane} could not be closed: ${(e as Error).message}`);
        }
      }
    return { path: plan.path, warnings };
  } finally {
    rmSync(lock, { force: true });
  }
}
const jobPath = (id: string) => {
  if (!/^[a-f0-9]{24}$/.test(id)) throw new Error("Invalid removal job.");
  return join(waifuHome(), "worktree-jobs", `${id}.json`);
};
function writeJob(id: string, data: any) {
  const file = jobPath(id),
    tmp = file + `.${process.pid}.tmp`;
  writeFileSync(tmp, JSON.stringify(data), { mode: 0o600 });
  renameSync(tmp, file);
}
export function readNukeJob(id: string) {
  return JSON.parse(readFileSync(jobPath(id), "utf8"));
}
export function startNuke(terminal: string, spawn: string, token: string, phrase: string) {
  const preview = nukePreview(terminal, spawn);
  if (preview.token !== token || preview.phrase !== phrase)
    throw new Error("The worktree changed or confirmation does not match. Review it again.");
  const id = randomBytes(12).toString("hex");
  mkdirSync(join(waifuHome(), "worktree-jobs"), { recursive: true, mode: 0o700 });
  const job = { id, terminal, spawn, token, phrase, path: preview.path, state: "running", message: "Starting removal…", ts: Date.now() };
  writeJob(id, job);
  const child = spawnProcess(process.execPath, ["--disable-warning=ExperimentalWarning", CLI_ENTRY, "worktree-admin", "perform", id], {
    detached: true,
    stdio: "ignore",
  });
  child.on("error", (e) => writeJob(id, { ...job, state: "failed", message: e.message }));
  child.unref();
  return { id };
}
export function performNuke(id: string) {
  const job = readNukeJob(id);
  if (job.state !== "running") throw new Error("This removal job is already finished.");
  try {
    const result = nukeWorktree(job.terminal, job.spawn, job.token, job.phrase, new Herdr(), (message) =>
      writeJob(id, { ...job, message }),
    );
    writeJob(id, {
      ...job,
      state: "done",
      message: result.warnings.length ? result.warnings.join("\n") : "Worktree, branch and companions removed.",
      result,
    });
  } catch (e) {
    writeJob(id, { ...job, state: "failed", message: (e as Error).message });
  }
}
