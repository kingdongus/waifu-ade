// Import authored flora pixels unchanged; retain the previous ecosystem catalogue for safe fallbacks.
import { readFileSync, writeFileSync, mkdirSync, copyFileSync, existsSync } from "node:fs";
import { join, resolve } from "node:path";
import { createHash } from "node:crypto";
import { decodePng, encodePng } from "../src/png.ts";
const root = resolve(process.argv[2] || `${process.env.HOME}/Downloads/assets/v2/handoffs`);
const old = JSON.parse(readFileSync("app/assets/ecosystem/catalogue.json", "utf8"));
const catalogue: any = { version: 1, biomes: {} };
let count = 0,
  masks = 0;
// Reviewed, small apertures/gills/cores in normalized image coordinates. These are
// explicit per-subject regions, never a global "bright pixel = emission" rule.
const cores: Record<string, number[][]> = {
  luminous_fungi: [
    [0.3, 0.32, 0.13, 0.025],
    [0.73, 0.51, 0.12, 0.025],
    [0.23, 0.64, 0.08, 0.025],
  ],
  mossy_fallen_log: [[0.59, 0.39, 0.055, 0.025]],
  ember_bloom: [[0.5, 0.26, 0.075, 0.045]],
  dune_flower: [
    [0.51, 0.15, 0.05, 0.045],
    [0.22, 0.41, 0.04, 0.04],
    [0.76, 0.5, 0.04, 0.04],
  ],
  azure_cave_fungi_mature: [
    [0.43, 0.32, 0.11, 0.035],
    [0.73, 0.5, 0.09, 0.025],
    [0.2, 0.66, 0.08, 0.025],
  ],
  spectral_lantern_flowers: [
    [0.57, 0.29, 0.055, 0.06],
    [0.23, 0.57, 0.05, 0.05],
    [0.76, 0.63, 0.04, 0.04],
  ],
  glowbells: [
    [0.26, 0.34, 0.05, 0.025],
    [0.77, 0.5, 0.05, 0.025],
    [0.49, 0.66, 0.05, 0.025],
  ],
  glowing_mushrooms: [
    [0.49, 0.35, 0.12, 0.025],
    [0.79, 0.53, 0.07, 0.025],
    [0.29, 0.69, 0.07, 0.025],
  ],
  sealed_bog_pod: [[0.52, 0.24, 0.025, 0.07]],
  neon_mushrooms: [
    [0.39, 0.29, 0.11, 0.025],
    [0.76, 0.52, 0.09, 0.025],
    [0.25, 0.64, 0.05, 0.025],
  ],
  brass_lantern_plant: [
    [0.66, 0.34, 0.055, 0.055],
    [0.25, 0.55, 0.035, 0.04],
    [0.68, 0.64, 0.035, 0.04],
  ],
  lantern_sprigs: [[0.43, 0.34, 0.07, 0.06]],
  anemone_bloom: [[0.46, 0.39, 0.07, 0.05]],
  bioluminescent_shoots: [
    [0.46, 0.08, 0.045, 0.04],
    [0.1, 0.33, 0.035, 0.025],
    [0.72, 0.55, 0.04, 0.035],
  ],
  ash_buds: [
    [0.5, 0.25, 0.03, 0.07],
    [0.25, 0.41, 0.025, 0.04],
    [0.74, 0.46, 0.025, 0.04],
  ],
  gothic_lily: [[0.51, 0.31, 0.04, 0.05]],
  dream_bell_flower: [[0.63, 0.39, 0.05, 0.05]],
  heart_lanterns: [
    [0.57, 0.26, 0.04, 0.05],
    [0.21, 0.48, 0.035, 0.04],
    [0.65, 0.65, 0.035, 0.04],
  ],
  blood_pods: [[0.49, 0.39, 0.025, 0.09]],
};
for (const biome of Object.keys(old.biomes)) {
  const prior = old.biomes[biome];
  const p: any = { assets: {}, families: [], replacements: {}, sources: [] };
  catalogue.biomes[biome] = p;
  const folders = biome === "desert" ? ["desert_flora_readability", "desert_remaining_flora_readability"] : [`${biome}_flora_readability`];
  for (const folder of folders) {
    const dir = join(root, folder),
      manifest = JSON.parse(readFileSync(join(dir, "asset_manifest.json"), "utf8"));
    for (const file of [
      "README.md",
      "asset_manifest.json",
      "scope.json",
      "docs/vision.md",
      "docs/developer_guidance.md",
      "docs/validation.json",
      "art/jobs.json",
    ]) {
      if (!existsSync(join(dir, file))) continue;
      const dest = join("docs/art/flora-readability", folder, file);
      mkdirSync(join(dest, ".."), { recursive: true });
      copyFileSync(join(dir, file), dest);
    }
    for (const a of manifest.assets) {
      const original = a.replaces_or_variants_of || a.id,
        base = prior.assets[original];
      if (!base || prior.landmarks.includes(original)) throw Error(`Invalid replacement ${biome}/${a.id}`);
      const bytes = readFileSync(join(dir, a.path)),
        png = decodePng(bytes);
      if (createHash("sha256").update(bytes).digest("hex") !== a.sha256 || png.width !== a.size_px[0] || png.height !== a.size_px[1])
        throw Error("Hash/size " + a.id);
      const palette = new Set(a.palette.map((c: string) => c.toUpperCase()));
      let edges = [false, false, false, false];
      let contact = 0;
      for (let y = 0; y < png.height; y++)
        for (let x = 0; x < png.width; x++) {
          const i = (y * png.width + x) * 4,
            alpha = png.data[i + 3];
          if (alpha !== 0 && alpha !== 255) throw Error("Alpha " + a.id);
          if (!alpha) continue;
          const color =
            "#" +
            Array.from(png.data.slice(i, i + 3))
              .map((c) => c.toString(16).padStart(2, "0"))
              .join("")
              .toUpperCase();
          if (!palette.has(color)) throw Error("Palette " + a.id);
          if (x === 0) edges[0] = true;
          if (x === png.width - 1) edges[1] = true;
          if (y === 0) edges[2] = true;
          if (y === png.height - 1) edges[3] = true;
          if (y >= png.height - 3) contact = Math.max(contact, Math.abs(x - a.anchor_px[0]));
        }
      if (edges.some((e) => !e) || a.anchor_px[1] !== png.height - 1) throw Error("Crop/anchor " + a.id);
      const file = `flora_readability/${biome}/${a.id}.png`,
        dest = join("app/assets", file);
      mkdirSync(join(dest, ".."), { recursive: true });
      copyFileSync(join(dir, a.path), dest);
      // Cover both the proposed root reservation and the actual bottom contact run;
      // never reduce the original reservation. Existing full-support checks decide fit.
      const radii = a.footprint.radii_px;
      p.assets[a.id] = {
        asset: { ...base.asset, file, width: png.width, height: png.height, anchor: a.anchor_px, bounds: [0, 0, png.width, png.height] },
        role: base.role,
        supports: [
          [
            0,
            0,
            Math.max(radii[0], contact, ...base.supports.map((s: number[]) => Math.abs(s[0]) + s[2])),
            Math.max(radii[1], ...base.supports.map((s: number[]) => Math.abs(s[1]) + s[3])),
          ],
        ],
      };
      (p.replacements[base.asset.file] ??= []).push(a.id);
      count++;
    }
  }
  for (const f of prior.families) {
    if (!f.frames.some((a: any) => p.replacements[a.file])) continue;
    const frames = f.frames.map((a: any) => (p.replacements[a.file] ? p.assets[p.replacements[a.file][0]].asset : a));
    const anchor = [0, 1].map((i) => Math.max(...frames.map((a: any) => a.anchor[i])));
    p.families.push({
      id: f.id.replace("ecosystem:", "readability:"),
      frames,
      anchor,
      size: [0, 1].map((i) => anchor[i] + Math.max(...frames.map((a: any) => [a.width, a.height][i] - a.anchor[i]))),
    });
  }
  for (const source of prior.sources) {
    const replacements = p.replacements[source.albedo];
    if (!replacements) continue;
    for (const id of replacements) {
      if (!cores[id]) throw Error("Unreviewed emission " + id);
      const asset = p.assets[id].asset,
        base = decodePng(readFileSync(join("app/assets", asset.file)));
      const data = new Uint8Array(base.width * base.height * 4);
      let occupied = 0;
      for (let y = 0; y < base.height; y++)
        for (let x = 0; x < base.width; x++) {
          const i = (y * base.width + x) * 4;
          if (!base.data[i + 3]) continue;
          if (cores[id].some(([cx, cy, rx, ry]) => ((x / base.width - cx) / rx) ** 2 + ((y / base.height - cy) / ry) ** 2 <= 1)) {
            data.set([255, 255, 255, 255], i);
            occupied++;
          }
        }
      if (!occupied) throw Error("Empty emission " + id);
      const path = `emission/readability_${id}.png`,
        dest = join("app/assets/ecosystem", biome, path);
      mkdirSync(join(dest, ".."), { recursive: true });
      writeFileSync(dest, encodePng({ ...base, data }));
      p.sources.push({
        ...source,
        albedo: asset.file,
        emission_mask: path,
        size: [asset.width, asset.height],
        anchor: asset.anchor,
        light_origin_px: source.light_origin_px.map((n: number, i: number) => n - source.anchor[i] + asset.anchor[i]),
      });
      masks++;
    }
  }
}
mkdirSync("app/assets/flora_readability", { recursive: true });
writeFileSync("app/assets/flora_readability/catalogue.json", JSON.stringify(catalogue, null, 2) + "\n");
console.log(`Verified ${count} sprites across 14 biomes; remapped ${masks} emission cores.`);
