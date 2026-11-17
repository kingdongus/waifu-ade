import { test } from "node:test";
import assert from "node:assert/strict";
import { questsFrom } from "../src/quests.ts";
const lines = (events: any[]) => events.map((e) => JSON.stringify(e)).join("\n");
const call = (id: string, name: string, input: any) => ({ message: { content: [{ type: "tool_use", id, name, input }] } });
const result = (id: string, content = "Success", is_error = false) => ({
  message: { content: [{ type: "tool_result", tool_use_id: id, content, is_error }] },
});
test("Claude quests use successful snapshots, preserve explicit clears and ignore prose", () => {
  const events = [
    call("a", "TodoWrite", { todos: [{ content: "Fix it", status: "in_progress" }] }),
    result("a"),
    call("b", "TodoWrite", { todos: [] }),
    result("b", "Oops", true),
  ];
  assert.deepEqual(questsFrom(lines(events), "claude"), [{ id: "0", text: "Fix it", status: "in_progress" }]);
  assert.deepEqual(questsFrom(lines([...events, call("c", "TodoWrite", { todos: [] }), result("c")]), "claude"), []);
  assert.equal(questsFrom("not a task", "claude"), null);
});
test("Claude task creation, updates and deletion use task ids and deduplicate", () => {
  const events = [
    call("a", "TaskCreate", { subject: "Build it" }),
    result("a", "Task #1 created successfully: Build it"),
    call("b", "TaskUpdate", { taskId: "1", status: "completed" }),
    result("b"),
    result("a", "Task #1 created successfully"),
  ];
  assert.deepEqual(questsFrom(lines(events), "claude"), [{ id: "1", text: "Build it", status: "completed" }]);
  assert.deepEqual(questsFrom(lines([...events, call("c", "TaskUpdate", { taskId: "1", status: "deleted" }), result("c")]), "claude"), []);
});
test("Codex quests require a confirmed plan update", () => {
  const c = {
    type: "response_item",
    payload: {
      type: "function_call",
      name: "update_plan",
      call_id: "a",
      arguments: JSON.stringify({ plan: [{ step: "Verify", status: "pending" }] }),
    },
  };
  assert.equal(questsFrom(lines([c]), "codex"), null);
  assert.deepEqual(
    questsFrom(
      lines([c, { type: "response_item", payload: { type: "function_call_output", call_id: "a", output: "Plan updated" } }]),
      "codex",
    ),
    [{ id: "0", text: "Verify", status: "pending" }],
  );
});
