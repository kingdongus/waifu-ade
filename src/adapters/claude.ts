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

import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { MD_HOOK, paths, stateDir, home, tapCommand } from "../paths.ts";
import { companionPrompt } from "../instructions.ts";
import type { Adapter, Launch, LaunchContext, TapInput, TapResult } from "./types.ts";
import { claudeActivity } from "../activity.ts";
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
    statusLine: { type: "command", command: cmd(tap("vitals")) },
    hooks: {
      UserPromptSubmit: hook(tap("prompt")),
      MessageDisplay: hook(["/bin/sh", MD_HOOK, join(stateDir(), "spool"), ...tap("say")], 5),
      Stop: hook(tap("stop")),
      SubagentStart: hook(tap("child-start")),
      SubagentStop: hook(tap("child-stop")),
      PermissionRequest: hook(tap("ask"), ASK_TIMEOUT_S + 30),
    },
  };
}

/** A watched user-setting dispatcher also reaches companions launched before vitals existed. */
export function installStatusDispatcher() {
  const file = join(home(), ".claude/settings.json");
  const saved = existsSync(file) ? JSON.parse(readFileSync(file, "utf8")) : {};
  const command = [...tapCommand(), "claude", "statusline"].map(shellQuote).join(" ");
  if (saved.statusLine?.command === command) return;
  if (saved.statusLine?.command?.includes(" claude statusline")) {
    if (!existsSync(paths.statusForward("global"))) throw new Error("Missing original Claude status line; refusing to overwrite it");
  } else {
    mkdirSync(dirname(paths.statusForward("global")), { recursive: true, mode: 0o700 });
    writeFileSync(paths.statusForward("global"), JSON.stringify(saved.statusLine ?? null), { mode: 0o600 });
  }
  saved.statusLine = { ...saved.statusLine, type: "command", command, refreshInterval: saved.statusLine?.refreshInterval ?? 30 };
  mkdirSync(dirname(file), { recursive: true });
  writeFileSync(file, JSON.stringify(saved, null, 2) + "\n", { mode: 0o600 });
}

/** Preserve the previous terminal status line while our wrapper records usage. */
export function preserveStatusLine(saved: any, generated: any, spawn: string, cwd = process.cwd()) {
  if (saved.statusLine?.command === generated.statusLine.command) { saved.statusLine.refreshInterval ??= 30; return; }
  let previous = saved.statusLine;
  if (!previous) {
    for (const file of [join(home(), ".claude/settings.json"), join(cwd, ".claude/settings.json"), join(cwd, ".claude/settings.local.json")]) {
      try { previous = JSON.parse(readFileSync(file, "utf8")).statusLine ?? previous; } catch {}
    }
  }
  if (previous?.command?.includes(" claude statusline")) {
    previous = JSON.parse(readFileSync(paths.statusForward("global"), "utf8"));
  }
  const forward = typeof previous?.command === "string" && !previous.command.includes(" claude vitals ") ? previous : null;
  mkdirSync(dirname(paths.statusForward(spawn)), { recursive: true, mode: 0o700 });
  writeFileSync(paths.statusForward(spawn), JSON.stringify(forward), { mode: 0o600 });
  saved.statusLine = { ...previous, ...generated.statusLine, refreshInterval: previous?.refreshInterval ?? 30 };
}

/** The final assistant text from a transcript JSONL, for Claude Code versions without last_assistant_message. */
export function lastAssistantText(transcript: string): string | null {
  const lines = transcript.split("\n").filter((l) => l.trim());
  for (let i = lines.length - 1; i >= 0; i--) {
    let e: any;
    try { e = JSON.parse(lines[i]); } catch { continue; }
    if (e?.type === "user" && !e?.toolUseResult && typeof e?.message?.content === "string") return null; // a newer prompt, no reply yet
    if (e?.type !== "assistant") continue;
    const content = e?.message?.content;
    const text = Array.isArray(content)
      ? content.filter((c: any) => c?.type === "text" && typeof c.text === "string").map((c: any) => c.text).join("\n")
      : typeof content === "string" ? content : "";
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
      if (e?.message_id === final.message_id) { mine.push(e); continue; }
    } catch { continue; }
    rest.push(line);
  }
  mine.push(final);
  mine.sort((a, b) => (a.index ?? 0) - (b.index ?? 0));
  const seen = new Set<number>();
  const text = mine.filter((e) => (seen.has(e.index) ? false : (seen.add(e.index), true))).map((e) => String(e.delta ?? "")).join("");
  return { text, rest: rest.length ? rest.join("\n") + "\n" : "" };
}

function takeFromSpool(terminal: string, final: any): string {
  const path = paths.spool(terminal);
  let spool = "";
  try { spool = readFileSync(path, "utf8"); } catch { /* nothing spooled */ }
  const { text, rest } = assembleMessage(final, spool);
  if (spool) {
    mkdirSync(dirname(path), { recursive: true, mode: 0o700 });
    writeFileSync(path, rest, { mode: 0o600 });
  }
  return text;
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
      argv: ["claude", "--append-system-prompt", companionPrompt(ctx.character), "--settings", settingsFile, ...ctx.extra, ...(ctx.initialTask ? [ctx.initialTask] : [])],
      settingsFile,
    };
  },

  tap({ event, stdin, terminal }: TapInput): TapResult {
    let input: any = {};
    try { input = JSON.parse(stdin || "{}"); } catch { return {}; }
    if (event === "prompt") {
      const text = typeof input.prompt === "string" ? input.prompt : "";
      return { status: "working", you: text.trim() ? { id: String(input.prompt_id ?? `p-${Date.now()}`), text } : undefined };
    }
    if (event === "say") {
      if (!input.message_id) return {};
      const text = input.final ? takeFromSpool(terminal, input) : "";
      return text.trim() ? { says: [{ id: String(input.message_id), turn: input.turn_id, text, face: "working" }] } : {};
    }
    if (event === "stop") {
      let activity: ReturnType<typeof claudeActivity> = [];
      if (typeof input.transcript_path === "string") {
        try { activity = claudeActivity(readFileSync(input.transcript_path, "utf8")); } catch {}
      }
      let text: string | null = typeof input.last_assistant_message === "string" ? input.last_assistant_message : null;
      if (!text && typeof input.transcript_path === "string") {
        try { text = lastAssistantText(readFileSync(input.transcript_path, "utf8")); } catch { /* unreadable: nothing to say */ }
      }
      return { status: "done", end: { text: text ?? undefined }, ...(activity?.length ? { activity } : {}) };
    }
    return {};
  },
};
