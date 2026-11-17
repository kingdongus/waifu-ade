// Some supplied 4×4 sheets have evenly spaced rows but compressed columns:
// the image dimensions are correct while each successive body slides left in
// its nominal cell. Register the artwork at build time, never during a frame.
import type { Image } from "./png.ts";

export interface WalkAtlas {
  frameWidth: number;
  frameHeight: number;
  imageWidth: number;
  imageHeight: number;
  framesPerDirection: number;
  directionRows: Record<string, number>;
  /** Verified source row boundaries when loose details cross the nominal grid. */
  rowCuts?: number[];
  /** A verified fixed grid; preserve authored cores and multi-body compositions. */
  registration?: "authored";
}
interface Component {
  pixels: number[];
  left: number;
  right: number;
  top: number;
  bottom: number;
  bodyX: number;
}
export interface WalkRegistration {
  /** Measured translation across a four-frame cycle, in source pixels. */
  drift: number;
  corrected: boolean;
  rows: { cuts: number[]; origins: number[]; dy: number; sourceY: [number, number] }[];
}

function rowBodies(image: Image, top: number, height: number): Component[] {
  const width = image.width,
    seen = new Uint8Array(width * height),
    components: Component[] = [];
  const alpha = (p: number) => image.data[(top * width + p) * 4 + 3];
  for (let p = 0; p < seen.length; p++) {
    if (seen[p] || !alpha(p)) continue;
    const pixels = [p];
    seen[p] = 1;
    let left = width,
      right = 0,
      y0 = height,
      bottom = 0;
    for (let i = 0; i < pixels.length; i++) {
      const x = pixels[i] % width,
        y = Math.floor(pixels[i] / width);
      left = Math.min(left, x);
      right = Math.max(right, x + 1);
      y0 = Math.min(y0, y);
      bottom = Math.max(bottom, y + 1);
      for (let yy = Math.max(0, y - 1); yy <= Math.min(height - 1, y + 1); yy++) {
        for (let xx = Math.max(0, x - 1); xx <= Math.min(width - 1, x + 1); xx++) {
          const q = yy * width + xx;
          if (!seen[q] && alpha(q)) {
            seen[q] = 1;
            pixels.push(q);
          }
        }
      }
    }
    // Head/torso, not the extrema of swinging feet, arms, spears or tails.
    const body = pixels.filter((p) => Math.floor(p / width) < y0 + (bottom - y0) * 0.65);
    const bodyX = body.reduce((sum, p) => sum + (p % width) + 0.5, 0) / body.length;
    components.push({ pixels, left, right, top: y0, bottom, bodyX });
  }
  components.sort((a, b) => b.pixels.length - a.pixels.length);
  if (components.length < 4 || (components[4]?.pixels.length ?? 0) > components[3].pixels.length / 3) {
    throw Error("Walking row needs four distinct bodies; inspect this atlas before slicing it");
  }
  const bodies = components.slice(0, 4).sort((a, b) => a.left - b.left);
  if (bodies.some((body, i) => i > 0 && body.left < bodies[i - 1].right)) throw Error("Walking bodies overlap horizontally");
  return bodies;
}

const mean = (xs: number[]) => xs.reduce((a, b) => a + b, 0) / xs.length;
const median = (xs: number[]) => {
  const a = xs.toSorted((a, b) => a - b);
  return (a[1] + a[2]) / 2;
};

export function registerWalks(image: Image, meta: WalkAtlas): WalkRegistration {
  const { frameWidth: fw, frameHeight: fh } = meta;
  if (
    image.width !== fw * 4 ||
    image.height !== fh * 4 ||
    meta.imageWidth !== image.width ||
    meta.imageHeight !== image.height ||
    meta.framesPerDirection !== 4 ||
    ![16, 32, 64, 128].includes(fw) ||
    ![16, 32, 64, 128].includes(fh) ||
    (fw !== fh && meta.registration !== "authored") ||
    ["down", "left", "right", "up"]
      .map((d) => meta.directionRows[d])
      .toSorted()
      .join() !== "0,1,2,3"
  ) {
    throw Error("Expected four directions and four frames on a supported walking atlas");
  }
  const yCuts = meta.rowCuts ?? [0, fh, fh * 2, fh * 3, fh * 4];
  if (
    yCuts.length !== 5 ||
    yCuts[0] !== 0 ||
    yCuts[4] !== image.height ||
    yCuts.some((y, i) => !Number.isInteger(y) || (i > 0 && y <= yCuts[i - 1]))
  ) {
    throw Error("Walking row cuts must partition the entire source image");
  }
  if (meta.registration === "authored") {
    if (meta.rowCuts) throw Error("An authored walking grid cannot override its row boundaries");
    return {
      drift: 0,
      corrected: false,
      rows: Array.from({ length: 4 }, (_, r) => ({
        cuts: [0, fw, fw * 2, fw * 3, fw * 4],
        origins: [0, fw, fw * 2, fw * 3],
        dy: 0,
        sourceY: [r * fh, (r + 1) * fh] as [number, number],
      })),
    };
  }
  const bodies = Array.from({ length: 4 }, (_, row) => rowBodies(image, yCuts[row], yCuts[row + 1] - yCuts[row]));
  const pitches = bodies.map((row) => row.reduce((sum, body, frame) => sum + (frame - 1.5) * body.bodyX, 0) / 5);
  const pitch = mean(pitches),
    drift = (fw - pitch) * 3;
  // Require the same monotonic drift in every facing. Ordinary gait, hopping
  // and wing movement are not evidence of a mispacked sheet.
  const corrected =
    Math.abs(drift) >= 1 && pitches.every((p) => Math.sign(fw - p) === Math.sign(drift)) && Math.max(...pitches) - Math.min(...pitches) < 1;
  const rows = bodies.map((row, r) => {
    const sourceY: [number, number] = [yCuts[r], yCuts[r + 1]];
    if (!corrected) return { cuts: [0, fw, fw * 2, fw * 3, fw * 4], origins: [0, fw, fw * 2, fw * 3], dy: 0, sourceY };
    const cuts = [0];
    for (let f = 1; f < 4; f++) {
      const midpoint = (row[f - 1].right + row[f].left) / 2;
      const clear: number[] = [];
      for (let x = row[f - 1].right; x < row[f].left; x++) {
        let empty = true;
        for (let y = sourceY[0]; y < sourceY[1]; y++)
          if (image.data[(y * image.width + x) * 4 + 3]) {
            empty = false;
            break;
          }
        if (empty) clear.push(x);
      }
      clear.sort((a, b) => Math.abs(a - midpoint) - Math.abs(b - midpoint) || a - b);
      if (!clear.length) throw Error("No transparent separation between walking frames");
      cuts.push(clear[0]);
    }
    cuts.push(image.width);
    const centre = mean(row.map((body) => body.bodyX));
    // Fit one pitch over the whole sheet instead of recentering each pose's
    // bounding box. This removes packing drift without following tail/arm sway.
    const origins = row.map((_, f) => Math.round(centre + (f - 1.5) * pitch - fw / 2));
    return { cuts, origins, dy: 0, sourceY };
  });
  if (corrected) {
    const baselines = rows.map((row, r) => {
      const bottoms = [0, 0, 0, 0];
      for (let f = 0; f < 4; f++)
        for (let y = row.sourceY[0]; y < row.sourceY[1]; y++)
          for (let x = row.cuts[f]; x < row.cuts[f + 1]; x++) {
            if (image.data[(y * image.width + x) * 4 + 3]) bottoms[f] = y - r * fh + 1;
          }
      return median(bottoms);
    });
    // One ground line per facing. Preserve within-cycle vertical motion (and
    // leave genuinely regular sheets such as Blobfish and Bee Pepe alone).
    const ground = baselines[meta.directionRows.down];
    rows.forEach((row, r) => {
      row.dy = Math.round(ground - baselines[r]);
    });
  }
  return { drift, corrected, rows };
}

/** Keep the original scale, expanding the padded canvas for larger creatures. */
export function walkCanvasSize(meta: Pick<WalkAtlas, "frameWidth" | "frameHeight">): number {
  return Math.max(144, meta.frameWidth * 2 + 16, meta.frameHeight * 2 + 16);
}

/** Translate whole source pixels onto a padded 2× canvas. */
export function walkingFrame(image: Image, meta: WalkAtlas, registration: WalkRegistration, direction: string, frame: number): Image {
  const rowIndex = meta.directionRows[direction],
    row = registration.rows[rowIndex];
  if (!row || !Number.isInteger(frame) || frame < 0 || frame > 3) throw Error("Unknown walking frame");
  const size = walkCanvasSize(meta),
    scale = 2,
    offsetX = (size - meta.frameWidth * scale) / 2,
    offsetY = (size - meta.frameHeight * scale) / 2;
  const data = new Uint8Array(size * size * 4);
  for (let y = row.sourceY[0]; y < row.sourceY[1]; y++)
    for (let x = row.cuts[frame]; x < row.cuts[frame + 1]; x++) {
      const src = (y * image.width + x) * 4;
      // Leave regular exports byte-identical, including invisible RGB values.
      if (!image.data[src + 3] && registration.corrected) continue;
      const dx = offsetX + (x - row.origins[frame]) * scale,
        dy = offsetY + (y - rowIndex * meta.frameHeight + row.dy) * scale;
      if (dx < 3 || dy < 3 || dx + scale > size - 3 || dy + scale > size - 3)
        throw Error("Registered walking sprite exceeds its padded canvas");
      for (let yy = 0; yy < scale; yy++)
        for (let xx = 0; xx < scale; xx++) data.set(image.data.subarray(src, src + 4), ((dy + yy) * size + dx + xx) * 4);
    }
  return { width: size, height: size, data };
}
