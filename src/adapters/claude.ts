// Claude Code: persona via --append-system-prompt, hooks via a per-spawn
// --settings file:
//   UserPromptSubmit → the user's prompt (a "you" line) and status working
//   MessageDisplay   → each assistant message as it's written (A, B, C), live;
//                      bin/companion-md spools partial flushes without Node
//   Stop             → the turn's last message gets the done face; older Claude
//                      Code without MessageDisplay gets last_assistant_message
//   PermissionRequest → asked in the chat (src/ask.ts): Allow / Always allow /
//                      Deny / Answer in terminal; no box open or no answer in
//                      time → Claude's own prompt in the terminal

import { WAIFU_BIN } from "../memory.ts";
import {
  existsSync,
  lstatSync,
  mkdirSync,
  readFileSync,
  readlinkSync,
  realpathSync,
  renameSync,
  rmSync,
  statSync,
  writeFileSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { GATE_HOOK, MD_HOOK, STATUS_HOOK, paths, stateDir, home } from "../paths.ts";
import { companionPrompt } from "../instructions.ts";
import type { Adapter, Launch, LaunchContext, TapInput, TapResult } from "./types.ts";
import type { Item } from "../store.ts";
import { claudeActivity, lastTurnEntries, startsTurn } from "../activity.ts";
import { section, transcriptEntries } from "../jsonl.ts";
import { relayMessage } from "../rich.ts";
import { createHash } from "node:crypto";

/** A prompt's words: Claude Code stores one with pasted images as content blocks. */
const promptText = (p: unknown): string =>
  typeof p === "string"
    ? p
    : Array.isArray(p)
      ? p
          .filter((c: any) => c?.type === "text" && typeof c.text === "string")
          .map((c: any) => c.text)
          .join("\n")
      : "";
import { ASK_TIMEOUT_S } from "../ask.ts";

/** POSIX single-quote a word for a shell command line. */
export function shellQuote(s: string): string {
  return /^[A-Za-z0-9_./=:@%+-]+$/.test(s) ? s : `'${s.replaceAll("'", `'\\''`)}'`;
}

export function hookSettings(ctx: LaunchContext): object {
  const tap = (event: string) => [...ctx.tap, "claude", event, "--character", ctx.character.id, "--spawn", ctx.spawn];
  const cmd = (argv: string[]) => argv.map(shellQuote).join(" ");
  const hook = (argv: string[], timeout = 10) => [{ hooks: [{ type: "command", command: cmd(argv), timeout }] }];
  return {
    statusLine: { type: "command", command: cmd(["/bin/sh", STATUS_HOOK, stateDir(), "--spawn", ctx.spawn]) },
    hooks: {
      UserPromptSubmit: hook(tap("prompt")),
      MessageDisplay: hook(["/bin/sh", MD_HOOK, join(stateDir(), "spool"), ...tap("say")], 5),
      Stop: hook(tap("stop")),
      StopFailure: hook(tap("failure")),
      PostToolUseFailure: hook(tap("tool-failure")),
      SubagentStart: hook(tap("child-start")),
      SubagentStop: hook(tap("child-stop")),
      PermissionRequest: hook(tap("ask"), ASK_TIMEOUT_S + 30),
      // A heavy command waits for room in the memory and processor allocations (`waifu gate; <command>`).
      PreToolUse: [
        {
          matcher: "Bash",
          hooks: [{ type: "command", command: cmd(["/bin/sh", GATE_HOOK, ...ctx.tap.slice(0, -1), "gate-hook"]), timeout: 10 }],
        },
      ],
    },
    // The gate only waits: it may always run. The command after it is checked against the user's rules as before.
    permissions: { allow: [`Bash(${shellQuote(WAIFU_BIN)} gate)`, `Bash(${shellQuote(WAIFU_BIN)} gate *)`] },
  };
}

/** One of our status-line commands: the shell fast path, or the older Node collectors. */
const ourStatusLine = (command: unknown) =>
  typeof command === "string" &&
  (command.includes(STATUS_HOOK) || command.includes(" claude statusline") || / claude vitals /.test(command));

/** The previous status line, for Node (JSON) and for the shell fast path (its command, or nothing). */
function writeForward(key: string, forward: any) {
  mkdirSync(dirname(paths.statusForward(key)), { recursive: true, mode: 0o700 });
  writeFileSync(paths.statusForward(key), JSON.stringify(forward ?? null), { mode: 0o600 });
  writeFileSync(paths.statusCommand(key), typeof forward?.command === "string" && !ourStatusLine(forward.command) ? forward.command : "", {
    mode: 0o600,
  });
}

/** A watched user-setting dispatcher also reaches companions launched before vitals existed. */
export function installStatusDispatcher() {
  const file = join(home(), ".claude/settings.json");
  const saved = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
  const command = ["/bin/sh", STATUS_HOOK, stateDir()].map(shellQuote).join(" ");
  if (ourStatusLine(saved.statusLine?.command)) {
    if (!existsSync(paths.statusForward("global"))) throw new Error("Missing original Claude status line; refusing to overwrite it");
    if (!existsSync(paths.statusCommand("global"))) writeForward("global", JSON.parse(readFileSync(paths.statusForward("global"), "utf8")));
    if (saved.statusLine.command === command) return;
  } else writeForward("global", saved.statusLine ?? null);
  saved.statusLine = { ...saved.statusLine, type: "command", command, refreshInterval: saved.statusLine?.refreshInterval ?? 30 };
  mkdirSync(dirname(file), { recursive: true });
  // Through a temporary file and a rename, so a crash cannot leave the user's settings cut short; onto the
  // file a link points to, so a settings file kept elsewhere (dotfiles) stays where it is.
  const linked = existsSync(file) ? false : lstatSync(file, { throwIfNoEntry: false })?.isSymbolicLink();
  const target = existsSync(file) ? realpathSync(file) : linked ? resolve(dirname(file), readlinkSync(file)) : file;
  const tmp = `${target}.${process.pid}.tmp`;
  try {
    writeFileSync(tmp, JSON.stringify(saved, null, 2) + "\n", { mode: existsSync(target) ? statSync(target).mode & 0o777 : 0o600 });
    renameSync(tmp, target);
  } finally {
    rmSync(tmp, { force: true });
  }
}

/** Preserve the previous terminal status line while our wrapper records usage. */
export function preserveStatusLine(saved: any, generated: any, spawn: string, cwd = process.cwd()) {
  if (saved.statusLine?.command === generated.statusLine.command) {
    saved.statusLine.refreshInterval ??= 30;
    return;
  }
  let previous = saved.statusLine;
  if (!previous) {
    for (const file of [
      join(home(), ".claude/settings.json"),
      join(cwd, ".claude/settings.json"),
      join(cwd, ".claude/settings.local.json"),
    ]) {
      try {
        previous = JSON.parse(readFileSync(file, "utf8")).statusLine ?? previous;
      } catch {}
    }
  }
  // The global dispatcher as "previous" means the status line it forwards to.
  if (
    (typeof previous?.command === "string" && previous.command.includes(STATUS_HOOK) && !previous.command.includes(" --spawn ")) ||
    previous?.command?.includes(" claude statusline")
  ) {
    previous = JSON.parse(readFileSync(paths.statusForward("global"), "utf8"));
  }
  const forward = typeof previous?.command === "string" && !ourStatusLine(previous.command) ? previous : null;
  writeForward(spawn, forward);
  saved.statusLine = { ...previous, ...generated.statusLine, refreshInterval: previous?.refreshInterval ?? 30 };
}

/** The final assistant text from a transcript JSONL, for Claude Code versions without last_assistant_message. */
export function lastAssistantText(transcript: string | any[]): string | null {
  const entries = transcriptEntries(transcript);
  for (let i = entries.length - 1; i >= 0; i--) {
    const e = entries[i];
    if (startsTurn(e)) return null; // a newer prompt, no reply yet
    if (e?.type !== "assistant") continue;
    const content = e?.message?.content;
    const text = Array.isArray(content)
      ? content
          .filter((c: any) => c?.type === "text" && typeof c.text === "string")
          .map((c: any) => c.text)
          .join("\n")
      : typeof content === "string"
        ? content
        : "";
    if (text.trim()) return text;
  }
  return null;
}

/**
 * Joins a message's flushes: the spooled non-final ones (taken out of the
 * spool) and the final one, in `index` order.
 */
export function assembleMessage(final: any, spoolText: string): { text: string; rest: string } {
  const mine: any[] = [];
  const rest: string[] = [];
  for (const line of spoolText.split("\n")) {
    if (!line.trim()) continue;
    try {
      const e = JSON.parse(line);
      if (e?.message_id === final.message_id) {
        mine.push(e);
        continue;
      }
    } catch {
      continue;
    }
    rest.push(line);
  }
  mine.push(final);
  mine.sort((a, b) => (a.index ?? 0) - (b.index ?? 0));
  const seen = new Set<number>();
  const text = mine
    .filter((e) => (seen.has(e.index) ? false : (seen.add(e.index), true)))
    .map((e) => String(e.delta ?? ""))
    .join("");
  return { text, rest: rest.length ? rest.join("\n") + "\n" : "" };
}

function takeFromSpool(terminal: string, final: any): string {
  const path = paths.spool(terminal);
  let spool = "";
  try {
    spool = readFileSync(path, "utf8");
  } catch {
    /* nothing spooled */
  }
  const { text, rest } = assembleMessage(final, spool);
  if (spool) {
    mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
    writeFileSync(path, rest, { mode: 0o600 });
  }
  return text;
}

/**
 * Whole-message wrappers Claude Code puts around input that is not the user's
 * words: a finished background task waking the agent, or a subagent's final
 * report handed back to it. Each shows under its own plate, without the tags.
 * `hint` carries what the transcript knows about a queued one (its name, the
 * clean report text). Quoted or partial tags stay literal.
 */
export function harnessPrompt(
  text: string,
  terminal: string,
  hint: { name?: string; report?: string } = {},
): { text: string; sender: NonNullable<Item["sender"]> } | null {
  const task = text.match(/^\s*<task-notification>([\s\S]*?)<\/task-notification>\s*$/);
  if (task && !task[1].includes("</task-notification>")) {
    const field = (name: string) => task[1].match(new RegExp(`<${name}>([\\s\\S]*?)</${name}>`))?.[1].trim();
    const summary = field("summary");
    return {
      text: summary || ["Task", field("task-id"), field("status")].filter(Boolean).join(" "),
      sender: { terminal, name: "Background task" },
    };
  }
  // <agent-message from="id">\n[Subagent hand-back] <harness note>:\n  <report, every line indented>\n</agent-message>
  const agent = text.match(/^\s*<agent-message from="([^"<>\n]+)">\n?([\s\S]*?)\n?<\/agent-message>\s*$/);
  if (agent && !agent[2].includes("</agent-message>")) {
    let body = hint.report ?? agent[2];
    const note = /^\[Subagent hand-back\][^\n]*:\n/;
    if (hint.report === undefined && note.test(body)) {
      // The harness indents every line of the report by two spaces; undo that only when it holds throughout.
      const lines = body.replace(note, "").split("\n");
      body = (lines.every((l) => !l.trim() || l.startsWith("  ")) ? lines.map((l) => l.slice(2)) : lines).join("\n");
    }
    return { text: body.trim(), sender: { terminal, name: hint.name ? `${hint.name} (subagent)` : "Subagent" } };
  }
  return null;
}

/**
 * Messages queued while a turn was running: Claude Code hands them to the model
 * inside the turn (a `queued_command` attachment dated when they were sent) and
 * runs no prompt hook. Only the current turn's are returned: a typed prompt
 * starts a new turn, and the previous turn's end settled the earlier ones. Task
 * notifications queue the same way but belong to the agent's own work.
 */
export function queuedPrompts(transcript: string | any[], terminal: string, now = Date.now()): NonNullable<TapResult["steered"]> {
  let out: NonNullable<TapResult["steered"]> = [];
  for (const e of transcriptEntries(transcript)) {
    if (startsTurn(e)) {
      out = [];
      continue;
    }
    const a = e?.attachment;
    if (e?.type !== "attachment" || a?.type !== "queued_command" || a.commandMode !== "prompt") continue;
    const prompt = promptText(a.prompt);
    if (!prompt.trim()) continue;
    const sent = Date.parse(a.timestamp ?? e.timestamp ?? "");
    const delivery = [a.delivery_id, a.source_uuid].find((v) => typeof v === "string" && v) as string | undefined;
    if (!sent && !delivery) continue; // nothing stable to tell it apart by
    const ts = sent || now;
    const id = `queued-${delivery || `${ts}-${createHash("sha256").update(prompt).digest("hex").slice(0, 8)}`}`;
    // The user's own words carry origin "human" (or none); a subagent or another session is a "peer".
    const origin = a.origin && typeof a.origin === "object" ? a.origin : {};
    const name = typeof origin.name === "string" && origin.name ? origin.name : undefined;
    const harness = harnessPrompt(prompt, terminal, {
      name,
      ...(typeof origin.handbackReportText === "string" ? { report: origin.handbackReportText } : {}),
    });
    // A peer's message with no wrapper of its own gets a plate here; an envelope (hc relay, cross-session) names its sender itself.
    const envelope = relayMessage(prompt);
    const plate = origin.kind !== undefined && origin.kind !== "human" && !envelope.terminal && !envelope.source;
    out.push({
      id,
      ts,
      ...(harness ?? (plate ? { text: prompt, sender: { terminal, name: name ?? "Another session" } } : { text: prompt })),
    });
  }
  return out;
}

/**
 * Whether the prompt hook ran for a message queued behind a running turn. Claude Code can run the
 * hook as it queues the message, with the running turn's prompt id; that turn's own prompt is in
 * the transcript under the same id, in other words. Taken as the message's own id, it would be
 * dropped as a repeat of that prompt, and a later message would take the id of its turn.
 */
export function queuedBehind(path: string, promptId: string, text: string): boolean {
  let tail: string;
  try {
    tail = section(path, true, 2 * 1024 * 1024);
  } catch {
    return false;
  }
  const marker = `"promptId":${JSON.stringify(promptId)}`;
  if (!tail.includes(marker)) return false;
  for (const line of tail.split("\n")) {
    if (!line.includes(marker)) continue;
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    if (e?.promptId !== promptId || !startsTurn(e)) continue;
    const started = promptText(e.message?.content).trim();
    const sent = text.trim();
    // A prompt can be stored with more around it (pasted images): only other words mean another message.
    return started !== "" && !started.includes(sent) && !sent.includes(started);
  }
  return false;
}

/** The newest turn of a transcript file, read from the end and widened until its prompt is in view. */
export function lastTurnFromFile(path: string): any[] {
  const size = statSync(path).size;
  let entries: any[] = [];
  for (const max of [2 * 1024 * 1024, 32 * 1024 * 1024, Infinity]) {
    entries = lastTurnEntries(section(path, true, max));
    if (entries.some(startsTurn) || size <= max) break;
  }
  return entries;
}

export const claude: Adapter = {
  id: "claude",
  program: "claude",

  launch(ctx: LaunchContext): Launch {
    const settingsFile = paths.settings(ctx.spawn);
    mkdirSync(dirname(settingsFile), { recursive: true, mode: 0o700 });
    const settings = hookSettings(ctx);
    const configured = { ...settings } as any;
    delete configured.statusLine;
    preserveStatusLine(configured, settings, ctx.spawn, ctx.cwd);
    writeFileSync(settingsFile, JSON.stringify(configured, null, 2) + "\n", { mode: 0o600 });
    return {
      argv: [
        "claude",
        "--append-system-prompt",
        companionPrompt(ctx.character, ctx.project ?? ctx.cwd),
        "--settings",
        settingsFile,
        ...ctx.extra,
        ...(ctx.initialTask ? [ctx.initialTask] : []),
      ],
      settingsFile,
    };
  },

  tap({ event, stdin, terminal }: TapInput): TapResult {
    let input: any = {};
    try {
      input = JSON.parse(stdin || "{}");
    } catch {
      return {};
    }
    if (event === "failure" && !input.agent_id) {
      // The text Claude Code shows in its terminal ("You've hit your … limit · resets 4am"), else its details.
      const said = [input.last_assistant_message, input.error_details].find((t) => typeof t === "string" && t.trim());
      return {
        status: "error",
        episode: { state: "failed" },
        end: {},
        failure: {
          kind: typeof input.error === "string" ? input.error : "unknown",
          // By characters: half an emoji would make the status file unreadable to the app.
          text: Array.from(String(said ?? "").trim())
            .slice(0, 1000)
            .join(""),
        },
      };
    }
    if (event === "tool-failure" && !input.agent_id && input.tool_use_id)
      return {
        episode: { state: "working", cue: { id: String(input.tool_use_id), kind: "tool_error" } },
      };
    if (event === "prompt") {
      const text = typeof input.prompt === "string" ? input.prompt : "";
      if (!text.trim()) return { status: "working" };
      const id = String(input.prompt_id ?? `p-${Date.now()}`);
      const harness = harnessPrompt(text, terminal);
      const words = harness ?? { text };
      if (
        typeof input.prompt_id === "string" &&
        typeof input.transcript_path === "string" &&
        queuedBehind(input.transcript_path, input.prompt_id, text)
      ) {
        // Not a turn of its own (yet): logged as a message sent into the running turn, under its own id.
        const now = Date.now();
        return { steered: [{ id: `queued-${now}-${createHash("sha256").update(text).digest("hex").slice(0, 8)}`, ts: now, ...words }] };
      }
      return { status: "working", you: { id, ...words } };
    }
    if (event === "say") {
      if (!input.message_id) return {};
      const text = input.final ? takeFromSpool(terminal, input) : "";
      let steered: TapResult["steered"] = [];
      if (input.final && typeof input.transcript_path === "string") {
        // The tail holds the running turn; a single entry can be large, and the turn's end reads it whole anyway.
        try {
          const tail = section(input.transcript_path, true, 2 * 1024 * 1024);
          const turn = tail.includes('"queued_command"') ? lastTurnEntries(tail) : [];
          if (turn.some(startsTurn)) steered = queuedPrompts(turn, terminal); // a turn longer than the window waits for its end
        } catch {
          /* unreadable */
        }
      }
      return {
        ...(text.trim() ? { says: [{ id: String(input.message_id), turn: input.turn_id, text, face: "working" as const }] } : {}),
        ...(steered.length ? { steered } : {}),
      };
    }
    if (event === "stop") {
      let entries: any[] = [];
      if (typeof input.transcript_path === "string") {
        try {
          entries = lastTurnFromFile(input.transcript_path);
        } catch {
          /* unreadable: nothing to recover */
        }
      }
      const activity = claudeActivity(entries);
      const steered = queuedPrompts(entries, terminal);
      let text: string | null = typeof input.last_assistant_message === "string" ? input.last_assistant_message : null;
      if (!text && entries.length) text = lastAssistantText(entries);
      // Stop attests a completed response; API errors use StopFailure and
      // interrupts do not fire Stop. Neither idle nor tool results imply this.
      return {
        status: "done",
        episode: { state: "succeeded" },
        end: { text: text ?? undefined },
        ...(activity.length ? { activity } : {}),
        ...(steered.length ? { steered } : {}),
      };
    }
    return {};
  },
};
