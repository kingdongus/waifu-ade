// Everything the Hub polls, in one process: the quest board, the workspace
// rows and the companions' children and vitals, all from one terminal listing.
import { Herdr, type HcTerminal } from "./herdr.ts";
import { workspaceRows } from "./commands.ts";
import { boardSnapshot } from "./quest-runner.ts";
import { subagentSnapshot } from "./subagents.ts";

export function observe(h = new Herdr()) {
  const errors: Record<string, string> = {};
  const part = <T>(name: string, fn: () => T): T | null => { try { return fn(); } catch (e: any) { errors[name] = String(e?.message ?? e); return null; } };
  // One listing for all three; when it fails, the parts hear that rather than listing again or seeing an empty world.
  const terminals = part("terminals", () => h.terminals()) as HcTerminal[] | null;
  return {
    quests: part("quests", () => boardSnapshot(h, terminals)),
    workspaces: part("workspaces", () => { if (!terminals) throw new Error(errors.terminals ?? "Terminal listing unavailable."); return workspaceRows(h, terminals); }),
    children: part("children", () => subagentSnapshot()),
    errors,
  };
}
