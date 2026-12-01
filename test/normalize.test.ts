import { test } from "node:test";
import assert from "node:assert/strict";
import { normalize, plainText } from "../src/normalize.ts";

const stage = ["she slides a diff across the table"];

test("keeps prose, strips inline markdown", () => {
  const p = normalize("I fixed **the login bug** in `auth.ts`. See [the PR](https://x).", { stage });
  assert.deepEqual(p, [{ t: "say", s: "I fixed the login bug in auth.ts. See the PR." }]);
});

test("preserves fenced code and its position", () => {
  const p = normalize("Here it is:\n\n```ts\nconst a = 1;\n```\n\n```sh\nnpm test\n```\n\nDone.", { stage });
  assert.deepEqual(
    p.map((x) => x.t),
    ["say", "say", "say", "say"],
  );
  assert.equal(p[1].s, "const a = 1;");
  assert.equal(p[2].s, "npm test");
  assert.ok(plainText(p).includes("const a"));
});

test("an unclosed fence preserves the rest as code", () => {
  const p = normalize("Look:\n```\nrm -rf build\n", { stage });
  assert.deepEqual(
    p.map((x) => x.t),
    ["say", "say"],
  );
});

test("tables become plain rows and lists keep every item", () => {
  const md =
    "Results:\n\n| file | status |\n|---|:---:|\n| `a.ts` | **ok** |\n| b.ts | failed |\n\n- one\n- two\n- three\n- four\n- five\n- six";
  const p = normalize(md, { stage });
  assert.deepEqual(
    p.map((x) => x.t),
    ["say", "say", "say"],
  );
  assert.equal(p[1].s, "file │ status\na.ts │ ok\nb.ts │ failed");
  assert.equal(p[2].s, "• one\n• two\n• three\n• four\n• five\n• six");
});

test("long messages are kept whole; a cap applies only when asked for", () => {
  const long = Array.from({ length: 40 }, (_, i) => `Paragraph ${i} has some words in it.`).join("\n\n");
  const p = normalize(long, { stage });
  assert.equal(p.length, 40);
  assert.ok(!plainText(p).includes("…"));
  assert.ok(plainText(normalize(long, { stage, maxChars: 50 })).endsWith("…"));
});

test("snake_case and file paths survive the italic rule", () => {
  const p = normalize("Renamed user_id to account_id in src/my_module/x.ts.", { stage });
  assert.equal(p[0].s, "Renamed user_id to account_id in src/my_module/x.ts.");
});

test("headings and quotes become plain lines", () => {
  const p = normalize("## Summary\n\n> All green.", { stage });
  assert.deepEqual(p, [
    { t: "say", s: "Summary" },
    { t: "say", s: "All green." },
  ]);
});

test("an explicit cap ends at a word boundary with an ellipsis", () => {
  const p = normalize("word ".repeat(400), { stage, maxChars: 50 });
  const s = plainText(p);
  assert.ok(s.length <= 52 && s.endsWith("…"), s);
});

test("empty messages stay empty and code-only messages retain their contents", () => {
  assert.deepEqual(normalize("   \n\n", { stage }), []);
  assert.deepEqual(
    normalize("```\nx\n```", { stage }).map((x) => x.t),
    ["say"],
  );
});

import { inlineSpans, toBlocks } from "../src/rich.ts";

test("rich: inline code, bold, links and bare URLs become styled spans", () => {
  assert.deepEqual(inlineSpans("Run `npm test`, see **the PR** at [docs](https://x.y) or https://a.b/c."), [
    { s: "Run " },
    { s: "npm test", k: "code" },
    { s: ", see " },
    { s: "the PR", k: "bold" },
    { s: " at " },
    { s: "docs", k: "link" },
    { s: " or " },
    { s: "https://a.b/c", k: "link" },
    { s: "." },
  ]);
  assert.deepEqual(inlineSpans("snake_case and *em* stay plain"), [{ s: "snake_case and em stay plain" }]);
});

test("rich: headings, nested lists, tables with a header row, literal code", () => {
  const md = "# Plan\n\nIntro.\n\n- top\n  - nested item\n  continued\n1. first\n\n| a | b |\n|---|---|\n| 1 | 2 |\n\n```\ncode\n```";
  const b = toBlocks(md, ["she hands over a diff"]);
  assert.deepEqual(
    b.map((x) => x.t),
    ["h", "p", "li", "li", "li", "table", "code"],
  );
  assert.deepEqual(
    b.slice(2, 5).map((x: any) => [x.marker, x.depth]),
    [
      ["•", 0],
      ["•", 1],
      ["1.", 0],
    ],
  );
  assert.equal((b[3] as any).spans[0].s, "nested item continued");
  assert.equal((b[5] as any).header, true);
  assert.equal((b[5] as any).rows.length, 2);
  assert.equal((b[6] as any).text, "code");
});

test("rich: effect tags become effect spans with the spaces around them kept; plain text loses the tags", () => {
  assert.deepEqual(inlineSpans("Okay! <rainbow>All green!</rainbow> Next."), [
    { s: "Okay! " },
    { s: "All green!", k: "fx", fx: "rainbow" },
    { s: " Next." },
  ]);
  assert.equal(plainText(normalize("Hmph. <shake>Fine.</shake>", { stage })), "Hmph. Fine.");
  assert.deepEqual(inlineSpans("<blink>no</blink> <b>x</b>"), [{ s: "no x" }], "unknown tags are just stripped");
});

test("Claude paste envelopes unwrap without flattening text or stripping unrelated tags", async () => {
  const { cleanUserText } = await import("../src/rich.ts");
  const body = "let's brainstorm.\n\n- fun\n  - detail\n- usability\n\n\nDone.";
  assert.equal(cleanUserText(`\n\n<pasted_content id="3530">\n${body}\n</pasted_content id="3530">\n`), body);
  assert.equal(cleanUserText(`<pasted_content id="c9a0">\n${body}\n</pasted_content id="c9a0">`), body);
  assert.equal(cleanUserText('Before\n<pasted_content id="1">\na\nb\n</pasted_content>\nAfter'), "Before\na\nb\nAfter");
  for (const literal of [
    "<other>keep me</other>",
    '<pasted_content id="1">\nx\n</pasted_content id="2">',
    'Literal <pasted_content id="1"> example',
  ])
    assert.equal(cleanUserText(literal), literal);
});

test("image attachment transport preserves multiline text and leaves unrelated markdown literal", async () => {
  const { imagePrompt, splitImagePrompt } = await import("../src/rich.ts");
  const a = {
    path: "/Users/Test User/.config/herdr-app/attachments/companion/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.png",
    preview: "attachments/companion/aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee.png",
  };
  assert.deepEqual(splitImagePrompt(imagePrompt("one\n\ntwo", [a])), { text: "one\n\ntwo", attachments: [a] });
  assert.equal(splitImagePrompt("![Attached image](</tmp/test.png>)").attachments, undefined);
  const bad = imagePrompt("literal", [{ ...a, path: "/tmp/test.png" }]);
  assert.deepEqual(splitImagePrompt(bad), { text: bad });
  const { MAX_IMAGES } = await import("../src/rich.ts");
  const many = (n: number) => Array.from({ length: n }, () => a);
  assert.equal(splitImagePrompt(imagePrompt("x", many(MAX_IMAGES))).attachments?.length, 12, "twelve images become cards");
  assert.equal(splitImagePrompt(imagePrompt("x", many(MAX_IMAGES + 1))).attachments, undefined, "more than the app sends stay text");
  assert.deepEqual(splitImagePrompt(imagePrompt("x", [a]) + "\n"), { text: "x", attachments: [a] }, "a line break after the links");
});
