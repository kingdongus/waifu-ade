import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { spawn as child, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import {
  attempt,
  parseEstimate,
  dismissQuest,
  editBoard,
  editQuest,
  failQuest,
  failSessionQuests,
  failWorktreeQuests,
  postQuest,
  preference,
  questById,
  readBoard,
  reserveQuest,
  parentOf,
  updateAttempt,
} from "../src/quest-board.ts";
import {
  boardSnapshot,
  questCLI,
  performQuest,
  reserveFromSession,
  postFromSession,
  questCharacter,
  questGate,
  questTask,
  reportQuest,
  takeFromSession,
} from "../src/quest-runner.ts";
import { chooseCharacter } from "../src/cast.ts";
import { Herdr, type HcTerminal } from "../src/herdr.ts";
import { LABEL, CLI_ENTRY } from "../src/paths.ts";
import { readSpawn, writeSpawn, gc } from "../src/store.ts";
import { claude } from "../src/adapters/claude.ts";
import { codex } from "../src/adapters/codex.ts";
import { ROSTER } from "../src/roster/characters.ts";
import { prepareWorkspace } from "../src/worktrees.ts";

beforeEach(() => {
  process.env.HOME = mkdtempSync(join(tmpdir(), "quest-home-"));
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "quest-state-"));
  process.env.WAIFU_HOME = mkdtempSync(join(tmpdir(), "quest-app-waifu-"));
  process.env.HC_TERMINAL_ID = "t1";
});
function post(project = process.env.HOME!) {
  return postQuest({
    effort: 2,
    impact: 4,
    title: "Fix the thing",
    summary: "Reproduce and fix the unrelated bug",
    details: "Steps\n1. Open",
    project,
    agent: "claude",
    author: "soleil",
  });
}
function active() {
  const q = post(),
    reserved = reserveQuest(q.id, q.revision, "mina"),
    a = attempt(reserved)!;
  mkdirSync(a.worktree, { recursive: true });
  updateAttempt(q.id, a.id, (q, a) => {
    q.state = "active";
    a.terminal = "t1";
    a.ready = true;
    a.claimed = true;
  });
  writeSpawn({ terminal: "t1", spawn: a.spawn, character: "mina", agent: "claude", cwd: a.worktree, worktree: a.worktree, ts: Date.now() });
  const terminal: HcTerminal = { address: "t1", state: "live", labels: { [LABEL.spawn]: a.spawn, [LABEL.character]: "mina" } };
  return {
    q: questById(q.id),
    a,
    terminal,
    h: new Herdr((_cmd, args) => ({ code: 0, stderr: "", stdout: JSON.stringify(args[0] === "ls" ? [terminal] : terminal) })),
  };
}
function node(code: string) {
  return new Promise<{ code: number | null; stdout: string; stderr: string }>((resolve) => {
    const p = child(process.execPath, ["--disable-warning=ExperimentalWarning", "--input-type=module", "-e", code], { env: process.env });
    let stdout = "",
      stderr = "";
    p.stdout.on("data", (b) => (stdout += b));
    p.stderr.on("data", (b) => (stderr += b));
    p.on("exit", (code) => resolve({ code, stdout, stderr }));
  });
}
const modulePath = resolve("src/quest-board.ts");
test("quest assignment resolves an alias to the character's stable id", () => {
  const q = post();
  const accepted = reserveQuest(q.id, q.revision, "nyarlathotep");
  assert.equal(attempt(accepted)!.character, "nyalathotep");
});

test("the quest's first task lets the companion push its branch and open a pull request, never merge or touch main", () => {
  const q = post(),
    task = questTask(reserveQuest(q.id, q.revision, "mina"));
  assert.match(task, /push your branch and open a pull request/);
  assert.match(task, /Do not merge it, do not force-push, and do not push to the main branch\./);
  assert.doesNotMatch(task, /Do not merge or push/, "nothing forbids what the PR needs");
});

test("concurrent posting and accepting preserve all entries and reserve exactly one attempt", async () => {
  const results = await Promise.all(
    Array.from({ length: 8 }, (_, i) =>
      node(
        `import {postQuest} from ${JSON.stringify(modulePath)};postQuest({effort:'unknown',impact:3,title:'${i}',summary:'task',details:'',project:'/repo',agent:'codex',author:'mina'});`,
      ),
    ),
  );
  for (const r of results) assert.equal(r.code, 0, r.stderr);
  assert.equal(readBoard().quests.length, 8);
  const q = readBoard().quests[0];
  const accepts = await Promise.all(
    [1, 2].map(() => node(`import {reserveQuest} from ${JSON.stringify(modulePath)};reserveQuest('${q.id}',1,'mina');`)),
  );
  assert.deepEqual(accepts.map((r) => r.code).sort(), [0, 1]);
  assert.equal(questById(q.id).attempts.length, 1);
});
test("preference persistence is independent of action revisions; dismissal fences late callbacks", () => {
  const q = post();
  preference(q.id, false);
  preference("board", true);
  assert.equal(questById(q.id).revision, q.revision);
  assert.equal(readBoard().preferences.board, true);
  for (const state of ["open", "starting", "active", "failed", "completed"]) {
    preference(`state-${state}`, true);
    assert.equal(readBoard().preferences[`state-${state}`], true);
  }
  assert.throws(() => preference("state-invalid", true), /Invalid quest preference/);
  const reserved = reserveQuest(q.id, q.revision, "mina"),
    a = attempt(reserved)!;
  dismissQuest(q.id, reserved.revision);
  assert.equal(
    updateAttempt(q.id, a.id, (q) => {
      q.state = "completed";
    }),
    false,
  );
  assert.equal(boardSnapshot().quests.length, 0);
  assert.ok(readBoard().quests[0].dismissed);
});
test("only assigned session can complete; completed survives teardown and duplicate report", () => {
  const { q, a, h } = active();
  process.env.HC_TERMINAL_ID = "t2";
  assert.throws(() => reportQuest(q.id, a.id, "done", true, h), /assigned/);
  process.env.HC_TERMINAL_ID = "t1";
  assert.throws(() => reportQuest(q.id, "old-token", "done", true, h), /assigned/);
  assert.equal(reportQuest(q.id, a.id, "Fixed and tested", true, h).state, "completed");
  failSessionQuests("t1", a.spawn, "stopped");
  failWorktreeQuests(a.worktree);
  assert.equal(reportQuest(q.id, a.id, "retry", true, h).reason, "Fixed and tested");
  assert.equal(questById(q.id).state, "completed");
  // The leaderboard's record: who finished what, kept even once the card is dismissed from the board.
  assert.deepEqual(boardSnapshot(h).completed, [
    { character: "mina", project: process.env.HOME, count: 1, effort: [2, 1], impact: [4, 1] },
  ]);
  dismissQuest(q.id, questById(q.id).revision);
  const after = boardSnapshot(h);
  assert.equal(after.quests.length, 0, "dismissed from the board");
  assert.deepEqual(
    after.completed.map((c) => c.count),
    [1],
    "still counted",
  );
});
/** Monke (t3) spawned Stonksworth (t2), who delegated Phrongo’s (t4) quest to Mina (t1). */
function lineageSetup() {
  writeSpawn({ terminal: "t3", spawn: "s3", character: "monke", agent: "claude", cwd: process.env.HOME!, ts: Date.now() });
  writeSpawn({
    terminal: "t2",
    spawn: "s2",
    character: "stonksworth",
    agent: "claude",
    cwd: process.env.HOME!,
    ts: Date.now(),
    parent: { terminal: "t3", spawn: "s3" },
  });
  writeSpawn({ terminal: "t4", spawn: "s4", character: "phrongo", agent: "claude", cwd: process.env.HOME!, ts: Date.now() });
  const posted = postQuest({
    effort: 2,
    impact: 4,
    title: "Fix the thing",
    summary: "Fix it",
    details: "",
    project: process.env.HOME!,
    agent: "claude",
    author: "phrongo",
    parent: { terminal: "t4", spawn: "s4" },
  });
  const reserved = reserveQuest(posted.id, posted.revision, "mina", { terminal: "t2", spawn: "s2" }),
    a = attempt(reserved)!;
  mkdirSync(a.worktree, { recursive: true });
  updateAttempt(posted.id, a.id, (q, a) => {
    q.state = "active";
    a.terminal = "t1";
    a.ready = true;
    a.claimed = true;
    a.pid = 1;
  });
  writeSpawn({
    terminal: "t1",
    spawn: a.spawn,
    character: "mina",
    agent: "claude",
    cwd: a.worktree,
    worktree: a.worktree,
    ts: Date.now(),
    parent: { terminal: "t2", spawn: "s2" },
  });
  const spawns: Record<string, string> = { t1: a.spawn, t2: "s2", t3: "s3", t4: "s4" };
  const h = new Herdr((_cmd, args) => ({
    code: 0,
    stderr: "",
    stdout: JSON.stringify(
      args[0] === "ls"
        ? Object.entries(spawns).map(([address, spawn]) => ({ address, state: "live", labels: { [LABEL.spawn]: spawn } }))
        : { address: args[1], state: "live", labels: { [LABEL.spawn]: spawns[args[1]] } },
    ),
  }));
  return { q: questById(posted.id), a, h };
}
test("a completion note is stored with the quest and sent to the user as a notice, once", async () => {
  const { listNotices } = await import("../src/inbox.ts");
  const { questCLI } = await import("../src/quest-runner.ts");
  const { q, a, h } = active();
  process.env.HC_TERMINAL_ID = "t1";
  const before = listNotices().length;
  assert.throws(() => reportQuest(q.id, a.id, "done", true, h, "not a link"), /http/);
  assert.throws(() => reportQuest(q.id, a.id, "x".repeat(4001), true, h), /1–4000/);
  assert.throws(() => reportQuest(q.id, a.id, "ok \x1b[32mgreen\x1b[0m", true, h), /control characters/);
  assert.throws(() => questCLI(["complete", q.id, a.id, "--note", "notes.md"]), /Unknown option --note/);
  assert.throws(() => questCLI(["complete", q.id, a.id, "done", "--url"]), /--url needs a value/);
  assert.equal(questById(q.id).state, "active", "a refused report changes nothing");
  const note = "## What changed\nThe parser accepts tabs.\n\n## Verified\nnpm test";
  assert.equal(reportQuest(q.id, a.id, note, true, h, "https://example.com/pull/7").reason, note);
  const sent = listNotices().filter((n) => n.key === `quest:${q.id}`);
  assert.equal(listNotices().length, before + 1);
  assert.deepEqual(
    [sent[0].kind, sent[0].title, sent[0].body, sent[0].url, sent[0].character, sent[0].terminal],
    ["done", `Quest completed: ${q.title}`, note, "https://example.com/pull/7", "mina", "t1"],
  );
  reportQuest(q.id, a.id, "again", true, h);
  assert.equal(listNotices().length, before + 1, "a repeated report sends nothing");
  // The command line: the note in words or from a file, never both.
  assert.throws(() => questCLI(["complete", q.id, a.id, "words", "--note-file", "f"]), /not both/);
  assert.throws(() => questCLI(["fail", q.id, a.id, "why", "--url", "https://example.com"]), /goes with complete/);
});
test("a failed quest tells the user too", async () => {
  const { listNotices } = await import("../src/inbox.ts");
  const { q, a, h } = active();
  process.env.HC_TERMINAL_ID = "t1";
  reportQuest(q.id, a.id, "The API key is missing.", false, h);
  const sent = listNotices().find((n) => n.key === `quest:${q.id}`)!;
  assert.deepEqual([sent.kind, sent.title, sent.body], ["needs-you", `Quest failed: ${q.title}`, "The API key is missing."]);
});
test("a quest's notice says where it stands now, whoever reported before", async () => {
  const { listNotices } = await import("../src/inbox.ts");
  const { q, a, h } = lineageSetup();
  process.env.HC_TERMINAL_ID = "t1";
  reportQuest(q.id, a.id, "Stuck on the build.", false, h);
  process.env.HC_TERMINAL_ID = "t3";
  reportQuest(q.id, a.id, "PR merged", true, h);
  const open = listNotices().filter((n) => n.key === `quest:${q.id}`);
  assert.deepEqual(
    open.map((n) => [n.kind, n.terminal]),
    [["done", "t3"]],
    "the failure's notice is dismissed",
  );
});
test("a supervisor up the lineage can complete its performer's quest, also after the performer was dismissed", () => {
  const { q, a, h } = lineageSetup();
  assert.deepEqual(
    attempt(q)!.supervisors,
    [
      { terminal: "t2", spawn: "s2" },
      { terminal: "t3", spawn: "s3" },
    ],
    "delegator first, then above it",
  );
  process.env.HC_TERMINAL_ID = "t4";
  assert.throws(() => reportQuest(q.id, a.id, "done", true, h), /supervisor above it/, "the poster alone cannot");
  // Dismissing the performer fails the quest, though its pull request merged.
  failSessionQuests("t1", a.spawn, "Companion was dismissed before completion.");
  rmSync(join(process.env.COMPANION_STATE_DIR!, "spawns", "t1.json"));
  process.env.HC_TERMINAL_ID = "t3";
  assert.throws(() => reportQuest(q.id, "old-token", "done", true, h), /supervisor above it/);
  const done = reportQuest(q.id, a.id, "PR #12 merged", true, h);
  assert.equal(done.state, "completed");
  assert.equal(done.reason, "PR #12 merged (reported by monke)");
  assert.equal(reportQuest(q.id, a.id, "again", true, h).reason, "PR #12 merged (reported by monke)", "a repeated report changes nothing");
  assert.deepEqual(
    boardSnapshot(h).completed.map((c) => [c.character, c.count]),
    [["mina", 1]],
    "the performer gets the credit",
  );
  process.env.HC_TERMINAL_ID = "t2";
  assert.throws(() => reportQuest(q.id, a.id, "nope", false, h), /completed/, "a completed quest is not failed afterwards");
});
test("a supervisor can fail a running attempt; an older attempt finds its lineage through the board", () => {
  const { q, a, h } = lineageSetup();
  // An attempt from before supervisors were recorded, whose poster's companion is gone too.
  editBoard((b) => {
    const old = b.quests.find((x) => x.id === q.id)!;
    old.parent = { terminal: "t2", spawn: "s2" };
    delete attempt(old)!.supervisors;
  });
  rmSync(join(process.env.COMPANION_STATE_DIR!, "spawns", "t1.json"));
  const stonks = postQuest({
    effort: 1,
    impact: 1,
    title: "Earlier",
    summary: "Stonksworth's own quest",
    details: "",
    project: process.env.HOME!,
    agent: "claude",
    author: "monke",
    parent: { terminal: "t3", spawn: "s3" },
  });
  editBoard((b) => {
    b.quests
      .find((x) => x.id === stonks.id)!
      .attempts.push({
        id: "g",
        spawn: "s2",
        character: "stonksworth",
        name: "quest-earlier-s2",
        worktree: "/gone",
        ts: 1,
        terminal: "t2",
        pid: 2,
      });
  });
  rmSync(join(process.env.COMPANION_STATE_DIR!, "spawns", "t2.json"));
  process.env.HC_TERMINAL_ID = "t3";
  assert.equal(reportQuest(q.id, a.id, "Superseded by #13", false, h).state, "failed");
  assert.equal(questById(q.id).reason, "Superseded by #13 (reported by monke)");
});
test("restart rejects stale completion and stale failure; GC leaves the board intact", () => {
  const { q, a, h } = active();
  failSessionQuests("t1", a.spawn, "stopped");
  const next = reserveQuest(q.id, questById(q.id).revision, "phrongo");
  assert.notEqual(attempt(next)?.worktree, a.worktree);
  assert.equal(failQuest(q.id, a.id, "late error"), false);
  assert.throws(() => reportQuest(q.id, a.id, "late result", true, h), /assigned/);
  gc(new Set(), 0, Date.now() + 10);
  assert.equal(questById(q.id).state, "starting");
});
test("reconciliation distinguishes unavailable Herdr from stopped sessions and deleted worktrees", () => {
  const { q, a, terminal, h } = active();
  const outage = new Herdr(() => ({ code: 1, stdout: "", stderr: "offline" }));
  assert.match(boardSnapshot(outage).warning, /unavailable/);
  assert.equal(questById(q.id).state, "active");
  terminal.state = "finished";
  assert.equal(boardSnapshot(h).quests[0].state, "failed");
  const second = active();
  rmSync(second.a.worktree, { recursive: true });
  boardSnapshot(outage);
  assert.equal(questById(second.q.id).state, "failed");
  assert.ok(existsSync(a.worktree), "failure does not delete retained work");
});
test("callbacks observed before completion cannot overwrite it", () => {
  const { q, a, h } = active();
  reportQuest(q.id, a.id, "done", true, h);
  assert.equal(failQuest(q.id, a.id, "late reconciliation"), false);
});
test("both adapters preserve a literal multiline initial task as one argument", () => {
  const initialTask = 'Task: --help\n$HOME $(touch nope) `echo hi` "quotes" ♡';
  for (const adapter of [claude, codex]) {
    const launch = adapter.launch({ character: ROSTER[0], spawn: "task", extra: [], tap: ["node", "tap"], initialTask });
    assert.equal(launch.argv.at(-1), initialTask);
    assert.ok(
      launch.argv.some((s) => s.includes("Quest board:")),
      "quest guidance accompanies the persona",
    );
  }
});
function git(cwd: string, ...args: string[]) {
  const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  return r.stdout.trim();
}
function repo() {
  const dir = join(process.env.HOME!, "project");
  mkdirSync(dir);
  git(dir, "init");
  git(dir, "config", "user.email", "test@example.com");
  git(dir, "config", "user.name", "Test");
  writeFileSync(join(dir, "file"), "main");
  git(dir, "add", ".");
  git(dir, "commit", "-m", "init");
  return realpathSync(dir);
}
function launchFixture(lostResponse = false, delegated = false) {
  const project = repo();
  const bin = join(process.env.HOME!, ".local/bin");
  mkdirSync(bin, { recursive: true });
  writeFileSync(join(bin, "claude"), "");
  const q = post(project);
  editBoard((b) => {
    b.quests.find((x) => x.id === q.id)!.parent = { terminal: "t9", spawn: "poster" };
  });
  writeSpawn({ terminal: "t2", spawn: "caller", character: "boggi", agent: "codex", cwd: project, ts: Date.now() });
  if (delegated) process.env.HC_TERMINAL_ID = "t2";
  else delete process.env.HC_TERMINAL_ID;
  const core = new Herdr(() => ({ code: 0, stderr: "", stdout: JSON.stringify({ state: "live", labels: { [LABEL.spawn]: "caller" } }) }));
  const reserved = reserveFromSession(q.id, q.revision, "mina", core),
    a = attempt(reserved)!;
  process.env.HC_TERMINAL_ID = "t1";
  let launches = 0;
  let argv: string[] = [];
  const labels: Record<string, string> = {};
  const h = new Herdr((cmd, args) => {
    let result: any = {};
    if (cmd === "hc" && args[0] === "ls") result = [];
    if (cmd === "hc" && args[0] === "label")
      for (const pair of args.slice(2, -1)) {
        const i = pair.indexOf("=");
        labels[pair.slice(0, i)] = pair.slice(i + 1);
      }
    assert.equal(cmd, "hc", `unexpected program ${cmd}`);
    if (cmd === "hc" && args[0] === "run") {
      launches++;
      argv = args.slice(args.indexOf("--") + 1);
      assert.equal(args[args.indexOf("--cwd") + 1], a.worktree);
      assert.equal(readSpawn("t1"), null, "no agent can run before initialization");
      updateAttempt(q.id, a.id, (_q, a) => {
        a.terminal = "t1";
      });
      if (lostResponse) return { code: 1, stdout: "", stderr: "lost reply" };
      result = { address: "t1" };
    }
    return { code: 0, stdout: JSON.stringify(result), stderr: "" };
  });
  return {
    project,
    q,
    a,
    h,
    labels,
    get launches() {
      return launches;
    },
    get argv() {
      return argv;
    },
  };
}
test("quest launch publishes the delegator across detachment, and a manual retry has no parent", () => {
  const f = launchFixture(false, true);
  performQuest(f.q.id, f.a.id, f.h);
  const caller = { terminal: "t2", spawn: "caller" };
  assert.deepEqual(readSpawn("t1")?.parent, caller);
  assert.equal(f.labels[LABEL.parent], "t2:caller");
  assert.deepEqual(f.a.supervisors, [caller]);
  assert.equal(questById(f.q.id).parent?.spawn, "poster");
  failQuest(f.q.id, f.a.id, "retry");
  rmSync(join(process.env.COMPANION_STATE_DIR!, "spawns", "t1.json"));
  process.env.HC_TERMINAL_ID = "t2";
  const revision = questById(f.q.id).revision;
  const stale = new Herdr(() => ({ code: 0, stderr: "", stdout: JSON.stringify({ state: "live", labels: { [LABEL.spawn]: "reused" } }) }));
  assert.throws(() => reserveFromSession(f.q.id, revision, "mina", stale), /matching live/);
  delete process.env.HC_TERMINAL_ID;
  const retry = reserveFromSession(f.q.id, revision, "mina", f.h);
  assert.deepEqual(attempt(retry)?.supervisors, []);
  assert.deepEqual(parentOf({ terminal: "t1", spawn: f.a.spawn }), caller);
});
test("gated launch initializes identity and logs before ready, including lost launch response", () => {
  for (const lost of [false, true]) {
    if (lost) {
      process.env.HOME = mkdtempSync(join(tmpdir(), "quest-lost-"));
      process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "quest-state-"));
    }
    const f = launchFixture(lost);
    writeFileSync(join(f.project, "file"), "dirty");
    performQuest(f.q.id, f.a.id, f.h);
    const q = questById(f.q.id),
      a = attempt(q)!;
    assert.match(a.name, /^quest-fix-the-thing-[a-f0-9]{8}$/);
    assert.equal(git(a.worktree, "branch", "--show-current"), `companion/${a.name}`);
    assert.equal(q.state, "starting", q.reason);
    assert.equal(a.ready, true);
    assert.equal(readSpawn("t1")?.spawn, a.spawn);
    assert.equal(readSpawn("t1")?.character, "mina");
    assert.equal(readSpawn("t1")?.parent, undefined);
    assert.equal(f.labels[LABEL.parent], "");
    assert.equal(f.launches, 1);
    assert.deepEqual(f.argv.slice(3, 7), ["quest", "gate", q.id, a.id]);
    assert.equal(readFileSync(join(a.worktree, "file"), "utf8"), "main");
    assert.equal(readFileSync(join(f.project, "file"), "utf8"), "dirty");
  }
});
test("post from sibling worktree resolves canonical main project", () => {
  const root = repo(),
    sibling = prepareWorkspace(root, "soleil", "sibling");
  writeSpawn({
    terminal: "t1",
    character: "soleil",
    agent: "claude",
    spawn: "source",
    cwd: sibling.cwd,
    worktree: sibling.worktree,
    ts: Date.now(),
  });
  const h = new Herdr(() => ({ code: 0, stderr: "", stdout: JSON.stringify({ state: "live", labels: { [LABEL.spawn]: "source" } }) }));
  const posted = postFromSession("title", "summary", "", 2, 4, h);
  assert.equal(posted.project, root);
  assert.deepEqual(posted.parent, { terminal: process.env.HC_TERMINAL_ID, spawn: "source" }, "posting session is retained for attribution");
});
test("gate never starts a dismissed attempt and reports child exit despite live terminal", () => {
  const f = launchFixture();
  performQuest(f.q.id, f.a.id, f.h);
  const output = join(process.env.HOME!, "ran");
  const command = [process.execPath, "-e", `require('fs').writeFileSync(${JSON.stringify(output)},'ran')`];
  assert.equal(questGate(f.q.id, f.a.id, command), 0);
  assert.ok(existsSync(output));
  assert.equal(questById(f.q.id).state, "failed");
  const q = reserveQuest(f.q.id, questById(f.q.id).revision, "phrongo"),
    a = attempt(q)!;
  dismissQuest(q.id, q.revision);
  rmSync(output);
  assert.equal(questGate(q.id, a.id, command), 1);
  assert.ok(!existsSync(output));
});
test("a quest's harness is chosen as a random waifu's: not the poster's, and never a disabled one", () => {
  process.env.HOME = mkdtempSync(join(tmpdir(), "quest-harness-"));
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "quest-harness-state-"));
  const waifu = mkdtempSync(join(tmpdir(), "quest-harness-home-"));
  const before = process.env.WAIFU_HOME;
  process.env.WAIFU_HOME = waifu;
  // Codex is installed and wrote the quest, but the user turned it off.
  writeFileSync(
    join(waifu, "app-settings.json"),
    JSON.stringify({ harnesses: { codex: { enabled: false }, opencode: { enabled: false } } }),
  );
  try {
    const f = launchFixture();
    writeFileSync(join(process.env.HOME!, ".local/bin", "codex"), "");
    updateAttempt(f.q.id, f.a.id, (q) => {
      q.agent = "codex";
    });
    performQuest(f.q.id, f.a.id, f.h);
    assert.equal(readSpawn("t1")?.agent, "claude", "the only enabled harness, whoever posted the quest");
  } finally {
    if (before === undefined) delete process.env.WAIFU_HOME;
    else process.env.WAIFU_HOME = before;
  }
});
test("a killed launcher releases its transaction without a stale lock", async () => {
  post();
  const r = await node(
    `import {editBoard} from ${JSON.stringify(modulePath)};editBoard(b=>{b.quests=[];process.kill(process.pid,'SIGKILL')});`,
  );
  assert.notEqual(r.code, 0);
  assert.equal(readBoard().quests.length, 1);
  assert.equal(post().state, "open");
});

test("quest assignment honors explicit characters and validates selection before reserving", () => {
  const q = post();
  assert.throws(() => reserveQuest(q.id, q.revision, "unknown-character"), /Unknown quest character/);
  assert.equal(questById(q.id).state, "open");
  assert.equal(questById(q.id).attempts.length, 0);
  const chosen = reserveQuest(q.id, q.revision, "gilgamesh");
  assert.equal(attempt(chosen)?.character, "gilgamesh");
  const other = post();
  assert.throws(
    () => reserveQuest(other.id, other.revision, "random"),
    /Unknown quest character/,
    '"random" is resolved before the board is touched; the board takes ids only',
  );
});

test("quest posts require explicit bounded estimates and preserve unknown", () => {
  for (const value of [undefined, null, 0, 6, -1, 1.5, "", "3.5", "6", "maybe"]) {
    assert.throws(() => parseEstimate(value, "Effort"), /required/);
  }
  for (const value of [1, 2, 3, 4, 5]) assert.equal(parseEstimate(String(value), "Impact"), value);
  assert.equal(parseEstimate("unknown", "Impact"), "unknown");
  assert.throws(() => questCLI(["post", "--title", "Task", "--summary", "Something"]), /Effort is required/);
  const input = { title: "Task", summary: "Something", details: "", project: process.env.HOME!, agent: "claude", author: "mina" };
  assert.throws(() => postQuest(input as any), /Effort is required/);
  assert.throws(() => postQuest({ ...input, effort: 2 } as any), /Impact is required/);
  const q = postQuest({ ...input, effort: "unknown", impact: 5 });
  assert.equal(questById(q.id).effort, "unknown");
  assert.equal(questById(q.id).impact, 5);
  editBoard((b) => {
    delete (b.quests[0] as any).effort;
    delete (b.quests[0] as any).impact;
  });
  const old = boardSnapshot().quests[0];
  assert.equal(old.effort, "unknown");
  assert.equal(old.impact, "unknown");
});

test("a quest accepted as Random picks a character absent from its project; a named one is kept", () => {
  const q = post("/repo/alpha");
  const live = (rows: object[]) => new Herdr(() => ({ code: 0, stderr: "", stdout: JSON.stringify({ terminals: rows }) }));
  const others = ROSTER.filter((c) => c.id !== "phrongo");
  // everyone but phrongo works in this project; phrongo is busy elsewhere, so phrongo is the only one free here
  const cast = [
    ...others.map((c, i) => ({
      address: `t${i}`,
      state: "live",
      labels: { "companion.character": c.id, "companion.project": "/repo/alpha" },
    })),
    { address: "t99", state: "live", labels: { "companion.character": "phrongo", "companion.project": "/repo/beta" } },
  ];
  assert.equal(questCharacter(q.id, "random", live(cast)), "phrongo");
  assert.equal(questCharacter(q.id, "mina", live(cast)), "mina", "a named character is not second-guessed");
  const free = chooseCharacter([], {}).id;
  assert.ok(ROSTER.some((c) => c.id === free));
  const blind = questCharacter(q.id, "random", new Herdr(() => ({ code: 1, stdout: "", stderr: "core down" })));
  assert.ok(
    ROSTER.some((c) => c.id === blind),
    `no listing: still a fair pick, got ${JSON.stringify(blind)}`,
  );
});

test("edit amends an open or failed quest's text against the revision it saw", () => {
  const q = post();
  assert.throws(() => editQuest(q.id, q.revision, {}), /Nothing to change/);
  assert.throws(() => editQuest(q.id, q.revision + 1, { title: "New" }), /Quest changed/, "a stale revision is refused, not overwritten");
  const e = editQuest(q.id, q.revision, { title: "  Fix the other thing ", summary: "Sharper summary" });
  assert.deepEqual(
    [e.title, e.summary, e.details, e.revision],
    ["Fix the other thing", "Sharper summary", "Steps\n1. Open", q.revision + 1],
    "trimmed; untouched fields stay",
  );
  assert.equal(editQuest(q.id, e.revision, { details: "  " }).details, "", "empty details clear them");
  assert.throws(() => editQuest(q.id, e.revision + 1, { title: "x".repeat(101) }), /Title must contain 1–100/);
  assert.throws(() => editQuest(q.id, e.revision + 1, { summary: "" }), /Summary must contain/);
  const r = reserveQuest(q.id, e.revision + 1, ROSTER[0].id);
  assert.throws(
    () => editQuest(q.id, r.revision, { title: "Too late" }),
    /running quest cannot be edited/,
    "the running attempt already has its brief",
  );
  failQuest(q.id, attempt(r)!.id, "stopped");
  const failed = questById(q.id);
  assert.equal(
    editQuest(q.id, failed.revision, { title: "Retry with this" }).title,
    "Retry with this",
    "a failed quest can be sharpened before a restart",
  );
});

test("quest CLI: edit takes the quest, its revision and the fields to change", () => {
  const q = post();
  const file = join(mkdtempSync(join(tmpdir(), "quest-edit-")), "details.md");
  writeFileSync(file, "New steps\n1. Close");
  const e = questCLI(["edit", q.id, String(q.revision), "--title", "Renamed", "--details-file", file]) as any;
  assert.deepEqual([e.title, e.summary, e.details], ["Renamed", "Reproduce and fix the unrelated bug", "New steps\n1. Close"]);
  assert.equal((questCLI(["edit", q.id, String(e.revision), "--details", "Inline"]) as any).details, "Inline");
  assert.throws(() => questCLI(["edit", q.id, "x", "--title", "T"]), /Quest board/, "a revision is required");
  assert.throws(() => questCLI(["edit", q.id, String(e.revision + 1), "--colour", "red"]), /Quest board/, "unknown flags show the help");
  assert.throws(() => questCLI(["edit", q.id, String(e.revision + 1), "--details", "a", "--details-file", file]), /not both/);
  assert.match((questCLI(["help"]) as any).help, /waifu quest edit QUEST REVISION/);
});

test("quest CLI: delete takes a quest off the board against its revision (dismiss is the same)", () => {
  const q = post(),
    other = post();
  assert.throws(() => questCLI(["delete", q.id]), /Quest board/, "a revision is required");
  assert.throws(() => questCLI(["delete", q.id, String(q.revision + 1)]), /Quest changed/);
  assert.deepEqual(questCLI(["delete", q.id, String(q.revision)]), { dismissed: true });
  assert.throws(() => questById(q.id), /no longer on the board/);
  assert.deepEqual(questCLI(["dismiss", other.id, String(other.revision)]), { dismissed: true });
  assert.match((questCLI(["help"]) as any).help, /waifu quest delete QUEST REVISION/);
});

test("quest edit: a title is one line; from a companion terminal only its own project's quests change", () => {
  const repo = mkdtempSync(join(tmpdir(), "quest-proj-")),
    other = mkdtempSync(join(tmpdir(), "quest-other-"));
  spawnSync("git", ["-C", repo, "init", "-q"]);
  spawnSync("git", ["-C", repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "init"]);
  const mine = post(realpathSync(repo)),
    theirs = post(other);
  assert.equal(editQuest(mine.id, mine.revision, { title: "Fix\n  the\tbug" }).title, "Fix the bug");
  writeSpawn({ terminal: "t1", spawn: "s1", character: "mina", agent: "claude", cwd: repo, worktree: repo, ts: Date.now() });
  assert.equal((questCLI(["edit", mine.id, String(mine.revision + 1), "--summary", "Own project"]) as any).summary, "Own project");
  assert.throws(() => questCLI(["edit", theirs.id, String(theirs.revision), "--title", "Nope"]), /only its own project's quests/);
  assert.throws(() => questCLI(["delete", theirs.id, String(theirs.revision)]), /only its own project's quests/);
  assert.equal(questById(theirs.id).title, "Fix the thing", "untouched");
});

test("quest edit from a remote companion terminal is refused; a deleted quest says so", () => {
  const q = post();
  process.env.HC_TERMINAL_ID = "host/t3";
  assert.throws(() => questCLI(["edit", q.id, String(q.revision), "--title", "x"]), /local companion terminal/);
  assert.throws(() => questCLI(["delete", q.id, String(q.revision)]), /local companion terminal/);
  process.env.HC_TERMINAL_ID = "t1";
  dismissQuest(q.id, q.revision);
  assert.throws(() => editQuest(q.id, q.revision + 1, { title: "x" }), /no longer on the board/);
});

function ownRepo() {
  const repo = mkdtempSync(join(tmpdir(), "quest-take-"));
  spawnSync("git", ["-C", repo, "init", "-q"]);
  spawnSync("git", ["-C", repo, "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-q", "--allow-empty", "-m", "init"]);
  writeSpawn({ terminal: "t1", spawn: "s1", character: "mina", agent: "claude", cwd: repo, worktree: repo, ts: Date.now() });
  const live: HcTerminal = { address: "t1", state: "live", labels: { [LABEL.spawn]: "s1" } };
  return { repo, h: new Herdr((_cmd, args) => ({ code: 0, stderr: "", stdout: JSON.stringify(args[0] === "ls" ? [live] : live) })) };
}

test("quest take: a companion works a quest in its own session and reports it from there", () => {
  const { repo, h } = ownRepo();
  const q = post(realpathSync(repo));
  const took = takeFromSession(q.id, q.revision, h);
  const a = attempt(questById(q.id))!;
  assert.equal(took.state, "active");
  assert.deepEqual([a.terminal, a.spawn, a.character, a.claimed, a.worktree], ["t1", "s1", "mina", true, repo]);
  assert.equal(took.complete, `waifu quest complete ${q.id} ${a.id} --note-file FILE [--url PULL_REQUEST_URL]`);
  assert.equal(boardSnapshot(h).quests[0].state, "active", "no launch gate, and the session is live: it stays active");
  assert.equal(reportQuest(q.id, a.id, "Fixed and verified", true, h).state, "completed");
  assert.deepEqual(
    boardSnapshot(h).completed.map((c) => [c.character, c.count]),
    [["mina", 1]],
    "it counts for the leaderboard",
  );
});

test("quest take is refused remotely, for another project and when already running; accept keeps to the project too", () => {
  const { repo, h } = ownRepo();
  const mine = post(realpathSync(repo)),
    theirs = post(mkdtempSync(join(tmpdir(), "quest-other-")));
  assert.throws(() => takeFromSession(theirs.id, theirs.revision, h), /only its own project's quests/);
  assert.throws(() => questCLI(["accept", theirs.id, String(theirs.revision)]), /only its own project's quests/);
  assert.throws(() => questCLI(["take", mine.id]), /Quest board/, "a revision is required");
  takeFromSession(mine.id, mine.revision, h);
  assert.throws(() => takeFromSession(mine.id, questById(mine.id).revision, h), /already accepted/);
  process.env.HC_TERMINAL_ID = "host/t3";
  assert.throws(() => takeFromSession(mine.id, questById(mine.id).revision, h), /local companion terminal/);
});

test("the board holds 500 quests; from 450 the list asks for room, and a full board says how to make it", () => {
  const first = post();
  const fill = (n: number) =>
    editBoard((b) => {
      for (let i = 0; i < n; i++) b.quests.push({ ...first, id: `filler-${b.quests.length}`, attempts: [] });
    });
  fill(448);
  assert.equal(boardSnapshot().cleanup, "", "449 quests: nothing to say");
  fill(1);
  assert.match(boardSnapshot().cleanup, /holds 450 of 500 quests\. Make room: delete completed quests first/);
  fill(50);
  assert.throws(
    () => post(),
    /quest board is full \(500 quests\)\. Make room: .*Never delete a quest that is starting or active\. Then post again\./,
  );
  // A dismissed quest is off the board: it makes room.
  dismissQuest(first.id, first.revision);
  assert.equal(post().title, "Fix the thing");
});
