// The icons of the actions a waifu's controls offer, drawn like the other 16-pixel UI icons: one
// colour, two-pixel strokes. Dismiss ends a session, so it alone is red.
//   node scripts/build-action-icons.ts [--check]
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { encodePng } from "../src/png.ts";

const GOLD = "d6b66d",
  RED = "e8767d";
const icons: Record<string, { colour: string; rows: string[] }> = {
  // A terminal window with its prompt.
  terminal: {
    colour: GOLD,
    rows: [
      "................",
      "................",
      "..aaaaaaaaaaaa..",
      ".aaaaaaaaaaaaaa.",
      ".aa..........aa.",
      ".aa.aa.......aa.",
      ".aa..aa......aa.",
      ".aa...aa.....aa.",
      ".aa..aa......aa.",
      ".aa.aa..aaaa.aa.",
      ".aa..........aa.",
      ".aaaaaaaaaaaaaa.",
      "..aaaaaaaaaaaa..",
      "................",
      "................",
      "................",
    ],
  },
  // A speech bubble.
  chat: {
    colour: GOLD,
    rows: [
      "................",
      "..aaaaaaaaaaaa..",
      ".aaaaaaaaaaaaaa.",
      ".aa..........aa.",
      ".aa..........aa.",
      ".aa.aa.aa.aa.aa.",
      ".aa.aa.aa.aa.aa.",
      ".aa..........aa.",
      ".aa..........aa.",
      ".aaaaaaaaaaaaaa.",
      "..aaaaaaaaaaaa..",
      "....aaa.........",
      "...aaa..........",
      "...aa...........",
      "................",
      "................",
    ],
  },
  // A sight: find it on its island.
  locate: {
    colour: GOLD,
    rows: [
      "................",
      ".......aa.......",
      ".......aa.......",
      ".....aaaaaa.....",
      "....aa....aa....",
      "...aa......aa...",
      "...a...aa...a...",
      ".aaa..aaaa..aaa.",
      ".aaa..aaaa..aaa.",
      "...a...aa...a...",
      "...aa......aa...",
      "....aa....aa....",
      ".....aaaaaa.....",
      ".......aa.......",
      ".......aa.......",
      "................",
    ],
  },
  // A crescent moon.
  rest: {
    colour: GOLD,
    rows: [
      "................",
      "......aaaa......",
      "....aaaa........",
      "...aaaa.........",
      "..aaaa..........",
      "..aaa...........",
      ".aaaa...........",
      ".aaaa...........",
      ".aaaa...........",
      ".aaaaa.......a..",
      "..aaaaa.....aa..",
      "..aaaaaaa.aaaa..",
      "...aaaaaaaaaa...",
      "....aaaaaaaa....",
      "......aaaa......",
      "................",
    ],
  },
  // Out through the door.
  dismiss: {
    colour: RED,
    rows: [
      "................",
      ".aaaaaaaa.......",
      ".aaaaaaaa.......",
      ".aa.............",
      ".aa.......aa....",
      ".aa........aa...",
      ".aa.........aa..",
      ".aa..aaaaaaaaaa.",
      ".aa..aaaaaaaaaa.",
      ".aa.........aa..",
      ".aa........aa...",
      ".aa.......aa....",
      ".aa.............",
      ".aaaaaaaa.......",
      ".aaaaaaaa.......",
      "................",
    ],
  },
  // An arrow leaving a frame: a link that opens elsewhere.
  link: {
    colour: GOLD,
    rows: [
      "................",
      "........aaaaaaa.",
      "........aaaaaaa.",
      "............aaa.",
      "...........aaaa.",
      ".aaaaa....aaaaa.",
      ".aaaaa...aaa.aa.",
      ".aa.....aaa.....",
      ".aa....aaa......",
      ".aa...aaa....aa.",
      ".aa..........aa.",
      ".aa..........aa.",
      ".aa..........aa.",
      ".aaaaaaaaaaaaaa.",
      ".aaaaaaaaaaaaaa.",
      "................",
    ],
  },
  // A folded group: it opens to the right.
  folded: {
    colour: GOLD,
    rows: [
      "................",
      "................",
      "................",
      ".....aa.........",
      ".....aaa........",
      "......aaa.......",
      ".......aaa......",
      "........aaa.....",
      "........aaa.....",
      ".......aaa......",
      "......aaa.......",
      ".....aaa........",
      ".....aa.........",
      "................",
      "................",
      "................",
    ],
  },
  // An open group: what it holds is below.
  unfolded: {
    colour: GOLD,
    rows: [
      "................",
      "................",
      "................",
      "................",
      "................",
      "...aa......aa...",
      "...aaa....aaa...",
      "....aaa..aaa....",
      ".....aaaaaa.....",
      "......aaaa......",
      ".......aa.......",
      "................",
      "................",
      "................",
      "................",
      "................",
    ],
  },
  // A paper clip: attach files.
  attach: {
    colour: GOLD,
    rows: [
      "................",
      "........aaaa....",
      ".......aaaaaa...",
      ".......aa..aa...",
      "...aa..aa..aa...",
      "...aa..aa..aa...",
      "...aa..aa..aa...",
      "...aa..aa..aa...",
      "...aa..aa..aa...",
      "...aa..aa..aa...",
      "...aa..aa..aa...",
      "...aa......aa...",
      "...aa......aa...",
      "...aaaaaaaaaa...",
      "....aaaaaaaa....",
      "................",
    ],
  },
  // A closed padlock: nothing dismisses this waifu.
  lock: {
    colour: GOLD,
    rows: [
      "................",
      ".....aaaaaa.....",
      "....aaaaaaaa....",
      "....aa....aa....",
      "....aa....aa....",
      "....aa....aa....",
      "..aaaaaaaaaaaa..",
      "..aaaaaaaaaaaa..",
      "..aa........aa..",
      "..aa...aa...aa..",
      "..aa...aa...aa..",
      "..aa........aa..",
      "..aaaaaaaaaaaa..",
      "..aaaaaaaaaaaa..",
      "................",
      "................",
    ],
  },
  // An open padlock.
  unlock: {
    colour: GOLD,
    rows: [
      ".....aaaaaa.....",
      "....aaaaaaaa....",
      "....aa....aa....",
      "....aa....aa....",
      "....aa..........",
      "....aa..........",
      "..aaaaaaaaaaaa..",
      "..aaaaaaaaaaaa..",
      "..aa........aa..",
      "..aa...aa...aa..",
      "..aa...aa...aa..",
      "..aa........aa..",
      "..aaaaaaaaaaaa..",
      "..aaaaaaaaaaaa..",
      "................",
      "................",
    ],
  },
};

const check = process.argv.includes("--check");
for (const [name, { colour, rows }] of Object.entries(icons)) {
  if (rows.length !== 16 || rows.some((row) => row.length !== 16)) throw Error(`${name} must be 16 × 16 pixels`);
  const data = new Uint8Array(16 * 16 * 4),
    rgb = [0, 2, 4].map((at) => parseInt(colour.slice(at, at + 2), 16));
  rows.forEach((row, y) => [...row].forEach((c, x) => c !== "." && data.set([...rgb, 255], (y * 16 + x) * 4)));
  const output = join(import.meta.dirname, `../app/assets/ui/sprites/icons/action_${name}_16.png`),
    png = encodePng({ width: 16, height: 16, data });
  if (!check) writeFileSync(output, png);
  else if (!readFileSync(output).equals(png)) throw Error("Regenerate the action icons: node scripts/build-action-icons.ts");
}
