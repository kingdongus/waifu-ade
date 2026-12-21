import { antigravity } from "./antigravity.ts";
import { claude } from "./claude.ts";
import { codex } from "./codex.ts";
import { opencode } from "./opencode.ts";
import type { Adapter } from "./types.ts";

export const ADAPTERS: Record<string, Adapter> = { claude, codex, opencode, antigravity };
