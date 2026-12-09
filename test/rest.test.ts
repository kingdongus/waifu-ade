import { test } from "node:test";
import { DatabaseSync } from "node:sqlite";
import { execFileSync } from "node:child_process";
import { installActionHelpers } from "../src/commands.ts";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, rmSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { restPreview, restCompanion, resumeArgs, freshArgs } from "../src/rest.ts";
import { ensureStateDirs, writeSpawn, updateItems, readItems, recordSession, readSpawn } from "../src/store.ts";
import { postQuest, takeQuest, attempt, questById, failQuest } from "../src/quest-board.ts";
import { Herdr } from "../src/herdr.ts";
import { ROSTER } from "../src/roster/characters.ts";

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
    label: (t: string, l: any) => {
      terminals[t].labels = l;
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
