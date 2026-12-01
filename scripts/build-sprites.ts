// Builds the portraits and the character table the app reads.
//
// For every roster character, each state becomes a PORTRAIT_PX×PORTRAIT_PX
// PNG in app/assets/portraits/<id>/<state>.png:
//   - from art/portraits/<id>/<state>.png when that folder exists (your art;
//     `waifu art import` puts it there), or
//   - from the procedural faces in art/portrait.ts otherwise.
// The app draws them at half that size: exactly 1:1 on a 2x
// display, so pixel art stays crisp (GPUI samples images linearly).
//
//   npm run sprites            build portraits + app/assets/roster.json + previews/sheet.png
//   npm run sprites -- --check exit 1 if anything is stale (CI)

import { existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { BASE_ROSTER, DEFAULT_FONT, STATES, type Character } from "../src/roster/characters.ts";
import { BASE, LOOKS } from "../art/looks.ts";
import { SIZE, portrait } from "../art/portrait.ts";
import { decodePng, encodePng, preparePortrait, type Image } from "../src/png.ts";
import { walkCanvasSize } from "../src/walks.ts";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
export const PORTRAIT_PX = 384;
/** The small face on older chat boxes: drawn at half this, 1:1 on a 2x display. */
export const SMALL_PX = 192;
/** Optional extra frames: mouth open while a box types, eyes closed now and then. */
export const EXTRA_FRAMES = ["talk", "blink"] as const;
export const ART_DIR = join(root, "art/portraits");
export const WALKS_DIR = join(root, "art/walks");
/** Where the base cast's built art goes: portraits/, roster.json (and, from build-walks, walks/ and walk-bounds.json). */
export const ASSETS_DIR = join(root, "app/assets");

function proceduralImage(id: string, state: (typeof STATES)[number], artDir: string): Image {
  const look = LOOKS[id];
  if (!look) throw new Error(`${join(artDir, id)}/ doesn't exist, and art/looks.ts has no look for ${id}`);
  const pal = { ...BASE, ...look.colors };
  const g = portrait(look, state);
  const data = new Uint8Array(SIZE * SIZE * 4);
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) {
      const k = g[y][x];
      if (!k) continue;
      const hex = pal[k];
      data.set([parseInt(hex.slice(1, 3), 16), parseInt(hex.slice(3, 5), 16), parseInt(hex.slice(5, 7), 16), 255], (y * SIZE + x) * 4);
    }
  return { width: SIZE, height: SIZE, data };
}

export interface Built {
  /** Published path → PNG bytes. */
  files: Map<string, Buffer>;
  roster: string;
  report: string[];
}

/** Portraits and the character table for `roster` (the base cast, or a pack's characters with its own folders). */
export function build(artDir = ART_DIR, cast: readonly Character[] = BASE_ROSTER, walksDir = WALKS_DIR): Built {
  const files = new Map<string, Buffer>();
  const report: string[] = [];
  const chars: Record<string, unknown> = {};
  for (const c of cast) {
    const dir = join(artDir, c.id);
    const own = existsSync(dir);
    const frames: string[] = [];
    let source = "procedural 40×40";
    for (const state of [...STATES, ...EXTRA_FRAMES]) {
      const file = join(dir, `${state}.png`);
      let img: Image | null = null;
      if (own && existsSync(file)) img = decodePng(readFileSync(file));
      else if (own && (STATES as readonly string[]).includes(state))
        throw new Error(`${dir}/ has no ${state}.png (needs ${STATES.join(", ")})`);
      else if (!own && (STATES as readonly string[]).includes(state)) img = proceduralImage(c.id, state as (typeof STATES)[number], artDir);
      if (!img) continue;
      const p = preparePortrait(img, PORTRAIT_PX);
      if (own)
        source =
          p.kind === "pixel"
            ? `pixel art ${p.native.width}×${p.native.height} ×${p.factor}`
            : `illustration ${p.native.width}×${p.native.height}`;
      files.set(`${c.id}/${state}.png`, encodePng(p.image));
      files.set(`${c.id}/${state}.sm.png`, encodePng(preparePortrait(img, SMALL_PX).image));
      frames.push(state);
    }
    const font = c.font ?? DEFAULT_FONT;
    const walkManifest = join(walksDir, c.id, "manifest.json");
    const walkSize = existsSync(walkManifest) ? walkCanvasSize(JSON.parse(readFileSync(walkManifest, "utf8"))) / 2 : 72;
    chars[c.id] = {
      name: c.name,
      plate: c.plate,
      stage: c.stageDirections,
      frames,
      font: font.family,
      fontSize: font.size,
      ...("step" in font && font.step ? { fontStep: font.step } : {}),
      ...("ligatures" in font && font.ligatures === false ? { ligatures: false } : {}),
      ...(walkSize !== 72 ? { walkSize } : {}),
    };
    report.push(`${c.id}: ${source}; frames ${frames.join(", ")}`);
  }
  // What the app knows of each character (app/assets/roster.json). Portraits are portraits/<id>/<state>.png,
  // PORTRAIT_PX square, drawn at half size (1:1 on a 2x display).
  const roster = JSON.stringify({ portraitPx: PORTRAIT_PX, smallPx: SMALL_PX, characters: chars }, null, 2) + "\n";
  return { files, roster, report };
}

function sheet(b: Built, roster: readonly Character[] = BASE_ROSTER): Buffer {
  const cell = PORTRAIT_PX / 2,
    pad = 6;
  const cols = STATES.length + EXTRA_FRAMES.length;
  const w = cols * (cell + pad) + pad,
    h = roster.length * (cell + pad) + pad;
  const data = new Uint8Array(w * h * 4);
  for (let i = 0; i < w * h; i++) data.set([40, 40, 52, 255], i * 4);
  roster.forEach((c, row) => {
    [...STATES, ...EXTRA_FRAMES].forEach((s, col) => {
      const png = b.files.get(`${c.id}/${s}.png`);
      if (!png) return;
      const img = decodePng(png);
      for (let y = 0; y < cell; y++)
        for (let x = 0; x < cell; x++) {
          const o = (y * 2 * img.width + x * 2) * 4;
          if (img.data[o + 3] === 0) continue;
          const X = pad + col * (cell + pad) + x,
            Y = pad + row * (cell + pad) + y;
          data.set(img.data.subarray(o, o + 4), (Y * w + X) * 4);
        }
    });
  });
  return encodePng({ width: w, height: h, data });
}

/** Writes (or checks) `<out>/portraits` and `<out>/roster.json`. Returns the stale paths (in check mode, without writing). */
export function writeBuild(b: Built, check = false, out = ASSETS_DIR): string[] {
  const stale: string[] = [];
  const rosterPath = join(out, "roster.json");
  const portraits = join(out, "portraits");
  const want = new Map([...b.files].map(([k, v]) => [join(portraits, k), v]));
  const have = existsSync(portraits)
    ? readdirSync(portraits, { recursive: true, withFileTypes: true })
        .filter((e) => e.isFile())
        .map((e) => join(e.parentPath, e.name))
    : [];
  for (const [path, bytes] of want) {
    const cur = existsSync(path) ? readFileSync(path) : null;
    if (!cur || !cur.equals(bytes)) {
      stale.push(path);
      if (!check) {
        mkdirSync(dirname(path), { recursive: true });
        writeFileSync(path, bytes);
      }
    }
  }
  for (const path of have)
    if (!want.has(path)) {
      stale.push(path);
      if (!check) rmSync(path);
    }
  const current = existsSync(rosterPath) ? readFileSync(rosterPath, "utf8") : null;
  if (current !== b.roster) {
    stale.push(rosterPath);
    if (!check) {
      mkdirSync(out, { recursive: true });
      writeFileSync(rosterPath, b.roster);
    }
  }
  return stale;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const b = build();
  const check = process.argv.includes("--check");
  const stale = writeBuild(b, check);
  if (check) {
    if (stale.length) {
      console.error(`stale (run npm run sprites):\n  ${stale.map((p) => p.replace(root + "/", "")).join("\n  ")}`);
      process.exit(1);
    }
    console.log("portraits and roster.json are current");
  } else {
    mkdirSync(join(root, "previews"), { recursive: true });
    writeFileSync(join(root, "previews/sheet.png"), sheet(b));
    for (const line of b.report) console.log(line);
    console.log(`${stale.length} file(s) written to app/assets/portraits and app/assets/roster.json; previews/sheet.png`);
  }
}
