import { test } from "node:test";
import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const home = mkdtempSync(join(tmpdir(), "waifu-memory-"));
process.env.WAIFU_HOME = join(home, "waifu");
process.env.COMPANION_STATE_DIR = join(home, "state");
const m = await import("../src/memory.ts");
const { GB, MB } = m;

test("the allocation is a share of the memory, or an absolute size, within bounds", () => {
  const installed = 48 * GB;
  assert.equal(m.allocationBytes({}, installed), Math.floor(installed * 0.6), "60% by default");
  assert.equal(m.allocationBytes({ memory_percent: 50 }, installed), 24 * GB);
  assert.equal(m.allocationBytes({ memory_percent: 3 }, installed), Math.floor(installed * 0.1), "at least 10%");
  assert.equal(m.allocationBytes({ memory_percent: 400 }, installed), Math.floor(installed * 0.95), "at most 95%");
  assert.equal(m.allocationBytes({ memory_percent: "x" }, installed), Math.floor(installed * 0.6));
  assert.equal(m.allocationBytes({ memory_gb: 24, memory_percent: 90 }, installed), 24 * GB, "a size wins over the share");
  assert.equal(m.allocationBytes({ memory_gb: 99 }, installed), installed, "never more than there is");
});

test("the helper's lines and ps's lines are read", () => {
  const procs = m.parseHelper("10\t1\t10\t5368709120\t1700000000\t/Users/a/.P-companions/w\tnode\nbad line\n");
  assert.deepEqual(procs, [
    { pid: 10, ppid: 1, pgid: 10, footprint: 5 * GB, cwd: "/Users/a/.P-companions/w", name: "node", start: 1700000000 },
  ]);
  assert.deepEqual(m.parsePs("  12    1   12  2048 /usr/bin/node\n"), [
    { pid: 12, ppid: 1, pgid: 12, footprint: 2048 * 1024, cwd: "", name: "node" },
  ]);
});

test("what is tracked: herdr-core's tree, what runs in a companion worktree, and the jobs' groups", () => {
  const p = (pid: number, ppid: number, pgid: number, cwd: string, name: string, footprint = GB) => ({
    pid,
    ppid,
    pgid,
    footprint,
    cwd,
    name,
  });
  const procs = [
    p(100, 1, 100, "/", "herdr-core"),
    p(101, 100, 101, "/w", "claude"),
    p(102, 101, 102, "/w", "zsh"), // a tool command: its own group, no terminal
    p(103, 102, 102, "/w", "node"),
    p(200, 1, 200, "/Users/a/.Skalar-companions/test-sweep-b", "node"), // its parent exited: reparented
    p(300, 1, 300, "/Users/a/elsewhere", "Safari"),
    p(400, 1, 400, "/tmp", "sh"), // a job's group, started outside herdr-core
    p(401, 400, 400, "/tmp", "node"),
    p(402, 401, 402, "/tmp", "node"), // a child that left the job's group
  ];
  const tracked = m.trackedPids(procs, [400], "all");
  assert.deepEqual(
    [...tracked].sort((a, b) => a - b),
    [100, 101, 102, 103, 200, 400, 401, 402],
  );
  assert.deepEqual(
    [...m.trackedPids(procs, [400], "jobs")].sort((a, b) => a - b),
    [400, 401, 402],
  );
  assert.equal(m.jobFootprint(procs, 400), 3 * GB, "a job holds its group and what left it");
});

test("the expected peak: the record, else the heap cap, else the default", () => {
  const cmd = "next typegen && NODE_OPTIONS=--max-old-space-size=8192 tsc -p tsconfig.tests-lib.json --noEmit";
  const key = m.commandKey("/r/.git", cmd);
  assert.equal(m.expectedPeak({}, key, cmd), 8192 * MB + 512 * MB);
  assert.equal(m.expectedPeak({ [key]: 7 * GB }, key, cmd), 7 * GB);
  assert.equal(m.expectedPeak({}, "k", "vitest run"), m.DEFAULT_RESERVE);
  assert.equal(m.commandKey("/r", "  pnpm   run\ttype-check "), "/r\tpnpm run type-check", "spacing does not make a new record");
});

const job = (pid: number, state: "waiting" | "running" | "paused", reserve: number, current = 0, at = pid) => ({
  pid,
  state,
  reserve,
  current,
  queued_at: at,
  started_at: at,
});

test("a job starts when its peak fits, in the order they came, and never deadlocks", () => {
  const b = (usage: number, jobs: any[], pressure = 1) => ({ allocation: 24 * GB, usage, pressure, jobs });
  // Two 8 GB type-checks run, each still small (1 GB now): they may grow by 7 GB each.
  const two = [job(1, "running", 8 * GB, GB), job(2, "running", 8 * GB, GB)];
  assert.equal(m.mayStart(b(6 * GB, [...two, job(3, "waiting", 8 * GB)]), 3), false, "6 + 14 + 8 > 24: what they will grow to counts");
  assert.equal(m.mayStart(b(2 * GB, [job(1, "running", 8 * GB, GB), job(3, "waiting", 8 * GB)]), 3), true, "2 + 7 + 8 <= 24");
  // Only the longest waiting may start.
  assert.equal(m.mayStart(b(0, [job(3, "waiting", GB), job(4, "waiting", GB)]), 4), false);
  assert.equal(m.mayStart(b(0, [job(3, "waiting", GB), job(4, "waiting", GB)]), 3), true);
  // Nothing else runs: it starts even when it is larger than the allocation, or the sessions fill it.
  assert.equal(m.mayStart(b(30 * GB, [job(5, "waiting", 40 * GB)]), 5), true);
  // Pressure: no second job. With nothing running one still starts: the rest of the Mac is not ours to wait for.
  assert.equal(m.mayStart(b(2 * GB, [job(1, "running", GB, GB), job(6, "waiting", GB)], 2), 6), false);
  assert.equal(m.mayStart(b(2 * GB, [job(6, "waiting", GB)], 4), 6), true);
});

test("over the allocation the newest pauses, and paused jobs go on oldest first when there is room", () => {
  const b = (usage: number, jobs: any[], pressure = 1) => ({ allocation: 24 * GB, usage, pressure, jobs });
  const three = [job(1, "running", 8 * GB, 8 * GB), job(2, "running", 8 * GB, 8 * GB), job(3, "running", 8 * GB, 9 * GB)];
  assert.equal(m.toPause(b(25 * GB, three)), 3, "the newest");
  assert.equal(m.toPause(b(23 * GB, three)), undefined, "within the allocation");
  assert.equal(m.toPause(b(23 * GB, three, 2)), 3, "under pressure");
  assert.equal(m.toPause(b(40 * GB, [job(1, "running", 8 * GB, 8 * GB)])), undefined, "the last one running keeps going");
  // Job 3 paused; job 1 ends, room again.
  const after = [job(2, "running", 8 * GB, 8 * GB), job(3, "paused", 8 * GB, 9 * GB), job(4, "paused", 8 * GB, 2 * GB, 4)];
  assert.equal(m.toResume(b(19 * GB, after)), 3, "the oldest paused");
  assert.equal(m.toResume(b(23 * GB, [job(2, "running", 8 * GB, 2 * GB), job(3, "paused", 8 * GB, 9 * GB)])), undefined, "23 + 6 > 24");
  assert.equal(m.toResume(b(40 * GB, [job(3, "paused", 8 * GB, 9 * GB)])), 3, "nothing else runs: it goes on");
});

test("waifu run: eight jobs, room for three: at most three at once, all finish, in order", async () => {
  const log = join(home, "replay.log");
  writeFileSync(log, "");
  // Each job holds about 200 MB for a moment and notes when it began and ended.
  const hog = `const b=Buffer.alloc(200*1024*1024,1);const fs=require('fs');fs.appendFileSync(${JSON.stringify(log)},'start '+process.argv[1]+' '+Date.now()+'\\n');setTimeout(()=>{fs.appendFileSync(${JSON.stringify(log)},'end '+process.argv[1]+' '+Date.now()+'\\n');b[0]=0},900)`;
  const env = {
    ...process.env,
    WAIFU_MEMORY_SCOPE: "jobs",
    WAIFU_MEMORY_READER: "ps",
    WAIFU_MEMORY_BYTES: String(3 * 300 * MB),
    WAIFU_MEMORY_RESERVE: String(290 * MB),
    WAIFU_MEMORY_POLL_MS: "100",
    WAIFU_MEMORY_PRESSURE: "1",
  };
  const runs = Array.from(
    { length: 8 },
    (_, i) =>
      new Promise<number>((done) => {
        setTimeout(() => {
          const c = spawn(
            process.execPath,
            [
              "--disable-warning=ExperimentalWarning",
              join(import.meta.dirname, "../src/cli.ts"),
              "run",
              "--",
              process.execPath,
              "-e",
              hog,
              String(i),
            ],
            {
              env,
              stdio: "ignore",
            },
          );
          c.on("exit", (code) => done(code ?? 1));
        }, i * 40);
      }),
  );
  const codes = await Promise.all(runs);
  assert.deepEqual(codes, Array(8).fill(0), "every job finished");
  const events = readFileSync(log, "utf8")
    .trim()
    .split("\n")
    .map((l) => l.split(" "));
  let now = 0;
  let most = 0;
  for (const [what, , at] of events.sort((a, b) => Number(a[2]) - Number(b[2]) || (a[0] === "end" ? -1 : 1))) {
    now += what === "start" ? 1 : -1;
    most = Math.max(most, now);
    assert.ok(at);
  }
  assert.equal(events.filter((e) => e[0] === "start").length, 8);
  assert.ok(most <= 3, `at most three at once, saw ${most}`);
  assert.ok(most >= 2, `room for three is used, saw ${most}`);
});

test("what is heavy, and the gate put in front of it", () => {
  for (const heavy of [
    "pnpm run type-check",
    "pnpm type-check:tests:lib",
    "cd app && npx tsc --noEmit -p tsconfig.json",
    "next typegen && NODE_OPTIONS=--max-old-space-size=8192 tsc -p tsconfig.tests-lib.json --noEmit",
    "pnpm exec vitest run tests/a.test.ts",
    "npm test",
    "yarn build",
    "cargo clippy --release --workspace",
    "npx playwright test e2e",
    "next build",
  ])
    assert.equal(m.isHeavy(heavy), true, heavy);
  for (const light of [
    "git status",
    "tsc --version",
    "ls tests",
    "cat build.log",
    "rg 'test' src",
    "echo pnpm",
    "npm install",
    "git checkout -b test-sweep",
  ])
    assert.equal(m.isHeavy(light), false, light);
  assert.equal(
    m.gated("pnpm run type-check", "/r/bin/waifu", "a1"),
    "/r/bin/waifu gate a1; pnpm run type-check",
    "the command runs whatever the gate does",
  );
  assert.equal(m.gated("/r/bin/waifu gate a1; pnpm test", "/r/bin/waifu"), undefined, "never twice");
  assert.equal(m.gated("waifu run -- pnpm test", "/r/bin/waifu"), undefined);
  assert.equal(m.gated("git status", "/r/bin/waifu"), undefined);
  for (const words of [`git commit -m "fix cargo test flake"`, `gh pr create --body 'npm test passes'`, `echo "run tsc --noEmit"`])
    assert.equal(m.isHeavy(words), false, `quoted words run nothing: ${words}`);
});

test("Claude Code sessions get the gate hook, and the gate may always run", async () => {
  const { hookSettings } = await import("../src/adapters/claude.ts");
  const s: any = hookSettings({ character: { id: "mina" } as any, spawn: "s1", extra: [], tap: ["node", "cli.ts", "tap"] });
  const pre = s.hooks.PreToolUse[0];
  assert.equal(pre.matcher, "Bash");
  assert.match(pre.hooks[0].command, /companion-gate node cli\.ts gate-hook$/);
  assert.deepEqual(
    s.permissions.allow,
    [`Bash(${m.WAIFU_BIN} gate)`, `Bash(${m.WAIFU_BIN} gate *)`],
    "the checkout's own launcher, by its path",
  );
});

test("the hook rewrites a heavy command and leaves the rest alone", () => {
  const run = (input: object) =>
    spawnSync(process.execPath, ["--disable-warning=ExperimentalWarning", join(import.meta.dirname, "../src/cli.ts"), "gate-hook"], {
      input: JSON.stringify(input),
      encoding: "utf8",
      env: process.env,
    }).stdout;
  const out = JSON.parse(run({ tool_name: "Bash", tool_input: { command: "pnpm run type-check", run_in_background: true }, cwd: home }));
  const updated = out.hookSpecificOutput.updatedInput;
  assert.equal(updated.command.startsWith(`${m.WAIFU_BIN} gate `), true, updated.command);
  assert.match(updated.command, / gate [a-z0-9]+; pnpm run type-check$/);
  assert.equal(updated.run_in_background, true, "the tool's other fields are kept");
  assert.equal(out.hookSpecificOutput.permissionDecision, undefined, "the user's rules still decide");
  assert.equal(run({ tool_name: "Bash", tool_input: { command: "git status" } }), "");
  assert.equal(run({ tool_name: "Read", tool_input: { file_path: "/x" } }), "");
});

test("waifu gate: six shells, room for three: at most three commands at once, all finish", async () => {
  const log = join(home, "gate.log");
  writeFileSync(log, "");
  const hog = `const b=Buffer.alloc(200*1024*1024,1);const fs=require('fs');fs.appendFileSync(${JSON.stringify(log)},'start '+Date.now()+'\\n');setTimeout(()=>{fs.appendFileSync(${JSON.stringify(log)},'end '+Date.now()+'\\n');b[0]=0},900)`;
  const cli = `${JSON.stringify(process.execPath)} --disable-warning=ExperimentalWarning ${JSON.stringify(join(import.meta.dirname, "../src/cli.ts"))}`;
  const env = {
    ...process.env,
    WAIFU_MEMORY_SCOPE: "jobs",
    WAIFU_MEMORY_READER: "ps",
    WAIFU_MEMORY_BYTES: String(3 * 300 * MB),
    WAIFU_MEMORY_RESERVE: String(290 * MB),
    WAIFU_MEMORY_POLL_MS: "100",
    WAIFU_MEMORY_PRESSURE: "1",
  };
  const codes = await Promise.all(
    Array.from(
      { length: 6 },
      (_, i) =>
        new Promise<number>((done) =>
          setTimeout(() => {
            const c = spawn("/bin/sh", ["-c", `${cli} gate && ${JSON.stringify(process.execPath)} -e ${JSON.stringify(hog)}`], {
              env,
              stdio: "ignore",
              detached: true,
            });
            c.on("exit", (code) => done(code ?? 1));
          }, i * 40),
        ),
    ),
  );
  assert.deepEqual(codes, Array(6).fill(0));
  const events = readFileSync(log, "utf8")
    .trim()
    .split("\n")
    .map((l) => l.split(" "));
  let now = 0;
  let most = 0;
  for (const [what] of events.sort((a, b) => Number(a[1]) - Number(b[1]) || (a[0] === "end" ? -1 : 1))) {
    now += what === "start" ? 1 : -1;
    most = Math.max(most, now);
  }
  assert.equal(events.filter((e) => e[0] === "start").length, 6);
  assert.ok(most <= 3 && most >= 2, `at most three at once, saw ${most}`);
});

test("a new waifu starts when a session fits, and waits for room otherwise", () => {
  const b = (usage: number, jobs: any[] = [], pressure = 1) => ({ allocation: 24 * GB, usage, pressure, jobs });
  assert.equal(m.sessionFits(b(20 * GB)), true);
  assert.equal(m.sessionFits(b(23.5 * GB)), false, "no room for a session");
  assert.equal(m.sessionFits(b(10 * GB, [job(1, "running", 16 * GB, 2 * GB)])), false, "10 + 14 still to grow + 1 > 24");
  assert.equal(m.sessionFits(b(1 * GB, [], 4)), false, "critical pressure");
  const prev = { ...process.env };
  Object.assign(process.env, {
    WAIFU_MEMORY_ADMIT: "1",
    WAIFU_MEMORY_SCOPE: "jobs",
    WAIFU_MEMORY_READER: "ps",
    WAIFU_MEMORY_PRESSURE: "1",
    WAIFU_SPAWN_WAIT_S: "0",
  });
  try {
    process.env.WAIFU_MEMORY_BYTES = String(8 * GB);
    m.admitSession(); // nothing tracked in this scope: room
    process.env.WAIFU_MEMORY_BYTES = String(0.5 * GB);
    assert.throws(() => m.admitSession(), /memory allocation is full/);
  } finally {
    for (const k of [
      "WAIFU_MEMORY_ADMIT",
      "WAIFU_MEMORY_SCOPE",
      "WAIFU_MEMORY_READER",
      "WAIFU_MEMORY_PRESSURE",
      "WAIFU_SPAWN_WAIT_S",
      "WAIFU_MEMORY_BYTES",
    ])
      if (prev[k] === undefined) delete process.env[k];
      else process.env[k] = prev[k];
  }
});

test("OpenCode gates heavy commands only where shell commands run unasked", async () => {
  const { bashRunsUnasked } = await import("../src/adapters/opencode.ts");
  assert.equal(bashRunsUnasked(undefined), true);
  assert.equal(bashRunsUnasked("allow"), true);
  assert.equal(bashRunsUnasked({ edit: "ask" }), true);
  assert.equal(bashRunsUnasked({ bash: "allow" }), true);
  assert.equal(bashRunsUnasked("ask"), false);
  assert.equal(bashRunsUnasked({ bash: "ask" }), false);
  assert.equal(bashRunsUnasked({ bash: { "*": "deny", "git *": "allow" } }), false);
});

test("a job file outlives nothing: an ended job, or a pid now used by another process, is let go", () => {
  const dir = join(process.env.COMPANION_STATE_DIR!, "memory", "jobs");
  mkdirSync(dir, { recursive: true });
  const base = { pgid: 0, command: "x", cwd: "/", key: "k", reserve: GB, peak: 0, current: 0, queued_at: 1, started_at: 0, terminal: "" };
  // This process, alive, but its pid "started" long after the job did: another process now.
  writeFileSync(join(dir, `${process.pid}.json`), JSON.stringify({ ...base, pid: process.pid, state: "waiting", pid_start: 1000 }));
  const mine = (jobs: { pid: number }[]) => jobs.filter((j) => j.pid === process.pid || j.pid === 999_999).length;
  assert.equal(mine(m.readJobs()), 1, "without a process table only the pid is checked");
  assert.equal(mine(m.readJobs([{ pid: process.pid, ppid: 1, pgid: 1, footprint: 0, cwd: "", name: "node", start: 99_999 }])), 0);
  assert.equal(existsSync(join(dir, `${process.pid}.json`)), false, "its file is removed");
  // A job whose process is gone.
  writeFileSync(join(dir, "999999.json"), JSON.stringify({ ...base, pid: 999_999, state: "paused" }));
  assert.equal(mine(m.readJobs()), 0);
  assert.equal(existsSync(join(dir, "999999.json")), false);
});

test("the lock does not wait on a disk it cannot write", () => {
  const prev = process.env.COMPANION_STATE_DIR;
  process.env.COMPANION_STATE_DIR = "/dev/null/state";
  try {
    assert.throws(() => m.withLock(() => 1));
  } finally {
    process.env.COMPANION_STATE_DIR = prev;
  }
});
