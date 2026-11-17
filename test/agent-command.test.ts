import { test } from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, mkdirSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { spawnSync } from "node:child_process";
import { agentCommand } from "../src/agent-command.ts";

test("agent launch pins the calling shell executable and Node despite a stale core PATH", () => {
  const dir = mkdtempSync(join(tmpdir(), "companion-agent-path-")),
    name = "companion-test-agent",
    program = join(dir, name),
    previous = process.env.PATH;
  try {
    process.env.PATH = dir;
    writeFileSync(join(dir, "node"), "#!/bin/sh\nexit 91\n", { mode: 0o755 });
    writeFileSync(program, "#!/usr/bin/env node\nconsole.log(JSON.stringify(process.argv.slice(2)))\n", { mode: 0o755 });
    const argv = agentCommand(name);
    assert.deepEqual(argv, [process.execPath, program]);
    const r = spawnSync(argv[0], [...argv.slice(1), "a b", "$(literal)"], {
      env: { ...process.env, PATH: "/usr/bin:/bin" },
      encoding: "utf8",
    });
    assert.equal(r.status, 0, r.stderr);
    assert.deepEqual(JSON.parse(r.stdout), ["a b", "$(literal)"]);
    writeFileSync(program, "#!/bin/sh\nexit 0\n");
    assert.deepEqual(agentCommand(name), [program], "shell wrappers retain their interpreter");
    writeFileSync(program, Buffer.from([0xcf, 0xfa, 0xed, 0xfe, 1, 2, 3, 4]));
    assert.deepEqual(agentCommand(name), [program], "native Claude binaries launch directly");
    assert.throws(() => agentCommand("companion-does-not-exist"), /not on PATH/);
  } finally {
    process.env.PATH = previous;
  }
});

test("installed waifu works inside an existing agent with a broken Node on PATH", () => {
  const dir = mkdtempSync(join(tmpdir(), "companion-cli-runtime-")),
    app = join(dir, "app"),
    bin = join(dir, "bin");
  mkdirSync(join(app, "helpers"), { recursive: true });
  mkdirSync(bin);
  writeFileSync(join(bin, "node"), "#!/bin/sh\necho broken-node >&2\nexit 91\n", { mode: 0o755 });
  writeFileSync(join(app, "helpers/companion-runtime"), process.execPath + "\n");
  const r = spawnSync(join(import.meta.dirname, "../bin/waifu"), ["roster"], {
    encoding: "utf8",
    env: { ...process.env, WAIFU_HOME: app, PATH: `${bin}:/usr/bin:/bin` },
  });
  assert.equal(r.status, 0, r.stderr);
  assert.match(r.stdout, /Boggi/);
  assert.doesNotMatch(r.stderr, /broken-node/);
});
