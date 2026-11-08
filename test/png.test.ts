import { test } from "node:test";
import assert from "node:assert/strict";
import { decodePng } from "../src/png.ts";

// Valid two-pixel PNGs with a tRNS colour key matching only the first pixel.
// In the 16-bit fixtures the two values differ only in their low byte.
const transparentPngs = {
  rgb8: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAABnRSTlMAFAAeACjYyxBTAAAAD0lEQVR4nGMQkdMQkdMEAAJWALaF+wFyAAAAAElFTkSuQmCC",
  rgb16: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABEAIAAAAr0DSeAAAABnRSTlMSNFZ4mryJ5E7mAAAAE0lEQVR4nGMQMgmrmLVHyBREAgAazgTWDkmTfwAAAABJRU5ErkJggg==",
  gray8: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAAAAADRSSBWAAAAAnRSTlMAFGxJGUUAAAALSURBVHicYxARBQAAQAAq0E8rBgAAAABJRU5ErkJggg==",
  gray16: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABEAAAAACB2fwVAAAAAnRSTlMSNC/TSV4AAAANSURBVHicYxAyETIFAAFCAI47CDOaAAAAAElFTkSuQmCC",
  gray1: "iVBORw0KGgoAAAANSUhEUgAAAAIAAAABAQAAAADcWUInAAAAAnRSTlMAAHaTzTgAAAAKSURBVHicY3AAAABCAEEpN/TvAAAAAElFTkSuQmCC",
};
for (const [name, encoded] of Object.entries(transparentPngs)) {
  test(`PNG ${name} preserves colour-key transparency at original sample precision`, () => {
    const image = decodePng(Buffer.from(encoded, "base64"));
    assert.deepEqual([image.data[3], image.data[7]], [0, 255]);
  });
}
