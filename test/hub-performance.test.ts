// Count work submitted to the toolkit, not GPU time. The fake retained entities
// cache descriptions until notified, matching the native View contract.
import { test } from "node:test";
import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

async function fixture(projectCount = 2, perProject = 5, worktrees = 2) {
  const root = join(import.meta.dirname, ".."),
    dir = mkdtempSync(join(tmpdir(), "hub-perf-"));
  cpSync(join(root, "test/fake"), dir, { recursive: true });
  for (const file of readdirSync(join(root, "mod/companion")).filter((f) => f.endsWith(".js"))) {
    writeFileSync(
      join(dir, file),
      readFileSync(join(root, "mod/companion", file), "utf8")
        .replaceAll('from "gpui-kit"', 'from "./gpui-kit.js"')
        .replaceAll('from "gpui-base"', 'from "./gpui-base.js"')
        .replaceAll('from "herdr"', 'from "./herdr.js"'),
    );
  }
  const counters: any = {};
  (globalThis as any).__hubCounters = counters;
  const reset = () => {
    for (const key of Object.keys(counters)) delete counters[key];
    Object.assign(counters, { elements: 0, calls: 0, paths: 0 });
  };
  reset();
  writeFileSync(
    join(dir, "gpui-kit.js"),
    readFileSync(join(dir, "gpui-kit.js"), "utf8")
      .replace(
        "const el = { kind, arg, calls: [], kids: [] };",
        "const c=globalThis.__hubCounters;c.elements++;c[kind]=(c[kind]||0)+1;const el = { kind, arg, calls: [], kids: [] };",
      )
      .replace("t.calls.push([prop, args]);", "globalThis.__hubCounters.calls++;t.calls.push([prop, args]);")
      .replace("constructor() { this.polys = []; }", "constructor() { globalThis.__hubCounters.paths++;this.polys = []; }"),
  );
  const characters = ["soleil", "miso", "maurice", "mina", "biscuit", "joseph", "vera", "rosalie", "gonku"];
  const state: any = {
    members: Array.from({ length: projectCount * perProject }, (_, i) => {
      const p = Math.floor(i / perProject),
        c = i % worktrees;
      return {
        terminal: `t${i + 1}`,
        spawn: "perf",
        character: characters[i % characters.length],
        project: `/project-${p}`,
        worktree: `/project-${p}/camp-${c}`,
        name: `Camp ${c}`,
        state: "idle",
      };
    }),
    shared: {},
  };
  const herdr: any = {
    props: { hub: true },
    shared: state.shared,
    agents: [],
    panes: [],
    terminals: state.members.map((m: any) => ({ address: m.terminal, state: "live", labels: { "companion.agent": "codex" } })),
  };
  (globalThis as any).__herdr = herdr;
  const { initBattlefield, closeBattlefield, moveBattleCamera } = await import(pathToFileURL(join(dir, "battlefield.js")).href);
  const { partyMethods } = await import(pathToFileURL(join(dir, "party.js")).href);
  const { islandVisible } = await import(pathToFileURL(join(dir, "camera.js")).href);
  const timers: any[] = [];
  function context(entity?: any): any {
    return {
      notify(target?: any) {
        if (target || entity) (target || entity).dirty = true;
      },
      new(Class: any, props: any) {
        const e: any = { kind: "entity", view: new Class(), dirty: true, renders: 0, released: false };
        e.cx = context(e);
        e.release = () => {
          e.released = true;
          e.view.close?.();
          return true;
        };
        e.view.init?.(props, e.cx);
        return e;
      },
      timer: {
        every(ms: number, fn: any) {
          const t: any = { ms, fn, cx: context(entity), cancelled: false };
          timers.push(t);
          return {
            cancel() {
              t.cancelled = true;
            },
          };
        },
      },
    };
  }
  const owner: any = {
    battlefieldMode: true,
    partyMembers: () => state.members,
    worktreeRename: partyMethods.worktreeRename,
    projectAddFocus: new Map(),
    worktreeActionFocus: new Map(),
    partyFocus: new Map(),
    zoom: () => 1,
  };
  initBattlefield(owner, context(), class {});
  owner.battleW = 1500;
  owner.battleH = 900;
  owner.battleViewport = { width: 1500, height: 900 };
  function draw(node: any): void {
    if (!node || typeof node !== "object") return;
    if (node.kind === "entity") {
      assert.equal(node.released, false, "released child is not mounted");
      if (node.dirty) {
        const pathsBefore = counters.paths;
        node.snapshot = node.view.render(node.cx);
        if (!node.renders) node.firstPaths = counters.paths - pathsBefore;
        node.renders++;
        node.dirty = false;
      }
      draw(node.snapshot);
    } else for (const child of node.kids || []) draw(child);
  }
  function frame() {
    for (const t of timers.filter((t) => t.ms === 80 && !t.cancelled)) t.fn(t.cx);
    draw(owner.battleScene);
  }
  function ready() {
    draw(owner.battleScene);
    for (let i = 0; i < 1200; i++) {
      frame();
      if (
        owner.battleIslandViews.size === owner.battleLayout.projects.length &&
        [...owner.battleIslandPlans.values()].every((e: any) => !e.job)
      ) {
        frame();
        return;
      }
    }
    throw Error("Landscape planning did not finish");
  }
  ready();
  reset();
  const visible = () =>
    state.members.filter((m: any) =>
      owner.battleLayout.projects.some((p: any) => p.project === m.project && islandVisible(p, owner.battleCamera, owner.battleViewport)),
    ).length;
  const mailFrame = () => {
    owner.battleMailView.view.pulse(owner.battleMailView.cx);
    draw(owner.battleMailView);
  };
  return {
    owner,
    state,
    herdr,
    counters,
    reset,
    frame,
    mailFrame,
    ready,
    visible,
    timers,
    move: (camera: any) => moveBattleCamera(owner, camera, context()),
    close: () => closeBattlefield(owner),
  };
}

test("letter frames redraw only the retained mail layer", async () => {
  const f = await fixture(),
    { owner } = f;
  const stable = [owner.battleScene, owner.battleBackdrop, ...[...owner.battleIslandViews.values()].flatMap((v: any) => [v.back, v.front])];
  const renders = stable.map((v) => v.renders);
  owner.battleMailView.view.state.pending.push({ id: "perf-mail", ts: Date.now(), from: f.state.members[0], to: f.state.members[1] });
  f.reset();
  for (let i = 0; i < 20; i++) f.mailFrame();
  assert.deepEqual(
    stable.map((v) => v.renders),
    renders,
    "mail never invalidates actors or scenery",
  );
  assert.equal(f.counters.paths, 0);
  assert.equal(f.counters.image, 20);
  assert.ok(f.counters.elements / 20 < 15);
  assert.ok(f.counters.calls / 20 < 160);
  console.log(`Mail animation: ${f.counters.elements / 20} elements, ${f.counters.calls / 20} builder calls/frame; scenery untouched.`);
  f.close();
  assert.equal(owner.battleMailView.released, true);
});

test("walking frames reuse scenery views and submit only actor images", async () => {
  const f = await fixture(),
    { owner } = f;
  assert.equal(owner.battleScene.firstPaths, 0, "cold parent render delegates terrain to retained children");
  const staticViews = [owner.battleBackdrop, ...[...owner.battleIslandViews.values()].flatMap((v: any) => [v.back, v.front])];
  const renders = staticViews.map((v) => v.renders);
  for (let i = 0; i < 25; i++) f.frame();
  assert.deepEqual(
    staticViews.map((v) => v.renders),
    renders,
    "animation does not invalidate terrain or background",
  );
  assert.equal(f.counters.paths, 0, "no terrain geometry is rebuilt while companions walk");
  assert.equal(f.counters.image, 25 * f.visible(), "only visible walking sprites cross the image bridge");
  assert.ok(f.counters.calls / 25 < 2000, `toolkit calls per frame: ${f.counters.calls / 25}`);
  assert.ok(f.counters.elements / 25 < 200, `elements per frame: ${f.counters.elements / 25}`);
  console.log(
    `Hub animation: ${f.counters.elements / 25} elements, ${f.counters.calls / 25} builder calls, ${f.counters.paths} path builds/frame (2 projects, 10 companions).`,
  );
  f.close();
  assert.ok(staticViews.every((v) => v.released));
});

test("larger worlds keep scenery out of the animation rebuild", async () => {
  for (const projects of [8, 20]) {
    const f = await fixture(projects, 3, 1);
    for (let i = 0; i < 10; i++) f.frame();
    assert.equal(f.counters.paths, 0);
    assert.equal(f.counters.image, 10 * f.visible());
    assert.ok(f.visible() < f.state.members.length, "offscreen islands are culled");
    assert.ok(f.counters.calls / 10 < f.state.members.length * 150);
    console.log(
      `Hub animation: ${f.counters.elements / 10} elements, ${f.counters.calls / 10} builder calls, 0 path builds/frame (${projects} projects, ${f.state.members.length} companions).`,
    );
    f.close();
  }
});

test("static views refresh for terrain changes and release removed islands", async () => {
  const f = await fixture(),
    { owner } = f;
  const previous = owner.battleIslandViews.get("/project-0"),
    before = previous.back.renders;
  const currentBiome = JSON.parse(owner.battleIslandPlans.get("/project-0").key).at(-1);
  f.state.shared["companion.biomes"] = { "/project-0": currentBiome === "forest" ? "desert" : "forest" };
  owner.battleScene.dirty = true;
  f.ready();
  assert.equal(owner.battleIslandViews.get("/project-0"), previous, "same retained child receives the changed terrain");
  assert.ok(previous.back.renders > before);
  const backdropRenders = owner.battleBackdrop.renders;
  owner.battleW = 1100;
  owner.battleViewport.width = 1100;
  owner.battleScene.dirty = true;
  f.ready();
  assert.ok(owner.battleBackdrop.renders > backdropRenders, "resize refreshes atmosphere dimensions");
  f.state.members = f.state.members.filter((m: any) => m.project !== "/project-0");
  owner.battleScene.dirty = true;
  f.ready();
  assert.equal(owner.battleIslandViews.has("/project-0"), false);
  assert.ok(previous.back.released && previous.front.released);
  assert.equal(owner.battleIslandPlans.has("/project-0"), false);
  f.close();
});

test("camera pan retains scenery, zoom reuses paths, and empty space culls the world", async () => {
  const f = await fixture(),
    { owner } = f;
  f.move({ x: -16, y: -16, zoom: 0.4 });
  f.ready();
  f.reset();
  const views = [...owner.battleIslandViews.values()].flatMap((v: any) => [v.back, v.front]),
    renders = views.map((v: any) => v.renders);
  const position = { ...owner.battleCamera };
  f.move({ ...position, x: position.x + 80, y: position.y + 65 });
  f.frame();
  assert.deepEqual(
    views.map((v: any) => v.renders),
    renders,
    "panning never rebuilds scenery",
  );
  assert.equal(f.counters.paths, 0);
  f.move({ ...position, zoom: 0.6 });
  f.frame();
  assert.equal(f.counters.paths, 0, "zoom resolves cached percentage paths");
  f.move({ ...position, x: owner.battleLayout.width + 500, y: owner.battleLayout.height + 500 });
  f.reset();
  f.frame();
  assert.equal(f.counters.image || 0, 0, "empty viewport submits no world sprites");
  assert.ok(owner.battleWalkers.size > 0, "offscreen companion positions survive");
  f.close();
  assert.ok(f.timers.every((t: any) => t.cancelled));
});
