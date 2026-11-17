import { test } from "node:test";
import assert from "node:assert/strict";
import { inlineSpans, spanText } from "../src/rich.ts";

test("inline code preserves HTML, effect tags, whitespace and Markdown literally", () => {
  for (const code of ["List<T>", "<wave>literal</wave>", "<div>hello</div>", "a  b", "**bold**", "[text](url)"]) {
    assert.deepEqual(inlineSpans(`Use \`${code}\` now.`), [{ s: "Use " }, { s: code, k: "code" }, { s: " now." }]);
  }
  assert.deepEqual(inlineSpans("``a ` b``"), [{ s: "a ` b", k: "code" }]);
  assert.deepEqual(inlineSpans("**use `List<T>` now**"), [
    { s: "use ", k: "bold" },
    { s: "List<T>", k: "code" },
    { s: " now", k: "bold" },
  ]);
  assert.deepEqual(inlineSpans("<wave>use `List<T>`</wave>"), [
    { s: "use ", k: "fx", fx: "wave" },
    { s: "List<T>", k: "code" },
  ]);
  assert.equal(spanText(inlineSpans("literal \uE0000\uE001 and `List<T>`")), "literal \uE0000\uE001 and List<T>");
});
