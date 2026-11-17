// Count work, rather than wall time, so performance regressions are deterministic
// on CI. Native frame/CPU measurements remain separate from this fake toolkit.
import { test } from "node:test";
import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

async function fixture() {
  const root = join(import.meta.dirname, ".."),
    dir = mkdtempSync(join(tmpdir(), "companion-perf-"));
  cpSync(join(root, "test/fake"), dir, { recursive: true });
  for (const file of readdirSync(join(root, "mod/companion")).filter((f) => f.endsWith(".js")))
    writeFileSync(
      join(dir, file),
      readFileSync(join(root, "mod/companion", file), "utf8")
        .replaceAll('from "gpui-kit"', 'from "./gpui-kit.js"')
        .replaceAll('from "gpui-base"', 'from "./gpui-base.js"')
        .replaceAll('from "herdr"', 'from "./herdr.js"'),
    );
  const herdr = join(dir, "herdr.js");
  writeFileSync(
    herdr,
    readFileSync(herdr, "utf8")
      .replace("export const readTextFile = async (p) => {", "export const readTextFile = async (p) => { (s().reads ??= []).push(p);")
      .replace("return s().execResult ??", "if(s().execHandler)return s().execHandler(command,args); return s().execResult ??")
      .replace(
        "export const setShared = (key, value) => {",
        "export const setShared = (key, value) => { (s().sharedWrites ??= []).push(key);",
      ),
  );
  const state: any = {
    home: dir,
    props: { mode: "chat" },
    terminals: [],
    agents: [],
    panes: [],
    shared: {},
    reads: [],
    sharedWrites: [],
    ran: [],
    hc: [],
    execResult: { code: 0, stdout: "[]", stderr: "" },
  };
  (globalThis as any).__herdr = state;
  const timers: any[] = [],
    tasks: Promise<any>[] = [];
  const cx: any = {
    notified: 0,
    notify() {
      cx.notified++;
    },
    focus_handle: () => ({ focus() {} }),
    bind_keys() {},
    stop_propagation() {},
    spawn(fn: any) {
      const task = fn(cx);
      tasks.push(task);
    },
    sleep: async () => {},
    timer: {
      every(ms: number, fn: any) {
        const timer = { ms, fn, cancelled: false };
        timers.push(timer);
        return {
          cancel() {
            timer.cancelled = true;
          },
        };
      },
      after(ms: number, fn: any) {
        return cx.timer.every(ms, fn);
      },
    },
    new(Class: any, props: any) {
      const view = new Class();
      view.init?.(props, cx);
      return {
        kind: "entity",
        view,
        release() {},
        set_props(p: any) {
          view.update?.(p);
        },
      };
    },
  };
  return {
    state,
    cx,
    timers,
    load: (file: string) => import(pathToFileURL(join(dir, file)).href),
    settle: async () => {
      for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 10));
    },
  };
}

test("transcript watches ignore heartbeats and similarly named terminals", async () => {
  const { load } = await fixture(),
    { transcriptChanged } = await load("live-data.js"),
    dir = "/state";
  for (const path of [
    "/state/alive/t1",
    "/state/messages/t1h.jsonl",
    "/state/messages/t10.jsonl",
    "/state/status/t10.json",
    "/state/observer-cache/children.json",
  ])
    assert.equal(transcriptChanged([path], dir, "t1"), false, path);
  for (const path of ["/state", "/state/messages", "/state/messages/t1.jsonl", "/state/status/t1.json", "/state/asks/t1.json"])
    assert.equal(transcriptChanged([path], dir, "t1"), true, path);
  assert.equal(transcriptChanged(["/state/messages/remote__t1.jsonl"], dir, "remote/t1"), true);
});

test("polls join in flight, recover from a hung request, and reject stale completion", async () => {
  const { load } = await fixture(),
    { pollData } = await load("live-data.js");
  const original = Date.now;
  let now = 100000;
  Date.now = () => now;
  try {
    let calls = 0,
      finish: any;
    const loadOld = () => {
      calls++;
      return new Promise((r) => {
        finish = r;
      });
    };
    const old = pollData("status", 5000, loadOld);
    const joined = pollData("status", 5000, loadOld);
    assert.equal(calls, 1);
    now += 31000;
    const newer = await pollData("status", 5000, async () => {
      calls++;
      return "new";
    });
    assert.equal(newer.value, "new");
    assert.equal(calls, 2);
    finish("obsolete");
    await Promise.all([old, joined]);
    assert.equal(newer.value, "new");
    assert.equal((await pollData("status", 5000, loadOld)).value, "new");
    assert.equal(calls, 2);
    const forced = await pollData("status", 5000, async () => "changed", { force: true });
    assert.equal(forced.value, "changed");
  } finally {
    Date.now = original;
  }
});

test("ten chat views share permission polls and unchanged state does not wake every mod", async () => {
  const { load, state, cx } = await fixture(),
    { initParty, partyMethods } = await load("party.js"),
    { initBoard } = await load("quest-board.js");
  const original = Date.now;
  let now = 100000;
  Date.now = () => now;
  try {
    state.terminals = Array.from({ length: 10 }, (_, i) => ({
      address: `t${i}`,
      state: "live",
      status: "idle",
      labels: {
        "companion.character": "soleil",
        "companion.spawn": `s${i}`,
        "companion.project": "/project",
        "companion.worktree": "/project",
      },
    }));
    const owners = Array.from({ length: 10 }, () =>
      Object.assign({ partyAsks: {}, contextProps: () => ({ floating: true }), stateDir: () => state.home + "/state" }, partyMethods),
    );
    for (const owner of owners) {
      initParty(owner, cx);
      initBoard(owner, cx);
    }
    await Promise.all(owners.map((o) => o.refreshParty(cx)));
    await Promise.all(owners.map((o) => o.refreshParty(cx)));
    state.reads = [];
    state.sharedWrites = [];
    cx.notified = 0;
    for (let i = 0; i < 5; i++) {
      now += 2000;
      await Promise.all(owners.map((o) => o.refreshParty(cx)));
    }
    assert.equal(state.reads.length, 100, "one permission read and one status read per companion per poll, not per view");
    assert.equal(cx.notified, 0);
    assert.deepEqual(state.sharedWrites, []);
  } finally {
    Date.now = original;
  }
});

test("separate module generations share polls without waiting on another view lifetime", async () => {
  const first = await fixture(),
    second = await fixture();
  const a = await first.load("live-data.js"),
    b = await second.load("live-data.js");
  let finish: any,
    calls = 0;
  const key = first.state.home + ":independent-generations";
  const request = a.pollData(key, 5000, () => {
    calls++;
    return new Promise((r) => {
      finish = r;
    });
  });
  const cached = await b.pollData(key, 5000, async () => {
    calls++;
    return "duplicate";
  });
  assert.equal(calls, 1);
  assert.equal(cached.pending, true, "reader returns immediately while original view owns request");
  finish("shared result");
  await request;
  assert.equal((await b.pollData(key, 5000, async () => "wrong")).value, "shared result");
});

test("revision changes and forced refreshes cannot republish the previous result", async () => {
  const { state, load } = await fixture(),
    { pollData } = await load("live-data.js");
  const key = state.home + ":revision";
  await pollData(key, 10000, async () => "old", { revision: 1 });
  let finish: any;
  const pending = pollData(
    key,
    10000,
    () =>
      new Promise((r) => {
        finish = r;
      }),
    { revision: 2 },
  );
  const joined = await pollData(key, 10000, async () => "duplicate", { revision: 2 });
  assert.equal(joined.value, undefined, "keep published renamed/deleted state while waiting");
  finish("renamed");
  await pending;
  const forced = pollData(
    key,
    10000,
    () =>
      new Promise((r) => {
        finish = r;
      }),
    { force: true, revision: 2 },
  );
  assert.equal((await pollData(key, 10000, async () => "duplicate", { revision: 2 })).value, undefined);
  finish("accepted");
  await forced;
  assert.equal((await pollData(key, 10000, async () => "wrong", { revision: 2 })).value, "accepted");
});

test("unchanged quest data is not republished, but changed quests are", async () => {
  const { load, state, cx } = await fixture(),
    { initBoard, refreshBoard } = await load("quest-board.js");
  const owner: any = {};
  initBoard(owner, cx);
  state.execResult.stdout = JSON.stringify({ quests: { quests: [], preferences: {} }, workspaces: [], children: [], errors: {} });
  await refreshBoard(owner, cx, true);
  state.sharedWrites = [];
  cx.notified = 0;
  await refreshBoard(owner, cx, true);
  assert.deepEqual(state.sharedWrites, []);
  assert.equal(cx.notified, 0);
  state.execResult.stdout = JSON.stringify({
    quests: { quests: [{ id: "q1", state: "open" }], preferences: {} },
    workspaces: [],
    children: [],
    errors: {},
  });
  await refreshBoard(owner, cx, true);
  assert.deepEqual(state.sharedWrites, ["companion.quest-board"]);
  assert.equal(owner.questFocus.has("q1:open"), true);
});

test("successful unchanged polls remain fresh without timestamp-only publication", async () => {
  const { load } = await fixture(),
    { pollData, dataFresh } = await load("live-data.js");
  const original = Date.now;
  let now = 100000;
  Date.now = () => now;
  try {
    const snapshot = { ts: now, rows: [] };
    await pollData("children", 5000, async () => []);
    now += 20000;
    assert.equal(dataFresh("children", snapshot), false);
    await pollData("children", 5000, async () => []);
    assert.equal(dataFresh("children", snapshot), true);
    now += 20000;
    await pollData("children", 5000, async () => {
      throw Error("offline");
    });
    assert.equal(dataFresh("children", snapshot), false);
  } finally {
    Date.now = original;
  }
});

test("Hub skips invisible transcript work and closes its polling timer", async () => {
  const { load, state, cx, timers, settle } = await fixture();
  state.props = { hub: true, mode: "battlefield", terminal: "t1", spawn: "s1", character: "soleil" };
  state.terminals = [{ address: "t1", state: "live", labels: { "companion.character": "soleil", "companion.spawn": "s1" } }];
  const Mod = (await load("main.js")).default,
    mod = new Mod();
  mod.init({}, cx);
  await settle();
  // The Party poll reads status records for the "New reply" marks; the invisible chat itself reads nothing.
  assert.equal(
    state.reads.some((p: string) => /\/messages\//.test(p)),
    false,
  );
  assert.equal(
    timers.some((t) => t.ms === 500),
    false,
  );
  await mod.close(cx);
  assert.equal(mod.dataTimer === undefined, false);
  assert.equal(
    timers.filter((t) => t.ms === 2000).every((t) => t.cancelled),
    true,
  );
});

test("disposing one floating chat releases only that instance and its timers", async () => {
  const { load, state, cx, settle } = await fixture();
  state.props = { mode: "chat", dedicated: true, terminal: "t1", spawn: "s1", character: "soleil" };
  state.terminals = [{ address: "t1", state: "live", labels: { "companion.character": "soleil", "companion.spawn": "s1" } }];
  const Mod = (await load("main.js")).default,
    { PORTRAIT_INPUT, releaseChatResources } = await load("box.js");
  const first = new Mod(),
    second = new Mod(),
    dedicated = new Mod();
  first.init({ ...state.props, floating: true, resourceKey: "instance-a" }, cx);
  second.init({ ...state.props, floating: true, resourceKey: "instance-b" }, cx);
  dedicated.init({}, cx);
  await settle();
  assert.equal(PORTRAIT_INPUT.size, 3);
  releaseChatResources("instance-a");
  releaseChatResources("instance-a");
  assert.equal(first.disposed, true);
  assert.equal(PORTRAIT_INPUT.has("instance-a"), false);
  assert.equal(PORTRAIT_INPUT.has("instance-b"), true);
  assert.equal(PORTRAIT_INPUT.has(dedicated.key), true);
  assert.equal(second.disposed, undefined);
  assert.equal(dedicated.disposed, undefined);
  await second.close(cx);
  await dedicated.close(cx);
  assert.equal(PORTRAIT_INPUT.size, 0);
});

test("poll completion can publish useful data after close without touching released controls", async () => {
  const { load, state, cx } = await fixture(),
    { initBoard, refreshBoard } = await load("quest-board.js");
  const owner: any = {};
  initBoard(owner, cx);
  let finish: any;
  state.execHandler = () =>
    new Promise((r) => {
      finish = r;
    });
  const request = refreshBoard(owner, cx, true);
  owner.closing = true;
  finish({
    code: 0,
    stdout: JSON.stringify({
      quests: { quests: [{ id: "late", state: "open" }], preferences: {} },
      workspaces: [],
      children: [],
      errors: {},
    }),
    stderr: "",
  });
  await request;
  assert.equal(state.shared["companion.quest-board"].quests[0].id, "late");
  assert.equal(owner.questFocus.has("late:open"), false);
  assert.equal(cx.notified, 0);
  const calls = state.execCalls.length;
  await refreshBoard(owner, cx, true);
  assert.equal(state.execCalls.length, calls);
});

test("long tokens wrap in linear measured work without splitting Unicode", async () => {
  const { load } = await fixture(),
    { wrapSpans, wrapParts } = await load("box.js");
  const word = "🌳abcdefgh".repeat(8192);
  let measured = 0;
  const measure = (s: string) => {
    const n = Array.from(s).length;
    measured += n;
    return n;
  };
  const rows = wrapSpans([{ s: word, k: "code" }], 80, measure);
  assert.equal(rows.flatMap((r: any) => r.segs.map((s: any) => s.s)).join(""), word);
  assert.ok(rows.every((r: any) => Array.from(r.segs.map((s: any) => s.s).join("")).length <= 80));
  assert.ok(measured < word.length * 3, `measured ${measured} units for ${word.length} code units`);
  assert.equal(
    wrapParts([{ t: "say", s: word }], 80, measure)
      .map((r: any) => r.s)
      .join(""),
    word,
  );
});
