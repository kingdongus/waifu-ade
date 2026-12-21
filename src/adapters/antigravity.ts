// agy 1.6.1. The embedded server keeps the plugin in this terminal's environment.
// No permission hooks: approvals belong to the Antigravity terminal.
import { appendFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { antigravityIssue } from "../antigravity-plugin.ts";
import { companionPrompt } from "../instructions.ts";
import { section, transcriptEntries } from "../jsonl.ts";
import { home, paths, stateDir } from "../paths.ts";
import { readItems, readSpawn, type SpawnRecord } from "../store.ts";
import type { Adapter, Said, TapResult } from "./types.ts";

function replies(id: string, since: number): Said[] {
  // Never open a path supplied by hook stdin. Only completed, public model text
  // from the current user turn is eligible. Tool output and thoughts stay private.
  const path = join(home(), ".gemini/antigravity-cli/brain", id, ".system_generated/logs/transcript.jsonl");
  let rows: any[];
  try {
    rows = transcriptEntries(section(path, true));
  } catch {
    return [];
  }
  const last = rows.findLastIndex((r) => r?.type === "USER_INPUT");
  const messages: Said[] = [];
  for (const r of rows.slice(last + 1)) {
    if (
      r?.type !== "PLANNER_RESPONSE" ||
      r.source !== "MODEL" ||
      r.status !== "DONE" ||
      typeof r.content !== "string" ||
      !Number.isInteger(r.step_index) ||
      r.step_index < since
    )
      continue;
    const text = r.content.trim();
    if (text) messages.push({ id: `agy-${id}-reply-${r.step_index}`, text, face: "working" });
  }
  return messages;
}

function stop(reason: string, error?: string): TapResult {
  if (reason === "USER_CANCELED") return { status: "idle", episode: { state: "cancelled" }, end: {} };
  if (reason === "NO_TOOL_CALL") return { status: "done", episode: { state: "succeeded" }, end: {} };
  if (reason === "ERROR" || reason?.startsWith("MAX_"))
    return { status: "error", episode: { state: "failed" }, failure: { kind: reason, text: error || reason }, end: {} };
  return { status: "idle", episode: { state: "unknown" }, end: {} };
}

function archive(rec: SpawnRecord, id: string, result: TapResult) {
  const file = join(stateDir(), "transcripts/antigravity", id + ".jsonl");
  const ts = Date.now();
  const rows: unknown[] = [];
  if (!existsSync(file))
    rows.push({ type: "session", id, ts, cwd: rec.cwd, companion: { character: rec.character, terminal: rec.terminal, spawn: rec.spawn } });
  if (result.you) rows.push({ type: "prompt", ts, ...result.you });
  for (const s of result.says ?? []) rows.push({ type: "reply", ts, id: s.id, text: s.text });
  if (!rows.length) return;
  mkdirSync(dirname(file), { recursive: true, mode: 0o700 });
  appendFileSync(file, rows.map((row) => JSON.stringify(row) + "\n").join(""), { mode: 0o600 });
}

export const antigravity: Adapter = {
  id: "antigravity",
  program: "agy",
  check() {
    const issue = antigravityIssue();
    if (issue) throw Error(issue);
  },
  launch(ctx) {
    const settingsFile = paths.settings(ctx.spawn);
    mkdirSync(dirname(settingsFile), { recursive: true, mode: 0o700 });
    writeFileSync(settingsFile, JSON.stringify({ prompt: companionPrompt(ctx.character, ctx.project ?? ctx.cwd) }), { mode: 0o600 });
    return {
      prefix: ["/usr/bin/env", `WAIFU_AGY_SPAWN=${ctx.spawn}`],
      argv: ["agy", "--no-server", ...ctx.extra, ...(ctx.initialTask ? ["--prompt-interactive", ctx.initialTask] : [])],
      settingsFile,
    };
  },
  tap({ event, stdin, terminal }): TapResult {
    if (event !== "sync") return {};
    let p;
    try {
      p = JSON.parse(stdin);
    } catch {
      return {};
    }
    const id = p?.conversationId;
    if (typeof id !== "string" || !/^[a-f0-9-]{36}$/i.test(id) || id !== p.rootConversationId) return {};
    const rec = readSpawn(terminal);
    if (rec?.agent !== "antigravity") return {};
    const pre = p.hookEventName === "PreInvocation";
    const ending = p.hookEventName === "Stop";
    if (!pre && !ending && p.hookEventName !== "PostInvocation") return {};
    const items = readItems(terminal).filter((m) => m.spawn === rec.spawn);
    const previous = items.findLast((m) => m.kind === "you" && !m.queued);
    const prefix = `agy-${id}-turn-`;
    const result: TapResult = { sessionId: id, status: "working" };
    if (pre && rec.sessionId !== id && rec.settingsFile) {
      const { prompt } = JSON.parse(readFileSync(paths.settings(rec.spawn), "utf8"));
      result.context = prompt;
    }
    // PreInvocation fires again after every tool. The first step count is a
    // stable boundary even when two consecutive prompts have identical text.
    if (
      pre &&
      (!previous?.id.startsWith(prefix) || previous.ended) &&
      typeof p.lastUserInput === "string" &&
      Number.isInteger(p.initialNumSteps)
    ) {
      result.you = { id: prefix + p.initialNumSteps, text: p.lastUserInput };
    }
    const turn = result.you?.id ?? previous?.id;
    if (!turn?.startsWith(prefix)) return pre ? result : {};
    if (!pre && rec.sessionId !== id) return {};
    if (!pre) {
      const seen = new Set(items.map((m) => m.id));
      result.says = replies(id, Number(turn.slice(prefix.length))).filter((m) => !seen.has(m.id));
    }
    if (ending && (p.fullyIdle !== false || p.terminationReason === "ERROR" || p.terminationReason === "USER_CANCELED"))
      Object.assign(result, stop(p.terminationReason, p.error));
    if (result.you || result.says?.length) {
      try {
        archive(rec, id, result);
      } catch {
        /* An archive failure must not cost a turn. */
      }
    }
    return result;
  },
};
