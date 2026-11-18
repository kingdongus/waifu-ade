// The Machine's icon, drawn like the toolbar's other icons: a soft violet body with one cream accent.
// A gauge: a dial with its marks and a needle. One drawing, sampled finely and reduced to each size.
//   node scripts/build-machine-icon.ts [--check]
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { encodePng } from "../src/png.ts";

type Rgb = [number, number, number];
const LIGHT: Rgb = [0xad, 0x8f, 0xbf],
  BODY: Rgb = [0x95, 0x79, 0xa5],
  SHADE: Rgb = [0x7a, 0x61, 0x8c],
  FACE: Rgb = [0x3a, 0x30, 0x4b],
  CREAM: Rgb = [0xf0, 0xdf, 0xb4];
const mix = (a: Rgb, b: Rgb, t: number): Rgb => [0, 1, 2].map((i) => a[i] + (b[i] - a[i]) * Math.min(1, Math.max(0, t))) as Rgb;

/** The colour at a point of the unit square, or nothing where the icon is clear. */
function at(x: number, y: number): Rgb | null {
  const [cx, cy] = [0.5, 0.52];
  const [dx, dy] = [x - cx, y - cy];
  const r = Math.hypot(dx, dy);
  // The needle, from the hub up and to the right, and the hub itself.
  const [nx, ny] = [Math.cos(-Math.PI * 0.3), Math.sin(-Math.PI * 0.3)];
  const along = dx * nx + dy * ny;
  const across = Math.abs(dx * ny - dy * nx);
  if (r < 0.075) return CREAM;
  if (along > 0 && along < 0.27 && across < 0.035 * (1 - along / 0.34)) return CREAM;
  if (r < 0.31) {
    // Marks around the upper half of the face.
    for (const turn of [-1, -0.75, -0.5, -0.25, 0]) {
      const [mx, my] = [cx + Math.cos(Math.PI * turn) * 0.235, cy + Math.sin(Math.PI * turn) * 0.235];
      if (Math.hypot(x - mx, y - my) < 0.033) return LIGHT;
    }
    return FACE;
  }
  // The rim, lit from above, and a foot under it.
  if (r < 0.41) return mix(LIGHT, SHADE, (y - 0.12) / 0.8);
  if (y > 0.84 && y < 0.93 && Math.abs(x - 0.5) < 0.3) return y > 0.9 ? SHADE : BODY;
  return null;
}

function draw(size: number): Buffer {
  const fine = 8;
  const data = new Uint8Array(size * size * 4);
  for (let py = 0; py < size; py++)
    for (let px = 0; px < size; px++) {
      let [r, g, b, hit] = [0, 0, 0, 0];
      for (let sy = 0; sy < fine; sy++)
        for (let sx = 0; sx < fine; sx++) {
          const c = at((px + (sx + 0.5) / fine) / size, (py + (sy + 0.5) / fine) / size);
          if (!c) continue;
          r += c[0];
          g += c[1];
          b += c[2];
          hit++;
        }
      const i = (py * size + px) * 4;
      if (hit) data.set([Math.round(r / hit), Math.round(g / hit), Math.round(b / hit), Math.round((255 * hit) / (fine * fine))], i);
    }
  return encodePng({ width: size, height: size, data });
}

const root = join(import.meta.dirname, "../app/assets");
const files: [string, number][] = [
  ["ui/sprites/toolbar/icons/machine_28.png", 28],
  ["ui/sprites/toolbar/icons/machine_28@2x.png", 56],
  ["ui/sprites/toolbar/icons/machine_32.png", 32],
  ["ui/sprites/toolbar/icons/machine_32@2x.png", 64],
  ["icons/menu/08_machine_32.png", 32],
];
const check = process.argv.includes("--check");
let stale = false;
for (const [file, size] of files) {
  const png = draw(size);
  const path = join(root, file);
  if (check) {
    let same = false;
    try {
      same = readFileSync(path).equals(png);
    } catch {}
    if (!same) {
      console.error(`${file} does not follow scripts/build-machine-icon.ts`);
      stale = true;
    }
  } else writeFileSync(path, png);
}
if (stale) process.exit(1);
