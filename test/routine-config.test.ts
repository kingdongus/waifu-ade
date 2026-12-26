import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { DatabaseSync } from "node:sqlite";
import { createRoutine, readRoutines, validateCron } from "../src/routine-config.ts";
import { routineCLI } from "../src/routines.ts";
import { Herdr } from "../src/herdr.ts";
import { REPO } from "../src/paths.ts";
import { restoreEnv } from "./env.ts";

const request = {
  name: "Slack check",
  text: "Check Slack; report failure if access is unavailable.",
  cron: "*/15 * * * *",
  key: "slack-check",
};

async function fixture(run: (home: string, herdr: Herdr) => void | Promise<void>) {
  const home = mkdtempSync(join(tmpdir(), "waifu-routine-config-"));
  const environment = { ...process.env };
  process.env.WAIFU_HOME = home;
  process.env.COMPANION_STATE_DIR = join(home, "state");
  process.env.HC_TERMINAL_ID = "t1";
  const herdr = {
    terminal: (id: string) =>
      id === "t1"
        ? {
            address: id,
            state: "live",
            labels: { "companion.character": "mina", "companion.project": home, "companion.spawn": "spawn-1" },
          }
        : undefined,
  } as unknown as Herdr;
  try {
    await run(home, herdr);
  } finally {
    restoreEnv(environment);
    rmSync(home, { recursive: true, force: true });
  }
}

test("agent creation defaults to its exact session and retries do not reset run state", () =>
  fixture((home, herdr) => {
    const first = createRoutine(request, herdr);
    assert.equal(first.created, true);
    assert.equal(first.routine.terminal, "t1");
    assert.equal(first.routine.spawn, "spawn-1");
    assert.equal(first.routine.project, home);
    assert.equal(first.routine.spawn_new, false);
    assert.equal(first.routine.cron, "*/15 * * * *");
    assert.equal(first.routine.last_run, null);
    const saved = readRoutines();
    saved.routines[0].last_run = 123;
    saved.routines[0].enabled = false;
    writeFileSync(join(home, "routines.json"), JSON.stringify(saved));
    const retry = createRoutine(request, herdr);
    assert.equal(retry.created, false);
    assert.equal(retry.routine.last_run, 123);
    assert.equal(retry.routine.enabled, false);
    assert.throws(() => createRoutine({ ...request, text: "Different task" }, herdr), /different routine/);
    assert.equal(readRoutines().routines.length, 1);
  }));

test("fresh targets inherit project, normalize characters, and support simple schedules", () =>
  fixture((home, herdr) => {
    const result = createRoutine(
      { name: "Daily", text: "Check", at: "08:30", days: ["Mon", "fri"], target: "new", character: "mina" },
      herdr,
    );
    assert.equal(result.routine.days, 17);
    assert.equal(result.routine.at, "08:30");
    assert.equal(result.routine.cron, "");
    assert.equal(result.routine.character, "mina");
    assert.equal(result.routine.terminal, "");
    assert.equal(result.routine.spawn, "");
    delete process.env.HC_TERMINAL_ID;
    const random = createRoutine({ ...request, target: "new", project: home, character: "random" }, herdr);
    assert.equal(random.routine.character, "");
    assert.equal(random.routine.spawn_new, true);
  }));

test("malformed schedules, unknown fields, unavailable sessions and invalid targets do not write", () =>
  fixture((home, herdr) => {
    for (const input of [
      null,
      [],
      { ...request, enabled: false },
      { ...request, created: 0 },
      { ...request, cron: "" },
      { ...request, at: "09:00" },
      { ...request, days: ["Mon"] },
      { ...request, target: "missing" },
      { ...request, target: "remote/t1" },
      { ...request, project: home },
      { ...request, character: "mina" },
      { ...request, target: "new", project: "relative" },
      { ...request, target: "new", character: "no-such-character" },
      { name: "Bad time", text: "Check", at: "24:00" },
      { name: "No days", text: "Check", at: "09:00", days: [] },
      { name: "Bad day", text: "Check", at: "09:00", days: ["Mondayish"] },
      { ...request, name: " " },
    ]) {
      assert.throws(() => createRoutine(input, herdr), JSON.stringify(input));
    }
    assert.deepEqual(readRoutines(), { routines: [] });
    delete process.env.HC_TERMINAL_ID;
    assert.throws(() => createRoutine(request, herdr), /local waifu/);
  }));

test("CLI supports JSON and files without invoking a harness", () =>
  fixture((home) => {
    const input = { ...request, target: "new", project: home };
    const file = join(home, "request.json");
    writeFileSync(file, JSON.stringify(input));
    const first = routineCLI(["create", "--file", file]) as ReturnType<typeof createRoutine>;
    assert.equal(first.created, true);
    assert.equal((routineCLI(["create", JSON.stringify(input)]) as ReturnType<typeof createRoutine>).created, false);
    assert.deepEqual(routineCLI(["list"]), readRoutines());
    assert.throws(() => routineCLI(["create", "--file"]));
    assert.throws(() => routineCLI(["create", JSON.stringify(input), "--unknown"]));
  }));

test("invalid existing files are preserved and release the settings lock", () =>
  fixture((home, herdr) => {
    for (const content of ["{broken", '{"routines":{}}', '{"routines":[{}]}']) {
      writeFileSync(join(home, "routines.json"), content);
      assert.throws(() => createRoutine(request, herdr));
      assert.equal(readFileSync(join(home, "routines.json"), "utf8"), content);
    }
    writeFileSync(join(home, "routines.json"), '{"routines":[]}');
    assert.equal(createRoutine(request, herdr).created, true);
  }));

test("cron grammar matches the native five-field parser", () => {
  for (const expression of [
    "*/15 * * * *",
    "0 9,17 * JAN,DEC MON-FRI",
    "0 0 29 FEB *",
    "0 0 * * 7",
    "5/10 * * * *",
    "@annually",
    "@midnight",
    "@hourly",
  ])
    assert.doesNotThrow(() => validateCron(expression));
  for (const expression of [
    "* * *",
    "60 * * * *",
    "*/0 * * * *",
    "0 4-2 * * *",
    "0 0 * * FUNDAY",
    "0 0 * * 8",
    "@reboot",
    "* * * * * command",
    "*/2/3 * * * *",
    "0 0 1-2-3 * *",
    "0 0 * * MON,",
    "*/61 * * * *",
  ])
    assert.throws(() => validateCron(expression), expression);
});

test("parallel CLI writers serialize with the app's SQLite settings lock", () =>
  fixture(async (home) => {
    const lock = new DatabaseSync(join(home, "routine-settings.sqlite3"));
    lock.exec("BEGIN IMMEDIATE");
    const processes = Array.from({ length: 4 }, (_, index) => {
      const child = spawn(
        process.execPath,
        [
          "--disable-warning=ExperimentalWarning",
          join(REPO, "src/cli.ts"),
          "routine",
          "create",
          JSON.stringify({ ...request, key: `key-${index}`, target: "new", project: home }),
        ],
        { env: process.env, stdio: ["ignore", "pipe", "pipe"] },
      );
      return new Promise<void>((resolve, reject) => {
        let stderr = "";
        child.stderr.on("data", (chunk) => {
          stderr += chunk;
        });
        child.on("error", reject);
        child.on("exit", (code) => (code === 0 ? resolve() : reject(Error(stderr))));
      });
    });
    try {
      await new Promise((resolve) => setTimeout(resolve, 300));
      assert.equal(readRoutines().routines.length, 0);
    } finally {
      lock.exec("COMMIT");
      lock.close();
    }
    await Promise.all(processes);
    assert.equal(readRoutines().routines.length, 4);
    const help = spawnSync(process.execPath, ["--disable-warning=ExperimentalWarning", join(REPO, "src/cli.ts"), "routine", "help"], {
      env: process.env,
      encoding: "utf8",
    });
    assert.equal(help.status, 0);
    assert.match(JSON.parse(help.stdout).usage, /create/);
  }));
