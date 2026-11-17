// Import the delivered native artwork unchanged. Source illustrations and
// cutout masks are authoring inputs, never applied to runtime pixels again.
import { createHash } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { decodePng } from "../src/png.ts";

const source = process.argv[2];
if (!source) throw Error("Usage: node scripts/import-hearth-v2.ts /path/to/assets/v2 [--check]");
const destination = resolve("app/assets/hearth/sanctuary_v2");
const json = (file: string) => JSON.parse(readFileSync(join(source, file), "utf8"));
const manifest = json("runtime_manifest.json"),
  beacon = json("beacon_growth/manifest.json");
const palette = new Set<string>(json("palette.json").render_colors.map((s: string) => s.slice(1).toLowerCase()));
const files = new Map<string, Uint8Array>();
const assets: object[] = [];
function png(file: string, size: number[], anchor: number[], hash?: string, mask = false, id?: string) {
  if (!/^(runtime|beacon_growth\/runtime)\/[a-z0-9_/.]+\.png$/.test(file) || file.includes("..")) throw Error(`Unsafe path ${file}`);
  const bytes = readFileSync(join(source, file)),
    image = decodePng(bytes);
  const digest = createHash("sha256").update(bytes).digest("hex");
  if (
    (hash && digest !== hash) ||
    image.width !== size[0] ||
    image.height !== size[1] ||
    size.some((n) => n % 16) ||
    anchor.some((n, i) => !Number.isFinite(n) || n < 0 || n > size[i])
  )
    throw Error(`Invalid sprite ${file}`);
  let l = size[0],
    t = size[1],
    r = 0,
    b = 0;
  for (let y = 0; y < image.height; y++)
    for (let x = 0; x < image.width; x++) {
      const p = (y * image.width + x) * 4,
        alpha = image.data[p + 3];
      if (!alpha) continue;
      const colour = Array.from(image.data.subarray(p, p + 3), (n) => n.toString(16).padStart(2, "0")).join("");
      if ((!mask && (alpha !== 255 || !palette.has(colour))) || (mask && colour !== "ffffff"))
        throw Error(`Unexpected palette/alpha in ${file}`);
      l = Math.min(l, x);
      t = Math.min(t, y);
      r = Math.max(r, x + 1);
      b = Math.max(b, y + 1);
    }
  if (l >= r || t >= b) throw Error(`Empty sprite ${file}`);
  files.set(file, bytes);
  if (!mask) assets.push({ id, path: `sanctuary_v2/${file}`, size, anchor, opaque_bounds: [l, t, r, b], source_sha256: digest });
}
for (const a of manifest.assets) png(a.path, a.size_px, a.anchor_px, a.sha256, false, a.id);
const anchor = beacon.ground_anchor_px;
png(`beacon_growth/${beacon.shared_foundation.path}`, beacon.canvas_size_px, anchor, beacon.shared_foundation.sha256);
for (const stage of beacon.stages) {
  png(`beacon_growth/${stage.path}`, stage.size_px, stage.anchor_px, stage.sha256);
  png(`beacon_growth/${stage.body.path}`, stage.body.size_px, stage.anchor_px, stage.body.sha256);
  png(`beacon_growth/${stage.emission_mask}`, stage.size_px, anchor, undefined, true);
  png(`beacon_growth/${stage.body_emission_mask}`, stage.size_px, anchor, undefined, true);
}
for (const fragment of beacon.fragments) {
  png(`beacon_growth/${fragment.path}`, fragment.size_px, fragment.anchor_px, fragment.sha256);
  png(`beacon_growth/${fragment.emission_mask}`, fragment.size_px, fragment.anchor_px, undefined, true);
}
for (const file of [
  "README.md",
  "runtime_manifest.json",
  "layout.json",
  "palette.json",
  "lighting_motion.json",
  "terrain_recipe.json",
  "docs/DEVELOPER_GUIDE.md",
  "docs/VISION.md",
  "docs/ASSET_CATALOG.md",
  "docs/SATELLITE_TERRAIN_HANDOVER.md",
  "docs/SATELLITE_TERRAIN_ACCEPTANCE.md",
  "beacon_growth/README.md",
  "beacon_growth/manifest.json",
  "previews/hearth_composition.png",
  "previews/hearth_layout_annotated.png",
  "previews/asset_contact_sheet.png",
  "beacon_growth/previews/five_growth_stages.png",
])
  files.set(file, readFileSync(join(source, file)));
files.set("sprites.json", Buffer.from(JSON.stringify({ assets }, null, 2) + "\n"));
for (const [file, bytes] of files) {
  const out = join(destination, file);
  if (process.argv.includes("--check")) {
    if (!Buffer.from(bytes).equals(readFileSync(out))) throw Error(`Out of date: ${out}`);
  } else {
    mkdirSync(dirname(out), { recursive: true });
    writeFileSync(out, bytes);
  }
}
console.log(
  `${process.argv.includes("--check") ? "Verified" : "Imported"} ${assets.length} sprites and aligned emission masks; ${files.size} files.`,
);
