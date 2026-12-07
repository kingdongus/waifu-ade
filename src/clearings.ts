// A project's clearings (its waifus' worktrees under `.<project>-companions/`) as the user reviews them for
// cleanup: each one's pull request and CI, whether everything in it is merged, who works there, and whether
// it may go. Removal checks all of it again just before it deletes, and deletes only what is safe to lose:
// a merged worktree with nothing uncommitted, no live waifu, and no lock.
//
// Pull requests come from GitHub's own CLI (`gh pr list`), read once a project every two minutes at most
// and kept in `<state>/clearings/`. Without `gh`, or for a repository it cannot read, there is no pull
// request information; merged-into-the-default-branch still counts.
import { spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { existsSync, mkdirSync, readFileSync, realpathSync, renameSync, writeFileSync } from "node:fs";
import { basename, join, relative, isAbsolute } from "node:path";
import { stateDir } from "./paths.ts";
import { Herdr } from "./herdr.ts";
import { LABEL } from "./paths.ts";
import { affectedTerminals, forgetWorktreeName, worktreeName } from "./workspace-admin.ts";
import { bareCheckoutRoot, companionsDir } from "./worktrees.ts";
import { failWorktreeQuests } from "./quest-board.ts";

export type Ci = "pass" | "fail" | "pending" | "none";
export type PullRequest = {
  number: number;
  url: string;
  /** OPEN, MERGED or CLOSED. */
  state: string;
  draft: boolean;
  ci: Ci;
  /** The branch it is from, its last commit, and the branch it was to be merged into. */
  branch: string;
  head: string;
  base: string;
};

/** How long a project's pull requests are taken as they were read. */
export const PR_FRESH_MS = 120_000;

const FAILED = new Set(["FAILURE", "TIMED_OUT", "CANCELLED", "ACTION_REQUIRED", "STARTUP_FAILURE", "ERROR"]);

/**
 * The checks of a pull request's last commit, as one word: any failed, else any still running, else passed.
 * A check run more than once counts by its latest run.
 */
export function ciOf(rollup: unknown): Ci {
  if (!Array.isArray(rollup) || rollup.length === 0) return "none";
  const latest = new Map<string, any>();
  for (const c of rollup) {
    const key = `${c?.workflowName ?? ""}\t${c?.name ?? c?.context ?? ""}`;
    const at = String(c?.startedAt ?? c?.completedAt ?? "");
    const was = latest.get(key);
    if (!was || at > String(was.startedAt ?? was.completedAt ?? "")) latest.set(key, c);
  }
  let pending = false;
  for (const c of latest.values()) {
    // A check run has a status and, once completed, a conclusion; a commit status has a state.
    const done = c.__typename === "StatusContext" ? c.state !== "PENDING" && c.state !== "EXPECTED" : c.status === "COMPLETED";
    const result = c.__typename === "StatusContext" ? c.state : c.conclusion;
    if (!done) pending = true;
    else if (FAILED.has(String(result))) return "fail";
  }
  return pending ? "pending" : "pass";
}

/** Every pull request's fields, and the open ones' checks: asking for the checks of a hundred at once times GitHub out. */
export const PR_FIELDS = "number,url,state,isDraft,headRefName,headRefOid,baseRefName";
export const CHECK_FIELDS = "number,statusCheckRollup";

/** `gh pr list --json` as pull requests by branch: an open one before the others, else the newest. */
export function parsePullRequests(json: unknown): Map<string, PullRequest> {
  const out = new Map<string, PullRequest>();
  if (!Array.isArray(json)) return out;
  for (const p of json) {
    if (typeof p?.headRefName !== "string" || typeof p?.number !== "number") continue;
    const pr: PullRequest = {
      number: p.number,
      url: String(p.url ?? ""),
      state: String(p.state ?? ""),
      draft: Boolean(p.isDraft),
      ci: ciOf(p.statusCheckRollup),
      branch: p.headRefName,
      head: String(p.headRefOid ?? ""),
      base: String(p.baseRefName ?? ""),
    };
    const was = out.get(pr.branch);
    // gh lists the newest first: a later one replaces it only by being open where it is not.
    if (!was || (pr.state === "OPEN" && was.state !== "OPEN")) out.set(pr.branch, pr);
  }
  return out;
}

type PrCache = { at: number; prs: PullRequest[]; note?: string };
const cacheFile = (project: string) =>
  join(stateDir(), "clearings", `${createHash("sha256").update(project).digest("hex").slice(0, 24)}.json`);

/**
 * The project's pull requests by branch, read again when the last reading is older than two minutes. Without
 * `refresh`, the last reading whatever its age (a removal decides on what the review showed, and quickly).
 */
export function pullRequests(project: string, now = Date.now(), refresh = true): { prs: Map<string, PullRequest>; note?: string } {
  const file = cacheFile(project);
  let cached: PrCache | undefined;
  try {
    cached = JSON.parse(readFileSync(file, "utf8")) as PrCache;
  } catch {
    /* not read yet */
  }
  if (!refresh) return { prs: new Map((cached?.prs ?? []).map((p) => [p.branch, p])), note: cached?.note };
  // A failed reading is tried again sooner than a good one is renewed.
  if (cached && now - cached.at < (cached.note ? PR_FRESH_MS / 4 : PR_FRESH_MS))
    return { prs: new Map(cached.prs.map((p) => [p.branch, p])), note: cached.note };
  const gh = process.env.WAIFU_GH || "gh";
  const ask = (state: string, limit: number, fields: string): { json?: unknown; note?: string } => {
    const r = spawnSync(gh, ["pr", "list", "--state", state, "--limit", String(limit), "--json", fields], {
      cwd: project,
      encoding: "utf8",
      timeout: 30_000,
      maxBuffer: 16 * 1024 * 1024,
      env: { ...process.env, GH_PROMPT_DISABLED: "1", NO_COLOR: "1" },
    });
    if (r.error)
      return { note: (r.error as NodeJS.ErrnoException).code === "ENOENT" ? "GitHub's CLI (gh) is not installed." : r.error.message };
    if (r.status !== 0) return { note: (r.stderr || "gh could not list the pull requests.").trim().split("\n")[0] };
    try {
      return { json: JSON.parse(r.stdout) };
    } catch {
      return { note: "gh answered with something that is not a list of pull requests." };
    }
  };
  let prs = new Map<string, PullRequest>();
  const all = ask("all", 200, PR_FIELDS);
  let note = all.note;
  if (!note) {
    prs = parsePullRequests(all.json);
    // The open ones' checks; without them an open pull request says nothing about CI.
    const checks = ask("open", 100, CHECK_FIELDS);
    if (Array.isArray(checks.json)) {
      const ci = new Map(checks.json.map((c: any) => [c?.number, ciOf(c?.statusCheckRollup)]));
      for (const pr of prs.values()) pr.ci = ci.get(pr.number) ?? "none";
    }
  }
  // GitHub not answering now does not forget what it said before.
  if (note && cached?.prs.length) prs = new Map(cached.prs.map((p) => [p.branch, p]));
  mkdirSync(join(stateDir(), "clearings"), { recursive: true });
  const tmp = `${file}.${process.pid}.tmp`;
  writeFileSync(tmp, JSON.stringify({ at: now, prs: [...prs.values()], note } satisfies PrCache));
  renameSync(tmp, file);
  return { prs, note };
}

function git(cwd: string, args: string[], timeout = 20_000): { ok: boolean; out: string; err: string } {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8", timeout, maxBuffer: 16 * 1024 * 1024 });
  return { ok: !r.error && r.status === 0, out: (r.stdout ?? "").trim(), err: (r.stderr ?? r.error?.message ?? "").trim() };
}

const inside = (path: string, root: string) => {
  const rel = relative(root, path);
  return rel !== "" && !rel.startsWith("..") && !isAbsolute(rel);
};

/** The branch everything is merged into: the remote's default branch as last fetched, else main or master. */
export function baseRef(project: string): string | undefined {
  const remote = git(project, ["rev-parse", "--abbrev-ref", "origin/HEAD"]);
  if (remote.ok && remote.out && remote.out !== "origin/HEAD") return remote.out;
  for (const local of ["main", "master"]) if (git(project, ["rev-parse", "--verify", "--quiet", `refs/heads/${local}`]).ok) return local;
  return undefined;
}

export type Clearing = {
  path: string;
  /** The name the user gave it, else its folder's. */
  name: string;
  branch: string;
  head: string;
  /** Its last commit's subject. */
  subject: string;
  locked: boolean;
  pr?: PullRequest;
  /** "pr": its pull request was merged with this commit in it; "base": every commit is on the default branch. */
  merged: "pr" | "base" | "";
  /** Files changed or not yet tracked; counted only where it matters (merged, no waifu). */
  changes: number;
  /** The live waifus there, by terminal, session and character id. */
  waifus: { terminal: string; spawn: string; character: string }[];
  /** It may be removed: merged, nothing uncommitted, no live waifu, not locked. */
  candidate: boolean;
  /** Why it may go, or why it stays. */
  why: string;
};

export type Report = { project: string; base?: string; note?: string; clearings: Clearing[] };

/**
 * Commits in a worktree's history (its HEAD's and its branch's reflogs) that no branch, remote branch or tag
 * holds: an agent's work after a reset, or on a detached HEAD. Removing the worktree and its branch removes
 * those reflogs. `undefined` when Git could not say.
 */
export function lostCommits(path: string, branch: string): number | undefined {
  const logs = [git(path, ["log", "-g", "--format=%H", "-n", "300", "HEAD"])];
  if (branch) logs.push(git(path, ["log", "-g", "--format=%H", "-n", "300", `refs/heads/${branch}`]));
  const hashes = [...new Set(logs.filter((l) => l.ok).flatMap((l) => l.out.split("\n").filter(Boolean)))];
  if (!hashes.length) return 0;
  const r = git(path, ["rev-list", "--count", ...hashes, "--not", "--branches", "--remotes", "--tags"]);
  return r.ok ? Number(r.out) || 0 : undefined;
}

/** What `clearings` reviews: one worktree only (a removal), and whether GitHub is asked again. */
export type Scope = { now?: number; only?: string; refresh?: boolean };

/** The project's companion worktrees, each with what the cleanup needs to know. */
export function clearings(projectPath: string, h = new Herdr(), scope: Scope = {}): Report {
  const now = scope.now ?? Date.now();
  const project = realpathSync(projectPath);
  // A checkout flagged bare (core.bare) has no work tree to Git, and counts as its project all the same.
  const top = git(project, ["rev-parse", "--show-toplevel"]);
  const common = git(project, ["rev-parse", "--path-format=absolute", "--git-common-dir"]);
  const root = top.ok ? top.out : common.ok ? bareCheckoutRoot(common.out) : null;
  if (!root || realpathSync(root) !== project) throw new Error(`${project} is not the main checkout of a Git repository.`);
  const home = existsSync(companionsDir(project)) ? realpathSync(companionsDir(project)) : companionsDir(project);
  const list = git(project, ["worktree", "list", "--porcelain", "-z"]);
  if (!list.ok) throw new Error(list.err || "git worktree list failed.");
  const entries = list.out
    .split("\0\0")
    .map((block) => block.split("\0").filter(Boolean))
    .filter((fields) => fields[0]?.startsWith("worktree "));
  const base = baseRef(project);
  const { prs, note } = pullRequests(project, now, scope.refresh ?? true);
  // The default branch by its local name: the branch a pull request must have been merged into, and one never removed.
  const baseName = base?.startsWith("origin/") ? base.slice("origin/".length) : base;
  const terminals = h.terminals();
  const herdr = { terminals: () => terminals } as unknown as Herdr;
  const out: Clearing[] = [];
  for (const fields of entries) {
    const path = fields[0].slice("worktree ".length);
    if (!inside(path, home) || fields.includes("prunable") || fields.some((f) => f.startsWith("prunable ")) || !existsSync(path)) continue;
    if (scope.only && path !== scope.only) continue;
    const branch = fields.find((f) => f.startsWith("branch refs/heads/"))?.slice("branch refs/heads/".length) ?? "";
    const head = fields.find((f) => f.startsWith("HEAD "))?.slice(5) ?? "";
    const locked = fields.some((f) => f === "locked" || f.startsWith("locked "));
    const pr = branch ? prs.get(branch) : undefined;
    const isAncestor = (of: string) => Boolean(head && of && git(project, ["merge-base", "--is-ancestor", head, of]).ok);
    // A pull request counts when it went into the default branch: one merged into another branch is not there yet.
    const intoBase = Boolean(pr && baseName && pr.base === baseName);
    const merged: Clearing["merged"] =
      pr?.state === "MERGED" && intoBase && isAncestor(pr.head) ? "pr" : base && isAncestor(base) ? "base" : "";
    // The default branch, or main or master, is never removed: its branch would go with it.
    const mainBranch = Boolean(branch && (branch === baseName || branch === "main" || branch === "master"));
    const waifus = affectedTerminals(path, herdr).map((t) => ({
      terminal: t.address,
      spawn: t.labels[LABEL.spawn] || "",
      character: t.labels[LABEL.character] || "",
    }));
    // A status, and its history, only where they decide something: they are the slowest readings. One that
    // could not be read keeps the worktree.
    const ask = Boolean(merged) && !waifus.length && !locked && !mainBranch;
    const status = ask ? git(path, ["status", "--porcelain=v1", "--untracked-files=normal"]) : undefined;
    const changes = status?.ok ? status.out.split("\n").filter(Boolean).length : 0;
    const lost = ask && status?.ok && changes === 0 ? lostCommits(path, branch) : 0;
    const candidate = ask && Boolean(status?.ok) && changes === 0 && lost === 0;
    const why = locked
      ? "It is locked in Git."
      : waifus.length
        ? `${waifus.length === 1 ? "A waifu works" : `${waifus.length} waifus work`} here.`
        : mainBranch
          ? `It has ${branch} checked out.`
          : !merged
            ? pr?.state === "OPEN"
              ? `Pull request #${pr.number} is still open.`
              : pr?.state === "MERGED" && !intoBase
                ? `Pull request #${pr.number} was merged into ${pr.base}, not ${baseName ?? "the default branch"}.`
                : "Not everything in it is merged."
            : !status?.ok
              ? "Its status could not be read."
              : changes
                ? `${changes} file${changes === 1 ? " is" : "s are"} changed or not committed.`
                : lost === undefined
                  ? "Its history could not be read."
                  : lost
                    ? `${lost} commit${lost === 1 ? " in its history is" : "s in its history are"} on no branch.`
                    : merged === "pr"
                      ? `Merged in pull request #${pr!.number}.`
                      : `Everything in it is on ${base}.`;
    out.push({
      path,
      name: worktreeName(path) || basename(path),
      branch,
      head,
      subject: candidate ? git(path, ["log", "-1", "--format=%s"]).out : "",
      locked,
      pr,
      merged,
      changes,
      waifus,
      candidate,
      why,
    });
  }
  out.sort((a, b) => Number(b.candidate) - Number(a.candidate) || a.name.localeCompare(b.name));
  return { project, base, note, clearings: out };
}

/**
 * Removes one clearing the user chose in the review, if it is still what was reviewed (the same commit) and
 * still safe to lose: merged, nothing uncommitted, no live waifu, not locked. Its local branch goes with it;
 * the remote branch and the pull request stay.
 */
export function removeClearing(projectPath: string, path: string, head: string, h = new Herdr()): { path: string; warnings: string[] } {
  const real = existsSync(path) ? realpathSync(path) : path;
  // This one worktree only, on the pull requests the review showed: quick enough for the app's time limit.
  const report = clearings(projectPath, h, { only: real, refresh: false });
  const c = report.clearings.find((x) => x.path === real || x.path === path);
  if (!c) throw new Error("It is no longer a worktree of this project.");
  if (c.head !== head) throw new Error("It has a different commit than when you reviewed it. Review it again.");
  if (!c.candidate) throw new Error(`Kept: ${c.why}`);
  // A waifu that came in while it was being checked: asked again, at the last moment.
  if (affectedTerminals(c.path, h).length) throw new Error("Kept: A waifu works here.");
  // Without --force: Git itself refuses a worktree with changes it would lose.
  const removed = git(report.project, ["worktree", "remove", c.path], 600_000);
  if (!removed.ok) throw new Error(removed.err || "git worktree remove failed.");
  const warnings: string[] = [];
  if (c.branch) {
    const b = git(report.project, ["branch", "-D", "--", c.branch]);
    if (!b.ok) warnings.push(`The branch ${c.branch} stays: ${b.err}`);
  }
  forgetWorktreeName(c.path);
  failWorktreeQuests(c.path);
  return { path: c.path, warnings };
}

/** `waifu clearings <project>`, as text. */
export function describeClearings(r: Report): string {
  const lines = [
    `${r.project}: ${r.clearings.length} worktree${r.clearings.length === 1 ? "" : "s"}${r.base ? `, merged into ${r.base}` : ""}.`,
  ];
  if (r.note) lines.push(`(No pull requests: ${r.note})`);
  for (const c of r.clearings) {
    const pr = c.pr ? ` #${c.pr.number} ${c.pr.state.toLowerCase()}${c.pr.ci !== "none" ? `, CI ${c.pr.ci}` : ""}` : "";
    lines.push(`${c.candidate ? "  may go " : "  stays  "} ${c.name} (${c.branch || "detached"})${pr}: ${c.why}`);
  }
  return lines.join("\n");
}
