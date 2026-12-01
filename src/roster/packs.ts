// Character packs: waifus a user defines outside this repository. A pack is a folder in
// `~/.config/waifu/packs/<pack>/` (docs/PACKS.md):
//
//   pack.json                      { "name": "…", "characters": [Character, …] }
//   portraits/<id>/<state>.png     idle, working, blocked, done, error; talk and blink optional
//   walks/<id>/sheet.png           a 4×4 walking sheet, and walks/<id>/manifest.json describing it
//   build/                         written by `waifu pack build`: what the app reads
//
// The base cast (src/roster/characters.ts) always wins: a pack character whose id or alias is taken is
// skipped and reported, so a pack can never replace a waifu that sessions are already keyed by.
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { waifuHome } from "../paths.ts";
import type { Character } from "./characters.ts";

export const ID = /^[a-z0-9][a-z0-9-]{0,63}$/;
/** Another name a waifu can be launched by (`--character`). */
const ALIAS = /^[a-z0-9][a-z0-9_-]{0,63}$/;

export interface Pack {
  /** The folder's name. */
  id: string;
  dir: string;
  name: string;
  characters: Character[];
}

export interface PackReport {
  packs: Pack[];
  /** One line each: what was skipped and why. */
  problems: string[];
}

export const packsDir = () => join(waifuHome(), "packs");

const text = (v: unknown, max = 4000) => typeof v === "string" && v.trim().length > 0 && v.length <= max;
const texts = (v: unknown) => Array.isArray(v) && v.length <= 32 && v.every((s) => text(s, 2000));

/** What is wrong with one character from a pack, or null when it can be used. */
export function characterProblem(c: unknown): string | null {
  if (!c || typeof c !== "object") return "not an object";
  const o = c as Record<string, unknown>;
  if (typeof o.id !== "string" || !ID.test(o.id)) return `id must be lower-case letters, digits and dashes (got ${JSON.stringify(o.id)})`;
  if (!text(o.name, 60)) return "name is missing or longer than 60 characters";
  if (typeof o.plate !== "string" || !/^#[0-9a-fA-F]{6}$/.test(o.plate)) return "plate must be a colour like #FFD06A";
  for (const k of ["tagline", "personality", "avoid"]) if (!text(o[k])) return `${k} is missing`;
  for (const k of ["idioms", "examples", "stageDirections"]) if (!texts(o[k])) return `${k} must be a list of short texts`;
  if (o.aliases !== undefined && !(Array.isArray(o.aliases) && o.aliases.every((a) => typeof a === "string" && ALIAS.test(a))))
    return "aliases must be lower-case names (letters, digits, - and _)";
  if (o.font !== undefined) {
    const f = o.font as Record<string, unknown>;
    if (!f || !text(f.family, 80) || typeof f.size !== "number" || f.size < 8 || f.size > 64)
      return "font needs a family and a size between 8 and 64";
    if (f.step !== undefined && (typeof f.step !== "number" || f.step <= 0)) return "font.step must be a positive number";
    if (f.ligatures !== undefined && typeof f.ligatures !== "boolean") return "font.ligatures must be true or false";
  }
  if (
    o.effects !== undefined &&
    !(
      Array.isArray(o.effects) &&
      o.effects.every((e) => e && text((e as { use?: unknown }).use, 40) && text((e as { when?: unknown }).when, 400))
    )
  )
    return "effects must be a list of { use, when }";
  return null;
}

/** Where a pack's characters are read from: what the user writes, or what `waifu pack build` checked and wrote. */
export type PackSource = "pack.json" | "build/characters.json";

/**
 * Every pack in `dir`, after the base cast: valid characters with free ids, and what was skipped. The cast
 * (src/roster/characters.ts) reads `build/characters.json`, so the CLI knows the same waifus the app draws
 * (it reads only `build/`); `waifu pack` reads `pack.json`. Never throws: a broken pack is a problem line.
 */
export function readPacks(base: readonly Character[], dir = packsDir(), source: PackSource = "pack.json"): PackReport {
  const taken = new Set(base.flatMap((c) => [c.id, ...(c.aliases ?? [])]));
  const packs: Pack[] = [];
  const problems: string[] = [];
  let names: string[] = [];
  try {
    names = readdirSync(dir, { withFileTypes: true })
      .filter((e) => e.isDirectory() || e.isSymbolicLink())
      .map((e) => e.name)
      .sort();
  } catch {
    return { packs, problems };
  }
  for (const id of names) {
    const packDir = join(dir, id);
    const file = join(packDir, source);
    if (!existsSync(file)) continue;
    if (!ID.test(id)) {
      problems.push(`${id}: a pack's folder name must be lower-case letters, digits and dashes`);
      continue;
    }
    let raw: { name?: unknown; characters?: unknown };
    try {
      raw = JSON.parse(readFileSync(file, "utf8"));
    } catch (e) {
      problems.push(`${id}: ${source} is not valid JSON (${(e as Error).message})`);
      continue;
    }
    if (!raw || typeof raw !== "object" || !Array.isArray(raw.characters)) {
      problems.push(`${id}: ${source} has no "characters" list`);
      continue;
    }
    const characters: Character[] = [];
    for (const [i, c] of raw.characters.entries()) {
      const problem = characterProblem(c);
      const label = typeof (c as { id?: unknown })?.id === "string" ? (c as { id: string }).id : `#${i + 1}`;
      if (problem) {
        problems.push(`${id}/${label}: ${problem}`);
        continue;
      }
      const ch = c as Character;
      const clash = [ch.id, ...(ch.aliases ?? [])].find((k) => taken.has(k));
      if (clash) {
        problems.push(`${id}/${ch.id}: "${clash}" is already a waifu's id or alias`);
        continue;
      }
      for (const k of [ch.id, ...(ch.aliases ?? [])]) taken.add(k);
      characters.push(ch);
    }
    packs.push({ id, dir: packDir, name: text(raw.name, 80) ? String(raw.name) : id, characters });
  }
  return { packs, problems };
}
