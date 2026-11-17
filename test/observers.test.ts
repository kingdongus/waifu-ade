import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdtempSync, mkdirSync, writeFileSync, readFileSync, appendFileSync, statSync, renameSync, rmSync, realpathSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { writeSpawn, appendItems } from "../src/store.ts";
import { ObserverCache } from "../src/observer-cache.ts";
import { workspaceDisplay } from "../src/workspace-observer.ts";
import { codexVitalReport, codexVitalsFromReport } from "../src/vitals.ts";

const jsonl = (rows: unknown[]) => rows.map((r) => JSON.stringify(r)).join("\n") + "\n";
const source = resolve(import.meta.dirname, "../src/subagents.ts");

test("observer cache survives helper exits, skips idle transcript reads, and follows append/replacement/removal", () => {
  const scratch = mkdtempSync(join(tmpdir(), "observer-poll-")),
    state = join(scratch, "state"),
    codex = join(scratch, "codex"),
    dir = join(codex, "sessions", "2026", "11", "08");
  const saved = process.env.COMPANION_STATE_DIR;
  process.env.COMPANION_STATE_DIR = state;
  try {
    mkdirSync(dir, { recursive: true });
    const start = Date.parse("2026-11-08T00:00:00Z"),
      ts = new Date(start).toISOString();
    writeSpawn({ terminal: "t1", character: "mina", agent: "codex", spawn: "s", cwd: "/repo", ts: start });
    appendItems("t1", "s", [
      {
        v: 2,
        kind: "say",
        id: "answer",
        turn: "root-turn",
        text: "Hi",
        parts: [],
        ts: start,
        terminal: "t1",
        character: "mina",
        agent: "codex",
        spawn: "s",
      },
    ]);
    const root = join(dir, "rollout-root.jsonl"),
      child = join(dir, "rollout-child.jsonl");
    const meta = (id: string, extra = {}) => ({ type: "session_meta", payload: { id, cwd: "/repo", timestamp: ts, ...extra } });
    const event = (type: string) => ({ type: "event_msg", timestamp: ts, payload: { type } });
    const usage = (used: number) => ({
      type: "event_msg",
      timestamp: ts,
      payload: { type: "token_count", info: { model_context_window: 100, last_token_usage: { total_tokens: used } } },
    });
    const plan = (id: string, status: string) => [
      {
        type: "response_item",
        payload: {
          type: "function_call",
          name: "update_plan",
          call_id: id,
          arguments: JSON.stringify({ plan: [{ step: "Public task", status }] }),
        },
      },
      { type: "response_item", payload: { type: "function_call_output", call_id: id, output: "Plan updated" } },
    ];
    const privateText = "PRIVATE_REASONING_MUST_NOT_BE_CACHED_".repeat(150);
    const padding = jsonl(Array.from({ length: 50 }, () => ({ type: "response_item", payload: { type: "reasoning", text: privateText } })));
    writeFileSync(
      root,
      jsonl([meta("root"), { type: "turn_context", payload: { turn_id: "root-turn" } }, usage(10), ...plan("first", "in_progress")]) +
        padding,
    );
    writeFileSync(
      child,
      jsonl([meta("child", { thread_source: "subagent", parent_thread_id: "root", agent_nickname: "Scout" }), event("task_started")]),
    );
    for (let i = 0; i < 12; i++)
      writeFileSync(join(dir, `rollout-unrelated-${i}.jsonl`), jsonl([meta(`other-${i}`, { cwd: "/unrelated" })]) + padding);
    const worker = join(scratch, "poll.mjs");
    writeFileSync(
      worker,
      `
import fs from 'node:fs';import {syncBuiltinESMExports} from 'node:module';
let bytes=0;const fds=new Set();const open=fs.openSync,read=fs.readSync,file=fs.readFileSync;
fs.openSync=function(path,...args){const fd=open.call(this,path,...args);if(String(path).includes('/rollout-'))fds.add(fd);return fd;};
const close=fs.closeSync;fs.closeSync=function(fd){fds.delete(fd);return close.call(this,fd);};
fs.readSync=function(fd,...args){const n=read.call(this,fd,...args);if(fds.has(fd))bytes+=n;return n;};
fs.readFileSync=function(path,...args){const data=file.call(this,path,...args);if(String(path).includes('/rollout-'))bytes+=Buffer.byteLength(data);return data;};
syncBuiltinESMExports();const {subagentSnapshot}=await import(${JSON.stringify(pathToFileURL(source).href)});
const rows=subagentSnapshot();console.log(JSON.stringify({bytes,rows}));
`,
    );
    const poll = () => {
      const r = spawnSync(process.execPath, ["--disable-warning=ExperimentalWarning", worker], {
        encoding: "utf8",
        env: { ...process.env, COMPANION_STATE_DIR: state, CODEX_HOME: codex },
      });
      assert.equal(r.status, 0, r.stderr);
      return JSON.parse(r.stdout);
    };
    const cold = poll(),
      cacheFile = join(state, "observer-cache", "subagents.json"),
      written = statSync(cacheFile).mtimeMs;
    assert.ok(cold.bytes > 1024 * 1024);
    assert.equal(cold.rows[0].children[0].state, "running");
    assert.equal(cold.rows[0].quests[0].status, "in_progress");
    assert.equal(cold.rows[0].vitals.mana.remaining, 90);
    const warm = poll();
    assert.equal(warm.bytes, 0, "new observer process reads no unchanged transcripts");
    assert.deepEqual(warm.rows, cold.rows);
    assert.equal(statSync(cacheFile).mtimeMs, written, "idle observation does not rewrite the cache");
    assert.ok(!readFileSync(cacheFile, "utf8").includes("PRIVATE_REASONING"));
    appendFileSync(child, jsonl([event("task_complete")]));
    appendFileSync(root, jsonl([usage(60), ...plan("second", "completed")]));
    const changed = poll();
    assert.equal(changed.rows[0].children[0].state, "done");
    assert.equal(changed.rows[0].vitals.mana.remaining, 40);
    assert.equal(changed.rows[0].quests[0].status, "completed");
    assert.ok(changed.bytes < cold.bytes / 2, "unrelated history is not reread when a root changes");
    const replacement = child + ".replacement";
    writeFileSync(replacement, jsonl([meta("child", { thread_source: "subagent", parent_thread_id: "root" }), event("turn_aborted")]));
    renameSync(replacement, child);
    assert.equal(poll().rows[0].children[0].state, "interrupted");
    rmSync(child);
    assert.deepEqual(poll().rows[0].children, []);
    writeFileSync(root, jsonl([meta("replacement"), { type: "turn_context", payload: { turn_id: "root-turn" } }, usage(5)]));
    const truncated = poll();
    assert.equal(truncated.rows[0].quests, null);
    assert.equal(truncated.rows[0].vitals.mana.remaining, 95);
  } finally {
    if (saved === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = saved;
    rmSync(scratch, { recursive: true, force: true });
  }
});

test("cached provider reports expire session quota and fall back to the remaining weekly window", () => {
  const report = codexVitalReport(
    jsonl([
      {
        type: "event_msg",
        timestamp: "2026-11-08T00:00:00Z",
        payload: {
          type: "token_count",
          rate_limits: {
            primary: { used_percent: 80, window_minutes: 300, resets_at: 2000 },
            secondary: { used_percent: 25, window_minutes: 10080, resets_at: 5000 },
          },
        },
      },
    ]),
  );
  assert.equal(codexVitalsFromReport(report, 1000000)?.health?.remaining, 20);
  assert.equal(codexVitalsFromReport(report, 2000000)?.health?.remaining, 75);
  assert.equal(codexVitalsFromReport(report, 5000000)?.health, null);
});

test("workspace display cache preserves Git identities and expires without affecting fresh checks", () => {
  const scratch = realpathSync(mkdtempSync(join(tmpdir(), "workspace-observer-"))),
    root = join(scratch, "repo"),
    saved = process.env.COMPANION_STATE_DIR;
  process.env.COMPANION_STATE_DIR = join(scratch, "state");
  mkdirSync(root);
  const git = (path: string, ...args: string[]) => {
    const r = spawnSync("git", ["-C", path, ...args], { encoding: "utf8" });
    assert.equal(r.status, 0, r.stderr);
    return r.stdout.trim();
  };
  const observe = (path: string, time = 10000) => {
    const cache = new ObserverCache("workspaces-test");
    const value = workspaceDisplay(path, cache, time);
    cache.flush();
    return value;
  };
  try {
    git(root, "init", "-b", "main");
    assert.deepEqual(
      observe(root),
      { cwd: root, project: root, worktree: root, branch: "main" },
      "an unborn repository still appears for non-isolated companions",
    );
    git(root, "-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "--allow-empty", "-m", "Initial");
    mkdirSync(join(root, "sub"));
    const first = observe(root);
    assert.equal(first.project, root);
    assert.equal(first.worktree, root);
    assert.equal(first.branch, "main");
    assert.equal(observe(join(root, "sub")).worktree, root);
    const linked = join(scratch, "linked");
    git(root, "worktree", "add", "-b", "side", linked);
    assert.deepEqual(observe(linked), { cwd: linked, project: root, worktree: linked, branch: "side" });
    git(linked, "checkout", "--detach");
    assert.equal(observe(linked, 40000).branch, git(linked, "rev-parse", "--short", "HEAD"));
    git(root, "branch", "-m", "renamed");
    observe(root, 40000);
    git(root, "branch", "-m", "next");
    assert.equal(observe(root, 45000).branch, "renamed");
    assert.equal(observe(root, 70000).branch, "next");
    const loose = join(scratch, "loose");
    mkdirSync(loose);
    assert.deepEqual(observe(loose), { cwd: loose });
    const moved = loose + "-moved";
    renameSync(loose, moved);
    assert.throws(() => observe(loose));
    assert.deepEqual(observe(moved), { cwd: moved });
    const bare = join(scratch, "bare");
    mkdirSync(bare);
    git(bare, "init", "--bare");
    assert.deepEqual(observe(bare), { cwd: bare });
    const unavailable = new ObserverCache("workspace-unavailable"),
      originalPath = process.env.PATH;
    try {
      process.env.PATH = join(scratch, "no-programs");
      assert.throws(() => workspaceDisplay(root, unavailable, 10000), /inspection failed/);
    } finally {
      if (originalPath === undefined) delete process.env.PATH;
      else process.env.PATH = originalPath;
    }
    assert.equal(
      workspaceDisplay(root, unavailable, 10000).branch,
      "next",
      "a failed Git launch must not cache the repository as a plain folder",
    );
    git(root, "config", "core.bare", "true");
    assert.deepEqual(
      observe(root, 100000),
      { cwd: root, project: root, worktree: root, branch: "next" },
      "a checkout flagged bare keeps its project and branch",
    );
    assert.equal(observe(join(root, "sub"), 100000).worktree, root);
  } finally {
    if (saved === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = saved;
    rmSync(scratch, { recursive: true, force: true });
  }
});
