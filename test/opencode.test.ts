import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync, existsSync, rmSync, statSync } from "node:fs";
import { spawnSync } from "node:child_process";
import { tmpdir } from "node:os";
import { join } from "node:path";
import plugin from "../src/opencode-plugin.ts";
import { opencode } from "../src/adapters/opencode.ts";
import { ROSTER } from "../src/roster/characters.ts";
import { paths } from "../src/paths.ts";
import { writeSpawn, readItems, readStatus, companionStatus } from "../src/store.ts";
import { runTap } from "../src/tap.ts";

const waitFor = async (check: () => boolean) => {
  const until = Date.now() + 4000;
  while (!check()) {
    if (Date.now() > until) throw new Error("condition did not arrive");
    await new Promise((r) => setTimeout(r, 25));
  }
};

test("OpenCode launch preserves model/permissions and scopes its persona/plugin to one process", () => {
  const old = process.env.OPENCODE_CONFIG_CONTENT;
  const oldState = process.env.COMPANION_STATE_DIR;
  const root = mkdtempSync(join(tmpdir(), "waifu-opencode-launch-"));
  process.env.COMPANION_STATE_DIR = root;
  process.env.OPENCODE_CONFIG_CONTENT = JSON.stringify({
    model: "local/model",
    permission: { bash: "ask" },
    plugin: ["user-plugin"],
    agent: { user: { prompt: "mine" } },
  });
  try {
    const launch = opencode.launch({
      character: ROSTER[0],
      spawn: "test123",
      extra: ["--model", "other/model"],
      tap: ["node", "cli.ts", "tap"],
      initialTask: "A task\nwith newlines",
    });
    const config = JSON.parse(readFileSync(launch.settingsFile!, "utf8"));
    assert.equal(statSync(launch.settingsFile!).mode & 0o777, 0o600);
    const wrapped = spawnSync(
      launch.prefix![0],
      [...launch.prefix!.slice(1), process.execPath, "-p", "process.env.OPENCODE_CONFIG_CONTENT"],
      { encoding: "utf8" },
    );
    assert.equal(wrapped.status, 0);
    assert.deepEqual(JSON.parse(wrapped.stdout), config);
    assert.ok(![...launch.prefix!, ...launch.argv].join(" ").includes("Soleil"), "private config stays out of argv snapshots");
    // No update dialog over the prompt, which would take the first message's Enter: in the config and, for an
    // OpenCode that reads only the environment, there too.
    assert.equal(config.autoupdate, false);
    const env = spawnSync(
      launch.prefix![0],
      [...launch.prefix!.slice(1), process.execPath, "-p", "process.env.OPENCODE_DISABLE_AUTOUPDATE"],
      { encoding: "utf8" },
    );
    assert.equal(env.stdout.trim(), "true");
    assert.equal(config.model, "local/model");
    assert.deepEqual(config.permission, { bash: "ask" }, "without a project there is nothing to allow");
    // In a project, her project and its worktrees are hers to touch without being asked; the user's other
    // rules stay, a rule of theirs for one of those folders wins, and a blanket rule is left as it is.
    const within = (permission: unknown) => {
      process.env.OPENCODE_CONFIG_CONTENT = JSON.stringify({ permission });
      const l = opencode.launch({ character: ROSTER[0], spawn: "p1", extra: [], tap: ["node"], project: "/work/app" });
      return JSON.parse(readFileSync(l.settingsFile!, "utf8")).permission;
    };
    assert.deepEqual(within({ bash: "ask" }), {
      bash: "ask",
      external_directory: { "/work/app/*": "allow", "/work/.app-companions/*": "allow" },
    });
    assert.deepEqual(within(undefined).external_directory, { "/work/app/*": "allow", "/work/.app-companions/*": "allow" });
    assert.deepEqual(within({ external_directory: { "/work/app/*": "deny", "/else/*": "allow" } }).external_directory, {
      "/work/app/*": "deny",
      "/work/.app-companions/*": "allow",
      "/else/*": "allow",
    });
    assert.deepEqual(within({ external_directory: "deny" }), { external_directory: "deny" });
    assert.equal(within("ask"), "ask");
    process.env.OPENCODE_CONFIG_CONTENT = JSON.stringify({
      model: "local/model",
      permission: { bash: "ask" },
      plugin: ["user-plugin"],
      agent: { user: { prompt: "mine" } },
    });
    assert.equal(config.plugin[0], "user-plugin");
    assert.equal(config.agent.user.prompt, "mine");
    assert.equal(config.default_agent, undefined, "keep the user's normal build/plan agent and its permissions");
    assert.match(config.plugin[1][1].prompt, /Soleil/);
    assert.deepEqual(launch.argv.slice(-4), ["--model", "other/model", "--prompt", "A task\nwith newlines"]);
    assert.equal(JSON.parse(process.env.OPENCODE_CONFIG_CONTENT).agent["waifu-test123"], undefined);
    process.env.OPENCODE_CONFIG_CONTENT = readFileSync(launch.settingsFile!, "utf8");
    const child = opencode.launch({ character: ROSTER[1], spawn: "child", extra: [], tap: ["node", "cli.ts", "tap"] });
    const childConfig = JSON.parse(readFileSync(child.settingsFile!, "utf8"));
    assert.equal(childConfig.plugin.length, 2, "inherit user plugins, replace the parent companion bridge");
    assert.equal(childConfig.plugin[1][1].spawn, "child");
  } finally {
    if (old === undefined) delete process.env.OPENCODE_CONFIG_CONTENT;
    else process.env.OPENCODE_CONFIG_CONTENT = old;
    if (oldState === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = oldState;
    rmSync(root, { recursive: true, force: true });
  }
});

test("OpenCode plugin isolates children, ignores deltas, completes once, and bridges explicit approvals", async () => {
  const root = mkdtempSync(join(tmpdir(), "waifu-opencode-test-"));
  const old = process.env.HC_TERMINAL_ID;
  process.env.HC_TERMINAL_ID = "topen";
  mkdirSync(join(root, "spawns"));
  writeFileSync(join(root, "spawns/topen.json"), JSON.stringify({ spawn: "session" }));
  const sink = join(root, "tap.mjs"),
    events = join(root, "events.jsonl");
  writeFileSync(
    sink,
    `import{readFileSync,appendFileSync}from'node:fs';const e=process.argv[3];appendFileSync(${JSON.stringify(events)},JSON.stringify({event:e,data:JSON.parse(readFileSync(0,'utf8'))})+'\\n');if(e==='context')process.stdout.write('Peers: Mina and Miso');`,
  );
  const calls: any[] = [];
  const images = join(root, "attachments/companion");
  mkdirSync(images, { recursive: true });
  const imagePath = join(images, "00000000-0000-4000-8000-000000000000.png");
  writeFileSync(
    imagePath,
    Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAwMCAO+a2uoAAAAASUVORK5CYII=", "base64"),
  );
  const client = {
    session: {
      get: async ({ path }: any) => ({ data: path.id === "child" ? { parentID: "root" } : { directory: "/project" } }),
      message: async () => ({ data: { parts: [{ id: "part1", type: "text", text: "Hello" }] } }),
    },
    postSessionIdPermissionsPermissionId: async (args: any) => {
      calls.push(args);
    },
    _client: {
      post: async (args: any) => {
        calls.push(args);
      },
    },
  };
  const hooks = await plugin(
    { client },
    { tap: [process.execPath, sink], spawn: "session", character: "mina", stateDir: root, imagesDir: images, prompt: "You are Mina." },
  );
  const emit = (type: string, properties: any) => hooks.event!({ event: { id: type, type, properties } });
  const rows = () =>
    readFileSync(events, "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l));
  try {
    await hooks["chat.message"]!(
      { sessionID: "root" },
      { message: { id: "user1", time: { created: 100 } }, parts: [{ type: "text", text: "Hi\nthere" }] },
    );
    const system = { system: [] as string[] };
    await hooks["experimental.chat.system.transform"]!({ sessionID: "root", model: { limit: { context: 1000 } } }, system);
    assert.deepEqual(system.system, ["You are Mina.", "Peers: Mina and Miso"]);
    const before = rows().length;
    for (let i = 0; i < 50; i++) await emit("message.part.updated", { part: { sessionID: "root", type: "text", text: "partial" } });
    assert.equal(rows().length, before, "token deltas do no backend work");
    await emit("session.created", { info: { id: "child", parentID: "root", title: "Explore" } });
    await hooks["chat.message"]!({ sessionID: "child" }, { message: { id: "child-user" }, parts: [] });
    await hooks["experimental.text.complete"]!({ sessionID: "child", partID: "child-reply" }, { text: "Private child reply" });
    await hooks["experimental.text.complete"]!({ sessionID: "root", partID: "part1" }, { text: "Hello" });
    await emit("message.updated", {
      info: {
        id: "assistant1",
        sessionID: "root",
        role: "assistant",
        time: { created: 150, completed: 200 },
        finish: "stop",
        tokens: { input: 200, output: 50, cache: { read: 50, write: 0 } },
        cost: 0.25,
      },
    });
    assert.equal(rows().flatMap((r) => r.data.says ?? []).length, 1);
    assert.equal(rows().find((r) => r.event === "vitals").data.mana.remaining, 70);
    assert.deepEqual(
      rows().find((r) => r.event === "vitals").data.usage,
      { input: 200, cached: 50, cacheWrite: 0, output: 50, cost: 0.25 },
      "what the session has spent is reported with its context",
    );
    const taps = rows().filter((r) => r.event === "vitals").length;
    await emit("message.updated", { info: { id: "user2", sessionID: "root", role: "user", time: { created: 210 } } });
    assert.equal(rows().filter((r) => r.event === "vitals").length, taps, "a prompt's update reports nothing: her context stays as it was");
    assert.equal(rows().at(-1).data.status, "done");
    assert.equal(rows().at(-1).data.episode.state, "succeeded", "only a normal final response reports victory");
    for (const sessionID of ["child", "child", "root"]) {
      await emit("message.updated", {
        info: {
          id: "extra-" + sessionID,
          sessionID,
          summary: sessionID === "root",
          role: "assistant",
          time: { completed: 250 },
          tokens: { input: 5, output: 2, reasoning: 1, cache: { read: 3, write: 4 } },
          cost: 0.125,
        },
      });
    }
    const latest = rows().findLast((r) => r.event === "vitals").data;
    assert.deepEqual(latest.usage, { input: 210, cached: 56, cacheWrite: 8, output: 56, cost: 0.5 });
    assert.equal(latest.mana.remaining, 70);
    await emit("session.status", { sessionID: "root", status: { type: "idle" } });
    assert.equal(rows().at(-1).data.episode, undefined, "idle must not manufacture or duplicate a completion");
    await emit("permission.asked", { id: "perm1", sessionID: "child", permission: "bash", patterns: ["pwd"], always: ["pwd"] });
    const askPath = join(root, "asks/topen.json");
    const ask = JSON.parse(readFileSync(askPath, "utf8"));
    assert.equal(ask.summary, "pwd");
    assert.equal(calls.length, 0, "opening an ask never approves it");
    mkdirSync(join(root, "answers"));
    writeFileSync(join(root, "answers", `${ask.id}.json`), JSON.stringify({ answer: "allow" }));
    await waitFor(() => calls.length === 1 && !existsSync(askPath));
    assert.deepEqual(calls[0].body, { response: "once" });
    assert.equal(calls[0].path.id, "child");
    await emit("question.asked", {
      id: "q1",
      sessionID: "root",
      questions: [{ question: "Which?", options: [{ label: "A" }, { label: "B" }] }],
    });
    const q = JSON.parse(readFileSync(askPath, "utf8"));
    writeFileSync(join(root, "answers", `${q.id}.json`), JSON.stringify({ answer: { answers: { "Which?": "B" } } }));
    await waitFor(() => calls.length === 2 && !existsSync(askPath));
    assert.deepEqual(calls[1].body, { answers: [["B"]] });
    await emit("permission.asked", { id: "perm2", sessionID: "root", permission: "edit", patterns: ["file"], always: [] });
    await emit("permission.replied", { sessionID: "root", requestID: "perm2", reply: "reject" });
    assert.equal(existsSync(askPath), false, "a native-terminal answer clears the companion prompt");
    assert.equal(calls.length, 2);
    const output: any = {
      message: { id: "image-prompt", time: { created: 300 } },
      parts: [
        {
          type: "text",
          text: `What is this?\n\nAttached images — open these files to inspect their visual contents:\n![Attached image](<${imagePath}>) `,
        },
      ],
    };
    await hooks["chat.message"]!({ sessionID: "root" }, output);
    assert.equal(output.parts[1].type, "file");
    assert.match(output.parts[1].url, /^data:image\/png;base64,/);
    assert.equal(output.parts[1].messageID, "image-prompt");
    await emit("message.updated", {
      info: {
        id: "aborted",
        sessionID: "root",
        role: "assistant",
        time: { created: 300, completed: 400 },
        error: { name: "MessageAbortedError" },
      },
    });
    assert.equal(rows().at(-1).data.status, "idle", "an intentional interruption is not an agent failure");
    assert.equal(rows().at(-1).data.episode.state, "cancelled");
    const archive = readFileSync(join(root, "transcripts/opencode/root.jsonl"), "utf8");
    assert.match(archive, /Hi\\nthere/);
    assert.doesNotMatch(archive, /Private child reply|partial/);
  } finally {
    await hooks.dispose!();
    if (old === undefined) delete process.env.HC_TERMINAL_ID;
    else process.env.HC_TERMINAL_ID = old;
    rmSync(root, { recursive: true, force: true });
  }
});

test("OpenCode tap preserves multiline messages and ignores events from replaced sessions", () => {
  const old = process.env.COMPANION_STATE_DIR;
  const root = mkdtempSync(join(tmpdir(), "waifu-opencode-tap-"));
  process.env.COMPANION_STATE_DIR = root;
  try {
    writeSpawn({ terminal: "topen", spawn: "s1", character: "mina", agent: "opencode", cwd: "/project", ts: 1 });
    const tap = (spawn: string, data: any) =>
      runTap(["opencode", "sync", "--character", "mina", "--spawn", spawn], { HC_TERMINAL_ID: "topen" }, () => JSON.stringify(data));
    tap("s1", { status: "working", you: { id: "u", text: "one\ntwo" } });
    tap("s1", { status: "done", says: [{ id: "m", text: "Reply", face: "done" }], end: {} });
    assert.equal(readItems("topen")[0].text, "one\ntwo");
    assert.equal(readStatus("topen")?.status, "done");
    assert.equal(
      companionStatus({ address: "topen", state: "live", labels: { "companion.agent": "opencode", "companion.spawn": "s1" } }),
      "done",
    );
    assert.equal(
      companionStatus({ address: "topen", state: "live", labels: { "companion.agent": "opencode", "companion.spawn": "new" } }),
      undefined,
    );
    tap("old", { status: "working" });
    assert.equal(readStatus("topen")?.status, "done");
    rmSync(paths.spawn("topen"));
    tap("s1", { status: "working" });
    assert.equal(readStatus("topen")?.status, "done");
  } finally {
    if (old === undefined) delete process.env.COMPANION_STATE_DIR;
    else process.env.COMPANION_STATE_DIR = old;
    rmSync(root, { recursive: true, force: true });
  }
});
