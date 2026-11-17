/** Explicit character dispatch. Durable intent plus authoritative destination/conflict checks. */
import { DatabaseSync } from "node:sqlite";
import { mkdirSync, realpathSync } from "node:fs";
import { join, basename } from "node:path";
import { randomBytes } from "node:crypto";
import { spawnSync } from "node:child_process";
import { Herdr, type HcTerminal } from "./herdr.ts";
import { spawn, workspaceRows } from "./commands.ts";
import { LABEL, waifuHome } from "./paths.ts";
import { findCharacter } from "./roster/characters.ts";
import { prepareWorkspace } from "./worktrees.ts";

export interface Destination {
  project: string;
  projectName: string;
  workspace: string;
  branch: string;
}
export interface DispatchRequest {
  request: string;
  character: string;
  project: string;
  workspace: string;
  branch: string;
  another: boolean;
}
export interface DispatchDeps {
  terminals(): HcTerminal[];
  destinations(): Destination[];
  launch(request: DispatchRequest, spawnId: string): { terminal: string; branch?: string; warnings?: string[] };
}
export function destinations(h = new Herdr()): Destination[] {
  const out = new Map<string, Destination>();
  for (const row of workspaceRows(h)) {
    const paths = new Set([row.worktree]);
    const git = spawnSync("git", ["-C", row.worktree, "worktree", "list", "--porcelain"], { encoding: "utf8", timeout: 3000 });
    if (git.status === 0) for (const line of git.stdout.split("\n")) if (line.startsWith("worktree ")) paths.add(line.slice(9));
    for (const path of paths) {
      try {
        const w = prepareWorkspace(realpathSync(path), "", "", false);
        const project = w.project ?? w.cwd,
          workspace = w.worktree ?? w.cwd;
        out.set(workspace, { project, projectName: basename(project), workspace, branch: w.branch || "Folder workspace" });
      } catch {
        /* vanished/unavailable checkouts are not offered */
      }
    }
  }
  return [...out.values()].sort((a, b) => a.project.localeCompare(b.project) || a.workspace.localeCompare(b.workspace));
}
function defaults(): DispatchDeps {
  const h = new Herdr();
  return {
    terminals: () => h.terminals(),
    destinations: () => destinations(h),
    launch: (r, plannedSpawn) => {
      let started = false;
      try {
        return spawn(
          {
            agent: "random",
            character: r.character,
            cwd: r.workspace,
            worktree: false,
            plannedSpawn,
            parent: null,
            beforeStart: () => {
              started = true;
            },
          },
          h,
        );
      } catch (error) {
        if (!started) Object.assign(error as Error, { notStarted: true });
        throw error;
      }
    },
  };
}
export function dispatch(request: DispatchRequest, deps = defaults(), home = waifuHome()): unknown {
  if (
    !request ||
    !/^[a-zA-Z0-9-]{8,100}$/.test(request.request) ||
    !findCharacter(request.character) ||
    typeof request.another !== "boolean" ||
    typeof request.branch !== "string" ||
    !request.project?.startsWith("/") ||
    !request.workspace?.startsWith("/")
  )
    throw Error("Invalid dispatch request.");
  mkdirSync(home, { recursive: true });
  const db = new DatabaseSync(join(home, "waifudex-dispatch.sqlite3"));
  db.exec(
    "PRAGMA busy_timeout=3000; CREATE TABLE IF NOT EXISTS requests (id TEXT PRIMARY KEY, intent TEXT NOT NULL, destination TEXT NOT NULL, spawn TEXT NOT NULL, result TEXT);",
  );
  const intent = JSON.stringify([request.character, request.project, request.workspace, request.branch, request.another]);
  const destination = JSON.stringify([request.character, request.project, request.workspace]);
  try {
    db.exec("BEGIN IMMEDIATE");
    let prior = db.prepare("SELECT * FROM requests WHERE id=?").get(request.request) as
      { intent: string; spawn: string; result: string | null } | undefined;
    if (prior && prior.intent !== intent) throw Error("This request identity belongs to a different destination.");
    if (prior?.result) {
      const result = JSON.parse(prior.result);
      if (result.status !== "retryable") {
        db.exec("COMMIT");
        return result;
      }
      db.prepare("DELETE FROM requests WHERE id=?").run(request.request);
      prior = undefined;
    }
    const terminals = deps.terminals();
    if (prior) {
      const found = terminals.find((t) => t.labels[LABEL.spawn] === prior.spawn && t.labels[LABEL.character] === request.character);
      if (found) {
        const result = {
          status: "created",
          terminal: found.address,
          project: request.project,
          workspace: request.workspace,
          branch: request.branch,
        };
        db.prepare("UPDATE requests SET result=? WHERE id=?").run(JSON.stringify(result), request.request);
        db.exec("COMMIT");
        return result;
      }
      db.exec("COMMIT");
      return {
        status: "uncertain",
        error: "The previous launch has not been confirmed. Retry checks that same request; it will not create another session.",
      };
    }
    if (
      !deps.destinations().some((d) => d.project === request.project && d.workspace === request.workspace && d.branch === request.branch)
    ) {
      db.exec("COMMIT");
      return { status: "stale", error: "This project or branch changed. Refresh destinations and choose again." };
    }
    const matches = terminals.filter(
      (t) =>
        t.state === "live" &&
        t.labels[LABEL.character] === request.character &&
        t.labels[LABEL.project] === request.project &&
        t.labels[LABEL.worktree] === request.workspace,
    );
    if (matches.length && !request.another) {
      db.exec("COMMIT");
      return {
        status: "conflict",
        sessions: matches.map((t) => ({ terminal: t.address, spawn: t.labels[LABEL.spawn] })),
        error: "This character is already here. Jump to that session or explicitly start another.",
      };
    }
    if (db.prepare("SELECT id FROM requests WHERE destination=? AND result IS NULL").get(destination)) {
      db.exec("COMMIT");
      return { status: "uncertain", error: "Another launch at this destination is unresolved. Refresh sessions before trying again." };
    }
    const spawnId = randomBytes(4).toString("hex");
    // Commit before side effects: a killed helper or uncertain core reply cannot be replayed as a new launch.
    db.prepare("INSERT INTO requests VALUES(?,?,?,?,NULL)").run(request.request, intent, destination, spawnId);
    db.exec("COMMIT");
    try {
      const launched = deps.launch(request, spawnId);
      if (!launched.terminal) throw Error("The service returned no session identity.");
      const result = {
        status: "created",
        terminal: launched.terminal,
        project: request.project,
        workspace: request.workspace,
        branch: launched.branch || request.branch,
        warnings: launched.warnings ?? [],
      };
      db.prepare("UPDATE requests SET result=? WHERE id=?").run(JSON.stringify(result), request.request);
      return result;
    } catch (e) {
      if ((e as Error & { notStarted?: boolean }).notStarted) {
        const result = { status: "retryable", error: `Session was not started: ${(e as Error).message}` };
        db.prepare("UPDATE requests SET result=? WHERE id=?").run(JSON.stringify(result), request.request);
        return result;
      }
      return { status: "uncertain", error: `Launch not confirmed: ${(e as Error).message}. Retry reconciles the same request.` };
    }
  } finally {
    try {
      db.exec("ROLLBACK");
    } catch {}
    db.close();
  }
}
export function waifudexDispatchCLI(args: string[]): unknown {
  if (args[0] === "destinations") return { destinations: destinations() };
  if (args[0] === "create" && args.length === 2) return dispatch(JSON.parse(args[1]));
  throw Error("usage: waifu waifudex-dispatch destinations | create JSON");
}
