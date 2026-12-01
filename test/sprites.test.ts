import { test } from "node:test";
import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { LOOKS } from "../art/looks.ts";
import { SIZE, encode, mergeRects, portrait } from "../art/portrait.ts";
import { BASE_ROSTER as ROSTER, STATES } from "../src/roster/characters.ts";
import { ART_DIR, PORTRAIT_PX, build, writeBuild } from "../scripts/build-sprites.ts";
import { blockSize, decodePng, encodePng, preparePortrait, type Image } from "../src/png.ts";
import { checkCharacter } from "../src/art.ts";

function img(w: number, h: number, px: (x: number, y: number) => [number, number, number, number]): Image {
  const data = new Uint8Array(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) data.set(px(x, y), (y * w + x) * 4);
  return { width: w, height: h, data };
}
/** A tiny pixel-art face: a few flat colours. */
const pixelArt = (n: number) =>
  img(n, n, (x, y) =>
    (x - n / 2) ** 2 + (y - n / 2) ** 2 < (n / 3) ** 2 ? (x % 7 === 0 ? [40, 30, 60, 255] : [240, 200, 170, 255]) : [0, 0, 0, 0],
  );
const upscale = (src: Image, k: number) =>
  img(
    src.width * k,
    src.height * k,
    (x, y) =>
      [
        ...src.data.subarray(
          (Math.floor(y / k) * src.width + Math.floor(x / k)) * 4,
          (Math.floor(y / k) * src.width + Math.floor(x / k)) * 4 + 4,
        ),
      ] as any,
  );

test("app/assets/portraits and app/assets/roster.json are built from the current roster and art", () => {
  assert.deepEqual(writeBuild(build(), true), [], "run npm run sprites");
});

test("PNG: encode → decode round-trips RGBA", () => {
  const a = pixelArt(24);
  const b = decodePng(encodePng(a));
  assert.equal(b.width, 24);
  assert.deepEqual(Buffer.from(b.data), Buffer.from(a.data));
});

test("pixel art saved upscaled is detected and rebuilt with hard edges at 384 px", () => {
  const native = pixelArt(64);
  assert.equal(blockSize(upscale(native, 8)), 8);
  const p = preparePortrait(upscale(native, 8), PORTRAIT_PX);
  assert.equal(p.kind, "pixel");
  assert.deepEqual(p.native, { width: 64, height: 64 });
  assert.equal(p.factor, 6, "64 × 6 = 384");
  // every 6×6 block is one colour
  const o = (x: number, y: number) => Buffer.from(p.image.data.subarray((y * 384 + x) * 4, (y * 384 + x) * 4 + 4)).toString("hex");
  for (const [x, y] of [
    [100, 100],
    [200, 150],
    [190, 260],
  ]) {
    const bx = x - (x % 6),
      by = y - (y % 6);
    assert.equal(o(x, y), o(bx, by));
  }
  // 40×40 doesn't divide 384: ×9 = 360, centred with a 12 px transparent border
  const q = preparePortrait(pixelArt(40), PORTRAIT_PX);
  assert.equal(q.factor, 9);
  assert.equal(q.image.data[(5 * 384 + 5) * 4 + 3], 0);
});

test("smooth art is treated as an illustration and area-resampled", () => {
  const smooth = img(600, 600, (x, y) => [x % 256, y % 256, (x * y) % 256, 255]);
  const p = preparePortrait(smooth, PORTRAIT_PX);
  assert.equal(p.kind, "illustration");
  assert.equal(p.image.width, PORTRAIT_PX);
});

test("art import checks: roster id, required states, one canvas size", () => {
  const root = mkdtempSync(join(tmpdir(), "art-"));
  const ok = join(root, "soleil");
  mkdirSync(ok);
  for (const s of STATES) writeFileSync(join(ok, `${s}.png`), encodePng(upscale(pixelArt(64), 4)));
  writeFileSync(join(ok, "talk.png"), encodePng(upscale(pixelArt(64), 4)));
  writeFileSync(join(ok, "wave.png"), encodePng(pixelArt(8)));
  const good = checkCharacter(ok);
  assert.deepEqual(good.problems, []);
  assert.match(good.kind, /pixel art, 64×64 native, ×6/);
  assert.ok(good.files.includes("talk.png"));
  assert.ok(good.warnings.some((w) => w.includes("wave.png")));

  const bad = join(root, "haley");
  mkdirSync(bad);
  writeFileSync(join(bad, "idle.png"), encodePng(pixelArt(64)));
  writeFileSync(join(bad, "done.png"), encodePng(pixelArt(48)));
  const b = checkCharacter(bad);
  assert.ok(b.problems.some((p) => p.includes("isn't in the roster")));
  assert.ok(b.problems.some((p) => p.includes("missing working.png")));
  assert.ok(b.problems.some((p) => p.includes("differ in size")));
});

test("imported art builds all characters; replacement art and extra frames are picked up", () => {
  const artDir = mkdtempSync(join(tmpdir(), "art-"));
  cpSync(ART_DIR, artDir, { recursive: true });
  for (const s of [...STATES, "talk", "blink"]) writeFileSync(join(artDir, "mina", `${s}.png`), encodePng(pixelArt(96)));
  const b = build(artDir);
  assert.match(
    b.report.find((l) => l.startsWith("mina"))!,
    /pixel art 96×96 ×4; frames idle, working, blocked, done, error, talk, blink/,
  );
  assert.match(
    b.report.find((l) => l.startsWith("soleil"))!,
    /illustration/,
  );
  assert.ok(b.files.has("mina/blink.png"));
  assert.deepEqual(JSON.parse(b.roster).characters.mina.frames, ["idle", "working", "blocked", "done", "error", "talk", "blink"]);
});

test("procedural template has five distinct expressions", () => {
  for (const [id, look] of Object.entries(LOOKS)) {
    const grids = STATES.map((s) => JSON.stringify(portrait(look, s)));
    assert.equal(new Set(grids).size, STATES.length, `${id} has duplicate expressions`);
  }
  assert.equal(SIZE, 40);
});

test("mergeRects merges runs vertically (kept for the art tools)", () => {
  assert.deepEqual(
    mergeRects([
      [true, true],
      [true, true],
    ]),
    [0, 0, 2, 2],
  );
  assert.ok(encode(portrait(LOOKS.example, "idle"), LOOKS.example.colors).length > 5);
});

test("all imported characters have consistent canvases and seven frames", () => {
  assert.equal(ROSTER.length, 85);
  for (const c of ROSTER) {
    const check = checkCharacter(join(ART_DIR, c.id));
    assert.deepEqual(check.problems, [], c.id);
    assert.equal(check.files.length, 7, c.id);
  }
});
