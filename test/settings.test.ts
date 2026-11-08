import { test } from "node:test";
import assert from "node:assert/strict";
import { migrateSettings } from "../src/commands.ts";

test("settings migration preserves non-object JSON without throwing or rewriting it", () => {
  for (const value of [null, false, true, 42, "custom", ["font", "text_size"]]) {
    assert.equal(migrateSettings(JSON.stringify(value)), null);
  }
});
