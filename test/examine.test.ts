import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileRef, fileReferences } from "../src/file-refs.ts";
import { examineTarget, examineCommand } from "../src/examine.ts";
import { writeSpawn } from "../src/store.ts";

test("file references retain markdown destinations, spaces and line numbers without collecting web links or fenced code", () => {
  const refs = fileReferences(
    "See [source](src/main.ts:12) and `src/main.ts:12`, `My File.md:4:2`, README.md.\n[web](https://example.com/file.ts)\n```sh\ncat secret.txt\n```\nAlso src/other.ts#L9.",
  );
  assert.deepEqual(
    refs.map((r) => r.label),
    ["src/main.ts:12", "My File.md:4:2", "README.md", "src/other.ts:9"],
  );
  assert.deepEqual(fileReferences("`agent.next` and HP/MP are UI terms, not files."), []);
  assert.equal(fileRef("https://example.com/a.ts"), null);
  assert.equal(fileRef("file://remote/etc/a.txt"), null);
  assert.equal(fileRef("javascript:alert(1)"), null);
  assert.equal(fileRef("src/a.ts\u0000"), null);
  assert.deepEqual(fileRef("file:///tmp/My%20File.ts#L3"), { path: "/tmp/My File.ts", line: 3, label: "/tmp/My File.ts:3" });
});

test("Examine resolves relative paths in the correct worktree and rejects stale sessions or missing files", () => {
  const dir = mkdtempSync(join(tmpdir(), "examine-"));
  process.env.COMPANION_STATE_DIR = join(dir, "state");
  const cwd = join(dir, "worktree");
  mkdirSync(cwd);
  writeFileSync(join(cwd, "a.ts"), "hello");
  writeSpawn({ terminal: "t7", spawn: "s", character: "soleil", agent: "codex", cwd, ts: 1 });
  const [app] = fileReferences("[updated Example Studio app](dist/Example%20Studio.app)");
  assert.equal(app.label, "dist/Example Studio.app");
  mkdirSync(join(cwd, app.path), { recursive: true });
  const bundle = examineTarget("t7", "s", app.label);
  assert.deepEqual(examineCommand(bundle, "open").args, ["-R", join(cwd, app.path)]);
  assert.deepEqual(fileReferences("[web](https://example.com/a.app) [bad](dist/a%00.app) [remote](//host/path.app)"), []);
  const target = examineTarget("t7", "s", "a.ts:3");
  assert.equal(target.path, join(cwd, "a.ts"));
  assert.equal(target.line, 3);
  assert.throws(() => examineTarget("t7", "old", "a.ts"), /changed/);
  assert.throws(() => examineTarget("remote/t7", "s", "a.ts"), /Remote/);
  assert.throws(() => examineTarget("t7", "s", "missing.ts"), /not found/);
  assert.deepEqual(examineCommand(target, "reveal", () => false).args, ["-R", target.path]);
  assert.deepEqual(examineCommand(target, "open", () => false).args, ["-t", target.path]);
  assert.deepEqual(
    examineCommand(target, "open", (p) => p === "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code").args,
    ["--goto", target.path + ":3:1"],
  );
  assert.throws(() => examineCommand(target, "run"), /open or reveal/);
  // Shell metacharacters remain a single file argument, never an executable command.
  const strange = { ...target, path: "/tmp/$(touch nope).txt" };
  assert.deepEqual(examineCommand(strange, "open", () => false).args, ["-t", strange.path]);
});
