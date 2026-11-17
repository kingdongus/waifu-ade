// The single coin and skull the Hub flies to the leaderboard when a quest is done: cropped from the
// quest board's one-level payoff and effort icons (mod/companion/icons/quest-{impact,effort}-1.png).
//   node scripts/build-reward-icons.ts [--check]
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { decodePng, encodePng } from "../src/png.ts";

const icons = join(import.meta.dirname, "../mod/companion/icons"),
  out = join(import.meta.dirname, "../app/assets/rewards");
for (const [source, name] of [
  ["quest-impact-1.png", "coin.png"],
  ["quest-effort-1.png", "skull.png"],
]) {
  const img = decodePng(readFileSync(join(icons, source)));
  let [x0, y0, x1, y1] = [img.width, img.height, -1, -1];
  for (let y = 0; y < img.height; y++)
    for (let x = 0; x < img.width; x++)
      if (img.data[(y * img.width + x) * 4 + 3] > 0) {
        x0 = Math.min(x0, x);
        y0 = Math.min(y0, y);
        x1 = Math.max(x1, x);
        y1 = Math.max(y1, y);
      }
  if (x1 < 0) throw Error(`${source} is empty`);
  const width = x1 - x0 + 1,
    height = y1 - y0 + 1,
    data = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++)
    data.set(img.data.subarray(((y0 + y) * img.width + x0) * 4, ((y0 + y) * img.width + x1 + 1) * 4), y * width * 4);
  const png = encodePng({ width, height, data }),
    path = join(out, name);
  if (process.argv.includes("--check")) {
    if (!readFileSync(path).equals(png)) throw Error("Regenerate the reward icons: node scripts/build-reward-icons.ts");
  } else {
    writeFileSync(path, png);
    console.log(`${name}: ${width}×${height}`);
  }
}
