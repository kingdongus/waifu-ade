// Codex's questions to the user. Codex 0.167 has no hook for them: the model
// calls `request_user_input_async` (or the blocking `request_user_input`),
// the TUI queues the question as a "follow-up input" and keeps working, and
// the turn's `notify` only arrives after the answer. The observer reads the
// session file instead: an unanswered call becomes a permission-style ask in
// the chat and a "blocked" status, and an answer written by the chat is typed
// into the TUI's form: ⇧← opens it, a number picks an option, text fills
// "Other" or a free-text question, and Enter submits (verified with 0.167).
// A turn can also end with the question unanswered; the TUI then holds no
// form, so the answer goes in as a plain message, and the next user message
// settles the question (otherwise every answer would be asked again).

import { existsSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs";
import type { AskRecord } from "./ask.ts";
import { sleep, writeJson } from "./ask.ts";
import type { Herdr } from "./herdr.ts";
import { paths } from "./paths.ts";
import { readStatus, writeStatus } from "./store.ts";

export interface CodexQuestion {
  index: number;
  title: string;
  options: string[];
}
/** `ended`: the turn that asked has finished without an answer. */
export interface CodexAsk {
  callId: string;
  ts: number;
  questions: CodexQuestion[];
  ended?: boolean;
}
/** What a session file's tail says about questions: the oldest open call, every call it mentions, and whether its last turn has finished. */
export interface QuestionState {
  pending: CodexAsk | null;
  calls: string[];
  idle?: boolean;
  /** A turn began within the tail. */
  began?: boolean;
}
/** How long a delivered answer may take to show up in the session file before the question is asked again. */
export const DELIVERY_GRACE_MS = 120_000;

export function questionState(text: string): QuestionState {
  const asks: CodexAsk[] = [];
  const answered = new Set<string>(); // `${callId}:${index}`, or callId for the whole call
  const calls = new Set<string>();
  const turnOf = new Map<CodexAsk, string | null>();
  let turn: string | null = null; // the turn in progress, when the tail saw it start
  let idle = false;
  let began = false;
  for (const line of text.split("\n")) {
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    const p = e?.payload;
    if (e?.type === "event_msg" && p) {
      if (p.type === "task_started") {
        turn = typeof p.turn_id === "string" ? p.turn_id : null;
        idle = false;
        began = true;
      } else if (p.type === "task_complete" || p.type === "turn_aborted") {
        idle = true;
        const done = typeof p.turn_id === "string" ? p.turn_id : null;
        for (const a of asks) if (!a.ended && (done === null || turnOf.get(a) === null || turnOf.get(a) === done)) a.ended = true;
        if (done === null || done === turn) turn = null;
      }
      continue;
    }
    if (e?.type !== "response_item" || !p) continue;
    if (p.type === "function_call" && /^request_user_input(_async)?$/.test(String(p.name)) && typeof p.call_id === "string") {
      calls.add(p.call_id);
      let args: any;
      try {
        args = JSON.parse(p.arguments);
      } catch {
        continue;
      }
      const questions: CodexQuestion[] = [];
      if (Array.isArray(args?.questions))
        args.questions.forEach((q: any, index: number) => {
          const title = typeof q?.title === "string" ? q.title.trim() : typeof q?.question === "string" ? q.question.trim() : "";
          if (!title) return;
          const options = Array.isArray(q.options)
            ? q.options
                .map((o: any) => (typeof o === "string" ? o : o?.label))
                .filter((s: unknown): s is string => typeof s === "string" && s.trim() !== "")
            : [];
          questions.push({ index, title, options });
        });
      if (questions.length) {
        const ask: CodexAsk = { callId: p.call_id, ts: Date.parse(e.timestamp) || 0, questions };
        asks.push(ask);
        turnOf.set(ask, turn);
      }
    } else if (p.type === "function_call_output" && typeof p.call_id === "string") {
      // The async call is acknowledged at once ({"accepted":true}); the blocking one's output is the answer.
      if (!/^\s*\{\s*"accepted"/.test(String(p.output ?? ""))) answered.add(p.call_id);
    } else if (p.type === "message" && p.role === "user") {
      const text = Array.isArray(p.content) ? p.content.map((c: any) => c?.text ?? "").join("\n") : "";
      const m = text.match(/<send_user_message_question_reply>\s*([\s\S]*?)\s*<\/send_user_message_question_reply>/);
      if (!m) {
        // Said after the asking turn ended: the user has moved on (or answered in words), and Codex reads it.
        for (const a of asks) if (a.ended) answered.add(a.callId);
        continue;
      }
      let replies: any[] = [];
      try {
        replies = JSON.parse(m[1]);
      } catch {}
      let parsed = false;
      if (Array.isArray(replies))
        for (const r of replies) {
          try {
            const [, callId, index] = JSON.parse(r.questionItemId);
            if (typeof callId === "string") {
              answered.add(`${callId}:${index}`);
              calls.add(callId);
              parsed = true;
            }
          } catch {}
        }
      if (!parsed) for (const a of asks) if (text.includes(a.callId)) answered.add(a.callId);
    }
  }
  let pending: CodexAsk | null = null;
  for (const ask of asks) {
    if (answered.has(ask.callId)) continue;
    const open = ask.questions.filter((q) => !answered.has(`${ask.callId}:${q.index}`));
    if (open.length) {
      pending = { ...ask, questions: open };
      break;
    }
  }
  return { pending, calls: [...calls], idle, began };
}

/** The oldest request_user_input call whose questions are not all answered, with the open ones. */
export const pendingQuestions = (text: string) => questionState(text).pending;

/** The chat's ask for the open questions; a new id whenever the first open question changes. Titles are made unique: they key the answers. */
export function askRecordFor(ask: CodexAsk, spawn: string): AskRecord {
  const seen = new Map<string, number>();
  const unique = (title: string) => {
    const n = (seen.get(title) ?? 0) + 1;
    seen.set(title, n);
    return n === 1 ? title : `${title} (${n})`;
  };
  return {
    id: `codex-${ask.callId}-${ask.questions[0].index}`.replace(/[^A-Za-z0-9_-]/g, "_"),
    ts: ask.ts,
    spawn,
    tool: "request_user_input",
    canAlways: false,
    summary: ask.questions.map((q) => q.title).join(" · "),
    questions: ask.questions.map((q) => ({ question: unique(q.title), options: q.options.map((label) => ({ label })) })),
    codex: { callId: ask.callId },
  };
}

/** The answers as one plain message, for a question whose turn has ended: "question: answer" per line. */
export function answerMessage(rec: AskRecord, answers: Record<string, string>): string {
  return (rec.questions ?? [])
    .flatMap((q) => {
      const value = String(answers[q.question] ?? "").trim();
      return value ? [`${q.question}: ${value}`] : [];
    })
    .join("\n");
}

/** Types the chat's answers into the TUI's form, one question after the other. The cursor starts on the first option. */
export function deliverAnswers(h: Herdr, terminal: string, rec: AskRecord, answers: Record<string, string>, wait = sleep): void {
  const select = (index: number) => (index < 9 ? [String(index + 1)] : Array<string>(index).fill("down"));
  h.keys(terminal, ["shift+left"]);
  wait(300);
  for (const q of rec.questions ?? []) {
    const value = String(answers[q.question] ?? "").trim();
    if (!value) {
      h.keys(terminal, ["ctrl+]"]);
      wait(200);
      continue;
    }
    const pick = q.options.findIndex((o) => o.label.trim().toLowerCase() === value.toLowerCase());
    if (pick >= 0) h.keys(terminal, [...select(pick), "enter"]);
    else {
      if (q.options.length) {
        h.keys(terminal, select(q.options.length));
        wait(200);
      } // "Other", after the last option
      h.type(terminal, value);
    }
    wait(300);
  }
}

function readAsk(terminal: string): AskRecord | null {
  try {
    return JSON.parse(readFileSync(paths.ask(terminal), "utf8"));
  } catch {
    return null;
  }
}
const sentMarker = (id: string) => `${paths.answer(id)}.sent`;

/**
 * One observer pass for a Codex companion. `state` is what its session file
 * says (null when no session is known). Keeps the ask file, the status and
 * the chat's answer in step; returns what it did, for logs and tests.
 */
export function syncCodexAsk(spawn: { terminal: string; spawn: string }, state: QuestionState | null, h: Herdr, now = Date.now()): string {
  const { terminal } = spawn;
  const current = readAsk(terminal);
  const ours = current && String(current.id).startsWith("codex-") && current.spawn === spawn.spawn ? current : null;
  const status = readStatus(terminal);
  const held = status?.spawn === spawn.spawn && status.status === "blocked";
  const pending = state?.pending ?? null;
  if (!pending) {
    if (!ours) return "none";
    // A session we cannot see says nothing about the question. Nor does a tail the call has scrolled out of,
    // while it is still the turn that asked: a long turn can push its own question out of sight. Once a later
    // turn has begun there, the user has spoken since, and that settles a question as it does one in sight.
    if (!state) return "unseen";
    if (ours.codex && !state.calls.includes(ours.codex.callId) && !state.began) return "unseen";
    rmSync(paths.ask(terminal), { force: true });
    // An answer given in the chat to a question that was already settled is nobody's any more.
    rmSync(paths.answer(ours.id), { force: true });
    // Settled after its turn ended (and maybe the next turns too): the notify that said "done" came before the fix-up.
    if (held) writeStatus(terminal, { status: state.idle ? "done" : "working", ts: now, spawn: spawn.spawn });
    return "cleared";
  }
  const rec = askRecordFor(pending, spawn.spawn);
  if (current && !ours) return "busy"; // a different ask is in the chat: leave it alone
  // Delivered from the chat, not yet in the session file: give Codex a moment before asking again.
  try {
    const sentAt = Number(readFileSync(sentMarker(rec.id), "utf8"));
    if (now - sentAt < DELIVERY_GRACE_MS) return "delivered";
    rmSync(sentMarker(rec.id), { force: true });
  } catch {}
  if (ours?.id !== rec.id) writeJson(paths.ask(terminal), rec);
  if (!held) writeStatus(terminal, { status: "blocked", ts: now, spawn: spawn.spawn });
  // Claim the answer: concurrent passes (a forced poll beside the timer) must not type it twice.
  const file = paths.answer(rec.id),
    claimed = `${file}.${process.pid}.taking`;
  try {
    renameSync(file, claimed);
  } catch {
    return ours?.id === rec.id ? "waiting" : "asked";
  }
  let answer: any;
  try {
    answer = JSON.parse(readFileSync(claimed, "utf8"))?.answer;
  } catch {
    renameSync(claimed, file);
    return "waiting";
  } // half-written: next pass
  if (answer === "terminal") {
    rmSync(claimed, { force: true });
    if (!pending.ended)
      try {
        h.keys(terminal, ["shift+left"]);
      } catch {}
    return "terminal";
  } // no form once the turn ended
  if (!answer || typeof answer !== "object" || !answer.answers) {
    rmSync(claimed, { force: true });
    return "waiting";
  }
  const message = pending.ended ? answerMessage(rec, answer.answers) : null;
  if (message === "") {
    rmSync(claimed, { force: true });
    return "waiting";
  } // nothing to say: the question stays
  try {
    if (message === null) deliverAnswers(h, terminal, rec, answer.answers);
    else h.send(terminal, message);
  } catch (e) {
    renameSync(claimed, file);
    throw e;
  } // the answer stays for the next pass
  rmSync(claimed, { force: true });
  writeFileSync(sentMarker(rec.id), String(now));
  rmSync(paths.ask(terminal), { force: true });
  writeStatus(terminal, { status: "working", ts: now, spawn: spawn.spawn });
  return "answered";
}

/** The observer step: one pass per Codex companion row of the subagent snapshot. Errors are per row. */
export function syncCodexQuestions(
  rows: { terminal: string; spawn: string; agent?: string; questions?: QuestionState | null }[],
  h: Herdr,
): Record<string, string> {
  const out: Record<string, string> = {};
  for (const row of rows) {
    if (row.questions === undefined) continue; // not a Codex companion
    try {
      out[row.terminal] = syncCodexAsk(row, row.questions, h);
    } catch (e: any) {
      out[row.terminal] = `error: ${e?.message ?? e}`;
    }
  }
  return out;
}
