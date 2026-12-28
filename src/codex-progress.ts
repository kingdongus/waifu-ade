// A Codex companion's chat used to stay empty for a whole turn: its prompt and messages are logged
// when Codex's turn-end notification fires (adapters/codex.ts), and a first turn can run for many
// minutes. Its session file has them earlier: the observer reads the running turn there on every pass
// and logs what is new, through the same builder as that notification (`turnItems`), so the turn-end
// tap finds them in place and only closes the turn (the last message's face, the activity, a final answer).
import { statSync } from "node:fs";
import { turnContent, turnItems } from "./adapters/codex.ts";
import type { TapResult } from "./adapters/types.ts";
import { section } from "./jsonl.ts";
import { fileStamp, ObserverCache } from "./observer-cache.ts";
import { paths } from "./paths.ts";
import { findCharacter } from "./roster/characters.ts";
import { readItems, readSpawn, recordCodexUsageSource, recordEpisode } from "./store.ts";
import { applyTap } from "./tap.ts";
import { codexActivity } from "./activity.ts";

/** A session file's end is read in this window first; a running turn that started earlier gets the larger one. */
const TAIL_BYTES = 1024 * 1024;
const LONG_TAIL_BYTES = 8 * 1024 * 1024;

/** The turn the session is in, while it runs; null between turns. An abort without a turn id ends the open turn. */
export function liveTurn(rollout: string): string | null {
  let turn = "",
    open = false;
  for (const line of rollout.split("\n")) {
    if (!line.includes('"task_started"') && !line.includes('"task_complete"') && !line.includes('"turn_aborted"')) continue;
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    const p = e?.payload;
    if (e?.type !== "event_msg") continue;
    const id = String(p?.turn_id ?? "");
    if (p?.type === "task_started") {
      turn = id;
      open = Boolean(turn);
    } else if (p?.type === "task_complete" && id === turn) open = false;
    else if (p?.type === "turn_aborted" && (!id || id === turn)) open = false;
  }
  return open ? turn : null;
}

/** The running turn so far, as a tap result: its prompt, the messages queued into it, the messages written. */
export function turnSoFar(rollout: string): TapResult | null {
  const turn = liveTurn(rollout);
  if (!turn) return null;
  // Only the running turn is parsed: from its start marker on.
  const at = rollout.lastIndexOf('"task_started"');
  const text = at < 0 ? rollout : rollout.slice(rollout.lastIndexOf("\n", at) + 1);
  const items: TapResult = turnItems(turnContent(text, turn), turn, false);
  const failed = codexActivity(text, turn).findLast((a) => a.outcome === "failed");
  if (items.you && failed) items.episode = { id: items.you.id, state: "working", cue: { id: failed.id, kind: "tool_error" } };
  return items.you ? items : null; // without its prompt the messages would have nothing to answer
}

/** The running turn of a session file, reading more of its end only when the turn started outside the first window. */
function runningTurn(file: string): { so: TapResult | null; outcome: import("./episodes.ts").EpisodeSignal | null } {
  let text = section(file, true, TAIL_BYTES);
  if (!text.includes('"task_started"') && statSync(file).size > TAIL_BYTES) text = section(file, true, LONG_TAIL_BYTES);
  return { so: turnSoFar(text), outcome: endedEpisode(text) };
}

/** Explicit completion/abort from the native rollout. Idle is not evidence. */
export function endedEpisode(text: string): import("./episodes.ts").EpisodeSignal | null {
  let id = "",
    outcome: import("./episodes.ts").EpisodeSignal | null = null;
  for (const line of text.split("\n")) {
    if (!/"(?:task_started|task_complete|turn_aborted)"/.test(line)) continue;
    let e: any;
    try {
      e = JSON.parse(line);
    } catch {
      continue;
    }
    if (e?.type !== "event_msg") continue;
    const p = e.payload;
    if (p?.type === "task_started") {
      id = String(p.turn_id ?? "");
      outcome = null;
    } else if (p?.type === "task_complete" && p.turn_id && (!id || id === p.turn_id))
      outcome = { id: `you-${p.turn_id}`, state: "succeeded", at: Date.parse(e.timestamp) || undefined };
    else if (p?.type === "turn_aborted" && (p.turn_id || id) && (!p.turn_id || !id || id === p.turn_id))
      outcome = { id: `you-${p.turn_id || id}`, state: "cancelled", at: Date.parse(e.timestamp) || undefined };
  }
  return outcome;
}

/**
 * Whether the session was started for this companion: Codex records the persona it was launched with
 * (`developer_instructions`, roster/persona.ts). Before any turn ends, the companion's session is only a
 * guess (the one started in its folder since the spawn); a `codex` the user runs there must not fill its chat.
 */
function launchedAs(file: string, name: string): boolean {
  return section(file, false, HEAD_BYTES).includes(`You are speaking as ${name}, a companion character`);
}

/** The persona is looked for in this much of a session file's start. */
const HEAD_BYTES = 128 * 1024;

/**
 * How long an answer of `launchedAs` holds. Codex creates the file when it starts and writes the persona
 * with the first turn, so a "no" from a file still shorter than its head is only "not yet": it is asked
 * again when the file has grown. Once the head is all there, the answer is final.
 */
function personaStamp(file: string): string {
  return statSync(file).size >= HEAD_BYTES ? "head" : `growing:${fileStamp(file)}`;
}

/** One observer pass over the Codex companions whose session file is known. Returns what it did, per terminal. */
export function syncCodexProgress(
  rows: { terminal: string; spawn: string; agent?: string; session?: string; sessionId?: string; usageChildren?: string[] }[],
  now = Date.now(),
): Record<string, string> {
  const out: Record<string, string> = {};
  const codex = rows.filter((r) => r.agent === "codex" && r.session);
  if (!codex.length) return out;
  const cache = new ObserverCache("codex-progress", 5);
  for (const row of codex) {
    try {
      const file = row.session!;
      const stamp = () =>
        `${fileStamp(file)}|${row.usageChildren?.join(",") ?? ""}|${(() => {
          try {
            return fileStamp(paths.messages(row.terminal));
          } catch {
            return "none";
          }
        })()}`;
      // Neither the session file nor the chat log changed since the last pass: nothing can be new.
      const key = `seen:${row.terminal}:${row.spawn}`;
      if (cache.get(key, stamp(), () => false)) {
        out[row.terminal] = "current";
        continue;
      }
      const rec = readSpawn(row.terminal);
      const name = rec ? findCharacter(rec.character)?.name : undefined;
      if (!rec || rec.spawn !== row.spawn || !name) {
        out[row.terminal] = "unknown";
        continue;
      }
      if (!cache.get(`persona:${file}:${name}`, personaStamp(file), () => launchedAs(file, name))) {
        out[row.terminal] = "not its session";
        continue;
      }
      if (!rec.sessionId || rec.sessionId === row.sessionId)
        recordCodexUsageSource(row.terminal, row.spawn, row.sessionId, row.usageChildren ?? []);
      const { so, outcome } = runningTurn(file);
      if (outcome) recordEpisode(row.terminal, row.spawn, outcome, now);
      let note = "idle";
      if (so) {
        if (so.episode) recordEpisode(row.terminal, row.spawn, so.episode, now);
        const have = new Set(
          readItems(row.terminal)
            .filter((m) => m.spawn === row.spawn)
            .map((m) => m.id),
        );
        const fresh = [so.you!.id, ...(so.steered ?? []).map((s) => s.id), ...(so.says ?? []).map((s) => s.id)].filter(
          (id) => !have.has(id),
        );
        if (fresh.length) {
          applyTap(so, { terminal: row.terminal, character: rec.character, agent: "codex", spawn: row.spawn, now }); // it checks the spawn itself
          note = `logged ${fresh.length}`;
        } else note = "current";
      }
      cache.set(key, stamp(), true); // after any write of ours, so our own write is not news
      out[row.terminal] = note;
    } catch (e: any) {
      out[row.terminal] = `error: ${e?.message ?? e}`;
    }
  }
  cache.flush();
  return out;
}
