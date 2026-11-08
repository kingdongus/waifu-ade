import { claude } from "./claude.ts";
import { codex } from "./codex.ts";
import type { Adapter } from "./types.ts";

export const ADAPTERS: Record<string, Adapter> = { claude, codex };

export function adapter(id: string): Adapter {
  const a = ADAPTERS[id];
  if (!a) throw new Error(`unknown agent ${JSON.stringify(id)}: use ${Object.keys(ADAPTERS).join(" or ")}`);
  return a;
}
