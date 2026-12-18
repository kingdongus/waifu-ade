import { DatabaseSync } from "node:sqlite";
import { chmodSync, existsSync, mkdirSync, readFileSync, renameSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { randomBytes } from "node:crypto";
import { waifuHome, LABEL, REPO, stateDir } from "./paths.ts";
import { Herdr } from "./herdr.ts";
import { spawn as spawnCompanion } from "./commands.ts";
import { readSpawn } from "./store.ts";
import { createRoutine, readRoutines } from "./routine-config.ts";

export interface RoutineRun {
  id: string;
  routine: { id: string; name: string; text: string; project: string; character: string; spawn_new: boolean };
  scheduled: number;
  updated: number;
  status: string;
  terminal: string;
  spawn: string;
  note: string;
}

const active = ["dispatching", "launching", "queued", "delivering", "delivery_unknown", "delivered", "running"];

function open() {
  mkdirSync(waifuHome(), { recursive: true, mode: 0o700 });
  const file = join(waifuHome(), "routine-history.sqlite3");
  const db = new DatabaseSync(file);
  chmodSync(file, 0o600);
  db.exec(
    "PRAGMA busy_timeout=5000; CREATE TABLE IF NOT EXISTS runs(id TEXT PRIMARY KEY, routine TEXT NOT NULL, scheduled INTEGER NOT NULL, payload TEXT NOT NULL, UNIQUE(routine,scheduled));",
  );
  return db;
}

function get(db: DatabaseSync, id: string): RoutineRun {
  const row = db.prepare("SELECT payload FROM runs WHERE id=?").get(id) as { payload: string } | undefined;
  if (!row) throw Error("Routine run not found.");
  return JSON.parse(row.payload);
}

function put(db: DatabaseSync, run: RoutineRun) {
  run.updated = Date.now();
  db.prepare("UPDATE runs SET payload=? WHERE id=?").run(JSON.stringify(run), run.id);
}

export function routineHistory(id?: string, before = Number.MAX_SAFE_INTEGER): RoutineRun[] {
  const db = open();
  try {
    const rows = db
      .prepare("SELECT payload FROM runs WHERE (? IS NULL OR routine=?) AND scheduled<? ORDER BY scheduled DESC,id LIMIT 100")
      .all(id ?? null, id ?? null, before) as { payload: string }[];
    return rows.map((row) => JSON.parse(row.payload));
  } finally {
    db.close();
  }
}

export function assignedRoutines(terminal: string, spawn: string): RoutineRun[] {
  if (!existsSync(join(waifuHome(), "routine-history.sqlite3"))) return [];
  const db = open();
  try {
    const rows = db
      .prepare("SELECT payload FROM runs WHERE json_extract(payload,'$.terminal')=? AND json_extract(payload,'$.spawn')=?")
      .all(terminal, spawn) as { payload: string }[];
    return rows.map((row) => JSON.parse(row.payload) as RoutineRun).filter((run) => active.includes(run.status));
  } finally {
    db.close();
  }
}

export function rebindRoutineRuns(terminal: string, spawn: string, replacement: string, nextSpawn: string): void {
  if (!existsSync(join(waifuHome(), "routine-history.sqlite3"))) return;
  const db = open();
  try {
    db.exec("BEGIN IMMEDIATE");
    const rows = db
      .prepare("SELECT payload FROM runs WHERE json_extract(payload,'$.terminal')=? AND json_extract(payload,'$.spawn')=?")
      .all(terminal, spawn) as { payload: string }[];
    for (const row of rows) {
      const run: RoutineRun = JSON.parse(row.payload);
      if (!active.includes(run.status)) continue;
      run.terminal = replacement;
      run.spawn = nextSpawn;
      run.note = `${run.note}\nAssignment followed the user's Inn restart from ${terminal}.`.trim();
      put(db, run);
    }
    db.exec("COMMIT");
  } finally {
    db.close();
  }
}

/**
 * Existing-waifu schedules follow a Rest to the replacement session, whoever rests it (the Inn, the Hub's
 * picked waifus, the CLI, resuming after a restart). Written under the lock the app takes for routines.
 * Returns how many schedules moved.
 */
export function retargetRoutines(terminal: string, spawn: string, replacement: string, nextSpawn: string): number {
  const file = join(waifuHome(), "routines.json");
  if (!existsSync(file)) return 0;
  const lock = join(waifuHome(), "routine-settings.sqlite3");
  const db = new DatabaseSync(lock);
  try {
    chmodSync(lock, 0o600);
    db.exec("PRAGMA busy_timeout=5000; BEGIN IMMEDIATE");
    try {
      const settings = readRoutines();
      let moved = 0;
      for (const r of settings.routines) {
        if (r.spawn_new || r.terminal !== terminal || r.spawn !== spawn) continue;
        r.terminal = replacement;
        r.spawn = nextSpawn;
        moved++;
      }
      if (moved) {
        writeFileSync(`${file}.tmp`, JSON.stringify(settings, null, 2), { mode: 0o600 });
        renameSync(`${file}.tmp`, file);
      }
      db.exec("COMMIT");
      return moved;
    } catch (e) {
      db.exec("ROLLBACK");
      throw e;
    }
  } finally {
    db.close();
  }
}

export function holdRoutineRuns(terminal: string, spawn: string): void {
  if (!existsSync(join(waifuHome(), "routine-history.sqlite3"))) return;
  const db = open();
  try {
    db.prepare(
      "UPDATE runs SET payload=json_set(payload,'$.updated',?) WHERE json_extract(payload,'$.terminal')=? AND json_extract(payload,'$.spawn')=? AND json_extract(payload,'$.status') IN ('dispatching','launching','queued','delivering','delivery_unknown','delivered','running')",
    ).run(Date.now(), terminal, spawn);
  } finally {
    db.close();
  }
}

export function reportRoutine(id: string, action: string, note: string, h = new Herdr()): RoutineRun {
  if (!["start", "complete", "fail"].includes(action)) throw Error("Choose start, complete, or fail.");
  if (action !== "start" && (!note.trim() || note.length > 20000)) throw Error("Supply a result note of 1–20,000 characters.");
  const terminal = process.env.HC_TERMINAL_ID || "";
  if (!terminal || terminal.includes("/")) throw Error("Report from the assigned local waifu session.");
  const record = readSpawn(terminal);
  const live = h.terminal(terminal);
  const db = open();
  try {
    db.exec("BEGIN IMMEDIATE");
    const run = get(db, id);
    if (
      !record ||
      live.state !== "live" ||
      live.labels[LABEL.spawn] !== record.spawn ||
      run.spawn !== record.spawn ||
      (run.terminal && run.terminal !== terminal)
    )
      throw Error("Only this run's assigned session can report its result.");
    const status = action === "start" ? "running" : action === "complete" ? "completed" : "failed";
    if (run.status === status) {
      db.exec("COMMIT");
      return run;
    }
    if (!active.includes(run.status)) throw Error("This run has already ended.");
    run.terminal = terminal;
    run.status = status;
    run.note = note.trim();
    put(db, run);
    db.exec("COMMIT");
    return run;
  } finally {
    db.close();
  }
}

export function launchRoutine(id: string, h = new Herdr(), launch = spawnCompanion): RoutineRun {
  if (process.env.HC_TERMINAL_ID) throw Error("Only the user or app can launch scheduled runs.");
  const db = open();
  let run: RoutineRun;
  try {
    db.exec("BEGIN IMMEDIATE");
    run = get(db, id);
    if (run.status !== "dispatching") {
      db.exec("COMMIT");
      return run;
    }
    if (!run.routine.spawn_new) throw Error("This routine targets an existing waifu.");
    const settings = JSON.parse(readFileSync(join(waifuHome(), "routines.json"), "utf8"));
    const current = settings.routines?.find((routine: RoutineRun["routine"]) => routine.id === run.routine.id);
    const overlap = (
      db.prepare("SELECT payload FROM runs WHERE routine=? AND id<>?").all(run.routine.id, id) as { payload: string }[]
    ).some((row) => active.includes(JSON.parse(row.payload).status));
    const changed =
      current &&
      ["project", "character", "text", "spawn_new"].some((field) => current[field] !== run.routine[field as keyof RoutineRun["routine"]]);
    if (!current?.enabled || current.paused_until > Date.now() || overlap || changed) {
      run.status = "skipped";
      run.note = overlap
        ? "A previous run is still active; no overlapping waifu was spawned."
        : "Routine changed, removed, disabled, or paused before launch.";
      put(db, run);
      db.exec("COMMIT");
      return run;
    }
    run.status = "launching";
    run.spawn = randomBytes(8).toString("hex");
    put(db, run);
    db.exec("COMMIT");
    try {
      const ready = join(stateDir(), "settings", `routine-${run.spawn}.ready`);
      const result = launch(
        {
          agent: "random",
          character: run.routine.character || undefined,
          cwd: run.routine.project,
          worktree: true,
          plannedSpawn: run.spawn,
          parent: null,
          gate: {
            argv: ["/bin/sh", join(REPO, "bin/companion-rest-gate"), ready],
            beforeLaunch: () => {},
            receipt: () => undefined,
            ready: (terminal) => {
              db.exec("BEGIN IMMEDIATE");
              const bound = get(db, id);
              bound.terminal = terminal;
              bound.status = "queued";
              put(db, bound);
              db.exec("COMMIT");
              writeFileSync(ready, "ready", { mode: 0o600 });
            },
          },
          initialTask: `${run.routine.text}\n\nRoutine run: ${run.id}. Read previous results with \`waifu routine history ${run.routine.id}\`. Run \`waifu routine start ${run.id}\` before working. Report the outcome with \`waifu routine complete ${run.id} --note-file FILE\` or \`waifu routine fail ${run.id} --note-file FILE\`. Include verification and remaining work.`,
        },
        h,
      );
      db.exec("BEGIN IMMEDIATE");
      run = get(db, id);
      run.terminal = result.terminal;
      if (run.status === "launching") run.status = "queued";
      put(db, run);
      db.exec("COMMIT");
    } catch (error) {
      db.exec("BEGIN IMMEDIATE");
      run = get(db, id);
      if (["launching", "queued"].includes(run.status)) {
        run.status = "delivery_unknown";
        run.note = `Launch did not return successfully; inspect the terminal before starting more work. ${String(error)}`;
        put(db, run);
      }
      db.exec("COMMIT");
    }
    return run;
  } finally {
    db.close();
  }
}

export function reconcileRoutines(h = new Herdr()): number {
  if (process.env.HC_TERMINAL_ID) throw Error("Only the app or user can reconcile routine delivery.");
  const live = h.terminals();
  const db = open();
  let changed = 0;
  try {
    db.exec("BEGIN IMMEDIATE");
    const rows = db
      .prepare(
        "SELECT payload FROM runs WHERE json_extract(payload,'$.status') IN ('dispatching','launching','queued','delivering','delivery_unknown','delivered','running')",
      )
      .all() as { payload: string }[];
    for (const row of rows) {
      const run: RoutineRun = JSON.parse(row.payload);
      if (Date.now() - run.updated < 180000) continue;
      const member = live.find(
        (terminal) => terminal.labels[LABEL.spawn] === run.spawn && (!run.terminal || run.terminal === terminal.address),
      );
      if (member && ["queued", "delivered", "delivery_unknown", "running"].includes(run.status)) continue;
      run.status = member ? "delivery_unknown" : "interrupted";
      run.note = member
        ? "Dispatch was interrupted. Inspect the assigned session; delivery is uncertain and will not be replayed automatically."
        : "The assigned session is no longer available, or dispatch stopped before binding it. No result was reported.";
      if (member) run.terminal = member.address;
      put(db, run);
      changed++;
    }
    db.exec("COMMIT");
    return changed;
  } finally {
    db.close();
  }
}

export function routineCLI(args: string[]): unknown {
  const [action, id, ...options] = args;
  if (!action || action === "help")
    return {
      usage:
        "waifu routine create JSON | create --file FILE | list | history [ROUTINE] [--before TIMESTAMP] | get RUN | start RUN | complete RUN --note-file FILE | fail RUN --note-file FILE",
      create: {
        example: {
          name: "Check Slack",
          text: "Check the Slack channels requested by the user using your available Slack integration; summarize new actionable messages. If access is unavailable, report failure; do not claim to have checked.",
          cron: "*/15 * * * *",
          target: "self",
          key: "slack-check",
        },
        fields:
          "Required: name, text, and either cron or at (HH:MM). Optional days: [Mon,Tue,Wed,Thu,Fri] (default weekdays; only with at). target: self (default), exact local terminal ID, or new. For new, project defaults to the caller's project; character is an ID/alias or random. Optional key makes retries idempotent within the project; changed input with the same key is rejected.",
      },
      note: "Create only when the user requests recurring work. Check list first to avoid duplicates. Creation schedules work, not an immediate launch. ADE must remain open. Schedules use the Mac's local timezone. Slack or other integrations must already be available to the target harness; creation does not grant access. History is durable, newest first (100 rows); use --before for older runs. Only the assigned session can report an outcome. Edit, pause, or remove schedules in the app.",
    };
  if (action === "create") {
    const raw = id === "--file" && options.length === 1 ? readFileSync(options[0], "utf8") : options.length === 0 ? id : undefined;
    if (!raw) throw Error("Use waifu routine create JSON or waifu routine create --file FILE.");
    return createRoutine(JSON.parse(raw));
  }
  if (action === "list") return readRoutines();
  if (action === "reconcile") return { changed: reconcileRoutines() };
  if (action === "history") {
    const index = args.indexOf("--before");
    const before = index < 0 ? Number.MAX_SAFE_INTEGER : Number(args[index + 1]);
    if (!Number.isSafeInteger(before) || before < 0) throw Error("--before needs a scheduled timestamp.");
    return routineHistory(id?.startsWith("--") ? undefined : id, before);
  }
  if (!id) throw Error("A run ID is required.");
  if (action === "launch") return launchRoutine(id);
  if (action === "get") {
    const db = open();
    try {
      return get(db, id);
    } finally {
      db.close();
    }
  }
  const noteIndex = options.indexOf("--note-file");
  const note = noteIndex >= 0 ? readFileSync(options[noteIndex + 1], "utf8") : options.join(" ");
  return reportRoutine(id, action, note);
}
