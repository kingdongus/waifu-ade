import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { decodePng, type Image } from "../src/png.ts";
import { registerWalks, walkingFrame, type WalkAtlas } from "../src/walks.ts";
import { ROSTER } from "../src/roster/characters.ts";

const root = join(import.meta.dirname, "..");
const meta: WalkAtlas = {
  frameWidth: 16,
  frameHeight: 16,
  imageWidth: 64,
  imageHeight: 64,
  framesPerDirection: 4,
  directionRows: { down: 0, left: 1, right: 2, up: 3 },
};
function fixture(pitch: number, tail: boolean): Image {
  const data = new Uint8Array(64 * 64 * 4);
  const pixel = (x: number, y: number, colour: number[]) => data.set(colour, (y * 64 + x) * 4);
  for (let row = 0; row < 4; row++)
    for (let frame = 0; frame < 4; frame++) {
      const x = 7 + frame * pitch,
        y = row * 16 + 3 - (frame % 2);
      for (let yy = y; yy < y + 9; yy++) for (let xx = x; xx < x + 4; xx++) pixel(xx, yy, [180, 90, 30, 255]);
      if (tail && frame === 3) for (let xx = x - 6; xx < x; xx++) pixel(xx, y + 7, [120, 20, 230, 255]);
    }
  return { width: 64, height: 64, data };
}
function extents(image: Image) {
  let left = image.width,
    right = 0,
    top = image.height,
    bottom = 0;
  for (let y = 0; y < image.height; y++)
    for (let x = 0; x < image.width; x++)
      if (image.data[(y * image.width + x) * 4 + 3]) {
        left = Math.min(left, x);
        right = Math.max(right, x + 1);
        top = Math.min(top, y);
        bottom = Math.max(bottom, y + 1);
      }
  return { left, right, top, bottom };
}
function headCentre(image: Image): number {
  const { top, bottom } = extents(image);
  let sum = 0,
    count = 0;
  for (let y = top; y < top + (bottom - top) * 0.5; y++)
    for (let x = 0; x < image.width; x++) {
      if (image.data[(y * image.width + x) * 4 + 3]) {
        sum += x + 0.5;
        count++;
      }
    }
  return sum / count;
}
// Ignore detached details when measuring the body's feet. A stray fragment
// below the boots used to make the full bounding box look correctly grounded.
function bodyBottom(image: Image): number {
  const seen = new Set<number>();
  let largest = 0,
    bottom = 0;
  for (let p = 0; p < image.width * image.height; p++) {
    if (seen.has(p) || !image.data[p * 4 + 3]) continue;
    const pixels = [p];
    seen.add(p);
    let feet = 0;
    for (let i = 0; i < pixels.length; i++) {
      const x = pixels[i] % image.width,
        y = Math.floor(pixels[i] / image.width);
      feet = Math.max(feet, y + 1);
      for (let yy = Math.max(0, y - 1); yy <= Math.min(image.height - 1, y + 1); yy++) {
        for (let xx = Math.max(0, x - 1); xx <= Math.min(image.width - 1, x + 1); xx++) {
          const next = yy * image.width + xx;
          if (!seen.has(next) && image.data[next * 4 + 3]) {
            seen.add(next);
            pixels.push(next);
          }
        }
      }
    }
    if (pixels.length > largest) {
      largest = pixels.length;
      bottom = feet;
    }
  }
  return bottom;
}
function colours(images: Image[], scale = 1): Map<string, number> {
  const counts = new Map<string, number>();
  for (const image of images)
    for (let p = 0; p < image.data.length; p += 4)
      if (image.data[p + 3]) {
        const key = image.data.subarray(p, p + 4).join();
        counts.set(key, (counts.get(key) || 0) + 1 / (scale * scale));
      }
  return counts;
}

test("mispacked frames keep a stable body, their own tail, every pixel and the authored bob", () => {
  const source = fixture(14, true),
    registration = registerWalks(source, meta);
  assert.ok(registration.corrected);
  assert.ok(registration.drift > 5.9);
  const frames = Array.from({ length: 4 }, (_, f) => walkingFrame(source, meta, registration, "up", f));
  assert.equal(new Set(frames.map(headCentre)).size, 1, "straight movement must not sway with the atlas columns");
  assert.equal(extents(frames[0]).top - extents(frames[1]).top, 2, "keep the one-source-pixel walking bob");
  assert.ok(!colours([frames[2]]).has("120,20,230,255"), "next frame's tail leaked through the nominal grid cut");
  assert.ok(colours([frames[3]]).has("120,20,230,255"), "detached/extended parts must stay with their body");
  const all = Object.keys(meta.directionRows).flatMap((d) =>
    Array.from({ length: 4 }, (_, f) => walkingFrame(source, meta, registration, d, f)),
  );
  assert.deepEqual(colours(all, 2), colours([source]), "translate only: never trim, stretch, repaint or duplicate pixels");
});

test("a regular sheet is not recentered when an arm or tail changes its bounding box", () => {
  const source = fixture(16, true),
    registration = registerWalks(source, meta);
  assert.equal(registration.corrected, false);
  assert.deepEqual(registration.rows[0].origins, [0, 16, 32, 48]);
  const frames = Array.from({ length: 4 }, (_, f) => walkingFrame(source, meta, registration, "down", f));
  assert.equal(new Set(frames.map(headCentre)).size, 1);
  assert.ok(extents(frames[3]).left < extents(frames[0]).left, "the tail must extend; the body must not move to compensate");
});

test("large authored multi-body sprites keep their full scale and fixed grid", () => {
  const width = 512,
    data = new Uint8Array(width * width * 4);
  // Two equally large, disconnected bodies per cell: a component-based atlas
  // detector cannot slice this layout. Also change a limb without recentering.
  for (let r = 0; r < 4; r++)
    for (let f = 0; f < 4; f++) {
      for (const start of [8, 70])
        for (let y = 8; y < 124; y++)
          for (let x = start; x < start + 40; x++) {
            data.set([70, 110, 180, 255], ((r * 128 + y) * width + f * 128 + x) * 4);
          }
      data.set([240, 70, 20, 255], ((r * 128 + 123) * width + f * 128 + 110 + f) * 4);
    }
  const source = { width, height: width, data };
  const large: WalkAtlas = { ...meta, frameWidth: 128, frameHeight: 128, imageWidth: width, imageHeight: width, registration: "authored" };
  const registration = registerWalks(source, large);
  assert.equal(registration.corrected, false);
  const frames = ["down", "left", "right", "up"].flatMap((d) =>
    Array.from({ length: 4 }, (_, f) => walkingFrame(source, large, registration, d, f)),
  );
  for (const frame of frames) {
    assert.equal(frame.width, 272);
    assert.equal(frame.height, 272);
    assert.equal(extents(frame).bottom, 256, "same ground line in every frame");
    assert.equal(extents(frame).left, 24, "do not recenter around the moving limb");
  }
  assert.deepEqual(colours(frames, 2), colours([source]), "preserve every pixel at 2×, never downsample the larger source");
  assert.throws(() => registerWalks(source, { ...large, rowCuts: [0, 128, 256, 384, 512] }), /authored walking grid/);
});

test("Miso's right-facing boots reach the ground; the next row's ears stay in the upward frames", () => {
  const source = decodePng(readFileSync(join(root, "art/walks/miso/sheet.png")));
  const meta: WalkAtlas = JSON.parse(readFileSync(join(root, "art/walks/miso/manifest.json"), "utf8"));
  const registration = registerWalks(source, meta);
  for (const direction of ["down", "left", "right", "up"]) {
    const frames = Array.from({ length: 4 }, (_, f) => walkingFrame(source, meta, registration, direction, f));
    const feet = frames.map(bodyBottom).toSorted((a, b) => a - b);
    assert.equal((feet[1] + feet[2]) / 2, 98, `${direction}: feet must share the ground line`);
    if (direction === "right")
      for (const frame of frames) {
        assert.equal(bodyBottom(frame), extents(frame).bottom, "no other direction's pixels below the boots");
      }
  }
  // Reproduce the actual regression: nominal cuts swallowed the upward ear
  // tips, putting the right-facing feet ten output pixels above their shadow.
  const nominal = { ...meta, rowCuts: undefined };
  const old = walkingFrame(source, nominal, registerWalks(source, nominal), "right", 0);
  assert.equal(extents(old).bottom - bodyBottom(old), 10);
});

test("every roster export preserves all source pixels; Miso's upward cycle has no packing drift", () => {
  for (const c of ROSTER) {
    const source = decodePng(readFileSync(join(root, "art/walks", c.id, "sheet.png")));
    const meta = JSON.parse(readFileSync(join(root, "art/walks", c.id, "manifest.json"), "utf8"));
    const frames = ["down", "left", "right", "up"].flatMap((d) =>
      Array.from({ length: 4 }, (_, f) => decodePng(readFileSync(join(root, "mod/companion/walks", c.id, `${d}-${f}.png`)))),
    );
    assert.deepEqual(colours(frames, 2), colours([source]), c.id);
    if (registerWalks(source, meta).corrected)
      for (let row = 0; row < 4; row++) {
        const xs = frames.slice(row * 4, row * 4 + 4).map((image) => headCentre(image) / 2);
        // Allow authored leaning/pose changes, but never the 3–13px sheet drift.
        assert.ok(Math.max(...xs) - Math.min(...xs) < 2.5, `${c.id} row ${row}: ${xs}`);
      }
  }
  const frames = Array.from({ length: 4 }, (_, f) => decodePng(readFileSync(join(root, "mod/companion/walks/miso", `up-${f}.png`))));
  const centres = frames.map((image) => headCentre(image) / 2);
  assert.ok(Math.max(...centres) - Math.min(...centres) < 1, `Miso's head moves sideways: ${centres}`);
  const miso = JSON.parse(readFileSync(join(root, "art/walks/miso/manifest.json"), "utf8"));
  const source = decodePng(readFileSync(join(root, "art/walks/miso/sheet.png")));
  const old = {
    corrected: false,
    drift: 0,
    rows: Array.from({ length: 4 }, (_, r) => ({
      cuts: [0, 32, 64, 96, 128],
      origins: [0, 32, 64, 96],
      dy: 0,
      sourceY: [r * 32, (r + 1) * 32] as [number, number],
    })),
  };
  const before = Array.from({ length: 4 }, (_, f) => headCentre(walkingFrame(source, miso, old, "up", f)) / 2);
  assert.ok(Math.max(...before) - Math.min(...before) > 10, "the regression fixture must reproduce the reported problem");
});

test("rectangular ensemble atlas preserves every member and source pixel", () => {
  const dir = join(root, "art/walks/delhitubbies");
  const meta = JSON.parse(readFileSync(join(dir, "manifest.json"), "utf8"));
  const source = decodePng(readFileSync(join(dir, "sheet.png")));
  assert.equal(meta.frameWidth, 64);
  assert.equal(meta.frameHeight, 32);
  const registration = registerWalks(source, meta);
  const frames = ["down", "left", "right", "up"].flatMap((d) =>
    Array.from({ length: 4 }, (_, f) => walkingFrame(source, meta, registration, d, f)),
  );
  assert.ok(frames.every((f) => f.width === 144 && f.height === 144));
  assert.deepEqual(colours(frames, 2), colours([source]), "all four members remain intact without stretching");
});
