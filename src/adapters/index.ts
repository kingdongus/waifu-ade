import { harnessAvailable, harnessPreferences } from "../harness-settings.ts";
import type { Adapter } from "./types.ts";
import { randomInt } from "node:crypto";

import { ADAPTERS } from "./registry.ts";
export { ADAPTERS };

export function adapter(id: string): Adapter {
  const a = Object.hasOwn(ADAPTERS, id) && ADAPTERS[id];
  if (!a) throw new Error(`unknown agent ${JSON.stringify(id)}: use ${Object.keys(ADAPTERS).join(" or ")}`);
  return a;
}

/** A fresh, equal-probability draw from the supported harnesses installed here. */
export function randomAdapter(
  random: (n: number) => number = randomInt,
  available: (program: string) => boolean = harnessAvailable,
): Adapter {
  const preferences = harnessPreferences();
  const choices = Object.values(ADAPTERS).filter((a) => preferences[a.id]?.enabled !== false && available(a.program));
  if (!choices.length)
    throw new Error(
      "No enabled harness is installed. Enable an installed harness in Workshop → Waifus, or install Claude Code, Codex, OpenCode, or Antigravity CLI.",
    );
  return choices[random(choices.length)];
}
