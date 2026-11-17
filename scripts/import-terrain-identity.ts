// One handoff per invocation. Preserve runtime art, anchors and contracts; source images are archived separately.
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { decodePng } from "../src/png.ts";
const source = process.argv[2];
if (!source) throw Error("Usage: node scripts/import-terrain-identity.ts <handoff> [--check]");
const manifest = JSON.parse(readFileSync(join(source, "asset_manifest.json"), "utf8"));
if (!/^[a-z_]+$/.test(manifest.biome)) throw Error("Invalid biome identifier");
const qa = JSON.parse(readFileSync(join(source, "QA_REPORT.json"), "utf8"));
if (manifest.assets.length !== 8) throw Error("Expected four materials and four edge fragments");
for (const a of manifest.assets) {
  if (!/^assets\/[a-z0-9_]+\.png$/.test(a.path)) throw Error(`Invalid asset path: ${a.path}`);
  const data = readFileSync(join(source, a.path)),
    p = decodePng(data);
  if (
    p.width !== 128 ||
    p.height !== 128 ||
    createHash("sha256").update(data).digest("hex") !== qa.assets.find((v: any) => v.path === a.path)?.sha256
  )
    throw Error(`Invalid asset: ${a.path}`);
  if (a.alpha === "opaque" && p.data.some((v, i) => i % 4 === 3 && v !== 255)) throw Error(`Transparent material: ${a.path}`);
  if (!a.anchor.every((v: number) => Number.isFinite(v) && v >= 0 && v <= 128)) throw Error(`Invalid anchor: ${a.path}`);
}
const dest = join("app/assets/terrain/identities", manifest.biome);
let count = 0;
function copy(path = "") {
  for (const f of readdirSync(join(source, path), { withFileTypes: true })) {
    if (f.name.startsWith(".")) continue;
    const file = join(path, f.name);
    if (path === "art" && /\.png$/i.test(f.name)) continue;
    if (f.isDirectory()) {
      copy(file);
      continue;
    }
    if (!f.isFile()) throw Error(`Unexpected link: ${file}`);
    const original = readFileSync(join(source, file));
    const bytes =
      file === "CHECKSUMS.sha256"
        ? Buffer.from(
            original
              .toString()
              .split("\n")
              .filter((line) => !/^\S+\s+art\/.*\.png$/i.test(line))
              .join("\n"),
          )
        : original;
    const out = join(dest, file);
    if (process.argv.includes("--check")) {
      if (!bytes.equals(readFileSync(out))) throw Error(`Changed source: ${file}`);
    } else {
      mkdirSync(dirname(out), { recursive: true });
      writeFileSync(out, bytes);
    }
    count++;
  }
}
copy();
console.log(`${manifest.biome}: verified 8 assets; ${process.argv.includes("--check") ? "checked" : "imported"} ${count} files.`);
