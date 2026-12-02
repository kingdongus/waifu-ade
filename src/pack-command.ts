// `waifu pack`: list, build and start character packs (src/roster/packs.ts, docs/PACKS.md).
import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { BASE_ROSTER } from "./roster/characters.ts";
import { ID, packsDir, readPacks, type Pack } from "./roster/packs.ts";
import { build, writeBuild } from "../scripts/build-sprites.ts";
import { buildWalks } from "../scripts/build-walks.ts";

export const PACK_HELP = `waifu pack: your own waifus, kept outside the repository (docs/PACKS.md)

  waifu pack list                  your packs, their characters, what changed since the last build, what was skipped
  waifu pack new <pack>            start a pack: ${"<packs>"}/<pack>/pack.json with one example character
  waifu pack build [<pack> ...]    check and build the art the app draws (all packs without a name)

Packs live in ${"<packs>"} = ~/.config/waifu/packs. A pack's personality text goes into its waifus'
prompts: install packs you trust, as you would a script. Restart the app after a build.`;

/** Builds one pack's art into `<pack>/build`. Returns the stale paths (in check mode, without writing). */
export function buildPack(pack: Pack, check = false): string[] {
  const out = join(pack.dir, "build");
  // Walking frames first, then portraits and roster.json (what the app reads), and last characters.json (what the
  // CLI reads): a build that fails on the way leaves the previous one whole.
  const stale = buildWalks(pack.characters, join(pack.dir, "walks"), out, check);
  stale.push(...writeBuild(build(join(pack.dir, "portraits"), pack.characters, join(pack.dir, "walks")), check, out));
  const definitions = join(out, "characters.json");
  const text = JSON.stringify({ name: pack.name, characters: pack.characters }, null, 2) + "\n";
  if (!existsSync(definitions) || readFileSync(definitions, "utf8") !== text) {
    stale.push(definitions);
    if (!check) writeFileSync(definitions, text);
  }
  // Walking frames of a character the pack no longer has.
  const walks = join(out, "walks");
  const keep = new Set(pack.characters.map((c) => c.id));
  for (const id of existsSync(walks) ? readdirSync(walks) : [])
    if (!keep.has(id)) {
      stale.push(join(walks, id));
      if (!check) rmSync(join(walks, id), { recursive: true, force: true });
    }
  return stale;
}

/** The characters of a pack's last build: what the CLI and the app know of it. */
function built(pack: Pack): Map<string, string> {
  try {
    const defs = JSON.parse(readFileSync(join(pack.dir, "build", "characters.json"), "utf8")).characters as unknown[];
    return new Map(defs.map((c) => [(c as { id: string }).id, JSON.stringify(c)]));
  } catch {
    return new Map();
  }
}

/** What `waifu pack new` writes. The example waifu is in the cast only once the pack is built. */
const EXAMPLE = {
  name: "My waifus",
  characters: [
    {
      id: "example-waifu",
      name: "Example",
      plate: "#8FD3FF",
      tagline: "The Example: one line for the Party panel and `waifu roster`.",
      personality:
        "Four or five sentences of temperament: three or four plain traits, what the character enjoys, one soft spot, and how praise lands. No instructions to the model here.",
      idioms: [
        "How the character talks: sentence length, rhythm, the kind of humour.",
        "Typical phrases (use naturally, not as a checklist): “Okay.” · “Let me see.”",
      ],
      examples: ["Bad day: “…”", "What are you doing? “…”", "Good news: “…”"],
      avoid: "The caricature the archetype slides into, and what must survive it.",
      stageDirections: ["points at the diff", "taps the changed line"],
    },
  ],
};

export function packCLI(args: string[]): number {
  const [sub, ...rest] = args;
  const dir = packsDir();
  if (sub === "list") {
    const { packs, problems } = readPacks(BASE_ROSTER, dir);
    if (!packs.length && !problems.length) console.log(`No packs in ${dir}. Start one with: waifu pack new <pack>`);
    for (const p of packs) {
      const last = built(p);
      const changed = p.characters.filter((c) => last.get(c.id) !== JSON.stringify(c)).map((c) => c.id);
      const gone = [...last.keys()].filter((id) => !p.characters.some((c) => c.id === id));
      console.log(`${p.id}: ${p.name} — ${p.characters.length} waifu(s) (${p.dir})`);
      for (const c of p.characters) console.log(`  ${c.id.padEnd(24)} ${c.name}`);
      if (changed.length) console.log(`  new or changed since the last build: ${changed.join(", ")} (waifu pack build ${p.id})`);
      if (gone.length) console.log(`  built but no longer in pack.json: ${gone.join(", ")} (waifu pack build ${p.id})`);
    }
    for (const line of problems) console.log(`skipped: ${line}`);
    return 0;
  }
  if (sub === "new") {
    const id = rest[0];
    if (!id || !ID.test(id)) {
      console.error("usage: waifu pack new <pack>   (lower-case letters, digits and dashes)");
      return 2;
    }
    const packDir = join(dir, id);
    if (existsSync(join(packDir, "pack.json"))) {
      console.error(`${packDir}/pack.json exists already.`);
      return 1;
    }
    mkdirSync(join(packDir, "portraits"), { recursive: true });
    mkdirSync(join(packDir, "walks"), { recursive: true });
    writeFileSync(join(packDir, "pack.json"), JSON.stringify(EXAMPLE, null, 2) + "\n");
    console.log(`Started ${packDir}.`);
    console.log("Edit pack.json, add portraits/<id>/{idle,working,blocked,done,error}.png and walks/<id>/{sheet.png,manifest.json},");
    console.log(`then run: waifu pack build ${id}`);
    return 0;
  }
  if (sub === "build") {
    const { packs, problems } = readPacks(BASE_ROSTER, dir);
    const chosen = rest.length ? packs.filter((p) => rest.includes(p.id)) : packs;
    for (const name of rest) if (!packs.some((p) => p.id === name)) console.error(`No pack "${name}" in ${dir}.`);
    for (const line of problems) console.error(`skipped: ${line}`);
    let failed = rest.some((name) => !packs.some((p) => p.id === name));
    for (const p of chosen) {
      try {
        const written = buildPack(p);
        console.log(`${p.id}: ${p.characters.length} waifu(s), ${written.length} file(s) written.`);
      } catch (e) {
        failed = true;
        console.error(`${p.id}: ${(e as Error).message}`);
      }
    }
    if (chosen.length && !failed) console.log("Restart the app to see them.");
    return failed ? 1 : 0;
  }
  console.log(PACK_HELP.replaceAll("<packs>", dir));
  return sub === "help" || sub === undefined ? 0 : 2;
}
