// Import only the supplied new art; mature endpoints keep using the existing library.
import { readFileSync, writeFileSync, mkdirSync, copyFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { createHash } from "node:crypto";
import { decodePng, encodePng } from "../src/png.ts";
const root = resolve(process.argv[2] || `${process.env.HOME}/Downloads/assets/v2/handoffs`);
const biomes = JSON.parse(readFileSync("app/assets/biomes.json", "utf8")).biomes;
const result: any = { version: 1, biomes: {} };
for (const biome of biomes) {
  const folder = join(root, biome.id + "_ecological_growth");
  const manifest = JSON.parse(readFileSync(join(folder, "asset_manifest.json"), "utf8"));
  const profile = JSON.parse(readFileSync(join(folder, "ecology_profile.json"), "utf8"));
  const imported: any = {};
  for (const a of manifest.assets) {
    const bytes = readFileSync(join(folder, a.path)),
      png = decodePng(bytes);
    if (png.width !== a.size_px[0] || png.height !== a.size_px[1]) throw Error("Canvas mismatch " + a.id);
    const path = `ecology/${biome.id}/${a.id}.png`;
    mkdirSync(join("app/assets/ecology", biome.id), { recursive: true });
    copyFileSync(join(folder, a.path), join("app/assets", path));
    if (a.id === "root_moss_patch") {
      const data = new Uint8Array(png.data.length);
      for (let y = 0; y < png.height; y++)
        for (let x = 0; x < png.width; x++)
          data.set(png.data.subarray((y * png.width + x) * 4, (y * png.width + x) * 4 + 4), (y * png.width + png.width - 1 - x) * 4);
      writeFileSync(join("app/assets", path.replace(".png", "-mirror.png")), encodePng({ ...png, data }));
    }
    let l = png.width,
      t = png.height,
      r = 0,
      b = 0;
    for (let y = 0; y < png.height; y++)
      for (let x = 0; x < png.width; x++)
        if (png.data[(y * png.width + x) * 4 + 3]) {
          l = Math.min(l, x);
          t = Math.min(t, y);
          r = Math.max(r, x + 1);
          b = Math.max(b, y + 1);
        }
    if (r <= l) throw Error("Empty sprite " + a.id);
    imported[a.id] = {
      file: path,
      width: png.width,
      height: png.height,
      anchor: a.anchor_px,
      bounds: [l, t, r - l, b - t],
      attachment: a.attachment,
      sha256: createHash("sha256").update(bytes).digest("hex"),
    };
  }
  const families = profile.families || Object.entries(profile.chains).map(([id, stages]) => ({ id, stages }));
  const chains = families.map((f: any) => {
    const frames = f.stages.map((id: string) => imported[id] || biome.flora.find((a: any) => a.file.endsWith("/" + id + ".png")));
    if (frames.some((a: any) => !a)) throw Error("Missing endpoint " + f.id);
    const anchor = [0, 1].map((i) => Math.max(...frames.map((a: any) => a.anchor[i])));
    const size = [0, 1].map((i) => anchor[i] + Math.max(...frames.map((a: any) => [a.width, a.height][i] - a.anchor[i])));
    return { id: biome.id + ":" + f.id, frames, anchor, size };
  });
  result.biomes[biome.id] = {
    families: chains,
    companions: profile.companions,
    fixed_landmarks: profile.fixed_landmarks || [
      "07_mossy_deadwood_tree",
      "18_mushroom_covered_stump",
      "19_mossy_fallen_log",
      "20_moss_covered_boulders",
    ],
    overhead_only: profile.overhead_only || [],
    extra: imported.root_moss_patch || null,
    habitat: profile.habitat || "Persistent forest groves, damp understory and open glades",
    thresholds: biome.id === "forest" ? [0.12, 0.42, 0.75] : profile.transitions.thresholds,
    coverage: profile.coverage.non_core_projected_silhouette_fraction_ceiling || 0.3,
  };
}
mkdirSync("app/assets/ecology", { recursive: true });
writeFileSync("app/assets/ecology/catalogue.json", JSON.stringify(result, null, 2) + "\n");
console.log(`Imported ${Object.keys(result.biomes).length} biome ecology profiles.`);
