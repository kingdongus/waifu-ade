// The Routines' icon, drawn like the toolbar's other icons: a soft violet body with one cream accent.
// A pocket watch: a crown and its bow on top, the rim, four hour marks, and the hands at ten past two.
// One drawing, sampled finely and reduced to each size.
//   node scripts/build-routines-icon.ts [--check]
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
  const [cx, cy] = [0.5, 0.56];
  const [dx, dy] = [x - cx, y - cy];
  const r = Math.hypot(dx, dy);
  // A hand from the centre towards `angle` (0 is twelve, clockwise), `length` long and `width` wide at its root.
  const hand = (angle: number, length: number, width: number) => {
    const [hx, hy] = [Math.sin(angle), -Math.cos(angle)];
    const along = dx * hx + dy * hy;
    const across = Math.abs(dx * hy - dy * hx);
    return along > -0.03 && along < length && across < width * (1 - Math.max(0, along) / (length * 1.25));
  };
  if (r < 0.06) return CREAM;
  if (hand(Math.PI * (2 / 6 + 1 / 36), 0.15, 0.04) || hand(Math.PI * (2 / 30), 0.23, 0.03)) return CREAM;
  if (r < 0.29) {
    // Marks at twelve, three, six and nine.
    for (const turn of [0, 0.5, 1, 1.5]) {
      const [mx, my] = [cx + Math.sin(Math.PI * turn) * 0.225, cy - Math.cos(Math.PI * turn) * 0.225];
      if (Math.hypot(x - mx, y - my) < 0.032) return LIGHT;
    }
    return FACE;
  }
  // The rim, lit from above.
  if (r < 0.38) return mix(LIGHT, SHADE, (y - 0.18) / 0.76);
  // The crown on top, and the bow it hangs from.
  if (Math.abs(x - 0.5) < 0.06 && y > 0.12 && y < 0.2) return BODY;
  const bow = Math.hypot(x - 0.5, (y - 0.09) * 1.25);
  if (bow > 0.055 && bow < 0.1 && y < 0.13) return LIGHT;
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
  ["ui/sprites/toolbar/icons/routines_28.png", 28],
  ["ui/sprites/toolbar/icons/routines_28@2x.png", 56],
  ["ui/sprites/toolbar/icons/routines_32.png", 32],
  ["ui/sprites/toolbar/icons/routines_32@2x.png", 64],
  ["icons/menu/09_routines_32.png", 32],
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
      console.error(`${file} does not follow scripts/build-routines-icon.ts`);
      stale = true;
    }
  } else writeFileSync(path, png);
}
if (stale) process.exit(1);
