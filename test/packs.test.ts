import { test } from "node:test";
import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";
import { BASE_ROSTER } from "../src/roster/characters.ts";
import { characterProblem, readPacks } from "../src/roster/packs.ts";
import { buildPack } from "../src/pack-command.ts";

const root = resolve(import.meta.dirname, "..");
const mina = BASE_ROSTER.find((c) => c.id === "mina")!;

function pack(dir: string, id: string, characters: unknown[]): string {
  const packDir = join(dir, id);
  mkdirSync(packDir, { recursive: true });
  writeFileSync(join(packDir, "pack.json"), JSON.stringify({ name: `Pack ${id}`, characters }));
  return packDir;
}

test("a pack adds valid waifus and skips what is broken or already taken", () => {
  const dir = mkdtempSync(join(tmpdir(), "waifu-packs-"));
  pack(dir, "alpha", [
    { ...mina, id: "astrid", name: "Astrid", aliases: ["astrid_two"] },
    { ...mina, id: "mina" },
    { ...mina, id: "other", aliases: ["nyarlathotep"] },
    { ...mina, id: "No Caps" },
    { ...mina, id: "no-plate", plate: "blue" },
  ]);
  pack(dir, "beta", [
    { ...mina, id: "astrid" },
    { ...mina, id: "bea", name: "Bea" },
  ]);
  mkdirSync(join(dir, "Bad Name"));
  writeFileSync(join(dir, "Bad Name", "pack.json"), "{}");
  mkdirSync(join(dir, "broken"));
  writeFileSync(join(dir, "broken", "pack.json"), "{ not json");
  mkdirSync(join(dir, "empty"));
  writeFileSync(join(dir, "empty", "pack.json"), "null");
  mkdirSync(join(dir, "no-manifest"));
  const { packs, problems } = readPacks(BASE_ROSTER, dir);
  assert.deepEqual(
    packs.map((p) => [p.id, p.characters.map((c) => c.id)]),
    [
      ["alpha", ["astrid"]],
      ["beta", ["bea"]],
    ],
  );
  assert.equal(packs[0].name, "Pack alpha");
  for (const expected of [
    /alpha\/mina: "mina" is already/,
    /alpha\/other: "nyarlathotep" is already/,
    /alpha\/No Caps: id must be/,
    /alpha\/no-plate: plate/,
    /beta\/astrid: "astrid" is already/,
    /Bad Name: a pack's folder name/,
    /broken: pack.json is not valid JSON/,
    /empty: pack.json has no "characters" list/,
  ])
    assert.ok(
      problems.some((p) => expected.test(p)),
      `${expected} in ${problems.join("; ")}`,
    );
  assert.equal(problems.length, 8);
  assert.deepEqual(readPacks(BASE_ROSTER, join(dir, "missing")), { packs: [], problems: [] });
});

test("every waifu of the base cast would pass as a pack character", () => {
  for (const c of BASE_ROSTER) assert.equal(characterProblem(c), null, c.id);
});

test("a built pack holds the same art the base cast's build makes from the same sources", () => {
  const dir = mkdtempSync(join(tmpdir(), "waifu-packs-"));
  const packDir = pack(dir, "copy", [{ ...mina, id: "mina-copy", name: "Mina Copy" }]);
  cpSync(join(root, "art/portraits/mina"), join(packDir, "portraits/mina-copy"), { recursive: true });
  cpSync(join(root, "art/walks/mina"), join(packDir, "walks/mina-copy"), { recursive: true });
  const [loaded] = readPacks(BASE_ROSTER, dir).packs;
  assert.deepEqual(readPacks(BASE_ROSTER, dir, "build/characters.json").packs, [], "not in the cast before its build");
  assert.ok(buildPack(loaded).length > 0);
  assert.deepEqual(
    readPacks(BASE_ROSTER, dir, "build/characters.json").packs.map((p) => p.characters.map((c) => c.name)),
    [["Mina Copy"]],
    "in the cast after it",
  );
  assert.deepEqual(buildPack(loaded, true), [], "a second build finds nothing stale");
  const built = join(packDir, "build");
  for (const file of [
    "portraits/mina-copy/idle.png",
    "portraits/mina-copy/blink.sm.png",
    "walks/mina-copy/down-0.png",
    "walks/mina-copy/up-3-hover.png",
  ])
    assert.ok(readFileSync(join(built, file)).equals(readFileSync(join(root, "app/assets", file.replace("mina-copy", "mina")))), file);
  const roster = JSON.parse(readFileSync(join(built, "roster.json"), "utf8"));
  const base = JSON.parse(readFileSync(join(root, "app/assets/roster.json"), "utf8"));
  assert.deepEqual(roster.characters["mina-copy"], { ...base.characters.mina, name: "Mina Copy" });
  const bounds = JSON.parse(readFileSync(join(built, "walk-bounds.json"), "utf8"));
  assert.deepEqual(bounds["mina-copy"], JSON.parse(readFileSync(join(root, "app/assets/walk-bounds.json"), "utf8")).mina);
});

test("a pack without art fails its build with what is missing, and writes no roster", () => {
  const dir = mkdtempSync(join(tmpdir(), "waifu-packs-"));
  const packDir = pack(dir, "bare", [{ ...mina, id: "bare-waifu" }]);
  const [loaded] = readPacks(BASE_ROSTER, dir).packs;
  assert.throws(() => buildPack(loaded), /walks\/bare-waifu\/ needs sheet.png and manifest.json/);
  assert.throws(() => readFileSync(join(packDir, "build/roster.json")));
});

test("the CLI finds a built pack's waifus by id and alias, and an unbuilt change only after a build", () => {
  const home = mkdtempSync(join(tmpdir(), "waifu-home-"));
  const packDir = pack(join(home, "packs"), "mine", [{ ...mina, id: "astrid", name: "Astrid", aliases: ["star"] }]);
  cpSync(join(root, "art/portraits/mina"), join(packDir, "portraits/astrid"), { recursive: true });
  cpSync(join(root, "art/walks/mina"), join(packDir, "walks/astrid"), { recursive: true });
  const run = (...args: string[]) =>
    spawnSync(process.execPath, ["--disable-warning=ExperimentalWarning", join(root, "src/cli.ts"), ...args], {
      env: { ...process.env, WAIFU_HOME: home, HC_TERMINAL_ID: "" },
      encoding: "utf8",
    });
  assert.notEqual(run("persona", "star").status, 0, "not a waifu before the build");
  assert.match(run("pack", "list").stdout, /new or changed since the last build: astrid/);
  assert.equal(run("pack", "build", "mine").status, 0);
  const persona = run("persona", "star");
  assert.equal(persona.status, 0, persona.stderr);
  assert.match(persona.stdout, /Astrid/);
  const list = run("pack", "list");
  assert.match(list.stdout, /mine: Pack mine — 1 waifu/);
  assert.doesNotMatch(list.stdout, /since the last build/);
  // A broken pack.json leaves the built waifus as they were, for the CLI and the app alike.
  writeFileSync(join(packDir, "pack.json"), "null");
  assert.match(run("persona", "star").stdout, /Astrid/);
  assert.match(run("pack", "list").stdout, /skipped: mine: pack.json has no "characters" list/);
});
