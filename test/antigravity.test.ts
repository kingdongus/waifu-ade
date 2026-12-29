import { test, beforeEach, afterEach } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { join, dirname } from "node:path";
import { tmpdir } from "node:os";
import { writeFileSync, readFileSync, rmSync, mkdirSync, mkdtempSync } from "node:fs";
import { adapter, randomAdapter } from "../src/adapters/index.ts";
import { setupAntigravity } from "../src/antigravity-plugin.ts";
import { characterLaunch, harnessCatalog } from "../src/harness-settings.ts";
import { findCharacter } from "../src/roster/characters.ts";
import { companionStatus, readItems, readStatus, readSpawn, writeSpawn } from "../src/store.ts";
import { freshArgs, resumeArgs } from "../src/rest.ts";
import { runTap } from "../src/tap.ts";
import { main } from "../src/cli-main.ts";
import { restoreEnv } from "./env.ts";

let root: string;
const original = { ...process.env };
beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "waifu-agy-test-"));
  process.env.HOME = root;
  process.env.WAIFU_HOME = root;
  process.env.COMPANION_STATE_DIR = root;
  process.env.PATH = root + ":" + original.PATH;
  writeFileSync(join(root, "opencode"), "#!/bin/sh\nexit 1\n", { mode: 0o700 });
  process.env.HC_TERMINAL_ID = "t4";
  process.env.WAIFU_AGY_SPAWN = "abcd1234";
});
afterEach(() => {
  restoreEnv(original);
  rmSync(root, { recursive: true, force: true });
});

const agy = adapter("antigravity");
const id = "c5302781-d6e0-433b-b4d5-fd93eb150495";
const base = { conversationId: id, rootConversationId: id, lastUserInput: "Tell me more", initialNumSteps: 2 };
const rec = { terminal: "t4", spawn: "abcd1234", character: "mina", agent: "antigravity", cwd: "/project", ts: 1 };
const args = ["antigravity", "sync", "--spawn", rec.spawn];

function launch() {
  const result = agy.launch({
    character: findCharacter("mina")!,
    spawn: rec.spawn,
    tap: [],
    extra: ["--model", "gemini-test"],
    initialTask: "A quest",
  });
  writeSpawn({ ...rec, settingsFile: result.settingsFile });
  return result;
}

test("unconfigured agy cannot take random launches or override a character, and setup is user-only", () => {
  assert.throws(() => main(["antigravity", "setup"]), /terminal of your own/);
  const bin = join(root, "agy");
  writeFileSync(bin, '#!/bin/sh\necho "[]"\n', { mode: 0o700 });
  const settings = { character_harnesses: { mina: { harness: "antigravity", model: "gemini-test-low" } } };
  const choose = () => characterLaunch("mina", () => "claude", [], settings);
  assert.throws(() => agy.check!(), /setup/);
  assert.equal(choose().agent, "claude");
  writeFileSync(
    join(root, "app-settings.json"),
    JSON.stringify({ harnesses: { claude: { enabled: false }, codex: { enabled: false }, opencode: { enabled: false } } }),
  );
  assert.throws(() => randomAdapter(), /No enabled/);
  writeFileSync(
    bin,
    `#!/bin/sh
case "$1" in
plugin) echo '[{"name":"waifu-ade","hooks":["waifu-ade"],"enabled":true}]';;
login) test -f "$HOME/signed-in";;
models) echo "  * gemini-test-low   Gemini Test (Low)";;
esac`,
  );
  assert.throws(() => agy.check!(), /login/);
  writeFileSync(join(root, "signed-in"), "");
  assert.equal(randomAdapter().id, "antigravity");
  assert.deepEqual(choose(), { agent: "antigravity", extra: ["--model", "gemini-test-low"] });
  assert.ok(
    harnessCatalog()
      .find((h) => h.id === "antigravity")
      ?.models.some((m) => m.id === "gemini-test-low"),
  );
});

test("installed plugin injects private context once and tracks public turns without leaking other sessions", () => {
  // Capture the plugin exactly as agy would install it, then execute its real command.
  writeFileSync(join(root, "agy"), '#!/bin/sh\ncp "$3/hooks.json" "$HOME/hooks.json"\n', { mode: 0o700 });
  setupAntigravity();
  const hooks = JSON.parse(readFileSync(join(root, "hooks.json"), "utf8"))["waifu-ade"];
  const { argv, prefix } = launch();
  assert.ok(prefix?.includes("WAIFU_AGY_SPAWN=" + rec.spawn));
  assert.deepEqual(argv, ["agy", "--no-server", "--model", "gemini-test", "--prompt-interactive", "A quest"]);
  const hook = (hookEventName: string, values: Record<string, unknown> = {}, spawn = rec.spawn) => {
    const result = spawnSync("/bin/sh", ["-c", hooks[hookEventName][0].command], {
      input: JSON.stringify({ ...base, hookEventName, ...values }),
      encoding: "utf8",
      env: { ...process.env, WAIFU_AGY_SPAWN: spawn },
    });
    assert.equal(result.status, 0, result.stderr);
    return result.stdout;
  };
  assert.equal(hook("PreInvocation", {}, ""), "");
  assert.equal(hook("PreInvocation", {}, "other"), "");
  assert.equal(hook("PreInvocation", { rootConversationId: "child" }), "");
  assert.equal(readSpawn(rec.terminal)?.sessionId, undefined);
  assert.match(JSON.parse(hook("PreInvocation")).injectSteps[0].systemMessage.systemMessage, /Mina/);
  assert.equal(hook("PreInvocation", { initialNumSteps: 5 }), "");
  assert.equal(readSpawn(rec.terminal)?.sessionId, id);
  const file = join(root, ".gemini/antigravity-cli/brain", id, ".system_generated/logs/transcript.jsonl");
  mkdirSync(dirname(file), { recursive: true });
  const row = { type: "PLANNER_RESPONSE", status: "DONE", source: "MODEL", content: "PRIVATE" };
  writeFileSync(
    file,
    [
      { ...row, step_index: 0 },
      { type: "USER_INPUT", step_index: 1 },
      { ...row, type: "RUN_COMMAND", step_index: 2 },
      { ...row, step_index: 3, content: "Here we go." },
      { ...row, status: "RUNNING", step_index: 4 },
    ]
      .map((r) => JSON.stringify(r))
      .join("\n"),
  );
  hook("PostInvocation");
  hook("Stop", { fullyIdle: false, terminationReason: "NO_TOOL_CALL" });
  assert.equal(readStatus(rec.terminal)?.status, "working");
  hook("Stop", { fullyIdle: true, terminationReason: "NO_TOOL_CALL" });
  assert.equal(
    companionStatus({ address: rec.terminal, state: "live", labels: { "companion.agent": rec.agent, "companion.spawn": rec.spawn } }),
    "done",
  );
  assert.deepEqual(
    readItems(rec.terminal).map((i) => i.text),
    ["Tell me more", "Here we go."],
  );
  assert.equal(readItems(rec.terminal).at(-1)?.face, "done");
  hook("PreInvocation", { initialNumSteps: 6 });
  hook("Stop", { terminationReason: "ERROR", error: "Provider offline" });
  assert.equal(readStatus(rec.terminal)?.failure?.text, "Provider offline");
  assert.deepEqual(
    readItems(rec.terminal).map((i) => i.text),
    ["Tell me more", "Here we go.", "Tell me more"],
  );
  const archive = readFileSync(join(root, "transcripts/antigravity", id + ".jsonl"), "utf8");
  assert.match(archive, /Here we go/);
  assert.doesNotMatch(archive, /PRIVATE|companion directory/i);
});

test("resume keeps user options, drops the old conversation and never replays the launch prompt", () => {
  const flags = freshArgs(["--conversation", "old", "-i", "task", "--model", "custom", "-c", "--prompt-interactive=another"], agy.id);
  assert.deepEqual([...flags, ...resumeArgs(agy.id, id)], ["--model", "custom", "--conversation", id]);
  writeSpawn({ ...rec, sessionId: id });
  const tap = (hookEventName: string) =>
    runTap(args, process.env, () => JSON.stringify({ ...base, hookEventName, terminationReason: "USER_CANCELED" }));
  tap("PreInvocation");
  tap("Stop");
  assert.equal(readStatus(rec.terminal)?.status, "idle");
});

test("Antigravity status line accepts only the active conversation's cumulative totals and optional cost", () => {
  writeSpawn({ ...rec, sessionId: id });
  const report = (conversation_id: string, cost?: number) =>
    runTap(["antigravity", "statusline", "--spawn", rec.spawn], process.env, () =>
      JSON.stringify({
        conversation_id,
        context_window: { total_input_tokens: 300, total_output_tokens: 75, current_usage: { cache_read_input_tokens: 100 } },
        cost: { total_usd: cost },
      }),
    );
  const usage = () => JSON.parse(readFileSync(join(root, "vitals", "t4.json"), "utf8")).usage;
  report(id);
  assert.deepEqual(usage(), { input: 300, output: 75, cached: 0, cacheWrite: 0 });
  report(id, 1.25);
  report("another", 3);
  assert.equal(usage().cost, 1.25);
});
