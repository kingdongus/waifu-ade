// Permission prompts in the chat. Claude Code's PermissionRequest hook runs
// `waifu tap claude ask`, which writes the request where the companion box
// reads it, waits for the box to write an answer, and prints Claude's decision:
//   {"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"|"deny",…}}}
// No answer (the app is not running, the user picked "answer in terminal", or the
// wait ran out) → nothing printed: Claude shows its usual prompt in the terminal.
// The request can be answered in the session's chat or in the Dispatch Hall.

import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";
import { randomBytes } from "node:crypto";
import { paths } from "./paths.ts";
import { writeStatus } from "./store.ts";

export const ASK_TIMEOUT_S = 300;
/** The app and each open chat write a heartbeat every 2 s; older than this, nobody is looking. */
export const ALIVE_MS = 6000;
/** The heartbeat of the app itself (no terminal has this name): with it, any session's request can be answered in the Dispatch Hall. */
export const APP_BEAT = "app";
/** The longest request shown whole. A longer one is cut, and what is cut cannot be approved in the app. */
export const REQUEST_MAX = 20_000;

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
  /** `summary` or `detail` is shorter than what it describes: only `request` says everything. */
  clipped?: boolean;
  /** The whole request as text. Approving approves this, so nothing may be approved that it does not show. */
  request?: string;
  /** `request` itself had to be cut at `REQUEST_MAX`: the terminal is the only place that shows all of it. */
  partial?: boolean;
  /** What "Always allow" would make permanent, one line for each rule. */
  rules?: string[];
  questions?: Question[];
  /** A Codex question read from its session file (see codex-questions.ts). */
  codex?: { callId: string };
}

const clip = (s: string, n: number) => (s.length > n ? s.slice(0, n - 1) + "…" : s);

/** One readable line (and maybe a detail) for a tool call. `clipped`: they say less than the call does. */
export function describe(tool: string, input: any): { summary: string; detail?: string; clipped: boolean } {
  let clipped = false;
  const cut = (text: string, n: number) => {
    if (text.length > n) clipped = true;
    return clip(text, n);
  };
  const i = input && typeof input === "object" ? input : {};
  const said = ((): { summary: string; detail?: string } => {
    if (tool === "Bash") return { summary: cut(String(i.command ?? ""), 600), detail: i.description ? String(i.description) : undefined };
    if (tool === "Edit") return { summary: String(i.file_path ?? ""), detail: i.new_string ? cut(String(i.new_string), 800) : undefined };
    if (tool === "MultiEdit") {
      // Only the file is named: the edits themselves are in the whole request.
      clipped = true;
      return { summary: String(i.file_path ?? "") };
    }
    if (tool === "Write") return { summary: String(i.file_path ?? ""), detail: i.content ? cut(String(i.content), 800) : undefined };
    if (tool === "Read" || tool === "NotebookEdit") return { summary: String(i.file_path ?? i.notebook_path ?? "") };
    if (tool === "WebFetch") return { summary: String(i.url ?? ""), detail: i.prompt ? cut(String(i.prompt), 300) : undefined };
    if (tool === "WebSearch") return { summary: String(i.query ?? "") };
    return { summary: cut(JSON.stringify(i), 600) };
  })();
  return { ...said, clipped };
}

export function writeJson(path: string, value: unknown) {
  mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
  const tmp = `${path}.${process.pid}.tmp`;
  writeFileSync(tmp, JSON.stringify(value), { mode: 0o600 });
  renameSync(tmp, path);
}

/** Whether someone can answer a request of this terminal in the app: its chat is open, or the app is running. */
export function boxIsOpen(terminal: string, now = Date.now()): boolean {
  const fresh = (name: string) => {
    try {
      return now - Number(readFileSync(paths.alive(name), "utf8").trim()) < ALIVE_MS;
    } catch {
      return false;
    }
  };
  return fresh(terminal) || fresh(APP_BEAT);
}

/** The whole request as text: every field of the tool's input, the long ones (a command, new file content) as written. */
export function wholeRequest(tool: string, input: any): { request: string; partial: boolean } {
  const i = input && typeof input === "object" ? input : {};
  const parts: string[] = [];
  const block = (label: string, value: unknown) => {
    if (value !== undefined && value !== null && value !== "")
      parts.push(`${label}:\n${typeof value === "string" ? value : JSON.stringify(value, null, 2)}`);
  };
  if (tool === "Bash") {
    block("Command", i.command);
    block("Description", i.description);
    const rest = Object.fromEntries(Object.entries(i).filter(([k]) => !["command", "description"].includes(k)));
    if (Object.keys(rest).length) block("Options", rest);
  } else if (tool === "Edit") {
    block("File", i.file_path);
    block("Replace", i.old_string);
    block("With", i.new_string);
    if (i.replace_all) block("Every occurrence", "yes");
  } else if (tool === "MultiEdit") {
    block("File", i.file_path);
    for (const [n, e] of (Array.isArray(i.edits) ? i.edits : []).entries()) {
      block(`Edit ${n + 1}, replace`, e?.old_string);
      block(`Edit ${n + 1}, with`, e?.new_string);
    }
  } else if (tool === "Write") {
    block("File", i.file_path);
    block("Content", i.content);
  } else block("Input", i);
  const text = parts.join("\n\n");
  return text.length > REQUEST_MAX ? { request: text.slice(0, REQUEST_MAX), partial: true } : { request: text, partial: false };
}

/** What "Always allow" would make permanent, as lines a person can read; a suggestion of an unknown shape is shown as it is. */
export function ruleLines(suggestions: unknown): string[] {
  if (!Array.isArray(suggestions)) return [];
  return suggestions.flatMap((s: any) => {
    const where = typeof s?.destination === "string" ? ` (${s.destination})` : "";
    if (s?.type === "addRules" && Array.isArray(s.rules) && s.rules.length)
      return s.rules.map(
        (r: any) => `${s.behavior ?? "allow"}: ${r?.toolName ?? "?"}${r?.ruleContent ? `(${r.ruleContent})` : ""}${where}`,
      );
    if (s?.type === "setMode" && typeof s.mode === "string") return [`switch to mode ${s.mode}${where}`];
    if (s?.type === "addDirectories" && Array.isArray(s.directories))
      return s.directories.map((d: unknown) => `allow the folder ${String(d)}${where}`);
    return [JSON.stringify(s)];
  });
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
  const { summary, detail, clipped } = describe(tool, input?.tool_input);
  const { request, partial } = wholeRequest(tool, input?.tool_input);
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
    clipped,
    request,
    partial,
    rules: ruleLines(suggestions),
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
