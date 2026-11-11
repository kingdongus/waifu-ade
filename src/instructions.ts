import { PEER_INSTRUCTIONS } from "./peers.ts";
import { QUEST_INSTRUCTIONS } from "./quest-instructions.ts";
import { NOTIFY_INSTRUCTIONS } from "./inbox.ts";
import { readFileSync } from "node:fs";
import { paths } from "./paths.ts";
import { personaPrompt } from "./roster/persona.ts";
import type { Character } from "./roster/characters.ts";

/** Read on each launch, never cached: saved edits apply to the next companion. */
export function companionPrompt(character: Character): string {
  const base = personaPrompt(character) + QUEST_INSTRUCTIONS + PEER_INSTRUCTIONS + NOTIFY_INSTRUCTIONS;
  let instructions: string;
  try { instructions = readFileSync(paths.instructions(), "utf8"); }
  catch (error: any) { if (error.code === "ENOENT") return base; throw error; }
  if (instructions.length > 32000) throw new Error("Shared instructions exceed 32,000 characters. Shorten them before spawning a companion.");
  return instructions.trim()
    ? `${base}\n\nShared instructions for all companions (work rules, independent of character voice):\n${instructions}`
    : base;
}
