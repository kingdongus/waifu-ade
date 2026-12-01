// Import prepared handoff pixels unchanged. No legacy assets, seeds or terrain profiles are rewritten.
import { readFileSync, writeFileSync, mkdirSync, copyFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { createHash } from "node:crypto";
import { decodePng } from "../src/png.ts";
const root = resolve(process.argv[2] || `${process.env.HOME}/Downloads/assets/v2/handoffs`);
const biomes = JSON.parse(readFileSync("app/assets/biomes.json", "utf8")).biomes;
const idle = JSON.parse(readFileSync("app/assets/idle_illumination/catalogue.json", "utf8"));
const catalogue: any = { version: 1, biomes: {} };
let count = 0;
for (const biome of biomes) {
  const folder = join(root, biome.id + "_ecosystem_art_overhaul");
  const read = (file: string) => JSON.parse(readFileSync(join(folder, file), "utf8"));
  const manifest = read("asset_manifest.json"),
    placement = read("placement_profile.json"),
    migration = read("migration_map.json"),
    emission = read("emission_manifest.json");
  const dest = join("app/assets/ecosystem", biome.id);
  mkdirSync(dest, { recursive: true });
  for (const file of [
    "asset_manifest.json",
    "placement_profile.json",
    "migration_map.json",
    "emission_manifest.json",
    "README.md",
    "docs/DEVELOPER_HANDOVER.md",
    "docs/VISION.md",
  ]) {
    const to = join(dest, file);
    mkdirSync(join(to, ".."), { recursive: true });
    copyFileSync(join(folder, file), to);
  }
  const assets: any = {};
  for (const asset of manifest.assets) {
    const bytes = readFileSync(join(folder, asset.path)),
      png = decodePng(bytes);
    if (
      createHash("sha256").update(bytes).digest("hex") !== asset.sha256 ||
      png.width !== asset.size_px[0] ||
      png.height !== asset.size_px[1]
    )
      throw Error(`Invalid dimensions/hash: ${biome.id}/${asset.id}`);
    const colors = new Set<string>();
    let bottom = false;
    for (let i = 0; i < png.data.length; i += 4) {
      const alpha = png.data[i + 3];
      if (alpha !== 0 && alpha !== 255) throw Error("Nonbinary alpha " + asset.id);
      if (alpha) {
        colors.add(Array.from(png.data.slice(i, i + 3)).join(","));
        if (i >= png.width * (png.height - 1) * 4) bottom = true;
      }
    }
    if (!bottom || colors.size > 16) throw Error("Invalid palette/baseline " + asset.id);
    const file = `ecosystem/${biome.id}/${asset.id}.png`;
    mkdirSync(join("app/assets", file, ".."), { recursive: true });
    copyFileSync(join(folder, asset.path), join("app/assets", file));
    const f = asset.footprint;
    const supports =
      f.type === "two_support_ellipses"
        ? f.centers_from_anchor_px.map((c: any, i: number) => [...c, ...f.radii_px[i]])
        : [[...f.center_from_anchor_px, ...f.radii_px]];
    assets[asset.id] = {
      asset: {
        file,
        width: png.width,
        height: png.height,
        anchor: asset.anchor_px,
        bounds: [0, 0, png.width, png.height],
        attachment: "ground",
      },
      supports,
      role: asset.role,
    };
    count++;
  }
  const families = Object.entries(placement.chains).map(([id, chain]: [string, any]) => {
    const frames = chain.map((id: string) => assets[id].asset),
      anchor = [0, 1].map((i) => Math.max(...frames.map((a: any) => a.anchor[i])));
    return {
      id: `ecosystem:${biome.id}:${id}`,
      frames,
      anchor,
      size: [0, 1].map((i) => anchor[i] + Math.max(...frames.map((a: any) => [a.width, a.height][i] - a.anchor[i]))),
    };
  });
  const sources = emission.sources.map((source: any, i: number) => {
    const asset = assets[source.asset_id].asset,
      base = decodePng(readFileSync(join("app/assets", asset.file))),
      mask = decodePng(readFileSync(join(folder, source.path)));
    if (mask.width !== base.width || mask.height !== base.height) throw Error("Misregistered emission " + source.asset_id);
    for (let j = 0; j < mask.data.length; j += 4)
      if (mask.data[j] && !base.data[j + 3]) throw Error("Emission outside silhouette " + source.asset_id);
    mkdirSync(join(dest, source.path, ".."), { recursive: true });
    copyFileSync(join(folder, source.path), join(dest, source.path));
    const old = idle[biome.id].sources[i + 1];
    return {
      id: old.id,
      bind_existing_asset: old.bind_existing_asset,
      albedo: asset.file,
      emission_mask: source.path,
      size: source.size_px,
      anchor: source.anchor_px,
      light_origin_px: source.selected_source_pixels[0],
      tint: source.tint,
      emission_gain: source.emission_gain,
      surface_gain: source.surface_gain,
      radius_ground_units: source.radius_ground_units ?? source.radius_world_art_px,
    };
  });
  catalogue.biomes[biome.id] = {
    assets,
    families,
    migration: Object.fromEntries(migration.entries.map((m: any) => [m.legacy_asset, m.new_asset_id])),
    landmarks: placement.landmarks.assets,
    sources,
  };
}
writeFileSync("app/assets/ecosystem/catalogue.json", JSON.stringify(catalogue, null, 2) + "\n");
console.log(`Verified and imported ${count} unmodified props and ${biomes.length * 2} registered masks across ${biomes.length} biomes.`);
