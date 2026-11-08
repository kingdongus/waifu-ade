import type { Character } from "../roster/characters.ts";
import type { AgentStatus, Face } from "../store.ts";

export interface LaunchContext {
  initialTask?: string;
  character: Character;
  cwd?: string;
  spawn: string;
  /** Extra arguments the user passed after `--`. */
  extra: string[];
  /** Argv prefix that runs `waifu tap` (node + entry point). */
  tap: string[];
}

export interface Launch {
  argv: string[];
  /** A generated file the launch depends on (removed with the spawn). */
  settingsFile?: string;
}

/** One message the agent wrote, raw markdown. */
export interface Said { id: string; turn?: string; text: string; face: Face }

/** What a hook invocation told us. Every field is optional. */
export interface TapResult {
  status?: AgentStatus;
  activity?: import("../activity.ts").ToolActivity[];
  /** The user sent a prompt. */
  you?: { id: string; text: string };
  /** Messages the agent wrote, in order. */
  says?: Said[];
  /**
   * The turn ended: the turn's last message gets the "done" face. If the turn
   * has no message yet (an agent without per-message hooks), `text` becomes one.
   */
  end?: { text?: string; id?: string };
}

export interface TapInput {
  event: string;
  /** Hook stdin (Claude Code), possibly empty. */
  stdin: string;
  /** Positional arguments after the event (Codex notify passes its JSON last). */
  args: string[];
  /** The terminal the hook runs in (HC_TERMINAL_ID). */
  terminal: string;
}

export interface Adapter {
  id: "claude" | "codex";
  /** The executable started in the terminal. */
  program: string;
  launch(ctx: LaunchContext): Launch;
  tap(input: TapInput): TapResult;
}
