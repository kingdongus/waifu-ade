import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { paths } from "../src/paths.ts";
import { appendMessage, gc, readItems, readStatus, writeSpawn } from "../src/store.ts";
import { applyTap, runTap } from "../src/tap.ts";
import { claude } from "../src/adapters/claude.ts";

beforeEach(() => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-backend-bugs-"));
});
const ctx = { terminal: "t7", character: "vera", agent: "claude", spawn: "new", now: 1 };

test("a failed turn keeps the harness's reason with the status, and the next prompt clears it", () => {
  const limit = "You've hit your Fable limit · resets 4am (Europe/Berlin)";
  const failure = claude.tap({
    event: "failure",
    stdin: JSON.stringify({ error: "rate_limit", error_details: "429", last_assistant_message: limit }),
    terminal: ctx.terminal,
    args: [],
  });
  assert.deepEqual(failure.failure, { kind: "rate_limit", text: limit });
  applyTap(failure, ctx);
  assert.deepEqual(readStatus(ctx.terminal), {
    status: "error",
    ts: ctx.now,
    spawn: ctx.spawn,
    failure: { kind: "rate_limit", text: limit },
  });
  // Only the details, or nothing at all: the kind still comes through.
  assert.deepEqual(claude.tap({ event: "failure", stdin: JSON.stringify({ error_details: "529" }), terminal: "t", args: [] }).failure, {
    kind: "unknown",
    text: "529",
  });
  // A long text is cut between characters, never inside one: the app's JSON reader refuses half an emoji.
  const long = claude.tap({
    event: "failure",
    stdin: JSON.stringify({ last_assistant_message: "a".repeat(999) + "🦍🦍" }),
    terminal: "t",
    args: [],
  });
  assert.equal(long.failure?.text, "a".repeat(999) + "🦍");
  applyTap({ status: "working" }, ctx);
  assert.equal(readStatus(ctx.terminal)?.failure, undefined);
});

test("the prompt hook reads a large pasted message completely from its stdin pipe", () => {
  const prompt = "Pasted results:\n" + "row 1234567890\n".repeat(100_000);
  const result = spawnSync(
    process.execPath,
    [join(import.meta.dirname, "../src/cli.ts"), "tap", "claude", "prompt", "--character", ctx.character, "--spawn", ctx.spawn],
    {
      input: JSON.stringify({ prompt, prompt_id: "large-paste" }),
      encoding: "utf8",
      timeout: 10_000,
      env: { ...process.env, WAIFU_HOME: join(process.env.COMPANION_STATE_DIR!, "home"), HC_TERMINAL_ID: ctx.terminal },
    },
  );
  assert.ifError(result.error);
  assert.equal(result.status, 0, result.stderr);
  assert.equal(readItems(ctx.terminal).length, 1);
  assert.equal(readItems(ctx.terminal)[0].text, prompt);
  assert.equal(readStatus(ctx.terminal)?.status, "working");
});

test("Stop preserves a missed final message after commentary and transfers activity to its late flush", () => {
  applyTap({ you: { id: "prompt", text: "Fix it" } }, ctx);
  applyTap({ says: [{ id: "commentary", text: "Investigating.", face: "working" }] }, ctx);
  const activity = [{ id: "call", tool: "Bash", summary: "npm test", outcome: "returned" as const }];
  applyTap({ end: { text: "Fixed." }, activity }, ctx);
  assert.deepEqual(
    readItems(ctx.terminal).map((m) => m.text),
    ["Fix it", "Investigating.", "Fixed."],
  );
  assert.deepEqual(readItems(ctx.terminal).at(-1)?.activity, activity);
  applyTap({ says: [{ id: "final", text: "Fixed.", face: "working" }] }, ctx);
  assert.deepEqual(
    readItems(ctx.terminal).map((m) => [m.id, m.face]),
    [
      ["prompt", undefined],
      ["commentary", "working"],
      ["final", "done"],
    ],
  );
  assert.deepEqual(readItems(ctx.terminal).at(-1)?.activity, activity);
});

test("a message queued during a turn joins the chat at its send time, once, and ends the turn it redirected", () => {
  applyTap({ you: { id: "prompt", text: "Fix it" } }, { ...ctx, now: 100 });
  applyTap({ says: [{ id: "a", text: "Looking.", face: "working" }] }, { ...ctx, now: 200 });
  applyTap({ says: [{ id: "b", text: "Asked Boggi.", face: "working" }] }, { ...ctx, now: 400 });
  const steered = [
    { id: "queued-d1", text: "ask boggi for feedback", ts: 300 },
    { id: "queued-d2", text: '<hc from="t1b">Will do.</hc>', ts: 350 },
    { id: "queued-d3", text: "Report.", ts: 360, sender: { terminal: ctx.terminal, name: "Explore (subagent)" } },
  ];
  applyTap({ steered }, { ...ctx, now: 450 }); // from a final message flush
  assert.deepEqual(
    readItems(ctx.terminal).map((m) => [m.id, m.kind, m.ts]),
    [
      ["prompt", "you", 100],
      ["a", "say", 200],
      ["queued-d1", "you", 300],
      ["queued-d2", "you", 350],
      ["queued-d3", "you", 360],
      ["b", "say", 400],
    ],
  );
  assert.deepEqual(readItems(ctx.terminal)[3].sender, { terminal: "t1b" }, "a relayed message keeps its sender");
  assert.deepEqual(
    readItems(ctx.terminal)[4].sender,
    { terminal: ctx.terminal, name: "Explore (subagent)" },
    "a subagent's report keeps its plate",
  );
  applyTap({ status: "done", end: { text: "Asked Boggi." }, steered }, { ...ctx, now: 500 });
  const items = readItems(ctx.terminal);
  assert.deepEqual(
    items.map((m) => m.id),
    ["prompt", "a", "queued-d1", "queued-d2", "queued-d3", "b"],
    "the turn's end adds nothing twice",
  );
  assert.equal(items[2].sender, undefined);
  assert.deepEqual(
    items.map((m) => [m.queued, m.ended]),
    [
      [undefined, true],
      [undefined, undefined],
      [true, undefined],
      [true, undefined],
      [true, undefined],
      [undefined, undefined],
    ],
    "the typed prompt owns the turn; queued messages do not start one",
  );
  assert.deepEqual(
    items.map((m) => m.face),
    [undefined, "working", undefined, undefined, undefined, "done"],
  );
  writeSpawn({ ...ctx, cwd: "/", ts: 50 });
  applyTap(
    {
      steered: [
        { id: "queued-old", text: "from before this spawn", ts: 10 },
        { id: "queued-early", text: "before the first logged item", ts: 60 },
        { id: "queued-late", text: "after everything", ts: 700 },
      ],
    },
    { ...ctx, now: 800 },
  );
  assert.deepEqual(
    readItems(ctx.terminal).map((m) => m.id),
    ["queued-early", "prompt", "a", "queued-d1", "queued-d2", "queued-d3", "b", "queued-late"],
    "placed by send time",
  );
});

test("a message queued after the turn's last reply does not duplicate that reply or lose its tool activity at the turn's end", () => {
  applyTap({ you: { id: "prompt", text: "Fix it" } }, { ...ctx, now: 100 });
  applyTap({ says: [{ id: "b", text: "Running the tests.", face: "working" }] }, { ...ctx, now: 400 });
  const activity = [{ id: "call", tool: "Bash", summary: "npm test", outcome: "returned" as const }];
  const steered = [{ id: "queued-d1", text: "also run lint", ts: 500 }];
  applyTap({ status: "done", end: { text: "Running the tests." }, activity, steered }, { ...ctx, now: 600 });
  const items = readItems(ctx.terminal);
  assert.deepEqual(
    items.map((m) => [m.id, m.face, m.ended]),
    [
      ["prompt", undefined, true],
      ["b", "done", undefined],
      ["queued-d1", undefined, undefined],
    ],
  );
  assert.deepEqual(items[1].activity, activity);
});

test("a background task's wake-up is logged under its own plate, not as the user's prompt", () => {
  applyTap(
    {
      status: "working",
      you: { id: "n1", text: "Background command finished (exit code 0)", sender: { terminal: ctx.terminal, name: "Background task" } },
    },
    ctx,
  );
  applyTap({ says: [{ id: "a", text: "Reading the result.", face: "working" }] }, ctx);
  const [you, say] = readItems(ctx.terminal);
  assert.deepEqual(
    [you.kind, you.text, you.sender],
    ["you", "Background command finished (exit code 0)", { terminal: ctx.terminal, name: "Background task" }],
  );
  assert.equal(say.text, "Reading the result.");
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
  runTap(["claude", "say", "--character", "vera", "--spawn", "old"], { HC_TERMINAL_ID: ctx.terminal }, () =>
    JSON.stringify({ message_id: "old-message", index: 1, final: true, delta: "old" }),
  );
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
