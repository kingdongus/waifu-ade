import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, delimiter } from "node:path";
import { spawnSync } from "node:child_process";
import { REPO } from "../src/paths.ts";

for (const agent of ["claude", "codex"]) {
  test(`persona regression rejects failed ${agent} runs instead of comparing empty actions`, () => {
    const bin = mkdtempSync(join(tmpdir(), "persona-failed-"));
    try {
      for (const [output, status] of [
        ["", 1],
        ["", 0],
        [
          JSON.stringify(
            agent === "claude"
              ? { type: "result", is_error: true, result: "No session" }
              : { type: "turn.failed", error: { message: "No session" } },
          ),
          0,
        ],
      ] as const) {
        writeFileSync(join(bin, agent), `#!/bin/sh\nprintf '%s\\n' '${output}'\nexit ${status}\n`, { mode: 0o700 });
        const run = spawnSync(process.execPath, [join(REPO, "scripts/persona-regression.ts"), "--agent", agent, "--tasks", "1"], {
          env: { ...process.env, PATH: bin + delimiter + process.env.PATH },
          encoding: "utf8",
        });
        assert.notEqual(run.status, 0, run.stdout);
        assert.doesNotMatch(run.stdout, /1\/1 tasks with the same actions/);
      }
      const success = JSON.stringify(agent === "claude" ? { type: "result", is_error: false } : { type: "turn.completed" });
      writeFileSync(join(bin, agent), `#!/bin/sh\nprintf '%s\\n' '${success}'\n`, { mode: 0o700 });
      const run = spawnSync(process.execPath, [join(REPO, "scripts/persona-regression.ts"), "--agent", agent, "--tasks", "1"], {
        env: { ...process.env, PATH: bin + delimiter + process.env.PATH },
        encoding: "utf8",
      });
      assert.equal(run.status, 0, run.stderr);
      assert.match(run.stdout, /1\/1 tasks with the same actions/);
    } finally {
      rmSync(bin, { recursive: true, force: true });
    }
  });
}
