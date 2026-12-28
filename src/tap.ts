import { peerPromptContext } from "./peers.ts";
import { recordEpisode } from "./store.ts";
// `waifu tap <agent> <event> --character <id> --spawn <id> [payload]`:
// the hook entry point. It must never disturb the agent: exit 0 on every
// path, errors go to the state dir's tap.log, and no stdout except the
// permission decision of `claude ask` and hidden peer context on user prompts.

import { spawnSync } from "node:child_process";
import { claudeVitals, usageOf } from "./vitals.ts";
import { appendFileSync, readFileSync } from "node:fs";
import { isatty } from "node:tty";
import { adapter } from "./adapters/index.ts";
import type { TapResult } from "./adapters/types.ts";
import { blocksToParts, plainText } from "./normalize.ts";
import { toBlocks } from "./rich.ts";
import { paths } from "./paths.ts";
import { findCharacter } from "./roster/characters.ts";
import {
  ensureStateDirs,
  recordSession,
  writeQuestSource,
  writeVitals,
  recordSubagent,
  recordRelayEvent,
  promptContent,
  readSpawn,
  updateItems,
  writeStatus,
  type Item,
} from "./store.ts";
import { askInChat, writeJson } from "./ask.ts";

export interface TapArgs {
  agent: string;
  event: string;
  character: string;
  spawn: string;
  rest: string[];
}

export function parseTapArgs(argv: string[]): TapArgs {
  const [agent = "", event = "", ...more] = argv;
  const rest: string[] = [];
  let character = "",
    spawn = "";
  for (let i = 0; i < more.length; i++) {
    if (more[i] === "--character") character = more[++i] ?? "";
    else if (more[i] === "--spawn") spawn = more[++i] ?? "";
    else rest.push(more[i]);
  }
  return { agent, event, character, spawn, rest };
}

function readStdin(): string {
  if (isatty(0)) return "";
  try {
    return readFileSync(0, "utf8");
  } catch {
    return "";
  }
}

/**
 * In an ended turn the newest message is the "done" one and earlier ones
 * keep their face (a "done" moves on). Claude can run Stop before the last
 * message's final flush arrives, so this holds whichever hook comes first.
 */
/** The prompt that started the current turn; a message queued into a running turn does not start one. */
const turnStart = (items: Item[]) => items.findLastIndex((m) => m.kind === "you" && !m.queued);

export function settleFaces(items: Item[]): Item[] {
  const lastYou = turnStart(items);
  if (lastYou < 0 || !items[lastYou].ended) return items;
  const says = items.map((m, i) => (i > lastYou && m.kind === "say" ? i : -1)).filter((i) => i >= 0);
  const out = [...items];
  says.forEach((i, k) => {
    const want = k === says.length - 1 ? "done" : out[i].face === "done" ? "working" : out[i].face;
    if (want !== out[i].face) out[i] = { ...out[i], face: want };
  });
  return out;
}

/** Applies a hook's result to the terminal's chat log and status. */
export function applyTap(r: TapResult, ctx: { terminal: string; character: string; agent: string; spawn: string; now: number }): void {
  const currentSpawn = readSpawn(ctx.terminal);
  if (currentSpawn && currentSpawn.spawn !== ctx.spawn) return;
  if (r.sessionId) recordSession(ctx.terminal, ctx.spawn, r.sessionId);
  const c = findCharacter(ctx.character);
  const base = { v: 2 as const, ts: ctx.now, terminal: ctx.terminal, character: ctx.character, agent: ctx.agent, spawn: ctx.spawn };
  const render = (md: string) => {
    const blocks = toBlocks(md, c?.stageDirections ?? []);
    return { blocks, parts: blocksToParts(blocks) };
  };
  const says: Item[] = (r.says ?? []).flatMap((s) => {
    const { blocks, parts } = render(s.text);
    return parts.length
      ? [
          {
            ...base,
            ...(s.ts !== undefined ? { ts: s.ts } : {}),
            kind: "say" as const,
            id: s.id,
            turn: s.turn,
            parts,
            blocks,
            text: plainText(parts),
            raw: s.text,
            face: s.face,
          },
        ]
      : [];
  });
  let you: Item | null = null;
  if (r.you) {
    const at = r.you.ts ?? ctx.now;
    you = { ...base, ts: at, kind: "you", id: r.you.id, ...promptContent(r.you.text, ctx.agent, r.you.sender, { at }) };
  }
  // Queued during a turn: dated when the user sent it, never from before this spawn.
  const steered: Item[] = (r.steered ?? [])
    .filter((s) => s.ts >= (currentSpawn?.ts ?? 0))
    .map((s) => ({
      ...base,
      ts: s.ts,
      kind: "you" as const,
      queued: true as const,
      id: s.id,
      ...promptContent(s.text, ctx.agent, s.sender, { at: s.ts }),
    }));

  if (you || steered.length || says.length || r.end) {
    const received: Item[] = [];
    updateItems(ctx.terminal, ctx.spawn, (items) => {
      const ids = new Set(items.map((m) => m.id));
      const out = [...items];
      if (you && !ids.has(you.id)) {
        out.push(you);
        ids.add(you.id);
        received.push(you);
      }
      for (const s of steered) {
        if (ids.has(s.id)) continue;
        // The prompt hook can log a queued message as it is queued, and the turn's transcript again as
        // it is handed over, under another id: the same words sent at the same moment are one message.
        if (out.some((m) => m.kind === "you" && m.queued && m.text === s.text && Math.abs(m.ts - s.ts) <= 5000)) continue;
        const at = out.findIndex((m) => m.ts > s.ts); // by send time: hooks and Claude share the clock
        if (at < 0) out.push(s);
        else out.splice(at, 0, s);
        ids.add(s.id);
        received.push(s);
      }
      for (const s of says) {
        if (ids.has(s.id)) continue;
        // Stop can run before the message's own hook: its stand-in (an "end-" item
        // with the same text in this turn) becomes the real message, in place.
        const since = turnStart(out);
        const standIn = out.findIndex((m, i) => i > since && m.kind === "say" && m.id.startsWith("end-") && m.text === s.text);
        if (standIn >= 0)
          out[standIn] = { ...s, face: out[standIn].face, ...(out[standIn].activity ? { activity: out[standIn].activity } : {}) };
        else if (r.says?.find((x) => x.id === s.id)?.ts !== undefined) {
          // Dated by the agent's own record: in time order with what is already there (a queued relay, the prompt).
          const at = out.findIndex((m) => m.ts > s.ts);
          if (at < 0) out.push(s);
          else out.splice(at, 0, s);
        } else out.push(s);
      }
      const lastYou = turnStart(out);
      if (r.end) {
        const end = r.end.text ? render(r.end.text) : { blocks: [], parts: [] };
        const endParts = end.parts;
        const lastSay = out.findLastIndex((m, i) => i > lastYou && m.kind === "say");
        if (lastYou >= 0) out[lastYou] = { ...out[lastYou], ended: true };
        if (endParts.length && (lastSay < 0 || out[lastSay].text !== plainText(endParts)))
          out.push({
            ...base,
            kind: "say",
            id: r.end.id ?? `end-${ctx.now}`,
            parts: endParts,
            blocks: end.blocks,
            text: plainText(endParts),
            raw: r.end.text,
            face: "done",
          });
        else if (lastYou < 0) {
          // no prompt seen (e.g. the first turn before hooks loaded): mark the newest message
          const last = out.findLastIndex((m) => m.kind === "say");
          if (last >= 0) out[last] = { ...out[last], face: "done" };
        }
      }
      if (r.activity?.length) {
        const last = out.findLastIndex((m, i) => i > lastYou && m.kind === "say");
        if (last >= 0) out[last] = { ...out[last], activity: r.activity };
      }
      return settleFaces(out);
    });
    // Cosmetic delivery events must never break a chat hook or delay its status.
    for (const item of received)
      try {
        recordRelayEvent(item);
      } catch {
        /* the message itself is already saved */
      }
  }
  if (r.status) writeStatus(ctx.terminal, { status: r.status, ts: ctx.now, spawn: ctx.spawn, ...(r.failure && { failure: r.failure }) });
  // Cosmetic state must never break a chat hook. No generic `end`/`done` inference:
  // adapters explicitly attest an outcome; prompts alone can start an episode.
  try {
    if (r.you) recordEpisode(ctx.terminal, ctx.spawn, { id: r.you.id, state: "working" }, ctx.now, r.you.ts);
    if (r.episode) recordEpisode(ctx.terminal, ctx.spawn, r.episode, ctx.now, r.you?.ts);
  } catch {
    /* the chat and status are already saved */
  }
}

function forwardStatusLine(key: string, input: string) {
  try {
    const forward = JSON.parse(readFileSync(paths.statusForward(key), "utf8"));
    if (
      typeof forward?.command === "string" &&
      !/ claude (vitals|statusline)(?: |$)/.test(forward.command) &&
      !forward.command.includes("companion-statusline")
    ) {
      const r = spawnSync("/bin/sh", ["-c", forward.command], { input, encoding: "utf8", timeout: 3000, maxBuffer: 1024 * 1024 });
      if (r.stdout) process.stdout.write(r.stdout);
    }
  } catch {}
}

export function runTap(argv: string[], env = process.env, stdin = readStdin, now = Date.now, peerContext = peerPromptContext): void {
  const a = parseTapArgs(argv);
  const terminal = env.HC_TERMINAL_ID;
  // The user-level status line runs outside companions too. Always forward
  // its output, but collect only for a registered Claude companion terminal.
  if (a.agent === "claude" && a.event === "statusline") {
    const input = stdin();
    const spawn = terminal ? readSpawn(terminal) : null;
    if (spawn?.agent === "claude") {
      try {
        writeQuestSource(terminal!, spawn.spawn, JSON.parse(input));
        writeVitals(terminal!, spawn.spawn, claudeVitals(JSON.parse(input), now()));
      } catch {}
    }
    forwardStatusLine("global", input);
    return;
  }
  if (!terminal) return; // not inside herdr-core: nothing to show
  const currentSpawn = readSpawn(terminal);
  if (currentSpawn && currentSpawn.spawn !== a.spawn) return;
  if (a.agent === "opencode" && (currentSpawn?.spawn !== a.spawn || currentSpawn.agent !== "opencode")) return;
  if (a.agent === "antigravity") {
    if (currentSpawn?.agent !== "antigravity" || currentSpawn.spawn !== a.spawn || env.WAIFU_AGY_SPAWN !== a.spawn) return;
    a.character = currentSpawn.character;
  }
  const input = stdin();
  if (a.agent === "antigravity" && a.event === "statusline") {
    try {
      const p = JSON.parse(input);
      if (!currentSpawn?.sessionId || currentSpawn.sessionId !== (p.conversation_id ?? p.session_id)) return;
      const window = p.context_window;
      // Only cumulative counters belong here. The cache split in current_usage
      // describes one request and cannot be subtracted from lifetime input.
      const usage = usageOf({
        input: window?.total_input_tokens,
        output: window?.total_output_tokens,
        cached: 0,
        cacheWrite: 0,
        cost: p.cost?.total_usd,
      });
      if (usage) writeVitals(terminal, a.spawn, { ts: now(), health: null, mana: null, usage });
    } catch {
      // A partial status line must leave the previous report intact.
    }
    return;
  }
  if (a.agent === "claude") {
    try {
      const p = JSON.parse(input);
      if (!p.agent_id) recordSession(terminal, a.spawn, p.session_id);
    } catch {}
  }
  if (a.agent === "opencode" && a.event !== "sync") {
    if (a.event === "context") {
      process.stdout.write(peerContext(terminal, a.spawn));
      return;
    }
    let p: any;
    try {
      p = JSON.parse(input);
    } catch {
      return;
    }
    if (a.event === "session") recordSession(terminal, a.spawn, p.id);
    if (a.event === "child" && typeof p.id === "string")
      recordSubagent(terminal, a.spawn, p.id, String(p.name || "Subagent"), p.running === true);
    if (a.event === "vitals") {
      const mana = Number.isFinite(p.mana?.remaining) && p.mana.remaining >= 0 && p.mana.remaining <= 100 ? p.mana : null;
      const usage = usageOf(p.usage);
      if (mana || usage) writeVitals(terminal, a.spawn, { ts: now(), health: null, mana, ...(usage ? { usage } : {}) });
    }
    if (a.event === "todos" && Array.isArray(p))
      writeJson(paths.quests(terminal), {
        spawn: a.spawn,
        quests: p
          .slice(0, 200)
          .filter((t) => typeof t.content === "string" && ["pending", "in_progress", "completed"].includes(t.status))
          .map((t, i) => ({ id: String(t.id ?? i), text: t.content.slice(0, 1000), status: t.status })),
      });
    return;
  }
  if (a.agent === "claude" && a.event === "vitals") {
    try {
      writeQuestSource(terminal, a.spawn, JSON.parse(input));
      writeVitals(terminal, a.spawn, claudeVitals(JSON.parse(input), now()));
    } catch {}
    forwardStatusLine(a.spawn, input);
    return;
  }
  if (a.agent === "claude" && ["child-start", "child-stop"].includes(a.event)) {
    try {
      const p = JSON.parse(input);
      if (typeof p.agent_id === "string")
        recordSubagent(terminal, a.spawn, p.agent_id, String(p.agent_type || "Subagent"), a.event === "child-start");
    } catch {}
    return;
  }
  if (a.agent === "claude" && a.event === "ask") {
    // Permission output is a decision, separate from prompt context.
    let req: unknown = {};
    try {
      req = JSON.parse(input || "{}");
    } catch {
      return;
    }
    ensureStateDirs();
    const out = askInChat(req, { terminal, spawn: a.spawn });
    if (out) process.stdout.write(out);
    return;
  }
  if (a.agent === "claude") {
    try {
      writeQuestSource(terminal, a.spawn, JSON.parse(input));
    } catch {}
  }
  const result = adapter(a.agent).tap({ event: a.event, stdin: input, args: a.rest, terminal });
  if (a.agent === "antigravity" && result.context) {
    process.stdout.write(JSON.stringify({ injectSteps: [{ systemMessage: { systemMessage: result.context } }] }));
  }
  if (!result.status && !result.you && !result.steered?.length && !result.says?.length && !result.end && !result.episode) return;
  ensureStateDirs();
  applyTap(result, { terminal, character: a.character, agent: a.agent, spawn: a.spawn, now: now() });
  if (a.agent === "claude" && a.event === "prompt" && currentSpawn?.spawn === a.spawn) {
    const context = peerContext(terminal, a.spawn);
    if (context)
      process.stdout.write(JSON.stringify({ hookSpecificOutput: { hookEventName: "UserPromptSubmit", additionalContext: context } }));
  }
}

export function tapMain(argv: string[]): number {
  try {
    runTap(argv);
  } catch (e) {
    try {
      appendFileSync(paths.log(), `${new Date().toISOString()} tap ${argv.slice(0, 2).join(" ")}: ${(e as Error).stack ?? e}\n`, {
        mode: 0o600,
      });
    } catch {
      /* nowhere to log */
    }
  }
  return 0;
}
