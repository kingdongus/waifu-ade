// Display-only discovery. Launch, rename and removal always use fresh checks.
import { spawnSync } from "node:child_process";
import { realpathSync } from "node:fs";
import { dirname } from "node:path";
import { fileStamp, type ObserverCache } from "./observer-cache.ts";

export interface WorkspaceDisplay { cwd: string; project?: string; worktree?: string; branch?: string }
export function workspaceDisplay(cwd: string, cache: ObserverCache, now = Date.now()): WorkspaceDisplay {
  const path = realpathSync(cwd), stamp = `${fileStamp(path)}:${Math.floor(now / 30000)}`;
  return cache.get(`workspace:${path}`, stamp, () => {
    const r = spawnSync("git", ["-C",path,"rev-parse","--is-inside-work-tree","--show-toplevel","--path-format=absolute","--git-common-dir","--abbrev-ref","HEAD"], { encoding: "utf8", timeout: 2000 });
    if (r.error) throw new Error("Workspace inspection failed.");
    const [inside,root,common,ref] = r.stdout?.trim().split("\n") ?? [];
    if (inside !== "true") return { cwd };
    if (!root || !common || !ref) throw new Error("Workspace is not ready for display.");
    let branch = ref;
    // An unborn branch has a symbolic HEAD but no commit for rev-parse to resolve.
    if (r.status !== 0) {
      const symbolic = spawnSync("git", ["-C",path,"symbolic-ref","--short","HEAD"], { encoding: "utf8", timeout: 2000 });
      if (symbolic.error || symbolic.status !== 0 || !symbolic.stdout.trim()) throw new Error("Workspace branch is unavailable.");
      branch = symbolic.stdout.trim();
    }
    if (branch === "HEAD") {
      const detached = spawnSync("git", ["-C",path,"rev-parse","--short","HEAD"], { encoding: "utf8", timeout: 2000 });
      if (detached.error || detached.status !== 0) throw new Error("Workspace HEAD is unavailable.");
      branch = detached.stdout.trim();
    }
    return { cwd, project: dirname(realpathSync(common)), worktree: realpathSync(root), branch };
  });
}
