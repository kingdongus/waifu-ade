import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, realpathSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";
import { home, waifuHome } from "./paths.ts";

/** The same folder, through symlinks and `~`. */
export function samePath(a: string | undefined, b: string): boolean {
  if (!a) return false;
  const norm = (p: string) => {
    const x = p.startsWith("~") ? join(home(), p.slice(1)) : p;
    try {
      return realpathSync(x);
    } catch {
      return resolve(x);
    }
  };
  return norm(a) === norm(b);
}

function git(cwd: string, args: string[]): string {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
  if (r.error || r.status !== 0) throw new Error(r.error?.message || r.stderr.trim() || `git ${args[0]} failed`);
  return r.stdout.trim();
}

/** A git query that may fail: its output, or null. */
function ask(cwd: string, args: string[]): string | null {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
  return r.error || r.status !== 0 ? null : r.stdout.trim();
}

/** How long a new worktree waits for its remote before it starts from the last fetched copy. */
const FETCH_MS = 5000;
/** Nothing git could read as an option or a revision expression: a branch, `remote/branch`, a full ref or a commit. */
export const validBase = (base: string) =>
  /^[^-\s~^:?*[\\\x00-\x1f\x7f][^\s~^:?*[\\\x00-\x1f\x7f]*$/.test(base) && !base.includes("..") && !base.includes("@{");

/** The folder beside a project that holds its waifus' worktrees: `.<project>-companions`. */
export function companionsDir(project: string): string {
  return join(dirname(project), `.${basename(project)}-companions`);
}

/**
 * What new worktrees of a project start from, as the app's settings say: `default` (the remote's default
 * branch, fetched now; the local one where there is no remote), `head` (the checkout the launch names), or
 * a branch by name. A project's own choice comes before the general one; unreadable settings read as `default`.
 */
export function baseSetting(project: string): string {
  try {
    const s = JSON.parse(readFileSync(join(waifuHome(), "app-settings.json"), "utf8"));
    // As the app reads them (`read_settings`): a project's base is a name git cannot misread, the general one a rule.
    const own = s.worktree_bases?.[project];
    if (typeof own === "string" && validBase(own)) return own;
    if (s.worktree_base === "head") return "head";
  } catch {
    /* No settings yet, or none that parse: the default. */
  }
  return "default";
}

/** A git command that talks to a remote: no prompt on the terminal or from ssh, and at most `FETCH_MS`. */
function remoteGit(cwd: string, args: string[]) {
  const ssh = process.env.GIT_SSH_COMMAND || ask(cwd, ["config", "--get", "core.sshCommand"]) || "ssh";
  return spawnSync("git", ["-C", cwd, ...args], {
    encoding: "utf8",
    timeout: FETCH_MS,
    env: {
      ...process.env,
      GIT_TERMINAL_PROMPT: "0",
      LC_ALL: "C",
      GIT_SSH_COMMAND: `${ssh} -oBatchMode=yes -oConnectTimeout=${Math.ceil(FETCH_MS / 1000)}`,
    },
  });
}

/** `ok`: the remote's branch is now in `refs/remotes`; `missing`: the remote has no such branch; `failed`: it did not answer, or refused. */
function fetchBranch(cwd: string, remote: string, branch: string): "ok" | "missing" | "failed" {
  for (let attempt = 0; ; attempt++) {
    const r = remoteGit(cwd, ["fetch", "--quiet", "--no-tags", remote, `+refs/heads/${branch}:refs/remotes/${remote}/${branch}`]);
    if (!r.error && r.status === 0) return "ok";
    if (/couldn'?t find remote ref/i.test(r.stderr ?? "")) return "missing";
    // Another launch fetching the same branch holds its lock for a moment: that is not a remote out of reach.
    if (attempt < 2 && /cannot lock ref|\.lock/i.test(r.stderr ?? "")) {
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 150);
      continue;
    }
    return "failed";
  }
}

/** The branch the remote itself calls its default, asked now; null when it does not say or does not answer. */
function remoteDefault(cwd: string, remote: string): string | null {
  const r = remoteGit(cwd, ["ls-remote", "--symref", remote, "HEAD"]);
  const named = r.error || r.status !== 0 ? null : /^ref: refs\/heads\/(\S+)\s+HEAD$/m.exec(r.stdout ?? "")?.[1];
  return named && validBase(named) ? named : null;
}

export type Base = { commit: string; label: string; warnings: string[] };

/**
 * The commit a new worktree starts from. A remote's branch is fetched first (that one branch, at most
 * `FETCH_MS`); a remote that cannot be fetched from leaves the last fetched copy, and says so. A named base
 * that exists nowhere is an error: starting somewhere else unasked would be worse.
 */
export function resolveBase(cwd: string, setting = "default"): Base {
  const warnings: string[] = [];
  const commit = (ref: string) => ask(cwd, ["rev-parse", "--verify", "--quiet", `${ref}^{commit}`]);
  const head = (): Base => ({ commit: git(cwd, ["rev-parse", "--verify", "HEAD"]), label: "HEAD", warnings });
  if (setting === "head") return head();
  if (setting !== "default" && !validBase(setting)) throw new Error(`"${setting}" is not a branch name new worktrees can start from.`);
  const remotes = (ask(cwd, ["remote"]) ?? "").split("\n").filter(Boolean);
  const remote = remotes.includes("origin") ? "origin" : remotes.length === 1 ? remotes[0] : null;
  const silent = new Set<string>();
  /** A remote's copy of a branch: fetched now, or the last one fetched when the remote does not answer. */
  const remoteBranch = (from: string, branch: string): Base | null => {
    if (!silent.has(from)) {
      const fetched = fetchBranch(cwd, from, branch);
      if (fetched === "missing") return null;
      if (fetched === "failed") silent.add(from);
    }
    const at = commit(`refs/remotes/${from}/${branch}`);
    if (!at) return null;
    if (silent.has(from)) warnings.push(`Could not fetch from ${from}; the worktree starts at the last fetched ${from}/${branch}.`);
    const ahead = Number(ask(cwd, ["rev-list", "--count", `${at}..refs/heads/${branch}`]) ?? 0);
    if (ahead > 0)
      warnings.push(
        `Local ${branch} has ${ahead} commit${ahead === 1 ? "" : "s"} that ${from}/${branch} does not; the worktree starts without ${ahead === 1 ? "it" : "them"}.`,
      );
    return { commit: at, label: `${from}/${branch}`, warnings };
  };
  const local = (branch: string): Base | null => {
    const at = commit(`refs/heads/${branch}`);
    if (at && silent.size) warnings.push(`Could not fetch from ${[...silent].join(", ")}; the worktree starts at local ${branch}.`);
    return at ? { commit: at, label: branch, warnings } : null;
  };
  if (setting !== "default") {
    const slash = setting.indexOf("/"),
      first = slash > 0 ? setting.slice(0, slash) : "";
    let found: Base | null;
    if (setting.startsWith("refs/")) {
      const at = commit(setting);
      found = at ? { commit: at, label: setting, warnings } : null;
    } else if (remotes.includes(first)) found = remoteBranch(first, setting.slice(slash + 1));
    else {
      // A tag or a commit is what it is here: no remote is asked for a branch of that name.
      const fixed =
        commit(`refs/tags/${setting}`) ?? (/^[0-9a-f]{7,40}$/.test(setting) && !commit(`refs/heads/${setting}`) ? commit(setting) : null);
      found = fixed ? { commit: fixed, label: setting, warnings } : (remote && remoteBranch(remote, setting)) || local(setting);
      const at = found ? null : commit(setting);
      if (at) found = { commit: at, label: setting, warnings };
    }
    if (!found)
      throw new Error(
        `New worktrees of this project start from "${setting}", which was not found. Choose another base in Workshop → Projects, or pass --base.`,
      );
    return found;
  }
  if (remote) {
    // What the clone recorded as the remote's default; where that is unknown or gone, the remote is asked,
    // and its answer recorded as `git remote set-head` would. A remote that cannot be asked: main, then master.
    const recorded = ask(cwd, ["symbolic-ref", "--quiet", "--short", `refs/remotes/${remote}/HEAD`]);
    const known = recorded?.startsWith(`${remote}/`) ? recorded.slice(remote.length + 1) : null;
    let found = known ? remoteBranch(remote, known) : null;
    if (found) return found;
    const asked = silent.has(remote) ? null : remoteDefault(cwd, remote);
    if (asked && asked !== known && (found = remoteBranch(remote, asked))) {
      ask(cwd, ["symbolic-ref", `refs/remotes/${remote}/HEAD`, `refs/remotes/${remote}/${asked}`]);
      return found;
    }
    if (!asked) for (const branch of ["main", "master"]) if (branch !== known && (found = remoteBranch(remote, branch))) return found;
  }
  const configured = ask(cwd, ["config", "--get", "init.defaultBranch"]);
  for (const branch of new Set([...(configured && validBase(configured) ? [configured] : []), "main", "master"])) {
    const found = local(branch);
    if (found) return found;
  }
  warnings.push(
    "No main or master branch was found; the worktree starts at the current checkout. Choose a base branch in Workshop → Projects.",
  );
  return head();
}

/**
 * A checkout whose repository is flagged bare (core.bare) reports no work tree;
 * the folder holding its .git stands in. A bare repository without a checkout
 * has none. Linked worktrees of such a repository report a work tree as usual.
 */
export function bareCheckoutRoot(common: string): string | null {
  return basename(common) === ".git" ? dirname(common) : null;
}

/** Keep worktrees outside the checkout; never delete them on release or launch failure. */
export function prepareWorkspace(cwd: string, character: string, id: string, isolated = true, name?: string, base?: string) {
  if (name !== undefined) {
    if (!isolated) throw new Error("--worktree-name cannot be combined with --no-worktree.");
    if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(name))
      throw new Error("Worktree names must be 1–63 lowercase letters, digits or hyphens, starting with a letter or digit.");
  }
  if (base !== undefined && !isolated) throw new Error("--base cannot be combined with --no-worktree.");
  const probe = spawnSync("git", ["-C", cwd, "rev-parse", "--is-inside-work-tree", "--is-bare-repository"], { encoding: "utf8" });
  if (probe.error) throw new Error(`Cannot inspect workspace: ${probe.error.message}`);
  const [insideTree, bare] = probe.status === 0 ? probe.stdout.trim().split("\n") : [];
  const common =
    insideTree === "true" || bare === "true" ? realpathSync(git(cwd, ["rev-parse", "--path-format=absolute", "--git-common-dir"])) : "";
  const flaggedRoot = insideTree !== "true" && bare === "true" ? bareCheckoutRoot(common) : null;
  if (insideTree !== "true" && !flaggedRoot) {
    if (name !== undefined) throw new Error("--worktree-name requires a Git repository.");
    if (base !== undefined) throw new Error("--base requires a Git repository.");
    return { cwd, warnings: [] as string[] };
  }
  const source = realpathSync(cwd);
  const root = flaggedRoot ?? realpathSync(git(cwd, ["rev-parse", "--show-toplevel"]));
  const project = dirname(common);
  if (!isolated)
    return {
      cwd,
      project,
      worktree: root,
      branch: git(cwd, ["branch", "--show-current"]) || git(cwd, ["rev-parse", "--short", "HEAD"]),
      warnings: [] as string[],
    };
  try {
    git(cwd, ["rev-parse", "--verify", "HEAD"]);
  } catch {
    throw new Error("Create an initial commit before launching an isolated companion, or use --no-worktree.");
  }
  const parent = companionsDir(project);
  const workspaceName = name ?? `${character}-${id}`;
  const worktree = join(parent, workspaceName);
  const branch = `companion/${workspaceName}`;
  if (existsSync(worktree) || spawnSync("git", ["-C", cwd, "show-ref", "--verify", "--quiet", `refs/heads/${branch}`]).status === 0) {
    throw new Error(`Worktree name "${workspaceName}" is already in use. Choose another name; existing work is kept.`);
  }
  const from = resolveBase(cwd, base ?? baseSetting(project));
  const warnings = [...from.warnings];
  // Launched from inside a worktree (a waifu handing on its work): what it has committed there may not be in the base.
  if (!flaggedRoot && root !== project && from.label !== "HEAD") {
    const ahead = Number(ask(cwd, ["rev-list", "--count", `${from.commit}..HEAD`]) ?? 0);
    if (ahead > 0)
      warnings.push(
        `This worktree has ${ahead} commit${ahead === 1 ? "" : "s"} that ${from.label} does not; the new worktree starts without ${ahead === 1 ? "it" : "them"}. Pass --base head to start from here.`,
      );
  }
  if (!flaggedRoot && git(cwd, ["status", "--porcelain"]))
    warnings.unshift(`Uncommitted changes stay in the source checkout; the companion worktree starts at ${from.label}.`);
  mkdirSync(parent, { recursive: true });
  // A commit, not a branch name, and no upstream: `git pull` in the worktree must not pull the base into it.
  git(cwd, ["worktree", "add", "--no-track", "-b", branch, worktree, from.commit]);
  const target = join(worktree, relative(root, source));
  if (!existsSync(target)) warnings.push(`The source subfolder is not in ${from.label}; starting at the worktree root.`);
  return { cwd: existsSync(target) ? target : worktree, project, worktree, branch, base: from.label, warnings };
}
