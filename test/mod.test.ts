// Loads the real mod against fake gpui-kit/herdr modules and renders it. This
// catches logic errors and missing data paths; GPUI behaviour itself is only
// checked by `herdr-app check` and a look in the app.

import { test } from "node:test";
import assert from "node:assert/strict";
import { cpSync, mkdtempSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const root = join(import.meta.dirname, "..");

async function loadMod(file = "main.js") {
  const dir = mkdtempSync(join(tmpdir(), "companion-mod-"));
  for (const f of readdirSync(join(root, "test/fake"))) cpSync(join(root, "test/fake", f), join(dir, f));
  for (const f of readdirSync(join(root, "mod/companion")).filter((n) => n.endsWith(".js"))) {
    const src = readFileSync(join(root, "mod/companion", f), "utf8")
      .replaceAll('from "gpui-kit"', 'from "./gpui-kit.js"')
      .replaceAll('from "gpui-base"', 'from "./gpui-base.js"')
      .replaceAll('from "herdr"', 'from "./herdr.js"');
    writeFileSync(join(dir, f), src);
  }
  const mod = await import(pathToFileURL(join(dir, file)).href);
  return file === "main.js" ? mod.default : mod;
}

function fakeCx() {
  const timers: { ms: number; fn: (cx: any) => void; cancelled: boolean }[] = [];
  const tasks: Promise<unknown>[] = [];
  let spawned = 0;
  const cx: any = {
    notified: 0,
    childNotified: 0,
    targets: [] as unknown[],
    notify(target?: unknown) {
      if (target) {
        cx.childNotified++;
        cx.targets.push(target);
      } else cx.notified++;
    },
    spawn(fn: (cx: any) => Promise<unknown>) {
      spawned++;
      tasks.push(fn(cx));
    },
    get spawned() {
      return spawned;
    },
    timer: {
      every(ms: number, fn: (cx: any) => void) {
        const t = { ms, fn, cancelled: false };
        timers.push(t);
        return {
          cancel() {
            t.cancelled = true;
          },
        };
      },
      after(ms: number, fn: (cx: any) => void) {
        return cx.timer.every(ms, fn);
      },
    },
    sleep: async () => {},
    bind_keys() {},
    focus_handle() {
      return { focus() {} };
    },
    // A retained child view: the walker renders it in place.
    new(Class: any, props: any) {
      const v = new Class(props);
      v.init?.(props, cx);
      return {
        kind: "entity",
        view: v,
        release() {
          return true;
        },
        set_props(p: any) {
          v.update?.(p);
        },
      };
    },
    stop_propagation() {},
    flushLayout() {
      for (const t of timers.filter((t) => t.ms === 1 && !t.cancelled)) {
        t.cancelled = true;
        t.fn(cx);
      }
    },
  };
  // Settle waits for the finite tasks a view spawned (init, reloads, polls), however slow the
  // machine; the endless loops (watchFolder, nextCommand) only get a short turn each.
  const settle = async () => {
    let seen = 0;
    for (let round = 0; round < 20 && seen < tasks.length; round++) {
      const batch = tasks.slice(seen);
      seen = tasks.length;
      await Promise.all(batch.map((t) => Promise.race([Promise.resolve(t).catch(() => {}), new Promise((r) => setTimeout(r, 100))])));
    }
    await new Promise((r) => setTimeout(r, 20));
  };
  return { cx, timers, settle };
}

// The native event loop completes deferred transcript layout between frames.
function renderSettled(m: any, cx: any) {
  const render = () => {
    (globalThis as any).__gpuiRendering = true;
    try {
      return m.render(cx);
    } finally {
      (globalThis as any).__gpuiRendering = false;
    }
  };
  render();
  cx.flushLayout();
  return render();
}

const rootOf = (el: any) => el;
const expand = (el: any) => (el?.kind === "entity" ? [el.view.render()] : (el?.kids ?? []));
function text(el: any): string[] {
  if (el == null) return [];
  if (typeof el === "string") return [el];
  return expand(el).flatMap(text);
}
function find(el: any, pred: (e: any) => boolean): any[] {
  if (!el || typeof el !== "object") return [];
  return [...(pred(el) ? [el] : []), ...expand(el).flatMap((k: any) => find(k, pred))];
}

function setup(home: string, over: Record<string, unknown> = {}) {
  (globalThis as any).__herdr = {
    home,
    props: { mode: "chat", terminal: "t7", character: "soleil", spawn: "s1", tab: "tb1" },
    terminals: [{ address: "t7", state: "live", status: "working", labels: { "companion.character": "soleil", "companion.spawn": "s1" } }],
    agents: [{ address: "t7", status: "working" }],
    panes: [
      { pane: "p2", mod: "companion", tab: "tb1" },
      { pane: "p1", terminal: "t7", tab: "tb1" },
    ],
    ran: [],
    hc: [],
    shared: {},
    ...over,
  };
}

type Row = { kind: "you" | "say"; id: string; text: string; face?: string; spawn?: string; ts?: number };
function writeLog(home: string, rows: Row[]) {
  const dir = join(home, ".local/state/waifu/messages");
  mkdirSync(dir, { recursive: true });
  const lines = rows.map((r, i) =>
    JSON.stringify({
      v: 2,
      kind: r.kind,
      id: r.id,
      ts: r.ts ?? i + 1,
      terminal: "t7",
      character: "soleil",
      agent: "claude",
      spawn: r.spawn ?? "s1",
      parts: [{ t: "say", s: r.text }],
      text: r.text,
      face: r.face,
    }),
  );
  writeFileSync(join(dir, "t7.jsonl"), lines.join("\n") + "\n");
}

test("renders the ready state, the input field and the live portrait", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  assert.ok(text(tree).includes("Soleil is ready."));
  assert.ok(text(tree).includes("Talk to Soleil…"), "input placeholder");
  m.portrait.view.render();
  assert.equal(m.portrait.view.shown, "working");
});

test("a turn renders as you + one box per message; older boxes keep their face, the newest is live", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, {
    agents: [{ address: "t7", status: "idle" }],
    terminals: [{ address: "t7", state: "live", status: "idle", labels: { "companion.character": "soleil" } }],
  });
  writeLog(home, [
    { kind: "you", id: "p1", text: "fix the login bug" },
    { kind: "say", id: "A", text: "Hmph. Looking.", face: "working" },
    { kind: "say", id: "B", text: "Found it in auth.ts.", face: "working" },
    { kind: "say", id: "C", text: "Fixed. Not that you'd notice.", face: "done" },
  ]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  const all = text(tree);
  for (const s of ["fix the login bug", "Hmph. Looking.", "Found it in auth.ts.", "Fixed. Not that you'd notice."])
    assert.ok(all.includes(s), s);
  assert.equal(all.filter((x) => x === "Soleil").length, 1, "nameplate on the first box of the turn only");
  const frozen = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && /^f-[AB]$/.test(String(a[0]))));
  assert.equal(frozen.length, 2, "A and B draw frozen faces");
  assert.ok(find(tree, (e) => e === m.portrait).length === 1, "C uses the live portrait");
});

test("a new message types out in its own box; click finishes it; the list scrolls to the bottom", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, { agents: [{ address: "t7", status: "working" }] });
  writeLog(home, [{ kind: "you", id: "p1", text: "go" }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  writeLog(home, [
    { kind: "you", id: "p1", text: "go" },
    { kind: "say", id: "A", text: "Ugh, fine. I fixed the login bug.", face: "working" },
  ]);
  const bottoms = m.scroll.bottoms;
  await m.reload(cx, false);
  assert.ok(m.scroll.bottoms > bottoms, "scrolled to the new box");
  const reveal = timers.find((t) => t.ms === 40 && !t.cancelled)!;
  reveal.fn(cx);
  const partial = text(renderSettled(m, cx)).join("");
  assert.ok(partial.length > 0 && !partial.includes("I fixed the login bug."), "only a prefix is shown");
  m.portrait.view.render();
  assert.equal(m.portrait.view.shown, "done", "typing beats a stale working status");
  rootOf(renderSettled(m, cx)).calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  assert.ok(text(renderSettled(m, cx)).includes("Ugh, fine. I fixed the login bug."), "click finishes the box");
});

test("the field sends to the terminal with hc send and shows the line until the hook records it", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.set_value("  add tests please ");
  await m.send(cx);
  assert.deepEqual((globalThis as any).__herdr.hc.at(-1), ["send", "t7", "add tests please"]);
  assert.equal(m.input.value(), "");
  assert.ok(text(renderSettled(m, cx)).includes("add tests please"), "pending line shown");
  writeLog(home, [{ kind: "you", id: "p9", text: "add tests please", ts: Date.now() }]);
  await m.reload(cx, false);
  assert.deepEqual(m.pendingYous, [], "pending line replaced by the logged one");
  // blocked: hc send refuses with exit 9; the text goes back into the field
  (globalThis as any).__herdr.hcResult = { code: 9, stdout: "", stderr: "blocked" };
  m.input.set_value("hello?");
  await m.send(cx);
  assert.equal(m.input.value(), "hello?");
  assert.ok(text(renderSettled(m, cx)).some((s: string) => s.includes("waiting on you in the terminal")));
});

test("Shift+Enter adds a line to the field; Enter sends the lines together", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const sent = (globalThis as any).__herdr.hc.length;
  m.input.set_value("first line");
  m.input.fire("submit", cx, { shift: true });
  assert.equal(m.input.value(), "first line\n", "shift adds a newline");
  assert.equal((globalThis as any).__herdr.hc.length, sent, "and does not send");
  m.input.replace("second line");
  m.input.fire("submit", cx, {});
  await settle();
  assert.deepEqual((globalThis as any).__herdr.hc.at(-1), ["send", "t7", "first line\nsecond line"]);
});

test("ignores items from an earlier spawn on the same terminal", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home);
  writeLog(home, [{ kind: "say", id: "old", text: "old session", spawn: "other" }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  assert.ok(!text(renderSettled(m, cx)).includes("old session"));
});

test("closes its own pane a few seconds after the terminal ends", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tick = timers.find((t) => t.ms === 2000)!;
  tick.fn(cx); // sees it live
  (globalThis as any).__herdr.terminals = [];
  tick.fn(cx);
  assert.ok(text(renderSettled(m, cx)).join(" ").includes("waves goodbye"));
  m.goneSince = Date.now() - 5000;
  tick.fn(cx);
  assert.deepEqual((globalThis as any).__herdr.ran.at(-1), ["pane.close", { pane: "p2" }]);
});

test("alone in its tab, the box closes the tab (confirmed); a terminal that never appears counts as ended", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, { terminals: [], agents: [], panes: [{ pane: "p2", mod: "companion", tab: "tb1" }] });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tick = timers.find((t) => t.ms === 2000)!;
  tick.fn(cx);
  assert.equal((globalThis as any).__herdr.ran.length, 0, "not closed while the terminal may still be starting");
  m.startedAt = Date.now() - 20_000;
  tick.fn(cx);
  m.goneSince = Date.now() - 5000;
  tick.fn(cx);
  assert.deepEqual((globalThis as any).__herdr.ran.at(-1), ["tab.close", { id: "tb1", confirmed: true }]);
});

test("a released terminal shows the released notice", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  renderSettled(m, cx);
  (globalThis as any).__herdr.terminals = [{ address: "t7", state: "live", status: "idle", labels: {} }];
  assert.ok(text(renderSettled(m, cx)).includes("This companion was released."));
});

test("typing ticks don't rebuild the live portrait; watch loops don't pile up", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, { agents: [{ address: "t7", status: "idle" }] });
  mkdirSync(join(home, ".local/state/waifu"), { recursive: true });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  writeLog(home, [{ kind: "say", id: "A", text: "A".repeat(200), face: "working" }]);
  await m.reload(cx, false);
  const targetsBefore = cx.targets.length,
    notifiedBefore = cx.notified;
  const reveal = timers.find((t) => t.ms === 40 && !t.cancelled)!;
  for (let i = 0; i < 3; i++) reveal.fn(cx);
  assert.ok(!cx.targets.slice(targetsBefore).includes(m.portrait), "portrait untouched while typing");
  assert.equal(cx.notified, notifiedBefore, "a typing tick redraws its own row, never the window");
  assert.equal(cx.targets.length - targetsBefore, 3, "one row redraw per tick");
  assert.ok(
    m.rowViews.size >= 1 && cx.targets.at(-1) === m.rowViews.get("A")?.view,
    "the typing row is the retained row view of the newest message",
  );
  for (let i = 0; i < 1000 && !reveal.cancelled; i++) reveal.fn(cx);
  assert.ok(reveal.cancelled && m.typingId === null, "typed to the end");
  assert.equal(cx.notified, notifiedBefore, "finishing the message redraws its row, never the window");
  m.playEffects("A", cx);
  const fx = timers.find((t) => t.ms === 60 && !t.cancelled)!,
    fxBefore = cx.targets.length;
  fx.fn(cx);
  assert.equal(cx.notified, notifiedBefore, "an effects tick redraws its rows, never the window");
  assert.equal(cx.targets[fxBefore], m.rowViews.get("A")?.view);
  m.rowViews.get("A")!.view.release();
  m.rowViews.delete("A");
  fx.fn(cx);
  assert.equal(cx.notified, notifiedBefore, "a vanished row plays no more");
  assert.equal(m.fxStart.has("A"), false);
  const spawnedBefore = cx.spawned;
  const tick = timers.find((t) => t.ms === 2000)!;
  for (let i = 0; i < 5; i++) tick.fn(cx);
  assert.equal(
    cx.spawned,
    spawnedBefore + 2,
    "one heartbeat in flight and one pending party refresh; ticks never queue more, and no extra watch loops",
  );
});

const G = (over: Record<string, unknown> = {}) => ({
  textWidth: 20,
  youWidth: 12,
  measure: (x: string) => x.length,
  measureSmall: (x: string) => x.length,
  lineH: 30,
  smallLineH: 18,
  portraitBox: 204,
  smallBox: 108,
  textPad: 24,
  plateH: 36,
  youPad: 12,
  gap: 8,
  blockGap: 15,
  headGap: 27,
  indentStep: 4,
  cellPad: 1,
  sepH: 30,
  stage: true,
  shape: null,
  newestId: "B",
  now: Date.UTC(2026, 10, 6, 12),
  ...over,
});

test("layoutRows: separators before prompts, exact heights, nameplate on a turn's first box, big face only on the newest", async () => {
  const { layoutRows } = await loadMod("box.js");
  const items = [
    { kind: "you", id: "p", ts: Date.UTC(2026, 10, 6, 11, 5), parts: [{ t: "say", s: "one two three" }] },
    { kind: "say", id: "A", blocks: [{ t: "p", spans: [{ s: "x ".repeat(30) }] }] },
    { kind: "say", id: "B", blocks: [{ t: "p", spans: [{ s: "short" }] }] },
  ];
  const rows = layoutRows(items, G());
  assert.equal(rows[0].sep, true);
  assert.match(rows[0].label, /^\d\d:\d\d$/, "same day: just the time");
  assert.deepEqual(
    rows.slice(1).map((r: any) => r.nameplate),
    [false, true, false],
  );
  assert.equal(rows[1].height, 2 * 18 + 12 + 8, "you: two wrapped lines");
  assert.equal(rows[2].big, false);
  assert.equal(rows[2].height, 3 * 30 + 24 + 36 + 8, "older box: its text, taller than the small face");
  assert.equal(rows[3].big, true);
  assert.equal(rows[3].height, 204 + 8, "newest box: as tall as the big face");
});

test("rich layout: styled spans wrap together, list items hang, headings and blocks are spaced, tables become grids", async () => {
  const { layoutBlocks, wrapSpans, lineText, visibleRich, linesLength, turnLabel } = await loadMod("box.js");
  const m = (x: string) => x.length;
  const lines = wrapSpans([{ s: "fix " }, { s: "auth.ts", k: "code" }, { s: " now please today" }], 12, m, { h: 30 });
  assert.deepEqual(lines.map(lineText), ["fix auth.ts", "now please", "today"]);
  assert.deepEqual(lines[0].segs, [{ s: "fix " }, { s: "auth.ts", k: "code" }]);
  const li = wrapSpans([{ s: "alpha beta gamma delta" }], 14, m, { first: 0, rest: 2, prefix: { s: "• ", k: "marker" }, h: 30 });
  assert.deepEqual(
    li.map((l: any) => [l.indent, lineText(l)]),
    [
      [0, "• alpha beta"],
      [2, "gamma delta"],
    ],
    "hanging indent",
  );
  const blocks = [
    { t: "p", spans: [{ s: "intro" }] },
    { t: "h", spans: [{ s: "Steps" }] },
    { t: "li", marker: "1.", depth: 0, spans: [{ s: "one" }] },
    { t: "li", marker: "2.", depth: 0, spans: [{ s: "two" }] },
    {
      t: "table",
      header: true,
      rows: [
        [[{ s: "file" }], [{ s: "ok" }]],
        [[{ s: "a.ts" }], [{ s: "yes" }]],
      ],
    },
  ];
  const laid = layoutBlocks(blocks, G({ textWidth: 40 }));
  const kinds = laid.map((l: any) => (l.gap ? `gap${l.h}` : l.cells ? "row" : lineText(l)));
  assert.deepEqual(kinds, ["intro", "gap27", "Steps", "gap15", "1. one", "2. two", "gap15", "row", "row"]);
  assert.equal(laid[2].segs[0].k, "head");
  assert.deepEqual(
    laid.at(-2).cells.map((c: any) => c.w),
    [6, 5],
    "columns sized to their widest cell",
  );
  assert.equal(laid.at(-2).header, true);
  // a table too wide for the box falls back to "a │ b" lines
  const narrow = layoutBlocks([blocks[4]], G({ textWidth: 8 }));
  assert.ok(narrow.every((l: any) => !l.cells));
  assert.ok(narrow.map(lineText).join(" ").includes("│"));
  assert.equal(linesLength(visibleRich(lines, 6)), 6);
  assert.match(turnLabel(Date.UTC(2026, 9, 1, 9), Date.UTC(2026, 10, 6, 12)), /^Oct 1, \d\d:\d\d$/, "another day: the date too");
});

test("each character's chat uses her own font; font_override wins; wrapping uses measured glyph widths", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, {
    props: { mode: "chat", terminal: "t7", character: "mina", spawn: "s1", tab: "tb1" },
    terminals: [{ address: "t7", state: "live", status: "idle", labels: { "companion.character": "mina" } }],
  });
  writeLog(home, [{ kind: "say", id: "A", text: "Short.", face: "done" }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const fontOf = (tree: any) => tree.calls.find(([k]: any) => k === "font_family")?.[1][0];
  const chatFont = () => fontOf(find(renderSettled(m, cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "chat"))[0]);
  assert.equal(fontOf(renderSettled(m, cx)), "Helvetica Neue");
  assert.equal(chatFont(), "DotGothic16");
  assert.equal(m.font().size, 16);
  m.cfg.font_override = "PxPlus IBM VGA 8x16";
  assert.equal(fontOf(renderSettled(m, cx)), "Helvetica Neue", "controls keep a fixed readable font");
  assert.equal(chatFont(), "PxPlus IBM VGA 8x16");
  // probes report a proportional font: "i" narrow, "W" wide; lines wrap on real widths
  const narrow: Record<string, number> = { i: 2, W: 20, " ": 4, x: 6 };
  for (const ch of Array.from({ length: 95 }, (_, k) => String.fromCharCode(32 + k))) m.probe[ch] = 12 + 10 * (narrow[ch] ?? 8);
  m.probe.x = 12 * 6; // x + x×10 + x = 12 x
  m.settleGlyphs(cx);
  assert.equal(m.glyphs.w.i, 2);
  assert.equal(m.glyphs.w.W, 20);
  const g = m.grid();
  assert.ok(g.ready);
  assert.equal(g.measure("iiii"), 8);
  assert.equal(g.measure("WW"), 40);
});

test("wrapParts with a pixel measure: proportional text fills lines by width, not by count", async () => {
  const { wrapParts, measurer } = await loadMod("box.js");
  const m = measurer({ i: 2, W: 20, " ": 4 }, 8);
  // 70 px: "iiiiiiiiii WW" is 20 + 4 + 40 = 64 and fits; adding " iiii" (+12) would not
  const lines = wrapParts([{ t: "say", s: "iiiiiiiiii WW iiii" }], 70, m);
  assert.deepEqual(
    lines.map((l: any) => l.s),
    ["iiiiiiiiii WW", "iiii"],
  );
  // by character count the same 18 characters would have fitted one 18-column line
  assert.deepEqual(
    wrapParts([{ t: "say", s: "WWWW WWWW" }], 100, m).map((l: any) => l.s),
    ["WWWW", "WWWW"],
    "wide glyphs wrap early",
  );
});

test("fonts with broken ligatures get a zero-width joiner break; short chats sit on the input field", async () => {
  const { breakLigatures, measurer, ZWNJ } = await loadMod("box.js");
  assert.equal(breakLigatures("first files offline"), `f${ZWNJ}irst f${ZWNJ}iles of${ZWNJ}f${ZWNJ}line`);
  assert.equal(measurer({ f: 5, i: 2 }, 9)(`f${ZWNJ}i`), 7, "the joiner has no width");

  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, {
    props: { mode: "chat", terminal: "t7", character: "mimi", spawn: "s1", tab: "tb1" },
    terminals: [{ address: "t7", state: "live", status: "idle", labels: { "companion.character": "mimi" } }],
  });
  writeLog(home, [{ kind: "say", id: "A", text: "I'd look at the first file.", face: "done" }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  assert.equal(m.font().ligatures, false);
  assert.ok(
    text(renderSettled(m, cx)).some((s: string) => s.includes(`f${ZWNJ}irst`)),
    "Mimi's text is broken up",
  );
  m.listH = 900;
  const list = find(renderSettled(m, cx), (e) => e.calls?.some(([k]: any) => k === "v_virtual_list"))[0];
  const [count, sizes] = list.calls.find(([k]: any) => k === "v_virtual_list")[1];
  assert.equal(count, 2, "spacer + one row");
  assert.equal(
    sizes.reduce((a: number, b: number) => a + b, 0),
    900,
    "together they fill the pane",
  );
});

test("styled text renders in colour; copy puts the message's markdown on the clipboard; select shows it as selectable text", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, { agents: [{ address: "t7", status: "idle" }] });
  const dir = join(home, ".local/state/waifu/messages");
  mkdirSync(dir, { recursive: true });
  const raw = "Fixed `auth.ts`, **finally**.";
  writeFileSync(
    join(dir, "t7.jsonl"),
    JSON.stringify({
      v: 2,
      kind: "say",
      id: "A",
      ts: 1,
      terminal: "t7",
      character: "soleil",
      agent: "claude",
      spawn: "s1",
      raw,
      text: "Fixed auth.ts, finally.",
      parts: [{ t: "say", s: "Fixed auth.ts, finally." }],
      blocks: [{ t: "p", spans: [{ s: "Fixed " }, { s: "auth.ts", k: "code" }, { s: ", " }, { s: "finally", k: "bold" }, { s: "." }] }],
      face: "done",
    }) + "\n",
  );
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  let clip = "";
  cx.write_to_clipboard = (t: string) => {
    clip = t;
  };
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  const code = find(tree, (e) => e.kids?.[0] === "auth.ts")[0];
  assert.ok(
    code.calls.some(([k, a]: any) => k === "text_color" && a[0] === "#8fe3c0"),
    "inline code is tinted",
  );
  // no handlers inside list rows (gpui-kit refuses them there): clicks come from the list
  const list = find(tree, (e) => e.calls?.some(([k]: any) => k === "v_virtual_list"))[0];
  const call = (el: any, name: string) => el.calls.find(([k]: any) => k === name)[1][0];
  call(list, "on_item_secondary_click")("A", {}, cx);
  assert.equal(clip, raw, "right-click copies the markdown");
  clip = "";
  call(list, "on_item_click")("A", cx);
  call(find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "chat-click-surface"))[0], "on_click")(
    { click_count: 2 },
    cx,
  );
  assert.equal(m.focusId, "A");
  const byId = (t: any, id: string) => find(t, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === id))[0];
  call(byId(renderSettled(m, cx), "act-copy"), "on_click")({}, cx);
  assert.equal(clip, raw, "copy in the action bar");
  const rowEls = find(renderSettled(m, cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && String(a[0]).startsWith("row-")));
  const localElements = (el: any): any[] =>
    !el || typeof el !== "object" || el.kind === "entity" ? [] : [el, ...(el.kids ?? []).flatMap(localElements)];
  for (const r of rowEls)
    assert.equal(
      localElements(r).filter((e) => e.calls?.some(([k]: any) => /^on_/.test(k))).length,
      0,
      "no handlers inside rows outside retained child views",
    );
});

test("chars_per_second 0 shows new text at once", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.cfg.chars_per_second = 0;
  writeLog(home, [{ kind: "say", id: "A", text: "All at once.", face: "done" }]);
  await m.reload(cx, false);
  assert.equal(m.typingId, null);
  assert.ok(text(renderSettled(m, cx)).join("").includes("All at once."));
});

test("a permission question shows above the input with the blocked face; a click writes the answer; the box keeps a heartbeat", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, { agents: [{ address: "t7", status: "working" }] });
  const state = join(home, ".local/state/waifu");
  mkdirSync(join(state, "asks"), { recursive: true });
  writeFileSync(
    join(state, "asks/t7.json"),
    JSON.stringify({ id: "q1", ts: 1, spawn: "s1", tool: "Bash", summary: "npm test", canAlways: true }),
  );
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  const all = text(tree);
  assert.ok(all.includes("npm test") && all.some((s: string) => s.includes("needs your OK to run")));
  m.portrait.view.render();
  assert.equal(m.portrait.view.shown, "blocked", "blocked face while asking");
  const btn = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "ask-always"))[0];
  btn.calls.find(([k]: any) => k === "on_click")[1][0]({}, { ...cx, stop_propagation() {} });
  await settle();
  assert.deepEqual(JSON.parse(readFileSync(join(state, "answers/q1.json"), "utf8")), { answer: "always" });
  assert.ok(!text(renderSettled(m, cx)).includes("npm test"), "the question goes once answered");
  timers.find((t) => t.ms === 2000)!.fn(cx);
  await settle();
  assert.ok(Date.now() - Number(readFileSync(join(state, "alive/t7"), "utf8")) < 5000, "heartbeat written");
});

test("auto terminal: a prompt in the terminal opens it; answered, it folds back to its header", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, {
    props: { mode: "chat", terminal: "t7", character: "soleil", spawn: "s1", tab: "tb1", terminalLayout: "collapsed" },
    panes: [
      { pane: "p2", mod: "companion", tab: "tb1" },
      { pane: "p1", terminal: "t7", tab: "tb1" },
    ],
  });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const ran = () => (globalThis as any).__herdr.ran;
  (globalThis as any).__herdr.terminals = [
    { address: "t7", state: "live", status: "blocked", labels: { "companion.character": "soleil" } },
  ];
  m.followTerminal(cx);
  assert.deepEqual(ran().slice(-2), [
    ["layout.resize", { id: "p1", weight: 1 }],
    ["layout.resize", { id: "p2", weight: 1 }],
  ]);
  (globalThis as any).__herdr.terminals = [
    { address: "t7", state: "live", status: "working", labels: { "companion.character": "soleil" } },
  ];
  m.followTerminal(cx);
  assert.deepEqual(ran().slice(-2), [
    ["layout.resize", { id: "p1", px: 34 }],
    ["layout.resize", { id: "p2", weight: 1 }],
  ]);
});

test("effects: rainbow letters get their own colours and flow while playing; the clock stops after effect_seconds", async () => {
  const { fxLetter } = await loadMod("box.js");
  assert.notEqual(fxLetter("rainbow", 0, null, 16).color, fxLetter("rainbow", 1, null, 16).color, "a still rainbow still has colours");
  assert.notEqual(fxLetter("rainbow", 0, 0, 16).color, fxLetter("rainbow", 0, 500, 16).color, "and flows while playing");
  assert.notEqual(fxLetter("wave", 0, 300, 16).dy, fxLetter("wave", 3, 300, 16).dy, "letters of a wave sit at different heights");
  assert.deepEqual(fxLetter("shake", 2, null, 16), { dx: 0, dy: 0 }, "a still shake is still");

  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, { agents: [{ address: "t7", status: "idle" }] });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const dir = join(home, ".local/state/waifu/messages");
  mkdirSync(dir, { recursive: true });
  writeFileSync(
    join(dir, "t7.jsonl"),
    JSON.stringify({
      v: 2,
      kind: "say",
      id: "A",
      ts: 1,
      terminal: "t7",
      character: "soleil",
      agent: "claude",
      spawn: "s1",
      text: "Yay",
      parts: [{ t: "say", s: "Yay" }],
      blocks: [{ t: "p", spans: [{ s: "Yay", k: "fx", fx: "rainbow" }] }],
      face: "done",
    }) + "\n",
  );
  await m.reload(cx, false);
  assert.ok(m.fxStart.has("A") && m.fxTimer, "a message with effects starts the clock");
  m.stopTyping();
  const letters = find(renderSettled(m, cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && /^s-A-0-0-\d$/.test(String(a[0]))));
  assert.equal(letters.length, 3, "one element per letter");
  const colours = new Set(letters.map((l: any) => l.calls.find(([k]: any) => k === "text_color")[1][0]));
  assert.equal(colours.size, 3);
  m.fxStart.set("A", Date.now() - 60_000);
  timers.find((t) => t.ms === 60 && !t.cancelled)!.fn(cx);
  assert.equal(m.fxTimer, null, "the clock stops once nothing plays");
});

test("blink and talk overlays never fade out the underlying expression", async () => {
  setup("/tmp", { agents: [], terminals: [] });
  const { Portrait, PORTRAIT_INPUT } = await loadMod("box.js");
  let typing = false;
  const input = {
    terminal: "t7",
    character: "soleil",
    side: 192,
    fileStatus: "idle",
    typing: () => typing,
    linger: () => false,
    blinking: false,
    mouthOpen: false,
  };
  PORTRAIT_INPUT.set("test", input);
  const portrait = new Portrait();
  portrait.init({ key: "test" });
  const snapshot = () => {
    const tree = portrait.render();
    const slots = tree.kids.filter((el: any) => el.calls?.some(([k, args]: any) => k === "id" && /^slot-/.test(args[0])));
    const opaque = slots.filter((el: any) => el.calls.some(([k, args]: any) => k === "opacity" && args[0] === 1));
    assert.equal(opaque.length, 1, "one expression must remain opaque even when the overlay ends");
    return { path: opaque[0].kids[0].arg, overlay: tree.kids.find((el: any) => el.kind === "image")?.arg };
  };
  const idle = snapshot();
  assert.match(idle.path, /idle\.png$/);
  input.blinking = true;
  assert.deepEqual(snapshot(), { path: idle.path, overlay: "mods/companion/portraits/soleil/blink.png" });
  input.blinking = false;
  assert.deepEqual(snapshot(), idle);

  typing = true;
  for (const open of [true, false, true]) {
    input.mouthOpen = open;
    const frame = snapshot();
    assert.match(frame.path, /done\.png$/, "expression changes still update the cross-fade slots");
    assert.equal(frame.overlay, `mods/companion/portraits/soleil/${open ? "talk" : "idle"}.png`);
  }
  typing = false;
  assert.deepEqual(snapshot(), idle);
});

test("code attachments preserve literal commands, multiple fences, and incomplete blocks", async () => {
  const { codeAttachments, codeHtml } = await loadMod("box.js");
  const raw = 'Run:\n```sh\nbin/waifu install\n```\nThen:\n~~~~python\n  print("<wave>&</wave>")\n\n~~~\n~~~~\n```\nunfinished';
  assert.deepEqual(codeAttachments(raw), [
    { language: "sh", text: "bin/waifu install" },
    { language: "python", text: '  print("<wave>&</wave>")\n\n~~~' },
    { language: "code", text: "unfinished" },
  ]);
  assert.equal(codeHtml("<wave>&</wave>"), "<pre><code>&lt;wave&gt;&amp;&lt;/wave&gt;</code></pre>");
  assert.deepEqual(codeAttachments("Inline `npm test` only."), []);
});

test("existing swallowed commands are discoverable and copied exactly without sending to the agent", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-code-"));
  setup(home, { agents: [{ address: "t7", status: "idle" }] });
  const dir = join(home, ".local/state/waifu/messages");
  mkdirSync(dir, { recursive: true });
  const command = 'printf "%s\\n" "<wave>$HOME</wave>"\n  echo "done"';
  const raw = `Run:\n\n\`\`\`sh\nbin/waifu install\n\`\`\`\n\n\`\`\`sh\n${command}\n\`\`\``;
  writeFileSync(
    join(dir, "t7.jsonl"),
    JSON.stringify({
      v: 2,
      kind: "say",
      id: "old",
      ts: 1,
      spawn: "s1",
      raw,
      parts: [{ t: "stage", s: "he reveals the diff" }],
      blocks: [{ t: "stage", s: "he reveals the diff" }],
    }) + "\n",
  );
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  let clipboard = "";
  cx.write_to_clipboard = (value: string) => {
    clipboard = value;
  };
  m.init({}, cx);
  await settle();
  m.cfg.stage_directions = false;
  const click = (id: string) => {
    const el = find(renderSettled(m, cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === id))[0];
    assert.ok(el, id);
    el.calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  };
  const shown = text(renderSettled(m, cx)).join("\n");
  assert.ok(shown.includes("<pre><code>bin/waifu install</code></pre>"));
  assert.ok(shown.indexOf("Run:") < shown.indexOf("bin/waifu install"), "code remains after its introduction");
  click("copy-old-0");
  assert.equal(clipboard, "bin/waifu install");
  click("copy-old-1");
  assert.equal(clipboard, command, "no fences, style tags, or whitespace changes");
  m.typingId = "old";
  m.revealed = 0;
  assert.ok(text(renderSettled(m, cx)).join("").includes("bin/waifu install"), "code skips typing animation");
  assert.deepEqual((globalThis as any).__herdr.hc, [], "copy never executes or sends the command");
});

test("slash commands hand off to the terminal without waiting for chat hooks, until Back to chat", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-slash-"));
  setup(home, { props: { mode: "chat", terminal: "t7", character: "soleil", spawn: "s1", tab: "tb1", terminalLayout: "collapsed" } });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  cx.sleep = async () => {
    assert.equal(m.termOpen, true, "terminal opens before waiting for its PTY resize");
    assert.equal(state.hc.length, sentCount, "command is not sent until layout settles");
  };
  let sentCount = 0;
  for (const command of ["/usage", "/custom-command with arguments"]) {
    m.input.set_value(command);
    await m.send(cx);
    sentCount++;
    assert.deepEqual(state.hc.at(-1), ["send", "t7", command]);
    assert.deepEqual(m.pendingYous, [], "local commands must not leave a pending chat message");
    assert.equal(m.termOpen, true);
    assert.deepEqual(state.ran.at(-1), ["pane.focus", { terminal: "t7" }]);
    assert.ok(text(renderSettled(m, cx)).includes(`${command.split(" ")[0]} sent to the agent's terminal above.`));
    const before = state.ran.length;
    for (const status of ["blocked", "idle", "done"]) {
      state.terminals[0].status = status;
      m.followTerminal(cx);
    }
    assert.equal(state.ran.length, before, "status changes cannot hide a command's output");
    // Custom commands can still emit normal conversation events.
    writeLog(home, [
      { kind: "you", id: "slash-prompt", text: command, ts: Date.now() },
      { kind: "say", id: "slash-reply", text: "Command result", ts: Date.now() },
    ]);
    await m.reload(cx, false);
    assert.ok(m.items.some((it: any) => it.text === "Command result"));
    let focused = false;
    m.input.focus = () => {
      focused = true;
    };
    const button = find(renderSettled(m, cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "back-to-chat"))[0];
    button.calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
    assert.equal(m.slashCommand, null);
    assert.equal(m.termOpen, false);
    assert.equal(focused, true);
    assert.deepEqual(state.ran.at(-1), ["pane.focus", { pane: "p2" }]);
  }
  state.hcResult = { code: 9, stdout: "", stderr: "blocked" };
  m.input.set_value("/usage");
  await m.send(cx);
  assert.equal(m.slashCommand, null, "failed delivery must not claim a handoff");
  assert.equal(m.termOpen, false);
  assert.equal(m.input.value(), "/usage");
  assert.ok(m.sendError);
});

test("input submit sends using the task context, never the expired event context", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-submit-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  let task: Promise<unknown> | undefined;
  const eventCx = {
    ...cx,
    notify() {
      throw new Error("expired event context");
    },
    spawn(fn: (cx: any) => Promise<unknown>) {
      task = fn(cx);
    },
  };
  m.input.set_value("/usage");
  m.input.fire("submit", eventCx, {});
  assert.ok(task, "submit starts an async task");
  await task;
  assert.equal(m.sendError, null);
  assert.equal(m.slashCommand, "/usage");
  assert.equal(m.input.value(), "");
});

test("your previous messages support right-click copy and the selected-message Copy button", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-copy-you-"));
  setup(home);
  const original = "First line\n  keep indentation & <tags>";
  writeLog(home, [{ kind: "you", id: "mine", text: original }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  let copied = "";
  cx.write_to_clipboard = (value: string) => {
    copied = value;
  };
  m.init({}, cx);
  await settle();
  const list = find(renderSettled(m, cx), (e) => e.calls?.some(([k]: any) => k === "v_virtual_list"))[0];
  const handler = (el: any, name: string) => el.calls.find(([k]: any) => k === name)[1][0];
  handler(list, "on_item_secondary_click")("mine", {}, cx);
  assert.equal(copied, original);
  m.clickItem("mine", cx);
  assert.ok(text(renderSettled(m, cx)).includes("Your message:"));
  copied = "";
  const button = find(renderSettled(m, cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "act-copy"))[0];
  handler(button, "on_click")({}, cx);
  assert.equal(copied, original);
});

test("input history preserves drafts and recalled edits, and leaves normal multiline navigation alone", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-history-"));
  setup(home);
  writeLog(home, [
    { kind: "you", id: "one", text: "older", ts: 1 },
    { kind: "say", id: "reply", text: "not history", ts: 2 },
    { kind: "you", id: "two", text: "latest\nline", ts: 3 },
  ]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.fire("focus", cx);
  const key = (key: string, modifiers: any = {}) => {
    if (m.inputFocused && !modifiers.shift && (modifiers.alt || m.canRecallWithArrows())) m.browseHistory(key === "up" ? -1 : 1, cx);
  };
  m.input.set_value("my\ndraft");
  key("up");
  assert.equal(m.input.value(), "my\ndraft");
  key("up", { alt: true });
  assert.equal(m.input.value(), "latest\nline");
  key("up");
  assert.equal(m.input.value(), "older");
  key("up");
  assert.equal(m.input.value(), "older", "stops at oldest");
  m.input.set_value("edited older");
  key("down");
  assert.equal(m.input.value(), "edited older", "edits restore ordinary arrow movement");
  key("down", { alt: true });
  assert.equal(m.input.value(), "latest\nline");
  key("up");
  assert.equal(m.input.value(), "edited older", "keeps recalled edits");
  key("down");
  key("down");
  assert.equal(m.input.value(), "my\ndraft");
  m.input.set_value("");
  key("up");
  assert.equal(m.input.value(), "latest\nline");
  key("down");
  assert.equal(m.input.value(), "");
  key("up", { shift: true });
  assert.equal(m.input.value(), "");
  m.input.fire("blur", cx);
  key("up", { alt: true });
  assert.equal(m.input.value(), "", "other focused controls cannot recall history");
  m.input.set_value("/usage");
  await m.send(cx);
  assert.equal(m.historyEntries().at(-1), "/usage", "successful slash commands are recalled even without chat hooks");
  (globalThis as any).__herdr.hcResult = { code: 9, stdout: "", stderr: "blocked" };
  m.input.set_value("failed");
  await m.send(cx);
  assert.ok(!m.historyEntries().includes("failed"));
});

test("saved pasted prompts render explicit and blank lines, with clean copy/history text", async () => {
  const { parseItems, layoutRows, lineText } = await loadMod("box.js");
  const body = "First line\n\n- fun\n  - nested\n- usability";
  const raw = `\n\n<pasted_content id="3530">\n${body}\n</pasted_content id="3530">\n`;
  const items = parseItems(
    JSON.stringify({ v: 2, kind: "you", agent: "claude", id: "paste", raw, text: raw, parts: [{ t: "say", s: raw }] }),
  );
  assert.equal(items[0].raw, body);
  assert.equal(items[0].text, body);
  const [row] = layoutRows(items, G({ youWidth: 100 }));
  assert.deepEqual(row.lines.map(lineText), ["First line", "", "- fun", "- nested", "- usability"]);
  assert.equal(row.lines[3].indent, 2);
  assert.equal(row.height, 5 * 18 + 12 + 8);
  const [pending] = layoutRows([{ kind: "you", id: "pending", pending: true, parts: [{ t: "say", s: body }] }], G({ youWidth: 100 }));
  assert.deepEqual(pending.lines, row.lines, "pending and saved prompts use the same line layout");
});

test("companion senders have their own portrait/name, clean copy, and no personal history entry", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-relay-"));
  setup(home);
  writeLog(home, [{ kind: "you", id: "relay", text: '<hc from="t1h">Hello\nMina</hc>' }]);
  const path = join(home, ".local/state/waifu/messages/t7.jsonl");
  const item = JSON.parse(readFileSync(path, "utf8"));
  item.sender = { terminal: "t1h", character: "mina", spawn: "jade" };
  writeFileSync(path, JSON.stringify(item) + "\n");
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  let copied = "";
  cx.write_to_clipboard = (s: string) => {
    copied = s;
  };
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  assert.ok(text(tree).includes("Mina"));
  assert.ok(!text(tree).some((s) => s.includes("<hc")));
  assert.ok(find(tree, (e) => e.kind === "image" && String(e.arg).includes("/mina/idle.sm.png")).length);
  assert.deepEqual(m.historyEntries(), []);
  m.copy(m.items[0], cx);
  assert.equal(copied, "Hello\nMina");
});

test("image paste previews, submits real file references, and restores attachments on failure", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-images-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const id = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.png";
  const attachment = {
    path: `${home}/.config/waifu/attachments/companion/${id}`,
    preview: `attachments/companion/${id}`,
    width: 300,
    height: 100,
  };
  const state = (globalThis as any).__herdr;
  state.execResult = { code: 0, stdout: JSON.stringify(attachment), stderr: "" };
  m.input.set_value("Describe the shapes");
  m.input.fire("paste_other", cx);
  await settle();
  assert.equal(m.attachments.length, 1);
  assert.equal(m.input.value(), "Describe the shapes");
  assert.equal(state.hc.length, 0, "pasting never submits");
  assert.ok(find(renderSettled(m, cx), (e) => e.kind === "image" && e.arg === attachment.preview).length);
  state.hcResult = { code: 9, stdout: "", stderr: "blocked" };
  await m.send(cx);
  assert.equal(m.attachments.length, 1, "failed send restores image");
  assert.equal(m.input.value(), "Describe the shapes");
  state.hcResult = { code: 0, stdout: "", stderr: "" };
  await m.send(cx);
  const payload = state.hc.at(-1)[2];
  assert.ok(payload.includes(attachment.path));
  assert.equal(m.attachments.length, 0);
  assert.equal(m.pendingYous[0].attachments.length, 1);
  assert.ok(text(renderSettled(m, cx)).includes("Describe the shapes"));
  const { parseItems, layoutRows } = await loadMod("box.js");
  const [saved] = parseItems(
    JSON.stringify({
      v: 2,
      kind: "you",
      id: "image",
      agent: "claude",
      raw: `<pasted_content id="c9a0">\n${payload}\n</pasted_content id="c9a0">`,
      text: payload,
      parts: [{ t: "say", s: payload }],
    }),
  );
  assert.equal(saved.text, "Describe the shapes");
  assert.equal(saved.attachments[0].path, attachment.path);
  const [row] = layoutRows([saved], G({ youWidth: 100 }));
  assert.equal(row.height, 18 + 12 + 104 + 8);
  m.items = [saved];
  m.sentHistory = [];
  assert.deepEqual(m.historyEntries(), ["Describe the shapes"], "history does not silently resend old images");
  m.attachments = [attachment];
  m.input.set_value("/usage");
  const before = state.hc.length;
  await m.send(cx);
  assert.equal(state.hc.length, before, "slash commands cannot consume attachments");
  m.input.set_value("");
  await m.send(cx);
  assert.ok(state.hc.at(-1)[2].startsWith("What does this image show?"));
  state.execResult = { code: 0, stdout: '{"empty":true}', stderr: "" };
  await m.pasteImage(cx);
  assert.match(m.sendError, /No image/);
  assert.equal(m.attachments.length, 0);
  m.attachments = [attachment, attachment, attachment, attachment];
  const execs = state.execCalls.length;
  await m.pasteImage(cx);
  assert.equal(state.execCalls.length, execs, "enforces attachment limit before reading clipboard");
});

test("pane splits: zoomed measurements reflow rows within the pane and restore wide layout", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-resize-"));
  setup(home, { zoom: 1.2 });
  writeLog(home, [
    { kind: "you", id: "u", text: "A multiline prompt\nwith indentation", ts: 1 },
    {
      kind: "say",
      id: "a",
      text: "A longer response with enough words to wrap when the pane gets narrow. ".repeat(8),
      face: "done",
      ts: 2,
    },
  ]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const resize = (width: number) => {
    const root = renderSettled(m, cx);
    root.calls.find(([k]: any) => k === "on_size_change")[1][0]({ width: (width + 12) * 1.2, height: 720 }, cx);
    const tree = renderSettled(m, cx);
    const chat = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "chat"))[0];
    chat.calls.find(([k]: any) => k === "on_size_change")[1][0]({ width: width * 1.2, height: 600 }, cx);
    assert.ok(Math.abs(m.listW - width) < 0.01);
    assert.equal(m.listH, 500, "row heights and viewport use the same unzoomed units");
    const g = m.grid();
    assert.ok(g.columnW <= width, `column fits ${width}px pane`);
    assert.ok(g.boxW > 100 && g.smallSide <= m.pin.side);
    const row = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "row-a"))[0];
    assert.ok(
      row.calls.some(([k, a]: any) => k === "w" && Math.abs(a[0] - width) < 0.01),
      "virtual rows have an explicit bounded width",
    );
    return m.rows().find((r: any) => r.item.id === "a").height;
  };
  const wide = resize(1200);
  const narrow = resize(360);
  assert.ok(narrow > wide, "narrow rows grow vertically instead of clipping horizontally");
  assert.equal(resize(1200), wide, "widening restores the original geometry");
  const tree = renderSettled(m, cx);
  const probe = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "glyph-0"))[0];
  probe.calls.find(([k]: any) => k === "on_size_change")[1][0]({ width: 144, height: 24 }, cx);
  assert.ok(Object.values(m.probe).includes(120), "glyph measurements remove host zoom too");
});

test("question menu: selection, multiple answers, free text and explicit confirmation", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-choice-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.ask = {
    id: "questions",
    questions: [
      { question: "Color?", options: [{ label: "Blue" }, { label: "Green" }] },
      { question: "Features?", multiSelect: true, options: [{ label: "A" }, { label: "B" }] },
      { question: "Anything else?", options: [{ label: "Yes" }, { label: "No" }] },
    ],
  };
  const answers: any[] = [];
  m.answer = (answer: any) => answers.push(answer);
  m.confirmChoice(cx);
  assert.deepEqual(answers, [], "empty answers cannot submit");
  m.choose(0, cx);
  const menu = find(renderSettled(m, cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "question-options"))[0];
  const key = (name: string) => menu.calls.find(([k, a]: any) => k === "on_action" && a[0] === `companion.choice.${name}`)[1][1]({}, cx);
  key("down");
  key("enter");
  assert.equal(m.choice.answers["Color?"], "Green", "Enter confirms the highlighted option");
  m.choose(0, cx);
  m.choose(1, cx);
  m.choose(0, cx);
  m.choose(0, cx);
  assert.deepEqual(answers, [], "selection alone never sends");
  m.confirmChoice(cx);
  m.choiceText.set_value("My own answer");
  m.confirmChoice(cx);
  assert.deepEqual(answers, [{ answers: { "Color?": "Green", "Features?": "B, A", "Anything else?": "My own answer" } }]);
  m.ask = { id: "new", questions: [{ question: "New?", options: [{ label: "A" }, { label: "B" }] }] };
  assert.deepEqual(m.choiceState().answers, {}, "a new request cannot reuse old answers");
  assert.equal(m.choiceText.value(), "");
});

test("party HUD: real status, fresh spawn-matched asks, navigation and shared visibility", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-party-"));
  const terminal = (address: string, character: string, status: any = "idle", state = "live") => ({
    address,
    state,
    status,
    labels: { "companion.character": character, "companion.spawn": address },
  });
  setup(home, {
    terminals: [
      terminal("t7", "soleil"),
      terminal("t8", "mina", "blocked"),
      terminal("t9", "vera", null),
      terminal("t10", "roxie", "done"),
      terminal("t11", "mimi", "idle", "finished"),
      terminal("t12", "unknown"),
    ],
    agents: [],
  });
  const dir = join(home, ".local/state/waifu/asks");
  mkdirSync(dir, { recursive: true });
  const write = (addr: string, data: object) =>
    writeFileSync(
      join(dir, `${addr}.json`),
      JSON.stringify({ id: addr, ts: Date.now(), tool: "Bash", summary: "npm test", spawn: addr, ...data }),
    );
  write("t8", {});
  write("t7", { spawn: "old-spawn" });
  write("t10", { ts: Date.now() - 310000 });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  await m.refreshParty(cx);
  assert.deepEqual(
    m.partyMembers().map((p: any) => [p.terminal, p.state, p.reason]),
    [
      ["t7", "idle", null],
      ["t8", "blocked", "Bash: npm test"],
      ["t9", null, null],
      ["t10", "done", null],
    ],
  );
  const renderCx = {
    ...cx,
    focus_handle() {
      throw new Error("Focus handles cannot be created during render");
    },
  };
  let hud = m.partyHud(renderCx);
  assert.ok(text(hud).includes("Unknown"));
  const byId = (id: string) => find(hud, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === id))[0];
  byId("party-t8").calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  assert.deepEqual((globalThis as any).__herdr.ran.at(-1), ["agent.focus", { terminal: "t8" }]);
  byId("party-toggle").calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  hud = m.partyHud(cx);
  assert.ok(text(hud).some((s: string) => s.includes("Party · 4 · 0 working · 1 need you")));
  assert.equal(find(hud, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "party-t8")).length, 0);
  assert.equal((globalThis as any).__herdr.shared["companion.party.hidden"], true);
});

test("activity summary reserves row space and selected reply exposes copyable tool results", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-activity-ui-"));
  setup(home);
  writeLog(home, [{ kind: "say", id: "reply", text: "Finished." }]);
  const path = join(home, ".local/state/waifu/messages/t7.jsonl");
  const item = JSON.parse(readFileSync(path, "utf8"));
  item.activity = [{ id: "tool", tool: "Bash", summary: "npm test", outcome: "failed", result: "Exit code 1\nFailed assertion" }];
  writeFileSync(path, JSON.stringify(item) + "\n");
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  let copied = "";
  cx.write_to_clipboard = (s: string) => {
    copied = s;
  };
  m.init({}, cx);
  await settle();
  assert.match(m.activitySummary(m.items[0]), /Bash ×1 · 1 failed/);
  const withActivity = m.rows().find((r: any) => r.item.id === "reply").height;
  const saved = m.items[0].activity;
  delete m.items[0].activity;
  m.rowCache = null;
  const withoutActivity = m.rows().find((r: any) => r.item.id === "reply").height;
  assert.equal(withActivity - withoutActivity, m.grid().smallLineH + 8);
  m.items[0].activity = saved;
  m.rowCache = null;
  m.focusId = "reply";
  const tree = renderSettled(m, cx);
  assert.ok(text(tree).includes("Bash · Failed · npm test"));
  const tool = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "activity-0"))[0];
  tool.calls.find(([k]: any) => k === "on_mouse_down")[1][1]({}, cx);
  assert.match(copied, /Failed assertion/);
});

test("cross-session broadcasts show the resolved sender portrait and never enter personal history", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-cross-ui-"));
  setup(home);
  writeLog(home, [
    {
      kind: "you",
      id: "broadcast",
      text: '<cross-session-message from="uds:/tmp/cc-socks/90556.sock" from-name="session" from-mode="prompting">\nHello everyone.\n</cross-session-message>',
    },
  ]);
  const path = join(home, ".local/state/waifu/messages/t7.jsonl");
  const item = JSON.parse(readFileSync(path, "utf8"));
  item.sender = { terminal: "t16", character: "the-archivist", spawn: "archive", source: "uds:/tmp/cc-socks/90556.sock" };
  writeFileSync(path, JSON.stringify(item) + "\n");
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  assert.ok(text(tree).includes("The Archivist"));
  assert.ok(!text(tree).some((s) => s.includes("cross-session-message") || s.includes("cc-socks")));
  assert.ok(find(tree, (e) => e.kind === "image" && String(e.arg).includes("/the-archivist/idle.sm.png")).length);
  assert.deepEqual(m.historyEntries(), []);
});

test("working hearts use the nameplate color and stop for blocked or idle states", async () => {
  setup("/tmp", { agents: [], terminals: [] });
  const { Portrait, PORTRAIT_INPUT } = await loadMod("box.js");
  const input = {
    terminal: "t7",
    character: "rosalie",
    side: 192,
    fileStatus: "working",
    typing: () => false,
    linger: () => false,
    effects: true,
    asking: () => false,
  };
  PORTRAIT_INPUT.set("hearts", input);
  const p = new Portrait();
  p.init({ key: "hearts" });
  let tree = p.render();
  assert.equal(text(tree).filter((s: string) => s === "♥").length, 3);
  assert.equal(find(tree, (e) => e.calls?.some(([k, a]: any) => k === "text_color" && a[0] === "#EF9CCF")).length, 3);
  assert.equal(find(tree, (e) => e.calls?.some(([k]: any) => k === "loop")).length, 3);
  input.effects = false;
  tree = p.render();
  assert.equal(find(tree, (e) => e.calls?.some(([k]: any) => k === "loop")).length, 0);
  input.asking = () => true;
  assert.equal(text(p.render()).includes("♥"), false);
  input.asking = () => false;
  input.fileStatus = "idle";
  assert.equal(text(p.render()).includes("♥"), false);
});

test("party subagent counts are spawn-matched, expire, and expose names on hover", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-children-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.shared["companion.children"] = {
    ts: Date.now(),
    rows: [
      {
        terminal: "t7",
        spawn: "s1",
        available: true,
        children: [
          { id: "a", name: "Vera", state: "running" },
          { id: "b", name: "Vesper", state: "done" },
        ],
      },
    ],
  };
  let hud = m.partyHud(cx);
  assert.ok(text(hud).includes("1 running · 1 done"));
  assert.ok(find(hud, (e) => e.calls?.some(([k, a]: any) => k === "tooltip" && a[0].includes("Vera: running; Vesper: done"))).length);
  state.shared["companion.children"].rows[0].spawn = "old";
  assert.ok(!text(m.partyHud(cx)).includes("1 running · 1 done"));
  state.shared["companion.children"].rows[0].spawn = "s1";
  state.shared["companion.children"].ts -= 46000;
  assert.ok(!text(m.partyHud(cx)).includes("1 running · 1 done"));
});

test("a recent older prompt cannot erase the pending message before its hook arrives", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-pending-"));
  setup(home);
  const ts = Date.now();
  writeLog(home, [{ kind: "you", id: "old", text: "again", ts }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.set_value("again");
  await m.send(cx);
  await m.reload(cx, false);
  assert.equal(m.pendingYous.at(-1)?.text, "again", "even an identical old prompt must not acknowledge the new send");
  writeLog(home, [
    { kind: "you", id: "old", text: "again", ts },
    { kind: "you", id: "other", text: "different", ts: Date.now() },
  ]);
  await m.reload(cx, false);
  assert.equal(m.pendingYous.at(-1)?.text, "again", "unrelated terminal input must not acknowledge the new send");
  writeLog(home, [{ kind: "you", id: "new", text: "again", ts: Date.now() }]);
  await m.reload(cx, false);
  assert.deepEqual(m.pendingYous, []);
});

test("two messages sent during one turn both stay visible until each is logged", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-pending2-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.set_value("ask Boggi");
  await m.send(cx);
  m.input.set_value("and report back");
  await m.send(cx);
  const shown = text(renderSettled(m, cx)).join("");
  assert.ok(shown.includes("ask Boggi") && shown.includes("and report back"), "both pending lines shown");
  assert.equal(m.pendingYous.length, 2);
  writeLog(home, [{ kind: "you", id: "q1", text: "ask Boggi", ts: Date.now() }]);
  await m.reload(cx, false);
  assert.deepEqual(
    m.pendingYous.map((p: any) => p.text),
    ["and report back"],
    "the logged one is acknowledged, the other waits",
  );
  writeLog(home, [
    { kind: "you", id: "q1", text: "ask Boggi", ts: Date.now() },
    { kind: "you", id: "q2", text: "and report back", ts: Date.now() },
  ]);
  await m.reload(cx, false);
  assert.deepEqual(m.pendingYous, []);
});

test("the same text sent twice stays pending once per logged line, across reloads", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-pending3-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.set_value("ok");
  await m.send(cx);
  m.input.set_value("ok");
  await m.send(cx);
  const ts = Date.now();
  writeLog(home, [{ kind: "you", id: "q1", text: "ok", ts }]);
  await m.reload(cx, false);
  assert.equal(m.pendingYous.length, 1, "one logged line answers one send");
  await m.reload(cx, false);
  assert.equal(m.pendingYous.length, 1, "and does not answer the other on a later reload");
  writeLog(home, [
    { kind: "you", id: "q1", text: "ok", ts },
    { kind: "you", id: "q2", text: "ok", ts: ts + 1 },
  ]);
  await m.reload(cx, false);
  assert.deepEqual(m.pendingYous, []);
});

test("terminal handoff follows agent blocked status even when terminal status lags", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-blocked-"));
  setup(home, {
    agents: [{ address: "t7", status: "blocked" }],
    props: { mode: "chat", terminal: "t7", character: "soleil", spawn: "s1", tab: "tb1", terminalLayout: "collapsed" },
  });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.followTerminal(cx);
  assert.equal(m.termOpen, true, "blocked agent opens its folded terminal");
  assert.ok(text(renderSettled(m, cx)).some((s) => s.includes("needs you in the terminal")));
  (globalThis as any).__herdr.agents[0].status = "working";
  m.followTerminal(cx);
  assert.equal(m.termOpen, false, "terminal refolds after the agent resumes");
});

test("a delayed send never overwrites edits made while the request is in flight", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-send-draft-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  for (const outcome of ["refused", "throws", "success"]) {
    let resolve!: (value: unknown) => void;
    let reject!: (reason: Error) => void;
    (globalThis as any).__herdr.hcResult = new Promise((yes, no) => {
      resolve = yes;
      reject = no;
    });
    m.input.set_value("original prompt");
    const sending = m.send(cx);
    m.input.set_value(`new draft ${outcome}`);
    if (outcome === "throws") reject(new Error("transport failed"));
    else resolve({ code: outcome === "refused" ? 9 : 0, stdout: "", stderr: "" });
    await sending;
    assert.equal(m.input.value(), `new draft ${outcome}`);
    assert.equal(m.sending, false);
  }
});

test("party groups matching worktrees together and retains legacy folder groups", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-worktrees-"));
  const terminal = (address: string, character: string, cwd: string, worktree?: string) => ({
    address,
    cwd,
    state: "live",
    labels: {
      "companion.character": character,
      ...(worktree ? { "companion.worktree": worktree, "companion.branch": "companion/soleil-a" } : {}),
    },
  });
  setup(home, {
    terminals: [
      terminal("t1", "soleil", "/repo/src", "/repo"),
      terminal("t2", "mina", "/other"),
      terminal("t3", "vera", "/repo/tests", "/repo"),
    ],
    agents: [],
  });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const hud = m.partyHud(cx);
  const groups = find(hud, (e) => e.calls?.some(([k, a]: any) => k === "id" && String(a[0]).startsWith("party-worktree-")));
  assert.equal(groups.length, 2);
  assert.ok(text(groups[0]).includes("Soleil · here") || text(groups[0]).includes("Soleil"));
  assert.ok(text(groups[0]).includes("Vera"));
  assert.ok(!text(groups[0]).includes("Mina"));
  assert.ok(text(groups[0]).some((s: string) => s.includes("repo · companion/soleil-a")));
});

test("crowded party wraps within worktree groups and bounds vertical scrolling in split panes", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-overflow-"));
  setup(home, {
    terminals: Array.from({ length: 18 }, (_, i) => ({
      address: `t${i}`,
      cwd: "/repo",
      state: "live",
      labels: { "companion.character": "soleil" },
    })),
    agents: [],
  });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  for (const width of [280, 520, 1200]) {
    m.listW = width;
    m.paneH = 400;
    const hud = m.partyHud(cx);
    const viewport = find(hud, (e) => call(e, "id") === "party-members")[0];
    assert.equal(call(viewport, "h"), 36);
    assert.ok(viewport.calls.some(([k]: any) => k === "on_scroll_wheel"));
    assert.ok(find(hud, (e) => e.calls?.some(([k]: any) => k === "flex_wrap")).length);
    const group = find(hud, (e) => call(e, "id") === "party-worktree-/repo")[0];
    assert.ok(call(group, "w") < width);
    assert.equal(find(hud, (e) => /^party-t\d+$/.test(call(e, "id") || "")).length, 18);
  }
});

test("worktree plus launches through the helper, prevents duplicate requests and displays errors", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-add-"));
  setup(home, {
    terminals: [{ address: "t7", cwd: "/repo", state: "live", labels: { "companion.character": "soleil", "companion.agent": "claude" } }],
    agents: [],
  });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.execResult = { code: 0, stdout: JSON.stringify({ terminal: "t8", warnings: [] }), stderr: "" };
  const hud = m.partyHud(cx);
  const button = find(hud, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "party-add-/repo"))[0];
  assert.ok(button);
  const click = button.calls.find(([k]: any) => k === "on_click")[1][0];
  click({}, cx);
  click({}, cx);
  await settle();
  const launches = state.execCalls.filter(([cmd]: any) => cmd.endsWith("/companion-add"));
  assert.equal(launches.length, 1);
  assert.deepEqual(launches[0][1], ["t7"]);
  assert.equal(state.shared["companion.add:/repo"].busy, false);
  state.execResult = { code: 1, stdout: "", stderr: "Agent is unavailable" };
  await m.addCompanion("/repo", "t7", cx);
  assert.ok(text(m.partyHud(cx)).includes("Agent is unavailable"));
  assert.equal(state.shared["companion.add:/repo"].busy, false);
});

test("first send shows a temporary reply with working hearts, reflects blocking, and yields to real dialogue", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-thinking-"));
  setup(home);
  const state = (globalThis as any).__herdr;
  state.agents[0].status = "idle";
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.set_value("Hello");
  await m.send(cx);
  assert.equal(m.replyIndicator().text, "Thinking…");
  assert.equal(m.rows().at(-1).big, true);
  assert.equal(m.rows().at(-1).nameplate, true);
  assert.equal(m.rows().at(-1).item.id, "reply-indicator");
  m.portrait.view.render();
  assert.equal(m.portrait.view.shown, "working");
  assert.equal(
    find(m.portrait.view.render(), (e) => e.calls?.some(([k, a]: any) => k === "id" && String(a[0]).startsWith("working-heart-"))).length,
    3,
  );
  m.ask = { id: "permission" };
  assert.equal(m.replyIndicator().state, "blocked");
  m.portrait.view.render();
  assert.equal(m.portrait.view.shown, "blocked");
  m.ask = null;
  state.agents[0].status = "working";
  writeLog(home, [{ kind: "you", id: "prompt", text: "Hello", ts: Date.now() }]);
  await m.reload(cx, false);
  assert.deepEqual(m.pendingYous, []);
  assert.equal(m.replyIndicator().state, "working");
  writeLog(home, [
    { kind: "you", id: "prompt", text: "Hello", ts: Date.now() },
    { kind: "say", id: "reply", text: "Hi there!", ts: Date.now() },
  ]);
  await m.reload(cx, false);
  assert.equal(m.replyIndicator(), null);
  assert.ok(!m.rows().some((r: any) => r.item.id === "reply-indicator"));
  assert.equal(m.waitingReply, null);
});

test("temporary reply stops for errors and completion, and never appears for rejected sends or slash commands", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-thinking-end-"));
  setup(home);
  const state = (globalThis as any).__herdr;
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  state.hcResult = { code: 1, stderr: "failed", stdout: "" };
  m.input.set_value("Hi");
  await m.send(cx);
  assert.equal(m.replyIndicator(), null);
  state.hcResult = { code: 0, stderr: "", stdout: "" };
  await m.send(cx);
  assert.equal(m.replyIndicator().state, "working");
  state.agents[0].status = "error";
  assert.equal(m.replyIndicator().state, "error");
  state.agents[0].status = "done";
  assert.equal(m.replyIndicator().state, "idle");
  state.terminals[0].state = "finished";
  assert.equal(m.replyIndicator().state, "error");
  state.terminals[0].state = "live";
  m.input.set_value("/usage");
  await m.send(cx);
  assert.equal(m.replyIndicator(), null);
});

test("project and worktree collapse retain live summaries and independent state", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-projects-"));
  const terminal = (address: string, project: string, worktree: string, status: string) => ({
    address,
    state: "live",
    status,
    labels: { "companion.character": "soleil", "companion.agent": "claude", "companion.project": project, "companion.worktree": worktree },
  });
  setup(home, {
    terminals: [
      terminal("t7", "/one/project", "/one/main", "working"),
      terminal("t8", "/one/project", "/tmp/feature", "blocked"),
      terminal("t9", "/two/project", "/two/main", "working"),
    ],
    agents: [],
  });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const byId = (id: string) => find(m.partyHud(cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === id))[0];
  const toggle = (key: string, keyboard = false) => {
    const button = byId(`party-toggle-${key}`);
    button.calls.find(([k]: any) => k === (keyboard ? "on_key_down" : "on_click"))[1][0](keyboard ? { key: "enter" } : {}, cx);
  };
  assert.ok(byId("party-project-/one/project"));
  assert.ok(byId("party-project-/two/project"));
  toggle("worktree:/one/main");
  assert.ok(!byId("party-t7"));
  assert.ok(byId("party-add-/one/main"));
  assert.ok(text(byId("party-worktree-/one/main")).includes("1 working"));
  toggle("project:/one/project", true);
  assert.ok(!byId("party-worktree-/tmp/feature"));
  assert.ok(byId("party-t9"));
  assert.ok(text(byId("party-project-/one/project")).includes("1 working · 1 need you"));
  (globalThis as any).__herdr.terminals[0].status = "done";
  assert.ok(text(byId("party-project-/one/project")).includes("0 working · 1 need you"));
  toggle("project:/one/project");
  assert.ok(!byId("party-t7"), "worktree stays collapsed after reopening project");
  assert.ok(byId("party-t8"));
  toggle("worktree:/one/main");
  assert.ok(byId("party-t7"));
});

test("idle reload preserves parsed dialogue and measured row layout", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-idle-cache-"));
  setup(home);
  writeLog(home, [{ kind: "say", id: "stable", text: "A long reply. ".repeat(1000), ts: Date.now() }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const rows = m.rows();
  const items = m.items;
  await m.reload(cx, false);
  assert.equal(m.items, items);
  assert.equal(m.rows(), rows, "unchanged heartbeat must not remeasure the whole transcript");
  writeLog(home, [{ kind: "say", id: "stable", text: "Edited in place", ts: Date.now() }]);
  await m.reload(cx, false);
  assert.notEqual(m.rows(), rows);
});

test("Zelda meters show fractional health and draining mana; missing and reset data stay unknown", async () => {
  const { resourceMeters, resourceState } = await loadMod("vitals.js");
  const now = Date.now();
  const record = {
    ts: now,
    health: { remaining: 35, windowMinutes: 300, resetsAt: now + 10000 },
    mana: { remaining: 25, capacity: 200000 },
  };
  const meters = resourceMeters(record, false, "test", now);
  const tips = (tree: any) =>
    find(tree, (e) => e.calls?.some(([k]: any) => k === "tooltip"))
      .flatMap((e: any) => e.calls.filter(([k]: any) => k === "tooltip").map(([, a]: any) => a[0]))
      .join(" ");
  assert.ok(!text(meters).includes("35%"));
  assert.match(tips(meters), /35%/);
  assert.match(tips(meters), /25%/);
  const images = find(meters, (e) => e.kind === "image");
  assert.equal(images.length, 10);
  assert.equal(images[3].arg, "mods/companion/icons/heart-2.png");
  assert.equal(images[4].arg, "mods/companion/icons/heart-0.png");
  const fill = find(meters, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "test-mana-fill"))[0];
  assert.equal(fill.calls.find(([k]: any) => k === "w")[1][0], 50.75);
  assert.equal(resourceState(record, now + 10001).health, null);
  assert.equal(resourceState({ ...record, ts: now - 1800001 }, now).health, 35);
  const oldReading = tips(resourceMeters({ ...record, ts: now - 1800001 }, false, "stale", now));
  assert.ok(
    oldReading.includes("35%") && oldReading.includes("Last known reading"),
    "old readings use an explicit label, not a minus-like prefix",
  );
  assert.match(tips(resourceMeters(null)), /unavailable/);
  assert.ok(find(resourceMeters(null), (e) => e.kind === "image").every((i: any) => i.arg === "mods/companion/icons/heart-unknown.png"));
});

test("active meters remain visible with collapsed party and reject another spawn’s usage", async () => {
  const home = mkdtempSync(join(tmpdir(), "active-vitals-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.shared["companion.party.hidden"] = true;
  const vitals = { ts: Date.now(), health: { remaining: 62, windowMinutes: 300 }, mana: { remaining: 44 } };
  state.shared["companion.children"] = { ts: Date.now(), rows: [{ terminal: "t7", spawn: "s1", vitals }] };
  const tips = () =>
    find(renderSettled(m, cx), (e) => e.calls?.some(([k]: any) => k === "tooltip"))
      .flatMap((e: any) => e.calls.filter(([k]: any) => k === "tooltip").map(([, a]: any) => a[0]))
      .join(" ");
  assert.match(tips(), /62%/);
  assert.match(tips(), /44%/);
  state.shared["companion.children"].rows[0].spawn = "old";
  assert.ok(!tips().includes("62%"));
});

test("transcript reflow runs outside render and uses the latest pane geometry", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-deferred-layout-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle, timers } = fakeCx();
  m.init({}, cx);
  await settle();
  m.items = [{ kind: "say", id: "long", parts: [{ t: "say", s: "Long transcript. ".repeat(5000) }] }];
  m.rowCache = null;
  m.listW = 1200;
  assert.deepEqual(m.rows(cx), [], "render schedules wrapping instead of doing it in the frame budget");
  m.listW = 360;
  assert.deepEqual(m.rows(cx), []);
  assert.equal(timers.filter((t) => t.ms === 1 && !t.cancelled).length, 1, "coalesces layout changes");
  cx.flushLayout();
  const rows = m.rows(cx);
  assert.ok(rows.length > 0);
  assert.ok(m.rowCache.g.columnW <= 360, "deferred work uses the latest width");
  assert.equal(m.rows(cx), rows, "stable frames reuse the completed layout");
});

test("retired shared instructions editor is absent from the legacy UI", async () => {
  const home = mkdtempSync(join(tmpdir(), "retired-instructions-ui-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  assert.ok(!text(m.partyHud(cx)).includes("Shared instructions"));
  assert.equal(m.openInstructions, undefined);
});

test("quest log collapses by companion and shows reported progress", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-quests-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx } = fakeCx();
  const tasks = [
    { id: "1", text: "Write tests", status: "in_progress" },
    { id: "2", text: "Read code", status: "completed" },
  ];
  let view = m.questLog(tasks, { plate: "#FFD06A" });
  assert.ok(text(view).join(" ").includes("1/2 complete · 1 working"));
  assert.ok(!text(view).join(" ").includes("Write tests"));
  const toggle = find(view, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "quest-toggle"))[0];
  toggle.calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  assert.ok(
    text(m.questLog(tasks, { plate: "#fff" }))
      .join(" ")
      .includes("◆ Write tests"),
  );
  (globalThis as any).__herdr.props.spawn = "other";
  assert.ok(
    !text(m.questLog(tasks, { plate: "#fff" }))
      .join(" ")
      .includes("Write tests"),
  );
  assert.equal(text(m.questLog(null, { plate: "#fff" })).length, 0);
});

test("reply file references render retained controls and dispatch exact arguments to the helper", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-examine-"));
  setup(home);
  writeLog(home, [{ kind: "say", id: "a", text: "Look at src/main.ts:12 and README.md." }]);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  assert.equal(m.fileViews.size, 1);
  const view = m.fileViews.get("a").view.view;
  let rendered = view.render();
  assert.ok(text(rendered).join(" ").includes("src/main.ts:12"));
  (globalThis as any).__herdr.execResult = { code: 0, stdout: JSON.stringify({ notice: "Opened in VS Code" }), stderr: "" };
  const button = find(rendered, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "file-open-0"))[0];
  button.calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  await settle();
  assert.equal(view.notice, "Opened in VS Code");
  const state = (globalThis as any).__herdr;
  assert.deepEqual(state.execCalls.at(-1), [home + "/.config/waifu/helpers/companion-examine", ["t7", "s1", "src/main.ts:12", "open"]]);
  state.execResult = { code: 1, stderr: "File not found", stdout: "" };
  view.open({ label: "gone.ts" }, "open", cx);
  await settle();
  assert.equal(view.notice, "File not found");
  const rows = m.rows();
  assert.ok(rows.some((r: any) => r.lines?.some((l: any) => l.files === "a")));
  writeLog(home, []);
  await m.reload(cx);
  assert.equal(m.fileViews.size, 0);
  m.destroy?.();
});

test("worktree rename saves only a display label and retains the editor on failure", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-worktree-ui-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.editWorktree({ terminal: "t7", worktree: "/project/linked", name: "Old" }, "rename", cx);
  m.worktreeText.set_value("New name");
  const state = (globalThis as any).__herdr;
  state.execResult = { code: 1, stderr: "Failed", stdout: "" };
  await m.saveWorktreeName(cx);
  assert.equal(m.worktreeText.value(), "New name");
  assert.equal(m.worktreeEditor.error, "Failed");
  state.execResult = { code: 0, stderr: "", stdout: JSON.stringify({ path: "/project/linked", name: "New name" }) };
  await m.saveWorktreeName(cx);
  assert.equal(m.worktreeEditor, null);
  assert.deepEqual(state.execCalls.at(-1)[1], ["rename", "t7", "s1", "New name"]);
});

test("nuke confirms with a button, needs no typed phrase, and rejects changed review data", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-delete-ui-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  const plan = {
    path: "/project/linked",
    branch: "companion/linked",
    changes: 2,
    terminals: [{ terminal: "t7", name: "soleil" }],
    phrase: "DELETE linked",
    token: "review",
  };
  state.execResult = { code: 0, stdout: JSON.stringify(plan), stderr: "" };
  m.editWorktree({ terminal: "t7", worktree: plan.path, name: "Friendly" }, "delete", cx);
  await settle();
  assert.ok(text(m.worktreePanel()).join(" ").includes("untracked and ignored files"));
  const before = state.execCalls.length;
  assert.equal(m.worktreeText.value(), "");
  assert.ok(text(m.worktreePanel()).includes("Are you sure? This cannot be undone."));
  assert.ok(!text(m.worktreePanel()).join(" ").includes(plan.phrase));
  m.worktreeText.fire("submit", cx);
  await settle();
  assert.equal(state.execCalls.length, before);
  state.execResult = { code: 1, stderr: "The worktree changed", stdout: "" };
  const button = find(m.worktreePanel(), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "worktree-delete-confirm"))[0];
  assert.ok(text(button).includes("Yes, delete"));
  button.calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  await settle();
  assert.deepEqual(state.execCalls.at(-1)[1], ["delete", "t7", "s1", "review", "DELETE linked"]);
  assert.equal(m.worktreeEditor.preview, null);
  assert.match(m.worktreeEditor.error, /changed/);
});

test("project plus works while collapsed, blocks duplicate clicks and reports failures", async () => {
  const home = mkdtempSync(join(tmpdir(), "project-plus-"));
  setup(home, {
    terminals: [
      {
        address: "t7",
        cwd: "/repo",
        state: "live",
        labels: { "companion.character": "soleil", "companion.agent": "codex", "companion.spawn": "s1" },
      },
    ],
    agents: [],
  });
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.shared["companion.collapsed:project:/repo"] = true;
  state.execResult = { code: 0, stderr: "", stdout: JSON.stringify({ terminal: "t8", worktree: "/new/mina-12345678", warnings: [] }) };
  const button = find(m.partyHud(cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "project-add-/repo"))[0];
  assert.ok(button);
  const click = button.calls.find(([k]: any) => k === "on_click")[1][0];
  click({}, cx);
  click({}, cx);
  await settle();
  const launches = state.execCalls.filter(([cmd]: any) => cmd.endsWith("/companion-project-add"));
  assert.equal(launches.length, 1);
  assert.deepEqual(launches[0][1], ["t7", "s1"]);
  assert.equal(state.shared["companion.collapsed:project:/repo"], false);
  state.execResult = { code: 1, stderr: "No Git project", stdout: "" };
  await m.addProjectWorktree("/repo", { terminal: "t7", spawn: "s1" }, cx);
  assert.ok(text(m.partyHud(cx)).includes("No Git project"));
  assert.equal(state.shared["companion.project-add:/repo"].busy, false);
});

test("dismiss card button stops bubbling, blocks duplicate requests and exposes errors", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-dismiss-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.execResult = { code: 0, stdout: JSON.stringify({ terminal: "t7", warnings: [] }), stderr: "" };
  let stopped = 0;
  cx.stop_propagation = () => stopped++;
  const button = find(m.partyHud(cx), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "party-dismiss-t7"))[0];
  const click = button.calls.find(([k]: any) => k === "on_click")[1][0];
  click({}, cx);
  click({}, cx);
  await settle();
  const calls = state.execCalls.filter(([cmd]: any) => cmd.endsWith("/companion-dismiss"));
  assert.equal(stopped, 2);
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0][1], ["t7", "s1"]);
  assert.equal(state.ran.length, 0, "dismiss must not focus the companion card");
  state.execResult = { code: 1, stdout: "", stderr: "Stop failed" };
  await m.dismissCompanion(m.partyMembers()[0], cx);
  assert.ok(text(m.partyHud(cx)).join(" ").includes("Stop failed"));
  assert.equal(state.shared["companion.dismiss:t7:s1"].busy, false);
});

test("the Hub polls one observer process for the quest board, workspaces and children", async () => {
  const home = mkdtempSync(join(tmpdir(), "observe-"));
  setup(home, { props: { hub: true, mode: "battlefield", tab: "tbhub" } });
  const state = (globalThis as any).__herdr;
  const q = { id: "q1", title: "Repair search", summary: "s", details: "d", project: "/p", author: "mina", state: "open", revision: 1 };
  state.execResult = {
    code: 0,
    stdout: JSON.stringify({
      quests: { quests: [q], preferences: {} },
      workspaces: [{ terminal: "t7", spawn: "s1", project: "/p", worktree: "/p/w", branch: "main", name: "" }],
      children: [],
      errors: {},
    }),
    stderr: "",
  };
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const helpers = state.execCalls.map(([cmd]: any) => cmd.split("/").pop());
  assert.deepEqual(
    helpers.filter((h: string) => /^companion-(observe|quest|workspaces|subagents)$/.test(h)),
    ["companion-observe"],
    "one process, once",
  );
  assert.equal(state.shared["companion.quest-board"].quests[0].id, "q1");
  assert.equal(state.shared["companion.workspaces"][0].worktree, "/p/w");
  m.close();
});

test("quest board is above Party, shows empty state, and opens cards in an independent dialog", async () => {
  const home = mkdtempSync(join(tmpdir(), "board-grid-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr,
    call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  let tree = renderSettled(m, cx);
  assert.ok(text(tree).includes("No open quests"));
  assert.deepEqual(
    find(tree, (e) => ["quest-board", "party-hud"].includes(call(e, "id"))).map((e) => call(e, "id")),
    ["quest-board", "party-hud"],
  );
  const q = {
    id: "q1",
    title: "Repair search",
    summary: "Page two repeats page one",
    details: "Full reproduction",
    project: "/repo",
    author: "mina",
    state: "completed",
    revision: 1,
  };
  state.shared["companion.quest-board"] = { quests: [q], preferences: {} };
  tree = renderSettled(m, cx);
  assert.ok(text(tree).includes("No open quests"));
  assert.ok(text(tree).includes("Completed · 1"));
  assert.equal(find(tree, (e) => call(e, "id") === "quest-item-q1").length, 1);
  state.shared["companion.quest-board"].preferences.completed = false;
  tree = renderSettled(m, cx);
  assert.ok(text(tree).includes(q.summary));
  assert.ok(!text(tree).includes(q.details));
  call(find(tree, (e) => call(e, "id") === "quest-item-q1")[0], "on_click")({}, cx);
  assert.deepEqual(state.overlays[0], { mod: "companion", kind: "dialog", width: 760, height: 650, props: { questId: "q1" } });
  state.props = { questId: "q1", overlay: "overlay1" };
  const detail = new Mod();
  detail.init({}, cx);
  await settle();
  tree = detail.render(cx);
  assert.ok(text(tree).includes(q.details));
  assert.ok(!text(tree).includes("Party ▾"));
  call(find(tree, (e) => call(e, "id") === "quest-button-close")[0], "on_click")({}, cx);
  assert.deepEqual(state.closedOverlays, ["overlay1"]);
  await detail.close(cx);
});

test("quest dialog has full details and actions, fences duplicate accepts, and reports errors", async () => {
  const home = mkdtempSync(join(tmpdir(), "board-detail-"));
  setup(home, { props: { questId: "q1", overlay: "overlay1" } });
  const state = (globalThis as any).__herdr;
  const q = {
    id: "q1",
    revision: 7,
    title: "Bug",
    summary: "Repro steps",
    details: "Long details",
    project: "/repo",
    author: "soleil",
    state: "open",
    canJump: false,
  };
  state.shared = { "companion.quest-board": { quests: [q], preferences: {} } };
  state.execResult = { code: 0, stdout: JSON.stringify({ quests: [q], preferences: {} }), stderr: "" };
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  let tree = m.render(cx);
  assert.ok(text(tree).includes("Long details"));
  assert.ok(text(tree).includes("Accept quest"));
  const click = call(find(tree, (e) => call(e, "id") === "quest-button-q1:accept")[0], "on_click");
  click({}, cx);
  click({}, cx);
  await settle();
  const accepts = state.execCalls.filter(([cmd, args]: any) => cmd.endsWith("/companion-quest") && args[0] === "accept");
  assert.equal(accepts.length, 1);
  assert.deepEqual(accepts[0][1], ["accept", "q1", "7", "random"]);
  assert.deepEqual(state.closedOverlays, ["overlay1"]);
  assert.equal(state.notifications.length, 1);
  assert.equal(state.notifications[0].title, "Quest accepted");
  assert.equal(state.notifications[0].timeout, 4000);
  state.closedOverlays = [];
  state.notifications = [];
  q.state = "failed";
  state.shared["companion.quest-board"] = { quests: [q], preferences: {} };
  state.execResult = { code: 1, stdout: "", stderr: "Launch failed" };
  tree = m.render(cx);
  assert.ok(text(tree).includes("Restart quest"));
  call(find(tree, (e) => call(e, "id") === "quest-button-q1:accept")[0], "on_click")({}, cx);
  await settle();
  assert.ok(text(m.render(cx)).join(" ").includes("Launch failed"));
  assert.deepEqual(state.closedOverlays, []);
  assert.deepEqual(state.notifications, []);
  q.state = "active";
  q.canJump = true;
  state.execResult = { code: 0, stdout: JSON.stringify({ quests: [q], preferences: {} }), stderr: "" };
  tree = m.render(cx);
  call(find(tree, (e) => call(e, "id") === "quest-button-q1:jump")[0], "on_click")({}, cx);
  await settle();
  assert.ok(state.execCalls.some(([cmd, args]: any) => cmd.endsWith("/companion-quest") && args.join(" ") === "jump q1"));
  assert.deepEqual(state.closedOverlays, ["overlay1"]);
  state.shared["companion.quest-board"] = { quests: [], preferences: {} };
  assert.ok(text(m.render(cx)).includes("This quest was dismissed or is no longer available."));
});

test("quest cards keep playing-card dimensions and group all quests by project inside scrollable status sections", async () => {
  const home = mkdtempSync(join(tmpdir(), "board-crowded-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.shared["companion.quest-board"] = {
    quests: Array.from({ length: 50 }, (_, i) => ({
      id: `q${i}`,
      revision: 1,
      title: "Quest",
      summary: "Summary ".repeat(30),
      project: i % 2 ? "/b/zebra" : "/a/apple",
      author: "mina",
      state: "open",
    })),
    preferences: {},
  };
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  m.paneH = 600;
  for (const [width, columns] of [
    [280, 1],
    [600, 2],
    [1000, 4],
  ]) {
    m.listW = width;
    const tree = renderSettled(m, cx);
    const cards = find(tree, (e) => String(call(e, "id")).startsWith("quest-item-"));
    assert.equal(cards.length, 50);
    const rows = find(tree, (e) => String(call(e, "id")).startsWith("quest-row-"));
    assert.equal(rows.length, 2 * Math.ceil(25 / columns));
    assert.ok(
      cards.slice(0, 25).every((e) => Number(call(e, "id").slice("quest-item-q".length)) % 2 === 0),
      "apple project comes first",
    );
    for (const row of rows) {
      assert.equal(call(row, "h"), 308);
      assert.ok(row.calls.some(([k]: any) => k === "flex_none"));
    }
    for (const card of cards) {
      assert.equal(call(card, "w"), 220);
      assert.equal(call(card, "h"), 308);
    }
    const viewport = find(tree, (e) => call(e, "id") === "quest-board-items")[0];
    assert.equal(call(viewport, "h"), 168);
    assert.ok(viewport.calls.some(([k]: any) => k === "overflow_y_scrollbar"));
    assert.equal(find(viewport, (e) => call(e, "id") === "quest-button-next").length, 0, "pagination stays outside scroll area");
    assert.ok(text(tree).includes("Talk to Soleil…"));
  }
});

test("party scrolling survives avatar navigation into another companion pane", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-scroll-"));
  setup(home, {
    terminals: Array.from({ length: 18 }, (_, i) => ({
      address: `t${i}`,
      cwd: "/repo",
      state: "live",
      labels: { "companion.character": i === 17 ? "gilgamesh" : "soleil", "companion.spawn": `s${i}` },
    })),
    agents: [],
  });
  const Mod = await loadMod();
  const { cx, settle } = fakeCx();
  const source = new Mod();
  source.init({}, cx);
  await settle();
  source.listW = 400;
  source.paneH = 600;
  const state = (globalThis as any).__herdr,
    call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  let hud = source.partyHud(cx);
  call(find(hud, (e) => call(e, "id") === "party-members")[0], "on_scroll_wheel")({ delta: { y: -180 } }, cx);
  assert.equal(state.shared["companion.party.scroll"], 180);
  hud = source.partyHud(cx);
  call(find(hud, (e) => call(e, "id") === "party-t17")[0], "on_click")({}, cx);
  assert.deepEqual(state.ran.at(-1), ["agent.focus", { terminal: "t17" }]);
  state.props = { terminal: "t17", character: "gilgamesh", spawn: "s17" };
  const target = new Mod();
  target.init({}, cx);
  await settle();
  target.listW = 400;
  target.paneH = 600;
  hud = target.partyHud(cx);
  assert.equal(call(find(hud, (e) => call(e, "id") === "party-content")[0], "top"), -180);
  call(find(hud, (e) => call(e, "id") === "party-members")[0], "on_scroll_wheel")({ delta: { y: 10000 } }, cx);
  assert.equal(state.shared["companion.party.scroll"], 0);
  assert.equal(call(find(source.partyHud(cx), (e) => call(e, "id") === "party-content")[0], "top"), 0);
});

test("successful worktree deletion closes its panel and posts a short toast", async () => {
  const home = mkdtempSync(join(tmpdir(), "worktree-toast-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  m.worktreeEditor = {
    mode: "delete",
    name: "Test tree",
    terminal: "t7",
    spawn: "s1",
    busy: false,
    preview: { path: "/tmp/test-tree", token: "review", phrase: "DELETE test-tree" },
  };
  state.execResult = {
    code: 0,
    stderr: "",
    stdout: JSON.stringify({ id: "job1", state: "done", message: "Worktree, branch and companions removed.", result: { warnings: [] } }),
  };
  await m.deleteWorktree(cx);
  assert.equal(m.worktreeEditor, null);
  assert.deepEqual(state.notifications, [
    { title: "Deleted Test tree", body: "Worktree, branch and companions removed.", level: "success", timeout: 4000 },
  ]);
});

test("quest character selector defaults to Random and passes the chosen roster identity", async () => {
  const home = mkdtempSync(join(tmpdir(), "quest-character-"));
  setup(home, { props: { questId: "q1", overlay: "overlay1" } });
  const state = (globalThis as any).__herdr;
  const q = { id: "q1", revision: 3, title: "Test feature", summary: "Verify it", project: "/repo", author: "soleil", state: "open" };
  state.shared = { "companion.quest-board": { quests: [q], preferences: {} } };
  state.execResult = { code: 0, stderr: "", stdout: JSON.stringify({ quests: [q], preferences: {} }) };
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const click = (id: string) => call(find(m.render(cx), (e) => call(e, "id") === id)[0], "on_click")({}, cx);
  assert.ok(text(m.render(cx)).includes("Random ▾"));
  click("quest-button-character");
  assert.ok(text(m.render(cx)).includes("Gilgamesh"));
  click("quest-button-character:gilgamesh");
  assert.ok(text(m.render(cx)).includes("Gilgamesh ▾"));
  assert.equal(m.questPickerOpen, false);
  click("quest-button-q1:accept");
  await settle();
  assert.ok(
    state.execCalls.some(
      ([cmd, args]: any) => cmd.endsWith("/companion-quest") && JSON.stringify(args) === JSON.stringify(["accept", "q1", "3", "gilgamesh"]),
    ),
  );
});

test("quest cards and details show coin/skull stacks with explicit unknown fallback", async () => {
  const home = mkdtempSync(join(tmpdir(), "quest-estimates-"));
  setup(home);
  const { questEstimates } = await loadMod("quest-board.js");
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  for (const detail of [false, true])
    for (const value of [1, 2, 3, 4, 5, "unknown", undefined]) {
      const view = questEstimates({ id: "q1", effort: value, impact: value }, detail);
      const level = typeof value === "number" ? value : "unknown";
      for (const kind of ["impact", "effort"]) {
        assert.ok(
          find(view, (e) => e.kind === "image" && e.src === `mods/companion/icons/quest-${kind}-${level}.png`).length ||
            JSON.stringify(view).includes(`quest-${kind}-${level}.png`),
        );
        assert.ok(
          find(
            view,
            (e) =>
              call(e, "accessibility_label") ===
              `${kind === "impact" ? "Impact" : "Effort"}: ${level === "unknown" ? "unknown" : `${level} of 5`}`,
          ).length,
        );
      }
      assert.ok(text(view).includes(level === "unknown" ? "Unknown" : `${level}/5`));
    }
});

test("message breakdown opens only on a native double-click; right-click still copies", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-double-click-"));
  setup(home);
  writeLog(home, [{ kind: "say", id: "reply", text: "Done" }]);
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.stopTyping();
  const tree = renderSettled(m, cx);
  const list = find(tree, (e) => e.calls?.some(([k]: any) => k === "v_virtual_list"))[0];
  const surface = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "chat-click-surface"))[0];
  assert.ok(surface && surface !== list);
  assert.ok(!list.calls.some(([k]: any) => k === "on_click"), "native VirtualList ignores ordinary click handlers");
  const handler = (name: string) => (name === "on_click" ? surface : list).calls.find(([k]: any) => k === name)[1][0];
  handler("on_item_click")("reply", cx);
  handler("on_click")({ click_count: 1 }, cx);
  assert.equal(m.focusId, undefined);
  handler("on_item_click")("reply", cx);
  handler("on_click")({ click_count: 2 }, cx);
  assert.equal(m.focusId, "reply");
  handler("on_click")({ click_count: 2 }, cx);
  assert.equal(m.focusId, "reply", "blank area cannot reuse an old message hit");
  let copied = "";
  cx.write_to_clipboard = (s: string) => (copied = s);
  handler("on_item_secondary_click")("reply", {}, cx);
  assert.equal(copied, "Done");
});

test("slash completion filters by backend, preserves arguments, and completes without sending", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-slash-complete-"));
  setup(home);
  const state = (globalThis as any).__herdr;
  state.terminals[0].labels["companion.agent"] = "claude";
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.set_value("/us");
  assert.deepEqual(
    m.slashOptions().map((x: any) => x.command),
    ["/usage"],
  );
  m.completeSlash(cx);
  assert.equal(m.input.value(), "/usage ");
  assert.deepEqual(m.slashOptions(), []);
  assert.equal(state.hc.length, 0);
  m.input.set_value("/model keep my arguments");
  m.completeSlash(cx);
  assert.equal(m.input.value(), "/model keep my arguments");
  m.input.set_value("/my-custom-command");
  assert.deepEqual(m.slashOptions(), []);
  state.terminals[0].labels["companion.agent"] = "codex";
  m.input.set_value("/us");
  assert.deepEqual(m.slashOptions(), []);
  m.input.set_value("/rev");
  assert.deepEqual(
    m.slashOptions().map((x: any) => x.command),
    ["/review"],
  );
  m.input.set_value("/");
  m.moveSlash(-1, cx);
  assert.equal(m.slashIndex, m.slashOptions().length - 1);
  const tree = renderSettled(m, cx);
  assert.ok(text(tree).some((s) => s.includes("Tab complete")));
  m.escape(cx);
  assert.deepEqual(m.slashOptions(), []);
  assert.equal(state.hc.length, 0, "Escape dismisses menu before interrupting");
  m.input.fire("change", cx);
  assert.ok(m.slashOptions().length);
});

test("Escape interrupts only this working session, debounces, preserves drafts, and exposes errors", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-interrupt-"));
  setup(home);
  const state = (globalThis as any).__herdr;
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.input.set_value("keep this draft");
  m.escape(cx);
  m.escape(cx);
  assert.deepEqual(state.hc, [["interrupt", "t7"]]);
  await settle();
  assert.equal(m.interrupting, false);
  assert.equal(m.input.value(), "keep this draft");
  state.hcResult = { code: 1, stdout: "", stderr: "offline" };
  m.escape(cx);
  await settle();
  assert.match(m.sendError, /offline/);
  state.agents[0].status = "idle";
  state.terminals[0].status = "idle";
  const count = state.hc.length;
  m.escape(cx);
  await settle();
  assert.equal(state.hc.length, count);
  state.terminals = [];
  m.escape(cx);
  assert.equal(state.hc.length, count);
});

test("battlefield groups projects and camps and keeps independent retained chat sessions", async () => {
  const home = mkdtempSync(join(tmpdir(), "battlefield-"));
  setup(home, {
    props: { mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        status: "working",
        cwd: "/project/a",
        labels: {
          "companion.character": "soleil",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
      {
        address: "t8",
        state: "live",
        status: "idle",
        cwd: "/project/b",
        labels: {
          "companion.character": "mina",
          "companion.spawn": "s2",
          "companion.project": "/project",
          "companion.worktree": "/project/b",
        },
      },
    ],
  });
  const state = (globalThis as any).__herdr;
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const byId = (tree: any, id: string) => find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === id))[0];
  const click = (el: any) => el.calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  let tree = renderSettled(m, cx);
  assert.ok(byId(tree, "battlefield"));
  assert.ok(!text(tree).includes("BATTLEFIELDS"));
  click(byId(tree, "actor-t7:s1"));
  click(byId(renderSettled(m, cx), "actor-t8:s2"));
  await settle();
  assert.equal(m.battleChats.length, 2);
  const a = m.battleChats[0],
    b = m.battleChats[1];
  a.view.view.input.set_value("Soleil draft");
  b.view.view.input.set_value("Mina draft");
  click(byId(renderSettled(m, cx), "actor-t7:s1"));
  assert.equal(m.battleChats.at(-1), a, "reopening raises the same retained instance");
  assert.equal(a.view.view.input.value(), "Soleil draft");
  assert.equal(b.view.view.input.value(), "Mina draft");
  const call = (el: any, name: string) => el.calls.find(([k]: any) => k === name)[1];
  let dragTree = renderSettled(m, cx);
  call(byId(dragTree, "battle-title-t7:s1"), "on_mouse_down")[1]({ position: { x: 100, y: 100 } }, cx);
  call(dragTree, "on_mouse_move")[0]({ position: { x: 180, y: 140 } }, cx);
  call(dragTree, "on_mouse_up")[1]({}, cx);
  assert.equal(a.x, 104);
  assert.equal(a.y, 64);
  assert.equal(m.battleDrag, null);
  dragTree = renderSettled(m, cx);
  call(byId(dragTree, "battle-resize-t7:s1"), "on_mouse_down")[1]({ position: { x: 500, y: 400 } }, cx);
  call(dragTree, "on_mouse_move")[0]({ position: { x: 540, y: 420 } }, cx);
  call(dragTree, "on_mouse_up")[1]({}, cx);
  assert.equal(a.w, 660);
  assert.equal(a.view.view.input.value(), "Soleil draft");

  await b.view.view.send(cx);
  assert.deepEqual(state.hc.at(-1), ["send", "t8", "Mina draft"]);
  assert.equal(a.view.view.input.value(), "Soleil draft");
  click(byId(renderSettled(m, cx), "battle-close-t7:s1"));
  assert.equal(m.battleChats.length, 1);
  assert.ok(!state.hc.some((args: string[]) => args[0] === "kill"));
  assert.equal(state.ran.filter(([cmd]: any) => cmd === "tab.close" || cmd === "pane.close").length, 0);
  state.terminals[1].labels["companion.spawn"] = "recycled";
  b.view.view.input.set_value("do not deliver");
  const n = state.hc.length;
  await b.view.view.send(cx);
  assert.equal(state.hc.length, n);
  assert.match(b.view.view.sendError, /ended/);
});

test("battlefield window bounds remain usable after pane splits", async () => {
  const { clampWindow, groupBattlefields } = await loadMod("battlefield.js");
  for (const [width, height] of [
    [1200, 800],
    [400, 400],
    [260, 320],
  ]) {
    const w = clampWindow({ x: 900, y: 600, w: 720, h: 600 }, width, height);
    assert.ok(w.x >= 0 && w.y >= 0);
    assert.ok(w.x + w.w <= width);
    assert.ok(w.y + w.h <= height - 60);
  }
  const groups = groupBattlefields([
    { terminal: "t2", project: "/b", worktree: "/b/two" },
    { terminal: "t1", project: "/a", worktree: "/a/one" },
    { terminal: "t3", project: "/a", worktree: "/a/one" },
  ]);
  assert.deepEqual(
    groups.map((g: any) => g.project),
    ["/a", "/b"],
  );
  assert.equal(groups[0].camps[0].members.length, 2);
});

test("floating chat Open in tab uses exact session identity; dedicated chat keeps hub navigation without party clutter", async () => {
  const home = mkdtempSync(join(tmpdir(), "hub-ui-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const state = (globalThis as any).__herdr,
    Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const byId = (tree: any, id: string) => find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === id))[0];
  const click = (el: any) => el.calls.find(([k]: any) => k === "on_click")[1][0]({}, cx);
  assert.equal(byId(renderSettled(m, cx), "make-hub"), undefined);
  click(byId(renderSettled(m, cx), "actor-t7:s1"));
  await settle();
  click(byId(renderSettled(m, cx), "battle-tab-t7:s1"));
  await settle();
  assert.ok(state.execCalls.some(([cmd, args]: any) => cmd.endsWith("/companion-views") && args.join(" ") === "chat t7 s1"));
  state.props = { mode: "chat", dedicated: true, terminal: "t7", spawn: "s1", character: "soleil" };
  const dedicated = new Mod();
  dedicated.init({}, cx);
  await settle();
  const tree = renderSettled(dedicated, cx);
  assert.ok(byId(tree, "open-battlefield"));
  assert.equal(byId(tree, "quest-board"), undefined);
  assert.equal(dedicated.myPane(), null, "a standalone view must never act on another companion pane");
  dedicated.setTerminal(true, cx);
  assert.deepEqual(state.ran.at(-1), ["terminal.peek", { terminal: "t7" }]);
});

test("hub utility windows toggle independently, resize", async () => {
  const home = mkdtempSync(join(tmpdir(), "hub-panels-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const byId = (tree: any, id: string) => find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === id))[0];
  const call = (el: any, name: string) => el.calls.find(([k]: any) => k === name)[1];
  const click = (id: string) => call(byId(renderSettled(m, cx), id), "on_click")[0]({}, cx);
  for (const id of ["quests", "party", "settings"]) click(`battle-${id}`);
  await settle();
  assert.equal(m.battlePanels.length, 3);
  click("actor-t7:s1");
  await settle();
  click("battle-party");
  assert.equal(m.battlePanels.length, 2);
  assert.equal(
    m.battlePanels.some((p: any) => p.kind === "party"),
    false,
  );
  click("battle-party");
  assert.equal(m.battlePanels.length, 3);
  assert.ok(m.battlePanels.find((p: any) => p.kind === "party").z > m.battleChats[0].z);
  (globalThis as any).__herdr.shared["companion.quest-board"] = {
    quests: Array.from({ length: 20 }, (_, i) => ({
      id: `overlay-q${i}`,
      title: "Quest",
      summary: "Summary",
      project: "/project",
      author: "mina",
      state: "open",
      ts: i,
    })),
    preferences: {},
  };
  let tree = renderSettled(m, cx);
  assert.equal(
    find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && String(a[0]).startsWith("quest-item-overlay-"))).length,
    20,
    "journal scrolls all cards without the sidebar page limit",
  );
  assert.ok(!byId(tree, "quest-board-items").calls.some(([k]: any) => k === "h"), "journal has no sidebar height cap");
  for (const kind of ["quests", "party", "settings"]) assert.ok(call(byId(tree, `battle-body-${kind}`), "overflow_y_scrollbar"));
  assert.equal(byId(tree, "party-members"), undefined, "expanded party uses its window scroll area, not the sidebar viewport");
  const panel = m.battlePanels.find((p: any) => p.kind === "party");
  call(byId(tree, "battle-resize-panel-party"), "on_mouse_down")[1]({ position: { x: 500, y: 400 } }, cx);
  call(tree, "on_mouse_move")[0]({ position: { x: 200, y: 200 } }, cx);
  call(tree, "on_mouse_up")[1]({}, cx);
  assert.equal(panel.w, 460);
  for (const kind of ["quests", "party", "settings", "needs-you"]) {
    if (!m.battlePanels.some((p: any) => p.kind === kind)) click(`battle-${kind}`);
    const count = m.battlePanels.length;
    click(`battle-${kind}`);
    assert.equal(m.battlePanels.length, count - 1);
    assert.equal(byId(renderSettled(m, cx), `battle-body-${kind}`), undefined);
    click(`battle-${kind}`);
    assert.equal(m.battlePanels.length, count);
  }
  assert.equal(m.battleChats.length, 1);
});

test("quest journal has all status counts and independently persisted collapse controls", async () => {
  const home = mkdtempSync(join(tmpdir(), "quest-states-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  const states = ["open", "starting", "active", "failed", "completed"];
  state.shared["companion.quest-board"] = {
    quests: states.map((s, i) => ({
      id: `q${i}`,
      state: s,
      title: "Test quest",
      summary: "Short description",
      project: "/project",
      author: "mina",
    })),
    preferences: { "state-active": true },
  };
  const { boardView, questPreview } = await loadMod("quest-board.js");
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const tree = boardView(m, cx, { expanded: true });
  assert.equal(find(tree, (e) => String(call(e, "id")).startsWith("quest-section-")).length, 5);
  assert.equal(find(tree, (e) => String(call(e, "id")).startsWith("quest-item-")).length, 4);
  assert.equal(find(tree, (e) => call(e, "id") === "quest-item-q2").length, 0);
  assert.ok(text(tree).includes("Working · 1"));
  assert.equal(find(tree, (e) => call(e, "id") === "quest-button-help").length, 0);
  call(find(tree, (e) => call(e, "id") === "quest-button-state-active")[0], "on_click")({}, cx);
  await settle();
  assert.ok(
    state.execCalls.some(
      ([cmd, args]: any) =>
        cmd.endsWith("/companion-quest") && JSON.stringify(args) === JSON.stringify(["preference", "state-active", "false"]),
    ),
  );
  assert.deepEqual(questPreview("Short description"), ["Short description"]);
  for (const value of ["Words ".repeat(100), "x".repeat(300), "a\nb\tc ".repeat(50)]) {
    const lines = questPreview(value);
    assert.equal(lines.length, 5);
    assert.ok(lines.at(-1).endsWith("..."));
    assert.ok(lines.every((s: string) => s.length <= 26));
  }
});

test("the party HUD, worktree panels live in party.js, not main.js", async () => {
  const Mod = await loadMod(),
    { partyMethods, initParty } = await loadMod("party.js");
  assert.equal(typeof initParty, "function");
  const names = [
    "partyMembers",
    "refreshParty",
    "dismissCompanion",
    "addProjectWorktree",
    "addCompanion",
    "editWorktree",
    "saveWorktreeName",
    "inspectWorktree",
    "deleteWorktree",
    "worktreePanel",
    "worktreeRename",
    "partyHud",
  ];
  assert.deepEqual(Object.keys(partyMethods).sort(), [...names].sort());
  for (const name of names) assert.equal(Mod.prototype[name].toString(), partyMethods[name].toString(), name);
  const main = readFileSync(join(root, "mod/companion/main.js"), "utf8");
  for (const name of names) assert.doesNotMatch(main, new RegExp(`^  (async )?${name}\\(`, "m"), name);
});

test("battlefield nuke icon opens review, protects main checkout, and cancellation closes only the review", async () => {
  const home = mkdtempSync(join(tmpdir(), "battle-nuke-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        cwd: "/project/wt",
        labels: {
          "companion.character": "maurice",
          "companion.agent": "claude",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/wt",
        },
      },
      {
        address: "t8",
        state: "live",
        cwd: "/project",
        labels: {
          "companion.character": "mina",
          "companion.agent": "codex",
          "companion.spawn": "s2",
          "companion.project": "/project",
          "companion.worktree": "/project",
        },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  let inspected = 0;
  m.inspectWorktree = async () => {
    inspected++;
  };
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => call(e, "id") === id)[0];
  assert.deepEqual(text(byId("battle-nuke-/project/wt")), ["☢"]);
  call(byId("battle-nuke-/project"), "on_click")({}, cx);
  assert.equal(m.worktreeEditor, undefined);
  call(byId("battle-nuke-/project/wt"), "on_click")({}, cx);
  await settle();
  assert.equal(inspected, 1);
  assert.equal(m.worktreeEditor.path, "/project/wt");
  assert.ok(byId("worktree-delete-review"));
  assert.ok(byId("battle-chat-panel-worktree"));
  call(byId("worktree-cancel"), "on_click")({}, cx);
  assert.equal(byId("battle-chat-panel-worktree"), undefined);
});

test("walking movement is bounded, slow, direction-aware and pauses under the pointer", async () => {
  const { walkStep, fitWalker } = await loadMod("battlefield.js");
  const w = { seed: 42, x: 100, y: 50, direction: "down", elapsed: 0, target: { x: 200, y: 50 } };
  walkStep(w, 560, 240, 0.1);
  assert.ok(Math.abs(w.x - 101.4) < 0.001);
  assert.equal(w.direction, "right");
  const paused = { ...w };
  walkStep(w, 560, 240, 0.1, true);
  assert.deepEqual(w, paused);
  for (let i = 0; i < 2000; i++) {
    walkStep(w, 560, 240, 0.1);
    assert.deepEqual(fitWalker(w, 560, 240), { x: w.x, y: w.y });
  }
  walkStep(w, 140, 120, 0.1);
  assert.deepEqual(fitWalker(w, 140, 120), { x: w.x, y: w.y });
});

test("companions glow when hovered and have no tooltip; chat headers identify them with portraits", async () => {
  const home = mkdtempSync(join(tmpdir(), "walking-hover-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const { CHARACTERS } = await loadMod("sprites.js");
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  let tree = renderSettled(m, cx),
    actor = find(tree, (e) => call(e, "id") === "actor-t7:s1")[0];
  assert.ok(actor);
  assert.ok(m.battleScene);
  assert.ok(m.battleWalkers.has("t7:s1"));
  assert.ok(call(actor, "on_hover"));
  assert.equal(call(actor, "tooltip"), undefined);
  assert.equal(find(tree, (e) => String(call(e, "id")).startsWith("actor-highlight-")).length, 0, "no glow until hovered");
  call(actor, "on_hover")(true, cx);
  tree = renderSettled(m, cx);
  const glow = find(tree, (e) => call(e, "id") === "actor-outline-t7:s1")[0];
  assert.ok(glow, "hover glows");
  assert.equal(call(glow, "border_color"), CHARACTERS.soleil.plate);
  call(find(tree, (e) => call(e, "id") === "actor-t7:s1")[0], "on_hover")(false, cx);
  tree = renderSettled(m, cx);
  assert.equal(find(tree, (e) => String(call(e, "id")).startsWith("actor-outline-")).length, 0, "the glow leaves with the pointer");
  actor = find(tree, (e) => call(e, "id") === "actor-t7:s1")[0];
  assert.ok(call(actor, "on_mouse_down"));
  assert.ok(call(actor, "on_mouse_up"));
  call(actor, "on_click")({}, cx);
  assert.equal(m.battleChats[0].key, "t7:s1");
  assert.equal(m.battleDirty, true);
  tree = renderSettled(m, cx);
  const face = find(tree, (e) => call(e, "id") === "battle-face-t7:s1")[0];
  assert.ok(face);
  assert.ok(find(face, (e) => e.kind === "image" && e.arg.endsWith("/soleil/idle.sm.png")).length);
  for (const kind of ["quests", "leaderboard", "party", "broadcast", "needs-you", "settings"]) {
    const button = find(tree, (e) => call(e, "id") === `battle-${kind}`)[0];
    assert.ok(find(button, (e) => e.kind === "image" && e.arg.includes("icons/menu/")).length);
    assert.ok(call(button, "accessibility_label"));
    assert.ok(call(button, "tooltip"));
    const badges = find(button, (e) => call(e, "id") === `battle-count-${kind}`);
    assert.equal(badges.length, ["quests", "party", "needs-you"].includes(kind) ? 1 : 0);
  }
});

test("battlefield workspace plus adds to its own worktree, debounces clicks and reports failure", async () => {
  const home = mkdtempSync(join(tmpdir(), "battle-add-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        cwd: "/project/wt",
        labels: {
          "companion.character": "mina",
          "companion.agent": "codex",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/wt",
        },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.execResult = { code: 1, stdout: "", stderr: "Launch unavailable" };
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const tree = renderSettled(m, cx),
    button = find(tree, (e) => call(e, "id") === "battle-add-/project/wt")[0];
  assert.deepEqual(text(button), ["+"]);
  call(button, "on_click")({}, cx);
  call(button, "on_click")({}, cx);
  await settle();
  const calls = state.execCalls.filter(([cmd]: any) => cmd.endsWith("/companion-add"));
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0][1], ["t7"]);
  assert.ok(text(renderSettled(m, cx)).includes("Launch unavailable"));
  assert.equal(state.shared["companion.add:/project/wt"].busy, false);
});

test("sprite hit targets exclude labels; dragging freezes, lifts, drops at ellipse edge and does not open chat", async () => {
  const home = mkdtempSync(join(tmpdir(), "walker-drag-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const args = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => args(e, "id")?.[0] === id)[0];
  const key = "t7:s1",
    actor = byId(`actor-${key}`),
    labels = byId(`actor-label-${key}`);
  assert.ok(args(actor, "w")[0] < 72);
  assert.ok(args(actor, "h")[0] < 72);
  assert.equal(args(labels, "on_click"), undefined);
  assert.equal(args(labels, "on_hover"), undefined);
  assert.equal(args(labels, "on_mouse_down"), undefined);
  const start = { position: { x: 300, y: 200 }, local_position: { x: 10, y: 10 } };
  args(actor, "on_mouse_down")[1](start, cx);
  const w = m.battleWalkers.get(key),
    elapsed = w.elapsed,
    x = w.x;
  args(byId("battlefield-scroll"), "on_mouse_move")[0]({ position: { x: 330, y: 220 } }, cx);
  assert.ok(w.x > x);
  assert.equal(w.elapsed, elapsed);
  assert.ok(byId(`actor-shadow-${key}`));
  args(byId("battlefield-scroll"), "on_mouse_up")[1]({}, cx);
  assert.equal(m.battleSpriteDrag, null);
  assert.equal(byId(`actor-shadow-${key}`), undefined);
  args(byId(`actor-${key}`), "on_click")[0]({}, cx);
  assert.equal(m.battleChats.length, 0);
  args(byId(`actor-${key}`), "on_mouse_down")[1](start, cx);
  args(byId("battlefield-scroll"), "on_mouse_move")[0]({ position: { x: 9000, y: 9000 } }, cx);
  assert.equal(m.battleSpriteDrag, null, "crossing the workspace ellipse automatically drops");
  const { fitWalker } = await loadMod("battlefield.js");
  assert.deepEqual(fitWalker(w, w.width, w.height), { x: w.x, y: w.y });
  const edgeLabel = byId(`actor-label-${key}`);
  assert.equal(args(edgeLabel, "left")[0], 0);
  assert.equal(args(edgeLabel, "top")[0], 74, "labels keep their sprite-relative position at the boundary");
  const arena = find(renderSettled(m, cx), (e) => String(args(e, "id")?.[0]).startsWith("walking-camp-"))[0];
  assert.equal(args(arena, "overflow_hidden"), undefined, "clearing does not clip labels that extend outside");
  args(byId(`actor-${key}`), "on_click")[0]({}, cx);
  assert.equal(m.battleChats.length, 0);
  args(byId(`actor-${key}`), "on_mouse_down")[1](start, cx);
  args(byId("battlefield-scroll"), "on_mouse_up")[1]({}, cx);
  args(byId(`actor-${key}`), "on_click")[0]({}, cx);
  assert.equal(m.battleChats.length, 1, "plain click still opens chat");
});

test("boundary collision follows opaque sprite bounds and the drawn capsule, not the label box", async () => {
  const { fitWalker, insideArena } = await loadMod("battlefield.js"),
    { WALK_BOUNDS } = await loadMod("walk-bounds.js"),
    { CHARACTERS } = await loadMod("sprites.js");
  for (const character of ["maurice", "mina", "gilgamesh"])
    for (const direction of ["up", "down", "left", "right"]) {
      const w = { character, direction, elapsed: 0, x: 0, y: 0 };
      const [bx, by, bw, bh] = WALK_BOUNDS[character][`${direction}-0`];
      for (const [x, y] of [
        [-1000, 100],
        [1000, 100],
        [224, -1000],
        [224, 1000],
      ]) {
        const p = fitWalker(w, 560, 240, x, y);
        for (const dx of [0, bw]) for (const dy of [0, bh]) assert.ok(insideArena(p.x + 20 + bx + dx, p.y + by + dy, 560, 240));
      }
      const bottom = fitWalker(w, 560, 240, 280 - 20 - bx - bw / 2, 1000);
      assert.ok(Math.abs(bottom.y + by + bh - 240) < 0.01, "sprite reaches visible bottom edge");
      assert.ok(bottom.y + (CHARACTERS[character].walkSize || 72) + 40 > 240, "label box does not impose a margin");
    }
  assert.ok(insideArena(180, 5, 560, 240), "capsule flat top is not an inset ellipse");
});

test("sprite release and click fallback end dragging even when scene mouse-up is missed", async () => {
  const home = mkdtempSync(join(tmpdir(), "drag-release-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const args = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => args(e, "id")?.[0] === id)[0];
  const key = "t7:s1";
  const begin = () => {
    byId(`actor-${key}`);
    const walker = m.battleWalkers.get(key);
    walker.x = walker.width / 2 - 56;
    walker.y = walker.height / 2 - 36;
    args(byId(`actor-${key}`), "on_mouse_down")[1]({ position: { x: 200, y: 200 }, local_position: { x: 10, y: 10 } }, cx);
    args(byId("battlefield-scroll"), "on_mouse_move")[0]({ position: { x: 225, y: 210 } }, cx);
    assert.ok(m.battleSpriteDrag);
  };
  for (const route of ["sprite", "click", "hub", "exit"]) {
    begin();
    if (route === "sprite") args(byId(`actor-${key}`), "on_mouse_up")[1]({}, cx);
    if (route === "click") args(byId(`actor-${key}`), "on_click")[0]({}, cx);
    if (route === "hub") args(byId("battlefield"), "on_mouse_up")[1]({}, cx);
    if (route === "exit") args(byId("battlefield"), "on_hover")[0](false, cx);
    assert.equal(m.battleSpriteDrag, null, route);
    const w = m.battleWalkers.get(key),
      before = { x: w.x, y: w.y };
    args(byId("battlefield-scroll"), "on_mouse_move")[0]({ position: { x: 275, y: 230 } }, cx);
    assert.deepEqual({ x: w.x, y: w.y }, before, "released sprite no longer follows pointer");
    assert.equal(m.battleChats.length, 0);
  }
});

test("organic terrain encloses circular worktrees, separates projects, scales and stays deterministic", async () => {
  const { battlefieldLayout, groupBattlefields } = await loadMod("battlefield.js");
  const members = Array.from({ length: 42 }, (_, i) => ({
    project: `/p${i % 4}`,
    worktree: `/p${i % 4}/w${i % 9}`,
    terminal: `t${i}`,
    state: "idle",
  }));
  const groups = groupBattlefields(members);
  for (const width of [260, 700, 1800]) {
    const layout = battlefieldLayout(groups, width);
    assert.deepEqual(layout, battlefieldLayout(groupBattlefields([...members].reverse()), width));
    for (const p of layout.projects) {
      assert.ok(p.x - p.r >= -0.01 && p.x + p.r <= layout.width + 0.01 && p.y - p.r >= -0.01 && p.y + p.r <= layout.height);
      for (const c of p.camps) {
        assert.ok(c.y - c.r - 14 >= 74 - 0.01, "worktree header clears the project title and summary ending at y=64");
        assert.ok(Math.hypot(c.x - p.r, c.y - p.r) + c.r <= p.r - 87.99, "worktrees have surrounding project padding");
        for (const other of p.camps) if (c !== other) assert.ok(Math.hypot(c.x - other.x, c.y - other.y) >= c.r + other.r + 23.99);
      }
      for (const other of layout.projects) if (p !== other) assert.ok(Math.hypot(p.x - other.x, p.y - other.y) >= p.r + other.r + 37.99);
    }
  }
  const one = battlefieldLayout(groupBattlefields([members[0]]), 800),
    two = battlefieldLayout(groupBattlefields([members[0], { ...members[0], terminal: "extra" }]), 800);
  assert.ok(two.projects[0].r > one.projects[0].r);
  assert.ok(two.projects[0].camps[0].r > one.projects[0].camps[0].r);
});

test("battlefield project plus creates a workspace through the shared launcher and reports errors", async () => {
  const home = mkdtempSync(join(tmpdir(), "battle-project-add-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        cwd: "/project/wt",
        labels: {
          "companion.character": "mina",
          "companion.agent": "codex",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/wt",
        },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  state.execResult = { code: 1, stdout: "", stderr: "Workspace unavailable" };
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const button = () => find(renderSettled(m, cx), (e) => call(e, "id") === "battle-project-add-/project")[0];
  const sceneCx = {
    ...cx,
    spawn() {
      throw new Error("Workspace refresh must use the owning view context");
    },
  };
  assert.deepEqual(text(button()), ["+"]);
  call(button(), "on_click")({}, sceneCx);
  call(button(), "on_click")({}, sceneCx);
  assert.deepEqual(text(button()), ["…"]);
  await settle();
  const calls = state.execCalls.filter(([cmd]: any) => cmd.endsWith("/companion-project-add"));
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0][1], ["t7", "s1"]);
  assert.equal(call(button(), "tooltip"), "Workspace unavailable");
  assert.equal(state.shared["companion.project-add:/project"].busy, false);
  assert.deepEqual(text(button()), ["+"]);
});

test("needs-you panel lists only blocked companions, opens their session and updates when resolved", async () => {
  const home = mkdtempSync(join(tmpdir(), "needs-you-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    agents: [],
    terminals: [
      {
        address: "t7",
        state: "live",
        status: "blocked",
        labels: {
          "companion.character": "mina",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
      {
        address: "t8",
        state: "live",
        status: "working",
        labels: {
          "companion.character": "miso",
          "companion.spawn": "s2",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => call(e, "id") === id)[0];
  assert.deepEqual(text(byId("battle-needs-you")), ["1"]);
  const labels = text(renderSettled(m, cx));
  assert.ok(!labels.includes("BATTLEFIELDS"));
  assert.ok(!labels.some((s) => /worktrees · .*companions/.test(s)));
  call(byId("battle-needs-you"), "on_click")({}, cx);
  assert.ok(byId("needs-you-t7:s1"));
  assert.equal(byId("needs-you-t8:s2"), undefined);
  assert.ok(byId("battle-body-needs-you").calls.some(([name]: any) => name === "overflow_y_scrollbar"));
  call(byId("needs-you-t7:s1"), "on_click")({}, cx);
  assert.equal(m.battleChats[0].member.terminal, "t7");
  (globalThis as any).__herdr.terminals[0].status = "idle";
  assert.deepEqual(text(byId("battle-needs-you")), ["0"]);
  assert.ok(text(byId("battle-body-needs-you")).includes("No companions need you right now."));
});

test("sprite context menu opens chat or removes only the selected companion and dismisses cleanly", async () => {
  const home = mkdtempSync(join(tmpdir(), "sprite-menu-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const state = (globalThis as any).__herdr;
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => call(e, "id") === id)[0];
  const key = "t7:s1";
  assert.equal(call(byId(`actor-popover-${key}`), "mouse_button"), "right");
  assert.equal(byId(`actor-menu-${key}`), undefined);
  const sprite = byId(`actor-${key}`),
    target = byId(`actor-target-${key}`);
  assert.equal(call(target, "w"), call(sprite, "w"));
  assert.equal(call(target, "h"), call(sprite, "h"));
  assert.ok(
    sprite.calls.some(([name]: any) => name === "relative"),
    "trigger participates in layout",
  );
  const right = sprite.calls.find(([name, args]: any) => name === "on_mouse_down" && args[0] === "right")[1][1];
  right({}, cx);
  assert.equal(m.battleMenuKey, key);
  assert.ok(byId(`actor-menu-${key}`));
  call(byId(`actor-menu-chat-${key}`), "on_click")({}, cx);
  assert.equal(m.battleMenuKey, null);
  assert.equal(m.battleChats[0].member.terminal, "t7");
  call(byId(`actor-popover-${key}`), "on_open_change")(true, cx);
  call(byId(`actor-popover-${key}`), "on_open_change")(false, cx);
  assert.equal(m.battleMenuKey, null, "outside press and Escape clear the controlled menu");
  call(byId(`actor-popover-${key}`), "on_open_change")(true, cx);
  state.execResult = { code: 1, stdout: "", stderr: "Stop unavailable" };
  const sceneCx = {
    ...cx,
    spawn() {
      throw new Error("Removal must use owning context");
    },
  };
  call(byId(`actor-menu-nuke-${key}`), "on_click")({}, sceneCx);
  await settle();
  const calls = state.execCalls.filter(([cmd]: any) => cmd.endsWith("/companion-dismiss"));
  assert.equal(calls.length, 1);
  assert.deepEqual(calls[0][1], ["t7", "s1"]);
  assert.equal(state.execCalls.filter(([cmd]: any) => cmd.endsWith("/companion-worktree-admin")).length, 0);
  assert.equal(m.battleMenuKey, null);
  assert.equal(m.worktreeEditor, undefined);
});

test("biome assets are complete and island scenery stays out of companion clearings", async () => {
  const { BIOMES, biomeFor, islandPlan, islandDepth } = await loadMod("islands.js");
  const { battlefieldLayout, groupBattlefields } = await loadMod("battlefield.js");
  const { modFiles } = await import("../src/commands.ts");
  const installed = new Set(modFiles());
  assert.equal(BIOMES.length, 14);
  const terrain = battlefieldLayout(groupBattlefields([{ terminal: "t1", project: "/project", worktree: "/project/a" }]), 1000).projects[0];
  for (const biome of BIOMES) {
    assert.equal(biome.flora.length, 20);
    assert.equal(biome.fauna.length, 2);
    for (const asset of [...biome.flora, ...biome.fauna]) {
      assert.ok(installed.has(asset.file), asset.file);
      const bytes = readFileSync(join(root, "mod/companion", asset.file));
      assert.equal(bytes.readUInt32BE(16), asset.width);
      assert.equal(bytes.readUInt32BE(20), asset.height);
    }
    const plan = islandPlan(terrain, biome);
    assert.deepEqual(plan, islandPlan(terrain, biome));
    assert.ok(plan.decorations.some((d: any) => d.wildlife));
    assert.ok(plan.decorations.some((d: any) => !d.wildlife));
    for (const d of plan.decorations)
      for (const c of terrain.camps) {
        const box = d.bounds;
        const x = Math.max(box.x, Math.min(c.x, box.x + box.w)),
          y = Math.max(box.y, Math.min(c.y, box.y + box.h));
        assert.ok(Math.hypot(x - c.x, y - c.y) >= c.r + 12);
      }
    assert.ok(
      terrain.y + terrain.r + islandDepth(terrain.r) <=
        battlefieldLayout(groupBattlefields([{ terminal: "t1", project: "/project", worktree: "/project/a" }]), 1000).height,
    );
  }
  assert.equal(biomeFor("/project").id, biomeFor("/project").id);
  assert.equal(biomeFor("/project", "forest").id, "forest");
  assert.equal(biomeFor("/project", "removed-biome").id, biomeFor("/project").id);
});

test("island biome selection is stored by project and scenery adds no click targets", async () => {
  const home = mkdtempSync(join(tmpdir(), "island-biome-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        labels: {
          "companion.character": "mina",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => call(e, "id") === id)[0];
  call(byId("battle-settings"), "on_click")({}, cx);
  call(byId("biome-/project-volcano"), "on_click")({}, cx);
  assert.equal((globalThis as any).__herdr.shared["companion.biomes"]["/project"], "volcano");
  assert.ok(text(byId("biome-/project-volcano")).includes("✓ Volcano"));
  const { advanceIslandPlans } = await loadMod("battlefield.js");
  for (let i = 0; i < 160; i++) advanceIslandPlans(m);
  const scenery = find(renderSettled(m, cx), (e) => String(call(e, "id")).startsWith("island-scenery-"));
  assert.ok(scenery.length > 0);
  for (const asset of scenery) {
    assert.equal(call(asset, "on_click"), undefined);
    assert.equal(call(asset, "on_mouse_down"), undefined);
  }
  const reopened = new Mod();
  reopened.init({}, cx);
  await settle();
  assert.equal((globalThis as any).__herdr.shared["companion.biomes"]["/project"], "volcano");
  assert.ok(find(renderSettled(reopened, cx), (e) => call(e, "id") === "island-art-/project").length);
});

test("foliage variation uses a bounded centred bell curve and stable horizontal mirrors", async () => {
  const { foliageScale, islandPlan, BIOMES } = await loadMod("islands.js");
  let seed = 321;
  const rng = () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed / 4294967296;
  };
  const scales = Array.from({ length: 10000 }, () => foliageScale(rng));
  assert.ok(scales.every((s) => s >= 0.8 && s <= 1.2));
  const mean = scales.reduce((n, s) => n + s, 0) / scales.length;
  assert.ok(Math.abs(mean - 1) < 0.005);
  assert.ok(scales.filter((s) => Math.abs(s - 1) < 0.05).length > scales.filter((s) => Math.abs(s - 1) > 0.15).length * 3);
  const terrain = { project: "/lush", r: 300, camps: [{ x: 300, y: 300, r: 140 }] };
  const plan = islandPlan(terrain, BIOMES[0]);
  const plants = plan.decorations.filter((d: any) => !d.wildlife);
  assert.ok(plants.length >= 16, "island has a denser foliage ring");
  assert.ok(plants.some((d: any) => d.mirrored) && plants.some((d: any) => !d.mirrored));
  for (const plant of plants) {
    assert.ok(plant.variation >= 0.8 && plant.variation <= 1.2);
    assert.equal(plant.asset.endsWith("-mirror.png"), plant.mirrored);
  }
  assert.deepEqual(plan, islandPlan(terrain, BIOMES[0]), "animation frames do not reroll foliage");
});

test("hub pencil opens a compact rename editor that dismisses outside", async () => {
  const home = mkdtempSync(join(tmpdir(), "hub-rename-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        cwd: "/project/wt",
        labels: {
          "companion.character": "mina",
          "companion.agent": "codex",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/wt",
        },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const label = find(renderSettled(m, cx), (e) => call(e, "id") === "battle-worktree-name-/project/wt")[0];
  assert.equal(call(label, "on_click"), undefined);
  const pencil = find(renderSettled(m, cx), (e) => call(e, "id") === "battle-rename-/project/wt")[0];
  call(pencil, "on_click")({}, cx);
  assert.equal(m.worktreeEditor.mode, "rename");
  assert.equal(m.worktreeEditor.path, "/project/wt");
  assert.equal(m.worktreeText.value(), "wt");
  assert.equal(find(renderSettled(m, cx), (e) => call(e, "id") === "battle-body-worktree").length, 0);
  assert.ok(find(renderSettled(m, cx), (e) => call(e, "id") === "battle-rename-editor-/project/wt").length);
  const popover = find(renderSettled(m, cx), (e) => call(e, "id") === "battle-rename-popover-/project/wt")[0];
  call(popover, "on_open_change")(false, cx);
  assert.equal(m.worktreeEditor, null);
});

test("a quest's worktree reads as its title words on the island; other names stay as they are", async () => {
  const { groupBattlefields, worktreeLabel } = await loadMod("battlefield.js");
  assert.equal(
    worktreeLabel("quest-share-one-structured-logger-across-wiring-files-bc2bc486"),
    "share one structured logger across wiring files",
  );
  assert.equal(worktreeLabel("quest-task"), "task");
  assert.equal(worktreeLabel("sentry-squad"), "sentry-squad");
  assert.equal(worktreeLabel("mina-a9179a82"), "mina-a9179a82");
  const camps = groupBattlefields([
    { terminal: "t1", spawn: "s", character: "mina", project: "/p", worktree: "/x/.p-companions/quest-fix-the-search-3fa9b2c1", name: "" },
    {
      terminal: "t2",
      spawn: "s",
      character: "pepe",
      project: "/p",
      worktree: "/x/.p-companions/quest-fix-the-search-aaaaaaaa",
      name: "Search fix",
    },
  ])[0].camps.map((c: any) => c.name);
  assert.deepEqual(camps, ["fix the search", "Search fix"], "a display name set by hand still wins");
});

test("the main checkout wears a green pill on its island; worktrees keep the ground colour", async () => {
  const home = mkdtempSync(join(tmpdir(), "main-pill-"));
  const labels = (worktree: string, character: string) => ({
    "companion.character": character,
    "companion.agent": "claude",
    "companion.spawn": "s-" + character,
    "companion.project": "/project",
    "companion.worktree": worktree,
  });
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      { address: "t7", state: "live", cwd: "/project/wt", labels: labels("/project/wt", "mina") },
      { address: "t8", state: "live", cwd: "/project", labels: labels("/project", "soleil") },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const tree = renderSettled(m, cx),
    byId = (id: string) => find(tree, (e) => call(e, "id") === id)[0];
  const { biomeFor } = await loadMod("islands.js");
  assert.equal(call(byId("battle-heading-/project"), "bg"), "#17352a");
  assert.equal(call(byId("battle-heading-/project"), "border_color"), "#5fcf85");
  assert.equal(call(byId("battle-worktree-name-/project"), "text_color"), "#a9f0c1");
  assert.equal(call(byId("battle-heading-/project/wt"), "bg"), biomeFor("/project").ground, "a worktree keeps the ground colour");
  assert.equal(call(byId("battle-heading-/project/wt"), "border_color"), undefined);
  assert.equal(call(byId("battle-worktree-name-/project/wt"), "text_color"), "#d9bd7a");
  m.close();
});

test("a log reload or heartbeat that never returns is not queued behind, and is abandoned after a while", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-stuck-"));
  setup(home);
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const realNow = Date.now;
  let now = realNow();
  Date.now = () => now;
  try {
    m.loadTranscript = () => new Promise(() => {}); // the host never answers
    m.watching = false;
    const before = cx.spawned;
    for (let i = 0; i < 5; i++) {
      now += 2000;
      m.tick(cx);
    }
    assert.equal(cx.spawned - before, 3, "one reload, one heartbeat and one party refresh in flight, however many ticks pass");
    assert.ok(m.reloadJob, "the reload is still waiting");
    m.loadTranscript = async () => {
      m.items = [{ kind: "say", id: "late", parts: [], text: "late" }];
    }; // the host answers again
    now += 21000;
    m.tick(cx);
    assert.match(m.reloadFailure?.message ?? "", /did not return/, "the stuck reload is recorded");
    assert.ok(m.heartbeatSince && m.heartbeatSince >= now, "the stuck heartbeat is released and a fresh one starts");
    await settle();
    assert.equal(m.items[0]?.id, "late", "a fresh reload runs at once");
  } finally {
    Date.now = realNow;
    m.close();
  }
});

test("leaderboard: completions per companion and project, averages over known estimates, most first", async () => {
  const { leaderboard, completions } = await loadMod("leaderboard.js");
  const groups = [
    { character: "mina", project: "/a", count: 2, effort: [6, 2], impact: [4, 1] },
    { character: "mina", project: "/b", count: 1, effort: [0, 0], impact: [2, 1] },
    { character: "pepe", project: "/a", count: 1, effort: [1, 1], impact: [5, 1] },
    { character: "vera", project: "/b", count: 1, effort: [5, 1], impact: [5, 1] },
    { character: "", project: "/b", count: 1, effort: [5, 1], impact: [5, 1] },
  ];
  const rows = leaderboard(groups);
  assert.deepEqual(
    rows.map((r: any) => [r.character, r.completed, r.effort, r.impact]),
    [
      ["mina", 3, 3, 3],
      ["pepe", 1, 1, 5],
      ["vera", 1, 5, 5],
    ],
    "most completions first; ties go to the higher payoff",
  );
  assert.deepEqual(
    rows[0].projects.map((p: any) => [p.project, p.completed, p.effort, p.impact]),
    [
      ["/a", 2, 3, 4],
      ["/b", 1, null, 2],
    ],
    "unknown estimates leave the average out",
  );
  assert.deepEqual(completions({ completed: groups.slice(0, 1) }), groups.slice(0, 1), "the helper's summary wins");
  const cards = [
    { id: "x", state: "completed", project: "/p", effort: 3, impact: "unknown", author: "soleil", attempt: { character: "roxie" } },
    { id: "y", state: "completed", project: "/p", effort: 1, impact: 5, author: "soleil", attempt: {} },
    { id: "z", state: "open", project: "/p", author: "soleil" },
  ];
  assert.deepEqual(
    completions({ quests: cards }),
    [{ character: "roxie", project: "/p", count: 1, effort: [3, 1], impact: [0, 0] }],
    "an older helper: finished cards count for their finisher, never their author",
  );
});

test("a floating window folds to its title and unfolds to the size it had; the resize grip is a corner mark", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-fold-"));
  setup(home, { props: { hub: true, mode: "battlefield", tab: "tbhub" }, terminals: [] });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (tree: any, id: string) => find(tree, (e) => call(e, "id") === id)[0];
  let tree = renderSettled(m, cx);
  call(byId(tree, "battle-quests"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  const panel = m.battlePanels[0],
    height = panel.h;
  assert.equal(call(byId(tree, "battle-chat-panel-quests"), "h"), height);
  const grip = byId(tree, "battle-resize-panel-quests");
  assert.ok(grip && text(grip).join("") === "◢" && !text(tree).join(" ").includes("Resize"), "a corner mark, no words");
  call(byId(tree, "battle-collapse-panel-quests"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  assert.equal(panel.collapsed, true);
  assert.equal(
    call(byId(tree, "battle-chat-panel-quests"), "h"),
    call(byId(tree, "battle-title-panel-quests"), "h") + 4,
    "the title bar and its border alone",
  );
  assert.equal(byId(tree, "battle-body-quests"), undefined);
  assert.equal(byId(tree, "battle-resize-panel-quests"), undefined);
  assert.equal(panel.h, height, "the size waits");
  call(byId(tree, "battle-collapse-panel-quests"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  assert.equal(call(byId(tree, "battle-chat-panel-quests"), "h"), height, "back to the size it had");
  assert.ok(byId(tree, "battle-body-quests") && byId(tree, "battle-resize-panel-quests"));
  // A folded chat is out of view for its own Companion view: it neither marks replies seen nor polls its face.
  const { chatShown, setFolded } = await loadMod("news.js");
  assert.equal(chatShown({ tab: "tbhub", resourceKey: "floating-chat-9" }), true);
  setFolded("floating-chat-9", true);
  assert.equal(chatShown({ tab: "tbhub", resourceKey: "floating-chat-9" }), false);
  setFolded("floating-chat-9", false);
  assert.equal(chatShown({ tab: "tbhub", resourceKey: "floating-chat-9" }), true);
  m.close();
});

test("a chat window's title bar shows the companion's state, and news when it is folded", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-chip-"));
  const labels = {
    "companion.character": "soleil",
    "companion.agent": "claude",
    "companion.spawn": "s1",
    "companion.project": "/project",
    "companion.worktree": "/project",
  };
  setup(home, {
    props: { hub: true, mode: "battlefield", tab: "tbhub" },
    terminals: [{ address: "t7", state: "live", cwd: "/project", labels }],
    agents: [{ address: "t7", status: "working" }],
    focused: { tab: "tbhub" },
  });
  const state = (globalThis as any).__herdr;
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (tree: any, id: string) => find(tree, (e) => call(e, "id") === id)[0];
  let tree = renderSettled(m, cx);
  call(byId(tree, "battle-party"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  call(byId(tree, "party-t7"), "on_click")({}, cx);
  await settle();
  tree = renderSettled(m, cx);
  const key = m.battleChats[0].key;
  assert.equal(text(byId(tree, `battle-status-${key}`)).join(""), "Working");
  // folded, the chat sees nothing: a finish stays news, and the title bar says so
  call(byId(tree, `battle-collapse-${key}`), "on_click")({}, cx);
  state.agents[0].status = "done";
  const statusDir = join(home, ".local/state/waifu/status");
  mkdirSync(statusDir, { recursive: true });
  writeFileSync(join(statusDir, "t7.json"), JSON.stringify({ status: "done", ts: 100, spawn: "s1" }));
  const realNow = Date.now;
  let now = realNow();
  Date.now = () => now;
  try {
    now += 2000;
    await m.refreshParty(cx);
  } finally {
    Date.now = realNow;
  } // past the status poll's cache
  tree = renderSettled(m, cx);
  assert.equal(text(byId(tree, `battle-status-${key}`)).join(""), "✦ New reply");
  m.close();
});

test("the Hub's leaderboard panel lists companions and drills down into their projects", async () => {
  const home = mkdtempSync(join(tmpdir(), "leaderboard-"));
  setup(home, { props: { hub: true, mode: "battlefield", tab: "tbhub" }, terminals: [] });
  const state = (globalThis as any).__herdr;
  state.shared["companion.quest-board"] = {
    quests: [],
    preferences: {},
    completed: [
      { character: "mina", project: "/repo/alpha", count: 1, effort: [2, 1], impact: [4, 1] },
      { character: "mina", project: "/repo/beta", count: 1, effort: [4, 1], impact: [2, 1] },
      { character: "pepe", project: "/repo/alpha", count: 1, effort: [1, 1], impact: [5, 1] },
    ],
  };
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (tree: any, id: string) => find(tree, (e) => call(e, "id") === id)[0];
  let tree = renderSettled(m, cx);
  assert.equal(byId(tree, "battle-count-leaderboard"), undefined, "no count on the Leaderboard button");
  call(byId(tree, "battle-leaderboard"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  const body = byId(tree, "battle-body-leaderboard");
  assert.ok(body, "the panel opens");
  assert.deepEqual(
    find(body, (e) => /^leaderboard-row-/.test(call(e, "id") ?? "")).map((e) => call(e, "id")),
    ["leaderboard-row-mina", "leaderboard-row-pepe"],
    "most completions first",
  );
  assert.equal(text(byId(body, "leaderboard-count-mina")).join(""), "2");
  assert.ok(
    text(byId(body, "leaderboard-effort-mina")).join(" ").includes("3.0") &&
      text(byId(body, "leaderboard-impact-mina")).join(" ").includes("3.0"),
  );
  assert.equal(find(body, (e) => /^leaderboard-project-/.test(call(e, "id") ?? "")).length, 0, "projects folded by default");
  call(byId(body, "leaderboard-row-mina"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  const projects = find(byId(tree, "battle-body-leaderboard"), (e) => /^leaderboard-project-mina-/.test(call(e, "id") ?? ""));
  assert.deepEqual(
    projects.map((e) => call(e, "id")),
    ["leaderboard-project-mina-0", "leaderboard-project-mina-1"],
  );
  assert.ok(call(byId(tree, "leaderboard-row-mina"), "track_focus"), "rows take keyboard focus");
  assert.ok(text(projects[0]).join(" ").includes("alpha") && text(projects[0]).join(" ").includes("1 quest"));
  m.close();
});

test("the Hub walks and a chat polls its face only while someone can see them", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-watched-"));
  const labels = {
    "companion.character": "soleil",
    "companion.agent": "claude",
    "companion.spawn": "s1",
    "companion.project": "/project",
    "companion.worktree": "/project",
  };
  setup(home, {
    props: { hub: true, mode: "battlefield", tab: "tbhub" },
    terminals: [{ address: "t7", state: "live", cwd: "/project", labels }],
    agents: [{ address: "t7", status: "working" }],
    focused: { tab: "tbhub" },
  });
  const state = (globalThis as any).__herdr;
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  renderSettled(m, cx);
  const scene = timers.find((t) => t.ms === 80 && !t.cancelled)!;
  // Every watched scene frame redraws the Hub; an unwatched one draws nothing (and walks nobody: the gate is in front of both).
  const frames = (n: number) => {
    const before = cx.notified;
    for (let i = 0; i < n; i++) scene.fn(cx);
    return cx.notified - before;
  };
  assert.equal(frames(5), 5, "watched: each frame redraws");
  state.focused = { tab: "elsewhere" };
  assert.equal(frames(5), 0, "nobody on the Hub tab: nothing redraws");
  state.focused = { tab: "tbhub" };
  state.window = { active: false };
  assert.equal(frames(5), 0, "Herdr in the background: nothing redraws");
  state.window = { active: true };
  assert.equal(frames(2), 2, "watched again: the frames resume");
  m.close();
  // a chat's half-second face poll
  setup(home, {
    props: { mode: "chat", terminal: "t7", character: "soleil", spawn: "s1", tab: "tb1" },
    terminals: [{ address: "t7", state: "live", status: "working", labels }],
    agents: [{ address: "t7", status: "working" }],
    focused: { tab: "other" },
  });
  const chat = new Mod(),
    ctx = fakeCx();
  chat.init({}, ctx.cx);
  await ctx.settle();
  const face = ctx.timers.find((t) => t.ms === 500 && !t.cancelled)!;
  let polls = 0;
  chat.refreshPortrait = () => {
    polls++;
  };
  face.fn(ctx.cx);
  assert.equal(polls, 0, "hidden: the face is not polled");
  (globalThis as any).__herdr.focused = { tab: "tb1" };
  face.fn(ctx.cx);
  assert.equal(polls, 1, "shown: it is");
  chat.close();
});

test("news: a finished companion shows a new reply until a chat for it is open on the shown tab", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-news-"));
  const labels = {
    "companion.character": "soleil",
    "companion.agent": "claude",
    "companion.spawn": "s1",
    "companion.project": "/project",
    "companion.worktree": "/project",
  };
  setup(home, {
    props: { hub: true, mode: "battlefield", tab: "tbhub" },
    terminals: [{ address: "t7", state: "live", status: "done", cwd: "/project", labels }],
    agents: [{ address: "t7", status: "done" }],
    focused: { tab: "tbhub" },
  });
  const statusDir = join(home, ".local/state/waifu/status");
  mkdirSync(statusDir, { recursive: true });
  const finished = (ts: number) => writeFileSync(join(statusDir, "t7.json"), JSON.stringify({ status: "done", ts, spawn: "s1" }));
  finished(100);
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  await m.refreshParty(cx);
  const labelText = () => text(renderSettled(m, cx)).join(" ");
  assert.ok(labelText().includes("✦ New reply"), "an unseen finish is news");
  assert.equal(m.partyMembers()[0].news, true);
  const hidden = new Mod();
  hidden.init({ floating: true, terminal: "t7", spawn: "s1", character: "soleil", mode: "chat", tab: "elsewhere" }, cx);
  await settle();
  assert.ok(labelText().includes("✦ New reply"), "a chat on a tab that is not shown is not looking");
  const shown = new Mod();
  shown.init({ floating: true, terminal: "t7", spawn: "s1", character: "soleil", mode: "chat", tab: "tbhub" }, cx);
  await settle();
  assert.ok(!labelText().includes("New reply") && labelText().includes("Finished"), "a chat on the shown tab marks it seen");
  assert.deepEqual(
    JSON.parse(readFileSync(join(home, ".config/waifu/seen.json"), "utf8")),
    { t7: { spawn: "s1", ts: 100 } },
    "and remembers it across restarts",
  );
  shown.close();
  finished(200);
  const realNow = Date.now;
  let now = realNow();
  Date.now = () => now;
  try {
    now += 2000;
    await m.refreshParty(cx);
    assert.ok(labelText().includes("✦ New reply"), "a later finish is news again");
    // The hidden chat reloads the newer status while its tab is not shown: no mark yet.
    await hidden.loadTranscript(cx, false);
    assert.ok(labelText().includes("✦ New reply"), "a chat on a hidden tab does not see it");
    // Its tab is shown later: the next tick marks the reply seen without any file changing.
    (globalThis as any).__herdr.focused = { tab: "elsewhere" };
    hidden.tick(cx);
    assert.ok(!labelText().includes("New reply"), "switching to the open chat's tab counts as looking");
  } finally {
    Date.now = realNow;
  }
  hidden.close();
  m.close();
});

test("Party uses one anchored rename popover, dismisses outside or Escape, and saves with Enter", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-rename-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        cwd: "/project/wt",
        labels: {
          "companion.character": "mina",
          "companion.agent": "codex",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/wt",
        },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => call(e, "id") === id)[0];
  call(byId("battle-party"), "on_click")({}, cx);
  const open = () => call(byId("worktree-rename-/project/wt"), "on_click")({}, cx);
  open();
  assert.equal(m.worktreeEditor.inline, true);
  assert.ok(byId("party-rename-editor-/project/wt"));
  assert.equal(call(byId("battle-rename-popover-/project/wt"), "open"), false, "Hub does not open a second copy");
  assert.equal(byId("worktree-editor"), undefined, "no large rename panel");
  assert.equal(
    m.battlePanels.some((p: any) => p.kind === "worktree"),
    false,
  );
  m.worktreeText.set_value("Discard me");
  call(byId("party-rename-popover-/project/wt"), "on_open_change")(false, cx);
  assert.equal(m.worktreeEditor, null);
  open();
  assert.equal(m.worktreeText.value(), "wt");
  call(byId("party-rename-editor-/project/wt"), "on_key_down")({ key: "space" }, cx);
  assert.equal(m.worktreeText.value(), "wt-", "space types a dash");
  assert.equal(m.worktreeEditor?.inline, true, "and the editor stays open");
  m.worktreeText.set_value("wt- ");
  m.worktreeText.fire("change", cx);
  assert.equal(m.worktreeText.value(), "wt-", "a space the host types after the dash is dropped, not doubled");
  m.worktreeText.set_value("wt-my new name");
  m.worktreeText.fire("change", cx);
  assert.equal(m.worktreeText.value(), "wt-my-new-name", "pasted spaces become dashes");
  m.worktreeEditor.name = "Old name";
  m.worktreeText.set_value("Old name");
  m.worktreeTyped = "Old name";
  m.worktreeText.set_value("Old namex");
  m.worktreeText.fire("change", cx);
  assert.equal(m.worktreeText.value(), "Old namex", "an older name keeps its spaces while other letters are typed");
  call(byId("party-rename-editor-/project/wt"), "on_key_down")({ key: "escape" }, cx);
  assert.equal(m.worktreeEditor, null);
  open();
  m.worktreeText.set_value("Useful-name");
  const state = (globalThis as any).__herdr;
  state.shared["companion.workspaces"] = [{ terminal: "t7", spawn: "s1", project: "/project", worktree: "/project/wt", name: "wt" }];
  state.execResult = { code: 0, stdout: JSON.stringify({ path: "/project/wt", name: "Useful-name" }), stderr: "" };
  m.worktreeText.fire("submit", cx);
  await settle();
  assert.equal(m.worktreeEditor, null);
  assert.equal(state.shared["companion.workspaces"][0].name, "Useful-name");
  assert.deepEqual(state.execCalls.at(-1)[1], ["rename", "t7", "s1", "Useful-name"]);
  m.close();
});

test("Party portrait uses the event context and opens or focuses the same chat above other panels", async () => {
  const home = mkdtempSync(join(tmpdir(), "party-chat-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        cwd: "/project",
        labels: { "companion.character": "mina", "companion.agent": "codex", "companion.spawn": "s1" },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (id: string) => find(renderSettled(m, cx), (e) => call(e, "id") === id)[0];
  call(byId("battle-party"), "on_click")({}, cx);
  // Native render contexts cannot create retained entities after render returns.
  const renderCx = {
    ...cx,
    new() {
      throw Error("Expired render context");
    },
  };
  const portrait = () => find(m.partyHud(renderCx, { expanded: true }), (e) => call(e, "id") === "party-portrait-t7")[0];
  call(portrait(), "on_click")({}, cx);
  assert.equal(m.battleChats.length, 1);
  const chat = m.battleChats[0],
    party = m.battlePanels.find((p: any) => p.kind === "party");
  let focused = 0;
  chat.view.view.input.focus = () => focused++;
  const focusLater = () =>
    timers
      .filter((t) => t.ms === 16 && !t.cancelled)
      .at(-1)!
      .fn(cx);
  focusLater();
  assert.equal(focused, 1);
  assert.ok(chat.z > party.z);
  chat.view.view.input.set_value("Keep this draft");
  party.z = ++m.battleZ;
  call(portrait(), "on_click")({}, cx);
  focusLater();
  assert.equal(m.battleChats.length, 1);
  assert.equal(m.battleChats[0], chat);
  assert.equal(chat.view.view.input.value(), "Keep this draft");
  assert.ok(chat.z > party.z);
  assert.equal(focused, 2);
  call(portrait(), "on_click")({}, cx);
  party.z = ++m.battleZ;
  focusLater();
  assert.equal(focused, 2, "a later panel click keeps keyboard focus");
  call(portrait(), "on_click")({}, cx);
  call(byId(`battle-close-${chat.key}`), "on_click")({}, cx);
  focusLater();
  assert.equal(focused, 2, "closing a chat cancels its deferred focus");
  m.close();
});

test("scenery placement respects authored anchors and mirrored opaque bounds", async () => {
  const { placeScenery, BIOMES, islandPlan } = await loadMod("islands.js");
  const asset = { width: 100, height: 80, anchor: [30, 70], bounds: [10, 15, 60, 50] };
  const normal = placeScenery(asset, 200, 300, 2, false),
    mirror = placeScenery(asset, 200, 300, 2, true);
  assert.equal(normal.footX, 200);
  assert.equal(normal.footY, 300);
  assert.equal(mirror.footX, 200);
  assert.equal(mirror.footY, 300);
  assert.deepEqual(normal.bounds, { x: 160, y: 190, w: 120, h: 100 });
  assert.deepEqual(mirror.bounds, { x: 122, y: 190, w: 120, h: 100 });
  for (const biome of BIOMES)
    for (const a of [...biome.flora, ...biome.fauna]) {
      const [x, y, w, h] = a.bounds;
      assert.ok(w > 0 && h > 0 && x >= 0 && y >= 0 && x + w <= a.width && y + h <= a.height);
      assert.ok(a.anchor[0] >= 0 && a.anchor[0] <= a.width && a.anchor[1] >= 0 && a.anchor[1] <= a.height);
    }
  const plan = islandPlan({ project: "/lush", r: 300, camps: [{ x: 300, y: 300, r: 140 }] }, BIOMES[0]);
  assert.ok(plan.decorations.some((d: any) => d.role === "feature"));
  assert.ok(plan.decorations.some((d: any) => d.layer === "foreground"));
  const features = plan.decorations.filter((d: any) => d.role === "feature");
  assert.equal(new Set(features.map((d: any) => d.cluster)).size, features.length);
  assert.ok(plan.decorations.every((d: any, i: number, a: any[]) => !i || d.footY >= a[i - 1].footY));
});

test("habitats establish a few dominant features, use biome-specific growth, and prepare incrementally", async () => {
  const { islandPlan, islandPlanSteps, islandBase, BIOMES, BIOME_HABITATS, habitatOffset } = await loadMod("islands.js");
  const { advanceIslandPlans } = await loadMod("battlefield.js");
  const terrain = { project: "/habitat", r: 350, camps: [{ path: "/habitat/wt", x: 350, y: 350, r: 140 }] };
  const crystal = BIOMES.find((b: any) => b.id === "crystal_cavern"),
    desert = BIOMES.find((b: any) => b.id === "desert");
  const plan = islandPlan(terrain, crystal),
    dry = islandPlan(terrain, desert);
  assert.ok(plan.clusters.length >= 2 && plan.clusters.length <= 6);
  assert.ok(dry.clusters.length >= 2 && dry.clusters.length <= 6);
  assert.equal(plan.habitat, "vein");
  assert.equal(dry.habitat, "sparse");
  const focal = plan.decorations.filter((d: any) => d.zone === "cluster" && d.role === "feature");
  assert.equal(focal.length, plan.clusters.length);
  assert.ok(focal.every((d: any) => BIOME_HABITATS.crystal_cavern.focal.test(d.asset)));
  const detail = plan.decorations.filter((d: any) => d.role === "ground");
  assert.ok(
    Math.max(...focal.map((d: any) => Math.max(d.bounds.w, d.bounds.h))) >
      Math.max(...detail.map((d: any) => Math.max(d.bounds.w, d.bounds.h))) * 2,
  );
  assert.ok(plan.targets.cluster > plan.targets.edge + plan.targets.isolated);
  assert.ok(
    dry.targets.cluster + dry.targets.edge + dry.targets.isolated < plan.targets.cluster + plan.targets.edge + plan.targets.isolated,
  );
  assert.notDeepEqual(
    habitatOffset("vein", () => 0.75, 0),
    habitatOffset("sparse", () => 0.75, 0),
  );
  const entry = { plan: islandBase(terrain), job: islandPlanSteps(terrain, crystal) },
    owner = { battleIslandPlans: new Map([["/habitat", entry]]) };
  assert.equal(entry.plan.decorations.length, 0);
  advanceIslandPlans(owner);
  assert.ok(entry.job, "one frame does not run the entire placement search");
  for (let i = 0; i < 60 && entry.job; i++) advanceIslandPlans(owner);
  assert.equal(entry.job, null);
  assert.deepEqual(entry.plan, plan);
});

test("Interstice scenery stays fixed when the world expands and has no input targets", async () => {
  const { intersticeFrame, intersticeArt, abyss } = await loadMod("interstice.js");
  const camera = { x: 0, y: 0, zoom: 1 },
    viewport = { width: 960, height: 960 };
  const small = intersticeFrame(camera, viewport),
    large = intersticeFrame(camera, { width: 1440, height: 1440 });
  assert.deepEqual(intersticeFrame(camera, viewport), small);
  for (let i = 0; i < small.length; i++)
    for (const feature of small[i].features) assert.ok(large[i].features.some((f: any) => JSON.stringify(f) === JSON.stringify(feature)));
  assert.ok(small[0].features.length > 0 && small[1].features.length > 0);
  const targets = find(abyss(960, 960), (e) => e.calls?.some(([name]: any) => name.startsWith("on_") || name === "tab_stop"));
  assert.equal(targets.length, 0);
  const art = intersticeArt(small, viewport, [], camera);
  assert.equal(find(art, (e) => e.calls?.some(([name]: any) => name.startsWith("on_") || name === "tab_stop")).length, 0);
  assert.ok(
    find(art, (e) => e.kind === "path").every((e) => /^#[0-9a-f]{8}$/.test(e.arg.color) && parseInt(e.arg.color.slice(-2), 16) < 170),
    "native paths carry low contrast in fill alpha",
  );
});

test("scenery contact shadows follow ground anchors rather than canvas bounds", async () => {
  const { sceneryContact } = await loadMod("islands.js");
  const d = { asset: "tree.png", role: "feature", footX: 120, footY: 240, bounds: { x: 20, y: 80, w: 140, h: 170 } };
  const contact = sceneryContact(d);
  assert.ok(Math.abs(contact.x + contact.w / 2 - d.footX) <= 0.5);
  assert.equal(contact.y + contact.h / 2, d.footY);
  assert.equal(contact.h, 4);
  assert.ok(contact.patch.w > contact.w);
  assert.deepEqual(sceneryContact({ ...d, bounds: { ...d.bounds, y: 70, h: 180 } }), contact);
  const padded = sceneryContact({ ...d, bounds: { ...d.bounds, h: 150 } });
  assert.equal(padded.y + padded.h / 2, d.footY);
  assert.equal(sceneryContact({ ...d, attachment: "ceiling" }), null);
  const specified = sceneryContact({ ...d, shadow: { enabled: true, ellipse_width: 46, ellipse_height: 6 } });
  assert.equal(specified.w, 46);
  assert.equal(specified.h, 6);
  assert.equal(specified.x + specified.w / 2, d.footX);
  const grass = sceneryContact({ ...d, role: "ground", asset: "grass.png" });
  assert.equal(grass.h, 2);
  assert.equal(grass.patch, null);
});

test("foliage uses ground anchors for island containment and allows canopy overhang", async () => {
  const { sceneryFitsTerrain, placeScenery, BIOMES, islandPlan } = await loadMod("islands.js");
  const terrain = { project: "/overhang", r: 300, camps: [] };
  const asset = { width: 160, height: 160, anchor: [80, 159], bounds: [0, 0, 160, 160] };
  const overhang = placeScenery(asset, 560, 300, 1, false);
  assert.ok(overhang.bounds.x + overhang.bounds.w > 600);
  assert.equal(sceneryFitsTerrain(overhang, terrain), true);
  assert.equal(sceneryFitsTerrain(placeScenery(asset, 590, 300, 1, false), terrain), false);
  assert.equal(sceneryFitsTerrain(overhang, { ...terrain, camps: [{ x: 530, y: 270, r: 40 }] }), false);
  for (const biome of BIOMES) {
    assert.ok(biome.flora.every((a: any) => a.attachment && a.shadow));
    const plan = islandPlan(terrain, biome);
    assert.ok(plan.decorations.every((d: any) => d.attachment !== "ceiling"));
    assert.ok(plan.decorations.every((d: any) => Math.hypot(d.footX - 300, d.footY - 300) <= 276));
  }
});

test("ground has biome-specific materials without foliage and stays outside label envelopes", async () => {
  const { groundPlan, groundBounds, GROUND_PROFILES } = await loadMod("ground.js");
  const { BIOMES } = await loadMod("islands.js");
  const terrain = { project: "/terrain-preview", r: 300, camps: [{ path: "/terrain-preview/main", x: 300, y: 300, r: 140 }] };
  const rgb = (color: string) => [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
  const luminance = (color: string) =>
    rgb(color)
      .map((v) => {
        const c = v / 255;
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      })
      .reduce((n, c, i) => n + c * [0.2126, 0.7152, 0.0722][i], 0);
  for (const biome of BIOMES) {
    assert.ok(GROUND_PROFILES[biome.id]);
    const plan = groundPlan(terrain, biome),
      polygons = plan.layers.flatMap((l: any) => l.polygons);
    assert.deepEqual(plan, groundPlan({ ...terrain, decorations: [] }, biome), "foliage visibility does not change terrain");
    assert.ok(plan.features.length > 0, biome.id);
    assert.ok(polygons.length >= 20, biome.id);
    for (const layer of plan.layers) {
      const a = luminance(layer.color),
        b = luminance(biome.ground);
      assert.ok((Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05) < 1.4, `${biome.id}: ground detail contrast`);
      for (const poly of layer.polygons) {
        for (const [x, y] of poly) assert.ok(Math.hypot(x - 300, y - 300) <= 274.5);
        const box = groundBounds(poly),
          c = terrain.camps[0];
        // Conservative reach of labels for any character position in this camp.
        const nearX = Math.max(box.x - 56, Math.min(c.x, box.x + box.w + 56));
        const nearY = Math.max(box.y - 84, Math.min(c.y, box.y + box.h));
        assert.ok(Math.hypot(nearX - c.x, nearY - c.y) >= c.r + 8);
      }
    }
  }
  const patterns = ["forest", "desert", "crystal_cavern"].map((id) => {
    const b = BIOMES.find((b: any) => b.id === id);
    return groundPlan(terrain, b);
  });
  assert.deepEqual(
    patterns.map((p) => p.marks),
    ["grass", "ripples", "veins"],
  );
  assert.equal(new Set(patterns.map((p) => p.pattern)).size, 3);
  for (const id of ["forest", "desert", "crystal_cavern"]) {
    const biome = BIOMES.find((b: any) => b.id === id),
      r = Math.sqrt(90 ** 2 + 70 ** 2) + 128;
    const compact = { project: `/demo/${biome.name}`, r, camps: [{ x: r, y: r, r: r - 128 }] };
    const plan = groundPlan(compact, biome);
    assert.ok(
      plan.features.some((f: any) => f.x < r * 0.5 && f.y > r * 0.6),
      `${id}: material beside the camp`,
    );
    assert.ok(
      plan.features.some((f: any) => f.x > r * 1.5 && f.y > r * 0.6),
      `${id}: material on both sides`,
    );
  }
});

test("ground paths are cached and have no input handlers", async () => {
  const { groundPlan, groundArt, prepareGround } = await loadMod("ground.js");
  const { BIOMES } = await loadMod("islands.js");
  const terrain = { project: "/ground", r: 300, camps: [] },
    plan = groundPlan(terrain, BIOMES[0]);
  prepareGround(plan);
  const first = groundArt(terrain, plan),
    second = groundArt(terrain, plan);
  const paths = find(first, (e) => e.kind === "path"),
    again = find(second, (e) => e.kind === "path");
  assert.equal(paths.length, 4);
  assert.ok(paths[0].arg.path === again[0].arg.path, "native geometry is reused across frames");
  assert.equal(find(first, (e) => e.calls?.some(([k]: any) => k.startsWith("on_") || k === "tab_stop")).length, 0);
});

test("camera depth responds to pan on both axes and interpolates zoom independently", async () => {
  const { depthTransform, worldPoint, screenPoint, zoomCamera, fitCamera } = await loadMod("camera.js");
  const camera = { x: 100, y: 200, zoom: 1 };
  assert.deepEqual(depthTransform(camera, 0.08), { x: -8, y: -16, scale: 1 });
  assert.deepEqual(depthTransform(camera, 0.2), { x: -20, y: -40, scale: 1 });
  assert.deepEqual(depthTransform({ ...camera, zoom: 2 }, 0.2), { x: -20, y: -40, scale: 1.2 });
  assert.deepEqual(depthTransform({ ...camera, zoom: 2 }, 0.08, true), { x: 0, y: 0, scale: 1 });
  const anchor = { x: 230, y: 115 },
    world = screenPoint(anchor, camera),
    zoomed = zoomCamera(camera, 1.6, anchor);
  assert.deepEqual(worldPoint(world, zoomed), anchor, "zoom holds the point under the pointer");
  assert.equal(zoomCamera(camera, 100, anchor).zoom, 2);
  assert.equal(zoomCamera(camera, 0, anchor).zoom, 0.18);
  const fit = fitCamera({ width: 1500, height: 2000 }, { width: 1000, height: 800 });
  const first = worldPoint({ x: 0, y: 0 }, fit),
    last = worldPoint({ x: 1500, y: 2000 }, fit);
  assert.ok(first.x >= 35 && first.y >= 35 && last.x <= 965 && last.y <= 765);
});

test("depth fields cover negative and remote camera positions without texture edges; reduced motion freezes drift", async () => {
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const { intersticeFrame, intersticeArt, ambientOffset, abyss } = await loadMod("interstice.js");
  const viewport = { width: 1500, height: 900 };
  for (const camera of [
    { x: -600, y: -900, zoom: 0.18 },
    { x: 30000, y: 40000, zoom: 2 },
    { x: 0, y: 0, zoom: 1 },
  ]) {
    const frame = intersticeFrame(camera, viewport);
    assert.deepEqual(frame, intersticeFrame(camera, viewport));
    assert.ok(frame.flatMap((l: any) => l.features).length < 30, "sparse visible detail budget");
    const base = abyss(viewport.width, viewport.height);
    assert.equal(call(base, "w"), 1500);
    assert.equal(call(base, "h"), 900);
    const art = intersticeArt(frame, viewport, [], camera);
    assert.equal(call(art, "w"), 1500);
    assert.equal(call(art, "h"), 900);
  }
  const a = intersticeFrame({ x: 0, y: 0, zoom: 1 }, viewport, 0, true);
  const b = intersticeFrame({ x: 500, y: 800, zoom: 2 }, viewport, 120, true);
  assert.deepEqual(a, b, "reduced mode keeps all background depths stationary");
  assert.deepEqual(ambientOffset({ drift: true, phase: 0 }, 120, true), { x: 0, y: 0 });
  assert.notDeepEqual(ambientOffset({ drift: true, phase: 0 }, 120), ambientOffset({ drift: true, phase: 0 }, 0));
});

test("Hub camera input preserves zoomed sprite dragging and leaves floating chat dimensions alone", async () => {
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const home = mkdtempSync(join(tmpdir(), "hub-camera-"));
  setup(home, { props: { hub: true, mode: "battlefield" } });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.zoom = () => 1.5;
  const byId = (id: string) => find(renderSettled(m, cx), (e) => call(e, "id") === id)[0];
  const args = (el: any, name: string) => el.calls.find(([n]: any) => n === name)?.[1];
  call(byId("battlefield-scroll"), "on_scroll_wheel")({ delta: { x: -150, y: -75 }, modifiers: {} }, cx);
  assert.equal(m.battleCamera.x, 84);
  assert.equal(m.battleCamera.y, 34);
  const before = { ...m.battleCamera };
  call(byId("battlefield-scroll"), "on_scroll_wheel")(
    { delta: { x: 0, y: 150 }, local_position: { x: 300, y: 300 }, modifiers: { control: true } },
    cx,
  );
  assert.ok(m.battleCamera.zoom > before.zoom);
  const { screenPoint } = await loadMod("camera.js");
  const start = screenPoint({ x: 200, y: 200 }, before),
    end = screenPoint({ x: 200, y: 200 }, m.battleCamera);
  assert.ok(Math.abs(start.x - end.x) < 1e-8 && Math.abs(start.y - end.y) < 1e-8);
  m.battleCamera = { x: -16, y: -16, zoom: 0.5 };
  const key = "t7:s1";
  byId(`actor-${key}`);
  const walker = m.battleWalkers.get(key);
  walker.x = walker.width / 2 - 56;
  walker.y = walker.height / 2 - 36;
  const x = walker.x;
  args(byId(`actor-${key}`), "on_mouse_down")[1]({ position: { x: 200, y: 200 }, local_position: { x: 8, y: 8 } }, cx);
  call(byId("battlefield-scroll"), "on_mouse_move")({ position: { x: 215, y: 200 } }, cx);
  assert.ok(Math.abs(walker.x - x - 20) < 1e-6, "15 device pixels at UI 1.5 and world .5 are 20 world pixels");
  args(byId("battlefield-scroll"), "on_mouse_up")[1]({}, cx);
  assert.equal(m.battleSpriteDrag, null);
  m.battleSuppressClick = null;
  call(byId(`actor-${key}`), "on_click")({}, cx);
  assert.equal(m.battleChats.length, 1);
  assert.equal(m.battleChats[0].w, 620);
  call(byId("battle-settings"), "on_click")({}, cx);
  call(byId("battle-reduced-motion"), "on_click")({}, cx);
  assert.equal((globalThis as any).__herdr.shared["companion.interstice.reduced-motion"], true);
  assert.ok(text(byId("battle-reduced-motion")).includes("Scene motion: reduced"));
  m.dispose();
});

test("a free-text question (Codex's request_user_input without options) takes a typed answer", async () => {
  const home = mkdtempSync(join(tmpdir(), "companion-home-"));
  setup(home, { agents: [{ address: "t7", status: "working" }] });
  const state = join(home, ".local/state/waifu");
  mkdirSync(join(state, "asks"), { recursive: true });
  writeFileSync(
    join(state, "asks/t7.json"),
    JSON.stringify({
      id: "codex-call_1-1",
      ts: 1,
      spawn: "s1",
      tool: "request_user_input",
      summary: "What should I call you?",
      canAlways: false,
      questions: [{ question: "What should I call you?", options: [] }],
    }),
  );
  const Mod = await loadMod();
  const m = new Mod();
  const { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  const all = text(tree).join("");
  assert.ok(all.includes("What should I call you?") && all.includes("Type your answer"), all.slice(0, 300));
  assert.ok(!all.includes("Choose an option"), "no option menu for a free-text question");
  m.choiceText.set_value("Sascha");
  const btn = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "choice-confirm"))[0];
  btn.calls.find(([k]: any) => k === "on_click")[1][0]({}, { ...cx, stop_propagation() {} });
  await settle();
  assert.deepEqual(JSON.parse(readFileSync(join(state, "answers/codex-call_1-1.json"), "utf8")), {
    answer: { answers: { "What should I call you?": "Sascha" } },
  });
});

test("mail ignores old, duplicate, unknown and recycled sessions, and bounds broadcast bursts", async () => {
  const { mailState, receiveMail, advanceMail, MAIL } = await loadMod("mail.js");
  const from = { terminal: "t1", spawn: "sun", character: "soleil" },
    to = { terminal: "t2", spawn: "jade", character: "mina" };
  const members = [from, to],
    event = { id: "one", ts: 1100, from, to },
    state = mailState(1000);
  receiveMail(
    state,
    [
      { ...event, id: "old", ts: 999 },
      { ...event, id: "human", from: null },
      { ...event, id: "self", to: from },
      { ...event, id: "reused", from: { ...from, spawn: "other" } },
      { ...event, id: "wrong-face", to: { ...to, character: "miso" } },
      event,
      event,
    ],
    members,
    1200,
  );
  assert.deepEqual(
    state.pending.map((e: any) => e.id),
    ["one"],
  );
  receiveMail(state, [event], members, 1200);
  assert.equal(state.pending.length, 1);
  const restarted = mailState(1201);
  receiveMail(restarted, [event], members, 1300);
  assert.equal(restarted.pending.length, 0);
  receiveMail(
    state,
    Array.from({ length: 100 }, (_, i) => ({ ...event, id: `burst-${i}` })),
    members,
    1300,
  );
  assert.equal(state.pending.length, MAIL.queued);
  const anchor = (e: any) => ({ x: e.terminal === "t1" ? 10 : 300, y: 100, w: 32, h: 40, color: "#ffffff" });
  advanceMail(state, anchor, 1300);
  assert.equal(state.active.length, MAIL.active);
  assert.ok(state.active[1].at > state.active[0].at, "broadcast envelopes leave in a short stagger");
  advanceMail(state, anchor, 20000);
  assert.equal(state.active.length, 0);
  assert.equal(state.pending.length, 0);
});

test("mail follows an arc to a moving recipient, glows at both ends, then expires", async () => {
  const { mailState, receiveMail, advanceMail, mailFrame, MAIL } = await loadMod("mail.js");
  const from = { terminal: "t1", spawn: "sun", character: "soleil" },
    to = { terminal: "t2", spawn: "jade", character: "mina" };
  const state = mailState(1000);
  let targetX = 400;
  const anchor = (e: any) => ({ x: e.terminal === "t1" ? 0 : targetX, y: 100, w: 32, h: 40, color: "#abcdef" });
  receiveMail(state, [{ id: "one", ts: 1100, from, to }], [from, to], 1200);
  advanceMail(state, anchor, 1200);
  const flight = state.active[0],
    arrival = flight.at + MAIL.launch + flight.duration;
  let frame = mailFrame(state, anchor, 1200);
  assert.equal(frame.letters[0].x, 0);
  assert.equal(frame.glows[0].key, "t1:sun");
  const mid = flight.at + MAIL.launch + flight.duration / 2;
  frame = mailFrame(state, anchor, mid);
  assert.equal(frame.letters[0].x, 200);
  assert.ok(frame.letters[0].y < 100);
  targetX = 450;
  assert.equal(mailFrame(state, anchor, mid).letters[0].x, 225, "arrival follows the walking receiver");
  frame = mailFrame(state, anchor, arrival);
  assert.equal(frame.letters.length, 0);
  assert.equal(frame.glows[0].key, "t2:jade");
  assert.equal(frame.glows[0].strength, 1);
  assert.equal(mailFrame(state, anchor, mid, true).letters[0].x, 450, "reduced motion stays at an endpoint");
  advanceMail(state, anchor, arrival + MAIL.glow);
  assert.deepEqual(mailFrame(state, anchor, arrival + MAIL.glow), { letters: [], glows: [] });
});

test("Hub mail watches one feed with chats closed, pauses when hidden, and stops its FX timer", async () => {
  const home = mkdtempSync(join(tmpdir(), "hub-mail-"));
  const from = { terminal: "t1", spawn: "sun", character: "soleil" },
    to = { terminal: "t2", spawn: "jade", character: "mina" };
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [from, to].map((m) => ({
      address: m.terminal,
      state: "live",
      cwd: "/project",
      labels: { "companion.character": m.character, "companion.spawn": m.spawn, "companion.agent": "codex" },
    })),
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  m.battleScene.view.render(cx);
  const layer = m.battleMailView.view;
  assert.equal(m.battleChats.length, 0);
  assert.equal(
    timers.some((t) => t.ms === 33),
    false,
    "no idle animation timer",
  );
  const dir = join(home, ".local/state/waifu/relays");
  mkdirSync(dir, { recursive: true });
  const events = [{ id: "live", ts: Date.now(), from, to }];
  writeFileSync(join(dir, "events.json"), JSON.stringify(events));
  await layer.refresh(cx);
  assert.equal(layer.state.active.length, 1);
  let timer = timers.find((t) => t.ms === 33 && !t.cancelled)!;
  assert.ok(timer);
  assert.ok(find(layer.render(), (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "mail-letter-live")).length);
  assert.equal(
    find(layer.render(), (e) => e.calls?.some(([k]: any) => k.startsWith("on_"))).length,
    0,
    "letter and glow cannot intercept input",
  );
  await layer.refresh(cx);
  assert.equal(layer.state.active.length, 1, "same feed is not replayed");
  const live = (globalThis as any).__herdr;
  live.window = { active: false };
  timer.fn(cx);
  assert.equal(layer.state.active.length, 0);
  assert.equal(timer.cancelled, true, "hidden Hub cancels letter animation");
  writeFileSync(join(dir, "events.json"), JSON.stringify([{ ...events[0], id: "hidden" }]));
  await layer.refresh(cx);
  assert.equal(layer.lastText, null, "hidden Hub does not read the feed");
  live.window = { active: true };
  await layer.refresh(cx);
  assert.equal(layer.state.active.length, 0, "hidden deliveries do not replay");
  writeFileSync(join(dir, "events.json"), JSON.stringify([{ ...events[0], id: "new-visible", ts: Date.now() + 1 }]));
  await layer.refresh(cx);
  assert.equal(layer.state.active.length, 1);
  timer = timers.find((t) => t.ms === 33 && !t.cancelled)!;
  (globalThis as any).__herdr.terminals.pop();
  m.battleScene.view.render(cx);
  timer.fn(cx);
  assert.equal(layer.state.active.length, 0);
  assert.equal(timer.cancelled, true);
  assert.equal((globalThis as any).__herdr.hc.length, 0, "visual effects do not send messages");
  m.close();
  assert.equal(layer.closed, true);
  assert.ok(timers.filter((t) => t.ms === 1000).every((t) => t.cancelled));
});

test("letter anchors respect sprite bounds and dragging; art scales with the world and stays legible at overview zoom", async () => {
  const { mailAnchor, mailArt } = await loadMod("mail.js");
  const endpoint = { terminal: "t1", spawn: "sun", character: "soleil", project: "/project", worktree: "/project/main" };
  const owner = {
    battleMailMembers: new Map([["t1:sun", endpoint]]),
    battleWalkers: new Map([["t1:sun", { x: 30, y: 40, direction: "down", elapsed: 0 }]]),
    battleLayout: {
      projects: [{ project: "/project", x: 500, y: 600, r: 200, camps: [{ path: endpoint.worktree, x: 200, y: 200, r: 100 }] }],
    },
    battleCamera: { x: 100, y: 200, zoom: 1 },
    battleSpriteDrag: null as any,
  };
  const point = mailAnchor(owner, endpoint);
  assert.ok(point.x > 430 && point.x < 502);
  assert.ok(point.y > 540 && point.y < 612);
  owner.battleSpriteDrag = { key: "t1:sun", moved: true };
  assert.equal(mailAnchor(owner, endpoint).y, point.y - 8);
  assert.equal(mailAnchor(owner, { ...endpoint, spawn: "recycled" }), null);
  const state = { active: [{ event: { id: "test", from: endpoint, to: endpoint }, from: point, at: 1000, duration: 1000, arc: 80 }] };
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const letter = () => find(mailArt(state, owner, 1500), (e) => call(e, "id") === "mail-letter-test")[0];
  const initial = letter();
  assert.equal(call(initial, "w"), 32);
  owner.battleCamera.zoom = 0.2;
  const small = letter();
  assert.equal(call(small, "w"), 16, "envelope remains recognizable when zoomed out");
  assert.ok(Math.abs(call(small, "left") + 8 - (call(initial, "left") + 16) * 0.2) < 1);
  owner.battleCamera.x = 999;
  assert.equal(call(letter(), "left"), call(small, "left"), "camera pan is applied once by the world parent");
});

test("the Hub joins a companion to the one that spawned it with a dotted, beaded line", async () => {
  const { lineageLinks } = await loadMod("battlefield.js");
  const anchors = new Map([
    ["t7:s1", { x: 100, y: 100, plate: "#ff0000" }],
    ["t8:s2", { x: 380, y: 100, plate: "#00ff00" }],
  ]);
  const members = [
    { terminal: "t7", spawn: "s1", parent: "" },
    { terminal: "t8", spawn: "s2", parent: "t7:s1" },
    { terminal: "t9", spawn: "s3", parent: "t7:s1" },
  ];
  const links = lineageLinks(members, anchors, (v: number) => v, 0);
  assert.equal(links.length, 1, "a child whose parent or self is not on the field draws nothing");
  const dots = links[0].kids;
  assert.equal(dots.length, 22, "one dot every 12 screen pixels of a 280-unit line at scale 1");
  assert.equal(lineageLinks(members, anchors, (v: number) => v, 0, 0.25)[0].kids.length, 4, "zoomed out, fewer dots");
  const bg = (d: any) => d.calls.find(([k]: any) => k === "bg")[1][0],
    size = (d: any) => d.calls.find(([k]: any) => k === "w")[1][0];
  assert.ok(
    dots.every((d: any) => bg(d) === "#ff0000"),
    "the parent's colour",
  );
  assert.equal(dots.filter((d: any) => size(d) === 6).length, 1, "one bead at a time");
  const later = lineageLinks(members, anchors, (v: number) => v, 700)[0].kids;
  assert.notEqual(
    dots.findIndex((d: any) => size(d) === 6),
    later.findIndex((d: any) => size(d) === 6),
    "the bead travels",
  );

  const home = mkdtempSync(join(tmpdir(), "lineage-"));
  setup(home, {
    props: { mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        status: "working",
        cwd: "/project/a",
        labels: {
          "companion.character": "soleil",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
      {
        address: "t8",
        state: "live",
        status: "idle",
        cwd: "/project/b",
        labels: {
          "companion.character": "mina",
          "companion.spawn": "s2",
          "companion.project": "/project",
          "companion.worktree": "/project/b",
          "companion.parent": "t7:s1",
        },
      },
      {
        address: "vps/t3",
        state: "live",
        status: "idle",
        cwd: "/remote",
        labels: { "companion.character": "rosalie", "companion.spawn": "s3", "companion.parent": "t1:p1" },
      },
    ],
  });
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const tree = renderSettled(m, cx);
  const link = find(tree, (e) => e.calls?.some(([k, a]: any) => k === "id" && a[0] === "link-t8:s2"))[0];
  assert.ok(link && link.kids.length > 3, "the field draws the link between the two sprites");
  assert.equal(m.partyMembers().find((x: any) => x.terminal === "t8").parent, "t7:s1");
  assert.equal(
    m.partyMembers().find((x: any) => x.terminal === "vps/t3").parent,
    "vps/t1:p1",
    "a remote parent is keyed like its remote members",
  );
});

test("the Hub's Broadcast pop-up reaches top-level companions, lists them on request, and can include everyone", async () => {
  const home = mkdtempSync(join(tmpdir(), "broadcast-"));
  setup(home, {
    props: { hub: true, mode: "battlefield", tab: "tbhub" },
    terminals: [
      {
        address: "t7",
        state: "live",
        status: "working",
        cwd: "/project/a",
        labels: {
          "companion.character": "soleil",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
      {
        address: "t8",
        state: "live",
        status: "idle",
        cwd: "/project/b",
        labels: {
          "companion.character": "mina",
          "companion.spawn": "s2",
          "companion.project": "/project",
          "companion.worktree": "/project/b",
        },
      },
      {
        address: "t9",
        state: "live",
        status: "idle",
        cwd: "/project/b",
        labels: {
          "companion.character": "pepe",
          "companion.spawn": "s3",
          "companion.project": "/project",
          "companion.worktree": "/project/b",
          "companion.parent": "t7:s1",
        },
      },
    ],
  });
  const state = (globalThis as any).__herdr;
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  const byId = (tree: any, id: string) => find(tree, (e) => call(e, "id") === id)[0];
  let tree = renderSettled(m, cx);
  assert.equal(byId(tree, "battle-count-broadcast"), undefined, "no count on the button");
  call(byId(tree, "battle-broadcast"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  const panel = m.battlePanels.find((w: any) => w.kind === "broadcast");
  assert.ok(panel.w < 500 && panel.h < 400, "a small pop-up");
  assert.ok(byId(tree, "broadcast-panel"));
  assert.equal(text(byId(tree, "broadcast-count")).join(""), "Reaches 2 companions", "Pepe was spawned by Soleil, who relays");
  assert.equal(byId(tree, "broadcast-receivers"), undefined, "the list is folded by default");
  call(byId(tree, "broadcast-show"), "on_click")({}, cx);
  tree = renderSettled(m, cx);
  const who = text(byId(tree, "broadcast-receivers")).join(" ");
  assert.ok(who.includes("Soleil") && who.includes("Mina") && !who.includes("Pepe") && who.includes("project") && who.includes("t8"), who);
  m.broadcastText.set_value("  wrap up and report  ");
  state.hcResult = { code: 0, stdout: JSON.stringify({ started: true }), stderr: "" };
  m.broadcastText.fire("submit", cx, { shift: true });
  await settle();
  assert.equal(state.hc.filter((a: string[]) => a[0] === "send").length, 0, "Shift+Enter is a new line, not a send");
  call(byId(tree, "broadcast-send"), "on_click")({}, cx);
  await settle();
  assert.deepEqual(
    state.hc.filter((a: string[]) => a[0] === "send"),
    [
      ["send", "t7", "wrap up and report"],
      ["send", "t8", "wrap up and report"],
    ],
    "top-level companions only, trimmed",
  );
  assert.equal(m.broadcastText.value(), "", "the field clears when every send succeeded");
  tree = renderSettled(m, cx);
  assert.ok(byId(tree, "broadcast-result-t7") && byId(tree, "broadcast-result-t8") && !byId(tree, "broadcast-result-t9"));
  assert.equal(byId(tree, "broadcast-receivers"), undefined, "the outcome list takes the receiver list's room");
  assert.ok(
    byId(tree, "broadcast-everyone").calls.some(([k]: any) => k === "on_key_down"),
    "the check box answers the keyboard too",
  );
  // everyone: the checkbox brings Pepe in
  const box = byId(tree, "broadcast-everyone");
  assert.equal(call(box, "role"), "check_box");
  assert.equal(call(box, "checked"), false);
  call(box, "on_click")({}, cx);
  tree = renderSettled(m, cx);
  assert.equal(call(byId(tree, "broadcast-everyone"), "checked"), true);
  assert.equal(text(byId(tree, "broadcast-count")).join(""), "Reaches 3 companions");
  state.hc.length = 0;
  m.broadcastText.set_value("second");
  state.hcResult = { code: 9, stdout: "", stderr: "blocked: a dialog is open" };
  call(byId(tree, "broadcast-send"), "on_click")({}, cx);
  await settle();
  assert.deepEqual(
    state.hc.filter((a: string[]) => a[0] === "send").map((a: string[]) => a[1]),
    ["t7", "t8", "t9"],
  );
  tree = renderSettled(m, cx);
  assert.equal(m.broadcastText.value(), "second", "a refusal keeps the draft");
  assert.ok(text(byId(tree, "broadcast-result-t9")).join(" ").includes("waiting on you"));
  m.close();
});

test("a blocked companion stops wandering, hops in place and wears a red outline; a held one glows", async () => {
  const home = mkdtempSync(join(tmpdir(), "blocked-hop-"));
  setup(home, {
    props: { hub: true, mode: "battlefield" },
    terminals: [
      {
        address: "t7",
        state: "live",
        status: "working",
        cwd: "/project/a",
        labels: {
          "companion.character": "soleil",
          "companion.spawn": "s1",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
      {
        address: "t8",
        state: "live",
        status: "blocked",
        cwd: "/project/a",
        labels: {
          "companion.character": "mina",
          "companion.spawn": "s2",
          "companion.project": "/project",
          "companion.worktree": "/project/a",
        },
      },
    ],
    agents: [
      { address: "t7", status: "working" },
      { address: "t8", status: "blocked" },
    ],
  });
  const { CHARACTERS } = await loadMod("sprites.js");
  const Mod = await loadMod(),
    m = new Mod(),
    { cx, timers, settle } = fakeCx();
  m.init({}, cx);
  await settle();
  const call = (el: any, name: string) => el.calls?.find(([k]: any) => k === name)?.[1]?.[0];
  let tree = renderSettled(m, cx);
  const red = find(tree, (e) => call(e, "id") === "actor-outline-t8:s2")[0];
  assert.ok(red, "blocked: outlined without hovering");
  assert.equal(call(red, "border_color"), "#ff5c5c");
  assert.equal(find(tree, (e) => call(e, "id") === "actor-outline-t7:s1").length, 0);
  const blocked = m.battleWalkers.get("t8:s2"),
    free = m.battleWalkers.get("t7:s1");
  assert.equal(blocked.blocked, true);
  assert.equal(free.blocked, false);
  const before = { x: blocked.x, y: blocked.y },
    freeBefore = { x: free.x, y: free.y };
  m.battleScene.view.render(cx);
  const tick = timers.find((t) => t.ms === 80)!;
  for (let i = 0; i < 30; i++) {
    m.battleScene.view.last = Date.now() - 100;
    tick.fn(cx);
  } // a fixed 100 ms per tick, whatever the clock does
  assert.deepEqual({ x: blocked.x, y: blocked.y }, before, "blocked: stays put");
  assert.ok(blocked.bounce > 0, "but hops");
  assert.ok(free.x !== freeBefore.x || free.y !== freeBefore.y, "the others keep wandering");
  tree = renderSettled(m, cx);
  const root = find(tree, (e) => call(e, "id") === "actor-root-t8:s2")[0];
  assert.ok(find(root, (e) => call(e, "id") === "actor-shadow-t8:s2").length, "a hop lifts the sprite off its shadow");
  const { WALK_BOUNDS } = await loadMod("walk-bounds.js"),
    [, by] = WALK_BOUNDS.mina[`${blocked.direction}-0`];
  assert.equal(call(find(root, (e) => call(e, "id") === "actor-target-t8:s2")[0], "top"), by, "the hit target stays on the ground");
  assert.ok(
    call(find(root, (e) => e.kind === "image" && String(e.arg).includes("/mina/"))[0], "top") < -by,
    "the drawn sprite is the part that hops",
  );
  // held: the glow follows the drag
  const actor = find(tree, (e) => call(e, "id") === "actor-t7:s1")[0];
  actor.calls.find(([k]: any) => k === "on_mouse_down")[1][1]({ position: { x: 10, y: 10 } }, { ...cx, stop_propagation() {} });
  tree = renderSettled(m, cx);
  assert.equal(
    call(find(tree, (e) => call(e, "id") === "actor-outline-t7:s1")[0], "border_color"),
    CHARACTERS.soleil.plate,
    "held: glows in the character colour",
  );
});
