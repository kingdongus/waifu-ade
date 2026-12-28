import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, appendFileSync, mkdtempSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { subagentSnapshot } from "../src/subagents.ts";
import { liveTurn, syncCodexProgress } from "../src/codex-progress.ts";
import { paths } from "../src/paths.ts";
import { writeSpawn, readSpawn, readItems } from "../src/store.ts";
import { applyTap } from "../src/tap.ts";
import { codex, turnContent } from "../src/adapters/codex.ts";
import { findCharacter } from "../src/roster/characters.ts";
import { personaPrompt } from "../src/roster/persona.ts";

const start = Date.parse("2026-11-10T09:00:00Z");
const at = (s: number) => new Date(start + s * 1000).toISOString();
const line = (x: object) => JSON.stringify(x) + "\n";
const meta = (id: string, cwd: string) =>
  line({ timestamp: at(1), type: "session_meta", payload: { id, cwd, timestamp: at(1), thread_source: "user" } });
const persona = (character: string) =>
  line({
    timestamp: at(1),
    type: "response_item",
    payload: { type: "message", role: "developer", content: [{ type: "input_text", text: personaPrompt(findCharacter(character)!) }] },
  });
const started = (turn: string, s: number) =>
  line({ timestamp: at(s), type: "event_msg", payload: { type: "task_started", turn_id: turn } });
const complete = (turn: string, s: number) =>
  line({ timestamp: at(s), type: "event_msg", payload: { type: "task_complete", turn_id: turn } });
const aborted = (s: number) => line({ timestamp: at(s), type: "event_msg", payload: { type: "turn_aborted", reason: "interrupted" } });
const user = (text: string, s?: number) =>
  line({
    ...(s !== undefined ? { timestamp: at(s) } : {}),
    type: "response_item",
    payload: {
      type: "message",
      role: "user",
      content: [{ type: "input_text", text }],
      internal_chat_message_metadata_passthrough: { content_item_kinds: ["user.text"] },
    },
  });
const said = (id: string, text: string, s: number, phase = "commentary") =>
  line({
    timestamp: at(s),
    type: "response_item",
    payload: { type: "message", role: "assistant", id, phase, content: [{ type: "output_text", text }] },
  });

function setup(terminal: string, cwd: string) {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "progress-state-"));
  process.env.CODEX_HOME = mkdtempSync(join(tmpdir(), "progress-codex-"));
  const dir = join(process.env.CODEX_HOME, "sessions", "2026", "11", "10");
  mkdirSync(dir, { recursive: true });
  writeSpawn({ terminal, character: "marina", spawn: "s", agent: "codex", cwd, ts: start });
  return dir;
}

test("Codex: a running turn reaches the chat before it ends, and the turn-end tap only closes it", () => {
  const dir = setup("t2v", "/repo");
  const file = join(dir, "rollout-2026-11-10T09-00-01-thread01.jsonl");
  writeFileSync(
    file,
    meta("thread01", "/repo") +
      persona("marina") +
      started("T1", 2) +
      user("Read your brief at .companion/brief.md.", 2) +
      said("A", "Reading the brief.", 10),
  );
  assert.equal(liveTurn(readFileSync(file, "utf8")), "T1");
  assert.equal(subagentSnapshot()[0].session, file, "before any turn ends, the one session started in its folder is the companion's");
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 20_000), { t2v: "logged 2" });
  assert.deepEqual(JSON.parse(readFileSync(paths.vitalsRaw("t2v"), "utf8")), { spawn: "s", codexSessionId: "thread01", children: [] });
  assert.equal(readSpawn("t2v")?.sessionId, undefined, "usage discovery must not set the resume target");
  assert.deepEqual(
    readItems("t2v").map((m) => [m.kind, m.id, m.face]),
    [
      ["you", "you-T1", undefined],
      ["say", "A", "working"],
    ],
  );
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 25_000), { t2v: "current" }, "nothing changed: not even read");

  // A relay arrives mid-turn and the companion keeps writing.
  appendFileSync(file, user('<hc from="t2n">Heads-up: Boggi is done.</hc>', 30) + said("B", "Probes reproduced six failures.", 40));
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 45_000), { t2v: "logged 2" });
  assert.deepEqual(
    readItems("t2v").map((m) => m.id),
    ["you-T1", "A", "queued-T1-1", "B"],
    "in the order they happened",
  );
  assert.equal(readItems("t2v")[0].text, "Read your brief at .companion/brief.md.", "the relay does not glue onto the brief");

  // The turn ends; Codex's notification runs the usual tap.
  appendFileSync(file, said("C", "Three quests posted.", 60, "final_answer") + complete("T1", 61));
  const r = codex.tap({
    event: "notify",
    stdin: "",
    terminal: "t2v",
    args: [
      JSON.stringify({
        type: "agent-turn-complete",
        "thread-id": "thread01",
        "turn-id": "T1",
        "last-assistant-message": "Three quests posted.",
        "input-messages": ["Read your brief at .companion/brief.md."],
      }),
    ],
  });
  applyTap(r, { terminal: "t2v", character: "marina", agent: "codex", spawn: "s", now: start + 62_000 });
  const end = readItems("t2v");
  assert.deepEqual(
    end.map((m) => m.id),
    ["you-T1", "A", "queued-T1-1", "B", "C"],
    "nothing twice, nothing moved",
  );
  assert.deepEqual(
    end.filter((m) => m.kind === "say").map((m) => m.face),
    ["working", "working", "done"],
  );
  assert.equal(end[0].ended, true);
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 70_000), { t2v: "idle" }, "between turns the observer has nothing to log");
  delete process.env.CODEX_HOME;
});

test("Codex usage follows nested helpers even when the parent file is unchanged", () => {
  const dir = setup("t2v", "/repo");
  writeFileSync(join(dir, "rollout-x-thread01.jsonl"), meta("thread01", "/repo") + persona("marina"));
  syncCodexProgress(subagentSnapshot());
  for (const [id, parent, thread_source] of [
    ["helper01", "thread01", "subagent"],
    ["helper02", "helper01", "subagent"],
    ["review01", "thread01", "guardian_review"],
    ["unrelated", "other", "subagent"],
  ]) {
    writeFileSync(
      join(dir, `rollout-x-${id}.jsonl`),
      line({ type: "session_meta", payload: { id, cwd: "/repo", timestamp: at(2), thread_source, parent_thread_id: parent } }),
    );
  }
  syncCodexProgress(subagentSnapshot());
  assert.deepEqual(JSON.parse(readFileSync(paths.vitalsRaw("t2v"), "utf8")).children.sort(), ["helper01", "helper02"]);
  delete process.env.CODEX_HOME;
});

test("Codex: everything new at once still lands in the order it happened (relay after the brief and after A)", () => {
  const dir = setup("t2v", "/repo");
  writeFileSync(
    join(dir, "rollout-x-thread1.jsonl"),
    meta("thread1", "/repo") +
      persona("marina") +
      started("T1", 2) +
      user("The brief.", 2) +
      said("A", "Reading.", 10) +
      user('<hc from="t2n">Heads-up.</hc>', 30) +
      said("B", "Found it.", 40),
  );
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 45_000), { t2v: "logged 4" });
  assert.deepEqual(
    readItems("t2v").map((m) => m.id),
    ["you-T1", "A", "queued-T1-1", "B"],
  );
  delete process.env.CODEX_HOME;
});

test("Codex: a session in the folder that was not launched as the companion never fills its chat", () => {
  const dir = setup("t2v", "/repo");
  writeFileSync(
    join(dir, "rollout-x-mine1234.jsonl"),
    meta("mine1234", "/repo") + started("T1", 2) + user("my own codex, in the same repo", 2) + said("A", "Sure.", 10),
  );
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 20_000), { t2v: "not its session" });
  assert.equal(existsSync(paths.vitalsRaw("t2v")), false);
  assert.deepEqual(readItems("t2v"), []);
  delete process.env.CODEX_HOME;
});

test("Codex: a session file that has no persona yet is asked again once it has grown", () => {
  const dir = setup("t2v", "/repo");
  const file = join(dir, "rollout-x-late.jsonl");
  // Codex creates the file at start and writes the persona with the first turn.
  writeFileSync(file, meta("late", "/repo"));
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 5_000), { t2v: "not its session" }, "not yet");
  appendFileSync(file, persona("marina") + started("T1", 6) + user("Are you there?", 6) + said("A", "Here.", 8));
  assert.deepEqual(syncCodexProgress(subagentSnapshot(), start + 10_000), { t2v: "logged 2" }, "the earlier no was not final");
  assert.deepEqual(
    readItems("t2v").map((i) => i.kind),
    ["you", "say"],
  );
  delete process.env.CODEX_HOME;
});

test("Codex: no prompt yet, or an interrupted turn: nothing to log", () => {
  const dir = setup("t2w", "/repo2");
  const file = join(dir, "rollout-x-thread2.jsonl");
  writeFileSync(file, meta("thread2", "/repo2") + persona("marina") + started("T1", 2) + said("A", "Thinking.", 10));
  assert.deepEqual(
    syncCodexProgress(subagentSnapshot(), start + 20_000),
    { t2w: "idle" },
    "without its prompt the messages would land above it",
  );
  assert.deepEqual(readItems("t2w"), []);
  appendFileSync(file, aborted(15));
  assert.equal(liveTurn(readFileSync(file, "utf8")), null, "an abort without a turn id ends the open turn");
  delete process.env.CODEX_HOME;
});

test("Codex: a queued message without a time of its own is dated with the turn, never dropped", () => {
  const c = turnContent(started("T1", 2) + user("brief", 2) + user("typed ahead"), "T1", start + 99_000);
  assert.deepEqual(c.queued, [{ id: "queued-T1-1", text: "typed ahead", ts: start + 2000 }]);
});
