import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { reduceEpisode, type EpisodeFeed } from "../src/episodes.ts";
import { endedEpisode } from "../src/codex-progress.ts";
import { writeSpawn, recordEpisode } from "../src/store.ts";
import { paths } from "../src/paths.ts";
import { applyTap } from "../src/tap.ts";
import { claude } from "../src/adapters/claude.ts";
import { opencode } from "../src/adapters/opencode.ts";

test("episode identity survives pauses, duplicate hooks, old callbacks and terminal reuse", () => {
  let f = reduceEpisode(null, "spawn", { id: "a", state: "working" }, 100);
  f = reduceEpisode(f, "spawn", { state: "needs_input" }, 200);
  f = reduceEpisode(f, "spawn", { state: "working" }, 300);
  assert.deepEqual(
    f.episodes.map((e) => [e.id, e.started]),
    [["a", 100]],
  );
  f = reduceEpisode(f, "spawn", { state: "succeeded" }, 400);
  const ended = structuredClone(f);
  f = reduceEpisode(f, "spawn", { id: "a", state: "working" }, 500);
  assert.deepEqual(f, ended, "a repeated prompt cannot reopen a completed episode");
  f = reduceEpisode(f, "spawn", { id: "b", state: "working" }, 600);
  f = reduceEpisode(f, "spawn", { id: "a", state: "succeeded" }, 700);
  assert.equal(f.episodes.at(-1)?.state, "working");
  assert.equal(f.episodes.at(-1)?.id, "b");
  f = reduceEpisode(f, "new-spawn", { id: "a", state: "working" }, 800);
  assert.equal(f.episodes.length, 1);
  assert.equal(f.spawn, "new-spawn");
  for (let i = 0; i < 100; i++) f = reduceEpisode(f, "new-spawn", { id: `turn-${i}`, state: "working" }, 900 + i);
  assert.equal(f.episodes.length, 16);
  assert.equal(f.episodes.at(-2)?.state, "unknown");
});

test("generic done/idle/end and queued messages never manufacture success", () => {
  const previous = process.env.COMPANION_STATE_DIR;
  const dir = mkdtempSync(join(tmpdir(), "combat-episodes-"));
  process.env.COMPANION_STATE_DIR = dir;
  try {
    writeSpawn({ terminal: "t1", spawn: "s", character: "mina", agent: "claude", cwd: "/repo", ts: 100 });
    const ctx = { terminal: "t1", spawn: "s", character: "mina", agent: "claude", now: 100 };
    const feed = () => JSON.parse(readFileSync(paths.episodes("t1"), "utf8")) as EpisodeFeed;
    applyTap({ you: { id: "a", text: "Work on this" }, status: "working" }, ctx);
    applyTap({ steered: [{ id: "queued", text: "Another thought", ts: 150 }] }, { ...ctx, now: 150 });
    applyTap({ status: "done", end: {} }, { ...ctx, now: 200 });
    assert.equal(feed().episodes.length, 1);
    assert.equal(feed().episodes[0].state, "working");
    const result = claude.tap({ event: "stop", stdin: JSON.stringify({ last_assistant_message: "Finished." }), args: [], terminal: "t1" });
    applyTap(result, { ...ctx, now: 300 });
    applyTap(result, { ...ctx, now: 400 });
    assert.equal(feed().episodes[0].state, "succeeded");
    assert.equal(feed().episodes[0].updated, 300);
    recordEpisode("t1", "old-spawn", { state: "failed" }, 500);
    assert.equal(feed().spawn, "s");
  } finally {
    if (previous === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = previous;
    rmSync(dir, { recursive: true, force: true });
  }
});

test("Codex abort and completion are explicit, dated, and scoped to their native turn", () => {
  const event = (type: string, turn_id?: string) =>
    JSON.stringify({ type: "event_msg", timestamp: "2026-11-11T12:00:00Z", payload: { type, ...(turn_id ? { turn_id } : {}) } }) + "\n";
  assert.equal(endedEpisode(event("task_started", "x")), null);
  assert.deepEqual(endedEpisode(event("task_started", "x") + event("turn_aborted")), {
    id: "you-x",
    state: "cancelled",
    at: Date.parse("2026-11-11T12:00:00Z"),
  });
  assert.equal(endedEpisode(event("task_started", "new") + event("task_complete", "old")), null);
  assert.equal(endedEpisode(event("task_complete", "x"))?.state, "succeeded");
});

test("OpenCode requires explicit success; truncated, failed and cancelled are distinct", () => {
  const tap = (p: object) => opencode.tap({ event: "sync", stdin: JSON.stringify(p), args: [], terminal: "t" });
  assert.equal(tap({ status: "done", end: {} }).episode, undefined);
  for (const state of ["succeeded", "failed", "cancelled", "unknown", "waiting", "needs_input"]) {
    assert.deepEqual(tap({ episode: { id: "p", state } }).episode, { id: "p", state });
  }
  assert.equal(tap({ episode: { state: "victory-maybe" } }).episode, undefined);
});

test("tool errors are deduplicated local cues, not terminal outcomes", () => {
  let f = reduceEpisode(null, "s", { id: "a", state: "working" }, 100);
  const signal = claude.tap({
    event: "tool-failure",
    stdin: JSON.stringify({ tool_use_id: "tool-a", error: "Exit code 1" }),
    terminal: "t",
    args: [],
  }).episode!;
  f = reduceEpisode(f, "s", signal, 200);
  f = reduceEpisode(f, "s", signal, 300);
  assert.equal(f.episodes[0].state, "working");
  assert.equal(f.episodes[0].cue?.ts, 200);
  const failure = claude.tap({ event: "failure", stdin: JSON.stringify({ error: "rate_limit" }), terminal: "t", args: [] }).episode!;
  f = reduceEpisode(f, "s", failure, 400);
  assert.equal(f.episodes[0].state, "failed");
});
