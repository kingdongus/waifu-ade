import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Herdr } from "../src/herdr.ts";
import { ensureHub, openChatTab, chatTitle, migrateViews, hubBadge } from "../src/views.ts";
import { writeSpawn, readSpawn } from "../src/store.ts";
function fixture() {
  process.env.COMPANION_STATE_DIR = mkdtempSync(join(tmpdir(), "hub-test-"));
  const terminal = {
    address: "t1",
    state: "live",
    cwd: "/repo",
    labels: { "companion.character": "mina", "companion.spawn": "s1", "companion.project": "/repo", "companion.worktree": "/repo/camp" },
  };
  const space: any = {
    id: "space",
    active: true,
    machine: null,
    tabs: [
      { id: "legacy", active: true, name: "Mina", terminals: [{ terminal: "t1", pane: "terminal-pane" }] },
      { id: "shell", terminals: [{ terminal: "shell", pane: "shell-pane" }] },
    ],
  };
  const calls: any[] = [];
  let seq = 0;
  const h = new Herdr((cmd, args) => {
    let result: any = {};
    if (cmd === "hc") {
      if (args[0] === "get") result = terminal;
      else if (args[0] === "ls") result = [terminal];
      else throw Error("Unexpected core mutation " + args[0]);
    } else if (args[0] === "ls") result = { spaces: [space] };
    else {
      const action = args[1],
        data = JSON.parse(args[2]);
      calls.push([action, data]);
      if (action === "tab.new") {
        const id = "new" + ++seq;
        space.tabs.push({ id, name: data.name, terminals: [], props: data.props });
        result = { space: "space", tab: id, pane: "pane-" + id };
      }
      if (action === "tab.close") space.tabs = space.tabs.filter((t: any) => t.id !== data.id);
      if (action === "tab.rename") space.tabs.find((t: any) => t.id === data.id).name = data.name;
      if (action === "terminal.park")
        space.tabs.forEach((t: any) => (t.terminals = t.terminals.filter((p: any) => p.terminal !== data.terminal)));
    }
    return { code: 0, stdout: JSON.stringify(result), stderr: "" };
  });
  return { h, space, terminal, calls };
}
test("hub persists identity; chat tabs are unique mod-only views and recreated after closure", () => {
  const f = fixture(),
    hub = ensureHub(f.h);
  assert.deepEqual(ensureHub(f.h), hub);
  assert.equal(f.calls.filter(([n]) => n === "tab.new").length, 1);
  assert.equal(f.space.tabs.find((t: any) => t.id === hub.tab).name, "Hub");
  hubBadge(2, f.h);
  assert.equal(f.space.tabs.find((t: any) => t.id === hub.tab).name, "Hub · ! 2");
  hubBadge(0, f.h);
  assert.equal(f.space.tabs.find((t: any) => t.id === hub.tab).name, "Hub");
  const chat = openChatTab("t1", "s1", f.h);
  assert.notEqual(chat.tab, hub.tab);
  const row = f.space.tabs.find((t: any) => t.id === chat.tab);
  assert.equal(row.name, "Mina · repo");
  assert.equal(row.props.dedicated, true);
  assert.deepEqual(row.terminals, []);
  assert.deepEqual(openChatTab("t1", "s1", f.h), chat);
  assert.equal(f.calls.filter(([n]) => n === "tab.new").length, 2);
  f.h.do("tab.close", { id: chat.tab });
  assert.equal(f.terminal.state, "live");
  assert.notEqual(openChatTab("t1", "s1", f.h).tab, chat.tab);
  assert.throws(() => openChatTab("t1", "old", f.h), /changed/);
});
test("duplicate character project names include worktree and session", () => {
  const f = fixture(),
    other = { ...f.terminal, address: "t2" };
  assert.equal(chatTitle(f.terminal, [f.terminal, other]), "Mina · repo · camp · t1");
});
test("migration parks the verified agent before closing its old view and preserves shells", () => {
  const f = fixture();
  writeSpawn({ terminal: "t1", spawn: "s1", character: "mina", agent: "claude", cwd: "/repo", tab: "legacy", modPane: "mod-pane", ts: 1 });
  const r = migrateViews(
    [
      { pane: "terminal-pane", tab: "legacy", terminal: "t1" },
      { pane: "mod-pane", tab: "legacy", mod: "companion" },
      { pane: "shell-pane", tab: "shell", terminal: "shell" },
    ],
    f.h,
  );
  assert.deepEqual(r.migrated, ["t1"]);
  assert.deepEqual(r.warnings, []);
  assert.equal(f.terminal.state, "live");
  assert.ok(f.space.tabs.some((t: any) => t.id === "shell"));
  assert.ok(f.space.tabs.some((t: any) => t.id === r.hub.tab));
  assert.equal(readSpawn("t1")?.modPane, undefined);
  const park = f.calls.findIndex(([n]) => n === "terminal.park"),
    close = f.calls.findIndex(([n]) => n === "tab.close");
  assert.ok(park >= 0 && close > park);
});
test("migration does not touch an unverified or recycled session", () => {
  const f = fixture();
  writeSpawn({ terminal: "t1", spawn: "old", character: "mina", agent: "claude", cwd: "/repo", tab: "legacy", modPane: "mod-pane", ts: 1 });
  assert.deepEqual(migrateViews([{ pane: "mod-pane", tab: "legacy", mod: "companion" }], f.h).migrated, []);
  assert.ok(!f.calls.some(([n]) => n === "terminal.park" || n === "tab.close"));
});
