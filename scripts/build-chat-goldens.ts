// Writes app/fixtures/chat/: what the mod's own chat code (mod/companion/*.js,
// loaded with test/fake host modules like test/mod.test.ts does) returns for a
// fixed set of inputs. The Rust crate `companion-chat` ports that code and must
// produce the same values. Also writes app/assets/roster.json from sprites.js.
//
//   node scripts/build-chat-goldens.ts           regenerate
//   node scripts/build-chat-goldens.ts --check   fail if stale

process.env.TZ = "UTC"; // turn labels are local time: pin it before any Date work

import { cpSync, mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync, existsSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const outDir = join(root, "app", "fixtures", "chat");
const rosterOut = join(root, "app", "assets", "roster.json");

async function loadMod(file: string): Promise<any> {
  const dir = mkdtempSync(join(tmpdir(), "companion-goldens-"));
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

const box = await loadMod("box.js");
const sprites = await loadMod("sprites.js");
const slash = await loadMod("slash-commands.js");
const refs = await loadMod("file-refs.js");
const rich = await import("../src/rich.ts");

const out: Record<string, unknown> = {};

// ---- display transforms on prompts (box.js parseItems → rich.ts) ----
const envelopes = [
  "plain text",
  "line one\r\nline two\rthree",
  '<hc from="t1h">Hello from Miso</hc>',
  '<hc from="vps/t7">remote</hc>',
  '<hc from="t1h"><hc from="t1h">nested</hc></hc>',
  '<hc from="t1h">two</hc> <hc from="t1h">messages</hc>',
  '<hc from="../t1">bad address</hc>',
  '<cross-session-message from="sess-1" from-name="Planner">\nhi there\n</cross-session-message>',
  "<cross-session-message from='a' from='b'>dup</cross-session-message>",
  '<cross-session-message to="x">no from</cross-session-message>',
  '<pasted_content id="ab12">\nonly paste\n</pasted_content>',
  'before\n<pasted_content id="ab12">\npasted\n</pasted_content>\nafter',
  'mismatch\n<pasted_content id="ab12">\nx\n</pasted_content id="cd34">',
  rich.imagePrompt("look", [{ path: "/s/attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png", preview: "" }]),
  rich.imagePrompt("", [
    { path: "/s/attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png", preview: "" },
    { path: "/s/attachments/companion/7c9e6679-7425-40de-944b-e07fc1f90ae7.png", preview: "" },
  ]),
  "text\n\nAttached images — open these files to inspect their visual contents:\n![Attached image](</etc/passwd>)",
];
out.transforms = envelopes.map((input) => ({
  input,
  cleanUserText: rich.cleanUserText(input),
  relayMessage: rich.relayMessage(input),
  splitImagePrompt: rich.splitImagePrompt(input),
}));
out.imagePrompt = rich.imagePrompt("hi", [{ path: "/a/attachments/companion/0f8fad5b-d9cb-469f-a165-70867728950e.png", preview: "x" }]);
// The whole prompt pipeline as the chat runs it, per agent.
const base = { v: 2, ts: 1, terminal: "t1", character: "miso", spawn: "s", parts: [] };
const promptLines = envelopes.flatMap((raw, i) =>
  ["claude", "codex"].map((agent) => JSON.stringify({ ...base, kind: "you", id: `p${i}-${agent}`, agent, raw, text: raw })),
);
promptLines.push(
  JSON.stringify({
    ...base,
    kind: "you",
    id: "with-sender",
    agent: "claude",
    raw: "x",
    text: "x",
    sender: { terminal: "t2", character: "mina" },
  }),
);
promptLines.push(
  JSON.stringify({ ...base, kind: "say", id: "say", agent: "claude", text: "a reply", parts: [{ t: "say", s: "a reply" }] }),
);
out.parsedPrompts = box.parseItems(promptLines.join("\n"));

// ---- portrait state: every combination that matters ----
const words = [undefined, "idle", "working", "blocked", "done", "error", "unknown"];
const portrait: unknown[] = [];
for (const word of words)
  for (const agent of [undefined, "working", "blocked", "done"])
    for (const fileStatus of [undefined, "working", "error"])
      for (const typing of [false, true])
        for (const linger of [false, true])
          for (const asking of [false, true]) {
            const term = word === undefined ? undefined : { status: { state: word } };
            portrait.push({
              word: word ?? null,
              agent: agent ?? null,
              fileStatus: fileStatus ?? null,
              typing,
              linger,
              asking,
              out: box.portraitState({ term, agent: agent ? { status: agent } : undefined, fileStatus, typing, linger, asking }),
            });
          }
portrait.push({
  word: "idle",
  report: "error",
  agent: null,
  fileStatus: null,
  typing: false,
  linger: false,
  asking: false,
  out: box.portraitState({ term: { status: { state: "idle" }, report: { state: "error" } } }),
});
out.portrait = portrait;

// ---- text effects ----
out.fx = ["rainbow", "wave", "shake", "pulse"].flatMap((fx) =>
  [null, 0, 137, 1000].flatMap((t) => [0, 1, 7, 40].map((i) => ({ fx, i, t, size: 27, out: box.fxLetter(fx, i, t, 27) }))),
);

// ---- turn labels (UTC) ----
const now = Date.UTC(2026, 10, 9, 18, 30);
out.turnLabels = [now - 60_000, Date.UTC(2026, 10, 9, 0, 5), Date.UTC(2026, 10, 8, 23, 59), Date.UTC(2026, 0, 1, 9, 7)].map((ts) => ({
  ts,
  now,
  out: box.turnLabel(ts, now),
}));

// ---- layout, on a deterministic proportional measure ----
const width = (cp: number) => (cp === 0x200c ? 0 : cp === 32 ? 4 : 5 + (cp % 4) + (cp > 0x2e80 ? 6 : 0));
const measure = (s: string) => {
  let w = 0;
  for (const ch of s) w += width(ch.codePointAt(0)!);
  return w;
};
const grid = (over: Record<string, unknown> = {}) => ({
  size: 16,
  small: 13,
  lineH: 23,
  smallLineH: 18,
  portraitBox: 204,
  smallBox: 108,
  smallSide: 96,
  textWidth: 260,
  youWidth: 200,
  measure,
  measureSmall: (s: string) => (measure(s) * 13) / 16,
  textPad: 24,
  plateH: 29,
  blockGap: 12,
  headGap: 21,
  indentStep: measure("    "),
  cellPad: 8,
  youPad: 12,
  sepH: 29,
  gap: 8,
  stage: true,
  shape: null,
  newestId: "m2",
  now,
  ...over,
});
const items = JSON.parse(readFileSync(join(root, "app/fixtures/expected/items-t1.json"), "utf8"));
const extra = [
  { kind: "say", id: "long", ts: now, parts: [{ t: "say", s: "x" }], blocks: [{ t: "p", spans: [{ s: "a".repeat(140) + " tail" }] }] },
  {
    kind: "say",
    id: "cjk",
    ts: now,
    parts: [{ t: "say", s: "x" }],
    blocks: [{ t: "p", spans: [{ s: "漢字かな交じり文 with fifty-five office affairs" }] }],
  },
  {
    kind: "say",
    id: "wide-table",
    ts: now,
    parts: [{ t: "say", s: "x" }],
    blocks: [
      {
        t: "table",
        header: true,
        rows: [
          [[{ s: "a very long header cell" }], [{ s: "another long header cell" }], [{ s: "third" }]],
          [[{ s: "1" }], [{ s: "2" }], [{ s: "3" }]],
        ],
      },
    ],
  },
  {
    kind: "say",
    id: "fx-wrap",
    ts: now,
    parts: [{ t: "say", s: "x" }],
    blocks: [{ t: "p", spans: [{ s: "so " }, { s: "very very happy to help you today", k: "fx", fx: "wave" }, { s: " ok" }] }],
  },
  {
    kind: "say",
    id: "parts-only",
    ts: now,
    face: "idle",
    parts: [
      { t: "say", s: "first line\n\nsecond line" },
      { t: "stage", s: "nods" },
    ],
  },
  {
    kind: "you",
    id: "multi",
    ts: now,
    parts: [{ t: "say", s: "line one\n    indented line that goes on and on past the edge\n\tand a tab" }],
  },
  {
    kind: "you",
    id: "pending",
    pending: true,
    parts: [{ t: "say", s: "on its way" }],
    attachments: [{ path: "/x.png", preview: "x.png" }],
  },
  {
    kind: "say",
    id: "with-activity",
    ts: now,
    parts: [{ t: "say", s: "x" }],
    activity: [{ id: "a", tool: "Bash", summary: "ls", outcome: "returned" }],
  },
];
const strip = (rows: any[]) => rows.map((r) => ({ ...r, item: r.item.id }));
out.layout = {
  rows: strip(box.layoutRows([...items, ...extra], grid())),
  noStage: strip(box.layoutRows(extra.slice(4, 5), grid({ stage: false }))),
  ligatures: strip(box.layoutRows(extra.slice(1, 2), grid({ shape: box.breakLigatures }))),
};
const typed = box.layoutRows(items.slice(2, 3), grid())[0].lines;
out.typewriter = { length: box.linesLength(typed), visible: [0, 1, 9, 30, 1000].map((n) => ({ n, lines: box.visibleRich(typed, n) })) };
out.partsToBlocks = box.partsToBlocks(extra[4].parts);

// ---- slash commands and file references ----
out.slash = {
  claude: slash.slashMatches("claude", "/"),
  codex: slash.slashMatches("codex", "/"),
  filtered: slash.slashMatches("claude", "/co"),
  none: slash.slashMatches("claude", "/co x"),
};
const refTexts = [
  "Changed `src/store.ts` and src/paths.ts:42 plus ./bin/waifu and [the guide](docs/GUIDE.md#L10).",
  "See file:///Users/x/proj/a.rs:3:7, https://example.com/x.ts and ~/notes.md, Makefile, Dockerfile.",
  "```\nsrc/ignored.ts\n```\nbut README.md counts; not a/b?c.ts nor v1.2 or 3.14.",
];
out.fileRefs = refTexts.map((text) => ({ text, refs: refs.fileReferences(text) }));

// ---- write ----
const files: Record<string, string> = {};
for (const [k, v] of Object.entries(out)) files[join(outDir, `${k}.json`)] = JSON.stringify(v, null, 2) + "\n";
files[rosterOut] =
  JSON.stringify({ portraitPx: sprites.PORTRAIT_PX, smallPx: sprites.SMALL_PX, characters: sprites.CHARACTERS }, null, 2) + "\n";

if (process.argv.includes("--check")) {
  const stale = Object.entries(files)
    .filter(([p, text]) => !existsSync(p) || readFileSync(p, "utf8") !== text)
    .map(([p]) => p.slice(root.length + 1));
  if (stale.length) {
    console.error(`stale: ${stale.join(", ")}. Regenerate: node scripts/build-chat-goldens.ts`);
    process.exit(1);
  }
  console.log("chat goldens are current");
} else {
  rmSync(outDir, { recursive: true, force: true });
  for (const [p, text] of Object.entries(files)) {
    mkdirSync(dirname(p), { recursive: true });
    writeFileSync(p, text);
  }
  console.log(`wrote ${Object.keys(files).length} files`);
}
