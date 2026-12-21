import type { Character } from "../roster/characters.ts";
import type { AgentStatus, Face, Item } from "../store.ts";

export interface LaunchContext {
  initialTask?: string;
  character: Character;
  cwd?: string;
  /** The project root the folder belongs to (the main checkout for a worktree), when known. */
  project?: string;
  spawn: string;
  /** Extra arguments the user passed after `--`. */
  extra: string[];
  /** Argv prefix that runs `waifu tap` (node + entry point). */
  tap: string[];
}

export interface Launch {
  argv: string[];
  /** An exec wrapper around the resolved harness executable. */
  prefix?: string[];
  /** A generated file the launch depends on (removed with the spawn). */
  settingsFile?: string;
}

/** One message the agent wrote, raw markdown. */
/** `ts`: when the agent wrote it, from its own record (Codex's session file); the item is placed by it. */
export interface Said {
  id: string;
  turn?: string;
  text: string;
  face: Face;
  ts?: number;
}

/** What a hook invocation told us. Every field is optional. */
export interface TapResult {
  /** One-time private instruction returned to the local Antigravity hook. */
  context?: string;
  /** Authoritative turn lifecycle, separate from the UI's inferred status. */
  episode?: import("../episodes.ts").EpisodeSignal;
  sessionId?: string;
  status?: AgentStatus;
  activity?: import("../activity.ts").ToolActivity[];
  /** A prompt started a turn. A `sender` marks one the user did not type (a background task waking the agent). */
  you?: { id: string; text: string; sender?: Item["sender"]; ts?: number };
  /** Messages the user queued during a turn and the agent took up inside it, without a prompt hook. */
  steered?: { id: string; text: string; ts: number; sender?: Item["sender"] }[];
  /** Messages the agent wrote, in order. */
  says?: Said[];
  /**
   * The turn ended: the turn's last message gets the "done" face. If the turn
   * has no message yet (an agent without per-message hooks), `text` becomes one.
   */
  end?: { text?: string; id?: string };
  /** Why the turn ended on an error, in the harness's words (Claude Code's StopFailure: `error` and its text). */
  failure?: Failure;
}

/** A turn's failure as the harness reported it: its kind (`rate_limit`, `server_error`…) and the text it showed. */
export interface Failure {
  kind: string;
  text: string;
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
  id: "claude" | "codex" | "opencode" | "antigravity";
  /** The executable started in the terminal. */
  program: string;
  /** Check prerequisites before creating a worktree or replacing a session. */
  check?(): void;
  /** Runs before the terminal starts; returns warnings for the user. Failures must not block the launch. */
  prepare?(ctx: LaunchContext): string[];
  launch(ctx: LaunchContext): Launch;
  tap(input: TapInput): TapResult;
}
