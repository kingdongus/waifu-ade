import { test } from "node:test";
import { DatabaseSync } from "node:sqlite";
import { execFileSync } from "node:child_process";
import { installActionHelpers } from "../src/commands.ts";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { restPreview, restCompanion, resumeArgs, freshArgs, settleTakenOver } from "../src/rest.ts";
import { ensureStateDirs, writeSpawn, updateItems, readItems, recordSession, readSpawn } from "../src/store.ts";
import { postQuest, takeQuest, attempt, questById, failQuest } from "../src/quest-board.ts";
import { Herdr } from "../src/herdr.ts";
import { ROSTER } from "../src/roster/characters.ts";

/** A routine as the app saves it, so the CLI's validation of routines.json accepts it. */
const savedRoutine = (id: string, terminal: string, spawn: string, spawn_new = false) => ({
  id,
  name: id,
  text: "Do it",
  project: "/p",
  character: "",
  at: "09:00",
  cron: "",
  days: 31,
  enabled: true,
  created: 1,
  terminal,
  spawn,
  spawn_new,
});

function fixture(run: (ctx: any) => void) {
  const root = mkdtempSync(join(tmpdir(), "waifu-rest-")),
    env = { ...process.env };
  Object.assign(process.env, {
    HOME: root,
    COMPANION_STATE_DIR: join(root, "state"),
    WAIFU_HOME: join(root, "home"),
    CLAUDE_CONFIG_DIR: join(root, "claude"),
    CODEX_HOME: join(root, "codex"),
  });
  mkdirSync(join(root, "bin"));
  mkdirSync(join(root, "worktree"));
  process.env.PATH = join(root, "bin") + ":" + env.PATH;
  for (const a of ["claude", "codex", "opencode"]) writeFileSync(join(root, "bin", a), "#!/bin/sh\nexit 0\n", { mode: 0o700 });
  const labels = {
    "companion.character": ROSTER[0].id,
    "companion.spawn": "original",
    "companion.agent": "claude",
    "companion.project": root,
    "companion.worktree": join(root, "worktree"),
  };
  const terminals: any = { t1: { address: "t1", state: "live", labels, status: { state: "idle" } } };
  const calls: any[] = [];
  const h = {
    terminal: (t: string) => terminals[t],
    stop: (t: string) => {
      calls.push(["stop", t]);
      terminals[t].state = "finished";
    },
    start: (args: string[], cwd: string) => {
      calls.push(["start", args, cwd]);
      terminals.t2 = { address: "t2", state: "live", labels: {}, status: { state: "idle" } };
      return { terminal: "t2" };
    },
    // As hc does: labels merge, and an empty value removes one.
    label: (t: string, l: any) => {
      const merged = { ...terminals[t].labels, ...l };
      terminals[t].labels = Object.fromEntries(Object.entries(merged).filter(([, v]) => v !== ""));
    },
  } as unknown as Herdr;
  ensureStateDirs();
  writeSpawn({
    terminal: "t1",
    spawn: "original",
    agent: "claude",
    character: ROSTER[0].id,
    cwd: join(root, "worktree"),
    ts: Date.now(),
    sessionId: "12345678-abcd-1234-abcd-123456789012",
    extra: ["--model", "sonnet"],
  });
  updateItems("t1", "original", () => [
    {
      v: 2,
      id: "message",
      kind: "say",
      ts: Date.now(),
      terminal: "t1",
      spawn: "original",
      agent: "claude",
      character: ROSTER[0].id,
      text: "Keep the draft.",
      parts: [],
    },
  ]);
  writeFileSync(join(root, "worktree", "unsaved.txt"), "uncommitted work");
  try {
    run({ root, h, terminals, calls });
  } finally {
    process.env = env;
    rmSync(root, { recursive: true, force: true });
  }
}

test("handoff captures repository facts and unsent context, and rejects changed work", () =>
  fixture(({ root, h, calls }: any) => {
    const cwd = join(root, "worktree");
    const git = (...args: string[]) => execFileSync("git", ["-C", cwd, ...args], { encoding: "utf8" }).trim();
    git("init", "-b", "main");
    git("add", "unsaved.txt");
    git("-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "-m", "initial");
    const head = git("rev-parse", "HEAD");
    writeFileSync(join(cwd, "unsaved.txt"), "first pending edit");
    mkdirSync(join(root, "home"), { recursive: true });
    const db = new DatabaseSync(join(root, "home", "chat-pins.sqlite3"));
    db.exec("CREATE TABLE drafts(actor TEXT,session TEXT,payload TEXT)");
    db.prepare("INSERT INTO drafts VALUES (?,?,?)").run(
      "mina",
      "original",
      JSON.stringify({ terminal: "t1", spawn: "original", queue_paused: true, queue: [{ text: "Do not lose this follow-up" }] }),
    );
    db.close();
    const preview = restPreview("t1", "original", h);
    assert.match(preview.brief, /Branch: main/);
    assert.ok(preview.brief.includes(head));
    assert.match(preview.brief, /unsaved.txt/);
    assert.match(preview.brief, /Do not lose this follow-up/);
    assert.match(preview.brief, /NOT delivered instructions/);
    assert.match(preview.brief, /not tied to a verified commit/);
    assert.ok(preview.brief.length <= 20000);
    writeFileSync(join(cwd, "unsaved.txt"), "different pending edit, same status");
    assert.notEqual(restPreview("t1", "original", h).token, preview.token);
    assert.throws(
      () => restCompanion("t1", "original", { agent: "codex", mode: "handoff", token: preview.token, brief: preview.brief }, h),
      /changed/,
    );
    assert.equal(calls.length, 0);
  }));

test("resume exact conversation, preserve worktree/history, rebind quest and reject stale supervisor failure", () =>
  fixture(({ root, h, calls }: any) => {
    let q = postQuest({
      title: "Feature",
      summary: "Keep it",
      details: "Work",
      project: root,
      agent: "claude",
      author: "user",
      effort: 1,
      impact: 1,
    });
    q = takeQuest(q.id, q.revision, { terminal: "t1", spawn: "original", character: ROSTER[0].id, worktree: join(root, "worktree") });
    const token = attempt(q)!.id;
    const p = restPreview("t1", "original", h);
    assert.equal(p.quests, 1);
    assert.equal(p.ready, true);
    const r = restCompanion("t1", "original", { agent: "claude", mode: "resume", token: p.token }, h);
    assert.equal(r.terminal, "t2");
    assert.deepEqual(calls[0], ["stop", "t1"]);
    assert.ok(calls[1][1].includes("--resume"));
    assert.ok(calls[1][1].includes(p.session));
    assert.equal(readSpawn("t2")!.sessionId, p.session);
    assert.equal(readItems("t2")[0].text, "Keep the draft.");
    assert.equal(readFileSync(join(root, "worktree", "unsaved.txt"), "utf8"), "uncommitted work");
    assert.equal(attempt(questById(q.id))!.terminal, "t2");
    failQuest(q.id, token, "Old supervisor exited", { terminal: "t1", spawn: "original" });
    assert.equal(questById(q.id).state, "active");
  }));

test("a rest after a restart takes its routines, children and posted quests along, and unmarks the old terminal", () =>
  fixture(({ root, h, terminals, calls }: any) => {
    terminals.t1.state = "finished"; // stopped_by_restart: nothing to stop
    terminals.t3 = { address: "t3", state: "live", labels: { "companion.spawn": "kid", "companion.parent": "t1:original" } };
    writeSpawn({
      terminal: "t3",
      spawn: "kid",
      agent: "claude",
      character: ROSTER[1].id,
      cwd: join(root, "worktree"),
      ts: Date.now(),
      parent: { terminal: "t1", spawn: "original" },
    });
    const routine = (id: string, terminal: string, spawn: string, spawn_new = false) => savedRoutine(id, terminal, spawn, spawn_new);
    mkdirSync(process.env.WAIFU_HOME!, { recursive: true });
    const file = join(process.env.WAIFU_HOME!, "routines.json");
    writeFileSync(
      file,
      JSON.stringify({
        routines: [
          routine("mine", "t1", "original"),
          routine("older-self", "t1", "before"),
          routine("new-each-run", "t1", "original", true),
        ],
      }),
    );
    const q = postQuest({
      title: "Posted by her",
      summary: "s",
      details: "d",
      project: root,
      agent: "claude",
      author: "companion",
      effort: 1,
      impact: 1,
      parent: { terminal: "t1", spawn: "original" },
    });
    const p = restPreview("t1", "original", h);
    assert.equal(p.ready, true);
    const r = restCompanion("t1", "original", { agent: "claude", mode: "resume", token: p.token }, h);
    assert.ok(!calls.some((c: any[]) => c[0] === "stop"));
    const to = { terminal: r.terminal, spawn: r.spawn };
    const routines = JSON.parse(readFileSync(file, "utf8")).routines;
    assert.deepEqual([routines[0].terminal, routines[0].spawn], [to.terminal, to.spawn]);
    assert.deepEqual([routines[1].terminal, routines[1].spawn], ["t1", "before"], "another session of that terminal stays");
    assert.deepEqual([routines[2].terminal, routines[2].spawn], ["t1", "original"], "new-waifu routines name no session");
    assert.deepEqual(readSpawn("t3")!.parent, to);
    assert.equal(terminals.t3.labels["companion.parent"], `${to.terminal}:${to.spawn}`);
    assert.deepEqual(questById(q.id).parent, to);
    assert.equal(terminals.t1.labels["companion.rested"], `${to.terminal}:${to.spawn}`, "the old terminal names who took over");
    assert.equal(terminals.t1.labels["companion.character"], ROSTER[0].id, "and keeps her labels, so her chats move instead of closing");
    assert.equal(terminals[r.terminal].labels["companion.character"], ROSTER[0].id);
  }));

test("busy, changed identity, stale preview and unreviewed switch never stop a companion", () =>
  fixture(({ h, terminals, calls }: any) => {
    const p = restPreview("t1", "original", h);
    assert.throws(() => restCompanion("t1", "wrong", { agent: "claude", mode: "resume", token: p.token }, h), /changed/);
    assert.throws(() => restCompanion("t1", "original", { agent: "codex", mode: "resume", token: p.token }, h), /handoff/);
    assert.throws(() => restCompanion("t1", "original", { agent: "codex", mode: "handoff", token: p.token }, h), /Review/);
    terminals.t1.status.state = "working";
    assert.equal(restPreview("t1", "original", h).ready, false);
    assert.throws(() => restCompanion("t1", "original", { agent: "claude", mode: "resume", token: p.token }, h), /finish/);
    terminals.t1.status.state = "idle";
    recordSession("t1", "original", "new-session-id");
    assert.throws(() => restCompanion("t1", "original", { agent: "claude", mode: "resume", token: p.token }, h), /changed/);
    assert.equal(calls.length, 0);
  }));

test("rest recognizes an interrupted Claude child even if its stop hook was missed", () =>
  fixture(({ root, h, terminals }) => {
    const rec = readSpawn("t1")!;
    const file = join(root, rec.sessionId + ".jsonl");
    const dir = join(root, rec.sessionId!, "subagents");
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(root, "state/quests/t1.json"), JSON.stringify({ spawn: rec.spawn, file }));
    const hooks = join(root, "state/subagents/t1.json");
    const child = { id: "child", state: "running", name: "Agent" };
    writeFileSync(hooks, JSON.stringify({ spawn: rec.spawn, children: [child] }));
    const ready = () => restPreview("t1", rec.spawn, h).ready;
    assert.equal(ready(), false);
    const last = {
      type: "user",
      message: { role: "user", content: [{ type: "text", text: "[Request interrupted by user]" }] },
      isSidechain: true,
      timestamp: new Date(rec.ts + 1000).toISOString(),
      agentId: child.id,
      sessionId: rec.sessionId,
    };
    const log = join(dir, "agent-child.jsonl");
    writeFileSync(log, JSON.stringify(last) + "\n");
    assert.equal(ready(), true);
    terminals.t1.records = { child: { state: "working" } };
    assert.equal(ready(), false);
    terminals.t1.records = {};
    writeFileSync(log, JSON.stringify(last) + '\n{"type":"assistant"}\n');
    assert.equal(ready(), false);
    writeFileSync(log, JSON.stringify(last) + "\n");
    writeFileSync(hooks, JSON.stringify({ spawn: rec.spawn, children: [{ ...child, startedAt: rec.ts + 2000 }] }));
    assert.equal(ready(), false);
  }));

test("switch harness uses only the reviewed handoff and keeps old chat", () =>
  fixture(({ h, calls }: any) => {
    const p = restPreview("t1", "original", h);
    restCompanion("t1", "original", { agent: "opencode", mode: "handoff", token: p.token, brief: "Continue the reviewed plan." }, h);
    assert.equal(readSpawn("t2")!.agent, "opencode");
    assert.equal(readSpawn("t2")!.sessionId, undefined);
    assert.ok(calls[1][1].includes("--prompt"));
    assert.ok(calls[1][1].some((a: string) => a.includes("Continue the reviewed plan.")));
    assert.ok(!calls[1][1].includes("--resume"));
    assert.ok(!calls[1][1].includes("sonnet"));
    assert.equal(readItems("t1")[0].text, "Keep the draft.");
  }));

test("failed start retains original transcript and files for retry", () =>
  fixture(({ root, h }: any) => {
    const p = restPreview("t1", "original", h);
    h.start = () => {
      throw new Error("launch failed");
    };
    assert.throws(() => restCompanion("t1", "original", { agent: "claude", mode: "resume", token: p.token }, h), /retained/);
    assert.equal(readItems("t1").length, 1);
    assert.equal(readSpawn("t1")!.spawn, "original");
    assert.equal(readFileSync(join(root, "worktree", "unsaved.txt"), "utf8"), "uncommitted work");
    assert.equal(restPreview("t1", "original", h).ready, true);
  }));

test("a harness that exits at startup leaves routines and labels on the old session for a retry", () =>
  fixture(({ h, terminals }: any) => {
    mkdirSync(process.env.WAIFU_HOME!, { recursive: true });
    const file = join(process.env.WAIFU_HOME!, "routines.json");
    writeFileSync(file, JSON.stringify({ routines: [savedRoutine("mine", "t1", "original")] }));
    const p = restPreview("t1", "original", h);
    h.start = () => {
      terminals.t2 = { address: "t2", state: "finished", labels: {}, status: null };
      return { terminal: "t2" };
    };
    assert.throws(() => restCompanion("t1", "original", { agent: "claude", mode: "resume", token: p.token }, h), /exited during startup/);
    assert.equal(JSON.parse(readFileSync(file, "utf8")).routines[0].terminal, "t1");
    assert.equal(terminals.t1.labels["companion.spawn"], "original");
    assert.equal(terminals.t1.labels["companion.rested"], undefined);
  }));

test("a conversation a live waifu already holds is not resumed a second time", () =>
  fixture(({ root, h, terminals }: any) => {
    terminals.t1.state = "finished";
    terminals.t5 = { address: "t5", state: "live", labels: { "companion.spawn": "took-over" } };
    writeSpawn({
      terminal: "t5",
      spawn: "took-over",
      agent: "claude",
      character: ROSTER[0].id,
      cwd: join(root, "worktree"),
      ts: Date.now(),
      sessionId: "12345678-abcd-1234-abcd-123456789012",
    });
    const p = restPreview("t1", "original", h);
    assert.equal(p.ready, false);
    assert.match(p.reason, /already open in t5/);
    assert.equal(terminals.t1.labels["companion.rested"], undefined, "a preview changes nothing");
    assert.throws(() => restCompanion("t1", "original", { agent: "claude", mode: "resume", token: p.token }, h), /already open in t5/);
    // Settling hands what names the old session to the one holding its conversation, and marks it replaced.
    terminals.t6 = { address: "t6", state: "live", labels: { "companion.spawn": "kid", "companion.parent": "t1:original" } };
    writeSpawn({
      terminal: "t6",
      spawn: "kid",
      agent: "claude",
      character: ROSTER[1].id,
      cwd: root,
      ts: 1,
      parent: { terminal: "t1", spawn: "original" },
    });
    mkdirSync(process.env.WAIFU_HOME!, { recursive: true });
    const file = join(process.env.WAIFU_HOME!, "routines.json");
    writeFileSync(file, JSON.stringify({ routines: [savedRoutine("mine", "t1", "original")] }));
    let q = postQuest({ title: "Hers", summary: "s", details: "d", project: root, agent: "claude", author: "user", effort: 1, impact: 1 });
    q = takeQuest(q.id, q.revision, { terminal: "t1", spawn: "original", character: ROSTER[0].id, worktree: join(root, "worktree") });
    writeSpawn({ ...readSpawn("t1")!, parent: { terminal: "t0", spawn: "root" } });
    const r = settleTakenOver("t1", "original", h);
    assert.deepEqual(readSpawn("t5")!.parent, { terminal: "t0", spawn: "root" });
    assert.equal(terminals.t5.labels["companion.parent"], "t0:root");
    const a = attempt(questById(q.id))!;
    assert.deepEqual(
      [a.terminal, a.spawn, a.gatePid, a.pid, a.worktree],
      ["t5", "took-over", undefined, undefined, join(root, "worktree")],
    );
    assert.deepEqual([r.terminal, r.spawn], ["t5", "took-over"]);
    assert.deepEqual(JSON.parse(readFileSync(file, "utf8")).routines[0].terminal, "t5");
    assert.deepEqual(readSpawn("t6")!.parent, { terminal: "t5", spawn: "took-over" });
    assert.equal(terminals.t6.labels["companion.parent"], "t5:took-over");
    assert.equal(terminals.t1.labels["companion.rested"], "t5:took-over");
  }));

test("only a stopped session someone else took over can be settled", () =>
  fixture(({ h, terminals }: any) => {
    assert.throws(() => settleTakenOver("t1", "original", h), /Only a stopped session/);
    terminals.t1.state = "finished";
    assert.throws(() => settleTakenOver("t1", "original", h), /No live waifu holds/);
    // Held in another folder: its quests belong to this worktree, so nothing moves.
    terminals.t5 = { address: "t5", state: "live", labels: { "companion.spawn": "elsewhere" } };
    writeSpawn({
      terminal: "t5",
      spawn: "elsewhere",
      agent: "claude",
      character: ROSTER[0].id,
      cwd: "/somewhere/else",
      ts: 1,
      sessionId: readSpawn("t1")!.sessionId,
    });
    assert.throws(() => settleTakenOver("t1", "original", h), /in another folder/);
    assert.equal(terminals.t1.labels["companion.rested"], undefined);
    // Held in her folder, with a routines file the CLI cannot read: the rest still moves, and says so.
    const own = readSpawn("t1")!;
    writeSpawn({ ...readSpawn("t5")!, cwd: own.cwd, worktree: own.worktree });
    mkdirSync(process.env.WAIFU_HOME!, { recursive: true });
    writeFileSync(join(process.env.WAIFU_HOME!, "routines.json"), JSON.stringify({ routines: [{ id: "broken" }] }));
    const r = settleTakenOver("t1", "original", h);
    assert.match(r.warnings.join(), /routines stayed on the old session/);
    assert.equal(terminals.t1.labels["companion.rested"], undefined);
    // Once the file reads again, settling again finishes the job.
    writeFileSync(join(process.env.WAIFU_HOME!, "routines.json"), JSON.stringify({ routines: [savedRoutine("mine", "t1", "original")] }));
    assert.deepEqual(settleTakenOver("t1", "original", h).warnings, []);
    assert.equal(JSON.parse(readFileSync(join(process.env.WAIFU_HOME!, "routines.json"), "utf8")).routines[0].terminal, "t5");
    assert.equal(terminals.t1.labels["companion.rested"], "t5:elsewhere");
  }));

test("resume selectors are exact and repeated rests retain model/config without nested resume", () => {
  assert.deepEqual(resumeArgs("codex", "12345678"), ["resume", "12345678"]);
  assert.deepEqual(resumeArgs("opencode", "ses_12345678"), ["--session", "ses_12345678"]);
  assert.throws(() => resumeArgs("claude", "--continue"));
  assert.deepEqual(freshArgs(["-c", 'model="x"', "resume", "12345678"]), ["-c", 'model="x"']);
  assert.deepEqual(freshArgs(["--model", "sonnet", "--resume", "12345678"], "claude"), ["--model", "sonnet"]);
  assert.deepEqual(freshArgs(["-c", "--session", "ses_12345678"], "opencode"), []);
});

test("a rest gate cannot start its harness before identity and history are ready", async () => {
  const { spawn } = await import("node:child_process");
  const { existsSync } = await import("node:fs");
  const root = mkdtempSync(join(tmpdir(), "waifu-rest-gate-")),
    ready = join(root, "ready"),
    ran = join(root, "ran");
  const child = spawn("/bin/sh", [
    new URL("../bin/companion-rest-gate", import.meta.url).pathname,
    ready,
    process.execPath,
    "-e",
    `require('fs').writeFileSync(process.argv[1], process.argv[2])`,
    ran,
    "literal $HOME; \n data",
  ]);
  try {
    await new Promise((r) => setTimeout(r, 180));
    assert.equal(existsSync(ran), false);
    const done = new Promise<number | null>((resolve, reject) => {
      child.on("exit", resolve);
      child.on("error", reject);
    });
    writeFileSync(ready, "ready");
    assert.equal(await done, 0);
    assert.equal(readFileSync(ran, "utf8"), "literal $HOME; \n data");
    assert.equal(existsSync(ready), false);
  } finally {
    child.kill();
    rmSync(root, { recursive: true, force: true });
  }
});

test("installed inn helper previews from outside the checkout", () =>
  fixture(({ root, terminals }) => {
    const helpers = join(root, "helpers");
    mkdirSync(helpers);
    installActionHelpers(helpers);
    writeFileSync(join(root, "bin/hc"), `#!/bin/sh\ncat <<'JSON'\n${JSON.stringify(terminals.t1)}\nJSON\n`, { mode: 0o700 });
    const result = execFileSync(join(helpers, "companion-rest"), ["preview", "t1", "original"], { cwd: root, encoding: "utf8" });
    const preview = JSON.parse(result);
    assert.equal(preview.cwd, join(root, "worktree"));
    assert.equal(preview.ready, true);
  }));
