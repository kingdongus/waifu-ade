import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { paths } from "../src/paths.ts";
import { appendMessage, gc, readItems, readStatus, writeSpawn } from "../src/store.ts";
import { applyTap, runTap } from "../src/tap.ts";

beforeEach(() => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-backend-bugs-"));
});
const ctx = { terminal: "t7", character: "vera", agent: "claude", spawn: "new", now: 1 };

test("Stop preserves a missed final message after commentary and transfers activity to its late flush", () => {
  applyTap({ you: { id: "prompt", text: "Fix it" } }, ctx);
  applyTap({ says: [{ id: "commentary", text: "Investigating.", face: "working" }] }, ctx);
  const activity = [{ id: "call", tool: "Bash", summary: "npm test", outcome: "returned" as const }];
  applyTap({ end: { text: "Fixed." }, activity }, ctx);
  assert.deepEqual(readItems(ctx.terminal).map(m => m.text), ["Fix it", "Investigating.", "Fixed."]);
  assert.deepEqual(readItems(ctx.terminal).at(-1)?.activity, activity);
  applyTap({ says: [{ id: "final", text: "Fixed.", face: "working" }] }, ctx);
  assert.deepEqual(readItems(ctx.terminal).map(m => [m.id, m.face]), [["prompt", undefined], ["commentary", "working"], ["final", "done"]]);
  assert.deepEqual(readItems(ctx.terminal).at(-1)?.activity, activity);
});

test("late hooks from a replaced spawn cannot erase its messages, status, or spool", () => {
  writeSpawn({ ...ctx, cwd: "/", ts: 1 });
  applyTap({ you: { id: "current", text: "Current request" }, status: "working" }, ctx);
  const before = readFileSync(paths.messages(ctx.terminal), "utf8");
  applyTap({ you: { id: "stale", text: "Old request" }, status: "done" }, { ...ctx, spawn: "old" });
  assert.equal(readFileSync(paths.messages(ctx.terminal), "utf8"), before);
  assert.equal(readStatus(ctx.terminal)?.status, "working");
  mkdirSync(join(process.env.COMPANION_STATE_DIR!, "spool"), { recursive: true });
  const delta = JSON.stringify({ message_id: "old-message", index: 0, delta: "current spool" }) + "\n";
  writeFileSync(paths.spool(ctx.terminal), delta);
  runTap(["claude", "say", "--character", "vera", "--spawn", "old"], { HC_TERMINAL_ID: ctx.terminal }, () => JSON.stringify({ message_id: "old-message", index: 1, final: true, delta: "old" }));
  assert.equal(readFileSync(paths.spool(ctx.terminal), "utf8"), delta);
});

test("GC tolerates a chat log lock without deleting another writer's lock", () => {
  mkdirSync(paths.messages(ctx.terminal) + ".lock", { recursive: true });
  assert.doesNotThrow(() => gc(new Set(), 0, Date.now() + 60_000));
  assert.ok(existsSync(paths.messages(ctx.terminal) + ".lock"));
});

test("a contending writer times out without modifying the log or removing the held lock", () => {
  const message = { ...ctx, ts: 1, parts: [{ t: "say" as const, s: "original" }], text: "original" };
  appendMessage(message);
  const before = readFileSync(paths.messages(ctx.terminal), "utf8");
  mkdirSync(paths.messages(ctx.terminal) + ".lock");
  assert.throws(() => appendMessage({ ...message, text: "contender" }), /Timed out waiting for chat log lock/);
  assert.equal(readFileSync(paths.messages(ctx.terminal), "utf8"), before);
  assert.ok(existsSync(paths.messages(ctx.terminal) + ".lock"));
});
