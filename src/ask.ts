// Permission prompts in the chat. Claude Code's PermissionRequest hook runs
// `waifu tap claude ask`, which writes the request where the companion box
// reads it, waits for the box to write an answer, and prints Claude's decision:
//   {"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"|"deny",…}}}
// No answer (no box open, the user picked "answer in terminal", or the wait
// ran out) → nothing printed: Claude shows its usual prompt in the terminal.

import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { randomBytes } from "node:crypto";
import { paths } from "./paths.ts";
import { writeStatus } from "./store.ts";

export const ASK_TIMEOUT_S = 300;
/** The box writes its heartbeat every 2 s; older than this, nobody is looking. */
export const ALIVE_MS = 6000;

export type Answer = "allow" | "always" | "deny" | "terminal" | { answers: Record<string, string> };
export interface Question {
  question: string;
  header?: string;
  options: { label: string; description?: string }[];
  multiSelect?: boolean;
}

export function questionsFrom(input: any): Question[] | undefined {
  const qs = input?.questions;
  if (!Array.isArray(qs) || !qs.length || qs.length > 4) return;
  if (
    !qs.every(
      (q) =>
        typeof q?.question === "string" &&
        q.question.trim() &&
        Array.isArray(q.options) &&
        q.options.length >= 2 &&
        q.options.length <= 9 &&
        q.options.every(
          (o: any) => typeof o?.label === "string" && o.label.trim() && (o.description === undefined || typeof o.description === "string"),
        ),
    )
  )
    return;
  if (new Set(qs.map((q) => q.question)).size !== qs.length) return;
  return qs;
}

export interface AskRecord {
  id: string;
  ts: number;
  spawn: string;
  tool: string;
  /** What the tool would do, in a line or a few: the command, the file, the URL. */
  summary: string;
  /** The longer view (e.g. an edit's new text), shown under the summary. */
  detail?: string;
  /** Claude offered rules to stop asking (e.g. "Bash(npm test:*)"): "Always allow" applies them. */
  canAlways: boolean;
  questions?: Question[];
  /** A Codex question read from its session file (see codex-questions.ts). */
  codex?: { callId: string };
}

const clip = (s: string, n: number) => (s.length > n ? s.slice(0, n - 1) + "…" : s);

/** One readable line (and maybe a detail) for a tool call. */
export function describe(tool: string, input: any): { summary: string; detail?: string } {
  const i = input && typeof input === "object" ? input : {};
  if (tool === "Bash") return { summary: clip(String(i.command ?? ""), 600), detail: i.description ? String(i.description) : undefined };
  if (tool === "Edit" || tool === "MultiEdit")
    return { summary: String(i.file_path ?? ""), detail: i.new_string ? clip(String(i.new_string), 800) : undefined };
  if (tool === "Write") return { summary: String(i.file_path ?? ""), detail: i.content ? clip(String(i.content), 800) : undefined };
  if (tool === "Read" || tool === "NotebookEdit") return { summary: String(i.file_path ?? i.notebook_path ?? "") };
  if (tool === "WebFetch") return { summary: String(i.url ?? ""), detail: i.prompt ? clip(String(i.prompt), 300) : undefined };
  if (tool === "WebSearch") return { summary: String(i.query ?? "") };
  return { summary: clip(JSON.stringify(i), 600) };
}

export function writeJson(path: string, value: unknown) {
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
  const tmp = `${path}.${process.pid}.tmp`;
  writeFileSync(tmp, JSON.stringify(value), { mode: 0o600 });
  renameSync(tmp, path);
}

export function boxIsOpen(terminal: string, now = Date.now()): boolean {
  try {
    return now - Number(readFileSync(paths.alive(terminal), "utf8").trim()) < ALIVE_MS;
  } catch {
    return false;
  }
}

export const sleep = (ms: number) => Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, ms);

/** Claude's hook output for an answer, or "" to fall back to the terminal prompt. */
export function decisionJson(answer: Answer, suggestions: unknown, input?: any): string {
  if (typeof answer === "object") {
    const qs = questionsFrom(input);
    if (!qs || !qs.every((q) => typeof answer.answers?.[q.question] === "string" && answer.answers[q.question].trim())) return "";
    const answers = Object.fromEntries(qs.map((q) => [q.question, answer.answers[q.question]]));
    return JSON.stringify({
      hookSpecificOutput: { hookEventName: "PermissionRequest", decision: { behavior: "allow", updatedInput: { ...input, answers } } },
    });
  }
  if (answer === "terminal") return "";
  const decision =
    answer === "deny"
      ? { behavior: "deny", message: "The user declined this in the companion chat." }
      : answer === "always" && Array.isArray(suggestions) && suggestions.length
        ? { behavior: "allow", updatedPermissions: suggestions }
        : { behavior: "allow" };
  return JSON.stringify({ hookSpecificOutput: { hookEventName: "PermissionRequest", decision } });
}

/**
 * Asks in the chat and waits. Returns the hook's stdout ("" = no decision).
 * `timeoutMs` and `poll` are injectable for tests.
 */
export function askInChat(
  input: any,
  ctx: { terminal: string; spawn: string },
  opts: { timeoutMs?: number; pollMs?: number; now?: () => number } = {},
): string {
  const now = opts.now ?? Date.now;
  if (!boxIsOpen(ctx.terminal, now())) return "";
  const id = `${Date.now().toString(36)}-${randomBytes(3).toString("hex")}`;
  const tool = String(input?.tool_name ?? "a tool");
  const { summary, detail } = describe(tool, input?.tool_input);
  const questions = tool === "AskUserQuestion" ? questionsFrom(input?.tool_input) : undefined;
  // Never approve an interactive question without supplying a real answer.
  // Unsupported question shapes and plan-mode transitions stay in the terminal.
  if ((tool === "AskUserQuestion" && !questions) || tool === "ExitPlanMode") return "";
  const suggestions = input?.permission_suggestions;
  const rec: AskRecord = {
    id,
    ts: now(),
    spawn: ctx.spawn,
    tool,
    summary,
    detail,
    questions,
    canAlways: Array.isArray(suggestions) && suggestions.length > 0,
  };
  writeJson(paths.ask(ctx.terminal), rec);
  writeStatus(ctx.terminal, { status: "blocked", ts: now(), spawn: ctx.spawn });
  const deadline = now() + (opts.timeoutMs ?? ASK_TIMEOUT_S * 1000);
  let answer: Answer = "terminal";
  try {
    while (now() < deadline) {
      const file = paths.answer(id);
      if (existsSync(file)) {
        try {
          const a = JSON.parse(readFileSync(file, "utf8"))?.answer;
          if (["deny", "terminal"].includes(a) || (!questions && ["allow", "always"].includes(a))) answer = a;
          else if (questions && a && typeof a === "object" && decisionJson(a, null, input?.tool_input)) answer = a;
        } catch {
          /* half-written: read again */ continue;
        }
        rmSync(file, { force: true });
        break;
      }
      if (!boxIsOpen(ctx.terminal, now())) break; // the box closed: the terminal prompt takes over
      sleep(opts.pollMs ?? 200);
    }
  } finally {
    // only remove our own request (a newer one may have replaced it)
    try {
      if (JSON.parse(readFileSync(paths.ask(ctx.terminal), "utf8"))?.id === id) rmSync(paths.ask(ctx.terminal), { force: true });
    } catch {
      /* gone */
    }
    writeStatus(ctx.terminal, { status: answer === "deny" ? "idle" : "working", ts: now(), spawn: ctx.spawn });
  }
  return decisionJson(answer, suggestions, input?.tool_input);
}

/** Answers older than this are leftovers (their hook gave up): gc removes them. */
export function staleAnswer(path: string, now = Date.now()): boolean {
  try {
    return now - statSync(path).mtimeMs > (ASK_TIMEOUT_S + 60) * 1000;
  } catch {
    return false;
  }
}
