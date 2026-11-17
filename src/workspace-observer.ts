// Display-only discovery. Launch, rename and removal always use fresh checks.
import { spawnSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { dirname } from "node:path";
import { bareCheckoutRoot } from "./worktrees.ts";
import { fileStamp, type ObserverCache } from "./observer-cache.ts";

export interface WorkspaceDisplay {
  cwd: string;
  project?: string;
  worktree?: string;
  branch?: string;
}
export function workspaceDisplay(cwd: string, cache: ObserverCache, now = Date.now()): WorkspaceDisplay {
  const path = realpathSync(cwd),
    stamp = `${fileStamp(path)}:${Math.floor(now / 30000)}`;
  return cache.get(`workspace:${path}`, stamp, () => {
    const r = spawnSync(
      "git",
      [
        "-C",
        path,
        "rev-parse",
        "--is-inside-work-tree",
        "--is-bare-repository",
        "--show-toplevel",
        "--path-format=absolute",
        "--git-common-dir",
        "--abbrev-ref",
        "HEAD",
      ],
      { encoding: "utf8", timeout: 2000 },
    );
    if (r.error) throw new Error("Workspace inspection failed.");
    let [inside, bare, root, common, ref] = r.stdout?.trim().split("\n") ?? [];
    let status = r.status;
    if (inside !== "true") {
      // Only a repository without a work tree goes further: a checkout flagged bare (core.bare) still counts (see bareCheckoutRoot).
      if (inside !== "false" || bare !== "true") return { cwd };
      const b = spawnSync("git", ["-C", path, "rev-parse", "--path-format=absolute", "--git-common-dir", "--abbrev-ref", "HEAD"], {
        encoding: "utf8",
        timeout: 2000,
      });
      if (b.error) throw new Error("Workspace inspection failed.");
      const [bareCommon, bareRef] = b.stdout?.trim().split("\n") ?? [];
      const checkout = bareCommon ? bareCheckoutRoot(bareCommon) : null;
      if (!checkout) return { cwd };
      [root, common, ref, status] = [checkout, bareCommon, bareRef, b.status];
    }
    if (!root || !common || !ref) throw new Error("Workspace is not ready for display.");
    let branch = ref;
    // An unborn branch has a symbolic HEAD but no commit for rev-parse to resolve.
    if (status !== 0) {
      const symbolic = spawnSync("git", ["-C", path, "symbolic-ref", "--short", "HEAD"], { encoding: "utf8", timeout: 2000 });
      if (symbolic.error || symbolic.status !== 0 || !symbolic.stdout.trim()) throw new Error("Workspace branch is unavailable.");
      branch = symbolic.stdout.trim();
    }
    if (branch === "HEAD") {
      const detached = spawnSync("git", ["-C", path, "rev-parse", "--short", "HEAD"], { encoding: "utf8", timeout: 2000 });
      if (detached.error || detached.status !== 0) throw new Error("Workspace HEAD is unavailable.");
      branch = detached.stdout.trim();
    }
    return { cwd, project: dirname(realpathSync(common)), worktree: realpathSync(root), branch };
  });
}
