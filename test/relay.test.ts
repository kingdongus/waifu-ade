import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { tmpdir } from "node:os";
import { relayMessage } from "../src/rich.ts";
import { promptContent, resolveCrossSession, writeSpawn, recordRelayEvent, type Item } from "../src/store.ts";
import { applyTap } from "../src/tap.ts";
import { paths } from "../src/paths.ts";
import { execFile } from "node:child_process";
import { promisify } from "node:util";
import { Herdr } from "../src/herdr.ts";

const source = "uds:/tmp/cc-socks/90556.sock";
const raw = `<cross-session-message from="${source}" from-name="herdr-companions-69" from-mode="prompting">\nHello everyone.\nSecond line.\n</cross-session-message>`;

test("hc envelopes accept base-36 and remote terminal IDs, preserving content and sender", () => {
  const body = "Message from Biscuit.\n\nTequila J, you're cool. No reply needed!";
  for (const terminal of ["t10", "t1h", "tzz", "studio-mac/t1h"]) {
    const wrapped = `<hc from="${terminal}">${body}</hc>`;
    assert.deepEqual(relayMessage(wrapped), { text: body, terminal });
    assert.deepEqual(relayMessage(`<hc from="${terminal}">${wrapped}</hc>`), { text: body, terminal });
    assert.equal(relayMessage(`Example: ${wrapped}`).text, `Example: ${wrapped}`);
    assert.equal(relayMessage(wrapped + wrapped).text, wrapped + wrapped);
  }
  for (const terminal of ["../t1h", "t1h/../../secret", "not a terminal"]) {
    const wrapped = `<hc from="${terminal}">${body}</hc>`;
    assert.equal(relayMessage(wrapped).text, wrapped);
  }
});

test("Claude and Codex snapshot the companion behind an alphanumeric sender ID", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-hc-relay-"));
  writeSpawn({ terminal: "t1h", character: "sir-wilt", agent: "claude", spawn: "sir-wilt-session", cwd: "/", ts: 100 });
  for (const agent of ["claude", "codex"]) {
    const content = promptContent('<hc from="t1h">Hello, Tequila J.\n\nNo reply needed!</hc>', agent);
    assert.equal(content.raw, "Hello, Tequila J.\n\nNo reply needed!");
    assert.deepEqual(content.sender, { terminal: "t1h", character: "sir-wilt", spawn: "sir-wilt-session" });
    assert.deepEqual(promptContent(content.raw, agent, content.sender), content, "normalization is idempotent");
  }
});

test("cross-session envelopes strip transport metadata, preserve lines, and leave examples untouched", () => {
  assert.deepEqual(relayMessage(raw), { text: "Hello everyone.\nSecond line.", source, sourceName: "herdr-companions-69" });
  assert.equal(relayMessage(`Example: ${raw}`).text, `Example: ${raw}`);
  assert.equal(relayMessage(raw + raw).text, raw + raw);
  assert.equal(relayMessage(raw.replace("from-mode=", "from=")).text, raw.replace("from-mode=", "from="));
  assert.equal(relayMessage(`<cross-session-message from-name="Vera">Hello</cross-session-message>`).source, undefined);
  assert.equal(
    relayMessage(`<cross-session-message from-mode='prompting' from='${source}'>\n Hello \n</cross-session-message>`).text,
    " Hello ",
  );
});

test("cross-session identity uses live local PID and spawn labels, never a name or recycled PID", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-cross-"));
  writeSpawn({ terminal: "t16", character: "the-archivist", agent: "claude", spawn: "archive", cwd: "/", ts: 100 });
  const terminal: any = {
    address: "t16",
    state: "live",
    foreground: { pid: 90556 },
    labels: { "companion.spawn": "archive", "companion.character": "the-archivist" },
  };
  const h = new Herdr(() => ({ code: 0, stdout: JSON.stringify({ terminals: [terminal] }), stderr: "" }));
  const resolve = (endpoint: string, at = 200) => resolveCrossSession(endpoint, at, h);
  const content = promptContent(raw, "claude", undefined, { at: 200, resolve });
  assert.deepEqual(content.sender, { terminal: "t16", character: "the-archivist", spawn: "archive", source });
  assert.equal(content.raw, "Hello everyone.\nSecond line.");
  terminal.state = "finished";
  assert.deepEqual(
    promptContent(content.raw, "claude", content.sender, { resolve }).sender,
    content.sender,
    "saved identity survives source exit",
  );
  assert.equal(resolve(source), undefined);
  terminal.state = "live";
  assert.equal(resolve(source, 99), undefined, "new spawn cannot adopt old message");
  terminal.labels["companion.spawn"] = "changed";
  assert.equal(resolve(source), undefined);
  assert.equal(resolve("uds:/tmp/cc-socks/not-a-pid.sock"), undefined);
  const unknown = promptContent(raw, "claude", undefined, { resolve });
  assert.equal(unknown.sender?.character, undefined);
  assert.equal(unknown.sender?.name, "herdr-companions-69");
  assert.equal(unknown.raw, "Hello everyone.\nSecond line.");
});

test("Claude and Codex deliveries emit one metadata event, without message contents or ordinary prompts", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-deliveries-"));
  writeSpawn({ terminal: "t1h", character: "soleil", agent: "claude", spawn: "sun", cwd: "/", ts: 100 });
  for (const [agent, terminal] of [
    ["claude", "t2"],
    ["codex", "t3"],
  ]) {
    writeSpawn({ terminal, character: "mina", agent, spawn: "jade", cwd: "/", ts: 100 });
    const ctx = { terminal, character: "mina", agent, spawn: "jade", now: 1000 };
    for (const [id, text] of [
      ["human", "Hi"],
      ["example", 'Example: <hc from="t1h">Hi</hc>'],
      ["unknown", '<hc from="t99">Hi</hc>'],
      ["self", `<hc from="${terminal}">Hi</hc>`],
    ])
      applyTap({ you: { id, text } }, ctx);
    const before = existsSync(paths.relayEvents()) ? JSON.parse(readFileSync(paths.relayEvents(), "utf8")).length : 0;
    const result = { you: { id: "delivered", text: '<hc from="t1h">Private message content</hc>' } };
    applyTap(result, ctx);
    applyTap(result, { ...ctx, now: 1100 });
    const json = readFileSync(paths.relayEvents(), "utf8"),
      events = JSON.parse(json);
    assert.equal(events.length, before + 1);
    assert.doesNotMatch(json, /Private message content/);
    assert.deepEqual(events.at(-1).from, { terminal: "t1h", character: "soleil", spawn: "sun" });
    assert.deepEqual(events.at(-1).to, { terminal, character: "mina", spawn: "jade" });
    assert.equal(events.at(-1).ts, 1000);
  }
  assert.equal(JSON.parse(readFileSync(paths.relayEvents(), "utf8")).length, 2);
});

test("messages queued during a turn emit mail once with their original delivery time", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-queued-mail-"));
  writeSpawn({ terminal: "t1", character: "soleil", agent: "claude", spawn: "sun", cwd: "/", ts: 100 });
  writeSpawn({ terminal: "t2", character: "mina", agent: "claude", spawn: "jade", cwd: "/", ts: 100 });
  const ctx = { terminal: "t2", character: "mina", agent: "claude", spawn: "jade", now: 1200 };
  const steered = [{ id: "queued", ts: 1100, text: '<hc from="t1">Take a look.</hc>' }];
  applyTap({ steered }, ctx);
  applyTap({ steered }, { ...ctx, now: 1300 });
  const events = JSON.parse(readFileSync(paths.relayEvents(), "utf8"));
  assert.equal(events.length, 1);
  assert.equal(events[0].ts, 1100);
  assert.equal(events[0].from.terminal, "t1");
  assert.equal(events[0].to.terminal, "t2");
});

test("resolved cross-session mail, bounded history and stale identities use the same delivery feed", () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-delivery-bound-"));
  writeSpawn({ terminal: "t1", character: "soleil", agent: "claude", spawn: "sun", cwd: "/", ts: 100 });
  writeSpawn({ terminal: "t2", character: "mina", agent: "codex", spawn: "jade", cwd: "/", ts: 100 });
  const content = promptContent(raw, "claude", undefined, {
    at: 1000,
    resolve: () => ({ terminal: "t1", character: "soleil", spawn: "sun", source }),
  });
  const item: Item = {
    v: 2,
    kind: "you",
    id: "cross-session",
    ts: 1000,
    terminal: "t2",
    character: "mina",
    agent: "codex",
    spawn: "jade",
    ...content,
  };
  recordRelayEvent(item);
  recordRelayEvent(item);
  assert.equal(JSON.parse(readFileSync(paths.relayEvents(), "utf8")).length, 1);
  for (let i = 0; i < 150; i++) recordRelayEvent({ ...item, id: `burst-${i}`, ts: 1100 + i });
  const rows = () => JSON.parse(readFileSync(paths.relayEvents(), "utf8"));
  assert.equal(rows().length, 128);
  recordRelayEvent({ ...item, id: "later", ts: 100000 });
  assert.equal(rows().length, 1, "old events expire");
  writeSpawn({ terminal: "t1", character: "soleil", agent: "claude", spawn: "new-sun", cwd: "/", ts: 100001 });
  recordRelayEvent({ ...item, id: "stale-sender", ts: 100002 });
  assert.equal(rows().length, 1);
  recordRelayEvent({
    ...item,
    id: "stale-receiver",
    spawn: "old-jade",
    ts: 100002,
    sender: { terminal: "t1", character: "soleil", spawn: "new-sun" },
  });
  assert.equal(rows().length, 1, "reused terminal IDs cannot animate the wrong companion");
});

test("concurrent recipient hooks preserve all delivery events", async () => {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "companion-delivery-parallel-"));
  for (const [terminal, character, spawn] of [
    ["t1", "soleil", "sun"],
    ["t2", "mina", "jade"],
    ["t3", "miso", "cat"],
  ])
    writeSpawn({ terminal, character, spawn, agent: "claude", cwd: "/", ts: 100 });
  const module = new URL("../src/store.ts", import.meta.url).href;
  await Promise.all(
    [
      ["t2", "mina", "jade"],
      ["t3", "miso", "cat"],
    ].map(([terminal, character, spawn]) => {
      const item = {
        v: 2,
        kind: "you",
        id: "",
        ts: 1000,
        terminal,
        character,
        spawn,
        agent: "claude",
        text: "private",
        parts: [],
        sender: { terminal: "t1", character: "soleil", spawn: "sun" },
      };
      return promisify(execFile)(process.execPath, [
        "--input-type=module",
        "-e",
        `import {recordRelayEvent} from ${JSON.stringify(module)};const item=${JSON.stringify(item)};for(let i=0;i<40;i++)recordRelayEvent({...item,id:String(i)});`,
      ]);
    }),
  );
  const events = JSON.parse(readFileSync(paths.relayEvents(), "utf8"));
  assert.equal(events.length, 80);
  assert.equal(new Set(events.map((e: any) => e.id)).size, 80);
});
