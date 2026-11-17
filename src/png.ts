// Minimal PNG decode/encode (no dependencies), enough for portrait art:
// 8-bit greyscale, grey+alpha, RGB, RGBA and palette (1/2/4/8-bit), with or
// without tRNS, not interlaced. 16-bit channels are reduced to 8.

import { deflateSync, inflateSync } from "node:zlib";

export interface Image {
  width: number;
  height: number;
  /** RGBA, 4 bytes per pixel, row-major. */
  data: Uint8Array;
}

const SIG = [137, 80, 78, 71, 13, 10, 26, 10];

const CRC = new Uint32Array(256).map((_, n) => {
  let c = n;
  for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  return c >>> 0;
});
function crc32(buf: Uint8Array): number {
  let c = 0xffffffff;
  for (const b of buf) c = CRC[(c ^ b) & 0xff] ^ (c >>> 8);
  return (c ^ 0xffffffff) >>> 0;
}

export function decodePng(buf: Uint8Array): Image {
  for (let i = 0; i < 8; i++) if (buf[i] !== SIG[i]) throw new Error("not a PNG file");
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  let pos = 8;
  let width = 0,
    height = 0,
    depth = 0,
    type = 0,
    interlace = 0;
  let palette: Uint8Array | null = null,
    trns: Uint8Array | null = null;
  const idat: Uint8Array[] = [];
  while (pos < buf.length) {
    const len = dv.getUint32(pos);
    const kind = String.fromCharCode(...buf.subarray(pos + 4, pos + 8));
    const body = buf.subarray(pos + 8, pos + 8 + len);
    if (kind === "IHDR") {
      width = dv.getUint32(pos + 8);
      height = dv.getUint32(pos + 12);
      depth = body[8];
      type = body[9];
      interlace = body[12];
    } else if (kind === "PLTE") palette = body;
    else if (kind === "tRNS") trns = body;
    else if (kind === "IDAT") idat.push(body);
    else if (kind === "IEND") break;
    pos += 12 + len;
  }
  if (!width || !height) throw new Error("PNG has no IHDR");
  if (interlace) throw new Error("interlaced PNGs aren't supported: re-save without interlacing");
  const channels = { 0: 1, 2: 3, 3: 1, 4: 2, 6: 4 }[type as 0 | 2 | 3 | 4 | 6];
  if (!channels) throw new Error(`unsupported PNG colour type ${type}`);
  const bitsPerPixel = channels * depth;
  const stride = Math.ceil((width * bitsPerPixel) / 8);
  const bpp = Math.max(1, bitsPerPixel >> 3);
  const raw = inflateSync(Buffer.concat(idat));
  const rows: Uint8Array[] = [];
  let prev = new Uint8Array(stride);
  for (let y = 0; y < height; y++) {
    const f = raw[y * (stride + 1)];
    const line = Uint8Array.from(raw.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    for (let x = 0; x < stride; x++) {
      const a = x >= bpp ? line[x - bpp] : 0,
        b = prev[x],
        c = x >= bpp ? prev[x - bpp] : 0;
      if (f === 1) line[x] = (line[x] + a) & 255;
      else if (f === 2) line[x] = (line[x] + b) & 255;
      else if (f === 3) line[x] = (line[x] + ((a + b) >> 1)) & 255;
      else if (f === 4) {
        const p = a + b - c,
          pa = Math.abs(p - a),
          pb = Math.abs(p - b),
          pc = Math.abs(p - c);
        line[x] = (line[x] + (pa <= pb && pa <= pc ? a : pb <= pc ? b : c)) & 255;
      }
    }
    rows.push(line);
    prev = line;
  }
  const data = new Uint8Array(width * height * 4);
  const sample = (line: Uint8Array, i: number): number => {
    if (depth === 8) return line[i];
    if (depth === 16) return (line[i * 2] << 8) | line[i * 2 + 1];
    const per = 8 / depth,
      byte = line[Math.floor(i / per)],
      shift = (per - 1 - (i % per)) * depth;
    return (byte >> shift) & ((1 << depth) - 1);
  };
  const scale = (v: number) => (depth === 16 ? v >>> 8 : depth === 8 ? v : Math.round((v * 255) / ((1 << depth) - 1)));
  const transparent =
    trns && (type === 0 || type === 2)
      ? Array.from({ length: type === 0 ? 1 : 3 }, (_, i) => (trns![i * 2] << 8) | trns![i * 2 + 1])
      : null;
  for (let y = 0; y < height; y++) {
    const line = rows[y];
    for (let x = 0; x < width; x++) {
      const o = (y * width + x) * 4;
      if (type === 3) {
        const idx = sample(line, x);
        data[o] = palette?.[idx * 3] ?? 0;
        data[o + 1] = palette?.[idx * 3 + 1] ?? 0;
        data[o + 2] = palette?.[idx * 3 + 2] ?? 0;
        data[o + 3] = trns && idx < trns.length ? trns[idx] : 255;
      } else if (type === 0 || type === 4) {
        const original = sample(line, x * channels);
        const g = scale(original);
        data[o] = data[o + 1] = data[o + 2] = g;
        data[o + 3] = type === 4 ? scale(sample(line, x * channels + 1)) : transparent?.[0] === original ? 0 : 255;
      } else {
        const r = sample(line, x * channels),
          g = sample(line, x * channels + 1),
          b = sample(line, x * channels + 2);
        data[o] = scale(r);
        data[o + 1] = scale(g);
        data[o + 2] = scale(b);
        data[o + 3] =
          type === 6
            ? scale(sample(line, x * channels + 3))
            : transparent && r === transparent[0] && g === transparent[1] && b === transparent[2]
              ? 0
              : 255;
      }
    }
  }
  return { width, height, data };
}

function chunk(type: string, body: Uint8Array): Buffer {
  const head = Buffer.alloc(8);
  head.writeUInt32BE(body.length, 0);
  head.write(type, 4, "ascii");
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([head.subarray(4), body])));
  return Buffer.concat([head, body, crc]);
}

export function encodePng(img: Image): Buffer {
  const { width, height, data } = img;
  const raw = Buffer.alloc((width * 4 + 1) * height);
  for (let y = 0; y < height; y++) Buffer.from(data.buffer, data.byteOffset + y * width * 4, width * 4).copy(raw, y * (width * 4 + 1) + 1);
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  return Buffer.concat([
    Buffer.from(SIG),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw, { level: 9 })),
    chunk("IEND", Buffer.alloc(0)),
  ]);
}

// ---- portrait processing

/** The largest k such that the image is made of k×k blocks of one colour (pixel art saved upscaled). */
export function blockSize(img: Image): number {
  const { width, height, data } = img;
  const same = (a: number, b: number) =>
    data[a] === data[b] && data[a + 1] === data[b + 1] && data[a + 2] === data[b + 2] && data[a + 3] === data[b + 3];
  const divisors = [];
  for (let k = Math.min(width, height); k >= 2; k--) if (width % k === 0 && height % k === 0) divisors.push(k);
  for (const k of divisors) {
    let ok = true;
    for (let y = 0; y < height && ok; y++)
      for (let x = 0; x < width && ok; x++) {
        const ox = x - (x % k),
          oy = y - (y % k);
        if (!same((y * width + x) * 4, (oy * width + ox) * 4)) ok = false;
      }
    if (ok) return k;
  }
  return 1;
}

export function shrinkBlocks(img: Image, k: number): Image {
  if (k <= 1) return img;
  const width = img.width / k,
    height = img.height / k;
  const data = new Uint8Array(width * height * 4);
  for (let y = 0; y < height; y++)
    for (let x = 0; x < width; x++)
      data.set(img.data.subarray((y * k * img.width + x * k) * 4, (y * k * img.width + x * k) * 4 + 4), (y * width + x) * 4);
  return { width, height, data };
}

/** Distinct colours (alpha included), stopping early past `limit`. */
export function colourCount(img: Image, limit = 4096): number {
  const seen = new Set<number>();
  for (let i = 0; i < img.data.length; i += 4) {
    if (img.data[i + 3] === 0) {
      seen.add(-1);
      continue;
    }
    seen.add(((img.data[i] << 24) | (img.data[i + 1] << 16) | (img.data[i + 2] << 8) | img.data[i + 3]) >>> 0);
    if (seen.size > limit) break;
  }
  return seen.size;
}

/** Nearest-neighbour upscale by a whole factor, centred on a `size`×`size` transparent canvas. */
export function upscaleOnto(img: Image, factor: number, size: number): Image {
  const data = new Uint8Array(size * size * 4);
  const w = img.width * factor,
    h = img.height * factor;
  const ox = Math.floor((size - w) / 2),
    oy = Math.floor((size - h) / 2);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const tx = ox + x,
        ty = oy + y;
      if (tx < 0 || ty < 0 || tx >= size || ty >= size) continue;
      const s = (Math.floor(y / factor) * img.width + Math.floor(x / factor)) * 4;
      data.set(img.data.subarray(s, s + 4), (ty * size + tx) * 4);
    }
  return { width: size, height: size, data };
}

/** Area-average resample to fit `size` (aspect kept, centred), premultiplied so edges don't fringe. */
export function resampleOnto(img: Image, size: number): Image {
  const s = size / Math.max(img.width, img.height);
  const w = Math.round(img.width * s),
    h = Math.round(img.height * s);
  const ox = Math.floor((size - w) / 2),
    oy = Math.floor((size - h) / 2);
  const data = new Uint8Array(size * size * 4);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const x0 = x / s,
        x1 = (x + 1) / s,
        y0 = y / s,
        y1 = (y + 1) / s;
      let r = 0,
        g = 0,
        b = 0,
        a = 0,
        wsum = 0;
      for (let sy = Math.floor(y0); sy < Math.min(img.height, Math.ceil(y1)); sy++)
        for (let sx = Math.floor(x0); sx < Math.min(img.width, Math.ceil(x1)); sx++) {
          const wx = Math.min(sx + 1, x1) - Math.max(sx, x0),
            wy = Math.min(sy + 1, y1) - Math.max(sy, y0);
          const wgt = Math.max(0, wx) * Math.max(0, wy);
          const o = (sy * img.width + sx) * 4,
            al = img.data[o + 3] / 255;
          r += img.data[o] * al * wgt;
          g += img.data[o + 1] * al * wgt;
          b += img.data[o + 2] * al * wgt;
          a += al * wgt;
          wsum += wgt;
        }
      const o = ((oy + y) * size + ox + x) * 4;
      if (a > 0) {
        data[o] = Math.round(r / a);
        data[o + 1] = Math.round(g / a);
        data[o + 2] = Math.round(b / a);
      }
      data[o + 3] = wsum ? Math.round((a / wsum) * 255) : 0;
    }
  return { width: size, height: size, data };
}

export interface Prepared {
  image: Image;
  kind: "pixel" | "illustration";
  native: { width: number; height: number };
  factor: number;
}

/**
 * Turns source art into a `size`×`size` portrait. Pixel art (few colours once
 * any saved upscale is undone) is scaled up by the largest whole factor that
 * fits, with hard edges; anything else is treated as an illustration and
 * area-resampled.
 */
export function preparePortrait(src: Image, size: number): Prepared {
  const k = blockSize(src);
  const native = shrinkBlocks(src, k);
  const pixel = Math.max(native.width, native.height) <= size && colourCount(native, 512) <= 512;
  if (pixel) {
    const factor = Math.max(1, Math.floor(size / Math.max(native.width, native.height)));
    return { image: upscaleOnto(native, factor, size), kind: "pixel", native: { width: native.width, height: native.height }, factor };
  }
  return { image: resampleOnto(src, size), kind: "illustration", native: { width: src.width, height: src.height }, factor: 0 };
}
