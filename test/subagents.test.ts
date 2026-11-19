import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, mkdtempSync, mkdirSync, writeFileSync, readFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { codexChildState, codexSession, subagentSnapshot } from "../src/subagents.ts";
import { syncCodexQuestions } from "../src/codex-questions.ts";
import { updateItems, writeSpawn, recordSubagent, appendItems, readStatus } from "../src/store.ts";
import { Herdr } from "../src/herdr.ts";
import { paths } from "../src/paths.ts";
import { codex } from "../src/adapters/codex.ts";
const lines = (rows: any[]) => rows.map((r) => JSON.stringify(r)).join("\n") + "\n";
const start = Date.parse("2026-11-07T12:00:00Z");
const event = (type: string, ts = start + 1000) => ({ timestamp: new Date(ts).toISOString(), type: "event_msg", payload: { type } });

test("child lifecycle ignores inherited older events and follows complete, resume, abort", () => {
  assert.equal(codexChildState(lines([event("task_complete", start - 1000), event("task_started")]), start), "running");
  assert.equal(codexChildState(lines([event("task_started"), event("task_complete")]), start), "done");
  assert.equal(codexChildState(lines([event("task_complete"), event("task_started")]), start), "running");
  assert.equal(codexChildState(lines([event("turn_aborted")]), start), "interrupted");
  assert.equal(codexChildState(lines([event("task_complete", start - 1)]), start), "unknown");
});

test("Codex snapshots associate children with the correct companion and ignore child notify chat", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "children-state-"));
  process.env.CODEX_HOME = mkdtempSync(join(tmpdir(), "children-codex-"));
  const dir = join(process.env.CODEX_HOME, "sessions", "2026", "11", "07");
  mkdirSync(dir, { recursive: true });
  writeSpawn({ terminal: "t1b", character: "rosalie", spawn: "s", agent: "codex", cwd: "/repo", ts: start });
  appendItems("t1b", "s", [
    {
      v: 2,
      kind: "say",
      id: "reply",
      turn: "root-turn",
      text: "Hi",
      parts: [],
      ts: start,
      terminal: "t1b",
      character: "rosalie",
      agent: "codex",
      spawn: "s",
    },
  ]);
  const root = {
    type: "session_meta",
    payload: { id: "root", cwd: "/repo", timestamp: new Date(start).toISOString(), thread_source: "user" },
  };
  writeFileSync(
    join(dir, "rollout-root.jsonl"),
    lines([
      root,
      {
        type: "response_item",
        payload: { type: "message", role: "assistant", turn_id: "root-turn", content: [{ type: "output_text", text: "Hi" }] },
      },
      {
        timestamp: new Date(start).toISOString(),
        type: "event_msg",
        payload: {
          type: "token_count",
          info: { model_context_window: 100, last_token_usage: { total_tokens: 10 } },
          rate_limits: { primary: { used_percent: 25, window_minutes: 300 } },
        },
      },
    ]),
  );
  const child = {
    type: "session_meta",
    payload: {
      id: "child",
      parent_thread_id: "root",
      thread_source: "subagent",
      agent_path: "/root/vera",
      timestamp: new Date(start + 500).toISOString(),
    },
  };
  const text = lines([child, root, event("task_started")]);
  writeFileSync(join(dir, "rollout-child.jsonl"), text);
  assert.equal(codexSession(text).id, "child", "first metadata owns the file, not copied parent metadata");
  const snapshot = subagentSnapshot()[0];
  assert.equal(snapshot.vitals?.mana?.remaining, 90);
  assert.equal(snapshot.vitals?.health?.remaining, 75);
  assert.equal(snapshot.available, true);
  assert.deepEqual(snapshot.children, [{ id: "child", name: "vera", state: "running" }]);
  assert.deepEqual(
    codex.tap({
      event: "notify",
      stdin: "",
      terminal: "t1b",
      args: [
        JSON.stringify({
          type: "agent-turn-complete",
          "thread-id": "child",
          "turn-id": "child-turn",
          "last-assistant-message": "Child report",
          "input-messages": ["Inherited prompt"],
        }),
      ],
    }),
    {},
  );
  delete process.env.CODEX_HOME;
});

test("Claude children require matching spawn, start before stop, and retain resumable state", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "children-claude-"));
  writeSpawn({ terminal: "t7", character: "mina", spawn: "new", agent: "claude", cwd: "/", ts: start });
  recordSubagent("t7", "old", "a", "Explore", true);
  recordSubagent("t7", "new", "internal", "", false);
  recordSubagent("t7", "new", "a", "Explore", true);
  recordSubagent("t7", "new", "a", "Explore", false);
  let data = JSON.parse(readFileSync(paths.subagents("t7"), "utf8"));
  assert.deepEqual(data.children, [{ id: "a", name: "Explore", state: "done" }]);
  recordSubagent("t7", "new", "a", "Explore", true);
  data = JSON.parse(readFileSync(paths.subagents("t7"), "utf8"));
  assert.equal(data.children.length, 1);
  assert.equal(data.children[0].state, "running");
});

test("Codex: a question asked in the first turn reaches the chat before any turn id links the session", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "question-state-"));
  process.env.CODEX_HOME = mkdtempSync(join(tmpdir(), "question-codex-"));
  const dir = join(process.env.CODEX_HOME, "sessions", "2026", "11", "09");
  mkdirSync(dir, { recursive: true });
  writeSpawn({ terminal: "t1c", character: "rosalie", spawn: "q", agent: "codex", cwd: "/repo", ts: start });
  const entry = (payload: object) => JSON.stringify({ timestamp: new Date(start + 1000).toISOString(), type: "response_item", payload });
  const meta = (id: string, at: number) =>
    JSON.stringify({ type: "session_meta", payload: { id, cwd: "/repo", timestamp: new Date(at).toISOString(), thread_source: "user" } });
  const question = entry({
    type: "function_call",
    name: "request_user_input_async",
    call_id: "call_a",
    arguments: JSON.stringify({ questions: [{ title: "Tea or coffee?", options: ["Tea", "Coffee"] }] }),
  });
  writeFileSync(join(dir, "rollout-old.jsonl"), meta("old", start - 5000) + "\n"); // before the spawn: not a candidate
  writeFileSync(join(dir, "rollout-live.jsonl"), [meta("live", start + 200), question].join("\n") + "\n");
  const calls: string[][] = [];
  const h = new Herdr((cmd, args) => {
    calls.push([cmd, ...args]);
    return { code: 0, stdout: "{}", stderr: "" };
  });
  const rows = subagentSnapshot();
  assert.deepEqual(
    rows[0].questions?.pending?.questions.map((q) => q.title),
    ["Tea or coffee?"],
    "the snapshot carries the question; it writes nothing itself",
  );
  assert.equal(existsSync(paths.ask("t1c")), false);
  assert.deepEqual(syncCodexQuestions(rows, h), { t1c: "asked" });
  const ask = JSON.parse(readFileSync(paths.ask("t1c"), "utf8"));
  assert.equal(ask.id, "codex-call_a-0");
  assert.deepEqual(ask.questions, [{ question: "Tea or coffee?", options: [{ label: "Tea" }, { label: "Coffee" }] }]);
  assert.equal(readStatus("t1c")?.status, "blocked");
  // the user answers in the terminal: the next pass clears it
  const reply = entry({
    type: "message",
    role: "user",
    content: [
      {
        type: "input_text",
        text: '<send_user_message_question_reply>\n[{"answer":"Tea","question":"Tea or coffee?","questionItemId":"[\\"request_user_input_async\\",\\"call_a\\",0]"}]\n</send_user_message_question_reply>',
      },
    ],
  });
  writeFileSync(join(dir, "rollout-live.jsonl"), [meta("live", start + 200), question, reply].join("\n") + "\n");
  assert.deepEqual(syncCodexQuestions(subagentSnapshot(), h), { t1c: "cleared" });
  assert.equal(existsSync(paths.ask("t1c")), false);
  assert.equal(readStatus("t1c")?.status, "working");
  assert.deepEqual(calls, [], "nothing is typed into the terminal without an answer from the chat");
  // A handoff carried the session before's messages into this log, under this spawn, with that harness's turn
  // ids. They are not her turns: the one session started in her folder is still hers.
  updateItems("t1c", "q", () => [
    { v: 2, kind: "say", id: "carried", turn: "msg_from_opencode", ts: start - 60_000, text: "before", parts: [], spawn: "q" } as any,
  ]);
  assert.ok(subagentSnapshot()[0].questions, "carried turn ids do not hide her session");
  // two sessions started in the folder since the spawn: neither is known to be the companion's
  writeFileSync(join(dir, "rollout-other.jsonl"), [meta("other", start + 300), question].join("\n") + "\n");
  assert.equal(subagentSnapshot()[0].questions, null);
  assert.deepEqual(syncCodexQuestions(subagentSnapshot(), h), { t1c: "none" });
  delete process.env.CODEX_HOME;
});
