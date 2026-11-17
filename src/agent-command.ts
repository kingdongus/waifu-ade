import { closeSync, openSync, readSync } from "node:fs";
import { resolve } from "node:path";
import { findBin } from "./herdr.ts";

/** Herdr's long-running core can have an older PATH than the launching shell.
 * Pin the chosen executable; npm CLIs also use the Node running this CLI. */
export function agentCommand(program: string): string[] {
  const found = findBin(program);
  if (!found) throw new Error(`${program} is not on PATH`);
  const binary = resolve(found),
    fd = openSync(binary, "r"),
    head = Buffer.alloc(256);
  let length = 0;
  try {
    length = readSync(fd, head, 0, head.length, 0);
  } finally {
    closeSync(fd);
  }
  const shebang = head.subarray(0, length).toString("utf8").split("\n", 1)[0].trim();
  // Only replace a plain Node interpreter. Shell wrappers, native executables,
  // and custom shebang options keep their own launcher semantics.
  if (/^#!\s*(?:\/usr\/bin\/env\s+(?:-S\s+)?node|\/[^\s]+\/node)\s*$/.test(shebang)) return [process.execPath, binary];
  return [binary];
}
