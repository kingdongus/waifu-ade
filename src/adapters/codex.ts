// Codex CLI: persona via -c developer_instructions, turns via the per-process
// legacy `notify` program (-c notify=[...]), which receives
// {"type":"agent-turn-complete","thread-id","turn-id","input-messages",
//  "last-assistant-message"} as its last argument at the end of each turn.
// The turn's separate messages (A, B, C) come from Codex's session file,
// ~/.codex/sessions/YYYY/MM/DD/rollout-*-<thread-id>.jsonl, where each
// assistant message carries its turn id. Codex has no per-message hook short
// of a trusted ~/.codex/hooks.json, so Codex boxes appear at turn end.
// --no-daemon keeps Codex's commands inside the hc terminal.
//
// `notify` is marked for removal upstream (codex-rs/hooks/src/legacy_notify.rs).
// When it goes, switch to a Stop hook in ~/.codex/hooks.json (same payload
// field, last_assistant_message), which the user trusts once via /hooks.

import {
  appendFileSync,
  closeSync,
  existsSync,
  mkdirSync,
  openSync,
  readdirSync,
  readFileSync,
  realpathSync,
  statSync,
  unlinkSync,
} from "node:fs";
import { dirname, join } from "node:path";
import { codexActivity, type ToolActivity } from "../activity.ts";
import { home } from "../paths.ts";
import { companionPrompt } from "../instructions.ts";
import type { Adapter, Launch, LaunchContext, TapInput, TapResult } from "./types.ts";

/** A TOML value for `-c key=value`: JSON strings and arrays of strings are valid TOML. */
export const toml = (v: string | string[]) => JSON.stringify(v);

/**
 * Codex runs internal turns (naming the thread) that also fire `notify`, with
 * a JSON object as the "message": {"title":"Introduce yourself"}. Seen live
 * with 0.165. Those are metadata, not something the companion says.
 */
export function isInternalTurn(text: string): boolean {
  const s = text.trim();
  if (!s.startsWith("{") || !s.endsWith("}")) return false;
  try {
    const o = JSON.parse(s);
    return (
      o !== null &&
      typeof o === "object" &&
      !Array.isArray(o) &&
      Object.keys(o).length > 0 &&
      Object.keys(o).every((k) => ["title", "summary", "name"].includes(k))
    );
  } catch {
    return false;
  }
}

/** Recognize the observed background title request, not arbitrary JSON replies. */
export function isTitleGeneration(prompt: string, reply: string): boolean {
  if (
    !prompt.startsWith("Generate a concise, single-line task title of at most 36 characters and under five words where possible.") ||
    !prompt.includes("Do not answer the request.\n\nUser prompt:\n")
  )
    return false;
  try {
    const value = JSON.parse(reply);
    return value !== null && typeof value === "object" && Object.keys(value).length === 1 && typeof value.title === "string";
  } catch {
    return false;
  }
}

export const codexHome = () => process.env.CODEX_HOME || join(home(), ".codex");

/** The TOML quoted-key spelling Codex uses for a project path. */
const unquote = (k: string) => (k.startsWith("'") ? k.slice(1, -1) : JSON.parse(k.replaceAll("\\'", "'")));

/** Project paths that have a trust entry: `[projects."/p"]` headers, `projects."/p".trust_level` lines and `"/p" = {…}` rows under `[projects]`. */
export function trustedEntries(toml: string): string[] {
  const keys: string[] = [],
    quoted = String.raw`("(?:[^"\\]|\\.)*"|'[^']*')`;
  let table = "";
  for (const raw of toml.split("\n")) {
    const line = raw.trim();
    if (!line || line.startsWith("#")) continue;
    // A table header; a quoted key in it may hold "]" (a folder named "Project [WIP]").
    const header = line.match(/^\[\[?\s*((?:"(?:[^"\\]|\\.)*"|'[^']*'|[^\]"'])*?)\s*\]\]?/);
    if (header) {
      table = header[1];
      const key = table.match(new RegExp(`^projects\\s*\\.\\s*${quoted}$`));
      if (key)
        try {
          keys.push(unquote(key[1]));
        } catch {}
      continue;
    }
    const dotted = line.match(new RegExp(`^projects\\s*\\.\\s*${quoted}\\s*\\.`));
    const row = table === "projects" ? line.match(new RegExp(`^${quoted}\\s*=`)) : null;
    const m = dotted ?? row;
    if (m)
      try {
        keys.push(unquote(m[1]));
      } catch {}
  }
  return keys;
}

/**
 * Codex 0.167 asks "Trust this folder?" before the composer appears, and the
 * Enter that submits the first prompt answers that dialog instead; the text is
 * lost and the companion sits idle. Trust is saved per project in config.toml
 * (what the dialog's "Trust and continue" writes), so the companion saves it
 * first. An existing entry, trusted or not, is the user's decision and stays.
 * A lock serialises concurrent spawns: a table defined twice breaks the file.
 */
export function trustFolder(folder: string, root = codexHome()): "trusted" | "present" {
  let key: string;
  try {
    key = realpathSync(folder);
  } catch {
    key = folder;
  }
  const file = join(root, "config.toml"),
    lock = `${file}.companion-lock`;
  mkdirSync(root, { recursive: true });
  let fd = -1;
  for (let tries = 0; fd < 0; tries++) {
    try {
      fd = openSync(lock, "wx");
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code !== "EEXIST") throw e;
      try {
        if (Date.now() - statSync(lock).mtimeMs > 10000) unlinkSync(lock);
      } catch {}
      if (tries > 200) throw new Error(`${lock} is held`);
      Atomics.wait(new Int32Array(new SharedArrayBuffer(4)), 0, 0, 10);
    }
  }
  try {
    let text = "";
    try {
      text = readFileSync(file, "utf8");
    } catch {}
    if (trustedEntries(text).some((k) => k === key || k === folder)) return "present";
    appendFileSync(
      file,
      `${text && !text.endsWith("\n") ? "\n" : ""}${text ? "\n" : ""}[projects.${toml(key)}]\ntrust_level = "trusted"\n`,
    );
    return "trusted";
  } finally {
    closeSync(fd);
    try {
      unlinkSync(lock);
    } catch {}
  }
}

/** The session file for a thread: newest date folders first. */
export function findRollout(threadId: string, home = codexHome()): string | null {
  const root = join(home, "sessions");
  if (!threadId || !existsSync(root)) return null;
  const desc = (dir: string) => {
    try {
      return readdirSync(dir).sort().reverse();
    } catch {
      return [];
    }
  };
  for (const y of desc(root))
    for (const m of desc(join(root, y)))
      for (const d of desc(join(root, y, m))) {
        const dir = join(root, y, m, d);
        const f = desc(dir).find((n) => n.endsWith(`${threadId}.jsonl`));
        if (f) return join(dir, f);
      }
  return null;
}

/** The questions of a `request_user_input_async` call, as a message: each question with its choices under it. */
export function asyncQuestion(args: unknown): string {
  let parsed: any;
  try {
    parsed = typeof args === "string" ? JSON.parse(args) : args;
  } catch {
    return "";
  }
  const questions: any[] = Array.isArray(parsed?.questions) ? parsed.questions : [];
  return questions
    .map((q) => {
      const title = String(q?.title ?? q?.question ?? "").trim();
      const options = (Array.isArray(q?.options) ? q.options : []).map((o: any) => String(o?.label ?? o).trim()).filter(Boolean);
      return [title, ...options.map((o: string) => `- ${o}`)].filter(Boolean).join("\n");
    })
    .filter(Boolean)
    .join("\n\n");
}

/**
 * The answer as the user wrote it, when a message answered a `request_user_input_async` question: Codex wraps it
 * as `<send_user_message_question_reply>[{answer, question}]</…>`. Several answers are given one per line, each
 * after its question. Any other text is returned as it is.
 */
export function questionReply(text: string): string {
  const m = /^\s*<send_user_message_question_reply>\s*([\s\S]*?)\s*<\/send_user_message_question_reply>\s*$/.exec(text);
  if (!m) return text;
  let replies: unknown;
  try {
    replies = JSON.parse(m[1]);
  } catch {
    return text;
  }
  const answers = (Array.isArray(replies) ? replies : [])
    .map((r: any) => ({ answer: String(r?.answer ?? "").trim(), question: String(r?.question ?? "").trim() }))
    .filter((r) => r.answer);
  if (!answers.length) return text;
  if (answers.length === 1) return answers[0].answer;
  return answers.map((r) => (r.question ? `${r.question}: ${r.answer}` : r.answer)).join("\n");
}

/** What one turn of a Codex session file says, in public. Times are the file's own, when it has them. */
export interface TurnContent {
  messages: { id: string; text: string; ts?: number }[];
  prompt?: string;
  promptTs?: number;
  queued: { id: string; text: string; ts: number }[];
}

/**
 * Public messages for one turn. Internal reasoning and injected user context stay out.
 * The first user text started the turn (`prompt`); later ones arrived while it ran (a relay from another
 * companion, the user typing ahead) and are `queued`, each with its own id and time, the way a Claude
 * turn reports them. The ids are the same whoever reads the file (the turn-end tap, the observer).
 */
export function turnContent(rollout: string, turnId: string, now = Date.now()): TurnContent {
  const messages: TurnContent["messages"] = [];
  const prompts: { text: string; ts?: number }[] = [];
  const seen = new Set<string>();
  let activeTurn = "";
  const time = (e: any) => {
    const t = Date.parse(e?.timestamp ?? "");
    return Number.isFinite(t) ? t : undefined;
  };
  for (const line of rollout.split("\n")) {
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    const p = e?.payload;
    if (e?.type === "event_msg" && p?.type === "task_started") activeTurn = p.turn_id ?? "";
    if (e?.type === "turn_context") activeTurn = p?.turn_id ?? "";
    if (e?.type !== "response_item") continue;
    const meta = p?.internal_chat_message_metadata_passthrough;
    if ((meta?.turn_id ?? p?.turn_id ?? activeTurn) !== turnId) continue;
    if (p?.type === "function_call" && p.name === "request_user_input_async") {
      // A question asked without stopping the turn: it shows in the terminal only, and the next message the
      // user sends is its answer. The chat shows it as one of the waifu's messages, so that the answer has its question.
      const text = asyncQuestion(p.arguments);
      const id = String(p.call_id ?? p.id ?? `${turnId}-q${messages.length}`);
      const ts = time(e);
      if (text && !seen.has(id)) {
        seen.add(id);
        messages.push({ id, text, ...(ts !== undefined ? { ts } : {}) });
      }
      continue;
    }
    if (p?.type !== "message") continue;
    if (p.role === "assistant") {
      if (p.phase && !["commentary", "final", "final_answer"].includes(p.phase)) continue;
      const text = (Array.isArray(p.content) ? p.content : [])
        .filter((c: any) => ["output_text", "text"].includes(c?.type) && typeof c.text === "string")
        .map((c: any) => c.text)
        .join("\n");
      const id = String(p.id ?? `${turnId}-${messages.length}`);
      const ts = time(e);
      if (text.trim() && !seen.has(id)) {
        seen.add(id);
        messages.push({ id, text, ...(ts !== undefined ? { ts } : {}) });
      }
    } else if (p.role === "user" && Array.isArray(meta?.content_item_kinds) && meta.content_item_kinds.includes("user.text")) {
      const text = (p.content ?? [])
        .filter((c: any, i: number) => meta.content_item_kinds[i] === "user.text" && typeof c.text === "string")
        .map((c: any) => c.text)
        .join("\n");
      if (text.trim()) prompts.push({ text: questionReply(text), ts: time(e) });
    }
  }
  // A queued message without a time of its own is dated with the turn's prompt (never 0: the log drops what predates the spawn).
  const fallback = prompts[0]?.ts ?? now;
  const queued = prompts.slice(1).map((q, i) => ({ id: `queued-${turnId}-${i + 1}`, text: q.text, ts: q.ts ?? fallback }));
  return {
    messages,
    ...(prompts.length ? { prompt: prompts[0].text, ...(prompts[0].ts !== undefined ? { promptTs: prompts[0].ts } : {}) } : {}),
    queued,
  };
}

/**
 * The chat items of one turn, for the turn-end tap (`ended`: the last message is the done one) and for the
 * observer while the turn runs. One builder, so both write the same ids and the second finds the first's.
 */
export function turnItems(c: TurnContent, turn: string, ended: boolean): Pick<TapResult, "you" | "steered" | "says"> {
  return {
    ...(c.prompt?.trim() ? { you: { id: `you-${turn}`, text: c.prompt, ...(c.promptTs !== undefined ? { ts: c.promptTs } : {}) } } : {}),
    ...(c.queued.length ? { steered: c.queued } : {}),
    says: c.messages.map((m, i) => ({
      id: m.id,
      turn,
      text: m.text,
      face: ended && i === c.messages.length - 1 ? ("done" as const) : ("working" as const),
      ...(m.ts !== undefined ? { ts: m.ts } : {}),
    })),
  };
}

export function turnMessages(rollout: string, turnId: string): { id: string; text: string }[] {
  return turnContent(rollout, turnId).messages;
}

export const codex: Adapter = {
  id: "codex",
  program: "codex",

  prepare(ctx: LaunchContext): string[] {
    const folder = ctx.project ?? ctx.cwd;
    if (!folder) return [];
    try {
      trustFolder(folder);
      return [];
    } catch (e) {
      return [`Codex may ask to trust the folder in its terminal; its config could not be updated: ${(e as Error).message}`];
    }
  },

  launch(ctx: LaunchContext): Launch {
    const notify = [...ctx.tap, "codex", "notify", "--character", ctx.character.id, "--spawn", ctx.spawn];
    return {
      argv: [
        "codex",
        "--no-daemon",
        "-c",
        `developer_instructions=${toml(companionPrompt(ctx.character, ctx.project ?? ctx.cwd))}`,
        "-c",
        `notify=${toml(notify)}`,
        // No "Update available" menu at startup: it opens before the composer, so the first prompt's Enter
        // chooses "Update now", Codex updates itself and exits, and the prompt is lost. Codex is updated
        // outside a session (`brew upgrade --cask codex`).
        "-c",
        "check_for_update_on_startup=false",
        // No "approaching rate limits: switch to a cheaper model?" prompt either. It opens over the composer when
        // the allowance runs low, and the next message's keys answer it: the message is lost, and the session may
        // go on with another model than the user chose. The model is theirs to change (`/model`).
        "-c",
        "notice.hide_rate_limit_model_nudge=true",
        ...ctx.extra,
        ...(ctx.initialTask ? [ctx.initialTask] : []),
      ],
    };
  },

  tap({ event, stdin, args }: TapInput): TapResult {
    // notify: the payload is the last argument. A hooks.json Stop hook (the
    // fallback) sends {"last_assistant_message": ...} on stdin instead.
    if (!["prompt", "notify", "stop"].includes(event)) return {};
    const raw = event === "notify" ? (args.at(-1) ?? "") : stdin;
    let p: any;
    try {
      p = JSON.parse(raw || "{}");
    } catch {
      return {};
    }
    if (event === "notify" && p?.type && p.type !== "agent-turn-complete") return {};
    if (event === "prompt")
      return {
        status: "working",
        ...(typeof p.prompt === "string" && p.prompt.trim() ? { you: { id: `you-${p.turn_id || Date.now()}`, text: p.prompt } } : {}),
      };
    const last = p?.["last-assistant-message"] ?? p?.last_assistant_message;

    const turn = String(p?.["turn-id"] ?? p?.turn_id ?? "");
    const thread = String(p?.["thread-id"] ?? p?.session_id ?? "");
    // Legacy notify contains the session's accumulated inputs, not just this turn.
    let prompt = Array.isArray(p?.["input-messages"])
      ? (p["input-messages"].filter((m: unknown) => typeof m === "string").at(-1) ?? "")
      : "";
    if (!prompt && !turn && typeof last === "string" && isInternalTurn(last)) return {};

    let activity: ToolActivity[] = [];
    let content: TurnContent = { messages: [], queued: [] };
    const file = turn ? findRollout(thread) : null;
    if (file) {
      try {
        const rollout = readFileSync(file, "utf8");
        const meta = JSON.parse(rollout.split("\n", 1)[0])?.payload;
        if (meta?.thread_source === "subagent" || meta?.source?.subagent) return {};
        activity = codexActivity(rollout, turn);
        content = turnContent(rollout, turn);
      } catch {
        /* unreadable: fall back to the last message */
      }
    }
    if (!content.prompt && prompt.trim()) content = { ...content, prompt };
    // Title generation also sends a turn id and synthetic input-messages, but
    // has no public conversation turn in the rollout. Do not render or update
    // status for this side task while the real reply is still running.
    if (!content.messages.length && typeof last === "string" && isTitleGeneration(content.prompt ?? "", last)) return {};
    if (!content.messages.length && typeof last === "string" && last.trim())
      content = { ...content, messages: [{ id: `${turn || Date.now()}-last`, text: last }] };
    return {
      status: "done",
      episode: { ...(turn ? { id: `you-${turn}` } : {}), state: "succeeded" },
      ...(thread ? { sessionId: thread } : {}),
      ...turnItems(content, turn || String(Date.now()), true),
      ...(activity.length ? { activity } : {}),
      end: {},
    };
  },
};
