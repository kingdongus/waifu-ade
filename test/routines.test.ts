import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";
import { routineHistory, reportRoutine, launchRoutine, reconcileRoutines, rebindRoutineRuns, type RoutineRun } from "../src/routines.ts";
import { writeSpawn, ensureStateDirs } from "../src/store.ts";
import { Herdr } from "../src/herdr.ts";
import { type spawn } from "../src/commands.ts";
import { restoreEnv } from "./env.ts";

function fixture(
  runTest: (context: { home: string; insert: (run: RoutineRun) => void; run: RoutineRun; herdr: Herdr; live: any[] }) => void,
) {
  const root = mkdtempSync(join(tmpdir(), "waifu-routines-"));
  const environment = { ...process.env };
  process.env.WAIFU_HOME = join(root, "home");
  process.env.COMPANION_STATE_DIR = join(root, "state");
  delete process.env.HC_TERMINAL_ID;
  mkdirSync(process.env.WAIFU_HOME);
  ensureStateDirs();
  const run: RoutineRun = {
    id: "routine-100",
    routine: { id: "routine", name: "CI", text: "Check CI", project: root, character: "mina", spawn_new: true },
    scheduled: 100,
    updated: Date.now(),
    status: "dispatching",
    terminal: "",
    spawn: "",
    note: "",
  };
  routineHistory();
  const insert = (record: RoutineRun) => {
    const db = new DatabaseSync(join(process.env.WAIFU_HOME!, "routine-history.sqlite3"));
    db.prepare("INSERT OR REPLACE INTO runs VALUES (?,?,?,?)").run(record.id, record.routine.id, record.scheduled, JSON.stringify(record));
    db.close();
  };
  insert(run);
  writeFileSync(join(process.env.WAIFU_HOME, "routines.json"), JSON.stringify({ routines: [{ ...run.routine, enabled: true }] }));
  const live: any[] = [];
  const herdr = { terminals: () => live, terminal: (id: string) => live.find((member) => member.address === id) } as unknown as Herdr;
  try {
    runTest({ home: process.env.WAIFU_HOME, insert, run, herdr, live });
  } finally {
    restoreEnv(environment);
    rmSync(root, { recursive: true, force: true });
  }
}

test("new runs launch once, bind before releasing the harness, and keep explicit outcomes", () =>
  fixture(({ run, herdr, live }) => {
    let launches = 0;
    const launch = ((options: Parameters<typeof spawn>[0]) => {
      launches++;
      assert.equal(options.worktree, true);
      assert.equal(options.cwd, run.routine.project);
      assert.match(options.initialTask!, /waifu routine complete routine-100/);
      writeSpawn({
        terminal: "t1",
        spawn: options.plannedSpawn!,
        character: "mina",
        agent: "claude",
        cwd: run.routine.project,
        ts: Date.now(),
      });
      live.push({ address: "t1", state: "live", labels: { "companion.spawn": options.plannedSpawn } });
      options.gate!.ready("t1");
      process.env.HC_TERMINAL_ID = "t1";
      reportRoutine(run.id, "start", "", herdr);
      reportRoutine(run.id, "complete", "Checks passed; no changes needed.", herdr);
      delete process.env.HC_TERMINAL_ID;
      return { terminal: "t1" };
    }) as typeof spawn;
    assert.equal(launchRoutine(run.id, herdr, launch).status, "completed");
    assert.equal(launchRoutine(run.id, herdr, launch).status, "completed");
    assert.equal(launches, 1);
    live.length = 0;
    assert.equal(routineHistory()[0].note, "Checks passed; no changes needed.");
  }));

test("overlap is skipped and historical input survives schedule deletion", () =>
  fixture(({ run, insert, home, herdr }) => {
    insert({ ...run, id: "previous", scheduled: 50, status: "running", terminal: "t1", spawn: "old" });
    assert.equal(
      launchRoutine(run.id, herdr, (() => {
        throw Error("must not launch");
      }) as typeof spawn).status,
      "skipped",
    );
    writeFileSync(join(home, "routines.json"), '{"routines":[]}');
    assert.equal(routineHistory("routine")[0].routine.text, "Check CI");
    assert.equal(routineHistory("routine", 100)[0].id, "previous");
  }));

test("only the bound session can report, and ended runs reject a different outcome", () =>
  fixture(({ run, insert, herdr, live }) => {
    insert({ ...run, status: "queued", terminal: "t1", spawn: "assigned" });
    writeSpawn({ terminal: "t1", spawn: "replacement", character: "mina", agent: "claude", cwd: run.routine.project, ts: Date.now() });
    live.push({ address: "t1", state: "live", labels: { "companion.spawn": "replacement" } });
    process.env.HC_TERMINAL_ID = "t1";
    assert.throws(() => reportRoutine(run.id, "complete", "done", herdr), /assigned session/);
    writeSpawn({ terminal: "t1", spawn: "assigned", character: "mina", agent: "claude", cwd: run.routine.project, ts: Date.now() });
    live[0].labels["companion.spawn"] = "assigned";
    assert.equal(reportRoutine(run.id, "fail", "Could not reach CI", herdr).status, "failed");
    assert.throws(() => reportRoutine(run.id, "complete", "done", herdr), /already ended/);
    assert.throws(() => launchRoutine(run.id, herdr), /Only the user/);
  }));

test("crashed dispatches are reconciled without replay and outages leave history untouched", () =>
  fixture(({ run, insert, herdr }) => {
    insert({ ...run, updated: Date.now() - 300000, status: "launching", spawn: "lost" });
    assert.throws(
      () =>
        reconcileRoutines({
          terminals: () => {
            throw Error("offline");
          },
        } as unknown as Herdr),
      /offline/,
    );

    assert.equal(routineHistory()[0].status, "launching");
    assert.equal(reconcileRoutines(herdr), 1);
    assert.equal(routineHistory()[0].status, "interrupted");
    assert.equal(reconcileRoutines(herdr), 0);
  }));

test("an explicit rest transfers active runs but never rewrites completed history", () =>
  fixture(({ run, insert, herdr, live }) => {
    insert({ ...run, status: "running", terminal: "old", spawn: "before" });
    insert({ ...run, id: "completed", scheduled: 50, status: "completed", terminal: "old", spawn: "before", note: "Original result" });
    rebindRoutineRuns("old", "before", "next", "after");
    const history = routineHistory();
    assert.equal(history[0].terminal, "next");
    assert.equal(history[1].terminal, "old");
    assert.equal(history[1].note, "Original result");
    writeSpawn({ terminal: "next", spawn: "after", character: "mina", agent: "codex", cwd: run.routine.project, ts: Date.now() });
    live.push({ address: "next", state: "live", labels: { "companion.spawn": "after" } });
    process.env.HC_TERMINAL_ID = "next";
    assert.equal(reportRoutine(run.id, "complete", "Finished after rest", herdr).status, "completed");
  }));

test("an uncertain launch is recorded and never launched twice", () =>
  fixture(({ run, herdr }) => {
    let launches = 0;
    const launch = (() => {
      launches++;
      throw Error("lost response");
    }) as typeof spawn;
    assert.equal(launchRoutine(run.id, herdr, launch).status, "delivery_unknown");
    assert.equal(launchRoutine(run.id, herdr, launch).status, "delivery_unknown");
    assert.equal(launches, 1);
    assert.match(routineHistory()[0].note, /lost response/);
  }));
