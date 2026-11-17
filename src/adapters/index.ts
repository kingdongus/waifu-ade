import { harnessPreferences } from "../harness-settings.ts";
import { claude } from "./claude.ts";
import { codex } from "./codex.ts";
import { opencode } from "./opencode.ts";
import type { Adapter } from "./types.ts";
import { randomInt } from "node:crypto";
import { findBin } from "../herdr.ts";

export const ADAPTERS: Record<string, Adapter> = { claude, codex, opencode };

export function adapter(id: string): Adapter {
  const a = ADAPTERS[id];
  if (!a) throw new Error(`unknown agent ${JSON.stringify(id)}: use ${Object.keys(ADAPTERS).join(" or ")}`);
  return a;
}

/** A fresh, equal-probability draw from the supported harnesses installed here. */
export function randomAdapter(
  random: (n: number) => number = randomInt,
  available: (program: string) => boolean = (program) => findBin(program) !== null,
): Adapter {
  const preferences = harnessPreferences();
  const choices = Object.values(ADAPTERS).filter((a) => preferences[a.id]?.enabled !== false && available(a.program));
  if (!choices.length)
    throw new Error(
      "No enabled harness is installed. Enable an installed harness in Settings → Companions, or install Claude Code, Codex, or OpenCode.",
    );
  return choices[random(choices.length)];
}
