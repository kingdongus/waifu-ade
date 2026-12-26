#!/usr/bin/env node
// The CLI's entry: every hook and helper starts here as a fresh process, so
// Node's compile cache is switched on before the CLI proper is loaded.
import { enableCompileCache } from "node:module";
import { join } from "node:path";
import { stateDir } from "./paths.ts";

try {
  enableCompileCache(process.env.NODE_COMPILE_CACHE || join(stateDir(), "compile-cache"));
} catch {
  /* an unwritable cache only costs startup time */
}
const { main } = await import("./cli-main.ts");
const { extendPath } = await import("./herdr.ts");
export { main };

if (import.meta.url === `file://${process.argv[1]}` || process.argv[1]?.endsWith("/src/cli.ts")) {
  extendPath();
  try {
    process.exitCode = main(process.argv.slice(2));
  } catch (e) {
    console.error(`waifu: ${(e as Error).message}`);
    process.exitCode = 1;
  }
}
