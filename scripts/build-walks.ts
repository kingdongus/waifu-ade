// Preserve imported atlases; generate crisp 2x display frames and silhouette highlights.
//   npm run walks            the base cast: art/walks → app/assets/walks and app/assets/walk-bounds.json
//   npm run walks -- --check exit 1 if anything is stale (CI)
import { readFileSync, writeFileSync, mkdirSync, existsSync } from "node:fs";
import { join } from "node:path";
import { BASE_ROSTER, type Character } from "../src/roster/characters.ts";
import { decodePng, encodePng } from "../src/png.ts";
import { registerWalks, walkingFrame } from "../src/walks.ts";
const root = join(import.meta.dirname, "..");

/**
 * Walking frames for `roster` from `<source>/<id>/{sheet.png,manifest.json}` into `<out>/walks/<id>/` and
 * `<out>/walk-bounds.json`. Returns the stale paths (in check mode, without writing).
 */
export function buildWalks(
  roster: readonly Pick<Character, "id">[],
  source: string,
  out: string,
  check = false,
  log: (line: string) => void = () => {},
): string[] {
  const stale: string[] = [];
  const bounds: Record<string, Record<string, number[]>> = {};
  for (const c of roster) {
    bounds[c.id] = {};
    const dir = join(source, c.id);
    if (!existsSync(join(dir, "manifest.json")) || !existsSync(join(dir, "sheet.png")))
      throw new Error(`${dir}/ needs sheet.png and manifest.json (a 4×4 walking sheet)`);
    const meta = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8")),
      sheet = decodePng(readFileSync(join(dir, "sheet.png")));
    const registration = registerWalks(sheet, meta);
    if (registration.corrected && !check) log(`${c.id}: corrected ${registration.drift.toFixed(1)}px source packing drift`);
    for (const direction of ["down", "left", "right", "up"])
      for (let frame = 0; frame < 4; frame++) {
        // Common padded canvas; preserve relative sizes (Maurice 16px, cast 32px, Gilgamesh 64px).
        const { width: size, data } = walkingFrame(sheet, meta, registration, direction, frame);
        let left = size,
          top = size,
          right = 0,
          bottom = 0;
        for (let y = 0; y < size; y++)
          for (let x = 0; x < size; x++)
            if (data[(y * size + x) * 4 + 3]) {
              left = Math.min(left, x);
              top = Math.min(top, y);
              right = Math.max(right, x + 1);
              bottom = Math.max(bottom, y + 1);
            }
        bounds[c.id][`${direction}-${frame}`] = [left / 2, top / 2, (right - left) / 2, (bottom - top) / 2];
        const highlighted = new Uint8Array(data);
        for (let y = 0; y < size; y++)
          for (let x = 0; x < size; x++)
            if (!data[(y * size + x) * 4 + 3]) {
              let near = false;
              for (let dy = -3; dy <= 3 && !near; dy++)
                for (let dx = -3; dx <= 3; dx++)
                  if (
                    dx * dx + dy * dy <= 9 &&
                    x + dx >= 0 &&
                    x + dx < size &&
                    y + dy >= 0 &&
                    y + dy < size &&
                    data[((y + dy) * size + x + dx) * 4 + 3]
                  ) {
                    near = true;
                    break;
                  }
              if (near) highlighted.set([255, 222, 64, 255], (y * size + x) * 4);
            }
        for (const [suffix, pixels] of [
          ["", data],
          ["-hover", highlighted],
        ] as const) {
          const file = join(out, "walks", c.id, `${direction}-${frame}${suffix}.png`),
            bytes = encodePng({ width: size, height: size, data: pixels });
          if (!existsSync(file) || !readFileSync(file).equals(bytes)) {
            stale.push(file);
            if (!check) {
              mkdirSync(join(file, ".."), { recursive: true });
              writeFileSync(file, bytes);
            }
          }
        }
      }
  }
  // Each walking frame's opaque pixel bounds, in logical pixels: what the app reads to keep a walker on its ground.
  const boundsFile = join(out, "walk-bounds.json"),
    boundsText = JSON.stringify(bounds) + "\n";
  if (!existsSync(boundsFile) || readFileSync(boundsFile, "utf8") !== boundsText) {
    stale.push(boundsFile);
    if (!check) {
      mkdirSync(out, { recursive: true });
      writeFileSync(boundsFile, boundsText);
    }
  }
  return stale;
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const check = process.argv.includes("--check");
  const stale = buildWalks(BASE_ROSTER, join(root, "art/walks"), join(root, "app/assets"), check, console.log);
  if (check && stale.length) {
    for (const path of stale) console.error(`Stale: ${path}`);
    process.exitCode = 1;
  } else
    console.log(
      `${BASE_ROSTER.length} walking sets ${check ? "verified" : "built"} (four directions, four frames, silhouette highlights).`,
    );
}
