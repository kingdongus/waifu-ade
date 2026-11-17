// Procedural 40x40 pixel-art portraits. Shapes give the head, hair and body;
// small hand-drawn stamps give the eyes, brows and mouth per state. Every pixel
// holds a colour key; `encode` turns a grid into fill rects for the mod.
// The figure is symmetric about the line between columns 19 and 20.

import type { PortraitState } from "../src/roster/characters.ts";
import { BASE, type Look } from "./looks.ts";

export const SIZE = 40;
export type Key = string | null;
export type Grid = Key[][];

const blank = (): Grid => Array.from({ length: SIZE }, () => Array<Key>(SIZE).fill(null));

function set(g: Grid, x: number, y: number, k: Key) {
  if (x >= 0 && y >= 0 && x < SIZE && y < SIZE) g[y][x] = k;
}
const get = (g: Grid, x: number, y: number): Key => (x >= 0 && y >= 0 && x < SIZE && y < SIZE ? g[y][x] : null);
const mirror = (x: number) => SIZE - 1 - x;

/** Fills pixels whose centre lies in the ellipse; `keep(x, y)` filters. */
function ellipse(g: Grid, cx: number, cy: number, rx: number, ry: number, k: Key, keep = (_x: number, _y: number) => true) {
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) {
      const dx = (x + 0.5 - cx) / rx,
        dy = (y + 0.5 - cy) / ry;
      if (dx * dx + dy * dy <= 1 && keep(x, y)) set(g, x, y, k);
    }
}
function rect(g: Grid, x0: number, y0: number, w: number, h: number, k: Key) {
  for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) set(g, x, y, k);
}
/** Both halves: x and its mirror. */
function both(g: Grid, x: number, y: number, k: Key) {
  set(g, x, y, k);
  set(g, mirror(x), y, k);
}

// Stamp letters → colour keys. "." leaves the pixel alone.
const LETTERS: Record<string, string> = {
  o: "outline",
  w: "eyeWhite",
  e: "iris",
  E: "irisDark",
  m: "mouth",
  M: "tongue",
  b: "blush",
  x: "sweat",
  y: "sparkle",
  t: "tear",
  a: "accent",
  h: "hair",
  s: "skinShadow",
  r: "ribbon",
  c: "collar",
  H: "hairShadow",
  l: "hairHi",
};
function stamp(g: Grid, x0: number, y0: number, rows: string[], flip = false) {
  rows.forEach((row, dy) => {
    const r = flip ? [...row].reverse().join("") : row;
    [...r].forEach((ch, dx) => {
      if (ch !== ".") set(g, x0 + dx, y0 + dy, LETTERS[ch]);
    });
  });
}
/** A stamp on the left half and its mirror image on the right. */
function pair(g: Grid, x0: number, y0: number, rows: string[]) {
  stamp(g, x0, y0, rows);
  stamp(g, mirror(x0 + rows[0].length - 1), y0, rows, true);
}

// Left eye, 5x6 at (13,19); the right eye is its mirror at (22,19).
const EYES: Record<PortraitState, string[]> = {
  idle: ["ooooo", "wEEEe", "eEEEe", "eeEee", "eeeee", ".ooo."],
  working: [".....", ".....", "ooooo", "eEEEe", "eeeee", ".ooo."],
  blocked: ["ooooo", "wwwww", "wwEww", "wwwww", "wwwww", ".ooo."],
  done: [".....", ".....", ".ooo.", "o...o", ".....", "....."],
  error: ["o....", ".oo..", "...oo", ".oo..", "o....", "....."],
};
// Left brow, 5x2 at (13,17).
const BROWS = {
  soft: [".....", ".ooo."],
  fierce: ["oo...", "..ooo"],
  raised: [".ooo.", "....."],
  worried: ["...oo", "ooo.."],
};
// Mouth, 6 wide at (17,27).
const MOUTHS = {
  smile: ["o....o", ".oooo."],
  pout: [".oooo.", "o....o"],
  flat: ["......", "..oo.."],
  focus: ["......", "..o..."],
  gasp: ["..mm..", ".mmmm.", "..mm.."],
  grin: [".mmmm.", ".mMMm.", "..mm.."],
  wobble: [".o..o.", "o.oo.o"],
};

export function portrait(look: Look, state: PortraitState): Grid {
  const g = blank();
  const st = look.style;

  // 1. Hair behind the head.
  if (st === "twintails") {
    ellipse(g, 5.5, 25, 4.2, 10.8, "hair");
    ellipse(g, 34.5, 25, 4.2, 10.8, "hair");
  } else if (st === "hime") {
    // Long straight hair behind the shoulders, a shade darker for depth; it flares out below.
    rect(g, 9, 14, 22, 24, "hairShadow");
    rect(g, 8, 24, 24, 13, "hairShadow");
    rect(g, 7, 30, 26, 7, "hairShadow");
    rect(g, 9, 37, 22, 1, "hairShadow");
  } else {
    ellipse(g, 20, 19, 12.8, 12, "hair", (_x, y) => y <= 28);
  }

  // 2. Body and neck.
  ellipse(g, 20, 43.5, 15.6, 9.4, "cloth");
  for (let y = 33; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) if (get(g, x, y) === "cloth" && (x < 11 || x > 28)) set(g, x, y, "clothShadow");
  rect(g, 17, 29, 6, 6, "skin");
  rect(g, 17, 31, 6, 1, "skinShadow");
  both(g, 16, 34, "collar");
  both(g, 17, 35, "collar");
  both(g, 18, 36, "collar");
  rect(g, 19, 35, 2, 1, "skin");

  // 3. Face: an ellipse that narrows towards the chin.
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) {
      const cy = 21.5,
        ry = 9.4;
      const t = Math.max(0, (y + 0.5 - cy) / ry);
      const rx = 8.2 * (1 - 0.32 * t * t);
      const dx = (x + 0.5 - 20) / rx,
        dy = (y + 0.5 - cy) / ry;
      if (dx * dx + dy * dy <= 1) set(g, x, y, "skin");
    }

  // 4. Side locks framing the face.
  if (st === "twintails") {
    for (let y = 15; y <= 27; y++) {
      both(g, 10, y, "hair");
      if (y <= 23) both(g, 11, y, "hair");
    }
  } else if (st === "hime") {
    for (let y = 15; y <= 29; y++) {
      both(g, 10, y, "hair");
      both(g, 11, y, "hair");
      if (y <= 25) both(g, 12, y, "hair");
    }
  } else {
    for (let y = 15; y <= 26; y++) {
      both(g, 10, y, "hair");
      if (y <= 24) both(g, 11, y, "hair");
    }
  }

  // 5. Crown and bangs. Bottom edge per column 11..19 (mirrored).
  ellipse(g, 20, 17.5, 12, 13.2, "hair", (_x, y) => y <= 15);
  const bangs =
    st === "twintails"
      ? [16, 15, 17, 16, 15, 17, 16, 15, 16]
      : st === "hime"
        ? [16, 16, 16, 16, 16, 16, 16, 16, 16]
        : [15, 16, 17, 16, 16, 15, 15, 16, 15];
  bangs.forEach((bottom, i) => {
    for (let y = 11; y <= bottom; y++) both(g, 11 + i, y, "hair");
  });
  if (st === "bob") for (let y = 11; y <= 17; y++) set(g, 26, y, "hair"); // side-swept fringe

  // 6. Shading: under the fringe, hair edges, a highlight on the crown.
  for (let y = 1; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) if (get(g, x, y) === "skin" && get(g, x, y - 1) === "hair") set(g, x, y, "skinShadow");
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++)
      if (get(g, x, y) === "hair" && get(g, x, y + 1) !== "hair" && get(g, x, y + 1) !== "hairShadow") set(g, x, y, "hairShadow");
  for (let x = 12; x <= 16; x++) set(g, x, 7, "hairHi");
  for (let x = 11; x <= 13; x++) set(g, x, 8, "hairHi");

  // 6b. Strands: shadow lines between bang locks, a side part on the hime cut,
  // a highlight down each twin tail, shade on the bob's sides.
  for (const x of [13, 17]) {
    const bottom = bangs[x - 11];
    for (let y = 12; y < bottom; y++) {
      if (get(g, x, y) === "hair") set(g, x, y, "hairShadow");
      if (get(g, mirror(x), y) === "hair") set(g, mirror(x), y, "hairShadow");
    }
  }
  if (st === "hime") for (let y = 5; y <= 11; y++) set(g, 16 - Math.floor((y - 5) / 3), y, "hairShadow");
  if (st === "twintails")
    for (let y = 19; y <= 30; y++) {
      if (get(g, 4, y) === "hair") set(g, 4, y, "hairHi");
      if (get(g, 35, y) === "hair") set(g, 35, y, "hairHi");
    }
  if (st === "bob")
    for (let y = 17; y <= 25; y++) {
      if (get(g, 9, y) === "hair") set(g, 9, y, "hairShadow");
      if (get(g, 30, y) === "hair") set(g, 30, y, "hairShadow");
    }

  // 6c. Outfit.
  if (look.outfit === "sailor") {
    for (let x = 11; x <= 28; x++) if (get(g, x, 35) === "cloth" || get(g, x, 35) === "clothShadow") set(g, x, 35, "collar");
    stamp(g, 17, 36, ["rrrrrr", ".rrrr.", "..rr.."]);
  } else if (look.outfit === "cardigan") {
    stamp(g, 19, 37, ["r"]);
    stamp(g, 19, 39, ["r"]);
    for (let y = 36; y < SIZE; y++) {
      set(g, 15, y, "clothShadow");
      set(g, 24, y, "clothShadow");
    }
  } else {
    pair(g, 16, 36, ["r", "r", "r"]);
    for (let x = 10; x <= 29; x++) if (get(g, x, 34) === "cloth") set(g, x, 34, "clothShadow");
  }

  // 7. Features.
  const brows = state === "blocked" ? BROWS.raised : state === "error" ? BROWS.worried : BROWS[look.brows];
  pair(g, 13, 17, brows);
  pair(g, 13, 19, EYES[state]);
  set(g, 19, 25, "skinShadow"); // nose
  const mouth = { idle: MOUTHS[look.idleMouth], working: MOUTHS.focus, blocked: MOUTHS.gasp, done: MOUTHS.grin, error: MOUTHS.wobble }[
    state
  ];
  stamp(g, 17, 27, mouth);

  // 8. State extras.
  if (state === "done" || (state === "blocked" && look.style === "twintails") || (look.rosy && state === "idle")) pair(g, 12, 26, ["bbb"]);
  if (state === "blocked") stamp(g, 29, 11, [".x.", "xxx", "xxx", "xxx", ".x."]);
  if (state === "done") {
    stamp(g, 31, 3, ["..y..", "..y..", "yyyyy", "..y..", "..y.."]);
    set(g, 6, 6, "sparkle");
  }
  if (state === "error") stamp(g, 14, 25, ["t", "t", "t", "t"]);
  if (state === "working") stamp(g, 29, 8, ["y.y.y"]); // "..." thinking dots

  // 9. Accessories.
  if (st === "twintails") {
    pair(g, 5, 13, ["aaaa", "aaaa"]);
    stamp(g, 20, 1, ["h.", "hh", ".h", ".h"]); // ahoge
  } else if (st === "hime") {
    both(g, 10, 13, "accent");
  } else {
    stamp(g, 24, 9, [".a.a.", "aayaa", ".a.a."]); // flower clip
  }

  // 10. Outline: empty pixels touching the figure.
  const out = g.map((row) => row.slice());
  for (let y = 0; y < SIZE; y++)
    for (let x = 0; x < SIZE; x++) {
      if (g[y][x] !== null) continue;
      const touches = [
        [1, 0],
        [-1, 0],
        [0, 1],
        [0, -1],
      ].some(([dx, dy]) => {
        const k = get(g, x + dx, y + dy);
        return k !== null && k !== "sparkle" && k !== "outline";
      });
      if (touches) out[y][x] = "outline";
    }
  return out;
}

export type Layer = [color: string, rects: number[]];

/**
 * Colour layers, largest first. Each layer's rects cover its own pixels and
 * every pixel of the layers drawn after it, so antialiased edges between two
 * colours never show the background through a seam.
 */
export function encode(g: Grid, colors: Record<string, string>): Layer[] {
  const palette = { ...BASE, ...colors };
  const counts = new Map<string, number>();
  for (const row of g) for (const k of row) if (k) counts.set(k, (counts.get(k) ?? 0) + 1);
  for (const k of counts.keys()) if (!palette[k]) throw new Error(`no colour for key ${k}`);
  const order = [...counts.keys()].sort((a, b) => counts.get(b)! - counts.get(a)! || a.localeCompare(b));
  return order.map((key, i) => {
    const later = new Set(order.slice(i));
    const mask = g.map((row) => row.map((k) => k !== null && later.has(k)));
    return [palette[key], mergeRects(mask)];
  });
}

/** Horizontal runs, then identical runs in consecutive rows merged into one rect. Flat [x,y,w,h,...]. */
export function mergeRects(mask: boolean[][]): number[] {
  const done: number[][] = [];
  let open = new Map<string, number[]>();
  for (let y = 0; y < mask.length; y++) {
    const next = new Map<string, number[]>();
    let x = 0;
    while (x < mask[y].length) {
      if (!mask[y][x]) {
        x++;
        continue;
      }
      const x0 = x;
      while (x < mask[y].length && mask[y][x]) x++;
      const key = `${x0}:${x - x0}`;
      const r = open.get(key);
      if (r) {
        r[3]++;
        next.set(key, r);
        open.delete(key);
      } else next.set(key, [x0, y, x - x0, 1]);
    }
    for (const r of open.values()) done.push(r);
    open = next;
  }
  for (const r of open.values()) done.push(r);
  done.sort((a, b) => a[1] - b[1] || a[0] - b[0]);
  return done.flat();
}
