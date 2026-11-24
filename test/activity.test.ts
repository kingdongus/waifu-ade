import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { claudeActivity, codexActivity } from "../src/activity.ts";
import { applyTap } from "../src/tap.ts";
import { readItems } from "../src/store.ts";
const jsonl = (events: any[]) => events.map((e) => JSON.stringify(e)).join("\n");
const c = (type: string, content: any) => ({ type, message: { content } });
const use = (id: string, name: string, input: any) => ({ type: "tool_use", id, name, input });
const result = (id: string, content: any, is_error = false) => ({ type: "tool_result", tool_use_id: id, content, is_error });

test("Claude activity pairs results, deduplicates snapshots, excludes earlier turns and non-tool content", () => {
  const activity = claudeActivity(
    jsonl([
      c("assistant", [use("old", "Read", { file_path: "old.txt" })]),
      c("user", "Run tests"),
      c("assistant", [
        { type: "thinking", thinking: "private" },
        use("a", "Bash", { command: "npm test" }),
        use("b", "Read", { file_path: "src/store.ts" }),
      ]),
      c("user", [
        result("a", "Exit code 1\nfailed test", true),
        result("b", [
          { type: "text", text: "file content" },
          { type: "image", data: "secret image" },
        ]),
      ]),
      c("assistant", [use("a", "Bash", { command: "npm test" }), use("c", "Edit", { file_path: "README.md" })]),
    ]) + "\nbroken",
  );
  assert.deepEqual(
    activity.map((a) => [a.tool, a.summary, a.outcome]),
    [
      ["Bash", "npm test", "failed"],
      ["Read", "src/store.ts", "returned"],
      ["Edit", "README.md", "unconfirmed"],
    ],
  );
  assert.equal(activity[1].result, "file content");
  assert.ok(!JSON.stringify(activity).includes("private"));
});

test("Codex activity respects turn ids, pairs function/custom calls, and omits image data", () => {
  const r = (payload: any) => ({ type: "response_item", payload });
  const activity = codexActivity(
    jsonl([
      { type: "turn_context", payload: { turn_id: "old" } },
      r({ type: "function_call", name: "exec_command", call_id: "old", arguments: "{}" }),
      { type: "event_msg", payload: { type: "task_started", turn_id: "t" } },
      r({ type: "function_call", name: "exec_command", call_id: "a", arguments: '{"cmd":"npm test"}' }),
      r({ type: "function_call_output", call_id: "a", output: "Process exited with code 2\nerror" }),
      r({ type: "custom_tool_call", name: "exec", call_id: "b", input: "image(await tools.view_image(...))" }),
      r({
        type: "custom_tool_call_output",
        call_id: "b",
        output: [
          { type: "input_text", text: "Script completed" },
          { type: "input_image", image_url: "data:huge" },
        ],
      }),
      r({ type: "reasoning", text: "private reasoning" }),
    ]),
    "t",
  );
  assert.deepEqual(
    activity.map((a) => a.outcome),
    ["failed", "returned"],
  );
  assert.equal(activity[1].result, "Script completed");
  assert.equal(activity[0].summary, "npm test");
});

test("Activity stays on the final reply and survives Stop-before-MessageDisplay replacement", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-activity-"));
  const ctx = { terminal: "t3", character: "soleil", agent: "claude", spawn: "s", now: 1 };
  const activity = claudeActivity(
    jsonl([c("user", "Read"), c("assistant", [use("a", "Read", { file_path: "a.txt" })]), c("user", [result("a", "hello")])]),
  );
  applyTap({ you: { id: "p", text: "Read" } }, ctx);
  applyTap({ end: { text: "Done" }, activity }, ctx);
  applyTap({ says: [{ id: "real", text: "Done", face: "working" }] }, ctx);
  const items = readItems("t3");
  assert.equal(items.length, 2);
  assert.equal(items[1].id, "real");
  assert.deepEqual(items[1].activity, activity);
});

test("A queued message logged by the prompt hook is not logged again when the turn hands it over", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-queued-"));
  const ctx = { terminal: "t5", character: "soleil", agent: "claude", spawn: "s", now: 1000 };
  applyTap({ you: { id: "p1", text: "cheems" } }, ctx);
  applyTap({ steered: [{ id: "queued-1200-abcd1234", text: "what are you committing", ts: 1200 }] }, ctx);
  applyTap({ steered: [{ id: "queued-d1", text: "what are you committing", ts: 1150 }] }, { ...ctx, now: 3000 });
  // The same words sent again later are another message.
  applyTap({ steered: [{ id: "queued-d2", text: "what are you committing", ts: 9000 }] }, { ...ctx, now: 9100 });
  const items = readItems("t5");
  assert.deepEqual(
    items.map((i) => [i.id, i.text, i.queued ?? false]),
    [
      ["p1", "cheems", false],
      ["queued-1200-abcd1234", "what are you committing", true],
      ["queued-d2", "what are you committing", true],
    ],
  );
});

test("Codex outer exec results retain nested shell failures", () => {
  const activity = codexActivity(
    jsonl([
      { type: "turn_context", payload: { turn_id: "t" } },
      {
        type: "response_item",
        payload: { type: "custom_tool_call", call_id: "a", name: "exec", input: "text(await tools.exec_command(...))" },
      },
      {
        type: "response_item",
        payload: {
          type: "custom_tool_call_output",
          call_id: "a",
          output: [{ type: "input_text", text: 'Script completed\nOutput:\n{"exit_code":3,"output":"test failure"}' }],
        },
      },
    ]),
    "t",
  );
  assert.equal(activity[0].outcome, "failed");
});
