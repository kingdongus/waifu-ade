// Writes app/fixtures/: a companion state directory produced by the real TS
// store functions (state/), and what the TS readers return for it (expected/).
// The Rust crate `companion-state` must read state/ into exactly expected/, so
// a format change here fails the Rust tests until the Rust types follow.
//
//   node scripts/build-state-fixtures.ts           regenerate
//   node scripts/build-state-fixtures.ts --check   fail if app/fixtures is stale

import {
  cpSync,
  mkdtempSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
  writeFileSync,
  existsSync,
  appendFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { DatabaseSync } from "node:sqlite";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const out = join(root, "app", "fixtures");
// One clock for every run: a store function that stamps the time (a subagent's start) writes the same file each time.
Date.now = () => 1794000000000;
const work = mkdtempSync(join(tmpdir(), "companion-fixtures-"));
process.env.COMPANION_STATE_DIR = join(work, "state");

const store = await import("../src/store.ts");
const { paths, LABEL } = await import("../src/paths.ts");
const ask = await import("../src/ask.ts");
const board = await import("../src/quest-board.ts");
type Item = import("../src/store.ts").Item;
type SpawnRecord = import("../src/store.ts").SpawnRecord;
type AskRecord = import("../src/ask.ts").AskRecord;
type Quest = import("../src/quest-board.ts").Quest;

store.ensureStateDirs();
const T0 = 1_794_000_000_000;

// --- spawns: a parent, a child of it (lineage), a companion on another machine ---
const spawns: SpawnRecord[] = [
  {
    terminal: "t1",
    character: "miso",
    agent: "claude",
    spawn: "s-miso",
    cwd: "/w/proj",
    worktree: "/w/.proj-companions/miso-1",
    branch: "companion/miso-1",
    ts: T0,
    settingsFile: "/state/settings/s-miso.json",
  },
  {
    terminal: "t2",
    character: "mina",
    agent: "codex",
    spawn: "s-mina",
    cwd: "/w/proj",
    worktree: "/w/.proj-companions/mina-1",
    ts: T0 + 1,
    parent: { terminal: "t1", spawn: "s-miso" },
  },
  { terminal: "vps/t7", character: "vera", agent: "codex", spawn: "s-vera", cwd: "/srv/app", ts: T0 + 2 },
];
for (const s of spawns) store.writeSpawn(s);

// --- chat logs: every block, span and item shape the box renders ---
const base = { v: 2 as const, terminal: "t1", character: "miso", agent: "claude", spawn: "s-miso" };
const items: Item[] = [
  {
    ...base,
    kind: "you",
    id: "p1",
    ts: T0 + 10,
    parts: [{ t: "say", s: "Look at this" }],
    text: "Look at this",
    raw: "Look at this",
    ended: true,
    attachments: [
      {
        path: "/state/attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png",
        preview: "attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png",
        width: 640,
        height: 480,
      },
    ],
  },
  {
    ...base,
    kind: "say",
    id: "m1",
    turn: "p1",
    ts: T0 + 11,
    face: "working",
    text: "On it *stretches*",
    parts: [
      { t: "say", s: "On it" },
      { t: "stage", s: "stretches" },
    ],
    raw: "On it *stretches*",
    activity: [
      { id: "a1", tool: "Bash", summary: "npm test", outcome: "returned", result: "111 passing" },
      { id: "a2", tool: "Read", summary: "src/x.ts", outcome: "unconfirmed" },
    ],
    blocks: [
      { t: "p", spans: [{ s: "On it" }] },
      { t: "stage", s: "stretches" },
    ],
  },
  {
    ...base,
    kind: "say",
    id: "m2",
    turn: "p1",
    ts: T0 + 12,
    face: "done",
    text: "Done",
    parts: [{ t: "say", s: "Done" }],
    raw: "# Done\n...",
    blocks: [
      { t: "h", spans: [{ s: "Done" }] },
      {
        t: "p",
        spans: [
          { s: "Run " },
          { s: "npm test", k: "code" },
          { s: " — " },
          { s: "all green", k: "bold" },
          { s: " " },
          { s: "docs", k: "link" },
          { s: "yay", k: "fx", fx: "rainbow" },
        ],
      },
      { t: "li", marker: "•", depth: 0, spans: [{ s: "one" }] },
      { t: "li", marker: "1.", depth: 1, spans: [{ s: "nested" }] },
      {
        t: "table",
        header: true,
        rows: [
          [[{ s: "a" }], [{ s: "b", k: "code" }]],
          [[{ s: "1" }], [{ s: "2" }]],
        ],
      },
      { t: "code", language: "ts", text: "const x = 1;\n" },
    ],
  },
  {
    ...base,
    kind: "you",
    id: "p2",
    ts: T0 + 20,
    queued: true,
    text: "also check y",
    parts: [{ t: "say", s: "also check y" }],
    sender: { terminal: "t2", character: "mina", spawn: "s-mina", name: "Mina" },
  },
];
store.appendItems("t1", "s-miso", items);
store.appendItems("vps/t7", "s-vera", [
  {
    v: 2,
    kind: "say",
    id: "r1",
    ts: T0 + 30,
    terminal: "vps/t7",
    character: "vera",
    agent: "codex",
    spawn: "s-vera",
    face: "idle",
    text: "Remote hello",
    parts: [{ t: "say", s: "Remote hello" }],
  },
]);
// A legacy v1 line and a broken line in an older log: readers must cope.
appendFileSync(
  paths.messages("t2"),
  JSON.stringify({
    v: 1,
    ts: T0 + 5,
    terminal: "t2",
    character: "mina",
    agent: "codex",
    spawn: "s-mina",
    parts: [{ t: "say", s: "old" }],
    text: "old",
  }) + "\n{broken\n",
);

// --- status, ask, subagents, vitals, relays ---
store.writeStatus("t1", { status: "blocked", ts: T0 + 40, spawn: "s-miso" });
store.writeStatus("t2", { status: "working", ts: T0 + 41, spawn: "s-mina" });
const askRec: AskRecord = {
  id: "req-42",
  ts: T0 + 42,
  spawn: "s-miso",
  tool: "Bash",
  summary: "rm -rf build",
  detail: "Clean the build folder",
  canAlways: true,
  request: "Command:\n    rm -rf build\n\nDescription:\n    Clean the build folder",
  partial: true,
  rules: ["allow: Bash(rm:*) (localSettings)"],
};
ask.writeJson(paths.ask("t1"), askRec);
const question: AskRecord = {
  id: "req-43",
  ts: T0 + 43,
  spawn: "s-mina",
  tool: "AskUserQuestion",
  summary: "Which database?",
  canAlways: false,
  questions: [
    {
      question: "Which database?",
      header: "DB",
      multiSelect: false,
      options: [{ label: "SQLite", description: "Embedded" }, { label: "Postgres" }],
    },
  ],
  codex: { callId: "call_9" },
};
ask.writeJson(paths.ask("t2"), question);
store.recordSubagent("t1", "s-miso", "sub-1", "Explore tests", true);
store.recordSubagent("t1", "s-miso", "sub-2", "Lint", true);
store.recordSubagent("t1", "s-miso", "sub-2", "Lint", false);
store.writeVitals("t1", "s-miso", {
  ts: T0 + 50,
  health: { remaining: 72, windowMinutes: 300, resetsAt: T0 + 3_600_000 },
  mana: { remaining: 40.5, capacity: 200000, used: 119000 },
});
store.writeVitals("t2", "s-mina", { ts: T0 + 51, health: null, mana: null });
store.recordRelayEvent({ ...items[3], ts: T0 + 60 });
writeFileSync(paths.alive("t1"), String(T0 + 70));

// --- quest board (SQLite), through the real editBoard ---
const quest: Quest = {
  id: "q-1",
  revision: 3,
  title: "Fix flaky test",
  summary: "relay.test.ts times out",
  details: "Seen twice on CI.",
  project: "/w/proj",
  agent: "claude",
  author: "miso",
  state: "active",
  ts: T0 + 80,
  effort: 2,
  impact: "unknown",
  updated: T0 + 90,
  parent: { terminal: "t1", spawn: "s-miso" },
  attempts: [
    {
      id: "att-1",
      spawn: "s-quest",
      character: "boggi",
      worktree: "/w/.proj-companions/boggi-q1",
      name: "boggi-q1",
      ts: T0 + 85,
      terminal: "t9",
      gatePid: 4242,
      ready: true,
      claimed: true,
      pid: 4343,
    },
  ],
};
const done: Quest = {
  ...quest,
  id: "q-2",
  revision: 1,
  title: "Old idea",
  state: "failed",
  reason: "Worktree deleted",
  dismissed: true,
  effort: 5,
  impact: 1,
  attempts: [],
  parent: undefined,
};
delete (done as Partial<Quest>).parent;
board.editBoard((b) => {
  b.quests = [quest, done];
  b.preferences = { "collapsed:board": true, "collapsed:q-2": false };
});

// --- what the TS readers make of it ---
const expected: Record<string, unknown> = {
  "items-t1": store.readItems("t1"),
  "items-t2": store.readItems("t2"),
  "items-vps__t7": store.readItems("vps/t7"),
  "status-t1": store.readStatus("t1"),
  spawns: store.listSpawns().sort((a, b) => a.terminal.localeCompare(b.terminal)),
  "ask-t1": JSON.parse(readFileSync(paths.ask("t1"), "utf8")),
  "ask-t2": JSON.parse(readFileSync(paths.ask("t2"), "utf8")),
  "subagents-t1": JSON.parse(readFileSync(paths.subagents("t1"), "utf8")),
  "vitals-t1": JSON.parse(readFileSync(paths.vitals("t1"), "utf8")),
  "vitals-t2": JSON.parse(readFileSync(paths.vitals("t2"), "utf8")),
  "relay-events": JSON.parse(readFileSync(paths.relayEvents(), "utf8")),
  board: board.readBoard(),
  constants: {
    ALIVE_MS: ask.ALIVE_MS,
    ASK_TIMEOUT_S: ask.ASK_TIMEOUT_S,
    KEEP_ITEMS: store.KEEP_ITEMS,
    MAX_LOG_BYTES: store.MAX_LOG_BYTES,
    LABEL,
  },
  // What the chat writes for an answer, byte for byte.
  "answer-allow": JSON.stringify({ answer: "allow" }),
};
mkdirSync(join(work, "expected"));
for (const [name, value] of Object.entries(expected))
  writeFileSync(join(work, "expected", `${name}.json`), JSON.stringify(value, null, 2) + "\n");

// Files that are not part of the contract: locks, logs, empty dirs, the binary db (compared by content).
// This script owns state/ and expected/ only; app/fixtures/chat and hub are recorded goldens with no generator.
const OWNED = ["state", "expected"];
function files(dir: string): string[] {
  if (!existsSync(dir)) return [];
  return readdirSync(dir, { recursive: true, encoding: "utf8" })
    .filter((f) => OWNED.some((o) => f === o || f.startsWith(`${o}/`)) && statSync(join(dir, f)).isFile() && !f.endsWith(".lock"))
    .sort();
}
function boardJson(dir: string): string | null {
  const f = join(dir, "state", "quest-board", "board.sqlite");
  if (!existsSync(f)) return null;
  const db = new DatabaseSync(f, { readOnly: true });
  try {
    return (db.prepare("SELECT data FROM board WHERE id=1").get() as { data: string }).data;
  } finally {
    db.close();
  }
}

if (process.argv.includes("--check")) {
  const stale: string[] = [];
  const mine = files(work),
    theirs = files(out);
  for (const f of new Set([...mine, ...theirs])) {
    if (f.endsWith(".sqlite")) continue;
    if (!mine.includes(f) || !theirs.includes(f) || !readFileSync(join(work, f)).equals(readFileSync(join(out, f)))) stale.push(f);
  }
  if (boardJson(work) !== boardJson(out)) stale.push("state/quest-board/board.sqlite");
  rmSync(work, { recursive: true, force: true });
  if (stale.length) {
    console.error(`app/fixtures is stale (${stale.join(", ")}). Regenerate: node scripts/build-state-fixtures.ts`);
    process.exit(1);
  }
  console.log("app/fixtures is current");
} else {
  for (const o of OWNED) rmSync(join(out, o), { recursive: true, force: true });
  mkdirSync(out, { recursive: true });
  for (const f of files(work)) {
    mkdirSync(dirname(join(out, f)), { recursive: true });
    cpSync(join(work, f), join(out, f));
  }
  rmSync(work, { recursive: true, force: true });
  console.log(`wrote ${relative(root, out)} (${files(out).length} files)`);
}
