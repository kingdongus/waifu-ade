// Exercise install/update/uninstall from a tracked-file snapshot and isolated home.
// No agents are launched and no real user configuration is touched.
import { mkdtempSync, mkdirSync, cpSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve, dirname } from "node:path";
import { pathToFileURL } from "node:url";
import { execFileSync, spawnSync } from "node:child_process";
const root = resolve(import.meta.dirname, ".."),
  scratch = mkdtempSync(join(tmpdir(), "companion-install-check-"));
try {
  const checkout = join(scratch, "checkout"),
    userHome = join(scratch, "home");
  mkdirSync(userHome, { recursive: true });
  // What the CLI loads: its sources, its launcher, the Swift helper's source, and the builders `waifu art` imports.
  const files = execFileSync("git", ["ls-files", "-z", "--", "src", "bin", "native", "package.json", "scripts/*.ts", "art/*.ts"], {
    cwd: root,
    encoding: "utf8",
  });
  for (const file of files.split("\0").filter(Boolean)) {
    const target = join(checkout, file);
    mkdirSync(dirname(target), { recursive: true });
    cpSync(join(root, file), target);
  }
  const worker = join(scratch, "verify.mjs");
  const commands = JSON.stringify(pathToFileURL(join(checkout, "src/commands.ts")).href);
  const launcher = JSON.stringify(join(checkout, "bin/waifu"));
  writeFileSync(
    worker,
    [
      "import assert from 'node:assert/strict';",
      "import {existsSync,readFileSync,writeFileSync,realpathSync,statSync} from 'node:fs';",
      "import {join} from 'node:path';",
      `import {install,uninstall} from ${commands};`,
      "const home=process.env.HOME, waifu=join(home,'.config/waifu');",
      "install();",
      "import {execFileSync} from 'node:child_process';",
      "assert.match(execFileSync(join(home,'.local/bin/waifu'),['help'],{encoding:'utf8'}),/waifu spawn/,'the installed launcher starts');",
      "assert.equal(statSync(waifu).mode&0o777,0o700,'the folder with instructions, Key Items and memories is private');",
      "import {chmodSync} from 'node:fs';chmodSync(waifu,0o755);",
      `assert.equal(realpathSync(join(home,'.local/bin/waifu')),realpathSync(${launcher}));`,
      "for(const helper of ['spawn','add','project-add','dismiss','quest','worktree-admin','observe','examine','waifudex-dispatch'])",
      "  assert.equal(statSync(join(waifu,'helpers/companion-'+helper)).mode&0o777,0o700,helper+' is a private executable');",
      "assert.equal(readFileSync(join(waifu,'helpers/companion-runtime'),'utf8').trim(),process.execPath);",
      "if(process.platform==='darwin')assert.ok(existsSync(join(waifu,'helpers/companion-clipboard')));",
      "assert.ok(!existsSync(join(home,'.config/herdr-app')),'nothing is written to the Herdr app folder');",
      "const instructions=join(waifu,'instructions.md');writeFileSync(instructions,'Keep this instruction.');",
      "install();assert.equal(readFileSync(instructions,'utf8'),'Keep this instruction.');",
      "assert.equal(statSync(waifu).mode&0o777,0o700,'and is made private again where it was not');",
      "uninstall();assert.ok(!existsSync(join(home,'.local/bin/waifu')));",
      "assert.equal(readFileSync(instructions,'utf8'),'Keep this instruction.');",
      "console.log('Clean snapshot: install, update, helper build, instruction persistence, uninstall passed.');",
      "",
    ].join("\n"),
  );
  const result = spawnSync(process.execPath, ["--disable-warning=ExperimentalWarning", worker], {
    encoding: "utf8",
    timeout: 180000,
    env: {
      ...process.env,
      HOME: userHome,
      // Not set: the default folder under the isolated home must come out private.
      WAIFU_HOME: "",
      COMPANION_STATE_DIR: join(userHome, ".local/state/waifu"),
      XDG_STATE_HOME: join(userHome, ".local/state"),
      CLANG_MODULE_CACHE_PATH: join(scratch, "clang-cache"),
      SWIFT_MODULECACHE_PATH: join(scratch, "swift-cache"),
    },
  });
  process.stdout.write(result.stdout || "");
  process.stderr.write(result.stderr || "");
  if (result.status !== 0) throw Error(`Clean installation failed: ${result.error || result.status}`);
} finally {
  rmSync(scratch, { recursive: true, force: true });
}
