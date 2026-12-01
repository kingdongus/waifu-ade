// `waifu art import <dir>`: brings your portrait art into the repo.
//
// <dir>/<character>/<state>.png, where <character> is a roster id
// (src/roster/characters.ts) and <state> one of idle, working, blocked, done,
// error (required) or talk, blink (optional). Files are checked (decodable,
// all the same size, required states present), copied to
// art/portraits/<character>/, and the portraits the app draws are rebuilt.

import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, statSync } from "node:fs";
import { basename, join } from "node:path";
import { decodePng, preparePortrait } from "./png.ts";
import { BASE_ROSTER as ROSTER, STATES } from "./roster/characters.ts";
import { ART_DIR, EXTRA_FRAMES, PORTRAIT_PX, build, writeBuild } from "../scripts/build-sprites.ts";

const KNOWN = [...STATES, ...EXTRA_FRAMES] as string[];

export interface CharacterCheck {
  id: string;
  files: string[];
  size: string;
  kind: string;
  problems: string[];
  warnings: string[];
}

/** Checks one character folder without touching anything. */
export function checkCharacter(dir: string): CharacterCheck {
  const id = basename(dir);
  const out: CharacterCheck = { id, files: [], size: "", kind: "", problems: [], warnings: [] };
  if (!ROSTER.some((c) => c.id === id))
    out.problems.push(
      `"${id}" isn't in the roster (src/roster/characters.ts): add them there first, or rename the folder to one of ${ROSTER.map((c) => c.id).join(", ")}`,
    );
  const pngs = readdirSync(dir).filter((f) => f.toLowerCase().endsWith(".png"));
  for (const f of pngs) {
    const state = f.slice(0, -4).toLowerCase();
    if (!KNOWN.includes(state)) {
      out.warnings.push(`${f}: not a known state (${KNOWN.join(", ")}), skipped`);
      continue;
    }
    out.files.push(f);
  }
  for (const s of STATES) if (!out.files.some((f) => f.slice(0, -4).toLowerCase() === s)) out.problems.push(`missing ${s}.png`);
  const sizes = new Set<string>();
  for (const f of out.files) {
    try {
      const img = decodePng(readFileSync(join(dir, f)));
      sizes.add(`${img.width}×${img.height}`);
      const p = preparePortrait(img, PORTRAIT_PX);
      out.kind ||=
        p.kind === "pixel"
          ? `pixel art, ${p.native.width}×${p.native.height} native, ×${p.factor}`
          : `illustration ${img.width}×${img.height}, resampled`;
      if (p.kind === "illustration" && Math.max(img.width, img.height) < PORTRAIT_PX)
        out.warnings.push(`${f}: ${img.width}×${img.height} is smaller than ${PORTRAIT_PX} px and isn't pixel art, so it will look soft`);
      if (img.width !== img.height) out.warnings.push(`${f}: not square (${img.width}×${img.height}); it's centred with transparent bars`);
    } catch (e) {
      out.problems.push(`${f}: ${(e as Error).message}`);
    }
  }
  if (sizes.size > 1)
    out.problems.push(`files differ in size (${[...sizes].join(", ")}): every state needs the same canvas so the face doesn't jump`);
  out.size = [...sizes][0] ?? "";
  return out;
}

export function importArt(src: string, opts: { dryRun?: boolean } = {}): { checks: CharacterCheck[]; written: string[] } {
  if (!existsSync(src) || !statSync(src).isDirectory()) throw new Error(`no folder ${src}`);
  const dirs = readdirSync(src)
    .map((d) => join(src, d))
    .filter((d) => statSync(d).isDirectory() && !basename(d).startsWith("."));
  if (!dirs.length) throw new Error(`${src} has no character folders: expected ${src}/<character>/<state>.png`);
  const checks = dirs.map(checkCharacter);
  if (opts.dryRun || checks.some((c) => c.problems.length)) return { checks, written: [] };
  for (const c of checks) {
    const dest = join(ART_DIR, c.id);
    mkdirSync(dest, { recursive: true });
    for (const f of c.files) copyFileSync(join(src, c.id, f), join(dest, f.toLowerCase()));
  }
  const written = writeBuild(build());
  return { checks, written };
}

export function artStatus(): string[] {
  return build().report;
}
