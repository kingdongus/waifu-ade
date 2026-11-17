import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { ROSTER } from "../src/roster/characters.ts";
import { decodePng } from "../src/png.ts";
import { walkCanvasSize } from "../src/walks.ts";
import { modFiles } from "../src/commands.ts";
const root = join(import.meta.dirname, "..");
test("all active walking sets are reproducible, installed and preserve transparent sprite silhouettes", () => {
  execFileSync(process.execPath, ["--disable-warning=ExperimentalWarning", "scripts/build-walks.ts", "--check"], { cwd: root });
  const files = new Set(modFiles());
  for (const c of ROSTER)
    for (const dir of ["down", "left", "right", "up"])
      for (let f = 0; f < 4; f++) {
        const path = `walks/${c.id}/${dir}-${f}`,
          normal = decodePng(readFileSync(join(root, "mod/companion", path + ".png"))),
          hover = decodePng(readFileSync(join(root, "mod/companion", path + "-hover.png")));
        const size = walkCanvasSize(JSON.parse(readFileSync(join(root, "art/walks", c.id, "manifest.json"), "utf8")));
        assert.ok(files.has(path + ".png"));
        assert.ok(files.has(path + "-hover.png"));
        assert.equal(normal.width, size);
        assert.equal(normal.height, size);
        let outline = 0;
        for (let i = 0; i < normal.data.length; i += 4) {
          if (normal.data[i + 3]) assert.deepEqual(hover.data.slice(i, i + 4), normal.data.slice(i, i + 4));
          else if (hover.data[i + 3]) {
            assert.deepEqual([...hover.data.slice(i, i + 4)], [255, 222, 64, 255]);
            outline++;
          }
        }
        assert.ok(outline > 0, c.id);
        assert.equal(hover.data[3], 0, "transparent padding");
      }
});
