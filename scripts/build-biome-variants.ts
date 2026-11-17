// Exact horizontal mirrors: no resampling or changes to the original art.
import { readFileSync, writeFileSync, readdirSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { decodePng, encodePng } from "../src/png.ts";
export function buildBiomeVariants(check = false) {
  const root = resolve(import.meta.dirname, "../mod/companion/biomes");
  let count = 0;
  for (const dir of readdirSync(root, { withFileTypes: true }).filter((d) => d.isDirectory())) {
    for (const name of readdirSync(join(root, dir.name)).filter(
      (n) => n.endsWith(".png") && !n.startsWith("fauna-") && !n.endsWith("-mirror.png"),
    )) {
      const original = decodePng(readFileSync(join(root, dir.name, name))),
        data = new Uint8Array(original.data.length);
      for (let y = 0; y < original.height; y++)
        for (let x = 0; x < original.width; x++) {
          const from = (y * original.width + x) * 4,
            to = (y * original.width + original.width - 1 - x) * 4;
          data.set(original.data.subarray(from, from + 4), to);
        }
      const file = join(root, dir.name, name.replace(/\.png$/, "-mirror.png")),
        bytes = encodePng({ ...original, data });
      if (!existsSync(file) || !readFileSync(file).equals(bytes)) {
        if (check) throw Error(`Stale biome mirror: ${file}`);
        writeFileSync(file, bytes);
      }
      count++;
    }
  }
  console.log(`${count} foliage mirrors ${check ? "verified" : "built"}.`);
}
if (process.argv[1] && resolve(process.argv[1]) === import.meta.filename) buildBiomeVariants(process.argv.includes("--check"));
