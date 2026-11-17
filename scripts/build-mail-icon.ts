// Matches the existing generated pixel UI icons: parchment, folded seams, wax seal.
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { encodePng } from "../src/png.ts";
const rows = [
  "................",
  "................",
  "..dddddddddddd..",
  ".dlllllllllllld.",
  ".dlppppppppppld.",
  ".dpdppppppppdpd.",
  ".dppdppppppdppd.",
  ".dpppddddddpppd.",
  ".dppppprrpppppd.",
  ".dpppprrrrppppd.",
  ".dpppdprrpdpppd.",
  ".dppdppppppdppd.",
  ".dddddddddddddd.",
  "..ssssssssssss..",
  "................",
  "................",
];
const colors: Record<string, string> = { d: "654a32", l: "fff3ca", p: "e8ce92", r: "bc5963", s: "101722" };
if (rows.length !== 16 || rows.some((row) => row.length !== 16)) throw Error("Mail icon must be 16 × 16 pixels");
const data = new Uint8Array(16 * 16 * 4);
rows.forEach((row, y) =>
  [...row].forEach((c, x) => {
    if (c === ".") return;
    const i = (y * 16 + x) * 4,
      color = colors[c];
    data.set([parseInt(color.slice(0, 2), 16), parseInt(color.slice(2, 4), 16), parseInt(color.slice(4, 6), 16), c === "s" ? 100 : 255], i);
  }),
);
const output = join(import.meta.dirname, "../mod/companion/icons/mail.png"),
  png = encodePng({ width: 16, height: 16, data });
if (process.argv.includes("--check")) {
  if (!readFileSync(output).equals(png)) throw Error("Regenerate the mail icon: node scripts/build-mail-icon.ts");
} else writeFileSync(output, png);
