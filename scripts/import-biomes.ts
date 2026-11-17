// Copies supplied transparent art without resampling. Runtime needs no Downloads access.
import { createHash } from "node:crypto";
import { decodePng } from "../src/png.ts";
import { buildBiomeVariants } from "./build-biome-variants.ts";
import { readFileSync, writeFileSync, mkdirSync, copyFileSync, readdirSync } from "node:fs";
import { join, basename, resolve } from "node:path";
if (!process.argv[2]) throw Error("Usage: node scripts/import-biomes.ts /path/to/biomes [/path/to/enemies]");
const source = resolve(process.argv[2]);
const enemies = resolve(process.argv[3] || join(source, "..", "enemies"));
const destination = resolve("mod/companion/biomes");
const palettes: Record<string, string[]> = {
  forest: ["Forest", "#304932", "#496344", "#1c3025", "#122018", "#182a20", "#8cb46c"],
  volcano: ["Volcano", "#44302a", "#74503a", "#302323", "#1d1820", "#291c1e", "#e58a45"],
  desert: ["Desert", "#62513a", "#96815a", "#493d2c", "#27272b", "#413729", "#dfbb76"],
  cave: ["Cave", "#343c41", "#566068", "#252b34", "#171d28", "#232d31", "#82a2b0"],
  crypt: ["Crypt", "#3e4140", "#606662", "#2d3037", "#1c1e2b", "#292f30", "#b7c2b0"],
  crystal_cavern: ["Crystal Cavern", "#3c3555", "#675b8a", "#292841", "#1c1a30", "#2a2944", "#ba9be9"],
  poison_swamp: ["Poison Swamp", "#38412c", "#5e6743", "#292e25", "#1c2420", "#283122", "#abc46d"],
  ancient_ruins: ["Ancient Ruins", "#424b3b", "#6d7760", "#303a32", "#1b2927", "#2d372b", "#c6bd83"],
  cyberpunk_city: ["Cyberpunk City", "#293846", "#4b586a", "#232c3d", "#151c2d", "#1c2c39", "#77d9dd"],
  clockwork_garden: ["Clockwork Garden", "#434235", "#777051", "#33332c", "#20272a", "#2d352c", "#ddbd6c"],
  abyssal_seafloor: ["Abyssal Seafloor", "#263c4a", "#416175", "#1c2e43", "#111f32", "#1c303e", "#74c9df"],
  ashen_cathedral: ["Ashen Cathedral", "#44404a", "#6a606b", "#302c3b", "#201e2e", "#302a36", "#ccadbb"],
  dreamscape: ["Dreamscape", "#423e60", "#6d6390", "#302d4b", "#1d2139", "#2d2c49", "#c8a9ef"],
  flesh_garden: ["Flesh Garden", "#513639", "#805257", "#39292f", "#271f2a", "#3b282c", "#dc8d99"],
};
function geometry(bytes: Buffer, anchor: any) {
  const { width, height, data } = decodePng(bytes);
  let left = width,
    top = height,
    right = 0,
    bottom = 0;
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++)
      if (data[(y * width + x) * 4 + 3]) {
        left = Math.min(left, x);
        top = Math.min(top, y);
        right = Math.max(right, x + 1);
        bottom = Math.max(bottom, y + 1);
      }
  if (right <= left || bottom <= top) throw Error("Empty scenery sprite");
  const ground = Array.isArray(anchor) ? anchor : anchor ? [anchor.x, anchor.y] : [width / 2, bottom - 1];
  return { width, height, anchor: ground, bounds: [left, top, right - left, bottom - top] };
}
function role(name: string) {
  if (/tree|spire|pillar|column|arch|obelisk|tower|statue|monolith|hoodoo|boulder|deadwood|trunk/.test(name)) return "feature";
  if (/grass|reed|fern|leaf|herb|moss|flower|bloom|bud|sprig|spore|patch/.test(name)) return "ground";
  return "accent";
}
const catalog = [];
for (const [id, colors] of Object.entries(palettes)) {
  const folder = readdirSync(source).find((n) => n.toLowerCase() === id || (id === "forest" && n.startsWith("Forest_")));
  if (!folder) throw new Error(`Missing biome ${id}`);
  const dir = join(source, folder),
    manifest = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
  const assets = manifest.assets || manifest.sprites || manifest.tiles;
  const flora = assets.map((a: any) => {
    const file = a.file || a.path,
      name = basename(file),
      bytes = readFileSync(join(dir, file));
    if (a.sha256 && createHash("sha256").update(bytes).digest("hex") !== a.sha256) throw Error(`Asset checksum mismatch: ${file}`);
    mkdirSync(join(destination, id), { recursive: true });
    copyFileSync(join(dir, file), join(destination, id, name));
    return {
      file: `biomes/${id}/${name}`,
      ...geometry(bytes, a.anchor),
      attachment: a.attachment || "ground",
      ...(a.shadow ? { shadow: a.shadow } : {}),
      role: role(name),
    };
  });
  const wildlifeDir = join(enemies, id === "forest" ? "cave" : id);
  const wildlifeManifest = JSON.parse(readFileSync(join(wildlifeDir, "manifest.json"), "utf8"));
  const wildlifeAssets = wildlifeManifest.assets || wildlifeManifest.sprites || [];
  const wildlifeFiles = readdirSync(wildlifeDir)
    .filter((n) => /^0[12]_.*\.png$/.test(n))
    .sort();
  const fauna = wildlifeFiles.map((name) => {
    const bytes = readFileSync(join(wildlifeDir, name));
    const target = `fauna-${name}`;
    copyFileSync(join(wildlifeDir, name), join(destination, id, target));
    return {
      file: `biomes/${id}/${target}`,
      ...geometry(bytes, wildlifeAssets.find((a: any) => a.file === name)?.anchor),
      role: "wildlife",
    };
  });
  const [name, ground, rim, rock, deep, clearing, accent] = colors;
  catalog.push({ id, name, ground, rim, rock, deep, clearing, accent, flora, fauna });
}
writeFileSync(
  "mod/companion/biome-assets.js",
  "// Imported by scripts/import-biomes.ts; original PNGs are copied unchanged.\nexport const BIOMES = " +
    JSON.stringify(catalog, null, 2) +
    ";\n",
);
console.log(`Imported ${catalog.length} biomes, ${catalog.reduce((n, b) => n + b.flora.length + b.fauna.length, 0)} sprites.`);

buildBiomeVariants();
