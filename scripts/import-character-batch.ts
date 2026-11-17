// Copy supplied art unchanged, validating the entire batch before any writes.
// node scripts/import-character-batch.ts <manifest.json> <source-directory> [--check]
import { readFileSync, writeFileSync, mkdirSync, existsSync } from "node:fs";
import { resolve, join, dirname, relative, isAbsolute } from "node:path";
import { pathToFileURL } from "node:url";
import { decodePng } from "../src/png.ts";
import { ROSTER } from "../src/roster/characters.ts";

interface Batch {
  source: string;
  portraits: Record<string, string>;
  characters: {
    id: string;
    portraits?: string;
    /** Explicit replacements for unavailable expressions, relative to portraits. */
    portraitFiles?: Partial<Record<string, string>>;
    sheet: string;
    cell: number;
    height?: number;
    registration?: "authored";
    anchor?: { x: number; y: number };
    durationMs?: number;
    rowCuts?: number[];
    variants?: { sheet: string; cell: number }[];
  }[];
}

function beneath(root: string, path: string): string {
  const result = resolve(root, path),
    rel = relative(root, result);
  if (rel === ".." || rel.startsWith("../") || isAbsolute(rel)) throw Error(`Path outside batch: ${path}`);
  return result;
}

/** Return the checked files first so an incomplete kit cannot partially replace the cast. */
export function prepareBatch(manifest: string, source: string): Map<string, Uint8Array> {
  const batch = JSON.parse(readFileSync(manifest, "utf8")) as Batch;
  const files = new Map<string, Uint8Array>();
  const ids = new Set<string>();
  const read = (path: string) => readFileSync(beneath(source, path));
  const sheet = (path: string, cell: number, height = cell) => {
    if (![16, 32, 64, 128].includes(cell) || ![16, 32, 64, 128].includes(height)) throw Error(`Unsupported frame size: ${path}`);
    const bytes = read(path),
      image = decodePng(bytes);
    if (image.width !== cell * 4 || image.height !== height * 4) throw Error(`Expected a 4×4 atlas: ${path}`);
    for (let row = 0; row < 4; row++)
      for (let col = 0; col < 4; col++) {
        let opaque = 0;
        for (let y = 0; y < height; y++)
          for (let x = 0; x < cell; x++) {
            const alpha = image.data[((row * height + y) * image.width + col * cell + x) * 4 + 3];
            if (alpha !== 0 && alpha !== 255) throw Error(`Non-pixel alpha in ${path}`);
            if (alpha) opaque++;
          }
        if (!opaque || opaque === cell * height) throw Error(`Missing sprite or transparency: ${path} (${col},${row})`);
      }
    return bytes;
  };
  for (const c of batch.characters) {
    if (!ROSTER.some((r) => r.id === c.id) || ids.has(c.id)) throw Error(`Unknown or repeated character: ${c.id}`);
    ids.add(c.id);
    if (c.portraits) {
      if (Object.values(batch.portraits).sort().join() !== "blink,blocked,done,error,idle,talk,working")
        throw Error("Expected seven portrait states");
      if (Object.keys(c.portraitFiles ?? {}).some((state) => !Object.values(batch.portraits).includes(state)))
        throw Error(`Unknown portrait state: ${c.id}`);
      for (const [file, state] of Object.entries(batch.portraits)) {
        const bytes = read(`${c.portraits}/${c.portraitFiles?.[state] ?? file}`),
          image = decodePng(bytes);
        if (image.width !== 256 || image.height !== 256) throw Error(`Expected 256×256 portrait: ${c.id}/${file}`);
        files.set(`art/portraits/${c.id}/${state}.png`, bytes);
      }
    }
    files.set(`art/walks/${c.id}/sheet.png`, sheet(c.sheet, c.cell, c.height));
    const meta = {
      id: c.id,
      source: `${batch.source}/${c.sheet}`,
      atlas: "sheet.png",
      frameWidth: c.cell,
      frameHeight: c.height ?? c.cell,
      imageWidth: c.cell * 4,
      imageHeight: (c.height ?? c.cell) * 4,
      columns: 4,
      rows: 4,
      directionOrder: ["down", "left", "right", "up"],
      directionRows: { down: 0, left: 1, right: 2, up: 3 },
      framesPerDirection: 4,
      durationMs: c.durationMs ?? 180,
      filtering: "nearest-neighbor",
      anchor: c.anchor ?? { x: c.cell / 2, y: (c.height ?? c.cell) - 1 },
      ...(c.registration ? { registration: c.registration } : {}),
      ...(c.rowCuts ? { rowCuts: c.rowCuts } : {}),
    };
    files.set(`art/walks/${c.id}/manifest.json`, Buffer.from(JSON.stringify(meta, null, 2) + "\n"));
    const variants = new Set<number>();
    for (const v of c.variants || []) {
      if (variants.has(v.cell) || v.cell === c.cell) throw Error(`Repeated walking variant: ${c.id}`);
      variants.add(v.cell);
      files.set(`art/walks/${c.id}/variants/${v.cell}.png`, sheet(v.sheet, v.cell));
    }
  }
  return files;
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const [manifest, source, flag] = process.argv.slice(2);
  if (!manifest || !source || (flag && flag !== "--check"))
    throw Error("Usage: import-character-batch.ts <manifest.json> <source-directory> [--check]");
  const files = prepareBatch(resolve(manifest), resolve(source));
  const root = resolve(import.meta.dirname, "..");
  const stale: string[] = [];
  for (const [file, bytes] of files) {
    const out = join(root, file);
    if (existsSync(out) && readFileSync(out).equals(bytes)) continue;
    if (flag === "--check") stale.push(file);
    else {
      mkdirSync(dirname(out), { recursive: true });
      writeFileSync(out, bytes);
    }
  }
  if (stale.length) throw Error(`Imported files differ from the batch:\n${stale.join("\n")}`);
  console.log(`${files.size} character source files ${flag === "--check" ? "verified" : "imported"}.`);
}
