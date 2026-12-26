import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { extendPath } from "../src/herdr.ts";
import { restoreEnv } from "./env.ts";

test("with the bare PATH of an app started from Finder, what the CLI starts still finds the user's tools", () => {
  const saved = { ...process.env };
  const home = mkdtempSync(join(tmpdir(), "waifu-path-test-"));
  try {
    mkdirSync(join(home, ".local/bin"), { recursive: true });
    writeFileSync(join(home, ".local/bin/waifu-path-probe"), "#!/bin/sh\necho probe-found\n", { mode: 0o700 });
    process.env.HOME = home;
    process.env.PATH = "/usr/bin:/bin:/usr/sbin:/sbin";
    assert.equal(spawnSync("waifu-path-probe", { encoding: "utf8" }).error?.message.includes("ENOENT"), true);
    extendPath();
    assert.equal(spawnSync("waifu-path-probe", { encoding: "utf8" }).stdout.trim(), "probe-found");
    assert.ok(process.env.PATH.startsWith("/usr/bin:/bin:/usr/sbin:/sbin:"), "the existing PATH keeps its precedence");
    extendPath();
    assert.equal(process.env.PATH.split(":").filter((d) => d === join(home, ".local/bin")).length, 1);
  } finally {
    restoreEnv(saved);
    rmSync(home, { recursive: true, force: true });
  }
});
