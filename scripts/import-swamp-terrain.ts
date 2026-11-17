// Preserve the supplied material patches and straight-alpha bank artwork.
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { decodePng } from "../src/png.ts";
const source = process.argv[2];
if (!source) throw Error("Usage: node scripts/import-swamp-terrain.ts <handoff> [--check]");
const dest = "app/assets/terrain/swamp_identity";
const manifest = JSON.parse(readFileSync(join(source, "asset_manifest.json"), "utf8"));
const qa = JSON.parse(readFileSync(join(source, "QA_REPORT.json"), "utf8"));
const files = new Map<string, Uint8Array>();
for (const a of manifest.assets) {
  if (!/^assets\/[a-z0-9_]+\.png$/.test(a.path)) throw Error(`Invalid asset ${a.path}`);
  const bytes = readFileSync(join(source, a.path)),
    p = decodePng(bytes);
  const check = qa.assets.find((v: any) => v.path === a.path);
  if (p.width !== 128 || p.height !== 128 || createHash("sha256").update(bytes).digest("hex") !== check?.sha256)
    throw Error(`Invalid dimensions/checksum: ${a.path}`);
  if (a.alpha === "opaque" && p.data.some((v, i) => i % 4 === 3 && v !== 255)) throw Error(`Transparent ground: ${a.path}`);
  files.set(a.path, bytes);
}
for (const f of [
  "README.md",
  "asset_manifest.json",
  "swamp_profile.json",
  "QA_REPORT.json",
  "CHECKSUMS.sha256",
  "docs/DEVELOPER_HANDOVER.md",
  "docs/ACCEPTANCE.md",
  "docs/ART_DIRECTION.md",
  "docs/ASSET_GUIDE.md",
  "references/SHARED_GEOMETRY_CONTRACT.md",
  "references/SHARED_GEOMETRY_ACCEPTANCE.md",
  "references/TERRAIN_MATERIAL_CONTRACT.md",
  "references/FOLIAGE_CONTRACT.md",
  "references/SPIRE_CONTRACT.md",
  "references/existing_swamp_foliage_manifest.json",
  "references/existing_swamp_tiles_manifest.json",
  "references/existing_spires_manifest.json",
  "art/PROMPTS.md",
]) {
  const original = readFileSync(join(source, f));
  files.set(
    f,
    f === "CHECKSUMS.sha256"
      ? Buffer.from(
          original
            .toString()
            .split("\n")
            .filter((line) => !/^\S+\s+art\/.*\.png$/i.test(line))
            .join("\n"),
        )
      : original,
  );
}
for (const [file, bytes] of files) {
  const out = join(dest, file);
  if (process.argv.includes("--check")) {
    if (!Buffer.from(bytes).equals(readFileSync(out))) throw Error(`Out of date: ${out}`);
  } else {
    mkdirSync(dirname(out), { recursive: true });
    writeFileSync(out, bytes);
  }
}
console.log(
  `Verified ${manifest.assets.length} swamp assets; ${process.argv.includes("--check") ? "checked" : "imported"} ${files.size} files.`,
);
