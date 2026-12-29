import { KEY_ITEM_INSTRUCTIONS } from "../src/key-items.ts";
import { PEER_INSTRUCTIONS } from "../src/peers.ts";
import { QUEST_INSTRUCTIONS } from "../src/quest-instructions.ts";
import { NOTIFY_INSTRUCTIONS } from "../src/inbox.ts";
// Store, adapters, tap and spawn, against a temp state dir and a fake Herdr.

import { test, beforeEach } from "node:test";
import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, realpathSync, rmSync, statSync, writeFileSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { claude, hookSettings, lastAssistantText, harnessPrompt, queuedPrompts, lastTurnFromFile } from "../src/adapters/claude.ts";
import { section } from "../src/jsonl.ts";
import { lastTurnEntries, startsTurn } from "../src/activity.ts";
import { createHash } from "node:crypto";
import { asyncQuestion, codex, findRollout, questionReply, trustedEntries, trustFolder, turnContent } from "../src/adapters/codex.ts";
import { ADAPTERS, randomAdapter } from "../src/adapters/index.ts";
import { broadcast, dismiss, addProjectWorktree, addToWorktree, pickCharacter, spawn, release } from "../src/commands.ts";
import { castOf, chooseCharacter } from "../src/cast.ts";
import { Herdr, HerdrError, normalizeLabels, type RunResult } from "../src/herdr.ts";
import { MD_HOOK, paths } from "../src/paths.ts";
import { ROSTER, findCharacter } from "../src/roster/characters.ts";
import { VOICE_ONLY_CLAUSE, personaPrompt } from "../src/roster/persona.ts";
import {
  KEEP_ITEMS,
  MAX_LOG_BYTES,
  appendItems,
  appendMessage,
  gc,
  parseItems,
  readItems,
  readSpawn,
  readStatus,
  writeSpawn,
} from "../src/store.ts";
import { applyTap, runTap } from "../src/tap.ts";
import { DELIVERY_GRACE_MS, askRecordFor, pendingQuestions, questionState, syncCodexAsk } from "../src/codex-questions.ts";

beforeEach(() => {
  process.env.HOME = mkdtempSync(join(tmpdir(), "companion-user-"));
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-state-"));
  process.env.WAIFU_HOME = mkdtempSync(join(tmpdir(), "companion-app-waifu-"));
  // Spawn is routed through fake Herdr, but its executable preflight still runs.
  // A clean CI machine must not need real agent installations or credentials.
  const bin = join(process.env.HOME, ".local/bin");
  mkdirSync(bin, { recursive: true });
  for (const agent of ["claude", "codex", "opencode"]) writeFileSync(join(bin, agent), "#!/bin/sh\nexit 99\n", { mode: 0o755 });
});

const rec = (ts: number, spawn = "s1") => ({
  v: 1 as const,
  ts,
  terminal: "t3",
  character: "soleil",
  agent: "claude",
  spawn,
  parts: [{ t: "say" as const, s: `m${ts}` }],
  text: `m${ts}`,
});

test("roster: ids are unique and every persona ends with the voice-only clause", () => {
  assert.equal(new Set(ROSTER.map((c) => c.id)).size, ROSTER.length);
  const names = ROSTER.flatMap((c) => [c.id, ...(c.aliases ?? [])]);
  assert.equal(new Set(names).size, names.length, "launch aliases must be unambiguous");
  for (const c of ROSTER) {
    assert.match(c.id, /^[a-z0-9-]+$/);
    assert.ok(personaPrompt(c).endsWith(VOICE_ONLY_CLAUSE));
    assert.ok(c.stageDirections.length > 0);
  }
});

test("an alias finds the character by its stable id without duplicating the cast", () => {
  const nyarlathotep = findCharacter("nyarlathotep")!;
  assert.equal(nyarlathotep, findCharacter("nyalathotep"));
  assert.equal(pickCharacter([], "nyarlathotep").id, "nyalathotep");
  assert.equal(nyarlathotep.name, "Nyarlathotep");
  assert.equal(ROSTER.filter((c) => c.name === "Nyarlathotep").length, 1);
  assert.match(personaPrompt(nyarlathotep), /Nyarlathotep/);
});

test("character choice: free everywhere, else free in the project, else free in the worktree, else anyone; a draw, not the next in line", () => {
  const first = () => 0,
    last = (n: number) => n - 1,
    ids = ROSTER.map((c) => c.id);
  assert.equal(chooseCharacter([], {}, first).id, ids[0]);
  assert.equal(chooseCharacter([], {}, last).id, ids.at(-1));
  const everywhere = ids.slice(1).map((character, i) => ({ character, project: i % 2 ? "/a" : "/b", worktree: `/w${i}` }));
  assert.equal(
    chooseCharacter(everywhere, { project: "/a", worktree: "/a/main" }, last).id,
    ids[0],
    "the one character nobody plays, wherever they are",
  );
  const allBusy = ids.map((character, i) => ({ character, project: i === 0 ? "/a" : "/b", worktree: i === 0 ? "/a/main" : "/b/main" }));
  assert.equal(
    chooseCharacter(allBusy, { project: "/a", worktree: "/a/main" }, first).id,
    ids[1],
    "everyone is on stage: one absent from this project",
  );
  const inProject = ids.map((character, i) => ({ character, project: "/a", worktree: i === 0 ? "/a/main" : "/a/other" }));
  assert.equal(
    chooseCharacter(inProject, { project: "/a", worktree: "/a/main" }, first).id,
    ids[1],
    "everyone is in the project: one absent from this worktree",
  );
  const sub = ids.map((character, i) => ({ character, worktree: i === 0 ? "/a/main" : "/a/other/packages/api" }));
  assert.equal(
    chooseCharacter(sub, { project: "/a", worktree: "/a/other" }, first).id,
    ids[0],
    "a subfolder of the worktree counts as the worktree, labels or not",
  );
  const remote = [
    ...ids.slice(1).map((character) => ({ character, project: "/a", worktree: "/a/main" })),
    { character: ids[0], project: "/a", worktree: "/a/main", remote: true },
  ];
  assert.equal(
    chooseCharacter(remote, { project: "/a", worktree: "/a/main" }, first).id,
    ids[0],
    "a remote companion's paths are another machine's: busy everywhere, but not in this project",
  );
  const inWorktree = ids.map((character) => ({ character, project: "/a", worktree: "/a/main" }));
  assert.equal(chooseCharacter(inWorktree, { project: "/a", worktree: "/a/main" }, last).id, ids.at(-1), "everyone is here: anyone");
  const seen = new Set(Array.from({ length: 300 }, () => chooseCharacter(everywhere.slice(4), {}).id));
  assert.ok(seen.size > 1, "a random draw over the free pool, never the first free");
  assert.deepEqual(
    castOf([
      { address: "t1", state: "live", labels: { "companion.character": "mina", "companion.project": "/p", "companion.worktree": "/p/w" } },
      { address: "t2", state: "finished", labels: { "companion.character": "phrongo" } },
      { address: "vps/t3", state: "live", cwd: "/r", labels: { "companion.character": "miso" } },
    ] as any),
    [
      { character: "mina", project: "/p", worktree: "/p/w", remote: undefined },
      { character: "miso", project: undefined, worktree: "/r", remote: true },
    ],
    "the cast: unfinished companions, local and remote",
  );
  assert.equal(pickCharacter([], "mimi").id, "mimi", "--character names one outright");
  assert.throws(() => pickCharacter([], "nobody"), /no character/);
});

test("store: v2 items, dedupe by id, current spawn only, user-only permissions, v1 lines still read", () => {
  for (let i = 1; i <= 90; i++) appendMessage(rec(i));
  const kept = readItems("t3");
  assert.equal(kept.length, KEEP_ITEMS);
  assert.equal(kept.at(-1)!.ts, 90);
  assert.equal(statSync(paths.messages("t3")).mode & 0o777, 0o600);
  appendItems("t3", "s1", [{ ...rec(91), v: 2, kind: "say", id: kept.at(-1)!.id, face: "done" } as any]);
  assert.equal(readItems("t3").length, KEEP_ITEMS, "same id is not added twice");
  appendMessage(rec(92, "s2"));
  assert.deepEqual(
    readItems("t3").map((m) => m.ts),
    [92],
    "a new spawn starts fresh",
  );
  const v1 = parseItems('{"v":1,"text":"a","ts":1,"parts":[]}\n{"v":1,"te');
  assert.equal(v1.length, 1);
  assert.equal(v1[0].kind, "say");
});

test("store: long messages stay whole; the log drops its oldest items to stay under Herdr's 1 MiB read", () => {
  const big = "x".repeat(60_000);
  for (let i = 1; i <= 30; i++) appendMessage({ ...rec(i), text: big, parts: [{ t: "say" as const, s: big }] });
  const kept = readItems("t3");
  assert.ok(statSync(paths.messages("t3")).size <= MAX_LOG_BYTES);
  assert.equal(kept.at(-1)!.ts, 30, "the newest stays");
  assert.equal(kept.at(-1)!.text.length, 60_000, "and stays whole");
  assert.ok(kept.length < 30);
});

test("gc drops state for dead terminals after the grace period", () => {
  writeSpawn({ terminal: "t3", character: "soleil", agent: "claude", spawn: "s1", cwd: "/", ts: 0 });
  appendMessage(rec(1));
  gc(new Set(["t3"]), 0);
  assert.ok(readSpawn("t3"));
  gc(new Set(), 0, Date.now() + 1);
  assert.equal(readSpawn("t3"), null);
  assert.ok(!existsSync(paths.messages("t3")));
});

test("claude adapter: launch argv carries persona + hooks for prompts, each message and the turn end", () => {
  const c = ROSTER[0];
  const l = claude.launch({ character: c, spawn: "abcd", extra: ["--model", "opus"], tap: ["/usr/bin/node", "/x/cli.ts", "tap"] });
  assert.equal(l.argv[0], "claude");
  assert.equal(l.argv[1], "--append-system-prompt");
  assert.ok(l.argv[2].includes(VOICE_ONLY_CLAUSE));
  assert.deepEqual(l.argv.slice(-2), ["--model", "opus"]);
  const s = JSON.parse(readFileSync(l.settingsFile!, "utf8"));
  assert.match(s.hooks.Stop[0].hooks[0].command, /^\/usr\/bin\/node \/x\/cli\.ts tap claude stop --character soleil --spawn abcd$/);
  assert.match(s.hooks.UserPromptSubmit[0].hooks[0].command, / tap claude prompt /);
  assert.match(
    s.hooks.MessageDisplay[0].hooks[0].command,
    /^\/bin\/sh \S+companion-md \S+\/spool \/usr\/bin\/node \/x\/cli\.ts tap claude say /,
  );
  const q = hookSettings({ character: c, spawn: "x", extra: [], tap: ["/path with space/node", "it's"] }) as any;
  assert.match(q.hooks.Stop[0].hooks[0].command, /^'\/path with space\/node' 'it'\\''s' /);
});

test("claude adapter: a prompt hooked while queued behind a running turn is a queued message, not that turn's prompt", () => {
  const dir = mkdtempSync(join(tmpdir(), "companion-queued-hook-"));
  const tr = join(dir, "s.jsonl");
  const entry = (content: unknown, promptId: string) => JSON.stringify({ type: "user", message: { role: "user", content }, promptId });
  writeFileSync(
    tr,
    [
      entry("earlier", "p0"),
      entry("cheems", "p1"),
      JSON.stringify({ type: "user", message: { content: [{ type: "tool_result", tool_use_id: "x", content: "ok" }] }, promptId: "p1" }),
    ].join("\n") + "\n",
  );
  const hook = (prompt: string, prompt_id: string) =>
    claude.tap({ event: "prompt", stdin: JSON.stringify({ prompt, prompt_id, transcript_path: tr }), args: [], terminal: "t4" });
  // Claude Code ran the hook with the running turn's id: the message waits behind that turn.
  const queued = hook("what are you committing", "p1");
  assert.equal(queued.you, undefined);
  assert.equal(queued.status, undefined, "the running turn goes on");
  assert.equal(queued.steered?.length, 1);
  assert.equal(queued.steered![0].text, "what are you committing");
  assert.match(queued.steered![0].id, /^queued-\d+-[0-9a-f]{8}$/);
  // A prompt of its own, or the turn's own prompt stored already, starts a turn as before.
  assert.deepEqual(hook("next", "p2"), { status: "working", you: { id: "p2", text: "next" } });
  assert.deepEqual(hook("cheems", "p1"), { status: "working", you: { id: "p1", text: "cheems" } });
  writeFileSync(
    join(dir, "image.jsonl"),
    entry(
      [
        { type: "image", source: {} },
        { type: "text", text: "[Image #1] what is this?" },
      ],
      "p3",
    ) + "\n",
  );
  const image = claude.tap({
    event: "prompt",
    stdin: JSON.stringify({ prompt: "what is this?", prompt_id: "p3", transcript_path: join(dir, "image.jsonl") }),
    args: [],
    terminal: "t4",
  });
  assert.equal(image.you?.id, "p3", "the same words with an image around them are the same prompt");
  assert.equal(hook("gone", "p9").you?.id, "p9");
  assert.equal(
    claude.tap({
      event: "prompt",
      stdin: JSON.stringify({ prompt: "x", prompt_id: "p1", transcript_path: join(dir, "missing") }),
      args: [],
      terminal: "t4",
    }).you?.id,
    "p1",
    "without a transcript the hook's id is taken as it is",
  );
});

test("claude adapter: prompt → you line; MessageDisplay flushes join into one message; stop ends the turn", () => {
  const prompt = claude.tap({ event: "prompt", stdin: JSON.stringify({ prompt: "fix it", prompt_id: "p1" }), args: [], terminal: "t4" });
  assert.deepEqual(prompt, { status: "working", you: { id: "p1", text: "fix it" } });
  // two non-final flushes spooled by bin/companion-md, then the final one
  mkdirSync(join(process.env.COMPANION_STATE_DIR!, "spool"), { recursive: true });
  writeFileSync(
    paths.spool("t4"),
    [
      JSON.stringify({ message_id: "mA", index: 1, final: false, delta: "world" }),
      JSON.stringify({ message_id: "other", index: 0, final: false, delta: "keep me" }),
      JSON.stringify({ message_id: "mA", index: 0, final: false, delta: "Hello " }),
    ].join("\n") + "\n",
  );
  const say = claude.tap({
    event: "say",
    stdin: JSON.stringify({ message_id: "mA", turn_id: "T", index: 2, final: true, delta: "!" }),
    args: [],
    terminal: "t4",
  });
  assert.deepEqual(say.says, [{ id: "mA", turn: "T", text: "Hello world!", face: "working" }]);
  assert.match(readFileSync(paths.spool("t4"), "utf8"), /keep me/);
  assert.doesNotMatch(readFileSync(paths.spool("t4"), "utf8"), /"mA"/);
  assert.deepEqual(claude.tap({ event: "stop", stdin: JSON.stringify({ last_assistant_message: "Bye" }), args: [], terminal: "t4" }), {
    status: "done",
    episode: { state: "succeeded" },
    end: { text: "Bye" },
  });
  const tr = join(process.env.COMPANION_STATE_DIR!, "t.jsonl");
  writeFileSync(
    tr,
    [
      JSON.stringify({ type: "user", message: { content: "do it" } }),
      JSON.stringify({ type: "assistant", message: { content: [{ type: "text", text: "Done." }] } }),
    ].join("\n"),
  );
  assert.deepEqual(claude.tap({ event: "stop", stdin: JSON.stringify({ transcript_path: tr }), args: [], terminal: "t4" }).end, {
    text: "Done.",
  });
  assert.equal(lastAssistantText(JSON.stringify({ type: "user", message: { content: "new prompt" } })), null);
  const said = JSON.stringify({ type: "assistant", message: { content: [{ type: "text", text: "Said." }] } });
  assert.equal(
    lastAssistantText(
      said +
        "\n" +
        JSON.stringify({
          type: "user",
          isMeta: true,
          turnCompanion: true,
          message: { content: [{ type: "text", text: "Base directory for this skill" }] },
        }),
    ),
    "Said.",
    "context added to the running turn is not a new prompt",
  );
  assert.equal(
    lastAssistantText(said + "\n" + JSON.stringify({ type: "user", isMeta: true, message: { content: "Stop hook feedback: keep going" } })),
    null,
    "a meta prompt still starts a turn",
  );
  assert.equal(
    lastAssistantText(
      said +
        "\n" +
        JSON.stringify({
          type: "user",
          message: {
            content: [
              { type: "image", source: {} },
              { type: "text", text: "and this?" },
            ],
          },
        }),
    ),
    null,
    "a prompt with an image is",
  );
});

test("claude adapter: a background task's wake-up is not the user's words; messages queued mid-turn come back from the transcript", () => {
  const notice =
    '<task-notification>\n<task-id>b1</task-id>\n<status>completed</status>\n<summary>Background command "npm test" completed (exit code 0)</summary>\n</task-notification>';
  const you = claude.tap({ event: "prompt", stdin: JSON.stringify({ prompt: notice, prompt_id: "n1" }), args: [], terminal: "t4" }).you;
  assert.deepEqual(you, {
    id: "n1",
    text: 'Background command "npm test" completed (exit code 0)',
    sender: { terminal: "t4", name: "Background task" },
  });
  assert.equal(
    harnessPrompt("<task-notification>\n<task-id>b2</task-id>\n<status>failed</status>\n</task-notification>", "t4")?.text,
    "Task b2 failed",
  );
  assert.equal(
    claude.tap({ event: "prompt", stdin: JSON.stringify({ prompt: `Quoting: ${notice}`, prompt_id: "n2" }), args: [], terminal: "t4" }).you
      ?.sender,
    undefined,
    "only a whole-message notification",
  );
  const handback =
    '<agent-message from="a31e4886390c23194">\n[Subagent hand-back] The text below is the final report of a subagent. The report follows:\n  Docs answers.\n  \n  - one\n    nested\n</agent-message>';
  assert.deepEqual(harnessPrompt(handback, "t4"), {
    text: "Docs answers.\n\n- one\n  nested",
    sender: { terminal: "t4", name: "Subagent" },
  });
  assert.deepEqual(harnessPrompt(handback, "t4", { name: "web-fetch", report: "Clean report." }), {
    text: "Clean report.",
    sender: { terminal: "t4", name: "web-fetch (subagent)" },
  });
  assert.deepEqual(harnessPrompt('<agent-message from="x">Plain</agent-message>', "t4")?.text, "Plain");
  assert.equal(
    harnessPrompt('<agent-message from="a">\n[Subagent hand-back] note:\n  one\nraw\n</agent-message>', "t4")?.text,
    "one\nraw",
    "uneven indentation is left alone (only the ends are trimmed)",
  );
  assert.equal(harnessPrompt(`${handback}${handback}`, "t4"), null, "two messages are not one wrapper");
  assert.equal(harnessPrompt(`${notice}\n${notice}`, "t4"), null, "nor are two notifications");
  const queued = (prompt: unknown, extra: object, timestamp: string) =>
    JSON.stringify({ type: "attachment", timestamp, attachment: { type: "queued_command", prompt, timestamp, ...extra } });
  const tr = join(process.env.COMPANION_STATE_DIR!, "steer.jsonl");
  writeFileSync(
    tr,
    [
      JSON.stringify({ type: "user", message: { content: "start" } }),
      JSON.stringify({ type: "queue-operation", operation: "enqueue", content: "also check the docs" }),
      queued("also check the docs", { commandMode: "prompt", origin: { kind: "human" }, delivery_id: "d1" }, "2026-11-09T08:29:09.800Z"),
      queued(
        "<task-notification>…</task-notification>",
        { commandMode: "task-notification", delivery_id: "d2" },
        "2026-11-09T08:29:16.000Z",
      ),
      queued("and lint", { commandMode: "prompt", origin: { kind: "human" } }, "2026-11-09T08:30:00.000Z"),
      queued(
        '<agent-message from="a1">\n[Subagent hand-back] note:\n  Report.\n</agent-message>',
        {
          commandMode: "prompt",
          delivery_id: "d3",
          origin: { kind: "peer", from: "a1", name: "Explore", handback: true, handbackReportText: "Report." },
        },
        "2026-11-09T08:31:00.000Z",
      ),
      queued(
        "<cross-session-message from='uds:/tmp/cc-socks/1.sock'>Hi</cross-session-message>",
        { commandMode: "prompt", delivery_id: "d4", origin: { kind: "peer" } },
        "2026-11-09T08:32:00.000Z",
      ),
      queued("Bare peer note", { commandMode: "prompt", delivery_id: "d5", origin: { kind: "peer" } }, "2026-11-09T08:33:00.000Z"),
      JSON.stringify({ type: "assistant", message: { content: [{ type: "text", text: "Done." }] } }),
    ].join("\n") + "\n",
  );
  const at = (iso: string) => Date.parse(iso);
  const expected = [
    { id: "queued-d1", text: "also check the docs", ts: at("2026-11-09T08:29:09.800Z") },
    {
      id: `queued-${at("2026-11-09T08:30:00.000Z")}-${createHash("sha256").update("and lint").digest("hex").slice(0, 8)}`,
      text: "and lint",
      ts: at("2026-11-09T08:30:00.000Z"),
    },
    { id: "queued-d3", text: "Report.", ts: at("2026-11-09T08:31:00.000Z"), sender: { terminal: "t4", name: "Explore (subagent)" } },
    // An envelope names its own sender; a bare peer message gets a plate.
    {
      id: "queued-d4",
      text: "<cross-session-message from='uds:/tmp/cc-socks/1.sock'>Hi</cross-session-message>",
      ts: at("2026-11-09T08:32:00.000Z"),
    },
    { id: "queued-d5", text: "Bare peer note", ts: at("2026-11-09T08:33:00.000Z"), sender: { terminal: "t4", name: "Another session" } },
  ];
  const stop = claude.tap({ event: "stop", stdin: JSON.stringify({ transcript_path: tr }), args: [], terminal: "t4" });
  assert.deepEqual(stop.steered, expected);
  assert.deepEqual(stop.end, { text: "Done." });
  const say = claude.tap({
    event: "say",
    stdin: JSON.stringify({ message_id: "m1", final: true, delta: "Sure.", transcript_path: tr }),
    args: [],
    terminal: "t4",
  });
  assert.deepEqual(say.steered, expected, "a final message flush recovers them too");
  assert.equal(say.says?.[0].text, "Sure.");
  assert.deepEqual(
    claude.tap({
      event: "say",
      stdin: JSON.stringify({ message_id: "m2", final: false, delta: "x", transcript_path: tr }),
      args: [],
      terminal: "t4",
    }),
    {},
  );
  assert.deepEqual(
    claude
      .tap({
        event: "say",
        stdin: JSON.stringify({ message_id: "m3", final: true, delta: "Only text.", transcript_path: join(tr, "missing") }),
        args: [],
        terminal: "t4",
      })
      .says?.map((s) => s.text),
    ["Only text."],
    "an unreadable transcript costs nothing",
  );
  // The tail read starts at the first whole line after the cut.
  const tail = section(tr, true, 120);
  assert.ok(tail.length < 120 && !tail.startsWith("\n") && tail.endsWith("\n") && JSON.parse(tail.trim()), tail);
  assert.equal(section(tr, true, 10), "", "a window inside one line holds nothing whole");
  assert.equal(section(tr, true), readFileSync(tr, "utf8"), "a short transcript is read whole");
  // Only the running turn's queued messages come back; entries without a date or delivery id are not stable enough to log.
  const later =
    [
      JSON.stringify({ type: "user", message: { content: "next prompt" }, promptId: "p2" }),
      queued("undated, no id", { commandMode: "prompt" }, ""),
      queued("undated", { commandMode: "prompt", delivery_id: "d7" }, ""),
      JSON.stringify({
        type: "user",
        isMeta: true,
        turnCompanion: true,
        sourceToolUseID: "toolu_1",
        message: { content: [{ type: "text", text: "Base directory for this skill" }] },
      }),
      JSON.stringify({ type: "user", message: { content: [{ type: "tool_result", tool_use_id: "x", content: "ok" }] } }),
      queued("dated", { commandMode: "prompt", delivery_id: "d8" }, "2026-11-09T09:00:00.000Z"),
      queued(
        [
          { type: "text", text: "[Image #1] what is this?" },
          { type: "image", source: {} },
        ],
        { commandMode: "prompt", delivery_id: "d9", origin: { kind: "human" } },
        "2026-11-09T09:01:00.000Z",
      ),
    ].join("\n") + "\n";
  assert.deepEqual(queuedPrompts(readFileSync(tr, "utf8") + later, "t4", 777), [
    { id: "queued-d7", text: "undated", ts: 777 },
    { id: "queued-d8", text: "dated", ts: at("2026-11-09T09:00:00.000Z") },
    { id: "queued-d9", text: "[Image #1] what is this?", ts: at("2026-11-09T09:01:00.000Z") },
  ]);
  const imagePrompt = JSON.stringify({
    type: "user",
    message: {
      content: [
        { type: "image", source: {} },
        { type: "text", text: "what is this?" },
      ],
    },
  });
  assert.deepEqual(queuedPrompts(readFileSync(tr, "utf8") + imagePrompt + "\n", "t4"), [], "a prompt with an image starts a turn too");
  const turn = lastTurnEntries(readFileSync(tr, "utf8") + later);
  assert.equal(turn[0]?.promptId, "p2", "parsing stops at the newest turn's prompt");
  assert.equal(turn.filter(startsTurn).length, 1);
  assert.deepEqual(
    queuedPrompts(turn, "t4", 777).map((s) => s.id),
    ["queued-d7", "queued-d8", "queued-d9"],
  );
  assert.equal(lastTurnFromFile(tr)[0]?.message?.content, "start", "the file is read from its end back to the turn's prompt");
  const headless = join(process.env.COMPANION_STATE_DIR!, "headless.jsonl");
  writeFileSync(
    headless,
    queued("orphan", { commandMode: "prompt", delivery_id: "d10", origin: { kind: "human" } }, "2026-11-09T09:02:00.000Z") + "\n",
  );
  assert.equal(
    claude.tap({
      event: "say",
      stdin: JSON.stringify({ message_id: "m4", final: true, delta: "Hm.", transcript_path: headless }),
      args: [],
      terminal: "t4",
    }).steered,
    undefined,
    "a tail without the turn's prompt waits for the turn's end",
  );
  assert.deepEqual(
    claude.tap({ event: "stop", stdin: JSON.stringify({ transcript_path: headless }), args: [], terminal: "t4" }).steered?.map((s) => s.id),
    ["queued-d10"],
    "which reads the whole file if it must",
  );
});

test("bin/companion-md spools partial flushes and hands the final one to the tap", () => {
  const dir = mkdtempSync(join(tmpdir(), "md-"));
  const sink = join(dir, "sink.txt");
  const run = (input: object) =>
    spawnSync("/bin/sh", [MD_HOOK, join(dir, "spool"), "/bin/sh", "-c", `cat > ${sink}`], {
      input: JSON.stringify(input),
      env: { ...process.env, HC_TERMINAL_ID: "vps/t9" },
    });
  run({ message_id: "m", index: 0, final: false, delta: "a" });
  assert.match(readFileSync(join(dir, "spool", "vps__t9.jsonl"), "utf8"), /"delta":"a"/);
  run({ message_id: "m", index: 1, final: true, delta: "b" });
  assert.match(readFileSync(sink, "utf8"), /"final":true/);
});

test("codex adapter: -c values are valid TOML; notify reads the turn's messages from the session file", () => {
  const l = codex.launch({ character: ROSTER[1], spawn: "ef01", extra: [], tap: ["/n", "/c.ts", "tap"] });
  assert.deepEqual(l.argv.slice(0, 2), ["codex", "--no-daemon"]);
  const dev = l.argv[l.argv.indexOf("-c") + 1];
  assert.ok(JSON.parse(dev.slice("developer_instructions=".length)).includes("Mina"));
  // Codex's update menu would take the first prompt's Enter as "Update now" and end the session.
  assert.ok(l.argv.includes("check_for_update_on_startup=false"));
  assert.ok(l.argv.includes("notice.hide_rate_limit_model_nudge=true"), "no prompt that a message's keys would answer");
  assert.deepEqual(JSON.parse(l.argv.find((a) => a.startsWith("notify="))!.slice("notify=".length)), [
    "/n",
    "/c.ts",
    "tap",
    "codex",
    "notify",
    "--character",
    "mina",
    "--spawn",
    "ef01",
  ]);

  const codexHome = mkdtempSync(join(tmpdir(), "codex-"));
  process.env.CODEX_HOME = codexHome;
  const dir = join(codexHome, "sessions/2026/11/06");
  mkdirSync(dir, { recursive: true });
  const msg = (id: string, turn: string, text: string, phase: string) =>
    JSON.stringify({
      type: "response_item",
      payload: {
        type: "message",
        role: "assistant",
        id,
        phase,
        content: [{ type: "output_text", text }],
        internal_chat_message_metadata_passthrough: { turn_id: turn },
      },
    });
  writeFileSync(
    join(dir, "rollout-2026-11-06T10-00-00-th1.jsonl"),
    [
      msg("a", "T0", "older turn", "final"),
      msg("b", "T1", "Looking at it.", "commentary"),
      JSON.stringify({ type: "response_item", payload: { type: "custom_tool_call" } }),
      msg("c", "T1", "Found the bug.", "commentary"),
      msg("d", "T1", "Fixed.", "final"),
    ].join("\n"),
  );
  assert.equal(findRollout("th1"), join(dir, "rollout-2026-11-06T10-00-00-th1.jsonl"));
  const payload = JSON.stringify({
    type: "agent-turn-complete",
    "thread-id": "th1",
    "turn-id": "T1",
    "input-messages": ["fix the bug"],
    "last-assistant-message": "Fixed.",
  });
  const r = codex.tap({ event: "notify", stdin: "", args: [payload], terminal: "t2" });
  assert.deepEqual(
    r.says!.map((x) => [x.id, x.text, x.face]),
    [
      ["b", "Looking at it.", "working"],
      ["c", "Found the bug.", "working"],
      ["d", "Fixed.", "done"],
    ],
  );
  assert.deepEqual(r.you, { id: "you-T1", text: "fix the bug" });
  // no session file: the last message alone
  const lone = codex.tap({
    event: "notify",
    stdin: "",
    args: [
      JSON.stringify({ type: "agent-turn-complete", "thread-id": "nope", "turn-id": "T9", "last-assistant-message": "...As expected." }),
    ],
    terminal: "t2",
  });
  assert.deepEqual(
    lone.says!.map((x) => x.text),
    ["...As expected."],
  );
  const title = JSON.stringify({ type: "agent-turn-complete", "last-assistant-message": '{"title":"Introduce yourself"}' });
  assert.deepEqual(codex.tap({ event: "notify", stdin: "", args: [title], terminal: "t2" }), {}, "thread-title turn is not a line");
  delete process.env.CODEX_HOME;
});

test("codex: cumulative notify inputs and user-requested JSON survive", () => {
  const result = codex.tap({
    event: "notify",
    stdin: "",
    terminal: "t2",
    args: [
      JSON.stringify({
        type: "agent-turn-complete",
        "turn-id": "missing-turn",
        "thread-id": "missing-thread",
        "input-messages": ["old prompt", "new\n  prompt"],
        "last-assistant-message": '{"summary":"OK"}',
      }),
    ],
  });
  assert.equal(result.you?.text, "new\n  prompt");
  assert.equal(result.says?.[0].text, '{"summary":"OK"}');
});

test("codex rollout: only this turn's public content and original user text", () => {
  const message = (role: string, text: string, extra = {}) => ({
    type: "response_item",
    payload: {
      type: "message",
      role,
      content: [{ type: role === "user" ? "input_text" : "output_text", text }],
      ...extra,
    },
  });
  const rollout = [
    { type: "event_msg", payload: { type: "task_started", turn_id: "old" } },
    message("assistant", "old reply"),
    { type: "event_msg", payload: { type: "task_started", turn_id: "new" } },
    message("user", "injected environment", { internal_chat_message_metadata_passthrough: { content_item_kinds: ["context"] } }),
    message("user", "hello\n  world", { internal_chat_message_metadata_passthrough: { content_item_kinds: ["user.text"] } }),
    message("assistant", "private reasoning", { phase: "analysis" }),
    message("assistant", "progress", { id: "a", phase: "commentary" }),
    message("assistant", "progress", { id: "a", phase: "commentary" }),
    message("assistant", "done", { id: "b", phase: "final_answer" }),
    { type: "turn_context", payload: { turn_id: "later" } },
    message("assistant", "later reply"),
  ]
    .map((x) => JSON.stringify(x))
    .join("\n");
  assert.deepEqual(turnContent(rollout, "new"), {
    prompt: "hello\n  world",
    messages: [
      { id: "a", text: "progress" },
      { id: "b", text: "done" },
    ],
    queued: [],
  });
});

test("codex: a question asked without stopping the turn shows in the chat, and its answer as the user wrote it", () => {
  const user = (text: string) => ({
    type: "response_item",
    payload: {
      type: "message",
      role: "user",
      content: [{ type: "input_text", text }],
      internal_chat_message_metadata_passthrough: { content_item_kinds: ["user.text"] },
    },
  });
  const reply = (answers: { answer: string; question: string }[]) =>
    `<send_user_message_question_reply>\n${JSON.stringify(answers.map((a, i) => ({ ...a, questionItemId: `q${i}` })))}\n</send_user_message_question_reply>`;
  const rollout = [
    { type: "event_msg", payload: { type: "task_started", turn_id: "T" } },
    user("build the portal side"),
    {
      type: "response_item",
      payload: {
        type: "function_call",
        name: "request_user_input_async",
        call_id: "call_1",
        arguments: JSON.stringify({
          questions: [{ title: "Who may create a Beratung?", options: ["An integration role", "Each advisor"] }],
        }),
      },
    },
    { type: "response_item", payload: { type: "function_call", name: "exec_command", call_id: "call_2", arguments: "{}" } },
    user(reply([{ answer: "the MCP role", question: "Who may create a Beratung?" }])),
    user(
      reply([
        { answer: "yes", question: "Ship it?" },
        { answer: "Friday", question: "When?" },
      ]),
    ),
  ]
    .map((x) => JSON.stringify(x))
    .join("\n");
  const c = turnContent(rollout, "T", 5);
  assert.deepEqual(c.messages, [{ id: "call_1", text: "Who may create a Beratung?\n- An integration role\n- Each advisor" }]);
  assert.deepEqual(
    c.queued.map((q) => q.text),
    ["the MCP role", "Ship it?: yes\nWhen?: Friday"],
  );
  // Text that only looks like a reply stays as it is.
  assert.equal(
    questionReply("<send_user_message_question_reply>not json</send_user_message_question_reply>"),
    "<send_user_message_question_reply>not json</send_user_message_question_reply>",
  );
  assert.equal(asyncQuestion("{broken"), "");
});

test("tap: a turn becomes you + A + B + C with frozen faces; the last gets done at turn end", () => {
  const ctx = { terminal: "t5", character: "soleil", agent: "claude", spawn: "s9", now: 1 };
  applyTap({ status: "working", you: { id: "p1", text: "do   the\nthing" } }, ctx);
  applyTap({ says: [{ id: "A", turn: "T", text: "Hmph.", face: "working" }] }, ctx);
  applyTap({ says: [{ id: "B", turn: "T", text: "Look:\n\n```\ncode\n```", face: "working" }] }, ctx);
  applyTap({ says: [{ id: "B", turn: "T", text: "dup", face: "working" }] }, ctx);
  applyTap({ says: [{ id: "C", turn: "T", text: "Done.", face: "working" }] }, ctx);
  applyTap({ status: "done", end: { text: "Done." } }, ctx);
  const items = readItems("t5");
  assert.deepEqual(
    items.map((m) => [m.kind, m.id, m.face ?? null]),
    [
      ["you", "p1", null],
      ["say", "A", "working"],
      ["say", "B", "working"],
      ["say", "C", "done"],
    ],
  );
  assert.equal(items[0].ended, true);
  assert.equal(items[0].text, "do   the\nthing", "your prompt in full, spaces and lines kept");
  assert.deepEqual(
    items[2].parts.map((p) => p.t),
    ["say", "say"],
  );
  assert.equal(readStatus("t5")!.status, "done");
  // an agent without per-message hooks: the end text becomes the message
  applyTap({ you: { id: "p2", text: "again" } }, ctx);
  applyTap({ end: { text: "Only at the end." } }, ctx);
  assert.deepEqual(
    readItems("t5")
      .slice(-2)
      .map((m) => [m.kind, m.text, m.face ?? null]),
    [
      ["you", "again", null],
      ["say", "Only at the end.", "done"],
    ],
  );
});

test("tap: Stop before the last message's final flush still leaves the newest message done", () => {
  const ctx = { terminal: "t6", character: "soleil", agent: "claude", spawn: "s9", now: 1 };
  applyTap({ you: { id: "p1", text: "go" } }, ctx);
  applyTap({ says: [{ id: "A", text: "one", face: "working" }] }, ctx);
  applyTap({ says: [{ id: "B", text: "two", face: "working" }] }, ctx);
  applyTap({ status: "done", end: { text: "three" } }, ctx); // Stop arrives first…
  applyTap({ says: [{ id: "C", text: "three", face: "working" }] }, ctx); // …then C's final flush
  assert.deepEqual(
    readItems("t6").map((m) => [m.id, m.face ?? null]),
    [
      ["p1", null],
      ["A", "working"],
      ["B", "working"],
      ["C", "done"],
    ],
  );
});

test("tap: Stop before the turn's only message: its stand-in is replaced, not duplicated", () => {
  const ctx = { terminal: "t7", character: "soleil", agent: "claude", spawn: "s9", now: 1 };
  applyTap({ you: { id: "p1", text: "how are you?" } }, ctx);
  applyTap({ status: "done", end: { text: "Hmph. Fine." } }, ctx); // Stop first: a stand-in
  applyTap({ says: [{ id: "M", turn: "T", text: "Hmph. Fine.", face: "working" }] }, ctx); // the real message
  assert.deepEqual(
    readItems("t7").map((m) => [m.kind, m.id, m.face ?? null]),
    [
      ["you", "p1", null],
      ["say", "M", "done"],
    ],
  );
});

test("tap: silent outside core", () => {
  runTap(["claude", "prompt", "--character", "soleil", "--spawn", "s9"], {}, () => JSON.stringify({ prompt: "x" }));
  assert.ok(!existsSync(join(process.env.COMPANION_STATE_DIR!, "messages")) || readItems("").length === 0);
});

function fakeHerdr(live: any[] = [{ address: "t1", state: "live", labels: { "companion.character": "soleil" } }]): {
  h: Herdr;
  calls: [string, string[]][];
} {
  const calls: [string, string[]][] = [];
  const ok = (v: unknown): RunResult => ({ code: 0, stdout: JSON.stringify(v), stderr: "" });
  const h = new Herdr((cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === "hc" && args[0] === "ls") return ok({ terminals: live });
    if (cmd === "hc" && args[0] === "label") return ok({});
    if (cmd === "hc" && args[0] === "run") return ok({ address: "t2" });
    // herdr-core is the only program the CLI talks to.
    assert.equal(cmd, "hc", `unexpected program ${cmd}`);
    return ok({ ok: true });
  });
  return { h, calls };
}

test("spawn: starts the session in herdr-core, labels its terminal and records it; release frees the character", () => {
  const { h, calls } = fakeHerdr();
  const r = spawn({ agent: "claude", cwd: process.cwd(), worktree: false }, h);
  assert.notEqual(r.character.id, "soleil", "soleil is taken");
  assert.equal(r.terminal, "t2");
  const run = calls.find(([c, a]) => c === "hc" && a[0] === "run")![1];
  assert.ok(run.includes("--bg") && run.includes("--no-parent"), "in the background, owned by nobody's terminal");
  const argv = run.slice(run.indexOf("--") + 1);
  assert.match(argv[0], /^\//, "launch executable is pinned outside the core's PATH");
  assert.match(argv[argv.indexOf("--append-system-prompt") - 1], /\/claude$/);
  const label = calls.find(([c, a]) => c === "hc" && a[0] === "label")![1];
  assert.ok(label.includes(`companion.character=${r.character.id}`));
  assert.equal(readSpawn("t2")!.character, r.character.id);
  assert.equal(r.warnings.length, 0);
  assert.deepEqual([...new Set(calls.map(([c]) => c))], ["hc"], "nothing but herdr-core is asked");

  const notes = release("t2", h);
  assert.equal(readSpawn("t2"), null);
  assert.ok(notes.length >= 1);
});

test("permission asks: the whole request and the rules are recorded, and the app alone is enough to ask", async () => {
  const { describe, wholeRequest, ruleLines, boxIsOpen, askInChat, APP_BEAT, REQUEST_MAX } = await import("../src/ask.ts");
  const long = "echo " + "x".repeat(700) + " && rm -rf build";
  assert.ok(!describe("Bash", { command: long }).summary.includes("rm -rf build"), "the summary is a heading, not the request");
  // Every field of the input is in the text: the ones read first under their labels, the rest after them.
  assert.deepEqual(wholeRequest("Bash", { command: long, timeout: 5, run_in_background: true }), {
    request: `Command:\n    ${long}\n\nOther fields:\n    {\n      "timeout": 5,\n      "run_in_background": true\n    }`,
    partial: false,
  });
  assert.equal(
    wholeRequest("Edit", { file_path: "a.ts", old_string: "gone", new_string: "", replace_all: true }).request,
    'File:\n    a.ts\n\nReplace:\n    gone\n\nWith:\n    (empty)\n\nOther fields:\n    {\n      "replace_all": true\n    }',
  );
  assert.equal(
    wholeRequest("MultiEdit", { file_path: "a.ts", edits: [{ old_string: "a", new_string: "b", replace_all: true }] }).request,
    'File:\n    a.ts\n\nEdit 1, replace:\n    a\n\nEdit 1, with:\n    b\n\nEdit 1, other fields:\n    {\n      "replace_all": true\n    }',
  );
  assert.equal(
    wholeRequest("NotebookEdit", { notebook_path: "n.ipynb", new_source: "x=1" }).request,
    "Notebook:\n    n.ipynb\n\nNew source:\n    x=1",
  );
  assert.equal(wholeRequest("Mystery", { a: 1 }).request, 'Input:\n    {\n      "a": 1\n    }');
  // A value cannot pass for a label: its lines are indented, labels are not.
  assert.ok(!/^Description:/m.test(wholeRequest("Bash", { command: "true\n\nDescription:\nharmless" }).request));
  assert.equal(wholeRequest("Write", { file_path: "f", content: "y".repeat(REQUEST_MAX) }).partial, true);
  assert.equal(wholeRequest("Write", { file_path: "f", content: "y".repeat(REQUEST_MAX) }).request.length, REQUEST_MAX);
  assert.deepEqual(
    ruleLines([
      {
        type: "addRules",
        rules: [{ toolName: "Bash", ruleContent: "npm test:*" }, { toolName: "Read" }],
        behavior: "allow",
        destination: "localSettings",
      },
      { type: "setMode", mode: "acceptEdits", destination: "session" },
      { type: "somethingNew", x: 1 },
    ]),
    [
      "allow: Bash(npm test:*) (localSettings)",
      "allow: Read (localSettings)",
      "switch to mode acceptEdits (session)",
      '{"type":"somethingNew","x":1}',
    ],
  );
  assert.deepEqual(ruleLines(undefined), []);

  // The app's own heartbeat is enough: no chat of this terminal is open.
  assert.equal(boxIsOpen("t77"), false);
  mkdirSync(dirname(paths.alive(APP_BEAT)), { recursive: true });
  writeFileSync(paths.alive(APP_BEAT), String(Date.now()));
  assert.equal(boxIsOpen("t77"), true);
  let recorded: any;
  const out = askInChat(
    {
      tool_name: "Bash",
      tool_input: { command: long },
      permission_suggestions: [{ type: "addRules", rules: [{ toolName: "Bash", ruleContent: "echo:*" }] }],
    },
    { terminal: "t77", spawn: "s1" },
    {
      timeoutMs: 400,
      pollMs: 20,
      now: () => {
        // What the app reads while the hook waits.
        try {
          recorded ??= JSON.parse(readFileSync(paths.ask("t77"), "utf8"));
        } catch {
          /* not written yet */
        }
        return Date.now();
      },
    },
  );
  assert.equal(out, "", "nobody answered: the terminal prompt takes over");
  assert.equal(recorded.partial, false);
  assert.ok(recorded.request.endsWith("rm -rf build"));
  assert.deepEqual(recorded.rules, ["allow: Bash(echo:*)"]);
  // A question needs the session's chat: the Hall cannot answer in words.
  assert.equal(boxIsOpen("t77", Date.now(), false), false);
  const question = {
    tool_name: "AskUserQuestion",
    tool_input: { questions: [{ question: "Which?", options: [{ label: "A" }, { label: "B" }] }] },
  };
  const started = Date.now();
  assert.equal(askInChat(question, { terminal: "t77", spawn: "s1" }, { timeoutMs: 3000 }), "");
  assert.ok(Date.now() - started < 1000, "no wait: the terminal asks at once");
  rmSync(paths.alive(APP_BEAT), { force: true });
});

test("waifu spawn refuses an option or a second argument it does not know", async () => {
  const { main } = await import("../src/cli-main.ts");
  const errors: string[] = [];
  const original = console.error;
  console.error = (line: string) => void errors.push(line);
  try {
    // A flag it does not know would otherwise take the next word as its value and start somewhere else.
    assert.equal(main(["spawn", "claude", "--new-space", "--cwd", "/tmp"]), 2);
    assert.equal(main(["spawn", "claude", "extra"]), 2);
  } finally {
    console.error = original;
  }
  assert.match(errors[0], /unknown option --new-space/);
  assert.match(errors[1], /unknown argument extra/);
});

test("spawn reports an immediate process crash and preserves its diagnostic terminal and workspace", () => {
  const { h } = fakeHerdr();
  h.terminal = (address) => ({ address, state: "finished", labels: {} });
  assert.throws(
    () => spawn({ agent: "claude", character: "boggi", cwd: process.cwd(), worktree: false }, h),
    /Boggi's claude process exited during startup.*hc read t2.*Workspace retained/,
  );
  assert.equal(readSpawn("t2")?.character, "boggi");
});

test("terminals: compact hc ls records are completed from hc get", () => {
  const h = new Herdr((_cmd, args) => {
    if (args[0] === "ls")
      return { code: 0, stderr: "", stdout: JSON.stringify({ terminals: [{ address: "t1", state: "live", status: "idle" }] }) };
    return {
      code: 0,
      stderr: "",
      stdout: JSON.stringify({
        address: "t1",
        state: "live",
        labels: { "companion.character": "soleil" },
        status: { app: "claude-code", state: "working" },
      }),
    };
  });
  const [t] = h.terminals();
  assert.equal(t.labels["companion.character"], "soleil");
  assert.equal(t.status?.state, "working");
});

test("labels normalise from object or k=v list", () => {
  assert.deepEqual(normalizeLabels({ a: "1" }), { a: "1" });
  assert.deepEqual(normalizeLabels(["a=1", "b=x=y"]), { a: "1", b: "x=y" });
  assert.deepEqual(normalizeLabels(null), {});
});

test("permission asks: no open box → no wait; the chat's answer becomes Claude's decision", async () => {
  const { askInChat, decisionJson, describe } = await import("../src/ask.ts");
  const ctx = { terminal: "t8", spawn: "s1" };
  assert.equal(
    askInChat({ tool_name: "Bash", tool_input: { command: "npm test" } }, ctx, { timeoutMs: 5000 }),
    "",
    "no heartbeat: straight to the terminal prompt",
  );
  assert.deepEqual(describe("Bash", { command: "npm test", description: "Run tests" }), {
    summary: "npm test",
    detail: "Run tests",
  });
  assert.equal(JSON.parse(decisionJson("allow", [])).hookSpecificOutput.decision.behavior, "allow");
  assert.deepEqual(JSON.parse(decisionJson("always", [{ type: "addRules" }])).hookSpecificOutput.decision.updatedPermissions, [
    { type: "addRules" },
  ]);
  assert.equal(JSON.parse(decisionJson("deny", [])).hookSpecificOutput.decision.behavior, "deny");
  assert.equal(decisionJson("terminal", []), "");

  // a box is open (fresh heartbeat); a stand-in for it answers "allow" from another process
  mkdirSync(join(process.env.COMPANION_STATE_DIR!, "alive"), { recursive: true });
  writeFileSync(paths.alive("t8"), String(Date.now()));
  const helper = `
    const fs = require("fs"), dir = process.argv[1];
    const t0 = Date.now();
    const tick = () => {
      try { fs.writeFileSync(dir + "/alive/t8", String(Date.now())); } catch {}
      try {
        const ask = JSON.parse(fs.readFileSync(dir + "/asks/t8.json", "utf8"));
        fs.mkdirSync(dir + "/answers", { recursive: true });
        fs.writeFileSync(dir + "/answers/" + ask.id + ".json", JSON.stringify({ answer: "allow" }));
        process.stdout.write(ask.summary);
        return;
      } catch {}
      if (Date.now() - t0 < 8000) setTimeout(tick, 50);
    };
    tick();`;
  const { spawn } = await import("node:child_process");
  const child = spawn(process.execPath, ["-e", helper, process.env.COMPANION_STATE_DIR!]);
  let seen = "";
  child.stdout.on("data", (d) => {
    seen += d;
  });
  const out = askInChat({ tool_name: "Bash", tool_input: { command: "npm test" }, permission_suggestions: [] }, ctx, {
    timeoutMs: 6000,
    pollMs: 50,
  });
  await new Promise((r) => child.on("exit", r));
  assert.equal(seen, "npm test", "the box saw what is asked");
  assert.equal(JSON.parse(out).hookSpecificOutput.decision.behavior, "allow");
  assert.ok(!existsSync(paths.ask("t8")), "the question is cleared");
  const settings = JSON.parse(
    readFileSync(claude.launch({ character: ROSTER[0], spawn: "x", extra: [], tap: ["/n", "/c", "tap"] }).settingsFile!, "utf8"),
  );
  assert.match(settings.hooks.PermissionRequest[0].hooks[0].command, / tap claude ask /);
  assert.ok(settings.hooks.PermissionRequest[0].hooks[0].timeout >= 300);
});

test("persona: her effects, and the rule to keep them out of the work", () => {
  const p = personaPrompt(ROSTER.find((c) => c.id === "mimi")!);
  assert.match(p, /<rainbow>…<\/rainbow>: celebrating/);
  assert.match(p, /Never put them in code, commands, file contents, commit messages, tool inputs/);
  assert.ok(p.endsWith(VOICE_ONLY_CLAUSE), "the voice-only clause stays last");
});

test("relayed prompts snapshot their sender and migrate old envelopes", async () => {
  const { promptContent } = await import("../src/store.ts");
  const { rerenderLogs } = await import("../src/commands.ts");
  writeSpawn({ terminal: "t10", character: "soleil", agent: "claude", spawn: "sun", cwd: "/", ts: 0 });
  const raw = '<hc from="t10">Hello Mina!\n\nYour thoughts?</hc>';
  const ctx = { terminal: "t11", character: "mina", agent: "claude", spawn: "jade", now: 1 };
  applyTap({ you: { id: "relay", text: raw } }, ctx);
  const item = readItems("t11")[0];
  assert.equal(item.raw, "Hello Mina!\n\nYour thoughts?");
  assert.deepEqual(item.sender, { terminal: "t10", character: "soleil", spawn: "sun" });
  writeSpawn({ terminal: "t10", character: "vera", agent: "claude", spawn: "new", cwd: "/", ts: 2 });
  assert.deepEqual(promptContent(item.raw!, "claude", item.sender).sender, item.sender);
  assert.deepEqual(promptContent('<hc from="t999">Hi</hc>', "claude").sender, { terminal: "t999" });
  assert.equal(promptContent('Example: <hc from="t10">Hi</hc>', "claude").sender, undefined);
  appendItems("t11", "jade", [{ ...item, id: "old", raw, text: raw, sender: undefined }]);
  assert.equal(rerenderLogs(), 1);
  assert.equal(readItems("t11")[1].sender?.character, "vera");
  assert.equal(rerenderLogs(), 0);
});

test("question answers preserve tool input and require every answer", async () => {
  const { decisionJson, questionsFrom } = await import("../src/ask.ts");
  const input = {
    questions: [
      { question: "Color?", options: [{ label: "Blue" }, { label: "Green" }] },
      { question: "Features?", multiSelect: true, options: [{ label: "A" }, { label: "B" }] },
    ],
    metadata: "keep",
  };
  assert.ok(questionsFrom(input));
  assert.equal(questionsFrom({ questions: [{ question: "Invalid", options: [] }] }), undefined);
  assert.equal(decisionJson({ answers: { "Color?": "Blue" } }, [], input), "");
  const result = JSON.parse(decisionJson({ answers: { "Color?": "A custom color", "Features?": "A, B", injected: "discard" } }, [], input));
  assert.deepEqual(result.hookSpecificOutput.decision, {
    behavior: "allow",
    updatedInput: { ...input, answers: { "Color?": "A custom color", "Features?": "A, B" } },
  });
});

test("codex filters title side tasks with turn IDs without hiding real title JSON", () => {
  const prompt =
    "Generate a concise, single-line task title of at most 36 characters and under five words where possible. Start with an imperative verb. Capitalize only the first word unless the user's language, proper nouns, acronyms, or code terms require otherwise. Preserve ticket references exactly. Write in the user's language. Do not use quotes, markdown, or trailing punctuation. Do not answer the request.\n\nUser prompt:\nhi";
  const payload = {
    type: "agent-turn-complete",
    "thread-id": "no-title-rollout",
    "turn-id": "title-turn",
    "input-messages": [prompt],
    "last-assistant-message": '{"title":"Respond to greeting"}',
  };
  const tap = (p: object) => codex.tap({ event: "notify", stdin: "", args: [JSON.stringify(p)], terminal: "t1b" });
  assert.deepEqual(tap(payload), {}, "title event must not add messages or change status");
  const real = tap({ ...payload, "input-messages": ["Return JSON with a title for my story"] });
  assert.equal(real.says?.[0].text, payload["last-assistant-message"]);
  assert.equal(tap({ ...payload, "last-assistant-message": "Hello!" }).says?.[0].text, "Hello!");
  const dir = mkdtempSync(join(tmpdir(), "codex-public-title-"));
  process.env.CODEX_HOME = dir;
  const sessions = join(dir, "sessions", "2026", "11", "07");
  mkdirSync(sessions, { recursive: true });
  writeFileSync(
    join(sessions, "rollout-no-title-rollout.jsonl"),
    JSON.stringify({
      type: "response_item",
      payload: {
        type: "message",
        id: "public-title",
        role: "assistant",
        phase: "final",
        turn_id: "title-turn",
        content: [{ type: "output_text", text: payload["last-assistant-message"] }],
      },
    }) + "\n",
  );
  try {
    assert.equal(tap(payload).says?.[0].id, "public-title", "a recorded public reply always survives");
  } finally {
    delete process.env.CODEX_HOME;
  }
});

test("default spawn launches Herdr in the isolated checkout and records worktree identity", () => {
  const parent = mkdtempSync(join(tmpdir(), "companion-spawn-repo-"));
  const root = join(parent, "repo");
  mkdirSync(root);
  const git = (...args: string[]) => {
    const r = spawnSync("git", ["-C", root, ...args], { encoding: "utf8" });
    assert.equal(r.status, 0, r.stderr);
  };
  git("init");
  git("-c", "user.name=Test", "-c", "user.email=test@example.com", "commit", "--allow-empty", "-m", "Initial");
  const { h, calls } = fakeHerdr();
  const result = spawn({ agent: "claude", cwd: root }, h);
  assert.notEqual(result.cwd, root);
  assert.match(result.branch!, new RegExp(`^companion\\/${result.character.id}-`));
  const launch = calls.find(([cmd, args]) => cmd === "hc" && args[0] === "run")!;
  assert.equal(launch[1][launch[1].indexOf("--cwd") + 1], result.cwd);
  assert.equal(readSpawn("t2")!.worktree, result.worktree);
  const labels = calls.find(([cmd, args]) => cmd === "hc" && args[0] === "label")![1];
  assert.ok(labels.includes(`companion.worktree=${result.worktree}`));
  release("t2", h);
  assert.ok(existsSync(result.worktree!));
});

test("worktree random selection prefers absent characters and permits repeats only for a full roster", () => {
  const others = ROSTER.filter((c) => c.id !== "mina").map((c) => ({ character: c.id }));
  assert.equal(chooseCharacter(others).id, "mina");
  assert.ok(ROSTER.includes(chooseCharacter(ROSTER.map((c) => ({ character: c.id })))));
});

test("random harness choice gives each installed backend one slot and never draws an unavailable one", () => {
  const choices = Object.values(ADAPTERS);
  for (const [index, expected] of choices.entries()) {
    assert.equal(
      randomAdapter(
        (n) => {
          assert.equal(n, choices.length);
          return index;
        },
        () => true,
      ).id,
      expected.id,
    );
    assert.equal(
      randomAdapter(
        (n) => {
          assert.equal(n, 1);
          return 0;
        },
        (program) => program === expected.program,
      ).id,
      expected.id,
    );
  }
  assert.throws(
    () =>
      randomAdapter(
        () => {
          throw new Error("must not draw from an empty pool");
        },
        () => false,
      ),
    /No enabled harness/,
  );
});

test("add to worktree draws its own harness while preserving the checkout and character scope", () => {
  const members = ROSTER.filter((c) => c.id !== "mina").map((c, i) => ({
    address: `t${i + 1}`,
    state: "live",
    cwd: process.cwd(),
    labels: { "companion.character": c.id, "companion.agent": "codex", "companion.worktree": process.cwd() },
  }));
  members.push({
    address: "t99",
    state: "live",
    cwd: "/private/tmp",
    labels: { "companion.character": "mina", "companion.agent": "claude", "companion.worktree": "/private/tmp" },
  });
  const { h, calls } = fakeHerdr(members);
  const added = addToWorktree("t1", h, () => 0);
  assert.equal(added.character.id, "mina");
  assert.equal(added.cwd, process.cwd());
  assert.equal(readSpawn("t2")!.agent, "claude", "the source is Codex, but this draw launches Claude");
  const launch = calls.find(([cmd, args]) => cmd === "hc" && args[0] === "run")!;
  assert.equal(launch[1][launch[1].indexOf("--cwd") + 1], process.cwd());
  assert.throws(() => addToWorktree("missing", h), /live local/);
});

test("worktree plus can launch OpenCode from an OpenCode companion with private per-process settings", () => {
  const { h, calls } = fakeHerdr([
    {
      address: "t1",
      state: "live",
      cwd: process.cwd(),
      labels: {
        "companion.character": "mina",
        "companion.agent": "opencode",
        "companion.worktree": process.cwd(),
      },
    },
  ]);
  addToWorktree("t1", h, () => 2);
  const rec = readSpawn("t2")!;
  assert.equal(rec.agent, "opencode");
  const argv = calls.find(([cmd, args]) => cmd === "hc" && args[0] === "run")![1];
  assert.ok(argv.some((a) => a.endsWith("/bin/companion-opencode")));
  assert.ok(argv.includes(rec.settingsFile!));
  const config = JSON.parse(readFileSync(rec.settingsFile!, "utf8"));
  assert.equal(config.plugin.at(-1)[1].spawn, rec.spawn);
  // The one thing a launch allows: her project's folder and its worktrees, across which a waifu works. Nothing else.
  assert.deepEqual(Object.keys(config.permission), ["external_directory"], "a launch loosens nothing else");
  const allowed = Object.entries(config.permission.external_directory);
  assert.equal(allowed.length, 2);
  assert.ok(allowed.every(([path, action]) => action === "allow" && path.endsWith("/*") && !["/*", "*"].includes(path)));
  assert.ok(
    allowed.some(([path]) => /\/\.[^/]+-companions\/\*$/.test(path)),
    "the worktrees folder",
  );
});

test("backends snapshot scoped key items and ignore retired instructions files", async () => {
  const { inventoryCLI, readInventory } = await import("../src/key-items.ts");
  const ctx = { character: ROSTER[0], spawn: "library", extra: [], tap: ["/n", "/c", "tap"] };
  const promptOf = (agent: any) => {
    const argv = agent.launch(ctx).argv;
    return agent.id === "claude"
      ? argv[argv.indexOf("--append-system-prompt") + 1]
      : JSON.parse(
          argv
            .find((x: string) => x.startsWith("developer_instructions="))
            .split("=")
            .slice(1)
            .join("="),
        );
  };
  const before = readInventory();
  const data = inventoryCLI([
    "create",
    String(before.revision),
    JSON.stringify({ title: "Working rules", body: "Verify before shipping.", global: true }),
  ]) as typeof before;
  const snapshots = [claude, codex].map(promptOf);
  for (const prompt of snapshots) assert.ok(prompt.includes("Verify before shipping."));
  writeFileSync(paths.instructions(), "Retired instructions must not be injected.");
  for (const agent of [claude, codex]) assert.ok(!promptOf(agent).includes("Retired instructions must not be injected."));
  inventoryCLI(["delete", String(data.revision), data.items.at(-1)!.id]);
  for (const agent of [claude, codex]) assert.ok(!promptOf(agent).includes("Verify before shipping."));
  assert.ok(snapshots.every((p) => p.includes("Verify before shipping.")));
});

test("project plus draws its own harness and creates a randomly named sibling from main HEAD", async () => {
  const { prepareWorkspace } = await import("../src/worktrees.ts");
  const parent = mkdtempSync(join(tmpdir(), "companion-project-add-")),
    root = join(parent, "repo");
  mkdirSync(root);
  const git = (cwd: string, ...args: string[]) => {
    const r = spawnSync("git", ["-C", cwd, ...args], { encoding: "utf8" });
    assert.equal(r.status, 0, r.stderr);
    return r.stdout.trim();
  };
  git(root, "init");
  git(root, "config", "user.name", "Test");
  git(root, "config", "user.email", "test@example.com");
  writeFileSync(join(root, "base.txt"), "main");
  git(root, "add", ".");
  git(root, "commit", "-m", "Initial");
  const sibling = prepareWorkspace(root, "soleil", "existing");
  writeFileSync(join(sibling.cwd, "base.txt"), "sibling");
  git(sibling.cwd, "commit", "-am", "Sibling only");
  const members = [
    {
      address: "t1",
      state: "live",
      cwd: sibling.cwd,
      labels: { "companion.character": "soleil", "companion.agent": "claude", "companion.spawn": "original" },
    },
  ];
  const { h, calls } = fakeHerdr(members);
  assert.throws(() => addProjectWorktree("t1", "stale", h), /changed/);
  const added = addProjectWorktree("t1", "original", h, () => 1);
  assert.ok(ROSTER.some((c) => c.id === added.character.id));
  assert.match(added.branch!, new RegExp("^companion/" + added.character.id + "-[a-f0-9]{8}$"));
  assert.notEqual(added.worktree, sibling.worktree);
  assert.equal(readFileSync(join(added.cwd, "base.txt"), "utf8"), "main");
  assert.equal(readFileSync(join(sibling.cwd, "base.txt"), "utf8"), "sibling");
  assert.equal(readSpawn("t2")!.agent, "codex", "the source is Claude, but this draw launches Codex");
  const launch = calls.find(([cmd, args]) => cmd === "hc" && args[0] === "run")!;
  assert.equal(launch[1][launch[1].indexOf("--cwd") + 1], added.worktree);
  members[0].cwd = parent;
  assert.throws(() => addProjectWorktree("t1", "original", h), /not a Git repository/);
});

test("dismiss stops only the selected session, archives chat and preserves its worktree", () => {
  const cwd = mkdtempSync(join(tmpdir(), "dismiss-checkout-"));
  writeFileSync(join(cwd, "uncommitted.txt"), "keep");
  writeSpawn({ terminal: "t7", spawn: "s1", character: "mina", agent: "codex", cwd, ts: 1 });
  appendMessage({ ...rec(1, "s1"), terminal: "t7" });
  const original = readFileSync(paths.messages("t7"), "utf8");
  let target = { address: "t7", state: "live", labels: { "companion.character": "mina", "companion.spawn": "s1" } };
  const stops: string[] = [];
  const h: any = {
    terminal: () => target,
    stop: (t: string) => {
      stops.push(t);
      target.state = "finished";
    },
    label: () => {},
  };
  assert.throws(() => dismiss("t7", "stale", h), /changed/);
  assert.deepEqual(stops, []);
  const result = dismiss("t7", "s1", h);
  assert.deepEqual(stops, ["t7"]);
  assert.deepEqual(result.warnings, []);
  assert.equal(readFileSync(join(cwd, "uncommitted.txt"), "utf8"), "keep");
  assert.equal(readFileSync(result.history!, "utf8"), original);
  assert.equal(readSpawn("t7"), null);
  gc(new Set(), 0, Date.now() + 100000);
  assert.equal(readFileSync(result.history!, "utf8"), original);
});

test("dismiss failure and terminal reuse preserve session state", () => {
  writeSpawn({ terminal: "t7", spawn: "s1", character: "mina", agent: "codex", cwd: "/tmp", ts: 1 });
  const target = { address: "t7", state: "live", labels: { "companion.character": "mina", "companion.spawn": "s1" } };
  const h: any = {
    terminal: () => target,
    stop: () => {
      throw new Error("Stop failed");
    },
  };
  assert.throws(() => dismiss("remote/t7", "s1", h), /local/);
  assert.throws(() => dismiss("t7", "s1", h), /Stop failed/);
  assert.ok(readSpawn("t7"));
  h.stop = () => {
    target.state = "finished";
    target.labels["companion.spawn"] = "replacement";
  };
  assert.throws(() => dismiss("t7", "s1", h), /session changed/);
  assert.ok(readSpawn("t7"));
});

test("one terminal listing: the events snapshot carries labels, else ls and one get per terminal", () => {
  const full = [
    { address: "t1", state: "live", labels: { "companion.character": "mina" }, status: { state: "done" } },
    { address: "t9", state: "finished", labels: {} },
  ];
  const calls: string[] = [];
  const fast = new Herdr((cmd, args) => {
    calls.push(args[0]);
    return { code: 0, stdout: JSON.stringify(args[0] === "events" ? { channel: null, seq: 1, terminals: full } : []), stderr: "" };
  });
  assert.deepEqual(
    fast.terminals().map((t) => [t.address, t.labels["companion.character"], t.status?.state]),
    [["t1", "mina", "done"]],
    "finished terminals are left out, as hc ls leaves them out",
  );
  assert.deepEqual(calls, ["events"], "one process");
  calls.length = 0;
  const slow = new Herdr((cmd, args) => {
    calls.push(args[0]);
    return {
      code: 0,
      stdout: JSON.stringify(
        args[0] === "events"
          ? []
          : args[0] === "ls"
            ? [{ address: "t1", state: "live", status: "done" }]
            : { terminal: { address: "t1", labels: ["companion.character=mina"] } },
      ),
      stderr: "",
    };
  });
  assert.deepEqual(
    slow.terminals().map((t) => [t.address, t.labels["companion.character"], t.status?.state]),
    [["t1", "mina", "done"]],
  );
  assert.deepEqual(calls, ["events", "ls", "get"], "an older core: the listing and one lookup per terminal");
});

test("observe gathers the quest board, workspaces and children from one listing and keeps going when a part fails", async () => {
  const { observe } = await import("../src/observe.ts");
  let listings = 0;
  const h = new Herdr((cmd, args) => {
    if (args[0] === "events") listings++;
    return { code: 0, stdout: JSON.stringify(args[0] === "events" ? { terminals: [] } : []), stderr: "" };
  });
  const all = observe(h);
  assert.deepEqual(Object.keys(all), ["quests", "workspaces", "children", "errors", "questions", "progress"]);
  assert.ok(Array.isArray(all.quests?.quests) && Array.isArray(all.workspaces) && Array.isArray(all.children));
  assert.deepEqual(all.questions, {}, "no Codex companion: nothing to sync");
  assert.deepEqual(all.errors, {});
  assert.equal(listings, 1, "the terminals are listed once for all three");
  let attempts = 0;
  const down = observe(
    new Herdr(() => {
      attempts++;
      return { code: 1, stdout: "", stderr: "connection refused" };
    }),
  );
  assert.match(down.errors.terminals ?? "", /connection refused/);
  assert.ok(Array.isArray(down.quests?.quests) && Array.isArray(down.children), "the parts that need no listing still come");
  assert.equal(down.workspaces, null);
  assert.match(down.errors.workspaces ?? "", /connection refused/);
  assert.equal(attempts, 2, "one failed listing (snapshot, then ls); nobody lists again");
});

test("codex: the companion's folder is trusted in config.toml before launch, once, without overriding a decision", () => {
  const root = mkdtempSync(join(tmpdir(), "codex-trust-"));
  const folder = mkdtempSync(join(tmpdir(), 'pro"ject-'));
  assert.equal(trustFolder(folder, root), "trusted", "no config yet: created");
  const file = join(root, "config.toml");
  const key = realpathSync(folder).replaceAll('"', '\\"');
  assert.equal(readFileSync(file, "utf8"), `[projects."${key}"]\ntrust_level = "trusted"\n`);
  assert.equal(trustFolder(folder, root), "present", "the second companion in the folder adds nothing");
  assert.equal(readFileSync(file, "utf8").split("[projects.").length, 2);
  writeFileSync(file, `model = "x"\n[projects."/u/other"]\ntrust_level = "untrusted"`);
  assert.equal(trustFolder("/u/other", root), "present", "an untrusted folder stays untrusted");
  assert.equal(trustFolder("/u/new", root), "trusted");
  assert.equal(
    readFileSync(file, "utf8"),
    `model = "x"\n[projects."/u/other"]\ntrust_level = "untrusted"\n\n[projects."/u/new"]\ntrust_level = "trusted"\n`,
  );
  // A line break or tab in a folder's name is escaped, so the TOML stays valid and the entry is found again.
  for (const odd of ["/u/line\nbreak", "/u/tab\there", "/u/Project [WIP]"]) {
    assert.equal(trustFolder(odd, root), "trusted");
    assert.equal(trustFolder(odd, root), "present");
  }
  assert.match(readFileSync(file, "utf8"), /\[projects\."\/u\/line\\nbreak"\]/);
  assert.deepEqual(
    trustedEntries(
      [
        '# projects."/commented" removed',
        "projects.'/dotted'.trust_level = \"trusted\"",
        "[projects]",
        '"/inline" = { trust_level = "untrusted" }',
        '[projects."/quo\\"ted"]',
        'trust_level = "trusted"',
        "[hooks.state]",
        '"/not-a-project" = 1',
      ].join("\n"),
    ),
    ["/dotted", "/inline", '/quo"ted'],
    "every spelling counts, comments and other tables do not",
  );
  const sandbox = mkdtempSync(join(tmpdir(), "codex-home-"));
  process.env.CODEX_HOME = sandbox;
  try {
    const prepared = codex.prepare!({
      cwd: join(folder, "wt"),
      project: "/u/root",
      character: ROSTER[1],
      spawn: "ef01",
      extra: [],
      tap: [],
    });
    assert.deepEqual(prepared, []);
    assert.deepEqual(
      trustedEntries(readFileSync(join(sandbox, "config.toml"), "utf8")),
      ["/u/root"],
      "prepare trusts the project root, which Codex resolves worktrees to, not the worktree",
    );
    assert.deepEqual(codex.prepare!({ character: ROSTER[1], spawn: "ef02", extra: [], tap: [] }), [], "no folder: nothing is trusted");
    assert.deepEqual(trustedEntries(readFileSync(join(sandbox, "config.toml"), "utf8")), ["/u/root"]);
  } finally {
    delete process.env.CODEX_HOME;
  }
});

const codexLine = (payload: object, ts = "2026-11-09T15:09:04.000Z") => JSON.stringify({ timestamp: ts, type: "response_item", payload });
const codexQuestionCall = (callId: string, questions: object[], name = "request_user_input_async") =>
  codexLine({ type: "function_call", name, call_id: callId, arguments: JSON.stringify({ questions }) });
const codexReply = (callId: string, index: number, answer: string) =>
  codexLine({
    type: "message",
    role: "user",
    content: [
      {
        type: "input_text",
        text: `<send_user_message_question_reply>\n${JSON.stringify([{ answer, question: "q", questionItemId: JSON.stringify(["request_user_input_async", callId, index]) }])}\n</send_user_message_question_reply>`,
      },
    ],
  });

test("codex questions: an unanswered request_user_input call is pending until every question has a reply", () => {
  const call = codexQuestionCall("call_1", [
    { title: "Color — Pick a color", options: ["Red", "Blue"] },
    { title: "Name — What should I call you?", options: null },
  ]);
  const accepted = codexLine({ type: "function_call_output", call_id: "call_1", output: '{"accepted":true,"message":"queued"}' });
  const both = pendingQuestions([call, accepted].join("\n"))!;
  assert.deepEqual(
    both.questions.map((q) => [q.index, q.title, q.options]),
    [
      [0, "Color — Pick a color", ["Red", "Blue"]],
      [1, "Name — What should I call you?", []],
    ],
    "the async acknowledgement is not an answer",
  );
  const second = pendingQuestions([call, accepted, codexReply("call_1", 0, "Blue")].join("\n"))!;
  assert.deepEqual(
    second.questions.map((q) => q.index),
    [1],
    "the first question answered in the terminal leaves the second",
  );
  assert.equal(pendingQuestions([call, accepted, codexReply("call_1", 0, "Blue"), codexReply("call_1", 1, "Robin")].join("\n")), null);
  const blocking = codexQuestionCall(
    "call_2",
    [{ title: "Tea or coffee?", options: [{ label: "Tea" }, { label: "Coffee" }] }],
    "request_user_input",
  );
  assert.deepEqual(pendingQuestions(blocking)!.questions[0].options, ["Tea", "Coffee"], "object options count too");
  assert.equal(
    pendingQuestions(
      [blocking, codexLine({ type: "function_call_output", call_id: "call_2", output: '{"answers":{"q":"Tea"}}' })].join("\n"),
    ),
    null,
    "the blocking variant is answered by its output",
  );
  assert.equal(
    pendingQuestions(
      [
        codexQuestionCall("call_3", []),
        codexLine({ type: "message", role: "assistant", content: [{ type: "output_text", text: "hi" }] }),
      ].join("\n"),
    ),
    null,
  );
  const rec = askRecordFor(second, "s1");
  assert.equal(rec.id, "codex-call_1-1");
  assert.deepEqual(rec.questions, [{ question: "Name — What should I call you?", options: [] }]);
  assert.equal(askRecordFor(both, "s1").id, "codex-call_1-0", "the id follows the first open question");
});

test("codex questions: a turn that ends unanswered takes the answer as a message, and the next user message settles it", () => {
  const event = (payload: object) => JSON.stringify({ timestamp: "2026-11-11T09:19:49.000Z", type: "event_msg", payload });
  const userSays = (text: string) => codexLine({ type: "message", role: "user", content: [{ type: "input_text", text }] });
  const call = codexQuestionCall("call_k", [
    { title: "May I use the credentials?", options: ["Yes, use them temporarily", "No, use existing snapshots only"] },
  ]);
  const accepted = codexLine({ type: "function_call_output", call_id: "call_k", output: '{"accepted":true}' });
  const asking = [event({ type: "task_started", turn_id: "turn1" }), userSays("the matches are gucci"), call, accepted];
  assert.equal(pendingQuestions(asking.join("\n"))!.ended, undefined, "still in its turn: the form is up");
  assert.equal(
    pendingQuestions([...asking, userSays("also check the logs")].join("\n"))!.callId,
    "call_k",
    "a follow-up typed during the turn does not answer it",
  );
  assert.equal(
    pendingQuestions([...asking, event({ type: "task_complete", turn_id: "other" })].join("\n"))!.ended,
    undefined,
    "another turn ending says nothing",
  );
  const ended = [...asking, event({ type: "task_complete", turn_id: "turn1" })];
  assert.equal(pendingQuestions(ended.join("\n"))!.ended, true);
  assert.equal(
    pendingQuestions([...ended, event({ type: "task_started", turn_id: "turn2" }), userSays("1")].join("\n")),
    null,
    "said after the turn: settled",
  );
  assert.equal(
    pendingQuestions([call, event({ type: "turn_aborted", turn_id: "turn1" }), userSays("never mind")].join("\n")),
    null,
    "a turn seen only from its end, interrupted, ends too",
  );

  const calls: string[][] = [];
  const h = new Herdr((cmd, args) => {
    calls.push([cmd, ...args]);
    return { code: 0, stdout: "{}", stderr: "" };
  });
  const spawn = { terminal: "t8", spawn: "s8" };
  const state = questionState(ended.join("\n"));
  assert.equal(syncCodexAsk(spawn, state, h, 5), "asked");
  const ask = JSON.parse(readFileSync(paths.ask("t8"), "utf8"));
  mkdirSync(join(process.env.COMPANION_STATE_DIR!, "answers"), { recursive: true });
  writeFileSync(paths.answer(ask.id), JSON.stringify({ answer: "terminal" }));
  assert.equal(syncCodexAsk(spawn, state, h, 6), "terminal");
  assert.deepEqual(calls, [], "no form to open");
  writeFileSync(paths.answer(ask.id), JSON.stringify({ answer: { answers: { "May I use the credentials?": "  " } } }));
  assert.equal(syncCodexAsk(spawn, state, h, 6), "waiting", "blank answers send nothing");
  assert.ok(existsSync(paths.ask("t8")) && !existsSync(`${paths.answer(ask.id)}.sent`), "and the question stays up");
  writeFileSync(
    paths.answer(ask.id),
    JSON.stringify({ answer: { answers: { "May I use the credentials?": "Yes, use them temporarily" } } }),
  );
  assert.equal(syncCodexAsk(spawn, state, h, 7), "answered");
  assert.deepEqual(
    calls,
    [["hc", "send", "--json", "t8", "May I use the credentials?: Yes, use them temporarily"]],
    "sent as a message, at the prompt",
  );
  const after = questionState(
    [...ended, event({ type: "task_started", turn_id: "turn2" }), userSays("May I use the credentials?: Yes, use them temporarily")].join(
      "\n",
    ),
  );
  assert.equal(syncCodexAsk(spawn, after, h, 8 + DELIVERY_GRACE_MS + 1), "none", "and it is not asked again");
  assert.ok(!existsSync(paths.ask("t8")));
  // An ask left up while the turns went on: cleared, and the companion shows done once the last turn finished.
  rmSync(`${paths.answer(ask.id)}.sent`, { force: true });
  assert.equal(syncCodexAsk(spawn, state, h, 9), "asked");
  assert.equal(readStatus("t8")?.status, "blocked");
  const finished = questionState(
    [...ended, event({ type: "task_started", turn_id: "turn2" }), userSays("1"), event({ type: "task_complete", turn_id: "turn2" })].join(
      "\n",
    ),
  );
  assert.equal(syncCodexAsk(spawn, finished, h, 10), "cleared");
  assert.equal(readStatus("t8")?.status, "done");
});

test("codex questions: the observer pass asks in the chat, holds Needs you, and types the chat's answer into the form", () => {
  const calls: string[][] = [];
  const h = new Herdr((cmd, args) => {
    calls.push([cmd, ...args]);
    return { code: 0, stdout: "{}", stderr: "" };
  });
  const spawn = { terminal: "t9", spawn: "s9" };
  const many = Array.from({ length: 10 }, (_, i) => `Option ${i + 1}`);
  const state = questionState(
    codexQuestionCall("call_9", [
      { title: "Pick a color", options: ["Red", "Blue"] },
      { title: "Your name?", options: null },
      { title: "Mood?", options: ["Good"] },
      { title: "Which?", options: many },
      { title: "Which?", options: many },
    ]),
  );
  assert.equal(syncCodexAsk(spawn, state, h, 5), "asked");
  const ask = JSON.parse(readFileSync(paths.ask("t9"), "utf8"));
  assert.equal(ask.id, "codex-call_9-0");
  assert.equal(ask.spawn, "s9");
  assert.equal(ask.tool, "request_user_input");
  assert.deepEqual(ask.codex, { callId: "call_9" });
  assert.deepEqual(
    ask.questions.map((q: any) => q.question),
    ["Pick a color", "Your name?", "Mood?", "Which?", "Which? (2)"],
    "answers are keyed by question: a repeated title gets a suffix",
  );
  assert.deepEqual(readStatus("t9"), { status: "blocked", ts: 5, spawn: "s9" });
  assert.equal(syncCodexAsk(spawn, state, h, 6), "waiting");
  assert.deepEqual(readStatus("t9")?.ts, 5, "a held status is not rewritten every pass");
  mkdirSync(join(process.env.COMPANION_STATE_DIR!, "answers"), { recursive: true });
  writeFileSync(
    paths.answer(ask.id),
    JSON.stringify({
      answer: {
        answers: {
          "Pick a color": "blue",
          "Your name?": "Robin Dash",
          "Mood?": "so-so",
          "Which?": "Option 10",
          "Which? (2)": "none of them",
        },
      },
    }),
  );
  assert.equal(syncCodexAsk(spawn, state, h, 7), "answered");
  const down = (n: number) => Array(n).fill("down");
  assert.deepEqual(
    calls,
    [
      ["hc", "keys", "--json", "t9", "shift+left"],
      ["hc", "keys", "--json", "t9", "2", "enter"],
      ["hc", "send", "--json", "--force", "t9", "Robin Dash"],
      ["hc", "keys", "--json", "t9", "2"],
      ["hc", "send", "--json", "--force", "t9", "so-so"],
      ["hc", "keys", "--json", "t9", ...down(9), "enter"],
      ["hc", "keys", "--json", "t9", ...down(10)],
      ["hc", "send", "--json", "--force", "t9", "none of them"],
    ],
    "an option by number, free text pasted, Other for text that matches no option, and arrows past the ninth option",
  );
  assert.ok(!existsSync(paths.ask("t9")) && !existsSync(paths.answer(ask.id)));
  assert.deepEqual(readStatus("t9"), { status: "working", ts: 7, spawn: "s9" });
  assert.equal(syncCodexAsk(spawn, state, h, 8), "delivered", "the reply is not in the session file yet: no second ask");
  assert.ok(!existsSync(paths.ask("t9")));
  assert.equal(syncCodexAsk(spawn, state, h, 8 + DELIVERY_GRACE_MS + 1), "asked", "unless Codex never records it");
  // Answered in the terminal instead: the ask goes and the hold lifts. A tail that no longer mentions the call says nothing.
  assert.equal(syncCodexAsk(spawn, { pending: null, calls: [] }, h, 9), "unseen");
  assert.equal(syncCodexAsk(spawn, null, h, 9), "unseen");
  assert.ok(existsSync(paths.ask("t9")));
  assert.equal(syncCodexAsk(spawn, { pending: null, calls: ["call_9"] }, h, 9), "cleared");
  assert.ok(!existsSync(paths.ask("t9")));
  assert.equal(readStatus("t9")?.status, "working");
  // The call has scrolled out of the tail and a later turn has begun there: the user has spoken since, so the
  // question is settled, and an answer still lying in the chat for it goes with it.
  syncCodexAsk(spawn, state, h, 9);
  assert.ok(existsSync(paths.ask("t9")));
  writeFileSync(paths.answer("codex-call_9-0"), JSON.stringify({ answer: { answers: {} } }));
  assert.equal(syncCodexAsk(spawn, { pending: null, calls: [], began: false }, h, 9), "unseen", "still the turn that asked");
  assert.equal(syncCodexAsk(spawn, { pending: null, calls: [], began: true, idle: true }, h, 9), "cleared");
  assert.ok(!existsSync(paths.ask("t9")) && !existsSync(paths.answer("codex-call_9-0")));
  assert.equal(readStatus("t9")?.status, "done");
  // "Answer in terminal" opens the form and keeps the ask.
  calls.length = 0;
  rmSync(`${paths.answer("codex-call_9-0")}.sent`, { force: true });
  syncCodexAsk(spawn, state, h, 10);
  writeFileSync(paths.answer("codex-call_9-0"), JSON.stringify({ answer: "terminal" }));
  assert.equal(syncCodexAsk(spawn, state, h, 11), "terminal");
  assert.deepEqual(calls, [["hc", "keys", "--json", "t9", "shift+left"]]);
  assert.ok(existsSync(paths.ask("t9")) && readStatus("t9")?.status === "blocked");
  // A delivery that fails keeps the answer for the next pass.
  const broken = new Herdr(() => ({ code: 1, stdout: "", stderr: "core down" }));
  writeFileSync(paths.answer("codex-call_9-0"), JSON.stringify({ answer: { answers: { "Pick a color": "Red" } } }));
  assert.throws(() => syncCodexAsk(spawn, state, broken, 12), /core down/);
  assert.ok(existsSync(paths.answer("codex-call_9-0")) && existsSync(paths.ask("t9")));
  rmSync(paths.answer("codex-call_9-0"));
  // Another spawn's ask or a Claude ask in the file is not ours to touch.
  writeFileSync(paths.ask("t9"), JSON.stringify({ id: "q1", ts: 1, spawn: "s9", tool: "Bash", summary: "npm test", canAlways: false }));
  assert.equal(syncCodexAsk(spawn, state, h, 13), "busy");
  assert.equal(JSON.parse(readFileSync(paths.ask("t9"), "utf8")).id, "q1");
});

test("spawn from a companion's terminal records who spawned it, in the record and as a label", () => {
  const { h, calls } = fakeHerdr([{ address: "t1", state: "live", labels: { "companion.character": "soleil", "companion.spawn": "p1" } }]);
  writeSpawn({ terminal: "t1", character: "soleil", agent: "claude", spawn: "p1", cwd: process.cwd(), ts: 1 });
  const was = process.env.HC_TERMINAL_ID;
  process.env.HC_TERMINAL_ID = "t1";
  try {
    const r = spawn({ agent: "claude", cwd: process.cwd(), worktree: false }, h);
    assert.equal(r.terminal, "t2");
    const label = calls.find(([c, a]) => c === "hc" && a[0] === "label")![1];
    assert.ok(label.includes("companion.parent=t1:p1"), label.join(" "));
    assert.deepEqual(readSpawn("t2")!.parent, { terminal: "t1", spawn: "p1" });
    process.env.HC_TERMINAL_ID = "vps/t1";
    spawn({ agent: "claude", cwd: process.cwd(), worktree: false }, h);
    assert.ok(
      calls
        .filter(([c, a]) => c === "hc" && a[0] === "label")
        .at(-1)![1]
        .includes("companion.parent="),
      "a remote caller is not a parent",
    );
    delete process.env.HC_TERMINAL_ID;
    spawn({ agent: "claude", cwd: process.cwd(), worktree: false, parent: { terminal: "t5", spawn: "q9" } }, h);
    assert.ok(
      calls
        .filter(([c, a]) => c === "hc" && a[0] === "label")
        .at(-1)![1]
        .includes("companion.parent=t5:q9"),
      "a quest passes its delegator",
    );
    process.env.HC_TERMINAL_ID = "t1";
    spawn({ agent: "claude", cwd: process.cwd(), worktree: false, parent: null }, h);
    assert.ok(
      calls
        .filter(([c, a]) => c === "hc" && a[0] === "label")
        .at(-1)![1]
        .includes("companion.parent="),
      "null: nobody, whoever runs the command",
    );
    writeSpawn({ terminal: "t1", character: "soleil", agent: "claude", spawn: "stale", cwd: process.cwd(), ts: 1 });
    spawn({ agent: "claude", cwd: process.cwd(), worktree: false }, h);
    assert.ok(
      calls
        .filter(([c, a]) => c === "hc" && a[0] === "label")
        .at(-1)![1]
        .includes("companion.parent="),
      "a record the live label no longer matches is not a parent",
    );
  } finally {
    if (was === undefined) delete process.env.HC_TERMINAL_ID;
    else process.env.HC_TERMINAL_ID = was;
  }
});

test("broadcast sends one message to every live companion and reports each outcome", () => {
  const sent: string[][] = [];
  const h = new Herdr((cmd, args) => {
    if (cmd === "hc" && args[0] === "ls")
      return {
        code: 0,
        stdout: JSON.stringify({
          terminals: [
            { address: "t1", state: "live", labels: { "companion.character": "soleil", "companion.spawn": "a" } },
            { address: "t2", state: "live", labels: { "companion.character": "mina", "companion.spawn": "b" } },
            { address: "t3", state: "finished", labels: { "companion.character": "phrongo", "companion.spawn": "c" } },
            { address: "t4", state: "live", labels: {} },
            { address: "vps/t5", state: "live", labels: { "companion.character": "rosalie", "companion.spawn": "d" } },
            { address: "t6", state: "live", labels: { "companion.character": "miso", "companion.spawn": "e", "companion.parent": "t1:a" } },
            {
              address: "t7",
              state: "live",
              labels: { "companion.character": "mimi", "companion.spawn": "f", "companion.parent": "t8:gone" },
            },
            {
              address: "vps/t8",
              state: "live",
              labels: { "companion.character": "phrongo", "companion.spawn": "g", "companion.parent": "t5:d" },
            },
          ],
        }),
        stderr: "",
      };
    if (cmd === "hc" && args[0] === "send") {
      sent.push(args);
      return args.includes("t2")
        ? { code: 9, stdout: JSON.stringify({ error: { kind: "blocked", message: "a dialog is open" } }), stderr: "" }
        : { code: 0, stdout: JSON.stringify({ started: args.includes("vps/t5") ? false : true, status: "idle", turn: 1 }), stderr: "" };
    }
    return { code: 0, stdout: "{}", stderr: "" };
  });
  const results = broadcast("  stand by for a merge  ", h);
  assert.deepEqual(
    sent.map((a) => a.slice(2)),
    [
      ["t1", "stand by for a merge"],
      ["t2", "stand by for a merge"],
      ["vps/t5", "stand by for a merge"],
      ["t7", "stand by for a merge"],
    ],
    "live top-level companions, local and remote, trimmed; never --force. t6 was spawned by t1, which relays; t7's parent is gone; vps/t8 was spawned by vps/t5 (its label names t5 as that host does)",
  );
  assert.deepEqual(
    results.map((r) => [r.terminal, r.character, r.ok, r.started]),
    [
      ["t1", "soleil", true, true],
      ["t2", "mina", false, null],
      ["vps/t5", "rosalie", true, false],
      ["t7", "mimi", true, true],
    ],
  );
  sent.length = 0;
  assert.deepEqual(
    broadcast("all hands", h, { everyone: true }).map((r) => r.terminal),
    ["t1", "t2", "vps/t5", "t6", "t7", "vps/t8"],
    "--all: the spawned ones too",
  );
  assert.match(results[1].error ?? "", /dialog is open/);
  assert.throws(() => broadcast("   ", h), /Nothing to send/);
});

test("paths: Waifu's folder is in ~/.config, and the state folder moves out of its old place once, leaving a link", async () => {
  const { stateDir, waifuHome } = await import("../src/paths.ts");
  const saved = {
    HOME: process.env.HOME,
    WAIFU_HOME: process.env.WAIFU_HOME,
    COMPANION_STATE_DIR: process.env.COMPANION_STATE_DIR,
    XDG_STATE_HOME: process.env.XDG_STATE_HOME,
  };
  const h = mkdtempSync(join(tmpdir(), "move-home-"));
  try {
    process.env.HOME = h;
    delete process.env.WAIFU_HOME;
    delete process.env.COMPANION_STATE_DIR;
    delete process.env.XDG_STATE_HOME;
    mkdirSync(join(h, ".config/herdr-app/companion"), { recursive: true });
    writeFileSync(join(h, ".config/herdr-app/companion/seen.json"), "{}");
    mkdirSync(join(h, ".local/state/herdr-companion/messages"), { recursive: true });
    writeFileSync(join(h, ".local/state/herdr-companion/messages/t1.jsonl"), "x\n");
    assert.equal(waifuHome(), join(h, ".config/waifu"));
    assert.ok(!existsSync(join(h, ".config/waifu")), "asking where it is makes nothing, and takes nothing from Herdr's folder");
    assert.ok(existsSync(join(h, ".config/herdr-app/companion/seen.json")), "Herdr's folder is not touched");
    assert.equal(stateDir(), join(h, ".local/state/waifu"));
    assert.equal(readFileSync(join(h, ".local/state/waifu/messages/t1.jsonl"), "utf8"), "x\n");
    assert.equal(readFileSync(join(h, ".local/state/herdr-companion/messages/t1.jsonl"), "utf8"), "x\n", "the old state path is a link");
  } finally {
    for (const [k, v] of Object.entries(saved)) {
      if (v === undefined) delete process.env[k];
      else process.env[k] = v;
    }
  }
});

test("roster preferences exclude disabled characters at every random fallback, without affecting explicit picks", () => {
  const chosen = ROSTER[0];
  const save = (ids: string[]) =>
    writeFileSync(join(process.env.WAIFU_HOME!, "app-settings.json"), JSON.stringify({ disabled_characters: ids }));
  save(ROSTER.slice(1).map((c) => c.id));
  assert.equal(chooseCharacter([]).id, chosen.id);
  const cast = ROSTER.map((c) => ({ character: c.id, project: "/a", worktree: "/a/main" }));
  assert.equal(chooseCharacter(cast, { project: "/a", worktree: "/a/main" }).id, chosen.id);
  assert.equal(pickCharacter(cast, ROSTER[1].id).id, ROSTER[1].id);
  save(ROSTER.map((c) => c.id));
  assert.throws(() => chooseCharacter(cast), /No characters are enabled/);
  assert.equal(pickCharacter(cast, chosen.id).id, chosen.id);
  save([]);
  assert.equal(chooseCharacter([], {}, (n) => n - 1).id, ROSTER.at(-1)!.id);
});

test("character overrides are resolved after random character selection and frozen into new spawn records", () => {
  const settings = join(process.env.WAIFU_HOME!, "app-settings.json");
  const save = (disabled: boolean, model = "astra-6") =>
    writeFileSync(
      settings,
      JSON.stringify({
        disabled_characters: ROSTER.filter((c) => c.id !== "mina").map((c) => c.id),
        harnesses: { codex: { enabled: !disabled }, opencode: { enabled: false }, claude: { model: "sonnet" } },
        character_harnesses: { mina: { harness: "codex", model, efforts: { [model]: "medium" } } },
      }),
    );
  save(false);
  const first = fakeHerdr();
  const result = spawn(
    {
      agent: "random",
      random: () => {
        throw Error("A valid pin must bypass the random draw");
      },
      cwd: process.cwd(),
      worktree: false,
    },
    first.h,
  );
  assert.equal(result.character.id, "mina");
  assert.equal(result.agent, "codex");
  const record = readSpawn("t2")!;
  assert.equal(record.agent, "codex");
  assert.deepEqual(record.extra, ["--model", "astra-6", "-c", 'model_reasoning_effort="medium"']);
  save(false, "different-model");
  assert.deepEqual(readSpawn("t2"), record, "editing settings must not rewrite a running session");
  save(true);
  const fallback = spawn(
    {
      agent: "codex",
      random: (n) => {
        assert.equal(n, 1);
        return 0;
      },
      cwd: process.cwd(),
      worktree: false,
    },
    fakeHerdr().h,
  );
  assert.equal(fallback.agent, "claude");
  assert.deepEqual(readSpawn("t2")!.extra, ["--model", "sonnet"]);
  assert.equal(JSON.parse(readFileSync(settings, "utf8")).character_harnesses.mina.harness, "codex");
});
