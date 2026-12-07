import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { spawnSync } from "node:child_process";

const cli = resolve(import.meta.dirname, "../src/cli.ts");

function run(args: string[], terminal: string | undefined) {
  const home = mkdtempSync(join(tmpdir(), "waifu-user-only-"));
  const env: Record<string, string | undefined> = {
    ...process.env,
    WAIFU_HOME: join(home, "waifu"),
    COMPANION_STATE_DIR: join(home, "state"),
    HC_TERMINAL_ID: terminal,
    // No herdr-core here: whatever gets past the check fails to reach it, not on the check.
    HC_SOCKET: join(home, "no.sock"),
    PATH: "/usr/bin:/bin",
  };
  if (terminal === undefined) delete env.HC_TERMINAL_ID;
  // From a folder of its own, so nothing that gets past the check can touch this repository.
  return spawnSync(process.execPath, ["--disable-warning=ExperimentalWarning", cli, ...args], { env, cwd: home, encoding: "utf8" });
}

test("from a waifu's terminal, the user's own controls are refused before anything happens", () => {
  for (const args of [
    ["spawn", "claude", "--", "--dangerously-skip-permissions"],
    ["rest", "apply", "t1", "s1", "--agent", "claude", "--mode", "resume", "--token", "x"],
    ["worktree-admin", "delete", "a", "b", "c", "d"],
    ["worktree-admin", "perform", "job"],
    ["clearings", "remove", "/p", "/p-c/w", "abc"],
  ]) {
    const r = run(args, "t5");
    assert.equal(r.status, 1, args.join(" "));
    assert.match(r.stderr, /is for you, not for a waifu/, args.join(" "));
  }
});

test("the same commands from the app or a terminal of the user's own get past that check", () => {
  for (const args of [
    ["rest", "apply", "t1", "s1", "--agent", "claude", "--mode", "resume", "--token", "x"],
    ["worktree-admin", "perform", "job"],
  ]) {
    const r = run(args, undefined);
    assert.doesNotMatch(r.stderr, /is for you, not for a waifu/, args.join(" "));
  }
  // A plain spawn from a waifu's terminal (no launch options) is still allowed: it fails later, on herdr-core.
  assert.doesNotMatch(run(["spawn", "claude"], "t5").stderr, /is for you/);
});
