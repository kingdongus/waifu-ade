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
  for (const file of execFileSync("git", ["ls-files", "-z"], { cwd: root, encoding: "utf8" }).split("\0").filter(Boolean)) {
    const target = join(checkout, file);
    mkdirSync(dirname(target), { recursive: true });
    cpSync(join(root, file), target);
  }
  const worker = join(scratch, "verify.mjs");
  writeFileSync(
    worker,
    `
import assert from 'node:assert/strict';
import {existsSync,readFileSync,writeFileSync,realpathSync} from 'node:fs';
import {join} from 'node:path';
import {install,uninstall,modIsCurrent} from ${JSON.stringify(pathToFileURL(join(checkout, "src/commands.ts")).href)};
const app=process.env.HERDR_APP_HOME, waifu=process.env.WAIFU_HOME, home=process.env.HOME;
install();assert.ok(modIsCurrent());
assert.equal(realpathSync(join(home,'.local/bin/waifu')),realpathSync(${JSON.stringify(join(checkout, "bin/waifu"))}));
assert.ok(existsSync(join(waifu,'helpers/companion-worktree-admin')));
assert.ok(!existsSync(join(app,'helpers/companion-worktree-admin')),'helpers live in the Waifu folder, not the Herdr one');
assert.equal(readFileSync(join(waifu,'helpers/companion-runtime'),'utf8').trim(),process.execPath);
if(process.platform==='darwin')assert.ok(existsSync(join(waifu,'helpers/companion-clipboard')));
const instructions=join(waifu,'instructions.md');writeFileSync(instructions,'Keep this instruction.');
install();assert.ok(modIsCurrent());assert.equal(readFileSync(instructions,'utf8'),'Keep this instruction.');
uninstall();assert.ok(!existsSync(join(app,'mods/companion')));assert.ok(!existsSync(join(home,'.local/bin/waifu')));
assert.equal(readFileSync(instructions,'utf8'),'Keep this instruction.');
console.log('Clean snapshot: install, update, helper build, instruction persistence, uninstall passed.');
`,
  );
  const result = spawnSync(process.execPath, [worker], {
    encoding: "utf8",
    timeout: 180000,
    env: {
      ...process.env,
      HOME: userHome,
      HERDR_APP_HOME: join(userHome, ".config/herdr-app"),
      WAIFU_HOME: join(userHome, ".config/waifu"),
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
