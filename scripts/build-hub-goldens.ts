// Writes app/fixtures/hub/: what the mod's own Hub code (mod/companion/*.js,
// loaded with test/fake host modules) returns for fixed inputs, so the Rust
// crate `companion-hub` can be checked against it. Also exports the data the
// Hub runs on to app/assets/ (biomes, habitats, ground profiles, walk bounds).
//
//   node scripts/build-hub-goldens.ts           regenerate
//   node scripts/build-hub-goldens.ts --check   fail if stale

import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync, mkdirSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(root, "app", "fixtures", "hub");
const assets = join(root, "app", "assets");

async function loadMod(file: string): Promise<any> {
  const dir = mkdtempSync(join(tmpdir(), "companion-hub-goldens-"));
  for (const f of readdirSync(join(root, "test/fake"))) cpSync(join(root, "test/fake", f), join(dir, f));
  for (const f of readdirSync(join(root, "mod/companion")).filter((n) => n.endsWith(".js"))) {
    const src = readFileSync(join(root, "mod/companion", f), "utf8")
      .replaceAll('from "gpui-kit"', 'from "./gpui-kit.js"')
      .replaceAll('from "gpui-base"', 'from "./gpui-base.js"')
      .replaceAll('from "herdr"', 'from "./herdr.js"');
    writeFileSync(join(dir, f), src);
  }
  return import(pathToFileURL(join(dir, file)).href);
}

const camera = await loadMod("camera.js");
const islands = await loadMod("islands.js");
const ground = await loadMod("ground.js");
const interstice = await loadMod("interstice.js");
const battlefield = await loadMod("battlefield.js");
const walkBounds = await loadMod("walk-bounds.js");
const mail = await loadMod("mail.js");
const leaderboardMod = await loadMod("leaderboard.js");
const questBoard = await loadMod("quest-board.js");

const out: Record<string, unknown> = {};

// ---- camera ----
const cam = { x: -16, y: -16, zoom: 1 };
const layoutBox = { width: 1500, height: 900 };
const viewport = { width: 1180, height: 760 };
out.camera = {
  zoomIn: camera.zoomCamera(cam, 1.44, { x: 300, y: 200 }),
  zoomClamp: camera.zoomCamera(cam, 9, { x: 0, y: 0 }),
  fit: camera.fitCamera(layoutBox, viewport),
  fitTiny: camera.fitCamera({ width: 9000, height: 9000 }, viewport),
  constrain: camera.constrainCamera({ x: 99999, y: -99999, zoom: 0.5 }, layoutBox, viewport),
  depth: [camera.depthTransform({ x: 120, y: -40, zoom: 1.3 }, 0.2), camera.depthTransform({ x: 120, y: -40, zoom: 1.3 }, 0.2, true)],
  world: camera.worldPoint({ x: 10, y: 20 }, { x: 5, y: 6, zoom: 2 }),
  screen: camera.screenPoint({ x: 10, y: 20 }, { x: 5, y: 6, zoom: 2 }),
  visible: [
    camera.islandVisible({ x: 100, y: 100, r: 50 }, cam, viewport),
    camera.islandVisible({ x: 3000, y: 100, r: 50 }, cam, viewport),
  ],
};

// ---- members → groups → layout (the check-hub demo field and variants) ----
const demo = (n: number) =>
  Array.from({ length: n }, (_, i) => ({
    character: ["soleil", "miso", "maurice", "mina", "vera", "boggi", "joseph"][i % 7],
    terminal: `t${i + 1}`,
    spawn: "demo",
    project: i < 3 ? "/demo/Atlas" : "/demo/Garden",
    worktree: i < 3 ? `/demo/Atlas/${i === 2 ? "docs" : "main"}` : "/demo/Garden/main",
    name: i === 2 ? "Documentation" : "",
    state: ["working", "blocked", "idle"][i % 3],
  }));
const memberSets = {
  demo: demo(5),
  big: [
    ...demo(7),
    ...Array.from({ length: 6 }, (_, i) => ({
      character: "miso",
      terminal: `t9${i}`,
      spawn: "s",
      project: `/w/p${i % 3}`,
      worktree: `/w/p${i % 3}/quest-fix-the-thing-${(i * 7919).toString(16).padStart(8, "0")}`,
      name: "",
      state: "idle",
    })),
  ],
  single: demo(1),
};
out.layouts = Object.fromEntries(
  Object.entries(memberSets).flatMap(([k, members]) =>
    [900, 1500].map((w) => {
      const groups = battlefield.groupBattlefields(members);
      return [
        `${k}@${w}`,
        {
          groups: groups.map((g: any) => ({
            project: g.project,
            camps: g.camps.map((c: any) => ({ path: c.path, name: c.name, members: c.members.map((m: any) => m.terminal) })),
          })),
          layout: strip(battlefield.battlefieldLayout(groups, w)),
        },
      ];
    }),
  ),
);
function strip(layout: any) {
  return {
    width: layout.width,
    height: layout.height,
    projects: layout.projects.map((p: any) => ({
      project: p.project,
      x: p.x,
      y: p.y,
      r: p.r,
      camps: p.camps.map((c: any) => ({ path: c.path, x: c.x, y: c.y, r: c.r })),
    })),
  };
}
out.labels = {
  worktree: ["quest-fix-the-thing-0a1b2c3d", "quest-a-b", "main", "quest-x-zzzzzzzz"].map((n) => [n, battlefield.worktreeLabel(n)]),
  state: ["blocked", "working", "done", "idle", "error", "weird"].flatMap((s) =>
    [false, true].map((news) => [s, news, battlefield.stateLabel({ state: s, news })]),
  ),
  clamp: [
    battlefield.clampWindow({ x: 5000, y: -10, w: 100, h: 9000 }, 1200, 800),
    battlefield.clampWindow({ x: 10, y: 790, w: 620, h: 520 }, 1200, 800, 46),
  ],
};

// ---- islands: one terrain per growth pattern, plus the demo layout's islands ----
const demoLayout = battlefield.battlefieldLayout(battlefield.groupBattlefields(memberSets.demo), 1500);
const terrains: [any, string][] = [
  ...demoLayout.projects.map((p: any) => [p, islands.biomeFor(p.project).id] as [any, string]),
  ...["forest", "desert", "crystal_cavern", "crypt", "poison_swamp", "abyssal_seafloor", "dreamscape", "cyberpunk_city"].map((id, i) => {
    const t = battlefield.battlefieldLayout(
      battlefield.groupBattlefields(
        demo(2 + (i % 3)).map((m) => ({ ...m, project: `/biome/${id}`, worktree: `/biome/${id}/${m.worktree.split("/").at(-1)}` })),
      ),
      1200,
    ).projects[0];
    return [t, id] as [any, string];
  }),
];
const biome = (id: string) => islands.BIOMES.find((b: any) => b.id === id);
out.islands = terrains.map(([t, id]) => {
  const plan = islands.islandPlan(t, biome(id));
  return {
    terrain: { project: t.project, r: t.r, camps: t.camps.map((c: any) => ({ path: c.path, x: c.x, y: c.y, r: c.r })) },
    biome: id,
    plan: { ...plan, contacts: plan.decorations.map((d: any) => islands.sceneryContact(d)) },
  };
});
out.biomeFor = ["/a", "/demo/Atlas", "/Users/x/proj", "äöü"].map((p) => [p, islands.biomeFor(p).id, islands.hashSeed(p)]);
out.groundAlone = ground.groundPlan(terrains[0][0], biome("volcano"));

// ---- the backdrop ----
out.interstice = [
  { camera: { x: -16, y: -16, zoom: 1 }, viewport, seconds: 0, reduced: false },
  { camera: { x: 2400, y: 900, zoom: 0.4 }, viewport, seconds: 37, reduced: false },
  { camera: { x: -900, y: -300, zoom: 1.8 }, viewport, seconds: 37, reduced: true },
].map((c) => ({ ...c, frame: interstice.intersticeFrame(c.camera, c.viewport, c.seconds, c.reduced) }));

// ---- walking (the scene timer's walkStep, deterministic) ----
const walk = () => {
  const w: any = { seed: 12345, x: 40, y: 50, direction: "down", elapsed: 300, character: "miso" };
  const trail = [];
  for (let i = 0; i < 300; i++) {
    battlefield.walkStep(w, 260, 260, i % 7 === 0 ? 0.2 : 0.08, i >= 280);
    trail.push({ x: w.x, y: w.y, direction: w.direction, elapsed: w.elapsed, target: w.target ? { x: w.target.x, y: w.target.y } : null });
  }
  return trail;
};
out.walk = walk();
out.arena = [
  [0, 0],
  [130, 130],
  [259, 130],
  [20, 20],
  [40, 30],
].map(([x, y]) => [x, y, battlefield.insideArena(x, y, 260, 260)]);

// ---- mail flights (the mod's own test scenarios, recorded) ----
{
  const from = { terminal: "t1", spawn: "sun", character: "soleil" },
    to = { terminal: "t2", spawn: "jade", character: "mina" };
  const members = [from, to],
    event = { id: "one", ts: 1100, from, to };
  const snap = (st: any) => ({ since: st.since, seen: [...st.seen], pending: st.pending.map((e: any) => e.id), active: st.active });
  const steps: any[] = [];
  const s1 = mail.mailState(1000);
  mail.receiveMail(
    s1,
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
  steps.push(["filtered", snap(s1)]);
  mail.receiveMail(s1, [event], members, 1200);
  steps.push(["duplicate", snap(s1)]);
  const restarted = mail.mailState(1201);
  mail.receiveMail(restarted, [event], members, 1300);
  steps.push(["restarted", snap(restarted)]);
  mail.receiveMail(
    s1,
    Array.from({ length: 100 }, (_, i) => ({ ...event, id: `burst-${i}` })),
    members,
    1300,
  );
  steps.push(["burst", snap(s1)]);
  const anchor = (e: any) => ({ x: e.terminal === "t1" ? 10 : 300, y: 100, w: 32, h: 40, color: "#ffffff" });
  steps.push(["advance", mail.advanceMail(s1, anchor, 1300), snap(s1)]);
  for (const t of [1300, 1500, 1900, 2600])
    for (const reduced of [false, true]) steps.push([`frame@${t}${reduced ? "r" : ""}`, mail.mailFrame(s1, anchor, t, reduced)]);
  steps.push(["expired", mail.advanceMail(s1, anchor, 20000), snap(s1)]);
  // a moving recipient
  const s2 = mail.mailState(1000);
  let targetX = 400;
  const anchor2 = (e: any) => ({ x: e.terminal === "t1" ? 0 : targetX, y: 100, w: 32, h: 40, color: "#abcdef" });
  mail.receiveMail(s2, [{ id: "one", ts: 1100, from, to }], members, 1200);
  mail.advanceMail(s2, anchor2, 1200);
  const flight = s2.active[0],
    arrival = flight.at + mail.MAIL.launch + flight.duration,
    mid = flight.at + mail.MAIL.launch + flight.duration / 2;
  steps.push(["moving:start", mail.mailFrame(s2, anchor2, 1200)], ["moving:mid", mail.mailFrame(s2, anchor2, mid)]);
  targetX = 450;
  steps.push(
    ["moving:mid-moved", mail.mailFrame(s2, anchor2, mid)],
    ["moving:arrival", mail.mailFrame(s2, anchor2, arrival)],
    ["moving:reduced", mail.mailFrame(s2, anchor2, mid, true)],
  );
  steps.push([
    "moving:gone",
    mail.advanceMail(s2, anchor2, arrival + mail.MAIL.glow),
    mail.mailFrame(s2, anchor2, arrival + mail.MAIL.glow),
  ]);
  out.mail = { constants: mail.MAIL, steps };
}

// ---- the panels' pure parts: leaderboard ranking and quest previews ----
{
  const q = (state: string, project: string, character: string | undefined, effort: unknown, impact: unknown) => ({
    state,
    project,
    effort,
    impact,
    attempt: character ? { character } : undefined,
  });
  const quests = [
    q("completed", "/repo/alpha", "mina", 2, 4),
    q("completed", "/repo/beta", "mina", 4, 2),
    q("completed", "/repo/alpha", "pepe", 1, 1),
    q("completed", "/repo/alpha", "pepe", "unknown", 5),
    q("completed", "/repo/gamma", "miso", 3, "unknown"),
    q("completed", "/repo/gamma", "miso", 7, 0),
    q("completed", "/repo/Zeta", "boggi", 5, 5),
    q("completed", "/repo/alpha", "boggi", 5, 5),
    q("active", "/repo/alpha", "mina", 1, 1),
    q("completed", "/repo/alpha", undefined, 1, 1),
    q("completed", "/repo/äpfel", "vera", 2, 2),
    q("completed", "/repo/apfel", "vera", 2, 2),
    q("failed", "/repo/alpha", "vera", 1, 1),
  ];
  const groups = leaderboardMod.completions({ quests });
  const lite = quests.map((x) => ({
    state: x.state,
    project: x.project,
    attempt_character: x.attempt?.character ?? null,
    effort: Number.isInteger(x.effort) && (x.effort as number) >= 1 && (x.effort as number) <= 5 ? x.effort : null,
    impact: Number.isInteger(x.impact) && (x.impact as number) >= 1 && (x.impact as number) <= 5 ? x.impact : null,
  }));
  out.leaderboard = {
    quests: lite,
    completions: groups,
    rows: leaderboardMod.leaderboard(groups),
    fromSummary: leaderboardMod.leaderboard([
      { character: "miso", project: "/a", count: 3, effort: [6, 2], impact: [0, 0] },
      { character: "mina", project: "/a", count: 3, effort: [3, 1], impact: [0, 0] },
    ]),
  };
  const previews = [
    "Fix the thing",
    "Reproduce and fix the unrelated bug in the checkout flow before the release ships",
    "a".repeat(80),
    "one two three four five six seven eight nine ten eleven twelve thirteen fourteen fifteen sixteen seventeen eighteen",
    "line one\nline   two\ttabbed",
    "日本語のとても長いタイトルがここにあります、折り返しを試す",
    "   trimmed   ",
    "",
  ];
  out.questPreview = previews.flatMap((p) => [
    [p, 26, 5, questBoard.questPreview(p)],
    [p, 24, 2, questBoard.questPreview(p, 24, 2)],
  ]);
}

// ---- write ----
const files: Record<string, string> = {};
for (const [k, v] of Object.entries(out)) files[join(outDir, `${k}.json`)] = JSON.stringify(v) + "\n";
const habitats = Object.fromEntries(
  Object.entries(islands.BIOME_HABITATS).map(([id, h]: [string, any]) => [
    id,
    { pattern: h.pattern, focal: h.focal.source, understory: h.understory.source, density: h.density ?? 1 },
  ]),
);
files[join(assets, "biomes.json")] = JSON.stringify({ biomes: islands.BIOMES, habitats, ground: ground.GROUND_PROFILES }, null, 1) + "\n";
files[join(assets, "walk-bounds.json")] = JSON.stringify(walkBounds.WALK_BOUNDS) + "\n";

// Numbers may drift in the last bit between CPU architectures (V8's math library is compiled with
// fused multiply-add on arm64, not on x86-64), so a check compares values within 1e-9, as the Rust
// tests do, not the text.
const close = (a: unknown, b: unknown): boolean => {
  if (typeof a === "number" && typeof b === "number") return a === b || Math.abs(a - b) <= 1e-9 * Math.max(1, Math.abs(a), Math.abs(b));
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((x, i) => close(x, b[i]));
  if (a && b && typeof a === "object" && typeof b === "object") {
    const ka = Object.keys(a as object),
      kb = Object.keys(b as object);
    return ka.length === kb.length && ka.every((k) => k in (b as object) && close((a as any)[k], (b as any)[k]));
  }
  return a === b;
};
const current = (p: string, text: string) => {
  if (!existsSync(p)) return false;
  const have = readFileSync(p, "utf8");
  if (have === text) return true;
  try {
    return close(JSON.parse(have), JSON.parse(text));
  } catch {
    return false;
  }
};
if (process.argv.includes("--check")) {
  const stale = Object.entries(files)
    .filter(([p, text]) => !current(p, text))
    .map(([p]) => p.slice(root.length + 1));
  if (stale.length) {
    console.error(`stale: ${stale.join(", ")}. Regenerate: node scripts/build-hub-goldens.ts`);
    process.exit(1);
  }
  console.log("hub goldens are current");
} else {
  rmSync(outDir, { recursive: true, force: true });
  for (const [p, text] of Object.entries(files)) {
    mkdirSync(dirname(p), { recursive: true });
    writeFileSync(p, text);
  }
  console.log(`wrote ${Object.keys(files).length} files`);
}
