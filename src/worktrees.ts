import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, realpathSync } from "node:fs";
import { basename, dirname, join, relative, resolve } from "node:path";
import { home } from "./paths.ts";

/** The same folder, through symlinks and `~`. */
export function samePath(a: string | undefined, b: string): boolean {
  if (!a) return false;
  const norm = (p: string) => { const x = p.startsWith("~") ? join(home(), p.slice(1)) : p; try { return realpathSync(x); } catch { return resolve(x); } };
  return norm(a) === norm(b);
}

function git(cwd: string, args: string[]): string {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
  if (r.error || r.status !== 0) throw new Error(r.error?.message || r.stderr.trim() || `git ${args[0]} failed`);
  return r.stdout.trim();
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
export function prepareWorkspace(cwd: string, character: string, id: string, isolated = true, name?: string) {
  if (name !== undefined) {
    if (!isolated) throw new Error("--worktree-name cannot be combined with --no-worktree.");
    if (!/^[a-z0-9][a-z0-9-]{0,62}$/.test(name)) throw new Error("Worktree names must be 1–63 lowercase letters, digits or hyphens, starting with a letter or digit.");
  }
  const probe = spawnSync("git", ["-C", cwd, "rev-parse", "--is-inside-work-tree", "--is-bare-repository"], { encoding: "utf8" });
  if (probe.error) throw new Error(`Cannot inspect workspace: ${probe.error.message}`);
  const [insideTree, bare] = probe.status === 0 ? probe.stdout.trim().split("\n") : [];
  const common = insideTree === "true" || bare === "true" ? realpathSync(git(cwd, ["rev-parse", "--path-format=absolute", "--git-common-dir"])) : "";
  const flaggedRoot = insideTree !== "true" && bare === "true" ? bareCheckoutRoot(common) : null;
  if (insideTree !== "true" && !flaggedRoot) {
    if (name !== undefined) throw new Error("--worktree-name requires a Git repository.");
    return { cwd, warnings: [] as string[] };
  }
  const source = realpathSync(cwd);
  const root = flaggedRoot ?? realpathSync(git(cwd, ["rev-parse", "--show-toplevel"]));
  const project = dirname(common);
  if (!isolated) return { cwd, project, worktree: root, branch: git(cwd, ["branch", "--show-current"]) || git(cwd, ["rev-parse", "--short", "HEAD"]), warnings: [] as string[] };
  let head: string;
  try { head = git(cwd, ["rev-parse", "--verify", "HEAD"]); }
  catch { throw new Error("Create an initial commit before launching an isolated companion, or use --no-worktree."); }
  const parent = join(dirname(project), `.${basename(project)}-companions`);
  const workspaceName = name ?? `${character}-${id}`;
  const worktree = join(parent, workspaceName);
  const branch = `companion/${workspaceName}`;
  if (existsSync(worktree) || spawnSync("git", ["-C", cwd, "show-ref", "--verify", "--quiet", `refs/heads/${branch}`]).status === 0) {
    throw new Error(`Worktree name "${workspaceName}" is already in use. Choose another name; existing work is kept.`);
  }
  const warnings = !flaggedRoot && git(cwd, ["status", "--porcelain"]) ? ["Uncommitted changes stay in the source checkout; the companion worktree starts at HEAD."] : [];
  mkdirSync(parent, { recursive: true });
  git(cwd, ["worktree", "add", "-b", branch, worktree, head]);
  const target = join(worktree, relative(root, source));
  if (!existsSync(target)) warnings.push("The source subfolder is not in HEAD; starting at the worktree root.");
  return { cwd: existsSync(target) ? target : worktree, project, worktree, branch, warnings };
}
