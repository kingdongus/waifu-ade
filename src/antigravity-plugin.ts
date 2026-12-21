// Antigravity loads hooks from installed plugins. Only the user's explicit
// setup command installs one. A plain agy session never starts Node.
import { spawnSync } from "node:child_process";
import { mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { shellQuote } from "./adapters/claude.ts";
import { findBin } from "./herdr.ts";
import { REPO } from "./paths.ts";

const name = "waifu-ade";
const setup = "Run waifu antigravity setup to install the Antigravity plugin.";
export function setupAntigravity() {
  const agy = findBin("agy");
  if (!agy) throw Error("Install Google Antigravity CLI (agy) first.");
  const dir = mkdtempSync(join(tmpdir(), "waifu-agy-"));
  try {
    const command = `if [ -n "$WAIFU_AGY_SPAWN" ] && [ -n "$HC_TERMINAL_ID" ]; then exec ${shellQuote(join(REPO, "bin/waifu"))} tap antigravity sync --spawn "$WAIFU_AGY_SPAWN"; fi`;
    const hooks = [{ type: "command", command }];
    writeFileSync(
      join(dir, "plugin.json"),
      JSON.stringify({ name, version: "1.0.0", description: "Connect Waifu ADE sessions to their local Hub." }),
    );
    writeFileSync(join(dir, "hooks.json"), JSON.stringify({ [name]: { PreInvocation: hooks, PostInvocation: hooks, Stop: hooks } }));
    const result = spawnSync(agy, ["plugin", "install", dir], { encoding: "utf8", timeout: 15000 });
    if (result.status !== 0) throw Error(result.stderr || result.stdout || "Antigravity plugin installation failed.");
    return result.stdout.trim();
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

export function antigravityIssue(bin = findBin("agy")): string | undefined {
  if (!bin) return "Install Google Antigravity CLI (agy).";
  const run = (args: string[]) => spawnSync(bin, args, { encoding: "utf8", timeout: 3000 });
  const plugins = run(["plugin", "list", "--json"]);
  if (plugins.status !== 0) return "Cannot list Antigravity plugins. Update agy and try again.";
  try {
    const plugin = JSON.parse(plugins.stdout).find((p: any) => p.name === name);
    if (!plugin?.hooks?.includes(name)) return setup;
    if (!plugin.enabled) return "Run agy plugin enable waifu-ade to reconnect Antigravity.";
  } catch {
    return setup;
  }
  if (run(["login", "--status"]).status !== 0) return "Check your Antigravity sign-in with agy login.";
}
