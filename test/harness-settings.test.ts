import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { harnessArgs, harnessPreferences } from "../src/harness-settings.ts";
import { randomAdapter } from "../src/adapters/index.ts";

test("random UI selection only draws enabled installed harnesses and reports an empty pool", () => {
  const home = mkdtempSync(join(tmpdir(), "waifu-harnesses-")),
    old = process.env.WAIFU_HOME;
  process.env.WAIFU_HOME = home;
  try {
    assert.deepEqual(harnessPreferences(), {});
    const write = (harnesses: unknown) => writeFileSync(join(home, "app-settings.json"), JSON.stringify({ harnesses }));
    write({ claude: { enabled: false }, opencode: { enabled: false }, antigravity: { enabled: false } });
    assert.equal(
      randomAdapter(
        (n) => {
          assert.equal(n, 1);
          return 0;
        },
        () => true,
      ).id,
      "codex",
    );
    assert.throws(
      () =>
        randomAdapter(
          () => 0,
          (p) => p === "claude",
        ),
      /No enabled harness/,
    );
    write({ claude: { enabled: false }, codex: { enabled: false }, opencode: { enabled: false }, antigravity: { enabled: false } });
    assert.throws(
      () =>
        randomAdapter(
          () => 0,
          () => true,
        ),
      /No enabled harness/,
    );
    writeFileSync(join(home, "app-settings.json"), "{broken");
    assert.throws(() => harnessPreferences(), /Cannot read/);
  } finally {
    if (old === undefined) delete process.env.WAIFU_HOME;
    else process.env.WAIFU_HOME = old;
    rmSync(home, { recursive: true, force: true });
  }
});

test("model-specific effort maps to harness arguments without replacing explicit arguments", () => {
  const prefs = {
    codex: { model: "model-a", efforts: { "model-a": "high", "model-b": "low" } },
    claude: { model: "sonnet", efforts: { sonnet: "medium" } },
    opencode: { model: "provider/model", efforts: { "provider/model": "deep" } },
  };
  assert.deepEqual(harnessArgs("codex", [], prefs), ["--model", "model-a", "-c", 'model_reasoning_effort="high"']);
  assert.deepEqual(harnessArgs("codex", [], { codex: { ...prefs.codex, model: "model-b" } }), [
    "--model",
    "model-b",
    "-c",
    'model_reasoning_effort="low"',
  ]);
  assert.deepEqual(harnessArgs("claude", [], prefs), ["--model", "sonnet", "--effort", "medium"]);
  assert.deepEqual(harnessArgs("opencode", [], prefs), ["--model", "provider/model#deep"]);
  assert.deepEqual(harnessArgs("codex", ["--model=custom"], prefs), ["--model=custom"]);
  assert.deepEqual(harnessArgs("claude", ["--effort", "low"], prefs), ["--model", "sonnet", "--effort", "low"]);
  assert.deepEqual(harnessArgs("codex", [], {}), []);
});

test("character launch overrides pin enabled harness/model/effort; disabled pins retain normal selection", async () => {
  const { characterLaunch } = await import("../src/harness-settings.ts");
  const settings = {
    harnesses: { codex: { model: "global-model", efforts: { "global-model": "low" } }, claude: { model: "sonnet" } },
    character_harnesses: { stonksworth: { harness: "codex", model: "astra-6", efforts: { "astra-6": "medium" } } },
  };
  let draws = 0;
  const fallback = () => {
    draws++;
    return "claude";
  };
  assert.deepEqual(
    characterLaunch("stonksworth", fallback, [], settings, () => true),
    { agent: "codex", extra: ["--model", "astra-6", "-c", 'model_reasoning_effort="medium"'] },
  );
  assert.equal(draws, 0);
  assert.deepEqual(
    characterLaunch("other", fallback, [], settings, () => true),
    { agent: "claude", extra: ["--model", "sonnet"] },
  );
  const disabled = { ...settings, harnesses: { ...settings.harnesses, codex: { ...settings.harnesses.codex, enabled: false } } };
  assert.deepEqual(
    characterLaunch("stonksworth", fallback, [], disabled, () => true),
    { agent: "claude", extra: ["--model", "sonnet"] },
  );
  assert.deepEqual(
    characterLaunch("stonksworth", fallback, [], settings, () => false),
    { agent: "claude", extra: ["--model", "sonnet"] },
  );
  assert.equal(settings.character_harnesses.stonksworth.model, "astra-6");
  assert.deepEqual(characterLaunch("stonksworth", fallback, ["--model", "explicit"], settings, () => true).extra, ["--model", "explicit"]);
  assert.deepEqual(
    characterLaunch("stonksworth", fallback, [], { ...settings, character_harnesses: { stonksworth: { harness: "codex" } } }, () => true)
      .extra,
    [],
  );
});
